use std::collections::HashMap;
use std::ffi::c_void;
use std::mem::size_of;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use tauri::{Emitter, Manager, WebviewWindow};
use window_vibrancy::{apply_acrylic, apply_mica, clear_acrylic, clear_mica};
use windows_sys::Win32::Foundation::{
    GetLastError, SetLastError, BOOL, FILETIME, HWND, LPARAM, POINT, RECT,
};
use windows_sys::Win32::Graphics::Dwm::{
    DwmEnableBlurBehindWindow, DwmGetWindowAttribute, DwmSetWindowAttribute, DWMWA_CLOAKED,
    DWMWA_EXTENDED_FRAME_BOUNDS, DWM_BB_BLURREGION, DWM_BB_ENABLE, DWM_BLURBEHIND,
};
use windows_sys::Win32::Graphics::Gdi::{
    CreateRectRgn, DeleteObject, RedrawWindow, RDW_ALLCHILDREN, RDW_FRAME, RDW_INVALIDATE,
};
use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows_sys::Win32::System::StationsAndDesktops::{
    CloseDesktop, OpenInputDesktop, DESKTOP_READOBJECTS,
};
use windows_sys::Win32::System::Threading::{GetCurrentThreadId, GetSystemTimes};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetCursorPos, GetForegroundWindow, GetLayeredWindowAttributes,
    GetSystemMetrics, GetWindowLongPtrW, GetWindowRect, GetWindowThreadProcessId, IsIconic,
    IsWindow, IsWindowVisible, PostMessageW, SetLayeredWindowAttributes, SetWindowLongPtrW,
    SetWindowPos, ShowWindow, GWL_EXSTYLE, GWL_STYLE, HWND_NOTOPMOST, HWND_TOPMOST, LWA_ALPHA,
    SM_SWAPBUTTON, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
    SWP_SHOWWINDOW, SW_HIDE, WM_APP, WS_EX_APPWINDOW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT,
};

use crate::db::NativeHoverPayload;
use crate::platform::{
    compute_drawer_hover_probe_point, compute_windows_drawer_taskbar_ex_style,
    compute_windows_pet_click_through_ex_style, compute_windows_sticky_click_through_ex_style,
    is_ignored_windows_overlay_class, is_windows_translucent_skin,
    rect_covers_any_monitor_fullscreen, ExternalWindowRect, SystemMetricsSnapshot,
    WindowsHoverPollState, WINDOWS_HOVER_FAST_POLL_MS,
};
use crate::state::AppState;
use crate::window::geometry::MonitorRect;
use crate::window::pet_input::{strip_borderless_popup_ex_style, strip_borderless_popup_style};

const EVENT_NATIVE_HOVER: &str = "zmemo://native-hover";
const DRAWER_HOVER_SUBCLASS_ID: usize = 3;
const DRAWER_HOVER_TIMER_ID: usize = 0x5A4E;
const WM_ZMEMO_SYNC_DRAWER_HOVER: u32 = WM_APP + 0x51;
const HOVER_MOVE_THROTTLE: Duration = Duration::from_millis(16);
const HOVER_MOVE_MIN_DELTA: f64 = 1.5;

static DRAWER_HOVER_TRACKING_NEEDED: AtomicBool = AtomicBool::new(true);

const WIN10_ACRYLIC_TINT: (u8, u8, u8, u8) = (24, 24, 28, 180);
// Windows 11 DWM attributes (harmlessly ignored on Windows 10).
const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
const DWMWCP_DEFAULT: u32 = 0;
const DWMWCP_DONOTROUND: u32 = 1;
const DWMWA_BORDER_COLOR: u32 = 34;
const DWMWA_COLOR_NONE: u32 = 0xFFFF_FFFE;
const DWMWA_COLOR_DEFAULT: u32 = 0xFFFF_FFFF;

static DRAWER_ACRYLIC_ACTIVE: AtomicBool = AtomicBool::new(false);
static DRAG_SUSPENDED_ACRYLIC: AtomicBool = AtomicBool::new(false);

fn pet_click_through_layered_origin() -> &'static Mutex<Option<(usize, bool)>> {
    static ORIGIN: OnceLock<Mutex<Option<(usize, bool)>>> = OnceLock::new();
    ORIGIN.get_or_init(|| Mutex::new(None))
}

pub fn reset_desktop_pet_window_state() {
    if let Ok(mut guard) = pet_click_through_layered_origin().lock() {
        *guard = None;
    }
}

fn desktop_pet_hwnd(window: &WebviewWindow) -> Result<HWND, String> {
    let raw_hwnd = window
        .hwnd()
        .map_err(|e| format!("failed to read desktop-pet HWND: {e}"))?;
    let hwnd = raw_hwnd.0 as HWND;
    if hwnd.is_null() || unsafe { IsWindow(hwnd) } == 0 {
        return Err("desktop-pet HWND is null or invalid".to_string());
    }
    Ok(hwnd)
}

unsafe fn set_window_style_checked(hwnd: HWND, style: isize) -> Result<isize, u32> {
    SetLastError(0);
    let prev = SetWindowLongPtrW(hwnd, GWL_STYLE, style);
    if prev == 0 {
        let err = GetLastError();
        if err != 0 {
            return Err(err);
        }
    }
    Ok(prev)
}

unsafe fn set_window_ex_style_checked(hwnd: HWND, ex_style: isize) -> Result<isize, u32> {
    SetLastError(0);
    let prev = SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex_style);
    if prev == 0 {
        let err = GetLastError();
        if err != 0 {
            return Err(err);
        }
    }
    Ok(prev)
}

unsafe fn apply_desktop_pet_popup_styles(hwnd: HWND) -> bool {
    let mut changed = false;
    let current_style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
    let cleaned_style = strip_borderless_popup_style(current_style);
    if cleaned_style != current_style {
        let _ = set_window_style_checked(hwnd, cleaned_style as i32 as isize);
        changed = true;
    }

    let current_ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
    let updated_ex = (strip_borderless_popup_ex_style(current_ex)
        | WS_EX_TOOLWINDOW
        | WS_EX_NOACTIVATE)
        & !WS_EX_APPWINDOW;
    if updated_ex != current_ex {
        let _ = set_window_ex_style_checked(hwnd, updated_ex as i32 as isize);
        changed = true;
    }
    changed
}

