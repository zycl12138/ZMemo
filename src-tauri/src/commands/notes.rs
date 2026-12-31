use std::collections::{HashSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};
use ulid::Ulid;

use crate::db::repository::{extract_attachment_names_from_html, is_valid_attachment_filename};
use crate::db::{
    CreateGroupInput, CreateNoteInput, FileExportDto, GroupDto, ListNotesQuery,
    NoteBackupImportPreviewDto, NoteBackupImportResultDto, NoteDto, NoteRepository,
    NotesChangedPayload, OpenStickyWindowInput, SavedAttachmentDto, UpdateGroupInput,
    UpdateNoteInput,
};
use crate::platform::clipboard::{read_system_clipboard, ClipboardContent};
use crate::platform::tray::refresh_tray_badge;
use crate::state::AppState;

const EVENT_NOTES_CHANGED: &str = "zmemo://notes-changed";
pub const EVENT_CLIPBOARD_CAPTURED: &str = "zmemo://clipboard-captured";
const ERR_REMIND_AT_PAST: &str = "提醒时间必须晚于当前时间";
const MAX_ATTACHMENT_BYTES: usize = 5 * 1024 * 1024;
const MAX_EXTERNAL_URL_LEN: usize = 2048;
const CLIPBOARD_TITLE_MAX_CHARS: usize = 72;
const CLIPBOARD_IMAGE_CACHE_LIMIT: usize = 32;
const CLIPBOARD_IMAGE_DB_SCAN_LIMIT: usize = 16;

type ClipboardImageCacheEntry = (u64, usize, String, String);

fn clipboard_image_cache() -> &'static Mutex<VecDeque<ClipboardImageCacheEntry>> {
    static CACHE: OnceLock<Mutex<VecDeque<ClipboardImageCacheEntry>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(VecDeque::with_capacity(CLIPBOARD_IMAGE_CACHE_LIMIT)))
}

/// Pure standard-library 64-bit FNV-1a content fingerprint for screenshot deduplication.
pub(crate) fn fnv1a_64(bytes: &[u8]) -> u64 {
    const FNV_OFFSET_BASIS: u64 = 0xcbf29ce484222325;
    const FNV_PRIME: u64 = 0x100000001b3;
    let mut hash = FNV_OFFSET_BASIS;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    hash
}

pub(crate) fn record_clipboard_image_cache(
    cache: &Mutex<VecDeque<ClipboardImageCacheEntry>>,
    hash: u64,
    len: usize,
    note_id: String,
    filename: String,
) {
    let Ok(mut guard) = cache.lock() else {
        return;
    };
    guard.retain(|(_, _, existing_id, existing_file)| {
        !(existing_id == &note_id && existing_file == &filename)
    });
    while guard.len() >= CLIPBOARD_IMAGE_CACHE_LIMIT {
        guard.pop_front();
    }
    guard.push_back((hash, len, note_id, filename));
}

