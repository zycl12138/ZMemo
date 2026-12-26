use std::collections::VecDeque;
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use tauri::{AppHandle, Manager};

use crate::db::{
    normalize_pet_ghost_opacity, normalize_pet_opacity, AppSettingsDto, DesktopPetStateDto,
    DiagnosticsExportDto, DrawerStateDto,
};
use crate::state::AppState;
use crate::window::drawer::{collect_monitors, read_current_window_rect, DRAWER_LABEL};
use crate::window::geometry::{MonitorRect, WindowRect};
use crate::window::pet;

/// Hard in-memory ring-buffer cap (~128 KB max RAM, 0 bytes written to SSD during normal runtime).
pub const MAX_LOG_ENTRIES: usize = 500;
const MAX_MESSAGE_CHARS: usize = 600;
const MAX_SOURCE_CHARS: usize = 48;
const CRASH_TAIL_ENTRIES: usize = 80;
const CRASH_FILE_NAME: &str = "crash-latest.log";
const MAX_CRASH_LOG_BYTES: usize = 16 * 1024;
const DIAGNOSTICS_TZ_OFFSET_MS: u128 = 8 * 3_600 * 1_000;

#[derive(Debug, Clone)]
pub struct LogEntry {
    pub timestamp: String,
    pub level: String,
    pub source: String,
    pub message: String,
}

#[derive(Debug, Default)]
struct LogRingBuffer {
    entries: VecDeque<LogEntry>,
}

impl LogRingBuffer {
    fn push(&mut self, level: &str, source: &str, message: &str) {
        self.push_at(level, source, message, unix_now_ms());
    }

    fn push_at(&mut self, level: &str, source: &str, message: &str, now_ms: u128) {
        if self.entries.len() >= MAX_LOG_ENTRIES {
            self.entries.pop_front();
        }
        let redacted_message = redact_sensitive_text(message, &[]);
        self.entries.push_back(LogEntry {
            timestamp: format_utc8_millis_from_unix_ms(now_ms),
            level: normalize_level(level).to_string(),
            source: sanitize_inline(source, MAX_SOURCE_CHARS),
            message: sanitize_inline(&redacted_message, MAX_MESSAGE_CHARS),
        });
    }

    fn snapshot(&self) -> Vec<LogEntry> {
        self.entries.iter().cloned().collect()
    }

    fn tail(&self, count: usize) -> Vec<LogEntry> {
        let len = self.entries.len();
        let skip = len.saturating_sub(count);
        self.entries.iter().skip(skip).cloned().collect()
    }
}

fn buffer() -> &'static Mutex<LogRingBuffer> {
    static RING: OnceLock<Mutex<LogRingBuffer>> = OnceLock::new();
    RING.get_or_init(|| Mutex::new(LogRingBuffer::default()))
}

static CRASH_LOG_PATH: OnceLock<PathBuf> = OnceLock::new();
static PANIC_HOOK_INSTALLED: OnceLock<()> = OnceLock::new();

fn normalize_level(raw: &str) -> &'static str {
    match raw.trim().to_ascii_uppercase().as_str() {
        "ERROR" | "ERR" => "ERROR",
        "WARN" | "WARNING" => "WARN",
        "DEBUG" | "TRACE" => "DEBUG",
        _ => "INFO",
    }
}

fn sanitize_inline(raw: &str, max_chars: usize) -> String {
    let mut out = String::new();
    let mut count = 0usize;
    let mut prev_ws = false;
    for ch in raw.trim().chars() {
        let mapped = match ch {
            '\r' | '\n' | '\t' => ' ',
            c if c.is_control() => continue,
            c => c,
        };
        if mapped == ' ' {
            if prev_ws {
                continue;
            }
            prev_ws = true;
        } else {
            prev_ws = false;
        }
        if count >= max_chars {
            out.push_str("...");
            break;
        }
        out.push(mapped);
        count += 1;
    }
    out
}

fn starts_with_ascii_ci(haystack: &str, needle: &str) -> bool {
    haystack
        .as_bytes()
        .get(..needle.len())
        .map(|prefix| prefix.eq_ignore_ascii_case(needle.as_bytes()))
        .unwrap_or(false)
}

fn is_safe_official_diagnostics_url(raw: &str) -> bool {
    let Ok(parsed) = tauri::Url::parse(raw) else {
        return false;
    };
    if parsed.scheme() != "https" {
        return false;
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return false;
    }
    if parsed.port().is_some() || parsed.query().is_some() || parsed.fragment().is_some() {
        return false;
    }
    match parsed.host_str() {
        Some(host) if host.eq_ignore_ascii_case("github.com") => {
            parsed.path().starts_with("/zycl12138/ZMemo")
        }
        _ => false,
    }
}

