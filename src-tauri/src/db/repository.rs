use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::{Mutex, MutexGuard};

use rusqlite::types::Value;
use rusqlite::{params, params_from_iter, Connection, OptionalExtension, Row};
use serde::Deserialize;
use serde_json::json;
use ulid::Ulid;

use crate::db::models::{
    current_platform, generate_pet_hook_token, is_valid_list_density, is_valid_pet_activity_level,
    is_valid_pet_desktop_zone_mode, is_valid_pet_double_click_action, is_valid_pet_event_frequency,
    is_valid_pet_focus_mode, is_valid_pet_id, is_valid_pet_mode, is_valid_pet_sedentary_minutes,
    is_valid_pet_size, is_valid_pet_strip_align, is_valid_reminder_auto_dismiss_seconds,
    is_valid_reminder_pet_advance_minutes, is_valid_skin_id, is_valid_update_mirror_mode,
    normalize_clipboard_capture_mode, normalize_default_sticky_opacity,
    normalize_drawer_collapsed_width, normalize_drawer_height, normalize_drawer_opacity,
    normalize_drawer_width, normalize_font_size_px, normalize_last_seen_version_opt,
    normalize_pet_ghost_opacity,
    normalize_pet_hook_port, normalize_pet_opacity, normalize_pet_sedentary_minutes,
    normalize_pet_strip_width_pct, normalize_reminder_auto_dismiss_seconds,
    normalize_reminder_pet_advance_minutes, normalize_update_check_interval_minutes,
    normalize_update_mirror_url, now_ms, validate_distinct_shortcut_strings, AppSettingsDto,
    CreateGroupInput, CreateNoteInput, GroupDto, ListNotesQuery, NoteBackupImportPreviewDto,
    NoteBackupImportResultDto, NoteDto, StickyWindowDto, TrayBadgeInfo, UpdateGroupInput,
    UpdateNoteInput, UpdateSettingsInput,
};
use crate::db::schema::{
    init_schema, META_APP_SETTINGS_JSON, META_DEVICE_ID, META_LAST_SYNC_CURSOR,
    META_ONBOARDING_PENDING, META_PET_AFFECTION_SCORE, META_PET_MEMORY_JSON, META_PET_RPG_JSON,
    META_REMINDER_WATERMARK_MS, META_STICKY_COORDS_V2_MIGRATED, META_SYNC_PROVIDER,
};

const MAX_AUTO_ARCHIVE_DONE_HOURS: u64 = 87_600;

fn meta_write_category(key: &str) -> &'static str {
    match key {
        META_APP_SETTINGS_JSON | META_ONBOARDING_PENDING => "settings",
        META_PET_AFFECTION_SCORE | META_PET_MEMORY_JSON | META_PET_RPG_JSON => "pet",
        _ => "other",
    }
}

pub struct NoteRepository {
    conn: Mutex<Connection>,
    // Always acquired BEFORE `conn` (never while holding `conn`) to serialize
    // read-modify-write updates on `app_settings_json` without deadlock.
    settings_write_lock: Mutex<()>,
}