/// Ensure a desktop-pet HWND has pure `WS_POPUP` borderless styles (no caption/border/edge
/// bits) and non-activating tool-window ex-styles so Windows DWM never falls back to a Basic frame.
pub(crate) unsafe fn enforce_desktop_pet_popup_frame(hwnd: HWND) {
    if apply_desktop_pet_popup_styles(hwnd) {
        let _ = SetWindowPos(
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

/// Ensure a frameless non-resizable HWND (e.g. compose sticky using `SetWindowRgn`) has pure
/// `WS_POPUP` styles without caption/border/edge bits so Windows DWM never falls back to the
/// legacy Win7 Basic non-client frame. Preserves activation/focus semantics (no `WS_EX_NOACTIVATE`).
pub(crate) unsafe fn enforce_borderless_popup_frame(hwnd: HWND) {
    let mut changed = false;
    let current_style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
    let cleaned_style = strip_borderless_popup_style(current_style);
    if cleaned_style != current_style {
        let _ = set_window_style_checked(hwnd, cleaned_style as i32 as isize);
        changed = true;
    }

    let current_ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
    let cleaned_ex = strip_borderless_popup_ex_style(current_ex);
    if cleaned_ex != current_ex {
        let _ = set_window_ex_style_checked(hwnd, cleaned_ex as i32 as isize);
        changed = true;
    }

    if changed {
        let _ = SetWindowPos(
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

pub(crate) unsafe fn ensure_transparent_dwm_background(hwnd: HWND) {
    let region = CreateRectRgn(0, 0, -1, -1);
    if !region.is_null() {
        let bb = DWM_BLURBEHIND {
            dwFlags: DWM_BB_ENABLE | DWM_BB_BLURREGION,
            fEnable: 1,
            hRgnBlur: region,
            fTransitionOnMaximized: 0,
        };
        let _ = DwmEnableBlurBehindWindow(hwnd, &bb);
        let _ = DeleteObject(region);
    }
}

unsafe fn ensure_layered_full_alpha(hwnd: HWND) -> Result<(), u32> {
    // Initialize layered alpha to 255 (100% opaque at the HWND level) so:
    // 1. Adding WS_EX_LAYERED never leaves the window uninitialized / invisible on Windows.
    // 2. Per-pixel WebView2 transparency and CSS opacity control visual translucency without stacking.
    if SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA) == 0 {
        return Err(GetLastError());
    }
    Ok(())
}

unsafe fn rollback_pet_ex_style(hwnd: HWND, prev_ex_style: isize) {
    let _ = set_window_ex_style_checked(hwnd, prev_ex_style);
    if (prev_ex_style & (WS_EX_LAYERED as isize)) != 0 {
        let _ = ensure_layered_full_alpha(hwnd);
    }
    ensure_transparent_dwm_background(hwnd);
    disable_win11_dwm_border_and_rounding(hwnd);
    let _ = SetWindowPos(
        hwnd,
        HWND_TOPMOST,
        0,
        0,
        0,
        0,
        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
    );
}

unsafe fn rollback_sticky_ex_style(hwnd: HWND, prev_ex_style: isize) {
    let _ = set_window_ex_style_checked(hwnd, prev_ex_style);
    if (prev_ex_style as u32 & WS_EX_LAYERED) != 0 {
        let _ = ensure_layered_full_alpha(hwnd);
    }
    let z_order = if (prev_ex_style as u32 & WS_EX_TOPMOST) != 0 {
        HWND_TOPMOST
    } else {
        HWND_NOTOPMOST
    };
    let _ = SetWindowPos(
        hwnd,
        z_order,
        0,
        0,
        0,
        0,
        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
    );
}

/// Subscribe once on the permanent drawer HWND. Defer actual window moves until
/// Windows has finished the display change and any associated DPI transitions.
pub fn install_display_tracking(app: &tauri::AppHandle, window: &WebviewWindow) {
    use windows_sys::Win32::Foundation::{LRESULT, WPARAM};
    use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
    use windows_sys::Win32::UI::WindowsAndMessaging::{WM_DISPLAYCHANGE, WM_NCDESTROY};

    thread_local! {
        static OWNER: std::cell::RefCell<Option<tauri::AppHandle>> = const { std::cell::RefCell::new(None) };
    }

    unsafe extern "system" fn on_message(
        hwnd: HWND,
        msg: u32,
        wp: WPARAM,
        lp: LPARAM,
        id: usize,
        _: usize,
    ) -> LRESULT {
        match msg {
            WM_DISPLAYCHANGE => OWNER.with(|slot| {
                if let Some(app) = slot.borrow().as_ref() {
                    crate::window::sticky::schedule_display_recovery(app);
                }
            }),
            WM_NCDESTROY => {
                RemoveWindowSubclass(hwnd, Some(on_message), id);
                OWNER.with(|slot| slot.take());
            }
            _ => {}
        }
        DefSubclassProc(hwnd, msg, wp, lp)
    }

    let Ok(hwnd) = window.hwnd() else { return };
    // SAFETY: setup and the subclass procedure both run on the owner UI thread.
    // The callback forwards every message and holds no borrowed pointers.
    if unsafe { SetWindowSubclass(hwnd.0 as HWND, Some(on_message), 1, 0) } != 0 {
        OWNER.with(|slot| slot.replace(Some(app.clone())));
    } else {
        crate::diagnostics::record_log("WARN", "sticky", "failed to track display changes");
    }
}

/// Sync whether the on-demand Windows drawer hover timer should run.
/// Posts a lightweight message to the drawer HWND UI thread so `SetTimer` / `KillTimer`
/// always execute on the owning window thread (even when invoked from `spawn_blocking`).
pub fn sync_drawer_hover_tracking_active(window: &WebviewWindow, needed: bool) {
    DRAWER_HOVER_TRACKING_NEEDED.store(needed, Ordering::Release);
    let Ok(raw_hwnd) = window.hwnd() else {
        return;
    };
    let hwnd = raw_hwnd.0 as HWND;
    if hwnd.is_null() {
        return;
    }
    unsafe {
        let _ = PostMessageW(hwnd, WM_ZMEMO_SYNC_DRAWER_HOVER, usize::from(needed), 0);
    }
}

/// Install background-capable native hover tracking on the drawer HWND using an on-demand Win32
/// `WM_TIMER` cursor-position probe (no global `WH_MOUSE_LL` hook; WebView2's cross-process
/// `Chrome_RenderWidgetHostHWND` consumes `WM_SETCURSOR`, so timer polling is required for
/// collapsed edge strips and unfocused hover).
/// - Polls at `80ms` while moving; backs off to `400ms` after >2s stationary (even while hovered).
/// - Rechecks occlusion at `800ms` when stationary over the drawer rect and immediately on window
///   rect/visibility changes; performs zero `WindowFromPoint` calls when stationary outside.
/// - Calls `KillTimer` immediately when hidden or expanded+floating+opaque (0 wakeups).
pub fn install_drawer_hover_tracking(app: &tauri::AppHandle, window: &WebviewWindow) {
    use std::cell::RefCell;
    use windows_sys::Win32::Foundation::{LRESULT, WPARAM};
    use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetAncestor, IsChild, KillTimer, SetTimer, WindowFromPoint, GA_ROOT, WM_NCDESTROY,
        WM_SETCURSOR, WM_TIMER,
    };

    struct DrawerHoverEntry {
        app: tauri::AppHandle,
        window: WebviewWindow,
        inside: bool,
        last_local_y: f64,
        last_emit: Option<Instant>,
        tracking_needed: bool,
        timer_interval_ms: u32,
        poll_state: WindowsHoverPollState,
    }

    thread_local! {
        static DRAWER_HOVER: RefCell<Option<DrawerHoverEntry>> = const { RefCell::new(None) };
    }

    unsafe fn set_drawer_timer_interval(hwnd: HWND, entry: &mut DrawerHoverEntry, target_ms: u32) {
        if entry.timer_interval_ms == target_ms {
            return;
        }
        if target_ms == 0 {
            let _ = KillTimer(hwnd, DRAWER_HOVER_TIMER_ID);
            entry.timer_interval_ms = 0;
        } else if SetTimer(hwnd, DRAWER_HOVER_TIMER_ID, target_ms, None) != 0 {
            entry.timer_interval_ms = target_ms;
        }
    }

    unsafe fn probe_cursor_over_drawer_at(
        hwnd: HWND,
        window: &WebviewWindow,
        pt: POINT,
        cur_rect: Option<(i32, i32, i32, i32)>,
        probe_pt: Option<(i32, i32)>,
    ) -> Option<(f64, f64)> {
        let (rect, (probe_x, probe_y)) = match (cur_rect, probe_pt) {
            (Some(r), Some(p)) => (r, p),
            _ => return None,
        };
        let hit = WindowFromPoint(POINT {
            x: probe_x,
            y: probe_y,
        });
        if hit.is_null() {
            return None;
        }
        let belongs_to_drawer =
            hit == hwnd || GetAncestor(hit, GA_ROOT) == hwnd || IsChild(hwnd, hit) != 0;
        if !belongs_to_drawer {
            return None;
        }
        let scale = window.scale_factor().unwrap_or(1.0).max(0.5);
        let window_height = ((rect.3 - rect.1).max(1) as f64) / scale;
        let local_y = (((pt.y - rect.1) as f64) / scale).clamp(0.0, window_height);
        Some((local_y, window_height))
    }

    unsafe fn evaluate_drawer_hover(hwnd: HWND, force_probe: bool) {
        if crate::window::drawer::is_drawer_dragging()
            || crate::window::drawer::is_drawer_resizing()
        {
            return;
        }
        let mut pt = POINT { x: 0, y: 0 };
        if GetCursorPos(&mut pt) == 0 {
            return;
        }
        let cur_pt = (pt.x, pt.y);
        let now = Instant::now();
        let cur_rect = if IsWindowVisible(hwnd) != 0 && IsIconic(hwnd) == 0 {
            let mut rect = RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            };
            if GetWindowRect(hwnd, &mut rect) != 0 {
                Some((rect.left, rect.top, rect.right, rect.bottom))
            } else {
                None
            }
        } else {
            None
        };

        enum EmitAction {
            EnterOrMove {
                app: tauri::AppHandle,
                local_y: f64,
                window_height: f64,
            },
            Leave {
                app: tauri::AppHandle,
            },
        }

        let action = DRAWER_HOVER.with(|slot| {
            let mut guard = slot.borrow_mut();
            let entry = guard.as_mut()?;
            if !entry.tracking_needed {
                set_drawer_timer_interval(hwnd, entry, 0);
                return None;
            }

            let collapsed_docked = entry
                .app
                .try_state::<AppState>()
                .and_then(|s| s.drawer_state.lock().ok().map(|g| g.collapsed && g.docked))
                .unwrap_or(false);
            let probe_pt =
                cur_rect.and_then(|r| compute_drawer_hover_probe_point(cur_pt, r, collapsed_docked));
            let decision = entry.poll_state.evaluate(
                now,
                cur_pt,
                cur_rect,
                probe_pt.is_some(),
                entry.inside,
                force_probe,
            );
            set_drawer_timer_interval(hwnd, entry, decision.target_interval_ms);
            if !decision.should_probe {
                return None;
            }

            if let Some((local_y, window_height)) =
                probe_cursor_over_drawer_at(hwnd, &entry.window, pt, cur_rect, probe_pt)
            {
                let was_inside = entry.inside;
                let moved_enough = (local_y - entry.last_local_y).abs() >= HOVER_MOVE_MIN_DELTA;
                let throttled_ok = entry
                    .last_emit
                    .map(|t| now.duration_since(t) >= HOVER_MOVE_THROTTLE)
                    .unwrap_or(true);
                if !was_inside || (moved_enough && throttled_ok) {
                    entry.inside = true;
                    entry.last_local_y = local_y;
                    entry.last_emit = Some(now);
                    return Some(EmitAction::EnterOrMove {
                        app: entry.app.clone(),
                        local_y,
                        window_height,
                    });
                }
            } else if entry.inside {
                entry.inside = false;
                entry.last_local_y = -1.0;
                entry.last_emit = Some(now);
                return Some(EmitAction::Leave {
                    app: entry.app.clone(),
                });
            }
            None
        });

        match action {
            Some(EmitAction::EnterOrMove {
                app,
                local_y,
                window_height,
            }) => {
                let _ = app.emit_to(
                    "drawer",
                    EVENT_NATIVE_HOVER,
                    NativeHoverPayload {
                        inside: true,
                        local_y: Some(local_y),
                        window_height: Some(window_height),
                    },
                );
            }
            Some(EmitAction::Leave { app }) => {
                let _ = app.emit_to(
                    "drawer",
                    EVENT_NATIVE_HOVER,
                    NativeHoverPayload {
                        inside: false,
                        local_y: None,
                        window_height: None,
                    },
                );
            }
            None => {}
        }
    }

    unsafe extern "system" fn on_drawer_hover_message(
        hwnd: HWND,
        msg: u32,
        wp: WPARAM,
        lp: LPARAM,
        id: usize,
        _: usize,
    ) -> LRESULT {
        match msg {
            WM_ZMEMO_SYNC_DRAWER_HOVER => {
                let needed = DRAWER_HOVER_TRACKING_NEEDED.load(Ordering::Acquire);
                let leave_app = DRAWER_HOVER.with(|slot| {
                    let mut guard = slot.borrow_mut();
                    let entry = guard.as_mut()?;
                    entry.tracking_needed = needed;
                    entry.poll_state.reset(Instant::now());
                    if needed {
                        set_drawer_timer_interval(hwnd, entry, WINDOWS_HOVER_FAST_POLL_MS);
                        None
                    } else {
                        set_drawer_timer_interval(hwnd, entry, 0);
                        if entry.inside {
                            entry.inside = false;
                            entry.last_local_y = -1.0;
                            entry.last_emit = Some(Instant::now());
                            Some(entry.app.clone())
                        } else {
                            None
                        }
                    }
                });
                if needed {
                    evaluate_drawer_hover(hwnd, true);
                } else if let Some(app) = leave_app {
                    let _ = app.emit_to(
                        "drawer",
                        EVENT_NATIVE_HOVER,
                        NativeHoverPayload {
                            inside: false,
                            local_y: None,
                            window_height: None,
                        },
                    );
                }
                return 0;
            }
            WM_SETCURSOR => {
                evaluate_drawer_hover(hwnd, true);
            }
            WM_TIMER if wp == DRAWER_HOVER_TIMER_ID => {
                evaluate_drawer_hover(hwnd, false);
            }
            WM_NCDESTROY => {
                DRAWER_HOVER.with(|slot| {
                    if let Some(entry) = slot.borrow_mut().take() {
                        if entry.timer_interval_ms != 0 {
                            let _ = KillTimer(hwnd, DRAWER_HOVER_TIMER_ID);
                        }
                    }
                });
                let _ = RemoveWindowSubclass(hwnd, Some(on_drawer_hover_message), id);
            }
            _ => {}
        }
        DefSubclassProc(hwnd, msg, wp, lp)
    }

    let Ok(raw_hwnd) = window.hwnd() else {
        return;
    };
    let hwnd = raw_hwnd.0 as HWND;
    if hwnd.is_null() {
        return;
    }

    // SAFETY: setup and the subclass procedure both run on the owner UI thread;
    // the callback forwards every message and removes itself on `WM_NCDESTROY`.
    if unsafe {
        SetWindowSubclass(
            hwnd,
            Some(on_drawer_hover_message),
            DRAWER_HOVER_SUBCLASS_ID,
            0,
        )
    } != 0
    {
        let initial_needed = DRAWER_HOVER_TRACKING_NEEDED.load(Ordering::Acquire);
        let initial_interval = if initial_needed
            && unsafe { SetTimer(hwnd, DRAWER_HOVER_TIMER_ID, WINDOWS_HOVER_FAST_POLL_MS, None) }
                != 0
        {
            WINDOWS_HOVER_FAST_POLL_MS
        } else {
            0
        };
        DRAWER_HOVER.with(|slot| {
            slot.replace(Some(DrawerHoverEntry {
                app: app.clone(),
                window: window.clone(),
                inside: false,
                last_local_y: -1.0,
                last_emit: None,
                tracking_needed: initial_needed,
                timer_interval_ms: initial_interval,
                poll_state: WindowsHoverPollState::new(Instant::now()),
            }));
        });
    } else {
        crate::diagnostics::record_log("WARN", "drawer", "failed to install Windows hover subclass");
    }
}

/// Apply or clear Win11 Mica / Win10 Acrylic based on whether the active skin is translucent.
/// Opaque rounded skins and collapsed/peek transparent states clear vibrancy and disable Win11
/// rectangular DWM border/corner artifacts.
pub fn apply_vibrancy_for_skin(window: &WebviewWindow, skin_id: Option<&str>) {
    let is_drawer = window.label() == "drawer";
    let want_translucent = skin_id.map(is_windows_translucent_skin).unwrap_or(false);

    if !want_translucent {
        let _ = clear_mica(window);
        let _ = clear_acrylic(window);
        if is_drawer {
            DRAWER_ACRYLIC_ACTIVE.store(false, Ordering::Relaxed);
            DRAG_SUSPENDED_ACRYLIC.store(false, Ordering::Relaxed);
        }
        if let Ok(raw_hwnd) = window.hwnd() {
            let hwnd = raw_hwnd.0 as HWND;
            if !hwnd.is_null() {
                disable_win11_dwm_border_and_rounding(hwnd);
            }
        }
        return;
    }

    if let Ok(raw_hwnd) = window.hwnd() {
        let hwnd = raw_hwnd.0 as HWND;
        if !hwnd.is_null() {
            restore_win11_dwm_default_frame(hwnd);
        }
    }

    let mut using_acrylic = false;
    if apply_mica(window, None).is_err() && apply_acrylic(window, Some(WIN10_ACRYLIC_TINT)).is_ok()
    {
        using_acrylic = true;
    }
    if is_drawer {
        DRAWER_ACRYLIC_ACTIVE.store(using_acrylic, Ordering::Relaxed);
    }
}

/// Apply skin-aware Mica/Acrylic vibrancy (when `skin_id` is `Some`) and anti-Win+D sticky styling.
pub fn apply_window_effects_optional_vibrancy(
    window: &WebviewWindow,
    is_sticky: bool,
    skin_id: Option<&str>,
) {
    apply_vibrancy_for_skin(window, skin_id);

    if is_sticky {
        configure_anti_win_d(window);
    }
}

/// Apply skin-aware Mica/Acrylic vibrancy and anti-Win+D sticky styling.
pub fn apply_window_effects(window: &WebviewWindow, is_sticky: bool, skin_id: &str) {
    apply_window_effects_optional_vibrancy(window, is_sticky, Some(skin_id));
}

pub fn configure_transparent_floating_window(window: &WebviewWindow) {
    configure_anti_win_d(window);
    if let Ok(raw_hwnd) = window.hwnd() {
        let hwnd = raw_hwnd.0 as HWND;
        if !hwnd.is_null() {
            unsafe {
                enforce_borderless_popup_frame(hwnd);
                ensure_transparent_dwm_background(hwnd);
            }
            disable_win11_dwm_border_and_rounding(hwnd);
        }
    }
}

/// Configure standalone desktop pet as a pure `WS_POPUP` borderless non-activating topmost tool
/// window so it floats cleanly above fullscreen/borderless windows, clicking/dragging never steals
/// focus, and Windows never paints a legacy Basic titlebar / red `[X]` frame.
pub fn configure_desktop_pet_window(window: &WebviewWindow) {
    let Ok(hwnd) = desktop_pet_hwnd(window) else {
        return;
    };

    unsafe {
        let _ = apply_desktop_pet_popup_styles(hwnd);
        ensure_transparent_dwm_background(hwnd);
        let _ = SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
    }
    disable_win11_dwm_border_and_rounding(hwnd);
}

fn sticky_click_through_layered_origin() -> &'static Mutex<HashMap<usize, bool>> {
    static MAP: OnceLock<Mutex<HashMap<usize, bool>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn clear_sticky_click_through_state(hwnd: HWND) {
    if let Ok(mut map) = sticky_click_through_layered_origin().lock() {
        map.remove(&(hwnd as usize));
    }
}

pub fn clear_sticky_click_through_state_for_window(window: &WebviewWindow) {
    if let Ok(raw_hwnd) = window.hwnd() {
        let hwnd = raw_hwnd.0 as HWND;
        if !hwnd.is_null() {
            clear_sticky_click_through_state(hwnd);
        }
    }
}

/// Toggle sticky-window (`note`/`group`/`list`/`compose`) click-through safely via Win32
/// extended styles while initializing `LWA_ALPHA=255` so WebView2 never disappears and keeping
/// the window's CSS opacity untouched.
pub fn set_sticky_window_click_through(
    window: &WebviewWindow,
    enabled: bool,
    always_on_top: bool,
) -> Result<(), String> {
    let raw_hwnd = window.hwnd().map_err(|e| e.to_string())?;
    let hwnd = raw_hwnd.0 as HWND;
    if hwnd.is_null() || unsafe { IsWindow(hwnd) } == 0 {
        return Err("sticky HWND is null or invalid".into());
    }
    let hwnd_key = hwnd as usize;

    unsafe {
        let prev_ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let prev_had_layered = (prev_ex_style & (WS_EX_LAYERED as isize)) != 0;

        let (restore_layered_on_disable, inserted_origin) =
            if let Ok(mut map) = sticky_click_through_layered_origin().lock() {
                if enabled {
                    if let Some(&saved) = map.get(&hwnd_key) {
                        (saved, false)
                    } else {
                        map.insert(hwnd_key, prev_had_layered);
                        (prev_had_layered, true)
                    }
                } else {
                    (map.get(&hwnd_key).copied().unwrap_or(false), false)
                }
            } else {
                (false, false)
            };

        let next_ex_style = compute_windows_sticky_click_through_ex_style(
            prev_ex_style,
            enabled,
            restore_layered_on_disable,
        );

        if next_ex_style != prev_ex_style {
            if let Err(err_code) = set_window_ex_style_checked(hwnd, next_ex_style) {
                if inserted_origin {
                    clear_sticky_click_through_state(hwnd);
                }
                return Err(format!(
                    "sticky SetWindowLongPtrW(GWL_EXSTYLE) failed (enabled={enabled}, win32={err_code})"
                ));
            }
        }

        if enabled || restore_layered_on_disable {
            if let Err(err_code) = ensure_layered_full_alpha(hwnd) {
                rollback_sticky_ex_style(hwnd, prev_ex_style);
                if inserted_origin {
                    clear_sticky_click_through_state(hwnd);
                }
                return Err(format!(
                    "sticky SetLayeredWindowAttributes(LWA_ALPHA=255) failed (enabled={enabled}, win32={err_code})"
                ));
            }
        }

        let z_order = if always_on_top || enabled {
            HWND_TOPMOST
        } else {
            HWND_NOTOPMOST
        };
        if SetWindowPos(
            hwnd,
            z_order,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        ) == 0
        {
            let err_code = GetLastError();
            rollback_sticky_ex_style(hwnd, prev_ex_style);
            if inserted_origin {
                clear_sticky_click_through_state(hwnd);
            }
            return Err(format!(
                "sticky SetWindowPos failed after click-through update (enabled={enabled}, win32={err_code})"
            ));
        }

        if !enabled {
            clear_sticky_click_through_state(hwnd);
        }

        if IsWindowVisible(hwnd) != 0 {
            let _ = RedrawWindow(
                hwnd,
                std::ptr::null(),
                std::ptr::null_mut(),
                RDW_INVALIDATE | RDW_FRAME | RDW_ALLCHILDREN,
            );
        }
    }

    Ok(())
}

unsafe fn set_desktop_pet_click_through_hwnd(hwnd: HWND, enabled: bool) -> Result<(), String> {
    if hwnd.is_null() || IsWindow(hwnd) == 0 {
        return Err("desktop-pet HWND is null or invalid".to_string());
    }
    let hwnd_key = hwnd as usize;

    let prev_ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
    let prev_had_layered = (prev_ex_style & (WS_EX_LAYERED as isize)) != 0;

    let (restore_layered_on_disable, inserted_origin) =
        if let Ok(mut guard) = pet_click_through_layered_origin().lock() {
            if enabled {
                match *guard {
                    Some((saved_hwnd, had_layered)) if saved_hwnd == hwnd_key => {
                        (had_layered, false)
                    }
                    _ => {
                        *guard = Some((hwnd_key, prev_had_layered));
                        (prev_had_layered, true)
                    }
                }
            } else {
                let restore = match *guard {
                    Some((saved_hwnd, had_layered)) if saved_hwnd == hwnd_key => had_layered,
                    _ => false,
                };
                (restore, false)
            }
        } else {
            (false, false)
        };

    let next_ex_style = compute_windows_pet_click_through_ex_style(
        prev_ex_style,
        enabled,
        restore_layered_on_disable,
    );

    if next_ex_style != prev_ex_style {
        if let Err(err_code) = set_window_ex_style_checked(hwnd, next_ex_style) {
            if inserted_origin {
                reset_desktop_pet_window_state();
            }
            return Err(format!(
                "SetWindowLongPtrW(GWL_EXSTYLE) failed (enabled={enabled}, win32={err_code})"
            ));
        }
    }

    if enabled || restore_layered_on_disable {
        if let Err(err_code) = ensure_layered_full_alpha(hwnd) {
            rollback_pet_ex_style(hwnd, prev_ex_style);
            if inserted_origin {
                reset_desktop_pet_window_state();
            }
            return Err(format!(
                "SetLayeredWindowAttributes(LWA_ALPHA=255) failed (enabled={enabled}, win32={err_code})"
            ));
        }
    }

    ensure_transparent_dwm_background(hwnd);
    disable_win11_dwm_border_and_rounding(hwnd);

    if SetWindowPos(
        hwnd,
        std::ptr::null_mut(),
        0,
        0,
        0,
        0,
        SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
    ) == 0
    {
        let err_code = GetLastError();
        rollback_pet_ex_style(hwnd, prev_ex_style);
        if inserted_origin {
            reset_desktop_pet_window_state();
        }
        return Err(format!(
            "SetWindowPos(SWP_FRAMECHANGED) failed after click-through update (enabled={enabled}, win32={err_code})"
        ));
    }

    if !enabled {
        if let Ok(mut guard) = pet_click_through_layered_origin().lock() {
            if matches!(*guard, Some((saved_hwnd, _)) if saved_hwnd == hwnd_key) {
                *guard = None;
            }
        }
    }

    if IsWindowVisible(hwnd) != 0 {
        let _ = RedrawWindow(
            hwnd,
            std::ptr::null(),
            std::ptr::null_mut(),
            RDW_INVALIDATE | RDW_FRAME | RDW_ALLCHILDREN,
        );
    }

    Ok(())
}

/// Toggle desktop-pet click-through directly via Win32 extended styles on its owning UI thread
/// instead of tao 0.38.0's `set_ignore_cursor_events` (which overwrites `GWL_EXSTYLE` and adds
/// `WS_EX_LAYERED` without initializing layered alpha, causing transparent WebView2 windows to disappear).
pub fn set_desktop_pet_click_through(window: &WebviewWindow, enabled: bool) -> Result<(), String> {
    let hwnd = desktop_pet_hwnd(window)?;
    let owner_tid = unsafe { GetWindowThreadProcessId(hwnd, std::ptr::null_mut()) };
    let current_tid = unsafe { GetCurrentThreadId() };
    if owner_tid != 0 && owner_tid == current_tid {
        return unsafe { set_desktop_pet_click_through_hwnd(hwnd, enabled) };
    }
    let hwnd_raw = hwnd as isize;
    let (tx, rx) = std::sync::mpsc::sync_channel::<Result<(), String>>(1);
    window
        .run_on_main_thread(move || {
            let res = unsafe { set_desktop_pet_click_through_hwnd(hwnd_raw as HWND, enabled) };
            let _ = tx.send(res);
        })
        .map_err(|e| {
            format!("failed to dispatch set_desktop_pet_click_through to UI thread: {e}")
        })?;
    rx.recv_timeout(Duration::from_secs(2))
        .map_err(|_| "set_desktop_pet_click_through UI-thread dispatch timed out".to_string())?
}

unsafe fn hide_desktop_pet_hwnd(hwnd: HWND) -> Result<(), String> {
    if hwnd.is_null() || IsWindow(hwnd) == 0 {
        return Err("desktop-pet HWND is null or invalid".to_string());
    }
    let _ = ShowWindow(hwnd, SW_HIDE);
    Ok(())
}

/// Hide the desktop-pet window directly via `ShowWindow(SW_HIDE)` on its owning UI thread so tao
/// does not rewrite `GWL_EXSTYLE` and background-thread calls never race with WebView2 / hit tests.
pub fn hide_desktop_pet_window(window: &WebviewWindow) -> Result<(), String> {
    let hwnd = desktop_pet_hwnd(window)?;
    let owner_tid = unsafe { GetWindowThreadProcessId(hwnd, std::ptr::null_mut()) };
    let current_tid = unsafe { GetCurrentThreadId() };
    if owner_tid != 0 && owner_tid == current_tid {
        return unsafe { hide_desktop_pet_hwnd(hwnd) };
    }
    let hwnd_raw = hwnd as isize;
    let (tx, rx) = std::sync::mpsc::sync_channel::<Result<(), String>>(1);
    window
        .run_on_main_thread(move || {
            let res = unsafe { hide_desktop_pet_hwnd(hwnd_raw as HWND) };
            let _ = tx.send(res);
        })
        .map_err(|e| format!("failed to dispatch hide_desktop_pet_window to UI thread: {e}"))?;
    rx.recv_timeout(Duration::from_secs(2))
        .map_err(|_| "hide_desktop_pet_window UI-thread dispatch timed out".to_string())?
}

unsafe fn show_desktop_pet_hwnd(hwnd: HWND) -> Result<(), String> {
    if hwnd.is_null() || IsWindow(hwnd) == 0 {
        return Err("desktop-pet HWND is null or invalid".to_string());
    }
    let current_style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
    let cleaned_style = strip_borderless_popup_style(current_style);
    if cleaned_style != current_style {
        let _ = set_window_style_checked(hwnd, cleaned_style as i32 as isize);
    }

    let current_ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
    let updated_ex = (strip_borderless_popup_ex_style(current_ex)
        | WS_EX_TOOLWINDOW
        | WS_EX_NOACTIVATE)
        & !WS_EX_APPWINDOW;
    if updated_ex != current_ex {
        if let Err(err_code) = set_window_ex_style_checked(hwnd, updated_ex as i32 as isize) {
            return Err(format!(
                "SetWindowLongPtrW(GWL_EXSTYLE) failed before show (win32={err_code})"
            ));
        }
    }
    if (updated_ex & WS_EX_LAYERED) != 0 {
        let mut alpha: u8 = 0;
        let mut flags: u32 = 0;
        let valid_alpha =
            GetLayeredWindowAttributes(hwnd, std::ptr::null_mut(), &mut alpha, &mut flags) != 0
                && (flags & LWA_ALPHA) != 0
                && alpha == 255;
        if !valid_alpha {
            if let Err(err_code) = ensure_layered_full_alpha(hwnd) {
                return Err(format!(
                    "SetLayeredWindowAttributes failed before show (win32={err_code})"
                ));
            }
        }
    }
    ensure_transparent_dwm_background(hwnd);
    disable_win11_dwm_border_and_rounding(hwnd);
    if SetWindowPos(
        hwnd,
        HWND_TOPMOST,
        0,
        0,
        0,
        0,
        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_FRAMECHANGED,
    ) == 0
    {
        let err_code = GetLastError();
        return Err(format!(
            "SetWindowPos(SWP_SHOWWINDOW) failed for desktop-pet (win32={err_code})"
        ));
    }
    let _ = RedrawWindow(
        hwnd,
        std::ptr::null(),
        std::ptr::null_mut(),
        RDW_INVALIDATE | RDW_FRAME | RDW_ALLCHILDREN,
    );
    Ok(())
}

/// Show/restore the desktop-pet window topmost without activating it on its owning UI thread,
/// preserving click-through/tool-window styles and ensuring layered alpha + DWM transparency stay valid.
pub fn show_desktop_pet_window(window: &WebviewWindow) -> Result<(), String> {
    let hwnd = desktop_pet_hwnd(window)?;
    let owner_tid = unsafe { GetWindowThreadProcessId(hwnd, std::ptr::null_mut()) };
    let current_tid = unsafe { GetCurrentThreadId() };
    if owner_tid != 0 && owner_tid == current_tid {
        return unsafe { show_desktop_pet_hwnd(hwnd) };
    }
    let hwnd_raw = hwnd as isize;
    let (tx, rx) = std::sync::mpsc::sync_channel::<Result<(), String>>(1);
    window
        .run_on_main_thread(move || {
            let res = unsafe { show_desktop_pet_hwnd(hwnd_raw as HWND) };
            let _ = tx.send(res);
        })
        .map_err(|e| format!("failed to dispatch show_desktop_pet_window to UI thread: {e}"))?;
    rx.recv_timeout(Duration::from_secs(2))
        .map_err(|_| "show_desktop_pet_window UI-thread dispatch timed out".to_string())?
}

/// Configure the standalone reminder card window: skin-matched Mica/Acrylic or clean rounded frame,
/// tool-window styling (hidden from taskbar/Alt+Tab and resistant to Win+D), and topmost z-order
/// without activating or stealing keyboard focus.
pub fn configure_reminder_window(window: &WebviewWindow, skin_id: &str) {
    apply_window_effects(window, true, skin_id);
    let Ok(raw_hwnd) = window.hwnd() else {
        return;
    };
    let hwnd = raw_hwnd.0 as HWND;
    if hwnd.is_null() {
        return;
    }
    unsafe {
        SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
    }
}

unsafe fn show_window_no_activate_hwnd(hwnd: HWND) -> Result<(), String> {
    if hwnd.is_null() || IsWindow(hwnd) == 0 {
        return Err("Windows HWND is null or invalid".to_string());
    }
    if SetWindowPos(
        hwnd,
        HWND_TOPMOST,
        0,
        0,
        0,
        0,
        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
    ) == 0
    {
        let err_code = GetLastError();
        return Err(format!(
            "SetWindowPos(SWP_SHOWWINDOW) failed (win32={err_code})"
        ));
    }
    Ok(())
}

/// Show a topmost window without activating it or stealing keyboard focus from the foreground app.
/// Executes inline when called on the window's owner UI thread to prevent deadlocks, and dispatches
/// synchronously to the UI thread with bounded timeout when called from background threads.
pub fn show_window_no_activate(window: &WebviewWindow) -> Result<(), String> {
    let raw_hwnd = window
        .hwnd()
        .map_err(|e| format!("failed to read Windows HWND: {e}"))?;
    let hwnd = raw_hwnd.0 as HWND;
    if hwnd.is_null() || unsafe { IsWindow(hwnd) } == 0 {
        return Err("Windows HWND is null or invalid".to_string());
    }
    let owner_tid = unsafe { GetWindowThreadProcessId(hwnd, std::ptr::null_mut()) };
    let current_tid = unsafe { GetCurrentThreadId() };
    if owner_tid != 0 && owner_tid == current_tid {
        return unsafe { show_window_no_activate_hwnd(hwnd) };
    }
    let hwnd_raw = hwnd as isize;
    let (tx, rx) = std::sync::mpsc::sync_channel::<Result<(), String>>(1);
    window
        .run_on_main_thread(move || {
            let res = unsafe { show_window_no_activate_hwnd(hwnd_raw as HWND) };
            let _ = tx.send(res);
        })
        .map_err(|e| {
            format!("failed to dispatch Windows show_window_no_activate to UI thread: {e}")
        })?;
    rx.recv_timeout(Duration::from_secs(2))
        .map_err(|_| "Windows show_window_no_activate UI-thread dispatch timed out".to_string())?
}

/// Show a tool window (sticky or collapsed edge strip) without stealing focus and while
/// enforcing `WS_EX_TOOLWINDOW` (and clearing `WS_EX_APPWINDOW`) so `tao`'s `show()` never
/// leaks it into the taskbar/Alt+Tab or breaks Win+D resistance.
pub fn show_tool_window_no_activate(window: &WebviewWindow) {
    let Ok(raw_hwnd) = window.hwnd() else {
        return;
    };
    let hwnd = raw_hwnd.0 as HWND;
    if hwnd.is_null() {
        return;
    }
    unsafe {
        let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let updated = (ex_style | (WS_EX_TOOLWINDOW as isize)) & !(WS_EX_APPWINDOW as isize);
        if updated != ex_style {
            let _ = set_window_ex_style_checked(hwnd, updated);
        }
        let _ = SetWindowPos(
            hwnd,
            std::ptr::null_mut(),
            0,
            0,
            0,
            0,
            SWP_NOMOVE
                | SWP_NOSIZE
                | SWP_NOZORDER
                | SWP_NOACTIVATE
                | SWP_FRAMECHANGED
                | SWP_SHOWWINDOW,
        );
    }
}

/// Hide a tool window directly via Win32 `ShowWindow(SW_HIDE)` on its owning UI thread.
/// Required as the symmetrical pair of `show_tool_window_no_activate`: sticky windows are
/// created with `.visible(false)` and shown via raw `SetWindowPos(SWP_SHOWWINDOW)`, so tao's
/// cached `WindowFlags::VISIBLE` stays `false` and `window.hide()` silently becomes a no-op.
pub fn hide_tool_window(window: &WebviewWindow) -> Result<(), String> {
    let raw_hwnd = window
        .hwnd()
        .map_err(|e| format!("failed to read tool window HWND: {e}"))?;
    let hwnd = raw_hwnd.0 as HWND;
    if hwnd.is_null() || unsafe { IsWindow(hwnd) == 0 } {
        return Err("tool window HWND is null or invalid".to_string());
    }
    let owner_tid = unsafe { GetWindowThreadProcessId(hwnd, std::ptr::null_mut()) };
    let current_tid = unsafe { GetCurrentThreadId() };
    if owner_tid != 0 && owner_tid == current_tid {
        unsafe {
            let _ = ShowWindow(hwnd, SW_HIDE);
        }
        return Ok(());
    }
    let hwnd_raw = hwnd as isize;
    let (tx, rx) = std::sync::mpsc::sync_channel::<Result<(), String>>(1);
    window
        .run_on_main_thread(move || {
            let h = hwnd_raw as HWND;
            let res = if h.is_null() || unsafe { IsWindow(h) == 0 } {
                Err("tool window HWND became invalid before hide".to_string())
            } else {
                unsafe {
                    let _ = ShowWindow(h, SW_HIDE);
                }
                Ok(())
            };
            let _ = tx.send(res);
        })
        .map_err(|e| format!("failed to dispatch hide_tool_window to UI thread: {e}"))?;
    rx.recv_timeout(Duration::from_secs(2))
        .map_err(|_| "hide_tool_window UI-thread dispatch timed out".to_string())?
}

/// Toggle always-on-top on a tool window via `SetWindowPos` while preserving `WS_EX_TOOLWINDOW`
/// (unlike `tao 0.38.0`'s `set_always_on_top()`, which rewrites `GWL_EXSTYLE` and activates).
pub fn set_tool_window_always_on_top(window: &WebviewWindow, topmost: bool) {
    let Ok(raw_hwnd) = window.hwnd() else {
        return;
    };
    let hwnd = raw_hwnd.0 as HWND;
    if hwnd.is_null() {
        return;
    }
    let insert_after = if topmost { HWND_TOPMOST } else { HWND_NOTOPMOST };
    unsafe {
        let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let updated = (ex_style | (WS_EX_TOOLWINDOW as isize)) & !(WS_EX_APPWINDOW as isize);
        if updated != ex_style {
            let _ = set_window_ex_style_checked(hwnd, updated);
        }
        let _ = SetWindowPos(
            hwnd,
            insert_after,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
    }
}

/// Toggle always-on-top without activating or stealing keyboard focus (`SWP_NOACTIVATE`).
pub fn set_window_always_on_top_no_activate(window: &WebviewWindow, topmost: bool) {
    let Ok(raw_hwnd) = window.hwnd() else {
        return;
    };
    let hwnd = raw_hwnd.0 as HWND;
    if hwnd.is_null() {
        return;
    }
    let insert_after = if topmost { HWND_TOPMOST } else { HWND_NOTOPMOST };
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            insert_after,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }
}

/// Temporarily promote to `HWND_TOPMOST` then drop to `HWND_NOTOPMOST` with `SWP_NOACTIVATE`
/// so a non-topmost expanded drawer reliably surfaces above maximized foreground windows even
/// when Windows Foreground Lock blocks `SetForegroundWindow`.
pub fn raise_window_above_foreground(window: &WebviewWindow) {
    let Ok(raw_hwnd) = window.hwnd() else {
        return;
    };
    let hwnd = raw_hwnd.0 as HWND;
    if hwnd.is_null() {
        return;
    }
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
        let _ = SetWindowPos(
            hwnd,
            HWND_NOTOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }
}

/// Apply or clear `WS_EX_TOOLWINDOW` / `WS_EX_APPWINDOW` and `skip_taskbar` on the drawer HWND.
pub fn apply_drawer_taskbar_style(window: &WebviewWindow, show_in_taskbar: bool) {
    let _ = window.set_skip_taskbar(!show_in_taskbar);
    let Ok(raw_hwnd) = window.hwnd() else {
        return;
    };
    let hwnd = raw_hwnd.0 as HWND;
    if hwnd.is_null() {
        return;
    }
    unsafe {
        let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let updated = compute_windows_drawer_taskbar_ex_style(ex_style, show_in_taskbar);
        if updated != ex_style {
            let _ = set_window_ex_style_checked(hwnd, updated);
            let _ = SetWindowPos(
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
}

/// Disable Windows 11 automatic rounded corners and 1px accent/gray DWM border on transparent
/// frameless windows (`compose` sticky and `desktop-pet`). Safe no-op on Windows 10.
fn disable_win11_dwm_border_and_rounding(hwnd: HWND) {
    unsafe {
        let corner_pref: u32 = DWMWCP_DONOTROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&corner_pref as *const u32).cast::<c_void>(),
            size_of::<u32>() as u32,
        );
        let no_border: u32 = DWMWA_COLOR_NONE;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            (&no_border as *const u32).cast::<c_void>(),
            size_of::<u32>() as u32,
        );
    }
}

/// Restore default Windows 11 DWM corner rounding and border for translucent Mica/Acrylic skins.
/// Safe no-op on Windows 10.
fn restore_win11_dwm_default_frame(hwnd: HWND) {
    unsafe {
        let corner_pref: u32 = DWMWCP_DEFAULT;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&corner_pref as *const u32).cast::<c_void>(),
            size_of::<u32>() as u32,
        );
        let default_border: u32 = DWMWA_COLOR_DEFAULT;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            (&default_border as *const u32).cast::<c_void>(),
            size_of::<u32>() as u32,
        );
    }
}

