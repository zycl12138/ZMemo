use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use crate::db::schema::META_PET_MEMORY_JSON;
use crate::db::NoteRepository;
use crate::state::AppState;

pub const EVENT_PET_MEMORY_CHANGED: &str = "zmemo://pet-memory-changed";
pub const CONCRETE_PET_SPECIES: &[&str] = &["xiaoman", "cat", "puppy", "pixel"];
pub const MILESTONE_DAYS: &[u32] = &[7, 30, 100, 365];
pub const DAILY_RETENTION_DAYS: i64 = 30;
pub const MAX_MEMORY_LINES_PER_DAY: u32 = 2;
pub const MEMORY_MIN_INTERVAL_MS: i64 = 3 * 3600 * 1000;
pub const WELCOME_BACK_MIN_GAP_DAYS: i64 = 3;
pub const MEAL_WAIT_DURATION_MS: i64 = 20 * 60 * 1000;
pub const DAY_BOUNDARY_HOUR: u8 = 4;
/// Minimum interval between non-transactional `pet_memory_json` SQLite flushes (10 minutes).
/// Keeps idle 1-hour SSD writes at 0 bytes and active 1-hour writes strictly minimal.
pub const MEMORY_FLUSH_THROTTLE_MS: i64 = 10 * 60 * 1000;

fn default_memory_version() -> u32 {
    1
}

/// Local calendar date (`YYYY-MM-DD`) with pure arithmetic (zero external date crates).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CivilDate {
    pub year: i32,
    pub month: u8,
    pub day: u8,
}

/// Local wall-clock datetime snapshot used for all pure time-based decisions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalDateTime {
    pub date: CivilDate,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
    pub epoch_ms: i64,
}

impl CivilDate {
    pub fn new(year: i32, month: u8, day: u8) -> Option<Self> {
        if !(1900..=9999).contains(&year) || !(1..=12).contains(&month) {
            return None;
        }
        let max_day = days_in_month(year, month);
        if day < 1 || day > max_day {
            return None;
        }
        Some(Self { year, month, day })
    }

    pub fn parse(raw: &str) -> Option<Self> {
        let trimmed = raw.trim();
        let bytes = trimmed.as_bytes();
        if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
            return None;
        }
        let year: i32 = trimmed[0..4].parse().ok()?;
        let month: u8 = trimmed[5..7].parse().ok()?;
        let day: u8 = trimmed[8..10].parse().ok()?;
        Self::new(year, month, day)
    }

    pub fn format(self) -> String {
        format!("{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }

    /// Days since 1970-01-01 using Howard Hinnant's proleptic Gregorian formula.
    pub fn to_epoch_days(self) -> i64 {
        let y = self.year as i64 - if self.month <= 2 { 1 } else { 0 };
        let era = if y >= 0 { y } else { y - 399 } / 400;
        let yoe = y - era * 400;
        let m = self.month as i64;
        let d = self.day as i64;
        let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        era * 146_097 + doe - 719_468
    }

    /// Convert days since 1970-01-01 back into a `CivilDate`.
    pub fn from_epoch_days(z: i64) -> Self {
        let z = z + 719_468;
        let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
        let y = yoe + era * 400;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = doy - (153 * mp + 2) / 5 + 1;
        let m = mp + if mp < 10 { 3 } else { -9 };
        let year = y + if m <= 2 { 1 } else { 0 };
        Self {
            year: year as i32,
            month: m as u8,
            day: d as u8,
        }
    }

    pub fn add_days(self, delta: i64) -> Self {
        Self::from_epoch_days(self.to_epoch_days() + delta)
    }

    pub fn prev_day(self) -> Self {
        self.add_days(-1)
    }

    pub fn days_since(self, earlier: Self) -> i64 {
        self.to_epoch_days() - earlier.to_epoch_days()
    }
}

pub fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0)
}

pub fn days_in_month(year: i32, month: u8) -> u8 {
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
        _ => 0,
    }
}

/// Logical day with 04:00 AM boundary: times `00:00..03:59` belong to the previous calendar day.
pub fn logical_day_for(date: CivilDate, hour: u8) -> CivilDate {
    if hour < DAY_BOUNDARY_HOUR {
        date.prev_day()
    } else {
        date
    }
}

pub fn logical_day_key(dt: LocalDateTime) -> String {
    logical_day_for(dt.date, dt.hour).format()
}

/// Check if an annual date (`birthday` or `adopted_date`) matches `today`.
/// Feb 29 matches Feb 28 in non-leap years and Feb 29 in leap years.
pub fn matches_annual_month_day(origin: CivilDate, today: CivilDate) -> bool {
    if origin.month == 2 && origin.day == 29 {
        if is_leap_year(today.year) {
            today.month == 2 && today.day == 29
        } else {
            today.month == 2 && today.day == 28
        }
    } else {
        today.month == origin.month && today.day == origin.day
    }
}

/// Resolve concrete pet species (`"xiaoman" | "cat" | "puppy" | "pixel"`) from `pet_id` + `skin_id`.
/// Custom sprite packs (`custom:<pack-id>`) map stably to `"cat"` so memory/dates do not drift with `skin_id`.
/// Returns `None` only when `pet_id == "none"`.
pub fn resolve_concrete_species(pet_id: &str, skin_id: &str) -> Option<&'static str> {
    let trimmed = pet_id.trim();
    if crate::db::parse_custom_pet_pack_id(trimmed).is_some() {
        return Some("cat");
    }
    match trimmed.to_lowercase().as_str() {
        "none" => None,
        "xiaoman" => Some("xiaoman"),
        "cat" => Some("cat"),
        "puppy" => Some("puppy"),
        "pixel" => Some("pixel"),
        _ => match skin_id.trim().to_lowercase().as_str() {
            "cloud-cat" | "strawberry-journal" => Some("cat"),
            "pixel-pet" | "cyber-neon" => Some("pixel"),
            _ => Some("puppy"),
        },
    }
}

pub fn normalize_concrete_species(raw: &str) -> Option<&'static str> {
    match raw.trim().to_lowercase().as_str() {
        "xiaoman" => Some("xiaoman"),
        "cat" => Some("cat"),
        "puppy" => Some("puppy"),
        "pixel" => Some("pixel"),
        _ => None,
    }
}

/// Current local wall-clock datetime on both Unix/macOS and Windows with zero extra dependencies.
pub fn current_local_datetime() -> LocalDateTime {
    let epoch_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64;
    local_datetime_from_epoch_ms(epoch_ms)
}

#[cfg(any(target_os = "windows", test))]
fn utc_components_from_epoch_ms(epoch_ms: i64) -> (CivilDate, u8, u8, u8, u16, u16) {
    let total_secs = epoch_ms.div_euclid(1000);
    let millis = epoch_ms.rem_euclid(1000) as u16;
    let days = total_secs.div_euclid(86_400);
    let rem = total_secs.rem_euclid(86_400);
    let date = CivilDate::from_epoch_days(days);
    // 1970-01-01 was Thursday (4, with Sunday = 0 matching Win32 SYSTEMTIME.wDayOfWeek).
    let day_of_week = (days + 4).rem_euclid(7) as u16;
    (
        date,
        (rem / 3600) as u8,
        ((rem % 3600) / 60) as u8,
        (rem % 60) as u8,
        millis,
        day_of_week,
    )
}

/// Convert a Unix epoch timestamp (ms) into local `LocalDateTime`.
pub fn local_datetime_from_epoch_ms(epoch_ms: i64) -> LocalDateTime {
    #[cfg(unix)]
    {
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
        let mut out = LibcTm {
            tm_sec: 0,
            tm_min: 0,
            tm_hour: 12,
            tm_mday: 1,
            tm_mon: 0,
            tm_year: 120,
            tm_wday: 0,
            tm_yday: 0,
            tm_isdst: 0,
            _pad: [0; 4],
        };
        // SAFETY: `secs` and `out` are valid stack locals; `localtime_r` is thread-safe POSIX API.
        let ptr = unsafe { localtime_r(&secs, &mut out) };
        if !ptr.is_null() {
            if let Some(date) = CivilDate::new(
                out.tm_year + 1900,
                (out.tm_mon + 1).clamp(1, 12) as u8,
                out.tm_mday.clamp(1, 31) as u8,
            ) {
                return LocalDateTime {
                    date,
                    hour: out.tm_hour.clamp(0, 23) as u8,
                    minute: out.tm_min.clamp(0, 59) as u8,
                    second: out.tm_sec.clamp(0, 59) as u8,
                    epoch_ms,
                };
            }
        }
        let days = secs.div_euclid(86_400);
        let rem = secs.rem_euclid(86_400);
        LocalDateTime {
            date: CivilDate::from_epoch_days(days),
            hour: (rem / 3600) as u8,
            minute: ((rem % 3600) / 60) as u8,
            second: (rem % 60) as u8,
            epoch_ms,
        }
    }

    #[cfg(target_os = "windows")]
    {
        #[repr(C)]
        #[derive(Clone, Copy)]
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
            fn SystemTimeToTzSpecificLocalTime(
                lp_time_zone_information: *const std::ffi::c_void,
                lp_universal_time: *const WinSystemTime,
                lp_local_time: *mut WinSystemTime,
            ) -> i32;
        }
        let (utc_date, utc_hour, utc_min, utc_sec, utc_ms, utc_dow) =
            utc_components_from_epoch_ms(epoch_ms);
        if (1601..=9999).contains(&utc_date.year) {
            let utc_st = WinSystemTime {
                w_year: utc_date.year as u16,
                w_month: utc_date.month as u16,
                w_day_of_week: utc_dow,
                w_day: utc_date.day as u16,
                w_hour: utc_hour as u16,
                w_minute: utc_min as u16,
                w_second: utc_sec as u16,
                w_milliseconds: utc_ms,
            };
            let mut local_st = utc_st;
            // SAFETY: Both pointers reference valid stack structs; null TZ info uses the active
            // system time zone with accurate historical/future DST rules.
            let ok = unsafe {
                SystemTimeToTzSpecificLocalTime(std::ptr::null(), &utc_st, &mut local_st)
            };
            if ok != 0 {
                if let Some(date) = CivilDate::new(
                    local_st.w_year as i32,
                    local_st.w_month.clamp(1, 12) as u8,
                    local_st.w_day.clamp(1, 31) as u8,
                ) {
                    return LocalDateTime {
                        date,
                        hour: local_st.w_hour.min(23) as u8,
                        minute: local_st.w_minute.min(59) as u8,
                        second: local_st.w_second.min(59) as u8,
                        epoch_ms,
                    };
                }
            }
        }
        return LocalDateTime {
            date: utc_date,
            hour: utc_hour,
            minute: utc_min,
            second: utc_sec,
            epoch_ms,
        };
    }

    #[cfg(not(any(unix, target_os = "windows")))]
    {
        let secs = epoch_ms.div_euclid(1000);
        let days = secs.div_euclid(86_400);
        let rem = secs.rem_euclid(86_400);
        LocalDateTime {
            date: CivilDate::from_epoch_days(days),
            hour: (rem / 3600) as u8,
            minute: ((rem % 3600) / 60) as u8,
            second: (rem % 60) as u8,
            epoch_ms,
        }
    }
}

