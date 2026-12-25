use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::{Mutex, MutexGuard};

use rusqlite::types::Value;
use rusqlite::{params, params_from_iter, Connection, OptionalExtension, Row};
use serde_json::json;
use ulid::Ulid;

use crate::db::models::{
    current_platform, generate_pet_hook_token, is_valid_list_density, is_valid_pet_activity_level,
    is_valid_pet_desktop_zone_mode, is_valid_pet_double_click_action, is_valid_pet_event_frequency,
    is_valid_pet_focus_mode, is_valid_pet_id, is_valid_pet_mode, is_valid_pet_sedentary_minutes,
    is_valid_pet_size, is_valid_pet_strip_align, is_valid_reminder_auto_dismiss_seconds,
    is_valid_reminder_pet_advance_minutes, is_valid_skin_id, is_valid_update_mirror_mode,
    normalize_default_sticky_opacity, normalize_drawer_collapsed_width, normalize_drawer_height,
    normalize_drawer_opacity, normalize_drawer_width, normalize_font_size_px,
    normalize_pet_ghost_opacity, normalize_pet_hook_port, normalize_pet_opacity,
    normalize_pet_sedentary_minutes, normalize_pet_strip_width_pct,
    normalize_reminder_auto_dismiss_seconds, normalize_reminder_pet_advance_minutes,
    normalize_update_check_interval_minutes, normalize_update_mirror_url, now_ms, AppSettingsDto,
    CreateGroupInput,
    CreateNoteInput, GroupDto, ListNotesQuery, NoteDto, StickyWindowDto, TrayBadgeInfo,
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

        conn.execute(
            "INSERT INTO notes
                (id, group_id, title, content, is_done, done_at, is_pinned, is_menubar_pinned,
                 is_archived, sort_order, remind_at, created_at, updated_at, deleted_at, version,
                 device_id, sync_status)
             VALUES (?1, ?2, ?3, ?4, 0, NULL, 0, 0, 0, ?5, ?6, ?7, ?8, NULL, 1, ?9, 'pending')",
            params![
                id,
                group_id,
                title,
                content,
                next_order,
                input.remind_at,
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
            sort_order: next_order,
            remind_at: input.remind_at,
            created_at: ts,
            updated_at: ts,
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

        if let Some(expected_version) = input.expected_version {
            if current_version != expected_version {
                let has_field_bases = input.base_title.is_some()
                    || input.base_content.is_some()
                    || input.base_group_id.is_some()
                    || input.base_remind_at.is_some()
                    || input.base_is_pinned.is_some();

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
                if let Some(incoming) = input.is_pinned {
                    let conflicted = match input.base_is_pinned {
                        Some(base) => note.is_pinned != base && note.is_pinned != incoming,
                        None => note.is_pinned != incoming,
                    };
                    if conflicted {
                        conflicting_fields.push("置顶状态");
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
        if let Some(remind_at) = next_remind_patch {
            note.remind_at = remind_at;
        }

        let ts = now_ms();
        note.updated_at = ts;
        note.version = current_version + 1;
        note.sync_status = "pending".to_string();

        let affected = conn
            .execute(
                "UPDATE notes
                 SET title = ?1, content = ?2, group_id = ?3, is_pinned = ?4, remind_at = ?5,
                     updated_at = ?6, version = ?7, sync_status = 'pending'
                 WHERE id = ?8 AND version = ?9 AND deleted_at IS NULL",
                params![
                    note.title,
                    note.content,
                    note.group_id,
                    bool_to_i64(note.is_pinned),
                    note.remind_at,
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
        let conn = self.lock_conn()?;
        let mut note =
            read_note_by_id(&conn, id, false)?.ok_or_else(|| format!("note not found: {id}"))?;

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
    /// - `Ok(Some((updated, true, prev_done_at)))` if transitioned from undone to done.
    pub fn mark_note_done(&self, id: &str) -> Result<Option<(NoteDto, bool, Option<i64>)>, String> {
        self.mark_note_done_at(id, now_ms())
    }

    pub fn mark_note_done_at(
        &self,
        id: &str,
        ts: i64,
    ) -> Result<Option<(NoteDto, bool, Option<i64>)>, String> {
        let conn = self.lock_conn()?;
        let Some(note) = read_note_by_id(&conn, id, false)? else {
            return Ok(None);
        };
        if note.is_done {
            let prev_done_at = note.done_at;
            return Ok(Some((note, false, prev_done_at)));
        }

        let prev_done_at = note.done_at;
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
                        is_menubar_pinned, is_archived, sort_order, remind_at,
                        created_at, updated_at, version, device_id, sync_status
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
                        is_menubar_pinned, is_archived, sort_order, remind_at,
                        created_at, updated_at, version, device_id, sync_status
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
                "SELECT id, target_type, target_id, skin_id, x, y, width, height, always_on_top, click_through, is_open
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
                "SELECT id, target_type, target_id, skin_id, x, y, width, height, always_on_top, click_through, is_open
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
            "SELECT id, target_type, target_id, skin_id, x, y, width, height, always_on_top, click_through, is_open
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
            "SELECT id, target_type, target_id, skin_id, x, y, width, height, always_on_top, click_through, is_open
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
        conn.execute(
            "INSERT INTO sticky_windows
                (id, target_type, target_id, skin_id, x, y, width, height, always_on_top, click_through, is_open, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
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
                ts
            ],
        )
        .map_err(|e| format!("failed to upsert sticky_window: {e}"))?;
        crate::diagnostics::record_db_write("sticky");

        let mut saved = sticky.clone();
        saved.always_on_top = effective_always_on_top;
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
            "SELECT id, target_type, target_id, skin_id, x, y, width, height, always_on_top, click_through, is_open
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
            "SELECT id, target_type, target_id, skin_id, x, y, width, height, always_on_top, click_through, is_open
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
            "SELECT id, target_type, target_id, skin_id, x, y, width, height, always_on_top, click_through, is_open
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
                "SELECT id, target_type, target_id, skin_id, x, y, width, height, always_on_top, click_through, is_open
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
        if !settings.global_shortcut.is_empty()
            && !settings.click_through_shortcut.is_empty()
            && settings
                .global_shortcut
                .eq_ignore_ascii_case(&settings.click_through_shortcut)
        {
            return Err("一键穿透快捷键不能与全局呼出快捷键相同".to_string());
        }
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
                is_menubar_pinned, is_archived, sort_order, remind_at,
                created_at, updated_at, version, device_id, sync_status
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
                is_menubar_pinned, is_archived, sort_order, remind_at,
                created_at, updated_at, version, device_id, sync_status
         FROM notes WHERE id = ?1"
    } else {
        "SELECT id, group_id, title, content, is_done, done_at, is_pinned,
                is_menubar_pinned, is_archived, sort_order, remind_at,
                created_at, updated_at, version, device_id, sync_status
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
        sort_order: row.get(9)?,
        remind_at: row.get(10)?,
        created_at: row.get(11)?,
        updated_at: row.get(12)?,
        version: row.get(13)?,
        device_id: row.get(14)?,
        sync_status: row.get(15)?,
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
            // Strip remaining formatting wrappers (span, mark, u, etc.) cleanly
            _ => {}
        }

        pos += rel_lt + tag_len;
    }

    out.trim_end_matches('\n').to_string()
}
