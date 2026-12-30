use std::cmp::Reverse;
use std::collections::{HashMap, VecDeque};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use crate::db::{
    generate_pet_hook_token, normalize_pet_hook_port, now_ms, AppSettingsDto, UpdateSettingsInput,
    DEFAULT_PET_HOOK_PORT,
};
use crate::state::AppState;
use crate::window::drawer::DRAWER_LABEL;
use crate::window::hub::HUB_LABEL;
use crate::window::pet::DESKTOP_PET_LABEL;
use crate::window::pet_rpg;

pub const EVENT_PET_HOOK_CHANGED: &str = "zmemo://pet-hook-changed";
pub const MAX_HOOK_SLOTS: usize = 16;
pub const DEFAULT_HOOK_TTL_SEC: u64 = 600;
pub const MIN_HOOK_TTL_SEC: u64 = 60;
pub const MAX_HOOK_TTL_SEC: u64 = 3600;
pub const SUCCESS_CELEBRATE_MS: i64 = 6_000;
pub const MAX_LABEL_CHARS: usize = 16;
pub const MAX_NOTE_CHARS: usize = 28;
pub const MAX_AGENT_ID_CHARS: usize = 64;
pub const MAX_SOURCE_APP_CHARS: usize = 48;
pub const MAX_SOURCE_BUNDLE_ID_CHARS: usize = 128;
pub const MAX_SOURCE_CWD_CHARS: usize = 256;
pub const MAX_REWARD_DEDUP_KEYS: usize = 64;
pub const MAX_REWARDS_PER_HOUR: usize = 12;
pub const MAX_HTTP_BODY_BYTES: usize = 2048;
const MAX_HTTP_HEADER_BYTES: usize = 8192;
const SOCKET_TIMEOUT_MS: u64 = 500;
const REQUEST_TOTAL_DEADLINE_MS: u64 = 2000;
const PORT_FALLBACK_SPAN: u16 = 9;