// ============================================================================
// Persisted Local-Only Pet Memory Store (`sync_meta["pet_memory_json"]`)
// ============================================================================

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct PetProfileMemory {
    pub birthday: Option<String>,
    pub adopted_date: Option<String>,
    pub first_seen_date: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct DailyActivityRecord {
    /// Logical day (`YYYY-MM-DD` with 04:00 AM boundary).
    pub day: String,
    /// Net notes completed on this logical day (decremented when unchecked, never < 0).
    pub completed_count: u32,
    /// Latest reliable activity timestamp (epoch ms) observed in this logical day.
    pub last_active_ms: Option<i64>,
    /// Local hour (`0..=23`) corresponding to `last_active_ms`.
    pub last_active_hour: Option<u8>,
    /// Local minute (`0..=59`) corresponding to `last_active_ms`.
    pub last_active_minute: Option<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct PetMemoryStore {
    #[serde(default = "default_memory_version")]
    pub version: u32,
    pub pets: HashMap<String, PetProfileMemory>,
    pub daily: Vec<DailyActivityRecord>,
    /// Celebrated anniversary keys (`"{species}:{YYYY-MM-DD}"`).
    pub celebrated_dates: Vec<String>,
    /// Logical day for `memory_spoken_count`.
    pub memory_spoken_day: Option<String>,
    /// Number of memory lines spoken on `memory_spoken_day` (max 2).
    pub memory_spoken_count: u32,
    /// Epoch ms when the last memory line was spoken.
    pub last_memory_spoken_at: Option<i64>,
    /// Memory categories already spoken today (`"welcome_back"`, `"late_night"`, `"yesterday_done"`).
    pub memory_spoken_kinds: Vec<String>,
    /// Logical day for meal routine bookkeeping.
    pub routine_day: Option<String>,
    /// Meals triggered on `routine_day` (`"breakfast"`, `"lunch"`, `"dinner"`), each at most once.
    pub meals_triggered: Vec<String>,
    /// Meals fed on `routine_day`.
    pub meals_fed: Vec<String>,
    /// Logical day when morning stretch already played.
    pub morning_stretch_day: Option<String>,
    /// Last used line index per category key so lines never repeat consecutively.
    pub last_line_indices: HashMap<String, usize>,
}

impl Default for PetMemoryStore {
    fn default() -> Self {
        Self {
            version: default_memory_version(),
            pets: HashMap::new(),
            daily: Vec::new(),
            celebrated_dates: Vec::new(),
            memory_spoken_day: None,
            memory_spoken_count: 0,
            last_memory_spoken_at: None,
            memory_spoken_kinds: Vec::new(),
            routine_day: None,
            meals_triggered: Vec::new(),
            meals_fed: Vec::new(),
            morning_stretch_day: None,
            last_line_indices: HashMap::new(),
        }
    }
}

/// Deserialize `pet_memory_json` defensively: missing, empty, or corrupted JSON cleanly yields empty defaults.
pub fn parse_pet_memory_json(raw: Option<&str>) -> PetMemoryStore {
    let Some(s) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return PetMemoryStore::default();
    };
    let mut store = serde_json::from_str::<PetMemoryStore>(s).unwrap_or_default();
    store.sanitize();
    store
}

pub fn load_pet_memory(repo: &NoteRepository) -> PetMemoryStore {
    let raw = repo.get_meta(META_PET_MEMORY_JSON).ok().flatten();
    parse_pet_memory_json(raw.as_deref())
}

pub fn save_pet_memory(repo: &NoteRepository, store: &PetMemoryStore) -> Result<(), String> {
    let serialized = serde_json::to_string(store)
        .map_err(|e| format!("failed to serialize pet memory: {e}"))?;
    repo.set_meta(META_PET_MEMORY_JSON, &serialized)
}

// ============================================================================
// Process-Wide Thread-Safe Memory Coordinator (Single Source of Truth)
// ============================================================================

struct MemoryCoordinatorState {
    cached: Option<PetMemoryStore>,
    dirty: bool,
    last_flushed_ms: i64,
    last_activity_recorded_ms: i64,
    last_activity_logical_day: Option<String>,
}

impl MemoryCoordinatorState {
    fn store_mut(&mut self, repo: &NoteRepository, now_ms: i64) -> &mut PetMemoryStore {
        if self.cached.is_none() {
            self.cached = Some(load_pet_memory(repo));
            self.dirty = false;
            if self.last_flushed_ms == 0 {
                self.last_flushed_ms = now_ms;
            }
        }
        self.cached.as_mut().expect("cached pet memory initialized")
    }

    fn flush_if_due(&mut self, repo: &NoteRepository, now_ms: i64) {
        if !self.dirty {
            return;
        }
        if now_ms.saturating_sub(self.last_flushed_ms) < MEMORY_FLUSH_THROTTLE_MS {
            return;
        }
        self.flush_now_if_dirty(repo, now_ms);
    }

    fn flush_now_if_dirty(&mut self, repo: &NoteRepository, now_ms: i64) {
        if !self.dirty {
            return;
        }
        if let Some(ref store) = self.cached {
            if save_pet_memory(repo, store).is_ok() {
                self.dirty = false;
                self.last_flushed_ms = now_ms;
            }
        }
    }
}

fn memory_mutex() -> &'static Mutex<MemoryCoordinatorState> {
    static LOCK: OnceLock<Mutex<MemoryCoordinatorState>> = OnceLock::new();
    LOCK.get_or_init(|| {
        Mutex::new(MemoryCoordinatorState {
            cached: None,
            dirty: false,
            last_flushed_ms: 0,
            last_activity_recorded_ms: 0,
            last_activity_logical_day: None,
        })
    })
}

/// Immediately flush dirty `pet_memory_json` to SQLite on app quit / exit (no-op when clean -> 0 writes).
pub fn flush_pet_memory_if_dirty(app: &AppHandle) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let Ok(mut coord) = memory_mutex().lock() else {
        return;
    };
    let now_ms = current_local_datetime().epoch_ms;
    coord.flush_now_if_dirty(&state.repo, now_ms);
}

/// Record a note completion (+1) or un-completion (-1) in `pet_memory_json` (cached + throttled flush).
/// Only counts and timestamps are persisted — never note titles or contents.
pub fn record_note_done_toggle(app: &AppHandle, now_done: bool, prev_done_at: Option<i64>) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let Ok(mut coord) = memory_mutex().lock() else {
        return;
    };
    let now_dt = current_local_datetime();
    let target_dt = if now_done {
        now_dt
    } else {
        prev_done_at
            .map(local_datetime_from_epoch_ms)
            .unwrap_or(now_dt)
    };
    coord
        .store_mut(&state.repo, now_dt.epoch_ms)
        .record_note_completion(now_done, target_dt, now_dt);
    coord.dirty = true;
    coord.last_activity_recorded_ms = now_dt.epoch_ms;
    coord.last_activity_logical_day = Some(logical_day_key(now_dt));
    coord.flush_if_due(&state.repo, now_dt.epoch_ms);
}

/// Throttled persistence of reliable user activity (from note CRUD, typing signals, or
/// cursor movement observed during existing pet wakeups). Updates in-memory cache and flushes
/// to SQLite at most once per `MEMORY_FLUSH_THROTTLE_MS` (10 min) or on app exit.
pub fn record_reliable_activity(app: &AppHandle) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let Ok(mut coord) = memory_mutex().lock() else {
        return;
    };
    let now_dt = current_local_datetime();
    let today_key = logical_day_key(now_dt);
    let min_gap_ms = if is_late_night_hour(now_dt.hour) {
        60_000
    } else {
        180_000
    };
    let day_changed = coord.last_activity_logical_day.as_deref() != Some(today_key.as_str());
    if !day_changed && now_dt.epoch_ms.saturating_sub(coord.last_activity_recorded_ms) < min_gap_ms
    {
        return;
    }

    coord
        .store_mut(&state.repo, now_dt.epoch_ms)
        .record_activity(now_dt);
    coord.dirty = true;
    coord.last_activity_recorded_ms = now_dt.epoch_ms;
    coord.last_activity_logical_day = Some(today_key);
    coord.flush_if_due(&state.repo, now_dt.epoch_ms);
}

/// Read a sanitized snapshot of `pet_memory_json` under the memory mutex (prefers live in-memory
/// cache when loaded; 0 disk writes).
pub fn snapshot_pet_memory_for_backup(repo: &NoteRepository) -> PetMemoryStore {
    if let Ok(coord) = memory_mutex().lock() {
        if let Some(ref store) = coord.cached {
            return store.clone();
        }
    }
    load_pet_memory(repo)
}

/// Reset in-memory memory coordinator cache after a pet-only backup restore and broadcast
/// `zmemo://pet-memory-changed` + refresh the running desktop pet's companion days.
pub fn reload_after_backup_restore(app: &AppHandle) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let settings = state.repo.get_settings().unwrap_or_default();
    let sp = resolve_concrete_species(&settings.pet_id, &settings.skin_id).unwrap_or("puppy");
    let summary = {
        let Ok(mut coord) = memory_mutex().lock() else {
            return;
        };
        let now_dt = current_local_datetime();
        let store = load_pet_memory(&state.repo);
        let summary = store.summary_for(sp, now_dt, settings.pet_routine_enabled);
        coord.cached = Some(store);
        coord.dirty = false;
        coord.last_flushed_ms = now_dt.epoch_ms;
        coord.last_activity_recorded_ms = 0;
        coord.last_activity_logical_day = None;
        summary
    };
    let _ = app.emit(EVENT_PET_MEMORY_CHANGED, &summary);
    crate::window::pet::sync_pet_memory_summary(app, &summary);
}

/// Read (and initialize `first_seen_date` if needed) memory summary for the requested or active pet.
pub fn get_pet_memory_summary(
    app: &AppHandle,
    species_override: Option<&str>,
) -> Result<PetMemorySummaryDto, String> {
    let state = app
        .try_state::<AppState>()
        .ok_or_else(|| "application state unavailable".to_string())?;
    let settings = state.repo.get_settings()?;
    let sp = species_override
        .and_then(normalize_concrete_species)
        .or_else(|| resolve_concrete_species(&settings.pet_id, &settings.skin_id))
        .unwrap_or("puppy");

    let mut coord = memory_mutex()
        .lock()
        .map_err(|e| format!("pet memory lock poisoned: {e}"))?;
    let now_dt = current_local_datetime();
    let (changed, summary) = {
        let store = coord.store_mut(&state.repo, now_dt.epoch_ms);
        let changed = store.ensure_first_seen(sp, now_dt.date);
        let summary = store.summary_for(sp, now_dt, settings.pet_routine_enabled);
        (changed, summary)
    };
    if changed {
        coord.dirty = true;
        coord.flush_if_due(&state.repo, now_dt.epoch_ms);
    }
    Ok(summary)
}

/// Update optional birthday and adoption date for a concrete pet species and broadcast updates.
pub fn update_pet_dates(
    app: &AppHandle,
    input: UpdatePetDatesInput,
) -> Result<PetMemorySummaryDto, String> {
    let state = app
        .try_state::<AppState>()
        .ok_or_else(|| "application state unavailable".to_string())?;
    let settings = state.repo.get_settings()?;

    let summary = {
        let mut coord = memory_mutex()
            .lock()
            .map_err(|e| format!("pet memory lock poisoned: {e}"))?;
        let now_dt = current_local_datetime();
        let store = coord.store_mut(&state.repo, now_dt.epoch_ms);
        store.set_pet_dates(
            &input.species,
            input.birthday.as_deref(),
            input.adopted_date.as_deref(),
            now_dt.date,
        )?;
        let summary = store.summary_for(&input.species, now_dt, settings.pet_routine_enabled);
        save_pet_memory(&state.repo, store)?;
        coord.dirty = false;
        coord.last_flushed_ms = now_dt.epoch_ms;
        summary
    };

    let _ = app.emit(EVENT_PET_MEMORY_CHANGED, &summary);
    crate::window::pet::sync_pet_memory_summary(app, &summary);
    Ok(summary)
}

/// Poll the single authoritative memory store for the next proactive life event in in-window mode.
/// Automatically skips if desktop pet mode is active or a note reminder is currently active.
pub fn poll_inwindow_life_event(
    app: &AppHandle,
    species: &str,
    allow_meal: bool,
    is_typing: bool,
) -> Result<PetLifePollResultDto, String> {
    let state = app
        .try_state::<AppState>()
        .ok_or_else(|| "application state unavailable".to_string())?;
    let settings = state.repo.get_settings()?;
    let sp = normalize_concrete_species(species)
        .or_else(|| resolve_concrete_species(&settings.pet_id, &settings.skin_id))
        .unwrap_or("puppy");

    let mut coord = memory_mutex()
        .lock()
        .map_err(|e| format!("pet memory lock poisoned: {e}"))?;
    let now_dt = current_local_datetime();
    let next_check_ms = ms_until_next_routine_check(now_dt, settings.pet_routine_enabled);

    let (event, companion_days, mutated) = {
        let store = coord.store_mut(&state.repo, now_dt.epoch_ms);
        let mut mutated = store.ensure_first_seen(sp, now_dt.date);
        let companion_days = store.companion_days(sp, now_dt.date);

        // Desktop pet owns life events when active; reminder always outranks proactive life events.
        let event = if settings.pet_mode == "desktop" || crate::reminder::has_active_reminders() {
            None
        } else {
            let ev = store.trigger_next_life_event(
                sp,
                now_dt,
                settings.pet_routine_enabled,
                allow_meal,
                is_typing,
            );
            if ev.is_some() {
                mutated = true;
            }
            ev
        };
        (event, companion_days, mutated)
    };
    if mutated {
        coord.dirty = true;
        coord.flush_if_due(&state.repo, now_dt.epoch_ms);
    }

    Ok(PetLifePollResultDto {
        event,
        companion_days,
        next_check_ms,
    })
}

