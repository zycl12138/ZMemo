use tauri::AppHandle;

use crate::db::DesktopPetStateDto;
use crate::window::pet;

#[tauri::command]
pub fn emit_pet_signal(app: AppHandle, signal: String, count: Option<i64>) -> Result<(), String> {
    pet::emit_pet_signal(&app, &signal, count)
}

#[tauri::command]
pub fn get_desktop_pet_state(app: AppHandle) -> Result<DesktopPetStateDto, String> {
    pet::get_desktop_pet_state(&app)
}

#[tauri::command]
pub fn pet_drag_start(
    app: AppHandle,
    anchor_x: f64,
    anchor_y: f64,
) -> Result<DesktopPetStateDto, String> {
    pet::pet_drag_start(&app, anchor_x, anchor_y)
}

#[tauri::command]
pub fn pet_drag_move(app: AppHandle) -> Result<(), String> {
    pet::pet_drag_move(&app)
}

#[tauri::command]
pub fn pet_drag_end(app: AppHandle) -> Result<DesktopPetStateDto, String> {
    pet::pet_drag_end(&app)
}

#[tauri::command]
pub fn pet_set_chase_cursor(app: AppHandle, enabled: bool) -> Result<DesktopPetStateDto, String> {
    pet::pet_set_chase_cursor(&app, enabled)
}

#[tauri::command]
pub fn pet_trigger_action(app: AppHandle, action: String) -> Result<DesktopPetStateDto, String> {
    pet::pet_trigger_action(&app, &action)
}

#[tauri::command]
pub fn pet_set_click_through(app: AppHandle, enabled: bool) -> Result<(), String> {
    pet::pet_set_click_through(&app, enabled)
}