impl NoteRepository {
    pub fn open(path: &Path) -> Result<Self, String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("failed to create database directory: {e}"))?;
        }
        let mut conn =
            Connection::open(path).map_err(|e| format!("failed to open SQLite database: {e}"))?;
        init_schema(&mut conn)?;
        Ok(Self {
            conn: Mutex::new(conn),
            settings_write_lock: Mutex::new(()),
        })
    }

    pub fn open_in_memory() -> Result<Self, String> {
        let mut conn = Connection::open_in_memory()
            .map_err(|e| format!("failed to open in-memory SQLite database: {e}"))?;
        init_schema(&mut conn)?;
        Ok(Self {
            conn: Mutex::new(conn),
            settings_write_lock: Mutex::new(()),
        })
    }

    fn lock_conn(&self) -> Result<MutexGuard<'_, Connection>, String> {
        self.conn
            .lock()
            .map_err(|e| format!("database mutex poisoned: {e}"))
    }

    fn lock_settings_write(&self) -> Result<MutexGuard<'_, ()>, String> {
        self.settings_write_lock
            .lock()
            .map_err(|e| format!("settings write mutex poisoned: {e}"))
    }

    // Read `app_settings_json` and `onboarding_pending` under a single connection lock
    // so concurrent onboarding completion cannot produce a torn read.
    fn read_raw_settings_state(&self) -> Result<(Option<String>, bool), String> {
        let conn = self.lock_conn()?;
        let raw: Option<String> = conn
            .query_row(
                "SELECT value FROM sync_meta WHERE key = ?1",
                params![META_APP_SETTINGS_JSON],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| format!("failed to read sync_meta '{META_APP_SETTINGS_JSON}': {e}"))?;
        let pending = if raw.is_none() {
            conn.query_row(
                "SELECT 1 FROM sync_meta WHERE key = ?1",
                params![META_ONBOARDING_PENDING],
                |row| row.get::<_, i64>(0),
            )
            .optional()
            .map_err(|e| format!("failed to read sync_meta '{META_ONBOARDING_PENDING}': {e}"))?
            .is_some()
        } else {
            false
        };
        Ok((raw, pending))
    }

    // Persist `app_settings_json` and optional `onboarding_pending` cleanup in one SQLite transaction.
    fn write_app_settings_atomic(
        &self,
        serialized: &str,
        clear_onboarding_pending: bool,
    ) -> Result<(), String> {
        let mut conn = self.lock_conn()?;
        let tx = conn
            .transaction()
            .map_err(|e| format!("failed to start settings transaction: {e}"))?;
        tx.execute(
            "INSERT INTO sync_meta (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![META_APP_SETTINGS_JSON, serialized],
        )
        .map_err(|e| format!("failed to write sync_meta '{META_APP_SETTINGS_JSON}': {e}"))?;
        if clear_onboarding_pending {
            tx.execute(
                "DELETE FROM sync_meta WHERE key = ?1",
                params![META_ONBOARDING_PENDING],
            )
            .map_err(|e| format!("failed to delete sync_meta '{META_ONBOARDING_PENDING}': {e}"))?;
        }
        tx.commit()
            .map_err(|e| format!("failed to commit settings transaction: {e}"))?;
        crate::diagnostics::record_db_write("settings");
        Ok(())
    }

    pub fn get_device_id(&self) -> Result<String, String> {
        let conn = self.lock_conn()?;
        read_device_id(&conn)
    }

    pub fn get_meta(&self, key: &str) -> Result<Option<String>, String> {
        let conn = self.lock_conn()?;
        conn.query_row(
            "SELECT value FROM sync_meta WHERE key = ?1",
            params![key],
            |row| row.get(0),
        )
        .optional()
        .map_err(|e| format!("failed to read sync_meta '{key}': {e}"))
    }

    pub fn set_meta(&self, key: &str, value: &str) -> Result<(), String> {
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT INTO sync_meta (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )
        .map_err(|e| format!("failed to write sync_meta '{key}': {e}"))?;
        crate::diagnostics::record_db_write(meta_write_category(key));
        Ok(())
    }

    pub fn delete_meta(&self, key: &str) -> Result<(), String> {
        let conn = self.lock_conn()?;
        let affected = conn
            .execute("DELETE FROM sync_meta WHERE key = ?1", params![key])
            .map_err(|e| format!("failed to delete sync_meta '{key}': {e}"))?;
        if affected > 0 {
            crate::diagnostics::record_db_write(meta_write_category(key));
        }
        Ok(())
    }

    pub fn count_pending_sync(&self) -> Result<i64, String> {
        let conn = self.lock_conn()?;
        let notes_pending: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM notes WHERE sync_status = 'pending'",
                [],
                |row| row.get(0),
            )
            .map_err(|e| format!("failed to count pending notes: {e}"))?;
        let groups_pending: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM groups WHERE sync_status = 'pending'",
                [],
                |row| row.get(0),
            )
            .map_err(|e| format!("failed to count pending groups: {e}"))?;
        Ok(notes_pending + groups_pending)
    }

    pub fn get_last_sync_cursor(&self) -> Result<Option<String>, String> {
        self.get_meta(META_LAST_SYNC_CURSOR)
    }

    pub fn get_sync_provider_name(&self) -> Result<String, String> {
        Ok(self
            .get_meta(META_SYNC_PROVIDER)?
            .unwrap_or_else(|| "noop".to_string()))
    }

    pub fn get_pet_affection(&self) -> i64 {
        self.get_meta(META_PET_AFFECTION_SCORE)
            .ok()
            .flatten()
            .and_then(|raw| raw.trim().parse::<i64>().ok())
            .map(|score| score.clamp(0, 100))
            .unwrap_or(20)
    }

    pub fn set_pet_affection(&self, score: i64) -> Result<i64, String> {
        let clamped = score.clamp(0, 100);
        self.set_meta(META_PET_AFFECTION_SCORE, &clamped.to_string())?;
        Ok(clamped)
    }

    /// Atomically persist `pet_rpg_json` and reverse-mirror `min(100, bond)` into
    /// `pet_affection_score` inside a single SQLite transaction (counting as 1 `"pet"` DB write).
    pub fn save_pet_rpg_and_affection(
        &self,
        rpg_json: &str,
        mirrored_affection: i64,
    ) -> Result<(), String> {
        let clamped = mirrored_affection.clamp(0, 100);
        let mut conn = self.lock_conn()?;
        let tx = conn
            .transaction()
            .map_err(|e| format!("failed to start pet_rpg transaction: {e}"))?;
        tx.execute(
            "INSERT INTO sync_meta (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![META_PET_RPG_JSON, rpg_json],
        )
        .map_err(|e| format!("failed to write sync_meta '{META_PET_RPG_JSON}': {e}"))?;
        tx.execute(
            "INSERT INTO sync_meta (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![META_PET_AFFECTION_SCORE, clamped.to_string()],
        )
        .map_err(|e| format!("failed to mirror sync_meta '{META_PET_AFFECTION_SCORE}': {e}"))?;
        tx.commit()
            .map_err(|e| format!("failed to commit pet_rpg transaction: {e}"))?;
        crate::diagnostics::record_db_write("pet");
        Ok(())
    }

    /// Atomically persist pet-only backup restore data (`pet_rpg_json`, optional `pet_memory_json`,
    /// and mirrored `pet_affection_score`) inside a single SQLite transaction.
    /// STRICT PRIVACY ISOLATION: NEVER touches `notes`, `groups`, `sticky_windows`, or `app_settings_json`.
    pub fn save_pet_backup_atomic(
        &self,
        rpg_json: &str,
        memory_json: Option<&str>,
        mirrored_affection: i64,
    ) -> Result<(), String> {
        let clamped = mirrored_affection.clamp(0, 100);
        let mut conn = self.lock_conn()?;
        let tx = conn
            .transaction()
            .map_err(|e| format!("failed to start pet_backup transaction: {e}"))?;
        tx.execute(
            "INSERT INTO sync_meta (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![META_PET_RPG_JSON, rpg_json],
        )
        .map_err(|e| format!("failed to write sync_meta '{META_PET_RPG_JSON}': {e}"))?;
        if let Some(mem_json) = memory_json {
            tx.execute(
                "INSERT INTO sync_meta (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![META_PET_MEMORY_JSON, mem_json],
            )
            .map_err(|e| format!("failed to write sync_meta '{META_PET_MEMORY_JSON}': {e}"))?;
        }
        tx.execute(
            "INSERT INTO sync_meta (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![META_PET_AFFECTION_SCORE, clamped.to_string()],
        )
        .map_err(|e| format!("failed to mirror sync_meta '{META_PET_AFFECTION_SCORE}': {e}"))?;
        tx.commit()
            .map_err(|e| format!("failed to commit pet_backup transaction: {e}"))?;
        crate::diagnostics::record_db_write("pet");
        Ok(())
    }

    // ==================== Groups ====================

    pub fn list_groups(&self) -> Result<Vec<GroupDto>, String> {
        let conn = self.lock_conn()?;
        list_groups_with_conn(&conn)
    }

    pub fn create_group(&self, input: CreateGroupInput) -> Result<GroupDto, String> {
        let name = input.name.trim().to_string();
        if name.is_empty() {
            return Err("group name cannot be empty".to_string());
        }
        let color = input.color.trim().to_string();
        if color.is_empty() {
            return Err("group color cannot be empty".to_string());
        }

        let conn = self.lock_conn()?;
        let device_id = read_device_id(&conn)?;
        let ts = now_ms();
        let id = Ulid::new().to_string();
        let next_order: f64 = conn
            .query_row(
                "SELECT COALESCE(MAX(sort_order), 0.0) + 1000.0 FROM groups WHERE deleted_at IS NULL",
                [],
                |row| row.get(0),
            )
            .map_err(|e| format!("failed to compute next group sort_order: {e}"))?;

        conn.execute(
            "INSERT INTO groups
                (id, name, color, sort_order, created_at, updated_at, deleted_at, version, device_id, sync_status)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, NULL, 1, ?7, 'pending')",
            params![id, name, color, next_order, ts, ts, device_id],
        )
        .map_err(|e| format!("failed to insert group: {e}"))?;
        crate::diagnostics::record_db_write("other");

        Ok(GroupDto {
            id,
            name,
            color,
            sort_order: next_order,
            created_at: ts,
            updated_at: ts,
            version: 1,
        })
    }

    pub fn update_group(&self, input: UpdateGroupInput) -> Result<GroupDto, String> {
        let id = input.id.trim().to_string();
        if id.is_empty() {
            return Err("group id cannot be empty".to_string());
        }

        let conn = self.lock_conn()?;
        let mut group: GroupDto = conn
            .query_row(
                "SELECT id, name, color, sort_order, created_at, updated_at, version
                 FROM groups
                 WHERE id = ?1 AND deleted_at IS NULL",
                params![id],
                map_group_row,
            )
            .optional()
            .map_err(|e| format!("failed to load group '{id}': {e}"))?
            .ok_or_else(|| format!("group not found: {id}"))?;

        if let Some(raw_name) = input.name {
            let trimmed = raw_name.trim().to_string();
            if trimmed.is_empty() {
                return Err("分组名称不能为空".to_string());
            }
            if trimmed.chars().count() > 24 {
                return Err("分组名称不能超过 24 个字符".to_string());
            }
            group.name = trimmed;
        }
        if let Some(raw_color) = input.color {
            let trimmed = raw_color.trim().to_string();
            if !is_valid_hex_color(&trimmed) {
                return Err(format!("无效的分组颜色: {trimmed}"));
            }
            group.color = trimmed;
        }

        let ts = now_ms();
        group.updated_at = ts;
        group.version += 1;

        conn.execute(
            "UPDATE groups
             SET name = ?1, color = ?2, updated_at = ?3, version = ?4, sync_status = 'pending'
             WHERE id = ?5 AND deleted_at IS NULL",
            params![group.name, group.color, group.updated_at, group.version, group.id],
        )
        .map_err(|e| format!("failed to update group: {e}"))?;
        crate::diagnostics::record_db_write("other");

        Ok(group)
    }

    pub fn delete_group(&self, id: &str) -> Result<(), String> {
        let mut conn = self.lock_conn()?;
        let tx = conn
            .transaction()
            .map_err(|e| format!("failed to start delete_group transaction: {e}"))?;
        let ts = now_ms();

        let affected = tx
            .execute(
                "UPDATE groups
                 SET deleted_at = ?1, updated_at = ?1, version = version + 1, sync_status = 'pending'
                 WHERE id = ?2 AND deleted_at IS NULL",
                params![ts, id],
            )
            .map_err(|e| format!("failed to soft-delete group: {e}"))?;

        if affected == 0 {
            return Err(format!("group not found: {id}"));
        }

        // Move active notes in this group back to inbox (group_id = NULL)
        tx.execute(
            "UPDATE notes
             SET group_id = NULL, updated_at = ?1, version = version + 1, sync_status = 'pending'
             WHERE group_id = ?2 AND deleted_at IS NULL",
            params![ts, id],
        )
        .map_err(|e| format!("failed to detach notes from deleted group: {e}"))?;

        tx.commit()
            .map_err(|e| format!("failed to commit delete_group transaction: {e}"))?;
        crate::diagnostics::record_db_write("other");
        Ok(())
    }

    // ==================== Notes ====================

    pub fn list_notes(&self, query: ListNotesQuery) -> Result<Vec<NoteDto>, String> {
        let conn = self.lock_conn()?;
        list_notes_with_conn(&conn, &query)
    }

    pub fn get_note(&self, id: &str) -> Result<Option<NoteDto>, String> {
        let conn = self.lock_conn()?;
        read_note_by_id(&conn, id, false)
    }

    /// Find the newest active (non-deleted, non-archived) note whose normalized `title` and
    /// `content` (CRLF/CR -> LF, outer whitespace trimmed) exactly match the given values.
    pub fn find_duplicate_active_note(
        &self,
        title: &str,
        content: &str,
    ) -> Result<Option<NoteDto>, String> {
        let norm_title = normalize_note_dedupe_text(title);
        if norm_title.is_empty() {
            return Ok(None);
        }
        let norm_content = normalize_note_dedupe_text(content);

        let conn = self.lock_conn()?;
        let mut stmt = conn
            .prepare(
                "SELECT id, title, content
                 FROM notes
                 WHERE deleted_at IS NULL AND is_archived = 0
                 ORDER BY updated_at DESC, created_at DESC",
            )
            .map_err(|e| format!("failed to prepare find_duplicate_active_note: {e}"))?;

        let mut rows = stmt
            .query([])
            .map_err(|e| format!("failed to query active notes for dedupe: {e}"))?;

        let mut matched_id: Option<String> = None;
        while let Some(row) = rows
            .next()
            .map_err(|e| format!("failed to read active note row for dedupe: {e}"))?
        {
            let row_id: String = row
                .get(0)
                .map_err(|e| format!("failed to decode note id for dedupe: {e}"))?;
            let row_title: String = row
                .get(1)
                .map_err(|e| format!("failed to decode note title for dedupe: {e}"))?;
            if normalize_note_dedupe_text(&row_title) != norm_title {
                continue;
            }
            let row_content: String = row
                .get(2)
                .map_err(|e| format!("failed to decode note content for dedupe: {e}"))?;
            if normalize_note_dedupe_text(&row_content) == norm_content {
                matched_id = Some(row_id);
                break;
            }
        }
        drop(rows);
        drop(stmt);

        match matched_id {
            Some(id) => read_note_by_id(&conn, &id, false),
            None => Ok(None),
        }
    }

    /// Return the most recent active (non-deleted, non-archived) notes that embed at least one
    /// local attachment (`data-zmemo-att=`), ordered newest-first, for restart-safe image dedupe.
    pub fn list_recent_active_attachment_notes(&self, limit: usize) -> Result<Vec<NoteDto>, String> {
        if limit == 0 {
            return Ok(Vec::new());
        }
        let conn = self.lock_conn()?;
        let mut stmt = conn
            .prepare(
                "SELECT id, group_id, title, content, is_done, done_at, is_pinned,
                        is_menubar_pinned, is_archived, is_private, sort_order, remind_at, remind_repeat,
                        created_at, updated_at, deleted_at, version, device_id, sync_status
                 FROM notes
                 WHERE deleted_at IS NULL AND is_archived = 0 AND content LIKE '%data-zmemo-att=%'
                 ORDER BY updated_at DESC, created_at DESC
                 LIMIT ?1",
            )
            .map_err(|e| format!("failed to prepare list_recent_active_attachment_notes: {e}"))?;

        let rows = stmt
            .query_map(params![limit as i64], map_note_row)
            .map_err(|e| format!("failed to query recent attachment notes: {e}"))?;

        let mut notes = Vec::new();
        for row in rows {
            notes.push(row.map_err(|e| format!("failed to decode attachment note row: {e}"))?);
        }
        Ok(notes)
    }

    pub fn create_note(&self, input: CreateNoteInput) -> Result<NoteDto, String> {
        let title = input.title.trim().to_string();
        if title.is_empty() {
            return Err("note title cannot be empty".to_string());
        }
        let content = input.content.unwrap_or_default();
        let group_id = input
            .group_id
            .map(|g| g.trim().to_string())
            .filter(|g| !g.is_empty());

        let remind_repeat = if input.remind_at.is_some() {
            normalize_remind_repeat(input.remind_repeat.as_deref())?
        } else {
            None
        };

        let conn = self.lock_conn()?;
        if let Some(ref gid) = group_id {
            ensure_active_group_exists(&conn, gid)?;
        }

        let device_id = read_device_id(&conn)?;
        let ts = now_ms();
        let id = Ulid::new().to_string();
        let next_order: f64 = conn
            .query_row(
                "SELECT COALESCE(MAX(sort_order), 0.0) + 1000.0 FROM notes",
                [],
                |row| row.get(0),
            )
            .map_err(|e| format!("failed to compute next note sort_order: {e}"))?;

        let is_private = input.is_private.unwrap_or(false);
        conn.execute(
            "INSERT INTO notes
                (id, group_id, title, content, is_done, done_at, is_pinned, is_menubar_pinned,
                 is_archived, is_private, sort_order, remind_at, remind_repeat, created_at, updated_at,
                 deleted_at, version, device_id, sync_status)
             VALUES (?1, ?2, ?3, ?4, 0, NULL, 0, 0, 0, ?5, ?6, ?7, ?8, ?9, ?10, NULL, 1, ?11, 'pending')",
            params![
                id,
                group_id,
                title,
                content,
                bool_to_i64(is_private),
                next_order,
                input.remind_at,
                remind_repeat,
                ts,
                ts,
                device_id
            ],
        )
        .map_err(|e| format!("failed to insert note: {e}"))?;
        crate::diagnostics::record_db_write("notes");

        Ok(NoteDto {
            id,
            group_id,
            title,
            content,
            is_done: false,
            done_at: None,
            is_pinned: false,
            is_menubar_pinned: false,
            is_archived: false,
            is_private,
            sort_order: next_order,
            remind_at: input.remind_at,
            remind_repeat,
            created_at: ts,
            updated_at: ts,
            deleted_at: None,
            version: 1,
            device_id,
            sync_status: "pending".to_string(),
        })
    }

    pub fn update_note(&self, input: UpdateNoteInput) -> Result<NoteDto, String> {
        let conn = self.lock_conn()?;
        let mut note = read_note_by_id(&conn, &input.id, false)?
            .ok_or_else(|| format!("note not found: {}", input.id))?;
        let current_version = note.version;

        let next_title = match input.title {
            Some(title) => {
                let trimmed = title.trim().to_string();
                if trimmed.is_empty() {
                    return Err("note title cannot be empty".to_string());
                }
                Some(trimmed)
            }
            None => None,
        };

        let next_group_patch: Option<Option<String>> = if input.clear_group.unwrap_or(false) {
            Some(None)
        } else if let Some(gid) = input.group_id {
            let trimmed = gid.trim().to_string();
            if trimmed.is_empty() {
                Some(None)
            } else {
                ensure_active_group_exists(&conn, &trimmed)?;
                Some(Some(trimmed))
            }
        } else {
            None
        };

        let next_remind_patch: Option<Option<i64>> = if input.clear_remind.unwrap_or(false) {
            Some(None)
        } else {
            input.remind_at.map(Some)
        };

        let next_repeat_patch: Option<Option<String>> = if input.clear_remind.unwrap_or(false)
            || input.clear_remind_repeat.unwrap_or(false)
        {
            Some(None)
        } else if let Some(ref raw) = input.remind_repeat {
            Some(normalize_remind_repeat(Some(raw.as_str()))?)
        } else {
            None
        };

        if let Some(expected_version) = input.expected_version {
            if current_version != expected_version {
                let has_field_bases = input.base_title.is_some()
                    || input.base_content.is_some()
                    || input.base_group_id.is_some()
                    || input.base_remind_at.is_some()
                    || input.base_remind_repeat.is_some()
                    || input.base_is_pinned.is_some()
                    || input.base_is_private.is_some();

                if !has_field_bases {
                    return Err(
                        "NOTE_CONFLICT: 该备忘已在其他窗口修改，已保留当前草稿".to_string(),
                    );
                }

                let mut conflicting_fields: Vec<&'static str> = Vec::new();
                if let Some(ref incoming) = next_title {
                    let conflicted = match input.base_title.as_deref() {
                        Some(base) => note.title != base && note.title != *incoming,
                        None => note.title != *incoming,
                    };
                    if conflicted {
                        conflicting_fields.push("标题");
                    }
                }
                if let Some(ref incoming) = input.content {
                    let conflicted = match input.base_content.as_deref() {
                        Some(base) => note.content != base && note.content != *incoming,
                        None => note.content != *incoming,
                    };
                    if conflicted {
                        conflicting_fields.push("内容");
                    }
                }
                if let Some(ref incoming) = next_group_patch {
                    let conflicted = match input.base_group_id.as_ref() {
                        Some(base) => note.group_id != *base && note.group_id != *incoming,
                        None => note.group_id != *incoming,
                    };
                    if conflicted {
                        conflicting_fields.push("分组");
                    }
                }
                if let Some(incoming) = next_remind_patch {
                    let conflicted = match input.base_remind_at {
                        Some(base) => note.remind_at != base && note.remind_at != incoming,
                        None => note.remind_at != incoming,
                    };
                    if conflicted {
                        conflicting_fields.push("提醒");
                    }
                }
                if let Some(ref incoming) = next_repeat_patch {
                    let conflicted = match input.base_remind_repeat.as_ref() {
                        Some(base) => note.remind_repeat != *base && note.remind_repeat != *incoming,
                        None => note.remind_repeat != *incoming,
                    };
                    if conflicted && !conflicting_fields.contains(&"提醒") {
                        conflicting_fields.push("提醒");
                    }
                }
                if let Some(incoming) = input.is_pinned {
                    let conflicted = match input.base_is_pinned {
                        Some(base) => note.is_pinned != base && note.is_pinned != incoming,
                        None => note.is_pinned != incoming,
                    };
                    if conflicted {
                        conflicting_fields.push("置顶状态");
                    }
                }
                if let Some(incoming) = input.is_private {
                    let conflicted = match input.base_is_private {
                        Some(base) => note.is_private != base && note.is_private != incoming,
                        None => note.is_private != incoming,
                    };
                    if conflicted {
                        conflicting_fields.push("隐私状态");
                    }
                }

                if !conflicting_fields.is_empty() {
                    return Err(format!(
                        "NOTE_CONFLICT: 该备忘的{}已在其他窗口修改，已保留当前草稿",
                        conflicting_fields.join("、")
                    ));
                }
            }
        }

        if let Some(title) = next_title {
            note.title = title;
        }
        if let Some(content) = input.content {
            note.content = content;
        }
        if let Some(group_id) = next_group_patch {
            note.group_id = group_id;
        }
        if let Some(is_pinned) = input.is_pinned {
            note.is_pinned = is_pinned;
        }
        if let Some(is_private) = input.is_private {
            note.is_private = is_private;
        }
        if let Some(remind_at) = next_remind_patch {
            note.remind_at = remind_at;
        }
        if let Some(remind_repeat) = next_repeat_patch {
            note.remind_repeat = remind_repeat;
        }
        if note.remind_at.is_none() {
            note.remind_repeat = None;
        }

        let ts = now_ms();
        note.updated_at = ts;
        note.version = current_version + 1;
        note.sync_status = "pending".to_string();

        let affected = conn
            .execute(
                "UPDATE notes
                 SET title = ?1, content = ?2, group_id = ?3, is_pinned = ?4, is_private = ?5,
                     remind_at = ?6, remind_repeat = ?7, updated_at = ?8, version = ?9, sync_status = 'pending'
                 WHERE id = ?10 AND version = ?11 AND deleted_at IS NULL",
                params![
                    note.title,
                    note.content,
                    note.group_id,
                    bool_to_i64(note.is_pinned),
                    bool_to_i64(note.is_private),
                    note.remind_at,
                    note.remind_repeat,
                    note.updated_at,
                    note.version,
                    note.id,
                    current_version
                ],
            )
            .map_err(|e| format!("failed to update note: {e}"))?;
        if affected == 0 {
            return Err("NOTE_CONFLICT: 该备忘已在其他窗口修改，已保留当前草稿".to_string());
        }
        crate::diagnostics::record_db_write("notes");

        Ok(note)
    }

    pub fn toggle_note_done(&self, id: &str) -> Result<NoteDto, String> {
        self.toggle_note_done_at(id, now_ms())
    }

    pub fn toggle_note_done_at(&self, id: &str, ts: i64) -> Result<NoteDto, String> {
        let mut conn = self.lock_conn()?;
        let mut note =
            read_note_by_id(&conn, id, false)?.ok_or_else(|| format!("note not found: {id}"))?;

        // Recurring undone note: atomically record a completed check-in for today AND roll the
        // original note forward to the next future cycle so torn-off stickies stay intact!
        if !note.is_done {
            if let (Some(base_remind), Some(repeat_rule)) =
                (note.remind_at, note.remind_repeat.clone())
            {
                if let Some(next_remind) = compute_next_repeat_ms(base_remind, &repeat_rule, ts) {
                    let device_id = read_device_id(&conn)?;
                    let tx = conn
                        .transaction()
                        .map_err(|e| format!("failed to start recurring toggle tx: {e}"))?;
                    let checkin_id = Ulid::new().to_string();
                    tx.execute(
                        "INSERT INTO notes
                            (id, group_id, title, content, is_done, done_at, is_pinned,
                             is_menubar_pinned, is_archived, sort_order, remind_at, remind_repeat,
                             created_at, updated_at, deleted_at, version, device_id, sync_status)
                         VALUES (?1, ?2, ?3, ?4, 1, ?5, 0, 0, 0, ?6, ?7, NULL, ?8, ?9, NULL, 1, ?10, 'pending')",
                        params![
                            checkin_id,
                            note.group_id,
                            note.title,
                            note.content,
                            ts,
                            note.sort_order,
                            base_remind,
                            ts,
                            ts,
                            device_id
                        ],
                    )
                    .map_err(|e| format!("failed to insert recurring check-in record: {e}"))?;

                    note.remind_at = Some(next_remind);
                    note.updated_at = ts;
                    note.version += 1;
                    note.sync_status = "pending".to_string();

                    tx.execute(
                        "UPDATE notes
                         SET is_done = 0, done_at = NULL, remind_at = ?1,
                             updated_at = ?2, version = ?3, sync_status = 'pending'
                         WHERE id = ?4 AND deleted_at IS NULL",
                        params![note.remind_at, note.updated_at, note.version, note.id],
                    )
                    .map_err(|e| format!("failed to roll recurring note forward: {e}"))?;

                    tx.commit()
                        .map_err(|e| format!("failed to commit recurring toggle tx: {e}"))?;
                    crate::diagnostics::record_db_write("notes");
                    return Ok(note);
                }
            }
        }

        note.is_done = !note.is_done;
        note.done_at = if note.is_done { Some(ts) } else { None };
        note.updated_at = ts;
        note.version += 1;
        note.sync_status = "pending".to_string();

        conn.execute(
            "UPDATE notes
             SET is_done = ?1, done_at = ?2, updated_at = ?3, version = ?4, sync_status = 'pending'
             WHERE id = ?5 AND deleted_at IS NULL",
            params![
                bool_to_i64(note.is_done),
                note.done_at,
                note.updated_at,
                note.version,
                note.id
            ],
        )
        .map_err(|e| format!("failed to toggle note done state: {e}"))?;
        crate::diagnostics::record_db_write("notes");

        Ok(note)
    }

    /// Atomically mark a note as done if it is currently undone.
    /// Returns:
    /// - `Ok(None)` if the note does not exist (or is soft-deleted).
    /// - `Ok(Some((note, false, note.done_at)))` if already done (zero DB writes).
    /// - `Ok(Some((updated, true, prev_done_at)))` if transitioned from undone to done (or rolled forward for recurring notes).
    pub fn mark_note_done(&self, id: &str) -> Result<Option<(NoteDto, bool, Option<i64>)>, String> {
        self.mark_note_done_at(id, now_ms())
    }

    pub fn mark_note_done_at(
        &self,
        id: &str,
        ts: i64,
    ) -> Result<Option<(NoteDto, bool, Option<i64>)>, String> {
        let mut conn = self.lock_conn()?;
        let Some(mut note) = read_note_by_id(&conn, id, false)? else {
            return Ok(None);
        };
        if note.is_done {
            let prev_done_at = note.done_at;
            return Ok(Some((note, false, prev_done_at)));
        }

        let prev_done_at = note.done_at;
        if let (Some(base_remind), Some(repeat_rule)) =
            (note.remind_at, note.remind_repeat.clone())
        {
            if let Some(next_remind) = compute_next_repeat_ms(base_remind, &repeat_rule, ts) {
                let device_id = read_device_id(&conn)?;
                let tx = conn
                    .transaction()
                    .map_err(|e| format!("failed to start recurring mark_done tx: {e}"))?;
                let checkin_id = Ulid::new().to_string();
                tx.execute(
                    "INSERT INTO notes
                        (id, group_id, title, content, is_done, done_at, is_pinned,
                         is_menubar_pinned, is_archived, sort_order, remind_at, remind_repeat,
                         created_at, updated_at, deleted_at, version, device_id, sync_status)
                     VALUES (?1, ?2, ?3, ?4, 1, ?5, 0, 0, 0, ?6, ?7, NULL, ?8, ?9, NULL, 1, ?10, 'pending')",
                    params![
                        checkin_id,
                        note.group_id,
                        note.title,
                        note.content,
                        ts,
                        note.sort_order,
                        base_remind,
                        ts,
                        ts,
                        device_id
                    ],
                )
                .map_err(|e| format!("failed to insert recurring check-in record: {e}"))?;

                note.remind_at = Some(next_remind);
                note.updated_at = ts;
                note.version += 1;
                note.sync_status = "pending".to_string();

                tx.execute(
                    "UPDATE notes
                     SET is_done = 0, done_at = NULL, remind_at = ?1,
                         updated_at = ?2, version = ?3, sync_status = 'pending'
                     WHERE id = ?4 AND deleted_at IS NULL AND is_done = 0",
                    params![note.remind_at, note.updated_at, note.version, note.id],
                )
                .map_err(|e| format!("failed to roll recurring note forward: {e}"))?;

                tx.commit()
                    .map_err(|e| format!("failed to commit recurring mark_done tx: {e}"))?;
                crate::diagnostics::record_db_write("notes");
                return Ok(Some((note, true, prev_done_at)));
            }
        }

        let affected = conn
            .execute(
                "UPDATE notes
                 SET is_done = 1, done_at = ?1, updated_at = ?1,
                     version = version + 1, sync_status = 'pending'
                 WHERE id = ?2 AND deleted_at IS NULL AND is_done = 0",
                params![ts, id],
            )
            .map_err(|e| format!("failed to mark note done: {e}"))?;

        if affected == 0 {
            let Some(current) = read_note_by_id(&conn, id, false)? else {
                return Ok(None);
            };
            let current_done_at = current.done_at;
            return Ok(Some((current, false, current_done_at)));
        }

        crate::diagnostics::record_db_write("notes");
        let updated = read_note_by_id(&conn, id, false)?
            .ok_or_else(|| format!("failed to reload completed note: {id}"))?;
        Ok(Some((updated, true, prev_done_at)))
    }

    pub fn set_note_archived(&self, id: &str, archived: bool) -> Result<NoteDto, String> {
        let conn = self.lock_conn()?;
        let mut note =
            read_note_by_id(&conn, id, false)?.ok_or_else(|| format!("note not found: {id}"))?;

        let ts = now_ms();
        note.is_archived = archived;
        if archived {
            note.is_menubar_pinned = false;
        }
        note.updated_at = ts;
        note.version += 1;
        note.sync_status = "pending".to_string();

        conn.execute(
            "UPDATE notes
             SET is_archived = ?1, is_menubar_pinned = ?2, updated_at = ?3, version = ?4, sync_status = 'pending'
             WHERE id = ?5 AND deleted_at IS NULL",
            params![
                bool_to_i64(note.is_archived),
                bool_to_i64(note.is_menubar_pinned),
                note.updated_at,
                note.version,
                note.id
            ],
        )
        .map_err(|e| format!("failed to update note archive state: {e}"))?;
        crate::diagnostics::record_db_write("notes");

        Ok(note)
    }

    pub fn pin_note_to_menubar(&self, id: Option<&str>) -> Result<(), String> {
        let mut conn = self.lock_conn()?;
        let tx = conn
            .transaction()
            .map_err(|e| format!("failed to start pin_note_to_menubar transaction: {e}"))?;
        let ts = now_ms();

        match id.map(str::trim).filter(|s| !s.is_empty()) {
            Some(target_id) => {
                let exists: Option<i64> = tx
                    .query_row(
                        "SELECT 1 FROM notes WHERE id = ?1 AND deleted_at IS NULL",
                        params![target_id],
                        |row| row.get(0),
                    )
                    .optional()
                    .map_err(|e| format!("failed to check note existence: {e}"))?;

                if exists.is_none() {
                    return Err(format!("note not found: {target_id}"));
                }

                // Enforce exclusivity: unpin any previously pinned note
                tx.execute(
                    "UPDATE notes
                     SET is_menubar_pinned = 0, updated_at = ?1, version = version + 1, sync_status = 'pending'
                     WHERE is_menubar_pinned = 1 AND id != ?2",
                    params![ts, target_id],
                )
                .map_err(|e| format!("failed to clear previous menubar pin: {e}"))?;

                tx.execute(
                    "UPDATE notes
                     SET is_menubar_pinned = 1, is_archived = 0, updated_at = ?1, version = version + 1, sync_status = 'pending'
                     WHERE id = ?2 AND deleted_at IS NULL",
                    params![ts, target_id],
                )
                .map_err(|e| format!("failed to pin note to menubar: {e}"))?;
            }
            None => {
                tx.execute(
                    "UPDATE notes
                     SET is_menubar_pinned = 0, updated_at = ?1, version = version + 1, sync_status = 'pending'
                     WHERE is_menubar_pinned = 1",
                    params![ts],
                )
                .map_err(|e| format!("failed to unpin menubar note: {e}"))?;
            }
        }

        tx.commit()
            .map_err(|e| format!("failed to commit pin_note_to_menubar transaction: {e}"))?;
        crate::diagnostics::record_db_write("notes");
        Ok(())
    }

    pub fn delete_note(&self, id: &str) -> Result<(), String> {
        let conn = self.lock_conn()?;
        let ts = now_ms();
        let affected = conn
            .execute(
                "UPDATE notes
                 SET deleted_at = ?1, is_menubar_pinned = 0, updated_at = ?1,
                     version = version + 1, sync_status = 'pending'
                 WHERE id = ?2 AND deleted_at IS NULL",
                params![ts, id],
            )
            .map_err(|e| format!("failed to soft-delete note: {e}"))?;

        if affected == 0 {
            return Err(format!("note not found: {id}"));
        }
        crate::diagnostics::record_db_write("notes");
        Ok(())
    }

    pub fn restore_note(&self, id: &str) -> Result<NoteDto, String> {
        let conn = self.lock_conn()?;
        let existing = read_note_by_id(&conn, id, true)?
            .ok_or_else(|| format!("note not found for restore: {id}"))?;

        let restored_group_id = match existing.group_id {
            Some(ref gid) => {
                let active: Option<i64> = conn
                    .query_row(
                        "SELECT 1 FROM groups WHERE id = ?1 AND deleted_at IS NULL",
                        params![gid],
                        |row| row.get(0),
                    )
                    .optional()
                    .map_err(|e| format!("failed to check group for restored note: {e}"))?;
                if active.is_some() {
                    Some(gid.clone())
                } else {
                    None
                }
            }
            None => None,
        };

        let ts = now_ms();
        conn.execute(
            "UPDATE notes
             SET deleted_at = NULL, group_id = ?1, updated_at = ?2, version = version + 1, sync_status = 'pending'
             WHERE id = ?3",
            params![restored_group_id, ts, existing.id],
        )
        .map_err(|e| format!("failed to restore note: {e}"))?;
        crate::diagnostics::record_db_write("notes");

        read_note_by_id(&conn, id, false)?
            .ok_or_else(|| format!("failed to reload restored note: {id}"))
    }

    // ==================== Trash (Soft-Deleted Notes) ====================

    pub fn list_deleted_notes(&self) -> Result<Vec<NoteDto>, String> {
        let conn = self.lock_conn()?;
        let mut stmt = conn
            .prepare(
                "SELECT id, group_id, title, content, is_done, done_at, is_pinned,
                        is_menubar_pinned, is_archived, is_private, sort_order, remind_at, remind_repeat,
                        created_at, updated_at, deleted_at, version, device_id, sync_status
                 FROM notes
                 WHERE deleted_at IS NOT NULL
                 ORDER BY deleted_at DESC, updated_at DESC",
            )
            .map_err(|e| format!("failed to prepare list_deleted_notes: {e}"))?;

        let rows = stmt
            .query_map([], map_note_row)
            .map_err(|e| format!("failed to query deleted notes: {e}"))?;

        let mut notes = Vec::new();
        for row in rows {
            notes.push(row.map_err(|e| format!("failed to decode deleted note row: {e}"))?);
        }
        Ok(notes)
    }

    pub fn purge_deleted_note(&self, id: &str) -> Result<bool, String> {
        let conn = self.lock_conn()?;
        let affected = conn
            .execute(
                "DELETE FROM notes WHERE id = ?1 AND deleted_at IS NOT NULL",
                params![id],
            )
            .map_err(|e| format!("failed to purge deleted note '{id}': {e}"))?;
        if affected > 0 {
            crate::diagnostics::record_db_write("notes");
        }
        Ok(affected > 0)
    }

    pub fn empty_trash(&self) -> Result<u64, String> {
        let conn = self.lock_conn()?;
        let affected = conn
            .execute("DELETE FROM notes WHERE deleted_at IS NOT NULL", [])
            .map_err(|e| format!("failed to empty trash: {e}"))?;
        if affected > 0 {
            crate::diagnostics::record_db_write("notes");
        }
        Ok(affected as u64)
    }

    pub fn purge_expired_trash(&self, max_age_days: u64) -> Result<u64, String> {
        self.purge_expired_trash_at(now_ms(), max_age_days)
    }

    pub fn purge_expired_trash_at(&self, current_ms: i64, max_age_days: u64) -> Result<u64, String> {
        if max_age_days == 0 {
            return Ok(0);
        }
        let cutoff = current_ms.saturating_sub(
            i64::try_from(max_age_days)
                .unwrap_or(30)
                .saturating_mul(86_400_000),
        );
        let conn = self.lock_conn()?;
        let affected = conn
            .execute(
                "DELETE FROM notes WHERE deleted_at IS NOT NULL AND deleted_at <= ?1",
                params![cutoff],
            )
            .map_err(|e| format!("failed to purge expired trash: {e}"))?;
        if affected > 0 {
            crate::diagnostics::record_db_write("notes");
        }
        Ok(affected as u64)
    }

    /// Collect every attachment filename (`data-zmemo-att="..."`) still referenced by any row in
    /// `notes` (active, archived, or recoverable in trash) so orphan pruning stays 100% safe.
    pub fn collect_referenced_attachments(&self) -> Result<HashSet<String>, String> {
        let conn = self.lock_conn()?;
        let mut stmt = conn
            .prepare("SELECT content FROM notes WHERE content LIKE '%data-zmemo-att=%'")
            .map_err(|e| format!("failed to query attachment references: {e}"))?;
        let rows = stmt
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(|e| format!("failed to scan attachment references: {e}"))?;
        let mut referenced = HashSet::new();
        for row in rows {
            if let Ok(content) = row {
                extract_attachment_names_from_html(&content, &mut referenced);
            }
        }
        Ok(referenced)
    }

    // ==================== JSON Backup Preview & Idempotent Import ====================

    pub fn preview_notes_import(&self, raw_json: &str) -> Result<NoteBackupImportPreviewDto, String> {
        let backup = parse_notes_backup_json(raw_json)?;
        let conn = self.lock_conn()?;
        let existing_groups = load_all_group_timestamps(&conn)?;
        let existing_notes = load_all_note_timestamps(&conn)?;

        let mut groups_to_add = 0usize;
        let mut groups_to_update = 0usize;
        for g in &backup.groups {
            match existing_groups.get(&g.id) {
                None => groups_to_add += 1,
                Some(&(local_updated, local_deleted)) => {
                    if g.updated_at > local_updated || (local_deleted && g.updated_at >= local_updated) {
                        groups_to_update += 1;
                    }
                }
            }
        }

        let mut notes_to_add = 0usize;
        let mut notes_to_update = 0usize;
        let mut notes_skipped = 0usize;
        for n in &backup.notes {
            match existing_notes.get(&n.id) {
                None => notes_to_add += 1,
                Some(&(local_updated, local_deleted)) => {
                    if n.updated_at > local_updated || (local_deleted && n.updated_at >= local_updated) {
                        notes_to_update += 1;
                    } else {
                        notes_skipped += 1;
                    }
                }
            }
        }

        Ok(NoteBackupImportPreviewDto {
            groups_to_add,
            groups_to_update,
            notes_to_add,
            notes_to_update,
            notes_skipped,
            total_groups: backup.groups.len(),
            total_notes: backup.notes.len(),
        })
    }

    pub fn import_notes_json(&self, raw_json: &str) -> Result<NoteBackupImportResultDto, String> {
        let backup = parse_notes_backup_json(raw_json)?;
        let mut conn = self.lock_conn()?;
        let fallback_device_id = read_device_id(&conn)?;
        let existing_groups = load_all_group_timestamps(&conn)?;
        let existing_notes = load_all_note_timestamps(&conn)?;

        let tx = conn
            .transaction()
            .map_err(|e| format!("failed to start import_notes_json tx: {e}"))?;

        let mut groups_added = 0usize;
        let mut groups_updated = 0usize;
        for g in &backup.groups {
            match existing_groups.get(&g.id) {
                None => {
                    tx.execute(
                        "INSERT INTO groups
                            (id, name, color, sort_order, created_at, updated_at, deleted_at,
                             version, device_id, sync_status)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, NULL, ?7, ?8, 'pending')",
                        params![
                            g.id,
                            g.name,
                            g.color,
                            g.sort_order,
                            g.created_at,
                            g.updated_at,
                            g.version.max(1),
                            fallback_device_id
                        ],
                    )
                    .map_err(|e| format!("failed to insert imported group '{}': {e}", g.id))?;
                    groups_added += 1;
                }
                Some(&(local_updated, local_deleted)) => {
                    if g.updated_at > local_updated || (local_deleted && g.updated_at >= local_updated) {
                        tx.execute(
                            "UPDATE groups
                             SET name = ?1, color = ?2, sort_order = ?3, updated_at = ?4,
                                 deleted_at = NULL, version = MAX(version, ?5) + 1, sync_status = 'pending'
                             WHERE id = ?6",
                            params![
                                g.name,
                                g.color,
                                g.sort_order,
                                g.updated_at,
                                g.version.max(1),
                                g.id
                            ],
                        )
                        .map_err(|e| format!("failed to update imported group '{}': {e}", g.id))?;
                        groups_updated += 1;
                    }
                }
            }
        }

        // Collect all currently active group IDs inside the transaction so foreign keys never break
        let active_group_ids: HashSet<String> = {
            let mut stmt = tx
                .prepare("SELECT id FROM groups WHERE deleted_at IS NULL")
                .map_err(|e| format!("failed to list active groups during import: {e}"))?;
            let rows = stmt
                .query_map([], |row| row.get::<_, String>(0))
                .map_err(|e| format!("failed to read active groups during import: {e}"))?;
            let mut set = HashSet::new();
            for row in rows {
                if let Ok(gid) = row {
                    set.insert(gid);
                }
            }
            set
        };

        let mut notes_added = 0usize;
        let mut notes_updated = 0usize;
        let mut notes_skipped = 0usize;
        for n in &backup.notes {
            let safe_group_id = n
                .group_id
                .as_ref()
                .filter(|gid| active_group_ids.contains(gid.as_str()))
                .cloned();
            let safe_repeat = if n.remind_at.is_some() {
                normalize_remind_repeat(n.remind_repeat.as_deref()).unwrap_or(None)
            } else {
                None
            };
            let dev = n
                .device_id
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(&fallback_device_id);

            match existing_notes.get(&n.id) {
                None => {
                    tx.execute(
                        "INSERT INTO notes
                            (id, group_id, title, content, is_done, done_at, is_pinned,
                             is_menubar_pinned, is_archived, is_private, sort_order, remind_at, remind_repeat,
                             created_at, updated_at, deleted_at, version, device_id, sync_status)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 0, ?8, ?9, ?10, ?11, ?12, ?13, ?14, NULL, ?15, ?16, 'pending')",
                        params![
                            n.id,
                            safe_group_id,
                            n.title,
                            n.content,
                            bool_to_i64(n.is_done),
                            n.done_at,
                            bool_to_i64(n.is_pinned),
                            bool_to_i64(n.is_archived),
                            bool_to_i64(n.is_private),
                            n.sort_order,
                            n.remind_at,
                            safe_repeat,
                            n.created_at,
                            n.updated_at,
                            n.version.max(1),
                            dev
                        ],
                    )
                    .map_err(|e| format!("failed to insert imported note '{}': {e}", n.id))?;
                    notes_added += 1;
                }
                Some(&(local_updated, local_deleted)) => {
                    if n.updated_at > local_updated || (local_deleted && n.updated_at >= local_updated) {
                        tx.execute(
                            "UPDATE notes
                             SET group_id = ?1, title = ?2, content = ?3, is_done = ?4, done_at = ?5,
                                 is_pinned = ?6, is_archived = ?7, is_private = ?8, sort_order = ?9,
                                 remind_at = ?10, remind_repeat = ?11, updated_at = ?12, deleted_at = NULL,
                                 version = MAX(version, ?13) + 1, sync_status = 'pending'
                             WHERE id = ?14",
                            params![
                                safe_group_id,
                                n.title,
                                n.content,
                                bool_to_i64(n.is_done),
                                n.done_at,
                                bool_to_i64(n.is_pinned),
                                bool_to_i64(n.is_archived),
                                bool_to_i64(n.is_private),
                                n.sort_order,
                                n.remind_at,
                                safe_repeat,
                                n.updated_at,
                                n.version.max(1),
                                n.id
                            ],
                        )
                        .map_err(|e| format!("failed to update imported note '{}': {e}", n.id))?;
                        notes_updated += 1;
                    } else {
                        notes_skipped += 1;
                    }
                }
            }
        }

        tx.commit()
            .map_err(|e| format!("failed to commit import_notes_json tx: {e}"))?;
        if groups_added + groups_updated + notes_added + notes_updated > 0 {
            crate::diagnostics::record_db_write("notes");
        }

        Ok(NoteBackupImportResultDto {
            groups_added,
            groups_updated,
            notes_added,
            notes_updated,
            notes_skipped,
        })
    }

    pub fn run_auto_archive(&self) -> Result<u64, String> {
        let settings = self.get_settings()?;
        self.run_auto_archive_at(now_ms(), settings.auto_archive_done_hours)
    }

    pub fn run_auto_archive_at(&self, current_ms: i64, hours: u64) -> Result<u64, String> {
        if hours == 0 {
            return Ok(0);
        }
        let window_ms = i64::try_from(hours)
            .unwrap_or(i64::MAX)
            .saturating_mul(3_600_000);
        let cutoff_ms = current_ms.saturating_sub(window_ms);

        let conn = self.lock_conn()?;
        let affected = conn
            .execute(
                "UPDATE notes
                 SET is_archived = 1, is_menubar_pinned = 0, updated_at = ?1,
                     version = version + 1, sync_status = 'pending'
                 WHERE deleted_at IS NULL
                   AND is_archived = 0
                   AND is_done = 1
                   AND done_at IS NOT NULL
                   AND done_at <= ?2",
                params![current_ms, cutoff_ms],
            )
            .map_err(|e| format!("failed to run auto-archive: {e}"))?;
        if affected > 0 {
            crate::diagnostics::record_db_write("notes");
        }

        Ok(affected as u64)
    }

    pub fn export_notes(&self, format: &str) -> Result<String, String> {
        let fmt = format.trim().to_lowercase();
        if !matches!(fmt.as_str(), "json" | "markdown" | "md") {
            return Err(format!(
                "unsupported export format '{format}': expected 'markdown' or 'json'"
            ));
        }

        let (groups, notes, device_id) = {
            let conn = self.lock_conn()?;
            let groups = list_groups_with_conn(&conn)?;
            let notes = list_notes_with_conn(
                &conn,
                &ListNotesQuery {
                    group_id: None,
                    include_archived: Some(true),
                    search: None,
                },
            )?;
            let device_id = read_device_id(&conn)?;
            (groups, notes, device_id)
        };

        match fmt.as_str() {
            "json" => {
                let payload = json!({
                    "exportedAt": now_ms(),
                    "deviceId": device_id,
                    "groups": groups,
                    "notes": notes,
                });
                serde_json::to_string_pretty(&payload)
                    .map_err(|e| format!("failed to serialize JSON export: {e}"))
            }
            "markdown" | "md" => Ok(render_markdown_export(&groups, &notes)),
            _ => unreachable!(),
        }
    }

    pub fn get_tray_badge_info(&self) -> Result<TrayBadgeInfo, String> {
        let conn = self.lock_conn()?;
        let pinned_title: Option<String> = conn
            .query_row(
                "SELECT title FROM notes
                 WHERE is_menubar_pinned = 1 AND deleted_at IS NULL AND is_archived = 0
                 ORDER BY updated_at DESC
                 LIMIT 1",
                [],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| format!("failed to query menubar-pinned note: {e}"))?;

        let active_undone_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM notes
                 WHERE deleted_at IS NULL AND is_archived = 0 AND is_done = 0",
                [],
                |row| row.get(0),
            )
            .map_err(|e| format!("failed to count active undone notes: {e}"))?;

        Ok(TrayBadgeInfo {
            pinned_title,
            active_undone_count,
        })
    }

    // ==================== Reminders ====================

    pub fn get_reminder_watermark(&self) -> Result<Option<i64>, String> {
        Ok(self
            .get_meta(META_REMINDER_WATERMARK_MS)?
            .and_then(|raw| raw.trim().parse::<i64>().ok()))
    }

    pub fn set_reminder_watermark(&self, ms: i64) -> Result<(), String> {
        self.set_meta(META_REMINDER_WATERMARK_MS, &ms.to_string())
    }

    pub fn list_due_reminders(
        &self,
        watermark_ms: i64,
        now_ms: i64,
    ) -> Result<Vec<NoteDto>, String> {
        if now_ms <= watermark_ms {
            return Ok(Vec::new());
        }
        let conn = self.lock_conn()?;
        let mut stmt = conn
            .prepare(
                "SELECT id, group_id, title, content, is_done, done_at, is_pinned,
                        is_menubar_pinned, is_archived, is_private, sort_order, remind_at, remind_repeat,
                        created_at, updated_at, deleted_at, version, device_id, sync_status
                 FROM notes
                 WHERE deleted_at IS NULL
                   AND is_archived = 0
                   AND is_done = 0
                   AND remind_at IS NOT NULL
                   AND remind_at > ?1
                   AND remind_at <= ?2
                 ORDER BY remind_at ASC, created_at ASC",
            )
            .map_err(|e| format!("failed to prepare list_due_reminders: {e}"))?;

        let rows = stmt
            .query_map(params![watermark_ms, now_ms], map_note_row)
            .map_err(|e| format!("failed to query due reminders: {e}"))?;

        let mut notes = Vec::new();
        for row in rows {
            notes.push(row.map_err(|e| format!("failed to decode due reminder row: {e}"))?);
        }
        Ok(notes)
    }

    pub fn list_upcoming_reminders(
        &self,
        after_ms: i64,
        up_to_ms: i64,
    ) -> Result<Vec<NoteDto>, String> {
        if up_to_ms <= after_ms {
            return Ok(Vec::new());
        }
        let conn = self.lock_conn()?;
        let mut stmt = conn
            .prepare(
                "SELECT id, group_id, title, content, is_done, done_at, is_pinned,
                        is_menubar_pinned, is_archived, is_private, sort_order, remind_at, remind_repeat,
                        created_at, updated_at, deleted_at, version, device_id, sync_status
                 FROM notes
                 WHERE deleted_at IS NULL
                   AND is_archived = 0
                   AND is_done = 0
                   AND remind_at IS NOT NULL
                   AND remind_at > ?1
                   AND remind_at <= ?2
                 ORDER BY remind_at ASC, created_at ASC",
            )
            .map_err(|e| format!("failed to prepare list_upcoming_reminders: {e}"))?;

        let rows = stmt
            .query_map(params![after_ms, up_to_ms], map_note_row)
            .map_err(|e| format!("failed to query upcoming reminders: {e}"))?;

        let mut notes = Vec::new();
        for row in rows {
            notes.push(row.map_err(|e| format!("failed to decode upcoming reminder row: {e}"))?);
        }
        Ok(notes)
    }

    pub fn get_next_reminder_at(&self, watermark_ms: i64) -> Result<Option<i64>, String> {
        let conn = self.lock_conn()?;
        conn.query_row(
            "SELECT MIN(remind_at)
             FROM notes
             WHERE deleted_at IS NULL
               AND is_archived = 0
               AND is_done = 0
               AND remind_at IS NOT NULL
               AND remind_at > ?1",
            params![watermark_ms],
            |row| row.get::<_, Option<i64>>(0),
        )
        .map_err(|e| format!("failed to query next reminder timestamp: {e}"))
    }

    // ==================== Sticky Windows ====================

    pub fn list_sticky_windows(&self) -> Result<Vec<StickyWindowDto>, String> {
        let conn = self.lock_conn()?;
        let mut stmt = conn
            .prepare(
                "SELECT id, target_type, target_id, skin_id, x, y, width, height, always_on_top, click_through, is_open, bound_app_id, bound_app_name
                 FROM sticky_windows
                 ORDER BY updated_at DESC",
            )
            .map_err(|e| format!("failed to prepare list_sticky_windows: {e}"))?;

        let rows = stmt
            .query_map([], map_sticky_row)
            .map_err(|e| format!("failed to query sticky_windows: {e}"))?;

        let mut list = Vec::new();
        for row in rows {
            list.push(row.map_err(|e| format!("failed to decode sticky_window row: {e}"))?);
        }
        Ok(list)
    }

    pub fn list_open_sticky_windows(&self) -> Result<Vec<StickyWindowDto>, String> {
        let conn = self.lock_conn()?;
        let mut stmt = conn
            .prepare(
                "SELECT id, target_type, target_id, skin_id, x, y, width, height, always_on_top, click_through, is_open, bound_app_id, bound_app_name
                 FROM sticky_windows
                 WHERE is_open = 1
                 ORDER BY updated_at ASC",
            )
            .map_err(|e| format!("failed to prepare list_open_sticky_windows: {e}"))?;

        let rows = stmt
            .query_map([], map_sticky_row)
            .map_err(|e| format!("failed to query open sticky_windows: {e}"))?;

        let mut list = Vec::new();
        for row in rows {
            list.push(row.map_err(|e| format!("failed to decode sticky_window row: {e}"))?);
        }
        Ok(list)
    }

    pub fn get_sticky_window(&self, id: &str) -> Result<Option<StickyWindowDto>, String> {
        let conn = self.lock_conn()?;
        conn.query_row(
            "SELECT id, target_type, target_id, skin_id, x, y, width, height, always_on_top, click_through, is_open, bound_app_id, bound_app_name
             FROM sticky_windows
             WHERE id = ?1",
            params![id],
            map_sticky_row,
        )
        .optional()
        .map_err(|e| format!("failed to query sticky_window '{id}': {e}"))
    }

    pub fn find_sticky_by_target(
        &self,
        target_type: &str,
        target_id: &str,
    ) -> Result<Option<StickyWindowDto>, String> {
        let conn = self.lock_conn()?;
        conn.query_row(
            "SELECT id, target_type, target_id, skin_id, x, y, width, height, always_on_top, click_through, is_open, bound_app_id, bound_app_name
             FROM sticky_windows
             WHERE target_type = ?1 AND target_id = ?2
             ORDER BY is_open DESC, updated_at DESC
             LIMIT 1",
            params![target_type, target_id],
            map_sticky_row,
        )
        .optional()
        .map_err(|e| format!("failed to find sticky_window by target: {e}"))
    }

    pub fn upsert_sticky_window(
        &self,
        sticky: &StickyWindowDto,
    ) -> Result<StickyWindowDto, String> {
        let conn = self.lock_conn()?;
        let ts = now_ms();
        let effective_always_on_top = sticky.always_on_top || sticky.click_through;
        let bound_app_id = sticky
            .bound_app_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let bound_app_name = if bound_app_id.is_some() {
            sticky
                .bound_app_name
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
        } else {
            None
        };
        conn.execute(
            "INSERT INTO sticky_windows
                (id, target_type, target_id, skin_id, x, y, width, height, always_on_top, click_through, is_open, bound_app_id, bound_app_name, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)
             ON CONFLICT(id) DO UPDATE SET
                target_type = excluded.target_type,
                target_id = excluded.target_id,
                skin_id = excluded.skin_id,
                x = excluded.x,
                y = excluded.y,
                width = excluded.width,
                height = excluded.height,
                always_on_top = excluded.always_on_top,
                click_through = excluded.click_through,
                is_open = excluded.is_open,
                bound_app_id = excluded.bound_app_id,
                bound_app_name = excluded.bound_app_name,
                updated_at = excluded.updated_at",
            params![
                sticky.id,
                sticky.target_type,
                sticky.target_id,
                sticky.skin_id,
                sticky.x,
                sticky.y,
                sticky.width,
                sticky.height,
                bool_to_i64(effective_always_on_top),
                bool_to_i64(sticky.click_through),
                bool_to_i64(sticky.is_open),
                bound_app_id,
                bound_app_name,
                ts
            ],
        )
        .map_err(|e| format!("failed to upsert sticky_window: {e}"))?;
        crate::diagnostics::record_db_write("sticky");

        let mut saved = sticky.clone();
        saved.always_on_top = effective_always_on_top;
        saved.bound_app_id = bound_app_id;
        saved.bound_app_name = bound_app_name;
        Ok(saved)
    }

    pub fn update_sticky_bounds(
        &self,
        id: &str,
        x: f64,
        y: f64,
        width: f64,
        height: f64,
    ) -> Result<(), String> {
        let conn = self.lock_conn()?;
        let ts = now_ms();
        conn.execute(
            "UPDATE sticky_windows
             SET x = ?1, y = ?2, width = ?3, height = ?4, updated_at = ?5
             WHERE id = ?6",
            params![x, y, width, height, ts, id],
        )
        .map_err(|e| format!("failed to update sticky bounds: {e}"))?;
        crate::diagnostics::record_db_write("sticky");
        Ok(())
    }

    pub fn set_sticky_open(&self, id: &str, is_open: bool) -> Result<(), String> {
        let conn = self.lock_conn()?;
        let ts = now_ms();
        conn.execute(
            "UPDATE sticky_windows SET is_open = ?1, updated_at = ?2 WHERE id = ?3",
            params![bool_to_i64(is_open), ts, id],
        )
        .map_err(|e| format!("failed to update sticky is_open: {e}"))?;
        crate::diagnostics::record_db_write("sticky");
        Ok(())
    }

    pub fn set_sticky_skin(
        &self,
        id: &str,
        skin_id: Option<String>,
    ) -> Result<StickyWindowDto, String> {
        let normalized = skin_id
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        if let Some(ref sid) = normalized {
            if !is_valid_skin_id(sid) {
                return Err(format!("invalid skinId: {sid}"));
            }
        }

        let conn = self.lock_conn()?;
        let ts = now_ms();
        let affected = conn
            .execute(
                "UPDATE sticky_windows SET skin_id = ?1, updated_at = ?2 WHERE id = ?3",
                params![normalized, ts, id],
            )
            .map_err(|e| format!("failed to update sticky skin: {e}"))?;

        if affected == 0 {
            return Err(format!("sticky window not found: {id}"));
        }
        crate::diagnostics::record_db_write("sticky");

        conn.query_row(
            "SELECT id, target_type, target_id, skin_id, x, y, width, height, always_on_top, click_through, is_open, bound_app_id, bound_app_name
             FROM sticky_windows WHERE id = ?1",
            params![id],
            map_sticky_row,
        )
        .map_err(|e| format!("failed to reload sticky window: {e}"))
    }

    pub fn set_sticky_always_on_top(
        &self,
        id: &str,
        always_on_top: bool,
    ) -> Result<StickyWindowDto, String> {
        let conn = self.lock_conn()?;
        let ts = now_ms();
        // Enforce `click_through => always_on_top` invariant so click-through stickies
        // can never be unpinned behind normal windows.
        let affected = conn
            .execute(
                "UPDATE sticky_windows
                 SET always_on_top = CASE WHEN click_through = 1 THEN 1 ELSE ?1 END,
                     updated_at = ?2
                 WHERE id = ?3",
                params![bool_to_i64(always_on_top), ts, id],
            )
            .map_err(|e| format!("failed to update sticky always_on_top: {e}"))?;

        if affected == 0 {
            return Err(format!("sticky window not found: {id}"));
        }
        crate::diagnostics::record_db_write("sticky");

        conn.query_row(
            "SELECT id, target_type, target_id, skin_id, x, y, width, height, always_on_top, click_through, is_open, bound_app_id, bound_app_name
             FROM sticky_windows WHERE id = ?1",
            params![id],
            map_sticky_row,
        )
        .map_err(|e| format!("failed to reload sticky window: {e}"))
    }

    pub fn set_sticky_click_through(
        &self,
        id: &str,
        click_through: bool,
    ) -> Result<StickyWindowDto, String> {
        let conn = self.lock_conn()?;
        let ts = now_ms();
        let affected = if click_through {
            conn.execute(
                "UPDATE sticky_windows SET click_through = 1, always_on_top = 1, updated_at = ?1 WHERE id = ?2",
                params![ts, id],
            )
        } else {
            conn.execute(
                "UPDATE sticky_windows SET click_through = 0, updated_at = ?1 WHERE id = ?2",
                params![ts, id],
            )
        }
        .map_err(|e| format!("failed to update sticky click_through: {e}"))?;

        if affected == 0 {
            return Err(format!("sticky window not found: {id}"));
        }
        crate::diagnostics::record_db_write("sticky");

        conn.query_row(
            "SELECT id, target_type, target_id, skin_id, x, y, width, height, always_on_top, click_through, is_open, bound_app_id, bound_app_name
             FROM sticky_windows WHERE id = ?1",
            params![id],
            map_sticky_row,
        )
        .map_err(|e| format!("failed to reload sticky window: {e}"))
    }

    pub fn set_all_open_stickies_click_through(
        &self,
        click_through: bool,
    ) -> Result<Vec<StickyWindowDto>, String> {
        let conn = self.lock_conn()?;
        let ts = now_ms();
        let affected = if click_through {
            conn.execute(
                "UPDATE sticky_windows SET click_through = 1, always_on_top = 1, updated_at = ?1 WHERE is_open = 1",
                params![ts],
            )
        } else {
            conn.execute(
                "UPDATE sticky_windows SET click_through = 0, updated_at = ?1 WHERE is_open = 1 AND click_through = 1",
                params![ts],
            )
        }
        .map_err(|e| format!("failed to batch update sticky click_through: {e}"))?;

        if affected > 0 {
            crate::diagnostics::record_db_write("sticky");
        }

        let mut stmt = conn
            .prepare(
                "SELECT id, target_type, target_id, skin_id, x, y, width, height, always_on_top, click_through, is_open, bound_app_id, bound_app_name
                 FROM sticky_windows
                 WHERE is_open = 1
                 ORDER BY updated_at ASC",
            )
            .map_err(|e| format!("failed to reload open sticky_windows: {e}"))?;
        let rows = stmt
            .query_map([], map_sticky_row)
            .map_err(|e| format!("failed to query open sticky_windows: {e}"))?;
        let mut list = Vec::new();
        for row in rows {
            list.push(row.map_err(|e| format!("failed to decode sticky_window row: {e}"))?);
        }
        Ok(list)
    }

    pub fn set_sticky_bound_app(
        &self,
        id: &str,
        bound_app_id: Option<String>,
        bound_app_name: Option<String>,
    ) -> Result<StickyWindowDto, String> {
        let normalized_id = bound_app_id
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let normalized_name = if let Some(ref app_id) = normalized_id {
            Some(
                bound_app_name
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| app_id.clone()),
            )
        } else {
            None
        };

        let conn = self.lock_conn()?;
        let ts = now_ms();
        let affected = conn
            .execute(
                "UPDATE sticky_windows
                 SET bound_app_id = ?1, bound_app_name = ?2, updated_at = ?3
                 WHERE id = ?4",
                params![normalized_id, normalized_name, ts, id],
            )
            .map_err(|e| format!("failed to update sticky bound_app: {e}"))?;

        if affected == 0 {
            return Err(format!("sticky window not found: {id}"));
        }
        crate::diagnostics::record_db_write("sticky");

        conn.query_row(
            "SELECT id, target_type, target_id, skin_id, x, y, width, height, always_on_top, click_through, is_open, bound_app_id, bound_app_name
             FROM sticky_windows WHERE id = ?1",
            params![id],
            map_sticky_row,
        )
        .map_err(|e| format!("failed to reload sticky window: {e}"))
    }

    pub fn has_any_open_bound_sticky(&self) -> Result<bool, String> {
        let conn = self.lock_conn()?;
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sticky_windows
                 WHERE is_open = 1 AND bound_app_id IS NOT NULL AND TRIM(bound_app_id) != ''",
                [],
                |row| row.get(0),
            )
            .map_err(|e| format!("failed to count open bound sticky_windows: {e}"))?;
        Ok(count > 0)
    }

    /// One-time transactional migration of legacy non-macOS sticky `(x, y)` coordinates
    /// (previously saved as `physical_pos / window_scale_factor`) into unified virtual-desktop
    /// physical coordinates matching `MonitorRect`.
    ///
    /// - Returns `Ok(0)` without writing the migration flag when `monitors` is empty.
    /// - Returns `Ok(0)` immediately if `META_STICKY_COORDS_V2_MIGRATED` is already set.
    /// - Updates all matching `sticky_windows` rows and writes `META_STICKY_COORDS_V2_MIGRATED = "1"`
    ///   atomically in a single SQLite transaction.
    pub fn migrate_legacy_sticky_coords_if_needed(
        &self,
        monitors: &[crate::window::geometry::MonitorRect],
    ) -> Result<usize, String> {
        if monitors.is_empty() {
            return Ok(0);
        }

        let mut conn = self.lock_conn()?;
        let tx = conn
            .transaction()
            .map_err(|e| format!("failed to start sticky coords migration transaction: {e}"))?;

        let already_migrated: Option<String> = tx
            .query_row(
                "SELECT value FROM sync_meta WHERE key = ?1",
                params![META_STICKY_COORDS_V2_MIGRATED],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| format!("failed to read sticky coords migration flag: {e}"))?;

        if already_migrated.is_some() {
            return Ok(0);
        }

        let rows: Vec<(String, f64, f64, f64, f64)> = {
            let mut stmt = tx
                .prepare("SELECT id, x, y, width, height FROM sticky_windows")
                .map_err(|e| format!("failed to prepare sticky_windows migration query: {e}"))?;
            let mapped = stmt
                .query_map([], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, f64>(1)?,
                        row.get::<_, f64>(2)?,
                        row.get::<_, f64>(3)?,
                        row.get::<_, f64>(4)?,
                    ))
                })
                .map_err(|e| format!("failed to query sticky_windows for migration: {e}"))?;

            let mut list = Vec::new();
            for item in mapped {
                list.push(item.map_err(|e| format!("failed to decode sticky_window row: {e}"))?);
            }
            list
        };

        let ts = now_ms();
        let mut updated_count = 0usize;
        for (id, old_x, old_y, width, height) in rows {
            if let Some((new_x, new_y)) =
                crate::window::geometry::convert_legacy_sticky_coords_to_physical(
                    monitors, old_x, old_y, width, height,
                )
            {
                if (new_x - old_x).abs() > 0.01 || (new_y - old_y).abs() > 0.01 {
                    tx.execute(
                        "UPDATE sticky_windows SET x = ?1, y = ?2, updated_at = ?3 WHERE id = ?4",
                        params![new_x, new_y, ts, id],
                    )
                    .map_err(|e| format!("failed to migrate sticky_window '{id}': {e}"))?;
                    updated_count += 1;
                }
            }
        }

        tx.execute(
            "INSERT INTO sync_meta (key, value) VALUES (?1, '1')
             ON CONFLICT(key) DO UPDATE SET value = '1'",
            params![META_STICKY_COORDS_V2_MIGRATED],
        )
        .map_err(|e| format!("failed to persist sticky coords migration flag: {e}"))?;

        tx.commit()
            .map_err(|e| format!("failed to commit sticky coords migration transaction: {e}"))?;
        crate::diagnostics::record_db_write("sticky");

        Ok(updated_count)
    }

    // ==================== Settings ====================

    pub fn get_settings(&self) -> Result<AppSettingsDto, String> {
        let (raw, pending) = self.read_raw_settings_state()?;
        let mut settings = match raw {
            Some(json_str) => {
                serde_json::from_str::<AppSettingsDto>(&json_str).unwrap_or_default()
            }
            None => {
                let mut defaults = AppSettingsDto::default();
                defaults.onboarding_done = !pending;
                defaults
            }
        };
        let normalized_skin = settings.skin_id.trim();
        if is_valid_skin_id(normalized_skin) {
            settings.skin_id = normalized_skin.to_string();
        } else {
            settings.skin_id = "auto".to_string();
        }
        let normalized_dock_side = settings.dock_side.trim().to_lowercase();
        if normalized_dock_side == "left" || normalized_dock_side == "right" {
            settings.dock_side = normalized_dock_side;
        } else {
            settings.dock_side = "right".to_string();
        }
        settings.auto_archive_done_hours = settings
            .auto_archive_done_hours
            .min(MAX_AUTO_ARCHIVE_DONE_HOURS);
        let normalized_pet = settings.pet_id.trim();
        if is_valid_pet_id(normalized_pet) {
            settings.pet_id = normalized_pet.to_string();
        } else {
            settings.pet_id = "auto".to_string();
        }
        let normalized_pet_mode = settings.pet_mode.trim().to_lowercase();
        if is_valid_pet_mode(&normalized_pet_mode) {
            settings.pet_mode = normalized_pet_mode;
        } else {
            settings.pet_mode = "in-window".to_string();
        }
        let normalized_pet_size = settings.pet_size.trim().to_lowercase();
        if is_valid_pet_size(&normalized_pet_size) {
            settings.pet_size = normalized_pet_size;
        } else {
            settings.pet_size = "auto".to_string();
        }
        settings.pet_opacity = normalize_pet_opacity(settings.pet_opacity);
        settings.pet_ghost_opacity = normalize_pet_ghost_opacity(settings.pet_ghost_opacity);
        let normalized_activity_level = settings.pet_activity_level.trim().to_lowercase();
        if is_valid_pet_activity_level(&normalized_activity_level) {
            settings.pet_activity_level = normalized_activity_level;
        } else {
            settings.pet_activity_level = "balanced".to_string();
        }
        let normalized_zone_mode = settings.pet_desktop_zone_mode.trim().to_lowercase();
        if is_valid_pet_desktop_zone_mode(&normalized_zone_mode) {
            settings.pet_desktop_zone_mode = normalized_zone_mode;
        } else {
            settings.pet_desktop_zone_mode = "free".to_string();
        }
        settings.pet_strip_width_pct = normalize_pet_strip_width_pct(settings.pet_strip_width_pct);
        let normalized_strip_align = settings.pet_strip_align.trim().to_lowercase();
        if is_valid_pet_strip_align(&normalized_strip_align) {
            settings.pet_strip_align = normalized_strip_align;
        } else {
            settings.pet_strip_align = "center".to_string();
        }
        let normalized_focus_mode = settings.pet_focus_mode.trim().to_lowercase();
        if is_valid_pet_focus_mode(&normalized_focus_mode) {
            settings.pet_focus_mode = normalized_focus_mode;
        } else {
            settings.pet_focus_mode = "normal".to_string();
        }
        let normalized_dbl_click = settings.pet_double_click_action.trim().to_lowercase();
        if is_valid_pet_double_click_action(&normalized_dbl_click) {
            settings.pet_double_click_action = normalized_dbl_click;
        } else {
            settings.pet_double_click_action = "ball".to_string();
        }
        settings.pet_hook_port = normalize_pet_hook_port(settings.pet_hook_port);
        settings.pet_hook_token = settings.pet_hook_token.trim().to_string();
        let normalized_event_freq = settings.pet_event_frequency.trim().to_lowercase();
        if is_valid_pet_event_frequency(&normalized_event_freq) {
            settings.pet_event_frequency = normalized_event_freq;
        } else {
            settings.pet_event_frequency = "low".to_string();
        }
        settings.pet_sedentary_minutes =
            normalize_pet_sedentary_minutes(settings.pet_sedentary_minutes);
        settings.update_check_interval_minutes =
            normalize_update_check_interval_minutes(settings.update_check_interval_minutes);
        let normalized_mirror_mode = settings.update_mirror_mode.trim().to_ascii_lowercase();
        if is_valid_update_mirror_mode(&normalized_mirror_mode) {
            settings.update_mirror_mode = normalized_mirror_mode;
        } else {
            settings.update_mirror_mode = "auto".to_string();
        }
        settings.update_mirror_url =
            normalize_update_mirror_url(&settings.update_mirror_url).unwrap_or_default();
        settings.last_seen_version = settings
            .last_seen_version
            .as_deref()
            .and_then(normalize_last_seen_version_opt);
        settings.drawer_width = normalize_drawer_width(settings.drawer_width);
        settings.drawer_height = normalize_drawer_height(settings.drawer_height);
        settings.drawer_opacity = normalize_drawer_opacity(settings.drawer_opacity);
        settings.drawer_collapsed_width =
            normalize_drawer_collapsed_width(settings.drawer_collapsed_width);
        settings.font_size_px = normalize_font_size_px(settings.font_size_px);
        let normalized_density = settings.list_density.trim().to_lowercase();
        if is_valid_list_density(&normalized_density) {
            settings.list_density = normalized_density;
        } else {
            settings.list_density = "comfortable".to_string();
        }
        settings.default_sticky_opacity =
            normalize_default_sticky_opacity(settings.default_sticky_opacity);
        settings.reminder_auto_dismiss_seconds =
            normalize_reminder_auto_dismiss_seconds(settings.reminder_auto_dismiss_seconds);
        settings.reminder_pet_advance_minutes =
            normalize_reminder_pet_advance_minutes(settings.reminder_pet_advance_minutes);
        settings.clipboard_capture_shortcut = settings.clipboard_capture_shortcut.trim().to_string();
        settings.clipboard_capture_mode =
            normalize_clipboard_capture_mode(&settings.clipboard_capture_mode);
        settings.resolved_platform = current_platform().to_string();
        Ok(settings)
    }

    pub fn update_settings(&self, input: UpdateSettingsInput) -> Result<AppSettingsDto, String> {
        // Lock ordering: settings_write_lock -> conn, ensuring atomic read-modify-write without deadlock.
        let _settings_guard = self.lock_settings_write()?;
        let mut settings = self.get_settings()?;

        if let Some(skin_id) = input.skin_id {
            let trimmed = skin_id.trim();
            if !is_valid_skin_id(trimmed) {
                return Err(format!("invalid skinId: {trimmed}"));
            }
            settings.skin_id = trimmed.to_string();
        }
        if let Some(dock_side) = input.dock_side {
            let trimmed = dock_side.trim().to_lowercase();
            if trimmed != "left" && trimmed != "right" {
                return Err(format!("invalid dockSide: {dock_side}"));
            }
            settings.dock_side = trimmed;
        }
        if let Some(v) = input.hover_expand_delay_ms {
            settings.hover_expand_delay_ms = v;
        }
        if let Some(v) = input.leave_collapse_delay_ms {
            settings.leave_collapse_delay_ms = v;
        }
        if let Some(v) = input.auto_archive_done_hours {
            settings.auto_archive_done_hours = v.min(MAX_AUTO_ARCHIVE_DONE_HOURS);
        }
        if let Some(v) = input.global_shortcut {
            settings.global_shortcut = v.trim().to_string();
        }
        if let Some(v) = input.click_through_shortcut {
            settings.click_through_shortcut = v.trim().to_string();
        }
        if let Some(v) = input.clipboard_capture_shortcut {
            settings.clipboard_capture_shortcut = v.trim().to_string();
        }
        if let Some(mode) = input.clipboard_capture_mode {
            settings.clipboard_capture_mode = normalize_clipboard_capture_mode(&mode);
        }
        validate_distinct_shortcut_strings(&[
            &settings.global_shortcut,
            &settings.click_through_shortcut,
            &settings.clipboard_capture_shortcut,
        ])?;
        if let Some(v) = input.sound_enabled {
            settings.sound_enabled = v;
        }
        if let Some(v) = input.content_protected {
            settings.content_protected = v;
        }
        if let Some(v) = input.show_in_dock_or_taskbar {
            settings.show_in_dock_or_taskbar = v;
        }
        if let Some(sticker_url) = input.custom_sticker_data_url {
            settings.custom_sticker_data_url = sticker_url.filter(|s| !s.trim().is_empty());
        }
        if let Some(sticker_label) = input.custom_sticker_label {
            settings.custom_sticker_label = sticker_label
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
        }
        if let Some(v) = input.onboarding_done {
            settings.onboarding_done = v;
        }
        if let Some(pet_id) = input.pet_id {
            let trimmed = pet_id.trim();
            if !is_valid_pet_id(trimmed) {
                return Err(format!("invalid petId: {trimmed}"));
            }
            settings.pet_id = trimmed.to_string();
        }
        if let Some(v) = input.pet_interactive {
            settings.pet_interactive = v;
        }
        if let Some(pet_mode) = input.pet_mode {
            let trimmed = pet_mode.trim().to_lowercase();
            if !is_valid_pet_mode(&trimmed) {
                return Err(format!("invalid petMode: {pet_mode}"));
            }
            settings.pet_mode = trimmed;
        }
        if let Some(pet_size) = input.pet_size {
            let trimmed = pet_size.trim().to_lowercase();
            if !is_valid_pet_size(&trimmed) {
                return Err(format!("invalid petSize: {pet_size}"));
            }
            settings.pet_size = trimmed;
        }
        if let Some(v) = input.pet_opacity {
            settings.pet_opacity = normalize_pet_opacity(v);
        }
        if let Some(v) = input.pet_ghost_opacity {
            settings.pet_ghost_opacity = normalize_pet_ghost_opacity(v);
        }
        if let Some(v) = input.pet_mischief_enabled {
            settings.pet_mischief_enabled = v;
        }
        if let Some(v) = input.pet_routine_enabled {
            settings.pet_routine_enabled = v;
        }
        if let Some(level) = input.pet_activity_level {
            let trimmed = level.trim().to_lowercase();
            if !is_valid_pet_activity_level(&trimmed) {
                return Err(format!("invalid petActivityLevel: {level}"));
            }
            settings.pet_activity_level = trimmed;
        }
        if let Some(zone_mode) = input.pet_desktop_zone_mode {
            let trimmed = zone_mode.trim().to_lowercase();
            if !is_valid_pet_desktop_zone_mode(&trimmed) {
                return Err(format!("invalid petDesktopZoneMode: {zone_mode}"));
            }
            settings.pet_desktop_zone_mode = trimmed;
        }
        if let Some(width_pct) = input.pet_strip_width_pct {
            settings.pet_strip_width_pct = normalize_pet_strip_width_pct(width_pct);
        }
        if let Some(align) = input.pet_strip_align {
            let trimmed = align.trim().to_lowercase();
            if !is_valid_pet_strip_align(&trimmed) {
                return Err(format!("invalid petStripAlign: {align}"));
            }
            settings.pet_strip_align = trimmed;
        }
        if let Some(focus_mode) = input.pet_focus_mode {
            let trimmed = focus_mode.trim().to_lowercase();
            if !is_valid_pet_focus_mode(&trimmed) {
                return Err(format!("invalid petFocusMode: {focus_mode}"));
            }
            settings.pet_focus_mode = trimmed;
        }
        if let Some(dbl_action) = input.pet_double_click_action {
            let trimmed = dbl_action.trim().to_lowercase();
            if !is_valid_pet_double_click_action(&trimmed) {
                return Err(format!("invalid petDoubleClickAction: {dbl_action}"));
            }
            settings.pet_double_click_action = trimmed;
        }
        if let Some(v) = input.pet_rpg_enabled {
            settings.pet_rpg_enabled = v;
        }
        if let Some(v) = input.pet_hook_enabled {
            settings.pet_hook_enabled = v;
        }
        if let Some(port) = input.pet_hook_port {
            settings.pet_hook_port = normalize_pet_hook_port(port);
        }
        if let Some(token) = input.pet_hook_token {
            settings.pet_hook_token = token.trim().to_string();
        }
        if settings.pet_hook_enabled && settings.pet_hook_token.trim().is_empty() {
            settings.pet_hook_token = generate_pet_hook_token();
        }
        if let Some(v) = input.pet_system_metrics_enabled {
            settings.pet_system_metrics_enabled = v;
        }
        if let Some(freq) = input.pet_event_frequency {
            let trimmed = freq.trim().to_lowercase();
            if !is_valid_pet_event_frequency(&trimmed) {
                return Err(format!("invalid petEventFrequency: {freq}"));
            }
            settings.pet_event_frequency = trimmed;
        }
        if let Some(minutes) = input.pet_sedentary_minutes {
            if !is_valid_pet_sedentary_minutes(minutes) {
                return Err(format!("invalid petSedentaryMinutes: {minutes}"));
            }
            settings.pet_sedentary_minutes = minutes;
        }
        if let Some(v) = input.auto_check_updates {
            settings.auto_check_updates = v;
        }
        if let Some(v) = input.update_check_interval_minutes {
            settings.update_check_interval_minutes = normalize_update_check_interval_minutes(v);
        }
        if let Some(v) = input.auto_install_updates {
            settings.auto_install_updates = v;
        }
        if let Some(mode) = input.update_mirror_mode {
            let trimmed = mode.trim().to_ascii_lowercase();
            if !is_valid_update_mirror_mode(&trimmed) {
                return Err(format!("invalid updateMirrorMode: {mode}"));
            }
            settings.update_mirror_mode = trimmed;
        }
        if let Some(url) = input.update_mirror_url {
            settings.update_mirror_url = normalize_update_mirror_url(&url)?;
        }
        if let Some(ver) = input.last_seen_version {
            settings.last_seen_version = normalize_last_seen_version_opt(&ver);
        }
        if let Some(v) = input.launch_at_login {
            settings.launch_at_login = v;
        }
        if let Some(v) = input.drawer_width {
            settings.drawer_width = normalize_drawer_width(v);
        }
        if let Some(v) = input.drawer_height {
            settings.drawer_height = normalize_drawer_height(v);
        }
        if let Some(v) = input.drawer_size_locked {
            settings.drawer_size_locked = v;
        }
        if let Some(v) = input.drawer_opacity {
            settings.drawer_opacity = normalize_drawer_opacity(v);
        }
        if let Some(v) = input.drawer_restore_opacity_on_hover {
            settings.drawer_restore_opacity_on_hover = v;
        }
        if let Some(v) = input.drawer_always_on_top {
            settings.drawer_always_on_top = v;
        }
        if let Some(v) = input.drawer_edge_dock_enabled {
            settings.drawer_edge_dock_enabled = v;
        }
        if let Some(v) = input.drawer_collapse_on_blur {
            settings.drawer_collapse_on_blur = v;
        }
        if let Some(v) = input.drawer_collapsed_width {
            settings.drawer_collapsed_width = normalize_drawer_collapsed_width(v);
        }
        if let Some(v) = input.font_size_px {
            settings.font_size_px = normalize_font_size_px(v);
        }
        if let Some(density) = input.list_density {
            let trimmed = density.trim().to_lowercase();
            if !is_valid_list_density(&trimmed) {
                return Err(format!("invalid listDensity: {density}"));
            }
            settings.list_density = trimmed;
        }
        if let Some(v) = input.default_sticky_opacity {
            settings.default_sticky_opacity = normalize_default_sticky_opacity(v);
        }
        if let Some(seconds) = input.reminder_auto_dismiss_seconds {
            if !is_valid_reminder_auto_dismiss_seconds(seconds) {
                return Err(format!("invalid reminderAutoDismissSeconds: {seconds}"));
            }
            settings.reminder_auto_dismiss_seconds = seconds;
        }
        if let Some(minutes) = input.reminder_pet_advance_minutes {
            if !is_valid_reminder_pet_advance_minutes(minutes) {
                return Err(format!("invalid reminderPetAdvanceMinutes: {minutes}"));
            }
            settings.reminder_pet_advance_minutes = minutes;
        }

        settings.resolved_platform = current_platform().to_string();

        let serialized = serde_json::to_string(&settings)
            .map_err(|e| format!("failed to serialize settings: {e}"))?;
        self.write_app_settings_atomic(&serialized, input.onboarding_done == Some(true))?;

        Ok(settings)
    }

    #[cfg(test)]
    pub fn query_journal_mode(&self) -> Result<String, String> {
        let conn = self.lock_conn()?;
        conn.query_row("PRAGMA journal_mode;", [], |row| row.get(0))
            .map_err(|e| format!("failed to read journal_mode: {e}"))
    }

    #[cfg(test)]
    pub fn query_synchronous_mode(&self) -> Result<i64, String> {
        let conn = self.lock_conn()?;
        conn.query_row("PRAGMA synchronous;", [], |row| row.get(0))
            .map_err(|e| format!("failed to read synchronous mode: {e}"))
    }

    #[cfg(test)]
    pub fn get_note_deleted_at(&self, id: &str) -> Result<Option<i64>, String> {
        let conn = self.lock_conn()?;
        conn.query_row(
            "SELECT deleted_at FROM notes WHERE id = ?1",
            params![id],
            |row| row.get(0),
        )
        .map_err(|e| format!("failed to read deleted_at: {e}"))
    }
}

