use std::sync::{Mutex, OnceLock};

use tauri::image::Image;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Wry};

use crate::state::AppState;
use crate::window::{drawer, hub, pet, pet_hook, pet_memory, pet_rpg};

pub const TRAY_ID: &str = "zmemo-tray";
const MENU_TOGGLE_ID: &str = "toggle-drawer";
const MENU_OPEN_HUB_ID: &str = "open-pet-hub";
const MENU_FOCUS_NORMAL_ID: &str = "pet-focus-normal";
const MENU_FOCUS_GHOST_ID: &str = "pet-focus-ghost";
const MENU_FOCUS_HIDDEN_ID: &str = "pet-focus-hidden";
const MENU_FOCUS_MUTED_ID: &str = "pet-focus-muted";
const MENU_QUIT_ID: &str = "quit";
const MAX_MENUBAR_TITLE_CHARS: usize = 18;
// Win32 NOTIFYICONDATAW.szTip holds at most 128 UTF-16 code units (including NUL).
const MAX_TRAY_TOOLTIP_CHARS: usize = 100;

struct TrayFocusMenuItems {
    normal: CheckMenuItem<Wry>,
    ghost: CheckMenuItem<Wry>,
    hidden: CheckMenuItem<Wry>,
    muted: CheckMenuItem<Wry>,
}

fn focus_menu_items() -> &'static Mutex<Option<TrayFocusMenuItems>> {
    static ITEMS: OnceLock<Mutex<Option<TrayFocusMenuItems>>> = OnceLock::new();
    ITEMS.get_or_init(|| Mutex::new(None))
}

fn normalize_focus_mode_for_tray(mode: &str) -> &'static str {
    match mode.trim().to_ascii_lowercase().as_str() {
        "ghost" => "ghost",
        "hidden" => "hidden",
        "muted" => "muted",
        _ => "normal",
    }
}

/// Synchronize the 4 mutually-exclusive `CheckMenuItem` checkmarks in the system tray menu.
pub fn refresh_tray_focus_mode(mode: &str) {
    let active = normalize_focus_mode_for_tray(mode);
    if let Ok(guard) = focus_menu_items().lock() {
        if let Some(items) = guard.as_ref() {
            let _ = items.normal.set_checked(active == "normal");
            let _ = items.ghost.set_checked(active == "ghost");
            let _ = items.hidden.set_checked(active == "hidden");
            let _ = items.muted.set_checked(active == "muted");
        }
    }
}

pub fn setup_tray(app: &AppHandle) -> Result<(), String> {
    let initial_focus_raw = app
        .try_state::<AppState>()
        .and_then(|s| s.repo.get_settings().ok())
        .map(|cfg| cfg.pet_focus_mode)
        .unwrap_or_else(|| "normal".to_string());
    let initial_focus = normalize_focus_mode_for_tray(&initial_focus_raw);

    let toggle_item = MenuItem::with_id(app, MENU_TOGGLE_ID, "展开/收起 ZMemo", true, None::<&str>)
        .map_err(|e| format!("failed to build tray toggle menu item: {e}"))?;
    let sep_top = PredefinedMenuItem::separator(app)
        .map_err(|e| format!("failed to build tray separator: {e}"))?;
    let open_hub_item = MenuItem::with_id(app, MENU_OPEN_HUB_ID, "打开养成中心", true, None::<&str>)
        .map_err(|e| format!("failed to build tray open-hub item: {e}"))?;
    let focus_normal_item = CheckMenuItem::with_id(
        app,
        MENU_FOCUS_NORMAL_ID,
        "桌宠：正常",
        true,
        initial_focus == "normal",
        None::<&str>,
    )
    .map_err(|e| format!("failed to build tray focus-normal item: {e}"))?;
    let focus_ghost_item = CheckMenuItem::with_id(
        app,
        MENU_FOCUS_GHOST_ID,
        "桌宠：半透明防误触",
        true,
        initial_focus == "ghost",
        None::<&str>,
    )
    .map_err(|e| format!("failed to build tray focus-ghost item: {e}"))?;
    let focus_hidden_item = CheckMenuItem::with_id(
        app,
        MENU_FOCUS_HIDDEN_ID,
        "桌宠：专注隐身",
        true,
        initial_focus == "hidden",
        None::<&str>,
    )
    .map_err(|e| format!("failed to build tray focus-hidden item: {e}"))?;
    let focus_muted_item = CheckMenuItem::with_id(
        app,
        MENU_FOCUS_MUTED_ID,
        "桌宠：静音",
        true,
        initial_focus == "muted",
        None::<&str>,
    )
    .map_err(|e| format!("failed to build tray focus-muted item: {e}"))?;
    let sep_bottom = PredefinedMenuItem::separator(app)
        .map_err(|e| format!("failed to build tray bottom separator: {e}"))?;
    let quit_item = MenuItem::with_id(app, MENU_QUIT_ID, "退出", true, None::<&str>)
        .map_err(|e| format!("failed to build tray quit menu item: {e}"))?;

    let menu = Menu::with_items(
        app,
        &[
            &toggle_item,
            &sep_top,
            &open_hub_item,
            &focus_normal_item,
            &focus_ghost_item,
            &focus_hidden_item,
            &focus_muted_item,
            &sep_bottom,
            &quit_item,
        ],
    )
    .map_err(|e| format!("failed to build tray menu: {e}"))?;

    if let Ok(mut guard) = focus_menu_items().lock() {
        *guard = Some(TrayFocusMenuItems {
            normal: focus_normal_item,
            ghost: focus_ghost_item,
            hidden: focus_hidden_item,
            muted: focus_muted_item,
        });
    }

    #[cfg(target_os = "macos")]
    let icon = Image::from_bytes(include_bytes!("../../icons/tray-template.png"))
        .map_err(|e| format!("failed to load tray-template.png: {e}"))?;
    #[cfg(not(target_os = "macos"))]
    let icon = Image::from_bytes(include_bytes!("../../icons/32x32.png"))
        .map_err(|e| format!("failed to load 32x32.png: {e}"))?;

    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .menu(&menu)
        .tooltip("ZMemo")
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            MENU_TOGGLE_ID => {
                let _ = drawer::toggle_drawer(app);
            }
            MENU_OPEN_HUB_ID => {
                let app_handle = app.clone();
                tauri::async_runtime::spawn(async move {
                    let _ = hub::open_pet_hub_window(app_handle, None).await;
                });
            }
            MENU_FOCUS_NORMAL_ID => {
                let _ = pet::pet_set_focus_mode(app, "normal");
            }
            MENU_FOCUS_GHOST_ID => {
                let _ = pet::pet_set_focus_mode(app, "ghost");
            }
            MENU_FOCUS_HIDDEN_ID => {
                let _ = pet::pet_set_focus_mode(app, "hidden");
            }
            MENU_FOCUS_MUTED_ID => {
                let _ = pet::pet_set_focus_mode(app, "muted");
            }
            MENU_QUIT_ID => {
                crate::window::sticky::flush_all_pending_sticky_bounds(app);
                pet_rpg::flush_pet_rpg_if_dirty(app);
                pet_memory::flush_pet_memory_if_dirty(app);
                pet_hook::stop();
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let _ = drawer::toggle_drawer(tray.app_handle());
            }
        });

    #[cfg(target_os = "macos")]
    {
        builder = builder.icon_templated(icon);
    }
    #[cfg(not(target_os = "macos"))]
    {
        builder = builder.icon(icon);
    }

    builder
        .build(app)
        .map_err(|e| format!("failed to build tray icon: {e}"))?;

    refresh_tray_badge(app);
    Ok(())
}