pub const VALID_HOOK_STATES: &[&str] = &[
    "idle",
    "thinking",
    "coding",
    "running",
    "success",
    "error",
    "needs_attention",
];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AgentHookItemDto {
    pub agent_id: String,
    pub label: String,
    pub state: String,
    pub note: Option<String>,
    pub updated_at_ms: i64,
    pub expires_at_ms: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_app: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_bundle_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_cwd: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_pid: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PetHookStatusDto {
    pub enabled: bool,
    pub running: bool,
    pub port: u16,
    pub token: String,
    pub active_agents: Vec<AgentHookItemDto>,
    pub primary_state: Option<String>,
    pub summary: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IncomingHookEvent {
    pub agent_id: String,
    #[serde(default)]
    pub label: Option<String>,
    pub state: String,
    #[serde(default)]
    pub note: Option<String>,
    #[serde(default)]
    pub event_id: Option<String>,
    #[serde(default)]
    pub ttl_sec: Option<u64>,
    #[serde(default)]
    pub source_app: Option<String>,
    #[serde(default)]
    pub source_bundle_id: Option<String>,
    #[serde(default)]
    pub source_cwd: Option<String>,
    #[serde(default)]
    pub source_pid: Option<u32>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ClearHookPayload {
    #[serde(default)]
    agent_id: Option<String>,
}

#[derive(Debug, Clone)]
struct AgentHookSlot {
    agent_id: String,
    label: String,
    state: String,
    note: Option<String>,
    updated_at_ms: i64,
    expires_at_ms: i64,
    source_app: Option<String>,
    source_bundle_id: Option<String>,
    source_cwd: Option<String>,
    source_pid: Option<u32>,
}

fn truncate_chars(raw: &str, max_chars: usize) -> String {
    raw.trim().chars().take(max_chars).collect()
}

fn normalize_opt_field(raw: Option<&str>, max_chars: usize) -> Option<String> {
    raw.map(|s| truncate_chars(s, max_chars))
        .filter(|s| !s.is_empty())
}

pub fn is_valid_hook_state(state: &str) -> bool {
    VALID_HOOK_STATES.contains(&state)
}

fn is_working_state(state: &str) -> bool {
    matches!(state, "running" | "coding" | "thinking")
}

fn default_state_text(state: &str) -> &'static str {
    match state {
        "needs_attention" => "需要你确认",
        "error" => "遇到异常",
        "success" => "任务完成 ✨",
        "running" => "运行命令中",
        "coding" => "编写代码中",
        "thinking" => "思考方案中",
        "idle" => "待命中",
        _ => "处理中",
    }
}

fn effective_rank(slot: &AgentHookSlot, now_ts_ms: i64) -> u8 {
    match slot.state.as_str() {
        "needs_attention" => 1,
        "error" => 2,
        "success" => {
            if now_ts_ms < slot.updated_at_ms.saturating_add(SUCCESS_CELEBRATE_MS) {
                3
            } else {
                6
            }
        }
        "running" | "coding" | "thinking" => 4,
        "idle" => 5,
        _ => 6,
    }
}

/// Pure in-memory multi-agent Hook state machine (0 disk I/O, 0 background timer threads).
pub struct PetHookCore {
    pub enabled: bool,
    pub running: bool,
    pub desired_port: u16,
    pub bound_port: u16,
    pub token: String,
    slots: HashMap<String, AgentHookSlot>,
    recent_reward_keys: VecDeque<String>,
    reward_timestamps_ms: VecDeque<i64>,
}

impl Default for PetHookCore {
    fn default() -> Self {
        Self {
            enabled: false,
            running: false,
            desired_port: DEFAULT_PET_HOOK_PORT,
            bound_port: DEFAULT_PET_HOOK_PORT,
            token: String::new(),
            slots: HashMap::new(),
            recent_reward_keys: VecDeque::with_capacity(MAX_REWARD_DEDUP_KEYS),
            reward_timestamps_ms: VecDeque::with_capacity(MAX_REWARDS_PER_HOUR),
        }
    }
}

impl PetHookCore {
    pub fn prune_expired(&mut self, now_ts_ms: i64) -> bool {
        let before = self.slots.len();
        self.slots.retain(|_, slot| slot.expires_at_ms > now_ts_ms);
        self.slots.len() != before
    }

    pub fn ingest_event(
        &mut self,
        input: IncomingHookEvent,
        allow_reward: bool,
        now_ts_ms: i64,
    ) -> Result<(PetHookStatusDto, bool), String> {
        let agent_id = truncate_chars(&input.agent_id, MAX_AGENT_ID_CHARS);
        if agent_id.is_empty() {
            return Err("agentId cannot be empty".to_string());
        }
        let state = input.state.trim().to_ascii_lowercase();
        if !is_valid_hook_state(&state) {
            return Err(format!("invalid hook state: {}", input.state));
        }

        let label = input
            .label
            .as_deref()
            .map(|s| truncate_chars(s, MAX_LABEL_CHARS))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| truncate_chars(&agent_id, MAX_LABEL_CHARS));

        let note = input
            .note
            .as_deref()
            .map(|s| truncate_chars(s, MAX_NOTE_CHARS))
            .filter(|s| !s.is_empty());

        let ttl_sec = input
            .ttl_sec
            .unwrap_or(DEFAULT_HOOK_TTL_SEC)
            .clamp(MIN_HOOK_TTL_SEC, MAX_HOOK_TTL_SEC);
        let expires_at_ms = now_ts_ms.saturating_add((ttl_sec as i64).saturating_mul(1000));

        self.prune_expired(now_ts_ms);

        // Posting `state == "idle"` cleanly dismisses that agent's card immediately.
        if state == "idle" {
            self.slots.remove(&agent_id);
            let status = self.status_dto(now_ts_ms, true);
            return Ok((status, false));
        }

        // Cap at MAX_HOOK_SLOTS (16): evict expired first (done above), then oldest by updated_at_ms.
        if !self.slots.contains_key(&agent_id) && self.slots.len() >= MAX_HOOK_SLOTS {
            if let Some(oldest_key) = self
                .slots
                .values()
                .min_by_key(|s| (s.updated_at_ms, s.agent_id.clone()))
                .map(|s| s.agent_id.clone())
            {
                self.slots.remove(&oldest_key);
            }
        }

        let prev = self.slots.get(&agent_id);
        let source_app = normalize_opt_field(input.source_app.as_deref(), MAX_SOURCE_APP_CHARS)
            .or_else(|| prev.and_then(|p| p.source_app.clone()));
        let source_bundle_id =
            normalize_opt_field(input.source_bundle_id.as_deref(), MAX_SOURCE_BUNDLE_ID_CHARS)
                .or_else(|| prev.and_then(|p| p.source_bundle_id.clone()));
        let source_cwd = normalize_opt_field(input.source_cwd.as_deref(), MAX_SOURCE_CWD_CHARS)
            .or_else(|| prev.and_then(|p| p.source_cwd.clone()));
        let source_pid = input
            .source_pid
            .filter(|&pid| pid > 0)
            .or_else(|| prev.and_then(|p| p.source_pid));

        self.slots.insert(
            agent_id.clone(),
            AgentHookSlot {
                agent_id: agent_id.clone(),
                label,
                state: state.clone(),
                note,
                updated_at_ms: now_ts_ms,
                expires_at_ms,
                source_app,
                source_bundle_id,
                source_cwd,
                source_pid,
            },
        );

        let granted_reward = if allow_reward && state == "success" {
            self.try_claim_success_reward(&agent_id, input.event_id.as_deref(), now_ts_ms)
        } else {
            false
        };

        let status = self.status_dto(now_ts_ms, true);
        Ok((status, granted_reward))
    }

    fn try_claim_success_reward(
        &mut self,
        agent_id: &str,
        event_id: Option<&str>,
        now_ts_ms: i64,
    ) -> bool {
        let cutoff = now_ts_ms.saturating_sub(3_600_000);
        while let Some(&front) = self.reward_timestamps_ms.front() {
            if front <= cutoff {
                self.reward_timestamps_ms.pop_front();
            } else {
                break;
            }
        }
        if self.reward_timestamps_ms.len() >= MAX_REWARDS_PER_HOUR {
            return false;
        }

        if let Some(eid) = event_id.map(str::trim).filter(|s| !s.is_empty()) {
            let dedup_key = format!("{agent_id}:{eid}");
            if self.recent_reward_keys.iter().any(|k| k == &dedup_key) {
                return false;
            }
            if self.recent_reward_keys.len() >= MAX_REWARD_DEDUP_KEYS {
                self.recent_reward_keys.pop_front();
            }
            self.recent_reward_keys.push_back(dedup_key);
        }

        self.reward_timestamps_ms.push_back(now_ts_ms);
        true
    }

    pub fn clear_agent(&mut self, agent_id: Option<&str>, now_ts_ms: i64) -> PetHookStatusDto {
        self.prune_expired(now_ts_ms);
        match agent_id.map(str::trim).filter(|s| !s.is_empty()) {
            Some(id) => {
                self.slots.remove(id);
            }
            None => {
                self.slots.clear();
            }
        }
        self.status_dto(now_ts_ms, true)
    }

    pub fn next_state_change_at_ms(&self, now_ts_ms: i64) -> Option<i64> {
        let mut earliest: Option<i64> = None;
        for slot in self.slots.values() {
            if slot.expires_at_ms > now_ts_ms {
                earliest = Some(match earliest {
                    Some(cur) => cur.min(slot.expires_at_ms),
                    None => slot.expires_at_ms,
                });
            }
            if slot.state == "success" {
                let celebrate_end = slot.updated_at_ms.saturating_add(SUCCESS_CELEBRATE_MS);
                if celebrate_end > now_ts_ms {
                    earliest = Some(match earliest {
                        Some(cur) => cur.min(celebrate_end),
                        None => celebrate_end,
                    });
                }
            }
        }
        earliest
    }

    fn arbitrate(
        &self,
        now_ts_ms: i64,
    ) -> (Option<String>, Option<String>, Vec<AgentHookItemDto>) {
        let mut active: Vec<&AgentHookSlot> = self
            .slots
            .values()
            .filter(|s| s.expires_at_ms > now_ts_ms)
            .collect();

        active.sort_by(|a, b| {
            let ra = effective_rank(a, now_ts_ms);
            let rb = effective_rank(b, now_ts_ms);
            (ra, Reverse(a.updated_at_ms), a.agent_id.as_str()).cmp(&(
                rb,
                Reverse(b.updated_at_ms),
                b.agent_id.as_str(),
            ))
        });

        let working_count = active.iter().filter(|s| is_working_state(&s.state)).count();

        let (primary_state, summary) = match active.first().copied() {
            Some(primary) if effective_rank(primary, now_ts_ms) <= 5 => {
                let other_working = active
                    .iter()
                    .filter(|s| s.agent_id != primary.agent_id && is_working_state(&s.state))
                    .count();

                let summary_text = match primary.state.as_str() {
                    "needs_attention" | "error" | "success" => {
                        let detail = primary
                            .note
                            .as_deref()
                            .unwrap_or_else(|| default_state_text(&primary.state));
                        let base = format!("[{}] {}", primary.label, detail);
                        if other_working > 0 {
                            format!("{base} · 另有 {other_working} 个干活中")
                        } else {
                            base
                        }
                    }
                    "running" | "coding" | "thinking" => {
                        if working_count >= 2 {
                            if let Some(note) = primary.note.as_deref() {
                                format!(
                                    "[{}] {} · 另有 {} 个干活中",
                                    primary.label, note, other_working
                                )
                            } else {
                                format!("{working_count} 个 Agent 正在并行干活…")
                            }
                        } else {
                            let detail = primary
                                .note
                                .as_deref()
                                .unwrap_or_else(|| default_state_text(&primary.state));
                            format!("[{}] {}", primary.label, detail)
                        }
                    }
                    _ => {
                        let detail = primary.note.as_deref().unwrap_or("待命中");
                        format!("[{}] {}", primary.label, detail)
                    }
                };

                (Some(primary.state.clone()), Some(summary_text))
            }
            _ => (None, None),
        };

        let items = active
            .into_iter()
            .map(|s| AgentHookItemDto {
                agent_id: s.agent_id.clone(),
                label: s.label.clone(),
                state: s.state.clone(),
                note: s.note.clone(),
                updated_at_ms: s.updated_at_ms,
                expires_at_ms: s.expires_at_ms,
                source_app: s.source_app.clone(),
                source_bundle_id: s.source_bundle_id.clone(),
                source_cwd: s.source_cwd.clone(),
                source_pid: s.source_pid,
            })
            .collect();

        (primary_state, summary, items)
    }

    pub fn resolve_jump_target(
        &mut self,
        agent_id: Option<&str>,
        now_ts_ms: i64,
    ) -> Option<crate::platform::window_focus::WindowFocusTarget> {
        self.prune_expired(now_ts_ms);
        let requested = agent_id.map(str::trim).filter(|s| !s.is_empty());
        let (_, _, items) = self.arbitrate(now_ts_ms);
        let chosen = match requested {
            Some(id) => items.into_iter().find(|item| item.agent_id == id),
            None => items.into_iter().next(),
        }?;
        Some(crate::platform::window_focus::WindowFocusTarget {
            agent_id: chosen.agent_id,
            label: chosen.label,
            source_app: chosen.source_app,
            source_bundle_id: chosen.source_bundle_id,
            source_cwd: chosen.source_cwd,
            source_pid: chosen.source_pid,
        })
    }

    pub fn status_dto(&mut self, now_ts_ms: i64, include_token: bool) -> PetHookStatusDto {
        self.prune_expired(now_ts_ms);
        let (primary_state, summary, active_agents) = self.arbitrate(now_ts_ms);
        PetHookStatusDto {
            enabled: self.enabled,
            running: self.running,
            port: if self.running {
                self.bound_port
            } else {
                self.desired_port
            },
            token: if include_token {
                self.token.clone()
            } else {
                String::new()
            },
            active_agents,
            primary_state,
            summary,
        }
    }
}

// ============================================================================
// Pure Stdlib Blocking 127.0.0.1 HTTP/1.1 Server (0% Idle CPU, 0 Disk I/O)
// ============================================================================

#[derive(Debug, Clone)]
struct HttpRequest {
    method: String,
    path: String,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

enum HttpParseError {
    BadRequest(&'static str),
    PayloadTooLarge,
}

fn apply_remaining_read_timeout(
    stream: &TcpStream,
    deadline: Instant,
) -> Result<(), HttpParseError> {
    let now = Instant::now();
    if now >= deadline {
        return Err(HttpParseError::BadRequest("request timeout"));
    }
    let remaining = deadline.saturating_duration_since(now);
    let per_read = Duration::from_millis(SOCKET_TIMEOUT_MS).min(remaining);
    let _ = stream.set_read_timeout(Some(per_read));
    Ok(())
}

fn read_http_request(stream: &mut TcpStream) -> Result<HttpRequest, HttpParseError> {
    let deadline = Instant::now() + Duration::from_millis(REQUEST_TOTAL_DEADLINE_MS);
    let mut buf = Vec::with_capacity(512);
    let mut chunk = [0u8; 512];
    let header_end;

    loop {
        apply_remaining_read_timeout(stream, deadline)?;
        let n = stream
            .read(&mut chunk)
            .map_err(|_| HttpParseError::BadRequest("failed to read request"))?;
        if n == 0 {
            return Err(HttpParseError::BadRequest("empty request"));
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(pos) = find_header_end(&buf) {
            header_end = pos;
            break;
        }
        if buf.len() > MAX_HTTP_HEADER_BYTES {
            return Err(HttpParseError::PayloadTooLarge);
        }
    }

    let header_str = std::str::from_utf8(&buf[..header_end])
        .map_err(|_| HttpParseError::BadRequest("invalid UTF-8 headers"))?;
    let mut lines = header_str.split("\r\n");
    let request_line = lines
        .next()
        .ok_or(HttpParseError::BadRequest("missing request line"))?;
    let mut req_parts = request_line.split_whitespace();
    let method = req_parts
        .next()
        .ok_or(HttpParseError::BadRequest("missing method"))?
        .to_ascii_uppercase();
    let raw_target = req_parts
        .next()
        .ok_or(HttpParseError::BadRequest("missing path"))?;
    let path = raw_target
        .split('?')
        .next()
        .unwrap_or(raw_target)
        .to_string();

    let mut headers = HashMap::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }

    let content_length: usize = match headers.get("content-length") {
        Some(raw) => raw
            .parse::<usize>()
            .map_err(|_| HttpParseError::BadRequest("invalid content-length"))?,
        None => 0,
    };

    if content_length > MAX_HTTP_BODY_BYTES {
        return Err(HttpParseError::PayloadTooLarge);
    }

    let body_start = header_end + 4;
    let mut body = if buf.len() > body_start {
        buf[body_start..].to_vec()
    } else {
        Vec::new()
    };

    let expects_continue = headers
        .get("expect")
        .map(|v| v.eq_ignore_ascii_case("100-continue"))
        .unwrap_or(false);
    if expects_continue && content_length > body.len() {
        let _ = stream.write_all(b"HTTP/1.1 100 Continue\r\n\r\n");
        let _ = stream.flush();
    }

    while body.len() < content_length {
        apply_remaining_read_timeout(stream, deadline)?;
        let remaining = content_length - body.len();
        let to_read = remaining.min(chunk.len());
        let n = stream
            .read(&mut chunk[..to_read])
            .map_err(|_| HttpParseError::BadRequest("truncated request body"))?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..n]);
    }
    if body.len() > MAX_HTTP_BODY_BYTES {
        return Err(HttpParseError::PayloadTooLarge);
    }
    body.truncate(content_length);

    Ok(HttpRequest {
        method,
        path,
        headers,
        body,
    })
}

fn find_header_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"\r\n\r\n")
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    let max_len = a.len().max(b.len());
    let mut diff = a.len() ^ b.len();
    for i in 0..max_len {
        let ba = a.get(i).copied().unwrap_or(0);
        let bb = b.get(i).copied().unwrap_or(0);
        diff |= (ba ^ bb) as usize;
    }
    diff == 0
}

