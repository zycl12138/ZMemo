//! The WebView reports visible surfaces in CSS pixels. Opacity never affects input.
use std::collections::HashMap as PerchMap;
use std::sync::{Mutex, OnceLock};
use tauri::WebviewWindow;

#[cfg(any(target_os = "macos", target_os = "windows", test))]
use std::time::{Duration, Instant};

#[cfg(any(target_os = "macos", target_os = "windows"))]
use tauri::{Emitter, Manager};

#[cfg(any(target_os = "macos", target_os = "windows"))]
pub const EVENT_STICKY_HOVER: &str = "zmemo://sticky-hover";

#[cfg(any(target_os = "macos", test))]
const PASSTHROUGH_MOVE_THROTTLE: Duration = Duration::from_millis(120);
#[cfg(any(target_os = "macos", test))]
const PASSTHROUGH_MIN_CURSOR_DELTA: f64 = 6.0;
#[cfg(any(target_os = "macos", test))]
const PASSTHROUGH_NEAR_MARGIN_PX: f64 = 28.0;
#[cfg(any(target_os = "macos", test))]
const OCCLUSION_RECHECK_INTERVAL: Duration = Duration::from_millis(250);

#[derive(Debug, Clone, serde::Deserialize)]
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

/// Toggle full-window click-through mode for a sticky window (`note`/`group`/`list`/`compose`).
/// While enabled, mouse clicks pass directly to underlying windows and hover polling timers /
/// global mouse monitors are suspended (0% idle CPU). On disable, cached hit regions & hover
/// tracking are seamlessly restored.
pub fn set_click_through(
    window: &WebviewWindow,
    enabled: bool,
    always_on_top: bool,
) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let _ = always_on_top;
        mac::set_click_through(window, enabled)
    }
    #[cfg(target_os = "windows")]
    {
        windows::set_click_through(window, enabled, always_on_top)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = (window, enabled, always_on_top);
        Ok(())
    }
}

/// Re-apply cached logical sticky regions after a monitor DPI scale-factor change on Windows
/// so custom-region stickies (e.g. compose capsules) moving between 100%/150%/200% monitors
/// re-clip accurately using the event's `scale_factor` without re-classifying normal cards.
pub fn reapply_for_scale_change(window: &WebviewWindow, scale_factor: f64) {
    #[cfg(target_os = "windows")]
    {
        windows::reapply_for_scale_change(window, scale_factor);
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = (window, scale_factor);
    }
}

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

#[cfg(any(target_os = "macos", target_os = "windows", test))]
fn regions_need_passthrough(regions: &[Region], frame_width: f64, frame_height: f64) -> bool {
    if frame_width <= 0.0 || frame_height <= 0.0 || regions.is_empty() {
        return true;
    }
    let frame_area = frame_width * frame_height;
    let covers_whole_frame = regions.iter().any(|r| {
        let region_area = r.width.max(0.0) * r.height.max(0.0);
        r.x <= 4.0 && r.y <= 4.0 && (region_area / frame_area) >= 0.95
    });
    !covers_whole_frame
}

#[cfg(any(target_os = "windows", test))]
fn compute_win32_round_rect_bounds(r: &Region, scale: f64) -> (i32, i32, i32, i32, i32) {
    let px = |n: f64| (n * scale).round() as i32;
    let left = px(r.x);
    let top = px(r.y);
    // Win32 `CreateRoundRectRgn` treats right/bottom as exclusive, so add +1 to prevent
    // 1px right/bottom edge clipping.
    let right = px(r.x + r.width) + 1;
    let bottom = px(r.y + r.height) + 1;
    let diameter = px(r.radius * 2.0);
    (left, top, right, bottom, diameter)
}

#[cfg(any(target_os = "windows", test))]
fn should_reapply_custom_region_on_scale_change(
    has_custom_region: bool,
    cached_regions: &[Region],
) -> bool {
    has_custom_region && !cached_regions.is_empty()
}

#[cfg(any(target_os = "windows", test))]
fn resolve_scale_change_factor(event_scale_factor: f64, fallback_scale: f64) -> f64 {
    let raw = if event_scale_factor.is_finite() && event_scale_factor > 0.0 {
        event_scale_factor
    } else if fallback_scale.is_finite() && fallback_scale > 0.0 {
        fallback_scale
    } else {
        1.0
    };
    raw.max(0.5)
}

#[cfg(any(target_os = "macos", test))]
fn point_in_expanded_frame(cursor: (f64, f64), frame: (f64, f64, f64, f64), margin: f64) -> bool {
    let (cx, cy) = cursor;
    let (fx, fy, fw, fh) = frame;
    if fw <= 0.0 || fh <= 0.0 {
        return true;
    }
    cx >= fx - margin && cx < fx + fw + margin && cy >= fy - margin && cy < fy + fh + margin
}

#[cfg(any(target_os = "macos", test))]
fn should_skip_passthrough_move(
    now: Instant,
    last_refresh: Option<Instant>,
    cursor: (f64, f64),
    last_cursor: Option<(f64, f64)>,
    bypass_for_active_surface: bool,
) -> bool {
    if bypass_for_active_surface {
        return false;
    }
    if let Some(prev_t) = last_refresh {
        if now.saturating_duration_since(prev_t) < PASSTHROUGH_MOVE_THROTTLE {
            return true;
        }
    }
    if let Some((lx, ly)) = last_cursor {
        if (cursor.0 - lx).hypot(cursor.1 - ly) < PASSTHROUGH_MIN_CURSOR_DELTA {
            return true;
        }
    }
    false
}

#[cfg(any(target_os = "macos", test))]
fn should_query_occlusion(
    now: Instant,
    was_in_hit_surface: bool,
    last_check: Option<Instant>,
    force_recheck: bool,
) -> bool {
    if force_recheck || !was_in_hit_surface {
        return true;
    }
    match last_check {
        None => true,
        Some(prev) => now.saturating_duration_since(prev) >= OCCLUSION_RECHECK_INTERVAL,
    }
}

