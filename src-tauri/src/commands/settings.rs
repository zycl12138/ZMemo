use std::sync::{Mutex, OnceLock};

use tauri::{AppHandle, Emitter, Manager, State};
#[cfg(not(debug_assertions))]
use tauri_plugin_autostart::ManagerExt;

use crate::db::{AppSettingsDto, SyncStatusDto, UpdateSettingsInput};
use crate::platform;
use crate::state::AppState;
use crate::window::drawer::{self, EVENT_SETTINGS_CHANGED};
use crate::window::{pet, pet_hook};

fn sync_autostart_from_os(app: &AppHandle, settings: &mut AppSettingsDto) {
    #[cfg(not(debug_assertions))]
    {
        if let Ok(enabled) = app.autolaunch().is_enabled() {
            settings.launch_at_login = enabled;
        }
    }
    #[cfg(debug_assertions)]
    {
        let _ = (app, settings);
    }
}

fn apply_os_autostart(app: &AppHandle, enabled: bool) -> Result<(), String> {
    #[cfg(not(debug_assertions))]
    {
        let manager = app.autolaunch();
        let res = if enabled {
            manager.enable()
        } else {
            manager.disable()
        };
        if let Err(err) = res {
            crate::diagnostics::record_log(
                "WARN",
                "settings",
                format!("failed to update autostart ({enabled}): {err}"),
            );
            return Err(format!("设置开机自启失败：{err}"));
        }
        crate::diagnostics::record_log(
            "INFO",
            "settings",
            format!("updated OS autostart to {enabled}"),
        );
        Ok(())
    }
    #[cfg(debug_assertions)]
    {
        let _ = app;
        crate::diagnostics::record_log(
            "INFO",
            "settings",
            format!("debug build: skipped writing OS autostart ({enabled})"),
        );
        Ok(())
    }
}

#[tauri::command]
pub fn get_settings(app: AppHandle, state: State<'_, AppState>) -> Result<AppSettingsDto, String> {
    let mut settings = state.repo.get_settings()?;
    sync_autostart_from_os(&app, &mut settings);
    Ok(settings)
}

#[tauri::command]
pub async fn update_settings(
    app: AppHandle,
    input: UpdateSettingsInput,
) -> Result<AppSettingsDto, String> {
    // Switching pet_mode to "desktop" spawns a WebView2 window; keep it off the Win32 UI thread.
    tauri::async_runtime::spawn_blocking(move || update_settings_inner(&app, input))
        .await
        .map_err(|e| format!("failed to join update_settings task: {e}"))?
}

fn settings_update_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

fn should_broadcast_focus_mode(previous_focus: &str, final_focus: &str) -> bool {
    final_focus != previous_focus
}

fn should_refresh_tray_click_through(
    previous: &AppSettingsDto,
    final_settings: &AppSettingsDto,
) -> bool {
    final_settings.pet_mode != previous.pet_mode
        || final_settings.pet_id != previous.pet_id
        || final_settings.pet_focus_mode != previous.pet_focus_mode
}

