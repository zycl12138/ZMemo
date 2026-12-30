//! Event-driven foreground application observer & on-demand running app enumeration
//! for Wave 2 #5 (app-bound sticky auto show/hide). Zero polling, zero extra threads,
//! 0% idle CPU when no open sticky is bound to an app.

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

use tauri::AppHandle;

use crate::db::RunningAppDto;

static OBSERVER_ACTIVE: AtomicBool = AtomicBool::new(false);

/// Most recently activated external application `(normalized_app_id, display_name)`.
/// Updated only on OS foreground change events (never polled), preserving the last
/// external app when the user clicks ZMemo's own drawer or stickies.
fn last_external_app_slot() -> &'static Mutex<Option<(String, String)>> {
    static SLOT: OnceLock<Mutex<Option<(String, String)>>> = OnceLock::new();
    SLOT.get_or_init(|| Mutex::new(None))
}

#[cfg(any(target_os = "macos", target_os = "windows", test))]
fn record_last_external_app(app_id: &str, app_name: &str) {
    let normalized = normalize_app_id(app_id);
    if normalized.is_empty() {
        return;
    }
    let display = app_name.trim();
    let final_name = if display.is_empty() {
        normalized.clone()
    } else {
        display.to_string()
    };
    if let Ok(mut guard) = last_external_app_slot().lock() {
        *guard = Some((normalized, final_name));
    }
}

fn read_last_external_app_id() -> Option<String> {
    last_external_app_slot()
        .lock()
        .ok()
        .and_then(|guard| guard.as_ref().map(|(id, _)| id.clone()))
}

/// Normalize an application identifier (macOS bundle identifier or Windows exe basename)
/// by trimming whitespace and lowercasing for case-insensitive matching.
pub fn normalize_app_id(raw: &str) -> String {
    raw.trim().to_lowercase()
}

/// Returns `true` when both `bound_app_id` and `active_app_id` are non-empty and match
/// after normalization.
pub fn matches_bound_app(bound_app_id: Option<&str>, active_app_id: Option<&str>) -> bool {
    let Some(bound) = bound_app_id.map(normalize_app_id).filter(|s| !s.is_empty()) else {
        return false;
    };
    let Some(active) = active_app_id
        .map(normalize_app_id)
        .filter(|s| !s.is_empty())
    else {
        return false;
    };
    bound == active
}

/// Returns `true` when the given process belongs to ZMemo itself (by PID, macOS bundle ID,
/// or Windows executable name).
pub fn is_self_app(pid: u32, bundle_or_exe: Option<&str>) -> bool {
    if pid != 0 && pid == std::process::id() {
        return true;
    }
    if let Some(raw) = bundle_or_exe {
        let norm = normalize_app_id(raw);
        if norm.starts_with("com.zmemo.desktop") || norm == "zmemo.exe" || norm == "zmemo" {
            return true;
        }
    }
    false
}

/// Extract the final executable basename from a Windows full image path.
pub fn extract_windows_exe_basename(full_path: &str) -> Option<String> {
    let trimmed = full_path.trim();
    if trimmed.is_empty() {
        return None;
    }
    trimmed
        .rsplit(['\\', '/'])
        .next()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
}

