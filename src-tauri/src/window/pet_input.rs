//! Windows desktop-pet frameless protection, dynamic `WS_EX_TRANSPARENT` click-through hit
//! testing (zero `SetWindowRgn`, so overscan sprite canvases like Xiaoman's 1.3x canvas are never
//! visually clipped and Windows never falls back to a Win7 Basic titlebar), and outside-click /
//! Escape dismiss watcher for the non-activating right-click menu.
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
/// An empty vector is allowed and signals "disable dynamic passthrough" so the pet never becomes unclickable.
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
const WIN32_WS_MAXIMIZEBOX: u32 = 0x0001_0000;
#[cfg(any(target_os = "windows", test))]
const WIN32_WS_MINIMIZEBOX: u32 = 0x0002_0000;
#[cfg(any(target_os = "windows", test))]
const WIN32_WS_THICKFRAME: u32 = 0x0004_0000;
#[cfg(any(target_os = "windows", test))]
const WIN32_WS_SYSMENU: u32 = 0x0008_0000;
#[cfg(any(target_os = "windows", test))]
const WIN32_WS_DLGFRAME: u32 = 0x0040_0000;
#[cfg(any(target_os = "windows", test))]
const WIN32_WS_BORDER: u32 = 0x0080_0000;
#[cfg(any(target_os = "windows", test))]
const WIN32_WS_CAPTION: u32 = 0x00C0_0000;
#[cfg(any(target_os = "windows", test))]
const WIN32_WS_POPUP: u32 = 0x8000_0000;

#[cfg(any(target_os = "windows", test))]
const WIN32_BORDERLESS_STRIP_STYLE_MASK: u32 = WIN32_WS_CAPTION
    | WIN32_WS_THICKFRAME
    | WIN32_WS_MINIMIZEBOX
    | WIN32_WS_MAXIMIZEBOX
    | WIN32_WS_SYSMENU
    | WIN32_WS_BORDER
    | WIN32_WS_DLGFRAME;

#[cfg(any(target_os = "windows", test))]
const WIN32_WS_EX_DLGMODALFRAME: u32 = 0x0000_0001;
#[cfg(any(target_os = "windows", test))]
const WIN32_WS_EX_WINDOWEDGE: u32 = 0x0000_0100;
#[cfg(any(target_os = "windows", test))]
const WIN32_WS_EX_CLIENTEDGE: u32 = 0x0000_0200;

#[cfg(any(target_os = "windows", test))]
const WIN32_BORDERLESS_STRIP_EX_STYLE_MASK: u32 =
    WIN32_WS_EX_WINDOWEDGE | WIN32_WS_EX_CLIENTEDGE | WIN32_WS_EX_DLGMODALFRAME;

/// Clear all Win32 caption/border/frame bits (`WS_CAPTION | WS_THICKFRAME | WS_MINIMIZEBOX |
/// WS_MAXIMIZEBOX | WS_SYSMENU | WS_BORDER | WS_DLGFRAME`) and enforce `WS_POPUP` (`0x8000_0000`).
///
/// Done in `u32` so bit 31 (`WS_POPUP`) never suffers 64-bit sign-extension mismatches when
/// comparing against `GetWindowLongPtrW(hwnd, GWL_STYLE) as u32`.
#[cfg(any(target_os = "windows", test))]
pub(crate) fn strip_borderless_popup_style(style: u32) -> u32 {
    (style & !WIN32_BORDERLESS_STRIP_STYLE_MASK) | WIN32_WS_POPUP
}

/// Clear Win32 non-client edge extended styles (`WS_EX_WINDOWEDGE | WS_EX_CLIENTEDGE |
/// WS_EX_DLGMODALFRAME`) while preserving tool-window, layered, click-through, and other flags.
#[cfg(any(target_os = "windows", test))]
pub(crate) fn strip_borderless_popup_ex_style(ex_style: u32) -> u32 {
    ex_style & !WIN32_BORDERLESS_STRIP_EX_STYLE_MASK
}

/// Rounded-rectangle hit test for a single logical CSS-pixel region.
#[cfg(any(target_os = "windows", test))]
fn point_hits_region(local_x: f64, local_y: f64, region: &PetHitRegion) -> bool {
    let x = local_x - region.x;
    let y = local_y - region.y;
    if x < 0.0 || y < 0.0 || x >= region.width || y >= region.height {
        return false;
    }
    let r = region
        .radius
        .clamp(0.0, region.width.min(region.height) * 0.5);
    if r <= 0.0 {
        return true;
    }
    let dx = (r - x.min(region.width - x)).max(0.0);
    let dy = (r - y.min(region.height - y)).max(0.0);
    dx * dx + dy * dy <= r * r
}

/// Return `true` when `(local_x, local_y)` (logical CSS px relative to client top-left) falls
/// inside any interactive hit region (pet actor, bubble, mini-menu, badge, or prop).
#[cfg(any(target_os = "windows", test))]
pub(crate) fn point_hits_any_region(
    local_x: f64,
    local_y: f64,
    regions: &[PetHitRegion],
) -> bool {
    regions
        .iter()
        .any(|region| point_hits_region(local_x, local_y, region))
}

#[cfg(any(target_os = "windows", test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct MenuInputState {
    primary_down: bool,
    secondary_down: bool,
    escape_down: bool,
    primary_pressed: bool,
    secondary_pressed: bool,
    escape_pressed: bool,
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
    let fresh_escape = !prev.escape_down && (now.escape_down || now.escape_pressed);
    if fresh_escape {
        return true;
    }
    let fresh_primary = !prev.primary_down && (now.primary_down || now.primary_pressed);
    let fresh_secondary = !prev.secondary_down && (now.secondary_down || now.secondary_pressed);
    (fresh_primary || fresh_secondary) && cursor_outside_window
}

#[cfg(any(target_os = "windows", test))]
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct PassthroughGate {
    passthrough_enabled: bool,
    ghost_suspended: bool,
    drag_suspended: bool,
    menu_open: bool,
}

#[cfg(any(target_os = "windows", test))]
impl PassthroughGate {
    fn is_suspended(&self) -> bool {
        self.ghost_suspended || self.drag_suspended
    }