pub(crate) fn find_duplicate_clipboard_image(
    repo: &NoteRepository,
    att_dir: &Path,
    png_bytes: &[u8],
    cache: &Mutex<VecDeque<ClipboardImageCacheEntry>>,
) -> Result<Option<NoteDto>, String> {
    let hash = fnv1a_64(png_bytes);
    let len = png_bytes.len();

    // 1. Fast path: check in-memory LRU/FIFO cache (max 32 entries) and validate DB + disk file.
    let cached_candidates: Vec<(String, String)> = cache
        .lock()
        .map(|guard| {
            guard
                .iter()
                .rev()
                .filter(|(h, l, _, _)| *h == hash && *l == len)
                .map(|(_, _, nid, fname)| (nid.clone(), fname.clone()))
                .collect()
        })
        .unwrap_or_default();

    let mut stale_entries: Vec<(String, String)> = Vec::new();
    for (note_id, filename) in cached_candidates {
        let valid_note = match repo.get_note(&note_id)? {
            Some(note) if !note.is_archived => Some(note),
            _ => None,
        };
        let Some(note) = valid_note else {
            stale_entries.push((note_id, filename));
            continue;
        };
        let path = att_dir.join(&filename);
        let matches_disk = fs::metadata(&path)
            .map(|m| m.is_file() && m.len() as usize == len)
            .unwrap_or(false)
            && fs::read(&path).map(|b| b == png_bytes).unwrap_or(false);
        if matches_disk {
            if !stale_entries.is_empty() {
                if let Ok(mut guard) = cache.lock() {
                    guard.retain(|(_, _, nid, fname)| {
                        !stale_entries
                            .iter()
                            .any(|(snid, sfname)| snid == nid && sfname == fname)
                    });
                }
            }
            return Ok(Some(note));
        }
        stale_entries.push((note_id, filename));
    }

    if !stale_entries.is_empty() {
        if let Ok(mut guard) = cache.lock() {
            guard.retain(|(_, _, nid, fname)| {
                !stale_entries
                    .iter()
                    .any(|(snid, sfname)| snid == nid && sfname == fname)
            });
        }
    }

    // 2. Restart-safe fallback: scan the 16 most recent active attachment notes by file size & bytes.
    if !att_dir.is_dir() {
        return Ok(None);
    }
    let recent_notes = repo.list_recent_active_attachment_notes(CLIPBOARD_IMAGE_DB_SCAN_LIMIT)?;
    for note in recent_notes {
        let mut filenames = HashSet::new();
        extract_attachment_names_from_html(&note.content, &mut filenames);
        for filename in filenames {
            let path = att_dir.join(&filename);
            let size_matches = fs::metadata(&path)
                .map(|m| m.is_file() && m.len() as usize == len)
                .unwrap_or(false);
            if !size_matches {
                continue;
            }
            if let Ok(disk_bytes) = fs::read(&path) {
                if disk_bytes == png_bytes {
                    record_clipboard_image_cache(cache, hash, len, note.id.clone(), filename);
                    return Ok(Some(note));
                }
            }
        }
    }

    Ok(None)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardCaptureResultDto {
    pub ok: bool,
    pub kind: String, // "text" | "image" | "empty"
    pub note_id: Option<String>,
    pub title: Option<String>,
    pub opened_sticky: bool,
    #[serde(default)]
    pub duplicate: bool,
    #[serde(default)]
    pub drawer_was_collapsed: bool,
    pub message: String,
}

/// Split raw clipboard text into `(title, content)` for note creation.
///
/// - Trims outer whitespace; returns `None` if empty.
/// - First non-empty line trimmed:
///   - If `<= 72` chars: used as `title`, remaining lines trimmed as `content`.
///   - If `> 72` chars: truncated cleanly at char boundary + `"…"` as `title`,
///     keeping the full trimmed text in `content`.
pub(crate) fn split_clipboard_text_to_note(raw: &str) -> Option<(String, String)> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let normalized = trimmed.replace("\r\n", "\n").replace('\r', "\n");
    let mut lines = normalized.lines();
    let first_line = loop {
        match lines.next() {
            Some(line) => {
                let candidate = line.trim();
                if !candidate.is_empty() {
                    break candidate;
                }
            }
            None => return None,
        }
    };

    if first_line.chars().count() <= CLIPBOARD_TITLE_MAX_CHARS {
        let rest = lines.collect::<Vec<_>>().join("\n");
        let content = rest.trim().to_string();
        Some((first_line.to_string(), content))
    } else {
        let prefix: String = first_line.chars().take(CLIPBOARD_TITLE_MAX_CHARS).collect();
        let title = format!("{}…", prefix.trim_end());
        Some((title, normalized))
    }
}

pub(crate) fn save_note_attachment_bytes(
    app: &AppHandle,
    bytes: &[u8],
) -> Result<SavedAttachmentDto, String> {
    if bytes.is_empty() {
        return Err("图片数据为空".to_string());
    }
    if bytes.len() > MAX_ATTACHMENT_BYTES {
        return Err("单张图片不能超过 5 MB".to_string());
    }
    let ext = detect_image_extension(bytes)
        .ok_or_else(|| "仅支持 PNG、JPEG 或 WebP 格式图片".to_string())?;

    let dir = attachments_dir(app)?;
    fs::create_dir_all(&dir).map_err(|e| format!("failed to create attachments dir: {e}"))?;

    let filename = format!("{}.{ext}", Ulid::new().to_string().to_ascii_lowercase());
    let path = dir.join(&filename);
    fs::write(&path, bytes).map_err(|e| format!("failed to save attachment: {e}"))?;

    Ok(SavedAttachmentDto {
        url: attachment_protocol_url(&filename),
        filename,
        size_bytes: bytes.len(),
    })
}

