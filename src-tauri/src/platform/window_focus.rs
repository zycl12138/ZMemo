//! Native window activation for Wave 2 #1 (Agent hook click-to-jump).
//! Zero polling, zero background threads, zero Automation/Accessibility permission prompts.

use crate::db::HookJumpResultDto;

#[derive(Debug, Clone, Default)]
pub struct WindowFocusTarget {
    pub agent_id: String,
    pub label: String,
    pub source_app: Option<String>,
    pub source_bundle_id: Option<String>,
    pub source_cwd: Option<String>,
    pub source_pid: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FallbackHints {
    pub app_names: Vec<&'static str>,
    pub bundle_ids: Vec<&'static str>,
    pub exe_names: Vec<&'static str>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FocusWindowCandidate {
    pub pid: u32,
    /// macOS `bundleIdentifier` or Windows executable basename (e.g. `"Code.exe"`).
    pub bundle_id: Option<String>,
    /// macOS `.app` bundle filesystem path (from `NSRunningApplication.bundleURL`), if available.
    pub bundle_path: Option<String>,
    /// macOS `localizedName` or Windows executable stem / friendly app name.
    pub app_name: Option<String>,
    /// Optional top-level window title (used to disambiguate multi-window IDEs/terminals by cwd).
    pub title: Option<String>,
    /// On macOS, `true` only for `NSApplicationActivationPolicy::Regular` apps.
    pub is_regular_app: bool,
    pub is_minimized: bool,
}

fn normalize_token(raw: &str) -> String {
    raw.trim().to_ascii_lowercase()
}

fn strip_exe_suffix(raw: &str) -> &str {
    let trimmed = raw.trim();
    if trimmed.len() > 4 && trimmed[trimmed.len() - 4..].eq_ignore_ascii_case(".exe") {
        &trimmed[..trimmed.len() - 4]
    } else {
        trimmed
    }
}

fn extract_bundle_app_stem(bundle_path: Option<&str>) -> Option<&str> {
    let raw = bundle_path?.trim().trim_end_matches(['/', '\\']);
    if raw.is_empty() {
        return None;
    }
    let leaf = raw.rsplit(['/', '\\']).next()?.trim();
    if leaf.is_empty() {
        return None;
    }
    let stem = if leaf.len() > 4 && leaf[leaf.len() - 4..].eq_ignore_ascii_case(".app") {
        &leaf[..leaf.len() - 4]
    } else {
        leaf
    };
    let stem = stem.trim();
    if stem.is_empty() {
        None
    } else {
        Some(stem)
    }
}

/// Build `/usr/bin/open` arguments to bring a macOS app to the foreground via LaunchServices.
/// Intentionally omits `-g` so macOS 14+ activates the app, unminimizes its windows, and switches
/// Spaces without requiring Accessibility or Automation permissions.
pub fn build_macos_open_args(
    bundle_path: Option<&str>,
    bundle_id: Option<&str>,
) -> Option<Vec<String>> {
    if let Some(path) = bundle_path.map(str::trim).filter(|s| !s.is_empty()) {
        return Some(vec![path.to_string()]);
    }
    if let Some(bid) = bundle_id.map(str::trim).filter(|s| !s.is_empty()) {
        return Some(vec!["-b".to_string(), bid.to_string()]);
    }
    None
}

fn is_self_identity(
    candidate: &FocusWindowCandidate,
    self_pid: u32,
    self_bundle_id: Option<&str>,
) -> bool {
    if candidate.pid == 0 || (self_pid != 0 && candidate.pid == self_pid) {
        return true;
    }
    if let (Some(sb), Some(cb)) = (
        self_bundle_id.map(str::trim).filter(|s| !s.is_empty()),
        candidate.bundle_id.as_deref().map(str::trim),
    ) {
        if cb.eq_ignore_ascii_case(sb) {
            return true;
        }
    }
    if let Some(cb) = candidate.bundle_id.as_deref().map(normalize_token) {
        if cb == "com.zmemo.app" || cb == "zmemo.exe" || cb == "zmemo" {
            return true;
        }
    }
    if let Some(name) = candidate.app_name.as_deref().map(normalize_token) {
        if name == "zmemo" || name == "zmemo.exe" {
            return true;
        }
    }
    if let Some(stem) = extract_bundle_app_stem(candidate.bundle_path.as_deref()).map(normalize_token) {
        if stem == "zmemo" {
            return true;
        }
    }
    false
}

/// Extract the leaf workspace folder name from a POSIX or Windows `source_cwd` path.
pub fn extract_cwd_leaf(cwd: Option<&str>) -> Option<String> {
    let raw = cwd?.trim();
    if raw.is_empty() {
        return None;
    }
    let trimmed = raw.trim_end_matches(['/', '\\']);
    if trimmed.is_empty() {
        return None;
    }
    let leaf = trimmed
        .rsplit(['/', '\\'])
        .next()
        .map(str::trim)
        .unwrap_or("");
    if leaf.is_empty() || leaf == "." || leaf == ".." || leaf.ends_with(':') {
        return None;
    }
    Some(leaf.to_string())
}

/// Map well-known friendly app names to canonical macOS bundle IDs / Windows exe names
/// so localized OS display names (e.g. macOS "终端" vs `source_app = "Terminal"`) still match.
fn known_aliases_for_app_name(app_name: &str) -> (&'static [&'static str], &'static [&'static str]) {
    match app_name.trim().to_ascii_lowercase().as_str() {
        "terminal" | "apple_terminal" => (&["com.apple.terminal"], &["windowsterminal.exe"]),
        "iterm" | "iterm2" | "iterm.app" => (&["com.googlecode.iterm2"], &[]),
        "wezterm" => (&["com.github.wez.wezterm"], &["wezterm-gui.exe", "wezterm.exe"]),
        "warp" | "warpterminal" => (&["dev.warp.warp-stable"], &["warp.exe"]),
        "ghostty" => (&["com.mitchellh.ghostty"], &["ghostty.exe"]),
        "cursor" => (&["com.todesktop.230313mzl4w4u92"], &["cursor.exe"]),
        "visual studio code" | "vscode" | "code" => (&["com.microsoft.vscode"], &["code.exe"]),
        "windows terminal" => (&[], &["windowsterminal.exe"]),
        "orca" => (
            &["com.stablyai.orca", "com.orca.app", "dev.orca.orca", "ai.orca.app"],
            &["orca.exe"],
        ),
        "antigravity" | "google antigravity" => {
            (&["com.google.antigravity"], &["antigravity.exe"])
        }
        "workbuddy" | "codebuddy" => (
            &[
                "com.tencent.workbuddy.mac",
                "com.tencent.workbuddy",
                "com.tencent.codebuddy",
            ],
            &["workbuddy.exe", "codebuddy.exe"],
        ),
        _ => (&[], &[]),
    }
}