/// Atomically move and resize a window in logical coordinates by scaling to physical pixels.
pub fn set_window_frame_logical(
    window: &WebviewWindow,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    _animate_secs: Option<f64>,
) -> Result<(), String> {
    let scale = window.scale_factor().unwrap_or(1.0).max(0.5);
    set_window_frame_physical(window, x * scale, y * scale, width * scale, height * scale)
}

/// Atomically move and resize a window in virtual desktop physical coordinates via `SetWindowPos`.
pub fn set_window_frame_physical(
    window: &WebviewWindow,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> Result<(), String> {
    let raw_hwnd = window
        .hwnd()
        .map_err(|e| format!("failed to read window HWND: {e}"))?;
    let hwnd = raw_hwnd.0 as HWND;
    if hwnd.is_null() {
        return Err("window HWND is null".to_string());
    }

    let target_x = x.round() as i32;
    let target_y = y.round() as i32;
    let target_w = width.round().max(1.0) as i32;
    let target_h = height.round().max(1.0) as i32;

    // Fast path: check current rect first to skip no-op moves and avoid redundant DWM layout
    // recalculation (`SWP_NOSIZE`) when only position changes (e.g. desktop pet motion / drag).
    let mut current = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    let mut flags = SWP_NOZORDER | SWP_NOACTIVATE;
    if unsafe { GetWindowRect(hwnd, &mut current) } != 0 {
        let cur_w = current.right - current.left;
        let cur_h = current.bottom - current.top;
        if current.left == target_x
            && current.top == target_y
            && cur_w == target_w
            && cur_h == target_h
        {
            return Ok(());
        }
        if cur_w == target_w && cur_h == target_h {
            flags |= SWP_NOSIZE;
        }
    }

    let ok = unsafe {
        SetWindowPos(
            hwnd,
            std::ptr::null_mut(),
            target_x,
            target_y,
            target_w,
            target_h,
            flags,
        )
    };
    if ok == 0 {
        return Err("SetWindowPos failed".to_string());
    }

    // Moving across mixed-DPI monitors triggers WM_DPICHANGED, during which tao applies Windows'
    // suggested rect and can shift our flush coordinates or size. Verify once and re-pin if drifted.
    let mut actual = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    let got_rect = unsafe { GetWindowRect(hwnd, &mut actual) };
    if got_rect != 0 {
        let actual_w = actual.right - actual.left;
        let actual_h = actual.bottom - actual.top;
        if actual.left != target_x
            || actual.top != target_y
            || actual_w != target_w
            || actual_h != target_h
        {
            let retry_flags = SWP_NOZORDER
                | SWP_NOACTIVATE
                | if actual_w == target_w && actual_h == target_h {
                    SWP_NOSIZE
                } else {
                    0
                };
            let _ = unsafe {
                SetWindowPos(
                    hwnd,
                    std::ptr::null_mut(),
                    target_x,
                    target_y,
                    target_w,
                    target_h,
                    retry_flags,
                )
            };
            if window.label() == crate::window::pet::DESKTOP_PET_LABEL {
                crate::window::pet_input::reapply_for_scale_change(window);
            }
        }
    }

    Ok(())
}

/// Read global OS cursor position in virtual desktop coordinates via `GetCursorPos`.
pub fn get_cursor_logical_position() -> Option<(f64, f64)> {
    let mut pt = POINT { x: 0, y: 0 };
    let ok = unsafe { GetCursorPos(&mut pt) };
    if ok != 0 {
        Some((pt.x as f64, pt.y as f64))
    } else {
        None
    }
}

/// Query whether the primary mouse button is currently pressed via `GetAsyncKeyState`,
/// respecting Windows left-handed mouse button swap (`SM_SWAPBUTTON`).
pub fn is_primary_mouse_button_down() -> Option<bool> {
    let vk = if unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0 {
        VK_RBUTTON
    } else {
        VK_LBUTTON
    };
    let state = unsafe { GetAsyncKeyState(vk as i32) };
    Some((state as u16 & 0x8000) != 0)
}

/// Zero-permission Windows lock-screen check via `OpenInputDesktop`.
/// When the workstation is locked (Winlogon secure desktop active), `OpenInputDesktop` returns null.
pub fn is_screen_locked() -> bool {
    unsafe {
        let hdesk = OpenInputDesktop(0, 0, DESKTOP_READOBJECTS);
        if hdesk.is_null() {
            true
        } else {
            let _ = CloseDesktop(hdesk);
            false
        }
    }
}

/// Single O(1) Win32 foreground fullscreen check (`GetForegroundWindow` + `GetWindowRect`),
/// zero `EnumWindows` overhead. Ignores ZMemo itself and shell/desktop overlay windows.
pub fn is_foreground_fullscreen(monitors: &[MonitorRect]) -> bool {
    if monitors.is_empty() {
        return false;
    }
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_null() || IsWindowVisible(hwnd) == 0 || IsIconic(hwnd) != 0 {
            return false;
        }
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == 0 || pid == std::process::id() {
            return false;
        }
        let mut class_buf = [0u16; 128];
        let class_len = GetClassNameW(hwnd, class_buf.as_mut_ptr(), class_buf.len() as i32);
        if class_len > 0 {
            let class_name = String::from_utf16_lossy(&class_buf[..class_len as usize]);
            if is_ignored_windows_overlay_class(&class_name) {
                return false;
            }
        }
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        if GetWindowRect(hwnd, &mut rect) == 0 {
            return false;
        }
        let width = (rect.right - rect.left) as f64;
        let height = (rect.bottom - rect.top) as f64;
        rect_covers_any_monitor_fullscreen(
            rect.left as f64,
            rect.top as f64,
            width,
            height,
            monitors,
        )
    }
}