/// Refresh menu bar title (macOS) and tray tooltip (all OSes) based on pinned note or active unread count.
pub fn refresh_tray_badge(app: &AppHandle) {
    let Some(tray) = app.tray_by_id(TRAY_ID) else {
        return;
    };
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };

    let Ok(badge) = state.repo.get_tray_badge_info() else {
        return;
    };

    let (title, tooltip) = format_tray_badge(&badge.pinned_title, badge.active_undone_count);
    let _ = tray.set_title(Some(title));
    let _ = tray.set_tooltip(Some(tooltip));
}

pub fn format_tray_badge(pinned_title: &Option<String>, active_undone_count: i64) -> (String, String) {
    if let Some(raw_title) = pinned_title {
        let trimmed = raw_title.trim();
        if !trimmed.is_empty() {
            let truncated = truncate_chars(trimmed, MAX_MENUBAR_TITLE_CHARS);
            let full_tooltip = format!("ZMemo — {trimmed}");
            return (
                format!(" {truncated}"),
                truncate_chars(&full_tooltip, MAX_TRAY_TOOLTIP_CHARS),
            );
        }
    }

    if active_undone_count > 0 {
        (
            format!(" {active_undone_count}"),
            format!("ZMemo ({active_undone_count} 条待办)"),
        )
    } else {
        (String::new(), "ZMemo".to_string())
    }
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    let mut chars = text.chars();
    let taken: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{taken}…")
    } else {
        taken
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tray_badge_formats_pinned_cjk_title_and_unread_count() {
        let long_cjk = Some("这是一条非常长的置顶在苹果菜单栏的备忘待办事项标题测试".to_string());
        let (title, tooltip) = format_tray_badge(&long_cjk, 5);
        assert!(title.starts_with(' '));
        assert!(title.ends_with('…'));
        assert_eq!(title.trim().chars().count(), MAX_MENUBAR_TITLE_CHARS + 1);
        assert!(tooltip.contains("ZMemo — "));

        let (count_title, count_tip) = format_tray_badge(&None, 3);
        assert_eq!(count_title, " 3");
        assert_eq!(count_tip, "ZMemo (3 条待办)");

        let (empty_title, empty_tip) = format_tray_badge(&None, 0);
        assert_eq!(empty_title, "");
        assert_eq!(empty_tip, "ZMemo");

        let huge_title = Some("超长备忘标题".repeat(30));
        let (_, capped_tip) = format_tray_badge(&huge_title, 1);
        assert!(capped_tip.chars().count() <= MAX_TRAY_TOOLTIP_CHARS + 1);
        assert!(capped_tip.ends_with('…'));
    }

    #[test]
    fn tray_focus_mode_normalization_maps_unknown_to_normal() {
        assert_eq!(normalize_focus_mode_for_tray("normal"), "normal");
        assert_eq!(normalize_focus_mode_for_tray("GHOST"), "ghost");
        assert_eq!(normalize_focus_mode_for_tray(" hidden "), "hidden");
        assert_eq!(normalize_focus_mode_for_tray("muted"), "muted");
        assert_eq!(normalize_focus_mode_for_tray("invalid"), "normal");
    }
}
