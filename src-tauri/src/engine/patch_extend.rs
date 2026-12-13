use image::{imageops::FilterType, RgbaImage};
use rayon::prelude::*;

use super::ops::{
    apply_grain, compute_placed_rect, cosine_smooth, decode_protect_mask, fast_blur_rgba, hash01,
};
use super::types::{PatchParams, PlacedRect};

/// Renders Patch / Mirror Texture Extension mode:
/// Synthesizes extended background margins from unmasked border regions using
/// reflected initialization + 2-scale PatchMatch exemplar synthesis, then composites
/// the crisp full-resolution foreground photo with smooth seam blending.
pub fn render(
    src: &RgbaImage,
    target_w: u32,
    target_h: u32,
    offset_x: f32,
    offset_y: f32,
    scale: f32,
    mask_b64: &Option<String>,
    params: &PatchParams,
    is_preview: bool,
) -> RgbaImage {
    let tw = target_w.max(1);
    let th = target_h.max(1);
    let placed_full = compute_placed_rect(src.width(), src.height(), tw, th, offset_x, offset_y, scale);

    // Check if placed foreground already covers the entire target canvas
    if placed_full.x <= 0
        && placed_full.y <= 0
        && placed_full.x + placed_full.w as i32 >= tw as i32
        && placed_full.y + placed_full.h as i32 >= th as i32
    {
        let fg = image::imageops::resize(src, placed_full.w, placed_full.h, FilterType::Lanczos3);
        return crop_placed_to_canvas(&fg, placed_full, tw, th);
    }

    // Working resolution for PatchMatch (keeps preview sub-second and 4K export fast)
    let work_cap = if is_preview { 420u32 } else { 880u32 };
    let ratio = (work_cap as f32 / tw.max(th) as f32).min(1.0);
    let ww = ((tw as f32 * ratio).round() as u32).max(48);
    let wh = ((th as f32 * ratio).round() as u32).max(48);
    let scale_x = ww as f32 / tw as f32;
    let scale_y = wh as f32 / th as f32;

    let work_placed = PlacedRect {
        x: (placed_full.x as f32 * scale_x).round() as i32,
        y: (placed_full.y as f32 * scale_y).round() as i32,
        w: ((placed_full.w as f32 * scale_x).round() as u32).max(4),
        h: ((placed_full.h as f32 * scale_y).round() as u32).max(4),
    };

    let fg_work = image::imageops::resize(src, work_placed.w, work_placed.h, FilterType::Triangle);
    let fg_mask_work = decode_protect_mask(mask_b64, work_placed.w, work_placed.h);

    let patch_rad = match params.patch_size {
        5 => 2i32,
        9 => 4i32,
        _ => 3i32,
    };

    // Coarse-to-fine 2-level PatchMatch synthesis
    let cw = (ww / 2).max(24);
    let ch = (wh / 2).max(24);
    let coarse_placed = PlacedRect {
        x: (work_placed.x as f32 * (cw as f32 / ww as f32)).round() as i32,
        y: (work_placed.y as f32 * (ch as f32 / wh as f32)).round() as i32,
        w: ((work_placed.w as f32 * (cw as f32 / ww as f32)).round() as u32).max(4),
        h: ((work_placed.h as f32 * (ch as f32 / wh as f32)).round() as u32).max(4),
    };
    let fg_coarse = image::imageops::resize(src, coarse_placed.w, coarse_placed.h, FilterType::Triangle);
    let mask_coarse = decode_protect_mask(mask_b64, coarse_placed.w, coarse_placed.h);

    let coarse_synth = synthesize_level(
        cw,
        ch,
        &fg_coarse,
        coarse_placed,
        mask_coarse.as_deref(),
        None,
        (patch_rad - 1).max(2),
        params.border_reach,
        3,
    );
    let upsampled_init = image::imageops::resize(&coarse_synth, ww, wh, FilterType::Triangle);

    let fine_synth = synthesize_level(
        ww,
        wh,
        &fg_work,
        work_placed,
        fg_mask_work.as_deref(),
        Some(&upsampled_init),
        patch_rad,
        params.border_reach,
        4,
    );

    // Blend synthesized texture with soft reflected base depending on detail_strength
    let detail = params.detail_strength.clamp(0.0, 1.0);
    let blended_work = if detail < 0.99 {
        let reflected = build_reflected_base(ww, wh, &fg_work, work_placed, fg_mask_work.as_deref());
        let soft_ref = fast_blur_rgba(&reflected, 3.0);
        blend_images(&soft_ref, &fine_synth, detail)
    } else {
        fine_synth
    };

    // Upscale synthesized background to full target resolution and add light micro-grain so margins match photo crispness
    let mut canvas = image::imageops::resize(&blended_work, tw, th, FilterType::Lanczos3);
    if detail > 0.25 {
        apply_grain(&mut canvas, 0.015 * detail);
    }

    // Composite sharp full-resolution foreground photo with smooth edge blend
    let fg_full = image::imageops::resize(src, placed_full.w, placed_full.h, FilterType::Lanczos3);
    composite_foreground_seam_blend(&mut canvas, &fg_full, placed_full, params.seam_blend);
    canvas
}