fn list_groups_with_conn(conn: &Connection) -> Result<Vec<GroupDto>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT id, name, color, sort_order, created_at, updated_at, version
             FROM groups
             WHERE deleted_at IS NULL
             ORDER BY sort_order ASC, created_at ASC",
        )
        .map_err(|e| format!("failed to prepare list_groups: {e}"))?;

    let rows = stmt
        .query_map([], map_group_row)
        .map_err(|e| format!("failed to query groups: {e}"))?;

    let mut groups = Vec::new();
    for row in rows {
        groups.push(row.map_err(|e| format!("failed to decode group row: {e}"))?);
    }
    Ok(groups)
}

fn list_notes_with_conn(conn: &Connection, query: &ListNotesQuery) -> Result<Vec<NoteDto>, String> {
    let mut sql = String::from(
        "SELECT id, group_id, title, content, is_done, done_at, is_pinned,
                is_menubar_pinned, is_archived, is_private, sort_order, remind_at, remind_repeat,
                created_at, updated_at, deleted_at, version, device_id, sync_status
         FROM notes
         WHERE deleted_at IS NULL",
    );
    let mut params_vec: Vec<Value> = Vec::new();

    if !query.include_archived.unwrap_or(false) {
        sql.push_str(" AND is_archived = 0");
    }

    if let Some(group_id) = query
        .group_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        sql.push_str(" AND group_id = ?");
        params_vec.push(Value::Text(group_id.to_string()));
    }

    if let Some(search) = query
        .search
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let pattern = format!("%{}%", escape_like(&search.to_lowercase()));
        sql.push_str(
            " AND (LOWER(title) LIKE ? ESCAPE '\\' OR LOWER(content) LIKE ? ESCAPE '\\')",
        );
        params_vec.push(Value::Text(pattern.clone()));
        params_vec.push(Value::Text(pattern));
    }

    sql.push_str(" ORDER BY is_pinned DESC, is_done ASC, sort_order DESC, created_at DESC");

    let mut stmt = conn
        .prepare(&sql)
        .map_err(|e| format!("failed to prepare list_notes: {e}"))?;

    let rows = stmt
        .query_map(params_from_iter(params_vec), map_note_row)
        .map_err(|e| format!("failed to query notes: {e}"))?;

    let mut notes = Vec::new();
    for row in rows {
        notes.push(row.map_err(|e| format!("failed to decode note row: {e}"))?);
    }
    Ok(notes)
}