pub fn capture_clipboard_to_note_internal(
    app: &AppHandle,
    open_sticky_override: Option<bool>,
) -> Result<ClipboardCaptureResultDto, String> {
    let drawer_was_collapsed = crate::window::drawer::is_drawer_collapsed(app);
    let clipboard = read_system_clipboard()?;
    let state = app.state::<AppState>();
    let settings = state.repo.get_settings()?;
    let should_open_sticky =
        open_sticky_override.unwrap_or_else(|| settings.clipboard_capture_mode == "sticky");

    let emit_empty = |app: &AppHandle| -> ClipboardCaptureResultDto {
        let empty_res = ClipboardCaptureResultDto {
            ok: false,
            kind: "empty".to_string(),
            note_id: None,
            title: None,
            opened_sticky: false,
            duplicate: false,
            drawer_was_collapsed,
            message: "剪贴板为空，暂无可保存的文本或截图".to_string(),
        };
        crate::window::pet::notify_pet_clipboard_captured(
            app,
            "剪贴板为空，暂无可保存内容",
            false,
        );
        let _ = crate::window::drawer::drawer_peek_for_notification(app);
        let _ = app.emit(EVENT_CLIPBOARD_CAPTURED, &empty_res);
        empty_res
    };

    let (kind, note, duplicate) = match clipboard {
        ClipboardContent::Empty => {
            return Ok(emit_empty(app));
        }
        ClipboardContent::Text(raw_text) => {
            let Some((title, content)) = split_clipboard_text_to_note(&raw_text) else {
                return Ok(emit_empty(app));
            };
            if let Some(existing) = state.repo.find_duplicate_active_note(&title, &content)? {
                ("text", existing, true)
            } else {
                let created = state.repo.create_note(CreateNoteInput {
                    title,
                    content: Some(content),
                    group_id: None,
                    remind_at: None,
                    remind_repeat: None,
                    is_private: None,
                })?;
                crate::window::pet_memory::record_reliable_activity(app);
                crate::window::pet_rpg::record_note_created(app);
                notify_notes_changed(app, "clipboard-captured");
                ("text", created, false)
            }
        }
        ClipboardContent::ImagePng(png_bytes) => {
            if png_bytes.is_empty() {
                return Err("图片数据为空".to_string());
            }
            if png_bytes.len() > MAX_ATTACHMENT_BYTES {
                return Err("单张图片不能超过 5 MB".to_string());
            }
            if detect_image_extension(&png_bytes).is_none() {
                return Err("仅支持 PNG、JPEG 或 WebP 格式图片".to_string());
            }

            let att_dir = attachments_dir(app)?;
            if let Some(existing) = find_duplicate_clipboard_image(
                &state.repo,
                &att_dir,
                &png_bytes,
                clipboard_image_cache(),
            )? {
                ("image", existing, true)
            } else {
                let saved = save_note_attachment_bytes(app, &png_bytes)?;
                let dt =
                    crate::window::pet_memory::local_datetime_from_epoch_ms(crate::db::now_ms());
                let title = format!(
                    "剪贴板截图 {:02}/{:02} {:02}:{:02}",
                    dt.date.month, dt.date.day, dt.hour, dt.minute
                );
                let html = format!(
                    "<p><img data-zmemo-att=\"{}\" alt=\"剪贴板截图\"></p>",
                    saved.filename
                );
                let created = state.repo.create_note(CreateNoteInput {
                    title,
                    content: Some(html),
                    group_id: None,
                    remind_at: None,
                    remind_repeat: None,
                    is_private: None,
                })?;
                record_clipboard_image_cache(
                    clipboard_image_cache(),
                    fnv1a_64(&png_bytes),
                    png_bytes.len(),
                    created.id.clone(),
                    saved.filename,
                );
                crate::window::pet_memory::record_reliable_activity(app);
                crate::window::pet_rpg::record_note_created(app);
                notify_notes_changed(app, "clipboard-captured");
                ("image", created, false)
            }
        }
    };

    let mut opened_sticky = false;
    let mut newly_spawned_sticky_label: Option<String> = None;
    if should_open_sticky {
        let had_live_sticky = state
            .repo
            .find_sticky_by_target("note", &note.id)
            .ok()
            .flatten()
            .map(|s| crate::window::sticky::sticky_label(&s.id))
            .is_some_and(|label| app.get_webview_window(&label).is_some());

        match crate::window::sticky::open_sticky_window(
            app,
            OpenStickyWindowInput {
                target_type: "note".to_string(),
                target_id: note.id.clone(),
                skin_id: None,
            },
        ) {
            Ok(sticky_dto) => {
                opened_sticky = true;
                if !had_live_sticky {
                    newly_spawned_sticky_label =
                        Some(crate::window::sticky::sticky_label(&sticky_dto.id));
                }
            }
            Err(err) => {
                crate::diagnostics::record_log(
                    "WARN",
                    "clipboard",
                    format!("clipboard note saved but failed to open sticky window: {err}"),
                );
            }
        }
    }

    let message = match (duplicate, kind, opened_sticky) {
        (true, _, true) => "剪贴板内容已在清单中，已为你定位原便签".to_string(),
        (true, _, false) => "剪贴板内容已在清单中，未重复添加".to_string(),
        (false, "image", true) => "已将剪贴板截图撕成桌面便签".to_string(),
        (false, "image", false) => "已将剪贴板截图存入抽屉".to_string(),
        (false, _, true) => "已将剪贴板内容撕成桌面便签".to_string(),
        (false, _, false) => "已将剪贴板内容存入抽屉".to_string(),
    };

    let pet_bubble = match (duplicate, kind, opened_sticky) {
        (true, _, true) => "✓ 已在清单中，已为你定位",
        (true, _, false) => "✓ 已在清单中，未重复添加",
        (false, "image", _) => "✓ 已记下剪贴板截图",
        (false, _, _) => "✓ 已记下剪贴板内容",
    };
    crate::window::pet::notify_pet_clipboard_captured(app, pet_bubble, duplicate);

    if !opened_sticky {
        let _ = crate::window::drawer::drawer_peek_for_notification(app);
    }

    let result = ClipboardCaptureResultDto {
        ok: true,
        kind: kind.to_string(),
        note_id: Some(note.id),
        title: Some(note.title),
        opened_sticky,
        duplicate,
        drawer_was_collapsed,
        message,
    };
    let _ = app.emit(EVENT_CLIPBOARD_CAPTURED, &result);

    // If a fresh sticky WebView was just spawned, its JS listeners may still be mounting;
    // send bounded one-shot targeted re-emits so the inline receipt banner arrives reliably
    // (the frontend deduplicates by signature so it never flashes twice).
    if let Some(target_label) = newly_spawned_sticky_label {
        let app_retry = app.clone();
        let result_retry = result.clone();
        std::thread::spawn(move || {
            for delay_ms in [450u64, 500u64] {
                std::thread::sleep(std::time::Duration::from_millis(delay_ms));
                if app_retry.get_webview_window(&target_label).is_none() {
                    break;
                }
                let _ = app_retry.emit_to(&target_label, EVENT_CLIPBOARD_CAPTURED, &result_retry);
            }
        });
    }

    Ok(result)
}

