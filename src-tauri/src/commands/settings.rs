use tauri::{AppHandle, Emitter, Manager, State};

use crate::db::{AppSettingsDto, SyncStatusDto, UpdateSettingsInput};
use crate::platform;
use crate::state::AppState;
use crate::window::drawer::{self, EVENT_SETTINGS_CHANGED};
use crate::window::pet;

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> Result<AppSettingsDto, String> {
    state.repo.get_settings()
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

fn update_settings_inner(
    app: &AppHandle,
    input: UpdateSettingsInput,
) -> Result<AppSettingsDto, String> {
    let state = app.state::<AppState>();
    let previous = state.repo.get_settings()?;
    let shortcut_changed = input
        .global_shortcut
        .as_deref()
        .map(str::trim)
        .filter(|s| *s != previous.global_shortcut)
        .map(str::to_string);

    if let Some(ref next_shortcut) = shortcut_changed {
        if let Err(err) =
            drawer::replace_global_shortcut(app, next_shortcut, &previous.global_shortcut)
        {
            crate::diagnostics::record_log(
                "WARN",
                "settings",
                format!("failed to update global shortcut: {err}"),
            );
            eprintln!("[ZMemo] warning: failed to update global shortcut: {err}");
            return Err(err);
        }
    }

    let updated = match state.repo.update_settings(input) {
        Ok(u) => u,
        Err(err) => {
            if shortcut_changed.is_some() {
                let _ = drawer::apply_global_shortcut(app, &previous.global_shortcut);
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

    if updated.dock_side != previous.dock_side {
        drawer::sync_drawer_dock_side_from_settings(app, &updated.dock_side);
    }

    if updated.pet_mode != previous.pet_mode || updated.pet_id != previous.pet_id {
        pet::sync_desktop_pet_window(app);
    }

    if updated.pet_mischief_enabled != previous.pet_mischief_enabled
        || updated.pet_routine_enabled != previous.pet_routine_enabled
        || updated.pet_interactive != previous.pet_interactive
        || updated.pet_size != previous.pet_size
        || updated.pet_id != previous.pet_id
        || updated.skin_id != previous.skin_id
    {
        pet::sync_pet_settings(app, &updated);
    }

    let _ = app.emit(EVENT_SETTINGS_CHANGED, &updated);
    Ok(updated)
}

#[tauri::command]
pub fn get_sync_status(state: State<'_, AppState>) -> Result<SyncStatusDto, String> {
    state.sync_provider.status(&state.repo)
}
