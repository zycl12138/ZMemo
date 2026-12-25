use std::collections::HashSet;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Listener, Manager, Url};
use tauri_plugin_updater::UpdaterExt;
use ulid::Ulid;

use crate::db::{
    normalize_update_mirror_url, UpdateCheckResultDto, UpdateProgressPayload,
};
use crate::diagnostics;
use crate::state::AppState;

pub const EVENT_UPDATE_PROGRESS: &str = "zmemo://update-progress";
pub const EVENT_UPDATE_DRAFT_PROBE: &str = "zmemo://update-draft-probe";
pub const EVENT_UPDATE_DRAFT_REPLY: &str = "zmemo://update-draft-reply";

const PRE_INSTALL_PROBE_TIMEOUT: Duration = Duration::from_millis(2500);

const CANONICAL_RELEASES_PREFIX: &str = "https://github.com/zycl12138/ZMemo-releases/";
const CANONICAL_LATEST_MANIFEST_URL: &str =
    "https://github.com/zycl12138/ZMemo-releases/releases/latest/download/latest.json";

const BUILTIN_MIRRORS: &[(&str, &str)] = &[
    ("gh-proxy.com", "https://gh-proxy.com/"),
    ("hk.gh-proxy.com", "https://hk.gh-proxy.com/"),
    ("ghproxy.net", "https://ghproxy.net/"),
];

const DIRECT_LABEL: &str = "GitHub 直连";
const DIRECT_LOG_LABEL: &str = "direct";
const CUSTOM_LOG_LABEL: &str = "custom-mirror";
const CHECK_TIMEOUT: Duration = Duration::from_secs(10);
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(120);
const MAX_UPDATE_REDIRECT_HOPS: usize = 10;
const MAX_UPDATE_DOWNLOAD_BYTES: u64 = 256 * 1024 * 1024;

static INSTALL_UPDATE_IN_FLIGHT: AtomicBool = AtomicBool::new(false);

struct InstallInFlightGuard;

impl InstallInFlightGuard {
    fn try_acquire() -> Option<Self> {
        INSTALL_UPDATE_IN_FLIGHT
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .ok()
            .map(|_| Self)
    }
}

