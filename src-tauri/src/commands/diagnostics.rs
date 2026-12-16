use tauri::AppHandle;

use crate::db::DiagnosticsExportDto;
use crate::diagnostics;

#[tauri::command]
pub fn log_frontend_event(level: String, source: String, message: String) {
    diagnostics::record_log(&level, &source, message);
}

#[tauri::command]
pub fn export_diagnostics(app: AppHandle) -> Result<DiagnosticsExportDto, String> {
    diagnostics::export_diagnostics_report(&app)
}