fn prev_windows_cpu_times() -> &'static Mutex<Option<(u64, u64, u64)>> {
    static PREV: OnceLock<Mutex<Option<(u64, u64, u64)>>> = OnceLock::new();
    PREV.get_or_init(|| Mutex::new(None))
}

fn filetime_to_u64(ft: FILETIME) -> u64 {
    ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64)
}

/// Pure-Win32 system metrics via `GetSystemTimes` (delta CPU %) and `GetSystemPowerStatus`
/// (battery % & AC power). ZERO subprocess spawning.
pub fn sample_system_metrics() -> SystemMetricsSnapshot {
    let mut idle_ft = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    let mut kernel_ft = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    let mut user_ft = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    // SAFETY: All three pointers reference valid stack `FILETIME` structs.
    let cpu_load_pct = if unsafe { GetSystemTimes(&mut idle_ft, &mut kernel_ft, &mut user_ft) } != 0
    {
        let cur_idle = filetime_to_u64(idle_ft);
        let cur_kernel = filetime_to_u64(kernel_ft);
        let cur_user = filetime_to_u64(user_ft);
        if let Ok(mut prev_guard) = prev_windows_cpu_times().lock() {
            let pct = prev_guard.and_then(|(prev_idle, prev_kernel, prev_user)| {
                let idle_delta = cur_idle.saturating_sub(prev_idle);
                let kernel_delta = cur_kernel.saturating_sub(prev_kernel);
                let user_delta = cur_user.saturating_sub(prev_user);
                // In Win32 GetSystemTimes, kernel time includes idle time.
                let total = kernel_delta.saturating_add(user_delta);
                if total == 0 {
                    None
                } else {
                    let busy = total.saturating_sub(idle_delta);
                    Some(((busy as f64 / total as f64) * 100.0).clamp(0.0, 100.0) as f32)
                }
            });
            *prev_guard = Some((cur_idle, cur_kernel, cur_user));
            pct
        } else {
            None
        }
    } else {
        None
    };

    let mut power = SYSTEM_POWER_STATUS {
        ACLineStatus: 255,
        BatteryFlag: 255,
        BatteryLifePercent: 255,
        SystemStatusFlag: 0,
        BatteryLifeTime: u32::MAX,
        BatteryFullLifeTime: u32::MAX,
    };
    // SAFETY: `power` is a valid stack `SYSTEM_POWER_STATUS` struct.
    let (battery_pct, on_ac_power) = if unsafe { GetSystemPowerStatus(&mut power) } != 0 {
        let has_battery = (power.BatteryFlag & 128) == 0 && power.BatteryFlag != 255;
        let pct = if has_battery && power.BatteryLifePercent <= 100 {
            Some(power.BatteryLifePercent)
        } else {
            None
        };
        let ac = match power.ACLineStatus {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        };
        (pct, ac)
    } else {
        (None, None)
    };

    SystemMetricsSnapshot {
        cpu_load_pct,
        battery_pct,
        on_ac_power,
    }
}

