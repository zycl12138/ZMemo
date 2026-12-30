use tauri::{AppHandle, State};

use crate::db::{
    AppSettingsDto, CreateNoteInput, CustomPetPackDto, CustomPetPacksListDto,
    DeleteCustomPetPackResultDto, DesktopPetStateDto, HookJumpResultDto, ImportPetPackInput,
    InWindowPetHostDto, NoteDto, PetMenuLayoutDto,
};
use crate::pet_packs;
use crate::state::AppState;
use crate::window::hub;
use crate::window::pet;
use crate::window::pet_agent_hooks::{
    self, DetectedAgentHookDto, ToggleLocalAgentHookResultDto,
};
use crate::window::pet_expedition::{self, ExpeditionRoutesDto};
use crate::window::pet_hook::{self, PetHookStatusDto};
use crate::window::pet_input::PetHitRegion;
use crate::window::pet_memory::{
    self, PetLifePollResultDto, PetMealFeedResultDto, PetMemorySummaryDto, UpdatePetDatesInput,
};
use crate::window::pet_rpg::{
    self, MysteryBoxRewardDto, PetBackupExportDto, PetBackupFileExportDto, PetCatalogDto,
    PetRpgStateDto,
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
pub fn pet_set_hit_regions(app: AppHandle, regions: Vec<PetHitRegion>) -> Result<(), String> {
    pet::pet_set_hit_regions(&app, regions)
}

#[tauri::command]
pub fn pet_set_menu_open(app: AppHandle, open: bool) -> Result<Option<PetMenuLayoutDto>, String> {
    pet::pet_set_menu_open(&app, open)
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

#[tauri::command]
pub fn get_pet_rpg_state(app: AppHandle) -> Result<PetRpgStateDto, String> {
    pet_rpg::get_pet_rpg_state(&app)
}

#[tauri::command]
pub fn get_pet_catalog() -> PetCatalogDto {
    pet_rpg::get_catalog()
}

#[tauri::command]
pub async fn pet_open_hub(app: AppHandle, tab: Option<String>) -> Result<(), String> {
    hub::open_pet_hub_window(app, tab).await
}

#[tauri::command]
pub fn pet_set_focus_mode(app: AppHandle, mode: String) -> Result<AppSettingsDto, String> {
    pet::pet_set_focus_mode(&app, &mode)
}

#[tauri::command]
pub fn pet_feed_item(app: AppHandle, item_id: Option<String>) -> Result<PetRpgStateDto, String> {
    pet_rpg::pet_feed_item(&app, item_id)
}

#[tauri::command]
pub fn pet_buy_item(app: AppHandle, item_id: String) -> Result<PetRpgStateDto, String> {
    pet_rpg::pet_buy_item(&app, item_id)
}

#[tauri::command]
pub fn pet_open_mystery_box(app: AppHandle) -> Result<MysteryBoxRewardDto, String> {
    pet_rpg::pet_open_mystery_box(&app)
}

#[tauri::command]
pub fn pet_start_pomodoro(
    app: AppHandle,
    minutes: u32,
    note_id: Option<String>,
    note_title: Option<String>,
) -> Result<PetRpgStateDto, String> {
    pet_rpg::pet_start_pomodoro(&app, minutes, note_id, note_title)
}

#[tauri::command]
pub fn pet_cancel_pomodoro(app: AppHandle) -> Result<PetRpgStateDto, String> {
    pet_rpg::pet_cancel_pomodoro(&app)
}

#[tauri::command]
pub fn pet_complete_pomodoro_note(
    app: AppHandle,
    note_id: Option<String>,
) -> Result<PetRpgStateDto, String> {
    pet_rpg::pet_complete_pomodoro_note(&app, note_id)
}

#[tauri::command]
pub fn get_pet_expedition_routes() -> ExpeditionRoutesDto {
    pet_expedition::get_expedition_routes()
}

#[tauri::command]
pub fn pet_start_expedition(app: AppHandle, route_id: String) -> Result<PetRpgStateDto, String> {
    pet_rpg::pet_start_expedition(&app, route_id)
}

#[tauri::command]
pub fn pet_settle_expedition(app: AppHandle) -> Result<PetRpgStateDto, String> {
    pet_rpg::pet_settle_expedition(&app)
}

#[tauri::command]
pub fn pet_toggle_prop(app: AppHandle, prop_id: String) -> Result<PetRpgStateDto, String> {
    pet_rpg::pet_toggle_prop(&app, prop_id)
}

#[tauri::command]
pub fn get_pet_hook_status() -> PetHookStatusDto {
    pet_hook::get_pet_hook_status()
}

#[tauri::command]
pub fn pet_clear_hook_agent(app: AppHandle, agent_id: Option<String>) -> PetHookStatusDto {
    pet_hook::clear_hook_agent(&app, agent_id)
}

#[tauri::command]
pub fn pet_test_hook_event(
    app: AppHandle,
    agent_id: String,
    label: String,
    state: String,
    note: Option<String>,
) -> Result<PetHookStatusDto, String> {
    pet_hook::inject_test_hook_event(&app, agent_id, label, state, note)
}

#[tauri::command]
pub fn pet_jump_to_hook_agent(agent_id: Option<String>) -> HookJumpResultDto {
    pet_hook::jump_to_hook_agent(agent_id.as_deref())
}

#[tauri::command]
pub fn pet_scan_local_agents(app: AppHandle) -> Result<Vec<DetectedAgentHookDto>, String> {
    pet_agent_hooks::scan_local_agents(&app)
}

#[tauri::command]
pub fn pet_toggle_local_agent_hook(
    app: AppHandle,
    agent_id: String,
    enabled: bool,
) -> Result<ToggleLocalAgentHookResultDto, String> {
    pet_agent_hooks::toggle_local_agent_hook(&app, &agent_id, enabled)
}

#[tauri::command]
pub fn pet_claim_micro_event(
    app: AppHandle,
    event_id: String,
) -> Result<PetRpgStateDto, String> {
    pet::pet_claim_micro_event(&app, event_id)
}

#[tauri::command]
pub fn pet_export_backup(app: AppHandle) -> Result<PetBackupExportDto, String> {
    pet_rpg::pet_export_backup(&app)
}

#[tauri::command]
pub fn pet_save_backup_file(app: AppHandle) -> Result<PetBackupFileExportDto, String> {
    pet_rpg::pet_save_backup_file(&app)
}

#[tauri::command]
pub fn pet_import_backup(app: AppHandle, json: String) -> Result<PetRpgStateDto, String> {
    pet_rpg::pet_import_backup(&app, json)
}

#[tauri::command]
pub async fn list_custom_pet_packs(app: AppHandle) -> Result<CustomPetPacksListDto, String> {
    tauri::async_runtime::spawn_blocking(move || pet_packs::list_custom_pet_packs(&app))
        .await
        .map_err(|e| format!("failed to join list_custom_pet_packs task: {e}"))?
}

#[tauri::command]
pub async fn import_custom_pet_pack(
    app: AppHandle,
    input: ImportPetPackInput,
) -> Result<CustomPetPackDto, String> {
    tauri::async_runtime::spawn_blocking(move || pet_packs::import_custom_pet_pack(&app, input))
        .await
        .map_err(|e| format!("failed to join import_custom_pet_pack task: {e}"))?
}

#[tauri::command]
pub async fn delete_custom_pet_pack(
    app: AppHandle,
    pack_id: String,
) -> Result<DeleteCustomPetPackResultDto, String> {
    tauri::async_runtime::spawn_blocking(move || pet_packs::delete_custom_pet_pack(&app, pack_id))
        .await
        .map_err(|e| format!("failed to join delete_custom_pet_pack task: {e}"))?
}

#[tauri::command]
pub fn open_pet_packs_dir(app: AppHandle) -> Result<String, String> {
    pet_packs::open_pet_packs_dir(&app)
}

#[tauri::command]
pub fn pet_quick_note_from_drop(
    app: AppHandle,
    state: State<'_, AppState>,
    text: String,
) -> Result<NoteDto, String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err("dropped text cannot be empty".to_string());
    }

    let mut lines = trimmed.lines();
    let first_line = lines.next().unwrap_or(trimmed).trim();
    let rest: String = lines.collect::<Vec<_>>().join("\n");
    let (title, content) = if first_line.chars().count() > 120 {
        let short_title: String = first_line.chars().take(120).collect();
        let full_body = if rest.trim().is_empty() {
            trimmed.to_string()
        } else {
            format!("{first_line}\n{rest}")
        };
        (short_title, Some(full_body))
    } else if !rest.trim().is_empty() {
        (first_line.to_string(), Some(rest.trim().to_string()))
    } else {
        (first_line.to_string(), None)
    };

    let note = state.repo.create_note(CreateNoteInput {
        title: title.clone(),
        content,
        group_id: None,
        remind_at: None,
        remind_repeat: None,
        is_private: None,
    })?;
    pet_memory::record_reliable_activity(&app);
    pet_rpg::record_note_created(&app);
    crate::commands::notes::notify_notes_changed(&app, "note-created");
    pet::notify_pet_quick_note_created(&app, &title);
    Ok(note)
}
