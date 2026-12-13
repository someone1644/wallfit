use std::io::Cursor;

use base64::Engine as _;
use image::{
    imageops::FilterType, metadata::Orientation, DynamicImage, ImageDecoder, ImageReader, Rgba,
    RgbaImage,
};
use rayon::prelude::*;

use super::types::PlacedRect;

/// Decodes raw image bytes and applies EXIF orientation so mobile photos are upright.
pub fn decode_with_exif_orientation(bytes: &[u8]) -> Result<(RgbaImage, u8), String> {
    let reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| format!("Failed to guess image format: {e}"))?;

    let mut decoder = reader
        .into_decoder()
        .map_err(|e| format!("Failed to create image decoder: {e}"))?;

    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let orient_code = orientation_to_code(orientation);

    let mut img = DynamicImage::from_decoder(decoder)
        .map_err(|e| format!("Failed to decode image pixels: {e}"))?;
    img.apply_orientation(orientation);

    Ok((img.to_rgba8(), orient_code))
}

fn orientation_to_code(o: Orientation) -> u8 {
    match o {
        Orientation::NoTransforms => 1,
        Orientation::FlipHorizontal => 2,
        Orientation::Rotate180 => 3,
        Orientation::FlipVertical => 4,
        Orientation::Rotate90FlipH => 5,
        Orientation::Rotate90 => 6,
        Orientation::Rotate270FlipH => 7,
        Orientation::Rotate270 => 8,
    }
}

/// Computes normalized contain-fit placement rectangle for the source on the target canvas.
pub fn compute_placed_rect(
    src_w: u32,
    src_h: u32,
    target_w: u32,
    target_h: u32,
    offset_x: f32,
    offset_y: f32,
    scale: f32,
) -> PlacedRect {
    let sw = src_w.max(1) as f32;
    let sh = src_h.max(1) as f32;
    let tw = target_w.max(1) as f32;
    let th = target_h.max(1) as f32;

    let base_scale = (tw / sw).min(th / sh);
    let clamped_scale = scale.clamp(0.20, 4.0);
    let w = (sw * base_scale * clamped_scale).round().max(1.0) as u32;
    let h = (sh * base_scale * clamped_scale).round().max(1.0) as u32;

    let cx = tw * 0.5 + offset_x.clamp(-1.5, 1.5) * tw * 0.5;
    let cy = th * 0.5 + offset_y.clamp(-1.5, 1.5) * th * 0.5;

    let x = (cx - w as f32 * 0.5).round() as i32;
    let y = (cy - h as f32 * 0.5).round() as i32;

    PlacedRect { x, y, w, h }
}

/// Resizes an image to fit within `max_dim` while preserving aspect ratio.
pub fn resize_max_dim(img: &RgbaImage, max_dim: u32, filter: FilterType) -> RgbaImage {
    let (w, h) = img.dimensions();
    let max_side = w.max(h);
    if max_side <= max_dim || max_dim == 0 {
        return img.clone();
    }
    let ratio = max_dim as f32 / max_side as f32;
    let nw = ((w as f32 * ratio).round() as u32).max(1);
    let nh = ((h as f32 * ratio).round() as u32).max(1);
    image::imageops::resize(img, nw, nh, filter)
}

/// Decodes an optional base64 PNG protection mask into `w * h` u8 intensities (`0..=255`).
pub fn decode_protect_mask(mask_b64: &Option<String>, w: u32, h: u32) -> Option<Vec<u8>> {
    let raw_b64 = mask_b64.as_ref()?.trim();
    if raw_b64.is_empty() {
        return None;
    }
    let payload = raw_b64
        .strip_prefix("data:image/png;base64,")
        .unwrap_or(raw_b64);
    let bytes = base64::engine::general_purpose::STANDARD.decode(payload).ok()?;
    let decoded = image::load_from_memory(&bytes).ok()?.to_rgba8();
    let resized = if decoded.width() != w || decoded.height() != h {
        image::imageops::resize(&decoded, w, h, FilterType::Triangle)
    } else {
        decoded
    };
    let mask: Vec<u8> = resized
        .pixels()
        .map(|p| p[0].max(p[3]))
        .collect();
    if mask.iter().any(|&v| v > 16) {
        Some(mask)
    } else {
        None
    }
}

