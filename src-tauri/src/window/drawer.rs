use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter, Manager, Monitor, WebviewWindow};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

use crate::db::{
    validate_distinct_shortcut_strings, AppSettingsDto, DockProximityPayload, DrawerSizeDto,
    DrawerStateDto, UpdateSettingsInput, ERR_SHORTCUT_CONFLICT,
};
use crate::platform;
use crate::state::AppState;
use crate::window::geometry::{
    clamp_floating_drawer_to_monitor, compute_dock_proximity,
    compute_drawer_rect_for_mode_with_dims, compute_drawer_rect_on_monitor_with_dims,
    compute_floating_drawer_resize_on_current_monitor, compute_resized_drawer_rect,
    find_preferred_monitor, is_valid_resize_edge, resize_edge_axes, resolve_cursor_expand_dock,
    resolve_drag_drop_dock, resolve_edge_only_drag_drop, DockSide, DragDropResolution,
    DrawerDimensions, DrawerSizeMode, MonitorRect, ResolvedDrawerPlacement, WindowRect,
    DOCK_PROXIMITY_THRESHOLD, DRAWER_COLLAPSED_WIDTH, DRAWER_EXPANDED_HEIGHT,
    DRAWER_EXPANDED_WIDTH, DRAWER_MAX_HEIGHT, DRAWER_MAX_WIDTH, DRAWER_MIN_HEIGHT,
    DRAWER_MIN_WIDTH, DRAWER_WORK_AREA_MARGIN,
};

pub const DRAWER_LABEL: &str = "drawer";
pub const EVENT_DRAWER_STATE: &str = "zmemo://drawer-state";
pub const EVENT_DRAWER_FOCUS: &str = "zmemo://drawer-focus";
pub const EVENT_SETTINGS_CHANGED: &str = "zmemo://settings-changed";
pub const EVENT_DOCK_PROXIMITY: &str = "zmemo://dock-proximity";

const DRAG_SNAP_ANIMATION_SECS: f64 = 0.18;
const HAPTIC_ENTER_DISTANCE: f64 = 28.0;
const HAPTIC_EXIT_DISTANCE: f64 = 34.0;
const PROXIMITY_EMIT_INTERVAL: Duration = Duration::from_millis(16);

#[derive(Debug, Clone, Copy, PartialEq)]
struct DrawerRuntimePrefs {
    dims: DrawerDimensions,
    size_locked: bool,
    always_on_top: bool,
    edge_dock_enabled: bool,
    drawer_opacity: i32,
    show_in_dock_or_taskbar: bool,
}

impl Default for DrawerRuntimePrefs {
    fn default() -> Self {
        Self {
            dims: DrawerDimensions::default(),
            size_locked: false,
            always_on_top: true,
            edge_dock_enabled: true,
            drawer_opacity: 100,
            show_in_dock_or_taskbar: true,
        }
    }
}

#[derive(Debug, Clone)]
struct ActiveDrawerResize {
    edge: String,
    start_cursor: (f64, f64),
    initial_rect: WindowRect,
    monitor: MonitorRect,
    docked: bool,
    dock_side: DockSide,
    current_logical_size: (f64, f64),
}

static DRAWER_PEEKING: AtomicBool = AtomicBool::new(false);
static DRAWER_DRAGGING: AtomicBool = AtomicBool::new(false);
static DRAWER_RESIZING: AtomicBool = AtomicBool::new(false);
static DRAWER_OPACITY_VIBRANCY_SUPPRESSED: AtomicBool = AtomicBool::new(false);
static DRAWER_PREFS_INITIALIZED: AtomicBool = AtomicBool::new(false);
static LAST_HAPTIC_ACTIVE: AtomicBool = AtomicBool::new(false);
static LAST_PROXIMITY_STATE: Mutex<Option<(DockSide, i32, Instant)>> = Mutex::new(None);
static DRAG_ANCHOR: Mutex<(f64, f64)> = Mutex::new((DRAWER_EXPANDED_WIDTH * 0.5, 24.0));
static DRAWER_PREFS: Mutex<DrawerRuntimePrefs> = Mutex::new(DrawerRuntimePrefs {
    dims: DrawerDimensions {
        expanded_width: DRAWER_EXPANDED_WIDTH,
        expanded_height: DRAWER_EXPANDED_HEIGHT,
        collapsed_width: DRAWER_COLLAPSED_WIDTH,
    },
    size_locked: false,
    always_on_top: true,
    edge_dock_enabled: true,
    drawer_opacity: 100,
    show_in_dock_or_taskbar: true,
});
static RESIZE_STATE: Mutex<Option<ActiveDrawerResize>> = Mutex::new(None);

pub fn is_drawer_dragging() -> bool {
    DRAWER_DRAGGING.load(Ordering::Relaxed)
}

pub fn is_drawer_resizing() -> bool {
    DRAWER_RESIZING.load(Ordering::Relaxed)
}

pub fn is_drawer_vibrancy_suppressed() -> bool {
    DRAWER_OPACITY_VIBRANCY_SUPPRESSED.load(Ordering::Relaxed)
}

pub fn seed_initial_vibrancy_suppression(suppressed: bool) {
    DRAWER_OPACITY_VIBRANCY_SUPPRESSED.store(suppressed, Ordering::SeqCst);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CollapseMode {
    HideInPlace,
    EdgeDock,
}

fn apply_collapse_state_transition(
    state: &mut DrawerStateDto,
    edge_dock_enabled: bool,
    resolved_side: DockSide,
) -> CollapseMode {
    if !edge_dock_enabled {
        state.collapsed = true;
        state.docked = false;
        state.sleeping = true;
        CollapseMode::HideInPlace
    } else {
        state.collapsed = true;
        state.docked = true;
        state.dock_side = resolved_side.as_str().to_string();
        state.sleeping = true;
        CollapseMode::EdgeDock
    }
}

fn apply_expand_state_transition(
    state: &mut DrawerStateDto,
    edge_dock_enabled: bool,
) -> (bool, bool) {
    let was_collapsed = state.collapsed;
    let stay_floating = !edge_dock_enabled || (!was_collapsed && !state.docked);
    state.collapsed = false;
    state.sleeping = false;
    if !edge_dock_enabled {
        state.docked = false;
    } else if was_collapsed {
        state.docked = true;
    }
    (was_collapsed, stay_floating)
}

fn cached_drawer_prefs() -> DrawerRuntimePrefs {
    DRAWER_PREFS.lock().map(|g| *g).unwrap_or_default()
}

fn read_drawer_prefs(app: &AppHandle) -> DrawerRuntimePrefs {
    if !DRAWER_PREFS_INITIALIZED.load(Ordering::Acquire) {
        if let Some(state) = app.try_state::<AppState>() {
            if let Ok(settings) = state.repo.get_settings() {
                let prefs = DrawerRuntimePrefs {
                    dims: DrawerDimensions::clamped(
                        settings.drawer_width,
                        settings.drawer_height,
                        settings.drawer_collapsed_width as f64,
                    ),
                    size_locked: settings.drawer_size_locked,
                    always_on_top: settings.drawer_always_on_top,
                    edge_dock_enabled: settings.drawer_edge_dock_enabled,
                    drawer_opacity: settings.drawer_opacity,
                    show_in_dock_or_taskbar: settings.show_in_dock_or_taskbar,
                };
                if let Ok(mut guard) = DRAWER_PREFS.lock() {
                    *guard = prefs;
                }
                DRAWER_PREFS_INITIALIZED.store(true, Ordering::Release);
                return prefs;
            }
        }
    }
    cached_drawer_prefs()
}

/// Fast cached drawer dimensions reader (avoids SQLite reads on high-frequency drag/resize frames).
pub fn read_drawer_dims(app: &AppHandle) -> DrawerDimensions {
    read_drawer_prefs(app).dims
}

fn drawer_hover_tracking_needed(
    hidden: bool,
    collapsed: bool,
    docked: bool,
    peeking: bool,
    drawer_opacity: i32,
) -> bool {
    if hidden {
        return false;
    }
    collapsed || peeking || docked || drawer_opacity < 100
}

fn sync_drawer_hover_tracking(
    window: &WebviewWindow,
    snapshot: &DrawerStateDto,
    prefs: DrawerRuntimePrefs,
) {
    let hidden = snapshot.collapsed && !prefs.edge_dock_enabled;
    let peeking = DRAWER_PEEKING.load(Ordering::Relaxed);
    let needed = drawer_hover_tracking_needed(
        hidden,
        snapshot.collapsed,
        snapshot.docked,
        peeking,
        prefs.drawer_opacity,
    );
    platform::sync_drawer_hover_tracking_active(window, needed);
}

fn apply_drawer_always_on_top(window: &WebviewWindow, collapsed: bool, setting_always_on_top: bool) {
    // Keep the collapsed edge strip always on top so the user can always reach it.
    let effective = if collapsed { true } else { setting_always_on_top };
    platform::set_window_always_on_top_no_activate(window, effective);
    platform::set_window_floating_level(window, effective);
}

pub fn collect_monitors(window: &WebviewWindow) -> Vec<MonitorRect> {
    let primary_pos = window
        .primary_monitor()
        .ok()
        .flatten()
        .map(|m| (m.position().x, m.position().y, m.size().width, m.size().height));

    let Ok(monitors) = window.available_monitors() else {
        return Vec::new();
    };

    monitors
        .into_iter()
        .map(|m| monitor_to_rect(&m, primary_pos))
        .collect()
}

fn monitor_to_rect(monitor: &Monitor, primary_sig: Option<(i32, i32, u32, u32)>) -> MonitorRect {
    let pos = monitor.position();
    let size = monitor.size();
    let work = monitor.work_area();
    let is_primary = primary_sig == Some((pos.x, pos.y, size.width, size.height));
    let scale = monitor.scale_factor().max(0.5);

    // On macOS, AppKit's virtual desktop coordinate space is unified in logical points across
    // mixed-DPI monitors (e.g. 2x Retina + 1x external). Normalizing each monitor by its own
    // scale factor guarantees exact seam detection and pixel-accurate cross-monitor snapping.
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

pub fn read_current_window_rect(window: &WebviewWindow) -> Option<WindowRect> {
    #[cfg(target_os = "macos")]
    {
        if let Some((x, y, width, height)) = platform::read_window_frame_logical(window) {
            return Some(WindowRect {
                x,
                y,
                width,
                height,
            });
        }
        let pos = window.outer_position().ok()?;
        let size = window.outer_size().ok()?;
        let scale = window.scale_factor().unwrap_or(1.0).max(0.5);
        Some(WindowRect {
            x: pos.x as f64 / scale,
            y: pos.y as f64 / scale,
            width: size.width as f64 / scale,
            height: size.height as f64 / scale,
        })
    }
    #[cfg(not(target_os = "macos"))]
    {
        let pos = window.outer_position().ok()?;
        let size = window.outer_size().ok()?;
        Some(WindowRect {
            x: pos.x as f64,
            y: pos.y as f64,
            width: size.width as f64,
            height: size.height as f64,
        })
    }
}

fn set_drawer_vibrancy_enabled(window: &WebviewWindow, enabled: bool, skin_id: &str) {
    let effective = if enabled { Some(skin_id) } else { None };
    platform::apply_skin_vibrancy(window, effective);
}

/// Vibrancy for a collapsed -> expanded transition (macOS fades it in behind the reveal animation).
/// Respects `DRAWER_OPACITY_VIBRANCY_SUPPRESSED` so translucent dimmed mode stays blur-free.
fn reveal_drawer_vibrancy(window: &WebviewWindow, skin_id: &str) {
    if DRAWER_OPACITY_VIBRANCY_SUPPRESSED.load(Ordering::Relaxed) {
        set_drawer_vibrancy_enabled(window, false, "");
        return;
    }
    #[cfg(target_os = "macos")]
    platform::macos::reveal_vibrancy_for_skin(window, skin_id);
    #[cfg(not(target_os = "macos"))]
    set_drawer_vibrancy_enabled(window, true, skin_id);
}

pub fn drawer_set_backdrop_vibrancy(app: &AppHandle, enabled: bool) -> Result<(), String> {
    let suppressed = !enabled;
    DRAWER_OPACITY_VIBRANCY_SUPPRESSED.store(suppressed, Ordering::SeqCst);

    let Some(window) = app.get_webview_window(DRAWER_LABEL) else {
        return Ok(());
    };
    let collapsed = get_drawer_state(app).map(|s| s.collapsed).unwrap_or(false);
    if suppressed || collapsed {
        set_drawer_vibrancy_enabled(&window, false, "");
    } else {
        let skin_id = app
            .try_state::<AppState>()
            .and_then(|s| s.repo.get_settings().ok().map(|cfg| cfg.skin_id))
            .unwrap_or_else(|| "auto".to_string());
        set_drawer_vibrancy_enabled(&window, true, &skin_id);
    }
    Ok(())
}

pub fn snap_drawer_window(
    window: &WebviewWindow,
    side: DockSide,
    collapsed: bool,
) -> Result<(), String> {
    let mode = if collapsed {
        DrawerSizeMode::Collapsed
    } else {
        DrawerSizeMode::Expanded
    };
    snap_drawer_window_mode(window, side, mode)
}

pub fn snap_drawer_window_mode(
    window: &WebviewWindow,
    side: DockSide,
    mode: DrawerSizeMode,
) -> Result<(), String> {
    let monitors = collect_monitors(window);
    let current_rect = read_current_window_rect(window);
    let dims = cached_drawer_prefs().dims;
    let Some(placement) =
        compute_drawer_rect_for_mode_with_dims(&monitors, side, mode, current_rect, dims)
    else {
        return Ok(());
    };
    apply_drawer_placement(window, placement, None)
}

fn apply_drawer_placement(
    window: &WebviewWindow,
    placement: ResolvedDrawerPlacement,
    animate_secs: Option<f64>,
) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        platform::set_window_frame_logical(
            window,
            placement.physical_x as f64,
            placement.physical_y as f64,
            placement.logical_width,
            placement.logical_height,
            animate_secs,
        )
    }

    #[cfg(not(target_os = "macos"))]
    {
        let _ = animate_secs;
        platform::set_window_frame_desktop(
            window,
            placement.physical_x as f64,
            placement.physical_y as f64,
            placement.physical_width as f64,
            placement.physical_height as f64,
            None,
        )
    }
}