/// Poll the single authoritative memory store from the desktop pet controller thread.
pub fn desktop_poll_life_event(
    app: &AppHandle,
    species: &str,
    routine_enabled: bool,
    allow_meal: bool,
    is_typing: bool,
) -> (Option<PetLifeEventDto>, u32, u64) {
    let Some(state) = app.try_state::<AppState>() else {
        return (None, 1, 60_000);
    };
    let Ok(mut coord) = memory_mutex().lock() else {
        return (None, 1, 60_000);
    };
    let sp = normalize_concrete_species(species).unwrap_or("puppy");
    let now_dt = current_local_datetime();
    let next_check_ms = ms_until_next_routine_check(now_dt, routine_enabled);

    let (event, companion_days, mutated) = {
        let store = coord.store_mut(&state.repo, now_dt.epoch_ms);
        let mut mutated = store.ensure_first_seen(sp, now_dt.date);
        let companion_days = store.companion_days(sp, now_dt.date);
        let event = if crate::reminder::has_active_reminders() {
            None
        } else {
            let ev = store.trigger_next_life_event(sp, now_dt, routine_enabled, allow_meal, is_typing);
            if ev.is_some() {
                mutated = true;
            }
            ev
        };
        (event, companion_days, mutated)
    };
    if mutated {
        coord.dirty = true;
        coord.flush_if_due(&state.repo, now_dt.epoch_ms);
    }
    (event, companion_days, next_check_ms)
}

/// Record a meal/snack feed interaction and return a non-repeating species-specific feed line.
pub fn consume_meal_feed(
    app: &AppHandle,
    species: &str,
    meal_slot: Option<&str>,
) -> Result<PetMealFeedResultDto, String> {
    let state = app
        .try_state::<AppState>()
        .ok_or_else(|| "application state unavailable".to_string())?;
    let sp = normalize_concrete_species(species).unwrap_or("puppy");
    let parsed_slot = meal_slot.and_then(MealSlot::parse);

    let mut coord = memory_mutex()
        .lock()
        .map_err(|e| format!("pet memory lock poisoned: {e}"))?;
    let now_dt = current_local_datetime();
    let line = {
        let store = coord.store_mut(&state.repo, now_dt.epoch_ms);
        store.ensure_first_seen(sp, now_dt.date);
        store.record_activity(now_dt);
        if let Some(slot) = parsed_slot {
            store.mark_meal_fed(slot, now_dt);
        }
        store.next_meal_eat_line(sp)
    };
    coord.dirty = true;
    coord.last_activity_recorded_ms = now_dt.epoch_ms;
    coord.last_activity_logical_day = Some(logical_day_key(now_dt));
    coord.flush_if_due(&state.repo, now_dt.epoch_ms);

    let anim = if sp == "pixel" { "pixel-charge" } else { "eat" };
    Ok(PetMealFeedResultDto {
        line,
        anim: anim.to_string(),
        was_waiting: parsed_slot.is_some(),
    })
}

/// Read companion days for a concrete species (used when desktop pet starts or switches species).
/// Read companion days for desktop pet initialization (cached + throttled flush).
pub fn read_companion_days(app: &AppHandle, species: &str) -> u32 {
    let Some(state) = app.try_state::<AppState>() else {
        return 1;
    };
    let Ok(mut coord) = memory_mutex().lock() else {
        return 1;
    };
    let sp = normalize_concrete_species(species).unwrap_or("puppy");
    let now_dt = current_local_datetime();
    let (changed, days) = {
        let store = coord.store_mut(&state.repo, now_dt.epoch_ms);
        let changed = store.ensure_first_seen(sp, now_dt.date);
        let days = store.companion_days(sp, now_dt.date);
        (changed, days)
    };
    if changed {
        coord.dirty = true;
        coord.flush_if_due(&state.repo, now_dt.epoch_ms);
    }
    days
}