fn redact_urls(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut i = 0usize;
    while i < input.len() {
        let rest = &input[i..];
        let scheme_len = if starts_with_ascii_ci(rest, "https://") {
            Some(8)
        } else if starts_with_ascii_ci(rest, "http://") {
            Some(7)
        } else {
            None
        };

        if let Some(s_len) = scheme_len {
            let scheme_prefix = if s_len == 8 { "https://" } else { "http://" };
            let after_scheme = &rest[s_len..];
            if after_scheme.starts_with("[redacted-url]") {
                out.push_str(scheme_prefix);
                out.push_str("[redacted-url]");
                i += s_len + "[redacted-url]".len();
                continue;
            }

            let mut bracket_depth: usize = 0;
            let mut end = i + s_len;
            for (rel, ch) in after_scheme.char_indices() {
                if ch == '[' {
                    bracket_depth += 1;
                    end = i + s_len + rel + ch.len_utf8();
                    continue;
                }
                if ch == ']' {
                    if bracket_depth > 0 {
                        bracket_depth -= 1;
                        end = i + s_len + rel + ch.len_utf8();
                        continue;
                    }
                    break;
                }
                if ch.is_whitespace() || matches!(ch, '"' | '\'' | ')' | '>' | ',' | ';' | '`') {
                    break;
                }
                end = i + s_len + rel + ch.len_utf8();
            }

            // Trim trailing sentence punctuation (e.g. `url: https://host/a: failed`) outside URL
            while end > i + s_len {
                let tail = &input[i + s_len..end];
                if let Some(last) = tail.chars().next_back() {
                    if matches!(last, ':' | '.') {
                        end -= last.len_utf8();
                        continue;
                    }
                }
                break;
            }

            let token = &input[i..end];
            if is_safe_official_diagnostics_url(token) {
                out.push_str(token);
            } else {
                out.push_str(scheme_prefix);
                out.push_str("[redacted-url]");
            }
            i = end;
            continue;
        }

        let ch = rest.chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn scan_token_end(s: &str) -> usize {
    if s.starts_with("[redacted]") {
        return "[redacted]".len();
    }
    let mut end = 0usize;
    for (idx, ch) in s.char_indices() {
        if ch.is_whitespace() || matches!(ch, '"' | '\'' | ',' | ';' | ')' | ']' | '}') {
            break;
        }
        end = idx + ch.len_utf8();
    }
    end
}

fn redact_auth_tokens(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut i = 0usize;
    let mut prev_is_word = false;

    while i < input.len() {
        let rest = &input[i..];

        if !prev_is_word && starts_with_ascii_ci(rest, "bearer") {
            let after_kw = &rest[6..];
            let ws_len: usize = after_kw
                .chars()
                .take_while(|c| matches!(c, ' ' | '\t'))
                .map(char::len_utf8)
                .sum();
            if ws_len > 0 {
                let tok_slice = &after_kw[ws_len..];
                let tok_len = scan_token_end(tok_slice);
                if tok_len > 0 {
                    out.push_str(&rest[..6 + ws_len]);
                    out.push_str("[redacted]");
                    i += 6 + ws_len + tok_len;
                    prev_is_word = false;
                    continue;
                }
            }
        }

        if !prev_is_word && starts_with_ascii_ci(rest, "x-zmemo-token") {
            let after_kw = &rest[13..];
            if let Some(sep) = after_kw.chars().next().filter(|c| matches!(c, ':' | '=')) {
                let sep_len = sep.len_utf8();
                let after_sep = &after_kw[sep_len..];
                let ws_len: usize = after_sep
                    .chars()
                    .take_while(|c| matches!(c, ' ' | '\t'))
                    .map(char::len_utf8)
                    .sum();
                let tok_slice = &after_sep[ws_len..];
                let tok_len = scan_token_end(tok_slice);
                if tok_len > 0 {
                    out.push_str(&rest[..13 + sep_len + ws_len]);
                    out.push_str("[redacted]");
                    i += 13 + sep_len + ws_len + tok_len;
                    prev_is_word = false;
                    continue;
                }
            }
        }

        let ch = rest.chars().next().unwrap();
        out.push(ch);
        prev_is_word = ch.is_ascii_alphanumeric() || ch == '_' || ch == '-';
        i += ch.len_utf8();
    }
    out
}

fn scan_path_segment_end(s: &str) -> usize {
    if s.starts_with("[redacted]") {
        return "[redacted]".len();
    }
    let mut end = 0usize;
    for (idx, ch) in s.char_indices() {
        if ch.is_whitespace() || matches!(ch, '/' | '\\' | '"' | '\'' | ')' | ']' | '>' | ',' | ';' | ':') {
            break;
        }
        end = idx + ch.len_utf8();
    }
    end
}

fn redact_user_home_paths(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut i = 0usize;
    let mut prev_is_ascii_alpha = false;

    while i < input.len() {
        let rest = &input[i..];

        // Unix home paths: `/Users/<user>` or `/home/<user>`
        let unix_prefix_len = if rest.starts_with("/Users/") {
            Some(7)
        } else if rest.starts_with("/home/") {
            Some(6)
        } else {
            None
        };
        if let Some(p_len) = unix_prefix_len {
            let after = &rest[p_len..];
            let seg_len = scan_path_segment_end(after);
            if seg_len > 0 {
                out.push_str(&rest[..p_len]);
                out.push_str("[redacted]");
                i += p_len + seg_len;
                prev_is_ascii_alpha = false;
                continue;
            }
        }

        // Windows home paths: `<Drive>:\Users\<user>` or `<Drive>:/Users/<user>` (case-insensitive)
        let bytes = rest.as_bytes();
        if !prev_is_ascii_alpha
            && bytes.len() >= 9
            && bytes[0].is_ascii_alphabetic()
            && bytes[1] == b':'
            && (starts_with_ascii_ci(&rest[2..], r"\users\")
                || starts_with_ascii_ci(&rest[2..], "/users/"))
        {
            let after = &rest[9..];
            let seg_len = scan_path_segment_end(after);
            if seg_len > 0 {
                out.push_str(&rest[..9]);
                out.push_str("[redacted]");
                i += 9 + seg_len;
                prev_is_ascii_alpha = false;
                continue;
            }
        }

        let ch = rest.chars().next().unwrap();
        out.push(ch);
        prev_is_ascii_alpha = ch.is_ascii_alphabetic();
        i += ch.len_utf8();
    }
    out
}

fn truncate_utf8_bytes(s: &str, max_bytes: usize) -> (&str, bool) {
    if s.len() <= max_bytes {
        return (s, false);
    }
    let mut cut = max_bytes;
    while cut > 0 && !s.is_char_boundary(cut) {
        cut -= 1;
    }
    (&s[..cut], true)
}

fn read_bounded_crash_log(path: &Path) -> Option<String> {
    let file = fs::File::open(path).ok()?;
    let max_read = (MAX_CRASH_LOG_BYTES * 4) as u64;
    let mut bytes = Vec::new();
    file.take(max_read).read_to_end(&mut bytes).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// Centralized, idempotent privacy redaction applied to in-memory diagnostic logs,
/// panic crash reports, and exported diagnostics reports.
pub(crate) fn redact_sensitive_text(text: &str, extra_secrets: &[&str]) -> String {
    let mut current = text.to_string();

    if !extra_secrets.is_empty() {
        let mut secrets: Vec<&str> = Vec::new();
        for raw in extra_secrets {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                continue;
            }
            if !secrets.contains(&trimmed) {
                secrets.push(trimmed);
            }
            let without_slash = trimmed.trim_end_matches('/');
            if without_slash.len() >= 4
                && without_slash != trimmed
                && !secrets.contains(&without_slash)
            {
                secrets.push(without_slash);
            }
        }
        secrets.sort_by(|a, b| b.len().cmp(&a.len()));
        for secret in secrets {
            if current.contains(secret) {
                current = current.replace(secret, "[redacted]");
            }
        }
    }

    current = redact_urls(&current);
    current = redact_auth_tokens(&current);
    current = redact_user_home_paths(&current);
    current
}

/// Push a single diagnostic log entry strictly into the in-memory ring buffer (zero disk I/O).
pub fn record_log(level: &str, source: &str, message: impl AsRef<str>) {
    if let Ok(mut guard) = buffer().lock() {
        guard.push(level, source, message.as_ref());
    }
}

// ============================================================================
// Zero-SSD-Wear In-Memory Performance Telemetry (AtomicU64, Zero Disk I/O)
// ============================================================================

const ANOMALY_WINDOW_MS: u64 = 60_000;
const ANOMALY_WARN_COOLDOWN_MS: u64 = 300_000;
const ANOMALY_DB_WRITE_THRESHOLD_PER_MIN: u64 = 20;
// Normal pet climbing/window-top activity refreshes perches every 250ms (~4/s), so a single
// ~10-14s active burst legitimately produces ~41-55 calls inside one 60s window followed by quiet.
// Distinguish isolated activity peaks from abnormal sustained polling (>= 3 consecutive elevated
// minutes) or runaway unthrottled bursts (> 180 calls within a single 60s window).
const ANOMALY_WINDOW_ENUM_SUSTAINED_THRESHOLD_PER_MIN: u64 = 40;
const ANOMALY_WINDOW_ENUM_SUSTAINED_WINDOWS: u32 = 3;
const ANOMALY_WINDOW_ENUM_BURST_THRESHOLD_PER_MIN: u64 = 180;

#[derive(Debug, Default, Clone, Copy)]
struct SlidingWindowLimiter {
    window_start_ms: u64,
    count_in_window: u64,
    last_warn_ms: Option<u64>,
}

impl SlidingWindowLimiter {
    fn record(&mut self, now_ms: u64, threshold: u64) -> Option<u64> {
        if self.window_start_ms == 0
            || now_ms.saturating_sub(self.window_start_ms) >= ANOMALY_WINDOW_MS
        {
            self.window_start_ms = now_ms;
            self.count_in_window = 1;
        } else {
            self.count_in_window = self.count_in_window.saturating_add(1);
        }

        if self.count_in_window > threshold {
            let cooldown_ok = self
                .last_warn_ms
                .map(|last| now_ms.saturating_sub(last) >= ANOMALY_WARN_COOLDOWN_MS)
                .unwrap_or(true);
            if cooldown_ok {
                self.last_warn_ms = Some(now_ms);
                return Some(self.count_in_window);
            }
        }
        None
    }
}

#[derive(Debug, Default, Clone, Copy)]
struct WindowEnumAnomalyDetector {
    window_start_ms: u64,
    count_in_window: u64,
    peak_per_min: u64,
    consecutive_elevated_windows: u32,
    recent_elevated_sum: u64,
    last_warn_ms: Option<u64>,
}

impl WindowEnumAnomalyDetector {
    fn record(&mut self, now_ms: u64) -> (u64, Option<String>) {
        if self.window_start_ms == 0 {
            self.window_start_ms = now_ms;
            self.count_in_window = 1;
        } else {
            let elapsed = now_ms.saturating_sub(self.window_start_ms);
            if elapsed >= ANOMALY_WINDOW_MS {
                let skipped_windows = elapsed / ANOMALY_WINDOW_MS;
                if skipped_windows == 1
                    && self.count_in_window > ANOMALY_WINDOW_ENUM_SUSTAINED_THRESHOLD_PER_MIN
                {
                    self.consecutive_elevated_windows =
                        self.consecutive_elevated_windows.saturating_add(1);
                    self.recent_elevated_sum =
                        self.recent_elevated_sum.saturating_add(self.count_in_window);
                } else {
                    // Either the previous window was quiet or at least one full silent minute passed.
                    self.consecutive_elevated_windows = 0;
                    self.recent_elevated_sum = 0;
                }
                self.window_start_ms = now_ms;
                self.count_in_window = 1;
            } else {
                self.count_in_window = self.count_in_window.saturating_add(1);
            }
        }

        if self.count_in_window > self.peak_per_min {
            self.peak_per_min = self.count_in_window;
        }

        let cooldown_ok = self
            .last_warn_ms
            .map(|last| now_ms.saturating_sub(last) >= ANOMALY_WARN_COOLDOWN_MS)
            .unwrap_or(true);
        if !cooldown_ok {
            return (self.peak_per_min, None);
        }

        if self.count_in_window > ANOMALY_WINDOW_ENUM_BURST_THRESHOLD_PER_MIN {
            self.last_warn_ms = Some(now_ms);
            return (
                self.peak_per_min,
                Some(format!(
                    "runaway OS window enumeration burst detected: {} calls in 60s window (peak={}/min)",
                    self.count_in_window, self.peak_per_min
                )),
            );
        }

        if self.count_in_window > ANOMALY_WINDOW_ENUM_SUSTAINED_THRESHOLD_PER_MIN
            && self.consecutive_elevated_windows.saturating_add(1)
                >= ANOMALY_WINDOW_ENUM_SUSTAINED_WINDOWS
        {
            self.last_warn_ms = Some(now_ms);
            let streak = self.consecutive_elevated_windows.saturating_add(1);
            let streak_total = self.recent_elevated_sum.saturating_add(self.count_in_window);
            return (
                self.peak_per_min,
                Some(format!(
                    "sustained high OS window enumeration rate detected: {} calls in current 60s window across {} consecutive elevated minutes (streakTotal={})",
                    self.count_in_window, streak, streak_total
                )),
            );
        }

        (self.peak_per_min, None)
    }
}

#[derive(Debug, Default)]
struct AnomalyState {
    db_writes: SlidingWindowLimiter,
    window_enums: WindowEnumAnomalyDetector,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PerfTelemetrySnapshot {
    pub uptime_ms: u64,
    pub db_writes_notes: u64,
    pub db_writes_sticky: u64,
    pub db_writes_pet: u64,
    pub db_writes_settings: u64,
    pub db_writes_other: u64,
    pub window_enum_calls: u64,
    pub window_enum_peak_per_min: u64,
    pub pet_window_moves: u64,
    pub pet_state_emits: u64,
    pub pet_deep_sleep_entries: u64,
    pub sticky_hover_rpcs: u64,
}

impl PerfTelemetrySnapshot {
    pub fn total_db_writes(&self) -> u64 {
        self.db_writes_notes
            .saturating_add(self.db_writes_sticky)
            .saturating_add(self.db_writes_pet)
            .saturating_add(self.db_writes_settings)
            .saturating_add(self.db_writes_other)
    }
}

pub struct PerfTelemetry {
    started_at_ms: AtomicU64,
    db_writes_notes: AtomicU64,
    db_writes_sticky: AtomicU64,
    db_writes_pet: AtomicU64,
    db_writes_settings: AtomicU64,
    db_writes_other: AtomicU64,
    window_enum_calls: AtomicU64,
    window_enum_peak_per_min: AtomicU64,
    pet_window_moves: AtomicU64,
    pet_state_emits: AtomicU64,
    pet_deep_sleep_entries: AtomicU64,
    sticky_hover_rpcs: AtomicU64,
    anomaly: Mutex<AnomalyState>,
}

impl PerfTelemetry {
    fn new_at(started_at_ms: u64) -> Self {
        Self {
            started_at_ms: AtomicU64::new(started_at_ms),
            db_writes_notes: AtomicU64::new(0),
            db_writes_sticky: AtomicU64::new(0),
            db_writes_pet: AtomicU64::new(0),
            db_writes_settings: AtomicU64::new(0),
            db_writes_other: AtomicU64::new(0),
            window_enum_calls: AtomicU64::new(0),
            window_enum_peak_per_min: AtomicU64::new(0),
            pet_window_moves: AtomicU64::new(0),
            pet_state_emits: AtomicU64::new(0),
            pet_deep_sleep_entries: AtomicU64::new(0),
            sticky_hover_rpcs: AtomicU64::new(0),
            anomaly: Mutex::new(AnomalyState::default()),
        }
    }

    fn record_db_write_at(&self, category: &str, now_ms: u64) -> Option<String> {
        match category {
            "notes" => self.db_writes_notes.fetch_add(1, Ordering::Relaxed),
            "sticky" => self.db_writes_sticky.fetch_add(1, Ordering::Relaxed),
            "pet" => self.db_writes_pet.fetch_add(1, Ordering::Relaxed),
            "settings" => self.db_writes_settings.fetch_add(1, Ordering::Relaxed),
            _ => self.db_writes_other.fetch_add(1, Ordering::Relaxed),
        };
        let count = self
            .anomaly
            .lock()
            .ok()
            .and_then(|mut st| st.db_writes.record(now_ms, ANOMALY_DB_WRITE_THRESHOLD_PER_MIN));
        count.map(|c| {
            format!(
                "high SQLite write rate detected: {c} writes in 60s window (latest category={category})"
            )
        })
    }

    fn record_window_enum_at(&self, now_ms: u64) -> Option<String> {
        self.window_enum_calls.fetch_add(1, Ordering::Relaxed);
        let outcome = self
            .anomaly
            .lock()
            .ok()
            .map(|mut st| st.window_enums.record(now_ms));
        if let Some((peak, warning)) = outcome {
            self.window_enum_peak_per_min
                .fetch_max(peak, Ordering::Relaxed);
            warning
        } else {
            None
        }
    }

    fn record_pet_move(&self) {
        self.pet_window_moves.fetch_add(1, Ordering::Relaxed);
    }

    fn record_pet_emit(&self) {
        self.pet_state_emits.fetch_add(1, Ordering::Relaxed);
    }

    fn record_pet_deep_sleep(&self) {
        self.pet_deep_sleep_entries.fetch_add(1, Ordering::Relaxed);
    }

    fn record_sticky_hover_rpc(&self) {
        self.sticky_hover_rpcs.fetch_add(1, Ordering::Relaxed);
    }

    fn snapshot_at(&self, now_ms: u64) -> PerfTelemetrySnapshot {
        let started = self.started_at_ms.load(Ordering::Relaxed);
        PerfTelemetrySnapshot {
            uptime_ms: now_ms.saturating_sub(started),
            db_writes_notes: self.db_writes_notes.load(Ordering::Relaxed),
            db_writes_sticky: self.db_writes_sticky.load(Ordering::Relaxed),
            db_writes_pet: self.db_writes_pet.load(Ordering::Relaxed),
            db_writes_settings: self.db_writes_settings.load(Ordering::Relaxed),
            db_writes_other: self.db_writes_other.load(Ordering::Relaxed),
            window_enum_calls: self.window_enum_calls.load(Ordering::Relaxed),
            window_enum_peak_per_min: self.window_enum_peak_per_min.load(Ordering::Relaxed),
            pet_window_moves: self.pet_window_moves.load(Ordering::Relaxed),
            pet_state_emits: self.pet_state_emits.load(Ordering::Relaxed),
            pet_deep_sleep_entries: self.pet_deep_sleep_entries.load(Ordering::Relaxed),
            sticky_hover_rpcs: self.sticky_hover_rpcs.load(Ordering::Relaxed),
        }
    }
}

fn perf_telemetry() -> &'static PerfTelemetry {
    static TELEMETRY: OnceLock<PerfTelemetry> = OnceLock::new();
    TELEMETRY.get_or_init(|| PerfTelemetry::new_at(unix_now_ms() as u64))
}

pub fn record_db_write(category: &str) {
    if let Some(warning) = perf_telemetry().record_db_write_at(category, unix_now_ms() as u64) {
        record_log("WARN", "perf-telemetry", warning);
    }
}

pub fn record_window_enum() {
    if let Some(warning) = perf_telemetry().record_window_enum_at(unix_now_ms() as u64) {
        record_log("WARN", "perf-telemetry", warning);
    }
}

pub fn record_pet_move() {
    perf_telemetry().record_pet_move();
}

pub fn record_pet_emit() {
    perf_telemetry().record_pet_emit();
}

pub fn record_pet_deep_sleep() {
    perf_telemetry().record_pet_deep_sleep();
}

pub fn record_sticky_hover_rpc() {
    perf_telemetry().record_sticky_hover_rpc();
}

pub fn perf_telemetry_snapshot() -> PerfTelemetrySnapshot {
    perf_telemetry().snapshot_at(unix_now_ms() as u64)
}

fn format_panic_crash_report(
    now_ms: u128,
    thread_name: &str,
    location: &str,
    payload: &str,
    tail_entries: &[LogEntry],
) -> String {
    let safe_thread = redact_sensitive_text(thread_name, &[]);
    let safe_location = redact_sensitive_text(location, &[]);
    let safe_payload = redact_sensitive_text(payload, &[]);
    let mut crash_report = String::new();
    crash_report.push_str(&format!(
        "ZMemo Panic Crash Report\nTimestamp (UTC+08:00): {}\nVersion: {}\nPlatform: {} ({})\nThread: {}\nLocation: {}\nMessage: {}\n\n--- Last {} In-Memory Events (UTC+08:00) ---\n",
        format_utc8_millis_from_unix_ms(now_ms),
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH,
        safe_thread,
        safe_location,
        safe_payload,
        tail_entries.len(),
    ));
    for entry in tail_entries {
        let safe_source = redact_sensitive_text(&entry.source, &[]);
        let safe_message = redact_sensitive_text(&entry.message, &[]);
        crash_report.push_str(&format!(
            "[{}] [{}] [{}] {}\n",
            entry.timestamp, entry.level, safe_source, safe_message
        ));
    }
    crash_report
}

/// Install a chained panic hook that writes a single `crash-latest.log` file ONLY if Rust panics.
/// During normal operation, zero bytes are ever written to disk.
pub fn install_panic_hook(crash_dir: PathBuf) {
    let crash_path = crash_dir.join(CRASH_FILE_NAME);
    let _ = CRASH_LOG_PATH.set(crash_path.clone());

    PANIC_HOOK_INSTALLED.get_or_init(|| {
        let prev_hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let thread_name = std::thread::current()
                .name()
                .unwrap_or("unnamed")
                .to_string();
            let location = info
                .location()
                .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
                .unwrap_or_else(|| "unknown".to_string());
            let payload = if let Some(s) = info.payload().downcast_ref::<&str>() {
                (*s).to_string()
            } else if let Some(s) = info.payload().downcast_ref::<String>() {
                s.clone()
            } else {
                "non-string panic payload".to_string()
            };

            let tail_entries = buffer()
                .lock()
                .map(|g| g.tail(CRASH_TAIL_ENTRIES))
                .unwrap_or_default();

            let crash_report = format_panic_crash_report(
                unix_now_ms(),
                &thread_name,
                &location,
                &payload,
                &tail_entries,
            );

            if let Some(parent) = crash_path.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let _ = fs::write(&crash_path, crash_report);

            prev_hook(info);
        }));
    });
}

