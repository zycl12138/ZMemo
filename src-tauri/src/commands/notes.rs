use tauri::{AppHandle, Emitter, State};

use crate::db::{
    CreateGroupInput, CreateNoteInput, FileExportDto, GroupDto, ListNotesQuery, NoteDto,
    NotesChangedPayload, UpdateNoteInput,
};
use crate::platform::tray::refresh_tray_badge;
use crate::state::AppState;

const EVENT_NOTES_CHANGED: &str = "zmemo://notes-changed";
const ERR_REMIND_AT_PAST: &str = "提醒时间必须晚于当前时间";

pub(crate) fn validate_create_remind_at(remind_at: Option<i64>, now_ms: i64) -> Result<(), String> {
    if let Some(ts) = remind_at {
        if ts <= now_ms {
            return Err(ERR_REMIND_AT_PAST.to_string());
        }
    }
    Ok(())
}

pub(crate) fn validate_update_remind_at(
    new_remind_at: Option<i64>,
    clear_remind: Option<bool>,
    existing_remind_at: Option<i64>,
    now_ms: i64,
) -> Result<(), String> {
    if clear_remind.unwrap_or(false) {
        return Ok(());
    }
    if let Some(ts) = new_remind_at {
        if existing_remind_at != Some(ts) && ts <= now_ms {
            return Err(ERR_REMIND_AT_PAST.to_string());
        }
    }
    Ok(())
}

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
    validate_create_remind_at(input.remind_at, crate::db::now_ms())?;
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
    if !input.clear_remind.unwrap_or(false) && input.remind_at.is_some() {
        if let Some(existing) = state.repo.get_note(&input.id)? {
            validate_update_remind_at(
                input.remind_at,
                input.clear_remind,
                existing.remind_at,
                crate::db::now_ms(),
            )?;
        }
    }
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

#[tauri::command]
pub fn export_notes_to_file(
    app: AppHandle,
    state: State<'_, AppState>,
    format: String,
) -> Result<FileExportDto, String> {
    let content = state.repo.export_notes(&format)?;
    let ext = match format.trim().to_lowercase().as_str() {
        "json" => "json",
        _ => "md",
    };
    let (file_path, file_name) =
        crate::diagnostics::write_unique_export_file(&app, "zmemo-export", ext, &content)?;
    Ok(FileExportDto {
        file_path,
        file_name,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::NoteRepository;

    #[test]
    fn create_and_update_note_reject_past_reminder_but_allow_editing_overdue_note() {
        let now = 1_800_000_000_000_i64;

        // create_note rejects past or equal timestamps, allows None and strictly future timestamps
        assert!(validate_create_remind_at(None, now).is_ok());
        assert!(validate_create_remind_at(Some(now + 1), now).is_ok());
        assert_eq!(
            validate_create_remind_at(Some(now), now).unwrap_err(),
            ERR_REMIND_AT_PAST
        );
        assert_eq!(
            validate_create_remind_at(Some(now - 60_000), now).unwrap_err(),
            ERR_REMIND_AT_PAST
        );

        // End-to-end overdue note scenario with SQLite repo:
        let repo = NoteRepository::open_in_memory().expect("in-memory repo");
        let overdue_ts = now - 120_000;
        let overdue_note = repo
            .create_note(CreateNoteInput {
                title: "已逾期备忘".to_string(),
                content: Some("旧内容".to_string()),
                group_id: None,
                remind_at: Some(overdue_ts),
            })
            .expect("seed overdue note directly in repo");

        // 1. Editing title/body while keeping the unchanged overdue remind_at is ALLOWED
        assert!(validate_update_remind_at(
            Some(overdue_ts),
            None,
            overdue_note.remind_at,
            now
        )
        .is_ok());
        assert!(validate_update_remind_at(None, None, overdue_note.remind_at, now).is_ok());

        // 2. Changing remind_at to a DIFFERENT past timestamp is REJECTED
        assert_eq!(
            validate_update_remind_at(
                Some(overdue_ts - 30_000),
                None,
                overdue_note.remind_at,
                now
            )
            .unwrap_err(),
            ERR_REMIND_AT_PAST
        );
        assert_eq!(
            validate_update_remind_at(Some(now), None, overdue_note.remind_at, now).unwrap_err(),
            ERR_REMIND_AT_PAST
        );

        // 3. Clearing the reminder or rescheduling to a future timestamp is ALLOWED
        assert!(validate_update_remind_at(
            Some(overdue_ts - 1),
            Some(true),
            overdue_note.remind_at,
            now
        )
        .is_ok());
        assert!(validate_update_remind_at(
            Some(now + 60_000),
            None,
            overdue_note.remind_at,
            now
        )
        .is_ok());
    }
}
