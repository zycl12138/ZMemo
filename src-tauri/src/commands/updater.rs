use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use tauri::{AppHandle, Emitter};
use tauri_plugin_updater::UpdaterExt;

use crate::db::{UpdateCheckResultDto, UpdateProgressPayload};
use crate::diagnostics;

pub const EVENT_UPDATE_PROGRESS: &str = "zmemo://update-progress";

#[tauri::command]
pub fn get_app_version(app: AppHandle) -> String {
    app.package_info().version.to_string()
}

#[tauri::command]
pub async fn check_for_update(app: AppHandle) -> Result<UpdateCheckResultDto, String> {
    let current_version = app.package_info().version.to_string();
    diagnostics::record_log(
        "INFO",
        "updater",
        format!("checking for updates (current={current_version})"),
    );

    let updater = match app.updater() {
        Ok(u) => u,
        Err(err) => {
            diagnostics::record_log("WARN", "updater", format!("updater init failed: {err}"));
            return Ok(UpdateCheckResultDto {
                current_version,
                available: false,
                version: None,
                date: None,
                body: None,
                error: Some("更新组件初始化失败，请导出诊断日志排查".to_string()),
            });
        }
    };

    match updater.check().await {
        Ok(Some(update)) => {
            let new_version = update.version.clone();
            let date = update.date.map(|d| d.to_string());
            let body = update.body.clone();
            diagnostics::record_log(
                "INFO",
                "updater",
                format!("update available: {current_version} -> {new_version}"),
            );
            Ok(UpdateCheckResultDto {
                current_version,
                available: true,
                version: Some(new_version),
                date,
                body,
                error: None,
            })
        }
        Ok(None) => {
            diagnostics::record_log("INFO", "updater", "application is up to date");
            Ok(UpdateCheckResultDto {
                current_version,
                available: false,
                version: None,
                date: None,
                body: None,
                error: None,
            })
        }
        Err(err) => {
            let err_str = err.to_string();
            let lower = err_str.to_ascii_lowercase();
            // Before the very first GitHub Release is published, /releases/latest/download/latest.json
            // returns 404. Treat that gracefully as up-to-date rather than a scary failure.
            if lower.contains("404") || lower.contains("not found") || lower.contains("valid release json") {
                diagnostics::record_log(
                    "INFO",
                    "updater",
                    format!("no published release manifest yet: {err_str}"),
                );
                return Ok(UpdateCheckResultDto {
                    current_version,
                    available: false,
                    version: None,
                    date: None,
                    body: None,
                    error: None,
                });
            }

            diagnostics::record_log("WARN", "updater", format!("update check failed: {err_str}"));
            Ok(UpdateCheckResultDto {
                current_version,
                available: false,
                version: None,
                date: None,
                body: None,
                error: Some("无法连接更新服务器，请检查网络或代理后重试".to_string()),
            })
        }
    }
}

#[tauri::command]
pub async fn install_update(app: AppHandle) -> Result<(), String> {
    let updater = app
        .updater()
        .map_err(|e| format!("failed to initialize updater: {e}"))?;

    let Some(update) = updater
        .check()
        .await
        .map_err(|e| format!("failed to re-check update before install: {e}"))?
    else {
        return Err("当前已是最新版本，无需更新".to_string());
    };

    diagnostics::record_log(
        "INFO",
        "updater",
        format!("downloading update v{}", update.version),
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

    let downloaded_acc = Arc::new(AtomicU64::new(0));
    let last_pct = Arc::new(AtomicU64::new(u64::MAX));
    let progress_app = app.clone();
    let finish_app = app.clone();
    let downloaded_for_cb = Arc::clone(&downloaded_acc);
    let last_pct_for_cb = Arc::clone(&last_pct);

    update
        .download_and_install(
            move |chunk_len, content_len| {
                let total_done = downloaded_for_cb
                    .fetch_add(chunk_len as u64, Ordering::Relaxed)
                    .saturating_add(chunk_len as u64);
                let pct = content_len.and_then(|total| {
                    if total > 0 {
                        Some(((total_done.saturating_mul(100)) / total).min(100) as u8)
                    } else {
                        None
                    }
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
            move || {
                let _ = finish_app.emit(
                    EVENT_UPDATE_PROGRESS,
                    UpdateProgressPayload {
                        phase: "installing".to_string(),
                        downloaded: 0,
                        total: None,
                        percent: Some(100),
                    },
                );
            },
        )
        .await
        .map_err(|e| {
            let msg = format!("download or verify update failed: {e}");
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