#[derive(Debug, Clone)]
pub struct StickySummary {
    pub target_type: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub always_on_top: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PetWindowDiagnostics {
    pub window_exists: bool,
    /// Actual OS window visibility read via `WebviewWindow::is_visible()`.
    pub actual_visible: Option<bool>,
    /// Native OS click-through state (`NSWindow::ignoresMouseEvents` on macOS,
    /// `WS_EX_TRANSPARENT` on Windows). `None` indicates unreadable/unknown (never guessed).
    pub native_click_through: Option<bool>,
    /// Expected click-through state inferred from active/configured desktop pet focus mode.
    pub expected_click_through: Option<bool>,
    /// Configured normal pet opacity percentage (`pet_opacity`) read directly from settings.
    pub pet_opacity_pct: Option<u8>,
    /// Configured ghost-mode pet opacity percentage (`pet_ghost_opacity`) read directly from settings.
    pub pet_ghost_opacity_pct: Option<u8>,
    /// Effective opacity percentage for the current focus mode (if determinable).
    pub effective_opacity_pct: Option<u8>,
    /// Whether the desktop pet runtime is currently parked off-work (`off_work_away`).
    pub off_work_away: Option<bool>,
}

#[derive(Debug, Clone)]
pub struct DiagnosticsSnapshot {
    pub app_version: String,
    pub os: String,
    pub arch: String,
    pub exported_at: String,
    pub monitors: Vec<MonitorRect>,
    pub drawer_state: Option<DrawerStateDto>,
    pub drawer_rect: Option<WindowRect>,
    pub open_stickies: Vec<StickySummary>,
    pub settings: Option<AppSettingsDto>,
    pub pet_state: Option<DesktopPetStateDto>,
    pub pet_window: PetWindowDiagnostics,
    pub perf: PerfTelemetrySnapshot,
    pub crash_log: Option<String>,
    pub logs: Vec<LogEntry>,
}

fn extract_pet_opacity_settings(settings: Option<&AppSettingsDto>) -> (Option<u8>, Option<u8>) {
    let Some(cfg) = settings else {
        return (None, None);
    };
    let normal = u8::try_from(normalize_pet_opacity(cfg.pet_opacity)).ok();
    let ghost = u8::try_from(normalize_pet_ghost_opacity(cfg.pet_ghost_opacity)).ok();
    (normal, ghost)
}

fn compute_expected_pet_click_through(
    pet_mode: Option<&str>,
    effective_focus_mode: Option<&str>,
    window_exists: bool,
) -> Option<bool> {
    let is_desktop = matches!(pet_mode, Some("desktop")) || window_exists;
    if !is_desktop {
        return None;
    }
    match effective_focus_mode.map(|s| s.trim().to_ascii_lowercase()).as_deref() {
        Some("ghost") => Some(true),
        Some("normal") | Some("muted") | Some("hidden") => Some(false),
        _ => None,
    }
}

fn compute_effective_pet_opacity(
    effective_focus_mode: Option<&str>,
    normal_pct: Option<u8>,
    ghost_pct: Option<u8>,
) -> Option<u8> {
    match effective_focus_mode.map(|s| s.trim().to_ascii_lowercase()).as_deref() {
        Some("hidden") => None,
        Some("ghost") => ghost_pct,
        Some("normal") | Some("muted") => normal_pct,
        _ => normal_pct,
    }
}

fn format_opt_pct(pct: Option<u8>) -> String {
    pct.map(|v| format!("{v}%"))
        .unwrap_or_else(|| "unset".to_string())
}

fn format_opt_bool(val: Option<bool>, none_label: &str) -> &'static str {
    match val {
        Some(true) => "true",
        Some(false) => "false",
        None => match none_label {
            "absent" => "absent",
            "n/a" => "n/a",
            _ => "unknown",
        },
    }
}

#[cfg(target_os = "macos")]
fn read_native_window_click_through(window: &tauri::WebviewWindow) -> Option<bool> {
    use objc2_app_kit::NSWindow;
    use objc2_foundation::MainThreadMarker;
    use std::time::Duration;

    fn read_on_main(win: &tauri::WebviewWindow) -> Option<bool> {
        let raw_ptr = win.ns_window().ok()?;
        if raw_ptr.is_null() {
            return None;
        }
        // SAFETY: `raw_ptr` is a live `NSWindow *` owned by Tauri and we are on the macOS main thread.
        unsafe {
            let ns_window = &*(raw_ptr as *const NSWindow);
            Some(ns_window.ignoresMouseEvents())
        }
    }

    if MainThreadMarker::new().is_some() {
        return read_on_main(window);
    }

    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    let win = window.clone();
    if window
        .run_on_main_thread(move || {
            let result = MainThreadMarker::new().and_then(|_| read_on_main(&win));
            let _ = tx.send(result);
        })
        .is_err()
    {
        return None;
    }
    rx.recv_timeout(Duration::from_millis(250)).ok().flatten()
}