fn read_device_id(conn: &Connection) -> Result<String, String> {
    conn.query_row(
        "SELECT value FROM sync_meta WHERE key = ?1",
        params![META_DEVICE_ID],
        |row| row.get(0),
    )
    .map_err(|e| format!("failed to read device_id from sync_meta: {e}"))
}

fn ensure_active_group_exists(conn: &Connection, group_id: &str) -> Result<(), String> {
    let exists: Option<i64> = conn
        .query_row(
            "SELECT 1 FROM groups WHERE id = ?1 AND deleted_at IS NULL",
            params![group_id],
            |row| row.get(0),
        )
        .optional()
        .map_err(|e| format!("failed to verify group_id: {e}"))?;

    if exists.is_none() {
        return Err(format!("group not found: {group_id}"));
    }
    Ok(())
}

fn read_note_by_id(
    conn: &Connection,
    id: &str,
    include_deleted: bool,
) -> Result<Option<NoteDto>, String> {
    let sql = if include_deleted {
        "SELECT id, group_id, title, content, is_done, done_at, is_pinned,
                is_menubar_pinned, is_archived, is_private, sort_order, remind_at, remind_repeat,
                created_at, updated_at, deleted_at, version, device_id, sync_status
         FROM notes WHERE id = ?1"
    } else {
        "SELECT id, group_id, title, content, is_done, done_at, is_pinned,
                is_menubar_pinned, is_archived, is_private, sort_order, remind_at, remind_repeat,
                created_at, updated_at, deleted_at, version, device_id, sync_status
         FROM notes WHERE id = ?1 AND deleted_at IS NULL"
    };

    conn.query_row(sql, params![id], map_note_row)
        .optional()
        .map_err(|e| format!("failed to read note '{id}': {e}"))
}