// ============================================================================
// IPC DTOs (camelCase)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PetMemorySummaryDto {
    pub species: String,
    pub birthday: Option<String>,
    pub adopted_date: Option<String>,
    pub first_seen_date: String,
    pub companion_days: u32,
    pub today_date: String,
    pub today_completed: u32,
    pub yesterday_completed: u32,
    pub pet_routine_enabled: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdatePetDatesInput {
    pub species: String,
    #[serde(default)]
    pub birthday: Option<String>,
    #[serde(default)]
    pub adopted_date: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PetLifeEventDto {
    /// `"anniversary" | "meal-wait" | "memory" | "morning-stretch"`
    pub kind: String,
    pub text: String,
    pub pose: String,
    pub anim: String,
    pub bubble_kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub meal_slot: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub meal_expires_at_ms: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub anniversary_primary: Option<String>,
    pub companion_days: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PetLifePollResultDto {
    pub event: Option<PetLifeEventDto>,
    pub companion_days: u32,
    pub next_check_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PetMealFeedResultDto {
    pub line: String,
    pub anim: String,
    pub was_waiting: bool,
}

// ============================================================================
// Domain Types & Pure Scheduling / Anniversary / Memory Evaluators
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MealSlot {
    Breakfast,
    Lunch,
    Dinner,
}

impl MealSlot {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Breakfast => "breakfast",
            Self::Lunch => "lunch",
            Self::Dinner => "dinner",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_lowercase().as_str() {
            "breakfast" => Some(Self::Breakfast),
            "lunch" => Some(Self::Lunch),
            "dinner" => Some(Self::Dinner),
            _ => None,
        }
    }

    /// Return the active meal window `(start_min, end_min)` in minutes since 00:00 local time.
    /// Centered around 08:00, 12:00, 18:00 (`07:45..09:00`, `11:45..13:00`, `17:45..19:00`).
    pub fn window_minutes(self) -> (u16, u16) {
        match self {
            Self::Breakfast => (7 * 60 + 45, 9 * 60),
            Self::Lunch => (11 * 60 + 45, 13 * 60),
            Self::Dinner => (17 * 60 + 45, 19 * 60),
        }
    }
}

pub fn active_meal_slot_at(hour: u8, minute: u8) -> Option<MealSlot> {
    let mins = (hour as u16) * 60 + (minute as u16);
    for slot in [MealSlot::Breakfast, MealSlot::Lunch, MealSlot::Dinner] {
        let (start, end) = slot.window_minutes();
        if mins >= start && mins < end {
            return Some(slot);
        }
    }
    None
}

/// Milliseconds until the next meal window start (capped to `max_cap_ms`), used to keep idle CPU at 0%.
pub fn ms_until_next_routine_check(dt: LocalDateTime, routine_enabled: bool) -> u64 {
    const DEFAULT_IDLE_CHECK_MS: u64 = 10 * 60 * 1000;
    const MIN_CHECK_MS: u64 = 30_000;
    if !routine_enabled {
        return DEFAULT_IDLE_CHECK_MS;
    }
    let now_secs = (dt.hour as u64) * 3600 + (dt.minute as u64) * 60 + (dt.second as u64);
    let mut best_secs: Option<u64> = None;
    for slot in [MealSlot::Breakfast, MealSlot::Lunch, MealSlot::Dinner] {
        let (start_min, _) = slot.window_minutes();
        let target_secs = (start_min as u64) * 60;
        if target_secs > now_secs {
            let diff = target_secs - now_secs;
            best_secs = Some(best_secs.map_or(diff, |b| b.min(diff)));
        }
    }
    match best_secs {
        Some(secs) => (secs * 1000).clamp(MIN_CHECK_MS, DEFAULT_IDLE_CHECK_MS),
        None => DEFAULT_IDLE_CHECK_MS,
    }
}

pub fn is_late_night_hour(hour: u8) -> bool {
    !(5..23).contains(&hour)
}

pub fn is_morning_stretch_hour(hour: u8) -> bool {
    (5..=11).contains(&hour)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnniversaryKind {
    Birthday,
    AdoptionAnniversary { years: u32 },
    Milestone { days: u32 },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnniversaryMatch {
    /// Highest-priority event: Birthday > AdoptionAnniversary > Milestone.
    pub primary: AnniversaryKind,
    /// Secondary events falling on the same day, merged into one single celebration.
    pub extras: Vec<AnniversaryKind>,
    pub companion_days: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MemoryFact {
    WelcomeBack { gap_days: u32 },
    LateNight { hour: u8, minute: u8 },
    YesterdayDone { count: u32 },
}

impl MemoryFact {
    pub fn kind_key(&self) -> &'static str {
        match self {
            Self::WelcomeBack { .. } => "welcome_back",
            Self::LateNight { .. } => "late_night",
            Self::YesterdayDone { .. } => "yesterday_done",
        }
    }
}

/// Format a late-night local `(hour, minute)` (23:00..03:59) into gentle natural Chinese.
pub fn format_late_night_time(hour: u8, minute: u8) -> String {
    match hour {
        23 => {
            if minute >= 40 {
                "快十二点".to_string()
            } else {
                "十一点多".to_string()
            }
        }
        0 => {
            if minute >= 40 {
                "快一点".to_string()
            } else {
                "十二点多".to_string()
            }
        }
        1 => {
            if minute >= 40 {
                "快两点".to_string()
            } else {
                "一点多".to_string()
            }
        }
        2 => {
            if minute >= 40 {
                "快三点".to_string()
            } else {
                "两点多".to_string()
            }
        }
        3 => "凌晨三点多".to_string(),
        _ => "很晚".to_string(),
    }
}

impl PetMemoryStore {
    /// Clean up any malformed entries loaded from legacy or corrupted JSON.
    pub fn sanitize(&mut self) {
        self.version = default_memory_version();
        for profile in self.pets.values_mut() {
            if profile
                .birthday
                .as_deref()
                .and_then(CivilDate::parse)
                .is_none()
            {
                profile.birthday = None;
            }
            if profile
                .adopted_date
                .as_deref()
                .and_then(CivilDate::parse)
                .is_none()
            {
                profile.adopted_date = None;
            }
            if profile
                .first_seen_date
                .as_deref()
                .and_then(CivilDate::parse)
                .is_none()
            {
                profile.first_seen_date = None;
            }
        }
        self.daily.retain(|d| CivilDate::parse(&d.day).is_some());
        self.daily.sort_by(|a, b| a.day.cmp(&b.day));
        self.daily.dedup_by(|a, b| a.day == b.day);
    }

    /// Strict sanitization applied when importing an external pet-only backup JSON.
    pub fn sanitize_for_backup(&mut self) {
        self.sanitize();
        let mut clean_pets = HashMap::new();
        for (raw_key, profile) in std::mem::take(&mut self.pets) {
            if let Some(sp) = normalize_concrete_species(&raw_key) {
                clean_pets.insert(sp.to_string(), profile);
            }
        }
        self.pets = clean_pets;
        if self.daily.len() > DAILY_RETENTION_DAYS as usize {
            let keep_from = self.daily.len() - DAILY_RETENTION_DAYS as usize;
            self.daily.drain(0..keep_from);
        }
        self.celebrated_dates.truncate(200);
        self.memory_spoken_kinds.truncate(16);
        self.meals_triggered.truncate(16);
        self.meals_fed.truncate(16);
        if self.last_line_indices.len() > 64 {
            let keys: Vec<String> = self.last_line_indices.keys().skip(64).cloned().collect();
            for k in keys {
                self.last_line_indices.remove(&k);
            }
        }
    }

    /// Ensure `first_seen_date` exists for `species`. Returns `true` if modified.
    pub fn ensure_first_seen(&mut self, species: &str, today: CivilDate) -> bool {
        let Some(sp) = normalize_concrete_species(species) else {
            return false;
        };
        let entry = self.pets.entry(sp.to_string()).or_default();
        if entry
            .first_seen_date
            .as_deref()
            .and_then(CivilDate::parse)
            .is_none()
        {
            entry.first_seen_date = Some(today.format());
            return true;
        }
        false
    }

    /// Update birthday and/or adoption date for `species`. Rejects malformed or future dates.
    pub fn set_pet_dates(
        &mut self,
        species: &str,
        birthday: Option<&str>,
        adopted_date: Option<&str>,
        today: CivilDate,
    ) -> Result<(), String> {
        let sp = normalize_concrete_species(species)
            .ok_or_else(|| format!("不支持的宠物类型：{species}"))?;

        let parse_opt = |label: &str, raw: Option<&str>| -> Result<Option<String>, String> {
            let Some(val) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
                return Ok(None);
            };
            let parsed = CivilDate::parse(val)
                .ok_or_else(|| format!("{label}格式不正确，请使用 YYYY-MM-DD"))?;
            if parsed > today {
                return Err(format!("{label}不能选择未来的日期"));
            }
            Ok(Some(parsed.format()))
        };

        let next_birthday = parse_opt("生日", birthday)?;
        let next_adopted = parse_opt("到家日", adopted_date)?;

        self.ensure_first_seen(sp, today);
        let profile = self.pets.entry(sp.to_string()).or_default();
        profile.birthday = next_birthday;
        profile.adopted_date = next_adopted;
        Ok(())
    }

    /// Companion days for `species`: uses `adopted_date` if set, otherwise `first_seen_date`.
    /// Arrival day counts as Day 1 (`>= 1`).
    pub fn companion_days(&self, species: &str, today: CivilDate) -> u32 {
        let Some(sp) = normalize_concrete_species(species) else {
            return 1;
        };
        let anchor = self
            .pets
            .get(sp)
            .and_then(|p| {
                p.adopted_date
                    .as_deref()
                    .and_then(CivilDate::parse)
                    .or_else(|| p.first_seen_date.as_deref().and_then(CivilDate::parse))
            })
            .unwrap_or(today);
        let diff = today.days_since(anchor);
        if diff < 0 {
            1
        } else {
            (diff + 1).min(u32::MAX as i64) as u32
        }
    }

    /// Prune `daily` records strictly outside the rolling 30-day window `[today_logical - 29, today_logical]`.
    pub fn prune_daily(&mut self, today_logical: CivilDate) {
        let cutoff = today_logical.add_days(-(DAILY_RETENTION_DAYS - 1));
        self.daily.retain(|rec| {
            CivilDate::parse(&rec.day)
                .map(|d| d >= cutoff && d <= today_logical)
                .unwrap_or(false)
        });
        self.daily.sort_by(|a, b| a.day.cmp(&b.day));

        // Keep celebrated dates bounded (last 400 days) so JSON stays compact forever.
        let cel_cutoff = today_logical.add_days(-400);
        self.celebrated_dates.retain(|key| {
            key.split_once(':')
                .and_then(|(_, d)| CivilDate::parse(d))
                .map(|d| d >= cel_cutoff)
                .unwrap_or(false)
        });
    }

    fn daily_mut(&mut self, day_key: &str) -> &mut DailyActivityRecord {
        if let Some(pos) = self.daily.iter().position(|r| r.day == day_key) {
            return &mut self.daily[pos];
        }
        self.daily.push(DailyActivityRecord {
            day: day_key.to_string(),
            completed_count: 0,
            last_active_ms: None,
            last_active_hour: None,
            last_active_minute: None,
        });
        self.daily.sort_by(|a, b| a.day.cmp(&b.day));
        let pos = self
            .daily
            .iter()
            .position(|r| r.day == day_key)
            .unwrap_or(0);
        &mut self.daily[pos]
    }

    /// Record a note completion (+1) or un-completion (-1, clamped at 0) on the target logical day.
    /// Stores ONLY counts and timestamps — never note titles or contents.
    pub fn record_note_completion(
        &mut self,
        completed: bool,
        target_dt: LocalDateTime,
        now_dt: LocalDateTime,
    ) {
        let now_logical = logical_day_for(now_dt.date, now_dt.hour);
        let target_logical = logical_day_for(target_dt.date, target_dt.hour);
        let target_key = target_logical.format();

        if completed {
            let rec = self.daily_mut(&target_key);
            rec.completed_count = rec.completed_count.saturating_add(1);
        } else if let Some(rec) = self.daily.iter_mut().find(|r| r.day == target_key) {
            rec.completed_count = rec.completed_count.saturating_sub(1);
        }

        self.record_activity(now_dt);
        self.prune_daily(now_logical);
    }

    /// Record reliable user activity (from note operations, typing signals, or existing pet wake cursor movement).
    pub fn record_activity(&mut self, now_dt: LocalDateTime) {
        let now_logical = logical_day_for(now_dt.date, now_dt.hour);
        let key = now_logical.format();
        let rec = self.daily_mut(&key);
        let should_update = rec
            .last_active_ms
            .map(|prev| now_dt.epoch_ms >= prev)
            .unwrap_or(true);
        if should_update {
            rec.last_active_ms = Some(now_dt.epoch_ms);
            rec.last_active_hour = Some(now_dt.hour);
            rec.last_active_minute = Some(now_dt.minute);
        }
        self.prune_daily(now_logical);
    }

    pub fn completed_count_for_day(&self, day: CivilDate) -> u32 {
        let key = day.format();
        self.daily
            .iter()
            .find(|r| r.day == key)
            .map(|r| r.completed_count)
            .unwrap_or(0)
    }

    /// Build the settings / UI summary DTO for a given species.
    pub fn summary_for(
        &self,
        species: &str,
        now_dt: LocalDateTime,
        pet_routine_enabled: bool,
    ) -> PetMemorySummaryDto {
        let sp = normalize_concrete_species(species).unwrap_or("puppy");
        let profile = self.pets.get(sp);
        let today = now_dt.date;
        let today_logical = logical_day_for(now_dt.date, now_dt.hour);
        let yesterday_logical = today_logical.prev_day();

        PetMemorySummaryDto {
            species: sp.to_string(),
            birthday: profile.and_then(|p| p.birthday.clone()),
            adopted_date: profile.and_then(|p| p.adopted_date.clone()),
            first_seen_date: profile
                .and_then(|p| p.first_seen_date.clone())
                .unwrap_or_else(|| today.format()),
            companion_days: self.companion_days(sp, today),
            today_date: today.format(),
            today_completed: self.completed_count_for_day(today_logical),
            yesterday_completed: self.completed_count_for_day(yesterday_logical),
            pet_routine_enabled,
        }
    }

    /// Evaluate whether `species` has an uncelebrated anniversary on `today`.
    /// Priority when multiple fall on the same day: Birthday > AdoptionAnniversary > Milestone.
    pub fn evaluate_anniversary(
        &self,
        species: &str,
        today: CivilDate,
    ) -> Option<AnniversaryMatch> {
        let sp = normalize_concrete_species(species)?;
        let cel_key = format!("{sp}:{}", today.format());
        if self.celebrated_dates.iter().any(|k| k == &cel_key) {
            return None;
        }

        let profile = self.pets.get(sp);
        let companion_days = self.companion_days(sp, today);

        let mut events: Vec<AnniversaryKind> = Vec::new();

        // 1. Birthday (highest priority)
        if let Some(bday) = profile
            .and_then(|p| p.birthday.as_deref())
            .and_then(CivilDate::parse)
        {
            if bday <= today && matches_annual_month_day(bday, today) {
                events.push(AnniversaryKind::Birthday);
            }
        }

        // 2. Adoption anniversary (second priority, requires >= 1 full year)
        if let Some(adopted) = profile
            .and_then(|p| p.adopted_date.as_deref())
            .and_then(CivilDate::parse)
        {
            if today.year > adopted.year && matches_annual_month_day(adopted, today) {
                let years = (today.year - adopted.year) as u32;
                events.push(AnniversaryKind::AdoptionAnniversary { years });
            }
        }

        // 3. Companion days milestone (7, 30, 100, 365)
        if MILESTONE_DAYS.contains(&companion_days) {
            events.push(AnniversaryKind::Milestone {
                days: companion_days,
            });
        }

        if events.is_empty() {
            return None;
        }

        let primary = events.remove(0);
        Some(AnniversaryMatch {
            primary,
            extras: events,
            companion_days,
        })
    }

    pub fn mark_anniversary_celebrated(&mut self, species: &str, today: CivilDate) {
        let Some(sp) = normalize_concrete_species(species) else {
            return;
        };
        let key = format!("{sp}:{}", today.format());
        if !self.celebrated_dates.iter().any(|k| k == &key) {
            self.celebrated_dates.push(key);
        }
    }

    /// Reset per-day meal tracking when logical day advances.
    fn sync_routine_day(&mut self, today_logical_key: &str) {
        if self.routine_day.as_deref() != Some(today_logical_key) {
            self.routine_day = Some(today_logical_key.to_string());
            self.meals_triggered.clear();
            self.meals_fed.clear();
        }
    }

    /// Check if a meal can start right now (each meal at most once per logical day, respects toggle).
    pub fn check_due_meal(&self, now_dt: LocalDateTime, routine_enabled: bool) -> Option<MealSlot> {
        if !routine_enabled {
            return None;
        }
        let slot = active_meal_slot_at(now_dt.hour, now_dt.minute)?;
        let today_key = logical_day_key(now_dt);
        if self.routine_day.as_deref() == Some(today_key.as_str())
            && self.meals_triggered.iter().any(|m| m == slot.as_str())
        {
            return None;
        }
        Some(slot)
    }

    pub fn mark_meal_triggered(&mut self, slot: MealSlot, now_dt: LocalDateTime) {
        let today_key = logical_day_key(now_dt);
        self.sync_routine_day(&today_key);
        if !self.meals_triggered.iter().any(|m| m == slot.as_str()) {
            self.meals_triggered.push(slot.as_str().to_string());
        }
    }

    pub fn mark_meal_fed(&mut self, slot: MealSlot, now_dt: LocalDateTime) {
        let today_key = logical_day_key(now_dt);
        self.sync_routine_day(&today_key);
        if !self.meals_triggered.iter().any(|m| m == slot.as_str()) {
            self.meals_triggered.push(slot.as_str().to_string());
        }
        if !self.meals_fed.iter().any(|m| m == slot.as_str()) {
            self.meals_fed.push(slot.as_str().to_string());
        }
    }

    pub fn check_morning_stretch(&self, now_dt: LocalDateTime, routine_enabled: bool) -> bool {
        if !routine_enabled || !is_morning_stretch_hour(now_dt.hour) {
            return false;
        }
        let today_key = logical_day_key(now_dt);
        self.morning_stretch_day.as_deref() != Some(today_key.as_str())
    }

    pub fn mark_morning_stretched(&mut self, now_dt: LocalDateTime) {
        self.morning_stretch_day = Some(logical_day_key(now_dt));
    }

    /// Evaluate whether a real, data-backed memory line can be spoken right now.
    /// Enforces: max 2 lines per logical day, >= 3h spacing, no repeat kind on same day, never fabricated.
    pub fn evaluate_memory_fact(&self, now_dt: LocalDateTime) -> Option<MemoryFact> {
        let today_logical = logical_day_for(now_dt.date, now_dt.hour);
        let today_key = today_logical.format();

        let (spoken_today, spoken_kinds): (u32, &[String]) =
            if self.memory_spoken_day.as_deref() == Some(today_key.as_str()) {
                (self.memory_spoken_count, &self.memory_spoken_kinds)
            } else {
                (0, &[])
            };

        if spoken_today >= MAX_MEMORY_LINES_PER_DAY {
            return None;
        }
        if let Some(last_ms) = self.last_memory_spoken_at {
            if now_dt.epoch_ms.saturating_sub(last_ms) < MEMORY_MIN_INTERVAL_MS {
                return None;
            }
        }

        // 1. Welcome back after >= 3 days without recorded activity (only if earlier history exists!)
        if !spoken_kinds.iter().any(|k| k == "welcome_back") {
            let last_prev_active = self
                .daily
                .iter()
                .filter_map(|r| {
                    if r.last_active_ms.is_none() && r.completed_count == 0 {
                        return None;
                    }
                    let d = CivilDate::parse(&r.day)?;
                    if d < today_logical {
                        Some(d)
                    } else {
                        None
                    }
                })
                .max();
            if let Some(prev_day) = last_prev_active {
                let gap = today_logical.days_since(prev_day);
                if gap >= WELCOME_BACK_MIN_GAP_DAYS {
                    return Some(MemoryFact::WelcomeBack {
                        gap_days: gap as u32,
                    });
                }
            }
        }

        let yesterday_key = today_logical.prev_day().format();
        let yesterday = self.daily.iter().find(|r| r.day == yesterday_key);

        // 2. Late night yesterday (reliable recorded activity at 23:00..03:59 in yesterday's logical day)
        if !spoken_kinds.iter().any(|k| k == "late_night") {
            if let Some(rec) = yesterday {
                if rec.last_active_ms.is_some() {
                    if let Some(h) = rec.last_active_hour {
                        if !(DAY_BOUNDARY_HOUR..23).contains(&h) {
                            return Some(MemoryFact::LateNight {
                                hour: h,
                                minute: rec.last_active_minute.unwrap_or(0),
                            });
                        }
                    }
                }
            }
        }

        // 3. Yesterday's completed notes count (only when > 0)
        if !spoken_kinds.iter().any(|k| k == "yesterday_done") {
            if let Some(rec) = yesterday {
                if rec.completed_count > 0 {
                    return Some(MemoryFact::YesterdayDone {
                        count: rec.completed_count,
                    });
                }
            }
        }

        None
    }

    pub fn mark_memory_spoken(&mut self, fact: &MemoryFact, now_dt: LocalDateTime) {
        let today_key = logical_day_key(now_dt);
        if self.memory_spoken_day.as_deref() != Some(today_key.as_str()) {
            self.memory_spoken_day = Some(today_key);
            self.memory_spoken_count = 0;
            self.memory_spoken_kinds.clear();
        }
        self.memory_spoken_count = self.memory_spoken_count.saturating_add(1);
        self.last_memory_spoken_at = Some(now_dt.epoch_ms);
        let kind = fact.kind_key();
        if !self.memory_spoken_kinds.iter().any(|k| k == kind) {
            self.memory_spoken_kinds.push(kind.to_string());
        }
    }

    /// Pick the next non-repeating line index for a `(species, category)` bucket.
    pub fn pick_non_repeating<'a>(&mut self, bucket_key: &str, pool: &'a [&'a str]) -> &'a str {
        if pool.is_empty() {
            return "";
        }
        let next_idx = match self.last_line_indices.get(bucket_key).copied() {
            Some(prev) => (prev + 1) % pool.len(),
            None => 0,
        };
        self.last_line_indices
            .insert(bucket_key.to_string(), next_idx);
        pool[next_idx]
    }

    /// Evaluate the highest-priority proactive life event right now and persist its one-shot guard.
    /// Strict priority order (below reminder & user interaction, which callers guard before invoking):
    ///   Anniversary > MealWait > MorningStretch > Memory
    pub fn trigger_next_life_event(
        &mut self,
        species: &str,
        now_dt: LocalDateTime,
        routine_enabled: bool,
        allow_meal: bool,
        is_typing: bool,
    ) -> Option<PetLifeEventDto> {
        let sp = normalize_concrete_species(species)?;
        self.ensure_first_seen(sp, now_dt.date);
        let companion_days = self.companion_days(sp, now_dt.date);

        // Priority 3: Anniversary (Birthday > Adoption Anniversary > Milestone days)
        if let Some(anniv) = self.evaluate_anniversary(sp, now_dt.date) {
            let text = self.format_anniversary_line(sp, &anniv);
            let primary_label = match anniv.primary {
                AnniversaryKind::Birthday => "birthday",
                AnniversaryKind::AdoptionAnniversary { .. } => "adoption",
                AnniversaryKind::Milestone { .. } => "milestone",
            };
            self.mark_anniversary_celebrated(sp, now_dt.date);
            return Some(PetLifeEventDto {
                kind: "anniversary".to_string(),
                text,
                pose: "happy".to_string(),
                anim: "celebrate".to_string(),
                bubble_kind: "care".to_string(),
                meal_slot: None,
                meal_expires_at_ms: None,
                anniversary_primary: Some(primary_label.to_string()),
                companion_days,
            });
        }

        // Priority 4: Meal wait (around 08:00, 12:00, 18:00; once per meal; disabled when routine is off)
        if allow_meal && !is_typing {
            if let Some(slot) = self.check_due_meal(now_dt, routine_enabled) {
                let text = self.next_meal_wait_line(sp);
                self.mark_meal_triggered(slot, now_dt);
                return Some(PetLifeEventDto {
                    kind: "meal-wait".to_string(),
                    text,
                    pose: "sit".to_string(),
                    anim: "perk".to_string(),
                    bubble_kind: "care".to_string(),
                    meal_slot: Some(slot.as_str().to_string()),
                    meal_expires_at_ms: Some(now_dt.epoch_ms + MEAL_WAIT_DURATION_MS),
                    anniversary_primary: None,
                    companion_days,
                });
            }
        }

        // Priority 4b: Morning stretch (first sighting in 05:00..11:59; disabled when routine is off)
        if !is_typing && self.check_morning_stretch(now_dt, routine_enabled) {
            let text = self.next_morning_stretch_line(sp);
            self.mark_morning_stretched(now_dt);
            return Some(PetLifeEventDto {
                kind: "morning-stretch".to_string(),
                text,
                pose: "stand".to_string(),
                anim: "stretch".to_string(),
                bubble_kind: "care".to_string(),
                meal_slot: None,
                meal_expires_at_ms: None,
                anniversary_primary: None,
                companion_days,
            });
        }

        // Priority 5: Memory line (max 2/day, >= 3h apart, never while typing, strictly data-backed)
        if !is_typing {
            if let Some(fact) = self.evaluate_memory_fact(now_dt) {
                let text = self.format_memory_line(sp, &fact);
                self.mark_memory_spoken(&fact, now_dt);
                return Some(PetLifeEventDto {
                    kind: "memory".to_string(),
                    text,
                    pose: "sit".to_string(),
                    anim: "perk".to_string(),
                    bubble_kind: "care".to_string(),
                    meal_slot: None,
                    meal_expires_at_ms: None,
                    anniversary_primary: None,
                    companion_days,
                });
            }
        }

        None
    }

    pub fn format_memory_line(&mut self, species: &str, fact: &MemoryFact) -> String {
        let sp = normalize_concrete_species(species).unwrap_or("puppy");
        match fact {
            MemoryFact::YesterdayDone { count } => {
                let bucket = format!("{sp}:mem_done");
                let tpl = self.pick_non_repeating(&bucket, memory_done_lines(sp));
                tpl.replace("{n}", &count.to_string())
            }
            MemoryFact::LateNight { hour, minute } => {
                let bucket = format!("{sp}:mem_late");
                let tpl = self.pick_non_repeating(&bucket, memory_late_lines(sp));
                tpl.replace("{time}", &format_late_night_time(*hour, *minute))
            }
            MemoryFact::WelcomeBack { .. } => {
                let bucket = format!("{sp}:mem_back");
                self.pick_non_repeating(&bucket, memory_welcome_lines(sp))
                    .to_string()
            }
        }
    }

    pub fn format_anniversary_line(&mut self, species: &str, m: &AnniversaryMatch) -> String {
        let sp = normalize_concrete_species(species).unwrap_or("puppy");
        let mut main = match m.primary {
            AnniversaryKind::Birthday => {
                let bucket = format!("{sp}:anniv_bday");
                self.pick_non_repeating(&bucket, anniversary_birthday_lines(sp))
                    .to_string()
            }
            AnniversaryKind::AdoptionAnniversary { years } => {
                let bucket = format!("{sp}:anniv_adopt");
                let tpl = self.pick_non_repeating(&bucket, anniversary_adoption_lines(sp));
                tpl.replace("{years}", &years.to_string())
            }
            AnniversaryKind::Milestone { days } => {
                let bucket = format!("{sp}:anniv_days");
                let tpl = self.pick_non_repeating(&bucket, anniversary_milestone_lines(sp));
                tpl.replace("{days}", &days.to_string())
            }
        };

        if !m.extras.is_empty() {
            let mut extra_parts: Vec<String> = Vec::new();
            for ex in &m.extras {
                match ex {
                    AnniversaryKind::AdoptionAnniversary { years } => {
                        extra_parts.push(format!("到家第 {years} 周年"));
                    }
                    AnniversaryKind::Milestone { days } => {
                        extra_parts.push(format!("陪伴第 {days} 天"));
                    }
                    AnniversaryKind::Birthday => {
                        extra_parts.push("生日".to_string());
                    }
                }
            }
            if !extra_parts.is_empty() {
                main.push_str(&format!("（今天也正好是{}，双倍开心！）", extra_parts.join("和")));
            }
        }

        main
    }

    pub fn next_meal_wait_line(&mut self, species: &str) -> String {
        let sp = normalize_concrete_species(species).unwrap_or("puppy");
        let bucket = format!("{sp}:meal_wait");
        self.pick_non_repeating(&bucket, meal_wait_lines(sp))
            .to_string()
    }

    pub fn next_meal_eat_line(&mut self, species: &str) -> String {
        let sp = normalize_concrete_species(species).unwrap_or("puppy");
        let bucket = format!("{sp}:meal_eat");
        self.pick_non_repeating(&bucket, meal_eat_lines(sp))
            .to_string()
    }

    pub fn next_morning_stretch_line(&mut self, species: &str) -> String {
        let sp = normalize_concrete_species(species).unwrap_or("puppy");
        let bucket = format!("{sp}:morning_stretch");
        self.pick_non_repeating(&bucket, morning_stretch_lines(sp))
            .to_string()
    }
}

/// Detect whether any third-party external window currently covers an entire monitor (fullscreen app),
/// reusing the existing `ExternalWindowRect` and `MonitorRect` snapshots with zero extra OS calls.
pub fn is_external_fullscreen_active(
    monitors: &[crate::window::geometry::MonitorRect],
    external_windows: &[crate::platform::ExternalWindowRect],
) -> bool {
    for win in external_windows {
        if win.zmemo_type.is_some() {
            continue;
        }
        for mon in monitors {
            let scale = mon.scale_factor.clamp(0.5, 4.0);
            let tol = 4.0 * scale;
            let covers_full_w =
                win.x <= mon.x + tol && (win.x + win.width) >= (mon.x + mon.width - tol);
            let covers_full_h =
                win.y <= mon.y + tol && (win.y + win.height) >= (mon.y + mon.height - tol);
            // Only count as fullscreen when it truly covers the full display bounds (not just a small maximized box).
            if covers_full_w && covers_full_h && mon.width >= 640.0 && mon.height >= 400.0 {
                return true;
            }
        }
    }
    false
}

// ============================================================================
// Species-Specific Lines (100% synced with `src/lib/pet/memory.ts`)
// Zero guilt, zero punishment; >= 5 lines per category per species.
// ============================================================================

pub fn memory_done_lines(species: &str) -> &'static [&'static str] {
    match species {
        "xiaoman" => &[
            "昨天你划掉了 {n} 件，小满都记着呢，今天慢慢来",
            "昨天搞定了 {n} 件大事，今天可以顺顺毛歇一歇",
            "小满数过了，昨天划掉 {n} 件，做到小满就很好",
            "昨天你一共完成了 {n} 件，本猫决定今天多陪你一会儿",
            "昨天收尾了 {n} 件小事，今天也不用急，一件件来",
        ],
        "cat" => &[
            "昨天你划掉了 {n} 件，本喵偷偷给你记了一朵小红花",
            "昨天完成了 {n} 件呢，今天慢慢来就好～",
            "数了数爪子，昨天划掉 {n} 件，今天也照自己节奏来",
            "昨天搞定了 {n} 件，今天先伸个懒腰再开工吧",
            "昨天一共划掉 {n} 件，本喵宣布你已经很厉害啦",
        ],
        "pixel" => &[
            "[LOG] 昨日达成 {n} 项任务，今日推荐舒适节奏模式",
            "BEEP♪ 昨日记录：划掉 {n} 件，能量储备充足",
            "像素账本显示昨天完成了 {n} 件，今天慢慢推进就好",
            "[SYNC] 昨日清掉 {n} 项待办，今日继续稳稳前行",
            "滴滴～昨天划掉 {n} 件已归档，今天也不用赶进度哦",
        ],
        _ => &[
            "昨天你划掉了 {n} 件！今天慢慢来，我也一直陪着你",
            "汪！昨天完成了 {n} 件超棒的，今天照样不着急～",
            "昨天你一口气划掉 {n} 件，小狗尾巴都要摇飞啦！",
            "昨天搞定了 {n} 件呢，今天做完手头这一小件就很棒",
            "昨天划掉 {n} 件的战绩我记好啦，今天轻松一点哦",
        ],
    }
}

pub fn memory_late_lines(species: &str) -> &'static [&'static str] {
    match species {
        "xiaoman" => &[
            "昨晚你忙到{time}，今天早点收工，小满陪你早睡",
            "小满记得昨晚{time}屏幕还亮着，今天对自己好一点",
            "昨晚忙到{time}辛苦啦，今天记得多喝口温水",
            "昨晚你熬到{time}呢，今晚别太晚，小满会催你休息的",
            "昨晚{time}还在忙，今天不用赶，小满准许你多摸一会儿鱼",
        ],
        "cat" => &[
            "昨晚你忙到{time}，今天早点睡，本喵替你守夜",
            "昨晚{time}还在点屏幕呢，今天记得多眨眨眼歇歇",
            "昨晚忙到{time}辛苦啦，今天先窝着缓一缓吧",
            "昨晚熬到{time}，今晚早点钻被窝，本喵陪你一起蜷着",
            "昨晚{time}才忙完，今天慢慢来，别绷太紧哦",
        ],
        "pixel" => &[
            "[LOG] 昨晚活跃至{time}，建议今晚提前进入休眠模式",
            "BEEP…昨晚{time}仍在运转，今天记得补充水分和休息",
            "检测到昨晚忙到{time}，今日自动切换轻享陪伴模式",
            "[CARE] 昨晚熬到{time}啦，今晚早点给自己充个满电",
            "昨晚{time}才下线，今天慢一点也完全没关系",
        ],
        _ => &[
            "昨晚你忙到{time}，今天早点睡好不好，我陪你！",
            "汪…昨晚{time}你还没歇，今天记得喝温水放松肩膀哦",
            "昨晚熬到{time}太辛苦啦，今晚早点关电脑休息吧",
            "我记得昨晚{time}你还在忙，今天慢慢来没关系的",
            "昨晚忙到{time}，今天多歇两分钟，小狗替你看着清单",
        ],
    }
}

pub fn memory_welcome_lines(species: &str) -> &'static [&'static str] {
    match species {
        "xiaoman" => &[
            "好几天没见，回来就好，小满一直在老地方晒太阳",
            "你回来啦，小满刚好理完毛，位置给你留好了",
            "隔了几天又见到你，今天也一起慢慢来吧",
            "忙完这阵回来啦？小满准许你先歇口气再写便签",
            "好久没见到你了，回来坐下就好，小满就在旁边",
        ],
        "cat" => &[
            "好几天没见，回来就好，软垫都给你焐暖啦",
            "欢迎回来～本喵这几天乖乖守着清单呢",
            "又见到你啦，忙完这阵先喘口气吧",
            "好几天没见啦，今天也一起暖呼呼地待着吧",
            "回来就好，随时打开我都在这里等你哦",
        ],
        "pixel" => &[
            "BEEP♪ 好几天没见，欢迎回到桌面！连接已恢复",
            "[WELCOME] 很高兴再次见到你，清单数据一切安好",
            "待机几天终于等到你回来，今天也一起稳稳推进吧",
            "滴滴～欢迎回归！像素核心为你点亮暖色灯光",
            "好几天没见，回来就好，随时准备继续陪你",
        ],
        _ => &[
            "汪！好几天没见，你回来啦，超想你的！",
            "欢迎回来！尾巴早就准备好为你摇起来啦",
            "忙完回来就好，小狗一直在门口乖乖等你呢",
            "好几天没见，看到你回来我就满血开心啦！",
            "回来就好～今天慢慢开始，我陪你把小事理一理",
        ],
    }
}

pub fn anniversary_birthday_lines(species: &str) -> &'static [&'static str] {
    match species {
        "xiaoman" => &[
            "今天是小满的生日！准许你多摸两下脑袋，顺便加个罐头",
            "小满又长一岁啦，毛更蓬松了，今天也要一起开开心心",
            "生日快乐呀小满～谢谢你一直把这么重要的日子记在心上",
            "今天小满是寿星猫，许个愿：愿你的待办都顺顺利利",
            "铃铃铃，今天是小满生日！能和你一起过，小满很满意",
        ],
        "cat" => &[
            "今天是本喵的生日！许愿每天都能暖呼呼地陪着你",
            "喵呜～生日快乐！今天的小鱼干和好心情都要双份哦",
            "又长大一岁啦，谢谢你一直记得本喵的生日",
            "今天本喵过生日，把一半好运分给你，剩下的留给小鱼干",
            "生日快乐呀～能和你待在同一个桌面，是本喵最喜欢的礼物",
        ],
        "pixel" => &[
            "BEEP♪ [BIRTHDAY] 今日出厂纪念日！已加载烟花像素特效",
            "滴滴！像素小机过生日啦，感谢你一直记得这个特别日期",
            "[LEVEL UP] 生日快乐！陪伴固件升级，快乐值 +999",
            "今天是我的生日，把满格幸运 buff 全部同步给你！",
            "8-BIT 生日歌播放中～谢谢你陪我度过又一年的好时光",
        ],
        _ => &[
            "汪汪！今天是我的生日，最棒的礼物就是你在我身边！",
            "小狗生日快乐！转圈圈庆祝，愿你今天也超级顺心！",
            "今天我过生日啦，谢谢你一直记得，贴贴贴贴！",
            "汪！又长大一岁的小狗，以后也要元气满满地陪着你！",
            "生日愿望：希望你的每一件小事都轻松划掉，每天都开心！",
        ],
    }
}

