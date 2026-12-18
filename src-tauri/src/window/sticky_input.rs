//! The WebView reports visible surfaces in CSS pixels. Opacity never affects input.
use std::collections::HashMap as PerchMap;
use std::sync::{Mutex, OnceLock};
use tauri::WebviewWindow;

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
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::ptr::NonNull;

    struct Surface {
        window: Retained<NSWindow>,
        regions: Vec<Region>,
    }

    impl Surface {
        fn refresh(&self) {
            let p = self.window.mouseLocationOutsideOfEventStream();
            let size = self.window.frame().size;
            let y = size.height - p.y;
            let ignore = p.x >= 0.0
                && p.x < size.width
                && y >= 0.0
                && y < size.height
                && !self.regions.iter().any(|r| r.contains(p.x, y));
            if self.window.ignoresMouseEvents() != ignore {
                self.window.setIgnoresMouseEvents(ignore);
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
            let surface = Surface { window, regions };
            surface.refresh();
            state.surfaces.insert(win.label().to_owned(), surface);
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
    use windows_sys::Win32::Graphics::Gdi::{
        CombineRgn, CreateRectRgn, CreateRoundRectRgn, DeleteObject, SetWindowRgn, RGN_OR,
    };

    pub fn apply(window: &WebviewWindow, regions: &[Region]) -> Result<(), String> {
        let hwnd = window.hwnd().map_err(|e| e.to_string())?;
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
            if SetWindowRgn(hwnd.0.cast(), shape, 1) == 0 {
                DeleteObject(shape);
                return Err("failed to apply sticky surfaces".into());
            }
        }
        Ok(())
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