fn synthesize_level(
    w: u32,
    h: u32,
    fg: &RgbaImage,
    placed: PlacedRect,
    fg_mask: Option<&[u8]>,
    prior_init: Option<&RgbaImage>,
    rad: i32,
    border_reach: f32,
    iters: usize,
) -> RgbaImage {
    let wu = w as usize;
    let hu = h as usize;
    let fg_w = fg.width() as usize;
    let fg_h = fg.height() as usize;

    // Reflected initialization for outside pixels (or upsampled coarse prior blended with reflection)
    let reflected = build_reflected_base(w, h, fg, placed, fg_mask);
    let mut canvas = match prior_init {
        Some(p) => blend_images(&reflected, p, 0.65),
        None => reflected,
    };

    // Build known mask and valid exemplar-source centers inside placed foreground (excluding Protect Subject mask!)
    let mut is_known = vec![false; wu * hu];
    let mut is_protected_fg = vec![false; wu * hu];
    let reach_x = ((fg_w as f32 * border_reach.clamp(0.06, 0.55)).round() as i32).max(rad + 2);
    let reach_y = ((fg_h as f32 * border_reach.clamp(0.06, 0.55)).round() as i32).max(rad + 2);

    for ty in 0..hu {
        let fy = ty as i32 - placed.y;
        if fy < 0 || fy >= fg_h as i32 {
            continue;
        }
        for tx in 0..wu {
            let fx = tx as i32 - placed.x;
            if fx < 0 || fx >= fg_w as i32 {
                continue;
            }
            let idx = ty * wu + tx;
            is_known[idx] = true;
            // Stamp crisp foreground pixels into canvas
            let p = fg.get_pixel(fx as u32, fy as u32);
            canvas.put_pixel(tx as u32, ty as u32, *p);

            if let Some(m) = fg_mask {
                let mv = m[fy as usize * fg_w + fx as usize];
                if mv > 24 {
                    is_protected_fg[idx] = true;
                }
            }
        }
    }

    // Collect valid source patch centers inside known un-protected border regions
    let mut valid_sources: Vec<(i32, i32)> = Vec::new();
    let mut fallback_sources: Vec<(i32, i32)> = Vec::new();
    for ty in (rad as usize)..(hu.saturating_sub(rad as usize)) {
        for tx in (rad as usize)..(wu.saturating_sub(rad as usize)) {
            let fx = tx as i32 - placed.x;
            let fy = ty as i32 - placed.y;
            if fx < rad || fx >= fg_w as i32 - rad || fy < rad || fy >= fg_h as i32 - rad {
                continue;
            }
            // Check entire patch footprint is known and free of protected subject pixels
            let mut clean = true;
            for py in -rad..=rad {
                let cy = (ty as i32 + py) as usize;
                for px in -rad..=rad {
                    let cx = (tx as i32 + px) as usize;
                    let idx = cy * wu + cx;
                    if !is_known[idx] || is_protected_fg[idx] {
                        clean = false;
                        break;
                    }
                }
                if !clean {
                    break;
                }
            }
            if !clean {
                continue;
            }
            let dist_to_border = fx
                .min(fg_w as i32 - 1 - fx)
                .min(fy.min(fg_h as i32 - 1 - fy));
            let near_edge = fx < reach_x
                || (fg_w as i32 - 1 - fx) < reach_x
                || fy < reach_y
                || (fg_h as i32 - 1 - fy) < reach_y;
            if near_edge && dist_to_border >= rad {
                valid_sources.push((tx as i32, ty as i32));
            } else {
                fallback_sources.push((tx as i32, ty as i32));
            }
        }
    }

    if valid_sources.is_empty() {
        valid_sources = fallback_sources;
    }
    if valid_sources.is_empty() {
        return canvas;
    }

    let mut is_valid_src = vec![false; wu * hu];
    for &(sx, sy) in &valid_sources {
        is_valid_src[sy as usize * wu + sx as usize] = true;
    }

    // Initialize Nearest-Neighbor Field (NNF) for unknown pixels
    let mut nnf_x = vec![0i32; wu * hu];
    let mut nnf_y = vec![0i32; wu * hu];
    let mut nnf_err = vec![u64::MAX; wu * hu];

    let vs_len = valid_sources.len();
    for y in 0..hu {
        for x in 0..wu {
            let idx = y * wu + x;
            if is_known[idx] {
                nnf_x[idx] = x as i32;
                nnf_y[idx] = y as i32;
                nnf_err[idx] = 0;
            } else {
                let pick = ((hash01(x as u32, y as u32, 0x517c_c1b7) * vs_len as f32) as usize)
                    .min(vs_len - 1);
                let (sx, sy) = valid_sources[pick];
                nnf_x[idx] = sx;
                nnf_y[idx] = sy;
            }
        }
    }

    let raw_stride = wu * 4;
    // Alternating PatchMatch iterations + patch voting
    for iter in 0..iters {
        let buf = canvas.as_raw().clone();

        // Refresh NNF errors against current buffer
        nnf_err.par_chunks_mut(wu).enumerate().for_each(|(y, row_err)| {
            for x in 0..wu {
                let idx = y * wu + x;
                if is_known[idx] {
                    row_err[x] = 0;
                } else {
                    row_err[x] = patch_ssd(&buf, wu, hu, x as i32, y as i32, nnf_x[idx], nnf_y[idx], rad);
                }
            }
        });

        let forward = iter % 2 == 0;
        let y_range: Vec<usize> = if forward {
            (0..hu).collect()
        } else {
            (0..hu).rev().collect()
        };
        let x_range: Vec<usize> = if forward {
            (0..wu).collect()
        } else {
            (0..wu).rev().collect()
        };

        for &y in &y_range {
            for &x in &x_range {
                let idx = y * wu + x;
                if is_known[idx] {
                    continue;
                }
                let mut best_x = nnf_x[idx];
                let mut best_y = nnf_y[idx];
                let mut best_e = nnf_err[idx];

                // Neighbor propagation
                let dx_n: isize = if forward { -1 } else { 1 };
                let dy_n: isize = if forward { -1 } else { 1 };

                let nx = x as isize + dx_n;
                if nx >= 0 && nx < wu as isize {
                    let nidx = y * wu + nx as usize;
                    let cand_x = nnf_x[nidx] - dx_n as i32;
                    let cand_y = nnf_y[nidx];
                    if in_bounds_valid(cand_x, cand_y, wu, hu, &is_valid_src) {
                        let e = patch_ssd(&buf, wu, hu, x as i32, y as i32, cand_x, cand_y, rad);
                        if e < best_e {
                            best_e = e;
                            best_x = cand_x;
                            best_y = cand_y;
                        }
                    }
                }

                let ny = y as isize + dy_n;
                if ny >= 0 && ny < hu as isize {
                    let nidx = ny as usize * wu + x;
                    let cand_x = nnf_x[nidx];
                    let cand_y = nnf_y[nidx] - dy_n as i32;
                    if in_bounds_valid(cand_x, cand_y, wu, hu, &is_valid_src) {
                        let e = patch_ssd(&buf, wu, hu, x as i32, y as i32, cand_x, cand_y, rad);
                        if e < best_e {
                            best_e = e;
                            best_x = cand_x;
                            best_y = cand_y;
                        }
                    }
                }

                // Random search (window halves each step) + fallback valid-source jumps
                let mut radius = wu.max(hu) as i32 / 2;
                let mut step = 0u32;
                while radius >= 2 {
                    let rx = ((hash01(x as u32, y as u32, 100 + iter as u32 * 17 + step) * 2.0 - 1.0)
                        * radius as f32)
                        .round() as i32;
                    let ry = ((hash01(x as u32, y as u32, 999 + iter as u32 * 31 + step) * 2.0 - 1.0)
                        * radius as f32)
                        .round() as i32;
                    let cand_x = best_x + rx;
                    let cand_y = best_y + ry;
                    if in_bounds_valid(cand_x, cand_y, wu, hu, &is_valid_src) {
                        let e = patch_ssd(&buf, wu, hu, x as i32, y as i32, cand_x, cand_y, rad);
                        if e < best_e {
                            best_e = e;
                            best_x = cand_x;
                            best_y = cand_y;
                        }
                    }
                    radius /= 2;
                    step += 1;
                }

                // 2 direct valid-border probes so distant margins find fresh patches
                for probe in 0..2u32 {
                    let pick = ((hash01(x as u32, y as u32, 5000 + iter as u32 * 13 + probe)
                        * vs_len as f32) as usize)
                        .min(vs_len - 1);
                    let (cand_x, cand_y) = valid_sources[pick];
                    let e = patch_ssd(&buf, wu, hu, x as i32, y as i32, cand_x, cand_y, rad);
                    if e < best_e {
                        best_e = e;
                        best_x = cand_x;
                        best_y = cand_y;
                    }
                }

                nnf_x[idx] = best_x;
                nnf_y[idx] = best_y;
                nnf_err[idx] = best_e;
            }
        }

        // Reconstruct unknown pixels by weighted patch voting
        let mut accum_rgb = vec![[0.0f32; 4]; wu * hu];
        for y in 0..hu {
            for x in 0..wu {
                let idx = y * wu + x;
                if is_known[idx] {
                    continue;
                }
                let sx = nnf_x[idx];
                let sy = nnf_y[idx];
                let weight = 1.0f32 / (1.0 + (nnf_err[idx] as f32) / 1500.0);
                for py in -rad..=rad {
                    let dy = y as i32 + py;
                    if dy < 0 || dy >= hu as i32 {
                        continue;
                    }
                    let qy = sy + py;
                    for px in -rad..=rad {
                        let dx = x as i32 + px;
                        if dx < 0 || dx >= wu as i32 {
                            continue;
                        }
                        let dst_idx = dy as usize * wu + dx as usize;
                        if is_known[dst_idx] {
                            continue;
                        }
                        let qx = sx + px;
                        let s_off = (qy as usize * wu + qx as usize) * 4;
                        accum_rgb[dst_idx][0] += buf[s_off] as f32 * weight;
                        accum_rgb[dst_idx][1] += buf[s_off + 1] as f32 * weight;
                        accum_rgb[dst_idx][2] += buf[s_off + 2] as f32 * weight;
                        accum_rgb[dst_idx][3] += weight;
                    }
                }
            }
        }

        let out_raw = canvas.as_mut();
        out_raw.par_chunks_mut(raw_stride).enumerate().for_each(|(y, row)| {
            for x in 0..wu {
                let idx = y * wu + x;
                if is_known[idx] {
                    continue;
                }
                let w_sum = accum_rgb[idx][3];
                if w_sum > 0.001 {
                    let o = x * 4;
                    row[o] = (accum_rgb[idx][0] / w_sum).round().clamp(0.0, 255.0) as u8;
                    row[o + 1] = (accum_rgb[idx][1] / w_sum).round().clamp(0.0, 255.0) as u8;
                    row[o + 2] = (accum_rgb[idx][2] / w_sum).round().clamp(0.0, 255.0) as u8;
                    row[o + 3] = 255;
                }
            }
        });
    }

    canvas
}

