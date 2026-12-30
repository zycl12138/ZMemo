use std::collections::HashMap;
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use crate::db::schema::META_PET_RPG_JSON;
use crate::db::{now_ms, NoteRepository, PetSignalPayload};
use crate::state::AppState;
use crate::window::drawer::DRAWER_LABEL;
use crate::window::hub::HUB_LABEL;
use crate::window::pet::{DESKTOP_PET_LABEL, EVENT_PET_SIGNAL};
use crate::window::pet_expedition::{
    find_expedition_route, pick_story_for_route, ActiveExpeditionDto, ExpeditionRouteDto,
    PetPostcardDto, EXPEDITION_MIN_HUNGER, MAX_POSTCARDS,
};
use crate::window::pet_memory::{self, PetMemoryStore};

pub const EVENT_PET_RPG_CHANGED: &str = "zmemo://pet-rpg-changed";
pub const SCHEMA_VERSION: u32 = 1;
pub const PET_BACKUP_KIND: &str = "zmemo-pet-backup";
pub const PET_BACKUP_SCHEMA_VERSION: u32 = 1;
pub const PET_BACKUP_MAX_BYTES: usize = 512 * 1024;
pub const CHARGE_CYCLE_TARGET: i64 = 500;
pub const BOX_CYCLE_TARGET: i64 = 3000;
pub const MAX_PENDING_BOXES: u32 = 9;
pub const MAX_ACTIVE_PROPS: usize = 2;
pub const FREE_SNACK_ID: &str = "basic-biscuit";
pub const AUTO_FEEDER_ID: &str = "auto-feeder";
pub const LUCKY_BONSAI_ID: &str = "lucky-bonsai";
pub const TREASURE_CHARM_ID: &str = "treasure-charm";
/// Passive coin drip from `lucky-bonsai`: +3 coins per full online hour, capped at 24 per burst.
pub const BONSAI_TICK_MS: i64 = 3_600_000;
pub const BONSAI_COINS_PER_HOUR: i64 = 3;
pub const BONSAI_MAX_COINS_PER_BURST: i64 = 24;
/// Auto-feeder triggers when online hunger drops below 30.
pub const AUTO_FEEDER_HUNGER_THRESHOLD: i32 = 30;

/// Hunger decays `-6/hour` ONLY while the app is online (`1` point per 10 minutes).
pub const HUNGER_TICK_MS: i64 = 600_000;
/// Energy recovers `+15/hour` while idle & offline (`1` point per 4 minutes).
pub const ENERGY_TICK_MS: i64 = 240_000;
/// Minimum interval between non-transactional SQLite flushes when `dirty` (5 minutes).
pub const FLUSH_THROTTLE_MS: i64 = 5 * 60 * 1000;
/// Anti-spam cap for zero-permission mouse movement charge per 60 seconds.
pub const MOUSE_CHARGE_WINDOW_MS: i64 = 60_000;
pub const MOUSE_CHARGE_MAX_PER_MIN: i64 = 20;

const NOTE_CREATED_CHARGE: i64 = 35;
const NOTE_COMPLETED_CHARGE: i64 = 55;
const POMODORO_COMPLETED_CHARGE: i64 = 250;
const POMODORO_PARTIAL_MIN_MS: i64 = 5 * 60 * 1000;

const CATALOG_JSON: &str = include_str!("../../data/pet/items.json");

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PetCatalogItemDto {
    pub id: String,
    pub name: String,
    pub category: String,
    pub price: i64,
    pub icon: String,
    pub description: String,
    #[serde(default)]
    pub hunger_delta: i32,
    #[serde(default)]
    pub mood_delta: i32,
    #[serde(default)]
    pub energy_delta: i32,
    #[serde(default)]
    pub bond_delta: i32,
    #[serde(default = "default_max_owned")]
    pub max_owned: u32,
}

fn default_max_owned() -> u32 {
    99
}

pub fn catalog_items() -> &'static [PetCatalogItemDto] {
    static CATALOG: OnceLock<Vec<PetCatalogItemDto>> = OnceLock::new();
    CATALOG.get_or_init(|| {
        serde_json::from_str::<Vec<PetCatalogItemDto>>(CATALOG_JSON).unwrap_or_default()
    })
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PetCatalogDto {
    pub items: Vec<PetCatalogItemDto>,
}

pub fn get_catalog() -> PetCatalogDto {
    PetCatalogDto {
        items: catalog_items().to_vec(),
    }
}