fn write_json_response(stream: &mut TcpStream, status_code: u16, reason: &str, body_json: &str) {
    let bytes = body_json.as_bytes();
    let header = format!(
        "HTTP/1.1 {status_code} {reason}\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n\r\n",
        bytes.len()
    );
    let _ = stream.write_all(header.as_bytes());
    let _ = stream.write_all(bytes);
    let _ = stream.flush();
    let _ = stream.shutdown(std::net::Shutdown::Write);
    // Drain a small bounded wall-clock window of buffered request bytes so macOS/Windows deliver
    // FIN instead of TCP RST on early rejections (e.g., 401/403/413) without ever stalling on
    // trickle clients.
    let drain_deadline = Instant::now() + Duration::from_millis(25);
    let mut sink = [0u8; 1024];
    let mut drained = 0usize;
    while drained < 8192 {
        let remaining = drain_deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            break;
        }
        let _ = stream.set_read_timeout(Some(remaining));
        match stream.read(&mut sink) {
            Ok(0) | Err(_) => break,
            Ok(n) => drained += n,
        }
    }
}

#[derive(Debug, Clone)]
pub struct HookServerNotify {
    pub status: PetHookStatusDto,
    pub granted_reward: bool,
}

type HookNotifyCallback = Arc<dyn Fn(HookServerNotify) + Send + Sync>;

