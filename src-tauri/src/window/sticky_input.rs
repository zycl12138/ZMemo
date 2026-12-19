//! The WebView reports visible surfaces in CSS pixels. Opacity never affects input.
use std::collections::HashMap as PerchMap;
use std::sync::{Mutex, OnceLock};
use tauri::WebviewWindow;

#[cfg(any(target_os = "macos", target_os = "windows"))]
use tauri::{Emitter, Manager};

#[cfg(any(target_os = "macos", target_os = "windows"))]
pub const EVENT_STICKY_HOVER: &str = "zmemo://sticky-hover";

#[derive(Debug, serde::Deserialize)]
pub struct Region {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    radius: f64,
}

impl Region {
    #[cfg(any(target_os = "macos", test))]
    fn contains(&self, x: f64, y: f64) -> bool {
        let x = x - self.x;
        let y = y - self.y;
        if x < 0.0 || y < 0.0 || x >= self.width || y >= self.height {
            return false;
        }
        let r = self.radius;
        let dx = (r - x.min(self.width - x)).max(0.0);
        let dy = (r - y.min(self.height - y)).max(0.0);
        dx * dx + dy * dy <= r * r
    }
}

pub fn update(window: &WebviewWindow, mut regions: Vec<Region>) -> Result<(), String> {
    if regions.is_empty()
        || regions.iter().any(|r| {
            !r.x.is_finite()
                || !r.y.is_finite()
                || !r.width.is_finite()
                || !r.height.is_finite()
                || !r.radius.is_finite()
                || r.width <= 0.0
                || r.height <= 0.0
        })
    {
        return Err("invalid sticky regions".into());
    }
    for r in &mut regions {
        r.radius = r.radius.clamp(0.0, r.width.min(r.height) * 0.5);
    }
    remember_perch(window.label(), &regions[0]);
    #[cfg(target_os = "macos")]
    return mac::apply(window, regions);
    #[cfg(target_os = "windows")]
    return windows::apply(window, &regions);
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = window;
        Ok(())
    }
}

#[cfg(target_os = "macos")]
pub use mac::remove;

#[cfg(target_os = "windows")]
pub use windows::remove;

/// Main visible surface per sticky window (CSS px relative to the window content), used by the
/// desktop pet so it lands on the visible capsule/card instead of the transparent window frame.
fn perch_surfaces() -> &'static Mutex<PerchMap<String, (f64, f64, f64, f64)>> {
    static PERCHES: OnceLock<Mutex<PerchMap<String, (f64, f64, f64, f64)>>> = OnceLock::new();
    PERCHES.get_or_init(|| Mutex::new(PerchMap::new()))
}

fn remember_perch(label: &str, main: &Region) {
    let next = (main.x, main.y, main.width, main.height);
    let changed = match perch_surfaces().lock() {
        Ok(mut map) => map.insert(label.to_string(), next) != Some(next),
        Err(_) => false,
    };
    if changed {
        crate::window::pet::notify_zmemo_window_changed();
    }
}

/// Visible main surface `(x, y, width, height)` in CSS px for a sticky window, if reported.
pub fn perch_surface(label: &str) -> Option<(f64, f64, f64, f64)> {
    perch_surfaces().lock().ok()?.get(label).copied()
}

pub fn forget_perch(label: &str) {
    if let Ok(mut map) = perch_surfaces().lock() {
        map.remove(label);
    }
}

#[cfg(target_os = "macos")]
mod mac {
    use super::*;
    use block2::RcBlock;
    use objc2::rc::Retained;
    use objc2::runtime::AnyObject;
    use objc2_app_kit::{NSEvent, NSEventMask, NSWindow};
    use objc2_foundation::MainThreadMarker;
    use std::cell::{Cell, RefCell};
    use std::collections::HashMap;
    use std::ptr::NonNull;
    use tauri::AppHandle;

    use crate::db::StickyHoverPayload;

    struct Surface {
        label: String,
        app: AppHandle,
        window: Retained<NSWindow>,
        regions: Vec<Region>,
        hovered: Cell<bool>,
    }

