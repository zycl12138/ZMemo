use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};
use ulid::Ulid;

use crate::db::{
    is_valid_skin_id, NotesChangedPayload, OpenStickyWindowInput, StickySleepPayload,
    StickyWindowDto,
};
use crate::platform;
use crate::state::AppState;
use crate::window::drawer::{collect_monitors, DRAWER_LABEL};
use crate::window::geometry::{
    compute_sticky_initial_position, STICKY_DEFAULT_HEIGHT, STICKY_DEFAULT_WIDTH,
};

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
    if target_type != "note" && target_type != "group" {
        return Err(format!(
            "invalid sticky targetType '{}': expected 'note' or 'group'",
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

    let state = app.state::<AppState>();

    // Reuse existing record for the same (targetType, targetId)
    if let Some(mut existing) = state.repo.find_sticky_by_target(&target_type, &target_id)? {
        let label = sticky_label(&existing.id);

        if let Some(ref sid) = requested_skin {
            existing.skin_id = Some(sid.clone());
        }
        existing.is_open = true;
        let persisted = state.repo.upsert_sticky_window(&existing)?;

        if let Some(win) = app.get_webview_window(&label) {
            let _ = win.show();
            let _ = win.unminimize();
            let _ = win.set_focus();
            return Ok(persisted);
        }

        spawn_sticky_webview(app, &persisted)?;
        return Ok(persisted);
    }

    let open_count = state
        .repo
        .list_open_sticky_windows()
        .map(|list| list.len())
        .unwrap_or(0);
    let monitors = app
        .get_webview_window(DRAWER_LABEL)
        .map(|w| collect_monitors(&w))
        .unwrap_or_default();
    let (x, y) = compute_sticky_initial_position(&monitors, open_count);

    let dto = StickyWindowDto {
        id: Ulid::new().to_string(),
        target_type,
        target_id,
        skin_id: requested_skin,
        x,
        y,
        width: STICKY_DEFAULT_WIDTH,
        height: STICKY_DEFAULT_HEIGHT,
        always_on_top: true,
        is_open: true,
    };

    let persisted = state.repo.upsert_sticky_window(&dto)?;
    spawn_sticky_webview(app, &persisted)?;
    Ok(persisted)
}

pub fn restore_open_stickies(app: &AppHandle) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let Ok(open_stickies) = state.repo.list_open_sticky_windows() else {
        return;
    };

    for sticky in open_stickies {
        let label = sticky_label(&sticky.id);
        if app.get_webview_window(&label).is_none() {
            if let Err(err) = spawn_sticky_webview(app, &sticky) {
                eprintln!("[ZMemo] failed to restore sticky '{}': {err}", sticky.id);
                let _ = state.repo.set_sticky_open(&sticky.id, false);
            }
        }
    }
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
    if let Some(win) = app.get_webview_window(&label) {
        let effective_skin = updated
            .skin_id
            .clone()
            .or_else(|| state.repo.get_settings().ok().map(|s| s.skin_id))
            .unwrap_or_else(|| "auto".to_string());
        platform::apply_skin_vibrancy(&win, Some(&effective_skin));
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

    let win = WebviewWindowBuilder::new(app, &label, url)
        .title("ZMemo Sticky")
        .inner_size(dto.width.max(220.0), dto.height.max(200.0))
        .min_inner_size(220.0, 200.0)
        .position(dto.x, dto.y)
        .transparent(true)
        .decorations(false)
        .always_on_top(dto.always_on_top)
        .resizable(true)
        .skip_taskbar(true)
        .build()
        .map_err(|e| format!("failed to spawn sticky window '{label}': {e}"))?;

    let effective_skin = dto
        .skin_id
        .clone()
        .or_else(|| {
            app.try_state::<AppState>()
                .and_then(|s| s.repo.get_settings().ok().map(|cfg| cfg.skin_id))
        })
        .unwrap_or_else(|| "auto".to_string());
    platform::apply_window_effects(&win, dto.always_on_top, true, &effective_skin);

    if let Some(state) = app.try_state::<AppState>() {
        if let Ok(settings) = state.repo.get_settings() {
            let _ = win.set_content_protected(settings.content_protected);
        }
    }

    let app_handle = app.clone();
    let sticky_id = dto.id.clone();
    let label_clone = label.clone();
    let win_for_events = win.clone();

    win.on_window_event(move |event| match event {
        WindowEvent::Moved(_) | WindowEvent::Resized(_) => {
            persist_window_bounds(&app_handle, &win_for_events, &sticky_id);
        }
        WindowEvent::Focused(focused) => {
            let _ = app_handle.emit(
                EVENT_STICKY_SLEEP,
                StickySleepPayload {
                    label: label_clone.clone(),
                    sleeping: !*focused,
                },
            );
        }
        WindowEvent::Destroyed => {
            if let Some(state) = app_handle.try_state::<AppState>() {
                let _ = state.repo.set_sticky_open(&sticky_id, false);
            }
        }
        _ => {}
    });

    Ok(win)
}

fn persist_window_bounds(app: &AppHandle, win: &WebviewWindow, sticky_id: &str) {
    let scale = win.scale_factor().unwrap_or(1.0).max(0.5);
    let Ok(pos) = win.outer_position() else {
        return;
    };
    let Ok(size) = win.inner_size() else {
        return;
    };

    let logical_x = pos.x as f64 / scale;
    let logical_y = pos.y as f64 / scale;
    let logical_w = (size.width as f64 / scale).max(220.0);
    let logical_h = (size.height as f64 / scale).max(200.0);

    if let Some(state) = app.try_state::<AppState>() {
        let _ = state
            .repo
            .update_sticky_bounds(sticky_id, logical_x, logical_y, logical_w, logical_h);
    }
}
