use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::Duration;

use tauri::{AppHandle, Emitter, Manager, Monitor, WebviewUrl, WebviewWindowBuilder, WindowEvent};

use crate::db::{
    now_ms, NoteDto, NoteRepository, ReminderCardItemDto, ReminderCardStateDto,
};
use crate::platform;
use crate::state::AppState;
use crate::window::drawer::{collect_monitors, read_current_window_rect, DRAWER_LABEL};
use crate::window::geometry::{find_preferred_monitor, MonitorRect, WindowRect};
use crate::window::pet;

pub const REMINDER_LABEL: &str = "reminder-card";
pub const EVENT_REMINDER_STATE: &str = "zmemo://reminder-state";
pub const MAX_SLEEP_SECS: u64 = 60;
pub const MAX_SLEEP_DURATION: Duration = Duration::from_secs(MAX_SLEEP_SECS);
const RETRY_BACKOFF_DURATION: Duration = Duration::from_secs(5);
const PRE_REMIND_MIN_REMAINING_MS: i64 = 30_000;
const PRE_REMIND_MIN_RUNWAY_MS: i64 = 30_000;
const REMINDER_BUBBLE_TITLE_MAX_CHARS: usize = 14;

pub const REMINDER_CARD_WIDTH: f64 = 344.0;
pub const REMINDER_CARD_MIN_HEIGHT: f64 = 132.0;
pub const REMINDER_CARD_MAX_HEIGHT: f64 = 388.0;
pub const MAX_VISIBLE_REMINDER_ITEMS: usize = 4;
const MAX_SNAPSHOT_CAS_RETRIES: usize = 16;

#[derive(Debug, Clone, PartialEq)]
enum ReconcileCardOutcome {
    SkippedEmpty,
    BecameEmpty { revision: u64 },
    Updated(ReminderCardStateDto),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiveReminderEntry {
    pub note_id: String,
    pub triggered_remind_at: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PollOutcome {
    pub watermark_ms: i64,
    pub due_notes: Vec<NoteDto>,
    pub next_wait: Option<Duration>,
}

struct ReminderRuntime {
    wake_seq: u64,
    revision: u64,
    active_entries: Vec<ActiveReminderEntry>,
    mem_watermark_floor: Option<i64>,
}

struct ReminderEngine {
    inner: Mutex<ReminderRuntime>,
    wake: Condvar,
    started: AtomicBool,
}

fn engine() -> &'static ReminderEngine {
    static ENGINE: OnceLock<ReminderEngine> = OnceLock::new();
    ENGINE.get_or_init(|| ReminderEngine {
        inner: Mutex::new(ReminderRuntime {
            wake_seq: 0,
            revision: 0,
            active_entries: Vec::new(),
            mem_watermark_floor: None,
        }),
        wake: Condvar::new(),
        started: AtomicBool::new(false),
    })
}

/// Format the gentle, non-blaming reminder speech bubble text for desktop and in-window pets.
pub fn format_reminder_bubble_text(count: Option<i64>) -> String {
    match count {
        Some(n) if n > 1 => format!("到点啦，有 {n} 件事要做哦"),
        _ => "到点啦，有件事要做哦".to_string(),
    }
}

fn truncate_reminder_title(raw: &str, max_chars: usize) -> Option<String> {
    let compact: String = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let trimmed = compact.trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut chars = trimmed.chars();
    let prefix: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        Some(format!("{prefix}…"))
    } else {
        Some(prefix)
    }
}

/// Format a due-time reminder bubble, optionally including a concise single-note title preview
/// when `content_protected` is off.
pub fn format_due_reminder_bubble(
    items: &[ReminderCardItemDto],
    content_protected: bool,
) -> String {
    if items.len() == 1 && !content_protected {
        if let Some(short) = truncate_reminder_title(&items[0].title, REMINDER_BUBBLE_TITLE_MAX_CHARS)
        {
            return format!("到点啦：「{short}」");
        }
    }
    format_reminder_bubble_text(Some(items.len().max(1) as i64))
}

/// Format a gentle advance pre-reminder bubble (pet-only, before the reminder card pops).
pub fn format_pre_reminder_bubble(
    notes: &[NoteDto],
    now_ms: i64,
    max_lead_minutes: i32,
    content_protected: bool,
) -> String {
    let rem_ms = notes
        .first()
        .and_then(|n| n.remind_at)
        .unwrap_or(now_ms)
        .saturating_sub(now_ms)
        .max(1);
    let max_mins = max_lead_minutes.max(1) as i64;
    let rem_mins = ((rem_ms + 30_000) / 60_000).clamp(1, max_mins);

    if notes.len() == 1 && !content_protected {
        if let Some(short) =
            truncate_reminder_title(&notes[0].title, REMINDER_BUBBLE_TITLE_MAX_CHARS)
        {
            return format!("还有 {rem_mins} 分钟要「{short}」啦，先准备一下～");
        }
    }
    if notes.len() > 1 {
        format!("还有 {rem_mins} 分钟有 {} 件事要做哦～", notes.len())
    } else {
        format!("还有 {rem_mins} 分钟有件事要做哦～")
    }
}

/// Pure in-memory advance pre-reminder check (zero DB writes, zero extra polling when no note
/// falls inside the lead window). Returns the bounded wait duration until the next pre-reminder.
pub fn poll_pre_reminders<F>(
    repo: &NoteRepository,
    pre_reminded: &mut HashMap<String, i64>,
    watermark_ms: i64,
    now_ms: i64,
    advance_minutes: i32,
    on_pre_remind: F,
) -> Result<Option<Duration>, String>
where
    F: FnOnce(&[NoteDto]) -> Result<(), String>,
{
    pre_reminded.retain(|_, ts| *ts > now_ms);
    if advance_minutes <= 0 {
        return Ok(None);
    }

    let lead_ms = (advance_minutes as i64).saturating_mul(60_000);
    let floor_ms = watermark_ms.max(now_ms);
    let Some(next_at) = repo.get_next_reminder_at(floor_ms)? else {
        return Ok(None);
    };

    let window_end = now_ms.saturating_add(lead_ms);
    if next_at > window_end {
        let fire_at = next_at.saturating_sub(lead_ms);
        return Ok(compute_next_sleep_duration(Some(fire_at), now_ms));
    }

    let upcoming = repo.list_upcoming_reminders(floor_ms, window_end)?;
    let mut to_notify = Vec::new();
    for note in upcoming {
        let Some(remind_at) = note.remind_at else {
            continue;
        };
        if pre_reminded.get(&note.id) == Some(&remind_at) {
            continue;
        }
        // Too close to exact due time (< 30s) -> skip pre-remind and let due card handle it.
        if remind_at.saturating_sub(now_ms) < PRE_REMIND_MIN_REMAINING_MS {
            pre_reminded.insert(note.id.clone(), remind_at);
            continue;
        }
        // User just scheduled/rescheduled a short reminder inside the lead window -> skip so
        // saving a 3-minute reminder does not immediately pop a pre-reminder 1 second later.
        if remind_at.saturating_sub(note.updated_at) <= lead_ms.saturating_add(PRE_REMIND_MIN_RUNWAY_MS)
        {
            pre_reminded.insert(note.id.clone(), remind_at);
            continue;
        }
        to_notify.push(note);
    }

    if !to_notify.is_empty() {
        on_pre_remind(&to_notify)?;
        for note in &to_notify {
            if let Some(remind_at) = note.remind_at {
                pre_reminded.insert(note.id.clone(), remind_at);
            }
        }
    }

    let next_beyond = repo.get_next_reminder_at(window_end)?;
    Ok(compute_next_sleep_duration(
        next_beyond.map(|ts| ts.saturating_sub(lead_ms)),
        now_ms,
    ))
}

/// Returns whether a reminder card currently holds unhandled due reminders.
pub fn has_active_reminders() -> bool {
    engine()
        .inner
        .lock()
        .map(|rt| !rt.active_entries.is_empty())
        .unwrap_or(false)
}

/// Ensure the persisted reminder watermark exists and is never ahead of `now_ms`.
///
/// - On first upgrade (no key in `sync_meta`), initializes watermark to `now_ms` so historically
///   overdue notes do not all burst at once.
/// - On system clock rollback (`watermark > now_ms`), pulls watermark back to `now_ms` so newly
///   scheduled reminders can still fire.
/// - Otherwise performs zero writes (zero SSD wear).
pub fn ensure_watermark_initialized(repo: &NoteRepository, now_ms: i64) -> Result<i64, String> {
    match repo.get_reminder_watermark()? {
        None => {
            repo.set_reminder_watermark(now_ms)?;
            Ok(now_ms)
        }
        Some(wm) if wm > now_ms => {
            repo.set_reminder_watermark(now_ms)?;
            Ok(now_ms)
        }
        Some(wm) => Ok(wm),
    }
}