fn map_group_row(row: &Row<'_>) -> rusqlite::Result<GroupDto> {
    Ok(GroupDto {
        id: row.get(0)?,
        name: row.get(1)?,
        color: row.get(2)?,
        sort_order: row.get(3)?,
        created_at: row.get(4)?,
        updated_at: row.get(5)?,
        version: row.get(6)?,
    })
}

fn map_note_row(row: &Row<'_>) -> rusqlite::Result<NoteDto> {
    Ok(NoteDto {
        id: row.get(0)?,
        group_id: row.get(1)?,
        title: row.get(2)?,
        content: row.get(3)?,
        is_done: row.get::<_, i64>(4)? != 0,
        done_at: row.get(5)?,
        is_pinned: row.get::<_, i64>(6)? != 0,
        is_menubar_pinned: row.get::<_, i64>(7)? != 0,
        is_archived: row.get::<_, i64>(8)? != 0,
        is_private: row.get::<_, i64>(9)? != 0,
        sort_order: row.get(10)?,
        remind_at: row.get(11)?,
        remind_repeat: row.get(12)?,
        created_at: row.get(13)?,
        updated_at: row.get(14)?,
        deleted_at: row.get(15)?,
        version: row.get(16)?,
        device_id: row.get(17)?,
        sync_status: row.get(18)?,
    })
}

