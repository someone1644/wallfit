use image::{imageops::FilterType, RgbaImage};

use super::ops::{compute_placed_rect, compute_saliency_map, decode_protect_mask};
use super::seamless_fade;
use super::types::{PlacedRect, SeamParams, SeamlessParams};

/// Renders Subject-Protected Forward-Energy Seam Carving:
/// Retargets background seams along the required axis while locking user-masked subjects
/// (`Protect Subject` brush) and auto-detected salient subjects. Supports hybrid handoff
/// to Seamless Fade above `max_stretch` so extreme 9:16 <-> 16:9 conversions never tear.
pub fn render(
    src: &RgbaImage,
    target_w: u32,
    target_h: u32,
    offset_x: f32,
    offset_y: f32,
    scale: f32,
    mask_b64: &Option<String>,
    params: &SeamParams,
    is_preview: bool,
) -> RgbaImage {
    let tw = target_w.max(1);
    let th = target_h.max(1);

    // Work at capped resolution so DP seam carving stays interactive on mobile & desktop
    let work_cap = if is_preview { 420u32 } else { 880u32 };
    let ratio = (work_cap as f32 / tw.max(th) as f32).min(1.0);
    let work_tw = ((tw as f32 * ratio).round() as u32).max(24);
    let work_th = ((th as f32 * ratio).round() as u32).max(24);

    let base_placed = compute_placed_rect(src.width(), src.height(), work_tw, work_th, 0.0, 0.0, 1.0);
    let mut work_img = image::imageops::resize(src, base_placed.w, base_placed.h, FilterType::Triangle);

    // Build per-pixel protection penalty array aligned to `work_img`
    let mut protect_map = build_protect_map(&work_img, mask_b64, params);

    // Determine target retarget dimensions (applying hybrid max_stretch cap if enabled)
    let stretch_cap = if params.hybrid_fade {
        params.max_stretch.clamp(1.05, 3.5)
    } else {
        10.0
    };

    let goal_w = if work_tw >= base_placed.w {
        let max_w = (base_placed.w as f32 * stretch_cap).round() as u32;
        work_tw.min(max_w).max(base_placed.w)
    } else {
        work_tw.max((base_placed.w as f32 / stretch_cap).round() as u32).max(16)
    };

    let goal_h = if work_th >= base_placed.h {
        let max_h = (base_placed.h as f32 * stretch_cap).round() as u32;
        work_th.min(max_h).max(base_placed.h)
    } else {
        work_th.max((base_placed.h as f32 / stretch_cap).round() as u32).max(16)
    };

    // 1. Retarget horizontally if needed
    if goal_w != work_img.width() {
        let (next_img, next_prot) = retarget_vertical_seams(work_img, protect_map, goal_w);
        work_img = next_img;
        protect_map = next_prot;
    }

    // 2. Retarget vertically via transpose -> vertical seam carve -> transpose back
    if goal_h != work_img.height() {
        let (t_img, t_prot) = transpose_img_and_prot(&work_img, &protect_map);
        let (t_next, next_prot_t) = retarget_vertical_seams(t_img, t_prot, goal_h);
        let (back_img, _) = transpose_img_and_prot(&t_next, &next_prot_t);
        work_img = back_img;
    }

    // Upscale retargeted image proportionally to full target canvas
    let full_retarget_w = ((work_img.width() as f32 / work_tw as f32) * tw as f32)
        .round()
        .clamp(1.0, tw as f32 * 2.0) as u32;
    let full_retarget_h = ((work_img.height() as f32 / work_th as f32) * th as f32)
        .round()
        .clamp(1.0, th as f32 * 2.0) as u32;

    let retarget_full = if full_retarget_w == tw && full_retarget_h == th && scale <= 1.01 && offset_x.abs() < 0.01 && offset_y.abs() < 0.01 {
        image::imageops::resize(&work_img, tw, th, FilterType::Lanczos3)
    } else {
        // Apply user pan/zoom + seamless fade handoff if hybrid cap left any margins
        let placed = compute_placed_rect(
            full_retarget_w,
            full_retarget_h,
            tw,
            th,
            offset_x,
            offset_y,
            scale,
        );
        let fg = image::imageops::resize(&work_img, placed.w, placed.h, FilterType::Lanczos3);
        if placed.x <= 0
            && placed.y <= 0
            && placed.x + placed.w as i32 >= tw as i32
            && placed.y + placed.h as i32 >= th as i32
        {
            crop_to_canvas(&fg, placed, tw, th)
        } else {
            let fade_params = SeamlessParams {
                feather: params.feather,
                sample_depth: 0.07,
                softness: 0.45,
                vignette: 0.12,
            };
            seamless_fade::composite_with_seamless_bg(&fg, placed, tw, th, &fade_params)
        }
    };

    retarget_full
}

