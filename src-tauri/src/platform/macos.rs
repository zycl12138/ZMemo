use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{class, define_class, msg_send, AnyThread, DefinedClass, MainThreadOnly};
use objc2_app_kit::{
    NSAnimationContext, NSApplicationActivationPolicy, NSEvent, NSFloatingWindowLevel,
    NSHapticFeedbackManager, NSHapticFeedbackPattern, NSHapticFeedbackPerformanceTime,
    NSHapticFeedbackPerformer, NSNormalWindowLevel, NSRunningApplication, NSScreen,
    NSStatusWindowLevel, NSTrackingArea, NSTrackingAreaOptions, NSWindow,
    NSWindowCollectionBehavior, NSWorkspace, NSWorkspaceActiveSpaceDidChangeNotification,
    NSWorkspaceDidActivateApplicationNotification,
};
use objc2_core_foundation::{
    CFBoolean, CFDictionary, CFGetTypeID, CFNumber, CFNumberType, CFString, CFType, CGRect,
    ConcreteType,
};
use objc2_core_graphics::{
    kCGNullWindowID, kCGWindowAlpha, kCGWindowBounds, kCGWindowIsOnscreen, kCGWindowLayer,
    kCGWindowMemoryUsage, kCGWindowNumber, kCGWindowOwnerName, kCGWindowOwnerPID, CGDisplayBounds,
    CGMainDisplayID, CGRectMakeWithDictionaryRepresentation, CGSessionCopyCurrentDictionary,
    CGWindowListCopyWindowInfo, CGWindowListOption,
};
use objc2_foundation::{
    MainThreadMarker, NSNotification, NSNotificationCenter, NSObject, NSPoint, NSRect, NSSize,
};
use objc2_quartz_core::{kCAMediaTimingFunctionEaseOut, CAMediaTimingFunction};
use tauri::{AppHandle, Emitter, WebviewWindow};
use window_vibrancy::{apply_vibrancy, clear_vibrancy, NSVisualEffectMaterial, NSVisualEffectState};

use crate::db::NativeHoverPayload;
use crate::platform::{
    compute_cpu_ticks_delta_pct, is_ignored_macos_window_process,
    rect_covers_any_monitor_fullscreen, ExternalWindowRect, SystemMetricsSnapshot,
};
use crate::window::geometry::MonitorRect;

const EVENT_NATIVE_HOVER: &str = "zmemo://native-hover";
const HOVER_MOVE_THROTTLE: Duration = Duration::from_millis(16);
const HOVER_MOVE_MIN_DELTA: f64 = 1.5;
const PID_IGNORED_CACHE_TTL: Duration = Duration::from_secs(60);
const PID_IGNORED_CACHE_MAX_ENTRIES: usize = 256;

/// Event-driven fullscreen cache invalidated by `NSWorkspaceDidActivateApplicationNotification`,
/// `NSWorkspaceActiveSpaceDidChangeNotification`, `NSApplicationDidChangeScreenParametersNotification`,
/// or a frontmost application PID change. Guarantees O(1) zero-scan reads while staying in one app/Space.
static FULLSCREEN_CHECK_DIRTY: AtomicBool = AtomicBool::new(true);
static LAST_FULLSCREEN_RESULT: AtomicBool = AtomicBool::new(false);
static LAST_FRONTMOST_PID: AtomicI32 = AtomicI32::new(-1);
static LAST_FULLSCREEN_SCAN_MS: AtomicU64 = AtomicU64::new(0);

fn monotonic_ms() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    let origin = *START.get_or_init(Instant::now);
    (origin.elapsed().as_millis().min(u64::MAX as u128) as u64).max(1)
}

pub fn invalidate_fullscreen_cache() {
    FULLSCREEN_CHECK_DIRTY.store(true, Ordering::Release);
}

#[allow(clippy::too_many_arguments)]
fn resolve_fullscreen_cached_with<F>(
    dirty: &AtomicBool,
    cached_result: &AtomicBool,
    cached_pid: &AtomicI32,
    last_scan_ms: &AtomicU64,
    now_ms: u64,
    max_age: Option<Duration>,
    current_frontmost_pid: i32,
    compute: F,
) -> bool
where
    F: FnOnce() -> bool,
{
    let prev_pid = cached_pid.swap(current_frontmost_pid, Ordering::AcqRel);
    let pid_changed = prev_pid != current_frontmost_pid;
    let was_dirty = dirty.swap(false, Ordering::AcqRel);
    let prev_scan = last_scan_ms.load(Ordering::Acquire);
    let expired = match max_age {
        Some(limit) if limit.is_zero() => true,
        Some(limit) => {
            prev_scan == 0
                || now_ms.saturating_sub(prev_scan)
                    >= (limit.as_millis().min(u64::MAX as u128) as u64)
        }
        None => prev_scan == 0,
    };
    if was_dirty || pid_changed || expired {
        let fresh = compute();
        cached_result.store(fresh, Ordering::Release);
        last_scan_ms.store(now_ms.max(1), Ordering::Release);
        fresh
    } else {
        cached_result.load(Ordering::Acquire)
    }
}

fn pid_ignored_cache() -> &'static Mutex<HashMap<i32, (bool, Instant)>> {
    static CACHE: OnceLock<Mutex<HashMap<i32, (bool, Instant)>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn lookup_or_insert_pid_ignored<F>(
    cache: &mut HashMap<i32, (bool, Instant)>,
    pid: i32,
    now: Instant,
    compute: F,
) -> bool
where
    F: FnOnce() -> bool,
{
    if let Some(&(ignored, cached_at)) = cache.get(&pid) {
        if now.saturating_duration_since(cached_at) < PID_IGNORED_CACHE_TTL {
            return ignored;
        }
    }
    let ignored = compute();
    if cache.len() >= PID_IGNORED_CACHE_MAX_ENTRIES {
        cache.retain(|_, (_, ts)| now.saturating_duration_since(*ts) < PID_IGNORED_CACHE_TTL);
        if cache.len() >= PID_IGNORED_CACHE_MAX_ENTRIES {
            if let Some(&oldest_pid) = cache
                .iter()
                .min_by_key(|(_, (_, ts))| *ts)
                .map(|(k, _)| k)
            {
                cache.remove(&oldest_pid);
            }
        }
    }
    cache.insert(pid, (ignored, now));
    ignored
}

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

/// Primary screen height in logical points (defines AppKit bottom-left <-> top-left Y flip axis).
/// Safe to call from any thread.
fn primary_screen_height_logical(mtm: Option<MainThreadMarker>) -> f64 {
    if let Some(mtm) = mtm {
        let screens = NSScreen::screens(mtm);
        if let Some(primary) = screens.firstObject() {
            let h = primary.frame().size.height;
            if h > 0.0 {
                return h;
            }
        }
    }
    let bounds = CGDisplayBounds(CGMainDisplayID());
    if bounds.size.height > 0.0 {
        bounds.size.height
    } else {
        1080.0
    }
}

/// Convert top-left logical `(x, y, width, height)` to AppKit bottom-left `NSRect`.
pub(crate) fn top_left_to_appkit_rect(
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    primary_screen_height: f64,
) -> NSRect {
    NSRect::new(
        NSPoint::new(x, primary_screen_height - y - height),
        NSSize::new(width.max(1.0), height.max(1.0)),
    )
}