fn map_sticky_row(row: &Row<'_>) -> rusqlite::Result<StickyWindowDto> {
    Ok(StickyWindowDto {
        id: row.get(0)?,
        target_type: row.get(1)?,
        target_id: row.get(2)?,
        skin_id: row.get(3)?,
        x: row.get(4)?,
        y: row.get(5)?,
        width: row.get(6)?,
        height: row.get(7)?,
        always_on_top: row.get::<_, i64>(8)? != 0,
        click_through: row.get::<_, i64>(9)? != 0,
        is_open: row.get::<_, i64>(10)? != 0,
        bound_app_id: row.get(11)?,
        bound_app_name: row.get(12)?,
    })
}

fn bool_to_i64(b: bool) -> i64 {
    if b {
        1
    } else {
        0
    }
}

fn escape_like(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '\\' | '%' | '_' => {
                out.push('\\');
                out.push(ch);
            }
            _ => out.push(ch),
        }
    }
    out
}

pub(crate) fn render_markdown_export(groups: &[GroupDto], notes: &[NoteDto]) -> String {
    let mut out = String::from("# ZMemo 导出\n\n");

    let known_group_ids: HashSet<&str> = groups.iter().map(|g| g.id.as_str()).collect();
    let mut by_group: HashMap<Option<&str>, Vec<&NoteDto>> = HashMap::new();
    let mut orphaned_notes: Vec<&NoteDto> = Vec::new();
    let mut archived_notes: Vec<&NoteDto> = Vec::new();

    for note in notes {
        if note.is_archived {
            archived_notes.push(note);
        } else if let Some(gid) = note.group_id.as_deref() {
            if known_group_ids.contains(gid) {
                by_group.entry(Some(gid)).or_default().push(note);
            } else {
                orphaned_notes.push(note);
            }
        } else {
            by_group.entry(None).or_default().push(note);
        }
    }

    if let Some(inbox) = by_group.get(&None) {
        if !inbox.is_empty() {
            out.push_str("## 收件箱\n\n");
            for note in inbox {
                append_markdown_note(&mut out, note);
            }
            out.push('\n');
        }
    }

    for group in groups {
        if let Some(group_notes) = by_group.get(&Some(group.id.as_str())) {
            if !group_notes.is_empty() {
                out.push_str(&format!("## {} ({})\n\n", group.name, group.color));
                for note in group_notes {
                    append_markdown_note(&mut out, note);
                }
                out.push('\n');
            }
        }
    }

    if !orphaned_notes.is_empty() {
        out.push_str("## 未分组\n\n");
        for note in orphaned_notes {
            append_markdown_note(&mut out, note);
        }
        out.push('\n');
    }

    if !archived_notes.is_empty() {
        out.push_str("## 已归档\n\n");
        for note in archived_notes {
            append_markdown_note(&mut out, note);
        }
        out.push('\n');
    }

    out
}