    impl Surface {
        fn refresh(&self) {
            let p = self.window.mouseLocationOutsideOfEventStream();
            let size = self.window.frame().size;
            let y = size.height - p.y;
            let in_bounds = p.x >= 0.0 && p.x < size.width && y >= 0.0 && y < size.height;
            let hit_surface = in_bounds && self.regions.iter().any(|r| r.contains(p.x, y));
            let ignore = in_bounds && !hit_surface;
            let was_ignoring = self.window.ignoresMouseEvents();
            if was_ignoring != ignore {
                self.window.setIgnoresMouseEvents(ignore);
            }

            let mut hovered = hit_surface && self.window.isVisible();
            if hovered && !was_ignoring {
                if let Some(mtm) = MainThreadMarker::new() {
                    let top_num = NSWindow::windowNumberAtPoint_belowWindowWithWindowNumber(
                        NSEvent::mouseLocation(),
                        0,
                        mtm,
                    );
                    if top_num != self.window.windowNumber() {
                        hovered = false;
                    }
                }
            }

            if self.hovered.get() != hovered {
                self.hovered.set(hovered);
                let _ = self.app.emit_to(
                    &self.label,
                    EVENT_STICKY_HOVER,
                    StickyHoverPayload {
                        label: self.label.clone(),
                        hovered,
                    },
                );
            }
        }
    }

    // AppKit delivers both monitors on the main thread. A local monitor alone
    // cannot re-enable input after events start going to the app underneath.
    #[derive(Default)]
    struct Tracking {
        surfaces: HashMap<String, Surface>,
        monitors: Vec<Retained<AnyObject>>,
    }
    thread_local! { static TRACKING: RefCell<Tracking> = RefCell::default(); }

    fn refresh_all() {
        TRACKING.with(|state| {
            for surface in state.borrow().surfaces.values() {
                surface.refresh();
            }
        });
    }

    pub fn apply(win: &WebviewWindow, regions: Vec<Region>) -> Result<(), String> {
        let raw = win.ns_window().map_err(|e| e.to_string())?;
        // SAFETY: synchronous window commands run on the AppKit main thread.
        // Keep the NSWindow alive only until its Tauri Destroyed event.
        let window = unsafe { Retained::retain(raw.cast::<NSWindow>()) }.ok_or("missing window")?;
        window.setAcceptsMouseMovedEvents(true);
        let label = win.label().to_owned();
        let app = win.app_handle().clone();
        TRACKING.with(|state| {
            let mut state = state.borrow_mut();
            if state.monitors.is_empty() {
                let mask =
                    NSEventMask::MouseMoved | NSEventMask::LeftMouseUp | NSEventMask::RightMouseUp;
                let global = RcBlock::new(|_: NonNull<NSEvent>| refresh_all());
                let global = NSEvent::addGlobalMonitorForEventsMatchingMask_handler(mask, &global)
                    .ok_or("failed to track pointer outside ZMemo")?;
                let local = RcBlock::new(|event: NonNull<NSEvent>| {
                    refresh_all();
                    event.as_ptr()
                });
                // SAFETY: the block forwards the original event unchanged.
                let Some(local) = (unsafe {
                    NSEvent::addLocalMonitorForEventsMatchingMask_handler(mask, &local)
                }) else {
                    unsafe { NSEvent::removeMonitor(&global) };
                    return Err("failed to track pointer inside ZMemo".into());
                };
                state.monitors.extend([global, local]);
            }
            let prev_hovered = state
                .surfaces
                .get(&label)
                .map(|s| s.hovered.get())
                .unwrap_or(false);
            let surface = Surface {
                label: label.clone(),
                app,
                window,
                regions,
                hovered: Cell::new(prev_hovered),
            };
            surface.refresh();
            state.surfaces.insert(label, surface);
            Ok(())
        })
    }