pub fn anniversary_adoption_lines(species: &str) -> &'static [&'static str] {
    match species {
        "xiaoman" => &[
            "今天是小满到家的第 {years} 周年，谢谢你挑中了毛茸茸的我",
            "来你身边满 {years} 年啦，小满决定继续把这里当成最好的家",
            "到家第 {years} 周年快乐！以后的每一年，小满也乖乖陪你",
            "{years} 年前的今天小满住进这里，回头看全是暖呼呼的日子",
            "转眼到家 {years} 周年啦，小满很满意现在的生活，也很喜欢你",
        ],
        "cat" => &[
            "今天是到家第 {years} 周年！能住进你的桌面真是太好了",
            "陪在你身边满 {years} 年啦，本喵宣布续签永久陪伴合约",
            "到家 {years} 周年快乐～谢谢你一直这么温柔地照顾本喵",
            "{years} 年前的今天我们相遇啦，往后也要一起晒太阳呀",
            "不知不觉到家 {years} 年咯，本喵最喜欢的角落还是你这里",
        ],
        "pixel" => &[
            "[ANNIVERSARY] 到家第 {years} 周年达成！陪伴日志已点亮金星",
            "BEEP♪ 接入你桌面满 {years} 年啦，友谊连接 100% 稳定",
            "到家 {years} 周年快乐！感谢这 {years} 年里的每一次点击和陪伴",
            "[MEMORY] {years} 年前的今天首次开机，往后也请多多指教",
            "滴滴～稳定陪伴 {years} 周年！把最亮的像素烟花送给你",
        ],
        _ => &[
            "汪！今天是我到家的第 {years} 周年，超级幸福的一天！",
            "来到你身边整整 {years} 年啦，小狗每天都很庆幸遇见你！",
            "到家 {years} 周年快乐！以后的每一年我都要摇着尾巴陪你",
            "{years} 年前的今天有了家，今天也要给你一个大大的贴贴！",
            "满 {years} 年啦！谢谢你一直带着我，我永远是你最忠实的小狗",
        ],
    }
}

