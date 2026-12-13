pub mod ambient_blur;
pub mod ops;
pub mod patch_extend;
pub mod seam_carve;
pub mod seamless_fade;
pub mod smart_crop;
pub mod types;

use std::io::Cursor;

use image::{
    codecs::{jpeg::JpegEncoder, png::PngEncoder},
    imageops::FilterType,
    ImageEncoder, ImageFormat, Rgba, RgbaImage,
};

use ops::{apply_dither, apply_unsharp_mask, compute_placed_rect};
use types::{ExportFormat, FitMode, RenderParams};

/// Renders the wallpaper at full `(params.target_width, params.target_height)` or scaled down
/// to fit within `max_dim` for interactive previews.
pub fn render_image(src: &RgbaImage, params: &RenderParams, max_dim: Option<u32>) -> RgbaImage {
    let orig_tw = params.target_width.clamp(16, 16384);
    let orig_th = params.target_height.clamp(16, 16384);

    let (tw, th, is_preview) = match max_dim {
        Some(limit) if orig_tw.max(orig_th) > limit && limit > 0 => {
            let ratio = limit as f32 / orig_tw.max(orig_th) as f32;
            (
                ((orig_tw as f32 * ratio).round() as u32).max(16),
                ((orig_th as f32 * ratio).round() as u32).max(16),
                true,
            )
        }
        Some(_) => (orig_tw, orig_th, true),
        None => (orig_tw, orig_th, false),
    };

    // Size of this render relative to the export; scales pixel-valued settings.
    let px_scale = tw.max(th) as f32 / orig_tw.max(orig_th) as f32;

    let mut result = match params.mode {
        FitMode::SeamlessFade => seamless_fade::render(
            src,
            tw,
            th,
            params.offset_x,
            params.offset_y,
            params.scale,
            &params.seamless,
        ),
        FitMode::AmbientBlur => ambient_blur::render(
            src,
            tw,
            th,
            params.offset_x,
            params.offset_y,
            params.scale,
            &params.blur,
            px_scale,
        ),
        FitMode::PatchExtend => patch_extend::render(
            src,
            tw,
            th,
            params.offset_x,
            params.offset_y,
            params.scale,
            &params.mask_png_b64,
            &params.patch,
            is_preview,
        ),
        FitMode::SeamCarve => seam_carve::render(
            src,
            tw,
            th,
            params.offset_x,
            params.offset_y,
            params.scale,
            &params.mask_png_b64,
            &params.seam,
            is_preview,
        ),
        FitMode::SmartCrop => {
            smart_crop::render(src, tw, th, params.offset_x, params.offset_y, params.scale)
        }
    };

    if params.sharpen > 0.01 {
        apply_unsharp_mask(&mut result, params.sharpen * 0.65);
    }
    if params.dither {
        apply_dither(&mut result);
    }

    result
}

/// Renders a standard un-redrawn letterboxed view on neutral `#0c0e12` for Before/After comparison.
pub fn render_original_compare(
    src: &RgbaImage,
    target_w: u32,
    target_h: u32,
    max_dim: Option<u32>,
) -> RgbaImage {
    let orig_tw = target_w.clamp(16, 16384);
    let orig_th = target_h.clamp(16, 16384);
    let (tw, th) = match max_dim {
        Some(limit) if orig_tw.max(orig_th) > limit && limit > 0 => {
            let ratio = limit as f32 / orig_tw.max(orig_th) as f32;
            (
                ((orig_tw as f32 * ratio).round() as u32).max(16),
                ((orig_th as f32 * ratio).round() as u32).max(16),
            )
        }
        _ => (orig_tw, orig_th),
    };

    let placed = compute_placed_rect(src.width(), src.height(), tw, th, 0.0, 0.0, 1.0);
    let fg = image::imageops::resize(src, placed.w, placed.h, FilterType::Triangle);

    let mut canvas = RgbaImage::from_pixel(tw, th, Rgba([12, 14, 18, 255]));
    image::imageops::overlay(&mut canvas, &fg, placed.x as i64, placed.y as i64);
    canvas
}