    fn can_probe_hit_test(&self, has_regions: bool) -> bool {
        !self.is_suspended() && self.passthrough_enabled && !self.menu_open && has_regions
    }

    /// Returns `(should_probe_if_visible, should_ensure_clickable)`.
    fn on_set_hit_regions(&mut self, apply_now: bool, has_regions: bool) -> (bool, bool) {
        if !apply_now || self.is_suspended() {
            self.passthrough_enabled = false;
            return (false, false);
        }
        if !has_regions {
            self.passthrough_enabled = false;
            return (false, true);
        }
        self.passthrough_enabled = true;
        (!self.menu_open, false)
    }

    fn on_clear_for_drag(&mut self) {
        self.drag_suspended = true;
        self.passthrough_enabled = false;
    }

    fn on_suspend_for_ghost(&mut self) {
        self.ghost_suspended = true;
        self.passthrough_enabled = false;
    }

    /// Scale-factor changes must NEVER clear `ghost_suspended` or `drag_suspended`.
    fn on_reapply_for_scale_change(&mut self, has_regions: bool) -> bool {
        if self.is_suspended() {
            return false;
        }
        if !has_regions {
            self.passthrough_enabled = false;
            return false;
        }
        self.passthrough_enabled = true;
        !self.menu_open
    }

    fn on_resume_from_ghost(&mut self, has_regions: bool) -> bool {
        self.ghost_suspended = false;
        self.on_reapply_for_scale_change(has_regions)
    }

    fn on_resume_after_drag(&mut self, has_regions: bool) -> bool {
        self.drag_suspended = false;
        self.on_reapply_for_scale_change(has_regions)
    }
}

#[cfg(any(target_os = "windows", test))]
fn should_run_hit_test_probe(window_visible: bool, assume_visible: bool) -> bool {
    window_visible || assume_visible
}

/// Install the desktop-pet Win32 frameless & input subclass immediately after window creation
/// (before the window is shown) with 0 active timers until hit regions or the menu activate.
/// On non-Windows platforms this is a clean no-op.
pub fn install(window: &WebviewWindow) {
    #[cfg(target_os = "windows")]
    {
        windows::install(window);
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = window;
    }
}

/// Validate, cache, and activate dynamic `WS_EX_TRANSPARENT` hit testing for the desktop-pet
/// window. On non-Windows platforms this validates input and returns `Ok(())`.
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

/// Validate and cache hit regions without activating dynamic passthrough (used while dragging,
/// in Ghost click-through mode, or while hidden). Never mutates `WS_EX_TRANSPARENT`.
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

/// Temporarily pause dynamic passthrough and ensure the window is clickable (`WS_EX_TRANSPARENT = false`)
/// while keeping cached logical regions intact (used during active drag).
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

/// Pause dynamic passthrough and stop the hit-test timer when entering Ghost mode, WITHOUT
/// clearing `WS_EX_TRANSPARENT` so `pet.rs` retains full control of Ghost click-through.
pub fn suspend_for_ghost(window: &WebviewWindow) {
    #[cfg(target_os = "windows")]
    {
        windows::suspend_for_ghost(window);
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = window;
    }
}

/// Re-evaluate dynamic passthrough after a DPI/scale-factor change WITHOUT clearing Ghost or
/// active-drag suspension flags.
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

/// Clear Ghost click-through suspension and resume dynamic passthrough when not dragging or
/// displaying the right-click menu.
pub fn resume_from_ghost(window: &WebviewWindow) {
    #[cfg(target_os = "windows")]
    {
        windows::resume_from_ghost(window);
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = window;
    }
}

