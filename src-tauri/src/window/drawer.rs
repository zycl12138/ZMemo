use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter, Manager, Monitor, WebviewWindow};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

use crate::db::{DockProximityPayload, DrawerStateDto, UpdateSettingsInput};
use crate::platform;
use crate::state::AppState;
use crate::window::geometry::{
    compute_dock_proximity, compute_drawer_rect_for_mode, compute_drawer_rect_on_monitor,
    resolve_cursor_expand_dock, resolve_drag_drop_dock, resolve_edge_only_drag_drop, DockSide,
    DragDropResolution, DrawerSizeMode, MonitorRect, ResolvedDrawerPlacement, WindowRect,
    DOCK_PROXIMITY_THRESHOLD, DRAWER_EXPANDED_HEIGHT, DRAWER_EXPANDED_WIDTH,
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

static DRAWER_PEEKING: AtomicBool = AtomicBool::new(false);
static DRAWER_DRAGGING: AtomicBool = AtomicBool::new(false);
static LAST_HAPTIC_ACTIVE: AtomicBool = AtomicBool::new(false);
static LAST_PROXIMITY_STATE: Mutex<Option<(DockSide, i32, Instant)>> = Mutex::new(None);
static DRAG_ANCHOR: Mutex<(f64, f64)> = Mutex::new((DRAWER_EXPANDED_WIDTH * 0.5, 24.0));

pub fn is_drawer_dragging() -> bool {
    DRAWER_DRAGGING.load(Ordering::Relaxed)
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
fn reveal_drawer_vibrancy(window: &WebviewWindow, skin_id: &str) {
    #[cfg(target_os = "macos")]
    platform::macos::reveal_vibrancy_for_skin(window, skin_id);
    #[cfg(not(target_os = "macos"))]
    set_drawer_vibrancy_enabled(window, true, skin_id);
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
    let Some(placement) = compute_drawer_rect_for_mode(&monitors, side, mode, current_rect) else {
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

/// Expand the drawer on its current monitor (used when hovering the collapsed edge strip).
/// When the drawer is already expanded and freely floating (`!collapsed && !docked`), shows and
/// focuses it in place without snapping to an edge.
pub fn drawer_expand(app: &AppHandle) -> Result<DrawerStateDto, String> {
    DRAWER_PEEKING.store(false, Ordering::SeqCst);
    let state = app.state::<AppState>();
    let (snapshot, was_collapsed, stay_floating) = {
        let mut guard = state
            .drawer_state
            .lock()
            .map_err(|e| format!("drawer_state lock poisoned: {e}"))?;
        let was_collapsed = guard.collapsed;
        let stay_floating = !was_collapsed && !guard.docked;
        guard.collapsed = false;
        guard.sleeping = false;
        if was_collapsed {
            guard.docked = true;
        }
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
        }
        if was_collapsed {
            reveal_drawer_vibrancy(&window, &skin_id);
        } else {
            set_drawer_vibrancy_enabled(&window, true, &skin_id);
        }
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }

    let _ = app.emit(EVENT_DRAWER_STATE, &snapshot);
    crate::window::pet::sync_inwindow_pet_host(app, "sync");
    Ok(snapshot)
}

/// Strategy A: expand the drawer onto the monitor currently containing the OS cursor
/// (used by global hotkey and tray toggle/click when expanding from collapsed).
/// If already expanded and freely floating (`!collapsed && !docked`), focuses in place without snapping.
pub fn drawer_expand_at_cursor(app: &AppHandle) -> Result<DrawerStateDto, String> {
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

    if !was_collapsed && !was_docked {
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
        guard.docked = true;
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
    if let Some(placement) = compute_drawer_rect_on_monitor(
        &monitors,
        target_idx,
        resolved_side,
        DrawerSizeMode::Expanded,
        current_rect,
    ) {
        let _ = apply_drawer_placement(&window, placement, None);
    }

    if was_collapsed {
        reveal_drawer_vibrancy(&window, &skin_id);
    } else {
        set_drawer_vibrancy_enabled(&window, true, &skin_id);
    }
    let _ = window.show();
    let _ = window.unminimize();
    let _ = window.set_focus();

    let _ = app.emit(EVENT_DRAWER_STATE, &snapshot);
    crate::window::pet::sync_inwindow_pet_host(app, "sync");
    Ok(snapshot)
}

/// Called when the webview starts its collapse animation, before `drawer_collapse` resizes the window.
pub fn drawer_prepare_collapse(app: &AppHandle) {
    if DRAWER_DRAGGING.load(Ordering::Relaxed) {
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
    // Hard guard: never allow auto-collapse to fire while the user is actively dragging the drawer.
    if DRAWER_DRAGGING.load(Ordering::Relaxed) {
        return get_drawer_state(app);
    }
    DRAWER_PEEKING.store(false, Ordering::SeqCst);
    let state = app.state::<AppState>();
    let previous_side = {
        let guard = state
            .drawer_state
            .lock()
            .map_err(|e| format!("drawer_state lock poisoned: {e}"))?;
        DockSide::parse(&guard.dock_side).unwrap_or(DockSide::Right)
    };

    let mut resolved_side = previous_side;
    let mut resolved_placement: Option<ResolvedDrawerPlacement> = None;

    if let Some(window) = app.get_webview_window(DRAWER_LABEL) {
        let monitors = collect_monitors(&window);
        if let Some(current_rect) = read_current_window_rect(&window) {
            if let Some((target_idx, side)) =
                resolve_drag_drop_dock(&monitors, current_rect, previous_side)
            {
                resolved_side = side;
                resolved_placement = compute_drawer_rect_on_monitor(
                    &monitors,
                    target_idx,
                    side,
                    DrawerSizeMode::Collapsed,
                    Some(current_rect),
                );
            }
        }
        set_drawer_vibrancy_enabled(&window, false, "");
        if let Some(placement) = resolved_placement {
            let _ = apply_drawer_placement(&window, placement, None);
        } else {
            let _ = snap_drawer_window_mode(&window, resolved_side, DrawerSizeMode::Collapsed);
        }
        let _ = window.unminimize();
        let _ = window.show();
    }

    let snapshot = {
        let mut guard = state
            .drawer_state
            .lock()
            .map_err(|e| format!("drawer_state lock poisoned: {e}"))?;
        guard.collapsed = true;
        guard.docked = true;
        guard.dock_side = resolved_side.as_str().to_string();
        guard.sleeping = true;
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

    let _ = app.emit(EVENT_DRAWER_STATE, &snapshot);
    crate::window::pet::notify_zmemo_window_changed();
    crate::window::pet::sync_inwindow_pet_host(app, "evacuate");
    Ok(snapshot)
}

/// Expand/shrink the collapsed edge-docked window between 6×136 and 36×180 transparent peek region.
pub fn drawer_set_peek(app: &AppHandle, peeking: bool) -> Result<(), String> {
    let snapshot = get_drawer_state(app)?;
    if !snapshot.collapsed {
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
    }

    let _ = app.emit(EVENT_DRAWER_STATE, &snapshot);
    Ok(snapshot)
}

pub fn clamp_drag_anchor(anchor_x: f64, anchor_y: f64) -> (f64, f64) {
    (
        if anchor_x.is_finite() {
            anchor_x.clamp(0.0, DRAWER_EXPANDED_WIDTH)
        } else {
            DRAWER_EXPANDED_WIDTH * 0.5
        },
        if anchor_y.is_finite() {
            anchor_y.clamp(0.0, DRAWER_EXPANDED_HEIGHT)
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

    let resolved_anchor = match (anchor_x, anchor_y) {
        (Some(ax), Some(ay)) => clamp_drag_anchor(ax, ay),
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
                    clamp_drag_anchor((cx - rect.x) / scale, (cy - rect.y) / scale)
                } else {
                    (DRAWER_EXPANDED_WIDTH * 0.5, 24.0)
                }
            } else {
                (DRAWER_EXPANDED_WIDTH * 0.5, 24.0)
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

    let (anchor_x, anchor_y) = DRAG_ANCHOR
        .lock()
        .map(|g| *g)
        .unwrap_or((DRAWER_EXPANDED_WIDTH * 0.5, 24.0));

    let monitors = collect_monitors(&window);

    #[cfg(target_os = "macos")]
    let rect = {
        let new_x = cursor_x - anchor_x;
        let new_y = cursor_y - anchor_y;
        let _ = platform::set_window_frame_logical(
            &window,
            new_x,
            new_y,
            DRAWER_EXPANDED_WIDTH,
            DRAWER_EXPANDED_HEIGHT,
            None,
        );
        WindowRect {
            x: new_x,
            y: new_y,
            width: DRAWER_EXPANDED_WIDTH,
            height: DRAWER_EXPANDED_HEIGHT,
        }
    };

    #[cfg(not(target_os = "macos"))]
    let rect = {
        let scale = monitors
            .iter()
            .find(|m| m.contains_point(cursor_x, cursor_y))
            .map(|m| m.scale_factor.max(0.5))
            .unwrap_or_else(|| window.scale_factor().unwrap_or(1.0).max(0.5));
        let phys_w = DRAWER_EXPANDED_WIDTH * scale;
        let phys_h = DRAWER_EXPANDED_HEIGHT * scale;
        let new_x = cursor_x - anchor_x * scale;
        let new_y = cursor_y - anchor_y * scale;
        let _ = platform::set_window_frame_desktop(&window, new_x, new_y, phys_w, phys_h, None);
        WindowRect {
            x: new_x,
            y: new_y,
            width: phys_w,
            height: phys_h,
        }
    };

    emit_dock_proximity_for_rect(app, &monitors, rect);
    crate::window::pet::notify_zmemo_window_moved();
    Ok(())
}

/// Called on `"drawer"` `WindowEvent::Moved`. Active only while dragging (0% idle cost).
pub fn on_drawer_moved(app: &AppHandle) {
    crate::window::pet::notify_zmemo_window_moved();
    if !DRAWER_DRAGGING.load(Ordering::Relaxed) {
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
                    if let Some(placement) = compute_drawer_rect_on_monitor(
                        &monitors,
                        monitor_index,
                        side,
                        mode,
                        Some(current_rect),
                    ) {
                        let _ =
                            apply_drawer_placement(&window, placement, Some(DRAG_SNAP_ANIMATION_SECS));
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

    let _ = app.emit(EVENT_DRAWER_STATE, &snapshot);
    crate::window::pet::notify_zmemo_window_changed();
    Ok(snapshot)
}

pub fn sync_drawer_dock_side_from_settings(app: &AppHandle, side_str: &str) {
    let Ok(side) = DockSide::parse(side_str) else {
        return;
    };
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let snapshot = {
        let Ok(mut guard) = state.drawer_state.lock() else {
            return;
        };
        if guard.dock_side == side.as_str() && guard.docked {
            return;
        }
        guard.docked = true;
        guard.dock_side = side.as_str().to_string();
        guard.clone()
    };

    DRAWER_PEEKING.store(false, Ordering::SeqCst);
    if let Some(window) = app.get_webview_window(DRAWER_LABEL) {
        let _ = snap_drawer_window(&window, side, snapshot.collapsed);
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

fn register_parsed_shortcut(app: &AppHandle, parsed: Shortcut, raw: &str) -> Result<(), String> {
    let manager = app.global_shortcut();
    manager
        .on_shortcut(parsed, |app_handle, _shortcut, event| {
            if event.state() == ShortcutState::Pressed {
                let _ = toggle_drawer(app_handle);
            }
        })
        .map_err(|e| format!("无法注册全局快捷键 '{raw}'（可能已被其他程序占用）：{e}"))
}

/// Register the global expand/collapse hotkey without unregistering before validation succeeds.
pub fn apply_global_shortcut(app: &AppHandle, shortcut_str: &str) -> Result<(), String> {
    let parsed = parse_global_shortcut(shortcut_str)?;
    let manager = app.global_shortcut();
    let _ = manager.unregister_all();

    if let Some(shortcut) = parsed {
        register_parsed_shortcut(app, shortcut, shortcut_str.trim())?;
    }

    Ok(())
}

/// Atomically replace the global shortcut, rolling back to `previous_shortcut` if OS registration fails.
pub fn replace_global_shortcut(
    app: &AppHandle,
    new_shortcut: &str,
    previous_shortcut: &str,
) -> Result<(), String> {
    let parsed_new = parse_global_shortcut(new_shortcut)?;
    let parsed_prev = parse_global_shortcut(previous_shortcut).ok().flatten();

    let manager = app.global_shortcut();
    let _ = manager.unregister_all();

    if let Some(shortcut) = parsed_new {
        if let Err(err) = register_parsed_shortcut(app, shortcut, new_shortcut.trim()) {
            if let Some(prev) = parsed_prev {
                let _ = register_parsed_shortcut(app, prev, previous_shortcut.trim());
            }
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
    }

    #[test]
    fn global_shortcut_parser_accepts_valid_and_empty_and_rejects_malformed() {
        assert!(parse_global_shortcut("").unwrap().is_none());
        assert!(parse_global_shortcut("   ").unwrap().is_none());
        assert!(parse_global_shortcut("Alt+Space").unwrap().is_some());
        assert!(parse_global_shortcut("Ctrl+Shift+M").unwrap().is_some());
        assert!(parse_global_shortcut("NotAModifier+Space").is_err());
    }
}
