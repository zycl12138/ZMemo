//! Event-driven foreground application observer & on-demand running app enumeration
//! for Wave 2 #5 (app-bound sticky auto show/hide). Zero polling, 0% idle CPU.
//! Implemented in full on the `w2-app-bound-sticky` worker branch.

use tauri::AppHandle;

use crate::db::RunningAppDto;

pub fn list_running_apps() -> Vec<RunningAppDto> {
    Vec::new()
}

pub fn sync_observer(_app: &AppHandle, _enabled: bool) {}

pub fn stop_observer() {}

pub fn current_external_app_id() -> Option<String> {
    None
}