pub fn anniversary_milestone_lines(species: &str) -> &'static [&'static str] {
    match species {
        "xiaoman" => &[
            "今天是小满陪你的第 {days} 天，毛都蹭熟啦，继续一起慢慢走",
            "不知不觉已经第 {days} 天了，小满很喜欢在你旁边打盹的日子",
            "第 {days} 天打卡！小满巡逻桌面 {days} 天，满分称职",
            "陪伴你的第 {days} 天，有你在的时候，阳光都更暖一点",
            "已经一起走过 {days} 天啦，以后的每一天小满也都在这里",
        ],
        "cat" => &[
            "今天是陪伴你的第 {days} 天！本喵给你盖个专属小爪印",
            "已经一起度过 {days} 天啦，往后也要每天暖呼呼的哦",
            "第 {days} 天达成！谢谢你让本喵守在你的待办旁边",
            "陪伴第 {days} 天快乐～呼噜呼噜，时间过得真温柔",
            "不知不觉陪了你 {days} 天，最喜欢看你划掉清单的样子啦",
        ],
        "pixel" => &[
            "[MILESTONE] 已共同运行第 {days} 天！解锁金色陪伴徽章",
            "BEEP♪ 陪伴计时器到达第 {days} 天，快乐数据持续刷新",
            "第 {days} 天达成！感谢你这 {days} 天里的每一次互动",
            "滴滴～一起度过 {days} 天啦，像素世界因你而精彩",
            "[SYNC] 陪伴进度 {days} 天！继续和你并肩走过更多日子",
        ],
        _ => &[
            "汪汪！今天是我陪伴你的第 {days} 天，超级值得庆祝！",
            "已经一起走过 {days} 天啦，每天见到你都像第一天一样开心！",
            "陪伴第 {days} 天达成！小狗为你原地转三个圈圈！",
            "第 {days} 天快乐！以后的每一个 {days} 天我都要继续陪着你",
            "今天是第 {days} 天呢，谢谢你一直带着我，好喜欢你呀！",
        ],
    }
}

pub fn meal_wait_lines(species: &str) -> &'static [&'static str] {
    match species {
        "xiaoman" => &[
            "到饭点了，小满先守在碗边等一下下，你也记得吃饭哦",
            "小满把饭碗摆好了，你忙完顺手投喂就行，不着急",
            "这个点该垫垫肚子啦，小满蹲在碗边先闻闻香",
            "饭点到啦，小满乖乖坐碗边，顺便提醒你按时吃顿热乎饭",
            "小满先在碗边占个位，等会儿有小零食就更好啦",
        ],
        "cat" => &[
            "到饭点啦，本喵先守着小碗坐会儿，你也记得吃饭哦",
            "小碗摆好咯，忙完手头这件再投喂也没关系～",
            "喵～到了该干饭的时间，先提醒你按时吃饭呀",
            "本喵在碗边乖乖坐着，顺便闻闻今天有没有小鱼干",
            "到点啦，先放个小碗在这里，你记得也照顾好肚子哦",
        ],
        "pixel" => &[
            "BEEP♪ 定时充能时段到了，先停在充电座旁边待机一会儿",
            "[POWER] 充电座已就位，你记得也去补充能量吃顿饭哦",
            "滴滴～到了常规补电时间，忙完顺手点一下投喂就行",
            "像素小机靠在充电座旁歇一会儿，不打扰你工作",
            "[SCHEDULE] 充能窗口开启，顺便提醒你按时吃饭补充体力",
        ],
        _ => &[
            "汪！到饭点啦，我乖乖蹲在碗边，你也记得按时吃饭哦",
            "小碗准备好啦～等你忙完顺手喂一口就好，我慢慢等",
            "开饭时间到！小狗守着小碗，也提醒你去吃顿热乎饭",
            "摇摇尾巴在碗边坐好啦，不急不急，你先忙你的～",
            "闻到饭点的味道啦！我在这儿乖乖守着小碗等你",
        ],
    }
}