pub fn capture_clipboard_from_shortcut(app: &AppHandle) {
    let app_handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let drawer_was_collapsed = crate::window::drawer::is_drawer_collapsed(&app_handle);
        if let Err(err) = capture_clipboard_to_note_internal(&app_handle, None) {
            crate::diagnostics::record_log(
                "WARN",
                "clipboard",
                format!("clipboard capture from shortcut failed: {err}"),
            );
            let _ = crate::window::drawer::drawer_peek_for_notification(&app_handle);
            let fail_res = ClipboardCaptureResultDto {
                ok: false,
                kind: "empty".to_string(),
                note_id: None,
                title: None,
                opened_sticky: false,
                duplicate: false,
                drawer_was_collapsed,
                message: err,
            };
            let _ = app_handle.emit(EVENT_CLIPBOARD_CAPTURED, &fail_res);
        }
    });
}

#[tauri::command]
pub async fn capture_clipboard_to_note(
    app: AppHandle,
    open_sticky_override: Option<bool>,
) -> Result<ClipboardCaptureResultDto, String> {
    tauri::async_runtime::spawn_blocking(move || {
        capture_clipboard_to_note_internal(&app, open_sticky_override)
    })
    .await
    .map_err(|e| format!("failed to join capture_clipboard_to_note task: {e}"))?
}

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
pub fn update_group(
    app: AppHandle,
    state: State<'_, AppState>,
    input: UpdateGroupInput,
) -> Result<GroupDto, String> {
    let group = state.repo.update_group(input)?;
    notify_notes_changed(&app, "group-updated");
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
    let prev = state.repo.get_note(&id).ok().flatten();
    let prev_done_at = prev.as_ref().and_then(|n| n.done_at);
    let was_undone_recurring = prev
        .as_ref()
        .map(|n| !n.is_done && n.remind_at.is_some() && n.remind_repeat.is_some())
        .unwrap_or(false);
    let note = state.repo.toggle_note_done(&id)?;
    let completed = note.is_done || was_undone_recurring;
    crate::window::pet_memory::record_note_done_toggle(&app, completed, prev_done_at);
    if completed {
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
pub fn list_deleted_notes(state: State<'_, AppState>) -> Result<Vec<NoteDto>, String> {
    state.repo.list_deleted_notes()
}

#[tauri::command]
pub fn purge_note(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<bool, String> {
    let purged = state.repo.purge_deleted_note(&id)?;
    if purged {
        prune_unreferenced_attachments(&app, &state.repo);
        notify_notes_changed(&app, "note-purged");
    }
    Ok(purged)
}

#[tauri::command]
pub fn empty_trash(app: AppHandle, state: State<'_, AppState>) -> Result<u64, String> {
    let count = state.repo.empty_trash()?;
    if count > 0 {
        prune_unreferenced_attachments(&app, &state.repo);
        notify_notes_changed(&app, "trash-emptied");
    }
    Ok(count)
}

#[tauri::command]
pub fn preview_notes_import(
    state: State<'_, AppState>,
    raw_json: String,
) -> Result<NoteBackupImportPreviewDto, String> {
    state.repo.preview_notes_import(&raw_json)
}

#[tauri::command]
pub fn import_notes_json(
    app: AppHandle,
    state: State<'_, AppState>,
    raw_json: String,
) -> Result<NoteBackupImportResultDto, String> {
    let res = state.repo.import_notes_json(&raw_json)?;
    if res.groups_added + res.groups_updated + res.notes_added + res.notes_updated > 0 {
        notify_notes_changed(&app, "notes-imported");
    }
    Ok(res)
}

#[tauri::command]
pub fn open_external_url(url: String) -> Result<(), String> {
    let safe_url = validate_external_url(&url)?;
    open_url_with_os(&safe_url)
}

#[tauri::command]
pub fn save_note_attachment(
    app: AppHandle,
    data_base64: String,
) -> Result<SavedAttachmentDto, String> {
    let bytes = decode_base64_image(&data_base64)?;
    save_note_attachment_bytes(&app, &bytes)
}

#[tauri::command]
pub fn delete_note_attachment(
    app: AppHandle,
    state: State<'_, AppState>,
    filename: String,
) -> Result<bool, String> {
    let name = filename.trim();
    if !is_valid_attachment_filename(name) {
        return Err("无效的附件文件名".to_string());
    }
    let referenced = state.repo.collect_referenced_attachments().unwrap_or_default();
    if referenced.contains(name) {
        return Ok(false);
    }
    let dir = attachments_dir(&app)?;
    let path = dir.join(name);
    if path.is_file() {
        fs::remove_file(&path).map_err(|e| format!("failed to delete attachment: {e}"))?;
        return Ok(true);
    }
    Ok(false)
}

pub fn attachments_dir(app: &AppHandle) -> Result<PathBuf, String> {
    app.path()
        .app_data_dir()
        .map(|d| d.join("attachments"))
        .map_err(|e| format!("failed to resolve attachments dir: {e}"))
}

pub fn attachment_protocol_url(filename: &str) -> String {
    #[cfg(target_os = "windows")]
    {
        format!("http://zmemo-att.localhost/{filename}")
    }
    #[cfg(not(target_os = "windows"))]
    {
        format!("zmemo-att://localhost/{filename}")
    }
}

pub fn mime_for_attachment(filename: &str) -> &'static str {
    match filename
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .as_deref()
    {
        Some("webp") => "image/webp",
        Some("png") => "image/png",
        Some("jpg") | Some("jpeg") => "image/jpeg",
        _ => "application/octet-stream",
    }
}

pub fn prune_unreferenced_attachments(app: &AppHandle, repo: &NoteRepository) {
    let Ok(dir) = attachments_dir(app) else {
        return;
    };
    if !dir.is_dir() {
        return;
    }
    let Ok(referenced) = repo.collect_referenced_attachments() else {
        return;
    };
    let Ok(entries) = fs::read_dir(&dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if is_valid_attachment_filename(name) && !referenced.contains(name) {
            let _ = fs::remove_file(&path);
        }
    }
}

pub(crate) fn validate_external_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > MAX_EXTERNAL_URL_LEN {
        return Err("无效的链接地址".to_string());
    }
    if trimmed
        .chars()
        .any(|c| c.is_control() || c.is_whitespace())
    {
        return Err("链接地址包含非法空白或控制字符".to_string());
    }
    let lower = trimmed.to_ascii_lowercase();
    let rest = if let Some(r) = lower.strip_prefix("https://") {
        r
    } else if let Some(r) = lower.strip_prefix("http://") {
        r
    } else {
        return Err("出于安全考虑，仅支持打开 http:// 或 https:// 链接".to_string());
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    if host.is_empty() || host.starts_with('.') || host.starts_with(':') {
        return Err("链接地址缺少有效主机名".to_string());
    }
    Ok(trimmed.to_string())
}

#[cfg(target_os = "macos")]
fn open_url_with_os(url: &str) -> Result<(), String> {
    std::process::Command::new("open")
        .arg(url)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("无法打开链接: {e}"))
}

#[cfg(target_os = "windows")]
fn open_url_with_os(url: &str) -> Result<(), String> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;

    #[link(name = "shell32")]
    extern "system" {
        fn ShellExecuteW(
            hwnd: isize,
            lp_operation: *const u16,
            lp_file: *const u16,
            lp_parameters: *const u16,
            lp_directory: *const u16,
            n_show_cmd: i32,
        ) -> isize;
    }

    let op: Vec<u16> = OsStr::new("open").encode_wide().chain(Some(0)).collect();
    let target: Vec<u16> = OsStr::new(url).encode_wide().chain(Some(0)).collect();
    let ret = unsafe {
        ShellExecuteW(
            0,
            op.as_ptr(),
            target.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            1, // SW_SHOWNORMAL
        )
    };
    if ret <= 32 {
        return Err(format!("无法打开链接（错误码 {ret}）"));
    }
    Ok(())
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn open_url_with_os(url: &str) -> Result<(), String> {
    std::process::Command::new("xdg-open")
        .arg(url)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("无法打开链接: {e}"))
}