/// Convert AppKit bottom-left `NSRect` to top-left logical `(x, y, width, height)`.
pub(crate) fn appkit_rect_to_top_left(
    rect: NSRect,
    primary_screen_height: f64,
) -> (f64, f64, f64, f64) {
    (
        rect.origin.x,
        primary_screen_height - rect.origin.y - rect.size.height,
        rect.size.width,
        rect.size.height,
    )
}

/// Atomically move and resize an `NSWindow` in unified logical top-left coordinates.
/// Eliminates mixed-DPI double-jump and flicker; optionally eases smoothly over `animate_secs`.
pub fn set_window_frame_logical(
    window: &WebviewWindow,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    animate_secs: Option<f64>,
) -> Result<(), String> {
    if let Some(mtm) = MainThreadMarker::new() {
        set_window_frame_logical_on_main(window, mtm, x, y, width, height, animate_secs);
        return Ok(());
    }
    let win = window.clone();
    window
        .run_on_main_thread(move || {
            if let Some(mtm) = MainThreadMarker::new() {
                set_window_frame_logical_on_main(&win, mtm, x, y, width, height, animate_secs);
            }
        })
        .map_err(|e| format!("failed to dispatch atomic frame update on main thread: {e}"))
}

fn set_window_frame_logical_on_main(
    window: &WebviewWindow,
    mtm: MainThreadMarker,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    animate_secs: Option<f64>,
) {
    let Ok(raw_ptr) = window.ns_window() else {
        return;
    };
    if raw_ptr.is_null() {
        return;
    }

    let primary_h = primary_screen_height_logical(Some(mtm));
    let ns_rect = top_left_to_appkit_rect(x, y, width, height, primary_h);

    // SAFETY: `raw_ptr` is a valid, live `NSWindow *` managed by Tauri/tao, and `mtm`
    // proves we are executing on the macOS main thread.
    unsafe {
        let ns_window = &*(raw_ptr as *const NSWindow);
        if let Some(secs) = animate_secs.filter(|s| *s > 0.001) {
            NSAnimationContext::beginGrouping();
            let context = NSAnimationContext::currentContext();
            context.setDuration(secs);
            let timing = CAMediaTimingFunction::functionWithName(kCAMediaTimingFunctionEaseOut);
            context.setTimingFunction(Some(&timing));
            let animator: *mut AnyObject = msg_send![ns_window, animator];
            if !animator.is_null() {
                let _: () = msg_send![animator, setFrame: ns_rect, display: true];
            } else {
                ns_window.setFrame_display_animate(ns_rect, true, true);
            }
            NSAnimationContext::endGrouping();
        } else {
            let cur_size = ns_window.frame().size;
            if (cur_size.width - ns_rect.size.width).abs() < 0.5
                && (cur_size.height - ns_rect.size.height).abs() < 0.5
            {
                // Fast-path pure translation avoids redundant full-window redraws during 60fps pet motion.
                ns_window.setFrameOrigin(ns_rect.origin);
            } else {
                ns_window.setFrame_display_animate(ns_rect, true, false);
            }
        }
    }
}

/// Read exact `NSWindow::frame()` directly on the main thread in top-left logical coordinates,
/// avoiding stale `scale_factor` division across mixed-DPI displays.
pub fn read_window_frame_logical(window: &WebviewWindow) -> Option<(f64, f64, f64, f64)> {
    if let Some(mtm) = MainThreadMarker::new() {
        return read_window_frame_logical_on_main(window, mtm);
    }

    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    let win = window.clone();
    if window
        .run_on_main_thread(move || {
            let result = MainThreadMarker::new()
                .and_then(|mtm| read_window_frame_logical_on_main(&win, mtm));
            let _ = tx.send(result);
        })
        .is_err()
    {
        return None;
    }
    rx.recv_timeout(Duration::from_millis(250)).ok().flatten()
}

fn read_window_frame_logical_on_main(
    window: &WebviewWindow,
    mtm: MainThreadMarker,
) -> Option<(f64, f64, f64, f64)> {
    let raw_ptr = window.ns_window().ok()?;
    if raw_ptr.is_null() {
        return None;
    }
    let primary_h = primary_screen_height_logical(Some(mtm));
    // SAFETY: `raw_ptr` is a valid, live `NSWindow *` on the macOS main thread.
    let frame = unsafe {
        let ns_window = &*(raw_ptr as *const NSWindow);
        ns_window.frame()
    };
    Some(appkit_rect_to_top_left(frame, primary_h))
}

/// Read global OS cursor position in unified top-left logical points using public `NSEvent::mouseLocation()`.
/// Requires zero macOS privacy permissions and is safe from any thread.
pub fn get_cursor_logical_position() -> Option<(f64, f64)> {
    let primary_h = primary_screen_height_logical(MainThreadMarker::new());
    let loc = NSEvent::mouseLocation();
    if !loc.x.is_finite() || !loc.y.is_finite() {
        return None;
    }
    Some((loc.x, primary_h - loc.y))
}

/// Query whether the primary (left) mouse button is currently pressed using public `NSEvent::pressedMouseButtons()`.
/// Requires zero macOS privacy permissions.
pub fn is_primary_mouse_button_down() -> Option<bool> {
    Some((NSEvent::pressedMouseButtons() & 1) != 0)
}

/// Zero-permission macOS lock-screen check via public `CGSessionCopyCurrentDictionary`
/// inspecting `CGSSessionScreenIsLocked`.
pub fn is_screen_locked() -> bool {
    let Some(dict) = CGSessionCopyCurrentDictionary() else {
        return false;
    };
    let key = CFString::from_static_str("CGSSessionScreenIsLocked");
    // SAFETY: `dict` is a valid retained `CFDictionary` from CoreGraphics and `key` is a static `CFString`.
    unsafe { cf_dict_bool(&dict, &key).unwrap_or(false) }
}

