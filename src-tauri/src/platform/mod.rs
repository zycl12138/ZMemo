pub mod active_app;
pub mod clipboard;
#[cfg(target_os = "macos")]
pub mod macos;
pub mod tray;
pub mod window_focus;
#[cfg(target_os = "windows")]
pub mod windows;

use tauri::{AppHandle, Manager, WebviewWindow};

#[cfg(any(target_os = "macos", target_os = "windows"))]
use crate::state::AppState;

/// Check whether a window rectangle covers the full bounds of any monitor (true fullscreen app).
pub fn rect_covers_any_monitor_fullscreen(
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    monitors: &[crate::window::geometry::MonitorRect],
) -> bool {
    for mon in monitors {
        let scale = mon.scale_factor.clamp(0.5, 4.0);
        let tol = 4.0 * scale;
        let covers_full_w = x <= mon.x + tol && (x + width) >= (mon.x + mon.width - tol);
        let covers_full_h = y <= mon.y + tol && (y + height) >= (mon.y + mon.height - tol);
        if covers_full_w && covers_full_h && mon.width >= 640.0 && mon.height >= 400.0 {
            return true;
        }
    }
    false
}

/// Lightweight, zero-permission foreground fullscreen check.
/// - Windows: single O(1) `GetForegroundWindow` + `GetWindowRect` check (zero `EnumWindows`).
/// - macOS: event-driven `NSWorkspace` cache (`max_age: None` uses pure event-driven cache;
///   `Some(Duration::ZERO)` forces a fresh geometry scan; `Some(d)` refreshes when `>= d` elapsed).
pub fn is_foreground_fullscreen_with_max_age(
    monitors: &[crate::window::geometry::MonitorRect],
    max_age: Option<std::time::Duration>,
) -> bool {
    if monitors.is_empty() {
        return false;
    }

    #[cfg(target_os = "macos")]
    {
        macos::is_foreground_fullscreen_with_max_age(monitors, max_age)
    }

    #[cfg(target_os = "windows")]
    {
        let _ = max_age;
        windows::is_foreground_fullscreen(monitors)
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = (monitors, max_age);
        false
    }
}

/// Convenience wrapper using default event-driven caching.
pub fn is_foreground_fullscreen(monitors: &[crate::window::geometry::MonitorRect]) -> bool {
    is_foreground_fullscreen_with_max_age(monitors, None)
}

/// Lightweight, zero-subprocess system telemetry snapshot for optional desktop pet reactions.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct SystemMetricsSnapshot {
    pub cpu_load_pct: Option<f32>,
    pub battery_pct: Option<u8>,
    pub on_ac_power: Option<bool>,
}

/// Pure helper computing CPU busy percentage (`0.0..=100.0`) from two consecutive
/// `[user, system, idle, nice]` tick counters with wrapping 32-bit subtraction
/// (matching Mach `HOST_CPU_LOAD_INFO`).
pub fn compute_cpu_ticks_delta_pct(prev: [u32; 4], cur: [u32; 4]) -> Option<f32> {
    let user = cur[0].wrapping_sub(prev[0]) as u64;
    let system = cur[1].wrapping_sub(prev[1]) as u64;
    let idle = cur[2].wrapping_sub(prev[2]) as u64;
    let nice = cur[3].wrapping_sub(prev[3]) as u64;
    let total = user + system + idle + nice;
    if total == 0 {
        None
    } else {
        let busy = user + system + nice;
        Some(((busy as f64 / total as f64) * 100.0).clamp(0.0, 100.0) as f32)
    }
}

/// Sample lightweight OS CPU load & battery metrics using pure OS syscalls (ZERO subprocess spawning).
pub fn sample_system_metrics() -> SystemMetricsSnapshot {
    #[cfg(target_os = "macos")]
    {
        macos::sample_system_metrics()
    }

    #[cfg(target_os = "windows")]
    {
        windows::sample_system_metrics()
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        SystemMetricsSnapshot::default()
    }
}

/// Visible window rectangle (either ZMemo's own windows or third-party app windows)
/// in unified virtual desktop coordinates (top-left logical points on macOS; virtual desktop
/// physical coordinates on Windows).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ExternalWindowRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub zmemo_type: Option<&'static str>,
    pub window_key: u64,
}

impl ExternalWindowRect {
    pub fn external(x: f64, y: f64, width: f64, height: f64) -> Self {
        Self::external_with_key(x, y, width, height, 0)
    }

    pub fn external_with_key(
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        window_key: u64,
    ) -> Self {
        Self {
            x,
            y,
            width,
            height,
            zmemo_type: None,
            window_key,
        }
    }

    pub fn zmemo(
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        zmemo_type: &'static str,
        window_key: u64,
    ) -> Self {
        Self {
            x,
            y,
            width,
            height,
            zmemo_type: Some(zmemo_type),
            window_key,
        }
    }

    pub fn right(&self) -> f64 {
        self.x + self.width
    }

    pub fn bottom(&self) -> f64 {
        self.y + self.height
    }
}

pub fn normalize_zmemo_perch_type(raw: &str) -> Option<&'static str> {
    match raw.trim().to_lowercase().as_str() {
        "compose" => Some("compose"),
        "list" => Some("list"),
        "note" => Some("note"),
        "group" => Some("group"),
        "drawer" => Some("drawer"),
        _ => None,
    }
}