/// Compute the bounded sleep duration until `next_remind_at`, capped at `MAX_SLEEP_DURATION` (60s)
/// so wall-clock jumps across OS sleep/hibernate are caught within 60 seconds without busy-waiting.
pub fn compute_next_sleep_duration(next_remind_at: Option<i64>, now_ms: i64) -> Option<Duration> {
    let next_at = next_remind_at?;
    let delta_ms = next_at.saturating_sub(now_ms);
    if delta_ms <= 0 {
        return Some(Duration::from_millis(1));
    }
    let capped_ms = (delta_ms as u64).min(MAX_SLEEP_SECS * 1000);
    Some(Duration::from_millis(capped_ms))
}

/// Poll for due reminders (`watermark < remind_at <= now_ms`), invoke `on_fire` BEFORE advancing
/// the persisted watermark, and return the next sleep duration.
///
/// Ordering guarantee:
/// - If the app exits or `on_fire` fails before presenting the card, the watermark stays untouched
///   so the reminder is never lost.
/// - Once `on_fire` succeeds, the watermark is immediately persisted to `now_ms` so restarts never
///   re-fire already delivered reminders.
pub fn poll_due_reminders<F>(
    repo: &NoteRepository,
    now_ms: i64,
    on_fire: F,
) -> Result<PollOutcome, String>
where
    F: FnOnce(&[NoteDto]) -> Result<(), String>,
{
    let mut watermark = ensure_watermark_initialized(repo, now_ms)?;
    let due_notes = repo.list_due_reminders(watermark, now_ms)?;

    if !due_notes.is_empty() {
        on_fire(&due_notes)?;
        repo.set_reminder_watermark(now_ms)?;
        watermark = now_ms;
    }

    let next_at = repo.get_next_reminder_at(watermark)?;
    let next_wait = compute_next_sleep_duration(next_at, now_ms);

    Ok(PollOutcome {
        watermark_ms: watermark,
        due_notes,
        next_wait,
    })
}

/// Merge newly due notes into the active reminder list without duplicates, ordered by `remind_at`.
pub fn merge_due_entries(entries: &mut Vec<ActiveReminderEntry>, due_notes: &[NoteDto]) {
    for note in due_notes {
        let Some(remind_at) = note.remind_at else {
            continue;
        };
        if let Some(existing) = entries.iter_mut().find(|e| e.note_id == note.id) {
            existing.triggered_remind_at = remind_at;
        } else {
            entries.push(ActiveReminderEntry {
                note_id: note.id.clone(),
                triggered_remind_at: remind_at,
            });
        }
    }
    entries.sort_by_key(|e| e.triggered_remind_at);
}

/// Reconcile active reminder entries against current DB state:
/// removes notes that were completed, archived, deleted, had their reminder cleared, or had their
/// reminder time modified, and refreshes latest titles/groups for remaining items.
pub fn resolve_active_card_items(
    repo: &NoteRepository,
    entries: &mut Vec<ActiveReminderEntry>,
) -> Result<Vec<ReminderCardItemDto>, String> {
    if entries.is_empty() {
        return Ok(Vec::new());
    }

    let groups_map: HashMap<String, (String, String)> = repo
        .list_groups()
        .unwrap_or_default()
        .into_iter()
        .map(|g| (g.id, (g.name, g.color)))
        .collect();

    let mut kept_entries = Vec::with_capacity(entries.len());
    let mut items = Vec::with_capacity(entries.len());

    for entry in entries.iter() {
        let Some(note) = repo.get_note(&entry.note_id)? else {
            continue;
        };
        if note.is_done || note.is_archived {
            continue;
        }
        if note.remind_at != Some(entry.triggered_remind_at) {
            continue;
        }
        let (group_name, group_color) = note
            .group_id
            .as_ref()
            .and_then(|gid| groups_map.get(gid))
            .map(|(name, color)| (Some(name.clone()), Some(color.clone())))
            .unwrap_or((None, None));

        kept_entries.push(entry.clone());
        items.push(ReminderCardItemDto {
            id: note.id,
            title: note.title,
            remind_at: entry.triggered_remind_at,
            group_color,
            group_name,
        });
    }

    *entries = kept_entries;
    Ok(items)
}

/// Estimate initial logical card height before the webview reports its measured content height.
pub fn estimate_reminder_card_height(item_count: usize) -> f64 {
    let est: f64 = match item_count {
        0 | 1 => 178.0,
        2 => 232.0,
        3 => 278.0,
        4 => 324.0,
        _ => 352.0,
    };
    est.clamp(REMINDER_CARD_MIN_HEIGHT, REMINDER_CARD_MAX_HEIGHT)
}

fn reminder_anchor_bottom() -> bool {
    cfg!(target_os = "windows")
}

/// Compute non-intrusive reminder card bounds `(x, y, width, height)` in unified `MonitorRect`
/// desktop coordinates (logical points on macOS; virtual-desktop physical pixels on Windows)
/// on the monitor currently containing the cursor.
pub fn compute_reminder_card_frame(
    monitors: &[MonitorRect],
    cursor: Option<(f64, f64)>,
    logical_width: f64,
    logical_height: f64,
    anchor_bottom: bool,
) -> (f64, f64, f64, f64) {
    let clamped_w = logical_width.max(240.0);
    let clamped_h = logical_height.clamp(REMINDER_CARD_MIN_HEIGHT, REMINDER_CARD_MAX_HEIGHT);
    let Some(idx) = find_preferred_monitor(monitors, cursor) else {
        return (80.0, 80.0, clamped_w, clamped_h);
    };
    let mon = &monitors[idx];
    let scale = if mon.scale_factor > 0.0 {
        mon.scale_factor
    } else {
        1.0
    };
    let margin = 16.0 * scale;
    let phys_w = (clamped_w * scale)
        .min((mon.work_width - margin * 2.0).max(200.0 * scale))
        .max(200.0 * scale);
    let phys_h = (clamped_h * scale)
        .min((mon.work_height - margin * 2.0).max(112.0 * scale))
        .max(112.0 * scale);

    let max_x = (mon.work_x + mon.work_width - phys_w).max(mon.work_x);
    let max_y = (mon.work_y + mon.work_height - phys_h).max(mon.work_y);

    let x = (mon.work_x + mon.work_width - phys_w - margin).clamp(mon.work_x, max_x);
    let y = if anchor_bottom {
        (mon.work_y + mon.work_height - phys_h - margin).clamp(mon.work_y, max_y)
    } else {
        (mon.work_y + margin).clamp(mon.work_y, max_y)
    };

    (x, y, phys_w, phys_h)
}

/// Compute resized reminder card frame while preserving its current monitor and anchor edge
/// (top-anchored on macOS, bottom-anchored on Windows) so updates never jump across screens.
pub fn compute_reminder_resize_frame(
    monitors: &[MonitorRect],
    current: WindowRect,
    logical_width: f64,
    logical_height: f64,
    anchor_bottom: bool,
) -> (f64, f64, f64, f64) {
    let clamped_w = logical_width.max(240.0);
    let clamped_h = logical_height.clamp(REMINDER_CARD_MIN_HEIGHT, REMINDER_CARD_MAX_HEIGHT);
    let Some(idx) = find_preferred_monitor(monitors, Some(current.center())) else {
        let y = if anchor_bottom {
            current.y + current.height - clamped_h
        } else {
            current.y
        };
        return (current.x, y, clamped_w, clamped_h);
    };
    let mon = &monitors[idx];
    let scale = if mon.scale_factor > 0.0 {
        mon.scale_factor
    } else {
        1.0
    };
    let phys_w = (clamped_w * scale)
        .min(mon.work_width.max(200.0 * scale))
        .max(200.0 * scale);
    let phys_h = (clamped_h * scale)
        .min(mon.work_height.max(112.0 * scale))
        .max(112.0 * scale);

    let max_x = (mon.work_x + mon.work_width - phys_w).max(mon.work_x);
    let max_y = (mon.work_y + mon.work_height - phys_h).max(mon.work_y);

    let desired_x = (current.x + current.width - phys_w).clamp(mon.work_x, max_x);
    let desired_y = if anchor_bottom {
        (current.y + current.height - phys_h).clamp(mon.work_y, max_y)
    } else {
        current.y.clamp(mon.work_y, max_y)
    };

    (desired_x, desired_y, phys_w, phys_h)
}