/// Fast O(1)-per-pixel 3-pass separable box blur approximating a Gaussian blur.
pub fn fast_blur_rgba(img: &RgbaImage, sigma: f32) -> RgbaImage {
    let r = sigma.clamp(0.0, 200.0);
    if r < 0.8 {
        return img.clone();
    }
    let w = img.width() as usize;
    let h = img.height() as usize;
    if w == 0 || h == 0 {
        return img.clone();
    }

    let boxes = boxes_for_gauss(r, 3);
    let mut src: Vec<u8> = img.as_raw().clone();
    let mut dst = vec![0u8; src.len()];

    for b in boxes {
        let radius = ((b - 1) / 2).max(0) as usize;
        if radius == 0 {
            continue;
        }
        box_blur_h(&src, &mut dst, w, h, radius);
        box_blur_v(&dst, &mut src, w, h, radius);
    }

    RgbaImage::from_raw(w as u32, h as u32, src).unwrap_or_else(|| img.clone())
}

fn boxes_for_gauss(sigma: f32, n: usize) -> [i32; 3] {
    let w_ideal = ((12.0 * sigma * sigma / n as f32) + 1.0).sqrt();
    let mut wl = w_ideal.floor() as i32;
    if wl % 2 == 0 {
        wl -= 1;
    }
    let wu = wl + 2;
    let m_ideal =
        (12.0 * sigma * sigma - (n as i32 * wl * wl) as f32 - (4 * n as i32 * wl) as f32 - 3.0 * n as f32)
            / (-4 * wl - 4) as f32;
    let m = m_ideal.round() as i32;
    let mut sizes = [wl; 3];
    for i in 0..3 {
        sizes[i] = if (i as i32) < m { wl } else { wu };
    }
    sizes
}

fn box_blur_h(src: &[u8], dst: &mut [u8], w: usize, h: usize, r: usize) {
    let iarr = 1.0f32 / (r + r + 1) as f32;
    dst.par_chunks_mut(w * 4).enumerate().for_each(|(y, out_row)| {
        let row = &src[y * w * 4..(y + 1) * w * 4];
        let fv = [
            row[0] as f32,
            row[1] as f32,
            row[2] as f32,
            row[3] as f32,
        ];
        let lv_idx = (w - 1) * 4;
        let lv = [
            row[lv_idx] as f32,
            row[lv_idx + 1] as f32,
            row[lv_idx + 2] as f32,
            row[lv_idx + 3] as f32,
        ];

        let mut val = [
            (r + 1) as f32 * fv[0],
            (r + 1) as f32 * fv[1],
            (r + 1) as f32 * fv[2],
            (r + 1) as f32 * fv[3],
        ];
        for j in 0..r {
            let idx = j.min(w - 1) * 4;
            for c in 0..4 {
                val[c] += row[idx + c] as f32;
            }
        }

        for x in 0..w {
            let ri = (x + r).min(w - 1) * 4;
            let li = if x > r { Some((x - r - 1) * 4) } else { None };
            for c in 0..4 {
                let add = if x + r < w { row[ri + c] as f32 } else { lv[c] };
                let sub = match li {
                    Some(idx) => row[idx + c] as f32,
                    None => fv[c],
                };
                val[c] += add - sub;
                out_row[x * 4 + c] = (val[c] * iarr).round().clamp(0.0, 255.0) as u8;
            }
        }
    });
}

fn box_blur_v(src: &[u8], dst: &mut [u8], w: usize, h: usize, r: usize) {
    let iarr = 1.0f32 / (r + r + 1) as f32;
    let stride = w * 4;
    // Process column bands in parallel
    let cols_per_chunk = 64.min(w).max(1);
    let mut col_bufs: Vec<Vec<u8>> = (0..w)
        .into_par_iter()
        .map(|x| {
            let mut col = vec![0u8; h * 4];
            let base = x * 4;
            let fv = [
                src[base] as f32,
                src[base + 1] as f32,
                src[base + 2] as f32,
                src[base + 3] as f32,
            ];
            let lv_off = (h - 1) * stride + base;
            let lv = [
                src[lv_off] as f32,
                src[lv_off + 1] as f32,
                src[lv_off + 2] as f32,
                src[lv_off + 3] as f32,
            ];
            let mut val = [
                (r + 1) as f32 * fv[0],
                (r + 1) as f32 * fv[1],
                (r + 1) as f32 * fv[2],
                (r + 1) as f32 * fv[3],
            ];
            for j in 0..r {
                let off = j.min(h - 1) * stride + base;
                for c in 0..4 {
                    val[c] += src[off + c] as f32;
                }
            }
            for y in 0..h {
                for c in 0..4 {
                    let add = if y + r < h {
                        src[(y + r) * stride + base + c] as f32
                    } else {
                        lv[c]
                    };
                    let sub = if y > r {
                        src[(y - r - 1) * stride + base + c] as f32
                    } else {
                        fv[c]
                    };
                    val[c] += add - sub;
                    col[y * 4 + c] = (val[c] * iarr).round().clamp(0.0, 255.0) as u8;
                }
            }
            col
        })
        .collect();

    let _ = cols_per_chunk;
    dst.par_chunks_mut(stride).enumerate().for_each(|(y, out_row)| {
        let off = y * 4;
        for (x, col) in col_bufs.iter().enumerate() {
            out_row[x * 4..x * 4 + 4].copy_from_slice(&col[off..off + 4]);
        }
    });
    col_bufs.clear();
}