/// Locale-independent filter for macOS system/overlay helper processes whose layer-0 windows
/// are invisible or non-interactive curtains (preventing phantom climbing in empty space).
///
/// Primary signal: `NSRunningApplication.bundleIdentifier` + `activationPolicy` (completely
/// independent of macOS UI language, so localized names like "終端機" / "通知中心" / "控制中心"
/// / "程序坞" are handled reliably without maintaining translated string tables).
pub fn is_ignored_macos_window_process(
    bundle_id: Option<&str>,
    is_regular_app: Option<bool>,
    owner_name: Option<&str>,
) -> bool {
    if let Some(raw_bid) = bundle_id.map(str::trim).filter(|s| !s.is_empty()) {
        let bid = raw_bid.to_ascii_lowercase();
        let explicit_ignored = matches!(
            bid.as_str(),
            "com.apple.dock"
                | "com.apple.controlcenter"
                | "com.apple.notificationcenterui"
                | "com.apple.spotlight"
                | "com.apple.windowmanager"
                | "com.apple.systemuiserver"
                | "com.apple.wallpaper.agent"
                | "com.apple.wallpaperagent"
                | "com.apple.siri"
                | "com.apple.screencaptureui"
                | "com.apple.loginwindow"
                | "com.apple.usernotificationcenter"
                | "com.apple.universalcontrol"
                | "com.apple.osduihelper"
                | "com.apple.textinputmenuagent"
                | "com.apple.textinputswitcher"
                | "com.apple.screensharingagent"
                | "com.apple.coreservices.uiagent"
                | "com.apple.cursoruiviewservice"
                | "com.apple.autofillpanelservice"
                | "com.apple.screencontinuityshell"
        );
        if explicit_ignored {
            return true;
        }
        // Any Apple system UI daemon / agent whose activationPolicy != Regular (Accessory/Prohibited)
        // is an OS overlay/menu/helper rather than a normal climbable user app window.
        // Real Apple user apps (Finder, Terminal, Safari, Notes, Preview, etc.) have Regular policy
        // regardless of system language ("終端機", "訪達", etc.) and remain climbable!
        if bid.starts_with("com.apple.") && matches!(is_regular_app, Some(false)) {
            return true;
        }
        return false;
    }

    // No bundle identifier:
    // - `is_regular_app == None` means no NSRunningApplication exists (e.g. WindowServer / kernel)
    // - `is_regular_app == Some(false)` means a background/accessory daemon without an app bundle
    if !matches!(is_regular_app, Some(true)) {
        return true;
    }

    owner_name
        .map(is_ignored_macos_window_owner)
        .unwrap_or(false)
}

/// Fallback English owner-name filter for macOS processes when bundle metadata is unavailable.
pub fn is_ignored_macos_window_owner(owner: &str) -> bool {
    let trimmed = owner.trim();
    if trimmed.is_empty() {
        return false;
    }
    matches!(
        trimmed,
        "Window Server"
            | "Dock"
            | "Control Center"
            | "Notification Center"
            | "SystemUIServer"
            | "Spotlight"
            | "Wallpaper"
            | "WallpaperAgent"
            | "WindowManager"
            | "UniversalControl"
            | "TextInputMenuAgent"
            | "TextInputSwitcher"
            | "OSDUIHelper"
            | "screencapture"
            | "screencaptureui"
            | "ScreenSharingAgent"
            | "CursorUIViewService"
            | "AutoFill"
            | "loginwindow"
            | "CoreServicesUIAgent"
    )
}

/// Filter out Windows desktop shell, taskbar, and invisible system overlay window classes.
pub fn is_ignored_windows_overlay_class(class_name: &str) -> bool {
    let trimmed = class_name.trim();
    if trimmed.is_empty() {
        return false;
    }
    matches!(
        trimmed,
        "Progman"
            | "WorkerW"
            | "Shell_TrayWnd"
            | "Shell_SecondaryTrayWnd"
            | "Shell_CharmWindow"
            | "Windows.UI.Core.CoreWindow"
            | "ApplicationFrameInputSinkWindow"
            | "EdgeUiInputTopWndClass"
            | "DummyDWMListenerWindow"
            | "ForegroundStaging"
            | "MultitaskingViewFrame"
            | "TaskListThumbnailWnd"
            | "NotifyIconOverflowWindow"
    )
}

/// Returns whether a skin uses OS-level Mica/Acrylic glass translucency on Windows.
/// Opaque rounded skins disable Mica/Acrylic and Win11 DWM border so CSS border-radius renders cleanly.
pub fn is_windows_translucent_skin(skin_id: &str) -> bool {
    matches!(
        skin_id.trim(),
        "auto" | "windows-native" | "macos-native" | "aurora-glass"
    )
}

pub fn apply_window_effects_optional_vibrancy(
    window: &WebviewWindow,
    always_on_top: bool,
    is_sticky: bool,
    skin_id: Option<&str>,
) {
    #[cfg(target_os = "macos")]
    {
        macos::apply_window_effects_optional_vibrancy(window, always_on_top, is_sticky, skin_id);
    }

    #[cfg(target_os = "windows")]
    {
        let _ = always_on_top;
        windows::apply_window_effects_optional_vibrancy(window, is_sticky, skin_id);
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = (window, always_on_top, is_sticky, skin_id);
    }
}

pub fn apply_window_effects(
    window: &WebviewWindow,
    always_on_top: bool,
    is_sticky: bool,
    skin_id: &str,
) {
    apply_window_effects_optional_vibrancy(window, always_on_top, is_sticky, Some(skin_id));
}

pub fn configure_transparent_floating_window(window: &WebviewWindow, always_on_top: bool) {
    #[cfg(target_os = "macos")]
    {
        macos::configure_transparent_floating_window(window, always_on_top);
    }

    #[cfg(target_os = "windows")]
    {
        let _ = always_on_top;
        windows::configure_transparent_floating_window(window);
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = (window, always_on_top);
    }
}

pub fn configure_desktop_pet_window(window: &WebviewWindow) {
    #[cfg(target_os = "macos")]
    {
        macos::configure_desktop_pet_window(window);
    }

    #[cfg(target_os = "windows")]
    {
        windows::configure_desktop_pet_window(window);
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = window;
    }
}

pub const WIN32_WS_EX_TRANSPARENT: isize = 0x0000_0020;
pub const WIN32_WS_EX_TOOLWINDOW: isize = 0x0000_0080;
pub const WIN32_WS_EX_APPWINDOW: isize = 0x0004_0000;
pub const WIN32_WS_EX_LAYERED: isize = 0x0008_0000;
pub const WIN32_WS_EX_NOACTIVATE: isize = 0x0800_0000;

/// Compute the next Win32 `GWL_EXSTYLE` for desktop-pet click-through transitions while
/// preserving existing extended styles, maintaining non-activating tool-window behavior,
/// and avoiding taskbar appearance.
pub fn compute_windows_pet_click_through_ex_style(
    current_ex_style: isize,
    enabled: bool,
    restore_layered_on_disable: bool,
) -> isize {
    let base = (current_ex_style | WIN32_WS_EX_TOOLWINDOW | WIN32_WS_EX_NOACTIVATE)
        & !WIN32_WS_EX_APPWINDOW;
    if enabled {
        base | WIN32_WS_EX_LAYERED | WIN32_WS_EX_TRANSPARENT
    } else if restore_layered_on_disable {
        base & !WIN32_WS_EX_TRANSPARENT
    } else {
        base & !(WIN32_WS_EX_TRANSPARENT | WIN32_WS_EX_LAYERED)
    }
}

