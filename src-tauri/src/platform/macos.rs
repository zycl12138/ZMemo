#[cfg(target_os = "macos")]
use objc2::{class, msg_send, runtime::AnyObject};
#[cfg(target_os = "macos")]
use objc2_app_kit::{
    NSFloatingWindowLevel, NSNormalWindowLevel, NSWindow, NSWindowCollectionBehavior,
};
use std::time::Duration;
use tauri::WebviewWindow;
use window_vibrancy::{apply_vibrancy, clear_vibrancy, NSVisualEffectMaterial};

/// Resolve the macOS NSVisualEffectView corner radius for a skin.
/// Returns `None` for opaque skins (whose CSS paints the full rounded card with 6px–20px radius),
/// preventing dark vibrancy corners from peeking outside rounded borders.
pub fn vibrancy_corner_radius_for_skin(skin_id: &str) -> Option<f64> {
    match skin_id.trim() {
        "" | "auto" | "macos-native" => Some(14.0),
        "windows-native" => Some(8.0),
        "aurora-glass" => Some(16.0),
        "cyber-neon" => Some(8.0),
        "creamy-puppy" | "strawberry-journal" | "pixel-pet" | "cloud-cat" | "craft-paper" => None,
        _ => Some(14.0),
    }
}

/// Apply or clear macOS frosted vibrancy matched to the active skin (or `None` to clear).
/// Dispatched onto the macOS main thread to keep AppKit calls safe from any command thread.
pub fn apply_vibrancy_for_skin(window: &WebviewWindow, skin_id: Option<&str>) {
    let radius = skin_id.and_then(vibrancy_corner_radius_for_skin);
    let win = window.clone();
    let _ = window.run_on_main_thread(move || {
        let _ = clear_vibrancy(&win);
        if let Some(corner_radius) = radius {
            if let Err(err) = apply_vibrancy(
                &win,
                NSVisualEffectMaterial::HudWindow,
                None,
                Some(corner_radius),
            ) {
                eprintln!("[ZMemo][macOS] apply_vibrancy skipped: {err}");
            }
        }
    });
}

/// `NSView::tag` window-vibrancy assigns to the blur view it inserts.
const VIBRANCY_VIEW_TAG: isize = 91376254;
/// The webview reveals its content with a growing circle that covers the window after ~85ms.
const VIBRANCY_REVEAL_DELAY: Duration = Duration::from_millis(90);
const VIBRANCY_FADE_IN_SECS: f64 = 0.12;
const VIBRANCY_FADE_OUT_SECS: f64 = 0.08;

/// Apply skin vibrancy invisibly, then fade it in once the webview content covers the window,
/// so the bare blur slab never shows before the content does.
pub fn reveal_vibrancy_for_skin(window: &WebviewWindow, skin_id: &str) {
    apply_vibrancy_for_skin(window, Some(skin_id));
    if vibrancy_corner_radius_for_skin(skin_id).is_none() {
        return;
    }
    set_vibrancy_alpha(window, 0.0, None);

    let win = window.clone();
    std::thread::spawn(move || {
        std::thread::sleep(VIBRANCY_REVEAL_DELAY);
        // No-op if the drawer collapsed meanwhile: the blur view is already removed.
        set_vibrancy_alpha(&win, 1.0, Some(VIBRANCY_FADE_IN_SECS));
    });
}

/// Fade the blur view out ahead of the webview's shrinking collapse animation.
pub fn fade_out_vibrancy(window: &WebviewWindow) {
    set_vibrancy_alpha(window, 0.0, Some(VIBRANCY_FADE_OUT_SECS));
}

fn set_vibrancy_alpha(window: &WebviewWindow, alpha: f64, fade_secs: Option<f64>) {
    let win = window.clone();
    let _ = window.run_on_main_thread(move || {
        let Ok(raw_ptr) = win.ns_window() else {
            return;
        };
        if raw_ptr.is_null() {
            return;
        }

        // SAFETY: `raw_ptr` is a live `NSWindow *` managed by Tauri/tao, every selector below is
        // public AppKit API with matching argument types, and we are on the macOS main thread.
        unsafe {
            let ns_window = raw_ptr as *mut AnyObject;
            let content: *mut AnyObject = msg_send![ns_window, contentView];
            if content.is_null() {
                return;
            }
            let blur: *mut AnyObject = msg_send![content, viewWithTag: VIBRANCY_VIEW_TAG];
            if blur.is_null() {
                return;
            }
            let Some(secs) = fade_secs else {
                let _: () = msg_send![blur, setAlphaValue: alpha];
                return;
            };
            let context_class = class!(NSAnimationContext);
            let _: () = msg_send![context_class, beginGrouping];
            let context: *mut AnyObject = msg_send![context_class, currentContext];
            let _: () = msg_send![context, setDuration: secs];
            let animator: *mut AnyObject = msg_send![blur, animator];
            let _: () = msg_send![animator, setAlphaValue: alpha];
            let _: () = msg_send![context_class, endGrouping];
        }
    });
}

/// Apply native macOS frosted vibrancy (matched to active skin) and configure Spaces/Fullscreen floating overlay.
/// Dispatched onto the macOS main thread to keep AppKit calls safe from any command thread.
pub fn apply_window_effects(
    window: &WebviewWindow,
    always_on_top: bool,
    _is_sticky: bool,
    skin_id: &str,
) {
    let radius = vibrancy_corner_radius_for_skin(skin_id);
    let win = window.clone();
    let _ = window.run_on_main_thread(move || {
        let _ = clear_vibrancy(&win);
        if let Some(corner_radius) = radius {
            // Ignore vibrancy error gracefully on unsupported macOS configurations
            if let Err(err) = apply_vibrancy(
                &win,
                NSVisualEffectMaterial::HudWindow,
                None,
                Some(corner_radius),
            ) {
                eprintln!("[ZMemo][macOS] apply_vibrancy skipped: {err}");
            }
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

#[cfg(test)]
mod tests {
    use super::vibrancy_corner_radius_for_skin;

    #[test]
    fn vibrancy_radius_matches_translucent_skins_and_disables_opaque_skins() {
        assert_eq!(vibrancy_corner_radius_for_skin("auto"), Some(14.0));
        assert_eq!(vibrancy_corner_radius_for_skin("macos-native"), Some(14.0));
        assert_eq!(vibrancy_corner_radius_for_skin("windows-native"), Some(8.0));
        assert_eq!(vibrancy_corner_radius_for_skin("aurora-glass"), Some(16.0));
        assert_eq!(vibrancy_corner_radius_for_skin("cyber-neon"), Some(8.0));
        assert_eq!(vibrancy_corner_radius_for_skin("creamy-puppy"), None);
        assert_eq!(vibrancy_corner_radius_for_skin("strawberry-journal"), None);
        assert_eq!(vibrancy_corner_radius_for_skin("pixel-pet"), None);
        assert_eq!(vibrancy_corner_radius_for_skin("cloud-cat"), None);
        assert_eq!(vibrancy_corner_radius_for_skin("craft-paper"), None);
    }
}
