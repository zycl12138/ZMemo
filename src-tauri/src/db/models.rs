use serde::{Deserialize, Deserializer, Serialize};
use std::collections::BTreeMap;
use std::time::{SystemTime, UNIX_EPOCH};

pub const VALID_SKIN_IDS: &[&str] = &[
    "auto",
    "macos-native",
    "windows-native",
    "creamy-puppy",
    "strawberry-journal",
    "pixel-pet",
    "cloud-cat",
    "aurora-glass",
    "craft-paper",
    "cyber-neon",
];

pub fn current_platform() -> &'static str {
    #[cfg(target_os = "macos")]
    {
        "macos"
    }
    #[cfg(target_os = "windows")]
    {
        "windows"
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        "linux"
    }
}

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

pub const VALID_PET_IDS: &[&str] = &["auto", "none", "puppy", "cat", "pixel", "xiaoman"];
pub const CUSTOM_PET_ID_PREFIX: &str = "custom:";
pub const MAX_PET_PACK_ID_LEN: usize = 48;
pub const VALID_PET_MODES: &[&str] = &["in-window", "desktop"];
pub const VALID_PET_SIZES: &[&str] = &["auto", "small", "medium", "large", "xlarge"];
pub const VALID_PET_ACTIVITY_LEVELS: &[&str] = &["quiet", "balanced", "lively"];
pub const VALID_PET_DESKTOP_ZONE_MODES: &[&str] = &["free", "bottom-strip"];
pub const VALID_PET_STRIP_ALIGNS: &[&str] = &["left", "center", "right"];
pub const VALID_PET_FOCUS_MODES: &[&str] = &["normal", "ghost", "hidden", "muted"];
pub const VALID_PET_DOUBLE_CLICK_ACTIONS: &[&str] = &["ball", "hub", "pomodoro", "ghost"];
pub const VALID_PET_EVENT_FREQUENCIES: &[&str] = &["off", "low", "active"];
pub const VALID_PET_SEDENTARY_MINUTES: &[i32] = &[0, 60, 90];
pub const VALID_LIST_DENSITIES: &[&str] = &["compact", "comfortable", "spacious"];
pub const VALID_REMINDER_AUTO_DISMISS_SECONDS: &[i32] = &[0, 15, 30];
pub const VALID_REMINDER_PET_ADVANCE_MINUTES: &[i32] = &[0, 3, 5, 10];
pub const VALID_STICKY_TARGET_TYPES: &[&str] = &["note", "group", "list", "compose"];
pub const VALID_CLIPBOARD_CAPTURE_MODES: &[&str] = &["drawer", "sticky"];
pub const ERR_SHORTCUT_CONFLICT: &str = "快捷键冲突：不能与已有全局快捷键重复";

pub fn is_valid_clipboard_capture_mode(mode: &str) -> bool {
    VALID_CLIPBOARD_CAPTURE_MODES.contains(&mode)
}

pub fn normalize_clipboard_capture_mode(mode: &str) -> String {
    let trimmed = mode.trim().to_ascii_lowercase();
    if is_valid_clipboard_capture_mode(&trimmed) {
        trimmed
    } else {
        default_clipboard_capture_mode()
    }
}

/// Case-insensitive duplicate check across non-empty global shortcut strings.
pub fn validate_distinct_shortcut_strings(shortcuts: &[&str]) -> Result<(), String> {
    let mut seen: Vec<String> = Vec::with_capacity(shortcuts.len());
    for raw in shortcuts {
        let normalized = raw.trim().to_ascii_lowercase();
        if normalized.is_empty() {
            continue;
        }
        if seen.iter().any(|existing| existing == &normalized) {
            return Err(ERR_SHORTCUT_CONFLICT.to_string());
        }
        seen.push(normalized);
    }
    Ok(())
}

pub fn is_valid_skin_id(skin_id: &str) -> bool {
    VALID_SKIN_IDS.contains(&skin_id)
}

pub fn is_valid_pet_pack_id(pack_id: &str) -> bool {
    if pack_id.is_empty() || pack_id.len() > MAX_PET_PACK_ID_LEN {
        return false;
    }
    if VALID_PET_IDS.contains(&pack_id) {
        return false;
    }
    let bytes = pack_id.as_bytes();
    if !(bytes[0].is_ascii_lowercase() || bytes[0].is_ascii_digit()) {
        return false;
    }
    bytes.iter().all(|&b| {
        b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_'
    })
}

pub fn parse_custom_pet_pack_id(pet_id: &str) -> Option<&str> {
    let rest = pet_id.strip_prefix(CUSTOM_PET_ID_PREFIX)?;
    if is_valid_pet_pack_id(rest) {
        Some(rest)
    } else {
        None
    }
}

pub fn is_valid_pet_id(pet_id: &str) -> bool {
    VALID_PET_IDS.contains(&pet_id) || parse_custom_pet_pack_id(pet_id).is_some()
}

pub fn is_valid_pet_mode(pet_mode: &str) -> bool {
    VALID_PET_MODES.contains(&pet_mode)
}

pub fn is_valid_pet_size(pet_size: &str) -> bool {
    VALID_PET_SIZES.contains(&pet_size)
}