/// Event-driven, zero-permission macOS fullscreen detection with optional max-age refresh.
/// - `max_age == None`: O(1) atomic cache hit while app/Space stay unchanged (0 window scans).
/// - `max_age == Some(Duration::ZERO)`: forces a fresh geometry scan (catches same-PID/same-Space
///   borderless fullscreen toggles).
/// - `max_age == Some(d)`: refreshes if dirty, frontmost PID changed, or `>= d` elapsed.
pub fn is_foreground_fullscreen_with_max_age(
    monitors: &[MonitorRect],
    max_age: Option<Duration>,
) -> bool {
    if monitors.is_empty() {
        return false;
    }
    let current_pid = NSWorkspace::sharedWorkspace()
        .frontmostApplication()
        .map(|app| app.processIdentifier())
        .unwrap_or(-1);
    resolve_fullscreen_cached_with(
        &FULLSCREEN_CHECK_DIRTY,
        &LAST_FULLSCREEN_RESULT,
        &LAST_FRONTMOST_PID,
        &LAST_FULLSCREEN_SCAN_MS,
        monotonic_ms(),
        max_age,
        current_pid,
        || scan_macos_foreground_fullscreen(monitors, current_pid),
    )
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct MacWindowCandidate {
    owner_pid: i32,
    layer: i64,
    alpha: f64,
    is_onscreen: bool,
    memory_usage: Option<i64>,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    is_ignored_owner: bool,
}

/// Evaluate whether the foreground application's topmost real layer-0 window covers any monitor
/// fullscreen. Windows MUST be ordered front-to-back (matching `CGWindowListCopyWindowInfo`).
///
/// Filtering strictly by `frontmost_pid` and stopping at its first substantial layer-0 window
/// prevents background apps and inactive secondary-display fullscreen windows from false-positiving.
fn evaluate_macos_foreground_fullscreen(
    frontmost_pid: i32,
    self_pid: i32,
    monitors: &[MonitorRect],
    windows_front_to_back: &[MacWindowCandidate],
) -> bool {
    if monitors.is_empty() || frontmost_pid <= 0 || frontmost_pid == self_pid {
        return false;
    }

    for win in windows_front_to_back {
        if win.layer != 0 || win.owner_pid != frontmost_pid {
            continue;
        }
        if win.alpha < 0.85 || !win.is_onscreen {
            continue;
        }
        if matches!(win.memory_usage, Some(mem) if mem <= 0) {
            continue;
        }
        if win.is_ignored_owner {
            return false;
        }
        if !win.x.is_finite()
            || !win.y.is_finite()
            || !win.width.is_finite()
            || !win.height.is_finite()
            || win.width < 180.0
            || win.height < 100.0
        {
            continue;
        }
        return rect_covers_any_monitor_fullscreen(
            win.x,
            win.y,
            win.width,
            win.height,
            monitors,
        );
    }

    false
}

fn scan_macos_foreground_fullscreen(monitors: &[MonitorRect], frontmost_pid: i32) -> bool {
    let self_pid = std::process::id() as i32;
    if monitors.is_empty() || frontmost_pid <= 0 || frontmost_pid == self_pid {
        return false;
    }

    crate::diagnostics::record_window_enum();
    let options =
        CGWindowListOption::OptionOnScreenOnly | CGWindowListOption::ExcludeDesktopElements;
    let Some(array) = CGWindowListCopyWindowInfo(options, kCGNullWindowID) else {
        return false;
    };

    let count = array.count();
    let now = Instant::now();
    let frontmost_pid_i64 = frontmost_pid as i64;
    let mut candidates = Vec::new();
    let mut frontmost_ignored: Option<bool> = None;

    for idx in 0..count {
        // SAFETY: `array` comes from `CGWindowListCopyWindowInfo`, containing `CFDictionary` entries
        // ordered front-to-back in Z-order.
        unsafe {
            let entry_ptr = array.value_at_index(idx);
            if entry_ptr.is_null() {
                continue;
            }
            let dict = &*(entry_ptr as *const CFDictionary);

            let Some(layer) = cf_dict_i64(dict, kCGWindowLayer) else {
                continue;
            };
            if layer != 0 {
                continue;
            }
            let Some(owner_pid) = cf_dict_i64(dict, kCGWindowOwnerPID) else {
                continue;
            };
            if owner_pid != frontmost_pid_i64 {
                continue;
            }
            let alpha = cf_dict_f64(dict, kCGWindowAlpha).unwrap_or(1.0);
            let is_onscreen = !matches!(cf_dict_bool(dict, kCGWindowIsOnscreen), Some(false));
            let memory_usage = cf_dict_i64(dict, kCGWindowMemoryUsage);

            let is_ignored_owner = *frontmost_ignored.get_or_insert_with(|| {
                let compute_ignored = || {
                    let owner_name = cf_dict_string(dict, kCGWindowOwnerName);
                    let running_app = NSRunningApplication::runningApplicationWithProcessIdentifier(
                        frontmost_pid,
                    );
                    let (bundle_id, is_regular) = match running_app {
                        Some(app) => {
                            let bid = app.bundleIdentifier().map(|s| s.to_string());
                            let regular =
                                app.activationPolicy() == NSApplicationActivationPolicy::Regular;
                            (bid, Some(regular))
                        }
                        None => (None, None),
                    };
                    is_ignored_macos_window_process(
                        bundle_id.as_deref(),
                        is_regular,
                        owner_name.as_deref(),
                    )
                };
                match pid_ignored_cache().lock() {
                    Ok(mut global_cache) => lookup_or_insert_pid_ignored(
                        &mut global_cache,
                        frontmost_pid,
                        now,
                        compute_ignored,
                    ),
                    Err(_) => compute_ignored(),
                }
            });
            if is_ignored_owner {
                return false;
            }

            let bounds_ptr = dict.value((kCGWindowBounds as *const CFString).cast());
            if bounds_ptr.is_null() {
                continue;
            }
            let bounds_dict = &*(bounds_ptr as *const CFDictionary);
            let mut rect = CGRect::ZERO;
            if !CGRectMakeWithDictionaryRepresentation(Some(bounds_dict), &mut rect) {
                continue;
            }

            candidates.push(MacWindowCandidate {
                owner_pid: frontmost_pid,
                layer,
                alpha,
                is_onscreen,
                memory_usage,
                x: rect.origin.x,
                y: rect.origin.y,
                width: rect.size.width,
                height: rect.size.height,
                is_ignored_owner,
            });
            // Stop collecting once we have the first substantial onscreen window of the foreground PID.
            if alpha >= 0.85
                && is_onscreen
                && !matches!(memory_usage, Some(mem) if mem <= 0)
                && rect.origin.x.is_finite()
                && rect.origin.y.is_finite()
                && rect.size.width.is_finite()
                && rect.size.height.is_finite()
                && rect.size.width >= 180.0
                && rect.size.height >= 100.0
            {
                break;
            }
        }
    }

    evaluate_macos_foreground_fullscreen(frontmost_pid, self_pid, monitors, &candidates)
}

const MACH_HOST_CPU_LOAD_INFO: i32 = 3;
const MACH_HOST_CPU_LOAD_INFO_COUNT: u32 = 4;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct HostCpuLoadInfoData {
    cpu_ticks: [u32; 4], // [USER, SYSTEM, IDLE, NICE]
}

fn cached_mach_host_port() -> u32 {
    extern "C" {
        fn mach_host_self() -> u32;
    }
    static HOST_PORT: OnceLock<u32> = OnceLock::new();
    // SAFETY: `mach_host_self()` returns the process's host send right; caching once avoids leaking extra refs.
    *HOST_PORT.get_or_init(|| unsafe { mach_host_self() })
}

fn prev_macos_cpu_ticks() -> &'static Mutex<Option<[u32; 4]>> {
    static PREV: OnceLock<Mutex<Option<[u32; 4]>>> = OnceLock::new();
    PREV.get_or_init(|| Mutex::new(None))
}

fn sample_macos_cpu_pct() -> Option<f32> {
    extern "C" {
        fn host_statistics(
            host_priv: u32,
            flavor: i32,
            host_info_out: *mut i32,
            host_info_out_cnt: *mut u32,
        ) -> i32;
    }
    let mut info = HostCpuLoadInfoData::default();
    let mut count = MACH_HOST_CPU_LOAD_INFO_COUNT;
    // SAFETY: `info` has exact layout `[u32; 4]` matching `HOST_CPU_LOAD_INFO_COUNT = 4`.
    let kr = unsafe {
        host_statistics(
            cached_mach_host_port(),
            MACH_HOST_CPU_LOAD_INFO,
            info.cpu_ticks.as_mut_ptr().cast::<i32>(),
            &mut count,
        )
    };
    if kr != 0 {
        return None;
    }
    let cur = info.cpu_ticks;
    let Ok(mut prev_guard) = prev_macos_cpu_ticks().lock() else {
        return None;
    };
    let pct = prev_guard.and_then(|prev| compute_cpu_ticks_delta_pct(prev, cur));
    *prev_guard = Some(cur);
    pct
}

struct CfOwned(*const c_void);