#[inline]
fn in_bounds_valid(x: i32, y: i32, w: usize, h: usize, valid: &[bool]) -> bool {
    x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h && valid[y as usize * w + x as usize]
}

#[inline]
fn patch_ssd(
    buf: &[u8],
    w: usize,
    h: usize,
    tx: i32,
    ty: i32,
    sx: i32,
    sy: i32,
    rad: i32,
) -> u64 {
    let mut sum = 0u64;
    let mut count = 0u64;
    for py in -rad..=rad {
        let dy = ty + py;
        if dy < 0 || dy >= h as i32 {
            continue;
        }
        let qy = sy + py;
        for px in -rad..=rad {
            let dx = tx + px;
            if dx < 0 || dx >= w as i32 {
                continue;
            }
            let qx = sx + px;
            let d_off = (dy as usize * w + dx as usize) * 4;
            let s_off = (qy as usize * w + qx as usize) * 4;
            let dr = buf[d_off] as i32 - buf[s_off] as i32;
            let dg = buf[d_off + 1] as i32 - buf[s_off + 1] as i32;
            let db = buf[d_off + 2] as i32 - buf[s_off + 2] as i32;
            sum += (dr * dr + dg * dg + db * db) as u64;
            count += 1;
        }
    }
    if count == 0 {
        u64::MAX
    } else {
        (sum * 25) / count
    }
}

