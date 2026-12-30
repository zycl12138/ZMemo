use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use ulid::Ulid;

use crate::db::{
    is_valid_pet_pack_id, now_ms, parse_custom_pet_pack_id, CustomPetPackDto,
    CustomPetPacksListDto, DeleteCustomPetPackResultDto, ImportPetPackInput, NoteRepository,
    PetPackStateSpecDto, UpdateSettingsInput, CUSTOM_PET_ID_PREFIX, EVENT_PET_PACKS_CHANGED,
    MAX_PET_PACK_ID_LEN, VALID_PET_IDS,
};
use crate::state::AppState;

pub const PET_PACKS_DIR_NAME: &str = "pet-packs";
pub const MANIFEST_FILENAME: &str = "manifest.json";

/// Hard per-file size ceiling (2 MB) for custom pet pack assets and manifests.
pub const MAX_PACK_FILE_BYTES: usize = 2 * 1024 * 1024;
/// Hard per-pack total size ceiling (16 MB).
pub const MAX_PACK_TOTAL_BYTES: u64 = 16 * 1024 * 1024;
/// Hard per-pack file count ceiling.
pub const MAX_PACK_FILES: usize = 64;

pub const DEFAULT_PACK_WIDTH: u16 = 100;
pub const MIN_PACK_WIDTH: u16 = 68;
pub const MAX_PACK_WIDTH: u16 = 180;

pub const DEFAULT_GROUND_Y: f32 = 0.95;
pub const MIN_GROUND_Y: f32 = 0.5;
pub const MAX_GROUND_Y: f32 = 1.0;

pub const DEFAULT_WALK_SPEED_REF: f32 = 72.0;
pub const MIN_WALK_SPEED_REF: f32 = 24.0;
pub const MAX_WALK_SPEED_REF: f32 = 240.0;

/// Performance redline FPS ceilings: idle <= 5 fps, active <= 24 fps (strictly < 30 fps).
pub const IDLE_FPS_MIN: f32 = 0.5;
pub const IDLE_FPS_MAX: f32 = 5.0;
pub const ACTIVE_FPS_MIN: f32 = 0.5;
pub const ACTIVE_FPS_MAX: f32 = 24.0;
pub const DEFAULT_STATE_FPS: f32 = 8.0;

pub const MAX_COLS_ROWS: u16 = 32;
const MAX_REL_PATH_LEN: usize = 240;
const MAX_DIR_WALK_DEPTH: usize = 8;

/// Standard action/state keys accepted by custom sprite packs (unknown keys are safely ignored).
pub const ALLOWED_STATE_KEYS: &[&str] = &[
    "idle",
    "stand",
    "sit",
    "lie",
    "loaf",
    "sleep",
    "walk",
    "run",
    "trot",
    "happy",
    "worried",
    "climb",
    "dangle",
    "fall",
    "eat",
    "petted",
    "peek",
    "blink_purr",
    "stand_to_lie",
    "stretch",
    "groom",
    "yawn",
    "knead",
    "scratch",
    "bat_paw",
    "belly_roll",
    "pounce",
    "alert",
    "pout",
];

/// Rest/idle states strictly clamped to `<= 5.0 fps` per ZMemo performance redline.
pub const IDLE_STATE_KEYS: &[&str] = &["idle", "stand", "sit", "lie", "loaf", "sleep"];

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct PetPacksChangedPayload {
    reason: String,
    pack_id: String,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum RawStateSpec {
    PathOnly(String),
    Full(RawStateSpecObject),
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawStateSpecObject {
    src: String,
    #[serde(default)]
    cols: Option<u16>,
    #[serde(default)]
    rows: Option<u16>,
    #[serde(default)]
    frame_count: Option<u16>,
    #[serde(default)]
    fps: Option<f32>,
    #[serde(default, rename = "loop")]
    loop_anim: Option<bool>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawPackManifest {
    #[serde(default)]
    schema_version: Option<u32>,
    #[serde(default)]
    id: Option<String>,
    name: String,
    #[serde(default)]
    author: Option<String>,
    #[serde(default)]
    version: Option<String>,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    preview: Option<String>,
    #[serde(default)]
    default_width: Option<f64>,
    #[serde(default)]
    habit_profile: Option<String>,
    #[serde(default)]
    ground_y: Option<f32>,
    #[serde(default)]
    facing: Option<String>,
    #[serde(default)]
    smooth_transition: Option<bool>,
    #[serde(default)]
    walk_speed_ref: Option<f32>,
    #[serde(default)]
    idle_micro_actions: Option<bool>,
    states: BTreeMap<String, RawStateSpec>,
}

struct TempDirGuard {
    path: PathBuf,
    armed: bool,
}

impl TempDirGuard {
    fn new(path: PathBuf) -> Self {
        Self { path, armed: true }
    }

    fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        if self.armed {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}

pub fn pet_packs_dir(app: &AppHandle) -> Result<PathBuf, String> {
    app.path()
        .app_data_dir()
        .map(|d| d.join(PET_PACKS_DIR_NAME))
        .map_err(|e| format!("无法解析自定义桌宠图集包目录：{e}"))
}

pub fn is_idle_state_key(key: &str) -> bool {
    IDLE_STATE_KEYS.contains(&key)
}

pub fn clamp_state_fps(state_key: &str, raw_fps: Option<f32>) -> f32 {
    let base = raw_fps
        .filter(|v| v.is_finite())
        .unwrap_or(DEFAULT_STATE_FPS);
    if is_idle_state_key(state_key) {
        base.clamp(IDLE_FPS_MIN, IDLE_FPS_MAX)
    } else {
        base.clamp(ACTIVE_FPS_MIN, ACTIVE_FPS_MAX)
    }
}

fn normalize_habit_profile(raw: Option<&str>) -> String {
    match raw.map(str::trim).map(str::to_ascii_lowercase).as_deref() {
        Some("puppy") => "puppy".to_string(),
        Some("pixel") => "pixel".to_string(),
        _ => "cat".to_string(),
    }
}

fn normalize_facing(raw: Option<&str>) -> String {
    match raw.map(str::trim).map(str::to_ascii_lowercase).as_deref() {
        Some("left") => "left".to_string(),
        _ => "right".to_string(),
    }
}

fn normalize_default_width(raw: Option<f64>) -> u16 {
    match raw {
        Some(v) if v.is_finite() => v
            .round()
            .clamp(MIN_PACK_WIDTH as f64, MAX_PACK_WIDTH as f64) as u16,
        _ => DEFAULT_PACK_WIDTH,
    }
}

fn normalize_optional_text(raw: Option<&str>, max_chars: usize) -> Option<String> {
    let trimmed = raw?.trim();
    if trimmed.is_empty() {
        return None;
    }
    let cleaned: String = trimmed
        .chars()
        .filter(|c| !c.is_control())
        .take(max_chars)
        .collect();
    let cleaned = cleaned.trim().to_string();
    if cleaned.is_empty() {
        None
    } else {
        Some(cleaned)
    }
}

/// Validate a relative image asset path inside a pet pack.
/// Rejects absolute paths, backslashes, `..`, `.`, empty segments, hidden entries (leading `.`),
/// control characters, colons, and non-whitelisted extensions (only `.png`, `.webp`, `.svg`).
pub fn validate_relative_asset_path(rel: &str) -> Result<String, String> {
    validate_relative_path_inner(rel, false)
}

/// Validate a relative file path during pack import (image assets plus root `manifest.json`).
pub fn validate_import_relative_path(rel: &str) -> Result<String, String> {
    validate_relative_path_inner(rel, true)
}

fn validate_relative_path_inner(rel: &str, allow_manifest: bool) -> Result<String, String> {
    if rel.is_empty() || rel.len() > MAX_REL_PATH_LEN {
        return Err("资源路径为空或长度超限".to_string());
    }
    if rel.starts_with('/') || rel.ends_with('/') {
        return Err(format!("禁止使用绝对路径或以斜杠结尾的路径：{rel}"));
    }
    if rel.contains('\\') {
        return Err(format!("资源路径禁止包含反斜杠：{rel}"));
    }
    if rel.contains(':') {
        return Err(format!("资源路径禁止包含冒号：{rel}"));
    }
    if rel.chars().any(|c| c.is_control() || c == '\0') {
        return Err("资源路径包含非法控制字符".to_string());
    }

    let segments: Vec<&str> = rel.split('/').collect();
    for seg in &segments {
        if seg.is_empty() {
            return Err(format!("资源路径包含空路径段：{rel}"));
        }
        if *seg == "." || *seg == ".." {
            return Err(format!("资源路径禁止包含相对跳转段：{rel}"));
        }
        if seg.starts_with('.') {
            return Err(format!("资源路径禁止包含隐藏文件或目录：{rel}"));
        }
    }

    if allow_manifest && segments.len() == 1 && segments[0] == MANIFEST_FILENAME {
        return Ok(MANIFEST_FILENAME.to_string());
    }

    let file_name = segments.last().copied().unwrap_or("");
    let Some((stem, ext)) = file_name.rsplit_once('.') else {
        return Err(format!("资源文件缺少允许的扩展名：{rel}"));
    };
    if stem.is_empty() {
        return Err(format!("资源文件名无效：{rel}"));
    }
    match ext.to_ascii_lowercase().as_str() {
        "png" | "webp" | "svg" => Ok(rel.to_string()),
        _ => Err(format!(
            "不支持的文件类型「.{ext}」，仅允许 .png / .webp / .svg"
        )),
    }
}

fn mime_for_asset_path(rel_path: &str) -> Option<&'static str> {
    match rel_path
        .rsplit_once('.')
        .map(|(_, ext)| ext.to_ascii_lowercase())
        .as_deref()
    {
        Some("png") => Some("image/png"),
        Some("webp") => Some("image/webp"),
        Some("svg") => Some("image/svg+xml"),
        _ => None,
    }
}

/// Detect inline SVG/HTML event handlers (`on[a-z]+\s*=`) preceded by an attribute boundary
/// (ASCII whitespace, `/`, `"`, or `'`), avoiding false positives on benign attributes like
/// `version="1.1"` or `direction="ltr"`.
fn has_inline_event_handler(lower_svg: &str) -> bool {
    let bytes = lower_svg.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    while i + 3 < len {
        if bytes[i] == b'o' && bytes[i + 1] == b'n' {
            let boundary_ok = i == 0
                || matches!(
                    bytes[i - 1],
                    b' ' | b'\t' | b'\n' | b'\r' | 0x0c | b'/' | b'"' | b'\''
                );
            if boundary_ok {
                let mut j = i + 2;
                while j < len && bytes[j].is_ascii_lowercase() {
                    j += 1;
                }
                if j > i + 2 {
                    let mut k = j;
                    while k < len && matches!(bytes[k], b' ' | b'\t' | b'\n' | b'\r' | 0x0c) {
                        k += 1;
                    }
                    if k < len && bytes[k] == b'=' {
                        return true;
                    }
                }
            }
        }
        i += 1;
    }
    false
}

/// Validate image asset bytes against file size limits, magic headers, and SVG security/GPU rules.
pub fn validate_asset_bytes(rel_path: &str, bytes: &[u8]) -> Result<&'static str, String> {
    if bytes.is_empty() {
        return Err(format!("资源文件为空：{rel_path}"));
    }
    if bytes.len() > MAX_PACK_FILE_BYTES {
        return Err(format!(
            "单文件超出 2 MB 上限（{} 字节）：{rel_path}",
            bytes.len()
        ));
    }

    let mime = mime_for_asset_path(rel_path)
        .ok_or_else(|| format!("不支持的资源文件扩展名：{rel_path}"))?;

    match mime {
        "image/png" => {
            if bytes.len() < 8 || &bytes[0..8] != b"\x89PNG\r\n\x1a\n" {
                return Err(format!("PNG 文件头校验失败：{rel_path}"));
            }
            Ok(mime)
        }
        "image/webp" => {
            if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WEBP" {
                return Err(format!("WebP 文件头校验失败：{rel_path}"));
            }
            Ok(mime)
        }
        "image/svg+xml" => {
            let text = std::str::from_utf8(bytes)
                .map_err(|_| format!("SVG 文件不是合法 UTF-8 文本：{rel_path}"))?;
            let lower = text.to_ascii_lowercase();
            if !lower.contains("<svg") {
                return Err(format!("SVG 文件缺少 <svg 根节点：{rel_path}"));
            }
            const FORBIDDEN_SVG_TOKENS: &[(&str, &str)] = &[
                ("<script", "禁止包含 <script 脚本标签"),
                ("<foreignobject", "禁止包含 <foreignObject 嵌入标签"),
                ("javascript:", "禁止包含 javascript: 协议"),
                ("@keyframes", "禁止包含 @keyframes 动画（透明浮窗 GPU 红线）"),
                (
                    "@-webkit-keyframes",
                    "禁止包含 @-webkit-keyframes 动画（透明浮窗 GPU 红线）",
                ),
                (
                    "drop-shadow",
                    "禁止包含 drop-shadow 滤镜（透明浮窗 GPU 红线）",
                ),
                ("blur(", "禁止包含 blur() 滤镜（透明浮窗 GPU 红线）"),
                (
                    "backdrop-filter",
                    "禁止包含 backdrop-filter 滤镜（透明浮窗 GPU 红线）",
                ),
            ];
            for (token, reason) in FORBIDDEN_SVG_TOKENS {
                if lower.contains(token) {
                    return Err(format!("SVG 安全/性能红线拦截（{rel_path}）：{reason}"));
                }
            }
            if has_inline_event_handler(&lower) {
                return Err(format!(
                    "SVG 安全拦截（{rel_path}）：禁止包含内联事件处理器（on*=）"
                ));
            }
            Ok(mime)
        }
        _ => Err(format!("不支持的资源 MIME：{rel_path}")),
    }
}

fn percent_encode_segment(segment: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(segment.len());
    for &b in segment.as_bytes() {
        let unreserved = b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~');
        if unreserved {
            out.push(b as char);
        } else {
            out.push('%');
            out.push(HEX[(b >> 4) as usize] as char);
            out.push(HEX[(b & 0x0F) as usize] as char);
        }
    }
    out
}

fn percent_encode_rel_path(rel_path: &str) -> String {
    rel_path
        .split('/')
        .map(percent_encode_segment)
        .collect::<Vec<_>>()
        .join("/")
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn percent_decode_utf8(raw: &str) -> Result<String, String> {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return Err("非法百分号编码路径".to_string());
            }
            let hi = hex_val(bytes[i + 1]).ok_or_else(|| "非法百分号编码字符".to_string())?;
            let lo = hex_val(bytes[i + 2]).ok_or_else(|| "非法百分号编码字符".to_string())?;
            out.push((hi << 4) | lo);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).map_err(|_| "路径解码后不是合法 UTF-8".to_string())
}