fn handle_http_connection(
    mut stream: TcpStream,
    core: &Arc<Mutex<PetHookCore>>,
    on_change: Option<&HookNotifyCallback>,
) {
    let timeout = Some(Duration::from_millis(SOCKET_TIMEOUT_MS));
    let _ = stream.set_read_timeout(timeout);
    let _ = stream.set_write_timeout(timeout);

    let req = match read_http_request(&mut stream) {
        Ok(r) => r,
        Err(HttpParseError::PayloadTooLarge) => {
            write_json_response(
                &mut stream,
                413,
                "Payload Too Large",
                r#"{"error":"payload too large"}"#,
            );
            return;
        }
        Err(HttpParseError::BadRequest(msg)) => {
            let body = serde_json::json!({ "error": msg }).to_string();
            write_json_response(&mut stream, 400, "Bad Request", &body);
            return;
        }
    };

    // Strict CSRF protection: reject ANY browser request bearing an Origin header.
    if req.headers.contains_key("origin") {
        write_json_response(
            &mut stream,
            403,
            "Forbidden",
            r#"{"error":"origin header not allowed"}"#,
        );
        return;
    }

    // Strict local bearer token check via X-ZMemo-Token.
    let provided_token = req
        .headers
        .get("x-zmemo-token")
        .map(String::as_str)
        .unwrap_or("");
    let token_valid = core
        .lock()
        .map(|guard| {
            !guard.token.is_empty()
                && constant_time_eq(guard.token.as_bytes(), provided_token.as_bytes())
        })
        .unwrap_or(false);
    if !token_valid {
        write_json_response(
            &mut stream,
            401,
            "Unauthorized",
            r#"{"error":"invalid or missing X-ZMemo-Token"}"#,
        );
        return;
    }

    let ts = now_ms();
    match (req.method.as_str(), req.path.as_str()) {
        ("GET", "/pet-hook/status") => {
            let status = match core.lock() {
                Ok(mut guard) => guard.status_dto(ts, false),
                Err(_) => {
                    write_json_response(
                        &mut stream,
                        500,
                        "Internal Server Error",
                        r#"{"error":"hook state poisoned"}"#,
                    );
                    return;
                }
            };
            let body = serde_json::to_string(&status).unwrap_or_else(|_| "{}".to_string());
            write_json_response(&mut stream, 200, "OK", &body);
        }
        ("POST", "/pet-hook") => {
            let parsed: IncomingHookEvent = match serde_json::from_slice(&req.body) {
                Ok(v) => v,
                Err(_) => {
                    write_json_response(
                        &mut stream,
                        400,
                        "Bad Request",
                        r#"{"error":"invalid JSON payload"}"#,
                    );
                    return;
                }
            };
            let result = match core.lock() {
                Ok(mut guard) => guard.ingest_event(parsed, true, ts),
                Err(_) => Err("hook state poisoned".to_string()),
            };
            match result {
                Ok((full_status, granted_reward)) => {
                    let mut http_status = full_status.clone();
                    http_status.token.clear();
                    let body =
                        serde_json::to_string(&http_status).unwrap_or_else(|_| "{}".to_string());
                    write_json_response(&mut stream, 200, "OK", &body);
                    if let Some(cb) = on_change {
                        cb(HookServerNotify {
                            status: full_status,
                            granted_reward,
                        });
                    }
                }
                Err(msg) => {
                    let body = serde_json::json!({ "error": msg }).to_string();
                    write_json_response(&mut stream, 400, "Bad Request", &body);
                }
            }
        }
        ("POST", "/pet-hook/clear") => {
            let payload: ClearHookPayload = if req.body.is_empty() {
                ClearHookPayload::default()
            } else {
                match serde_json::from_slice(&req.body) {
                    Ok(v) => v,
                    Err(_) => {
                        write_json_response(
                            &mut stream,
                            400,
                            "Bad Request",
                            r#"{"error":"invalid JSON payload"}"#,
                        );
                        return;
                    }
                }
            };
            let full_status = match core.lock() {
                Ok(mut guard) => guard.clear_agent(payload.agent_id.as_deref(), ts),
                Err(_) => {
                    write_json_response(
                        &mut stream,
                        500,
                        "Internal Server Error",
                        r#"{"error":"hook state poisoned"}"#,
                    );
                    return;
                }
            };
            let mut http_status = full_status.clone();
            http_status.token.clear();
            let body = serde_json::to_string(&http_status).unwrap_or_else(|_| "{}".to_string());
            write_json_response(&mut stream, 200, "OK", &body);
            if let Some(cb) = on_change {
                cb(HookServerNotify {
                    status: full_status,
                    granted_reward: false,
                });
            }
        }
        ("DELETE", path) if path.starts_with("/pet-hook/") => {
            let raw_id = path.trim_start_matches("/pet-hook/");
            let decoded = percent_decode(raw_id);
            let target = if decoded.trim().is_empty() {
                None
            } else {
                Some(decoded)
            };
            let full_status = match core.lock() {
                Ok(mut guard) => guard.clear_agent(target.as_deref(), ts),
                Err(_) => {
                    write_json_response(
                        &mut stream,
                        500,
                        "Internal Server Error",
                        r#"{"error":"hook state poisoned"}"#,
                    );
                    return;
                }
            };
            let mut http_status = full_status.clone();
            http_status.token.clear();
            let body = serde_json::to_string(&http_status).unwrap_or_else(|_| "{}".to_string());
            write_json_response(&mut stream, 200, "OK", &body);
            if let Some(cb) = on_change {
                cb(HookServerNotify {
                    status: full_status,
                    granted_reward: false,
                });
            }
        }
        _ => {
            write_json_response(&mut stream, 404, "Not Found", r#"{"error":"not found"}"#);
        }
    }
}

struct HookServerHandle {
    desired_port: u16,
    bound_port: u16,
    stop_flag: Arc<AtomicBool>,
    stopped_signal: Arc<(Mutex<bool>, Condvar)>,
    join_handle: Option<JoinHandle<()>>,
}

impl HookServerHandle {
    fn start(
        desired_port: u16,
        core: Arc<Mutex<PetHookCore>>,
        on_change: Option<HookNotifyCallback>,
    ) -> Result<Self, String> {
        let (listener, bound_port) = bind_loopback_with_fallback(desired_port)?;
        let stop_flag = Arc::new(AtomicBool::new(false));
        let stop_clone = Arc::clone(&stop_flag);
        let stopped_signal = Arc::new((Mutex::new(false), Condvar::new()));
        let stopped_clone = Arc::clone(&stopped_signal);
        let core_clone = Arc::clone(&core);

        if let Ok(mut guard) = core.lock() {
            guard.running = true;
            guard.desired_port = desired_port;
            guard.bound_port = bound_port;
        }

        let join_handle = thread::Builder::new()
            .name("zmemo-pet-hook".to_string())
            .spawn(move || {
                loop {
                    match listener.accept() {
                        Ok((stream, _peer)) => {
                            if stop_clone.load(Ordering::SeqCst) {
                                break;
                            }
                            handle_http_connection(stream, &core_clone, on_change.as_ref());
                        }
                        Err(_) => {
                            if stop_clone.load(Ordering::SeqCst) {
                                break;
                            }
                            // Brief backoff only on transient OS accept errors
                            thread::sleep(Duration::from_millis(50));
                        }
                    }
                }
                if let Ok(mut guard) = core_clone.lock() {
                    guard.running = false;
                }
                let (lock, cvar) = &*stopped_clone;
                if let Ok(mut done) = lock.lock() {
                    *done = true;
                    cvar.notify_all();
                }
            })
            .map_err(|e| format!("failed to spawn pet-hook thread: {e}"))?;

        Ok(Self {
            desired_port,
            bound_port,
            stop_flag,
            stopped_signal,
            join_handle: Some(join_handle),
        })
    }

    fn stop(mut self, core: &Arc<Mutex<PetHookCore>>) {
        self.stop_flag.store(true, Ordering::SeqCst);
        let addr = SocketAddr::from(([127, 0, 0, 1], self.bound_port));
        let deadline = Instant::now() + Duration::from_millis(500);
        let (lock, cvar) = &*self.stopped_signal;

        for attempt in 0..2 {
            let _ = TcpStream::connect_timeout(&addr, Duration::from_millis(120));
            let wait_step = if attempt == 0 {
                Duration::from_millis(250)
            } else {
                deadline.saturating_duration_since(Instant::now())
            };
            if wait_step.is_zero() {
                break;
            }
            if let Ok(guard) = lock.lock() {
                let (done_guard, _) = cvar
                    .wait_timeout_while(guard, wait_step, |done| !*done)
                    .unwrap_or_else(|e| e.into_inner());
                if *done_guard {
                    break;
                }
            }
        }

        let exited = lock.lock().map(|g| *g).unwrap_or(false);
        if exited {
            if let Some(handle) = self.join_handle.take() {
                let _ = handle.join();
            }
        } else {
            // Detach if an in-flight connection did not finish within 500ms so app quit never hangs.
            let _ = self.join_handle.take();
        }
        if let Ok(mut guard) = core.lock() {
            guard.running = false;
        }
    }
}

fn bind_loopback_with_fallback(desired_port: u16) -> Result<(TcpListener, u16), String> {
    if desired_port == 0 {
        let listener = TcpListener::bind(("127.0.0.1", 0))
            .map_err(|e| format!("failed to bind 127.0.0.1:0: {e}"))?;
        let actual = listener
            .local_addr()
            .map_err(|e| format!("failed to query bound port: {e}"))?
            .port();
        return Ok((listener, actual));
    }
    let end = desired_port.saturating_add(PORT_FALLBACK_SPAN);
    let mut last_err = String::new();
    for port in desired_port..=end {
        match TcpListener::bind(("127.0.0.1", port)) {
            Ok(listener) => return Ok((listener, port)),
            Err(err) => last_err = err.to_string(),
        }
    }
    Err(format!(
        "failed to bind 127.0.0.1:{desired_port}..={end}: {last_err}"
    ))
}

// ============================================================================
// Global Runtime Singleton & AppHandle Integration
// ============================================================================

struct HookRuntime {
    core: Arc<Mutex<PetHookCore>>,
    server: Mutex<Option<HookServerHandle>>,
}

fn hook_runtime() -> &'static HookRuntime {
    static RUNTIME: OnceLock<HookRuntime> = OnceLock::new();
    RUNTIME.get_or_init(|| HookRuntime {
        core: Arc::new(Mutex::new(PetHookCore::default())),
        server: Mutex::new(None),
    })
}

pub fn emit_hook_changed(app: &AppHandle, dto: &PetHookStatusDto) {
    for label in [HUB_LABEL, DESKTOP_PET_LABEL, DRAWER_LABEL] {
        if app.get_webview_window(label).is_some() {
            let _ = app.emit_to(label, EVENT_PET_HOOK_CHANGED, dto);
        }
    }
    if let Some(host_label) = crate::window::pet::current_inwindow_pet_host_label() {
        if host_label.starts_with("sticky-") && app.get_webview_window(&host_label).is_some() {
            let _ = app.emit_to(&host_label, EVENT_PET_HOOK_CHANGED, dto);
        }
    }
}