pub fn get_drawer_state(app: &AppHandle) -> Result<DrawerStateDto, String> {
    let state = app.state::<AppState>();
    let guard = state
        .drawer_state
        .lock()
        .map_err(|e| format!("drawer_state lock poisoned: {e}"))?;
    Ok(guard.clone())
}

pub fn is_drawer_collapsed(app: &AppHandle) -> bool {
    app.try_state::<AppState>()
        .and_then(|state| state.drawer_state.lock().ok().map(|guard| guard.collapsed))
        .unwrap_or(false)
}

/// Temporarily expand a collapsed edge-docked drawer to display a transient notification (e.g.
/// global clipboard capture feedback) WITHOUT stealing keyboard focus from the active foreground
/// application. Keeps `pinned = false` so `DrawerApp` can auto-collapse after its toast timeout.
/// Returns `true` only when the drawer was actually expanded from its collapsed edge-docked state.
pub fn drawer_peek_for_notification(app: &AppHandle) -> bool {
    if DRAWER_DRAGGING.load(Ordering::Relaxed) || DRAWER_RESIZING.load(Ordering::Relaxed) {
        return false;
    }
    let prefs = read_drawer_prefs(app);
    if !prefs.edge_dock_enabled {
        return false;
    }
    let Some(state) = app.try_state::<AppState>() else {
        return false;
    };

    let snapshot = {
        let Ok(mut guard) = state.drawer_state.lock() else {
            return false;
        };
        if !guard.collapsed || !guard.docked {
            return false;
        }
        guard.collapsed = false;
        guard.docked = true;
        guard.sleeping = false;
        guard.pinned = false;
        guard.clone()
    };

    DRAWER_PEEKING.store(false, Ordering::SeqCst);

    let skin_id = state
        .repo
        .get_settings()
        .map(|s| s.skin_id)
        .unwrap_or_else(|_| "auto".to_string());
    let side = DockSide::parse(&snapshot.dock_side).unwrap_or(DockSide::Right);

    if let Some(window) = app.get_webview_window(DRAWER_LABEL) {
        let _ = snap_drawer_window_mode(&window, side, DrawerSizeMode::Expanded);
        if DRAWER_OPACITY_VIBRANCY_SUPPRESSED.load(Ordering::Relaxed) {
            set_drawer_vibrancy_enabled(&window, false, "");
        } else {
            reveal_drawer_vibrancy(&window, &skin_id);
        }
        platform::sync_drawer_taskbar_style(&window, false, prefs.show_in_dock_or_taskbar);
        let _ = platform::show_window_no_activate(&window);
        apply_drawer_always_on_top(&window, false, prefs.always_on_top);
        sync_drawer_hover_tracking(&window, &snapshot, prefs);
    }

    let _ = app.emit(EVENT_DRAWER_STATE, &snapshot);
    crate::window::pet::sync_inwindow_pet_host(app, "sync");
    true
}

/// Expand the drawer on its current monitor (used when hovering the collapsed edge strip).
/// When the drawer is already expanded and freely floating (`!collapsed && !docked`), shows and
/// focuses it in place without snapping to an edge.
pub fn drawer_expand(app: &AppHandle) -> Result<DrawerStateDto, String> {
    DRAWER_PEEKING.store(false, Ordering::SeqCst);
    let prefs = read_drawer_prefs(app);
    let state = app.state::<AppState>();
    let (snapshot, was_collapsed, stay_floating) = {
        let mut guard = state
            .drawer_state
            .lock()
            .map_err(|e| format!("drawer_state lock poisoned: {e}"))?;
        let (was_collapsed, stay_floating) =
            apply_expand_state_transition(&mut guard, prefs.edge_dock_enabled);
        (guard.clone(), was_collapsed, stay_floating)
    };

    let skin_id = state
        .repo
        .get_settings()
        .map(|s| s.skin_id)
        .unwrap_or_else(|_| "auto".to_string());
    let side = DockSide::parse(&snapshot.dock_side).unwrap_or(DockSide::Right);
    if let Some(window) = app.get_webview_window(DRAWER_LABEL) {
        if !stay_floating {
            let _ = snap_drawer_window_mode(&window, side, DrawerSizeMode::Expanded);
        } else if !prefs.edge_dock_enabled {
            let monitors = collect_monitors(&window);
            if let Some(current_rect) = read_current_window_rect(&window) {
                let (clamped_x, clamped_y) =
                    clamp_floating_drawer_to_monitor(&monitors, current_rect);
                if (clamped_x - current_rect.x).abs() > 0.5
                    || (clamped_y - current_rect.y).abs() > 0.5
                {
                    let _ = platform::set_window_frame_desktop(
                        &window,
                        clamped_x,
                        clamped_y,
                        current_rect.width,
                        current_rect.height,
                        None,
                    );
                }
            }
        }
        if DRAWER_OPACITY_VIBRANCY_SUPPRESSED.load(Ordering::Relaxed) {
            set_drawer_vibrancy_enabled(&window, false, "");
        } else if was_collapsed {
            reveal_drawer_vibrancy(&window, &skin_id);
        } else {
            set_drawer_vibrancy_enabled(&window, true, &skin_id);
        }
        if !prefs.show_in_dock_or_taskbar {
            platform::sync_drawer_taskbar_style(&window, false, false);
        }
        let _ = window.unminimize();
        let _ = window.show();
        platform::sync_drawer_taskbar_style(&window, false, prefs.show_in_dock_or_taskbar);
        apply_drawer_always_on_top(&window, false, prefs.always_on_top);
        if !prefs.always_on_top {
            platform::raise_window_above_foreground(&window);
        }
        let _ = window.set_focus();
        sync_drawer_hover_tracking(&window, &snapshot, prefs);
    }

    let _ = app.emit(EVENT_DRAWER_STATE, &snapshot);
    crate::window::pet::sync_inwindow_pet_host(app, "sync");
    Ok(snapshot)
}

/// Focus the existing drawer window (or expand it if currently collapsed), used by single-instance
/// handoff when a secondary launch occurs without `--autostart`.
pub fn focus_or_expand_drawer(app: &AppHandle) -> Result<DrawerStateDto, String> {
    let current = get_drawer_state(app)?;
    if current.collapsed {
        return drawer_expand(app);
    }

    let prefs = read_drawer_prefs(app);
    if let Some(window) = app.get_webview_window(DRAWER_LABEL) {
        if !prefs.show_in_dock_or_taskbar {
            platform::sync_drawer_taskbar_style(&window, false, false);
        }
        let _ = window.unminimize();
        let _ = window.show();
        platform::sync_drawer_taskbar_style(&window, false, prefs.show_in_dock_or_taskbar);
        apply_drawer_always_on_top(&window, false, prefs.always_on_top);
        if !prefs.always_on_top {
            platform::raise_window_above_foreground(&window);
        }
        let _ = window.set_focus();
        sync_drawer_hover_tracking(&window, &current, prefs);
    }
    Ok(current)
}