#[cfg(target_os = "windows")]
fn read_native_window_click_through(window: &tauri::WebviewWindow) -> Option<bool> {
    use windows_sys::Win32::Foundation::{GetLastError, SetLastError, HWND};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetWindowLongPtrW, GWL_EXSTYLE, WS_EX_TRANSPARENT,
    };

    let raw_hwnd = window.hwnd().ok()?;
    let hwnd = raw_hwnd.0 as HWND;
    if hwnd.is_null() {
        return None;
    }
    // SAFETY: `hwnd` is a live Win32 window handle managed by Tauri; read-only style query.
    unsafe {
        SetLastError(0);
        let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        if ex_style == 0 && GetLastError() != 0 {
            return None;
        }
        Some(((ex_style as u32) & WS_EX_TRANSPARENT) != 0)
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn read_native_window_click_through(_window: &tauri::WebviewWindow) -> Option<bool> {
    None
}

fn resolve_pet_window_diagnostics(
    settings: Option<&AppSettingsDto>,
    pet_state: Option<&DesktopPetStateDto>,
    window_exists: bool,
    actual_visible: Option<bool>,
    native_click_through: Option<bool>,
) -> PetWindowDiagnostics {
    let (pet_opacity_pct, pet_ghost_opacity_pct) = extract_pet_opacity_settings(settings);

    // Only trust runtime engine DTO when the desktop-pet window actually exists; otherwise
    // compute focus/opacity from settings (e.g. in-window mode) so default engine state never
    // masquerades as an active desktop pet.
    let active_pet_state = if window_exists { pet_state } else { None };

    let pet_mode = settings.map(|cfg| cfg.pet_mode.as_str());
    let effective_focus_mode = active_pet_state
        .map(|p| p.focus_mode.as_str())
        .or_else(|| settings.map(|cfg| cfg.pet_focus_mode.as_str()));

    let expected_click_through =
        compute_expected_pet_click_through(pet_mode, effective_focus_mode, window_exists);
    let effective_opacity_pct =
        compute_effective_pet_opacity(effective_focus_mode, pet_opacity_pct, pet_ghost_opacity_pct);

    PetWindowDiagnostics {
        window_exists,
        actual_visible: if window_exists { actual_visible } else { None },
        native_click_through: if window_exists {
            native_click_through
        } else {
            None
        },
        expected_click_through,
        pet_opacity_pct,
        pet_ghost_opacity_pct,
        effective_opacity_pct,
        off_work_away: None,
    }
}

fn collect_pet_window_diagnostics(
    pet_win: Option<&tauri::WebviewWindow>,
    settings: Option<&AppSettingsDto>,
    pet_state: Option<&DesktopPetStateDto>,
) -> PetWindowDiagnostics {
    let (window_exists, actual_visible, native_click_through) = if let Some(win) = pet_win {
        (true, win.is_visible().ok(), read_native_window_click_through(win))
    } else {
        (false, None, None)
    };
    let mut diag = resolve_pet_window_diagnostics(
        settings,
        pet_state,
        window_exists,
        actual_visible,
        native_click_through,
    );
    if window_exists {
        diag.off_work_away = Some(pet::is_desktop_pet_off_work_away());
    }
    diag
}

/// Build a strictly sanitized human-readable diagnostics report.
/// NEVER includes note titles, note contents, group names, custom sticker image data, or pet chat bubbles.
pub fn format_diagnostics_report(snap: &DiagnosticsSnapshot) -> String {
    let mut out = String::with_capacity(8192);
    out.push_str("============================================================\n");
    out.push_str("ZMemo Diagnostics Report (Zero-SSD-Wear Memory Snapshot)\n");
    out.push_str("============================================================\n");
    out.push_str("[隐私说明] 本报告仅包含运行状态、显示器布局与系统错误日志，绝不包含任何便签标题、正文、分组名称或自定义贴纸图片。\n\n");

    out.push_str(&format!(
        "App Version : {}\nPlatform    : {} ({})\nExported    : {} (UTC+08:00)\nMemory Logs : {} / {} max\n\n",
        snap.app_version,
        snap.os,
        snap.arch,
        snap.exported_at,
        snap.logs.len(),
        MAX_LOG_ENTRIES
    ));

    out.push_str("--- Monitors ---\n");
    if snap.monitors.is_empty() {
        out.push_str("  (no monitors reported)\n");
    } else {
        for (i, m) in snap.monitors.iter().enumerate() {
            out.push_str(&format!(
                "  #{i}: bounds=({:.0},{:.0} {:.0}x{:.0}) work=({:.0},{:.0} {:.0}x{:.0}) scale={:.2} primary={}\n",
                m.x, m.y, m.width, m.height, m.work_x, m.work_y, m.work_width, m.work_height, m.scale_factor, m.is_primary
            ));
        }
    }
    out.push('\n');

    out.push_str("--- Drawer Window ---\n");
    if let Some(ref ds) = snap.drawer_state {
        out.push_str(&format!(
            "  collapsed={} pinned={} docked={} dockSide={} sleeping={}\n",
            ds.collapsed, ds.pinned, ds.docked, ds.dock_side, ds.sleeping
        ));
    } else {
        out.push_str("  state=(unavailable)\n");
    }
    if let Some(r) = snap.drawer_rect {
        out.push_str(&format!(
            "  rect=({:.1},{:.1} {:.1}x{:.1})\n",
            r.x, r.y, r.width, r.height
        ));
    }
    out.push('\n');

    out.push_str(&format!(
        "--- Open Sticky Windows ({}) ---\n",
        snap.open_stickies.len()
    ));
    if snap.open_stickies.is_empty() {
        out.push_str("  (none)\n");
    } else {
        for (i, st) in snap.open_stickies.iter().enumerate() {
            out.push_str(&format!(
                "  #{i}: type={} bounds=({:.1},{:.1} {:.1}x{:.1}) alwaysOnTop={}\n",
                st.target_type, st.x, st.y, st.width, st.height, st.always_on_top
            ));
        }
    }
    out.push('\n');

    out.push_str("--- Settings (Sanitized) ---\n");
    if let Some(ref cfg) = snap.settings {
        out.push_str(&format!(
            "  skinId={} resolvedPlatform={} dockSide={}\n",
            cfg.skin_id, cfg.resolved_platform, cfg.dock_side
        ));
        out.push_str(&format!(
            "  hoverExpandDelayMs={} leaveCollapseDelayMs={} autoArchiveDoneHours={}\n",
            cfg.hover_expand_delay_ms, cfg.leave_collapse_delay_ms, cfg.auto_archive_done_hours
        ));
        out.push_str(&format!(
            "  globalShortcut={} clickThroughShortcut={} soundEnabled={} contentProtected={} showInDockOrTaskbar={}\n",
            cfg.global_shortcut,
            cfg.click_through_shortcut,
            cfg.sound_enabled,
            cfg.content_protected,
            cfg.show_in_dock_or_taskbar
        ));
        out.push_str(&format!(
            "  petId={} petMode={} petFocusMode={} petInteractive={} petMischiefEnabled={} petActivityLevel={} petOpacity={} petGhostOpacity={}\n",
            cfg.pet_id,
            cfg.pet_mode,
            cfg.pet_focus_mode,
            cfg.pet_interactive,
            cfg.pet_mischief_enabled,
            cfg.pet_activity_level,
            format_opt_pct(snap.pet_window.pet_opacity_pct),
            format_opt_pct(snap.pet_window.pet_ghost_opacity_pct),
        ));
        out.push_str(&format!(
            "  autoCheckUpdates={} updateCheckIntervalMinutes={} autoInstallUpdates={} updateMirrorMode={} hasCustomMirror={} reminderPetAdvanceMinutes={} launchAtLogin={} hasCustomSticker={}\n",
            cfg.auto_check_updates,
            cfg.update_check_interval_minutes,
            cfg.auto_install_updates,
            cfg.update_mirror_mode,
            !cfg.update_mirror_url.is_empty(),
            cfg.reminder_pet_advance_minutes,
            cfg.launch_at_login,
            cfg.custom_sticker_data_url.is_some()
        ));
    } else {
        out.push_str("  (unavailable)\n");
    }
    out.push('\n');

    out.push_str("--- Desktop Pet Runtime ---\n");
    let pw = &snap.pet_window;
    // Never treat a default/stale engine DTO as active runtime when the desktop-pet window is absent.
    let active_pet_state = if pw.window_exists {
        snap.pet_state.as_ref()
    } else {
        None
    };
    let pet_mode_str = snap
        .settings
        .as_ref()
        .map(|s| s.pet_mode.as_str())
        .unwrap_or("unknown");
    let settings_focus_str = snap
        .settings
        .as_ref()
        .map(|s| s.pet_focus_mode.as_str())
        .unwrap_or("unknown");
    let runtime_focus_str = active_pet_state
        .map(|p| p.focus_mode.as_str())
        .unwrap_or("inactive");
    out.push_str(&format!(
        "  petMode={} settingsFocusMode={} runtimeFocusMode={}",
        pet_mode_str, settings_focus_str, runtime_focus_str
    ));
    if let Some(away) = pw.off_work_away {
        out.push_str(&format!(" offWorkAway={away}"));
    }
    out.push('\n');

    let visible_str = if !pw.window_exists {
        "absent"
    } else {
        format_opt_bool(pw.actual_visible, "unknown")
    };
    let (click_through_str, click_through_source) = if !pw.window_exists {
        ("absent", "window-absent")
    } else if let Some(native) = pw.native_click_through {
        (if native { "true" } else { "false" }, "native")
    } else {
        ("unknown", "unreadable")
    };
    let expected_ct_str = format_opt_bool(pw.expected_click_through, "n/a");
    out.push_str(&format!(
        "  windowExists={} actualVisible={} clickThrough={} (source={}, expected={})\n",
        pw.window_exists, visible_str, click_through_str, click_through_source, expected_ct_str
    ));

    let effective_focus = active_pet_state
        .map(|p| p.focus_mode.as_str())
        .or_else(|| snap.settings.as_ref().map(|s| s.pet_focus_mode.as_str()));
    let effective_opacity_str = if effective_focus == Some("hidden") {
        "hidden".to_string()
    } else {
        format_opt_pct(pw.effective_opacity_pct)
    };
    out.push_str(&format!(
        "  opacity: effective={} normal={} ghost={}\n",
        effective_opacity_str,
        format_opt_pct(pw.pet_opacity_pct),
        format_opt_pct(pw.pet_ghost_opacity_pct),
    ));

    if let Some(p) = active_pet_state {
        out.push_str(&format!(
            "  pos=({:.1},{:.1}) surface={} facing={} pose={} anim={} mood={} affection={} chasing={} sleeping={} anchoredZmemo={:?}\n",
            p.x, p.y, p.surface, p.facing, p.pose, p.anim, p.mood, p.affection, p.chasing_cursor, p.sleeping, p.anchored_zmemo_type
        ));
    } else {
        out.push_str("  runtime=(inactive)\n");
    }
    out.push('\n');

    out.push_str("--- Resource & Disk Health Summary (Zero-SSD-Wear) ---\n");
    let uptime_secs = snap.perf.uptime_ms as f64 / 1000.0;
    let uptime_mins = (uptime_secs / 60.0).max(1.0 / 60.0);
    let total_writes = snap.perf.total_db_writes();
    let writes_per_min = total_writes as f64 / uptime_mins;
    let window_enums_per_min = snap.perf.window_enum_calls as f64 / uptime_mins;
    out.push_str(&format!(
        "  uptime={:.1}s ({:.2} min) dbWritesTotal={} ({:.2}/min)\n",
        uptime_secs,
        uptime_secs / 60.0,
        total_writes,
        writes_per_min
    ));
    out.push_str(&format!(
        "  dbWritesByCategory: notes={} sticky={} pet={} settings={} other={}\n",
        snap.perf.db_writes_notes,
        snap.perf.db_writes_sticky,
        snap.perf.db_writes_pet,
        snap.perf.db_writes_settings,
        snap.perf.db_writes_other
    ));
    out.push_str(&format!(
        "  windowEnumCalls={} petWindowMoves={} petStateEmits={} petDeepSleepEntries={} stickyHoverRpcs={}\n",
        snap.perf.window_enum_calls,
        snap.perf.pet_window_moves,
        snap.perf.pet_state_emits,
        snap.perf.pet_deep_sleep_entries,
        snap.perf.sticky_hover_rpcs
    ));
    out.push_str(&format!(
        "  windowEnumRate: avg={:.2}/min peak60s={}/min\n\n",
        window_enums_per_min, snap.perf.window_enum_peak_per_min
    ));

    let mut extra_secrets: Vec<&str> = Vec::new();
    if let Some(ref cfg) = snap.settings {
        if !cfg.update_mirror_url.trim().is_empty() {
            extra_secrets.push(cfg.update_mirror_url.as_str());
        }
        if !cfg.pet_hook_token.trim().is_empty() {
            extra_secrets.push(cfg.pet_hook_token.as_str());
        }
        if let Some(ref data_url) = cfg.custom_sticker_data_url {
            if !data_url.trim().is_empty() {
                extra_secrets.push(data_url.as_str());
            }
        }
        if let Some(ref label) = cfg.custom_sticker_label {
            if !label.trim().is_empty() {
                extra_secrets.push(label.as_str());
            }
        }
    }

    if let Some(ref crash) = snap.crash_log {
        let redacted_crash = redact_sensitive_text(crash, &extra_secrets);
        let (bounded_crash, truncated) = truncate_utf8_bytes(&redacted_crash, MAX_CRASH_LOG_BYTES);
        out.push_str("--- Previous Crash Report (crash-latest.log) ---\n");
        out.push_str(bounded_crash);
        if truncated {
            if !bounded_crash.ends_with('\n') {
                out.push('\n');
            }
            out.push_str("... [crash log truncated at 16 KiB]\n");
        } else if !bounded_crash.ends_with('\n') {
            out.push('\n');
        }
        out.push('\n');
    }

    out.push_str(&format!(
        "--- In-Memory Ring Buffer ({} entries, UTC+08:00) ---\n",
        snap.logs.len()
    ));
    if snap.logs.is_empty() {
        out.push_str("  (no runtime logs recorded yet)\n");
    } else {
        for entry in &snap.logs {
            let safe_source = redact_sensitive_text(&entry.source, &extra_secrets);
            let safe_message = redact_sensitive_text(&entry.message, &extra_secrets);
            out.push_str(&format!(
                "[{}] [{}] [{}] {}\n",
                entry.timestamp, entry.level, safe_source, safe_message
            ));
        }
    }

    out
}

fn write_diagnostics_report_in_dir(
    target_dir: &Path,
    snap: &DiagnosticsSnapshot,
    export_now_ms: u128,
) -> Result<(PathBuf, String), String> {
    let content = format_diagnostics_report(snap);
    let filename_ts = format_utc8_filename_from_unix_ms(export_now_ms);
    write_unique_file_in_dir(
        target_dir,
        "zmemo-diagnostics",
        &filename_ts,
        "txt",
        &content,
    )
}

/// Export a single sanitized diagnostics text file to Downloads (fallback app log/data dir)
/// and reveal it in Finder / Explorer.
pub fn export_diagnostics_report(app: &AppHandle) -> Result<DiagnosticsExportDto, String> {
    let drawer_win = app.get_webview_window(DRAWER_LABEL);
    let monitors = drawer_win
        .as_ref()
        .map(collect_monitors)
        .unwrap_or_default();
    let drawer_rect = drawer_win.as_ref().and_then(read_current_window_rect);

    let (drawer_state, settings, open_stickies) = if let Some(state) = app.try_state::<AppState>() {
        let ds = state.drawer_state.lock().ok().map(|g| g.clone());
        let cfg = state.repo.get_settings().ok();
        let stickies = state
            .repo
            .list_open_sticky_windows()
            .unwrap_or_default()
            .into_iter()
            .map(|s| StickySummary {
                target_type: s.target_type,
                x: s.x,
                y: s.y,
                width: s.width,
                height: s.height,
                always_on_top: s.always_on_top,
            })
            .collect();
        (ds, cfg, stickies)
    } else {
        (None, None, Vec::new())
    };

    let pet_win = app.get_webview_window(pet::DESKTOP_PET_LABEL);
    // Only query runtime engine DTO when the desktop-pet window exists; otherwise report inactive.
    let pet_state = if pet_win.is_some() {
        pet::get_desktop_pet_state(app).ok()
    } else {
        None
    };
    let pet_window =
        collect_pet_window_diagnostics(pet_win.as_ref(), settings.as_ref(), pet_state.as_ref());
    let crash_log = CRASH_LOG_PATH
        .get()
        .and_then(|p| read_bounded_crash_log(p))
        .filter(|s| !s.trim().is_empty());
    let has_crash_log = crash_log.is_some();

    let logs = buffer()
        .lock()
        .map(|g| g.snapshot())
        .unwrap_or_default();
    let entry_count = logs.len();

    // Capture a single timestamp so the report header and filename always match exactly in UTC+08:00.
    let export_now_ms = unix_now_ms();
    let snap = DiagnosticsSnapshot {
        app_version: app.package_info().version.to_string(),
        os: std::env::consts::OS.to_string(),
        arch: std::env::consts::ARCH.to_string(),
        exported_at: format_utc8_millis_from_unix_ms(export_now_ms),
        monitors,
        drawer_state,
        drawer_rect,
        open_stickies,
        settings,
        pet_state,
        pet_window,
        perf: perf_telemetry_snapshot(),
        crash_log,
        logs,
    };

    let target_dir = resolve_export_directory(app)?;
    let (file_path, _file_name) = write_diagnostics_report_in_dir(&target_dir, &snap, export_now_ms)?;

    reveal_in_file_manager(&file_path);

    Ok(DiagnosticsExportDto {
        file_path: file_path.to_string_lossy().to_string(),
        entry_count,
        has_crash_log,
    })
}

pub(crate) fn resolve_export_directory(app: &AppHandle) -> Result<PathBuf, String> {
    if let Ok(dir) = app.path().download_dir() {
        return Ok(dir);
    }
    if let Ok(dir) = app.path().app_log_dir() {
        return Ok(dir);
    }
    app.path()
        .app_data_dir()
        .map_err(|e| format!("failed to resolve export directory: {e}"))
}

pub(crate) fn write_unique_file_in_dir(
    target_dir: &Path,
    base_stem: &str,
    timestamp: &str,
    ext: &str,
    content: &str,
) -> Result<(PathBuf, String), String> {
    fs::create_dir_all(target_dir)
        .map_err(|e| format!("failed to prepare export directory: {e}"))?;
    let clean_ext = ext.trim().trim_start_matches('.');
    for suffix in 0u32..1000 {
        let file_name = if suffix == 0 {
            format!("{base_stem}-{timestamp}.{clean_ext}")
        } else {
            format!("{base_stem}-{timestamp}-{suffix}.{clean_ext}")
        };
        let file_path = target_dir.join(&file_name);
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&file_path)
        {
            Ok(mut file) => {
                file.write_all(content.as_bytes())
                    .map_err(|e| format!("failed to write export file '{file_name}': {e}"))?;
                return Ok((file_path, file_name));
            }
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(err) => {
                return Err(format!("failed to create export file '{file_name}': {err}"));
            }
        }
    }
    Err(format!(
        "failed to allocate unique filename for {base_stem}-{timestamp}.{clean_ext}"
    ))
}