impl Drop for InstallInFlightGuard {
    fn drop(&mut self) {
        INSTALL_UPDATE_IN_FLIGHT.store(false, Ordering::Release);
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct UpdateSource {
    label: String,
    log_label: String,
    mirror_prefix: Option<String>,
}

impl UpdateSource {
    fn direct() -> Self {
        Self {
            label: DIRECT_LABEL.to_string(),
            log_label: DIRECT_LOG_LABEL.to_string(),
            mirror_prefix: None,
        }
    }

    fn is_direct(&self) -> bool {
        self.mirror_prefix.is_none()
    }
}

fn last_working_source() -> &'static Mutex<Option<UpdateSource>> {
    static CELL: OnceLock<Mutex<Option<UpdateSource>>> = OnceLock::new();
    CELL.get_or_init(|| Mutex::new(None))
}

fn read_last_working_source() -> Option<UpdateSource> {
    last_working_source()
        .lock()
        .ok()
        .and_then(|guard| guard.clone())
}

fn remember_working_source(source: &UpdateSource) {
    if let Ok(mut guard) = last_working_source().lock() {
        *guard = Some(source.clone());
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct UpdateDraftProbePayload {
    request_id: String,
    version: String,
    phase: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct UpdateDraftReplyPayload {
    request_id: String,
    window_label: String,
    safe: bool,
    #[serde(default)]
    reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum DraftSafetyDecision {
    Safe,
    Unsafe {
        window_label: String,
        reason: Option<String>,
    },
    Timeout {
        missing_windows: Vec<String>,
    },
}

fn is_draft_relevant_window(label: &str) -> bool {
    label == "drawer" || label.starts_with("sticky-")
}

struct DraftSafetyTracker {
    request_id: String,
    expected_windows: HashSet<String>,
    confirmed_safe: HashSet<String>,
}

impl DraftSafetyTracker {
    fn new(request_id: String, expected_windows: HashSet<String>) -> Self {
        Self {
            request_id,
            expected_windows,
            confirmed_safe: HashSet::new(),
        }
    }

    fn observe(&mut self, reply: UpdateDraftReplyPayload) -> Option<DraftSafetyDecision> {
        if reply.request_id != self.request_id {
            return None;
        }
        if !reply.safe {
            return Some(DraftSafetyDecision::Unsafe {
                window_label: reply.window_label,
                reason: reply.reason,
            });
        }
        if self.expected_windows.contains(&reply.window_label) {
            self.confirmed_safe.insert(reply.window_label);
        }
        if self.confirmed_safe.len() >= self.expected_windows.len() {
            return Some(DraftSafetyDecision::Safe);
        }
        None
    }

    fn timeout_decision(&self) -> DraftSafetyDecision {
        let mut missing: Vec<String> = self
            .expected_windows
            .difference(&self.confirmed_safe)
            .cloned()
            .collect();
        missing.sort();
        DraftSafetyDecision::Timeout {
            missing_windows: missing,
        }
    }
}

fn wait_for_draft_safety(
    rx: mpsc::Receiver<UpdateDraftReplyPayload>,
    mut tracker: DraftSafetyTracker,
    timeout: Duration,
) -> DraftSafetyDecision {
    if tracker.expected_windows.is_empty() {
        return DraftSafetyDecision::Safe;
    }
    let deadline = Instant::now() + timeout;
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return tracker.timeout_decision();
        }
        match rx.recv_timeout(remaining) {
            Ok(reply) => {
                if let Some(decision) = tracker.observe(reply) {
                    return decision;
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) | Err(mpsc::RecvTimeoutError::Disconnected) => {
                return tracker.timeout_decision();
            }
        }
    }
}

async fn confirm_all_windows_safe_before_install(
    app: &AppHandle,
    version: &str,
) -> Result<(), String> {
    let expected_windows: HashSet<String> = app
        .webview_windows()
        .keys()
        .filter(|label| is_draft_relevant_window(label))
        .cloned()
        .collect();
    if expected_windows.is_empty() {
        return Ok(());
    }

    let request_id = Ulid::new().to_string();
    let expected_count = expected_windows.len();
    let tracker = DraftSafetyTracker::new(request_id.clone(), expected_windows);
    let (tx, rx) = mpsc::channel::<UpdateDraftReplyPayload>();

    let listener_id = app.listen(EVENT_UPDATE_DRAFT_REPLY, move |event| {
        if let Ok(reply) = serde_json::from_str::<UpdateDraftReplyPayload>(event.payload()) {
            let _ = tx.send(reply);
        }
    });

    if let Err(err) = app.emit(
        EVENT_UPDATE_DRAFT_PROBE,
        UpdateDraftProbePayload {
            request_id,
            version: version.to_string(),
            phase: "pre-install".to_string(),
        },
    ) {
        app.unlisten(listener_id);
        diagnostics::record_log(
            "WARN",
            "updater",
            format!("pre-install draft probe emit failed: {err}"),
        );
        return Err("UPDATE_DEFERRED: 发送安装前草稿确认失败，已安全暂缓更新".to_string());
    }

    let decision = tauri::async_runtime::spawn_blocking(move || {
        wait_for_draft_safety(rx, tracker, PRE_INSTALL_PROBE_TIMEOUT)
    })
    .await;
    app.unlisten(listener_id);

    match decision {
        Ok(DraftSafetyDecision::Safe) => {
            diagnostics::record_log(
                "INFO",
                "updater",
                format!(
                    "pre-install draft safety confirmed across {expected_count} window(s) for v{version}"
                ),
            );
            Ok(())
        }
        Ok(DraftSafetyDecision::Unsafe {
            window_label,
            reason,
        }) => {
            diagnostics::record_log(
                "INFO",
                "updater",
                format!(
                    "auto-install deferred before restart: unsaved draft in window '{window_label}'"
                ),
            );
            let msg = reason
                .map(|r| r.trim().to_string())
                .filter(|r| !r.is_empty())
                .unwrap_or_else(|| "检测到未保存草稿，已暂缓自动安装更新".to_string());
            Err(format!("UPDATE_DEFERRED: {msg}"))
        }
        Ok(DraftSafetyDecision::Timeout { missing_windows }) => {
            diagnostics::record_log(
                "WARN",
                "updater",
                format!(
                    "auto-install deferred before restart: draft probe timed out waiting for {}",
                    missing_windows.join(",")
                ),
            );
            Err("UPDATE_DEFERRED: 等待窗口确认草稿状态超时，已安全暂缓更新".to_string())
        }
        Err(_) => {
            diagnostics::record_log(
                "WARN",
                "updater",
                "auto-install deferred before restart: draft probe task failed",
            );
            Err("UPDATE_DEFERRED: 安装前确认异常，已安全暂缓更新".to_string())
        }
    }
}

fn resolve_mirror_settings_result(
    result: Option<Result<(String, String), String>>,
) -> (String, String) {
    match result {
        Some(Ok(pair)) => pair,
        _ => ("direct".to_string(), String::new()),
    }
}

fn read_mirror_settings(app: &AppHandle) -> (String, String) {
    let raw = app.try_state::<AppState>().map(|st| {
        st.repo
            .get_settings()
            .map(|s| (s.update_mirror_mode, s.update_mirror_url))
    });
    if !matches!(raw, Some(Ok(_))) {
        diagnostics::record_log(
            "WARN",
            "updater",
            "failed to read mirror settings; falling back to direct",
        );
    }
    resolve_mirror_settings_result(raw)
}

fn custom_source_label(normalized_prefix: &str) -> String {
    Url::parse(normalized_prefix)
        .ok()
        .and_then(|u| u.host_str().map(|h| format!("自定义镜像 ({h})")))
        .unwrap_or_else(|| "自定义镜像".to_string())
}

/// Strip `http://` / `https://` URLs before scanning for HTTP status codes so host/port digits
/// (e.g. `https://127.0.0.1:404/...`) can never be mistaken for an HTTP status code.
fn strip_urls_for_classification(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(pos) = rest.find("http://").or_else(|| rest.find("https://")) {
        let pos = match (rest.find("http://"), rest.find("https://")) {
            (Some(a), Some(b)) => a.min(b),
            (Some(a), None) => a,
            (None, Some(b)) => b,
            (None, None) => pos,
        };
        out.push_str(&rest[..pos]);
        let after = &rest[pos..];
        let end = after
            .find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | ')' | ']' | '>' | ','))
            .unwrap_or(after.len());
        rest = &after[end..];
    }
    out.push_str(rest);
    out
}

/// Extract an explicit HTTP 4xx/5xx status code outside URLs (never matches URL port numbers).
fn extract_http_status_code(err_str: &str) -> Option<u16> {
    let cleaned = strip_urls_for_classification(err_str).to_ascii_lowercase();
    for marker in [
        "status code ",
        "status: ",
        "status=",
        "status ",
        "http status ",
        "http ",
    ] {
        let mut slice = cleaned.as_str();
        while let Some(idx) = slice.find(marker) {
            let after = &slice[idx + marker.len()..];
            let trimmed = after.trim_start_matches(|c: char| matches!(c, '(' | '[' | ':'));
            let digits: String = trimmed.chars().take_while(|c| c.is_ascii_digit()).collect();
            if digits.len() == 3 {
                let next_ok = trimmed[3..]
                    .chars()
                    .next()
                    .map(|c| !c.is_ascii_digit())
                    .unwrap_or(true);
                if next_ok {
                    if let Ok(code) = digits.parse::<u16>() {
                        if (400..=599).contains(&code) {
                            return Some(code);
                        }
                    }
                }
            }
            slice = after;
        }
    }
    if cleaned.contains("404 not found") {
        return Some(404);
    }
    None
}

/// Summarize an updater/network error for `diagnostics::record_log` using ONLY fixed ASCII
/// category tokens and an optional HTTP status code — guaranteeing zero leakage of custom
/// mirror hosts, ports, paths, or percent-encoded URLs into exported diagnostics.
fn summarize_updater_error_for_log(err_str: &str) -> String {
    let cleaned = strip_urls_for_classification(err_str).to_ascii_lowercase();
    let status = extract_http_status_code(err_str);
    let category = if cleaned.contains("signature")
        || cleaned.contains("minisign")
        || cleaned.contains("pubkey")
        || cleaned.contains("public key")
        || cleaned.contains("verify")
    {
        "signature-verify"
    } else if cleaned.contains("redirect") {
        "redirect-blocked"
    } else if cleaned.contains("size limit") || cleaned.contains("exceeded max download") {
        "size-limit"
    } else if cleaned.contains("timed out") || cleaned.contains("timeout") {
        "timeout"
    } else if cleaned.contains("tls")
        || cleaned.contains("ssl")
        || cleaned.contains("certificate")
        || cleaned.contains("handshake")
    {
        "tls"
    } else if cleaned.contains("dns")
        || cleaned.contains("lookup")
        || cleaned.contains("resolve")
        || cleaned.contains("connection refused")
        || cleaned.contains("connection reset")
        || cleaned.contains("connect")
        || cleaned.contains("network")
        || cleaned.contains("unreachable")
        || cleaned.contains("broken pipe")
        || cleaned.contains("eof")
        || cleaned.contains("error sending request")
    {
        "network"
    } else if cleaned.contains("invalid canonical")
        || cleaned.contains("invalid mirrored")
        || cleaned.contains("invalid url")
        || cleaned.contains("invalid endpoint")
        || cleaned.contains("https")
    {
        "invalid-url"
    } else if cleaned.contains("valid release json") {
        "release-not-found"
    } else if status.is_some() {
        "http-error"
    } else if cleaned.contains("json")
        || cleaned.contains("deserialize")
        || cleaned.contains("parse")
        || cleaned.contains("decode")
    {
        "parse-error"
    } else if cleaned.contains("install")
        || cleaned.contains("permission")
        || cleaned.contains("zip")
        || cleaned.contains("tar")
        || cleaned.contains("extract")
        || cleaned.contains("io error")
    {
        "install-io"
    } else {
        "request-failed"
    };

    match status {
        Some(code) => format!("{category} (status={code})"),
        None => category.to_string(),
    }
}

/// Build the ordered failover chain of update sources according to user settings.
/// - `"direct"`: direct GitHub only (never sends requests through third-party mirrors).
/// - `"custom"`: validated custom prefix first, then built-in mirrors, then direct GitHub.
/// - `"auto"` (default): built-in mirrors (promoting `preferred` if still in list), then direct GitHub.
fn build_update_sources(
    mode: &str,
    custom_url: &str,
    preferred: Option<&UpdateSource>,
    allow_promote_preferred: bool,
) -> Vec<UpdateSource> {
    let normalized_mode = mode.trim().to_ascii_lowercase();
    if normalized_mode == "direct" {
        return vec![UpdateSource::direct()];
    }

    let mut list: Vec<UpdateSource> = Vec::with_capacity(BUILTIN_MIRRORS.len() + 2);
    let mut push_unique = |src: UpdateSource| {
        if !list.iter().any(|item| item.mirror_prefix == src.mirror_prefix) {
            list.push(src);
        }
    };

    let has_custom_head = if normalized_mode == "custom" {
        match normalize_update_mirror_url(custom_url) {
            Ok(norm) if !norm.is_empty() => {
                push_unique(UpdateSource {
                    label: custom_source_label(&norm),
                    log_label: CUSTOM_LOG_LABEL.to_string(),
                    mirror_prefix: Some(norm),
                });
                true
            }
            _ => false,
        }
    } else {
        false
    };

    for (label, prefix) in BUILTIN_MIRRORS {
        push_unique(UpdateSource {
            label: (*label).to_string(),
            log_label: (*label).to_string(),
            mirror_prefix: Some((*prefix).to_string()),
        });
    }
    push_unique(UpdateSource::direct());

    // Promote a previously verified working source (only when it doesn't override an explicit custom head).
    if allow_promote_preferred && !has_custom_head {
        if let Some(pref) = preferred {
            if let Some(idx) = list
                .iter()
                .position(|item| item.mirror_prefix == pref.mirror_prefix)
            {
                if idx > 0 {
                    let chosen = list.remove(idx);
                    list.insert(0, chosen);
                }
            }
        }
    }

    list
}

fn is_allowed_canonical_release_url(url: &Url) -> bool {
    if url.scheme() != "https" {
        return false;
    }
    if !url.username().is_empty() || url.password().is_some() {
        return false;
    }
    if url.port().is_some() {
        return false;
    }
    let Some(host) = url.host_str() else {
        return false;
    };
    if host.eq_ignore_ascii_case("github.com") {
        return url.as_str().starts_with(CANONICAL_RELEASES_PREFIX);
    }
    host.eq_ignore_ascii_case("objects.githubusercontent.com")
        || host.eq_ignore_ascii_case("release-assets.githubusercontent.com")
}

fn is_disallowed_ipv4(ip: Ipv4Addr) -> bool {
    let octets = ip.octets();
    let is_cgnat = octets[0] == 100 && (octets[1] & 0b1100_0000) == 64;
    let is_zero_net = octets[0] == 0;
    ip.is_loopback()
        || ip.is_unspecified()
        || ip.is_link_local()
        || ip.is_private()
        || ip.is_broadcast()
        || ip.is_multicast()
        || is_cgnat
        || is_zero_net
}

fn is_disallowed_ipv6(ip: Ipv6Addr) -> bool {
    let segs = ip.segments();
    if segs[0] == 0 && segs[1] == 0 && segs[2] == 0 && segs[3] == 0 && segs[4] == 0 {
        // Check IPv4-mapped (`::ffff:a.b.c.d`) and IPv4-compatible (`::a.b.c.d`, excluding `::` / `::1`)
        if segs[5] == 0xffff || (segs[5] == 0 && (segs[6] != 0 || segs[7] > 1)) {
            let [a, b] = segs[6].to_be_bytes();
            let [c, d] = segs[7].to_be_bytes();
            return is_disallowed_ipv4(Ipv4Addr::new(a, b, c, d));
        }
    }
    let seg0 = segs[0];
    let is_unique_local = (seg0 & 0xfe00) == 0xfc00; // fc00::/7
    let is_link_local = (seg0 & 0xffc0) == 0xfe80; // fe80::/10
    ip.is_loopback()
        || ip.is_unspecified()
        || ip.is_multicast()
        || is_unique_local
        || is_link_local
}

fn validate_redirect_url(url: &Url) -> Result<(), &'static str> {
    if url.scheme() != "https" {
        return Err("redirect blocked: non-https scheme");
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err("redirect blocked: embedded credentials");
    }
    let Some(raw_host) = url.host_str() else {
        return Err("redirect blocked: missing host");
    };
    let trimmed_host = raw_host.trim_end_matches('.');
    if trimmed_host.is_empty() {
        return Err("redirect blocked: empty host");
    }

    let ip_candidate = trimmed_host
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .unwrap_or(trimmed_host);
    if let Ok(ip) = ip_candidate.parse::<IpAddr>() {
        let disallowed = match ip {
            IpAddr::V4(v4) => is_disallowed_ipv4(v4),
            IpAddr::V6(v6) => is_disallowed_ipv6(v6),
        };
        if disallowed {
            return Err("redirect blocked: private or loopback IP");
        }
        return Ok(());
    }

    let lower_host = trimmed_host.to_ascii_lowercase();
    if lower_host == "localhost"
        || lower_host.ends_with(".localhost")
        || lower_host == "local"
        || lower_host.ends_with(".local")
    {
        return Err("redirect blocked: local hostname");
    }

    Ok(())
}

fn build_updater_redirect_policy() -> reqwest::redirect::Policy {
    reqwest::redirect::Policy::custom(|attempt| {
        if attempt.previous().len() > MAX_UPDATE_REDIRECT_HOPS {
            return attempt.error("redirect blocked: too many redirects");
        }
        match validate_redirect_url(attempt.url()) {
            Ok(()) => attempt.follow(),
            Err(reason) => attempt.error(reason),
        }
    })
}

fn build_updater_for_endpoint(
    app: &AppHandle,
    endpoint_url: Url,
    timeout: Duration,
) -> Result<tauri_plugin_updater::Updater, String> {
    let app_for_exit = app.clone();
    app.updater_builder()
        .endpoints(vec![endpoint_url])
        .and_then(|builder| {
            builder
                .timeout(timeout)
                .configure_client(|client_builder| {
                    client_builder
                        .https_only(true)
                        .referer(false)
                        .redirect(build_updater_redirect_policy())
                })
                .on_before_exit(move || {
                    crate::flush_state_before_exit(&app_for_exit);
                    app_for_exit.cleanup_before_exit();
                })
                .build()
        })
        .map_err(|e| e.to_string())
}

fn is_download_size_exceeded(content_length: Option<u64>, downloaded: u64) -> bool {
    content_length.is_some_and(|len| len > MAX_UPDATE_DOWNLOAD_BYTES)
        || downloaded > MAX_UPDATE_DOWNLOAD_BYTES
}

/// Rewrite a canonical `ZMemo-releases` GitHub URL with an optional HTTPS mirror prefix.
/// Strictly allowlists official `ZMemo-releases` and GitHub release-asset hosts, and never
/// blindly prefixes non-`CANONICAL_RELEASES_PREFIX` asset URLs.
fn rewrite_release_url(canonical_url: &str, mirror_prefix: Option<&str>) -> Result<Url, String> {
    let parsed_canonical = Url::parse(canonical_url)
        .map_err(|e| format!("invalid canonical update URL: {e}"))?;
    if parsed_canonical.scheme() != "https" {
        return Err("invalid canonical update URL: must use https".to_string());
    }
    if !parsed_canonical.username().is_empty() || parsed_canonical.password().is_some() {
        return Err("invalid canonical update URL: credentials are not allowed".to_string());
    }
    if !is_allowed_canonical_release_url(&parsed_canonical) {
        return Err("invalid canonical update URL: untrusted release host".to_string());
    }

    let Some(raw_prefix) = mirror_prefix else {
        return Ok(parsed_canonical);
    };

    let prefix = normalize_update_mirror_url(raw_prefix)?;
    if prefix.is_empty() {
        return Ok(parsed_canonical);
    }

    let canonical_str = parsed_canonical.as_str();
    if !canonical_str.starts_with(CANONICAL_RELEASES_PREFIX)
        || canonical_str.starts_with(&prefix)
    {
        return Ok(parsed_canonical);
    }

    let combined = format!("{prefix}{canonical_str}");
    Url::parse(&combined).map_err(|e| format!("invalid mirrored update URL: {e}"))
}

/// Only classify a direct-mode failure as "no release published yet" when an explicit HTTP 404
/// status is confirmed. `tauri_plugin_updater::Error::ReleaseNotFound` ("valid release JSON")
/// is returned for all non-2xx statuses (including 403/429/5xx) and must NOT be treated as up to date.
fn is_manifest_not_found_error(err_str: &str) -> bool {
    extract_http_status_code(err_str) == Some(404)
}

#[tauri::command]
pub fn get_app_version(app: AppHandle) -> String {
    app.package_info().version.to_string()
}

#[tauri::command]
pub async fn check_for_update(app: AppHandle) -> Result<UpdateCheckResultDto, String> {
    let current_version = app.package_info().version.to_string();
    let (mirror_mode, mirror_url) = read_mirror_settings(&app);
    let preferred = read_last_working_source();
    let sources = build_update_sources(&mirror_mode, &mirror_url, preferred.as_ref(), true);

    diagnostics::record_log(
        "INFO",
        "updater",
        format!(
            "checking for updates (current={current_version}, mode={mirror_mode}, candidates={})",
            sources.len()
        ),
    );

    let mut direct_not_found = false;
    let mut last_err_summary = String::new();

    for source in &sources {
        let endpoint_url = match rewrite_release_url(
            CANONICAL_LATEST_MANIFEST_URL,
            source.mirror_prefix.as_deref(),
        ) {
            Ok(u) => u,
            Err(err) => {
                let summary = summarize_updater_error_for_log(&err);
                diagnostics::record_log(
                    "WARN",
                    "updater",
                    format!(
                        "skipping invalid endpoint for {}: {summary}",
                        source.log_label
                    ),
                );
                last_err_summary = summary;
                continue;
            }
        };

        let updater = match build_updater_for_endpoint(&app, endpoint_url, CHECK_TIMEOUT) {
            Ok(u) => u,
            Err(err) => {
                let summary = summarize_updater_error_for_log(&err);
                diagnostics::record_log(
                    "WARN",
                    "updater",
                    format!("updater init failed for {}: {summary}", source.log_label),
                );
                last_err_summary = summary;
                continue;
            }
        };

        match updater.check().await {
            Ok(Some(update)) => {
                if let Err(err) = rewrite_release_url(update.download_url.as_str(), None) {
                    let summary = summarize_updater_error_for_log(&err);
                    diagnostics::record_log(
                        "WARN",
                        "updater",
                        format!(
                            "update check via {} returned untrusted download URL: {summary}",
                            source.log_label
                        ),
                    );
                    last_err_summary = summary;
                    continue;
                }
                let new_version = update.version.clone();
                let date = update.date.map(|d| d.to_string());
                let body = update.body.clone();
                diagnostics::record_log(
                    "INFO",
                    "updater",
                    format!(
                        "update available via {}: {current_version} -> {new_version}",
                        source.log_label
                    ),
                );
                return Ok(UpdateCheckResultDto {
                    current_version,
                    available: true,
                    version: Some(new_version),
                    date,
                    body,
                    error: None,
                    source: Some(source.label.clone()),
                });
            }
            Ok(None) => {
                diagnostics::record_log(
                    "INFO",
                    "updater",
                    format!("application is up to date (via {})", source.log_label),
                );
                return Ok(UpdateCheckResultDto {
                    current_version,
                    available: false,
                    version: None,
                    date: None,
                    body: None,
                    error: None,
                    source: Some(source.label.clone()),
                });
            }
            Err(err) => {
                let err_str = err.to_string();
                let summary = summarize_updater_error_for_log(&err_str);
                if source.is_direct() && is_manifest_not_found_error(&err_str) {
                    direct_not_found = true;
                }
                diagnostics::record_log(
                    "WARN",
                    "updater",
                    format!("update check via {} failed: {summary}", source.log_label),
                );
                last_err_summary = summary;
            }
        }
    }

    if direct_not_found {
        diagnostics::record_log(
            "INFO",
            "updater",
            format!("no published release manifest yet: {last_err_summary}"),
        );
        return Ok(UpdateCheckResultDto {
            current_version,
            available: false,
            version: None,
            date: None,
            body: None,
            error: None,
            source: Some(DIRECT_LABEL.to_string()),
        });
    }

    let friendly_err = if mirror_mode.eq_ignore_ascii_case("direct") {
        "无法直连 GitHub 更新服务器，可尝试切回「国内镜像加速」后重试"
    } else {
        "无法连接更新服务器（已尝试国内镜像与直连），请检查网络或配置自定义镜像后重试"
    };
    Ok(UpdateCheckResultDto {
        current_version,
        available: false,
        version: None,
        date: None,
        body: None,
        error: Some(friendly_err.to_string()),
        source: None,
    })
}

#[tauri::command]
pub async fn install_update(
    app: AppHandle,
    confirm_before_install: Option<bool>,
) -> Result<(), String> {
    let _in_flight_guard = InstallInFlightGuard::try_acquire()
        .ok_or_else(|| "已有更新任务正在进行中，请稍候".to_string())?;
    let need_confirm = confirm_before_install.unwrap_or(false);
    let (update, bytes) = download_and_verify_update(&app).await?;

    if need_confirm {
        // Re-confirm all draft-bearing windows right before installing; on deferral, `bytes`
        // drops immediately so no multi-megabyte installer payload stays resident in RAM.
        confirm_all_windows_safe_before_install(&app, &update.version).await?;
    }

    // Flush deferred in-memory state (sticky bounds, pet RPG/memory) and stop the local pet
    // hook server before `update.install(&bytes)`: on Windows, `update.install` launches the
    // installer and exits via `std::process::exit(0)` without firing Tauri's `RunEvent::Exit`.
    crate::flush_state_before_exit(&app);

    let _ = app.emit(
        EVENT_UPDATE_PROGRESS,
        UpdateProgressPayload {
            phase: "installing".to_string(),
            downloaded: bytes.len() as u64,
            total: Some(bytes.len() as u64),
            percent: Some(100),
        },
    );

    update.install(&bytes).map_err(|e| {
        let summary = summarize_updater_error_for_log(&e.to_string());
        diagnostics::record_log("ERROR", "updater", format!("install update failed: {summary}"));
        format!("安装更新失败：{e}")
    })?;

    diagnostics::record_log("INFO", "updater", "update installed, restarting ZMemo");
    let _ = app.emit(
        EVENT_UPDATE_PROGRESS,
        UpdateProgressPayload {
            phase: "restarting".to_string(),
            downloaded: 0,
            total: None,
            percent: Some(100),
        },
    );
    app.restart();
}

enum ManifestCheckOutcome<U> {
    Update(U),
    UpToDate,
    Failed(String),
}

async fn download_candidate_with_limit(
    app: &AppHandle,
    candidate: tauri_plugin_updater::Update,
) -> Result<Vec<u8>, String> {
    let downloaded_acc = Arc::new(AtomicU64::new(0));
    let last_pct = Arc::new(AtomicU64::new(u64::MAX));
    let size_exceeded = Arc::new(AtomicBool::new(false));
    let (abort_tx, mut abort_rx) = tauri::async_runtime::channel::<()>(1);

    let progress_app = app.clone();
    let downloaded_for_cb = Arc::clone(&downloaded_acc);
    let last_pct_for_cb = Arc::clone(&last_pct);
    let size_exceeded_for_cb = Arc::clone(&size_exceeded);

    // `candidate.download` streams the artifact AND verifies its Minisign signature
    // against the embedded `pubkey` before returning `Ok(bytes)`.
    let download_task = tauri::async_runtime::spawn(async move {
        candidate
            .download(
                move |chunk_len, content_len| {
                    let total_done = downloaded_for_cb
                        .fetch_add(chunk_len as u64, Ordering::Relaxed)
                        .saturating_add(chunk_len as u64);
                    if is_download_size_exceeded(content_len, total_done) {
                        if !size_exceeded_for_cb.swap(true, Ordering::AcqRel) {
                            let _ = abort_tx.try_send(());
                        }
                        return;
                    }
                    let pct = content_len.and_then(|total| {
                        total_done
                            .saturating_mul(100)
                            .checked_div(total)
                            .map(|p| p.min(100) as u8)
                    });
                    let key = pct.map(u64::from).unwrap_or(total_done / (128 * 1024));
                    if last_pct_for_cb.swap(key, Ordering::Relaxed) != key {
                        let _ = progress_app.emit(
                            EVENT_UPDATE_PROGRESS,
                            UpdateProgressPayload {
                                phase: "downloading".to_string(),
                                downloaded: total_done,
                                total: content_len,
                                percent: pct,
                            },
                        );
                    }
                },
                || {},
            )
            .await
    });

    let abort_handle = download_task.inner().abort_handle();
    let watcher_task = tauri::async_runtime::spawn(async move {
        if abort_rx.recv().await.is_some() {
            abort_handle.abort();
        }
    });

    let join_result = download_task.await;
    watcher_task.abort();

    if size_exceeded.load(Ordering::Acquire) {
        return Err(format!(
            "download exceeded max download size limit ({MAX_UPDATE_DOWNLOAD_BYTES} bytes)"
        ));
    }

    match join_result {
        Ok(Ok(bytes)) => {
            if bytes.len() as u64 > MAX_UPDATE_DOWNLOAD_BYTES {
                return Err(format!(
                    "download exceeded max download size limit ({MAX_UPDATE_DOWNLOAD_BYTES} bytes)"
                ));
            }
            Ok(bytes)
        }
        Ok(Err(err)) => Err(err.to_string()),
        Err(err) => Err(format!("download task failed: {err}")),
    }
}

async fn run_manifest_download_failover<U, FCheck, FCheckFut, FDownload, FDownloadFut>(
    check_sources: &[UpdateSource],
    mirror_mode: &str,
    mirror_url: &str,
    mut check_manifest: FCheck,
    mut try_download: FDownload,
) -> Result<(U, Vec<u8>, UpdateSource), (bool, bool, String)>
where
    U: Clone,
    FCheck: FnMut(UpdateSource) -> FCheckFut,
    FCheckFut: std::future::Future<Output = ManifestCheckOutcome<U>>,
    FDownload: FnMut(U, UpdateSource) -> FDownloadFut,
    FDownloadFut: std::future::Future<Output = Result<Vec<u8>, String>>,
{
    let mut saw_up_to_date = false;
    let mut saw_manifest_with_failed_download = false;
    let mut last_err_summary = String::new();

    for source in check_sources {
        let update = match check_manifest(source.clone()).await {
            ManifestCheckOutcome::Update(u) => u,
            ManifestCheckOutcome::UpToDate => {
                saw_up_to_date = true;
                if source.is_direct() {
                    break;
                }
                continue;
            }
            ManifestCheckOutcome::Failed(summary) => {
                last_err_summary = summary;
                continue;
            }
        };

        let mut download_sources =
            build_update_sources(mirror_mode, mirror_url, Some(source), false);
        // Always try the source that just delivered `latest.json` first for downloading the bundle.
        if let Some(idx) = download_sources
            .iter()
            .position(|item| item.mirror_prefix == source.mirror_prefix)
        {
            if idx > 0 {
                let chosen = download_sources.remove(idx);
                download_sources.insert(0, chosen);
            }
        }

        let mut last_download_summary = String::new();
        for dl_source in &download_sources {
            match try_download(update.clone(), dl_source.clone()).await {
                Ok(bytes) => {
                    return Ok((update, bytes, dl_source.clone()));
                }
                Err(summary) => {
                    last_download_summary = summary;
                }
            }
        }

        // All download sources failed for this manifest (e.g. corrupt/stale `latest.json`,
        // 404 asset, or bad Minisign signature). Continue the outer loop to fetch a fresh
        // manifest from the next source all the way to direct GitHub.
        saw_manifest_with_failed_download = true;
        last_err_summary = last_download_summary;
        diagnostics::record_log(
            "WARN",
            "updater",
            format!(
                "all download sources failed for manifest from {} ({last_err_summary}); trying next manifest source",
                source.log_label
            ),
        );
    }

    Err((
        saw_up_to_date,
        saw_manifest_with_failed_download,
        last_err_summary,
    ))
}

async fn download_and_verify_update(
    app: &AppHandle,
) -> Result<(tauri_plugin_updater::Update, Vec<u8>), String> {
    let (mirror_mode, mirror_url) = read_mirror_settings(app);
    let preferred = read_last_working_source();
    let check_sources = build_update_sources(&mirror_mode, &mirror_url, preferred.as_ref(), true);

    let app_for_check = app.clone();
    let app_for_download = app.clone();

    let outcome = run_manifest_download_failover(
        &check_sources,
        &mirror_mode,
        &mirror_url,
        move |source| {
            let app = app_for_check.clone();
            async move {
                let endpoint_url = match rewrite_release_url(
                    CANONICAL_LATEST_MANIFEST_URL,
                    source.mirror_prefix.as_deref(),
                ) {
                    Ok(u) => u,
                    Err(err) => {
                        let summary = summarize_updater_error_for_log(&err);
                        diagnostics::record_log(
                            "WARN",
                            "updater",
                            format!(
                                "pre-install endpoint invalid for {}: {summary}",
                                source.log_label
                            ),
                        );
                        return ManifestCheckOutcome::Failed(summary);
                    }
                };

                let updater = match build_updater_for_endpoint(&app, endpoint_url, CHECK_TIMEOUT) {
                    Ok(u) => u,
                    Err(err) => {
                        let summary = summarize_updater_error_for_log(&err);
                        diagnostics::record_log(
                            "WARN",
                            "updater",
                            format!(
                                "pre-install updater init failed for {}: {summary}",
                                source.log_label
                            ),
                        );
                        return ManifestCheckOutcome::Failed(summary);
                    }
                };

                match updater.check().await {
                    Ok(Some(update)) => {
                        if let Err(err) = rewrite_release_url(update.download_url.as_str(), None) {
                            let summary = summarize_updater_error_for_log(&err);
                            diagnostics::record_log(
                                "WARN",
                                "updater",
                                format!(
                                    "manifest from {} contained untrusted download URL: {summary}; trying next manifest source",
                                    source.log_label
                                ),
                            );
                            return ManifestCheckOutcome::Failed(summary);
                        }
                        ManifestCheckOutcome::Update(update)
                    }
                    Ok(None) => ManifestCheckOutcome::UpToDate,
                    Err(err) => {
                        let summary = summarize_updater_error_for_log(&err.to_string());
                        diagnostics::record_log(
                            "WARN",
                            "updater",
                            format!(
                                "pre-install update check via {} failed: {summary}",
                                source.log_label
                            ),
                        );
                        ManifestCheckOutcome::Failed(summary)
                    }
                }
            }
        },
        move |update, dl_source| {
            let app = app_for_download.clone();
            async move {
                let canonical_download_url = update.download_url.to_string();
                let rewritten_url = match rewrite_release_url(
                    &canonical_download_url,
                    dl_source.mirror_prefix.as_deref(),
                ) {
                    Ok(u) => u,
                    Err(err) => {
                        let summary = summarize_updater_error_for_log(&err);
                        diagnostics::record_log(
                            "WARN",
                            "updater",
                            format!(
                                "download endpoint invalid for {}: {summary}",
                                dl_source.log_label
                            ),
                        );
                        return Err(summary);
                    }
                };

                let version = update.version.clone();
                diagnostics::record_log(
                    "INFO",
                    "updater",
                    format!(
                        "downloading update v{version} via {}",
                        dl_source.log_label
                    ),
                );

                let _ = app.emit(
                    EVENT_UPDATE_PROGRESS,
                    UpdateProgressPayload {
                        phase: "downloading".to_string(),
                        downloaded: 0,
                        total: None,
                        percent: Some(0),
                    },
                );

                let mut candidate = update;
                candidate.download_url = rewritten_url;
                candidate.timeout = Some(DOWNLOAD_TIMEOUT);

                match download_candidate_with_limit(&app, candidate).await {
                    Ok(bytes) => {
                        diagnostics::record_log(
                            "INFO",
                            "updater",
                            format!(
                                "update v{version} downloaded and signature-verified via {} ({} bytes)",
                                dl_source.log_label,
                                bytes.len()
                            ),
                        );
                        Ok(bytes)
                    }
                    Err(err) => {
                        let summary = summarize_updater_error_for_log(&err);
                        diagnostics::record_log(
                            "WARN",
                            "updater",
                            format!(
                                "download/verify via {} failed: {summary}; trying next source",
                                dl_source.log_label
                            ),
                        );
                        Err(summary)
                    }
                }
            }
        },
    )
    .await;

    match outcome {
        Ok((update, bytes, verified_source)) => {
            remember_working_source(&verified_source);
            Ok((update, bytes))
        }
        Err((saw_up_to_date, saw_manifest_with_failed_download, last_err_summary)) => {
            if saw_up_to_date && !saw_manifest_with_failed_download {
                return Err("当前已是最新版本，无需更新".to_string());
            }
            if saw_manifest_with_failed_download {
                diagnostics::record_log(
                    "ERROR",
                    "updater",
                    format!(
                        "update download/verify failed across all manifest sources: {last_err_summary}"
                    ),
                );
                return Err(
                    "下载或校验更新失败（所有源均失败），请检查网络或切换更新源后重试".to_string(),
                );
            }
            diagnostics::record_log(
                "WARN",
                "updater",
                format!("pre-install update check failed on all sources: {last_err_summary}"),
            );
            Err("安装前重新检查更新失败，请检查网络或切换更新源后重试".to_string())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_update_sources_respects_auto_direct_and_custom_modes() {
        // Auto mode: built-in mirrors first, direct GitHub fallback last
        let auto = build_update_sources("auto", "", None, true);
        assert_eq!(auto.len(), BUILTIN_MIRRORS.len() + 1);
        assert_eq!(auto[0].mirror_prefix.as_deref(), Some("https://gh-proxy.com/"));
        assert_eq!(auto[1].mirror_prefix.as_deref(), Some("https://hk.gh-proxy.com/"));
        assert_eq!(auto[2].mirror_prefix.as_deref(), Some("https://ghproxy.net/"));
        assert!(auto.last().unwrap().is_direct());
        assert_eq!(auto.last().unwrap().log_label, DIRECT_LOG_LABEL);

        // Auto mode promotes previously working mirror to index 0
        let pref = UpdateSource {
            label: "ghproxy.net".to_string(),
            log_label: "ghproxy.net".to_string(),
            mirror_prefix: Some("https://ghproxy.net/".to_string()),
        };
        let auto_pref = build_update_sources("auto", "", Some(&pref), true);
        assert_eq!(
            auto_pref[0].mirror_prefix.as_deref(),
            Some("https://ghproxy.net/")
        );
        assert_eq!(auto_pref.len(), BUILTIN_MIRRORS.len() + 1);

        // Direct mode: strictly direct GitHub only (never sneaks in preferred mirror!)
        let direct = build_update_sources("direct", "https://my.mirror.test/", Some(&pref), true);
        assert_eq!(direct.len(), 1);
        assert!(direct[0].is_direct());

        // Custom mode: custom prefix stays strictly first, UI label keeps host while log_label is redacted
        let custom = build_update_sources("custom", "https://my.mirror.test/gh", Some(&pref), true);
        assert_eq!(
            custom[0].mirror_prefix.as_deref(),
            Some("https://my.mirror.test/gh/")
        );
        assert_eq!(custom[0].label, "自定义镜像 (my.mirror.test)");
        assert_eq!(custom[0].log_label, CUSTOM_LOG_LABEL);
        assert_eq!(custom.len(), BUILTIN_MIRRORS.len() + 2);
        assert!(custom.last().unwrap().is_direct());

        // Custom mode deduplicates if custom URL equals a built-in mirror
        let custom_dup = build_update_sources("custom", "https://ghproxy.net", None, true);
        assert_eq!(custom_dup.len(), BUILTIN_MIRRORS.len() + 1);
        assert_eq!(
            custom_dup[0].mirror_prefix.as_deref(),
            Some("https://ghproxy.net/")
        );
    }

    #[test]
    fn rewrite_release_url_prefixes_only_canonical_zmemo_releases_and_prevents_double_prefix() {
        let manifest = CANONICAL_LATEST_MANIFEST_URL;
        assert_eq!(
            rewrite_release_url(manifest, Some("https://gh-proxy.com"))
                .unwrap()
                .as_str(),
            "https://gh-proxy.com/https://github.com/zycl12138/ZMemo-releases/releases/latest/download/latest.json"
        );

        let bin = "https://github.com/zycl12138/ZMemo-releases/releases/download/v0.3.0/ZMemo_0.3.0_x64-setup.exe";
        assert_eq!(
            rewrite_release_url(bin, Some("https://my.cdn.test/proxy/"))
                .unwrap()
                .as_str(),
            "https://my.cdn.test/proxy/https://github.com/zycl12138/ZMemo-releases/releases/download/v0.3.0/ZMemo_0.3.0_x64-setup.exe"
        );

        // Direct (None) leaves canonical URL untouched
        assert_eq!(rewrite_release_url(bin, None).unwrap().as_str(), bin);

        // Non-ZMemo-releases URL is NEVER blindly prefixed
        let external = "https://objects.githubusercontent.com/some/asset.tar.gz";
        assert_eq!(
            rewrite_release_url(external, Some("https://gh-proxy.com/"))
                .unwrap()
                .as_str(),
            external
        );

        // Rejects insecure http:// mirror prefixes
        assert!(rewrite_release_url(bin, Some("http://insecure.mirror/")).is_err());
    }

    #[test]
    fn non_404_release_not_found_is_not_treated_as_up_to_date_and_db_error_falls_back_to_direct() {
        // tauri-plugin-updater's ReleaseNotFound covers 403/429/5xx as well as 404 -> must NOT be "up to date"
        assert!(!is_manifest_not_found_error(
            "Could not fetch a valid release JSON from the remote"
        ));
        assert!(!is_manifest_not_found_error("HTTP status 403 Forbidden"));
        assert!(!is_manifest_not_found_error("HTTP status 429 Too Many Requests"));
        assert!(!is_manifest_not_found_error("HTTP status 502 Bad Gateway"));
        assert!(!is_manifest_not_found_error(
            "error sending request for url (https://127.0.0.1:404/latest.json): connection refused"
        ));
        // Explicit HTTP 404 outside URLs IS recognized
        assert!(is_manifest_not_found_error("HTTP status 404 Not Found"));
        assert!(is_manifest_not_found_error("status code 404"));

        // DB/state failure reading mirror settings must safely fall back to direct (never bypass direct!)
        assert_eq!(
            resolve_mirror_settings_result(None),
            ("direct".to_string(), String::new())
        );
        assert_eq!(
            resolve_mirror_settings_result(Some(Err("db locked".to_string()))),
            ("direct".to_string(), String::new())
        );
        assert_eq!(
            resolve_mirror_settings_result(Some(Ok(("auto".to_string(), String::new())))),
            ("auto".to_string(), String::new())
        );
    }

    #[test]
    fn custom_mirror_logs_never_leak_host_port_path_or_percent_encoded_segments() {
        let secret_url = "https://corp-mirror.internal.test:8443/team%20alpha/secret-gw/";
        let sources = build_update_sources("custom", secret_url, None, true);
        let custom = &sources[0];
        assert_eq!(custom.log_label, CUSTOM_LOG_LABEL);

        let sample_errors = [
            format!(
                "error sending request for url ({secret_url}https://github.com/zycl12138/ZMemo-releases/releases/latest/download/latest.json): dns error: failed to lookup address information for corp-mirror.internal.test"
            ),
            format!("HTTP status 502 Bad Gateway for url ({secret_url}latest.json)"),
            format!("request timed out connecting to {secret_url}"),
            format!("TLS handshake error with corp-mirror.internal.test:8443 ({secret_url})"),
            format!("signature verification failed for {secret_url}ZMemo.exe"),
            "Could not fetch a valid release JSON from the remote".to_string(),
        ];

        let mut combined_logs = String::new();
        for err in &sample_errors {
            let summary = summarize_updater_error_for_log(err);
            let line = format!(
                "update check via {} failed: {summary}\n",
                custom.log_label
            );
            combined_logs.push_str(&line);
            assert!(
                !summary.is_empty(),
                "summary should always classify error cleanly"
            );
        }

        // Verify exact classification on HTTP 502 and signature verification
        assert_eq!(
            summarize_updater_error_for_log(&sample_errors[1]),
            "http-error (status=502)"
        );
        assert_eq!(
            summarize_updater_error_for_log(&sample_errors[4]),
            "signature-verify"
        );
        assert_eq!(
            summarize_updater_error_for_log(&sample_errors[5]),
            "release-not-found"
        );

        // Full-text privacy assertions: none of host, port, path, or percent-encoded path may appear
        for forbidden in [
            "corp-mirror",
            "internal.test",
            "8443",
            "secret-gw",
            "team%20alpha",
            "team alpha",
            "https://",
        ] {
            assert!(
                !combined_logs.contains(forbidden),
                "updater diagnostics log leaked sensitive token '{forbidden}':\n{combined_logs}"
            );
        }
    }

    #[test]
    fn draft_safety_tracker_covers_drawer_and_stickies_defers_on_unsafe_or_timeout() {
        assert!(is_draft_relevant_window("drawer"));
        assert!(is_draft_relevant_window("sticky-01ABC"));
        assert!(!is_draft_relevant_window("desktop-pet"));
        assert!(!is_draft_relevant_window("pet-hub"));
        assert!(!is_draft_relevant_window("reminder-card"));

        // 1. All relevant windows reply safe -> Safe (ignoring stale requestId)
        let expected: HashSet<String> = ["drawer", "sticky-note-1", "sticky-compose-2"]
            .into_iter()
            .map(String::from)
            .collect();
        let (tx, rx) = mpsc::channel();
        tx.send(UpdateDraftReplyPayload {
            request_id: "stale-req".to_string(),
            window_label: "sticky-note-1".to_string(),
            safe: false,
            reason: Some("old".to_string()),
        })
        .unwrap();
        tx.send(UpdateDraftReplyPayload {
            request_id: "req-1".to_string(),
            window_label: "drawer".to_string(),
            safe: true,
            reason: None,
        })
        .unwrap();
        tx.send(UpdateDraftReplyPayload {
            request_id: "req-1".to_string(),
            window_label: "sticky-note-1".to_string(),
            safe: true,
            reason: None,
        })
        .unwrap();
        tx.send(UpdateDraftReplyPayload {
            request_id: "req-1".to_string(),
            window_label: "sticky-compose-2".to_string(),
            safe: true,
            reason: None,
        })
        .unwrap();
        let decision = wait_for_draft_safety(
            rx,
            DraftSafetyTracker::new("req-1".to_string(), expected.clone()),
            Duration::from_millis(200),
        );
        assert_eq!(decision, DraftSafetyDecision::Safe);

        // 2. Any sticky reporting unsaved quickAdd / note draft immediately returns Unsafe
        let (tx2, rx2) = mpsc::channel();
        tx2.send(UpdateDraftReplyPayload {
            request_id: "req-2".to_string(),
            window_label: "drawer".to_string(),
            safe: true,
            reason: None,
        })
        .unwrap();
        tx2.send(UpdateDraftReplyPayload {
            request_id: "req-2".to_string(),
            window_label: "sticky-compose-2".to_string(),
            safe: false,
            reason: Some("速记输入框有未保存草稿".to_string()),
        })
        .unwrap();
        let decision2 = wait_for_draft_safety(
            rx2,
            DraftSafetyTracker::new("req-2".to_string(), expected.clone()),
            Duration::from_millis(200),
        );
        assert_eq!(
            decision2,
            DraftSafetyDecision::Unsafe {
                window_label: "sticky-compose-2".to_string(),
                reason: Some("速记输入框有未保存草稿".to_string()),
            }
        );

        // 3. Missing window reply times out safely and reports missing window label
        let (tx3, rx3) = mpsc::channel();
        tx3.send(UpdateDraftReplyPayload {
            request_id: "req-3".to_string(),
            window_label: "drawer".to_string(),
            safe: true,
            reason: None,
        })
        .unwrap();
        let decision3 = wait_for_draft_safety(
            rx3,
            DraftSafetyTracker::new("req-3".to_string(), expected),
            Duration::from_millis(40),
        );
        assert_eq!(
            decision3,
            DraftSafetyDecision::Timeout {
                missing_windows: vec![
                    "sticky-compose-2".to_string(),
                    "sticky-note-1".to_string(),
                ],
            }
        );
    }

    #[test]
    fn install_in_flight_guard_prevents_concurrent_installs_and_releases_on_drop() {
        let guard = InstallInFlightGuard::try_acquire().expect("first acquire must succeed");
        assert!(
            InstallInFlightGuard::try_acquire().is_none(),
            "second concurrent acquire must be rejected"
        );
        drop(guard);
        assert!(
            InstallInFlightGuard::try_acquire().is_some(),
            "acquire must succeed again after guard drop"
        );
    }

    #[test]
    fn rewrite_release_url_strictly_allowlists_official_hosts_and_rejects_untrusted_urls() {
        // Allowed official GitHub release asset hosts pass through without mirror prefixing
        let asset_url = "https://release-assets.githubusercontent.com/github-production-release-asset/123/ZMemo.dmg";
        assert_eq!(
            rewrite_release_url(asset_url, Some("https://gh-proxy.com/"))
                .unwrap()
                .as_str(),
            asset_url
        );

        // Reject arbitrary external hosts, other GitHub repos, path traversal, credentials,
        // http://, loopback, private IPs, and non-default ports
        for forbidden in [
            "https://evil.example.com/ZMemo.exe",
            "https://github.com/otheruser/otherrepo/releases/download/v1.0/app.exe",
            "https://github.com/zycl12138/ZMemo-releases/../../other/repo/app.exe",
            "https://user:pass@github.com/zycl12138/ZMemo-releases/releases/latest/download/latest.json",
            "https://token@objects.githubusercontent.com/some/asset.tar.gz",
            "http://github.com/zycl12138/ZMemo-releases/releases/latest/download/latest.json",
            "https://127.0.0.1/latest.json",
            "https://[::1]/latest.json",
            "https://192.168.1.10/ZMemo.exe",
            "https://github.com:8443/zycl12138/ZMemo-releases/releases/latest/download/latest.json",
        ] {
            assert!(
                rewrite_release_url(forbidden, None).is_err(),
                "rewrite_release_url must reject untrusted URL: {forbidden}"
            );
            assert!(
                rewrite_release_url(forbidden, Some("https://gh-proxy.com/")).is_err(),
                "rewrite_release_url with mirror must reject untrusted URL: {forbidden}"
            );
        }
    }

    #[test]
    fn redirect_policy_and_download_size_limit_block_unsafe_targets_and_oversized_payloads() {
        let _policy = build_updater_redirect_policy();

        for allowed in [
            "https://github.com/zycl12138/ZMemo-releases/releases/download/v0.3.1/ZMemo.dmg",
            "https://objects.githubusercontent.com/github-production-release-asset/123",
            "https://release-assets.githubusercontent.com/asset.exe",
            "https://172.32.0.1/public-cdn.bin",
        ] {
            let parsed = Url::parse(allowed).unwrap();
            assert!(
                validate_redirect_url(&parsed).is_ok(),
                "expected redirect target to be allowed: {allowed}"
            );
        }

        for blocked in [
            "http://github.com/zycl12138/ZMemo-releases/releases/latest/download/latest.json",
            "https://user:pass@objects.githubusercontent.com/asset.bin",
            "https://127.0.0.1/secret",
            "https://127.5.6.7:443/secret",
            "https://[::1]/secret",
            "https://0.0.0.0/secret",
            "https://[::]/secret",
            "https://169.254.169.254/latest/meta-data/",
            "https://10.0.0.1/internal",
            "https://172.16.0.1/internal",
            "https://172.31.255.254/internal",
            "https://192.168.1.1/internal",
            "https://[fc00::1]/internal",
            "https://[fd12:3456::1]/internal",
            "https://[fe80::1]/link-local",
            "https://[::ffff:127.0.0.1]/mapped-loopback",
            "https://[::ffff:169.254.169.254]/mapped-link-local",
            "https://localhost/admin",
            "https://api.localhost/admin",
            "https://printer.local/firmware",
        ] {
            let parsed = Url::parse(blocked).unwrap();
            assert!(
                validate_redirect_url(&parsed).is_err(),
                "expected redirect target to be blocked: {blocked}"
            );
        }

        assert_eq!(
            summarize_updater_error_for_log("redirect blocked: private or loopback IP for https://127.0.0.1/secret"),
            "redirect-blocked"
        );
        assert_eq!(
            summarize_updater_error_for_log("download exceeded max download size limit (268435456 bytes)"),
            "size-limit"
        );

        assert!(!is_download_size_exceeded(Some(MAX_UPDATE_DOWNLOAD_BYTES), MAX_UPDATE_DOWNLOAD_BYTES));
        assert!(is_download_size_exceeded(Some(MAX_UPDATE_DOWNLOAD_BYTES + 1), 1024));
        assert!(is_download_size_exceeded(None, MAX_UPDATE_DOWNLOAD_BYTES + 1));
    }

    #[test]
    fn manifest_download_failover_continues_past_corrupt_mirror_manifest_to_next_source() {
        let sources = build_update_sources("auto", "", None, false);
        assert!(sources.len() >= 2);
        let bad_mirror_prefix = sources[0].mirror_prefix.clone();
        let good_direct = UpdateSource::direct();

        let checked_labels = Arc::new(Mutex::new(Vec::<String>::new()));
        let checked_for_cb = Arc::clone(&checked_labels);

        let result = tauri::async_runtime::block_on(run_manifest_download_failover(
            &sources,
            "auto",
            "",
            move |src| {
                let checked = Arc::clone(&checked_for_cb);
                let bad_prefix = bad_mirror_prefix.clone();
                async move {
                    checked.lock().unwrap().push(src.log_label.clone());
                    if src.mirror_prefix == bad_prefix {
                        // First mirror returns a corrupt/stale manifest ("bad-manifest")
                        ManifestCheckOutcome::Update("bad-manifest".to_string())
                    } else if src.is_direct() {
                        // Direct GitHub returns the valid manifest ("good-manifest")
                        ManifestCheckOutcome::Update("good-manifest".to_string())
                    } else {
                        // Intermediate mirrors simulate stale "no update" cache
                        ManifestCheckOutcome::UpToDate
                    }
                }
            },
            move |manifest_tag, dl_source| async move {
                if manifest_tag == "bad-manifest" {
                    // Bad manifest fails Minisign verification on EVERY download source
                    Err("signature-verify".to_string())
                } else if dl_source.is_direct() {
                    Ok(b"verified-installer-bytes".to_vec())
                } else {
                    Err("network".to_string())
                }
            },
        ));

        let (manifest, bytes, verified_source) =
            result.expect("must fall through corrupt manifest to direct GitHub");
        assert_eq!(manifest, "good-manifest");
        assert_eq!(bytes, b"verified-installer-bytes");
        assert_eq!(verified_source, good_direct);
        let checked = checked_labels.lock().unwrap();
        assert_eq!(checked.first().map(String::as_str), Some("gh-proxy.com"));
        assert_eq!(checked.last().map(String::as_str), Some(DIRECT_LOG_LABEL));
    }
}