struct EnumWindowsContext {
    self_pid: u32,
    windows: Vec<ExternalWindowRect>,
}

unsafe extern "system" fn enum_windows_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let ctx = &mut *(lparam as *mut EnumWindowsContext);

    if IsWindowVisible(hwnd) == 0 || IsIconic(hwnd) != 0 {
        return 1;
    }

    let mut pid: u32 = 0;
    GetWindowThreadProcessId(hwnd, &mut pid);
    if pid == 0 || pid == ctx.self_pid {
        return 1;
    }

    // Skip click-through overlays, invisible non-activating helper tool windows, and translucent curtains
    let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
    if (ex_style & WS_EX_TRANSPARENT) != 0 {
        return 1;
    }
    if (ex_style & WS_EX_TOOLWINDOW) != 0 && (ex_style & WS_EX_NOACTIVATE) != 0 {
        return 1;
    }
    if (ex_style & WS_EX_LAYERED) != 0 {
        let mut alpha: u8 = 255;
        let mut flags: u32 = 0;
        if GetLayeredWindowAttributes(hwnd, std::ptr::null_mut(), &mut alpha, &mut flags) != 0
            && (flags & LWA_ALPHA) != 0
            && alpha < 215
        {
            return 1;
        }
    }

    let mut class_buf = [0u16; 128];
    let class_len = GetClassNameW(hwnd, class_buf.as_mut_ptr(), class_buf.len() as i32);
    if class_len > 0 {
        let class_name = String::from_utf16_lossy(&class_buf[..class_len as usize]);
        if is_ignored_windows_overlay_class(&class_name) {
            return 1;
        }
    }

    // Skip cloaked UWP / virtual-desktop background windows
    let mut cloaked: u32 = 0;
    let hr_cloak = DwmGetWindowAttribute(
        hwnd,
        DWMWA_CLOAKED as u32,
        (&mut cloaked as *mut u32).cast::<c_void>(),
        size_of::<u32>() as u32,
    );
    if hr_cloak == 0 && cloaked != 0 {
        return 1;
    }

    let mut rect = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    let hr_bounds = DwmGetWindowAttribute(
        hwnd,
        DWMWA_EXTENDED_FRAME_BOUNDS as u32,
        (&mut rect as *mut RECT).cast::<c_void>(),
        size_of::<RECT>() as u32,
    );
    if hr_bounds != 0 && GetWindowRect(hwnd, &mut rect) == 0 {
        return 1;
    }

    let width = (rect.right - rect.left) as f64;
    let height = (rect.bottom - rect.top) as f64;
    if width >= 180.0 && height >= 100.0 {
        ctx.windows.push(ExternalWindowRect::external_with_key(
            rect.left as f64,
            rect.top as f64,
            width,
            height,
            hwnd as usize as u64,
        ));
    }

    1
}

