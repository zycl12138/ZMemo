use tauri::AppHandle;

use crate::db::{DesktopPetStateDto, InWindowPetHostDto};
use crate::window::pet;
use crate::window::pet_memory::{
    self, PetLifePollResultDto, PetMealFeedResultDto, PetMemorySummaryDto, UpdatePetDatesInput,
};

#[tauri::command]
pub fn emit_pet_signal(app: AppHandle, signal: String, count: Option<i64>) -> Result<(), String> {
    pet::emit_pet_signal(&app, &signal, count)
}

#[tauri::command]
pub fn get_inwindow_pet_host(app: AppHandle) -> Result<InWindowPetHostDto, String> {
    pet::get_inwindow_pet_host(&app)
}

#[tauri::command]
pub fn transfer_inwindow_pet(
    app: AppHandle,
    target_label: Option<String>,
    reason: Option<String>,
) -> Result<InWindowPetHostDto, String> {
    pet::transfer_inwindow_pet(&app, target_label, reason.as_deref().unwrap_or("summon"))
}

#[tauri::command]
pub fn get_pet_affection(app: AppHandle) -> i64 {
    pet::get_pet_affection(&app)
}

#[tauri::command]
pub fn bump_pet_affection(app: AppHandle, delta: i64) -> Result<i64, String> {
    pet::bump_pet_affection(&app, delta)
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

#[tauri::command]
pub fn get_pet_memory_summary(
    app: AppHandle,
    species: Option<String>,
) -> Result<PetMemorySummaryDto, String> {
    pet_memory::get_pet_memory_summary(&app, species.as_deref())
}

#[tauri::command]
pub fn update_pet_dates(
    app: AppHandle,
    input: UpdatePetDatesInput,
) -> Result<PetMemorySummaryDto, String> {
    pet_memory::update_pet_dates(&app, input)
}

#[tauri::command]
pub fn poll_pet_life_event(
    app: AppHandle,
    species: String,
    allow_meal: bool,
    is_typing: bool,
) -> Result<PetLifePollResultDto, String> {
    pet_memory::poll_inwindow_life_event(&app, &species, allow_meal, is_typing)
}

#[tauri::command]
pub fn consume_pet_meal_feed(
    app: AppHandle,
    species: String,
    meal_slot: Option<String>,
) -> Result<PetMealFeedResultDto, String> {
    pet_memory::consume_meal_feed(&app, &species, meal_slot.as_deref())
}