/// Compute a gentle target position on the cursor's monitor floor for the desktop pet to walk/run
/// toward when a reminder fires, positioned near the reminder area without sitting directly under
/// the cursor.
pub fn compute_pet_reminder_target(
    monitors: &[MonitorRect],
    cursor: Option<(f64, f64)>,
    pet_window_size_logical: f64,
) -> Option<(f64, f64)> {
    let idx = find_preferred_monitor(monitors, cursor)?;
    let mon = &monitors[idx];
    let scale = if mon.scale_factor > 0.0 {
        mon.scale_factor
    } else {
        1.0
    };
    let pet_size = pet_window_size_logical.max(120.0) * scale;
    let pad = 24.0 * scale;
    let min_cx = mon.work_x + pet_size * 0.5 + pad;
    let max_cx = (mon.work_x + mon.work_width - pet_size * 0.5 - pad).max(min_cx);

    // Park near the right-side reminder zone on the active monitor's floor.
    let mut target_cx = (mon.work_x + mon.work_width - 240.0 * scale).clamp(min_cx, max_cx);

    // Avoid parking directly underneath the user's cursor if cursor is already hovering near the floor there.
    if let Some((cur_x, cur_y)) = cursor {
        let floor_cy = mon.work_y + mon.work_height - pet_size * 0.35;
        if (cur_x - target_cx).abs() < 96.0 * scale && (cur_y - floor_cy).abs() < 110.0 * scale {
            let shifted_left = target_cx - 140.0 * scale;
            if shifted_left >= min_cx {
                target_cx = shifted_left;
            } else {
                target_cx = (target_cx + 140.0 * scale).min(max_cx);
            }
        }
    }

    // Matches `step_chase_cursor_with_stop_dist` (`cy = body.y + pet_size * 0.65`) so the pet's
    // feet land right on `mon.work_y + mon.work_height`.
    let target_cy = mon.work_y + mon.work_height - pet_size * 0.35;
    Some((target_cx, target_cy))
}

/// Start the background reminder scheduler thread (idempotent, independent of drawer/pet visibility).
pub fn start(app: &AppHandle) {
    if engine().started.swap(true, Ordering::SeqCst) {
        return;
    }

    // Synchronously initialize watermark during startup before any note edits can race.
    if let Some(state) = app.try_state::<AppState>() {
        if let Err(err) = ensure_watermark_initialized(&state.repo, now_ms()) {
            crate::diagnostics::record_log(
                "WARN",
                "reminder",
                format!("watermark initialization skipped: {err}"),
            );
        }
    }

    let app_handle = app.clone();
    if let Err(err) = std::thread::Builder::new()
        .name("zmemo-reminder".to_string())
        .spawn(move || scheduler_loop(app_handle))
    {
        engine().started.store(false, Ordering::SeqCst);
        crate::diagnostics::record_log(
            "ERROR",
            "reminder",
            format!("failed to spawn reminder thread: {err}"),
        );
    }
}

/// Wake the background reminder thread and reconcile any currently visible reminder card after
/// note creation, edit, completion, archiving, deletion, or restore.
pub fn on_notes_changed(app: &AppHandle) {
    let should_reconcile = {
        match engine().inner.lock() {
            Ok(mut rt) => {
                rt.wake_seq = rt.wake_seq.wrapping_add(1);
                !rt.active_entries.is_empty()
            }
            Err(_) => false,
        }
    };
    engine().wake.notify_all();

    if should_reconcile {
        reconcile_open_card(app);
    }
}

/// Wake the background reminder thread after reminder settings change (e.g. pet advance lead time).
pub fn on_settings_changed(_app: &AppHandle) {
    if let Ok(mut rt) = engine().inner.lock() {
        rt.wake_seq = rt.wake_seq.wrapping_add(1);
    }
    engine().wake.notify_all();
}

fn get_reminder_state_on_runtime<F>(
    runtime: &Mutex<ReminderRuntime>,
    repo: &NoteRepository,
    mut after_resolve_hook: F,
) -> Result<ReminderCardStateDto, String>
where
    F: FnMut(usize, &Mutex<ReminderRuntime>),
{
    for attempt in 0..MAX_SNAPSHOT_CAS_RETRIES {
        let (mut entries, snapshot_rev) = {
            let rt = runtime
                .lock()
                .map_err(|e| format!("reminder state lock poisoned: {e}"))?;
            if rt.active_entries.is_empty() {
                return Ok(ReminderCardStateDto {
                    items: Vec::new(),
                    revision: rt.revision,
                });
            }
            (rt.active_entries.clone(), rt.revision)
        };

        let items = resolve_active_card_items(repo, &mut entries)?;
        after_resolve_hook(attempt, runtime);

        let mut rt = runtime
            .lock()
            .map_err(|e| format!("reminder state lock poisoned: {e}"))?;
        if rt.revision != snapshot_rev {
            // Runtime changed while querying SQLite (dismiss/remove or new due batch);
            // retry from the latest state rather than writing back a stale snapshot.
            continue;
        }
        if rt.active_entries != entries {
            rt.active_entries = entries;
            rt.revision = rt.revision.wrapping_add(1);
        }
        return Ok(ReminderCardStateDto {
            items,
            revision: rt.revision,
        });
    }

    // Contention fallback: return resolved current snapshot without mutating shared runtime.
    let (mut entries, revision) = {
        let rt = runtime
            .lock()
            .map_err(|e| format!("reminder state lock poisoned: {e}"))?;
        (rt.active_entries.clone(), rt.revision)
    };
    let items = resolve_active_card_items(repo, &mut entries)?;
    Ok(ReminderCardStateDto { items, revision })
}

fn reconcile_open_card_on_runtime<F>(
    runtime: &Mutex<ReminderRuntime>,
    repo: &NoteRepository,
    mut after_resolve_hook: F,
) -> Result<ReconcileCardOutcome, String>
where
    F: FnMut(usize, &Mutex<ReminderRuntime>),
{
    for attempt in 0..MAX_SNAPSHOT_CAS_RETRIES {
        let (mut entries, snapshot_rev) = {
            let rt = runtime
                .lock()
                .map_err(|e| format!("reminder state lock poisoned: {e}"))?;
            if rt.active_entries.is_empty() {
                return Ok(ReconcileCardOutcome::SkippedEmpty);
            }
            (rt.active_entries.clone(), rt.revision)
        };

        let items = resolve_active_card_items(repo, &mut entries)?;
        after_resolve_hook(attempt, runtime);

        let mut rt = runtime
            .lock()
            .map_err(|e| format!("reminder state lock poisoned: {e}"))?;
        if rt.revision != snapshot_rev {
            // Another mutation arrived during DB reconciliation; re-snapshot to avoid
            // dropping newly arrived reminders or resurrecting dismissed/completed ones.
            continue;
        }
        rt.active_entries = entries;
        rt.revision = rt.revision.wrapping_add(1);
        let revision = rt.revision;
        if items.is_empty() {
            return Ok(ReconcileCardOutcome::BecameEmpty { revision });
        }
        return Ok(ReconcileCardOutcome::Updated(ReminderCardStateDto {
            items,
            revision,
        }));
    }

    Ok(ReconcileCardOutcome::SkippedEmpty)
}

fn merge_due_batch_on_runtime<F>(
    runtime: &Mutex<ReminderRuntime>,
    repo: &NoteRepository,
    due_notes: &[NoteDto],
    mut after_resolve_hook: F,
) -> Result<Option<ReminderCardStateDto>, String>
where
    F: FnMut(usize, &Mutex<ReminderRuntime>),
{
    for attempt in 0..MAX_SNAPSHOT_CAS_RETRIES {
        let (mut entries, snapshot_rev) = {
            let rt = runtime
                .lock()
                .map_err(|e| format!("reminder state lock poisoned: {e}"))?;
            (rt.active_entries.clone(), rt.revision)
        };

        merge_due_entries(&mut entries, due_notes);
        let items = resolve_active_card_items(repo, &mut entries)?;
        after_resolve_hook(attempt, runtime);

        let mut rt = runtime
            .lock()
            .map_err(|e| format!("reminder state lock poisoned: {e}"))?;
        if rt.revision != snapshot_rev {
            // Concurrent dismiss/remove/update occurred while resolving due batch;
            // re-merge onto the latest active list so old dismissed entries never resurrect.
            continue;
        }
        if items.is_empty() {
            if rt.active_entries != entries {
                rt.active_entries = entries;
                rt.revision = rt.revision.wrapping_add(1);
            }
            return Ok(None);
        }
        rt.active_entries = entries;
        rt.revision = rt.revision.wrapping_add(1);
        return Ok(Some(ReminderCardStateDto {
            items,
            revision: rt.revision,
        }));
    }

    Err("reminder state contended during due batch merge".to_string())
}