/// Map a Windows executable basename (e.g. `Code.exe`) to a user-friendly display name.
pub fn friendly_windows_app_name(exe_basename: &str) -> String {
    let trimmed = exe_basename.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let lower = trimmed.to_ascii_lowercase();
    match lower.as_str() {
        "code.exe" => "VS Code".to_string(),
        "code - insiders.exe" => "VS Code Insiders".to_string(),
        "cursor.exe" => "Cursor".to_string(),
        "windowsterminal.exe" | "wt.exe" => "Windows Terminal".to_string(),
        "msedge.exe" => "Microsoft Edge".to_string(),
        "chrome.exe" => "Google Chrome".to_string(),
        "firefox.exe" => "Firefox".to_string(),
        "notepad.exe" => "Notepad".to_string(),
        "notepad++.exe" => "Notepad++".to_string(),
        "explorer.exe" => "File Explorer".to_string(),
        "wechat.exe" | "weixin.exe" => "WeChat".to_string(),
        "dingtalk.exe" => "DingTalk".to_string(),
        "feishu.exe" | "lark.exe" => "Feishu".to_string(),
        "slack.exe" => "Slack".to_string(),
        "discord.exe" => "Discord".to_string(),
        "notion.exe" => "Notion".to_string(),
        "obsidian.exe" => "Obsidian".to_string(),
        "idea64.exe" => "IntelliJ IDEA".to_string(),
        "webstorm64.exe" => "WebStorm".to_string(),
        "pycharm64.exe" => "PyCharm".to_string(),
        "powershell.exe" | "pwsh.exe" => "PowerShell".to_string(),
        "cmd.exe" => "Command Prompt".to_string(),
        _ => {
            if lower.ends_with(".exe") && trimmed.len() > 4 {
                trimmed[..trimmed.len() - 4].to_string()
            } else {
                trimmed.to_string()
            }
        }
    }
}

/// Deduplicate running applications by normalized `app_id`, optionally placing `recent_app_id`
/// first with `is_recent = true` and sorting remaining entries alphabetically by display name.
pub fn dedup_and_order_running_apps(
    apps: Vec<(String, String)>,
    recent_app_id: Option<&str>,
    sort_remaining_by_name: bool,
) -> Vec<RunningAppDto> {
    let recent_norm = recent_app_id
        .map(normalize_app_id)
        .filter(|s| !s.is_empty());
    let mut seen = HashSet::new();
    let mut recent_entry: Option<RunningAppDto> = None;
    let mut others: Vec<RunningAppDto> = Vec::new();

    for (raw_id, raw_name) in apps {
        let app_id = normalize_app_id(&raw_id);
        if app_id.is_empty() || !seen.insert(app_id.clone()) {
            continue;
        }
        let app_name = {
            let trimmed = raw_name.trim();
            if trimmed.is_empty() {
                app_id.clone()
            } else {
                trimmed.to_string()
            }
        };

        let is_recent = recent_norm.as_deref() == Some(app_id.as_str());
        let dto = RunningAppDto {
            app_id,
            app_name,
            is_recent,
        };
        if is_recent {
            recent_entry = Some(dto);
        } else {
            others.push(dto);
        }
    }

    if sort_remaining_by_name {
        others.sort_by(|a, b| {
            a.app_name
                .to_lowercase()
                .cmp(&b.app_name.to_lowercase())
                .then_with(|| a.app_id.cmp(&b.app_id))
        });
    }

    let mut result = Vec::with_capacity(others.len() + usize::from(recent_entry.is_some()));
    if let Some(recent) = recent_entry {
        result.push(recent);
    } else if !sort_remaining_by_name && recent_norm.is_none() {
        // Z-order lists without an explicit recent ID mark the topmost visible app as recent.
        if let Some(first) = others.first_mut() {
            first.is_recent = true;
        }
    }
    result.extend(others);
    result
}

// ============================================================================
// macOS Implementation (reuses existing NSWorkspaceDidActivateApplicationNotification)
// ============================================================================

#[cfg(target_os = "macos")]
mod imp {
    use super::*;
    use objc2_app_kit::{NSApplicationActivationPolicy, NSRunningApplication, NSWorkspace};

    fn extract_external_regular_app(app: &NSRunningApplication) -> Option<(String, String)> {
        if app.activationPolicy() != NSApplicationActivationPolicy::Regular {
            return None;
        }
        let raw_pid = app.processIdentifier();
        let pid = if raw_pid > 0 { raw_pid as u32 } else { 0 };
        let bundle_id = app.bundleIdentifier().map(|s| s.to_string())?;
        if bundle_id.trim().is_empty() {
            return None;
        }
        if is_self_app(pid, Some(&bundle_id)) {
            return None;
        }
        let localized_name = app.localizedName().map(|s| s.to_string());
        if crate::platform::is_ignored_macos_window_process(
            Some(&bundle_id),
            Some(true),
            localized_name.as_deref(),
        ) {
            return None;
        }
        let app_id = normalize_app_id(&bundle_id);
        let app_name = localized_name
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or(bundle_id);
        Some((app_id, app_name))
    }