/// Computes normalized [0, 1] saliency combining Achanta color contrast, gradient energy, and center prior.
pub fn compute_saliency_map(img: &RgbaImage) -> Vec<f32> {
    let w = img.width() as usize;
    let h = img.height() as usize;
    if w == 0 || h == 0 {
        return Vec::new();
    }

    // Smooth lightly to suppress sensor noise
    let blurred = fast_blur_rgba(img, (w.min(h) as f32 * 0.015).clamp(1.0, 6.0));
    let raw = blurred.as_raw();
    let orig = img.as_raw();

    // Average color along outer 10% border as background prior
    let bx = (w / 10).max(1);
    let by = (h / 10).max(1);
    let mut sum_r = 0.0f64;
    let mut sum_g = 0.0f64;
    let mut sum_b = 0.0f64;
    let mut count = 0u64;
    for y in 0..h {
        for x in 0..w {
            if x < bx || x >= w - bx || y < by || y >= h - by {
                let idx = (y * w + x) * 4;
                sum_r += raw[idx] as f64;
                sum_g += raw[idx + 1] as f64;
                sum_b += raw[idx + 2] as f64;
                count += 1;
            }
        }
    }
    let inv = 1.0 / (count.max(1) as f64);
    let bg_r = (sum_r * inv) as f32;
    let bg_g = (sum_g * inv) as f32;
    let bg_b = (sum_b * inv) as f32;

    let mut sal = vec![0.0f32; w * h];
    sal.par_chunks_mut(w).enumerate().for_each(|(y, row_out)| {
        let ym = y.saturating_sub(1);
        let yp = (y + 1).min(h - 1);
        let ny = (y as f32 / h.max(1) as f32) - 0.5;
        for x in 0..w {
            let xm = x.saturating_sub(1);
            let xp = (x + 1).min(w - 1);
            let idx = (y * w + x) * 4;

            let dr = raw[idx] as f32 - bg_r;
            let dg = raw[idx + 1] as f32 - bg_g;
            let db = raw[idx + 2] as f32 - bg_b;
            let color_contrast = (dr * dr + dg * dg + db * db).sqrt() / 442.0;

            let l_idx = (y * w + xm) * 4;
            let r_idx = (y * w + xp) * 4;
            let u_idx = (ym * w + x) * 4;
            let d_idx = (yp * w + x) * 4;

            let gx = (orig[r_idx] as f32 - orig[l_idx] as f32).abs()
                + (orig[r_idx + 1] as f32 - orig[l_idx + 1] as f32).abs()
                + (orig[r_idx + 2] as f32 - orig[l_idx + 2] as f32).abs();
            let gy = (orig[d_idx] as f32 - orig[u_idx] as f32).abs()
                + (orig[d_idx + 1] as f32 - orig[u_idx + 1] as f32).abs()
                + (orig[d_idx + 2] as f32 - orig[u_idx + 2] as f32).abs();
            let edge = ((gx + gy) / 765.0).min(1.0);

            let nx = (x as f32 / w.max(1) as f32) - 0.5;
            let center_prior = (-((nx * nx + ny * ny) * 2.5)).exp();

            row_out[x] = (0.50 * color_contrast + 0.35 * edge + 0.15 * center_prior).min(1.0);
        }
    });

    let max_val = sal.iter().copied().fold(0.0001f32, f32::max);
    for v in &mut sal {
        *v = (*v / max_val).clamp(0.0, 1.0);
    }
    sal
}

/// Applies radial dark vignette across an image in place.
pub fn apply_vignette(img: &mut RgbaImage, strength: f32) {
    let s = strength.clamp(0.0, 1.0);
    if s <= 0.001 {
        return;
    }
    let w = img.width() as f32;
    let h = img.height() as f32;
    let raw = img.as_mut();
    let row_bytes = (w as usize) * 4;

    raw.par_chunks_mut(row_bytes).enumerate().for_each(|(y, row)| {
        let ny = (y as f32 / h.max(1.0)) * 2.0 - 1.0;
        for x in 0..(w as usize) {
            let nx = (x as f32 / w.max(1.0)) * 2.0 - 1.0;
            let dist2 = (nx * nx + ny * ny) * 0.5;
            let factor = (1.0 - s * 0.65 * dist2.powf(1.25)).clamp(0.15, 1.0);
            let idx = x * 4;
            row[idx] = (row[idx] as f32 * factor).round() as u8;
            row[idx + 1] = (row[idx + 1] as f32 * factor).round() as u8;
            row[idx + 2] = (row[idx + 2] as f32 * factor).round() as u8;
        }
    });
}