/// Infer fallback target app hints from `agent_id` prefix (or `label` prefix) when the hook
/// script did not supply explicit `sourceApp` / `sourceBundleId`.
pub fn infer_fallback_hints(agent_id: &str, label: &str) -> FallbackHints {
    let id_prefix = agent_id
        .trim()
        .split([':', '-', '/', ' '])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    let label_prefix = label
        .trim()
        .split(['·', ' ', ':', '-', '/'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();

    let kind = if matches!(
        id_prefix.as_str(),
        "cursor"
            | "antigravity"
            | "agy"
            | "workbuddy"
            | "codebuddy"
            | "orca"
            | "claude"
            | "codex"
            | "gemini_cli"
            | "gemini"
    ) {
        id_prefix.as_str()
    } else {
        label_prefix.as_str()
    };

    match kind {
        "cursor" => FallbackHints {
            app_names: vec!["Cursor"],
            bundle_ids: vec!["com.todesktop.230313mzl4w4u92"],
            exe_names: vec!["Cursor.exe"],
        },
        "antigravity" | "agy" => FallbackHints {
            app_names: vec!["Antigravity", "Google Antigravity"],
            bundle_ids: vec!["com.google.antigravity"],
            exe_names: vec!["Antigravity.exe"],
        },
        "orca" => FallbackHints {
            app_names: vec!["Orca"],
            bundle_ids: vec![
                "com.stablyai.orca",
                "com.orca.app",
                "dev.orca.orca",
                "ai.orca.app",
            ],
            exe_names: vec!["Orca.exe"],
        },
        "workbuddy" | "codebuddy" => FallbackHints {
            app_names: vec!["WorkBuddy", "CodeBuddy"],
            bundle_ids: vec![
                "com.tencent.workbuddy.mac",
                "com.tencent.workbuddy",
                "com.tencent.codebuddy",
            ],
            exe_names: vec!["WorkBuddy.exe", "CodeBuddy.exe"],
        },
        "claude" | "codex" | "gemini_cli" | "gemini" => FallbackHints {
            app_names: vec![
                "Orca",
                "iTerm2",
                "Terminal",
                "Warp",
                "WezTerm",
                "Ghostty",
                "Windows Terminal",
                "Cursor",
                "Visual Studio Code",
            ],
            bundle_ids: vec![
                "com.stablyai.orca",
                "com.googlecode.iterm2",
                "com.apple.Terminal",
                "dev.warp.Warp-Stable",
                "com.github.wez.wezterm",
                "com.mitchellh.ghostty",
                "com.todesktop.230313mzl4w4u92",
                "com.microsoft.VSCode",
            ],
            exe_names: vec![
                "WindowsTerminal.exe",
                "Orca.exe",
                "wezterm-gui.exe",
                "warp.exe",
                "Cursor.exe",
                "Code.exe",
                "pwsh.exe",
                "powershell.exe",
                "cmd.exe",
            ],
        },
        _ => FallbackHints::default(),
    }
}

fn bundle_or_exe_matches(expected: &str, actual: &str) -> bool {
    let e = expected.trim();
    let a = actual.trim();
    if e.is_empty() || a.is_empty() {
        return false;
    }
    if e.eq_ignore_ascii_case(a) {
        return true;
    }
    let e_stem = strip_exe_suffix(e);
    let a_stem = strip_exe_suffix(a);
    !e_stem.is_empty() && e_stem.eq_ignore_ascii_case(a_stem)
}

fn contains_ascii_or_unicode_ci(haystack: &str, needle: &str) -> bool {
    let n = needle.trim();
    if n.is_empty() {
        return false;
    }
    haystack.to_lowercase().contains(&n.to_lowercase())
}

/// Pure, cross-platform candidate scoring function.
///
/// Priority order:
/// 1. Exact `source_pid` or ancestor GUI process PID match (`1000` / `920..820`)
/// 2. `source_bundle_id` / executable basename match (`700`)
/// 3. `source_app` name / known bundle-alias / title match (`500` / `460` / `360`)
/// 4. `infer_fallback_hints` match when no explicit `source_app`/`source_bundle_id` was supplied (`260..160`)
///
/// Multi-window disambiguation bonus:
/// - `+80` when candidate window title contains the leaf directory name of `source_cwd`
/// - `+10` when candidate window is not minimized
pub fn score_candidate(
    target: &WindowFocusTarget,
    candidate: &FocusWindowCandidate,
    self_pid: u32,
    self_bundle_id: Option<&str>,
    ancestor_pids: &[u32],
) -> Option<u32> {
    if !candidate.is_regular_app || is_self_identity(candidate, self_pid, self_bundle_id) {
        return None;
    }

    let cand_bundle = candidate.bundle_id.as_deref().map(str::trim).unwrap_or("");
    let cand_bundle_stem =
        extract_bundle_app_stem(candidate.bundle_path.as_deref()).unwrap_or("");
    let cand_name = candidate.app_name.as_deref().map(str::trim).unwrap_or("");
    let cand_title = candidate.title.as_deref().map(str::trim).unwrap_or("");

    let src_bundle = target
        .source_bundle_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let src_app = target
        .source_app
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let mut base_score: u32 = 0;

    // 1. Exact source_pid or ancestor PID match
    if let Some(spid) = target.source_pid.filter(|&p| p > 0) {
        if candidate.pid == spid {
            base_score = base_score.max(1000);
        } else if let Some(depth) = ancestor_pids.iter().position(|&p| p == candidate.pid) {
            let ancestor_score = 920u32.saturating_sub((depth.min(10) as u32) * 10);
            base_score = base_score.max(ancestor_score);
        }
    }

    // 2. source_bundle_id / exe basename match
    if let Some(expected_bundle) = src_bundle {
        if bundle_or_exe_matches(expected_bundle, cand_bundle) {
            base_score = base_score.max(700);
        }
    }

    // 3. source_app name / bundleURL stem / canonical alias / title match
    if let Some(expected_app) = src_app {
        if (!cand_name.is_empty() && cand_name.eq_ignore_ascii_case(expected_app))
            || (!cand_bundle_stem.is_empty()
                && cand_bundle_stem.eq_ignore_ascii_case(expected_app))
        {
            base_score = base_score.max(500);
        } else if !cand_bundle.is_empty() && bundle_or_exe_matches(expected_app, cand_bundle) {
            base_score = base_score.max(480);
        } else {
            let (alias_bundles, alias_exes) = known_aliases_for_app_name(expected_app);
            if !cand_bundle.is_empty()
                && (alias_bundles
                    .iter()
                    .any(|b| bundle_or_exe_matches(b, cand_bundle))
                    || alias_exes
                        .iter()
                        .any(|e| bundle_or_exe_matches(e, cand_bundle)))
            {
                base_score = base_score.max(480);
            } else if !cand_name.is_empty()
                && expected_app.chars().count() >= 3
                && (contains_ascii_or_unicode_ci(cand_name, expected_app)
                    || (cand_name.chars().count() >= 3
                        && contains_ascii_or_unicode_ci(expected_app, cand_name)))
            {
                base_score = base_score.max(440);
            } else if !cand_bundle_stem.is_empty()
                && expected_app.chars().count() >= 3
                && (contains_ascii_or_unicode_ci(cand_bundle_stem, expected_app)
                    || (cand_bundle_stem.chars().count() >= 3
                        && contains_ascii_or_unicode_ci(expected_app, cand_bundle_stem)))
            {
                base_score = base_score.max(440);
            } else if !cand_bundle.is_empty()
                && expected_app.chars().count() >= 3
                && contains_ascii_or_unicode_ci(cand_bundle, expected_app)
            {
                base_score = base_score.max(420);
            } else if src_bundle.is_none()
                && !cand_title.is_empty()
                && expected_app.chars().count() >= 3
                && !expected_app.eq_ignore_ascii_case("zmemo")
                && contains_ascii_or_unicode_ci(cand_title, expected_app)
            {
                base_score = base_score.max(360);
            }
        }
    }

    // 4. Fallback hints when no explicit source app/bundle was reported
    if base_score == 0 && src_bundle.is_none() && src_app.is_none() {
        let hints = infer_fallback_hints(&target.agent_id, &target.label);
        if !cand_bundle.is_empty() {
            if let Some(idx) = hints
                .bundle_ids
                .iter()
                .position(|b| bundle_or_exe_matches(b, cand_bundle))
            {
                base_score = base_score.max(260u32.saturating_sub((idx as u32) * 5));
            }
            if let Some(idx) = hints
                .exe_names
                .iter()
                .position(|e| bundle_or_exe_matches(e, cand_bundle))
            {
                base_score = base_score.max(260u32.saturating_sub((idx as u32) * 5));
            }
        }
        if base_score == 0 && (!cand_name.is_empty() || !cand_bundle_stem.is_empty()) {
            if let Some(idx) = hints.app_names.iter().position(|n| {
                (!cand_name.is_empty() && cand_name.eq_ignore_ascii_case(n))
                    || (!cand_bundle_stem.is_empty() && cand_bundle_stem.eq_ignore_ascii_case(n))
            }) {
                base_score = base_score.max(220u32.saturating_sub((idx as u32) * 5));
            }
        }
    }

    if base_score == 0 {
        return None;
    }

    let mut total = base_score;
    if let Some(cwd_leaf) = extract_cwd_leaf(target.source_cwd.as_deref()) {
        if cwd_leaf.chars().count() >= 2
            && !cand_title.is_empty()
            && contains_ascii_or_unicode_ci(cand_title, &cwd_leaf)
        {
            total = total.saturating_add(80);
        }
    }
    if !candidate.is_minimized {
        total = total.saturating_add(10);
    }

    Some(total)
}

/// Select the index of the best-matching candidate window/application.
/// Ties break in favor of earlier candidates (higher Z-order on Windows).
pub fn select_best_candidate(
    target: &WindowFocusTarget,
    candidates: &[FocusWindowCandidate],
    self_pid: u32,
    self_bundle_id: Option<&str>,
    ancestor_pids: &[u32],
) -> Option<usize> {
    let mut best_idx: Option<usize> = None;
    let mut best_score: u32 = 0;

    for (idx, cand) in candidates.iter().enumerate() {
        if let Some(score) =
            score_candidate(target, cand, self_pid, self_bundle_id, ancestor_pids)
        {
            if score > best_score {
                best_score = score;
                best_idx = Some(idx);
            }
        }
    }

    best_idx
}

fn fallback_not_found(target: &WindowFocusTarget) -> HookJumpResultDto {
    let display = target
        .source_app
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| {
            let trimmed = target.label.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed)
            }
        })
        .unwrap_or("来源窗口");

    HookJumpResultDto {
        jumped: false,
        target_name: None,
        fallback_to_hub: true,
        message: format!("未找到运行中的 {display} 窗口"),
    }
}

