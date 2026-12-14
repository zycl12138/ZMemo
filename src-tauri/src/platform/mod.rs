#[cfg(target_os = "macos")]
pub mod macos;
pub mod tray;
#[cfg(target_os = "windows")]
pub mod windows;

use tauri::{AppHandle, Manager, WebviewWindow};

pub fn apply_window_effects(window: &WebviewWindow, always_on_top: bool, is_sticky: bool) {
    #[cfg(target_os = "macos")]
    {
        macos::apply_window_effects(window, always_on_top, is_sticky);
    }

    #[cfg(target_os = "windows")]
    {
        let _ = always_on_top;
        windows::apply_window_effects(window, is_sticky);
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = (window, always_on_top, is_sticky);
    }
}

pub fn set_window_floating_level(window: &WebviewWindow, always_on_top: bool) {
    #[cfg(target_os = "macos")]
    {
        macos::set_window_floating_level(window, always_on_top);
    }

    #[cfg(not(target_os = "macos"))]
    {
        let _ = (window, always_on_top);
    }
}

pub fn on_drawer_drag_start(window: &WebviewWindow) {
    #[cfg(target_os = "windows")]
    {
        windows::on_drawer_drag_start(window);
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = window;
    }
}

pub fn on_drawer_drag_end(window: &WebviewWindow) {
    #[cfg(target_os = "windows")]
    {
        windows::on_drawer_drag_end(window);
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = window;
    }
}

pub fn set_dock_or_taskbar_visibility(app: &AppHandle, visible: bool) {
    #[cfg(target_os = "macos")]
    {
        let policy = if visible {
            tauri::ActivationPolicy::Regular
        } else {
            tauri::ActivationPolicy::Accessory
        };
        let _ = app.set_activation_policy(policy);
    }

    #[cfg(not(target_os = "macos"))]
    {
        if let Some(drawer) = app.get_webview_window("drawer") {
            let _ = drawer.set_skip_taskbar(!visible);
        }
    }
}

pub fn apply_content_protection_all(app: &AppHandle, enabled: bool) {
    for (label, window) in app.webview_windows() {
        if label == "drawer" || label.starts_with("sticky-") {
            let _ = window.set_content_protected(enabled);
        }
    }
}