pub(crate) fn detect_image_extension(bytes: &[u8]) -> Option<&'static str> {
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Some("webp");
    }
    if bytes.len() >= 8 && &bytes[0..8] == b"\x89PNG\r\n\x1a\n" {
        return Some("png");
    }
    if bytes.len() >= 3 && bytes[0] == 0xFF && bytes[1] == 0xD8 && bytes[2] == 0xFF {
        return Some("jpg");
    }
    None
}

pub(crate) fn decode_base64_image(raw: &str) -> Result<Vec<u8>, String> {
    let stripped = match raw.find(',') {
        Some(idx) if raw[..idx].starts_with("data:") => &raw[idx + 1..],
        _ => raw,
    };
    let clean: Vec<u8> = stripped
        .bytes()
        .filter(|b| !b.is_ascii_whitespace())
        .collect();
    if clean.is_empty() || clean.len() % 4 != 0 {
        return Err("无效的 Base64 图片数据".to_string());
    }
    let max_b64_len = (MAX_ATTACHMENT_BYTES / 3 + 2) * 4;
    if clean.len() > max_b64_len {
        return Err("单张图片不能超过 5 MB".to_string());
    }
    let mut out = Vec::with_capacity((clean.len() / 4) * 3);
    for chunk in clean.chunks_exact(4) {
        let mut vals = [0u8; 4];
        let mut pad = 0usize;
        for (i, &b) in chunk.iter().enumerate() {
            if b == b'=' {
                if i < 2 {
                    return Err("无效的 Base64 填充".to_string());
                }
                pad += 1;
                vals[i] = 0;
            } else {
                if pad > 0 {
                    return Err("无效的 Base64 填充".to_string());
                }
                vals[i] = match b {
                    b'A'..=b'Z' => b - b'A',
                    b'a'..=b'z' => b - b'a' + 26,
                    b'0'..=b'9' => b - b'0' + 52,
                    b'+' => 62,
                    b'/' => 63,
                    _ => return Err("无效的 Base64 字符".to_string()),
                };
            }
        }
        let n = ((vals[0] as u32) << 18)
            | ((vals[1] as u32) << 12)
            | ((vals[2] as u32) << 6)
            | (vals[3] as u32);
        out.push(((n >> 16) & 0xFF) as u8);
        if pad < 2 {
            out.push(((n >> 8) & 0xFF) as u8);
        }
        if pad == 0 {
            out.push((n & 0xFF) as u8);
        }
    }
    Ok(out)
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
                remind_repeat: None,
                is_private: None,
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

    #[test]
    fn external_url_validation_and_attachment_safety_checks() {
        use crate::db::repository::is_valid_attachment_filename;

        assert!(validate_external_url("https://github.com/zycl12138/ZMemo").is_ok());
        assert!(validate_external_url("http://localhost:8080/api?a=1&b=2").is_ok());
        assert!(validate_external_url("javascript:alert(1)").is_err());
        assert!(validate_external_url("file:///etc/passwd").is_err());
        assert!(validate_external_url("https://example.com\ncalc").is_err());
        assert!(validate_external_url("https://").is_err());

        assert!(is_valid_attachment_filename("01jxyz1234567890.webp"));
        assert!(is_valid_attachment_filename("01jxyz1234567890.png"));
        assert!(!is_valid_attachment_filename("../secret.png"));
        assert!(!is_valid_attachment_filename("sub/01jxyz1234567890.png"));
        assert!(!is_valid_attachment_filename("01jxyz1234567890.svg"));
        assert!(!is_valid_attachment_filename("01jxyz1234567890.exe"));

        // Minimal valid PNG header
        let png_b64 = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=";
        let decoded = decode_base64_image(png_b64).expect("decode png");
        assert_eq!(detect_image_extension(&decoded), Some("png"));
        assert_eq!(detect_image_extension(b"not-an-image"), None);
    }

    #[test]
    fn split_clipboard_text_to_note_handles_short_multiline_long_cjk_and_empty() {
        assert_eq!(split_clipboard_text_to_note(""), None);
        assert_eq!(split_clipboard_text_to_note("   \r\n\t  "), None);

        // Single short line
        assert_eq!(
            split_clipboard_text_to_note("  记得买牛奶  "),
            Some(("记得买牛奶".to_string(), String::new()))
        );

        // Multi-line with CRLF: first line as title, rest trimmed as content
        assert_eq!(
            split_clipboard_text_to_note("\n  发版检查清单 \r\n\r\n1. 跑单元测试\r\n2. 核对日志  "),
            Some((
                "发版检查清单".to_string(),
                "1. 跑单元测试\n2. 核对日志".to_string()
            ))
        );

        // Exactly 72 chars: NOT truncated
        let exact_72: String = "测".repeat(72);
        assert_eq!(
            split_clipboard_text_to_note(&exact_72),
            Some((exact_72, String::new()))
        );

        // > 72 chars CJK: cleanly truncated at char boundary + ellipsis, full text kept in content
        let long_cjk = format!("{}\n第二行补充", "一二三四五六七八九十".repeat(8));
        let (title, content) = split_clipboard_text_to_note(&long_cjk).expect("split long cjk");
        assert_eq!(title.chars().count(), 73); // 72 chars + '…'
        assert!(title.ends_with('…'));
        assert_eq!(content, long_cjk);
    }

    #[test]
    fn fnv1a_64_and_clipboard_image_dedupe_cover_cache_restart_and_invalidation() {
        let img_a = b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR-image-A-bytes".to_vec();
        let img_b = b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR-image-B-bytes".to_vec();
        assert_eq!(img_a.len(), img_b.len());
        assert_eq!(fnv1a_64(&img_a), fnv1a_64(&img_a));
        assert_ne!(fnv1a_64(&img_a), fnv1a_64(&img_b));

        let repo = NoteRepository::open_in_memory().expect("in-memory repo");
        let tmp_dir = std::env::temp_dir().join(format!(
            "zmemo-clip-img-dedupe-{}",
            Ulid::new().to_string().to_ascii_lowercase()
        ));
        fs::create_dir_all(&tmp_dir).expect("create tmp att dir");

        let filename_a = "01clipimgaaa01.png".to_string();
        fs::write(tmp_dir.join(&filename_a), &img_a).expect("write img_a");
        let note_a = repo
            .create_note(CreateNoteInput {
                title: "剪贴板截图 01/01 10:00".to_string(),
                content: Some(format!(
                    "<p><img data-zmemo-att=\"{filename_a}\" alt=\"剪贴板截图\"></p>"
                )),
                group_id: None,
                remind_at: None,
                remind_repeat: None,
                is_private: None,
            })
            .expect("create note_a");

        // 1. Restart simulation (empty memory cache): disk scan of recent 16 active notes hits
        let cache: Mutex<VecDeque<ClipboardImageCacheEntry>> = Mutex::new(VecDeque::new());
        let restart_hit = find_duplicate_clipboard_image(&repo, &tmp_dir, &img_a, &cache)
            .expect("restart scan")
            .expect("should match via disk scan");
        assert_eq!(restart_hit.id, note_a.id);
        assert_eq!(
            cache.lock().unwrap().len(),
            1,
            "disk fallback hit should warm the in-memory cache"
        );

        // 2. Different bytes of identical length must NOT match
        assert!(find_duplicate_clipboard_image(&repo, &tmp_dir, &img_b, &cache)
            .expect("scan different bytes")
            .is_none());

        // 3. Cache hit path validates DB status: archiving invalidates cache entry
        repo.set_note_archived(&note_a.id, true).expect("archive note_a");
        assert!(find_duplicate_clipboard_image(&repo, &tmp_dir, &img_a, &cache)
            .expect("scan after archive")
            .is_none());
        assert_eq!(
            cache.lock().unwrap().len(),
            0,
            "stale archived entry must be evicted from cache"
        );

        // 4. Unarchive + soft-delete: deleted note must NOT match
        repo.set_note_archived(&note_a.id, false).expect("unarchive note_a");
        record_clipboard_image_cache(
            &cache,
            fnv1a_64(&img_a),
            img_a.len(),
            note_a.id.clone(),
            filename_a.clone(),
        );
        repo.delete_note(&note_a.id).expect("delete note_a");
        assert!(find_duplicate_clipboard_image(&repo, &tmp_dir, &img_a, &cache)
            .expect("scan after delete")
            .is_none());

        // 5. Restore, then remove disk file: missing attachment must NOT match
        repo.restore_note(&note_a.id).expect("restore note_a");
        record_clipboard_image_cache(
            &cache,
            fnv1a_64(&img_a),
            img_a.len(),
            note_a.id.clone(),
            filename_a.clone(),
        );
        fs::remove_file(tmp_dir.join(&filename_a)).expect("remove disk file");
        assert!(find_duplicate_clipboard_image(&repo, &tmp_dir, &img_a, &cache)
            .expect("scan after file removal")
            .is_none());

        // 6. Cache capacity stays strictly bounded at 32 entries
        for i in 0..40usize {
            record_clipboard_image_cache(
                &cache,
                i as u64,
                100 + i,
                format!("note-{i}"),
                format!("01file{i:06}.png"),
            );
        }
        assert_eq!(cache.lock().unwrap().len(), CLIPBOARD_IMAGE_CACHE_LIMIT);

        let _ = fs::remove_dir_all(&tmp_dir);
    }
}
