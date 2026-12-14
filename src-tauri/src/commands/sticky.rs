use tauri::{AppHandle, State};

use crate::db::{OpenStickyWindowInput, StickyWindowDto};
use crate::state::AppState;
use crate::window::sticky;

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
pub fn open_sticky_window(
    app: AppHandle,
    input: OpenStickyWindowInput,
) -> Result<StickyWindowDto, String> {
    sticky::open_sticky_window(&app, input)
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
