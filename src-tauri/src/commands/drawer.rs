use tauri::AppHandle;

use crate::db::{AppSettingsDto, DrawerSizeDto, DrawerStateDto};
use crate::window::drawer;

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
pub fn drawer_drag_start(
    app: AppHandle,
    anchor_x: Option<f64>,
    anchor_y: Option<f64>,
) -> Result<(), String> {
    drawer::drawer_drag_start(&app, anchor_x, anchor_y)
}

#[tauri::command]
pub fn drawer_drag_move(app: AppHandle) -> Result<(), String> {
    drawer::drawer_drag_move(&app)
}

#[tauri::command]
pub fn drawer_drag_end(app: AppHandle) -> Result<DrawerStateDto, String> {
    drawer::drawer_drag_end(&app)
}

#[tauri::command]
pub fn drawer_resize_start(app: AppHandle, edge: String) -> Result<(), String> {
    drawer::drawer_resize_start(&app, &edge)
}

#[tauri::command]
pub fn drawer_resize_move(app: AppHandle) -> Result<DrawerSizeDto, String> {
    drawer::drawer_resize_move(&app)
}

#[tauri::command]
pub fn drawer_resize_end(app: AppHandle) -> Result<AppSettingsDto, String> {
    drawer::drawer_resize_end(&app)
}

#[tauri::command]
pub fn drawer_set_backdrop_vibrancy(app: AppHandle, enabled: bool) -> Result<(), String> {
    drawer::drawer_set_backdrop_vibrancy(&app, enabled)
}
