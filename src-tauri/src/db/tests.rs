use serde_json::Value;
use ulid::Ulid;

use crate::db::schema::{META_APP_SETTINGS_JSON, META_ONBOARDING_PENDING};
use crate::db::{
    CreateGroupInput, CreateNoteInput, ListNotesQuery, NoteRepository, PetMicroEventDto,
    StickyWindowDto, UpdateNoteInput, UpdateSettingsInput,
};
use crate::sync::{NoopSyncProvider, SyncProvider};

#[test]
fn init_schema_sets_wal_device_id_and_seeds_default_groups_once() {
    let temp_dir = std::env::temp_dir().join(format!("zmemo_test_{}", Ulid::new()));
    let db_path = temp_dir.join("zmemo.db");

    {
        let repo = NoteRepository::open(&db_path).expect("open temp sqlite db");
        assert_eq!(
            repo.query_journal_mode().expect("journal mode").to_lowercase(),
            "wal"
        );
        // PRAGMA synchronous = NORMAL (1) pairs with WAL for crash safety + low SSD wear
        assert_eq!(repo.query_synchronous_mode().expect("synchronous mode"), 1);

        let device_id = repo.get_device_id().expect("device id");
        assert!(Ulid::from_string(&device_id).is_ok(), "device_id must be valid ULID");

        let groups = repo.list_groups().expect("list default groups");
        assert_eq!(groups.len(), 3);
        assert_eq!(groups[0].name, "工作");
        assert_eq!(groups[0].color, "#5AC8FA");
        assert_eq!(groups[1].name, "生活");
        assert_eq!(groups[1].color, "#FF7A90");
        assert_eq!(groups[2].name, "灵感");
        assert_eq!(groups[2].color, "#FFCC00");

        // Delete one default group, then reopen DB to ensure it is NOT re-seeded
        repo.delete_group(&groups[2].id).expect("soft delete group");
    }

    {
        let repo = NoteRepository::open(&db_path).expect("reopen temp sqlite db");
        let groups = repo.list_groups().expect("list groups after reopen");
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].name, "工作");
        assert_eq!(groups[1].name, "生活");
    }

    let _ = std::fs::remove_dir_all(&temp_dir);
}

#[test]
fn note_crud_ulid_soft_delete_restore_and_version_tracking() {
    let repo = NoteRepository::open_in_memory().expect("in-memory repo");
    let groups = repo.list_groups().expect("groups");
    let work_group_id = groups[0].id.clone();

    let created = repo
        .create_note(CreateNoteInput {
            title: "完成 ZMemo 原生底座".to_string(),
            content: Some("SQLite WAL + 磁吸抽屉".to_string()),
            group_id: Some(work_group_id.clone()),
            remind_at: Some(1_900_000_000_000),
            remind_repeat: None,
            is_private: None,
        })
        .expect("create note");

    assert!(Ulid::from_string(&created.id).is_ok(), "note id must be valid ULID");
    assert_eq!(created.version, 1);
    assert_eq!(created.sync_status, "pending");
    assert_eq!(created.group_id.as_deref(), Some(work_group_id.as_str()));
    assert!(!created.is_done);
    assert_eq!(created.done_at, None);

    // Update title, pin, clear group & clear remind
    let updated = repo
        .update_note(UpdateNoteInput {
            id: created.id.clone(),
            title: Some("完成 ZMemo Rust Core".to_string()),
            content: Some("包含单元测试".to_string()),
            group_id: None,
            clear_group: Some(true),
            is_pinned: Some(true),
            remind_at: None,
            clear_remind: Some(true),
            ..Default::default()
        })
        .expect("update note");

    assert_eq!(updated.version, 2);
    assert_eq!(updated.sync_status, "pending");
    assert_eq!(updated.title, "完成 ZMemo Rust Core");
    assert_eq!(updated.group_id, None);
    assert_eq!(updated.remind_at, None);
    assert!(updated.is_pinned);

    // Toggle done on -> off
    let done_note = repo.toggle_note_done(&created.id).expect("toggle done on");
    assert!(done_note.is_done);
    assert!(done_note.done_at.is_some());
    assert_eq!(done_note.version, 3);

    let undone_note = repo.toggle_note_done(&created.id).expect("toggle done off");
    assert!(!undone_note.is_done);
    assert_eq!(undone_note.done_at, None);
    assert_eq!(undone_note.version, 4);

    // Soft delete hides note from list_notes and sets deleted_at tombstone
    repo.delete_note(&created.id).expect("soft delete");
    assert!(repo
        .get_note_deleted_at(&created.id)
        .expect("deleted_at")
        .is_some());
    assert!(repo
        .list_notes(ListNotesQuery::default())
        .expect("list after delete")
        .is_empty());

    // Restore clears deleted_at and increments version
    let restored = repo.restore_note(&created.id).expect("restore note");
    assert_eq!(restored.id, created.id);
    assert_eq!(restored.version, 6);
    assert_eq!(restored.sync_status, "pending");
    assert_eq!(
        repo.get_note_deleted_at(&created.id)
            .expect("deleted_at after restore"),
        None
    );

    // Search query finds note
    let found = repo
        .list_notes(ListNotesQuery {
            search: Some("rust core".to_string()),
            ..Default::default()
        })
        .expect("search notes");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].id, created.id);
}

#[test]
fn deleting_group_detaches_notes_to_inbox() {
    let repo = NoteRepository::open_in_memory().expect("in-memory repo");
    let custom = repo
        .create_group(CreateGroupInput {
            name: "临时分组".to_string(),
            color: "#34C759".to_string(),
        })
        .expect("create group");

    let note = repo
        .create_note(CreateNoteInput {
            title: "分组内备忘".to_string(),
            content: None,
            group_id: Some(custom.id.clone()),
            remind_at: None,
            remind_repeat: None,
            is_private: None,
        })
        .expect("create note");

    repo.delete_group(&custom.id).expect("delete group");
    let reloaded = repo.get_note(&note.id).expect("get note").expect("note exists");
    assert_eq!(reloaded.group_id, None);
    assert_eq!(reloaded.version, 2);
}

#[test]
fn auto_archive_only_archives_done_notes_older_than_threshold() {
    let repo = NoteRepository::open_in_memory().expect("in-memory repo");

    let old_done = repo
        .create_note(CreateNoteInput {
            title: "昨天已完成".to_string(),
            content: None,
            group_id: None,
            remind_at: None,
            remind_repeat: None,
            is_private: None,
        })
        .expect("create old_done");
    let recent_done = repo
        .create_note(CreateNoteInput {
            title: "刚完成".to_string(),
            content: None,
            group_id: None,
            remind_at: None,
            remind_repeat: None,
            is_private: None,
        })
        .expect("create recent_done");
    let still_open = repo
        .create_note(CreateNoteInput {
            title: "未完成".to_string(),
            content: None,
            group_id: None,
            remind_at: None,
            remind_repeat: None,
            is_private: None,
        })
        .expect("create still_open");

    let now: i64 = 1_800_000_000_000;
    let hour_ms: i64 = 3_600_000;

    // Done 25 hours ago -> should archive with 24h threshold
    repo.toggle_note_done_at(&old_done.id, now - 25 * hour_ms)
        .expect("mark old done");
    // Done 6 hours ago -> should stay unarchived
    repo.toggle_note_done_at(&recent_done.id, now - 6 * hour_ms)
        .expect("mark recent done");

    // Disabled (0 hours) archives nothing
    assert_eq!(repo.run_auto_archive_at(now, 0).expect("disabled"), 0);

    // Run with 24-hour threshold
    let archived_count = repo.run_auto_archive_at(now, 24).expect("auto archive");
    assert_eq!(archived_count, 1);

    let active_notes = repo
        .list_notes(ListNotesQuery::default())
        .expect("list active notes");
    assert_eq!(active_notes.len(), 2);
    assert!(active_notes.iter().any(|n| n.id == recent_done.id));
    assert!(active_notes.iter().any(|n| n.id == still_open.id));

    let archived = repo
        .get_note(&old_done.id)
        .expect("get old_done")
        .expect("exists");
    assert!(archived.is_archived);
}

#[test]
fn menubar_pin_is_strictly_exclusive_and_clears_on_unpin_or_archive() {
    let repo = NoteRepository::open_in_memory().expect("in-memory repo");
    let n1 = repo
        .create_note(CreateNoteInput {
            title: "第一条重点".to_string(),
            content: None,
            group_id: None,
            remind_at: None,
            remind_repeat: None,
            is_private: None,
        })
        .expect("create n1");
    let n2 = repo
        .create_note(CreateNoteInput {
            title: "第二条重点".to_string(),
            content: None,
            group_id: None,
            remind_at: None,
            remind_repeat: None,
            is_private: None,
        })
        .expect("create n2");

    repo.pin_note_to_menubar(Some(&n1.id)).expect("pin n1");
    assert!(repo.get_note(&n1.id).unwrap().unwrap().is_menubar_pinned);
    assert!(!repo.get_note(&n2.id).unwrap().unwrap().is_menubar_pinned);

    let badge1 = repo.get_tray_badge_info().expect("badge 1");
    assert_eq!(badge1.pinned_title.as_deref(), Some("第一条重点"));
    assert_eq!(badge1.active_undone_count, 2);

    // Pinning n2 automatically unpins n1
    repo.pin_note_to_menubar(Some(&n2.id)).expect("pin n2");
    assert!(!repo.get_note(&n1.id).unwrap().unwrap().is_menubar_pinned);
    assert!(repo.get_note(&n2.id).unwrap().unwrap().is_menubar_pinned);

    // Archiving n2 clears its menubar pin
    repo.set_note_archived(&n2.id, true).expect("archive n2");
    assert!(!repo.get_note(&n2.id).unwrap().unwrap().is_menubar_pinned);

    // Re-pin n1 then explicitly clear with None
    repo.pin_note_to_menubar(Some(&n1.id)).expect("pin n1 again");
    repo.pin_note_to_menubar(None).expect("clear pin");
    let badge_cleared = repo.get_tray_badge_info().expect("badge cleared");
    assert_eq!(badge_cleared.pinned_title, None);
    assert_eq!(badge_cleared.active_undone_count, 1);
}

#[test]
fn markdown_and_json_export_formats_are_valid() {
    let repo = NoteRepository::open_in_memory().expect("in-memory repo");
    let groups = repo.list_groups().expect("groups");
    let work_id = groups[0].id.clone();

    let n1 = repo
        .create_note(CreateNoteInput {
            title: "提交发版清单".to_string(),
            content: Some("检查 macOS 12 兼容".to_string()),
            group_id: Some(work_id),
            remind_at: None,
            remind_repeat: None,
            is_private: None,
        })
        .expect("create n1");
    repo.update_note(UpdateNoteInput {
        id: n1.id.clone(),
        is_pinned: Some(true),
        ..Default::default()
    })
    .expect("pin n1");

    let n2 = repo
        .create_note(CreateNoteInput {
            title: "买咖啡豆".to_string(),
            content: None,
            group_id: None,
            remind_at: None,
            remind_repeat: None,
            is_private: None,
        })
        .expect("create n2");
    repo.toggle_note_done(&n2.id).expect("done n2");
    repo.set_note_archived(&n2.id, true).expect("archive n2");

    let md = repo.export_notes("markdown").expect("markdown export");
    assert!(md.contains("# ZMemo 导出"));
    assert!(md.contains("## 工作 (#5AC8FA)"));
    assert!(md.contains("- [ ] **提交发版清单** 📌"));
    assert!(md.contains("  检查 macOS 12 兼容"));
    assert!(md.contains("## 已归档"));
    assert!(md.contains("- [x] **买咖啡豆**"));

    let json_raw = repo.export_notes("json").expect("json export");
    let parsed: Value = serde_json::from_str(&json_raw).expect("valid json");
    assert_eq!(parsed["groups"].as_array().unwrap().len(), 3);
    assert_eq!(parsed["notes"].as_array().unwrap().len(), 2);
    // Verify camelCase DTO serialization contract
    assert!(parsed["notes"][0].get("isDone").is_some());
    assert!(parsed["notes"][0].get("isMenubarPinned").is_some());
    assert!(parsed["notes"][0].get("syncStatus").is_some());

    assert!(repo.export_notes("xml").is_err());
}

#[test]
fn settings_persistence_partial_updates_and_sync_status() {
    let repo = NoteRepository::open_in_memory().expect("in-memory repo");
    let defaults = repo.get_settings().expect("default settings");
    assert_eq!(defaults.skin_id, "auto");
    assert_eq!(defaults.dock_side, "right");
    assert_eq!(defaults.hover_expand_delay_ms, 180);
    assert_eq!(defaults.leave_collapse_delay_ms, 450);
    assert_eq!(defaults.auto_archive_done_hours, 24);
    assert_eq!(defaults.global_shortcut, "Alt+`");

    // Partial update via JSON deserialization matching Tauri frontend payload
    let patch: UpdateSettingsInput = serde_json::from_str(
        r#"{
            "skinId": "creamy-puppy",
            "soundEnabled": true,
            "customStickerDataUrl": "data:image/png;base64,AAA",
            "customStickerLabel": "奶油小狗"
        }"#,
    )
    .expect("deserialize partial settings");

    let updated = repo.update_settings(patch).expect("update settings");
    assert_eq!(updated.skin_id, "creamy-puppy");
    assert!(updated.sound_enabled);
    assert_eq!(
        updated.custom_sticker_data_url.as_deref(),
        Some("data:image/png;base64,AAA")
    );
    assert_eq!(updated.custom_sticker_label.as_deref(), Some("奶油小狗"));

    // Explicit null clears customStickerDataUrl while omitted customStickerLabel stays intact
    let clear_patch: UpdateSettingsInput =
        serde_json::from_str(r#"{"customStickerDataUrl": null}"#).expect("deserialize clear");
    let cleared = repo.update_settings(clear_patch).expect("clear sticker");
    assert_eq!(cleared.custom_sticker_data_url, None);
    assert_eq!(cleared.custom_sticker_label.as_deref(), Some("奶油小狗"));

    // Invalid skin rejected
    assert!(repo
        .update_settings(UpdateSettingsInput {
            skin_id: Some("unknown-theme".to_string()),
            ..Default::default()
        })
        .is_err());

    // Sync seam status check
    let provider = NoopSyncProvider;
    let status = provider.status(&repo).expect("sync status");
    assert!(!status.enabled);
    assert_eq!(status.provider, "noop");
    assert!(Ulid::from_string(&status.device_id).is_ok());
    assert_eq!(status.pending_count, 3); // 3 seeded default groups
    assert_eq!(status.last_sync_cursor, None);
}

#[test]
fn sticky_window_persistence_lifecycle() {
    let repo = NoteRepository::open_in_memory().expect("in-memory repo");
    let id = Ulid::new().to_string();
    let sticky = StickyWindowDto {
        id: id.clone(),
        target_type: "note".to_string(),
        target_id: Ulid::new().to_string(),
        skin_id: Some("cloud-cat".to_string()),
        x: 200.0,
        y: 150.0,
        width: 280.0,
        height: 300.0,
        always_on_top: true,
        click_through: false,
        is_open: true,
        bound_app_id: None,
        bound_app_name: None,
    };

    repo.upsert_sticky_window(&sticky).expect("upsert sticky");
    let found = repo
        .find_sticky_by_target("note", &sticky.target_id)
        .expect("find target")
        .expect("exists");
    assert_eq!(found.id, id);

    repo.update_sticky_bounds(&id, 320.0, 240.0, 310.0, 340.0)
        .expect("update bounds");
    let skin_updated = repo.set_sticky_skin(&id, None).expect("clear sticky skin");
    assert_eq!(skin_updated.skin_id, None);
    assert_eq!(skin_updated.x, 320.0);
    assert_eq!(skin_updated.width, 310.0);

    let unpinned = repo
        .set_sticky_always_on_top(&id, false)
        .expect("set always on top false");
    assert!(!unpinned.always_on_top);

    repo.set_sticky_open(&id, false).expect("mark closed");
    assert!(repo.list_open_sticky_windows().expect("open list").is_empty());
    assert_eq!(repo.list_sticky_windows().expect("all list").len(), 1);
}