#[cfg(target_os = "macos")]
mod mac {
    use super::*;
    use block2::RcBlock;
    use objc2::rc::Retained;
    use objc2::runtime::AnyObject;
    use objc2::{define_class, msg_send, AnyThread, DefinedClass, MainThreadOnly};
    use objc2_app_kit::{
        NSEvent, NSEventMask, NSEventType, NSTrackingArea, NSTrackingAreaOptions, NSWindow,
    };
    use objc2_foundation::{MainThreadMarker, NSObject, NSPoint};
    use std::cell::{Cell, RefCell};
    use std::collections::{HashMap, HashSet};
    use std::ptr::NonNull;
    use tauri::AppHandle;

    use crate::db::StickyHoverPayload;

    struct StickyHoverTrackerIvars {
        label: String,
        app: AppHandle,
        hovered: Cell<bool>,
    }

    define_class!(
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        #[ivars = StickyHoverTrackerIvars]
        struct ZMemoStickyHoverTracker;

        impl ZMemoStickyHoverTracker {
            #[unsafe(method(mouseEntered:))]
            fn mouse_entered(&self, _event: Option<&NSEvent>) {
                self.set_hovered(true);
            }

            #[unsafe(method(mouseExited:))]
            fn mouse_exited(&self, _event: Option<&NSEvent>) {
                self.set_hovered(false);
            }
        }
    );

    impl ZMemoStickyHoverTracker {
        fn new(
            mtm: MainThreadMarker,
            label: String,
            app: AppHandle,
            initial_hovered: bool,
        ) -> Retained<Self> {
            let this = mtm.alloc::<Self>().set_ivars(StickyHoverTrackerIvars {
                label,
                app,
                hovered: Cell::new(initial_hovered),
            });
            // SAFETY: Standard designated `init` on `NSObject` superclass after ivar initialization.
            unsafe { msg_send![super(this), init] }
        }

        fn set_hovered(&self, hovered: bool) {
            let ivars = self.ivars();
            if ivars.hovered.get() != hovered {
                ivars.hovered.set(hovered);
                let _ = ivars.app.emit_to(
                    &ivars.label,
                    EVENT_STICKY_HOVER,
                    StickyHoverPayload {
                        label: ivars.label.clone(),
                        hovered,
                    },
                );
            }
        }

        fn is_hovered(&self) -> bool {
            self.ivars().hovered.get()
        }
    }

    struct NormalTracking {
        window: Retained<NSWindow>,
        tracker: Retained<ZMemoStickyHoverTracker>,
        area: Retained<NSTrackingArea>,
        detached: Cell<bool>,
    }

    impl NormalTracking {
        fn detach(&self) {
            if self.detached.replace(true) {
                return;
            }
            if let Some(content_view) = self.window.contentView() {
                content_view.removeTrackingArea(&self.area);
            }
        }
    }

    impl Drop for NormalTracking {
        fn drop(&mut self) {
            self.detach();
        }
    }

    struct PassthroughSurface {
        label: String,
        app: AppHandle,
        window: Retained<NSWindow>,
        regions: Vec<Region>,
        cached_frame: Cell<(f64, f64, f64, f64)>,
        hovered: Cell<bool>,
        in_hit_surface: Cell<bool>,
        ignoring_transparent_pad: Cell<bool>,
        last_occluded: Cell<bool>,
        last_occlusion_check_at: Cell<Option<Instant>>,
    }