    pub fn handle_macos_app_activated(app: &AppHandle) {
        let Some(frontmost) = NSWorkspace::sharedWorkspace().frontmostApplication() else {
            return;
        };
        let Some((app_id, app_name)) = extract_external_regular_app(&frontmost) else {
            // Self-activation (ZMemo drawer/sticky) or non-regular OS helper: keep last external app.
            return;
        };

        record_last_external_app(&app_id, &app_name);

        if OBSERVER_ACTIVE.load(Ordering::Acquire) {
            crate::window::sticky::on_foreground_app_changed(app, &app_id);
        }
    }

    pub fn list_running_apps() -> Vec<RunningAppDto> {
        let running = NSWorkspace::sharedWorkspace().runningApplications();
        let count = running.count();
        let mut collected = Vec::with_capacity(count);
        for idx in 0..count {
            let app = running.objectAtIndex(idx);
            if let Some(entry) = extract_external_regular_app(&app) {
                collected.push(entry);
            }
        }
        let recent_id = current_external_app_id();
        dedup_and_order_running_apps(collected, recent_id.as_deref(), true)
    }

    pub fn current_external_app_id() -> Option<String> {
        if let Some(cached) = read_last_external_app_id() {
            return Some(cached);
        }
        let frontmost = NSWorkspace::sharedWorkspace().frontmostApplication()?;
        let (app_id, app_name) = extract_external_regular_app(&frontmost)?;
        record_last_external_app(&app_id, &app_name);
        Some(app_id)
    }

    pub fn sync_observer(_app: &AppHandle, enabled: bool) {
        OBSERVER_ACTIVE.store(enabled, Ordering::Release);
    }

    pub fn stop_observer() {
        OBSERVER_ACTIVE.store(false, Ordering::Release);
    }
}

// ============================================================================
// Windows Implementation (on-demand EnumWindows + SetWinEventHook on UI thread)
// ============================================================================

#[cfg(target_os = "windows")]
mod imp {
    use super::*;
    use std::mem::size_of;
    use windows_sys::Win32::Foundation::{CloseHandle, BOOL, HWND, LPARAM, RECT};
    use windows_sys::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
    use windows_sys::Win32::System::Threading::{
        GetCurrentThreadId, OpenProcess, QueryFullProcessImageNameW,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows_sys::Win32::UI::Accessibility::{
        SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetClassNameW, GetForegroundWindow, GetWindowRect, GetWindowThreadProcessId,
        IsWindowVisible, EVENT_SYSTEM_FOREGROUND, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS,
    };

    #[derive(Default)]
    struct WinHookState {
        hook: usize,
        hook_thread_id: u32,
        app: Option<AppHandle>,
    }

    fn win_hook_state() -> &'static Mutex<WinHookState> {
        static STATE: OnceLock<Mutex<WinHookState>> = OnceLock::new();
        STATE.get_or_init(|| Mutex::new(WinHookState::default()))
    }

    unsafe fn read_window_class_name(hwnd: HWND) -> String {
        let mut buf = [0u16; 256];
        let len = GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
        if len <= 0 {
            return String::new();
        }
        String::from_utf16_lossy(&buf[..len as usize])
    }

