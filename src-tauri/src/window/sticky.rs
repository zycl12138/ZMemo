use std::collections::{HashMap, HashSet};
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

use tauri::{
    AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent,
};
use ulid::Ulid;

use crate::db::{
    is_valid_skin_id, is_valid_sticky_target_type, NotesChangedPayload, OpenStickyWindowInput,
    StickySleepPayload, StickyWindowDto,
};
use crate::platform;
use crate::state::AppState;
use crate::window::drawer::{collect_monitors, read_current_window_rect, DRAWER_LABEL};
use crate::window::geometry::{
    clamp_window_to_monitors, compute_sticky_initial_position_near_drawer, find_preferred_monitor,
    sticky_size_spec, MonitorRect, WindowRect,
};

/// One-time migration of legacy non-macOS sticky coordinates before any sticky window is restored
/// or reopened. Complete no-op on macOS.
fn ensure_legacy_sticky_coords_migrated(app: &AppHandle, monitors: &[MonitorRect]) {
    #[cfg(target_os = "macos")]
    {
        let _ = (app, monitors);
    }

    #[cfg(not(target_os = "macos"))]
    {
        if monitors.is_empty() {
            return;
        }
        let Some(state) = app.try_state::<AppState>() else {
            return;
        };
        match state.repo.migrate_legacy_sticky_coords_if_needed(monitors) {
            Ok(migrated) if migrated > 0 => {
                crate::diagnostics::record_log(
                    "INFO",
                    "sticky",
                    format!(
                        "migrated {migrated} legacy sticky coordinate(s) to virtual desktop space"
                    ),
                );
            }
            Ok(_) => {}
            Err(err) => {
                crate::diagnostics::record_log(
                    "WARN",
                    "sticky",
                    format!("legacy sticky coordinate migration skipped: {err}"),
                );
            }
        }
    }
}

pub const EVENT_STICKY_SLEEP: &str = "zmemo://sticky-sleep";
const EVENT_NOTES_CHANGED: &str = "zmemo://notes-changed";
const STICKY_BOUNDS_DEBOUNCE: Duration = Duration::from_millis(500);
const STICKY_CLOSE_WAIT_TIMEOUT: Duration = Duration::from_millis(400);
const STICKY_CLOSE_POLL_INTERVAL: Duration = Duration::from_millis(15);

/// Serializes concurrent `open_sticky_window` check-and-create calls across blocking threads
/// so rapid double-clicks cannot spawn duplicate DB rows or duplicate-label WebView errors.
static OPEN_STICKY_LOCK: Mutex<()> = Mutex::new(());

fn closing_sticky_labels() -> &'static Mutex<HashSet<String>> {
    static CLOSING: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    CLOSING.get_or_init(|| Mutex::new(HashSet::new()))
}

fn mark_sticky_closing(label: &str) {
    if let Ok(mut set) = closing_sticky_labels().lock() {
        set.insert(label.to_string());
    }
}

fn clear_sticky_closing(label: &str) {
    if let Ok(mut set) = closing_sticky_labels().lock() {
        set.remove(label);
    }
}

fn is_sticky_closing(label: &str) -> bool {
    closing_sticky_labels()
        .lock()
        .map(|set| set.contains(label))
        .unwrap_or(false)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppBoundStickyAction {
    Show,
    Hide,
    Keep,
}

/// Pure visibility state-machine decision for an open sticky window bound to a foreground app.
pub fn decide_app_bound_sticky_visibility(
    bound_app_id: Option<&str>,
    active_external_app_id: Option<&str>,
    is_currently_hidden_by_app: bool,
    is_force_shown: bool,
) -> AppBoundStickyAction {
    let bound = bound_app_id.map(str::trim).filter(|s| !s.is_empty());
    if bound.is_none() || is_force_shown {
        return if is_currently_hidden_by_app {
            AppBoundStickyAction::Show
        } else {
            AppBoundStickyAction::Keep
        };
    }

    let active = active_external_app_id
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let Some(active_id) = active else {
        // Foreground external app is not yet known (e.g. just launched): do not hide prematurely.
        return AppBoundStickyAction::Keep;
    };

    if platform::active_app::matches_bound_app(bound, Some(active_id)) {
        if is_currently_hidden_by_app {
            AppBoundStickyAction::Show
        } else {
            AppBoundStickyAction::Keep
        }
    } else if !is_currently_hidden_by_app {
        AppBoundStickyAction::Hide
    } else {
        AppBoundStickyAction::Keep
    }
}

fn app_hidden_stickies() -> &'static Mutex<HashSet<String>> {
    static HIDDEN: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    HIDDEN.get_or_init(|| Mutex::new(HashSet::new()))
}

fn force_shown_stickies() -> &'static Mutex<HashSet<String>> {
    static FORCED: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    FORCED.get_or_init(|| Mutex::new(HashSet::new()))
}

pub fn is_sticky_hidden_by_app(id: &str) -> bool {
    app_hidden_stickies()
        .lock()
        .map(|set| set.contains(id))
        .unwrap_or(false)
}

fn mark_sticky_hidden_by_app(id: &str) {
    if let Ok(mut set) = app_hidden_stickies().lock() {
        set.insert(id.to_string());
    }
}

fn clear_sticky_hidden_by_app(id: &str) -> bool {
    app_hidden_stickies()
        .lock()
        .map(|mut set| set.remove(id))
        .unwrap_or(false)
}

fn is_sticky_force_shown(id: &str) -> bool {
    force_shown_stickies()
        .lock()
        .map(|set| set.contains(id))
        .unwrap_or(false)
}

fn mark_sticky_force_shown(id: &str) {
    if let Ok(mut set) = force_shown_stickies().lock() {
        set.insert(id.to_string());
    }
}

fn clear_sticky_force_shown(id: &str) {
    if let Ok(mut set) = force_shown_stickies().lock() {
        set.remove(id);
    }
}

fn clear_all_force_shown_stickies() {
    if let Ok(mut set) = force_shown_stickies().lock() {
        set.clear();
    }
}

fn clear_sticky_app_binding_runtime_state(id: &str) {
    let _ = clear_sticky_hidden_by_app(id);
    clear_sticky_force_shown(id);
}

