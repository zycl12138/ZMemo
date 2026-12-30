use rusqlite::{params, Connection, OptionalExtension};
use ulid::Ulid;

use crate::db::models::now_ms;

pub const META_DEVICE_ID: &str = "device_id";
pub const META_LAST_SYNC_CURSOR: &str = "last_sync_cursor";
pub const META_SYNC_PROVIDER: &str = "sync_provider";
pub const META_APP_SETTINGS_JSON: &str = "app_settings_json";
pub const META_ONBOARDING_PENDING: &str = "onboarding_pending";
pub const META_PET_AFFECTION_SCORE: &str = "pet_affection_score";
pub const META_PET_MEMORY_JSON: &str = "pet_memory_json";
pub const META_PET_RPG_JSON: &str = "pet_rpg_json";
pub const META_REMINDER_WATERMARK_MS: &str = "reminder_watermark_ms";
pub const META_STICKY_COORDS_V2_MIGRATED: &str = "sticky_coords_v2_migrated";
const META_INITIAL_SEED_DONE: &str = "initial_seed_done";

const DEFAULT_GROUPS: &[(&str, &str, f64)] = &[
    ("工作", "#5AC8FA", 1000.0),
    ("生活", "#FF7A90", 2000.0),
    ("灵感", "#FFCC00", 3000.0),
];