/// Builds a smooth mirror-reflected canvas initialization avoiding protected foreground pixels.
fn build_reflected_base(
    w: u32,
    h: u32,
    fg: &RgbaImage,
    placed: PlacedRect,
    fg_mask: Option<&[u8]>,
) -> RgbaImage {
    let wu = w as usize;
    let hu = h as usize;
    let fg_w = fg.width() as i32;
    let fg_h = fg.height() as i32;
    let fg_raw = fg.as_raw();

    // Precompute clean (unprotected) row/col fallback coordinates along borders
    let mut clean_col_x = vec![0i32; fg_h.max(1) as usize];
    for fy in 0..fg_h {
        clean_col_x[fy as usize] = 0;
        if let Some(m) = fg_mask {
            for fx in 0..fg_w {
                if m[(fy * fg_w + fx) as usize] <= 24 {
                    clean_col_x[fy as usize] = fx;
                    break;
                }
            }
        }
    }

    let mut out = vec![0u8; wu * hu * 4];
    out.par_chunks_mut(wu * 4).enumerate().for_each(|(ty, row)| {
        for tx in 0..wu {
            let fx = tx as i32 - placed.x;
            let fy = ty as i32 - placed.y;
            let rx = mirror_coord(fx, fg_w);
            let ry = mirror_coord(fy, fg_h);

            let (sx, sy) = if let Some(m) = fg_mask {
                let mut cx = rx;
                let mut cy = ry;
                if m[(cy * fg_w + cx) as usize] > 24 {
                    // Search horizontally & vertically toward edge for an unmasked background pixel
                    let mut found = false;
                    for step in 1..fg_w.max(fg_h) {
                        let lx = (cx - step).clamp(0, fg_w - 1);
                        let rx2 = (cx + step).clamp(0, fg_w - 1);
                        if m[(cy * fg_w + lx) as usize] <= 24 {
                            cx = lx;
                            found = true;
                            break;
                        }
                        if m[(cy * fg_w + rx2) as usize] <= 24 {
                            cx = rx2;
                            found = true;
                            break;
                        }
                        let uy = (cy - step).clamp(0, fg_h - 1);
                        let dy2 = (cy + step).clamp(0, fg_h - 1);
                        if m[(uy * fg_w + cx) as usize] <= 24 {
                            cy = uy;
                            found = true;
                            break;
                        }
                        if m[(dy2 * fg_w + cx) as usize] <= 24 {
                            cy = dy2;
                            found = true;
                            break;
                        }
                    }
                    if !found {
                        cx = clean_col_x[cy as usize];
                    }
                }
                (cx, cy)
            } else {
                (rx, ry)
            };

            let s_off = (sy as usize * fg_w as usize + sx as usize) * 4;
            let o = tx * 4;
            row[o..o + 4].copy_from_slice(&fg_raw[s_off..s_off + 4]);
            row[o + 3] = 255;
        }
    });

    RgbaImage::from_raw(w, h, out).unwrap_or_else(|| RgbaImage::new(w, h))
}