/// Strategy A: expand the drawer onto the monitor currently containing the OS cursor
/// (used by global hotkey and tray toggle/click when expanding from collapsed).
/// If already expanded and freely floating (`!collapsed && !docked`), focuses in place without snapping.
pub fn drawer_expand_at_cursor(app: &AppHandle) -> Result<DrawerStateDto, String> {
    let prefs = read_drawer_prefs(app);
    let state = app.state::<AppState>();
    let (previous_side, was_collapsed, was_docked) = {
        let guard = state
            .drawer_state
            .lock()
            .map_err(|e| format!("drawer_state lock poisoned: {e}"))?;
        (
            DockSide::parse(&guard.dock_side).unwrap_or(DockSide::Right),
            guard.collapsed,
            guard.docked,
        )
    };

    if !prefs.edge_dock_enabled || (!was_collapsed && !was_docked) {
        return drawer_expand(app);
    }

    let Some(cursor) = platform::get_cursor_logical_position() else {
        return drawer_expand(app);
    };
    let Some(window) = app.get_webview_window(DRAWER_LABEL) else {
        return drawer_expand(app);
    };
    let monitors = collect_monitors(&window);
    if monitors.is_empty() {
        return drawer_expand(app);
    }

    DRAWER_PEEKING.store(false, Ordering::SeqCst);

    let (target_idx, resolved_side) =
        match resolve_cursor_expand_dock(&monitors, cursor, previous_side) {
            Some(pair) => pair,
            None => return drawer_expand(app),
        };

    let snapshot = {
        let mut guard = state
            .drawer_state
            .lock()
            .map_err(|e| format!("drawer_state lock poisoned: {e}"))?;
        guard.dock_side = resolved_side.as_str().to_string();
        guard.collapsed = false;
        guard.docked = prefs.edge_dock_enabled;
        guard.sleeping = false;
        guard.clone()
    };

    if resolved_side != previous_side {
        if let Ok(updated_settings) = state.repo.update_settings(UpdateSettingsInput {
            dock_side: Some(resolved_side.as_str().to_string()),
            ..Default::default()
        }) {
            let _ = app.emit(EVENT_SETTINGS_CHANGED, &updated_settings);
        }
    }

    let skin_id = state
        .repo
        .get_settings()
        .map(|s| s.skin_id)
        .unwrap_or_else(|_| "auto".to_string());

    let current_rect = read_current_window_rect(&window);
    if let Some(placement) = compute_drawer_rect_on_monitor_with_dims(
        &monitors,
        target_idx,
        resolved_side,
        DrawerSizeMode::Expanded,
        current_rect,
        prefs.dims,
    ) {
        let _ = apply_drawer_placement(&window, placement, None);
    }

    if DRAWER_OPACITY_VIBRANCY_SUPPRESSED.load(Ordering::Relaxed) {
        set_drawer_vibrancy_enabled(&window, false, "");
    } else if was_collapsed {
        reveal_drawer_vibrancy(&window, &skin_id);
    } else {
        set_drawer_vibrancy_enabled(&window, true, &skin_id);
    }
    if !prefs.show_in_dock_or_taskbar {
        platform::sync_drawer_taskbar_style(&window, false, false);
    }
    let _ = window.unminimize();
    let _ = window.show();
    platform::sync_drawer_taskbar_style(&window, false, prefs.show_in_dock_or_taskbar);
    apply_drawer_always_on_top(&window, false, prefs.always_on_top);
    if !prefs.always_on_top {
        platform::raise_window_above_foreground(&window);
    }
    let _ = window.set_focus();
    sync_drawer_hover_tracking(&window, &snapshot, prefs);

    let _ = app.emit(EVENT_DRAWER_STATE, &snapshot);
    crate::window::pet::sync_inwindow_pet_host(app, "sync");
    Ok(snapshot)
}