/// Compute the next Win32 `GWL_EXSTYLE` for sticky window (`note`/`group`/`list`/`compose`)
/// click-through transitions. Unlike the desktop pet, stickies remain interactive & focusable
/// when click-through is disabled (no `WS_EX_NOACTIVATE` forced), while staying tool windows.
pub fn compute_windows_sticky_click_through_ex_style(
    current_ex_style: isize,
    enabled: bool,
    restore_layered_on_disable: bool,
) -> isize {
    let base = (current_ex_style | WIN32_WS_EX_TOOLWINDOW) & !WIN32_WS_EX_APPWINDOW;
    if enabled {
        base | WIN32_WS_EX_LAYERED | WIN32_WS_EX_TRANSPARENT
    } else if restore_layered_on_disable {
        base & !WIN32_WS_EX_TRANSPARENT
    } else {
        base & !(WIN32_WS_EX_TRANSPARENT | WIN32_WS_EX_LAYERED)
    }
}

/// Compute the next Win32 `GWL_EXSTYLE` for the drawer's taskbar & Win+D visibility:
/// - `show_in_taskbar == false` (hidden from taskbar OR collapsed to edge strip): sets
///   `WS_EX_TOOLWINDOW` and clears `WS_EX_APPWINDOW` so Win+D does not minimize the strip and
///   `show()`/`hide()` never leak ZMemo back onto the taskbar.
/// - `show_in_taskbar == true` (expanded and user enabled taskbar icon): restores
///   `WS_EX_APPWINDOW` and clears `WS_EX_TOOLWINDOW`.
pub fn compute_windows_drawer_taskbar_ex_style(
    current_ex_style: isize,
    show_in_taskbar: bool,
) -> isize {
    if show_in_taskbar {
        (current_ex_style | WIN32_WS_EX_APPWINDOW) & !WIN32_WS_EX_TOOLWINDOW
    } else {
        (current_ex_style | WIN32_WS_EX_TOOLWINDOW) & !WIN32_WS_EX_APPWINDOW
    }
}

/// Compute whether a point lies inside a Win32 `RECT` `(left, top, right, bottom)`.
pub fn point_in_windows_rect(pt: (i32, i32), rect: (i32, i32, i32, i32)) -> bool {
    let (left, top, right, bottom) = rect;
    right > left && bottom > top && pt.0 >= left && pt.0 < right && pt.1 >= top && pt.1 < bottom
}

pub const WINDOWS_HOVER_FAST_POLL_MS: u32 = 80;
pub const WINDOWS_HOVER_IDLE_POLL_MS: u32 = 400;
pub const WINDOWS_HOVER_STATIONARY_BACKOFF: std::time::Duration =
    std::time::Duration::from_secs(2);
pub const WINDOWS_HOVER_OCCLUSION_RECHECK_INTERVAL: std::time::Duration =
    std::time::Duration::from_millis(800);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowsHoverPollDecision {
    pub should_probe: bool,
    pub target_interval_ms: u32,
}

/// Shared pure state machine for Windows `WM_TIMER` hover tracking (drawer & stickies):
/// - Uses 80ms fast polling while the cursor is moving for responsive enter/leave detection.
/// - Backs off to 400ms after 2s stationary regardless of whether the cursor is over the window.
/// - While stationary, rechecks occlusion via `WindowFromPoint` every 800ms only when currently
///   hovered or inside the window's rect (catching Alt+Tab / z-order changes without global hooks),
///   and immediately re-probes if the window's own rect/visibility changes.
/// - Performs zero `WindowFromPoint` calls when stationary outside the window and not hovered.
#[derive(Debug, Clone, Copy)]
pub struct WindowsHoverPollState {
    last_cursor_pt: Option<(i32, i32)>,
    last_window_rect: Option<(i32, i32, i32, i32)>,
    last_move_at: std::time::Instant,
    last_probe_at: Option<std::time::Instant>,
}

impl WindowsHoverPollState {
    pub fn new(now: std::time::Instant) -> Self {
        Self {
            last_cursor_pt: None,
            last_window_rect: None,
            last_move_at: now,
            last_probe_at: None,
        }
    }

    pub fn reset(&mut self, now: std::time::Instant) {
        self.last_cursor_pt = None;
        self.last_window_rect = None;
        self.last_move_at = now;
        self.last_probe_at = None;
    }

    pub fn evaluate(
        &mut self,
        now: std::time::Instant,
        cur_pt: (i32, i32),
        cur_rect: Option<(i32, i32, i32, i32)>,
        cursor_in_rect: bool,
        currently_hovered: bool,
        force_probe: bool,
    ) -> WindowsHoverPollDecision {
        let cursor_moved = self.last_cursor_pt != Some(cur_pt);
        let rect_changed = self.last_window_rect != cur_rect;

        if cursor_moved {
            self.last_cursor_pt = Some(cur_pt);
            self.last_window_rect = cur_rect;
            self.last_move_at = now;
            let should_probe = force_probe || cursor_in_rect || currently_hovered;
            if should_probe {
                self.last_probe_at = Some(now);
            }
            return WindowsHoverPollDecision {
                should_probe,
                target_interval_ms: WINDOWS_HOVER_FAST_POLL_MS,
            };
        }

        self.last_window_rect = cur_rect;
        let stationary_long_enough = now.saturating_duration_since(self.last_move_at)
            >= WINDOWS_HOVER_STATIONARY_BACKOFF;
        let target_interval_ms = if stationary_long_enough {
            WINDOWS_HOVER_IDLE_POLL_MS
        } else {
            WINDOWS_HOVER_FAST_POLL_MS
        };

        if force_probe || rect_changed {
            let should_probe = force_probe || cursor_in_rect || currently_hovered;
            if should_probe {
                self.last_probe_at = Some(now);
            }
            return WindowsHoverPollDecision {
                should_probe,
                target_interval_ms,
            };
        }

        if currently_hovered || cursor_in_rect {
            let due_for_recheck = match self.last_probe_at {
                None => true,
                Some(prev) => {
                    now.saturating_duration_since(prev) >= WINDOWS_HOVER_OCCLUSION_RECHECK_INTERVAL
                }
            };
            if due_for_recheck {
                self.last_probe_at = Some(now);
                return WindowsHoverPollDecision {
                    should_probe: true,
                    target_interval_ms,
                };
            }
        }

        WindowsHoverPollDecision {
            should_probe: false,
            target_interval_ms,
        }
    }
}