fn append_markdown_note(out: &mut String, note: &NoteDto) {
    let check = if note.is_done { "x" } else { " " };
    let pin = if note.is_pinned { " 📌" } else { "" };
    out.push_str(&format!("- [{}] **{}**{}\n", check, note.title, pin));
    let rendered = html_to_markdown(&note.content);
    if !rendered.trim().is_empty() {
        for line in rendered.lines() {
            out.push_str(&format!("  {}\n", line));
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HtmlListKind {
    Unordered,
    Ordered(usize),
}

fn decode_html_entities(input: &str) -> String {
    if !input.contains('&') {
        return input.to_string();
    }
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(amp_idx) = rest.find('&') {
        out.push_str(&rest[..amp_idx]);
        let after_amp = &rest[amp_idx..];
        let matched = if let Some(tail) = after_amp.strip_prefix("&amp;") {
            out.push('&');
            Some(tail)
        } else if let Some(tail) = after_amp.strip_prefix("&lt;") {
            out.push('<');
            Some(tail)
        } else if let Some(tail) = after_amp.strip_prefix("&gt;") {
            out.push('>');
            Some(tail)
        } else if let Some(tail) = after_amp.strip_prefix("&quot;") {
            out.push('"');
            Some(tail)
        } else if let Some(tail) = after_amp
            .strip_prefix("&#39;")
            .or_else(|| after_amp.strip_prefix("&#x27;"))
            .or_else(|| after_amp.strip_prefix("&#X27;"))
            .or_else(|| after_amp.strip_prefix("&apos;"))
        {
            out.push('\'');
            Some(tail)
        } else if let Some(tail) = after_amp.strip_prefix("&nbsp;") {
            out.push(' ');
            Some(tail)
        } else {
            None
        };

        if let Some(tail) = matched {
            rest = tail;
        } else {
            out.push('&');
            rest = &after_amp[1..];
        }
    }
    out.push_str(rest);
    out
}

/// Find the end index (inclusive of `>`) if `s` starts with a valid HTML tag `<tag ...>` or `</tag>`.
fn parse_html_tag(s: &str) -> Option<(bool, String, usize)> {
    let bytes = s.as_bytes();
    if bytes.len() < 3 || bytes[0] != b'<' {
        return None;
    }
    let mut idx = 1;
    let is_closing = if bytes[idx] == b'/' {
        idx += 1;
        true
    } else {
        false
    };
    if idx >= bytes.len() || !bytes[idx].is_ascii_alphabetic() {
        return None;
    }
    let name_start = idx;
    while idx < bytes.len() && (bytes[idx].is_ascii_alphanumeric() || bytes[idx] == b'-') {
        idx += 1;
    }
    let tag_name = s[name_start..idx].to_ascii_lowercase();
    if idx < bytes.len()
        && !matches!(bytes[idx], b'>' | b'/' | b' ' | b'\t' | b'\n' | b'\r')
    {
        return None;
    }

    let mut in_quote: Option<u8> = None;
    while idx < bytes.len() {
        let b = bytes[idx];
        match in_quote {
            Some(q) => {
                if b == q {
                    in_quote = None;
                }
            }
            None => {
                if b == b'"' || b == b'\'' {
                    in_quote = Some(b);
                } else if b == b'<' {
                    return None;
                } else if b == b'>' {
                    return Some((is_closing, tag_name, idx + 1));
                }
            }
        }
        idx += 1;
    }
    None
}

fn contains_html_tag(raw: &str) -> bool {
    let mut rest = raw;
    while let Some(lt) = rest.find('<') {
        let candidate = &rest[lt..];
        if parse_html_tag(candidate).is_some() {
            return true;
        }
        rest = &candidate[1..];
    }
    false
}

/// Convert lightweight rich-text HTML stored in `notes.content` into clean Markdown.
/// Plain-text notes without HTML tags pass through cleanly.
pub fn html_to_markdown(raw: &str) -> String {
    let normalized = if raw.contains('\r') {
        raw.replace("\r\n", "\n").replace('\r', "\n")
    } else {
        raw.to_string()
    };

    if !contains_html_tag(&normalized) {
        return decode_html_entities(&normalized);
    }

    let mut out = String::with_capacity(normalized.len());
    let mut list_stack: Vec<HtmlListKind> = Vec::new();
    let mut in_list_item: usize = 0;
    let mut in_blockquote: usize = 0;
    let mut at_line_start = true;
    let mut last_was_br = false;

    let ensure_blockquote_prefix =
        |out: &mut String, in_blockquote: usize, at_line_start: &mut bool| {
            if *at_line_start && in_blockquote > 0 {
                for _ in 0..in_blockquote {
                    out.push_str("> ");
                }
                *at_line_start = false;
            }
        };

    let push_text = |text: &str,
                     out: &mut String,
                     list_stack: &[HtmlListKind],
                     in_list_item: usize,
                     in_blockquote: usize,
                     at_line_start: &mut bool,
                     last_was_br: &mut bool| {
        if text.is_empty() {
            return;
        }
        // Ignore pure formatting whitespace between <ul>/<ol> and <li> tags.
        if !list_stack.is_empty() && in_list_item == 0 && text.chars().all(char::is_whitespace) {
            return;
        }
        let decoded = decode_html_entities(text);
        let mut first = true;
        for segment in decoded.split('\n') {
            if !first {
                out.push('\n');
                *at_line_start = true;
            }
            first = false;
            if !segment.is_empty() {
                ensure_blockquote_prefix(out, in_blockquote, at_line_start);
                out.push_str(segment);
                *at_line_start = false;
                *last_was_br = false;
            }
        }
    };

    let mut pos = 0;
    while pos < normalized.len() {
        let rest = &normalized[pos..];
        let Some(rel_lt) = rest.find('<') else {
            push_text(
                rest,
                &mut out,
                &list_stack,
                in_list_item,
                in_blockquote,
                &mut at_line_start,
                &mut last_was_br,
            );
            break;
        };

        if rel_lt > 0 {
            push_text(
                &rest[..rel_lt],
                &mut out,
                &list_stack,
                in_list_item,
                in_blockquote,
                &mut at_line_start,
                &mut last_was_br,
            );
        }

        let tag_slice = &rest[rel_lt..];
        let Some((is_closing, tag_name, tag_len)) = parse_html_tag(tag_slice) else {
            // Literal '<' (not a tag)
            ensure_blockquote_prefix(&mut out, in_blockquote, &mut at_line_start);
            out.push('<');
            at_line_start = false;
            last_was_br = false;
            pos += rel_lt + 1;
            continue;
        };

        match (is_closing, tag_name.as_str()) {
            (false, "b" | "strong") => {
                ensure_blockquote_prefix(&mut out, in_blockquote, &mut at_line_start);
                out.push_str("**");
                at_line_start = false;
                last_was_br = false;
            }
            (true, "b" | "strong") => {
                out.push_str("**");
            }
            (false, "i" | "em") => {
                ensure_blockquote_prefix(&mut out, in_blockquote, &mut at_line_start);
                out.push('*');
                at_line_start = false;
                last_was_br = false;
            }
            (true, "i" | "em") => {
                out.push('*');
            }
            (false, "s" | "del") => {
                ensure_blockquote_prefix(&mut out, in_blockquote, &mut at_line_start);
                out.push_str("~~");
                at_line_start = false;
                last_was_br = false;
            }
            (true, "s" | "del") => {
                out.push_str("~~");
            }
            (false, "code") => {
                ensure_blockquote_prefix(&mut out, in_blockquote, &mut at_line_start);
                out.push('`');
                at_line_start = false;
                last_was_br = false;
            }
            (true, "code") => {
                out.push('`');
            }
            (false, "br") => {
                out.push('\n');
                at_line_start = true;
                last_was_br = true;
            }
            (false, "p" | "div") => {
                if !out.is_empty() && !at_line_start {
                    out.push('\n');
                    at_line_start = true;
                }
                last_was_br = false;
            }
            (true, "p" | "div") => {
                if !last_was_br && !at_line_start {
                    out.push('\n');
                    at_line_start = true;
                }
                last_was_br = false;
            }
            (false, "blockquote") => {
                if !out.is_empty() && !at_line_start {
                    out.push('\n');
                    at_line_start = true;
                }
                in_blockquote += 1;
                last_was_br = false;
            }
            (true, "blockquote") => {
                in_blockquote = in_blockquote.saturating_sub(1);
                if !at_line_start {
                    out.push('\n');
                    at_line_start = true;
                }
                last_was_br = false;
            }
            (false, "ul") => {
                if !out.is_empty() && !at_line_start {
                    out.push('\n');
                    at_line_start = true;
                }
                list_stack.push(HtmlListKind::Unordered);
                last_was_br = false;
            }
            (false, "ol") => {
                if !out.is_empty() && !at_line_start {
                    out.push('\n');
                    at_line_start = true;
                }
                list_stack.push(HtmlListKind::Ordered(0));
                last_was_br = false;
            }
            (true, "ul" | "ol") => {
                list_stack.pop();
                if !at_line_start {
                    out.push('\n');
                    at_line_start = true;
                }
                last_was_br = false;
            }
            (false, "li") => {
                if !out.is_empty() && !at_line_start {
                    out.push('\n');
                    at_line_start = true;
                }
                ensure_blockquote_prefix(&mut out, in_blockquote, &mut at_line_start);
                match list_stack.last_mut() {
                    Some(HtmlListKind::Ordered(n)) => {
                        *n += 1;
                        out.push_str(&format!("{n}. "));
                    }
                    _ => {
                        out.push_str("- ");
                    }
                }
                in_list_item += 1;
                at_line_start = false;
                last_was_br = false;
            }
            (true, "li") => {
                in_list_item = in_list_item.saturating_sub(1);
                if !at_line_start {
                    out.push('\n');
                    at_line_start = true;
                }
                last_was_br = false;
            }
            (false, "img") => {
                ensure_blockquote_prefix(&mut out, in_blockquote, &mut at_line_start);
                out.push_str("[图片]");
                at_line_start = false;
                last_was_br = false;
            }
            // Strip remaining formatting wrappers (span, mark, u, a, etc.) cleanly
            _ => {}
        }

        pos += rel_lt + tag_len;
    }

    out.trim_end_matches('\n').to_string()
}

pub(crate) fn normalize_remind_repeat(raw: Option<&str>) -> Result<Option<String>, String> {
    let Some(val) = raw else {
        return Ok(None);
    };
    let norm = val.trim().to_ascii_lowercase();
    match norm.as_str() {
        "" | "none" => Ok(None),
        "daily" | "weekdays" | "weekly" | "monthly" => Ok(Some(norm)),
        other => Err(format!("不支持的重复周期: {other}")),
    }
}

fn is_valid_hex_color(raw: &str) -> bool {
    let bytes = raw.as_bytes();
    if bytes.first() != Some(&b'#') {
        return false;
    }
    let hex = &bytes[1..];
    (hex.len() == 3 || hex.len() == 6) && hex.iter().all(|b| b.is_ascii_hexdigit())
}

fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0)
}

fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap_year(year) {
                29
            } else {
                28
            }
        }
        _ => 30,
    }
}

/// Howard Hinnant's civil-to-days algorithm: days since 1970-01-01.
fn days_from_civil(year: i32, month: u32, day: u32) -> i64 {
    let y = i64::from(year) - if month <= 2 { 1 } else { 0 };
    let era = y.div_euclid(400);
    let yoe = (y - era * 400) as u64;
    let m = u64::from(month);
    let d = u64::from(day);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe as i64 - 719_468
}

/// Howard Hinnant's days-to-civil algorithm: returns (year, month 1..12, day 1..31).
fn civil_from_days(z: i64) -> (i32, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = (y + if m <= 2 { 1 } else { 0 }) as i32;
    (year, m as u32, d as u32)
}

/// ISO weekday: 1 = Monday .. 7 = Sunday.
fn iso_weekday(year: i32, month: u32, day: u32) -> u32 {
    let days = days_from_civil(year, month, day);
    ((days + 3).rem_euclid(7) + 1) as u32
}

