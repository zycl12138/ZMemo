use serde_json::Value;
use ulid::Ulid;

use crate::db::schema::{META_APP_SETTINGS_JSON, META_ONBOARDING_PENDING};
use crate::db::{
    CreateGroupInput, CreateNoteInput, ListNotesQuery, NoteRepository, StickyWindowDto,
    UpdateNoteInput, UpdateSettingsInput,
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
        })
        .expect("create old_done");
    let recent_done = repo
        .create_note(CreateNoteInput {
            title: "刚完成".to_string(),
            content: None,
            group_id: None,
            remind_at: None,
        })
        .expect("create recent_done");
    let still_open = repo
        .create_note(CreateNoteInput {
            title: "未完成".to_string(),
            content: None,
            group_id: None,
            remind_at: None,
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
        })
        .expect("create n1");
    let n2 = repo
        .create_note(CreateNoteInput {
            title: "第二条重点".to_string(),
            content: None,
            group_id: None,
            remind_at: None,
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
    assert_eq!(defaults.global_shortcut, "Alt+Space");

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
        is_open: true,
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
}
