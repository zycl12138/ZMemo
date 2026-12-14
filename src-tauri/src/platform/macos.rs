#[cfg(target_os = "macos")]
use objc2_app_kit::{
    NSFloatingWindowLevel, NSNormalWindowLevel, NSWindow, NSWindowCollectionBehavior,
};
use tauri::WebviewWindow;
use window_vibrancy::{apply_vibrancy, NSVisualEffectMaterial};

/// Apply native macOS frosted vibrancy and configure Spaces/Fullscreen floating overlay.
/// Dispatched onto the macOS main thread to keep AppKit calls safe from any command thread.
pub fn apply_window_effects(window: &WebviewWindow, always_on_top: bool, is_sticky: bool) {
    let win = window.clone();
    let _ = window.run_on_main_thread(move || {
        // Ignore vibrancy error gracefully on unsupported macOS configurations
        let corner_radius = if is_sticky { Some(14.0) } else { Some(16.0) };
        if let Err(err) = apply_vibrancy(&win, NSVisualEffectMaterial::HudWindow, None, corner_radius) {
            eprintln!("[ZMemo][macOS] apply_vibrancy skipped: {err}");
        }
        configure_ns_window(&win, always_on_top);
    });
}

pub fn set_window_floating_level(window: &WebviewWindow, always_on_top: bool) {
    let win = window.clone();
    let _ = window.run_on_main_thread(move || {
        configure_ns_window(&win, always_on_top);
    });
}

fn configure_ns_window(window: &WebviewWindow, always_on_top: bool) {
    let Ok(raw_ptr) = window.ns_window() else {
        return;
    };
    if raw_ptr.is_null() {
        return;
    }

    // SAFETY: `window.ns_window()` returns a valid, live `NSWindow *` pointer managed by Tauri/tao,
    // and we are executing on the macOS main thread inside `run_on_main_thread`.
    unsafe {
        let ns_window = &*(raw_ptr as *const NSWindow);
        let behavior = NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::FullScreenAuxiliary;
        ns_window.setCollectionBehavior(behavior);

        let level = if always_on_top {
            NSFloatingWindowLevel
        } else {
            NSNormalWindowLevel
        };
        ns_window.setLevel(level);
    }
}