/// Build the platform-specific `zmemo-pet` asset URL with cache-busting `?v=<updated_at_ms>`.
pub fn pet_pack_asset_url(pack_id: &str, rel_path: &str, updated_at_ms: i64) -> String {
    let encoded_path = percent_encode_rel_path(rel_path);
    #[cfg(target_os = "windows")]
    {
        format!("http://zmemo-pet.localhost/{pack_id}/{encoded_path}?v={updated_at_ms}")
    }
    #[cfg(not(target_os = "windows"))]
    {
        format!("zmemo-pet://localhost/{pack_id}/{encoded_path}?v={updated_at_ms}")
    }
}

fn protocol_error_response(status: u16, msg: &str) -> tauri::http::Response<Vec<u8>> {
    tauri::http::Response::builder()
        .status(status)
        .header("Content-Type", "text/plain; charset=utf-8")
        .header("Access-Control-Allow-Origin", "*")
        .header("X-Content-Type-Options", "nosniff")
        .body(msg.as_bytes().to_vec())
        .unwrap_or_else(|_| tauri::http::Response::new(Vec::new()))
}

/// Handle a `zmemo-pet://` URI scheme protocol request for a pack asset.
pub fn handle_protocol_request(app: &AppHandle, uri_path: &str) -> tauri::http::Response<Vec<u8>> {
    let Ok(packs_dir) = pet_packs_dir(app) else {
        return protocol_error_response(500, "pet packs dir unavailable");
    };
    handle_protocol_request_in_dir(&packs_dir, uri_path)
}

/// Testable core protocol handler operating directly on `packs_dir`.
pub fn handle_protocol_request_in_dir(
    packs_dir: &Path,
    uri_path: &str,
) -> tauri::http::Response<Vec<u8>> {
    let without_query = uri_path.split(['?', '#']).next().unwrap_or("");
    let trimmed = without_query.trim_start_matches('/');
    let decoded = match percent_decode_utf8(trimmed) {
        Ok(v) => v,
        Err(_) => return protocol_error_response(400, "invalid percent-encoded path"),
    };
    let Some((pack_id, rel_path)) = decoded.split_once('/') else {
        return protocol_error_response(400, "missing pack id or asset path");
    };
    if !is_valid_pet_pack_id(pack_id) {
        return protocol_error_response(400, "invalid pet pack id");
    }
    if validate_relative_asset_path(rel_path).is_err() {
        return protocol_error_response(400, "invalid pet pack asset path");
    }

    let pack_dir = packs_dir.join(pack_id);
    if !pack_dir.is_dir() {
        return protocol_error_response(404, "pet pack not found");
    }
    let Ok(canonical_pack_dir) = fs::canonicalize(&pack_dir) else {
        return protocol_error_response(404, "pet pack unreadable");
    };
    if let Ok(canonical_packs_root) = fs::canonicalize(packs_dir) {
        if !canonical_pack_dir.starts_with(&canonical_packs_root)
            || canonical_pack_dir == canonical_packs_root
        {
            return protocol_error_response(403, "pack directory escapes root");
        }
    }

    let candidate = pack_dir.join(rel_path);
    let Ok(canonical_file) = fs::canonicalize(&candidate) else {
        return protocol_error_response(404, "asset not found");
    };
    if !canonical_file.starts_with(&canonical_pack_dir) || canonical_file == canonical_pack_dir {
        return protocol_error_response(403, "asset escapes pack directory");
    }
    let Ok(meta) = fs::metadata(&canonical_file) else {
        return protocol_error_response(404, "asset unreadable");
    };
    if !meta.is_file() {
        return protocol_error_response(404, "asset is not a file");
    }
    if meta.len() > MAX_PACK_FILE_BYTES as u64 {
        return protocol_error_response(413, "asset exceeds max file size");
    }
    let Ok(bytes) = fs::read(&canonical_file) else {
        return protocol_error_response(404, "failed to read asset");
    };
    let Ok(mime) = validate_asset_bytes(rel_path, &bytes) else {
        return protocol_error_response(403, "asset failed security validation");
    };

    tauri::http::Response::builder()
        .status(200)
        .header("Content-Type", mime)
        .header("Cache-Control", "public, max-age=3600")
        .header("Access-Control-Allow-Origin", "*")
        .header("X-Content-Type-Options", "nosniff")
        .body(bytes)
        .unwrap_or_else(|_| tauri::http::Response::new(Vec::new()))
}