#[test]
fn onboarding_and_pet_settings_fresh_install_and_legacy_compat() {
    // 1. Fresh DB without settings record -> onboarding_done=false, pet defaults intact
    let fresh = NoteRepository::open_in_memory().expect("fresh in-memory repo");
    assert_eq!(
        fresh
            .get_meta(META_ONBOARDING_PENDING)
            .expect("read onboarding_pending")
            .as_deref(),
        Some("1")
    );
    let fresh_settings = fresh.get_settings().expect("fresh settings");
    assert!(!fresh_settings.onboarding_done);
    assert_eq!(fresh_settings.pet_id, "auto");
    assert!(fresh_settings.pet_interactive);

    // 2. Completing onboarding persists onboarding_done=true and clears onboarding_pending
    let completed = fresh
        .update_settings(UpdateSettingsInput {
            onboarding_done: Some(true),
            pet_id: Some("puppy".to_string()),
            pet_interactive: Some(false),
            ..Default::default()
        })
        .expect("complete onboarding");
    assert!(completed.onboarding_done);
    assert_eq!(completed.pet_id, "puppy");
    assert!(!completed.pet_interactive);
    assert_eq!(
        fresh
            .get_meta(META_ONBOARDING_PENDING)
            .expect("pending cleared"),
        None
    );
    let reloaded = fresh.get_settings().expect("reload after complete");
    assert!(reloaded.onboarding_done);
    assert_eq!(reloaded.pet_id, "puppy");
    assert!(!reloaded.pet_interactive);

    // Invalid pet_id rejected on write
    assert!(fresh
        .update_settings(UpdateSettingsInput {
            pet_id: Some("dragon".to_string()),
            ..Default::default()
        })
        .is_err());

    // 3. Simulated legacy DB (initial_seed_done exists, no onboarding_pending, no settings JSON) -> true
    let temp_dir = std::env::temp_dir().join(format!("zmemo_legacy_{}", Ulid::new()));
    let db_path = temp_dir.join("zmemo.db");
    {
        let repo = NoteRepository::open(&db_path).expect("open temp db");
        repo.delete_meta(META_ONBOARDING_PENDING)
            .expect("simulate legacy db without onboarding_pending");
    }
    {
        // Reopening existing legacy DB must NOT re-insert onboarding_pending
        let legacy = NoteRepository::open(&db_path).expect("reopen legacy db");
        assert_eq!(
            legacy.get_meta(META_ONBOARDING_PENDING).expect("meta"),
            None
        );
        let legacy_settings = legacy.get_settings().expect("legacy settings");
        assert!(legacy_settings.onboarding_done);
        assert_eq!(legacy_settings.pet_id, "auto");
        assert!(legacy_settings.pet_interactive);
    }
    let _ = std::fs::remove_dir_all(&temp_dir);

    // 4. Legacy settings JSON missing onboardingDone/petId/petInteractive -> defaults (true / auto / true)
    let legacy_json_repo = NoteRepository::open_in_memory().expect("legacy json repo");
    legacy_json_repo
        .set_meta(
            META_APP_SETTINGS_JSON,
            r#"{"skinId":"craft-paper","dockSide":"left","soundEnabled":true}"#,
        )
        .expect("seed legacy json");
    let parsed_legacy = legacy_json_repo
        .get_settings()
        .expect("read legacy json settings");
    assert!(parsed_legacy.onboarding_done);
    assert_eq!(parsed_legacy.skin_id, "craft-paper");
    assert_eq!(parsed_legacy.pet_id, "auto");
    assert!(parsed_legacy.pet_interactive);

    // 5. Invalid petId in persisted JSON falls back to 'auto' on read
    legacy_json_repo
        .set_meta(
            META_APP_SETTINGS_JSON,
            r#"{"onboardingDone":true,"petId":"unknown-pet","petInteractive":false}"#,
        )
        .expect("seed invalid petId json");
    let fallback_pet = legacy_json_repo
        .get_settings()
        .expect("read invalid petId settings");
    assert_eq!(fallback_pet.pet_id, "auto");
    assert!(!fallback_pet.pet_interactive);
    assert_eq!(fallback_pet.pet_mode, "in-window");
}

