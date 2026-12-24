use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use tauri::{AppHandle, Emitter, Manager, Url};
use tauri_plugin_updater::UpdaterExt;

use crate::db::{
    normalize_update_mirror_url, UpdateCheckResultDto, UpdateProgressPayload,
};
use crate::diagnostics;
use crate::state::AppState;

pub const EVENT_UPDATE_PROGRESS: &str = "zmemo://update-progress";

const CANONICAL_RELEASES_PREFIX: &str = "https://github.com/zycl12138/ZMemo-releases/";
const CANONICAL_LATEST_MANIFEST_URL: &str =
    "https://github.com/zycl12138/ZMemo-releases/releases/latest/download/latest.json";

const BUILTIN_MIRRORS: &[(&str, &str)] = &[
    ("gh-proxy.com", "https://gh-proxy.com/"),
    ("hk.gh-proxy.com", "https://hk.gh-proxy.com/"),
    ("ghproxy.net", "https://ghproxy.net/"),
];

const DIRECT_LABEL: &str = "GitHub 直连";
const CHECK_TIMEOUT: Duration = Duration::from_secs(10);
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(120);

#[derive(Debug, Clone, PartialEq, Eq)]
struct UpdateSource {
    label: String,
    mirror_prefix: Option<String>,
}

impl UpdateSource {
    fn direct() -> Self {
        Self {
            label: DIRECT_LABEL.to_string(),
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

fn read_mirror_settings(app: &AppHandle) -> (String, String) {
    app.try_state::<AppState>()
        .and_then(|st| st.repo.get_settings().ok())
        .map(|s| (s.update_mirror_mode, s.update_mirror_url))
        .unwrap_or_else(|| ("auto".to_string(), String::new()))
}

fn custom_source_label(normalized_prefix: &str) -> String {
    Url::parse(normalized_prefix)
        .ok()
        .and_then(|u| u.host_str().map(|h| format!("自定义镜像 ({h})")))
        .unwrap_or_else(|| "自定义镜像".to_string())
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

/// Rewrite a canonical `ZMemo-releases` GitHub URL with an optional HTTPS mirror prefix.
/// URLs outside `CANONICAL_RELEASES_PREFIX` are never blindly prefixed.
fn rewrite_release_url(canonical_url: &str, mirror_prefix: Option<&str>) -> Result<Url, String> {
    let parsed_canonical = Url::parse(canonical_url)
        .map_err(|e| format!("invalid canonical update URL: {e}"))?;
    if parsed_canonical.scheme() != "https" {
        return Err("canonical update URL must use https".to_string());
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

fn is_manifest_not_found_error(err_str: &str) -> bool {
    let lower = err_str.to_ascii_lowercase();
    lower.contains("404") || lower.contains("not found") || lower.contains("valid release json")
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
    let mut last_err_msg = String::new();

    for source in &sources {
        let endpoint_url = match rewrite_release_url(
            CANONICAL_LATEST_MANIFEST_URL,
            source.mirror_prefix.as_deref(),
        ) {
            Ok(u) => u,
            Err(err) => {
                diagnostics::record_log(
                    "WARN",
                    "updater",
                    format!("skipping invalid endpoint for {}: {err}", source.label),
                );
                last_err_msg = err;
                continue;
            }
        };

        let updater = match app
            .updater_builder()
            .endpoints(vec![endpoint_url])
            .and_then(|builder| builder.timeout(CHECK_TIMEOUT).build())
        {
            Ok(u) => u,
            Err(err) => {
                let msg = err.to_string();
                diagnostics::record_log(
                    "WARN",
                    "updater",
                    format!("updater init failed for {}: {msg}", source.label),
                );
                last_err_msg = msg;
                continue;
            }
        };

        match updater.check().await {
            Ok(Some(update)) => {
                remember_working_source(source);
                let new_version = update.version.clone();
                let date = update.date.map(|d| d.to_string());
                let body = update.body.clone();
                diagnostics::record_log(
                    "INFO",
                    "updater",
                    format!(
                        "update available via {}: {current_version} -> {new_version}",
                        source.label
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
                remember_working_source(source);
                diagnostics::record_log(
                    "INFO",
                    "updater",
                    format!("application is up to date (via {})", source.label),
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
                if source.is_direct() && is_manifest_not_found_error(&err_str) {
                    direct_not_found = true;
                }
                diagnostics::record_log(
                    "WARN",
                    "updater",
                    format!("update check via {} failed: {err_str}", source.label),
                );
                last_err_msg = err_str;
            }
        }
    }

    if direct_not_found {
        diagnostics::record_log(
            "INFO",
            "updater",
            format!("no published release manifest yet: {last_err_msg}"),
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
pub async fn install_update(app: AppHandle) -> Result<(), String> {
    let (mirror_mode, mirror_url) = read_mirror_settings(&app);
    let preferred = read_last_working_source();
    let check_sources = build_update_sources(&mirror_mode, &mirror_url, preferred.as_ref(), true);

    let mut resolved_update = None;
    let mut matched_source = None;
    let mut check_succeeded_none = false;
    let mut last_check_err = String::new();

    for source in &check_sources {
        let endpoint_url = match rewrite_release_url(
            CANONICAL_LATEST_MANIFEST_URL,
            source.mirror_prefix.as_deref(),
        ) {
            Ok(u) => u,
            Err(err) => {
                last_check_err = err;
                continue;
            }
        };

        let updater = match app
            .updater_builder()
            .endpoints(vec![endpoint_url])
            .and_then(|builder| builder.timeout(CHECK_TIMEOUT).build())
        {
            Ok(u) => u,
            Err(err) => {
                last_check_err = err.to_string();
                continue;
            }
        };

        match updater.check().await {
            Ok(Some(update)) => {
                remember_working_source(source);
                resolved_update = Some(update);
                matched_source = Some(source.clone());
                break;
            }
            Ok(None) => {
                remember_working_source(source);
                check_succeeded_none = true;
                break;
            }
            Err(err) => {
                let err_str = err.to_string();
                diagnostics::record_log(
                    "WARN",
                    "updater",
                    format!(
                        "pre-install update check via {} failed: {err_str}",
                        source.label
                    ),
                );
                last_check_err = err_str;
            }
        }
    }

    if check_succeeded_none {
        return Err("当前已是最新版本，无需更新".to_string());
    }

    let Some(update) = resolved_update else {
        return Err(format!("安装前重新检查更新失败: {last_check_err}"));
    };

    let canonical_download_url = update.download_url.to_string();
    let mut download_sources = build_update_sources(
        &mirror_mode,
        &mirror_url,
        matched_source.as_ref(),
        false,
    );
    // Always try the source that just delivered `latest.json` first for downloading the bundle.
    if let Some(ref matched) = matched_source {
        if let Some(idx) = download_sources
            .iter()
            .position(|item| item.mirror_prefix == matched.mirror_prefix)
        {
            if idx > 0 {
                let chosen = download_sources.remove(idx);
                download_sources.insert(0, chosen);
            }
        }
    }

    let mut verified_bytes: Option<Vec<u8>> = None;
    let mut last_download_err = String::new();

    for dl_source in &download_sources {
        let rewritten_url = match rewrite_release_url(
            &canonical_download_url,
            dl_source.mirror_prefix.as_deref(),
        ) {
            Ok(u) => u,
            Err(err) => {
                last_download_err = err;
                continue;
            }
        };

        diagnostics::record_log(
            "INFO",
            "updater",
            format!("downloading update v{} via {}", update.version, dl_source.label),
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

        let mut candidate = update.clone();
        candidate.download_url = rewritten_url;
        candidate.timeout = Some(DOWNLOAD_TIMEOUT);

        let downloaded_acc = Arc::new(AtomicU64::new(0));
        let last_pct = Arc::new(AtomicU64::new(u64::MAX));
        let progress_app = app.clone();
        let downloaded_for_cb = Arc::clone(&downloaded_acc);
        let last_pct_for_cb = Arc::clone(&last_pct);

        // `candidate.download` streams the artifact AND verifies its Minisign signature
        // against the embedded `pubkey` before returning `Ok(bytes)`.
        match candidate
            .download(
                move |chunk_len, content_len| {
                    let total_done = downloaded_for_cb
                        .fetch_add(chunk_len as u64, Ordering::Relaxed)
                        .saturating_add(chunk_len as u64);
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
        {
            Ok(bytes) => {
                remember_working_source(dl_source);
                diagnostics::record_log(
                    "INFO",
                    "updater",
                    format!(
                        "update v{} downloaded and signature-verified via {} ({} bytes)",
                        update.version,
                        dl_source.label,
                        bytes.len()
                    ),
                );
                verified_bytes = Some(bytes);
                break;
            }
            Err(err) => {
                let msg = err.to_string();
                diagnostics::record_log(
                    "WARN",
                    "updater",
                    format!(
                        "download/verify via {} failed: {msg}; trying next source",
                        dl_source.label
                    ),
                );
                last_download_err = msg;
            }
        }
    }

    let Some(bytes) = verified_bytes else {
        let msg = format!("下载或校验更新失败（所有源均失败）: {last_download_err}");
        diagnostics::record_log("ERROR", "updater", &msg);
        return Err(msg);
    };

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
        let msg = format!("install update failed: {e}");
        diagnostics::record_log("ERROR", "updater", &msg);
        msg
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

        // Auto mode promotes previously working mirror to index 0
        let pref = UpdateSource {
            label: "ghproxy.net".to_string(),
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

        // Custom mode: custom prefix stays strictly first, deduplicated against built-ins, with fallback
        let custom = build_update_sources("custom", "https://my.mirror.test/gh", Some(&pref), true);
        assert_eq!(
            custom[0].mirror_prefix.as_deref(),
            Some("https://my.mirror.test/gh/")
        );
        assert_eq!(custom[0].label, "自定义镜像 (my.mirror.test)");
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
}