pub fn is_valid_pet_activity_level(level: &str) -> bool {
    VALID_PET_ACTIVITY_LEVELS.contains(&level)
}

pub fn is_valid_pet_desktop_zone_mode(mode: &str) -> bool {
    VALID_PET_DESKTOP_ZONE_MODES.contains(&mode)
}

pub fn is_valid_pet_strip_align(align: &str) -> bool {
    VALID_PET_STRIP_ALIGNS.contains(&align)
}

pub fn is_valid_pet_focus_mode(mode: &str) -> bool {
    VALID_PET_FOCUS_MODES.contains(&mode)
}

pub fn is_valid_pet_double_click_action(action: &str) -> bool {
    VALID_PET_DOUBLE_CLICK_ACTIONS.contains(&action)
}

pub fn is_valid_pet_event_frequency(freq: &str) -> bool {
    VALID_PET_EVENT_FREQUENCIES.contains(&freq)
}

pub fn is_valid_pet_sedentary_minutes(minutes: i32) -> bool {
    VALID_PET_SEDENTARY_MINUTES.contains(&minutes)
}

pub fn normalize_pet_sedentary_minutes(minutes: i32) -> i32 {
    if is_valid_pet_sedentary_minutes(minutes) {
        minutes
    } else {
        0
    }
}

pub fn is_valid_list_density(density: &str) -> bool {
    VALID_LIST_DENSITIES.contains(&density)
}

pub fn is_valid_reminder_auto_dismiss_seconds(seconds: i32) -> bool {
    VALID_REMINDER_AUTO_DISMISS_SECONDS.contains(&seconds)
}

pub fn normalize_reminder_auto_dismiss_seconds(seconds: i32) -> i32 {
    if is_valid_reminder_auto_dismiss_seconds(seconds) {
        seconds
    } else {
        0
    }
}

pub fn is_valid_reminder_pet_advance_minutes(minutes: i32) -> bool {
    VALID_REMINDER_PET_ADVANCE_MINUTES.contains(&minutes)
}

pub fn normalize_reminder_pet_advance_minutes(minutes: i32) -> i32 {
    if is_valid_reminder_pet_advance_minutes(minutes) {
        minutes
    } else {
        default_reminder_pet_advance_minutes()
    }
}

pub fn normalize_drawer_width(width: f64) -> f64 {
    if width.is_finite() {
        width.clamp(300.0, 640.0)
    } else {
        default_drawer_width()
    }
}

pub fn normalize_drawer_height(height: f64) -> f64 {
    if height.is_finite() {
        height.clamp(400.0, 920.0)
    } else {
        default_drawer_height()
    }
}

pub fn normalize_drawer_opacity(opacity: i32) -> i32 {
    opacity.clamp(35, 100)
}

pub fn normalize_drawer_collapsed_width(width: i32) -> i32 {
    if width >= 8 {
        10
    } else {
        6
    }
}

pub fn normalize_font_size_px(px: i32) -> i32 {
    px.clamp(11, 20)
}

pub fn normalize_default_sticky_opacity(opacity: i32) -> i32 {
    opacity.clamp(40, 100)
}

pub const DEFAULT_PET_OPACITY: i32 = 100;
pub const DEFAULT_PET_GHOST_OPACITY: i32 = 42;
pub const PET_OPACITY_MIN: i32 = 10;
pub const PET_OPACITY_MAX: i32 = 100;

pub fn normalize_pet_opacity(opacity: i32) -> i32 {
    opacity.clamp(PET_OPACITY_MIN, PET_OPACITY_MAX)
}

pub fn normalize_pet_ghost_opacity(opacity: i32) -> i32 {
    opacity.clamp(PET_OPACITY_MIN, PET_OPACITY_MAX)
}

pub const DEFAULT_PET_HOOK_PORT: u16 = 47891;
pub const PET_HOOK_PORT_MIN: u16 = 1024;
pub const PET_HOOK_PORT_MAX: u16 = 65535;

pub fn normalize_pet_strip_width_pct(pct: i32) -> i32 {
    pct.clamp(30, 100)
}

pub fn normalize_pet_hook_port(port: u16) -> u16 {
    if port == 0 {
        return DEFAULT_PET_HOOK_PORT;
    }
    port.clamp(PET_HOOK_PORT_MIN, PET_HOOK_PORT_MAX)
}

