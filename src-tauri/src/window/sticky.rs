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
    clamp_window_to_monitors, compute_sticky_initial_position_near_drawer, sticky_size_spec,
    MonitorRect,
};
#[cfg(not(target_os = "macos"))]
use crate::window::geometry::find_preferred_monitor;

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
                    format!("migrated {migrated} legacy sticky coordinate(s) to virtual desktop space"),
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

    let (default_w, default_h, min_w, min_h) = sticky_size_spec(&target_type);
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
        let (cx, cy, cw, ch) = clamp_window_to_monitors(
            &monitors,
            existing.x,
            existing.y,
            existing.width,
            existing.height,
            min_w,
            min_h,
        );
        existing.x = cx;
        existing.y = cy;
        existing.width = cw;
        existing.height = ch;
        existing.is_open = true;
        let persisted = state.repo.upsert_sticky_window(&existing)?;

        if let Some(win) = app.get_webview_window(&label) {
            let _ = win.show();
            let _ = win.unminimize();
            let _ = win.set_focus();
            crate::window::pet::sync_inwindow_pet_host(app, "sync");
            return Ok(persisted);
        }

        spawn_sticky_webview(app, &persisted)?;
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
            let (_, _, min_w, min_h) = sticky_size_spec(&sticky.target_type);
            let (cx, cy, cw, ch) = clamp_window_to_monitors(
                &monitors,
                sticky.x,
                sticky.y,
                sticky.width,
                sticky.height,
                min_w,
                min_h,
            );
            if (cx - sticky.x).abs() > 0.5
                || (cy - sticky.y).abs() > 0.5
                || (cw - sticky.width).abs() > 0.5
                || (ch - sticky.height).abs() > 0.5
            {
                sticky.x = cx;
                sticky.y = cy;
                sticky.width = cw;
                sticky.height = ch;
                let _ = state.repo.update_sticky_bounds(&sticky.id, cx, cy, cw, ch);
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
        .skip_taskbar(true);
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
        let target_scale = find_preferred_monitor(&monitors, Some((dto.x, dto.y)))
            .and_then(|idx| monitors.get(idx))
            .map(|m| m.scale_factor.max(0.5))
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