fn canonical_file_within_pack(
    canonical_pack_dir: &Path,
    pack_dir: &Path,
    rel_path: &str,
) -> Result<PathBuf, String> {
    let candidate = pack_dir.join(rel_path);
    let canonical = fs::canonicalize(&candidate)
        .map_err(|_| format!("引用的文件不存在或无法读取：{rel_path}"))?;
    if !canonical.starts_with(canonical_pack_dir) || canonical == canonical_pack_dir {
        return Err(format!("安全拦截：文件符号链接逃逸出图集包目录：{rel_path}"));
    }
    let meta = fs::metadata(&canonical)
        .map_err(|_| format!("无法读取文件元信息：{rel_path}"))?;
    if !meta.is_file() {
        return Err(format!("引用路径不是普通文件：{rel_path}"));
    }
    if meta.len() > MAX_PACK_FILE_BYTES as u64 {
        return Err(format!("文件超出 2 MB 上限：{rel_path}"));
    }
    Ok(canonical)
}

fn metadata_mtime_ms(meta: &fs::Metadata) -> Option<i64> {
    let modified = meta.modified().ok()?;
    let dur = modified.duration_since(UNIX_EPOCH).ok()?;
    Some(dur.as_millis() as i64)
}

fn is_ignored_os_junk(name: &str) -> bool {
    name.starts_with('.') || name.eq_ignore_ascii_case("thumbs.db")
}

struct PackDiskStats {
    total_bytes: u64,
    file_count: usize,
    latest_mtime_ms: i64,
}

fn collect_pack_disk_stats(
    canonical_pack_dir: &Path,
    dir: &Path,
    depth: usize,
    stats: &mut PackDiskStats,
) -> Result<(), String> {
    if depth > MAX_DIR_WALK_DEPTH {
        return Err("图集包目录嵌套层级过深".to_string());
    }
    let entries = fs::read_dir(dir).map_err(|e| format!("无法读取图集包目录：{e}"))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("读取目录项失败：{e}"))?;
        let file_name = entry.file_name();
        let name_str = file_name.to_string_lossy();
        if is_ignored_os_junk(&name_str) {
            continue;
        }
        let path = entry.path();
        let symlink_meta = fs::symlink_metadata(&path)
            .map_err(|e| format!("读取文件属性失败（{name_str}）：{e}"))?;
        if symlink_meta.file_type().is_symlink() {
            let resolved = fs::canonicalize(&path)
                .map_err(|_| format!("图集包内存在失效符号链接：{name_str}"))?;
            if !resolved.starts_with(canonical_pack_dir) || resolved == canonical_pack_dir {
                return Err(format!("安全拦截：检测到指向包外的符号链接：{name_str}"));
            }
            if resolved.is_dir() {
                return Err(format!("安全拦截：图集包内禁止目录符号链接：{name_str}"));
            }
        }
        let meta = fs::metadata(&path)
            .map_err(|e| format!("读取文件元信息失败（{name_str}）：{e}"))?;
        if meta.is_dir() {
            collect_pack_disk_stats(canonical_pack_dir, &path, depth + 1, stats)?;
        } else if meta.is_file() {
            stats.file_count += 1;
            if stats.file_count > MAX_PACK_FILES {
                return Err(format!("图集包文件数超过上限（最多 {MAX_PACK_FILES} 个）"));
            }
            let size = meta.len();
            if size > MAX_PACK_FILE_BYTES as u64 {
                return Err(format!("文件超出 2 MB 上限：{name_str}"));
            }
            stats.total_bytes = stats.total_bytes.saturating_add(size);
            if stats.total_bytes > MAX_PACK_TOTAL_BYTES {
                return Err("图集包总大小超过 16 MB 上限".to_string());
            }
            if let Some(ms) = metadata_mtime_ms(&meta) {
                if ms > stats.latest_mtime_ms {
                    stats.latest_mtime_ms = ms;
                }
            }
        }
    }
    Ok(())
}

fn parse_raw_manifest(manifest_bytes: &[u8]) -> Result<RawPackManifest, String> {
    if manifest_bytes.is_empty() {
        return Err("manifest.json 为空".to_string());
    }
    if manifest_bytes.len() > MAX_PACK_FILE_BYTES {
        return Err("manifest.json 超出 2 MB 上限".to_string());
    }
    let text = std::str::from_utf8(manifest_bytes)
        .map_err(|_| "manifest.json 不是合法 UTF-8 编码".to_string())?;
    let trimmed = text.trim_start_matches('\u{feff}');
    serde_json::from_str::<RawPackManifest>(trimmed)
        .map_err(|e| format!("manifest.json 解析失败：{e}"))
}

fn validate_manifest_name(raw_name: &str) -> Result<String, String> {
    let trimmed = raw_name.trim();
    let count = trimmed.chars().count();
    if count == 0 || count > 32 {
        return Err("manifest.json 的 name 长度须在 1..=32 字符之间".to_string());
    }
    if trimmed.chars().any(char::is_control) {
        return Err("manifest.json 的 name 包含非法控制字符".to_string());
    }
    Ok(trimmed.to_string())
}

fn validate_schema_version(raw: Option<u32>) -> Result<u32, String> {
    let v = raw.unwrap_or(1);
    if v != 1 {
        return Err(format!("不支持的 manifest schemaVersion：{v}（当前仅支持 1）"));
    }
    Ok(v)
}

