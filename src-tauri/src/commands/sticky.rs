use tauri::{AppHandle, State};

use crate::db::{OpenStickyWindowInput, RunningAppDto, StickyWindowDto};
use crate::state::AppState;
use crate::window::sticky;
use crate::window::sticky_input::{self, Region};

#[tauri::command]
pub fn set_sticky_regions(window: tauri::WebviewWindow, regions: Vec<Region>) -> Result<(), String> {
    if !window.label().starts_with("sticky-") {
        return Err("expected a sticky window".into());
    }
    sticky_input::update(&window, regions)
}

#[tauri::command]
pub fn set_sticky_backdrop(window: tauri::WebviewWindow, skin: Option<String>) {
    if window.label().starts_with("sticky-") {
        crate::platform::apply_skin_vibrancy(&window, skin.as_deref());
    }
}

#[tauri::command]
pub fn list_sticky_windows(state: State<'_, AppState>) -> Result<Vec<StickyWindowDto>, String> {
    state.repo.list_sticky_windows()
}

#[tauri::command]
pub fn get_sticky_window(
    state: State<'_, AppState>,
    id: String,
) -> Result<Option<StickyWindowDto>, String> {
    state.repo.get_sticky_window(&id)
}

#[tauri::command]
pub async fn open_sticky_window(
    app: AppHandle,
    input: OpenStickyWindowInput,
) -> Result<StickyWindowDto, String> {
    // Creating a WebView2 window synchronously inside a command deadlocks the Win32 UI thread.
    tauri::async_runtime::spawn_blocking(move || sticky::open_sticky_window(&app, input))
        .await
        .map_err(|e| format!("failed to join open_sticky_window task: {e}"))?
}

#[tauri::command]
pub fn close_sticky_window(app: AppHandle, id: String) -> Result<(), String> {
    sticky::close_sticky_window(&app, &id)
}

#[tauri::command]
pub fn set_sticky_skin(
    app: AppHandle,
    id: String,
    skin_id: Option<String>,
) -> Result<StickyWindowDto, String> {
    sticky::set_sticky_skin(&app, &id, skin_id)
}

#[tauri::command]
pub fn set_sticky_always_on_top(
    app: AppHandle,
    id: String,
    always_on_top: bool,
) -> Result<StickyWindowDto, String> {
    sticky::set_sticky_always_on_top(&app, &id, always_on_top)
}

#[tauri::command]
pub fn set_sticky_click_through(
    app: AppHandle,
    id: String,
    click_through: bool,
) -> Result<StickyWindowDto, String> {
    sticky::set_sticky_click_through(&app, &id, click_through)
}

#[tauri::command]
pub fn restore_all_click_through(app: AppHandle) -> Result<usize, String> {
    sticky::restore_all_click_through_windows(&app)
}

#[tauri::command]
pub fn list_running_apps() -> Vec<RunningAppDto> {
    crate::platform::active_app::list_running_apps()
}

#[tauri::command]
pub fn set_sticky_bound_app(
    app: AppHandle,
    id: String,
    app_id: Option<String>,
    app_name: Option<String>,
) -> Result<StickyWindowDto, String> {
    sticky::set_sticky_bound_app(&app, &id, app_id, app_name)
}

#[tauri::command]
pub fn force_show_sticky_window(app: AppHandle, id: String) -> Result<StickyWindowDto, String> {
    sticky::force_show_sticky_window(&app, &id)
}
