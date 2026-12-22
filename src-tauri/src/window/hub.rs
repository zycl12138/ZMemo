use std::sync::{Mutex, OnceLock};

use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};

use crate::platform;
use crate::state::AppState;

pub const HUB_LABEL: &str = "pet-hub";
pub const EVENT_PET_HUB_TAB: &str = "zmemo://pet-hub-tab";

const HUB_DEFAULT_WIDTH: f64 = 520.0;
const HUB_DEFAULT_HEIGHT: f64 = 600.0;
const HUB_MIN_WIDTH: f64 = 440.0;
const HUB_MIN_HEIGHT: f64 = 500.0;

static OPEN_HUB_BLOCKING_LOCK: Mutex<()> = Mutex::new(());

fn open_hub_async_lock() -> &'static tauri::async_runtime::Mutex<()> {
    static LOCK: OnceLock<tauri::async_runtime::Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| tauri::async_runtime::Mutex::new(()))
}

fn sanitize_tab(tab: Option<&str>) -> Option<&'static str> {
    match tab.map(str::trim).map(str::to_lowercase).as_deref() {
        Some("status") => Some("status"),
        Some("shop") => Some("shop"),
        Some("postcards") | Some("expedition") => Some("postcards"),
        Some("links") | Some("settings") => Some("links"),
        _ => None,
    }
}

/// Create (or focus existing) on-demand `pet-hub` window (520x600).
/// On close, the window destroys naturally so resident memory returns to 0 MB.
/// Must be executed off the Win32 UI thread (`spawn_blocking`) to prevent WebView2 deadlocks.
pub fn open_pet_hub_window_blocking(app: &AppHandle, tab: Option<String>) -> Result<(), String> {
    let _guard = OPEN_HUB_BLOCKING_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let clean_tab = sanitize_tab(tab.as_deref());

    if let Some(existing) = app.get_webview_window(HUB_LABEL) {
        let _ = existing.unminimize();
        let _ = existing.show();
        let _ = existing.set_focus();
        if let Some(t) = clean_tab {
            let _ = app.emit_to(HUB_LABEL, EVENT_PET_HUB_TAB, t);
        }
        return Ok(());
    }

    let (skin_id, content_protected) = app
        .try_state::<AppState>()
        .and_then(|s| s.repo.get_settings().ok())
        .map(|cfg| (cfg.skin_id, cfg.content_protected))
        .unwrap_or_else(|| ("auto".to_string(), false));

    let relative_url = match clean_tab {
        Some(t) => format!("hub.html?tab={t}"),
        None => "hub.html".to_string(),
    };
    let url = WebviewUrl::App(relative_url.into());

    let builder = WebviewWindowBuilder::new(app, HUB_LABEL, url)
        .title("ZMemo 养成中心")
        .inner_size(HUB_DEFAULT_WIDTH, HUB_DEFAULT_HEIGHT)
        .min_inner_size(HUB_MIN_WIDTH, HUB_MIN_HEIGHT)
        .center()
        .resizable(true)
        .transparent(true)
        .decorations(false)
        .always_on_top(false)
        .skip_taskbar(false)
        .accept_first_mouse(true)
        .visible(true);

    #[cfg(any(target_os = "macos", target_os = "windows"))]
    let builder = builder.shadow(false);

    let win = builder
        .build()
        .map_err(|e| format!("failed to open pet-hub window: {e}"))?;

    platform::apply_window_effects(&win, false, false, &skin_id);
    let _ = win.set_content_protected(content_protected);
    let _ = win.set_focus();
    // Do NOT intercept CloseRequested: allow the WebView to destroy naturally (0 resident memory).
    Ok(())
}

/// Async entry point safe to invoke from Tauri commands and tray handlers on both macOS and Windows.
/// Serializes concurrent open requests so rapid double-clicks cannot race window creation.
pub async fn open_pet_hub_window(app: AppHandle, tab: Option<String>) -> Result<(), String> {
    let _async_guard = open_hub_async_lock().lock().await;
    tauri::async_runtime::spawn_blocking(move || open_pet_hub_window_blocking(&app, tab))
        .await
        .map_err(|e| format!("failed to join open_pet_hub_window task: {e}"))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_tab_accepts_canonical_names_and_legacy_aliases() {
        assert_eq!(sanitize_tab(Some("status")), Some("status"));
        assert_eq!(sanitize_tab(Some("shop")), Some("shop"));
        assert_eq!(sanitize_tab(Some("postcards")), Some("postcards"));
        assert_eq!(sanitize_tab(Some("links")), Some("links"));
        assert_eq!(sanitize_tab(Some("expedition")), Some("postcards"));
        assert_eq!(sanitize_tab(Some("settings")), Some("links"));
        assert_eq!(sanitize_tab(Some("  POSTCARDS ")), Some("postcards"));
        assert_eq!(sanitize_tab(Some("unknown")), None);
        assert_eq!(sanitize_tab(None), None);
    }
}
