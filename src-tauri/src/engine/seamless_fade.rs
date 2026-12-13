use image::{imageops::FilterType, RgbaImage};
use rayon::prelude::*;

use super::ops::{apply_vignette, compute_placed_rect, cosine_smooth, fast_blur_rgba};
use super::types::{PlacedRect, SeamlessParams};

/// Renders Seamless Edge / Gradient Fade mode:
/// Extrapolates inner border strips smoothly across exposed margins with bilinear corner blending,
/// applies ambient softness + vignette, and cosine-feathers the sharp photo on top.
pub fn render(
    src: &RgbaImage,
    target_w: u32,
    target_h: u32,
    offset_x: f32,
    offset_y: f32,
    scale: f32,
    params: &SeamlessParams,
) -> RgbaImage {
    let placed = compute_placed_rect(
        src.width(),
        src.height(),
        target_w,
        target_h,
        offset_x,
        offset_y,
        scale,
    );
    let fg = image::imageops::resize(src, placed.w, placed.h, FilterType::Lanczos3);
    composite_with_seamless_bg(&fg, placed, target_w, target_h, params)
}

/// Shared helper used by both `SeamlessFade` and `SeamCarve` (hybrid margin handoff).
pub fn composite_with_seamless_bg(
    fg: &RgbaImage,
    placed: PlacedRect,
    target_w: u32,
    target_h: u32,
    params: &SeamlessParams,
) -> RgbaImage {
    let fg_w = fg.width() as usize;
    let fg_h = fg.height() as usize;
    let tw = target_w.max(1) as usize;
    let th = target_h.max(1) as usize;

    let sample_depth_x = ((fg_w as f32 * params.sample_depth.clamp(0.02, 0.25)).round() as usize).clamp(2, fg_w.max(2)).min(fg_w);
    let sample_depth_y = ((fg_h as f32 * params.sample_depth.clamp(0.02, 0.25)).round() as usize).clamp(2, fg_h.max(2)).min(fg_h);

    // Average inner strips along all four edges
    let mut left_strip = vec![[0.0f32; 3]; fg_h];
    let mut right_strip = vec![[0.0f32; 3]; fg_h];
    for y in 0..fg_h {
        let mut lr = [0.0f32; 3];
        let mut rr = [0.0f32; 3];
        let mut lw = 0.0f32;
        let mut rw = 0.0f32;
        for dx in 0..sample_depth_x {
            let w = 1.0 - (dx as f32 / sample_depth_x as f32) * 0.65;
            let lp = fg.get_pixel(dx as u32, y as u32).0;
            let rp = fg.get_pixel((fg_w - 1 - dx) as u32, y as u32).0;
            for c in 0..3 {
                lr[c] += lp[c] as f32 * w;
                rr[c] += rp[c] as f32 * w;
            }
            lw += w;
            rw += w;
        }
        for c in 0..3 {
            left_strip[y][c] = lr[c] / lw.max(1.0);
            right_strip[y][c] = rr[c] / rw.max(1.0);
        }
    }

    let mut top_strip = vec![[0.0f32; 3]; fg_w];
    let mut bot_strip = vec![[0.0f32; 3]; fg_w];
    for x in 0..fg_w {
        let mut tr = [0.0f32; 3];
        let mut br = [0.0f32; 3];
        let mut tw_s = 0.0f32;
        let mut bw_s = 0.0f32;
        for dy in 0..sample_depth_y {
            let w = 1.0 - (dy as f32 / sample_depth_y as f32) * 0.65;
            let tp = fg.get_pixel(x as u32, dy as u32).0;
            let bp = fg.get_pixel(x as u32, (fg_h - 1 - dy) as u32).0;
            for c in 0..3 {
                tr[c] += tp[c] as f32 * w;
                br[c] += bp[c] as f32 * w;
            }
            tw_s += w;
            bw_s += w;
        }
        for c in 0..3 {
            top_strip[x][c] = tr[c] / tw_s.max(1.0);
            bot_strip[x][c] = br[c] / bw_s.max(1.0);
        }
    }

    // Smooth strips along their tangent to prevent streaky lines
    let smooth_rad_y = (fg_h / 24).clamp(3, 40);
    let smooth_rad_x = (fg_w / 24).clamp(3, 40);
    let left_strip = smooth_strip(&left_strip, smooth_rad_y);
    let right_strip = smooth_strip(&right_strip, smooth_rad_y);
    let top_strip = smooth_strip(&top_strip, smooth_rad_x);
    let bot_strip = smooth_strip(&bot_strip, smooth_rad_x);

    // Work on downsampled background (4x smaller) then blur + upscale for smoothness & speed
    let bg_scale = 4usize;
    let bw = (tw / bg_scale).max(32);
    let bh = (th / bg_scale).max(32);
    let mut bg_small = vec![0u8; bw * bh * 4];

    let px0 = placed.x as f32;
    let py0 = placed.y as f32;
    let px1 = (placed.x + placed.w as i32 - 1) as f32;
    let py1 = (placed.y + placed.h as i32 - 1) as f32;

    bg_small.par_chunks_mut(bw * 4).enumerate().for_each(|(by, row)| {
        let ty = (by as f32 + 0.5) * (th as f32 / bh as f32);
        let sy = ((ty - py0).round() as isize).clamp(0, fg_h as isize - 1) as usize;
        let dy_out = if ty < py0 {
            py0 - ty
        } else if ty > py1 {
            ty - py1
        } else {
            0.0
        };
        let v_strip = if ty < py0 { &top_strip } else { &bot_strip };

        for bx in 0..bw {
            let tx = (bx as f32 + 0.5) * (tw as f32 / bw as f32);
            let sx = ((tx - px0).round() as isize).clamp(0, fg_w as isize - 1) as usize;
            let dx_out = if tx < px0 {
                px0 - tx
            } else if tx > px1 {
                tx - px1
            } else {
                0.0
            };
            let h_strip = if tx < px0 { &left_strip } else { &right_strip };

            let c_h = h_strip[sy];
            let c_v = v_strip[sx];

            // Blend smoothly between horizontal & vertical edge extrapolation at corners
            let rgb = if dx_out > 0.0 && dy_out > 0.0 {
                let wx = dx_out + 1.0;
                let wy = dy_out + 1.0;
                let sum = wx + wy;
                [
                    (c_h[0] * wx + c_v[0] * wy) / sum,
                    (c_h[1] * wx + c_v[1] * wy) / sum,
                    (c_h[2] * wx + c_v[2] * wy) / sum,
                ]
            } else if dx_out > 0.0 {
                c_h
            } else if dy_out > 0.0 {
                c_v
            } else {
                // Behind the foreground photo: average nearest edges for feather backing
                let d_left = (tx - px0).max(0.0);
                let d_right = (px1 - tx).max(0.0);
                let d_top = (ty - py0).max(0.0);
                let d_bot = (py1 - ty).max(0.0);
                let min_x = d_left.min(d_right);
                let min_y = d_top.min(d_bot);
                if min_x < min_y {
                    if d_left < d_right { left_strip[sy] } else { right_strip[sy] }
                } else if d_top < d_bot {
                    top_strip[sx]
                } else {
                    bot_strip[sx]
                }
            };

            let idx = bx * 4;
            row[idx] = rgb[0].round().clamp(0.0, 255.0) as u8;
            row[idx + 1] = rgb[1].round().clamp(0.0, 255.0) as u8;
            row[idx + 2] = rgb[2].round().clamp(0.0, 255.0) as u8;
            row[idx + 3] = 255;
        }
    });

    let bg_img_small = RgbaImage::from_raw(bw as u32, bh as u32, bg_small)
        .unwrap_or_else(|| RgbaImage::new(bw as u32, bh as u32));
    let blur_sigma = (params.softness.clamp(0.0, 1.0) * (bw.max(bh) as f32 * 0.08)).max(1.5);
    let blurred_small = fast_blur_rgba(&bg_img_small, blur_sigma);
    let mut canvas = image::imageops::resize(&blurred_small, target_w, target_h, FilterType::Triangle);

    apply_vignette(&mut canvas, params.vignette);

    // Composite foreground with cosine-feathered borders on any edge exposed inside the canvas
    let feather_frac = params.feather.clamp(0.0, 0.45);
    let fw_px = (fg_w as f32 * feather_frac).max(0.0);
    let fh_px = (fg_h as f32 * feather_frac).max(0.0);

    let left_exposed = placed.x > 0;
    let right_exposed = placed.x + (placed.w as i32) < target_w as i32;
    let top_exposed = placed.y > 0;
    let bot_exposed = placed.y + (placed.h as i32) < target_h as i32;

    let fg_raw = fg.as_raw();
    let out_raw = canvas.as_mut();

    out_raw.par_chunks_mut(tw * 4).enumerate().for_each(|(ty, row)| {
        let fy = ty as i32 - placed.y;
        if fy < 0 || fy >= fg_h as i32 {
            return;
        }
        let fy_u = fy as usize;
        let ay = {
            let mut a = 1.0f32;
            if fh_px > 1.0 {
                if top_exposed && (fy as f32) < fh_px {
                    a = a.min(cosine_smooth(fy as f32 / fh_px));
                }
                if bot_exposed && ((fg_h as i32 - 1 - fy) as f32) < fh_px {
                    a = a.min(cosine_smooth(((fg_h as i32 - 1 - fy) as f32) / fh_px));
                }
            }
            a
        };

        for tx in 0..tw {
            let fx = tx as i32 - placed.x;
            if fx < 0 || fx >= fg_w as i32 {
                continue;
            }
            let fx_u = fx as usize;
            let mut ax = 1.0f32;
            if fw_px > 1.0 {
                if left_exposed && (fx as f32) < fw_px {
                    ax = ax.min(cosine_smooth(fx as f32 / fw_px));
                }
                if right_exposed && ((fg_w as i32 - 1 - fx) as f32) < fw_px {
                    ax = ax.min(cosine_smooth(((fg_w as i32 - 1 - fx) as f32) / fw_px));
                }
            }
            let f_idx = (fy_u * fg_w + fx_u) * 4;
            let alpha = ax.min(ay) * (fg_raw[f_idx + 3] as f32 / 255.0);
            let inv = 1.0 - alpha;
            let o_idx = tx * 4;
            row[o_idx] = (fg_raw[f_idx] as f32 * alpha + row[o_idx] as f32 * inv).round() as u8;
            row[o_idx + 1] =
                (fg_raw[f_idx + 1] as f32 * alpha + row[o_idx + 1] as f32 * inv).round() as u8;
            row[o_idx + 2] =
                (fg_raw[f_idx + 2] as f32 * alpha + row[o_idx + 2] as f32 * inv).round() as u8;
            row[o_idx + 3] = 255;
        }
    });

    canvas
}

fn smooth_strip(strip: &[[f32; 3]], radius: usize) -> Vec<[f32; 3]> {
    let n = strip.len();
    if n == 0 || radius == 0 {
        return strip.to_vec();
    }
    let mut out = vec![[0.0f32; 3]; n];
    for i in 0..n {
        let lo = i.saturating_sub(radius);
        let hi = (i + radius).min(n - 1);
        let count = (hi - lo + 1) as f32;
        let mut sum = [0.0f32; 3];
        for j in lo..=hi {
            sum[0] += strip[j][0];
            sum[1] += strip[j][1];
            sum[2] += strip[j][2];
        }
        out[i] = [sum[0] / count, sum[1] / count, sum[2] / count];
    }
    out
}