pub fn focus_agent_window(target: &WindowFocusTarget) -> HookJumpResultDto {
    #[cfg(target_os = "macos")]
    {
        macos_impl::focus_agent_window(target)
    }

    #[cfg(target_os = "windows")]
    {
        windows_impl::focus_agent_window(target)
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        fallback_not_found(target)
    }
}

// ============================================================================
// macOS Native Activation (Pure AppKit NSRunningApplication, Zero Permissions)
// ============================================================================

#[cfg(target_os = "macos")]
mod macos_impl {
    use std::ffi::c_void;
    use std::mem::size_of;
    use std::path::Path;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    use objc2::msg_send;
    use objc2::rc::Retained;
    use objc2_app_kit::{
        NSApplicationActivationOptions, NSApplicationActivationPolicy, NSRunningApplication,
        NSWorkspace,
    };
    use objc2_foundation::{NSObject, NSString};

    use super::{
        build_macos_open_args, fallback_not_found, select_best_candidate, FocusWindowCandidate,
        WindowFocusTarget,
    };
    use crate::db::HookJumpResultDto;

    const PROC_PIDTBSDINFO: i32 = 3;
    const MAX_PARENT_WALK: usize = 8;

    #[repr(C)]
    struct ProcBsdInfo {
        pbi_flags: u32,
        pbi_status: u32,
        pbi_xstatus: u32,
        pbi_pid: u32,
        pbi_ppid: u32,
        pbi_uid: u32,
        pbi_gid: u32,
        pbi_ruid: u32,
        pbi_rgid: u32,
        pbi_svuid: u32,
        pbi_svgid: u32,
        rfu_1: u32,
        pbi_comm: [u8; 16],
        pbi_name: [u8; 32],
        pbi_nfiles: u32,
        pbi_pgid: u32,
        pbi_pjobc: u32,
        e_tdev: u32,
        e_tpgid: u32,
        pbi_nice: i32,
        pbi_start_tvsec: u64,
        pbi_start_tvusec: u64,
    }