/// Fetch the current active reminder card items (used by `ReminderApp` on initial mount).
pub fn get_reminder_state(app: &AppHandle) -> Result<ReminderCardStateDto, String> {
    let state = app
        .try_state::<AppState>()
        .ok_or_else(|| "application state unavailable".to_string())?;
    get_reminder_state_on_runtime(&engine().inner, &state.repo, |_, _| {})
}

/// Idempotently mark a reminder note as done (never toggles an already-done note back to undone).
pub fn complete_reminder_note(app: &AppHandle, id: &str) -> Result<Option<NoteDto>, String> {
    let state = app
        .try_state::<AppState>()
        .ok_or_else(|| "application state unavailable".to_string())?;

    let updated = match state.repo.get_note(id)? {
        Some(existing) if !existing.is_done => {
            let toggled = state.repo.toggle_note_done(id)?;
            crate::window::pet_memory::record_note_done_toggle(app, true, None);
            Some(toggled)
        }
        Some(existing) => Some(existing),
        None => None,
    };

    remove_active_note(app, id);
    Ok(updated)
}

/// Dismiss the reminder card without modifying any notes ("知道了").
pub fn dismiss_reminder(app: &AppHandle) -> Result<(), String> {
    {
        let mut rt = engine()
            .inner
            .lock()
            .map_err(|e| format!("reminder state lock poisoned: {e}"))?;
        rt.active_entries.clear();
        rt.revision = rt.revision.wrapping_add(1);
    }
    pet::clear_pending_reminder();
    close_reminder_window(app);
    Ok(())
}

/// Resize the open reminder window to match its measured content height while keeping its anchor
/// position and never stealing focus.
pub fn resize_reminder_window(app: &AppHandle, logical_height: f64) -> Result<(), String> {
    if !logical_height.is_finite() {
        return Ok(());
    }
    let Some(win) = app.get_webview_window(REMINDER_LABEL) else {
        return Ok(());
    };
    let monitors = collect_app_monitors(app);
    let Some(current) = read_current_window_rect(&win) else {
        return Ok(());
    };
    let clamped_h = logical_height.clamp(REMINDER_CARD_MIN_HEIGHT, REMINDER_CARD_MAX_HEIGHT);
    let (nx, ny, nw, nh) = compute_reminder_resize_frame(
        &monitors,
        current,
        REMINDER_CARD_WIDTH,
        clamped_h,
        reminder_anchor_bottom(),
    );
    if (nx - current.x).abs() < 1.0
        && (ny - current.y).abs() < 1.0
        && (nw - current.width).abs() < 1.0
        && (nh - current.height).abs() < 1.0
    {
        return Ok(());
    }
    let _ = platform::set_window_frame_desktop(&win, nx, ny, nw, nh, None);
    Ok(())
}

fn remove_active_note(app: &AppHandle, note_id: &str) {
    let (empty_now, revision) = {
        let Ok(mut rt) = engine().inner.lock() else {
            return;
        };
        let before = rt.active_entries.len();
        rt.active_entries.retain(|e| e.note_id != note_id);
        if rt.active_entries.len() != before {
            rt.revision = rt.revision.wrapping_add(1);
        }
        (rt.active_entries.is_empty(), rt.revision)
    };

    if empty_now {
        let still_empty = engine()
            .inner
            .lock()
            .map(|rt| rt.active_entries.is_empty() && rt.revision == revision)
            .unwrap_or(false);
        if still_empty {
            pet::clear_pending_reminder();
            close_reminder_window(app);
        }
    } else {
        reconcile_open_card(app);
    }
}

fn reconcile_open_card(app: &AppHandle) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };

    let Ok(outcome) = reconcile_open_card_on_runtime(&engine().inner, &state.repo, |_, _| {}) else {
        return;
    };

    match outcome {
        ReconcileCardOutcome::SkippedEmpty => {}
        ReconcileCardOutcome::BecameEmpty { revision } => {
            // Re-verify no new reminder arrived after reconciliation before closing the window.
            let still_empty = engine()
                .inner
                .lock()
                .map(|rt| rt.active_entries.is_empty() && rt.revision == revision)
                .unwrap_or(false);
            if still_empty {
                pet::clear_pending_reminder();
                close_reminder_window(app);
            }
        }
        ReconcileCardOutcome::Updated(dto) => {
            let _ = app.emit(EVENT_REMINDER_STATE, &dto);
            if let Some(win) = app.get_webview_window(REMINDER_LABEL) {
                let est_h = estimate_reminder_card_height(dto.items.len());
                let monitors = collect_app_monitors(app);
                if let Some(current) = read_current_window_rect(&win) {
                    let (nx, ny, nw, nh) = compute_reminder_resize_frame(
                        &monitors,
                        current,
                        REMINDER_CARD_WIDTH,
                        est_h,
                        reminder_anchor_bottom(),
                    );
                    let _ = platform::set_window_frame_desktop(&win, nx, ny, nw, nh, None);
                }
            }
        }
    }
}

fn scheduler_loop(app: AppHandle) {
    let mut pre_reminded: HashMap<String, i64> = HashMap::new();
    loop {
        let seq_before = match engine().inner.lock() {
            Ok(rt) => rt.wake_seq,
            Err(_) => return,
        };

        let Some(state) = app.try_state::<AppState>() else {
            return;
        };

        let now = now_ms();
        let mem_floor = engine()
            .inner
            .lock()
            .ok()
            .and_then(|rt| rt.mem_watermark_floor);

        // If an earlier watermark DB write failed, retry persisting it before polling.
        if let Some(floor) = mem_floor {
            if floor <= now && state.repo.set_reminder_watermark(floor).is_ok() {
                if let Ok(mut rt) = engine().inner.lock() {
                    rt.mem_watermark_floor = None;
                }
            }
        }

        let effective_now = now;
        let result = poll_due_reminders(&state.repo, effective_now, |due| {
            handle_due_batch(&app, due)
        });

        let wait_opt = match result {
            Ok(outcome) => {
                let settings = state.repo.get_settings().unwrap_or_default();
                let advance_minutes = settings.reminder_pet_advance_minutes;
                let content_protected = settings.content_protected;
                let pre_wait = match poll_pre_reminders(
                    &state.repo,
                    &mut pre_reminded,
                    outcome.watermark_ms,
                    effective_now,
                    advance_minutes,
                    |upcoming| {
                        handle_pre_remind_batch(
                            &app,
                            upcoming,
                            effective_now,
                            advance_minutes,
                            content_protected,
                        )
                    },
                ) {
                    Ok(w) => w,
                    Err(err) => {
                        crate::diagnostics::record_log(
                            "WARN",
                            "reminder",
                            format!("pet pre-reminder poll skipped: {err}"),
                        );
                        None
                    }
                };
                match (outcome.next_wait, pre_wait) {
                    (Some(a), Some(b)) => Some(a.min(b)),
                    (a, b) => a.or(b),
                }
            }
            Err(err) => {
                // Never log note titles — only high-level scheduler error context.
                crate::diagnostics::record_log(
                    "WARN",
                    "reminder",
                    format!("reminder poll failed, backing off: {err}"),
                );
                // If the card already opened but only DB watermark write failed, guard in-memory
                // to avoid an immediate busy retry loop.
                if err.contains("sync_meta") {
                    if let Ok(mut rt) = engine().inner.lock() {
                        rt.mem_watermark_floor = Some(effective_now);
                    }
                }
                Some(RETRY_BACKOFF_DURATION)
            }
        };

        let guard = match engine().inner.lock() {
            Ok(g) => g,
            Err(_) => return,
        };
        if guard.wake_seq != seq_before {
            // A note mutation arrived while we were polling — re-evaluate immediately.
            continue;
        }
        match wait_opt {
            None => {
                // Zero future reminders: sleep completely until a note mutation wakes us.
                drop(engine().wake.wait(guard));
            }
            Some(dur) => {
                drop(engine().wake.wait_timeout(guard, dur));
            }
        }
    }
}

fn handle_pre_remind_batch(
    app: &AppHandle,
    upcoming_notes: &[NoteDto],
    now_ms: i64,
    advance_minutes: i32,
    content_protected: bool,
) -> Result<(), String> {
    if upcoming_notes.is_empty() {
        return Ok(());
    }
    let count = upcoming_notes.len() as i64;
    let bubble = format_pre_reminder_bubble(
        upcoming_notes,
        now_ms,
        advance_minutes,
        content_protected,
    );
    crate::diagnostics::record_log(
        "INFO",
        "reminder",
        format!("sent pet advance pre-reminder for {count} upcoming note(s)"),
    );
    let _ = pet::emit_pet_reminder(app, count, bubble, true);
    Ok(())
}