impl Drop for CfOwned {
    fn drop(&mut self) {
        #[link(name = "CoreFoundation", kind = "framework")]
        extern "C" {
            fn CFRelease(cf: *const c_void);
        }
        if !self.0.is_null() {
            // SAFETY: `self.0` was obtained via a CoreFoundation Copy/Create rule API.
            unsafe { CFRelease(self.0) };
        }
    }
}

fn sample_macos_battery() -> (Option<u8>, Option<bool>) {
    #[link(name = "IOKit", kind = "framework")]
    extern "C" {
        fn IOPSCopyPowerSourcesInfo() -> *const c_void;
        fn IOPSCopyPowerSourcesList(blob: *const c_void) -> *const c_void;
        fn IOPSGetPowerSourceDescription(
            blob: *const c_void,
            ps: *const c_void,
        ) -> *const c_void;
    }

    // SAFETY: `IOPSCopyPowerSourcesInfo` and `IOPSCopyPowerSourcesList` follow the CF Copy Rule
    // and are released via RAII `CfOwned`; `IOPSGetPowerSourceDescription` returns a borrowed ref.
    unsafe {
        let blob_ptr = IOPSCopyPowerSourcesInfo();
        if blob_ptr.is_null() {
            return (None, None);
        }
        let _blob_guard = CfOwned(blob_ptr);

        let list_ptr = IOPSCopyPowerSourcesList(blob_ptr);
        if list_ptr.is_null() {
            return (None, None);
        }
        let _list_guard = CfOwned(list_ptr);

        let array = &*(list_ptr as *const objc2_core_foundation::CFArray);
        let count = array.count();
        let type_key = CFString::from_static_str("Type");
        let cur_key = CFString::from_static_str("Current Capacity");
        let max_key = CFString::from_static_str("Max Capacity");
        let state_key = CFString::from_static_str("Power Source State");

        for idx in 0..count {
            let ps_ptr = array.value_at_index(idx);
            if ps_ptr.is_null() {
                continue;
            }
            let desc_ptr = IOPSGetPowerSourceDescription(blob_ptr, ps_ptr);
            if desc_ptr.is_null() {
                continue;
            }
            let desc = &*(desc_ptr as *const CFDictionary);
            let source_type = cf_dict_string(desc, &type_key);
            if source_type.as_deref() != Some("InternalBattery") {
                continue;
            }
            let battery_pct = match (cf_dict_i64(desc, &cur_key), cf_dict_i64(desc, &max_key)) {
                (Some(cur), Some(max)) if max > 0 => {
                    let pct = ((cur.clamp(0, max) * 100) / max).clamp(0, 100) as u8;
                    Some(pct)
                }
                _ => None,
            };
            let on_ac_power = match cf_dict_string(desc, &state_key).as_deref() {
                Some("AC Power") => Some(true),
                Some("Battery Power") => Some(false),
                _ => None,
            };
            return (battery_pct, on_ac_power);
        }
    }
    (None, None)
}

/// Pure-syscall macOS CPU utilization % (via Mach `host_statistics(HOST_CPU_LOAD_INFO)`) and
/// native IOKit battery/AC status. ZERO subprocess spawning, ZERO privacy permissions.
pub fn sample_system_metrics() -> SystemMetricsSnapshot {
    let cpu_load_pct = sample_macos_cpu_pct();
    let (battery_pct, on_ac_power) = sample_macos_battery();
    SystemMetricsSnapshot {
        cpu_load_pct,
        battery_pct,
        on_ac_power,
    }
}

/// Perform a subtle native trackpad alignment haptic pulse on the main thread.
pub fn trigger_alignment_haptic() {
    if MainThreadMarker::new().is_some() {
        let performer = NSHapticFeedbackManager::defaultPerformer();
        performer.performFeedbackPattern_performanceTime(
            NSHapticFeedbackPattern::Alignment,
            NSHapticFeedbackPerformanceTime::Now,
        );
    }
}

/// Discover all visible third-party top-level application windows using public CoreGraphics
/// `CGWindowListCopyWindowInfo` (`kCGWindowBounds` requires zero Screen Recording or Accessibility permissions).
pub fn list_visible_external_windows() -> Vec<ExternalWindowRect> {
    crate::diagnostics::record_window_enum();
    let options =
        CGWindowListOption::OptionOnScreenOnly | CGWindowListOption::ExcludeDesktopElements;
    let Some(array) = CGWindowListCopyWindowInfo(options, kCGNullWindowID) else {
        return Vec::new();
    };

    let self_pid = std::process::id() as i64;
    let count = array.count();
    let mut windows = Vec::new();
    let now = Instant::now();
    let mut local_pid_cache: HashMap<i32, bool> = HashMap::new();

    for idx in 0..count {
        // SAFETY: `array` came from `CGWindowListCopyWindowInfo`, whose elements are `CFDictionary`
        // entries containing standard `kCGWindow*` keys.
        unsafe {
            let entry_ptr = array.value_at_index(idx);
            if entry_ptr.is_null() {
                continue;
            }
            let dict = &*(entry_ptr as *const CFDictionary);

            let Some(layer) = cf_dict_i64(dict, kCGWindowLayer) else {
                continue;
            };
            if layer != 0 {
                continue;
            }

            let Some(owner_pid) = cf_dict_i64(dict, kCGWindowOwnerPID) else {
                continue;
            };
            if owner_pid == self_pid || owner_pid <= 0 {
                continue;
            }

            let alpha = cf_dict_f64(dict, kCGWindowAlpha).unwrap_or(1.0);
            if alpha < 0.85 {
                continue;
            }

            if matches!(cf_dict_bool(dict, kCGWindowIsOnscreen), Some(false)) {
                continue;
            }

            if let Some(mem) = cf_dict_i64(dict, kCGWindowMemoryUsage) {
                if mem <= 0 {
                    continue;
                }
            }

            let pid = owner_pid as i32;
            let owner_ignored = *local_pid_cache.entry(pid).or_insert_with(|| {
                let compute = || {
                    let owner_name = cf_dict_string(dict, kCGWindowOwnerName);
                    let running_app =
                        NSRunningApplication::runningApplicationWithProcessIdentifier(pid);
                    let (bundle_id, is_regular) = match running_app {
                        Some(app) => {
                            let bid = app.bundleIdentifier().map(|s| s.to_string());
                            let regular =
                                app.activationPolicy() == NSApplicationActivationPolicy::Regular;
                            (bid, Some(regular))
                        }
                        None => (None, None),
                    };
                    is_ignored_macos_window_process(
                        bundle_id.as_deref(),
                        is_regular,
                        owner_name.as_deref(),
                    )
                };
                match pid_ignored_cache().lock() {
                    Ok(mut global_cache) => {
                        lookup_or_insert_pid_ignored(&mut global_cache, pid, now, compute)
                    }
                    Err(_) => compute(),
                }
            });
            if owner_ignored {
                continue;
            }

            let window_key = cf_dict_i64(dict, kCGWindowNumber)
                .filter(|&n| n > 0)
                .map(|n| n as u64)
                .unwrap_or(0);

            let bounds_ptr = dict.value((kCGWindowBounds as *const CFString).cast());
            if bounds_ptr.is_null() {
                continue;
            }
            let bounds_dict = &*(bounds_ptr as *const CFDictionary);
            let mut rect = CGRect::ZERO;
            if !CGRectMakeWithDictionaryRepresentation(Some(bounds_dict), &mut rect) {
                continue;
            }

            if !rect.origin.x.is_finite()
                || !rect.origin.y.is_finite()
                || !rect.size.width.is_finite()
                || !rect.size.height.is_finite()
            {
                continue;
            }

            if rect.size.width >= 180.0 && rect.size.height >= 100.0 {
                windows.push(ExternalWindowRect::external_with_key(
                    rect.origin.x,
                    rect.origin.y,
                    rect.size.width,
                    rect.size.height,
                    window_key,
                ));
            }
        }
    }

    windows
}