fn build_protect_map(img: &RgbaImage, mask_b64: &Option<String>, params: &SeamParams) -> Vec<f32> {
    let w = img.width();
    let h = img.height();
    let len = (w * h) as usize;
    let mut prot = vec![0.0f32; len];

    if params.auto_protect && params.saliency_weight > 0.01 {
        let sal = compute_saliency_map(img);
        let weight = params.saliency_weight.clamp(0.0, 1.0) * 320.0;
        for i in 0..len {
            prot[i] += sal[i] * weight;
        }
    }

    if let Some(mask) = decode_protect_mask(mask_b64, w, h) {
        for i in 0..len {
            if mask[i] > 24 {
                // Hard lock so seam carving never cuts through user-protected subjects
                prot[i] += 1_000_000.0;
            }
        }
    }

    prot
}

/// Core Rubinstein Forward-Energy vertical seam retargeter (removal or batched insertion).
/// Public within `engine` for direct unit-testing of mask invariance.
pub fn retarget_vertical_seams(
    mut img: RgbaImage,
    mut prot: Vec<f32>,
    target_w: u32,
) -> (RgbaImage, Vec<f32>) {
    let target = target_w.max(2);
    if target == img.width() {
        return (img, prot);
    }

    if target < img.width() {
        let remove_count = img.width() - target;
        for _ in 0..remove_count {
            if img.width() <= 2 {
                break;
            }
            let seam = find_min_forward_seam(&img, &prot);
            let (next_img, next_prot) = remove_vertical_seam(&img, &prot, &seam);
            img = next_img;
            prot = next_prot;
        }
        return (img, prot);
    }

    // Seam insertion in safe batches (max 25% of current width per round to avoid streak bands)
    let mut remaining = target - img.width();
    while remaining > 0 {
        let cur_w = img.width();
        let batch = remaining.min((cur_w / 4).max(1)) as usize;

        // Extract `batch` distinct seams, penalizing chosen seam pixels so seams spread naturally
        let mut temp_prot = prot.clone();
        let mut seams: Vec<Vec<usize>> = Vec::with_capacity(batch);
        let h = img.height() as usize;
        let w = cur_w as usize;

        for _ in 0..batch {
            let seam = find_min_forward_seam(&img, &temp_prot);
            for (y, &x) in seam.iter().enumerate() {
                if y < h && x < w {
                    temp_prot[y * w + x] += 15_000.0;
                    if x > 0 {
                        temp_prot[y * w + x - 1] += 3_000.0;
                    }
                    if x + 1 < w {
                        temp_prot[y * w + x + 1] += 3_000.0;
                    }
                }
            }
            seams.push(seam);
        }

        let (next_img, next_prot) = insert_vertical_seams(&img, &prot, &seams);
        img = next_img;
        prot = next_prot;
        remaining -= batch as u32;
    }

    (img, prot)
}

/// Computes optimal vertical seam using Rubinstein Forward Energy DP.
fn find_min_forward_seam(img: &RgbaImage, prot: &[f32]) -> Vec<usize> {
    let w = img.width() as usize;
    let h = img.height() as usize;
    if w == 0 || h == 0 {
        return Vec::new();
    }

    let raw = img.as_raw();
    let luma = |x: usize, y: usize| -> f32 {
        let idx = (y * w + x) * 4;
        0.299 * raw[idx] as f32 + 0.587 * raw[idx + 1] as f32 + 0.114 * raw[idx + 2] as f32
    };

    let mut dp = vec![0.0f32; w * h];
    let mut back = vec![0u8; w * h]; // 0 = left(x-1), 1 = center(x), 2 = right(x+1)

    for x in 0..w {
        let xl = x.saturating_sub(1);
        let xr = (x + 1).min(w - 1);
        let c_u = (luma(xr, 0) - luma(xl, 0)).abs();
        dp[x] = c_u + prot[x];
    }

    for y in 1..h {
        let row_off = y * w;
        let prev_off = (y - 1) * w;
        for x in 0..w {
            let xl = x.saturating_sub(1);
            let xr = (x + 1).min(w - 1);

            let l_xr_xl = (luma(xr, y) - luma(xl, y)).abs();
            let u_l = (luma(x, y - 1) - luma(xl, y)).abs();
            let u_r = (luma(x, y - 1) - luma(xr, y)).abs();

            let c_up = l_xr_xl;
            let c_left = l_xr_xl + u_l;
            let c_right = l_xr_xl + u_r;

            let mut best_cost = dp[prev_off + x] + c_up;
            let mut best_dir = 1u8;

            if x > 0 {
                let left_cost = dp[prev_off + x - 1] + c_left;
                if left_cost < best_cost {
                    best_cost = left_cost;
                    best_dir = 0;
                }
            }
            if x + 1 < w {
                let right_cost = dp[prev_off + x + 1] + c_right;
                if right_cost < best_cost {
                    best_cost = right_cost;
                    best_dir = 2;
                }
            }

            dp[row_off + x] = best_cost + prot[row_off + x];
            back[row_off + x] = best_dir;
        }
    }

    // Backtrack from lowest-cost bottom pixel
    let last_row = (h - 1) * w;
    let mut best_x = 0usize;
    let mut min_val = f32::INFINITY;
    for x in 0..w {
        if dp[last_row + x] < min_val {
            min_val = dp[last_row + x];
            best_x = x;
        }
    }

    let mut seam = vec![0usize; h];
    let mut cur_x = best_x;
    for y in (0..h).rev() {
        seam[y] = cur_x;
        if y > 0 {
            match back[y * w + cur_x] {
                0 => cur_x = cur_x.saturating_sub(1),
                2 => cur_x = (cur_x + 1).min(w - 1),
                _ => {}
            }
        }
    }
    seam
}