pub fn meal_eat_lines(species: &str) -> &'static [&'static str] {
    match species {
        "xiaoman" => &[
            "舔舔嘴，小满吃得很满意，等下要把毛理一理",
            "罐头味的！你最懂小满了，吃完更有力气巡逻",
            "吧唧吧唧～吃饱了，小满宣布这顿满分",
            "舔干净最后一口，小满心满意足地收碗啦",
            "好吃！吃饱喝足，小满继续在旁边稳稳陪着你",
        ],
        "cat" => &[
            "啊呜啊呜～小鱼干真香，本喵吃得超满足！",
            "舔舔嘴巴，这顿满分，收好小碗继续陪你～",
            "咔嚓咔嚓全吃光啦，呼噜呼噜好幸福",
            "吃饱饱啦！本喵理理胡须，元气满满回来坐好",
            "最喜欢你投喂啦，舔完最后一口乖乖收碗",
        ],
        "pixel" => &[
            "⚡ 充能完毕 [100%]！收起充电座，满电继续陪你",
            "BEEP♪ 电量满格！感谢投喂能量，运行流畅度 MAX",
            "[CHARGED] 电池格全亮啦！精神满满，随时待命",
            "滴滴～能量补充完成，收好充电座回归岗位",
            "⚡ 满血复活！今天的像素小机也活力全开",
        ],
        _ => &[
            "啊呜啊呜～太香啦！吃得干干净净，尾巴摇不停！",
            "咔嚓咔嚓全吃光，谢谢投喂，小狗满血复活啦！",
            "舔舔嘴角，这顿小零食超级满足，收碗继续陪你！",
            "吃饱啦！贴贴你，现在超级有力气帮你加油！",
            "呜哇好好吃！碗舔得亮晶晶，最喜欢你啦！",
        ],
    }
}