fn advance_civil_date(
    year: i32,
    month: u32,
    day: u32,
    repeat: &str,
    anchor_dom: u32,
) -> Option<(i32, u32, u32)> {
    match repeat {
        "daily" => Some(civil_from_days(days_from_civil(year, month, day) + 1)),
        "weekdays" => {
            let mut next_days = days_from_civil(year, month, day) + 1;
            for _ in 0..7 {
                let (ny, nm, nd) = civil_from_days(next_days);
                if iso_weekday(ny, nm, nd) <= 5 {
                    return Some((ny, nm, nd));
                }
                next_days += 1;
            }
            None
        }
        "weekly" => Some(civil_from_days(days_from_civil(year, month, day) + 7)),
        "monthly" => {
            let (ny, nm) = if month >= 12 {
                (year + 1, 1)
            } else {
                (year, month + 1)
            };
            let clamped_day = anchor_dom.min(days_in_month(ny, nm));
            Some((ny, nm, clamped_day))
        }
        _ => None,
    }
}

#[cfg(unix)]
fn epoch_ms_to_local_parts(epoch_ms: i64) -> (i32, u32, u32, u32, u32, u32, u32) {
    #[repr(C)]
    struct LibcTm {
        tm_sec: i32,
        tm_min: i32,
        tm_hour: i32,
        tm_mday: i32,
        tm_mon: i32,
        tm_year: i32,
        tm_wday: i32,
        tm_yday: i32,
        tm_isdst: i32,
        _pad: [i64; 4],
    }
    extern "C" {
        fn localtime_r(timep: *const i64, result: *mut LibcTm) -> *mut LibcTm;
    }
    let secs = epoch_ms.div_euclid(1000);
    let ms = epoch_ms.rem_euclid(1000) as u32;
    let mut out = LibcTm {
        tm_sec: 0,
        tm_min: 0,
        tm_hour: 0,
        tm_mday: 1,
        tm_mon: 0,
        tm_year: 70,
        tm_wday: 0,
        tm_yday: 0,
        tm_isdst: 0,
        _pad: [0; 4],
    };
    let ptr = unsafe { localtime_r(&secs, &mut out) };
    if !ptr.is_null() {
        return (
            out.tm_year + 1900,
            (out.tm_mon + 1).clamp(1, 12) as u32,
            out.tm_mday.clamp(1, 31) as u32,
            out.tm_hour.clamp(0, 23) as u32,
            out.tm_min.clamp(0, 59) as u32,
            out.tm_sec.clamp(0, 59) as u32,
            ms,
        );
    }
    let (y, m, d) = civil_from_days(secs.div_euclid(86_400));
    let rem = secs.rem_euclid(86_400) as u32;
    (y, m, d, rem / 3600, (rem % 3600) / 60, rem % 60, ms)
}

#[cfg(unix)]
fn local_parts_to_epoch_ms(
    year: i32,
    month: u32,
    day: u32,
    hour: u32,
    min: u32,
    sec: u32,
    ms: u32,
) -> Option<i64> {
    #[repr(C)]
    struct LibcTm {
        tm_sec: i32,
        tm_min: i32,
        tm_hour: i32,
        tm_mday: i32,
        tm_mon: i32,
        tm_year: i32,
        tm_wday: i32,
        tm_yday: i32,
        tm_isdst: i32,
        _pad: [i64; 4],
    }
    extern "C" {
        fn mktime(tm: *mut LibcTm) -> i64;
    }
    let mut tm = LibcTm {
        tm_sec: sec as i32,
        tm_min: min as i32,
        tm_hour: hour as i32,
        tm_mday: day as i32,
        tm_mon: (month as i32) - 1,
        tm_year: year - 1900,
        tm_wday: 0,
        tm_yday: 0,
        tm_isdst: -1,
        _pad: [0; 4],
    };
    let secs = unsafe { mktime(&mut tm) };
    if secs == -1 && year > 1970 {
        return None;
    }
    Some(secs.saturating_mul(1000).saturating_add(i64::from(ms)))
}

#[cfg(target_os = "windows")]
fn epoch_ms_to_local_parts(epoch_ms: i64) -> (i32, u32, u32, u32, u32, u32, u32) {
    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct WinFileTime {
        dw_low_date_time: u32,
        dw_high_date_time: u32,
    }
    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct WinSystemTime {
        w_year: u16,
        w_month: u16,
        w_day_of_week: u16,
        w_day: u16,
        w_hour: u16,
        w_minute: u16,
        w_second: u16,
        w_milliseconds: u16,
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn FileTimeToSystemTime(ft: *const WinFileTime, st: *mut WinSystemTime) -> i32;
        fn SystemTimeToTzSpecificLocalTime(
            tz: *const core::ffi::c_void,
            utc: *const WinSystemTime,
            local: *mut WinSystemTime,
        ) -> i32;
    }
    const EPOCH_DIFF_100NS: u64 = 116_444_736_000_000_000;
    if epoch_ms >= 0 {
        let ticks = EPOCH_DIFF_100NS.saturating_add((epoch_ms as u64).saturating_mul(10_000));
        let ft = WinFileTime {
            dw_low_date_time: (ticks & 0xFFFF_FFFF) as u32,
            dw_high_date_time: (ticks >> 32) as u32,
        };
        let mut utc = WinSystemTime::default();
        let mut local = WinSystemTime::default();
        let ok = unsafe {
            FileTimeToSystemTime(&ft, &mut utc) != 0
                && SystemTimeToTzSpecificLocalTime(core::ptr::null(), &utc, &mut local) != 0
        };
        if ok {
            return (
                i32::from(local.w_year),
                u32::from(local.w_month),
                u32::from(local.w_day),
                u32::from(local.w_hour),
                u32::from(local.w_minute),
                u32::from(local.w_second),
                u32::from(local.w_milliseconds),
            );
        }
    }
    let secs = epoch_ms.div_euclid(1000);
    let ms = epoch_ms.rem_euclid(1000) as u32;
    let (y, m, d) = civil_from_days(secs.div_euclid(86_400));
    let rem = secs.rem_euclid(86_400) as u32;
    (y, m, d, rem / 3600, (rem % 3600) / 60, rem % 60, ms)
}

#[cfg(target_os = "windows")]
fn local_parts_to_epoch_ms(
    year: i32,
    month: u32,
    day: u32,
    hour: u32,
    min: u32,
    sec: u32,
    ms: u32,
) -> Option<i64> {
    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct WinFileTime {
        dw_low_date_time: u32,
        dw_high_date_time: u32,
    }
    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct WinSystemTime {
        w_year: u16,
        w_month: u16,
        w_day_of_week: u16,
        w_day: u16,
        w_hour: u16,
        w_minute: u16,
        w_second: u16,
        w_milliseconds: u16,
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn TzSpecificLocalTimeToSystemTime(
            tz: *const core::ffi::c_void,
            local: *const WinSystemTime,
            utc: *mut WinSystemTime,
        ) -> i32;
        fn SystemTimeToFileTime(st: *const WinSystemTime, ft: *mut WinFileTime) -> i32;
    }
    const EPOCH_DIFF_100NS: u64 = 116_444_736_000_000_000;
    let local = WinSystemTime {
        w_year: year as u16,
        w_month: month as u16,
        w_day_of_week: 0,
        w_day: day as u16,
        w_hour: hour as u16,
        w_minute: min as u16,
        w_second: sec as u16,
        w_milliseconds: ms as u16,
    };
    let mut utc = WinSystemTime::default();
    let mut ft = WinFileTime::default();
    let ok = unsafe {
        TzSpecificLocalTimeToSystemTime(core::ptr::null(), &local, &mut utc) != 0
            && SystemTimeToFileTime(&utc, &mut ft) != 0
    };
    if !ok {
        return None;
    }
    let ticks = (u64::from(ft.dw_high_date_time) << 32) | u64::from(ft.dw_low_date_time);
    let diff = ticks.checked_sub(EPOCH_DIFF_100NS)?;
    Some((diff / 10_000) as i64)
}

/// Compute the next local-timezone reminder timestamp strictly greater than both `base_ms` and `now_ms`.
pub(crate) fn compute_next_repeat_ms(base_ms: i64, repeat: &str, now_ms: i64) -> Option<i64> {
    let (mut y, mut m, mut d, hour, min, sec, ms) = epoch_ms_to_local_parts(base_ms);
    let anchor_dom = d;
    for _ in 0..4000 {
        let (ny, nm, nd) = advance_civil_date(y, m, d, repeat, anchor_dom)?;
        y = ny;
        m = nm;
        d = nd;
        if let Some(cand) = local_parts_to_epoch_ms(y, m, d, hour, min, sec, ms) {
            if cand > now_ms && cand > base_ms {
                return Some(cand);
            }
        }
    }
    None
}

/// Deterministic timezone-offset variant for unit testing across any host timezone.
#[cfg(test)]
pub(crate) fn compute_next_repeat_ms_with_offset(
    base_ms: i64,
    repeat: &str,
    now_ms: i64,
    tz_offset_secs: i64,
) -> Option<i64> {
    let offset_ms = tz_offset_secs * 1000;
    let local_base = base_ms + offset_ms;
    let base_secs = local_base.div_euclid(1000);
    let ms = local_base.rem_euclid(1000);
    let (mut y, mut m, mut d) = civil_from_days(base_secs.div_euclid(86_400));
    let tod_secs = base_secs.rem_euclid(86_400);
    let anchor_dom = d;

    for _ in 0..4000 {
        let (ny, nm, nd) = advance_civil_date(y, m, d, repeat, anchor_dom)?;
        y = ny;
        m = nm;
        d = nd;
        let cand_local_secs = days_from_civil(y, m, d) * 86_400 + tod_secs;
        let cand = cand_local_secs * 1000 + ms - offset_ms;
        if cand > now_ms && cand > base_ms {
            return Some(cand);
        }
    }
    None
}

fn normalize_note_dedupe_text(raw: &str) -> String {
    raw.replace("\r\n", "\n").replace('\r', "\n").trim().to_string()
}

pub(crate) fn extract_attachment_names_from_html(html: &str, out: &mut HashSet<String>) {
    let needle = "data-zmemo-att=\"";
    let mut rest = html;
    while let Some(idx) = rest.find(needle) {
        let after = &rest[idx + needle.len()..];
        if let Some(end) = after.find('"') {
            let name = after[..end].trim();
            if is_valid_attachment_filename(name) {
                out.insert(name.to_string());
            }
            rest = &after[end + 1..];
        } else {
            break;
        }
    }
}

pub fn is_valid_attachment_filename(name: &str) -> bool {
    if name.len() < 10 || name.len() > 72 {
        return false;
    }
    if name.contains('/') || name.contains('\\') || name.contains("..") {
        return false;
    }
    let Some((stem, ext)) = name.rsplit_once('.') else {
        return false;
    };
    if stem.len() < 6 || !stem.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-') {
        return false;
    }
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "webp" | "png" | "jpg" | "jpeg"
    )
}

const MAX_IMPORT_JSON_BYTES: usize = 16 * 1024 * 1024;
const MAX_IMPORT_GROUPS: usize = 500;
const MAX_IMPORT_NOTES: usize = 10_000;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BackupPayload {
    #[serde(default)]
    groups: Vec<BackupGroup>,
    #[serde(default)]
    notes: Vec<BackupNote>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BackupGroup {
    id: String,
    name: String,
    color: String,
    #[serde(default = "default_import_sort")]
    sort_order: f64,
    #[serde(default)]
    created_at: i64,
    #[serde(default)]
    updated_at: i64,
    #[serde(default = "default_import_version")]
    version: i64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BackupNote {
    id: String,
    #[serde(default)]
    group_id: Option<String>,
    title: String,
    #[serde(default)]
    content: String,
    #[serde(default)]
    is_done: bool,
    #[serde(default)]
    done_at: Option<i64>,
    #[serde(default)]
    is_pinned: bool,
    #[serde(default)]
    is_archived: bool,
    #[serde(default)]
    is_private: bool,
    #[serde(default = "default_import_sort")]
    sort_order: f64,
    #[serde(default)]
    remind_at: Option<i64>,
    #[serde(default)]
    remind_repeat: Option<String>,
    #[serde(default)]
    created_at: i64,
    #[serde(default)]
    updated_at: i64,
    #[serde(default = "default_import_version")]
    version: i64,
    #[serde(default)]
    device_id: Option<String>,
}

fn default_import_sort() -> f64 {
    1000.0
}

fn default_import_version() -> i64 {
    1
}

fn parse_notes_backup_json(raw_json: &str) -> Result<BackupPayload, String> {
    if raw_json.len() > MAX_IMPORT_JSON_BYTES {
        return Err("备份文件超过 16 MB 上限".to_string());
    }
    let mut payload: BackupPayload = serde_json::from_str(raw_json)
        .map_err(|e| format!("备份 JSON 格式无效，请确认是 ZMemo 导出的 JSON 文件（{e}）"))?;

    if payload.groups.len() > MAX_IMPORT_GROUPS {
        return Err(format!("分组数量超过上限（最多 {MAX_IMPORT_GROUPS} 个）"));
    }
    if payload.notes.len() > MAX_IMPORT_NOTES {
        return Err(format!("便签数量超过上限（最多 {MAX_IMPORT_NOTES} 条）"));
    }

    let now = now_ms();
    let mut seen_groups = HashSet::new();
    payload.groups.retain_mut(|g| {
        g.id = g.id.trim().to_string();
        g.name = g.name.trim().to_string();
        g.color = g.color.trim().to_string();
        if g.id.is_empty() || g.name.is_empty() || !seen_groups.insert(g.id.clone()) {
            return false;
        }
        if !is_valid_hex_color(&g.color) {
            g.color = "#5AC8FA".to_string();
        }
        if g.created_at <= 0 {
            g.created_at = now;
        }
        if g.updated_at <= 0 {
            g.updated_at = g.created_at;
        }
        true
    });

    let mut seen_notes = HashSet::new();
    payload.notes.retain_mut(|n| {
        n.id = n.id.trim().to_string();
        n.title = n.title.trim().to_string();
        if n.id.is_empty() || n.title.is_empty() || !seen_notes.insert(n.id.clone()) {
            return false;
        }
        if n.created_at <= 0 {
            n.created_at = now;
        }
        if n.updated_at <= 0 {
            n.updated_at = n.created_at;
        }
        n.group_id = n
            .group_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);
        true
    });

    if payload.groups.is_empty() && payload.notes.is_empty() {
        return Err("备份文件中没有可导入的有效分组或便签".to_string());
    }
    Ok(payload)
}

fn load_all_group_timestamps(conn: &Connection) -> Result<HashMap<String, (i64, bool)>, String> {
    let mut stmt = conn
        .prepare("SELECT id, updated_at, deleted_at IS NOT NULL FROM groups")
        .map_err(|e| format!("failed to read existing groups for import: {e}"))?;
    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                (row.get::<_, i64>(1)?, row.get::<_, i64>(2)? != 0),
            ))
        })
        .map_err(|e| format!("failed to map existing groups for import: {e}"))?;
    let mut map = HashMap::new();
    for row in rows {
        if let Ok((id, meta)) = row {
            map.insert(id, meta);
        }
    }
    Ok(map)
}

fn load_all_note_timestamps(conn: &Connection) -> Result<HashMap<String, (i64, bool)>, String> {
    let mut stmt = conn
        .prepare("SELECT id, updated_at, deleted_at IS NOT NULL FROM notes")
        .map_err(|e| format!("failed to read existing notes for import: {e}"))?;
    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                (row.get::<_, i64>(1)?, row.get::<_, i64>(2)? != 0),
            ))
        })
        .map_err(|e| format!("failed to map existing notes for import: {e}"))?;
    let mut map = HashMap::new();
    for row in rows {
        if let Ok((id, meta)) = row {
            map.insert(id, meta);
        }
    }
    Ok(map)
}