    extern "C" {
        fn proc_pidinfo(
            pid: i32,
            flavor: i32,
            arg: u64,
            buffer: *mut c_void,
            buffersize: i32,
        ) -> i32;
    }

    fn parent_pid_of(pid: u32) -> Option<u32> {
        if pid <= 1 || pid > i32::MAX as u32 {
            return None;
        }
        let mut info = std::mem::MaybeUninit::<ProcBsdInfo>::zeroed();
        let ret = unsafe {
            proc_pidinfo(
                pid as i32,
                PROC_PIDTBSDINFO,
                0,
                info.as_mut_ptr().cast::<c_void>(),
                size_of::<ProcBsdInfo>() as i32,
            )
        };
        if ret < size_of::<ProcBsdInfo>() as i32 {
            return None;
        }
        let info = unsafe { info.assume_init() };
        if info.pbi_ppid > 1 && info.pbi_ppid != pid {
            Some(info.pbi_ppid)
        } else {
            None
        }
    }

    fn collect_ancestor_pids(start_pid: Option<u32>) -> Vec<u32> {
        let mut ancestors = Vec::new();
        let Some(mut cur) = start_pid.filter(|&p| p > 1) else {
            return ancestors;
        };
        for _ in 0..MAX_PARENT_WALK {
            match parent_pid_of(cur) {
                Some(ppid) if !ancestors.contains(&ppid) => {
                    ancestors.push(ppid);
                    cur = ppid;
                }
                _ => break,
            }
        }
        ancestors
    }

    #[allow(deprecated)]
    fn activate_running_app(app: &NSRunningApplication) -> bool {
        app.activateWithOptions(NSApplicationActivationOptions::ActivateIgnoringOtherApps)
    }

    fn read_running_app_bundle_path(app: &NSRunningApplication) -> Option<String> {
        // Read `bundleURL.path` via dynamic message send so we do not require adding the
        // `NSURL` feature to `Cargo.toml`.
        unsafe {
            let url: Option<Retained<NSObject>> = msg_send![app, bundleURL];
            let url = url?;
            let is_file: bool = msg_send![&*url, isFileURL];
            if !is_file {
                return None;
            }
            let path: Option<Retained<NSString>> = msg_send![&*url, path];
            path.map(|s| s.to_string())
                .filter(|s| !s.trim().is_empty())
        }
    }

    fn run_macos_open(args: &[String]) -> Result<(), String> {
        let mut child = Command::new("/usr/bin/open")
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("failed to spawn /usr/bin/open {:?}: {e}", args))?;