    unsafe fn is_window_cloaked(hwnd: HWND) -> bool {
        let mut cloaked: u32 = 0;
        let hr = DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED as u32,
            (&mut cloaked as *mut u32).cast(),
            size_of::<u32>() as u32,
        );
        hr == 0 && cloaked != 0
    }

    unsafe fn query_process_exe_basename(pid: u32) -> Option<String> {
        if pid == 0 {
            return None;
        }
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return None;
        }
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut len) != 0;
        let _ = CloseHandle(handle);
        if !ok || len == 0 {
            return None;
        }
        let full_path = String::from_utf16_lossy(&buf[..len as usize]);
        extract_windows_exe_basename(&full_path)
    }

    unsafe fn extract_external_app_from_hwnd(hwnd: HWND) -> Option<(String, String)> {
        if hwnd.is_null() {
            return None;
        }
        let class_name = read_window_class_name(hwnd);
        if crate::platform::is_ignored_windows_overlay_class(&class_name) {
            return None;
        }
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == 0 || is_self_app(pid, None) {
            return None;
        }
        let exe_basename = query_process_exe_basename(pid)?;
        if is_self_app(pid, Some(&exe_basename)) {
            return None;
        }
        let app_id = normalize_app_id(&exe_basename);
        let app_name = friendly_windows_app_name(&exe_basename);
        Some((app_id, app_name))
    }

    unsafe extern "system" fn win_foreground_event_proc(
        _hook: HWINEVENTHOOK,
        event: u32,
        hwnd: HWND,
        _id_object: i32,
        _id_child: i32,
        _event_thread: u32,
        _event_time: u32,
    ) {
        if event != EVENT_SYSTEM_FOREGROUND || hwnd.is_null() {
            return;
        }
        let Some((app_id, app_name)) = extract_external_app_from_hwnd(hwnd) else {
            return;
        };
        record_last_external_app(&app_id, &app_name);

        if !OBSERVER_ACTIVE.load(Ordering::Acquire) {
            return;
        }
        let app = win_hook_state()
            .lock()
            .ok()
            .and_then(|guard| guard.app.clone());
        if let Some(app_handle) = app {
            crate::window::sticky::on_foreground_app_changed(&app_handle, &app_id);
        }
    }

    pub fn list_running_apps() -> Vec<RunningAppDto> {
        struct EnumCtx {
            apps: Vec<(String, String)>,
        }

        unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
            if IsWindowVisible(hwnd) == 0 || is_window_cloaked(hwnd) {
                return 1;
            }
            let mut rect = RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            };
            if GetWindowRect(hwnd, &mut rect) == 0 {
                return 1;
            }
            let width = rect.right - rect.left;
            let height = rect.bottom - rect.top;
            if width < 80 || height < 60 {
                return 1;
            }
            if let Some(entry) = extract_external_app_from_hwnd(hwnd) {
                let ctx = &mut *(lparam as *mut EnumCtx);
                ctx.apps.push(entry);
            }
            1
        }

        let mut ctx = EnumCtx { apps: Vec::new() };
        // SAFETY: `EnumWindows` executes `enum_proc` synchronously on this stack frame before
        // returning, so `&mut ctx` remains valid for the entire enumeration.
        unsafe {
            let _ = EnumWindows(Some(enum_proc), (&mut ctx as *mut EnumCtx) as LPARAM);
        }

        // `EnumWindows` returns top-level windows in Z-order (front-to-back), so the first
        // non-ZMemo visible regular window is naturally the most recently used external app.
        dedup_and_order_running_apps(ctx.apps, None, false)
    }

    pub fn current_external_app_id() -> Option<String> {
        if let Some(cached) = read_last_external_app_id() {
            return Some(cached);
        }
        // SAFETY: `GetForegroundWindow` returns either null or the current foreground HWND.
        let hwnd = unsafe { GetForegroundWindow() };
        let (app_id, app_name) = unsafe { extract_external_app_from_hwnd(hwnd)? };
        record_last_external_app(&app_id, &app_name);
        Some(app_id)
    }

    pub fn sync_observer(app: &AppHandle, enabled: bool) {
        OBSERVER_ACTIVE.store(enabled, Ordering::Release);
        let app_handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            let want_enabled = OBSERVER_ACTIVE.load(Ordering::Acquire);
            if want_enabled {
                let already_hooked = win_hook_state()
                    .lock()
                    .map(|s| s.hook != 0)
                    .unwrap_or(false);
                if already_hooked {
                    if let Ok(mut guard) = win_hook_state().lock() {
                        guard.app = Some(app_handle);
                    }
                    return;
                }
                // SAFETY: Installed on the Tauri/Win32 main UI thread with an active message pump;
                // `WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS` delivers events out-of-context
                // without injecting DLLs or spawning extra threads.
                let hook = unsafe {
                    SetWinEventHook(
                        EVENT_SYSTEM_FOREGROUND,
                        EVENT_SYSTEM_FOREGROUND,
                        std::ptr::null_mut(),
                        Some(win_foreground_event_proc),
                        0,
                        0,
                        WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
                    )
                };
                if !hook.is_null() {
                    let tid = unsafe { GetCurrentThreadId() };
                    if let Ok(mut guard) = win_hook_state().lock() {
                        guard.hook = hook as usize;
                        guard.hook_thread_id = tid;
                        guard.app = Some(app_handle);
                    } else {
                        unsafe {
                            let _ = UnhookWinEvent(hook);
                        }
                    }
                } else {
                    crate::diagnostics::record_log(
                        "WARN",
                        "sticky",
                        "failed to install SetWinEventHook for app-bound stickies",
                    );
                }
            } else {
                let old_hook = win_hook_state().lock().ok().and_then(|mut guard| {
                    let h = guard.hook;
                    guard.hook = 0;
                    guard.hook_thread_id = 0;
                    guard.app = None;
                    (h != 0).then_some(h)
                });
                if let Some(h) = old_hook {
                    unsafe {
                        let _ = UnhookWinEvent(h as HWINEVENTHOOK);
                    }
                }
            }
        });
    }

    pub fn stop_observer() {
        OBSERVER_ACTIVE.store(false, Ordering::Release);
        let taken = win_hook_state().lock().ok().and_then(|mut guard| {
            let h = guard.hook;
            let tid = guard.hook_thread_id;
            let app = guard.app.take();
            guard.hook = 0;
            guard.hook_thread_id = 0;
            (h != 0).then_some((h, tid, app))
        });
        let Some((hook, hook_tid, app_opt)) = taken else {
            return;
        };
        let cur_tid = unsafe { GetCurrentThreadId() };
        if cur_tid == hook_tid || app_opt.is_none() {
            unsafe {
                let _ = UnhookWinEvent(hook as HWINEVENTHOOK);
            }
        } else if let Some(app) = app_opt {
            let _ = app.run_on_main_thread(move || unsafe {
                let _ = UnhookWinEvent(hook as HWINEVENTHOOK);
            });
        }
    }
}

