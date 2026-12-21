use std::collections::VecDeque;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use tauri::{AppHandle, Manager};

use crate::db::{AppSettingsDto, DesktopPetStateDto, DiagnosticsExportDto, DrawerStateDto};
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

#[derive(Debug, Clone)]
pub struct LogEntry {
    pub timestamp_utc: String,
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
        if self.entries.len() >= MAX_LOG_ENTRIES {
            self.entries.pop_front();
        }
        self.entries.push_back(LogEntry {
            timestamp_utc: format_utc_now_millis(),
            level: normalize_level(level).to_string(),
            source: sanitize_inline(source, MAX_SOURCE_CHARS),
            message: sanitize_inline(message, MAX_MESSAGE_CHARS),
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
const ANOMALY_WINDOW_ENUM_THRESHOLD_PER_MIN: u64 = 40;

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

#[derive(Debug, Default)]
struct AnomalyState {
    db_writes: SlidingWindowLimiter,
    window_enums: SlidingWindowLimiter,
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
        let count = self.anomaly.lock().ok().and_then(|mut st| {
            st.window_enums
                .record(now_ms, ANOMALY_WINDOW_ENUM_THRESHOLD_PER_MIN)
        });
        count.map(|c| format!("high OS window enumeration rate detected: {c} calls in 60s window"))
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

            let mut crash_report = String::new();
            crash_report.push_str(&format!(
                "ZMemo Panic Crash Report\nTimestamp (UTC): {}\nVersion: {}\nPlatform: {} ({})\nThread: {}\nLocation: {}\nMessage: {}\n\n--- Last {} In-Memory Events ---\n",
                format_utc_now_millis(),
                env!("CARGO_PKG_VERSION"),
                std::env::consts::OS,
                std::env::consts::ARCH,
                thread_name,
                location,
                payload,
                tail_entries.len(),
            ));
            for entry in &tail_entries {
                crash_report.push_str(&format!(
                    "[{}] [{}] [{}] {}\n",
                    entry.timestamp_utc, entry.level, entry.source, entry.message
                ));
            }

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

#[derive(Debug, Clone)]
pub struct DiagnosticsSnapshot {
    pub app_version: String,
    pub os: String,
    pub arch: String,
    pub exported_utc: String,
    pub monitors: Vec<MonitorRect>,
    pub drawer_state: Option<DrawerStateDto>,
    pub drawer_rect: Option<WindowRect>,
    pub open_stickies: Vec<StickySummary>,
    pub settings: Option<AppSettingsDto>,
    pub pet_state: Option<DesktopPetStateDto>,
    pub perf: PerfTelemetrySnapshot,
    pub crash_log: Option<String>,
    pub logs: Vec<LogEntry>,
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
        "App Version : {}\nPlatform    : {} ({})\nExported UTC: {}\nMemory Logs : {} / {} max\n\n",
        snap.app_version,
        snap.os,
        snap.arch,
        snap.exported_utc,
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
            "  globalShortcut={} soundEnabled={} contentProtected={} showInDockOrTaskbar={}\n",
            cfg.global_shortcut,
            cfg.sound_enabled,
            cfg.content_protected,
            cfg.show_in_dock_or_taskbar
        ));
        out.push_str(&format!(
            "  petId={} petMode={} petInteractive={} petMischiefEnabled={} petActivityLevel={}\n",
            cfg.pet_id,
            cfg.pet_mode,
            cfg.pet_interactive,
            cfg.pet_mischief_enabled,
            cfg.pet_activity_level
        ));
        out.push_str(&format!(
            "  autoCheckUpdates={} updateCheckIntervalMinutes={} autoInstallUpdates={} launchAtLogin={} hasCustomSticker={}\n",
            cfg.auto_check_updates,
            cfg.update_check_interval_minutes,
            cfg.auto_install_updates,
            cfg.launch_at_login,
            cfg.custom_sticker_data_url.is_some()
        ));
    } else {
        out.push_str("  (unavailable)\n");
    }
    out.push('\n');

    out.push_str("--- Desktop Pet Runtime ---\n");
    if let Some(ref p) = snap.pet_state {
        out.push_str(&format!(
            "  pos=({:.1},{:.1}) surface={} facing={} pose={} anim={} mood={} affection={} chasing={} sleeping={} anchoredZmemo={:?}\n",
            p.x, p.y, p.surface, p.facing, p.pose, p.anim, p.mood, p.affection, p.chasing_cursor, p.sleeping, p.anchored_zmemo_type
        ));
    } else {
        out.push_str("  (inactive)\n");
    }
    out.push('\n');

    out.push_str("--- Resource & Disk Health Summary (Zero-SSD-Wear) ---\n");
    let uptime_secs = snap.perf.uptime_ms as f64 / 1000.0;
    let uptime_mins = (uptime_secs / 60.0).max(1.0 / 60.0);
    let total_writes = snap.perf.total_db_writes();
    let writes_per_min = total_writes as f64 / uptime_mins;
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
        "  windowEnumCalls={} petWindowMoves={} petStateEmits={} petDeepSleepEntries={} stickyHoverRpcs={}\n\n",
        snap.perf.window_enum_calls,
        snap.perf.pet_window_moves,
        snap.perf.pet_state_emits,
        snap.perf.pet_deep_sleep_entries,
        snap.perf.sticky_hover_rpcs
    ));

    if let Some(ref crash) = snap.crash_log {
        out.push_str("--- Previous Crash Report (crash-latest.log) ---\n");
        out.push_str(crash);
        if !crash.ends_with('\n') {
            out.push('\n');
        }
        out.push('\n');
    }

    out.push_str(&format!(
        "--- In-Memory Ring Buffer ({} entries) ---\n",
        snap.logs.len()
    ));
    if snap.logs.is_empty() {
        out.push_str("  (no runtime logs recorded yet)\n");
    } else {
        for entry in &snap.logs {
            out.push_str(&format!(
                "[{}] [{}] [{}] {}\n",
                entry.timestamp_utc, entry.level, entry.source, entry.message
            ));
        }
    }

    out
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

    let pet_state = pet::get_desktop_pet_state(app).ok();
    let crash_log = CRASH_LOG_PATH
        .get()
        .and_then(|p| fs::read_to_string(p).ok())
        .filter(|s| !s.trim().is_empty());
    let has_crash_log = crash_log.is_some();

    let logs = buffer()
        .lock()
        .map(|g| g.snapshot())
        .unwrap_or_default();
    let entry_count = logs.len();

    let snap = DiagnosticsSnapshot {
        app_version: app.package_info().version.to_string(),
        os: std::env::consts::OS.to_string(),
        arch: std::env::consts::ARCH.to_string(),
        exported_utc: format_utc_now_millis(),
        monitors,
        drawer_state,
        drawer_rect,
        open_stickies,
        settings,
        pet_state,
        perf: perf_telemetry_snapshot(),
        crash_log,
        logs,
    };

    let content = format_diagnostics_report(&snap);
    let target_dir = resolve_export_directory(app)?;
    fs::create_dir_all(&target_dir)
        .map_err(|e| format!("failed to prepare diagnostics export directory: {e}"))?;

    let filename = format!("zmemo-diagnostics-{}.txt", format_utc_now_filename());
    let file_path = target_dir.join(filename);
    fs::write(&file_path, content)
        .map_err(|e| format!("failed to write diagnostics report: {e}"))?;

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
fn format_windows_explorer_select_arg(path: &Path) -> String {
    let raw = path.to_string_lossy();
    let clean = raw.strip_prefix(r"\\?\").unwrap_or(&raw).replace('"', "");
    format!("/select,\"{clean}\"")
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
        use std::os::windows::process::CommandExt;
        let arg = format_windows_explorer_select_arg(path);
        let _ = std::process::Command::new("explorer").raw_arg(arg).spawn();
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
            format_windows_explorer_select_arg(extended),
            r#"/select,"C:\Users\Alice Smith\AppData\Roaming\zmemo.log""#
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
            exported_utc: "2026-06-01 12:00:00.000Z".to_string(),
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
            perf: PerfTelemetrySnapshot::default(),
            crash_log: Some("simulated previous panic".to_string()),
            logs: vec![LogEntry {
                timestamp_utc: "2026-06-01 11:59:59.000Z".to_string(),
                level: "INFO".to_string(),
                source: "boot".to_string(),
                message: "ZMemo started".to_string(),
            }],
        };

        let report = format_diagnostics_report(&snap);
        assert!(report.contains("hasCustomSticker=true"));
        assert!(report.contains("simulated previous panic"));
        assert!(report.contains("ZMemo started"));
        assert!(!report.contains("TOP_SECRET_STICKER_PAYLOAD"));
        assert!(!report.contains("secret-label"));
    }

    #[test]
    fn utc_civil_conversion_handles_known_epoch_timestamp() {
        // 2026-01-01 00:00:00.123 UTC == 1767225600123 ms
        let (y, m, d, hh, mm, ss, ms) = utc_parts_from_unix_ms(1_767_225_600_123);
        assert_eq!((y, m, d, hh, mm, ss, ms), (2026, 1, 1, 0, 0, 0, 123));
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

        // Window enum rate limit (> 40 in 60s window, 5-min cooldown)
        for i in 0..40 {
            assert!(telemetry.record_window_enum_at(t0 + i * 50).is_none());
        }
        assert!(telemetry.record_window_enum_at(t0 + 2_500).is_some());
        assert!(telemetry.record_window_enum_at(t0 + 2_600).is_none());

        telemetry.record_pet_move();
        telemetry.record_pet_move();
        telemetry.record_pet_emit();
        telemetry.record_pet_deep_sleep();
        telemetry.record_sticky_hover_rpc();

        let snap = telemetry.snapshot_at(t0 + 120_000);
        assert_eq!(snap.uptime_ms, 120_000);
        assert_eq!(snap.db_writes_notes, 25);
        assert_eq!(snap.db_writes_sticky, 35);
        assert_eq!(snap.db_writes_pet, 4);
        assert_eq!(snap.db_writes_settings, 4);
        assert_eq!(snap.db_writes_other, 4);
        assert_eq!(snap.total_db_writes(), 72);
        assert_eq!(snap.window_enum_calls, 42);
        assert_eq!(snap.pet_window_moves, 2);
        assert_eq!(snap.pet_state_emits, 1);
        assert_eq!(snap.pet_deep_sleep_entries, 1);
        assert_eq!(snap.sticky_hover_rpcs, 1);

        let report_snap = DiagnosticsSnapshot {
            app_version: "0.1.2".to_string(),
            os: "macos".to_string(),
            arch: "aarch64".to_string(),
            exported_utc: "2026-06-01 12:00:00.000Z".to_string(),
            monitors: Vec::new(),
            drawer_state: None,
            drawer_rect: None,
            open_stickies: Vec::new(),
            settings: Some(AppSettingsDto::default()),
            pet_state: None,
            perf: snap,
            crash_log: None,
            logs: Vec::new(),
        };
        let report = format_diagnostics_report(&report_snap);
        assert!(report.contains("--- Resource & Disk Health Summary (Zero-SSD-Wear) ---"));
        assert!(report.contains("dbWritesTotal=72"));
        assert!(report.contains("notes=25 sticky=35 pet=4 settings=4 other=4"));
        assert!(report.contains(
            "windowEnumCalls=42 petWindowMoves=2 petStateEmits=1 petDeepSleepEntries=1 stickyHoverRpcs=1"
        ));
        assert!(report.contains("petActivityLevel=balanced"));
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
}