pub fn generate_pet_hook_token() -> String {
    const ALPHABET: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
    let mut out = String::with_capacity(24);
    let mut pools = [
        ulid::Ulid::new().0,
        ulid::Ulid::new().0,
        ulid::Ulid::new().0,
    ];
    for i in 0..24 {
        let mut x = (pools[i / 8] >> ((i % 8) * 16)) as u64
            ^ (i as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        x ^= x >> 30;
        x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
        x ^= x >> 27;
        x = x.wrapping_mul(0x94D0_49BB_1331_11EB);
        x ^= x >> 31;
        pools[i / 8] = pools[i / 8].rotate_left(7) ^ (x as u128);
        out.push(ALPHABET[(x as usize) % ALPHABET.len()] as char);
    }
    out
}

/// Default logical sprite width (px) when `petSize == "auto"`, resolved by pet ID.
/// SVG pets stay at 68px; the real-photo pet `xiaoman` needs 140px; custom sprite packs default to 100px.
pub fn auto_pet_width_for_id(pet_id: &str) -> f64 {
    let trimmed = pet_id.trim();
    if parse_custom_pet_pack_id(trimmed).is_some() {
        return 100.0;
    }
    match trimmed.to_lowercase().as_str() {
        "xiaoman" => 140.0,
        _ => 68.0,
    }
}

/// Resolve the logical pet sprite width (`68 | 100 | 140 | 180`) from `petSize` and `petId`.
pub fn resolve_pet_sprite_width(pet_size: &str, pet_id: &str) -> f64 {
    match pet_size.trim().to_lowercase().as_str() {
        "small" => 68.0,
        "medium" => 100.0,
        "large" => 140.0,
        "xlarge" => 180.0,
        _ => auto_pet_width_for_id(pet_id),
    }
}

/// Resolve the square desktop-pet window dimension in logical px for a given sprite width.
/// Reserves generous headroom (`+104px`, floor `180px`) so hover badges and radial menus never clip.
pub fn resolve_pet_window_size(sprite_width: f64) -> f64 {
    (sprite_width.clamp(68.0, 220.0) + 104.0).max(180.0).round()
}

pub fn is_valid_sticky_target_type(target_type: &str) -> bool {
    VALID_STICKY_TARGET_TYPES.contains(&target_type)
}

fn deserialize_double_option<'de, T, D>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    T: Deserialize<'de>,
    D: Deserializer<'de>,
{
    Option::<T>::deserialize(deserializer).map(Some)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GroupDto {
    pub id: String,
    pub name: String,
    pub color: String,
    pub sort_order: f64,
    pub created_at: i64,
    pub updated_at: i64,
    pub version: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct NoteDto {
    pub id: String,
    pub group_id: Option<String>,
    pub title: String,
    pub content: String,
    pub is_done: bool,
    pub done_at: Option<i64>,
    pub is_pinned: bool,
    pub is_menubar_pinned: bool,
    pub is_archived: bool,
    #[serde(default)]
    pub is_private: bool,
    pub sort_order: f64,
    pub remind_at: Option<i64>,
    #[serde(default)]
    pub remind_repeat: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deleted_at: Option<i64>,
    pub version: i64,
    pub device_id: String,
    pub sync_status: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateGroupInput {
    pub id: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub color: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct NoteBackupImportPreviewDto {
    pub groups_to_add: usize,
    pub groups_to_update: usize,
    pub notes_to_add: usize,
    pub notes_to_update: usize,
    pub notes_skipped: usize,
    pub total_groups: usize,
    pub total_notes: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct NoteBackupImportResultDto {
    pub groups_added: usize,
    pub groups_updated: usize,
    pub notes_added: usize,
    pub notes_updated: usize,
    pub notes_skipped: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SavedAttachmentDto {
    pub filename: String,
    pub url: String,
    pub size_bytes: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct StickyWindowDto {
    pub id: String,
    pub target_type: String,
    pub target_id: String,
    pub skin_id: Option<String>,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub always_on_top: bool,
    #[serde(default)]
    pub click_through: bool,
    pub is_open: bool,
    #[serde(default)]
    pub bound_app_id: Option<String>,
    #[serde(default)]
    pub bound_app_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RunningAppDto {
    pub app_id: String,
    pub app_name: String,
    #[serde(default)]
    pub is_recent: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct HookJumpResultDto {
    pub jumped: bool,
    pub target_name: Option<String>,
    pub fallback_to_hub: bool,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AppSettingsDto {
    #[serde(default = "default_skin_id")]
    pub skin_id: String,
    #[serde(default = "default_resolved_platform")]
    pub resolved_platform: String,
    #[serde(default = "default_dock_side")]
    pub dock_side: String,
    #[serde(default = "default_hover_expand_delay_ms")]
    pub hover_expand_delay_ms: u64,
    #[serde(default = "default_leave_collapse_delay_ms")]
    pub leave_collapse_delay_ms: u64,
    #[serde(default = "default_auto_archive_done_hours")]
    pub auto_archive_done_hours: u64,
    #[serde(default = "default_global_shortcut")]
    pub global_shortcut: String,
    #[serde(default = "default_click_through_shortcut")]
    pub click_through_shortcut: String,
    #[serde(default = "default_clipboard_capture_shortcut")]
    pub clipboard_capture_shortcut: String,
    #[serde(default = "default_clipboard_capture_mode")]
    pub clipboard_capture_mode: String,
    #[serde(default)]
    pub sound_enabled: bool,
    #[serde(default)]
    pub content_protected: bool,
    #[serde(default = "default_true")]
    pub show_in_dock_or_taskbar: bool,
    #[serde(default)]
    pub custom_sticker_data_url: Option<String>,
    #[serde(default)]
    pub custom_sticker_label: Option<String>,
    #[serde(default = "default_true")]
    pub onboarding_done: bool,
    #[serde(default = "default_pet_id")]
    pub pet_id: String,
    #[serde(default = "default_true")]
    pub pet_interactive: bool,
    #[serde(default = "default_pet_mode")]
    pub pet_mode: String,
    #[serde(default = "default_pet_size")]
    pub pet_size: String,
    #[serde(default = "default_pet_opacity")]
    pub pet_opacity: i32,
    #[serde(default = "default_pet_ghost_opacity")]
    pub pet_ghost_opacity: i32,
    #[serde(default = "default_true")]
    pub pet_mischief_enabled: bool,
    #[serde(default = "default_true")]
    pub pet_routine_enabled: bool,
    #[serde(default = "default_pet_activity_level")]
    pub pet_activity_level: String,
    #[serde(default = "default_pet_desktop_zone_mode")]
    pub pet_desktop_zone_mode: String,
    #[serde(default = "default_pet_strip_width_pct")]
    pub pet_strip_width_pct: i32,
    #[serde(default = "default_pet_strip_align")]
    pub pet_strip_align: String,
    #[serde(default = "default_pet_focus_mode")]
    pub pet_focus_mode: String,
    #[serde(default = "default_pet_double_click_action")]
    pub pet_double_click_action: String,
    #[serde(default = "default_true")]
    pub pet_rpg_enabled: bool,
    #[serde(default)]
    pub pet_hook_enabled: bool,
    #[serde(default = "default_pet_hook_port")]
    pub pet_hook_port: u16,
    #[serde(default)]
    pub pet_hook_token: String,
    #[serde(default)]
    pub pet_system_metrics_enabled: bool,
    #[serde(default = "default_pet_event_frequency")]
    pub pet_event_frequency: String,
    #[serde(default)]
    pub pet_sedentary_minutes: i32,
    #[serde(default = "default_true")]
    pub auto_check_updates: bool,
    #[serde(default = "default_update_check_interval_minutes")]
    pub update_check_interval_minutes: u64,
    #[serde(default)]
    pub auto_install_updates: bool,
    #[serde(default = "default_update_mirror_mode")]
    pub update_mirror_mode: String,
    #[serde(default)]
    pub update_mirror_url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_seen_version: Option<String>,
    #[serde(default)]
    pub launch_at_login: bool,
    #[serde(default = "default_drawer_width")]
    pub drawer_width: f64,
    #[serde(default = "default_drawer_height")]
    pub drawer_height: f64,
    #[serde(default)]
    pub drawer_size_locked: bool,
    #[serde(default = "default_drawer_opacity")]
    pub drawer_opacity: i32,
    #[serde(default = "default_true")]
    pub drawer_restore_opacity_on_hover: bool,
    #[serde(default = "default_true")]
    pub drawer_always_on_top: bool,
    #[serde(default = "default_true")]
    pub drawer_edge_dock_enabled: bool,
    #[serde(default = "default_true")]
    pub drawer_collapse_on_blur: bool,
    #[serde(default = "default_drawer_collapsed_width")]
    pub drawer_collapsed_width: i32,
    #[serde(default = "default_font_size_px")]
    pub font_size_px: i32,
    #[serde(default = "default_list_density")]
    pub list_density: String,
    #[serde(default = "default_sticky_opacity")]
    pub default_sticky_opacity: i32,
    #[serde(default)]
    pub reminder_auto_dismiss_seconds: i32,
    #[serde(default = "default_reminder_pet_advance_minutes")]
    pub reminder_pet_advance_minutes: i32,
}

fn default_reminder_pet_advance_minutes() -> i32 {
    5
}

fn default_skin_id() -> String {
    "auto".to_string()
}

fn default_resolved_platform() -> String {
    current_platform().to_string()
}

fn default_dock_side() -> String {
    "right".to_string()
}

fn default_hover_expand_delay_ms() -> u64 {
    180
}

fn default_leave_collapse_delay_ms() -> u64 {
    450
}

fn default_auto_archive_done_hours() -> u64 {
    24
}

fn default_global_shortcut() -> String {
    "Alt+`".to_string()
}

fn default_click_through_shortcut() -> String {
    "Alt+Shift+P".to_string()
}

fn default_clipboard_capture_shortcut() -> String {
    "Alt+Shift+V".to_string()
}

fn default_clipboard_capture_mode() -> String {
    "drawer".to_string()
}

fn default_true() -> bool {
    true
}

fn default_pet_id() -> String {
    "auto".to_string()
}

fn default_pet_mode() -> String {
    "in-window".to_string()
}

fn default_pet_size() -> String {
    "auto".to_string()
}

fn default_pet_opacity() -> i32 {
    DEFAULT_PET_OPACITY
}

fn default_pet_ghost_opacity() -> i32 {
    DEFAULT_PET_GHOST_OPACITY
}

fn default_pet_activity_level() -> String {
    "balanced".to_string()
}

fn default_pet_desktop_zone_mode() -> String {
    "free".to_string()
}

fn default_pet_strip_width_pct() -> i32 {
    60
}

fn default_pet_strip_align() -> String {
    "center".to_string()
}

fn default_pet_focus_mode() -> String {
    "normal".to_string()
}

fn default_pet_double_click_action() -> String {
    "ball".to_string()
}

fn default_update_check_interval_minutes() -> u64 {
    10
}

fn default_pet_hook_port() -> u16 {
    DEFAULT_PET_HOOK_PORT
}

fn default_pet_event_frequency() -> String {
    "low".to_string()
}

fn default_drawer_width() -> f64 {
    348.0
}

fn default_drawer_height() -> f64 {
    580.0
}

fn default_drawer_opacity() -> i32 {
    100
}

fn default_drawer_collapsed_width() -> i32 {
    6
}

fn default_font_size_px() -> i32 {
    13
}

fn default_list_density() -> String {
    "comfortable".to_string()
}

fn default_sticky_opacity() -> i32 {
    100
}

pub fn normalize_update_check_interval_minutes(minutes: u64) -> u64 {
    if minutes == 0 {
        return default_update_check_interval_minutes();
    }
    minutes.clamp(5, 1440)
}

fn default_update_mirror_mode() -> String {
    "auto".to_string()
}

pub fn is_valid_update_mirror_mode(mode: &str) -> bool {
    matches!(mode, "auto" | "direct" | "custom")
}

pub fn normalize_last_seen_version_opt(raw: &str) -> Option<String> {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    if trimmed.is_empty() || trimmed.len() > 32 {
        return None;
    }
    if !trimmed
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-' || b == b'+')
    {
        return None;
    }
    Some(trimmed.to_string())
}

/// Validate and normalize a custom GitHub release mirror prefix URL.
/// Empty string clears the custom mirror; non-empty values must be valid `https://` URLs
/// without credentials, query strings, or fragments, normalized with a single trailing `/`.
pub fn normalize_update_mirror_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(String::new());
    }
    if trimmed.len() > 256 || trimmed.chars().any(char::is_whitespace) {
        return Err("镜像地址格式无效（长度超限或包含空白字符）".to_string());
    }
    let parsed = tauri::Url::parse(trimmed)
        .map_err(|_| "镜像地址格式无效，请输入完整的 https:// 网址".to_string())?;
    if parsed.scheme() != "https" {
        return Err("出于安全考虑，自定义更新镜像仅支持 https:// 协议".to_string());
    }
    if parsed.host_str().map(str::is_empty).unwrap_or(true) {
        return Err("镜像地址缺少有效域名".to_string());
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("镜像地址不能包含账号密码".to_string());
    }
    if parsed.query().is_some() || parsed.fragment().is_some() {
        return Err("镜像前缀不需要包含查询参数或锚点".to_string());
    }
    let mut normalized = parsed.as_str().to_string();
    while normalized.ends_with('/') {
        normalized.pop();
    }
    normalized.push('/');
    Ok(normalized)
}

impl Default for AppSettingsDto {
    fn default() -> Self {
        Self {
            skin_id: default_skin_id(),
            resolved_platform: default_resolved_platform(),
            dock_side: default_dock_side(),
            hover_expand_delay_ms: default_hover_expand_delay_ms(),
            leave_collapse_delay_ms: default_leave_collapse_delay_ms(),
            auto_archive_done_hours: default_auto_archive_done_hours(),
            global_shortcut: default_global_shortcut(),
            click_through_shortcut: default_click_through_shortcut(),
            clipboard_capture_shortcut: default_clipboard_capture_shortcut(),
            clipboard_capture_mode: default_clipboard_capture_mode(),
            sound_enabled: false,
            content_protected: false,
            show_in_dock_or_taskbar: true,
            custom_sticker_data_url: None,
            custom_sticker_label: None,
            onboarding_done: true,
            pet_id: default_pet_id(),
            pet_interactive: true,
            pet_mode: default_pet_mode(),
            pet_size: default_pet_size(),
            pet_opacity: default_pet_opacity(),
            pet_ghost_opacity: default_pet_ghost_opacity(),
            pet_mischief_enabled: true,
            pet_routine_enabled: true,
            pet_activity_level: default_pet_activity_level(),
            pet_desktop_zone_mode: default_pet_desktop_zone_mode(),
            pet_strip_width_pct: default_pet_strip_width_pct(),
            pet_strip_align: default_pet_strip_align(),
            pet_focus_mode: default_pet_focus_mode(),
            pet_double_click_action: default_pet_double_click_action(),
            pet_rpg_enabled: true,
            pet_hook_enabled: false,
            pet_hook_port: default_pet_hook_port(),
            pet_hook_token: String::new(),
            pet_system_metrics_enabled: false,
            pet_event_frequency: default_pet_event_frequency(),
            pet_sedentary_minutes: 0,
            auto_check_updates: true,
            update_check_interval_minutes: default_update_check_interval_minutes(),
            auto_install_updates: false,
            update_mirror_mode: default_update_mirror_mode(),
            update_mirror_url: String::new(),
            last_seen_version: None,
            launch_at_login: false,
            drawer_width: default_drawer_width(),
            drawer_height: default_drawer_height(),
            drawer_size_locked: false,
            drawer_opacity: default_drawer_opacity(),
            drawer_restore_opacity_on_hover: true,
            drawer_always_on_top: true,
            drawer_edge_dock_enabled: true,
            drawer_collapse_on_blur: true,
            drawer_collapsed_width: default_drawer_collapsed_width(),
            font_size_px: default_font_size_px(),
            list_density: default_list_density(),
            default_sticky_opacity: default_sticky_opacity(),
            reminder_auto_dismiss_seconds: 0,
            reminder_pet_advance_minutes: default_reminder_pet_advance_minutes(),
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DrawerSizeDto {
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DrawerStateDto {
    pub collapsed: bool,
    pub pinned: bool,
    #[serde(default = "default_true")]
    pub docked: bool,
    pub dock_side: String,
    pub sleeping: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SyncStatusDto {
    pub enabled: bool,
    pub provider: String,
    pub device_id: String,
    pub pending_count: i64,
    pub last_sync_cursor: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateGroupInput {
    pub name: String,
    pub color: String,
}

#[derive(Debug, Default, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListNotesQuery {
    #[serde(default)]
    pub group_id: Option<String>,
    #[serde(default)]
    pub include_archived: Option<bool>,
    #[serde(default)]
    pub search: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateNoteInput {
    pub title: String,
    #[serde(default)]
    pub content: Option<String>,
    #[serde(default)]
    pub group_id: Option<String>,
    #[serde(default)]
    pub remind_at: Option<i64>,
    #[serde(default)]
    pub remind_repeat: Option<String>,
    #[serde(default)]
    pub is_private: Option<bool>,
}

#[derive(Debug, Default, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateNoteInput {
    pub id: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub content: Option<String>,
    #[serde(default)]
    pub group_id: Option<String>,
    #[serde(default)]
    pub clear_group: Option<bool>,
    #[serde(default)]
    pub is_pinned: Option<bool>,
    #[serde(default)]
    pub is_private: Option<bool>,
    #[serde(default)]
    pub remind_at: Option<i64>,
    #[serde(default)]
    pub clear_remind: Option<bool>,
    #[serde(default)]
    pub remind_repeat: Option<String>,
    #[serde(default)]
    pub clear_remind_repeat: Option<bool>,
    #[serde(default)]
    pub expected_version: Option<i64>,
    #[serde(default)]
    pub base_title: Option<String>,
    #[serde(default)]
    pub base_content: Option<String>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub base_group_id: Option<Option<String>>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub base_remind_at: Option<Option<i64>>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub base_remind_repeat: Option<Option<String>>,
    #[serde(default)]
    pub base_is_pinned: Option<bool>,
    #[serde(default)]
    pub base_is_private: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenStickyWindowInput {
    pub target_type: String,
    pub target_id: String,
    #[serde(default)]
    pub skin_id: Option<String>,
}

#[derive(Debug, Default, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateSettingsInput {
    #[serde(default)]
    pub skin_id: Option<String>,
    #[serde(default)]
    #[allow(dead_code)]
    pub resolved_platform: Option<String>,
    #[serde(default)]
    pub dock_side: Option<String>,
    #[serde(default)]
    pub hover_expand_delay_ms: Option<u64>,
    #[serde(default)]
    pub leave_collapse_delay_ms: Option<u64>,
    #[serde(default)]
    pub auto_archive_done_hours: Option<u64>,
    #[serde(default)]
    pub global_shortcut: Option<String>,
    #[serde(default)]
    pub click_through_shortcut: Option<String>,
    #[serde(default)]
    pub clipboard_capture_shortcut: Option<String>,
    #[serde(default)]
    pub clipboard_capture_mode: Option<String>,
    #[serde(default)]
    pub sound_enabled: Option<bool>,
    #[serde(default)]
    pub content_protected: Option<bool>,
    #[serde(default)]
    pub show_in_dock_or_taskbar: Option<bool>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub custom_sticker_data_url: Option<Option<String>>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub custom_sticker_label: Option<Option<String>>,
    #[serde(default)]
    pub onboarding_done: Option<bool>,
    #[serde(default)]
    pub pet_id: Option<String>,
    #[serde(default)]
    pub pet_interactive: Option<bool>,
    #[serde(default)]
    pub pet_mode: Option<String>,
    #[serde(default)]
    pub pet_size: Option<String>,
    #[serde(default)]
    pub pet_opacity: Option<i32>,
    #[serde(default)]
    pub pet_ghost_opacity: Option<i32>,
    #[serde(default)]
    pub pet_mischief_enabled: Option<bool>,
    #[serde(default)]
    pub pet_routine_enabled: Option<bool>,
    #[serde(default)]
    pub pet_activity_level: Option<String>,
    #[serde(default)]
    pub pet_desktop_zone_mode: Option<String>,
    #[serde(default)]
    pub pet_strip_width_pct: Option<i32>,
    #[serde(default)]
    pub pet_strip_align: Option<String>,
    #[serde(default)]
    pub pet_focus_mode: Option<String>,
    #[serde(default)]
    pub pet_double_click_action: Option<String>,
    #[serde(default)]
    pub pet_rpg_enabled: Option<bool>,
    #[serde(default)]
    pub pet_hook_enabled: Option<bool>,
    #[serde(default)]
    pub pet_hook_port: Option<u16>,
    #[serde(default)]
    pub pet_hook_token: Option<String>,
    #[serde(default)]
    pub pet_system_metrics_enabled: Option<bool>,
    #[serde(default)]
    pub pet_event_frequency: Option<String>,
    #[serde(default)]
    pub pet_sedentary_minutes: Option<i32>,
    #[serde(default)]
    pub auto_check_updates: Option<bool>,
    #[serde(default)]
    pub update_check_interval_minutes: Option<u64>,
    #[serde(default)]
    pub auto_install_updates: Option<bool>,
    #[serde(default)]
    pub update_mirror_mode: Option<String>,
    #[serde(default)]
    pub update_mirror_url: Option<String>,
    #[serde(default)]
    pub last_seen_version: Option<String>,
    #[serde(default)]
    pub launch_at_login: Option<bool>,
    #[serde(default)]
    pub drawer_width: Option<f64>,
    #[serde(default)]
    pub drawer_height: Option<f64>,
    #[serde(default)]
    pub drawer_size_locked: Option<bool>,
    #[serde(default)]
    pub drawer_opacity: Option<i32>,
    #[serde(default)]
    pub drawer_restore_opacity_on_hover: Option<bool>,
    #[serde(default)]
    pub drawer_always_on_top: Option<bool>,
    #[serde(default)]
    pub drawer_edge_dock_enabled: Option<bool>,
    #[serde(default)]
    pub drawer_collapse_on_blur: Option<bool>,
    #[serde(default)]
    pub drawer_collapsed_width: Option<i32>,
    #[serde(default)]
    pub font_size_px: Option<i32>,
    #[serde(default)]
    pub list_density: Option<String>,
    #[serde(default)]
    pub default_sticky_opacity: Option<i32>,
    #[serde(default)]
    pub reminder_auto_dismiss_seconds: Option<i32>,
    #[serde(default)]
    pub reminder_pet_advance_minutes: Option<i32>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NotesChangedPayload {
    pub reason: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StickySleepPayload {
    pub label: String,
    pub sleeping: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StickyHoverPayload {
    pub label: String,
    pub hovered: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct NativeHoverPayload {
    pub inside: bool,
    pub local_y: Option<f64>,
    pub window_height: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DrawerFocusPayload {
    pub focused: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DockProximityPayload {
    pub side: String,
    pub strength: f64,
    pub snapped: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PetMicroEventDto {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub bubble_text: String,
    pub coin_reward: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PetToyStateDto {
    /// "laser" | "butterfly" | "bubbles" | "paper-plane" | "frisbee" | "ufo"
    pub kind: String,
    /// Logical coordinate inside the pet window stage [0, window_size].
    pub x: f64,
    pub y: f64,
    /// Logical velocity (px/s) so frontend can orient planes/butterflies.
    pub vx: f64,
    pub vy: f64,
    /// True when the toy is inside the stage and should be rendered.
    pub visible: bool,
    /// True when the user can click the toy (`butterfly`, `bubbles`).
    pub clickable: bool,
    /// Discrete animation frame index (0, 1, 2), stepped at ~10Hz ONLY while toy is active.
    pub phase: u8,
    /// Remaining item count (`1` for single toys, `1..=3` for bubbles).
    pub count: u8,
    /// True briefly (~650ms) on catch/pop celebration before disappearing.
    pub caught: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DesktopPetStateDto {
    pub x: f64,
    pub y: f64,
    /// Logical pixels per second, independent of display scale.
    #[serde(default)]
    pub move_speed: f64,
    pub facing: String,
    pub surface: String,
    pub pose: String,
    pub anim: String,
    pub chasing_cursor: bool,
    pub sleeping: bool,
    pub bubble_text: Option<String>,
    pub ball_active: bool,
    pub ball_x: f64,
    pub ball_y: f64,
    pub mood: String,
    pub affection: i64,
    pub bubble_kind: String,
    pub anchored_zmemo_type: Option<String>,
    #[serde(default = "default_pet_sprite_width")]
    pub sprite_width: f64,
    #[serde(default = "default_pet_window_size")]
    pub window_size: f64,
    #[serde(default)]
    pub drag_tilt_deg: f64,
    #[serde(default)]
    pub landing_impact: f64,
    #[serde(default = "default_typing_pace")]
    pub typing_pace: String,
    #[serde(default = "default_bowl_state")]
    pub bowl_state: String,
    #[serde(default = "default_companion_days")]
    pub companion_days: u32,
    #[serde(default = "default_pet_focus_mode")]
    pub focus_mode: String,
    #[serde(default)]
    pub pending_boxes: u32,
    #[serde(default)]
    pub pomodoro_active: bool,
    #[serde(default)]
    pub pomodoro_ends_at_ms: i64,
    #[serde(default)]
    pub pomodoro_note_id: Option<String>,
    #[serde(default)]
    pub pomodoro_note_title: Option<String>,
    #[serde(default)]
    pub active_props: Vec<String>,
    #[serde(default)]
    pub expedition_active: bool,
    #[serde(default)]
    pub hook_state: Option<String>,
    #[serde(default)]
    pub hook_summary: Option<String>,
    #[serde(default)]
    pub active_micro_event: Option<PetMicroEventDto>,
    #[serde(default)]
    pub active_toy: Option<PetToyStateDto>,
    #[serde(default)]
    pub scene_badge: Option<String>,
    #[serde(default)]
    pub skit_prop: Option<String>,
    /// Smart anti-overflow bubble placement relative to the pet (`"top" | "left" | "right" | "bottom"`).
    #[serde(default = "default_bubble_placement")]
    pub bubble_placement: String,
    /// Logical px clipped off the top of the square pet stage above the monitor's top work area (`>= 0`).
    #[serde(default)]
    pub visible_top_in_stage: f64,
    /// Temporary transparent logical wing width added to the left of the stage for side bubbles.
    #[serde(default)]
    pub bubble_wing_left: f64,
    /// Temporary transparent logical wing width added to the right of the stage for side bubbles.
    #[serde(default)]
    pub bubble_wing_right: f64,
    /// Temporary transparent logical wing height added below the stage for bottom fallback bubbles.
    #[serde(default)]
    pub bubble_wing_bottom: f64,
    /// True when the toy/ball is currently rendered by the independent zero-WebView native toy window.
    #[serde(default)]
    pub native_toy_active: bool,
    /// Independent desktop world X of the active toy/ball (logical pts on macOS; physical px on Windows).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub toy_world_x: Option<f64>,
    /// Independent desktop world Y of the active toy/ball (logical pts on macOS; physical px on Windows).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub toy_world_y: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PetCursorProximityPayload {
    pub near: bool,
    /// Normalized horizontal offset from pet body center in `[-1.0, 1.0]` (`< 0` left, `> 0` right).
    pub dx: f64,
    /// Normalized vertical offset from pet head/body center in `[-1.0, 1.0]` (`< 0` above, `> 0` below).
    pub dy: f64,
    /// Logical Euclidean distance in px from cursor to pet body silhouette (`0` when over body).
    pub dist: f64,
}

fn default_bubble_placement() -> String {
    "top".to_string()
}

fn default_pet_sprite_width() -> f64 {
    68.0
}

fn default_pet_window_size() -> f64 {
    180.0
}

fn default_typing_pace() -> String {
    "normal".to_string()
}

fn default_bowl_state() -> String {
    "none".to_string()
}

fn default_companion_days() -> u32 {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PetMenuLayoutDto {
    pub window_width: f64,
    pub window_height: f64,
    pub stage_offset_x: f64,
    pub stage_offset_y: f64,
    pub menu_left: f64,
    pub menu_top: f64,
    pub menu_width: f64,
    pub menu_max_height: f64,
    pub side: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PetSignalPayload {
    pub signal: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub count: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct InWindowPetTargetDto {
    pub label: String,
    pub kind: String,
    pub title: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct InWindowPetHostDto {
    pub host_label: String,
    pub host_kind: String,
    pub from_label: Option<String>,
    pub from_kind: Option<String>,
    pub reason: String,
    pub transfer_seq: u64,
    pub available_targets: Vec<InWindowPetTargetDto>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrayBadgeInfo {
    pub pinned_title: Option<String>,
    pub active_undone_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticsExportDto {
    pub file_path: String,
    pub entry_count: usize,
    pub has_crash_log: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FileExportDto {
    pub file_path: String,
    pub file_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCheckResultDto {
    pub current_version: String,
    pub available: bool,
    pub version: Option<String>,
    pub date: Option<String>,
    pub body: Option<String>,
    pub error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct UpdateProgressPayload {
    pub phase: String,
    pub downloaded: u64,
    pub total: Option<u64>,
    pub percent: Option<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ReminderCardItemDto {
    pub id: String,
    pub title: String,
    pub remind_at: i64,
    pub group_color: Option<String>,
    pub group_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ReminderCardStateDto {
    pub items: Vec<ReminderCardItemDto>,
    pub revision: u64,
}

// ============================================================
// Local Custom Pet Sprite Packs (Wave 3 #7)
// ============================================================

pub const EVENT_PET_PACKS_CHANGED: &str = "zmemo://pet-packs-changed";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PetPackStateSpecDto {
    pub src: String,
    pub cols: u16,
    pub rows: u16,
    pub frame_count: u16,
    pub fps: f32,
    #[serde(rename = "loop")]
    pub loop_anim: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CustomPetPackDto {
    pub id: String,
    pub pet_id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub schema_version: u32,
    pub preview_src: String,
    pub preview_url: String,
    pub default_width: u16,
    pub habit_profile: String,
    pub ground_y: f32,
    pub facing: String,
    pub smooth_transition: bool,
    pub walk_speed_ref: f32,
    pub idle_micro_actions: bool,
    pub updated_at_ms: i64,
    pub total_bytes: u64,
    pub file_count: usize,
    pub animated: bool,
    pub states: BTreeMap<String, PetPackStateSpecDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ImportPetPackFileInput {
    pub rel_path: String,
    pub data_base64: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ImportPetPackInput {
    #[serde(default)]
    pub pack_id_hint: Option<String>,
    pub files: Vec<ImportPetPackFileInput>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CustomPetPacksListDto {
    pub packs_dir: String,
    pub packs: Vec<CustomPetPackDto>,
    #[serde(default)]
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DeleteCustomPetPackResultDto {
    pub deleted: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fallback_pet_id: Option<String>,
}
