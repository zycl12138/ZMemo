use tauri::{AppHandle, Manager};

use crate::db::DrawerStateDto;
use crate::platform;
use crate::window::drawer::{self, DRAWER_LABEL};

#[tauri::command]
pub fn get_drawer_state(app: AppHandle) -> Result<DrawerStateDto, String> {
    drawer::get_drawer_state(&app)
}

#[tauri::command]
pub fn drawer_expand(app: AppHandle) -> Result<DrawerStateDto, String> {
    drawer::drawer_expand(&app)
}

#[tauri::command]
pub fn drawer_prepare_collapse(app: AppHandle) {
    drawer::drawer_prepare_collapse(&app);
}

#[tauri::command]
pub fn drawer_collapse(app: AppHandle) -> Result<DrawerStateDto, String> {
    drawer::drawer_collapse(&app)
}

#[tauri::command]
pub fn drawer_set_peek(app: AppHandle, peeking: bool) -> Result<(), String> {
    drawer::drawer_set_peek(&app, peeking)
}

#[tauri::command]
pub fn drawer_set_pinned(app: AppHandle, pinned: bool) -> Result<DrawerStateDto, String> {
    drawer::drawer_set_pinned(&app, pinned)
}

#[tauri::command]
pub fn drawer_set_dock_side(app: AppHandle, side: String) -> Result<DrawerStateDto, String> {
    drawer::drawer_set_dock_side(&app, &side)
}

#[tauri::command]
pub fn drawer_drag_start(app: AppHandle) -> Result<(), String> {
    if let Some(window) = app.get_webview_window(DRAWER_LABEL) {
        platform::on_drawer_drag_start(&window);
    }
    Ok(())
}

#[tauri::command]
pub fn drawer_drag_end(app: AppHandle) -> Result<(), String> {
    if let Some(window) = app.get_webview_window(DRAWER_LABEL) {
        platform::on_drawer_drag_end(&window);
    }
    Ok(())
}