/// Compute the Win32 `WindowFromPoint` probe coordinate for the drawer HWND.
/// When `collapsed_docked` is true, allows a `2px` horizontal screen-edge tolerance so resting
/// the cursor flush against `x == monitor.left` or `x == monitor.right - 1` still hits reliably,
/// clamping the probe X inside the strip rect so top-level occlusion checks remain accurate.
pub fn compute_drawer_hover_probe_point(
    pt: (i32, i32),
    rect: (i32, i32, i32, i32),
    collapsed_docked: bool,
) -> Option<(i32, i32)> {
    const EDGE_TOLERANCE_PX: i32 = 2;
    let (left, top, right, bottom) = rect;
    if right <= left || bottom <= top {
        return None;
    }
    if pt.1 < top || pt.1 >= bottom {
        return None;
    }
    if collapsed_docked {
        if pt.0 >= left.saturating_sub(EDGE_TOLERANCE_PX)
            && pt.0 < right.saturating_add(EDGE_TOLERANCE_PX)
        {
            let clamped_x = pt.0.clamp(left, right - 1);
            return Some((clamped_x, pt.1));
        }
        return None;
    }
    if pt.0 >= left && pt.0 < right {
        Some(pt)
    } else {
        None
    }
}

/// Toggle desktop-pet click-through reliably across platforms:
/// - macOS: uses native `set_ignore_cursor_events`.
/// - Windows: uses a local Win32 implementation that preserves extended styles and initializes
///   layered alpha to 255 (avoiding tao 0.38.0's `GWL_EXSTYLE` rewrite & invisible layered window).
pub fn set_desktop_pet_click_through(window: &WebviewWindow, enabled: bool) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        windows::set_desktop_pet_click_through(window, enabled)
    }

    #[cfg(not(target_os = "windows"))]
    {
        window
            .set_ignore_cursor_events(enabled)
            .map_err(|e| format!("failed to toggle desktop-pet click-through: {e}"))
    }
}

/// Hide the desktop-pet window without letting tao rewrite `GWL_EXSTYLE` on Windows.
pub fn hide_desktop_pet_window(window: &WebviewWindow) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        windows::hide_desktop_pet_window(window)
    }

    #[cfg(not(target_os = "windows"))]
    {
        window
            .hide()
            .map_err(|e| format!("failed to hide desktop-pet window: {e}"))
    }
}

/// Show/restore the desktop-pet window topmost without stealing focus, ensuring Windows layered
/// alpha and transparent DWM styles stay intact.
pub fn show_desktop_pet_window(window: &WebviewWindow) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        macos::show_window_no_activate(window)
    }

    #[cfg(target_os = "windows")]
    {
        windows::show_desktop_pet_window(window)
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        window
            .show()
            .map_err(|e| format!("failed to show desktop-pet window: {e}"))
    }
}

/// Reset per-HWND desktop-pet platform state on destroy/recreate.
pub fn reset_desktop_pet_window_state() {
    #[cfg(target_os = "windows")]
    {
        windows::reset_desktop_pet_window_state();
    }
}

/// Clear cached per-HWND click-through origin state for a closing/destroyed sticky window,
/// even if its native hover subclass was never installed.
pub fn clear_sticky_click_through_state_for_window(window: &WebviewWindow) {
    #[cfg(target_os = "windows")]
    {
        windows::clear_sticky_click_through_state_for_window(window);
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = window;
    }
}

pub fn configure_reminder_window(window: &WebviewWindow, skin_id: &str) {
    #[cfg(target_os = "macos")]
    {
        macos::configure_reminder_window(window, skin_id);
    }

    #[cfg(target_os = "windows")]
    {
        windows::configure_reminder_window(window, skin_id);
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = (window, skin_id);
    }
}

pub fn show_window_no_activate(window: &WebviewWindow) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        macos::show_window_no_activate(window)
    }

    #[cfg(target_os = "windows")]
    {
        windows::show_window_no_activate(window)
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        window
            .show()
            .map_err(|e| format!("failed to show window: {e}"))
    }
}

/// Show a tool window (sticky or collapsed edge strip) without stealing focus and without
/// letting `tao` wipe `WS_EX_TOOLWINDOW` on Windows.
pub fn show_tool_window_no_activate(window: &WebviewWindow) {
    #[cfg(target_os = "windows")]
    {
        windows::show_tool_window_no_activate(window);
    }

    #[cfg(target_os = "macos")]
    {
        let _ = macos::show_window_no_activate(window);
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = window.show();
    }
}

/// Symmetrical hide helper for tool windows shown via `show_tool_window_no_activate`.
/// Uses native `ShowWindow(SW_HIDE)` on Windows so tao's cached `WindowFlags::VISIBLE` never
/// turns hiding into a no-op.
pub fn hide_tool_window(window: &WebviewWindow) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        windows::hide_tool_window(window)
    }

    #[cfg(not(target_os = "windows"))]
    {
        window
            .hide()
            .map_err(|e| format!("failed to hide tool window: {e}"))
    }
}

/// Toggle always-on-top on a tool window while preserving `WS_EX_TOOLWINDOW` on Windows.
pub fn set_tool_window_always_on_top(window: &WebviewWindow, topmost: bool) {
    #[cfg(target_os = "windows")]
    {
        windows::set_tool_window_always_on_top(window, topmost);
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = window.set_always_on_top(topmost);
        set_window_floating_level(window, topmost);
    }
}

/// Toggle always-on-top without activating or stealing focus from the foreground app.
/// On Windows this uses `SetWindowPos(..., SWP_NOACTIVATE)` instead of `tao`'s
/// `set_always_on_top()`, which invokes `ShowWindow(SW_SHOW)` and steals focus on collapse.
pub fn set_window_always_on_top_no_activate(window: &WebviewWindow, topmost: bool) {
    #[cfg(target_os = "windows")]
    {
        windows::set_window_always_on_top_no_activate(window, topmost);
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = window.set_always_on_top(topmost);
    }
}

/// Raise a non-topmost window cleanly above the current foreground window on Windows
/// (`HWND_TOPMOST` -> `HWND_NOTOPMOST` with `SWP_NOACTIVATE`) before focusing so Windows
/// Foreground Lock never leaves an expanded drawer hidden behind maximized windows.
pub fn raise_window_above_foreground(window: &WebviewWindow) {
    #[cfg(target_os = "windows")]
    {
        windows::raise_window_above_foreground(window);
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = window;
    }
}

pub fn apply_skin_vibrancy(window: &WebviewWindow, skin_id: Option<&str>) {
    #[cfg(target_os = "macos")]
    {
        macos::apply_vibrancy_for_skin(window, skin_id);
    }

    #[cfg(target_os = "windows")]
    {
        windows::apply_vibrancy_for_skin(window, skin_id);
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = (window, skin_id);
    }
}