/// Parse and strictly validate a complete pet pack directory on disk.
pub fn load_pack_from_dir(pack_dir: &Path, pack_id: &str) -> Result<CustomPetPackDto, String> {
    if !is_valid_pet_pack_id(pack_id) {
        return Err(format!("图集包 ID 不合法：{pack_id}"));
    }
    if !pack_dir.is_dir() {
        return Err("图集包目录不存在".to_string());
    }
    let canonical_pack_dir =
        fs::canonicalize(pack_dir).map_err(|e| format!("无法规范化图集包目录：{e}"))?;

    let mut stats = PackDiskStats {
        total_bytes: 0,
        file_count: 0,
        latest_mtime_ms: 0,
    };
    collect_pack_disk_stats(&canonical_pack_dir, pack_dir, 0, &mut stats)?;

    let manifest_canonical =
        canonical_file_within_pack(&canonical_pack_dir, pack_dir, MANIFEST_FILENAME)
            .map_err(|_| "缺少或无法安全读取 manifest.json".to_string())?;
    let manifest_bytes =
        fs::read(&manifest_canonical).map_err(|e| format!("读取 manifest.json 失败：{e}"))?;
    let raw = parse_raw_manifest(&manifest_bytes)?;

    let schema_version = validate_schema_version(raw.schema_version)?;
    if let Some(ref raw_id) = raw.id {
        let trimmed_id = raw_id.trim();
        if !trimmed_id.is_empty() {
            if !is_valid_pet_pack_id(trimmed_id) {
                return Err(format!("manifest.json 中的 id 不合法：{trimmed_id}"));
            }
            if trimmed_id != pack_id {
                return Err(format!(
                    "manifest.json 中的 id（{trimmed_id}）与目录名（{pack_id}）不一致"
                ));
            }
        }
    }

    let name = validate_manifest_name(&raw.name)?;
    let author = normalize_optional_text(raw.author.as_deref(), 64);
    let version = normalize_optional_text(raw.version.as_deref(), 32);
    let description = normalize_optional_text(raw.description.as_deref(), 200);
    let default_width = normalize_default_width(raw.default_width);
    let habit_profile = normalize_habit_profile(raw.habit_profile.as_deref());
    let ground_y = raw
        .ground_y
        .filter(|v| v.is_finite())
        .unwrap_or(DEFAULT_GROUND_Y)
        .clamp(MIN_GROUND_Y, MAX_GROUND_Y);
    let facing = normalize_facing(raw.facing.as_deref());
    let smooth_transition = raw.smooth_transition.unwrap_or(true);
    let walk_speed_ref = raw
        .walk_speed_ref
        .filter(|v| v.is_finite())
        .unwrap_or(DEFAULT_WALK_SPEED_REF)
        .clamp(MIN_WALK_SPEED_REF, MAX_WALK_SPEED_REF);
    let idle_micro_actions = raw.idle_micro_actions.unwrap_or(true);

    let mut validated_assets: HashSet<String> = HashSet::new();
    let mut states: BTreeMap<String, PetPackStateSpecDto> = BTreeMap::new();

    for (raw_key, raw_spec) in raw.states {
        let key = raw_key.trim().to_ascii_lowercase();
        if !ALLOWED_STATE_KEYS.contains(&key.as_str()) {
            // Unknown keys are safely ignored for forward compatibility.
            continue;
        }
        let (src_raw, cols_opt, rows_opt, fc_opt, fps_opt, loop_opt) = match raw_spec {
            RawStateSpec::PathOnly(src) => (src, None, None, None, None, None),
            RawStateSpec::Full(obj) => (
                obj.src,
                obj.cols,
                obj.rows,
                obj.frame_count,
                obj.fps,
                obj.loop_anim,
            ),
        };
        let src = validate_relative_asset_path(src_raw.trim())?;
        if validated_assets.insert(src.clone()) {
            let file_path = canonical_file_within_pack(&canonical_pack_dir, pack_dir, &src)?;
            let bytes = fs::read(&file_path)
                .map_err(|e| format!("读取状态资源失败（{src}）：{e}"))?;
            validate_asset_bytes(&src, &bytes)?;
        }

        let cols = cols_opt.unwrap_or(1).clamp(1, MAX_COLS_ROWS);
        let rows = rows_opt.unwrap_or(1).clamp(1, MAX_COLS_ROWS);
        let max_frames = cols.saturating_mul(rows).max(1);
        let frame_count = fc_opt.unwrap_or(max_frames).clamp(1, max_frames);
        let fps = clamp_state_fps(&key, fps_opt);
        let loop_anim = loop_opt.unwrap_or(true);

        states.insert(
            key,
            PetPackStateSpecDto {
                src,
                cols,
                rows,
                frame_count,
                fps,
                loop_anim,
            },
        );
    }

    let idle_src = states
        .get("idle")
        .map(|s| s.src.clone())
        .ok_or_else(|| "manifest.json 缺少必填状态 idle".to_string())?;

    let preview_src = match raw.preview.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(custom_preview) => {
            let validated = validate_relative_asset_path(custom_preview)?;
            if validated_assets.insert(validated.clone()) {
                let file_path =
                    canonical_file_within_pack(&canonical_pack_dir, pack_dir, &validated)?;
                let bytes = fs::read(&file_path)
                    .map_err(|e| format!("读取预览图失败（{validated}）：{e}"))?;
                validate_asset_bytes(&validated, &bytes)?;
            }
            validated
        }
        None => idle_src,
    };

    let updated_at_ms = if stats.latest_mtime_ms > 0 {
        stats.latest_mtime_ms
    } else {
        now_ms()
    };
    let animated = states.values().any(|s| s.frame_count > 1);
    let preview_url = pet_pack_asset_url(pack_id, &preview_src, updated_at_ms);

    Ok(CustomPetPackDto {
        id: pack_id.to_string(),
        pet_id: format!("{CUSTOM_PET_ID_PREFIX}{pack_id}"),
        name,
        author,
        version,
        description,
        schema_version,
        preview_src,
        preview_url,
        default_width,
        habit_profile,
        ground_y,
        facing,
        smooth_transition,
        walk_speed_ref,
        idle_micro_actions,
        updated_at_ms,
        total_bytes: stats.total_bytes,
        file_count: stats.file_count,
        animated,
        states,
    })
}

/// Scan `{app_data_dir}/pet-packs` and return all valid custom packs plus human-readable warnings
/// for any invalid/corrupt pack folders (never errors out due to one broken pack).
pub fn list_custom_pet_packs(app: &AppHandle) -> Result<CustomPetPacksListDto, String> {
    let dir = pet_packs_dir(app)?;
    Ok(list_custom_pet_packs_in_dir(&dir))
}

pub fn list_custom_pet_packs_in_dir(packs_dir: &Path) -> CustomPetPacksListDto {
    let packs_dir_str = packs_dir.to_string_lossy().into_owned();
    let mut packs = Vec::new();
    let mut warnings = Vec::new();

    if !packs_dir.is_dir() {
        return CustomPetPacksListDto {
            packs_dir: packs_dir_str,
            packs,
            warnings,
        };
    }

    let canonical_root = fs::canonicalize(packs_dir).ok();
    let Ok(entries) = fs::read_dir(packs_dir) else {
        warnings.push("无法读取自定义桌宠图集包目录".to_string());
        return CustomPetPacksListDto {
            packs_dir: packs_dir_str,
            packs,
            warnings,
        };
    };

    for entry in entries.flatten() {
        let file_name = entry.file_name();
        let dir_name = file_name.to_string_lossy().into_owned();
        if is_ignored_os_junk(&dir_name) {
            continue;
        }
        let path = entry.path();
        let Ok(symlink_meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if symlink_meta.file_type().is_symlink() {
            if let (Some(root), Ok(resolved)) = (&canonical_root, fs::canonicalize(&path)) {
                if !resolved.starts_with(root) || &resolved == root {
                    warnings.push(format!(
                        "图集包「{dir_name}」已跳过：符号链接指向包目录外部"
                    ));
                    continue;
                }
            } else {
                warnings.push(format!("图集包「{dir_name}」已跳过：符号链接无效"));
                continue;
            }
        }
        if !path.is_dir() {
            continue;
        }
        if !is_valid_pet_pack_id(&dir_name) {
            warnings.push(format!(
                "图集包目录「{dir_name}」名称不合法（仅允许小写字母、数字、-、_，且不能与内置桌宠重名）"
            ));
            continue;
        }
        match load_pack_from_dir(&path, &dir_name) {
            Ok(dto) => packs.push(dto),
            Err(reason) => warnings.push(format!("图集包「{dir_name}」已跳过：{reason}")),
        }
    }

    packs.sort_by(|a, b| {
        b.updated_at_ms
            .cmp(&a.updated_at_ms)
            .then_with(|| a.id.cmp(&b.id))
    });
    warnings.sort();

    CustomPetPacksListDto {
        packs_dir: packs_dir_str,
        packs,
        warnings,
    }
}

fn decode_base64_limited(raw: &str, max_bytes: usize) -> Result<Vec<u8>, String> {
    let stripped = match raw.find(',') {
        Some(idx) if raw[..idx].trim_start().starts_with("data:") => &raw[idx + 1..],
        _ => raw,
    };
    let clean: Vec<u8> = stripped
        .bytes()
        .filter(|b| !b.is_ascii_whitespace())
        .collect();
    if clean.is_empty() || clean.len() % 4 != 0 {
        return Err("无效的 Base64 文件数据".to_string());
    }
    let max_b64_len = (max_bytes / 3 + 2) * 4;
    if clean.len() > max_b64_len {
        return Err("单文件超出 2 MB 上限".to_string());
    }

    let mut out = Vec::with_capacity((clean.len() / 4) * 3);
    for (chunk_idx, chunk) in clean.chunks_exact(4).enumerate() {
        let is_last = (chunk_idx + 1) * 4 == clean.len();
        let mut vals = [0u8; 4];
        let mut pad = 0usize;
        for (i, &b) in chunk.iter().enumerate() {
            if b == b'=' {
                if !is_last || i < 2 {
                    return Err("无效的 Base64 填充".to_string());
                }
                pad += 1;
                vals[i] = 0;
            } else {
                if pad > 0 {
                    return Err("无效的 Base64 填充".to_string());
                }
                vals[i] = match b {
                    b'A'..=b'Z' => b - b'A',
                    b'a'..=b'z' => b - b'a' + 26,
                    b'0'..=b'9' => b - b'0' + 52,
                    b'+' => 62,
                    b'/' => 63,
                    _ => return Err("无效的 Base64 字符".to_string()),
                };
            }
        }
        let n = ((vals[0] as u32) << 18)
            | ((vals[1] as u32) << 12)
            | ((vals[2] as u32) << 6)
            | (vals[3] as u32);
        out.push(((n >> 16) & 0xFF) as u8);
        if pad < 2 {
            out.push(((n >> 8) & 0xFF) as u8);
        }
        if pad == 0 {
            out.push((n & 0xFF) as u8);
        }
        if out.len() > max_bytes {
            return Err("单文件超出 2 MB 上限".to_string());
        }
    }
    Ok(out)
}

fn slugify_pack_id(raw: &str) -> Option<String> {
    let mut out = String::new();
    let mut prev_dash = false;
    for ch in raw.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if (ch == '-' || ch == '_' || ch.is_whitespace()) && !out.is_empty() && !prev_dash {
            out.push('-');
            prev_dash = true;
        }
        if out.len() >= MAX_PET_PACK_ID_LEN {
            break;
        }
    }
    let trimmed = out.trim_matches(|c| c == '-' || c == '_').to_string();
    if is_valid_pet_pack_id(&trimmed) {
        Some(trimmed)
    } else {
        None
    }
}