/// Enumerate visible, non-minimized, non-cloaked third-party windows in Z-order.
pub fn list_visible_external_windows() -> Vec<ExternalWindowRect> {
    crate::diagnostics::record_window_enum();
    let mut ctx = EnumWindowsContext {
        self_pid: std::process::id(),
        windows: Vec::new(),
    };
    unsafe {
        EnumWindows(
            Some(enum_windows_proc),
            (&mut ctx as *mut EnumWindowsContext) as LPARAM,
        );
    }
    ctx.windows
}

/// Temporarily clear Acrylic on Win10 during window drag to prevent DWM stutter.
pub fn on_drawer_drag_start(window: &WebviewWindow) {
    if DRAWER_ACRYLIC_ACTIVE.load(Ordering::Relaxed) {
        let _ = clear_acrylic(window);
        DRAG_SUSPENDED_ACRYLIC.store(true, Ordering::Relaxed);
    }
}

/// Restore Acrylic on Win10 once window drag completes (only if it was suspended for a translucent skin).
pub fn on_drawer_drag_end(window: &WebviewWindow) {
    if DRAG_SUSPENDED_ACRYLIC.swap(false, Ordering::Relaxed)
        && DRAWER_ACRYLIC_ACTIVE.load(Ordering::Relaxed)
    {
        let _ = apply_acrylic(window, Some(WIN10_ACRYLIC_TINT));
    }
}

/// Mark torn-off desktop sticky / pet as a Win32 tool window so `Win+D` / Show Desktop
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
        let updated = (ex_style | (WS_EX_TOOLWINDOW as isize)) & !(WS_EX_APPWINDOW as isize);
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