/// Called when the webview starts its collapse animation, before `drawer_collapse` resizes the window.
pub fn drawer_prepare_collapse(app: &AppHandle) {
    if DRAWER_DRAGGING.load(Ordering::Relaxed) || DRAWER_RESIZING.load(Ordering::Relaxed) {
        return;
    }
    #[cfg(target_os = "macos")]
    if let Some(window) = app.get_webview_window(DRAWER_LABEL) {
        platform::macos::fade_out_vibrancy(&window);
    }
    #[cfg(target_os = "windows")]
    if let Some(window) = app.get_webview_window(DRAWER_LABEL) {
        platform::apply_skin_vibrancy(&window, None);
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let _ = app;
}

pub fn drawer_collapse(app: &AppHandle) -> Result<DrawerStateDto, String> {
    // Hard guard: never allow auto-collapse to fire while actively dragging or resizing the drawer.
    if DRAWER_DRAGGING.load(Ordering::Relaxed) || DRAWER_RESIZING.load(Ordering::Relaxed) {
        return get_drawer_state(app);
    }
    DRAWER_PEEKING.store(false, Ordering::SeqCst);
    let prefs = read_drawer_prefs(app);
    let state = app.state::<AppState>();
    let previous_side = {
        let guard = state
            .drawer_state
            .lock()
            .map_err(|e| format!("drawer_state lock poisoned: {e}"))?;
        DockSide::parse(&guard.dock_side).unwrap_or(DockSide::Right)
    };

    if !prefs.edge_dock_enabled {
        let snapshot = {
            let mut guard = state
                .drawer_state
                .lock()
                .map_err(|e| format!("drawer_state lock poisoned: {e}"))?;
            let _ = apply_collapse_state_transition(&mut guard, false, previous_side);
            guard.clone()
        };
        if let Some(window) = app.get_webview_window(DRAWER_LABEL) {
            let _ = window.hide();
            platform::sync_drawer_hover_tracking_active(&window, false);
        }
        let _ = app.emit(EVENT_DRAWER_STATE, &snapshot);
        crate::window::pet::notify_zmemo_window_changed();
        crate::window::pet::sync_inwindow_pet_host(app, "evacuate");
        return Ok(snapshot);
    }

    let mut resolved_side = previous_side;
    let mut resolved_placement: Option<ResolvedDrawerPlacement> = None;

    if let Some(window) = app.get_webview_window(DRAWER_LABEL) {
        let monitors = collect_monitors(&window);
        if let Some(current_rect) = read_current_window_rect(&window) {
            if let Some((target_idx, side)) =
                resolve_drag_drop_dock(&monitors, current_rect, previous_side)
            {
                resolved_side = side;
                resolved_placement = compute_drawer_rect_on_monitor_with_dims(
                    &monitors,
                    target_idx,
                    side,
                    DrawerSizeMode::Collapsed,
                    Some(current_rect),
                    prefs.dims,
                );
            }
        }
        set_drawer_vibrancy_enabled(&window, false, "");
        if let Some(placement) = resolved_placement {
            let _ = apply_drawer_placement(&window, placement, None);
        } else {
            let _ = snap_drawer_window_mode(&window, resolved_side, DrawerSizeMode::Collapsed);
        }
        #[cfg(target_os = "windows")]
        {
            if window.is_minimized().unwrap_or(false) {
                let _ = window.unminimize();
            }
            platform::sync_drawer_taskbar_style(&window, true, prefs.show_in_dock_or_taskbar);
            platform::show_tool_window_no_activate(&window);
            apply_drawer_always_on_top(&window, true, prefs.always_on_top);
        }
        #[cfg(not(target_os = "windows"))]
        {
            apply_drawer_always_on_top(&window, true, prefs.always_on_top);
            if window.is_minimized().unwrap_or(false) {
                let _ = window.unminimize();
            }
            platform::show_tool_window_no_activate(&window);
        }
    }

    let snapshot = {
        let mut guard = state
            .drawer_state
            .lock()
            .map_err(|e| format!("drawer_state lock poisoned: {e}"))?;
        let _ = apply_collapse_state_transition(&mut guard, true, resolved_side);
        guard.clone()
    };

    if let Some(window) = app.get_webview_window(DRAWER_LABEL) {
        sync_drawer_hover_tracking(&window, &snapshot, prefs);
    }

    if resolved_side != previous_side {
        if let Ok(updated_settings) = state.repo.update_settings(UpdateSettingsInput {
            dock_side: Some(resolved_side.as_str().to_string()),
            ..Default::default()
        }) {
            let _ = app.emit(EVENT_SETTINGS_CHANGED, &updated_settings);
        }
    }

    let _ = app.emit(EVENT_DRAWER_STATE, &snapshot);
    crate::window::pet::notify_zmemo_window_changed();
    crate::window::pet::sync_inwindow_pet_host(app, "evacuate");
    Ok(snapshot)
}

/// Expand/shrink the collapsed edge-docked window between 6×136 and 36×180 transparent peek region.
pub fn drawer_set_peek(app: &AppHandle, peeking: bool) -> Result<(), String> {
    let snapshot = get_drawer_state(app)?;
    if !snapshot.collapsed || !snapshot.docked {
        DRAWER_PEEKING.store(false, Ordering::SeqCst);
        return Ok(());
    }

    let prev = DRAWER_PEEKING.swap(peeking, Ordering::SeqCst);
    if prev == peeking {
        return Ok(());
    }

    let side = DockSide::parse(&snapshot.dock_side).unwrap_or(DockSide::Right);
    let mode = if peeking {
        DrawerSizeMode::Peek
    } else {
        DrawerSizeMode::Collapsed
    };
    if let Some(window) = app.get_webview_window(DRAWER_LABEL) {
        set_drawer_vibrancy_enabled(&window, false, "");
        let _ = snap_drawer_window_mode(&window, side, mode);
        sync_drawer_hover_tracking(&window, &snapshot, read_drawer_prefs(app));
    }

    Ok(())
}

pub fn toggle_drawer(app: &AppHandle) -> Result<DrawerStateDto, String> {
    let current = get_drawer_state(app)?;
    if current.collapsed {
        drawer_expand_at_cursor(app)
    } else {
        drawer_collapse(app)
    }
}

pub fn drawer_set_pinned(app: &AppHandle, pinned: bool) -> Result<DrawerStateDto, String> {
    let state = app.state::<AppState>();
    let snapshot = {
        let mut guard = state
            .drawer_state
            .lock()
            .map_err(|e| format!("drawer_state lock poisoned: {e}"))?;
        guard.pinned = pinned;
        guard.clone()
    };

    let _ = app.emit(EVENT_DRAWER_STATE, &snapshot);
    Ok(snapshot)
}

pub fn drawer_set_dock_side(app: &AppHandle, side_str: &str) -> Result<DrawerStateDto, String> {
    let side = DockSide::parse(side_str)?;
    let prefs = read_drawer_prefs(app);
    if !prefs.edge_dock_enabled {
        return Err("已关闭边缘磁吸，请先在偏好设置中开启边缘磁吸".to_string());
    }
    let state = app.state::<AppState>();

    let snapshot = {
        let mut guard = state
            .drawer_state
            .lock()
            .map_err(|e| format!("drawer_state lock poisoned: {e}"))?;
        guard.docked = true;
        guard.dock_side = side.as_str().to_string();
        guard.clone()
    };

    if let Ok(updated_settings) = state.repo.update_settings(UpdateSettingsInput {
        dock_side: Some(side.as_str().to_string()),
        ..Default::default()
    }) {
        let _ = app.emit(EVENT_SETTINGS_CHANGED, &updated_settings);
    }

    DRAWER_PEEKING.store(false, Ordering::SeqCst);
    if let Some(window) = app.get_webview_window(DRAWER_LABEL) {
        let _ = snap_drawer_window(&window, side, snapshot.collapsed);
        sync_drawer_hover_tracking(&window, &snapshot, prefs);
    }

    let _ = app.emit(EVENT_DRAWER_STATE, &snapshot);
    Ok(snapshot)
}

pub fn clamp_drag_anchor(anchor_x: f64, anchor_y: f64) -> (f64, f64) {
    clamp_drag_anchor_with_dims(anchor_x, anchor_y, DrawerDimensions::default())
}

pub fn clamp_drag_anchor_with_dims(
    anchor_x: f64,
    anchor_y: f64,
    dims: DrawerDimensions,
) -> (f64, f64) {
    let safe_dims =
        DrawerDimensions::clamped(dims.expanded_width, dims.expanded_height, dims.collapsed_width);
    (
        if anchor_x.is_finite() {
            anchor_x.clamp(0.0, safe_dims.expanded_width)
        } else {
            safe_dims.expanded_width * 0.5
        },
        if anchor_y.is_finite() {
            anchor_y.clamp(0.0, safe_dims.expanded_height)
        } else {
            24.0
        },
    )
}

pub fn drawer_drag_start(
    app: &AppHandle,
    anchor_x: Option<f64>,
    anchor_y: Option<f64>,
) -> Result<(), String> {
    DRAWER_DRAGGING.store(true, Ordering::SeqCst);
    LAST_HAPTIC_ACTIVE.store(false, Ordering::SeqCst);
    if let Ok(mut guard) = LAST_PROXIMITY_STATE.lock() {
        *guard = None;
    }

    let dims = read_drawer_dims(app);
    let resolved_anchor = match (anchor_x, anchor_y) {
        (Some(ax), Some(ay)) => clamp_drag_anchor_with_dims(ax, ay, dims),
        _ => {
            if let (Some(window), Some((cx, cy))) = (
                app.get_webview_window(DRAWER_LABEL),
                platform::get_cursor_logical_position(),
            ) {
                if let Some(rect) = read_current_window_rect(&window) {
                    #[cfg(target_os = "macos")]
                    let scale = 1.0;
                    #[cfg(not(target_os = "macos"))]
                    let scale = window.scale_factor().unwrap_or(1.0).max(0.5);
                    clamp_drag_anchor_with_dims((cx - rect.x) / scale, (cy - rect.y) / scale, dims)
                } else {
                    (dims.expanded_width * 0.5, 24.0)
                }
            } else {
                (dims.expanded_width * 0.5, 24.0)
            }
        }
    };
    if let Ok(mut guard) = DRAG_ANCHOR.lock() {
        *guard = resolved_anchor;
    }

    if let Some(window) = app.get_webview_window(DRAWER_LABEL) {
        platform::on_drawer_drag_start(&window);
    }
    Ok(())
}

/// Move the drawer 1:1 with the OS cursor across monitors and mixed DPIs while pointer-captured.
/// Replaces macOS's non-blocking `performWindowDragWithEvent:` which broke cross-screen drag and
/// raced with `drawer_drag_end`.
pub fn drawer_drag_move(app: &AppHandle) -> Result<(), String> {
    if !DRAWER_DRAGGING.load(Ordering::Relaxed) {
        return Ok(());
    }
    let Some((cursor_x, cursor_y)) = platform::get_cursor_logical_position() else {
        return Ok(());
    };
    let Some(window) = app.get_webview_window(DRAWER_LABEL) else {
        return Ok(());
    };

    let prefs = cached_drawer_prefs();
    let dims = prefs.dims;
    let (anchor_x, anchor_y) = DRAG_ANCHOR
        .lock()
        .map(|g| *g)
        .unwrap_or((dims.expanded_width * 0.5, 24.0));

    let monitors = collect_monitors(&window);

    #[cfg(target_os = "macos")]
    let rect = {
        let (eff_w, eff_h) = monitors
            .iter()
            .find(|m| m.contains_point(cursor_x, cursor_y))
            .map(|m| {
                let max_w = (m.work_width - DRAWER_WORK_AREA_MARGIN).max(1.0);
                let max_h = (m.work_height - DRAWER_WORK_AREA_MARGIN).max(1.0);
                (dims.expanded_width.min(max_w), dims.expanded_height.min(max_h))
            })
            .unwrap_or((dims.expanded_width, dims.expanded_height));
        let new_x = cursor_x - anchor_x.min(eff_w);
        let new_y = cursor_y - anchor_y.min(eff_h);
        let _ = platform::set_window_frame_logical(&window, new_x, new_y, eff_w, eff_h, None);
        WindowRect {
            x: new_x,
            y: new_y,
            width: eff_w,
            height: eff_h,
        }
    };

    #[cfg(not(target_os = "macos"))]
    let rect = {
        let hovered_mon = monitors.iter().find(|m| m.contains_point(cursor_x, cursor_y));
        let scale = hovered_mon
            .map(|m| m.scale_factor.max(0.5))
            .unwrap_or_else(|| window.scale_factor().unwrap_or(1.0).max(0.5));
        let (eff_w, eff_h) = hovered_mon
            .map(|m| {
                let max_w = ((m.work_width / scale) - DRAWER_WORK_AREA_MARGIN).max(1.0);
                let max_h = ((m.work_height / scale) - DRAWER_WORK_AREA_MARGIN).max(1.0);
                (dims.expanded_width.min(max_w), dims.expanded_height.min(max_h))
            })
            .unwrap_or((dims.expanded_width, dims.expanded_height));
        let phys_w = eff_w * scale;
        let phys_h = eff_h * scale;
        let new_x = cursor_x - anchor_x.min(eff_w) * scale;
        let new_y = cursor_y - anchor_y.min(eff_h) * scale;
        let _ = platform::set_window_frame_desktop(&window, new_x, new_y, phys_w, phys_h, None);
        WindowRect {
            x: new_x,
            y: new_y,
            width: phys_w,
            height: phys_h,
        }
    };

    if prefs.edge_dock_enabled {
        emit_dock_proximity_for_rect(app, &monitors, rect);
    }
    crate::window::pet::notify_zmemo_window_moved();
    Ok(())
}

/// Called on `"drawer"` `WindowEvent::Moved`. Active only while dragging (0% idle cost).
pub fn on_drawer_moved(app: &AppHandle) {
    crate::window::pet::notify_zmemo_window_moved();
    if !DRAWER_DRAGGING.load(Ordering::Relaxed) {
        return;
    }
    if !cached_drawer_prefs().edge_dock_enabled {
        return;
    }
    let Some(window) = app.get_webview_window(DRAWER_LABEL) else {
        return;
    };
    let Some(rect) = read_current_window_rect(&window) else {
        return;
    };
    let monitors = collect_monitors(&window);
    emit_dock_proximity_for_rect(app, &monitors, rect);
}

fn emit_dock_proximity_for_rect(app: &AppHandle, monitors: &[MonitorRect], rect: WindowRect) {
    let Some(prox) = compute_dock_proximity(monitors, rect, DOCK_PROXIMITY_THRESHOLD) else {
        return;
    };

    if prox.distance <= HAPTIC_ENTER_DISTANCE {
        if !LAST_HAPTIC_ACTIVE.swap(true, Ordering::SeqCst) {
            platform::trigger_alignment_haptic();
        }
    } else if prox.distance > HAPTIC_EXIT_DISTANCE {
        LAST_HAPTIC_ACTIVE.store(false, Ordering::SeqCst);
    }

    let quantized = (prox.strength * 50.0).round() as i32; // 0.02 granularity
    let now = Instant::now();
    let should_emit = match LAST_PROXIMITY_STATE.lock() {
        Ok(mut guard) => {
            let emit = match *guard {
                None => true,
                Some((prev_side, prev_q, prev_t)) => {
                    if prev_side != prox.side || (prev_q == 0) != (quantized == 0) {
                        true
                    } else {
                        prev_q != quantized && now.duration_since(prev_t) >= PROXIMITY_EMIT_INTERVAL
                    }
                }
            };
            if emit {
                *guard = Some((prox.side, quantized, now));
            }
            emit
        }
        Err(_) => true,
    };

    if should_emit {
        let _ = app.emit_to(
            DRAWER_LABEL,
            EVENT_DOCK_PROXIMITY,
            DockProximityPayload {
                side: prox.side.as_str().to_string(),
                strength: prox.strength,
                snapped: false,
            },
        );
    }
}

/// Complete drawer drag under V3 edge-only magnetic docking:
/// - Within `<= 56.0` logical px of a safe outer edge: magnetically snaps flush (`0.18s`), sets
///   `docked = true`, persists `dock_side`, emits proximity `{ snapped: true }`, settings, & state.
/// - Farther than `56.0` logical px from every safe outer edge: enters Free-floating mode
///   (`docked = false`), gently clamping inside the current monitor's work area only if partially
///   offscreen so the drawer stays right where the user dropped it without ever jumping to an edge.
pub fn drawer_drag_end(app: &AppHandle) -> Result<DrawerStateDto, String> {
    if !DRAWER_DRAGGING.swap(false, Ordering::SeqCst) {
        return get_drawer_state(app);
    }
    LAST_HAPTIC_ACTIVE.store(false, Ordering::SeqCst);
    if let Ok(mut guard) = LAST_PROXIMITY_STATE.lock() {
        *guard = None;
    }

    let prefs = read_drawer_prefs(app);
    let state = app.state::<AppState>();
    let (previous_side, collapsed) = {
        let guard = state
            .drawer_state
            .lock()
            .map_err(|e| format!("drawer_state lock poisoned: {e}"))?;
        (
            DockSide::parse(&guard.dock_side).unwrap_or(DockSide::Right),
            guard.collapsed,
        )
    };

    let mut snapped = false;
    let mut resolved_side = previous_side;
    let mut proximity_side = previous_side;

    if let Some(window) = app.get_webview_window(DRAWER_LABEL) {
        platform::on_drawer_drag_end(&window);
        let monitors = collect_monitors(&window);
        if let Some(current_rect) = read_current_window_rect(&window) {
            let mode = if collapsed {
                DrawerSizeMode::Collapsed
            } else {
                DrawerSizeMode::Expanded
            };
            if !prefs.edge_dock_enabled {
                snapped = false;
                let (x, y) = clamp_floating_drawer_to_monitor(&monitors, current_rect);
                if (x - current_rect.x).abs() > 0.5 || (y - current_rect.y).abs() > 0.5 {
                    let _ = platform::set_window_frame_desktop(
                        &window,
                        x,
                        y,
                        current_rect.width,
                        current_rect.height,
                        Some(DRAG_SNAP_ANIMATION_SECS),
                    );
                }
            } else {
                match resolve_edge_only_drag_drop(
                    &monitors,
                    current_rect,
                    previous_side,
                    DOCK_PROXIMITY_THRESHOLD,
                ) {
                    DragDropResolution::Docked {
                        monitor_index,
                        side,
                    } => {
                        snapped = true;
                        resolved_side = side;
                        proximity_side = side;
                        if let Some(placement) = compute_drawer_rect_on_monitor_with_dims(
                            &monitors,
                            monitor_index,
                            side,
                            mode,
                            Some(current_rect),
                            prefs.dims,
                        ) {
                            let _ = apply_drawer_placement(
                                &window,
                                placement,
                                Some(DRAG_SNAP_ANIMATION_SECS),
                            );
                        } else {
                            let _ = snap_drawer_window(&window, side, collapsed);
                        }
                    }
                    DragDropResolution::Floating { x, y, nearest_side } => {
                        snapped = false;
                        proximity_side = nearest_side;
                        if (x - current_rect.x).abs() > 0.5 || (y - current_rect.y).abs() > 0.5 {
                            let _ = platform::set_window_frame_desktop(
                                &window,
                                x,
                                y,
                                current_rect.width,
                                current_rect.height,
                                Some(DRAG_SNAP_ANIMATION_SECS),
                            );
                        }
                    }
                }
            }
        }
    }

    let snapshot = {
        let mut guard = state
            .drawer_state
            .lock()
            .map_err(|e| format!("drawer_state lock poisoned: {e}"))?;
        guard.docked = snapped;
        if snapped {
            guard.dock_side = resolved_side.as_str().to_string();
        }
        guard.clone()
    };

    if snapped {
        if let Ok(updated_settings) = state.repo.update_settings(UpdateSettingsInput {
            dock_side: Some(resolved_side.as_str().to_string()),
            ..Default::default()
        }) {
            let _ = app.emit(EVENT_SETTINGS_CHANGED, &updated_settings);
        }
        let _ = app.emit_to(
            DRAWER_LABEL,
            EVENT_DOCK_PROXIMITY,
            DockProximityPayload {
                side: resolved_side.as_str().to_string(),
                strength: 1.0,
                snapped: true,
            },
        );
    } else {
        let _ = app.emit_to(
            DRAWER_LABEL,
            EVENT_DOCK_PROXIMITY,
            DockProximityPayload {
                side: proximity_side.as_str().to_string(),
                strength: 0.0,
                snapped: false,
            },
        );
    }

    if let Some(window) = app.get_webview_window(DRAWER_LABEL) {
        sync_drawer_hover_tracking(&window, &snapshot, prefs);
    }

    let _ = app.emit(EVENT_DRAWER_STATE, &snapshot);
    crate::window::pet::notify_zmemo_window_changed();
    Ok(snapshot)
}

/// Begin pointer-captured OS-cursor drawer resize along `"e"|"w"|"s"|"n"|"se"|"sw"|"ne"|"nw"`.
/// Zero SQLite writes; suspends Win10 Acrylic during resize to avoid DWM stutter.
pub fn drawer_resize_start(app: &AppHandle, edge: &str) -> Result<(), String> {
    let edge_norm = edge.trim().to_ascii_lowercase();
    if !is_valid_resize_edge(&edge_norm) {
        return Err(format!("invalid resize edge '{edge}'"));
    }

    let prefs = read_drawer_prefs(app);
    if prefs.size_locked {
        return Err("drawer size is locked".to_string());
    }

    let drawer_state = get_drawer_state(app)?;
    if drawer_state.collapsed {
        return Err("cannot resize collapsed drawer".to_string());
    }

    let window = app
        .get_webview_window(DRAWER_LABEL)
        .ok_or_else(|| "drawer window not found".to_string())?;
    let start_cursor = platform::get_cursor_logical_position()
        .ok_or_else(|| "failed to read OS cursor position".to_string())?;
    let initial_rect = read_current_window_rect(&window)
        .ok_or_else(|| "failed to read current drawer frame".to_string())?;
    let monitors = collect_monitors(&window);
    let monitor = find_preferred_monitor(&monitors, Some(initial_rect.center()))
        .and_then(|idx| monitors.get(idx).copied())
        .ok_or_else(|| "no active monitor found for drawer resize".to_string())?;

    let scale = if monitor.scale_factor > 0.0 {
        monitor.scale_factor
    } else {
        1.0
    };
    let dock_side = DockSide::parse(&drawer_state.dock_side).unwrap_or(DockSide::Right);
    let initial_logical_w = (initial_rect.width / scale)
        .round()
        .clamp(DRAWER_MIN_WIDTH, DRAWER_MAX_WIDTH);
    let initial_logical_h = (initial_rect.height / scale)
        .round()
        .clamp(DRAWER_MIN_HEIGHT, DRAWER_MAX_HEIGHT);

    if let Ok(mut guard) = RESIZE_STATE.lock() {
        *guard = Some(ActiveDrawerResize {
            edge: edge_norm,
            start_cursor,
            initial_rect,
            monitor,
            docked: drawer_state.docked,
            dock_side,
            current_logical_size: (initial_logical_w, initial_logical_h),
        });
    }
    DRAWER_RESIZING.store(true, Ordering::SeqCst);
    platform::on_drawer_drag_start(&window);
    Ok(())
}

fn apply_resize_frame(window: &WebviewWindow, rect: WindowRect) {
    #[cfg(target_os = "macos")]
    let _ = platform::set_window_frame_logical(
        window,
        rect.x,
        rect.y,
        rect.width,
        rect.height,
        None,
    );
    #[cfg(not(target_os = "macos"))]
    let _ = platform::set_window_frame_desktop(
        window,
        rect.x,
        rect.y,
        rect.width,
        rect.height,
        None,
    );
}

fn build_resize_persist_input(edge: &str, width: f64, height: f64) -> UpdateSettingsInput {
    let (persist_w, persist_h) = resize_edge_axes(edge);
    let final_w = width.round().clamp(DRAWER_MIN_WIDTH, DRAWER_MAX_WIDTH);
    let final_h = height.round().clamp(DRAWER_MIN_HEIGHT, DRAWER_MAX_HEIGHT);
    UpdateSettingsInput {
        drawer_width: persist_w.then_some(final_w),
        drawer_height: persist_h.then_some(final_h),
        ..Default::default()
    }
}

/// Pure-memory per-frame drawer resize driven by global OS cursor position.
/// ZERO SQLite reads or writes!
pub fn drawer_resize_move(app: &AppHandle) -> Result<DrawerSizeDto, String> {
    if !DRAWER_RESIZING.load(Ordering::Relaxed) {
        let dims = cached_drawer_prefs().dims;
        return Ok(DrawerSizeDto {
            width: dims.expanded_width,
            height: dims.expanded_height,
        });
    }

    let Some(active) = RESIZE_STATE.lock().ok().and_then(|g| g.clone()) else {
        let dims = cached_drawer_prefs().dims;
        return Ok(DrawerSizeDto {
            width: dims.expanded_width,
            height: dims.expanded_height,
        });
    };

    let Some((cursor_x, cursor_y)) = platform::get_cursor_logical_position() else {
        return Ok(DrawerSizeDto {
            width: active.current_logical_size.0,
            height: active.current_logical_size.1,
        });
    };

    let dx = cursor_x - active.start_cursor.0;
    let dy = cursor_y - active.start_cursor.1;
    let next_rect = compute_resized_drawer_rect(
        active.initial_rect,
        &active.monitor,
        &active.edge,
        dx,
        dy,
        active.docked,
        active.dock_side,
    );

    if let Some(window) = app.get_webview_window(DRAWER_LABEL) {
        apply_resize_frame(&window, next_rect);
    }

    let scale = if active.monitor.scale_factor > 0.0 {
        active.monitor.scale_factor
    } else {
        1.0
    };
    let logical_w = (next_rect.width / scale)
        .round()
        .clamp(DRAWER_MIN_WIDTH, DRAWER_MAX_WIDTH);
    let logical_h = (next_rect.height / scale)
        .round()
        .clamp(DRAWER_MIN_HEIGHT, DRAWER_MAX_HEIGHT);

    if let Ok(mut guard) = RESIZE_STATE.lock() {
        if let Some(st) = guard.as_mut() {
            st.current_logical_size = (logical_w, logical_h);
        }
    }

    crate::window::pet::notify_zmemo_window_moved();
    Ok(DrawerSizeDto {
        width: logical_w,
        height: logical_h,
    })
}

/// Complete drawer resize: samples OS cursor one final time so fast drag-release never drops the
/// trailing delta, restores Win10 Acrylic, updates cached dimensions, persists ONCE to SQLite
/// (only the axis/axes affected by `edge`), emits `EVENT_SETTINGS_CHANGED`, and returns the
/// updated `AppSettingsDto`.
pub fn drawer_resize_end(app: &AppHandle) -> Result<AppSettingsDto, String> {
    let active_snapshot = RESIZE_STATE.lock().ok().and_then(|g| g.clone());
    let final_logical_size = if let Some(ref active) = active_snapshot {
        if let Some((cursor_x, cursor_y)) = platform::get_cursor_logical_position() {
            let dx = cursor_x - active.start_cursor.0;
            let dy = cursor_y - active.start_cursor.1;
            let next_rect = compute_resized_drawer_rect(
                active.initial_rect,
                &active.monitor,
                &active.edge,
                dx,
                dy,
                active.docked,
                active.dock_side,
            );
            if let Some(window) = app.get_webview_window(DRAWER_LABEL) {
                apply_resize_frame(&window, next_rect);
            }
            let scale = if active.monitor.scale_factor > 0.0 {
                active.monitor.scale_factor
            } else {
                1.0
            };
            (
                (next_rect.width / scale)
                    .round()
                    .clamp(DRAWER_MIN_WIDTH, DRAWER_MAX_WIDTH),
                (next_rect.height / scale)
                    .round()
                    .clamp(DRAWER_MIN_HEIGHT, DRAWER_MAX_HEIGHT),
            )
        } else {
            active.current_logical_size
        }
    } else {
        (DRAWER_EXPANDED_WIDTH, DRAWER_EXPANDED_HEIGHT)
    };

    let was_resizing = DRAWER_RESIZING.swap(false, Ordering::SeqCst);
    let active = RESIZE_STATE.lock().ok().and_then(|mut g| g.take());

    if was_resizing {
        if let Some(window) = app.get_webview_window(DRAWER_LABEL) {
            platform::on_drawer_drag_end(&window);
        }
    }

    let state = app.state::<AppState>();
    let Some(active) = active else {
        return state.repo.get_settings();
    };

    let patch = build_resize_persist_input(&active.edge, final_logical_size.0, final_logical_size.1);
    if let Ok(mut guard) = DRAWER_PREFS.lock() {
        if let Some(w) = patch.drawer_width {
            guard.dims.expanded_width = w;
        }
        if let Some(h) = patch.drawer_height {
            guard.dims.expanded_height = h;
        }
    }
    DRAWER_PREFS_INITIALIZED.store(true, Ordering::Release);

    let updated = state.repo.update_settings(patch)?;

    let _ = app.emit(EVENT_SETTINGS_CHANGED, &updated);
    crate::window::pet::notify_zmemo_window_changed();
    Ok(updated)
}

/// Synchronize runtime drawer cache, dimensions, edge-dock mode, collapsed strip width, and
/// always-on-top level from `AppSettingsDto` (called on startup and on every `update_settings`).
pub fn sync_drawer_from_settings(app: &AppHandle, settings: &AppSettingsDto) {
    let new_dims = DrawerDimensions::clamped(
        settings.drawer_width,
        settings.drawer_height,
        settings.drawer_collapsed_width as f64,
    );
    let new_prefs = DrawerRuntimePrefs {
        dims: new_dims,
        size_locked: settings.drawer_size_locked,
        always_on_top: settings.drawer_always_on_top,
        edge_dock_enabled: settings.drawer_edge_dock_enabled,
        drawer_opacity: settings.drawer_opacity,
        show_in_dock_or_taskbar: settings.show_in_dock_or_taskbar,
    };

    let was_initialized = DRAWER_PREFS_INITIALIZED.swap(true, Ordering::SeqCst);
    if !was_initialized {
        DRAWER_OPACITY_VIBRANCY_SUPPRESSED.store(settings.drawer_opacity < 100, Ordering::SeqCst);
    }
    let prev_prefs = if let Ok(mut guard) = DRAWER_PREFS.lock() {
        let prev = *guard;
        *guard = new_prefs;
        prev
    } else {
        DrawerRuntimePrefs::default()
    };

    let Some(state) = app.try_state::<AppState>() else {
        return;
    };

    let edge_dock_re_enabled =
        was_initialized && !prev_prefs.edge_dock_enabled && settings.drawer_edge_dock_enabled;
    let saved_side = DockSide::parse(&settings.dock_side).unwrap_or(DockSide::Right);

    let mut state_changed = false;
    let mut auto_expanded_from_collapsed = false;
    let mut re_docked_on_enable = false;
    let snapshot = {
        let Ok(mut guard) = state.drawer_state.lock() else {
            return;
        };
        if !settings.drawer_edge_dock_enabled {
            if guard.collapsed && guard.docked {
                guard.collapsed = false;
                guard.docked = false;
                guard.sleeping = false;
                auto_expanded_from_collapsed = true;
                state_changed = true;
            } else if guard.docked {
                guard.docked = false;
                state_changed = true;
            }
        } else if edge_dock_re_enabled {
            if !guard.docked || guard.dock_side != saved_side.as_str() {
                guard.docked = true;
                guard.dock_side = saved_side.as_str().to_string();
                re_docked_on_enable = true;
                state_changed = true;
            }
        }
        guard.clone()
    };

    let side = DockSide::parse(&snapshot.dock_side).unwrap_or(DockSide::Right);
    let dims_expanded_changed = was_initialized
        && ((prev_prefs.dims.expanded_width - new_dims.expanded_width).abs() > 0.5
            || (prev_prefs.dims.expanded_height - new_dims.expanded_height).abs() > 0.5);
    let collapsed_width_changed = was_initialized
        && (prev_prefs.dims.collapsed_width - new_dims.collapsed_width).abs() > 0.1;

    if let Some(window) = app.get_webview_window(DRAWER_LABEL) {
        if auto_expanded_from_collapsed {
            DRAWER_PEEKING.store(false, Ordering::SeqCst);
            let monitors = collect_monitors(&window);
            let current_rect = read_current_window_rect(&window);
            if let Some(placement) = compute_drawer_rect_for_mode_with_dims(
                &monitors,
                side,
                DrawerSizeMode::Expanded,
                current_rect,
                new_dims,
            ) {
                let _ = apply_drawer_placement(&window, placement, None);
            }
            reveal_drawer_vibrancy(&window, &settings.skin_id);
            let _ = window.show();
            let _ = window.unminimize();
        } else if re_docked_on_enable {
            DRAWER_PEEKING.store(false, Ordering::SeqCst);
            let monitors = collect_monitors(&window);
            let current_rect = read_current_window_rect(&window);
            let mode = if snapshot.collapsed {
                DrawerSizeMode::Collapsed
            } else {
                DrawerSizeMode::Expanded
            };
            if let Some(placement) =
                compute_drawer_rect_for_mode_with_dims(&monitors, side, mode, current_rect, new_dims)
            {
                let _ = apply_drawer_placement(&window, placement, Some(DRAG_SNAP_ANIMATION_SECS));
            } else {
                let _ = snap_drawer_window(&window, side, snapshot.collapsed);
            }
        } else if snapshot.collapsed {
            if collapsed_width_changed && !DRAWER_PEEKING.load(Ordering::Relaxed) {
                let _ = snap_drawer_window_mode(&window, side, DrawerSizeMode::Collapsed);
            }
        } else if dims_expanded_changed {
            let monitors = collect_monitors(&window);
            let current_rect = read_current_window_rect(&window);
            if snapshot.docked {
                if let Some(placement) = compute_drawer_rect_for_mode_with_dims(
                    &monitors,
                    side,
                    DrawerSizeMode::Expanded,
                    current_rect,
                    new_dims,
                ) {
                    let _ =
                        apply_drawer_placement(&window, placement, Some(DRAG_SNAP_ANIMATION_SECS));
                }
            } else if let Some(cur) = current_rect {
                let target =
                    compute_floating_drawer_resize_on_current_monitor(&monitors, cur, new_dims);
                let _ = platform::set_window_frame_desktop(
                    &window,
                    target.x,
                    target.y,
                    target.width,
                    target.height,
                    Some(DRAG_SNAP_ANIMATION_SECS),
                );
            }
            crate::window::pet::notify_zmemo_window_changed();
        }

        if settings.drawer_opacity >= 100
            && DRAWER_OPACITY_VIBRANCY_SUPPRESSED.swap(false, Ordering::SeqCst)
            && !snapshot.collapsed
        {
            set_drawer_vibrancy_enabled(&window, true, &settings.skin_id);
        }

        platform::sync_drawer_taskbar_style(
            &window,
            snapshot.collapsed,
            settings.show_in_dock_or_taskbar,
        );
        apply_drawer_always_on_top(&window, snapshot.collapsed, settings.drawer_always_on_top);
        if auto_expanded_from_collapsed && !settings.drawer_always_on_top {
            platform::raise_window_above_foreground(&window);
        }
        sync_drawer_hover_tracking(&window, &snapshot, new_prefs);
    }

    if state_changed {
        let _ = app.emit(EVENT_DRAWER_STATE, &snapshot);
        if auto_expanded_from_collapsed {
            crate::window::pet::sync_inwindow_pet_host(app, "sync");
        }
        crate::window::pet::notify_zmemo_window_changed();
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum DrawerDisplayRecoveryTarget {
    NoOp,
    Docked(ResolvedDrawerPlacement),
    Floating(WindowRect),
}

fn compute_drawer_display_recovery_target(
    monitors: &[MonitorRect],
    snapshot: &DrawerStateDto,
    prefs: DrawerRuntimePrefs,
    peeking: bool,
    current_rect: Option<WindowRect>,
) -> DrawerDisplayRecoveryTarget {
    if monitors.is_empty() {
        return DrawerDisplayRecoveryTarget::NoOp;
    }
    if snapshot.collapsed && !prefs.edge_dock_enabled {
        return DrawerDisplayRecoveryTarget::NoOp;
    }
    if snapshot.docked && prefs.edge_dock_enabled {
        let side = DockSide::parse(&snapshot.dock_side).unwrap_or(DockSide::Right);
        let mode = if snapshot.collapsed {
            if peeking {
                DrawerSizeMode::Peek
            } else {
                DrawerSizeMode::Collapsed
            }
        } else {
            DrawerSizeMode::Expanded
        };
        let Some(placement) =
            compute_drawer_rect_for_mode_with_dims(monitors, side, mode, current_rect, prefs.dims)
        else {
            return DrawerDisplayRecoveryTarget::NoOp;
        };
        if let Some(cur) = current_rect {
            #[cfg(target_os = "macos")]
            let (target_w, target_h) = (placement.logical_width, placement.logical_height);
            #[cfg(not(target_os = "macos"))]
            let (target_w, target_h) = (
                placement.physical_width as f64,
                placement.physical_height as f64,
            );
            if (cur.x - placement.physical_x as f64).abs() < 0.5
                && (cur.y - placement.physical_y as f64).abs() < 0.5
                && (cur.width - target_w).abs() < 0.5
                && (cur.height - target_h).abs() < 0.5
            {
                return DrawerDisplayRecoveryTarget::NoOp;
            }
        }
        return DrawerDisplayRecoveryTarget::Docked(placement);
    }

    let Some(cur) = current_rect else {
        return DrawerDisplayRecoveryTarget::NoOp;
    };
    let target = compute_floating_drawer_resize_on_current_monitor(monitors, cur, prefs.dims);
    if (cur.x - target.x).abs() < 0.5
        && (cur.y - target.y).abs() < 0.5
        && (cur.width - target.width).abs() < 0.5
        && (cur.height - target.height).abs() < 0.5
    {
        return DrawerDisplayRecoveryTarget::NoOp;
    }
    DrawerDisplayRecoveryTarget::Floating(target)
}

/// Safely re-snap a docked drawer (avoiding inter-monitor seams) or clamp a visible floating
/// drawer back into monitor work areas after display hotplug / resolution / DPI changes.
/// Never interrupts active dragging/resizing, never touches hidden-in-place drawers, and never
/// steals focus.
pub fn recover_drawer_after_display_change(app: &AppHandle) {
    if DRAWER_DRAGGING.load(Ordering::Relaxed) || DRAWER_RESIZING.load(Ordering::Relaxed) {
        return;
    }
    let Ok(snapshot) = get_drawer_state(app) else {
        return;
    };
    let prefs = read_drawer_prefs(app);
    if snapshot.collapsed && !prefs.edge_dock_enabled {
        return;
    }
    let Some(window) = app.get_webview_window(DRAWER_LABEL) else {
        return;
    };
    if window.is_minimized().unwrap_or(false) || !window.is_visible().unwrap_or(false) {
        return;
    }

    let monitors = collect_monitors(&window);
    let current_rect = read_current_window_rect(&window);
    let peeking = DRAWER_PEEKING.load(Ordering::Relaxed);

    match compute_drawer_display_recovery_target(&monitors, &snapshot, prefs, peeking, current_rect)
    {
        DrawerDisplayRecoveryTarget::NoOp => {}
        DrawerDisplayRecoveryTarget::Docked(placement) => {
            if let Err(err) = apply_drawer_placement(&window, placement, None) {
                crate::diagnostics::record_log("WARN", "drawer", err);
            } else {
                crate::window::pet::notify_zmemo_window_changed();
            }
        }
        DrawerDisplayRecoveryTarget::Floating(target) => {
            if let Err(err) = platform::set_window_frame_desktop(
                &window,
                target.x,
                target.y,
                target.width,
                target.height,
                None,
            ) {
                crate::diagnostics::record_log("WARN", "drawer", err);
            } else {
                crate::window::pet::notify_zmemo_window_changed();
            }
        }
    }
}

pub fn sync_drawer_dock_side_from_settings(app: &AppHandle, side_str: &str) {
    let Ok(side) = DockSide::parse(side_str) else {
        return;
    };
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let edge_dock_enabled = cached_drawer_prefs().edge_dock_enabled;
    let snapshot = {
        let Ok(mut guard) = state.drawer_state.lock() else {
            return;
        };
        if !edge_dock_enabled {
            if guard.dock_side == side.as_str() {
                return;
            }
            guard.dock_side = side.as_str().to_string();
            guard.clone()
        } else {
            if guard.dock_side == side.as_str() && guard.docked {
                return;
            }
            guard.docked = true;
            guard.dock_side = side.as_str().to_string();
            guard.clone()
        }
    };

    if edge_dock_enabled {
        DRAWER_PEEKING.store(false, Ordering::SeqCst);
        if let Some(window) = app.get_webview_window(DRAWER_LABEL) {
            let _ = snap_drawer_window(&window, side, snapshot.collapsed);
            sync_drawer_hover_tracking(&window, &snapshot, cached_drawer_prefs());
        }
    }
    let _ = app.emit(EVENT_DRAWER_STATE, &snapshot);
}

/// Parse and validate a global shortcut string without touching OS registrations.
pub fn parse_global_shortcut(shortcut_str: &str) -> Result<Option<Shortcut>, String> {
    let trimmed = shortcut_str.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    trimmed
        .parse::<Shortcut>()
        .map(Some)
        .map_err(|e| format!("快捷键格式无效 '{trimmed}'：{e}"))
}

fn register_parsed_drawer_shortcut(
    app: &AppHandle,
    parsed: Shortcut,
    raw: &str,
) -> Result<(), String> {
    let manager = app.global_shortcut();
    manager
        .on_shortcut(parsed, |app_handle, _shortcut, event| {
            if event.state() == ShortcutState::Pressed {
                let _ = toggle_drawer(app_handle);
            }
        })
        .map_err(|e| format!("无法注册全局呼出快捷键 '{raw}'（可能已被其他程序占用）：{e}"))
}

fn register_parsed_click_through_shortcut(
    app: &AppHandle,
    parsed: Shortcut,
    raw: &str,
) -> Result<(), String> {
    let manager = app.global_shortcut();
    manager
        .on_shortcut(parsed, |app_handle, _shortcut, event| {
            if event.state() == ShortcutState::Pressed {
                let _ = crate::window::sticky::toggle_all_click_through_windows(app_handle);
            }
        })
        .map_err(|e| format!("无法注册一键穿透快捷键 '{raw}'（可能已被其他程序占用）：{e}"))
}

fn register_parsed_clipboard_capture_shortcut(
    app: &AppHandle,
    parsed: Shortcut,
    raw: &str,
) -> Result<(), String> {
    let manager = app.global_shortcut();
    manager
        .on_shortcut(parsed, |app_handle, _shortcut, event| {
            if event.state() == ShortcutState::Pressed {
                crate::commands::notes::capture_clipboard_from_shortcut(app_handle);
            }
        })
        .map_err(|e| format!("无法注册剪贴板速记快捷键 '{raw}'（可能已被其他程序占用）：{e}"))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParsedAppShortcuts {
    pub drawer: Option<Shortcut>,
    pub click_through: Option<Shortcut>,
    pub clipboard_capture: Option<Shortcut>,
}

/// Validate syntax and uniqueness across all 3 global shortcuts without touching OS registrations.
pub fn validate_and_parse_app_shortcuts(
    drawer_shortcut: &str,
    click_through_shortcut: &str,
    clipboard_capture_shortcut: &str,
) -> Result<ParsedAppShortcuts, String> {
    validate_distinct_shortcut_strings(&[
        drawer_shortcut,
        click_through_shortcut,
        clipboard_capture_shortcut,
    ])?;

    let drawer = parse_global_shortcut(drawer_shortcut)?;
    let click_through = parse_global_shortcut(click_through_shortcut)?;
    let clipboard_capture = parse_global_shortcut(clipboard_capture_shortcut)?;

    if let (Some(a), Some(b)) = (drawer, click_through) {
        if a == b {
            return Err(ERR_SHORTCUT_CONFLICT.to_string());
        }
    }
    if let (Some(a), Some(b)) = (drawer, clipboard_capture) {
        if a == b {
            return Err(ERR_SHORTCUT_CONFLICT.to_string());
        }
    }
    if let (Some(a), Some(b)) = (click_through, clipboard_capture) {
        if a == b {
            return Err(ERR_SHORTCUT_CONFLICT.to_string());
        }
    }

    Ok(ParsedAppShortcuts {
        drawer,
        click_through,
        clipboard_capture,
    })
}

/// Register all 3 global shortcuts (drawer toggle, click-through toggle, clipboard capture) on
/// startup. Each shortcut is registered independently so an OS conflict on one does not break others.
pub fn apply_app_shortcuts_on_startup(
    app: &AppHandle,
    drawer_shortcut: &str,
    click_through_shortcut: &str,
    clipboard_capture_shortcut: &str,
) -> Vec<String> {
    let mut warnings = Vec::new();
    let manager = app.global_shortcut();
    let _ = manager.unregister_all();

    let parsed_drawer = match parse_global_shortcut(drawer_shortcut) {
        Ok(s) => s,
        Err(err) => {
            warnings.push(err);
            None
        }
    };
    let parsed_ct = match parse_global_shortcut(click_through_shortcut) {
        Ok(s) => s,
        Err(err) => {
            warnings.push(err);
            None
        }
    };
    let parsed_clip = match parse_global_shortcut(clipboard_capture_shortcut) {
        Ok(s) => s,
        Err(err) => {
            warnings.push(err);
            None
        }
    };

    let mut registered: Vec<Shortcut> = Vec::with_capacity(3);

    if let Some(shortcut) = parsed_drawer {
        if let Err(err) = register_parsed_drawer_shortcut(app, shortcut, drawer_shortcut.trim()) {
            warnings.push(err);
        } else {
            registered.push(shortcut);
        }
    }

    if let Some(ct_shortcut) = parsed_ct {
        if registered.contains(&ct_shortcut) {
            warnings.push(format!("{ERR_SHORTCUT_CONFLICT}，已跳过注册一键穿透快捷键"));
        } else if let Err(err) =
            register_parsed_click_through_shortcut(app, ct_shortcut, click_through_shortcut.trim())
        {
            warnings.push(err);
        } else {
            registered.push(ct_shortcut);
        }
    }

    if let Some(clip_shortcut) = parsed_clip {
        if registered.contains(&clip_shortcut) {
            warnings.push(format!("{ERR_SHORTCUT_CONFLICT}，已跳过注册剪贴板速记快捷键"));
        } else if let Err(err) = register_parsed_clipboard_capture_shortcut(
            app,
            clip_shortcut,
            clipboard_capture_shortcut.trim(),
        ) {
            warnings.push(err);
        }
    }

    warnings
}

/// Atomically replace all 3 global shortcuts, validating syntax & collision upfront and rolling
/// back to `(prev_drawer, prev_click_through, prev_clipboard_capture)` if OS registration fails.
pub fn replace_app_shortcuts(
    app: &AppHandle,
    new_drawer: &str,
    new_click_through: &str,
    new_clipboard_capture: &str,
    prev_drawer: &str,
    prev_click_through: &str,
    prev_clipboard_capture: &str,
) -> Result<(), String> {
    let parsed_new = validate_and_parse_app_shortcuts(
        new_drawer,
        new_click_through,
        new_clipboard_capture,
    )?;

    let parsed_prev_drawer = parse_global_shortcut(prev_drawer).ok().flatten();
    let parsed_prev_ct = parse_global_shortcut(prev_click_through).ok().flatten();
    let parsed_prev_clip = parse_global_shortcut(prev_clipboard_capture).ok().flatten();

    let manager = app.global_shortcut();
    let _ = manager.unregister_all();

    let rollback = |mgr: &tauri_plugin_global_shortcut::GlobalShortcut<tauri::Wry>| {
        let _ = mgr.unregister_all();
        let mut restored: Vec<Shortcut> = Vec::with_capacity(3);
        if let Some(prev) = parsed_prev_drawer {
            if register_parsed_drawer_shortcut(app, prev, prev_drawer.trim()).is_ok() {
                restored.push(prev);
            }
        }
        if let Some(prev_ct) = parsed_prev_ct {
            if !restored.contains(&prev_ct)
                && register_parsed_click_through_shortcut(app, prev_ct, prev_click_through.trim())
                    .is_ok()
            {
                restored.push(prev_ct);
            }
        }
        if let Some(prev_clip) = parsed_prev_clip {
            if !restored.contains(&prev_clip) {
                let _ = register_parsed_clipboard_capture_shortcut(
                    app,
                    prev_clip,
                    prev_clipboard_capture.trim(),
                );
            }
        }
    };

    if let Some(shortcut) = parsed_new.drawer {
        if let Err(err) = register_parsed_drawer_shortcut(app, shortcut, new_drawer.trim()) {
            rollback(manager);
            return Err(err);
        }
    }

    if let Some(ct_shortcut) = parsed_new.click_through {
        if let Err(err) =
            register_parsed_click_through_shortcut(app, ct_shortcut, new_click_through.trim())
        {
            rollback(manager);
            return Err(err);
        }
    }

    if let Some(clip_shortcut) = parsed_new.clipboard_capture {
        if let Err(err) = register_parsed_clipboard_capture_shortcut(
            app,
            clip_shortcut,
            new_clipboard_capture.trim(),
        ) {
            rollback(manager);
            return Err(err);
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drag_anchor_clamps_invalid_and_out_of_bounds_values() {
        assert_eq!(clamp_drag_anchor(-20.0, 999.0), (0.0, DRAWER_EXPANDED_HEIGHT));
        assert_eq!(
            clamp_drag_anchor(f64::NAN, f64::INFINITY),
            (DRAWER_EXPANDED_WIDTH * 0.5, 24.0)
        );
        assert_eq!(clamp_drag_anchor(120.0, 28.0), (120.0, 28.0));

        let custom = DrawerDimensions::clamped(520.0, 740.0, 10.0);
        assert_eq!(clamp_drag_anchor_with_dims(600.0, 900.0, custom), (520.0, 740.0));
        assert_eq!(
            clamp_drag_anchor_with_dims(f64::NAN, f64::NAN, custom),
            (260.0, 24.0)
        );
    }

    #[test]
    fn global_shortcut_parser_accepts_valid_and_empty_and_rejects_malformed() {
        assert!(parse_global_shortcut("").unwrap().is_none());
        assert!(parse_global_shortcut("   ").unwrap().is_none());
        assert!(parse_global_shortcut("Alt+`").unwrap().is_some());
        assert!(parse_global_shortcut("Alt+Space").unwrap().is_some());
        assert!(parse_global_shortcut("Ctrl+Shift+M").unwrap().is_some());
        assert!(parse_global_shortcut("NotAModifier+Space").is_err());
    }

    #[test]
    fn validate_and_parse_app_shortcuts_detects_conflicts_and_allows_empty() {
        // Default 3 distinct shortcuts succeed
        let ok = validate_and_parse_app_shortcuts("Alt+`", "Alt+Shift+P", "Alt+Shift+V")
            .expect("3 distinct defaults");
        assert!(ok.drawer.is_some());
        assert!(ok.click_through.is_some());
        assert!(ok.clipboard_capture.is_some());

        // Multiple empty/disabled shortcuts are allowed without conflict
        let all_empty = validate_and_parse_app_shortcuts("", "  ", "").expect("all empty ok");
        assert!(all_empty.drawer.is_none());
        assert!(all_empty.click_through.is_none());
        assert!(all_empty.clipboard_capture.is_none());

        // Exact & case-insensitive duplicates across any pair are rejected
        assert_eq!(
            validate_and_parse_app_shortcuts("Alt+`", "Alt+Shift+P", "alt+`").unwrap_err(),
            ERR_SHORTCUT_CONFLICT
        );
        assert_eq!(
            validate_and_parse_app_shortcuts("Alt+`", "Alt+Shift+P", "ALT+SHIFT+p").unwrap_err(),
            ERR_SHORTCUT_CONFLICT
        );
        assert_eq!(
            validate_and_parse_app_shortcuts("Alt+Shift+P", "Alt+Shift+P", "Alt+Shift+V")
                .unwrap_err(),
            ERR_SHORTCUT_CONFLICT
        );

        // Equivalent modifier ordering (e.g. Shift+Alt+V vs Alt+Shift+V) is also caught via parsed Shortcut equality
        assert_eq!(
            validate_and_parse_app_shortcuts("Alt+`", "Shift+Alt+V", "Alt+Shift+V").unwrap_err(),
            ERR_SHORTCUT_CONFLICT
        );

        // Malformed syntax fails before OS registration
        assert!(validate_and_parse_app_shortcuts("Alt+`", "Alt+Shift+P", "BadMod+V").is_err());
    }

    #[test]
    fn drawer_hover_tracking_gating_stops_timer_when_hidden_or_floating_opaque() {
        // Hidden (HideInPlace) -> always disabled (0 wakeups)
        assert!(!drawer_hover_tracking_needed(true, true, false, false, 100));
        assert!(!drawer_hover_tracking_needed(true, true, false, false, 60));

        // Expanded + floating + opaque -> disabled (0 wakeups)
        assert!(!drawer_hover_tracking_needed(false, false, false, false, 100));

        // Expanded + floating + translucent -> enabled (hover-restore opacity)
        assert!(drawer_hover_tracking_needed(false, false, false, false, 80));

        // Collapsed + docked, peeking, or expanded + docked -> enabled
        assert!(drawer_hover_tracking_needed(false, true, true, false, 100));
        assert!(drawer_hover_tracking_needed(false, true, true, true, 100));
        assert!(drawer_hover_tracking_needed(false, false, true, false, 100));
    }

    #[test]
    fn resize_persist_input_masks_single_axis_vs_corner_edges() {
        use crate::db::NoteRepository;

        // Horizontal-only edges persist width only and preserve saved height (e.g. 920px saved on 4K)
        for edge in ["e", "w", "E", "W"] {
            let patch = build_resize_persist_input(edge, 480.0, 664.0);
            assert_eq!(patch.drawer_width, Some(480.0));
            assert_eq!(patch.drawer_height, None);
        }

        // Vertical-only edges persist height only and preserve saved width
        for edge in ["n", "s", "N", "S"] {
            let patch = build_resize_persist_input(edge, 420.0, 720.0);
            assert_eq!(patch.drawer_width, None);
            assert_eq!(patch.drawer_height, Some(720.0));
        }

        // Corner edges persist both width and height (with clamping)
        for edge in ["ne", "nw", "se", "sw", "SE"] {
            let patch = build_resize_persist_input(edge, 510.4, 780.6);
            assert_eq!(patch.drawer_width, Some(510.0));
            assert_eq!(patch.drawer_height, Some(781.0));
        }

        // End-to-end persistence check: dragging "w" on a small laptop screen keeps saved 920px height intact
        let repo = NoteRepository::open_in_memory().expect("in-memory repo");
        repo.update_settings(UpdateSettingsInput {
            drawer_width: Some(400.0),
            drawer_height: Some(920.0),
            ..Default::default()
        })
        .expect("seed 4K saved size");

        let updated = repo
            .update_settings(build_resize_persist_input("w", 520.0, 664.0))
            .expect("apply horizontal-only resize patch");
        assert_eq!(updated.drawer_width, 520.0);
        assert_eq!(updated.drawer_height, 920.0);
    }

    #[test]
    fn disabled_edge_dock_collapses_in_place_and_expands_floating_without_snapping() {
        let mut state = DrawerStateDto {
            collapsed: false,
            pinned: false,
            docked: false,
            dock_side: "left".to_string(),
            sleeping: false,
        };

        // Collapsing while edge_dock_enabled == false hides in place:
        // docked remains false, dock_side is NOT overwritten to Right, sleeping becomes true.
        let mode = apply_collapse_state_transition(&mut state, false, DockSide::Right);
        assert_eq!(mode, CollapseMode::HideInPlace);
        assert!(state.collapsed);
        assert!(!state.docked);
        assert!(state.sleeping);
        assert_eq!(state.dock_side, "left");

        // Expanding while edge_dock_enabled == false stays floating (no edge snap) and keeps docked=false.
        let (was_collapsed, stay_floating) = apply_expand_state_transition(&mut state, false);
        assert!(was_collapsed);
        assert!(stay_floating);
        assert!(!state.collapsed);
        assert!(!state.docked);
        assert!(!state.sleeping);
        assert_eq!(state.dock_side, "left");

        // Offscreen floating rect (e.g. unplugged monitor) clamps back inside visible monitor on expand.
        let monitors = vec![MonitorRect::simple(0.0, 0.0, 1920.0, 1080.0, true)];
        let offscreen = WindowRect {
            x: 2400.0,
            y: 1200.0,
            width: 348.0,
            height: 580.0,
        };
        let (cx, cy) = clamp_floating_drawer_to_monitor(&monitors, offscreen);
        assert_eq!(cx, 1920.0 - 348.0);
        assert_eq!(cy, 1080.0 - 580.0);

        // Contrast: when edge_dock_enabled == true, collapse docks to resolved side and expand re-snaps.
        let docked_mode = apply_collapse_state_transition(&mut state, true, DockSide::Right);
        assert_eq!(docked_mode, CollapseMode::EdgeDock);
        assert!(state.collapsed);
        assert!(state.docked);
        assert_eq!(state.dock_side, "right");

        let (was_collapsed_docked, stay_floating_docked) =
            apply_expand_state_transition(&mut state, true);
        assert!(was_collapsed_docked);
        assert!(!stay_floating_docked);
        assert!(!state.collapsed);
        assert!(state.docked);
    }

    #[test]
    fn seed_initial_vibrancy_suppression_tracks_dimmed_opacity_at_boot() {
        seed_initial_vibrancy_suppression(true);
        assert!(is_drawer_vibrancy_suppressed());
        seed_initial_vibrancy_suppression(false);
        assert!(!is_drawer_vibrancy_suppressed());
    }

    #[test]
    fn drawer_display_recovery_resnaps_docked_avoids_seams_and_clamps_floating() {
        let primary = MonitorRect::simple(0.0, 0.0, 1920.0, 1080.0, true);
        let right_ext = MonitorRect::simple(1920.0, 0.0, 1920.0, 1080.0, false);
        let prefs = DrawerRuntimePrefs::default();

        // 1. Docked collapsed strip stranded on unplugged right monitor -> re-snaps to primary right outer edge
        let docked_collapsed = DrawerStateDto {
            collapsed: true,
            pinned: false,
            docked: true,
            dock_side: "right".to_string(),
            sleeping: true,
        };
        let stranded_strip = WindowRect {
            x: 3834.0,
            y: 472.0,
            width: DRAWER_COLLAPSED_WIDTH,
            height: 136.0,
        };
        let recovered_dock = compute_drawer_display_recovery_target(
            &[primary],
            &docked_collapsed,
            prefs,
            false,
            Some(stranded_strip),
        );
        match recovered_dock {
            DrawerDisplayRecoveryTarget::Docked(p) => {
                assert_eq!(p.monitor_index, 0);
                assert_eq!(p.physical_x, (1920.0 - DRAWER_COLLAPSED_WIDTH) as i32);
            }
            other => panic!("expected Docked recovery, got {other:?}"),
        }

        // 2. New monitor plugged in to the right of primary -> drawer previously on primary's right
        //    seam re-snaps onto the new unobstructed outer right edge of right_ext!
        let seam_strip = WindowRect {
            x: 1920.0 - DRAWER_COLLAPSED_WIDTH,
            y: 472.0,
            width: DRAWER_COLLAPSED_WIDTH,
            height: 136.0,
        };
        let seam_recovered = compute_drawer_display_recovery_target(
            &[primary, right_ext],
            &docked_collapsed,
            prefs,
            false,
            Some(seam_strip),
        );
        match seam_recovered {
            DrawerDisplayRecoveryTarget::Docked(p) => {
                assert_eq!(p.monitor_index, 1);
                assert_eq!(p.physical_x, (3840.0 - DRAWER_COLLAPSED_WIDTH) as i32);
            }
            other => panic!("expected seam-safe Docked recovery, got {other:?}"),
        }

        // 3. Visible floating drawer offscreen after unplug -> clamps back into primary work area
        let floating_state = DrawerStateDto {
            collapsed: false,
            pinned: false,
            docked: false,
            dock_side: "right".to_string(),
            sleeping: false,
        };
        let offscreen_floating = WindowRect {
            x: 2400.0,
            y: 900.0,
            width: DRAWER_EXPANDED_WIDTH,
            height: DRAWER_EXPANDED_HEIGHT,
        };
        let recovered_floating = compute_drawer_display_recovery_target(
            &[primary],
            &floating_state,
            prefs,
            false,
            Some(offscreen_floating),
        );
        match recovered_floating {
            DrawerDisplayRecoveryTarget::Floating(r) => {
                assert_eq!(r.x, 1920.0 - DRAWER_EXPANDED_WIDTH);
                assert_eq!(r.y, 1080.0 - DRAWER_EXPANDED_HEIGHT);
            }
            other => panic!("expected Floating recovery, got {other:?}"),
        }

        // 4. Floating drawer already cleanly inside monitor -> NoOp
        let valid_floating = WindowRect {
            x: 500.0,
            y: 200.0,
            width: DRAWER_EXPANDED_WIDTH,
            height: DRAWER_EXPANDED_HEIGHT,
        };
        assert_eq!(
            compute_drawer_display_recovery_target(
                &[primary],
                &floating_state,
                prefs,
                false,
                Some(valid_floating),
            ),
            DrawerDisplayRecoveryTarget::NoOp
        );

        // 5. Hidden-in-place drawer (collapsed + edge_dock_enabled=false) -> NoOp
        let hidden_prefs = DrawerRuntimePrefs {
            edge_dock_enabled: false,
            ..prefs
        };
        let hidden_state = DrawerStateDto {
            collapsed: true,
            pinned: false,
            docked: false,
            dock_side: "right".to_string(),
            sleeping: true,
        };
        assert_eq!(
            compute_drawer_display_recovery_target(
                &[primary],
                &hidden_state,
                hidden_prefs,
                false,
                Some(offscreen_floating),
            ),
            DrawerDisplayRecoveryTarget::NoOp
        );
    }
}