fn resolve_import_pack_id(
    manifest: &RawPackManifest,
    pack_id_hint: Option<&str>,
) -> Result<String, String> {
    if let Some(raw_hint) = pack_id_hint.map(str::trim).filter(|s| !s.is_empty()) {
        if raw_hint.contains('/')
            || raw_hint.contains('\\')
            || raw_hint.contains("..")
            || raw_hint.contains('\0')
        {
            return Err("图集包 ID 包含非法路径字符".to_string());
        }
    }

    if let Some(raw_id) = manifest.id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        if !is_valid_pet_pack_id(raw_id) {
            return Err(format!(
                "manifest.json 中的 id 不合法（仅允许小写字母、数字、-、_，长度 1..={MAX_PET_PACK_ID_LEN}，且不能与内置桌宠重名）：{raw_id}"
            ));
        }
        return Ok(raw_id.to_string());
    }

    if let Some(raw_hint) = pack_id_hint.map(str::trim).filter(|s| !s.is_empty()) {
        if VALID_PET_IDS.contains(&raw_hint.to_ascii_lowercase().as_str()) {
            return Err(format!("图集包 ID 不能与内置桌宠重名：{raw_hint}"));
        }
        if is_valid_pet_pack_id(raw_hint) {
            return Ok(raw_hint.to_string());
        }
        if let Some(slug) = slugify_pack_id(raw_hint) {
            return Ok(slug);
        }
    }

    if let Some(slug) = slugify_pack_id(&manifest.name) {
        return Ok(slug);
    }

    let suffix = Ulid::new().to_string().to_ascii_lowercase();
    Ok(format!("pack-{}", &suffix[..12]))
}

/// Import a custom pet pack from base64-encoded files, staging and validating everything
/// in a temporary directory before atomically replacing `{packs_dir}/<pack-id>`.
pub fn import_custom_pet_pack(
    app: &AppHandle,
    input: ImportPetPackInput,
) -> Result<CustomPetPackDto, String> {
    let dir = pet_packs_dir(app)?;
    let dto = import_custom_pet_pack_in_dir(&dir, input)?;

    let _ = app.emit(
        EVENT_PET_PACKS_CHANGED,
        PetPacksChangedPayload {
            reason: "imported".to_string(),
            pack_id: dto.id.clone(),
        },
    );

    if let Some(state) = app.try_state::<AppState>() {
        if let Ok(settings) = state.repo.get_settings() {
            if settings.pet_id == dto.pet_id {
                crate::window::pet::sync_pet_settings(app, &settings);
            }
        }
    }

    Ok(dto)
}

pub fn import_custom_pet_pack_in_dir(
    packs_dir: &Path,
    input: ImportPetPackInput,
) -> Result<CustomPetPackDto, String> {
    if input.files.is_empty() {
        return Err("导入失败：文件列表为空".to_string());
    }
    if input.files.len() > MAX_PACK_FILES {
        return Err(format!(
            "导入失败：文件数超过上限（最多 {MAX_PACK_FILES} 个）"
        ));
    }

    let mut seen_lower: HashSet<String> = HashSet::with_capacity(input.files.len());
    let mut decoded_files: Vec<(String, Vec<u8>)> = Vec::with_capacity(input.files.len());
    let mut manifest_bytes: Option<Vec<u8>> = None;
    let mut total_bytes: u64 = 0;

    for file in &input.files {
        let rel = validate_import_relative_path(file.rel_path.trim())?;
        if !seen_lower.insert(rel.to_ascii_lowercase()) {
            return Err(format!("导入失败：存在重复文件路径：{rel}"));
        }
        let bytes = decode_base64_limited(&file.data_base64, MAX_PACK_FILE_BYTES)?;
        total_bytes = total_bytes.saturating_add(bytes.len() as u64);
        if total_bytes > MAX_PACK_TOTAL_BYTES {
            return Err("导入失败：图集包总大小超过 16 MB 上限".to_string());
        }
        if rel == MANIFEST_FILENAME {
            manifest_bytes = Some(bytes.clone());
        } else {
            validate_asset_bytes(&rel, &bytes)?;
        }
        decoded_files.push((rel, bytes));
    }

    let manifest_raw_bytes =
        manifest_bytes.ok_or_else(|| "导入失败：缺少根目录 manifest.json".to_string())?;
    let raw_manifest = parse_raw_manifest(&manifest_raw_bytes)?;
    let _ = validate_schema_version(raw_manifest.schema_version)?;
    let _ = validate_manifest_name(&raw_manifest.name)?;
    let pack_id = resolve_import_pack_id(&raw_manifest, input.pack_id_hint.as_deref())?;

    fs::create_dir_all(packs_dir).map_err(|e| format!("无法创建图集包根目录：{e}"))?;

    let token = Ulid::new().to_string().to_ascii_lowercase();
    let staging_dir = packs_dir.join(format!(".staging-{pack_id}-{token}"));
    fs::create_dir_all(&staging_dir).map_err(|e| format!("无法创建导入临时目录：{e}"))?;
    let mut staging_guard = TempDirGuard::new(staging_dir.clone());

    for (rel, bytes) in &decoded_files {
        let dest = staging_dir.join(rel);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("创建资源子目录失败（{rel}）：{e}"))?;
        }
        fs::write(&dest, bytes).map_err(|e| format!("写入资源文件失败（{rel}）：{e}"))?;
    }

    // Full end-to-end validation on staging directory before touching live pack directory.
    let _validated = load_pack_from_dir(&staging_dir, &pack_id)?;

    let target_dir = packs_dir.join(&pack_id);
    if target_dir.exists() {
        let backup_dir = packs_dir.join(format!(".backup-{pack_id}-{token}"));
        fs::rename(&target_dir, &backup_dir)
            .map_err(|e| format!("替换已有图集包失败（备份旧目录出错）：{e}"))?;
        if let Err(err) = fs::rename(&staging_dir, &target_dir) {
            let _ = fs::rename(&backup_dir, &target_dir);
            return Err(format!("替换已有图集包失败（提交新目录出错）：{err}"));
        }
        staging_guard.disarm();
        let _ = fs::remove_dir_all(&backup_dir);
    } else {
        fs::rename(&staging_dir, &target_dir)
            .map_err(|e| format!("提交新图集包目录失败：{e}"))?;
        staging_guard.disarm();
    }

    load_pack_from_dir(&target_dir, &pack_id)
}

/// Delete a custom pet pack. If the deleted pack is currently active in settings,
/// atomically fall back `pet_id` to `"auto"` and synchronize windows, tray, and events.
pub fn delete_custom_pet_pack(
    app: &AppHandle,
    pack_id: String,
) -> Result<DeleteCustomPetPackResultDto, String> {
    let packs_dir = pet_packs_dir(app)?;
    let state = app.state::<AppState>();
    let (result, updated_settings) =
        delete_custom_pet_pack_in_dir(&packs_dir, &state.repo, &pack_id)?;

    if let Some(updated) = updated_settings {
        crate::window::pet::sync_desktop_pet_window(app);
        crate::window::pet::sync_pet_settings(app, &updated);
        crate::window::pet::sync_inwindow_pet_host(app, "sync");
        crate::platform::tray::refresh_tray_click_through_state(app);
        let _ = app.emit(crate::window::drawer::EVENT_SETTINGS_CHANGED, &updated);
    }

    let _ = app.emit(
        EVENT_PET_PACKS_CHANGED,
        PetPacksChangedPayload {
            reason: "deleted".to_string(),
            pack_id: pack_id.trim().to_string(),
        },
    );

    Ok(result)
}

pub fn delete_custom_pet_pack_in_dir(
    packs_dir: &Path,
    repo: &NoteRepository,
    pack_id: &str,
) -> Result<(DeleteCustomPetPackResultDto, Option<crate::db::AppSettingsDto>), String> {
    let trimmed = pack_id.trim();
    if !is_valid_pet_pack_id(trimmed) {
        return Err(format!("无效的图集包 ID：{trimmed}"));
    }

    let target_dir = packs_dir.join(trimmed);
    let deleted = if target_dir.exists() {
        let canonical_root =
            fs::canonicalize(packs_dir).map_err(|e| format!("无法访问图集包目录：{e}"))?;
        let canonical_target =
            fs::canonicalize(&target_dir).map_err(|e| format!("无法访问待删除图集包：{e}"))?;
        if !canonical_target.starts_with(&canonical_root) || canonical_target == canonical_root {
            return Err("安全拦截：待删除目录超出图集包根目录".to_string());
        }
        fs::remove_dir_all(&target_dir).map_err(|e| format!("删除图集包目录失败：{e}"))?;
        true
    } else {
        false
    };

    let expected_pet_id = format!("{CUSTOM_PET_ID_PREFIX}{trimmed}");
    let settings = repo.get_settings()?;
    let (fallback_pet_id, updated_settings) = if settings.pet_id == expected_pet_id {
        let updated = repo.update_settings(UpdateSettingsInput {
            pet_id: Some("auto".to_string()),
            ..Default::default()
        })?;
        (Some("auto".to_string()), Some(updated))
    } else {
        (None, None)
    };

    Ok((
        DeleteCustomPetPackResultDto {
            deleted,
            fallback_pet_id,
        },
        updated_settings,
    ))
}

/// Ensure `{app_data_dir}/pet-packs` exists, open it in the OS file manager, and return its path.
pub fn open_pet_packs_dir(app: &AppHandle) -> Result<String, String> {
    let dir = pet_packs_dir(app)?;
    fs::create_dir_all(&dir).map_err(|e| format!("无法创建图集包目录：{e}"))?;
    open_dir_with_os(&dir)?;
    Ok(dir.to_string_lossy().into_owned())
}