/// Write `content` cleanly into the resolved export directory (`Downloads`, falling back to
/// app log/data dir) with a timestamped, collision-safe filename and reveal it in Finder/Explorer.
pub(crate) fn write_unique_export_file(
    app: &AppHandle,
    base_stem: &str,
    ext: &str,
    content: &str,
) -> Result<(String, String), String> {
    let target_dir = resolve_export_directory(app)?;
    let ts = format_utc_now_filename();
    let (file_path, file_name) = write_unique_file_in_dir(&target_dir, base_stem, &ts, ext, content)?;
    reveal_in_file_manager(&file_path);
    Ok((file_path.to_string_lossy().to_string(), file_name))
}

#[cfg(any(target_os = "windows", test))]
fn normalize_windows_shell_path(path: &Path) -> String {
    let raw = path.to_string_lossy();
    if let Some(rest) = raw
        .strip_prefix(r"\\?\UNC\")
        .or_else(|| raw.strip_prefix(r"\\?\unc\"))
    {
        format!(r"\\{rest}")
    } else if let Some(rest) = raw.strip_prefix(r"\\?\") {
        rest.to_string()
    } else {
        raw.into_owned()
    }
}

#[cfg(any(target_os = "windows", test))]
fn format_windows_explorer_select_arg(path: &Path) -> String {
    let clean = normalize_windows_shell_path(path).replace('"', "");
    format!("/select,\"{clean}\"")
}

#[cfg(target_os = "windows")]
fn try_reveal_via_windows_shell_api(path: &Path) -> bool {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::System::Com::{
        CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED,
    };
    use windows_sys::Win32::UI::Shell::{
        ILCreateFromPathW, ILFree, SHOpenFolderAndSelectItems,
    };

    let normalized = normalize_windows_shell_path(path);
    let wide: Vec<u16> = OsStr::new(&normalized)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    unsafe {
        let hr_com = CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32);
        let should_uninit = hr_com >= 0;

        let pidl = ILCreateFromPathW(wide.as_ptr());
        let ok = if !pidl.is_null() {
            let hr = SHOpenFolderAndSelectItems(pidl, 0, std::ptr::null(), 0);
            ILFree(pidl);
            hr >= 0
        } else {
            false
        };

        if should_uninit {
            CoUninitialize();
        }
        ok
    }
}

pub(crate) fn reveal_in_file_manager(path: &Path) {
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open")
            .arg("-R")
            .arg(path)
            .spawn();
    }
    #[cfg(target_os = "windows")]
    {
        if !try_reveal_via_windows_shell_api(path) {
            use std::os::windows::process::CommandExt;
            let arg = format_windows_explorer_select_arg(path);
            let _ = std::process::Command::new("explorer").raw_arg(arg).spawn();
        }
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = path;
    }
}

/// Convert UNIX epoch milliseconds into `(year, month, day, hour, minute, second, millis)` in UTC.
/// Uses Howard Hinnant's branchless civil-from-days algorithm (zero external date crates).
fn utc_parts_from_unix_ms(ms: u128) -> (i64, u32, u32, u32, u32, u32, u32) {
    let millis = (ms % 1000) as u32;
    let total_secs = (ms / 1000) as i64;
    let days = total_secs.div_euclid(86_400);
    let secs_of_day = total_secs.rem_euclid(86_400) as u32;
    let hour = secs_of_day / 3600;
    let minute = (secs_of_day % 3600) / 60;
    let second = secs_of_day % 60;

    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64; // [0, 146096]
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365; // [0, 399]
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11]
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = (if mp < 10 { mp + 3 } else { mp - 9 }) as u32;
    let year = y + if month <= 2 { 1 } else { 0 };
    (year, month, day, hour, minute, second, millis)
}

fn unix_now_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
}

pub fn format_utc_now_millis() -> String {
    let (y, m, d, hh, mm, ss, ms) = utc_parts_from_unix_ms(unix_now_ms());
    format!("{y:04}-{m:02}-{d:02} {hh:02}:{mm:02}:{ss:02}.{ms:03}Z")
}

pub fn format_utc_now_filename() -> String {
    let (y, m, d, hh, mm, ss, _) = utc_parts_from_unix_ms(unix_now_ms());
    format!("{y:04}{m:02}{d:02}-{hh:02}{mm:02}{ss:02}")
}

fn utc8_parts_from_unix_ms(ms: u128) -> (i64, u32, u32, u32, u32, u32, u32) {
    utc_parts_from_unix_ms(ms.saturating_add(DIAGNOSTICS_TZ_OFFSET_MS))
}

pub fn format_utc8_millis_from_unix_ms(ms: u128) -> String {
    let (y, m, d, hh, mm, ss, frac_ms) = utc8_parts_from_unix_ms(ms);
    format!("{y:04}-{m:02}-{d:02} {hh:02}:{mm:02}:{ss:02}.{frac_ms:03}+08:00")
}

