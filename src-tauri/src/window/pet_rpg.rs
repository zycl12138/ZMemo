use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use crate::db::schema::META_PET_RPG_JSON;
use crate::db::{now_ms, NoteRepository};
use crate::state::AppState;
use crate::window::drawer::DRAWER_LABEL;
use crate::window::hub::HUB_LABEL;
use crate::window::pet::DESKTOP_PET_LABEL;

pub const EVENT_PET_RPG_CHANGED: &str = "zmemo://pet-rpg-changed";
pub const SCHEMA_VERSION: u32 = 1;
pub const CHARGE_CYCLE_TARGET: i64 = 500;
pub const BOX_CYCLE_TARGET: i64 = 3000;
pub const MAX_PENDING_BOXES: u32 = 9;
pub const MAX_ACTIVE_PROPS: usize = 2;
pub const FREE_SNACK_ID: &str = "basic-biscuit";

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

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PetRpgPetSnapshot {
    pub pending_boxes: u32,
    pub pomodoro_active: bool,
    pub pomodoro_ends_at_ms: i64,
    pub pomodoro_note_id: Option<String>,
    pub pomodoro_note_title: Option<String>,
    pub bond: i64,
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
    pub last_online_tick_ms: i64,
    #[serde(default)]
    pub last_energy_tick_ms: i64,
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
            last_online_tick_ms: now_ts_ms,
            last_energy_tick_ms: now_ts_ms,
        }
    }

    pub fn is_energized(&self) -> bool {
        self.mood_score >= 80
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
        self.xp = self.xp.max(0);
        self.bond = self.bond.max(0);
        self.coins = self.coins.max(0);
        self.hunger = self.hunger.clamp(0, 100);
        self.mood_score = self.mood_score.clamp(0, 100);
        self.energy = self.energy.clamp(0, 100);
        self.charge_progress = self.charge_progress.max(0);
        self.box_cycle_progress = self.box_cycle_progress.max(0);
        self.pending_boxes = self.pending_boxes.min(MAX_PENDING_BOXES);
        self.inventory.retain(|_, count| *count > 0);
        self.active_props.truncate(MAX_ACTIVE_PROPS);
        if self.last_energy_tick_ms <= 0 {
            self.last_energy_tick_ms = now_ts_ms;
        }
        if self.last_online_tick_ms <= 0 {
            self.last_online_tick_ms = now_ts_ms;
        }
    }

    /// Settle offline time upon loading from SQLite:
    /// - Energy recovers `+15/hour` offline (capped at 100).
    /// - Hunger NEVER decays while offline; reset `last_online_tick_ms = now_ts_ms`.
    pub fn settle_on_load(&mut self, now_ts_ms: i64) {
        self.sanitize(now_ts_ms);
        self.settle_energy_lazy(now_ts_ms);
        self.last_online_tick_ms = now_ts_ms;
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

    /// Settle lazy hunger/energy and check whether an active Pomodoro reached `ends_at_ms`.
    /// Returns `Some(PomodoroCompletedInfo)` when a Pomodoro just completed (flushed immediately).
    pub fn tick_and_settle_pomodoro(
        &mut self,
        repo: &NoteRepository,
        now_ts_ms: i64,
    ) -> Result<Option<PomodoroCompletedInfo>, String> {
        self.store.settle_online_lazy(now_ts_ms);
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
            self.flush_now(repo, now_ts_ms)?;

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
        self.store.settle_online_lazy(now_ts_ms);
        let res = self.store.apply_charge(NOTE_CREATED_CHARGE);
        self.dirty = true;
        res
    }

    pub fn record_note_completed_at(&mut self, now_ts_ms: i64) -> (u32, u32) {
        self.store.settle_online_lazy(now_ts_ms);
        self.store.mood_score = (self.store.mood_score + 2).clamp(0, 100);
        let res = self.store.apply_charge(NOTE_COMPLETED_CHARGE);
        self.dirty = true;
        res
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
        self.store.settle_online_lazy(now_ts_ms);
        let (_, boxes) = self.store.apply_charge(allowed);
        self.dirty = true;
        (allowed, boxes)
    }

    pub fn sync_legacy_affection_delta(&mut self, delta: i64, now_ts_ms: i64) {
        if delta <= 0 {
            return;
        }
        self.store.settle_online_lazy(now_ts_ms);
        self.store.bond = self.store.bond.saturating_add(delta);
        self.dirty = true;
    }

    pub fn feed_item_at(
        &mut self,
        repo: &NoteRepository,
        item_id: Option<&str>,
        now_ts_ms: i64,
    ) -> Result<(&'static PetCatalogItemDto, PetRpgStateDto), String> {
        self.store.settle_online_lazy(now_ts_ms);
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
        self.store.settle_online_lazy(now_ts_ms);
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

    pub fn open_mystery_box_at(
        &mut self,
        repo: &NoteRepository,
        now_ts_ms: i64,
    ) -> Result<MysteryBoxRewardDto, String> {
        self.store.settle_online_lazy(now_ts_ms);
        if self.store.pending_boxes == 0 {
            return Err("当前没有待开启的桌面盲盒".to_string());
        }
        self.store.pending_boxes -= 1;
        self.store.total_boxes_opened = self.store.total_boxes_opened.saturating_add(1);
        self.store.mood_score = (self.store.mood_score + 6).clamp(0, 100);
        self.store.bond = self.store.bond.saturating_add(2);

        let roll = self.next_rand() % 100;
        let (reward_label, coins_added, item_id, item_name) = if roll < 50 {
            let base_coins = 20 + (self.next_rand() % 26) as i64; // 20..=45
            let added = self.store.apply_energized_bonus(base_coins);
            self.store.coins = self.store.coins.saturating_add(added);
            (format!("闪亮小鱼干 +{added}"), added, None, None)
        } else {
            let snacks: Vec<&PetCatalogItemDto> = catalog_items()
                .iter()
                .filter(|it| it.category == "snack" && it.id != FREE_SNACK_ID)
                .collect();
            let base_coins = 12 + (self.next_rand() % 14) as i64; // 12..=25
            let added = self.store.apply_energized_bonus(base_coins);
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
        self.store.settle_online_lazy(now_ts_ms);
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
        self.store.settle_online_lazy(now_ts_ms);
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

// ============================================================================
// Global Runtime Singleton & AppHandle Integration
// ============================================================================

fn rpg_runtime() -> &'static Mutex<Option<PetRpgCore>> {
    static RUNTIME: OnceLock<Mutex<Option<PetRpgCore>>> = OnceLock::new();
    RUNTIME.get_or_init(|| Mutex::new(None))
}

fn with_core<T, F>(app: &AppHandle, f: F) -> Result<T, String>
where
    F: FnOnce(&mut PetRpgCore, &NoteRepository, i64) -> Result<T, String>,
{
    let state = app
        .try_state::<AppState>()
        .ok_or_else(|| "application state not initialized".to_string())?;
    let ts = now_ms();
    let mut guard = rpg_runtime()
        .lock()
        .map_err(|e| format!("pet rpg mutex poisoned: {e}"))?;
    let core = guard.get_or_insert_with(|| PetRpgCore::load_from_repo_at(&state.repo, ts));
    f(core, &state.repo, ts)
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
        core.store.settle_online_lazy(ts);
        Ok(core.store.pet_snapshot())
    })
    .unwrap_or_default()
}

pub fn get_pet_rpg_state(app: &AppHandle) -> Result<PetRpgStateDto, String> {
    let (dto, snap, completed) = with_core(app, |core, repo, ts| {
        let completed = core.tick_and_settle_pomodoro(repo, ts)?;
        Ok((core.store.to_dto(), core.store.pet_snapshot(), completed))
    })?;
    crate::window::pet::sync_rpg_snapshot_to_pet(app, &snap, completed.as_ref());
    if completed.is_some() {
        emit_rpg_changed(app, &dto);
    }
    Ok(dto)
}

/// Called by `pet.rs` `controller_loop` when the Pomodoro deadline is reached or periodically.
pub fn check_pomodoro_completion(app: &AppHandle) -> Option<PomodoroCompletedInfo> {
    let Ok((dto, snap, completed)) = with_core(app, |core, repo, ts| {
        let completed = core.tick_and_settle_pomodoro(repo, ts)?;
        let _ = core.flush_if_dirty_throttled(repo, ts);
        Ok((core.store.to_dto(), core.store.pet_snapshot(), completed))
    }) else {
        return None;
    };
    if let Some(ref info) = completed {
        crate::window::pet::sync_rpg_snapshot_to_pet(app, &snap, Some(info));
        emit_rpg_changed(app, &dto);
    }
    completed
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

/// Mirror legacy affection increments (from click/petted/ball) into RPG `bond` in memory.
pub fn sync_bond_from_legacy_delta(app: &AppHandle, delta: i64) {
    if delta <= 0 {
        return;
    }
    let _ = with_core(app, |core, repo, ts| {
        core.sync_legacy_affection_delta(delta, ts);
        let _ = core.flush_if_dirty_throttled(repo, ts);
        Ok(())
    });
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
        core.store.settle_online_lazy(ts);
        let resolved = note_id
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .or_else(|| core.store.pomodoro.just_completed_note_id.clone());
        Ok(resolved)
    })?;

    let mut completed_note = false;
    if let Some(ref nid) = target_note_id {
        if let Some(state) = app.try_state::<AppState>() {
            if let Ok(Some(existing)) = state.repo.get_note(nid) {
                if !existing.is_done {
                    let prev_done_at = existing.done_at;
                    let note = state.repo.toggle_note_done(nid)?;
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
}