fn update_settings_inner(
    app: &AppHandle,
    input: UpdateSettingsInput,
) -> Result<AppSettingsDto, String> {
    let _guard = settings_update_lock()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let state = app.state::<AppState>();
    let mut previous = state.repo.get_settings()?;
    sync_autostart_from_os(app, &mut previous);
    let autostart_changed = input
        .launch_at_login
        .filter(|next| *next != previous.launch_at_login);

    if let Some(next_autostart) = autostart_changed {
        apply_os_autostart(app, next_autostart)?;
    }

    let next_drawer_shortcut = input
        .global_shortcut
        .as_deref()
        .map(str::trim)
        .unwrap_or(previous.global_shortcut.as_str())
        .to_string();
    let next_ct_shortcut = input
        .click_through_shortcut
        .as_deref()
        .map(str::trim)
        .unwrap_or(previous.click_through_shortcut.as_str())
        .to_string();
    let next_clipboard_shortcut = input
        .clipboard_capture_shortcut
        .as_deref()
        .map(str::trim)
        .unwrap_or(previous.clipboard_capture_shortcut.as_str())
        .to_string();
    let shortcuts_changed = next_drawer_shortcut != previous.global_shortcut
        || next_ct_shortcut != previous.click_through_shortcut
        || next_clipboard_shortcut != previous.clipboard_capture_shortcut;

    if shortcuts_changed {
        if let Err(err) = drawer::replace_app_shortcuts(
            app,
            &next_drawer_shortcut,
            &next_ct_shortcut,
            &next_clipboard_shortcut,
            &previous.global_shortcut,
            &previous.click_through_shortcut,
            &previous.clipboard_capture_shortcut,
        ) {
            if autostart_changed.is_some() {
                let _ = apply_os_autostart(app, previous.launch_at_login);
            }
            crate::diagnostics::record_log(
                "WARN",
                "settings",
                format!("failed to update global shortcuts: {err}"),
            );
            eprintln!("[ZMemo] warning: failed to update global shortcuts: {err}");
            return Err(err);
        }
    }

    let updated = match state.repo.update_settings(input) {
        Ok(u) => u,
        Err(err) => {
            if shortcuts_changed {
                let _ = drawer::replace_app_shortcuts(
                    app,
                    &previous.global_shortcut,
                    &previous.click_through_shortcut,
                    &previous.clipboard_capture_shortcut,
                    &next_drawer_shortcut,
                    &next_ct_shortcut,
                    &next_clipboard_shortcut,
                );
            }
            if autostart_changed.is_some() {
                let _ = apply_os_autostart(app, previous.launch_at_login);
            }
            return Err(err);
        }
    };

    if updated.skin_id != previous.skin_id {
        platform::sync_skin_vibrancy_all(app, &updated.skin_id);
    }

    if updated.content_protected != previous.content_protected {
        platform::apply_content_protection_all(app, updated.content_protected);
    }

    if updated.show_in_dock_or_taskbar != previous.show_in_dock_or_taskbar {
        platform::set_dock_or_taskbar_visibility(app, updated.show_in_dock_or_taskbar);
    }

    drawer::sync_drawer_from_settings(app, &updated);

    if updated.dock_side != previous.dock_side
        || (!previous.drawer_edge_dock_enabled && updated.drawer_edge_dock_enabled)
    {
        drawer::sync_drawer_dock_side_from_settings(app, &updated.dock_side);
    }

    if updated.pet_mode != previous.pet_mode || updated.pet_id != previous.pet_id {
        pet::sync_desktop_pet_window(app);
        if updated.pet_mode != "desktop" {
            pet::sync_inwindow_pet_host(app, "sync");
        }
    }

    if updated.pet_mischief_enabled != previous.pet_mischief_enabled
        || updated.pet_routine_enabled != previous.pet_routine_enabled
        || updated.pet_activity_level != previous.pet_activity_level
        || updated.pet_desktop_zone_mode != previous.pet_desktop_zone_mode
        || updated.pet_strip_width_pct != previous.pet_strip_width_pct
        || updated.pet_strip_align != previous.pet_strip_align
        || updated.pet_focus_mode != previous.pet_focus_mode
        || updated.pet_double_click_action != previous.pet_double_click_action
        || updated.pet_rpg_enabled != previous.pet_rpg_enabled
        || updated.pet_system_metrics_enabled != previous.pet_system_metrics_enabled
        || updated.pet_event_frequency != previous.pet_event_frequency
        || updated.pet_sedentary_minutes != previous.pet_sedentary_minutes
        || updated.pet_interactive != previous.pet_interactive
        || updated.pet_size != previous.pet_size
        || updated.pet_id != previous.pet_id
        || updated.skin_id != previous.skin_id
    {
        pet::sync_pet_settings(app, &updated);
    }

    let mut final_settings = state.repo.get_settings().unwrap_or(updated);

    if should_broadcast_focus_mode(&previous.pet_focus_mode, &final_settings.pet_focus_mode) {
        platform::tray::refresh_tray_focus_mode(&final_settings.pet_focus_mode);
        let _ = app.emit(
            pet::EVENT_PET_FOCUS_CHANGED,
            pet::PetFocusChangedPayload {
                focus_mode: final_settings.pet_focus_mode.clone(),
            },
        );
    }

    if should_refresh_tray_click_through(&previous, &final_settings) {
        platform::tray::refresh_tray_click_through_state(app);
    }

    if final_settings.pet_hook_enabled != previous.pet_hook_enabled
        || final_settings.pet_hook_port != previous.pet_hook_port
        || final_settings.pet_hook_token != previous.pet_hook_token
    {
        pet_hook::sync_from_settings(app, &final_settings);
    }

    if final_settings.reminder_pet_advance_minutes != previous.reminder_pet_advance_minutes {
        crate::reminder::on_settings_changed(app);
    }

    sync_autostart_from_os(app, &mut final_settings);
    let _ = app.emit(EVENT_SETTINGS_CHANGED, &final_settings);
    Ok(final_settings)
}

#[tauri::command]
pub fn get_sync_status(state: State<'_, AppState>) -> Result<SyncStatusDto, String> {
    state.sync_provider.status(&state.repo)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::NoteRepository;

    #[test]
    fn focus_mode_broadcast_and_tray_click_through_refresh_respect_final_persisted_state() {
        let repo = NoteRepository::open_in_memory().expect("open in-memory repo");
        let previous = repo.get_settings().expect("initial settings");

        // Rolled-back focus mode matches `previous`: must NOT broadcast stale failed transition.
        assert!(!should_broadcast_focus_mode(
            &previous.pet_focus_mode,
            &previous.pet_focus_mode
        ));
        assert!(!should_refresh_tray_click_through(&previous, &previous));

        // Transitioning into ghost focus mode refreshes both focus mode and tray click-through item.
        let mut ghost = previous.clone();
        ghost.pet_focus_mode = "ghost".to_string();
        assert!(should_broadcast_focus_mode(
            &previous.pet_focus_mode,
            &ghost.pet_focus_mode
        ));
        assert!(should_refresh_tray_click_through(&previous, &ghost));

        // Switching pet_mode or pet_id while already ghost also refreshes tray click-through count.
        let mut mode_changed = ghost.clone();
        mode_changed.pet_mode = if ghost.pet_mode == "desktop" {
            "in-window".to_string()
        } else {
            "desktop".to_string()
        };
        assert!(should_refresh_tray_click_through(&ghost, &mode_changed));

        let mut pet_disabled = ghost.clone();
        pet_disabled.pet_id = "none".to_string();
        assert!(should_refresh_tray_click_through(&ghost, &pet_disabled));
    }
}