fn wait_for_closing_sticky_with<FClosing, FExists>(
    timeout: Duration,
    poll_interval: Duration,
    mut is_closing: FClosing,
    mut window_exists: FExists,
) -> Result<(), ()>
where
    FClosing: FnMut() -> bool,
    FExists: FnMut() -> bool,
{
    if !is_closing() {
        return Ok(());
    }
    let deadline = Instant::now() + timeout;
    loop {
        if !is_closing() && !window_exists() {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return if window_exists() { Err(()) } else { Ok(()) };
        }
        std::thread::sleep(poll_interval);
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct PendingStickyBounds {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    due_at: Instant,
}

#[derive(Default)]
struct StickyBoundsDebouncer {
    pending: HashMap<String, PendingStickyBounds>,
    flusher_running: bool,
}

impl StickyBoundsDebouncer {
    fn record(
        &mut self,
        sticky_id: &str,
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        now: Instant,
    ) -> bool {
        self.pending.insert(
            sticky_id.to_string(),
            PendingStickyBounds {
                x,
                y,
                width,
                height,
                due_at: now + STICKY_BOUNDS_DEBOUNCE,
            },
        );
        if self.flusher_running {
            false
        } else {
            self.flusher_running = true;
            true
        }
    }

    fn take_due(&mut self, now: Instant) -> (Vec<(String, PendingStickyBounds)>, Option<Duration>) {
        let mut due = Vec::new();
        let mut earliest_future: Option<Instant> = None;

        let due_keys: Vec<String> = self
            .pending
            .iter()
            .filter_map(|(k, v)| {
                if v.due_at <= now {
                    Some(k.clone())
                } else {
                    earliest_future = Some(match earliest_future {
                        Some(cur) => cur.min(v.due_at),
                        None => v.due_at,
                    });
                    None
                }
            })
            .collect();

        for key in due_keys {
            if let Some(entry) = self.pending.remove(&key) {
                due.push((key, entry));
            }
        }

        if let Some(next_at) = earliest_future {
            (due, Some(next_at.saturating_duration_since(now)))
        } else {
            self.flusher_running = false;
            (due, None)
        }
    }

    fn take_one(&mut self, sticky_id: &str) -> Option<PendingStickyBounds> {
        self.pending.remove(sticky_id)
    }

    fn take_all(&mut self) -> Vec<(String, PendingStickyBounds)> {
        self.flusher_running = false;
        self.pending.drain().collect()
    }
}

struct StickyBoundsSync {
    inner: Mutex<StickyBoundsDebouncer>,
    wake: Condvar,
}

fn bounds_sync() -> &'static StickyBoundsSync {
    static SYNC: OnceLock<StickyBoundsSync> = OnceLock::new();
    SYNC.get_or_init(|| StickyBoundsSync {
        inner: Mutex::new(StickyBoundsDebouncer::default()),
        wake: Condvar::new(),
    })
}

fn schedule_sticky_bounds_persist(
    app: &AppHandle,
    sticky_id: &str,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) {
    let should_spawn = match bounds_sync().inner.lock() {
        Ok(mut guard) => guard.record(sticky_id, x, y, width, height, Instant::now()),
        Err(_) => return,
    };
    bounds_sync().wake.notify_all();

    if should_spawn {
        let app_handle = app.clone();
        let spawn_res = std::thread::Builder::new()
            .name("zmemo-sticky-bounds-flush".to_string())
            .spawn(move || {
                loop {
                    let (due, next_wait) = {
                        let mut guard = match bounds_sync().inner.lock() {
                            Ok(g) => g,
                            Err(_) => return,
                        };
                        let (due, next_wait) = guard.take_due(Instant::now());
                        if due.is_empty() {
                            if let Some(wait) = next_wait {
                                let _ = bounds_sync().wake.wait_timeout(guard, wait);
                                continue;
                            }
                            return;
                        }
                        (due, next_wait)
                    };

                    if let Some(state) = app_handle.try_state::<AppState>() {
                        for (id, b) in due {
                            let _ = state
                                .repo
                                .update_sticky_bounds(&id, b.x, b.y, b.width, b.height);
                        }
                    }

                    if next_wait.is_none() {
                        return;
                    }
                }
            });
        if spawn_res.is_err() {
            if let Ok(mut guard) = bounds_sync().inner.lock() {
                guard.flusher_running = false;
            }
            flush_pending_sticky_bounds(app, sticky_id);
        }
    }
}

fn flush_pending_sticky_bounds(app: &AppHandle, sticky_id: &str) {
    let pending = bounds_sync()
        .inner
        .lock()
        .ok()
        .and_then(|mut guard| guard.take_one(sticky_id));
    bounds_sync().wake.notify_all();
    if let (Some(b), Some(state)) = (pending, app.try_state::<AppState>()) {
        let _ = state
            .repo
            .update_sticky_bounds(sticky_id, b.x, b.y, b.width, b.height);
    }
}

/// Immediately persist all pending debounced sticky bounds (called on app quit / exit so
/// moves or resizes within the final 500ms debounce window are never lost).
pub fn flush_all_pending_sticky_bounds(app: &AppHandle) {
    let all_pending = match bounds_sync().inner.lock() {
        Ok(mut guard) => guard.take_all(),
        Err(_) => return,
    };
    bounds_sync().wake.notify_all();
    if all_pending.is_empty() {
        return;
    }
    if let Some(state) = app.try_state::<AppState>() {
        for (sticky_id, b) in all_pending {
            let _ = state
                .repo
                .update_sticky_bounds(&sticky_id, b.x, b.y, b.width, b.height);
        }
    }
}

pub fn sticky_label(id: &str) -> String {
    format!("sticky-{id}")
}

fn clamp_sticky(sticky: &mut StickyWindowDto, monitors: &[MonitorRect]) -> bool {
    let (_, _, min_w, min_h) = sticky_size_spec(&sticky.target_type);
    let previous = (sticky.x, sticky.y, sticky.width, sticky.height);
    (sticky.x, sticky.y, sticky.width, sticky.height) = clamp_window_to_monitors(
        monitors,
        sticky.x,
        sticky.y,
        sticky.width,
        sticky.height,
        min_w,
        min_h,
    );
    previous != (sticky.x, sticky.y, sticky.width, sticky.height)
}

fn sticky_target_scale(sticky: &StickyWindowDto, monitors: &[MonitorRect]) -> Option<f64> {
    // Sample just inside the window so a shared edge belongs to the correct screen.
    find_preferred_monitor(monitors, Some((sticky.x + 0.5, sticky.y + 0.5)))
        .map(|idx| monitors[idx].scale_factor.max(0.5))
}

// Desktop coordinates are logical on macOS and physical on Windows. Stored sizes
// are always logical, even when moving a window between different DPI scales.
fn live_frame(win: &WebviewWindow) -> Option<(WindowRect, f64)> {
    let rect = read_current_window_rect(win)?;
    if rect.width <= 0.0 || rect.height <= 0.0 {
        return None;
    }
    #[cfg(target_os = "macos")]
    let scale = 1.0;
    #[cfg(not(target_os = "macos"))]
    let scale = win.scale_factor().ok()?.max(0.5);
    Some((rect, scale))
}

fn recover_live_sticky(
    sticky: &mut StickyWindowDto,
    monitors: &[MonitorRect],
    live: Option<(WindowRect, f64)>,
    apply: impl FnOnce(WindowRect) -> Result<(), String>,
) -> Result<(), String> {
    if monitors.is_empty() {
        return Ok(());
    }
    if let Some((rect, scale)) = live {
        sticky.x = rect.x;
        sticky.y = rect.y;
        sticky.width = rect.width / scale;
        sticky.height = rect.height / scale;
    }
    clamp_sticky(sticky, monitors);
    let scale = sticky_target_scale(sticky, monitors).unwrap_or(1.0);
    let target = WindowRect {
        x: sticky.x,
        y: sticky.y,
        width: sticky.width * scale,
        height: sticky.height * scale,
    };
    if let Some((rect, _)) = live {
        if (rect.x - target.x).abs() < 0.5
            && (rect.y - target.y).abs() < 0.5
            && (rect.width - target.width).abs() < 0.5
            && (rect.height - target.height).abs() < 0.5
        {
            return Ok(());
        }
    }
    apply(target)
}

fn reposition_sticky(
    win: &WebviewWindow,
    sticky: &mut StickyWindowDto,
    monitors: &[MonitorRect],
) -> Result<(), String> {
    recover_live_sticky(sticky, monitors, live_frame(win), |frame| {
        platform::set_window_frame_desktop(win, frame.x, frame.y, frame.width, frame.height, None)
    })
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
fn recover_open_stickies(app: &AppHandle) -> Result<(), String> {
    let Some(drawer) = app.get_webview_window(DRAWER_LABEL) else {
        return Ok(());
    };
    let monitors = collect_monitors(&drawer);
    if monitors.is_empty() {
        return Ok(());
    }
    for mut sticky in app.state::<AppState>().repo.list_open_sticky_windows()? {
        if is_sticky_hidden_by_app(&sticky.id) {
            continue;
        }
        let Some(win) = app.get_webview_window(&sticky_label(&sticky.id)) else {
            continue;
        };
        if win.is_minimized().unwrap_or(true) {
            continue;
        }
        // Move/resize events persist the corrected frame. Don't show or focus on hotplug.
        if let Err(err) = reposition_sticky(&win, &mut sticky, &monitors) {
            crate::diagnostics::record_log("WARN", "sticky", err);
        }
    }
    Ok(())
}

/// Display changes can arrive in bursts, before the OS finishes arranging windows.
/// Coalesce them and read all native frames on the UI thread once the layout settles.
#[cfg(any(target_os = "macos", target_os = "windows"))]
pub fn schedule_display_recovery(app: &AppHandle) {
    use std::sync::atomic::{AtomicBool, Ordering};
    static PENDING: AtomicBool = AtomicBool::new(false);
    if PENDING.swap(true, Ordering::Relaxed) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(350));
        PENDING.store(false, Ordering::Relaxed);
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            crate::window::drawer::recover_drawer_after_display_change(&handle);
            if let Err(err) = recover_open_stickies(&handle) {
                crate::diagnostics::record_log("WARN", "sticky", err);
            }
            crate::window::pet::notify_display_changed();
        });
    });
}

