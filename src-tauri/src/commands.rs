use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use image::{imageops::FilterType, RgbaImage};
use serde::Serialize;
use tauri::{ipc::Response, AppHandle, Manager, State};

use crate::engine::{
    encode_image,
    ops::{decode_with_exif_orientation, resize_max_dim},
    render_image, render_original_compare, smart_crop,
    types::{ExportFormat, RenderParams},
};

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

pub struct CachedSource {
    pub id: u64,
    pub filename: String,
    pub full: Arc<RgbaImage>,
    pub preview: Arc<RgbaImage>,
}

#[derive(Default)]
pub struct AppState(pub Mutex<Option<CachedSource>>);

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LoadedImageMeta {
    pub image_id: u64,
    pub filename: String,
    pub width: u32,
    pub height: u32,
    pub orientation: u8,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportResult {
    pub path: String,
    pub bytes_written: usize,
    pub width: u32,
    pub height: u32,
}

fn store_loaded_image(
    state: &State<AppState>,
    bytes: &[u8],
    filename: String,
) -> Result<LoadedImageMeta, String> {
    let (full, orientation) = decode_with_exif_orientation(bytes)?;
    let (width, height) = full.dimensions();
    let preview = resize_max_dim(&full, 920, FilterType::Triangle);
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);

    let mut guard = state.0.lock().map_err(|_| "State lock poisoned".to_string())?;
    *guard = Some(CachedSource {
        id,
        filename: filename.clone(),
        full: Arc::new(full),
        preview: Arc::new(preview),
    });

    Ok(LoadedImageMeta {
        image_id: id,
        filename,
        width,
        height,
        orientation,
    })
}

#[tauri::command(async)]
pub fn load_image_path(state: State<AppState>, path: String) -> Result<LoadedImageMeta, String> {
    let bytes = std::fs::read(&path).map_err(|e| format!("Failed to read file {path}: {e}"))?;
    let filename = PathBuf::from(&path)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("wallpaper.jpg")
        .to_string();
    store_loaded_image(&state, &bytes, filename)
}

#[tauri::command(async)]
pub fn load_image_bytes(
    state: State<AppState>,
    bytes: Vec<u8>,
    filename: String,
) -> Result<LoadedImageMeta, String> {
    store_loaded_image(&state, &bytes, filename)
}

#[tauri::command(async)]
pub fn get_auto_crop_offset(
    state: State<AppState>,
    target_width: u32,
    target_height: u32,
    mask_png_b64: Option<String>,
) -> Result<(f32, f32), String> {
    let preview = {
        let guard = state.0.lock().map_err(|_| "State lock poisoned".to_string())?;
        let cached = guard.as_ref().ok_or("No image loaded")?;
        cached.preview.clone()
    };
    Ok(smart_crop::compute_auto_crop_offset(
        &preview,
        target_width,
        target_height,
        &mask_png_b64,
    ))
}

#[tauri::command(async)]
pub fn render_preview(
    state: State<AppState>,
    params: RenderParams,
    max_dim: u32,
) -> Result<Response, String> {
    let preview_src = {
        let guard = state.0.lock().map_err(|_| "State lock poisoned".to_string())?;
        let cached = guard.as_ref().ok_or("No image loaded")?;
        cached.preview.clone()
    };

    let capped_max = max_dim.clamp(120, 1400);
    let rendered = render_image(&preview_src, &params, Some(capped_max));
    let jpeg = encode_image(&rendered, ExportFormat::Jpeg, 89)?;
    Ok(Response::new(jpeg))
}

#[tauri::command(async)]
pub fn render_before_preview(
    state: State<AppState>,
    target_width: u32,
    target_height: u32,
    max_dim: u32,
) -> Result<Response, String> {
    let preview_src = {
        let guard = state.0.lock().map_err(|_| "State lock poisoned".to_string())?;
        let cached = guard.as_ref().ok_or("No image loaded")?;
        cached.preview.clone()
    };

    let capped_max = max_dim.clamp(120, 1400);
    let rendered = render_original_compare(&preview_src, target_width, target_height, Some(capped_max));
    let jpeg = encode_image(&rendered, ExportFormat::Jpeg, 86)?;
    Ok(Response::new(jpeg))
}

#[tauri::command(async)]
pub fn export_image_to_path(
    state: State<AppState>,
    params: RenderParams,
    format: ExportFormat,
    quality: u8,
    path: String,
) -> Result<ExportResult, String> {
    let full_src = {
        let guard = state.0.lock().map_err(|_| "State lock poisoned".to_string())?;
        let cached = guard.as_ref().ok_or("No image loaded")?;
        cached.full.clone()
    };

    let rendered = render_image(&full_src, &params, None);
    let (w, h) = rendered.dimensions();
    let encoded = encode_image(&rendered, format, quality)?;
    std::fs::write(&path, &encoded).map_err(|e| format!("Failed to save {path}: {e}"))?;

    Ok(ExportResult {
        path,
        bytes_written: encoded.len(),
        width: w,
        height: h,
    })
}

#[tauri::command(async)]
pub fn export_image_to_cache(
    app: AppHandle,
    state: State<AppState>,
    params: RenderParams,
    format: ExportFormat,
    quality: u8,
    filename: String,
) -> Result<ExportResult, String> {
    let full_src = {
        let guard = state.0.lock().map_err(|_| "State lock poisoned".to_string())?;
        let cached = guard.as_ref().ok_or("No image loaded")?;
        cached.full.clone()
    };

    let rendered = render_image(&full_src, &params, None);
    let (w, h) = rendered.dimensions();
    let encoded = encode_image(&rendered, format, quality)?;

    let cache_dir = app
        .path()
        .cache_dir()
        .map_err(|e| format!("Failed to resolve cache directory: {e}"))?;
    std::fs::create_dir_all(&cache_dir)
        .map_err(|e| format!("Failed to create cache directory: {e}"))?;

    let safe_name: String = filename
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_' { c } else { '_' })
        .collect();
    let target_path = cache_dir.join(safe_name);
    std::fs::write(&target_path, &encoded)
        .map_err(|e| format!("Failed to write cached export: {e}"))?;

    Ok(ExportResult {
        path: target_path.to_string_lossy().to_string(),
        bytes_written: encoded.len(),
        width: w,
        height: h,
    })
}

#[tauri::command]
pub fn get_default_export_dir(app: AppHandle) -> Option<String> {
    app.path()
        .picture_dir()
        .ok()
        .or_else(|| app.path().download_dir().ok())
        .map(|p| p.to_string_lossy().to_string())
}