fn remove_vertical_seam(img: &RgbaImage, prot: &[f32], seam: &[usize]) -> (RgbaImage, Vec<f32>) {
    let w = img.width() as usize;
    let h = img.height() as usize;
    let new_w = w - 1;
    let raw = img.as_raw();

    let mut out_raw = vec![0u8; new_w * h * 4];
    let mut out_prot = vec![0.0f32; new_w * h];

    for y in 0..h {
        let sx = seam[y];
        let src_row = y * w;
        let dst_row = y * new_w;
        if sx > 0 {
            out_raw[dst_row * 4..(dst_row + sx) * 4]
                .copy_from_slice(&raw[src_row * 4..(src_row + sx) * 4]);
            out_prot[dst_row..dst_row + sx].copy_from_slice(&prot[src_row..src_row + sx]);
        }
        if sx + 1 < w {
            let tail = w - sx - 1;
            out_raw[(dst_row + sx) * 4..(dst_row + sx + tail) * 4]
                .copy_from_slice(&raw[(src_row + sx + 1) * 4..(src_row + w) * 4]);
            out_prot[dst_row + sx..dst_row + sx + tail]
                .copy_from_slice(&prot[src_row + sx + 1..src_row + w]);
        }
    }

    let next_img = RgbaImage::from_raw(new_w as u32, h as u32, out_raw)
        .unwrap_or_else(|| img.clone());
    (next_img, out_prot)
}

fn insert_vertical_seams(
    img: &RgbaImage,
    prot: &[f32],
    seams: &[Vec<usize>],
) -> (RgbaImage, Vec<f32>) {
    let w = img.width() as usize;
    let h = img.height() as usize;
    let k = seams.len();
    let new_w = w + k;
    let raw = img.as_raw();

    let mut out_raw = vec![0u8; new_w * h * 4];
    let mut out_prot = vec![0.0f32; new_w * h];

    let mut row_xs = Vec::with_capacity(k);
    for y in 0..h {
        row_xs.clear();
        for seam in seams {
            row_xs.push(seam[y]);
        }
        row_xs.sort_unstable();

        let mut seam_ptr = 0usize;
        let mut dx = 0usize;
        for x in 0..w {
            let src_idx = (y * w + x) * 4;
            let dst_idx = (y * new_w + dx) * 4;
            out_raw[dst_idx..dst_idx + 4].copy_from_slice(&raw[src_idx..src_idx + 4]);
            out_prot[y * new_w + dx] = prot[y * w + x];
            dx += 1;

            while seam_ptr < row_xs.len() && row_xs[seam_ptr] == x {
                // Insert interpolated pixel right of seam pixel
                let xn = (x + 1).min(w - 1);
                let n_idx = (y * w + xn) * 4;
                let ins_idx = (y * new_w + dx) * 4;
                for c in 0..4 {
                    out_raw[ins_idx + c] =
                        ((raw[src_idx + c] as u16 + raw[n_idx + c] as u16) / 2) as u8;
                }
                out_prot[y * new_w + dx] = prot[y * w + x].min(prot[y * w + xn]);
                dx += 1;
                seam_ptr += 1;
            }
        }
    }

    let next_img = RgbaImage::from_raw(new_w as u32, h as u32, out_raw)
        .unwrap_or_else(|| img.clone());
    (next_img, out_prot)
}

fn transpose_img_and_prot(img: &RgbaImage, prot: &[f32]) -> (RgbaImage, Vec<f32>) {
    let w = img.width() as usize;
    let h = img.height() as usize;
    let raw = img.as_raw();

    let mut out_raw = vec![0u8; w * h * 4];
    let mut out_prot = vec![0.0f32; w * h];

    for y in 0..h {
        for x in 0..w {
            let s_idx = (y * w + x) * 4;
            let d_idx = (x * h + y) * 4;
            out_raw[d_idx..d_idx + 4].copy_from_slice(&raw[s_idx..s_idx + 4]);
            out_prot[x * h + y] = prot[y * w + x];
        }
    }

    let next_img = RgbaImage::from_raw(h as u32, w as u32, out_raw)
        .unwrap_or_else(|| img.clone());
    (next_img, out_prot)
}

fn crop_to_canvas(fg: &RgbaImage, placed: PlacedRect, tw: u32, th: u32) -> RgbaImage {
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