pub fn open_sticky_window(
    app: &AppHandle,
    input: OpenStickyWindowInput,
) -> Result<StickyWindowDto, String> {
    let target_type = input.target_type.trim().to_lowercase();
    if !is_valid_sticky_target_type(&target_type) {
        return Err(format!(
            "invalid sticky targetType '{}': expected 'note', 'group', 'list', or 'compose'",
            input.target_type
        ));
    }
    let target_id = input.target_id.trim().to_string();
    if target_id.is_empty() {
        return Err("sticky targetId cannot be empty".to_string());
    }

    let requested_skin = input
        .skin_id
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    if let Some(ref sid) = requested_skin {
        if !is_valid_skin_id(sid) {
            return Err(format!("invalid skinId: {sid}"));
        }
    }

    let _open_guard = OPEN_STICKY_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());

    let (default_w, default_h, _, _) = sticky_size_spec(&target_type);
    let state = app.state::<AppState>();

    let drawer_win = app.get_webview_window(DRAWER_LABEL);
    let monitors = drawer_win
        .as_ref()
        .map(collect_monitors)
        .unwrap_or_default();
    let drawer_rect = drawer_win.as_ref().and_then(read_current_window_rect);

    ensure_legacy_sticky_coords_migrated(app, &monitors);

    // Reuse existing record for the same (targetType, targetId)
    if let Some(mut existing) = state.repo.find_sticky_by_target(&target_type, &target_id)? {
        let label = sticky_label(&existing.id);
        let previous = existing.clone();

        if let Some(ref sid) = requested_skin {
            existing.skin_id = Some(sid.clone());
        }
        let was_click_through = existing.click_through;
        existing.click_through = false;
        if is_sticky_closing(&label) {
            if wait_for_closing_sticky_with(
                STICKY_CLOSE_WAIT_TIMEOUT,
                STICKY_CLOSE_POLL_INTERVAL,
                || is_sticky_closing(&label),
                || app.get_webview_window(&label).is_some(),
            )
            .is_err()
            {
                return Err(format!(
                    "sticky window '{label}' is still closing, please retry shortly"
                ));
            }
            clear_sticky_closing(&label);
        }
        let window = app.get_webview_window(&label);
        let was_hidden_by_app = is_sticky_hidden_by_app(&existing.id);
        let has_bound_app = existing
            .bound_app_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .is_some();
        if let Some(win) = &window {
            if was_click_through {
                super::sticky_input::set_click_through(win, false, existing.always_on_top)?;
                platform::set_tool_window_always_on_top(win, existing.always_on_top);
            }
            let show_res: Result<(), String> = (|| {
                win.unminimize().map_err(|e| e.to_string())?;
                reposition_sticky(win, &mut existing, &monitors)?;
                #[cfg(target_os = "windows")]
                {
                    platform::show_tool_window_no_activate(win);
                }
                #[cfg(not(target_os = "windows"))]
                {
                    win.show().map_err(|e| e.to_string())?;
                }
                win.set_focus().map_err(|e| e.to_string())?;
                Ok(())
            })();
            if let Err(err) = show_res {
                if was_click_through {
                    let _ = super::sticky_input::set_click_through(win, true, true);
                    platform::set_tool_window_always_on_top(win, true);
                }
                return Err(err);
            }
            if was_hidden_by_app || has_bound_app {
                mark_sticky_force_shown(&existing.id);
                let _ = clear_sticky_hidden_by_app(&existing.id);
                let _ = app.emit(
                    EVENT_STICKY_SLEEP,
                    StickySleepPayload {
                        label: label.clone(),
                        sleeping: false,
                    },
                );
            }
        } else {
            clamp_sticky(&mut existing, &monitors);
            if was_hidden_by_app || has_bound_app {
                mark_sticky_force_shown(&existing.id);
                let _ = clear_sticky_hidden_by_app(&existing.id);
            }
        }
        existing.is_open = true;
        let persisted = match state.repo.upsert_sticky_window(&existing) {
            Ok(persisted) => persisted,
            Err(err) => {
                if let Some(win) = &window {
                    if was_click_through {
                        let _ = super::sticky_input::set_click_through(win, true, true);
                        platform::set_tool_window_always_on_top(win, true);
                    }
                }
                return Err(err);
            }
        };

        if window.is_none() {
            if let Err(err) = spawn_sticky_webview(app, &persisted) {
                let _ = state.repo.upsert_sticky_window(&previous);
                platform::tray::refresh_tray_click_through_state(app);
                return Err(err);
            }
        }
        sync_app_binding_observer(app);
        crate::window::pet::sync_inwindow_pet_host(app, "sync");
        platform::tray::refresh_tray_click_through_state(app);
        let _ = app.emit(
            EVENT_NOTES_CHANGED,
            NotesChangedPayload {
                reason: if was_click_through {
                    "sticky-click-through-updated".to_string()
                } else {
                    "sticky-windows-changed".to_string()
                },
            },
        );
        return Ok(persisted);
    }

    let open_count = state
        .repo
        .list_open_sticky_windows()
        .map(|list| list.len())
        .unwrap_or(0);
    let (x, y) = compute_sticky_initial_position_near_drawer(
        &monitors,
        drawer_rect,
        default_w,
        default_h,
        open_count,
    );

    let dto = StickyWindowDto {
        id: Ulid::new().to_string(),
        target_type,
        target_id,
        skin_id: requested_skin,
        x,
        y,
        width: default_w,
        height: default_h,
        always_on_top: true,
        click_through: false,
        is_open: true,
        bound_app_id: None,
        bound_app_name: None,
    };

    let persisted = state.repo.upsert_sticky_window(&dto)?;
    if let Err(err) = spawn_sticky_webview(app, &persisted) {
        let _ = state.repo.set_sticky_open(&persisted.id, false);
        platform::tray::refresh_tray_click_through_state(app);
        return Err(err);
    }
    crate::window::pet::sync_inwindow_pet_host(app, "sync");
    platform::tray::refresh_tray_click_through_state(app);
    let _ = app.emit(
        EVENT_NOTES_CHANGED,
        NotesChangedPayload {
            reason: "sticky-windows-changed".to_string(),
        },
    );
    Ok(persisted)
}

pub fn restore_open_stickies(app: &AppHandle) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let monitors = app
        .get_webview_window(DRAWER_LABEL)
        .map(|w| collect_monitors(&w))
        .unwrap_or_default();

    // Must run BEFORE reading/restoring any sticky records on non-macOS upgrades.
    ensure_legacy_sticky_coords_migrated(app, &monitors);

    let Ok(open_stickies) = state.repo.list_open_sticky_windows() else {
        return;
    };

    let mut has_any_bound = false;
    for mut sticky in open_stickies {
        if sticky
            .bound_app_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .is_some()
        {
            has_any_bound = true;
        }
        let label = sticky_label(&sticky.id);
        if app.get_webview_window(&label).is_none() {
            if clamp_sticky(&mut sticky, &monitors) {
                let _ = state.repo.update_sticky_bounds(
                    &sticky.id,
                    sticky.x,
                    sticky.y,
                    sticky.width,
                    sticky.height,
                );
            }

            if let Err(err) = spawn_sticky_webview(app, &sticky) {
                crate::diagnostics::record_log(
                    "WARN",
                    "sticky",
                    format!("failed to restore sticky '{}': {err}", sticky.id),
                );
                eprintln!("[ZMemo] failed to restore sticky '{}': {err}", sticky.id);
                let _ = state.repo.set_sticky_open(&sticky.id, false);
            }
        }
    }
    sync_app_binding_observer(app);
    if has_any_bound {
        if let Some(active_app_id) = platform::active_app::current_external_app_id() {
            on_foreground_app_changed(app, &active_app_id);
        }
    }
    crate::window::pet::sync_inwindow_pet_host(app, "sync");
    platform::tray::refresh_tray_click_through_state(app);
}

pub fn close_sticky_window(app: &AppHandle, id: &str) -> Result<(), String> {
    flush_pending_sticky_bounds(app, id);
    clear_sticky_app_binding_runtime_state(id);
    let state = app.state::<AppState>();
    state.repo.set_sticky_open(id, false)?;

    let label = sticky_label(id);
    if let Some(win) = app.get_webview_window(&label) {
        platform::clear_sticky_click_through_state_for_window(&win);
        mark_sticky_closing(&label);
        if win.destroy().is_err() && win.close().is_err() {
            clear_sticky_closing(&label);
        }
    } else {
        clear_sticky_closing(&label);
    }
    sync_app_binding_observer(app);
    crate::window::pet::notify_zmemo_window_changed();
    crate::window::pet::sync_inwindow_pet_host(app, "evacuate");
    platform::tray::refresh_tray_click_through_state(app);
    let _ = app.emit(
        EVENT_NOTES_CHANGED,
        NotesChangedPayload {
            reason: "sticky-windows-changed".to_string(),
        },
    );
    Ok(())
}

pub fn set_sticky_skin(
    app: &AppHandle,
    id: &str,
    skin_id: Option<String>,
) -> Result<StickyWindowDto, String> {
    let state = app.state::<AppState>();
    let updated = state.repo.set_sticky_skin(id, skin_id)?;

    let label = sticky_label(id);
    if updated.target_type != "compose" {
        if let Some(win) = app.get_webview_window(&label) {
            let effective_skin = updated
                .skin_id
                .clone()
                .or_else(|| state.repo.get_settings().ok().map(|s| s.skin_id))
                .unwrap_or_else(|| "auto".to_string());
            platform::apply_skin_vibrancy(&win, Some(&effective_skin));
        }
    }

    let _ = app.emit(
        EVENT_NOTES_CHANGED,
        NotesChangedPayload {
            reason: "sticky-skin-updated".to_string(),
        },
    );
    Ok(updated)
}