    impl PassthroughSurface {
        fn refresh(
            &self,
            mouse_loc: NSPoint,
            now: Instant,
            mtm: Option<MainThreadMarker>,
            force_occlusion_check: bool,
        ) {
            let frame = self.window.frame();
            self.cached_frame.set((
                frame.origin.x,
                frame.origin.y,
                frame.size.width,
                frame.size.height,
            ));
            let px = mouse_loc.x - frame.origin.x;
            let py_bottom = mouse_loc.y - frame.origin.y;
            let y = frame.size.height - py_bottom;
            let in_bounds =
                px >= 0.0 && px < frame.size.width && y >= 0.0 && y < frame.size.height;
            let hit_surface = in_bounds && self.regions.iter().any(|r| r.contains(px, y));
            let ignore = in_bounds && !hit_surface;
            self.ignoring_transparent_pad.set(ignore);
            let was_ignoring = self.window.ignoresMouseEvents();
            if was_ignoring != ignore {
                self.window.setIgnoresMouseEvents(ignore);
            }

            let visible_hit = hit_surface && self.window.isVisible();
            let hovered = if !visible_hit {
                self.in_hit_surface.set(false);
                self.last_occlusion_check_at.set(None);
                self.last_occluded.set(false);
                false
            } else if was_ignoring {
                // Window just flipped ignoresMouseEvents true -> false; verify occlusion on next tick.
                self.in_hit_surface.set(true);
                self.last_occlusion_check_at.set(None);
                self.last_occluded.set(false);
                true
            } else {
                let was_in_hit_surface = self.in_hit_surface.replace(true);
                if should_query_occlusion(
                    now,
                    was_in_hit_surface,
                    self.last_occlusion_check_at.get(),
                    force_occlusion_check,
                ) {
                    let occluded = if let Some(mtm) = mtm {
                        crate::diagnostics::record_sticky_hover_rpc();
                        let top_num = NSWindow::windowNumberAtPoint_belowWindowWithWindowNumber(
                            mouse_loc, 0, mtm,
                        );
                        top_num != self.window.windowNumber()
                    } else {
                        false
                    };
                    self.last_occluded.set(occluded);
                    self.last_occlusion_check_at.set(Some(now));
                }
                !self.last_occluded.get()
            };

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

    // AppKit delivers both monitors on the main thread. Monitors are installed ONLY while at least
    // one sticky actually requires transparent click-through padding (e.g. compose capsule); normal
    // rectangular stickies use zero-overhead per-window `NSTrackingArea` enter/exit notifications.
    #[derive(Default)]
    struct Tracking {
        normal: HashMap<String, NormalTracking>,
        passthrough: HashMap<String, PassthroughSurface>,
        click_through: HashSet<String>,
        cached_regions: HashMap<String, Vec<Region>>,
        monitors: Vec<Retained<AnyObject>>,
        last_refresh_at: Option<Instant>,
        last_cursor: Option<(f64, f64)>,
    }

    impl Tracking {
        fn teardown_monitors_if_unused(&mut self) {
            if self.passthrough.is_empty() && !self.monitors.is_empty() {
                for monitor in self.monitors.drain(..) {
                    // SAFETY: each token came from AppKit and is removed once.
                    unsafe { NSEvent::removeMonitor(&monitor) };
                }
                self.last_refresh_at = None;
                self.last_cursor = None;
            }
        }

        fn ensure_passthrough_monitors(&mut self) -> Result<(), String> {
            if !self.monitors.is_empty() {
                return Ok(());
            }
            let mask =
                NSEventMask::MouseMoved | NSEventMask::LeftMouseUp | NSEventMask::RightMouseUp;
            let global = RcBlock::new(|event: NonNull<NSEvent>| {
                let is_move = unsafe { event.as_ref().r#type() == NSEventType::MouseMoved };
                refresh_passthrough(is_move);
            });
            let global = NSEvent::addGlobalMonitorForEventsMatchingMask_handler(mask, &global)
                .ok_or("failed to track pointer outside ZMemo")?;
            let local = RcBlock::new(|event: NonNull<NSEvent>| {
                let is_move = unsafe { event.as_ref().r#type() == NSEventType::MouseMoved };
                refresh_passthrough(is_move);
                event.as_ptr()
            });
            // SAFETY: the block forwards the original event unchanged.
            let Some(local) = (unsafe {
                NSEvent::addLocalMonitorForEventsMatchingMask_handler(mask, &local)
            }) else {
                unsafe { NSEvent::removeMonitor(&global) };
                return Err("failed to track pointer inside ZMemo".into());
            };
            self.monitors.extend([global, local]);
            Ok(())
        }
    }

    thread_local! { static TRACKING: RefCell<Tracking> = RefCell::default(); }

    fn refresh_passthrough(is_mouse_move: bool) {
        let now = Instant::now();
        let mouse_loc = NSEvent::mouseLocation();
        let cursor = (mouse_loc.x, mouse_loc.y);
        let mtm = MainThreadMarker::new();
        TRACKING.with(|state| {
            {
                let mut st = state.borrow_mut();
                if st.passthrough.is_empty() {
                    return;
                }
                // Pure Rust cached-frame gate: ZERO AppKit `window.frame()` / `ignoresMouseEvents()`
                // calls on far 120-240Hz mouse moves outside any passthrough sticky!
                let bypass = st.passthrough.values().any(|surface| {
                    surface.hovered.get()
                        || surface.in_hit_surface.get()
                        || surface.ignoring_transparent_pad.get()
                        || point_in_expanded_frame(
                            cursor,
                            surface.cached_frame.get(),
                            PASSTHROUGH_NEAR_MARGIN_PX,
                        )
                });
                if is_mouse_move
                    && should_skip_passthrough_move(
                        now,
                        st.last_refresh_at,
                        cursor,
                        st.last_cursor,
                        bypass,
                    )
                {
                    return;
                }
                st.last_refresh_at = Some(now);
                st.last_cursor = Some(cursor);
            }
            let force_occlusion_check = !is_mouse_move;
            for surface in state.borrow().passthrough.values() {
                surface.refresh(mouse_loc, now, mtm, force_occlusion_check);
            }
        });
    }

    pub fn apply(win: &WebviewWindow, regions: Vec<Region>) -> Result<(), String> {
        let raw = win.ns_window().map_err(|e| e.to_string())?;
        // SAFETY: synchronous window commands run on the AppKit main thread.
        // Keep the NSWindow alive only until its Tauri Destroyed event.
        let window = unsafe { Retained::retain(raw.cast::<NSWindow>()) }.ok_or("missing window")?;
        let frame = window.frame();
        let needs_passthrough =
            regions_need_passthrough(&regions, frame.size.width, frame.size.height);
        let label = win.label().to_owned();
        let app = win.app_handle().clone();
        let mtm = MainThreadMarker::new();

        TRACKING.with(|state| {
            let mut state = state.borrow_mut();
            state.cached_regions.insert(label.clone(), regions.clone());

            if state.click_through.contains(&label) {
                if let Some(old_normal) = state.normal.remove(&label) {
                    old_normal.detach();
                }
                state.passthrough.remove(&label);
                state.teardown_monitors_if_unused();
                if !window.ignoresMouseEvents() {
                    window.setIgnoresMouseEvents(true);
                }
                return Ok(());
            }

            if !needs_passthrough {
                // Normal rectangular sticky card: never ignore mouse events, never install global
                // MouseMoved monitor; use a zero-overhead per-window NSTrackingArea (enter/exit only).
                let prev_hovered = state
                    .passthrough
                    .remove(&label)
                    .map(|s| s.hovered.get())
                    .or_else(|| state.normal.get(&label).map(|n| n.tracker.is_hovered()))
                    .unwrap_or(false);
                if window.ignoresMouseEvents() {
                    window.setIgnoresMouseEvents(false);
                }

                if !state.normal.contains_key(&label) {
                    if let (Some(mtm), Some(content_view)) = (mtm, window.contentView()) {
                        let tracker =
                            ZMemoStickyHoverTracker::new(mtm, label.clone(), app, prev_hovered);
                        let options = NSTrackingAreaOptions::ActiveAlways
                            | NSTrackingAreaOptions::MouseEnteredAndExited
                            | NSTrackingAreaOptions::InVisibleRect;
                        let owner_ref: &AnyObject = &tracker;
                        // SAFETY: Main thread AppKit call; `NormalTracking` retains both `tracker`
                        // and `area` and removes the tracking area before dropping.
                        let area = unsafe {
                            NSTrackingArea::initWithRect_options_owner_userInfo(
                                NSTrackingArea::alloc(),
                                content_view.bounds(),
                                options,
                                Some(owner_ref),
                                None,
                            )
                        };
                        content_view.addTrackingArea(&area);

                        // Sync initial hover state once in case cursor is already over the card.
                        let mouse_loc = NSEvent::mouseLocation();
                        let inside_now = window.isVisible()
                            && mouse_loc.x >= frame.origin.x
                            && mouse_loc.x < frame.origin.x + frame.size.width
                            && mouse_loc.y >= frame.origin.y
                            && mouse_loc.y < frame.origin.y + frame.size.height;
                        tracker.set_hovered(inside_now);

                        state.normal.insert(
                            label,
                            NormalTracking {
                                window,
                                tracker,
                                area,
                                detached: Cell::new(false),
                            },
                        );
                    }
                }
                state.teardown_monitors_if_unused();
                return Ok(());
            }

            // Pass-through sticky (e.g. compose capsule with transparent top pet perch padding).
            let prev_hovered = if let Some(old_normal) = state.normal.remove(&label) {
                old_normal.detach();
                old_normal.tracker.is_hovered()
            } else {
                state
                    .passthrough
                    .get(&label)
                    .map(|s| s.hovered.get())
                    .unwrap_or(false)
            };

            window.setAcceptsMouseMovedEvents(true);
            state.ensure_passthrough_monitors()?;

            let surface = PassthroughSurface {
                label: label.clone(),
                app,
                window,
                regions,
                cached_frame: Cell::new((
                    frame.origin.x,
                    frame.origin.y,
                    frame.size.width,
                    frame.size.height,
                )),
                hovered: Cell::new(prev_hovered),
                in_hit_surface: Cell::new(false),
                ignoring_transparent_pad: Cell::new(false),
                last_occluded: Cell::new(false),
                last_occlusion_check_at: Cell::new(None),
            };
            let now = Instant::now();
            let mouse_loc = NSEvent::mouseLocation();
            surface.refresh(mouse_loc, now, mtm, true);
            state.passthrough.insert(label, surface);
            Ok(())
        })
    }

    fn set_click_through_on_main_thread(win: &WebviewWindow, enabled: bool) -> Result<(), String> {
        let raw = win.ns_window().map_err(|e| e.to_string())?;
        let window = unsafe { Retained::retain(raw.cast::<NSWindow>()) }.ok_or("missing window")?;
        let label = win.label().to_owned();
        let app = win.app_handle().clone();

        if enabled {
            let was_hovered = TRACKING.with(|state| {
                let mut state = state.borrow_mut();
                state.click_through.insert(label.clone());
                let prev = state
                    .passthrough
                    .remove(&label)
                    .map(|s| s.hovered.get())
                    .or_else(|| {
                        state.normal.remove(&label).map(|old| {
                            old.detach();
                            old.tracker.is_hovered()
                        })
                    })
                    .unwrap_or(false);
                state.teardown_monitors_if_unused();
                prev
            });
            window.setIgnoresMouseEvents(true);
            if was_hovered {
                let _ = app.emit_to(
                    &label,
                    EVENT_STICKY_HOVER,
                    StickyHoverPayload {
                        label: label.clone(),
                        hovered: false,
                    },
                );
            }
            return Ok(());
        }

        let cached_regions = TRACKING.with(|state| {
            let mut state = state.borrow_mut();
            state.click_through.remove(&label);
            state.cached_regions.get(&label).cloned()
        });
        window.setIgnoresMouseEvents(false);
        if let Some(regions) = cached_regions {
            if !regions.is_empty() {
                apply(win, regions)?;
            }
        }
        Ok(())
    }

    pub fn set_click_through(win: &WebviewWindow, enabled: bool) -> Result<(), String> {
        if MainThreadMarker::new().is_some() {
            return set_click_through_on_main_thread(win, enabled);
        }
        let win_clone = win.clone();
        let (tx, rx) = std::sync::mpsc::sync_channel::<Result<(), String>>(1);
        win.run_on_main_thread(move || {
            let _ = tx.send(set_click_through_on_main_thread(&win_clone, enabled));
        })
        .map_err(|e| format!("failed to dispatch sticky click-through to main thread: {e}"))?;
        rx.recv_timeout(Duration::from_secs(2))
            .map_err(|_| "sticky click-through main-thread dispatch timed out".to_string())?
    }

    pub fn remove(label: &str) {
        TRACKING.with(|state| {
            let mut state = state.borrow_mut();
            state.click_through.remove(label);
            state.cached_regions.remove(label);
            if let Some(old_normal) = state.normal.remove(label) {
                old_normal.detach();
            }
            state.passthrough.remove(label);
            state.teardown_monitors_if_unused();
        });
    }
}

#[cfg(target_os = "windows")]
mod windows {
    use super::*;
    use std::cell::RefCell;
    use std::collections::{HashMap, HashSet};
    use tauri::AppHandle;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::{
        CombineRgn, CreateRectRgn, CreateRoundRectRgn, DeleteObject, SetWindowRgn, RGN_OR,
    };
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetAncestor, GetCursorPos, GetWindowRect, GetWindowThreadProcessId, IsChild, IsWindow,
        IsWindowVisible, KillTimer, SetTimer, WindowFromPoint, GA_ROOT, GWL_EXSTYLE, GWL_STYLE,
        STYLESTRUCT, WM_NCACTIVATE, WM_NCDESTROY, WM_NCPAINT, WM_SETCURSOR, WM_SHOWWINDOW,
        WM_STYLECHANGING, WM_TIMER,
    };

    use crate::db::StickyHoverPayload;
    use crate::platform::{
        point_in_windows_rect, WindowsHoverPollState, WINDOWS_HOVER_FAST_POLL_MS,
    };
    use crate::window::pet_input::{strip_borderless_popup_ex_style, strip_borderless_popup_style};

    const HOVER_SUBCLASS_ID: usize = 2;
    const HOVER_POLL_TIMER_ID: usize = 0x5A4D;

    struct HoverEntry {
        label: String,
        app: AppHandle,
        hovered: bool,
        click_through: bool,
        timer_interval_ms: u32,
        poll_state: WindowsHoverPollState,
        cached_regions: Vec<Region>,
        has_custom_region: bool,
    }

    thread_local! {
        static STICKY_HOVERS: RefCell<HashMap<isize, HoverEntry>> = RefCell::new(HashMap::new());
        static CLICK_THROUGH_LABELS: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
    }

    unsafe fn set_sticky_timer_interval(hwnd: HWND, entry: &mut HoverEntry, target_ms: u32) {
        if entry.timer_interval_ms == target_ms {
            return;
        }
        if target_ms == 0 {
            let _ = KillTimer(hwnd, HOVER_POLL_TIMER_ID);
            entry.timer_interval_ms = 0;
        } else if SetTimer(hwnd, HOVER_POLL_TIMER_ID, target_ms, None) != 0 {
            entry.timer_interval_ms = target_ms;
        }
    }

    unsafe fn is_cursor_over_root_at(hwnd: HWND, pt: POINT) -> bool {
        if IsWindowVisible(hwnd) == 0 {
            return false;
        }
        let hit = WindowFromPoint(pt);
        if hit.is_null() {
            return false;
        }
        hit == hwnd || GetAncestor(hit, GA_ROOT) == hwnd || IsChild(hwnd, hit) != 0
    }

    unsafe fn evaluate_sticky_hover(hwnd: HWND, force_probe: bool) {
        let key = hwnd as isize;
        let visible = IsWindowVisible(hwnd) != 0;
        if !visible {
            let emit_leave = STICKY_HOVERS.with(|map| {
                let mut map = map.borrow_mut();
                let entry = map.get_mut(&key)?;
                set_sticky_timer_interval(hwnd, entry, 0);
                entry.poll_state.reset(Instant::now());
                if entry.hovered {
                    entry.hovered = false;
                    return Some((entry.app.clone(), entry.label.clone()));
                }
                None
            });
            if let Some((app, label)) = emit_leave {
                let _ = app.emit_to(
                    &label,
                    EVENT_STICKY_HOVER,
                    StickyHoverPayload {
                        label: label.clone(),
                        hovered: false,
                    },
                );
            }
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
        let (cur_rect, cursor_in_rect) = if GetWindowRect(hwnd, &mut rect) != 0 {
            let r = (rect.left, rect.top, rect.right, rect.bottom);
            (Some(r), point_in_windows_rect(cur_pt, r))
        } else {
            (None, true)
        };

        let emit = STICKY_HOVERS.with(|map| {
            let mut map = map.borrow_mut();
            let entry = map.get_mut(&key)?;
            if entry.click_through {
                set_sticky_timer_interval(hwnd, entry, 0);
                return None;
            }
            let decision = entry.poll_state.evaluate(
                now,
                cur_pt,
                cur_rect,
                cursor_in_rect,
                entry.hovered,
                force_probe,
            );
            set_sticky_timer_interval(hwnd, entry, decision.target_interval_ms);
            if !decision.should_probe {
                return None;
            }

            let over = if cur_rect.is_some() && !cursor_in_rect {
                false
            } else {
                is_cursor_over_root_at(hwnd, pt)
            };
            if over != entry.hovered {
                entry.hovered = over;
                return Some((entry.app.clone(), entry.label.clone(), over));
            }
            None
        });

        if let Some((app, label, hovered)) = emit {
            let _ = app.emit_to(
                &label,
                EVENT_STICKY_HOVER,
                StickyHoverPayload {
                    label: label.clone(),
                    hovered,
                },
            );
        }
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
            WM_NCPAINT => {
                let has_custom_region = STICKY_HOVERS.with(|map| {
                    map.borrow()
                        .get(&key)
                        .map(|entry| entry.has_custom_region)
                        .unwrap_or(false)
                });
                if has_custom_region {
                    return 0;
                }
            }
            WM_NCACTIVATE => {
                let has_custom_region = STICKY_HOVERS.with(|map| {
                    map.borrow()
                        .get(&key)
                        .map(|entry| entry.has_custom_region)
                        .unwrap_or(false)
                });
                if has_custom_region {
                    return 1;
                }
            }
            WM_STYLECHANGING => {
                let has_custom_region = STICKY_HOVERS.with(|map| {
                    map.borrow()
                        .get(&key)
                        .map(|entry| entry.has_custom_region)
                        .unwrap_or(false)
                });
                if has_custom_region && lp != 0 {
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
                let emit_leave = STICKY_HOVERS.with(|map| {
                    let mut map = map.borrow_mut();
                    let entry = map.get_mut(&key)?;
                    entry.poll_state.reset(Instant::now());
                    if shown && !entry.click_through {
                        set_sticky_timer_interval(hwnd, entry, WINDOWS_HOVER_FAST_POLL_MS);
                        None
                    } else {
                        set_sticky_timer_interval(hwnd, entry, 0);
                        if entry.hovered {
                            entry.hovered = false;
                            Some((entry.app.clone(), entry.label.clone()))
                        } else {
                            None
                        }
                    }
                });
                if let Some((app, label)) = emit_leave {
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
            WM_SETCURSOR => {
                evaluate_sticky_hover(hwnd, true);
            }
            WM_TIMER if wp == HOVER_POLL_TIMER_ID => {
                evaluate_sticky_hover(hwnd, false);
            }
            WM_NCDESTROY => {
                crate::platform::windows::clear_sticky_click_through_state(hwnd);
                STICKY_HOVERS.with(|map| {
                    if let Some(entry) = map.borrow_mut().remove(&key) {
                        CLICK_THROUGH_LABELS.with(|set| {
                            set.borrow_mut().remove(&entry.label);
                        });
                        if entry.timer_interval_ms != 0 {
                            let _ = KillTimer(hwnd, HOVER_POLL_TIMER_ID);
                        }
                    }
                });
                let _ = RemoveWindowSubclass(hwnd, Some(on_sticky_message), id);
            }
            _ => {}
        }
        DefSubclassProc(hwnd, msg, wp, lp)
    }

    fn ensure_hover_tracking(window: &WebviewWindow, hwnd: HWND, regions: &[Region]) {
        let key = hwnd as isize;
        let label = window.label().to_owned();
        let is_ct = CLICK_THROUGH_LABELS.with(|set| set.borrow().contains(&label));
        let already_installed = STICKY_HOVERS.with(|map| {
            let mut map = map.borrow_mut();
            if let Some(entry) = map.get_mut(&key) {
                entry.cached_regions = regions.to_vec();
                entry.click_through = is_ct;
                entry.poll_state.reset(Instant::now());
                if is_ct {
                    unsafe {
                        set_sticky_timer_interval(hwnd, entry, 0);
                    }
                } else if unsafe { IsWindowVisible(hwnd) } != 0 && entry.timer_interval_ms == 0 {
                    unsafe {
                        set_sticky_timer_interval(hwnd, entry, WINDOWS_HOVER_FAST_POLL_MS);
                    }
                }
                true
            } else {
                false
            }
        });
        if already_installed {
            return;
        }
        let app = window.app_handle().clone();
        // SAFETY: synchronous `set_sticky_regions` runs on the owner UI thread; subclass forwards
        // every message and cleans itself up on `WM_NCDESTROY`.
        if unsafe { SetWindowSubclass(hwnd, Some(on_sticky_message), HOVER_SUBCLASS_ID, 0) } != 0 {
            let initial_interval = if !is_ct
                && unsafe { IsWindowVisible(hwnd) } != 0
                && unsafe { SetTimer(hwnd, HOVER_POLL_TIMER_ID, WINDOWS_HOVER_FAST_POLL_MS, None) }
                    != 0
            {
                WINDOWS_HOVER_FAST_POLL_MS
            } else {
                0
            };
            STICKY_HOVERS.with(|map| {
                map.borrow_mut().insert(
                    key,
                    HoverEntry {
                        label,
                        app,
                        hovered: false,
                        click_through: is_ct,
                        timer_interval_ms: initial_interval,
                        poll_state: WindowsHoverPollState::new(Instant::now()),
                        cached_regions: regions.to_vec(),
                        has_custom_region: false,
                    },
                );
            });
        }
    }

    fn apply_custom_window_region(
        hwnd: HWND,
        regions: &[Region],
        scale: f64,
    ) -> Result<(), String> {
        let key = hwnd as isize;
        // SAFETY: the OS takes ownership of the combined HRGN only on success.
        // All intermediate and failed regions are freed here.
        unsafe {
            // Compose stickies are non-resizable and use SetWindowRgn: strip WS_CAPTION /
            // WS_SYSMENU / WS_THICKFRAME / edge bits and enforce WS_POPUP first so Windows DWM
            // never falls back to the legacy Win7 Basic blue titlebar.
            crate::platform::windows::enforce_borderless_popup_frame(hwnd);

            let shape = CreateRectRgn(0, 0, 0, 0);
            if shape.is_null() {
                return Err("failed to allocate sticky region".into());
            }
            for r in regions {
                let (left, top, right, bottom, diameter) =
                    compute_win32_round_rect_bounds(r, scale);
                let part = CreateRoundRectRgn(left, top, right, bottom, diameter, diameter);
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
            let prev_has_custom_region = STICKY_HOVERS.with(|map| {
                let mut map = map.borrow_mut();
                if let Some(entry) = map.get_mut(&key) {
                    let prev = entry.has_custom_region;
                    entry.has_custom_region = true;
                    prev
                } else {
                    false
                }
            });
            if SetWindowRgn(hwnd, shape, 1) == 0 {
                DeleteObject(shape);
                STICKY_HOVERS.with(|map| {
                    if let Some(entry) = map.borrow_mut().get_mut(&key) {
                        entry.has_custom_region = prev_has_custom_region;
                    }
                });
                return Err("failed to apply sticky surfaces".into());
            }
        }
        Ok(())
    }

    fn apply_window_region(
        window: &WebviewWindow,
        hwnd: HWND,
        regions: &[Region],
    ) -> Result<(), String> {
        let scale = window.scale_factor().map_err(|e| e.to_string())?.max(0.5);
        let size = window
            .outer_size()
            .or_else(|_| window.inner_size())
            .map_err(|e| e.to_string())?;
        let frame_w = size.width as f64 / scale;
        let frame_h = size.height as f64 / scale;

        let key = hwnd as isize;
        if !regions_need_passthrough(regions, frame_w, frame_h) {
            // Normal rectangular resizable sticky card: NEVER touch SetWindowRgn unless a custom
            // region was previously applied to this HWND.
            let had_custom_region = STICKY_HOVERS.with(|map| {
                map.borrow()
                    .get(&key)
                    .map(|entry| entry.has_custom_region)
                    .unwrap_or(false)
            });
            if had_custom_region {
                unsafe {
                    if SetWindowRgn(hwnd, std::ptr::null_mut(), 1) != 0 {
                        STICKY_HOVERS.with(|map| {
                            if let Some(entry) = map.borrow_mut().get_mut(&key) {
                                entry.has_custom_region = false;
                            }
                        });
                        crate::platform::windows::ensure_transparent_dwm_background(hwnd);
                    }
                }
            }
            return Ok(());
        }

        apply_custom_window_region(hwnd, regions, scale)
    }

    pub fn apply(window: &WebviewWindow, regions: &[Region]) -> Result<(), String> {
        let raw_hwnd = window.hwnd().map_err(|e| e.to_string())?;
        let hwnd = raw_hwnd.0 as HWND;
        ensure_hover_tracking(window, hwnd, regions);
        apply_window_region(window, hwnd, regions)
    }

    pub fn reapply_for_scale_change(window: &WebviewWindow, scale_factor: f64) {
        let Ok(raw_hwnd) = window.hwnd() else {
            return;
        };
        let hwnd = raw_hwnd.0 as HWND;
        if hwnd.is_null() {
            return;
        }
        // Only re-apply `SetWindowRgn` when this sticky ALREADY uses a custom region (e.g.
        // compose capsule). Never re-classify normal resizable cards against potentially stale
        // `outer_size()` during `WM_DPICHANGED`, which would strip `WS_THICKFRAME`.
        let cached = STICKY_HOVERS.with(|map| {
            map.borrow()
                .get(&(hwnd as isize))
                .filter(|entry| {
                    should_reapply_custom_region_on_scale_change(
                        entry.has_custom_region,
                        &entry.cached_regions,
                    )
                })
                .map(|entry| entry.cached_regions.clone())
        });
        if let Some(regions) = cached {
            let scale =
                resolve_scale_change_factor(scale_factor, window.scale_factor().unwrap_or(1.0));
            let _ = apply_custom_window_region(hwnd, &regions, scale);
        }
    }

    fn set_click_through_on_ui_thread(
        window: &WebviewWindow,
        hwnd: HWND,
        enabled: bool,
        always_on_top: bool,
    ) -> Result<(), String> {
        let key = hwnd as isize;
        let label = window.label().to_owned();
        if enabled {
            let emit_leave = STICKY_HOVERS.with(|map| {
                let mut map = map.borrow_mut();
                let entry = map.get_mut(&key)?;
                entry.click_through = true;
                unsafe {
                    set_sticky_timer_interval(hwnd, entry, 0);
                }
                entry.poll_state.reset(Instant::now());
                if entry.hovered {
                    entry.hovered = false;
                    Some((entry.app.clone(), entry.label.clone()))
                } else {
                    None
                }
            });
            CLICK_THROUGH_LABELS.with(|set| {
                set.borrow_mut().insert(label.clone());
            });
            if let Err(err) =
                crate::platform::windows::set_sticky_window_click_through(window, true, true)
            {
                CLICK_THROUGH_LABELS.with(|set| {
                    set.borrow_mut().remove(&label);
                });
                STICKY_HOVERS.with(|map| {
                    if let Some(entry) = map.borrow_mut().get_mut(&key) {
                        entry.click_through = false;
                        if unsafe { IsWindowVisible(hwnd) } != 0 {
                            unsafe {
                                set_sticky_timer_interval(hwnd, entry, WINDOWS_HOVER_FAST_POLL_MS);
                            }
                        }
                    }
                });
                return Err(err);
            }
            if let Some((app, lbl)) = emit_leave {
                let _ = app.emit_to(
                    &lbl,
                    EVENT_STICKY_HOVER,
                    StickyHoverPayload {
                        label: lbl.clone(),
                        hovered: false,
                    },
                );
            }
            return Ok(());
        }

        crate::platform::windows::set_sticky_window_click_through(window, false, always_on_top)?;
        CLICK_THROUGH_LABELS.with(|set| {
            set.borrow_mut().remove(&label);
        });
        let cached_regions = STICKY_HOVERS.with(|map| {
            let mut map = map.borrow_mut();
            let entry = map.get_mut(&key)?;
            entry.click_through = false;
            entry.poll_state.reset(Instant::now());
            if unsafe { IsWindowVisible(hwnd) } != 0 {
                unsafe {
                    set_sticky_timer_interval(hwnd, entry, WINDOWS_HOVER_FAST_POLL_MS);
                }
            }
            Some(entry.cached_regions.clone())
        });
        if let Some(regions) = cached_regions {
            if !regions.is_empty() {
                let _ = apply_window_region(window, hwnd, &regions);
            }
        }
        Ok(())
    }

    pub fn set_click_through(
        window: &WebviewWindow,
        enabled: bool,
        always_on_top: bool,
    ) -> Result<(), String> {
        let raw_hwnd = window.hwnd().map_err(|e| e.to_string())?;
        let hwnd = raw_hwnd.0 as HWND;
        if hwnd.is_null() || unsafe { IsWindow(hwnd) } == 0 {
            return Err("sticky HWND is null or invalid".into());
        }
        let owner_tid = unsafe { GetWindowThreadProcessId(hwnd, std::ptr::null_mut()) };
        let current_tid = unsafe { GetCurrentThreadId() };
        if owner_tid != 0 && owner_tid == current_tid {
            return set_click_through_on_ui_thread(window, hwnd, enabled, always_on_top);
        }
        let win_clone = window.clone();
        let hwnd_raw = hwnd as isize;
        let (tx, rx) = std::sync::mpsc::sync_channel::<Result<(), String>>(1);
        window
            .run_on_main_thread(move || {
                let h = hwnd_raw as HWND;
                let res = if !h.is_null() && unsafe { IsWindow(h) } != 0 {
                    set_click_through_on_ui_thread(&win_clone, h, enabled, always_on_top)
                } else {
                    Err("sticky HWND disappeared".into())
                };
                let _ = tx.send(res);
            })
            .map_err(|e| format!("failed to dispatch sticky click-through to UI thread: {e}"))?;
        rx.recv_timeout(Duration::from_secs(2))
            .map_err(|_| "sticky click-through UI-thread dispatch timed out".to_string())?
    }

    pub fn remove(label: &str) {
        CLICK_THROUGH_LABELS.with(|set| {
            set.borrow_mut().remove(label);
        });
        STICKY_HOVERS.with(|map| {
            map.borrow_mut().retain(|&raw_hwnd, entry| {
                if entry.label == label {
                    crate::platform::windows::clear_sticky_click_through_state(raw_hwnd as HWND);
                    if entry.timer_interval_ms != 0 {
                        // SAFETY: `raw_hwnd` was registered by this thread's subclass and may
                        // still own the poll timer if `remove()` runs before `WM_NCDESTROY`.
                        unsafe {
                            let _ = KillTimer(raw_hwnd as HWND, HOVER_POLL_TIMER_ID);
                        }
                    }
                    false
                } else {
                    true
                }
            });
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

    #[test]
    fn passthrough_detection_separates_normal_cards_from_compose_capsules() {
        let normal_card = vec![Region {
            x: 0.0,
            y: 0.0,
            width: 280.0,
            height: 300.0,
            radius: 14.0,
        }];
        assert!(!regions_need_passthrough(&normal_card, 280.0, 300.0));

        // Compose capsule leaves 48px+ top transparent perch padding -> needs passthrough
        let compose = vec![
            Region {
                x: 15.0,
                y: 79.0,
                width: 306.0,
                height: 36.0,
                radius: 10.0,
            },
            Region {
                x: 190.0,
                y: 42.0,
                width: 40.0,
                height: 37.0,
                radius: 0.0,
            },
        ];
        assert!(regions_need_passthrough(&compose, 336.0, 128.0));
    }

    #[test]
    fn win32_round_rect_bounds_add_one_to_right_and_bottom_across_dpi_scales() {
        let capsule = Region {
            x: 15.0,
            y: 79.0,
            width: 306.0,
            height: 36.0,
            radius: 10.0,
        };
        assert_eq!(
            compute_win32_round_rect_bounds(&capsule, 1.0),
            (15, 79, 322, 116, 20)
        );
        assert_eq!(
            compute_win32_round_rect_bounds(&capsule, 1.5),
            (23, 119, 483, 174, 30)
        );
        assert_eq!(
            compute_win32_round_rect_bounds(&capsule, 2.0),
            (30, 158, 643, 231, 40)
        );
    }

    #[test]
    fn scale_change_reapply_only_runs_for_existing_custom_regions_and_uses_event_scale() {
        let normal_card = vec![Region {
            x: 0.0,
            y: 0.0,
            width: 280.0,
            height: 300.0,
            radius: 14.0,
        }];
        // Normal resizable card (`has_custom_region == false`) MUST NOT re-apply SetWindowRgn
        assert!(!should_reapply_custom_region_on_scale_change(
            false,
            &normal_card
        ));
        assert!(!should_reapply_custom_region_on_scale_change(true, &[]));
        // Custom-region compose sticky (`has_custom_region == true`) re-applies cleanly
        assert!(should_reapply_custom_region_on_scale_change(
            true,
            &normal_card
        ));

        // Event scale factor wins over stale window fallback; invalid values fall back safely
        assert_eq!(resolve_scale_change_factor(1.5, 1.0), 1.5);
        assert_eq!(resolve_scale_change_factor(0.25, 2.0), 0.5);
        assert_eq!(resolve_scale_change_factor(0.0, 1.25), 1.25);
        assert_eq!(resolve_scale_change_factor(f64::NAN, 0.0), 1.0);
    }

    #[test]
    fn passthrough_move_throttle_and_occlusion_recheck_gating_work() {
        let t0 = Instant::now();
        // First move never skipped
        assert!(!should_skip_passthrough_move(
            t0,
            None,
            (100.0, 100.0),
            None,
            false
        ));
        // Too soon (< 120ms) outside any active surface -> skipped even if moved far
        assert!(should_skip_passthrough_move(
            t0 + Duration::from_millis(60),
            Some(t0),
            (150.0, 100.0),
            Some((100.0, 100.0)),
            false
        ));
        // Past 120ms but moved < 6.0pt outside any active surface -> skipped
        assert!(should_skip_passthrough_move(
            t0 + Duration::from_millis(140),
            Some(t0),
            (104.0, 101.0),
            Some((100.0, 100.0)),
            false
        ));
        // Past 120ms and moved >= 6.0pt -> allowed
        assert!(!should_skip_passthrough_move(
            t0 + Duration::from_millis(120),
            Some(t0),
            (108.0, 100.0),
            Some((100.0, 100.0)),
            false
        ));

        // Bypass active when cursor is near/inside a passthrough window frame or surface is
        // hovered/ignoring: NEVER drops the final cursor-rest or rapid flick-out event!
        assert!(!should_skip_passthrough_move(
            t0 + Duration::from_millis(5),
            Some(t0),
            (100.5, 100.5),
            Some((100.0, 100.0)),
            true
        ));
        assert!(point_in_expanded_frame((200.0, 150.0), (100.0, 100.0, 336.0, 128.0), 0.0));
        assert!(!point_in_expanded_frame((99.9, 150.0), (100.0, 100.0, 336.0, 128.0), 0.0));
        assert!(!point_in_expanded_frame((436.0, 150.0), (100.0, 100.0, 336.0, 128.0), 0.0));
        assert!(point_in_expanded_frame(
            (80.0, 150.0),
            (100.0, 100.0, 336.0, 128.0),
            PASSTHROUGH_NEAR_MARGIN_PX
        ));
        assert!(!point_in_expanded_frame(
            (50.0, 150.0),
            (100.0, 100.0, 336.0, 128.0),
            PASSTHROUGH_NEAR_MARGIN_PX
        ));

        // Occlusion RPC runs immediately on entering hit surface (!was_in_hit_surface),
        // throttles < 250ms while staying inside the hit surface even when occluded (hovered=false),
        // re-runs at >= 250ms, and runs immediately on mouse-up (force_recheck) or after
        // ignoresMouseEvents transitions (last_check=None).
        assert!(should_query_occlusion(t0, false, None, false));
        assert!(should_query_occlusion(t0, false, Some(t0), false));
        // Staying inside hit surface (whether hovered or occluded): throttled < 250ms
        assert!(!should_query_occlusion(
            t0 + Duration::from_millis(16),
            true,
            Some(t0),
            false
        ));
        assert!(!should_query_occlusion(
            t0 + Duration::from_millis(249),
            true,
            Some(t0),
            false
        ));
        // At >= 250ms -> allowed
        assert!(should_query_occlusion(
            t0 + Duration::from_millis(250),
            true,
            Some(t0),
            false
        ));
        // Leaving and re-entering boundary immediately queries even < 250ms
        assert!(should_query_occlusion(
            t0 + Duration::from_millis(20),
            false,
            None,
            false
        ));
        // Explicit recheck (e.g. MouseUp) or post-ignoresMouseEvents flip (last_check=None)
        assert!(should_query_occlusion(
            t0 + Duration::from_millis(10),
            true,
            Some(t0),
            true
        ));
        assert!(should_query_occlusion(
            t0 + Duration::from_millis(10),
            true,
            None,
            false
        ));
    }
}
