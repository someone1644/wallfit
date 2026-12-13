use image::{imageops::FilterType, RgbaImage};
use rayon::prelude::*;

use super::ops::{
    apply_grain, apply_vignette, compute_placed_rect, cosine_smooth, fast_blur_rgba,
};
use super::types::{BlurParams, EdgeStyle};

/// Renders Ambient Blur Backdrop mode:
/// Cover-fits a fast-blurred, color-graded backdrop behind the sharp photo using either
/// Soft Feather melt or Elevated Card (rounded corners + soft drop shadow + hairline border).
pub fn render(
    src: &RgbaImage,
    target_w: u32,
    target_h: u32,
    offset_x: f32,
    offset_y: f32,
    scale: f32,
    params: &BlurParams,
    px_scale: f32,
) -> RgbaImage {
    let tw = target_w.max(1);
    let th = target_h.max(1);

    // 1. Cover-fit crop of source for the backdrop at 1/4 resolution for fast blur
    let bw = (tw / 4).max(48);
    let bh = (th / 4).max(48);
    let cover_crop = cover_crop_resize(src, bw, bh);
    let sigma = (params.blur_radius.clamp(2.0, 160.0) * px_scale * (bw.max(bh) as f32 / tw.max(th) as f32)).max(1.0);
    let blurred_small = fast_blur_rgba(&cover_crop, sigma);
    let mut canvas = image::imageops::resize(&blurred_small, tw, th, FilterType::Triangle);

    // 2. Apply brightness + saturation grading
    let bright_mul = (1.0 + params.brightness.clamp(-0.75, 0.5)).max(0.1);
    let sat = params.saturation.clamp(0.0, 2.2);
    canvas.as_mut().par_chunks_mut(4).for_each(|p| {
        let mut r = p[0] as f32 * bright_mul;
        let mut g = p[1] as f32 * bright_mul;
        let mut b = p[2] as f32 * bright_mul;
        let luma = 0.299 * r + 0.587 * g + 0.114 * b;
        r = luma + (r - luma) * sat;
        g = luma + (g - luma) * sat;
        b = luma + (b - luma) * sat;
        p[0] = r.round().clamp(0.0, 255.0) as u8;
        p[1] = g.round().clamp(0.0, 255.0) as u8;
        p[2] = b.round().clamp(0.0, 255.0) as u8;
    });

    apply_vignette(&mut canvas, params.vignette);
    apply_grain(&mut canvas, params.grain);

    // 3. Resize sharp foreground to placed rectangle
    let placed = compute_placed_rect(src.width(), src.height(), tw, th, offset_x, offset_y, scale);
    let fg = image::imageops::resize(src, placed.w, placed.h, FilterType::Lanczos3);

    match params.edge_style {
        EdgeStyle::SoftFeather => composite_soft_feather(&mut canvas, &fg, placed, params.feather),
        EdgeStyle::ElevatedCard => composite_elevated_card(&mut canvas, &fg, placed, params, px_scale),
    }

    canvas
}

fn cover_crop_resize(src: &RgbaImage, dst_w: u32, dst_h: u32) -> RgbaImage {
    let sw = src.width().max(1) as f32;
    let sh = src.height().max(1) as f32;
    let target_aspect = dst_w as f32 / dst_h.max(1) as f32;
    let src_aspect = sw / sh;

    let (cw, ch, cx, cy) = if src_aspect > target_aspect {
        let nw = (sh * target_aspect).round().clamp(1.0, sw) as u32;
        let x = ((sw - nw as f32) * 0.5).round() as u32;
        (nw, src.height(), x, 0)
    } else {
        let nh = (sw / target_aspect).round().clamp(1.0, sh) as u32;
        let y = ((sh - nh as f32) * 0.5).round() as u32;
        (src.width(), nh, 0, y)
    };

    let cropped = image::imageops::crop_imm(src, cx, cy, cw, ch).to_image();
    image::imageops::resize(&cropped, dst_w, dst_h, FilterType::Triangle)
}