pub fn sync_skin_vibrancy_all(app: &AppHandle, global_skin_id: &str) {
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    {
        let collapsed = app
            .try_state::<AppState>()
            .and_then(|s| s.drawer_state.lock().ok().map(|g| g.collapsed))
            .unwrap_or(false);

        if !collapsed && !crate::window::drawer::is_drawer_vibrancy_suppressed() {
            if let Some(drawer) = app.get_webview_window("drawer") {
                apply_skin_vibrancy(&drawer, Some(global_skin_id));
            }
        }

        if let Some(reminder_win) = app.get_webview_window("reminder-card") {
            apply_skin_vibrancy(&reminder_win, Some(global_skin_id));
        }

        if let Some(hub_win) = app.get_webview_window("pet-hub") {
            apply_skin_vibrancy(&hub_win, Some(global_skin_id));
        }

        if let Some(state) = app.try_state::<AppState>() {
            if let Ok(stickies) = state.repo.list_open_sticky_windows() {
                for sticky in stickies {
                    if sticky.skin_id.is_none() && sticky.target_type != "compose" {
                        let label = format!("sticky-{}", sticky.id);
                        if let Some(win) = app.get_webview_window(&label) {
                            apply_skin_vibrancy(&win, Some(global_skin_id));
                        }
                    }
                }
            }
        }
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = (app, global_skin_id);
    }
}

pub fn set_window_floating_level(window: &WebviewWindow, always_on_top: bool) {
    #[cfg(target_os = "macos")]
    {
        macos::set_window_floating_level(window, always_on_top);
    }

    #[cfg(not(target_os = "macos"))]
    {
        let _ = (window, always_on_top);
    }
}

/// Atomically move and resize a window in top-left logical coordinates (AppKit logical points
/// on macOS; scaled physical SetWindowPos on Windows).
pub fn set_window_frame_logical(
    window: &WebviewWindow,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    animate_secs: Option<f64>,
) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        macos::set_window_frame_logical(window, x, y, width, height, animate_secs)
    }

    #[cfg(target_os = "windows")]
    {
        windows::set_window_frame_logical(window, x, y, width, height, animate_secs)
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = animate_secs;
        window
            .set_size(tauri::Size::Logical(tauri::LogicalSize::new(
                width.max(1.0),
                height.max(1.0),
            )))
            .map_err(|e| format!("failed to set window size: {e}"))?;
        window
            .set_position(tauri::Position::Logical(tauri::LogicalPosition::new(x, y)))
            .map_err(|e| format!("failed to set window position: {e}"))?;
        Ok(())
    }
}

/// Atomically move and resize a window in virtual desktop physical coordinates on Windows/Linux,
/// or logical points on macOS (matching `MonitorRect` coordinate space on every OS).
pub fn set_window_frame_desktop(
    window: &WebviewWindow,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    animate_secs: Option<f64>,
) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        macos::set_window_frame_logical(window, x, y, width, height, animate_secs)
    }

    #[cfg(target_os = "windows")]
    {
        let _ = animate_secs;
        windows::set_window_frame_physical(window, x, y, width, height)
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = animate_secs;
        window
            .set_size(tauri::Size::Physical(tauri::PhysicalSize::new(
                width.round().max(1.0) as u32,
                height.round().max(1.0) as u32,
            )))
            .map_err(|e| format!("failed to set window size: {e}"))?;
        window
            .set_position(tauri::Position::Physical(tauri::PhysicalPosition::new(
                x.round() as i32,
                y.round() as i32,
            )))
            .map_err(|e| format!("failed to set window position: {e}"))?;
        Ok(())
    }
}

/// Read exact window frame `(x, y, width, height)` in top-left logical coordinates without
/// stale mixed-DPI scale division.
pub fn read_window_frame_logical(window: &WebviewWindow) -> Option<(f64, f64, f64, f64)> {
    #[cfg(target_os = "macos")]
    {
        macos::read_window_frame_logical(window)
    }

    #[cfg(not(target_os = "macos"))]
    {
        let scale = window.scale_factor().unwrap_or(1.0).max(0.5);
        let pos = window.outer_position().ok()?;
        let size = window.outer_size().ok()?;
        Some((
            pos.x as f64 / scale,
            pos.y as f64 / scale,
            size.width as f64 / scale,
            size.height as f64 / scale,
        ))
    }
}

/// Read global OS cursor position in unified virtual desktop coordinates (zero privacy permissions).
pub fn get_cursor_logical_position() -> Option<(f64, f64)> {
    #[cfg(target_os = "macos")]
    {
        macos::get_cursor_logical_position()
    }

    #[cfg(target_os = "windows")]
    {
        windows::get_cursor_logical_position()
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        None
    }
}

/// Query whether the primary mouse button is currently pressed globally (zero privacy permissions).
/// Used by the desktop pet drag loop so cross-DPI drags never get stuck or drop on pointer cancel.
pub fn is_primary_mouse_button_down() -> Option<bool> {
    #[cfg(target_os = "macos")]
    {
        macos::is_primary_mouse_button_down()
    }

    #[cfg(target_os = "windows")]
    {
        windows::is_primary_mouse_button_down()
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        None
    }
}

/// Query whether the OS session/workstation screen is currently locked (zero privacy permissions).
pub fn is_screen_locked() -> bool {
    #[cfg(target_os = "macos")]
    {
        macos::is_screen_locked()
    }

    #[cfg(target_os = "windows")]
    {
        windows::is_screen_locked()
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        false
    }
}

/// Install background-capable native hover tracking on the drawer window
/// (`NSTrackingArea` on macOS, on-demand `WM_TIMER` subclass on Windows).
pub fn install_drawer_hover_tracking(app: &AppHandle, window: &WebviewWindow) {
    #[cfg(target_os = "macos")]
    {
        macos::install_drawer_hover_tracking(app, window);
    }

    #[cfg(target_os = "windows")]
    {
        windows::install_drawer_hover_tracking(app, window);
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = (app, window);
    }
}

/// Enable or disable the on-demand Windows drawer hover timer (0 wakeups when `needed == false`).
pub fn sync_drawer_hover_tracking_active(window: &WebviewWindow, needed: bool) {
    #[cfg(target_os = "windows")]
    {
        windows::sync_drawer_hover_tracking_active(window, needed);
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = (window, needed);
    }
}

/// Trigger native alignment haptic pulse when entering the magnetic dock snap zone.
pub fn trigger_alignment_haptic() {
    #[cfg(target_os = "macos")]
    {
        macos::trigger_alignment_haptic();
    }
}

/// Discover visible third-party application windows (zero privacy permissions) for Shimeji pet
/// window-top landing and side-edge climbing.
pub fn list_visible_external_windows() -> Vec<ExternalWindowRect> {
    #[cfg(target_os = "macos")]
    {
        macos::list_visible_external_windows()
    }

    #[cfg(target_os = "windows")]
    {
        windows::list_visible_external_windows()
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        Vec::new()
    }
}