pub fn set_sticky_always_on_top(
    app: &AppHandle,
    id: &str,
    always_on_top: bool,
) -> Result<StickyWindowDto, String> {
    let state = app.state::<AppState>();
    let updated = state.repo.set_sticky_always_on_top(id, always_on_top)?;

    let label = sticky_label(id);
    if let Some(win) = app.get_webview_window(&label) {
        platform::set_tool_window_always_on_top(&win, always_on_top);
    }

    Ok(updated)
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum StickyClickThroughNativeOutcome {
    Applied,
    WindowMissing,
    Failed(String),
}

#[derive(Debug, Default, PartialEq, Eq)]
struct BatchClickThroughSummary {
    sticky_succeeded: usize,
    pet_succeeded: bool,
    failures: Vec<String>,
}

impl BatchClickThroughSummary {
    fn total_succeeded(&self) -> usize {
        self.sticky_succeeded + usize::from(self.pet_succeeded)
    }
}

fn format_batch_click_through_error(
    action: &str,
    succeeded: usize,
    failures: &[String],
) -> String {
    let details = failures.join("; ");
    if succeeded > 0 {
        format!(
            "{action}部分失败（已更新 {succeeded} 项，失败 {} 项）：{details}",
            failures.len()
        )
    } else {
        format!("{action}失败（{} 项）：{details}", failures.len())
    }
}

fn apply_sticky_click_through_native(
    app: &AppHandle,
    sticky: &StickyWindowDto,
    enabled: bool,
    target_always_on_top: bool,
) -> StickyClickThroughNativeOutcome {
    let label = sticky_label(&sticky.id);
    let Some(win) = app.get_webview_window(&label) else {
        return StickyClickThroughNativeOutcome::WindowMissing;
    };
    match super::sticky_input::set_click_through(&win, enabled, target_always_on_top) {
        Ok(()) => {
            platform::set_tool_window_always_on_top(&win, target_always_on_top);
            StickyClickThroughNativeOutcome::Applied
        }
        Err(err) => StickyClickThroughNativeOutcome::Failed(err),
    }
}

fn apply_batch_click_through_with<FSticky, FPet>(
    repo: &crate::db::NoteRepository,
    stickies: &[StickyWindowDto],
    target_click_through: bool,
    include_pet: bool,
    mut apply_sticky_native: FSticky,
    mut apply_pet: FPet,
) -> BatchClickThroughSummary
where
    FSticky: FnMut(&StickyWindowDto, bool, bool) -> StickyClickThroughNativeOutcome,
    FPet: FnMut() -> Result<(), String>,
{
    let mut summary = BatchClickThroughSummary::default();

    for sticky in stickies {
        let target_always_on_top = if target_click_through {
            true
        } else {
            sticky.always_on_top
        };
        match apply_sticky_native(sticky, target_click_through, target_always_on_top) {
            StickyClickThroughNativeOutcome::Applied => {
                match repo.set_sticky_click_through(&sticky.id, target_click_through) {
                    Ok(_) => {
                        summary.sticky_succeeded += 1;
                    }
                    Err(db_err) => {
                        let _ = apply_sticky_native(
                            sticky,
                            sticky.click_through,
                            sticky.always_on_top,
                        );
                        summary.failures.push(format!(
                            "sticky '{}' persist failed: {db_err}",
                            sticky.id
                        ));
                    }
                }
            }
            StickyClickThroughNativeOutcome::WindowMissing => {
                summary
                    .failures
                    .push(format!("sticky '{}' window is not open", sticky.id));
            }
            StickyClickThroughNativeOutcome::Failed(err) => {
                summary.failures.push(format!("sticky '{}': {err}", sticky.id));
            }
        }
    }

    if include_pet {
        match apply_pet() {
            Ok(()) => {
                summary.pet_succeeded = true;
            }
            Err(err) => {
                summary.failures.push(format!("desktop-pet: {err}"));
            }
        }
    }

    summary
}

pub fn set_sticky_click_through(
    app: &AppHandle,
    id: &str,
    click_through: bool,
) -> Result<StickyWindowDto, String> {
    let state = app.state::<AppState>();
    let previous = state
        .repo
        .get_sticky_window(id)?
        .ok_or_else(|| format!("sticky window not found: {id}"))?;
    let target_always_on_top = if click_through {
        true
    } else {
        previous.always_on_top
    };

    match apply_sticky_click_through_native(app, &previous, click_through, target_always_on_top) {
        StickyClickThroughNativeOutcome::Applied => {}
        StickyClickThroughNativeOutcome::WindowMissing => {
            return Err(format!("sticky window '{id}' is not open"));
        }
        StickyClickThroughNativeOutcome::Failed(err) => {
            return Err(err);
        }
    }

    let updated = match state.repo.set_sticky_click_through(id, click_through) {
        Ok(updated) => updated,
        Err(db_err) => {
            let _ = apply_sticky_click_through_native(
                app,
                &previous,
                previous.click_through,
                previous.always_on_top,
            );
            return Err(db_err);
        }
    };

    if click_through {
        crate::window::pet::sync_inwindow_pet_host(app, "evacuate");
    } else {
        crate::window::pet::sync_inwindow_pet_host(app, "sync");
    }
    platform::tray::refresh_tray_click_through_state(app);
    let _ = app.emit(
        EVENT_NOTES_CHANGED,
        NotesChangedPayload {
            reason: "sticky-click-through-updated".to_string(),
        },
    );
    Ok(updated)
}

/// Restore all currently click-through desktop stickies and (if in ghost mode) the desktop pet
/// back to interactive mode. Updates SQLite only for windows whose native restore succeeded so
/// failed items remain retryable from the tray/shortcut, and returns `Err` on any failure.
pub fn restore_all_click_through_windows(app: &AppHandle) -> Result<usize, String> {
    let state = app.state::<AppState>();
    let open_before = state.repo.list_open_sticky_windows()?;
    let ct_stickies: Vec<StickyWindowDto> = open_before
        .into_iter()
        .filter(|s| s.click_through)
        .collect();

    let pet_is_ghost = state
        .repo
        .get_settings()
        .map(|cfg| {
            cfg.pet_mode == "desktop"
                && cfg.pet_id != "none"
                && cfg.pet_focus_mode.eq_ignore_ascii_case("ghost")
        })
        .unwrap_or(false);

    let summary = apply_batch_click_through_with(
        &state.repo,
        &ct_stickies,
        false,
        pet_is_ghost,
        |sticky, enabled, topmost| {
            apply_sticky_click_through_native(app, sticky, enabled, topmost)
        },
        || crate::window::pet::pet_set_focus_mode(app, "normal").map(|_| ()),
    );

    if summary.sticky_succeeded > 0 {
        crate::window::pet::sync_inwindow_pet_host(app, "sync");
    }
    platform::tray::refresh_tray_click_through_state(app);
    let restored_count = summary.total_succeeded();
    if restored_count > 0 {
        let _ = app.emit(
            EVENT_NOTES_CHANGED,
            NotesChangedPayload {
                reason: "sticky-click-through-updated".to_string(),
            },
        );
    }

    if !summary.failures.is_empty() {
        let err_msg =
            format_batch_click_through_error("恢复穿透", restored_count, &summary.failures);
        crate::diagnostics::record_log("WARN", "sticky", &err_msg);
        return Err(err_msg);
    }

    Ok(restored_count)
}

/// Unified global shortcut handler:
/// - If any open sticky is click-through OR desktop pet is in `ghost` mode -> restore ALL.
/// - Otherwise -> enable always-on-top click-through on ALL open stickies and switch active desktop pet to `ghost`.
/// Returns `Ok(true)` when switched into click-through mode, `Ok(false)` when restored or nothing to toggle,
/// and `Err` when any native/DB/pet operation fails (while keeping DB consistent with actual successes).
pub fn toggle_all_click_through_windows(app: &AppHandle) -> Result<bool, String> {
    let state = app.state::<AppState>();
    let open_stickies = state.repo.list_open_sticky_windows()?;
    let any_sticky_ct = open_stickies.iter().any(|s| s.click_through);
    let settings = state.repo.get_settings()?;
    let desktop_pet_present = settings.pet_mode == "desktop" && settings.pet_id != "none";
    let pet_is_ghost = desktop_pet_present && settings.pet_focus_mode.eq_ignore_ascii_case("ghost");
    let pet_can_ghost =
        desktop_pet_present && !settings.pet_focus_mode.eq_ignore_ascii_case("hidden");

    if any_sticky_ct || pet_is_ghost {
        let _ = restore_all_click_through_windows(app)?;
        return Ok(false);
    }

    // Do not disturb or surface app-bound stickies currently hidden because another app is active.
    let visible_open_stickies: Vec<StickyWindowDto> = open_stickies
        .into_iter()
        .filter(|s| !is_sticky_hidden_by_app(&s.id))
        .collect();

    if visible_open_stickies.is_empty() && !pet_can_ghost {
        return Ok(false);
    }

    let summary = apply_batch_click_through_with(
        &state.repo,
        &visible_open_stickies,
        true,
        pet_can_ghost,
        |sticky, enabled, topmost| {
            apply_sticky_click_through_native(app, sticky, enabled, topmost)
        },
        || crate::window::pet::pet_set_focus_mode(app, "ghost").map(|_| ()),
    );

    if summary.sticky_succeeded > 0 {
        crate::window::pet::sync_inwindow_pet_host(app, "evacuate");
    }
    platform::tray::refresh_tray_click_through_state(app);
    let enabled_count = summary.total_succeeded();
    if enabled_count > 0 {
        let _ = app.emit(
            EVENT_NOTES_CHANGED,
            NotesChangedPayload {
                reason: "sticky-click-through-updated".to_string(),
            },
        );
    }

    if !summary.failures.is_empty() {
        let err_msg =
            format_batch_click_through_error("开启穿透", enabled_count, &summary.failures);
        crate::diagnostics::record_log("WARN", "sticky", &err_msg);
        return Err(err_msg);
    }

    Ok(true)
}

fn spawn_sticky_webview(app: &AppHandle, dto: &StickyWindowDto) -> Result<WebviewWindow, String> {
    let label = sticky_label(&dto.id);
    let url = WebviewUrl::App(format!("sticky.html?id={}", dto.id).into());
    let (_, _, min_w, min_h) = sticky_size_spec(&dto.target_type);
    let init_w = dto.width.max(min_w);
    let init_h = dto.height.max(min_h);

    let is_compose = dto.target_type == "compose";
    let mut builder = WebviewWindowBuilder::new(app, &label, url)
        .title("ZMemo Sticky")
        .inner_size(init_w, init_h)
        .min_inner_size(min_w, min_h)
        .transparent(true)
        .decorations(false)
        .always_on_top(dto.always_on_top)
        .resizable(true)
        .skip_taskbar(true)
        .accept_first_mouse(true);
    #[cfg(target_os = "macos")]
    {
        builder = builder.position(dto.x, dto.y);
    }
    #[cfg(not(target_os = "macos"))]
    {
        // Hide until exact virtual-desktop physical bounds are applied below so mixed-DPI
        // monitors never flash at wrong primary-DPI coordinates.
        builder = builder.visible(false);
    }
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    {
        // CSS renders crisp lightweight shadows; on macOS this eliminates WindowServer
        // alpha-shadow rasterization and on Windows it eliminates tao's MARKER_UNDECORATED_SHADOW
        // non-client inset (fixing the 16x9px reopen shrink loop and DWM shadow artifacts).
        builder = builder.shadow(false);
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    if is_compose {
        builder = builder.shadow(false);
    }
    let win = builder
        .build()
        .map_err(|e| format!("failed to spawn sticky window '{label}': {e}"))?;

    #[cfg(not(target_os = "macos"))]
    {
        let monitors = app
            .get_webview_window(DRAWER_LABEL)
            .map(|w| collect_monitors(&w))
            .unwrap_or_else(|| collect_monitors(&win));
        let target_scale = sticky_target_scale(dto, &monitors)
            .unwrap_or_else(|| win.scale_factor().unwrap_or(1.0).max(0.5));
        let _ = platform::set_window_frame_desktop(
            &win,
            dto.x,
            dto.y,
            init_w * target_scale,
            init_h * target_scale,
            None,
        );
    }

    if is_compose {
        // Keep the top 48px perch genuinely transparent so peeking pets (up to xlarge/xiaoman) float above the capsule unclipped
        platform::configure_transparent_floating_window(&win, dto.always_on_top);
    } else {
        let effective_skin = dto
            .skin_id
            .clone()
            .or_else(|| {
                app.try_state::<AppState>()
                    .and_then(|s| s.repo.get_settings().ok().map(|cfg| cfg.skin_id))
            })
            .unwrap_or_else(|| "auto".to_string());
        platform::apply_window_effects(&win, dto.always_on_top, true, &effective_skin);
    }

    if let Some(state) = app.try_state::<AppState>() {
        if let Ok(settings) = state.repo.get_settings() {
            let _ = win.set_content_protected(settings.content_protected);
        }
    }

    #[cfg(target_os = "windows")]
    {
        platform::show_tool_window_no_activate(&win);
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = win.show();
    }

    if dto.click_through {
        match super::sticky_input::set_click_through(&win, true, true) {
            Ok(()) => {
                platform::set_tool_window_always_on_top(&win, true);
            }
            Err(err) => {
                crate::diagnostics::record_log(
                    "WARN",
                    "sticky",
                    format!(
                        "failed to restore click-through on sticky '{}', keeping interactive: {err}",
                        dto.id
                    ),
                );
                if let Some(state) = app.try_state::<AppState>() {
                    let _ = state.repo.set_sticky_click_through(&dto.id, false);
                }
            }
        }
    }

    let app_handle = app.clone();
    let sticky_id = dto.id.clone();
    let label_clone = label.clone();
    let win_for_events = win.clone();

    win.on_window_event(move |event| match event {
        WindowEvent::Moved(_) | WindowEvent::Resized(_) => {
            persist_window_bounds(&app_handle, &win_for_events, &sticky_id, min_w, min_h);
            crate::window::pet::notify_zmemo_window_moved();
        }
        WindowEvent::ScaleFactorChanged {
            scale_factor,
            new_inner_size,
            ..
        } => {
            super::sticky_input::reapply_for_scale_change(&win_for_events, *scale_factor);
            persist_window_bounds_for_scale_change(
                &app_handle,
                &win_for_events,
                &sticky_id,
                min_w,
                min_h,
                *scale_factor,
                new_inner_size.width,
                new_inner_size.height,
            );
            crate::window::pet::notify_zmemo_window_moved();
        }
        WindowEvent::Focused(focused) => {
            let _ = app_handle.emit(
                EVENT_STICKY_SLEEP,
                StickySleepPayload {
                    label: label_clone.clone(),
                    sleeping: !*focused,
                },
            );
            crate::window::pet::notify_zmemo_window_changed();
        }
        WindowEvent::CloseRequested { .. } => {
            flush_pending_sticky_bounds(&app_handle, &sticky_id);
        }
        WindowEvent::Destroyed => {
            flush_pending_sticky_bounds(&app_handle, &sticky_id);
            clear_sticky_app_binding_runtime_state(&sticky_id);
            platform::clear_sticky_click_through_state_for_window(&win_for_events);
            #[cfg(any(target_os = "macos", target_os = "windows"))]
            super::sticky_input::remove(&label_clone);
            super::sticky_input::forget_perch(&label_clone);
            if let Some(state) = app_handle.try_state::<AppState>() {
                let _ = state.repo.set_sticky_open(&sticky_id, false);
            }
            clear_sticky_closing(&label_clone);
            sync_app_binding_observer(&app_handle);
            crate::window::pet::notify_zmemo_window_changed();
            crate::window::pet::sync_inwindow_pet_host(&app_handle, "evacuate");
            platform::tray::refresh_tray_click_through_state(&app_handle);
            let _ = app_handle.emit(
                EVENT_NOTES_CHANGED,
                NotesChangedPayload {
                    reason: "sticky-windows-changed".to_string(),
                },
            );
        }
        _ => {}
    });

    Ok(win)
}

fn compute_scale_change_logical_size(
    new_inner_width: u32,
    new_inner_height: u32,
    scale_factor: f64,
    min_w: f64,
    min_h: f64,
) -> Option<(f64, f64)> {
    if new_inner_width == 0
        || new_inner_height == 0
        || !scale_factor.is_finite()
        || scale_factor <= 0.0
    {
        return None;
    }
    let scale = scale_factor.max(0.5);
    Some((
        (new_inner_width as f64 / scale).max(min_w),
        (new_inner_height as f64 / scale).max(min_h),
    ))
}

#[allow(clippy::too_many_arguments)]
fn persist_window_bounds_for_scale_change(
    app: &AppHandle,
    win: &WebviewWindow,
    sticky_id: &str,
    min_w: f64,
    min_h: f64,
    scale_factor: f64,
    new_inner_width: u32,
    new_inner_height: u32,
) {
    if win.is_minimized().unwrap_or(false) {
        return;
    }
    let Some((logical_w, logical_h)) = compute_scale_change_logical_size(
        new_inner_width,
        new_inner_height,
        scale_factor,
        min_w,
        min_h,
    ) else {
        return;
    };

    #[cfg(target_os = "macos")]
    let (saved_x, saved_y) = if let Some((x, y, _, _)) = platform::read_window_frame_logical(win) {
        (x, y)
    } else {
        let scale = scale_factor.max(0.5);
        let Ok(pos) = win.outer_position() else {
            return;
        };
        (pos.x as f64 / scale, pos.y as f64 / scale)
    };

    #[cfg(not(target_os = "macos"))]
    let (saved_x, saved_y) = {
        let Ok(pos) = win.outer_position() else {
            return;
        };
        (pos.x as f64, pos.y as f64)
    };

    schedule_sticky_bounds_persist(app, sticky_id, saved_x, saved_y, logical_w, logical_h);
}

fn persist_window_bounds(
    app: &AppHandle,
    win: &WebviewWindow,
    sticky_id: &str,
    min_w: f64,
    min_h: f64,
) {
    if win.is_minimized().unwrap_or(false) {
        return;
    }

    #[cfg(target_os = "macos")]
    let (saved_x, saved_y, logical_w, logical_h) =
        if let Some((x, y, w, h)) = platform::read_window_frame_logical(win) {
            (x, y, w.max(min_w), h.max(min_h))
        } else {
            let scale = win.scale_factor().unwrap_or(1.0).max(0.5);
            let Ok(pos) = win.outer_position() else {
                return;
            };
            let Ok(size) = win.inner_size() else {
                return;
            };
            if size.width == 0 || size.height == 0 {
                return;
            }
            (
                pos.x as f64 / scale,
                pos.y as f64 / scale,
                (size.width as f64 / scale).max(min_w),
                (size.height as f64 / scale).max(min_h),
            )
        };

    #[cfg(not(target_os = "macos"))]
    let (saved_x, saved_y, logical_w, logical_h) = {
        let scale = win.scale_factor().unwrap_or(1.0).max(0.5);
        let Ok(pos) = win.outer_position() else {
            return;
        };
        let Ok(size) = win.inner_size() else {
            return;
        };
        if size.width == 0 || size.height == 0 {
            return;
        }
        // Store `(x, y)` in unified virtual-desktop physical coordinates matching `MonitorRect`,
        // while keeping `(width, height)` in logical CSS pixels.
        (
            pos.x as f64,
            pos.y as f64,
            (size.width as f64 / scale).max(min_w),
            (size.height as f64 / scale).max(min_h),
        )
    };

    schedule_sticky_bounds_persist(app, sticky_id, saved_x, saved_y, logical_w, logical_h);
}

pub fn sync_app_binding_observer(app: &AppHandle) {
    let enabled = app
        .try_state::<AppState>()
        .and_then(|s| s.repo.has_any_open_bound_sticky().ok())
        .unwrap_or(false);
    platform::active_app::sync_observer(app, enabled);
}

/// Event-driven visibility reconciliation triggered by OS foreground application changes.
/// Never modifies SQLite `is_open`, never destroys WebViews, and never steals keyboard focus.
pub fn on_foreground_app_changed(app: &AppHandle, active_app_id: &str) {
    let active_trimmed = active_app_id.trim();
    if active_trimmed.is_empty() {
        return;
    }

    // Switching to another external application ends any temporary manual force-show override.
    clear_all_force_shown_stickies();

    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let Ok(open_stickies) = state.repo.list_open_sticky_windows() else {
        return;
    };

    let mut any_changed = false;
    for sticky in open_stickies {
        let is_hidden = is_sticky_hidden_by_app(&sticky.id);
        let has_bound = sticky
            .bound_app_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .is_some();
        if !has_bound && !is_hidden {
            continue;
        }

        let is_forced = is_sticky_force_shown(&sticky.id);
        let action = decide_app_bound_sticky_visibility(
            sticky.bound_app_id.as_deref(),
            Some(active_trimmed),
            is_hidden,
            is_forced,
        );

        let label = sticky_label(&sticky.id);
        match action {
            AppBoundStickyAction::Hide => {
                if let Some(win) = app.get_webview_window(&label) {
                    if platform::hide_tool_window(&win).is_ok() {
                        mark_sticky_hidden_by_app(&sticky.id);
                        let _ = app.emit(
                            EVENT_STICKY_SLEEP,
                            StickySleepPayload {
                                label,
                                sleeping: true,
                            },
                        );
                        any_changed = true;
                    }
                }
            }
            AppBoundStickyAction::Show => {
                if let Some(win) = app.get_webview_window(&label) {
                    platform::show_tool_window_no_activate(&win);
                    let _ = clear_sticky_hidden_by_app(&sticky.id);
                    let _ = app.emit(
                        EVENT_STICKY_SLEEP,
                        StickySleepPayload {
                            label,
                            sleeping: false,
                        },
                    );
                    any_changed = true;
                } else {
                    let _ = clear_sticky_hidden_by_app(&sticky.id);
                }
            }
            AppBoundStickyAction::Keep => {}
        }
    }

    if any_changed {
        crate::window::pet::notify_zmemo_window_changed();
    }
}

pub fn set_sticky_bound_app(
    app: &AppHandle,
    id: &str,
    bound_app_id: Option<String>,
    bound_app_name: Option<String>,
) -> Result<StickyWindowDto, String> {
    let state = app.state::<AppState>();
    let updated = state
        .repo
        .set_sticky_bound_app(id, bound_app_id, bound_app_name)?;

    let label = sticky_label(id);
    if updated.bound_app_id.is_none() {
        let was_hidden = clear_sticky_hidden_by_app(id);
        clear_sticky_force_shown(id);
        if let Some(win) = app.get_webview_window(&label) {
            if was_hidden || !win.is_visible().unwrap_or(true) {
                platform::show_tool_window_no_activate(&win);
                let _ = app.emit(
                    EVENT_STICKY_SLEEP,
                    StickySleepPayload {
                        label,
                        sleeping: false,
                    },
                );
                crate::window::pet::notify_zmemo_window_changed();
            }
        }
    } else {
        // Keep the sticky visible right after binding so the user sees confirmation until
        // they next switch to another external application.
        mark_sticky_force_shown(id);
        let was_hidden = clear_sticky_hidden_by_app(id);
        if was_hidden {
            if let Some(win) = app.get_webview_window(&label) {
                platform::show_tool_window_no_activate(&win);
                let _ = app.emit(
                    EVENT_STICKY_SLEEP,
                    StickySleepPayload {
                        label,
                        sleeping: false,
                    },
                );
                crate::window::pet::notify_zmemo_window_changed();
            }
        }
    }

    sync_app_binding_observer(app);
    let _ = app.emit(
        EVENT_NOTES_CHANGED,
        NotesChangedPayload {
            reason: "sticky-bound-app-updated".to_string(),
        },
    );
    Ok(updated)
}

pub fn force_show_sticky_window(app: &AppHandle, id: &str) -> Result<StickyWindowDto, String> {
    let state = app.state::<AppState>();
    let existing = state
        .repo
        .get_sticky_window(id)?
        .ok_or_else(|| format!("sticky window not found: {id}"))?;

    mark_sticky_force_shown(id);
    let was_hidden = clear_sticky_hidden_by_app(id);

    let label = sticky_label(id);
    if let Some(win) = app.get_webview_window(&label) {
        let _ = win.unminimize();
        platform::show_tool_window_no_activate(&win);
        let _ = win.set_focus();
        let _ = app.emit(
            EVENT_STICKY_SLEEP,
            StickySleepPayload {
                label,
                sleeping: false,
            },
        );
        if was_hidden {
            crate::window::pet::notify_zmemo_window_changed();
        }
    }
    Ok(existing)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sticky(kind: &str) -> StickyWindowDto {
        let (width, height, _, _) = sticky_size_spec(kind);
        StickyWindowDto {
            id: "test".into(),
            target_type: kind.into(),
            target_id: "quick".into(),
            skin_id: None,
            x: 0.0,
            y: 30.0,
            width,
            height,
            always_on_top: true,
            click_through: false,
            is_open: true,
            bound_app_id: None,
            bound_app_name: None,
        }
    }

    #[test]
    fn repin_moves_the_live_window_even_when_saved_bounds_already_look_correct() {
        let mut screen = MonitorRect::simple(0.0, 0.0, 2560.0, 1440.0, true);
        screen.work_y = 30.0;
        screen.work_height -= 30.0;
        for kind in ["compose", "note", "list", "group"] {
            let mut saved = sticky(kind);
            let mut live = WindowRect {
                x: -798.0,
                y: -247.0,
                width: saved.width,
                height: saved.height,
            };
            recover_live_sticky(&mut saved, &[screen], Some((live, 1.0)), |frame| {
                live = frame;
                Ok(())
            })
            .unwrap();
            assert_eq!((live.x, live.y), (0.0, 30.0), "{kind}");
            assert_eq!((saved.x, saved.y), (live.x, live.y));
            recover_live_sticky(&mut saved, &[screen], Some((live, 1.0)), |_| {
                panic!("already visible")
            })
            .unwrap();
        }
    }

    #[test]
    fn unplug_keeps_valid_negative_positions_until_the_screen_disappears() {
        let left = MonitorRect::simple(-1920.0, 0.0, 1920.0, 1080.0, false);
        let mut primary = MonitorRect::simple(0.0, 0.0, 2560.0, 1440.0, true);
        primary.scale_factor = 1.5;
        let mut saved = sticky("compose");
        let live = WindowRect {
            x: -798.0,
            y: 350.0,
            width: 400.0,
            height: 150.0,
        };
        for screens in [&[left, primary][..], &[]] {
            recover_live_sticky(&mut saved, screens, Some((live, 1.0)), |_| {
                panic!("don't move a visible window or act on an empty display list")
            })
            .unwrap();
        }
        assert_eq!((saved.x, saved.y), (live.x, live.y));
        let mut moved = None;
        recover_live_sticky(&mut saved, &[primary], Some((live, 1.0)), |frame| {
            moved = Some(frame);
            Ok(())
        })
        .unwrap();
        assert_eq!(
            moved,
            Some(WindowRect {
                x: 0.0,
                y: 350.0,
                width: 600.0,
                height: 225.0
            })
        );
        assert_eq!((saved.width, saved.height), (400.0, 150.0));
    }

    #[test]
    fn visible_window_at_mixed_dpi_seam_stays_on_its_screen() {
        let left = MonitorRect::simple(-1920.0, 0.0, 1920.0, 1080.0, false);
        let mut right = MonitorRect::simple(0.0, 0.0, 3840.0, 2160.0, true);
        right.scale_factor = 2.0;
        let mut saved = sticky("list");
        let live = WindowRect {
            x: -300.0,
            y: 220.0,
            width: 300.0,
            height: 380.0,
        };
        recover_live_sticky(&mut saved, &[left, right], Some((live, 1.0)), |_| {
            panic!("the whole list is already visible on the left screen")
        })
        .unwrap();
        assert_eq!(saved.x, -300.0);
    }

    #[test]
    fn sticky_bounds_debouncer_coalesces_drag_storm_and_flushes_immediately_on_close() {
        let mut debouncer = StickyBoundsDebouncer::default();
        let t0 = Instant::now();

        // 100 rapid move events coalesce into 1 pending record and spawn only 1 flusher
        for i in 0..100_u64 {
            let t = t0 + Duration::from_millis(i * 10);
            let spawn = debouncer.record("s1", 100.0 + i as f64, 200.0, 280.0, 300.0, t);
            assert_eq!(spawn, i == 0, "flusher must spawn only on first pending write");
        }
        let last_drag_t = t0 + Duration::from_millis(990);

        // Before 500ms quiet period -> nothing due yet, returns remaining wait
        let (due_early, wait_early) = debouncer.take_due(last_drag_t + Duration::from_millis(300));
        assert!(due_early.is_empty());
        assert_eq!(wait_early, Some(Duration::from_millis(200)));
        assert!(debouncer.flusher_running);

        // At 500ms quiet -> flushes single final bounds and marks flusher idle
        let (due_final, wait_after) = debouncer.take_due(last_drag_t + STICKY_BOUNDS_DEBOUNCE);
        assert_eq!(due_final.len(), 1);
        assert_eq!(due_final[0].0, "s1");
        assert_eq!(due_final[0].1.x, 199.0);
        assert_eq!(wait_after, None);
        assert!(!debouncer.flusher_running);

        // Staggered two stickies: s2 flushed immediately on close via take_one while s1 waits
        let t1 = last_drag_t + Duration::from_secs(2);
        assert!(debouncer.record("s1", 10.0, 20.0, 280.0, 300.0, t1));
        assert!(!debouncer.record(
            "s2",
            30.0,
            40.0,
            320.0,
            360.0,
            t1 + Duration::from_millis(200)
        ));
        let closed_s2 = debouncer.take_one("s2").expect("immediate flush on close");
        assert_eq!((closed_s2.x, closed_s2.y), (30.0, 40.0));
        assert!(debouncer.take_one("s2").is_none());

        let (due_s1, wait_s1) = debouncer.take_due(t1 + STICKY_BOUNDS_DEBOUNCE);
        assert_eq!(due_s1.len(), 1);
        assert_eq!(due_s1[0].0, "s1");
        assert_eq!(wait_s1, None);
        assert!(!debouncer.flusher_running);

        // App quit flushes all pending stickies immediately via take_all
        let t2 = t1 + Duration::from_secs(2);
        assert!(debouncer.record("a", 1.0, 2.0, 280.0, 300.0, t2));
        assert!(!debouncer.record("b", 3.0, 4.0, 320.0, 360.0, t2));
        let drained = debouncer.take_all();
        assert_eq!(drained.len(), 2);
        assert!(!debouncer.flusher_running);
        assert!(debouncer.take_all().is_empty());
    }

    fn seed_sticky(
        repo: &crate::db::NoteRepository,
        id: &str,
        always_on_top: bool,
        click_through: bool,
    ) -> StickyWindowDto {
        repo.upsert_sticky_window(&StickyWindowDto {
            id: id.into(),
            target_type: "note".into(),
            target_id: format!("target-{id}"),
            skin_id: None,
            x: 100.0,
            y: 100.0,
            width: 280.0,
            height: 300.0,
            always_on_top,
            click_through,
            is_open: true,
            bound_app_id: None,
            bound_app_name: None,
        })
        .expect("upsert sticky")
    }

    #[test]
    fn batch_enable_and_restore_click_through_preserve_always_on_top_semantics() {
        let repo = crate::db::NoteRepository::open_in_memory().expect("open in-memory db");
        let s1 = seed_sticky(&repo, "s1", false, false);
        let s2 = seed_sticky(&repo, "s2", true, false);

        // Enable click-through: auto-sets always_on_top=true on native + DB
        let mut native_calls = Vec::new();
        let enable_summary = apply_batch_click_through_with(
            &repo,
            &[s1.clone(), s2.clone()],
            true,
            true,
            |s, enabled, topmost| {
                native_calls.push((s.id.clone(), enabled, topmost));
                StickyClickThroughNativeOutcome::Applied
            },
            || Ok(()),
        );
        assert_eq!(enable_summary.sticky_succeeded, 2);
        assert!(enable_summary.pet_succeeded);
        assert!(enable_summary.failures.is_empty());
        assert_eq!(
            native_calls,
            vec![
                ("s1".to_string(), true, true),
                ("s2".to_string(), true, true),
            ]
        );
        let s1_after_enable = repo.get_sticky_window("s1").unwrap().unwrap();
        let s2_after_enable = repo.get_sticky_window("s2").unwrap().unwrap();
        assert!(s1_after_enable.click_through && s1_after_enable.always_on_top);
        assert!(s2_after_enable.click_through && s2_after_enable.always_on_top);

        // Restore click-through: disables click_through while PRESERVING always_on_top
        let mut restore_calls = Vec::new();
        let restore_summary = apply_batch_click_through_with(
            &repo,
            &[s1_after_enable.clone(), s2_after_enable.clone()],
            false,
            true,
            |s, enabled, topmost| {
                restore_calls.push((s.id.clone(), enabled, topmost));
                StickyClickThroughNativeOutcome::Applied
            },
            || Ok(()),
        );
        assert_eq!(restore_summary.sticky_succeeded, 2);
        assert!(restore_summary.pet_succeeded);
        assert!(restore_summary.failures.is_empty());
        assert_eq!(
            restore_calls,
            vec![
                ("s1".to_string(), false, true),
                ("s2".to_string(), false, true),
            ]
        );
        let s1_after_restore = repo.get_sticky_window("s1").unwrap().unwrap();
        let s2_after_restore = repo.get_sticky_window("s2").unwrap().unwrap();
        assert!(!s1_after_restore.click_through && s1_after_restore.always_on_top);
        assert!(!s2_after_restore.click_through && s2_after_restore.always_on_top);
    }

    #[test]
    fn batch_restore_keeps_failed_and_missing_windows_retryable_and_reports_pet_failure() {
        let repo = crate::db::NoteRepository::open_in_memory().expect("open in-memory db");
        let s_ok = seed_sticky(&repo, "s-ok", true, true);
        let s_fail = seed_sticky(&repo, "s-fail", true, true);
        let s_missing = seed_sticky(&repo, "s-missing", true, true);

        let summary = apply_batch_click_through_with(
            &repo,
            &[s_ok.clone(), s_fail.clone(), s_missing.clone()],
            false,
            true,
            |s, _enabled, _topmost| match s.id.as_str() {
                "s-ok" => StickyClickThroughNativeOutcome::Applied,
                "s-fail" => StickyClickThroughNativeOutcome::Failed("win32 SetWindowPos err".into()),
                _ => StickyClickThroughNativeOutcome::WindowMissing,
            },
            || Err("pet focus restore failed".into()),
        );

        assert_eq!(summary.sticky_succeeded, 1);
        assert!(!summary.pet_succeeded);
        assert_eq!(summary.failures.len(), 3);
        let err_msg = format_batch_click_through_error(
            "恢复穿透",
            summary.total_succeeded(),
            &summary.failures,
        );
        assert!(err_msg.contains("部分失败"));
        assert!(err_msg.contains("s-fail"));
        assert!(err_msg.contains("s-missing"));
        assert!(err_msg.contains("desktop-pet"));

        // DB matches actual outcome: s-ok updated, s-fail and s-missing remain click_through=true
        // so tray restore stays enabled and retryable!
        assert!(!repo.get_sticky_window("s-ok").unwrap().unwrap().click_through);
        assert!(repo.get_sticky_window("s-fail").unwrap().unwrap().click_through);
        assert!(repo.get_sticky_window("s-missing").unwrap().unwrap().click_through);

        // Retry only the remaining click-through stickies -> succeeds cleanly!
        let remaining: Vec<StickyWindowDto> = repo
            .list_open_sticky_windows()
            .unwrap()
            .into_iter()
            .filter(|s| s.click_through)
            .collect();
        assert_eq!(remaining.len(), 2);

        let retry = apply_batch_click_through_with(
            &repo,
            &remaining,
            false,
            true,
            |_, _, _| StickyClickThroughNativeOutcome::Applied,
            || Ok(()),
        );
        assert_eq!(retry.sticky_succeeded, 2);
        assert!(retry.pet_succeeded);
        assert!(retry.failures.is_empty());
        assert!(repo
            .list_open_sticky_windows()
            .unwrap()
            .into_iter()
            .all(|s| !s.click_through));
    }

    #[test]
    fn batch_enable_rolls_back_native_when_db_persist_fails_and_skips_missing_window() {
        let repo = crate::db::NoteRepository::open_in_memory().expect("open in-memory db");
        let s_missing = seed_sticky(&repo, "s-missing", false, false);
        // Orphan DTO not in DB simulates DB persist failure after native enable succeeded
        let s_orphan = StickyWindowDto {
            id: "s-orphan".into(),
            target_type: "note".into(),
            target_id: "t-orphan".into(),
            skin_id: None,
            x: 0.0,
            y: 0.0,
            width: 280.0,
            height: 300.0,
            always_on_top: false,
            click_through: false,
            is_open: true,
            bound_app_id: None,
            bound_app_name: None,
        };

        let mut calls = Vec::new();
        let summary = apply_batch_click_through_with(
            &repo,
            &[s_missing.clone(), s_orphan.clone()],
            true,
            false,
            |s, enabled, topmost| {
                calls.push((s.id.clone(), enabled, topmost));
                if s.id == "s-missing" {
                    StickyClickThroughNativeOutcome::WindowMissing
                } else {
                    StickyClickThroughNativeOutcome::Applied
                }
            },
            || Ok(()),
        );

        assert_eq!(summary.sticky_succeeded, 0);
        assert_eq!(summary.failures.len(), 2);
        // Missing sticky must remain click_through=false, always_on_top=false in DB
        let missing_db = repo.get_sticky_window("s-missing").unwrap().unwrap();
        assert!(!missing_db.click_through && !missing_db.always_on_top);
        // Orphan sticky had native enabled (true, true) and then rolled back to (false, false)
        assert_eq!(
            calls,
            vec![
                ("s-missing".to_string(), true, true),
                ("s-orphan".to_string(), true, true),
                ("s-orphan".to_string(), false, false),
            ]
        );
    }

    #[test]
    fn scale_change_logical_size_uses_event_new_inner_size_and_clamps_minimums() {
        // Moving from 100% -> 150% supplies physical 420x450 at scale 1.5 -> exact 280x300 logical
        assert_eq!(
            compute_scale_change_logical_size(420, 450, 1.5, 220.0, 200.0),
            Some((280.0, 300.0))
        );
        // Moving from 200% -> 100% supplies physical 280x300 at scale 1.0 -> exact 280x300 logical
        assert_eq!(
            compute_scale_change_logical_size(280, 300, 1.0, 220.0, 200.0),
            Some((280.0, 300.0))
        );
        // Enforces minimum logical dimensions
        assert_eq!(
            compute_scale_change_logical_size(200, 180, 1.0, 220.0, 200.0),
            Some((220.0, 200.0))
        );
        // Rejects zero or non-finite inputs
        assert_eq!(
            compute_scale_change_logical_size(0, 300, 1.5, 220.0, 200.0),
            None
        );
        assert_eq!(
            compute_scale_change_logical_size(300, 300, f64::NAN, 220.0, 200.0),
            None
        );
    }

    #[test]
    fn wait_for_closing_sticky_waits_for_destroy_or_bails_if_window_still_exists() {
        // Not closing -> returns immediately without polling
        assert!(wait_for_closing_sticky_with(
            Duration::from_millis(50),
            Duration::from_millis(5),
            || false,
            || true
        )
        .is_ok());

        // Finishes destroying on 3rd check -> returns Ok
        let ticks = std::cell::Cell::new(0usize);
        assert!(wait_for_closing_sticky_with(
            Duration::from_millis(200),
            Duration::from_millis(5),
            || {
                let next = ticks.get() + 1;
                ticks.set(next);
                next < 3
            },
            || ticks.get() < 3
        )
        .is_ok());
        assert!(ticks.get() >= 3);

        // Timed out while dying window STILL exists -> returns Err so caller never reuses it
        assert!(wait_for_closing_sticky_with(
            Duration::from_millis(20),
            Duration::from_millis(5),
            || true,
            || true
        )
        .is_err());

        // Timed out after window already disappeared (stale marker) -> returns Ok
        assert!(wait_for_closing_sticky_with(
            Duration::from_millis(20),
            Duration::from_millis(5),
            || true,
            || false
        )
        .is_ok());
    }

    #[test]
    fn decide_app_bound_sticky_visibility_handles_unbound_and_force_show_rules() {
        // Unbound sticky: show if previously hidden by app, otherwise keep
        assert_eq!(
            decide_app_bound_sticky_visibility(None, Some("com.google.chrome"), true, false),
            AppBoundStickyAction::Show
        );
        assert_eq!(
            decide_app_bound_sticky_visibility(None, Some("com.google.chrome"), false, false),
            AppBoundStickyAction::Keep
        );
        // Whitespace-only bound_app_id behaves as unbound
        assert_eq!(
            decide_app_bound_sticky_visibility(Some("   "), Some("code.exe"), true, false),
            AppBoundStickyAction::Show
        );

        // Force-shown sticky stays visible even when foreground app mismatches
        assert_eq!(
            decide_app_bound_sticky_visibility(
                Some("com.microsoft.vscode"),
                Some("com.google.chrome"),
                true,
                true
            ),
            AppBoundStickyAction::Show
        );
        assert_eq!(
            decide_app_bound_sticky_visibility(
                Some("com.microsoft.vscode"),
                Some("com.google.chrome"),
                false,
                true
            ),
            AppBoundStickyAction::Keep
        );
    }

    #[test]
    fn decide_app_bound_sticky_visibility_switches_on_match_mismatch_and_unknown_active_app() {
        // Unknown foreground external app on cold startup -> never hide prematurely
        assert_eq!(
            decide_app_bound_sticky_visibility(Some("com.microsoft.vscode"), None, false, false),
            AppBoundStickyAction::Keep
        );
        assert_eq!(
            decide_app_bound_sticky_visibility(Some("com.microsoft.vscode"), Some("  "), false, false),
            AppBoundStickyAction::Keep
        );

        // Matching foreground app (case/whitespace insensitive): show when hidden, keep when visible
        assert_eq!(
            decide_app_bound_sticky_visibility(
                Some("com.microsoft.VSCode"),
                Some(" com.microsoft.vscode "),
                true,
                false
            ),
            AppBoundStickyAction::Show
        );
        assert_eq!(
            decide_app_bound_sticky_visibility(
                Some("Code.exe"),
                Some("code.exe"),
                false,
                false
            ),
            AppBoundStickyAction::Keep
        );

        // Mismatching external app: hide when visible, keep when already hidden
        assert_eq!(
            decide_app_bound_sticky_visibility(
                Some("com.microsoft.vscode"),
                Some("com.google.chrome"),
                false,
                false
            ),
            AppBoundStickyAction::Hide
        );
        assert_eq!(
            decide_app_bound_sticky_visibility(
                Some("com.microsoft.vscode"),
                Some("com.google.chrome"),
                true,
                false
            ),
            AppBoundStickyAction::Keep
        );
    }

    #[test]
    fn app_bound_sticky_runtime_sets_track_hidden_force_shown_and_cleanup() {
        let id = "unit-test-app-bound-sticky-state";
        clear_sticky_app_binding_runtime_state(id);
        assert!(!is_sticky_hidden_by_app(id));
        assert!(!is_sticky_force_shown(id));

        mark_sticky_hidden_by_app(id);
        assert!(is_sticky_hidden_by_app(id));

        mark_sticky_force_shown(id);
        assert!(is_sticky_force_shown(id));

        clear_all_force_shown_stickies();
        assert!(!is_sticky_force_shown(id));
        assert!(is_sticky_hidden_by_app(id));

        assert!(clear_sticky_hidden_by_app(id));
        assert!(!is_sticky_hidden_by_app(id));
        assert!(!clear_sticky_hidden_by_app(id));
    }
}
