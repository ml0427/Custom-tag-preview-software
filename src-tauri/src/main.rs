// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod debug_log;
mod legacy_cleanup;
mod models;
mod platform;
mod policy;
#[cfg(windows)]
mod shell;
mod storage;

mod thumbnail_cache;
mod zip_utils;

use tauri::{Emitter, Manager};
use tauri_plugin_log::{Target, TargetKind};

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            let handle = app.clone();
            tauri::async_runtime::spawn(async move {
                if let Err(error) = platform::spawn_window(&handle, serde_json::Value::Null) {
                    log::error!("無法開啟視窗 {error}");
                }
            });
        }))
        .on_window_event(|window, event| match event {
            tauri::WindowEvent::CloseRequested { api, .. }
                if platform::explorer(window.label()) && commands::file_operation_running() =>
            {
                api.prevent_close();
                let _ = window.emit_to(window.label(), "file-operation-close-blocked", ());
            }
            tauri::WindowEvent::Destroyed => {
                platform::release(window.app_handle(), window.label());
            }
            _ => {}
        })
        .plugin(
            tauri_plugin_log::Builder::new()
                .clear_targets()
                .target(Target::new(TargetKind::Stdout))
                .level(log::LevelFilter::Info)
                .build(),
        )
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .register_uri_scheme_protocol("comic-cache", |_app_handle, request| {
            let token = request.uri().path().trim_start_matches('/');
            let image = commands::cached_image(token);
            if let Some(debug) = _app_handle.app_handle().try_state::<debug_log::DebugState>() {
                if debug.is_enabled() {
                    match image.as_ref() {
                        Some(bytes) => debug.log_info(
                            "thumbnail.protocol.hit",
                            serde_json::json!({"bytes": bytes.len(), "head": zip_utils::debug_hex_prefix(bytes, 16)}),
                        ),
                        None => debug.log_warn("thumbnail.protocol.miss", serde_json::json!({})),
                    }
                }
            }
            match image {
                Some(bytes) => tauri::http::Response::builder()
                    .header("Content-Type", "image/jpeg")
                    .header("Access-Control-Allow-Origin", "*")
                    .header("Cache-Control", "no-store")
                    .body(bytes)
                    .unwrap(),
                None => tauri::http::Response::builder()
                    .status(404)
                    .body(Vec::new())
                    .unwrap(),
            }
        })
        .setup(|app| {
            let app_handle = app.handle().clone();
            let app_data_dir = app_handle
                .path()
                .app_data_dir()
                .expect("failed to get app data dir");

            let store = storage::Store::open(app_data_dir.clone())?;
            app.manage(legacy_cleanup::Cleanup::new(
                app_data_dir.clone(),
                app_handle.path().app_local_data_dir()?,
            ));
            let (sender, receiver) = std::sync::mpsc::channel();
            store.lock()?.fingerprint_queue = Some(sender);
            if let Err(e) = store.recover_moves(Some(app.handle())) {
                log::warn!("待同步標籤未完成：{e:#}");
            }
            app.manage(store);
            platform::install(app.handle());
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                while let Ok(first) = receiver.recv() {
                    let mut work = std::collections::BTreeSet::from([first]);
                    work.extend(receiver.try_iter());
                    for dir in work {
                        if let Err(error) =
                            commands::fingerprint_dir(&handle.state::<storage::Store>(), &dir)
                        {
                            log::warn!("檔案指紋未更新：{error:#}");
                            if let Some(debug) = handle.try_state::<debug_log::DebugState>() {
                                debug.log_error(
                                    "fingerprint.failed",
                                    serde_json::json!({"reason": error.to_string()}),
                                );
                            }
                        }
                    }
                }
            });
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
            legacy_cleanup::legacy_cleanup_status,
            legacy_cleanup::legacy_cleanup_decide,
            policy::folder_mode,
            policy::list_folder_modes,
            policy::set_folder_mode,
            platform::new_window,
            platform::open_settings,
            platform::startup,
            platform::watch_folders,
            platform::search_directory,
            platform::cancel_search,
            platform::set_visibility,
            shell::disk_space,
            shell::quick_folders,
            shell::native_image,
            shell::native_menu,
            shell::write_clipboard,
            shell::read_clipboard,
            shell::properties,
            commands::get_tag_groups,
            commands::change_tag_group,
            commands::apply_tags_by_path,
            commands::delete_tags_global,
            commands::transfer_files,
            commands::tag_sync_status,
            commands::retry_tag_sync,
            commands::transfer_control,
            commands::trash_items,
            commands::create_folder,
            commands::undo_action,
            commands::redo_action,
            commands::undo_state,
            commands::get_items,
            commands::get_directory_items,
            commands::get_item,
            commands::get_item_by_path,
            commands::set_items_tag,
            commands::tag_item,
            commands::untag_item,
            commands::rename_item,
            commands::readable_path,
            commands::get_item_images,
            commands::get_item_image_base64,
            commands::get_archive_images_by_path,
            commands::get_archive_image_base64_by_path,
            commands::set_item_cover,
            commands::get_cover_base64,
            commands::cancel_scan,
            commands::rebuild_index,
            commands::index_status,
            commands::list_drives,
            commands::legacy_tag_map,
            commands::get_tags,
            commands::get_tag_counts,
            commands::create_tag,
            commands::delete_tag,
            commands::delete_empty_tags,
            commands::rename_tag,
            commands::merge_tags,
            commands::search_tags,
            commands::test_tag_rules,
            commands::apply_rules_to_item,
            commands::sync_renamed_item_tags,
            commands::get_folder_rule_preset,
            commands::folder_rule_settings,
            commands::preview_folder_rules,
            commands::apply_folder_rules,
            commands::set_item_category,
            commands::trash_item,
            commands::get_item_types,
            commands::create_item_type,
            commands::update_item_type,
            commands::delete_item_type,
            commands::confirm_external_move,
            commands::accept_external_modification,
            commands::remove_missing,
            commands::dismiss_move,
            commands::record_item_open,
            commands::open_file,
            commands::open_in_explorer,
            commands::list_subdirs,
            commands::list_dir_files,
            commands::get_image_base64_by_path,
            commands::get_zip_cover_by_path,
            commands::ensure_thumb_cache,
            commands::get_debug_mode,
            commands::set_debug_mode,
            commands::get_debug_log_path,
            commands::open_debug_log,
            commands::clear_debug_log,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app, event| {
            match event {
                tauri::RunEvent::WindowEvent { label, event: tauri::WindowEvent::Destroyed, .. } => {
                    platform::explorer_closed(app, &label);
                }
                tauri::RunEvent::Exit => commands::clear_undo(&app.state::<storage::Store>()),
                _ => {}
            }
        });
}
