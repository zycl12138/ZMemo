//! Native window activation for Wave 2 #1 (Agent hook click-to-jump).
//! Implemented in full on the `w2-agent-jump` worker branch.

use crate::db::HookJumpResultDto;

#[derive(Debug, Clone, Default)]
pub struct WindowFocusTarget {
    pub agent_id: String,
    pub label: String,
    pub source_app: Option<String>,
    pub source_bundle_id: Option<String>,
    pub source_cwd: Option<String>,
    pub source_pid: Option<u32>,
}

pub fn focus_agent_window(_target: &WindowFocusTarget) -> HookJumpResultDto {
    HookJumpResultDto {
        jumped: false,
        target_name: None,
        fallback_to_hub: true,
        message: "窗口跳转尚未启用".to_string(),
    }
}