fn composite_soft_feather(
    canvas: &mut RgbaImage,
    fg: &RgbaImage,
    placed: super::types::PlacedRect,
    feather: f32,
) {
    let tw = canvas.width() as usize;
    let fg_w = fg.width() as usize;
    let fg_h = fg.height() as usize;

    let f_frac = feather.clamp(0.0, 0.40);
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

fn composite_elevated_card(
    canvas: &mut RgbaImage,
    fg: &RgbaImage,
    placed: super::types::PlacedRect,
    params: &BlurParams,
    px_scale: f32,
) {
    let tw = canvas.width() as usize;
    let th = canvas.height() as usize;
    let fg_w = fg.width() as f32;
    let fg_h = fg.height() as f32;

    // Scale corner radius proportionally to card size
    let size_factor = (fg_w.min(fg_h) / px_scale / 900.0).max(0.35);
    let rad = (params.corner_radius.clamp(0.0, 120.0) * size_factor * px_scale)
        .min(fg_w * 0.45)
        .min(fg_h * 0.45);

    let shadow_strength = params.shadow.clamp(0.0, 1.0);
    let shadow_spread = (fg_w.min(fg_h) * 0.08 * shadow_strength).max(4.0);
    let shadow_dy = shadow_spread * 0.28;

    let half_w = fg_w * 0.5;
    let half_h = fg_h * 0.5;
    let cx = placed.x as f32 + half_w;
    let cy = placed.y as f32 + half_h;

    let fg_raw = fg.as_raw();
    let fg_wu = fg.width() as usize;
    let fg_hu = fg.height() as usize;

    canvas.as_mut().par_chunks_mut(tw * 4).enumerate().for_each(|(ty, row)| {
        if ty >= th {
            return;
        }
        for tx in 0..tw {
            let o_idx = tx * 4;

            // Shadow SDF offset downward
            if shadow_strength > 0.01 {
                let sd_s = rounded_box_sdf(
                    tx as f32 + 0.5 - cx,
                    ty as f32 + 0.5 - (cy + shadow_dy),
                    half_w,
                    half_h,
                    rad,
                );
                if sd_s > -2.0 && sd_s < shadow_spread * 2.2 {
                    let t = (sd_s.max(0.0) / (shadow_spread * 1.4)).clamp(0.0, 1.0);
                    let falloff = (1.0 - t).powf(2.2) * 0.68 * shadow_strength;
                    let keep = 1.0 - falloff;
                    row[o_idx] = (row[o_idx] as f32 * keep).round() as u8;
                    row[o_idx + 1] = (row[o_idx + 1] as f32 * keep).round() as u8;
                    row[o_idx + 2] = (row[o_idx + 2] as f32 * keep).round() as u8;
                }
            }

            let fx = tx as i32 - placed.x;
            let fy = ty as i32 - placed.y;
            if fx < 0 || fx >= fg_wu as i32 || fy < 0 || fy >= fg_hu as i32 {
                continue;
            }

            let sd = rounded_box_sdf(tx as f32 + 0.5 - cx, ty as f32 + 0.5 - cy, half_w, half_h, rad);
            let aa_alpha = (0.5 - sd).clamp(0.0, 1.0);
            if aa_alpha <= 0.0 {
                continue;
            }

            let f_idx = (fy as usize * fg_wu + fx as usize) * 4;
            let mut r = fg_raw[f_idx] as f32;
            let mut g = fg_raw[f_idx + 1] as f32;
            let mut b = fg_raw[f_idx + 2] as f32;

            // Optional crisp 1.5px translucent hairline rim
            if params.border && sd > -1.8 && sd <= 0.5 {
                let rim = 0.24;
                r = r * (1.0 - rim) + 255.0 * rim;
                g = g * (1.0 - rim) + 255.0 * rim;
                b = b * (1.0 - rim) + 255.0 * rim;
            }

            let alpha = aa_alpha * (fg_raw[f_idx + 3] as f32 / 255.0);
            let inv = 1.0 - alpha;
            row[o_idx] = (r * alpha + row[o_idx] as f32 * inv).round() as u8;
            row[o_idx + 1] = (g * alpha + row[o_idx + 1] as f32 * inv).round() as u8;
            row[o_idx + 2] = (b * alpha + row[o_idx + 2] as f32 * inv).round() as u8;
        }
    });
}

#[inline]
fn rounded_box_sdf(px: f32, py: f32, half_w: f32, half_h: f32, r: f32) -> f32 {
    let qx = px.abs() - (half_w - r);
    let qy = py.abs() - (half_h - r);
    let out_dist = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    let in_dist = qx.max(qy).min(0.0);
    out_dist + in_dist - r
}