fn handle_due_batch(app: &AppHandle, due_notes: &[NoteDto]) -> Result<(), String> {
    let state = app
        .try_state::<AppState>()
        .ok_or_else(|| "application state unavailable".to_string())?;

    let Some(dto) =
        merge_due_batch_on_runtime(&engine().inner, &state.repo, due_notes, |_, _| {})?
    else {
        return Ok(());
    };
    let count = dto.items.len() as i64;
    let content_protected = state
        .repo
        .get_settings()
        .map(|s| s.content_protected)
        .unwrap_or(false);
    let bubble = format_due_reminder_bubble(&dto.items, content_protected);

    present_reminder_window(app, &dto)?;

    crate::diagnostics::record_log(
        "INFO",
        "reminder",
        format!("presented reminder card for {count} due note(s)"),
    );

    // Notify desktop and in-window pets gently (does not fail card delivery if pet is disabled).
    let _ = pet::emit_pet_reminder(app, count, bubble, false);
    Ok(())
}

fn present_reminder_window(
    app: &AppHandle,
    dto: &ReminderCardStateDto,
) -> Result<(), String> {
    let est_h = estimate_reminder_card_height(dto.items.len());
    let monitors = collect_app_monitors(app);

    if let Some(win) = app.get_webview_window(REMINDER_LABEL) {
        if let Some(current) = read_current_window_rect(&win) {
            let (nx, ny, nw, nh) = compute_reminder_resize_frame(
                &monitors,
                current,
                REMINDER_CARD_WIDTH,
                est_h,
                reminder_anchor_bottom(),
            );
            let _ = platform::set_window_frame_desktop(&win, nx, ny, nw, nh, None);
        }
        let _ = app.emit(EVENT_REMINDER_STATE, dto);
        platform::show_window_no_activate(&win);
        return Ok(());
    }

    let cursor = platform::get_cursor_logical_position();
    let (x, y, phys_w, phys_h) = compute_reminder_card_frame(
        &monitors,
        cursor,
        REMINDER_CARD_WIDTH,
        est_h,
        reminder_anchor_bottom(),
    );

    let settings = app
        .try_state::<AppState>()
        .and_then(|s| s.repo.get_settings().ok())
        .unwrap_or_default();

    let url = WebviewUrl::App("reminder.html".into());
    #[allow(unused_mut)]
    let mut builder = WebviewWindowBuilder::new(app, REMINDER_LABEL, url)
        .title("ZMemo 提醒")
        .inner_size(REMINDER_CARD_WIDTH, est_h)
        .transparent(true)
        .decorations(false)
        .always_on_top(true)
        .resizable(false)
        .skip_taskbar(true)
        .focused(false)
        // The card usually appears over another app: its buttons must work on the very first click.
        .accept_first_mouse(true)
        .visible(false);
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    {
        builder = builder.shadow(false);
    }
    let win = builder
        .build()
        .map_err(|e| format!("failed to build reminder window: {e}"))?;

    let _ = platform::set_window_frame_desktop(&win, x, y, phys_w, phys_h, None);
    platform::configure_reminder_window(&win, &settings.skin_id);
    let _ = win.set_content_protected(settings.content_protected);

    let app_handle = app.clone();
    win.on_window_event(move |event| match event {
        WindowEvent::CloseRequested { .. } | WindowEvent::Destroyed => {
            if let Ok(mut rt) = engine().inner.lock() {
                if !rt.active_entries.is_empty() {
                    rt.active_entries.clear();
                    rt.revision = rt.revision.wrapping_add(1);
                }
            }
            pet::clear_pending_reminder();
            let _ = &app_handle;
        }
        _ => {}
    });

    platform::show_window_no_activate(&win);
    let _ = app.emit(EVENT_REMINDER_STATE, dto);
    Ok(())
}

fn close_reminder_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window(REMINDER_LABEL) {
        if win.destroy().is_err() {
            let _ = win.close();
        }
    }
}

fn collect_app_monitors(app: &AppHandle) -> Vec<MonitorRect> {
    if let Some(drawer) = app.get_webview_window(DRAWER_LABEL) {
        let list = collect_monitors(&drawer);
        if !list.is_empty() {
            return list;
        }
    }
    for (_label, win) in app.webview_windows() {
        let list = collect_monitors(&win);
        if !list.is_empty() {
            return list;
        }
    }
    let primary_sig = app
        .primary_monitor()
        .ok()
        .flatten()
        .map(|m| (m.position().x, m.position().y, m.size().width, m.size().height));
    app.available_monitors()
        .unwrap_or_default()
        .into_iter()
        .map(|m| monitor_to_rect(&m, primary_sig))
        .collect()
}

