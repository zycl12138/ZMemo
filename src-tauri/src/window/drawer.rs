use std::sync::atomic::{AtomicBool, Ordering};

#[cfg(target_os = "macos")]
use tauri::LogicalPosition;
#[cfg(not(target_os = "macos"))]
use tauri::PhysicalPosition;
use tauri::{AppHandle, Emitter, LogicalSize, Manager, Monitor, Position, Size, WebviewWindow};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

use crate::db::{DrawerStateDto, UpdateSettingsInput};
use crate::state::AppState;
use crate::window::geometry::{
    compute_drawer_rect_for_mode, DockSide, DrawerSizeMode, MonitorRect, WindowRect,
};

pub const DRAWER_LABEL: &str = "drawer";
pub const EVENT_DRAWER_STATE: &str = "zmemo://drawer-state";
pub const EVENT_SETTINGS_CHANGED: &str = "zmemo://settings-changed";

static DRAWER_PEEKING: AtomicBool = AtomicBool::new(false);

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

fn read_current_window_rect(window: &WebviewWindow) -> Option<WindowRect> {
    let pos = window.outer_position().ok()?;
    let size = window.outer_size().ok()?;
    #[cfg(target_os = "macos")]
    {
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
        Some(WindowRect {
            x: pos.x as f64,
            y: pos.y as f64,
            width: size.width as f64,
            height: size.height as f64,
        })
    }
}

#[cfg(target_os = "macos")]
fn set_drawer_vibrancy_enabled(window: &WebviewWindow, enabled: bool, skin_id: &str) {
    let effective = if enabled { Some(skin_id) } else { None };
    crate::platform::apply_skin_vibrancy(window, effective);
}

/// Vibrancy for a collapsed -> expanded transition (macOS fades it in behind the reveal animation).
fn reveal_drawer_vibrancy(window: &WebviewWindow, skin_id: &str) {
    #[cfg(target_os = "macos")]
    crate::platform::macos::reveal_vibrancy_for_skin(window, skin_id);
    #[cfg(not(target_os = "macos"))]
    set_drawer_vibrancy_enabled(window, true, skin_id);
}

