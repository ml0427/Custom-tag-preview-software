// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod db;
mod debug_log;
mod models;
mod scanner;
mod thumbnail_cache;
mod zip_utils;

use serde_json::json;
use tauri::Manager;
use tauri_plugin_log::{Target, TargetKind};

fn main() {
    tauri::Builder::default()
        .plugin(
            tauri_plugin_log::Builder::new()
                .clear_targets()
                .target(Target::new(TargetKind::Stdout))
                .level(log::LevelFilter::Info)
                .level_for("sqlx", log::LevelFilter::Warn)
                .build(),
        )
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .register_uri_scheme_protocol("comic-cache", |_app_handle, request| {
            let app_data_dir = _app_handle
                .app_handle()
                .path()
                .app_data_dir()
                .expect("failed to get app data dir");
            let cache_dir = app_data_dir.join("thumb_cache");
            let path = request.uri().path().trim_start_matches('/');
            let file_path = cache_dir.join(path);

            if let Ok(data) = std::fs::read(&file_path) {
                let content_type = zip_utils::image_content_type(&data);
                if let Some(debug_state) = _app_handle
                    .app_handle()
                    .try_state::<debug_log::DebugState>()
                {
                    debug_state.log_info(
                        "thumbnail.protocol.hit",
                        json!({
                            "uri": request.uri().to_string(),
                            "path": path,
                            "file_path": file_path.to_string_lossy(),
                            "bytes": data.len(),
                            "content_type": content_type,
                            "head": zip_utils::debug_hex_prefix(&data, 16),
                        }),
                    );
                }
                tauri::http::Response::builder()
                    .header("Content-Type", content_type)
                    .header("Access-Control-Allow-Origin", "*")
                    .header("Cache-Control", "no-store")
                    .body(data)
                    .expect("failed to build HTTP response")
            } else {
                if let Some(debug_state) = _app_handle
                    .app_handle()
                    .try_state::<debug_log::DebugState>()
                {
                    debug_state.log_warn(
                        "thumbnail.protocol.miss",
                        json!({
                            "uri": request.uri().to_string(),
                            "path": path,
                            "file_path": file_path.to_string_lossy(),
                        }),
                    );
                }
                tauri::http::Response::builder()
                    .status(404)
                    .body(Vec::new())
                    .expect("failed to build HTTP 404 response")
            }
        })
        .setup(|app| {
            let app_handle = app.handle().clone();
            let app_data_dir = app_handle
                .path()
                .app_data_dir()
                .expect("failed to get app data dir");

            let pool = tauri::async_runtime::block_on(async {
                db::init_db(&app_data_dir).await.expect("failed to init db")
            });

            app.manage(pool);
            app.manage(scanner::ScanCancelState::default());

            let log_path = app_data_dir.join("debug.log");
            let settings_path = app_data_dir.join("debug_settings.json");
            let initial_enabled = debug_log::load_initial_enabled(&settings_path);
            app.manage(debug_log::DebugState::new(
                log_path,
                settings_path,
                initial_enabled,
            ));

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            // Items (new primary API)
            commands::get_items,
            commands::get_directory_items,
            commands::get_item,
            commands::get_item_by_path,
            commands::set_items_tag,
            commands::tag_item,
            commands::untag_item,
            commands::rename_item,
            commands::get_item_images,
            commands::get_item_image_base64,
            commands::get_archive_images_by_path,
            commands::get_archive_image_base64_by_path,
            commands::set_item_cover,
            commands::get_cover_base64,
            // Scan
            commands::scan_directory,
            commands::incremental_scan,
            commands::sync_sources,
            commands::cancel_scan,
            // Tags
            commands::get_tags,
            commands::get_tag_counts,
            commands::create_tag,
            commands::delete_tag,
            commands::delete_empty_tags,
            commands::rename_tag,
            commands::set_tag_color,
            commands::merge_tags,
            commands::search_tags,
            // Tag rules & scan wizard
            commands::get_tag_rules,
            commands::save_tag_rules,
            commands::test_tag_rules,
            commands::preview_tag_scan,
            commands::apply_tag_scan,
            commands::apply_rules_to_item,
            commands::sync_renamed_item_tags,
            commands::get_folder_rule_presets,
            commands::get_folder_rule_preset,
            commands::set_folder_rule_preset,
            commands::clear_folder_rule_preset,
            // Sources
            commands::get_sources,
            commands::add_source,
            commands::remove_source,
            // Item-level mutations
            commands::set_item_category,
            commands::set_item_display_name,
            commands::set_item_note,
            commands::trash_item,
            commands::untrack_item,
            // Item types
            commands::get_item_types,
            commands::create_item_type,
            commands::update_item_type,
            commands::delete_item_type,
            // Duplicate detection
            commands::get_duplicate_groups,
            commands::compute_fingerprints,
            commands::trash_verified_duplicates,
            // File system
            commands::intake_new_items,
            commands::index_local_fingerprints,
            commands::confirm_external_move,
            commands::accept_external_modification,
            commands::quick_import_item,
            commands::record_item_open,
            commands::open_file,
            commands::open_in_explorer,
            commands::list_subdirs,
            commands::list_dir_files,
            commands::get_image_base64_by_path,
            commands::get_zip_cover_by_path,
            commands::ensure_thumb_cache,
            // Debug mode
            commands::get_debug_mode,
            commands::set_debug_mode,
            commands::get_debug_log_path,
            commands::open_debug_log,
            commands::clear_debug_log,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