    pub fn remove(label: &str) {
        TRACKING.with(|state| {
            let mut state = state.borrow_mut();
            state.surfaces.remove(label);
            if state.surfaces.is_empty() {
                for monitor in state.monitors.drain(..) {
                    // SAFETY: each token came from AppKit and is removed once.
                    unsafe { NSEvent::removeMonitor(&monitor) };
                }
            }
        });
    }
}

#[cfg(target_os = "windows")]
mod windows {
    use super::*;
    use std::cell::RefCell;
    use std::collections::HashMap;
    use tauri::AppHandle;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::{
        CombineRgn, CreateRectRgn, CreateRoundRectRgn, DeleteObject, SetWindowRgn, RGN_OR,
    };
    use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetAncestor, GetCursorPos, IsWindowVisible, KillTimer, SetTimer, WindowFromPoint, GA_ROOT,
        WM_NCDESTROY, WM_SETCURSOR, WM_TIMER,
    };

    use crate::db::StickyHoverPayload;

    const HOVER_SUBCLASS_ID: usize = 2;
    const HOVER_LEAVE_TIMER_ID: usize = 0x5A4D;
    const HOVER_LEAVE_POLL_MS: u32 = 120;

    struct HoverEntry {
        label: String,
        app: AppHandle,
        hovered: bool,
        timer_active: bool,
    }

    thread_local! {
        static STICKY_HOVERS: RefCell<HashMap<isize, HoverEntry>> = RefCell::new(HashMap::new());
    }

    unsafe fn is_cursor_over_root(hwnd: HWND) -> bool {
        if IsWindowVisible(hwnd) == 0 {
            return false;
        }
        let mut pt = POINT { x: 0, y: 0 };
        if GetCursorPos(&mut pt) == 0 {
            return false;
        }
        let hit = WindowFromPoint(pt);
        if hit.is_null() {
            return false;
        }
        hit == hwnd || GetAncestor(hit, GA_ROOT) == hwnd
    }

    unsafe extern "system" fn on_sticky_message(
        hwnd: HWND,
        msg: u32,
        wp: WPARAM,
        lp: LPARAM,
        id: usize,
        _: usize,
    ) -> LRESULT {
        let key = hwnd as isize;
        match msg {
            WM_SETCURSOR => {
                if is_cursor_over_root(hwnd) {
                    let emit = STICKY_HOVERS.with(|map| {
                        let mut map = map.borrow_mut();
                        let entry = map.get_mut(&key)?;
                        if !entry.timer_active {
                            if SetTimer(hwnd, HOVER_LEAVE_TIMER_ID, HOVER_LEAVE_POLL_MS, None) != 0
                            {
                                entry.timer_active = true;
                            }
                        }
                        if !entry.hovered {
                            entry.hovered = true;
                            return Some((entry.app.clone(), entry.label.clone()));
                        }
                        None
                    });
                    if let Some((app, label)) = emit {
                        let _ = app.emit_to(
                            &label,
                            EVENT_STICKY_HOVER,
                            StickyHoverPayload {
                                label: label.clone(),
                                hovered: true,
                            },
                        );
                    }
                }
            }
            WM_TIMER if wp == HOVER_LEAVE_TIMER_ID => {
                if !is_cursor_over_root(hwnd) {
                    let emit = STICKY_HOVERS.with(|map| {
                        let mut map = map.borrow_mut();
                        let entry = map.get_mut(&key)?;
                        if entry.timer_active {
                            let _ = KillTimer(hwnd, HOVER_LEAVE_TIMER_ID);
                            entry.timer_active = false;
                        }
                        if entry.hovered {
                            entry.hovered = false;
                            return Some((entry.app.clone(), entry.label.clone()));
                        }
                        None
                    });
                    if let Some((app, label)) = emit {
                        let _ = app.emit_to(
                            &label,
                            EVENT_STICKY_HOVER,
                            StickyHoverPayload {
                                label: label.clone(),
                                hovered: false,
                            },
                        );
                    }
                }
            }
            WM_NCDESTROY => {
                STICKY_HOVERS.with(|map| {
                    if let Some(entry) = map.borrow_mut().remove(&key) {
                        if entry.timer_active {
                            let _ = KillTimer(hwnd, HOVER_LEAVE_TIMER_ID);
                        }
                    }
                });
                let _ = RemoveWindowSubclass(hwnd, Some(on_sticky_message), id);
            }
            _ => {}
        }
        DefSubclassProc(hwnd, msg, wp, lp)
    }

    fn ensure_hover_tracking(window: &WebviewWindow, hwnd: HWND) {
        let key = hwnd as isize;
        let already_installed = STICKY_HOVERS.with(|map| map.borrow().contains_key(&key));
        if already_installed {
            return;
        }
        let label = window.label().to_owned();
        let app = window.app_handle().clone();
        // SAFETY: synchronous `set_sticky_regions` runs on the owner UI thread; subclass forwards
        // every message and cleans itself up on `WM_NCDESTROY`.
        if unsafe { SetWindowSubclass(hwnd, Some(on_sticky_message), HOVER_SUBCLASS_ID, 0) } != 0 {
            STICKY_HOVERS.with(|map| {
                map.borrow_mut().insert(
                    key,
                    HoverEntry {
                        label,
                        app,
                        hovered: false,
                        timer_active: false,
                    },
                );
            });
        }
    }

    pub fn apply(window: &WebviewWindow, regions: &[Region]) -> Result<(), String> {
        let raw_hwnd = window.hwnd().map_err(|e| e.to_string())?;
        let hwnd = raw_hwnd.0 as HWND;
        ensure_hover_tracking(window, hwnd);
        let scale = window.scale_factor().map_err(|e| e.to_string())?;
        let px = |n: f64| (n * scale).round() as i32;
        // SAFETY: the OS takes ownership of the combined HRGN only on success.
        // All intermediate and failed regions are freed here.
        unsafe {
            let shape = CreateRectRgn(0, 0, 0, 0);
            if shape.is_null() {
                return Err("failed to allocate sticky region".into());
            }
            for r in regions {
                let diameter = px(r.radius * 2.0);
                let part = CreateRoundRectRgn(
                    px(r.x),
                    px(r.y),
                    px(r.x + r.width),
                    px(r.y + r.height),
                    diameter,
                    diameter,
                );
                if part.is_null() {
                    DeleteObject(shape);
                    return Err("failed to create sticky surface".into());
                }
                let combined = CombineRgn(shape, shape, part, RGN_OR);
                DeleteObject(part);
                if combined == 0 {
                    DeleteObject(shape);
                    return Err("failed to combine sticky surfaces".into());
                }
            }
            if SetWindowRgn(hwnd, shape, 1) == 0 {
                DeleteObject(shape);
                return Err("failed to apply sticky surfaces".into());
            }
        }
        Ok(())
    }

    pub fn remove(label: &str) {
        STICKY_HOVERS.with(|map| {
            map.borrow_mut().retain(|_, entry| entry.label != label);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compact_input_only_captures_the_row_and_pet() {
        let row = Region {
            x: 15.0,
            y: 79.0,
            width: 306.0,
            height: 36.0,
            radius: 10.0,
        };
        let pet = Region {
            x: 190.0,
            y: 42.0,
            width: 40.0,
            height: 37.0,
            radius: 0.0,
        };
        let hit = |x, y| row.contains(x, y) || pet.contains(x, y);
        assert!(hit(210.0, 48.0));
        assert!(hit(100.0, 92.0));
        assert!(!hit(100.0, 48.0));
        assert!(!hit(15.0, 79.0));
        assert!(!hit(100.0, 116.0));
        assert!(!hit(322.0, 92.0));
    }

    #[test]
    fn blank_card_interior_blocks_clicks_even_at_rounded_edges() {
        let card = Region {
            x: 0.0,
            y: 0.0,
            width: 280.0,
            height: 300.0,
            radius: 14.0,
        };
        assert!(card.contains(140.0, 150.0));
        assert!(card.contains(279.0, 70.0));
        assert!(!card.contains(279.0, 299.0));
        assert!(!card.contains(-1.0, 100.0));
    }
}