/// Clear drag suspension after drag finishes and resume dynamic passthrough when not in Ghost
/// mode or displaying the right-click menu.
pub fn resume_after_drag(window: &WebviewWindow) {
    #[cfg(target_os = "windows")]
    {
        windows::resume_after_drag(window);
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

/// Clean up cached hit regions, stop any timers, and remove the subclass on window destruction.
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
    use std::time::{Duration, Instant};
    use tauri::{AppHandle, Emitter, Manager};
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, VK_ESCAPE, VK_LBUTTON, VK_RBUTTON,
    };
    use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetAncestor, GetCursorPos, GetSystemMetrics, GetWindowLongPtrW, GetWindowRect,
        GetWindowThreadProcessId, IsChild, IsWindow, IsWindowVisible, KillTimer, SetTimer,
        WindowFromPoint, GA_ROOT, GWL_EXSTYLE, GWL_STYLE, SM_SWAPBUTTON, STYLESTRUCT,
        WM_NCACTIVATE, WM_NCDESTROY, WM_NCPAINT, WM_SHOWWINDOW, WM_STYLECHANGING, WM_TIMER,
        WS_EX_TRANSPARENT,
    };

    use crate::window::pet::DESKTOP_PET_LABEL;

    const PET_INPUT_SUBCLASS_ID: usize = 4;
    const PET_MENU_TIMER_ID: usize = 0x5A4F;
    const PET_MENU_POLL_MS: u32 = 16;
    const PET_HIT_TEST_TIMER_ID: usize = 0x5A50;
    const PET_HIT_TEST_FAST_POLL_MS: u32 = 80;
    const PET_HIT_TEST_IDLE_POLL_MS: u32 = 250;
    const PET_HIT_TEST_STATIONARY_BACKOFF: Duration = Duration::from_secs(3);

    struct PetInputEntry {
        app: AppHandle,
        window: WebviewWindow,
        cached_regions: Vec<PetHitRegion>,
        gate: PassthroughGate,
        current_transparent: Option<bool>,
        last_cursor_pt: Option<(i32, i32)>,
        last_probe_key: Option<(i32, i32, i32, i32)>,
        last_move_at: Instant,
        timer_interval_ms: u32,
        menu_timer_active: bool,
        prev_input: MenuInputState,
    }

    thread_local! {
        static PET_INPUTS: RefCell<HashMap<isize, PetInputEntry>> = RefCell::new(HashMap::new());
    }

    fn valid_hwnd(window: &WebviewWindow) -> Result<HWND, String> {
        let raw_hwnd = window.hwnd().map_err(|e| e.to_string())?;
        let hwnd = raw_hwnd.0 as HWND;
        if hwnd.is_null() || unsafe { IsWindow(hwnd) } == 0 {
            return Err("desktop-pet HWND is null or invalid".into());
        }
        Ok(hwnd)
    }

    unsafe fn read_hwnd_transparent(hwnd: HWND) -> bool {
        (GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT) != 0
    }

    fn dispatch_to_ui_thread<F>(window: &WebviewWindow, hwnd: HWND, wait_sync: bool, f: F)
    where
        F: FnOnce(HWND) + Send + 'static,
    {
        let owner_tid = unsafe { GetWindowThreadProcessId(hwnd, std::ptr::null_mut()) };
        let current_tid = unsafe { GetCurrentThreadId() };
        if owner_tid != 0 && owner_tid == current_tid {
            f(hwnd);
            return;
        }
        let hwnd_raw = hwnd as isize;
        if wait_sync {
            let (tx, rx) = std::sync::mpsc::sync_channel::<()>(1);
            if window
                .run_on_main_thread(move || {
                    let h = hwnd_raw as HWND;
                    if !h.is_null() && unsafe { IsWindow(h) } != 0 {
                        f(h);
                    }
                    let _ = tx.send(());
                })
                .is_ok()
            {
                let _ = rx.recv_timeout(Duration::from_millis(500));
            }
        } else {
            let _ = window.run_on_main_thread(move || {
                let h = hwnd_raw as HWND;
                if !h.is_null() && unsafe { IsWindow(h) } != 0 {
                    f(h);
                }
            });
        }
    }

    unsafe fn set_hit_test_timer_interval(hwnd: HWND, entry: &mut PetInputEntry, target_ms: u32) {
        if entry.timer_interval_ms == target_ms {
            return;
        }
        if target_ms == 0 {
            let _ = KillTimer(hwnd, PET_HIT_TEST_TIMER_ID);
            entry.timer_interval_ms = 0;
        } else if SetTimer(hwnd, PET_HIT_TEST_TIMER_ID, target_ms, None) != 0 {
            entry.timer_interval_ms = target_ms;
        }
    }

    unsafe fn sample_menu_input_state() -> MenuInputState {
        let swapped = GetSystemMetrics(SM_SWAPBUTTON) != 0;
        let primary_vk = if swapped { VK_RBUTTON } else { VK_LBUTTON } as i32;
        let secondary_vk = if swapped { VK_LBUTTON } else { VK_RBUTTON } as i32;
        let primary_raw = GetAsyncKeyState(primary_vk) as u16;
        let secondary_raw = GetAsyncKeyState(secondary_vk) as u16;
        let escape_raw = GetAsyncKeyState(VK_ESCAPE as i32) as u16;
        MenuInputState {
            primary_down: (primary_raw & 0x8000) != 0,
            secondary_down: (secondary_raw & 0x8000) != 0,
            escape_down: (escape_raw & 0x8000) != 0,
            primary_pressed: (primary_raw & 0x0001) != 0,
            secondary_pressed: (secondary_raw & 0x0001) != 0,
            escape_pressed: (escape_raw & 0x0001) != 0,
        }
    }

    unsafe fn is_cursor_outside_hwnd(
        hwnd: HWND,
        window: &WebviewWindow,
        cached_regions: &[PetHitRegion],
    ) -> bool {
        let mut pt = POINT { x: 0, y: 0 };
        if GetCursorPos(&mut pt) == 0 {
            return false;
        }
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
        if is_cursor_outside_pet_surface(on_pet_hwnd, pt.x, pt.y, window_rect) {
            return true;
        }
        // While menu_open is true, WS_EX_TRANSPARENT is false for the full window so clicking
        // in the transparent margin around the menu/pet hits our HWND; check logical hit regions
        // so transparent-margin clicks also dismiss the menu immediately.
        if !cached_regions.is_empty() {
            if let Some((left, top, _, _)) = window_rect {
                let scale = window.scale_factor().unwrap_or(1.0).max(0.5);
                let local_x = (pt.x - left) as f64 / scale;
                let local_y = (pt.y - top) as f64 / scale;
                return !point_hits_any_region(local_x, local_y, cached_regions);
            }
        }
        false
    }

    unsafe fn install_subclass_on_ui_thread(hwnd: HWND, window: WebviewWindow) -> bool {
        if hwnd.is_null() || IsWindow(hwnd) == 0 {
            return false;
        }
        crate::platform::windows::enforce_desktop_pet_popup_frame(hwnd);

        let key = hwnd as isize;
        let already_installed = PET_INPUTS.with(|map| map.borrow().contains_key(&key));
        if already_installed {
            return true;
        }
        // SAFETY: runs on the HWND's owning UI thread; subclass forwards all non-intercepted
        // messages and cleans itself up on `WM_NCDESTROY` or explicit `remove()`.
        if SetWindowSubclass(hwnd, Some(on_pet_input_message), PET_INPUT_SUBCLASS_ID, 0) == 0 {
            return false;
        }
        let app = window.app_handle().clone();
        let initial_input = sample_menu_input_state();
        let initial_transparent = read_hwnd_transparent(hwnd);
        PET_INPUTS.with(|map| {
            map.borrow_mut().insert(
                key,
                PetInputEntry {
                    app,
                    window,
                    cached_regions: Vec::new(),
                    gate: PassthroughGate::default(),
                    current_transparent: Some(initial_transparent),
                    last_cursor_pt: None,
                    last_probe_key: None,
                    last_move_at: Instant::now(),
                    timer_interval_ms: 0,
                    menu_timer_active: false,
                    prev_input: initial_input,
                },
            );
        });
        true
    }

    unsafe fn ensure_clickable_if_not_ghost(hwnd: HWND) {
        let key = hwnd as isize;
        let win_to_clear: Option<WebviewWindow> = PET_INPUTS.with(|map| {
            let mut map = map.borrow_mut();
            let entry = map.get_mut(&key)?;
            if entry.gate.ghost_suspended {
                return None;
            }
            let actual_transparent = read_hwnd_transparent(hwnd);
            entry.current_transparent = Some(actual_transparent);
            if actual_transparent {
                Some(entry.window.clone())
            } else {
                None
            }
        });
        if let Some(win) = win_to_clear {
            if crate::platform::windows::set_desktop_pet_click_through(&win, false).is_ok() {
                PET_INPUTS.with(|map| {
                    if let Some(entry) = map.borrow_mut().get_mut(&key) {
                        if !entry.gate.ghost_suspended {
                            entry.current_transparent = Some(false);
                        }
                    }
                });
            }
        }
    }

    unsafe fn evaluate_pet_hit_test(hwnd: HWND, force_probe: bool, assume_visible: bool) {
        let key = hwnd as isize;
        if !should_run_hit_test_probe(IsWindowVisible(hwnd) != 0, assume_visible) {
            PET_INPUTS.with(|map| {
                if let Some(entry) = map.borrow_mut().get_mut(&key) {
                    set_hit_test_timer_interval(hwnd, entry, 0);
                    entry.last_cursor_pt = None;
                    entry.last_probe_key = None;
                }
            });
            return;
        }

        let mut pt = POINT { x: 0, y: 0 };
        if GetCursorPos(&mut pt) == 0 {
            return;
        }
        let cur_pt = (pt.x, pt.y);
        let now = Instant::now();

        let mut rect = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        let got_rect = GetWindowRect(hwnd, &mut rect) != 0;

        let update_action: Option<(WebviewWindow, bool)> = PET_INPUTS.with(|map| {
            let mut map = map.borrow_mut();
            let entry = map.get_mut(&key)?;
            if !entry.gate.can_probe_hit_test(!entry.cached_regions.is_empty()) {
                set_hit_test_timer_interval(hwnd, entry, 0);
                return None;
            }

            let cursor_in_rect = got_rect
                && !point_outside_rect(pt.x, pt.y, rect.left, rect.top, rect.right, rect.bottom);
            let probe_key = (pt.x, pt.y, rect.left, rect.top);

            if !force_probe && entry.last_cursor_pt == Some(cur_pt) {
                if !cursor_in_rect && entry.current_transparent == Some(true) {
                    // O(1) stationary early return outside the window rect: back off after >3s.
                    if now.duration_since(entry.last_move_at) >= PET_HIT_TEST_STATIONARY_BACKOFF {
                        set_hit_test_timer_interval(hwnd, entry, PET_HIT_TEST_IDLE_POLL_MS);
                    }
                    return None;
                }
                if cursor_in_rect && entry.last_probe_key == Some(probe_key) {
                    // Cursor and pet window are both stationary inside rect: stay responsive at 80ms
                    // with O(1) early return.
                    set_hit_test_timer_interval(hwnd, entry, PET_HIT_TEST_FAST_POLL_MS);
                    return None;
                }
            } else {
                entry.last_cursor_pt = Some(cur_pt);
                entry.last_move_at = now;
            }

            entry.last_probe_key = Some(probe_key);
            set_hit_test_timer_interval(hwnd, entry, PET_HIT_TEST_FAST_POLL_MS);

            let want_transparent = if !cursor_in_rect {
                true
            } else {
                let scale = entry.window.scale_factor().unwrap_or(1.0).max(0.5);
                let local_x = (pt.x - rect.left) as f64 / scale;
                let local_y = (pt.y - rect.top) as f64 / scale;
                !point_hits_any_region(local_x, local_y, &entry.cached_regions)
            };

            if entry.current_transparent != Some(want_transparent) {
                Some((entry.window.clone(), want_transparent))
            } else {
                None
            }
        });

        if let Some((win, want_transparent)) = update_action {
            if crate::platform::windows::set_desktop_pet_click_through(&win, want_transparent)
                .is_ok()
            {
                PET_INPUTS.with(|map| {
                    if let Some(entry) = map.borrow_mut().get_mut(&key) {
                        if !entry.gate.ghost_suspended {
                            entry.current_transparent = Some(want_transparent);
                        }
                    }
                });
            }
        }
    }

    /// Stop the menu outside-click timer while keeping the frameless protection subclass installed.
    /// Returns `(Some(app), resume_hit_test)` if a menu timer was actually active.
    unsafe fn stop_menu_watch(hwnd: HWND) -> (Option<AppHandle>, bool) {
        let key = hwnd as isize;
        let (stopped_app, resume_hit_test) = PET_INPUTS.with(|map| {
            let mut map = map.borrow_mut();
            let Some(entry) = map.get_mut(&key) else {
                return (None, false);
            };
            entry.gate.menu_open = false;
            let resume = entry.gate.can_probe_hit_test(!entry.cached_regions.is_empty());
            if entry.menu_timer_active {
                entry.menu_timer_active = false;
                (Some(entry.app.clone()), resume)
            } else {
                (None, resume)
            }
        });
        if stopped_app.is_some() {
            let _ = KillTimer(hwnd, PET_MENU_TIMER_ID);
        }
        (stopped_app, resume_hit_test)
    }

    unsafe fn teardown_subclass(hwnd: HWND) {
        let key = hwnd as isize;
        let removed = PET_INPUTS.with(|map| map.borrow_mut().remove(&key));
        if let Some(entry) = removed {
            if entry.timer_interval_ms != 0 {
                let _ = KillTimer(hwnd, PET_HIT_TEST_TIMER_ID);
            }
            if entry.menu_timer_active {
                let _ = KillTimer(hwnd, PET_MENU_TIMER_ID);
            }
            let _ = RemoveWindowSubclass(hwnd, Some(on_pet_input_message), PET_INPUT_SUBCLASS_ID);
        }
    }

    unsafe extern "system" fn on_pet_input_message(
        hwnd: HWND,
        msg: u32,
        wp: WPARAM,
        lp: LPARAM,
        id: usize,
        _: usize,
    ) -> LRESULT {
        let key = hwnd as isize;
        match msg {
            // Strictly forbid GDI Win7 Basic non-client border/titlebar painting.
            WM_NCPAINT => return 0,
            WM_NCACTIVATE => return 1,
            // Prevent tao or Windows from ever re-adding WS_CAPTION / WS_SYSMENU / WS_THICKFRAME
            // or non-client edge extended styles after creation.
            WM_STYLECHANGING => {
                if lp != 0 {
                    let ss = lp as *mut STYLESTRUCT;
                    match wp as i32 {
                        GWL_STYLE => {
                            (*ss).styleNew = strip_borderless_popup_style((*ss).styleNew);
                        }
                        GWL_EXSTYLE => {
                            (*ss).styleNew = strip_borderless_popup_ex_style((*ss).styleNew);
                        }
                        _ => {}
                    }
                }
            }
            WM_SHOWWINDOW => {
                let shown = wp != 0;
                let (dismiss_app, should_probe) = PET_INPUTS.with(|map| {
                    let mut map = map.borrow_mut();
                    let Some(entry) = map.get_mut(&key) else {
                        return (None, false);
                    };
                    entry.last_cursor_pt = None;
                    entry.last_probe_key = None;
                    entry.last_move_at = Instant::now();
                    if !shown {
                        set_hit_test_timer_interval(hwnd, entry, 0);
                        entry.gate.menu_open = false;
                        let dismiss = if entry.menu_timer_active {
                            entry.menu_timer_active = false;
                            Some(entry.app.clone())
                        } else {
                            None
                        };
                        (dismiss, false)
                    } else {
                        entry.current_transparent = Some(read_hwnd_transparent(hwnd));
                        let probe = entry.gate.can_probe_hit_test(!entry.cached_regions.is_empty());
                        (None, probe)
                    }
                });
                if let Some(app) = dismiss_app {
                    let _ = KillTimer(hwnd, PET_MENU_TIMER_ID);
                    let _ = app.emit_to(DESKTOP_PET_LABEL, EVENT_PET_MENU_DISMISS, ());
                } else if should_probe {
                    let ret = DefSubclassProc(hwnd, msg, wp, lp);
                    evaluate_pet_hit_test(hwnd, true, true);
                    return ret;
                }
            }
            WM_TIMER if wp == PET_HIT_TEST_TIMER_ID => {
                evaluate_pet_hit_test(hwnd, false, false);
            }
            WM_TIMER if wp == PET_MENU_TIMER_ID => {
                if IsWindowVisible(hwnd) == 0 {
                    let (stopped_app, _) = stop_menu_watch(hwnd);
                    if let Some(app) = stopped_app {
                        let _ = app.emit_to(DESKTOP_PET_LABEL, EVENT_PET_MENU_DISMISS, ());
                    }
                } else {
                    let snapshot = PET_INPUTS.with(|map| {
                        let map = map.borrow();
                        let entry = map.get(&key)?;
                        if !entry.menu_timer_active {
                            return None;
                        }
                        Some((entry.window.clone(), entry.cached_regions.clone()))
                    });
                    if let Some((win, regions)) = snapshot {
                        let now_state = sample_menu_input_state();
                        let outside = is_cursor_outside_hwnd(hwnd, &win, &regions);
                        let dismiss = PET_INPUTS.with(|map| {
                            let mut map = map.borrow_mut();
                            let entry = map.get_mut(&key)?;
                            if !entry.menu_timer_active {
                                return None;
                            }
                            let prev = entry.prev_input;
                            entry.prev_input = now_state;
                            Some(should_dismiss_menu(prev, now_state, outside))
                        });
                        if dismiss == Some(true) {
                            let (stopped_app, resume_hit_test) = stop_menu_watch(hwnd);
                            if let Some(app) = stopped_app {
                                let _ = app.emit_to(DESKTOP_PET_LABEL, EVENT_PET_MENU_DISMISS, ());
                            }
                            if resume_hit_test {
                                evaluate_pet_hit_test(hwnd, true, false);
                            }
                        }
                    }
                }
            }
            WM_NCDESTROY => {
                PET_INPUTS.with(|map| {
                    if let Some(entry) = map.borrow_mut().remove(&key) {
                        if entry.timer_interval_ms != 0 {
                            let _ = KillTimer(hwnd, PET_HIT_TEST_TIMER_ID);
                        }
                        if entry.menu_timer_active {
                            let _ = KillTimer(hwnd, PET_MENU_TIMER_ID);
                        }
                    }
                });
                let _ = RemoveWindowSubclass(hwnd, Some(on_pet_input_message), id);
            }
            _ => {}
        }
        DefSubclassProc(hwnd, msg, wp, lp)
    }

    pub fn install(window: &WebviewWindow) {
        let Ok(hwnd) = valid_hwnd(window) else {
            return;
        };
        let win = window.clone();
        dispatch_to_ui_thread(window, hwnd, true, move |h| unsafe {
            let _ = install_subclass_on_ui_thread(h, win);
        });
    }

    pub fn set_hit_regions(
        window: &WebviewWindow,
        regions: Vec<PetHitRegion>,
        apply_now: bool,
    ) -> Result<(), String> {
        let hwnd = valid_hwnd(window)?;
        let win = window.clone();
        dispatch_to_ui_thread(window, hwnd, false, move |h| unsafe {
            if !install_subclass_on_ui_thread(h, win) {
                return;
            }
            let key = h as isize;
            let (should_probe, ensure_clickable) = PET_INPUTS.with(|map| {
                let mut map = map.borrow_mut();
                let Some(entry) = map.get_mut(&key) else {
                    return (false, false);
                };
                entry.cached_regions = regions;
                entry.last_probe_key = None;
                let (can_probe, ensure_clickable) = entry
                    .gate
                    .on_set_hit_regions(apply_now, !entry.cached_regions.is_empty());
                if !entry.gate.passthrough_enabled {
                    set_hit_test_timer_interval(h, entry, 0);
                }
                (can_probe && IsWindowVisible(h) != 0, ensure_clickable)
            });
            if ensure_clickable {
                ensure_clickable_if_not_ghost(h);
            } else if should_probe {
                evaluate_pet_hit_test(h, true, false);
            }
        });
        Ok(())
    }

    pub fn clear_hit_regions(window: &WebviewWindow) {
        let Ok(hwnd) = valid_hwnd(window) else {
            return;
        };
        let win = window.clone();
        dispatch_to_ui_thread(window, hwnd, true, move |h| unsafe {
            if !install_subclass_on_ui_thread(h, win) {
                return;
            }
            let key = h as isize;
            PET_INPUTS.with(|map| {
                if let Some(entry) = map.borrow_mut().get_mut(&key) {
                    entry.gate.on_clear_for_drag();
                    entry.last_probe_key = None;
                    set_hit_test_timer_interval(h, entry, 0);
                }
            });
            ensure_clickable_if_not_ghost(h);
        });
    }

    pub fn suspend_for_ghost(window: &WebviewWindow) {
        let Ok(hwnd) = valid_hwnd(window) else {
            return;
        };
        let win = window.clone();
        dispatch_to_ui_thread(window, hwnd, true, move |h| unsafe {
            if !install_subclass_on_ui_thread(h, win) {
                return;
            }
            let key = h as isize;
            PET_INPUTS.with(|map| {
                if let Some(entry) = map.borrow_mut().get_mut(&key) {
                    entry.gate.on_suspend_for_ghost();
                    entry.current_transparent = Some(true);
                    entry.last_cursor_pt = None;
                    entry.last_probe_key = None;
                    set_hit_test_timer_interval(h, entry, 0);
                }
            });
        });
    }

    pub fn reapply_for_scale_change(window: &WebviewWindow) {
        let Ok(hwnd) = valid_hwnd(window) else {
            return;
        };
        let win = window.clone();
        dispatch_to_ui_thread(window, hwnd, false, move |h| unsafe {
            if !install_subclass_on_ui_thread(h, win) {
                return;
            }
            let key = h as isize;
            let should_probe = PET_INPUTS.with(|map| {
                let mut map = map.borrow_mut();
                let Some(entry) = map.get_mut(&key) else {
                    return false;
                };
                if entry.gate.is_suspended() {
                    return false;
                }
                entry.current_transparent = Some(read_hwnd_transparent(h));
                entry.last_cursor_pt = None;
                entry.last_probe_key = None;
                let can_probe = entry
                    .gate
                    .on_reapply_for_scale_change(!entry.cached_regions.is_empty());
                if !entry.gate.passthrough_enabled {
                    set_hit_test_timer_interval(h, entry, 0);
                }
                can_probe && IsWindowVisible(h) != 0
            });
            if should_probe {
                evaluate_pet_hit_test(h, true, false);
            }
        });
    }

    pub fn resume_from_ghost(window: &WebviewWindow) {
        let Ok(hwnd) = valid_hwnd(window) else {
            return;
        };
        let win = window.clone();
        dispatch_to_ui_thread(window, hwnd, false, move |h| unsafe {
            if !install_subclass_on_ui_thread(h, win) {
                return;
            }
            let key = h as isize;
            let should_probe = PET_INPUTS.with(|map| {
                let mut map = map.borrow_mut();
                let Some(entry) = map.get_mut(&key) else {
                    return false;
                };
                let can_probe = entry
                    .gate
                    .on_resume_from_ghost(!entry.cached_regions.is_empty());
                if entry.gate.is_suspended() {
                    return false;
                }
                entry.current_transparent = Some(read_hwnd_transparent(h));
                entry.last_cursor_pt = None;
                entry.last_probe_key = None;
                if !entry.gate.passthrough_enabled {
                    set_hit_test_timer_interval(h, entry, 0);
                }
                can_probe && IsWindowVisible(h) != 0
            });
            if should_probe {
                evaluate_pet_hit_test(h, true, false);
            }
        });
    }

    pub fn resume_after_drag(window: &WebviewWindow) {
        let Ok(hwnd) = valid_hwnd(window) else {
            return;
        };
        let win = window.clone();
        dispatch_to_ui_thread(window, hwnd, false, move |h| unsafe {
            if !install_subclass_on_ui_thread(h, win) {
                return;
            }
            let key = h as isize;
            let should_probe = PET_INPUTS.with(|map| {
                let mut map = map.borrow_mut();
                let Some(entry) = map.get_mut(&key) else {
                    return false;
                };
                let can_probe = entry
                    .gate
                    .on_resume_after_drag(!entry.cached_regions.is_empty());
                if entry.gate.is_suspended() {
                    return false;
                }
                entry.current_transparent = Some(read_hwnd_transparent(h));
                entry.last_cursor_pt = None;
                entry.last_probe_key = None;
                if !entry.gate.passthrough_enabled {
                    set_hit_test_timer_interval(h, entry, 0);
                }
                can_probe && IsWindowVisible(h) != 0
            });
            if should_probe {
                evaluate_pet_hit_test(h, true, false);
            }
        });
    }

    pub fn set_menu_open(window: &WebviewWindow, open: bool) -> Result<(), String> {
        let hwnd = match valid_hwnd(window) {
            Ok(h) => h,
            Err(_) if !open => return Ok(()),
            Err(err) => return Err(err),
        };
        let win = window.clone();
        dispatch_to_ui_thread(window, hwnd, false, move |h| unsafe {
            if !open {
                let (_, resume_hit_test) = stop_menu_watch(h);
                if resume_hit_test && IsWindowVisible(h) != 0 {
                    evaluate_pet_hit_test(h, true, false);
                }
                return;
            }

            if !install_subclass_on_ui_thread(h, win) {
                return;
            }
            let key = h as isize;
            let initial_input = sample_menu_input_state();
            let suspended = PET_INPUTS.with(|map| {
                let mut map = map.borrow_mut();
                let Some(entry) = map.get_mut(&key) else {
                    return true;
                };
                if entry.gate.is_suspended() {
                    return true;
                }
                entry.gate.menu_open = true;
                set_hit_test_timer_interval(h, entry, 0);
                entry.prev_input = initial_input;
                if !entry.menu_timer_active
                    && SetTimer(h, PET_MENU_TIMER_ID, PET_MENU_POLL_MS, None) != 0
                {
                    entry.menu_timer_active = true;
                }
                false
            });
            if !suspended {
                ensure_clickable_if_not_ghost(h);
            }
        });
        Ok(())
    }

    pub fn remove(window: &WebviewWindow) {
        let Ok(raw_hwnd) = window.hwnd() else {
            return;
        };
        let hwnd_raw = raw_hwnd.0 as isize;
        let hwnd = hwnd_raw as HWND;
        let owner_tid = if !hwnd.is_null() && unsafe { IsWindow(hwnd) } != 0 {
            unsafe { GetWindowThreadProcessId(hwnd, std::ptr::null_mut()) }
        } else {
            0
        };
        if owner_tid != 0 && owner_tid == unsafe { GetCurrentThreadId() } {
            unsafe {
                teardown_subclass(hwnd);
            }
            return;
        }
        let _ = window.run_on_main_thread(move || {
            let hwnd = hwnd_raw as HWND;
            if !hwnd.is_null() && unsafe { IsWindow(hwnd) } != 0 {
                unsafe {
                    teardown_subclass(hwnd);
                }
            } else {
                PET_INPUTS.with(|map| {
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
    fn point_hits_any_region_handles_rects_rounded_corners_and_multiple_regions() {
        let regions = vec![
            // Pet body rounded rect
            PetHitRegion {
                x: 80.0,
                y: 120.0,
                width: 96.0,
                height: 96.0,
                radius: 20.0,
            },
            // Sharp-cornered speech bubble above pet
            PetHitRegion {
                x: 30.0,
                y: 20.0,
                width: 180.0,
                height: 44.0,
                radius: 0.0,
            },
        ];

        // Inside pet body center -> hit
        assert!(point_hits_any_region(128.0, 168.0, &regions));
        // Inside rounded corner tangent edge -> hit
        assert!(point_hits_any_region(100.0, 120.0, &regions));
        // Outside rounded corner cutout (top-left corner of pet rect at (80, 120)) -> miss
        assert!(!point_hits_any_region(81.0, 121.0, &regions));
        // Inside rounded corner arc (10px inward from (80, 120), dist from corner center (100, 140) is sqrt(200) < 20) -> hit
        assert!(point_hits_any_region(90.0, 130.0, &regions));
        // Inside speech bubble including sharp top-left corner -> hit
        assert!(point_hits_any_region(30.0, 20.0, &regions));
        assert!(point_hits_any_region(209.5, 63.5, &regions));
        // Right/bottom edges are exclusive
        assert!(!point_hits_any_region(210.0, 40.0, &regions));
        assert!(!point_hits_any_region(120.0, 64.0, &regions));
        // Transparent margin between bubble and pet -> miss (passes through)
        assert!(!point_hits_any_region(120.0, 90.0, &regions));
        // Empty regions -> always miss
        assert!(!point_hits_any_region(128.0, 168.0, &[]));
    }

    #[test]
    fn menu_dismiss_only_triggers_on_fresh_outside_click_or_fresh_escape() {
        let idle = MenuInputState {
            primary_down: false,
            secondary_down: false,
            escape_down: false,
            primary_pressed: false,
            secondary_pressed: false,
            escape_pressed: false,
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
        let fast_left_tap = MenuInputState {
            primary_pressed: true,
            ..idle
        };
        let fast_right_tap = MenuInputState {
            secondary_pressed: true,
            ..idle
        };
        let fast_esc_tap = MenuInputState {
            escape_pressed: true,
            ..idle
        };

        // Fresh click inside window does NOT dismiss
        assert!(!should_dismiss_menu(idle, left_down, false));
        assert!(!should_dismiss_menu(idle, right_down, false));
        assert!(!should_dismiss_menu(idle, fast_left_tap, false));
        assert!(!should_dismiss_menu(idle, fast_right_tap, false));

        // Fresh click outside window DOES dismiss (including sub-interval fast tap latched in bit 0)
        assert!(should_dismiss_menu(idle, left_down, true));
        assert!(should_dismiss_menu(idle, right_down, true));
        assert!(should_dismiss_menu(idle, fast_left_tap, true));
        assert!(should_dismiss_menu(idle, fast_right_tap, true));

        // Held button from menu open does NOT dismiss (even if bit 0 also set while held)
        assert!(!should_dismiss_menu(right_down, right_down, true));
        assert!(!should_dismiss_menu(left_down, left_down, true));
        assert!(!should_dismiss_menu(
            right_down,
            MenuInputState {
                secondary_down: true,
                secondary_pressed: true,
                ..idle
            },
            true
        ));

        // Fresh Escape dismisses regardless of cursor position (including sub-interval fast tap); held does not
        assert!(should_dismiss_menu(idle, esc_down, false));
        assert!(should_dismiss_menu(idle, esc_down, true));
        assert!(should_dismiss_menu(idle, fast_esc_tap, false));
        assert!(should_dismiss_menu(idle, fast_esc_tap, true));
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

        // Click inside GetWindowRect bounding box, but transparent click-through hit background app -> OUTSIDE!
        assert!(is_cursor_outside_pet_surface(false, 150, 150, rect));

        // Click completely outside GetWindowRect -> OUTSIDE regardless of hit flag
        assert!(is_cursor_outside_pet_surface(false, 50, 50, rect));
        assert!(is_cursor_outside_pet_surface(true, 300, 300, rect));

        // Missing rect fallback
        assert!(!is_cursor_outside_pet_surface(true, 150, 150, None));
        assert!(is_cursor_outside_pet_surface(false, 150, 150, None));
    }

    #[test]
    fn strip_borderless_popup_style_clears_caption_frame_bits_and_sets_ws_popup() {
        const WS_VISIBLE: u32 = 0x1000_0000;
        const WS_CLIPSIBLINGS: u32 = 0x0400_0000;
        const WS_CLIPCHILDREN: u32 = 0x0200_0000;

        // Typical tao 0.38.0 undecorated top-level window style (WS_CAPTION | WS_SYSMENU | WS_CLIPSIBLINGS)
        let tao_style = WS_VISIBLE
            | WS_CLIPSIBLINGS
            | WS_CLIPCHILDREN
            | WIN32_WS_CAPTION
            | WIN32_WS_SYSMENU
            | WIN32_WS_THICKFRAME
            | WIN32_WS_MINIMIZEBOX
            | WIN32_WS_MAXIMIZEBOX
            | WIN32_WS_BORDER
            | WIN32_WS_DLGFRAME;

        let cleaned = strip_borderless_popup_style(tao_style);

        // Bit 31 (WS_POPUP) MUST be set
        assert_ne!(cleaned & WIN32_WS_POPUP, 0);
        // Every non-client caption / border / frame bit MUST be cleared
        assert_eq!(cleaned & WIN32_WS_CAPTION, 0);
        assert_eq!(cleaned & WIN32_WS_SYSMENU, 0);
        assert_eq!(cleaned & WIN32_WS_THICKFRAME, 0);
        assert_eq!(cleaned & WIN32_WS_MINIMIZEBOX, 0);
        assert_eq!(cleaned & WIN32_WS_MAXIMIZEBOX, 0);
        assert_eq!(cleaned & WIN32_WS_BORDER, 0);
        assert_eq!(cleaned & WIN32_WS_DLGFRAME, 0);
        assert_eq!(cleaned & 0x00CF_0000, 0);
        // Unrelated visibility / clipping flags MUST be preserved
        assert_eq!(
            cleaned,
            WIN32_WS_POPUP | WS_VISIBLE | WS_CLIPSIBLINGS | WS_CLIPCHILDREN
        );
        // Idempotent & 64-bit sign-extension round-trip safe
        assert_eq!(strip_borderless_popup_style(cleaned), cleaned);
        let round_trip = (cleaned as i32 as isize) as u32;
        assert_eq!(round_trip, cleaned);
        assert_eq!(strip_borderless_popup_style(round_trip), round_trip);
    }

    #[test]
    fn strip_borderless_popup_ex_style_clears_edges_and_preserves_tool_and_layered_flags() {
        const WS_EX_ACCEPTFILES: u32 = 0x0000_0010;
        const WS_EX_TRANSPARENT: u32 = 0x0000_0020;
        const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
        const WS_EX_LAYERED: u32 = 0x0008_0000;
        const WS_EX_NOACTIVATE: u32 = 0x0800_0000;

        let raw_ex = WIN32_WS_EX_WINDOWEDGE
            | WIN32_WS_EX_CLIENTEDGE
            | WIN32_WS_EX_DLGMODALFRAME
            | WS_EX_ACCEPTFILES
            | WS_EX_TOOLWINDOW
            | WS_EX_NOACTIVATE
            | WS_EX_LAYERED
            | WS_EX_TRANSPARENT;

        let cleaned = strip_borderless_popup_ex_style(raw_ex);

        assert_eq!(cleaned & WIN32_WS_EX_WINDOWEDGE, 0);
        assert_eq!(cleaned & WIN32_WS_EX_CLIENTEDGE, 0);
        assert_eq!(cleaned & WIN32_WS_EX_DLGMODALFRAME, 0);
        assert_eq!(
            cleaned,
            WS_EX_ACCEPTFILES
                | WS_EX_TOOLWINDOW
                | WS_EX_NOACTIVATE
                | WS_EX_LAYERED
                | WS_EX_TRANSPARENT
        );
        assert_eq!(strip_borderless_popup_ex_style(cleaned), cleaned);
    }

    #[test]
    fn passthrough_gate_isolates_ghost_drag_scale_and_show_window_probe() {
        let mut gate = PassthroughGate::default();

        // Normal set_hit_regions activates passthrough & probing.
        assert_eq!(gate.on_set_hit_regions(true, true), (true, false));
        assert!(gate.passthrough_enabled);
        assert!(gate.can_probe_hit_test(true));

        // 1. Active drag sets drag_suspended=true; racy set_hit_regions or ScaleFactorChanged
        //    MUST NOT re-enable passthrough until resume_after_drag is called.
        gate.on_clear_for_drag();
        assert!(gate.drag_suspended);
        assert!(!gate.passthrough_enabled);
        assert_eq!(gate.on_set_hit_regions(true, true), (false, false));
        assert!(!gate.passthrough_enabled);
        assert!(!gate.on_reapply_for_scale_change(true));
        assert!(gate.drag_suspended);
        assert!(!gate.passthrough_enabled);

        // resume_after_drag clears drag_suspended and resumes passthrough.
        assert!(gate.on_resume_after_drag(true));
        assert!(!gate.drag_suspended);
        assert!(gate.passthrough_enabled);

        // 2. Ghost mode sets ghost_suspended=true; racy set_hit_regions, ScaleFactorChanged,
        //    and resume_after_drag MUST NOT clear ghost_suspended or enable passthrough.
        gate.on_suspend_for_ghost();
        assert!(gate.ghost_suspended);
        assert!(!gate.passthrough_enabled);
        assert_eq!(gate.on_set_hit_regions(true, true), (false, false));
        assert!(!gate.on_reapply_for_scale_change(true));
        assert!(gate.ghost_suspended);
        assert!(!gate.on_resume_after_drag(true));
        assert!(gate.ghost_suspended);
        assert!(!gate.passthrough_enabled);

        // 3. Concurrent drag + ghost: resume_from_ghost stays suspended until resume_after_drag too.
        gate.on_clear_for_drag();
        assert!(!gate.on_resume_from_ghost(true));
        assert!(!gate.ghost_suspended);
        assert!(gate.drag_suspended);
        assert!(!gate.passthrough_enabled);
        assert!(gate.on_resume_after_drag(true));
        assert!(gate.passthrough_enabled);

        // 4. Open menu blocks probing while keeping passthrough armed for menu close.
        gate.menu_open = true;
        assert!(!gate.can_probe_hit_test(true));
        assert!(!gate.on_reapply_for_scale_change(true));
        assert!(gate.passthrough_enabled);

        // 5. WM_SHOWWINDOW(TRUE) before WS_VISIBLE flips uses assume_visible=true so timer is not killed.
        assert!(!should_run_hit_test_probe(false, false));
        assert!(should_run_hit_test_probe(false, true));
        assert!(should_run_hit_test_probe(true, false));
    }
}