unsafe fn cf_dict_i64(dict: &CFDictionary, key: &CFString) -> Option<i64> {
    let ptr = dict.value((key as *const CFString).cast());
    if ptr.is_null() {
        return None;
    }
    let cf = &*(ptr as *const CFType);
    if CFGetTypeID(Some(cf)) != CFNumber::type_id() {
        return None;
    }
    let num = &*(ptr as *const CFNumber);
    let mut val: i64 = 0;
    if num.value(CFNumberType::SInt64Type, (&mut val as *mut i64).cast::<c_void>()) {
        Some(val)
    } else {
        None
    }
}

unsafe fn cf_dict_f64(dict: &CFDictionary, key: &'static CFString) -> Option<f64> {
    let ptr = dict.value((key as *const CFString).cast());
    if ptr.is_null() {
        return None;
    }
    let cf = &*(ptr as *const CFType);
    if CFGetTypeID(Some(cf)) != CFNumber::type_id() {
        return None;
    }
    let num = &*(ptr as *const CFNumber);
    let mut val: f64 = 0.0;
    if num.value(CFNumberType::Float64Type, (&mut val as *mut f64).cast::<c_void>()) {
        Some(val)
    } else {
        None
    }
}

unsafe fn cf_dict_bool(dict: &CFDictionary, key: &CFString) -> Option<bool> {
    let ptr = dict.value((key as *const CFString).cast());
    if ptr.is_null() {
        return None;
    }
    let cf = &*(ptr as *const CFType);
    let tid = CFGetTypeID(Some(cf));
    if tid == CFBoolean::type_id() {
        let b = &*(ptr as *const CFBoolean);
        Some(b.value())
    } else if tid == CFNumber::type_id() {
        let num = &*(ptr as *const CFNumber);
        let mut val: i64 = 0;
        if num.value(CFNumberType::SInt64Type, (&mut val as *mut i64).cast::<c_void>()) {
            Some(val != 0)
        } else {
            None
        }
    } else {
        None
    }
}

unsafe fn cf_dict_string(dict: &CFDictionary, key: &CFString) -> Option<String> {
    let ptr = dict.value((key as *const CFString).cast());
    if ptr.is_null() {
        return None;
    }
    let cf = &*(ptr as *const CFType);
    if CFGetTypeID(Some(cf)) != CFString::type_id() {
        return None;
    }
    let s = &*(ptr as *const CFString);
    Some(s.to_string())
}

// ============================================================================
// Zero-Click Background Hover Tracking (`NSTrackingArea` on drawer contentView)
// ============================================================================

struct HoverTrackerState {
    inside: bool,
    last_local_y: f64,
    last_emit: Option<Instant>,
}

struct HoverTrackerIvars {
    app: AppHandle,
    window: WebviewWindow,
    state: RefCell<HoverTrackerState>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = HoverTrackerIvars]
    struct ZMemoDrawerHoverTracker;

    impl ZMemoDrawerHoverTracker {
        #[unsafe(method(screenParametersChanged:))]
        fn screen_parameters_changed(&self, _notification: &NSNotification) {
            invalidate_fullscreen_cache();
            crate::window::sticky::schedule_display_recovery(&self.ivars().app);
        }

        #[unsafe(method(workspaceContextChanged:))]
        fn workspace_context_changed(&self, _notification: &NSNotification) {
            invalidate_fullscreen_cache();
            crate::platform::active_app::handle_macos_app_activated(&self.ivars().app);
        }

        #[unsafe(method(mouseEntered:))]
        fn mouse_entered(&self, event: Option<&NSEvent>) {
            self.handle_pointer_inside(event, true);
        }

        #[unsafe(method(mouseMoved:))]
        fn mouse_moved(&self, event: Option<&NSEvent>) {
            self.handle_pointer_inside(event, false);
        }

        #[unsafe(method(mouseExited:))]
        fn mouse_exited(&self, _event: Option<&NSEvent>) {
            self.handle_pointer_exited();
        }
    }
);

impl ZMemoDrawerHoverTracker {
    fn new(mtm: MainThreadMarker, app: AppHandle, window: WebviewWindow) -> Retained<Self> {
        let this = mtm.alloc::<Self>().set_ivars(HoverTrackerIvars {
            app,
            window,
            state: RefCell::new(HoverTrackerState {
                inside: false,
                last_local_y: -1.0,
                last_emit: None,
            }),
        });
        // SAFETY: Standard designated `init` on `NSObject` superclass after ivar initialization.
        unsafe { msg_send![super(this), init] }
    }

    fn handle_pointer_inside(&self, event: Option<&NSEvent>, force_enter: bool) {
        if crate::window::drawer::is_drawer_dragging()
            || crate::window::drawer::is_drawer_resizing()
        {
            return;
        }
        let Some(event) = event else {
            return;
        };
        let ivars = self.ivars();
        let Ok(raw_ptr) = ivars.window.ns_window() else {
            return;
        };
        if raw_ptr.is_null() {
            return;
        }

        // SAFETY: Always invoked by AppKit on the main thread for a live drawer `NSWindow`.
        let window_height = unsafe {
            let ns_window = &*(raw_ptr as *const NSWindow);
            ns_window.frame().size.height.max(1.0)
        };
        let loc = event.locationInWindow();
        let local_y = (window_height - loc.y).clamp(0.0, window_height);

        let now = Instant::now();
        let should_emit = {
            let mut st = ivars.state.borrow_mut();
            let was_inside = st.inside;
            let moved_enough = (local_y - st.last_local_y).abs() >= HOVER_MOVE_MIN_DELTA;
            let throttled_ok = st
                .last_emit
                .map(|t| now.duration_since(t) >= HOVER_MOVE_THROTTLE)
                .unwrap_or(true);

            if force_enter || !was_inside || (moved_enough && throttled_ok) {
                st.inside = true;
                st.last_local_y = local_y;
                st.last_emit = Some(now);
                true
            } else {
                false
            }
        };

        if should_emit {
            let _ = ivars.app.emit_to(
                "drawer",
                EVENT_NATIVE_HOVER,
                NativeHoverPayload {
                    inside: true,
                    local_y: Some(local_y),
                    window_height: Some(window_height),
                },
            );
        }
    }

    fn handle_pointer_exited(&self) {
        if crate::window::drawer::is_drawer_dragging()
            || crate::window::drawer::is_drawer_resizing()
        {
            return;
        }
        let ivars = self.ivars();
        {
            let mut st = ivars.state.borrow_mut();
            st.inside = false;
            st.last_local_y = -1.0;
            st.last_emit = Some(Instant::now());
        }
        let _ = ivars.app.emit_to(
            "drawer",
            EVENT_NATIVE_HOVER,
            NativeHoverPayload {
                inside: false,
                local_y: None,
                window_height: None,
            },
        );
    }
}

