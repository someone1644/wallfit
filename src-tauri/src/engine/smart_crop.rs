use image::{imageops::FilterType, RgbaImage};

use super::ops::{compute_saliency_map, decode_protect_mask, resize_max_dim};

/// Finds optimal normalized (offset_x, offset_y) in [-1.0, 1.0] for cover-cropping `src`
/// to `target_w x target_h` using saliency + optional Protect Subject mask.
pub fn compute_auto_crop_offset(
    src: &RgbaImage,
    target_w: u32,
    target_h: u32,
    mask_b64: &Option<String>,
) -> (f32, f32) {
    let small = resize_max_dim(src, 160, FilterType::Triangle);
    let sw = small.width().max(1) as usize;
    let sh = small.height().max(1) as usize;

    let sal = compute_saliency_map(&small);
    let mask = decode_protect_mask(mask_b64, sw as u32, sh as u32);

    // Combined importance grid
    let mut importance = vec![0.0f64; sw * sh];
    for i in 0..(sw * sh) {
        let m = mask
            .as_ref()
            .map(|v| if v[i] > 24 { 4.0 } else { 0.0 })
            .unwrap_or(0.0);
        importance[i] = sal[i] as f64 + m;
    }

    // Build 2D prefix sum (summed-area table)
    let stride = sw + 1;
    let mut sat = vec![0.0f64; (sw + 1) * (sh + 1)];
    for y in 0..sh {
        let mut row_acc = 0.0f64;
        for x in 0..sw {
            row_acc += importance[y * sw + x];
            sat[(y + 1) * stride + (x + 1)] = sat[y * stride + (x + 1)] + row_acc;
        }
    }

    let rect_sum = |x0: usize, y0: usize, x1: usize, y1: usize| -> f64 {
        sat[y1 * stride + x1] - sat[y0 * stride + x1] - sat[y1 * stride + x0]
            + sat[y0 * stride + x0]
    };

    let target_aspect = target_w.max(1) as f32 / target_h.max(1) as f32;
    let src_aspect = sw as f32 / sh as f32;

    if (src_aspect - target_aspect).abs() < 0.02 {
        return (0.0, 0.0);
    }

    // Cover-crop window in `small` coordinates
    let (win_w, win_h) = if src_aspect > target_aspect {
        let ww = ((sh as f32 * target_aspect).round() as usize).clamp(1, sw);
        (ww, sh)
    } else {
        let wh = ((sw as f32 / target_aspect).round() as usize).clamp(1, sh);
        (sw, wh)
    };

    let max_x = sw.saturating_sub(win_w);
    let max_y = sh.saturating_sub(win_h);

    let mut best_x = max_x / 2;
    let mut best_y = max_y / 2;
    let mut best_score = f64::NEG_INFINITY;

    for y in 0..=max_y {
        for x in 0..=max_x {
            let s = rect_sum(x, y, x + win_w, y + win_h);
            if s > best_score {
                best_score = s;
                best_x = x;
                best_y = y;
            }
        }
    }

    // Map best cover window center back into normalized offset_x / offset_y relative to contain-fit scale
    // In cover mode, pan offset in [-1, 1] maps linearly across the slack!
    let ox = if max_x > 0 {
        ((best_x as f32 / max_x as f32) * 2.0 - 1.0) * 0.85
    } else {
        0.0
    };
    let oy = if max_y > 0 {
        ((best_y as f32 / max_y as f32) * 2.0 - 1.0) * 0.85
    } else {
        0.0
    };
    (ox, oy)
}

/// Renders Smart Crop: cover-fits the image to `(target_w, target_h)` using `offset_x`, `offset_y`, `scale`,
/// and resizes with high-quality Lanczos3 resampling.
pub fn render(
    src: &RgbaImage,
    target_w: u32,
    target_h: u32,
    offset_x: f32,
    offset_y: f32,
    scale: f32,
) -> RgbaImage {
    let sw = src.width().max(1) as f32;
    let sh = src.height().max(1) as f32;
    let tw = target_w.max(1) as f32;
    let th = target_h.max(1) as f32;

    // Cover-fit base crop window in source pixel coordinates
    let cover_scale = (tw / sw).max(th / sh) * scale.clamp(1.0, 4.0);
    let crop_w = (tw / cover_scale).clamp(1.0, sw);
    let crop_h = (th / cover_scale).clamp(1.0, sh);

    let slack_x = (sw - crop_w).max(0.0);
    let slack_y = (sh - crop_h).max(0.0);

    // offset_x in [-1, 1] shifts the crop window across slack (negative offset shifts image left => window right, or direct intuitive pan)
    // Intuitive drag: dragging photo right (+offset_x) reveals left side of photo => crop window moves left!
    let t_x = (0.5 - offset_x.clamp(-1.0, 1.0) * 0.5).clamp(0.0, 1.0);
    let t_y = (0.5 - offset_y.clamp(-1.0, 1.0) * 0.5).clamp(0.0, 1.0);

    let x0 = (slack_x * t_x).round().clamp(0.0, (sw - crop_w).max(0.0)) as u32;
    let y0 = (slack_y * t_y).round().clamp(0.0, (sh - crop_h).max(0.0)) as u32;
    let cw = (crop_w.round() as u32).clamp(1, src.width() - x0);
    let ch = (crop_h.round() as u32).clamp(1, src.height() - y0);

    let cropped = image::imageops::crop_imm(src, x0, y0, cw, ch).to_image();
    image::imageops::resize(&cropped, target_w.max(1), target_h.max(1), FilterType::Lanczos3)
}
