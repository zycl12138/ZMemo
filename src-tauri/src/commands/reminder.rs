use tauri::AppHandle;

use crate::commands::notes::notify_notes_changed;
use crate::db::{NoteDto, ReminderCardStateDto};
use crate::reminder;

#[tauri::command]
pub fn get_reminder_state(app: AppHandle) -> Result<ReminderCardStateDto, String> {
    reminder::get_reminder_state(&app)
}

#[tauri::command]
pub fn complete_reminder_note(app: AppHandle, id: String) -> Result<Option<NoteDto>, String> {
    let updated = reminder::complete_reminder_note(&app, &id)?;
    if updated.is_some() {
        notify_notes_changed(&app, "note-toggled");
    }
    Ok(updated)
}

#[tauri::command]
pub fn dismiss_reminder(app: AppHandle) -> Result<(), String> {
    reminder::dismiss_reminder(&app)
}

#[tauri::command]
pub fn resize_reminder_window(app: AppHandle, height: f64) -> Result<(), String> {
    reminder::resize_reminder_window(&app, height)
}
