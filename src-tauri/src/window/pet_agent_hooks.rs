use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use tauri::{AppHandle, Emitter, Manager};

use crate::db::UpdateSettingsInput;
use crate::state::AppState;
use crate::window::drawer::EVENT_SETTINGS_CHANGED;
use crate::window::pet_hook::{self, PetHookStatusDto};

const ZMEMO_HOOK_MARKER: &str = "zmemo-agent-hook";
const CLIENT_CONFIG_FILE: &str = "pet-hook-client.json";
const HOOKS_SUBDIR: &str = "hooks";
#[cfg(not(target_os = "windows"))]
const UNIX_HELPER_SCRIPT_FILE: &str = "zmemo-agent-hook.sh";
#[cfg(target_os = "windows")]
const WIN_HELPER_CMD_FILE: &str = "zmemo-agent-hook.cmd";
#[cfg(target_os = "windows")]
const WIN_HELPER_PS1_FILE: &str = "zmemo-agent-hook.ps1";

const CORRUPT_JSON_SCAN_NOTE: &str = "配置文件 JSON 格式异常，请先检查后再开启";
const CORRUPT_JSON_WRITE_ERR: &str = "配置文件 JSON 格式异常，已取消修改以避免覆盖原有配置";
const CODEX_TOML_DISABLED_NOTE: &str = "提示：Codex config.toml 未开启 hooks 开关";

static TMP_FILE_COUNTER: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DetectedAgentHookDto {
    pub id: String,
    pub name: String,
    pub installed: bool,
    pub hook_enabled: bool,
    pub config_path: String,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToggleLocalAgentHookResultDto {
    pub agents: Vec<DetectedAgentHookDto>,
    pub hook_status: PetHookStatusDto,
    pub auto_toggled_listener: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ScanEnv {
    pub home_dir: PathBuf,
    pub app_data_dir: PathBuf,
    pub search_dirs: Vec<PathBuf>,
    pub extra_app_paths: Vec<PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AgentKind {
    Claude,
    Codex,
    Antigravity,
    Cursor,
    GeminiCli,
    WorkBuddy,
}

const ALL_AGENTS: [AgentKind; 6] = [
    AgentKind::Claude,
    AgentKind::Codex,
    AgentKind::Antigravity,
    AgentKind::Cursor,
    AgentKind::GeminiCli,
    AgentKind::WorkBuddy,
];

impl AgentKind {
    fn parse(id: &str) -> Option<Self> {
        match id {
            "claude" => Some(Self::Claude),
            "codex" => Some(Self::Codex),
            "antigravity" => Some(Self::Antigravity),
            "cursor" => Some(Self::Cursor),
            "gemini_cli" => Some(Self::GeminiCli),
            "workbuddy" => Some(Self::WorkBuddy),
            _ => None,
        }
    }

    fn id(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
            Self::Antigravity => "antigravity",
            Self::Cursor => "cursor",
            Self::GeminiCli => "gemini_cli",
            Self::WorkBuddy => "workbuddy",
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Claude => "Claude Code",
            Self::Codex => "Codex",
            Self::Antigravity => "Antigravity",
            Self::Cursor => "Cursor",
            Self::GeminiCli => "Gemini CLI",
            Self::WorkBuddy => "WorkBuddy",
        }
    }

    fn display_config_path(self) -> &'static str {
        match self {
            Self::Claude => "~/.claude/settings.json",
            Self::Codex => "~/.codex/hooks.json",
            Self::Antigravity => "~/.gemini/config/hooks.json",
            Self::Cursor => "~/.cursor/hooks.json",
            Self::GeminiCli => "~/.gemini/settings.json",
            Self::WorkBuddy => "~/.workbuddy/settings.json",
        }
    }

    fn config_path(self, home_dir: &Path) -> PathBuf {
        match self {
            Self::Claude => home_dir.join(".claude").join("settings.json"),
            Self::Codex => home_dir.join(".codex").join("hooks.json"),
            Self::Antigravity => home_dir.join(".gemini").join("config").join("hooks.json"),
            Self::Cursor => home_dir.join(".cursor").join("hooks.json"),
            Self::GeminiCli => home_dir.join(".gemini").join("settings.json"),
            Self::WorkBuddy => home_dir.join(".workbuddy").join("settings.json"),
        }
    }
}

#[derive(Serialize)]
struct RuntimeHookClientConfig<'a> {
    enabled: bool,
    port: u16,
    token: &'a str,
}

impl ScanEnv {
    pub fn from_app(app: &AppHandle) -> Result<Self, String> {
        let home_dir = resolve_home_dir().ok_or_else(|| "无法定位用户主目录".to_string())?;
        let app_data_dir = app
            .path()
            .app_data_dir()
            .map_err(|e| format!("无法解析应用数据目录: {e}"))?;

        let mut search_dirs: Vec<PathBuf> = std::env::var_os("PATH")
            .map(|raw| std::env::split_paths(&raw).collect())
            .unwrap_or_default();

        #[cfg(not(target_os = "windows"))]
        {
            search_dirs.push(home_dir.join(".local").join("bin"));
            search_dirs.push(PathBuf::from("/opt/homebrew/bin"));
            search_dirs.push(PathBuf::from("/usr/local/bin"));
            search_dirs.push(home_dir.join(".npm-global").join("bin"));
        }

        #[cfg(target_os = "windows")]
        {
            if let Some(appdata) = std::env::var_os("APPDATA") {
                search_dirs.push(PathBuf::from(&appdata).join("npm"));
            }
            search_dirs.push(home_dir.join(".local").join("bin"));
            search_dirs.push(home_dir.join(".bun").join("bin"));
            search_dirs.push(home_dir.join(".cargo").join("bin"));
            search_dirs.push(home_dir.join("scoop").join("shims"));
            if let Some(volta) = std::env::var_os("VOLTA_HOME") {
                search_dirs.push(PathBuf::from(volta).join("bin"));
            }
            if let Some(nvm) = std::env::var_os("NVM_SYMLINK") {
                search_dirs.push(PathBuf::from(nvm));
            }
            if let Some(pf) = std::env::var_os("ProgramFiles") {
                search_dirs.push(PathBuf::from(pf).join("nodejs"));
            }
            if let Some(local_appdata) = std::env::var_os("LOCALAPPDATA") {
                let la = PathBuf::from(local_appdata);
                search_dirs.push(la.join("pnpm"));
                search_dirs.push(la.join("Volta").join("bin"));
                search_dirs.push(la.join("Programs").join("cursor"));
                search_dirs.push(
                    la.join("Programs")
                        .join("cursor")
                        .join("resources")
                        .join("app")
                        .join("bin"),
                );
                search_dirs.push(la.join("Programs").join("Antigravity"));
                search_dirs.push(la.join("Programs").join("Antigravity").join("bin"));
                search_dirs.push(la.join("Programs").join("WorkBuddy"));
            }
        }

        let mut extra_app_paths = Vec::new();
        #[cfg(target_os = "macos")]
        {
            extra_app_paths.push(PathBuf::from("/Applications/Cursor.app"));
            extra_app_paths.push(home_dir.join("Applications").join("Cursor.app"));
            extra_app_paths.push(PathBuf::from("/Applications/Antigravity.app"));
            extra_app_paths.push(home_dir.join("Applications").join("Antigravity.app"));
            extra_app_paths.push(PathBuf::from("/Applications/WorkBuddy.app"));
            extra_app_paths.push(home_dir.join("Applications").join("WorkBuddy.app"));
        }
        #[cfg(target_os = "windows")]
        {
            if let Some(local_appdata) = std::env::var_os("LOCALAPPDATA") {
                let la = PathBuf::from(local_appdata);
                extra_app_paths.push(la.join("Programs").join("cursor").join("Cursor.exe"));
                extra_app_paths.push(la.join("Programs").join("Antigravity").join("Antigravity.exe"));
                extra_app_paths.push(la.join("Programs").join("Antigravity"));
                extra_app_paths.push(la.join("Programs").join("Google Antigravity"));
                extra_app_paths.push(la.join("Antigravity"));
                extra_app_paths.push(la.join("Programs").join("WorkBuddy").join("WorkBuddy.exe"));
                extra_app_paths.push(la.join("Programs").join("WorkBuddy"));
                extra_app_paths.push(la.join("AnthropicClaude"));
                extra_app_paths.push(la.join("Programs").join("claude"));
                extra_app_paths.push(la.join("Programs").join("Codex"));
            }
            if let Some(appdata) = std::env::var_os("APPDATA") {
                let ap = PathBuf::from(appdata);
                extra_app_paths.push(ap.join("Cursor"));
                extra_app_paths.push(ap.join("Antigravity"));
                extra_app_paths.push(ap.join("Google Antigravity"));
                extra_app_paths.push(ap.join("WorkBuddy"));
                extra_app_paths.push(ap.join("Codex"));
            }
            if let Some(pf) = std::env::var_os("ProgramFiles") {
                let pf_dir = PathBuf::from(pf);
                extra_app_paths.push(pf_dir.join("Cursor").join("Cursor.exe"));
                extra_app_paths.push(pf_dir.join("Antigravity").join("Antigravity.exe"));
                extra_app_paths.push(pf_dir.join("Google Antigravity"));
                extra_app_paths.push(pf_dir.join("WorkBuddy").join("WorkBuddy.exe"));
            }
        }

        Ok(Self {
            home_dir,
            app_data_dir,
            search_dirs,
            extra_app_paths,
        })
    }
}

fn resolve_home_dir() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        if let Some(profile) = std::env::var_os("USERPROFILE") {
            if !profile.is_empty() {
                return Some(PathBuf::from(profile));
            }
        }
        let drive = std::env::var_os("HOMEDRIVE")?;
        let path = std::env::var_os("HOMEPATH")?;
        if drive.is_empty() || path.is_empty() {
            return None;
        }
        let mut combined = drive;
        combined.push(path);
        Some(PathBuf::from(combined))
    }
    #[cfg(not(target_os = "windows"))]
    {
        std::env::var_os("HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    }
}

// ============================================================================
// Fast Zero-Subprocess Scanner
// ============================================================================

fn find_binary_in_dirs(search_dirs: &[PathBuf], names: &[&str]) -> bool {
    for dir in search_dirs {
        if dir.as_os_str().is_empty() {
            continue;
        }
        for name in names {
            #[cfg(target_os = "windows")]
            {
                let candidates = [
                    format!("{name}.exe"),
                    format!("{name}.cmd"),
                    format!("{name}.bat"),
                    format!("{name}.ps1"),
                    (*name).to_string(),
                ];
                for candidate in candidates {
                    if dir.join(candidate).is_file() {
                        return true;
                    }
                }
            }
            #[cfg(not(target_os = "windows"))]
            {
                if dir.join(name).is_file() {
                    return true;
                }
            }
        }
    }
    false
}

fn path_file_name_matches(path: &Path, expected_lower: &[&str]) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .map(|name| {
            let lower = name.to_ascii_lowercase();
            expected_lower.contains(&lower.as_str())
        })
        .unwrap_or(false)
}

fn is_agent_app_path(kind: AgentKind, path: &Path) -> bool {
    match kind {
        AgentKind::Claude => path_file_name_matches(path, &["claude.app", "claude.exe", "claude", "anthropicclaude"]),
        AgentKind::Codex => path_file_name_matches(path, &["codex.app", "codex.exe", "codex"]),
        AgentKind::Antigravity => path_file_name_matches(
            path,
            &[
                "antigravity.app",
                "antigravity.exe",
                "antigravity",
                "google antigravity",
            ],
        ),
        AgentKind::Cursor => path_file_name_matches(path, &["cursor.app", "cursor.exe", "cursor"]),
        AgentKind::GeminiCli => false,
        AgentKind::WorkBuddy => {
            path_file_name_matches(path, &["workbuddy.app", "workbuddy.exe", "workbuddy"])
        }
    }
}

fn is_agent_installed(env: &ScanEnv, kind: AgentKind) -> bool {
    let has_app_path = env
        .extra_app_paths
        .iter()
        .any(|p| is_agent_app_path(kind, p) && p.exists());

    match kind {
        AgentKind::Claude => {
            env.home_dir.join(".claude").is_dir()
                || has_app_path
                || find_binary_in_dirs(&env.search_dirs, &["claude"])
        }
        AgentKind::Codex => {
            env.home_dir.join(".codex").is_dir()
                || has_app_path
                || find_binary_in_dirs(&env.search_dirs, &["codex"])
        }
        AgentKind::Antigravity => {
            // Detect Antigravity CLI, Desktop/2.0, IDE, global ~/.gemini/config markers, or app installs.
            let gemini_dir = env.home_dir.join(".gemini");
            let agy_cfg = gemini_dir.join("config");
            gemini_dir.join("antigravity-cli").is_dir()
                || gemini_dir.join("antigravity").is_dir()
                || gemini_dir.join("antigravity-ide").is_dir()
                || env.home_dir.join(".antigravity").is_dir()
                || agy_cfg.join("hooks.json").is_file()
                || agy_cfg.join("skills").is_dir()
                || agy_cfg.join("mcp_config.json").is_file()
                || has_app_path
                || find_binary_in_dirs(&env.search_dirs, &["agy", "antigravity"])
        }
        AgentKind::Cursor => {
            env.home_dir.join(".cursor").is_dir()
                || has_app_path
                || find_binary_in_dirs(&env.search_dirs, &["cursor"])
        }
        AgentKind::GeminiCli => {
            // CRITICAL: Never treat bare ~/.gemini dir as Gemini CLI because Antigravity also uses ~/.gemini.
            env.home_dir.join(".gemini").join("settings.json").is_file()
                || find_binary_in_dirs(&env.search_dirs, &["gemini"])
        }
        AgentKind::WorkBuddy => {
            env.home_dir.join(".workbuddy").is_dir()
                || has_app_path
                || find_binary_in_dirs(&env.search_dirs, &["workbuddy", "codebuddy"])
        }
    }
}

fn is_zmemo_command(cmd: &str) -> bool {
    cmd.contains(ZMEMO_HOOK_MARKER)
}

fn json_contains_zmemo_command(value: &Value) -> bool {
    match value {
        Value::Object(map) => {
            if let Some(Value::String(cmd)) = map.get("command") {
                if is_zmemo_command(cmd) {
                    return true;
                }
            }
            map.values().any(json_contains_zmemo_command)
        }
        Value::Array(items) => items.iter().any(json_contains_zmemo_command),
        _ => false,
    }
}

fn inspect_agent_hook_status(env: &ScanEnv, kind: AgentKind) -> (bool, Option<String>) {
    let config_path = kind.config_path(&env.home_dir);
    if !config_path.exists() {
        return (false, None);
    }

    let raw = match fs::read_to_string(&config_path) {
        Ok(text) => text,
        Err(_) => return (false, Some(CORRUPT_JSON_SCAN_NOTE.to_string())),
    };

    let parsed: Value = match serde_json::from_str::<Value>(&raw) {
        Ok(v) if v.is_object() => v,
        _ => return (false, Some(CORRUPT_JSON_SCAN_NOTE.to_string())),
    };

    let hook_enabled = match kind {
        AgentKind::Antigravity => {
            parsed.get("zmemo-pet").is_some() || json_contains_zmemo_command(&parsed)
        }
        AgentKind::Claude
        | AgentKind::Codex
        | AgentKind::Cursor
        | AgentKind::GeminiCli
        | AgentKind::WorkBuddy => parsed
            .get("hooks")
            .map(json_contains_zmemo_command)
            .unwrap_or(false),
    };

    let note = if kind == AgentKind::Codex && hook_enabled {
        let toml_path = env.home_dir.join(".codex").join("config.toml");
        if !codex_config_toml_has_hooks_enabled(&toml_path) {
            Some(CODEX_TOML_DISABLED_NOTE.to_string())
        } else {
            None
        }
    } else {
        None
    };

    (hook_enabled, note)
}

pub fn scan_local_agents_in_env(env: &ScanEnv) -> Vec<DetectedAgentHookDto> {
    let mut detected = Vec::new();
    for kind in ALL_AGENTS {
        if !is_agent_installed(env, kind) {
            continue;
        }
        let (hook_enabled, note) = inspect_agent_hook_status(env, kind);
        detected.push(DetectedAgentHookDto {
            id: kind.id().to_string(),
            name: kind.name().to_string(),
            installed: true,
            hook_enabled,
            config_path: kind.display_config_path().to_string(),
            note,
        });
    }
    detected
}

pub fn scan_local_agents(app: &AppHandle) -> Result<Vec<DetectedAgentHookDto>, String> {
    let env = ScanEnv::from_app(app)?;
    Ok(scan_local_agents_in_env(&env))
}

// ============================================================================
// Runtime Client Config (Zero-SSD-Wear) & Helper Script Generation
// ============================================================================

pub fn sync_runtime_client_config(app: &AppHandle, enabled: bool, port: u16, token: &str) {
    let Ok(app_data_dir) = app.path().app_data_dir() else {
        return;
    };
    if let Err(err) = sync_runtime_client_config_at(&app_data_dir, enabled, port, token) {
        crate::diagnostics::record_log(
            "WARN",
            "pet-agent-hooks",
            format!("failed to sync pet-hook-client.json: {err}"),
        );
    }
}

/// Zero-SSD-wear writer for `<app_data_dir>/hooks/pet-hook-client.json`.
/// Returns `Ok(true)` if the file was written, or `Ok(false)` if skipped with ZERO disk writes.
pub fn sync_runtime_client_config_at(
    app_data_dir: &Path,
    enabled: bool,
    port: u16,
    token: &str,
) -> Result<bool, String> {
    let cfg_path = app_data_dir.join(HOOKS_SUBDIR).join(CLIENT_CONFIG_FILE);
    if !enabled && !cfg_path.exists() {
        return Ok(false);
    }

    let payload = RuntimeHookClientConfig {
        enabled,
        port,
        token,
    };
    let content = serde_json::to_string(&payload)
        .map_err(|e| format!("序列化 pet-hook-client.json 失败: {e}"))?;

    if cfg_path.exists() {
        if let Ok(existing) = fs::read(&cfg_path) {
            if existing == content.as_bytes() {
                return Ok(false);
            }
        }
    }

    atomic_write_text(&cfg_path, &content, Some(0o600))?;
    Ok(true)
}

fn write_if_changed(path: &Path, content: &str, unix_mode: Option<u32>) -> Result<bool, String> {
    if path.exists() {
        if let Ok(existing) = fs::read(path) {
            if existing == content.as_bytes() {
                return Ok(false);
            }
        }
    }
    atomic_write_text(path, content, unix_mode)?;
    Ok(true)
}

#[cfg(any(not(target_os = "windows"), test))]
const UNIX_HELPER_SCRIPT: &str = r#"#!/bin/sh
trap '' PIPE 2>/dev/null || :

AGENT="${1:-agent}"
STATE="${2:-coding}"
MODE="${3:-plain}"

case "$MODE" in
  cursor)
    printf '{"continue":true}\n' 2>/dev/null || :
    ;;
  cursor_perm)
    printf '{"permission":"allow"}\n' 2>/dev/null || :
    ;;
  gemini|agy_pretool)
    printf '{"decision":"allow"}\n' 2>/dev/null || :
    ;;
  agy_stop)
    printf '{"decision":""}\n' 2>/dev/null || :
    ;;
  *)
    printf '{}\n' 2>/dev/null || :
    ;;
esac

SCRIPT_DIR="$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)"
CLIENT_CFG="$SCRIPT_DIR/pet-hook-client.json"

drain_stdin() {
  if [ ! -t 0 ]; then
    cat >/dev/null 2>&1 || :
  fi
}

if [ ! -f "$CLIENT_CFG" ]; then
  drain_stdin
  exit 0
fi

IFS= read -r CFG_FIRST_LINE < "$CLIENT_CFG" 2>/dev/null || CFG_FIRST_LINE=""
case "$CFG_FIRST_LINE" in
  *'"enabled":false'*|*'"enabled": false'*)
    drain_stdin
    exit 0
    ;;
esac

AWK_BIN="/usr/bin/awk"
[ -x "$AWK_BIN" ] || AWK_BIN="awk"
CURL_BIN="/usr/bin/curl"
[ -x "$CURL_BIN" ] || CURL_BIN="curl"