pub fn on_drawer_drag_start(window: &WebviewWindow) {
    #[cfg(target_os = "windows")]
    {
        windows::on_drawer_drag_start(window);
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = window;
    }
}

pub fn on_drawer_drag_end(window: &WebviewWindow) {
    #[cfg(target_os = "windows")]
    {
        windows::on_drawer_drag_end(window);
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = window;
    }
}

/// Sync the drawer window's taskbar / Win+D style on Windows based on both the user's
/// `show_in_dock_or_taskbar` setting and whether the drawer is currently collapsed to an edge strip.
pub fn sync_drawer_taskbar_style(
    window: &WebviewWindow,
    collapsed: bool,
    show_in_dock_or_taskbar: bool,
) {
    #[cfg(target_os = "windows")]
    {
        windows::apply_drawer_taskbar_style(window, show_in_dock_or_taskbar && !collapsed);
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = (window, collapsed, show_in_dock_or_taskbar);
    }
}

pub fn set_dock_or_taskbar_visibility(app: &AppHandle, visible: bool) {
    #[cfg(target_os = "macos")]
    {
        let policy = if visible {
            tauri::ActivationPolicy::Regular
        } else {
            tauri::ActivationPolicy::Accessory
        };
        let _ = app.set_activation_policy(policy);
    }

    #[cfg(target_os = "windows")]
    {
        let collapsed = app
            .try_state::<AppState>()
            .and_then(|s| s.drawer_state.lock().ok().map(|g| g.collapsed))
            .unwrap_or(false);
        if let Some(drawer) = app.get_webview_window("drawer") {
            windows::apply_drawer_taskbar_style(&drawer, visible && !collapsed);
        }
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        if let Some(drawer) = app.get_webview_window("drawer") {
            let _ = drawer.set_skip_taskbar(!visible);
        }
    }
}

pub fn is_content_protected_window_label(label: &str) -> bool {
    label == "drawer"
        || label.starts_with("sticky-")
        || label == "reminder-card"
        || label == "pet-hub"
        || label == "desktop-pet"
}