/// Encodes an RGBA image to PNG, JPEG, or WebP bytes.
pub fn encode_image(img: &RgbaImage, format: ExportFormat, quality: u8) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    match format {
        ExportFormat::Png => {
            let encoder = PngEncoder::new(&mut out);
            encoder
                .write_image(
                    img.as_raw(),
                    img.width(),
                    img.height(),
                    image::ExtendedColorType::Rgba8,
                )
                .map_err(|e| format!("PNG encode failed: {e}"))?;
        }
        ExportFormat::Jpeg => {
            let rgb = image::DynamicImage::ImageRgba8(img.clone()).to_rgb8();
            let mut cursor = Cursor::new(&mut out);
            let encoder = JpegEncoder::new_with_quality(&mut cursor, quality.clamp(10, 100));
            encoder
                .write_image(
                    rgb.as_raw(),
                    rgb.width(),
                    rgb.height(),
                    image::ExtendedColorType::Rgb8,
                )
                .map_err(|e| format!("JPEG encode failed: {e}"))?;
        }
        ExportFormat::Webp => {
            let mut cursor = Cursor::new(&mut out);
            image::DynamicImage::ImageRgba8(img.clone())
                .write_to(&mut cursor, ImageFormat::WebP)
                .map_err(|e| format!("WebP encode failed: {e}"))?;
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine as _;
    use image::Rgba;

    fn make_synthetic_scene(w: u32, h: u32) -> RgbaImage {
        let mut img = RgbaImage::new(w, h);
        for y in 0..h {
            for x in 0..w {
                let sky_r = (35 + (y * 80 / h.max(1))) as u8;
                let sky_g = (90 + (x * 60 / w.max(1))) as u8;
                let sky_b = 180u8;
                // Distinct central subject box
                let in_subject =
                    x > w * 35 / 100 && x < w * 65 / 100 && y > h * 30 / 100 && y < h * 70 / 100;
                if in_subject {
                    img.put_pixel(x, y, Rgba([235, 95, 70, 255]));
                } else {
                    img.put_pixel(x, y, Rgba([sky_r, sky_g, sky_b, 255]));
                }
            }
        }
        img
    }

    fn make_center_mask_b64(w: u32, h: u32) -> String {
        let mut mask = RgbaImage::from_pixel(w, h, Rgba([0, 0, 0, 0]));
        for y in (h * 30 / 100)..(h * 70 / 100) {
            for x in (w * 35 / 100)..(w * 65 / 100) {
                mask.put_pixel(x, y, Rgba([255, 255, 255, 255]));
            }
        }
        let mut png_bytes = Vec::new();
        PngEncoder::new(&mut png_bytes)
            .write_image(mask.as_raw(), w, h, image::ExtendedColorType::Rgba8)
            .unwrap();
        base64::engine::general_purpose::STANDARD.encode(png_bytes)
    }

    #[test]
    fn all_modes_exact_dimensions_both_orientations() {
        let portrait_src = make_synthetic_scene(300, 500);
        let landscape_src = make_synthetic_scene(500, 300);

        let modes = [
            FitMode::SeamlessFade,
            FitMode::AmbientBlur,
            FitMode::PatchExtend,
            FitMode::SeamCarve,
            FitMode::SmartCrop,
        ];

        for mode in modes {
            // Portrait -> Landscape
            let p2l = render_image(&portrait_src, &RenderParams::with_mode(640, 360, mode), None);
            assert_eq!(p2l.dimensions(), (640, 360), "P->L failed for {mode:?}");

            // Landscape -> Portrait
            let l2p = render_image(&landscape_src, &RenderParams::with_mode(360, 640, mode), None);
            assert_eq!(l2p.dimensions(), (360, 640), "L->P failed for {mode:?}");
        }
    }

    #[test]
    fn seam_carve_respects_protect_mask_geometry() {
        // 120x80 image with a solid magenta 40x40 center block; protect it and widen to 160x80
        let w = 120u32;
        let h = 80u32;
        let mut img = RgbaImage::from_pixel(w, h, Rgba([30, 120, 200, 255]));
        let mut prot = vec![0.0f32; (w * h) as usize];
        for y in 20..60 {
            for x in 40..80 {
                img.put_pixel(x, y, Rgba([240, 40, 180, 255]));
                prot[(y * w + x) as usize] = 1_000_000.0;
            }
        }
        let (expanded, _) = seam_carve::retarget_vertical_seams(img, prot, 160);
        assert_eq!(expanded.dimensions(), (160, 80));

        // Count magenta pixels on middle row y=40: should remain ~40px wide, NOT stretched to 53px
        let mut magenta_count = 0u32;
        for x in 0..160 {
            let p = expanded.get_pixel(x, 40).0;
            if p[0] > 200 && p[2] > 140 {
                magenta_count += 1;
            }
        }
        assert!(
            (38..=42).contains(&magenta_count),
            "Protected block width drifted to {magenta_count}px"
        );
    }

    #[test]
    fn patch_extend_does_not_clone_protected_subject_into_margins() {
        let src = make_synthetic_scene(160, 200);
        let mask_b64 = make_center_mask_b64(160, 200);
        let mut params = RenderParams::with_mode(400, 200, FitMode::PatchExtend);
        params.mask_png_b64 = Some(mask_b64);
        let out = render_image(&src, &params, None);
        assert_eq!(out.dimensions(), (400, 200));

        // Left & right outer margins should contain sky colors (blue > red), never the orange-red protected subject
        for y in (20..180).step_by(10) {
            for x in [10u32, 30, 370, 390] {
                let p = out.get_pixel(x, y).0;
                assert!(
                    p[2] > p[0],
                    "Subject leaked into margin at ({x},{y}): rgb={p:?}"
                );
            }
        }
    }

    #[test]
    fn auto_crop_offset_moves_toward_subject() {
        // Wide grey scene with the only detail near the right edge, cropped to a square.
        let mut img = RgbaImage::from_pixel(400, 100, Rgba([90, 90, 90, 255]));
        for y in 30..70 {
            for x in 330..370 {
                img.put_pixel(x, y, Rgba([250, 40, 40, 255]));
            }
        }
        let (ox, oy) = smart_crop::compute_auto_crop_offset(&img, 100, 100, &None);
        let out = smart_crop::render(&img, 100, 100, ox, oy, 1.0);
        assert!(
            out.pixels().any(|p| p[0] > 200 && p[1] < 100),
            "subject was cropped out, offset=({ox},{oy})"
        );
    }

    #[test]
    fn edges_flush_with_canvas_are_not_faded() {
        // Pillarboxed: the photo touches top and bottom exactly, so both rows stay sharp.
        let mut src = RgbaImage::from_pixel(100, 100, Rgba([10, 10, 10, 255]));
        for x in 0..100 {
            src.put_pixel(x, 99, Rgba([250, 250, 250, 255]));
        }
        let params = RenderParams::with_mode(200, 100, FitMode::SeamlessFade);
        let out = seamless_fade::render(&src, 200, 100, 0.0, 0.0, 1.0, &params.seamless);
        assert!(out.get_pixel(100, 99)[0] > 200, "bottom row was faded");
    }

    #[test]
    fn encode_all_formats_decodable() {
        let src = make_synthetic_scene(120, 160);
        let rendered = render_image(&src, &RenderParams::with_mode(320, 180, FitMode::SeamlessFade), None);
        for fmt in [ExportFormat::Png, ExportFormat::Jpeg, ExportFormat::Webp] {
            let bytes = encode_image(&rendered, fmt, 90).expect("encode failed");
            let decoded = image::load_from_memory(&bytes).expect("decode failed");
            assert_eq!(decoded.width(), 320);
            assert_eq!(decoded.height(), 180);
        }
    }
}