// ============================================================================
// Other OS Fallback
// ============================================================================

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
mod imp {
    use super::*;

    pub fn list_running_apps() -> Vec<RunningAppDto> {
        Vec::new()
    }

    pub fn current_external_app_id() -> Option<String> {
        read_last_external_app_id()
    }

    pub fn sync_observer(_app: &AppHandle, enabled: bool) {
        OBSERVER_ACTIVE.store(enabled, Ordering::Release);
    }

    pub fn stop_observer() {
        OBSERVER_ACTIVE.store(false, Ordering::Release);
    }
}

#[cfg(target_os = "macos")]
pub fn handle_macos_app_activated(app: &AppHandle) {
    imp::handle_macos_app_activated(app);
}

pub fn list_running_apps() -> Vec<RunningAppDto> {
    imp::list_running_apps()
}

pub fn sync_observer(app: &AppHandle, enabled: bool) {
    imp::sync_observer(app, enabled);
}

pub fn stop_observer() {
    imp::stop_observer();
}

pub fn current_external_app_id() -> Option<String> {
    imp::current_external_app_id()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_and_match_bound_app_is_case_and_whitespace_insensitive() {
        assert_eq!(normalize_app_id("  com.microsoft.VSCode \n"), "com.microsoft.vscode");
        assert_eq!(normalize_app_id("  Code.EXE "), "code.exe");

        assert!(matches_bound_app(
            Some("com.microsoft.VSCode"),
            Some("com.microsoft.vscode")
        ));
        assert!(matches_bound_app(Some("  Code.exe "), Some("CODE.EXE")));
        assert!(!matches_bound_app(Some("code.exe"), Some("chrome.exe")));
        assert!(!matches_bound_app(None, Some("code.exe")));
        assert!(!matches_bound_app(Some("code.exe"), None));
        assert!(!matches_bound_app(Some("   "), Some("   ")));
    }

    #[test]
    fn is_self_app_detects_own_pid_bundle_id_and_windows_exe() {
        assert!(is_self_app(std::process::id(), None));
        assert!(is_self_app(0, Some("com.zmemo.desktop")));
        assert!(is_self_app(0, Some("  COM.ZMEMO.DESKTOP.dev ")));
        assert!(is_self_app(0, Some("ZMemo.exe")));
        assert!(is_self_app(0, Some("zmemo")));
        assert!(!is_self_app(0, Some("com.microsoft.VSCode")));
        assert!(!is_self_app(0, Some("code.exe")));
        assert!(!is_self_app(0, None));
    }

    #[test]
    fn windows_exe_basename_and_friendly_name_mapping_work() {
        assert_eq!(
            extract_windows_exe_basename(r"C:\Users\dev\AppData\Local\Programs\Microsoft VS Code\Code.exe"),
            Some("Code.exe".to_string())
        );
        assert_eq!(
            extract_windows_exe_basename("  /usr/bin/foo.exe  "),
            Some("foo.exe".to_string())
        );
        assert_eq!(extract_windows_exe_basename("   "), None);

        assert_eq!(friendly_windows_app_name("Code.exe"), "VS Code");
        assert_eq!(friendly_windows_app_name("WindowsTerminal.exe"), "Windows Terminal");
        assert_eq!(friendly_windows_app_name("msedge.exe"), "Microsoft Edge");
        assert_eq!(friendly_windows_app_name("CHROME.EXE"), "Google Chrome");
        assert_eq!(friendly_windows_app_name("notepad.exe"), "Notepad");
        assert_eq!(friendly_windows_app_name("MyTool.EXE"), "MyTool");
        assert_eq!(friendly_windows_app_name("CustomBin"), "CustomBin");
    }

    #[test]
    fn dedup_and_order_running_apps_places_recent_first_and_sorts_others_when_requested() {
        let raw = vec![
            ("com.google.Chrome".into(), "Google Chrome".into()),
            ("com.apple.Terminal".into(), "Terminal".into()),
            ("com.microsoft.VSCode".into(), "Visual Studio Code".into()),
            ("com.google.chrome".into(), "Google Chrome Duplicate".into()),
            ("   ".into(), "Empty".into()),
        ];

        // macOS style: recent first, remaining alphabetically sorted
        let mac_ordered = dedup_and_order_running_apps(raw.clone(), Some("com.microsoft.vscode"), true);
        assert_eq!(mac_ordered.len(), 3);
        assert_eq!(mac_ordered[0].app_id, "com.microsoft.vscode");
        assert!(mac_ordered[0].is_recent);
        assert_eq!(mac_ordered[1].app_name, "Google Chrome");
        assert!(!mac_ordered[1].is_recent);
        assert_eq!(mac_ordered[2].app_name, "Terminal");
        assert!(!mac_ordered[2].is_recent);

        // Windows Z-order style: preserves Z-order and marks topmost visible window as recent
        let win_ordered = dedup_and_order_running_apps(
            vec![
                ("Code.exe".into(), "VS Code".into()),
                ("chrome.exe".into(), "Google Chrome".into()),
                ("code.exe".into(), "VS Code".into()),
                ("notepad.exe".into(), "Notepad".into()),
            ],
            None,
            false,
        );
        assert_eq!(win_ordered.len(), 3);
        assert_eq!(win_ordered[0].app_id, "code.exe");
        assert!(win_ordered[0].is_recent);
        assert_eq!(win_ordered[1].app_id, "chrome.exe");
        assert!(!win_ordered[1].is_recent);
        assert_eq!(win_ordered[2].app_id, "notepad.exe");
        assert!(!win_ordered[2].is_recent);
    }
}