thread_local! {
    /// Retains the drawer's `NSTrackingArea` owner and area on the main thread for app lifetime
    /// (AppKit `NSTrackingArea` holds an unretained reference to its owner).
    static DRAWER_HOVER_TRACKING: RefCell<Option<(Retained<ZMemoDrawerHoverTracker>, Retained<NSTrackingArea>)>> =
        const { RefCell::new(None) };
}

/// Attach a background-active `NSTrackingArea` to the drawer's `contentView` so hover and cursor Y
/// fire reliably even when ZMemo is completely unfocused in the background.
pub fn install_drawer_hover_tracking(app: &AppHandle, window: &WebviewWindow) {
    let app_handle = app.clone();
    let win = window.clone();
    let install = move || {
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        let Ok(raw_ptr) = win.ns_window() else {
            return;
        };
        if raw_ptr.is_null() {
            return;
        }

        // SAFETY: Executing on the macOS main thread with a live Tauri-owned `NSWindow *`.
        unsafe {
            let ns_window = &*(raw_ptr as *const NSWindow);
            ns_window.setAcceptsMouseMovedEvents(true);
            let Some(content_view) = ns_window.contentView() else {
                return;
            };

            // Remove any previously installed tracking area before attaching a fresh one
            let workspace_nc = NSWorkspace::sharedWorkspace().notificationCenter();
            DRAWER_HOVER_TRACKING.with(|slot| {
                if let Some((old_owner, old_area)) = slot.borrow_mut().take() {
                    NSNotificationCenter::defaultCenter().removeObserver(&old_owner);
                    workspace_nc.removeObserver(&old_owner);
                    content_view.removeTrackingArea(&old_area);
                }
            });

            let tracker = ZMemoDrawerHoverTracker::new(mtm, app_handle.clone(), win.clone());
            let options = NSTrackingAreaOptions::ActiveAlways
                | NSTrackingAreaOptions::MouseEnteredAndExited
                | NSTrackingAreaOptions::MouseMoved
                | NSTrackingAreaOptions::InVisibleRect;
            let owner_ref: &AnyObject = &tracker;
            // The drawer tracker lives on the main thread for the lifetime of the app.
            NSNotificationCenter::defaultCenter().addObserver_selector_name_object(
                owner_ref,
                objc2::sel!(screenParametersChanged:),
                Some(objc2_app_kit::NSApplicationDidChangeScreenParametersNotification),
                None,
            );
            workspace_nc.addObserver_selector_name_object(
                owner_ref,
                objc2::sel!(workspaceContextChanged:),
                Some(NSWorkspaceDidActivateApplicationNotification),
                None,
            );
            workspace_nc.addObserver_selector_name_object(
                owner_ref,
                objc2::sel!(workspaceContextChanged:),
                Some(NSWorkspaceActiveSpaceDidChangeNotification),
                None,
            );
            invalidate_fullscreen_cache();
            let area = NSTrackingArea::initWithRect_options_owner_userInfo(
                NSTrackingArea::alloc(),
                content_view.bounds(),
                options,
                Some(owner_ref),
                None,
            );
            content_view.addTrackingArea(&area);

            DRAWER_HOVER_TRACKING.with(|slot| {
                *slot.borrow_mut() = Some((tracker, area));
            });
        }
    };

    if MainThreadMarker::new().is_some() {
        install();
    } else {
        let _ = window.run_on_main_thread(install);
    }
}

// ============================================================================
// Vibrancy & Window Level Configuration
// ============================================================================

/// Monotonic generation counter invalidating stale delayed vibrancy reveal callbacks whenever
/// vibrancy is faded out, re-applied, cleared, or superseded by a newer expand.
static VIBRANCY_REVEAL_GEN: AtomicU64 = AtomicU64::new(0);

fn bump_vibrancy_reveal_gen() -> u64 {
    VIBRANCY_REVEAL_GEN
        .fetch_add(1, Ordering::AcqRel)
        .wrapping_add(1)
}

fn should_apply_vibrancy_reveal(expected_gen: u64) -> bool {
    VIBRANCY_REVEAL_GEN.load(Ordering::Acquire) == expected_gen
}