pub fn init_schema(conn: &mut Connection) -> Result<(), String> {
    conn.execute_batch(
        "
        PRAGMA busy_timeout = 5000;
        PRAGMA journal_mode = WAL;
        PRAGMA synchronous = NORMAL;
        PRAGMA foreign_keys = ON;
        ",
    )
    .map_err(|e| format!("failed to configure SQLite pragmas: {e}"))?;

    let tx = conn
        .transaction()
        .map_err(|e| format!("failed to start schema transaction: {e}"))?;

    tx.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS groups (
            id TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            color TEXT NOT NULL,
            sort_order REAL NOT NULL,
            created_at INTEGER NOT NULL,
            updated_at INTEGER NOT NULL,
            deleted_at INTEGER,
            version INTEGER NOT NULL DEFAULT 1,
            device_id TEXT NOT NULL,
            sync_status TEXT NOT NULL DEFAULT 'pending'
        );

        CREATE TABLE IF NOT EXISTS notes (
            id TEXT PRIMARY KEY,
            group_id TEXT REFERENCES groups(id) ON DELETE SET NULL,
            title TEXT NOT NULL,
            content TEXT NOT NULL DEFAULT '',
            is_done INTEGER NOT NULL DEFAULT 0,
            done_at INTEGER,
            is_pinned INTEGER NOT NULL DEFAULT 0,
            is_menubar_pinned INTEGER NOT NULL DEFAULT 0,
            is_archived INTEGER NOT NULL DEFAULT 0,
            is_private INTEGER NOT NULL DEFAULT 0,
            sort_order REAL NOT NULL,
            remind_at INTEGER,
            remind_repeat TEXT,
            created_at INTEGER NOT NULL,
            updated_at INTEGER NOT NULL,
            deleted_at INTEGER,
            version INTEGER NOT NULL DEFAULT 1,
            device_id TEXT NOT NULL,
            sync_status TEXT NOT NULL DEFAULT 'pending'
        );

        CREATE TABLE IF NOT EXISTS sticky_windows (
            id TEXT PRIMARY KEY,
            target_type TEXT NOT NULL CHECK (target_type IN ('note', 'group', 'list', 'compose')),
            target_id TEXT NOT NULL,
            skin_id TEXT,
            x REAL NOT NULL,
            y REAL NOT NULL,
            width REAL NOT NULL,
            height REAL NOT NULL,
            always_on_top INTEGER NOT NULL DEFAULT 1,
            click_through INTEGER NOT NULL DEFAULT 0,
            is_open INTEGER NOT NULL DEFAULT 1,
            bound_app_id TEXT,
            bound_app_name TEXT,
            updated_at INTEGER NOT NULL
        );

        CREATE TABLE IF NOT EXISTS sync_meta (
            key TEXT PRIMARY KEY,
            value TEXT NOT NULL
        );

        CREATE INDEX IF NOT EXISTS idx_groups_active
            ON groups (deleted_at, sort_order ASC);

        CREATE INDEX IF NOT EXISTS idx_notes_active_sort
            ON notes (deleted_at, is_archived, is_pinned DESC, is_done ASC, sort_order DESC);

        CREATE INDEX IF NOT EXISTS idx_notes_group
            ON notes (group_id) WHERE deleted_at IS NULL;

        CREATE INDEX IF NOT EXISTS idx_notes_menubar
            ON notes (is_menubar_pinned) WHERE is_menubar_pinned = 1 AND deleted_at IS NULL;

        CREATE INDEX IF NOT EXISTS idx_notes_done_archive
            ON notes (is_done, is_archived, done_at) WHERE deleted_at IS NULL;

        CREATE INDEX IF NOT EXISTS idx_sticky_target
            ON sticky_windows (target_type, target_id);
        ",
    )
    .map_err(|e| format!("failed to initialize database schema: {e}"))?;

    // Transparently widen legacy sticky_windows CHECK constraint to allow 'list' and 'compose'
    // without losing any existing rows.
    let sticky_table_sql: Option<String> = tx
        .query_row(
            "SELECT sql FROM sqlite_master WHERE type = 'table' AND name = 'sticky_windows'",
            [],
            |row| row.get(0),
        )
        .optional()
        .map_err(|e| format!("failed to inspect sticky_windows DDL: {e}"))?;
    if let Some(ddl) = sticky_table_sql {
        if !ddl.contains("'list'") || !ddl.contains("'compose'") {
            tx.execute_batch(
                "
                CREATE TABLE sticky_windows_v2 (
                    id TEXT PRIMARY KEY,
                    target_type TEXT NOT NULL CHECK (target_type IN ('note', 'group', 'list', 'compose')),
                    target_id TEXT NOT NULL,
                    skin_id TEXT,
                    x REAL NOT NULL,
                    y REAL NOT NULL,
                    width REAL NOT NULL,
                    height REAL NOT NULL,
                    always_on_top INTEGER NOT NULL DEFAULT 1,
                    click_through INTEGER NOT NULL DEFAULT 0,
                    is_open INTEGER NOT NULL DEFAULT 1,
                    updated_at INTEGER NOT NULL
                );
                INSERT INTO sticky_windows_v2
                    (id, target_type, target_id, skin_id, x, y, width, height, always_on_top, click_through, is_open, updated_at)
                SELECT id, target_type, target_id, skin_id, x, y, width, height, always_on_top, 0, is_open, updated_at
                FROM sticky_windows;
                DROP TABLE sticky_windows;
                ALTER TABLE sticky_windows_v2 RENAME TO sticky_windows;
                CREATE INDEX IF NOT EXISTS idx_sticky_target
                    ON sticky_windows (target_type, target_id);
                ",
            )
            .map_err(|e| format!("failed to upgrade sticky_windows target_type constraint: {e}"))?;
        }
    }

    // Idempotent column migration: add `click_through` on pre-existing v2 sticky_windows tables.
    let has_click_through: bool = {
        let mut stmt = tx
            .prepare("PRAGMA table_info(sticky_windows)")
            .map_err(|e| format!("failed to inspect sticky_windows columns: {e}"))?;
        let cols: Result<Vec<String>, _> = stmt
            .query_map([], |row| row.get::<_, String>(1))
            .map_err(|e| format!("failed to query sticky_windows columns: {e}"))?
            .collect();
        cols.map_err(|e| format!("failed to read sticky_windows columns: {e}"))?
            .iter()
            .any(|name| name == "click_through")
    };
    if !has_click_through {
        tx.execute(
            "ALTER TABLE sticky_windows ADD COLUMN click_through INTEGER NOT NULL DEFAULT 0",
            [],
        )
        .map_err(|e| format!("failed to add sticky_windows.click_through column: {e}"))?;
    }

    // Idempotent column migration: add `bound_app_id` and `bound_app_name` on pre-existing sticky_windows tables.
    let sticky_cols: Vec<String> = {
        let mut stmt = tx
            .prepare("PRAGMA table_info(sticky_windows)")
            .map_err(|e| format!("failed to inspect sticky_windows columns: {e}"))?;
        let cols: Result<Vec<String>, _> = stmt
            .query_map([], |row| row.get::<_, String>(1))
            .map_err(|e| format!("failed to query sticky_windows columns: {e}"))?
            .collect();
        cols.map_err(|e| format!("failed to read sticky_windows columns: {e}"))?
    };
    if !sticky_cols.iter().any(|name| name == "bound_app_id") {
        tx.execute("ALTER TABLE sticky_windows ADD COLUMN bound_app_id TEXT", [])
            .map_err(|e| format!("failed to add sticky_windows.bound_app_id column: {e}"))?;
    }
    if !sticky_cols.iter().any(|name| name == "bound_app_name") {
        tx.execute("ALTER TABLE sticky_windows ADD COLUMN bound_app_name TEXT", [])
            .map_err(|e| format!("failed to add sticky_windows.bound_app_name column: {e}"))?;
    }

    // Idempotent column migration: add `remind_repeat` and `is_private` on pre-existing notes tables.
    let note_cols: Vec<String> = {
        let mut stmt = tx
            .prepare("PRAGMA table_info(notes)")
            .map_err(|e| format!("failed to inspect notes columns: {e}"))?;
        let cols: Result<Vec<String>, _> = stmt
            .query_map([], |row| row.get::<_, String>(1))
            .map_err(|e| format!("failed to query notes columns: {e}"))?
            .collect();
        cols.map_err(|e| format!("failed to read notes columns: {e}"))?
    };
    if !note_cols.iter().any(|name| name == "remind_repeat") {
        tx.execute("ALTER TABLE notes ADD COLUMN remind_repeat TEXT", [])
            .map_err(|e| format!("failed to add notes.remind_repeat column: {e}"))?;
    }
    if !note_cols.iter().any(|name| name == "is_private") {
        tx.execute(
            "ALTER TABLE notes ADD COLUMN is_private INTEGER NOT NULL DEFAULT 0",
            [],
        )
        .map_err(|e| format!("failed to add notes.is_private column: {e}"))?;
    }

    // Ensure stable ULID device_id in sync_meta
    let existing_device_id: Option<String> = tx
        .query_row(
            "SELECT value FROM sync_meta WHERE key = ?1",
            params![META_DEVICE_ID],
            |row| row.get(0),
        )
        .optional()
        .map_err(|e| format!("failed to read device_id: {e}"))?;

    let device_id = match existing_device_id {
        Some(id) if !id.trim().is_empty() => id,
        _ => {
            let generated = Ulid::new().to_string();
            tx.execute(
                "INSERT INTO sync_meta (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![META_DEVICE_ID, generated],
            )
            .map_err(|e| format!("failed to persist device_id: {e}"))?;
            generated
        }
    };

    // Ensure sync_provider defaults to 'noop'
    tx.execute(
        "INSERT OR IGNORE INTO sync_meta (key, value) VALUES (?1, ?2)",
        params![META_SYNC_PROVIDER, "noop"],
    )
    .map_err(|e| format!("failed to persist default sync_provider: {e}"))?;

    // Seed 3 default color-dot groups on first initialization only
    let seeded: Option<String> = tx
        .query_row(
            "SELECT value FROM sync_meta WHERE key = ?1",
            params![META_INITIAL_SEED_DONE],
            |row| row.get(0),
        )
        .optional()
        .map_err(|e| format!("failed to read seed flag: {e}"))?;

    if seeded.is_none() {
        let total_groups: i64 = tx
            .query_row("SELECT COUNT(*) FROM groups", [], |row| row.get(0))
            .map_err(|e| format!("failed to count groups: {e}"))?;

        if total_groups == 0 {
            let ts = now_ms();
            for (name, color, sort_order) in DEFAULT_GROUPS {
                let id = Ulid::new().to_string();
                tx.execute(
                    "INSERT INTO groups
                        (id, name, color, sort_order, created_at, updated_at, deleted_at, version, device_id, sync_status)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, NULL, 1, ?7, 'pending')",
                    params![id, name, color, sort_order, ts, ts, device_id],
                )
                .map_err(|e| format!("failed to seed default group {name}: {e}"))?;
            }

            tx.execute(
                "INSERT INTO sync_meta (key, value) VALUES (?1, '1')
                 ON CONFLICT(key) DO UPDATE SET value = '1'",
                params![META_ONBOARDING_PENDING],
            )
            .map_err(|e| format!("failed to persist onboarding_pending flag: {e}"))?;

            tx.execute(
                "INSERT INTO sync_meta (key, value) VALUES (?1, '1')
                 ON CONFLICT(key) DO UPDATE SET value = '1'",
                params![META_STICKY_COORDS_V2_MIGRATED],
            )
            .map_err(|e| format!("failed to persist sticky coords migration flag: {e}"))?;
        }

        tx.execute(
            "INSERT INTO sync_meta (key, value) VALUES (?1, '1')
             ON CONFLICT(key) DO UPDATE SET value = '1'",
            params![META_INITIAL_SEED_DONE],
        )
        .map_err(|e| format!("failed to persist seed flag: {e}"))?;
    }

    tx.commit()
        .map_err(|e| format!("failed to commit schema transaction: {e}"))?;

    Ok(())
}