#[cfg(target_os = "macos")]
fn open_dir_with_os(dir: &Path) -> Result<(), String> {
    std::process::Command::new("open")
        .arg(dir)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("无法打开图集包目录：{e}"))
}

#[cfg(target_os = "windows")]
fn open_dir_with_os(dir: &Path) -> Result<(), String> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;

    #[link(name = "shell32")]
    extern "system" {
        fn ShellExecuteW(
            hwnd: isize,
            lp_operation: *const u16,
            lp_file: *const u16,
            lp_parameters: *const u16,
            lp_directory: *const u16,
            n_show_cmd: i32,
        ) -> isize;
    }

    let op: Vec<u16> = OsStr::new("open").encode_wide().chain(Some(0)).collect();
    let target: Vec<u16> = dir.as_os_str().encode_wide().chain(Some(0)).collect();
    let ret = unsafe {
        ShellExecuteW(
            0,
            op.as_ptr(),
            target.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            1, // SW_SHOWNORMAL
        )
    };
    if ret <= 32 {
        return Err(format!("无法打开图集包目录（错误码 {ret}）"));
    }
    Ok(())
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn open_dir_with_os(dir: &Path) -> Result<(), String> {
    std::process::Command::new("xdg-open")
        .arg(dir)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("无法打开图集包目录：{e}"))
}

/// Lightweight runtime lookup for `(default_width, habit_profile)` of a `custom:<pack-id>` pet.
/// Returns `None` if `pet_id` is not a custom pack or the pack is missing/invalid.
pub fn resolve_custom_pack_runtime_meta(app: &AppHandle, pet_id: &str) -> Option<(f64, String)> {
    let packs_dir = pet_packs_dir(app).ok()?;
    resolve_custom_pack_runtime_meta_in_dir(&packs_dir, pet_id)
}

pub fn resolve_custom_pack_runtime_meta_in_dir(
    packs_dir: &Path,
    pet_id: &str,
) -> Option<(f64, String)> {
    let pack_id = parse_custom_pet_pack_id(pet_id.trim())?;
    let pack_dir = packs_dir.join(pack_id);
    if !pack_dir.is_dir() {
        return None;
    }
    let canonical_pack_dir = fs::canonicalize(&pack_dir).ok()?;
    if let Ok(canonical_root) = fs::canonicalize(packs_dir) {
        if !canonical_pack_dir.starts_with(&canonical_root) || canonical_pack_dir == canonical_root
        {
            return None;
        }
    }

    let manifest_path =
        canonical_file_within_pack(&canonical_pack_dir, &pack_dir, MANIFEST_FILENAME).ok()?;
    let manifest_bytes = fs::read(&manifest_path).ok()?;
    let raw = parse_raw_manifest(&manifest_bytes).ok()?;
    let _ = validate_schema_version(raw.schema_version).ok()?;
    let _ = validate_manifest_name(&raw.name).ok()?;
    if let Some(ref raw_id) = raw.id {
        let trimmed_id = raw_id.trim();
        if !trimmed_id.is_empty() && trimmed_id != pack_id {
            return None;
        }
    }

    let idle_spec = raw.states.iter().find_map(|(k, v)| {
        if k.trim().eq_ignore_ascii_case("idle") {
            Some(v)
        } else {
            None
        }
    })?;
    let idle_src = match idle_spec {
        RawStateSpec::PathOnly(s) => s.trim(),
        RawStateSpec::Full(obj) => obj.src.trim(),
    };
    let validated_idle = validate_relative_asset_path(idle_src).ok()?;
    let _ = canonical_file_within_pack(&canonical_pack_dir, &pack_dir, &validated_idle).ok()?;

    let default_width = normalize_default_width(raw.default_width) as f64;
    let habit_profile = normalize_habit_profile(raw.habit_profile.as_deref());
    Some((default_width, habit_profile))
}

/// Startup safety guard: if persisted `settings.pet_id` points to a missing or broken
/// `custom:<pack-id>`, immediately fall back to `"auto"` so the pet window never renders blank.
pub fn ensure_active_pet_id_exists(app: &AppHandle) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let Ok(packs_dir) = pet_packs_dir(app) else {
        return;
    };
    if let Some(missing_pet_id) = ensure_active_pet_id_exists_in_dir(&state.repo, &packs_dir) {
        crate::diagnostics::record_log(
            "WARN",
            "pet-packs",
            format!("active custom pet '{missing_pet_id}' missing on startup; fell back to 'auto'"),
        );
    }
}

