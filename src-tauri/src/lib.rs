pub mod commands;
pub mod engine;

use commands::AppState;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .manage(AppState::default())
        .invoke_handler(tauri::generate_handler![
            commands::load_image_path,
            commands::load_image_bytes,
            commands::get_auto_crop_offset,
            commands::render_preview,
            commands::render_before_preview,
            commands::export_image_to_path,
            commands::export_image_to_cache,
            commands::get_default_export_dir,
        ])
        .run(tauri::generate_context!())
        .expect("error while running WallFit");
}