pub fn find_catalog_item(item_id: &str) -> Option<&'static PetCatalogItemDto> {
    let trimmed = item_id.trim();
    catalog_items().iter().find(|item| item.id == trimmed)
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PetPomodoroDto {
    #[serde(default)]
    pub active: bool,
    #[serde(default)]
    pub duration_minutes: u32,
    #[serde(default)]
    pub started_at_ms: i64,
    #[serde(default)]
    pub ends_at_ms: i64,
    #[serde(default)]
    pub note_id: Option<String>,
    #[serde(default)]
    pub note_title: Option<String>,
    #[serde(default)]
    pub just_completed_note_id: Option<String>,
    #[serde(default)]
    pub just_completed_note_title: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PetRpgStateDto {
    pub schema_version: u32,
    pub level: u32,
    pub xp: i64,
    pub xp_for_next_level: i64,
    pub bond: i64,
    pub coins: i64,
    pub hunger: i32,
    pub mood_score: i32,
    pub energized: bool,
    pub energy: i32,
    pub charge_progress: i64,
    pub charge_cycle_target: i64,
    pub box_cycle_progress: i64,
    pub box_cycle_target: i64,
    pub pending_boxes: u32,
    pub inventory: HashMap<String, u32>,
    pub active_props: Vec<String>,
    pub pomodoro: PetPomodoroDto,
    pub total_pomodoro_minutes: i64,
    pub total_pomodoro_count: u32,
    pub total_boxes_opened: u32,
    #[serde(default)]
    pub active_expedition: Option<ActiveExpeditionDto>,
    #[serde(default)]
    pub postcards: Vec<PetPostcardDto>,
    #[serde(default)]
    pub total_expeditions: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MysteryBoxRewardDto {
    pub reward_label: String,
    pub coins_added: i64,
    pub item_id: Option<String>,
    pub item_name: Option<String>,
    pub state: PetRpgStateDto,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PetBackupSummaryDto {
    pub level: u32,
    pub bond: i64,
    pub coins: u64,
    pub postcards_count: usize,
    pub companion_species_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PetBackupExportDto {
    pub json: String,
    pub file_name: String,
    pub summary: PetBackupSummaryDto,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PetBackupFileExportDto {
    pub file_path: String,
    pub file_name: String,
    pub summary: PetBackupSummaryDto,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PetBackupEnvelope {
    pub schema_version: u32,
    pub kind: String,
    #[serde(default)]
    pub exported_at_ms: i64,
    pub pet_rpg: PetRpgStore,
    #[serde(default)]
    pub pet_memory: Option<PetMemoryStore>,
    #[serde(default)]
    pub pet_affection: Option<i64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PetRpgPetSnapshot {
    pub pending_boxes: u32,
    pub pomodoro_active: bool,
    pub pomodoro_ends_at_ms: i64,
    pub pomodoro_note_id: Option<String>,
    pub pomodoro_note_title: Option<String>,
    pub bond: i64,
    pub active_props: Vec<String>,
    pub expedition_active: bool,
    pub expedition_ends_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PetRpgStore {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    #[serde(default = "default_level")]
    pub level: u32,
    #[serde(default)]
    pub xp: i64,
    #[serde(default = "default_bond")]
    pub bond: i64,
    #[serde(default = "default_coins")]
    pub coins: i64,
    #[serde(default = "default_hunger")]
    pub hunger: i32,
    #[serde(default = "default_mood_score")]
    pub mood_score: i32,
    #[serde(default = "default_energy")]
    pub energy: i32,
    #[serde(default)]
    pub charge_progress: i64,
    #[serde(default)]
    pub box_cycle_progress: i64,
    #[serde(default)]
    pub pending_boxes: u32,
    #[serde(default)]
    pub inventory: HashMap<String, u32>,
    #[serde(default)]
    pub active_props: Vec<String>,
    #[serde(default)]
    pub pomodoro: PetPomodoroDto,
    #[serde(default)]
    pub total_pomodoro_minutes: i64,
    #[serde(default)]
    pub total_pomodoro_count: u32,
    #[serde(default)]
    pub total_boxes_opened: u32,
    #[serde(default)]
    pub active_expedition: Option<ActiveExpeditionDto>,
    #[serde(default)]
    pub postcards: Vec<PetPostcardDto>,
    #[serde(default)]
    pub total_expeditions: u32,
    #[serde(default)]
    pub last_online_tick_ms: i64,
    #[serde(default)]
    pub last_energy_tick_ms: i64,
    #[serde(default)]
    pub last_bonsai_tick_ms: i64,
    #[serde(default)]
    pub last_off_work_bonus_day: Option<String>,
}

fn default_schema_version() -> u32 {
    SCHEMA_VERSION
}
fn default_level() -> u32 {
    1
}
fn default_bond() -> i64 {
    20
}
fn default_coins() -> i64 {
    60
}
fn default_hunger() -> i32 {
    80
}
fn default_mood_score() -> i32 {
    70
}
fn default_energy() -> i32 {
    100
}

pub fn xp_for_next_level(level: u32) -> i64 {
    let lv = level.max(1) as i64;
    100 + (lv - 1) * 50
}

impl PetRpgStore {
    pub fn fresh_migrated(legacy_affection: i64, now_ts_ms: i64) -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            level: 1,
            xp: 0,
            bond: legacy_affection.max(0),
            coins: 60,
            hunger: 80,
            mood_score: 70,
            energy: 100,
            charge_progress: 0,
            box_cycle_progress: 0,
            pending_boxes: 0,
            inventory: HashMap::new(),
            active_props: Vec::new(),
            pomodoro: PetPomodoroDto::default(),
            total_pomodoro_minutes: 0,
            total_pomodoro_count: 0,
            total_boxes_opened: 0,
            active_expedition: None,
            postcards: Vec::new(),
            total_expeditions: 0,
            last_online_tick_ms: now_ts_ms,
            last_energy_tick_ms: now_ts_ms,
            last_bonsai_tick_ms: now_ts_ms,
            last_off_work_bonus_day: None,
        }
    }

    pub fn is_energized(&self) -> bool {
        self.mood_score >= 80
    }

    pub fn has_auto_feeder(&self) -> bool {
        self.inventory.get(AUTO_FEEDER_ID).copied().unwrap_or(0) > 0
    }

    pub fn has_lucky_bonsai(&self) -> bool {
        self.inventory.get(LUCKY_BONSAI_ID).copied().unwrap_or(0) > 0
    }

    pub fn has_treasure_charm(&self) -> bool {
        self.inventory.get(TREASURE_CHARM_ID).copied().unwrap_or(0) > 0
    }

    fn apply_energized_bonus(&self, base: i64) -> i64 {
        if base <= 0 {
            return 0;
        }
        if self.is_energized() {
            (base * 125 + 50) / 100
        } else {
            base
        }
    }

    fn apply_treasure_charm_coin_bonus(&self, base: i64) -> i64 {
        if base <= 0 {
            return 0;
        }
        if self.has_treasure_charm() {
            (base * 115 + 50) / 100
        } else {
            base
        }
    }

    fn add_xp(&mut self, delta: i64) {
        if delta <= 0 {
            return;
        }
        self.xp = self.xp.saturating_add(delta);
        if self.level == 0 {
            self.level = 1;
        }
        loop {
            let need = xp_for_next_level(self.level);
            if self.xp >= need {
                self.xp -= need;
                self.level = self.level.saturating_add(1);
            } else {
                break;
            }
        }
    }

    fn sanitize(&mut self, now_ts_ms: i64) {
        self.schema_version = SCHEMA_VERSION;
        if self.level == 0 {
            self.level = 1;
        }
        let max_xp = xp_for_next_level(self.level).saturating_sub(1).max(0);
        self.xp = self.xp.clamp(0, max_xp);
        self.bond = self.bond.max(0);
        self.coins = self.coins.max(0);
        self.hunger = self.hunger.clamp(0, 100);
        self.mood_score = self.mood_score.clamp(0, 100);
        self.energy = self.energy.clamp(0, 100);
        self.charge_progress = self.charge_progress.clamp(0, CHARGE_CYCLE_TARGET - 1);
        self.box_cycle_progress = self.box_cycle_progress.clamp(0, BOX_CYCLE_TARGET - 1);
        self.pending_boxes = self.pending_boxes.min(MAX_PENDING_BOXES);
        self.inventory.retain(|id, count| {
            if *count == 0 || id == FREE_SNACK_ID {
                return false;
            }
            if let Some(item) = find_catalog_item(id) {
                if *count > item.max_owned {
                    *count = item.max_owned;
                }
                true
            } else {
                false
            }
        });
        let mut seen_props = std::collections::HashSet::new();
        self.active_props.retain(|prop_id| {
            find_catalog_item(prop_id)
                .map(|it| it.category == "prop")
                .unwrap_or(false)
                && self.inventory.get(prop_id).copied().unwrap_or(0) > 0
                && seen_props.insert(prop_id.clone())
        });
        self.active_props.truncate(MAX_ACTIVE_PROPS);
        self.postcards.truncate(MAX_POSTCARDS);
        if let Some(ref exp) = self.active_expedition {
            if find_expedition_route(&exp.route_id).is_none() {
                self.active_expedition = None;
            }
        }
        if self.last_energy_tick_ms <= 0 {
            self.last_energy_tick_ms = now_ts_ms;
        }
        if self.last_online_tick_ms <= 0 {
            self.last_online_tick_ms = now_ts_ms;
        }
        if self.last_bonsai_tick_ms <= 0 {
            self.last_bonsai_tick_ms = now_ts_ms;
        }
    }

    /// Scrub note-referencing Pomodoro fields so pet backups NEVER carry note IDs or titles.
    pub fn scrub_note_references(&mut self) {
        self.pomodoro.note_id = None;
        self.pomodoro.note_title = None;
        self.pomodoro.just_completed_note_id = None;
        self.pomodoro.just_completed_note_title = None;
    }

    /// Sanitize an imported backup snapshot and anchor lazy timers at `now_ts_ms` so restoring an
    /// older backup preserves the saved hunger/energy/coins cleanly.
    pub fn sanitize_for_backup(&mut self, now_ts_ms: i64) {
        self.sanitize(now_ts_ms);
        self.scrub_note_references();
        self.pomodoro.active = false;
        self.pomodoro.started_at_ms = 0;
        self.pomodoro.ends_at_ms = 0;
        self.last_online_tick_ms = now_ts_ms;
        self.last_energy_tick_ms = now_ts_ms;
        self.last_bonsai_tick_ms = now_ts_ms;
    }

    /// Settle offline time upon loading from SQLite:
    /// - Energy recovers `+15/hour` offline (capped at 100).
    /// - Hunger NEVER decays while offline; reset `last_online_tick_ms = now_ts_ms`.
    /// - `lucky-bonsai` accrues online hours only; reset `last_bonsai_tick_ms = now_ts_ms`.
    pub fn settle_on_load(&mut self, now_ts_ms: i64) {
        self.sanitize(now_ts_ms);
        self.settle_energy_lazy(now_ts_ms);
        self.last_online_tick_ms = now_ts_ms;
        self.last_bonsai_tick_ms = now_ts_ms;
    }

    /// Lazily settle online hunger (`-6/hour`, floor `0`) and energy (`+15/hour`, cap `100`)
    /// from timestamps with ZERO DB writes.
    pub fn settle_online_lazy(&mut self, now_ts_ms: i64) {
        self.settle_energy_lazy(now_ts_ms);
        if self.last_online_tick_ms <= 0 || now_ts_ms <= self.last_online_tick_ms {
            if self.last_online_tick_ms <= 0 {
                self.last_online_tick_ms = now_ts_ms;
            }
            return;
        }
        let elapsed = now_ts_ms - self.last_online_tick_ms;
        let ticks = elapsed / HUNGER_TICK_MS;
        if ticks > 0 {
            let decay = ticks.min(100) as i32;
            self.hunger = (self.hunger - decay).max(0);
            if self.hunger == 0 {
                self.last_online_tick_ms = now_ts_ms;
            } else {
                self.last_online_tick_ms += ticks * HUNGER_TICK_MS;
            }
        }
    }

    /// Lazily settle online hunger/energy + automation facilities (`auto-feeder`, `lucky-bonsai`).
    /// Returns `true` when an automation facility mutated persistent inventory/coins so the caller
    /// can mark `dirty = true` (still ZERO immediate DB writes!).
    pub fn settle_lazy_timers(&mut self, now_ts_ms: i64) -> bool {
        self.settle_online_lazy(now_ts_ms);
        let mut mutated = false;

        // 1. `auto-feeder`: when online hunger < 30, consume 1 cheapest owned paid snack.
        if self.has_auto_feeder() && self.hunger < AUTO_FEEDER_HUNGER_THRESHOLD {
            let cheapest_snack = catalog_items()
                .iter()
                .filter(|item| {
                    item.category == "snack"
                        && item.price > 0
                        && self.inventory.get(&item.id).copied().unwrap_or(0) > 0
                })
                .min_by_key(|item| (item.price, item.id.as_str()));

            if let Some(snack) = cheapest_snack {
                let qty = self.inventory.get(&snack.id).copied().unwrap_or(0);
                if qty <= 1 {
                    self.inventory.remove(&snack.id);
                } else {
                    self.inventory.insert(snack.id.clone(), qty - 1);
                }
                self.hunger = (self.hunger + snack.hunger_delta).clamp(0, 100);
                self.mood_score = (self.mood_score + snack.mood_delta).clamp(0, 100);
                self.energy = (self.energy + snack.energy_delta).clamp(0, 100);
                mutated = true;
            }
        }

        // 2. `lucky-bonsai`: passively adds +3 coins per full online hour elapsed (capped at 24/burst).
        if self.has_lucky_bonsai() {
            if self.last_bonsai_tick_ms <= 0 {
                self.last_bonsai_tick_ms = now_ts_ms;
            } else if now_ts_ms > self.last_bonsai_tick_ms {
                let elapsed = now_ts_ms - self.last_bonsai_tick_ms;
                let full_hours = elapsed / BONSAI_TICK_MS;
                if full_hours > 0 {
                    let raw_coins = full_hours.saturating_mul(BONSAI_COINS_PER_HOUR);
                    let coins_gain = raw_coins.min(BONSAI_MAX_COINS_PER_BURST);
                    self.coins = self.coins.saturating_add(coins_gain);
                    if raw_coins >= BONSAI_MAX_COINS_PER_BURST {
                        self.last_bonsai_tick_ms = now_ts_ms;
                    } else {
                        self.last_bonsai_tick_ms += full_hours * BONSAI_TICK_MS;
                    }
                    mutated = true;
                }
            }
        } else {
            self.last_bonsai_tick_ms = now_ts_ms;
        }

        mutated
    }

    fn settle_energy_lazy(&mut self, now_ts_ms: i64) {
        if self.last_energy_tick_ms <= 0 || now_ts_ms <= self.last_energy_tick_ms {
            if self.last_energy_tick_ms <= 0 {
                self.last_energy_tick_ms = now_ts_ms;
            }
            return;
        }
        if self.energy >= 100 {
            self.last_energy_tick_ms = now_ts_ms;
            return;
        }
        let elapsed = now_ts_ms - self.last_energy_tick_ms;
        let ticks = elapsed / ENERGY_TICK_MS;
        if ticks > 0 {
            let gain = ticks.min(100) as i32;
            self.energy = (self.energy + gain).min(100);
            if self.energy >= 100 {
                self.last_energy_tick_ms = now_ts_ms;
            } else {
                self.last_energy_tick_ms += ticks * ENERGY_TICK_MS;
            }
        }
    }

    pub fn apply_charge(&mut self, delta: i64) -> (u32, u32) {
        if delta <= 0 {
            return (0, 0);
        }
        let mut cycles = 0u32;
        let mut boxes = 0u32;

        self.charge_progress = self.charge_progress.saturating_add(delta);
        while self.charge_progress >= CHARGE_CYCLE_TARGET {
            self.charge_progress -= CHARGE_CYCLE_TARGET;
            let coins_gain = self.apply_energized_bonus(15);
            let xp_gain = self.apply_energized_bonus(20);
            self.coins = self.coins.saturating_add(coins_gain);
            self.add_xp(xp_gain);
            cycles = cycles.saturating_add(1);
        }

        self.box_cycle_progress = self.box_cycle_progress.saturating_add(delta);
        while self.box_cycle_progress >= BOX_CYCLE_TARGET {
            self.box_cycle_progress -= BOX_CYCLE_TARGET;
            if self.pending_boxes < MAX_PENDING_BOXES {
                self.pending_boxes += 1;
                boxes = boxes.saturating_add(1);
            }
        }

        (cycles, boxes)
    }

    pub fn to_dto(&self) -> PetRpgStateDto {
        PetRpgStateDto {
            schema_version: self.schema_version,
            level: self.level.max(1),
            xp: self.xp.max(0),
            xp_for_next_level: xp_for_next_level(self.level),
            bond: self.bond.max(0),
            coins: self.coins.max(0),
            hunger: self.hunger.clamp(0, 100),
            mood_score: self.mood_score.clamp(0, 100),
            energized: self.is_energized(),
            energy: self.energy.clamp(0, 100),
            charge_progress: self.charge_progress.max(0),
            charge_cycle_target: CHARGE_CYCLE_TARGET,
            box_cycle_progress: self.box_cycle_progress.max(0),
            box_cycle_target: BOX_CYCLE_TARGET,
            pending_boxes: self.pending_boxes.min(MAX_PENDING_BOXES),
            inventory: self.inventory.clone(),
            active_props: self.active_props.clone(),
            pomodoro: self.pomodoro.clone(),
            total_pomodoro_minutes: self.total_pomodoro_minutes.max(0),
            total_pomodoro_count: self.total_pomodoro_count,
            total_boxes_opened: self.total_boxes_opened,
            active_expedition: self.active_expedition.clone(),
            postcards: self.postcards.clone(),
            total_expeditions: self.total_expeditions,
        }
    }

    pub fn pet_snapshot(&self) -> PetRpgPetSnapshot {
        PetRpgPetSnapshot {
            pending_boxes: self.pending_boxes.min(MAX_PENDING_BOXES),
            pomodoro_active: self.pomodoro.active,
            pomodoro_ends_at_ms: if self.pomodoro.active {
                self.pomodoro.ends_at_ms
            } else {
                0
            },
            pomodoro_note_id: if self.pomodoro.active {
                self.pomodoro.note_id.clone()
            } else {
                None
            },
            pomodoro_note_title: if self.pomodoro.active {
                self.pomodoro.note_title.clone()
            } else {
                None
            },
            bond: self.bond.max(0),
            active_props: self.active_props.clone(),
            expedition_active: self.active_expedition.is_some(),
            expedition_ends_at_ms: self
                .active_expedition
                .as_ref()
                .map(|e| e.ends_at_ms)
                .unwrap_or(0),
        }
    }
}

/// Core in-memory RPG engine (cleanly testable without Tauri `AppHandle`).
pub struct PetRpgCore {
    pub store: PetRpgStore,
    pub dirty: bool,
    pub last_flush_ms: i64,
    mouse_window_start_ms: i64,
    mouse_points_in_window: i64,
    rng_state: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PomodoroCompletedInfo {
    pub duration_minutes: u32,
    pub coins_added: i64,
    pub xp_added: i64,
    pub note_id: Option<String>,
    pub note_title: Option<String>,
}

impl PetRpgCore {
    pub fn load_from_repo_at(repo: &NoteRepository, now_ts_ms: i64) -> Self {
        let raw = repo.get_meta(META_PET_RPG_JSON).ok().flatten();
        let (mut store, needs_initial_persist) = match raw {
            Some(ref s) => match serde_json::from_str::<PetRpgStore>(s) {
                Ok(parsed) => (parsed, false),
                Err(_) => (PetRpgStore::fresh_migrated(repo.get_pet_affection(), now_ts_ms), true),
            },
            None => (PetRpgStore::fresh_migrated(repo.get_pet_affection(), now_ts_ms), true),
        };
        store.settle_on_load(now_ts_ms);

        let mut core = Self {
            store,
            dirty: needs_initial_persist,
            last_flush_ms: now_ts_ms,
            mouse_window_start_ms: now_ts_ms,
            mouse_points_in_window: 0,
            rng_state: (now_ts_ms as u64) ^ 0xA5A5_5A5A_F0F0_0F0F,
        };
        if needs_initial_persist {
            let _ = core.flush_now(repo, now_ts_ms);
        }
        core
    }

    fn next_rand(&mut self) -> u64 {
        let mut x = self.rng_state;
        if x == 0 {
            x = 0x9E37_79B9_7F4A_7C15;
        }
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng_state = x;
        x
    }

    pub fn flush_now(&mut self, repo: &NoteRepository, now_ts_ms: i64) -> Result<bool, String> {
        let serialized = serde_json::to_string(&self.store)
            .map_err(|e| format!("failed to serialize pet_rpg_json: {e}"))?;
        let mirrored = self.store.bond.clamp(0, 100);
        repo.save_pet_rpg_and_affection(&serialized, mirrored)?;
        self.dirty = false;
        self.last_flush_ms = now_ts_ms;
        Ok(true)
    }

    pub fn flush_if_dirty_now(
        &mut self,
        repo: &NoteRepository,
        now_ts_ms: i64,
    ) -> Result<bool, String> {
        if !self.dirty {
            return Ok(false);
        }
        self.flush_now(repo, now_ts_ms)
    }

    pub fn flush_if_dirty_throttled(
        &mut self,
        repo: &NoteRepository,
        now_ts_ms: i64,
    ) -> Result<bool, String> {
        if !self.dirty {
            return Ok(false);
        }
        if now_ts_ms.saturating_sub(self.last_flush_ms) < FLUSH_THROTTLE_MS {
            return Ok(false);
        }
        self.flush_now(repo, now_ts_ms)
    }

    pub fn settle_lazy_timers(&mut self, now_ts_ms: i64) -> bool {
        let mutated = self.store.settle_lazy_timers(now_ts_ms);
        if mutated {
            self.dirty = true;
        }
        mutated
    }

    /// Settle lazy hunger/energy/automation and check whether an active Pomodoro reached `ends_at_ms`.
    /// Returns `Some(PomodoroCompletedInfo)` when a Pomodoro just completed (flushed immediately).
    pub fn tick_and_settle_pomodoro(
        &mut self,
        repo: &NoteRepository,
        now_ts_ms: i64,
    ) -> Result<Option<PomodoroCompletedInfo>, String> {
        self.settle_lazy_timers(now_ts_ms);
        if self.store.pomodoro.active && now_ts_ms >= self.store.pomodoro.ends_at_ms {
            let duration = self.store.pomodoro.duration_minutes.max(1);
            let base_coins = ((duration as i64) * 4 / 3).clamp(25, 60);
            let base_xp = ((duration as i64) * 2).clamp(40, 90);
            let coins_added = self.store.apply_energized_bonus(base_coins);
            let xp_added = self.store.apply_energized_bonus(base_xp);

            self.store.coins = self.store.coins.saturating_add(coins_added);
            self.store.add_xp(xp_added);
            self.store.bond = self.store.bond.saturating_add(6);
            self.store.mood_score = (self.store.mood_score + 12).clamp(0, 100);
            self.store.total_pomodoro_minutes = self
                .store
                .total_pomodoro_minutes
                .saturating_add(duration as i64);
            self.store.total_pomodoro_count = self.store.total_pomodoro_count.saturating_add(1);
            self.store.apply_charge(POMODORO_COMPLETED_CHARGE);

            let note_id = self.store.pomodoro.note_id.take();
            let note_title = self.store.pomodoro.note_title.take();
            self.store.pomodoro.active = false;
            self.store.pomodoro.started_at_ms = 0;
            self.store.pomodoro.ends_at_ms = 0;
            self.store.pomodoro.just_completed_note_id = note_id.clone();
            self.store.pomodoro.just_completed_note_title = note_title.clone();

            self.dirty = true;
            let _ = self.flush_if_dirty_throttled(repo, now_ts_ms);

            return Ok(Some(PomodoroCompletedInfo {
                duration_minutes: duration,
                coins_added,
                xp_added,
                note_id,
                note_title,
            }));
        }
        Ok(None)
    }

    pub fn record_note_created_at(&mut self, now_ts_ms: i64) -> (u32, u32) {
        self.settle_lazy_timers(now_ts_ms);
        let res = self.store.apply_charge(NOTE_CREATED_CHARGE);
        self.dirty = true;
        res
    }

    pub fn record_note_completed_at(&mut self, now_ts_ms: i64) -> (u32, u32) {
        self.settle_lazy_timers(now_ts_ms);
        self.store.mood_score = (self.store.mood_score + 2).clamp(0, 100);
        let res = self.store.apply_charge(NOTE_COMPLETED_CHARGE);
        self.dirty = true;
        res
    }

    /// Record idempotent Multi-Agent HTTP Hook `success` reward (+10 coins, +15 xp, +40 charge) in memory.
    pub fn record_hook_success_at(&mut self, now_ts_ms: i64) -> (u32, u32) {
        self.settle_lazy_timers(now_ts_ms);
        self.store.coins = self.store.coins.saturating_add(10);
        self.store.add_xp(15);
        let res = self.store.apply_charge(40);
        self.dirty = true;
        res
    }

    /// Claim a desktop pet clickable `"coin"` micro-event reward (`coin_reward` coins +25% if
    /// energized, plus `+10` xp). Throttled flush keeps zero extra SSD wear.
    pub fn claim_micro_event_at(
        &mut self,
        repo: &NoteRepository,
        coin_reward: u32,
        now_ts_ms: i64,
    ) -> Result<(i64, PetRpgStateDto), String> {
        self.settle_lazy_timers(now_ts_ms);
        let base_coins = (coin_reward as i64).clamp(1, 100);
        let coins_added = self.store.apply_energized_bonus(base_coins);
        self.store.coins = self.store.coins.saturating_add(coins_added);
        self.store.add_xp(10);
        self.dirty = true;
        let _ = self.flush_if_dirty_throttled(repo, now_ts_ms);
        Ok((coins_added, self.store.to_dto()))
    }

    /// Claim the once-per-logical-day off-work commute bonus (`+8` coins, `+2` bond, `+10` xp).
    /// Returns `(0, dto)` with ZERO disk writes if already claimed on `day_key`.
    pub fn claim_off_work_bonus_at(
        &mut self,
        repo: &NoteRepository,
        day_key: &str,
        now_ts_ms: i64,
    ) -> Result<(i64, PetRpgStateDto), String> {
        let trimmed = day_key.trim();
        if trimmed.is_empty()
            || self.store.last_off_work_bonus_day.as_deref() == Some(trimmed)
        {
            return Ok((0, self.store.to_dto()));
        }
        self.settle_lazy_timers(now_ts_ms);
        let coins_added = 8_i64;
        self.store.coins = self.store.coins.saturating_add(coins_added);
        self.store.bond = self.store.bond.saturating_add(2);
        self.store.add_xp(10);
        self.store.last_off_work_bonus_day = Some(trimmed.to_string());
        self.dirty = true;
        self.flush_now(repo, now_ts_ms)?;
        Ok((coins_added, self.store.to_dto()))
    }

    /// Record zero-permission adaptive mouse movement charge, capped at `+20/min`.
    /// Returns actual points applied and boxes dropped.
    pub fn record_mouse_charge_at(&mut self, raw_points: i64, now_ts_ms: i64) -> (i64, u32) {
        if raw_points <= 0 {
            return (0, 0);
        }
        if now_ts_ms.saturating_sub(self.mouse_window_start_ms) >= MOUSE_CHARGE_WINDOW_MS {
            self.mouse_window_start_ms = now_ts_ms;
            self.mouse_points_in_window = 0;
        }
        let remaining = (MOUSE_CHARGE_MAX_PER_MIN - self.mouse_points_in_window).max(0);
        let allowed = raw_points.min(remaining);
        if allowed <= 0 {
            return (0, 0);
        }
        self.mouse_points_in_window += allowed;
        self.settle_lazy_timers(now_ts_ms);
        let (_, boxes) = self.store.apply_charge(allowed);
        self.dirty = true;
        (allowed, boxes)
    }

    pub fn sync_legacy_affection_delta(&mut self, delta: i64, now_ts_ms: i64) {
        let _ = self.adjust_bond_at(delta, now_ts_ms);
    }

    /// Single source of truth for all affection / bond adjustments (click, pet, feed, note-done,
    /// all-done, ball play). Updates in-memory `bond`, marks dirty, and returns mirrored `0..=100`
    /// legacy affection score with ZERO immediate DB writes.
    pub fn adjust_bond_at(&mut self, delta: i64, now_ts_ms: i64) -> i64 {
        if delta != 0 {
            self.settle_lazy_timers(now_ts_ms);
            self.store.bond = self.store.bond.saturating_add(delta).max(0);
            self.dirty = true;
        }
        self.store.bond.clamp(0, 100)
    }

    pub fn feed_item_at(
        &mut self,
        repo: &NoteRepository,
        item_id: Option<&str>,
        now_ts_ms: i64,
    ) -> Result<(&'static PetCatalogItemDto, PetRpgStateDto), String> {
        self.settle_lazy_timers(now_ts_ms);
        let target_id = item_id
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(FREE_SNACK_ID);
        let item = find_catalog_item(target_id)
            .ok_or_else(|| format!("unknown catalog item: {target_id}"))?;
        if item.category != "snack" {
            return Err(format!("item '{}' is not a snack", item.id));
        }

        if item.id != FREE_SNACK_ID {
            let count = self.store.inventory.get(&item.id).copied().unwrap_or(0);
            if count == 0 {
                return Err(format!("库存中没有「{}」，可以先去小铺兑换或喂免费基础小饼干", item.name));
            }
            if count <= 1 {
                self.store.inventory.remove(&item.id);
            } else {
                self.store.inventory.insert(item.id.clone(), count - 1);
            }
        }

        self.store.hunger = (self.store.hunger + item.hunger_delta).clamp(0, 100);
        self.store.mood_score = (self.store.mood_score + item.mood_delta).clamp(0, 100);
        self.store.energy = (self.store.energy + item.energy_delta).clamp(0, 100);
        self.store.bond = self.store.bond.saturating_add(item.bond_delta as i64);
        self.dirty = true;
        let _ = self.flush_if_dirty_throttled(repo, now_ts_ms);
        Ok((item, self.store.to_dto()))
    }

    pub fn buy_item_at(
        &mut self,
        repo: &NoteRepository,
        item_id: &str,
        now_ts_ms: i64,
    ) -> Result<(&'static PetCatalogItemDto, PetRpgStateDto), String> {
        self.settle_lazy_timers(now_ts_ms);
        let item = find_catalog_item(item_id)
            .ok_or_else(|| format!("unknown catalog item: {item_id}"))?;
        if item.id == FREE_SNACK_ID || item.price <= 0 {
            return Err("基础小饼干永久免费，无需购买".to_string());
        }
        let owned = self.store.inventory.get(&item.id).copied().unwrap_or(0);
        if owned >= item.max_owned {
            return Err(format!("「{}」已达持有上限（{}）", item.name, item.max_owned));
        }
        if self.store.coins < item.price {
            return Err(format!(
                "小鱼干不足（需要 {}，当前 {}）",
                item.price, self.store.coins
            ));
        }

        self.store.coins -= item.price;
        self.store.inventory.insert(item.id.clone(), owned + 1);
        if item.id == LUCKY_BONSAI_ID {
            self.store.last_bonsai_tick_ms = now_ts_ms;
        }
        if item.category == "prop"
            && self.store.active_props.len() < MAX_ACTIVE_PROPS
            && !self.store.active_props.contains(&item.id)
        {
            self.store.active_props.push(item.id.clone());
        }
        self.dirty = true;
        self.flush_now(repo, now_ts_ms)?;
        Ok((item, self.store.to_dto()))
    }

    pub fn toggle_prop_at(
        &mut self,
        repo: &NoteRepository,
        prop_id: &str,
        now_ts_ms: i64,
    ) -> Result<PetRpgStateDto, String> {
        self.settle_lazy_timers(now_ts_ms);
        let trimmed = prop_id.trim();
        let item = find_catalog_item(trimmed)
            .ok_or_else(|| format!("未找到桌面摆件：{trimmed}"))?;
        if item.category != "prop" {
            return Err(format!("「{}」不是可摆放的桌面摆件", item.name));
        }
        if self.store.inventory.get(&item.id).copied().unwrap_or(0) == 0 {
            return Err(format!("尚未拥有「{}」，先去小铺兑换吧", item.name));
        }

        if let Some(pos) = self.store.active_props.iter().position(|id| id == &item.id) {
            self.store.active_props.remove(pos);
        } else {
            while self.store.active_props.len() >= MAX_ACTIVE_PROPS {
                self.store.active_props.remove(0);
            }
            self.store.active_props.push(item.id.clone());
        }
        self.dirty = true;
        self.flush_now(repo, now_ts_ms)?;
        Ok(self.store.to_dto())
    }

    pub fn start_expedition_at(
        &mut self,
        repo: &NoteRepository,
        route_id: &str,
        now_ts_ms: i64,
    ) -> Result<(&'static ExpeditionRouteDto, PetRpgStateDto), String> {
        self.settle_lazy_timers(now_ts_ms);
        let route = find_expedition_route(route_id)
            .ok_or_else(|| format!("未找到探险路线：{}", route_id.trim()))?;
        if self.store.active_expedition.is_some() {
            return Err("小伙伴正在探险中，等它带明信片回来再出发吧".to_string());
        }
        if self.store.hunger < EXPEDITION_MIN_HUNGER {
            return Err("肚子有点饿，先喂口吃的再出发吧".to_string());
        }
        if self.store.energy < route.energy_cost {
            return Err(format!(
                "精力不足（需要 {}，当前 {}），休息一会儿再出发吧",
                route.energy_cost, self.store.energy
            ));
        }

        if self.store.energy >= 100 {
            self.store.last_energy_tick_ms = now_ts_ms;
        }
        self.store.energy = (self.store.energy - route.energy_cost).clamp(0, 100);
        let duration_ms = (route.duration_minutes as i64).saturating_mul(60_000);
        self.store.active_expedition = Some(ActiveExpeditionDto {
            route_id: route.id.clone(),
            route_name: route.name.clone(),
            icon: route.icon.clone(),
            duration_minutes: route.duration_minutes,
            started_at_ms: now_ts_ms,
            ends_at_ms: now_ts_ms.saturating_add(duration_ms),
        });
        self.dirty = true;
        self.flush_now(repo, now_ts_ms)?;
        Ok((route, self.store.to_dto()))
    }

    pub fn settle_expedition_at(
        &mut self,
        repo: &NoteRepository,
        now_ts_ms: i64,
    ) -> Result<Option<PetPostcardDto>, String> {
        self.settle_expedition_with_flush(repo, now_ts_ms, true)
    }

    pub fn settle_expedition_throttled_at(
        &mut self,
        repo: &NoteRepository,
        now_ts_ms: i64,
    ) -> Result<Option<PetPostcardDto>, String> {
        self.settle_expedition_with_flush(repo, now_ts_ms, false)
    }

    fn settle_expedition_with_flush(
        &mut self,
        repo: &NoteRepository,
        now_ts_ms: i64,
        flush_immediate: bool,
    ) -> Result<Option<PetPostcardDto>, String> {
        self.settle_lazy_timers(now_ts_ms);
        let Some(active) = self.store.active_expedition.clone() else {
            return Ok(None);
        };
        if now_ts_ms < active.ends_at_ms {
            return Ok(None);
        }

        let route = find_expedition_route(&active.route_id);
        let (min_coins, max_coins) = route
            .map(|r| (r.min_coins, r.max_coins))
            .unwrap_or((18, 32));
        let span = (max_coins - min_coins).max(0) as u64 + 1;
        let base_coins = min_coins + (self.next_rand() % span) as i64;
        let energized_coins = self.store.apply_energized_bonus(base_coins);
        let coins_earned = self.store.apply_treasure_charm_coin_bonus(energized_coins);
        self.store.coins = self.store.coins.saturating_add(coins_earned);

        // Bonus drop: 35% base + 20% when `treasure-charm` is owned (55% total)
        let drop_chance: u64 = if self.store.has_treasure_charm() {
            55
        } else {
            35
        };
        let mut bonus_item_id: Option<String> = None;
        let mut bonus_item_name: Option<String> = None;
        if (self.next_rand() % 100) < drop_chance {
            let unowned_props: Vec<&PetCatalogItemDto> = catalog_items()
                .iter()
                .filter(|it| {
                    it.category == "prop"
                        && self.store.inventory.get(&it.id).copied().unwrap_or(0) == 0
                })
                .collect();
            if !unowned_props.is_empty() && (self.next_rand() % 100) < 15 {
                let picked = unowned_props[(self.next_rand() as usize) % unowned_props.len()];
                self.store.inventory.insert(picked.id.clone(), 1);
                if self.store.active_props.len() < MAX_ACTIVE_PROPS
                    && !self.store.active_props.contains(&picked.id)
                {
                    self.store.active_props.push(picked.id.clone());
                }
                bonus_item_id = Some(picked.id.clone());
                bonus_item_name = Some(picked.name.clone());
            } else {
                let snacks: Vec<&PetCatalogItemDto> = catalog_items()
                    .iter()
                    .filter(|it| {
                        it.category == "snack"
                            && it.price > 0
                            && self.store.inventory.get(&it.id).copied().unwrap_or(0)
                                < it.max_owned
                    })
                    .collect();
                if !snacks.is_empty() {
                    let picked = snacks[(self.next_rand() as usize) % snacks.len()];
                    let owned = self.store.inventory.get(&picked.id).copied().unwrap_or(0);
                    self.store.inventory.insert(picked.id.clone(), owned + 1);
                    bonus_item_id = Some(picked.id.clone());
                    bonus_item_name = Some(picked.name.clone());
                }
            }
        }

        let (title, story) = pick_story_for_route(route, self.next_rand());
        let postcard = PetPostcardDto {
            id: ulid::Ulid::new().to_string(),
            route_id: active.route_id,
            route_name: active.route_name,
            title,
            story,
            icon: active.icon,
            coins_earned,
            bonus_item_id,
            bonus_item_name,
            created_at_ms: now_ts_ms,
        };

        self.store.postcards.insert(0, postcard.clone());
        self.store.postcards.truncate(MAX_POSTCARDS);
        self.store.active_expedition = None;
        self.store.total_expeditions = self.store.total_expeditions.saturating_add(1);
        self.store.bond = self.store.bond.saturating_add(4);
        let xp_gain = self.store.apply_energized_bonus(20);
        self.store.add_xp(xp_gain);
        self.dirty = true;
        if flush_immediate {
            self.flush_now(repo, now_ts_ms)?;
        } else {
            let _ = self.flush_if_dirty_throttled(repo, now_ts_ms);
        }
        Ok(Some(postcard))
    }

    pub fn open_mystery_box_at(
        &mut self,
        repo: &NoteRepository,
        now_ts_ms: i64,
    ) -> Result<MysteryBoxRewardDto, String> {
        self.settle_lazy_timers(now_ts_ms);
        if self.store.pending_boxes == 0 {
            return Err("当前没有待开启的桌面盲盒".to_string());
        }
        self.store.pending_boxes -= 1;
        self.store.total_boxes_opened = self.store.total_boxes_opened.saturating_add(1);
        self.store.mood_score = (self.store.mood_score + 6).clamp(0, 100);
        self.store.bond = self.store.bond.saturating_add(2);

        // `treasure-charm` boosts item drop rate +20% (50% -> 70%) and coin reward +15%.
        let item_chance: u64 = if self.store.has_treasure_charm() {
            70
        } else {
            50
        };
        let roll = self.next_rand() % 100;
        let (reward_label, coins_added, item_id, item_name) = if roll >= item_chance {
            let base_coins = 20 + (self.next_rand() % 26) as i64; // 20..=45
            let added = self
                .store
                .apply_treasure_charm_coin_bonus(self.store.apply_energized_bonus(base_coins));
            self.store.coins = self.store.coins.saturating_add(added);
            (format!("闪亮小鱼干 +{added}"), added, None, None)
        } else {
            let snacks: Vec<&PetCatalogItemDto> = catalog_items()
                .iter()
                .filter(|it| it.category == "snack" && it.id != FREE_SNACK_ID)
                .collect();
            let base_coins = 12 + (self.next_rand() % 14) as i64; // 12..=25
            let added = self
                .store
                .apply_treasure_charm_coin_bonus(self.store.apply_energized_bonus(base_coins));
            self.store.coins = self.store.coins.saturating_add(added);
            if !snacks.is_empty() {
                let picked = snacks[(self.next_rand() as usize) % snacks.len()];
                let owned = self.store.inventory.get(&picked.id).copied().unwrap_or(0);
                if owned < picked.max_owned {
                    self.store.inventory.insert(picked.id.clone(), owned + 1);
                    (
                        format!("{} ×1 + {} 小鱼干", picked.name, added),
                        added,
                        Some(picked.id.clone()),
                        Some(picked.name.clone()),
                    )
                } else {
                    (format!("闪亮小鱼干 +{added}"), added, None, None)
                }
            } else {
                (format!("闪亮小鱼干 +{added}"), added, None, None)
            }
        };

        self.dirty = true;
        self.flush_now(repo, now_ts_ms)?;
        Ok(MysteryBoxRewardDto {
            reward_label,
            coins_added,
            item_id,
            item_name,
            state: self.store.to_dto(),
        })
    }

    pub fn start_pomodoro_at(
        &mut self,
        repo: &NoteRepository,
        duration_minutes: u32,
        note_id: Option<String>,
        note_title: Option<String>,
        now_ts_ms: i64,
    ) -> Result<PetRpgStateDto, String> {
        self.settle_lazy_timers(now_ts_ms);
        let duration = if duration_minutes == 0 {
            25
        } else {
            duration_minutes.clamp(1, 180)
        };
        let clean_note_id = note_id
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let resolved_title = match (&clean_note_id, note_title) {
            (_, Some(t)) if !t.trim().is_empty() => Some(t.trim().to_string()),
            (Some(nid), _) => repo
                .get_note(nid)
                .ok()
                .flatten()
                .map(|n| n.title),
            _ => None,
        };

        self.store.pomodoro = PetPomodoroDto {
            active: true,
            duration_minutes: duration,
            started_at_ms: now_ts_ms,
            ends_at_ms: now_ts_ms.saturating_add((duration as i64) * 60_000),
            note_id: clean_note_id,
            note_title: resolved_title,
            just_completed_note_id: None,
            just_completed_note_title: None,
        };
        self.dirty = true;
        self.flush_now(repo, now_ts_ms)?;
        Ok(self.store.to_dto())
    }

    pub fn cancel_pomodoro_at(
        &mut self,
        repo: &NoteRepository,
        now_ts_ms: i64,
    ) -> Result<(bool, i64, i64, PetRpgStateDto), String> {
        self.settle_lazy_timers(now_ts_ms);
        if !self.store.pomodoro.active {
            return Ok((false, 0, 0, self.store.to_dto()));
        }

        let elapsed_ms = now_ts_ms.saturating_sub(self.store.pomodoro.started_at_ms).max(0);
        let duration = self.store.pomodoro.duration_minutes.max(1);
        let mut partial_coins = 0i64;
        let mut partial_xp = 0i64;

        if elapsed_ms >= POMODORO_PARTIAL_MIN_MS {
            let total_ms = (duration as f64) * 60_000.0;
            let ratio = (elapsed_ms as f64 / total_ms).clamp(0.0, 1.0);
            let full_coins = ((duration as i64) * 4 / 3).clamp(25, 60);
            let full_xp = ((duration as i64) * 2).clamp(40, 90);
            let base_coins = ((full_coins as f64 * ratio).round() as i64).max(5);
            let base_xp = ((full_xp as f64 * ratio).round() as i64).max(8);
            partial_coins = self.store.apply_energized_bonus(base_coins);
            partial_xp = self.store.apply_energized_bonus(base_xp);

            self.store.coins = self.store.coins.saturating_add(partial_coins);
            self.store.add_xp(partial_xp);
            self.store.total_pomodoro_minutes = self
                .store
                .total_pomodoro_minutes
                .saturating_add(elapsed_ms / 60_000);
            let partial_charge = ((POMODORO_COMPLETED_CHARGE as f64) * ratio).round() as i64;
            self.store.apply_charge(partial_charge);
        }

        self.store.pomodoro.active = false;
        self.store.pomodoro.started_at_ms = 0;
        self.store.pomodoro.ends_at_ms = 0;
        self.store.pomodoro.note_id = None;
        self.store.pomodoro.note_title = None;
        self.dirty = true;
        // Always flush cancellation of a previously persisted active Pomodoro so restart won't revive it.
        self.flush_now(repo, now_ts_ms)?;
        Ok((partial_coins > 0, partial_coins, partial_xp, self.store.to_dto()))
    }
}

/// Build an in-memory pet-only backup export DTO (0 disk writes, strictly excludes notes/groups/settings/tokens).
pub fn export_pet_backup_from_store(
    store: &PetRpgStore,
    memory: &PetMemoryStore,
    now_ts_ms: i64,
) -> Result<PetBackupExportDto, String> {
    let mut clean_rpg = store.clone();
    clean_rpg.sanitize(now_ts_ms);
    clean_rpg.scrub_note_references();

    let mut clean_memory = memory.clone();
    clean_memory.sanitize_for_backup();

    let mirrored_affection = clean_rpg.bond.clamp(0, 100);
    let summary = PetBackupSummaryDto {
        level: clean_rpg.level.max(1),
        bond: clean_rpg.bond.max(0),
        coins: clean_rpg.coins.max(0) as u64,
        postcards_count: clean_rpg.postcards.len(),
        companion_species_count: clean_memory.pets.len(),
    };

    let envelope = PetBackupEnvelope {
        schema_version: PET_BACKUP_SCHEMA_VERSION,
        kind: PET_BACKUP_KIND.to_string(),
        exported_at_ms: now_ts_ms,
        pet_rpg: clean_rpg,
        pet_memory: Some(clean_memory),
        pet_affection: Some(mirrored_affection),
    };

    let json = serde_json::to_string_pretty(&envelope)
        .map_err(|e| format!("failed to serialize pet backup JSON: {e}"))?;
    let local_dt = pet_memory::local_datetime_from_epoch_ms(now_ts_ms);
    let file_name = format!(
        "zmemo-pet-backup-{:04}{:02}{:02}.json",
        local_dt.date.year, local_dt.date.month, local_dt.date.day
    );

    Ok(PetBackupExportDto {
        json,
        file_name,
        summary,
    })
}

/// Validate, sanitize, and atomically import a pet-only backup JSON into SQLite + `core`.
/// STRICT PRIVACY ISOLATION: ONLY writes `pet_rpg_json`, optional `pet_memory_json`, and
/// mirrored `pet_affection_score` (`min(100, bond)`) in `sync_meta`.
/// Returns `(restored_dto, memory_written)` so callers only reload `pet_memory` when present.
pub fn import_pet_backup_into_core(
    core: &mut PetRpgCore,
    repo: &NoteRepository,
    json: &str,
    now_ts_ms: i64,
) -> Result<(PetRpgStateDto, bool), String> {
    if json.len() > PET_BACKUP_MAX_BYTES {
        return Err("备份文件超过 512KB 上限，已拒绝导入".to_string());
    }

    let raw_val: serde_json::Value =
        serde_json::from_str(json).map_err(|e| format!("备份 JSON 格式无效：{e}"))?;
    let obj = raw_val
        .as_object()
        .ok_or_else(|| "备份 JSON 根节点必须是对象".to_string())?;

    let kind = obj
        .get("kind")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "备份文件缺少 kind 标识".to_string())?;
    if kind != PET_BACKUP_KIND {
        return Err(format!("不支持的备份类型：{kind}（仅支持 {PET_BACKUP_KIND}）"));
    }

    let schema_version = obj
        .get("schemaVersion")
        .and_then(|v| v.as_u64())
        .ok_or_else(|| "备份文件缺少有效的 schemaVersion".to_string())?;
    if schema_version != PET_BACKUP_SCHEMA_VERSION as u64 {
        return Err(format!(
            "不支持的备份版本：v{schema_version}（当前仅支持 v{PET_BACKUP_SCHEMA_VERSION}）"
        ));
    }

    let pet_rpg_val = obj
        .get("petRpg")
        .filter(|v| v.is_object())
        .ok_or_else(|| "备份文件缺少有效的 petRpg 存档数据".to_string())?;
    let pet_rpg_obj = pet_rpg_val
        .as_object()
        .ok_or_else(|| "备份文件中的 petRpg 必须是 JSON 对象".to_string())?;
    if pet_rpg_obj.is_empty() {
        return Err("备份文件中的 petRpg 不能为空对象".to_string());
    }
    let nested_rpg_ver = pet_rpg_obj
        .get("schemaVersion")
        .and_then(|v| v.as_u64())
        .ok_or_else(|| "备份文件中的 petRpg 缺少有效的 schemaVersion".to_string())?;
    if nested_rpg_ver != SCHEMA_VERSION as u64 {
        return Err(format!(
            "不支持的 petRpg 版本：v{nested_rpg_ver}（当前仅支持 v{SCHEMA_VERSION}）"
        ));
    }
    let mut restored_rpg: PetRpgStore = serde_json::from_value(pet_rpg_val.clone())
        .map_err(|e| format!("解析 petRpg 存档失败：{e}"))?;
    restored_rpg.sanitize_for_backup(now_ts_ms);

    let restored_memory_json = match obj.get("petMemory") {
        Some(v) if !v.is_null() => {
            let mem_obj = v
                .as_object()
                .ok_or_else(|| "备份文件中的 petMemory 必须是 JSON 对象".to_string())?;
            if let Some(ver_val) = mem_obj.get("version") {
                if ver_val.as_u64() != Some(1) {
                    return Err("不支持的 petMemory 版本".to_string());
                }
            }
            if let Some(sv_val) = mem_obj.get("schemaVersion") {
                if sv_val.as_u64() != Some(1) {
                    return Err("不支持的 petMemory schemaVersion".to_string());
                }
            }
            let mut mem: PetMemoryStore = serde_json::from_value(v.clone())
                .map_err(|e| format!("解析 petMemory 失败：{e}"))?;
            mem.sanitize_for_backup();
            let serialized = serde_json::to_string(&mem)
                .map_err(|e| format!("序列化 petMemory 失败：{e}"))?;
            Some(serialized)
        }
        _ => None,
    };

    if let Some(aff_val) = obj.get("petAffection") {
        if !aff_val.is_null() && aff_val.as_i64().is_none() {
            return Err("备份文件中的 petAffection 必须是整数".to_string());
        }
    }

    let serialized_rpg = serde_json::to_string(&restored_rpg)
        .map_err(|e| format!("序列化 petRpg 失败：{e}"))?;
    let mirrored_affection = restored_rpg.bond.clamp(0, 100);

    let memory_written = restored_memory_json.is_some();
    repo.save_pet_backup_atomic(
        &serialized_rpg,
        restored_memory_json.as_deref(),
        mirrored_affection,
    )?;

    core.store = restored_rpg;
    core.dirty = false;
    core.last_flush_ms = now_ts_ms;
    Ok((core.store.to_dto(), memory_written))
}

// ============================================================================
// Global Runtime Singleton & AppHandle Integration
// ============================================================================

fn rpg_runtime() -> &'static Mutex<Option<PetRpgCore>> {
    static RUNTIME: OnceLock<Mutex<Option<PetRpgCore>>> = OnceLock::new();
    RUNTIME.get_or_init(|| Mutex::new(None))
}

struct PomodoroWakeCoordinator {
    generation: Mutex<u64>,
    cv: Condvar,
}

fn pomodoro_wake() -> &'static PomodoroWakeCoordinator {
    static WAKE: OnceLock<PomodoroWakeCoordinator> = OnceLock::new();
    WAKE.get_or_init(|| PomodoroWakeCoordinator {
        generation: Mutex::new(0),
        cv: Condvar::new(),
    })
}

/// Cancel any armed one-shot Pomodoro completion timer immediately (0 threads when idle).
pub fn cancel_pomodoro_wakeup() {
    if let Ok(mut gen) = pomodoro_wake().generation.lock() {
        *gen = gen.wrapping_add(1);
    }
    pomodoro_wake().cv.notify_all();
}

/// Arm a single one-shot completion wakeup for `ends_at_ms` so in-window mode (or hidden desktop
/// pet with Hub closed) settles & celebrates promptly at Pomodoro completion.
/// Uses a generation counter + Condvar so cancel/restart exits any prior thread immediately
/// (0 threads when no Pomodoro is active).
fn arm_pomodoro_wakeup(app: AppHandle, ends_at_ms: i64) {
    let my_gen = {
        let Ok(mut gen) = pomodoro_wake().generation.lock() else {
            return;
        };
        *gen = gen.wrapping_add(1);
        *gen
    };
    pomodoro_wake().cv.notify_all();

    let _ = std::thread::Builder::new()
        .name("zmemo-pomo-wake".to_string())
        .spawn(move || {
            let coord = pomodoro_wake();
            loop {
                let rem_ms = ends_at_ms.saturating_sub(now_ms());
                if rem_ms <= 0 {
                    break;
                }
                let Ok(gen) = coord.generation.lock() else {
                    return;
                };
                if *gen != my_gen {
                    return;
                }
                let wait = Duration::from_millis((rem_ms as u64).max(10));
                let Ok((gen_after, _)) = coord.cv.wait_timeout(gen, wait) else {
                    return;
                };
                if *gen_after != my_gen {
                    return;
                }
            }
            let still_current = coord
                .generation
                .lock()
                .map(|g| *g == my_gen)
                .unwrap_or(false);
            if still_current {
                let _ = check_pomodoro_completion(&app);
            }
        });
}

fn with_core<T, F>(app: &AppHandle, f: F) -> Result<T, String>
where
    F: FnOnce(&mut PetRpgCore, &NoteRepository, i64) -> Result<T, String>,
{
    let state = app
        .try_state::<AppState>()
        .ok_or_else(|| "application state not initialized".to_string())?;
    let ts = now_ms();
    let (result, arm_ends_at_ms) = {
        let mut guard = rpg_runtime()
            .lock()
            .map_err(|e| format!("pet rpg mutex poisoned: {e}"))?;
        let just_loaded = guard.is_none();
        let core = guard.get_or_insert_with(|| PetRpgCore::load_from_repo_at(&state.repo, ts));
        let pending_pomo_ends = if just_loaded
            && core.store.pomodoro.active
            && core.store.pomodoro.ends_at_ms > ts
        {
            Some(core.store.pomodoro.ends_at_ms)
        } else {
            None
        };
        (f(core, &state.repo, ts), pending_pomo_ends)
    };
    if let Some(ends_at_ms) = arm_ends_at_ms {
        arm_pomodoro_wakeup(app.clone(), ends_at_ms);
    }
    result
}

/// Initialize RPG store on app startup and re-arm any persisted in-progress Pomodoro one-shot
/// wakeup (or settle one that finished while closed). Spawns 0 threads when no Pomodoro is active.
pub fn init_on_startup(app: &AppHandle) {
    let Ok(expired_on_boot) = with_core(app, |core, _repo, ts| {
        Ok(core.store.pomodoro.active
            && core.store.pomodoro.ends_at_ms > 0
            && ts >= core.store.pomodoro.ends_at_ms)
    }) else {
        return;
    };
    if expired_on_boot {
        let _ = check_pomodoro_completion(app);
    }
}

pub fn emit_rpg_changed(app: &AppHandle, dto: &PetRpgStateDto) {
    for label in [HUB_LABEL, DESKTOP_PET_LABEL, DRAWER_LABEL] {
        if app.get_webview_window(label).is_some() {
            let _ = app.emit_to(label, EVENT_PET_RPG_CHANGED, dto);
        }
    }
    if let Some(host_label) = crate::window::pet::current_inwindow_pet_host_label() {
        if host_label.starts_with("sticky-") && app.get_webview_window(&host_label).is_some() {
            let _ = app.emit_to(&host_label, EVENT_PET_RPG_CHANGED, dto);
        }
    }
}

/// Snapshot current RPG indicators for `DesktopPetStateDto` without touching disk.
pub fn current_pet_snapshot(app: &AppHandle) -> PetRpgPetSnapshot {
    with_core(app, |core, _repo, ts| {
        core.settle_lazy_timers(ts);
        Ok(core.store.pet_snapshot())
    })
    .unwrap_or_default()
}

pub fn get_pet_rpg_state(app: &AppHandle) -> Result<PetRpgStateDto, String> {
    let (dto, snap, completed, settled_postcard) = with_core(app, |core, repo, ts| {
        let completed = core.tick_and_settle_pomodoro(repo, ts)?;
        let settled_postcard = core.settle_expedition_throttled_at(repo, ts)?;
        let _ = core.flush_if_dirty_throttled(repo, ts);
        Ok((
            core.store.to_dto(),
            core.store.pet_snapshot(),
            completed,
            settled_postcard,
        ))
    })?;
    crate::window::pet::sync_rpg_snapshot_to_pet(app, &snap, completed.as_ref());
    if let Some(ref postcard) = settled_postcard {
        crate::window::pet::notify_pet_expedition_returned(app, postcard);
    }
    if let Some(ref info) = completed {
        let _ = app.emit(
            EVENT_PET_SIGNAL,
            PetSignalPayload {
                signal: "pomodoro-completed".to_string(),
                count: Some(info.coins_added),
                message: None,
            },
        );
    }
    if completed.is_some() || settled_postcard.is_some() {
        emit_rpg_changed(app, &dto);
    }
    Ok(dto)
}

/// Called by `pet.rs` `controller_loop` or the one-shot Pomodoro wakeup when a deadline is reached.
pub fn check_pomodoro_completion(app: &AppHandle) -> Option<PomodoroCompletedInfo> {
    let Ok((dto, snap, completed, settled_postcard)) = with_core(app, |core, repo, ts| {
        let completed = core.tick_and_settle_pomodoro(repo, ts)?;
        let settled_postcard = core.settle_expedition_throttled_at(repo, ts)?;
        let _ = core.flush_if_dirty_throttled(repo, ts);
        Ok((
            core.store.to_dto(),
            core.store.pet_snapshot(),
            completed,
            settled_postcard,
        ))
    }) else {
        return None;
    };
    if completed.is_some() || settled_postcard.is_some() {
        crate::window::pet::sync_rpg_snapshot_to_pet(app, &snap, completed.as_ref());
        if let Some(ref postcard) = settled_postcard {
            crate::window::pet::notify_pet_expedition_returned(app, postcard);
        }
        emit_rpg_changed(app, &dto);
        if let Some(ref info) = completed {
            let _ = app.emit(
                EVENT_PET_SIGNAL,
                PetSignalPayload {
                    signal: "pomodoro-completed".to_string(),
                    count: Some(info.coins_added),
                    message: None,
                },
            );
        }
    }
    completed
}

/// Record Hook `success` reward strictly in memory (sets `dirty = true`, GUARANTEED 0 DB writes!).
pub fn record_hook_success_reward(app: &AppHandle) {
    let Ok((dto, snap, boxes)) = with_core(app, |core, _repo, ts| {
        let (_, boxes) = core.record_hook_success_at(ts);
        Ok((core.store.to_dto(), core.store.pet_snapshot(), boxes))
    }) else {
        return;
    };
    if boxes > 0 {
        crate::window::pet::sync_rpg_snapshot_to_pet(app, &snap, None);
    }
    if app.get_webview_window(HUB_LABEL).is_some() || boxes > 0 {
        emit_rpg_changed(app, &dto);
    }
}

pub fn claim_micro_event_reward(
    app: &AppHandle,
    coin_reward: u32,
) -> Result<(i64, PetRpgStateDto), String> {
    let (coins_added, dto, snap) = with_core(app, |core, repo, ts| {
        let (coins_added, dto) = core.claim_micro_event_at(repo, coin_reward, ts)?;
        Ok((coins_added, dto, core.store.pet_snapshot()))
    })?;
    crate::window::pet::sync_rpg_snapshot_to_pet(app, &snap, None);
    emit_rpg_changed(app, &dto);
    Ok((coins_added, dto))
}

/// Claim the once-per-logical-day off-work bonus when `pet_rpg_enabled` is on.
/// Returns the granted coin count (`8`) on first claim today, or `0` (with 0 writes) otherwise.
pub fn claim_off_work_bonus(app: &AppHandle, day_key: &str) -> i64 {
    let enabled = app
        .try_state::<AppState>()
        .and_then(|s| s.repo.get_settings().ok())
        .map(|cfg| cfg.pet_rpg_enabled)
        .unwrap_or(false);
    if !enabled {
        return 0;
    }
    let Ok((coins_added, dto, snap)) = with_core(app, |core, repo, ts| {
        let (coins, dto) = core.claim_off_work_bonus_at(repo, day_key, ts)?;
        Ok((coins, dto, core.store.pet_snapshot()))
    }) else {
        return 0;
    };
    if coins_added > 0 {
        crate::window::pet::sync_rpg_snapshot_to_pet(app, &snap, None);
        emit_rpg_changed(app, &dto);
    }
    coins_added
}

/// Export pet-only progression & memory JSON purely in memory (0 disk writes, strict privacy isolation).
pub fn pet_export_backup(app: &AppHandle) -> Result<PetBackupExportDto, String> {
    with_core(app, |core, repo, ts| {
        core.settle_lazy_timers(ts);
        let memory = pet_memory::snapshot_pet_memory_for_backup(repo);
        export_pet_backup_from_store(&core.store, &memory, ts)
    })
}

/// Export pet-only progression & memory JSON directly to Downloads (fallback app log/data dir)
/// and reveal it in Finder / Explorer (strictly pet-only JSON, zero notes/groups/tokens).
pub fn pet_save_backup_file(app: &AppHandle) -> Result<PetBackupFileExportDto, String> {
    let export = pet_export_backup(app)?;
    let (file_path, file_name) = crate::diagnostics::write_unique_export_file(
        app,
        "zmemo-pet-backup",
        "json",
        &export.json,
    )?;
    Ok(PetBackupFileExportDto {
        file_path,
        file_name,
        summary: export.summary,
    })
}

/// Validate and atomically restore a pet-only backup JSON, refreshing in-memory RPG & (if present)
/// memory caches and broadcasting `zmemo://pet-rpg-changed` + `zmemo://pet-memory-changed`.
/// Never cancels an active Pomodoro timer if validation/import fails, and preserves unflushed
/// `pet_memory` when the imported backup omits `petMemory`.
pub fn pet_import_backup(app: &AppHandle, json: String) -> Result<PetRpgStateDto, String> {
    let (dto, snap, memory_written) = with_core(app, |core, repo, ts| {
        let (dto, memory_written) = import_pet_backup_into_core(core, repo, &json, ts)?;
        Ok((dto, core.store.pet_snapshot(), memory_written))
    })?;
    // Only cancel prior Pomodoro timer AFTER validation & SQLite commit succeeded!
    cancel_pomodoro_wakeup();
    if memory_written {
        pet_memory::reload_after_backup_restore(app);
    }
    crate::window::pet::sync_rpg_snapshot_to_pet(app, &snap, None);
    emit_rpg_changed(app, &dto);
    Ok(dto)
}

pub fn pet_start_expedition(app: &AppHandle, route_id: String) -> Result<PetRpgStateDto, String> {
    let (route, dto, snap) = with_core(app, |core, repo, ts| {
        let (route, dto) = core.start_expedition_at(repo, &route_id, ts)?;
        Ok((route, dto, core.store.pet_snapshot()))
    })?;
    crate::window::pet::sync_rpg_snapshot_to_pet(app, &snap, None);
    crate::window::pet::notify_pet_expedition_started(app, &route.name, route.duration_minutes);
    emit_rpg_changed(app, &dto);
    Ok(dto)
}

pub fn pet_settle_expedition(app: &AppHandle) -> Result<PetRpgStateDto, String> {
    let (dto, snap, settled_postcard) = with_core(app, |core, repo, ts| {
        let settled = core.settle_expedition_at(repo, ts)?;
        Ok((core.store.to_dto(), core.store.pet_snapshot(), settled))
    })?;
    crate::window::pet::sync_rpg_snapshot_to_pet(app, &snap, None);
    if let Some(ref postcard) = settled_postcard {
        crate::window::pet::notify_pet_expedition_returned(app, postcard);
        emit_rpg_changed(app, &dto);
    }
    Ok(dto)
}

pub fn pet_toggle_prop(app: &AppHandle, prop_id: String) -> Result<PetRpgStateDto, String> {
    let (dto, snap) = with_core(app, |core, repo, ts| {
        let dto = core.toggle_prop_at(repo, &prop_id, ts)?;
        Ok((dto, core.store.pet_snapshot()))
    })?;
    crate::window::pet::sync_rpg_snapshot_to_pet(app, &snap, None);
    emit_rpg_changed(app, &dto);
    Ok(dto)
}

pub fn record_note_created(app: &AppHandle) {
    let Ok((dto, snap, boxes)) = with_core(app, |core, repo, ts| {
        let (_, boxes) = core.record_note_created_at(ts);
        let _ = core.flush_if_dirty_throttled(repo, ts);
        Ok((core.store.to_dto(), core.store.pet_snapshot(), boxes))
    }) else {
        return;
    };
    if boxes > 0 {
        crate::window::pet::sync_rpg_snapshot_to_pet(app, &snap, None);
    }
    if app.get_webview_window(HUB_LABEL).is_some() || boxes > 0 {
        emit_rpg_changed(app, &dto);
    }
}

pub fn record_note_completed(app: &AppHandle) {
    let Ok((dto, snap, boxes)) = with_core(app, |core, repo, ts| {
        let (_, boxes) = core.record_note_completed_at(ts);
        let _ = core.flush_if_dirty_throttled(repo, ts);
        Ok((core.store.to_dto(), core.store.pet_snapshot(), boxes))
    }) else {
        return;
    };
    if boxes > 0 {
        crate::window::pet::sync_rpg_snapshot_to_pet(app, &snap, None);
    }
    if app.get_webview_window(HUB_LABEL).is_some() || boxes > 0 {
        emit_rpg_changed(app, &dto);
    }
}

pub fn record_mouse_activity(app: &AppHandle, raw_points: i64) {
    let Ok((applied, boxes, dto, snap)) = with_core(app, |core, repo, ts| {
        let (applied, boxes) = core.record_mouse_charge_at(raw_points, ts);
        let _ = core.flush_if_dirty_throttled(repo, ts);
        Ok((applied, boxes, core.store.to_dto(), core.store.pet_snapshot()))
    }) else {
        return;
    };
    if applied == 0 {
        return;
    }
    if boxes > 0 {
        crate::window::pet::sync_rpg_snapshot_to_pet(app, &snap, None);
    }
    if app.get_webview_window(HUB_LABEL).is_some() || boxes > 0 {
        emit_rpg_changed(app, &dto);
    }
}

/// Read the live in-memory `bond` mirrored to legacy `0..=100` affection (0 DB writes).
pub fn get_bond_mirrored_affection(app: &AppHandle) -> i64 {
    with_core(app, |core, _repo, _ts| Ok(core.store.bond.clamp(0, 100))).unwrap_or(20)
}

/// Single source of truth for all affection / bond adjustments (click, pet, feed, note-done,
/// all-done, ball play). Updates in-memory `bond`, flushes only when `>= 5 min` throttle elapses,
/// broadcasts to open windows (including active in-window host even when `pet-hub` is closed),
/// and returns the mirrored `0..=100` legacy affection score.
pub fn adjust_bond_in_memory(app: &AppHandle, delta: i64) -> i64 {
    let Ok((mirrored, dto)) = with_core(app, |core, repo, ts| {
        let mirrored = core.adjust_bond_at(delta, ts);
        let _ = core.flush_if_dirty_throttled(repo, ts);
        Ok((mirrored, core.store.to_dto()))
    }) else {
        return 20;
    };
    if delta != 0 {
        emit_rpg_changed(app, &dto);
    }
    mirrored
}

/// Mirror legacy affection increments into RPG `bond` in memory.
pub fn sync_bond_from_legacy_delta(app: &AppHandle, delta: i64) {
    if delta == 0 {
        return;
    }
    let _ = adjust_bond_in_memory(app, delta);
}

pub fn pet_feed_item(app: &AppHandle, item_id: Option<String>) -> Result<PetRpgStateDto, String> {
    let (item, dto, snap) = with_core(app, |core, repo, ts| {
        let (item, dto) = core.feed_item_at(repo, item_id.as_deref(), ts)?;
        Ok((item, dto, core.store.pet_snapshot()))
    })?;
    crate::window::pet::sync_rpg_snapshot_to_pet(app, &snap, None);
    crate::window::pet::notify_pet_fed_item(app, item.name.as_str());
    emit_rpg_changed(app, &dto);
    Ok(dto)
}

pub fn pet_buy_item(app: &AppHandle, item_id: String) -> Result<PetRpgStateDto, String> {
    let (_item, dto, snap) = with_core(app, |core, repo, ts| {
        let (item, dto) = core.buy_item_at(repo, &item_id, ts)?;
        Ok((item, dto, core.store.pet_snapshot()))
    })?;
    crate::window::pet::sync_rpg_snapshot_to_pet(app, &snap, None);
    emit_rpg_changed(app, &dto);
    Ok(dto)
}

pub fn pet_open_mystery_box(app: &AppHandle) -> Result<MysteryBoxRewardDto, String> {
    let (reward, snap) = with_core(app, |core, repo, ts| {
        let reward = core.open_mystery_box_at(repo, ts)?;
        Ok((reward, core.store.pet_snapshot()))
    })?;
    crate::window::pet::sync_rpg_snapshot_to_pet(app, &snap, None);
    crate::window::pet::notify_pet_mystery_box_opened(app, &reward.reward_label);
    emit_rpg_changed(app, &reward.state);
    Ok(reward)
}

pub fn pet_start_pomodoro(
    app: &AppHandle,
    duration_minutes: u32,
    note_id: Option<String>,
    note_title: Option<String>,
) -> Result<PetRpgStateDto, String> {
    let (dto, snap) = with_core(app, |core, repo, ts| {
        let dto = core.start_pomodoro_at(repo, duration_minutes, note_id, note_title, ts)?;
        Ok((dto, core.store.pet_snapshot()))
    })?;
    arm_pomodoro_wakeup(app.clone(), dto.pomodoro.ends_at_ms);
    crate::window::pet::sync_rpg_snapshot_to_pet(app, &snap, None);
    crate::window::pet::notify_pet_pomodoro_started(
        app,
        dto.pomodoro.duration_minutes,
        dto.pomodoro.note_title.as_deref(),
    );
    emit_rpg_changed(app, &dto);
    Ok(dto)
}

pub fn pet_cancel_pomodoro(app: &AppHandle) -> Result<PetRpgStateDto, String> {
    cancel_pomodoro_wakeup();
    let (awarded_partial, partial_coins, _partial_xp, dto, snap) = with_core(app, |core, repo, ts| {
        let (awarded, coins, xp, dto) = core.cancel_pomodoro_at(repo, ts)?;
        Ok((awarded, coins, xp, dto, core.store.pet_snapshot()))
    })?;
    crate::window::pet::sync_rpg_snapshot_to_pet(app, &snap, None);
    crate::window::pet::notify_pet_pomodoro_cancelled(app, awarded_partial, partial_coins);
    emit_rpg_changed(app, &dto);
    Ok(dto)
}

pub fn pet_complete_pomodoro_note(
    app: &AppHandle,
    note_id: Option<String>,
) -> Result<PetRpgStateDto, String> {
    let target_note_id = with_core(app, |core, _repo, ts| {
        core.settle_lazy_timers(ts);
        let resolved = note_id
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .or_else(|| core.store.pomodoro.just_completed_note_id.clone());
        Ok(resolved)
    })?;

    let mut completed_note = false;
    if let Some(ref nid) = target_note_id {
        if let Some(state) = app.try_state::<AppState>() {
            if let Some((note, transitioned_to_done, prev_done_at)) =
                state.repo.mark_note_done(nid)?
            {
                if transitioned_to_done {
                    crate::window::pet_memory::record_note_done_toggle(
                        app,
                        note.is_done,
                        prev_done_at,
                    );
                    crate::commands::notes::notify_notes_changed(app, "note-toggled");
                    completed_note = true;
                }
            }
        }
    }

    let (dto, snap) = with_core(app, |core, repo, ts| {
        if completed_note {
            core.record_note_completed_at(ts);
        }
        core.store.pomodoro.just_completed_note_id = None;
        core.store.pomodoro.just_completed_note_title = None;
        core.dirty = true;
        let _ = core.flush_if_dirty_throttled(repo, ts);
        Ok((core.store.to_dto(), core.store.pet_snapshot()))
    })?;

    crate::window::pet::sync_rpg_snapshot_to_pet(app, &snap, None);
    emit_rpg_changed(app, &dto);
    Ok(dto)
}

/// Immediately flush dirty `pet_rpg_json` to SQLite on app quit / exit (no-op when clean -> 0 writes).
pub fn flush_pet_rpg_if_dirty(app: &AppHandle) {
    cancel_pomodoro_wakeup();
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let Ok(mut guard) = rpg_runtime().lock() else {
        return;
    };
    if let Some(ref mut core) = *guard {
        if core.dirty {
            let _ = core.flush_if_dirty_now(&state.repo, now_ms());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_loads_all_items_with_free_fallback_snack() {
        let catalog = get_catalog();
        let json = serde_json::to_value(&catalog).expect("serialize PetCatalogDto");
        assert!(json["items"].is_array(), "PetCatalogDto must serialize as {{ items: [...] }}");
        let items = catalog.items;
        assert_eq!(items.len(), 13);
        let biscuit = find_catalog_item(FREE_SNACK_ID).expect("free basic-biscuit must exist");
        assert_eq!(biscuit.price, 0);
        assert_eq!(biscuit.hunger_delta, 25);
        assert_eq!(biscuit.mood_delta, 4);
        assert_eq!(biscuit.bond_delta, 2);
        assert_eq!(biscuit.max_owned, 99);

        let snacks = items.iter().filter(|i| i.category == "snack").count();
        let props = items.iter().filter(|i| i.category == "prop").count();
        let automations = items.iter().filter(|i| i.category == "automation").count();
        assert_eq!(snacks, 5);
        assert_eq!(props, 5);
        assert_eq!(automations, 3);
    }

    #[test]
    fn migration_from_legacy_affection_and_reverse_mirror_cap_at_100() {
        let repo = NoteRepository::open_in_memory().expect("in-memory repo");
        repo.set_pet_affection(63).expect("seed legacy affection");

        let t0 = 1_700_000_000_000_i64;
        let mut core = PetRpgCore::load_from_repo_at(&repo, t0);
        assert_eq!(core.store.schema_version, 1);
        assert_eq!(core.store.bond, 63);
        assert_eq!(core.store.coins, 60);
        assert_eq!(core.store.hunger, 80);
        assert_eq!(core.store.mood_score, 70);
        assert_eq!(core.store.energy, 100);
        assert_eq!(core.store.level, 1);
        assert_eq!(core.store.xp, 0);
        assert!(!core.dirty, "initial migration flushed cleanly");

        // Increase bond beyond 100 -> pet_affection_score must reverse-mirror min(100, bond)
        core.store.bond = 145;
        core.dirty = true;
        core.flush_now(&repo, t0 + 1000).expect("flush");
        assert_eq!(repo.get_pet_affection(), 100);

        // Reload preserves full uncapped bond in pet_rpg_json
        let reloaded = PetRpgCore::load_from_repo_at(&repo, t0 + 5000);
        assert_eq!(reloaded.store.bond, 145);
    }

    #[test]
    fn lazy_hunger_never_decays_offline_while_energy_recovers_offline() {
        let repo = NoteRepository::open_in_memory().expect("in-memory repo");
        let t0 = 1_700_000_000_000_i64;
        let mut core = PetRpgCore::load_from_repo_at(&repo, t0);
        core.store.hunger = 50;
        core.store.energy = 40;
        core.store.last_online_tick_ms = t0;
        core.store.last_energy_tick_ms = t0;
        core.flush_now(&repo, t0).expect("persist baseline");

        // Simulate app closed (offline) for 2 full hours -> reload at t0 + 2h
        let t_reopen = t0 + 2 * 3_600_000;
        let mut reopened = PetRpgCore::load_from_repo_at(&repo, t_reopen);
        assert_eq!(reopened.store.hunger, 50, "hunger must NEVER decay while offline");
        assert_eq!(reopened.store.energy, 70, "energy must recover +15/hour offline (+30 in 2h)");
        assert!(!reopened.dirty, "lazy offline settlement must not dirty or trigger DB write");

        // Simulate app running online for 2 hours -> hunger decays -6/h (-12), energy recovers +30 (cap 100)
        let t_online = t_reopen + 2 * 3_600_000;
        reopened.store.settle_online_lazy(t_online);
        assert_eq!(reopened.store.hunger, 38);
        assert_eq!(reopened.store.energy, 100);
        assert!(!reopened.dirty, "lazy online settlement must stay in memory with 0 DB writes");

        // Online for 20 more hours -> hunger floors at 0 with zero death/level loss
        reopened.store.settle_online_lazy(t_online + 20 * 3_600_000);
        assert_eq!(reopened.store.hunger, 0);
        assert_eq!(reopened.store.level, 1);
    }

    #[test]
    fn throttled_dirty_flush_noop_when_clean_and_respects_5min_window() {
        let repo = NoteRepository::open_in_memory().expect("in-memory repo");
        let t0 = 1_700_000_000_000_i64;
        let mut core = PetRpgCore::load_from_repo_at(&repo, t0);

        // Clean -> 0 writes even after 10 minutes
        assert!(!core.flush_if_dirty_throttled(&repo, t0 + 600_000).unwrap());
        assert!(!core.flush_if_dirty_now(&repo, t0 + 600_000).unwrap());

        // Mark dirty via note creation -> throttled before 5 min, flushed at >= 5 min
        core.record_note_created_at(t0 + 10_000);
        assert!(core.dirty);
        assert!(!core.flush_if_dirty_throttled(&repo, t0 + 4 * 60_000).unwrap());
        assert!(core.dirty);
        assert!(core.flush_if_dirty_throttled(&repo, t0 + FLUSH_THROTTLE_MS).unwrap());
        assert!(!core.dirty);
    }

    #[test]
    fn behavior_charging_mouse_cap_and_mystery_box_settlement() {
        let repo = NoteRepository::open_in_memory().expect("in-memory repo");
        let t0 = 1_700_000_000_000_i64;
        let mut core = PetRpgCore::load_from_repo_at(&repo, t0);
        core.store.mood_score = 85; // energized (+25%)
        let coins_before = core.store.coins;

        // Anti-spam mouse cap: +20/min
        let mut total_mouse = 0;
        for i in 0..10 {
            let (applied, _) = core.record_mouse_charge_at(6, t0 + i * 2000);
            total_mouse += applied;
        }
        assert_eq!(total_mouse, 20);
        // Next minute window resets allowance
        let (applied_next, _) = core.record_mouse_charge_at(6, t0 + 61_000);
        assert_eq!(applied_next, 6);

        // Charge full box cycle (3000) -> 6 charge cycles + 1 mystery box
        let (cycles, boxes) = core.store.apply_charge(3000);
        assert_eq!(cycles, 6);
        assert_eq!(boxes, 1);
        assert_eq!(core.store.pending_boxes, 1);
        // Energized +25%: 15 * 1.25 = 19 coins per cycle => 6 * 19 = 114
        assert_eq!(core.store.coins, coins_before + 6 * 19);

        // Open mystery box
        let reward = core.open_mystery_box_at(&repo, t0 + 62_000).expect("open box");
        assert_eq!(reward.state.pending_boxes, 0);
        assert_eq!(reward.state.total_boxes_opened, 1);
        assert!(reward.coins_added > 0);
    }

    #[test]
    fn pomodoro_partial_credit_and_full_completion_preserve_bound_note() {
        let repo = NoteRepository::open_in_memory().expect("in-memory repo");
        let t0 = 1_700_000_000_000_i64;
        let mut core = PetRpgCore::load_from_repo_at(&repo, t0);
        let initial_coins = core.store.coins;

        // 1. Start 25m Pomodoro and cancel after 3m (< 5m) -> 0 penalty, 0 partial reward
        core.start_pomodoro_at(&repo, 25, None, None, t0).unwrap();
        let (awarded_short, c_short, x_short, dto_short) =
            core.cancel_pomodoro_at(&repo, t0 + 3 * 60_000).unwrap();
        assert!(!awarded_short);
        assert_eq!((c_short, x_short), (0, 0));
        assert!(!dto_short.pomodoro.active);
        assert_eq!(dto_short.coins, initial_coins);

        // 2. Start 25m Pomodoro and cancel after 10m (>= 5m) -> partial coins >= 5 and xp >= 8
        core.start_pomodoro_at(&repo, 25, None, None, t0 + 200_000)
            .unwrap();
        let (awarded_partial, c_partial, x_partial, dto_partial) =
            core.cancel_pomodoro_at(&repo, t0 + 200_000 + 10 * 60_000).unwrap();
        assert!(awarded_partial);
        assert!(c_partial >= 5);
        assert!(x_partial >= 8);
        assert!(!dto_partial.pomodoro.active);

        // 3. Start 25m Pomodoro bound to a note and let it finish
        let t_start = t0 + 2_000_000;
        let started = core
            .start_pomodoro_at(
                &repo,
                25,
                Some("note-123".to_string()),
                Some("写完单元测试".to_string()),
                t_start,
            )
            .unwrap();
        assert!(started.pomodoro.active);
        assert_eq!(started.pomodoro.ends_at_ms, t_start + 25 * 60_000);

        let completed = core
            .tick_and_settle_pomodoro(&repo, t_start + 25 * 60_000)
            .unwrap()
            .expect("pomodoro must settle at ends_at_ms");
        assert_eq!(completed.duration_minutes, 25);
        assert!(completed.coins_added >= 25);
        assert!(completed.xp_added >= 40);
        assert!(!core.store.pomodoro.active);
        assert_eq!(
            core.store.pomodoro.just_completed_note_id.as_deref(),
            Some("note-123")
        );
        assert_eq!(
            core.store.pomodoro.just_completed_note_title.as_deref(),
            Some("写完单元测试")
        );
        assert_eq!(core.store.total_pomodoro_count, 1);
    }

    #[test]
    fn buy_snack_feed_fallback_and_auto_equip_props() {
        let repo = NoteRepository::open_in_memory().expect("in-memory repo");
        let t0 = 1_700_000_000_000_i64;
        let mut core = PetRpgCore::load_from_repo_at(&repo, t0);
        core.store.hunger = 40;
        core.store.coins = 300;

        // Free fallback snack works without inventory
        let (_, fed_free) = core.feed_item_at(&repo, None, t0 + 1000).expect("free biscuit");
        assert_eq!(fed_free.hunger, 65);
        assert_eq!(fed_free.coins, 300);

        // Feeding unowned paid snack returns friendly error
        assert!(core.feed_item_at(&repo, Some("dried-fish"), t0 + 2000).is_err());

        // Buy dried-fish (18 coins) and feed it
        let (_, bought) = core.buy_item_at(&repo, "dried-fish", t0 + 3000).expect("buy fish");
        assert_eq!(bought.coins, 282);
        assert_eq!(bought.inventory.get("dried-fish").copied(), Some(1));
        assert!(!core.dirty, "buy_item must flush immediately");

        let (_, fed_fish) = core
            .feed_item_at(&repo, Some("dried-fish"), t0 + 4000)
            .expect("feed fish");
        assert_eq!(fed_fish.inventory.get("dried-fish"), None);
        assert_eq!(fed_fish.hunger, 100);

        // Buy 2 props -> auto-equipped up to max 2, maxOwned=1 prevents duplicates
        let (_, prop1) = core
            .buy_item_at(&repo, "prop-coffee-mug", t0 + 5000)
            .expect("buy prop 1");
        assert_eq!(prop1.active_props, vec!["prop-coffee-mug".to_string()]);
        assert!(core.buy_item_at(&repo, "prop-coffee-mug", t0 + 6000).is_err());
    }

    #[test]
    fn expedition_routes_embed_three_routes_with_four_plus_stories() {
        let full = crate::window::pet_expedition::expedition_routes();
        assert_eq!(full.len(), 3);
        let ids: Vec<&str> = full.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, vec!["balcony-sun", "recycle-treasure", "cyber-roof"]);
        for r in full {
            assert!(
                r.stories.len() >= 4,
                "route {} must have at least 4 stories",
                r.id
            );
        }
        let dto = crate::window::pet_expedition::get_expedition_routes();
        let json = serde_json::to_value(&dto).expect("serialize ExpeditionRoutesDto");
        assert_eq!(json["routes"][0]["id"], "balcony-sun");
        assert_eq!(json["routes"][0]["durationMinutes"], 15);
        assert_eq!(json["routes"][0]["energyCost"], 20);
        assert_eq!(json["routes"][1]["durationMinutes"], 30);
        assert_eq!(json["routes"][2]["durationMinutes"], 60);
    }

    #[test]
    fn expedition_validation_cross_restart_settlement_postcard_cap_and_charm_bonus() {
        let repo = NoteRepository::open_in_memory().expect("in-memory repo");
        let t0 = 1_700_000_000_000_i64;
        let mut core = PetRpgCore::load_from_repo_at(&repo, t0);

        // 1. Fails gently when hunger < 25
        core.store.hunger = 20;
        let hunger_err = core
            .start_expedition_at(&repo, "balcony-sun", t0)
            .expect_err("low hunger must fail");
        assert!(hunger_err.contains("肚子有点饿"));

        // 2. Fails gently when energy < route.energy_cost
        core.store.hunger = 80;
        core.store.energy = 15;
        let energy_err = core
            .start_expedition_at(&repo, "balcony-sun", t0)
            .expect_err("low energy must fail");
        assert!(energy_err.contains("精力不足"));

        // 3. Valid start deducts energy and persists activeExpedition immediately
        core.store.energy = 90;
        core.store.mood_score = 85; // energized (+25%)
        let (_, started) = core
            .start_expedition_at(&repo, "balcony-sun", t0)
            .expect("start balcony-sun");
        assert_eq!(started.energy, 70);
        assert!(!core.dirty, "start_expedition must flush immediately");
        let active = started.active_expedition.expect("active expedition set");
        assert_eq!(active.route_id, "balcony-sun");
        assert_eq!(active.ends_at_ms, t0 + 15 * 60_000);

        // 4. Fails gently if already on expedition
        let active_err = core
            .start_expedition_at(&repo, "recycle-treasure", t0 + 1000)
            .expect_err("double expedition must fail");
        assert!(active_err.contains("正在探险"));

        // 5. Simulate restart AFTER ends_at_ms -> cross-restart lazy settlement works!
        let mut reopened = PetRpgCore::load_from_repo_at(&repo, active.ends_at_ms + 5_000);
        assert!(reopened.store.active_expedition.is_some());
        let postcard = reopened
            .settle_expedition_at(&repo, active.ends_at_ms + 5_000)
            .expect("settle expedition")
            .expect("must produce postcard");
        assert!(reopened.store.active_expedition.is_none());
        assert_eq!(reopened.store.total_expeditions, 1);
        assert_eq!(reopened.store.postcards.len(), 1);
        assert_eq!(postcard.route_id, "balcony-sun");
        // Energized +25% on 18..=32 => 23..=40
        assert!(postcard.coins_earned >= 23 && postcard.coins_earned <= 40);

        // 6. `treasure-charm` boosts coins (+15%) and bonus item drop rate (+20%)
        let mut plain_coins_sum = 0i64;
        let mut plain_drops = 0u32;
        let mut charm_coins_sum = 0i64;
        let mut charm_drops = 0u32;

        let mut plain = PetRpgCore::load_from_repo_at(&repo, t0);
        plain.rng_state = 0x1234_5678_9ABC_DEF0;
        let mut charmed = PetRpgCore::load_from_repo_at(&repo, t0);
        charmed.rng_state = 0x1234_5678_9ABC_DEF0;
        charmed.store.inventory.insert(TREASURE_CHARM_ID.to_string(), 1);

        for i in 0..80_i64 {
            let ts = t0 + i * 3_600_000;
            plain.store.hunger = 80;
            plain.store.energy = 100;
            plain.store.mood_score = 70;
            plain.start_expedition_at(&repo, "cyber-roof", ts).unwrap();
            let p_card = plain
                .settle_expedition_at(&repo, ts + 60 * 60_000)
                .unwrap()
                .unwrap();
            plain_coins_sum += p_card.coins_earned;
            if p_card.bonus_item_id.is_some() {
                plain_drops += 1;
            }

            charmed.store.hunger = 80;
            charmed.store.energy = 100;
            charmed.store.mood_score = 70;
            charmed.start_expedition_at(&repo, "cyber-roof", ts).unwrap();
            let c_card = charmed
                .settle_expedition_at(&repo, ts + 60 * 60_000)
                .unwrap()
                .unwrap();
            charm_coins_sum += c_card.coins_earned;
            if c_card.bonus_item_id.is_some() {
                charm_drops += 1;
            }
        }
        assert!(
            charm_coins_sum > plain_coins_sum,
            "treasure-charm must increase expedition coins ({charm_coins_sum} vs {plain_coins_sum})"
        );
        assert!(
            charm_drops > plain_drops,
            "treasure-charm must increase expedition bonus drops ({charm_drops} vs {plain_drops})"
        );

        // 7. Postcards strictly capped at newest 100
        for i in 80..110_i64 {
            let ts = t0 + i * 3_600_000;
            plain.store.hunger = 80;
            plain.store.energy = 100;
            plain.start_expedition_at(&repo, "balcony-sun", ts).unwrap();
            plain
                .settle_expedition_at(&repo, ts + 15 * 60_000)
                .unwrap()
                .unwrap();
        }
        assert_eq!(plain.store.postcards.len(), MAX_POSTCARDS);
        assert!(plain.store.postcards[0].created_at_ms >= plain.store.postcards[99].created_at_ms);
    }

    #[test]
    fn pet_toggle_prop_ownership_check_and_max_two_eviction() {
        let repo = NoteRepository::open_in_memory().expect("in-memory repo");
        let t0 = 1_700_000_000_000_i64;
        let mut core = PetRpgCore::load_from_repo_at(&repo, t0);
        core.store.coins = 1000;

        // Rejects non-prop and unowned prop
        assert!(core.toggle_prop_at(&repo, "dried-fish", t0).is_err());
        assert!(core.toggle_prop_at(&repo, "prop-coffee-mug", t0).is_err());

        // Buy 3 props -> first 2 auto-equip
        core.buy_item_at(&repo, "prop-coffee-mug", t0 + 1000).unwrap();
        core.buy_item_at(&repo, "prop-mini-plant", t0 + 2000).unwrap();
        let (_, after_third) = core
            .buy_item_at(&repo, "prop-cardboard-box", t0 + 3000)
            .unwrap();
        assert_eq!(
            after_third.active_props,
            vec!["prop-coffee-mug".to_string(), "prop-mini-plant".to_string()]
        );

        // Toggling 3rd prop evicts oldest (`prop-coffee-mug`) so max 2 remain
        let swapped = core
            .toggle_prop_at(&repo, "prop-cardboard-box", t0 + 4000)
            .expect("equip 3rd prop");
        assert_eq!(
            swapped.active_props,
            vec![
                "prop-mini-plant".to_string(),
                "prop-cardboard-box".to_string()
            ]
        );
        assert_eq!(core.store.pet_snapshot().active_props, swapped.active_props);

        // Toggling active prop removes it cleanly
        let removed = core
            .toggle_prop_at(&repo, "prop-mini-plant", t0 + 5000)
            .expect("unequip prop");
        assert_eq!(removed.active_props, vec!["prop-cardboard-box".to_string()]);
    }

    #[test]
    fn lazy_auto_feeder_and_lucky_bonsai_work_with_zero_extra_timers() {
        let repo = NoteRepository::open_in_memory().expect("in-memory repo");
        let t0 = 1_700_000_000_000_i64;
        let mut core = PetRpgCore::load_from_repo_at(&repo, t0);
        core.store.coins = 1000;
        core.buy_item_at(&repo, AUTO_FEEDER_ID, t0).unwrap();
        core.buy_item_at(&repo, "cream-puff", t0).unwrap(); // price 25
        core.buy_item_at(&repo, "dried-fish", t0).unwrap(); // price 18 (cheapest)
        core.store.hunger = 32;
        core.store.mood_score = 50;
        core.store.energy = 80;
        core.store.last_online_tick_ms = t0;
        core.flush_now(&repo, t0).unwrap();

        // Advance 30 minutes online -> hunger decays -3 (32 -> 29 < 30) -> auto-feeder consumes cheapest (`dried-fish`)
        let t1 = t0 + 30 * 60_000;
        let mutated = core.settle_lazy_timers(t1);
        assert!(mutated, "auto-feeder must trigger when hunger < 30");
        assert!(core.dirty, "auto-feeder mutation must mark dirty");
        assert_eq!(core.store.inventory.get("dried-fish"), None);
        assert_eq!(core.store.inventory.get("cream-puff").copied(), Some(1));
        assert_eq!(core.store.hunger, 29 + 35); // 64
        assert_eq!(core.store.mood_score, 50 + 14); // 64

        // Out of stock -> graceful no-op with zero errors/penalties
        core.store.inventory.remove("cream-puff");
        core.store.hunger = 20;
        core.dirty = false;
        let noop = core.settle_lazy_timers(t1 + 60_000);
        assert!(!noop);
        assert!(!core.dirty);
        assert_eq!(core.store.hunger, 20);

        // `lucky-bonsai`: +3 coins/hr online, capped at 24 per burst
        core.store.coins = 500;
        core.buy_item_at(&repo, LUCKY_BONSAI_ID, t1 + 60_000).unwrap(); // costs 450 -> 50 left
        let t_bonsai = t1 + 60_000;
        assert_eq!(core.store.coins, 50);
        core.dirty = false;

        // 2.5 online hours -> +6 coins (preserves 30m remainder)
        assert!(core.settle_lazy_timers(t_bonsai + 150 * 60_000));
        assert_eq!(core.store.coins, 56);
        assert!(core.dirty);

        // Another 30m -> completes 3rd full hour -> +3 coins
        core.dirty = false;
        assert!(core.settle_lazy_timers(t_bonsai + 180 * 60_000));
        assert_eq!(core.store.coins, 59);

        // 20 online hours burst -> capped at +24 coins
        core.dirty = false;
        assert!(core.settle_lazy_timers(t_bonsai + 23 * 3_600_000));
        assert_eq!(core.store.coins, 59 + 24);

        // Hook success reward grants +10 coins, +15 xp, +40 charge in memory
        let coins_before = core.store.coins;
        let charge_before = core.store.charge_progress;
        core.record_hook_success_at(t_bonsai + 23 * 3_600_000 + 1000);
        assert_eq!(core.store.coins, coins_before + 10);
        assert_eq!(core.store.charge_progress, charge_before + 40);
        assert!(core.dirty);
    }

    #[test]
    fn p2_micro_event_claim_reward_adds_coins_with_energized_bonus_and_10_xp() {
        let repo = NoteRepository::open_in_memory().expect("in-memory repo");
        let t0 = 1_700_000_000_000_i64;
        let mut core = PetRpgCore::load_from_repo_at(&repo, t0);

        // Normal mood (< 80): exact coinReward + 10 xp
        core.store.mood_score = 70;
        let coins0 = core.store.coins;
        let xp0 = core.store.xp;
        let (added, dto) = core.claim_micro_event_at(&repo, 12, t0 + 1000).expect("claim");
        assert_eq!(added, 12);
        assert_eq!(dto.coins, coins0 + 12);
        assert_eq!(dto.xp, xp0 + 10);

        // Energized mood (>= 80): +25% coin bonus + 10 xp
        core.store.mood_score = 90;
        let coins1 = core.store.coins;
        let xp1 = core.store.xp;
        let (added_boosted, dto2) = core
            .claim_micro_event_at(&repo, 16, t0 + 2000)
            .expect("claim energized");
        assert_eq!(added_boosted, 20); // 16 * 1.25 = 20
        assert_eq!(dto2.coins, coins1 + 20);
        assert_eq!(dto2.xp, xp1 + 10);
    }

    #[test]
    fn p2_pet_backup_export_restore_roundtrip_privacy_and_validation() {
        use crate::db::{
            CreateGroupInput, CreateNoteInput, ListNotesQuery, StickyWindowDto,
            UpdateSettingsInput,
        };
        use crate::window::pet_memory::{PetMemoryStore, PetProfileMemory};

        let src_repo = NoteRepository::open_in_memory().expect("src repo");
        let secret_group = src_repo
            .create_group(CreateGroupInput {
                name: "SECRET_GROUP_PRIVATE".to_string(),
                color: "#FF0000".to_string(),
            })
            .expect("create group");
        let secret_note = src_repo
            .create_note(CreateNoteInput {
                title: "TOP_SECRET_NOTE_TITLE".to_string(),
                content: Some("CONFIDENTIAL_NOTE_BODY_12345".to_string()),
                group_id: Some(secret_group.id.clone()),
                remind_at: None,
                remind_repeat: None,
                is_private: None,
            })
            .expect("create note");
        src_repo
            .update_settings(UpdateSettingsInput {
                pet_hook_enabled: Some(true),
                pet_hook_token: Some("SUPER_SECRET_HOOK_TOKEN_999".to_string()),
                custom_sticker_data_url: Some(Some("data:image/png;base64,SECRETSTICKER".to_string())),
                ..Default::default()
            })
            .expect("configure sensitive settings");

        let t0 = 1_760_000_000_000_i64;
        let mut src_core = PetRpgCore::load_from_repo_at(&src_repo, t0);
        src_core.store.level = 7;
        src_core.store.xp = 45;
        src_core.store.bond = 135;
        src_core.store.coins = 888;
        src_core.store.hunger = 75;
        src_core.store.mood_score = 88;
        src_core.store.energy = 64;
        src_core.store.inventory.insert("dried-fish".to_string(), 3);
        src_core.store.inventory.insert("prop-mini-plant".to_string(), 1);
        src_core.store.active_props = vec!["prop-mini-plant".to_string()];
        // Bind a note title to Pomodoro to prove export scrubs note references!
        src_core.store.pomodoro.note_id = Some(secret_note.id.clone());
        src_core.store.pomodoro.note_title = Some(secret_note.title.clone());
        src_core.store.postcards.push(PetPostcardDto {
            id: "pc-1".to_string(),
            route_id: "balcony-sun".to_string(),
            route_name: "阳台巡逻".to_string(),
            title: "窗台光斑".to_string(),
            story: "暖洋洋的一天".to_string(),
            icon: "☀️".to_string(),
            coins_earned: 25,
            bonus_item_id: None,
            bonus_item_name: None,
            created_at_ms: t0,
        });

        let mut src_mem = PetMemoryStore::default();
        src_mem.pets.insert(
            "xiaoman".to_string(),
            PetProfileMemory {
                birthday: Some("2024-03-15".to_string()),
                adopted_date: Some("2025-01-01".to_string()),
                first_seen_date: Some("2025-01-01".to_string()),
            },
        );
        src_mem.pets.insert(
            "cat".to_string(),
            PetProfileMemory {
                birthday: None,
                adopted_date: None,
                first_seen_date: Some("2025-06-01".to_string()),
            },
        );

        let exported =
            export_pet_backup_from_store(&src_core.store, &src_mem, t0).expect("export backup");
        assert!(exported.file_name.starts_with("zmemo-pet-backup-"));
        assert!(exported.file_name.ends_with(".json"));
        assert_eq!(exported.summary.level, 7);
        assert_eq!(exported.summary.bond, 135);
        assert_eq!(exported.summary.coins, 888);
        assert_eq!(exported.summary.postcards_count, 1);
        assert_eq!(exported.summary.companion_species_count, 2);

        // STRICT PRIVACY ISOLATION: exported JSON must NEVER contain note text, group, sticker, or hook token
        for forbidden in [
            "TOP_SECRET_NOTE_TITLE",
            "CONFIDENTIAL_NOTE_BODY_12345",
            "SECRET_GROUP_PRIVATE",
            "SUPER_SECRET_HOOK_TOKEN_999",
            "SECRETSTICKER",
        ] {
            assert!(
                !exported.json.contains(forbidden),
                "exported pet backup must never leak '{forbidden}'"
            );
        }

        // Verify DTO camelCase serialization keys
        let export_val = serde_json::to_value(&exported).expect("serialize export dto");
        assert!(export_val["fileName"].is_string());
        assert_eq!(export_val["summary"]["postcardsCount"], 1);
        assert_eq!(export_val["summary"]["companionSpeciesCount"], 2);

        // Restore into a second repo that has its own notes, groups, stickies, and settings
        let dst_repo = NoteRepository::open_in_memory().expect("dst repo");
        let dst_group = dst_repo
            .create_group(CreateGroupInput {
                name: "USER_KEEP_GROUP".to_string(),
                color: "#00FF00".to_string(),
            })
            .expect("dst group");
        let dst_note = dst_repo
            .create_note(CreateNoteInput {
                title: "USER_KEEP_NOTE".to_string(),
                content: Some("DO_NOT_TOUCH".to_string()),
                group_id: Some(dst_group.id.clone()),
                remind_at: None,
                remind_repeat: None,
                is_private: None,
            })
            .expect("dst note");
        let _dst_sticky = dst_repo
            .upsert_sticky_window(&StickyWindowDto {
                id: "sticky-keep-1".to_string(),
                target_type: "note".to_string(),
                target_id: dst_note.id.clone(),
                skin_id: None,
                x: 120.0,
                y: 120.0,
                width: 300.0,
                height: 240.0,
                always_on_top: true,
                click_through: false,
                is_open: true,
                bound_app_id: None,
                bound_app_name: None,
            })
            .expect("dst sticky");
        dst_repo
            .update_settings(UpdateSettingsInput {
                skin_id: Some("cyber-neon".to_string()),
                pet_hook_token: Some("KEEP_DST_HOOK_TOKEN_XYZ".to_string()),
                ..Default::default()
            })
            .expect("dst settings");

        let mut dst_core = PetRpgCore::load_from_repo_at(&dst_repo, t0 + 10_000);

        // Validation rejections: oversized, malformed, wrong kind, wrong schemaVersion, missing petRpg
        let huge = " ".repeat(PET_BACKUP_MAX_BYTES + 1);
        assert!(import_pet_backup_into_core(&mut dst_core, &dst_repo, &huge, t0 + 20_000).is_err());
        assert!(import_pet_backup_into_core(&mut dst_core, &dst_repo, "{bad json", t0 + 20_000).is_err());
        assert!(import_pet_backup_into_core(
            &mut dst_core,
            &dst_repo,
            r#"{"schemaVersion":1,"kind":"other-kind","petRpg":{}}"#,
            t0 + 20_000
        )
        .is_err());
        assert!(import_pet_backup_into_core(
            &mut dst_core,
            &dst_repo,
            r#"{"schemaVersion":2,"kind":"zmemo-pet-backup","petRpg":{}}"#,
            t0 + 20_000
        )
        .is_err());
        assert!(import_pet_backup_into_core(
            &mut dst_core,
            &dst_repo,
            r#"{"schemaVersion":1,"kind":"zmemo-pet-backup"}"#,
            t0 + 20_000
        )
        .is_err());

        // Clamping & sanitization of out-of-range fields and unknown items
        let many_postcards: Vec<serde_json::Value> = (0..120)
            .map(|i| {
                serde_json::json!({
                    "id": format!("pc-{i}"),
                    "routeId": "balcony-sun",
                    "routeName": "阳台巡逻",
                    "title": "t",
                    "story": "s",
                    "icon": "☀️",
                    "coinsEarned": 10,
                    "createdAtMs": t0
                })
            })
            .collect();
        let dirty_backup = serde_json::json!({
            "schemaVersion": 1,
            "kind": "zmemo-pet-backup",
            "petRpg": {
                "schemaVersion": 1,
                "level": 0,
                "xp": -99,
                "bond": -10,
                "coins": -50,
                "hunger": 999,
                "moodScore": -42,
                "energy": 250,
                "chargeProgress": 999_999_999,
                "boxCycleProgress": 999_999_999,
                "pomodoro": {
                    "active": true,
                    "durationMinutes": 25,
                    "noteId": "foreign-note-id",
                    "noteTitle": "FOREIGN_SECRET_TITLE",
                    "justCompletedNoteId": "foreign-done-id",
                    "justCompletedNoteTitle": "FOREIGN_DONE_TITLE"
                },
                "inventory": {
                    "fake-hacked-item": 999,
                    "prop-mini-plant": 5,
                    "prop-neon-lamp": 1,
                    "prop-cardboard-box": 1,
                    "dried-fish": 999
                },
                "activeProps": [
                    "fake-prop",
                    "prop-mini-plant",
                    "prop-mini-plant",
                    "prop-neon-lamp",
                    "prop-cardboard-box"
                ],
                "postcards": many_postcards
            }
        });
        let (sanitized, mem_written_dirty) = import_pet_backup_into_core(
            &mut dst_core,
            &dst_repo,
            &dirty_backup.to_string(),
            t0 + 30_000,
        )
        .expect("import dirty backup");
        assert!(!mem_written_dirty, "backup without petMemory must report memory_written == false");
        assert_eq!(sanitized.level, 1);
        assert_eq!(sanitized.xp, 0);
        assert_eq!(sanitized.bond, 0);
        assert_eq!(sanitized.coins, 0);
        assert_eq!(sanitized.hunger, 100);
        assert_eq!(sanitized.mood_score, 0);
        assert_eq!(sanitized.energy, 100);
        assert_eq!(sanitized.charge_progress, CHARGE_CYCLE_TARGET - 1);
        assert_eq!(sanitized.box_cycle_progress, BOX_CYCLE_TARGET - 1);
        assert!(sanitized.pomodoro.note_id.is_none());
        assert!(sanitized.pomodoro.note_title.is_none());
        assert!(sanitized.pomodoro.just_completed_note_id.is_none());
        assert!(sanitized.pomodoro.just_completed_note_title.is_none());
        assert_eq!(sanitized.postcards.len(), MAX_POSTCARDS);
        assert_eq!(sanitized.active_props.len(), MAX_ACTIVE_PROPS);
        assert!(!sanitized.inventory.contains_key("fake-hacked-item"));
        assert_eq!(sanitized.inventory.get("prop-mini-plant").copied(), Some(1));
        assert_eq!(sanitized.inventory.get("dried-fish").copied(), Some(99));

        // Now import the clean exported backup -> full roundtrip succeeds!
        let (restored, mem_written_clean) = import_pet_backup_into_core(
            &mut dst_core,
            &dst_repo,
            &exported.json,
            t0 + 40_000,
        )
        .expect("import valid backup");
        assert!(mem_written_clean, "backup with petMemory must report memory_written == true");
        assert_eq!(restored.level, 7);
        assert_eq!(restored.xp, 45);
        assert_eq!(restored.bond, 135);
        assert_eq!(restored.coins, 888);
        assert_eq!(restored.hunger, 75);
        assert_eq!(restored.mood_score, 88);
        assert_eq!(restored.energy, 64);
        assert_eq!(restored.postcards.len(), 1);
        assert_eq!(restored.active_props, vec!["prop-mini-plant".to_string()]);
        assert_eq!(dst_repo.get_pet_affection(), 100, "mirrored affection capped at 100");

        let restored_mem = pet_memory::load_pet_memory(&dst_repo);
        assert_eq!(restored_mem.pets.len(), 2);
        assert_eq!(
            restored_mem.pets.get("xiaoman").and_then(|p| p.birthday.as_deref()),
            Some("2024-03-15")
        );

        // Verify dst_repo's notes, groups, sticky windows, and settings are 100% UNTOUCHED!
        let notes = dst_repo
            .list_notes(ListNotesQuery::default())
            .expect("list dst notes");
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0].title, "USER_KEEP_NOTE");
        assert_eq!(notes[0].content, "DO_NOT_TOUCH");

        let groups = dst_repo.list_groups().expect("list dst groups");
        assert!(groups.iter().any(|g| g.name == "USER_KEEP_GROUP"));

        let stickies = dst_repo
            .list_open_sticky_windows()
            .expect("list dst stickies");
        assert_eq!(stickies.len(), 1);
        assert_eq!(stickies[0].target_id, dst_note.id);

        let dst_settings = dst_repo.get_settings().expect("dst settings");
        assert_eq!(dst_settings.skin_id, "cyber-neon");
        assert_eq!(dst_settings.pet_hook_token, "KEEP_DST_HOOK_TOKEN_XYZ");
    }

    #[test]
    fn review_fixes_clamping_empty_backup_rejection_bond_unity_and_hook_zero_write() {
        let repo = NoteRepository::open_in_memory().expect("in-memory repo");
        let t0 = 1_760_000_000_000_i64;

        // 1. Crafted huge chargeProgress / boxCycleProgress / xp clamped on SQLite load
        let crafted_db_json = serde_json::json!({
            "schemaVersion": 1,
            "level": 3,
            "xp": 999_999_999,
            "chargeProgress": 999_999_999,
            "boxCycleProgress": 999_999_999
        });
        repo.set_meta(META_PET_RPG_JSON, &crafted_db_json.to_string())
            .expect("seed crafted rpg json");
        let mut loaded = PetRpgCore::load_from_repo_at(&repo, t0);
        assert_eq!(loaded.store.level, 3);
        assert_eq!(loaded.store.xp, xp_for_next_level(3) - 1);
        assert_eq!(loaded.store.charge_progress, CHARGE_CYCLE_TARGET - 1);
        assert_eq!(loaded.store.box_cycle_progress, BOX_CYCLE_TARGET - 1);

        // 2. Reject empty petRpg: {}, missing/unknown nested schemaVersion, and unknown petMemory version
        assert!(import_pet_backup_into_core(
            &mut loaded,
            &repo,
            r#"{"schemaVersion":1,"kind":"zmemo-pet-backup","petRpg":{}}"#,
            t0 + 1000
        )
        .is_err());
        assert!(import_pet_backup_into_core(
            &mut loaded,
            &repo,
            r#"{"schemaVersion":1,"kind":"zmemo-pet-backup","petRpg":{"level":2}}"#,
            t0 + 1000
        )
        .is_err());
        assert!(import_pet_backup_into_core(
            &mut loaded,
            &repo,
            r#"{"schemaVersion":1,"kind":"zmemo-pet-backup","petRpg":{"schemaVersion":99,"level":2}}"#,
            t0 + 1000
        )
        .is_err());
        assert!(import_pet_backup_into_core(
            &mut loaded,
            &repo,
            r#"{"schemaVersion":1,"kind":"zmemo-pet-backup","petRpg":{"schemaVersion":1,"level":2},"petMemory":{"version":99}}"#,
            t0 + 1000
        )
        .is_err());

        // Also verify export scrubs all 4 Pomodoro note fields
        loaded.store.pomodoro.note_id = Some("n-1".to_string());
        loaded.store.pomodoro.note_title = Some("SECRET_POMO_NOTE".to_string());
        loaded.store.pomodoro.just_completed_note_id = Some("n-2".to_string());
        loaded.store.pomodoro.just_completed_note_title = Some("SECRET_DONE_NOTE".to_string());
        let exported =
            export_pet_backup_from_store(&loaded.store, &PetMemoryStore::default(), t0 + 2000)
                .expect("export");
        assert!(!exported.json.contains("SECRET_POMO_NOTE"));
        assert!(!exported.json.contains("SECRET_DONE_NOTE"));
        assert!(!exported.json.contains("n-1"));
        assert!(!exported.json.contains("n-2"));

        // 3. Unified bond single-delta accuracy (feed +2, note-done +2, all-done +5) with zero overwrite
        let repo2 = NoteRepository::open_in_memory().expect("repo2");
        let mut core = PetRpgCore::load_from_repo_at(&repo2, t0);
        assert_eq!(core.store.bond, 20);
        assert_eq!(repo2.get_pet_affection(), 20);
        let (_, _) = core.feed_item_at(&repo2, None, t0 + 1000).expect("free biscuit (+2 bond)");
        assert_eq!(core.store.bond, 22);
        let m1 = core.adjust_bond_at(2, t0 + 2000); // note-completed (+2)
        assert_eq!(m1, 24);
        let m2 = core.adjust_bond_at(5, t0 + 3000); // all-done (+5)
        assert_eq!(m2, 29);
        assert_eq!(core.store.bond, 29);
        // Before 5-min throttle, DB is NOT touched yet (0 SSD wear)
        assert_eq!(repo2.get_pet_affection(), 20);
        // On flush, bond and mirrored pet_affection_score stay strictly consistent (29 == 29)
        core.flush_now(&repo2, t0 + 4000).expect("flush");
        assert_eq!(repo2.get_pet_affection(), 29);
        let reloaded = PetRpgCore::load_from_repo_at(&repo2, t0 + 5000);
        assert_eq!(reloaded.store.bond, 29);

        // 4. Hook success writes 0 bytes to DB immediately (dirty flag only, even past 5-min throttle)
        let db_before = repo2.get_meta(META_PET_RPG_JSON).expect("read before");
        let coins_before = core.store.coins;
        core.dirty = false;
        let _ = core.record_hook_success_at(t0 + 15 * 60_000);
        assert!(core.dirty, "hook success must mark dirty in memory");
        assert_eq!(core.store.coins, coins_before + 10);
        let db_after = repo2.get_meta(META_PET_RPG_JSON).expect("read after");
        assert_eq!(db_before, db_after, "hook success must write 0 bytes to SQLite immediately");
    }

    #[test]
    fn claim_off_work_bonus_preserves_uncapped_bond_above_100() {
        let repo = NoteRepository::open_in_memory().expect("in-memory repo");
        let t0 = 1_760_000_000_000_i64;
        let mut core = PetRpgCore::load_from_repo_at(&repo, t0);
        core.store.bond = 250;

        let (coins_added, dto) = core
            .claim_off_work_bonus_at(&repo, "2026-12-25", t0 + 1000)
            .expect("claim off-work bonus");
        assert_eq!(coins_added, 8);
        assert_eq!(dto.bond, 252);
        assert_eq!(core.store.bond, 252);
        assert_eq!(repo.get_pet_affection(), 100);

        let (coins_repeat, dto_repeat) = core
            .claim_off_work_bonus_at(&repo, "2026-12-25", t0 + 2000)
            .expect("repeat off-work claim same day");
        assert_eq!(coins_repeat, 0);
        assert_eq!(dto_repeat.bond, 252);

        let reloaded = PetRpgCore::load_from_repo_at(&repo, t0 + 3000);
        assert_eq!(reloaded.store.bond, 252);
    }
}
