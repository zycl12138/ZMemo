use std::sync::{Mutex, OnceLock};
#[cfg(any(target_os = "windows", test))]
use std::time::{Duration, Instant};

use tauri::image::Image;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Wry};

use crate::state::AppState;
use crate::window::{drawer, hub, pet, pet_hook, pet_memory, pet_rpg};

pub const TRAY_ID: &str = "zmemo-tray";
const MENU_TOGGLE_ID: &str = "toggle-drawer";
const MENU_RESTORE_CLICK_THROUGH_ID: &str = "restore-click-through";
const MENU_OPEN_HUB_ID: &str = "open-pet-hub";
const MENU_OFF_WORK_ID: &str = "pet-off-work";
const MENU_FOCUS_NORMAL_ID: &str = "pet-focus-normal";
const MENU_FOCUS_GHOST_ID: &str = "pet-focus-ghost";
const MENU_FOCUS_HIDDEN_ID: &str = "pet-focus-hidden";
const MENU_FOCUS_MUTED_ID: &str = "pet-focus-muted";
const MENU_QUIT_ID: &str = "quit";
const MAX_MENUBAR_TITLE_CHARS: usize = 18;
// Win32 NOTIFYICONDATAW.szTip holds at most 128 UTF-16 code units (including NUL).
// Cap strictly at 126 UTF-16 code units so NUL-terminated UTF-16 always fits safely without
// ever splitting a surrogate pair.
const MAX_TRAY_TOOLTIP_UTF16_UNITS: usize = 126;
#[cfg(any(target_os = "windows", test))]
const TRAY_LEFT_CLICK_DEBOUNCE: Duration = Duration::from_millis(300);

#[cfg(target_os = "windows")]
fn last_tray_left_click() -> &'static Mutex<Option<Instant>> {
    static LAST_CLICK: OnceLock<Mutex<Option<Instant>>> = OnceLock::new();
    LAST_CLICK.get_or_init(|| Mutex::new(None))
}

#[cfg(any(target_os = "windows", test))]
fn should_handle_tray_left_click(
    now: Instant,
    last: &mut Option<Instant>,
    debounce: Duration,
) -> bool {
    if let Some(prev) = *last {
        if now.saturating_duration_since(prev) < debounce {
            return false;
        }
    }
    *last = Some(now);
    true
}

#[derive(Clone)]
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

fn off_work_menu_item() -> &'static Mutex<Option<MenuItem<Wry>>> {
    static ITEM: OnceLock<Mutex<Option<MenuItem<Wry>>>> = OnceLock::new();
    ITEM.get_or_init(|| Mutex::new(None))
}

fn restore_click_through_menu_item() -> &'static Mutex<Option<MenuItem<Wry>>> {
    static ITEM: OnceLock<Mutex<Option<MenuItem<Wry>>>> = OnceLock::new();
    ITEM.get_or_init(|| Mutex::new(None))
}

pub fn count_click_through_windows(app: &AppHandle) -> usize {
    let Some(state) = app.try_state::<AppState>() else {
        return 0;
    };
    let sticky_count = state
        .repo
        .list_open_sticky_windows()
        .map(|list| list.into_iter().filter(|s| s.click_through).count())
        .unwrap_or(0);
    let pet_ghost = state
        .repo
        .get_settings()
        .map(|cfg| {
            cfg.pet_mode == "desktop"
                && cfg.pet_id != "none"
                && cfg.pet_focus_mode.eq_ignore_ascii_case("ghost")
        })
        .unwrap_or(false);
    sticky_count + usize::from(pet_ghost)
}

pub fn refresh_tray_click_through_state(app: &AppHandle) {
    let count = count_click_through_windows(app);
    let label = if count > 0 {
        format!("🔓 恢复全部穿透窗口 ({count})")
    } else {
        "🔓 恢复全部穿透窗口（暂无）".to_string()
    };
    // Clone handle out before dropping lock: `set_text` / `set_enabled` block on the main
    // thread and would AB-BA deadlock if a main-thread event concurrently acquires this lock.
    let item = restore_click_through_menu_item()
        .lock()
        .ok()
        .and_then(|guard| guard.clone());
    if let Some(item) = item {
        let _ = item.set_text(&label);
        let _ = item.set_enabled(count > 0);
    }
}