pub fn ensure_active_pet_id_exists_in_dir(
    repo: &NoteRepository,
    packs_dir: &Path,
) -> Option<String> {
    let settings = repo.get_settings().ok()?;
    if parse_custom_pet_pack_id(&settings.pet_id).is_none() {
        return None;
    }
    if resolve_custom_pack_runtime_meta_in_dir(packs_dir, &settings.pet_id).is_some() {
        return None;
    }
    let missing = settings.pet_id.clone();
    let _ = repo.update_settings(UpdateSettingsInput {
        pet_id: Some("auto".to_string()),
        ..Default::default()
    });
    Some(missing)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::ImportPetPackFileInput;

    const MINIMAL_PNG: &[u8] = b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR";
    const MINIMAL_WEBP: &[u8] = b"RIFF\x18\x00\x00\x00WEBPVP8 ";
    const SAFE_SVG: &[u8] =
        br##"<svg xmlns="http://www.w3.org/2000/svg" version="1.1" viewBox="0 0 64 64"><circle cx="32" cy="32" r="24" fill="#ffb703"/></svg>"##;

    fn encode_base64(input: &[u8]) -> String {
        const TABLE: &[u8; 64] =
            b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
        for chunk in input.chunks(3) {
            let b0 = chunk[0] as u32;
            let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
            let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
            let n = (b0 << 16) | (b1 << 8) | b2;
            out.push(TABLE[((n >> 18) & 0x3F) as usize] as char);
            out.push(TABLE[((n >> 12) & 0x3F) as usize] as char);
            if chunk.len() > 1 {
                out.push(TABLE[((n >> 6) & 0x3F) as usize] as char);
            } else {
                out.push('=');
            }
            if chunk.len() > 2 {
                out.push(TABLE[(n & 0x3F) as usize] as char);
            } else {
                out.push('=');
            }
        }
        out
    }

    fn temp_packs_root(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("zmemo_pet_packs_{tag}_{}", Ulid::new()));
        fs::create_dir_all(&dir).expect("create temp packs dir");
        dir
    }

    #[test]
    fn path_validation_blocks_traversal_hidden_backslash_and_bad_extensions() {
        assert!(validate_relative_asset_path("idle.png").is_ok());
        assert!(validate_relative_asset_path("sprites/walk_sheet.webp").is_ok());
        assert!(validate_relative_asset_path("vector/pet.SVG").is_ok());

        // manifest.json is only allowed at root during import, never as an asset
        assert!(validate_relative_asset_path("manifest.json").is_err());
        assert!(validate_import_relative_path("manifest.json").is_ok());
        assert!(validate_import_relative_path("sub/manifest.json").is_err());

        for bad in [
            "",
            "/etc/passwd.png",
            "../secret.png",
            "sprites/../../secret.png",
            "./idle.png",
            "sprites/./idle.png",
            "sprites//idle.png",
            "sprites/idle.png/",
            "sprites\\idle.png",
            ".hidden.png",
            "sprites/.DS_Store.png",
            "idle.png\0.png",
            "idle\n.png",
            "C:idle.png",
            "script.js",
            "shell.sh",
            "photo.jpg",
            "noext",
        ] {
            assert!(
                validate_relative_asset_path(bad).is_err(),
                "expected asset path '{bad}' to be rejected"
            );
            assert!(
                validate_import_relative_path(bad).is_err(),
                "expected import path '{bad}' to be rejected"
            );
        }
    }

    #[test]
    fn asset_content_validation_checks_magic_and_blocks_dangerous_svg_and_gpu_redlines() {
        assert_eq!(validate_asset_bytes("a.png", MINIMAL_PNG), Ok("image/png"));
        assert_eq!(
            validate_asset_bytes("a.webp", MINIMAL_WEBP),
            Ok("image/webp")
        );
        assert_eq!(
            validate_asset_bytes("a.svg", SAFE_SVG),
            Ok("image/svg+xml")
        );

        // Wrong magic headers rejected
        assert!(validate_asset_bytes("fake.png", b"NOT_A_PNG_DATA").is_err());
        assert!(validate_asset_bytes("fake.webp", b"RIFF0000AVI ").is_err());
        assert!(validate_asset_bytes("fake.svg", b"<html><body>hi</body></html>").is_err());
        assert!(validate_asset_bytes("bad_utf8.svg", &[0xFF, 0xFE, 0xFD]).is_err());

        // SVG security & GPU redline blockers (case-insensitive)
        let forbidden_svgs: &[&str] = &[
            r#"<svg><SCRIPT>alert(1)</SCRIPT></svg>"#,
            r#"<svg><foreignObject><div>x</div></foreignObject></svg>"#,
            r#"<svg><a href="JaVaScRiPt:alert(1)">x</a></svg>"#,
            r#"<svg><style>@KeyFrames bob { from { opacity: 1; } }</style></svg>"#,
            r#"<svg><rect style="filter: drop-shadow(0 2px 4px #000)"/></svg>"#,
            r#"<svg><rect style="filter: BLUR(4px)"/></svg>"#,
            r#"<svg><rect style="backdrop-filter: saturate(1.2)"/></svg>"#,
            r#"<svg onload="alert(1)"><circle r="5"/></svg>"#,
            r#"<svg><circle onClick = "evil()" r="5"/></svg>"#,
            r#"<svg><image/onerror="x"/></svg>"#,
            r#"<svg width="10"onmouseover="x"/></svg>"#,
        ];
        for svg in forbidden_svgs {
            assert!(
                validate_asset_bytes("evil.svg", svg.as_bytes()).is_err(),
                "expected SVG to be rejected: {svg}"
            );
        }

        // Benign SVG attributes containing "on" inside words must NOT false-positive
        let benign_svg = br#"<svg xmlns="http://www.w3.org/2000/svg" version="1.1" direction="ltr"><text font-size="12">ok</text></svg>"#;
        assert_eq!(
            validate_asset_bytes("benign.svg", benign_svg),
            Ok("image/svg+xml")
        );
    }

    #[test]
    fn minimal_five_line_pack_and_pro_twenty_plus_state_pack_parse_and_clamp_fps() {
        let root = temp_packs_root("dual_tier");

        // 1. 5-line minimal static pack (no id, no optional fields)
        let minimal_manifest = r#"{
  "name": "极简小团子",
  "states": {
    "idle": { "src": "idle.png" }
  }
}"#;
        let minimal = import_custom_pet_pack_in_dir(
            &root,
            ImportPetPackInput {
                pack_id_hint: Some("mochi-mini".to_string()),
                files: vec![
                    ImportPetPackFileInput {
                        rel_path: "manifest.json".to_string(),
                        data_base64: format!(
                            "data:application/json;base64,{}",
                            encode_base64(minimal_manifest.as_bytes())
                        ),
                    },
                    ImportPetPackFileInput {
                        rel_path: "idle.png".to_string(),
                        data_base64: format!(
                            "data:image/png;base64,{}",
                            encode_base64(MINIMAL_PNG)
                        ),
                    },
                ],
            },
        )
        .expect("import minimal pack");

        assert_eq!(minimal.id, "mochi-mini");
        assert_eq!(minimal.pet_id, "custom:mochi-mini");
        assert_eq!(minimal.name, "极简小团子");
        assert_eq!(minimal.schema_version, 1);
        assert_eq!(minimal.default_width, 100);
        assert_eq!(minimal.habit_profile, "cat");
        assert!((minimal.ground_y - 0.95).abs() < 1e-5);
        assert_eq!(minimal.facing, "right");
        assert!(minimal.smooth_transition);
        assert!((minimal.walk_speed_ref - 72.0).abs() < 1e-5);
        assert!(minimal.idle_micro_actions);
        assert_eq!(minimal.preview_src, "idle.png");
        assert!(!minimal.animated);
        assert_eq!(minimal.states.len(), 1);
        let idle_spec = minimal.states.get("idle").expect("idle state");
        assert_eq!(idle_spec.cols, 1);
        assert_eq!(idle_spec.rows, 1);
        assert_eq!(idle_spec.frame_count, 1);
        // Default 8.0 fps clamped to <= 5.0 fps for idle state!
        assert_eq!(idle_spec.fps, 5.0);
        assert!(idle_spec.loop_anim);

        // 2. Pro 20+ action sprite sheet pack with out-of-range FPS, width, cols, unknown states
        let mut state_entries = Vec::new();
        let pro_keys = [
            "idle",
            "stand",
            "sit",
            "lie",
            "loaf",
            "sleep",
            "walk",
            "run",
            "trot",
            "happy",
            "worried",
            "climb",
            "dangle",
            "fall",
            "eat",
            "petted",
            "peek",
            "blink_purr",
            "stand_to_lie",
            "stretch",
            "groom",
            "yawn",
            "knead",
            "scratch",
            "bat_paw",
            "belly_roll",
            "pounce",
            "alert",
            "pout",
        ];
        for key in pro_keys {
            state_entries.push(format!(
                r#""{key}": {{"src": "sheets/main.webp", "cols": 4, "rows": 2, "frameCount": 99, "fps": 60.0, "loop": false}}"#
            ));
        }
        // Unknown key must be safely ignored without error
        state_entries.push(r#""future_laser_eyes": {"src": "sheets/nonexistent.png"}"#.to_string());

        let pro_manifest = format!(
            r#"{{
  "schemaVersion": 1,
  "id": "shiba-pro",
  "name": "专业柴犬包",
  "author": "ZMemo",
  "version": "1.2.0",
  "description": "29动作完整精灵表",
  "preview": "preview.svg",
  "defaultWidth": 240,
  "habitProfile": "puppy",
  "groundY": 1.8,
  "facing": "left",
  "smoothTransition": false,
  "walkSpeedRef": 999.0,
  "idleMicroActions": false,
  "states": {{ {} }}
}}"#,
            state_entries.join(",")
        );

        let pro = import_custom_pet_pack_in_dir(
            &root,
            ImportPetPackInput {
                pack_id_hint: None,
                files: vec![
                    ImportPetPackFileInput {
                        rel_path: "manifest.json".to_string(),
                        data_base64: encode_base64(pro_manifest.as_bytes()),
                    },
                    ImportPetPackFileInput {
                        rel_path: "sheets/main.webp".to_string(),
                        data_base64: encode_base64(MINIMAL_WEBP),
                    },
                    ImportPetPackFileInput {
                        rel_path: "preview.svg".to_string(),
                        data_base64: encode_base64(SAFE_SVG),
                    },
                ],
            },
        )
        .expect("import pro pack");

        assert_eq!(pro.id, "shiba-pro");
        assert_eq!(pro.default_width, 180); // clamped from 240
        assert_eq!(pro.habit_profile, "puppy");
        assert!((pro.ground_y - 1.0).abs() < 1e-5); // clamped from 1.8
        assert_eq!(pro.facing, "left");
        assert!(!pro.smooth_transition);
        assert!((pro.walk_speed_ref - 240.0).abs() < 1e-5); // clamped from 999
        assert!(!pro.idle_micro_actions);
        assert_eq!(pro.preview_src, "preview.svg");
        assert!(pro.animated);
        assert_eq!(pro.states.len(), 29);
        assert!(!pro.states.contains_key("future_laser_eyes"));

        // Idle states strictly clamped to 5.0 fps; active states strictly clamped to 24.0 fps
        for idle_key in IDLE_STATE_KEYS {
            let spec = pro.states.get(*idle_key).expect("idle state present");
            assert_eq!(spec.fps, 5.0, "idle state '{idle_key}' must clamp to <= 5.0");
            assert_eq!(spec.frame_count, 8, "frameCount clamped to cols*rows=8");
            assert!(!spec.loop_anim);
        }
        for active_key in ["walk", "run", "climb", "belly_roll", "pounce", "alert", "pout"] {
            let spec = pro.states.get(active_key).expect("active state present");
            assert_eq!(
                spec.fps, 24.0,
                "active state '{active_key}' must clamp to <= 24.0"
            );
        }

        // Runtime meta lookup reflects pack width and habit profile
        assert_eq!(
            resolve_custom_pack_runtime_meta_in_dir(&root, "custom:shiba-pro"),
            Some((180.0, "puppy".to_string()))
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn import_rejects_oversized_file_oversized_total_and_too_many_files() {
        let root = temp_packs_root("limits");
        let manifest = br#"{"id":"big-pack","name":"Big","states":{"idle":{"src":"idle.png"}}}"#;

        // 1. Single file > 2 MB rejected
        let mut oversized_png = MINIMAL_PNG.to_vec();
        oversized_png.resize(MAX_PACK_FILE_BYTES + 1, 0);
        let err_single = import_custom_pet_pack_in_dir(
            &root,
            ImportPetPackInput {
                pack_id_hint: None,
                files: vec![
                    ImportPetPackFileInput {
                        rel_path: "manifest.json".to_string(),
                        data_base64: encode_base64(manifest),
                    },
                    ImportPetPackFileInput {
                        rel_path: "idle.png".to_string(),
                        data_base64: encode_base64(&oversized_png),
                    },
                ],
            },
        )
        .unwrap_err();
        assert!(err_single.contains("2 MB"), "unexpected error: {err_single}");

        // 2. Total bytes > 16 MB rejected (9 x 2 MB = 18 MB)
        let mut two_mb_png = MINIMAL_PNG.to_vec();
        two_mb_png.resize(MAX_PACK_FILE_BYTES, 0);
        let two_mb_b64 = encode_base64(&two_mb_png);
        let mut many_big_files = vec![ImportPetPackFileInput {
            rel_path: "manifest.json".to_string(),
            data_base64: encode_base64(manifest),
        }];
        for idx in 0..9 {
            many_big_files.push(ImportPetPackFileInput {
                rel_path: if idx == 0 {
                    "idle.png".to_string()
                } else {
                    format!("extra_{idx}.png")
                },
                data_base64: two_mb_b64.clone(),
            });
        }
        let err_total = import_custom_pet_pack_in_dir(
            &root,
            ImportPetPackInput {
                pack_id_hint: None,
                files: many_big_files,
            },
        )
        .unwrap_err();
        assert!(err_total.contains("16 MB"), "unexpected error: {err_total}");

        // 3. File count > 64 rejected
        let small_png_b64 = encode_base64(MINIMAL_PNG);
        let mut too_many = vec![ImportPetPackFileInput {
            rel_path: "manifest.json".to_string(),
            data_base64: encode_base64(manifest),
        }];
        for idx in 0..MAX_PACK_FILES {
            too_many.push(ImportPetPackFileInput {
                rel_path: format!("f_{idx}.png"),
                data_base64: small_png_b64.clone(),
            });
        }
        let err_count = import_custom_pet_pack_in_dir(
            &root,
            ImportPetPackInput {
                pack_id_hint: None,
                files: too_many,
            },
        )
        .unwrap_err();
        assert!(err_count.contains("64"), "unexpected error: {err_count}");

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn protocol_serves_valid_assets_and_blocks_traversal_and_unsafe_files() {
        let root = temp_packs_root("protocol");
        let pack_dir = root.join("demo-cat");
        fs::create_dir_all(pack_dir.join("sub dir")).expect("create sub dir");
        fs::write(pack_dir.join("idle.png"), MINIMAL_PNG).expect("write png");
        fs::write(pack_dir.join("sub dir/walk 1.webp"), MINIMAL_WEBP).expect("write webp");
        fs::write(
            pack_dir.join("evil.svg"),
            b"<svg><script>alert(1)</script></svg>",
        )
        .expect("write evil svg");

        // Valid PNG with query string cache-buster
        let ok_png = handle_protocol_request_in_dir(&root, "/demo-cat/idle.png?v=123456");
        assert_eq!(ok_png.status().as_u16(), 200);
        assert_eq!(
            ok_png.headers().get("Content-Type").and_then(|v| v.to_str().ok()),
            Some("image/png")
        );
        assert_eq!(
            ok_png.headers().get("Cache-Control").and_then(|v| v.to_str().ok()),
            Some("public, max-age=3600")
        );
        assert_eq!(
            ok_png
                .headers()
                .get("X-Content-Type-Options")
                .and_then(|v| v.to_str().ok()),
            Some("nosniff")
        );
        assert_eq!(ok_png.body(), MINIMAL_PNG);

        // Percent-encoded subdirectory & spaces
        let ok_webp = handle_protocol_request_in_dir(
            &root,
            "/demo-cat/sub%20dir/walk%201.webp?v=999",
        );
        assert_eq!(ok_webp.status().as_u16(), 200);
        assert_eq!(
            ok_webp
                .headers()
                .get("Content-Type")
                .and_then(|v| v.to_str().ok()),
            Some("image/webp")
        );

        // Path traversal (raw and percent-encoded) blocked with 400
        assert_eq!(
            handle_protocol_request_in_dir(&root, "/demo-cat/../secret.png")
                .status()
                .as_u16(),
            400
        );
        assert_eq!(
            handle_protocol_request_in_dir(&root, "/demo-cat/%2e%2e/secret.png")
                .status()
                .as_u16(),
            400
        );
        // manifest.json is not served over image protocol
        assert_eq!(
            handle_protocol_request_in_dir(&root, "/demo-cat/manifest.json")
                .status()
                .as_u16(),
            400
        );
        // Malicious SVG blocked with 403
        assert_eq!(
            handle_protocol_request_in_dir(&root, "/demo-cat/evil.svg")
                .status()
                .as_u16(),
            403
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn symlink_escape_is_blocked_by_protocol_and_pack_loader() {
        use std::os::unix::fs::symlink;

        let root = temp_packs_root("symlink");
        let outside = temp_packs_root("outside_secret");
        let outside_png = outside.join("secret.png");
        fs::write(&outside_png, MINIMAL_PNG).expect("write outside png");

        let pack_dir = root.join("sym-cat");
        fs::create_dir_all(&pack_dir).expect("create pack dir");
        fs::write(
            pack_dir.join("manifest.json"),
            r#"{"id":"sym-cat","name":"Sym","states":{"idle":{"src":"leak.png"}}}"#,
        )
        .expect("write manifest");
        symlink(&outside_png, pack_dir.join("leak.png")).expect("create escape symlink");

        // Protocol strictly blocks symlink pointing outside pack_dir
        let resp = handle_protocol_request_in_dir(&root, "/sym-cat/leak.png");
        assert_eq!(resp.status().as_u16(), 403);

        // Loader & listing skip the pack with a warning instead of trusting the symlink
        assert!(load_pack_from_dir(&pack_dir, "sym-cat").is_err());
        let listed = list_custom_pet_packs_in_dir(&root);
        assert!(listed.packs.is_empty());
        assert_eq!(listed.warnings.len(), 1);

        let _ = fs::remove_dir_all(&root);
        let _ = fs::remove_dir_all(&outside);
    }

    #[test]
    fn import_overwrite_list_delete_and_active_pet_fallback_flow() {
        let root = temp_packs_root("lifecycle");
        let repo = NoteRepository::open_in_memory().expect("open in-memory repo");

        // Seed a corrupt pack folder to confirm list_custom_pet_packs skips it with warning
        let broken_dir = root.join("broken-pack");
        fs::create_dir_all(&broken_dir).expect("create broken dir");
        fs::write(broken_dir.join("manifest.json"), "{ invalid json").expect("write broken json");

        // 1. Import v1
        let v1_manifest =
            r#"{"id":"neko-1","name":"小花 v1","defaultWidth":96,"states":{"idle":{"src":"idle.png"}}}"#
                .as_bytes();
        let v1 = import_custom_pet_pack_in_dir(
            &root,
            ImportPetPackInput {
                pack_id_hint: None,
                files: vec![
                    ImportPetPackFileInput {
                        rel_path: "manifest.json".to_string(),
                        data_base64: encode_base64(v1_manifest),
                    },
                    ImportPetPackFileInput {
                        rel_path: "idle.png".to_string(),
                        data_base64: encode_base64(MINIMAL_PNG),
                    },
                ],
            },
        )
        .expect("import v1");
        assert_eq!(v1.name, "小花 v1");
        assert_eq!(v1.default_width, 96);

        // 2. Overwrite with v2
        let v2_manifest = r#"{"id":"neko-1","name":"小花 v2","defaultWidth":132,"habitProfile":"pixel","states":{"idle":{"src":"idle.webp"}}}"#.as_bytes();
        let v2 = import_custom_pet_pack_in_dir(
            &root,
            ImportPetPackInput {
                pack_id_hint: None,
                files: vec![
                    ImportPetPackFileInput {
                        rel_path: "manifest.json".to_string(),
                        data_base64: encode_base64(v2_manifest),
                    },
                    ImportPetPackFileInput {
                        rel_path: "idle.webp".to_string(),
                        data_base64: encode_base64(MINIMAL_WEBP),
                    },
                ],
            },
        )
        .expect("overwrite v2");
        assert_eq!(v2.name, "小花 v2");
        assert_eq!(v2.default_width, 132);
        assert_eq!(v2.habit_profile, "pixel");
        // Old idle.png should no longer exist after atomic replacement
        assert!(!root.join("neko-1/idle.png").exists());

        // 3. List packs returns valid pack + warning for corrupt pack
        let listed = list_custom_pet_packs_in_dir(&root);
        assert_eq!(listed.packs.len(), 1);
        assert_eq!(listed.packs[0].id, "neko-1");
        assert_eq!(listed.warnings.len(), 1);
        assert!(listed.warnings[0].contains("broken-pack"));

        // 4. Activate custom:neko-1 in DB, then delete -> auto fallback to "auto"
        repo.update_settings(UpdateSettingsInput {
            pet_id: Some("custom:neko-1".to_string()),
            ..Default::default()
        })
        .expect("set active custom pet");
        assert_eq!(repo.get_settings().expect("read").pet_id, "custom:neko-1");

        let (del_res, updated) =
            delete_custom_pet_pack_in_dir(&root, &repo, "neko-1").expect("delete active pack");
        assert!(del_res.deleted);
        assert_eq!(del_res.fallback_pet_id.as_deref(), Some("auto"));
        assert_eq!(updated.expect("updated settings").pet_id, "auto");
        assert_eq!(repo.get_settings().expect("reloaded").pet_id, "auto");
        assert!(!root.join("neko-1").exists());

        // 5. Startup guard falls back when settings point to a manually deleted custom pack
        repo.update_settings(UpdateSettingsInput {
            pet_id: Some("custom:ghost-pack".to_string()),
            ..Default::default()
        })
        .expect("seed missing custom pet");
        let missing = ensure_active_pet_id_exists_in_dir(&repo, &root);
        assert_eq!(missing.as_deref(), Some("custom:ghost-pack"));
        assert_eq!(repo.get_settings().expect("after guard").pet_id, "auto");

        let _ = fs::remove_dir_all(&root);
    }
}
