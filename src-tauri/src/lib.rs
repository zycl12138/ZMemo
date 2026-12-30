pub mod commands;
pub mod db;
pub mod diagnostics;
pub mod pet_packs;
pub mod platform;
pub mod reminder;
pub mod state;
pub mod sync;
pub mod window;

use tauri::{AppHandle, Emitter, Manager, WindowEvent};

use crate::db::NoteRepository;
use crate::state::AppState;
use crate::window::drawer::{self, DRAWER_LABEL};
use crate::window::geometry::DockSide;
use crate::window::{pet, pet_agent_hooks, pet_hook, pet_memory, pet_rpg, sticky};

/// Idempotently flush all deferred in-memory state (pending sticky window bounds,
/// dirty pet RPG/memory caches) and stop the local pet hook listener before app exit
/// or installer-driven exit on Windows.
pub fn flush_state_before_exit(app: &AppHandle) {
    sticky::flush_all_pending_sticky_bounds(app);
    pet_rpg::flush_pet_rpg_if_dirty(app);
    pet_memory::flush_pet_memory_if_dirty(app);
    pet_hook::stop();
    platform::active_app::stop_observer();
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .register_uri_scheme_protocol("zmemo-att", |ctx, request| {
            let build_err = |status: u16, msg: &str| {
                tauri::http::Response::builder()
                    .status(status)
                    .header("Content-Type", "text/plain; charset=utf-8")
                    .header("Access-Control-Allow-Origin", "*")
                    .body(msg.as_bytes().to_vec())
                    .unwrap_or_else(|_| tauri::http::Response::new(Vec::new()))
            };
            let raw_path = request.uri().path().trim_start_matches('/');
            if !crate::db::repository::is_valid_attachment_filename(raw_path) {
                return build_err(400, "invalid attachment filename");
            }
            let Ok(dir) = commands::notes::attachments_dir(ctx.app_handle()) else {
                return build_err(500, "attachments dir unavailable");
            };
            let full_path = dir.join(raw_path);
            let Ok(bytes) = std::fs::read(&full_path) else {
                return build_err(404, "attachment not found");
            };
            let mime = commands::notes::mime_for_attachment(raw_path);
            tauri::http::Response::builder()
                .status(200)
                .header("Content-Type", mime)
                .header("Cache-Control", "public, max-age=31536000, immutable")
                .header("Access-Control-Allow-Origin", "*")
                .body(bytes)
                .unwrap_or_else(|_| tauri::http::Response::new(Vec::new()))
        })
        .register_uri_scheme_protocol("zmemo-pet", |ctx, request| {
            let uri_path = request
                .uri()
                .path_and_query()
                .map(|pq| pq.as_str())
                .unwrap_or_else(|| request.uri().path());
            pet_packs::handle_protocol_request(ctx.app_handle(), uri_path)
        })
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            if args.iter().any(|a| a == "--autostart") {
                diagnostics::record_log(
                    "INFO",
                    "boot",
                    "secondary instance launched with --autostart; keeping existing instance undisturbed",
                );
                return;
            }
            diagnostics::record_log(
                "INFO",
                "boot",
                "secondary instance detected; focusing existing ZMemo drawer",
            );
            let _ = drawer::focus_or_expand_drawer(app);
        }))
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--autostart"]),
        ))
        .setup(|app| {
            let app_data_dir = app
                .path()
                .app_data_dir()
                .map_err(|e| format!("failed to resolve app_data_dir: {e}"))?;
            let crash_dir = app
                .path()
                .app_log_dir()
                .unwrap_or_else(|_| app_data_dir.clone());
            diagnostics::install_panic_hook(crash_dir);
            diagnostics::record_log(
                "INFO",
                "boot",
                format!(
                    "ZMemo v{} starting on {}/{}",
                    app.package_info().version,
                    std::env::consts::OS,
                    std::env::consts::ARCH
                ),
            );

            let db_path = app_data_dir.join("zmemo.db");

            let repo = NoteRepository::open(&db_path)?;
            let settings = repo.get_settings()?;

            // Silently archive done items past configured threshold and prune >30d trash on launch
            let _ = repo.run_auto_archive();
            if repo.purge_expired_trash(30).unwrap_or(0) > 0 {
                commands::notes::prune_unreferenced_attachments(app.handle(), &repo);
            }

            let started_by_autostart = std::env::args().any(|arg| arg == "--autostart");
            let start_collapsed = started_by_autostart
                && settings.onboarding_done
                && settings.drawer_edge_dock_enabled;

            let app_state = AppState::new(repo, settings.dock_side.clone());
            if start_collapsed {
                if let Ok(mut guard) = app_state.drawer_state.lock() {
                    guard.collapsed = true;
                    guard.pinned = false;
                    guard.docked = true;
                    guard.sleeping = true;
                }
                diagnostics::record_log(
                    "INFO",
                    "boot",
                    "launched via autostart: starting collapsed to screen edge",
                );
            } else if !settings.drawer_edge_dock_enabled {
                if let Ok(mut guard) = app_state.drawer_state.lock() {
                    guard.docked = false;
                }
            }
            app.manage(app_state);

            let handle = app.handle().clone();

            if let Err(err) = platform::tray::setup_tray(&handle) {
                diagnostics::record_log("WARN", "tray", format!("tray initialization failed: {err}"));
                eprintln!("[ZMemo] warning: tray initialization failed: {err}");
            }

            if let Some(drawer_win) = app.get_webview_window(DRAWER_LABEL) {
                let initial_always_on_top = start_collapsed || settings.drawer_always_on_top;
                let suppress_opacity_vibrancy = settings.drawer_opacity < 100;
                drawer::seed_initial_vibrancy_suppression(suppress_opacity_vibrancy);
                let initial_vibrancy_skin = if start_collapsed || suppress_opacity_vibrancy {
                    None
                } else {
                    Some(settings.skin_id.as_str())
                };
                platform::apply_window_effects_optional_vibrancy(
                    &drawer_win,
                    initial_always_on_top,
                    false,
                    initial_vibrancy_skin,
                );
                platform::install_drawer_hover_tracking(&handle, &drawer_win);
                #[cfg(target_os = "windows")]
                platform::windows::install_display_tracking(&handle, &drawer_win);
                drawer::sync_drawer_from_settings(&handle, &settings);
                let side = DockSide::parse(&settings.dock_side).unwrap_or(DockSide::Right);
                let _ = drawer::snap_drawer_window(&drawer_win, side, start_collapsed);
                let _ = drawer_win.set_content_protected(settings.content_protected);

                let event_handle = handle.clone();
                drawer_win.on_window_event(move |event| match event {
                    WindowEvent::CloseRequested { api, .. } => {
                        api.prevent_close();
                        let _ = drawer::drawer_collapse(&event_handle);
                    }
                    WindowEvent::Moved(_) => {
                        drawer::on_drawer_moved(&event_handle);
                    }
                    WindowEvent::Focused(focused) => {
                        let _ = event_handle.emit(
                            drawer::EVENT_DRAWER_FOCUS,
                            crate::db::DrawerFocusPayload { focused: *focused },
                        );
                    }
                    _ => {}
                });
            }

            platform::set_dock_or_taskbar_visibility(&handle, settings.show_in_dock_or_taskbar);

            for err in drawer::apply_app_shortcuts_on_startup(
                &handle,
                &settings.global_shortcut,
                &settings.click_through_shortcut,
                &settings.clipboard_capture_shortcut,
            ) {
                diagnostics::record_log(
                    "WARN",
                    "shortcut",
                    format!("global shortcut registration skipped: {err}"),
                );
                eprintln!("[ZMemo] warning: global shortcut registration skipped: {err}");
            }

            sticky::restore_open_stickies(&handle);
            sticky::sync_app_binding_observer(&handle);
            pet_packs::ensure_active_pet_id_exists(&handle);
            pet::sync_desktop_pet_window(&handle);
            platform::tray::refresh_tray_click_through_state(&handle);
            pet_rpg::init_on_startup(&handle);
            pet_hook::sync_from_settings(&handle, &settings);
            pet_agent_hooks::sync_enabled_agent_hooks_on_startup(&handle, settings.pet_hook_enabled);
            reminder::start(&handle);

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            // Groups & Notes CRUD
            commands::notes::list_groups,
            commands::notes::create_group,
            commands::notes::update_group,
            commands::notes::delete_group,
            commands::notes::list_notes,
            commands::notes::create_note,
            commands::notes::update_note,
            commands::notes::toggle_note_done,
            commands::notes::set_note_archived,
            commands::notes::pin_note_to_menubar,
            commands::notes::delete_note,
            commands::notes::restore_note,
            commands::notes::list_deleted_notes,
            commands::notes::purge_note,
            commands::notes::empty_trash,
            commands::notes::run_auto_archive,
            commands::notes::export_notes,
            commands::notes::export_notes_to_file,
            commands::notes::preview_notes_import,
            commands::notes::import_notes_json,
            commands::notes::open_external_url,
            commands::notes::save_note_attachment,
            commands::notes::delete_note_attachment,
            commands::notes::capture_clipboard_to_note,
            // Drawer docking & control
            commands::drawer::get_drawer_state,
            commands::drawer::drawer_expand,
            commands::drawer::drawer_prepare_collapse,
            commands::drawer::drawer_collapse,
            commands::drawer::drawer_set_peek,
            commands::drawer::drawer_set_pinned,
            commands::drawer::drawer_set_dock_side,
            commands::drawer::drawer_drag_start,
            commands::drawer::drawer_drag_move,
            commands::drawer::drawer_drag_end,
            commands::drawer::drawer_resize_start,
            commands::drawer::drawer_resize_move,
            commands::drawer::drawer_resize_end,
            commands::drawer::drawer_set_backdrop_vibrancy,
            // Torn-off sticky windows
            commands::sticky::list_sticky_windows,
            commands::sticky::get_sticky_window,
            commands::sticky::open_sticky_window,
            commands::sticky::close_sticky_window,
            commands::sticky::set_sticky_skin,
            commands::sticky::set_sticky_always_on_top,
            commands::sticky::set_sticky_click_through,
            commands::sticky::restore_all_click_through,
            commands::sticky::set_sticky_regions,
            commands::sticky::set_sticky_backdrop,
            commands::sticky::list_running_apps,
            commands::sticky::set_sticky_bound_app,
            commands::sticky::force_show_sticky_window,
            // Desktop pet & cross-window companion signals
            commands::pet::emit_pet_signal,
            commands::pet::get_inwindow_pet_host,
            commands::pet::transfer_inwindow_pet,
            commands::pet::get_pet_affection,
            commands::pet::bump_pet_affection,
            commands::pet::get_desktop_pet_state,
            commands::pet::pet_drag_start,
            commands::pet::pet_drag_move,
            commands::pet::pet_drag_end,
            commands::pet::pet_set_chase_cursor,
            commands::pet::pet_trigger_action,
            commands::pet::pet_set_click_through,
            commands::pet::pet_set_hit_regions,
            commands::pet::pet_set_menu_open,
            commands::pet::get_pet_memory_summary,
            commands::pet::update_pet_dates,
            commands::pet::poll_pet_life_event,
            commands::pet::consume_pet_meal_feed,
            commands::pet::get_pet_rpg_state,
            commands::pet::get_pet_catalog,
            commands::pet::pet_open_hub,
            commands::pet::pet_set_focus_mode,
            commands::pet::pet_feed_item,
            commands::pet::pet_buy_item,
            commands::pet::pet_open_mystery_box,
            commands::pet::pet_start_pomodoro,
            commands::pet::pet_cancel_pomodoro,
            commands::pet::pet_complete_pomodoro_note,
            commands::pet::pet_quick_note_from_drop,
            commands::pet::get_pet_expedition_routes,
            commands::pet::pet_start_expedition,
            commands::pet::pet_settle_expedition,
            commands::pet::pet_toggle_prop,
            commands::pet::get_pet_hook_status,
            commands::pet::pet_clear_hook_agent,
            commands::pet::pet_test_hook_event,
            commands::pet::pet_jump_to_hook_agent,
            commands::pet::pet_scan_local_agents,
            commands::pet::pet_toggle_local_agent_hook,
            commands::pet::pet_claim_micro_event,
            commands::pet::pet_export_backup,
            commands::pet::pet_save_backup_file,
            commands::pet::pet_import_backup,
            commands::pet::list_custom_pet_packs,
            commands::pet::import_custom_pet_pack,
            commands::pet::delete_custom_pet_pack,
            commands::pet::open_pet_packs_dir,
            // Note reminder card & background scheduler
            commands::reminder::get_reminder_state,
            commands::reminder::complete_reminder_note,
            commands::reminder::dismiss_reminder,
            commands::reminder::resize_reminder_window,
            // Settings & Sync seam
            commands::settings::get_settings,
            commands::settings::update_settings,
            commands::settings::get_sync_status,
            // Zero-SSD-wear diagnostics & sanitized export
            commands::diagnostics::log_frontend_event,
            commands::diagnostics::export_diagnostics,
            // Official Tauri v2 updater
            commands::updater::get_app_version,
            commands::updater::check_for_update,
            commands::updater::install_update,
        ])
        .build(tauri::generate_context!())
        .expect("error while building ZMemo Tauri application")
        .run(|app_handle, event| {
            if matches!(
                event,
                tauri::RunEvent::ExitRequested { .. } | tauri::RunEvent::Exit
            ) {
                flush_state_before_exit(app_handle);
            }
        });
}