fn notify_app_of_hook_update(app: &AppHandle, status: &PetHookStatusDto, granted_reward: bool) {
    if granted_reward {
        pet_rpg::record_hook_success_reward(app);
    }
    crate::window::pet::sync_hook_status_to_pet(
        app,
        status.primary_state.clone(),
        status.summary.clone(),
        true,
    );
    emit_hook_changed(app, status);
}

/// Synchronize the in-memory HTTP Hook listener with persisted `AppSettingsDto`.
/// Spawns ZERO threads when `pet_hook_enabled == false`.
pub fn sync_from_settings(app: &AppHandle, settings: &AppSettingsDto) {
    let rt = hook_runtime();
    let desired_port = normalize_pet_hook_port(settings.pet_hook_port);
    let mut token = settings.pet_hook_token.trim().to_string();

    if settings.pet_hook_enabled && token.is_empty() {
        let generated = generate_pet_hook_token();
        if let Some(state) = app.try_state::<AppState>() {
            if let Ok(updated) = state.repo.update_settings(UpdateSettingsInput {
                pet_hook_token: Some(generated.clone()),
                ..Default::default()
            }) {
                token = updated.pet_hook_token;
            } else {
                token = generated;
            }
        } else {
            token = generated;
        }
    }

    if let Ok(mut core) = rt.core.lock() {
        core.enabled = settings.pet_hook_enabled;
        core.desired_port = desired_port;
        core.token = token;
    }

    let mut server_guard = match rt.server.lock() {
        Ok(g) => g,
        Err(_) => return,
    };

    if !settings.pet_hook_enabled {
        if let Some(handle) = server_guard.take() {
            handle.stop(&rt.core);
            crate::diagnostics::record_log("INFO", "pet-hook", "stopped local pet HTTP hook server");
        }
        if let Ok(mut core) = rt.core.lock() {
            core.slots.clear();
        }
        drop(server_guard);
        let status = get_pet_hook_status();
        crate::window::pet_agent_hooks::sync_runtime_client_config(
            app,
            false,
            status.port,
            &status.token,
        );
        crate::window::pet::sync_hook_status_to_pet(
            app,
            status.primary_state.clone(),
            status.summary.clone(),
            true,
        );
        emit_hook_changed(app, &status);
        return;
    }

    let need_restart = match server_guard.as_ref() {
        Some(existing) => existing.desired_port != desired_port,
        None => true,
    };

    if need_restart {
        if let Some(prev) = server_guard.take() {
            prev.stop(&rt.core);
        }
        let app_handle = app.clone();
        let callback: HookNotifyCallback = Arc::new(move |notify: HookServerNotify| {
            notify_app_of_hook_update(&app_handle, &notify.status, notify.granted_reward);
        });
        match HookServerHandle::start(desired_port, Arc::clone(&rt.core), Some(callback)) {
            Ok(handle) => {
                crate::diagnostics::record_log(
                    "INFO",
                    "pet-hook",
                    format!("listening on 127.0.0.1:{}", handle.bound_port),
                );
                *server_guard = Some(handle);
            }
            Err(err) => {
                crate::diagnostics::record_log(
                    "WARN",
                    "pet-hook",
                    format!("failed to start local pet HTTP hook server: {err}"),
                );
                if let Ok(mut core) = rt.core.lock() {
                    core.running = false;
                }
            }
        }
    }

    drop(server_guard);
    let status = get_pet_hook_status();
    crate::window::pet_agent_hooks::sync_runtime_client_config(
        app,
        status.enabled && status.running,
        status.port,
        &status.token,
    );
    emit_hook_changed(app, &status);
}

/// Cleanly stop the local HTTP Hook thread on app exit.
pub fn stop() {
    let rt = hook_runtime();
    if let Ok(mut server_guard) = rt.server.lock() {
        if let Some(handle) = server_guard.take() {
            handle.stop(&rt.core);
        }
    }
}

pub fn get_pet_hook_status() -> PetHookStatusDto {
    let rt = hook_runtime();
    let ts = now_ms();
    match rt.core.lock() {
        Ok(mut guard) => guard.status_dto(ts, true),
        Err(_) => PetHookStatusDto {
            enabled: false,
            running: false,
            port: DEFAULT_PET_HOOK_PORT,
            token: String::new(),
            active_agents: Vec::new(),
            primary_state: None,
            summary: None,
        },
    }
}

/// Return current arbitrated `(primary_state, summary)` lazily without waking any server thread.
pub fn current_pet_hook_display() -> (Option<String>, Option<String>) {
    let status = get_pet_hook_status();
    (status.primary_state, status.summary)
}

fn peek_pet_hook_change_in_core(
    core: &PetHookCore,
    current_state: &Option<String>,
    current_summary: &Option<String>,
    now_ts_ms: i64,
) -> (bool, Option<i64>) {
    if core.slots.is_empty() {
        let changed = current_state.is_some() || current_summary.is_some();
        return (changed, None);
    }
    let (next_state, next_summary, _) = core.arbitrate(now_ts_ms);
    let display_changed = &next_state != current_state || &next_summary != current_summary;
    let has_expired = core.slots.values().any(|s| s.expires_at_ms <= now_ts_ms);
    let next_deadline = core.next_state_change_at_ms(now_ts_ms);
    (display_changed || has_expired, next_deadline)
}

/// Inspect whether the arbitrated Hook display differs from the pet's cached `(state, summary)`
/// (or any slot has hit TTL expiry and needs lazy pruning) and return `(changed, next_deadline_ms)`
/// with zero allocations when idle.
pub fn peek_pet_hook_change(
    current_state: &Option<String>,
    current_summary: &Option<String>,
    now_ts_ms: i64,
) -> (bool, Option<i64>) {
    let rt = hook_runtime();
    let Ok(guard) = rt.core.lock() else {
        return (false, None);
    };
    peek_pet_hook_change_in_core(&guard, current_state, current_summary, now_ts_ms)
}

/// Lazily prune expired agents / finished celebrations on pet wake, emitting `zmemo://pet-hook-changed`
/// whenever the active list or arbitrated summary changed.
pub fn refresh_lazy_on_pet_wake(app: &AppHandle) -> (Option<String>, Option<String>) {
    let rt = hook_runtime();
    let ts = now_ms();
    let status = match rt.core.lock() {
        Ok(mut guard) => guard.status_dto(ts, true),
        Err(_) => return (None, None),
    };
    emit_hook_changed(app, &status);
    (status.primary_state, status.summary)
}

pub fn clear_hook_agent(app: &AppHandle, agent_id: Option<String>) -> PetHookStatusDto {
    let rt = hook_runtime();
    let ts = now_ms();
    let status = match rt.core.lock() {
        Ok(mut guard) => guard.clear_agent(agent_id.as_deref(), ts),
        Err(_) => get_pet_hook_status(),
    };
    notify_app_of_hook_update(app, &status, false);
    status
}

pub fn inject_test_hook_event(
    app: &AppHandle,
    agent_id: String,
    label: String,
    state: String,
    note: Option<String>,
) -> Result<PetHookStatusDto, String> {
    let rt = hook_runtime();
    let ts = now_ms();
    let input = IncomingHookEvent {
        agent_id,
        label: Some(label),
        state,
        note,
        event_id: None,
        ttl_sec: Some(DEFAULT_HOOK_TTL_SEC),
        ..Default::default()
    };
    let (status, _) = {
        let mut guard = rt
            .core
            .lock()
            .map_err(|e| format!("pet hook mutex poisoned: {e}"))?;
        // Test events preview full pet pose/bubble/arbitration without farming RPG coins.
        guard.ingest_event(input, false, ts)?
    };
    notify_app_of_hook_update(app, &status, false);
    Ok(status)
}