#[inline]
fn mirror_coord(v: i32, len: i32) -> i32 {
    if len <= 1 {
        return 0;
    }
    let period = 2 * (len - 1);
    let mut m = v.rem_euclid(period);
    if m >= len {
        m = period - m;
    }
    m.clamp(0, len - 1)
}

fn blend_images(a: &RgbaImage, b: &RgbaImage, t: f32) -> RgbaImage {
    let (w, h) = a.dimensions();
    let alpha = t.clamp(0.0, 1.0);
    let inv = 1.0 - alpha;
    let mut out = vec![0u8; (w as usize) * (h as usize) * 4];
    let ar = a.as_raw();
    let br = b.as_raw();
    out.par_chunks_mut(4)
        .zip(ar.par_chunks(4))
        .zip(br.par_chunks(4))
        .for_each(|((o, ap), bp)| {
            o[0] = (ap[0] as f32 * inv + bp[0] as f32 * alpha).round() as u8;
            o[1] = (ap[1] as f32 * inv + bp[1] as f32 * alpha).round() as u8;
            o[2] = (ap[2] as f32 * inv + bp[2] as f32 * alpha).round() as u8;
            o[3] = 255;
        });
    RgbaImage::from_raw(w, h, out).unwrap_or_else(|| b.clone())
}