pub fn refresh_tray_off_work_state(off_work_away: bool) {
    let label = if off_work_away {
        "☀️ 开工啦（打车回来）"
    } else {
        "🚕 下班啦（打车回家）"
    };
    let item = off_work_menu_item()
        .lock()
        .ok()
        .and_then(|guard| guard.clone());
    if let Some(item) = item {
        let _ = item.set_text(label);
    }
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
    let items = focus_menu_items()
        .lock()
        .ok()
        .and_then(|guard| guard.clone());
    if let Some(items) = items {
        let _ = items.normal.set_checked(active == "normal");
        let _ = items.ghost.set_checked(active == "ghost");
        let _ = items.hidden.set_checked(active == "hidden");
        let _ = items.muted.set_checked(active == "muted");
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
    let initial_ct_count = count_click_through_windows(app);
    let initial_ct_label = if initial_ct_count > 0 {
        format!("🔓 恢复全部穿透窗口 ({initial_ct_count})")
    } else {
        "🔓 恢复全部穿透窗口（暂无）".to_string()
    };
    let restore_ct_item = MenuItem::with_id(
        app,
        MENU_RESTORE_CLICK_THROUGH_ID,
        initial_ct_label,
        initial_ct_count > 0,
        None::<&str>,
    )
    .map_err(|e| format!("failed to build tray restore-click-through item: {e}"))?;
    let sep_top = PredefinedMenuItem::separator(app)
        .map_err(|e| format!("failed to build tray separator: {e}"))?;
    let open_hub_item = MenuItem::with_id(app, MENU_OPEN_HUB_ID, "打开养成中心", true, None::<&str>)
        .map_err(|e| format!("failed to build tray open-hub item: {e}"))?;
    let off_work_item = MenuItem::with_id(
        app,
        MENU_OFF_WORK_ID,
        "🚕 下班啦（打车回家）",
        true,
        None::<&str>,
    )
    .map_err(|e| format!("failed to build tray off-work item: {e}"))?;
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
            &restore_ct_item,
            &sep_top,
            &open_hub_item,
            &off_work_item,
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
    if let Ok(mut guard) = off_work_menu_item().lock() {
        *guard = Some(off_work_item);
    }
    if let Ok(mut guard) = restore_click_through_menu_item().lock() {
        *guard = Some(restore_ct_item);
    }

    #[cfg(target_os = "macos")]
    let icon = Image::from_bytes(include_bytes!("../../icons/128x128.png"))
        .map_err(|e| format!("failed to load 128x128.png: {e}"))?;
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
            MENU_RESTORE_CLICK_THROUGH_ID => {
                let _ = crate::window::sticky::restore_all_click_through_windows(app);
            }
            MENU_OPEN_HUB_ID => {
                let app_handle = app.clone();
                tauri::async_runtime::spawn(async move {
                    let _ = hub::open_pet_hub_window(app_handle, None).await;
                });
            }
            MENU_OFF_WORK_ID => {
                let _ = pet::pet_toggle_off_work(app);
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
                #[cfg(target_os = "windows")]
                {
                    let allow = last_tray_left_click()
                        .lock()
                        .map(|mut last| {
                            should_handle_tray_left_click(
                                Instant::now(),
                                &mut last,
                                TRAY_LEFT_CLICK_DEBOUNCE,
                            )
                        })
                        .unwrap_or(true);
                    if !allow {
                        return;
                    }
                }
                let _ = drawer::toggle_drawer(tray.app_handle());
            }
        });

    builder = builder.icon(icon);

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
                truncate_utf16_units(&full_tooltip, MAX_TRAY_TOOLTIP_UTF16_UNITS),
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