pub fn jump_to_hook_agent(agent_id: Option<&str>) -> crate::db::HookJumpResultDto {
    let rt = hook_runtime();
    let ts = now_ms();
    let target = match rt.core.lock() {
        Ok(mut guard) => guard.resolve_jump_target(agent_id, ts),
        Err(_) => None,
    };
    match target {
        Some(focus_target) => crate::platform::window_focus::focus_agent_window(&focus_target),
        None => crate::db::HookJumpResultDto {
            jumped: false,
            target_name: None,
            fallback_to_hub: true,
            message: "当前没有可跳转的活跃 Agent".to_string(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn send_raw_http(port: u16, raw_request: &str) -> (u16, String) {
        let mut stream =
            TcpStream::connect(("127.0.0.1", port)).expect("connect to local pet-hook server");
        stream
            .set_read_timeout(Some(Duration::from_secs(2)))
            .expect("set read timeout");
        stream
            .write_all(raw_request.as_bytes())
            .expect("write raw HTTP request");
        stream.flush().expect("flush HTTP request");
        let mut resp = String::new();
        stream
            .read_to_string(&mut resp)
            .expect("read HTTP response");
        let status_code = resp
            .lines()
            .next()
            .and_then(|line| line.split_whitespace().nth(1))
            .and_then(|code| code.parse::<u16>().ok())
            .unwrap_or(0);
        let body = resp
            .split_once("\r\n\r\n")
            .map(|(_, b)| b.to_string())
            .unwrap_or_default();
        (status_code, body)
    }

    #[test]
    fn multi_agent_priority_arbitration_summary_and_celebration_fallthrough() {
        let mut core = PetHookCore::default();
        let t0 = 1_700_000_000_000_i64;

        // 1. Agent A coding, Agent B running, Agent C needs_attention
        core.ingest_event(
            IncomingHookEvent {
                agent_id: "codex-1".to_string(),
                label: Some("前端窗口".to_string()),
                state: "coding".to_string(),
                note: Some("写 Hub 页面".to_string()),
                event_id: None,
                ttl_sec: Some(600),
                ..Default::default()
            },
            true,
            t0,
        )
        .unwrap();

        core.ingest_event(
            IncomingHookEvent {
                agent_id: "claude-2".to_string(),
                label: Some("测试窗口".to_string()),
                state: "running".to_string(),
                note: None,
                event_id: None,
                ttl_sec: Some(600),
                ..Default::default()
            },
            true,
            t0 + 100,
        )
        .unwrap();

        let (status_att, _) = core
            .ingest_event(
                IncomingHookEvent {
                    agent_id: "api-be".to_string(),
                    label: Some("后端服务".to_string()),
                    state: "needs_attention".to_string(),
                    note: Some("方案待确认".to_string()),
                    event_id: None,
                    ttl_sec: Some(600),
                    ..Default::default()
                },
                true,
                t0 + 200,
            )
            .unwrap();

        assert_eq!(status_att.primary_state.as_deref(), Some("needs_attention"));
        assert_eq!(
            status_att.summary.as_deref(),
            Some("[后端服务] 方案待确认 · 另有 2 个干活中")
        );

        // 2. Add Agent D reporting `success` while `needs_attention` is still active -> `needs_attention` still wins
        let (status_still_att, reward_d) = core
            .ingest_event(
                IncomingHookEvent {
                    agent_id: "ci-bot".to_string(),
                    label: Some("CI流水线".to_string()),
                    state: "success".to_string(),
                    note: Some("单测全绿".to_string()),
                    event_id: Some("evt-1".to_string()),
                    ttl_sec: Some(600),
                    ..Default::default()
                },
                true,
                t0 + 300,
            )
            .unwrap();
        assert!(reward_d);
        assert_eq!(
            status_still_att.primary_state.as_deref(),
            Some("needs_attention")
        );

        // 3. Clear `needs_attention` -> within 6s, `success` celebrates above `coding` / `running`
        let status_success = core.clear_agent(Some("api-be"), t0 + 1000);
        assert_eq!(status_success.primary_state.as_deref(), Some("success"));
        assert_eq!(
            status_success.summary.as_deref(),
            Some("[CI流水线] 单测全绿 · 另有 2 个干活中")
        );

        // 4. After 6s celebration expires, falls through to active working agents (`running`/`coding`)
        let status_after_6s = core.status_dto(t0 + 300 + SUCCESS_CELEBRATE_MS + 10, true);
        assert_eq!(status_after_6s.primary_state.as_deref(), Some("running"));
        assert_eq!(
            status_after_6s.summary.as_deref(),
            Some("2 个 Agent 正在并行干活…")
        );

        // 5. Posting `state == "idle"` removes that agent's slot immediately without affecting others
        let (status_after_idle_one, _) = core
            .ingest_event(
                IncomingHookEvent {
                    agent_id: "codex-1".to_string(),
                    label: Some("前端窗口".to_string()),
                    state: "idle".to_string(),
                    note: None,
                    event_id: None,
                    ttl_sec: Some(600),
                    ..Default::default()
                },
                true,
                t0 + 8000,
            )
            .unwrap();
        assert!(
            !status_after_idle_one
                .active_agents
                .iter()
                .any(|a| a.agent_id == "codex-1"),
            "posting idle must remove the agent slot immediately"
        );
        assert_eq!(status_after_idle_one.primary_state.as_deref(), Some("running"));

        // Dismiss remaining working agent via `idle` -> no active working agent remains
        let (status_after_idle_all, _) = core
            .ingest_event(
                IncomingHookEvent {
                    agent_id: "claude-2".to_string(),
                    label: Some("测试窗口".to_string()),
                    state: "idle".to_string(),
                    note: None,
                    event_id: None,
                    ttl_sec: Some(600),
                    ..Default::default()
                },
                true,
                t0 + 8500,
            )
            .unwrap();
        assert!(
            !status_after_idle_all
                .active_agents
                .iter()
                .any(|a| a.agent_id == "claude-2")
        );
        assert_eq!(status_after_idle_all.primary_state, None);
        assert_eq!(status_after_idle_all.summary, None);
    }

    #[test]
    fn event_id_idempotent_reward_dedup_hourly_cap_slot_cap_and_ttl_expiry() {
        let mut core = PetHookCore::default();
        let t0 = 1_700_000_000_000_i64;

        // 1. Same `{agentId}:{eventId}` grants reward only ONCE
        let (_, r1) = core
            .ingest_event(
                IncomingHookEvent {
                    agent_id: "a1".to_string(),
                    label: None,
                    state: "success".to_string(),
                    note: None,
                    event_id: Some("build-42".to_string()),
                    ttl_sec: Some(600),
                    ..Default::default()
                },
                true,
                t0,
            )
            .unwrap();
        let (_, r2) = core
            .ingest_event(
                IncomingHookEvent {
                    agent_id: "a1".to_string(),
                    label: None,
                    state: "success".to_string(),
                    note: None,
                    event_id: Some("build-42".to_string()),
                    ttl_sec: Some(600),
                    ..Default::default()
                },
                true,
                t0 + 500,
            )
            .unwrap();
        assert!(r1, "first eventId must grant reward");
        assert!(!r2, "duplicate agentId:eventId must NOT double-reward");

        // 2. Hourly cap (12 rewards/hr total, already used 1 -> next 11 grant, 13th rejected)
        let mut granted = 1;
        for i in 1..=15 {
            let (_, ok) = core
                .ingest_event(
                    IncomingHookEvent {
                        agent_id: "a1".to_string(),
                        label: None,
                        state: "success".to_string(),
                        note: None,
                        event_id: Some(format!("evt-{i}")),
                        ttl_sec: Some(600),
                        ..Default::default()
                    },
                    true,
                    t0 + (i as i64) * 1000,
                )
                .unwrap();
            if ok {
                granted += 1;
            }
        }
        assert_eq!(granted, MAX_REWARDS_PER_HOUR);

        // 3. 16-slot cap evicts oldest slot when adding 17th+
        core.clear_agent(None, t0 + 20_000);
        for i in 0..20 {
            core.ingest_event(
                IncomingHookEvent {
                    agent_id: format!("agent-{i:02}"),
                    label: Some(format!("A{i:02}")),
                    state: "coding".to_string(),
                    note: None,
                    event_id: None,
                    ttl_sec: Some(600),
                    ..Default::default()
                },
                false,
                t0 + 20_000 + (i as i64) * 100,
            )
            .unwrap();
        }
        let status = core.status_dto(t0 + 25_000, true);
        assert_eq!(status.active_agents.len(), MAX_HOOK_SLOTS);
        assert!(!status.active_agents.iter().any(|a| a.agent_id == "agent-00"));
        assert!(status.active_agents.iter().any(|a| a.agent_id == "agent-19"));

        // 4. 10m TTL expiry lazily prunes all slots after 600s
        let expired = core.status_dto(t0 + 20_000 + 2_000 + 600_000, true);
        assert!(expired.active_agents.is_empty());
        assert_eq!(expired.primary_state, None);
        assert_eq!(expired.summary, None);
    }

    #[test]
    fn http_server_security_origin_csrf_token_and_clean_start_stop() {
        let core = Arc::new(Mutex::new(PetHookCore {
            enabled: true,
            token: "testToken123456789012345".to_string(),
            ..Default::default()
        }));

        // Start on ephemeral 127.0.0.1:0 port
        let handle = HookServerHandle::start(0, Arc::clone(&core), None).expect("start server");
        let port = handle.bound_port;
        assert!(port > 0);
        assert!(core.lock().unwrap().running);

        // 1. Request with Origin header -> 403 Forbidden (CSRF blocked)
        let csrf_req = format!(
            "POST /pet-hook HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nOrigin: https://evil.example\r\nX-ZMemo-Token: testToken123456789012345\r\nContent-Length: 2\r\n\r\n{{}}"
        );
        let (code, _) = send_raw_http(port, &csrf_req);
        assert_eq!(code, 403, "Origin header must be rejected with 403");

        // 2. Request with wrong/missing token -> 401 Unauthorized
        let bad_token_req = format!(
            "GET /pet-hook/status HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-ZMemo-Token: wrong\r\n\r\n"
        );
        let (code, _) = send_raw_http(port, &bad_token_req);
        assert_eq!(code, 401, "invalid token must be rejected with 401");

        // 3. Valid POST /pet-hook -> 200 OK, token redacted in HTTP response
        let payload = r#"{"agentId":"worker-1","label":"后端服务","state":"needs_attention","note":"方案待确认","eventId":"e1"}"#;
        let post_req = format!(
            "POST /pet-hook HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-ZMemo-Token: testToken123456789012345\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
            payload.len(),
            payload
        );
        let (code, body) = send_raw_http(port, &post_req);
        assert_eq!(code, 200);
        let dto: PetHookStatusDto = serde_json::from_str(&body).expect("parse PetHookStatusDto");
        assert!(dto.token.is_empty(), "token must be redacted in HTTP response");
        assert_eq!(dto.primary_state.as_deref(), Some("needs_attention"));
        assert_eq!(dto.summary.as_deref(), Some("[后端服务] 方案待确认"));

        // 4. GET /pet-hook/status returns active agent
        let get_req = format!(
            "GET /pet-hook/status HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-ZMemo-Token: testToken123456789012345\r\n\r\n"
        );
        let (code, body) = send_raw_http(port, &get_req);
        assert_eq!(code, 200);
        let dto: PetHookStatusDto = serde_json::from_str(&body).expect("parse status");
        assert_eq!(dto.active_agents.len(), 1);
        assert!(dto.token.is_empty());

        // 5. DELETE /pet-hook/worker-1 clears agent
        let del_req = format!(
            "DELETE /pet-hook/worker-1 HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-ZMemo-Token: testToken123456789012345\r\n\r\n"
        );
        let (code, body) = send_raw_http(port, &del_req);
        assert_eq!(code, 200);
        let dto: PetHookStatusDto = serde_json::from_str(&body).expect("parse delete response");
        assert!(dto.active_agents.is_empty());
        assert_eq!(dto.primary_state, None);

        // 5b. POST /pet-hook + POST /pet-hook/clear clears all agents
        let (code, _) = send_raw_http(port, &post_req);
        assert_eq!(code, 200);
        let clear_req = format!(
            "POST /pet-hook/clear HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-ZMemo-Token: testToken123456789012345\r\nContent-Length: 0\r\n\r\n"
        );
        let (code, body) = send_raw_http(port, &clear_req);
        assert_eq!(code, 200);
        let dto: PetHookStatusDto = serde_json::from_str(&body).expect("parse clear response");
        assert!(dto.active_agents.is_empty());

        // 6. Oversized payload (> 2048 bytes) -> 413 Payload Too Large
        let big_body = "x".repeat(MAX_HTTP_BODY_BYTES + 10);
        let big_req = format!(
            "POST /pet-hook HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-ZMemo-Token: testToken123456789012345\r\nContent-Length: {}\r\n\r\n{}",
            big_body.len(),
            big_body
        );
        let (code, _) = send_raw_http(port, &big_req);
        assert_eq!(code, 413);

        // 6b. Expect: 100-continue within body limit receives 100 Continue before body read
        {
            let mut stream =
                TcpStream::connect(("127.0.0.1", port)).expect("connect for 100-continue");
            stream
                .set_read_timeout(Some(Duration::from_secs(2)))
                .expect("set timeout");
            let cont_body = r#"{"agentId":"curl-agent","label":"Curl","state":"coding","note":"100-continue ok"}"#;
            let headers_only = format!(
                "POST /pet-hook HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-ZMemo-Token: testToken123456789012345\r\nExpect: 100-continue\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",
                cont_body.len()
            );
            stream.write_all(headers_only.as_bytes()).unwrap();
            stream.flush().unwrap();
            let mut cont_buf = [0u8; 64];
            let n = stream.read(&mut cont_buf).expect("read 100 Continue");
            let cont_resp = std::str::from_utf8(&cont_buf[..n]).unwrap_or("");
            assert!(
                cont_resp.starts_with("HTTP/1.1 100 Continue\r\n\r\n"),
                "expected 100 Continue, got: {cont_resp:?}"
            );
            stream.write_all(cont_body.as_bytes()).unwrap();
            stream.flush().unwrap();
            let mut final_resp = String::new();
            stream.read_to_string(&mut final_resp).unwrap();
            assert!(final_resp.starts_with("HTTP/1.1 200 OK"));
            let (_, json_body) = final_resp.split_once("\r\n\r\n").unwrap();
            let dto: PetHookStatusDto = serde_json::from_str(json_body).unwrap();
            assert_eq!(dto.primary_state.as_deref(), Some("coding"));
            assert_eq!(dto.summary.as_deref(), Some("[Curl] 100-continue ok"));
        }

        // 7. Clean server stop exits thread promptly and releases port
        handle.stop(&core);
        assert!(!core.lock().unwrap().running);
    }

    #[test]
    fn constant_time_eq_checks_bytes_and_lengths() {
        assert!(constant_time_eq(b"", b""));
        assert!(constant_time_eq(b"abc123", b"abc123"));
        assert!(!constant_time_eq(b"abc123", b"abc124"));
        assert!(!constant_time_eq(b"abc123", b"abc12"));
        assert!(!constant_time_eq(b"abc", b"abcdef"));
    }

    #[test]
    fn peek_pet_hook_change_triggers_prune_when_success_slot_ttl_expires() {
        let mut core = PetHookCore::default();
        let t0 = 1_700_000_000_000_i64;
        core.ingest_event(
            IncomingHookEvent {
                agent_id: "ci-bot".to_string(),
                label: Some("CI".to_string()),
                state: "success".to_string(),
                note: Some("done".to_string()),
                event_id: None,
                ttl_sec: Some(60),
                ..Default::default()
            },
            false,
            t0,
        )
        .unwrap();

        // After 6s celebration finishes, display falls back to (None, None) while slot stays alive until TTL.
        let t_post_celebrate = t0 + SUCCESS_CELEBRATE_MS + 100;
        let (changed_celebrate, next_dl) = peek_pet_hook_change_in_core(
            &core,
            &Some("success".to_string()),
            &Some("[CI] done".to_string()),
            t_post_celebrate,
        );
        assert!(changed_celebrate);
        assert_eq!(next_dl, Some(t0 + 60_000));

        // Once pet syncs (None, None) before TTL expiry, no change yet.
        let (changed_mid, next_dl_mid) =
            peek_pet_hook_change_in_core(&core, &None, &None, t0 + 30_000);
        assert!(!changed_mid);
        assert_eq!(next_dl_mid, Some(t0 + 60_000));

        // At TTL expiry: even though display is already (None, None), `has_expired` MUST flag changed=true
        // so `refresh_lazy_on_pet_wake` prunes the expired "success" slot and updates Hub!
        let (changed_expiry, next_dl_expiry) =
            peek_pet_hook_change_in_core(&core, &None, &None, t0 + 60_000);
        assert!(
            changed_expiry,
            "expired success slot must trigger lazy prune even when display is already None"
        );
        assert_eq!(next_dl_expiry, None);

        // After pruning via status_dto, slots are empty and peek returns (false, None).
        let pruned = core.status_dto(t0 + 60_000, false);
        assert!(pruned.active_agents.is_empty());
        assert_eq!(
            peek_pet_hook_change_in_core(&core, &None, &None, t0 + 60_001),
            (false, None)
        );
    }

    #[test]
    fn http_drain_is_bounded_and_stop_never_hangs_on_stalled_client() {
        let core = Arc::new(Mutex::new(PetHookCore {
            enabled: true,
            token: "tokBoundedDrainTest12345".to_string(),
            ..Default::default()
        }));
        let handle = HookServerHandle::start(0, Arc::clone(&core), None).expect("start server");
        let port = handle.bound_port;

        // 1. Trickle client on a 413 early rejection must NOT stall write_json_response past ~25ms.
        let trickle_thread = thread::spawn(move || {
            if let Ok(mut s) = TcpStream::connect(("127.0.0.1", port)) {
                let req = format!(
                    "POST /pet-hook HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Length: 9999\r\n\r\n"
                );
                let _ = s.write_all(req.as_bytes());
                let _ = s.flush();
                for _ in 0..30 {
                    thread::sleep(Duration::from_millis(10));
                    if s.write_all(b"x").is_err() {
                        break;
                    }
                    let _ = s.flush();
                }
            }
        });

        thread::sleep(Duration::from_millis(30));
        let t_probe = Instant::now();
        let status_req = format!(
            "GET /pet-hook/status HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-ZMemo-Token: tokBoundedDrainTest12345\r\n\r\n"
        );
        let (code, _) = send_raw_http(port, &status_req);
        let probe_elapsed = t_probe.elapsed();
        assert_eq!(code, 200);
        assert!(
            probe_elapsed < Duration::from_millis(250),
            "bounded 25ms drain must not stall subsequent requests (took {:?})",
            probe_elapsed
        );
        let _ = trickle_thread.join();

        // 2. A stalled slowloris client holding an open socket must NOT hang HookServerHandle::stop().
        let mut stalled = TcpStream::connect(("127.0.0.1", port)).expect("connect stalled client");
        stalled.write_all(b"GET /pet-hook").unwrap();
        stalled.flush().unwrap();
        thread::sleep(Duration::from_millis(20));

        let t_stop = Instant::now();
        handle.stop(&core);
        let stop_elapsed = t_stop.elapsed();
        assert!(
            stop_elapsed < Duration::from_millis(1200),
            "stop() must stay bounded instead of hanging on stalled client (took {:?})",
            stop_elapsed
        );
        assert!(!core.lock().unwrap().running);
        drop(stalled);
    }

    #[test]
    fn source_metadata_is_preserved_truncated_and_exposed_via_http_and_jump_target() {
        let mut core = PetHookCore::default();
        let t0 = 1_700_000_000_000_i64;

        // 1. Initial event carries full source metadata (with oversized strings to test truncation)
        let long_app = "A".repeat(80);
        let long_bundle = "b".repeat(200);
        let long_cwd = format!("/Users/zy/{}", "x".repeat(300));
        let (st1, _) = core
            .ingest_event(
                IncomingHookEvent {
                    agent_id: "claude:sess-1".to_string(),
                    label: Some("Claude·ZMemo".to_string()),
                    state: "coding".to_string(),
                    note: Some("写代码".to_string()),
                    source_app: Some(long_app),
                    source_bundle_id: Some(long_bundle),
                    source_cwd: Some(long_cwd),
                    source_pid: Some(4321),
                    ..Default::default()
                },
                false,
                t0,
            )
            .unwrap();
        let item1 = &st1.active_agents[0];
        assert_eq!(item1.source_app.as_deref().unwrap().chars().count(), MAX_SOURCE_APP_CHARS);
        assert_eq!(
            item1.source_bundle_id.as_deref().unwrap().chars().count(),
            MAX_SOURCE_BUNDLE_ID_CHARS
        );
        assert_eq!(item1.source_cwd.as_deref().unwrap().chars().count(), MAX_SOURCE_CWD_CHARS);
        assert_eq!(item1.source_pid, Some(4321));

        // 2. Follow-up event for same agent_id without source_* preserves prior non-empty metadata
        let (st2, _) = core
            .ingest_event(
                IncomingHookEvent {
                    agent_id: "claude:sess-1".to_string(),
                    label: Some("Claude·ZMemo".to_string()),
                    state: "needs_attention".to_string(),
                    note: Some("等你确认".to_string()),
                    source_app: None,
                    source_bundle_id: Some("   ".to_string()),
                    source_cwd: None,
                    source_pid: Some(0),
                    ..Default::default()
                },
                false,
                t0 + 1000,
            )
            .unwrap();
        let item2 = &st2.active_agents[0];
        assert_eq!(item2.source_app, item1.source_app);
        assert_eq!(item2.source_bundle_id, item1.source_bundle_id);
        assert_eq!(item2.source_cwd, item1.source_cwd);
        assert_eq!(item2.source_pid, Some(4321));

        // 3. Second agent with lower priority -> resolve_jump_target(None) picks top priority (`needs_attention`)
        core.ingest_event(
            IncomingHookEvent {
                agent_id: "cursor:conv-2".to_string(),
                label: Some("Cursor·Web".to_string()),
                state: "coding".to_string(),
                source_app: Some("Cursor".to_string()),
                source_bundle_id: Some("com.todesktop.230313mzl4w4u92".to_string()),
                source_cwd: Some("/Users/zy/Web".to_string()),
                source_pid: Some(8888),
                ..Default::default()
            },
            false,
            t0 + 2000,
        )
        .unwrap();

        let top_target = core.resolve_jump_target(None, t0 + 2500).unwrap();
        assert_eq!(top_target.agent_id, "claude:sess-1");
        assert_eq!(top_target.source_pid, Some(4321));

        let specific_target = core
            .resolve_jump_target(Some("cursor:conv-2"), t0 + 2500)
            .unwrap();
        assert_eq!(specific_target.agent_id, "cursor:conv-2");
        assert_eq!(specific_target.source_app.as_deref(), Some("Cursor"));
        assert_eq!(
            specific_target.source_bundle_id.as_deref(),
            Some("com.todesktop.230313mzl4w4u92")
        );
        assert_eq!(specific_target.source_cwd.as_deref(), Some("/Users/zy/Web"));

        // 4. HTTP POST /pet-hook deserializes camelCase source_* fields and returns them in DTO
        let http_core = Arc::new(Mutex::new(PetHookCore {
            enabled: true,
            token: "tokSourceMetaTest1234567".to_string(),
            ..Default::default()
        }));
        let handle =
            HookServerHandle::start(0, Arc::clone(&http_core), None).expect("start server");
        let port = handle.bound_port;
        let payload = r#"{"agentId":"codex:s1","label":"Codex·ZMemo","state":"coding","sourceApp":"iTerm2","sourceBundleId":"com.googlecode.iterm2","sourceCwd":"/Users/zy/ZMemo","sourcePid":7777}"#;
        let req = format!(
            "POST /pet-hook HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-ZMemo-Token: tokSourceMetaTest1234567\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
            payload.len(),
            payload
        );
        let (code, body) = send_raw_http(port, &req);
        assert_eq!(code, 200);
        let dto: PetHookStatusDto = serde_json::from_str(&body).expect("parse status dto");
        assert_eq!(dto.active_agents.len(), 1);
        let a = &dto.active_agents[0];
        assert_eq!(a.source_app.as_deref(), Some("iTerm2"));
        assert_eq!(a.source_bundle_id.as_deref(), Some("com.googlecode.iterm2"));
        assert_eq!(a.source_cwd.as_deref(), Some("/Users/zy/ZMemo"));
        assert_eq!(a.source_pid, Some(7777));
        handle.stop(&http_core);
    }
}
