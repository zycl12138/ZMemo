//! Windows desktop-pet transparent click-through hit regions (`SetWindowRgn`) and
//! outside-click / Escape dismiss watcher for the non-activating right-click menu.
//!
//! On macOS and other non-Windows platforms all window operations are clean no-ops
//! because macOS already provides native per-pixel alpha hit-testing and standard menu blur.

use tauri::WebviewWindow;

pub const EVENT_PET_MENU_DISMISS: &str = "zmemo://pet-menu-dismiss";

#[derive(Debug, Clone, PartialEq, serde::Deserialize)]
pub struct PetHitRegion {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub radius: f64,
}

/// Validate and clamp logical hit regions.
/// An empty vector is allowed and signals "clear clipping region" so the pet never becomes unclickable.
pub fn sanitize_hit_regions(mut regions: Vec<PetHitRegion>) -> Result<Vec<PetHitRegion>, String> {
    if regions.is_empty() {
        return Ok(regions);
    }
    if regions.iter().any(|r| {
        !r.x.is_finite()
            || !r.y.is_finite()
            || !r.width.is_finite()
            || !r.height.is_finite()
            || !r.radius.is_finite()
            || r.width <= 0.0
            || r.height <= 0.0
    }) {
        return Err("invalid pet hit regions".into());
    }
    for r in &mut regions {
        r.radius = r.radius.clamp(0.0, r.width.min(r.height) * 0.5);
    }
    Ok(regions)
}

#[cfg(any(target_os = "windows", test))]
fn region_to_win32_round_rect(
    region: &PetHitRegion,
    scale: f64,
) -> (i32, i32, i32, i32, i32, i32) {
    let s = if scale.is_finite() && scale > 0.1 {
        scale
    } else {
        1.0
    };
    let left = (region.x * s).round() as i32;
    let top = (region.y * s).round() as i32;
    // Win32 CreateRoundRectRgn excludes right & bottom borders, so add +1 px.
    let right = ((region.x + region.width) * s).round() as i32 + 1;
    let bottom = ((region.y + region.height) * s).round() as i32 + 1;
    let clamped_r = region.radius.clamp(0.0, region.width.min(region.height) * 0.5);
    let diameter = (clamped_r * 2.0 * s).round().max(0.0) as i32;
    (
        left,
        top,
        right.max(left + 1),
        bottom.max(top + 1),
        diameter,
        diameter,
    )
}

#[cfg(any(target_os = "windows", test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct MenuInputState {
    primary_down: bool,
    secondary_down: bool,
    escape_down: bool,
}

#[cfg(any(target_os = "windows", test))]
fn point_outside_rect(px: i32, py: i32, left: i32, top: i32, right: i32, bottom: i32) -> bool {
    px < left || px >= right || py < top || py >= bottom
}

#[cfg(any(target_os = "windows", test))]
fn is_cursor_outside_pet_surface(
    hit_on_pet_hwnd: bool,
    px: i32,
    py: i32,
    window_rect: Option<(i32, i32, i32, i32)>,
) -> bool {
    if !hit_on_pet_hwnd {
        return true;
    }
    match window_rect {
        Some((left, top, right, bottom)) => point_outside_rect(px, py, left, top, right, bottom),
        None => false,
    }
}

#[cfg(any(target_os = "windows", test))]
fn should_dismiss_menu(
    prev: MenuInputState,
    now: MenuInputState,
    cursor_outside_window: bool,
) -> bool {
    if !prev.escape_down && now.escape_down {
        return true;
    }
    let fresh_primary = !prev.primary_down && now.primary_down;
    let fresh_secondary = !prev.secondary_down && now.secondary_down;
    (fresh_primary || fresh_secondary) && cursor_outside_window
}

/// Validate, cache, and apply logical hit regions to the desktop-pet window.
/// On non-Windows platforms this validates input and returns `Ok(())`.
pub fn set_hit_regions(window: &WebviewWindow, regions: Vec<PetHitRegion>) -> Result<(), String> {
    let sanitized = sanitize_hit_regions(regions)?;
    #[cfg(target_os = "windows")]
    {
        windows::set_hit_regions(window, sanitized, true)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (window, sanitized);
        Ok(())
    }
}

/// Validate and cache hit regions without applying them immediately (used while dragging or in Ghost mode),
/// ensuring the active window clipping region is cleared so input is never clipped by stale regions.
pub fn cache_hit_regions_deferred(
    window: &WebviewWindow,
    regions: Vec<PetHitRegion>,
) -> Result<(), String> {
    let sanitized = sanitize_hit_regions(regions)?;
    #[cfg(target_os = "windows")]
    {
        windows::set_hit_regions(window, sanitized, false)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (window, sanitized);
        Ok(())
    }
}