fn monitor_to_rect(monitor: &Monitor, primary_sig: Option<(i32, i32, u32, u32)>) -> MonitorRect {
    let pos = monitor.position();
    let size = monitor.size();
    let work = monitor.work_area();
    let is_primary = primary_sig == Some((pos.x, pos.y, size.width, size.height));
    let scale = monitor.scale_factor().max(0.5);

    #[cfg(target_os = "macos")]
    {
        MonitorRect {
            x: pos.x as f64 / scale,
            y: pos.y as f64 / scale,
            width: size.width as f64 / scale,
            height: size.height as f64 / scale,
            work_x: work.position.x as f64 / scale,
            work_y: work.position.y as f64 / scale,
            work_width: work.size.width as f64 / scale,
            work_height: work.size.height as f64 / scale,
            scale_factor: 1.0,
            is_primary,
        }
    }

    #[cfg(not(target_os = "macos"))]
    {
        MonitorRect {
            x: pos.x as f64,
            y: pos.y as f64,
            width: size.width as f64,
            height: size.height as f64,
            work_x: work.position.x as f64,
            work_y: work.position.y as f64,
            work_width: work.size.width as f64,
            work_height: work.size.height as f64,
            scale_factor: scale,
            is_primary,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{CreateNoteInput, UpdateNoteInput};

    fn make_note(repo: &NoteRepository, title: &str, remind_at: Option<i64>) -> NoteDto {
        repo.create_note(CreateNoteInput {
            title: title.to_string(),
            content: None,
            group_id: None,
            remind_at,
        })
        .expect("create note")
    }

    #[test]
    fn first_upgrade_initializes_watermark_and_skips_historically_overdue_notes() {
        let repo = NoteRepository::open_in_memory().expect("open in-memory db");
        let t0 = 1_700_000_000_000_i64;
        // Two old overdue notes existing before upgrade
        make_note(&repo, "旧过期便签 A", Some(t0 - 86_400_000));
        make_note(&repo, "旧过期便签 B", Some(t0 - 5_000));
        // One future note 30s ahead
        make_note(&repo, "未来提醒", Some(t0 + 30_000));

        assert_eq!(repo.get_reminder_watermark().unwrap(), None);

        let mut fired_ids = Vec::new();
        let outcome = poll_due_reminders(&repo, t0, |due| {
            fired_ids.extend(due.iter().map(|n| n.id.clone()));
            Ok(())
        })
        .expect("poll succeeds");

        assert!(fired_ids.is_empty(), "old overdue notes must not pop on first upgrade");
        assert!(outcome.due_notes.is_empty());
        assert_eq!(outcome.watermark_ms, t0);
        assert_eq!(repo.get_reminder_watermark().unwrap(), Some(t0));
        assert_eq!(outcome.next_wait, Some(Duration::from_secs(30)));
    }

    #[test]
    fn fires_on_time_and_caps_sleep_at_60_seconds_or_sleeps_indefinitely_when_empty() {
        let repo = NoteRepository::open_in_memory().expect("open in-memory db");
        let t0 = 1_700_000_000_000_i64;
        ensure_watermark_initialized(&repo, t0).unwrap();

        // No future reminders -> None (sleep indefinitely until woken)
        let idle = poll_due_reminders(&repo, t0, |_| Ok(())).unwrap();
        assert_eq!(idle.next_wait, None);

        // Reminder 5 minutes in the future -> capped at 60s
        let target = t0 + 300_000;
        let note = make_note(&repo, "开会前准备", Some(target));
        let before = poll_due_reminders(&repo, t0, |_| panic!("must not fire early")).unwrap();
        assert_eq!(before.next_wait, Some(MAX_SLEEP_DURATION));

        // 12 seconds before due -> sleeps exactly 12s
        let near = poll_due_reminders(&repo, target - 12_000, |_| panic!("must not fire early")).unwrap();
        assert_eq!(near.next_wait, Some(Duration::from_secs(12)));

        // Exactly at due time -> fires once and advances watermark
        let mut fired = Vec::new();
        let at_due = poll_due_reminders(&repo, target, |due| {
            fired.extend(due.iter().map(|n| n.id.clone()));
            Ok(())
        })
        .unwrap();
        assert_eq!(fired, vec![note.id]);
        assert_eq!(at_due.watermark_ms, target);
        assert_eq!(at_due.next_wait, None);
    }

    #[test]
    fn merges_multiple_missed_reminders_into_one_batch() {
        let repo = NoteRepository::open_in_memory().expect("open in-memory db");
        let t0 = 1_700_000_000_000_i64;
        ensure_watermark_initialized(&repo, t0).unwrap();

        let n2 = make_note(&repo, "第二条", Some(t0 + 120_000));
        let n1 = make_note(&repo, "第一条", Some(t0 + 60_000));
        let n3 = make_note(&repo, "第三条", Some(t0 + 180_000));
        let _future = make_note(&repo, "更晚的提醒", Some(t0 + 900_000));

        // Machine slept for 5 minutes and woke up at t0 + 300_000
        let wake_now = t0 + 300_000;
        let mut batches = 0usize;
        let mut ids = Vec::new();
        let outcome = poll_due_reminders(&repo, wake_now, |due| {
            batches += 1;
            ids.extend(due.iter().map(|n| n.id.clone()));
            Ok(())
        })
        .unwrap();

        assert_eq!(batches, 1, "all missed reminders should be delivered in one merged batch");
        assert_eq!(ids, vec![n1.id, n2.id, n3.id], "sorted by remind_at ascending");
        assert_eq!(outcome.watermark_ms, wake_now);
        assert_eq!(outcome.next_wait, Some(MAX_SLEEP_DURATION));
    }

    #[test]
    fn snooze_ten_minutes_fires_again_ten_minutes_later() {
        let repo = NoteRepository::open_in_memory().expect("open in-memory db");
        let t0 = 1_700_000_000_000_i64;
        ensure_watermark_initialized(&repo, t0).unwrap();

        let first_due = t0 + 60_000;
        let note = make_note(&repo, "喝水站起来走走", Some(first_due));

        // First trigger
        let mut fire_count = 0usize;
        poll_due_reminders(&repo, first_due, |due| {
            fire_count += due.len();
            Ok(())
        })
        .unwrap();
        assert_eq!(fire_count, 1);

        // User clicks "10 分钟后再叫我" 5 seconds later
        let snooze_clicked = first_due + 5_000;
        let next_due = snooze_clicked + 10 * 60_000;
        repo.update_note(UpdateNoteInput {
            id: note.id.clone(),
            remind_at: Some(next_due),
            ..Default::default()
        })
        .unwrap();

        // Still before snoozed time -> must not fire
        let mid = poll_due_reminders(&repo, next_due - 1_000, |_| panic!("too early")).unwrap();
        assert_eq!(mid.next_wait, Some(Duration::from_secs(1)));

        // At snoozed time -> fires again
        let mut fired_again = Vec::new();
        poll_due_reminders(&repo, next_due, |due| {
            fired_again.extend(due.iter().map(|n| n.id.clone()));
            Ok(())
        })
        .unwrap();
        assert_eq!(fired_again, vec![note.id]);
    }

    #[test]
    fn skips_completed_archived_and_deleted_notes() {
        let repo = NoteRepository::open_in_memory().expect("open in-memory db");
        let t0 = 1_700_000_000_000_i64;
        ensure_watermark_initialized(&repo, t0).unwrap();

        let due_at = t0 + 60_000;
        let done_note = make_note(&repo, "已完成的便签", Some(due_at));
        let archived_note = make_note(&repo, "已归档的便签", Some(due_at));
        let deleted_note = make_note(&repo, "已删除的便签", Some(due_at));
        let active_note = make_note(&repo, "有效便签", Some(due_at));

        repo.toggle_note_done(&done_note.id).unwrap();
        repo.set_note_archived(&archived_note.id, true).unwrap();
        repo.delete_note(&deleted_note.id).unwrap();

        let mut fired = Vec::new();
        poll_due_reminders(&repo, due_at, |due| {
            fired.extend(due.iter().map(|n| n.id.clone()));
            Ok(())
        })
        .unwrap();

        assert_eq!(fired, vec![active_note.id]);
    }

    #[test]
    fn clock_rollback_pulls_future_watermark_back_to_now() {
        let repo = NoteRepository::open_in_memory().expect("open in-memory db");
        let t_future = 1_700_003_600_000_i64;
        ensure_watermark_initialized(&repo, t_future).unwrap();
        assert_eq!(repo.get_reminder_watermark().unwrap(), Some(t_future));

        // System clock rolls back by 1 hour
        let t_rolled_back = t_future - 3_600_000;
        let old_note = make_note(&repo, "回拨前的旧提醒", Some(t_rolled_back - 10_000));
        let upcoming = make_note(&repo, "回拨后的新提醒", Some(t_rolled_back + 60_000));

        // First poll pulls watermark back to t_rolled_back without firing old_note
        let res = poll_due_reminders(&repo, t_rolled_back, |_| panic!("must not fire on rollback"))
            .unwrap();
        assert_eq!(res.watermark_ms, t_rolled_back);
        assert_eq!(repo.get_reminder_watermark().unwrap(), Some(t_rolled_back));
        assert_eq!(res.next_wait, Some(MAX_SLEEP_DURATION));

        // 60 seconds later, upcoming fires normally while old_note stays skipped
        let mut fired = Vec::new();
        poll_due_reminders(&repo, t_rolled_back + 60_000, |due| {
            fired.extend(due.iter().map(|n| n.id.clone()));
            Ok(())
        })
        .unwrap();
        assert_eq!(fired, vec![upcoming.id]);
        assert!(!fired.contains(&old_note.id));
    }

    #[test]
    fn does_not_refire_after_restart_and_preserves_reminder_if_delivery_fails() {
        let unique = format!(
            "zmemo-reminder-test-{}-{}.db",
            std::process::id(),
            now_ms()
        );
        let db_path = std::env::temp_dir().join(unique);
        let _ = std::fs::remove_file(&db_path);

        let t0 = 1_700_000_000_000_i64;
        let due_at = t0 + 30_000;
        let note_id: String;

        {
            let repo = NoteRepository::open(&db_path).expect("open temp db");
            ensure_watermark_initialized(&repo, t0).unwrap();
            let note = make_note(&repo, "重启幂等测试", Some(due_at));
            note_id = note.id;

            // Simulate delivery failure (e.g. crash/window error before showing card):
            // watermark must NOT advance so reminder is not lost.
            let failed = poll_due_reminders(&repo, due_at, |_| {
                Err("simulated window spawn failure".to_string())
            });
            assert!(failed.is_err());
            assert_eq!(repo.get_reminder_watermark().unwrap(), Some(t0));
        }

        // First "restart" after failed delivery -> reminder still fires and advances watermark
        {
            let repo = NoteRepository::open(&db_path).expect("reopen temp db #1");
            let mut fired = Vec::new();
            poll_due_reminders(&repo, due_at + 1_000, |due| {
                fired.extend(due.iter().map(|n| n.id.clone()));
                Ok(())
            })
            .unwrap();
            assert_eq!(fired, vec![note_id.clone()]);
            assert_eq!(repo.get_reminder_watermark().unwrap(), Some(due_at + 1_000));
        }

        // Second "restart" after successful delivery -> must NOT fire again
        {
            let repo = NoteRepository::open(&db_path).expect("reopen temp db #2");
            let outcome = poll_due_reminders(&repo, due_at + 5_000, |_| {
                panic!("reminder must not refire after restart");
            })
            .unwrap();
            assert!(outcome.due_notes.is_empty());
            assert_eq!(outcome.next_wait, None);
        }

        let _ = std::fs::remove_file(&db_path);
        let _ = std::fs::remove_file(format!("{}-wal", db_path.display()));
        let _ = std::fs::remove_file(format!("{}-shm", db_path.display()));
    }

    #[test]
    fn active_card_reconciliation_syncs_edits_and_drops_completed_deleted_or_rescheduled_notes() {
        let repo = NoteRepository::open_in_memory().expect("open in-memory db");
        let t0 = 1_700_000_000_000_i64;
        let a = make_note(&repo, "标题 A", Some(t0));
        let b = make_note(&repo, "标题 B", Some(t0 + 1_000));
        let c = make_note(&repo, "标题 C", Some(t0 + 2_000));
        let d = make_note(&repo, "标题 D", Some(t0 + 3_000));

        let mut entries = Vec::new();
        merge_due_entries(&mut entries, &[a.clone(), b.clone(), c.clone(), d.clone()]);
        assert_eq!(entries.len(), 4);

        // Edit title of A, complete B, reschedule C, delete D
        repo.update_note(UpdateNoteInput {
            id: a.id.clone(),
            title: Some("标题 A（已改）".to_string()),
            ..Default::default()
        })
        .unwrap();
        repo.toggle_note_done(&b.id).unwrap();
        repo.update_note(UpdateNoteInput {
            id: c.id.clone(),
            remind_at: Some(t0 + 600_000),
            ..Default::default()
        })
        .unwrap();
        repo.delete_note(&d.id).unwrap();

        let items = resolve_active_card_items(&repo, &mut entries).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].id, a.id);
        assert_eq!(items[0].title, "标题 A（已改）");
    }

    #[test]
    fn reminder_card_frame_picks_cursor_monitor_with_dpi_scaling() {
        let primary = MonitorRect {
            x: 0.0,
            y: 0.0,
            width: 1920.0,
            height: 1080.0,
            work_x: 0.0,
            work_y: 0.0,
            work_width: 1920.0,
            work_height: 1040.0,
            scale_factor: 1.0,
            is_primary: true,
        };
        let hidpi_secondary = MonitorRect {
            x: 1920.0,
            y: 0.0,
            width: 3840.0,
            height: 2160.0,
            work_x: 1920.0,
            work_y: 0.0,
            work_width: 3840.0,
            work_height: 2080.0,
            scale_factor: 2.0,
            is_primary: false,
        };
        let monitors = [primary, hidpi_secondary];

        // Cursor on HiDPI secondary monitor, Windows bottom-right anchor
        let (x, y, w, h) = compute_reminder_card_frame(
            &monitors,
            Some((2500.0, 900.0)),
            REMINDER_CARD_WIDTH,
            180.0,
            true,
        );
        assert_eq!(w, REMINDER_CARD_WIDTH * 2.0);
        assert_eq!(h, 360.0);
        assert_eq!(x, 1920.0 + 3840.0 - w - 32.0);
        assert_eq!(y, 2080.0 - h - 32.0);

        // Cursor on primary monitor, macOS top-right anchor
        let (mx, my, mw, mh) = compute_reminder_card_frame(
            &monitors,
            Some((400.0, 300.0)),
            REMINDER_CARD_WIDTH,
            180.0,
            false,
        );
        assert_eq!(mw, REMINDER_CARD_WIDTH);
        assert_eq!(mh, 180.0);
        assert_eq!(mx, 1920.0 - mw - 16.0);
        assert_eq!(my, 16.0);
    }

    #[test]
    fn pet_reminder_target_lands_on_cursor_monitor_floor_and_bubbles_are_gentle() {
        let left = MonitorRect::simple(-1920.0, 0.0, 1920.0, 1080.0, false);
        let right = MonitorRect::simple(0.0, 0.0, 1920.0, 1080.0, true);
        let monitors = [left, right];

        let target = compute_pet_reminder_target(&monitors, Some((-500.0, 400.0)), 156.0)
            .expect("target on left monitor");
        assert!(target.0 >= -1920.0 && target.0 <= 0.0);
        assert!((target.1 - (1080.0 - 156.0 * 0.35)).abs() < 0.01);

        assert_eq!(format_reminder_bubble_text(None), "到点啦，有件事要做哦");
        assert_eq!(format_reminder_bubble_text(Some(1)), "到点啦，有件事要做哦");
        assert_eq!(format_reminder_bubble_text(Some(3)), "到点啦，有 3 件事要做哦");
    }

    #[test]
    fn merges_newly_due_reminders_into_open_card_and_handles_corrupt_watermark_and_resize_anchor() {
        let repo = NoteRepository::open_in_memory().expect("open in-memory db");
        let t0 = 1_700_000_000_000_i64;
        // Corrupt/non-numeric watermark in sync_meta falls back cleanly to initialization
        repo.set_meta(crate::db::schema::META_REMINDER_WATERMARK_MS, "not-a-number")
            .unwrap();
        assert_eq!(ensure_watermark_initialized(&repo, t0).unwrap(), t0);

        // Batch 1 arrives at t0 + 60s; user keeps card open; Batch 2 arrives at t0 + 120s
        let first = make_note(&repo, "第一波提醒", Some(t0 + 60_000));
        let second = make_note(&repo, "第二波提醒", Some(t0 + 120_000));

        let mut active = Vec::new();
        poll_due_reminders(&repo, t0 + 60_000, |due| {
            merge_due_entries(&mut active, due);
            Ok(())
        })
        .unwrap();
        assert_eq!(active.len(), 1);

        poll_due_reminders(&repo, t0 + 120_000, |due| {
            merge_due_entries(&mut active, due);
            Ok(())
        })
        .unwrap();
        let items = resolve_active_card_items(&repo, &mut active).unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].id, first.id);
        assert_eq!(items[1].id, second.id);

        // Resizing keeps top anchor on macOS and bottom anchor on Windows
        let mon = MonitorRect::simple(0.0, 0.0, 1920.0, 1080.0, true);
        let cur = WindowRect {
            x: 1560.0,
            y: 880.0,
            width: REMINDER_CARD_WIDTH,
            height: 180.0,
        };
        let (wx, wy, _, wh) =
            compute_reminder_resize_frame(&[mon], cur, REMINDER_CARD_WIDTH, 280.0, true);
        assert_eq!(wx, 1560.0);
        assert_eq!(wy + wh, cur.y + cur.height);

        let cur_mac = WindowRect {
            x: 1560.0,
            y: 20.0,
            width: REMINDER_CARD_WIDTH,
            height: 180.0,
        };
        let (mx, my, _, mh) =
            compute_reminder_resize_frame(&[mon], cur_mac, REMINDER_CARD_WIDTH, 280.0, false);
        assert_eq!(mx, 1560.0);
        assert_eq!(my, 20.0);
        assert_eq!(mh, 280.0);
    }

    fn make_runtime(entries: Vec<ActiveReminderEntry>, revision: u64) -> Mutex<ReminderRuntime> {
        Mutex::new(ReminderRuntime {
            wake_seq: 0,
            revision,
            active_entries: entries,
            mem_watermark_floor: None,
        })
    }

    #[test]
    fn get_reminder_state_does_not_drop_new_reminder_or_resurrect_dismissed_one() {
        let repo = NoteRepository::open_in_memory().expect("open in-memory db");
        let t0 = 1_700_000_000_000_i64;
        let a = make_note(&repo, "旧提醒 A", Some(t0));
        let b = make_note(&repo, "新提醒 B", Some(t0 + 1_000));

        // Case 1: New reminder B arrives while get_reminder_state is resolving [A]
        let rt_add = make_runtime(
            vec![ActiveReminderEntry {
                note_id: a.id.clone(),
                triggered_remind_at: t0,
            }],
            1,
        );
        let state_after_add = get_reminder_state_on_runtime(&rt_add, &repo, |attempt, runtime| {
            if attempt == 0 {
                let mut g = runtime.lock().unwrap();
                merge_due_entries(&mut g.active_entries, std::slice::from_ref(&b));
                g.revision = g.revision.wrapping_add(1);
            }
        })
        .expect("get_reminder_state with concurrent add");
        let ids: Vec<&str> = state_after_add.items.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(ids, vec![a.id.as_str(), b.id.as_str()]);
        assert_eq!(rt_add.lock().unwrap().active_entries.len(), 2);

        // Case 2: User dismisses [A] while get_reminder_state is resolving [A]
        let rt_dismiss = make_runtime(
            vec![ActiveReminderEntry {
                note_id: a.id.clone(),
                triggered_remind_at: t0,
            }],
            1,
        );
        let state_after_dismiss =
            get_reminder_state_on_runtime(&rt_dismiss, &repo, |attempt, runtime| {
                if attempt == 0 {
                    let mut g = runtime.lock().unwrap();
                    g.active_entries.clear();
                    g.revision = g.revision.wrapping_add(1);
                }
            })
            .expect("get_reminder_state with concurrent dismiss");
        assert!(state_after_dismiss.items.is_empty());
        assert!(
            rt_dismiss.lock().unwrap().active_entries.is_empty(),
            "dismissed reminder must never be resurrected by stale snapshot"
        );
    }

    #[test]
    fn reconcile_open_card_does_not_drop_new_batch_or_resurrect_dismissed_entries() {
        let repo = NoteRepository::open_in_memory().expect("open in-memory db");
        let t0 = 1_700_000_000_000_i64;
        let a = make_note(&repo, "已完成的 A", Some(t0));
        let b = make_note(&repo, "并发到达的 B", Some(t0 + 2_000));
        // Mark A done in DB so reconcile's first pass sees [A] -> []
        repo.toggle_note_done(&a.id).unwrap();

        // Case 1: While reconcile resolves [A] -> [], handle_due_batch adds [B]
        let rt_new = make_runtime(
            vec![ActiveReminderEntry {
                note_id: a.id.clone(),
                triggered_remind_at: t0,
            }],
            1,
        );
        let outcome = reconcile_open_card_on_runtime(&rt_new, &repo, |attempt, runtime| {
            if attempt == 0 {
                let mut g = runtime.lock().unwrap();
                g.active_entries = vec![ActiveReminderEntry {
                    note_id: b.id.clone(),
                    triggered_remind_at: t0 + 2_000,
                }];
                g.revision = g.revision.wrapping_add(1);
            }
        })
        .expect("reconcile with concurrent due batch");
        match outcome {
            ReconcileCardOutcome::Updated(dto) => {
                assert_eq!(dto.items.len(), 1);
                assert_eq!(dto.items[0].id, b.id);
            }
            other => panic!("expected Updated with B, got {other:?}"),
        }
        let remaining = &rt_new.lock().unwrap().active_entries;
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].note_id, b.id);

        // Case 2: While reconcile resolves active [B], user dismisses the card
        let rt_dismiss = make_runtime(
            vec![ActiveReminderEntry {
                note_id: b.id.clone(),
                triggered_remind_at: t0 + 2_000,
            }],
            1,
        );
        let outcome_dismiss =
            reconcile_open_card_on_runtime(&rt_dismiss, &repo, |attempt, runtime| {
                if attempt == 0 {
                    let mut g = runtime.lock().unwrap();
                    g.active_entries.clear();
                    g.revision = g.revision.wrapping_add(1);
                }
            })
            .expect("reconcile with concurrent dismiss");
        assert_eq!(outcome_dismiss, ReconcileCardOutcome::SkippedEmpty);
        assert!(rt_dismiss.lock().unwrap().active_entries.is_empty());
    }

    #[test]
    fn handle_due_batch_does_not_resurrect_dismissed_or_removed_old_reminders() {
        let repo = NoteRepository::open_in_memory().expect("open in-memory db");
        let t0 = 1_700_000_000_000_i64;
        let old_a = make_note(&repo, "旧提醒 A", Some(t0));
        let old_c = make_note(&repo, "旧提醒 C", Some(t0 + 500));
        let new_b = make_note(&repo, "新提醒 B", Some(t0 + 1_000));

        // Case 1: User dismisses [old_a] while handle_due_batch is resolving [old_a, new_b]
        let rt_dismiss = make_runtime(
            vec![ActiveReminderEntry {
                note_id: old_a.id.clone(),
                triggered_remind_at: t0,
            }],
            1,
        );
        let dto = merge_due_batch_on_runtime(
            &rt_dismiss,
            &repo,
            std::slice::from_ref(&new_b),
            |attempt, runtime| {
                if attempt == 0 {
                    let mut g = runtime.lock().unwrap();
                    g.active_entries.clear();
                    g.revision = g.revision.wrapping_add(1);
                }
            },
        )
        .expect("merge due batch with concurrent dismiss")
        .expect("new_b must still be presented");

        assert_eq!(dto.items.len(), 1);
        assert_eq!(dto.items[0].id, new_b.id);
        let final_entries = &rt_dismiss.lock().unwrap().active_entries;
        assert_eq!(final_entries.len(), 1);
        assert_eq!(final_entries[0].note_id, new_b.id);

        // Case 2: User completes/removes [old_a] while [old_c] stays active and [new_b] arrives
        let rt_remove = make_runtime(
            vec![
                ActiveReminderEntry {
                    note_id: old_a.id.clone(),
                    triggered_remind_at: t0,
                },
                ActiveReminderEntry {
                    note_id: old_c.id.clone(),
                    triggered_remind_at: t0 + 500,
                },
            ],
            1,
        );
        let dto2 = merge_due_batch_on_runtime(
            &rt_remove,
            &repo,
            std::slice::from_ref(&new_b),
            |attempt, runtime| {
                if attempt == 0 {
                    let mut g = runtime.lock().unwrap();
                    g.active_entries.retain(|e| e.note_id != old_a.id);
                    g.revision = g.revision.wrapping_add(1);
                }
            },
        )
        .expect("merge due batch with concurrent note removal")
        .expect("old_c and new_b must both be presented");

        let ids2: Vec<&str> = dto2.items.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(ids2, vec![old_c.id.as_str(), new_b.id.as_str()]);
        let final_ids: Vec<String> = rt_remove
            .lock()
            .unwrap()
            .active_entries
            .iter()
            .map(|e| e.note_id.clone())
            .collect();
        assert_eq!(final_ids, vec![old_c.id, new_b.id]);
    }

    #[test]
    fn pet_pre_reminder_fires_once_at_lead_window_skips_short_reminders_and_rearms_on_reschedule() {
        let repo = NoteRepository::open_in_memory().expect("open in-memory db");
        let now = now_ms();
        let watermark = now - 1_000;
        ensure_watermark_initialized(&repo, watermark).unwrap();

        // Long-runway note: 10 minutes from now (updated_at ~= now -> runway = 10m > 5m30s)
        let long_due = now + 10 * 60_000;
        let long_note = make_note(&repo, "整理项目季度汇报并同步给全体团队成员", Some(long_due));

        // Short-runway note: 3 minutes from now (runway = 3m <= 5m30s -> must NOT pre-remind immediately)
        let short_due = now + 3 * 60_000;
        let _short_note = make_note(&repo, "立刻看一眼锅里汤", Some(short_due));

        let mut pre_reminded = HashMap::new();

        // At `now`, short_note is inside 5m window but skipped due to short runway; next pre-remind is long_due - 5m.
        let mut fired_now = Vec::new();
        let wait_now = poll_pre_reminders(&repo, &mut pre_reminded, watermark, now, 5, |notes| {
            fired_now.extend(notes.iter().map(|n| n.id.clone()));
            Ok(())
        })
        .unwrap();
        assert!(
            fired_now.is_empty(),
            "short-runway reminder must not immediately trigger a pre-reminder"
        );
        assert_eq!(wait_now, Some(MAX_SLEEP_DURATION));

        // At long_due - 5m (5 minutes before long_note), long_note pre-reminds ONCE
        let t_pre = long_due - 5 * 60_000;
        let mut fired_pre = Vec::new();
        let mut bubble_text = String::new();
        let wait_after = poll_pre_reminders(&repo, &mut pre_reminded, watermark, t_pre, 5, |notes| {
            fired_pre.extend(notes.iter().map(|n| n.id.clone()));
            bubble_text = format_pre_reminder_bubble(notes, t_pre, 5, false);
            Ok(())
        })
        .unwrap();
        assert_eq!(fired_pre, vec![long_note.id.clone()]);
        assert_eq!(wait_after, None);
        assert!(bubble_text.contains("还有 5 分钟要「整理项目季度汇报并同步给团队」") || bubble_text.contains("还有 5 分钟要「"));
        assert!(bubble_text.contains("…"));
        // Content-protected mode omits note title
        let protected_bubble = format_pre_reminder_bubble(std::slice::from_ref(&long_note), t_pre, 5, true);
        assert_eq!(protected_bubble, "还有 5 分钟有件事要做哦～");

        // Polling again 10s later does NOT duplicate the pre-reminder
        let mut fired_dup = Vec::new();
        poll_pre_reminders(&repo, &mut pre_reminded, watermark, t_pre + 10_000, 5, |notes| {
            fired_dup.extend(notes.iter().map(|n| n.id.clone()));
            Ok(())
        })
        .unwrap();
        assert!(fired_dup.is_empty(), "pre-reminder must be idempotent per (note_id, remind_at)");

        // Rescheduling long_note further out (+30m) cleanly re-arms pre-reminder for the new timestamp
        let rescheduled_due = now + 30 * 60_000;
        repo.update_note(UpdateNoteInput {
            id: long_note.id.clone(),
            remind_at: Some(rescheduled_due),
            ..Default::default()
        })
        .unwrap();
        let mut fired_rearmed = Vec::new();
        poll_pre_reminders(
            &repo,
            &mut pre_reminded,
            watermark,
            rescheduled_due - 5 * 60_000,
            5,
            |notes| {
                fired_rearmed.extend(notes.iter().map(|n| n.id.clone()));
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(fired_rearmed, vec![long_note.id]);

        // Disabled setting (0 minutes) returns None and never fires
        let wait_off = poll_pre_reminders(
            &repo,
            &mut pre_reminded,
            watermark,
            short_due - 60_000,
            0,
            |_| panic!("advance_minutes=0 must never trigger pre-reminder"),
        )
        .unwrap();
        assert_eq!(wait_off, None);
    }
}