/// Truncate `text` to at most `max_units` UTF-16 code units (appending `…` when truncated)
/// without ever splitting a UTF-16 surrogate pair (4-byte emoji / supplementary plane chars).
fn truncate_utf16_units(text: &str, max_units: usize) -> String {
    if text.encode_utf16().count() <= max_units {
        return text.to_string();
    }
    if max_units == 0 {
        return String::new();
    }
    let budget = max_units - 1; // Reserve 1 UTF-16 code unit for '…'
    let mut out = String::new();
    let mut units = 0usize;
    for ch in text.chars() {
        let ch_units = ch.len_utf16();
        if units + ch_units > budget {
            break;
        }
        out.push(ch);
        units += ch_units;
    }
    out.push('…');
    out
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
        assert!(capped_tip.encode_utf16().count() <= MAX_TRAY_TOOLTIP_UTF16_UNITS);
        assert!(capped_tip.ends_with('…'));
    }

    #[test]
    fn tray_tooltip_utf16_truncation_handles_ascii_cjk_and_emoji_surrogate_pairs() {
        // ASCII at exact limit fits unchanged; 1 over truncates to <= 126 UTF-16 units with ellipsis
        let exact_ascii = "a".repeat(MAX_TRAY_TOOLTIP_UTF16_UNITS);
        assert_eq!(
            truncate_utf16_units(&exact_ascii, MAX_TRAY_TOOLTIP_UTF16_UNITS),
            exact_ascii
        );
        let over_ascii = "a".repeat(MAX_TRAY_TOOLTIP_UTF16_UNITS + 5);
        let trunc_ascii = truncate_utf16_units(&over_ascii, MAX_TRAY_TOOLTIP_UTF16_UNITS);
        assert_eq!(trunc_ascii.encode_utf16().count(), MAX_TRAY_TOOLTIP_UTF16_UNITS);
        assert!(trunc_ascii.ends_with('…'));

        // CJK characters (1 UTF-16 unit each)
        let over_cjk = "备".repeat(140);
        let trunc_cjk = truncate_utf16_units(&over_cjk, MAX_TRAY_TOOLTIP_UTF16_UNITS);
        assert_eq!(trunc_cjk.encode_utf16().count(), MAX_TRAY_TOOLTIP_UTF16_UNITS);
        assert!(trunc_cjk.ends_with('…'));

        // 4-byte emoji (2 UTF-16 code units each — surrogate pairs!)
        // 80 emojis = 160 UTF-16 units > 126; must never split a surrogate pair and stay <= 126 units.
        let emoji_title = Some("🐶".repeat(80));
        let (_, emoji_tip) = format_tray_badge(&emoji_title, 2);
        let utf16_units: Vec<u16> = emoji_tip.encode_utf16().collect();
        assert!(
            utf16_units.len() <= MAX_TRAY_TOOLTIP_UTF16_UNITS,
            "UTF-16 length {} exceeded {}",
            utf16_units.len(),
            MAX_TRAY_TOOLTIP_UTF16_UNITS
        );
        assert!(emoji_tip.ends_with('…'));
        // Re-decoding UTF-16 must round-trip losslessly (proving zero split surrogate pairs)
        assert_eq!(String::from_utf16(&utf16_units).unwrap(), emoji_tip);

        // Odd boundary before a 2-unit emoji: budget=125, "a" (1) + 62*"🐶" (124) = 125 + '…' (1) = 126
        let odd_emoji = format!("a{}", "🐶".repeat(70));
        let trunc_odd = truncate_utf16_units(&odd_emoji, MAX_TRAY_TOOLTIP_UTF16_UNITS);
        assert_eq!(trunc_odd.encode_utf16().count(), MAX_TRAY_TOOLTIP_UTF16_UNITS);
        assert!(trunc_odd.ends_with('…'));
        assert_eq!(
            String::from_utf16(&trunc_odd.encode_utf16().collect::<Vec<u16>>()).unwrap(),
            trunc_odd
        );
    }

    #[test]
    fn tray_left_click_debounce_suppresses_double_click_within_300ms() {
        let t0 = Instant::now();
        let mut last = None;
        assert!(should_handle_tray_left_click(t0, &mut last, TRAY_LEFT_CLICK_DEBOUNCE));
        assert!(!should_handle_tray_left_click(
            t0 + Duration::from_millis(120),
            &mut last,
            TRAY_LEFT_CLICK_DEBOUNCE
        ));
        assert!(!should_handle_tray_left_click(
            t0 + Duration::from_millis(299),
            &mut last,
            TRAY_LEFT_CLICK_DEBOUNCE
        ));
        assert!(should_handle_tray_left_click(
            t0 + Duration::from_millis(300),
            &mut last,
            TRAY_LEFT_CLICK_DEBOUNCE
        ));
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