fn composite_foreground_seam_blend(
    canvas: &mut RgbaImage,
    fg: &RgbaImage,
    placed: PlacedRect,
    seam_blend: f32,
) {
    let tw = canvas.width() as usize;
    let fg_w = fg.width() as usize;
    let fg_h = fg.height() as usize;

    let f_frac = seam_blend.clamp(0.0, 0.30);
    let fw_px = fg_w as f32 * f_frac;
    let fh_px = fg_h as f32 * f_frac;

    let left_exposed = placed.x > 0;
    let right_exposed = placed.x + (placed.w as i32) < canvas.width() as i32;
    let top_exposed = placed.y > 0;
    let bot_exposed = placed.y + (placed.h as i32) < canvas.height() as i32;

    let fg_raw = fg.as_raw();
    canvas.as_mut().par_chunks_mut(tw * 4).enumerate().for_each(|(ty, row)| {
        let fy = ty as i32 - placed.y;
        if fy < 0 || fy >= fg_h as i32 {
            return;
        }
        let mut ay = 1.0f32;
        if fh_px > 1.0 {
            if top_exposed && (fy as f32) < fh_px {
                ay = ay.min(cosine_smooth(fy as f32 / fh_px));
            }
            if bot_exposed && ((fg_h as i32 - 1 - fy) as f32) < fh_px {
                ay = ay.min(cosine_smooth(((fg_h as i32 - 1 - fy) as f32) / fh_px));
            }
        }
        for tx in 0..tw {
            let fx = tx as i32 - placed.x;
            if fx < 0 || fx >= fg_w as i32 {
                continue;
            }
            let mut ax = 1.0f32;
            if fw_px > 1.0 {
                if left_exposed && (fx as f32) < fw_px {
                    ax = ax.min(cosine_smooth(fx as f32 / fw_px));
                }
                if right_exposed && ((fg_w as i32 - 1 - fx) as f32) < fw_px {
                    ax = ax.min(cosine_smooth(((fg_w as i32 - 1 - fx) as f32) / fw_px));
                }
            }
            let f_idx = (fy as usize * fg_w + fx as usize) * 4;
            let alpha = ax.min(ay) * (fg_raw[f_idx + 3] as f32 / 255.0);
            let inv = 1.0 - alpha;
            let o_idx = tx * 4;
            row[o_idx] = (fg_raw[f_idx] as f32 * alpha + row[o_idx] as f32 * inv).round() as u8;
            row[o_idx + 1] =
                (fg_raw[f_idx + 1] as f32 * alpha + row[o_idx + 1] as f32 * inv).round() as u8;
            row[o_idx + 2] =
                (fg_raw[f_idx + 2] as f32 * alpha + row[o_idx + 2] as f32 * inv).round() as u8;
        }
    });
}

fn crop_placed_to_canvas(fg: &RgbaImage, placed: PlacedRect, tw: u32, th: u32) -> RgbaImage {
    let sx = (-placed.x).max(0) as u32;
    let sy = (-placed.y).max(0) as u32;
    let cw = tw.min(fg.width().saturating_sub(sx));
    let ch = th.min(fg.height().saturating_sub(sy));
    let cropped = image::imageops::crop_imm(fg, sx, sy, cw.max(1), ch.max(1)).to_image();
    if cropped.width() == tw && cropped.height() == th {
        cropped
    } else {
        image::imageops::resize(&cropped, tw, th, FilterType::Lanczos3)
    }
}