pub fn apply_content_protection_all(app: &AppHandle, enabled: bool) {
    for (label, window) in app.webview_windows() {
        if is_content_protected_window_label(&label) {
            let _ = window.set_content_protected(enabled);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlay_window_filters_block_system_curtains_and_keep_real_apps() {
        // Locale-independent bundleId + activationPolicy filtering (handles Chinese/localized macOS!)
        assert!(is_ignored_macos_window_process(
            Some("com.apple.notificationcenterui"),
            Some(false),
            Some("通知中心"),
        ));
        assert!(is_ignored_macos_window_process(
            Some("com.apple.controlcenter"),
            Some(false),
            Some("控制中心"),
        ));
        assert!(is_ignored_macos_window_process(
            Some("com.apple.dock"),
            Some(false),
            Some("程序坞"),
        ));
        assert!(is_ignored_macos_window_process(
            Some("com.apple.WindowManager"),
            Some(false),
            Some("WindowManager"),
        ));
        // Future unknown Apple non-regular overlay daemon is also filtered automatically
        assert!(is_ignored_macos_window_process(
            Some("com.apple.FutureOverlayAgent"),
            Some(false),
            Some("未知系统遮罩"),
        ));
        // Window Server has no NSRunningApplication (None, None) -> filtered in any locale
        assert!(is_ignored_macos_window_process(
            None,
            None,
            Some("視窗伺服器"),
        ));
        // Real localized Apple user apps (Regular policy) stay climbable!
        assert!(!is_ignored_macos_window_process(
            Some("com.apple.Terminal"),
            Some(true),
            Some("終端機"),
        ));
        assert!(!is_ignored_macos_window_process(
            Some("com.apple.finder"),
            Some(true),
            Some("訪達"),
        ));
        // Real third-party user apps stay climbable
        assert!(!is_ignored_macos_window_process(
            Some("com.stablyai.orca"),
            Some(true),
            Some("Orca"),
        ));
        assert!(!is_ignored_macos_window_process(
            Some("com.tencent.xinWeChat"),
            Some(true),
            Some("WeChat"),
        ));

        assert!(is_ignored_macos_window_owner("Control Center"));
        assert!(is_ignored_macos_window_owner("Dock"));
        assert!(!is_ignored_macos_window_owner("Google Chrome"));
        assert!(!is_ignored_macos_window_owner("Orca"));

        assert!(is_ignored_windows_overlay_class("Progman"));
        assert!(is_ignored_windows_overlay_class("WorkerW"));
        assert!(is_ignored_windows_overlay_class("Shell_TrayWnd"));
        assert!(is_ignored_windows_overlay_class("Windows.UI.Core.CoreWindow"));
        assert!(!is_ignored_windows_overlay_class("Chrome_WidgetWin_1"));
        assert!(!is_ignored_windows_overlay_class("Notepad"));
    }

    #[test]
    fn windows_translucent_skin_classification_matches_glass_skins() {
        for glass in ["auto", "windows-native", "macos-native", "aurora-glass"] {
            assert!(
                is_windows_translucent_skin(glass),
                "expected '{glass}' to enable Windows vibrancy"
            );
        }
        for opaque in [
            "creamy-puppy",
            "cloud-cat",
            "pixel-pet",
            "morandi-pastel",
            "craft-paper",
            "cyber-neon",
            "",
        ] {
            assert!(
                !is_windows_translucent_skin(opaque),
                "expected '{opaque}' to stay opaque on Windows"
            );
        }
    }

    #[test]
    fn cpu_ticks_delta_math_is_deterministic_and_handles_wraparound() {
        // Zero delta -> None
        assert_eq!(compute_cpu_ticks_delta_pct([10, 20, 30, 40], [10, 20, 30, 40]), None);

        // 50% busy: user+system+nice = 50, idle = 50
        let half = compute_cpu_ticks_delta_pct([100, 50, 200, 0], [130, 65, 250, 5]).unwrap();
        assert!((half - 50.0).abs() < 0.01, "expected 50%, got {half}");

        // 100% idle -> 0%
        let zero = compute_cpu_ticks_delta_pct([10, 10, 100, 0], [10, 10, 200, 0]).unwrap();
        assert!((zero - 0.0).abs() < 0.01, "expected 0%, got {zero}");

        // 100% busy -> 100%
        let full = compute_cpu_ticks_delta_pct([10, 10, 100, 0], [60, 60, 100, 0]).unwrap();
        assert!((full - 100.0).abs() < 0.01, "expected 100%, got {full}");

        // 32-bit unsigned counter wraparound: user +75, idle +25 -> 75%
        let wrapped =
            compute_cpu_ticks_delta_pct([u32::MAX - 24, 0, u32::MAX - 9, 0], [50, 0, 15, 0])
                .unwrap();
        assert!((wrapped - 75.0).abs() < 0.01, "expected 75% across wrap, got {wrapped}");
    }

    #[test]
    fn sample_system_metrics_smoke_returns_bounded_zero_spawn_snapshot() {
        let snap = sample_system_metrics();
        if let Some(cpu) = snap.cpu_load_pct {
            assert!(cpu.is_finite() && (0.0..=100.0).contains(&cpu));
        }
        if let Some(bat) = snap.battery_pct {
            assert!(bat <= 100);
        }
    }

    #[test]
    fn windows_pet_click_through_ex_style_preserves_flags_and_restores_cleanly() {
        const WS_EX_TOPMOST_BIT: isize = 0x0000_0008;
        let initial = WS_EX_TOPMOST_BIT | WIN32_WS_EX_APPWINDOW | WIN32_WS_EX_TOOLWINDOW;

        // Enable click-through: preserves WS_EX_TOPMOST, ensures TOOLWINDOW|NOACTIVATE,
        // clears APPWINDOW, adds LAYERED|TRANSPARENT.
        let ghost = compute_windows_pet_click_through_ex_style(initial, true, false);
        assert_ne!(ghost & WS_EX_TOPMOST_BIT, 0);
        assert_ne!(ghost & WIN32_WS_EX_TOOLWINDOW, 0);
        assert_ne!(ghost & WIN32_WS_EX_NOACTIVATE, 0);
        assert_eq!(ghost & WIN32_WS_EX_APPWINDOW, 0);
        assert_ne!(ghost & WIN32_WS_EX_LAYERED, 0);
        assert_ne!(ghost & WIN32_WS_EX_TRANSPARENT, 0);

        // Disable click-through when window was NOT originally layered: removes both bits,
        // still preserves TOPMOST | TOOLWINDOW | NOACTIVATE.
        let normal = compute_windows_pet_click_through_ex_style(ghost, false, false);
        assert_ne!(normal & WS_EX_TOPMOST_BIT, 0);
        assert_ne!(normal & WIN32_WS_EX_TOOLWINDOW, 0);
        assert_ne!(normal & WIN32_WS_EX_NOACTIVATE, 0);
        assert_eq!(normal & WIN32_WS_EX_APPWINDOW, 0);
        assert_eq!(normal & WIN32_WS_EX_LAYERED, 0);
        assert_eq!(normal & WIN32_WS_EX_TRANSPARENT, 0);

        // Disable click-through when window WAS originally layered: clears TRANSPARENT only.
        let kept_layered = compute_windows_pet_click_through_ex_style(ghost, false, true);
        assert_ne!(kept_layered & WIN32_WS_EX_LAYERED, 0);
        assert_eq!(kept_layered & WIN32_WS_EX_TRANSPARENT, 0);
        assert_ne!(kept_layered & WIN32_WS_EX_TOOLWINDOW, 0);
        assert_ne!(kept_layered & WIN32_WS_EX_NOACTIVATE, 0);
    }

    #[test]
    fn content_protection_window_filter_includes_desktop_pet() {
        assert!(is_content_protected_window_label("drawer"));
        assert!(is_content_protected_window_label("sticky-abc123"));
        assert!(is_content_protected_window_label("reminder-card"));
        assert!(is_content_protected_window_label("pet-hub"));
        assert!(is_content_protected_window_label("desktop-pet"));
        assert!(!is_content_protected_window_label("unknown-window"));
    }

    #[test]
    fn windows_drawer_taskbar_ex_style_toggles_toolwindow_and_appwindow_cleanly() {
        const WS_EX_TOPMOST_BIT: isize = 0x0000_0008;
        let initial = WS_EX_TOPMOST_BIT | WIN32_WS_EX_APPWINDOW;

        let hidden = compute_windows_drawer_taskbar_ex_style(initial, false);
        assert_ne!(hidden & WS_EX_TOPMOST_BIT, 0);
        assert_ne!(hidden & WIN32_WS_EX_TOOLWINDOW, 0);
        assert_eq!(hidden & WIN32_WS_EX_APPWINDOW, 0);

        let restored = compute_windows_drawer_taskbar_ex_style(hidden, true);
        assert_ne!(restored & WS_EX_TOPMOST_BIT, 0);
        assert_ne!(restored & WIN32_WS_EX_APPWINDOW, 0);
        assert_eq!(restored & WIN32_WS_EX_TOOLWINDOW, 0);
    }

    #[test]
    fn drawer_hover_probe_applies_2px_edge_tolerance_only_when_collapsed_docked() {
        let right_strip = (1914, 200, 1920, 336);
        // Inside strip
        assert_eq!(
            compute_drawer_hover_probe_point((1919, 250), right_strip, true),
            Some((1919, 250))
        );
        // 1px and 2px outside right edge clamp back into strip for occlusion probing
        assert_eq!(
            compute_drawer_hover_probe_point((1920, 250), right_strip, true),
            Some((1919, 250))
        );
        assert_eq!(
            compute_drawer_hover_probe_point((1921, 250), right_strip, true),
            Some((1919, 250))
        );
        // 3px outside rejected
        assert_eq!(
            compute_drawer_hover_probe_point((1922, 250), right_strip, true),
            None
        );

        let left_strip = (1, 200, 7, 336);
        // Flush at monitor.left (x=0) with 1px gap hits and clamps to strip.left (1)
        assert_eq!(
            compute_drawer_hover_probe_point((0, 250), left_strip, true),
            Some((1, 250))
        );
        // Outside vertical bounds rejected
        assert_eq!(
            compute_drawer_hover_probe_point((0, 199), left_strip, true),
            None
        );
        assert_eq!(
            compute_drawer_hover_probe_point((0, 336), left_strip, true),
            None
        );

        // Expanded (not collapsed_docked) uses strict rect without 2px tolerance
        assert_eq!(
            compute_drawer_hover_probe_point((0, 250), left_strip, false),
            None
        );
        assert_eq!(
            compute_drawer_hover_probe_point((1, 250), left_strip, false),
            Some((1, 250))
        );
    }

    #[test]
    fn windows_sticky_click_through_ex_style_keeps_focusable_and_restores_layered_state() {
        const WS_EX_TOPMOST_BIT: isize = 0x0000_0008;
        let initial = WS_EX_TOPMOST_BIT | WIN32_WS_EX_APPWINDOW;

        let enabled = compute_windows_sticky_click_through_ex_style(initial, true, false);
        assert_ne!(enabled & WIN32_WS_EX_TOOLWINDOW, 0);
        assert_eq!(enabled & WIN32_WS_EX_APPWINDOW, 0);
        assert_ne!(enabled & WIN32_WS_EX_LAYERED, 0);
        assert_ne!(enabled & WIN32_WS_EX_TRANSPARENT, 0);
        assert_eq!(
            enabled & WIN32_WS_EX_NOACTIVATE,
            0,
            "sticky windows must not force WS_EX_NOACTIVATE"
        );

        let disabled_no_layered =
            compute_windows_sticky_click_through_ex_style(enabled, false, false);
        assert_eq!(disabled_no_layered & WIN32_WS_EX_TRANSPARENT, 0);
        assert_eq!(disabled_no_layered & WIN32_WS_EX_LAYERED, 0);
        assert_ne!(disabled_no_layered & WIN32_WS_EX_TOOLWINDOW, 0);

        let disabled_keep_layered =
            compute_windows_sticky_click_through_ex_style(enabled, false, true);
        assert_eq!(disabled_keep_layered & WIN32_WS_EX_TRANSPARENT, 0);
        assert_ne!(disabled_keep_layered & WIN32_WS_EX_LAYERED, 0);
    }

    #[test]
    fn windows_hover_poll_backs_off_when_stationary_and_rechecks_occlusion_and_rect_changes() {
        use std::time::{Duration, Instant};

        let rect = Some((100, 100, 380, 400));
        let t0 = Instant::now();
        let mut poll = WindowsHoverPollState::new(t0);

        // 1. Cursor moves into window -> immediate probe + 80ms fast poll
        let d_enter = poll.evaluate(t0, (200, 200), rect, true, false, false);
        assert_eq!(
            d_enter,
            WindowsHoverPollDecision {
                should_probe: true,
                target_interval_ms: WINDOWS_HOVER_FAST_POLL_MS,
            }
        );

        // 2. Stationary OVER window (< 800ms): no probe yet, still 80ms before 2s backoff
        let d_wait = poll.evaluate(
            t0 + Duration::from_millis(400),
            (200, 200),
            rect,
            true,
            true,
            false,
        );
        assert_eq!(
            d_wait,
            WindowsHoverPollDecision {
                should_probe: false,
                target_interval_ms: WINDOWS_HOVER_FAST_POLL_MS,
            }
        );

        // 3. Stationary OVER window at 800ms -> low-frequency occlusion recheck fires
        let d_recheck_1 = poll.evaluate(
            t0 + Duration::from_millis(800),
            (200, 200),
            rect,
            true,
            true,
            false,
        );
        assert_eq!(
            d_recheck_1,
            WindowsHoverPollDecision {
                should_probe: true,
                target_interval_ms: WINDOWS_HOVER_FAST_POLL_MS,
            }
        );

        // 4. Stationary OVER window at >= 2s -> backs off to 400ms idle poll (no longer stuck at 80ms!)
        let d_backoff = poll.evaluate(
            t0 + Duration::from_millis(2_000),
            (200, 200),
            rect,
            true,
            true,
            false,
        );
        assert_eq!(
            d_backoff,
            WindowsHoverPollDecision {
                should_probe: true, // 2000 - 800 = 1200ms >= 800ms
                target_interval_ms: WINDOWS_HOVER_IDLE_POLL_MS,
            }
        );

        // 5. Next idle tick 400ms later (2400ms): stays 400ms, skips probe (< 800ms since 2000ms)
        let d_idle_skip = poll.evaluate(
            t0 + Duration::from_millis(2_400),
            (200, 200),
            rect,
            true,
            true,
            false,
        );
        assert_eq!(
            d_idle_skip,
            WindowsHoverPollDecision {
                should_probe: false,
                target_interval_ms: WINDOWS_HOVER_IDLE_POLL_MS,
            }
        );

        // 6. Stationary occluded over window rect (currently_hovered=false, cursor_in_rect=true)
        //    at 2800ms -> still rechecks occlusion so uncovering via Alt+Tab is detected!
        let d_occluded_recheck = poll.evaluate(
            t0 + Duration::from_millis(2_800),
            (200, 200),
            rect,
            true,
            false,
            false,
        );
        assert_eq!(
            d_occluded_recheck,
            WindowsHoverPollDecision {
                should_probe: true,
                target_interval_ms: WINDOWS_HOVER_IDLE_POLL_MS,
            }
        );

        // 7. Window moves/resizes under stationary cursor -> immediate re-probe even within 800ms
        let moved_rect = Some((120, 100, 400, 400));
        let d_rect_change = poll.evaluate(
            t0 + Duration::from_millis(2_900),
            (200, 200),
            moved_rect,
            true,
            true,
            false,
        );
        assert_eq!(
            d_rect_change,
            WindowsHoverPollDecision {
                should_probe: true,
                target_interval_ms: WINDOWS_HOVER_IDLE_POLL_MS,
            }
        );

        // 8. Cursor moves out of window -> immediate leave probe + switches back to 80ms fast poll
        let d_leave = poll.evaluate(
            t0 + Duration::from_millis(3_100),
            (50, 50),
            moved_rect,
            false,
            true,
            false,
        );
        assert_eq!(
            d_leave,
            WindowsHoverPollDecision {
                should_probe: true,
                target_interval_ms: WINDOWS_HOVER_FAST_POLL_MS,
            }
        );

        // 9. Moving elsewhere outside window while not hovered -> 80ms fast poll, ZERO WindowFromPoint
        let d_outside_move = poll.evaluate(
            t0 + Duration::from_millis(3_200),
            (40, 40),
            moved_rect,
            false,
            false,
            false,
        );
        assert_eq!(
            d_outside_move,
            WindowsHoverPollDecision {
                should_probe: false,
                target_interval_ms: WINDOWS_HOVER_FAST_POLL_MS,
            }
        );

        // 10. Stationary outside window after 2s -> 400ms idle poll, ZERO WindowFromPoint forever
        let d_outside_idle = poll.evaluate(
            t0 + Duration::from_millis(6_000),
            (40, 40),
            moved_rect,
            false,
            false,
            false,
        );
        assert_eq!(
            d_outside_idle,
            WindowsHoverPollDecision {
                should_probe: false,
                target_interval_ms: WINDOWS_HOVER_IDLE_POLL_MS,
            }
        );

        assert!(point_in_windows_rect((100, 100), (100, 100, 380, 400)));
        assert!(!point_in_windows_rect((380, 100), (100, 100, 380, 400)));
        assert!(!point_in_windows_rect((100, 400), (100, 100, 380, 400)));
    }
}
