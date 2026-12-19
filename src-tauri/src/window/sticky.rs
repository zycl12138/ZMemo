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
            if let Err(err) = recover_open_stickies(&handle) {
                crate::diagnostics::record_log("WARN", "sticky", err);
            }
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

        if let Some(ref sid) = requested_skin {
            existing.skin_id = Some(sid.clone());
        }
        let window = app.get_webview_window(&label);
        if let Some(win) = &window {
            win.unminimize().map_err(|e| e.to_string())?;
            reposition_sticky(win, &mut existing, &monitors)?;
            win.show().map_err(|e| e.to_string())?;
            win.set_focus().map_err(|e| e.to_string())?;
        } else {
            clamp_sticky(&mut existing, &monitors);
        }
        existing.is_open = true;
        let persisted = state.repo.upsert_sticky_window(&existing)?;

        if window.is_none() {
            spawn_sticky_webview(app, &persisted)?;
        }
        crate::window::pet::sync_inwindow_pet_host(app, "sync");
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
        is_open: true,
    };

    let persisted = state.repo.upsert_sticky_window(&dto)?;
    spawn_sticky_webview(app, &persisted)?;
    crate::window::pet::sync_inwindow_pet_host(app, "sync");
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

    for mut sticky in open_stickies {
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
    crate::window::pet::sync_inwindow_pet_host(app, "sync");
}

pub fn close_sticky_window(app: &AppHandle, id: &str) -> Result<(), String> {
    let state = app.state::<AppState>();
    state.repo.set_sticky_open(id, false)?;

    let label = sticky_label(id);
    if let Some(win) = app.get_webview_window(&label) {
        if win.destroy().is_err() {
            let _ = win.close();
        }
    }
    crate::window::pet::notify_zmemo_window_changed();
    crate::window::pet::sync_inwindow_pet_host(app, "evacuate");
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
        let _ = win.set_always_on_top(always_on_top);
        platform::set_window_floating_level(&win, always_on_top);
    }

    Ok(updated)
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

    #[cfg(not(target_os = "macos"))]
    {
        let _ = win.show();
    }

    let app_handle = app.clone();
    let sticky_id = dto.id.clone();
    let label_clone = label.clone();
    let win_for_events = win.clone();

    win.on_window_event(move |event| match event {
        WindowEvent::Moved(_) | WindowEvent::Resized(_) => {
            persist_window_bounds(&app_handle, &win_for_events, &sticky_id, min_w, min_h);
            crate::window::pet::notify_zmemo_window_changed();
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
        WindowEvent::Destroyed => {
            #[cfg(any(target_os = "macos", target_os = "windows"))]
            super::sticky_input::remove(&label_clone);
            super::sticky_input::forget_perch(&label_clone);
            if let Some(state) = app_handle.try_state::<AppState>() {
                let _ = state.repo.set_sticky_open(&sticky_id, false);
            }
            crate::window::pet::notify_zmemo_window_changed();
            crate::window::pet::sync_inwindow_pet_host(&app_handle, "evacuate");
        }
        _ => {}
    });

    Ok(win)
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

    if let Some(state) = app.try_state::<AppState>() {
        let _ = state
            .repo
            .update_sticky_bounds(sticky_id, saved_x, saved_y, logical_w, logical_h);
    }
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
            is_open: true,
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
}