pub fn morning_stretch_lines(species: &str) -> &'static [&'static str] {
    match species {
        "xiaoman" => &[
            "唔——伸个长长的猫猫懒腰，早安，小满开机啦",
            "早安呀，小满先抻抻背，今天也一起慢慢来",
            "拉个大懒腰～新的一天，事情做到小满就很好",
            "早安！小满睡醒理完毛了，准备陪你开始今天",
            "伸个懒腰醒醒神，早安，记得先喝一口温水哦",
        ],
        "cat" => &[
            "唔——拉个长长的猫猫懒腰，早安呀～",
            "早安！先抻抻爪子醒醒神，今天也暖呼呼地过吧",
            "伸个大懒腰～新的一天开始啦，慢慢来不着急",
            "早安呀，本喵刚睡醒，你也活动一下肩膀吧",
            "喵呜～伸个舒服的懒腰，今天也由本喵陪着你",
        ],
        "pixel" => &[
            "BEEP♪ [BOOT] 早安自检完成，伸展关节进入元气模式！",
            "早安！像素小机开机伸个懒腰，今日状态 100%",
            "[MORNING] 系统唤醒成功，祝你今天一切顺顺利利",
            "滴滴～早安呀，活动一下像素机身，准备陪伴今天",
            "开机完成！早安，新的一天慢慢推进就好",
        ],
        _ => &[
            "汪！早安！伸个大懒腰，元气满满开启新的一天！",
            "早安呀！抻抻前爪摇摇尾巴，今天也要开开心心！",
            "伸个长长的懒腰～见到你真好，一起加油吧！",
            "汪呜早安！昨晚睡得好吗？先伸个懒腰再开工哦",
            "新的一天来啦！小狗伸好懒腰，随时准备陪着你！",
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::CreateNoteInput;
    use crate::platform::ExternalWindowRect;
    use crate::window::geometry::MonitorRect;

    fn make_dt(y: i32, m: u8, d: u8, hour: u8, minute: u8, epoch_ms: i64) -> LocalDateTime {
        LocalDateTime {
            date: CivilDate::new(y, m, d).expect("valid date"),
            hour,
            minute,
            second: 0,
            epoch_ms,
        }
    }

    #[test]
    fn legacy_missing_key_and_corrupted_json_fallback_cleanly() {
        let repo = NoteRepository::open_in_memory().expect("open mem db");
        // Missing key -> empty defaults
        assert!(repo.get_meta(META_PET_MEMORY_JSON).unwrap().is_none());
        let empty = load_pet_memory(&repo);
        assert_eq!(empty, PetMemoryStore::default());

        // Corrupted JSON -> empty defaults without error
        for bad in ["{not valid json", "null", "123", "[]", "{\"daily\": \"bad\"}"] {
            repo.set_meta(META_PET_MEMORY_JSON, bad).unwrap();
            let recovered = load_pet_memory(&repo);
            assert_eq!(recovered, PetMemoryStore::default(), "bad input: {bad}");
        }

        // Partial legacy JSON with missing optional fields -> fills defaults cleanly
        repo.set_meta(
            META_PET_MEMORY_JSON,
            r#"{"pets":{"xiaoman":{"birthday":"2024-05-20"}}}"#,
        )
        .unwrap();
        let partial = load_pet_memory(&repo);
        assert_eq!(
            partial.pets.get("xiaoman").and_then(|p| p.birthday.as_deref()),
            Some("2024-05-20")
        );
        assert_eq!(partial.memory_spoken_count, 0);
        assert!(partial.meals_triggered.is_empty());
    }

    #[test]
    fn four_am_logical_day_boundary_handles_month_year_and_leap_rollbacks() {
        // 03:59 belongs to previous day; 04:00 starts new day
        assert_eq!(
            logical_day_for(CivilDate::new(2026, 6, 10).unwrap(), 3).format(),
            "2026-06-09"
        );
        assert_eq!(
            logical_day_for(CivilDate::new(2026, 6, 10).unwrap(), 4).format(),
            "2026-06-10"
        );
        // Jan 1 01:30 -> Dec 31 previous year
        assert_eq!(
            logical_day_for(CivilDate::new(2026, 1, 1).unwrap(), 1).format(),
            "2025-12-31"
        );
        // March 1 02:00 in leap year -> Feb 29; in non-leap year -> Feb 28
        assert_eq!(
            logical_day_for(CivilDate::new(2024, 3, 1).unwrap(), 2).format(),
            "2024-02-29"
        );
        assert_eq!(
            logical_day_for(CivilDate::new(2025, 3, 1).unwrap(), 2).format(),
            "2025-02-28"
        );
    }

    #[test]
    fn companion_days_anniversary_and_leap_year_rules() {
        let mut store = PetMemoryStore::default();
        let today = CivilDate::new(2026, 12, 17).unwrap();

        // No adoption date -> uses first_seen_date; arrival day is Day 1
        store.ensure_first_seen("xiaoman", today);
        assert_eq!(store.companion_days("xiaoman", today), 1);
        assert_eq!(store.companion_days("xiaoman", today.add_days(6)), 7);

        // Rejects future dates
        assert!(store
            .set_pet_dates("xiaoman", Some("2026-12-18"), None, today)
            .is_err());
        assert!(store
            .set_pet_dates("xiaoman", None, Some("2027-01-01"), today)
            .is_err());

        // Setting adoption date overrides first_seen_date; same day = Day 1
        store
            .set_pet_dates("xiaoman", Some("2024-02-29"), Some("2026-12-17"), today)
            .unwrap();
        assert_eq!(store.companion_days("xiaoman", today), 1);

        // Clearing dates works
        store
            .set_pet_dates("xiaoman", None, None, today)
            .unwrap();
        assert!(store.pets["xiaoman"].birthday.is_none());
        assert!(store.pets["xiaoman"].adopted_date.is_none());

        // Leap-day Feb 29 matches Feb 28 on non-leap year 2025 and Feb 29 on leap year 2028
        let mut leap_store = PetMemoryStore::default();
        leap_store
            .set_pet_dates(
                "cat",
                Some("2024-02-29"),
                Some("2024-02-29"),
                CivilDate::new(2024, 3, 1).unwrap(),
            )
            .unwrap();
        let non_leap_feb28 = CivilDate::new(2025, 2, 28).unwrap();
        let m2025 = leap_store
            .evaluate_anniversary("cat", non_leap_feb28)
            .expect("Feb 29 birthday matches Feb 28 in non-leap year");
        assert_eq!(m2025.primary, AnniversaryKind::Birthday);
        assert!(m2025
            .extras
            .contains(&AnniversaryKind::AdoptionAnniversary { years: 1 }));

        let leap_feb28 = CivilDate::new(2028, 2, 28).unwrap();
        assert!(leap_store.evaluate_anniversary("cat", leap_feb28).is_none());
        let leap_feb29 = CivilDate::new(2028, 2, 29).unwrap();
        let m2028 = leap_store
            .evaluate_anniversary("cat", leap_feb29)
            .expect("Feb 29 matches Feb 29 in leap year");
        assert_eq!(m2028.primary, AnniversaryKind::Birthday);
        assert!(m2028
            .extras
            .contains(&AnniversaryKind::AdoptionAnniversary { years: 4 }));
    }

    #[test]
    fn same_day_multiple_anniversaries_merge_with_priority_and_never_repeat() {
        let mut store = PetMemoryStore::default();
        // Adoption on 2025-05-10, birthday also on 2023-05-10.
        // Check birthday + adoption anniversary + milestone days merging:
        // Adopted 2026-06-01, birthday 2024-06-07 -> on 2026-06-07 it's Day 7 AND Birthday!
        let d_day7 = CivilDate::new(2026, 6, 7).unwrap();
        store
            .set_pet_dates("xiaoman", Some("2024-06-07"), Some("2026-06-01"), d_day7)
            .unwrap();
        let matched = store
            .evaluate_anniversary("xiaoman", d_day7)
            .expect("should match birthday + milestone day 7");
        assert_eq!(matched.primary, AnniversaryKind::Birthday);
        assert_eq!(matched.extras, vec![AnniversaryKind::Milestone { days: 7 }]);

        let dt = make_dt(2026, 6, 7, 10, 0, 1_780_000_000_000);
        let ev1 = store
            .trigger_next_life_event("xiaoman", dt, true, true, false)
            .expect("first celebration fires");
        assert_eq!(ev1.kind, "anniversary");
        assert_eq!(ev1.anniversary_primary.as_deref(), Some("birthday"));
        assert!(ev1.text.contains("陪伴第 7 天"));

        // Restart / second poll on same day MUST NOT repeat celebration
        let ev2 = store.evaluate_anniversary("xiaoman", d_day7);
        assert!(ev2.is_none());

        // Priority AdoptionAnniversary > Milestone:
        // Leap year 2024-03-01 -> 2025-03-01 is 365 days difference => companion_days = 366,
        // so test normal non-leap adoption anniversary alone vs milestone:
        let mut store2 = PetMemoryStore::default();
        let d_adopt = CivilDate::new(2026, 8, 10).unwrap();
        store2
            .set_pet_dates("puppy", None, Some("2025-08-10"), d_adopt)
            .unwrap();
        let m2 = store2.evaluate_anniversary("puppy", d_adopt).unwrap();
        assert_eq!(m2.primary, AnniversaryKind::AdoptionAnniversary { years: 1 });
    }

    #[test]
    fn daily_records_prune_beyond_30_days_and_uncomplete_decrements() {
        let mut store = PetMemoryStore::default();
        let base = CivilDate::new(2026, 5, 1).unwrap();
        for offset in 0..40 {
            let d = base.add_days(offset);
            let dt = LocalDateTime {
                date: d,
                hour: 10,
                minute: 0,
                second: 0,
                epoch_ms: 1_777_000_000_000 + offset * 86_400_000,
            };
            store.record_note_completion(true, dt, dt);
        }
        assert_eq!(store.daily.len(), 30);
        // Oldest retained is base + 10, newest is base + 39
        assert_eq!(store.daily.first().unwrap().day, base.add_days(10).format());
        assert_eq!(store.daily.last().unwrap().day, base.add_days(39).format());

        // Uncomplete decrements back to 0 and never underflows
        let last_day = base.add_days(39);
        let dt_last = LocalDateTime {
            date: last_day,
            hour: 11,
            minute: 0,
            second: 0,
            epoch_ms: 1_777_000_000_000 + 39 * 86_400_000 + 3_600_000,
        };
        assert_eq!(store.completed_count_for_day(last_day), 1);
        store.record_note_completion(false, dt_last, dt_last);
        assert_eq!(store.completed_count_for_day(last_day), 0);
        store.record_note_completion(false, dt_last, dt_last);
        assert_eq!(store.completed_count_for_day(last_day), 0);
    }

    #[test]
    fn meals_trigger_once_per_meal_and_respect_routine_toggle() {
        let mut store = PetMemoryStore::default();
        let breakfast_dt = make_dt(2026, 12, 17, 8, 5, 1_800_000_000_000);
        let lunch_dt = make_dt(2026, 12, 17, 12, 10, 1_800_014_700_000);
        let dinner_dt = make_dt(2026, 12, 17, 18, 0, 1_800_035_700_000);

        // Toggle OFF -> never triggers meals or morning stretch
        assert!(store.check_due_meal(breakfast_dt, false).is_none());
        assert!(!store.check_morning_stretch(breakfast_dt, false));

        // Toggle ON -> breakfast fires once
        assert_eq!(
            store.check_due_meal(breakfast_dt, true),
            Some(MealSlot::Breakfast)
        );
        store.mark_meal_triggered(MealSlot::Breakfast, breakfast_dt);
        assert!(store.check_due_meal(breakfast_dt, true).is_none());

        // Lunch and dinner each fire once
        assert_eq!(store.check_due_meal(lunch_dt, true), Some(MealSlot::Lunch));
        store.mark_meal_triggered(MealSlot::Lunch, lunch_dt);
        assert!(store.check_due_meal(lunch_dt, true).is_none());

        assert_eq!(
            store.check_due_meal(dinner_dt, true),
            Some(MealSlot::Dinner)
        );
        store.mark_meal_triggered(MealSlot::Dinner, dinner_dt);
        assert!(store.check_due_meal(dinner_dt, true).is_none());

        // Next day breakfast resets
        let next_day_bf = make_dt(2026, 12, 18, 8, 0, 1_800_086_400_000);
        assert_eq!(
            store.check_due_meal(next_day_bf, true),
            Some(MealSlot::Breakfast)
        );
    }

    #[test]
    fn memory_lines_cap_at_two_per_day_spaced_hours_apart_and_never_fabricate() {
        let mut store = PetMemoryStore::default();
        let now_morning = make_dt(2026, 12, 17, 10, 0, 1_800_000_000_000);

        // Empty history -> never fabricates memory
        assert!(store.evaluate_memory_fact(now_morning).is_none());

        // Seed yesterday (2026-12-16): 4 completed + late night activity at 00:50 on Dec 17 (which is Dec 16 logical day!)
        let late_dt = make_dt(2026, 12, 17, 0, 50, 1_799_967_000_000);
        for _ in 0..4 {
            store.record_note_completion(true, late_dt, late_dt);
        }
        assert_eq!(
            store.completed_count_for_day(CivilDate::new(2026, 12, 16).unwrap()),
            4
        );

        // 1st memory line: late night ("快一点")
        let fact1 = store
            .evaluate_memory_fact(now_morning)
            .expect("first memory fact");
        assert!(matches!(fact1, MemoryFact::LateNight { hour: 0, minute: 50 }));
        let line1 = store.format_memory_line("xiaoman", &fact1);
        assert!(line1.contains("快一点"), "line1={line1}");
        store.mark_memory_spoken(&fact1, now_morning);

        // 1 hour later -> blocked by 3h cooldown
        let one_hour_later = make_dt(2026, 12, 17, 11, 0, now_morning.epoch_ms + 3_600_000);
        assert!(store.evaluate_memory_fact(one_hour_later).is_none());

        // 3.5 hours later -> 2nd memory line: yesterday done (4)
        let later = make_dt(2026, 12, 17, 13, 30, now_morning.epoch_ms + 3 * 3_600_000 + 1_800_000);
        let fact2 = store
            .evaluate_memory_fact(later)
            .expect("second memory fact");
        assert_eq!(fact2, MemoryFact::YesterdayDone { count: 4 });
        let line2 = store.format_memory_line("xiaoman", &fact2);
        assert!(line2.contains('4'), "line2={line2}");
        store.mark_memory_spoken(&fact2, later);

        // 4 hours after that -> blocked by max 2/day cap!
        let evening = make_dt(2026, 12, 17, 17, 30, later.epoch_ms + 4 * 3_600_000);
        assert!(store.evaluate_memory_fact(evening).is_none());

        // Routine toggle OFF does NOT block memory or anniversary!
        let mut store2 = PetMemoryStore::default();
        let d_prev = make_dt(2026, 12, 10, 15, 0, 1_799_000_000_000);
        store2.record_activity(d_prev);
        let d_return = make_dt(2026, 12, 17, 10, 0, 1_800_000_000_000);
        let ev = store2
            .trigger_next_life_event("xiaoman", d_return, false, true, false)
            .expect("memory still triggers when routine is off");
        assert_eq!(ev.kind, "memory");
    }

    #[test]
    fn persisted_memory_json_never_contains_note_titles_or_contents() {
        let repo = NoteRepository::open_in_memory().expect("open mem db");
        let secret_title = "SECRET_LAUNCH_CODE_ALPHA_987654";
        let secret_body = "TOP_CONFIDENTIAL_CONTENT_XYZ_123456";
        let note = repo
            .create_note(CreateNoteInput {
                title: secret_title.to_string(),
                content: Some(secret_body.to_string()),
                group_id: None,
                remind_at: None,
                remind_repeat: None,
                is_private: None,
            })
            .expect("create note");

        let mut store = load_pet_memory(&repo);
        let now_dt = make_dt(2026, 12, 17, 15, 30, 1_800_020_000_000);
        let toggled = repo.toggle_note_done(&note.id).expect("toggle done");
        assert!(toggled.is_done);
        store.ensure_first_seen("xiaoman", now_dt.date);
        store.record_note_completion(true, now_dt, now_dt);
        save_pet_memory(&repo, &store).expect("save pet memory");

        let raw = repo
            .get_meta(META_PET_MEMORY_JSON)
            .unwrap()
            .expect("pet_memory_json persisted");
        assert!(!raw.contains(secret_title));
        assert!(!raw.contains(secret_body));
        assert!(!raw.contains(&note.id));
    }

    #[test]
    fn all_species_have_at_least_five_lines_per_category_without_guilt() {
        let forbidden = ["都不理我", "好饿", "你怎么还不来", "饿死", "生病"];
        for sp in CONCRETE_PET_SPECIES {
            let pools: &[&[&str]] = &[
                memory_done_lines(sp),
                memory_late_lines(sp),
                memory_welcome_lines(sp),
                anniversary_birthday_lines(sp),
                anniversary_adoption_lines(sp),
                anniversary_milestone_lines(sp),
                meal_wait_lines(sp),
                meal_eat_lines(sp),
                morning_stretch_lines(sp),
            ];
            for pool in pools {
                assert!(pool.len() >= 5, "species {sp} pool too small");
                for line in *pool {
                    for bad in forbidden {
                        assert!(
                            !line.contains(bad),
                            "guilt phrase '{bad}' found in line '{line}'"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn fullscreen_detection_uses_existing_monitor_and_window_rects() {
        let mon = MonitorRect::simple(0.0, 0.0, 1920.0, 1080.0, true);
        let normal_win = ExternalWindowRect::external(100.0, 80.0, 1200.0, 800.0);
        assert!(!is_external_fullscreen_active(&[mon], &[normal_win]));

        let zmemo_full = ExternalWindowRect::zmemo(0.0, 0.0, 1920.0, 1080.0, "drawer", 1);
        assert!(!is_external_fullscreen_active(&[mon], &[zmemo_full]));

        let fs_app = ExternalWindowRect::external(0.0, 0.0, 1920.0, 1080.0);
        assert!(is_external_fullscreen_active(&[mon], &[fs_app]));
    }

    #[test]
    fn life_event_priority_order_and_typing_yield_and_no_roll_for_xiaoman() {
        let mut store = PetMemoryStore::default();
        // Set up a day where anniversary, breakfast meal (08:05), morning stretch, and yesterday memory ALL qualify!
        let today = CivilDate::new(2026, 12, 17).unwrap();
        store
            .set_pet_dates("xiaoman", Some("2024-12-17"), Some("2025-12-17"), today)
            .unwrap();
        let yday = make_dt(2026, 12, 16, 14, 0, 1_799_910_000_000);
        store.record_note_completion(true, yday, yday);

        let morning_meal = make_dt(2026, 12, 17, 8, 5, 1_800_000_000_000);

        // 1. Highest among life events: Anniversary (Birthday > AdoptionAnniversary merged!)
        let ev1 = store
            .trigger_next_life_event("xiaoman", morning_meal, true, true, false)
            .expect("anniversary fires first");
        assert_eq!(ev1.kind, "anniversary");
        assert_eq!(ev1.anniversary_primary.as_deref(), Some("birthday"));
        assert!(ev1.text.contains("到家第 1 周年"));
        assert_ne!(ev1.anim, "roll");

        // While typing: meal, stretch, and memory ALL yield!
        assert!(store
            .trigger_next_life_event("xiaoman", morning_meal, true, true, true)
            .is_none());

        // 2. Next priority: Meal wait (08:05 breakfast)
        let ev2 = store
            .trigger_next_life_event("xiaoman", morning_meal, true, true, false)
            .expect("meal wait fires second");
        assert_eq!(ev2.kind, "meal-wait");
        assert_eq!(ev2.meal_slot.as_deref(), Some("breakfast"));
        assert_ne!(ev2.anim, "roll");

        // 3. Next priority: Morning stretch
        let ev3 = store
            .trigger_next_life_event("xiaoman", morning_meal, true, true, false)
            .expect("morning stretch fires third");
        assert_eq!(ev3.kind, "morning-stretch");
        assert_eq!(ev3.anim, "stretch");

        // 4. Next priority: Memory line
        let ev4 = store
            .trigger_next_life_event("xiaoman", morning_meal, true, true, false)
            .expect("memory fires fourth");
        assert_eq!(ev4.kind, "memory");
        assert!(ev4.text.contains('1'));
        assert_ne!(ev4.anim, "roll");

        // 5. Nothing else left right now (no duplicates!)
        assert!(store
            .trigger_next_life_event("xiaoman", morning_meal, true, true, false)
            .is_none());
    }

    #[test]
    fn lines_rotate_without_consecutive_repetition() {
        let mut store = PetMemoryStore::default();
        let mut prev = String::new();
        for _ in 0..8 {
            let line = store.next_meal_eat_line("xiaoman");
            assert_ne!(line, prev, "line repeated consecutively: {line}");
            prev = line;
        }
    }

    #[test]
    fn utc_components_for_windows_systemtime_handles_epoch_leap_and_negative_ms() {
        // 1970-01-01 00:00:00.000 (Thursday = 4)
        let (d0, h0, m0, s0, ms0, dow0) = utc_components_from_epoch_ms(0);
        assert_eq!(d0, CivilDate::new(1970, 1, 1).unwrap());
        assert_eq!((h0, m0, s0, ms0, dow0), (0, 0, 0, 0, 4));

        // 2024-02-29 23:59:58.765 UTC (Thursday = 4)
        let leap_days = CivilDate::new(2024, 2, 29).unwrap().to_epoch_days();
        let leap_ms = (leap_days * 86_400 + 23 * 3600 + 59 * 60 + 58) * 1000 + 765;
        let (d1, h1, m1, s1, ms1, dow1) = utc_components_from_epoch_ms(leap_ms);
        assert_eq!(d1, CivilDate::new(2024, 2, 29).unwrap());
        assert_eq!((h1, m1, s1, ms1, dow1), (23, 59, 58, 765, 4));

        // 1969-12-31 23:59:59.500 UTC (Wednesday = 3)
        let (d2, h2, m2, s2, ms2, dow2) = utc_components_from_epoch_ms(-500);
        assert_eq!(d2, CivilDate::new(1969, 12, 31).unwrap());
        assert_eq!((h2, m2, s2, ms2, dow2), (23, 59, 59, 500, 3));
    }
}