#[cfg(target_os = "windows")]
fn set_drawer_vibrancy_enabled(window: &WebviewWindow, enabled: bool, skin_id: &str) {
    if enabled {
        crate::platform::apply_window_effects(window, true, false, skin_id);
    } else {
        let _ = window_vibrancy::clear_mica(window);
        let _ = window_vibrancy::clear_acrylic(window);
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn set_drawer_vibrancy_enabled(_window: &WebviewWindow, _enabled: bool, _skin_id: &str) {}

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

    let target_size = Size::Logical(LogicalSize::new(
        placement.logical_width,
        placement.logical_height,
    ));
    #[cfg(target_os = "macos")]
    let target_pos = Position::Logical(LogicalPosition::new(
        placement.physical_x as f64,
        placement.physical_y as f64,
    ));
    #[cfg(not(target_os = "macos"))]
    let target_pos = Position::Physical(PhysicalPosition::new(
        placement.physical_x,
        placement.physical_y,
    ));

    if mode == DrawerSizeMode::Collapsed {
        // Shrink first so macOS/Windows doesn't clamp position using expanded/peek width
        window
            .set_size(target_size)
            .map_err(|e| format!("failed to resize drawer for collapse: {e}"))?;
        window
            .set_position(target_pos)
            .map_err(|e| format!("failed to position collapsed drawer: {e}"))?;
    } else {
        // Reposition before growing, then re-snap for pixel-exact alignment
        let _ = window.set_position(target_pos);
        window
            .set_size(target_size)
            .map_err(|e| format!("failed to resize drawer for expand/peek: {e}"))?;
        window
            .set_position(target_pos)
            .map_err(|e| format!("failed to position expanded/peek drawer: {e}"))?;
    }

    Ok(())
}

pub fn get_drawer_state(app: &AppHandle) -> Result<DrawerStateDto, String> {
    let state = app.state::<AppState>();
    let guard = state
        .drawer_state
        .lock()
        .map_err(|e| format!("drawer_state lock poisoned: {e}"))?;
    Ok(guard.clone())
}

pub fn drawer_expand(app: &AppHandle) -> Result<DrawerStateDto, String> {
    DRAWER_PEEKING.store(false, Ordering::SeqCst);
    let state = app.state::<AppState>();
    let (snapshot, was_collapsed) = {
        let mut guard = state
            .drawer_state
            .lock()
            .map_err(|e| format!("drawer_state lock poisoned: {e}"))?;
        let was_collapsed = guard.collapsed;
        guard.collapsed = false;
        guard.sleeping = false;
        (guard.clone(), was_collapsed)
    };

    let skin_id = state
        .repo
        .get_settings()
        .map(|s| s.skin_id)
        .unwrap_or_else(|_| "auto".to_string());
    let side = DockSide::parse(&snapshot.dock_side).unwrap_or(DockSide::Right);
    if let Some(window) = app.get_webview_window(DRAWER_LABEL) {
        let _ = snap_drawer_window_mode(&window, side, DrawerSizeMode::Expanded);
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
    Ok(snapshot)
}

/// Called when the webview starts its collapse animation, before `drawer_collapse` resizes the window.
pub fn drawer_prepare_collapse(app: &AppHandle) {
    #[cfg(target_os = "macos")]
    if let Some(window) = app.get_webview_window(DRAWER_LABEL) {
        crate::platform::macos::fade_out_vibrancy(&window);
    }
    #[cfg(not(target_os = "macos"))]
    let _ = app;
}

pub fn drawer_collapse(app: &AppHandle) -> Result<DrawerStateDto, String> {
    DRAWER_PEEKING.store(false, Ordering::SeqCst);
    let state = app.state::<AppState>();
    let snapshot = {
        let mut guard = state
            .drawer_state
            .lock()
            .map_err(|e| format!("drawer_state lock poisoned: {e}"))?;
        guard.collapsed = true;
        guard.sleeping = true;
        guard.clone()
    };

    let side = DockSide::parse(&snapshot.dock_side).unwrap_or(DockSide::Right);
    if let Some(window) = app.get_webview_window(DRAWER_LABEL) {
        set_drawer_vibrancy_enabled(&window, false, "");
        let _ = snap_drawer_window_mode(&window, side, DrawerSizeMode::Collapsed);
        let _ = window.show();
    }

    let _ = app.emit(EVENT_DRAWER_STATE, &snapshot);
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
        drawer_expand(app)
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
        if guard.dock_side == side.as_str() {
            return;
        }
        guard.dock_side = side.as_str().to_string();
        guard.clone()
    };

    DRAWER_PEEKING.store(false, Ordering::SeqCst);
    if let Some(window) = app.get_webview_window(DRAWER_LABEL) {
        let _ = snap_drawer_window(&window, side, snapshot.collapsed);
    }
    let _ = app.emit(EVENT_DRAWER_STATE, &snapshot);
}

/// Register (or replace) the global expand/collapse hotkey without ever panicking on conflict.
pub fn apply_global_shortcut(app: &AppHandle, shortcut_str: &str) -> Result<(), String> {
    let manager = app.global_shortcut();
    let _ = manager.unregister_all();

    let trimmed = shortcut_str.trim();
    if trimmed.is_empty() {
        return Ok(());
    }

    let parsed: Shortcut = trimmed
        .parse()
        .map_err(|e| format!("invalid global shortcut '{trimmed}': {e}"))?;

    manager
        .on_shortcut(parsed, |app_handle, _shortcut, event| {
            if event.state() == ShortcutState::Pressed {
                let _ = toggle_drawer(app_handle);
            }
        })
        .map_err(|e| format!("failed to register global shortcut '{trimmed}': {e}"))?;

    Ok(())
}