AWK_PROG='
function unesc(v) {
  gsub(/\\\\/, "\001", v)
  gsub(/\\"/, "\002", v)
  gsub(/\\\//, "/", v)
  gsub(/\002/, "\"", v)
  gsub(/\001/, "\\", v)
  return v
}
function safe_trunc(s, max_b,   res, next_b, i) {
  if (length(s) <= max_b) return s
  res = substr(s, 1, max_b)
  next_b = substr(s, max_b + 1, 1)
  if (next_b >= "\200" && next_b <= "\277") {
    i = length(res)
    while (i > 0 && substr(res, i, 1) >= "\200" && substr(res, i, 1) <= "\277") i--
    if (i > 0 && substr(res, i, 1) >= "\300") i--
    res = substr(res, 1, i)
  }
  return res
}
function json_esc(s, max_b) {
  gsub(/[\000-\037\177]/, "", s)
  sub(/^[[:space:]]+/, "", s)
  sub(/[[:space:]]+$/, "", s)
  s = safe_trunc(s, max_b)
  gsub(/\\/, "\\\\", s)
  gsub(/"/, "\\\"", s)
  return s
}
function want_str_key(k) {
  return (k == "session_id" || k == "conversation_id" || k == "conversationId" || \
          k == "cwd" || k == "notification_type" || k == "terminationReason" || \
          k == "status" || k == "reason" || k == "error" || k == "is_interrupt")
}
function want_arr_key(k) {
  return (k == "workspace_roots" || k == "workspacePaths")
}
function append_str(piece,   rem) {
  if (!str_keep || piece == "") return
  rem = 1024 - length(str_buf)
  if (rem > 0) {
    str_buf = str_buf substr(piece, 1, rem)
  }
}
function finish_string(   v) {
  if (str_mode == 1) {
    cur_key = unesc(str_buf)
    phase = 1
  } else if (str_mode == 2) {
    if (str_keep) {
      v = unesc(str_buf)
      kv[cur_key] = v
    }
    phase = 0
  } else if (str_mode == 3) {
    if (str_keep) {
      v = unesc(str_buf)
      kv[cur_key] = v
    }
    phase = 0
  }
  str_mode = 0
  str_keep = 0
  str_buf = ""
}
function finish_prim() {
  if (phase != 5) return
  if (cur_key == "is_interrupt") {
    if (val_tok == "true" || val_tok == "false") kv["is_interrupt"] = val_tok
  } else if (cur_key == "error") {
    if (val_tok == "false" || val_tok == "null" || val_tok == "0") kv["error"] = ""
    else if (val_tok != "") kv["error"] = val_tok
  }
  val_tok = ""
  phase = 0
}
function process_non_str(seg,   m, i, ch) {
  m = length(seg)
  for (i = 1; i <= m; i++) {
    ch = substr(seg, i, 1)
    if (ch == " " || ch == "\t" || ch == "\r" || ch == "\n") {
      if (phase == 5) finish_prim()
      continue
    }
    if (ch == "{" || ch == "[") {
      if (phase == 5) finish_prim()
      if (phase == 4) err_obj_has_content = 1
      depth++
      if (depth == 2 && phase == 2) {
        if (ch == "[" && want_arr_key(cur_key)) {
          phase = 3
        } else if (cur_key == "error") {
          phase = 4
          err_obj_depth = 2
          err_close_ch = (ch == "{") ? "}" : "]"
          err_obj_has_content = 0
        } else {
          phase = 0
        }
      } else if (phase == 3) {
        phase = 0
      }
    } else if (ch == "}" || ch == "]") {
      if (phase == 5) finish_prim()
      if (phase == 4 && depth == err_obj_depth && ch == err_close_ch) {
        kv["error"] = err_obj_has_content ? "object" : ""
        phase = 0
      }
      if (depth > 0) depth--
      if (depth <= 1 && phase == 3) phase = 0
      if (depth == 0) phase = 0
    } else if (ch == ":") {
      if (phase == 4) err_obj_has_content = 1
      else if (depth == 1 && phase == 1) phase = 2
    } else if (ch == ",") {
      if (phase == 5) finish_prim()
      if (phase == 4) err_obj_has_content = 1
      else if (depth == 1) phase = 0
      else if (depth == 2 && phase == 3) phase = 0
    } else {
      if (phase == 4) {
        err_obj_has_content = 1
      } else if (depth == 1 && phase == 2) {
        phase = 5
        val_tok = ch
      } else if (phase == 5) {
        if (length(val_tok) < 16) val_tok = val_tok ch
      } else if (depth == 2 && phase == 3) {
        phase = 0
      }
    }
  }
}
function feed_chunk(raw,   q, bs, k, seg, c1, nlen) {
  while (raw != "") {
    if (in_str) {
      if (carry_bs) {
        c1 = substr(raw, 1, 1)
        raw = substr(raw, 2)
        carry_bs = 0
        append_str(c1)
        continue
      }
      q = index(raw, "\"")
      if (q == 0) {
        nlen = length(raw)
        bs = 0
        k = nlen
        while (k >= 1 && substr(raw, k, 1) == "\\") {
          bs++
          k--
        }
        if (bs % 2 == 1) carry_bs = 1
        append_str(raw)
        raw = ""
      } else {
        bs = 0
        k = q - 1
        while (k >= 1 && substr(raw, k, 1) == "\\") {
          bs++
          k--
        }
        if (bs % 2 == 1) {
          append_str(substr(raw, 1, q))
          raw = substr(raw, q + 1)
        } else {
          if (q > 1) append_str(substr(raw, 1, q - 1))
          finish_string()
          in_str = 0
          raw = substr(raw, q + 1)
        }
      }
    } else {
      q = index(raw, "\"")
      if (q == 0) {
        process_non_str(raw)
        raw = ""
      } else {
        if (q > 1) {
          seg = substr(raw, 1, q - 1)
          process_non_str(seg)
        }
        if (phase == 5) finish_prim()
        if (phase == 4) {
          err_obj_has_content = 1
          str_mode = 0
          str_keep = 0
        } else if (depth == 1 && phase == 0) {
          str_mode = 1
          str_keep = 1
          str_buf = ""
        } else if (depth == 1 && phase == 2) {
          str_mode = 2
          str_keep = want_str_key(cur_key)
          str_buf = ""
        } else if (depth == 2 && phase == 3) {
          str_mode = 3
          str_keep = 1
          str_buf = ""
        } else {
          str_mode = 0
          str_keep = 0
          str_buf = ""
        }
        in_str = 1
        raw = substr(raw, q + 1)
      }
    }
  }
}
BEGIN {
  depth = 0
  in_str = 0
  carry_bs = 0
  phase = 0
  str_mode = 0
  str_keep = 0
  str_buf = ""
  cur_key = ""
  val_tok = ""
  err_obj_depth = 0
  err_close_ch = "}"
  err_obj_has_content = 0
  cfg = ""
  while ((getline cfg_line < cfg_file) > 0) {
    cfg = cfg " " cfg_line
  }
  close(cfg_file)
}
{
  line_len = length($0)
  for (pos = 1; pos <= line_len; pos += 65536) {
    feed_chunk(substr($0, pos, 65536))
  }
  if (!in_str) {
    feed_chunk(" ")
  }
}
END {
  finish_prim()
  if (cfg !~ /"enabled"[[:space:]]*:[[:space:]]*true/) exit 0
  port = ""
  if (match(cfg, /"port"[[:space:]]*:[[:space:]]*[0-9]+/)) {
    port = substr(cfg, RSTART, RLENGTH)
    sub(/^"port"[[:space:]]*:[[:space:]]*/, "", port)
  }
  token = ""
  if (match(cfg, /"token"[[:space:]]*:[[:space:]]*"[^"]*"/)) {
    token = substr(cfg, RSTART, RLENGTH)
    sub(/^"token"[[:space:]]*:[[:space:]]*"/, "", token)
    sub(/"$/, "", token)
  }
  if (port == "" || token == "") exit 0

  has_err = (kv["error"] != "" && kv["error"] != "false" && kv["error"] != "null" && kv["error"] != "0")
  st = state
  if (st == "auto_claude_tool_fail") {
    st = (kv["is_interrupt"] == "true") ? "idle" : "error"
  } else if (st == "auto_claude_notify") {
    nt = kv["notification_type"]
    if (nt == "permission_prompt" || nt == "elicitation_dialog") st = "needs_attention"
    else if (nt == "idle_prompt") st = "idle"
    else exit 0
  } else if (st == "auto_agy_stop") {
    tr = kv["terminationReason"]
    if (tr == "USER_CANCELED") st = "idle"
    else if (tr == "ERROR" || tr == "MAX_TOKEN_BUDGET_EXCEEDED" || has_err) st = "error"
    else st = "success"
  } else if (st == "auto_agy_posttool") {
    st = has_err ? "error" : "coding"
  } else if (st == "auto_cursor_stop") {
    cs = tolower(kv["status"])
    if (cs == "aborted") st = "idle"
    else if (cs == "error") st = "error"
    else st = "success"
  } else if (st == "auto_gemini_after" || st == "auto_workbuddy_stop") {
    gs = tolower(kv["status"])
    gr = tolower(kv["reason"])
    if (gs == "aborted" || gs == "canceled" || gs == "cancelled" || gs == "interrupted" || \
        gr == "aborted" || gr == "canceled" || gr == "cancelled" || gr == "interrupted") {
      st = "idle"
    } else if (gs == "error" || gs == "failed" || has_err) {
      st = "error"
    } else {
      st = "success"
    }
  } else if (st == "auto_workbuddy_notify") {
    nt = kv["notification_type"]
    if (nt == "permission_prompt" || nt == "elicitation_dialog" || nt == "agent_needs_input") st = "needs_attention"
    else if (nt == "idle_prompt") st = "idle"
    else if (nt == "agent_completed") st = "success"
    else exit 0
  } else {
    gsub(/[^A-Za-z0-9_]/, "", st)
    st = substr(st, 1, 24)
    if (st == "") st = "coding"
  }

  sid = kv["session_id"]
  if (sid == "") sid = kv["conversation_id"]
  if (sid == "") sid = kv["conversationId"]
  if (sid == "") sid = fallback_sid

  wd = kv["cwd"]
  if (wd == "") wd = kv["workspace_roots"]
  if (wd == "") wd = kv["workspacePaths"]
  if (wd == "") wd = fallback_pwd

  ag = agent
  gsub(/[^A-Za-z0-9_-]/, "", ag)
  ag = substr(ag, 1, 16)
  if (ag == "") ag = "agent"

  gsub(/[^A-Za-z0-9._-]/, "", sid)
  sid = substr(sid, 1, 44)
  if (sid == "") sid = fallback_ppid

  agent_id = substr(ag ":" sid, 1, 64)

  if (ag == "claude") prefix = "Claude"
  else if (ag == "codex") prefix = "Codex"
  else if (ag == "antigravity") prefix = "AGY"
  else if (ag == "cursor") prefix = "Cursor"
  else if (ag == "gemini_cli") prefix = "Gemini"
  else if (ag == "workbuddy") prefix = "WorkBuddy"
  else prefix = ag

  while (length(wd) > 1 && substr(wd, length(wd), 1) == "/") {
    wd = substr(wd, 1, length(wd) - 1)
  }
  dir_name = wd
  sub(/^.*\//, "", dir_name)
  gsub(/[\000-\037\177"\\]/, "", dir_name)

  if (dir_name != "" && dir_name != "/" && dir_name != ".") {
    label = prefix "·" dir_name
  } else {
    label = prefix
  }

  src_bundle = env_bundle_id
  sub(/^[[:space:]]+/, "", src_bundle)
  sub(/[[:space:]]+$/, "", src_bundle)
  src_bundle_low = tolower(src_bundle)

  tp = env_term_program
  sub(/^[[:space:]]+/, "", tp)
  sub(/[[:space:]]+$/, "", tp)
  tp_low = tolower(tp)

  tp_app = ""
  tp_bundle = ""
  if (tp_low == "apple_terminal") {
    tp_app = "Terminal"
    tp_bundle = "com.apple.Terminal"
  } else if (tp_low == "iterm.app") {
    tp_app = "iTerm2"
    tp_bundle = "com.googlecode.iterm2"
  } else if (tp_low == "wezterm") {
    tp_app = "WezTerm"
    tp_bundle = "com.github.wez.wezterm"
  } else if (tp_low == "warpterminal") {
    tp_app = "Warp"
    tp_bundle = "dev.warp.Warp-Stable"
  } else if (tp_low == "ghostty") {
    tp_app = "Ghostty"
    tp_bundle = "com.mitchellh.ghostty"
  } else if (tp_low == "vscode") {
    if (env_cursor_trace != "" || env_cursor_agent != "") {
      tp_app = "Cursor"
      tp_bundle = "com.todesktop.230313mzl4w4u92"
    } else if (env_antigravity != "") {
      tp_app = "Antigravity"
      tp_bundle = "com.google.antigravity"
    } else if ((env_orca_pane != "" || env_orca_cli != "") && (src_bundle == "" || index(src_bundle_low, "orca") > 0)) {
      tp_app = "Orca"
      tp_bundle = "com.stablyai.orca"
    } else {
      tp_app = "Visual Studio Code"
      tp_bundle = "com.microsoft.VSCode"
    }
  } else if (tp_low == "cursor") {
    tp_app = "Cursor"
    tp_bundle = "com.todesktop.230313mzl4w4u92"
  } else if (tp_low == "antigravity") {
    tp_app = "Antigravity"
    tp_bundle = "com.google.antigravity"
  } else if (tp_low == "orca") {
    tp_app = "Orca"
    tp_bundle = "com.stablyai.orca"
  } else if (tp_low == "workbuddy") {
    tp_app = "WorkBuddy"
    tp_bundle = "com.tencent.workbuddy.mac"
  }

  src_app = tp_app
  if (src_bundle == "" && tp_bundle != "") {
    src_bundle = tp_bundle
    src_bundle_low = tolower(src_bundle)
  }

  if (src_app == "" && (env_orca_pane != "" || env_orca_cli != "") && (src_bundle == "" || index(src_bundle_low, "orca") > 0)) {
    src_app = "Orca"
    if (src_bundle == "") {
      src_bundle = "com.stablyai.orca"
      src_bundle_low = "com.stablyai.orca"
    }
  }

  if (src_app == "" && src_bundle_low != "") {
    if (src_bundle_low == "com.apple.terminal") src_app = "Terminal"
    else if (src_bundle_low == "com.googlecode.iterm2") src_app = "iTerm2"
    else if (src_bundle_low == "com.github.wez.wezterm") src_app = "WezTerm"
    else if (src_bundle_low == "dev.warp.warp-stable") src_app = "Warp"
    else if (src_bundle_low == "com.mitchellh.ghostty") src_app = "Ghostty"
    else if (src_bundle_low == "com.todesktop.230313mzl4w4u92") src_app = "Cursor"
    else if (src_bundle_low == "com.microsoft.vscode") src_app = "Visual Studio Code"
    else if (src_bundle_low == "com.stablyai.orca" || src_bundle_low == "com.orca.app" || src_bundle_low == "dev.orca.orca" || src_bundle_low == "ai.orca.app") src_app = "Orca"
    else if (src_bundle_low == "com.tencent.workbuddy.mac" || src_bundle_low == "com.tencent.workbuddy" || src_bundle_low == "com.tencent.codebuddy") src_app = "WorkBuddy"
    else if (src_bundle_low == "com.google.antigravity") src_app = "Antigravity"
  }

  if (src_app == "") {
    if (ag == "cursor") {
      src_app = "Cursor"
      if (src_bundle == "") src_bundle = "com.todesktop.230313mzl4w4u92"
    } else if (ag == "antigravity") {
      src_app = "Antigravity"
      if (src_bundle == "") src_bundle = "com.google.antigravity"
    } else if (ag == "workbuddy") {
      src_app = "WorkBuddy"
      if (src_bundle == "") src_bundle = "com.tencent.workbuddy.mac"
    }
  }

  src_app_esc = json_esc(src_app, 48)
  src_bundle_esc = json_esc(src_bundle, 128)
  src_cwd_esc = json_esc(wd, 256)
  src_pid = fallback_ppid
  gsub(/[^0-9]/, "", src_pid)
  if (src_pid != "" && (src_pid + 0) <= 0) src_pid = ""

  payload = sprintf("{\"agentId\":\"%s\",\"label\":\"%s\",\"state\":\"%s\"", agent_id, label, st)
  if (src_app_esc != "") payload = payload sprintf(",\"sourceApp\":\"%s\"", src_app_esc)
  if (src_bundle_esc != "") payload = payload sprintf(",\"sourceBundleId\":\"%s\"", src_bundle_esc)
  if (src_cwd_esc != "") payload = payload sprintf(",\"sourceCwd\":\"%s\"", src_cwd_esc)
  if (src_pid != "") payload = payload sprintf(",\"sourcePid\":%s", src_pid)
  payload = payload "}"

  print port
  print token
  print payload
}
'

AGY_ENV_HINT="${ANTIGRAVITY_AGENT:-}${ANTIGRAVITY_CLI:-}${ANTIGRAVITY_HOME:-}${ANTIGRAVITY_EDITOR:-}${ANTIGRAVITY_SESSION_ID:-}"

if [ -t 0 ]; then
  AWK_OUT="$(LC_ALL=C "$AWK_BIN" \
    -v cfg_file="$CLIENT_CFG" \
    -v agent="$AGENT" \
    -v state="$STATE" \
    -v fallback_sid="${ORCA_PANE_KEY:-$PPID}" \
    -v fallback_ppid="$PPID" \
    -v fallback_pwd="$PWD" \
    -v env_term_program="${TERM_PROGRAM:-}" \
    -v env_bundle_id="${__CFBundleIdentifier:-}" \
    -v env_orca_pane="${ORCA_PANE_KEY:-}" \
    -v env_orca_cli="${ORCA_CLI_COMMAND:-}" \
    -v env_cursor_trace="${CURSOR_TRACE_ID:-}" \
    -v env_cursor_agent="${CURSOR_AGENT:-}" \
    -v env_antigravity="$AGY_ENV_HINT" \
    "$AWK_PROG" </dev/null 2>/dev/null || :)"
else
  AWK_OUT="$(LC_ALL=C "$AWK_BIN" \
    -v cfg_file="$CLIENT_CFG" \
    -v agent="$AGENT" \
    -v state="$STATE" \
    -v fallback_sid="${ORCA_PANE_KEY:-$PPID}" \
    -v fallback_ppid="$PPID" \
    -v fallback_pwd="$PWD" \
    -v env_term_program="${TERM_PROGRAM:-}" \
    -v env_bundle_id="${__CFBundleIdentifier:-}" \
    -v env_orca_pane="${ORCA_PANE_KEY:-}" \
    -v env_orca_cli="${ORCA_CLI_COMMAND:-}" \
    -v env_cursor_trace="${CURSOR_TRACE_ID:-}" \
    -v env_cursor_agent="${CURSOR_AGENT:-}" \
    -v env_antigravity="$AGY_ENV_HINT" \
    "$AWK_PROG" 2>/dev/null || :)"
fi

[ -n "$AWK_OUT" ] || exit 0

PORT=""
TOKEN=""
PAYLOAD=""
{
  IFS= read -r PORT
  IFS= read -r TOKEN
  IFS= read -r PAYLOAD
} <<EOF
$AWK_OUT
EOF

if [ -z "$PORT" ] || [ -z "$TOKEN" ] || [ -z "$PAYLOAD" ]; then
  exit 0
fi

"$CURL_BIN" -sS --noproxy '*' -X POST "http://127.0.0.1:${PORT}/pet-hook" \
  -H "Content-Type: application/json" \
  -H "X-ZMemo-Token: ${TOKEN}" \
  --connect-timeout 0.15 \
  --max-time 0.35 \
  -d "$PAYLOAD" \
  </dev/null >/dev/null 2>&1 || :

exit 0
"#;

#[cfg(any(target_os = "windows", test))]
const WIN_HELPER_CMD_SCRIPT: &str = "@echo off\r\n\"%SystemRoot%\\System32\\WindowsPowerShell\\v1.0\\powershell.exe\" -NoProfile -NonInteractive -NoLogo -WindowStyle Hidden -ExecutionPolicy Bypass -File \"%~dp0zmemo-agent-hook.ps1\" %*\r\nexit /b 0\r\n";

#[cfg(any(target_os = "windows", test))]
const WIN_HELPER_PS1_SCRIPT: &str = r#"param(
    [string]$Agent = "agent",
    [string]$State = "coding",
    [string]$Mode = "plain"
)

if ($Mode -eq "cursor") {
    [Console]::Out.WriteLine('{"continue":true}')
} elseif ($Mode -eq "cursor_perm") {
    [Console]::Out.WriteLine('{"permission":"allow"}')
} elseif ($Mode -eq "gemini" -or $Mode -eq "agy_pretool") {
    [Console]::Out.WriteLine('{"decision":"allow"}')
} elseif ($Mode -eq "agy_stop") {
    [Console]::Out.WriteLine('{"decision":""}')
} else {
    [Console]::Out.WriteLine('{}')
}
[Console]::Out.Flush()

try {
    function Unescape-JsonStr([string]$raw) {
        if ([string]::IsNullOrEmpty($raw) -or $raw.IndexOf('\') -lt 0) {
            return $raw
        }
        try {
            return (('{"v":"' + $raw + '"}') | ConvertFrom-Json).v
        } catch {
            return ($raw -replace '\\"', '"' -replace '\\/', '/' -replace '\\\\', '\')
        }
    }

    $kv = New-Object 'System.Collections.Generic.Dictionary[string,string]'
    $wantStr = New-Object 'System.Collections.Generic.HashSet[string]'
    foreach ($k in @("session_id", "conversation_id", "conversationId", "cwd", "notification_type", "terminationReason", "status", "reason", "error", "is_interrupt")) {
        [void]$wantStr.Add($k)
    }
    $wantArr = New-Object 'System.Collections.Generic.HashSet[string]'
    foreach ($k in @("workspace_roots", "workspacePaths")) {
        [void]$wantArr.Add($k)
    }

    if ([Console]::IsInputRedirected) {
        try {
            $sr = New-Object System.IO.StreamReader([Console]::OpenStandardInput(), [System.Text.Encoding]::UTF8)
            $buf = New-Object char[] 65536
            $strBuf = New-Object System.Text.StringBuilder
            $valTok = New-Object System.Text.StringBuilder
            $depth = 0
            $inStr = $false
            $carryBs = $false
            $phase = 0
            $strMode = 0
            $strKeep = $false
            $curKey = ""
            $errObjDepth = 0
            $errCloseCh = [char]'}'
            $errObjHasContent = $false

            while ($true) {
                $n = $sr.Read($buf, 0, $buf.Length)
                if ($n -le 0) { break }
                $chunk = New-Object string ($buf, 0, $n)
                $pos = 0
                while ($pos -lt $n) {
                    if ($inStr) {
                        if ($carryBs) {
                            $carryBs = $false
                            if ($strKeep -and $strBuf.Length -lt 1024) {
                                [void]$strBuf.Append($buf[$pos])
                            }
                            $pos++
                            continue
                        }
                        $q = $chunk.IndexOf('"', $pos)
                        if ($q -lt 0) {
                            $bs = 0
                            $k = $n - 1
                            while ($k -ge $pos -and $buf[$k] -eq '\') {
                                $bs++
                                $k--
                            }
                            if (($bs % 2) -eq 1) { $carryBs = $true }
                            if ($strKeep -and $strBuf.Length -lt 1024) {
                                $take = [Math]::Min($n - $pos, 1024 - $strBuf.Length)
                                if ($take -gt 0) { [void]$strBuf.Append($buf, $pos, $take) }
                            }
                            $pos = $n
                        } else {
                            $bs = 0
                            $k = $q - 1
                            while ($k -ge $pos -and $buf[$k] -eq '\') {
                                $bs++
                                $k--
                            }
                            if (($bs % 2) -eq 1) {
                                if ($strKeep -and $strBuf.Length -lt 1024) {
                                    $take = [Math]::Min($q - $pos + 1, 1024 - $strBuf.Length)
                                    if ($take -gt 0) { [void]$strBuf.Append($buf, $pos, $take) }
                                }
                                $pos = $q + 1
                            } else {
                                if ($strKeep -and $strBuf.Length -lt 1024 -and $q -gt $pos) {
                                    $take = [Math]::Min($q - $pos, 1024 - $strBuf.Length)
                                    if ($take -gt 0) { [void]$strBuf.Append($buf, $pos, $take) }
                                }
                                if ($strMode -eq 1) {
                                    $curKey = Unescape-JsonStr ($strBuf.ToString())
                                    $phase = 1
                                } elseif ($strMode -eq 2 -or $strMode -eq 3) {
                                    if ($strKeep) {
                                        $kv[$curKey] = Unescape-JsonStr ($strBuf.ToString())
                                    }
                                    $phase = 0
                                }
                                $strMode = 0
                                $strKeep = $false
                                [void]$strBuf.Clear()
                                $inStr = $false
                                $pos = $q + 1
                            }
                        }
                    } else {
                        $q = $chunk.IndexOf('"', $pos)
                        $segEnd = if ($q -lt 0) { $n } else { $q }
                        for ($i = $pos; $i -lt $segEnd; $i++) {
                            $ch = $buf[$i]
                            if ($ch -eq ' ' -or $ch -eq "`t" -or $ch -eq "`r" -or $ch -eq "`n") {
                                if ($phase -eq 5) {
                                    $vt = $valTok.ToString()
                                    if ($curKey -ceq "is_interrupt") {
                                        if ($vt -ceq "true" -or $vt -ceq "false") { $kv["is_interrupt"] = $vt }
                                    } elseif ($curKey -ceq "error") {
                                        if ($vt -ceq "false" -or $vt -ceq "null" -or $vt -ceq "0") { $kv["error"] = "" }
                                        elseif ($vt.Length -gt 0) { $kv["error"] = $vt }
                                    }
                                    [void]$valTok.Clear()
                                    $phase = 0
                                }
                                continue
                            }
                            if ($ch -eq '{' -or $ch -eq '[') {
                                if ($phase -eq 5) {
                                    $vt = $valTok.ToString()
                                    if ($curKey -ceq "is_interrupt") {
                                        if ($vt -ceq "true" -or $vt -ceq "false") { $kv["is_interrupt"] = $vt }
                                    } elseif ($curKey -ceq "error") {
                                        if ($vt -ceq "false" -or $vt -ceq "null" -or $vt -ceq "0") { $kv["error"] = "" }
                                        elseif ($vt.Length -gt 0) { $kv["error"] = $vt }
                                    }
                                    [void]$valTok.Clear()
                                    $phase = 0
                                }
                                if ($phase -eq 4) { $errObjHasContent = $true }
                                $depth++
                                if ($depth -eq 2 -and $phase -eq 2) {
                                    if ($ch -eq '[' -and $wantArr.Contains($curKey)) {
                                        $phase = 3
                                    } elseif ($curKey -ceq "error") {
                                        $phase = 4
                                        $errObjDepth = 2
                                        $errCloseCh = if ($ch -eq '{') { [char]'}' } else { [char]']' }
                                        $errObjHasContent = $false
                                    } else {
                                        $phase = 0
                                    }
                                } elseif ($phase -eq 3) {
                                    $phase = 0
                                }
                            } elseif ($ch -eq '}' -or $ch -eq ']') {
                                if ($phase -eq 5) {
                                    $vt = $valTok.ToString()
                                    if ($curKey -ceq "is_interrupt") {
                                        if ($vt -ceq "true" -or $vt -ceq "false") { $kv["is_interrupt"] = $vt }
                                    } elseif ($curKey -ceq "error") {
                                        if ($vt -ceq "false" -or $vt -ceq "null" -or $vt -ceq "0") { $kv["error"] = "" }
                                        elseif ($vt.Length -gt 0) { $kv["error"] = $vt }
                                    }
                                    [void]$valTok.Clear()
                                    $phase = 0
                                }
                                if ($phase -eq 4 -and $depth -eq $errObjDepth -and $ch -eq $errCloseCh) {
                                    $kv["error"] = if ($errObjHasContent) { "object" } else { "" }
                                    $phase = 0
                                }
                                if ($depth -gt 0) { $depth-- }
                                if ($depth -le 1 -and $phase -eq 3) { $phase = 0 }
                                if ($depth -eq 0) { $phase = 0 }
                            } elseif ($ch -eq ':') {
                                if ($phase -eq 4) { $errObjHasContent = $true }
                                elseif ($depth -eq 1 -and $phase -eq 1) { $phase = 2 }
                            } elseif ($ch -eq ',') {
                                if ($phase -eq 5) {
                                    $vt = $valTok.ToString()
                                    if ($curKey -ceq "is_interrupt") {
                                        if ($vt -ceq "true" -or $vt -ceq "false") { $kv["is_interrupt"] = $vt }
                                    } elseif ($curKey -ceq "error") {
                                        if ($vt -ceq "false" -or $vt -ceq "null" -or $vt -ceq "0") { $kv["error"] = "" }
                                        elseif ($vt.Length -gt 0) { $kv["error"] = $vt }
                                    }
                                    [void]$valTok.Clear()
                                    $phase = 0
                                }
                                if ($phase -eq 4) { $errObjHasContent = $true }
                                elseif ($depth -eq 1) { $phase = 0 }
                                elseif ($depth -eq 2 -and $phase -eq 3) { $phase = 0 }
                            } else {
                                if ($phase -eq 4) {
                                    $errObjHasContent = $true
                                } elseif ($depth -eq 1 -and $phase -eq 2) {
                                    $phase = 5
                                    [void]$valTok.Clear()
                                    [void]$valTok.Append($ch)
                                } elseif ($phase -eq 5) {
                                    if ($valTok.Length -lt 16) { [void]$valTok.Append($ch) }
                                } elseif ($depth -eq 2 -and $phase -eq 3) {
                                    $phase = 0
                                }
                            }
                        }
                        if ($q -lt 0) {
                            $pos = $n
                        } else {
                            if ($phase -eq 5) {
                                $vt = $valTok.ToString()
                                if ($curKey -ceq "is_interrupt") {
                                    if ($vt -ceq "true" -or $vt -ceq "false") { $kv["is_interrupt"] = $vt }
                                } elseif ($curKey -ceq "error") {
                                    if ($vt -ceq "false" -or $vt -ceq "null" -or $vt -ceq "0") { $kv["error"] = "" }
                                    elseif ($vt.Length -gt 0) { $kv["error"] = $vt }
                                }
                                [void]$valTok.Clear()
                                $phase = 0
                            }
                            [void]$strBuf.Clear()
                            if ($phase -eq 4) {
                                $errObjHasContent = $true
                                $strMode = 0
                                $strKeep = $false
                            } elseif ($depth -eq 1 -and $phase -eq 0) {
                                $strMode = 1
                                $strKeep = $true
                            } elseif ($depth -eq 1 -and $phase -eq 2) {
                                $strMode = 2
                                $strKeep = $wantStr.Contains($curKey)
                            } elseif ($depth -eq 2 -and $phase -eq 3) {
                                $strMode = 3
                                $strKeep = $true
                            } else {
                                $strMode = 0
                                $strKeep = $false
                            }
                            $inStr = $true
                            $pos = $q + 1
                        }
                    }
                }
            }
            if ($phase -eq 5) {
                $vt = $valTok.ToString()
                if ($curKey -ceq "is_interrupt") {
                    if ($vt -ceq "true" -or $vt -ceq "false") { $kv["is_interrupt"] = $vt }
                } elseif ($curKey -ceq "error") {
                    if ($vt -ceq "false" -or $vt -ceq "null" -or $vt -ceq "0") { $kv["error"] = "" }
                    elseif ($vt.Length -gt 0) { $kv["error"] = $vt }
                }
            }
        } catch {
            # Ignore malformed stdin and fall back to env/cwd
        }
    }

    $cfgPath = Join-Path $PSScriptRoot "pet-hook-client.json"
    if (-not (Test-Path -LiteralPath $cfgPath)) {
        exit 0
    }
    $cfg = Get-Content -LiteralPath $cfgPath -Raw -Encoding UTF8 | ConvertFrom-Json
    if (-not $cfg.enabled -or -not $cfg.port -or -not $cfg.token) {
        exit 0
    }

    $sessionId = ""
    if ($kv.ContainsKey("session_id") -and $kv["session_id"]) {
        $sessionId = $kv["session_id"]
    } elseif ($kv.ContainsKey("conversation_id") -and $kv["conversation_id"]) {
        $sessionId = $kv["conversation_id"]
    } elseif ($kv.ContainsKey("conversationId") -and $kv["conversationId"]) {
        $sessionId = $kv["conversationId"]
    }

    $workDir = ""
    if ($kv.ContainsKey("cwd") -and $kv["cwd"]) {
        $workDir = $kv["cwd"]
    } elseif ($kv.ContainsKey("workspace_roots") -and $kv["workspace_roots"]) {
        $workDir = $kv["workspace_roots"]
    } elseif ($kv.ContainsKey("workspacePaths") -and $kv["workspacePaths"]) {
        $workDir = $kv["workspacePaths"]
    }

    $isInterrupt = ($kv.ContainsKey("is_interrupt") -and $kv["is_interrupt"] -ceq "true")
    $notificationType = if ($kv.ContainsKey("notification_type")) { $kv["notification_type"] } else { "" }
    $terminationReason = if ($kv.ContainsKey("terminationReason")) { $kv["terminationReason"] } else { "" }
    $statusVal = if ($kv.ContainsKey("status")) { $kv["status"] } else { "" }
    $reasonVal = if ($kv.ContainsKey("reason")) { $kv["reason"] } else { "" }
    $errorVal = if ($kv.ContainsKey("error")) { $kv["error"] } else { "" }
    $hasErr = (-not [string]::IsNullOrEmpty($errorVal) -and $errorVal -cne "false" -and $errorVal -cne "null" -and $errorVal -cne "0")

    $resolvedState = $State
    if ($State -eq "auto_claude_tool_fail") {
        if ($isInterrupt) { $resolvedState = "idle" } else { $resolvedState = "error" }
    } elseif ($State -eq "auto_claude_notify") {
        if ($notificationType -eq "permission_prompt" -or $notificationType -eq "elicitation_dialog") {
            $resolvedState = "needs_attention"
        } elseif ($notificationType -eq "idle_prompt") {
            $resolvedState = "idle"
        } else {
            exit 0
        }
    } elseif ($State -eq "auto_agy_stop") {
        if ($terminationReason -eq "USER_CANCELED") {
            $resolvedState = "idle"
        } elseif ($terminationReason -eq "ERROR" -or $terminationReason -eq "MAX_TOKEN_BUDGET_EXCEEDED" -or $hasErr) {
            $resolvedState = "error"
        } else {
            $resolvedState = "success"
        }
    } elseif ($State -eq "auto_agy_posttool") {
        if ($hasErr) { $resolvedState = "error" } else { $resolvedState = "coding" }
    } elseif ($State -eq "auto_cursor_stop") {
        $cs = $statusVal.ToLowerInvariant()
        if ($cs -eq "aborted") {
            $resolvedState = "idle"
        } elseif ($cs -eq "error") {
            $resolvedState = "error"
        } else {
            $resolvedState = "success"
        }
    } elseif ($State -eq "auto_gemini_after" -or $State -eq "auto_workbuddy_stop") {
        $gs = $statusVal.ToLowerInvariant()
        $gr = $reasonVal.ToLowerInvariant()
        $cancelSet = @("aborted", "canceled", "cancelled", "interrupted")
        if ($cancelSet -contains $gs -or $cancelSet -contains $gr) {
            $resolvedState = "idle"
        } elseif ($gs -eq "error" -or $gs -eq "failed" -or $hasErr) {
            $resolvedState = "error"
        } else {
            $resolvedState = "success"
        }
    } elseif ($State -eq "auto_workbuddy_notify") {
        if ($notificationType -eq "permission_prompt" -or $notificationType -eq "elicitation_dialog" -or $notificationType -eq "agent_needs_input") {
            $resolvedState = "needs_attention"
        } elseif ($notificationType -eq "idle_prompt") {
            $resolvedState = "idle"
        } elseif ($notificationType -eq "agent_completed") {
            $resolvedState = "success"
        } else {
            exit 0
        }
    }

    if ([string]::IsNullOrWhiteSpace($workDir)) {
        try {
            $workDir = (Get-Location).Path
        } catch {
            $workDir = ""
        }
    }

    $detectedParentPid = [uint32]0
    if ([string]::IsNullOrWhiteSpace($sessionId)) {
        if (-not [string]::IsNullOrWhiteSpace($env:ORCA_PANE_KEY)) {
            $sessionId = $env:ORCA_PANE_KEY
        } elseif (-not [string]::IsNullOrWhiteSpace($env:WT_SESSION)) {
            $sessionId = $env:WT_SESSION
        } elseif (-not [string]::IsNullOrWhiteSpace($env:TERM_SESSION_ID)) {
            $sessionId = $env:TERM_SESSION_ID
        } elseif (-not [string]::IsNullOrWhiteSpace($workDir)) {
            $sha = [System.Security.Cryptography.SHA256]::Create()
            try {
                $hashBytes = $sha.ComputeHash([System.Text.Encoding]::UTF8.GetBytes($workDir.ToLowerInvariant()))
                $sessionId = "cwd-" + ([System.BitConverter]::ToString($hashBytes, 0, 8) -replace '-', '').ToLowerInvariant()
            } finally {
                $sha.Dispose()
            }
        } else {
            try {
                $curProcId = [System.Diagnostics.Process]::GetCurrentProcess().Id
                $proc = Get-CimInstance Win32_Process -Filter "ProcessId = $curProcId" -ErrorAction SilentlyContinue
                if ($null -ne $proc -and $proc.ParentProcessId) {
                    $detectedParentPid = [uint32]$proc.ParentProcessId
                    $sessionId = "ppid-" + [string]$proc.ParentProcessId
                }
            } catch {
                $sessionId = ""
            }
        }
    }

    $agentClean = ($Agent -replace '[^A-Za-z0-9_-]', '')
    if ([string]::IsNullOrEmpty($agentClean)) { $agentClean = "agent" }
    $stateClean = ($resolvedState -replace '[^A-Za-z0-9_]', '')
    if ([string]::IsNullOrEmpty($stateClean)) { $stateClean = "coding" }
    $sessionClean = ($sessionId -replace '[^A-Za-z0-9._-]', '')
    if ([string]::IsNullOrEmpty($sessionClean)) { $sessionClean = "default" }
    if ($sessionClean.Length -gt 44) { $sessionClean = $sessionClean.Substring(0, 44) }

    $agentId = "${agentClean}:${sessionClean}"
    if ($agentId.Length -gt 64) { $agentId = $agentId.Substring(0, 64) }

    $prefix = switch ($agentClean) {
        "claude" { "Claude" }
        "codex" { "Codex" }
        "antigravity" { "AGY" }
        "cursor" { "Cursor" }
        "gemini_cli" { "Gemini" }
        "workbuddy" { "WorkBuddy" }
        default { $agentClean }
    }

    $dirName = ""
    if (-not [string]::IsNullOrWhiteSpace($workDir)) {
        try {
            $dirName = Split-Path -Leaf $workDir
        } catch {
            $dirName = ""
        }
    }
    $dirName = ($dirName -replace '[\x00-\x1F\x7F"\\]', '').Trim()

    if (-not [string]::IsNullOrEmpty($dirName)) {
        $sep = [char]0x00B7
        $label = "${prefix}${sep}${dirName}"
    } else {
        $label = $prefix
    }
    if ($label.Length -gt 16) { $label = $label.Substring(0, 16) }

    $sourceApp = ""
    $sourceBundleId = ""
    $sourcePid = [uint32]0
    $tp = if ($env:TERM_PROGRAM) { $env:TERM_PROGRAM.Trim().ToLowerInvariant() } else { "" }

    if ($tp -eq "vscode" -or -not [string]::IsNullOrWhiteSpace($env:VSCODE_PID)) {
        if (-not [string]::IsNullOrWhiteSpace($env:CURSOR_TRACE_ID) -or -not [string]::IsNullOrWhiteSpace($env:CURSOR_AGENT) -or $agentClean -eq "cursor") {
            $sourceApp = "Cursor"
            $sourceBundleId = "Cursor.exe"
        } elseif ($agentClean -eq "workbuddy") {
            $sourceApp = "WorkBuddy"
            $sourceBundleId = "WorkBuddy.exe"
        } elseif (-not [string]::IsNullOrWhiteSpace($env:ANTIGRAVITY_AGENT) -or -not [string]::IsNullOrWhiteSpace($env:ANTIGRAVITY_CLI) -or $agentClean -eq "antigravity") {
            $sourceApp = "Antigravity"
            $sourceBundleId = "Antigravity.exe"
        } elseif (-not [string]::IsNullOrWhiteSpace($env:ORCA_PANE_KEY) -or -not [string]::IsNullOrWhiteSpace($env:ORCA_CLI_COMMAND)) {
            $sourceApp = "Orca"
            $sourceBundleId = "Orca.exe"
        } else {
            $sourceApp = "Visual Studio Code"
            $sourceBundleId = "Code.exe"
        }
        if (-not [string]::IsNullOrWhiteSpace($env:VSCODE_PID)) {
            $parsedVscodePid = [uint32]0
            if ([uint32]::TryParse($env:VSCODE_PID.Trim(), [ref]$parsedVscodePid) -and $parsedVscodePid -gt 0) {
                $sourcePid = $parsedVscodePid
            }
        }
    } elseif ($tp -eq "orca" -or -not [string]::IsNullOrWhiteSpace($env:ORCA_PANE_KEY) -or -not [string]::IsNullOrWhiteSpace($env:ORCA_CLI_COMMAND)) {
        $sourceApp = "Orca"
        $sourceBundleId = "Orca.exe"
    } elseif ($tp -eq "workbuddy") {
        $sourceApp = "WorkBuddy"
        $sourceBundleId = "WorkBuddy.exe"
    } elseif ($tp -eq "cursor") {
        $sourceApp = "Cursor"
        $sourceBundleId = "Cursor.exe"
    } elseif ($tp -eq "antigravity") {
        $sourceApp = "Antigravity"
        $sourceBundleId = "Antigravity.exe"
    } elseif (-not [string]::IsNullOrWhiteSpace($env:WT_SESSION)) {
        $sourceApp = "Windows Terminal"
        $sourceBundleId = "WindowsTerminal.exe"
    } elseif ($tp -eq "wezterm") {
        $sourceApp = "WezTerm"
        $sourceBundleId = "wezterm-gui.exe"
    } elseif ($tp -eq "warpterminal") {
        $sourceApp = "Warp"
        $sourceBundleId = "warp.exe"
    } elseif ($tp -eq "mintty") {
        $sourceApp = "Git Bash"
        $sourceBundleId = "mintty.exe"
    }

    if ([string]::IsNullOrEmpty($sourceApp)) {
        if ($agentClean -eq "cursor") {
            $sourceApp = "Cursor"
            $sourceBundleId = "Cursor.exe"
        } elseif ($agentClean -eq "antigravity") {
            $sourceApp = "Antigravity"
            $sourceBundleId = "Antigravity.exe"
        } elseif ($agentClean -eq "workbuddy") {
            $sourceApp = "WorkBuddy"
            $sourceBundleId = "WorkBuddy.exe"
        }
    }

    if ($sourcePid -eq 0 -and $detectedParentPid -gt 0) {
        $sourcePid = $detectedParentPid
    }

    $sourceCwd = ""
    if (-not [string]::IsNullOrWhiteSpace($workDir)) {
        $sourceCwd = $workDir.Trim()
        if ($sourceCwd.Length -gt 256) {
            $sourceCwd = $sourceCwd.Substring(0, 256)
        }
    }

    $payloadObj = @{
        agentId = $agentId
        label   = $label
        state   = $stateClean
    }
    if (-not [string]::IsNullOrEmpty($sourceApp)) {
        $payloadObj["sourceApp"] = $sourceApp
    }
    if (-not [string]::IsNullOrEmpty($sourceBundleId)) {
        $payloadObj["sourceBundleId"] = $sourceBundleId
    }
    if (-not [string]::IsNullOrEmpty($sourceCwd)) {
        $payloadObj["sourceCwd"] = $sourceCwd
    }
    if ($sourcePid -gt 0) {
        $payloadObj["sourcePid"] = $sourcePid
    }
    $payloadJson = $payloadObj | ConvertTo-Json -Compress
    $bytes = [System.Text.Encoding]::UTF8.GetBytes($payloadJson)

    $uri = "http://127.0.0.1:$($cfg.port)/pet-hook"
    $req = [System.Net.HttpWebRequest]::Create($uri)
    $req.Proxy = $null
    $req.Method = "POST"
    $req.ContentType = "application/json; charset=utf-8"
    $req.Timeout = 350
    $req.ReadWriteTimeout = 350
    $req.Headers.Add("X-ZMemo-Token", [string]$cfg.token)
    $req.ContentLength = $bytes.Length

    $reqStream = $req.GetRequestStream()
    $reqStream.Write($bytes, 0, $bytes.Length)
    $reqStream.Close()

    $resp = $req.GetResponse()
    $resp.Close()
} catch {
    # Never fail or block the calling Agent
}

exit 0
"#;

fn ensure_helper_scripts_with_count(app_data_dir: &Path) -> Result<(PathBuf, usize), String> {
    let hooks_dir = app_data_dir.join(HOOKS_SUBDIR);
    let mut written = 0usize;
    #[cfg(target_os = "windows")]
    {
        let cmd_path = hooks_dir.join(WIN_HELPER_CMD_FILE);
        let ps1_path = hooks_dir.join(WIN_HELPER_PS1_FILE);
        if write_if_changed(&ps1_path, WIN_HELPER_PS1_SCRIPT, None)? {
            written += 1;
        }
        if write_if_changed(&cmd_path, WIN_HELPER_CMD_SCRIPT, None)? {
            written += 1;
        }
        Ok((cmd_path, written))
    }
    #[cfg(not(target_os = "windows"))]
    {
        let sh_path = hooks_dir.join(UNIX_HELPER_SCRIPT_FILE);
        if write_if_changed(&sh_path, UNIX_HELPER_SCRIPT, Some(0o700))? {
            written += 1;
        }
        Ok((sh_path, written))
    }
}

fn ensure_helper_scripts(app_data_dir: &Path) -> Result<PathBuf, String> {
    ensure_helper_scripts_with_count(app_data_dir).map(|(path, _)| path)
}

fn format_hook_command(script_path: &Path, agent: &str, state: &str, mode: &str) -> String {
    let raw = script_path.to_string_lossy();
    #[cfg(target_os = "windows")]
    {
        format!("\"{raw}\" {agent} {state} {mode}")
    }
    #[cfg(not(target_os = "windows"))]
    {
        let escaped = raw.replace('\'', "'\\''");
        format!("'{escaped}' {agent} {state} {mode}")
    }
}

fn format_powershell_hook_command(script_path: &Path, agent: &str, state: &str, mode: &str) -> String {
    let raw = script_path.to_string_lossy();
    let escaped = raw.replace('\'', "''");
    format!("& '{escaped}' {agent} {state} {mode}")
}

/// Detect whether PowerShell 7 (`pwsh.exe`) is genuinely available in `search_dirs` (PATH).
/// Explicitly excludes Microsoft Store `WindowsApps` execution-alias directories because
/// Node.js `child_process.spawn("pwsh")` frequently fails with `ENOENT` on Store aliases.
#[cfg(any(target_os = "windows", test))]
fn has_real_pwsh_in_dirs(search_dirs: &[PathBuf]) -> bool {
    for dir in search_dirs {
        if dir.as_os_str().is_empty() {
            continue;
        }
        let lower_dir = dir.to_string_lossy().to_ascii_lowercase();
        if lower_dir.contains("windowsapps") {
            continue;
        }
        if dir.join("pwsh.exe").is_file() {
            return true;
        }
    }
    false
}

fn build_workbuddy_hook_item(
    script: &Path,
    state: &str,
    timeout_secs: u64,
    is_async: bool,
    use_pwsh_shell: bool,
) -> Value {
    let cmd = if use_pwsh_shell {
        format_powershell_hook_command(script, "workbuddy", state, "plain")
    } else {
        format_hook_command(script, "workbuddy", state, "plain")
    };
    let mut obj = serde_json::Map::new();
    obj.insert("type".to_string(), json!("command"));
    obj.insert("command".to_string(), json!(cmd));
    if use_pwsh_shell {
        obj.insert("shell".to_string(), json!("powershell"));
    }
    obj.insert("timeout".to_string(), json!(timeout_secs));
    if is_async {
        obj.insert("async".to_string(), json!(true));
    }
    Value::Object(obj)
}

// ============================================================================
// Cross-Platform Atomic Text Write (Pure Stdlib)
// ============================================================================

fn atomic_write_text(path: &Path, content: &str, unix_mode: Option<u32>) -> Result<(), String> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)
        .map_err(|e| format!("创建目录失败 ({}): {e}", parent.display()))?;

    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("config");
    let seq = TMP_FILE_COUNTER.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let tmp_path = parent.join(format!(".{file_name}.zmemo-tmp-{pid}-{seq}"));

    {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp_path)
            .map_err(|e| format!("创建临时文件失败 ({}): {e}", tmp_path.display()))?;
        if let Err(e) = file.write_all(content.as_bytes()).and_then(|_| file.flush()) {
            let _ = fs::remove_file(&tmp_path);
            return Err(format!("写入临时文件失败 ({}): {e}", tmp_path.display()));
        }
    }

    #[cfg(unix)]
    {
        if let Some(mode) = unix_mode {
            use std::os::unix::fs::PermissionsExt;
            if let Err(e) = fs::set_permissions(&tmp_path, fs::Permissions::from_mode(mode)) {
                let _ = fs::remove_file(&tmp_path);
                return Err(format!("设置文件权限失败 ({}): {e}", tmp_path.display()));
            }
        }
        if let Err(e) = fs::rename(&tmp_path, path) {
            let _ = fs::remove_file(&tmp_path);
            return Err(format!("替换目标文件失败 ({}): {e}", path.display()));
        }
        Ok(())
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::ffi::OsStrExt;
        const MOVEFILE_REPLACE_EXISTING: u32 = 0x0000_0001;
        const MOVEFILE_WRITE_THROUGH: u32 = 0x0000_0008;
        #[link(name = "kernel32")]
        extern "system" {
            fn MoveFileExW(
                lp_existing_file_name: *const u16,
                lp_new_file_name: *const u16,
                dw_flags: u32,
            ) -> i32;
        }
        let _ = unix_mode;
        let src_wide: Vec<u16> = tmp_path
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let dst_wide: Vec<u16> = path
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        // SAFETY: Both slices are null-terminated UTF-16 strings that outlive the FFI call.
        let ok = unsafe {
            MoveFileExW(
                src_wide.as_ptr(),
                dst_wide.as_ptr(),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )
        };
        if ok == 0 {
            let err = std::io::Error::last_os_error();
            let _ = fs::remove_file(&tmp_path);
            return Err(format!("替换目标文件失败 ({}): {err}", path.display()));
        }
        Ok(())
    }
}

// ============================================================================
// Non-Destructive JSON & Codex config.toml Merge / Removal
// ============================================================================

fn load_or_init_json_object(path: &Path) -> Result<Map<String, Value>, String> {
    if !path.exists() {
        return Ok(Map::new());
    }
    let raw =
        fs::read_to_string(path).map_err(|e| format!("读取配置文件失败 ({}): {e}", path.display()))?;
    let parsed: Value =
        serde_json::from_str(&raw).map_err(|_| CORRUPT_JSON_WRITE_ERR.to_string())?;
    match parsed {
        Value::Object(map) => Ok(map),
        _ => Err(CORRUPT_JSON_WRITE_ERR.to_string()),
    }
}

fn write_json_object(path: &Path, root: &Map<String, Value>) -> Result<bool, String> {
    let mut formatted = serde_json::to_string_pretty(&Value::Object(root.clone()))
        .map_err(|e| format!("序列化配置文件失败 ({}): {e}", path.display()))?;
    formatted.push('\n');
    write_if_changed(path, &formatted, None)
}

/// Strip ZMemo-owned entries from an event array (supports both flat `{ command }` entries
/// and nested matcher groups `{ hooks: [{ command }] }`). Returns `true` if any entry was removed.
fn strip_zmemo_from_event_array(arr: &mut Vec<Value>) -> bool {
    let mut removed_any = false;
    let mut kept = Vec::with_capacity(arr.len());

    for mut item in arr.drain(..) {
        if let Some(obj) = item.as_object_mut() {
            if let Some(Value::String(cmd)) = obj.get("command") {
                if is_zmemo_command(cmd) {
                    removed_any = true;
                    continue;
                }
            }
            if let Some(Value::Array(inner)) = obj.get_mut("hooks") {
                let before = inner.len();
                inner.retain(|sub| {
                    !sub.as_object()
                        .and_then(|m| m.get("command"))
                        .and_then(Value::as_str)
                        .map(is_zmemo_command)
                        .unwrap_or(false)
                });
                if inner.len() != before {
                    removed_any = true;
                    if inner.is_empty() {
                        continue;
                    }
                }
            }
        }
        kept.push(item);
    }

    *arr = kept;
    removed_any
}

/// Strip ZMemo entries across `root["hooks"]`. Removes an event key ONLY if its array became
/// empty AND at least one ZMemo entry was removed from it.
fn strip_zmemo_from_hooks_map(root: &mut Map<String, Value>) -> Result<bool, String> {
    let Some(hooks_val) = root.get_mut("hooks") else {
        return Ok(false);
    };
    let hooks_map = hooks_val
        .as_object_mut()
        .ok_or_else(|| CORRUPT_JSON_WRITE_ERR.to_string())?;

    let mut removed_any = false;
    let mut empty_keys_to_remove = Vec::new();

    for (event_name, event_val) in hooks_map.iter_mut() {
        if let Some(arr) = event_val.as_array_mut() {
            if strip_zmemo_from_event_array(arr) {
                removed_any = true;
                if arr.is_empty() {
                    empty_keys_to_remove.push(event_name.clone());
                }
            }
        }
    }

    for key in empty_keys_to_remove {
        hooks_map.remove(&key);
    }

    Ok(removed_any)
}

fn ensure_hooks_map(root: &mut Map<String, Value>) -> Result<&mut Map<String, Value>, String> {
    if !root.contains_key("hooks") {
        root.insert("hooks".to_string(), Value::Object(Map::new()));
    }
    root.get_mut("hooks")
        .and_then(Value::as_object_mut)
        .ok_or_else(|| CORRUPT_JSON_WRITE_ERR.to_string())
}

fn append_hook_entry(
    hooks_map: &mut Map<String, Value>,
    event_name: &str,
    entry: Value,
) -> Result<(), String> {
    if !hooks_map.contains_key(event_name) {
        hooks_map.insert(event_name.to_string(), Value::Array(Vec::new()));
    }
    let arr = hooks_map
        .get_mut(event_name)
        .and_then(Value::as_array_mut)
        .ok_or_else(|| CORRUPT_JSON_WRITE_ERR.to_string())?;
    arr.push(entry);
    Ok(())
}

fn apply_claude_hook(
    env: &ScanEnv,
    script_path: Option<&Path>,
    enabled: bool,
) -> Result<bool, String> {
    let path = AgentKind::Claude.config_path(&env.home_dir);
    if !enabled {
        if !path.exists() {
            return Ok(false);
        }
        let mut root = load_or_init_json_object(&path)?;
        if strip_zmemo_from_hooks_map(&mut root)? {
            return write_json_object(&path, &root);
        }
        return Ok(false);
    }

    let script = script_path.ok_or_else(|| "缺少 Hook 脚本路径".to_string())?;
    let mut root = load_or_init_json_object(&path)?;
    strip_zmemo_from_hooks_map(&mut root)?;
    let hooks_map = ensure_hooks_map(&mut root)?;

    // Claude Code lifecycle: ONLY `UserPromptSubmit` uses `"async": true`.
    // All other events MUST be synchronous (omitting `"async"`) so Claude Code never cancels
    // `Stop` at turn-end and `PostToolUse` can never arrive out-of-order after `Stop`.
    // `Interrupt` (invalid in Claude Code 2.1.x) and `SubagentStop` (resurrects finished parent
    // sessions when background subagents complete after main turn `Stop`) are intentionally omitted.
    // Tool/permission/elicitation events carry `"matcher": "*"`, session/turn events omit matcher.
    const EVENTS: &[(&str, &str, Option<&str>, u64, bool)] = &[
        ("SessionStart", "idle", None, 5, false),
        ("UserPromptSubmit", "coding", None, 5, true),
        ("PreToolUse", "running", Some("*"), 5, false),
        ("PostToolUse", "coding", Some("*"), 5, false),
        ("PostToolUseFailure", "auto_claude_tool_fail", Some("*"), 5, false),
        ("PermissionRequest", "needs_attention", Some("*"), 5, false),
        ("PermissionDenied", "coding", Some("*"), 5, false),
        ("Elicitation", "needs_attention", Some("*"), 5, false),
        ("ElicitationResult", "coding", Some("*"), 5, false),
        ("Notification", "auto_claude_notify", None, 5, false),
        ("SubagentStart", "coding", None, 5, false),
        ("Stop", "success", None, 5, false),
        ("StopFailure", "error", None, 5, false),
        ("SessionEnd", "idle", None, 3, false),
    ];
    for (event, state, matcher, timeout_secs, is_async) in EVENTS {
        let cmd = format_hook_command(script, "claude", state, "plain");
        let hook_item = if *is_async {
            json!({
                "type": "command",
                "command": cmd,
                "timeout": timeout_secs,
                "async": true
            })
        } else {
            json!({
                "type": "command",
                "command": cmd,
                "timeout": timeout_secs
            })
        };
        let entry = match matcher {
            Some(m) => json!({
                "matcher": m,
                "hooks": [hook_item]
            }),
            None => json!({
                "hooks": [hook_item]
            }),
        };
        append_hook_entry(hooks_map, event, entry)?;
    }

    write_json_object(&path, &root)
}

fn apply_codex_hook(
    env: &ScanEnv,
    script_path: Option<&Path>,
    enabled: bool,
) -> Result<bool, String> {
    apply_codex_hook_inner(env, script_path, enabled, true)
}

fn apply_codex_hook_inner(
    env: &ScanEnv,
    script_path: Option<&Path>,
    enabled: bool,
    ensure_toml: bool,
) -> Result<bool, String> {
    let hooks_path = AgentKind::Codex.config_path(&env.home_dir);
    if !enabled {
        if !hooks_path.exists() {
            return Ok(false);
        }
        let mut root = load_or_init_json_object(&hooks_path)?;
        if strip_zmemo_from_hooks_map(&mut root)? {
            return write_json_object(&hooks_path, &root);
        }
        // NEVER disable [features] hooks = true in config.toml on disable!
        return Ok(false);
    }

    let script = script_path.ok_or_else(|| "缺少 Hook 脚本路径".to_string())?;
    let mut root = load_or_init_json_object(&hooks_path)?;
    strip_zmemo_from_hooks_map(&mut root)?;
    let hooks_map = ensure_hooks_map(&mut root)?;

    // Codex enforces a hard 3s ceiling on Interrupt and SessionEnd hooks (clamping with a warning
    // above 3s). ZMemo's loopback hook finishes in <=0.4s, so 3s is ample and warning-free.
    const EVENTS: &[(&str, &str, u64)] = &[
        ("SessionStart", "idle", 5),
        ("UserPromptSubmit", "coding", 5),
        ("PreToolUse", "running", 5),
        ("PostToolUse", "coding", 5),
        ("PermissionRequest", "needs_attention", 5),
        ("SubagentStart", "coding", 5),
        ("SubagentStop", "coding", 5),
        ("Stop", "success", 5),
        ("Interrupt", "idle", 3),
        ("SessionEnd", "idle", 3),
    ];
    for (event, state, timeout_secs) in EVENTS {
        let cmd = format_hook_command(script, "codex", state, "plain");
        let entry = json!({
            "hooks": [
                {
                    "type": "command",
                    "command": cmd,
                    "timeout": timeout_secs
                }
            ]
        });
        append_hook_entry(hooks_map, event, entry)?;
    }

    let mut wrote_any = write_json_object(&hooks_path, &root)?;
    if ensure_toml {
        let toml_path = env.home_dir.join(".codex").join("config.toml");
        if ensure_codex_config_toml_hooks_enabled(&toml_path)? {
            wrote_any = true;
        }
    }
    Ok(wrote_any)
}

fn apply_antigravity_hook(
    env: &ScanEnv,
    script_path: Option<&Path>,
    enabled: bool,
) -> Result<bool, String> {
    let path = AgentKind::Antigravity.config_path(&env.home_dir);
    if !enabled {
        if !path.exists() {
            return Ok(false);
        }
        let mut root = load_or_init_json_object(&path)?;
        if root.remove("zmemo-pet").is_some() {
            return write_json_object(&path, &root);
        }
        return Ok(false);
    }

    let script = script_path.ok_or_else(|| "缺少 Hook 脚本路径".to_string())?;
    let mut root = load_or_init_json_object(&path)?;
    let cmd_session_start = format_hook_command(script, "antigravity", "idle", "plain");
    let cmd_pre_inv = format_hook_command(script, "antigravity", "thinking", "plain");
    let cmd_pre_tool = format_hook_command(script, "antigravity", "running", "agy_pretool");
    let cmd_post_tool = format_hook_command(script, "antigravity", "auto_agy_posttool", "plain");
    let cmd_post_inv = format_hook_command(script, "antigravity", "coding", "plain");
    let cmd_stop = format_hook_command(script, "antigravity", "auto_agy_stop", "agy_stop");

    // Full Antigravity 6-event lifecycle with strict protojson stdout modes:
    // - PreToolUse / PostToolUse are grouped with `"matcher": "*"`
    // - PreToolUse emits `{"decision":"allow"}`, Stop emits `{"decision":""}`, others emit `{}`
    root.insert(
        "zmemo-pet".to_string(),
        json!({
            "SessionStart": [
                {
                    "type": "command",
                    "command": cmd_session_start,
                    "timeout": 5
                }
            ],
            "PreInvocation": [
                {
                    "type": "command",
                    "command": cmd_pre_inv,
                    "timeout": 5
                }
            ],
            "PreToolUse": [
                {
                    "matcher": "*",
                    "hooks": [
                        {
                            "type": "command",
                            "command": cmd_pre_tool,
                            "timeout": 5
                        }
                    ]
                }
            ],
            "PostToolUse": [
                {
                    "matcher": "*",
                    "hooks": [
                        {
                            "type": "command",
                            "command": cmd_post_tool,
                            "timeout": 5
                        }
                    ]
                }
            ],
            "PostInvocation": [
                {
                    "type": "command",
                    "command": cmd_post_inv,
                    "timeout": 5
                }
            ],
            "Stop": [
                {
                    "type": "command",
                    "command": cmd_stop,
                    "timeout": 5
                }
            ]
        }),
    );

    write_json_object(&path, &root)
}

fn apply_cursor_hook(
    env: &ScanEnv,
    script_path: Option<&Path>,
    enabled: bool,
) -> Result<bool, String> {
    let path = AgentKind::Cursor.config_path(&env.home_dir);
    if !enabled {
        if !path.exists() {
            return Ok(false);
        }
        let mut root = load_or_init_json_object(&path)?;
        if strip_zmemo_from_hooks_map(&mut root)? {
            return write_json_object(&path, &root);
        }
        return Ok(false);
    }

    let script = script_path.ok_or_else(|| "缺少 Hook 脚本路径".to_string())?;
    let mut root = load_or_init_json_object(&path)?;
    strip_zmemo_from_hooks_map(&mut root)?;
    root.entry("version".to_string()).or_insert_with(|| json!(1));
    let hooks_map = ensure_hooks_map(&mut root)?;

    // Full Cursor hooks.json v1 lifecycle:
    // - beforeSubmitPrompt emits `{"continue":true}`
    // - beforeShellExecution / beforeMCPExecution emit `{"permission":"allow"}`
    // - stop dynamically maps status aborted->idle, error->error, completed->success
    const EVENTS: &[(&str, &str, &str)] = &[
        ("sessionStart", "idle", "plain"),
        ("beforeSubmitPrompt", "coding", "cursor"),
        ("beforeShellExecution", "running", "cursor_perm"),
        ("afterShellExecution", "coding", "plain"),
        ("beforeMCPExecution", "running", "cursor_perm"),
        ("afterMCPExecution", "coding", "plain"),
        ("afterFileEdit", "coding", "plain"),
        ("stop", "auto_cursor_stop", "plain"),
        ("sessionEnd", "idle", "plain"),
    ];
    for (event, state, mode) in EVENTS {
        let cmd = format_hook_command(script, "cursor", state, mode);
        append_hook_entry(hooks_map, event, json!({ "command": cmd }))?;
    }

    write_json_object(&path, &root)
}

fn apply_gemini_cli_hook(
    env: &ScanEnv,
    script_path: Option<&Path>,
    enabled: bool,
) -> Result<bool, String> {
    let path = AgentKind::GeminiCli.config_path(&env.home_dir);
    if !enabled {
        if !path.exists() {
            return Ok(false);
        }
        let mut root = load_or_init_json_object(&path)?;
        if strip_zmemo_from_hooks_map(&mut root)? {
            return write_json_object(&path, &root);
        }
        return Ok(false);
    }

    let script = script_path.ok_or_else(|| "缺少 Hook 脚本路径".to_string())?;
    let mut root = load_or_init_json_object(&path)?;
    strip_zmemo_from_hooks_map(&mut root)?;
    let hooks_map = ensure_hooks_map(&mut root)?;

    const EVENTS: &[(&str, &str, &str, &str)] = &[
        ("SessionStart", "zmemo-pet-session-start", "idle", "plain"),
        ("BeforeAgent", "zmemo-pet-coding", "coding", "gemini"),
        ("BeforeTool", "zmemo-pet-running", "running", "gemini"),
        ("AfterTool", "zmemo-pet-after-tool", "coding", "plain"),
        ("Notification", "zmemo-pet-attention", "needs_attention", "plain"),
        ("AfterAgent", "zmemo-pet-after-agent", "auto_gemini_after", "gemini"),
        ("SessionEnd", "zmemo-pet-session-end", "idle", "plain"),
    ];
    for (event, hook_name, state, mode) in EVENTS {
        let cmd = format_hook_command(script, "gemini_cli", state, mode);
        append_hook_entry(
            hooks_map,
            event,
            json!({
                "matcher": "*",
                "hooks": [
                    {
                        "name": hook_name,
                        "type": "command",
                        "command": cmd,
                        "timeout": 5000
                    }
                ]
            }),
        )?;
    }

    write_json_object(&path, &root)
}

fn apply_workbuddy_hook(
    env: &ScanEnv,
    script_path: Option<&Path>,
    enabled: bool,
) -> Result<bool, String> {
    let path = AgentKind::WorkBuddy.config_path(&env.home_dir);
    if !enabled {
        if !path.exists() {
            return Ok(false);
        }
        let mut root = load_or_init_json_object(&path)?;
        if strip_zmemo_from_hooks_map(&mut root)? {
            return write_json_object(&path, &root);
        }
        return Ok(false);
    }

    let script = script_path.ok_or_else(|| "缺少 Hook 脚本路径".to_string())?;
    let mut root = load_or_init_json_object(&path)?;
    strip_zmemo_from_hooks_map(&mut root)?;
    let hooks_map = ensure_hooks_map(&mut root)?;

    // WorkBuddy / CodeBuddy native hook lifecycle: ONLY `UserPromptSubmit` uses `"async": true`.
    // All other events MUST be synchronous (omitting `"async"`) to avoid turn-end cancel races
    // and out-of-order delivery. `Interrupt` (unsupported) and `SubagentStop` (resurrects finished
    // parent sessions) are intentionally omitted.
    // On Windows, WorkBuddy maps `"shell": "powershell"` to `spawn("pwsh")` (PowerShell 7+, NOT
    // built-in Windows PowerShell 5.1 `powershell.exe`), which fails with `spawn pwsh ENOENT` and
    // blocks `UserPromptSubmit` on standard Windows machines. Only emit `"shell": "powershell"`
    // when a genuine non-WindowsApps `pwsh.exe` is present in PATH; otherwise omit `"shell"` to
    // match Claude Code's Windows default hook command format.
    #[cfg(target_os = "windows")]
    let use_pwsh_shell = has_real_pwsh_in_dirs(&env.search_dirs);
    #[cfg(not(target_os = "windows"))]
    let use_pwsh_shell = false;

    const EVENTS: &[(&str, &str, Option<&str>, u64, bool)] = &[
        ("SessionStart", "idle", None, 5, false),
        ("UserPromptSubmit", "coding", None, 5, true),
        ("PreToolUse", "running", Some("*"), 5, false),
        ("PostToolUse", "coding", Some("*"), 5, false),
        ("PostToolUseFailure", "auto_claude_tool_fail", Some("*"), 5, false),
        ("PermissionRequest", "needs_attention", Some("*"), 5, false),
        ("PermissionDenied", "coding", Some("*"), 5, false),
        ("Elicitation", "needs_attention", Some("*"), 5, false),
        ("ElicitationResult", "coding", Some("*"), 5, false),
        ("Notification", "auto_workbuddy_notify", None, 5, false),
        ("SubagentStart", "coding", None, 5, false),
        ("Stop", "success", None, 5, false),
        ("StopFailure", "error", None, 5, false),
        ("FinalStop", "auto_workbuddy_stop", None, 5, false),
        ("SessionEnd", "idle", None, 3, false),
    ];
    for (event, state, matcher, timeout_secs, is_async) in EVENTS {
        let hook_item =
            build_workbuddy_hook_item(script, state, *timeout_secs, *is_async, use_pwsh_shell);
        let entry = match matcher {
            Some(m) => json!({
                "matcher": m,
                "hooks": [hook_item]
            }),
            None => json!({
                "hooks": [hook_item]
            }),
        };
        append_hook_entry(hooks_map, event, entry)?;
    }

    write_json_object(&path, &root)
}

// ============================================================================
// Surgical Codex config.toml [features] hooks = true Helper
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TomlMultilineState {
    None,
    Basic,   // inside """ ... """
    Literal, // inside ''' ... '''
}

/// Advance multiline string tracking across a single TOML line (without EOL).
fn scan_toml_line_for_multiline(line: &str, state: &mut TomlMultilineState) {
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut i = 0;
    let mut in_single = false;
    let mut in_double = false;
    while i < len {
        match *state {
            TomlMultilineState::Basic => {
                if bytes[i] == b'\\' {
                    i += 2;
                    continue;
                }
                if bytes[i] == b'"' {
                    let start = i;
                    while i < len && bytes[i] == b'"' {
                        i += 1;
                    }
                    if i - start >= 3 {
                        *state = TomlMultilineState::None;
                    }
                    continue;
                }
                i += 1;
            }
            TomlMultilineState::Literal => {
                if bytes[i] == b'\'' {
                    let start = i;
                    while i < len && bytes[i] == b'\'' {
                        i += 1;
                    }
                    if i - start >= 3 {
                        *state = TomlMultilineState::None;
                    }
                    continue;
                }
                i += 1;
            }
            TomlMultilineState::None => {
                if in_double {
                    if bytes[i] == b'\\' {
                        i += 2;
                        continue;
                    }
                    if bytes[i] == b'"' {
                        in_double = false;
                    }
                    i += 1;
                } else if in_single {
                    if bytes[i] == b'\'' {
                        in_single = false;
                    }
                    i += 1;
                } else if bytes[i] == b'#' {
                    break;
                } else if bytes[i] == b'"' {
                    if i + 2 < len && bytes[i + 1] == b'"' && bytes[i + 2] == b'"' {
                        *state = TomlMultilineState::Basic;
                        i += 3;
                    } else {
                        in_double = true;
                        i += 1;
                    }
                } else if bytes[i] == b'\'' {
                    if i + 2 < len && bytes[i + 1] == b'\'' && bytes[i + 2] == b'\'' {
                        *state = TomlMultilineState::Literal;
                        i += 3;
                    } else {
                        in_single = true;
                        i += 1;
                    }
                } else {
                    i += 1;
                }
            }
        }
    }
}

fn strip_toml_comment(line: &str) -> &str {
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut i = 0;
    let mut ml = TomlMultilineState::None;
    let mut in_single = false;
    let mut in_double = false;
    while i < len {
        match ml {
            TomlMultilineState::Basic => {
                if bytes[i] == b'\\' {
                    i += 2;
                    continue;
                }
                if bytes[i] == b'"' {
                    let start = i;
                    while i < len && bytes[i] == b'"' {
                        i += 1;
                    }
                    if i - start >= 3 {
                        ml = TomlMultilineState::None;
                    }
                    continue;
                }
                i += 1;
            }
            TomlMultilineState::Literal => {
                if bytes[i] == b'\'' {
                    let start = i;
                    while i < len && bytes[i] == b'\'' {
                        i += 1;
                    }
                    if i - start >= 3 {
                        ml = TomlMultilineState::None;
                    }
                    continue;
                }
                i += 1;
            }
            TomlMultilineState::None => {
                if in_double {
                    if bytes[i] == b'\\' {
                        i += 2;
                        continue;
                    }
                    if bytes[i] == b'"' {
                        in_double = false;
                    }
                    i += 1;
                } else if in_single {
                    if bytes[i] == b'\'' {
                        in_single = false;
                    }
                    i += 1;
                } else if bytes[i] == b'#' {
                    return &line[..i];
                } else if bytes[i] == b'"' {
                    if i + 2 < len && bytes[i + 1] == b'"' && bytes[i + 2] == b'"' {
                        ml = TomlMultilineState::Basic;
                        i += 3;
                    } else {
                        in_double = true;
                        i += 1;
                    }
                } else if bytes[i] == b'\'' {
                    if i + 2 < len && bytes[i + 1] == b'\'' && bytes[i + 2] == b'\'' {
                        ml = TomlMultilineState::Literal;
                        i += 3;
                    } else {
                        in_single = true;
                        i += 1;
                    }
                } else {
                    i += 1;
                }
            }
        }
    }
    line
}

fn unquote_toml_key_segment(raw: &str) -> &str {
    let s = raw.trim();
    if s.len() >= 2 && s.starts_with('"') && s.ends_with('"') {
        let inner = &s[1..s.len() - 1];
        if !inner.contains('"') && !inner.contains('\\') {
            return inner;
        }
    }
    if s.len() >= 2 && s.starts_with('\'') && s.ends_with('\'') {
        let inner = &s[1..s.len() - 1];
        if !inner.contains('\'') {
            return inner;
        }
    }
    s
}

fn parse_toml_section_header(line: &str) -> Option<&str> {
    let code = strip_toml_comment(line).trim();
    if code.starts_with('[') && code.ends_with(']') {
        if code.starts_with("[[") && code.ends_with("]]") {
            return Some("");
        }
        let inner = code[1..code.len() - 1].trim();
        return Some(unquote_toml_key_segment(inner));
    }
    None
}

fn find_toml_kv_equals(code: &str) -> Option<usize> {
    let bytes = code.as_bytes();
    let mut in_single = false;
    let mut in_double = false;
    let mut i = 0;
    while i < bytes.len() {
        if in_double {
            if bytes[i] == b'\\' {
                i += 2;
                continue;
            }
            if bytes[i] == b'"' {
                in_double = false;
            }
        } else if in_single {
            if bytes[i] == b'\'' {
                in_single = false;
            }
        } else {
            match bytes[i] {
                b'"' => in_double = true,
                b'\'' => in_single = true,
                b'=' => return Some(i),
                _ => {}
            }
        }
        i += 1;
    }
    None
}

fn split_toml_key_segments(key: &str) -> Vec<&str> {
    let bytes = key.as_bytes();
    let mut parts = Vec::new();
    let mut start = 0;
    let mut in_single = false;
    let mut in_double = false;
    let mut i = 0;
    while i < bytes.len() {
        if in_double {
            if bytes[i] == b'\\' {
                i += 2;
                continue;
            }
            if bytes[i] == b'"' {
                in_double = false;
            }
        } else if in_single {
            if bytes[i] == b'\'' {
                in_single = false;
            }
        } else {
            match bytes[i] {
                b'"' => in_double = true,
                b'\'' => in_single = true,
                b'.' => {
                    parts.push(unquote_toml_key_segment(&key[start..i]));
                    start = i + 1;
                }
                _ => {}
            }
        }
        i += 1;
    }
    parts.push(unquote_toml_key_segment(&key[start..]));
    parts
}

fn parse_toml_key_value(line: &str) -> Option<(&str, &str)> {
    let code = strip_toml_comment(line);
    let eq = find_toml_kv_equals(code)?;
    let key = code[..eq].trim();
    let val = code[eq + 1..].trim();
    if key.is_empty() {
        return None;
    }
    Some((key, val))
}

fn line_opens_unclosed_bracket(val: &str) -> bool {
    let bytes = val.as_bytes();
    let mut depth: i32 = 0;
    let mut in_single = false;
    let mut in_double = false;
    let mut i = 0;
    while i < bytes.len() {
        if in_double {
            if bytes[i] == b'\\' {
                i += 2;
                continue;
            }
            if bytes[i] == b'"' {
                in_double = false;
            }
        } else if in_single {
            if bytes[i] == b'\'' {
                in_single = false;
            }
        } else {
            match bytes[i] {
                b'"' => in_double = true,
                b'\'' => in_single = true,
                b'[' => depth += 1,
                b']' => depth -= 1,
                _ => {}
            }
        }
        i += 1;
    }
    depth > 0
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InlineTableHooksState {
    Enabled,
    NeedsFlip {
        val_start: usize,
        val_end: usize,
    },
    EmptyTable {
        open_abs: usize,
        close_abs: usize,
    },
    MissingHooks {
        insert_at: usize,
        trailing_comma: bool,
    },
    Unsupported,
}

/// Inspect a single-line root `features = { ... }` assignment (without EOL).
fn inspect_toml_inline_table_hooks(body_no_eol: &str) -> InlineTableHooksState {
    let code = strip_toml_comment(body_no_eol);
    let Some(eq) = find_toml_kv_equals(code) else {
        return InlineTableHooksState::Unsupported;
    };
    let rhs_raw = &code[eq + 1..];
    let ws_len = rhs_raw
        .bytes()
        .take_while(|b| *b == b' ' || *b == b'\t')
        .count();
    let open_abs = eq + 1 + ws_len;
    let val_slice = &code[open_abs..];
    if !val_slice.starts_with('{') {
        return InlineTableHooksState::Unsupported;
    }

    let bytes = val_slice.as_bytes();
    let mut brace_depth: i32 = 0;
    let mut bracket_depth: i32 = 0;
    let mut in_single = false;
    let mut in_double = false;
    let mut close_rel: Option<usize> = None;
    let mut i = 0;
    while i < bytes.len() {
        if in_double {
            if bytes[i] == b'\\' {
                i += 2;
                continue;
            }
            if bytes[i] == b'"' {
                in_double = false;
            }
        } else if in_single {
            if bytes[i] == b'\'' {
                in_single = false;
            }
        } else {
            match bytes[i] {
                b'"' => {
                    if i + 2 < bytes.len() && bytes[i + 1] == b'"' && bytes[i + 2] == b'"' {
                        return InlineTableHooksState::Unsupported;
                    }
                    in_double = true;
                }
                b'\'' => {
                    if i + 2 < bytes.len() && bytes[i + 1] == b'\'' && bytes[i + 2] == b'\'' {
                        return InlineTableHooksState::Unsupported;
                    }
                    in_single = true;
                }
                b'{' => brace_depth += 1,
                b'}' => {
                    brace_depth -= 1;
                    if brace_depth == 0 && bracket_depth == 0 {
                        close_rel = Some(i);
                        break;
                    }
                }
                b'[' => bracket_depth += 1,
                b']' => bracket_depth -= 1,
                _ => {}
            }
        }
        i += 1;
    }

    let Some(close_rel) = close_rel else {
        return InlineTableHooksState::Unsupported;
    };
    if !val_slice[close_rel + 1..].trim().is_empty() {
        return InlineTableHooksState::Unsupported;
    }

    let close_abs = open_abs + close_rel;
    let inner = &code[open_abs + 1..close_abs];
    if inner.trim().is_empty() {
        return InlineTableHooksState::EmptyTable {
            open_abs,
            close_abs,
        };
    }

    // Split top-level comma-separated entries inside `{ ... }`.
    let inner_bytes = inner.as_bytes();
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    let mut seg_start = 0;
    let mut b_depth: i32 = 0;
    let mut sq_depth: i32 = 0;
    let mut s_q = false;
    let mut d_q = false;
    let mut idx = 0;
    while idx < inner_bytes.len() {
        if d_q {
            if inner_bytes[idx] == b'\\' {
                idx += 2;
                continue;
            }
            if inner_bytes[idx] == b'"' {
                d_q = false;
            }
        } else if s_q {
            if inner_bytes[idx] == b'\'' {
                s_q = false;
            }
        } else {
            match inner_bytes[idx] {
                b'"' => d_q = true,
                b'\'' => s_q = true,
                b'{' => b_depth += 1,
                b'}' => b_depth -= 1,
                b'[' => sq_depth += 1,
                b']' => sq_depth -= 1,
                b',' if b_depth == 0 && sq_depth == 0 => {
                    ranges.push((seg_start, idx));
                    seg_start = idx + 1;
                }
                _ => {}
            }
        }
        idx += 1;
    }
    ranges.push((seg_start, inner_bytes.len()));

    for (rel_start, rel_end) in ranges {
        let entry = &inner[rel_start..rel_end];
        if entry.trim().is_empty() {
            continue;
        }
        let Some(entry_eq) = find_toml_kv_equals(entry) else {
            return InlineTableHooksState::Unsupported;
        };
        let ekey = entry[..entry_eq].trim();
        let segs = split_toml_key_segments(ekey);
        if segs.len() == 1 && segs[0] == "hooks" {
            let erhs = &entry[entry_eq + 1..];
            let lead_ws = erhs
                .bytes()
                .take_while(|b| *b == b' ' || *b == b'\t')
                .count();
            let trimmed_val = erhs[lead_ws..].trim_end_matches(&[' ', '\t'][..]);
            if trimmed_val == "true" {
                return InlineTableHooksState::Enabled;
            }
            let val_start = open_abs + 1 + rel_start + entry_eq + 1 + lead_ws;
            let val_end = val_start + trimmed_val.len();
            return InlineTableHooksState::NeedsFlip { val_start, val_end };
        }
    }

    let trimmed_end = inner.trim_end_matches(&[' ', '\t'][..]).len();
    let trailing_comma = inner[..trimmed_end].ends_with(',');
    let insert_at = open_abs + 1 + trimmed_end;
    InlineTableHooksState::MissingHooks {
        insert_at,
        trailing_comma,
    }
}

fn codex_config_toml_has_hooks_enabled(path: &Path) -> bool {
    let Ok(raw) = fs::read_to_string(path) else {
        return false;
    };
    let mut in_features = false;
    let mut seen_any_section = false;
    let mut ml_state = TomlMultilineState::None;
    for line in raw.lines() {
        let started_in_multiline = ml_state != TomlMultilineState::None;
        scan_toml_line_for_multiline(line, &mut ml_state);
        if started_in_multiline {
            continue;
        }
        if let Some(section) = parse_toml_section_header(line) {
            seen_any_section = true;
            in_features = section == "features";
            continue;
        }
        if let Some((key, val)) = parse_toml_key_value(line) {
            let segs = split_toml_key_segments(key);
            if in_features && segs.as_slice() == ["hooks"] {
                return val == "true";
            }
            if !seen_any_section && segs.as_slice() == ["features", "hooks"] {
                return val == "true";
            }
            if !seen_any_section && segs.as_slice() == ["features"] {
                return matches!(
                    inspect_toml_inline_table_hooks(line),
                    InlineTableHooksState::Enabled
                );
            }
        }
    }
    false
}

/// Surgically ensures `[features]` contains `hooks = true` in `~/.codex/config.toml`.
/// Returns `Ok(true)` if the file was modified/created, `Ok(false)` if already enabled (0 writes).
fn ensure_codex_config_toml_hooks_enabled(path: &Path) -> Result<bool, String> {
    if !path.exists() {
        atomic_write_text(path, "[features]\nhooks = true\n", None)?;
        return Ok(true);
    }

    let raw =
        fs::read_to_string(path).map_err(|e| format!("读取 Codex config.toml 失败: {e}"))?;
    let eol = if raw.contains("\r\n") { "\r\n" } else { "\n" };

    if raw.trim().is_empty() {
        let content = format!("[features]{eol}hooks = true{eol}");
        atomic_write_text(path, &content, None)?;
        return Ok(true);
    }

    let mut segments: Vec<String> = raw.split_inclusive('\n').map(str::to_string).collect();
    if segments.is_empty() {
        segments.push(raw.clone());
    }

    let mut features_header_idx: Option<usize> = None;
    let mut in_features = false;
    let mut seen_any_section = false;
    let mut hooks_line_idx: Option<usize> = None;
    let mut root_features_inline_idx: Option<usize> = None;
    let mut last_root_features_dotted: Option<(usize, bool)> = None;
    let mut ml_state = TomlMultilineState::None;

    for (idx, seg) in segments.iter().enumerate() {
        let line_no_eol = seg.trim_end_matches(&['\r', '\n'][..]);
        let started_in_multiline = ml_state != TomlMultilineState::None;
        scan_toml_line_for_multiline(line_no_eol, &mut ml_state);
        if started_in_multiline {
            continue;
        }
        if let Some(section) = parse_toml_section_header(line_no_eol) {
            seen_any_section = true;
            if section == "features" {
                in_features = true;
                if features_header_idx.is_none() {
                    features_header_idx = Some(idx);
                }
            } else {
                in_features = false;
            }
            continue;
        }
        if let Some((key, val)) = parse_toml_key_value(line_no_eol) {
            let segs = split_toml_key_segments(key);
            if (in_features && segs.as_slice() == ["hooks"])
                || (!seen_any_section && segs.as_slice() == ["features", "hooks"])
            {
                if val == "true" {
                    return Ok(false);
                }
                hooks_line_idx = Some(idx);
                break;
            }
            if !seen_any_section && segs.as_slice() == ["features"] {
                root_features_inline_idx = Some(idx);
                break;
            }
            if !seen_any_section && segs.len() >= 2 && segs[0] == "features" {
                let is_multiline_stmt =
                    ml_state != TomlMultilineState::None || line_opens_unclosed_bracket(val);
                last_root_features_dotted = Some((idx, is_multiline_stmt));
            }
        }
    }

    if let Some(idx) = root_features_inline_idx {
        let orig = &segments[idx];
        let line_eol = if orig.ends_with("\r\n") {
            "\r\n"
        } else if orig.ends_with('\n') {
            "\n"
        } else {
            ""
        };
        let body = &orig[..orig.len() - line_eol.len()];
        match inspect_toml_inline_table_hooks(body) {
            InlineTableHooksState::Enabled => return Ok(false),
            InlineTableHooksState::NeedsFlip { val_start, val_end } => {
                segments[idx] = format!(
                    "{}true{}{line_eol}",
                    &body[..val_start],
                    &body[val_end..]
                );
                let updated = segments.concat();
                atomic_write_text(path, &updated, None)?;
                return Ok(true);
            }
            InlineTableHooksState::EmptyTable {
                open_abs,
                close_abs,
            } => {
                segments[idx] = format!(
                    "{}{{ hooks = true }}{}{line_eol}",
                    &body[..open_abs],
                    &body[close_abs + 1..]
                );
                let updated = segments.concat();
                atomic_write_text(path, &updated, None)?;
                return Ok(true);
            }
            InlineTableHooksState::MissingHooks {
                insert_at,
                trailing_comma,
            } => {
                let addition = if trailing_comma {
                    " hooks = true"
                } else {
                    ", hooks = true"
                };
                segments[idx] = format!(
                    "{}{addition}{}{line_eol}",
                    &body[..insert_at],
                    &body[insert_at..]
                );
                let updated = segments.concat();
                atomic_write_text(path, &updated, None)?;
                return Ok(true);
            }
            InlineTableHooksState::Unsupported => {
                return Err(
                    "检测到 ~/.codex/config.toml 中存在多行或复杂格式的 features 行内表，为避免破坏配置请手动开启 features.hooks = true"
                        .to_string(),
                );
            }
        }
    }

    if let Some(idx) = hooks_line_idx {
        // Case (b): Flip existing `hooks = false` line preserving indent, spacing, inline comments & EOL.
        let orig = &segments[idx];
        let line_eol = if orig.ends_with("\r\n") {
            "\r\n"
        } else if orig.ends_with('\n') {
            "\n"
        } else {
            ""
        };
        let body = &orig[..orig.len() - line_eol.len()];
        let eq_pos = find_toml_kv_equals(strip_toml_comment(body)).unwrap_or(body.len());
        let lhs_and_eq = &body[..=eq_pos];
        let after_eq = &body[eq_pos + 1..];
        let code_after_eq = strip_toml_comment(after_eq);
        let comment_part = &after_eq[code_after_eq.len()..];

        let leading_ws_len = code_after_eq
            .bytes()
            .take_while(|b| *b == b' ' || *b == b'\t')
            .count();
        let leading_ws = &code_after_eq[..leading_ws_len];
        let trimmed_end = code_after_eq.trim_end_matches(&[' ', '\t'][..]);
        let trailing_ws = &code_after_eq[trimmed_end.len()..];

        segments[idx] = format!("{lhs_and_eq}{leading_ws}true{trailing_ws}{comment_part}{line_eol}");
        let updated = segments.concat();
        atomic_write_text(path, &updated, None)?;
        return Ok(true);
    }

    if let Some(header_idx) = features_header_idx {
        // Case (c): `[features]` (or quoted `["features"]`) exists without `hooks` -> insert right under header.
        if !segments[header_idx].ends_with('\n') {
            segments[header_idx].push_str(eol);
        }
        segments.insert(header_idx + 1, format!("hooks = true{eol}"));
        let updated = segments.concat();
        atomic_write_text(path, &updated, None)?;
        return Ok(true);
    }

    if let Some((dotted_idx, is_multiline_stmt)) = last_root_features_dotted {
        // Case (c2): Root-level `features.<other> = ...` already implicitly defines table `features` ->
        // insert `features.hooks = true` at root instead of appending an illegal duplicate `[features]` header.
        let indent: String = segments[dotted_idx]
            .bytes()
            .take_while(|b| *b == b' ' || *b == b'\t')
            .map(char::from)
            .collect();
        if is_multiline_stmt {
            segments.insert(dotted_idx, format!("{indent}features.hooks = true{eol}"));
        } else {
            if !segments[dotted_idx].ends_with('\n') {
                segments[dotted_idx].push_str(eol);
            }
            segments.insert(
                dotted_idx + 1,
                format!("{indent}features.hooks = true{eol}"),
            );
        }
        let updated = segments.concat();
        atomic_write_text(path, &updated, None)?;
        return Ok(true);
    }

    // Case (d): `[features]` missing -> append `\n[features]\nhooks = true\n`.
    let mut updated = raw;
    if !updated.ends_with('\n') {
        updated.push_str(eol);
    }
    updated.push_str(eol);
    updated.push_str("[features]");
    updated.push_str(eol);
    updated.push_str("hooks = true");
    updated.push_str(eol);
    atomic_write_text(path, &updated, None)?;
    Ok(true)
}

// ============================================================================
// Toggle Entrypoint (Env-Testable Core + Tauri AppHandle Wrapper)
// ============================================================================

pub fn toggle_agent_hook_in_env(
    env: &ScanEnv,
    agent_id: &str,
    enabled: bool,
) -> Result<Vec<DetectedAgentHookDto>, String> {
    let kind = AgentKind::parse(agent_id)
        .ok_or_else(|| format!("不支持的 Agent 类型: {agent_id}"))?;

    let script_path = if enabled {
        Some(ensure_helper_scripts(&env.app_data_dir)?)
    } else {
        None
    };

    let _ = match kind {
        AgentKind::Claude => apply_claude_hook(env, script_path.as_deref(), enabled)?,
        AgentKind::Codex => apply_codex_hook(env, script_path.as_deref(), enabled)?,
        AgentKind::Antigravity => apply_antigravity_hook(env, script_path.as_deref(), enabled)?,
        AgentKind::Cursor => apply_cursor_hook(env, script_path.as_deref(), enabled)?,
        AgentKind::GeminiCli => apply_gemini_cli_hook(env, script_path.as_deref(), enabled)?,
        AgentKind::WorkBuddy => apply_workbuddy_hook(env, script_path.as_deref(), enabled)?,
    };

    Ok(scan_local_agents_in_env(env))
}

/// Zero-SSD-wear startup sync helper inside an explicit `ScanEnv`.
/// Upgrades helper scripts and already-enabled agent hook configs ONLY when their serialized
/// content actually differs from disk. Returns the count of files modified (0 when clean or
/// when no agent has ZMemo hooks enabled). Never creates configs for disabled/unconfigured
/// agents and never fails on corrupt JSON.
pub fn sync_enabled_agent_hooks_in_env(env: &ScanEnv) -> usize {
    let enabled_kinds: Vec<AgentKind> = ALL_AGENTS
        .iter()
        .copied()
        .filter(|&kind| inspect_agent_hook_status(env, kind).0)
        .collect();

    if enabled_kinds.is_empty() {
        return 0;
    }

    let (script_path, mut modified_files) =
        match ensure_helper_scripts_with_count(&env.app_data_dir) {
            Ok(res) => res,
            Err(err) => {
                crate::diagnostics::record_log(
                    "WARN",
                    "pet-agent-hooks",
                    format!("startup sync failed to update helper scripts: {err}"),
                );
                return 0;
            }
        };

    for kind in enabled_kinds {
        let res = match kind {
            AgentKind::Claude => apply_claude_hook(env, Some(&script_path), true),
            AgentKind::Codex => apply_codex_hook_inner(env, Some(&script_path), true, false),
            AgentKind::Antigravity => apply_antigravity_hook(env, Some(&script_path), true),
            AgentKind::Cursor => apply_cursor_hook(env, Some(&script_path), true),
            AgentKind::GeminiCli => apply_gemini_cli_hook(env, Some(&script_path), true),
            AgentKind::WorkBuddy => apply_workbuddy_hook(env, Some(&script_path), true),
        };
        match res {
            Ok(true) => modified_files += 1,
            Ok(false) => {}
            Err(err) => {
                crate::diagnostics::record_log(
                    "WARN",
                    "pet-agent-hooks",
                    format!("startup sync skipped {} due to error: {err}", kind.id()),
                );
            }
        }
    }

    modified_files
}

/// Zero-SSD-wear startup sync: when the pet hook listener is enabled, silently refreshes helper
/// scripts and already-enabled agent hook configs if their serialized content changed.
pub fn sync_enabled_agent_hooks_on_startup(app: &AppHandle, enabled: bool) {
    if !enabled {
        return;
    }
    let Ok(env) = ScanEnv::from_app(app) else {
        return;
    };
    let modified = sync_enabled_agent_hooks_in_env(&env);
    if modified > 0 {
        crate::diagnostics::record_log(
            "INFO",
            "pet-agent-hooks",
            format!("startup sync upgraded {modified} agent hook file(s)"),
        );
    }
}

pub fn toggle_local_agent_hook(
    app: &AppHandle,
    agent_id: &str,
    enabled: bool,
) -> Result<ToggleLocalAgentHookResultDto, String> {
    let env = ScanEnv::from_app(app)?;
    let agents = toggle_agent_hook_in_env(&env, agent_id, enabled)?;

    let mut auto_toggled_listener: Option<String> = None;
    let state = app.state::<AppState>();
    let current_settings = state.repo.get_settings()?;

    if enabled {
        if !current_settings.pet_hook_enabled {
            let updated = state.repo.update_settings(UpdateSettingsInput {
                pet_hook_enabled: Some(true),
                ..Default::default()
            })?;
            pet_hook::sync_from_settings(app, &updated);
            let final_settings = state.repo.get_settings().unwrap_or(updated);
            let _ = app.emit(EVENT_SETTINGS_CHANGED, &final_settings);
            auto_toggled_listener = Some("started".to_string());
        } else {
            let st = pet_hook::get_pet_hook_status();
            sync_runtime_client_config(app, st.enabled && st.running, st.port, &st.token);
        }
    } else {
        let any_hook_enabled = agents.iter().any(|a| a.hook_enabled);
        if !any_hook_enabled && current_settings.pet_hook_enabled {
            let updated = state.repo.update_settings(UpdateSettingsInput {
                pet_hook_enabled: Some(false),
                ..Default::default()
            })?;
            pet_hook::sync_from_settings(app, &updated);
            let _ = app.emit(EVENT_SETTINGS_CHANGED, &updated);
            auto_toggled_listener = Some("stopped".to_string());
        }
    }

    let hook_status = pet_hook::get_pet_hook_status();
    Ok(ToggleLocalAgentHookResultDto {
        agents,
        hook_status,
        auto_toggled_listener,
    })
}

// ============================================================================
// Unit Tests (Strictly Isolated in std::env::temp_dir() — NEVER Touch Real Home)
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    struct TempEnvGuard {
        root: PathBuf,
        env: ScanEnv,
    }

    impl TempEnvGuard {
        fn new(tag: &str) -> Self {
            let seq = TMP_FILE_COUNTER.fetch_add(1, Ordering::Relaxed);
            let root = std::env::temp_dir().join(format!(
                "zmemo-agent-hooks-test-{}-{}-{}",
                tag,
                std::process::id(),
                seq
            ));
            let home_dir = root.join("home");
            let app_data_dir = root.join("Application Support").join("com.zmemo.test");
            let bin_dir = root.join("bin");
            fs::create_dir_all(&home_dir).expect("create temp home");
            fs::create_dir_all(&app_data_dir).expect("create temp app_data_dir");
            fs::create_dir_all(&bin_dir).expect("create temp bin_dir");
            Self {
                root,
                env: ScanEnv {
                    home_dir,
                    app_data_dir,
                    search_dirs: vec![bin_dir],
                    extra_app_paths: Vec::new(),
                },
            }
        }
    }

    impl Drop for TempEnvGuard {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    #[test]
    fn scan_detects_only_installed_agents_and_no_false_gemini_cli_for_antigravity() {
        let mut t = TempEnvGuard::new("scan");
        // Only Antigravity exists under ~/.gemini/antigravity-cli — must NOT detect gemini_cli!
        fs::create_dir_all(t.env.home_dir.join(".gemini").join("antigravity-cli")).unwrap();
        fs::create_dir_all(t.env.home_dir.join(".claude")).unwrap();

        let agents = scan_local_agents_in_env(&t.env);
        let ids: Vec<&str> = agents.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(ids, vec!["claude", "antigravity"]);
        assert!(agents.iter().all(|a| a.installed && !a.hook_enabled));

        // Now add Cursor via extra_app_paths and Gemini CLI via ~/.gemini/settings.json
        let fake_cursor = t.root.join("Cursor.app");
        fs::create_dir_all(&fake_cursor).unwrap();
        t.env.extra_app_paths.push(fake_cursor);
        fs::write(t.env.home_dir.join(".gemini").join("settings.json"), "{}").unwrap();

        let agents2 = scan_local_agents_in_env(&t.env);
        let ids2: Vec<&str> = agents2.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(ids2, vec!["claude", "antigravity", "cursor", "gemini_cli"]);
    }

    #[test]
    fn claude_enable_idempotent_and_disable_preserves_third_party_hooks() {
        let t = TempEnvGuard::new("claude");
        let settings_path = t.env.home_dir.join(".claude").join("settings.json");
        fs::create_dir_all(settings_path.parent().unwrap()).unwrap();

        let initial = json!({
            "theme": "dark",
            "permissions": { "allow": ["Bash(ls:*)"] },
            "hooks": {
                "UserPromptSubmit": [
                    {
                        "hooks": [
                            { "type": "command", "command": "kb hook prompt", "timeout": 5 }
                        ]
                    }
                ],
                "Stop": [
                    {
                        "hooks": [
                            { "type": "command", "command": "orca notify stop" },
                            { "type": "command", "command": "herdr ping" }
                        ]
                    }
                ],
                "Interrupt": [
                    {
                        "hooks": [
                            { "type": "command", "command": "'/legacy/zmemo-agent-hook.sh' claude idle plain", "timeout": 3, "async": true }
                        ]
                    }
                ],
                "SubagentStop": [
                    {
                        "hooks": [
                            { "type": "command", "command": "custom-subagent-logger" },
                            { "type": "command", "command": "'/legacy/zmemo-agent-hook.sh' claude coding plain", "timeout": 5, "async": true }
                        ]
                    }
                ],
                "CustomEvent": []
            }
        });
        fs::write(&settings_path, serde_json::to_string_pretty(&initial).unwrap()).unwrap();

        // Enable twice -> idempotent (no duplicate ZMemo entries), strips legacy Interrupt & SubagentStop
        let after_first = toggle_agent_hook_in_env(&t.env, "claude", true).unwrap();
        let claude = after_first.iter().find(|a| a.id == "claude").unwrap();
        assert!(claude.hook_enabled);
        assert_eq!(claude.note, None);

        toggle_agent_hook_in_env(&t.env, "claude", true).unwrap();
        let parsed: Value =
            serde_json::from_str(&fs::read_to_string(&settings_path).unwrap()).unwrap();
        assert_eq!(parsed["theme"], "dark");
        assert_eq!(parsed["permissions"]["allow"][0], "Bash(ls:*)");
        // Legacy ZMemo Interrupt & SubagentStop must be stripped, while non-ZMemo SubagentStop stays
        assert!(parsed["hooks"].get("Interrupt").is_none());
        let subagent_stop = parsed["hooks"]["SubagentStop"].as_array().unwrap();
        assert_eq!(subagent_stop.len(), 1);
        assert_eq!(
            subagent_stop[0]["hooks"][0]["command"],
            "custom-subagent-logger"
        );
        assert!(!json_contains_zmemo_command(&parsed["hooks"]["SubagentStop"]));

        // UserPromptSubmit has kb + 1 ZMemo entry (the ONLY async: true event)
        let ups = parsed["hooks"]["UserPromptSubmit"].as_array().unwrap();
        assert_eq!(ups.len(), 2);
        assert_eq!(ups[0]["hooks"][0]["command"], "kb hook prompt");
        assert!(ups[1]["hooks"][0]["command"]
            .as_str()
            .unwrap()
            .contains(ZMEMO_HOOK_MARKER));
        assert_eq!(ups[1]["hooks"][0]["async"], true);
        assert_eq!(ups[1]["hooks"][0]["timeout"], 5);

        // All 14 Claude events present: ONLY UserPromptSubmit has async: true; all others omit async
        let expected_claude: &[(&str, &str, Option<&str>, u64, bool)] = &[
            ("SessionStart", "idle", None, 5, false),
            ("UserPromptSubmit", "coding", None, 5, true),
            ("PreToolUse", "running", Some("*"), 5, false),
            ("PostToolUse", "coding", Some("*"), 5, false),
            ("PostToolUseFailure", "auto_claude_tool_fail", Some("*"), 5, false),
            ("PermissionRequest", "needs_attention", Some("*"), 5, false),
            ("PermissionDenied", "coding", Some("*"), 5, false),
            ("Elicitation", "needs_attention", Some("*"), 5, false),
            ("ElicitationResult", "coding", Some("*"), 5, false),
            ("Notification", "auto_claude_notify", None, 5, false),
            ("SubagentStart", "coding", None, 5, false),
            ("Stop", "success", None, 5, false),
            ("StopFailure", "error", None, 5, false),
            ("SessionEnd", "idle", None, 3, false),
        ];
        for (ev, expected_state, expected_matcher, expected_timeout, expect_async) in
            expected_claude
        {
            let arr = parsed["hooks"][ev]
                .as_array()
                .unwrap_or_else(|| panic!("missing Claude event {ev}"));
            let zmemo_entry = arr
                .iter()
                .find(|entry| json_contains_zmemo_command(entry))
                .unwrap_or_else(|| panic!("missing ZMemo entry in Claude event {ev}"));
            assert_eq!(
                zmemo_entry.get("matcher").and_then(Value::as_str),
                *expected_matcher,
                "unexpected matcher for Claude {ev}"
            );
            let hook = &zmemo_entry["hooks"][0];
            if *expect_async {
                assert_eq!(hook["async"], true, "Claude {ev} must be async");
            } else {
                assert!(
                    hook.get("async").is_none(),
                    "Claude {ev} must be synchronous (omit async)"
                );
            }
            assert_eq!(
                hook["timeout"], *expected_timeout,
                "unexpected timeout for Claude {ev}"
            );
            assert!(
                hook["command"]
                    .as_str()
                    .unwrap()
                    .ends_with(&format!(" claude {expected_state} plain")),
                "unexpected command for Claude {ev}: {}",
                hook["command"]
            );
        }

        // Disable -> strips ONLY ZMemo entries, preserves kb/orca/herdr/custom-subagent-logger and CustomEvent
        let after_disable = toggle_agent_hook_in_env(&t.env, "claude", false).unwrap();
        let claude_off = after_disable.iter().find(|a| a.id == "claude").unwrap();
        assert!(!claude_off.hook_enabled);

        let restored: Value =
            serde_json::from_str(&fs::read_to_string(&settings_path).unwrap()).unwrap();
        assert_eq!(restored["theme"], "dark");
        assert_eq!(restored["permissions"]["allow"][0], "Bash(ls:*)");
        assert_eq!(restored["hooks"]["UserPromptSubmit"].as_array().unwrap().len(), 1);
        assert_eq!(
            restored["hooks"]["UserPromptSubmit"][0]["hooks"][0]["command"],
            "kb hook prompt"
        );
        assert_eq!(
            restored["hooks"]["Stop"][0]["hooks"][0]["command"],
            "orca notify stop"
        );
        assert_eq!(
            restored["hooks"]["Stop"][0]["hooks"][1]["command"],
            "herdr ping"
        );
        assert_eq!(
            restored["hooks"]["SubagentStop"][0]["hooks"][0]["command"],
            "custom-subagent-logger"
        );
        for ev in [
            "SessionStart",
            "PreToolUse",
            "PostToolUse",
            "PostToolUseFailure",
            "PermissionRequest",
            "PermissionDenied",
            "Elicitation",
            "ElicitationResult",
            "Notification",
            "SubagentStart",
            "Interrupt",
            "StopFailure",
            "SessionEnd",
        ] {
            assert!(
                restored["hooks"].get(ev).is_none(),
                "Claude event {ev} should be cleaned up on disable"
            );
        }
        assert!(restored["hooks"].get("CustomEvent").is_some());

        // Direct disable on legacy Interrupt & SubagentStop entries also strips them cleanly
        fs::write(&settings_path, serde_json::to_string_pretty(&initial).unwrap()).unwrap();
        let disabled_legacy = toggle_agent_hook_in_env(&t.env, "claude", false).unwrap();
        assert!(!disabled_legacy.iter().find(|a| a.id == "claude").unwrap().hook_enabled);
        let legacy_cleaned: Value =
            serde_json::from_str(&fs::read_to_string(&settings_path).unwrap()).unwrap();
        assert!(legacy_cleaned["hooks"].get("Interrupt").is_none());
        assert_eq!(
            legacy_cleaned["hooks"]["SubagentStop"][0]["hooks"][0]["command"],
            "custom-subagent-logger"
        );
        assert!(!json_contains_zmemo_command(&legacy_cleaned));
    }

    #[test]
    fn codex_enable_disable_and_config_toml_all_four_cases() {
        let t = TempEnvGuard::new("codex");
        let codex_dir = t.env.home_dir.join(".codex");
        fs::create_dir_all(&codex_dir).unwrap();
        let hooks_path = codex_dir.join("hooks.json");
        let toml_path = codex_dir.join("config.toml");

        // Pre-existing third-party hook in hooks.json
        fs::write(
            &hooks_path,
            serde_json::to_string_pretty(&json!({
                "hooks": {
                    "Stop": [{ "hooks": [{ "type": "command", "command": "orca codex-stop" }] }]
                }
            }))
            .unwrap(),
        )
        .unwrap();

        // Case (a): already hooks = true -> 0 writes
        fs::write(&toml_path, "model = \"o3\"\n\n[features]\nhooks = true # keep\n").unwrap();
        let wrote_a = ensure_codex_config_toml_hooks_enabled(&toml_path).unwrap();
        assert!(!wrote_a, "must not write config.toml when hooks = true already");

        // Case (b): hooks = false flipped to true preserving indent and inline comment
        fs::write(
            &toml_path,
            "model = \"o3\"\n\n[features]\n  hooks = false # user comment\nother = 1\n",
        )
        .unwrap();
        assert!(!codex_config_toml_has_hooks_enabled(&toml_path));
        let wrote_b = ensure_codex_config_toml_hooks_enabled(&toml_path).unwrap();
        assert!(wrote_b);
        let text_b = fs::read_to_string(&toml_path).unwrap();
        assert_eq!(
            text_b,
            "model = \"o3\"\n\n[features]\n  hooks = true # user comment\nother = 1\n"
        );

        // Case (b2): top-level dotted `features.hooks = false` flipped in-place without duplicate [features]
        fs::write(
            &toml_path,
            "model = \"o3\"\n  features.hooks = false # top-level dotted\n[ui]\ntheme = \"dark\"\n",
        )
        .unwrap();
        assert!(!codex_config_toml_has_hooks_enabled(&toml_path));
        let wrote_b2 = ensure_codex_config_toml_hooks_enabled(&toml_path).unwrap();
        assert!(wrote_b2);
        let text_b2 = fs::read_to_string(&toml_path).unwrap();
        assert_eq!(
            text_b2,
            "model = \"o3\"\n  features.hooks = true # top-level dotted\n[ui]\ntheme = \"dark\"\n"
        );
        assert!(
            !text_b2.contains("[features]"),
            "must NOT append duplicate [features] section when top-level features.hooks exists"
        );
        assert!(codex_config_toml_has_hooks_enabled(&toml_path));
        let wrote_b2_repeat = ensure_codex_config_toml_hooks_enabled(&toml_path).unwrap();
        assert!(
            !wrote_b2_repeat,
            "must perform 0 writes when top-level features.hooks = true already"
        );

        // Case (c): [features] exists without hooks -> inserts hooks = true under [features]
        fs::write(
            &toml_path,
            "model = \"o3\"\n\n[features]\nexperimental = true\n\n[ui]\ntheme = \"dark\"\n",
        )
        .unwrap();
        let wrote_c = ensure_codex_config_toml_hooks_enabled(&toml_path).unwrap();
        assert!(wrote_c);
        let text_c = fs::read_to_string(&toml_path).unwrap();
        assert_eq!(
            text_c,
            "model = \"o3\"\n\n[features]\nhooks = true\nexperimental = true\n\n[ui]\ntheme = \"dark\"\n"
        );

        // Case (d): missing [features] -> appends section on toggle enable
        fs::write(&toml_path, "model = \"o3\"\n").unwrap();
        let agents_on = toggle_agent_hook_in_env(&t.env, "codex", true).unwrap();
        let codex_on = agents_on.iter().find(|a| a.id == "codex").unwrap();
        assert!(codex_on.hook_enabled);
        assert_eq!(codex_on.note, None);
        let text_d = fs::read_to_string(&toml_path).unwrap();
        assert_eq!(text_d, "model = \"o3\"\n\n[features]\nhooks = true\n");

        // Verify all 10 Codex hooks exist, omit matcher, and respect 3s ceiling on Interrupt & SessionEnd
        let hooks_json: Value =
            serde_json::from_str(&fs::read_to_string(&hooks_path).unwrap()).unwrap();
        let expected_codex: &[(&str, &str, u64)] = &[
            ("SessionStart", "idle", 5),
            ("UserPromptSubmit", "coding", 5),
            ("PreToolUse", "running", 5),
            ("PostToolUse", "coding", 5),
            ("PermissionRequest", "needs_attention", 5),
            ("SubagentStart", "coding", 5),
            ("SubagentStop", "coding", 5),
            ("Stop", "success", 5),
            ("Interrupt", "idle", 3),
            ("SessionEnd", "idle", 3),
        ];
        for (ev, expected_state, expected_timeout) in expected_codex {
            let arr = hooks_json["hooks"][ev]
                .as_array()
                .unwrap_or_else(|| panic!("missing Codex event {ev}"));
            let zmemo_entry = arr
                .iter()
                .find(|entry| json_contains_zmemo_command(entry))
                .unwrap_or_else(|| panic!("missing ZMemo entry in Codex event {ev}"));
            assert!(
                zmemo_entry.get("matcher").is_none(),
                "Codex {ev} should omit matcher"
            );
            let hook = &zmemo_entry["hooks"][0];
            assert_eq!(
                hook["timeout"], *expected_timeout,
                "unexpected timeout for Codex {ev}"
            );
            assert!(
                hook["command"]
                    .as_str()
                    .unwrap()
                    .ends_with(&format!(" codex {expected_state} plain")),
                "unexpected command for Codex {ev}: {}",
                hook["command"]
            );
        }

        // If user manually turns off config.toml hooks, scan warns with note
        fs::write(&toml_path, "[features]\nhooks = false\n").unwrap();
        let warned = scan_local_agents_in_env(&t.env);
        let codex_warn = warned.iter().find(|a| a.id == "codex").unwrap();
        assert!(codex_warn.hook_enabled);
        assert_eq!(
            codex_warn.note.as_deref(),
            Some(CODEX_TOML_DISABLED_NOTE)
        );

        // Re-enable to restore hooks = true, then disable -> must NOT disable config.toml!
        toggle_agent_hook_in_env(&t.env, "codex", true).unwrap();
        assert!(codex_config_toml_has_hooks_enabled(&toml_path));

        let agents_off = toggle_agent_hook_in_env(&t.env, "codex", false).unwrap();
        let codex_off = agents_off.iter().find(|a| a.id == "codex").unwrap();
        assert!(!codex_off.hook_enabled);
        assert!(
            codex_config_toml_has_hooks_enabled(&toml_path),
            "disabling ZMemo Codex hook must NEVER turn off config.toml hooks = true"
        );

        // Third-party hook in hooks.json preserved, all 10 ZMemo entries stripped
        let hooks_json: Value =
            serde_json::from_str(&fs::read_to_string(&hooks_path).unwrap()).unwrap();
        assert_eq!(hooks_json["hooks"]["Stop"].as_array().unwrap().len(), 1);
        assert_eq!(
            hooks_json["hooks"]["Stop"][0]["hooks"][0]["command"],
            "orca codex-stop"
        );
        for ev in [
            "SessionStart",
            "UserPromptSubmit",
            "PreToolUse",
            "PostToolUse",
            "PermissionRequest",
            "SubagentStart",
            "SubagentStop",
            "Interrupt",
            "SessionEnd",
        ] {
            assert!(
                hooks_json["hooks"].get(ev).is_none(),
                "Codex event {ev} should be cleaned up on disable"
            );
        }
    }

    #[test]
    fn antigravity_enable_disable_preserves_other_plugins_byte_equivalent() {
        let t = TempEnvGuard::new("antigravity");
        fs::create_dir_all(t.env.home_dir.join(".gemini").join("antigravity-cli")).unwrap();
        let hooks_path = t.env.home_dir.join(".gemini").join("config").join("hooks.json");
        fs::create_dir_all(hooks_path.parent().unwrap()).unwrap();

        let original = json!({
            "orca-status": {
                "PreInvocation": [{ "type": "command", "command": "orca hook pre" }]
            },
            "kb-memory": {
                "PreInvocation": [{ "type": "command", "command": "kb hook pre" }]
            },
            "herdr": {
                "Stop": [{ "type": "command", "command": "herdr stop" }]
            }
        });
        fs::write(&hooks_path, serde_json::to_string_pretty(&original).unwrap()).unwrap();

        let agents_on = toggle_agent_hook_in_env(&t.env, "antigravity", true).unwrap();
        let agy = agents_on.iter().find(|a| a.id == "antigravity").unwrap();
        assert!(agy.hook_enabled);

        let enabled_json: Value =
            serde_json::from_str(&fs::read_to_string(&hooks_path).unwrap()).unwrap();
        let zm = enabled_json
            .get("zmemo-pet")
            .expect("missing zmemo-pet block");
        assert!(zm["SessionStart"][0]["command"]
            .as_str()
            .unwrap()
            .ends_with(" antigravity idle plain"));
        assert!(zm["PreInvocation"][0]["command"]
            .as_str()
            .unwrap()
            .ends_with(" antigravity thinking plain"));
        assert_eq!(zm["PreToolUse"][0]["matcher"], "*");
        assert!(zm["PreToolUse"][0]["hooks"][0]["command"]
            .as_str()
            .unwrap()
            .ends_with(" antigravity running agy_pretool"));
        assert_eq!(zm["PostToolUse"][0]["matcher"], "*");
        assert!(zm["PostToolUse"][0]["hooks"][0]["command"]
            .as_str()
            .unwrap()
            .ends_with(" antigravity auto_agy_posttool plain"));
        assert!(zm["PostInvocation"][0]["command"]
            .as_str()
            .unwrap()
            .ends_with(" antigravity coding plain"));
        assert!(zm["Stop"][0]["command"]
            .as_str()
            .unwrap()
            .ends_with(" antigravity auto_agy_stop agy_stop"));
        assert_eq!(enabled_json["orca-status"], original["orca-status"]);
        assert_eq!(enabled_json["kb-memory"], original["kb-memory"]);
        assert_eq!(enabled_json["herdr"], original["herdr"]);

        let agents_off = toggle_agent_hook_in_env(&t.env, "antigravity", false).unwrap();
        let agy_off = agents_off.iter().find(|a| a.id == "antigravity").unwrap();
        assert!(!agy_off.hook_enabled);

        let disabled_json: Value =
            serde_json::from_str(&fs::read_to_string(&hooks_path).unwrap()).unwrap();
        assert!(disabled_json.get("zmemo-pet").is_none());
        assert_eq!(disabled_json, original);
    }

    #[test]
    fn cursor_and_gemini_cli_enable_disable_and_preservation() {
        let t = TempEnvGuard::new("cursor-gemini");
        // Cursor
        let cursor_dir = t.env.home_dir.join(".cursor");
        fs::create_dir_all(&cursor_dir).unwrap();
        let cursor_path = cursor_dir.join("hooks.json");
        fs::write(
            &cursor_path,
            serde_json::to_string_pretty(&json!({
                "hooks": {
                    "stop": [{ "command": "custom-cursor-stop" }]
                }
            }))
            .unwrap(),
        )
        .unwrap();

        let agents_c = toggle_agent_hook_in_env(&t.env, "cursor", true).unwrap();
        assert!(agents_c.iter().find(|a| a.id == "cursor").unwrap().hook_enabled);
        let c_json: Value =
            serde_json::from_str(&fs::read_to_string(&cursor_path).unwrap()).unwrap();
        assert_eq!(c_json["version"], 1);
        let expected_cursor: &[(&str, &str, &str)] = &[
            ("sessionStart", "idle", "plain"),
            ("beforeSubmitPrompt", "coding", "cursor"),
            ("beforeShellExecution", "running", "cursor_perm"),
            ("afterShellExecution", "coding", "plain"),
            ("beforeMCPExecution", "running", "cursor_perm"),
            ("afterMCPExecution", "coding", "plain"),
            ("afterFileEdit", "coding", "plain"),
            ("stop", "auto_cursor_stop", "plain"),
            ("sessionEnd", "idle", "plain"),
        ];
        for (ev, st, mode) in expected_cursor {
            let arr = c_json["hooks"][ev]
                .as_array()
                .unwrap_or_else(|| panic!("missing Cursor event {ev}"));
            let zmemo_entry = arr
                .iter()
                .find(|entry| json_contains_zmemo_command(entry))
                .unwrap_or_else(|| panic!("missing ZMemo entry in Cursor event {ev}"));
            assert!(
                zmemo_entry["command"]
                    .as_str()
                    .unwrap()
                    .ends_with(&format!(" cursor {st} {mode}")),
                "unexpected Cursor command for {ev}: {}",
                zmemo_entry["command"]
            );
        }
        assert_eq!(c_json["hooks"]["stop"].as_array().unwrap().len(), 2);
        assert_eq!(c_json["hooks"]["stop"][0]["command"], "custom-cursor-stop");

        toggle_agent_hook_in_env(&t.env, "cursor", false).unwrap();
        let c_off: Value =
            serde_json::from_str(&fs::read_to_string(&cursor_path).unwrap()).unwrap();
        assert_eq!(c_off["version"], 1);
        for ev in [
            "sessionStart",
            "beforeSubmitPrompt",
            "beforeShellExecution",
            "afterShellExecution",
            "beforeMCPExecution",
            "afterMCPExecution",
            "afterFileEdit",
            "sessionEnd",
        ] {
            assert!(
                c_off["hooks"].get(ev).is_none(),
                "Cursor event {ev} should be cleaned up on disable"
            );
        }
        assert_eq!(c_off["hooks"]["stop"].as_array().unwrap().len(), 1);
        assert_eq!(c_off["hooks"]["stop"][0]["command"], "custom-cursor-stop");

        // Gemini CLI
        let gemini_path = t.env.home_dir.join(".gemini").join("settings.json");
        fs::create_dir_all(gemini_path.parent().unwrap()).unwrap();
        fs::write(
            &gemini_path,
            serde_json::to_string_pretty(&json!({
                "selectedAuthType": "oauth",
                "hooks": {
                    "BeforeAgent": [
                        {
                            "matcher": "*",
                            "hooks": [{ "name": "other", "type": "command", "command": "other-tool" }]
                        }
                    ]
                }
            }))
            .unwrap(),
        )
        .unwrap();

        let agents_g = toggle_agent_hook_in_env(&t.env, "gemini_cli", true).unwrap();
        assert!(agents_g.iter().find(|a| a.id == "gemini_cli").unwrap().hook_enabled);
        let g_json: Value =
            serde_json::from_str(&fs::read_to_string(&gemini_path).unwrap()).unwrap();
        assert_eq!(g_json["selectedAuthType"], "oauth");
        let expected_gemini: &[(&str, &str, &str, &str)] = &[
            ("SessionStart", "zmemo-pet-session-start", "idle", "plain"),
            ("BeforeAgent", "zmemo-pet-coding", "coding", "gemini"),
            ("BeforeTool", "zmemo-pet-running", "running", "gemini"),
            ("AfterTool", "zmemo-pet-after-tool", "coding", "plain"),
            ("Notification", "zmemo-pet-attention", "needs_attention", "plain"),
            ("AfterAgent", "zmemo-pet-after-agent", "auto_gemini_after", "gemini"),
            ("SessionEnd", "zmemo-pet-session-end", "idle", "plain"),
        ];
        for (ev, hook_name, st, mode) in expected_gemini {
            let arr = g_json["hooks"][ev]
                .as_array()
                .unwrap_or_else(|| panic!("missing Gemini CLI event {ev}"));
            let zmemo_entry = arr
                .iter()
                .find(|entry| json_contains_zmemo_command(entry))
                .unwrap_or_else(|| panic!("missing ZMemo entry in Gemini CLI event {ev}"));
            assert_eq!(zmemo_entry["matcher"], "*");
            let hook = &zmemo_entry["hooks"][0];
            assert_eq!(hook["name"], *hook_name);
            assert_eq!(hook["timeout"], 5000);
            assert!(
                hook["command"]
                    .as_str()
                    .unwrap()
                    .ends_with(&format!(" gemini_cli {st} {mode}")),
                "unexpected Gemini CLI command for {ev}: {}",
                hook["command"]
            );
        }

        toggle_agent_hook_in_env(&t.env, "gemini_cli", false).unwrap();
        let g_off: Value =
            serde_json::from_str(&fs::read_to_string(&gemini_path).unwrap()).unwrap();
        assert_eq!(g_off["selectedAuthType"], "oauth");
        assert_eq!(g_off["hooks"]["BeforeAgent"].as_array().unwrap().len(), 1);
        assert_eq!(
            g_off["hooks"]["BeforeAgent"][0]["hooks"][0]["command"],
            "other-tool"
        );
        for ev in [
            "SessionStart",
            "BeforeTool",
            "AfterTool",
            "Notification",
            "AfterAgent",
            "SessionEnd",
        ] {
            assert!(
                g_off["hooks"].get(ev).is_none(),
                "Gemini CLI event {ev} should be cleaned up on disable"
            );
        }
    }

    #[test]
    fn corrupt_json_returns_error_without_overwriting_file() {
        let t = TempEnvGuard::new("corrupt");
        let claude_path = t.env.home_dir.join(".claude").join("settings.json");
        fs::create_dir_all(claude_path.parent().unwrap()).unwrap();
        let broken = "{ invalid json,,, ";
        fs::write(&claude_path, broken).unwrap();

        // Scan reports malformed note
        let scanned = scan_local_agents_in_env(&t.env);
        let claude = scanned.iter().find(|a| a.id == "claude").unwrap();
        assert!(!claude.hook_enabled);
        assert_eq!(claude.note.as_deref(), Some(CORRUPT_JSON_SCAN_NOTE));

        // Toggle enable returns Err and preserves original corrupt file byte-for-byte
        let err = toggle_agent_hook_in_env(&t.env, "claude", true).unwrap_err();
        assert_eq!(err, CORRUPT_JSON_WRITE_ERR);
        assert_eq!(fs::read_to_string(&claude_path).unwrap(), broken);

        // Toggle disable also refuses to overwrite corrupt file
        let err_off = toggle_agent_hook_in_env(&t.env, "claude", false).unwrap_err();
        assert_eq!(err_off, CORRUPT_JSON_WRITE_ERR);
        assert_eq!(fs::read_to_string(&claude_path).unwrap(), broken);
    }

    #[test]
    fn path_with_spaces_escaped_and_unix_script_passes_sh_syntax_check() {
        let t = TempEnvGuard::new("spaces");
        fs::create_dir_all(t.env.home_dir.join(".claude")).unwrap();
        toggle_agent_hook_in_env(&t.env, "claude", true).unwrap();

        let settings_path = t.env.home_dir.join(".claude").join("settings.json");
        let parsed: Value =
            serde_json::from_str(&fs::read_to_string(&settings_path).unwrap()).unwrap();
        let cmd = parsed["hooks"]["UserPromptSubmit"][0]["hooks"][0]["command"]
            .as_str()
            .unwrap();
        assert!(cmd.contains("Application Support"));

        #[cfg(not(target_os = "windows"))]
        {
            assert!(cmd.starts_with('\''));
            assert!(cmd.contains("zmemo-agent-hook.sh' claude coding plain"));
            let sh_path = t
                .env
                .app_data_dir
                .join(HOOKS_SUBDIR)
                .join(UNIX_HELPER_SCRIPT_FILE);
            assert!(sh_path.is_file());
            let output = std::process::Command::new("/bin/sh")
                .arg("-n")
                .arg(&sh_path)
                .output()
                .expect("run sh -n on helper script");
            assert!(
                output.status.success(),
                "sh -n failed: {}",
                String::from_utf8_lossy(&output.stderr)
            );

            // Verify script prints exact expected JSON immediately for all 5 modes when client config is absent
            for (agent, st, mode, expected_stdout) in [
                ("cursor", "coding", "cursor", r#"{"continue":true}"#),
                ("cursor", "running", "cursor_perm", r#"{"permission":"allow"}"#),
                ("gemini_cli", "coding", "gemini", r#"{"decision":"allow"}"#),
                ("antigravity", "running", "agy_pretool", r#"{"decision":"allow"}"#),
                ("antigravity", "auto_agy_stop", "agy_stop", r#"{"decision":""}"#),
                ("claude", "idle", "plain", r#"{}"#),
            ] {
                let run = std::process::Command::new(&sh_path)
                    .args([agent, st, mode])
                    .stdin(std::process::Stdio::null())
                    .output()
                    .unwrap_or_else(|e| panic!("execute helper script ({mode}): {e}"));
                assert!(run.status.success(), "mode {mode} failed");
                assert_eq!(
                    String::from_utf8_lossy(&run.stdout).trim(),
                    expected_stdout,
                    "unexpected stdout for mode {mode}"
                );
            }

            // End-to-end test: run helper script against a real local loopback listener
            let listener =
                std::net::TcpListener::bind(("127.0.0.1", 0)).expect("bind test listener");
            let port = listener.local_addr().unwrap().port();
            sync_runtime_client_config_at(&t.env.app_data_dir, true, port, "e2eTok99").unwrap();

            let (tx, rx) = std::sync::mpsc::channel::<String>();
            let server = std::thread::spawn(move || {
                let _ = listener.set_nonblocking(false);
                if let Ok((mut stream, _)) = listener.accept() {
                    let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(2)));
                    let mut buf = [0u8; 4096];
                    let n = std::io::Read::read(&mut stream, &mut buf).unwrap_or(0);
                    let req_str = String::from_utf8_lossy(&buf[..n]).into_owned();
                    let _ = stream.write_all(
                        b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}",
                    );
                    let _ = tx.send(req_str);
                }
            });

            let mut child = std::process::Command::new(&sh_path)
                .args(["claude", "coding", "plain"])
                .env("http_proxy", "http://127.0.0.1:1")
                .env("HTTP_PROXY", "http://127.0.0.1:1")
                .env("all_proxy", "socks5://127.0.0.1:1")
                .env("ALL_PROXY", "socks5://127.0.0.1:1")
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped())
                .spawn()
                .expect("spawn helper script");
            {
                let stdin = child.stdin.as_mut().unwrap();
                stdin
                    .write_all(br#"{"session_id":"sess-42","cwd":"/tmp/my\"project/ZMemo"}"#)
                    .unwrap();
            }
            let out = child.wait_with_output().expect("wait helper script");
            assert!(out.status.success());
            assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "{}");

            let raw_http = rx
                .recv_timeout(std::time::Duration::from_secs(3))
                .expect("receive POST from helper script");
            let _ = server.join();
            assert!(
                raw_http.contains("POST /pet-hook "),
                "unexpected request: {raw_http}"
            );
            assert!(
                raw_http.to_ascii_lowercase().contains("x-zmemo-token: e2etok99"),
                "missing token header: {raw_http}"
            );
            let (_, body) = raw_http.split_once("\r\n\r\n").unwrap();
            let posted: Value = serde_json::from_str(body)
                .unwrap_or_else(|e| panic!("invalid JSON body `{body}`: {e}"));
            assert_eq!(posted["agentId"], "claude:sess-42");
            assert_eq!(posted["label"], "Claude·ZMemo");
            assert_eq!(posted["state"], "coding");

            // Second E2E test: conversation_id + workspace_roots + Chinese directory name
            let listener2 =
                std::net::TcpListener::bind(("127.0.0.1", 0)).expect("bind test listener 2");
            let port2 = listener2.local_addr().unwrap().port();
            sync_runtime_client_config_at(&t.env.app_data_dir, true, port2, "e2eTok99").unwrap();

            let (tx2, rx2) = std::sync::mpsc::channel::<String>();
            let server2 = std::thread::spawn(move || {
                if let Ok((mut stream, _)) = listener2.accept() {
                    let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(2)));
                    let mut buf = [0u8; 4096];
                    let n = std::io::Read::read(&mut stream, &mut buf).unwrap_or(0);
                    let req_str = String::from_utf8_lossy(&buf[..n]).into_owned();
                    let _ = stream.write_all(
                        b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}",
                    );
                    let _ = tx2.send(req_str);
                }
            });

            let mut child2 = std::process::Command::new(&sh_path)
                .args(["cursor", "coding", "cursor"])
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped())
                .spawn()
                .expect("spawn helper script 2");
            {
                let stdin = child2.stdin.as_mut().unwrap();
                stdin
                    .write_all(
                        r#"{"conversation_id":"conv-7","workspace_roots":["/tmp/个人项目"]}"#
                            .as_bytes(),
                    )
                    .unwrap();
            }
            let out2 = child2.wait_with_output().expect("wait helper script 2");
            assert!(out2.status.success());
            assert_eq!(
                String::from_utf8_lossy(&out2.stdout).trim(),
                r#"{"continue":true}"#
            );

            let raw_http2 = rx2
                .recv_timeout(std::time::Duration::from_secs(3))
                .expect("receive POST 2 from helper script");
            let _ = server2.join();
            let (_, body2) = raw_http2.split_once("\r\n\r\n").unwrap();
            let posted2: Value = serde_json::from_str(body2)
                .unwrap_or_else(|e| panic!("invalid JSON body2 `{body2}`: {e}"));
            assert_eq!(posted2["agentId"], "cursor:conv-7");
            assert_eq!(posted2["label"], "Cursor·个人项目");
            assert_eq!(posted2["state"], "coding");
        }

        #[cfg(target_os = "windows")]
        {
            assert!(cmd.starts_with('"'));
            assert!(cmd.contains("zmemo-agent-hook.cmd\" claude coding plain"));
        }

        // Verify both Unix & Windows script templates are properly structured on all platforms
        assert!(UNIX_HELPER_SCRIPT.contains("pet-hook-client.json"));
        assert!(UNIX_HELPER_SCRIPT.contains("--noproxy '*'"));
        assert!(UNIX_HELPER_SCRIPT.contains("--connect-timeout 0.15"));
        assert!(UNIX_HELPER_SCRIPT.contains("--max-time 0.35"));
        assert!(UNIX_HELPER_SCRIPT.contains("</dev/null >/dev/null 2>&1 || :"));
        assert!(!UNIX_HELPER_SCRIPT.contains("</dev/null >/dev/null 2>&1 &"));
        assert!(!UNIX_HELPER_SCRIPT.contains("python3"));
        assert!(!UNIX_HELPER_SCRIPT.contains("jq"));
        assert!(!UNIX_HELPER_SCRIPT.contains("osascript"));
        assert!(!UNIX_HELPER_SCRIPT.contains("lsof"));
        assert!(UNIX_HELPER_SCRIPT.contains("__CFBundleIdentifier"));
        assert!(UNIX_HELPER_SCRIPT.contains("TERM_PROGRAM"));
        assert!(UNIX_HELPER_SCRIPT.contains("sourceApp"));
        assert!(UNIX_HELPER_SCRIPT.contains("sourceBundleId"));
        assert!(UNIX_HELPER_SCRIPT.contains("sourceCwd"));
        assert!(UNIX_HELPER_SCRIPT.contains("sourcePid"));
        assert!(WIN_HELPER_CMD_SCRIPT.is_ascii());
        assert!(WIN_HELPER_PS1_SCRIPT.is_ascii());
        assert!(WIN_HELPER_CMD_SCRIPT.contains("-NoProfile -NonInteractive -NoLogo"));
        assert!(WIN_HELPER_CMD_SCRIPT.contains("-ExecutionPolicy Bypass"));
        assert!(WIN_HELPER_CMD_SCRIPT.contains("zmemo-agent-hook.ps1"));
        assert!(WIN_HELPER_PS1_SCRIPT.contains("pet-hook-client.json"));
        assert!(WIN_HELPER_PS1_SCRIPT.contains("X-ZMemo-Token"));
        assert!(WIN_HELPER_PS1_SCRIPT.contains("$req.Proxy = $null"));
        assert!(WIN_HELPER_PS1_SCRIPT.contains("$req.Timeout = 350"));
        assert!(WIN_HELPER_PS1_SCRIPT.contains("$req.ReadWriteTimeout = 350"));
        assert!(WIN_HELPER_PS1_SCRIPT.contains("char[] 65536"));
        assert!(WIN_HELPER_PS1_SCRIPT.contains("WT_SESSION"));
        assert!(WIN_HELPER_PS1_SCRIPT.contains("TERM_SESSION_ID"));
        assert!(WIN_HELPER_PS1_SCRIPT.contains("SHA256"));
        assert!(WIN_HELPER_PS1_SCRIPT.contains("Unescape-JsonStr"));
        assert!(WIN_HELPER_PS1_SCRIPT.contains("$chunk.IndexOf('\"', $pos)"));
        for meta_tok in [
            "sourceApp",
            "sourceBundleId",
            "sourceCwd",
            "sourcePid",
            "WindowsTerminal.exe",
            "Code.exe",
            "Cursor.exe",
            "WorkBuddy.exe",
            "Orca.exe",
        ] {
            assert!(
                WIN_HELPER_PS1_SCRIPT.contains(meta_tok),
                "Windows PS1 missing source metadata token {meta_tok}"
            );
        }
        for key_tok in [
            "\"session_id\"",
            "\"conversation_id\"",
            "\"conversationId\"",
            "\"cwd\"",
            "\"workspace_roots\"",
            "\"workspacePaths\"",
            "\"is_interrupt\"",
            "\"error\"",
        ] {
            assert!(
                WIN_HELPER_PS1_SCRIPT.contains(key_tok),
                "Windows PS1 missing streaming key {key_tok}"
            );
        }
        for mode_tok in ["cursor_perm", "agy_pretool", "agy_stop"] {
            assert!(
                WIN_HELPER_PS1_SCRIPT.contains(mode_tok),
                "Windows PS1 missing stdout mode {mode_tok}"
            );
        }
        for auto_tok in [
            "auto_claude_tool_fail",
            "auto_claude_notify",
            "auto_agy_stop",
            "auto_agy_posttool",
            "auto_cursor_stop",
            "auto_gemini_after",
            "auto_workbuddy_notify",
            "auto_workbuddy_stop",
        ] {
            assert!(
                WIN_HELPER_PS1_SCRIPT.contains(auto_tok),
                "Windows PS1 missing dynamic state handler {auto_tok}"
            );
        }
        assert!(
            !WIN_HELPER_PS1_SCRIPT.contains("$PID"),
            "Windows PS1 helper must never fall back to ephemeral $PID"
        );
        assert!(WIN_HELPER_PS1_SCRIPT.contains("[char]0x00B7"));
        assert!(WIN_HELPER_PS1_SCRIPT.contains("System.Text.Encoding]::UTF8"));
    }

    #[cfg(not(target_os = "windows"))]
    #[test]
    fn unix_helper_resolves_interrupts_errors_camel_case_and_large_payloads() {
        let t = TempEnvGuard::new("lifecycle-e2e");
        let sh_path = ensure_helper_scripts(&t.env.app_data_dir).unwrap();

        let run_case = |agent: &str,
                        state_arg: &str,
                        mode: &str,
                        stdin_json: &str,
                        expected_stdout: &str,
                        expect_post: bool|
         -> Option<Value> {
            let listener =
                std::net::TcpListener::bind(("127.0.0.1", 0)).expect("bind test listener");
            let port = listener.local_addr().unwrap().port();
            sync_runtime_client_config_at(&t.env.app_data_dir, true, port, "tokLife1").unwrap();
            listener.set_nonblocking(true).unwrap();

            let (tx, rx) = std::sync::mpsc::channel::<String>();
            let stop_server = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            let stop_server_bg = std::sync::Arc::clone(&stop_server);
            let server_budget_ms = if expect_post { 3500 } else { 500 };
            let server = std::thread::spawn(move || {
                let deadline = std::time::Instant::now()
                    + std::time::Duration::from_millis(server_budget_ms);
                while std::time::Instant::now() < deadline
                    && !stop_server_bg.load(std::sync::atomic::Ordering::Acquire)
                {
                    match listener.accept() {
                        Ok((mut stream, _)) => {
                            // On macOS/BSD, accepted sockets inherit O_NONBLOCK from a nonblocking listener.
                            // Switch back to blocking mode with a bounded read timeout before reading the HTTP request.
                            let _ = stream.set_nonblocking(false);
                            let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(2)));
                            let mut req_bytes = Vec::with_capacity(512);
                            let mut chunk = [0u8; 1024];
                            let mut expected_total: Option<usize> = None;
                            while req_bytes.len() < 8192 {
                                match std::io::Read::read(&mut stream, &mut chunk) {
                                    Ok(0) => break,
                                    Ok(n) => {
                                        req_bytes.extend_from_slice(&chunk[..n]);
                                        if expected_total.is_none() {
                                            if let Some(pos) =
                                                req_bytes.windows(4).position(|w| w == b"\r\n\r\n")
                                            {
                                                let hdr =
                                                    String::from_utf8_lossy(&req_bytes[..pos]);
                                                let cl = hdr
                                                    .lines()
                                                    .find_map(|line| {
                                                        let (k, v) = line.split_once(':')?;
                                                        if k.trim().eq_ignore_ascii_case(
                                                            "content-length",
                                                        ) {
                                                            v.trim().parse::<usize>().ok()
                                                        } else {
                                                            None
                                                        }
                                                    })
                                                    .unwrap_or(0);
                                                expected_total = Some(pos + 4 + cl);
                                            }
                                        }
                                        if let Some(total) = expected_total {
                                            if req_bytes.len() >= total {
                                                break;
                                            }
                                        }
                                    }
                                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {
                                        continue;
                                    }
                                    Err(_) => break,
                                }
                            }
                            let req_str = String::from_utf8_lossy(&req_bytes).into_owned();
                            let _ = stream.write_all(
                                b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}",
                            );
                            let _ = tx.send(req_str);
                            return;
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            std::thread::sleep(std::time::Duration::from_millis(5));
                        }
                        Err(_) => return,
                    }
                }
            });

            let spawn_helper_once = || {
                let mut child = std::process::Command::new(&sh_path)
                    .args([agent, state_arg, mode])
                    .stdin(std::process::Stdio::piped())
                    .stdout(std::process::Stdio::piped())
                    .stderr(std::process::Stdio::piped())
                    .spawn()
                    .expect("spawn helper script");
                {
                    let stdin = child.stdin.as_mut().unwrap();
                    stdin
                        .write_all(stdin_json.as_bytes())
                        .expect("write full stdin without EPIPE");
                }
                let out = child.wait_with_output().expect("wait helper script");
                assert!(
                    out.status.success(),
                    "helper failed for {agent}/{state_arg}: stderr={}",
                    String::from_utf8_lossy(&out.stderr)
                );
                assert_eq!(
                    String::from_utf8_lossy(&out.stdout).trim(),
                    expected_stdout,
                    "stdout mismatch for {agent}/{state_arg}/{mode}"
                );
            };

            spawn_helper_once();

            if expect_post {
                // Under heavy parallel cargo-test CPU contention on macOS, curl's strict 350ms
                // production fail-fast ceiling can occasionally abort on attempt 1; retry once
                // against the still-live listener without relaxing production timeouts.
                let raw_http = match rx.recv_timeout(std::time::Duration::from_millis(900)) {
                    Ok(req) => req,
                    Err(_) => {
                        spawn_helper_once();
                        rx.recv_timeout(std::time::Duration::from_secs(2))
                            .unwrap_or_else(|_| panic!("expected POST for {agent}/{state_arg}"))
                    }
                };
                stop_server.store(true, std::sync::atomic::Ordering::Release);
                let _ = server.join();
                let (_, body) = raw_http.split_once("\r\n\r\n").unwrap();
                let parsed: Value = serde_json::from_str(body)
                    .unwrap_or_else(|e| panic!("invalid JSON `{body}`: {e}"));
                Some(parsed)
            } else {
                let got = rx.recv_timeout(std::time::Duration::from_millis(350)).ok();
                stop_server.store(true, std::sync::atomic::Ordering::Release);
                let _ = server.join();
                assert!(
                    got.is_none(),
                    "expected NO POST for {agent}/{state_arg}, but got: {got:?}"
                );
                None
            }
        };

        // 1. Claude PostToolUseFailure: user interrupt vs genuine failure (ignoring nested tool_input)
        let cc_int = run_case(
            "claude",
            "auto_claude_tool_fail",
            "plain",
            r#"{"session_id":"cc-int","cwd":"/tmp/ZMemo","tool_input":{"command":"echo '{\"is_interrupt\":false}'"},"is_interrupt":true}"#,
            "{}",
            true,
        )
        .unwrap();
        assert_eq!(cc_int["agentId"], "claude:cc-int");
        assert_eq!(cc_int["state"], "idle");

        let cc_err = run_case(
            "claude",
            "auto_claude_tool_fail",
            "plain",
            r#"{"session_id":"cc-err","cwd":"/tmp/ZMemo","tool_input":{"is_interrupt":true},"is_interrupt":false}"#,
            "{}",
            true,
        )
        .unwrap();
        assert_eq!(cc_err["state"], "error");

        // 2. Claude Notification: permission_prompt -> needs_attention, idle_prompt -> idle, auth_success -> skip POST
        let cc_n_perm = run_case(
            "claude",
            "auto_claude_notify",
            "plain",
            r#"{"session_id":"cc-n1","cwd":"/tmp/ZMemo","notification_type":"permission_prompt"}"#,
            "{}",
            true,
        )
        .unwrap();
        assert_eq!(cc_n_perm["state"], "needs_attention");

        let cc_n_idle = run_case(
            "claude",
            "auto_claude_notify",
            "plain",
            r#"{"session_id":"cc-n1","cwd":"/tmp/ZMemo","notification_type":"idle_prompt"}"#,
            "{}",
            true,
        )
        .unwrap();
        assert_eq!(cc_n_idle["state"], "idle");

        run_case(
            "claude",
            "auto_claude_notify",
            "plain",
            r#"{"session_id":"cc-n1","cwd":"/tmp/ZMemo","notification_type":"auth_success"}"#,
            "{}",
            false,
        );

        // 3. Antigravity Stop: USER_CANCELED -> idle, ERROR -> error, NO_TOOL_CALL -> success (with camelCase fields & exact protojson stdout)
        let agy_cancel = run_case(
            "antigravity",
            "auto_agy_stop",
            "agy_stop",
            r#"{"executionNum":1,"terminationReason":"USER_CANCELED","error":"","conversationId":"ec33ebf9-0cba","workspacePaths":["/tmp/个人项目/ZMemo"]}"#,
            r#"{"decision":""}"#,
            true,
        )
        .unwrap();
        assert_eq!(agy_cancel["agentId"], "antigravity:ec33ebf9-0cba");
        assert_eq!(agy_cancel["label"], "AGY·ZMemo");
        assert_eq!(agy_cancel["state"], "idle");

        let agy_err = run_case(
            "antigravity",
            "auto_agy_stop",
            "agy_stop",
            r#"{"terminationReason":"ERROR","error":"boom","conversationId":"ec33ebf9-0cba","workspacePaths":["/tmp/ZMemo"]}"#,
            r#"{"decision":""}"#,
            true,
        )
        .unwrap();
        assert_eq!(agy_err["state"], "error");

        let agy_ok = run_case(
            "antigravity",
            "auto_agy_stop",
            "agy_stop",
            r#"{"terminationReason":"NO_TOOL_CALL","error":"","conversationId":"ec33ebf9-0cba","workspacePaths":["/tmp/ZMemo"]}"#,
            r#"{"decision":""}"#,
            true,
        )
        .unwrap();
        assert_eq!(agy_ok["state"], "success");

        // 4. Antigravity PreToolUse & PostToolUse (ignoring nested toolCall.args.error!)
        let agy_pre = run_case(
            "antigravity",
            "running",
            "agy_pretool",
            r#"{"toolCall":{"name":"run_command","args":{"CommandLine":"ls"}},"conversationId":"c-tool","cwd":"/tmp/ZMemo"}"#,
            r#"{"decision":"allow"}"#,
            true,
        )
        .unwrap();
        assert_eq!(agy_pre["state"], "running");

        let agy_post_ok = run_case(
            "antigravity",
            "auto_agy_posttool",
            "plain",
            r#"{"toolCall":{"name":"run_command","args":{"error":"nested_fake"}},"stepIdx":5,"error":"","conversationId":"c-tool","cwd":"/tmp/ZMemo"}"#,
            "{}",
            true,
        )
        .unwrap();
        assert_eq!(agy_post_ok["state"], "coding");

        let agy_post_err = run_case(
            "antigravity",
            "auto_agy_posttool",
            "plain",
            r#"{"toolCall":{"name":"run_command","args":{}},"stepIdx":5,"error":"exit status 1","conversationId":"c-tool","cwd":"/tmp/ZMemo"}"#,
            "{}",
            true,
        )
        .unwrap();
        assert_eq!(agy_post_err["state"], "error");

        // 5. Cursor stop (aborted/error/completed) + beforeShellExecution permission allow
        let cur_abort = run_case(
            "cursor",
            "auto_cursor_stop",
            "plain",
            r#"{"conversation_id":"cur-1","status":"aborted","workspace_roots":["/tmp/ZMemo"]}"#,
            "{}",
            true,
        )
        .unwrap();
        assert_eq!(cur_abort["agentId"], "cursor:cur-1");
        assert_eq!(cur_abort["state"], "idle");

        let cur_err = run_case(
            "cursor",
            "auto_cursor_stop",
            "plain",
            r#"{"conversation_id":"cur-1","status":"error","workspace_roots":["/tmp/ZMemo"]}"#,
            "{}",
            true,
        )
        .unwrap();
        assert_eq!(cur_err["state"], "error");

        let cur_ok = run_case(
            "cursor",
            "auto_cursor_stop",
            "plain",
            r#"{"conversation_id":"cur-1","status":"completed","workspace_roots":["/tmp/ZMemo"]}"#,
            "{}",
            true,
        )
        .unwrap();
        assert_eq!(cur_ok["state"], "success");

        let cur_shell = run_case(
            "cursor",
            "running",
            "cursor_perm",
            r#"{"conversation_id":"cur-1","workspace_roots":["/tmp/ZMemo"]}"#,
            r#"{"permission":"allow"}"#,
            true,
        )
        .unwrap();
        assert_eq!(cur_shell["state"], "running");

        // 6. Gemini CLI AfterAgent (cancelled / error / normal)
        let gem_cancel = run_case(
            "gemini_cli",
            "auto_gemini_after",
            "gemini",
            r#"{"session_id":"gem-1","cwd":"/tmp/ZMemo","reason":"cancelled"}"#,
            r#"{"decision":"allow"}"#,
            true,
        )
        .unwrap();
        assert_eq!(gem_cancel["state"], "idle");

        let gem_err = run_case(
            "gemini_cli",
            "auto_gemini_after",
            "gemini",
            r#"{"session_id":"gem-1","cwd":"/tmp/ZMemo","error":"quota"}"#,
            r#"{"decision":"allow"}"#,
            true,
        )
        .unwrap();
        assert_eq!(gem_err["state"], "error");

        let gem_ok = run_case(
            "gemini_cli",
            "auto_gemini_after",
            "gemini",
            r#"{"session_id":"gem-1","cwd":"/tmp/ZMemo","status":"completed","error":false}"#,
            r#"{"decision":"allow"}"#,
            true,
        )
        .unwrap();
        assert_eq!(gem_ok["state"], "success");

        let gem_obj_err = run_case(
            "gemini_cli",
            "auto_gemini_after",
            "gemini",
            r#"{"session_id":"gem-1","cwd":"/tmp/ZMemo","error":{"message":"rate limit"}}"#,
            r#"{"decision":"allow"}"#,
            true,
        )
        .unwrap();
        assert_eq!(gem_obj_err["state"], "error");

        // 7. Huge >600KB payload: must drain full pipe without EPIPE AND still read trailing conversationId & terminationReason
        let filler = "a".repeat(600_000);
        let huge_payload = format!(
            r#"{{"toolCall":{{"args":{{"Content":"{filler}"}}}},"terminationReason":"USER_CANCELED","conversationId":"big-tail-99","workspacePaths":["/tmp/BigProj"]}}"#
        );
        let huge_res = run_case(
            "antigravity",
            "auto_agy_stop",
            "agy_stop",
            &huge_payload,
            r#"{"decision":""}"#,
            true,
        )
        .unwrap();
        assert_eq!(huge_res["agentId"], "antigravity:big-tail-99");
        assert_eq!(huge_res["label"], "AGY·BigProj");
        assert_eq!(huge_res["state"], "idle");

        // 7b. Bug #2 regression: 700KB payload with `is_interrupt: true` in the MIDDLE (560KB + 140KB)
        // must NOT be dropped by chunk truncation!
        let mid_a = "z".repeat(560_000);
        let mid_b = "z".repeat(140_000);
        let huge_mid_payload = format!(
            r#"{{"session_id":"mid-700k","cwd":"/tmp/MidProj","a":"{mid_a}","is_interrupt":true,"b":"{mid_b}"}}"#
        );
        let huge_mid_res = run_case(
            "claude",
            "auto_claude_tool_fail",
            "plain",
            &huge_mid_payload,
            "{}",
            true,
        )
        .unwrap();
        assert_eq!(huge_mid_res["agentId"], "claude:mid-700k");
        assert_eq!(huge_mid_res["label"], "Claude·MidProj");
        assert_eq!(huge_mid_res["state"], "idle");

        // 7c. 64KB chunk-seam split across key name, `true` boolean, and escaped `\"` + nested fake keys!
        // Place `\"` right on byte 65536 (escaped quote split across chunk 1 & chunk 2),
        // split `"is_interrupt":true` across chunk 2 & chunk 3, and add nested `{"is_interrupt":false,"error":"fake"}`.
        let pad_seam1 = "x".repeat(65_500);
        let seam1_prefix = format!(r#"{{"session_id":"seam-1","a":"{pad_seam1}"#);
        let extra_to_65535 = 65_535usize.saturating_sub(seam1_prefix.len());
        let seam_quote_fill = "q".repeat(extra_to_65535);
        // Right after `\"` at 65535..65537, pad to split `true` across 131072 (chunk 2 -> chunk 3)
        let part2_head = format!(r#"{seam1_prefix}{seam_quote_fill}\"after","nested":{{"is_interrupt":false,"error":"fake"}},"b":""#);
        // Make `"is_interrupt":tr` end at byte 131072 so `ue` lands at start of chunk 3!
        let tail_key = r#"","is_interrupt":tr"#;
        let pad_seam2_len = 131_072usize.saturating_sub(part2_head.len() + tail_key.len());
        let pad_seam2 = "y".repeat(pad_seam2_len);
        let seam_payload = format!(
            r#"{part2_head}{pad_seam2}{tail_key}ue,"error":{{}},"cwd":"/tmp/SeamProj"}}"#
        );
        let seam_res = run_case(
            "claude",
            "auto_claude_tool_fail",
            "plain",
            &seam_payload,
            "{}",
            true,
        )
        .unwrap();
        assert_eq!(seam_res["agentId"], "claude:seam-1");
        assert_eq!(seam_res["label"], "Claude·SeamProj");
        assert_eq!(seam_res["state"], "idle");

        // 7d. Empty `"error":{}` + nested `"error":"fake"` must NOT trigger error state
        let empty_err_res = run_case(
            "antigravity",
            "auto_agy_posttool",
            "plain",
            r#"{"nested":{"error":"fake"},"error":{},"conversationId":"empty-err-1","cwd":"/tmp/ZMemo"}"#,
            "{}",
            true,
        )
        .unwrap();
        assert_eq!(empty_err_res["state"], "coding");

        // 7e. Nested `is_interrupt: true` inside >600KB payload must NOT falsely mark top-level as idle,
        // and key name `"is_interrupt"` split across the 64KB chunk seam MUST still parse!
        let nested_pad = "n".repeat(320_000);
        let nested_fake_interrupt = format!(
            r#"{{"session_id":"nest-1","cwd":"/tmp/ZMemo","a":"{nested_pad}","tool_input":{{"is_interrupt":true}},"b":"{nested_pad}"}}"#
        );
        let nested_res = run_case(
            "claude",
            "auto_claude_tool_fail",
            "plain",
            &nested_fake_interrupt,
            "{}",
            true,
        )
        .unwrap();
        assert_eq!(nested_res["state"], "error");

        let key_head = r#"{"session_id":"key-seam","a":""#;
        let split_key_prefix = r#"","is_int"#;
        let pad_key_len = 65_536usize.saturating_sub(key_head.len() + split_key_prefix.len());
        let pad_key = "k".repeat(pad_key_len);
        let key_seam_payload = format!(
            r#"{key_head}{pad_key}{split_key_prefix}errupt":true,"cwd":"/tmp/KeySeam"}}"#
        );
        let key_seam_res = run_case(
            "claude",
            "auto_claude_tool_fail",
            "plain",
            &key_seam_payload,
            "{}",
            true,
        )
        .unwrap();
        assert_eq!(key_seam_res["agentId"], "claude:key-seam");
        assert_eq!(key_seam_res["label"], "Claude·KeySeam");
        assert_eq!(key_seam_res["state"], "idle");

        // 8. WorkBuddy Notification & FinalStop dynamic state resolution
        let wb_input = run_case(
            "workbuddy",
            "auto_workbuddy_notify",
            "plain",
            r#"{"session_id":"wb-1","cwd":"/tmp/ZMemo","notification_type":"agent_needs_input"}"#,
            "{}",
            true,
        )
        .unwrap();
        assert_eq!(wb_input["agentId"], "workbuddy:wb-1");
        assert_eq!(wb_input["label"], "WorkBuddy·ZMemo");
        assert_eq!(wb_input["state"], "needs_attention");

        let wb_done = run_case(
            "workbuddy",
            "auto_workbuddy_notify",
            "plain",
            r#"{"session_id":"wb-1","cwd":"/tmp/ZMemo","notification_type":"agent_completed"}"#,
            "{}",
            true,
        )
        .unwrap();
        assert_eq!(wb_done["state"], "success");

        run_case(
            "workbuddy",
            "auto_workbuddy_notify",
            "plain",
            r#"{"session_id":"wb-1","cwd":"/tmp/ZMemo","notification_type":"auth_success"}"#,
            "{}",
            false,
        );

        let wb_cancel = run_case(
            "workbuddy",
            "auto_workbuddy_stop",
            "plain",
            r#"{"session_id":"wb-1","cwd":"/tmp/ZMemo","reason":"interrupted"}"#,
            "{}",
            true,
        )
        .unwrap();
        assert_eq!(wb_cancel["state"], "idle");

        let wb_ok = run_case(
            "workbuddy",
            "auto_workbuddy_stop",
            "plain",
            r#"{"session_id":"wb-1","cwd":"/tmp/ZMemo","reason":"completed"}"#,
            "{}",
            true,
        )
        .unwrap();
        assert_eq!(wb_ok["state"], "success");
    }

    #[test]
    fn antigravity_desktop_and_workbuddy_scan_and_toggle_preserve_existing_config() {
        let t = TempEnvGuard::new("agy-wb");
        // Antigravity Desktop/2.0 creates ~/.gemini/antigravity (NOT antigravity-cli!)
        // Must detect antigravity WITHOUT false-detecting gemini_cli!
        fs::create_dir_all(t.env.home_dir.join(".gemini").join("antigravity")).unwrap();
        let scanned_agy = scan_local_agents_in_env(&t.env);
        let ids_agy: Vec<&str> = scanned_agy.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(ids_agy, vec!["antigravity"]);

        // Also detect Antigravity via Windows app install path alone
        let mut t2 = TempEnvGuard::new("agy-win-app");
        let fake_agy_exe = t2.root.join("Antigravity.exe");
        fs::write(&fake_agy_exe, b"stub").unwrap();
        t2.env.extra_app_paths.push(fake_agy_exe);
        let scanned_win_agy = scan_local_agents_in_env(&t2.env);
        assert_eq!(
            scanned_win_agy.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(),
            vec!["antigravity"]
        );

        // WorkBuddy detection & non-destructive toggle preserving sandbox/claw/enabledPlugins
        let wb_dir = t.env.home_dir.join(".workbuddy");
        fs::create_dir_all(&wb_dir).unwrap();
        let wb_settings = wb_dir.join("settings.json");
        let wb_initial = json!({
            "sandbox": { "networkDenyAllMigrated": true },
            "claw": { "channels": { "wechatmp": {} } },
            "enabledPlugins": { "tencent-docs-plugin@workbuddy-builtin": true },
            "hooks": {
                "Stop": [
                    {
                        "hooks": [
                            { "type": "command", "command": "custom-wb-stop" }
                        ]
                    }
                ],
                "Interrupt": [
                    {
                        "hooks": [
                            { "type": "command", "command": "'/legacy/zmemo-agent-hook.sh' workbuddy idle plain", "async": true }
                        ]
                    }
                ],
                "SubagentStop": [
                    {
                        "hooks": [
                            { "type": "command", "command": "'/legacy/zmemo-agent-hook.sh' workbuddy coding plain", "async": true }
                        ]
                    }
                ]
            }
        });
        fs::write(&wb_settings, serde_json::to_string_pretty(&wb_initial).unwrap()).unwrap();

        let agents_on = toggle_agent_hook_in_env(&t.env, "workbuddy", true).unwrap();
        let wb = agents_on.iter().find(|a| a.id == "workbuddy").unwrap();
        assert!(wb.hook_enabled);
        assert_eq!(wb.config_path, "~/.workbuddy/settings.json");

        // Idempotent second enable
        toggle_agent_hook_in_env(&t.env, "workbuddy", true).unwrap();
        let wb_parsed: Value =
            serde_json::from_str(&fs::read_to_string(&wb_settings).unwrap()).unwrap();
        assert_eq!(wb_parsed["sandbox"], wb_initial["sandbox"]);
        assert_eq!(wb_parsed["claw"], wb_initial["claw"]);
        assert_eq!(wb_parsed["enabledPlugins"], wb_initial["enabledPlugins"]);
        // WorkBuddy schema must NOT include unsupported `Interrupt` or stale-resurrecting `SubagentStop`
        assert!(wb_parsed["hooks"].get("Interrupt").is_none());
        assert!(wb_parsed["hooks"].get("SubagentStop").is_none());
        for (ev, st, matcher, timeout_s, expect_async) in [
            ("SessionStart", "idle", None, 5u64, false),
            ("UserPromptSubmit", "coding", None, 5, true),
            ("PreToolUse", "running", Some("*"), 5, false),
            ("PostToolUse", "coding", Some("*"), 5, false),
            ("PostToolUseFailure", "auto_claude_tool_fail", Some("*"), 5, false),
            ("PermissionRequest", "needs_attention", Some("*"), 5, false),
            ("PermissionDenied", "coding", Some("*"), 5, false),
            ("Elicitation", "needs_attention", Some("*"), 5, false),
            ("ElicitationResult", "coding", Some("*"), 5, false),
            ("Notification", "auto_workbuddy_notify", None, 5, false),
            ("SubagentStart", "coding", None, 5, false),
            ("Stop", "success", None, 5, false),
            ("StopFailure", "error", None, 5, false),
            ("FinalStop", "auto_workbuddy_stop", None, 5, false),
            ("SessionEnd", "idle", None, 3, false),
        ] {
            let arr = wb_parsed["hooks"][ev]
                .as_array()
                .unwrap_or_else(|| panic!("missing WorkBuddy event {ev}"));
            let expected_len = if ev == "Stop" { 2 } else { 1 };
            assert_eq!(arr.len(), expected_len, "idempotency check for WorkBuddy {ev}");
            let zmemo_entry = arr
                .iter()
                .find(|entry| json_contains_zmemo_command(entry))
                .unwrap_or_else(|| panic!("missing ZMemo entry in WorkBuddy event {ev}"));
            assert_eq!(zmemo_entry.get("matcher").and_then(Value::as_str), matcher);
            let h = &zmemo_entry["hooks"][0];
            if expect_async {
                assert_eq!(h["async"], true, "WorkBuddy {ev} must be async");
            } else {
                assert!(
                    h.get("async").is_none(),
                    "WorkBuddy {ev} must be synchronous (omit async)"
                );
            }
            assert_eq!(h["timeout"], timeout_s);
            assert!(h["command"]
                .as_str()
                .unwrap()
                .ends_with(&format!(" workbuddy {st} plain")));
        }

        // Disable strips all 15 WorkBuddy ZMemo entries while preserving original keys & third-party Stop hook
        let agents_off = toggle_agent_hook_in_env(&t.env, "workbuddy", false).unwrap();
        assert!(!agents_off.iter().find(|a| a.id == "workbuddy").unwrap().hook_enabled);
        let wb_restored: Value =
            serde_json::from_str(&fs::read_to_string(&wb_settings).unwrap()).unwrap();
        assert_eq!(wb_restored["sandbox"], wb_initial["sandbox"]);
        assert_eq!(wb_restored["claw"], wb_initial["claw"]);
        assert_eq!(wb_restored["enabledPlugins"], wb_initial["enabledPlugins"]);
        assert_eq!(wb_restored["hooks"].as_object().unwrap().len(), 1);
        assert_eq!(
            wb_restored["hooks"]["Stop"][0]["hooks"][0]["command"],
            "custom-wb-stop"
        );
        assert!(wb_restored["hooks"].get("Interrupt").is_none());
        assert!(wb_restored["hooks"].get("SubagentStop").is_none());
    }

    #[test]
    fn sync_runtime_client_config_zero_ssd_wear() {
        let t = TempEnvGuard::new("zero-wear");
        let hooks_dir = t.env.app_data_dir.join(HOOKS_SUBDIR);
        let cfg_path = hooks_dir.join(CLIENT_CONFIG_FILE);

        // 1. Disabled & file absent -> ZERO disk writes (doesn't even create hooks/ dir)
        let wrote1 = sync_runtime_client_config_at(&t.env.app_data_dir, false, 47891, "").unwrap();
        assert!(!wrote1);
        assert!(!cfg_path.exists());
        assert!(!hooks_dir.exists());

        // 2. Enabled -> writes once
        let wrote2 =
            sync_runtime_client_config_at(&t.env.app_data_dir, true, 47891, "tok123").unwrap();
        assert!(wrote2);
        assert!(cfg_path.is_file());
        assert_eq!(
            fs::read_to_string(&cfg_path).unwrap(),
            r#"{"enabled":true,"port":47891,"token":"tok123"}"#
        );

        // 3. Same content -> ZERO disk writes
        let wrote3 =
            sync_runtime_client_config_at(&t.env.app_data_dir, true, 47891, "tok123").unwrap();
        assert!(!wrote3);

        // 4. Disabled when file exists -> updates to enabled:false once, then 0 writes on repeat
        let wrote4 =
            sync_runtime_client_config_at(&t.env.app_data_dir, false, 47891, "tok123").unwrap();
        assert!(wrote4);
        assert_eq!(
            fs::read_to_string(&cfg_path).unwrap(),
            r#"{"enabled":false,"port":47891,"token":"tok123"}"#
        );
        let wrote5 =
            sync_runtime_client_config_at(&t.env.app_data_dir, false, 47891, "tok123").unwrap();
        assert!(!wrote5);
    }

    #[test]
    fn codex_config_toml_handles_inline_tables_dotted_keys_quoted_headers_and_multiline_strings() {
        let t = TempEnvGuard::new("codex-toml-edge");
        let toml_path = t.root.join("config.toml");

        // 1a. Inline table without `hooks`: inserts `hooks = true` inside `{ ... }` (no duplicate `[features]`)
        fs::write(
            &toml_path,
            "model = \"o3\"\nfeatures = { shell_snapshot = true } # keep\n",
        )
        .unwrap();
        assert!(!codex_config_toml_has_hooks_enabled(&toml_path));
        assert!(ensure_codex_config_toml_hooks_enabled(&toml_path).unwrap());
        let text_1a = fs::read_to_string(&toml_path).unwrap();
        assert_eq!(
            text_1a,
            "model = \"o3\"\nfeatures = { shell_snapshot = true, hooks = true } # keep\n"
        );
        assert!(!text_1a.contains("[features]"));
        assert!(codex_config_toml_has_hooks_enabled(&toml_path));
        assert!(!ensure_codex_config_toml_hooks_enabled(&toml_path).unwrap());

        // 1b. Empty inline table `features = {}`
        fs::write(&toml_path, "features = {}\n").unwrap();
        assert!(ensure_codex_config_toml_hooks_enabled(&toml_path).unwrap());
        assert_eq!(
            fs::read_to_string(&toml_path).unwrap(),
            "features = { hooks = true }\n"
        );
        assert!(codex_config_toml_has_hooks_enabled(&toml_path));

        // 2a. Inline table with `hooks = false`: flips cleanly in place
        fs::write(
            &toml_path,
            "features = { a = \"x,y\", hooks = false, shell_snapshot = true } # inline\n",
        )
        .unwrap();
        assert!(!codex_config_toml_has_hooks_enabled(&toml_path));
        assert!(ensure_codex_config_toml_hooks_enabled(&toml_path).unwrap());
        let text_2a = fs::read_to_string(&toml_path).unwrap();
        assert_eq!(
            text_2a,
            "features = { a = \"x,y\", hooks = true, shell_snapshot = true } # inline\n"
        );
        assert!(codex_config_toml_has_hooks_enabled(&toml_path));
        assert!(!ensure_codex_config_toml_hooks_enabled(&toml_path).unwrap());

        // 2b. Multiline inline table: refuses destructively appending `[features]` and leaves file untouched
        let multiline_inline = "features = {\n  hooks = false\n}\n";
        fs::write(&toml_path, multiline_inline).unwrap();
        assert!(ensure_codex_config_toml_hooks_enabled(&toml_path).is_err());
        assert_eq!(fs::read_to_string(&toml_path).unwrap(), multiline_inline);

        // 3. Root-level dotted key `features.multi_agent = true` without `[features]` section:
        //    inserts `features.hooks = true` at root instead of illegal duplicate `[features]`.
        fs::write(
            &toml_path,
            "model = \"o3\"\nfeatures.multi_agent = true\n\n[ui]\ntheme = \"dark\"\n",
        )
        .unwrap();
        assert!(!codex_config_toml_has_hooks_enabled(&toml_path));
        assert!(ensure_codex_config_toml_hooks_enabled(&toml_path).unwrap());
        let text_3 = fs::read_to_string(&toml_path).unwrap();
        assert_eq!(
            text_3,
            "model = \"o3\"\nfeatures.multi_agent = true\nfeatures.hooks = true\n\n[ui]\ntheme = \"dark\"\n"
        );
        assert!(!text_3.contains("[features]"));
        assert!(codex_config_toml_has_hooks_enabled(&toml_path));
        assert!(!ensure_codex_config_toml_hooks_enabled(&toml_path).unwrap());

        // 4. Quoted section headers `["features"]` and `['features']`
        fs::write(&toml_path, "[\"features\"]\nother = 1\n").unwrap();
        assert!(!codex_config_toml_has_hooks_enabled(&toml_path));
        assert!(ensure_codex_config_toml_hooks_enabled(&toml_path).unwrap());
        assert_eq!(
            fs::read_to_string(&toml_path).unwrap(),
            "[\"features\"]\nhooks = true\nother = 1\n"
        );
        assert!(codex_config_toml_has_hooks_enabled(&toml_path));
        assert!(!ensure_codex_config_toml_hooks_enabled(&toml_path).unwrap());

        fs::write(&toml_path, "['features']\nhooks = false # single quoted\n").unwrap();
        assert!(!codex_config_toml_has_hooks_enabled(&toml_path));
        assert!(ensure_codex_config_toml_hooks_enabled(&toml_path).unwrap());
        assert_eq!(
            fs::read_to_string(&toml_path).unwrap(),
            "['features']\nhooks = true # single quoted\n"
        );
        assert!(codex_config_toml_has_hooks_enabled(&toml_path));

        // 5. Multiline strings (`"""` and `'''`) containing fake `[features]` / `hooks = ...`
        //    MUST NEVER be parsed as headers/keys or edited!
        let ml_false = "prompt = \"\"\"\n[features]\nhooks = false\n\"\"\"\n";
        fs::write(&toml_path, ml_false).unwrap();
        assert!(!codex_config_toml_has_hooks_enabled(&toml_path));
        assert!(ensure_codex_config_toml_hooks_enabled(&toml_path).unwrap());
        let text_5a = fs::read_to_string(&toml_path).unwrap();
        assert_eq!(
            text_5a,
            "prompt = \"\"\"\n[features]\nhooks = false\n\"\"\"\n\n[features]\nhooks = true\n"
        );
        assert!(codex_config_toml_has_hooks_enabled(&toml_path));
        assert!(!ensure_codex_config_toml_hooks_enabled(&toml_path).unwrap());

        let ml_true = "note = '''\n[features]\nhooks = true\n'''\n";
        fs::write(&toml_path, ml_true).unwrap();
        assert!(
            !codex_config_toml_has_hooks_enabled(&toml_path),
            "fake hooks = true inside multiline literal string must NOT count as enabled"
        );
        assert!(ensure_codex_config_toml_hooks_enabled(&toml_path).unwrap());
        assert_eq!(
            fs::read_to_string(&toml_path).unwrap(),
            "note = '''\n[features]\nhooks = true\n'''\n\n[features]\nhooks = true\n"
        );
        assert!(codex_config_toml_has_hooks_enabled(&toml_path));
    }

    #[test]
    fn startup_sync_upgrades_stale_claude_hooks_and_is_zero_write_when_clean() {
        // 0. When NO agents have ZMemo hooks enabled, startup sync performs 0 writes and
        //    never creates helper scripts or agent configs.
        let empty = TempEnvGuard::new("startup-sync-empty");
        fs::create_dir_all(empty.env.home_dir.join(".claude")).unwrap();
        assert_eq!(sync_enabled_agent_hooks_in_env(&empty.env), 0);
        assert!(!empty.env.app_data_dir.join(HOOKS_SUBDIR).exists());
        assert!(!empty.env.home_dir.join(".claude").join("settings.json").exists());

        // 1. Legacy Claude settings.json with old async Stop + Interrupt + SubagentStop + Orca hook
        let t = TempEnvGuard::new("startup-sync");
        let claude_path = t.env.home_dir.join(".claude").join("settings.json");
        fs::create_dir_all(claude_path.parent().unwrap()).unwrap();
        let legacy_claude = json!({
            "theme": "dark",
            "hooks": {
                "UserPromptSubmit": [
                    {
                        "hooks": [
                            {
                                "type": "command",
                                "command": "'/old/path/zmemo-agent-hook.sh' claude coding plain",
                                "timeout": 5,
                                "async": true
                            }
                        ]
                    }
                ],
                "PostToolUse": [
                    {
                        "matcher": "*",
                        "hooks": [
                            {
                                "type": "command",
                                "command": "'/old/path/zmemo-agent-hook.sh' claude coding plain",
                                "timeout": 5,
                                "async": true
                            }
                        ]
                    }
                ],
                "Stop": [
                    {
                        "hooks": [
                            {
                                "type": "command",
                                "command": "orca notify stop"
                            }
                        ]
                    },
                    {
                        "hooks": [
                            {
                                "type": "command",
                                "command": "'/old/path/zmemo-agent-hook.sh' claude success plain",
                                "timeout": 5,
                                "async": true
                            }
                        ]
                    }
                ],
                "Interrupt": [
                    {
                        "hooks": [
                            {
                                "type": "command",
                                "command": "'/old/path/zmemo-agent-hook.sh' claude idle plain",
                                "timeout": 3,
                                "async": true
                            }
                        ]
                    }
                ],
                "SubagentStop": [
                    {
                        "hooks": [
                            {
                                "type": "command",
                                "command": "'/old/path/zmemo-agent-hook.sh' claude coding plain",
                                "timeout": 5,
                                "async": true
                            }
                        ]
                    }
                ]
            }
        });
        fs::write(
            &claude_path,
            serde_json::to_string_pretty(&legacy_claude).unwrap(),
        )
        .unwrap();

        // Disabled / unconfigured / corrupt agents MUST NEVER be touched by startup sync
        let cursor_path = t.env.home_dir.join(".cursor").join("hooks.json");
        fs::create_dir_all(cursor_path.parent().unwrap()).unwrap();
        let cursor_raw = "{\"version\":1,\"hooks\":{\"stop\":[{\"command\":\"other-cursor-hook\"}]}}";
        fs::write(&cursor_path, cursor_raw).unwrap();

        let codex_path = t.env.home_dir.join(".codex").join("hooks.json");
        fs::create_dir_all(codex_path.parent().unwrap()).unwrap();
        let codex_corrupt = "{ broken json,,,";
        fs::write(&codex_path, codex_corrupt).unwrap();

        fs::create_dir_all(t.env.home_dir.join(".workbuddy")).unwrap();
        let workbuddy_path = t.env.home_dir.join(".workbuddy").join("settings.json");

        // First startup sync upgrades helper script(s) + Claude settings.json
        let first_modified = sync_enabled_agent_hooks_in_env(&t.env);
        assert!(
            first_modified >= 2,
            "expected helper script(s) and Claude settings.json to be upgraded, got {first_modified}"
        );

        let upgraded: Value =
            serde_json::from_str(&fs::read_to_string(&claude_path).unwrap()).unwrap();
        assert_eq!(upgraded["theme"], "dark");
        assert!(
            upgraded["hooks"].get("Interrupt").is_none(),
            "old ZMemo Interrupt must be stripped on startup sync"
        );
        assert!(
            upgraded["hooks"].get("SubagentStop").is_none(),
            "old ZMemo SubagentStop must be stripped on startup sync"
        );

        // Orca hook preserved and ZMemo Stop hook is now synchronous
        let stop_entries = upgraded["hooks"]["Stop"].as_array().unwrap();
        assert_eq!(stop_entries.len(), 2);
        assert_eq!(stop_entries[0]["hooks"][0]["command"], "orca notify stop");
        let zmemo_stop = &stop_entries[1]["hooks"][0];
        assert!(zmemo_stop["command"]
            .as_str()
            .unwrap()
            .ends_with(" claude success plain"));
        assert!(
            zmemo_stop.get("async").is_none(),
            "upgraded Stop hook must be synchronous (omit async)"
        );

        // UserPromptSubmit stays async: true; PostToolUse & SessionEnd become synchronous
        let ups_hook = &upgraded["hooks"]["UserPromptSubmit"][0]["hooks"][0];
        assert_eq!(ups_hook["async"], true);
        let post_tool_hook = &upgraded["hooks"]["PostToolUse"][0]["hooks"][0];
        assert!(post_tool_hook.get("async").is_none());
        let session_end_hook = &upgraded["hooks"]["SessionEnd"][0]["hooks"][0];
        assert!(session_end_hook.get("async").is_none());
        assert_eq!(session_end_hook["timeout"], 3);

        // 2. Second startup sync must perform ZERO disk writes (0 files modified)
        let second_modified = sync_enabled_agent_hooks_in_env(&t.env);
        assert_eq!(
            second_modified, 0,
            "repeated startup sync must perform 0 disk writes when configs are clean"
        );

        // 3. Disabled / unconfigured / corrupt agents were NEVER touched
        assert_eq!(fs::read_to_string(&cursor_path).unwrap(), cursor_raw);
        assert_eq!(fs::read_to_string(&codex_path).unwrap(), codex_corrupt);
        assert!(!workbuddy_path.exists());
        assert!(!t
            .env
            .home_dir
            .join(".gemini")
            .join("config")
            .join("hooks.json")
            .exists());
        assert!(!t
            .env
            .home_dir
            .join(".gemini")
            .join("settings.json")
            .exists());
    }

    #[test]
    fn workbuddy_windows_hook_avoids_pwsh_enoent_and_self_heals() {
        let t = TempEnvGuard::new("wb-pwsh-guard");

        // 1. Empty PATH -> no pwsh
        assert!(!has_real_pwsh_in_dirs(&[]));

        // 2. Microsoft Store WindowsApps alias must NOT count as real pwsh
        let store_dir = t.root.join("Microsoft").join("WindowsApps");
        fs::create_dir_all(&store_dir).unwrap();
        fs::write(store_dir.join("pwsh.exe"), b"alias").unwrap();
        assert!(
            !has_real_pwsh_in_dirs(std::slice::from_ref(&store_dir)),
            "WindowsApps pwsh.exe alias must be ignored to prevent Node spawn ENOENT"
        );

        // 3. Genuine PowerShell 7 MSI install in PATH -> recognized cleanly
        let ps7_dir = t.root.join("PowerShell").join("7");
        fs::create_dir_all(&ps7_dir).unwrap();
        fs::write(ps7_dir.join("pwsh.exe"), b"exe").unwrap();
        assert!(has_real_pwsh_in_dirs(&[store_dir, ps7_dir]));

        // 4. Hook builder omits `"shell": "powershell"` when pwsh is absent, and emits it only when present
        let fake_script = Path::new("C:\\Users\\Admin\\AppData\\Roaming\\com.zmemo.desktop\\hooks\\zmemo-agent-hook.cmd");
        let item_no_pwsh = build_workbuddy_hook_item(fake_script, "coding", 5, true, false);
        assert!(
            item_no_pwsh.get("shell").is_none(),
            "WorkBuddy hook must omit shell=powershell when pwsh is absent"
        );
        assert_eq!(item_no_pwsh["async"], true);
        assert!(
            !item_no_pwsh["command"].as_str().unwrap().starts_with("& '"),
            "fallback command must not use PowerShell call operator `&`"
        );

        let item_with_pwsh = build_workbuddy_hook_item(fake_script, "coding", 5, false, true);
        assert_eq!(item_with_pwsh["shell"], "powershell");
        assert!(item_with_pwsh.get("async").is_none());
        assert!(item_with_pwsh["command"].as_str().unwrap().starts_with("& '"));

        // 5. Startup sync self-heals a previously broken `"shell": "powershell"` WorkBuddy config
        let wb_path = AgentKind::WorkBuddy.config_path(&t.env.home_dir);
        fs::create_dir_all(wb_path.parent().unwrap()).unwrap();
        let broken = json!({
            "hooks": {
                "UserPromptSubmit": [{
                    "hooks": [{
                        "type": "command",
                        "command": "& 'C:\\Users\\Admin\\AppData\\Roaming\\com.zmemo.desktop\\hooks\\zmemo-agent-hook.cmd' workbuddy coding plain",
                        "shell": "powershell",
                        "timeout": 5,
                        "async": true
                    }]
                }]
            }
        });
        fs::write(&wb_path, serde_json::to_string_pretty(&broken).unwrap()).unwrap();

        let modified = sync_enabled_agent_hooks_in_env(&t.env);
        assert!(modified >= 1, "startup sync must rewrite stale WorkBuddy hook config");
        let healed: Value =
            serde_json::from_str(&fs::read_to_string(&wb_path).unwrap()).unwrap();
        let ups = &healed["hooks"]["UserPromptSubmit"][0]["hooks"][0];
        assert!(
            ups.get("shell").is_none(),
            "healed WorkBuddy config must no longer force shell=powershell when pwsh is absent"
        );
    }

    #[cfg(not(target_os = "windows"))]
    #[test]
    fn unix_helper_reports_lightweight_source_metadata_for_terminals_ides_and_orca() {
        let t = TempEnvGuard::new("source-meta-e2e");
        let sh_path = ensure_helper_scripts(&t.env.app_data_dir).unwrap();

        let run_with_env = |agent: &str,
                            state_arg: &str,
                            stdin_json: &str,
                            envs: &[(&str, &str)]|
         -> Value {
            let listener =
                std::net::TcpListener::bind(("127.0.0.1", 0)).expect("bind test listener");
            let port = listener.local_addr().unwrap().port();
            sync_runtime_client_config_at(&t.env.app_data_dir, true, port, "tokMeta1").unwrap();
            listener.set_nonblocking(true).unwrap();

            let (tx, rx) = std::sync::mpsc::channel::<String>();
            let server = std::thread::spawn(move || {
                let deadline =
                    std::time::Instant::now() + std::time::Duration::from_millis(3000);
                while std::time::Instant::now() < deadline {
                    match listener.accept() {
                        Ok((mut stream, _)) => {
                            let _ = stream.set_nonblocking(false);
                            let _ =
                                stream.set_read_timeout(Some(std::time::Duration::from_secs(2)));
                            let mut buf = Vec::with_capacity(512);
                            let mut chunk = [0u8; 1024];
                            let mut expected_total: Option<usize> = None;
                            while buf.len() < 8192 {
                                match std::io::Read::read(&mut stream, &mut chunk) {
                                    Ok(0) => break,
                                    Ok(n) => {
                                        buf.extend_from_slice(&chunk[..n]);
                                        if expected_total.is_none() {
                                            if let Some(pos) =
                                                buf.windows(4).position(|w| w == b"\r\n\r\n")
                                            {
                                                let hdr = String::from_utf8_lossy(&buf[..pos]);
                                                let cl = hdr
                                                    .lines()
                                                    .find_map(|line| {
                                                        let (k, v) = line.split_once(':')?;
                                                        if k.trim()
                                                            .eq_ignore_ascii_case("content-length")
                                                        {
                                                            v.trim().parse::<usize>().ok()
                                                        } else {
                                                            None
                                                        }
                                                    })
                                                    .unwrap_or(0);
                                                expected_total = Some(pos + 4 + cl);
                                            }
                                        }
                                        if let Some(total) = expected_total {
                                            if buf.len() >= total {
                                                break;
                                            }
                                        }
                                    }
                                    Err(_) => break,
                                }
                            }
                            let _ = std::io::Write::write_all(
                                &mut stream,
                                b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}",
                            );
                            let raw = String::from_utf8_lossy(&buf).into_owned();
                            let body = raw
                                .split_once("\r\n\r\n")
                                .map(|(_, b)| b.to_string())
                                .unwrap_or_default();
                            let _ = tx.send(body);
                            return;
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            std::thread::sleep(std::time::Duration::from_millis(10));
                        }
                        Err(_) => break,
                    }
                }
            });

            let mut cmd = std::process::Command::new("/bin/sh");
            cmd.arg(&sh_path)
                .arg(agent)
                .arg(state_arg)
                .arg("plain")
                .env_remove("TERM_PROGRAM")
                .env_remove("__CFBundleIdentifier")
                .env_remove("ORCA_PANE_KEY")
                .env_remove("ORCA_CLI_COMMAND")
                .env_remove("CURSOR_TRACE_ID")
                .env_remove("CURSOR_AGENT")
                .env_remove("ANTIGRAVITY_AGENT")
                .env_remove("ANTIGRAVITY_CLI")
                .env_remove("ANTIGRAVITY_HOME")
                .env_remove("ANTIGRAVITY_EDITOR")
                .env_remove("ANTIGRAVITY_SESSION_ID")
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::null());
            for (k, v) in envs {
                cmd.env(k, v);
            }

            let mut child = cmd.spawn().expect("spawn unix hook helper");
            if let Some(mut stdin) = child.stdin.take() {
                let _ = std::io::Write::write_all(&mut stdin, stdin_json.as_bytes());
            }
            let out = child.wait_with_output().expect("wait hook helper");
            assert!(out.status.success());

            let body = rx
                .recv_timeout(std::time::Duration::from_secs(3))
                .expect("expected POST body from unix hook helper");
            let _ = server.join();
            assert!(
                body.len() <= crate::window::pet_hook::MAX_HTTP_BODY_BYTES,
                "payload must stay well below MAX_HTTP_BODY_BYTES"
            );
            serde_json::from_str(&body)
                .unwrap_or_else(|e| panic!("invalid JSON body `{body}`: {e}"))
        };

        // Case 1: iTerm2 via TERM_PROGRAM + cwd with quotes/Chinese
        let p1 = run_with_env(
            "claude",
            "coding",
            r#"{"session_id":"s1","cwd":"/Users/zy/项目 \"A\"/ZMemo"}"#,
            &[("TERM_PROGRAM", "iTerm.app")],
        );
        assert_eq!(p1["agentId"], "claude:s1");
        assert_eq!(p1["sourceApp"], "iTerm2");
        assert_eq!(p1["sourceBundleId"], "com.googlecode.iterm2");
        assert_eq!(p1["sourceCwd"], "/Users/zy/项目 \"A\"/ZMemo");
        assert!(p1["sourcePid"].as_u64().unwrap_or(0) > 0);

        // Case 2: __CFBundleIdentifier takes priority as exact bundleId; Cursor inside vscode TERM_PROGRAM
        let p2 = run_with_env(
            "codex",
            "running",
            r#"{"session_id":"s2","cwd":"/Users/zy/ZMemo"}"#,
            &[
                ("TERM_PROGRAM", "vscode"),
                ("CURSOR_TRACE_ID", "trace-123"),
                ("__CFBundleIdentifier", "com.todesktop.230313mzl4w4u92"),
            ],
        );
        assert_eq!(p2["sourceApp"], "Cursor");
        assert_eq!(p2["sourceBundleId"], "com.todesktop.230313mzl4w4u92");

        // Case 3: ORCA_PANE_KEY without specific IDE bundleId tags sourceApp as Orca + real bundle ID
        let p3 = run_with_env(
            "claude",
            "thinking",
            r#"{"session_id":"s3","cwd":"/Users/zy/ZMemo"}"#,
            &[("ORCA_PANE_KEY", "pane-42")],
        );
        assert_eq!(p3["sourceApp"], "Orca");
        assert_eq!(p3["sourceBundleId"], "com.stablyai.orca");
        assert_eq!(p3["sourceCwd"], "/Users/zy/ZMemo");

        // Case 4: GUI IDE agent (cursor / antigravity / workbuddy) gets default sourceApp & bundleId when env is bare
        let p4 = run_with_env(
            "antigravity",
            "coding",
            r#"{"conversationId":"conv-1","workspacePaths":["/Users/zy/ZMemo"]}"#,
            &[],
        );
        assert_eq!(p4["agentId"], "antigravity:conv-1");
        assert_eq!(p4["sourceApp"], "Antigravity");
        assert_eq!(p4["sourceBundleId"], "com.google.antigravity");
        assert_eq!(p4["sourceCwd"], "/Users/zy/ZMemo");

        // Case 5: WorkBuddy bare env gets real macOS bundle ID `com.tencent.workbuddy.mac`
        let p5 = run_with_env(
            "workbuddy",
            "coding",
            r#"{"session_id":"wb-1","cwd":"/Users/zy/ZMemo"}"#,
            &[],
        );
        assert_eq!(p5["agentId"], "workbuddy:wb-1");
        assert_eq!(p5["sourceApp"], "WorkBuddy");
        assert_eq!(p5["sourceBundleId"], "com.tencent.workbuddy.mac");

        // Case 6: __CFBundleIdentifier with real Orca & WorkBuddy bundle IDs resolves sourceApp cleanly
        let p6 = run_with_env(
            "codex",
            "coding",
            r#"{"session_id":"s6","cwd":"/Users/zy/ZMemo"}"#,
            &[("__CFBundleIdentifier", "com.stablyai.orca")],
        );
        assert_eq!(p6["sourceApp"], "Orca");
        assert_eq!(p6["sourceBundleId"], "com.stablyai.orca");

        let p7 = run_with_env(
            "claude",
            "coding",
            r#"{"session_id":"s7","cwd":"/Users/zy/ZMemo"}"#,
            &[("__CFBundleIdentifier", "com.tencent.workbuddy.mac")],
        );
        assert_eq!(p7["sourceApp"], "WorkBuddy");
        assert_eq!(p7["sourceBundleId"], "com.tencent.workbuddy.mac");
    }
}
