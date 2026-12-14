#[cfg(target_os = "macos")]
use objc2_app_kit::{
    NSFloatingWindowLevel, NSNormalWindowLevel, NSWindow, NSWindowCollectionBehavior,
};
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
