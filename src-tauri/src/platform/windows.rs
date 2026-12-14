use std::sync::atomic::{AtomicBool, Ordering};

use tauri::WebviewWindow;
use window_vibrancy::{apply_acrylic, apply_mica, clear_acrylic};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetWindowLongPtrW, SetWindowLongPtrW, SetWindowPos, GWL_EXSTYLE, SWP_FRAMECHANGED,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, WS_EX_TOOLWINDOW,
};

const WIN10_ACRYLIC_TINT: (u8, u8, u8, u8) = (24, 24, 28, 180);

static USING_WIN10_ACRYLIC: AtomicBool = AtomicBool::new(false);

/// Try Win11 Mica first; gracefully fall back to Win10 Acrylic.
pub fn apply_window_effects(window: &WebviewWindow, is_sticky: bool) {
    if apply_mica(window, None).is_err() {
        if apply_acrylic(window, Some(WIN10_ACRYLIC_TINT)).is_ok() {
            USING_WIN10_ACRYLIC.store(true, Ordering::Relaxed);
        }
    }

    if is_sticky {
        configure_anti_win_d(window);
    }
}

/// Temporarily clear Acrylic on Win10 during window drag to prevent DWM stutter.
pub fn on_drawer_drag_start(window: &WebviewWindow) {
    if USING_WIN10_ACRYLIC.load(Ordering::Relaxed) {
        let _ = clear_acrylic(window);
    }
}

/// Restore Acrylic on Win10 once window drag completes.
pub fn on_drawer_drag_end(window: &WebviewWindow) {
    if USING_WIN10_ACRYLIC.load(Ordering::Relaxed) {
        let _ = apply_acrylic(window, Some(WIN10_ACRYLIC_TINT));
    }
}

/// Mark torn-off desktop sticky as a Win32 tool window so `Win+D` / Show Desktop
/// does not aggressively minimize it alongside standard top-level app windows.
fn configure_anti_win_d(window: &WebviewWindow) {
    let Ok(raw_hwnd) = window.hwnd() else {
        return;
    };
    let hwnd = raw_hwnd.0 as HWND;
    if hwnd.is_null() {
        return;
    }

    unsafe {
        let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let updated = ex_style | (WS_EX_TOOLWINDOW as isize);
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, updated);
        SetWindowPos(
            hwnd,
            std::ptr::null_mut(),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
    }
}