/// Temporarily clear the OS window clipping region while keeping cached logical regions intact
/// (e.g. during active drag or Ghost click-through mode).
pub fn clear_hit_regions(window: &WebviewWindow) {
    #[cfg(target_os = "windows")]
    {
        windows::clear_hit_regions(window);
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = window;
    }
}

/// Re-apply cached logical hit regions using the window's current scale factor
/// (called on `ScaleFactorChanged`, drag end, and leaving Ghost mode).
pub fn reapply_for_scale_change(window: &WebviewWindow) {
    #[cfg(target_os = "windows")]
    {
        windows::reapply_for_scale_change(window);
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = window;
    }
}

/// Toggle the lightweight outside-click & Escape dismiss watcher for the pet mini-menu.
/// On non-Windows platforms this is a clean no-op.
pub fn set_menu_open(window: &WebviewWindow, open: bool) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        windows::set_menu_open(window, open)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (window, open);
        Ok(())
    }
}

/// Clean up cached hit regions, stop any open menu watcher timer, and remove the subclass.
pub fn remove(window: &WebviewWindow) {
    #[cfg(target_os = "windows")]
    {
        windows::remove(window);
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = window;
    }
}

#[cfg(target_os = "windows")]
mod windows {
    use super::*;
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    use tauri::{AppHandle, Emitter, Manager};
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::{
        CombineRgn, CreateRectRgn, CreateRoundRectRgn, DeleteObject, SetWindowRgn, RGN_OR,
    };
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, VK_ESCAPE, VK_LBUTTON, VK_RBUTTON,
    };
    use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetAncestor, GetCursorPos, GetSystemMetrics, GetWindowRect, IsChild, IsWindow,
        IsWindowVisible, KillTimer, SetTimer, WindowFromPoint, GA_ROOT, SM_SWAPBUTTON,
        WM_NCDESTROY, WM_TIMER,
    };

    use crate::window::pet::DESKTOP_PET_LABEL;

    const PET_MENU_SUBCLASS_ID: usize = 4;
    const PET_MENU_TIMER_ID: usize = 0x5A4F;
    const PET_MENU_POLL_MS: u32 = 60;

    fn hit_region_cache() -> &'static Mutex<HashMap<isize, Vec<PetHitRegion>>> {
        static CACHE: OnceLock<Mutex<HashMap<isize, Vec<PetHitRegion>>>> = OnceLock::new();
        CACHE.get_or_init(|| Mutex::new(HashMap::new()))
    }

    struct MenuWatchEntry {
        app: AppHandle,
        timer_active: bool,
        prev_input: MenuInputState,
    }

    thread_local! {
        static MENU_WATCHES: RefCell<HashMap<isize, MenuWatchEntry>> = RefCell::new(HashMap::new());
    }

    fn valid_hwnd(window: &WebviewWindow) -> Result<HWND, String> {
        let raw_hwnd = window.hwnd().map_err(|e| e.to_string())?;
        let hwnd = raw_hwnd.0 as HWND;
        if hwnd.is_null() || unsafe { IsWindow(hwnd) } == 0 {
            return Err("desktop-pet HWND is null or invalid".into());
        }
        Ok(hwnd)
    }

    unsafe fn apply_regions_to_hwnd(
        hwnd: HWND,
        regions: &[PetHitRegion],
        scale: f64,
    ) -> Result<(), String> {
        if regions.is_empty() {
            let _ = SetWindowRgn(hwnd, std::ptr::null_mut(), 1);
            return Ok(());
        }
        let combined = CreateRectRgn(0, 0, 0, 0);
        if combined.is_null() {
            return Err("failed to allocate pet hit region".into());
        }
        for r in regions {
            let (left, top, right, bottom, w, h) = region_to_win32_round_rect(r, scale);
            let part = CreateRoundRectRgn(left, top, right, bottom, w, h);
            if part.is_null() {
                DeleteObject(combined);
                return Err("failed to create pet hit round-rect region".into());
            }
            let res = CombineRgn(combined, combined, part, RGN_OR);
            DeleteObject(part);
            if res == 0 {
                DeleteObject(combined);
                return Err("failed to combine pet hit regions".into());
            }
        }
        // SAFETY: Windows takes ownership of `combined` on non-zero return; free on 0.
        if SetWindowRgn(hwnd, combined, 1) == 0 {
            DeleteObject(combined);
            return Err("failed to apply pet hit regions".into());
        }
        Ok(())
    }

    pub fn set_hit_regions(
        window: &WebviewWindow,
        regions: Vec<PetHitRegion>,
        apply_now: bool,
    ) -> Result<(), String> {
        let hwnd = valid_hwnd(window)?;
        let key = hwnd as isize;
        if let Ok(mut cache) = hit_region_cache().lock() {
            if regions.is_empty() {
                cache.remove(&key);
            } else {
                cache.insert(key, regions.clone());
            }
        }
        if !apply_now || regions.is_empty() {
            unsafe {
                let _ = SetWindowRgn(hwnd, std::ptr::null_mut(), 1);
            }
            return Ok(());
        }
        let scale = window.scale_factor().unwrap_or(1.0).max(0.5);
        unsafe { apply_regions_to_hwnd(hwnd, &regions, scale) }
    }

    pub fn clear_hit_regions(window: &WebviewWindow) {
        let Ok(hwnd) = valid_hwnd(window) else {
            return;
        };
        unsafe {
            let _ = SetWindowRgn(hwnd, std::ptr::null_mut(), 1);
        }
    }

    pub fn reapply_for_scale_change(window: &WebviewWindow) {
        let Ok(hwnd) = valid_hwnd(window) else {
            return;
        };
        let key = hwnd as isize;
        let cached = hit_region_cache()
            .lock()
            .ok()
            .and_then(|cache| cache.get(&key).cloned());
        let Some(regions) = cached else {
            return;
        };
        if regions.is_empty() {
            unsafe {
                let _ = SetWindowRgn(hwnd, std::ptr::null_mut(), 1);
            }
            return;
        }
        let scale = window.scale_factor().unwrap_or(1.0).max(0.5);
        let _ = unsafe { apply_regions_to_hwnd(hwnd, &regions, scale) };
    }

    unsafe fn sample_menu_input_state() -> MenuInputState {
        let swapped = GetSystemMetrics(SM_SWAPBUTTON) != 0;
        let primary_vk = if swapped { VK_RBUTTON } else { VK_LBUTTON } as i32;
        let secondary_vk = if swapped { VK_LBUTTON } else { VK_RBUTTON } as i32;
        MenuInputState {
            primary_down: (GetAsyncKeyState(primary_vk) as u16 & 0x8000) != 0,
            secondary_down: (GetAsyncKeyState(secondary_vk) as u16 & 0x8000) != 0,
            escape_down: (GetAsyncKeyState(VK_ESCAPE as i32) as u16 & 0x8000) != 0,
        }
    }

    unsafe fn is_cursor_outside_hwnd(hwnd: HWND) -> bool {
        let mut pt = POINT { x: 0, y: 0 };
        if GetCursorPos(&mut pt) == 0 {
            return false;
        }
        // With SetWindowRgn active, transparent click-through areas inside GetWindowRect
        // hit the background window instead of the pet HWND (or its WebView2 child HWNDs).
        let hit = WindowFromPoint(pt);
        let on_pet_hwnd = !hit.is_null()
            && (hit == hwnd || GetAncestor(hit, GA_ROOT) == hwnd || IsChild(hwnd, hit) != 0);
        if !on_pet_hwnd {
            return true;
        }
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        let window_rect = if GetWindowRect(hwnd, &mut rect) != 0 {
            Some((rect.left, rect.top, rect.right, rect.bottom))
        } else {
            None
        };
        is_cursor_outside_pet_surface(on_pet_hwnd, pt.x, pt.y, window_rect)
    }

    unsafe fn teardown_menu_watch(hwnd: HWND) -> Option<AppHandle> {
        let key = hwnd as isize;
        let removed = MENU_WATCHES.with(|map| map.borrow_mut().remove(&key));
        if let Some(entry) = removed {
            if entry.timer_active {
                let _ = KillTimer(hwnd, PET_MENU_TIMER_ID);
            }
            let _ = RemoveWindowSubclass(hwnd, Some(on_pet_menu_message), PET_MENU_SUBCLASS_ID);
            Some(entry.app)
        } else {
            None
        }
    }

    unsafe extern "system" fn on_pet_menu_message(
        hwnd: HWND,
        msg: u32,
        wp: WPARAM,
        lp: LPARAM,
        id: usize,
        _: usize,
    ) -> LRESULT {
        let key = hwnd as isize;
        match msg {
            WM_TIMER if wp == PET_MENU_TIMER_ID => {
                if IsWindowVisible(hwnd) == 0 {
                    if let Some(app) = teardown_menu_watch(hwnd) {
                        let _ = app.emit_to(DESKTOP_PET_LABEL, EVENT_PET_MENU_DISMISS, ());
                    }
                } else {
                    let now_state = sample_menu_input_state();
                    let outside = is_cursor_outside_hwnd(hwnd);
                    let dismiss = MENU_WATCHES.with(|map| {
                        let mut map = map.borrow_mut();
                        let entry = map.get_mut(&key)?;
                        let prev = entry.prev_input;
                        entry.prev_input = now_state;
                        Some(should_dismiss_menu(prev, now_state, outside))
                    });
                    if dismiss == Some(true) {
                        if let Some(app) = teardown_menu_watch(hwnd) {
                            let _ = app.emit_to(DESKTOP_PET_LABEL, EVENT_PET_MENU_DISMISS, ());
                        }
                    }
                }
            }
            WM_NCDESTROY => {
                MENU_WATCHES.with(|map| {
                    if let Some(entry) = map.borrow_mut().remove(&key) {
                        if entry.timer_active {
                            let _ = KillTimer(hwnd, PET_MENU_TIMER_ID);
                        }
                    }
                });
                let _ = RemoveWindowSubclass(hwnd, Some(on_pet_menu_message), id);
                if let Ok(mut cache) = hit_region_cache().lock() {
                    cache.remove(&key);
                }
            }
            _ => {}
        }
        DefSubclassProc(hwnd, msg, wp, lp)
    }

    pub fn set_menu_open(window: &WebviewWindow, open: bool) -> Result<(), String> {
        let hwnd = match valid_hwnd(window) {
            Ok(h) => h,
            Err(_) if !open => return Ok(()),
            Err(err) => return Err(err),
        };
        let hwnd_raw = hwnd as isize;
        let app = window.app_handle().clone();
        window
            .run_on_main_thread(move || {
                let hwnd = hwnd_raw as HWND;
                if hwnd.is_null() || unsafe { IsWindow(hwnd) } == 0 {
                    MENU_WATCHES.with(|map| {
                        map.borrow_mut().remove(&hwnd_raw);
                    });
                    return;
                }
                if !open {
                    // SAFETY: running on owner UI thread for a live HWND.
                    unsafe {
                        let _ = teardown_menu_watch(hwnd);
                    }
                    return;
                }

                // SAFETY: running on owner UI thread; subclass forwards all messages and cleans up on close/destroy.
                unsafe {
                    let initial_input = sample_menu_input_state();
                    let already_installed =
                        MENU_WATCHES.with(|map| map.borrow().contains_key(&hwnd_raw));
                    if !already_installed
                        && SetWindowSubclass(
                            hwnd,
                            Some(on_pet_menu_message),
                            PET_MENU_SUBCLASS_ID,
                            0,
                        ) == 0
                    {
                        return;
                    }
                    MENU_WATCHES.with(|map| {
                        let mut map = map.borrow_mut();
                        let entry = map.entry(hwnd_raw).or_insert_with(|| MenuWatchEntry {
                            app,
                            timer_active: false,
                            prev_input: initial_input,
                        });
                        entry.prev_input = initial_input;
                        if !entry.timer_active
                            && SetTimer(hwnd, PET_MENU_TIMER_ID, PET_MENU_POLL_MS, None) != 0
                        {
                            entry.timer_active = true;
                        }
                    });
                }
            })
            .map_err(|e| format!("failed to schedule pet menu watcher update: {e}"))
    }

    pub fn remove(window: &WebviewWindow) {
        let Ok(raw_hwnd) = window.hwnd() else {
            return;
        };
        let hwnd_raw = raw_hwnd.0 as isize;
        if let Ok(mut cache) = hit_region_cache().lock() {
            cache.remove(&hwnd_raw);
        }
        let _ = window.run_on_main_thread(move || {
            let hwnd = hwnd_raw as HWND;
            if !hwnd.is_null() && unsafe { IsWindow(hwnd) } != 0 {
                unsafe {
                    let _ = teardown_menu_watch(hwnd);
                }
            } else {
                MENU_WATCHES.with(|map| {
                    map.borrow_mut().remove(&hwnd_raw);
                });
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_hit_regions_accepts_empty_and_clamps_radius() {
        assert!(sanitize_hit_regions(Vec::new()).unwrap().is_empty());

        let sanitized = sanitize_hit_regions(vec![
            PetHitRegion {
                x: 10.0,
                y: 20.0,
                width: 60.0,
                height: 40.0,
                radius: 99.0,
            },
            PetHitRegion {
                x: 0.0,
                y: 0.0,
                width: 30.0,
                height: 50.0,
                radius: -5.0,
            },
        ])
        .unwrap();

        assert_eq!(sanitized.len(), 2);
        assert_eq!(sanitized[0].radius, 20.0);
        assert_eq!(sanitized[1].radius, 0.0);
    }

    #[test]
    fn sanitize_hit_regions_rejects_non_finite_and_non_positive_dims() {
        let bad_cases = vec![
            PetHitRegion {
                x: f64::NAN,
                y: 0.0,
                width: 10.0,
                height: 10.0,
                radius: 0.0,
            },
            PetHitRegion {
                x: 0.0,
                y: f64::INFINITY,
                width: 10.0,
                height: 10.0,
                radius: 0.0,
            },
            PetHitRegion {
                x: 0.0,
                y: 0.0,
                width: 0.0,
                height: 10.0,
                radius: 0.0,
            },
            PetHitRegion {
                x: 0.0,
                y: 0.0,
                width: 10.0,
                height: -1.0,
                radius: 0.0,
            },
            PetHitRegion {
                x: 0.0,
                y: 0.0,
                width: 10.0,
                height: 10.0,
                radius: f64::NEG_INFINITY,
            },
        ];

        for bad in bad_cases {
            assert!(sanitize_hit_regions(vec![bad]).is_err());
        }
    }

    #[test]
    fn round_rect_conversion_adds_exclusive_border_padding_and_scales() {
        let region = PetHitRegion {
            x: 10.0,
            y: 20.0,
            width: 50.0,
            height: 40.0,
            radius: 8.0,
        };
        assert_eq!(
            region_to_win32_round_rect(&region, 1.0),
            (10, 20, 61, 61, 16, 16)
        );
        assert_eq!(
            region_to_win32_round_rect(&region, 1.5),
            (15, 30, 91, 91, 24, 24)
        );
        // Over-large radius clamps to half of min(width, height) = 20 -> diameter 40 * 2.0 = 80
        let over = PetHitRegion {
            radius: 500.0,
            ..region
        };
        assert_eq!(
            region_to_win32_round_rect(&over, 2.0),
            (20, 40, 121, 121, 80, 80)
        );
    }

    #[test]
    fn menu_dismiss_only_triggers_on_fresh_outside_click_or_fresh_escape() {
        let idle = MenuInputState {
            primary_down: false,
            secondary_down: false,
            escape_down: false,
        };
        let left_down = MenuInputState {
            primary_down: true,
            ..idle
        };
        let right_down = MenuInputState {
            secondary_down: true,
            ..idle
        };
        let esc_down = MenuInputState {
            escape_down: true,
            ..idle
        };

        // Fresh click inside window does NOT dismiss
        assert!(!should_dismiss_menu(idle, left_down, false));
        assert!(!should_dismiss_menu(idle, right_down, false));

        // Fresh click outside window DOES dismiss
        assert!(should_dismiss_menu(idle, left_down, true));
        assert!(should_dismiss_menu(idle, right_down, true));

        // Held button from menu open does NOT dismiss
        assert!(!should_dismiss_menu(right_down, right_down, true));
        assert!(!should_dismiss_menu(left_down, left_down, true));

        // Fresh Escape dismisses regardless of cursor position; held Escape does not re-trigger
        assert!(should_dismiss_menu(idle, esc_down, false));
        assert!(should_dismiss_menu(idle, esc_down, true));
        assert!(!should_dismiss_menu(esc_down, esc_down, true));

        // Rect boundary check (Win32 RECT right/bottom are exclusive)
        assert!(!point_outside_rect(100, 100, 100, 100, 256, 256));
        assert!(point_outside_rect(99, 100, 100, 100, 256, 256));
        assert!(point_outside_rect(256, 150, 100, 100, 256, 256));
        assert!(point_outside_rect(150, 256, 100, 100, 256, 256));
    }

    #[test]
    fn cursor_outside_pet_surface_treats_transparent_click_through_inside_rect_as_outside() {
        let rect = Some((100, 100, 256, 256));

        // Click on pet / mini-menu HWND inside bounding rect -> NOT outside (keeps menu open)
        assert!(!is_cursor_outside_pet_surface(true, 150, 150, rect));

        // Click inside GetWindowRect bounding box, but SetWindowRgn let it hit background app -> OUTSIDE!
        assert!(is_cursor_outside_pet_surface(false, 150, 150, rect));

        // Click completely outside GetWindowRect -> OUTSIDE regardless of hit flag
        assert!(is_cursor_outside_pet_surface(false, 50, 50, rect));
        assert!(is_cursor_outside_pet_surface(true, 300, 300, rect));

        // Missing rect fallback
        assert!(!is_cursor_outside_pet_surface(true, 150, 150, None));
        assert!(is_cursor_outside_pet_surface(false, 150, 150, None));
    }
}