/// Apply or clear macOS frosted vibrancy matched to the active skin (or `None` to clear).
/// Dispatched onto the macOS main thread to keep AppKit calls safe from any command thread.
pub fn apply_vibrancy_for_skin(window: &WebviewWindow, skin_id: Option<&str>) {
    bump_vibrancy_reveal_gen();
    let radius = skin_id.and_then(vibrancy_corner_radius_for_skin);
    let win = window.clone();
    let _ = window.run_on_main_thread(move || {
        let _ = clear_vibrancy(&win);
        if let Some(corner_radius) = radius {
            if let Err(err) = apply_vibrancy(
                &win,
                NSVisualEffectMaterial::HudWindow,
                Some(NSVisualEffectState::FollowsWindowActiveState),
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
    let my_gen = bump_vibrancy_reveal_gen();
    set_vibrancy_alpha(window, 0.0, None, Some(my_gen));

    let win = window.clone();
    std::thread::spawn(move || {
        std::thread::sleep(VIBRANCY_REVEAL_DELAY);
        if !should_apply_vibrancy_reveal(my_gen) {
            return;
        }
        set_vibrancy_alpha(&win, 1.0, Some(VIBRANCY_FADE_IN_SECS), Some(my_gen));
    });
}

/// Fade the blur view out ahead of the webview's shrinking collapse animation.
pub fn fade_out_vibrancy(window: &WebviewWindow) {
    bump_vibrancy_reveal_gen();
    set_vibrancy_alpha(window, 0.0, Some(VIBRANCY_FADE_OUT_SECS), None);
}

fn set_vibrancy_alpha(
    window: &WebviewWindow,
    alpha: f64,
    fade_secs: Option<f64>,
    expected_gen: Option<u64>,
) {
    let win = window.clone();
    let _ = window.run_on_main_thread(move || {
        if let Some(expected) = expected_gen {
            if !should_apply_vibrancy_reveal(expected) {
                return;
            }
        }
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

/// Apply native macOS frosted vibrancy (when `skin_id` is `Some`) and configure Spaces/Fullscreen floating overlay.
/// Dispatched onto the macOS main thread to keep AppKit calls safe from any command thread.
pub fn apply_window_effects_optional_vibrancy(
    window: &WebviewWindow,
    always_on_top: bool,
    _is_sticky: bool,
    skin_id: Option<&str>,
) {
    let radius = skin_id.and_then(vibrancy_corner_radius_for_skin);
    let win = window.clone();
    let _ = window.run_on_main_thread(move || {
        let _ = clear_vibrancy(&win);
        if let Some(corner_radius) = radius {
            // Ignore vibrancy error gracefully on unsupported macOS configurations
            if let Err(err) = apply_vibrancy(
                &win,
                NSVisualEffectMaterial::HudWindow,
                Some(NSVisualEffectState::FollowsWindowActiveState),
                Some(corner_radius),
            ) {
                eprintln!("[ZMemo][macOS] apply_vibrancy skipped: {err}");
            }
        }
        configure_ns_window(&win, always_on_top);
    });
}

/// Apply native macOS frosted vibrancy (matched to active skin) and configure Spaces/Fullscreen floating overlay.
/// Dispatched onto the macOS main thread to keep AppKit calls safe from any command thread.
pub fn apply_window_effects(
    window: &WebviewWindow,
    always_on_top: bool,
    is_sticky: bool,
    skin_id: &str,
) {
    apply_window_effects_optional_vibrancy(window, always_on_top, is_sticky, Some(skin_id));
}

/// Configure a transparent, shadowless floating window across all Spaces and fullscreen apps
/// (used by the standalone desktop pet and the peeking-edge pinned compose capsule so top
/// transparent regions stay genuinely transparent without a full-window `NSVisualEffectView`).
pub fn configure_transparent_floating_window(window: &WebviewWindow, always_on_top: bool) {
    let win = window.clone();
    let _ = window.run_on_main_thread(move || {
        let _ = clear_vibrancy(&win);
        configure_ns_window(&win, always_on_top);
        let Ok(raw_ptr) = win.ns_window() else {
            return;
        };
        if raw_ptr.is_null() {
            return;
        }
        // SAFETY: `raw_ptr` is a live `NSWindow *` on the macOS main thread.
        unsafe {
            let ns_window = &*(raw_ptr as *const NSWindow);
            ns_window.setHasShadow(false);
            ns_window.setOpaque(false);
        }
    });
}

/// Configure the standalone desktop pet window as a transparent, shadowless overlay at
/// `NSStatusWindowLevel` (above floating stickies and fullscreen app bars) across all Spaces.
pub fn configure_desktop_pet_window(window: &WebviewWindow) {
    let win = window.clone();
    let _ = window.run_on_main_thread(move || {
        let _ = clear_vibrancy(&win);
        let Ok(raw_ptr) = win.ns_window() else {
            return;
        };
        if raw_ptr.is_null() {
            return;
        }
        // SAFETY: `raw_ptr` is a valid, live `NSWindow *` managed by Tauri/tao,
        // and we are executing on the macOS main thread inside `run_on_main_thread`.
        unsafe {
            let ns_window = &*(raw_ptr as *const NSWindow);
            let behavior = NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::FullScreenAuxiliary
                | NSWindowCollectionBehavior::Stationary
                | NSWindowCollectionBehavior::IgnoresCycle;
            ns_window.setCollectionBehavior(behavior);
            ns_window.setLevel(NSStatusWindowLevel);
            ns_window.setHidesOnDeactivate(false);
            ns_window.setExcludedFromWindowsMenu(true);
            ns_window.setHasShadow(false);
            ns_window.setOpaque(false);
        }
    });
}

pub fn set_window_floating_level(window: &WebviewWindow, always_on_top: bool) {
    let win = window.clone();
    let _ = window.run_on_main_thread(move || {
        configure_ns_window(&win, always_on_top);
    });
}

/// Configure the standalone reminder card window: skin-matched vibrancy, always-on-top floating
/// across all Spaces and fullscreen apps, excluded from Cmd+Tab / Window menu, stays visible when
/// ZMemo is in the background.
pub fn configure_reminder_window(window: &WebviewWindow, skin_id: &str) {
    let radius = vibrancy_corner_radius_for_skin(skin_id);
    let win = window.clone();
    let _ = window.run_on_main_thread(move || {
        let _ = clear_vibrancy(&win);
        if let Some(corner_radius) = radius {
            if let Err(err) = apply_vibrancy(
                &win,
                NSVisualEffectMaterial::HudWindow,
                Some(NSVisualEffectState::FollowsWindowActiveState),
                Some(corner_radius),
            ) {
                eprintln!("[ZMemo][macOS] reminder apply_vibrancy skipped: {err}");
            }
        }
        let Ok(raw_ptr) = win.ns_window() else {
            return;
        };
        if raw_ptr.is_null() {
            return;
        }
        // SAFETY: `raw_ptr` is a live `NSWindow *` on the macOS main thread.
        unsafe {
            let ns_window = &*(raw_ptr as *const NSWindow);
            let behavior = NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::FullScreenAuxiliary
                | NSWindowCollectionBehavior::IgnoresCycle;
            ns_window.setCollectionBehavior(behavior);
            ns_window.setLevel(NSFloatingWindowLevel);
            ns_window.setHidesOnDeactivate(false);
            ns_window.setExcludedFromWindowsMenu(true);
        }
    });
}

fn show_window_no_activate_on_main(window: &WebviewWindow) -> Result<(), String> {
    let raw_ptr = window
        .ns_window()
        .map_err(|e| format!("failed to read macOS NSWindow: {e}"))?;
    if raw_ptr.is_null() {
        return Err("macOS NSWindow pointer is null".to_string());
    }
    // SAFETY: `raw_ptr` is a live `NSWindow *` and caller verified execution on the macOS main thread.
    unsafe {
        let ns_window = &*(raw_ptr as *const NSWindow);
        ns_window.orderFrontRegardless();
    }
    Ok(())
}

/// Reveal a floating window without activating ZMemo or stealing keyboard focus from the user's
/// active application (`orderFrontRegardless`). Runs inline when already on the AppKit main
/// thread to avoid deadlocking, and synchronously propagates errors from background threads.
pub fn show_window_no_activate(window: &WebviewWindow) -> Result<(), String> {
    if MainThreadMarker::new().is_some() {
        return show_window_no_activate_on_main(window);
    }
    let win = window.clone();
    let (tx, rx) = std::sync::mpsc::sync_channel::<Result<(), String>>(1);
    window
        .run_on_main_thread(move || {
            let res = if MainThreadMarker::new().is_some() {
                show_window_no_activate_on_main(&win)
            } else {
                Err("macOS show_window_no_activate did not run on main thread".to_string())
            };
            let _ = tx.send(res);
        })
        .map_err(|e| {
            format!("failed to dispatch macOS show_window_no_activate to main thread: {e}")
        })?;
    rx.recv_timeout(Duration::from_secs(2))
        .map_err(|_| "macOS show_window_no_activate main-thread dispatch timed out".to_string())?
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
    use super::*;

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

    #[test]
    fn vibrancy_reveal_generation_invalidates_stale_delayed_reveals() {
        let g1 = bump_vibrancy_reveal_gen();
        assert!(should_apply_vibrancy_reveal(g1));

        // Simulating fade_out_vibrancy / apply_vibrancy_for_skin mid-collapse bumps the generation
        // so the delayed 90ms thread for `g1` must skip un-fading the blur view.
        let g2 = bump_vibrancy_reveal_gen();
        assert_ne!(g1, g2);
        assert!(!should_apply_vibrancy_reveal(g1));
        assert!(should_apply_vibrancy_reveal(g2));
    }

    #[test]
    fn appkit_rect_conversion_round_trips_on_mixed_monitors() {
        let primary_h = 1107.0;
        // Window on secondary monitor to the left (negative X)
        let ns_rect = top_left_to_appkit_rect(-2560.0, 200.0, 348.0, 580.0, primary_h);
        assert_eq!(ns_rect.origin.x, -2560.0);
        assert_eq!(ns_rect.origin.y, 1107.0 - 200.0 - 580.0);
        assert_eq!(ns_rect.size.width, 348.0);
        assert_eq!(ns_rect.size.height, 580.0);

        let (x, y, w, h) = appkit_rect_to_top_left(ns_rect, primary_h);
        assert_eq!((x, y, w, h), (-2560.0, 200.0, 348.0, 580.0));
    }

    #[test]
    fn pid_ignored_cache_reuses_within_ttl_and_bounds_capacity() {
        let mut cache = HashMap::new();
        let t0 = Instant::now();
        let mut calls = 0;

        assert!(lookup_or_insert_pid_ignored(&mut cache, 42, t0, || {
            calls += 1;
            true
        }));
        assert!(lookup_or_insert_pid_ignored(
            &mut cache,
            42,
            t0 + Duration::from_secs(30),
            || {
                calls += 1;
                false
            }
        ));
        assert_eq!(calls, 1, "cache hit within 60s TTL must skip NSRunningApplication lookup");

        // After 60s TTL -> recomputes
        assert!(!lookup_or_insert_pid_ignored(
            &mut cache,
            42,
            t0 + PID_IGNORED_CACHE_TTL,
            || {
                calls += 1;
                false
            }
        ));
        assert_eq!(calls, 2);

        // Bounded at <= 256 entries
        for pid in 1..=300_i32 {
            lookup_or_insert_pid_ignored(&mut cache, pid, t0 + Duration::from_millis(pid as u64), || {
                false
            });
        }
        assert!(cache.len() <= PID_IGNORED_CACHE_MAX_ENTRIES);
    }

    #[test]
    fn fullscreen_cache_skips_scans_while_clean_and_handles_same_pid_borderless_transitions() {
        let dirty = AtomicBool::new(true);
        let cached = AtomicBool::new(false);
        let pid_cache = AtomicI32::new(-1);
        let last_scan = AtomicU64::new(0);
        let mut scans = 0usize;

        // 1. Initial call (dirty = true) scans once and caches result
        let r1 = resolve_fullscreen_cached_with(
            &dirty,
            &cached,
            &pid_cache,
            &last_scan,
            1_000,
            Some(Duration::from_secs(15)),
            1001,
            || {
                scans += 1;
                false
            },
        );
        assert!(!r1);
        assert_eq!(scans, 1);
        assert!(!dirty.load(Ordering::Acquire));

        // 2. Repeated calls within < 15s with same PID & clean flag skip CGWindow scan (O(1))
        for offset in [2_000_u64, 5_000, 10_000, 15_999] {
            let r = resolve_fullscreen_cached_with(
                &dirty,
                &cached,
                &pid_cache,
                &last_scan,
                offset,
                Some(Duration::from_secs(15)),
                1001,
                || {
                    scans += 1;
                    true
                },
            );
            assert!(!r);
        }
        assert_eq!(scans, 1, "fresh cache within max_age must skip redundant CGWindow scans");

        // 3. Same-PID same-Space borderless fullscreen entry caught on max_age expiry (15s)
        //    without needing a PID change or NSWorkspace dirty flag!
        let r_enter = resolve_fullscreen_cached_with(
            &dirty,
            &cached,
            &pid_cache,
            &last_scan,
            16_000,
            Some(Duration::from_secs(15)),
            1001,
            || {
                scans += 1;
                true
            },
        );
        assert!(r_enter);
        assert_eq!(scans, 2);

        // Fresh non-stale cache still returns O(1) `true` without scanning
        let r_still_fs = resolve_fullscreen_cached_with(
            &dirty,
            &cached,
            &pid_cache,
            &last_scan,
            20_000,
            Some(Duration::from_secs(15)),
            1001,
            || {
                scans += 1;
                false
            },
        );
        assert!(r_still_fs);
        assert_eq!(scans, 2);

        // 4. Same-PID same-Space borderless fullscreen -> windowed exit caught immediately via force_refresh (Duration::ZERO)
        let r_exit = resolve_fullscreen_cached_with(
            &dirty,
            &cached,
            &pid_cache,
            &last_scan,
            21_000,
            Some(Duration::ZERO),
            1001,
            || {
                scans += 1;
                false
            },
        );
        assert!(!r_exit);
        assert_eq!(scans, 3);
        assert!(!cached.load(Ordering::Acquire));

        // 5. Space/app notification (dirty = true) and frontmost PID change also refresh immediately
        dirty.store(true, Ordering::Release);
        let r_dirty = resolve_fullscreen_cached_with(
            &dirty,
            &cached,
            &pid_cache,
            &last_scan,
            22_000,
            None,
            1001,
            || {
                scans += 1;
                true
            },
        );
        assert!(r_dirty);
        assert_eq!(scans, 4);

        let r_pid = resolve_fullscreen_cached_with(
            &dirty,
            &cached,
            &pid_cache,
            &last_scan,
            23_000,
            None,
            2002,
            || {
                scans += 1;
                false
            },
        );
        assert!(!r_pid);
        assert_eq!(scans, 5);
    }

    fn candidate(
        owner_pid: i32,
        x: f64,
        y: f64,
        width: f64,
        height: f64,
    ) -> MacWindowCandidate {
        MacWindowCandidate {
            owner_pid,
            layer: 0,
            alpha: 1.0,
            is_onscreen: true,
            memory_usage: Some(1024),
            x,
            y,
            width,
            height,
            is_ignored_owner: false,
        }
    }

    #[test]
    fn foreground_fullscreen_ignores_background_app_and_secondary_display_windows() {
        let primary = MonitorRect::simple(0.0, 0.0, 1920.0, 1080.0, true);
        let secondary = MonitorRect::simple(1920.0, 0.0, 2560.0, 1440.0, false);
        let monitors = [primary, secondary];
        let self_pid = 9999;

        // 1. Background app (PID 200) is fullscreen on secondary monitor while user works in
        //    windowed foreground app (PID 100) on primary monitor -> MUST NOT trigger fullscreen.
        let windows_bg_fs = [
            candidate(100, 120.0, 80.0, 1200.0, 800.0),
            candidate(200, 1920.0, 0.0, 2560.0, 1440.0),
        ];
        assert!(!evaluate_macos_foreground_fullscreen(
            100,
            self_pid,
            &monitors,
            &windows_bg_fs
        ));

        // 2. ZMemo itself is frontmost while a background app is fullscreen -> false.
        assert!(!evaluate_macos_foreground_fullscreen(
            self_pid,
            self_pid,
            &monitors,
            &windows_bg_fs
        ));

        // 3. Same app (PID 200) has active normal window on primary monitor in front of an older
        //    fullscreen window on secondary monitor -> MUST inspect only the frontmost window -> false.
        let windows_same_pid_secondary_fs = [
            candidate(200, 100.0, 100.0, 1100.0, 760.0),
            candidate(200, 1920.0, 0.0, 2560.0, 1440.0),
        ];
        assert!(!evaluate_macos_foreground_fullscreen(
            200,
            self_pid,
            &monitors,
            &windows_same_pid_secondary_fs
        ));

        // 4. Tiny helper / transparent overlay window in front of foreground app's real fullscreen
        //    window is skipped, so genuine foreground fullscreen is still detected -> true.
        let tiny_helper = candidate(200, 1920.0, 0.0, 10.0, 10.0);
        let mut transparent_curtain = candidate(200, 1920.0, 0.0, 1200.0, 800.0);
        transparent_curtain.alpha = 0.0;
        let windows_real_fg_fs = [
            tiny_helper,
            transparent_curtain,
            candidate(200, 1920.0, 0.0, 2560.0, 1440.0),
        ];
        assert!(evaluate_macos_foreground_fullscreen(
            200,
            self_pid,
            &monitors,
            &windows_real_fg_fs
        ));

        // 5. Ignored system process (e.g. Dock/Spotlight/Wallpaper) covering full monitor -> false.
        let mut ignored_fs = candidate(300, 0.0, 0.0, 1920.0, 1080.0);
        ignored_fs.is_ignored_owner = true;
        assert!(!evaluate_macos_foreground_fullscreen(
            300,
            self_pid,
            &monitors,
            &[ignored_fs]
        ));
    }
}