pub fn format_utc8_filename_from_unix_ms(ms: u128) -> String {
    let (y, m, d, hh, mm, ss, _) = utc8_parts_from_unix_ms(ms);
    format!("{y:04}{m:02}{d:02}-{hh:02}{mm:02}{ss:02}+0800")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ring_buffer_caps_at_500_entries_and_truncates_messages() {
        let mut ring = LogRingBuffer::default();
        for i in 0..620 {
            ring.push("warn", "test-src", &format!("event-{i}"));
        }
        assert_eq!(ring.entries.len(), MAX_LOG_ENTRIES);
        assert_eq!(ring.entries.front().unwrap().message, "event-120");
        assert_eq!(ring.entries.back().unwrap().message, "event-619");
        assert_eq!(ring.entries.back().unwrap().level, "WARN");

        // Long multiline payload gets flattened and capped cleanly
        let huge = format!("line1\nline2\t{}", "x".repeat(900));
        ring.push("error", "frontend/drawer", &huge);
        let last = ring.entries.back().unwrap();
        assert_eq!(last.level, "ERROR");
        assert!(!last.message.contains('\n'));
        assert!(last.message.ends_with("..."));
        assert!(last.message.chars().count() <= MAX_MESSAGE_CHARS + 3);
    }

    #[test]
    fn windows_explorer_select_arg_quotes_spaces_and_strips_extended_prefix() {
        let normal = Path::new(r"C:\Users\Alice Smith\Desktop\ZMemo-diagnostics.log");
        assert_eq!(
            format_windows_explorer_select_arg(normal),
            r#"/select,"C:\Users\Alice Smith\Desktop\ZMemo-diagnostics.log""#
        );

        let extended = Path::new(r"\\?\C:\Users\Alice Smith\AppData\Roaming\zmemo.log");
        assert_eq!(
            normalize_windows_shell_path(extended),
            r"C:\Users\Alice Smith\AppData\Roaming\zmemo.log"
        );
        assert_eq!(
            format_windows_explorer_select_arg(extended),
            r#"/select,"C:\Users\Alice Smith\AppData\Roaming\zmemo.log""#
        );

        let unc = Path::new(r"\\?\UNC\fileserver\team share\ZMemo\diag.txt");
        assert_eq!(
            normalize_windows_shell_path(unc),
            r"\\fileserver\team share\ZMemo\diag.txt"
        );
        assert_eq!(
            format_windows_explorer_select_arg(unc),
            r#"/select,"\\fileserver\team share\ZMemo\diag.txt""#
        );

        let comma = Path::new(r"\\?\C:\Users\Alice, Bob\Downloads\export, 1.txt");
        assert_eq!(
            normalize_windows_shell_path(comma),
            r"C:\Users\Alice, Bob\Downloads\export, 1.txt"
        );
        assert_eq!(
            format_windows_explorer_select_arg(comma),
            r#"/select,"C:\Users\Alice, Bob\Downloads\export, 1.txt""#
        );
    }

    #[test]
    fn diagnostics_report_sanitizes_custom_sticker_and_omits_user_notes() {
        let settings = AppSettingsDto {
            custom_sticker_data_url: Some(
                "data:image/png;base64,TOP_SECRET_STICKER_PAYLOAD".to_string(),
            ),
            custom_sticker_label: Some("secret-label".to_string()),
            ..Default::default()
        };

        let snap = DiagnosticsSnapshot {
            app_version: "0.1.0".to_string(),
            os: "windows".to_string(),
            arch: "x86_64".to_string(),
            exported_at: "2026-06-01 20:00:00.000+08:00".to_string(),
            monitors: vec![MonitorRect::simple(0.0, 0.0, 1920.0, 1080.0, true)],
            drawer_state: Some(DrawerStateDto {
                collapsed: false,
                pinned: false,
                docked: true,
                dock_side: "right".to_string(),
                sleeping: false,
            }),
            drawer_rect: Some(WindowRect {
                x: 1572.0,
                y: 250.0,
                width: 348.0,
                height: 580.0,
            }),
            open_stickies: vec![StickySummary {
                target_type: "compose".to_string(),
                x: 600.0,
                y: 400.0,
                width: 336.0,
                height: 112.0,
                always_on_top: true,
            }],
            settings: Some(settings),
            pet_state: None,
            pet_window: PetWindowDiagnostics::default(),
            perf: PerfTelemetrySnapshot::default(),
            crash_log: Some("simulated previous panic".to_string()),
            logs: vec![LogEntry {
                timestamp: "2026-06-01 19:59:59.000+08:00".to_string(),
                level: "INFO".to_string(),
                source: "boot".to_string(),
                message: "ZMemo started".to_string(),
            }],
        };

        let report = format_diagnostics_report(&snap);
        assert!(report.contains("Exported    : 2026-06-01 20:00:00.000+08:00 (UTC+08:00)"));
        assert!(report.contains("hasCustomSticker=true"));
        assert!(report.contains("simulated previous panic"));
        assert!(report.contains("[2026-06-01 19:59:59.000+08:00] [INFO] [boot] ZMemo started"));
        assert!(!report.contains("TOP_SECRET_STICKER_PAYLOAD"));
        assert!(!report.contains("secret-label"));
    }

    #[test]
    fn utc_and_utc8_conversion_handles_cross_day_cross_year_and_leap_year() {
        // 2026-01-01 00:00:00.123 UTC == 1767225600123 ms -> 2026-01-01 08:00:00.123+08:00
        let (y, m, d, hh, mm, ss, ms) = utc_parts_from_unix_ms(1_767_225_600_123);
        assert_eq!((y, m, d, hh, mm, ss, ms), (2026, 1, 1, 0, 0, 0, 123));
        assert_eq!(
            format_utc8_millis_from_unix_ms(1_767_225_600_123),
            "2026-01-01 08:00:00.123+08:00"
        );
        assert_eq!(
            format_utc8_filename_from_unix_ms(1_767_225_600_123),
            "20260101-080000+0800"
        );

        // Cross-day: 2026-06-01 16:30:45.678 UTC (1780331445678 ms) -> 2026-06-02 00:30:45.678+08:00
        let cross_day_ms: u128 = 1_780_331_445_678;
        assert_eq!(
            format_utc8_millis_from_unix_ms(cross_day_ms),
            "2026-06-02 00:30:45.678+08:00"
        );
        assert_eq!(
            format_utc8_filename_from_unix_ms(cross_day_ms),
            "20260602-003045+0800"
        );

        // Cross-year: 2026-12-31 15:59:59.999 UTC -> still 2026-12-31 23:59:59.999+08:00;
        //             2026-12-31 16:00:00.000 UTC -> 2027-01-01 00:00:00.000+08:00
        let before_new_year_ms: u128 = 1_798_732_799_999;
        let at_new_year_ms: u128 = 1_798_732_800_000;
        assert_eq!(
            format_utc8_millis_from_unix_ms(before_new_year_ms),
            "2026-12-31 23:59:59.999+08:00"
        );
        assert_eq!(
            format_utc8_filename_from_unix_ms(before_new_year_ms),
            "20261231-235959+0800"
        );
        assert_eq!(
            format_utc8_millis_from_unix_ms(at_new_year_ms),
            "2027-01-01 00:00:00.000+08:00"
        );
        assert_eq!(
            format_utc8_filename_from_unix_ms(at_new_year_ms),
            "20270101-000000+0800"
        );

        // Leap year cross-day: 2024-02-28 18:00:00.000 UTC (1709143200000 ms) -> 2024-02-29 02:00:00.000+08:00
        let leap_ms: u128 = 1_709_143_200_000;
        assert_eq!(
            format_utc8_millis_from_unix_ms(leap_ms),
            "2024-02-29 02:00:00.000+08:00"
        );
        assert_eq!(
            format_utc8_filename_from_unix_ms(leap_ms),
            "20240229-020000+0800"
        );

        // Ring buffer log entries & panic crash report both format timestamps in UTC+08:00
        let mut ring = LogRingBuffer::default();
        ring.push_at("info", "diag", "cross-year event", at_new_year_ms);
        assert_eq!(
            ring.entries.back().unwrap().timestamp,
            "2027-01-01 00:00:00.000+08:00"
        );
        let crash = format_panic_crash_report(
            at_new_year_ms,
            "main",
            "src/lib.rs:1:1",
            "boom",
            &ring.snapshot(),
        );
        assert!(crash.contains("Timestamp (UTC+08:00): 2027-01-01 00:00:00.000+08:00"));
        assert!(crash.contains("[2027-01-01 00:00:00.000+08:00] [INFO] [diag] cross-year event"));
    }

    #[test]
    fn diagnostics_export_uses_single_utc8_timestamp_and_never_overwrites_same_second() {
        let base =
            std::env::temp_dir().join(format!("zmemo-diag-export-test-{}", ulid::Ulid::new()));
        let export_ms: u128 = 1_798_732_800_456; // 2027-01-01 00:00:00.456+08:00

        let snap1 = DiagnosticsSnapshot {
            app_version: "0.2.2".to_string(),
            os: "macos".to_string(),
            arch: "aarch64".to_string(),
            exported_at: format_utc8_millis_from_unix_ms(export_ms),
            monitors: Vec::new(),
            drawer_state: None,
            drawer_rect: None,
            open_stickies: Vec::new(),
            settings: Some(AppSettingsDto::default()),
            pet_state: None,
            pet_window: PetWindowDiagnostics::default(),
            perf: PerfTelemetrySnapshot::default(),
            crash_log: None,
            logs: Vec::new(),
        };
        let mut snap2 = snap1.clone();
        snap2.logs.push(LogEntry {
            timestamp: format_utc8_millis_from_unix_ms(export_ms),
            level: "INFO".to_string(),
            source: "test".to_string(),
            message: "second export in same second".to_string(),
        });

        let (p1, n1) =
            write_diagnostics_report_in_dir(&base, &snap1, export_ms).expect("first diag export");
        let (p2, n2) = write_diagnostics_report_in_dir(&base, &snap2, export_ms + 200)
            .expect("second diag export in same second");

        assert_eq!(n1, "zmemo-diagnostics-20270101-000000+0800.txt");
        assert_eq!(n2, "zmemo-diagnostics-20270101-000000+0800-1.txt");
        let c1 = fs::read_to_string(&p1).unwrap();
        let c2 = fs::read_to_string(&p2).unwrap();
        assert!(c1.contains("Exported    : 2027-01-01 00:00:00.456+08:00 (UTC+08:00)"));
        assert!(!c1.contains("second export in same second"));
        assert!(c2.contains("second export in same second"));

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn diagnostics_report_includes_pet_mode_visibility_click_through_and_sanitized_opacity() {
        use crate::db::schema::META_APP_SETTINGS_JSON;
        use crate::db::{NoteRepository, UpdateSettingsInput};

        let repo = NoteRepository::open_in_memory().expect("open in-memory repo");

        // 1. Custom normalized opacity values + sensitive fields must never leak into report.
        let custom_settings = repo
            .update_settings(UpdateSettingsInput {
                pet_mode: Some("desktop".to_string()),
                pet_focus_mode: Some("ghost".to_string()),
                pet_opacity: Some(85),
                pet_ghost_opacity: Some(35),
                custom_sticker_data_url: Some(Some(
                    "data:image/png;base64,TOP_SECRET_STICKER_IMG".to_string(),
                )),
                custom_sticker_label: Some(Some("secret-sticker-name".to_string())),
                pet_hook_token: Some("SUPER_SECRET_HOOK_TOKEN_1234".to_string()),
                ..Default::default()
            })
            .expect("update custom settings");
        assert_eq!(custom_settings.pet_opacity, 85);
        assert_eq!(custom_settings.pet_ghost_opacity, 35);
        assert_eq!(
            extract_pet_opacity_settings(Some(&custom_settings)),
            (Some(85), Some(35))
        );

        let snap_native = DiagnosticsSnapshot {
            app_version: "0.2.2".to_string(),
            os: "macos".to_string(),
            arch: "aarch64".to_string(),
            exported_at: "2026-06-02 00:30:45.000+08:00".to_string(),
            monitors: Vec::new(),
            drawer_state: None,
            drawer_rect: None,
            open_stickies: Vec::new(),
            settings: Some(custom_settings.clone()),
            pet_state: None,
            pet_window: resolve_pet_window_diagnostics(
                Some(&custom_settings),
                None,
                true,
                Some(true),
                Some(true),
            ),
            perf: PerfTelemetrySnapshot::default(),
            crash_log: None,
            logs: Vec::new(),
        };
        let report_native = format_diagnostics_report(&snap_native);
        assert!(report_native
            .contains("petMode=desktop settingsFocusMode=ghost runtimeFocusMode=inactive"));
        assert!(report_native.contains(
            "windowExists=true actualVisible=true clickThrough=true (source=native, expected=true)"
        ));
        assert!(report_native.contains("opacity: effective=35% normal=85% ghost=35%"));
        assert!(!report_native.contains("TOP_SECRET_STICKER_IMG"));
        assert!(!report_native.contains("secret-sticker-name"));
        assert!(!report_native.contains("SUPER_SECRET_HOOK_TOKEN_1234"));

        // 2. Unreadable native click-through explicitly distinguishes `unknown` from `expected`.
        let mut snap_unreadable = snap_native.clone();
        snap_unreadable.pet_window =
            resolve_pet_window_diagnostics(Some(&custom_settings), None, true, None, None);
        let report_unreadable = format_diagnostics_report(&snap_unreadable);
        assert!(report_unreadable.contains(
            "windowExists=true actualVisible=unknown clickThrough=unknown (source=unreadable, expected=true)"
        ));

        // 3. Hidden focus mode reports effective opacity as hidden and expected click-through as false.
        let mut hidden_settings = custom_settings;
        hidden_settings.pet_focus_mode = "hidden".to_string();
        let mut snap_hidden = snap_native.clone();
        snap_hidden.settings = Some(hidden_settings.clone());
        snap_hidden.pet_window = resolve_pet_window_diagnostics(
            Some(&hidden_settings),
            None,
            true,
            Some(false),
            Some(false),
        );
        let report_hidden = format_diagnostics_report(&snap_hidden);
        assert!(report_hidden.contains(
            "windowExists=true actualVisible=false clickThrough=false (source=native, expected=false)"
        ));
        assert!(report_hidden.contains("opacity: effective=hidden normal=85% ghost=35%"));

        // 4. Legacy JSON missing opacity fields resolves to actual normalized defaults (100% / 42%),
        //    and out-of-range values clamp cleanly via repository normalization.
        repo.set_meta(
            META_APP_SETTINGS_JSON,
            r#"{"petMode":"in-window","petFocusMode":"ghost","customStickerDataUrl":"LEGACY_SECRET","petHookToken":"LEGACY_TOKEN"}"#,
        )
        .expect("seed legacy json without opacity");
        let legacy_in_window = repo.get_settings().expect("read normalized legacy settings");
        assert_eq!(legacy_in_window.pet_opacity, 100);
        assert_eq!(legacy_in_window.pet_ghost_opacity, 42);

        // Even if a default/stale engine DTO is attached while window_exists == false,
        // diagnostics must show `inactive` and compute in-window opacity from settings.
        let fake_default_engine_dto = DesktopPetStateDto {
            x: 200.0,
            y: 200.0,
            move_speed: 0.0,
            facing: "right".to_string(),
            surface: "floor".to_string(),
            pose: "sit".to_string(),
            anim: "none".to_string(),
            chasing_cursor: false,
            sleeping: false,
            bubble_text: Some("PRIVATE_BUBBLE_SHOULD_NEVER_LEAK".to_string()),
            ball_active: false,
            ball_x: 0.0,
            ball_y: 0.0,
            mood: "cozy".to_string(),
            affection: 20,
            bubble_kind: "chat".to_string(),
            anchored_zmemo_type: None,
            sprite_width: 68.0,
            window_size: 180.0,
            drag_tilt_deg: 0.0,
            landing_impact: 0.0,
            typing_pace: "normal".to_string(),
            bowl_state: "none".to_string(),
            companion_days: 1,
            focus_mode: "normal".to_string(),
            pending_boxes: 0,
            pomodoro_active: false,
            pomodoro_ends_at_ms: 0,
            pomodoro_note_id: None,
            pomodoro_note_title: None,
            active_props: Vec::new(),
            expedition_active: false,
            hook_state: None,
            hook_summary: None,
            active_micro_event: None,
            active_toy: None,
            scene_badge: None,
            skit_prop: None,
            bubble_placement: "top".to_string(),
            visible_top_in_stage: 0.0,
            bubble_wing_left: 0.0,
            bubble_wing_right: 0.0,
            bubble_wing_bottom: 0.0,
            native_toy_active: false,
            toy_world_x: None,
            toy_world_y: None,
        };
        let snap_in_window = DiagnosticsSnapshot {
            app_version: "0.2.2".to_string(),
            os: "macos".to_string(),
            arch: "aarch64".to_string(),
            exported_at: "2026-06-02 00:30:45.000+08:00".to_string(),
            monitors: Vec::new(),
            drawer_state: None,
            drawer_rect: None,
            open_stickies: Vec::new(),
            settings: Some(legacy_in_window.clone()),
            pet_window: resolve_pet_window_diagnostics(
                Some(&legacy_in_window),
                Some(&fake_default_engine_dto),
                false,
                None,
                None,
            ),
            pet_state: Some(fake_default_engine_dto),
            perf: PerfTelemetrySnapshot::default(),
            crash_log: None,
            logs: Vec::new(),
        };
        let report_in_window = format_diagnostics_report(&snap_in_window);
        assert!(report_in_window
            .contains("petMode=in-window settingsFocusMode=ghost runtimeFocusMode=inactive"));
        assert!(report_in_window.contains(
            "windowExists=false actualVisible=absent clickThrough=absent (source=window-absent, expected=n/a)"
        ));
        assert!(report_in_window.contains("opacity: effective=42% normal=100% ghost=42%"));
        assert!(report_in_window.contains("runtime=(inactive)"));
        assert!(!report_in_window.contains("pos=(200.0,200.0)"));
        assert!(!report_in_window.contains("LEGACY_SECRET"));
        assert!(!report_in_window.contains("LEGACY_TOKEN"));
        assert!(!report_in_window.contains("PRIVATE_BUBBLE_SHOULD_NEVER_LEAK"));

        // Clamped out-of-range values from persisted JSON normalize to 10% / 100%
        repo.set_meta(
            META_APP_SETTINGS_JSON,
            r#"{"petOpacity":3,"petGhostOpacity":250}"#,
        )
        .expect("seed out-of-range opacity");
        let clamped_cfg = repo.get_settings().expect("read clamped settings");
        assert_eq!(
            extract_pet_opacity_settings(Some(&clamped_cfg)),
            (Some(10), Some(100))
        );
    }

    #[test]
    fn perf_telemetry_counts_rate_limits_anomalies_and_formats_report() {
        let t0 = 1_000_000_u64;
        let telemetry = PerfTelemetry::new_at(t0);

        // First 20 DB writes inside 60s window should not warn
        for i in 0..20 {
            let cat = match i % 5 {
                0 => "notes",
                1 => "sticky",
                2 => "pet",
                3 => "settings",
                _ => "other",
            };
            assert!(
                telemetry.record_db_write_at(cat, t0 + i * 100).is_none(),
                "write #{i} should not exceed threshold"
            );
        }

        // 21st write in same 60s window triggers a single anomaly warning
        let warn1 = telemetry.record_db_write_at("sticky", t0 + 2_500);
        assert!(warn1.is_some(), "21st write in 60s should trigger anomaly warning");
        assert!(warn1.unwrap().contains("21 writes"));

        // Further writes inside the 5-minute cooldown must be suppressed (at most 1 WARN per 5 min)
        for i in 0..30 {
            assert!(
                telemetry
                    .record_db_write_at("sticky", t0 + 3_000 + i * 100)
                    .is_none(),
                "cooldown must suppress duplicate DB write warning"
            );
        }

        // After 5-minute cooldown + fresh 60s window, a new burst > 20 triggers again
        let t_after_cooldown = t0 + ANOMALY_WARN_COOLDOWN_MS + 5_000;
        for i in 0..20 {
            assert!(telemetry
                .record_db_write_at("notes", t_after_cooldown + i * 50)
                .is_none());
        }
        assert!(telemetry
            .record_db_write_at("notes", t_after_cooldown + 1_500)
            .is_some());

        // Single normal activity peak (41 calls in 60s + 7 calls over next 5 mins = 48 total in 6m)
        // must NOT trigger false window-enumeration warnings while keeping exact memory counts.
        for i in 0..41 {
            assert!(
                telemetry.record_window_enum_at(t0 + i * 250).is_none(),
                "isolated climb burst call #{i} must not warn"
            );
        }
        for (idx, offset_ms) in [65_000_u64, 130_000, 195_000, 260_000, 325_000, 340_000, 355_000]
            .into_iter()
            .enumerate()
        {
            assert!(
                telemetry.record_window_enum_at(t0 + offset_ms).is_none(),
                "quiet follow-up call #{idx} must not warn"
            );
        }

        telemetry.record_pet_move();
        telemetry.record_pet_move();
        telemetry.record_pet_emit();
        telemetry.record_pet_deep_sleep();
        telemetry.record_sticky_hover_rpc();

        let snap = telemetry.snapshot_at(t0 + 360_000);
        assert_eq!(snap.uptime_ms, 360_000);
        assert_eq!(snap.db_writes_notes, 25);
        assert_eq!(snap.db_writes_sticky, 35);
        assert_eq!(snap.db_writes_pet, 4);
        assert_eq!(snap.db_writes_settings, 4);
        assert_eq!(snap.db_writes_other, 4);
        assert_eq!(snap.total_db_writes(), 72);
        assert_eq!(snap.window_enum_calls, 48);
        assert_eq!(snap.window_enum_peak_per_min, 41);
        assert_eq!(snap.pet_window_moves, 2);
        assert_eq!(snap.pet_state_emits, 1);
        assert_eq!(snap.pet_deep_sleep_entries, 1);
        assert_eq!(snap.sticky_hover_rpcs, 1);

        let report_snap = DiagnosticsSnapshot {
            app_version: "0.1.2".to_string(),
            os: "macos".to_string(),
            arch: "aarch64".to_string(),
            exported_at: "2026-06-01 20:00:00.000+08:00".to_string(),
            monitors: Vec::new(),
            drawer_state: None,
            drawer_rect: None,
            open_stickies: Vec::new(),
            settings: Some(AppSettingsDto::default()),
            pet_state: None,
            pet_window: PetWindowDiagnostics::default(),
            perf: snap,
            crash_log: None,
            logs: Vec::new(),
        };
        let report = format_diagnostics_report(&report_snap);
        assert!(report.contains("--- Resource & Disk Health Summary (Zero-SSD-Wear) ---"));
        assert!(report.contains("dbWritesTotal=72"));
        assert!(report.contains("notes=25 sticky=35 pet=4 settings=4 other=4"));
        assert!(report.contains(
            "windowEnumCalls=48 petWindowMoves=2 petStateEmits=1 petDeepSleepEntries=1 stickyHoverRpcs=1"
        ));
        assert!(report.contains("windowEnumRate: avg=8.00/min peak60s=41/min"));
        assert!(report.contains("petActivityLevel=balanced"));
    }

    #[test]
    fn window_enum_anomaly_distinguishes_isolated_peaks_from_sustained_and_runaway_calls() {
        let t0 = 5_000_000_u64;

        // 1. Isolated peaks separated by a quiet minute or silent gap must NOT warn.
        let isolated = PerfTelemetry::new_at(t0);
        for i in 0..55 {
            assert!(isolated.record_window_enum_at(t0 + i * 250).is_none());
        }
        // Minute 2 is quiet (3 calls) -> resets elevated streak
        for i in 0..3 {
            assert!(isolated.record_window_enum_at(t0 + 65_000 + i * 1_000).is_none());
        }
        // Minute 3 has another 55-call climb peak -> still isolated, no warn
        for i in 0..55 {
            assert!(isolated.record_window_enum_at(t0 + 130_000 + i * 250).is_none());
        }
        // 2-minute silent gap followed by a 55-call peak -> gap resets streak, no warn
        for i in 0..55 {
            assert!(isolated.record_window_enum_at(t0 + 310_000 + i * 250).is_none());
        }
        let isolated_snap = isolated.snapshot_at(t0 + 360_000);
        assert_eq!(isolated_snap.window_enum_calls, 168);
        assert_eq!(isolated_snap.window_enum_peak_per_min, 55);

        // 2. Sustained elevated polling (> 40 calls/min for 3 consecutive 60s windows) MUST warn.
        let sustained = PerfTelemetry::new_at(t0);
        // Minute 1: 45 calls -> elevated streak = 1 (no warn yet)
        for i in 0..45 {
            assert!(sustained.record_window_enum_at(t0 + i * 500).is_none());
        }
        // Minute 2: 45 calls -> elevated streak = 2 (no warn yet)
        for i in 0..45 {
            assert!(sustained.record_window_enum_at(t0 + 60_000 + i * 500).is_none());
        }
        // Minute 3: first 40 calls do not warn, 41st call triggers sustained anomaly WARN
        for i in 0..40 {
            assert!(sustained.record_window_enum_at(t0 + 120_000 + i * 500).is_none());
        }
        let sustained_warn = sustained.record_window_enum_at(t0 + 120_000 + 40 * 500);
        assert!(
            sustained_warn
                .as_deref()
                .map(|m| m.contains("sustained high OS window enumeration rate"))
                .unwrap_or(false),
            "3rd consecutive elevated minute must trigger sustained WARN, got {sustained_warn:?}"
        );
        // Subsequent calls during 5-minute cooldown are suppressed
        assert!(sustained.record_window_enum_at(t0 + 120_000 + 41 * 500).is_none());
        assert_eq!(sustained.snapshot_at(t0 + 180_000).window_enum_calls, 132);

        // 3. Single-window runaway burst (> 180 calls in 60s) MUST warn immediately.
        let runaway = PerfTelemetry::new_at(t0);
        for i in 0..180 {
            assert!(runaway.record_window_enum_at(t0 + i * 100).is_none());
        }
        let burst_warn = runaway.record_window_enum_at(t0 + 18_000);
        assert!(
            burst_warn
                .as_deref()
                .map(|m| m.contains("runaway OS window enumeration burst"))
                .unwrap_or(false),
            "181st call in 60s must trigger runaway burst WARN, got {burst_warn:?}"
        );
        assert!(runaway.record_window_enum_at(t0 + 18_100).is_none());
        assert_eq!(runaway.snapshot_at(t0 + 20_000).window_enum_peak_per_min, 182);
    }

    #[test]
    fn write_unique_file_in_dir_avoids_collisions_and_writes_exact_content() {
        let base = std::env::temp_dir().join(format!("zmemo-export-test-{}", ulid::Ulid::new()));
        let (p1, n1) = write_unique_file_in_dir(&base, "zmemo-export", "20261221-150000", "md", "first")
            .expect("first export write");
        let (p2, n2) = write_unique_file_in_dir(&base, "zmemo-export", "20261221-150000", ".md", "second")
            .expect("second export write");

        assert_eq!(n1, "zmemo-export-20261221-150000.md");
        assert_eq!(n2, "zmemo-export-20261221-150000-1.md");
        assert_eq!(fs::read_to_string(&p1).unwrap(), "first");
        assert_eq!(fs::read_to_string(&p2).unwrap(), "second");

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn format_diagnostics_report_never_exposes_custom_mirror_url_or_encoded_path() {
        let mut settings = AppSettingsDto::default();
        settings.update_mirror_mode = "custom".to_string();
        settings.update_mirror_url =
            "https://corp-mirror.internal.test:8443/team%20alpha/secret-gw/".to_string();

        let report_snap = DiagnosticsSnapshot {
            app_version: "0.3.0".to_string(),
            os: "windows".to_string(),
            arch: "x86_64".to_string(),
            exported_at: "2026-12-24 20:00:00.000+08:00".to_string(),
            monitors: Vec::new(),
            drawer_state: None,
            drawer_rect: None,
            open_stickies: Vec::new(),
            settings: Some(settings),
            pet_state: None,
            pet_window: PetWindowDiagnostics::default(),
            perf: PerfTelemetry::new_at(0).snapshot_at(0),
            crash_log: None,
            logs: vec![LogEntry {
                timestamp: "2026-12-24 19:59:59.000+08:00".to_string(),
                level: "WARN".to_string(),
                source: "updater".to_string(),
                message: "update check via custom-mirror failed: network".to_string(),
            }],
        };

        let report = format_diagnostics_report(&report_snap);
        assert!(report.contains("updateMirrorMode=custom hasCustomMirror=true"));
        assert!(report.contains("reminderPetAdvanceMinutes=5"));
        assert!(report.contains("update check via custom-mirror failed: network"));
        for forbidden in [
            "corp-mirror",
            "internal.test",
            "8443",
            "secret-gw",
            "team%20alpha",
            "team alpha",
        ] {
            assert!(
                !report.contains(forbidden),
                "diagnostics report leaked sensitive custom mirror token '{forbidden}':\n{report}"
            );
        }
    }

    #[test]
    fn redact_sensitive_text_masks_paths_credentials_tokens_urls_and_handles_multibyte_utf8() {
        let custom_mirror = "https://private-mirror.corp.local:8443/secret-gw/";
        let hook_token = "zm_tok_super_secret_987654";

        let raw = format!(
            "failed reading /Users/alice/secret/zmemo.db and /home/devuser/.config and C:\\Users\\bob\\AppData\\Roaming\\zmemo; \
             url=https://user:pass@corp.internal/hook?k=1; \
             auth=Bearer tok_123; hdr=X-ZMemo-Token: header_secret_456; \
             mirror={custom_mirror} token={hook_token} 中文用户=/Users/张三/文档 🚀"
        );

        let redacted = redact_sensitive_text(&raw, &[custom_mirror, hook_token]);
        assert!(redacted.contains("/Users/[redacted]/secret/zmemo.db"));
        assert!(redacted.contains("/home/[redacted]/.config"));
        assert!(redacted.contains(r"C:\Users\[redacted]\AppData\Roaming\zmemo"));
        assert!(redacted.contains("https://[redacted-url]"));
        assert!(redacted.contains("Bearer [redacted]"));
        assert!(redacted.contains("X-ZMemo-Token: [redacted]"));
        assert!(redacted.contains("/Users/[redacted]/文档 🚀"));

        for forbidden in [
            "alice",
            "devuser",
            "bob",
            "user:pass",
            "corp.internal",
            "tok_123",
            "header_secret_456",
            "private-mirror",
            "secret-gw",
            "zm_tok_super_secret_987654",
            "张三",
        ] {
            assert!(
                !redacted.contains(forbidden),
                "redacted text leaked '{forbidden}': {redacted}"
            );
        }

        // Idempotency: running redaction a second time preserves the exact string
        assert_eq!(
            redact_sensitive_text(&redacted, &[custom_mirror, hook_token]),
            redacted
        );

        // Ring buffer and panic crash report both apply redaction automatically
        let mut ring = LogRingBuffer::default();
        ring.push_at(
            "ERROR",
            "hook",
            r"Bearer tok_123 failed at /Users/alice/secret and C:\Users\bob\AppData via https://user:pass@corp.internal/hook",
            1_798_732_800_000,
        );
        let entry = ring.entries.back().unwrap();
        assert!(!entry.message.contains("alice"));
        assert!(!entry.message.contains("bob"));
        assert!(!entry.message.contains("tok_123"));
        assert!(!entry.message.contains("corp.internal"));

        let crash = format_panic_crash_report(
            1_798_732_800_000,
            "worker",
            r"C:\Users\bob\src\main.rs:42:5",
            "panic at /Users/alice/secret with Bearer tok_123",
            &ring.snapshot(),
        );
        assert!(!crash.contains("alice"));
        assert!(!crash.contains("bob"));
        assert!(!crash.contains("tok_123"));
        assert!(!crash.contains("corp.internal"));

        // Exported diagnostics report redacts extra_secrets and truncates huge multibyte crash logs safely
        let mut settings = AppSettingsDto::default();
        settings.update_mirror_url = custom_mirror.to_string();
        settings.pet_hook_token = hook_token.to_string();
        let huge_multibyte_crash = format!(
            "secret={hook_token} mirror={custom_mirror} path=/Users/alice/secret {}",
            "崩溃日志🚀中文".repeat(2000)
        );
        let snap = DiagnosticsSnapshot {
            app_version: "0.3.1".to_string(),
            os: "macos".to_string(),
            arch: "aarch64".to_string(),
            exported_at: "2026-12-25 10:00:00.000+08:00".to_string(),
            monitors: Vec::new(),
            drawer_state: None,
            drawer_rect: None,
            open_stickies: Vec::new(),
            settings: Some(settings),
            pet_state: None,
            pet_window: PetWindowDiagnostics::default(),
            perf: PerfTelemetry::new_at(0).snapshot_at(0),
            crash_log: Some(huge_multibyte_crash),
            logs: vec![LogEntry {
                timestamp: "2026-12-25 09:59:59.000+08:00".to_string(),
                level: "WARN".to_string(),
                source: "updater".to_string(),
                message: format!("failed {custom_mirror} token={hook_token}"),
            }],
        };
        let report = format_diagnostics_report(&snap);
        assert!(report.contains("... [crash log truncated at 16 KiB]"));
        assert!(!report.contains("alice"));
        assert!(!report.contains(hook_token));
        assert!(!report.contains("private-mirror"));
    }
}