/// Applies subtle film grain in place.
pub fn apply_grain(img: &mut RgbaImage, amount: f32) {
    let a = amount.clamp(0.0, 0.25);
    if a <= 0.001 {
        return;
    }
    let w = img.width() as usize;
    let raw = img.as_mut();
    let scale = a * 90.0;
    raw.par_chunks_mut(w * 4).enumerate().for_each(|(y, row)| {
        for x in 0..w {
            let n = hash01(x as u32, y as u32, 0x9e37_79b9) - 0.5;
            let delta = n * scale;
            let idx = x * 4;
            for c in 0..3 {
                row[idx + c] = (row[idx + c] as f32 + delta).round().clamp(0.0, 255.0) as u8;
            }
        }
    });
}

/// Applies subtle unsharp mask to restore crispness after resampling.
pub fn apply_unsharp_mask(img: &mut RgbaImage, amount: f32) {
    let a = amount.clamp(0.0, 1.5);
    if a <= 0.01 {
        return;
    }
    let blurred = fast_blur_rgba(img, 1.15);
    let blur_raw = blurred.as_raw();
    let raw = img.as_mut();
    raw.par_chunks_mut(4)
        .zip(blur_raw.par_chunks(4))
        .for_each(|(p, b)| {
            for c in 0..3 {
                let v = p[c] as f32 + a * (p[c] as f32 - b[c] as f32);
                p[c] = v.round().clamp(0.0, 255.0) as u8;
            }
        });
}

/// Applies triangular-PDF dithering (+/- 1 LSB) to eliminate 8-bit gradient banding.
pub fn apply_dither(img: &mut RgbaImage) {
    let w = img.width() as usize;
    let raw = img.as_mut();
    raw.par_chunks_mut(w * 4).enumerate().for_each(|(y, row)| {
        for x in 0..w {
            let n1 = hash01(x as u32, y as u32, 0x85eb_ca6b);
            let n2 = hash01(x as u32, y as u32, 0xc2b2_ae35);
            let tri = (n1 - n2) * 1.1; // [-1.1, +1.1]
            let idx = x * 4;
            for c in 0..3 {
                row[idx + c] = (row[idx + c] as f32 + tri).round().clamp(0.0, 255.0) as u8;
            }
        }
    });
}

#[inline]
pub fn hash01(x: u32, y: u32, seed: u32) -> f32 {
    let mut h = x.wrapping_mul(374761393)
        ^ y.wrapping_mul(668265263)
        ^ seed.wrapping_mul(2246822519);
    h = (h ^ (h >> 13)).wrapping_mul(1274126177);
    h ^= h >> 16;
    (h & 0x00ff_ffff) as f32 / 16777215.0
}

#[inline]
pub fn cosine_smooth(t: f32) -> f32 {
    let c = t.clamp(0.0, 1.0);
    0.5 - 0.5 * (std::f32::consts::PI * c).cos()
}

#[inline]
pub fn sample_bilinear(img: &RgbaImage, fx: f32, fy: f32) -> Rgba<u8> {
    let w = img.width() as i32;
    let h = img.height() as i32;
    if w <= 0 || h <= 0 {
        return Rgba([0, 0, 0, 255]);
    }
    let x0 = (fx.floor() as i32).clamp(0, w - 1);
    let y0 = (fy.floor() as i32).clamp(0, h - 1);
    let x1 = (x0 + 1).clamp(0, w - 1);
    let y1 = (y0 + 1).clamp(0, h - 1);
    let dx = (fx - x0 as f32).clamp(0.0, 1.0);
    let dy = (fy - y0 as f32).clamp(0.0, 1.0);

    let p00 = img.get_pixel(x0 as u32, y0 as u32).0;
    let p10 = img.get_pixel(x1 as u32, y0 as u32).0;
    let p01 = img.get_pixel(x0 as u32, y1 as u32).0;
    let p11 = img.get_pixel(x1 as u32, y1 as u32).0;

    let mut out = [0u8; 4];
    for c in 0..4 {
        let top = p00[c] as f32 * (1.0 - dx) + p10[c] as f32 * dx;
        let bot = p01[c] as f32 * (1.0 - dx) + p11[c] as f32 * dx;
        out[c] = (top * (1.0 - dy) + bot * dy).round().clamp(0.0, 255.0) as u8;
    }
    Rgba(out)
}
