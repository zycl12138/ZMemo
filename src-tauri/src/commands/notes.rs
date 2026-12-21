use tauri::{AppHandle, Emitter, State};

use crate::db::{
    CreateGroupInput, CreateNoteInput, GroupDto, ListNotesQuery, NoteDto, NotesChangedPayload,
    UpdateNoteInput,
};
use crate::platform::tray::refresh_tray_badge;
use crate::state::AppState;

const EVENT_NOTES_CHANGED: &str = "zmemo://notes-changed";

pub(crate) fn notify_notes_changed(app: &AppHandle, reason: &str) {
    let _ = app.emit(
        EVENT_NOTES_CHANGED,
        NotesChangedPayload {
            reason: reason.to_string(),
        },
    );
    refresh_tray_badge(app);
    crate::reminder::on_notes_changed(app);
}

#[tauri::command]
pub fn list_groups(state: State<'_, AppState>) -> Result<Vec<GroupDto>, String> {
    state.repo.list_groups()
}

#[tauri::command]
pub fn create_group(
    app: AppHandle,
    state: State<'_, AppState>,
    input: CreateGroupInput,
) -> Result<GroupDto, String> {
    let group = state.repo.create_group(input)?;
    notify_notes_changed(&app, "group-created");
    Ok(group)
}

#[tauri::command]
pub fn delete_group(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<(), String> {
    state.repo.delete_group(&id)?;
    notify_notes_changed(&app, "group-deleted");
    Ok(())
}

#[tauri::command]
pub fn list_notes(
    state: State<'_, AppState>,
    query: Option<ListNotesQuery>,
) -> Result<Vec<NoteDto>, String> {
    state.repo.list_notes(query.unwrap_or_default())
}

#[tauri::command]
pub fn create_note(
    app: AppHandle,
    state: State<'_, AppState>,
    input: CreateNoteInput,
) -> Result<NoteDto, String> {
    let note = state.repo.create_note(input)?;
    crate::window::pet_memory::record_reliable_activity(&app);
    crate::window::pet_rpg::record_note_created(&app);
    notify_notes_changed(&app, "note-created");
    Ok(note)
}

#[tauri::command]
pub fn update_note(
    app: AppHandle,
    state: State<'_, AppState>,
    input: UpdateNoteInput,
) -> Result<NoteDto, String> {
    let note = state.repo.update_note(input)?;
    crate::window::pet_memory::record_reliable_activity(&app);
    notify_notes_changed(&app, "note-updated");
    Ok(note)
}

#[tauri::command]
pub fn toggle_note_done(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<NoteDto, String> {
    let prev_done_at = state
        .repo
        .get_note(&id)
        .ok()
        .flatten()
        .and_then(|n| n.done_at);
    let note = state.repo.toggle_note_done(&id)?;
    crate::window::pet_memory::record_note_done_toggle(&app, note.is_done, prev_done_at);
    if note.is_done {
        crate::window::pet_rpg::record_note_completed(&app);
    }
    notify_notes_changed(&app, "note-toggled");
    Ok(note)
}

#[tauri::command]
pub fn set_note_archived(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    archived: bool,
) -> Result<NoteDto, String> {
    let note = state.repo.set_note_archived(&id, archived)?;
    crate::window::pet_memory::record_reliable_activity(&app);
    notify_notes_changed(&app, "note-archived");
    Ok(note)
}

#[tauri::command]
pub fn pin_note_to_menubar(
    app: AppHandle,
    state: State<'_, AppState>,
    id: Option<String>,
) -> Result<(), String> {
    state.repo.pin_note_to_menubar(id.as_deref())?;
    notify_notes_changed(&app, "menubar-pin-changed");
    Ok(())
}

#[tauri::command]
pub fn delete_note(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<(), String> {
    state.repo.delete_note(&id)?;
    crate::window::pet_memory::record_reliable_activity(&app);
    notify_notes_changed(&app, "note-deleted");
    Ok(())
}

#[tauri::command]
pub fn restore_note(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<NoteDto, String> {
    let note = state.repo.restore_note(&id)?;
    notify_notes_changed(&app, "note-restored");
    Ok(note)
}

#[tauri::command]
pub fn run_auto_archive(app: AppHandle, state: State<'_, AppState>) -> Result<u64, String> {
    let count = state.repo.run_auto_archive()?;
    if count > 0 {
        notify_notes_changed(&app, "auto-archived");
    }
    Ok(count)
}

#[tauri::command]
pub fn export_notes(state: State<'_, AppState>, format: String) -> Result<String, String> {
    state.repo.export_notes(&format)
}