        let deadline = Instant::now() + Duration::from_millis(600);
        loop {
            match child.try_wait() {
                Ok(Some(status)) => {
                    if status.success() {
                        return Ok(());
                    }
                    return Err(format!(
                        "/usr/bin/open {:?} exited with code {:?}",
                        args,
                        status.code()
                    ));
                }
                Ok(None) => {
                    if Instant::now() >= deadline {
                        // LaunchServices handoff is already in flight; reap without blocking.
                        std::thread::spawn(move || {
                            let _ = child.wait();
                        });
                        crate::diagnostics::record_log(
                            "WARN",
                            "window-focus",
                            format!("/usr/bin/open {:?} exceeded 600ms wait; continuing", args),
                        );
                        return Ok(());
                    }
                    std::thread::sleep(Duration::from_millis(15));
                }
                Err(e) => {
                    return Err(format!("failed waiting on /usr/bin/open {:?}: {e}", args));
                }
            }
        }
    }

    pub fn focus_agent_window(target: &WindowFocusTarget) -> HookJumpResultDto {
        let self_pid = std::process::id();
        let self_bundle_id = NSRunningApplication::currentApplication()
            .bundleIdentifier()
            .map(|s| s.to_string());
        let ancestor_pids = collect_ancestor_pids(target.source_pid);

        let running = NSWorkspace::sharedWorkspace().runningApplications();
        let count = running.count();
        let mut apps = Vec::with_capacity(count);
        let mut candidates = Vec::with_capacity(count);

        for i in 0..count {
            let app = running.objectAtIndex(i);
            if app.isTerminated() {
                continue;
            }
            let pid = app.processIdentifier();
            if pid <= 0 {
                continue;
            }
            let is_regular =
                app.activationPolicy() == NSApplicationActivationPolicy::Regular;
            let bundle_id = app.bundleIdentifier().map(|s| s.to_string());
            let bundle_path = read_running_app_bundle_path(&app);
            let app_name = app.localizedName().map(|s| s.to_string());

            candidates.push(FocusWindowCandidate {
                pid: pid as u32,
                bundle_id,
                bundle_path,
                app_name,
                title: None,
                is_regular_app: is_regular,
                is_minimized: app.isHidden(),
            });
            apps.push(app);
        }

        let Some(best_idx) = select_best_candidate(
            target,
            &candidates,
            self_pid,
            self_bundle_id.as_deref(),
            &ancestor_pids,
        ) else {
            return fallback_not_found(target);
        };

        let chosen_app = &apps[best_idx];
        let chosen_cand = &candidates[best_idx];
        if chosen_app.isHidden() {
            let _ = chosen_app.unhide();
        }

        // On macOS 14+, cooperative activation ignores `NSRunningApplication.activateWithOptions`
        // when triggered from a non-activating NSPanel. Invoke LaunchServices via `/usr/bin/open`
        // (without `-g`) so macOS brings background/minimized windows to the front and switches
        // Spaces with zero Accessibility/Automation prompts.
        let valid_bundle_path = chosen_cand
            .bundle_path
            .as_deref()
            .filter(|p| Path::new(p).exists());
        let bundle_id = chosen_cand.bundle_id.as_deref();

        let mut launched_via_open = false;
        if let Some(primary_args) = build_macos_open_args(valid_bundle_path, bundle_id) {
            match run_macos_open(&primary_args) {
                Ok(()) => {
                    launched_via_open = true;
                }
                Err(err) => {
                    crate::diagnostics::record_log(
                        "WARN",
                        "window-focus",
                        format!("LaunchServices primary open failed: {err}"),
                    );
                    if valid_bundle_path.is_some() {
                        if let Some(fallback_args) = build_macos_open_args(None, bundle_id) {
                            match run_macos_open(&fallback_args) {
                                Ok(()) => {
                                    launched_via_open = true;
                                }
                                Err(err2) => {
                                    crate::diagnostics::record_log(
                                        "WARN",
                                        "window-focus",
                                        format!("LaunchServices fallback open -b failed: {err2}"),
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }

        let appkit_activated = activate_running_app(chosen_app);
        if !launched_via_open && !appkit_activated {
            crate::diagnostics::record_log(
                "WARN",
                "window-focus",
                format!(
                    "macOS focus activation failed for pid={} bundle={:?} path={:?}",
                    chosen_cand.pid, chosen_cand.bundle_id, chosen_cand.bundle_path
                ),
            );
            return fallback_not_found(target);
        }

        let display_name = chosen_cand
            .app_name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or_else(|| {
                target
                    .source_app
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
            })
            .unwrap_or("来源窗口")
            .to_string();

        HookJumpResultDto {
            jumped: true,
            target_name: Some(display_name.clone()),
            fallback_to_hub: false,
            message: format!("已切换到 {display_name}"),
        }
    }
}

// ============================================================================
// Windows Native Activation (Pure Win32 EnumWindows + SetForegroundWindow)
// ============================================================================

#[cfg(target_os = "windows")]
mod windows_impl {
    use std::ffi::c_void;
    use std::mem::size_of;
    use std::path::Path;

    use windows_sys::Win32::Foundation::{CloseHandle, BOOL, HWND, LPARAM};
    use windows_sys::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
    use windows_sys::Win32::System::Threading::{
        AttachThreadInput, GetCurrentThreadId, OpenProcess, QueryFullProcessImageNameW,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        AllowSetForegroundWindow, BringWindowToTop, EnumWindows, GetClassNameW,
        GetForegroundWindow, GetWindowLongPtrW, GetWindowTextLengthW, GetWindowTextW,
        GetWindowThreadProcessId, IsIconic, IsWindowVisible, SetForegroundWindow, SetWindowPos,
        ShowWindow, GWL_EXSTYLE, HWND_NOTOPMOST, HWND_TOPMOST, SWP_NOMOVE, SWP_NOSIZE,
        SWP_SHOWWINDOW, SW_RESTORE, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
        WS_EX_TRANSPARENT,
    };

    use super::{
        fallback_not_found, select_best_candidate, strip_exe_suffix, FocusWindowCandidate,
        WindowFocusTarget,
    };
    use crate::db::HookJumpResultDto;
    use crate::platform::is_ignored_windows_overlay_class;

    struct WinEnumEntry {
        hwnd: HWND,
        candidate: FocusWindowCandidate,
    }

    struct EnumContext {
        self_pid: u32,
        entries: Vec<WinEnumEntry>,
    }

    fn query_process_exe_basename(pid: u32) -> Option<String> {
        unsafe {
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if handle.is_null() {
                return None;
            }
            let mut buf = [0u16; 512];
            let mut size = buf.len() as u32;
            let ok = QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut size);
            let _ = CloseHandle(handle);
            if ok == 0 || size == 0 {
                return None;
            }
            let full_path = String::from_utf16_lossy(&buf[..size as usize]);
            Path::new(&full_path)
                .file_name()
                .and_then(|n| n.to_str())
                .map(|s| s.to_string())
        }
    }

    unsafe extern "system" fn enum_focus_windows_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let ctx = &mut *(lparam as *mut EnumContext);

        if IsWindowVisible(hwnd) == 0 {
            return 1;
        }

        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == 0 || pid == ctx.self_pid {
            return 1;
        }

        let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        if (ex_style & WS_EX_TRANSPARENT) != 0 {
            return 1;
        }
        if (ex_style & WS_EX_TOOLWINDOW) != 0 && (ex_style & WS_EX_NOACTIVATE) != 0 {
            return 1;
        }

        let mut class_buf = [0u16; 128];
        let class_len = GetClassNameW(hwnd, class_buf.as_mut_ptr(), class_buf.len() as i32);
        if class_len > 0 {
            let class_name = String::from_utf16_lossy(&class_buf[..class_len as usize]);
            if is_ignored_windows_overlay_class(&class_name) {
                return 1;
            }
        }

        // Skip cloaked virtual-desktop / suspended UWP windows (minimized windows are not cloaked).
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

        let title_len = GetWindowTextLengthW(hwnd);
        if title_len <= 0 {
            return 1;
        }
        let mut title_buf = vec![0u16; (title_len as usize).min(256) + 1];
        let actual_len =
            GetWindowTextW(hwnd, title_buf.as_mut_ptr(), title_buf.len() as i32);
        if actual_len <= 0 {
            return 1;
        }
        let title = String::from_utf16_lossy(&title_buf[..actual_len as usize])
            .trim()
            .to_string();
        if title.is_empty() {
            return 1;
        }

        let exe_basename = query_process_exe_basename(pid);
        let app_name = exe_basename
            .as_deref()
            .map(|exe| strip_exe_suffix(exe).to_string());
        let is_minimized = IsIconic(hwnd) != 0;

        ctx.entries.push(WinEnumEntry {
            hwnd,
            candidate: FocusWindowCandidate {
                pid,
                bundle_id: exe_basename,
                bundle_path: None,
                app_name,
                title: Some(title),
                is_regular_app: true,
                is_minimized,
            },
        });

        1
    }

    fn activate_hwnd(hwnd: HWND, target_pid: u32) -> bool {
        unsafe {
            if IsIconic(hwnd) != 0 {
                let _ = ShowWindow(hwnd, SW_RESTORE);
            }
            if target_pid != 0 {
                let _ = AllowSetForegroundWindow(target_pid);
            }

            let fg_hwnd = GetForegroundWindow();
            let fg_tid = if !fg_hwnd.is_null() {
                GetWindowThreadProcessId(fg_hwnd, std::ptr::null_mut())
            } else {
                0
            };
            let target_tid = GetWindowThreadProcessId(hwnd, std::ptr::null_mut());
            let cur_tid = GetCurrentThreadId();

            let attached_fg =
                fg_tid != 0 && fg_tid != cur_tid && AttachThreadInput(cur_tid, fg_tid, 1) != 0;
            let attached_target = target_tid != 0
                && target_tid != cur_tid
                && target_tid != fg_tid
                && AttachThreadInput(cur_tid, target_tid, 1) != 0;

            let _ = BringWindowToTop(hwnd);
            let mut ok = SetForegroundWindow(hwnd) != 0;

            if !ok {
                // Transient topmost lift fallback to bypass Windows 11 Foreground Lock from a
                // non-focused tool window; immediately drop back to HWND_NOTOPMOST so the target
                // window is NEVER left permanently topmost.
                let was_topmost = (GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST) != 0;
                let _ = SetWindowPos(
                    hwnd,
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
                );
                if !was_topmost {
                    let _ = SetWindowPos(
                        hwnd,
                        HWND_NOTOPMOST,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
                    );
                }
                let _ = BringWindowToTop(hwnd);
                ok = SetForegroundWindow(hwnd) != 0;
            }

            if attached_target {
                let _ = AttachThreadInput(cur_tid, target_tid, 0);
            }
            if attached_fg {
                let _ = AttachThreadInput(cur_tid, fg_tid, 0);
            }
            ok
        }
    }

    pub fn focus_agent_window(target: &WindowFocusTarget) -> HookJumpResultDto {
        let mut ctx = EnumContext {
            self_pid: std::process::id(),
            entries: Vec::new(),
        };
        unsafe {
            let _ = EnumWindows(
                Some(enum_focus_windows_proc),
                (&mut ctx as *mut EnumContext) as LPARAM,
            );
        }

        let candidates: Vec<FocusWindowCandidate> =
            ctx.entries.iter().map(|e| e.candidate.clone()).collect();
        let Some(best_idx) =
            select_best_candidate(target, &candidates, ctx.self_pid, None, &[])
        else {
            return fallback_not_found(target);
        };

        let chosen = &ctx.entries[best_idx];
        if !activate_hwnd(chosen.hwnd, chosen.candidate.pid) {
            return fallback_not_found(target);
        }

        let display_name = target
            .source_app
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or_else(|| chosen.candidate.app_name.as_deref())
            .or_else(|| chosen.candidate.title.as_deref())
            .unwrap_or("来源窗口")
            .to_string();

        HookJumpResultDto {
            jumped: true,
            target_name: Some(display_name.clone()),
            fallback_to_hub: false,
            message: format!("已切换到 {display_name}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_candidate(
        pid: u32,
        bundle_id: Option<&str>,
        app_name: Option<&str>,
        title: Option<&str>,
        is_regular_app: bool,
        is_minimized: bool,
    ) -> FocusWindowCandidate {
        FocusWindowCandidate {
            pid,
            bundle_id: bundle_id.map(str::to_string),
            bundle_path: None,
            app_name: app_name.map(str::to_string),
            title: title.map(str::to_string),
            is_regular_app,
            is_minimized,
        }
    }

    #[test]
    fn scoring_prioritizes_pid_then_bundle_then_app_and_ignores_self() {
        let self_pid = 4242;
        let candidates = vec![
            // Self process must always be skipped even if PID/name matches
            make_candidate(
                self_pid,
                Some("com.zmemo.app"),
                Some("ZMemo"),
                Some("ZMemo"),
                true,
                false,
            ),
            // Non-regular background agent must be skipped
            make_candidate(
                2001,
                Some("com.googlecode.iterm2"),
                Some("iTerm2"),
                None,
                false,
                false,
            ),
            make_candidate(
                3001,
                Some("com.apple.Terminal"),
                Some("Terminal"),
                Some("zsh — notes"),
                true,
                false,
            ),
            make_candidate(
                3002,
                Some("com.googlecode.iterm2"),
                Some("iTerm2"),
                Some("zsh — ZMemo"),
                true,
                false,
            ),
        ];

        // 1. Exact PID wins over bundle ID
        let target_pid = WindowFocusTarget {
            agent_id: "claude:1".to_string(),
            label: "Claude·notes".to_string(),
            source_app: Some("iTerm2".to_string()),
            source_bundle_id: Some("com.googlecode.iterm2".to_string()),
            source_cwd: Some("/Users/zy/notes".to_string()),
            source_pid: Some(3001),
        };
        assert_eq!(
            select_best_candidate(
                &target_pid,
                &candidates,
                self_pid,
                Some("com.zmemo.app"),
                &[],
            ),
            Some(2),
            "exact source_pid match must outrank bundle_id match"
        );

        // 2. Self PID is never selected even when target points to self_pid
        let target_self = WindowFocusTarget {
            agent_id: "self:1".to_string(),
            label: "ZMemo".to_string(),
            source_app: Some("ZMemo".to_string()),
            source_bundle_id: Some("com.zmemo.app".to_string()),
            source_cwd: None,
            source_pid: Some(self_pid),
        };
        assert_eq!(
            select_best_candidate(
                &target_self,
                &candidates,
                self_pid,
                Some("com.zmemo.app"),
                &[],
            ),
            None,
            "ZMemo self process/bundle must never be selected"
        );

        // 3. Bundle ID matches regular app (and ignores non-regular candidate at index 1)
        let target_bundle = WindowFocusTarget {
            agent_id: "claude:2".to_string(),
            label: "Claude·ZMemo".to_string(),
            source_app: Some("iTerm2".to_string()),
            source_bundle_id: Some("COM.GOOGLECODE.ITERM2".to_string()),
            source_cwd: None,
            source_pid: Some(99999),
        };
        assert_eq!(
            select_best_candidate(
                &target_bundle,
                &candidates,
                self_pid,
                Some("com.zmemo.app"),
                &[],
            ),
            Some(3)
        );
    }

    #[test]
    fn cwd_leaf_disambiguates_multiple_windows_of_same_ide_or_terminal() {
        let candidates = vec![
            make_candidate(
                5001,
                Some("Code.exe"),
                Some("Code"),
                Some("README.md - OtherRepo - Visual Studio Code"),
                true,
                false,
            ),
            make_candidate(
                5001,
                Some("Code.exe"),
                Some("Code"),
                Some("pet_hook.rs - w2-agent-jump - Visual Studio Code"),
                true,
                false,
            ),
            make_candidate(
                5002,
                Some("Code.exe"),
                Some("Code"),
                Some("main.rs - ZMemo - Visual Studio Code"),
                true,
                true,
            ),
        ];

        let target = WindowFocusTarget {
            agent_id: "codex:abc".to_string(),
            label: "Codex·w2-agent-jump".to_string(),
            source_app: Some("Visual Studio Code".to_string()),
            source_bundle_id: Some("Code.exe".to_string()),
            source_cwd: Some(r"C:\Users\zy\workspaces\ZMemo\w2-agent-jump\".to_string()),
            source_pid: None,
        };
        assert_eq!(
            select_best_candidate(&target, &candidates, 999, None, &[]),
            Some(1),
            "window whose title contains source_cwd leaf must beat earlier windows of same exe"
        );

        // Even a minimized window whose title matches cwd leaf should outrank an unrelated non-minimized window (+80 > +10)
        let target_min = WindowFocusTarget {
            agent_id: "codex:z".to_string(),
            label: "Codex·ZMemo".to_string(),
            source_app: Some("Visual Studio Code".to_string()),
            source_bundle_id: Some("Code.exe".to_string()),
            source_cwd: Some("/Users/zy/workspaces/ZMemo".to_string()),
            source_pid: None,
        };
        assert_eq!(
            select_best_candidate(&target_min, &candidates, 999, None, &[]),
            Some(2),
            "minimized window matching cwd leaf must beat non-minimized unrelated window"
        );
    }

    #[test]
    fn fallback_hints_match_when_source_metadata_absent_and_fallback_to_hub_when_missing() {
        let hints_cursor = infer_fallback_hints("cursor:conv-7", "Cursor·ZMemo");
        assert!(hints_cursor.app_names.contains(&"Cursor"));
        assert!(hints_cursor
            .bundle_ids
            .contains(&"com.todesktop.230313mzl4w4u92"));

        let hints_claude = infer_fallback_hints("claude:sess-1", "Claude·ZMemo");
        assert!(hints_claude.app_names.contains(&"iTerm2"));
        assert!(hints_claude.exe_names.contains(&"WindowsTerminal.exe"));

        let candidates = vec![make_candidate(
            7001,
            Some("com.todesktop.230313mzl4w4u92"),
            Some("Cursor"),
            Some("ZMemo — Cursor"),
            true,
            false,
        )];

        // Without source_app / source_bundle_id, cursor:* still finds Cursor via fallback hints
        let target_no_source = WindowFocusTarget {
            agent_id: "cursor:conv-7".to_string(),
            label: "Cursor·ZMemo".to_string(),
            source_app: None,
            source_bundle_id: None,
            source_cwd: Some("/Users/zy/ZMemo".to_string()),
            source_pid: None,
        };
        assert_eq!(
            select_best_candidate(&target_no_source, &candidates, 999, None, &[]),
            Some(0)
        );

        // When no matching app is running, fallback_not_found returns fallback_to_hub: true
        let target_unmatched = WindowFocusTarget {
            agent_id: "unknown:1".to_string(),
            label: "自定义Agent".to_string(),
            source_app: Some("NonExistentAppXYZ".to_string()),
            source_bundle_id: Some("com.example.nonexistent.xyz".to_string()),
            source_cwd: None,
            source_pid: None,
        };
        assert_eq!(
            select_best_candidate(&target_unmatched, &candidates, 999, None, &[]),
            None
        );
        let res = fallback_not_found(&target_unmatched);
        assert!(!res.jumped);
        assert!(res.fallback_to_hub);
        assert_eq!(res.target_name, None);
    }

    #[test]
    fn ancestor_pid_and_localized_app_alias_match_properly() {
        let candidates = vec![
            make_candidate(
                8001,
                Some("com.apple.Terminal"),
                Some("终端"),
                None,
                true,
                false,
            ),
            make_candidate(
                8002,
                Some("com.example.customterm"),
                Some("CustomTerm"),
                None,
                true,
                false,
            ),
        ];

        // Localized macOS name ("终端") matches `source_app: "Terminal"` via canonical bundle alias
        let target_localized = WindowFocusTarget {
            agent_id: "claude:cn".to_string(),
            label: "Claude·ZMemo".to_string(),
            source_app: Some("Terminal".to_string()),
            source_bundle_id: None,
            source_cwd: None,
            source_pid: None,
        };
        assert_eq!(
            select_best_candidate(&target_localized, &candidates, 999, None, &[]),
            Some(0)
        );

        // Ancestor PID match finds parent GUI terminal even without bundle/app metadata
        let target_ancestor = WindowFocusTarget {
            agent_id: "custom:1".to_string(),
            label: "Custom".to_string(),
            source_app: None,
            source_bundle_id: None,
            source_cwd: None,
            source_pid: Some(9005),
        };
        assert_eq!(
            select_best_candidate(&target_ancestor, &candidates, 999, None, &[9001, 8002]),
            Some(1)
        );
    }

    #[test]
    fn real_orca_and_workbuddy_bundle_ids_and_bundle_url_stem_match_accurately() {
        let candidates = vec![
            FocusWindowCandidate {
                pid: 9101,
                bundle_id: Some("com.stablyai.orca".to_string()),
                bundle_path: Some("/Applications/Orca.app".to_string()),
                app_name: Some("Orca".to_string()),
                title: None,
                is_regular_app: true,
                is_minimized: false,
            },
            FocusWindowCandidate {
                pid: 9102,
                bundle_id: Some("com.tencent.workbuddy.mac".to_string()),
                bundle_path: Some("/Applications/WorkBuddy.app".to_string()),
                app_name: Some("WorkBuddy".to_string()),
                title: None,
                is_regular_app: true,
                is_minimized: true,
            },
            FocusWindowCandidate {
                pid: 9103,
                bundle_id: Some("com.example.custom".to_string()),
                bundle_path: Some("/Applications/SpecialIDE.app".to_string()),
                app_name: Some("LocalizedName".to_string()),
                title: None,
                is_regular_app: true,
                is_minimized: false,
            },
        ];

        // 1. Real Orca bundle ID `com.stablyai.orca` matches both explicit sourceApp and claude fallback hints
        let target_orca_alias = WindowFocusTarget {
            agent_id: "claude:orca-1".to_string(),
            label: "Claude·ZMemo".to_string(),
            source_app: Some("Orca".to_string()),
            source_bundle_id: None,
            source_cwd: None,
            source_pid: None,
        };
        assert_eq!(
            select_best_candidate(&target_orca_alias, &candidates, 999, None, &[]),
            Some(0)
        );

        let target_claude_fallback = WindowFocusTarget {
            agent_id: "claude:orca-2".to_string(),
            label: "Claude·ZMemo".to_string(),
            source_app: None,
            source_bundle_id: None,
            source_cwd: None,
            source_pid: None,
        };
        assert_eq!(
            select_best_candidate(&target_claude_fallback, &candidates, 999, None, &[]),
            Some(0),
            "claude fallback hints must prioritize real Orca bundle id com.stablyai.orca"
        );

        // 2. Real WorkBuddy bundle ID `com.tencent.workbuddy.mac` matches fallback hints and alias
        let target_workbuddy = WindowFocusTarget {
            agent_id: "workbuddy:wb-1".to_string(),
            label: "WorkBuddy·ZMemo".to_string(),
            source_app: None,
            source_bundle_id: None,
            source_cwd: None,
            source_pid: None,
        };
        assert_eq!(
            select_best_candidate(&target_workbuddy, &candidates, 999, None, &[]),
            Some(1),
            "workbuddy fallback hints must match real com.tencent.workbuddy.mac"
        );

        // 3. Matching by bundleURL `.app` stem works even when localizedName differs
        let target_by_bundle_stem = WindowFocusTarget {
            agent_id: "custom:ide".to_string(),
            label: "SpecialIDE".to_string(),
            source_app: Some("SpecialIDE".to_string()),
            source_bundle_id: None,
            source_cwd: None,
            source_pid: None,
        };
        assert_eq!(
            select_best_candidate(&target_by_bundle_stem, &candidates, 999, None, &[]),
            Some(2)
        );
    }

    #[test]
    fn build_macos_open_args_prefers_bundle_path_or_bundle_id_and_never_uses_background_flag() {
        let with_both =
            build_macos_open_args(Some("/Applications/Orca.app"), Some("com.stablyai.orca"))
                .expect("args with both");
        assert_eq!(with_both, vec!["/Applications/Orca.app"]);
        assert!(!with_both.iter().any(|a| a == "-g"));

        let with_bundle_only =
            build_macos_open_args(None, Some("com.tencent.workbuddy.mac"))
                .expect("args with bundle id");
        assert_eq!(with_bundle_only, vec!["-b", "com.tencent.workbuddy.mac"]);
        assert!(!with_bundle_only.iter().any(|a| a == "-g"));

        assert_eq!(build_macos_open_args(Some("   "), Some("")), None);
        assert_eq!(build_macos_open_args(None, None), None);
    }
}