#[test]
fn pet_mode_setting_persistence_validation_and_legacy_fallback() {
    let repo = NoteRepository::open_in_memory().expect("in-memory repo");
    let defaults = repo.get_settings().expect("defaults");
    assert_eq!(defaults.pet_mode, "in-window");

    // Toggle to desktop mode via camelCase JSON matching Tauri frontend payload
    let to_desktop: UpdateSettingsInput =
        serde_json::from_str(r#"{"petMode": "desktop"}"#).expect("deserialize petMode");
    let updated = repo
        .update_settings(to_desktop)
        .expect("update pet_mode to desktop");
    assert_eq!(updated.pet_mode, "desktop");
    assert_eq!(repo.get_settings().expect("reload").pet_mode, "desktop");

    // Toggle back to in-window mode
    let back = repo
        .update_settings(UpdateSettingsInput {
            pet_mode: Some("in-window".to_string()),
            ..Default::default()
        })
        .expect("update pet_mode back");
    assert_eq!(back.pet_mode, "in-window");

    // Invalid petMode rejected on write
    assert!(repo
        .update_settings(UpdateSettingsInput {
            pet_mode: Some("floating-3d".to_string()),
            ..Default::default()
        })
        .is_err());

    // Invalid persisted petMode gracefully falls back to in-window on read
    repo.set_meta(META_APP_SETTINGS_JSON, r#"{"petMode": "invalid-mode"}"#)
        .expect("seed invalid petMode");
    assert_eq!(repo.get_settings().expect("fallback").pet_mode, "in-window");
}

#[test]
fn legacy_v1_sticky_windows_table_upgrades_losslessly_for_list_and_compose() {
    let temp_dir = std::env::temp_dir().join(format!("zmemo_v1_sticky_{}", Ulid::new()));
    let db_path = temp_dir.join("zmemo.db");
    std::fs::create_dir_all(&temp_dir).expect("create temp dir");

    let existing_id = Ulid::new().to_string();
    let existing_note_id = Ulid::new().to_string();
    {
        let conn = rusqlite::Connection::open(&db_path).expect("create legacy v1 sqlite");
        conn.execute_batch(
            "
            CREATE TABLE sticky_windows (
                id TEXT PRIMARY KEY,
                target_type TEXT NOT NULL CHECK (target_type IN ('note', 'group')),
                target_id TEXT NOT NULL,
                skin_id TEXT,
                x REAL NOT NULL,
                y REAL NOT NULL,
                width REAL NOT NULL,
                height REAL NOT NULL,
                always_on_top INTEGER NOT NULL DEFAULT 1,
                is_open INTEGER NOT NULL DEFAULT 1,
                updated_at INTEGER NOT NULL
            );
            ",
        )
        .expect("create v1 sticky_windows");
        conn.execute(
            "INSERT INTO sticky_windows
                (id, target_type, target_id, skin_id, x, y, width, height, always_on_top, is_open, updated_at)
             VALUES (?1, 'note', ?2, NULL, 120.0, 140.0, 280.0, 300.0, 1, 1, 1000)",
            rusqlite::params![existing_id, existing_note_id],
        )
        .expect("insert v1 note sticky");
    }

    // Opening with V2 NoteRepository seamlessly widens CHECK constraint and keeps existing row
    let repo = NoteRepository::open(&db_path).expect("open upgraded db");
    let preserved = repo
        .get_sticky_window(&existing_id)
        .expect("query preserved")
        .expect("existing row preserved");
    assert_eq!(preserved.target_type, "note");
    assert_eq!(preserved.target_id, existing_note_id);

    // Now 'list' and 'compose' stickies persist without constraint errors
    let list_sticky = StickyWindowDto {
        id: Ulid::new().to_string(),
        target_type: "list".to_string(),
        target_id: "all".to_string(),
        skin_id: None,
        x: 200.0,
        y: 160.0,
        width: 300.0,
        height: 380.0,
        always_on_top: true,
        click_through: false,
        is_open: true,
        bound_app_id: None,
        bound_app_name: None,
    };
    let compose_sticky = StickyWindowDto {
        id: Ulid::new().to_string(),
        target_type: "compose".to_string(),
        target_id: "quick".to_string(),
        skin_id: Some("aurora-glass".to_string()),
        x: 320.0,
        y: 200.0,
        width: 336.0,
        height: 112.0,
        always_on_top: true,
        click_through: false,
        is_open: true,
        bound_app_id: None,
        bound_app_name: None,
    };
    repo.upsert_sticky_window(&list_sticky)
        .expect("upsert list sticky");
    repo.upsert_sticky_window(&compose_sticky)
        .expect("upsert compose sticky");

    assert_eq!(repo.list_sticky_windows().expect("all stickies").len(), 3);
    assert!(repo
        .find_sticky_by_target("compose", "quick")
        .expect("find compose")
        .is_some());

    let _ = std::fs::remove_dir_all(&temp_dir);
}

#[test]
fn v2_event_payloads_serialize_in_exact_contract_camel_case() {
    use crate::db::{
        DesktopPetStateDto, DockProximityPayload, NativeHoverPayload, PetSignalPayload,
    };

    let hover = serde_json::to_value(NativeHoverPayload {
        inside: true,
        local_y: Some(42.5),
        window_height: Some(136.0),
    })
    .unwrap();
    assert_eq!(hover["inside"], true);
    assert_eq!(hover["localY"], 42.5);
    assert_eq!(hover["windowHeight"], 136.0);

    let hover_exit = serde_json::to_value(NativeHoverPayload {
        inside: false,
        local_y: None,
        window_height: None,
    })
    .unwrap();
    assert!(hover_exit["localY"].is_null());
    assert!(hover_exit["windowHeight"].is_null());

    let prox = serde_json::to_value(DockProximityPayload {
        side: "left".to_string(),
        strength: 0.5,
        snapped: false,
    })
    .unwrap();
    assert_eq!(prox["side"], "left");
    assert_eq!(prox["strength"], 0.5);
    assert_eq!(prox["snapped"], false);

    let pet = serde_json::to_value(DesktopPetStateDto {
        x: 100.0,
        y: 200.0,
        move_speed: 0.0,
        facing: "right".to_string(),
        surface: "window-top".to_string(),
        pose: "sit".to_string(),
        anim: "land".to_string(),
        chasing_cursor: false,
        sleeping: false,
        bubble_text: None,
        ball_active: false,
        ball_x: 78.0,
        ball_y: 120.0,
        mood: "cozy".to_string(),
        affection: 36,
        bubble_kind: "chat".to_string(),
        anchored_zmemo_type: Some("compose".to_string()),
        sprite_width: 68.0,
        window_size: 156.0,
        drag_tilt_deg: 0.0,
        landing_impact: 0.0,
        typing_pace: "normal".to_string(),
        bowl_state: "waiting".to_string(),
        companion_days: 7,
        focus_mode: "normal".to_string(),
        pending_boxes: 2,
        pomodoro_active: true,
        pomodoro_ends_at_ms: 1_700_000_000_000,
        pomodoro_note_id: Some("n1".to_string()),
        pomodoro_note_title: Some("写周报".to_string()),
        active_props: vec!["prop-coffee-mug".to_string()],
        expedition_active: true,
        hook_state: Some("coding".to_string()),
        hook_summary: Some("[后端服务] 编写代码中".to_string()),
        active_micro_event: Some(PetMicroEventDto {
            id: "coin-1".to_string(),
            kind: "coin".to_string(),
            title: "闪光小鱼干".to_string(),
            bubble_text: "发现小鱼干".to_string(),
            coin_reward: 12,
        }),
        active_toy: None,
        scene_badge: None,
        skit_prop: None,
        bubble_placement: "top".to_string(),
        visible_top_in_stage: 0.0,
        bubble_wing_left: 0.0,
        bubble_wing_right: 0.0,
        bubble_wing_bottom: 0.0,
        native_toy_active: false,
        toy_world_x: None,
        toy_world_y: None,
    })
    .unwrap();
    assert_eq!(pet["focusMode"], "normal");
    assert_eq!(pet["pendingBoxes"], 2);
    assert_eq!(pet["pomodoroActive"], true);
    assert_eq!(pet["pomodoroEndsAtMs"], 1_700_000_000_000_i64);
    assert_eq!(pet["pomodoroNoteId"], "n1");
    assert_eq!(pet["pomodoroNoteTitle"], "写周报");
    assert_eq!(pet["activeProps"][0], "prop-coffee-mug");
    assert_eq!(pet["expeditionActive"], true);
    assert_eq!(pet["hookState"], "coding");
    assert_eq!(pet["hookSummary"], "[后端服务] 编写代码中");
    assert_eq!(pet["activeMicroEvent"]["id"], "coin-1");
    assert_eq!(pet["activeMicroEvent"]["kind"], "coin");
    assert_eq!(pet["activeMicroEvent"]["bubbleText"], "发现小鱼干");
    assert_eq!(pet["activeMicroEvent"]["coinReward"], 12);
    assert_eq!(pet["chasingCursor"], false);
    assert_eq!(pet["moveSpeed"], 0.0);
    assert!(pet["bubbleText"].is_null());
    assert_eq!(pet["ballActive"], false);
    assert_eq!(pet["ballX"], 78.0);
    assert_eq!(pet["ballY"], 120.0);
    assert_eq!(pet["mood"], "cozy");
    assert_eq!(pet["affection"], 36);
    assert_eq!(pet["bubbleKind"], "chat");
    assert_eq!(pet["anchoredZmemoType"], "compose");
    assert_eq!(pet["spriteWidth"], 68.0);
    assert_eq!(pet["windowSize"], 156.0);
    assert_eq!(pet["dragTiltDeg"], 0.0);
    assert_eq!(pet["landingImpact"], 0.0);
    assert_eq!(pet["typingPace"], "normal");
    assert_eq!(pet["bowlState"], "waiting");
    assert_eq!(pet["companionDays"], 7);

    let sig = serde_json::to_value(PetSignalPayload {
        signal: "overdue".to_string(),
        count: Some(3),
        message: None,
    })
    .unwrap();
    assert_eq!(sig["signal"], "overdue");
    assert_eq!(sig["count"], 3);
    assert!(sig.get("message").is_none());

    let sig_msg = serde_json::to_value(PetSignalPayload {
        signal: "reminder-soon".to_string(),
        count: Some(1),
        message: Some("还有 5 分钟要「写周报」啦，先准备一下～".to_string()),
    })
    .unwrap();
    assert_eq!(sig_msg["signal"], "reminder-soon");
    assert_eq!(
        sig_msg["message"],
        "还有 5 分钟要「写周报」啦，先准备一下～"
    );

    // DrawerStateDto includes `docked` in camelCase and defaults to true when missing
    let drawer_json = serde_json::to_value(crate::db::DrawerStateDto {
        collapsed: false,
        pinned: false,
        docked: false,
        dock_side: "right".to_string(),
        sleeping: false,
    })
    .unwrap();
    assert_eq!(drawer_json["docked"], false);
    let legacy_drawer: crate::db::DrawerStateDto = serde_json::from_str(
        r#"{"collapsed":false,"pinned":false,"dockSide":"left","sleeping":false}"#,
    )
    .expect("deserialize legacy drawer without docked");
    assert!(legacy_drawer.docked);
}

#[test]
fn pet_mischief_enabled_and_affection_persistence_work_and_clamp() {
    use crate::db::schema::META_PET_AFFECTION_SCORE;

    let repo = NoteRepository::open_in_memory().expect("in-memory repo");

    // Defaults: pet_mischief_enabled = true, pet_affection_score = 20
    let defaults = repo.get_settings().expect("default settings");
    assert!(defaults.pet_mischief_enabled);
    assert_eq!(repo.get_pet_affection(), 20);

    // Partial JSON update disables mischief
    let patch: UpdateSettingsInput =
        serde_json::from_str(r#"{"petMischiefEnabled": false}"#).expect("deserialize mischief");
    let updated = repo.update_settings(patch).expect("update mischief");
    assert!(!updated.pet_mischief_enabled);
    assert!(!repo.get_settings().expect("reload").pet_mischief_enabled);

    // Legacy settings JSON missing petMischiefEnabled defaults to true
    repo.set_meta(META_APP_SETTINGS_JSON, r#"{"skinId":"aurora-glass"}"#)
        .expect("seed legacy json");
    assert!(repo.get_settings().expect("legacy default").pet_mischief_enabled);

    // Affection persists in sync_meta under 'pet_affection_score' and clamps 0..=100
    assert_eq!(repo.set_pet_affection(64).expect("set 64"), 64);
    assert_eq!(repo.get_pet_affection(), 64);
    assert_eq!(
        repo.get_meta(META_PET_AFFECTION_SCORE)
            .expect("read meta")
            .as_deref(),
        Some("64")
    );

    assert_eq!(repo.set_pet_affection(-25).expect("clamp low"), 0);
    assert_eq!(repo.get_pet_affection(), 0);

    assert_eq!(repo.set_pet_affection(240).expect("clamp high"), 100);
    assert_eq!(repo.get_pet_affection(), 100);

    // Corrupted meta value falls back to 20 safely
    repo.set_meta(META_PET_AFFECTION_SCORE, "not-a-number")
        .expect("seed corrupt");
    assert_eq!(repo.get_pet_affection(), 20);
}

#[test]
fn rich_text_html_exports_clean_markdown_while_json_preserves_raw_html() {
    use crate::db::repository::html_to_markdown;

    // 1. Plain text without HTML tags passes through cleanly
    assert_eq!(html_to_markdown("检查 macOS 12 兼容"), "检查 macOS 12 兼容");
    assert_eq!(html_to_markdown("1 < 2 && 3 > 2\n第二行"), "1 < 2 && 3 > 2\n第二行");

    // 2. Full rich-text formatting conversion
    let rich_html = concat!(
        "<p><b>加粗</b> <strong>强强调</strong> <i>斜体</i> <em>强调</em> ",
        "<s>删除</s> <del>划线</del> <code>let x = 1;</code></p>",
        "<div><span style=\"color:#e11d48;font-size:15px\">彩色</span> ",
        "<mark style=\"background-color:#fef08a\">高亮</mark> <u>下划线</u></div>",
        "<blockquote>引用一<br>引用二</blockquote>",
        "<ul><li>苹果 &amp; 香蕉</li><li>A &lt; B &gt; C &quot;ok&quot; &#39;hi&#39;&nbsp;!</li></ul>",
        "<ol><li>第一步</li><li>第二步</li></ol>"
    );
    let md_body = html_to_markdown(rich_html);
    assert!(md_body.contains("**加粗** **强强调** *斜体* *强调* ~~删除~~ ~~划线~~ `let x = 1;`"));
    assert!(md_body.contains("彩色 高亮 下划线"));
    assert!(md_body.contains("> 引用一\n> 引用二"));
    assert!(md_body.contains("- 苹果 & 香蕉"));
    assert!(md_body.contains("- A < B > C \"ok\" 'hi' !"));
    assert!(md_body.contains("1. 第一步\n2. 第二步"));
    assert!(!md_body.contains("<span"));
    assert!(!md_body.contains("<mark"));
    assert!(!md_body.contains("<u>"));

    // 3. End-to-end export_notes: Markdown converts rich HTML, JSON keeps raw HTML verbatim
    let repo = NoteRepository::open_in_memory().expect("in-memory repo");
    repo.create_note(CreateNoteInput {
        title: "富文本便签".to_string(),
        content: Some(rich_html.to_string()),
        group_id: None,
        remind_at: None,
            remind_repeat: None,
        is_private: None,
    })
    .expect("create rich note");

    let exported_md = repo.export_notes("markdown").expect("markdown export");
    assert!(exported_md.contains("- [ ] **富文本便签**"));
    assert!(exported_md.contains("  **加粗** **强强调**"));
    assert!(exported_md.contains("  > 引用一"));
    assert!(exported_md.contains("  1. 第一步"));
    assert!(!exported_md.contains("<strong>"));

    let exported_json = repo.export_notes("json").expect("json export");
    let parsed: Value = serde_json::from_str(&exported_json).expect("valid json");
    assert_eq!(parsed["notes"][0]["content"].as_str(), Some(rich_html));
}

#[test]
fn auto_check_updates_setting_defaults_true_and_persists() {
    let repo = NoteRepository::open_in_memory().expect("in-memory repo");
    let defaults = repo.get_settings().expect("defaults");
    assert!(defaults.auto_check_updates);
    assert_eq!(defaults.update_check_interval_minutes, 10);
    assert!(!defaults.auto_install_updates);
    assert!(!defaults.launch_at_login);

    let patch: UpdateSettingsInput = serde_json::from_str(
        r#"{"autoCheckUpdates": false, "updateCheckIntervalMinutes": 30, "autoInstallUpdates": true, "launchAtLogin": true}"#,
    )
    .expect("deserialize");
    let updated = repo.update_settings(patch).expect("update updater settings");
    assert!(!updated.auto_check_updates);
    assert_eq!(updated.update_check_interval_minutes, 30);
    assert!(updated.auto_install_updates);
    assert!(updated.launch_at_login);
    let reloaded = repo.get_settings().expect("reload");
    assert!(!reloaded.auto_check_updates);
    assert_eq!(reloaded.update_check_interval_minutes, 30);
    assert!(reloaded.auto_install_updates);
    assert!(reloaded.launch_at_login);

    // Interval clamps safely to [5, 1440] and maps 0 -> default 10
    let clamped_low = repo
        .update_settings(UpdateSettingsInput {
            update_check_interval_minutes: Some(1),
            ..Default::default()
        })
        .expect("clamp low");
    assert_eq!(clamped_low.update_check_interval_minutes, 5);
    let clamped_zero = repo
        .update_settings(UpdateSettingsInput {
            update_check_interval_minutes: Some(0),
            ..Default::default()
        })
        .expect("clamp zero");
    assert_eq!(clamped_zero.update_check_interval_minutes, 10);
    let clamped_high = repo
        .update_settings(UpdateSettingsInput {
            update_check_interval_minutes: Some(99_999),
            ..Default::default()
        })
        .expect("clamp high");
    assert_eq!(clamped_high.update_check_interval_minutes, 1440);

    // Legacy settings JSON missing updater fields defaults safely
    repo.set_meta(META_APP_SETTINGS_JSON, r#"{"skinId":"macos-native"}"#)
        .expect("seed legacy");
    let legacy = repo.get_settings().expect("legacy fallback");
    assert!(legacy.auto_check_updates);
    assert_eq!(legacy.update_check_interval_minutes, 10);
    assert!(!legacy.auto_install_updates);
    assert_eq!(legacy.update_mirror_mode, "auto");
    assert_eq!(legacy.update_mirror_url, "");
    assert!(!legacy.launch_at_login);

    // Update mirror mode & custom URL normalization / validation
    let custom_ok = repo
        .update_settings(UpdateSettingsInput {
            update_mirror_mode: Some("custom".to_string()),
            update_mirror_url: Some("https://mirror.example.com/gh".to_string()),
            ..Default::default()
        })
        .expect("update custom mirror");
    assert_eq!(custom_ok.update_mirror_mode, "custom");
    assert_eq!(custom_ok.update_mirror_url, "https://mirror.example.com/gh/");
    let reloaded_mirror = repo.get_settings().expect("reload mirror");
    assert_eq!(reloaded_mirror.update_mirror_mode, "custom");
    assert_eq!(
        reloaded_mirror.update_mirror_url,
        "https://mirror.example.com/gh/"
    );

    assert!(repo
        .update_settings(UpdateSettingsInput {
            update_mirror_mode: Some("invalid-mode".to_string()),
            ..Default::default()
        })
        .is_err());
    assert!(repo
        .update_settings(UpdateSettingsInput {
            update_mirror_url: Some("http://insecure.example.com/".to_string()),
            ..Default::default()
        })
        .is_err());
    assert!(repo
        .update_settings(UpdateSettingsInput {
            update_mirror_url: Some("https://user:pass@mirror.example.com/".to_string()),
            ..Default::default()
        })
        .is_err());
    assert!(repo
        .update_settings(UpdateSettingsInput {
            update_mirror_url: Some("https://mirror.example.com/?token=1".to_string()),
            ..Default::default()
        })
        .is_err());
    let cleared = repo
        .update_settings(UpdateSettingsInput {
            update_mirror_mode: Some("direct".to_string()),
            update_mirror_url: Some("   ".to_string()),
            ..Default::default()
        })
        .expect("clear mirror");
    assert_eq!(cleared.update_mirror_mode, "direct");
    assert_eq!(cleared.update_mirror_url, "");
}

#[test]
fn pet_size_setting_defaults_persists_validates_and_resolves_auto_by_pet_id() {
    use crate::db::{
        auto_pet_width_for_id, is_valid_pet_id, resolve_pet_sprite_width, resolve_pet_window_size,
    };

    let repo = NoteRepository::open_in_memory().expect("in-memory repo");
    assert_eq!(repo.get_settings().expect("defaults").pet_size, "auto");

    for size in ["small", "medium", "large", "xlarge", "auto"] {
        let patch: UpdateSettingsInput =
            serde_json::from_str(&format!(r#"{{"petSize":"{size}"}}"#)).expect("deserialize");
        let updated = repo.update_settings(patch).expect("update petSize");
        assert_eq!(updated.pet_size, size);
        assert_eq!(repo.get_settings().expect("reload").pet_size, size);
    }

    // Invalid petSize rejected
    assert!(repo
        .update_settings(UpdateSettingsInput {
            pet_size: Some("giant".to_string()),
            ..Default::default()
        })
        .is_err());

    // Legacy settings JSON missing petSize defaults cleanly to "auto"
    repo.set_meta(
        META_APP_SETTINGS_JSON,
        r#"{"skinId":"cloud-cat","petId":"cat","petMode":"desktop"}"#,
    )
    .expect("seed legacy json");
    let legacy = repo.get_settings().expect("read legacy");
    assert_eq!(legacy.pet_size, "auto");
    assert_eq!(legacy.pet_id, "cat");
    assert_eq!(legacy.pet_mode, "desktop");

    // The photo pet is a first-class, persisted choice; unknown ids are still rejected
    assert!(is_valid_pet_id("xiaoman"));
    assert!(!is_valid_pet_id("dragon"));

    // Auto width resolver keeps existing pets at 68px and gives the photo pet `xiaoman` 140px
    assert_eq!(auto_pet_width_for_id("auto"), 68.0);
    assert_eq!(auto_pet_width_for_id("puppy"), 68.0);
    assert_eq!(auto_pet_width_for_id("cat"), 68.0);
    assert_eq!(auto_pet_width_for_id("pixel"), 68.0);
    assert_eq!(auto_pet_width_for_id("xiaoman"), 140.0);

    assert_eq!(resolve_pet_sprite_width("auto", "cat"), 68.0);
    assert_eq!(resolve_pet_sprite_width("auto", "xiaoman"), 140.0);
    assert_eq!(resolve_pet_sprite_width("small", "xiaoman"), 68.0);
    assert_eq!(resolve_pet_sprite_width("medium", "cat"), 100.0);
    assert_eq!(resolve_pet_sprite_width("large", "cat"), 140.0);
    assert_eq!(resolve_pet_sprite_width("xlarge", "cat"), 180.0);

    assert_eq!(resolve_pet_window_size(68.0), 180.0);
    assert_eq!(resolve_pet_window_size(100.0), 204.0);
    assert_eq!(resolve_pet_window_size(140.0), 244.0);
    assert_eq!(resolve_pet_window_size(180.0), 284.0);
}

#[test]
fn pet_opacity_settings_default_clamp_persist_and_fallback_for_legacy_json() {
    let repo = NoteRepository::open_in_memory().expect("in-memory repo");
    let defaults = repo.get_settings().expect("defaults");
    assert_eq!(defaults.pet_opacity, 100);
    assert_eq!(defaults.pet_ghost_opacity, 42);

    // Valid values persist across reload and deserialize from camelCase JSON
    let patch: UpdateSettingsInput =
        serde_json::from_str(r#"{"petOpacity":78,"petGhostOpacity":28}"#).expect("deserialize");
    let updated = repo.update_settings(patch).expect("update pet opacities");
    assert_eq!(updated.pet_opacity, 78);
    assert_eq!(updated.pet_ghost_opacity, 28);
    let reloaded = repo.get_settings().expect("reload");
    assert_eq!(reloaded.pet_opacity, 78);
    assert_eq!(reloaded.pet_ghost_opacity, 28);

    // Out-of-range inputs clamp cleanly to 10..=100
    let clamped_low = repo
        .update_settings(UpdateSettingsInput {
            pet_opacity: Some(0),
            pet_ghost_opacity: Some(-15),
            ..Default::default()
        })
        .expect("clamp low");
    assert_eq!(clamped_low.pet_opacity, 10);
    assert_eq!(clamped_low.pet_ghost_opacity, 10);

    let clamped_high = repo
        .update_settings(UpdateSettingsInput {
            pet_opacity: Some(180),
            pet_ghost_opacity: Some(120),
            ..Default::default()
        })
        .expect("clamp high");
    assert_eq!(clamped_high.pet_opacity, 100);
    assert_eq!(clamped_high.pet_ghost_opacity, 100);

    // Legacy settings JSON missing petOpacity / petGhostOpacity falls back to 100 / 42
    repo.set_meta(
        META_APP_SETTINGS_JSON,
        r#"{"skinId":"cloud-cat","petId":"xiaoman","petMode":"desktop","petFocusMode":"ghost"}"#,
    )
    .expect("seed legacy json");
    let legacy = repo.get_settings().expect("read legacy");
    assert_eq!(legacy.pet_opacity, 100);
    assert_eq!(legacy.pet_ghost_opacity, 42);
    assert_eq!(legacy.pet_focus_mode, "ghost");

    // Corrupted out-of-range stored values also normalize safely on read
    repo.set_meta(
        META_APP_SETTINGS_JSON,
        r#"{"petOpacity":3,"petGhostOpacity":250}"#,
    )
    .expect("seed out-of-range json");
    let normalized = repo.get_settings().expect("read normalized");
    assert_eq!(normalized.pet_opacity, 10);
    assert_eq!(normalized.pet_ghost_opacity, 100);
}

#[test]
fn restore_note_clears_group_if_referenced_group_was_deleted() {
    let repo = NoteRepository::open_in_memory().expect("in-memory repo");
    let group = repo
        .create_group(CreateGroupInput {
            name: "临时分组".to_string(),
            color: "#f59e0b".to_string(),
        })
        .expect("create group");

    let note = repo
        .create_note(CreateNoteInput {
            title: "待恢复的备忘".to_string(),
            content: None,
            group_id: Some(group.id.clone()),
            remind_at: None,
            remind_repeat: None,
            is_private: None,
        })
        .expect("create note");

    // Soft-delete note first, then delete the group, then undo/restore the note
    repo.delete_note(&note.id).expect("delete note");
    repo.delete_group(&group.id).expect("delete group");

    let restored = repo.restore_note(&note.id).expect("restore note");
    assert_eq!(
        restored.group_id, None,
        "restoring a note whose group was deleted must clear stale group_id"
    );

    // Restoring a note whose group is still active must preserve group_id
    let active_group = repo.list_groups().expect("groups").remove(0);
    let note2 = repo
        .create_note(CreateNoteInput {
            title: "保留分组的备忘".to_string(),
            content: None,
            group_id: Some(active_group.id.clone()),
            remind_at: None,
            remind_repeat: None,
            is_private: None,
        })
        .expect("create note2");
    repo.delete_note(&note2.id).expect("delete note2");
    let restored2 = repo.restore_note(&note2.id).expect("restore note2");
    assert_eq!(restored2.group_id.as_deref(), Some(active_group.id.as_str()));
}

#[test]
fn legacy_sticky_coords_migration_is_atomic_idempotent_and_skips_empty_monitors() {
    use crate::db::schema::META_STICKY_COORDS_V2_MIGRATED;
    use crate::window::geometry::MonitorRect;

    // 1. Fresh install writes migration flag immediately so new installs never re-scale.
    let fresh = NoteRepository::open_in_memory().expect("fresh repo");
    assert_eq!(
        fresh
            .get_meta(META_STICKY_COORDS_V2_MIGRATED)
            .expect("read flag")
            .as_deref(),
        Some("1")
    );

    // 2. Simulate upgraded legacy DB (flag absent) with mixed-DPI + negative + offscreen stickies.
    fresh
        .delete_meta(META_STICKY_COORDS_V2_MIGRATED)
        .expect("simulate legacy db without flag");

    let s_primary_150 = StickyWindowDto {
        id: Ulid::new().to_string(),
        target_type: "note".to_string(),
        target_id: Ulid::new().to_string(),
        skin_id: None,
        x: 1000.0, // legacy physical 1500 / 1.5
        y: 300.0,  // legacy physical 450 / 1.5
        width: 280.0,
        height: 260.0,
        always_on_top: true,
        click_through: false,
        is_open: true,
        bound_app_id: None,
        bound_app_name: None,
    };
    let s_right_100 = StickyWindowDto {
        id: Ulid::new().to_string(),
        target_type: "note".to_string(),
        target_id: Ulid::new().to_string(),
        skin_id: None,
        x: 3200.0, // already 100% scale on right monitor
        y: 400.0,
        width: 280.0,
        height: 260.0,
        always_on_top: true,
        click_through: false,
        is_open: true,
        bound_app_id: None,
        bound_app_name: None,
    };
    let s_left_neg_150 = StickyWindowDto {
        id: Ulid::new().to_string(),
        target_type: "list".to_string(),
        target_id: "all".to_string(),
        skin_id: None,
        x: -1200.0, // legacy physical -1800 / 1.5 on left external
        y: 200.0,   // legacy physical 300 / 1.5
        width: 300.0,
        height: 380.0,
        always_on_top: true,
        click_through: false,
        is_open: false, // closed sticky must also migrate!
        bound_app_id: None,
        bound_app_name: None,
    };
    fresh.upsert_sticky_window(&s_primary_150).expect("seed 1");
    fresh.upsert_sticky_window(&s_right_100).expect("seed 2");
    fresh.upsert_sticky_window(&s_left_neg_150).expect("seed 3");

    // 3. Empty monitor list must NOT convert coordinates and must NOT write flag.
    let migrated_empty = fresh
        .migrate_legacy_sticky_coords_if_needed(&[])
        .expect("empty monitors");
    assert_eq!(migrated_empty, 0);
    assert_eq!(
        fresh
            .get_meta(META_STICKY_COORDS_V2_MIGRATED)
            .expect("flag still absent"),
        None
    );
    let unchanged = fresh
        .get_sticky_window(&s_primary_150.id)
        .expect("read")
        .expect("exists");
    assert_eq!((unchanged.x, unchanged.y), (1000.0, 300.0));

    // 4. First real migration converts scaled monitors and writes flag atomically.
    let monitors = vec![
        MonitorRect {
            x: 0.0,
            y: 0.0,
            width: 2880.0,
            height: 1620.0,
            work_x: 0.0,
            work_y: 0.0,
            work_width: 2880.0,
            work_height: 1560.0,
            scale_factor: 1.5,
            is_primary: true,
        },
        MonitorRect {
            x: 2880.0,
            y: 270.0,
            width: 1920.0,
            height: 1080.0,
            work_x: 2880.0,
            work_y: 270.0,
            work_width: 1920.0,
            work_height: 1040.0,
            scale_factor: 1.0,
            is_primary: false,
        },
        MonitorRect {
            x: -2880.0,
            y: 0.0,
            width: 2880.0,
            height: 1620.0,
            work_x: -2880.0,
            work_y: 0.0,
            work_width: 2880.0,
            work_height: 1560.0,
            scale_factor: 1.5,
            is_primary: false,
        },
    ];
    let migrated = fresh
        .migrate_legacy_sticky_coords_if_needed(&monitors)
        .expect("migrate");
    assert_eq!(migrated, 2); // primary_150 + left_neg_150 changed; right_100 already identical
    assert_eq!(
        fresh
            .get_meta(META_STICKY_COORDS_V2_MIGRATED)
            .expect("flag set")
            .as_deref(),
        Some("1")
    );

    let after_1 = fresh
        .get_sticky_window(&s_primary_150.id)
        .expect("read 1")
        .expect("exists 1");
    assert_eq!((after_1.x, after_1.y), (1500.0, 450.0));
    let after_2 = fresh
        .get_sticky_window(&s_right_100.id)
        .expect("read 2")
        .expect("exists 2");
    assert_eq!((after_2.x, after_2.y), (3200.0, 400.0));
    let after_3 = fresh
        .get_sticky_window(&s_left_neg_150.id)
        .expect("read 3")
        .expect("exists 3");
    assert_eq!((after_3.x, after_3.y), (-1800.0, 300.0));

    // 5. Running migration a second time must NEVER double-scale coordinates!
    let second = fresh
        .migrate_legacy_sticky_coords_if_needed(&monitors)
        .expect("second run");
    assert_eq!(second, 0);
    let after_1_again = fresh
        .get_sticky_window(&s_primary_150.id)
        .expect("read 1 again")
        .expect("exists 1 again");
    assert_eq!((after_1_again.x, after_1_again.y), (1500.0, 450.0));
}

#[test]
fn legacy_settings_and_pet_state_json_deserialize_losslessly_with_lie_and_run() {
    use crate::db::{AppSettingsDto, DesktopPetStateDto};

    // 1. Minimal legacy settings JSON (missing petMode, petSize, petMischiefEnabled, autoCheckUpdates)
    let legacy_settings_json = r#"{
        "skinId": "cloud-cat",
        "dockSide": "left",
        "petId": "xiaoman"
    }"#;
    let parsed_settings: AppSettingsDto =
        serde_json::from_str(legacy_settings_json).expect("legacy settings deserialize");
    assert_eq!(parsed_settings.skin_id, "cloud-cat");
    assert_eq!(parsed_settings.dock_side, "left");
    assert_eq!(parsed_settings.pet_id, "xiaoman");
    assert_eq!(parsed_settings.pet_mode, "in-window");
    assert_eq!(parsed_settings.pet_size, "auto");
    assert!(parsed_settings.pet_mischief_enabled);
    assert!(parsed_settings.pet_routine_enabled);
    assert!(parsed_settings.pet_interactive);

    // 2. Legacy DesktopPetStateDto JSON (missing spriteWidth, windowSize, dragTiltDeg, landingImpact, typingPace)
    let legacy_pet_json = r#"{
        "x": 120.0,
        "y": 480.0,
        "facing": "left",
        "surface": "floor",
        "pose": "sit",
        "anim": "none",
        "chasingCursor": false,
        "sleeping": false,
        "bubbleText": null,
        "ballActive": false,
        "ballX": 78.0,
        "ballY": 120.0,
        "mood": "cozy",
        "affection": 25,
        "bubbleKind": "chat",
        "anchoredZmemoType": null
    }"#;
    let parsed_legacy_pet: DesktopPetStateDto =
        serde_json::from_str(legacy_pet_json).expect("legacy pet state deserialize");
    assert_eq!(parsed_legacy_pet.pose, "sit");
    assert_eq!(parsed_legacy_pet.move_speed, 0.0);
    assert_eq!(parsed_legacy_pet.sprite_width, 68.0);
    assert_eq!(parsed_legacy_pet.window_size, 180.0);
    assert_eq!(parsed_legacy_pet.typing_pace, "normal");
    assert_eq!(parsed_legacy_pet.bowl_state, "none");
    assert_eq!(parsed_legacy_pet.companion_days, 1);

    // 3. New `lie` pose and `run` anim round-trip cleanly in exact camelCase contract
    let mut running_pet = parsed_legacy_pet.clone();
    running_pet.pose = "walk".to_string();
    running_pet.anim = "run".to_string();
    let val = serde_json::to_value(&running_pet).expect("serialize running pet");
    assert_eq!(val["pose"], "walk");
    assert_eq!(val["anim"], "run");

    let mut lying_pet = parsed_legacy_pet;
    lying_pet.pose = "lie".to_string();
    lying_pet.anim = "none".to_string();
    let roundtrip: DesktopPetStateDto =
        serde_json::from_str(&serde_json::to_string(&lying_pet).unwrap()).unwrap();
    assert_eq!(roundtrip.pose, "lie");
    assert_eq!(roundtrip.anim, "none");
}

#[test]
fn pet_routine_enabled_defaults_true_and_persists_independently() {
    let repo = NoteRepository::open_in_memory().expect("open mem db");
    let initial = repo.get_settings().expect("get initial settings");
    assert!(initial.pet_routine_enabled);

    let disabled = repo
        .update_settings(UpdateSettingsInput {
            pet_routine_enabled: Some(false),
            ..Default::default()
        })
        .expect("disable pet routine");
    assert!(!disabled.pet_routine_enabled);
    assert!(!repo.get_settings().expect("reload").pet_routine_enabled);

    let reenabled = repo
        .update_settings(UpdateSettingsInput {
            pet_routine_enabled: Some(true),
            ..Default::default()
        })
        .expect("reenable pet routine");
    assert!(reenabled.pet_routine_enabled);
}

#[test]
fn pet_activity_level_defaults_balanced_validates_and_deserializes_legacy_json() {
    let repo = NoteRepository::open_in_memory().expect("open mem db");
    let defaults = repo.get_settings().expect("default settings");
    assert_eq!(defaults.pet_activity_level, "balanced");

    // Partial camelCase JSON updates work for quiet, lively, balanced
    for level in ["quiet", "lively", "balanced"] {
        let patch: UpdateSettingsInput =
            serde_json::from_str(&format!(r#"{{"petActivityLevel": "{level}"}}"#))
                .expect("deserialize petActivityLevel");
        let updated = repo.update_settings(patch).expect("update pet_activity_level");
        assert_eq!(updated.pet_activity_level, level);
        assert_eq!(repo.get_settings().expect("reload").pet_activity_level, level);
    }

    // Invalid value rejected on write
    assert!(repo
        .update_settings(UpdateSettingsInput {
            pet_activity_level: Some("hyperactive".to_string()),
            ..Default::default()
        })
        .is_err());

    // Legacy settings JSON missing petActivityLevel deserializes cleanly to "balanced"
    repo.set_meta(META_APP_SETTINGS_JSON, r#"{"skinId":"craft-paper","petMode":"desktop"}"#)
        .expect("seed legacy json");
    let legacy = repo.get_settings().expect("read legacy settings");
    assert_eq!(legacy.pet_activity_level, "balanced");
    assert_eq!(legacy.pet_mode, "desktop");

    // Corrupted persisted value falls back to "balanced" on read
    repo.set_meta(META_APP_SETTINGS_JSON, r#"{"petActivityLevel":"unknown"}"#)
        .expect("seed invalid level");
    assert_eq!(repo.get_settings().expect("fallback").pet_activity_level, "balanced");
}

#[test]
fn p0b_pet_settings_backward_compatible_deserialization_and_validation() {
    let repo = NoteRepository::open_in_memory().expect("open mem db");

    // 1. Legacy JSON without any P0-B fields deserializes cleanly with exact defaults
    repo.set_meta(
        META_APP_SETTINGS_JSON,
        r#"{"skinId":"creamy-puppy","petMode":"desktop","petSize":"large","petActivityLevel":"quiet"}"#,
    )
    .expect("seed legacy v0.1.2 json");
    let loaded = repo.get_settings().expect("read legacy settings");
    assert_eq!(loaded.skin_id, "creamy-puppy");
    assert_eq!(loaded.pet_mode, "desktop");
    assert_eq!(loaded.pet_size, "large");
    assert_eq!(loaded.pet_activity_level, "quiet");
    assert_eq!(loaded.pet_desktop_zone_mode, "free");
    assert_eq!(loaded.pet_strip_width_pct, 60);
    assert_eq!(loaded.pet_strip_align, "center");
    assert_eq!(loaded.pet_focus_mode, "normal");
    assert_eq!(loaded.pet_double_click_action, "ball");
    assert!(loaded.pet_rpg_enabled);

    // 2. CamelCase updates persist and clamp petStripWidthPct into 30..=100
    let patch: UpdateSettingsInput = serde_json::from_str(
        r#"{
            "petDesktopZoneMode": "bottom-strip",
            "petStripWidthPct": 15,
            "petStripAlign": "right",
            "petFocusMode": "ghost",
            "petDoubleClickAction": "hub",
            "petRpgEnabled": false
        }"#,
    )
    .expect("deserialize camelCase P0-B settings patch");
    let updated = repo.update_settings(patch).expect("apply P0-B patch");
    assert_eq!(updated.pet_desktop_zone_mode, "bottom-strip");
    assert_eq!(updated.pet_strip_width_pct, 30);
    assert_eq!(updated.pet_strip_align, "right");
    assert_eq!(updated.pet_focus_mode, "ghost");
    assert_eq!(updated.pet_double_click_action, "hub");
    assert!(!updated.pet_rpg_enabled);

    // Upper clamp (> 100 -> 100)
    let clamped_hi = repo
        .update_settings(UpdateSettingsInput {
            pet_strip_width_pct: Some(250),
            ..Default::default()
        })
        .expect("clamp high");
    assert_eq!(clamped_hi.pet_strip_width_pct, 100);

    // 3. Invalid enum values rejected on update
    assert!(repo
        .update_settings(UpdateSettingsInput {
            pet_desktop_zone_mode: Some("floating".to_string()),
            ..Default::default()
        })
        .is_err());
    assert!(repo
        .update_settings(UpdateSettingsInput {
            pet_strip_align: Some("top".to_string()),
            ..Default::default()
        })
        .is_err());
    assert!(repo
        .update_settings(UpdateSettingsInput {
            pet_focus_mode: Some("invisible".to_string()),
            ..Default::default()
        })
        .is_err());
    assert!(repo
        .update_settings(UpdateSettingsInput {
            pet_double_click_action: Some("explode".to_string()),
            ..Default::default()
        })
        .is_err());

    // 4. Corrupted persisted values fall back cleanly on read
    repo.set_meta(
        META_APP_SETTINGS_JSON,
        r#"{"petDesktopZoneMode":"bad","petStripWidthPct":5,"petStripAlign":"bad","petFocusMode":"bad","petDoubleClickAction":"bad"}"#,
    )
    .expect("seed corrupted values");
    let fallback = repo.get_settings().expect("read fallback");
    assert_eq!(fallback.pet_desktop_zone_mode, "free");
    assert_eq!(fallback.pet_strip_width_pct, 30);
    assert_eq!(fallback.pet_strip_align, "center");
    assert_eq!(fallback.pet_focus_mode, "normal");
    assert_eq!(fallback.pet_double_click_action, "ball");
}

#[test]
fn p1_pet_hook_settings_defaults_clamp_and_auto_token_generation() {
    let repo = NoteRepository::open_in_memory().expect("open mem db");

    // 1. Legacy JSON missing P1 hook fields deserializes cleanly with defaults
    repo.set_meta(META_APP_SETTINGS_JSON, r#"{"skinId":"aurora-glass"}"#)
        .expect("seed legacy json");
    let loaded = repo.get_settings().expect("read legacy settings");
    assert!(!loaded.pet_hook_enabled);
    assert_eq!(loaded.pet_hook_port, 47891);
    assert_eq!(loaded.pet_hook_token, "");

    // 2. Enabling petHookEnabled with empty token auto-generates a 24-char alphanumeric token and persists it
    let patch: UpdateSettingsInput =
        serde_json::from_str(r#"{"petHookEnabled": true}"#).expect("deserialize enable hook");
    let enabled = repo.update_settings(patch).expect("enable hook");
    assert!(enabled.pet_hook_enabled);
    assert_eq!(enabled.pet_hook_port, 47891);
    assert_eq!(enabled.pet_hook_token.len(), 24);
    assert!(
        enabled
            .pet_hook_token
            .chars()
            .all(|c| c.is_ascii_alphanumeric()),
        "generated token must be 24 ASCII alphanumeric chars"
    );
    let reloaded = repo.get_settings().expect("reload hook settings");
    assert_eq!(reloaded.pet_hook_token, enabled.pet_hook_token);

    // 3. Port clamps safely into 1024..=65535 and maps 0 -> 47891
    let low = repo
        .update_settings(UpdateSettingsInput {
            pet_hook_port: Some(80),
            ..Default::default()
        })
        .expect("clamp low port");
    assert_eq!(low.pet_hook_port, 1024);

    let zero = repo
        .update_settings(UpdateSettingsInput {
            pet_hook_port: Some(0),
            ..Default::default()
        })
        .expect("default zero port");
    assert_eq!(zero.pet_hook_port, 47891);

    // 4. Disabling hook preserves existing token
    let disabled = repo
        .update_settings(UpdateSettingsInput {
            pet_hook_enabled: Some(false),
            ..Default::default()
        })
        .expect("disable hook");
    assert!(!disabled.pet_hook_enabled);
    assert_eq!(disabled.pet_hook_token, enabled.pet_hook_token);
}

#[test]
fn p2_settings_backward_compat_validation_and_corrupted_fallback() {
    let repo = NoteRepository::open_in_memory().expect("open mem db");

    // 1. Legacy JSON missing P2 fields deserializes cleanly with defaults
    repo.set_meta(META_APP_SETTINGS_JSON, r#"{"skinId":"creamy-puppy"}"#)
        .expect("seed legacy json");
    let loaded = repo.get_settings().expect("read legacy settings");
    assert!(!loaded.pet_system_metrics_enabled);
    assert_eq!(loaded.pet_event_frequency, "low");
    assert_eq!(loaded.pet_sedentary_minutes, 0);

    // 2. Valid camelCase JSON patch updates all three P2 settings
    let patch: UpdateSettingsInput = serde_json::from_str(
        r#"{"petSystemMetricsEnabled":true,"petEventFrequency":"active","petSedentaryMinutes":60}"#,
    )
    .expect("deserialize p2 settings patch");
    let updated = repo.update_settings(patch).expect("update p2 settings");
    assert!(updated.pet_system_metrics_enabled);
    assert_eq!(updated.pet_event_frequency, "active");
    assert_eq!(updated.pet_sedentary_minutes, 60);

    let updated90 = repo
        .update_settings(UpdateSettingsInput {
            pet_event_frequency: Some("off".to_string()),
            pet_sedentary_minutes: Some(90),
            ..Default::default()
        })
        .expect("update sedentary to 90 and events to off");
    assert_eq!(updated90.pet_event_frequency, "off");
    assert_eq!(updated90.pet_sedentary_minutes, 90);

    // 3. Invalid enum values are rejected cleanly
    assert!(repo
        .update_settings(UpdateSettingsInput {
            pet_event_frequency: Some("hyper".to_string()),
            ..Default::default()
        })
        .is_err());
    assert!(repo
        .update_settings(UpdateSettingsInput {
            pet_sedentary_minutes: Some(45),
            ..Default::default()
        })
        .is_err());
    assert!(repo
        .update_settings(UpdateSettingsInput {
            pet_sedentary_minutes: Some(-10),
            ..Default::default()
        })
        .is_err());

    // 4. Corrupted persisted values fall back cleanly on read
    repo.set_meta(
        META_APP_SETTINGS_JSON,
        r#"{"petEventFrequency":"corrupted","petSedentaryMinutes":123}"#,
    )
    .expect("seed corrupted p2 values");
    let fallback = repo.get_settings().expect("read fallback");
    assert_eq!(fallback.pet_event_frequency, "low");
    assert_eq!(fallback.pet_sedentary_minutes, 0);
}

#[test]
fn wave5_drawer_and_appearance_settings_backward_compat_clamping_and_validation() {
    use crate::db::{AppSettingsDto, DrawerSizeDto};

    let repo = NoteRepository::open_in_memory().expect("open mem db");

    // 1. Legacy JSON missing all 13 Wave 5 fields deserializes cleanly with exact prior-behavior defaults
    repo.set_meta(
        META_APP_SETTINGS_JSON,
        r#"{"skinId":"macos-native","dockSide":"right","soundEnabled":false}"#,
    )
    .expect("seed legacy json");
    let legacy = repo.get_settings().expect("read legacy settings");
    assert_eq!(legacy.drawer_width, 348.0);
    assert_eq!(legacy.drawer_height, 580.0);
    assert!(!legacy.drawer_size_locked);
    assert_eq!(legacy.drawer_opacity, 100);
    assert!(legacy.drawer_restore_opacity_on_hover);
    assert!(legacy.drawer_always_on_top);
    assert!(legacy.drawer_edge_dock_enabled);
    assert!(legacy.drawer_collapse_on_blur);
    assert_eq!(legacy.drawer_collapsed_width, 6);
    assert_eq!(legacy.font_size_px, 13);
    assert_eq!(legacy.list_density, "comfortable");
    assert_eq!(legacy.default_sticky_opacity, 100);
    assert_eq!(legacy.reminder_auto_dismiss_seconds, 0);

    // Verify camelCase serialization contract for AppSettingsDto and DrawerSizeDto
    let serialized = serde_json::to_value(&legacy).expect("serialize settings");
    assert_eq!(serialized["drawerWidth"], 348.0);
    assert_eq!(serialized["drawerHeight"], 580.0);
    assert_eq!(serialized["drawerSizeLocked"], false);
    assert_eq!(serialized["drawerOpacity"], 100);
    assert_eq!(serialized["drawerRestoreOpacityOnHover"], true);
    assert_eq!(serialized["drawerAlwaysOnTop"], true);
    assert_eq!(serialized["drawerEdgeDockEnabled"], true);
    assert_eq!(serialized["drawerCollapseOnBlur"], true);
    assert_eq!(serialized["drawerCollapsedWidth"], 6);
    assert_eq!(serialized["fontSizePx"], 13);
    assert_eq!(serialized["listDensity"], "comfortable");
    assert_eq!(serialized["defaultStickyOpacity"], 100);
    assert_eq!(serialized["reminderAutoDismissSeconds"], 0);

    let size_json = serde_json::to_value(DrawerSizeDto {
        width: 420.0,
        height: 680.0,
    })
    .expect("serialize DrawerSizeDto");
    assert_eq!(size_json["width"], 420.0);
    assert_eq!(size_json["height"], 680.0);

    // 2. Partial camelCase JSON update persists all 13 fields
    let patch: UpdateSettingsInput = serde_json::from_str(
        r#"{
            "drawerWidth": 460.0,
            "drawerHeight": 720.0,
            "drawerSizeLocked": true,
            "drawerOpacity": 75,
            "drawerRestoreOpacityOnHover": false,
            "drawerAlwaysOnTop": false,
            "drawerEdgeDockEnabled": false,
            "drawerCollapseOnBlur": false,
            "drawerCollapsedWidth": 10,
            "fontSizePx": 16,
            "listDensity": "spacious",
            "defaultStickyOpacity": 80,
            "reminderAutoDismissSeconds": 30
        }"#,
    )
    .expect("deserialize wave5 patch");
    let updated = repo.update_settings(patch).expect("apply wave5 patch");
    assert_eq!(updated.drawer_width, 460.0);
    assert_eq!(updated.drawer_height, 720.0);
    assert!(updated.drawer_size_locked);
    assert_eq!(updated.drawer_opacity, 75);
    assert!(!updated.drawer_restore_opacity_on_hover);
    assert!(!updated.drawer_always_on_top);
    assert!(!updated.drawer_edge_dock_enabled);
    assert!(!updated.drawer_collapse_on_blur);
    assert_eq!(updated.drawer_collapsed_width, 10);
    assert_eq!(updated.font_size_px, 16);
    assert_eq!(updated.list_density, "spacious");
    assert_eq!(updated.default_sticky_opacity, 80);
    assert_eq!(updated.reminder_auto_dismiss_seconds, 30);

    let reloaded = repo.get_settings().expect("reload wave5 settings");
    assert_eq!(reloaded, updated);

    // 3. Lower & upper clamping and normalization
    let low_clamped = repo
        .update_settings(UpdateSettingsInput {
            drawer_width: Some(120.0),
            drawer_height: Some(200.0),
            drawer_opacity: Some(10),
            drawer_collapsed_width: Some(7),
            font_size_px: Some(6),
            list_density: Some("  COMPACT ".to_string()),
            default_sticky_opacity: Some(15),
            reminder_auto_dismiss_seconds: Some(15),
            ..Default::default()
        })
        .expect("clamp low");
    assert_eq!(low_clamped.drawer_width, 300.0);
    assert_eq!(low_clamped.drawer_height, 400.0);
    assert_eq!(low_clamped.drawer_opacity, 35);
    assert_eq!(low_clamped.drawer_collapsed_width, 6);
    assert_eq!(low_clamped.font_size_px, 11);
    assert_eq!(low_clamped.list_density, "compact");
    assert_eq!(low_clamped.default_sticky_opacity, 40);
    assert_eq!(low_clamped.reminder_auto_dismiss_seconds, 15);

    let high_clamped = repo
        .update_settings(UpdateSettingsInput {
            drawer_width: Some(1200.0),
            drawer_height: Some(2000.0),
            drawer_opacity: Some(150),
            drawer_collapsed_width: Some(8),
            font_size_px: Some(42),
            default_sticky_opacity: Some(180),
            reminder_auto_dismiss_seconds: Some(0),
            ..Default::default()
        })
        .expect("clamp high");
    assert_eq!(high_clamped.drawer_width, 640.0);
    assert_eq!(high_clamped.drawer_height, 920.0);
    assert_eq!(high_clamped.drawer_opacity, 100);
    assert_eq!(high_clamped.drawer_collapsed_width, 10);
    assert_eq!(high_clamped.font_size_px, 20);
    assert_eq!(high_clamped.default_sticky_opacity, 100);
    assert_eq!(high_clamped.reminder_auto_dismiss_seconds, 0);

    // Non-finite float sizes fall back to defaults cleanly
    let non_finite = repo
        .update_settings(UpdateSettingsInput {
            drawer_width: Some(f64::NAN),
            drawer_height: Some(f64::INFINITY),
            ..Default::default()
        })
        .expect("non-finite fallback");
    assert_eq!(non_finite.drawer_width, 348.0);
    assert_eq!(non_finite.drawer_height, 580.0);

    // 4. Invalid discrete values rejected on update
    assert!(repo
        .update_settings(UpdateSettingsInput {
            list_density: Some("ultra-wide".to_string()),
            ..Default::default()
        })
        .is_err());
    assert!(repo
        .update_settings(UpdateSettingsInput {
            reminder_auto_dismiss_seconds: Some(45),
            ..Default::default()
        })
        .is_err());
    assert!(repo
        .update_settings(UpdateSettingsInput {
            reminder_auto_dismiss_seconds: Some(-5),
            ..Default::default()
        })
        .is_err());

    // 5. Corrupted persisted JSON values normalize cleanly on read
    repo.set_meta(
        META_APP_SETTINGS_JSON,
        r#"{
            "drawerWidth": 50.0,
            "drawerHeight": 9999.0,
            "drawerOpacity": 5,
            "drawerCollapsedWidth": 12,
            "fontSizePx": 99,
            "listDensity": "broken",
            "defaultStickyOpacity": 5,
            "reminderAutoDismissSeconds": 999
        }"#,
    )
    .expect("seed corrupted wave5 values");
    let normalized = repo.get_settings().expect("read normalized wave5");
    assert_eq!(normalized.drawer_width, 300.0);
    assert_eq!(normalized.drawer_height, 920.0);
    assert_eq!(normalized.drawer_opacity, 35);
    assert_eq!(normalized.drawer_collapsed_width, 10);
    assert_eq!(normalized.font_size_px, 20);
    assert_eq!(normalized.list_density, "comfortable");
    assert_eq!(normalized.default_sticky_opacity, 40);
    assert_eq!(normalized.reminder_auto_dismiss_seconds, 0);

    // Direct AppSettingsDto serde default check on empty JSON object
    let empty_dto: AppSettingsDto = serde_json::from_str("{}").expect("empty object defaults");
    assert_eq!(empty_dto.drawer_width, 348.0);
    assert_eq!(empty_dto.drawer_height, 580.0);
    assert!(!empty_dto.drawer_size_locked);
    assert_eq!(empty_dto.drawer_opacity, 100);
    assert!(empty_dto.drawer_restore_opacity_on_hover);
    assert!(empty_dto.drawer_always_on_top);
    assert!(empty_dto.drawer_edge_dock_enabled);
    assert!(empty_dto.drawer_collapse_on_blur);
    assert_eq!(empty_dto.drawer_collapsed_width, 6);
    assert_eq!(empty_dto.font_size_px, 13);
    assert_eq!(empty_dto.list_density, "comfortable");
    assert_eq!(empty_dto.default_sticky_opacity, 100);
    assert_eq!(empty_dto.reminder_auto_dismiss_seconds, 0);
}

#[test]
fn concurrent_update_settings_from_multiple_threads_preserves_all_patches_without_deadlock() {
    use std::sync::{Arc, Barrier};
    use std::thread;

    let repo = Arc::new(NoteRepository::open_in_memory().expect("open in-memory repo"));

    // Run several concurrent rounds with distinct field updates, readers, and invalid patches.
    for round in 0..8 {
        let thread_count = 9;
        let barrier = Arc::new(Barrier::new(thread_count));
        let mut handles = Vec::with_capacity(thread_count);

        let patches: Vec<UpdateSettingsInput> = vec![
            UpdateSettingsInput {
                skin_id: Some(if round % 2 == 0 {
                    "cloud-cat".to_string()
                } else {
                    "aurora-glass".to_string()
                }),
                ..Default::default()
            },
            UpdateSettingsInput {
                dock_side: Some(if round % 2 == 0 {
                    "left".to_string()
                } else {
                    "right".to_string()
                }),
                ..Default::default()
            },
            UpdateSettingsInput {
                sound_enabled: Some(round % 2 == 0),
                ..Default::default()
            },
            UpdateSettingsInput {
                pet_mode: Some(if round % 2 == 0 {
                    "desktop".to_string()
                } else {
                    "in-window".to_string()
                }),
                ..Default::default()
            },
            UpdateSettingsInput {
                font_size_px: Some(12 + (round % 6) as i32),
                ..Default::default()
            },
            UpdateSettingsInput {
                drawer_opacity: Some(60 + (round % 4) as i32 * 10),
                ..Default::default()
            },
            UpdateSettingsInput {
                onboarding_done: Some(true),
                ..Default::default()
            },
        ];

        for patch in patches {
            let r = Arc::clone(&repo);
            let b = Arc::clone(&barrier);
            handles.push(thread::spawn(move || {
                b.wait();
                r.update_settings(patch).expect("valid concurrent patch must succeed");
            }));
        }

        // Thread 8: invalid patch must fail cleanly without poisoning or holding locks.
        {
            let r = Arc::clone(&repo);
            let b = Arc::clone(&barrier);
            handles.push(thread::spawn(move || {
                b.wait();
                let res = r.update_settings(UpdateSettingsInput {
                    skin_id: Some("definitely-invalid-skin".to_string()),
                    ..Default::default()
                });
                assert!(res.is_err());
            }));
        }

        // Thread 9: concurrent reader must never deadlock while writers commit.
        {
            let r = Arc::clone(&repo);
            let b = Arc::clone(&barrier);
            handles.push(thread::spawn(move || {
                b.wait();
                for _ in 0..10 {
                    let loaded = r.get_settings().expect("concurrent get_settings must succeed");
                    assert!(!loaded.resolved_platform.is_empty());
                }
            }));
        }

        for h in handles {
            h.join().expect("worker thread must not panic");
        }

        let final_cfg = repo.get_settings().expect("read merged settings");
        assert_eq!(
            final_cfg.skin_id,
            if round % 2 == 0 {
                "cloud-cat"
            } else {
                "aurora-glass"
            }
        );
        assert_eq!(
            final_cfg.dock_side,
            if round % 2 == 0 { "left" } else { "right" }
        );
        assert_eq!(final_cfg.sound_enabled, round % 2 == 0);
        assert_eq!(
            final_cfg.pet_mode,
            if round % 2 == 0 {
                "desktop"
            } else {
                "in-window"
            }
        );
        assert_eq!(final_cfg.font_size_px, 12 + (round % 6) as i32);
        assert_eq!(final_cfg.drawer_opacity, 60 + (round % 4) as i32 * 10);
        assert!(final_cfg.onboarding_done);
        assert_eq!(
            repo.get_meta(META_ONBOARDING_PENDING)
                .expect("read onboarding_pending"),
            None
        );
    }
}

#[test]
fn reminder_pet_advance_minutes_defaults_to_5_validates_and_persists() {
    let repo = NoteRepository::open_in_memory().expect("open in-memory db");
    let initial = repo.get_settings().expect("read default settings");
    assert_eq!(initial.reminder_pet_advance_minutes, 5);

    for valid in [0, 3, 5, 10] {
        let updated = repo
            .update_settings(UpdateSettingsInput {
                reminder_pet_advance_minutes: Some(valid),
                ..Default::default()
            })
            .expect("valid reminderPetAdvanceMinutes must save");
        assert_eq!(updated.reminder_pet_advance_minutes, valid);
        assert_eq!(
            repo.get_settings().unwrap().reminder_pet_advance_minutes,
            valid
        );
    }

    let err = repo
        .update_settings(UpdateSettingsInput {
            reminder_pet_advance_minutes: Some(7),
            ..Default::default()
        })
        .expect_err("invalid reminderPetAdvanceMinutes must be rejected");
    assert!(err.contains("invalid reminderPetAdvanceMinutes"));
    assert_eq!(
        repo.get_settings().unwrap().reminder_pet_advance_minutes,
        10
    );
}

#[test]
fn sticky_click_through_migration_auto_pin_batch_toggle_and_shortcut_collision() {
    // 1. Legacy v2 DB missing click_through column migrates losslessly to click_through = false
    let temp_dir = std::env::temp_dir().join(format!("zmemo_ct_mig_{}", Ulid::new()));
    let db_path = temp_dir.join("zmemo.db");
    std::fs::create_dir_all(&temp_dir).expect("create temp dir");
    let legacy_id = Ulid::new().to_string();
    {
        let conn = rusqlite::Connection::open(&db_path).expect("open raw sqlite");
        conn.execute_batch(
            "
            CREATE TABLE sticky_windows (
                id TEXT PRIMARY KEY,
                target_type TEXT NOT NULL CHECK (target_type IN ('note', 'group', 'list', 'compose')),
                target_id TEXT NOT NULL,
                skin_id TEXT,
                x REAL NOT NULL,
                y REAL NOT NULL,
                width REAL NOT NULL,
                height REAL NOT NULL,
                always_on_top INTEGER NOT NULL DEFAULT 1,
                is_open INTEGER NOT NULL DEFAULT 1,
                updated_at INTEGER NOT NULL
            );
            ",
        )
        .expect("create v2 table without click_through");
        conn.execute(
            "INSERT INTO sticky_windows
                (id, target_type, target_id, skin_id, x, y, width, height, always_on_top, is_open, updated_at)
             VALUES (?1, 'compose', 'quick', NULL, 100.0, 120.0, 336.0, 144.0, 0, 1, 1000)",
            rusqlite::params![legacy_id],
        )
        .expect("seed v2 compose row");
    }

    let repo = NoteRepository::open(&db_path).expect("open migrated repo");
    let migrated = repo
        .get_sticky_window(&legacy_id)
        .expect("read migrated")
        .expect("row exists");
    assert!(!migrated.click_through);
    assert!(!migrated.always_on_top);

    // 2. Enabling click-through automatically pins always_on_top = true; disabling preserves always_on_top = true
    let enabled = repo
        .set_sticky_click_through(&legacy_id, true)
        .expect("enable click_through");
    assert!(enabled.click_through);
    assert!(enabled.always_on_top);

    let disabled = repo
        .set_sticky_click_through(&legacy_id, false)
        .expect("disable click_through");
    assert!(!disabled.click_through);
    assert!(disabled.always_on_top);

    // 3. Batch toggle touches only open stickies and leaves closed stickies untouched
    let closed_id = Ulid::new().to_string();
    repo.upsert_sticky_window(&StickyWindowDto {
        id: closed_id.clone(),
        target_type: "list".to_string(),
        target_id: "all".to_string(),
        skin_id: None,
        x: 200.0,
        y: 200.0,
        width: 300.0,
        height: 380.0,
        always_on_top: false,
        click_through: false,
        is_open: false,
        bound_app_id: None,
        bound_app_name: None,
    })
    .expect("seed closed sticky");

    let all_on = repo
        .set_all_open_stickies_click_through(true)
        .expect("batch enable");
    assert_eq!(all_on.len(), 1);
    assert!(all_on[0].click_through);
    assert!(all_on[0].always_on_top);
    assert!(
        !repo
            .get_sticky_window(&closed_id)
            .unwrap()
            .unwrap()
            .click_through,
        "closed sticky must remain untouched"
    );

    let all_off = repo
        .set_all_open_stickies_click_through(false)
        .expect("batch disable");
    assert_eq!(all_off.len(), 1);
    assert!(!all_off[0].click_through);

    // 4. click_through_shortcut defaults to Alt+Shift+P, can be cleared to disable, and rejects collision
    let defaults = repo.get_settings().expect("settings");
    assert_eq!(defaults.click_through_shortcut, "Alt+Shift+P");

    let collision = repo.update_settings(UpdateSettingsInput {
        click_through_shortcut: Some("alt+`".to_string()),
        ..Default::default()
    });
    assert!(collision.is_err(), "same shortcut as global_shortcut must be rejected");

    let disabled_shortcut = repo
        .update_settings(UpdateSettingsInput {
            click_through_shortcut: Some("   ".to_string()),
            ..Default::default()
        })
        .expect("empty shortcut disables cleanly");
    assert_eq!(disabled_shortcut.click_through_shortcut, "");

    let custom_shortcut = repo
        .update_settings(UpdateSettingsInput {
            click_through_shortcut: Some("Ctrl+Shift+T".to_string()),
            ..Default::default()
        })
        .expect("custom shortcut saves");
    assert_eq!(custom_shortcut.click_through_shortcut, "Ctrl+Shift+T");

    let _ = std::fs::remove_dir_all(&temp_dir);
}

#[test]
fn update_note_optimistic_field_conflict_merges_unrelated_fields_and_blocks_same_field_overwrite() {
    let repo = NoteRepository::open_in_memory().expect("in-memory repo");
    let groups = repo.list_groups().expect("groups");
    let work_id = groups[0].id.clone();
    let life_id = groups[1].id.clone();

    let note = repo
        .create_note(CreateNoteInput {
            title: "初始标题".to_string(),
            content: Some("初始正文".to_string()),
            group_id: Some(work_id.clone()),
            remind_at: None,
            remind_repeat: None,
            is_private: None,
        })
        .expect("create note");
    assert_eq!(note.version, 1);

    // Window B edits ONLY title (v1 -> v2)
    let after_b = repo
        .update_note(UpdateNoteInput {
            id: note.id.clone(),
            title: Some("窗口B改过的标题".to_string()),
            expected_version: Some(1),
            base_title: Some("初始标题".to_string()),
            ..Default::default()
        })
        .expect("window B title update");
    assert_eq!(after_b.version, 2);
    assert_eq!(after_b.title, "窗口B改过的标题");
    assert_eq!(after_b.content, "初始正文");

    // Window A (started at v1) edits ONLY content -> unrelated field change merges cleanly (v2 -> v3)
    let after_a = repo
        .update_note(UpdateNoteInput {
            id: note.id.clone(),
            content: Some("窗口A改过的正文".to_string()),
            expected_version: Some(1),
            base_content: Some("初始正文".to_string()),
            ..Default::default()
        })
        .expect("window A unrelated content update should merge");
    assert_eq!(after_a.version, 3);
    assert_eq!(after_a.title, "窗口B改过的标题");
    assert_eq!(after_a.content, "窗口A改过的正文");

    // Window C (started at v1) tries to overwrite title -> SAME FIELD CONFLICT!
    let conflict = repo
        .update_note(UpdateNoteInput {
            id: note.id.clone(),
            title: Some("窗口C旧快照标题".to_string()),
            expected_version: Some(1),
            base_title: Some("初始标题".to_string()),
            ..Default::default()
        })
        .expect_err("same-field concurrent edit must fail with conflict");
    assert!(
        conflict.starts_with("NOTE_CONFLICT:"),
        "expected NOTE_CONFLICT prefix, got: {conflict}"
    );
    assert!(conflict.contains("标题"));

    // Verify DB row was NOT modified by rejected conflict
    let unchanged = repo.get_note(&note.id).unwrap().unwrap();
    assert_eq!(unchanged.version, 3);
    assert_eq!(unchanged.title, "窗口B改过的标题");
    assert_eq!(unchanged.content, "窗口A改过的正文");

    // Strict version check without base_* rejects stale expectedVersion
    let strict_conflict = repo
        .update_note(UpdateNoteInput {
            id: note.id.clone(),
            group_id: Some(life_id.clone()),
            expected_version: Some(1),
            ..Default::default()
        })
        .expect_err("stale expectedVersion without base fields must fail");
    assert!(strict_conflict.starts_with("NOTE_CONFLICT:"));

    // JSON deserialization with baseGroupId: null and baseRemindAt: null works via double-option
    let json_patch: UpdateNoteInput = serde_json::from_str(&format!(
        r#"{{
            "id": "{}",
            "groupId": "{}",
            "expectedVersion": 1,
            "baseGroupId": "{}",
            "remindAt": 1900000000000,
            "baseRemindAt": null
        }}"#,
        note.id, life_id, work_id
    ))
    .expect("deserialize camelCase UpdateNoteInput with base fields");
    let merged_group_remind = repo
        .update_note(json_patch)
        .expect("group and remind untouched since v1 should merge");
    assert_eq!(merged_group_remind.version, 4);
    assert_eq!(merged_group_remind.group_id.as_deref(), Some(life_id.as_str()));
    assert_eq!(merged_group_remind.remind_at, Some(1_900_000_000_000));

    // Legacy caller omitting expectedVersion remains 100% compatible (explicit overwrite / pin)
    let legacy_force = repo
        .update_note(UpdateNoteInput {
            id: note.id.clone(),
            title: Some("用户确认覆盖标题".to_string()),
            ..Default::default()
        })
        .expect("legacy update without expectedVersion succeeds");
    assert_eq!(legacy_force.version, 5);
    assert_eq!(legacy_force.title, "用户确认覆盖标题");
    assert_eq!(legacy_force.content, "窗口A改过的正文");
}

#[test]
fn mark_note_done_is_atomic_idempotent_and_skips_write_when_already_done() {
    let repo = NoteRepository::open_in_memory().expect("in-memory repo");
    assert_eq!(repo.mark_note_done("non-existent-id").unwrap(), None);

    let created = repo
        .create_note(CreateNoteInput {
            title: "原子完成测试".to_string(),
            content: None,
            group_id: None,
            remind_at: None,
            remind_repeat: None,
            is_private: None,
        })
        .expect("create note");
    assert_eq!(created.version, 1);
    assert!(!created.is_done);

    // First transition: undone -> done (increments version & sets done_at)
    let t1 = 1_800_000_000_000_i64;
    let (done_note, transitioned, prev_done_at) = repo
        .mark_note_done_at(&created.id, t1)
        .expect("mark done #1")
        .expect("note exists");
    assert!(transitioned);
    assert_eq!(prev_done_at, None);
    assert!(done_note.is_done);
    assert_eq!(done_note.done_at, Some(t1));
    assert_eq!(done_note.version, 2);

    // Second call on already-done note: ZERO write, version and done_at stay unchanged
    let t2 = t1 + 60_000;
    let (still_done, transitioned_again, prev_done_at_2) = repo
        .mark_note_done_at(&created.id, t2)
        .expect("mark done #2")
        .expect("note exists");
    assert!(!transitioned_again);
    assert_eq!(prev_done_at_2, Some(t1));
    assert!(still_done.is_done);
    assert_eq!(still_done.done_at, Some(t1));
    assert_eq!(still_done.version, 2);

    // Soft-deleted note returns None
    repo.delete_note(&created.id).expect("soft delete");
    assert_eq!(repo.mark_note_done_at(&created.id, t2 + 1_000).unwrap(), None);
}

#[test]
fn auto_archive_hours_clamps_and_handles_huge_u64_without_i64_wrap() {
    let repo = NoteRepository::open_in_memory().expect("in-memory repo");
    let note = repo
        .create_note(CreateNoteInput {
            title: "刚完成一小时的便签".to_string(),
            content: None,
            group_id: None,
            remind_at: None,
            remind_repeat: None,
            is_private: None,
        })
        .expect("create note");

    let now: i64 = 1_800_000_000_000;
    repo.toggle_note_done_at(&note.id, now - 3_600_000)
        .expect("mark done 1h ago");

    // Huge u64 values must NEVER wrap negative as i64 and prematurely archive recent done notes
    assert_eq!(repo.run_auto_archive_at(now, u64::MAX).expect("u64::MAX"), 0);
    assert_eq!(
        repo.run_auto_archive_at(now, (i64::MAX as u64) + 1)
            .expect("i64::MAX + 1"),
        0
    );
    assert!(
        !repo.get_note(&note.id).unwrap().unwrap().is_archived,
        "huge hours threshold must not archive recent done note"
    );

    // update_settings clamps auto_archive_done_hours to 87_600
    let clamped = repo
        .update_settings(UpdateSettingsInput {
            auto_archive_done_hours: Some(u64::MAX),
            ..Default::default()
        })
        .expect("update settings with huge auto_archive_done_hours");
    assert_eq!(clamped.auto_archive_done_hours, 87_600);

    // Persisted out-of-range JSON also clamps on get_settings
    repo.set_meta(META_APP_SETTINGS_JSON, r#"{"autoArchiveDoneHours": 999999}"#)
        .expect("seed out-of-range autoArchiveDoneHours");
    assert_eq!(repo.get_settings().unwrap().auto_archive_done_hours, 87_600);
}

#[test]
fn set_sticky_always_on_top_enforces_click_through_invariant() {
    let repo = NoteRepository::open_in_memory().expect("in-memory repo");
    let id = Ulid::new().to_string();
    repo.upsert_sticky_window(&StickyWindowDto {
        id: id.clone(),
        target_type: "note".to_string(),
        target_id: Ulid::new().to_string(),
        skin_id: None,
        x: 100.0,
        y: 120.0,
        width: 280.0,
        height: 300.0,
        always_on_top: true,
        click_through: true,
        is_open: true,
        bound_app_id: None,
        bound_app_name: None,
    })
    .expect("upsert click-through sticky");

    // Attempting to unpin while click_through == true must keep always_on_top == true
    let still_pinned = repo
        .set_sticky_always_on_top(&id, false)
        .expect("set always_on_top false while click_through");
    assert!(still_pinned.click_through);
    assert!(
        still_pinned.always_on_top,
        "click_through sticky must remain always_on_top"
    );

    // After disabling click_through, unpinning succeeds normally
    repo.set_sticky_click_through(&id, false)
        .expect("disable click_through");
    let unpinned = repo
        .set_sticky_always_on_top(&id, false)
        .expect("unpin after disabling click_through");
    assert!(!unpinned.click_through);
    assert!(!unpinned.always_on_top);
}

#[test]
fn get_settings_normalizes_corrupt_skin_dock_side_and_mirror_fields() {
    let repo = NoteRepository::open_in_memory().expect("in-memory repo");
    repo.set_meta(
        META_APP_SETTINGS_JSON,
        r#"{
            "skinId": "   ",
            "dockSide": "bottom",
            "updateMirrorMode": "invalid-mode",
            "updateMirrorUrl": "http://insecure.example.test/mirror"
        }"#,
    )
    .expect("seed corrupt settings json");

    let sanitized = repo.get_settings().expect("read sanitized settings");
    assert_eq!(sanitized.skin_id, "auto");
    assert_eq!(sanitized.dock_side, "right");
    assert_eq!(sanitized.update_mirror_mode, "auto");
    assert_eq!(sanitized.update_mirror_url, "");

    repo.set_meta(
        META_APP_SETTINGS_JSON,
        r#"{
            "skinId": "  cloud-cat  ",
            "dockSide": " LEFT ",
            "updateMirrorMode": " CUSTOM ",
            "updateMirrorUrl": "https://mirror.example.test/gh"
        }"#,
    )
    .expect("seed untrimmed valid settings json");

    let normalized = repo.get_settings().expect("read normalized settings");
    assert_eq!(normalized.skin_id, "cloud-cat");
    assert_eq!(normalized.dock_side, "left");
    assert_eq!(normalized.update_mirror_mode, "custom");
    assert_eq!(
        normalized.update_mirror_url,
        "https://mirror.example.test/gh/"
    );
}

#[test]
fn export_notes_markdown_preserves_orphaned_group_notes_under_fallback_section() {
    let repo = NoteRepository::open_in_memory().expect("in-memory repo");
    let groups = repo.list_groups().expect("groups");
    let work_id = groups[0].id.clone();

    let normal = repo
        .create_note(CreateNoteInput {
            title: "正常分组备忘".to_string(),
            content: None,
            group_id: Some(work_id),
            remind_at: None,
            remind_repeat: None,
            is_private: None,
        })
        .expect("create normal note");
    let mut orphaned = repo
        .create_note(CreateNoteInput {
            title: "孤立分组备忘".to_string(),
            content: Some("绝不能在导出时静默丢失".to_string()),
            group_id: None,
            remind_at: None,
            remind_repeat: None,
            is_private: None,
        })
        .expect("create orphaned note");
    orphaned.group_id = Some("deleted-group-id".to_string());

    let md = crate::db::repository::render_markdown_export(&groups, &[normal, orphaned]);
    assert!(md.contains("## 工作 (#5AC8FA)"));
    assert!(md.contains("- [ ] **正常分组备忘**"));
    assert!(md.contains("## 未分组"));
    assert!(md.contains("- [ ] **孤立分组备忘**"));
    assert!(md.contains("  绝不能在导出时静默丢失"));
}

#[test]
fn repeat_reminder_rollover_handles_daily_weekdays_weekly_monthly_and_leap_year() {
    use crate::db::repository::compute_next_repeat_ms_with_offset;
    let tz = 8 * 3600; // UTC+8

    // Helper: local UTC+8 date/time to UTC epoch ms
    let ms = |y: i32, m: u32, d: u32, h: i64, min: i64| -> i64 {
        let y_adj = i64::from(y) - if m <= 2 { 1 } else { 0 };
        let era = y_adj.div_euclid(400);
        let yoe = (y_adj - era * 400) as u64;
        let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) as u64 + 2) / 5 + d as u64 - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        let days = era * 146_097 + doe as i64 - 719_468;
        (days * 86_400 + h * 3600 + min * 60 - tz) * 1000
    };

    // 1. Daily: 2026-12-26 09:30 -> 2026-12-27 09:30
    let base = ms(2026, 12, 26, 9, 30);
    assert_eq!(
        compute_next_repeat_ms_with_offset(base, "daily", base, tz),
        Some(ms(2026, 12, 27, 9, 30))
    );

    // 2. Weekdays: Friday 2026-12-25 17:30 -> Monday 2026-12-28 17:30 (skips Sat/Sun!)
    let fri = ms(2026, 12, 25, 17, 30);
    assert_eq!(
        compute_next_repeat_ms_with_offset(fri, "weekdays", fri, tz),
        Some(ms(2026, 12, 28, 17, 30))
    );

    // 3. Weekly: +7 days
    assert_eq!(
        compute_next_repeat_ms_with_offset(fri, "weekly", fri, tz),
        Some(ms(2027, 1, 1, 17, 30))
    );

    // 4. Monthly month-end clamp: Jan 31 -> Feb 28 (non-leap 2027) and Jan 31 -> Feb 29 (leap 2028)
    let jan31_2027 = ms(2027, 1, 31, 10, 0);
    assert_eq!(
        compute_next_repeat_ms_with_offset(jan31_2027, "monthly", jan31_2027, tz),
        Some(ms(2027, 2, 28, 10, 0))
    );
    let jan31_2028 = ms(2028, 1, 31, 10, 0);
    assert_eq!(
        compute_next_repeat_ms_with_offset(jan31_2028, "monthly", jan31_2028, tz),
        Some(ms(2028, 2, 29, 10, 0))
    );

    // 5. Overdue multi-day catch-up jumps strictly past now_ms
    let old = ms(2026, 12, 20, 9, 0);
    let now = ms(2026, 12, 26, 14, 0);
    assert_eq!(
        compute_next_repeat_ms_with_offset(old, "daily", now, tz),
        Some(ms(2026, 12, 27, 9, 0))
    );
}

#[test]
fn recurring_note_toggle_rolls_original_forward_and_records_today_checkin() {
    let repo = NoteRepository::open_in_memory().expect("in-memory repo");
    let t0 = 1_800_000_000_000_i64;
    let note = repo
        .create_note(CreateNoteInput {
            title: "每日写日报".to_string(),
            content: Some("记得同步进度".to_string()),
            group_id: None,
            remind_at: Some(t0),
            remind_repeat: Some("daily".to_string()),
            is_private: None,
        })
        .expect("create recurring note");
    assert_eq!(note.remind_repeat.as_deref(), Some("daily"));

    let rolled = repo
        .toggle_note_done_at(&note.id, t0 + 60_000)
        .expect("toggle recurring note");
    assert_eq!(rolled.id, note.id, "original note ID must stay intact");
    assert!(!rolled.is_done, "original recurring note stays undone for next cycle");
    assert_eq!(rolled.remind_repeat.as_deref(), Some("daily"));
    assert!(
        rolled.remind_at.unwrap() > t0 + 60_000,
        "remind_at must advance strictly past completion time"
    );

    let all = repo
        .list_notes(ListNotesQuery {
            include_archived: Some(true),
            ..Default::default()
        })
        .expect("list all notes");
    assert_eq!(all.len(), 2, "must have original rolled note + today check-in record");
    let checkin = all.iter().find(|n| n.id != note.id).expect("check-in copy");
    assert!(checkin.is_done);
    assert_eq!(checkin.done_at, Some(t0 + 60_000));
    assert_eq!(checkin.remind_repeat, None);
    assert_eq!(checkin.title, "每日写日报");
}

#[test]
fn trash_lifecycle_group_update_and_idempotent_backup_import_work() {
    use crate::db::UpdateGroupInput;
    let repo = NoteRepository::open_in_memory().expect("src repo");
    let groups = repo.list_groups().expect("groups");
    let work = &groups[0];

    // 1. Group rename & recolor
    let renamed = repo
        .update_group(UpdateGroupInput {
            id: work.id.clone(),
            name: Some("核心工作".to_string()),
            color: Some("#FF9500".to_string()),
        })
        .expect("update group");
    assert_eq!(renamed.name, "核心工作");
    assert_eq!(renamed.color, "#FF9500");
    assert!(repo
        .update_group(UpdateGroupInput {
            id: work.id.clone(),
            name: None,
            color: Some("not-a-color".to_string()),
        })
        .is_err());

    // 2. Trash list, restore, purge, empty & 30-day auto-expiry
    let n1 = repo
        .create_note(CreateNoteInput {
            title: "要还原的便签".to_string(),
            content: Some("<img data-zmemo-att=\"01kabc123456.webp\">".to_string()),
            group_id: Some(work.id.clone()),
            remind_at: None,
            remind_repeat: None,
            is_private: None,
        })
        .expect("create n1");
    let n2 = repo
        .create_note(CreateNoteInput {
            title: "要彻底删除的便签".to_string(),
            content: None,
            group_id: None,
            remind_at: None,
            remind_repeat: None,
            is_private: None,
        })
        .expect("create n2");

    repo.delete_note(&n1.id).expect("soft delete n1");
    repo.delete_note(&n2.id).expect("soft delete n2");
    let trash = repo.list_deleted_notes().expect("list trash");
    assert_eq!(trash.len(), 2);
    assert!(trash.iter().all(|n| n.deleted_at.is_some()));

    // Referenced attachments still include trash note's attachment before purge!
    let refs_before = repo.collect_referenced_attachments().expect("refs");
    assert!(refs_before.contains("01kabc123456.webp"));

    repo.restore_note(&n1.id).expect("restore n1");
    assert_eq!(repo.list_deleted_notes().expect("trash after restore").len(), 1);
    assert!(repo.purge_deleted_note(&n2.id).expect("purge n2"));
    assert_eq!(repo.list_deleted_notes().expect("trash after purge").len(), 0);

    // 3. Backup export -> preview -> idempotent ULID import into another DB
    let backup_json = repo.export_notes("json").expect("export json");
    let dst = NoteRepository::open_in_memory().expect("dst repo");
    let preview = dst.preview_notes_import(&backup_json).expect("preview");
    assert_eq!(preview.notes_to_add, 1);
    assert_eq!(preview.notes_skipped, 0);

    let res1 = dst.import_notes_json(&backup_json).expect("first import");
    assert_eq!(res1.notes_added, 1);
    assert_eq!(res1.notes_skipped, 0);

    // Second identical import is 100% idempotent (0 added, 0 updated, 1 skipped)
    let res2 = dst.import_notes_json(&backup_json).expect("second import");
    assert_eq!(res2.notes_added, 0);
    assert_eq!(res2.notes_updated, 0);
    assert_eq!(res2.notes_skipped, 1);
}

#[test]
fn clipboard_capture_settings_defaults_normalize_and_enforce_shortcut_uniqueness() {
    use crate::db::{AppSettingsDto, ERR_SHORTCUT_CONFLICT};

    let repo = NoteRepository::open_in_memory().expect("open in-memory repo");
    let initial = repo.get_settings().expect("default settings");
    assert_eq!(initial.clipboard_capture_shortcut, "Alt+Shift+V");
    assert_eq!(initial.clipboard_capture_mode, "drawer");

    // Legacy JSON without new fields migrates cleanly via serde defaults
    let legacy: AppSettingsDto = serde_json::from_str("{}").expect("deserialize legacy json");
    assert_eq!(legacy.clipboard_capture_shortcut, "Alt+Shift+V");
    assert_eq!(legacy.clipboard_capture_mode, "drawer");

    // Mode normalizes strictly to "drawer" or "sticky"
    let sticky_mode = repo
        .update_settings(UpdateSettingsInput {
            clipboard_capture_mode: Some("  STICKY ".to_string()),
            ..Default::default()
        })
        .expect("update mode to sticky");
    assert_eq!(sticky_mode.clipboard_capture_mode, "sticky");

    let fallback_mode = repo
        .update_settings(UpdateSettingsInput {
            clipboard_capture_mode: Some("unknown-mode".to_string()),
            ..Default::default()
        })
        .expect("normalize invalid mode");
    assert_eq!(fallback_mode.clipboard_capture_mode, "drawer");

    // Duplicate against drawer or click-through shortcut is rejected
    let dup_drawer = repo
        .update_settings(UpdateSettingsInput {
            clipboard_capture_shortcut: Some("alt+`".to_string()),
            ..Default::default()
        })
        .unwrap_err();
    assert_eq!(dup_drawer, ERR_SHORTCUT_CONFLICT);

    let dup_ct = repo
        .update_settings(UpdateSettingsInput {
            clipboard_capture_shortcut: Some("ALT+SHIFT+p".to_string()),
            ..Default::default()
        })
        .unwrap_err();
    assert_eq!(dup_ct, ERR_SHORTCUT_CONFLICT);

    // Clearing multiple shortcuts to empty is allowed
    let cleared = repo
        .update_settings(UpdateSettingsInput {
            click_through_shortcut: Some("".to_string()),
            clipboard_capture_shortcut: Some("   ".to_string()),
            ..Default::default()
        })
        .expect("clear shortcuts");
    assert_eq!(cleared.click_through_shortcut, "");
    assert_eq!(cleared.clipboard_capture_shortcut, "");
}

#[test]
fn note_is_private_persists_through_create_update_and_list() {
    let repo = NoteRepository::open_in_memory().expect("in-memory repo");

    // Default when omitted is false
    let public_note = repo
        .create_note(CreateNoteInput {
            title: "公开便签".to_string(),
            content: Some("普通内容".to_string()),
            group_id: None,
            remind_at: None,
            remind_repeat: None,
            is_private: None,
        })
        .expect("create default public note");
    assert!(!public_note.is_private);

    // Explicit is_private = Some(true) persists on create
    let private_note = repo
        .create_note(CreateNoteInput {
            title: "隐私账号信息".to_string(),
            content: Some("仅自己可见".to_string()),
            group_id: None,
            remind_at: None,
            remind_repeat: None,
            is_private: Some(true),
        })
        .expect("create private note");
    assert!(private_note.is_private);
    assert!(repo
        .get_note(&private_note.id)
        .expect("get private note")
        .expect("exists")
        .is_private);

    // Toggle false -> true via update_note
    let toggled_on = repo
        .update_note(UpdateNoteInput {
            id: public_note.id.clone(),
            is_private: Some(true),
            expected_version: Some(public_note.version),
            base_is_private: Some(false),
            ..Default::default()
        })
        .expect("enable privacy");
    assert!(toggled_on.is_private);
    assert_eq!(toggled_on.version, 2);

    // Toggle true -> false via update_note
    let toggled_off = repo
        .update_note(UpdateNoteInput {
            id: private_note.id.clone(),
            is_private: Some(false),
            expected_version: Some(private_note.version),
            base_is_private: Some(true),
            ..Default::default()
        })
        .expect("disable privacy");
    assert!(!toggled_off.is_private);
    assert_eq!(toggled_off.version, 2);

    let listed = repo
        .list_notes(ListNotesQuery::default())
        .expect("list notes");
    let listed_public = listed.iter().find(|n| n.id == public_note.id).unwrap();
    let listed_private = listed.iter().find(|n| n.id == private_note.id).unwrap();
    assert!(listed_public.is_private);
    assert!(!listed_private.is_private);
}

#[test]
fn note_is_private_optimistic_lock_detects_conflict_and_merges_unrelated_fields() {
    let repo = NoteRepository::open_in_memory().expect("in-memory repo");
    let created = repo
        .create_note(CreateNoteInput {
            title: "初始标题".to_string(),
            content: Some("初始内容".to_string()),
            group_id: None,
            remind_at: None,
            remind_repeat: None,
            is_private: Some(false),
        })
        .expect("create note");
    assert_eq!(created.version, 1);
    assert!(!created.is_private);

    // Window A updates only title (v1 -> v2)
    let after_title = repo
        .update_note(UpdateNoteInput {
            id: created.id.clone(),
            title: Some("窗口A修改后的标题".to_string()),
            expected_version: Some(1),
            base_title: Some("初始标题".to_string()),
            ..Default::default()
        })
        .expect("window A title update");
    assert_eq!(after_title.version, 2);

    // Window B (stale v1) updates only is_private with accurate base_is_private=false -> merges cleanly
    let merged_private = repo
        .update_note(UpdateNoteInput {
            id: created.id.clone(),
            is_private: Some(true),
            expected_version: Some(1),
            base_is_private: Some(false),
            ..Default::default()
        })
        .expect("non-conflicting privacy toggle should merge");
    assert_eq!(merged_private.version, 3);
    assert_eq!(merged_private.title, "窗口A修改后的标题");
    assert!(merged_private.is_private);

    // Window C (stale v2, where is_private was false) tries to write is_private=false while remote is now true -> conflict!
    let conflict_err = repo
        .update_note(UpdateNoteInput {
            id: created.id.clone(),
            is_private: Some(false),
            expected_version: Some(2),
            base_is_private: Some(false),
            ..Default::default()
        })
        .expect_err("concurrent privacy state modification must conflict");
    assert!(
        conflict_err.starts_with("NOTE_CONFLICT:"),
        "expected NOTE_CONFLICT prefix, got: {conflict_err}"
    );
    assert!(
        conflict_err.contains("隐私状态"),
        "expected conflict message to mention 隐私状态, got: {conflict_err}"
    );

    // Verify stored note remains untouched after conflict rejection
    let reloaded = repo
        .get_note(&created.id)
        .expect("get note")
        .expect("exists");
    assert_eq!(reloaded.version, 3);
    assert!(reloaded.is_private);
}

#[test]
fn json_backup_export_and_import_preserves_is_private_roundtrip() {
    let src = NoteRepository::open_in_memory().expect("src repo");
    let secret = src
        .create_note(CreateNoteInput {
            title: "隐私备忘条目".to_string(),
            content: Some("敏感正文".to_string()),
            group_id: None,
            remind_at: None,
            remind_repeat: None,
            is_private: Some(true),
        })
        .expect("create private note");
    let normal = src
        .create_note(CreateNoteInput {
            title: "公开备忘条目".to_string(),
            content: Some("公开正文".to_string()),
            group_id: None,
            remind_at: None,
            remind_repeat: None,
            is_private: Some(false),
        })
        .expect("create public note");

    let json_raw = src.export_notes("json").expect("export json");
    let parsed: Value = serde_json::from_str(&json_raw).expect("valid json");
    let exported_notes = parsed["notes"].as_array().expect("notes array");
    let exported_secret = exported_notes
        .iter()
        .find(|n| n["id"] == secret.id)
        .expect("exported secret note");
    let exported_normal = exported_notes
        .iter()
        .find(|n| n["id"] == normal.id)
        .expect("exported normal note");
    assert_eq!(exported_secret["isPrivate"], Value::Bool(true));
    assert_eq!(exported_normal["isPrivate"], Value::Bool(false));

    // Import into clean destination DB and verify lossless is_private roundtrip
    let dst = NoteRepository::open_in_memory().expect("dst repo");
    let import_res = dst.import_notes_json(&json_raw).expect("import json");
    assert_eq!(import_res.notes_added, 2);

    let imported_secret = dst
        .get_note(&secret.id)
        .expect("get imported secret")
        .expect("secret exists");
    let imported_normal = dst
        .get_note(&normal.id)
        .expect("get imported normal")
        .expect("normal exists");
    assert!(imported_secret.is_private);
    assert!(!imported_normal.is_private);

    // Flip privacy on source (bumping version) and re-import to verify update path preserves is_private
    src.update_note(UpdateNoteInput {
        id: normal.id.clone(),
        is_private: Some(true),
        ..Default::default()
    })
    .expect("flip normal to private");
    let json_v2 = src.export_notes("json").expect("export json v2");
    let update_res = dst.import_notes_json(&json_v2).expect("re-import json v2");
    assert_eq!(update_res.notes_updated, 1);
    assert!(dst
        .get_note(&normal.id)
        .expect("get updated normal")
        .expect("exists")
        .is_private);
}

#[test]
fn legacy_notes_table_without_is_private_migrates_idempotently() {
    let temp_dir = std::env::temp_dir().join(format!("zmemo_legacy_private_{}", Ulid::new()));
    let db_path = temp_dir.join("zmemo.db");
    std::fs::create_dir_all(&temp_dir).expect("create temp dir");

    let legacy_note_id = Ulid::new().to_string();
    let legacy_device_id = Ulid::new().to_string();
    {
        let conn = rusqlite::Connection::open(&db_path).expect("open legacy sqlite");
        conn.execute_batch(
            "
            CREATE TABLE groups (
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
            CREATE TABLE notes (
                id TEXT PRIMARY KEY,
                group_id TEXT REFERENCES groups(id) ON DELETE SET NULL,
                title TEXT NOT NULL,
                content TEXT NOT NULL DEFAULT '',
                is_done INTEGER NOT NULL DEFAULT 0,
                done_at INTEGER,
                is_pinned INTEGER NOT NULL DEFAULT 0,
                is_menubar_pinned INTEGER NOT NULL DEFAULT 0,
                is_archived INTEGER NOT NULL DEFAULT 0,
                sort_order REAL NOT NULL,
                remind_at INTEGER,
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL,
                deleted_at INTEGER,
                version INTEGER NOT NULL DEFAULT 1,
                device_id TEXT NOT NULL,
                sync_status TEXT NOT NULL DEFAULT 'pending'
            );
            ",
        )
        .expect("create legacy notes table without is_private");
        conn.execute(
            "INSERT INTO notes
                (id, group_id, title, content, is_done, done_at, is_pinned, is_menubar_pinned, is_archived, sort_order, remind_at, created_at, updated_at, deleted_at, version, device_id, sync_status)
             VALUES (?1, NULL, '老版本便签', '历史正文', 0, NULL, 0, 0, 0, 1000.0, NULL, 1700000000000, 1700000000000, NULL, 1, ?2, 'synced')",
            rusqlite::params![legacy_note_id, legacy_device_id],
        )
        .expect("insert legacy note");
    }

    // First open runs init_schema migration adding is_private DEFAULT 0
    {
        let repo = NoteRepository::open(&db_path).expect("open and migrate legacy db");
        let migrated = repo
            .get_note(&legacy_note_id)
            .expect("query migrated note")
            .expect("legacy note preserved");
        assert_eq!(migrated.title, "老版本便签");
        assert!(!migrated.is_private, "legacy notes must default to is_private = false");

        let updated = repo
            .update_note(UpdateNoteInput {
                id: legacy_note_id.clone(),
                is_private: Some(true),
                ..Default::default()
            })
            .expect("mark migrated note private");
        assert!(updated.is_private);
    }

    // Reopening runs init_schema a second time to verify idempotency
    {
        let repo = NoteRepository::open(&db_path).expect("reopen migrated db idempotently");
        let persisted = repo
            .get_note(&legacy_note_id)
            .expect("query after reopen")
            .expect("exists");
        assert!(persisted.is_private);
    }

    let _ = std::fs::remove_dir_all(&temp_dir);
}

#[test]
fn custom_pet_pack_id_validation_persistence_and_auto_width_extension() {
    use crate::db::{
        auto_pet_width_for_id, is_valid_pet_id, is_valid_pet_pack_id, parse_custom_pet_pack_id,
        resolve_pet_sprite_width, resolve_pet_window_size,
    };

    // Valid custom pack IDs
    for valid_pack in ["my-cat", "shiba_01", "a", "0pet-pack_9"] {
        assert!(is_valid_pet_pack_id(valid_pack), "should allow {valid_pack}");
        let pet_id = format!("custom:{valid_pack}");
        assert_eq!(parse_custom_pet_pack_id(&pet_id), Some(valid_pack));
        assert!(is_valid_pet_id(&pet_id), "should allow {pet_id}");
        assert_eq!(auto_pet_width_for_id(&pet_id), 100.0);
        assert_eq!(resolve_pet_sprite_width("auto", &pet_id), 100.0);
        assert_eq!(resolve_pet_window_size(auto_pet_width_for_id(&pet_id)), 204.0);
    }

    // Invalid pack IDs & legacy invalid pet IDs must remain strictly rejected
    for invalid_pack in [
        "",
        "auto",
        "none",
        "cat",
        "puppy",
        "pixel",
        "xiaoman",
        "-leading-dash",
        "_leading_under",
        "UpperCase",
        "has space",
        "../escape",
        "dir/sub",
        "pack:nested",
        &"a".repeat(49),
    ] {
        assert!(
            !is_valid_pet_pack_id(invalid_pack),
            "should reject pack id '{invalid_pack}'"
        );
        let pet_id = format!("custom:{invalid_pack}");
        assert_eq!(parse_custom_pet_pack_id(&pet_id), None);
        assert!(!is_valid_pet_id(&pet_id), "should reject pet id '{pet_id}'");
    }

    // Existing non-custom unknown IDs stay rejected
    assert!(!is_valid_pet_id("dragon"));
    assert!(!is_valid_pet_id("unknown-pet"));
    assert!(!is_valid_pet_id("custom:"));

    // Persistence in NoteRepository accepts valid custom:<pack-id> and rejects malformed ones
    let repo = NoteRepository::open_in_memory().expect("open in-memory repo");
    let updated = repo
        .update_settings(UpdateSettingsInput {
            pet_id: Some("custom:my-cat_01".to_string()),
            ..Default::default()
        })
        .expect("persist valid custom pet_id");
    assert_eq!(updated.pet_id, "custom:my-cat_01");
    assert_eq!(repo.get_settings().expect("reload").pet_id, "custom:my-cat_01");

    for bad_pet_id in ["dragon", "unknown-pet", "custom:../evil", "custom:cat", "custom:BadCaps"] {
        assert!(
            repo.update_settings(UpdateSettingsInput {
                pet_id: Some(bad_pet_id.to_string()),
                ..Default::default()
            })
            .is_err(),
            "repo should reject invalid pet_id '{bad_pet_id}'"
        );
    }

    // Legacy/corrupt persisted custom petId falls back to "auto" on read
    repo.set_meta(
        META_APP_SETTINGS_JSON,
        r#"{"onboardingDone":true,"petId":"custom:../bad","petInteractive":true}"#,
    )
    .expect("seed bad custom petId");
    assert_eq!(repo.get_settings().expect("fallback read").pet_id, "auto");

    // Concrete species resolution for custom packs stays stably mapped to "cat" across skins
    assert_eq!(
        crate::window::pet_memory::resolve_concrete_species("custom:my-cat", "pixel-pet"),
        Some("cat")
    );
    assert_eq!(
        crate::window::pet_memory::resolve_concrete_species("custom:my-cat", "creamy-puppy"),
        Some("cat")
    );
}

#[test]
fn last_seen_version_defaults_persists_normalizes_and_keeps_legacy_compat() {
    let repo = NoteRepository::open_in_memory().expect("open in-memory repo");
    assert_eq!(repo.get_settings().expect("fresh").last_seen_version, None);

    // Legacy settings JSON without lastSeenVersion stays None cleanly
    repo.set_meta(
        META_APP_SETTINGS_JSON,
        r#"{"onboardingDone":true,"petId":"auto"}"#,
    )
    .expect("seed legacy json");
    assert_eq!(repo.get_settings().expect("legacy read").last_seen_version, None);

    // Normalizes leading `v` and whitespace
    let updated = repo
        .update_settings(UpdateSettingsInput {
            last_seen_version: Some(" v0.4.2 ".to_string()),
            ..Default::default()
        })
        .expect("update last_seen_version");
    assert_eq!(updated.last_seen_version.as_deref(), Some("0.4.2"));
    assert_eq!(
        repo.get_settings().expect("reloaded").last_seen_version.as_deref(),
        Some("0.4.2")
    );

    // Invalid/empty value clears cleanly to None
    let cleared = repo
        .update_settings(UpdateSettingsInput {
            last_seen_version: Some("   ".to_string()),
            ..Default::default()
        })
        .expect("clear last_seen_version");
    assert_eq!(cleared.last_seen_version, None);
}

#[test]
fn find_duplicate_active_note_normalizes_crlf_ignores_archived_and_deleted_and_returns_newest() {
    let repo = NoteRepository::open_in_memory().expect("open in-memory repo");

    // Seed an active note with LF content
    let first = repo
        .create_note(CreateNoteInput {
            title: "剪贴板会议纪要".to_string(),
            content: Some("第一行\n第二行".to_string()),
            group_id: None,
            remind_at: None,
            remind_repeat: None,
            is_private: None,
        })
        .expect("create first note");

    // Exact match + CRLF + surrounding whitespace should hit
    let hit = repo
        .find_duplicate_active_note("  剪贴板会议纪要  ", "\r\n第一行\r\n第二行  \r\n")
        .expect("find duplicate")
        .expect("should match first note");
    assert_eq!(hit.id, first.id);

    // Different content with same title must not match
    assert!(repo
        .find_duplicate_active_note("剪贴板会议纪要", "第一行\n第三行")
        .expect("query different content")
        .is_none());

    // Archived note must NOT be treated as an active duplicate
    repo.set_note_archived(&first.id, true).expect("archive first");
    assert!(repo
        .find_duplicate_active_note("剪贴板会议纪要", "第一行\n第二行")
        .expect("query archived")
        .is_none());

    // Unarchive then soft-delete: deleted note must NOT be treated as duplicate
    repo.set_note_archived(&first.id, false).expect("unarchive first");
    repo.delete_note(&first.id).expect("delete first");
    assert!(repo
        .find_duplicate_active_note("剪贴板会议纪要", "第一行\n第二行")
        .expect("query deleted")
        .is_none());

    // Restore makes it matchable again
    repo.restore_note(&first.id).expect("restore first");
    let restored_hit = repo
        .find_duplicate_active_note("剪贴板会议纪要", "第一行\n第二行")
        .expect("query restored")
        .expect("restored note should match");
    assert_eq!(restored_hit.id, first.id);

    // When multiple active duplicates exist, return the newest one by updated_at
    std::thread::sleep(std::time::Duration::from_millis(5));
    let newer = repo
        .create_note(CreateNoteInput {
            title: "剪贴板会议纪要".to_string(),
            content: Some("第一行\r\n第二行".to_string()),
            group_id: None,
            remind_at: None,
            remind_repeat: None,
            is_private: None,
        })
        .expect("create newer duplicate");
    let newest_hit = repo
        .find_duplicate_active_note("剪贴板会议纪要", "第一行\n第二行")
        .expect("query newest")
        .expect("should return newest duplicate");
    assert_eq!(newest_hit.id, newer.id);
}

#[test]
fn list_recent_active_attachment_notes_filters_active_only_and_respects_limit() {
    let repo = NoteRepository::open_in_memory().expect("open in-memory repo");

    let plain = repo
        .create_note(CreateNoteInput {
            title: "普通文本".to_string(),
            content: Some("不含附件".to_string()),
            group_id: None,
            remind_at: None,
            remind_repeat: None,
            is_private: None,
        })
        .expect("plain");
    let att_active = repo
        .create_note(CreateNoteInput {
            title: "截图1".to_string(),
            content: Some("<p><img data-zmemo-att=\"01active00001.png\"></p>".to_string()),
            group_id: None,
            remind_at: None,
            remind_repeat: None,
            is_private: None,
        })
        .expect("att_active");
    let att_archived = repo
        .create_note(CreateNoteInput {
            title: "截图2".to_string(),
            content: Some("<p><img data-zmemo-att=\"01archived002.png\"></p>".to_string()),
            group_id: None,
            remind_at: None,
            remind_repeat: None,
            is_private: None,
        })
        .expect("att_archived");
    repo.set_note_archived(&att_archived.id, true).expect("archive");
    let att_deleted = repo
        .create_note(CreateNoteInput {
            title: "截图3".to_string(),
            content: Some("<p><img data-zmemo-att=\"01deleted0003.png\"></p>".to_string()),
            group_id: None,
            remind_at: None,
            remind_repeat: None,
            is_private: None,
        })
        .expect("att_deleted");
    repo.delete_note(&att_deleted.id).expect("delete");

    let listed = repo
        .list_recent_active_attachment_notes(16)
        .expect("list active attachment notes");
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].id, att_active.id);
    assert_ne!(listed[0].id, plain.id);
}
