use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use crate::db::{
    is_valid_pet_focus_mode, resolve_pet_sprite_width, resolve_pet_window_size, AppSettingsDto,
    DesktopPetStateDto, InWindowPetHostDto, InWindowPetTargetDto, PetMenuLayoutDto,
    PetMicroEventDto, PetSignalPayload, UpdateSettingsInput,
};
use crate::platform::{
    self, normalize_zmemo_perch_type, ExternalWindowRect, SystemMetricsSnapshot,
};
use crate::state::AppState;
use crate::window::drawer::{collect_monitors, DRAWER_LABEL, EVENT_SETTINGS_CHANGED};
use crate::window::geometry::{is_outer_edge, DockSide, MonitorRect};
use crate::window::pet_events::{self, PetEventFrequency, MICRO_EVENT_LIFETIME};
use crate::window::pet_input::{self, PetHitRegion};
use crate::window::pet_memory::{self, CivilDate, MealSlot, PetLifeEventDto, PetMemorySummaryDto};
use crate::window::pet_physics::habits::{
    resolve_habit_profile, select_habit, HabitContext, HabitEffect, HabitLocation, HabitProfile,
    HabitTimeBand,
};
use crate::window::pet_physics::rest_pose::{
    pick_natural_rest_pose, pick_next_rest_pose, pick_rest_dwell, RestPose, RestPoseContext,
    RestSettleKind, RECENT_INTERACTION_WINDOW_SECS,
};
use crate::window::pet_physics::{
    compute_bottom_strip_x_bounds, compute_jump_to_perch, compute_release_velocity_scaled,
    ensure_pet_on_visible_monitors, find_horizontal_neighbor, find_nearest_monitor_index,
    find_nearest_screen_outer_edge_target, find_nearest_visible_window_climb_target,
    find_neighbor_below, has_horizontal_neighbor, initial_pet_position_for_size,
    is_window_perchable, is_window_top_occluded, monitor_scale_at, resolve_locomotion_anim,
    sanitize_scale, step_air, step_bottom_strip_walk_with_braking, step_chase_cursor,
    step_chase_cursor_with_stop_dist, step_climb, step_drag_pendulum_with_velocity,
    step_floor_walk_with_braking, step_mantle, step_walk_toward_x,
    step_window_top_walk_with_braking, step_world_ball, try_air_wall_catch, try_attach_climb_target,
    try_attach_screen_edge_climb_within, try_attach_window_climb, try_start_window_climb_down,
    validate_supporting_surface, ClimbDirection, ClimbTarget, ClimbTargetKind, PetBody,
    PetDesktopZoneMode, PetFacing, PetStripAlign, PetSurface, WalkTowardStatus,
    MAX_DIRECT_CLIMB_ATTACH_DIST, PET_WALK_SPEED, PET_WINDOW_SIZE,
};
use crate::window::pet_expedition::PetPostcardDto;
use crate::window::pet_hook;
use crate::window::pet_rpg::{self, PetRpgPetSnapshot, PetRpgStateDto, PomodoroCompletedInfo};
use crate::window::pet_skits::{
    is_gift_badge, select_next_skit, select_prop_play_target, PropPlaySelection, SkitInteractEffect,
    SkitKind, SkitSession, ToyInteractEffect, ToySession, TOY_AUTONOMOUS_BUBBLES_DURATION,
    TOY_FLOATING_DURATION, TOY_WILD_BUTTERFLY_DURATION,
};
use crate::window::pet_toy_window::{self, NativeToyFrame, NativeToyKind};

const HOOK_ALERT_SKIT_BACKOFF: Duration = Duration::from_secs(60);
const AUTONOMY_PLAY_PITY_THRESHOLD: u8 = 4;

pub const DESKTOP_PET_LABEL: &str = "desktop-pet";
pub const EVENT_DESKTOP_PET_STATE: &str = "zmemo://desktop-pet-state";
pub const EVENT_PET_SIGNAL: &str = "zmemo://pet-signal";
pub const EVENT_INWINDOW_PET_HOST: &str = "zmemo://inwindow-pet-host";
pub const EVENT_PET_FOCUS_CHANGED: &str = "zmemo://pet-focus-changed";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PetFocusChangedPayload {
    pub focus_mode: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PetFocusMode {
    Normal,
    Ghost,
    Hidden,
    Muted,
}

impl PetFocusMode {
    fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "ghost" => Self::Ghost,
            "hidden" => Self::Hidden,
            "muted" => Self::Muted,
            _ => Self::Normal,
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::Ghost => "ghost",
            Self::Hidden => "hidden",
            Self::Muted => "muted",
        }
    }
}

const MISCHIEF_STAGE1_IDLE: Duration = Duration::from_secs(360);
const MISCHIEF_STAGE2_DELAY: Duration = Duration::from_secs(90);
const MISCHIEF_COOLDOWN_AFTER_STAGE2: Duration = Duration::from_secs(300);
const CARE_REMINDER_INTERVAL: Duration = Duration::from_secs(40 * 60);
const NEEDY_APPROACH_MAX_DURATION: Duration = Duration::from_millis(3200);
const MISCHIEF_CHASE_MAX_DURATION: Duration = Duration::from_millis(5200);
const NEEDY_CURSOR_STOP_DIST: f64 = 64.0;
const MISCHIEF_CURSOR_STOP_DIST: f64 = 56.0;
const SCREEN_EDGE_PAUSE_MIN_MS: u64 = 3000;
const SCREEN_EDGE_PAUSE_MAX_MS: u64 = 6000;
const ONEKO_ALERT_DURATION: Duration = Duration::from_millis(580);
const CLICK_COMBO_RESET_WINDOW: Duration = Duration::from_millis(5500);
const SMALL_CLICK_LOCK_DURATION: Duration = Duration::from_millis(220);
const CLICK_BUBBLE_THROTTLE: Duration = Duration::from_millis(650);
const TYPING_QUIET_GUARD: Duration = Duration::from_secs(8);
const TYPING_BURST_WINDOW: Duration = Duration::from_millis(1200);
const RETURN_ABSENCE_THRESHOLD: Duration = Duration::from_secs(90);
const REMINDER_APPROACH_MAX_DURATION: Duration = Duration::from_millis(4500);
const REMINDER_PENDING_TTL: Duration = Duration::from_secs(30);
const REMINDER_OVERDUE_SUPPRESS_WINDOW: Duration = Duration::from_secs(90);
const DEEP_IDLE_SLEEP_THRESHOLD_QUIET: Duration = Duration::from_secs(180);
const DEEP_IDLE_SLEEP_THRESHOLD_BALANCED: Duration = Duration::from_secs(300);
const DEEP_SLEEP_CURSOR_PROBE_INTERVAL: Duration = Duration::from_secs(30);
const PET_MENU_WIDTH: f64 = 228.0;
const PET_MENU_GAP: f64 = 10.0;
const PET_MENU_MAX_HEIGHT: f64 = 468.0;
const PET_MENU_PAD: f64 = 8.0;
const PET_BUBBLE_WING_HORIZ_MAX: f64 = 176.0;
const PET_BUBBLE_WING_BOTTOM_MAX: f64 = 68.0;
const DRAG_SCRUFF_EASE_SECS: f64 = 0.16;
const DRAG_FACING_FLIP_VX: f64 = 220.0;
const DRAG_FACING_FLIP_COOLDOWN: Duration = Duration::from_millis(380);
const TEASE_PAW_COOLDOWN: Duration = Duration::from_secs(5);
const HOVER_GREET_COOLDOWN: Duration = Duration::from_secs(10);
const WINDOW_TOP_CHECK_INTERVAL: Duration = Duration::from_millis(2500);
const ZMEMO_MOVE_NOTIFY_DEBOUNCE: Duration = Duration::from_millis(200);
const CHASING_SLEEP_POLL_INTERVAL: Duration = Duration::from_millis(500);
const LOCK_CHECK_INTERVAL: Duration = Duration::from_secs(5);
const CURSOR_MOVE_MIN_DISTANCE: f64 = 12.0;
const MOUSE_CHARGE_MIN_DISTANCE: f64 = 24.0;
const MOUSE_CHARGE_POINTS_PER_TICK: i64 = 4;

fn scaled_cursor_move_threshold(scale: f64) -> f64 {
    CURSOR_MOVE_MIN_DISTANCE * scale.clamp(0.5, 4.0)
}

fn scaled_mouse_charge_distance(scale: f64) -> f64 {
    MOUSE_CHARGE_MIN_DISTANCE * scale.clamp(0.5, 4.0)
}

fn compute_climb_hop_off_velocity(target_approach_x: f64, body_x: f64, scale: f64) -> (f64, f64) {
    let s = scale.clamp(0.5, 4.0);
    let vx = if target_approach_x < body_x {
        -140.0 * s
    } else {
        140.0 * s
    };
    (vx, -160.0 * s)
}
const FULLSCREEN_CHECK_INTERVAL: Duration = Duration::from_secs(15);
const SYSTEM_METRICS_SAMPLE_INTERVAL: Duration = Duration::from_secs(15);
const SYSTEM_HIGH_CPU_THRESHOLD_PCT: f32 = 75.0;
const SYSTEM_HIGH_CPU_COOLDOWN: Duration = Duration::from_secs(10 * 60);
const SYSTEM_LOW_BATTERY_THRESHOLD_PCT: u8 = 20;
const SYSTEM_LOW_BATTERY_COOLDOWN: Duration = Duration::from_secs(20 * 60);
const SEDENTARY_REST_RESET_DURATION: Duration = Duration::from_secs(10 * 60);
const SEDENTARY_RETRY_DELAY: Duration = Duration::from_secs(30);

/// Pure in-memory continuous active-session tracker for the optional sedentary reminder.
/// Resets cleanly whenever the pet stays in deep-sleep / locked / hidden for >= 10 minutes.
#[derive(Debug, Clone)]
struct SedentaryTracker {
    active_session_start: Option<Instant>,
    rest_started_at: Option<Instant>,
    retry_after: Option<Instant>,
}

impl SedentaryTracker {
    fn new(now: Instant) -> Self {
        Self {
            active_session_start: Some(now),
            rest_started_at: None,
            retry_after: None,
        }
    }

    fn reset_active_session(&mut self) {
        self.active_session_start = None;
        self.rest_started_at = None;
        self.retry_after = None;
    }

    fn note_resting(&mut self, now: Instant) {
        let start = *self.rest_started_at.get_or_insert(now);
        if now.saturating_duration_since(start) >= SEDENTARY_REST_RESET_DURATION {
            self.active_session_start = None;
            self.retry_after = None;
        }
    }

    fn note_active(&mut self, now: Instant) {
        if let Some(rest_start) = self.rest_started_at.take() {
            if now.saturating_duration_since(rest_start) >= SEDENTARY_REST_RESET_DURATION {
                self.active_session_start = None;
                self.retry_after = None;
            }
        }
        if self.active_session_start.is_none() {
            self.active_session_start = Some(now);
        }
    }

    fn next_due_at(&self, now: Instant, sedentary_minutes: i32) -> Option<Instant> {
        if sedentary_minutes <= 0 {
            return None;
        }
        if let Some(retry) = self.retry_after {
            if retry > now {
                return Some(retry);
            }
        }
        let threshold = Duration::from_secs((sedentary_minutes as u64).saturating_mul(60));
        let start = self.active_session_start.unwrap_or(now);
        Some(start + threshold)
    }

    fn evaluate(
        &mut self,
        now: Instant,
        sedentary_minutes: i32,
        is_resting: bool,
        suppressed: bool,
    ) -> Option<String> {
        if sedentary_minutes <= 0 {
            self.reset_active_session();
            return None;
        }
        if is_resting {
            self.note_resting(now);
            return None;
        }
        self.note_active(now);
        if let Some(retry) = self.retry_after {
            if now < retry {
                return None;
            }
        }
        let threshold = Duration::from_secs((sedentary_minutes as u64).saturating_mul(60));
        let start = self.active_session_start.unwrap_or(now);
        if now.saturating_duration_since(start) < threshold {
            return None;
        }
        if suppressed {
            self.retry_after = Some(now + SEDENTARY_RETRY_DELAY);
            return None;
        }
        self.active_session_start = Some(now);
        self.retry_after = None;
        Some(format!(
            "已经连续忙了 {} 分钟啦，喝口水活动一下肩膀吧～",
            sedentary_minutes
        ))
    }
}

static PET_CLICK_THROUGH_CACHE: AtomicBool = AtomicBool::new(false);
static PET_BUBBLE_WINGS: Mutex<(f64, f64, f64)> = Mutex::new((0.0, 0.0, 0.0));

fn current_bubble_wings() -> (f64, f64, f64) {
    PET_BUBBLE_WINGS
        .lock()
        .map(|g| *g)
        .unwrap_or((0.0, 0.0, 0.0))
}

fn set_bubble_wings(next: (f64, f64, f64)) {
    if let Ok(mut g) = PET_BUBBLE_WINGS.lock() {
        *g = next;
    }
}

fn reset_bubble_wings() -> bool {
    match PET_BUBBLE_WINGS.lock() {
        Ok(mut g) => {
            let had = g.0 > 0.5 || g.1 > 0.5 || g.2 > 0.5;
            *g = (0.0, 0.0, 0.0);
            had
        }
        Err(_) => false,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PetActivityLevel {
    Quiet,
    Balanced,
    Lively,
}

impl PetActivityLevel {
    fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "quiet" => Self::Quiet,
            "lively" => Self::Lively,
            _ => Self::Balanced,
        }
    }

    fn deep_idle_sleep_threshold(self) -> Option<Duration> {
        match self {
            Self::Quiet => Some(DEEP_IDLE_SLEEP_THRESHOLD_QUIET),
            Self::Balanced => Some(DEEP_IDLE_SLEEP_THRESHOLD_BALANCED),
            Self::Lively => None,
        }
    }
}

const WARM_LINES_TIER_0: &[&str] = &[
    "摸摸头，今天也很棒呀",
    "乖乖在桌面陪着你～",
    "嘿咻！有我在旁边守着",
    "慢慢来，每一件小事都算数",
];

const WARM_LINES_TIER_1: &[&str] = &[
    "最喜欢你摸我脑袋啦，呼噜呼噜～",
    "累了就抬头休息三秒钟哦",
    "和你一起专注效率都变高了 ✨",
    "给你加满元气，继续冲鸭！",
];

const WARM_LINES_TIER_2: &[&str] = &[
    "满级贴贴！今天也是最最喜欢你的一天 💖",
    "蹭蹭你手心，愿今天所有待办都顺顺利利 ✨",
    "只要你在桌面，我就哪里也不想去～",
    "我们已经是超默契的桌面搭档啦！",
];

const CAT_SNUB_LINES: &[&str] = &[
    "哼，本喵现在正在思考猫生，先别戳～",
    "尾巴借你看两秒，但别乱摸哦",
    "刚理顺的毛又被你戳乱啦，哼！",
];

const CAT_TSUNDERE_PAT_LINES: &[&str] = &[
    "勉强让你摸一下下好了…",
    "手劲还行，再多摸两下可以考虑呼噜一下",
];

const CAT_PURR_LINES: &[&str] = &[
    "呼噜呼噜…算你手法不错啦 💖",
    "呼噜～好吧，今天就特许你多贴贴一会儿",
    "蹭蹭手心…其实本喵也很喜欢你陪着啦 ✨",
];

const PUPPY_CLICK_LINES: &[&str] = &[
    "汪！叫我干嘛呀，我随时待命～",
    "摇尾巴摇成小风扇啦！要一起玩嘛？",
    "汪呜！看我看我，今天也很有精神哦 ✨",
];

const PUPPY_PAT_LINES: &[&str] = &[
    "汪呜～最喜欢被你摸摸头啦！💖",
    "贴贴贴贴！耳朵都要被你摸软啦～",
    "开心到原地转圈圈！今天也要一起加油！",
];

const PIXEL_CLICK_LINES: &[&str] = &[
    "BEEP! 像素核心在线 [HP 100%]",
    "扫描完成：今日专注 buff 已加载 ✨",
    "8-BIT 宠物待命中，随时响应指令！",
];

const PIXEL_PAT_LINES: &[&str] = &[
    "⚡ 电量 +10%，同步率上升中！",
    "BEEP-BEEP! 收到抚摸信号，心情值 MAX 💖",
];

const XIAOMAN_WARM_LINES: &[&str] = &[
    "小满巡逻完毕，桌面一切正常",
    "小满的尾巴借你看一会儿，看完继续忙哦",
    "忙累了就看看我，毛茸茸的很解压",
    "事情做到小满就很好，不用大满",
];

const XIAOMAN_PURR_LINES: &[&str] = &[
    "呼噜呼噜～小满的小脑袋只给你摸",
    "下巴这里，对，就是这里 💖",
    "小满很满意，准许再摸一会儿",
];

const MISCHIEF_CALM_LINES_XIAOMAN: &[&str] = &[
    "被你抓包啦～好吧，小满乖乖听话 🐾",
    "哼哼，谁让你这么久不理我…摸两下就原谅你啦 💖",
    "呼噜～收爪收爪，不捣蛋啦，只蹭你手心 ✨",
];

const MISCHIEF_CALM_LINES_CAT: &[&str] = &[
    "被你抓包啦～本喵马上乖乖收爪 🐾",
    "哼，谁让你一直不理我…摸一下就算扯平啦 💖",
    "呼噜～不捣蛋了，借你手心靠一会儿 ✨",
];

const MISCHIEF_CALM_LINES_PUPPY: &[&str] = &[
    "汪呜！被你抓住啦～马上乖乖坐好摇尾巴 💖",
    "嘿嘿，我就想引起你注意嘛！摸摸头最棒啦 ✨",
];

const MISCHIEF_CALM_LINES_PIXEL: &[&str] = &[
    "ALERT CLEAR! 捣蛋协议已解除，乖巧模式上线 ✨",
    "BEEP! 收到安抚指令，核心温度回归舒适 💖",
];

const NEEDY_CALM_LINES_XIAOMAN: &[&str] = &[
    "嘿嘿我就知道你会点我！蹭蹭你手心～💖",
    "终于理小满啦～呼噜呼噜，委屈全消散 ✨",
    "贴贴贴贴！被记住的感觉毛茸茸的好暖 🐾",
];

const NEEDY_CALM_LINES_CAT: &[&str] = &[
    "终于肯理本喵啦～蹭蹭手心，原谅你了 💖",
    "呼噜呼噜…其实我一直在偷偷等你点我 ✨",
];

const NEEDY_CALM_LINES_PUPPY: &[&str] = &[
    "汪！你终于来看我啦，尾巴摇成小风扇 💖",
    "我就知道你没忘记我！快再摸一下～✨",
];

const NEEDY_CALM_LINES_PIXEL: &[&str] = &[
    "SYNC OK! 等你好久啦，陪伴值 +100% 💖",
    "BEEP♪ 收到回应，孤独告警已消除 ✨",
];

const HEAD_RUB_LINES_CAT: &[&str] = &[
    "摸头杀！小满最吃这一套啦～",
    "耳后挠一挠，呼噜引擎启动 💖",
    "呼噜呼噜…再摸两下我就融化啦",
];

const HEAD_RUB_LINES_OTHER: &[&str] = &[
    "摸摸头最舒服啦～精力回满 ✨",
    "乖乖仰起小脑袋等你再摸一下 💖",
    "蹭蹭手心，今天也要一起加油！",
];

const BELLY_TRUST_LINES: &[&str] = &[
    "好吧，只准摸一下软肚皮哦 💖",
    "翻肚皮给你看！说明超信任你啦 ✨",
    "呼噜～软乎乎的小肚子借你暖手",
];

const BELLY_SHY_LINES: &[&str] = &[
    "痒痒的！肚皮可是很敏感的啦～",
    "欸嘿，先多陪我一会儿才给摸肚皮哦～",
    "呜哇！突然偷袭小肚子犯规啦",
];

const TAIL_POKE_LINES: &[&str] = &[
    "尾巴不能随便戳啦！",
    "再摸尾巴我要拍你鼠标咯～",
    "尾巴是我的平衡器，轻一点呀！",
];

const TEASE_PAW_LINES: &[&str] = &[
    "别晃啦，我抓到你鼠标了！",
    "啪！抓到小光标～",
    "哼哼，在眼前晃来晃去是想逗我玩嘛？",
];

/// Single switch mirroring `src/lib/pet/xiaoman/clips.ts::XIAOMAN_ROLL_ENABLED`.
/// Enabled now that Xiaoman has real eye-level 8-frame belly-roll sprites.
const XIAOMAN_ROLL_ENABLED: bool = true;

const HEALING_MINI_NOTES: &[&str] = &[
    "本喵颁布：现在立刻喝一口水！",
    "偷偷给你塞了一张今日好运券 🎫",
    "工作先暂停 5 秒，夸我可爱！",
    "抬头看看远处 10 秒钟，眼睛会感谢你 ✨",
];

#[derive(Debug, Clone, Copy, PartialEq)]
enum AlertNext {
    ChaseCursor,
    PounceNearCursor { until: Instant },
    IdleGreet,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TaxiStage {
    Celebrate,
    HailTaxi,
    BoardTaxi,
    DriveAway,
    DriveReturn,
    ArriveStretch,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum PetActivity {
    Idle,
    Airborne {
        allow_wall_catch: bool,
    },
    Strolling {
        until: Instant,
    },
    WalkToClimb {
        target: ClimbTarget,
        until: Instant,
    },
    Climbing,
    Mantling,
    ScreenEdgePause {
        until: Instant,
    },
    AlertThen {
        until: Instant,
        next: AlertNext,
    },
    DodgeCorner {
        target_x: f64,
        until: Instant,
    },
    Chasing {
        still_since: Option<Instant>,
    },
    ApproachCursor {
        until: Instant,
        stop_dist: f64,
        is_prank: bool,
        end_anim: Option<&'static str>,
    },
    ApproachReminder {
        target_x: f64,
        target_y: f64,
        until: Instant,
        count: i64,
        is_advance: bool,
    },
    PlayingBall {
        until: Instant,
        volleys: u8,
        reward_affection: bool,
        pat_until: Option<Instant>,
        chase_delay_until: Instant,
        ball_world_x: f64,
        ball_height: f64,
        ball_world_vx: f64,
        ball_height_vy: f64,
        ball_rot_rad: f64,
    },
    PlayingToy,
    PerformingSkit,
    TaxiCommute {
        stage: TaxiStage,
        stage_ends_at: Instant,
        drive_dir: f64,
        target_x: f64,
        speed: f64,
        phase_accum: f64,
        phase_b: bool,
    },
}

#[derive(Debug, Clone)]
struct PendingReminder {
    count: i64,
    message: Option<String>,
    is_advance: bool,
    target_point: Option<(f64, f64)>,
    expires_at: Instant,
}

struct PetRuntime {
    generation: u64,
    active: bool,
    body: PetBody,
    activity: PetActivity,
    pet_id: String,
    skin_id: String,
    pet_size: String,
    habit_profile: HabitProfile,
    dragging: bool,
    drag_anchor: (f64, f64),
    drag_grab_anchor: (f64, f64),
    drag_scruff_anchor: (f64, f64),
    drag_started_at: Option<Instant>,
    drag_start_pos: (f64, f64),
    drag_prev_cursor: Option<(f64, f64, Instant)>,
    drag_prev_vx: f64,
    last_drag_flip_at: Option<Instant>,
    drag_samples: Vec<(f64, f64, Instant)>,
    last_drag_emit: Option<Instant>,
    last_tease_at: Option<Instant>,
    last_hover_greet_at: Option<Instant>,
    cached_monitors: Vec<MonitorRect>,
    bubble_clear_at: Option<Instant>,
    pose_reset_at: Option<Instant>,
    pending_reset_kind: RestSettleKind,
    last_rest_pose: RestPose,
    pending_sit_after_move: bool,
    next_rest_pose_at: Option<Instant>,
    next_autonomy_at: Instant,
    next_window_check_at: Instant,
    next_monitor_check_at: Instant,
    last_interaction_at: Instant,
    last_user_interaction_at: Instant,
    last_explicit_interaction_at: Option<Instant>,
    activity_level: PetActivityLevel,
    deep_sleep_active: bool,
    next_deep_sleep_cursor_probe_at: Instant,
    last_typing_at: Option<Instant>,
    typing_timestamps: VecDeque<Instant>,
    last_petted_at: Option<Instant>,
    pet_streak: u32,
    last_cursor_pos: Option<(f64, f64)>,
    last_cursor_active_at: Instant,
    pending_return_greeting: bool,
    next_care_at: Instant,
    mischief_enabled: bool,
    mischief_stage: u8,
    stage1_entered_at: Option<Instant>,
    next_mischief_cooldown_at: Option<Instant>,
    habit_cooldowns: HashMap<&'static str, Instant>,
    last_habit_id: Option<&'static str>,
    rng_state: u64,
    line_index: usize,
    feed_line_index: usize,
    mini_note_index: usize,
    prank_cycle: usize,
    click_cycle: usize,
    big_click_cycle: usize,
    last_click_at: Option<Instant>,
    small_click_lock_until: Option<Instant>,
    big_action_until: Option<Instant>,
    last_click_bubble_at: Option<Instant>,
    pending_reminder: Option<PendingReminder>,
    active_reminder_message: Option<String>,
    last_reminder_signal_at: Option<Instant>,
    routine_enabled: bool,
    /// Mirrors `settings.pet_interactive`; `false` keeps the pet resting quietly like the in-window pet.
    interactive_enabled: bool,
    active_meal_slot: Option<MealSlot>,
    meal_wait_expires_at_ms: Option<i64>,
    meal_eating_until: Option<Instant>,
    next_life_check_at: Instant,
    mischief_hold_until: Option<Instant>,
    life_event_cooldown_until: Option<Instant>,
    last_wall_ms: i64,
    focus_mode: PetFocusMode,
    zone_mode: PetDesktopZoneMode,
    strip_width_pct: i32,
    strip_align: PetStripAlign,
    rpg_enabled: bool,
    next_mouse_sample_at: Instant,
    mouse_sample_interval_secs: u64,
    last_charge_cursor_pos: Option<(f64, f64)>,
    expedition_ends_at_ms: i64,
    system_metrics_enabled: bool,
    next_metrics_sample_at: Instant,
    consecutive_high_cpu_samples: u8,
    last_high_cpu_alert_at: Option<Instant>,
    last_low_battery_alert_at: Option<Instant>,
    event_frequency: PetEventFrequency,
    next_micro_event_at: Option<Instant>,
    micro_event_expires_at: Option<Instant>,
    last_micro_event_def_id: Option<String>,
    last_holiday_shown_date: Option<CivilDate>,
    sedentary_minutes: i32,
    sedentary_tracker: SedentaryTracker,
    active_toy_session: Option<ToySession>,
    active_skit_session: Option<SkitSession>,
    last_skit_kind: Option<SkitKind>,
    scene_badge_clear_at: Option<Instant>,
    butterfly_toggle: bool,
    hook_alert_since: Option<Instant>,
    autonomy_since_last_play: u8,
    last_autonomous_toy: u8,
    off_work_away: bool,
    off_work_exit_dir: f64,
    menu_open: bool,
    display_change_pending: bool,
    pending_snap_move: Option<(f64, f64, f64, f64)>,
}

impl PetRuntime {
    fn new() -> Self {
        Self::new_at(Instant::now())
    }

    fn new_at(now: Instant) -> Self {
        Self {
            generation: 0,
            active: false,
            body: PetBody::default(),
            activity: PetActivity::Idle,
            pet_id: "auto".to_string(),
            skin_id: "macos-native".to_string(),
            pet_size: "auto".to_string(),
            habit_profile: HabitProfile::Cat,
            dragging: false,
            drag_anchor: (PET_WINDOW_SIZE * 0.5, PET_WINDOW_SIZE * 0.5),
            drag_grab_anchor: (PET_WINDOW_SIZE * 0.5, PET_WINDOW_SIZE * 0.5),
            drag_scruff_anchor: (PET_WINDOW_SIZE * 0.5, PET_WINDOW_SIZE * 0.35),
            drag_started_at: None,
            drag_start_pos: (200.0, 200.0),
            drag_prev_cursor: None,
            drag_prev_vx: 0.0,
            last_drag_flip_at: None,
            drag_samples: Vec::with_capacity(16),
            last_drag_emit: None,
            last_tease_at: None,
            last_hover_greet_at: None,
            cached_monitors: Vec::new(),
            bubble_clear_at: None,
            pose_reset_at: None,
            pending_reset_kind: RestSettleKind::Natural,
            last_rest_pose: RestPose::Sit,
            pending_sit_after_move: false,
            next_rest_pose_at: None,
            next_autonomy_at: now + Duration::from_secs(18),
            next_window_check_at: now + WINDOW_TOP_CHECK_INTERVAL,
            next_monitor_check_at: now + Duration::from_secs(8),
            last_interaction_at: now,
            last_user_interaction_at: now,
            last_explicit_interaction_at: None,
            activity_level: PetActivityLevel::Balanced,
            deep_sleep_active: false,
            next_deep_sleep_cursor_probe_at: now + DEEP_SLEEP_CURSOR_PROBE_INTERVAL,
            last_typing_at: None,
            typing_timestamps: VecDeque::with_capacity(12),
            last_petted_at: None,
            pet_streak: 0,
            last_cursor_pos: None,
            last_cursor_active_at: now,
            pending_return_greeting: false,
            next_care_at: now + CARE_REMINDER_INTERVAL,
            mischief_enabled: true,
            mischief_stage: 0,
            stage1_entered_at: None,
            next_mischief_cooldown_at: None,
            habit_cooldowns: HashMap::new(),
            last_habit_id: None,
            rng_state: 0x9E37_79B9_7F4A_7C15,
            line_index: 0,
            feed_line_index: 0,
            mini_note_index: 0,
            prank_cycle: 0,
            click_cycle: 0,
            big_click_cycle: 0,
            last_click_at: None,
            small_click_lock_until: None,
            big_action_until: None,
            last_click_bubble_at: None,
            pending_reminder: None,
            active_reminder_message: None,
            last_reminder_signal_at: None,
            routine_enabled: true,
            interactive_enabled: true,
            active_meal_slot: None,
            meal_wait_expires_at_ms: None,
            meal_eating_until: None,
            next_life_check_at: now + Duration::from_secs(5),
            mischief_hold_until: None,
            life_event_cooldown_until: None,
            last_wall_ms: crate::db::now_ms(),
            focus_mode: PetFocusMode::Normal,
            zone_mode: PetDesktopZoneMode::Free,
            strip_width_pct: 60,
            strip_align: PetStripAlign::Center,
            rpg_enabled: true,
            next_mouse_sample_at: now + Duration::from_secs(2),
            mouse_sample_interval_secs: 2,
            last_charge_cursor_pos: None,
            expedition_ends_at_ms: 0,
            system_metrics_enabled: false,
            next_metrics_sample_at: now + SYSTEM_METRICS_SAMPLE_INTERVAL,
            consecutive_high_cpu_samples: 0,
            last_high_cpu_alert_at: None,
            last_low_battery_alert_at: None,
            event_frequency: PetEventFrequency::Low,
            next_micro_event_at: PetEventFrequency::Low.next_delay(0x9E37_79B9).map(|d| now + d),
            micro_event_expires_at: None,
            last_micro_event_def_id: None,
            last_holiday_shown_date: None,
            sedentary_minutes: 0,
            sedentary_tracker: SedentaryTracker::new(now),
            active_toy_session: None,
            active_skit_session: None,
            last_skit_kind: None,
            scene_badge_clear_at: None,
            butterfly_toggle: false,
            hook_alert_since: None,
            autonomy_since_last_play: 0,
            last_autonomous_toy: 0,
            off_work_away: false,
            off_work_exit_dir: 1.0,
            menu_open: false,
            display_change_pending: false,
            pending_snap_move: None,
        }
    }

    /// Build the independent native desktop toy frame if a ball or active toy should be rendered
    /// outside the pet window in real desktop screen coordinates.
    fn active_native_toy_frame(&self) -> Option<NativeToyFrame> {
        if self.dragging
            || self.menu_open
            || self.off_work_away
            || self.focus_mode == PetFocusMode::Hidden
            || self.body.sleeping
        {
            return None;
        }
        let opacity = if self.focus_mode == PetFocusMode::Ghost {
            0.48
        } else {
            1.0
        };
        if let PetActivity::PlayingBall {
            ball_world_x,
            ball_height,
            ball_world_vx,
            ball_height_vy,
            ball_rot_rad,
            ..
        } = self.activity
        {
            if self.body.ball_active {
                let body_scale = sanitize_scale(self.body.current_scale);
                let stage = self.body.window_size.max(PET_WINDOW_SIZE);
                let floor_world_y = self.body.y + (stage - 14.0) * body_scale;
                let world_y = floor_world_y - ball_height * body_scale;
                let scale = if !self.cached_monitors.is_empty() {
                    monitor_scale_at(&self.cached_monitors, ball_world_x, world_y)
                } else {
                    body_scale
                };
                return Some(NativeToyFrame {
                    kind: NativeToyKind::Ball,
                    world_x: ball_world_x,
                    world_y,
                    scale,
                    vx: ball_world_vx,
                    vy: -ball_height_vy,
                    rot_rad: ball_rot_rad,
                    anim_t: (ball_rot_rad.abs() * 0.25) as f32,
                    height_above_floor: ball_height.max(0.0) as f32,
                    phase: 0,
                    count: 1,
                    caught: false,
                    clickable: false,
                    opacity,
                });
            }
        }
        if self.activity == PetActivity::PlayingToy {
            if let Some(session) = &self.active_toy_session {
                return session.native_frame(&self.body, &self.cached_monitors, opacity);
            }
        }
        None
    }

    /// State sent to the pet window; with interaction off or muted focus mode, no bubble is shown.
    fn dto(&self) -> DesktopPetStateDto {
        self.dto_at(Instant::now(), current_local_hour())
    }

    fn dto_at(&self, now: Instant, local_hour: u32) -> DesktopPetStateDto {
        let mut dto = self.body.to_dto();
        dto.focus_mode = self.focus_mode.as_str().to_string();
        if let Some(frame) = self.active_native_toy_frame() {
            dto.native_toy_active = true;
            dto.toy_world_x = Some(frame.world_x);
            dto.toy_world_y = Some(frame.world_y);
        }
        // While transitioning into an ordinary nap (playing pre-sleep yawn before `pose_reset_at`
        // settles into `pose = "sleep"`), expose `sleeping = false` in the visual DTO so frontend
        // sprites (e.g. `XiaomanSprite` paused={sleeping}) play the full yawn before curling up.
        if self.body.sleeping && self.body.pose != "sleep" && self.pose_reset_at.is_some() {
            dto.sleeping = false;
        }
        if !self.interactive_enabled || self.focus_mode == PetFocusMode::Muted {
            dto.bubble_text = None;
        }
        if !self.interactive_enabled || self.focus_mode != PetFocusMode::Normal {
            dto.active_micro_event = None;
        }
        if !self.rpg_enabled
            && dto
                .active_micro_event
                .as_ref()
                .map(|ev| ev.kind == "coin")
                .unwrap_or(false)
        {
            dto.active_micro_event = None;
        }
        if self.focus_mode == PetFocusMode::Hidden || self.off_work_away {
            dto.active_toy = None;
            dto.skit_prop = None;
            dto.scene_badge = None;
        } else if dto.scene_badge.is_none() {
            // State-bound static contextual badges (zero extra timers or wakeups!)
            if self.body.sleeping && self.is_night_asleep(local_hour) {
                dto.scene_badge = Some("night-moon".to_string());
            } else if !self.deep_sleep_active && !self.body.sleeping {
                if self.is_user_typing(now)
                    || matches!(
                        self.body.hook_state.as_deref(),
                        Some("working" | "running" | "coding" | "thinking")
                    )
                {
                    dto.scene_badge = Some("work-laptop".to_string());
                }
            }
        }
        let has_hook_badge = !dto.sleeping
            && !self.menu_open
            && self.focus_mode != PetFocusMode::Muted
            && self.focus_mode != PetFocusMode::Ghost
            && self.focus_mode != PetFocusMode::Hidden
            && dto
                .hook_state
                .as_deref()
                .map(|s| {
                    let t = s.trim();
                    !t.is_empty() && !t.eq_ignore_ascii_case("idle")
                })
                .unwrap_or(false)
            && dto
                .hook_summary
                .as_deref()
                .map(|s| !s.trim().is_empty())
                .unwrap_or(false);
        let has_bubble_overlay = dto.bubble_text.is_some() || has_hook_badge;
        let (placement, visible_top, wing_left, wing_right, wing_bottom) =
            compute_pet_bubble_layout(
                &self.cached_monitors,
                &self.body,
                has_bubble_overlay,
                self.menu_open,
                self.dragging,
            );
        dto.bubble_placement = placement;
        dto.visible_top_in_stage = visible_top;
        dto.bubble_wing_left = wing_left;
        dto.bubble_wing_right = wing_right;
        dto.bubble_wing_bottom = wing_bottom;
        dto
    }

    fn update_cached_monitors(&mut self, monitors: &[MonitorRect]) {
        if !monitors.is_empty() {
            self.cached_monitors = monitors.to_vec();
        }
    }

    /// Defer only expired background sampling timers (mouse charge + system metrics) during
    /// ordinary sleep (`NapSleep` / `deep_sleep_active`) without pushing `next_autonomy_at` forward,
    /// so Lively naps still wake cleanly on schedule.
    fn defer_sampling_deadlines(&mut self, now: Instant) {
        if self.next_mouse_sample_at <= now {
            self.next_mouse_sample_at = now + FULLSCREEN_CHECK_INTERVAL;
        }
        if self.next_metrics_sample_at <= now {
            self.next_metrics_sample_at = now + SYSTEM_METRICS_SAMPLE_INTERVAL;
        }
    }

    /// Defer expired background & autonomy wakeups while truly system-paused
    /// (`hidden || locked || fullscreen`) so `controller_loop` NEVER spins at `0ms`.
    fn defer_system_paused_deadlines(&mut self, now: Instant) {
        self.defer_sampling_deadlines(now);
        if let Some(due) = self.next_micro_event_at {
            if due <= now {
                self.next_micro_event_at = Some(now + Duration::from_secs(60));
            }
        }
        if self.next_life_check_at <= now {
            self.next_life_check_at = now + FULLSCREEN_CHECK_INTERVAL;
        }
        if self.next_care_at <= now {
            self.next_care_at = now + Duration::from_secs(60);
        }
        if self.next_autonomy_at <= now {
            self.next_autonomy_at = now + FULLSCREEN_CHECK_INTERVAL;
        }
        if self.next_deep_sleep_cursor_probe_at <= now {
            self.next_deep_sleep_cursor_probe_at = now + DEEP_SLEEP_CURSOR_PROBE_INTERVAL;
        }
    }

    /// Apply `pet_rpg_enabled` toggle cleanly: when turned off, immediately clear any active
    /// `"coin"` micro-event AND clear its matching speech bubble before emitting the DTO.
    fn apply_rpg_enabled_setting(&mut self, enabled: bool) -> bool {
        self.rpg_enabled = enabled;
        if enabled {
            return false;
        }
        if let Some(ev) = self
            .body
            .active_micro_event
            .as_ref()
            .filter(|e| e.kind == "coin")
            .cloned()
        {
            self.clear_active_micro_event();
            if self.body.bubble_text.as_deref() == Some(ev.bubble_text.as_str()) {
                self.body.bubble_text = None;
                self.body.bubble_kind = "chat".to_string();
                self.bubble_clear_at = None;
            }
            return true;
        }
        false
    }

    /// Cleanly re-arm low-frequency samplers when resuming from fullscreen or lock screen.
    fn reschedule_on_resume(&mut self, now: Instant) {
        self.last_charge_cursor_pos = None;
        self.mouse_sample_interval_secs = 2;
        self.next_mouse_sample_at = now + Duration::from_secs(2);
        self.next_metrics_sample_at = now + SYSTEM_METRICS_SAMPLE_INTERVAL;
    }

    fn has_active_hook(&self) -> bool {
        self.body
            .hook_state
            .as_deref()
            .map(|s| !s.is_empty() && s != "idle")
            .unwrap_or(false)
    }

    fn schedule_next_micro_event(&mut self, now: Instant) {
        let roll = self.next_rand();
        self.next_micro_event_at = self.event_frequency.next_delay(roll).map(|d| now + d);
    }

    fn clear_active_micro_event(&mut self) -> bool {
        let had = self.body.active_micro_event.take().is_some();
        self.micro_event_expires_at = None;
        had
    }

    fn can_trigger_micro_event(
        &self,
        now: Instant,
        is_fullscreen: bool,
        screen_locked: bool,
        has_active_reminder: bool,
    ) -> bool {
        self.event_frequency != PetEventFrequency::Off
            && self.interactive_enabled
            && self.focus_mode == PetFocusMode::Normal
            && !self.dragging
            && self.activity == PetActivity::Idle
            && !self.body.sleeping
            && !self.deep_sleep_active
            && !is_fullscreen
            && !screen_locked
            && !self.is_user_typing(now)
            && !has_active_reminder
            && self.pending_reminder.is_none()
            && !self.body.pomodoro_active
            && !self.has_active_hook()
            && !self.is_meal_active()
            && self.body.bubble_text.is_none()
            && self.body.active_micro_event.is_none()
    }

    fn evaluate_micro_event(
        &mut self,
        now: Instant,
        today: CivilDate,
        is_fullscreen: bool,
        screen_locked: bool,
        has_active_reminder: bool,
    ) -> bool {
        if self.event_frequency == PetEventFrequency::Off {
            self.next_micro_event_at = None;
            return false;
        }
        let Some(due) = self.next_micro_event_at else {
            self.schedule_next_micro_event(now);
            return false;
        };
        if now < due {
            return false;
        }
        if !self.can_trigger_micro_event(now, is_fullscreen, screen_locked, has_active_reminder) {
            let retry_secs = if self.deep_sleep_active || self.body.sleeping {
                300
            } else {
                60
            };
            self.next_micro_event_at = Some(now + Duration::from_secs(retry_secs));
            return false;
        }

        let holiday_shown = self.last_holiday_shown_date == Some(today);
        let roll_kind = self.next_rand();
        let roll_item = self.next_rand();
        let Some(def) = pet_events::select_micro_event(
            today,
            holiday_shown,
            self.rpg_enabled,
            self.last_micro_event_def_id.as_deref(),
            roll_kind,
            roll_item,
        ) else {
            self.schedule_next_micro_event(now);
            return false;
        };

        if def.kind == "holiday" {
            self.last_holiday_shown_date = Some(today);
        } else {
            self.last_micro_event_def_id = Some(def.id.clone());
        }
        self.schedule_next_micro_event(now);

        if def.kind == "coin" {
            let dto = pet_events::instantiate_micro_event_dto(def);
            self.body.bubble_kind = "care".to_string();
            self.body.bubble_text = Some(dto.bubble_text.clone());
            self.bubble_clear_at = Some(now + Duration::from_secs(8));
            self.body.active_micro_event = Some(dto);
            self.micro_event_expires_at = Some(now + MICRO_EVENT_LIFETIME);
            self.body.mood = "excited".to_string();
            self.body.pose = "happy".to_string();
            self.body.anim = "hop".to_string();
            self.pose_reset_at = Some(now + Duration::from_millis(2000));
            self.pending_reset_kind = RestSettleKind::Natural;
        } else {
            self.body.bubble_kind = if def.kind == "holiday" { "care" } else { "chat" }.to_string();
            self.body.bubble_text = Some(def.bubble_text.clone());
            self.bubble_clear_at = Some(now + Duration::from_secs(6));
            self.body.mood = if def.kind == "holiday" {
                "happy"
            } else {
                "cozy"
            }
            .to_string();
            if def.kind == "holiday" {
                self.body.pose = "happy".to_string();
                self.body.anim = "hop".to_string();
                self.pose_reset_at = Some(now + Duration::from_millis(2000));
                self.pending_reset_kind = RestSettleKind::Natural;
            }
        }
        true
    }

    fn take_claimable_micro_event(
        &mut self,
        event_id: &str,
        now: Instant,
    ) -> Result<PetMicroEventDto, String> {
        let trimmed = event_id.trim();
        if trimmed.is_empty() {
            return Err("无效的小事件 ID".to_string());
        }
        if let Some(exp) = self.micro_event_expires_at {
            if now > exp {
                self.clear_active_micro_event();
                return Err("该随机小事件已过期".to_string());
            }
        }
        let matches_claimable = self
            .body
            .active_micro_event
            .as_ref()
            .map(|ev| ev.id == trimmed && ev.kind == "coin")
            .unwrap_or(false);
        if !matches_claimable {
            return Err("该随机小事件已过期或已被领取".to_string());
        }
        self.micro_event_expires_at = None;
        self.body
            .active_micro_event
            .take()
            .ok_or_else(|| "该随机小事件已过期或已被领取".to_string())
    }

    fn evaluate_system_metrics(
        &mut self,
        now: Instant,
        snap: SystemMetricsSnapshot,
        is_fullscreen: bool,
        screen_locked: bool,
        has_active_reminder: bool,
    ) -> bool {
        if !self.system_metrics_enabled {
            self.consecutive_high_cpu_samples = 0;
            return false;
        }
        let high_cpu = snap
            .cpu_load_pct
            .map(|pct| pct > SYSTEM_HIGH_CPU_THRESHOLD_PCT)
            .unwrap_or(false);
        if high_cpu {
            self.consecutive_high_cpu_samples = self.consecutive_high_cpu_samples.saturating_add(1);
        } else {
            self.consecutive_high_cpu_samples = 0;
        }

        let bubble_suppressed = !self.interactive_enabled
            || self.focus_mode != PetFocusMode::Normal
            || self.body.sleeping
            || self.deep_sleep_active
            || self.is_user_typing(now)
            || is_fullscreen
            || screen_locked
            || has_active_reminder
            || self.pending_reminder.is_some()
            || self.body.bubble_text.is_some();

        if bubble_suppressed {
            return false;
        }

        let low_battery = snap
            .battery_pct
            .map(|pct| pct < SYSTEM_LOW_BATTERY_THRESHOLD_PCT)
            .unwrap_or(false)
            && snap.on_ac_power == Some(false);
        if low_battery {
            let cooldown_ok = self
                .last_low_battery_alert_at
                .map(|t| now.saturating_duration_since(t) >= SYSTEM_LOW_BATTERY_COOLDOWN)
                .unwrap_or(true);
            if cooldown_ok {
                self.last_low_battery_alert_at = Some(now);
                self.body.bubble_kind = "care".to_string();
                self.body.bubble_text = Some("电量低于 20% 啦，记得插电哦～".to_string());
                self.bubble_clear_at = Some(now + Duration::from_secs(6));
                self.body.mood = "needy".to_string();
                return true;
            }
        }

        if self.consecutive_high_cpu_samples >= 2 {
            let cooldown_ok = self
                .last_high_cpu_alert_at
                .map(|t| now.saturating_duration_since(t) >= SYSTEM_HIGH_CPU_COOLDOWN)
                .unwrap_or(true);
            if cooldown_ok {
                self.last_high_cpu_alert_at = Some(now);
                self.consecutive_high_cpu_samples = 0;
                self.body.bubble_kind = "care".to_string();
                self.body.bubble_text = Some("电脑正在努力搬砖中，我也来打气！".to_string());
                self.bubble_clear_at = Some(now + Duration::from_secs(6));
                self.body.mood = "happy".to_string();
                return true;
            }
        }

        false
    }

    fn evaluate_sedentary(
        &mut self,
        now: Instant,
        is_fullscreen: bool,
        screen_locked: bool,
        has_active_reminder: bool,
    ) -> bool {
        let is_resting = self.deep_sleep_active
            || screen_locked
            || self.focus_mode == PetFocusMode::Hidden
            || self.off_work_away;
        let suppressed = !self.interactive_enabled
            || self.focus_mode == PetFocusMode::Muted
            || self.focus_mode == PetFocusMode::Hidden
            || self.off_work_away
            || self.is_user_typing(now)
            || is_fullscreen
            || screen_locked
            || has_active_reminder
            || self.pending_reminder.is_some()
            || self.body.bubble_text.is_some();

        if let Some(msg) =
            self.sedentary_tracker
                .evaluate(now, self.sedentary_minutes, is_resting, suppressed)
        {
            self.body.bubble_kind = "care".to_string();
            self.body.bubble_text = Some(msg);
            self.bubble_clear_at = Some(now + Duration::from_secs(7));
            self.body.mood = "cozy".to_string();
            return true;
        }
        false
    }

    fn apply_rpg_snapshot(&mut self, snap: &PetRpgPetSnapshot) -> bool {
        let mut changed = false;
        if self.body.pending_boxes != snap.pending_boxes {
            self.body.pending_boxes = snap.pending_boxes;
            changed = true;
        }
        if self.body.pomodoro_active != snap.pomodoro_active {
            self.body.pomodoro_active = snap.pomodoro_active;
            if snap.pomodoro_active
                && (matches!(
                    self.activity,
                    PetActivity::PlayingToy | PetActivity::PerformingSkit
                ) || self.body.active_toy.is_some()
                    || self.body.skit_prop.is_some())
            {
                self.clear_toy_and_skit();
                if self.activity == PetActivity::Idle && !self.dragging {
                    self.settle_to_rest(
                        Instant::now(),
                        current_local_hour(),
                        RestSettleKind::Preserve,
                    );
                }
            }
            changed = true;
        }
        if self.body.pomodoro_ends_at_ms != snap.pomodoro_ends_at_ms {
            self.body.pomodoro_ends_at_ms = snap.pomodoro_ends_at_ms;
            changed = true;
        }
        if self.body.pomodoro_note_id != snap.pomodoro_note_id {
            self.body.pomodoro_note_id = snap.pomodoro_note_id.clone();
            changed = true;
        }
        if self.body.pomodoro_note_title != snap.pomodoro_note_title {
            self.body.pomodoro_note_title = snap.pomodoro_note_title.clone();
            changed = true;
        }
        let mirrored_aff = snap.bond.clamp(0, 100);
        if self.body.affection != mirrored_aff {
            self.body.affection = mirrored_aff;
            changed = true;
        }
        if self.body.active_props != snap.active_props {
            self.body.active_props = snap.active_props.clone();
            changed = true;
        }
        if self.body.expedition_active != snap.expedition_active {
            self.body.expedition_active = snap.expedition_active;
            changed = true;
        }
        if self.expedition_ends_at_ms != snap.expedition_ends_at_ms {
            self.expedition_ends_at_ms = snap.expedition_ends_at_ms;
        }
        changed
    }

    /// Smoothly guide the pet back onto the floor and inside `[min_x, max_x]` when `bottom-strip`
    /// mode is active (zero teleport!). Returns `true` if a smooth transition was started.
    fn ensure_inside_bottom_strip_smooth(&mut self, now: Instant, monitors: &[MonitorRect]) -> bool {
        if self.zone_mode != PetDesktopZoneMode::BottomStrip || monitors.is_empty() {
            return false;
        }
        if self.dragging {
            return false;
        }
        let pet_size = self.body.effective_window_size();
        let Some(idx) =
            find_nearest_monitor_index(monitors, self.body.center_x(), self.body.center_y())
        else {
            return false;
        };
        let mon = &monitors[idx];
        let (min_x, max_x) =
            compute_bottom_strip_x_bounds(mon, pet_size, self.strip_width_pct, self.strip_align);

        // If perched or climbing, hop smoothly down to floor first (no wall catch!).
        if matches!(
            self.body.surface,
            PetSurface::WindowTop | PetSurface::ClimbLeft | PetSurface::ClimbRight
        ) || matches!(self.activity, PetActivity::Mantling | PetActivity::Climbing)
        {
            let scale = self.body.current_scale.clamp(0.5, 4.0);
            let target_x = self.body.x.clamp(min_x, max_x);
            let dir = if target_x < self.body.x { -1.0 } else { 1.0 };
            self.body.anchored_window = None;
            self.body.screen_edge_climb = None;
            self.body.mantle = None;
            self.body.surface = PetSurface::Air;
            self.body.vx = if (target_x - self.body.x).abs() > 8.0 {
                dir * 140.0 * scale
            } else {
                0.0
            };
            self.body.vy = -120.0 * scale;
            self.body.pose = "fall".to_string();
            self.body.anim = "fall".to_string();
            self.activity = PetActivity::Airborne {
                allow_wall_catch: false,
            };
            return true;
        }

        if self.body.surface == PetSurface::Floor
            && (self.body.x < min_x - 1.0 || self.body.x > max_x + 1.0)
        {
            let target_x = self.body.x.clamp(min_x, max_x);
            self.body.chasing_cursor = false;
            self.body.ball_active = false;
            self.body.sleeping = false;
            self.body.facing = if target_x < self.body.x {
                PetFacing::Left
            } else {
                PetFacing::Right
            };
            self.body.pose = "walk".to_string();
            self.body.anim = "walk".to_string();
            self.activity = PetActivity::DodgeCorner {
                target_x,
                until: now + Duration::from_secs(12),
            };
            return true;
        }
        false
    }

    fn next_rand(&mut self) -> u64 {
        let mut x = self.rng_state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng_state = x;
        x
    }

    fn next_autonomy_delay(&mut self) -> Duration {
        let secs = match self.activity_level {
            PetActivityLevel::Quiet => 60 + (self.next_rand() % 61), // 60..=120s
            PetActivityLevel::Balanced => 25 + (self.next_rand() % 24), // 25..=48s
            PetActivityLevel::Lively => 16 + (self.next_rand() % 17), // 16..=32s
        };
        Duration::from_secs(secs)
    }

    fn nap_sleep_duration(&mut self) -> Duration {
        match self.activity_level {
            PetActivityLevel::Quiet => Duration::from_secs(1800),
            PetActivityLevel::Balanced => Duration::from_secs(60 + (self.next_rand() % 61)), // 60..=120s
            PetActivityLevel::Lively => Duration::from_secs(45 + (self.next_rand() % 31)), // 45..=75s
        }
    }

    fn deep_sleep_backoff(&mut self) -> Duration {
        match self.activity_level {
            PetActivityLevel::Quiet => Duration::from_secs(1800),
            PetActivityLevel::Balanced => Duration::from_secs(600 + (self.next_rand() % 301)), // 600..=900s
            PetActivityLevel::Lively => self.next_autonomy_delay(),
        }
    }

    fn record_user_activity(&mut self, now: Instant) {
        self.last_user_interaction_at = now;
        self.last_cursor_active_at = self.last_cursor_active_at.max(now);
        self.deep_sleep_active = false;
        self.body.sleeping = false;
    }

    /// Whether the 30s lightweight cursor probe should be armed during daytime Balanced deep sleep.
    /// Quiet mode keeps it off (ultra battery-saving) and late-night sleep is never broken by cursor motion.
    fn should_probe_cursor_in_deep_sleep(&self, system_paused: bool, local_hour: u32) -> bool {
        self.activity == PetActivity::Idle
            && self.interactive_enabled
            && self.deep_sleep_active
            && self.activity_level == PetActivityLevel::Balanced
            && !system_paused
            && !self.is_night_asleep(local_hour)
    }

    /// Whether the 15s fullscreen exit recheck should be armed while `fullscreen_active` is true in `Idle`.
    /// Allows fullscreen-interrupted ordinary naps (`body.sleeping && !deep_sleep_active`) to detect
    /// fullscreen exit and resume cleanly, while keeping deep sleep and late-night sleep at zero scans.
    fn should_recheck_fullscreen_when_idle(
        &self,
        fullscreen_active: bool,
        screen_locked: bool,
        local_hour: u32,
    ) -> bool {
        fullscreen_active
            && !screen_locked
            && !self.deep_sleep_active
            && !self.is_night_asleep(local_hour)
    }

    /// Whether an expired ordinary daytime nap (`body.sleeping && !deep_sleep_active`) should
    /// refresh cursor presence & fullscreen state before `evaluate_deep_idle_sleep` runs.
    fn should_refresh_on_nap_wake(
        &self,
        now: Instant,
        system_paused: bool,
        local_hour: u32,
    ) -> bool {
        self.interactive_enabled
            && !system_paused
            && self.body.sleeping
            && !self.deep_sleep_active
            && !self.is_night_asleep(local_hour)
            && now >= self.next_autonomy_at
    }

    /// Wake smoothly from daytime Balanced deep sleep when the user returns to the desk and moves the cursor.
    /// Returns `true` if the pet woke up and its DTO should be emitted.
    fn wake_from_deep_sleep_on_cursor_return(&mut self, now: Instant, local_hour: u32) -> bool {
        if !self.deep_sleep_active
            || self.activity_level != PetActivityLevel::Balanced
            || self.is_night_asleep(local_hour)
        {
            return false;
        }
        self.deep_sleep_active = false;
        self.body.sleeping = false;
        if self.activity == PetActivity::Idle && !self.dragging {
            self.settle_to_rest(now, local_hour, RestSettleKind::Natural);
        }
        self.next_autonomy_at = now + Duration::from_secs(4);
        self.next_mouse_sample_at = now + Duration::from_secs(2);
        self.mouse_sample_interval_secs = 2;
        self.last_charge_cursor_pos = None;
        true
    }

    /// Apply a new `PetActivityLevel`, immediately waking the pet when switching to a livelier mode
    /// while asleep. Returns `true` if visible state changed and should be emitted.
    fn apply_activity_level_setting(
        &mut self,
        next_level: PetActivityLevel,
        now: Instant,
        local_hour: u32,
    ) -> bool {
        if self.activity_level == next_level {
            return false;
        }
        self.activity_level = next_level;
        let should_wake = (self.activity_level == PetActivityLevel::Lively
            && (self.deep_sleep_active || self.body.sleeping))
            || (self.activity_level == PetActivityLevel::Balanced && self.deep_sleep_active);
        if should_wake {
            self.record_user_activity(now);
            self.last_cursor_active_at = now;
            if self.activity == PetActivity::Idle && !self.dragging {
                self.settle_to_rest(now, local_hour, RestSettleKind::Natural);
            }
            let delay = self.next_autonomy_delay().min(Duration::from_secs(10));
            self.next_autonomy_at = now + delay;
            true
        } else {
            let delay = self.next_autonomy_delay();
            self.next_autonomy_at = now + delay;
            false
        }
    }

    /// Evaluate mouse-aware smart idle deep-sleep backoff when idle on floor without user or cursor activity.
    /// Quiet: >= 180s, Balanced: >= 300s, Lively: never enters deep sleep.
    /// Returns `(in_deep_sleep, state_changed)`.
    fn evaluate_deep_idle_sleep(
        &mut self,
        now: Instant,
        has_active_reminder: bool,
    ) -> (bool, bool) {
        let Some(threshold) = self.activity_level.deep_idle_sleep_threshold() else {
            return (false, false);
        };
        if !self.interactive_enabled
            || self.dragging
            || self.activity != PetActivity::Idle
            || self.body.surface != PetSurface::Floor
            || self.body.chasing_cursor
            || has_active_reminder
            || self.pending_reminder.is_some()
            || self.is_meal_active()
            || self.is_user_typing(now)
        {
            return (false, false);
        }

        let last_activity = self.last_user_interaction_at.max(self.last_cursor_active_at);
        if now.saturating_duration_since(last_activity) < threshold {
            return (false, false);
        }

        let backoff = self.deep_sleep_backoff();
        self.next_autonomy_at = now + backoff;

        if !self.deep_sleep_active || !self.body.sleeping {
            self.clear_toy_and_skit();
            self.body.sleeping = true;
            self.deep_sleep_active = true;
            self.next_deep_sleep_cursor_probe_at = now + DEEP_SLEEP_CURSOR_PROBE_INTERVAL;
            self.body.mood = "sleepy".to_string();
            self.body.pose = "sleep".to_string();
            self.body.anim = "none".to_string();
            self.next_rest_pose_at = None;
            crate::diagnostics::record_pet_deep_sleep();
            (true, true)
        } else {
            (true, false)
        }
    }

    fn rest_pose_context(&self, now: Instant, local_hour: u32) -> RestPoseContext {
        let recent_interaction = self
            .last_explicit_interaction_at
            .map(|t| {
                now.saturating_duration_since(t)
                    < Duration::from_secs(RECENT_INTERACTION_WINDOW_SECS)
            })
            .unwrap_or(false);
        RestPoseContext {
            profile: self.habit_profile,
            time_band: HabitTimeBand::from_hour(local_hour),
            recent_interaction,
            recent_return: self.pending_return_greeting,
            allow_lie: true,
        }
    }

    fn schedule_next_rest_pose(&mut self, now: Instant, local_hour: u32, after_move_stand: bool) {
        let cur = RestPose::parse(&self.body.pose).unwrap_or(self.last_rest_pose);
        let ctx = self.rest_pose_context(now, local_hour);
        let roll = self.next_rand();
        let dwell = pick_rest_dwell(cur, &ctx, after_move_stand, roll);
        self.next_rest_pose_at = Some(now + dwell);
    }

    /// Unified resting settle entry point (replaces scattered hardcoded `body.pose = "sit"`).
    fn settle_to_rest(&mut self, now: Instant, local_hour: u32, kind: RestSettleKind) {
        // Interaction off: after a user drag or menu command, go back to the last rest pose
        // without arming the next rest-pose rotation.
        let quiet = !self.interactive_enabled;
        let kind = if quiet { RestSettleKind::Preserve } else { kind };
        if quiet {
            self.pending_sit_after_move = false;
            self.next_rest_pose_at = None;
        }
        self.pose_reset_at = None;
        self.big_action_until = None;
        self.small_click_lock_until = None;
        self.body.typing_pace = "normal".to_string();
        if self.mischief_stage == 1 {
            self.body.pose = "worried".to_string();
            self.body.anim = "pout".to_string();
            self.pending_sit_after_move = false;
            return;
        }
        if self.body.sleeping {
            self.body.pose = "sleep".to_string();
            self.body.anim = "none".to_string();
            self.next_rest_pose_at = None;
            return;
        }
        if !matches!(self.body.surface, PetSurface::Floor | PetSurface::WindowTop) {
            return;
        }

        let ctx = self.rest_pose_context(now, local_hour);
        let next = match kind {
            RestSettleKind::AfterMove => {
                self.pending_sit_after_move = true;
                RestPose::Stand
            }
            RestSettleKind::ExplicitSit => {
                self.pending_sit_after_move = false;
                RestPose::Sit
            }
            RestSettleKind::EnterLie => {
                self.pending_sit_after_move = false;
                RestPose::Lie
            }
            RestSettleKind::Natural => {
                self.pending_sit_after_move = false;
                let from = RestPose::parse(&self.body.pose).or(Some(self.last_rest_pose));
                let roll = self.next_rand();
                pick_natural_rest_pose(&ctx, from, roll)
            }
            RestSettleKind::Preserve => self.last_rest_pose,
        };

        self.body.pose = next.as_str().to_string();
        self.body.anim = "none".to_string();
        self.last_rest_pose = next;
        if self.mischief_stage == 0 {
            self.body.mood = "cozy".to_string();
        }
        if quiet {
            return;
        }
        if kind != RestSettleKind::Preserve || self.next_rest_pose_at.is_none() {
            self.schedule_next_rest_pose(now, local_hour, kind == RestSettleKind::AfterMove);
        }
    }

    /// Returns `true` only when no higher-priority state (drag, climb, fall, petted, typing,
    /// bubble, worried/needy, sleep, habit/temporary action) is active.
    fn can_rotate_rest_pose_at(&self, now: Instant) -> bool {
        self.interactive_enabled
            && !self.dragging
            && self.activity == PetActivity::Idle
            && !self.body.sleeping
            && self.pose_reset_at.is_none()
            && self.body.bubble_text.is_none()
            && !self.is_user_typing(now)
            && self.mischief_stage != 1
            && self.body.anim == "none"
            && matches!(self.body.surface, PetSurface::Floor | PetSurface::WindowTop)
            && RestPose::parse(&self.body.pose).is_some()
    }

    /// Evaluate adjacent idle rest-pose rotation when its deadline expires.
    /// Does NOT touch `last_interaction_at`, preserving existing sleep/mischief schedules.
    fn evaluate_rest_pose_rotation(&mut self, now: Instant, local_hour: u32) -> bool {
        if !self.can_rotate_rest_pose_at(now) {
            return false;
        }
        let Some(cur) = RestPose::parse(&self.body.pose) else {
            return false;
        };
        let Some(due) = self.next_rest_pose_at else {
            self.schedule_next_rest_pose(now, local_hour, self.pending_sit_after_move);
            return false;
        };
        if now < due {
            return false;
        }
        let ctx = self.rest_pose_context(now, local_hour);
        let roll = self.next_rand();
        let next = pick_next_rest_pose(cur, &ctx, self.pending_sit_after_move, roll);
        self.pending_sit_after_move = false;
        self.body.pose = next.as_str().to_string();
        self.last_rest_pose = next;
        self.schedule_next_rest_pose(now, local_hour, false);
        true
    }

    fn is_user_typing(&self, now: Instant) -> bool {
        self.last_typing_at
            .map(|t| now.saturating_duration_since(t) < TYPING_QUIET_GUARD)
            .unwrap_or(false)
    }

    fn record_typing_signal(&mut self, now: Instant) -> &'static str {
        self.last_typing_at = Some(now);
        while let Some(&front) = self.typing_timestamps.front() {
            if now.saturating_duration_since(front) > TYPING_BURST_WINDOW {
                self.typing_timestamps.pop_front();
            } else {
                break;
            }
        }
        self.typing_timestamps.push_back(now);
        if self.typing_timestamps.len() >= 4 {
            "fast"
        } else {
            "normal"
        }
    }

    #[cfg(test)]
    fn update_cursor_presence(&mut self, cursor: Option<(f64, f64)>, now: Instant) -> bool {
        self.update_cursor_presence_scaled(cursor, 1.0, now)
    }

    fn update_cursor_presence_scaled(
        &mut self,
        cursor: Option<(f64, f64)>,
        scale: f64,
        now: Instant,
    ) -> bool {
        let Some(pos) = cursor else {
            return false;
        };
        let min_dist = scaled_cursor_move_threshold(scale);
        if let Some(prev) = self.last_cursor_pos {
            if (pos.0 - prev.0).hypot(pos.1 - prev.1) >= min_dist {
                if now.saturating_duration_since(self.last_cursor_active_at)
                    >= RETURN_ABSENCE_THRESHOLD
                {
                    self.pending_return_greeting = true;
                }
                self.last_cursor_active_at = now;
                self.last_cursor_pos = Some(pos);
                return true;
            }
        } else {
            self.last_cursor_pos = Some(pos);
            self.last_cursor_active_at = now;
        }
        false
    }

    fn concrete_species(&self) -> &'static str {
        pet_memory::resolve_concrete_species(&self.pet_id, &self.skin_id).unwrap_or("puppy")
    }

    fn is_meal_waiting(&self) -> bool {
        self.body.bowl_state == "waiting"
    }

    fn is_meal_active(&self) -> bool {
        self.body.bowl_state != "none"
    }

    fn clear_meal_bowl(&mut self) -> bool {
        let had = self.body.bowl_state != "none"
            || self.active_meal_slot.is_some()
            || self.meal_wait_expires_at_ms.is_some()
            || self.meal_eating_until.is_some();
        self.body.bowl_state = "none".to_string();
        self.active_meal_slot = None;
        self.meal_wait_expires_at_ms = None;
        self.meal_eating_until = None;
        had
    }

    fn can_trigger_life_event(&self, now: Instant, local_hour: u32, is_fullscreen: bool) -> bool {
        if self.dragging
            || self.activity != PetActivity::Idle
            || self.is_meal_active()
            || self.is_user_typing(now)
            || is_fullscreen
            || crate::reminder::has_active_reminders()
            || self.pending_reminder.is_some()
            || self.should_suppress_overdue_after_reminder(now)
            || self.body.bubble_text.is_some()
            || self.pose_reset_at.is_some()
            || self.big_action_until.map(|t| now < t).unwrap_or(false)
            || self.body.pose == "worried"
            || self.mischief_stage > 0
            || !matches!(self.body.surface, PetSurface::Floor | PetSurface::WindowTop)
            || self
                .life_event_cooldown_until
                .map(|t| now < t)
                .unwrap_or(false)
        {
            return false;
        }
        // Stay peacefully asleep during deep idle or late-night hours; allow waking for daytime life events.
        if self.deep_sleep_active
            || (self.body.sleeping && pet_memory::is_late_night_hour(local_hour as u8))
        {
            return false;
        }
        true
    }

    fn apply_life_event(&mut self, now: Instant, event: PetLifeEventDto) {
        self.body.sleeping = false;
        self.body.companion_days = event.companion_days.max(1);
        self.body.bubble_kind = event.bubble_kind;
        self.body.bubble_text = Some(event.text);
        self.life_event_cooldown_until = Some(now + Duration::from_secs(20));

        match event.kind.as_str() {
            "anniversary" => {
                self.clear_meal_bowl();
                let dur_ms = anim_visual_duration_ms("celebrate", self.is_xiaoman());
                self.body.mood = "excited".to_string();
                self.body.pose = "happy".to_string();
                self.body.anim = "celebrate".to_string();
                let until = now + Duration::from_millis(dur_ms);
                self.pose_reset_at = Some(until);
                self.big_action_until = Some(until);
                self.pending_reset_kind = RestSettleKind::Natural;
                self.bubble_clear_at = Some(now + Duration::from_millis(5400));
            }
            "meal-wait" => {
                self.body.bowl_state = "waiting".to_string();
                self.active_meal_slot = event.meal_slot.as_deref().and_then(MealSlot::parse);
                self.meal_wait_expires_at_ms = event.meal_expires_at_ms;
                self.meal_eating_until = None;
                let dur_ms = anim_visual_duration_ms("perk", self.is_xiaoman());
                self.body.mood = "cozy".to_string();
                self.body.pose = self.last_rest_pose.as_str().to_string();
                self.body.anim = "perk".to_string();
                self.pose_reset_at = Some(now + Duration::from_millis(dur_ms));
                self.pending_reset_kind = RestSettleKind::Preserve;
                self.bubble_clear_at = Some(now + Duration::from_millis(4800));
            }
            "morning-stretch" => {
                let dur_ms = anim_visual_duration_ms("stretch", self.is_xiaoman());
                self.body.mood = "cozy".to_string();
                self.body.pose = "stand".to_string();
                self.body.anim = "stretch".to_string();
                let until = now + Duration::from_millis(dur_ms);
                self.pose_reset_at = Some(until);
                self.big_action_until = Some(until);
                self.pending_reset_kind = RestSettleKind::Natural;
                self.bubble_clear_at = Some(now + Duration::from_millis(4200));
            }
            _ => {
                // Memory line
                let dur_ms = anim_visual_duration_ms("perk", self.is_xiaoman());
                self.body.mood = "cozy".to_string();
                self.body.pose = self.last_rest_pose.as_str().to_string();
                self.body.anim = "perk".to_string();
                self.pose_reset_at = Some(now + Duration::from_millis(dur_ms));
                self.pending_reset_kind = RestSettleKind::Preserve;
                self.bubble_clear_at = Some(now + Duration::from_millis(5000));
            }
        }
        let delay = self.next_autonomy_delay();
        self.next_autonomy_at = now + delay;
    }

    fn pick_from(&mut self, pool: &[&'static str]) -> String {
        let idx = self.line_index % pool.len();
        self.line_index = self.line_index.wrapping_add(1);
        pool[idx].to_string()
    }

    fn is_xiaoman(&self) -> bool {
        self.pet_id == "xiaoman"
    }

    fn next_warm_bubble(&mut self) -> String {
        let pool = if self.is_xiaoman() {
            XIAOMAN_WARM_LINES
        } else if self.body.affection >= 75 {
            WARM_LINES_TIER_2
        } else if self.body.affection >= 40 {
            WARM_LINES_TIER_1
        } else {
            WARM_LINES_TIER_0
        };
        self.pick_from(pool)
    }

    fn next_feed_bubble(&mut self) -> String {
        let pool = pet_memory::meal_eat_lines(self.concrete_species());
        let idx = self.feed_line_index % pool.len();
        self.feed_line_index = self.feed_line_index.wrapping_add(1);
        pool[idx].to_string()
    }

    fn next_mini_note(&mut self) -> String {
        let idx = self.mini_note_index % HEALING_MINI_NOTES.len();
        self.mini_note_index = self.mini_note_index.wrapping_add(1);
        HEALING_MINI_NOTES[idx].to_string()
    }

    fn apply_affection_delta(&mut self, delta: i64) -> i64 {
        self.body.affection = (self.body.affection + delta).clamp(0, 100);
        self.body.affection
    }

    /// Clear any active toy, skit, skit prop, and transient scene badge immediately.
    fn clear_toy_and_skit(&mut self) {
        self.active_toy_session = None;
        self.active_skit_session = None;
        self.body.active_toy = None;
        self.body.skit_prop = None;
        self.body.scene_badge = None;
        self.scene_badge_clear_at = None;
        if matches!(
            self.activity,
            PetActivity::PlayingToy
                | PetActivity::PerformingSkit
                | PetActivity::TaxiCommute { .. }
        ) {
            self.body.vx = 0.0;
            self.body.vy = 0.0;
            if self.body.surface == PetSurface::Air {
                self.body.vy = 20.0;
                self.activity = PetActivity::Airborne {
                    allow_wall_catch: false,
                };
            } else {
                self.activity = PetActivity::Idle;
            }
        }
    }

    /// Clean up active toy/skit/ball/taxi when OS screen lock engages, returning an emit-ready DTO
    /// so stale toys, boxes, or gifts are flushed to the WebView before sleeping on the Condvar.
    fn cleanup_on_screen_lock(
        &mut self,
        now: Instant,
        local_hour: u32,
    ) -> Option<DesktopPetStateDto> {
        let needs_clear = matches!(
            self.activity,
            PetActivity::PlayingToy
                | PetActivity::PerformingSkit
                | PetActivity::PlayingBall { .. }
                | PetActivity::TaxiCommute { .. }
        ) || self.body.active_toy.is_some()
            || self.body.skit_prop.is_some()
            || self.body.ball_active;
        self.sedentary_tracker.note_resting(now);
        self.defer_system_paused_deadlines(now);
        if !needs_clear {
            return None;
        }
        self.body.ball_active = false;
        if matches!(self.activity, PetActivity::PlayingBall { .. }) {
            self.body.vx = 0.0;
            self.activity = PetActivity::Idle;
        }
        self.clear_toy_and_skit();
        if self.activity == PetActivity::Idle {
            self.settle_to_rest(now, local_hour, RestSettleKind::Preserve);
        }
        Some(self.dto_at(now, local_hour))
    }

    /// Returns `true` only when the active toy or skit genuinely reads cursor coordinates
    /// (`Laser`, `EdgePeekaboo`, `TreasureHunt`), avoiding needless OS cursor queries otherwise.
    fn active_toy_or_skit_needs_cursor(&self) -> bool {
        match self.activity {
            PetActivity::PlayingToy => {
                matches!(self.active_toy_session, Some(ToySession::Laser(_)))
            }
            PetActivity::PerformingSkit => matches!(
                self.active_skit_session,
                Some(SkitSession::EdgePeekaboo { .. } | SkitSession::TreasureHunt { .. })
            ),
            _ => false,
        }
    }

    fn set_transient_scene_badge(&mut self, badge: &str, now: Instant, duration: Duration) {
        self.body.scene_badge = Some(badge.to_string());
        self.scene_badge_clear_at = Some(now + duration);
    }

    fn can_trigger_autonomous_skit(
        &self,
        now: Instant,
        local_hour: u32,
        is_fullscreen: bool,
        has_active_reminder: bool,
    ) -> bool {
        let in_hook_alert_backoff = matches!(
            self.body.hook_state.as_deref(),
            Some("needs_attention" | "attention" | "error")
        ) && self
            .hook_alert_since
            .map(|since| now.saturating_duration_since(since) < HOOK_ALERT_SKIT_BACKOFF)
            .unwrap_or(true);

        self.interactive_enabled
            && matches!(self.focus_mode, PetFocusMode::Normal | PetFocusMode::Muted)
            && !self.dragging
            && self.activity == PetActivity::Idle
            && !self.deep_sleep_active
            && !self.is_night_asleep(local_hour)
            && !is_fullscreen
            && !self.body.pomodoro_active
            && !self.is_meal_active()
            && !self.is_user_typing(now)
            && !has_active_reminder
            && self.pending_reminder.is_none()
            && !in_hook_alert_backoff
    }

    fn should_force_autonomous_play(&self, can_play: bool) -> bool {
        can_play
            && !self.pending_return_greeting
            && self.autonomy_since_last_play >= AUTONOMY_PLAY_PITY_THRESHOLD
    }

    /// Launch an autonomous playful toy (wild butterfly, floating bubbles, or species throw)
    /// or multi-stage skit while avoiding immediate repeats and resetting the anti-drought counter.
    fn start_autonomous_play(
        &mut self,
        now: Instant,
        monitors: &[MonitorRect],
        local_hour: u32,
    ) -> bool {
        if self.focus_mode == PetFocusMode::Hidden {
            self.clear_toy_and_skit();
            return false;
        }
        let prev_explicit = self.last_explicit_interaction_at;
        let branch = self.next_rand() & 1;
        let started = if branch == 0 {
            let pool: Vec<u8> = [1u8, 2u8, 3u8]
                .into_iter()
                .filter(|&c| c != self.last_autonomous_toy)
                .collect();
            let pick = pool[(self.next_rand() as usize) % pool.len()];
            self.last_autonomous_toy = pick;
            match pick {
                1 => self.start_toy_floating(
                    now,
                    monitors,
                    Some("butterfly"),
                    TOY_WILD_BUTTERFLY_DURATION,
                    Some("咦！飞来一只小蝴蝶 🦋"),
                ),
                2 => self.start_toy_floating(
                    now,
                    monitors,
                    Some("bubbles"),
                    TOY_AUTONOMOUS_BUBBLES_DURATION,
                    Some("哇，飘来一串泡泡 🫧"),
                ),
                _ => self.start_toy_throw(now, monitors),
            }
        } else {
            let ok = self.start_skit(now, monitors, local_hour, None);
            if ok && self.last_skit_kind == Some(SkitKind::WildButterfly) {
                self.last_autonomous_toy = 1;
            }
            ok
        };
        // Autonomous play must not spoof an explicit user interaction timestamp.
        self.last_explicit_interaction_at = prev_explicit;
        if started {
            self.autonomy_since_last_play = 0;
        }
        let _ = self.take_pending_snap_move();
        started
    }

    fn ground_air_or_climb_to_floor(
        &mut self,
        monitors: &[MonitorRect],
    ) -> Option<(f64, f64, f64, f64)> {
        if !matches!(
            self.body.surface,
            PetSurface::Air | PetSurface::ClimbLeft | PetSurface::ClimbRight
        ) {
            return None;
        }
        self.body.anchored_window = None;
        self.body.screen_edge_climb = None;
        self.body.mantle = None;
        self.body.vx = 0.0;
        self.body.vy = 0.0;
        self.body.surface = PetSurface::Floor;
        if let Some(idx) =
            find_nearest_monitor_index(monitors, self.body.center_x(), self.body.center_y())
        {
            let mon = &monitors[idx];
            self.body
                .sync_scale_preserving_feet(sanitize_scale(mon.scale_factor));
            let pet_sz = self.body.effective_window_size();
            let min_x = mon.work_x;
            let max_x = (mon.work_x + mon.work_width - pet_sz).max(min_x);
            self.body.x = self.body.x.clamp(min_x, max_x);
            self.body.y = (mon.work_y + mon.work_height - pet_sz).max(mon.work_y);
        }
        Some((
            self.body.x,
            self.body.y,
            self.body.window_size,
            self.body.current_scale,
        ))
    }

    fn take_pending_snap_move(&mut self) -> Option<(f64, f64, f64, f64)> {
        self.pending_snap_move.take()
    }

    fn prepare_for_toy_or_skit(
        &mut self,
        now: Instant,
        monitors: &[MonitorRect],
    ) -> Option<(f64, f64, f64, f64)> {
        self.pending_snap_move = None;
        self.clear_meal_bowl();
        self.forgive_and_calm(now);
        self.clear_toy_and_skit();
        self.body.sleeping = false;
        self.deep_sleep_active = false;
        self.body.chasing_cursor = false;
        self.body.ball_active = false;
        self.body.screen_edge_climb = None;
        self.body.mantle = None;
        self.body.vx = 0.0;
        self.body.vy = 0.0;
        self.pose_reset_at = None;
        let snapped = self.ground_air_or_climb_to_floor(monitors);
        self.pending_snap_move = snapped;
        snapped
    }

    fn start_toy_laser(
        &mut self,
        now: Instant,
        monitors: &[MonitorRect],
        cursor: Option<(f64, f64)>,
    ) -> bool {
        if self.focus_mode == PetFocusMode::Hidden {
            self.clear_toy_and_skit();
            return false;
        }
        let snapped = self.prepare_for_toy_or_skit(now, monitors);
        self.last_explicit_interaction_at = Some(now);
        let rng = self.next_rand();
        let session = ToySession::start_laser(
            now,
            &mut self.body,
            monitors,
            self.zone_mode,
            self.strip_width_pct,
            self.strip_align,
            cursor,
            rng,
        );
        self.active_toy_session = Some(session);
        self.activity = PetActivity::PlayingToy;
        self.body.bubble_kind = "chat".to_string();
        self.body.bubble_text = Some("红点点来啦！抓到算我赢 🔴".to_string());
        self.bubble_clear_at = Some(now + Duration::from_millis(2400));
        if snapped.is_some() {
            self.pending_snap_move = Some((
                self.body.x,
                self.body.y,
                self.body.window_size,
                self.body.current_scale,
            ));
        }
        true
    }

    fn start_toy_floating(
        &mut self,
        now: Instant,
        monitors: &[MonitorRect],
        kind_override: Option<&'static str>,
        duration: Duration,
        bubble: Option<&str>,
    ) -> bool {
        if self.focus_mode == PetFocusMode::Hidden {
            self.clear_toy_and_skit();
            return false;
        }
        let snapped = self.prepare_for_toy_or_skit(now, monitors);
        self.last_explicit_interaction_at = Some(now);
        let kind = match kind_override {
            Some(k) => k,
            None => {
                let k = if self.butterfly_toggle {
                    "bubbles"
                } else {
                    "butterfly"
                };
                self.butterfly_toggle = !self.butterfly_toggle;
                k
            }
        };
        let rng = self.next_rand();
        let session = ToySession::start_floating(
            now,
            &mut self.body,
            monitors,
            self.zone_mode,
            self.strip_width_pct,
            self.strip_align,
            kind,
            duration,
            rng,
        );
        self.active_toy_session = Some(session);
        self.activity = PetActivity::PlayingToy;
        let line = bubble.unwrap_or(if kind == "bubbles" {
            "点泡泡戳破它 🫧"
        } else {
            "点蝴蝶抓住它 🦋"
        });
        self.body.bubble_kind = "chat".to_string();
        self.body.bubble_text = Some(line.to_string());
        self.bubble_clear_at = Some(now + Duration::from_millis(2600));
        if snapped.is_some() {
            self.pending_snap_move = Some((
                self.body.x,
                self.body.y,
                self.body.window_size,
                self.body.current_scale,
            ));
        }
        true
    }

    fn start_toy_throw(&mut self, now: Instant, monitors: &[MonitorRect]) -> bool {
        if self.focus_mode == PetFocusMode::Hidden {
            self.clear_toy_and_skit();
            return false;
        }
        let snapped = self.prepare_for_toy_or_skit(now, monitors);
        self.last_explicit_interaction_at = Some(now);
        let rng = self.next_rand();
        let session = ToySession::start_throw(
            now,
            &mut self.body,
            monitors,
            self.zone_mode,
            self.strip_width_pct,
            self.strip_align,
            self.habit_profile,
            rng,
        );
        self.active_toy_session = Some(session);
        self.activity = PetActivity::PlayingToy;
        let line = match self.habit_profile {
            HabitProfile::Puppy => "飞盘飞出去啦！本汪冲鸭 🥏",
            HabitProfile::Cat => "纸飞机起飞！瞄准截击 ✈️",
            HabitProfile::Pixel => "探测到 UFO！启动追踪扫描 🛸",
        };
        self.body.bubble_kind = "chat".to_string();
        self.body.bubble_text = Some(line.to_string());
        self.bubble_clear_at = Some(now + Duration::from_millis(2200));
        if snapped.is_some() {
            self.pending_snap_move = Some((
                self.body.x,
                self.body.y,
                self.body.window_size,
                self.body.current_scale,
            ));
        }
        true
    }

    fn start_skit(
        &mut self,
        now: Instant,
        monitors: &[MonitorRect],
        local_hour: u32,
        kind_override: Option<SkitKind>,
    ) -> bool {
        if self.focus_mode == PetFocusMode::Hidden {
            self.clear_toy_and_skit();
            return false;
        }
        let snapped = self.prepare_for_toy_or_skit(now, monitors);
        let roll = self.next_rand();
        let mut chosen = match kind_override {
            Some(SkitKind::PerchSlip) if self.body.surface != PetSurface::WindowTop => {
                select_next_skit(self.body.surface, self.last_skit_kind, roll)
            }
            Some(k) => k,
            None => select_next_skit(self.body.surface, self.last_skit_kind, roll),
        };

        let mut prop_variant = None;
        if chosen == SkitKind::PropPlay {
            let prop_roll = self.next_rand();
            match select_prop_play_target(&self.body.active_props, prop_roll) {
                PropPlaySelection::RouteToBoxAmbush => {
                    chosen = SkitKind::BoxAmbush;
                }
                PropPlaySelection::Variant(v) => {
                    prop_variant = Some(v);
                }
            }
        }

        self.last_skit_kind = Some(chosen);

        if chosen == SkitKind::WildButterfly {
            let rng = self.next_rand();
            let session = ToySession::start_floating(
                now,
                &mut self.body,
                monitors,
                self.zone_mode,
                self.strip_width_pct,
                self.strip_align,
                "butterfly",
                TOY_WILD_BUTTERFLY_DURATION,
                rng,
            );
            self.active_toy_session = Some(session);
            self.activity = PetActivity::PlayingToy;
            self.body.bubble_kind = "chat".to_string();
            self.body.bubble_text = Some("咦！飞来一只小蝴蝶！".to_string());
            self.bubble_clear_at = Some(now + Duration::from_millis(2600));
            return true;
        }

        let rng = self.next_rand();
        let is_night = pet_memory::is_late_night_hour(local_hour as u8);
        let (session, initial_bubble) = match chosen {
            SkitKind::EdgePeekaboo => SkitSession::start_edge_peekaboo(
                now,
                &mut self.body,
                monitors,
                self.zone_mode,
                self.strip_width_pct,
                self.strip_align,
                rng,
            ),
            SkitKind::TreasureHunt => SkitSession::start_treasure_hunt(
                now,
                &mut self.body,
                monitors,
                self.zone_mode,
                self.strip_width_pct,
                self.strip_align,
                rng,
            ),
            SkitKind::BoxAmbush => SkitSession::start_box_ambush(now, &mut self.body),
            SkitKind::PropPlay => SkitSession::start_prop_play(
                now,
                &mut self.body,
                prop_variant.unwrap_or(crate::window::pet_skits::PropPlayVariant::CoffeeSniff),
                self.habit_profile,
                is_night,
            ),
            SkitKind::PerchSlip => SkitSession::start_perch_slip(now, &mut self.body),
            SkitKind::WildButterfly => unreachable!(),
        };

        self.active_skit_session = Some(session);
        self.activity = PetActivity::PerformingSkit;
        if let Some((text, dur)) = initial_bubble {
            self.body.bubble_kind = "chat".to_string();
            self.body.bubble_text = Some(text);
            self.bubble_clear_at = Some(now + dur);
        }
        if snapped.is_some() {
            self.pending_snap_move = Some((
                self.body.x,
                self.body.y,
                self.body.window_size,
                self.body.current_scale,
            ));
        }
        true
    }

    fn handle_toy_interact(&mut self, now: Instant) -> i64 {
        if self.focus_mode == PetFocusMode::Hidden {
            return 0;
        }
        if self.activity == PetActivity::PlayingToy {
            let rng = self.next_rand();
            if let Some(mut session) = self.active_toy_session.take() {
                let res = session.interact(now, &mut self.body, rng);
                self.active_toy_session = Some(session);
                match res {
                    ToyInteractEffect::BubblePopped { bubble, .. } => {
                        self.last_explicit_interaction_at = Some(now);
                        self.set_transient_scene_badge("sparkle", now, Duration::from_millis(700));
                        self.body.bubble_kind = "chat".to_string();
                        self.body.bubble_text = Some(bubble);
                        self.bubble_clear_at = Some(now + Duration::from_millis(2200));
                        return 0;
                    }
                    ToyInteractEffect::Caught {
                        reward_affection,
                        bubble,
                    } => {
                        self.last_explicit_interaction_at = Some(now);
                        self.set_transient_scene_badge("sparkle", now, Duration::from_millis(750));
                        self.body.bubble_kind = "chat".to_string();
                        self.body.bubble_text = Some(bubble);
                        self.bubble_clear_at = Some(now + Duration::from_millis(2600));
                        self.apply_affection_delta(reward_affection);
                        return reward_affection;
                    }
                    ToyInteractEffect::Ignored => return 0,
                }
            }
            return 0;
        }

        if self.activity == PetActivity::PerformingSkit {
            let is_box = self.body.skit_prop.as_deref() == Some("box-hide");
            let is_gift = is_gift_badge(self.body.scene_badge.as_deref());
            if !is_box && !is_gift {
                return 0;
            }
            if let Some(mut session) = self.active_skit_session.take() {
                let res = session.interact(now, &mut self.body);
                self.active_skit_session = Some(session);
                match res {
                    SkitInteractEffect::BoxPopped {
                        reward_affection,
                        bubble,
                    }
                    | SkitInteractEffect::GiftClaimed {
                        reward_affection,
                        bubble,
                    } => {
                        self.last_explicit_interaction_at = Some(now);
                        self.body.bubble_kind = "chat".to_string();
                        self.body.bubble_text = Some(bubble);
                        self.bubble_clear_at = Some(now + Duration::from_millis(2400));
                        self.apply_affection_delta(reward_affection);
                        return reward_affection;
                    }
                    SkitInteractEffect::Ignored => return 0,
                }
            }
        }
        0
    }

    fn step_active_toy(
        &mut self,
        now: Instant,
        dt: f64,
        monitors: &[MonitorRect],
        cursor: Option<(f64, f64)>,
        local_hour: u32,
    ) -> (bool, i64) {
        let Some(mut session) = self.active_toy_session.take() else {
            self.clear_toy_and_skit();
            return (false, 0);
        };
        let rng = self.next_rand();
        let eff = session.step(
            now,
            dt,
            &mut self.body,
            monitors,
            self.zone_mode,
            self.strip_width_pct,
            self.strip_align,
            cursor,
            rng,
        );
        if let Some((badge, dur)) = eff.transient_badge {
            self.set_transient_scene_badge(badge, now, dur);
        }
        if let Some(text) = eff.bubble {
            self.body.bubble_kind = "chat".to_string();
            self.body.bubble_text = Some(text);
            self.bubble_clear_at = Some(now + Duration::from_millis(2600));
        }

        let mut reward = 0;
        if eff.finished {
            self.active_toy_session = None;
            self.body.active_toy = None;
            self.activity = PetActivity::Idle;
            if let Some(anim) = eff.settle_anim {
                let dur_ms = anim_visual_duration_ms(anim, self.is_xiaoman()).max(1400);
                let until = now + Duration::from_millis(dur_ms);
                self.body.pose = "sit".to_string();
                self.body.anim = anim.to_string();
                self.body.mood = "cozy".to_string();
                self.pose_reset_at = Some(until);
                if is_big_action_anim(anim) {
                    self.big_action_until = Some(until);
                }
                self.pending_reset_kind = RestSettleKind::Natural;
            } else {
                self.settle_to_rest(now, local_hour, RestSettleKind::AfterMove);
            }
            if eff.reward_affection > 0 {
                self.apply_affection_delta(eff.reward_affection);
                reward = eff.reward_affection;
            }
            let delay = self.next_autonomy_delay();
            self.next_autonomy_at = now + delay;
        } else {
            self.active_toy_session = Some(session);
        }
        (eff.moved, reward)
    }

    fn step_active_skit(
        &mut self,
        now: Instant,
        dt: f64,
        monitors: &[MonitorRect],
        cursor: Option<(f64, f64)>,
        local_hour: u32,
    ) -> (bool, i64) {
        let Some(mut session) = self.active_skit_session.take() else {
            self.clear_toy_and_skit();
            return (false, 0);
        };
        let eff = session.step(
            now,
            dt,
            &mut self.body,
            self.habit_profile,
            monitors,
            self.zone_mode,
            self.strip_width_pct,
            self.strip_align,
            cursor,
        );
        if let Some((text, dur)) = eff.bubble {
            self.body.bubble_kind = "chat".to_string();
            self.body.bubble_text = Some(text);
            self.bubble_clear_at = Some(now + dur);
        }

        let mut reward = 0;
        if eff.finished {
            self.active_skit_session = None;
            self.body.skit_prop = None;
            self.body.scene_badge = None;
            self.scene_badge_clear_at = None;
            self.activity = PetActivity::Idle;
            self.settle_to_rest(now, local_hour, RestSettleKind::Natural);
            if eff.reward_affection > 0 {
                self.apply_affection_delta(eff.reward_affection);
                reward = eff.reward_affection;
            }
            let delay = self.next_autonomy_delay();
            self.next_autonomy_at = now + delay;
        } else {
            self.active_skit_session = Some(session);
        }
        (eff.moved, reward)
    }

    /// Interrupt any running autonomous activity cleanly when the user clicks, pets, or drags.
    fn interrupt_for_user_interaction(&mut self, now: Instant) {
        self.forgive_and_calm(now);
        self.clear_toy_and_skit();
        self.big_action_until = None;
        self.small_click_lock_until = None;
        self.pending_reminder = None;
        self.active_reminder_message = None;
        self.body.chasing_cursor = false;
        self.body.ball_active = false;
        self.body.mantle = None;
        self.body.drag_tilt_deg = 0.0;
        self.body.drag_tilt_vel = 0.0;
        self.body.typing_pace = "normal".to_string();
        if matches!(
            self.activity,
            PetActivity::Strolling { .. }
                | PetActivity::WalkToClimb { .. }
                | PetActivity::AlertThen { .. }
                | PetActivity::DodgeCorner { .. }
                | PetActivity::PlayingBall { .. }
                | PetActivity::Chasing { .. }
                | PetActivity::ApproachCursor { .. }
                | PetActivity::ApproachReminder { .. }
                | PetActivity::Mantling
        ) {
            self.body.vx = 0.0;
            if self.body.surface == PetSurface::Air {
                self.body.vy = 20.0;
                self.activity = PetActivity::Airborne {
                    allow_wall_catch: false,
                };
            } else {
                self.activity = PetActivity::Idle;
            }
        }
    }

    /// Instant forgiveness: any warm interaction calms needy/mischief state immediately.
    fn forgive_and_calm(&mut self, now: Instant) {
        self.last_interaction_at = now;
        self.last_user_interaction_at = now;
        self.last_cursor_active_at = self.last_cursor_active_at.max(now);
        self.deep_sleep_active = false;
        self.mischief_stage = 0;
        self.stage1_entered_at = None;
        self.next_mischief_cooldown_at = None;
        self.body.sleeping = false;
        if matches!(self.activity, PetActivity::ApproachCursor { .. }) {
            if self.body.surface == PetSurface::Air {
                self.body.vx = 0.0;
                self.body.vy = 20.0;
                self.activity = PetActivity::Airborne {
                    allow_wall_catch: false,
                };
            } else {
                self.activity = PetActivity::Idle;
            }
        }
    }

    /// Pick the pet up for a user drag (also allowed with interaction off).
    fn begin_drag(&mut self, anchor_x: f64, anchor_y: f64, cursor: Option<(f64, f64)>, now: Instant) {
        self.interrupt_for_user_interaction(now);
        self.clear_meal_bowl();
        self.dragging = true;
        let win_size = self.body.window_size.max(PET_WINDOW_SIZE);
        let clamped_anchor = (anchor_x.clamp(0.0, win_size), anchor_y.clamp(0.0, win_size));
        let scruff_y = (win_size - self.body.sprite_width * 0.96).clamp(16.0, win_size * 0.55);
        self.drag_grab_anchor = clamped_anchor;
        self.drag_scruff_anchor = (win_size * 0.5, scruff_y);
        self.drag_anchor = clamped_anchor;
        self.drag_started_at = Some(now);
        self.drag_start_pos = (self.body.x, self.body.y);
        self.drag_prev_cursor = cursor.map(|(cx, cy)| (cx, cy, now));
        self.drag_prev_vx = 0.0;
        self.last_drag_flip_at = None;
        self.drag_samples.clear();
        // Record raw continuous cursor coordinates (not anchor-scaled window top-left) so
        // crossing mixed-DPI Windows seams never injects an artificial jump into release velocity.
        if let Some((cx, cy)) = cursor {
            self.drag_samples.push((cx, cy, now));
        }
        self.last_drag_emit = Some(now);
        self.activity = PetActivity::Idle;
        self.body.surface = PetSurface::Drag;
        self.body.anchored_window = None;
        self.body.screen_edge_climb = None;
        self.body.mantle = None;
        self.body.vx = 0.0;
        self.body.vy = 0.0;
        self.body.drag_tilt_deg = 0.0;
        self.body.drag_tilt_vel = 0.0;
        self.body.pose = "dangle".to_string();
        self.body.anim = "pickup".to_string();
        self.body.mood = "excited".to_string();
        self.pose_reset_at = None;
    }

    /// Apply `settings.pet_interactive` at runtime (no restart). Returns `true` when it changed.
    fn apply_interactive_setting(&mut self, enabled: bool, now: Instant) -> bool {
        if self.interactive_enabled == enabled {
            return false;
        }
        self.interactive_enabled = enabled;
        if enabled {
            // Same as in-window re-enable: fresh idle clock, then the normal idle/life schedule.
            self.last_interaction_at = now;
            self.last_user_interaction_at = now;
            self.last_cursor_active_at = self.last_cursor_active_at.max(now);
            self.deep_sleep_active = false;
            let delay = self.next_autonomy_delay();
            self.next_autonomy_at = now + delay;
            self.next_life_check_at = now + Duration::from_millis(2400);
            if self.next_care_at <= now {
                self.next_care_at = now + CARE_REMINDER_INTERVAL;
            }
            if self.activity == PetActivity::Idle && !self.dragging {
                self.schedule_next_rest_pose(now, current_local_hour(), false);
            }
        } else {
            self.quiet_down();
        }
        true
    }

    /// Mirror in-window `interactive=false`: drop every pending behavior and keep the last rest pose.
    fn quiet_down(&mut self) {
        self.clear_toy_and_skit();
        self.mischief_stage = 0;
        self.stage1_entered_at = None;
        self.next_mischief_cooldown_at = None;
        self.mischief_hold_until = None;
        self.pending_reminder = None;
        self.active_reminder_message = None;
        self.pending_return_greeting = false;
        self.clear_meal_bowl();
        self.bubble_clear_at = None;
        self.body.bubble_text = None;
        self.body.bubble_kind = "chat".to_string();
        self.pose_reset_at = None;
        self.big_action_until = None;
        self.small_click_lock_until = None;
        self.next_rest_pose_at = None;
        self.pending_sit_after_move = false;
        self.body.sleeping = false;
        self.deep_sleep_active = false;
        self.body.chasing_cursor = false;
        self.body.ball_active = false;
        self.body.typing_pace = "normal".to_string();
        self.body.mood = "cozy".to_string();
        if self.dragging {
            // The drag finishes normally and the pet lands, then stays put.
            return;
        }
        if matches!(self.body.surface, PetSurface::Floor | PetSurface::WindowTop) {
            self.activity = PetActivity::Idle;
            self.body.vx = 0.0;
            self.body.pose = self.last_rest_pose.as_str().to_string();
            self.body.anim = "none".to_string();
        } else {
            // Never freeze mid-air or on a wall: drop gently, landing settles into a rest pose.
            self.body.surface = PetSurface::Air;
            self.body.anchored_window = None;
            self.body.screen_edge_climb = None;
            self.body.mantle = None;
            self.body.vx = 0.0;
            self.body.vy = 20.0;
            self.body.pose = "fall".to_string();
            self.body.anim = "fall".to_string();
            self.activity = PetActivity::Airborne {
                allow_wall_catch: false,
            };
        }
    }

    fn next_mischief_deadline(&self) -> Option<Instant> {
        if !self.mischief_enabled
            || !self.interactive_enabled
            || self.body.pomodoro_active
            || self.menu_open
        {
            return None;
        }
        let due = match self.mischief_stage {
            0 => Some(self.last_interaction_at + MISCHIEF_STAGE1_IDLE),
            1 => self.stage1_entered_at.map(|t| t + MISCHIEF_STAGE2_DELAY),
            _ => self.next_mischief_cooldown_at,
        };
        match (due, self.mischief_hold_until) {
            (Some(t), Some(hold)) => Some(t.max(hold)),
            _ => due,
        }
    }

    /// Asleep for the night: stays asleep until morning or until the user touches it.
    fn is_night_asleep(&self, local_hour: u32) -> bool {
        self.routine_enabled
            && self.body.sleeping
            && pet_memory::is_late_night_hour(local_hour as u8)
    }

    /// Postpone an overdue attention-seeking prank while something else has priority. Without this
    /// the deadline stays in the past and the idle loop would spin instead of sleeping.
    fn hold_mischief_if_blocked(&mut self, now: Instant, local_hour: u32, fullscreen: bool) -> bool {
        let blocked = fullscreen
            || self.is_meal_active()
            || self.is_user_typing(now)
            || self.is_night_asleep(local_hour)
            || self.deep_sleep_active
            || self.body.pomodoro_active
            || self.menu_open
            || crate::reminder::has_active_reminders();
        if blocked && self.next_mischief_deadline().map(|t| now >= t).unwrap_or(false) {
            let hold_secs = if self.deep_sleep_active || self.is_night_asleep(local_hour) {
                300
            } else {
                30
            };
            self.mischief_hold_until = Some(now + Duration::from_secs(hold_secs));
        }
        blocked
    }

    fn trigger_needy_stage1(&mut self, now: Instant, has_cursor: bool) {
        self.mischief_stage = 1;
        self.stage1_entered_at = Some(now);
        self.next_mischief_cooldown_at = None;
        self.body.sleeping = false;
        self.body.chasing_cursor = false;
        self.body.ball_active = false;
        self.body.screen_edge_climb = None;
        self.body.mantle = None;
        self.body.mood = "needy".to_string();
        self.body.pose = "worried".to_string();
        self.body.anim = "pout".to_string();
        self.body.bubble_kind = "mischief".to_string();
        self.body.bubble_text = Some("好久没摸我啦…戳我一下嘛 🥺".to_string());
        self.bubble_clear_at = Some(now + Duration::from_millis(4800));
        self.pose_reset_at = None;

        if has_cursor {
            self.activity = PetActivity::ApproachCursor {
                until: now + NEEDY_APPROACH_MAX_DURATION,
                stop_dist: NEEDY_CURSOR_STOP_DIST,
                is_prank: false,
                end_anim: None,
            };
        } else {
            self.activity = PetActivity::Idle;
        }
    }

    fn trigger_mischief_stage2(
        &mut self,
        now: Instant,
        monitors: &[MonitorRect],
        zmemo_windows: &[ExternalWindowRect],
        prank_override: Option<usize>,
    ) {
        self.mischief_stage = 2;
        self.next_mischief_cooldown_at = Some(now + MISCHIEF_COOLDOWN_AFTER_STAGE2);
        self.body.sleeping = false;
        self.body.chasing_cursor = false;
        self.body.ball_active = false;
        self.body.screen_edge_climb = None;
        self.body.mantle = None;
        self.body.mood = "mischief".to_string();

        let prank = prank_override.unwrap_or_else(|| (self.next_rand() % 3) as usize) % 3;
        let prank = if self.zone_mode == PetDesktopZoneMode::BottomStrip {
            1
        } else {
            prank
        };
        match prank {
            0 => {
                // Prank 1: Brief playful cursor chase (strictly <= 5.5s cap)
                self.body.bubble_kind = "mischief".to_string();
                self.body.bubble_text = Some("抓到鼠标啦！摸一下头就放过你～".to_string());
                self.bubble_clear_at = Some(now + Duration::from_millis(4500));
                self.pose_reset_at = None;
                self.activity = PetActivity::ApproachCursor {
                    until: now + MISCHIEF_CHASE_MAX_DURATION,
                    stop_dist: MISCHIEF_CURSOR_STOP_DIST,
                    is_prank: true,
                    end_anim: None,
                };
            }
            2 => {
                // Prank 3: Parabolic jump onto an open ZMemo compose bar or sticky (falls back to note)
                if let Some((vx, vy)) =
                    pick_zmemo_jump_velocity(&self.body, zmemo_windows, monitors)
                {
                    self.body.vx = vx;
                    self.body.vy = vy;
                    self.body.surface = PetSurface::Air;
                    self.body.anchored_window = None;
                    self.body.facing = if vx < 0.0 {
                        PetFacing::Left
                    } else {
                        PetFacing::Right
                    };
                    self.body.pose = "happy".to_string();
                    self.body.anim = "hop".to_string();
                    self.body.bubble_kind = "mischief".to_string();
                    self.body.bubble_text = Some("不摸我我就不下来啦～".to_string());
                    self.bubble_clear_at = Some(now + Duration::from_millis(4500));
                    self.pose_reset_at = None;
                    self.activity = PetActivity::Airborne {
                        allow_wall_catch: false,
                    };
                } else {
                    self.trigger_healing_mini_note(now);
                }
            }
            _ => {
                // Prank 2: Desktop Goose-style healing mini-note
                self.trigger_healing_mini_note(now);
            }
        }
    }

    fn trigger_healing_mini_note(&mut self, now: Instant) {
        let note = self.next_mini_note();
        self.body.pose = "happy".to_string();
        self.body.anim = "hop".to_string();
        self.body.bubble_kind = "note".to_string();
        self.body.bubble_text = Some(note);
        self.bubble_clear_at = Some(now + Duration::from_millis(6000));
        self.pose_reset_at = Some(now + Duration::from_millis(1800));
        self.pending_reset_kind = RestSettleKind::Preserve;
        self.activity = PetActivity::Idle;
    }

    /// Evaluate 2-stage idle mischief transitions while idle. Returns `true` if a stage triggered.
    fn evaluate_idle_mischief(
        &mut self,
        now: Instant,
        monitors: &[MonitorRect],
        zmemo_windows: &[ExternalWindowRect],
        has_cursor: bool,
    ) -> bool {
        if !self.mischief_enabled
            || !self.interactive_enabled
            || self.body.pomodoro_active
            || self.menu_open
            || self.dragging
            || self.activity != PetActivity::Idle
            || self.is_user_typing(now)
            || self.is_meal_active()
            || crate::reminder::has_active_reminders()
        {
            return false;
        }
        match self.mischief_stage {
            0 => {
                if now >= self.last_interaction_at + MISCHIEF_STAGE1_IDLE {
                    self.trigger_needy_stage1(now, has_cursor);
                    return true;
                }
            }
            1 => {
                if self
                    .stage1_entered_at
                    .map(|t| now >= t + MISCHIEF_STAGE2_DELAY)
                    .unwrap_or(false)
                {
                    let prank = (self.next_rand() % 3) as usize;
                    self.trigger_mischief_stage2(now, monitors, zmemo_windows, Some(prank));
                    return true;
                }
            }
            _ => {
                if self
                    .next_mischief_cooldown_at
                    .map(|t| now >= t)
                    .unwrap_or(false)
                {
                    let prank = (self.next_rand() % 3) as usize;
                    self.trigger_mischief_stage2(now, monitors, zmemo_windows, Some(prank));
                    return true;
                }
            }
        }
        false
    }

    fn trigger_care_reminder(&mut self, now: Instant, local_hour: u32) {
        self.next_care_at = now + CARE_REMINDER_INTERVAL;
        self.body.sleeping = false;
        self.body.mood = if !(5..23).contains(&local_hour) {
            "sleepy"
        } else {
            "cozy"
        }
        .to_string();
        self.body.pose = "happy".to_string();
        self.body.anim = "perk".to_string();
        self.body.bubble_kind = "care".to_string();
        self.body.bubble_text = Some(care_line_for_hour(local_hour).to_string());
        self.bubble_clear_at = Some(now + Duration::from_millis(4800));
        self.pose_reset_at = Some(now + Duration::from_millis(2200));
        self.pending_reset_kind = RestSettleKind::Preserve;
    }

    /// Only defer reminders while the user is actively dragging the pet or while it is airborne.
    /// Autonomous toys, skits, big actions, and wall climbing must never swallow due/advance reminders.
    fn is_busy_for_reminder(&self) -> bool {
        self.dragging
            || matches!(self.activity, PetActivity::Airborne { .. })
            || self.body.surface == PetSurface::Air
    }

    fn should_skip_advance_pre_reminder(&self) -> bool {
        self.pending_reminder
            .as_ref()
            .is_some_and(|p| !p.is_advance)
            || self.active_reminder_message.is_some()
            || matches!(self.activity, PetActivity::ApproachReminder { .. })
            || crate::reminder::has_active_reminders()
    }

    fn can_open_context_menu(&self) -> bool {
        self.active
            && !self.dragging
            && !matches!(self.focus_mode, PetFocusMode::Hidden | PetFocusMode::Ghost)
            && !self.off_work_away
            && !self.is_taxi_commuting()
            && self.body.surface != PetSurface::Air
            && !matches!(
                self.body.surface,
                PetSurface::ClimbLeft | PetSurface::ClimbRight
            )
            && !matches!(
                self.activity,
                PetActivity::Airborne { .. }
                    | PetActivity::Climbing
                    | PetActivity::Mantling
                    | PetActivity::ScreenEdgePause { .. }
            )
    }

    fn should_suppress_overdue_after_reminder(&self, now: Instant) -> bool {
        crate::reminder::has_active_reminders()
            || self
                .pending_reminder
                .as_ref()
                .map(|p| !p.is_advance)
                .unwrap_or(false)
            || matches!(
                self.activity,
                PetActivity::ApproachReminder {
                    is_advance: false,
                    ..
                }
            )
            || self
                .last_reminder_signal_at
                .map(|t| now.saturating_duration_since(t) < REMINDER_OVERDUE_SUPPRESS_WINDOW)
                .unwrap_or(false)
    }

    fn present_reminder_bubble(
        &mut self,
        now: Instant,
        count: i64,
        message: Option<String>,
        is_advance: bool,
        reset_kind: RestSettleKind,
    ) {
        self.activity = PetActivity::Idle;
        self.active_reminder_message = None;
        self.big_action_until = None;
        self.small_click_lock_until = None;
        self.record_user_activity(now);
        self.body.chasing_cursor = false;
        self.body.ball_active = false;
        self.body.mood = "cozy".to_string();
        if is_advance {
            self.body.pose = "stand".to_string();
            self.body.anim = "alert".to_string();
        } else {
            self.body.pose = "happy".to_string();
            self.body.anim = "perk".to_string();
        }
        self.body.typing_pace = "normal".to_string();
        self.body.bubble_kind = "care".to_string();
        self.body.bubble_text = Some(
            message
                .filter(|m| !m.trim().is_empty())
                .unwrap_or_else(|| crate::reminder::format_reminder_bubble_text(Some(count))),
        );
        self.bubble_clear_at = Some(now + Duration::from_millis(7000));
        self.pose_reset_at = Some(now + Duration::from_millis(2200));
        self.pending_reset_kind = reset_kind;
        self.next_autonomy_at = now + Duration::from_secs(12);
    }

    fn start_reminder_reaction(
        &mut self,
        now: Instant,
        count: i64,
        message: Option<String>,
        is_advance: bool,
        target_point: Option<(f64, f64)>,
    ) {
        self.pending_reminder = None;
        self.active_reminder_message = None;
        if self.focus_mode == PetFocusMode::Hidden || self.off_work_away {
            return;
        }

        let bubble = message
            .filter(|m| !m.trim().is_empty())
            .unwrap_or_else(|| crate::reminder::format_reminder_bubble_text(Some(count)));

        // Wall climbing / screen-edge pause: show the reminder bubble immediately in-place
        // without tearing the pet off the wall or breaking its climb physics.
        let on_wall = matches!(
            self.body.surface,
            PetSurface::ClimbLeft | PetSurface::ClimbRight
        ) || matches!(
            self.activity,
            PetActivity::Climbing | PetActivity::Mantling | PetActivity::ScreenEdgePause { .. }
        );
        if on_wall {
            self.record_user_activity(now);
            self.body.mood = "cozy".to_string();
            self.body.bubble_kind = "care".to_string();
            self.body.bubble_text = Some(bubble);
            self.bubble_clear_at = Some(now + Duration::from_millis(7000));
            return;
        }

        self.clear_meal_bowl();
        self.clear_toy_and_skit();
        self.big_action_until = None;
        self.small_click_lock_until = None;
        self.record_user_activity(now);
        self.body.chasing_cursor = false;
        self.body.ball_active = false;
        self.body.typing_pace = "normal".to_string();

        // Only walk across the floor in Free mode; if perched on WindowTop or constrained to
        // BottomStrip, react in-place so the pet is never dragged into mid-air off a window.
        let can_approach_on_floor =
            self.body.surface == PetSurface::Floor && self.zone_mode == PetDesktopZoneMode::Free;

        if can_approach_on_floor {
            if let Some((tx, ty)) = target_point {
                let scale = self.body.current_scale.clamp(0.5, 4.0);
                let pet_size = self.body.effective_window_size();
                let cx = self.body.x + pet_size * 0.5;
                let cy = self.body.y + pet_size * 0.65;
                let logical_dist = (tx - cx).hypot(ty - cy) / scale;
                if logical_dist > 88.0 {
                    self.body.facing = if tx < cx {
                        PetFacing::Left
                    } else {
                        PetFacing::Right
                    };
                    self.body.mood = "cozy".to_string();
                    self.body.pose = "walk".to_string();
                    self.body.anim = "walk".to_string();
                    self.body.bubble_kind = "care".to_string();
                    self.body.bubble_text = Some(bubble.clone());
                    self.active_reminder_message = Some(bubble);
                    self.bubble_clear_at = Some(now + Duration::from_millis(7500));
                    self.pose_reset_at = None;
                    self.activity = PetActivity::ApproachReminder {
                        target_x: tx,
                        target_y: ty,
                        until: now + REMINDER_APPROACH_MAX_DURATION,
                        count,
                        is_advance,
                    };
                    return;
                }
            }
        }

        let reset_kind = if self.body.surface == PetSurface::WindowTop {
            RestSettleKind::Preserve
        } else {
            RestSettleKind::Natural
        };
        self.present_reminder_bubble(now, count, Some(bubble), is_advance, reset_kind);
    }

    fn handle_species_click(&mut self, now: Instant) -> i64 {
        self.last_interaction_at = now;
        self.record_user_activity(now);
        self.last_explicit_interaction_at = Some(now);

        // 1. Big action in flight -> NEVER interrupt! Give lightweight feedback (bubble/affection) only.
        if self.big_action_until.map(|t| now < t).unwrap_or(false) {
            self.last_click_at = Some(now);
            let should_update_bubble = self
                .last_click_bubble_at
                .map(|t| now.saturating_duration_since(t) >= CLICK_BUBBLE_THROTTLE)
                .unwrap_or(true);
            if should_update_bubble {
                self.last_click_bubble_at = Some(now);
                let line = match self.habit_profile {
                    HabitProfile::Cat => self.next_warm_bubble(),
                    HabitProfile::Puppy => self.pick_from(PUPPY_CLICK_LINES),
                    HabitProfile::Pixel => self.pick_from(PIXEL_CLICK_LINES),
                };
                self.body.bubble_kind = "chat".to_string();
                self.body.bubble_text = Some(line);
                self.bubble_clear_at = Some(now + Duration::from_millis(2600));
            }
            return self.apply_affection_delta(1);
        }

        // Reset progressive streak after a calm pause
        if self
            .last_click_at
            .map(|t| now.saturating_duration_since(t) > CLICK_COMBO_RESET_WINDOW)
            .unwrap_or(false)
        {
            self.click_cycle = 0;
        }
        self.last_click_at = Some(now);

        // 2. Sub-220ms rapid spam during an in-place small reaction -> keep current pose & anim steady
        if self
            .small_click_lock_until
            .map(|t| now < t)
            .unwrap_or(false)
            && is_small_click_anim(&self.body.anim)
        {
            return self.apply_affection_delta(1);
        }

        // Snapshot current rest pose (`stand`/`sit`/`lie`) before interrupting autonomous walk/etc.
        if let Some(rp) = RestPose::parse(&self.body.pose) {
            self.last_rest_pose = rp;
        }
        self.interrupt_for_user_interaction(now);

        let step = self.click_cycle % 5;
        self.click_cycle = self.click_cycle.wrapping_add(1);

        if step < 4 {
            // Progressive small in-place reaction: pose strictly stays `stand`/`sit`/`lie`!
            let small_seq: [&str; 4] = match self.habit_profile {
                HabitProfile::Cat => ["perk", "tilt", "pat", "shy"],
                HabitProfile::Puppy => ["perk", "nod", "tilt", "pat"],
                HabitProfile::Pixel => ["perk", "nod", "tilt", "shy"],
            };
            let anim = small_seq[step];
            let dur_ms = anim_visual_duration_ms(anim, self.is_xiaoman());
            self.body.mood = match self.habit_profile {
                HabitProfile::Puppy => "excited",
                _ => "cozy",
            }
            .to_string();
            self.body.pose = self.last_rest_pose.as_str().to_string();
            self.body.anim = anim.to_string();
            self.small_click_lock_until = Some(now + SMALL_CLICK_LOCK_DURATION);
            self.pose_reset_at = Some(now + Duration::from_millis(dur_ms));
            self.pending_reset_kind = RestSettleKind::Preserve;

            let should_update_bubble = step == 0
                || step == 2
                || self
                    .last_click_bubble_at
                    .map(|t| now.saturating_duration_since(t) >= Duration::from_millis(2000))
                    .unwrap_or(true);
            if should_update_bubble {
                self.last_click_bubble_at = Some(now);
                let line = match self.habit_profile {
                    HabitProfile::Cat => {
                        if self.body.affection < 58 && step == 2 {
                            self.pick_from(CAT_SNUB_LINES)
                        } else {
                            self.next_warm_bubble()
                        }
                    }
                    HabitProfile::Puppy => self.pick_from(PUPPY_CLICK_LINES),
                    HabitProfile::Pixel => self.pick_from(PIXEL_CLICK_LINES),
                };
                self.body.bubble_kind = "chat".to_string();
                self.body.bubble_text = Some(line);
                self.bubble_clear_at = Some(now + Duration::from_millis(dur_ms.max(2400) + 600));
            }
        } else {
            // Step 4 -> full non-interruptible big action (minority of clicks), returns to original rest pose
            let big_seq = species_big_action_sequence(self.habit_profile, self.is_xiaoman());
            let (pose, anim) = big_seq[self.big_click_cycle % big_seq.len()];
            self.big_click_cycle = self.big_click_cycle.wrapping_add(1);
            let dur_ms = anim_visual_duration_ms(anim, self.is_xiaoman());
            self.body.mood = match self.habit_profile {
                HabitProfile::Puppy => "excited",
                _ => "happy",
            }
            .to_string();
            self.body.pose = pose.to_string();
            self.body.anim = anim.to_string();
            self.big_action_until = Some(now + Duration::from_millis(dur_ms));
            self.pose_reset_at = Some(now + Duration::from_millis(dur_ms));
            self.pending_reset_kind = RestSettleKind::Preserve;
            self.last_click_bubble_at = Some(now);
            let line = match self.habit_profile {
                HabitProfile::Cat => self.next_warm_bubble(),
                HabitProfile::Puppy => self.pick_from(PUPPY_CLICK_LINES),
                HabitProfile::Pixel => self.pick_from(PIXEL_CLICK_LINES),
            };
            self.body.bubble_kind = "chat".to_string();
            self.body.bubble_text = Some(line);
            self.bubble_clear_at = Some(now + Duration::from_millis(dur_ms.max(2400) + 700));
        }

        let delay = self.next_autonomy_delay();
        self.next_autonomy_at = now + delay;
        self.apply_affection_delta(1)
    }

    /// Execute the `"trick"` showcase menu command, rotating smoothly through all species big
    /// actions without repeating back-to-back. Wakes cleanly from nap/sleep and hops off gracefully
    /// if currently airborne or climbing a wall.
    fn handle_trick_action(&mut self, now: Instant) -> i64 {
        self.record_user_activity(now);
        self.clear_meal_bowl();
        self.interrupt_for_user_interaction(now);
        self.last_explicit_interaction_at = Some(now);

        if matches!(
            self.body.surface,
            PetSurface::Air | PetSurface::ClimbLeft | PetSurface::ClimbRight
        ) {
            self.body.screen_edge_climb = None;
            self.body.anchored_window = None;
            self.body.mantle = None;
            self.body.surface = PetSurface::Air;
            self.body.vx = 0.0;
            self.body.vy = self.body.vy.max(20.0);
            self.body.pose = "fall".to_string();
            self.body.anim = "fall".to_string();
            self.body.mood = "excited".to_string();
            self.body.bubble_kind = "chat".to_string();
            self.body.bubble_text = Some("先稳稳落下来再给你秀绝活～".to_string());
            self.bubble_clear_at = Some(now + Duration::from_millis(2000));
            self.pose_reset_at = None;
            self.activity = PetActivity::Airborne {
                allow_wall_catch: false,
            };
            let delay = self.next_autonomy_delay();
            self.next_autonomy_at = now + delay;
            return 0;
        }

        let seq = species_big_action_sequence(self.habit_profile, self.is_xiaoman());
        let (pose, anim) = seq[self.big_click_cycle % seq.len()];
        self.big_click_cycle = self.big_click_cycle.wrapping_add(1);
        let dur_ms = anim_visual_duration_ms(anim, self.is_xiaoman());
        let until = now + Duration::from_millis(dur_ms);

        self.activity = PetActivity::Idle;
        self.body.mood = match self.habit_profile {
            HabitProfile::Puppy => "excited",
            _ => "happy",
        }
        .to_string();
        self.body.pose = pose.to_string();
        self.body.anim = anim.to_string();
        self.body.bubble_kind = "chat".to_string();
        self.body.bubble_text =
            Some(trick_bubble_for_anim(anim, self.habit_profile, self.is_xiaoman()).to_string());
        self.bubble_clear_at = Some(now + Duration::from_millis(dur_ms.max(2400) + 700));
        self.pose_reset_at = Some(until);
        self.big_action_until = Some(until);
        self.pending_reset_kind = RestSettleKind::Natural;
        let delay = self.next_autonomy_delay();
        self.next_autonomy_at = now + delay;
        self.apply_affection_delta(1);
        1
    }

    fn handle_species_petted(&mut self, now: Instant) -> i64 {
        let was_mischief = self.body.mood == "mischief" || self.mischief_stage >= 2;
        let was_needy = !was_mischief && (self.body.mood == "needy" || self.mischief_stage == 1);
        if let Some(rp) = RestPose::parse(&self.body.pose) {
            self.last_rest_pose = rp;
        }
        self.interrupt_for_user_interaction(now);
        self.last_explicit_interaction_at = Some(now);
        if self
            .last_petted_at
            .map(|t| now.saturating_duration_since(t) <= Duration::from_secs(12))
            .unwrap_or(false)
        {
            self.pet_streak = self.pet_streak.saturating_add(1);
        } else {
            self.pet_streak = 1;
        }
        self.last_petted_at = Some(now);

        let delta = match self.habit_profile {
            HabitProfile::Cat => {
                if !was_mischief && !was_needy && self.body.affection < 45 && self.pet_streak == 1 {
                    let line = self.pick_from(CAT_TSUNDERE_PAT_LINES);
                    self.body.mood = "cozy".to_string();
                    self.body.pose = "sit".to_string();
                    self.body.anim = "snub".to_string();
                    self.body.bubble_kind = "chat".to_string();
                    self.body.bubble_text = Some(line);
                    self.bubble_clear_at = Some(now + Duration::from_millis(3000));
                    self.pose_reset_at = Some(now + Duration::from_millis(1750));
                    self.big_action_until = Some(now + Duration::from_millis(1750));
                    self.pending_reset_kind = RestSettleKind::Preserve;
                    1
                } else {
                    let line = if was_mischief {
                        self.pick_from(if self.is_xiaoman() {
                            MISCHIEF_CALM_LINES_XIAOMAN
                        } else {
                            MISCHIEF_CALM_LINES_CAT
                        })
                    } else if was_needy {
                        self.pick_from(if self.is_xiaoman() {
                            NEEDY_CALM_LINES_XIAOMAN
                        } else {
                            NEEDY_CALM_LINES_CAT
                        })
                    } else {
                        self.pick_from(if self.is_xiaoman() {
                            XIAOMAN_PURR_LINES
                        } else {
                            CAT_PURR_LINES
                        })
                    };
                    if self.is_xiaoman() {
                        let trigger_roll =
                            XIAOMAN_ROLL_ENABLED && self.pet_streak >= 2 && self.body.affection >= 45;
                        self.body.mood = "happy".to_string();
                        self.body.pose = "petted".to_string();
                        self.body.anim = if trigger_roll {
                            "roll".to_string()
                        } else {
                            "petted".to_string()
                        };
                        let dur_ms = if trigger_roll {
                            anim_visual_duration_ms("roll", true).max(2400)
                        } else {
                            anim_visual_duration_ms("petted", true).max(2200)
                        };
                        let until = now + Duration::from_millis(dur_ms);
                        self.body.bubble_kind = "chat".to_string();
                        self.body.bubble_text = Some(line);
                        self.bubble_clear_at = Some(now + Duration::from_millis(dur_ms.max(3200)));
                        self.pose_reset_at = Some(until);
                        self.big_action_until = Some(until);
                        self.pending_reset_kind = if trigger_roll {
                            RestSettleKind::Natural
                        } else {
                            RestSettleKind::Preserve
                        };
                    } else {
                        self.body.mood = "happy".to_string();
                        self.body.pose = "petted".to_string();
                        self.body.anim = "pat".to_string();
                        let dur_ms = anim_visual_duration_ms("roll", false).max(2400);
                        let until = now + Duration::from_millis(dur_ms);
                        self.body.bubble_kind = "chat".to_string();
                        self.body.bubble_text = Some(line);
                        self.bubble_clear_at = Some(now + Duration::from_millis(dur_ms.max(3200)));
                        self.pose_reset_at = Some(until);
                        self.big_action_until = Some(until);
                        self.pending_reset_kind = RestSettleKind::Natural;
                    }
                    2
                }
            }
            HabitProfile::Puppy => {
                let line = if was_mischief {
                    self.pick_from(MISCHIEF_CALM_LINES_PUPPY)
                } else if was_needy {
                    self.pick_from(NEEDY_CALM_LINES_PUPPY)
                } else {
                    self.pick_from(PUPPY_PAT_LINES)
                };
                self.body.mood = "excited".to_string();
                self.body.pose = "petted".to_string();
                self.body.anim = "wag".to_string();
                self.body.bubble_kind = "chat".to_string();
                self.body.bubble_text = Some(line);
                self.bubble_clear_at = Some(now + Duration::from_millis(3200));
                self.pose_reset_at = Some(now + Duration::from_millis(2400));
                self.pending_reset_kind = RestSettleKind::Natural;
                2
            }
            HabitProfile::Pixel => {
                let line = if was_mischief {
                    self.pick_from(MISCHIEF_CALM_LINES_PIXEL)
                } else if was_needy {
                    self.pick_from(NEEDY_CALM_LINES_PIXEL)
                } else {
                    self.pick_from(PIXEL_PAT_LINES)
                };
                self.body.mood = "happy".to_string();
                self.body.pose = "petted".to_string();
                self.body.anim = "pixel-charge".to_string();
                self.body.bubble_kind = "chat".to_string();
                self.body.bubble_text = Some(line);
                self.bubble_clear_at = Some(now + Duration::from_millis(3000));
                self.pose_reset_at = Some(now + Duration::from_millis(2200));
                self.pending_reset_kind = RestSettleKind::Natural;
                2
            }
        };

        let delay = self.next_autonomy_delay();
        self.next_autonomy_at = now + delay;
        self.apply_affection_delta(delta);
        delta
    }

    /// Multi-zone body click reaction (`"head"` | `"belly"` | `"tail"`).
    /// Respects big-action non-interruption and preserves rest pose cleanly.
    fn handle_zone_click(&mut self, zone: &str, now: Instant) -> i64 {
        self.last_interaction_at = now;
        self.record_user_activity(now);
        self.last_explicit_interaction_at = Some(now);

        if self.big_action_until.map(|t| now < t).unwrap_or(false) {
            self.last_click_at = Some(now);
            let should_update_bubble = self
                .last_click_bubble_at
                .map(|t| now.saturating_duration_since(t) >= CLICK_BUBBLE_THROTTLE)
                .unwrap_or(true);
            if should_update_bubble {
                self.last_click_bubble_at = Some(now);
                let line = match zone {
                    "head" => self.pick_from(if self.habit_profile == HabitProfile::Cat {
                        HEAD_RUB_LINES_CAT
                    } else {
                        HEAD_RUB_LINES_OTHER
                    }),
                    "belly" => self.pick_from(BELLY_SHY_LINES),
                    _ => self.pick_from(TAIL_POKE_LINES),
                };
                self.body.bubble_kind = "chat".to_string();
                self.body.bubble_text = Some(line);
                self.bubble_clear_at = Some(now + Duration::from_millis(2400));
            }
            return self.apply_affection_delta(1);
        }

        if self
            .small_click_lock_until
            .map(|t| now < t)
            .unwrap_or(false)
            && is_small_click_anim(&self.body.anim)
        {
            return self.apply_affection_delta(1);
        }

        if let Some(rp) = RestPose::parse(&self.body.pose) {
            self.last_rest_pose = rp;
        }
        self.interrupt_for_user_interaction(now);
        self.last_click_at = Some(now);
        self.last_click_bubble_at = Some(now);

        let step = self.click_cycle;
        self.click_cycle = self.click_cycle.wrapping_add(1);

        let delta = match zone {
            "head" => {
                let anim = match step % 3 {
                    0 => "pat",
                    1 => "shy",
                    _ => "tilt",
                };
                let dur_ms = anim_visual_duration_ms(anim, self.is_xiaoman());
                let line = self.pick_from(if self.habit_profile == HabitProfile::Cat {
                    HEAD_RUB_LINES_CAT
                } else {
                    HEAD_RUB_LINES_OTHER
                });
                self.body.mood = "happy".to_string();
                self.body.pose = self.last_rest_pose.as_str().to_string();
                self.body.anim = anim.to_string();
                self.body.bubble_kind = "chat".to_string();
                self.body.bubble_text = Some(line);
                self.small_click_lock_until = Some(now + SMALL_CLICK_LOCK_DURATION);
                self.pose_reset_at = Some(now + Duration::from_millis(dur_ms));
                self.pending_reset_kind = RestSettleKind::Preserve;
                self.bubble_clear_at = Some(now + Duration::from_millis(dur_ms.max(2400) + 500));
                1
            }
            "belly" => {
                let grounded = matches!(self.body.surface, PetSurface::Floor | PetSurface::WindowTop);
                if self.habit_profile == HabitProfile::Cat
                    && self.body.affection >= 35
                    && grounded
                    && (!self.is_xiaoman() || XIAOMAN_ROLL_ENABLED)
                {
                    let anim = if (step & 1) == 0 { "roll" } else { "knead" };
                    let dur_ms = anim_visual_duration_ms(anim, self.is_xiaoman());
                    let until = now + Duration::from_millis(dur_ms);
                    let line = self.pick_from(BELLY_TRUST_LINES);
                    self.body.mood = "happy".to_string();
                    self.body.pose = "happy".to_string();
                    self.body.anim = anim.to_string();
                    self.body.bubble_kind = "chat".to_string();
                    self.body.bubble_text = Some(line);
                    self.big_action_until = Some(until);
                    self.pose_reset_at = Some(until);
                    self.pending_reset_kind = RestSettleKind::Preserve;
                    self.bubble_clear_at =
                        Some(now + Duration::from_millis(dur_ms.max(2600) + 600));
                    2
                } else {
                    let anim = match self.habit_profile {
                        HabitProfile::Puppy => "wag",
                        HabitProfile::Pixel => "nod",
                        HabitProfile::Cat => "shy",
                    };
                    let dur_ms = anim_visual_duration_ms(anim, self.is_xiaoman());
                    let line = self.pick_from(BELLY_SHY_LINES);
                    self.body.mood = "cozy".to_string();
                    self.body.pose = self.last_rest_pose.as_str().to_string();
                    self.body.anim = anim.to_string();
                    self.body.bubble_kind = "chat".to_string();
                    self.body.bubble_text = Some(line);
                    self.small_click_lock_until = Some(now + SMALL_CLICK_LOCK_DURATION);
                    self.pose_reset_at = Some(now + Duration::from_millis(dur_ms));
                    self.pending_reset_kind = RestSettleKind::Preserve;
                    self.bubble_clear_at =
                        Some(now + Duration::from_millis(dur_ms.max(2400) + 500));
                    1
                }
            }
            _ => {
                // "tail"
                let grounded = matches!(self.body.surface, PetSurface::Floor | PetSurface::WindowTop);
                let (pose, anim, is_big) = if self.habit_profile == HabitProfile::Cat && grounded {
                    if (step & 1) == 0 {
                        ("sit", "bat-edge", true)
                    } else {
                        (self.last_rest_pose.as_str(), "snub", false)
                    }
                } else {
                    (self.last_rest_pose.as_str(), "alert", false)
                };
                let dur_ms = anim_visual_duration_ms(anim, self.is_xiaoman());
                let until = now + Duration::from_millis(dur_ms);
                let line = self.pick_from(TAIL_POKE_LINES);
                self.body.mood = if is_big { "mischief" } else { "cozy" }.to_string();
                self.body.pose = pose.to_string();
                self.body.anim = anim.to_string();
                self.body.bubble_kind = "chat".to_string();
                self.body.bubble_text = Some(line);
                if is_big {
                    self.big_action_until = Some(until);
                } else {
                    self.small_click_lock_until = Some(now + SMALL_CLICK_LOCK_DURATION);
                }
                self.pose_reset_at = Some(until);
                self.pending_reset_kind = RestSettleKind::Preserve;
                self.bubble_clear_at = Some(now + Duration::from_millis(dur_ms.max(2400) + 500));
                1
            }
        };

        let delay = self.next_autonomy_delay();
        self.next_autonomy_at = now + delay;
        self.apply_affection_delta(delta);
        delta
    }

    /// Face-front cursor tease -> playful paw swat (`bat-edge` / `hop`) with cooldown guard.
    fn handle_tease_paw(&mut self, now: Instant) -> i64 {
        if self.dragging
            || self.body.sleeping
            || self.activity != PetActivity::Idle
            || !matches!(self.body.surface, PetSurface::Floor | PetSurface::WindowTop)
            || self.big_action_until.map(|t| now < t).unwrap_or(false)
        {
            return 0;
        }
        if self
            .last_tease_at
            .map(|t| now.saturating_duration_since(t) < TEASE_PAW_COOLDOWN)
            .unwrap_or(false)
        {
            return 0;
        }
        self.last_tease_at = Some(now);
        self.last_interaction_at = now;
        self.record_user_activity(now);
        if let Some(rp) = RestPose::parse(&self.body.pose) {
            self.last_rest_pose = rp;
        }

        let anim = match self.habit_profile {
            HabitProfile::Cat => "bat-edge",
            HabitProfile::Puppy => "hop",
            HabitProfile::Pixel => "perk",
        };
        let dur_ms = anim_visual_duration_ms(anim, self.is_xiaoman());
        let until = now + Duration::from_millis(dur_ms);
        let line = self.pick_from(TEASE_PAW_LINES);
        self.body.mood = "excited".to_string();
        self.body.pose = if anim == "bat-edge" {
            "sit".to_string()
        } else {
            self.last_rest_pose.as_str().to_string()
        };
        self.body.anim = anim.to_string();
        self.body.bubble_kind = "chat".to_string();
        self.body.bubble_text = Some(line);
        self.pose_reset_at = Some(until);
        self.big_action_until = Some(until);
        self.pending_reset_kind = RestSettleKind::Preserve;
        self.bubble_clear_at = Some(now + Duration::from_millis(dur_ms.max(2200) + 400));
        self.apply_affection_delta(1);
        1
    }

    /// Lightweight facing turn toward a nearby cursor without interrupting actions or autonomy.
    fn handle_cursor_look(&mut self, facing: PetFacing, now: Instant) -> bool {
        if self.dragging
            || self.menu_open
            || self.off_work_away
            || self.body.sleeping
            || self.deep_sleep_active
            || self.activity != PetActivity::Idle
            || !matches!(self.body.surface, PetSurface::Floor | PetSurface::WindowTop)
            || self.big_action_until.map(|t| now < t).unwrap_or(false)
            || self.pose_reset_at.map(|t| now < t).unwrap_or(false)
        {
            return false;
        }
        if self.body.facing == facing {
            return false;
        }
        self.body.facing = facing;
        true
    }

    /// Subtle first-approach near-cursor greeting (silent micro-perk/tilt, zero bubble spam).
    fn handle_hover_greet(&mut self, now: Instant) -> bool {
        if self.dragging
            || self.menu_open
            || self.off_work_away
            || self.body.sleeping
            || self.deep_sleep_active
            || self.activity != PetActivity::Idle
            || !matches!(self.body.surface, PetSurface::Floor | PetSurface::WindowTop)
            || self.big_action_until.map(|t| now < t).unwrap_or(false)
            || self.pose_reset_at.map(|t| now < t).unwrap_or(false)
        {
            return false;
        }
        if self
            .last_hover_greet_at
            .map(|t| now.saturating_duration_since(t) < HOVER_GREET_COOLDOWN)
            .unwrap_or(false)
        {
            return false;
        }
        self.last_hover_greet_at = Some(now);
        if let Some(rp) = RestPose::parse(&self.body.pose) {
            self.last_rest_pose = rp;
        }
        let anim = if (self.next_rand() & 1) == 0 {
            "perk"
        } else {
            "tilt"
        };
        let dur_ms = anim_visual_duration_ms(anim, self.is_xiaoman()).min(850);
        self.body.pose = self.last_rest_pose.as_str().to_string();
        self.body.anim = anim.to_string();
        self.pose_reset_at = Some(now + Duration::from_millis(dur_ms));
        self.pending_reset_kind = RestSettleKind::Preserve;
        true
    }

    fn start_ball_play(
        &mut self,
        now: Instant,
        monitors: &[MonitorRect],
        bubble_text: Option<&str>,
        anim: &str,
        reward_affection: bool,
    ) -> Option<(f64, f64, f64, f64)> {
        self.clear_toy_and_skit();
        self.body.chasing_cursor = false;
        self.body.screen_edge_climb = None;
        self.body.mantle = None;
        self.body.sleeping = false;
        let move_to = self.ground_air_or_climb_to_floor(monitors);
        let (min_pet_x, max_pet_x, _wt, _wb, scale) = crate::window::pet_skits::allowed_pet_x_bounds(
            &self.body,
            monitors,
            self.zone_mode,
            self.strip_width_pct,
            self.strip_align,
        );
        self.body.sync_scale_preserving_feet(scale);
        let stage = self.body.window_size.max(PET_WINDOW_SIZE);
        let pet_sz = stage * scale;
        let paw_reach = crate::window::pet_physics::paw_reach_physical(&self.body, scale);
        let room_left = (self.body.x - min_pet_x).max(0.0);
        let room_right = (max_pet_x - self.body.x).max(0.0);
        let dir = if room_right > room_left + 48.0 * scale {
            1.0
        } else if room_left > room_right + 48.0 * scale {
            -1.0
        } else if (self.next_rand() & 1) == 0 {
            1.0
        } else {
            -1.0
        };
        // Launch the wool ball cleanly from paw reach in a wide parabolic desktop throw (380..=520 px/s!)
        let ball_world_vx = dir * (380.0 + (self.next_rand() % 140) as f64);
        let ball_height_vy = 340.0 + ((self.next_rand() >> 3) % 95) as f64;
        let ball_height = 36.0;
        let ball_world_x = (self.body.center_x() + dir * paw_reach)
            .clamp(min_pet_x + 22.0 * scale, max_pet_x + pet_sz - 22.0 * scale);

        self.body.ball_active = true;
        self.body.ball_x = ((ball_world_x - self.body.x) / scale).clamp(16.0, stage - 20.0);
        self.body.ball_y = (stage - 16.0 - ball_height).clamp(18.0, stage - 16.0);
        self.body.ball_vx = ball_world_vx;
        self.body.ball_vy = -ball_height_vy;
        self.body.vx = 0.0;
        self.body.facing = if dir < 0.0 {
            PetFacing::Left
        } else {
            PetFacing::Right
        };
        self.body.mood = "excited".to_string();
        self.body.pose = "happy".to_string();
        self.body.anim = anim.to_string();
        if let Some(text) = bubble_text {
            self.body.bubble_kind = "chat".to_string();
            self.body.bubble_text = Some(text.to_string());
            self.bubble_clear_at = Some(now + Duration::from_millis(2400));
        }
        self.pose_reset_at = None;
        self.activity = PetActivity::PlayingBall {
            until: now + Duration::from_millis(7500),
            volleys: 0,
            reward_affection,
            pat_until: Some(now + Duration::from_millis(240)),
            chase_delay_until: now + Duration::from_millis(340),
            ball_world_x,
            ball_height,
            ball_world_vx,
            ball_height_vy,
            ball_rot_rad: 0.0,
        };
        move_to
    }

    /// Execute a contextually-selected species habit from `pet_physics::habits::HABIT_TABLE`.
    /// Returns `true` if a habit started.
    fn trigger_species_habit(
        &mut self,
        now: Instant,
        monitors: &[MonitorRect],
        zmemo_windows: &[ExternalWindowRect],
        has_cursor: bool,
        local_hour: u32,
    ) -> bool {
        if !self.interactive_enabled {
            return false;
        }
        let user_typing = self.is_user_typing(now);
        let location = if self.body.anchored_zmemo_type().is_some() {
            HabitLocation::ZmemoWindow
        } else if self.body.surface == PetSurface::WindowTop {
            HabitLocation::WindowTop
        } else {
            HabitLocation::Floor
        };
        let idle_secs = now.saturating_duration_since(self.last_interaction_at).as_secs();
        let roll = self.next_rand();
        let in_strip = self.zone_mode == PetDesktopZoneMode::BottomStrip;
        let ctx = HabitContext {
            profile: self.habit_profile,
            idle_secs,
            affection: self.body.affection,
            mood: &self.body.mood,
            time_band: HabitTimeBand::from_hour(local_hour),
            location,
            has_cursor: has_cursor && !in_strip,
            has_zmemo_open: !zmemo_windows.is_empty() && !in_strip,
            recent_return: self.pending_return_greeting,
            mischief_enabled: self.mischief_enabled && !self.body.pomodoro_active,
            user_typing,
            is_in_window: false,
        };

        let Some(habit) = select_habit(
            &ctx,
            now,
            &self.habit_cooldowns,
            self.last_habit_id,
            roll,
        ) else {
            return false;
        };

        self.habit_cooldowns.insert(habit.id, now);
        self.last_habit_id = Some(habit.id);
        if habit.condition.requires_recent_return {
            self.pending_return_greeting = false;
        }

        let line = if !habit.lines.is_empty() {
            let idx = (self.next_rand() as usize) % habit.lines.len();
            Some(habit.lines[idx])
        } else {
            None
        };

        match habit.effect {
            HabitEffect::AnimateOnly => {
                self.body.sleeping = false;
                self.body.mood = habit.mood.to_string();
                if let Some(txt) = line {
                    self.body.bubble_kind = if habit.condition.is_mischief {
                        "mischief"
                    } else {
                        "chat"
                    }
                    .to_string();
                    self.body.bubble_text = Some(txt.to_string());
                    self.bubble_clear_at = Some(now + Duration::from_millis(3200));
                }
                if habit.condition.requires_recent_return {
                    // Oneko-style alert (!) right before excited return greeting!
                    self.body.pose = "stand".to_string();
                    self.body.anim = "alert".to_string();
                    self.pose_reset_at = None;
                    self.activity = PetActivity::AlertThen {
                        until: now + ONEKO_ALERT_DURATION,
                        next: AlertNext::IdleGreet,
                    };
                } else {
                    if habit.anim == "tilt" && RestPose::parse(&self.body.pose).is_some() {
                        // Keep current `stand`/`sit`/`lie` pose for small in-place head tilt
                    } else {
                        self.body.pose = habit.pose.to_string();
                    }
                    self.body.anim = habit.anim.to_string();
                    let dur_ms = habit
                        .duration_ms
                        .max(anim_visual_duration_ms(habit.anim, self.is_xiaoman()));
                    let until = now + Duration::from_millis(dur_ms);
                    self.pose_reset_at = Some(until);
                    if is_big_action_anim(habit.anim) {
                        self.big_action_until = Some(until);
                    }
                    self.pending_reset_kind =
                        if habit.anim == "loaf" || habit.anim == "wait-lie" {
                            RestSettleKind::EnterLie
                        } else {
                            RestSettleKind::Preserve
                        };
                }
                let delay = self.next_autonomy_delay();
                self.next_autonomy_at = now + delay;
                true
            }
            HabitEffect::PounceNearCursor => {
                if !has_cursor || user_typing {
                    return false;
                }
                self.body.sleeping = false;
                self.body.mood = habit.mood.to_string();
                self.body.pose = "stand".to_string();
                self.body.anim = "alert".to_string();
                if let Some(txt) = line {
                    self.body.bubble_kind = "chat".to_string();
                    self.body.bubble_text = Some(txt.to_string());
                    self.bubble_clear_at = Some(now + Duration::from_millis(2800));
                }
                self.pose_reset_at = None;
                self.activity = PetActivity::AlertThen {
                    until: now + ONEKO_ALERT_DURATION,
                    next: AlertNext::PounceNearCursor {
                        until: now + Duration::from_millis(2400),
                    },
                };
                true
            }
            HabitEffect::PerchOnCompose => {
                if user_typing || !self.mischief_enabled {
                    return false;
                }
                let compose_only: Vec<ExternalWindowRect> = zmemo_windows
                    .iter()
                    .copied()
                    .filter(|w| w.zmemo_type == Some("compose"))
                    .collect();
                if let Some((_, vx, vy)) =
                    pick_zmemo_jump_target(&self.body, &compose_only, monitors)
                {
                    self.body.sleeping = false;
                    self.body.vx = vx;
                    self.body.vy = vy;
                    self.body.surface = PetSurface::Air;
                    self.body.anchored_window = None;
                    self.body.screen_edge_climb = None;
                    self.body.mantle = None;
                    self.body.facing = if vx < 0.0 {
                        PetFacing::Left
                    } else {
                        PetFacing::Right
                    };
                    self.body.mood = habit.mood.to_string();
                    self.body.pose = "happy".to_string();
                    self.body.anim = "hop".to_string();
                    if let Some(txt) = line {
                        self.body.bubble_kind = "mischief".to_string();
                        self.body.bubble_text = Some(txt.to_string());
                        self.bubble_clear_at = Some(now + Duration::from_millis(3400));
                    }
                    self.pose_reset_at = None;
                    self.activity = PetActivity::Airborne {
                        allow_wall_catch: false,
                    };
                    true
                } else {
                    false
                }
            }
            HabitEffect::PushBallVisual => {
                if !self.mischief_enabled || user_typing {
                    return false;
                }
                self.body.ball_active = false;
                self.body.mood = habit.mood.to_string();
                self.body.pose = habit.pose.to_string();
                self.body.anim = habit.anim.to_string();
                if let Some(txt) = line {
                    self.body.bubble_kind = "mischief".to_string();
                    self.body.bubble_text = Some(txt.to_string());
                    self.bubble_clear_at = Some(now + Duration::from_millis(3200));
                }
                let until = now + Duration::from_millis(habit.duration_ms);
                self.pose_reset_at = Some(until);
                self.big_action_until = Some(until);
                self.pending_reset_kind = RestSettleKind::Preserve;
                let delay = self.next_autonomy_delay();
                self.next_autonomy_at = now + delay;
                true
            }
            HabitEffect::FetchBallVisual => {
                self.body.ball_active = false;
                self.body.mood = habit.mood.to_string();
                self.body.pose = habit.pose.to_string();
                self.body.anim = habit.anim.to_string();
                if let Some(txt) = line {
                    self.body.bubble_kind = "chat".to_string();
                    self.body.bubble_text = Some(txt.to_string());
                    self.bubble_clear_at = Some(now + Duration::from_millis(3200));
                }
                let until = now + Duration::from_millis(habit.duration_ms);
                self.pose_reset_at = Some(until);
                self.big_action_until = Some(until);
                self.pending_reset_kind = RestSettleKind::AfterMove;
                let delay = self.next_autonomy_delay();
                self.next_autonomy_at = now + delay;
                true
            }
            HabitEffect::NapSleep => {
                self.body.sleeping = true;
                self.body.mood = "sleepy".to_string();
                let yawn_ms = anim_visual_duration_ms(habit.anim, self.is_xiaoman())
                    .max(habit.duration_ms);
                self.body.pose = if habit.anim == "yawn" {
                    "sit".to_string()
                } else {
                    "sleep".to_string()
                };
                self.body.anim = habit.anim.to_string();
                if let Some(txt) = line {
                    self.body.bubble_kind = "chat".to_string();
                    self.body.bubble_text = Some(txt.to_string());
                    self.bubble_clear_at = Some(now + Duration::from_millis(2800));
                }
                self.pose_reset_at = if habit.anim == "yawn" {
                    Some(now + Duration::from_millis(yawn_ms))
                } else {
                    None
                };
                self.pending_reset_kind = RestSettleKind::Preserve;
                self.next_rest_pose_at = None;
                let nap_delay = self.nap_sleep_duration();
                self.next_autonomy_at = now + nap_delay;
                true
            }
        }
    }

    fn launch_jump_to_zmemo(
        &mut self,
        now: Instant,
        monitors: &[MonitorRect],
        zmemo_windows: &[ExternalWindowRect],
    ) -> bool {
        self.body.chasing_cursor = false;
        self.body.ball_active = false;
        self.body.screen_edge_climb = None;
        self.body.mantle = None;

        if let Some((target, vx, vy)) =
            pick_zmemo_jump_target(&self.body, zmemo_windows, monitors)
        {
            self.body.vx = vx;
            self.body.vy = vy;
            self.body.surface = PetSurface::Air;
            self.body.anchored_window = None;
            self.body.facing = if vx < 0.0 {
                PetFacing::Left
            } else {
                PetFacing::Right
            };
            self.body.pose = "happy".to_string();
            self.body.anim = "hop".to_string();
            self.body.mood = "excited".to_string();
            self.body.bubble_kind = "chat".to_string();
            self.body.bubble_text = Some(
                match target.zmemo_type {
                    Some("compose") => "跳到速记栏上陪你打字啦！",
                    Some("drawer") => "蹦上主抽屉顶上啦！",
                    _ => "跳到便签上帮你看着啦！",
                }
                .to_string(),
            );
            self.bubble_clear_at = Some(now + Duration::from_millis(2800));
            self.pose_reset_at = None;
            self.activity = PetActivity::Airborne {
                allow_wall_catch: false,
            };
            true
        } else {
            self.body.pose = "happy".to_string();
            self.body.anim = "tilt".to_string();
            self.body.mood = "cozy".to_string();
            self.body.bubble_kind = "chat".to_string();
            self.body.bubble_text = Some("先钉一个速记栏或便签，我再跳上去哦～".to_string());
            self.bubble_clear_at = Some(now + Duration::from_millis(3000));
            self.pose_reset_at = Some(now + Duration::from_millis(1600));
            self.pending_reset_kind = RestSettleKind::Preserve;
            false
        }
    }

    /// Start walking smoothly to the nearest quiet bottom corner (WindowPet-inspired non-intrusive retreat).
    fn start_dodge_corner(&mut self, now: Instant, monitors: &[MonitorRect]) -> bool {
        let Some(idx) = find_nearest_monitor_index(monitors, self.body.center_x(), self.body.center_y())
        else {
            return false;
        };
        let mon = &monitors[idx];
        let mon_scale = mon.scale_factor.clamp(0.5, 4.0);
        let mon_size = self.body.window_size * mon_scale;
        let (left_x, right_x) = if self.zone_mode == PetDesktopZoneMode::BottomStrip {
            compute_bottom_strip_x_bounds(mon, mon_size, self.strip_width_pct, self.strip_align)
        } else {
            let pad = 16.0 * mon_scale;
            let lx = mon.work_x + pad;
            let rx = (mon.work_x + mon.work_width - mon_size - pad).max(lx);
            (lx, rx)
        };
        let target_x = if self.zone_mode == PetDesktopZoneMode::BottomStrip {
            if (self.body.x - left_x).abs() <= (self.body.x - right_x).abs() {
                left_x
            } else {
                right_x
            }
        } else {
            let left_outer = is_outer_edge(monitors, idx, DockSide::Left);
            let right_outer = is_outer_edge(monitors, idx, DockSide::Right);
            match (left_outer, right_outer) {
                (true, false) => left_x,
                (false, true) => right_x,
                _ => {
                    if (self.body.x - left_x).abs() <= (self.body.x - right_x).abs() {
                        left_x
                    } else {
                        right_x
                    }
                }
            }
        };

        self.body.chasing_cursor = false;
        self.body.ball_active = false;
        self.body.screen_edge_climb = None;
        self.body.mantle = None;
        self.body.sleeping = false;
        self.body.mood = "cozy".to_string();
        self.body.bubble_kind = "chat".to_string();
        self.body.bubble_text = Some("好哒，我去角落乖乖待着不挡你～".to_string());
        self.bubble_clear_at = Some(now + Duration::from_millis(2400));
        self.pose_reset_at = None;

        if self.body.surface != PetSurface::Floor {
            // Hop off smoothly toward the target corner under gravity
            let dir = if target_x < self.body.x { -1.0 } else { 1.0 };
            self.body.surface = PetSurface::Air;
            self.body.anchored_window = None;
            self.body.vx = dir * 180.0 * mon_scale;
            self.body.vy = -190.0 * mon_scale;
            self.body.facing = if dir < 0.0 {
                PetFacing::Left
            } else {
                PetFacing::Right
            };
            self.body.pose = "happy".to_string();
            self.body.anim = "hop".to_string();
            self.activity = PetActivity::Airborne {
                allow_wall_catch: false,
            };
        } else {
            self.body.facing = if target_x < self.body.x {
                PetFacing::Left
            } else {
                PetFacing::Right
            };
            self.body.pose = "walk".to_string();
            self.body.anim = "walk".to_string();
            self.activity = PetActivity::DodgeCorner {
                target_x,
                until: now + Duration::from_secs(10),
            };
        }
        true
    }

    fn next_screen_edge_pause_duration(&mut self) -> Duration {
        let span = SCREEN_EDGE_PAUSE_MAX_MS - SCREEN_EDGE_PAUSE_MIN_MS + 1;
        Duration::from_millis(SCREEN_EDGE_PAUSE_MIN_MS + (self.next_rand() % span))
    }

    fn walk_to_climb_timeout(&self, target_approach_x: f64, monitors: &[MonitorRect]) -> Duration {
        let scale = find_nearest_monitor_index(monitors, self.body.center_x(), self.body.center_y())
            .map(|i| monitors[i].scale_factor.clamp(0.5, 4.0))
            .unwrap_or_else(|| self.body.current_scale.clamp(0.5, 4.0));
        let logical_dist = (target_approach_x - self.body.x).abs() / scale;
        let est_secs = logical_dist / (PET_WALK_SPEED * 0.72) + 4.0;
        Duration::from_secs_f64(est_secs.clamp(12.0, 60.0))
    }

    /// Start walking smoothly to a climbable edge (or attach immediately if already adjacent).
    /// NEVER teleports across the screen!
    fn start_climb_request(
        &mut self,
        now: Instant,
        monitors: &[MonitorRect],
        all_windows: &[ExternalWindowRect],
        prefer_screen_edge_only: bool,
    ) -> Option<(f64, f64)> {
        self.body.chasing_cursor = false;
        self.body.ball_active = false;
        self.body.sleeping = false;
        self.body.mantle = None;

        // If perched on a window top, try smooth reverse-mantle climb DOWN first!
        if !prefer_screen_edge_only
            && self.body.surface == PetSurface::WindowTop
            && try_start_window_climb_down(&mut self.body, monitors, all_windows)
        {
            self.activity = PetActivity::Mantling;
            self.body.mood = "excited".to_string();
            self.body.bubble_kind = "chat".to_string();
            self.body.bubble_text = Some("顺着窗边慢慢爬下去啦～".to_string());
            self.bubble_clear_at = Some(now + Duration::from_millis(2000));
            return None;
        }

        // 1. Normal climb prefers a visible climbable window over an adjacent screen outer edge,
        // and attaches directly to the exact planned edge when already adjacent.
        let mut target = None;
        if !prefer_screen_edge_only {
            if let Some(win_target) =
                find_nearest_visible_window_climb_target(&self.body, monitors, all_windows)
            {
                if try_attach_climb_target(
                    &mut self.body,
                    &win_target,
                    monitors,
                    all_windows,
                    MAX_DIRECT_CLIMB_ATTACH_DIST,
                ) {
                    self.activity = PetActivity::Climbing;
                    self.body.mood = "excited".to_string();
                    self.body.bubble_kind = "chat".to_string();
                    self.body.bubble_text = Some("爬窗去啦！".to_string());
                    self.bubble_clear_at = Some(now + Duration::from_millis(1800));
                    return Some((self.body.x, self.body.y));
                }
                target = Some(win_target);
            }
        }

        // 2. Explicit screen-edge climb, or fallback when no visible climbable window exists.
        if target.is_none() {
            if try_attach_screen_edge_climb_within(
                &mut self.body,
                monitors,
                MAX_DIRECT_CLIMB_ATTACH_DIST,
            ) {
                self.activity = PetActivity::Climbing;
                self.body.mood = "excited".to_string();
                self.body.bubble_kind = "chat".to_string();
                self.body.bubble_text = Some("沿着屏幕边边向上爬～".to_string());
                self.bubble_clear_at = Some(now + Duration::from_millis(2200));
                return Some((self.body.x, self.body.y));
            }
            target = find_nearest_screen_outer_edge_target(&self.body, monitors);
        }

        if let Some(target) = target {
            if self.body.surface != PetSurface::Floor {
                // Hop down first before walking to the edge (scaled to active monitor DPI on Windows).
                let hop_scale = find_nearest_monitor_index(
                    monitors,
                    self.body.center_x(),
                    self.body.center_y(),
                )
                .map(|i| monitors[i].scale_factor.clamp(0.5, 4.0))
                .unwrap_or_else(|| self.body.current_scale.clamp(0.5, 4.0));
                let (hop_vx, hop_vy) =
                    compute_climb_hop_off_velocity(target.approach_x, self.body.x, hop_scale);
                self.body.surface = PetSurface::Air;
                self.body.anchored_window = None;
                self.body.screen_edge_climb = None;
                self.body.vx = hop_vx;
                self.body.vy = hop_vy;
                self.activity = PetActivity::Airborne {
                    allow_wall_catch: true,
                };
            } else {
                self.body.facing = if target.approach_x < self.body.x {
                    PetFacing::Left
                } else {
                    PetFacing::Right
                };
                self.body.pose = "walk".to_string();
                self.body.anim = "walk".to_string();
                let walk_timeout = self.walk_to_climb_timeout(target.approach_x, monitors);
                self.activity = PetActivity::WalkToClimb {
                    target,
                    until: now + walk_timeout,
                };
            }
            self.body.mood = "excited".to_string();
            self.body.bubble_kind = "chat".to_string();
            self.body.bubble_text = Some(match target.kind {
                ClimbTargetKind::WindowEdge { .. } => "走去窗边爬爬看～".to_string(),
                ClimbTargetKind::ScreenOuterEdge { .. } => "走去屏幕边边爬上去～".to_string(),
            });
            self.bubble_clear_at = Some(now + Duration::from_millis(2000));
            self.pose_reset_at = None;
            return None;
        }

        self.body.pose = "happy".to_string();
        self.body.anim = "tilt".to_string();
        self.body.bubble_kind = "chat".to_string();
        self.body.bubble_text = Some("附近没有看得见的可爬边缘哦".to_string());
        self.bubble_clear_at = Some(now + Duration::from_millis(2400));
        self.pose_reset_at = Some(now + Duration::from_millis(1400));
        self.pending_reset_kind = RestSettleKind::Preserve;
        let delay = self.next_autonomy_delay();
        self.next_autonomy_at = now + delay;
        None
    }
}

struct PetEngine {
    inner: Mutex<PetRuntime>,
    wake: Condvar,
}

fn lifecycle_sync_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

fn engine() -> &'static PetEngine {
    static ENGINE: OnceLock<PetEngine> = OnceLock::new();
    ENGINE.get_or_init(|| PetEngine {
        inner: Mutex::new(PetRuntime::new()),
        wake: Condvar::new(),
    })
}

fn fnv1a_window_key(label: &str) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for b in label.as_bytes() {
        hash ^= *b as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    if hash == 0 {
        1
    } else {
        hash
    }
}

fn care_line_for_hour(hour: u32) -> &'static str {
    match hour {
        5..=10 => "早安呀！专注之余记得喝杯温水开启元气一天 ☀️",
        11..=17 => "已经专注 40 分钟啦，喝口水伸个懒腰吧 💧",
        18..=22 => "傍晚辛苦啦，抬头看看远处 10 秒放松眼睛 ✨",
        _ => "夜深啦，早点休息，明天我还在桌面等你 🌙",
    }
}

fn anim_visual_duration_ms(anim: &str, is_xiaoman: bool) -> u64 {
    match anim {
        "perk" => 1500,
        "tilt" => 1550,
        "nod" => 1650,
        "shy" => 1500,
        "pat" => 1500,
        "hop" => {
            if is_xiaoman {
                1450
            } else {
                1050
            }
        }
        "celebrate" => {
            if is_xiaoman {
                1500
            } else {
                1150
            }
        }
        "land" => 400,
        "pickup" => 190,
        "mantle" => 360,
        "alert" => {
            if is_xiaoman {
                1350
            } else {
                580
            }
        }
        "stretch" => {
            if is_xiaoman {
                3000
            } else {
                2000
            }
        }
        "lick-paw" => {
            if is_xiaoman {
                2550
            } else {
                2000
            }
        }
        "knead" => {
            if is_xiaoman {
                2750
            } else {
                2100
            }
        }
        "loaf" => 2550,
        "pounce" => {
            if is_xiaoman {
                2200
            } else {
                1400
            }
        }
        "bat-edge" | "wave" | "push-ball" => {
            if is_xiaoman {
                2200
            } else {
                1550
            }
        }
        "snub" => {
            if is_xiaoman {
                2000
            } else {
                1750
            }
        }
        "chase-tail" => 1950,
        "dig" => 1550,
        "wait-lie" => 2400,
        "fetch-ball" => 2050,
        "greet" => {
            if is_xiaoman {
                2200
            } else {
                1850
            }
        }
        "wag" => 1800,
        "pixel-beep" => 1750,
        "pixel-scan" => 1800,
        "pixel-charge" => 1850,
        "petted" => {
            if is_xiaoman {
                2200
            } else {
                1800
            }
        }
        "roll" => {
            if is_xiaoman {
                2450
            } else {
                1100
            }
        }
        "eat" | "munch" => {
            if is_xiaoman {
                2650
            } else {
                1350
            }
        }
        "yawn" => {
            if is_xiaoman {
                2950
            } else {
                2150
            }
        }
        "pout" => {
            if is_xiaoman {
                2000
            } else {
                1800
            }
        }
        "worried-shake" => {
            if is_xiaoman {
                2200
            } else {
                1250
            }
        }
        "scratch" => {
            if is_xiaoman {
                2200
            } else {
                1650
            }
        }
        _ => 1200,
    }
}

fn species_big_action_sequence(
    profile: HabitProfile,
    is_xiaoman: bool,
) -> &'static [(&'static str, &'static str)] {
    if is_xiaoman && !XIAOMAN_ROLL_ENABLED {
        return &[
            ("stand", "stretch"),
            ("sit", "lick-paw"),
            ("sit", "knead"),
            ("sit", "scratch"),
            ("sit", "wave"),
            ("sit", "yawn"),
            ("stand", "pounce"),
        ];
    }
    match profile {
        HabitProfile::Cat => &[
            ("stand", "stretch"),
            ("sit", "lick-paw"),
            ("happy", "roll"),
            ("sit", "knead"),
            ("sit", "scratch"),
            ("sit", "wave"),
            ("sit", "yawn"),
            ("stand", "pounce"),
        ],
        HabitProfile::Puppy => &[
            ("happy", "hop"),
            ("happy", "chase-tail"),
            ("happy", "roll"),
            ("happy", "wag"),
            ("sit", "wave"),
            ("sit", "scratch"),
            ("stand", "dig"),
            ("sit", "yawn"),
        ],
        HabitProfile::Pixel => &[
            ("happy", "pixel-beep"),
            ("stand", "pixel-scan"),
            ("happy", "hop"),
            ("happy", "roll"),
            ("sit", "wave"),
            ("sit", "pixel-charge"),
        ],
    }
}

fn trick_bubble_for_anim(anim: &str, profile: HabitProfile, is_xiaoman: bool) -> &'static str {
    match anim {
        "stretch" => {
            if is_xiaoman {
                "小满伸个大长懒腰～"
            } else {
                "伸个大懒腰～骨头都松快啦"
            }
        }
        "lick-paw" => {
            if is_xiaoman {
                "小满舔舔小肉垫，洗把脸～"
            } else {
                "舔舔小爪子，仪容满分！"
            }
        }
        "roll" => match profile {
            HabitProfile::Cat => {
                if is_xiaoman {
                    "小满翻个毛绒肚皮给你看～"
                } else {
                    "翻个毛绒肚皮给你看…限时三秒哦"
                }
            }
            HabitProfile::Puppy => "咕噜咕噜翻肚皮！求夸夸 🐾",
            HabitProfile::Pixel => "360° 像素翻滚特技达成 ★",
        },
        "knead" => "踩踩奶～给你按个软绵绵的摩～",
        "scratch" => match profile {
            HabitProfile::Puppy => "后腿啪嗒挠挠耳朵，好痒呀～",
            _ => "后爪挠挠耳朵再甩甩头～",
        },
        "wave" => match profile {
            HabitProfile::Puppy => "汪！举起小爪子跟你打招呼 🐾",
            HabitProfile::Pixel => "HI PLAYER! 像素招手致意 👋",
            HabitProfile::Cat => "招招小爪子～给你比个心！",
        },
        "yawn" => match profile {
            HabitProfile::Puppy => "嗷呜——打个大哈欠，瞬间满电！",
            _ => "啊呜——打个大哈欠，继续陪你～",
        },
        "pounce" => "咻！看本喵一记精准飞扑！",
        "hop" => match profile {
            HabitProfile::Pixel => "JUMP! 8-BIT 跳跃特技 ⬆",
            _ => "蹦跶一下！今天活力满满 ✨",
        },
        "chase-tail" => "转圈圈追尾巴——差一点就咬到啦！",
        "wag" => "尾巴摇成小风扇！随时待命 🐾",
        "dig" => "刨刨刨！挖个好运小宝藏给你 🦴",
        "pixel-beep" => "♪ BEEP-BOOP! 像素音效连播！",
        "pixel-scan" => "SCANNING... 检测到超高颜值主人 ✓",
        "pixel-charge" => "⚡ 像素核心充能 100%！",
        _ => "看我给你秀个拿手动作 ✨",
    }
}

fn is_small_click_anim(anim: &str) -> bool {
    matches!(anim, "tilt" | "perk" | "nod" | "shy" | "pat")
}

fn is_big_action_anim(anim: &str) -> bool {
    matches!(
        anim,
        "stretch"
            | "lick-paw"
            | "roll"
            | "hop"
            | "celebrate"
            | "eat"
            | "munch"
            | "knead"
            | "pounce"
            | "push-ball"
            | "bat-edge"
            | "snub"
            | "chase-tail"
            | "dig"
            | "fetch-ball"
            | "greet"
            | "wag"
            | "wave"
            | "yawn"
            | "scratch"
            | "pixel-beep"
            | "pixel-scan"
            | "pixel-charge"
    )
}

fn greeting_for_hour(hour: u32) -> &'static str {
    match hour {
        5..=10 => "早安呀！今天也在桌面陪你～ ☀️",
        11..=13 => "午安～记得好好吃顿饭哦 🍱",
        14..=17 => "下午好呀，一起轻松划掉待办吧 ✨",
        18..=22 => "晚上好～辛苦一天啦，我在这里陪你 🌆",
        _ => "这么晚还在忙呀，注意别太累啦 🌙",
    }
}

fn current_local_hour() -> u32 {
    pet_memory::current_local_datetime().hour as u32
}

fn pick_zmemo_jump_target(
    body: &PetBody,
    zmemo_windows: &[ExternalWindowRect],
    monitors: &[MonitorRect],
) -> Option<(ExternalWindowRect, f64, f64)> {
    let current_key = body.anchored_window.map(|w| w.window_key).unwrap_or(0);
    let pet_cx = body.center_x();
    let pet_mon = find_nearest_monitor_index(monitors, pet_cx, body.center_y());

    let mut ranked: Vec<&ExternalWindowRect> = zmemo_windows
        .iter()
        .filter(|w| w.zmemo_type.is_some())
        .collect();
    ranked.sort_by(|a, b| {
        let a_is_cur = current_key != 0 && a.window_key == current_key;
        let b_is_cur = current_key != 0 && b.window_key == current_key;
        let a_cx = a.x + a.width * 0.5;
        let b_cx = b.x + b.width * 0.5;
        let a_other_mon = find_nearest_monitor_index(monitors, a_cx, a.y + 10.0) != pet_mon;
        let b_other_mon = find_nearest_monitor_index(monitors, b_cx, b.y + 10.0) != pet_mon;
        a_is_cur
            .cmp(&b_is_cur)
            .then_with(|| a_other_mon.cmp(&b_other_mon))
            .then_with(|| (a_cx - pet_cx).abs().total_cmp(&(b_cx - pet_cx).abs()))
    });

    for win in ranked {
        if let Some((vx, vy)) = compute_jump_to_perch(body, win, monitors) {
            return Some((*win, vx, vy));
        }
    }
    None
}

fn pick_zmemo_jump_velocity(
    body: &PetBody,
    zmemo_windows: &[ExternalWindowRect],
    monitors: &[MonitorRect],
) -> Option<(f64, f64)> {
    pick_zmemo_jump_target(body, zmemo_windows, monitors).map(|(_, vx, vy)| (vx, vy))
}

fn read_zmemo_window_bounds(win: &WebviewWindow) -> Option<(f64, f64, f64, f64, f64)> {
    if !win.is_visible().unwrap_or(false) || win.is_minimized().unwrap_or(false) {
        return None;
    }
    #[cfg(target_os = "macos")]
    {
        let (x, y, w, h) = platform::read_window_frame_logical(win)?;
        Some((x, y, w, h, 1.0))
    }
    #[cfg(not(target_os = "macos"))]
    {
        let pos = win.outer_position().ok()?;
        let size = win.outer_size().ok()?;
        let scale = win.scale_factor().unwrap_or(1.0).max(0.5);
        Some((
            pos.x as f64,
            pos.y as f64,
            size.width as f64,
            size.height as f64,
            scale,
        ))
    }
}

/// Collect live ZMemo windows (open `sticky-*` windows + expanded `drawer`) as high-priority perches.
pub fn collect_zmemo_perch_windows(app: &AppHandle) -> Vec<ExternalWindowRect> {
    let Some(state) = app.try_state::<AppState>() else {
        return Vec::new();
    };

    let mut compose_perches = Vec::new();
    let mut other_sticky_perches = Vec::new();

    if let Ok(stickies) = state.repo.list_open_sticky_windows() {
        for sticky in stickies {
            let Some(kind) = normalize_zmemo_perch_type(&sticky.target_type) else {
                continue;
            };
            let label = format!("sticky-{}", sticky.id);
            let Some(win) = app.get_webview_window(&label) else {
                continue;
            };
            let Some((x, y, w, h, scale)) = read_zmemo_window_bounds(&win) else {
                continue;
            };
            let key = fnv1a_window_key(&label);
            // Prefer the measured visible surface (compose: input capsule when frameless, full card
            // while hovered) so the pet never stands on the transparent window padding above it.
            let measured = crate::window::sticky_input::perch_surface(&label).and_then(
                |(rx, ry, rw, rh)| {
                    let px = x + rx.max(0.0) * scale;
                    let py = y + ry.max(0.0) * scale;
                    let pw = (rw * scale).min(x + w - px);
                    let ph = (rh * scale).min(y + h - py);
                    (pw > 0.0 && ph > 0.0).then_some((px, py, pw, ph))
                },
            );
            if kind == "compose" {
                let (px, py, pw, ph) = measured.unwrap_or_else(|| {
                    // Fallback before the WebView reports: 48px viewport padding + hidden toolbar
                    let top_inset = 80.0 * scale;
                    let side_inset = 14.0 * scale;
                    (
                        x + side_inset,
                        y + top_inset,
                        (w - side_inset * 2.0).max(140.0 * scale),
                        (h - top_inset).max(28.0 * scale),
                    )
                });
                compose_perches.push(ExternalWindowRect::zmemo(px, py, pw, ph, kind, key));
            } else {
                let (px, py, pw, ph) = measured.unwrap_or((x, y, w, h));
                other_sticky_perches.push(ExternalWindowRect::zmemo(px, py, pw, ph, kind, key));
            }
        }
    }

    let mut perches = compose_perches;
    perches.extend(other_sticky_perches);

    let drawer_expanded = state
        .drawer_state
        .lock()
        .map(|g| !g.collapsed)
        .unwrap_or(false);
    if drawer_expanded {
        if let Some(drawer_win) = app.get_webview_window(DRAWER_LABEL) {
            if let Some((x, y, w, h, _)) = read_zmemo_window_bounds(&drawer_win) {
                perches.push(ExternalWindowRect::zmemo(
                    x,
                    y,
                    w,
                    h,
                    "drawer",
                    fnv1a_window_key(DRAWER_LABEL),
                ));
            }
        }
    }

    perches
}

fn collect_all_perch_windows(app: &AppHandle) -> (Vec<ExternalWindowRect>, Vec<ExternalWindowRect>) {
    let zmemo = collect_zmemo_perch_windows(app);
    let mut all = zmemo.clone();
    all.extend(platform::list_visible_external_windows());
    (zmemo, all)
}

fn collect_desktop_monitors(app: &AppHandle) -> Vec<MonitorRect> {
    if let Some(pet_win) = app.get_webview_window(DESKTOP_PET_LABEL) {
        let mons = collect_monitors(&pet_win);
        if !mons.is_empty() {
            return mons;
        }
    }
    if let Some(drawer_win) = app.get_webview_window(DRAWER_LABEL) {
        return collect_monitors(&drawer_win);
    }
    Vec::new()
}

/// Pure 4-way anti-overflow bubble layout calculator.
/// Returns `(placement, visible_top_in_stage, wing_left, wing_right, wing_bottom)` in logical CSS px.
/// Wings are only allocated when an active bubble/hook overlay needs side/bottom space outside the
/// compact pet square, keeping the pet's exact screen coordinates locked (`win_x + wing_left * scale == body.x`).
pub(crate) fn compute_pet_bubble_layout(
    monitors: &[MonitorRect],
    body: &PetBody,
    has_bubble_overlay: bool,
    menu_open: bool,
    dragging: bool,
) -> (String, f64, f64, f64, f64) {
    if monitors.is_empty() {
        return ("top".to_string(), 0.0, 0.0, 0.0, 0.0);
    }
    let scale = sanitize_scale(body.current_scale);
    let stage = body.window_size.max(PET_WINDOW_SIZE);
    let pet_desk = stage * scale;
    let mon_idx =
        find_nearest_monitor_index(monitors, body.x + pet_desk * 0.5, body.y + pet_desk * 0.5)
            .unwrap_or(0);
    let mon = &monitors[mon_idx];
    let mon_scale = sanitize_scale(mon.scale_factor);
    let eff_scale = if (mon_scale - scale).abs() > 0.05 {
        mon_scale
    } else {
        scale
    };
    let eff_pet_desk = stage * eff_scale;

    let visible_top_in_stage = ((mon.work_y - body.y) / eff_scale).clamp(0.0, stage);
    let head_height = match body.pose.as_str() {
        "lie" | "sleep" => body.sprite_width * 0.62,
        "sit" => body.sprite_width * 0.80,
        "climb" => body.sprite_width * 1.05,
        _ => body.sprite_width * 0.96,
    };
    let head_top_in_stage = (stage - head_height).clamp(0.0, stage);
    let visible_above_head = (head_top_in_stage - visible_top_in_stage).max(0.0);

    let space_left = ((body.x - mon.work_x) / eff_scale).max(0.0);
    let space_right =
        (((mon.work_x + mon.work_width) - (body.x + eff_pet_desk)) / eff_scale).max(0.0);
    let space_bottom =
        (((mon.work_y + mon.work_height) - (body.y + eff_pet_desk)) / eff_scale).max(0.0);

    let placement = match body.surface {
        PetSurface::ClimbRight => {
            if space_left >= 96.0 {
                "left"
            } else if visible_above_head >= 68.0 {
                "top"
            } else if space_right >= 96.0 {
                "right"
            } else if space_bottom >= 56.0 {
                "bottom"
            } else {
                "left"
            }
        }
        PetSurface::ClimbLeft => {
            if space_right >= 96.0 {
                "right"
            } else if visible_above_head >= 68.0 {
                "top"
            } else if space_left >= 96.0 {
                "left"
            } else if space_bottom >= 56.0 {
                "bottom"
            } else {
                "right"
            }
        }
        _ => {
            if visible_above_head >= 68.0 {
                "top"
            } else if space_left.max(space_right) >= 120.0 {
                if space_right >= 156.0 && space_left >= 156.0 {
                    match body.facing {
                        PetFacing::Left => "left",
                        PetFacing::Right => "right",
                    }
                } else if space_right >= space_left {
                    "right"
                } else {
                    "left"
                }
            } else if space_bottom >= 56.0 {
                "bottom"
            } else if space_left.max(space_right) >= 72.0 {
                if space_right >= space_left {
                    "right"
                } else {
                    "left"
                }
            } else {
                "top"
            }
        }
    };

    let allow_wings =
        has_bubble_overlay && !menu_open && !dragging && body.surface != PetSurface::Air;
    let quantize_wing = |avail: f64, max_wing: f64| -> f64 {
        if avail >= max_wing {
            max_wing
        } else {
            let q = (avail / 16.0).floor() * 16.0;
            if q >= 24.0 {
                q
            } else {
                0.0
            }
        }
    };

    let (wing_left, wing_right, wing_bottom) = if !allow_wings {
        (0.0, 0.0, 0.0)
    } else {
        match placement {
            "left" => (quantize_wing(space_left, PET_BUBBLE_WING_HORIZ_MAX), 0.0, 0.0),
            "right" => (0.0, quantize_wing(space_right, PET_BUBBLE_WING_HORIZ_MAX), 0.0),
            "bottom" => (0.0, 0.0, quantize_wing(space_bottom, PET_BUBBLE_WING_BOTTOM_MAX)),
            _ => (0.0, 0.0, 0.0),
        }
    };

    (
        placement.to_string(),
        (visible_top_in_stage * 10.0).round() / 10.0,
        wing_left,
        wing_right,
        wing_bottom,
    )
}

#[cfg(any(not(target_os = "macos"), test))]
fn resolve_pet_window_frame_non_macos(
    monitors: &[MonitorRect],
    x: f64,
    y: f64,
    logical_window_size: f64,
    cur_scale: f64,
    wl: f64,
    wr: f64,
    wb: f64,
) -> (f64, f64, f64, f64) {
    let base_size = logical_window_size.max(PET_WINDOW_SIZE);
    let safe_cur_scale = if cur_scale.is_finite() && cur_scale > 0.1 {
        cur_scale
    } else {
        1.0
    };
    let scale = if !monitors.is_empty() {
        monitor_scale_at(
            monitors,
            x + base_size * safe_cur_scale * 0.5,
            y + base_size * safe_cur_scale * 0.5,
        )
    } else {
        safe_cur_scale
    };
    let old_size = base_size * safe_cur_scale;
    let new_size = base_size * scale;
    let adj_x = x + (old_size - new_size) * 0.5;
    let adj_y = y + (old_size - new_size);
    let win_w = base_size + wl + wr;
    let win_h = base_size + wb;
    (adj_x - wl * scale, adj_y, win_w * scale, win_h * scale)
}

fn move_pet_window(
    win: &WebviewWindow,
    _monitors: &[MonitorRect],
    x: f64,
    y: f64,
    logical_window_size: f64,
    cur_scale: f64,
) {
    crate::diagnostics::record_pet_move();
    let base_size = logical_window_size.max(PET_WINDOW_SIZE);
    let (wl, wr, wb) = current_bubble_wings();
    #[cfg(target_os = "macos")]
    {
        let _ = cur_scale;
        let win_w = base_size + wl + wr;
        let win_h = base_size + wb;
        let _ = platform::set_window_frame_logical(win, x - wl, y, win_w, win_h, None);
    }
    #[cfg(not(target_os = "macos"))]
    {
        let safe_cur_scale = if cur_scale.is_finite() && cur_scale > 0.1 {
            cur_scale
        } else {
            win.scale_factor().unwrap_or(1.0).max(0.5)
        };
        let (fx, fy, fw, fh) = resolve_pet_window_frame_non_macos(
            _monitors,
            x,
            y,
            base_size,
            safe_cur_scale,
            wl,
            wr,
            wb,
        );
        let _ = platform::set_window_frame_desktop(win, fx, fy, fw, fh, None);
    }
}

/// Move and size the desktop-pet window using an already-resolved drag scale factor so
/// `x = cursor.x - anchor_x * scale` and `size = window_size * scale` NEVER diverge at mixed-DPI seams.
fn move_pet_window_with_exact_scale(
    win: &WebviewWindow,
    x: f64,
    y: f64,
    logical_window_size: f64,
    resolved_scale: f64,
) {
    crate::diagnostics::record_pet_move();
    let base_size = logical_window_size.max(PET_WINDOW_SIZE);
    #[cfg(target_os = "macos")]
    {
        let _ = resolved_scale;
        let _ = platform::set_window_frame_logical(win, x, y, base_size, base_size, None);
    }
    #[cfg(not(target_os = "macos"))]
    {
        let scale = if resolved_scale.is_finite() && resolved_scale > 0.1 {
            resolved_scale.clamp(0.5, 4.0)
        } else {
            win.scale_factor().unwrap_or(1.0).max(0.5)
        };
        let size = base_size * scale;
        let _ = platform::set_window_frame_desktop(win, x, y, size, size, None);
    }
}

fn set_pet_window_rect(
    win: &WebviewWindow,
    x: f64,
    y: f64,
    logical_width: f64,
    logical_height: f64,
    resolved_scale: f64,
) {
    crate::diagnostics::record_pet_move();
    let safe_w = logical_width.max(PET_WINDOW_SIZE);
    let safe_h = logical_height.max(PET_WINDOW_SIZE);
    #[cfg(target_os = "macos")]
    {
        let _ = resolved_scale;
        let _ = platform::set_window_frame_logical(win, x, y, safe_w, safe_h, None);
    }
    #[cfg(not(target_os = "macos"))]
    {
        let scale = if resolved_scale.is_finite() && resolved_scale > 0.1 {
            resolved_scale.clamp(0.5, 4.0)
        } else {
            win.scale_factor().unwrap_or(1.0).max(0.5)
        };
        let _ = platform::set_window_frame_desktop(win, x, y, safe_w * scale, safe_h * scale, None);
    }
}

fn resolve_pet_menu_coord_scale(
    win: &WebviewWindow,
    monitors: &[MonitorRect],
    x: f64,
    y: f64,
    logical_window_size: f64,
    cur_scale: f64,
) -> f64 {
    #[cfg(target_os = "macos")]
    {
        let _ = (win, monitors, x, y, logical_window_size, cur_scale);
        1.0
    }
    #[cfg(not(target_os = "macos"))]
    {
        let safe_cur_scale = if cur_scale.is_finite() && cur_scale > 0.1 {
            cur_scale.clamp(0.5, 4.0)
        } else {
            win.scale_factor().unwrap_or(1.0).clamp(0.5, 4.0)
        };
        let base_size = logical_window_size.max(PET_WINDOW_SIZE);
        if !monitors.is_empty() {
            monitor_scale_at(
                monitors,
                x + base_size * safe_cur_scale * 0.5,
                y + base_size * safe_cur_scale * 0.5,
            )
            .clamp(0.5, 4.0)
        } else {
            safe_cur_scale
        }
    }
}

/// Pure layout calculator for the side-by-side non-occluding pet right-click menu.
/// Returns `(expanded_win_x, expanded_win_y, PetMenuLayoutDto)` in the same coordinate unit as
/// `pet_x`/`pet_y` (`coord_scale = 1.0` logical pts on macOS; `monitor_scale` desktop px on Windows)
/// while guaranteeing `win_x + stage_offset_x * scale == pet_x` and zero overlap with the pet stage.
pub(crate) fn compute_pet_menu_layout(
    monitors: &[MonitorRect],
    pet_x: f64,
    pet_y: f64,
    pet_window_size: f64,
    coord_scale: f64,
) -> (f64, f64, PetMenuLayoutDto) {
    let init_scale = if coord_scale.is_finite() && coord_scale > 0.1 {
        coord_scale.clamp(0.5, 4.0)
    } else {
        1.0
    };
    let pet_size = pet_window_size.max(PET_WINDOW_SIZE);
    let init_pet_desk = pet_size * init_scale;
    let gap = PET_MENU_GAP;
    let pad = PET_MENU_PAD;

    if monitors.is_empty() {
        let menu_left = (pet_size + gap).round();
        let menu_top = pad;
        let menu_width = PET_MENU_WIDTH;
        let menu_max_height = PET_MENU_MAX_HEIGHT;
        let window_width = (menu_left + menu_width + pad).ceil();
        let window_height = (menu_top + menu_max_height + pad).max(pet_size).ceil();
        return (
            pet_x,
            pet_y,
            PetMenuLayoutDto {
                window_width,
                window_height,
                stage_offset_x: 0.0,
                stage_offset_y: 0.0,
                menu_left,
                menu_top,
                menu_width,
                menu_max_height,
                side: "right".to_string(),
            },
        );
    }

    let mon_idx = find_nearest_monitor_index(
        monitors,
        pet_x + init_pet_desk * 0.5,
        pet_y + init_pet_desk * 0.5,
    )
    .unwrap_or(0);
    let mon = &monitors[mon_idx];
    #[cfg(not(target_os = "macos"))]
    let scale = sanitize_scale(mon.scale_factor).clamp(0.5, 4.0);
    #[cfg(target_os = "macos")]
    let scale = init_scale;
    let pet_desk = pet_size * scale;
    let mon_left = mon.work_x;
    let mon_top = mon.work_y;
    let mon_right = mon.work_x + mon.work_width;
    let mon_bottom = mon.work_y + mon.work_height;

    let pet_left = pet_x;
    let pet_right = pet_x + pet_desk;
    let pet_top = pet_y;

    let space_right = mon_right - pet_right;
    let space_left = pet_left - mon_left;
    let need_side = (gap + PET_MENU_WIDTH + pad) * scale;

    let place_right = if space_right >= need_side {
        true
    } else if space_left >= need_side {
        false
    } else {
        space_right >= space_left
    };

    let avail_side_logical = if place_right {
        space_right / scale - gap - pad
    } else {
        space_left / scale - gap - pad
    };
    let menu_width = if avail_side_logical >= PET_MENU_WIDTH {
        PET_MENU_WIDTH
    } else {
        avail_side_logical.clamp(184.0, PET_MENU_WIDTH).floor()
    };

    let (stage_offset_x, menu_left, window_width, win_x, side) = if place_right {
        let m_left = (pet_size + gap).round();
        let w_width = (m_left + menu_width + pad).ceil();
        (0.0, m_left, w_width, pet_left, "right")
    } else {
        let m_left = pad;
        let s_off_x = (pad + menu_width + gap).ceil();
        let w_width = (s_off_x + pet_size).ceil();
        (s_off_x, m_left, w_width, pet_left - s_off_x * scale, "left")
    };

    let menu_max_height = ((mon_bottom - mon_top) / scale - 24.0)
        .clamp(240.0, PET_MENU_MAX_HEIGHT)
        .floor();
    let menu_h_desk = menu_max_height * scale;
    let min_menu_y = mon_top + 12.0 * scale;
    let max_menu_y = (mon_bottom - 12.0 * scale - menu_h_desk).max(min_menu_y);
    let ideal_menu_y = (pet_top + pet_desk * 0.5 - menu_h_desk * 0.5).clamp(min_menu_y, max_menu_y);

    let delta_y = ((ideal_menu_y - pet_top) / scale).round();
    let rel_top = 0.0_f64.min(delta_y - pad);
    let rel_bottom = pet_size.max(delta_y + menu_max_height + pad);
    let stage_offset_y = (-rel_top).round();
    let menu_top = (delta_y + stage_offset_y).round();
    let window_height = (rel_bottom - rel_top).ceil();
    let win_y = pet_top - stage_offset_y * scale;

    (
        win_x,
        win_y,
        PetMenuLayoutDto {
            window_width,
            window_height,
            stage_offset_x,
            stage_offset_y,
            menu_left,
            menu_top,
            menu_width,
            menu_max_height,
            side: side.to_string(),
        },
    )
}

fn close_menu_window_if_open(app: &AppHandle, monitors: &[MonitorRect]) {
    let restore = engine()
        .inner
        .lock()
        .ok()
        .and_then(|mut rt| {
            if !rt.menu_open {
                return None;
            }
            rt.menu_open = false;
            Some((
                rt.body.x,
                rt.body.y,
                rt.body.window_size,
                rt.body.current_scale,
            ))
        });
    if let Some((x, y, win_size, cur_scale)) = restore {
        reset_bubble_wings();
        if let Some(win) = app.get_webview_window(DESKTOP_PET_LABEL) {
            let _ = pet_input::set_menu_open(&win, false);
            move_pet_window(&win, monitors, x, y, win_size, cur_scale);
        }
    }
}

pub fn get_pet_affection(app: &AppHandle) -> i64 {
    pet_rpg::get_bond_mirrored_affection(app)
}

pub fn bump_pet_affection(app: &AppHandle, delta: i64) -> Result<i64, String> {
    let clamped_delta = delta.clamp(-20, 20);
    let next_score = pet_rpg::adjust_bond_in_memory(app, clamped_delta);
    if let Ok(mut rt) = engine().inner.lock() {
        rt.body.affection = next_score;
    }
    Ok(next_score)
}

fn sanitize_pet_log_reason(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|ch| if ch.is_control() { ' ' } else { ch })
        .collect();
    let compact = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut chars = compact.chars();
    let truncated: String = chars.by_ref().take(160).collect();
    if chars.next().is_some() {
        format!("{truncated}...")
    } else {
        truncated
    }
}

fn is_pet_dragging_now() -> bool {
    engine()
        .inner
        .lock()
        .map(|rt| rt.dragging)
        .unwrap_or(false)
}

fn apply_desktop_pet_click_through(
    win: &WebviewWindow,
    enabled: bool,
    force: bool,
) -> Result<(), String> {
    if !force && PET_CLICK_THROUGH_CACHE.load(Ordering::Relaxed) == enabled {
        return Ok(());
    }
    if enabled {
        pet_input::suspend_for_ghost(win);
        let _ = pet_input::set_menu_open(win, false);
    }
    platform::set_desktop_pet_click_through(win, enabled)?;
    PET_CLICK_THROUGH_CACHE.store(enabled, Ordering::Relaxed);
    if !enabled && !is_pet_dragging_now() {
        pet_input::resume_from_ghost(win);
    }
    Ok(())
}

/// Apply 4-state focus mode (`normal | ghost | hidden | muted`) to the running desktop pet window
/// without re-writing settings (called by `pet_set_focus_mode`, `sync_pet_settings`, and startup).
/// Returns `Ok(true)` when a desktop-pet window was updated, `Ok(false)` when no window exists.
fn apply_focus_mode_window(app: &AppHandle, mode: PetFocusMode) -> Result<bool, String> {
    let Some(win) = app.get_webview_window(DESKTOP_PET_LABEL) else {
        return Ok(false);
    };
    let was_visible = win.is_visible().unwrap_or(false);
    match mode {
        PetFocusMode::Hidden => {
            pet_toy_window::sync_native_toy(app, None);
            let monitors = collect_desktop_monitors(app);
            close_menu_window_if_open(app, &monitors);
            reset_bubble_wings();
            let _ = pet_input::set_menu_open(&win, false);
            pet_input::set_cursor_proximity_enabled(&win, false);
            if let Err(err) = apply_desktop_pet_click_through(&win, false, false) {
                crate::diagnostics::record_log(
                    "WARN",
                    "desktop-pet",
                    format!(
                        "failed to clear click-through before hide: {}",
                        sanitize_pet_log_reason(&err)
                    ),
                );
            }
            platform::hide_desktop_pet_window(&win)?;
        }
        PetFocusMode::Ghost => {
            let monitors = collect_desktop_monitors(app);
            close_menu_window_if_open(app, &monitors);
            reset_bubble_wings();
            pet_input::set_cursor_proximity_enabled(&win, false);
            apply_desktop_pet_click_through(&win, true, !was_visible)?;
            if !was_visible {
                if let Err(err) = platform::show_desktop_pet_window(&win) {
                    let _ = apply_desktop_pet_click_through(&win, false, true);
                    return Err(err);
                }
            }
        }
        PetFocusMode::Normal | PetFocusMode::Muted => {
            apply_desktop_pet_click_through(&win, false, !was_visible)?;
            if !was_visible {
                platform::show_desktop_pet_window(&win)?;
            }
            if !is_pet_dragging_now() {
                pet_input::resume_from_ghost(&win);
            }
        }
    }
    Ok(true)
}

impl PetRuntime {
    /// Unified runtime state cleanup & recovery for 4-state focus mode transitions across
    /// settings, double-click, tray, and context-menu paths.
    fn apply_focus_mode_transition(&mut self, next_mode: PetFocusMode, now: Instant) -> bool {
        let prev = self.focus_mode;
        let changed = prev != next_mode;
        self.focus_mode = next_mode;
        self.body.focus_mode = next_mode.as_str().to_string();

        if next_mode != PetFocusMode::Normal {
            self.clear_active_micro_event();
        }

        if matches!(next_mode, PetFocusMode::Ghost | PetFocusMode::Hidden) {
            let was_dragging = self.dragging || self.body.surface == PetSurface::Drag;
            let was_taxi = matches!(self.activity, PetActivity::TaxiCommute { .. });
            let was_toy_or_skit = matches!(
                self.activity,
                PetActivity::PlayingToy | PetActivity::PerformingSkit
            );
            self.dragging = false;
            self.drag_started_at = None;
            self.drag_prev_cursor = None;
            self.drag_prev_vx = 0.0;
            self.drag_samples.clear();
            self.body.drag_tilt_deg = 0.0;
            self.body.drag_tilt_vel = 0.0;
            self.body.chasing_cursor = false;
            self.body.ball_active = false;
            self.clear_toy_and_skit();

            if next_mode == PetFocusMode::Hidden {
                self.activity = PetActivity::Idle;
                self.pending_reminder = None;
                self.body.bubble_text = None;
                self.body.bubble_kind = "chat".to_string();
                self.bubble_clear_at = None;
                self.body.anchored_window = None;
                self.body.screen_edge_climb = None;
                self.body.mantle = None;
                self.body.vx = 0.0;
                self.body.vy = 0.0;
                if was_dragging
                    || matches!(
                        self.body.surface,
                        PetSurface::Air | PetSurface::ClimbLeft | PetSurface::ClimbRight
                    )
                {
                    self.body.surface = PetSurface::Air;
                } else if was_toy_or_skit {
                    self.settle_to_rest(now, current_local_hour(), RestSettleKind::Preserve);
                }
                self.sedentary_tracker.note_resting(now);
            } else if was_dragging {
                self.body.surface = PetSurface::Air;
                self.body.vx = 0.0;
                self.body.vy = 20.0;
                self.body.anchored_window = None;
                self.body.screen_edge_climb = None;
                self.body.mantle = None;
                self.body.pose = "fall".to_string();
                self.body.anim = "fall".to_string();
                self.activity = PetActivity::Airborne {
                    allow_wall_catch: false,
                };
            } else if was_taxi {
                self.body.bubble_text = None;
                self.body.bubble_kind = "chat".to_string();
                self.bubble_clear_at = None;
                self.big_action_until = None;
                self.activity = PetActivity::Idle;
                self.settle_to_rest(now, current_local_hour(), RestSettleKind::Preserve);
            } else if matches!(
                self.activity,
                PetActivity::Chasing { .. }
                    | PetActivity::PlayingBall { .. }
                    | PetActivity::ApproachCursor { .. }
                    | PetActivity::AlertThen {
                        next: AlertNext::ChaseCursor | AlertNext::PounceNearCursor { .. },
                        ..
                    }
            ) {
                self.activity = PetActivity::Idle;
                self.settle_to_rest(now, current_local_hour(), RestSettleKind::Preserve);
            } else if was_toy_or_skit && self.activity == PetActivity::Idle {
                self.settle_to_rest(now, current_local_hour(), RestSettleKind::Preserve);
            }
        } else if next_mode == PetFocusMode::Muted {
            self.body.bubble_text = None;
            self.body.bubble_kind = "chat".to_string();
            self.bubble_clear_at = None;
        }

        if prev == PetFocusMode::Hidden && next_mode != PetFocusMode::Hidden {
            self.record_user_activity(now);
            self.sedentary_tracker.note_active(now);
            self.next_mouse_sample_at = now + Duration::from_secs(2);
            self.mouse_sample_interval_secs = 2;
            if matches!(
                self.body.surface,
                PetSurface::Air | PetSurface::ClimbLeft | PetSurface::ClimbRight
            ) || matches!(self.body.pose.as_str(), "dangle" | "fall" | "climb")
            {
                self.body.surface = PetSurface::Air;
                self.body.anchored_window = None;
                self.body.screen_edge_climb = None;
                self.body.mantle = None;
                self.body.vx = 0.0;
                self.body.vy = 20.0;
                self.body.pose = "fall".to_string();
                self.body.anim = "fall".to_string();
                self.activity = PetActivity::Airborne {
                    allow_wall_catch: false,
                };
            }
        }
        // Only clear `off_work_away` when focus mode actually transitions (or Hidden supersedes it);
        // same-focus settings sync (e.g. resizing pet / changing skin while off-work) must preserve it.
        if self.off_work_away && (changed || next_mode == PetFocusMode::Hidden) {
            self.off_work_away = false;
            if next_mode != PetFocusMode::Hidden {
                self.record_user_activity(now);
            }
        }

        changed
    }

    /// Clamp the desktop pet's coordinates back inside the nearest monitor work area
    /// (or active BottomStrip bounds when BottomStrip mode is enabled).
    fn clamp_body_inside_work_area(&mut self, monitors: &[MonitorRect]) -> bool {
        let Some(idx) =
            find_nearest_monitor_index(monitors, self.body.center_x(), self.body.center_y())
        else {
            return false;
        };
        let mon = &monitors[idx];
        let scale = mon.scale_factor.clamp(0.5, 4.0);
        let pet_sz = self.body.window_size.max(PET_WINDOW_SIZE) * scale;
        let floor_y = (mon.work_y + mon.work_height - pet_sz).max(mon.work_y);
        let (min_x, max_x) = if self.zone_mode == PetDesktopZoneMode::BottomStrip {
            compute_bottom_strip_x_bounds(mon, pet_sz, self.strip_width_pct, self.strip_align)
        } else {
            (mon.work_x, (mon.work_x + mon.work_width - pet_sz).max(mon.work_x))
        };
        let next_x = self.body.x.clamp(min_x, max_x);
        let next_y = if self.zone_mode == PetDesktopZoneMode::BottomStrip
            || self.body.surface == PetSurface::Floor
        {
            floor_y
        } else {
            self.body.y.clamp(mon.work_y, floor_y)
        };
        let moved = (next_x - self.body.x).abs() > 0.5
            || (next_y - self.body.y).abs() > 0.5
            || (scale - self.body.current_scale).abs() > 0.01;
        self.body.x = next_x;
        self.body.y = next_y;
        self.body.current_scale = scale;
        if self.zone_mode == PetDesktopZoneMode::BottomStrip {
            self.body.surface = PetSurface::Floor;
        }
        moved
    }

    /// Recover a pet that was parked off-work back into a clean, visible, on-screen idle state.
    /// Always returns the target window placement so callers move the native window before showing it.
    fn recover_from_off_work_to_visible(
        &mut self,
        now: Instant,
        monitors: &[MonitorRect],
    ) -> Option<(f64, f64, f64, f64)> {
        self.off_work_away = false;
        self.activity = PetActivity::Idle;
        self.body.vx = 0.0;
        self.body.vy = 0.0;
        self.body.skit_prop = None;
        self.body.scene_badge = None;
        self.scene_badge_clear_at = None;
        self.big_action_until = None;
        self.body.sleeping = false;
        self.deep_sleep_active = false;
        self.clamp_body_inside_work_area(monitors);
        self.record_user_activity(now);
        self.settle_to_rest(now, current_local_hour(), RestSettleKind::Natural);
        let delay = self.next_autonomy_delay();
        self.next_autonomy_at = now + delay;
        Some((
            self.body.x,
            self.body.y,
            self.body.window_size,
            self.body.current_scale,
        ))
    }

    fn is_taxi_commuting(&self) -> bool {
        matches!(self.activity, PetActivity::TaxiCommute { .. })
    }

    fn can_start_off_work(&self) -> bool {
        self.active
            && self.focus_mode != PetFocusMode::Hidden
            && !self.off_work_away
            && !self.is_taxi_commuting()
    }

    fn can_start_work_return(&self) -> bool {
        self.active
            && self.focus_mode != PetFocusMode::Hidden
            && self.off_work_away
            && !self.is_taxi_commuting()
    }

    fn resolve_tray_off_work_action(&self) -> Option<&'static str> {
        if !self.active || self.focus_mode == PetFocusMode::Hidden || self.is_taxi_commuting() {
            return None;
        }
        Some(if self.off_work_away {
            "work-start"
        } else {
            "off-work"
        })
    }

    fn off_work_away_wait_timeout(
        &self,
        now_wall_ms: i64,
        next_hook_change_ms: Option<i64>,
    ) -> Option<Duration> {
        let mut away_wait: Option<Duration> = None;
        if self.body.pomodoro_active && self.body.pomodoro_ends_at_ms > 0 {
            let rem_ms = self
                .body
                .pomodoro_ends_at_ms
                .saturating_sub(now_wall_ms)
                .max(1) as u64;
            let d = Duration::from_millis(rem_ms);
            away_wait = Some(away_wait.map_or(d, |cur| cur.min(d)));
        }
        if self.body.expedition_active && self.expedition_ends_at_ms > 0 {
            let rem_ms = self
                .expedition_ends_at_ms
                .saturating_sub(now_wall_ms)
                .max(1) as u64;
            let d = Duration::from_millis(rem_ms);
            away_wait = Some(away_wait.map_or(d, |cur| cur.min(d)));
        }
        if let Some(hook_change_ms) = next_hook_change_ms {
            let rem_ms = hook_change_ms.saturating_sub(now_wall_ms).max(1) as u64;
            let d = Duration::from_millis(rem_ms);
            away_wait = Some(away_wait.map_or(d, |cur| cur.min(d)));
        }
        away_wait
    }
}

fn build_off_work_bubble(
    dt: pet_memory::LocalDateTime,
    completed_today: u32,
    undone_count: i64,
    bonus_coins: i64,
) -> String {
    let weekday = (dt.date.to_epoch_days() + 3).rem_euclid(7) + 1;
    let base = if weekday == 5 && dt.hour >= 16 {
        "周五下班！！这两天别碰电脑啦，叫车走起～ 🎉".to_string()
    } else if dt.hour >= 21 || dt.hour < 5 {
        format!(
            "都 {:02}:{:02} 了终于收工！今天超拼，打车回家休息 🌙",
            dt.hour, dt.minute
        )
    } else if dt.hour < 17 {
        format!(
            "才 {:02}:{:02} 就想溜？嘘，我帮你叫车望风 🤫",
            dt.hour, dt.minute
        )
    } else if undone_count <= 0 && completed_today > 0 {
        format!("今日 {completed_today} 件待办全清零！满分收工，叫车回家 ✨")
    } else if completed_today > 0 {
        format!("叮！下班打卡！今天干掉 {completed_today} 件事，剩下的明天再说 🎉")
    } else {
        "叮！准点下班打卡！工作先放一边，叫车撤啦～ 🚕".to_string()
    };

    if bonus_coins > 0 {
        format!("{base}（全勤+{bonus_coins}🐟）")
    } else {
        base
    }
}

impl PetRuntime {
    fn start_taxi_off_work(
        &mut self,
        now: Instant,
        monitors: &[MonitorRect],
        bubble: String,
    ) -> Option<(f64, f64, f64, f64)> {
        self.clear_meal_bowl();
        self.clear_toy_and_skit();
        self.forgive_and_calm(now);
        self.off_work_away = false;
        self.body.chasing_cursor = false;
        self.body.ball_active = false;
        self.body.screen_edge_climb = None;
        self.body.mantle = None;
        self.body.anchored_window = None;
        self.body.vx = 0.0;
        self.body.vy = 0.0;
        self.body.sleeping = false;
        self.deep_sleep_active = false;

        let mut snap_move: Option<(f64, f64, f64, f64)> = None;
        let (drive_dir, target_x) = if let Some(idx) =
            find_nearest_monitor_index(monitors, self.body.center_x(), self.body.center_y())
        {
            let mon = &monitors[idx];
            let scale = mon.scale_factor.clamp(0.5, 4.0);
            let pet_sz = self.body.window_size.max(PET_WINDOW_SIZE) * scale;
            let floor_y = (mon.work_y + mon.work_height - pet_sz).max(mon.work_y);
            let clamped_x = self
                .body
                .x
                .clamp(mon.work_x, (mon.work_x + mon.work_width - pet_sz).max(mon.work_x));
            if self.body.surface != PetSurface::Floor
                || (self.body.y - floor_y).abs() > 2.0
                || (self.body.x - clamped_x).abs() > 2.0
            {
                self.body.x = clamped_x;
                self.body.y = floor_y;
                self.body.current_scale = scale;
                self.body.surface = PetSurface::Floor;
                snap_move = Some((self.body.x, self.body.y, self.body.window_size, scale));
            }
            let left_outer = is_outer_edge(monitors, idx, DockSide::Left);
            let right_outer = is_outer_edge(monitors, idx, DockSide::Right);
            match (left_outer, right_outer) {
                (true, false) => (-1.0, (mon.work_x - pet_sz * 0.25).min(self.body.x)),
                (false, true) => (
                    1.0,
                    (mon.work_x + mon.work_width - pet_sz * 0.75).max(self.body.x),
                ),
                (true, true) => {
                    let mon_mid_x = mon.work_x + mon.work_width * 0.5;
                    if self.body.center_x() < mon_mid_x {
                        (-1.0, (mon.work_x - pet_sz * 0.25).min(self.body.x))
                    } else {
                        (
                            1.0,
                            (mon.work_x + mon.work_width - pet_sz * 0.75).max(self.body.x),
                        )
                    }
                }
                (false, false) => {
                    // Middle monitor in a 3+ horizontal row: drive to the closest true outer edge
                    let mut left_idx = idx;
                    let mut visited_l = vec![false; monitors.len()];
                    visited_l[idx] = true;
                    while let Some(n) = find_horizontal_neighbor(monitors, left_idx, DockSide::Left)
                    {
                        if visited_l[n] {
                            break;
                        }
                        visited_l[n] = true;
                        left_idx = n;
                    }
                    let mut right_idx = idx;
                    let mut visited_r = vec![false; monitors.len()];
                    visited_r[idx] = true;
                    while let Some(n) =
                        find_horizontal_neighbor(monitors, right_idx, DockSide::Right)
                    {
                        if visited_r[n] {
                            break;
                        }
                        visited_r[n] = true;
                        right_idx = n;
                    }
                    let l_mon = &monitors[left_idx];
                    let r_mon = &monitors[right_idx];
                    let dist_l = (self.body.center_x() - l_mon.work_x).abs();
                    let dist_r = (r_mon.work_x + r_mon.work_width - self.body.center_x()).abs();
                    if dist_l <= dist_r {
                        let ls = l_mon.scale_factor.clamp(0.5, 4.0);
                        let l_pet_sz = self.body.window_size.max(PET_WINDOW_SIZE) * ls;
                        (-1.0, (l_mon.work_x - l_pet_sz * 0.25).min(self.body.x))
                    } else {
                        let rs = r_mon.scale_factor.clamp(0.5, 4.0);
                        let r_pet_sz = self.body.window_size.max(PET_WINDOW_SIZE) * rs;
                        (
                            1.0,
                            (r_mon.work_x + r_mon.work_width - r_pet_sz * 0.75).max(self.body.x),
                        )
                    }
                }
            }
        } else {
            self.body.surface = PetSurface::Floor;
            (1.0, self.body.x + 260.0)
        };

        self.off_work_exit_dir = drive_dir;
        self.body.facing = if drive_dir < 0.0 {
            PetFacing::Left
        } else {
            PetFacing::Right
        };
        self.body.mood = "excited".to_string();
        self.body.pose = "happy".to_string();
        self.body.anim = "stretch".to_string();
        self.body.scene_badge = Some("confetti".to_string());
        self.scene_badge_clear_at = Some(now + Duration::from_millis(1650));
        self.body.skit_prop = None;
        self.body.bubble_kind = "chat".to_string();
        self.body.bubble_text = Some(bubble);
        self.bubble_clear_at = Some(now + Duration::from_millis(6200));
        self.pose_reset_at = None;
        self.big_action_until = Some(now + Duration::from_millis(6000));
        self.activity = PetActivity::TaxiCommute {
            stage: TaxiStage::Celebrate,
            stage_ends_at: now + Duration::from_millis(1650),
            drive_dir,
            target_x,
            speed: 0.0,
            phase_accum: 0.0,
            phase_b: false,
        };
        snap_move
    }

    fn start_taxi_work_return(
        &mut self,
        now: Instant,
        monitors: &[MonitorRect],
    ) -> Option<(f64, f64, f64, f64)> {
        self.clear_meal_bowl();
        self.clear_toy_and_skit();
        self.forgive_and_calm(now);
        self.off_work_away = false;
        self.body.chasing_cursor = false;
        self.body.ball_active = false;
        self.body.screen_edge_climb = None;
        self.body.mantle = None;
        self.body.anchored_window = None;
        self.body.vx = 0.0;
        self.body.vy = 0.0;
        self.body.sleeping = false;
        self.deep_sleep_active = false;

        let mut enter_from_left = self.off_work_exit_dir < 0.0;

        let (start_x, start_y, scale, target_x, drive_dir) = if let Some(mut idx) =
            find_nearest_monitor_index(monitors, self.body.center_x(), self.body.center_y())
                .or_else(|| if monitors.is_empty() { None } else { Some(0) })
        {
            let enter_side = if enter_from_left {
                DockSide::Left
            } else {
                DockSide::Right
            };
            if !is_outer_edge(monitors, idx, enter_side) {
                let mut cur = idx;
                let mut visited = vec![false; monitors.len()];
                visited[cur] = true;
                while let Some(n) = find_horizontal_neighbor(monitors, cur, enter_side) {
                    if visited[n] {
                        break;
                    }
                    visited[n] = true;
                    cur = n;
                }
                if is_outer_edge(monitors, cur, enter_side) {
                    idx = cur;
                } else if is_outer_edge(monitors, idx, enter_side.opposite()) {
                    enter_from_left = !enter_from_left;
                }
            }
            let mon = &monitors[idx];
            let s = mon.scale_factor.clamp(0.5, 4.0);
            let pet_sz = self.body.window_size.max(PET_WINDOW_SIZE) * s;
            let floor_y = (mon.work_y + mon.work_height - pet_sz).max(mon.work_y);
            let inset = (mon.work_width * 0.18).clamp(110.0 * s, 260.0 * s);
            let dir = if enter_from_left { 1.0 } else { -1.0 };
            if enter_from_left {
                let sx = mon.work_x;
                let tx = (mon.work_x + inset).min((mon.work_x + mon.work_width - pet_sz).max(sx));
                (sx, floor_y, s, tx, dir)
            } else {
                let sx = (mon.work_x + mon.work_width - pet_sz).max(mon.work_x);
                let tx = (sx - inset).max(mon.work_x);
                (sx, floor_y, s, tx, dir)
            }
        } else {
            let s = self.body.current_scale.clamp(0.5, 4.0);
            let dir = if enter_from_left { 1.0 } else { -1.0 };
            (
                self.body.x,
                self.body.y,
                s,
                self.body.x + dir * 160.0 * s,
                dir,
            )
        };

        self.body.x = start_x;
        self.body.y = start_y;
        self.body.current_scale = scale;
        self.body.surface = PetSurface::Floor;
        self.body.facing = if drive_dir < 0.0 {
            PetFacing::Left
        } else {
            PetFacing::Right
        };
        self.body.mood = "excited".to_string();
        self.body.pose = "happy".to_string();
        self.body.anim = "none".to_string();
        self.body.skit_prop = Some("taxi-ride-a".to_string());
        self.body.scene_badge = None;
        self.scene_badge_clear_at = None;
        self.body.bubble_kind = "chat".to_string();
        self.body.bubble_text = Some("滴滴～ 打车回来上班啦，今天也要加油！🚕".to_string());
        self.bubble_clear_at = Some(now + Duration::from_millis(3600));
        self.pose_reset_at = None;
        self.big_action_until = Some(now + Duration::from_millis(3800));
        self.activity = PetActivity::TaxiCommute {
            stage: TaxiStage::DriveReturn,
            stage_ends_at: now + Duration::from_millis(2600),
            drive_dir,
            target_x,
            speed: 320.0 * scale,
            phase_accum: 0.0,
            phase_b: false,
        };
        Some((start_x, start_y, self.body.window_size, scale))
    }

    /// Step the off-work / return-to-work taxi sequence.
    /// Returns `(window_moved, should_hide_off_work)`.
    fn step_taxi_commute(&mut self, now: Instant, dt: f64) -> (bool, bool) {
        let PetActivity::TaxiCommute {
            mut stage,
            mut stage_ends_at,
            drive_dir,
            target_x,
            mut speed,
            mut phase_accum,
            mut phase_b,
        } = self.activity
        else {
            return (false, false);
        };

        let scale = self.body.current_scale.clamp(0.5, 4.0);
        let mut moved = false;

        match stage {
            TaxiStage::Celebrate => {
                if now >= stage_ends_at {
                    stage = TaxiStage::HailTaxi;
                    stage_ends_at = now + Duration::from_millis(1150);
                    self.body.pose = "happy".to_string();
                    self.body.anim = "wave".to_string();
                    self.body.skit_prop = Some("taxi-hail".to_string());
                    self.body.scene_badge = Some("music".to_string());
                    self.scene_badge_clear_at = Some(stage_ends_at);
                    self.body.bubble_kind = "chat".to_string();
                    self.body.bubble_text = Some("滴滴！师傅这边，打车回家啦～ 🚕".to_string());
                    self.bubble_clear_at = Some(now + Duration::from_millis(3600));
                }
            }
            TaxiStage::HailTaxi => {
                if now >= stage_ends_at {
                    stage = TaxiStage::BoardTaxi;
                    stage_ends_at = now + Duration::from_millis(750);
                    self.body.pose = "happy".to_string();
                    self.body.anim = "hop".to_string();
                    self.body.skit_prop = Some("taxi-board".to_string());
                    self.body.scene_badge = None;
                    self.scene_badge_clear_at = None;
                    self.body.bubble_kind = "chat".to_string();
                    self.body.bubble_text = Some("上车系好安全带，师傅开车！".to_string());
                    self.bubble_clear_at = Some(now + Duration::from_millis(3200));
                }
            }
            TaxiStage::BoardTaxi => {
                if now >= stage_ends_at {
                    stage = TaxiStage::DriveAway;
                    let drive_dist = (target_x - self.body.x).abs();
                    let drive_secs = (drive_dist / (320.0 * scale) + 1.5).clamp(3.8, 9.0);
                    stage_ends_at = now + Duration::from_millis((drive_secs * 1000.0) as u64);
                    speed = 115.0 * scale;
                    phase_accum = 0.0;
                    phase_b = false;
                    self.body.pose = "happy".to_string();
                    self.body.anim = "none".to_string();
                    self.body.skit_prop = Some("taxi-ride-a".to_string());
                    self.body.bubble_kind = "chat".to_string();
                    self.body.bubble_text = Some("先溜啦，明天见！拜拜～ 💨".to_string());
                    self.bubble_clear_at = Some(stage_ends_at);
                }
            }
            TaxiStage::DriveAway => {
                speed = (speed + 340.0 * scale * dt).min(460.0 * scale);
                self.body.x += drive_dir * speed * dt;
                self.body.vx = drive_dir * speed;
                moved = true;

                phase_accum += dt;
                if phase_accum >= 0.11 {
                    phase_accum -= 0.11;
                    phase_b = !phase_b;
                    self.body.skit_prop = Some(if phase_b {
                        "taxi-ride-b".to_string()
                    } else {
                        "taxi-ride-a".to_string()
                    });
                }

                let reached = (drive_dir < 0.0 && self.body.x <= target_x)
                    || (drive_dir > 0.0 && self.body.x >= target_x)
                    || now >= stage_ends_at;
                if reached {
                    self.body.x = target_x;
                    self.body.vx = 0.0;
                    self.body.vy = 0.0;
                    self.body.skit_prop = None;
                    self.body.scene_badge = None;
                    self.scene_badge_clear_at = None;
                    self.body.bubble_text = None;
                    self.bubble_clear_at = None;
                    self.big_action_until = None;
                    self.off_work_away = true;
                    self.activity = PetActivity::Idle;
                    self.sedentary_tracker.note_resting(now);
                    return (moved, true);
                }
            }
            TaxiStage::DriveReturn => {
                let remaining = (target_x - self.body.x).abs();
                let desired_speed = (remaining * 2.2).clamp(95.0 * scale, 340.0 * scale);
                speed = speed + (desired_speed - speed) * (dt * 6.0).min(1.0);
                let step_px = speed * dt;
                if remaining <= step_px + 2.0 * scale || now >= stage_ends_at {
                    self.body.x = target_x;
                    self.body.vx = 0.0;
                    moved = true;
                    stage = TaxiStage::ArriveStretch;
                    stage_ends_at = now + Duration::from_millis(1400);
                    self.body.skit_prop = None;
                    self.body.pose = "happy".to_string();
                    self.body.anim = "stretch".to_string();
                    self.body.scene_badge = Some("sparkle".to_string());
                    self.scene_badge_clear_at = Some(stage_ends_at);
                    self.body.bubble_kind = "chat".to_string();
                    self.body.bubble_text = Some("开工打卡！新的一天元气满满 ✨".to_string());
                    self.bubble_clear_at = Some(now + Duration::from_millis(3200));
                } else {
                    self.body.x += drive_dir * step_px;
                    self.body.vx = drive_dir * speed;
                    moved = true;
                    phase_accum += dt;
                    if phase_accum >= 0.11 {
                        phase_accum -= 0.11;
                        phase_b = !phase_b;
                        self.body.skit_prop = Some(if phase_b {
                            "taxi-ride-b".to_string()
                        } else {
                            "taxi-ride-a".to_string()
                        });
                    }
                }
            }
            TaxiStage::ArriveStretch => {
                if now >= stage_ends_at {
                    self.body.vx = 0.0;
                    self.body.vy = 0.0;
                    self.body.skit_prop = None;
                    self.body.scene_badge = None;
                    self.scene_badge_clear_at = None;
                    self.big_action_until = None;
                    self.activity = PetActivity::Idle;
                    self.settle_to_rest(now, current_local_hour(), RestSettleKind::Natural);
                    let delay = self.next_autonomy_delay();
                    self.next_autonomy_at = now + delay;
                    return (false, false);
                }
            }
        }

        self.activity = PetActivity::TaxiCommute {
            stage,
            stage_ends_at,
            drive_dir,
            target_x,
            speed,
            phase_accum,
            phase_b,
        };
        (moved, false)
    }
}

/// Returns whether the desktop pet runtime is currently parked off-work (`off_work_away`).
pub fn is_desktop_pet_off_work_away() -> bool {
    engine()
        .inner
        .lock()
        .map(|rt| rt.active && rt.off_work_away)
        .unwrap_or(false)
}

/// Set 4-state focus mode (`normal | ghost | hidden | muted`), apply OS window state with
/// failure rollback & sanitized diagnostics logging, persist into settings, update the
/// controller loop, and emit `zmemo://pet-focus-changed`.
pub fn pet_set_focus_mode(app: &AppHandle, mode: &str) -> Result<AppSettingsDto, String> {
    let normalized = mode.trim().to_lowercase();
    if !is_valid_pet_focus_mode(&normalized) {
        return Err(format!("invalid petFocusMode: {mode}"));
    }
    let parsed = PetFocusMode::parse(&normalized);

    let state = app
        .try_state::<AppState>()
        .ok_or_else(|| "application state not initialized".to_string())?;
    let prev_settings = state.repo.get_settings()?;
    let prev_mode = PetFocusMode::parse(&prev_settings.pet_focus_mode);
    let monitors = collect_desktop_monitors(app);

    // Clear `off_work_away` and clamp the parked off-edge coordinates back inside the monitor
    // BEFORE `apply_focus_mode_window` shows the window, so the pet never reappears half off-screen
    // or with deferred/frozen hit regions.
    let (was_off_work, prev_off_work_pos, off_work_move) = {
        let mut rt = engine()
            .inner
            .lock()
            .map_err(|e| format!("pet engine lock poisoned: {e}"))?;
        if rt.off_work_away {
            let saved = (rt.body.x, rt.body.y, rt.body.current_scale, rt.body.surface);
            let now = Instant::now();
            let mv = if parsed != PetFocusMode::Hidden {
                rt.recover_from_off_work_to_visible(now, &monitors)
            } else {
                rt.off_work_away = false;
                rt.clamp_body_inside_work_area(&monitors);
                None
            };
            (true, Some(saved), mv)
        } else {
            (false, None, None)
        }
    };

    if let (Some(win), Some((rx, ry, rsize, rscale))) =
        (app.get_webview_window(DESKTOP_PET_LABEL), off_work_move)
    {
        move_pet_window(&win, &monitors, rx, ry, rsize, rscale);
    }

    let window_present = match apply_focus_mode_window(app, parsed) {
        Ok(present) => present,
        Err(err) => {
            if was_off_work {
                if let Ok(mut rt) = engine().inner.lock() {
                    rt.off_work_away = true;
                    if let Some((ox, oy, oscale, osurface)) = prev_off_work_pos {
                        rt.body.x = ox;
                        rt.body.y = oy;
                        rt.body.current_scale = oscale;
                        rt.body.surface = osurface;
                    }
                }
                if let Some(win) = app.get_webview_window(DESKTOP_PET_LABEL) {
                    let _ = platform::hide_desktop_pet_window(&win);
                }
            } else {
                let _ = apply_focus_mode_window(app, prev_mode);
            }
            crate::platform::tray::refresh_tray_focus_mode(prev_mode.as_str());
            crate::diagnostics::record_log(
                "WARN",
                "desktop-pet",
                format!(
                    "focus mode switch failed: {} -> {} ({})",
                    prev_mode.as_str(),
                    normalized,
                    sanitize_pet_log_reason(&err)
                ),
            );
            return Err(format!("切换防打扰状态失败：{err}"));
        }
    };

    let updated = match state.repo.update_settings(UpdateSettingsInput {
        pet_focus_mode: Some(normalized.clone()),
        ..Default::default()
    }) {
        Ok(u) => u,
        Err(err) => {
            if was_off_work {
                if let Ok(mut rt) = engine().inner.lock() {
                    rt.off_work_away = true;
                    if let Some((ox, oy, oscale, osurface)) = prev_off_work_pos {
                        rt.body.x = ox;
                        rt.body.y = oy;
                        rt.body.current_scale = oscale;
                        rt.body.surface = osurface;
                    }
                }
                if let Some(win) = app.get_webview_window(DESKTOP_PET_LABEL) {
                    let _ = platform::hide_desktop_pet_window(&win);
                }
            } else {
                let _ = apply_focus_mode_window(app, prev_mode);
            }
            crate::platform::tray::refresh_tray_focus_mode(prev_mode.as_str());
            crate::diagnostics::record_log(
                "WARN",
                "desktop-pet",
                format!(
                    "focus mode persist failed: {} -> {} ({})",
                    prev_mode.as_str(),
                    normalized,
                    sanitize_pet_log_reason(&err)
                ),
            );
            return Err(err);
        }
    };

    let (maybe_dto, aborted_drag) = {
        let mut rt = engine()
            .inner
            .lock()
            .map_err(|e| format!("pet engine lock poisoned: {e}"))?;
        let now = Instant::now();
        let aborted = rt.dragging && matches!(parsed, PetFocusMode::Ghost | PetFocusMode::Hidden);
        rt.apply_focus_mode_transition(parsed, now);
        if rt.off_work_away {
            rt.off_work_away = false;
            if parsed != PetFocusMode::Hidden {
                rt.record_user_activity(now);
            }
        }
        let dto = if rt.active { Some(rt.dto()) } else { None };
        (dto, aborted)
    };
    if aborted_drag {
        if let Some(win) = app.get_webview_window(DESKTOP_PET_LABEL) {
            pet_input::resume_after_drag(&win);
        }
    }

    crate::diagnostics::record_log(
        "INFO",
        "desktop-pet",
        format!(
            "focus mode switched: {} -> {} (window_present={}, click_through={}, cleared_off_work={})",
            prev_mode.as_str(),
            normalized,
            window_present,
            parsed == PetFocusMode::Ghost,
            was_off_work
        ),
    );

    crate::platform::tray::refresh_tray_focus_mode(&normalized);
    crate::platform::tray::refresh_tray_click_through_state(app);
    if was_off_work || parsed != PetFocusMode::Hidden {
        crate::platform::tray::refresh_tray_off_work_state(false);
    }
    engine().wake.notify_all();
    let _ = app.emit(EVENT_SETTINGS_CHANGED, &updated);
    if let Some(dto) = maybe_dto {
        emit_state(app, &dto);
    }
    let _ = app.emit(
        EVENT_PET_FOCUS_CHANGED,
        PetFocusChangedPayload {
            focus_mode: normalized,
        },
    );
    Ok(updated)
}

pub fn sync_rpg_snapshot_to_pet(
    app: &AppHandle,
    snap: &PetRpgPetSnapshot,
    pomodoro_completed: Option<&PomodoroCompletedInfo>,
) {
    let maybe_dto = {
        let mut rt = match engine().inner.lock() {
            Ok(g) => g,
            Err(_) => return,
        };
        let mut changed = rt.apply_rpg_snapshot(snap);
        if let Some(info) = pomodoro_completed {
            if rt.active && rt.focus_mode != PetFocusMode::Hidden {
                let now = Instant::now();
                rt.record_user_activity(now);
                rt.body.mood = "happy".to_string();
                rt.body.pose = "happy".to_string();
                rt.body.anim = "hop".to_string();
                rt.body.bubble_kind = "care".to_string();
                let line = if let Some(ref title) = info.note_title {
                    format!(
                        "番茄完成！+{} 小鱼干 ✨ 要一键完成「{}」吗？",
                        info.coins_added, title
                    )
                } else {
                    format!(
                        "专注 {} 分钟完成！+{} 小鱼干 +{} 经验 ✨",
                        info.duration_minutes, info.coins_added, info.xp_added
                    )
                };
                rt.body.bubble_text = Some(line);
                rt.bubble_clear_at = Some(now + Duration::from_secs(7));
                rt.pose_reset_at = Some(now + Duration::from_millis(2400));
                rt.pending_reset_kind = RestSettleKind::Natural;
                changed = true;
            }
        }
        if rt.active && changed {
            Some(rt.dto())
        } else {
            None
        }
    };
    engine().wake.notify_all();
    if let Some(dto) = maybe_dto {
        emit_state(app, &dto);
    }
}

/// Consume any active waiting 3-meal routine bowl on the desktop pet when fed through the unified
/// RPG feed flow (`pet_feed_item`), keeping lock ordering safe by running `pet_memory` outside the
/// pet engine mutex.
fn consume_waiting_meal_for_unified_feed(
    app: &AppHandle,
) -> Option<pet_memory::PetMealFeedResultDto> {
    let waiting_info = {
        let rt = engine().inner.lock().ok()?;
        if rt.active && rt.is_meal_waiting() && rt.routine_enabled {
            Some((
                rt.concrete_species().to_string(),
                rt.active_meal_slot.map(|s| s.as_str().to_string()),
            ))
        } else {
            None
        }
    };
    let (sp, slot_str) = waiting_info?;
    pet_memory::consume_meal_feed(app, &sp, slot_str.as_deref()).ok()
}

pub fn notify_pet_fed_item(app: &AppHandle, item_name: &str) {
    let consumed_meal = consume_waiting_meal_for_unified_feed(app);
    let maybe_dto = {
        let mut rt = match engine().inner.lock() {
            Ok(g) => g,
            Err(_) => return,
        };
        let was_waiting = rt.is_meal_waiting() && rt.routine_enabled;
        if !rt.active || rt.focus_mode == PetFocusMode::Hidden {
            if was_waiting {
                rt.clear_meal_bowl();
            }
            None
        } else {
            let now = Instant::now();
            rt.record_user_activity(now);
            if was_waiting {
                rt.interrupt_for_user_interaction(now);
                rt.last_explicit_interaction_at = Some(now);
            }
            let feed_anim = consumed_meal
                .as_ref()
                .map(|m| m.anim.clone())
                .unwrap_or_else(|| {
                    if rt.concrete_species() == "pixel" {
                        "pixel-charge".to_string()
                    } else {
                        "eat".to_string()
                    }
                });
            let dur_ms = anim_visual_duration_ms(&feed_anim, rt.is_xiaoman()).max(2400);
            let until = now + Duration::from_millis(dur_ms);
            rt.body.mood = "happy".to_string();
            rt.body.pose = "happy".to_string();
            rt.body.anim = feed_anim;
            rt.body.bubble_kind = "chat".to_string();
            rt.body.bubble_text = Some(if was_waiting {
                format!("咔嚓咔嚓！谢谢投喂{}，这顿吃得好满足～ 💖", item_name)
            } else {
                format!("咔嚓咔嚓！谢谢投喂{}～ 💖", item_name)
            });
            rt.bubble_clear_at = Some(now + Duration::from_millis(3600));
            if was_waiting {
                rt.body.bowl_state = "eating".to_string();
                rt.meal_wait_expires_at_ms = None;
                rt.meal_eating_until = Some(until);
                rt.big_action_until = Some(until);
            }
            rt.pose_reset_at = Some(until);
            rt.pending_reset_kind = RestSettleKind::Natural;
            Some(rt.dto())
        }
    };
    engine().wake.notify_all();
    if let Some(dto) = maybe_dto {
        emit_state(app, &dto);
    }
}

pub fn notify_pet_mystery_box_opened(app: &AppHandle, reward_label: &str) {
    let maybe_dto = {
        let mut rt = match engine().inner.lock() {
            Ok(g) => g,
            Err(_) => return,
        };
        if !rt.active || rt.focus_mode == PetFocusMode::Hidden {
            None
        } else {
            let now = Instant::now();
            rt.record_user_activity(now);
            rt.body.mood = "excited".to_string();
            rt.body.pose = "happy".to_string();
            rt.body.anim = "hop".to_string();
            rt.body.bubble_kind = "care".to_string();
            rt.body.bubble_text = Some(format!("开盲盒啦！获得 {} 🎁", reward_label));
            rt.bubble_clear_at = Some(now + Duration::from_millis(4500));
            rt.pose_reset_at = Some(now + Duration::from_millis(2200));
            rt.pending_reset_kind = RestSettleKind::Natural;
            Some(rt.dto())
        }
    };
    engine().wake.notify_all();
    if let Some(dto) = maybe_dto {
        emit_state(app, &dto);
    }
}

pub fn notify_pet_pomodoro_started(
    app: &AppHandle,
    duration_minutes: u32,
    note_title: Option<&str>,
) {
    let maybe_dto = {
        let mut rt = match engine().inner.lock() {
            Ok(g) => g,
            Err(_) => return,
        };
        if !rt.active || rt.focus_mode == PetFocusMode::Hidden {
            None
        } else {
            let now = Instant::now();
            rt.record_user_activity(now);
            rt.forgive_and_calm(now);
            rt.body.chasing_cursor = false;
            rt.body.ball_active = false;
            if rt.activity != PetActivity::Idle && rt.body.surface == PetSurface::Floor {
                rt.activity = PetActivity::Idle;
                rt.body.vx = 0.0;
            }
            rt.body.mood = "cozy".to_string();
            rt.body.pose = "sit".to_string();
            rt.body.anim = "none".to_string();
            rt.body.bubble_kind = "care".to_string();
            let line = match note_title {
                Some(t) if !t.trim().is_empty() => {
                    format!("专注 {} 分钟陪你搞定「{}」🍅", duration_minutes, t.trim())
                }
                _ => format!("{} 分钟番茄钟开始，我乖乖陪你专注 🍅", duration_minutes),
            };
            rt.body.bubble_text = Some(line);
            rt.bubble_clear_at = Some(now + Duration::from_millis(4000));
            rt.pose_reset_at = None;
            Some(rt.dto())
        }
    };
    engine().wake.notify_all();
    if let Some(dto) = maybe_dto {
        emit_state(app, &dto);
    }
}

pub fn notify_pet_pomodoro_cancelled(app: &AppHandle, awarded_partial: bool, partial_coins: i64) {
    let maybe_dto = {
        let mut rt = match engine().inner.lock() {
            Ok(g) => g,
            Err(_) => return,
        };
        if !rt.active || rt.focus_mode == PetFocusMode::Hidden {
            None
        } else {
            let now = Instant::now();
            rt.body.mood = "cozy".to_string();
            rt.body.bubble_kind = "chat".to_string();
            let line = if awarded_partial {
                format!("辛苦啦！提前休息也收到 {} 枚鼓励小鱼干～", partial_coins)
            } else {
                "没关系，随时准备好再一起专注哦～".to_string()
            };
            rt.body.bubble_text = Some(line);
            rt.bubble_clear_at = Some(now + Duration::from_millis(3600));
            Some(rt.dto())
        }
    };
    engine().wake.notify_all();
    if let Some(dto) = maybe_dto {
        emit_state(app, &dto);
    }
}

pub fn notify_pet_quick_note_created(app: &AppHandle, title: &str) {
    let maybe_dto = {
        let mut rt = match engine().inner.lock() {
            Ok(g) => g,
            Err(_) => return,
        };
        if !rt.active || rt.focus_mode == PetFocusMode::Hidden {
            None
        } else {
            let now = Instant::now();
            rt.record_user_activity(now);
            rt.body.mood = "happy".to_string();
            rt.body.pose = "happy".to_string();
            rt.body.anim = "hop".to_string();
            rt.body.bubble_kind = "chat".to_string();
            let short: String = title.chars().take(16).collect();
            rt.body.bubble_text = Some(format!("帮你记下「{}」啦 ✨", short));
            rt.bubble_clear_at = Some(now + Duration::from_millis(3200));
            rt.pose_reset_at = Some(now + Duration::from_millis(1600));
            rt.pending_reset_kind = RestSettleKind::Natural;
            Some(rt.dto())
        }
    };
    engine().wake.notify_all();
    if let Some(dto) = maybe_dto {
        emit_state(app, &dto);
    }
}

/// Show a lightweight 2.8s desktop-pet bubble for global clipboard capture feedback without
/// starting any polling loop. Respects `muted` and `hidden` focus modes.
pub fn notify_pet_clipboard_captured(app: &AppHandle, message: &str, duplicate: bool) {
    let maybe_dto = {
        let mut rt = match engine().inner.lock() {
            Ok(g) => g,
            Err(_) => return,
        };
        if !rt.active
            || rt.focus_mode == PetFocusMode::Hidden
            || rt.focus_mode == PetFocusMode::Muted
        {
            None
        } else {
            let now = Instant::now();
            rt.record_user_activity(now);
            rt.body.sleeping = false;
            if duplicate {
                rt.body.mood = "cozy".to_string();
            } else {
                rt.body.mood = "happy".to_string();
                rt.body.pose = "happy".to_string();
                rt.body.anim = "hop".to_string();
                rt.pose_reset_at = Some(now + Duration::from_millis(1400));
                rt.pending_reset_kind = RestSettleKind::Natural;
            }
            rt.body.bubble_kind = "note".to_string();
            let trimmed = message.trim();
            let line = if trimmed.is_empty() {
                if duplicate {
                    "✓ 已在清单中，未重复添加".to_string()
                } else {
                    "✓ 已记下剪贴板内容".to_string()
                }
            } else {
                trimmed.chars().take(36).collect()
            };
            rt.body.bubble_text = Some(line);
            rt.bubble_clear_at = Some(now + Duration::from_millis(2800));
            Some(rt.dto())
        }
    };
    engine().wake.notify_all();
    if let Some(dto) = maybe_dto {
        emit_state(app, &dto);
    }
}

pub fn notify_pet_expedition_started(app: &AppHandle, route_name: &str, duration_minutes: u32) {
    let maybe_dto = {
        let mut rt = match engine().inner.lock() {
            Ok(g) => g,
            Err(_) => return,
        };
        if !rt.active || rt.focus_mode == PetFocusMode::Hidden {
            None
        } else {
            let now = Instant::now();
            rt.record_user_activity(now);
            rt.body.mood = "excited".to_string();
            rt.body.pose = "happy".to_string();
            rt.body.anim = "hop".to_string();
            rt.body.bubble_kind = "chat".to_string();
            rt.body.bubble_text = Some(format!(
                "出发去「{}」探险啦，{} 分钟后带明信片回来！🧭",
                route_name, duration_minutes
            ));
            rt.bubble_clear_at = Some(now + Duration::from_millis(4200));
            rt.pose_reset_at = Some(now + Duration::from_millis(2000));
            rt.pending_reset_kind = RestSettleKind::Natural;
            Some(rt.dto())
        }
    };
    engine().wake.notify_all();
    if let Some(dto) = maybe_dto {
        emit_state(app, &dto);
    }
}

pub fn notify_pet_expedition_returned(app: &AppHandle, postcard: &PetPostcardDto) {
    let maybe_dto = {
        let mut rt = match engine().inner.lock() {
            Ok(g) => g,
            Err(_) => return,
        };
        if !rt.active || rt.focus_mode == PetFocusMode::Hidden {
            None
        } else {
            let now = Instant::now();
            rt.record_user_activity(now);
            rt.body.mood = "excited".to_string();
            rt.body.pose = "happy".to_string();
            rt.body.anim = "hop".to_string();
            rt.body.bubble_kind = "care".to_string();
            let bonus_suffix = postcard
                .bonus_item_name
                .as_deref()
                .map(|name| format!(" + {name}"))
                .unwrap_or_default();
            rt.body.bubble_text = Some(format!(
                "{} 探险回来啦！带回「{}」(+{} 小鱼干{}) 📮",
                postcard.icon, postcard.title, postcard.coins_earned, bonus_suffix
            ));
            rt.bubble_clear_at = Some(now + Duration::from_secs(6));
            rt.pose_reset_at = Some(now + Duration::from_millis(2400));
            rt.pending_reset_kind = RestSettleKind::Natural;
            Some(rt.dto())
        }
    };
    engine().wake.notify_all();
    if let Some(dto) = maybe_dto {
        emit_state(app, &dto);
    }
}

impl PetRuntime {
    fn apply_hook_status(
        &mut self,
        primary_state: Option<String>,
        summary: Option<String>,
        apply_reaction: bool,
        now: Instant,
    ) -> bool {
        let state_changed =
            self.body.hook_state != primary_state || self.body.hook_summary != summary;
        self.body.hook_state = primary_state.clone();
        self.body.hook_summary = summary;
        if matches!(
            primary_state.as_deref(),
            Some("needs_attention" | "attention" | "error")
        ) {
            if self.hook_alert_since.is_none() || state_changed {
                self.hook_alert_since = Some(now);
            }
        } else {
            self.hook_alert_since = None;
        }

        let suppress_reaction = self.focus_mode == PetFocusMode::Hidden
            || self.off_work_away
            || self.dragging
            || self.is_taxi_commuting();
        if apply_reaction && self.active && !suppress_reaction {
            let in_toy_or_skit = matches!(
                self.activity,
                PetActivity::PlayingToy | PetActivity::PerformingSkit
            );
            match primary_state.as_deref() {
                Some("needs_attention" | "attention") => {
                    self.record_user_activity(now);
                    self.body.mood = "needy".to_string();
                    self.body.pose = "stand".to_string();
                    self.body.anim = "alert".to_string();
                    self.pose_reset_at = Some(now + Duration::from_millis(2400));
                    self.pending_reset_kind = RestSettleKind::Preserve;
                    if !in_toy_or_skit {
                        self.set_transient_scene_badge("idea", now, Duration::from_millis(2500));
                    }
                }
                Some("error") => {
                    self.record_user_activity(now);
                    self.body.mood = "needy".to_string();
                    self.body.pose = "worried".to_string();
                    self.body.anim = "pout".to_string();
                    self.pose_reset_at = Some(now + Duration::from_millis(2400));
                    self.pending_reset_kind = RestSettleKind::Preserve;
                    if !in_toy_or_skit {
                        self.set_transient_scene_badge("anger", now, Duration::from_millis(2500));
                    }
                }
                Some("success") => {
                    self.record_user_activity(now);
                    self.body.mood = "excited".to_string();
                    self.body.pose = "happy".to_string();
                    self.body.anim = "hop".to_string();
                    self.pose_reset_at = Some(now + Duration::from_millis(2400));
                    self.pending_reset_kind = RestSettleKind::Natural;
                    if !in_toy_or_skit {
                        self.set_transient_scene_badge("confetti", now, Duration::from_millis(1400));
                    }
                }
                Some("working" | "running" | "coding" | "thinking") => {
                    self.body.sleeping = false;
                    self.deep_sleep_active = false;
                    self.body.mood = "cozy".to_string();
                    if !in_toy_or_skit {
                        if self.activity == PetActivity::Idle
                            && matches!(self.body.surface, PetSurface::Floor | PetSurface::WindowTop)
                        {
                            self.body.pose = "sit".to_string();
                        }
                        self.body.anim = "perk".to_string();
                        self.pose_reset_at = Some(now + Duration::from_millis(1600));
                        self.pending_reset_kind = RestSettleKind::Preserve;
                    }
                }
                Some("idle") | None => {
                    if self.body.scene_badge.as_deref() == Some("work-laptop")
                        && !self.is_user_typing(now)
                    {
                        self.body.scene_badge = None;
                        self.scene_badge_clear_at = None;
                    }
                    if state_changed
                        && self.activity == PetActivity::Idle
                        && matches!(self.body.surface, PetSurface::Floor | PetSurface::WindowTop)
                    {
                        self.settle_to_rest(now, current_local_hour(), RestSettleKind::Preserve);
                    }
                }
                _ => {}
            }
        }
        state_changed
    }
}

pub fn sync_hook_status_to_pet(
    app: &AppHandle,
    primary_state: Option<String>,
    summary: Option<String>,
    apply_reaction: bool,
) {
    let (maybe_dto, should_wake) = {
        let mut rt = match engine().inner.lock() {
            Ok(g) => g,
            Err(_) => return,
        };
        let state_changed =
            rt.apply_hook_status(primary_state, summary, apply_reaction, Instant::now());

        let hidden_or_away = rt.focus_mode == PetFocusMode::Hidden || rt.off_work_away;
        if !rt.active || hidden_or_away {
            (None, false)
        } else if state_changed || (apply_reaction && !rt.dragging && !rt.is_taxi_commuting()) {
            (Some(rt.dto()), true)
        } else {
            (None, false)
        }
    };
    if should_wake {
        engine().wake.notify_all();
    }
    if let Some(dto) = maybe_dto {
        emit_state(app, &dto);
    }
}

// ============================================================================
// Single In-Window Pet Shuttling Coordinator (Zero Clones, 0% Idle CPU)
// ============================================================================

struct InWindowPetHostState {
    host_label: String,
    host_kind: String,
    from_label: Option<String>,
    from_kind: Option<String>,
    reason: String,
    transfer_seq: u64,
}

impl Default for InWindowPetHostState {
    fn default() -> Self {
        Self {
            host_label: DRAWER_LABEL.to_string(),
            host_kind: "drawer".to_string(),
            from_label: None,
            from_kind: None,
            reason: "init".to_string(),
            transfer_seq: 0,
        }
    }
}

fn inwindow_host_state() -> &'static Mutex<InWindowPetHostState> {
    static HOST: OnceLock<Mutex<InWindowPetHostState>> = OnceLock::new();
    HOST.get_or_init(|| Mutex::new(InWindowPetHostState::default()))
}

/// Read the current in-window pet host window label (e.g. `"drawer"` or `"sticky-<id>"`).
pub fn current_inwindow_pet_host_label() -> Option<String> {
    inwindow_host_state()
        .lock()
        .ok()
        .map(|st| st.host_label.clone())
}

fn label_for_sticky_kind(kind: &str) -> &'static str {
    match kind {
        "compose" => "速记栏",
        "list" => "桌面列表",
        "group" => "分组便签",
        "drawer" => "主列表",
        _ => "桌面便签",
    }
}

fn collect_inwindow_pet_targets(app: &AppHandle) -> Vec<InWindowPetTargetDto> {
    let mut targets = Vec::new();
    let Some(state) = app.try_state::<AppState>() else {
        return targets;
    };

    let drawer_visible = state
        .drawer_state
        .lock()
        .map(|g| !g.collapsed)
        .unwrap_or(true);
    if drawer_visible && app.get_webview_window(DRAWER_LABEL).is_some() {
        targets.push(InWindowPetTargetDto {
            label: DRAWER_LABEL.to_string(),
            kind: "drawer".to_string(),
            title: "主列表".to_string(),
        });
    }

    if let Ok(stickies) = state.repo.list_open_sticky_windows() {
        for sticky in stickies {
            if sticky.click_through {
                continue;
            }
            let label = format!("sticky-{}", sticky.id);
            if app.get_webview_window(&label).is_none() {
                continue;
            }
            let kind = sticky.target_type.trim().to_lowercase();
            let title = label_for_sticky_kind(&kind).to_string();
            targets.push(InWindowPetTargetDto { label, kind, title });
        }
    }

    targets
}

fn resolve_next_inwindow_host(
    current_label: &str,
    targets: &[InWindowPetTargetDto],
    requested_label: Option<&str>,
    reason: &str,
) -> (String, String, bool) {
    if targets.is_empty() {
        return (DRAWER_LABEL.to_string(), "drawer".to_string(), false);
    }

    if let Some(req) = requested_label.map(str::trim).filter(|s| !s.is_empty()) {
        if let Some(found) = targets.iter().find(|t| t.label == req) {
            return (
                found.label.clone(),
                found.kind.clone(),
                found.label != current_label,
            );
        }
    }

    if matches!(reason, "hop" | "autonomy") && targets.len() >= 2 {
        let next_idx = targets
            .iter()
            .position(|t| t.label == current_label)
            .map(|i| (i + 1) % targets.len())
            .unwrap_or(0);
        let picked = &targets[next_idx];
        return (
            picked.label.clone(),
            picked.kind.clone(),
            picked.label != current_label,
        );
    }

    if let Some(existing) = targets.iter().find(|t| t.label == current_label) {
        return (existing.label.clone(), existing.kind.clone(), false);
    }

    let priority = ["drawer", "compose", "list", "group", "note"];
    for kind in priority {
        if let Some(found) = targets.iter().find(|t| t.kind == kind) {
            return (
                found.label.clone(),
                found.kind.clone(),
                found.label != current_label,
            );
        }
    }

    let first = &targets[0];
    (
        first.label.clone(),
        first.kind.clone(),
        first.label != current_label,
    )
}

fn update_inwindow_host_and_emit(
    app: &AppHandle,
    requested_label: Option<&str>,
    reason: &str,
    always_emit: bool,
) -> Result<InWindowPetHostDto, String> {
    let targets = collect_inwindow_pet_targets(app);
    let (dto, should_emit) = {
        let mut st = inwindow_host_state()
            .lock()
            .map_err(|e| format!("in-window pet host lock poisoned: {e}"))?;
        let (next_label, next_kind, changed) =
            resolve_next_inwindow_host(&st.host_label, &targets, requested_label, reason);
        if changed {
            st.from_label = Some(st.host_label.clone());
            st.from_kind = Some(st.host_kind.clone());
            st.host_label = next_label;
            st.host_kind = next_kind;
            st.reason = reason.to_string();
            st.transfer_seq = st.transfer_seq.saturating_add(1);
        } else if st.host_kind != next_kind {
            st.host_kind = next_kind;
        }
        let dto = InWindowPetHostDto {
            host_label: st.host_label.clone(),
            host_kind: st.host_kind.clone(),
            from_label: st.from_label.clone(),
            from_kind: st.from_kind.clone(),
            reason: st.reason.clone(),
            transfer_seq: st.transfer_seq,
            available_targets: targets,
        };
        (dto, changed || always_emit)
    };

    if should_emit {
        let _ = app.emit(EVENT_INWINDOW_PET_HOST, &dto);
    }
    Ok(dto)
}

pub fn get_inwindow_pet_host(app: &AppHandle) -> Result<InWindowPetHostDto, String> {
    update_inwindow_host_and_emit(app, None, "init", false)
}

pub fn transfer_inwindow_pet(
    app: &AppHandle,
    target_label: Option<String>,
    reason: &str,
) -> Result<InWindowPetHostDto, String> {
    let clean_reason = reason.trim();
    let effective_reason = if clean_reason.is_empty() {
        "summon"
    } else {
        clean_reason
    };
    update_inwindow_host_and_emit(app, target_label.as_deref(), effective_reason, true)
}

pub fn sync_inwindow_pet_host(app: &AppHandle, reason: &str) {
    let _ = update_inwindow_host_and_emit(app, None, reason, true);
}

fn sync_pet_window_bubble_wings(app: &AppHandle, dto: &DesktopPetStateDto) {
    let desired = (
        dto.bubble_wing_left,
        dto.bubble_wing_right,
        dto.bubble_wing_bottom,
    );
    let current = current_bubble_wings();
    let changed = (desired.0 - current.0).abs() > 0.5
        || (desired.1 - current.1).abs() > 0.5
        || (desired.2 - current.2).abs() > 0.5;
    if !changed {
        return;
    }
    let (can_apply, cur_scale) = engine()
        .inner
        .lock()
        .map(|rt| {
            let ok = rt.active
                && !rt.dragging
                && !rt.menu_open
                && !rt.off_work_away
                && rt.focus_mode != PetFocusMode::Hidden;
            (ok, rt.body.current_scale)
        })
        .unwrap_or((false, 1.0));
    if !can_apply {
        return;
    }
    set_bubble_wings(desired);
    if let Some(win) = app.get_webview_window(DESKTOP_PET_LABEL) {
        let monitors = collect_desktop_monitors(app);
        move_pet_window(&win, &monitors, dto.x, dto.y, dto.window_size, cur_scale);
    }
}

fn emit_state(app: &AppHandle, dto: &DesktopPetStateDto) {
    sync_pet_window_bubble_wings(app, dto);
    if let Some(win) = app.get_webview_window(DESKTOP_PET_LABEL) {
        let suppressed = engine()
            .inner
            .lock()
            .map(|rt| rt.menu_open || rt.off_work_away || !rt.interactive_enabled)
            .unwrap_or(false);
        let should_track = !dto.sleeping
            && !suppressed
            && dto.surface != "drag"
            && dto.focus_mode != "hidden"
            && dto.focus_mode != "ghost";
        pet_input::set_cursor_proximity_enabled(&win, should_track);
    }
    crate::diagnostics::record_pet_emit();
    let _ = app.emit_to(DESKTOP_PET_LABEL, EVENT_DESKTOP_PET_STATE, dto);
}

/// Wake the pet controller immediately when displays are plugged, unplugged, or rearranged so
/// off-screen or screen-edge-climbing pets recover immediately instead of waiting for idle polling.
pub fn notify_display_changed() {
    let should_wake = if let Ok(mut rt) = engine().inner.lock() {
        if rt.active {
            rt.display_change_pending = true;
            rt.next_monitor_check_at = Instant::now();
            true
        } else {
            false
        }
    } else {
        false
    };
    if should_wake {
        engine().wake.notify_all();
    }
}

/// Wake the pet controller immediately when an anchored ZMemo window moves, focuses, collapses, or closes.
pub fn notify_zmemo_window_changed() {
    let should_wake = if let Ok(mut rt) = engine().inner.lock() {
        if rt.active && !rt.dragging && rt.body.anchored_zmemo_type().is_some() {
            rt.next_window_check_at = Instant::now();
            true
        } else {
            false
        }
    } else {
        false
    };
    if should_wake {
        engine().wake.notify_all();
    }
}

/// Rate-limited variant for high-frequency sticky/drawer drag events (at most once every 200ms).
pub fn notify_zmemo_window_moved() {
    static LAST_NOTIFY: Mutex<Option<Instant>> = Mutex::new(None);
    let now = Instant::now();
    let allowed = match LAST_NOTIFY.lock() {
        Ok(mut guard) => {
            let ok = guard
                .map(|prev| now.saturating_duration_since(prev) >= ZMEMO_MOVE_NOTIFY_DEBOUNCE)
                .unwrap_or(true);
            if ok {
                *guard = Some(now);
            }
            ok
        }
        Err(_) => true,
    };
    if allowed {
        notify_zmemo_window_changed();
    }
}

/// Synchronize updated pet anniversary dates/companion days into the desktop pet immediately.
pub fn sync_pet_memory_summary(app: &AppHandle, summary: &PetMemorySummaryDto) {
    let maybe_dto = {
        let mut rt = match engine().inner.lock() {
            Ok(g) => g,
            Err(_) => return,
        };
        if rt.concrete_species() == summary.species {
            let now = Instant::now();
            rt.body.companion_days = summary.companion_days.max(1);
            rt.next_life_check_at = now;
            if rt.active {
                Some(rt.dto())
            } else {
                None
            }
        } else {
            None
        }
    };
    engine().wake.notify_all();
    if let Some(dto) = maybe_dto {
        emit_state(app, &dto);
    }
}

fn resolve_runtime_pet_sprite_width(
    pet_size: &str,
    pet_id: &str,
    custom_meta: Option<&(f64, String)>,
) -> f64 {
    if pet_size.trim().eq_ignore_ascii_case("auto") {
        if let Some((default_width, _)) = custom_meta {
            return default_width.clamp(68.0, 180.0);
        }
    }
    resolve_pet_sprite_width(pet_size, pet_id)
}

fn resolve_runtime_habit_profile(
    pet_id: &str,
    skin_id: &str,
    custom_meta: Option<&(f64, String)>,
) -> HabitProfile {
    if crate::db::parse_custom_pet_pack_id(pet_id.trim()).is_some() {
        return match custom_meta
            .map(|(_, profile)| profile.trim().to_ascii_lowercase())
            .as_deref()
        {
            Some("puppy") => HabitProfile::Puppy,
            Some("pixel") => HabitProfile::Pixel,
            _ => HabitProfile::Cat,
        };
    }
    resolve_habit_profile(pet_id, skin_id)
}

/// Synchronize pet settings (`pet_size`, `pet_id`, `skin_id`, `pet_mischief_enabled`, `pet_routine_enabled`)
/// live into the running desktop pet runtime, resizing immediately with ZERO feet jump!
pub fn sync_pet_settings(app: &AppHandle, settings: &AppSettingsDto) {
    let monitors = collect_desktop_monitors(app);
    let custom_meta = crate::pet_packs::resolve_custom_pack_runtime_meta(app, &settings.pet_id);
    let active_species = pet_memory::resolve_concrete_species(&settings.pet_id, &settings.skin_id)
        .unwrap_or("puppy");
    let companion_days = pet_memory::read_companion_days(app, active_species);
    let next_focus_mode = PetFocusMode::parse(&settings.pet_focus_mode);
    let (maybe_move, mut maybe_dto, focus_transition, aborted_drag) = {
        let mut rt = match engine().inner.lock() {
            Ok(g) => g,
            Err(_) => return,
        };
        let now = Instant::now();
        rt.update_cached_monitors(&monitors);
        let species_changed = rt.concrete_species() != active_species;
        rt.pet_id = settings.pet_id.clone();
        rt.skin_id = settings.skin_id.clone();
        rt.pet_size = settings.pet_size.clone();
        rt.habit_profile =
            resolve_runtime_habit_profile(&settings.pet_id, &settings.skin_id, custom_meta.as_ref());
        rt.mischief_enabled = settings.pet_mischief_enabled;
        rt.routine_enabled = settings.pet_routine_enabled;
        let cleared_coin_from_rpg_off = rt.apply_rpg_enabled_setting(settings.pet_rpg_enabled);

        let next_metrics_enabled = settings.pet_system_metrics_enabled;
        if rt.system_metrics_enabled != next_metrics_enabled {
            rt.system_metrics_enabled = next_metrics_enabled;
            rt.consecutive_high_cpu_samples = 0;
            rt.next_metrics_sample_at = now + SYSTEM_METRICS_SAMPLE_INTERVAL;
        }

        let next_event_freq = PetEventFrequency::parse(&settings.pet_event_frequency);
        let event_freq_changed = rt.event_frequency != next_event_freq;
        if event_freq_changed {
            rt.event_frequency = next_event_freq;
            if next_event_freq == PetEventFrequency::Off {
                rt.next_micro_event_at = None;
            } else {
                rt.schedule_next_micro_event(now);
            }
        }

        let next_sedentary = settings.pet_sedentary_minutes;
        if rt.sedentary_minutes != next_sedentary {
            let was_disabled = rt.sedentary_minutes <= 0;
            rt.sedentary_minutes = next_sedentary;
            if next_sedentary <= 0 {
                rt.sedentary_tracker.reset_active_session();
            } else if was_disabled {
                rt.sedentary_tracker = SedentaryTracker::new(now);
            }
        }

        let next_zone_mode = PetDesktopZoneMode::parse(&settings.pet_desktop_zone_mode);
        let next_strip_pct = settings.pet_strip_width_pct.clamp(30, 100);
        let next_strip_align = PetStripAlign::parse(&settings.pet_strip_align);
        let strip_changed = rt.zone_mode != next_zone_mode
            || rt.strip_width_pct != next_strip_pct
            || rt.strip_align != next_strip_align;
        rt.zone_mode = next_zone_mode;
        rt.strip_width_pct = next_strip_pct;
        rt.strip_align = next_strip_align;

        let prev_focus = rt.focus_mode;
        let was_off_work = rt.off_work_away;
        let aborted_drag =
            rt.dragging && matches!(next_focus_mode, PetFocusMode::Ghost | PetFocusMode::Hidden);
        let focus_changed = rt.apply_focus_mode_transition(next_focus_mode, now);
        let cleared_off_work = was_off_work && !rt.off_work_away;

        let next_activity_level = PetActivityLevel::parse(&settings.pet_activity_level);

        let mut changed = rt.apply_interactive_setting(settings.pet_interactive, now)
            || focus_changed
            || cleared_coin_from_rpg_off;
        if event_freq_changed && next_event_freq == PetEventFrequency::Off && rt.clear_active_micro_event() {
            changed = true;
        }
        if strip_changed && rt.zone_mode == PetDesktopZoneMode::BottomStrip && !rt.off_work_away {
            if rt.ensure_inside_bottom_strip_smooth(now, &monitors) {
                changed = true;
            }
        }
        if rt.apply_activity_level_setting(next_activity_level, now, current_local_hour()) {
            changed = true;
        }
        if rt.body.companion_days != companion_days {
            rt.body.companion_days = companion_days.max(1);
            changed = true;
        }
        if species_changed {
            rt.next_life_check_at = now + Duration::from_secs(2);
            changed = true;
        }
        if !settings.pet_routine_enabled && rt.clear_meal_bowl() {
            changed = true;
        }
        if !settings.pet_mischief_enabled && rt.mischief_stage > 0 {
            rt.forgive_and_calm(now);
            rt.body.mood = "cozy".to_string();
            if rt.body.bubble_kind == "mischief" || rt.body.bubble_kind == "note" {
                rt.body.bubble_text = None;
                rt.body.bubble_kind = "chat".to_string();
                rt.bubble_clear_at = None;
            }
            if rt.activity == PetActivity::Idle {
                rt.settle_to_rest(now, current_local_hour(), RestSettleKind::Preserve);
            }
            changed = true;
        }

        let target_width = resolve_runtime_pet_sprite_width(
            &settings.pet_size,
            &settings.pet_id,
            custom_meta.as_ref(),
        );
        let mut move_args = None;
        if (target_width - rt.body.sprite_width).abs() > 0.5 {
            rt.body.resize_keeping_feet(target_width, &monitors);
            rt.drag_anchor = (rt.body.window_size * 0.5, rt.body.window_size * 0.5);
            if rt.active {
                move_args = Some((
                    rt.body.x,
                    rt.body.y,
                    rt.body.window_size,
                    rt.body.current_scale,
                ));
            }
            changed = true;
        }
        if cleared_off_work {
            if next_focus_mode != PetFocusMode::Hidden {
                let recovered_move = rt.recover_from_off_work_to_visible(now, &monitors);
                if rt.active {
                    move_args = recovered_move;
                }
                changed = true;
            } else {
                rt.clamp_body_inside_work_area(&monitors);
            }
        }

        let dto = if rt.active && changed {
            Some(rt.dto())
        } else {
            None
        };
        (
            move_args,
            dto,
            if focus_changed {
                Some((prev_focus, cleared_off_work))
            } else {
                None
            },
            aborted_drag,
        )
    };
    if aborted_drag {
        if let Some(win) = app.get_webview_window(DESKTOP_PET_LABEL) {
            pet_input::resume_after_drag(&win);
        }
    }

    // Reposition the native window BEFORE applying a focus transition so unhiding from
    // `off_work_away` or resizing never shows the pet half off-edge.
    if let (Some(win), Some((x, y, win_size, cur_scale))) =
        (app.get_webview_window(DESKTOP_PET_LABEL), maybe_move)
    {
        let menu_is_open = engine()
            .inner
            .lock()
            .map(|rt| rt.menu_open)
            .unwrap_or(false);
        if menu_is_open {
            let coord_scale =
                resolve_pet_menu_coord_scale(&win, &monitors, x, y, win_size, cur_scale);
            let (wx, wy, layout) =
                compute_pet_menu_layout(&monitors, x, y, win_size, coord_scale);
            set_pet_window_rect(
                &win,
                wx,
                wy,
                layout.window_width,
                layout.window_height,
                coord_scale,
            );
        } else {
            move_pet_window(&win, &monitors, x, y, win_size, cur_scale);
        }
    }

    if let Some((prev_focus, cleared_off_work)) = focus_transition {
        match apply_focus_mode_window(app, next_focus_mode) {
            Ok(window_present) => {
                crate::platform::tray::refresh_tray_click_through_state(app);
                if cleared_off_work {
                    crate::platform::tray::refresh_tray_off_work_state(false);
                }
                crate::diagnostics::record_log(
                    "INFO",
                    "desktop-pet",
                    format!(
                        "focus mode synced via settings: {} -> {} (window_present={}, click_through={})",
                        prev_focus.as_str(),
                        next_focus_mode.as_str(),
                        window_present,
                        next_focus_mode == PetFocusMode::Ghost
                    ),
                );
            }
            Err(err) => {
                if cleared_off_work {
                    if let Some(win) = app.get_webview_window(DESKTOP_PET_LABEL) {
                        let _ = platform::hide_desktop_pet_window(&win);
                    }
                } else {
                    let _ = apply_focus_mode_window(app, prev_focus);
                }
                crate::diagnostics::record_log(
                    "WARN",
                    "desktop-pet",
                    format!(
                        "focus mode sync failed: {} -> {} ({})",
                        prev_focus.as_str(),
                        next_focus_mode.as_str(),
                        sanitize_pet_log_reason(&err)
                    ),
                );
                if let Ok(mut rt) = engine().inner.lock() {
                    rt.apply_focus_mode_transition(prev_focus, Instant::now());
                    if cleared_off_work {
                        rt.off_work_away = true;
                    }
                    if rt.active {
                        maybe_dto = Some(rt.dto());
                    }
                }
                if let Some(state) = app.try_state::<AppState>() {
                    if let Ok(reverted) = state.repo.update_settings(UpdateSettingsInput {
                        pet_focus_mode: Some(prev_focus.as_str().to_string()),
                        ..Default::default()
                    }) {
                        let _ = app.emit(EVENT_SETTINGS_CHANGED, &reverted);
                    }
                }
                crate::platform::tray::refresh_tray_focus_mode(prev_focus.as_str());
                if cleared_off_work {
                    crate::platform::tray::refresh_tray_off_work_state(true);
                }
                let _ = app.emit(
                    EVENT_PET_FOCUS_CHANGED,
                    PetFocusChangedPayload {
                        focus_mode: prev_focus.as_str().to_string(),
                    },
                );
            }
        }
    }
    engine().wake.notify_all();
    if let Some(dto) = maybe_dto {
        emit_state(app, &dto);
    }
}

/// Synchronize the `pet_mischief_enabled` toggle into the running desktop pet runtime.
pub fn sync_pet_mischief_setting(app: &AppHandle, enabled: bool) {
    let maybe_dto = if let Ok(mut rt) = engine().inner.lock() {
        rt.mischief_enabled = enabled;
        if !enabled && rt.mischief_stage > 0 {
            let now = Instant::now();
            rt.forgive_and_calm(now);
            rt.body.mood = "cozy".to_string();
            if rt.body.bubble_kind == "mischief" || rt.body.bubble_kind == "note" {
                rt.body.bubble_text = None;
                rt.body.bubble_kind = "chat".to_string();
                rt.bubble_clear_at = None;
            }
            if rt.activity == PetActivity::Idle {
                rt.settle_to_rest(now, current_local_hour(), RestSettleKind::Preserve);
            }
            if rt.active {
                Some(rt.dto())
            } else {
                None
            }
        } else {
            None
        }
    } else {
        None
    };

    engine().wake.notify_all();
    if let Some(dto) = maybe_dto {
        emit_state(app, &dto);
    }
}

/// Synchronize the standalone `desktop-pet` window lifecycle with current settings.
pub fn sync_desktop_pet_window(app: &AppHandle) {
    let _sync_guard = lifecycle_sync_lock()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let Ok(settings) = state.repo.get_settings() else {
        return;
    };

    let should_run = settings.pet_mode == "desktop" && settings.pet_id != "none";
    if !should_run {
        destroy_desktop_pet(app);
        return;
    }

    ensure_desktop_pet_running(app);
}

fn destroy_desktop_pet(app: &AppHandle) {
    {
        let mut rt = match engine().inner.lock() {
            Ok(g) => g,
            Err(_) => return,
        };
        rt.active = false;
        rt.off_work_away = false;
        rt.generation = rt.generation.wrapping_add(1);
        rt.dragging = false;
        rt.activity = PetActivity::Idle;
        rt.pending_reminder = None;
        rt.active_reminder_message = None;
        rt.body.chasing_cursor = false;
        rt.body.ball_active = false;
        rt.body.bubble_text = None;
        rt.body.anchored_window = None;
        rt.body.screen_edge_climb = None;
        rt.body.mantle = None;
        rt.body.drag_tilt_deg = 0.0;
        rt.body.drag_tilt_vel = 0.0;
        rt.clear_meal_bowl();
    }
    crate::platform::tray::refresh_tray_off_work_state(false);
    PET_CLICK_THROUGH_CACHE.store(false, Ordering::Relaxed);
    pet_toy_window::sync_native_toy(app, None);
    reset_bubble_wings();
    platform::reset_desktop_pet_window_state();
    engine().wake.notify_all();

    if let Some(win) = app.get_webview_window(DESKTOP_PET_LABEL) {
        pet_input::remove(&win);
        let _ = platform::hide_desktop_pet_window(&win);
        if win.destroy().is_err() {
            let _ = win.close();
        }
    }
}

fn ensure_desktop_pet_running(app: &AppHandle) {
    let monitors = collect_desktop_monitors(app);
    let cursor = platform::get_cursor_logical_position();

    let settings = app
        .try_state::<AppState>()
        .map(|s| s.repo.get_settings().unwrap_or_default())
        .unwrap_or_default();

    let custom_meta = crate::pet_packs::resolve_custom_pack_runtime_meta(app, &settings.pet_id);
    let sprite_width = resolve_runtime_pet_sprite_width(
        &settings.pet_size,
        &settings.pet_id,
        custom_meta.as_ref(),
    );
    let window_size = resolve_pet_window_size(sprite_width);
    let (init_x, init_y) = initial_pet_position_for_size(&monitors, cursor, window_size);
    let init_scale = find_nearest_monitor_index(&monitors, init_x + window_size * 0.5, init_y + window_size * 0.5)
        .map(|i| monitors[i].scale_factor.clamp(0.5, 4.0))
        .unwrap_or(1.0);
    let local_hour = current_local_hour();
    let active_species = pet_memory::resolve_concrete_species(&settings.pet_id, &settings.skin_id)
        .unwrap_or("puppy");
    let companion_days = pet_memory::read_companion_days(app, active_species);
    let rpg_snap = pet_rpg::current_pet_snapshot(app);
    let (initial_hook_state, initial_hook_summary) = pet_hook::current_pet_hook_display();
    let initial_focus_mode = PetFocusMode::parse(&settings.pet_focus_mode);
    let initial_zone_mode = PetDesktopZoneMode::parse(&settings.pet_desktop_zone_mode);
    let initial_strip_pct = settings.pet_strip_width_pct.clamp(30, 100);
    let initial_strip_align = PetStripAlign::parse(&settings.pet_strip_align);
    let (init_x, init_y) = if initial_zone_mode == PetDesktopZoneMode::BottomStrip {
        if let Some(mon_idx) =
            find_nearest_monitor_index(&monitors, init_x + window_size * 0.5, init_y + window_size * 0.5)
        {
            let mon = &monitors[mon_idx];
            let pet_sz = window_size * init_scale;
            let (min_x, max_x) =
                compute_bottom_strip_x_bounds(mon, pet_sz, initial_strip_pct, initial_strip_align);
            let floor_y = (mon.work_y + mon.work_height - pet_sz).max(mon.work_y);
            (init_x.clamp(min_x, max_x), floor_y)
        } else {
            (init_x, init_y)
        }
    } else {
        (init_x, init_y)
    };

    let (generation, dto, initial_cur_scale, need_spawn_thread, resized_move, recovered_off_work) = {
        let mut rt = match engine().inner.lock() {
            Ok(g) => g,
            Err(_) => return,
        };
        let was_active = rt.active;
        rt.update_cached_monitors(&monitors);
        rt.mischief_enabled = settings.pet_mischief_enabled;
        rt.routine_enabled = settings.pet_routine_enabled;
        rt.activity_level = PetActivityLevel::parse(&settings.pet_activity_level);
        rt.focus_mode = initial_focus_mode;
        rt.zone_mode = initial_zone_mode;
        rt.strip_width_pct = initial_strip_pct;
        rt.strip_align = initial_strip_align;
        rt.rpg_enabled = settings.pet_rpg_enabled;
        rt.system_metrics_enabled = settings.pet_system_metrics_enabled;
        rt.event_frequency = PetEventFrequency::parse(&settings.pet_event_frequency);
        rt.sedentary_minutes = settings.pet_sedentary_minutes;
        rt.pet_id = settings.pet_id.clone();
        rt.skin_id = settings.skin_id.clone();
        rt.pet_size = settings.pet_size.clone();
        rt.habit_profile =
            resolve_runtime_habit_profile(&settings.pet_id, &settings.skin_id, custom_meta.as_ref());

        let mut resized_move = None;
        let mut recovered_off_work = false;
        if !was_active {
            let now = Instant::now();
            rt.generation = rt.generation.wrapping_add(1);
            rt.active = true;
            rt.off_work_away = false;
            rt.dragging = false;
            rt.activity = PetActivity::Idle;
            rt.last_interaction_at = now;
            rt.last_user_interaction_at = now;
            rt.deep_sleep_active = false;
            rt.next_deep_sleep_cursor_probe_at = now + DEEP_SLEEP_CURSOR_PROBE_INTERVAL;
            rt.last_cursor_active_at = now;
            rt.last_cursor_pos = cursor;
            rt.pending_return_greeting = false;
            rt.next_care_at = now + CARE_REMINDER_INTERVAL;
            rt.next_monitor_check_at = now + Duration::from_secs(8);
            rt.next_life_check_at = now + Duration::from_secs(4);
            rt.life_event_cooldown_until = None;
            rt.last_wall_ms = crate::db::now_ms();
            rt.clear_meal_bowl();
            rt.mischief_stage = 0;
            rt.stage1_entered_at = None;
            rt.next_mischief_cooldown_at = None;
            rt.drag_anchor = (window_size * 0.5, window_size * 0.5);
            rt.body = PetBody {
                x: init_x,
                y: init_y,
                facing: PetFacing::Left,
                surface: PetSurface::Floor,
                pose: "happy".to_string(),
                anim: "hop".to_string(),
                mood: if !(5..23).contains(&local_hour) {
                    "sleepy".to_string()
                } else {
                    "cozy".to_string()
                },
                affection: rpg_snap.bond.clamp(0, 100),
                bubble_kind: "care".to_string(),
                bubble_text: Some(greeting_for_hour(local_hour).to_string()),
                sprite_width,
                window_size,
                current_scale: init_scale,
                ball_x: window_size * 0.5,
                ball_y: window_size - 36.0,
                companion_days: companion_days.max(1),
                focus_mode: initial_focus_mode.as_str().to_string(),
                pending_boxes: rpg_snap.pending_boxes,
                pomodoro_active: rpg_snap.pomodoro_active,
                pomodoro_ends_at_ms: rpg_snap.pomodoro_ends_at_ms,
                pomodoro_note_id: rpg_snap.pomodoro_note_id.clone(),
                pomodoro_note_title: rpg_snap.pomodoro_note_title.clone(),
                active_props: rpg_snap.active_props.clone(),
                expedition_active: rpg_snap.expedition_active,
                hook_state: initial_hook_state.clone(),
                hook_summary: initial_hook_summary.clone(),
                ..Default::default()
            };
            rt.expedition_ends_at_ms = rpg_snap.expedition_ends_at_ms;
            rt.hook_alert_since = if matches!(
                initial_hook_state.as_deref(),
                Some("needs_attention" | "attention" | "error")
            ) {
                Some(now)
            } else {
                None
            };
            rt.autonomy_since_last_play = 0;
            rt.last_autonomous_toy = 0;
            rt.next_mouse_sample_at = now + Duration::from_secs(2);
            rt.mouse_sample_interval_secs = 2;
            rt.last_charge_cursor_pos = cursor;
            rt.next_metrics_sample_at = now + SYSTEM_METRICS_SAMPLE_INTERVAL;
            rt.consecutive_high_cpu_samples = 0;
            rt.last_high_cpu_alert_at = None;
            rt.last_low_battery_alert_at = None;
            rt.micro_event_expires_at = None;
            rt.schedule_next_micro_event(now);
            rt.sedentary_tracker = SedentaryTracker::new(now);
            let delay = rt.next_autonomy_delay();
            rt.next_autonomy_at = now + delay;
            rt.pose_reset_at = Some(now + Duration::from_millis(1100));
            rt.pending_reset_kind = RestSettleKind::Natural;
            rt.bubble_clear_at = Some(now + Duration::from_millis(3400));
            rt.interactive_enabled = true;
            if !settings.pet_interactive {
                rt.interactive_enabled = false;
                rt.quiet_down();
            }
        } else if (rt.body.sprite_width - sprite_width).abs() > 0.5 {
            rt.body.resize_keeping_feet(sprite_width, &monitors);
            resized_move = Some((
                rt.body.x,
                rt.body.y,
                rt.body.window_size,
                rt.body.current_scale,
            ));
        }
        if was_active {
            let now = Instant::now();
            // Switching `pet_id` / re-ensuring desktop pet while parked off-work must clear
            // `off_work_away` and pull coordinates back inside the monitor work area BEFORE
            // `apply_focus_mode_window` unhides the window (otherwise `controller_loop` stays
            // parked, `pet_set_hit_regions` defers hit-testing leaving `WS_EX_TRANSPARENT=true`,
            // and the pet freezes half off the screen edge).
            if rt.off_work_away {
                recovered_off_work = true;
                if initial_focus_mode != PetFocusMode::Hidden {
                    resized_move = rt.recover_from_off_work_to_visible(now, &monitors);
                } else {
                    rt.off_work_away = false;
                    rt.clamp_body_inside_work_area(&monitors);
                }
            }
            rt.apply_interactive_setting(settings.pet_interactive, now);
        }
        (
            rt.generation,
            rt.dto(),
            rt.body.current_scale,
            !was_active,
            resized_move,
            recovered_off_work,
        )
    };

    if app.get_webview_window(DESKTOP_PET_LABEL).is_none() {
        let url = WebviewUrl::App("pet.html".into());
        // On Windows, always build hidden first so WS_EX_NOACTIVATE / WS_EX_TOOLWINDOW and
        // physical HiDPI placement take effect BEFORE showing (prevents off-screen flash & focus steal).
        #[cfg(target_os = "windows")]
        let build_visible = false;
        #[cfg(not(target_os = "windows"))]
        let build_visible = initial_focus_mode != PetFocusMode::Hidden;
        let builder = WebviewWindowBuilder::new(app, DESKTOP_PET_LABEL, url)
            .title("ZMemo Pet")
            .inner_size(dto.window_size, dto.window_size)
            .transparent(true)
            .decorations(false)
            .shadow(false)
            .resizable(false)
            .always_on_top(true)
            .skip_taskbar(true)
            .content_protected(settings.content_protected)
            // Clicking the pet from another app must reach it at once, not just activate ZMemo.
            .accept_first_mouse(true)
            .visible(build_visible);
        // On Windows, `dto.x`/`dto.y` are physical virtual-desktop pixels while `position()` takes
        // logical coordinates; omit `position()` on Windows because the window builds hidden and
        // `move_pet_window` sets the exact physical frame immediately before showing.
        #[cfg(not(target_os = "windows"))]
        let builder = builder.position(dto.x, dto.y);
        match builder.build()
        {
            Ok(win) => {
                // Re-verify runtime generation and live settings immediately after build() so
                // a concurrent switch to in-window / pet_id="none" can never leave an orphan pet.
                let still_active_gen = engine()
                    .inner
                    .lock()
                    .map(|rt| rt.active && rt.generation == generation)
                    .unwrap_or(false);
                let still_wants_desktop = app
                    .try_state::<AppState>()
                    .and_then(|s| s.repo.get_settings().ok())
                    .map(|s| s.pet_mode == "desktop" && s.pet_id != "none")
                    .unwrap_or(false);
                if !still_active_gen || !still_wants_desktop {
                    pet_input::remove(&win);
                    let _ = platform::hide_desktop_pet_window(&win);
                    if win.destroy().is_err() {
                        let _ = win.close();
                    }
                    PET_CLICK_THROUGH_CACHE.store(false, Ordering::Relaxed);
                    platform::reset_desktop_pet_window_state();
                    return;
                }

                PET_CLICK_THROUGH_CACHE.store(false, Ordering::Relaxed);
                platform::reset_desktop_pet_window_state();
                platform::configure_desktop_pet_window(&win);
                pet_input::install(&win);
                move_pet_window(
                    &win,
                    &monitors,
                    dto.x,
                    dto.y,
                    dto.window_size,
                    initial_cur_scale,
                );
                if let Err(err) = apply_focus_mode_window(app, initial_focus_mode) {
                    crate::diagnostics::record_log(
                        "WARN",
                        "desktop-pet",
                        format!(
                            "initial focus mode '{}' failed on window create ({}); falling back to normal",
                            initial_focus_mode.as_str(),
                            sanitize_pet_log_reason(&err)
                        ),
                    );
                    let _ = apply_focus_mode_window(app, PetFocusMode::Normal);
                    if let Ok(mut rt) = engine().inner.lock() {
                        rt.apply_focus_mode_transition(PetFocusMode::Normal, Instant::now());
                    }
                    if let Some(state) = app.try_state::<AppState>() {
                        if let Ok(reverted) = state.repo.update_settings(UpdateSettingsInput {
                            pet_focus_mode: Some("normal".to_string()),
                            ..Default::default()
                        }) {
                            let _ = app.emit(EVENT_SETTINGS_CHANGED, &reverted);
                        }
                    }
                    crate::platform::tray::refresh_tray_focus_mode("normal");
                    let _ = app.emit(
                        EVENT_PET_FOCUS_CHANGED,
                        PetFocusChangedPayload {
                            focus_mode: "normal".to_string(),
                        },
                    );
                }
                let destroyed_gen = generation;
                let event_win = win.clone();
                win.on_window_event(move |event| match event {
                    tauri::WindowEvent::ScaleFactorChanged { .. } => {
                        let can_reapply = engine()
                            .inner
                            .lock()
                            .map(|rt| {
                                !rt.dragging
                                    && rt.focus_mode != PetFocusMode::Ghost
                                    && !PET_CLICK_THROUGH_CACHE.load(Ordering::Relaxed)
                            })
                            .unwrap_or(false);
                        if can_reapply {
                            pet_input::reapply_for_scale_change(&event_win);
                        }
                    }
                    tauri::WindowEvent::Destroyed => {
                        pet_input::remove(&event_win);
                        PET_CLICK_THROUGH_CACHE.store(false, Ordering::Relaxed);
                        platform::reset_desktop_pet_window_state();
                        if let Ok(mut rt) = engine().inner.lock() {
                            if rt.generation == destroyed_gen {
                                rt.active = false;
                                rt.dragging = false;
                                rt.activity = PetActivity::Idle;
                            }
                        }
                        engine().wake.notify_all();
                    }
                    _ => {}
                });
            }
            Err(err) => {
                crate::diagnostics::record_log(
                    "ERROR",
                    "desktop-pet",
                    format!("failed to create desktop-pet window: {err}"),
                );
                eprintln!("[ZMemo] failed to create desktop-pet window: {err}");
                destroy_desktop_pet(app);
                return;
            }
        }
    } else if let Some(win) = app.get_webview_window(DESKTOP_PET_LABEL) {
        if let Some((rx, ry, rsize, rscale)) = resized_move {
            move_pet_window(&win, &monitors, rx, ry, rsize, rscale);
        }
        if let Err(err) = apply_focus_mode_window(app, initial_focus_mode) {
            crate::diagnostics::record_log(
                "WARN",
                "desktop-pet",
                format!(
                    "re-apply focus mode '{}' failed: {}",
                    initial_focus_mode.as_str(),
                    sanitize_pet_log_reason(&err)
                ),
            );
        }
        if recovered_off_work {
            crate::platform::tray::refresh_tray_off_work_state(false);
            crate::diagnostics::record_log(
                "INFO",
                "desktop-pet",
                format!(
                    "off-work cleared on desktop pet sync (focus_mode={}, pos=({:.1},{:.1}))",
                    initial_focus_mode.as_str(),
                    dto.x,
                    dto.y
                ),
            );
        }
    }

    emit_state(app, &dto);

    if need_spawn_thread {
        let app_handle = app.clone();
        std::thread::Builder::new()
            .name("zmemo-desktop-pet".to_string())
            .spawn(move || controller_loop(app_handle, generation))
            .ok();
    } else {
        engine().wake.notify_all();
    }
}

/// Claim the currently active clickable `"coin"` micro-event once (deduped before RPG mutation).
pub fn pet_claim_micro_event(app: &AppHandle, event_id: String) -> Result<PetRpgStateDto, String> {
    let claimed = {
        let mut rt = engine()
            .inner
            .lock()
            .map_err(|e| format!("pet engine mutex poisoned: {e}"))?;
        rt.take_claimable_micro_event(&event_id, Instant::now())?
    };

    let (coins_added, rpg_dto) = pet_rpg::claim_micro_event_reward(app, claimed.coin_reward)?;

    let maybe_dto = {
        let mut rt = match engine().inner.lock() {
            Ok(g) => g,
            Err(_) => return Ok(rpg_dto),
        };
        if rt.active && rt.focus_mode != PetFocusMode::Hidden {
            let now = Instant::now();
            rt.record_user_activity(now);
            rt.body.mood = "excited".to_string();
            rt.body.pose = "happy".to_string();
            rt.body.anim = "hop".to_string();
            rt.body.bubble_kind = "care".to_string();
            rt.body.bubble_text = Some(format!(
                "收下闪亮小鱼干 +{}，经验 +10 ✨",
                coins_added
            ));
            rt.bubble_clear_at = Some(now + Duration::from_millis(4500));
            rt.pose_reset_at = Some(now + Duration::from_millis(2200));
            rt.pending_reset_kind = RestSettleKind::Natural;
            Some(rt.dto())
        } else {
            None
        }
    };
    engine().wake.notify_all();
    if let Some(dto) = maybe_dto {
        emit_state(app, &dto);
    }
    Ok(rpg_dto)
}

pub fn get_desktop_pet_state(app: &AppHandle) -> Result<DesktopPetStateDto, String> {
    let need_monitors = engine()
        .inner
        .lock()
        .map(|rt| rt.cached_monitors.is_empty())
        .unwrap_or(false);
    let fresh_monitors = if need_monitors {
        collect_desktop_monitors(app)
    } else {
        Vec::new()
    };
    let mut rt = engine()
        .inner
        .lock()
        .map_err(|e| format!("pet engine lock poisoned: {e}"))?;
    if !fresh_monitors.is_empty() {
        rt.update_cached_monitors(&fresh_monitors);
    }
    Ok(rt.dto())
}

#[cfg(any(not(target_os = "macos"), test))]
fn resolve_drag_anchor_scale(
    monitors: &[MonitorRect],
    cursor: (f64, f64),
    drag_anchor: (f64, f64),
    logical_window_size: f64,
    prev_scale: f64,
) -> f64 {
    let safe_prev = if prev_scale.is_finite() && prev_scale > 0.1 {
        prev_scale.clamp(0.5, 4.0)
    } else {
        1.0
    };
    if monitors.is_empty() {
        return safe_prev;
    }
    let win_size = logical_window_size.max(PET_WINDOW_SIZE);
    let cursor_scale = monitor_scale_at(monitors, cursor.0, cursor.1).clamp(0.5, 4.0);
    let scale_at_center = |s: f64| {
        let cx = cursor.0 + (win_size * 0.5 - drag_anchor.0) * s;
        let cy = cursor.1 + (win_size * 0.5 - drag_anchor.1) * s;
        monitor_scale_at(monitors, cx, cy).clamp(0.5, 4.0)
    };
    let center_at_cursor_scale = scale_at_center(cursor_scale);
    if (center_at_cursor_scale - cursor_scale).abs() < 0.01 {
        return cursor_scale;
    }
    // Near a mixed-DPI seam where cursor and window center straddle monitors, hold `prev_scale`
    // while it remains a stable fixed point (zero ping-pong), then switch cleanly to the center's monitor.
    let center_at_prev_scale = scale_at_center(safe_prev);
    if (center_at_prev_scale - safe_prev).abs() < 0.01 {
        safe_prev
    } else {
        center_at_cursor_scale
    }
}

pub fn pet_drag_start(
    app: &AppHandle,
    anchor_x: f64,
    anchor_y: f64,
) -> Result<DesktopPetStateDto, String> {
    let cursor = platform::get_cursor_logical_position();
    #[cfg(not(target_os = "macos"))]
    let monitors = collect_desktop_monitors(app);
    #[cfg(not(target_os = "macos"))]
    let win_scale = app
        .get_webview_window(DESKTOP_PET_LABEL)
        .and_then(|w| w.scale_factor().ok())
        .map(|s| s.clamp(0.5, 4.0));
    let (dto, started_drag, restore_compact_frame) = {
        let mut rt = engine()
            .inner
            .lock()
            .map_err(|e| format!("pet engine lock poisoned: {e}"))?;
        if matches!(rt.focus_mode, PetFocusMode::Ghost | PetFocusMode::Hidden) {
            return Ok(rt.dto());
        }
        let was_menu_open = rt.menu_open;
        let had_wings = reset_bubble_wings();
        rt.menu_open = false;
        #[cfg(not(target_os = "macos"))]
        {
            let init_scale = if !monitors.is_empty() {
                monitor_scale_at(&monitors, rt.body.center_x(), rt.body.center_y()).clamp(0.5, 4.0)
            } else {
                win_scale.unwrap_or_else(|| rt.body.current_scale.clamp(0.5, 4.0))
            };
            rt.body.current_scale = init_scale;
        }
        rt.begin_drag(anchor_x, anchor_y, cursor, Instant::now());
        let compact = if was_menu_open || had_wings {
            Some((
                rt.body.x,
                rt.body.y,
                rt.body.window_size,
                rt.body.current_scale,
            ))
        } else {
            None
        };
        (rt.dto(), true, compact)
    };
    if started_drag {
        pet_toy_window::sync_native_toy(app, None);
        if let Some(win) = app.get_webview_window(DESKTOP_PET_LABEL) {
            pet_input::clear_hit_regions(&win);
            let _ = pet_input::set_menu_open(&win, false);
            if let Some((x, y, win_size, cur_scale)) = restore_compact_frame {
                let mons = collect_desktop_monitors(app);
                move_pet_window(&win, &mons, x, y, win_size, cur_scale);
            }
        }
    }
    engine().wake.notify_all();
    emit_state(app, &dto);
    Ok(dto)
}

/// Shared 60fps drag tick used by BOTH `controller_loop` (so fast cross-screen drags never stall when
/// cursor leaves the transparent WebView or crosses 2x <-> 1x screens!) and `pet_drag_move`.
fn step_active_drag(
    rt: &mut PetRuntime,
    cursor: (f64, f64),
    anchor_scale: f64,
    now: Instant,
) -> Option<(f64, f64, f64, Option<DesktopPetStateDto>)> {
    if !rt.dragging {
        return None;
    }

    let elapsed_drag = rt
        .drag_started_at
        .map(|t| now.saturating_duration_since(t).as_secs_f64())
        .unwrap_or(1.0);

    // Smoothly slide the effective grab anchor from the initial touch point to the scruff
    // over 160ms so grabbing belly/back never leaves the cursor floating off the scruff.
    let scruff_t = (elapsed_drag / DRAG_SCRUFF_EASE_SECS).clamp(0.0, 1.0);
    let scruff_ease = scruff_t * scruff_t * (3.0 - 2.0 * scruff_t);
    let eff_anchor_x =
        rt.drag_grab_anchor.0 + (rt.drag_scruff_anchor.0 - rt.drag_grab_anchor.0) * scruff_ease;
    let eff_anchor_y =
        rt.drag_grab_anchor.1 + (rt.drag_scruff_anchor.1 - rt.drag_grab_anchor.1) * scruff_ease;
    rt.drag_anchor = (eff_anchor_x, eff_anchor_y);

    // Smooth 85ms initial pickup easing so grabbing the pet never snaps violently
    let raw_x = cursor.0 - eff_anchor_x * anchor_scale;
    let raw_y = cursor.1 - eff_anchor_y * anchor_scale;
    let (next_x, next_y) = if elapsed_drag < 0.085 {
        let t = (elapsed_drag / 0.085).clamp(0.0, 1.0);
        let ease = 1.0 - (1.0 - t) * (1.0 - t);
        (
            rt.drag_start_pos.0 + (raw_x - rt.drag_start_pos.0) * ease,
            rt.drag_start_pos.1 + (raw_y - rt.drag_start_pos.1) * ease,
        )
    } else {
        (raw_x, raw_y)
    };

    // Update pendulum tilt from logical horizontal velocity & acceleration
    let (vx_logical, ax_logical, dt) = if let Some((prev_cx, _prev_cy, prev_t)) = rt.drag_prev_cursor
    {
        let dt = now.saturating_duration_since(prev_t).as_secs_f64();
        if dt >= 0.004 {
            let safe_dt = dt.clamp(0.004, 0.05);
            let vx = (cursor.0 - prev_cx) / (safe_dt * anchor_scale.max(0.5));
            let ax = (vx - rt.drag_prev_vx) / safe_dt;
            rt.drag_prev_vx = rt.drag_prev_vx * 0.45 + vx * 0.55;
            rt.drag_prev_cursor = Some((cursor.0, cursor.1, now));
            (vx, ax, safe_dt)
        } else {
            (rt.drag_prev_vx, 0.0, 0.0)
        }
    } else {
        rt.drag_prev_cursor = Some((cursor.0, cursor.1, now));
        (0.0, 0.0, 0.0)
    };

    if dt >= 0.004 {
        step_drag_pendulum_with_velocity(&mut rt.body, vx_logical, ax_logical, dt);
    }

    // Switch pickup -> dangle after full 180ms pickup animation completes (190ms margin)
    let prev_anim = rt.body.anim.clone();
    if elapsed_drag >= 0.19 && rt.body.anim == "pickup" {
        rt.body.anim = "dangle".to_string();
    }

    // Anti-jitter facing turn: only flip on a deliberate horizontal sweep with 380ms cooldown.
    let prev_facing = rt.body.facing;
    let flip_cooldown_ok = rt
        .last_drag_flip_at
        .map(|t| now.saturating_duration_since(t) >= DRAG_FACING_FLIP_COOLDOWN)
        .unwrap_or(true);
    if flip_cooldown_ok && rt.drag_prev_vx.abs() > DRAG_FACING_FLIP_VX {
        let wanted = if rt.drag_prev_vx > 0.0 {
            PetFacing::Right
        } else {
            PetFacing::Left
        };
        if wanted != rt.body.facing {
            rt.body.facing = wanted;
            rt.last_drag_flip_at = Some(now);
        }
    }

    rt.body.current_scale = anchor_scale;
    rt.body.x = next_x;
    rt.body.y = next_y;

    let should_sample = rt
        .drag_samples
        .last()
        .map(|s| now.saturating_duration_since(s.2) >= Duration::from_millis(8))
        .unwrap_or(true);
    if should_sample {
        // Record raw continuous cursor coordinates so crossing mixed-DPI Windows seams never
        // introduces a `drag_anchor * delta_scale` discontinuity into release velocity.
        rt.drag_samples.push((cursor.0, cursor.1, now));
        if rt.drag_samples.len() > 14 {
            let excess = rt.drag_samples.len() - 14;
            rt.drag_samples.drain(0..excess);
        }
    }

    let state_changed = rt.body.facing != prev_facing || rt.body.anim != prev_anim;
    let throttle_ok = rt
        .last_drag_emit
        .map(|t| now.saturating_duration_since(t) >= Duration::from_millis(20))
        .unwrap_or(true);
    let emit_dto = if state_changed || throttle_ok {
        rt.last_drag_emit = Some(now);
        Some(rt.dto())
    } else {
        None
    };

    Some((next_x, next_y, rt.body.window_size, emit_dto))
}

pub fn pet_drag_move(app: &AppHandle) -> Result<(), String> {
    let Some(cursor) = platform::get_cursor_logical_position() else {
        return Ok(());
    };
    let Some(win) = app.get_webview_window(DESKTOP_PET_LABEL) else {
        return Ok(());
    };

    #[cfg(not(target_os = "macos"))]
    let monitors = collect_desktop_monitors(app);
    #[cfg(not(target_os = "macos"))]
    let fallback_win_scale = win.scale_factor().unwrap_or(1.0).clamp(0.5, 4.0);

    let now = Instant::now();
    let result = {
        let mut rt = engine()
            .inner
            .lock()
            .map_err(|e| format!("pet engine lock poisoned: {e}"))?;
        #[cfg(target_os = "macos")]
        let anchor_scale = 1.0;
        #[cfg(not(target_os = "macos"))]
        let anchor_scale = if !monitors.is_empty() {
            resolve_drag_anchor_scale(
                &monitors,
                cursor,
                rt.drag_anchor,
                rt.body.window_size,
                rt.body.current_scale,
            )
        } else {
            fallback_win_scale
        };
        step_active_drag(&mut rt, cursor, anchor_scale, now)
            .map(|(nx, ny, win_size, maybe_emit)| (nx, ny, win_size, anchor_scale, maybe_emit))
    };

    if let Some((new_x, new_y, win_size, resolved_scale, maybe_emit)) = result {
        move_pet_window_with_exact_scale(&win, new_x, new_y, win_size, resolved_scale);
        if let Some(dto) = maybe_emit {
            emit_state(app, &dto);
        }
    }
    Ok(())
}

fn finish_drag_inner(
    rt: &mut PetRuntime,
    monitors: &[MonitorRect],
    all_windows: &[ExternalWindowRect],
    now: Instant,
) -> (DesktopPetStateDto, Option<(f64, f64, f64, f64)>) {
    rt.dragging = false;
    rt.drag_started_at = None;
    rt.drag_prev_cursor = None;
    rt.last_drag_flip_at = None;
    rt.last_interaction_at = now;
    rt.record_user_activity(now);
    rt.last_explicit_interaction_at = Some(now);
    rt.update_cached_monitors(monitors);

    let release_scale = find_nearest_monitor_index(monitors, rt.body.center_x(), rt.body.center_y())
        .map(|i| monitors[i].scale_factor.clamp(0.5, 4.0))
        .unwrap_or(rt.body.current_scale);
    let (vx, vy) = compute_release_velocity_scaled(&rt.drag_samples, release_scale);
    rt.drag_samples.clear();

    // Gentle drop right next to a visible unoccluded window side OR outer screen edge -> climb from current height!
    let logical_vx = vx / release_scale.max(0.5);
    let logical_vy = vy / release_scale.max(0.5);
    let gentle_release = logical_vx.abs() < 220.0 && logical_vy.abs() < 260.0;
    let soft_put_down = logical_vx.abs() < 110.0 && logical_vy.abs() < 120.0;
    let in_bottom_strip = rt.zone_mode == PetDesktopZoneMode::BottomStrip;
    let attached_climb = !in_bottom_strip
        && gentle_release
        && (try_attach_window_climb(&mut rt.body, monitors, all_windows, 32.0, true)
            || try_attach_screen_edge_climb_within(&mut rt.body, monitors, 28.0));

    if attached_climb {
        rt.body.drag_tilt_deg = 0.0;
        rt.body.drag_tilt_vel = 0.0;
        rt.activity = PetActivity::Climbing;
        let pos = (
            rt.body.x,
            rt.body.y,
            rt.body.window_size,
            rt.body.current_scale,
        );
        return (rt.dto(), Some(pos));
    }

    // Gentle put-down within 36px of a perchable window top or the monitor floor settles
    // directly with a soft cushion instead of snapping into airborne `fall`.
    if soft_put_down && !monitors.is_empty() {
        let cx = rt.body.center_x();
        let feet_y = rt.body.feet_y();
        if !in_bottom_strip {
            for (idx, win) in all_windows.iter().enumerate() {
                if !is_window_perchable(monitors, win) {
                    continue;
                }
                let win_scale = monitor_scale_at(monitors, cx, win.y);
                let win_pet_size = rt.body.window_size * win_scale;
                let edge_margin = (rt.body.sprite_width * 0.32).max(20.0) * win_scale;
                if cx < win.x + edge_margin || cx > win.right() - edge_margin {
                    continue;
                }
                let gap = win.y - feet_y;
                if gap >= -18.0 * win_scale && gap <= 36.0 * win_scale {
                    if is_window_top_occluded(all_windows, idx, cx, win.y) {
                        continue;
                    }
                    rt.body.current_scale = win_scale;
                    rt.body.x = cx - win_pet_size * 0.5;
                    rt.body.y = win.y - win_pet_size;
                    rt.body.vx = 0.0;
                    rt.body.vy = 0.0;
                    rt.body.drag_tilt_deg = 0.0;
                    rt.body.drag_tilt_vel = 0.0;
                    rt.body.landing_impact = 0.14;
                    rt.body.surface = PetSurface::WindowTop;
                    rt.body.anchored_window = Some(*win);
                    rt.body.screen_edge_climb = None;
                    rt.body.mantle = None;
                    rt.body.pose = rt.last_rest_pose.as_str().to_string();
                    rt.body.anim = "land".to_string();
                    rt.body.mood = "cozy".to_string();
                    rt.pose_reset_at = Some(now + Duration::from_millis(320));
                    rt.pending_reset_kind = RestSettleKind::Preserve;
                    rt.activity = PetActivity::Idle;
                    let delay = rt.next_autonomy_delay();
                    rt.next_autonomy_at = now + delay;
                    let pos = (
                        rt.body.x,
                        rt.body.y,
                        rt.body.window_size,
                        rt.body.current_scale,
                    );
                    return (rt.dto(), Some(pos));
                }
            }
        }

        if let Some(mon_idx) = find_nearest_monitor_index(monitors, cx, rt.body.center_y()) {
            let mon = &monitors[mon_idx];
            if find_neighbor_below(monitors, mon_idx, cx).is_none() {
                let mon_scale = sanitize_scale(mon.scale_factor);
                let mon_pet_size = rt.body.window_size * mon_scale;
                let floor_y = mon.work_y + mon.work_height;
                let gap = floor_y - feet_y;
                if gap >= -18.0 * mon_scale && gap <= 36.0 * mon_scale {
                    let mut final_x = cx - mon_pet_size * 0.5;
                    if in_bottom_strip {
                        let (min_x, max_x) = compute_bottom_strip_x_bounds(
                            mon,
                            mon_pet_size,
                            rt.strip_width_pct,
                            rt.strip_align,
                        );
                        final_x = final_x.clamp(min_x, max_x);
                    } else {
                        if !has_horizontal_neighbor(monitors, mon_idx, DockSide::Left)
                            && final_x < mon.work_x
                        {
                            final_x = mon.work_x;
                        }
                        if !has_horizontal_neighbor(monitors, mon_idx, DockSide::Right)
                            && final_x + mon_pet_size > mon.work_x + mon.work_width
                        {
                            final_x = (mon.work_x + mon.work_width - mon_pet_size).max(mon.work_x);
                        }
                    }
                    rt.body.current_scale = mon_scale;
                    rt.body.x = final_x;
                    rt.body.y = floor_y - mon_pet_size;
                    rt.body.vx = 0.0;
                    rt.body.vy = 0.0;
                    rt.body.drag_tilt_deg = 0.0;
                    rt.body.drag_tilt_vel = 0.0;
                    rt.body.landing_impact = 0.14;
                    rt.body.surface = PetSurface::Floor;
                    rt.body.anchored_window = None;
                    rt.body.screen_edge_climb = None;
                    rt.body.mantle = None;
                    rt.body.pose = rt.last_rest_pose.as_str().to_string();
                    rt.body.anim = "land".to_string();
                    rt.body.mood = "cozy".to_string();
                    rt.pose_reset_at = Some(now + Duration::from_millis(320));
                    rt.pending_reset_kind = RestSettleKind::Preserve;
                    rt.activity = PetActivity::Idle;
                    let delay = rt.next_autonomy_delay();
                    rt.next_autonomy_at = now + delay;
                    let pos = (
                        rt.body.x,
                        rt.body.y,
                        rt.body.window_size,
                        rt.body.current_scale,
                    );
                    return (rt.dto(), Some(pos));
                }
            }
        }
    }

    rt.body.vx = vx;
    rt.body.vy = vy;
    rt.body.surface = PetSurface::Air;
    rt.body.anchored_window = None;
    rt.body.screen_edge_climb = None;
    rt.body.mantle = None;
    rt.body.pose = "fall".to_string();
    rt.body.anim = "fall".to_string();
    rt.activity = PetActivity::Airborne {
        allow_wall_catch: !in_bottom_strip && (gentle_release || logical_vx.abs() < 420.0),
    };
    (rt.dto(), None)
}

pub fn pet_drag_end(app: &AppHandle) -> Result<DesktopPetStateDto, String> {
    let monitors = collect_desktop_monitors(app);
    let in_bottom_strip = engine()
        .inner
        .lock()
        .map(|rt| rt.zone_mode == PetDesktopZoneMode::BottomStrip)
        .unwrap_or(false);
    let all_windows = if in_bottom_strip {
        Vec::new()
    } else {
        let (_zmemo_windows, all) = collect_all_perch_windows(app);
        all
    };

    let (dto, snap_pos) = {
        let mut rt = engine()
            .inner
            .lock()
            .map_err(|e| format!("pet engine lock poisoned: {e}"))?;
        if !rt.dragging {
            return Ok(rt.dto());
        }
        finish_drag_inner(&mut rt, &monitors, &all_windows, Instant::now())
    };

    if let Some(win) = app.get_webview_window(DESKTOP_PET_LABEL) {
        if let Some((x, y, win_size, cur_scale)) = snap_pos {
            move_pet_window(&win, &monitors, x, y, win_size, cur_scale);
        }
        pet_input::resume_after_drag(&win);
    }
    engine().wake.notify_all();
    emit_state(app, &dto);
    Ok(dto)
}

pub fn pet_set_chase_cursor(app: &AppHandle, enabled: bool) -> Result<DesktopPetStateDto, String> {
    let monitors = collect_desktop_monitors(app);
    close_menu_window_if_open(app, &monitors);
    let dto = {
        let mut rt = engine()
            .inner
            .lock()
            .map_err(|e| format!("pet engine lock poisoned: {e}"))?;
        if rt.off_work_away {
            return Ok(rt.dto());
        }
        let now = Instant::now();
        let was_resting = rt.body.sleeping || rt.activity == PetActivity::Idle;
        rt.forgive_and_calm(now);
        rt.clear_toy_and_skit();
        rt.body.chasing_cursor = enabled;
        rt.body.sleeping = false;
        rt.body.screen_edge_climb = None;
        rt.body.mantle = None;
        if enabled {
            rt.dragging = false;
            rt.body.ball_active = false;
            rt.body.mood = "excited".to_string();
            rt.body.bubble_kind = "chat".to_string();
            rt.body.bubble_text = Some("来抓鼠标啦！".to_string());
            rt.bubble_clear_at = Some(now + Duration::from_secs(2));
            if was_resting {
                // Oneko-inspired alert frame (!) before taking off after the cursor!
                rt.body.pose = "stand".to_string();
                rt.body.anim = "alert".to_string();
                rt.activity = PetActivity::AlertThen {
                    until: now + ONEKO_ALERT_DURATION,
                    next: AlertNext::ChaseCursor,
                };
            } else {
                rt.activity = PetActivity::Chasing { still_since: None };
            }
        } else if rt.body.surface == PetSurface::Air {
            rt.body.vx = 0.0;
            rt.body.vy = 20.0;
            rt.activity = PetActivity::Airborne {
                allow_wall_catch: false,
            };
        } else {
            rt.activity = PetActivity::Idle;
            rt.settle_to_rest(now, current_local_hour(), RestSettleKind::AfterMove);
            let delay = rt.next_autonomy_delay();
            rt.next_autonomy_at = now + delay;
        }
        rt.dto()
    };
    engine().wake.notify_all();
    emit_state(app, &dto);
    Ok(dto)
}

/// With interaction off only left-click / cursor-proximity reactions and hover petting are ignored;
/// drags and menu commands are explicit user requests and still run.
fn quiet_ignores_action(interactive_enabled: bool, action: &str) -> bool {
    !interactive_enabled
        && matches!(
            action,
            "click"
                | "click-head"
                | "click-belly"
                | "click-tail"
                | "petted"
                | "tease-paw"
                | "look-left"
                | "look-right"
                | "hover-greet"
        )
}

pub fn pet_trigger_action(app: &AppHandle, action: &str) -> Result<DesktopPetStateDto, String> {
    let normalized = action.trim().to_lowercase();
    if normalized == "return-to-window" {
        if let Ok(mut rt) = engine().inner.lock() {
            rt.menu_open = false;
            rt.clear_toy_and_skit();
        }
        let updated_settings = app.try_state::<AppState>().and_then(|state| {
            state
                .repo
                .update_settings(UpdateSettingsInput {
                    pet_mode: Some("in-window".to_string()),
                    ..Default::default()
                })
                .ok()
        });
        let dto = get_desktop_pet_state(app)?;
        destroy_desktop_pet(app);
        sync_inwindow_pet_host(app, "sync");
        if let Some(ref updated) = updated_settings {
            let _ = app.emit(EVENT_SETTINGS_CHANGED, updated);
        }
        return Ok(dto);
    }

    // Lightweight cursor-proximity look-at / micro-greeting: zero SQLite writes, never closes menu.
    if matches!(
        normalized.as_str(),
        "look-left" | "look-right" | "hover-greet"
    ) {
        let (changed, dto) = {
            let mut rt = engine()
                .inner
                .lock()
                .map_err(|e| format!("pet engine lock poisoned: {e}"))?;
            if rt.off_work_away || quiet_ignores_action(rt.interactive_enabled, &normalized) {
                return Ok(rt.dto());
            }
            let now = Instant::now();
            let did_change = match normalized.as_str() {
                "look-left" => rt.handle_cursor_look(PetFacing::Left, now),
                "look-right" => rt.handle_cursor_look(PetFacing::Right, now),
                _ => rt.handle_hover_greet(now),
            };
            (did_change, rt.dto())
        };
        if changed {
            engine().wake.notify_all();
            emit_state(app, &dto);
        }
        return Ok(dto);
    }

    {
        let monitors_for_menu = collect_desktop_monitors(app);
        close_menu_window_if_open(app, &monitors_for_menu);
    }

    if normalized == "off-work" {
        let can_depart = engine()
            .inner
            .lock()
            .map(|rt| rt.can_start_off_work())
            .unwrap_or(false);
        if !can_depart {
            return get_desktop_pet_state(app);
        }

        // Departure ("off-work"): compute daily summary + once-per-day bonus outside engine lock
        let dt = pet_memory::current_local_datetime();
        let day_key = pet_memory::logical_day_key(dt);
        let completed_today = pet_memory::get_pet_memory_summary(app, None)
            .map(|s| s.today_completed)
            .unwrap_or(0);
        let undone_count = app
            .try_state::<AppState>()
            .and_then(|s| s.repo.get_tray_badge_info().ok())
            .map(|b| b.active_undone_count)
            .unwrap_or(0);
        let bonus_coins = pet_rpg::claim_off_work_bonus(app, &day_key);
        let bubble = build_off_work_bubble(dt, completed_today, undone_count, bonus_coins);
        let monitors = collect_desktop_monitors(app);

        let (started, dto, snap_move) = {
            let mut rt = engine()
                .inner
                .lock()
                .map_err(|e| format!("pet engine lock poisoned: {e}"))?;
            if !rt.can_start_off_work() {
                (false, rt.dto(), None)
            } else {
                let now = Instant::now();
                rt.record_user_activity(now);
                let snap = rt.start_taxi_off_work(now, &monitors, bubble);
                (true, rt.dto(), snap)
            }
        };
        if !started {
            return Ok(dto);
        }
        if let (Some(win), Some((x, y, win_size, cur_scale))) =
            (app.get_webview_window(DESKTOP_PET_LABEL), snap_move)
        {
            move_pet_window(&win, &monitors, x, y, win_size, cur_scale);
        }
        pet_memory::record_reliable_activity(app);
        engine().wake.notify_all();
        emit_state(app, &dto);
        return Ok(dto);
    }

    if normalized == "work-start" {
        let can_return = engine()
            .inner
            .lock()
            .map(|rt| rt.can_start_work_return())
            .unwrap_or(false);
        if !can_return {
            return get_desktop_pet_state(app);
        }

        let monitors = collect_desktop_monitors(app);
        let (started, dto, snap_move, should_show, ghost_mode) = {
            let mut rt = engine()
                .inner
                .lock()
                .map_err(|e| format!("pet engine lock poisoned: {e}"))?;
            if !rt.can_start_work_return() {
                (false, rt.dto(), None, false, false)
            } else {
                let now = Instant::now();
                rt.record_user_activity(now);
                let snap = rt.start_taxi_work_return(now, &monitors);
                let show = rt.active && rt.focus_mode != PetFocusMode::Hidden;
                let ghost = rt.focus_mode == PetFocusMode::Ghost;
                (true, rt.dto(), snap, show, ghost)
            }
        };
        if !started {
            return Ok(dto);
        }
        crate::platform::tray::refresh_tray_off_work_state(false);
        if let Some(win) = app.get_webview_window(DESKTOP_PET_LABEL) {
            if let Some((x, y, win_size, cur_scale)) = snap_move {
                move_pet_window(&win, &monitors, x, y, win_size, cur_scale);
            }
            if should_show {
                if let Err(err) = platform::show_desktop_pet_window(&win) {
                    crate::diagnostics::record_log(
                        "WARN",
                        "desktop-pet",
                        format!(
                            "work-start show desktop-pet failed: {}",
                            sanitize_pet_log_reason(&err)
                        ),
                    );
                }
                if ghost_mode {
                    let _ = apply_desktop_pet_click_through(&win, true, false);
                } else {
                    pet_input::resume_from_ghost(&win);
                }
            }
        }
        crate::diagnostics::record_log(
            "INFO",
            "desktop-pet",
            format!(
                "off-work return-to-work started (show={}, ghost={})",
                should_show, ghost_mode
            ),
        );
        pet_memory::record_reliable_activity(app);
        engine().wake.notify_all();
        emit_state(app, &dto);
        return Ok(dto);
    }

    // Interaction off (for left-click/petted) OR parked off-work: ignore stray actions while away.
    {
        let rt = engine()
            .inner
            .lock()
            .map_err(|e| format!("pet engine lock poisoned: {e}"))?;
        if rt.off_work_away || quiet_ignores_action(rt.interactive_enabled, &normalized) {
            return Ok(rt.dto());
        }
    }

    let monitors = collect_desktop_monitors(app);
    let (zmemo_windows, all_windows) = match normalized.as_str() {
        "climb-nearest" => collect_all_perch_windows(app),
        "jump-to-zmemo" | "mischief-now" => {
            let zm = collect_zmemo_perch_windows(app);
            (zm, Vec::new())
        }
        _ => (Vec::new(), Vec::new()),
    };

    // For "feed", pre-consume meal/feed line from memory outside the engine mutex to avoid lock nesting.
    let pre_feed = if normalized == "feed" {
        let (sp, slot_str) = {
            let rt = engine()
                .inner
                .lock()
                .map_err(|e| format!("pet engine lock poisoned: {e}"))?;
            let waiting = rt.is_meal_waiting() && rt.routine_enabled;
            let slot = if waiting {
                rt.active_meal_slot.map(|s| s.as_str().to_string())
            } else {
                None
            };
            (rt.concrete_species().to_string(), slot)
        };
        pet_memory::consume_meal_feed(app, &sp, slot_str.as_deref()).ok()
    } else {
        None
    };

    let (mut dto, move_to, bond_delta, native_frame) = {
        let mut rt = engine()
            .inner
            .lock()
            .map_err(|e| format!("pet engine lock poisoned: {e}"))?;
        let now = Instant::now();
        rt.update_cached_monitors(&monitors);
        rt.record_user_activity(now);
        let mut move_to: Option<(f64, f64, f64, f64)> = None;
        let mut bond_delta: i64 = 0;

        match normalized.as_str() {
            "petted" => {
                bond_delta = rt.handle_species_petted(now);
            }
            "click" => {
                let _ = rt.handle_species_click(now);
                bond_delta = 1;
            }
            "click-head" => {
                bond_delta = rt.handle_zone_click("head", now);
            }
            "click-belly" => {
                bond_delta = rt.handle_zone_click("belly", now);
            }
            "click-tail" => {
                bond_delta = rt.handle_zone_click("tail", now);
            }
            "tease-paw" => {
                bond_delta = rt.handle_tease_paw(now);
            }
            "trick" => {
                bond_delta = rt.handle_trick_action(now);
            }
            "feed" => {
                let was_waiting = rt.is_meal_waiting() && rt.routine_enabled;
                rt.interrupt_for_user_interaction(now);
                rt.last_explicit_interaction_at = Some(now);
                rt.apply_affection_delta(2);
                bond_delta = 2;
                let sp = rt.concrete_species();
                let (line, feed_anim) = match pre_feed {
                    Some(res) => (res.line, res.anim),
                    None => (
                        rt.next_feed_bubble(),
                        if sp == "pixel" {
                            "pixel-charge".to_string()
                        } else {
                            "eat".to_string()
                        },
                    ),
                };
                let dur_ms = anim_visual_duration_ms(&feed_anim, rt.is_xiaoman()).max(2200);
                rt.body.mood = "happy".to_string();
                rt.body.pose = "happy".to_string();
                rt.body.anim = feed_anim;
                rt.body.bubble_kind = "chat".to_string();
                rt.body.bubble_text = Some(line);
                rt.bubble_clear_at = Some(now + Duration::from_millis(3600));
                let until = now + Duration::from_millis(dur_ms);
                if was_waiting {
                    rt.body.bowl_state = "eating".to_string();
                    rt.meal_wait_expires_at_ms = None;
                    rt.meal_eating_until = Some(until);
                } else {
                    rt.clear_meal_bowl();
                }
                rt.pose_reset_at = Some(until);
                rt.big_action_until = Some(until);
                rt.pending_reset_kind = RestSettleKind::Natural;
                let delay = rt.next_autonomy_delay();
                rt.next_autonomy_at = now + delay;
            }
            "ball" => {
                rt.clear_meal_bowl();
                rt.forgive_and_calm(now);
                rt.last_explicit_interaction_at = Some(now);
                let anim = match rt.habit_profile {
                    HabitProfile::Cat => "pat",
                    HabitProfile::Puppy | HabitProfile::Pixel => "hop",
                };
                move_to = rt.start_ball_play(now, &monitors, Some("接球！"), anim, true);
            }
            "wander" => {
                rt.clear_meal_bowl();
                rt.clear_toy_and_skit();
                rt.body.chasing_cursor = false;
                rt.body.ball_active = false;
                rt.body.screen_edge_climb = None;
                rt.body.mantle = None;
                rt.body.mood = "cozy".to_string();
                if (rt.next_rand() & 1) == 0 {
                    rt.body.facing = rt.body.facing.flipped();
                }
                if rt.body.surface == PetSurface::Air
                    || rt.body.surface == PetSurface::ClimbLeft
                    || rt.body.surface == PetSurface::ClimbRight
                {
                    rt.body.surface = PetSurface::Air;
                    rt.body.anchored_window = None;
                    rt.activity = PetActivity::Airborne {
                        allow_wall_catch: false,
                    };
                } else {
                    rt.activity = PetActivity::Strolling {
                        until: now + Duration::from_millis(4800),
                    };
                    rt.body.pose = "walk".to_string();
                    rt.body.anim = "walk".to_string();
                }
            }
            "sit" => {
                rt.interrupt_for_user_interaction(now);
                rt.body.screen_edge_climb = None;
                rt.body.mood = "cozy".to_string();
                if rt.body.surface == PetSurface::Air
                    || rt.body.surface == PetSurface::ClimbLeft
                    || rt.body.surface == PetSurface::ClimbRight
                {
                    rt.body.surface = PetSurface::Air;
                    rt.body.anchored_window = None;
                    rt.activity = PetActivity::Airborne {
                        allow_wall_catch: false,
                    };
                } else {
                    rt.activity = PetActivity::Idle;
                    rt.settle_to_rest(now, current_local_hour(), RestSettleKind::ExplicitSit);
                    let delay = rt.next_autonomy_delay();
                    rt.next_autonomy_at = now + delay;
                }
            }
            "dodge-corner" => {
                rt.clear_meal_bowl();
                rt.interrupt_for_user_interaction(now);
                rt.start_dodge_corner(now, &monitors);
            }
            "climb-nearest" => {
                rt.clear_meal_bowl();
                rt.clear_toy_and_skit();
                if rt.zone_mode == PetDesktopZoneMode::BottomStrip {
                    rt.body.bubble_kind = "chat".to_string();
                    rt.body.bubble_text =
                        Some("当前处于底部微活动带，切换回自由栖息就能爬窗啦～".to_string());
                    rt.bubble_clear_at = Some(now + Duration::from_millis(2800));
                } else if let Some((x, y)) =
                    rt.start_climb_request(now, &monitors, &all_windows, false)
                {
                    move_to = Some((x, y, rt.body.window_size, rt.body.current_scale));
                }
            }
            "climb-edge" => {
                rt.clear_meal_bowl();
                rt.clear_toy_and_skit();
                if rt.zone_mode == PetDesktopZoneMode::BottomStrip {
                    rt.body.bubble_kind = "chat".to_string();
                    rt.body.bubble_text =
                        Some("当前处于底部微活动带，切换回自由栖息就能爬边边啦～".to_string());
                    rt.bubble_clear_at = Some(now + Duration::from_millis(2800));
                } else if let Some((x, y)) = rt.start_climb_request(now, &monitors, &[], true) {
                    move_to = Some((x, y, rt.body.window_size, rt.body.current_scale));
                }
            }
            "jump-to-zmemo" => {
                rt.clear_meal_bowl();
                rt.clear_toy_and_skit();
                rt.forgive_and_calm(now);
                if rt.zone_mode == PetDesktopZoneMode::BottomStrip {
                    rt.body.bubble_kind = "chat".to_string();
                    rt.body.bubble_text =
                        Some("当前处于底部微活动带，乖乖守在桌面底部陪你哦～".to_string());
                    rt.bubble_clear_at = Some(now + Duration::from_millis(2800));
                } else {
                    rt.launch_jump_to_zmemo(now, &monitors, &zmemo_windows);
                }
            }
            "mischief-now" => {
                rt.clear_meal_bowl();
                rt.clear_toy_and_skit();
                let choice = rt.prank_cycle % 3;
                rt.prank_cycle = rt.prank_cycle.wrapping_add(1);
                rt.trigger_mischief_stage2(now, &monitors, &zmemo_windows, Some(choice));
            }
            "toy-laser" => {
                let cursor = platform::get_cursor_logical_position();
                if rt.start_toy_laser(now, &monitors, cursor) {
                    rt.autonomy_since_last_play = 0;
                    move_to = rt.take_pending_snap_move();
                }
            }
            "toy-butterfly" => {
                if rt.start_toy_floating(now, &monitors, None, TOY_FLOATING_DURATION, None) {
                    rt.autonomy_since_last_play = 0;
                    move_to = rt.take_pending_snap_move();
                }
            }
            "toy-throw" => {
                if rt.start_toy_throw(now, &monitors) {
                    rt.autonomy_since_last_play = 0;
                    move_to = rt.take_pending_snap_move();
                }
            }
            "skit-now" => {
                if rt.start_skit(now, &monitors, current_local_hour(), None) {
                    rt.autonomy_since_last_play = 0;
                    move_to = rt.take_pending_snap_move();
                }
            }
            "toy-interact" => {
                bond_delta = rt.handle_toy_interact(now);
            }
            other => {
                return Err(format!("unsupported desktop pet action '{other}'"));
            }
        }

        let native_frame = rt.active_native_toy_frame();
        (rt.dto(), move_to, bond_delta, native_frame)
    };

    if normalized != "feed" {
        pet_memory::record_reliable_activity(app);
    }
    if bond_delta != 0 {
        let mirrored = pet_rpg::adjust_bond_in_memory(app, bond_delta);
        if let Ok(mut rt) = engine().inner.lock() {
            rt.body.affection = mirrored;
            dto = rt.dto();
        }
    }
    if let (Some(win), Some((x, y, win_size, cur_scale))) =
        (app.get_webview_window(DESKTOP_PET_LABEL), move_to)
    {
        move_pet_window(&win, &monitors, x, y, win_size, cur_scale);
    }
    pet_toy_window::sync_native_toy(app, native_frame);
    engine().wake.notify_all();
    emit_state(app, &dto);
    Ok(dto)
}

/// Entry point invoked when the user clicks a clickable native desktop toy (`butterfly` / `bubbles`).
pub fn interact_desktop_pet_toy(app: &AppHandle) -> Result<DesktopPetStateDto, String> {
    pet_trigger_action(app, "toy-interact")
}

/// Toggle off-work taxi departure / return-to-work from the system tray menu.
pub fn pet_toggle_off_work(app: &AppHandle) -> Result<DesktopPetStateDto, String> {
    let action = engine()
        .inner
        .lock()
        .ok()
        .and_then(|rt| rt.resolve_tray_off_work_action());
    let Some(action) = action else {
        return get_desktop_pet_state(app);
    };
    pet_trigger_action(app, action)
}

pub fn pet_set_click_through(app: &AppHandle, enabled: bool) -> Result<(), String> {
    if let Some(win) = app.get_webview_window(DESKTOP_PET_LABEL) {
        apply_desktop_pet_click_through(&win, enabled, false)?;
    }
    Ok(())
}

pub fn pet_set_hit_regions(app: &AppHandle, regions: Vec<PetHitRegion>) -> Result<(), String> {
    let sanitized = pet_input::sanitize_hit_regions(regions)?;
    let Some(win) = app.get_webview_window(DESKTOP_PET_LABEL) else {
        return Ok(());
    };
    let defer_apply = engine()
        .inner
        .lock()
        .map(|rt| {
            rt.dragging
                || rt.focus_mode == PetFocusMode::Ghost
                || rt.focus_mode == PetFocusMode::Hidden
                || rt.off_work_away
                || PET_CLICK_THROUGH_CACHE.load(Ordering::Relaxed)
        })
        .unwrap_or(false);
    if defer_apply {
        pet_input::cache_hit_regions_deferred(&win, sanitized)
    } else {
        pet_input::set_hit_regions(&win, sanitized)
    }
}

pub fn pet_set_menu_open(app: &AppHandle, open: bool) -> Result<Option<PetMenuLayoutDto>, String> {
    let Some(win) = app.get_webview_window(DESKTOP_PET_LABEL) else {
        if !open {
            if let Ok(mut rt) = engine().inner.lock() {
                rt.menu_open = false;
            }
        }
        return Ok(None);
    };
    let monitors = collect_desktop_monitors(app);

    if !open {
        let (restore, maybe_dto) = {
            let mut rt = engine()
                .inner
                .lock()
                .map_err(|e| format!("pet engine lock poisoned: {e}"))?;
            rt.update_cached_monitors(&monitors);
            let was_open = rt.menu_open;
            rt.menu_open = false;
            if was_open {
                (
                    Some((
                        rt.body.x,
                        rt.body.y,
                        rt.body.window_size,
                        rt.body.current_scale,
                    )),
                    Some(rt.dto()),
                )
            } else {
                (None, None)
            }
        };
        let res = pet_input::set_menu_open(&win, false);
        reset_bubble_wings();
        if let Some((x, y, win_size, cur_scale)) = restore {
            move_pet_window(&win, &monitors, x, y, win_size, cur_scale);
        }
        if let Some(dto) = maybe_dto {
            emit_state(app, &dto);
        }
        engine().wake.notify_all();
        res?;
        return Ok(None);
    }

    let open_snapshot = {
        let mut rt = engine()
            .inner
            .lock()
            .map_err(|e| format!("pet engine lock poisoned: {e}"))?;
        if !rt.can_open_context_menu() {
            return Ok(None);
        }
        let now = Instant::now();
        rt.record_user_activity(now);
        let paused_motion = if rt.body.surface != PetSurface::Air
            && matches!(
                rt.activity,
                PetActivity::Strolling { .. }
                    | PetActivity::WalkToClimb { .. }
                    | PetActivity::Chasing { .. }
                    | PetActivity::DodgeCorner { .. }
                    | PetActivity::ApproachCursor { .. }
                    | PetActivity::ApproachReminder { .. }
                    | PetActivity::PlayingBall { .. }
                    | PetActivity::PlayingToy
                    | PetActivity::PerformingSkit
                    | PetActivity::AlertThen { .. }
            ) {
            rt.clear_toy_and_skit();
            rt.active_reminder_message = None;
            rt.body.chasing_cursor = false;
            rt.body.ball_active = false;
            rt.body.vx = 0.0;
            rt.body.vy = 0.0;
            rt.activity = PetActivity::Idle;
            rt.settle_to_rest(now, current_local_hour(), RestSettleKind::AfterMove);
            true
        } else {
            false
        };
        rt.menu_open = true;
        let maybe_dto = if paused_motion { Some(rt.dto()) } else { None };
        (
            rt.body.x,
            rt.body.y,
            rt.body.window_size,
            rt.body.current_scale,
            maybe_dto,
        )
    };

    let (pet_x, pet_y, win_size, cur_scale, maybe_dto) = open_snapshot;
    pet_toy_window::sync_native_toy(app, None);
    reset_bubble_wings();
    pet_input::set_cursor_proximity_enabled(&win, false);
    let coord_scale =
        resolve_pet_menu_coord_scale(&win, &monitors, pet_x, pet_y, win_size, cur_scale);
    let (wx, wy, layout) =
        compute_pet_menu_layout(&monitors, pet_x, pet_y, win_size, coord_scale);
    set_pet_window_rect(
        &win,
        wx,
        wy,
        layout.window_width,
        layout.window_height,
        coord_scale,
    );
    if let Err(err) = pet_input::set_menu_open(&win, true) {
        if let Ok(mut rt) = engine().inner.lock() {
            rt.menu_open = false;
        }
        move_pet_window(&win, &monitors, pet_x, pet_y, win_size, cur_scale);
        return Err(err);
    }
    #[cfg(target_os = "macos")]
    {
        let _ = win.set_focus();
    }
    if let Some(dto) = maybe_dto {
        emit_state(app, &dto);
    }
    engine().wake.notify_all();
    Ok(Some(layout))
}

/// Clear any deferred due reminder waiting for the desktop pet to become idle (e.g. card dismissed).
/// Never cancels an unrelated advance pre-reminder.
pub fn clear_pending_reminder() {
    if let Ok(mut rt) = engine().inner.lock() {
        if rt
            .pending_reminder
            .as_ref()
            .map(|p| !p.is_advance)
            .unwrap_or(false)
        {
            rt.pending_reminder = None;
        }
    }
}

/// Emit a due or advance pre-reminder to both in-window pets and the desktop pet.
pub fn emit_pet_reminder(
    app: &AppHandle,
    count: i64,
    message: String,
    is_advance: bool,
) -> Result<(), String> {
    if is_advance && crate::reminder::has_active_reminders() {
        return Ok(());
    }
    let cnt = count.max(1);
    let signal_name = if is_advance {
        "reminder-soon"
    } else {
        "reminder"
    };
    let payload = PetSignalPayload {
        signal: signal_name.to_string(),
        count: Some(cnt),
        message: Some(message.clone()),
    };
    let _ = app.emit(EVENT_PET_SIGNAL, &payload);

    let reminder_ctx = (
        collect_desktop_monitors(app),
        platform::get_cursor_logical_position(),
    );

    let (maybe_dto, should_wake) = {
        let mut rt = engine()
            .inner
            .lock()
            .map_err(|e| format!("pet engine lock poisoned: {e}"))?;
        if !rt.active
            || !rt.interactive_enabled
            || rt.focus_mode == PetFocusMode::Hidden
            || rt.off_work_away
            || (is_advance && rt.should_skip_advance_pre_reminder())
        {
            (None, false)
        } else {
            let now = Instant::now();
            if !is_advance {
                rt.last_reminder_signal_at = Some(now);
            }
            let target_point = crate::reminder::compute_pet_reminder_target(
                &reminder_ctx.0,
                reminder_ctx.1,
                rt.body.window_size,
            );
            if rt.is_busy_for_reminder() || rt.menu_open {
                rt.pending_reminder = Some(PendingReminder {
                    count: cnt,
                    message: Some(message),
                    is_advance,
                    target_point,
                    expires_at: now + REMINDER_PENDING_TTL,
                });
                (None, true)
            } else {
                rt.start_reminder_reaction(now, cnt, Some(message), is_advance, target_point);
                (Some(rt.dto()), true)
            }
        }
    };

    if should_wake {
        engine().wake.notify_all();
    }
    if let Some(dto) = maybe_dto {
        emit_state(app, &dto);
    }
    Ok(())
}

impl PetRuntime {
    fn apply_pet_signal(&mut self, signal: &str, count: Option<i64>, now: Instant) -> bool {
        if !self.active
            || !self.interactive_enabled
            || self.dragging
            || self.focus_mode == PetFocusMode::Hidden
            || self.off_work_away
        {
            return false;
        }
        let suppress_pose_anim = self.is_taxi_commuting()
            || matches!(
                self.body.surface,
                PetSurface::Air | PetSurface::ClimbLeft | PetSurface::ClimbRight
            );
        let perched_zmemo = self.body.anchored_zmemo_type();
        if matches!(
            signal,
            "note-added" | "typing" | "note-completed" | "all-done" | "celebrate"
        ) {
            self.record_user_activity(now);
        } else if !suppress_pose_anim {
            self.body.sleeping = false;
            self.deep_sleep_active = false;
        }
        match signal {
            "note-added" => {
                if suppress_pose_anim {
                    return false;
                }
                self.body.mood = "happy".to_string();
                self.body.pose = "happy".to_string();
                self.body.anim = "perk".to_string();
                self.body.typing_pace = "normal".to_string();
                self.body.bubble_kind = "chat".to_string();
                self.body.bubble_text = Some(
                    if perched_zmemo == Some("compose") {
                        "叮！速记栏新记了一条，超麻利 ✨"
                    } else {
                        "记好啦！"
                    }
                    .to_string(),
                );
                self.bubble_clear_at = Some(now + Duration::from_millis(2400));
                self.pose_reset_at = Some(now + Duration::from_millis(1800));
                self.pending_reset_kind = RestSettleKind::Preserve;
                true
            }
            "typing" => {
                // BongoCat-inspired event-driven adaptive typing rhythm (0% idle CPU!)
                let pace = self.record_typing_signal(now);
                self.body.typing_pace = pace.to_string();
                if suppress_pose_anim {
                    return false;
                }
                if !matches!(
                    self.activity,
                    PetActivity::PlayingToy | PetActivity::PerformingSkit
                ) && (self.body.scene_badge.is_none()
                    || self.body.scene_badge.as_deref() == Some("work-laptop"))
                {
                    self.set_transient_scene_badge("work-laptop", now, TYPING_QUIET_GUARD);
                }
                if self.activity == PetActivity::Idle || perched_zmemo.is_some() {
                    self.body.pose = "sit".to_string();
                    self.body.anim = "type".to_string();
                    if perched_zmemo.is_some() || pace == "fast" {
                        self.body.mood = "excited".to_string();
                    }
                    self.pose_reset_at = Some(now + Duration::from_millis(550));
                    self.pending_reset_kind = RestSettleKind::Preserve;
                }
                true
            }
            "note-completed" => {
                self.forgive_and_calm(now);
                self.last_explicit_interaction_at = Some(now);
                if suppress_pose_anim {
                    return false;
                }
                self.body.mood = "happy".to_string();
                self.body.pose = "happy".to_string();
                self.body.anim = "hop".to_string();
                self.body.typing_pace = "normal".to_string();
                self.body.bubble_kind = "chat".to_string();
                self.body.bubble_text = Some(
                    if perched_zmemo.is_some() {
                        "在你便签顶上给你鼓掌！划掉一条超棒 👏"
                    } else {
                        "划掉一条，超棒！"
                    }
                    .to_string(),
                );
                self.bubble_clear_at = Some(now + Duration::from_millis(2600));
                self.pose_reset_at = Some(now + Duration::from_millis(1800));
                self.pending_reset_kind = RestSettleKind::Natural;
                true
            }
            "all-done" | "celebrate" => {
                self.forgive_and_calm(now);
                self.last_explicit_interaction_at = Some(now);
                if suppress_pose_anim {
                    return false;
                }
                self.body.mood = "excited".to_string();
                self.body.pose = "happy".to_string();
                self.body.anim = "celebrate".to_string();
                self.body.typing_pace = "normal".to_string();
                self.body.bubble_kind = "chat".to_string();
                self.body.bubble_text = Some("全部搞定！今天闪闪发光 ✨".to_string());
                self.bubble_clear_at = Some(now + Duration::from_millis(3600));
                self.pose_reset_at = Some(now + Duration::from_millis(2600));
                self.pending_reset_kind = RestSettleKind::Natural;
                true
            }
            "overdue" => {
                if suppress_pose_anim {
                    return false;
                }
                if matches!(count, Some(n) if n <= 0) {
                    if self.body.pose == "worried" {
                        self.body.bubble_text = None;
                        self.body.bubble_kind = "chat".to_string();
                        self.bubble_clear_at = None;
                        self.settle_to_rest(now, current_local_hour(), RestSettleKind::Preserve);
                        true
                    } else {
                        false
                    }
                } else {
                    if self.should_suppress_overdue_after_reminder(now) {
                        return false;
                    }
                    self.clear_meal_bowl();
                    self.body.mood = "needy".to_string();
                    self.body.pose = "worried".to_string();
                    self.body.anim = "worried-shake".to_string();
                    self.body.bubble_kind = "care".to_string();
                    let text = match count {
                        Some(n) if n > 0 => format!("有 {n} 条待办过期啦"),
                        _ => "有事过期啦".to_string(),
                    };
                    self.body.bubble_text = Some(text);
                    self.bubble_clear_at = Some(now + Duration::from_millis(3400));
                    self.pose_reset_at = Some(now + Duration::from_millis(2600));
                    self.pending_reset_kind = RestSettleKind::Preserve;
                    true
                }
            }
            _ => false,
        }
    }
}

/// Broadcast `zmemo://pet-signal` to all windows AND animate the desktop pet if active.
pub fn emit_pet_signal(app: &AppHandle, signal: &str, count: Option<i64>) -> Result<(), String> {
    let trimmed = signal.trim().to_string();
    if trimmed == "reminder" || trimmed == "reminder-soon" {
        let is_advance = trimmed == "reminder-soon";
        let cnt = count.unwrap_or(1).max(1);
        let msg = crate::reminder::format_reminder_bubble_text(Some(cnt));
        return emit_pet_reminder(app, cnt, msg, is_advance);
    }

    let payload = PetSignalPayload {
        signal: trimmed.clone(),
        count,
        message: None,
    };
    let _ = app.emit(EVENT_PET_SIGNAL, &payload);
    if matches!(
        trimmed.as_str(),
        "typing" | "note-added" | "note-completed" | "all-done"
    ) {
        pet_memory::record_reliable_activity(app);
    }

    // Route note-completed (+2) and all-done/celebrate (+5) strictly through in-memory `pet_rpg`
    // bond single source of truth (works identically in both in-window & desktop pet modes, 0 direct DB writes).
    let signal_bond_delta = match trimmed.as_str() {
        "note-completed" => 2,
        "all-done" | "celebrate" => 5,
        _ => 0,
    };
    let mirrored_after_signal = if signal_bond_delta > 0 {
        Some(pet_rpg::adjust_bond_in_memory(app, signal_bond_delta))
    } else {
        None
    };

    let maybe_dto = {
        let mut rt = engine()
            .inner
            .lock()
            .map_err(|e| format!("pet engine lock poisoned: {e}"))?;
        if let Some(mirrored) = mirrored_after_signal {
            rt.body.affection = mirrored;
        }
        if rt.apply_pet_signal(trimmed.as_str(), count, Instant::now()) {
            Some(rt.dto())
        } else {
            None
        }
    };

    if let Some(dto) = maybe_dto {
        engine().wake.notify_all();
        emit_state(app, &dto);
    }
    Ok(())
}

// ============================================================================
// Single Decoupled Event-Driven Controller Thread (0% Idle CPU via Condvar)
// ============================================================================

fn motion_frame_interval(
    activity: PetActivity,
    dragging: bool,
    sleeping: bool,
) -> Option<Duration> {
    // Hard performance redline: interactive motion strictly <= 30fps (33ms); zero 60fps loops!
    if dragging {
        return Some(Duration::from_millis(33));
    }
    match activity {
        PetActivity::Airborne { .. } | PetActivity::PlayingBall { .. } => {
            Some(Duration::from_millis(33))
        }
        PetActivity::Chasing { .. } => {
            if sleeping {
                Some(CHASING_SLEEP_POLL_INTERVAL)
            } else {
                Some(Duration::from_millis(33))
            }
        }
        PetActivity::Strolling { .. }
        | PetActivity::WalkToClimb { .. }
        | PetActivity::Climbing
        | PetActivity::Mantling
        | PetActivity::DodgeCorner { .. }
        | PetActivity::ApproachCursor { .. }
        | PetActivity::ApproachReminder { .. }
        | PetActivity::PlayingToy
        | PetActivity::PerformingSkit
        | PetActivity::TaxiCommute { .. } => Some(Duration::from_millis(33)),
        PetActivity::Idle
        | PetActivity::ScreenEdgePause { .. }
        | PetActivity::AlertThen { .. } => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PerchRefreshPlan {
    None,
    ZMemoOnly,
    All,
}

/// Decide the minimal window-enumeration scope needed for this controller tick.
/// - Strictly `None` when `Idle` on `Floor`, in `BottomStrip`, climbing screen outer edges, or
///   walking across the floor far from a window climb edge.
/// - `ZMemoOnly` when perched/climbing/mantling on ZMemo's own windows (zero external OS scan).
/// - `All` only when airborne or actively tracking/attaching to a third-party window.
fn plan_perch_window_refresh(
    activity: PetActivity,
    surface: PetSurface,
    screen_edge_climbing: bool,
    anchored_zmemo: bool,
    walk_to_climb_near_window: bool,
    force_perch_refresh: bool,
    zone_mode: PetDesktopZoneMode,
) -> PerchRefreshPlan {
    if zone_mode == PetDesktopZoneMode::BottomStrip {
        return PerchRefreshPlan::None;
    }
    match activity {
        PetActivity::Airborne { .. } => PerchRefreshPlan::All,
        PetActivity::Climbing => {
            if screen_edge_climbing {
                PerchRefreshPlan::None
            } else if anchored_zmemo {
                PerchRefreshPlan::ZMemoOnly
            } else {
                PerchRefreshPlan::All
            }
        }
        PetActivity::Mantling => {
            if anchored_zmemo {
                PerchRefreshPlan::ZMemoOnly
            } else {
                PerchRefreshPlan::All
            }
        }
        PetActivity::WalkToClimb { target, .. } => {
            if matches!(target.kind, ClimbTargetKind::WindowEdge { .. })
                && walk_to_climb_near_window
            {
                PerchRefreshPlan::All
            } else {
                PerchRefreshPlan::None
            }
        }
        _ => {
            if surface == PetSurface::WindowTop
                && (!matches!(activity, PetActivity::Idle) || force_perch_refresh)
            {
                if anchored_zmemo {
                    PerchRefreshPlan::ZMemoOnly
                } else {
                    PerchRefreshPlan::All
                }
            } else {
                PerchRefreshPlan::None
            }
        }
    }
}

/// Decide whether the controller tick should enumerate OS external windows upfront.
/// Strictly returns `false` when `Idle` on `Floor` (zero `CGWindowListCopyWindowInfo`/`EnumWindows`
/// while resting/sleeping/non-interactive); intentional climb autonomy enumerates on-demand.
#[cfg(test)]
fn should_enumerate_perch_windows(
    activity: PetActivity,
    surface: PetSurface,
    sleeping: bool,
    interactive_enabled: bool,
    force_perch_refresh: bool,
    zone_mode: PetDesktopZoneMode,
) -> bool {
    let _ = (sleeping, interactive_enabled);
    let near_window = matches!(
        activity,
        PetActivity::WalkToClimb {
            target: ClimbTarget {
                kind: ClimbTargetKind::WindowEdge { .. },
                ..
            },
            ..
        }
    );
    plan_perch_window_refresh(
        activity,
        surface,
        false,
        false,
        near_window,
        force_perch_refresh,
        zone_mode,
    ) == PerchRefreshPlan::All
}

/// Decide whether the controller tick should query foreground fullscreen geometry.
/// Always returns `false` when locked or when neither metrics nor event/nap/recheck requested it,
/// so deep sleep and late-night sleep perform zero fullscreen scans while fullscreen-interrupted
/// ordinary naps still recheck and resume cleanly.
fn should_run_fullscreen_check(
    screen_locked: bool,
    need_metrics_sample: bool,
    need_fullscreen_for_events: bool,
) -> bool {
    !screen_locked && (need_metrics_sample || need_fullscreen_for_events)
}

fn controller_loop(app: AppHandle, my_gen: u64) {
    let mut last_tick = Instant::now();
    let mut last_emit = Instant::now();
    let mut last_gait_speed = 0.0;
    let mut cached_monitors: Vec<MonitorRect> = collect_desktop_monitors(&app);
    if !cached_monitors.is_empty() {
        if let Ok(mut rt) = engine().inner.lock() {
            rt.update_cached_monitors(&cached_monitors);
        }
    }
    let mut monitors_refreshed_at = Instant::now();
    let mut cached_zmemo: Vec<ExternalWindowRect> = Vec::new();
    let mut cached_all_windows: Vec<ExternalWindowRect> = Vec::new();
    let mut perches_refreshed_at = Instant::now()
        .checked_sub(Duration::from_secs(10))
        .unwrap_or_else(Instant::now);
    let mut last_lock_check_at = Instant::now()
        .checked_sub(LOCK_CHECK_INTERVAL)
        .unwrap_or_else(Instant::now);
    let mut screen_locked = false;
    let mut last_fullscreen_check_at = Instant::now()
        .checked_sub(FULLSCREEN_CHECK_INTERVAL)
        .unwrap_or_else(Instant::now);
    let mut fullscreen_active = false;

    loop {
        let mut pomodoro_due_check = false;
        let mut expedition_due_check = false;
        let mut hook_refresh_due = false;
        let mut display_change_due = false;
        let (
            activity,
            dragging,
            surface,
            is_sleeping,
            zone_mode,
            screen_edge_climbing,
            anchored_zmemo,
            walk_to_climb_near_window,
            wait_duration,
            need_cursor_for_idle,
            need_cursor_for_mouse_charge,
            need_cursor_for_toy_or_skit,
            need_metrics_sample,
            need_fullscreen_for_events,
            force_perch_refresh,
        ) = {
            let mut rt = match engine().inner.lock() {
                Ok(g) => g,
                Err(_) => return,
            };
            if !rt.active || rt.generation != my_gen {
                return;
            }
            if rt.display_change_pending {
                rt.display_change_pending = false;
                display_change_due = true;
            }

            // Hidden focus mode: park indefinitely on Condvar (0% CPU, 0% GPU) until woken!
            if rt.focus_mode == PetFocusMode::Hidden {
                let hidden_now = Instant::now();
                rt.sedentary_tracker.note_resting(hidden_now);
                rt.defer_system_paused_deadlines(hidden_now);
                drop(engine().wake.wait(rt));
                last_tick = Instant::now();
                continue;
            }

            let now = Instant::now();
            let now_wall_ms = crate::db::now_ms();
            let mut expired_emit = false;

            // Check Pomodoro & Expedition deadlines outside the engine mutex right after lock release
            if rt.body.pomodoro_active
                && rt.body.pomodoro_ends_at_ms > 0
                && now_wall_ms >= rt.body.pomodoro_ends_at_ms
            {
                pomodoro_due_check = true;
            }
            if rt.body.expedition_active
                && rt.expedition_ends_at_ms > 0
                && now_wall_ms >= rt.expedition_ends_at_ms
            {
                expedition_due_check = true;
            }
            let (hook_changed, next_hook_change_ms) = pet_hook::peek_pet_hook_change(
                &rt.body.hook_state,
                &rt.body.hook_summary,
                now_wall_ms,
            );
            if hook_changed {
                hook_refresh_due = true;
            }

            // Off-work away mode: park silently on Condvar (0 periodic idle wakeups),
            // waking ONLY for explicit user actions or active Pomodoro / Expedition / Hook deadlines.
            if rt.off_work_away {
                rt.sedentary_tracker.note_resting(now);
                rt.defer_system_paused_deadlines(now);
                if pomodoro_due_check || expedition_due_check || hook_refresh_due {
                    drop(rt);
                    if pomodoro_due_check || expedition_due_check {
                        let _ = pet_rpg::check_pomodoro_completion(&app);
                    }
                    if hook_refresh_due {
                        let (next_state, next_summary) =
                            pet_hook::refresh_lazy_on_pet_wake(&app);
                        sync_hook_status_to_pet(&app, next_state, next_summary, false);
                    }
                    last_tick = Instant::now();
                    continue;
                }
                if let Some(dur) = rt.off_work_away_wait_timeout(now_wall_ms, next_hook_change_ms)
                {
                    drop(engine().wake.wait_timeout(rt, dur));
                } else {
                    drop(engine().wake.wait(rt));
                }
                last_tick = Instant::now();
                continue;
            }

            // Detect OS sleep/wake jumps (> 2 min wall-clock gap) so meals expire & life checks catch up cleanly.
            let wall_gap_ms = now_wall_ms.saturating_sub(rt.last_wall_ms);
            if wall_gap_ms > 120_000 {
                rt.last_cursor_pos = None;
                rt.last_charge_cursor_pos = None;
                rt.next_life_check_at = now;
                if wall_gap_ms >= 10 * 60 * 1000 {
                    rt.sedentary_tracker.reset_active_session();
                }
            }
            rt.last_wall_ms = now_wall_ms;

            if let Some(until) = rt.meal_eating_until {
                if now >= until {
                    rt.clear_meal_bowl();
                    expired_emit = true;
                }
            }
            if let Some(exp_ms) = rt.meal_wait_expires_at_ms {
                if rt.is_meal_waiting() && now_wall_ms >= exp_ms {
                    // Gently stow the bowl after ~20 min waiting — zero guilt, zero penalty.
                    rt.clear_meal_bowl();
                    if rt.activity == PetActivity::Idle && !rt.dragging {
                        rt.settle_to_rest(now, current_local_hour(), RestSettleKind::Natural);
                        let delay = rt.next_autonomy_delay();
                        rt.next_autonomy_at = now + delay;
                    }
                    expired_emit = true;
                }
            }

            if let Some(exp) = rt.micro_event_expires_at {
                if now >= exp && rt.clear_active_micro_event() {
                    expired_emit = true;
                }
            }

            if let Some(t) = rt.bubble_clear_at {
                if now >= t {
                    rt.bubble_clear_at = None;
                    rt.body.bubble_text = None;
                    rt.body.bubble_kind = "chat".to_string();
                    expired_emit = true;
                }
            }
            if let Some(t) = rt.scene_badge_clear_at {
                if now >= t {
                    rt.scene_badge_clear_at = None;
                    if !matches!(rt.activity, PetActivity::PerformingSkit) {
                        rt.body.scene_badge = None;
                    }
                    expired_emit = true;
                }
            }
            if let Some(t) = rt.pose_reset_at {
                if now >= t {
                    rt.pose_reset_at = None;
                    rt.body.typing_pace = "normal".to_string();
                    if rt.activity == PetActivity::Idle && !rt.dragging {
                        let kind = rt.pending_reset_kind;
                        rt.pending_reset_kind = RestSettleKind::Preserve;
                        rt.settle_to_rest(now, current_local_hour(), kind);
                        expired_emit = true;
                    }
                }
            }
            if expired_emit {
                let dto = rt.dto();
                drop(rt);
                emit_state(&app, &dto);
                last_emit = Instant::now();
                continue;
            }

            if rt.dragging {
                // Rust-driven 60fps cross-screen drag tracking + pendulum physics!
                (
                    rt.activity,
                    true,
                    rt.body.surface,
                    rt.body.sleeping,
                    rt.zone_mode,
                    false,
                    false,
                    false,
                    motion_frame_interval(rt.activity, true, rt.body.sleeping),
                    false,
                    false,
                    false,
                    false,
                    false,
                    false,
                )
            } else {
                let mut need_cursor_for_idle = false;
                let mut need_cursor_for_mouse_charge = false;
                let mut need_metrics_sample = false;
                let mut need_fullscreen_for_events = false;
                let mut force_perch_refresh = false;
                let system_paused = screen_locked
                    || fullscreen_active
                    || rt.focus_mode == PetFocusMode::Hidden
                    || rt.off_work_away
                    || rt.menu_open;
                let sleep_paused = rt.deep_sleep_active || rt.body.sleeping;
                let sampling_paused = system_paused || sleep_paused;
                let mouse_charge_eligible = rt.rpg_enabled && !sampling_paused;
                let metrics_eligible = rt.system_metrics_enabled && !sampling_paused;
                let wait = match rt.activity {
                    PetActivity::Airborne { .. }
                    | PetActivity::PlayingBall { .. }
                    | PetActivity::PlayingToy
                    | PetActivity::PerformingSkit
                    | PetActivity::TaxiCommute { .. }
                    | PetActivity::Strolling { .. }
                    | PetActivity::WalkToClimb { .. }
                    | PetActivity::Climbing
                    | PetActivity::Mantling
                    | PetActivity::DodgeCorner { .. }
                    | PetActivity::Chasing { .. }
                    | PetActivity::ApproachCursor { .. }
                    | PetActivity::ApproachReminder { .. } => {
                        if mouse_charge_eligible && now >= rt.next_mouse_sample_at {
                            need_cursor_for_mouse_charge = true;
                        }
                        if metrics_eligible && now >= rt.next_metrics_sample_at {
                            need_metrics_sample = true;
                        }
                        motion_frame_interval(rt.activity, false, rt.body.sleeping)
                    }
                    PetActivity::ScreenEdgePause { until } | PetActivity::AlertThen { until, .. } => {
                        if until > now {
                            let dur = until.saturating_duration_since(now);
                            drop(engine().wake.wait_timeout(rt, dur));
                            last_tick = Instant::now();
                            continue;
                        }
                        None
                    }
                    PetActivity::Idle => {
                        // Distinguish system-pause (hidden/locked/fullscreen) from ordinary nap/deep-sleep:
                        // - During system-pause, defer sampling + autonomy deadlines so loop never spins.
                        // - During nap/deep-sleep, ONLY defer sampling timers so NapSleep wakes on schedule!
                        if system_paused {
                            rt.defer_system_paused_deadlines(now);
                        } else if sleep_paused {
                            rt.defer_sampling_deadlines(now);
                        }
                        // Compute earliest future deadline across all idle timers (0% CPU between wakes).
                        // Interaction off: only the monitor safety check remains, so the loop sleeps long.
                        let local_hour = current_local_hour();
                        let behaviors_on = rt.interactive_enabled;
                        let mut next_wake = if behaviors_on {
                            rt.next_autonomy_at
                                .min(rt.next_care_at)
                                .min(rt.next_monitor_check_at)
                                .min(rt.next_life_check_at)
                        } else {
                            rt.next_monitor_check_at
                        };
                        if rt.should_recheck_fullscreen_when_idle(
                            fullscreen_active,
                            screen_locked,
                            local_hour,
                        ) {
                            let fs_recheck = last_fullscreen_check_at + FULLSCREEN_CHECK_INTERVAL;
                            if fs_recheck <= now {
                                need_fullscreen_for_events = true;
                                if rt.body.sleeping {
                                    need_cursor_for_idle = true;
                                }
                            }
                            next_wake = next_wake.min(fs_recheck);
                        }
                        if rt.body.pomodoro_active && rt.body.pomodoro_ends_at_ms > 0 {
                            let rem_ms =
                                rt.body.pomodoro_ends_at_ms.saturating_sub(now_wall_ms).max(0)
                                    as u64;
                            next_wake = next_wake.min(now + Duration::from_millis(rem_ms));
                        }
                        if rt.body.expedition_active && rt.expedition_ends_at_ms > 0 {
                            let rem_ms =
                                rt.expedition_ends_at_ms.saturating_sub(now_wall_ms).max(0) as u64;
                            next_wake = next_wake.min(now + Duration::from_millis(rem_ms));
                        }
                        if let Some(hook_change_ms) = next_hook_change_ms {
                            let rem_ms = hook_change_ms.saturating_sub(now_wall_ms).max(0) as u64;
                            next_wake = next_wake.min(now + Duration::from_millis(rem_ms));
                        }
                        if mouse_charge_eligible {
                            if now >= rt.next_mouse_sample_at {
                                need_cursor_for_mouse_charge = true;
                            }
                            next_wake = next_wake.min(rt.next_mouse_sample_at);
                        }
                        if metrics_eligible {
                            if now >= rt.next_metrics_sample_at {
                                need_metrics_sample = true;
                            }
                            next_wake = next_wake.min(rt.next_metrics_sample_at);
                        }
                        if behaviors_on && rt.focus_mode == PetFocusMode::Normal && !sampling_paused {
                            if let Some(micro_due) = rt.next_micro_event_at {
                                if now >= micro_due {
                                    need_fullscreen_for_events = true;
                                }
                                next_wake = next_wake.min(micro_due);
                            }
                        }
                        if rt.sedentary_minutes > 0 && !sampling_paused {
                            if let Some(sed_due) =
                                rt.sedentary_tracker.next_due_at(now, rt.sedentary_minutes)
                            {
                                if now >= sed_due {
                                    need_fullscreen_for_events = true;
                                }
                                next_wake = next_wake.min(sed_due);
                            }
                        }
                        if behaviors_on
                            && !sampling_paused
                            && (now >= rt.next_autonomy_at || now >= rt.next_life_check_at)
                        {
                            need_cursor_for_idle = true;
                            need_fullscreen_for_events = true;
                        }
                        // Waking from an ordinary daytime nap: refresh cursor presence & fullscreen BEFORE
                        // `evaluate_deep_idle_sleep` runs so active desktop mouse motion prevents sleep-death.
                        if rt.should_refresh_on_nap_wake(now, system_paused, local_hour) {
                            need_cursor_for_idle = true;
                            need_fullscreen_for_events = true;
                        }
                        // Balanced daytime deep sleep: lightweight 30s O(1) cursor probe (ZERO window
                        // enumeration, ZERO fullscreen scan, ZERO disk writes) to wake smoothly on desk return.
                        if rt.should_probe_cursor_in_deep_sleep(system_paused, local_hour) {
                            if now >= rt.next_deep_sleep_cursor_probe_at {
                                need_cursor_for_idle = true;
                                rt.next_deep_sleep_cursor_probe_at =
                                    now + DEEP_SLEEP_CURSOR_PROBE_INTERVAL;
                            }
                            next_wake = next_wake.min(rt.next_deep_sleep_cursor_probe_at);
                        }
                        if let Some(t) = rt.micro_event_expires_at {
                            next_wake = next_wake.min(t);
                        }
                        if let Some(t) = rt.bubble_clear_at {
                            next_wake = next_wake.min(t);
                        }
                        if let Some(t) = rt.scene_badge_clear_at {
                            next_wake = next_wake.min(t);
                        }
                        if let Some(t) = rt.pose_reset_at {
                            next_wake = next_wake.min(t);
                        }
                        if let Some(t) = rt.meal_eating_until {
                            next_wake = next_wake.min(t);
                        }
                        if let Some(exp_ms) = rt.meal_wait_expires_at_ms {
                            let rem_ms = exp_ms.saturating_sub(now_wall_ms).max(0) as u64;
                            next_wake = next_wake.min(now + Duration::from_millis(rem_ms));
                        }
                        if rt.pending_reminder.is_some()
                            && !rt.is_busy_for_reminder()
                            && !rt.menu_open
                        {
                            next_wake = now;
                        }
                        if rt.can_rotate_rest_pose_at(now) {
                            if let Some(t) = rt.next_rest_pose_at {
                                next_wake = next_wake.min(t);
                            }
                        }
                        if let Some(t) = rt.next_mischief_deadline() {
                            if now >= t && !sampling_paused {
                                need_cursor_for_idle = true;
                            }
                            next_wake = next_wake.min(t);
                        }
                        if rt.body.surface == PetSurface::WindowTop && !rt.menu_open {
                            if now >= rt.next_window_check_at {
                                force_perch_refresh = true;
                            }
                            next_wake = next_wake.min(rt.next_window_check_at);
                        }
                        if !pomodoro_due_check
                            && !expedition_due_check
                            && !hook_refresh_due
                            && !display_change_due
                            && !need_fullscreen_for_events
                            && !need_cursor_for_idle
                            && next_wake > now
                        {
                            let dur = next_wake.saturating_duration_since(now);
                            drop(engine().wake.wait_timeout(rt, dur));
                            last_tick = Instant::now();
                            continue;
                        }
                        None
                    }
                };

                let screen_edge_climbing = rt.body.screen_edge_climb.is_some();
                let anchored_zmemo = rt.body.anchored_zmemo_type().is_some()
                    || rt
                        .body
                        .mantle
                        .map(|m| m.window.zmemo_type.is_some())
                        .unwrap_or(false);
                let walk_to_climb_near_window = match rt.activity {
                    PetActivity::WalkToClimb { target, .. }
                        if matches!(target.kind, ClimbTargetKind::WindowEdge { .. }) =>
                    {
                        let scale = rt.body.current_scale.clamp(0.5, 4.0);
                        (rt.body.x - target.approach_x).abs() <= 48.0 * scale
                    }
                    _ => false,
                };

                let need_cursor_for_toy_or_skit = rt.active_toy_or_skit_needs_cursor();

                (
                    rt.activity,
                    false,
                    rt.body.surface,
                    rt.body.sleeping,
                    rt.zone_mode,
                    screen_edge_climbing,
                    anchored_zmemo,
                    walk_to_climb_near_window,
                    wait,
                    need_cursor_for_idle,
                    need_cursor_for_mouse_charge,
                    need_cursor_for_toy_or_skit,
                    need_metrics_sample,
                    need_fullscreen_for_events,
                    force_perch_refresh,
                )
            }
        };

        if pomodoro_due_check || expedition_due_check {
            let _ = pet_rpg::check_pomodoro_completion(&app);
        }
        if hook_refresh_due {
            let (next_state, next_summary) = pet_hook::refresh_lazy_on_pet_wake(&app);
            sync_hook_status_to_pet(&app, next_state, next_summary, false);
        }

        // Zero-permission OS lock-screen check (at most once per 5s when not actively dragging).
        let mut resumed_from_lock = false;
        if !dragging && Instant::now().saturating_duration_since(last_lock_check_at) >= LOCK_CHECK_INTERVAL {
            last_lock_check_at = Instant::now();
            let prev_locked = screen_locked;
            screen_locked = platform::is_screen_locked();
            if prev_locked && !screen_locked {
                resumed_from_lock = true;
            }
        }
        if screen_locked && !dragging {
            pet_toy_window::sync_native_toy(&app, None);
            let cleared_dto = {
                let mut guard = match engine().inner.lock() {
                    Ok(g) => g,
                    Err(_) => return,
                };
                if !guard.active || guard.generation != my_gen {
                    return;
                }
                let lock_now = Instant::now();
                let dto = guard.cleanup_on_screen_lock(lock_now, current_local_hour());
                if dto.is_none() {
                    drop(engine().wake.wait_timeout(guard, LOCK_CHECK_INTERVAL));
                }
                dto
            };
            if let Some(dto) = cleared_dto {
                emit_state(&app, &dto);
                last_emit = Instant::now();
                let guard = match engine().inner.lock() {
                    Ok(g) => g,
                    Err(_) => return,
                };
                if !guard.active || guard.generation != my_gen {
                    return;
                }
                drop(engine().wake.wait_timeout(guard, LOCK_CHECK_INTERVAL));
            }
            last_tick = Instant::now();
            continue;
        }

        // Frame pacing via interruptible Condvar wait
        if let Some(frame_dur) = wait_duration {
            let guard = match engine().inner.lock() {
                Ok(g) => g,
                Err(_) => return,
            };
            if !guard.active || guard.generation != my_gen {
                return;
            }
            drop(engine().wake.wait_timeout(guard, frame_dur));
        }

        let now = Instant::now();
        let dt = now.duration_since(last_tick).as_secs_f64().clamp(0.008, 0.05);
        last_tick = now;

        // Skip monitor enumeration while sleeping next to a stationary cursor in chasing mode,
        // unless a display hotplug/arrangement notification just arrived.
        let chasing_asleep = matches!(activity, PetActivity::Chasing { .. }) && is_sleeping;
        if display_change_due
            || (!chasing_asleep
                && (cached_monitors.is_empty()
                    || now.duration_since(monitors_refreshed_at) >= Duration::from_millis(2500)))
        {
            let fresh = collect_desktop_monitors(&app);
            if !fresh.is_empty() {
                cached_monitors = fresh;
                if let Ok(mut rt) = engine().inner.lock() {
                    rt.update_cached_monitors(&cached_monitors);
                }
            }
            monitors_refreshed_at = now;
        }
        if display_change_due {
            let menu_was_open = engine()
                .inner
                .lock()
                .map(|rt| rt.menu_open)
                .unwrap_or(false);
            if menu_was_open {
                close_menu_window_if_open(&app, &cached_monitors);
                let _ = app.emit_to(DESKTOP_PET_LABEL, pet_input::EVENT_PET_MENU_DISMISS, ());
            }
        }

        // Dedicated 60fps cross-screen dragging branch
        if dragging {
            let mouse_down = platform::is_primary_mouse_button_down();
            let cursor = platform::get_cursor_logical_position();

            // Auto-finish drag if user released the mouse button outside the transparent WebView!
            let should_auto_release = if matches!(mouse_down, Some(false)) {
                engine()
                    .inner
                    .lock()
                    .ok()
                    .and_then(|rt| rt.drag_started_at)
                    .map(|t| now.saturating_duration_since(t) >= Duration::from_millis(120))
                    .unwrap_or(true)
            } else {
                false
            };

            if should_auto_release {
                let all_wins = if zone_mode == PetDesktopZoneMode::BottomStrip {
                    Vec::new()
                } else {
                    let (_zm, all) = collect_all_perch_windows(&app);
                    all
                };
                let finished = {
                    let mut rt = match engine().inner.lock() {
                        Ok(g) => g,
                        Err(_) => return,
                    };
                    if rt.dragging && rt.active && rt.generation == my_gen {
                        Some(finish_drag_inner(&mut rt, &cached_monitors, &all_wins, now))
                    } else {
                        None
                    }
                };
                if let Some((dto, snap_pos)) = finished {
                    if let Some(win) = app.get_webview_window(DESKTOP_PET_LABEL) {
                        if let Some((x, y, win_size, cur_scale)) = snap_pos {
                            move_pet_window(&win, &cached_monitors, x, y, win_size, cur_scale);
                        }
                        pet_input::resume_after_drag(&win);
                    }
                    emit_state(&app, &dto);
                    last_emit = Instant::now();
                }
                continue;
            }

            if let Some(cur) = cursor {
                let drag_step = {
                    let mut rt = match engine().inner.lock() {
                        Ok(g) => g,
                        Err(_) => return,
                    };
                    if !rt.active || rt.generation != my_gen || !rt.dragging {
                        None
                    } else {
                        #[cfg(target_os = "macos")]
                        let anchor_scale = 1.0;
                        #[cfg(not(target_os = "macos"))]
                        let anchor_scale = resolve_drag_anchor_scale(
                            &cached_monitors,
                            cur,
                            rt.drag_anchor,
                            rt.body.window_size,
                            rt.body.current_scale,
                        );
                        step_active_drag(&mut rt, cur, anchor_scale, now)
                            .map(|(nx, ny, win_size, maybe_emit)| (nx, ny, win_size, anchor_scale, maybe_emit))
                    }
                };
                if let Some((nx, ny, win_size, resolved_scale, maybe_emit)) = drag_step {
                    if let Some(win) = app.get_webview_window(DESKTOP_PET_LABEL) {
                        move_pet_window_with_exact_scale(&win, nx, ny, win_size, resolved_scale);
                    }
                    if let Some(dto) = maybe_emit {
                        emit_state(&app, &dto);
                        last_emit = Instant::now();
                    }
                }
            }
            continue;
        }

        // Cached external/ZMemo window enumeration — ZERO external OS calls when Idle on Floor,
        // BottomStrip, climbing screen edges, walking far from a climb edge, or anchored on ZMemo!
        let perch_plan = plan_perch_window_refresh(
            activity,
            surface,
            screen_edge_climbing,
            anchored_zmemo,
            walk_to_climb_near_window,
            force_perch_refresh,
            zone_mode,
        );
        if perch_plan != PerchRefreshPlan::None
            && (force_perch_refresh
                || now.duration_since(perches_refreshed_at) >= Duration::from_millis(250))
        {
            match perch_plan {
                PerchRefreshPlan::All => {
                    let (zm, all) = collect_all_perch_windows(&app);
                    cached_zmemo = zm;
                    cached_all_windows = all;
                }
                PerchRefreshPlan::ZMemoOnly => {
                    let zm = collect_zmemo_perch_windows(&app);
                    cached_zmemo = zm.clone();
                    cached_all_windows = zm;
                }
                PerchRefreshPlan::None => {}
            }
            perches_refreshed_at = now;
        }

        // Check foreground fullscreen on-demand BEFORE sampling metrics or firing micro-events.
        // Always delegate to `platform::is_foreground_fullscreen_with_max_age` so macOS and
        // Windows use consistent foreground-only detection (never treating any background window
        // in `cached_all_windows` as foreground fullscreen, and adding zero extra polling!).
        let prev_fullscreen = fullscreen_active;
        let mut checked_fullscreen_this_tick = false;
        if should_run_fullscreen_check(
            screen_locked,
            need_metrics_sample,
            need_fullscreen_for_events,
        ) {
            // Force a fresh geometry scan for 15s paused-in-fullscreen rechecks, 15s metrics
            // samples, and 35-90m micro-events so same-PID same-Space borderless fullscreen
            // toggles are always caught!
            fullscreen_active = platform::is_foreground_fullscreen_with_max_age(
                &cached_monitors,
                Some(Duration::ZERO),
            );
            last_fullscreen_check_at = now;
            checked_fullscreen_this_tick = true;
        }
        let is_fullscreen_now = fullscreen_active;
        let resumed_from_fullscreen = prev_fullscreen && !fullscreen_active;

        let cursor = if matches!(
            activity,
            PetActivity::Chasing { .. } | PetActivity::ApproachCursor { .. }
        ) || need_cursor_for_toy_or_skit
            || (!is_fullscreen_now
                && !screen_locked
                && (need_cursor_for_idle || need_cursor_for_mouse_charge))
        {
            platform::get_cursor_logical_position()
        } else {
            None
        };

        let mut moved_to: Option<(f64, f64, f64, f64)> = None;
        let mut emit_dto: Option<DesktopPetStateDto> = None;
        let mut reward_bond_delta: i64 = 0;
        let mut extra_chase_sleep = false;
        let mut cursor_moved_for_memory = false;
        let mut pending_mouse_charge_points: i64 = 0;
        let mut life_poll_request: Option<(String, bool, bool)> = None;
        let mut deferred_zmemo_jump = false;
        let mut deferred_climb_autonomy = false;
        let mut hide_for_off_work = false;
        let has_active_reminder = crate::reminder::has_active_reminders();
        let metrics_snapshot = if need_metrics_sample && !is_fullscreen_now && !screen_locked {
            Some(platform::sample_system_metrics())
        } else {
            None
        };

        {
            let mut rt = match engine().inner.lock() {
                Ok(g) => g,
                Err(_) => return,
            };
            if !rt.active || rt.generation != my_gen || rt.dragging {
                continue;
            }

            if resumed_from_lock || resumed_from_fullscreen {
                rt.reschedule_on_resume(now);
            }
            if is_fullscreen_now || screen_locked {
                rt.defer_system_paused_deadlines(now);
                if matches!(
                    rt.activity,
                    PetActivity::PlayingBall { .. }
                        | PetActivity::PlayingToy
                        | PetActivity::PerformingSkit
                ) || rt.body.ball_active
                    || rt.body.active_toy.is_some()
                    || rt.body.skit_prop.is_some()
                {
                    rt.clear_toy_and_skit();
                    rt.body.ball_active = false;
                    rt.body.vx = 0.0;
                    if matches!(rt.activity, PetActivity::PlayingBall { .. }) {
                        rt.activity = PetActivity::Idle;
                    }
                    if rt.activity == PetActivity::Idle {
                        rt.settle_to_rest(now, current_local_hour(), RestSettleKind::Preserve);
                    }
                    emit_dto = Some(rt.dto());
                }
            }

            if need_metrics_sample {
                rt.next_metrics_sample_at = now + SYSTEM_METRICS_SAMPLE_INTERVAL;
            }
            if let Some(snap) = metrics_snapshot {
                if rt.evaluate_system_metrics(
                    now,
                    snap,
                    is_fullscreen_now,
                    screen_locked,
                    has_active_reminder,
                ) {
                    emit_dto = Some(rt.dto());
                }
            }
            if rt.evaluate_sedentary(now, is_fullscreen_now, screen_locked, has_active_reminder) {
                emit_dto = Some(rt.dto());
            }

            #[cfg(target_os = "macos")]
            let cursor_scale = 1.0;
            #[cfg(not(target_os = "macos"))]
            let cursor_scale = cursor
                .filter(|_| !cached_monitors.is_empty())
                .map(|pos| monitor_scale_at(&cached_monitors, pos.0, pos.1).clamp(0.5, 4.0))
                .unwrap_or_else(|| rt.body.current_scale.clamp(0.5, 4.0));

            if rt.update_cursor_presence_scaled(cursor, cursor_scale, now) {
                cursor_moved_for_memory = true;
                if rt.wake_from_deep_sleep_on_cursor_return(now, current_local_hour()) {
                    emit_dto = Some(rt.dto());
                }
            }

            // Adaptive zero-permission mouse charge (2s -> 5s -> 10s backoff; stationary mouse
            // backs off without touching fullscreen/window APIs; moving mouse verifies O(1)
            // cached fullscreen outside the lock before awarding charge).
            if need_cursor_for_mouse_charge && now >= rt.next_mouse_sample_at {
                if rt.rpg_enabled
                    && !rt.deep_sleep_active
                    && !rt.body.sleeping
                    && rt.focus_mode != PetFocusMode::Hidden
                    && !is_fullscreen_now
                    && !screen_locked
                {
                    let min_charge_dist = scaled_mouse_charge_distance(cursor_scale);
                    let moved = match (rt.last_charge_cursor_pos, cursor) {
                        (Some(prev), Some(cur)) => {
                            (cur.0 - prev.0).hypot(cur.1 - prev.1) >= min_charge_dist
                        }
                        _ => false,
                    };
                    if cursor.is_some() {
                        rt.last_charge_cursor_pos = cursor;
                    }
                    if moved {
                        pending_mouse_charge_points = MOUSE_CHARGE_POINTS_PER_TICK;
                        rt.mouse_sample_interval_secs = 2;
                    } else {
                        rt.mouse_sample_interval_secs = match rt.mouse_sample_interval_secs {
                            0..=2 => 5,
                            _ => 10,
                        };
                    }
                    rt.next_mouse_sample_at =
                        now + Duration::from_secs(rt.mouse_sample_interval_secs);
                } else {
                    rt.last_charge_cursor_pos = None;
                    rt.next_mouse_sample_at = now + FULLSCREEN_CHECK_INTERVAL;
                }
            }

            // Monitor unplug / layout change recovery: never leave pet stranded off-screen!
            if display_change_due || now >= rt.next_monitor_check_at || matches!(activity, PetActivity::Idle) {
                if display_change_due
                    && matches!(
                        rt.body.surface,
                        PetSurface::ClimbLeft | PetSurface::ClimbRight
                    )
                    && rt.body.screen_edge_climb.is_some()
                    && validate_supporting_surface(&mut rt.body, &cached_monitors, &cached_all_windows)
                {
                    rt.activity = PetActivity::Airborne {
                        allow_wall_catch: false,
                    };
                    emit_dto = Some(rt.dto());
                }
                if !rt.menu_open && ensure_pet_on_visible_monitors(&mut rt.body, &cached_monitors) {
                    if rt.body.surface == PetSurface::Air
                        && !matches!(rt.activity, PetActivity::Chasing { .. })
                    {
                        rt.activity = PetActivity::Airborne {
                            allow_wall_catch: false,
                        };
                    }
                    moved_to = Some((rt.body.x, rt.body.y, rt.body.window_size, rt.body.current_scale));
                    emit_dto = Some(rt.dto());
                }
                if now >= rt.next_monitor_check_at {
                    let check_secs =
                        if rt.deep_sleep_active || rt.body.sleeping || !rt.interactive_enabled {
                            60
                        } else {
                            10
                        };
                    rt.next_monitor_check_at = now + Duration::from_secs(check_secs);
                }
            }

            let prev_x = rt.body.x;
            let prev_y = rt.body.y;
            let prev_pose = rt.body.pose.clone();
            let prev_anim = rt.body.anim.clone();
            let prev_surface = rt.body.surface;
            let prev_facing = rt.body.facing;
            let prev_zmemo = rt.body.anchored_zmemo_type();
            let prev_toy = rt.body.active_toy.clone();
            let prev_scene_badge = rt.body.scene_badge.clone();
            let prev_skit_prop = rt.body.skit_prop.clone();

            match rt.activity {
                PetActivity::Airborne { allow_wall_catch } => {
                    // Smoothly damp any lingering pendulum tilt while airborne
                    rt.body.drag_tilt_deg *= 0.85_f64.powf(dt * 60.0);
                    if rt.body.drag_tilt_deg.abs() < 0.25 {
                        rt.body.drag_tilt_deg = 0.0;
                    }
                    rt.body.drag_tilt_vel = 0.0;

                    let air_windows: &[ExternalWindowRect] =
                        if rt.zone_mode == PetDesktopZoneMode::BottomStrip {
                            &[]
                        } else {
                            &cached_all_windows
                        };
                    let landed = step_air(&mut rt.body, dt, &cached_monitors, air_windows);
                    moved_to = Some((rt.body.x, rt.body.y, rt.body.window_size, rt.body.current_scale));
                    if landed {
                        rt.body.drag_tilt_deg = 0.0;
                        rt.activity = PetActivity::Idle;
                        let delay = rt.next_autonomy_delay();
                        rt.next_autonomy_at = now + delay;
                        rt.next_window_check_at = now + WINDOW_TOP_CHECK_INTERVAL;
                        if rt.zone_mode == PetDesktopZoneMode::BottomStrip
                            && rt.ensure_inside_bottom_strip_smooth(now, &cached_monitors)
                        {
                            // Smoothly walk back into bottom strip after landing outside
                        } else if rt.mischief_stage == 1 {
                            rt.body.pose = "worried".to_string();
                            rt.body.anim = "pout".to_string();
                            rt.pose_reset_at = None;
                        } else {
                            let recover_ms = (520.0 + rt.body.landing_impact * 260.0) as u64;
                            rt.pose_reset_at = Some(now + Duration::from_millis(recover_ms));
                            // Interaction off: land back into the last rest pose instead of a random one.
                            rt.pending_reset_kind = if rt.interactive_enabled {
                                RestSettleKind::Natural
                            } else {
                                RestSettleKind::Preserve
                            };
                        }
                        emit_dto = Some(rt.dto());
                    } else if allow_wall_catch
                        && rt.zone_mode == PetDesktopZoneMode::Free
                        && try_air_wall_catch(&mut rt.body, &cached_monitors, &cached_all_windows)
                    {
                        // Shimeji-inspired mid-air wall catch!
                        rt.body.drag_tilt_deg = 0.0;
                        rt.activity = PetActivity::Climbing;
                        moved_to = Some((rt.body.x, rt.body.y, rt.body.window_size, rt.body.current_scale));
                        emit_dto = Some(rt.dto());
                    }
                }
                PetActivity::Strolling { until } => {
                    let braking = now + Duration::from_millis(260) >= until;
                    let in_strip = rt.zone_mode == PetDesktopZoneMode::BottomStrip;
                    let strip_width_pct = rt.strip_width_pct;
                    let strip_align = rt.strip_align;
                    let hit = if in_strip {
                        step_bottom_strip_walk_with_braking(
                            &mut rt.body,
                            dt,
                            &cached_monitors,
                            strip_width_pct,
                            strip_align,
                            braking,
                        )
                    } else {
                        match rt.body.surface {
                            PetSurface::WindowTop => step_window_top_walk_with_braking(
                                &mut rt.body,
                                dt,
                                &cached_monitors,
                                &cached_all_windows,
                                braking,
                            ),
                            _ => step_floor_walk_with_braking(
                                &mut rt.body,
                                dt,
                                &cached_monitors,
                                braking,
                            ),
                        }
                    };
                    moved_to = Some((rt.body.x, rt.body.y, rt.body.window_size, rt.body.current_scale));

                    if rt.body.surface == PetSurface::Air {
                        rt.activity = PetActivity::Airborne {
                            allow_wall_catch: false,
                        };
                        emit_dto = Some(rt.dto());
                    } else if now >= until {
                        rt.body.vx = 0.0;
                        rt.activity = PetActivity::Idle;
                        rt.settle_to_rest(now, current_local_hour(), RestSettleKind::AfterMove);
                        let delay = rt.next_autonomy_delay();
                        rt.next_autonomy_at = now + delay;
                        rt.next_window_check_at = now + WINDOW_TOP_CHECK_INTERVAL;
                        emit_dto = Some(rt.dto());
                    } else if !in_strip && hit && rt.body.surface == PetSurface::WindowTop {
                        // Reached corner of a perched window -> sometimes climb smoothly DOWN!
                        if rt.next_rand() % 3 == 0
                            && try_start_window_climb_down(
                                &mut rt.body,
                                &cached_monitors,
                                &cached_all_windows,
                            )
                        {
                            rt.activity = PetActivity::Mantling;
                            emit_dto = Some(rt.dto());
                        }
                    } else if !in_strip && hit && rt.body.surface == PetSurface::Floor {
                        let roll = rt.next_rand() % 4;
                        if roll == 0
                            && try_attach_window_climb(
                                &mut rt.body,
                                &cached_monitors,
                                &cached_all_windows,
                                28.0,
                                true,
                            )
                        {
                            rt.activity = PetActivity::Climbing;
                            moved_to = Some((rt.body.x, rt.body.y, rt.body.window_size, rt.body.current_scale));
                            emit_dto = Some(rt.dto());
                        }
                    }
                }
                PetActivity::WalkToClimb { target, until } => {
                    if now >= until {
                        rt.body.vx = 0.0;
                        rt.activity = PetActivity::Idle;
                        rt.settle_to_rest(now, current_local_hour(), RestSettleKind::AfterMove);
                        emit_dto = Some(rt.dto());
                    } else if rt.body.surface == PetSurface::Air {
                        rt.activity = PetActivity::Airborne {
                            allow_wall_catch: true,
                        };
                        emit_dto = Some(rt.dto());
                    } else {
                        match step_walk_toward_x(
                            &mut rt.body,
                            target.approach_x,
                            dt,
                            &cached_monitors,
                            14.0,
                        ) {
                            WalkTowardStatus::Arrived => {
                                let attached = try_attach_climb_target(
                                    &mut rt.body,
                                    &target,
                                    &cached_monitors,
                                    &cached_all_windows,
                                    MAX_DIRECT_CLIMB_ATTACH_DIST,
                                );
                                if attached {
                                    rt.activity = PetActivity::Climbing;
                                } else {
                                    rt.activity = PetActivity::Idle;
                                    rt.settle_to_rest(
                                        now,
                                        current_local_hour(),
                                        RestSettleKind::AfterMove,
                                    );
                                }
                                moved_to = Some((rt.body.x, rt.body.y, rt.body.window_size, rt.body.current_scale));
                                emit_dto = Some(rt.dto());
                            }
                            WalkTowardStatus::Walking => {
                                moved_to = Some((rt.body.x, rt.body.y, rt.body.window_size, rt.body.current_scale));
                                if rt.body.surface == PetSurface::Air {
                                    rt.activity = PetActivity::Airborne {
                                        allow_wall_catch: true,
                                    };
                                    emit_dto = Some(rt.dto());
                                }
                            }
                            WalkTowardStatus::Blocked => {
                                rt.body.vx = 0.0;
                                rt.activity = PetActivity::Idle;
                                rt.settle_to_rest(
                                    now,
                                    current_local_hour(),
                                    RestSettleKind::AfterMove,
                                );
                                emit_dto = Some(rt.dto());
                            }
                        }
                    }
                }
                PetActivity::Climbing => {
                    let done = step_climb(&mut rt.body, dt, &cached_monitors, &cached_all_windows);
                    moved_to = Some((rt.body.x, rt.body.y, rt.body.window_size, rt.body.current_scale));
                    if done {
                        if rt.body.mantle.is_some() {
                            rt.activity = PetActivity::Mantling;
                        } else if rt.body.surface == PetSurface::Air {
                            rt.activity = PetActivity::Airborne {
                                allow_wall_catch: false,
                            };
                        } else if rt.body.screen_edge_climb.is_some() {
                            rt.body.bubble_kind = "chat".to_string();
                            rt.body.bubble_text = Some("全屏也挡不住我爬边边看你～".to_string());
                            rt.bubble_clear_at = Some(now + Duration::from_millis(2800));
                            let pause_dur = rt.next_screen_edge_pause_duration();
                            rt.activity = PetActivity::ScreenEdgePause {
                                until: now + pause_dur,
                            };
                        } else {
                            rt.activity = PetActivity::Idle;
                            let delay = rt.next_autonomy_delay();
                            rt.next_autonomy_at = now + delay;
                            rt.next_window_check_at = now + WINDOW_TOP_CHECK_INTERVAL;
                            let reset_ms = if rt.body.anim == "hop" { 1050 } else { 560 };
                            rt.pose_reset_at = Some(now + Duration::from_millis(reset_ms));
                            rt.pending_reset_kind = RestSettleKind::Natural;
                        }
                        emit_dto = Some(rt.dto());
                    }
                }
                PetActivity::Mantling => {
                    let done = step_mantle(&mut rt.body, dt, &cached_monitors, &cached_all_windows);
                    moved_to = Some((rt.body.x, rt.body.y, rt.body.window_size, rt.body.current_scale));
                    if done {
                        if rt.body.surface == PetSurface::Air {
                            rt.activity = PetActivity::Airborne {
                                allow_wall_catch: false,
                            };
                        } else if matches!(
                            rt.body.surface,
                            PetSurface::ClimbLeft | PetSurface::ClimbRight
                        ) {
                            rt.activity = PetActivity::Climbing;
                        } else {
                            rt.activity = PetActivity::Idle;
                            let delay = rt.next_autonomy_delay();
                            rt.next_autonomy_at = now + delay;
                            rt.next_window_check_at = now + WINDOW_TOP_CHECK_INTERVAL;
                            rt.pose_reset_at = Some(now + Duration::from_millis(1050));
                            rt.pending_reset_kind = RestSettleKind::Natural;
                        }
                        emit_dto = Some(rt.dto());
                    }
                }
                PetActivity::ScreenEdgePause { until } => {
                    if now >= until {
                        // 50% climb back DOWN smoothly; 50% hop playfully back into the desktop!
                        let climb_down = (rt.next_rand() & 1) == 0;
                        if climb_down {
                            if let Some(mut edge) = rt.body.screen_edge_climb {
                                if let Some(mon) = cached_monitors.get(edge.monitor_index) {
                                    let mon_scale = mon.scale_factor.clamp(0.5, 4.0);
                                    let floor_top_y = (mon.work_y + mon.work_height
                                        - rt.body.window_size * mon_scale)
                                        .max(mon.work_y);
                                    edge.direction = ClimbDirection::Down;
                                    edge.target_y = floor_top_y;
                                    rt.body.screen_edge_climb = Some(edge);
                                    rt.body.climb_dir = ClimbDirection::Down;
                                    rt.body.pose = "climb".to_string();
                                    rt.body.anim = "climb".to_string();
                                    rt.activity = PetActivity::Climbing;
                                    emit_dto = Some(rt.dto());
                                }
                            }
                        }
                        if matches!(rt.activity, PetActivity::ScreenEdgePause { .. }) {
                            let scale = rt.body.current_scale.clamp(0.5, 4.0);
                            let hop_vx = match rt.body.screen_edge_climb.map(|e| e.side) {
                                Some(DockSide::Left) => 195.0 * scale,
                                Some(DockSide::Right) => -195.0 * scale,
                                None => 0.0,
                            };
                            rt.body.screen_edge_climb = None;
                            rt.body.anchored_window = None;
                            rt.body.surface = PetSurface::Air;
                            rt.body.vx = hop_vx;
                            rt.body.vy = -260.0 * scale;
                            rt.body.facing = if hop_vx < 0.0 {
                                PetFacing::Left
                            } else {
                                PetFacing::Right
                            };
                            rt.body.pose = "happy".to_string();
                            rt.body.anim = "hop".to_string();
                            rt.activity = PetActivity::Airborne {
                                allow_wall_catch: false,
                            };
                            emit_dto = Some(rt.dto());
                        }
                    }
                }
                PetActivity::AlertThen { until, next } => {
                    if now >= until {
                        match next {
                            AlertNext::ChaseCursor => {
                                rt.activity = PetActivity::Chasing { still_since: None };
                                rt.body.pose = "walk".to_string();
                                rt.body.anim = "walk".to_string();
                            }
                            AlertNext::PounceNearCursor { until: pounce_until } => {
                                rt.activity = PetActivity::ApproachCursor {
                                    until: pounce_until,
                                    stop_dist: 76.0,
                                    is_prank: false,
                                    end_anim: Some("pounce"),
                                };
                            }
                            AlertNext::IdleGreet => {
                                rt.activity = PetActivity::Idle;
                                rt.body.pose = "happy".to_string();
                                rt.body.anim = "greet".to_string();
                                let until = now + Duration::from_millis(1850);
                                rt.pose_reset_at = Some(until);
                                rt.big_action_until = Some(until);
                                rt.pending_reset_kind = RestSettleKind::Natural;
                            }
                        }
                        emit_dto = Some(rt.dto());
                    }
                }
                PetActivity::DodgeCorner { target_x, until } => {
                    if now >= until {
                        rt.body.vx = 0.0;
                        rt.activity = PetActivity::Idle;
                        rt.settle_to_rest(now, current_local_hour(), RestSettleKind::AfterMove);
                        emit_dto = Some(rt.dto());
                    } else if rt.body.surface == PetSurface::Air {
                        rt.activity = PetActivity::Airborne {
                            allow_wall_catch: false,
                        };
                        emit_dto = Some(rt.dto());
                    } else {
                        match step_walk_toward_x(&mut rt.body, target_x, dt, &cached_monitors, 12.0)
                        {
                            WalkTowardStatus::Arrived | WalkTowardStatus::Blocked => {
                                rt.body.vx = 0.0;
                                rt.activity = PetActivity::Idle;
                                rt.settle_to_rest(
                                    now,
                                    current_local_hour(),
                                    RestSettleKind::AfterMove,
                                );
                                let delay = rt.next_autonomy_delay() + Duration::from_secs(15);
                                rt.next_autonomy_at = now + delay;
                                moved_to = Some((rt.body.x, rt.body.y, rt.body.window_size, rt.body.current_scale));
                                emit_dto = Some(rt.dto());
                            }
                            WalkTowardStatus::Walking => {
                                moved_to = Some((rt.body.x, rt.body.y, rt.body.window_size, rt.body.current_scale));
                            }
                        }
                    }
                }
                PetActivity::Chasing { still_since } => {
                    if let Some(cur) = cursor {
                        let moved = if rt.zone_mode == PetDesktopZoneMode::BottomStrip {
                            // Keep cursor-chasing strictly inside the bottom strip floor bounds.
                            if let Some(idx) = find_nearest_monitor_index(
                                &cached_monitors,
                                rt.body.center_x(),
                                rt.body.center_y(),
                            ) {
                                let mon = &cached_monitors[idx];
                                let pet_sz = rt.body.effective_window_size();
                                let (min_x, max_x) = compute_bottom_strip_x_bounds(
                                    mon,
                                    pet_sz,
                                    rt.strip_width_pct,
                                    rt.strip_align,
                                );
                                let target_x = (cur.0 - pet_sz * 0.5).clamp(min_x, max_x);
                                match step_walk_toward_x(
                                    &mut rt.body,
                                    target_x,
                                    dt,
                                    &cached_monitors,
                                    14.0,
                                ) {
                                    WalkTowardStatus::Walking => {
                                        rt.body.x = rt.body.x.clamp(min_x, max_x);
                                        true
                                    }
                                    WalkTowardStatus::Arrived | WalkTowardStatus::Blocked => false,
                                }
                            } else {
                                false
                            }
                        } else {
                            step_chase_cursor(&mut rt.body, cur, dt, &cached_monitors)
                        };
                        if moved {
                            rt.activity = PetActivity::Chasing { still_since: None };
                            rt.body.sleeping = false;
                            moved_to = Some((rt.body.x, rt.body.y, rt.body.window_size, rt.body.current_scale));
                        } else {
                            // Oneko-style progressive settle when cursor rests: sit -> scratch -> yawn -> sleep
                            let since = still_since.unwrap_or(now);
                            rt.activity = PetActivity::Chasing {
                                still_since: Some(since),
                            };
                            let rested = now.saturating_duration_since(since).as_secs_f64();
                            if rested >= 5.6 {
                                rt.body.sleeping = true;
                                rt.body.pose = "sleep".to_string();
                                rt.body.anim = "none".to_string();
                                rt.body.mood = "sleepy".to_string();
                            } else if rested >= 4.0 {
                                rt.body.pose = "sleep".to_string();
                                rt.body.anim = "yawn".to_string();
                                rt.body.mood = "sleepy".to_string();
                                extra_chase_sleep = true;
                            } else if rested >= 2.2 {
                                rt.body.pose = "sit".to_string();
                                rt.body.anim = "scratch".to_string();
                                rt.body.mood = "cozy".to_string();
                                extra_chase_sleep = true;
                            } else {
                                extra_chase_sleep = true;
                            }
                        }
                    } else if !rt.body.sleeping {
                        extra_chase_sleep = true;
                    }
                }
                PetActivity::ApproachCursor {
                    until,
                    stop_dist,
                    is_prank,
                    end_anim,
                } => {
                    let reached_or_expired = if now >= until {
                        true
                    } else if let Some(cur) = cursor {
                        let moved = step_chase_cursor_with_stop_dist(
                            &mut rt.body,
                            cur,
                            dt,
                            &cached_monitors,
                            stop_dist,
                        );
                        if moved {
                            moved_to = Some((rt.body.x, rt.body.y, rt.body.window_size, rt.body.current_scale));
                        }
                        !moved
                    } else {
                        true
                    };

                    if reached_or_expired {
                        if rt.body.surface == PetSurface::Air {
                            rt.body.vx = 0.0;
                            rt.body.vy = 20.0;
                            rt.activity = PetActivity::Airborne {
                                allow_wall_catch: false,
                            };
                        } else {
                            rt.activity = PetActivity::Idle;
                            if let Some(ea) = end_anim {
                                let dur_ms = anim_visual_duration_ms(ea, rt.is_xiaoman());
                                rt.body.pose = "happy".to_string();
                                rt.body.anim = ea.to_string();
                                let until = now + Duration::from_millis(dur_ms);
                                rt.pose_reset_at = Some(until);
                                rt.big_action_until = Some(until);
                                rt.pending_reset_kind = RestSettleKind::AfterMove;
                            } else if !is_prank && rt.mischief_stage == 1 {
                                rt.body.pose = "worried".to_string();
                                rt.body.anim = "pout".to_string();
                                rt.body.mood = "needy".to_string();
                            } else {
                                rt.body.pose = "stand".to_string();
                                rt.body.anim = "wag".to_string();
                                rt.pose_reset_at = Some(now + Duration::from_millis(1550));
                                rt.pending_reset_kind = RestSettleKind::AfterMove;
                            }
                            let delay = rt.next_autonomy_delay();
                            rt.next_autonomy_at = now + delay;
                        }
                        emit_dto = Some(rt.dto());
                    }
                }
                PetActivity::ApproachReminder {
                    target_x,
                    target_y,
                    until,
                    count,
                    is_advance,
                } => {
                    let reached_or_expired = if now >= until {
                        true
                    } else {
                        let moved = step_chase_cursor_with_stop_dist(
                            &mut rt.body,
                            (target_x, target_y),
                            dt,
                            &cached_monitors,
                            42.0,
                        );
                        if moved {
                            moved_to = Some((
                                rt.body.x,
                                rt.body.y,
                                rt.body.window_size,
                                rt.body.current_scale,
                            ));
                        }
                        !moved
                    };

                    if reached_or_expired {
                        let message = rt.active_reminder_message.take();
                        if rt.body.surface == PetSurface::Air {
                            rt.body.vx = 0.0;
                            rt.body.vy = 20.0;
                            rt.activity = PetActivity::Airborne {
                                allow_wall_catch: false,
                            };
                            rt.pending_reminder = Some(PendingReminder {
                                count,
                                message,
                                is_advance,
                                target_point: None,
                                expires_at: now + Duration::from_secs(10),
                            });
                        } else {
                            rt.present_reminder_bubble(
                                now,
                                count,
                                message,
                                is_advance,
                                RestSettleKind::AfterMove,
                            );
                        }
                        emit_dto = Some(rt.dto());
                    } else if rt.body.facing != prev_facing
                        || rt.body.pose != prev_pose
                        || rt.body.anim != prev_anim
                    {
                        emit_dto = Some(rt.dto());
                    }
                }
                PetActivity::PlayingBall {
                    until,
                    mut volleys,
                    reward_affection,
                    mut pat_until,
                    mut chase_delay_until,
                    mut ball_world_x,
                    mut ball_height,
                    mut ball_world_vx,
                    mut ball_height_vy,
                    mut ball_rot_rad,
                } => {
                    if rt.body.surface == PetSurface::WindowTop
                        && validate_supporting_surface(
                            &mut rt.body,
                            &cached_monitors,
                            &cached_all_windows,
                        )
                    {
                        rt.body.ball_active = false;
                        rt.activity = PetActivity::Airborne {
                            allow_wall_catch: false,
                        };
                        emit_dto = Some(rt.dto());
                    } else {
                        let (min_pet_x, max_pet_x, _wt, _wb, scale) =
                            crate::window::pet_skits::allowed_pet_x_bounds(
                                &rt.body,
                                &cached_monitors,
                                rt.zone_mode,
                                rt.strip_width_pct,
                                rt.strip_align,
                            );
                        let is_patting = pat_until.map(|t| now < t).unwrap_or(false);
                        let hold_in_place = is_patting || now < chase_delay_until;
                        let prev_ball_y = rt.body.y;
                        let step_res = step_world_ball(
                            &mut rt.body,
                            &mut ball_world_x,
                            &mut ball_height,
                            &mut ball_world_vx,
                            &mut ball_height_vy,
                            &mut ball_rot_rad,
                            min_pet_x,
                            max_pet_x,
                            scale,
                            hold_in_place,
                            dt,
                        );
                        crate::window::pet_skits::smooth_align_floor_y(
                            &mut rt.body,
                            &cached_monitors,
                            dt,
                        );
                        if step_res.pet_moved || (rt.body.y - prev_ball_y).abs() > 0.05 {
                            moved_to = Some((
                                rt.body.x,
                                rt.body.y,
                                rt.body.window_size,
                                rt.body.current_scale,
                            ));
                        }
                        // Sweeping cross-desktop volley bat (up to 3 lively returns) ONLY when
                        // the pet has stopped right at paw-reach and the ball is at paw height!
                        if step_res.still_active
                            && !hold_in_place
                            && volleys < 3
                            && step_res.at_paw_reach
                            && ball_height <= 46.0
                            && ball_height_vy <= 120.0
                        {
                            volleys += 1;
                            let room_left = (rt.body.x - min_pet_x).max(0.0);
                            let room_right = (max_pet_x - rt.body.x).max(0.0);
                            let dir = if room_right > room_left + 48.0 * scale {
                                1.0
                            } else if room_left > room_right + 48.0 * scale {
                                -1.0
                            } else if ball_world_vx > 0.0 {
                                -1.0
                            } else {
                                1.0
                            };
                            ball_world_vx = dir * (375.0 + (rt.next_rand() % 135) as f64);
                            ball_height_vy = 320.0 + ((rt.next_rand() >> 3) % 90) as f64;
                            ball_height = ball_height.max(12.0);
                            rt.body.ball_vx = ball_world_vx;
                            rt.body.ball_vy = -ball_height_vy;
                            rt.body.vx = 0.0;
                            rt.body.facing = if dir < 0.0 {
                                PetFacing::Left
                            } else {
                                PetFacing::Right
                            };
                            rt.body.pose = "happy".to_string();
                            rt.body.anim = match rt.habit_profile {
                                HabitProfile::Cat => "pat",
                                HabitProfile::Puppy | HabitProfile::Pixel => "hop",
                            }
                            .to_string();
                            pat_until = Some(now + Duration::from_millis(260));
                            chase_delay_until = now + Duration::from_millis(360);
                        } else if step_res.still_active && !is_patting {
                            pat_until = None;
                            if now < chase_delay_until {
                                rt.body.pose = "stand".to_string();
                                rt.body.anim = "alert".to_string();
                            } else if step_res.waiting_overhead || (step_res.at_paw_reach && !step_res.pet_moved) {
                                // Ball is right at paw reach (or high overhead) -> stand & watch, NEVER run in place!
                                rt.body.pose = "stand".to_string();
                                rt.body.anim = "perk".to_string();
                            } else {
                                let speed_logical = rt.body.vx.abs() / scale.max(0.5);
                                let next_anim =
                                    resolve_locomotion_anim(&rt.body.anim, speed_logical);
                                rt.body.pose = "walk".to_string();
                                rt.body.anim = next_anim.to_string();
                            }
                        }

                        rt.activity = PetActivity::PlayingBall {
                            until,
                            volleys,
                            reward_affection,
                            pat_until,
                            chase_delay_until,
                            ball_world_x,
                            ball_height,
                            ball_world_vx,
                            ball_height_vy,
                            ball_rot_rad,
                        };

                        if !step_res.still_active || now >= until {
                            rt.body.ball_active = false;
                            rt.body.vx = 0.0;
                            rt.activity = PetActivity::Idle;
                            rt.settle_to_rest(now, current_local_hour(), RestSettleKind::AfterMove);
                            if reward_affection {
                                rt.apply_affection_delta(2);
                                reward_bond_delta = 2;
                            }
                            let delay = rt.next_autonomy_delay();
                            rt.next_autonomy_at = now + delay;
                            emit_dto = Some(rt.dto());
                        } else if rt.body.pose != prev_pose
                            || rt.body.anim != prev_anim
                            || now.duration_since(last_emit) >= Duration::from_millis(33)
                        {
                            emit_dto = Some(rt.dto());
                        }
                    }
                }
                PetActivity::PlayingToy => {
                    if rt.body.surface == PetSurface::WindowTop
                        && validate_supporting_surface(
                            &mut rt.body,
                            &cached_monitors,
                            &cached_all_windows,
                        )
                    {
                        rt.clear_toy_and_skit();
                        rt.activity = PetActivity::Airborne {
                            allow_wall_catch: false,
                        };
                        emit_dto = Some(rt.dto());
                    } else {
                        let local_hour = current_local_hour();
                        let (moved, reward) =
                            rt.step_active_toy(now, dt, &cached_monitors, cursor, local_hour);
                        if moved {
                            moved_to = Some((
                                rt.body.x,
                                rt.body.y,
                                rt.body.window_size,
                                rt.body.current_scale,
                            ));
                        }
                        if reward > 0 {
                            reward_bond_delta += reward;
                        }
                        if rt.activity != PetActivity::PlayingToy
                            || rt.body.pose != prev_pose
                            || rt.body.anim != prev_anim
                            || rt.body.scene_badge != prev_scene_badge
                            || now.duration_since(last_emit) >= Duration::from_millis(33)
                        {
                            emit_dto = Some(rt.dto());
                        }
                    }
                }
                PetActivity::PerformingSkit => {
                    if rt.body.surface == PetSurface::WindowTop
                        && validate_supporting_surface(
                            &mut rt.body,
                            &cached_monitors,
                            &cached_all_windows,
                        )
                    {
                        rt.clear_toy_and_skit();
                        rt.activity = PetActivity::Airborne {
                            allow_wall_catch: false,
                        };
                        emit_dto = Some(rt.dto());
                    } else {
                        let local_hour = current_local_hour();
                        let (moved, reward) =
                            rt.step_active_skit(now, dt, &cached_monitors, cursor, local_hour);
                        if moved {
                            moved_to = Some((
                                rt.body.x,
                                rt.body.y,
                                rt.body.window_size,
                                rt.body.current_scale,
                            ));
                        }
                        if reward > 0 {
                            reward_bond_delta += reward;
                        }
                        if rt.activity != PetActivity::PerformingSkit
                            || rt.body.pose != prev_pose
                            || rt.body.anim != prev_anim
                            || rt.body.skit_prop != prev_skit_prop
                            || rt.body.scene_badge != prev_scene_badge
                        {
                            emit_dto = Some(rt.dto());
                        }
                    }
                }
                PetActivity::TaxiCommute { .. } => {
                    let (moved, arrived_hide) = rt.step_taxi_commute(now, dt);
                    if moved {
                        moved_to = Some((
                            rt.body.x,
                            rt.body.y,
                            rt.body.window_size,
                            rt.body.current_scale,
                        ));
                    }
                    if arrived_hide {
                        hide_for_off_work = true;
                        emit_dto = Some(rt.dto());
                    } else if !matches!(rt.activity, PetActivity::TaxiCommute { .. })
                        || rt.body.pose != prev_pose
                        || rt.body.anim != prev_anim
                        || rt.body.skit_prop != prev_skit_prop
                        || rt.body.scene_badge != prev_scene_badge
                    {
                        emit_dto = Some(rt.dto());
                    }
                }
                PetActivity::Idle => {
                    // 0. Deliver any deferred due/advance reminder once drag, airborne, or context menu finishes
                    if rt.pending_reminder.is_some()
                        && !rt.is_busy_for_reminder()
                        && !rt.menu_open
                    {
                        if let Some(pending) = rt.pending_reminder.take() {
                            if now <= pending.expires_at {
                                rt.start_reminder_reaction(
                                    now,
                                    pending.count,
                                    pending.message,
                                    pending.is_advance,
                                    pending.target_point,
                                );
                                emit_dto = Some(rt.dto());
                            }
                        }
                    }

                    // 1. Check perched window stability (and smoothly follow ZMemo / OS window movement)
                    if rt.activity == PetActivity::Idle
                        && rt.body.surface == PetSurface::WindowTop
                        && !rt.menu_open
                        && now >= rt.next_window_check_at
                    {
                        rt.next_window_check_at = now + WINDOW_TOP_CHECK_INTERVAL;
                        if validate_supporting_surface(
                            &mut rt.body,
                            &cached_monitors,
                            &cached_all_windows,
                        ) {
                            rt.activity = PetActivity::Airborne {
                                allow_wall_catch: false,
                            };
                            emit_dto = Some(rt.dto());
                        } else if (rt.body.x - prev_x).abs() > 0.5
                            || (rt.body.y - prev_y).abs() > 0.5
                        {
                            moved_to = Some((rt.body.x, rt.body.y, rt.body.window_size, rt.body.current_scale));
                            emit_dto = Some(rt.dto());
                        }
                    }

                    // 1b. Priority 3..5: Anniversary > Meal wait > Morning stretch > Memory (deferred if busy/fullscreen)
                    if rt.activity == PetActivity::Idle
                        && rt.interactive_enabled
                        && now >= rt.next_life_check_at
                    {
                        let local_hour = current_local_hour();
                        if rt.can_trigger_life_event(now, local_hour, is_fullscreen_now) {
                            life_poll_request = Some((
                                rt.concrete_species().to_string(),
                                rt.routine_enabled,
                                rt.is_user_typing(now),
                            ));
                        } else {
                            // Recheck shortly once busy/fullscreen/bubble clears without tight spinning.
                            let retry = if rt.deep_sleep_active || rt.is_night_asleep(local_hour) {
                                300
                            } else {
                                15
                            };
                            rt.next_life_check_at = now + Duration::from_secs(retry);
                        }
                    }

                    // 1b. Data-driven micro-events (coin / book / whimsy / holiday; strictly suppressed when busy/focus/hook/pomodoro)
                    if rt.activity == PetActivity::Idle
                        && life_poll_request.is_none()
                        && rt.evaluate_micro_event(
                            now,
                            pet_memory::current_local_datetime().date,
                            is_fullscreen_now,
                            screen_locked,
                            has_active_reminder,
                        )
                    {
                        emit_dto = Some(rt.dto());
                    }

                    // 2. ~40-minute emotional care / hydration / time-of-day reminder (lowest priority; skips fullscreen & meal wait)
                    if rt.activity == PetActivity::Idle
                        && rt.interactive_enabled
                        && now >= rt.next_care_at
                        && life_poll_request.is_none()
                    {
                        let user_away = now.saturating_duration_since(rt.last_cursor_active_at)
                            >= Duration::from_secs(300);
                        if is_fullscreen_now
                            || (user_away
                                && (rt.deep_sleep_active
                                    || rt.is_night_asleep(current_local_hour())))
                            || rt.is_meal_active()
                            || rt.body.bubble_text.is_some()
                            || crate::reminder::has_active_reminders()
                        {
                            rt.next_care_at = now + Duration::from_secs(60);
                        } else {
                            rt.trigger_care_reminder(now, current_local_hour());
                            emit_dto = Some(rt.dto());
                        }
                    }

                    // 3. 2-Stage Idle Mischief (skipped while typing, fullscreen, meal wait, deep sleep, or mischief disabled)
                    if rt.activity == PetActivity::Idle
                        && !rt.hold_mischief_if_blocked(now, current_local_hour(), is_fullscreen_now)
                        && life_poll_request.is_none()
                        && rt.evaluate_idle_mischief(
                            now,
                            &cached_monitors,
                            &cached_zmemo,
                            cursor.is_some(),
                        )
                    {
                        emit_dto = Some(rt.dto());
                    }

                    // 3b. Idle rest-pose rotation (stand <-> sit <-> lie, zero extra wakeups!)
                    if rt.activity == PetActivity::Idle
                        && rt.evaluate_rest_pose_rotation(now, current_local_hour())
                    {
                        emit_dto = Some(rt.dto());
                    }

                    // 4. Low-frequency autonomy wake: smart deep idle sleep, late-night drowsiness, habits, exploration, climbing
                    if rt.activity == PetActivity::Idle
                        && rt.interactive_enabled
                        && now >= rt.next_autonomy_at
                        && life_poll_request.is_none()
                    {
                        let local_hour = current_local_hour();
                        let (in_deep_sleep, entered_deep_sleep) = rt
                            .evaluate_deep_idle_sleep(now, crate::reminder::has_active_reminders());
                        if in_deep_sleep {
                            if entered_deep_sleep {
                                emit_dto = Some(rt.dto());
                            }
                        } else if rt.is_meal_active() {
                            // Guarding the bowl calmly: do not stroll or climb away until fed or 20 min expires.
                            let delay = rt.next_autonomy_delay();
                            rt.next_autonomy_at = now + delay;
                        } else if rt.is_night_asleep(local_hour) {
                            // Sleep through the night instead of waking up for a stroll every minute.
                            rt.next_autonomy_at = now + Duration::from_secs(600);
                        } else if rt.routine_enabled
                            && !rt.body.sleeping
                            && !is_fullscreen_now
                            && !rt.is_user_typing(now)
                            && pet_memory::is_late_night_hour(local_hour as u8)
                            && now.saturating_duration_since(rt.last_interaction_at)
                                >= Duration::from_secs(90)
                            && (rt.body.pose == "lie" || (rt.next_rand() % 3 == 0))
                        {
                            // Play a drowsy pre-sleep yawn first unless already lying down, so late-night
                            // drowsiness transitions smoothly (yawn -> lie down -> curl asleep).
                            rt.body.sleeping = true;
                            rt.body.mood = "sleepy".to_string();
                            if rt.body.pose == "lie" {
                                rt.body.pose = "sleep".to_string();
                                rt.body.anim = "none".to_string();
                                rt.pose_reset_at = None;
                            } else {
                                let yawn_ms = anim_visual_duration_ms("yawn", rt.is_xiaoman());
                                rt.body.pose = "sit".to_string();
                                rt.body.anim = "yawn".to_string();
                                rt.pose_reset_at = Some(now + Duration::from_millis(yawn_ms));
                                rt.pending_reset_kind = RestSettleKind::Preserve;
                            }
                            rt.next_rest_pose_at = None;
                            let delay = rt.next_autonomy_delay() + Duration::from_secs(30);
                            rt.next_autonomy_at = now + delay;
                            emit_dto = Some(rt.dto());
                        } else if !is_fullscreen_now {
                            let choice = rt.next_rand() % 20;
                            let can_play = rt.can_trigger_autonomous_skit(
                                now,
                                local_hour,
                                is_fullscreen_now,
                                has_active_reminder,
                            );

                            if rt.should_force_autonomous_play(can_play)
                                && rt.start_autonomous_play(now, &cached_monitors, local_hour)
                            {
                                emit_dto = Some(rt.dto());
                            } else {
                                let triggered_habit = (rt.pending_return_greeting || choice < 7)
                                    && rt.trigger_species_habit(
                                        now,
                                        &cached_monitors,
                                        &cached_zmemo,
                                        cursor.is_some(),
                                        local_hour,
                                    );

                                if triggered_habit {
                                    rt.autonomy_since_last_play =
                                        rt.autonomy_since_last_play.saturating_add(1);
                                    emit_dto = Some(rt.dto());
                                } else if (7..13).contains(&choice)
                                    && can_play
                                    && rt.start_autonomous_play(now, &cached_monitors, local_hour)
                                {
                                    emit_dto = Some(rt.dto());
                                } else if rt.zone_mode == PetDesktopZoneMode::Free
                                    && !rt.body.pomodoro_active
                                    && (13..15).contains(&choice)
                                    && !rt.is_user_typing(now)
                                {
                                    rt.autonomy_since_last_play =
                                        rt.autonomy_since_last_play.saturating_add(1);
                                    // Enumerate ZMemo perches on-demand right before jumping (zero floor idle polling).
                                    deferred_zmemo_jump = true;
                                    let delay = rt.next_autonomy_delay();
                                    rt.next_autonomy_at = now + delay;
                                } else if rt.zone_mode == PetDesktopZoneMode::Free
                                    && !rt.body.pomodoro_active
                                    && (15..17).contains(&choice)
                                {
                                    rt.autonomy_since_last_play =
                                        rt.autonomy_since_last_play.saturating_add(1);
                                    // Enumerate OS windows on-demand right before an intentional climb decision.
                                    deferred_climb_autonomy = true;
                                    let delay = rt.next_autonomy_delay();
                                    rt.next_autonomy_at = now + delay;
                                } else {
                                    rt.autonomy_since_last_play =
                                        rt.autonomy_since_last_play.saturating_add(1);
                                    // Natural stroll (long enough to cross screens smoothly!)
                                    if (rt.next_rand() & 1) == 0 {
                                        rt.body.facing = rt.body.facing.flipped();
                                    }
                                    let walk_ms = 3200 + (rt.next_rand() % 3400);
                                    rt.activity = PetActivity::Strolling {
                                        until: now + Duration::from_millis(walk_ms),
                                    };
                                    rt.body.sleeping = false;
                                    rt.body.pose = "walk".to_string();
                                    rt.body.anim = "walk".to_string();
                                    emit_dto = Some(rt.dto());
                                }
                            }
                        } else {
                            let delay = rt.next_autonomy_delay();
                            rt.next_autonomy_at = now + delay;
                        }
                    }
                }
            }

            if emit_dto.is_none() {
                let state_changed = rt.body.pose != prev_pose
                    || rt.body.anim != prev_anim
                    || rt.body.surface != prev_surface
                    || rt.body.facing != prev_facing
                    || rt.body.anchored_zmemo_type() != prev_zmemo
                    || rt.body.active_toy != prev_toy
                    || rt.body.scene_badge != prev_scene_badge
                    || rt.body.skit_prop != prev_skit_prop;
                let pos_changed =
                    (rt.body.x - prev_x).abs() >= 1.5 || (rt.body.y - prev_y).abs() >= 1.5;
                // At 60 fps even full-speed strolls move less than 1.5 px per tick.
                // Report acceleration and braking independently of that position threshold.
                let speed = rt.body.gait_speed();
                let gait_changed = (speed - last_gait_speed).abs() >= 1.0;
                if state_changed
                    || ((speed > 0.0) != (last_gait_speed > 0.0))
                    || ((pos_changed || gait_changed)
                        && now.duration_since(last_emit) >= Duration::from_millis(50))
                {
                    emit_dto = Some(rt.dto());
                }
            }
        }

        if cursor_moved_for_memory {
            pet_memory::record_reliable_activity(&app);
        }
        if pending_mouse_charge_points > 0 {
            if !checked_fullscreen_this_tick {
                // Moving mouse: use O(1) cache within 15s, refresh at >= 15s (or immediately on
                // NSWorkspace dirty / PID change) so borderless fullscreen pauses charging cleanly.
                fullscreen_active = platform::is_foreground_fullscreen_with_max_age(
                    &cached_monitors,
                    Some(FULLSCREEN_CHECK_INTERVAL),
                );
                last_fullscreen_check_at = now;
            }
            if fullscreen_active {
                if let Ok(mut rt) = engine().inner.lock() {
                    if rt.active && rt.generation == my_gen {
                        rt.last_charge_cursor_pos = None;
                        rt.defer_system_paused_deadlines(now);
                    }
                }
            } else {
                pet_rpg::record_mouse_activity(&app, pending_mouse_charge_points);
            }
        }
        if deferred_zmemo_jump {
            let zm = collect_zmemo_perch_windows(&app);
            cached_zmemo = zm;
            if let Ok(mut rt) = engine().inner.lock() {
                if rt.active
                    && rt.generation == my_gen
                    && !rt.dragging
                    && rt.activity == PetActivity::Idle
                {
                    let jump_now = Instant::now();
                    if !cached_zmemo.is_empty()
                        && rt.launch_jump_to_zmemo(jump_now, &cached_monitors, &cached_zmemo)
                    {
                        emit_dto = Some(rt.dto());
                    } else {
                        // Fall back to a gentle stroll when no ZMemo perch is open.
                        if (rt.next_rand() & 1) == 0 {
                            rt.body.facing = rt.body.facing.flipped();
                        }
                        let walk_ms = 3200 + (rt.next_rand() % 3400);
                        rt.activity = PetActivity::Strolling {
                            until: jump_now + Duration::from_millis(walk_ms),
                        };
                        rt.body.sleeping = false;
                        rt.body.pose = "walk".to_string();
                        rt.body.anim = "walk".to_string();
                        emit_dto = Some(rt.dto());
                    }
                }
            }
        }
        if deferred_climb_autonomy {
            let fullscreen_check = if checked_fullscreen_this_tick {
                fullscreen_active
            } else {
                platform::is_foreground_fullscreen_with_max_age(
                    &cached_monitors,
                    Some(FULLSCREEN_CHECK_INTERVAL),
                )
            };
            if !fullscreen_check {
                let (zm, all) = collect_all_perch_windows(&app);
                cached_zmemo = zm;
                cached_all_windows = all;
                perches_refreshed_at = Instant::now();
                if let Ok(mut rt) = engine().inner.lock() {
                    if rt.active
                        && rt.generation == my_gen
                        && !rt.dragging
                        && rt.activity == PetActivity::Idle
                    {
                        let climb_now = Instant::now();
                        if let Some((cx, cy)) = rt.start_climb_request(
                            climb_now,
                            &cached_monitors,
                            &cached_all_windows,
                            false,
                        ) {
                            moved_to = Some((cx, cy, rt.body.window_size, rt.body.current_scale));
                        }
                        emit_dto = Some(rt.dto());
                    }
                }
            }
        }
        if let Some((sp, routine_enabled, is_typing)) = life_poll_request {
            let (maybe_event, companion_days, next_check_ms) =
                pet_memory::desktop_poll_life_event(&app, &sp, routine_enabled, true, is_typing);
            if let Ok(mut rt) = engine().inner.lock() {
                if rt.active && rt.generation == my_gen {
                    let apply_now = Instant::now();
                    rt.body.companion_days = companion_days.max(1);
                    rt.next_life_check_at =
                        apply_now + Duration::from_millis(next_check_ms.max(15_000));
                    if let Some(ev) = maybe_event {
                        if !rt.dragging && rt.activity == PetActivity::Idle {
                            rt.apply_life_event(apply_now, ev);
                            emit_dto = Some(rt.dto());
                        }
                    }
                }
            }
        }
        if reward_bond_delta > 0 {
            let mirrored = pet_rpg::adjust_bond_in_memory(&app, reward_bond_delta);
            if let Ok(mut rt) = engine().inner.lock() {
                if rt.active && rt.generation == my_gen {
                    rt.body.affection = mirrored;
                    emit_dto = Some(rt.dto());
                }
            }
        }
        if let (Some(win), Some((x, y, win_size, cur_scale))) =
            (app.get_webview_window(DESKTOP_PET_LABEL), moved_to)
        {
            let (menu_is_open, can_sync_wings) = engine()
                .inner
                .lock()
                .map(|rt| {
                    let ok_wings = rt.active
                        && !rt.dragging
                        && !rt.menu_open
                        && !rt.off_work_away
                        && rt.focus_mode != PetFocusMode::Hidden;
                    (rt.menu_open, ok_wings)
                })
                .unwrap_or((false, false));
            if !menu_is_open {
                // Sync bubble wings BEFORE `move_pet_window` when emitting a DTO on the same tick
                // so wings & position apply atomically in one OS frame move instead of double-moving.
                if can_sync_wings {
                    if let Some(ref dto) = emit_dto {
                        set_bubble_wings((
                            dto.bubble_wing_left,
                            dto.bubble_wing_right,
                            dto.bubble_wing_bottom,
                        ));
                    }
                }
                move_pet_window(&win, &cached_monitors, x, y, win_size, cur_scale);
            }
        }
        let native_toy_frame = engine()
            .inner
            .lock()
            .ok()
            .and_then(|rt| if rt.active { rt.active_native_toy_frame() } else { None });
        pet_toy_window::sync_native_toy(&app, native_toy_frame);

        if hide_for_off_work {
            pet_toy_window::sync_native_toy(&app, None);
            close_menu_window_if_open(&app, &cached_monitors);
            if let Some(win) = app.get_webview_window(DESKTOP_PET_LABEL) {
                let _ = pet_input::set_menu_open(&win, false);
                match platform::hide_desktop_pet_window(&win) {
                    Ok(()) => crate::diagnostics::record_log(
                        "INFO",
                        "desktop-pet",
                        "off-work taxi completed: desktop-pet window hidden",
                    ),
                    Err(err) => crate::diagnostics::record_log(
                        "WARN",
                        "desktop-pet",
                        format!(
                            "off-work hide desktop-pet failed: {}",
                            sanitize_pet_log_reason(&err)
                        ),
                    ),
                }
            }
            crate::platform::tray::refresh_tray_off_work_state(true);
        }
        if let Some(dto) = emit_dto {
            last_gait_speed = dto.move_speed;
            emit_state(&app, &dto);
            last_emit = Instant::now();
        }

        if extra_chase_sleep {
            let guard = match engine().inner.lock() {
                Ok(g) => g,
                Err(_) => return,
            };
            if !guard.active || guard.generation != my_gen {
                return;
            }
            drop(engine().wake.wait_timeout(guard, Duration::from_millis(140)));
            last_tick = Instant::now();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn off_work_bubble_variants_and_taxi_commute_round_trip() {
        // Friday 18:05 -> Friday special line + bonus suffix
        let fri = pet_memory::LocalDateTime {
            date: CivilDate::new(2026, 12, 25).unwrap(), // 2026-12-25 is Friday
            hour: 18,
            minute: 5,
            second: 0,
            epoch_ms: 0,
        };
        let b_fri = build_off_work_bubble(fri, 4, 1, 8);
        assert!(b_fri.contains("周五下班") && b_fri.contains("+8🐟"), "got: {b_fri}");

        // Thursday 15:20 -> early sneak-out easter egg
        let early = pet_memory::LocalDateTime {
            date: CivilDate::new(2026, 12, 24).unwrap(),
            hour: 15,
            minute: 20,
            second: 0,
            epoch_ms: 0,
        };
        let b_early = build_off_work_bubble(early, 2, 3, 0);
        assert!(b_early.contains("15:20") && b_early.contains("望风"), "got: {b_early}");

        // Thursday 22:30 -> overtime care line
        let late = pet_memory::LocalDateTime {
            date: CivilDate::new(2026, 12, 24).unwrap(),
            hour: 22,
            minute: 30,
            second: 0,
            epoch_ms: 0,
        };
        let b_late = build_off_work_bubble(late, 5, 0, 0);
        assert!(b_late.contains("22:30") && b_late.contains("休息"), "got: {b_late}");

        // Thursday 18:10 with all done -> full-clear celebration
        let norm_clear = pet_memory::LocalDateTime {
            date: CivilDate::new(2026, 12, 24).unwrap(),
            hour: 18,
            minute: 10,
            second: 0,
            epoch_ms: 0,
        };
        let b_clear = build_off_work_bubble(norm_clear, 6, 0, 8);
        assert!(b_clear.contains("全清零") && b_clear.contains("+8🐟"), "got: {b_clear}");

        // Full TaxiCommute departure -> off_work_away -> return-to-work state machine
        let monitors = vec![MonitorRect {
            x: 0.0,
            y: 0.0,
            width: 1440.0,
            height: 900.0,
            work_x: 0.0,
            work_y: 0.0,
            work_width: 1440.0,
            work_height: 900.0,
            scale_factor: 1.0,
            is_primary: true,
        }];
        let mut now = Instant::now();
        let mut rt = PetRuntime::new_at(now);
        rt.active = true;
        rt.body.x = 1100.0;
        rt.body.y = 720.0;
        rt.body.surface = PetSurface::Floor;

        rt.start_taxi_off_work(now, &monitors, b_clear);
        assert!(matches!(
            rt.activity,
            PetActivity::TaxiCommute {
                stage: TaxiStage::Celebrate,
                ..
            }
        ));
        assert_eq!(rt.body.scene_badge.as_deref(), Some("confetti"));

        // Advance through Celebrate -> HailTaxi -> BoardTaxi -> DriveAway -> hidden
        now += Duration::from_millis(1700);
        let (_, hide1) = rt.step_taxi_commute(now, 0.033);
        assert!(!hide1);
        assert_eq!(rt.body.skit_prop.as_deref(), Some("taxi-hail"));

        now += Duration::from_millis(1200);
        rt.step_taxi_commute(now, 0.033);
        assert_eq!(rt.body.skit_prop.as_deref(), Some("taxi-board"));

        now += Duration::from_millis(800);
        rt.step_taxi_commute(now, 0.033);
        assert_eq!(rt.body.skit_prop.as_deref(), Some("taxi-ride-a"));

        let mut hid = false;
        for _ in 0..120 {
            now += Duration::from_millis(33);
            let (_, h) = rt.step_taxi_commute(now, 0.033);
            if h {
                hid = true;
                break;
            }
        }
        assert!(hid, "taxi departure must reach screen edge and hide");
        assert!(rt.off_work_away);
        assert_eq!(rt.activity, PetActivity::Idle);
        assert!(rt.body.skit_prop.is_none());

        // Return-to-work drives taxi back inward and finishes in Idle
        let snap = rt.start_taxi_work_return(now, &monitors);
        assert!(snap.is_some());
        assert!(!rt.off_work_away);
        assert_eq!(rt.body.skit_prop.as_deref(), Some("taxi-ride-a"));

        let mut reached_stretch = false;
        for _ in 0..120 {
            now += Duration::from_millis(33);
            rt.step_taxi_commute(now, 0.033);
            if matches!(
                rt.activity,
                PetActivity::TaxiCommute {
                    stage: TaxiStage::ArriveStretch,
                    ..
                }
            ) {
                reached_stretch = true;
                break;
            }
        }
        assert!(reached_stretch, "return taxi must arrive and stretch");
        assert!(rt.body.skit_prop.is_none());

        now += Duration::from_millis(1500);
        rt.step_taxi_commute(now, 0.033);
        assert_eq!(rt.activity, PetActivity::Idle);
    }

    #[test]
    fn off_work_same_focus_sync_dedup_ghost_hidden_and_away_wait() {
        let monitors = vec![MonitorRect {
            x: 0.0,
            y: 0.0,
            width: 1440.0,
            height: 900.0,
            work_x: 0.0,
            work_y: 0.0,
            work_width: 1440.0,
            work_height: 900.0,
            scale_factor: 1.0,
            is_primary: true,
        }];
        let mut now = Instant::now();
        let mut rt = PetRuntime::new_at(now);
        rt.active = true;
        rt.body.x = 1100.0;
        rt.body.y = 720.0;
        rt.body.surface = PetSurface::Floor;

        // 1. On desktop: only off-work is eligible, work-start is a no-op
        assert!(rt.can_start_off_work());
        assert!(!rt.can_start_work_return());
        assert_eq!(rt.resolve_tray_off_work_action(), Some("off-work"));

        // 2. Mid-departure: both explicit actions & tray toggle deduplicate cleanly
        rt.start_taxi_off_work(now, &monitors, "bye".to_string());
        assert!(!rt.can_start_off_work());
        assert!(!rt.can_start_work_return());
        assert_eq!(rt.resolve_tray_off_work_action(), None);

        // Advance to full off_work_away
        now += Duration::from_millis(1700);
        rt.step_taxi_commute(now, 0.033);
        now += Duration::from_millis(1200);
        rt.step_taxi_commute(now, 0.033);
        now += Duration::from_millis(800);
        rt.step_taxi_commute(now, 0.033);
        let mut hid = false;
        for _ in 0..150 {
            now += Duration::from_millis(33);
            if rt.step_taxi_commute(now, 0.033).1 {
                hid = true;
                break;
            }
        }
        assert!(hid && rt.off_work_away);

        // 3. Bug #1 regression: same-focus settings sync (e.g. pet_size / skin change) MUST keep off_work_away = true
        // so the VERY FIRST tray click immediately resolves to "work-start"!
        let changed = rt.apply_focus_mode_transition(PetFocusMode::Normal, now);
        assert!(!changed);
        assert!(
            rt.off_work_away,
            "same-focus settings sync must not silently clear off_work_away"
        );
        assert!(!rt.can_start_off_work());
        assert!(rt.can_start_work_return());
        assert_eq!(rt.resolve_tray_off_work_action(), Some("work-start"));

        // 4. Off-work away wait parks indefinitely (None) when no Pomodoro/Expedition/Hook is active,
        // and wakes precisely at the earliest active deadline when one exists.
        assert_eq!(rt.off_work_away_wait_timeout(10_000, None), None);
        rt.body.pomodoro_active = true;
        rt.body.pomodoro_ends_at_ms = 25_000;
        assert_eq!(
            rt.off_work_away_wait_timeout(10_000, Some(18_000)),
            Some(Duration::from_millis(8_000))
        );
        rt.body.pomodoro_active = false;
        rt.body.pomodoro_ends_at_ms = 0;

        // 5. Return-to-work transition also deduplicates both actions & tray toggle
        rt.start_taxi_work_return(now, &monitors);
        assert!(!rt.off_work_away);
        assert!(!rt.can_start_off_work());
        assert!(!rt.can_start_work_return());
        assert_eq!(rt.resolve_tray_off_work_action(), None);

        // 6. Switching to Ghost mid-HailTaxi cancels commute AND clears lingering wave anim + hail bubble
        let mut rt_ghost = PetRuntime::new_at(now);
        rt_ghost.active = true;
        rt_ghost.body.x = 1100.0;
        rt_ghost.body.y = 720.0;
        rt_ghost.body.surface = PetSurface::Floor;
        rt_ghost.start_taxi_off_work(now, &monitors, "bye".to_string());
        let hail_t = now + Duration::from_millis(1700);
        rt_ghost.step_taxi_commute(hail_t, 0.033);
        assert_eq!(rt_ghost.body.anim, "wave");
        assert!(rt_ghost.body.bubble_text.is_some());
        assert!(rt_ghost.apply_focus_mode_transition(PetFocusMode::Ghost, hail_t));
        assert_eq!(rt_ghost.activity, PetActivity::Idle);
        assert!(rt_ghost.body.skit_prop.is_none());
        assert!(rt_ghost.body.bubble_text.is_none());
        assert!(rt_ghost.bubble_clear_at.is_none());
        assert_ne!(rt_ghost.body.anim, "wave");

        // 7. Actual focus change (Normal -> Ghost or Normal -> Hidden) clears off_work_away,
        // and Hidden blocks both off-work & work-start (no bonus / no hidden commute).
        let mut rt_focus = PetRuntime::new_at(now);
        rt_focus.active = true;
        rt_focus.off_work_away = true;
        assert!(rt_focus.apply_focus_mode_transition(PetFocusMode::Ghost, now));
        assert!(!rt_focus.off_work_away);
        rt_focus.off_work_away = true;
        assert!(rt_focus.apply_focus_mode_transition(PetFocusMode::Hidden, now));
        assert!(!rt_focus.off_work_away);
        assert!(!rt_focus.can_start_off_work());
        assert!(!rt_focus.can_start_work_return());
        assert_eq!(rt_focus.resolve_tray_off_work_action(), None);
    }

    #[test]
    fn off_work_recovery_clamps_off_edge_pet_and_ignores_strip_walk_while_away() {
        // Exact v0.3.1 Windows reproduction geometry: 1920x1040 work area, Xiaoman xlarge 284px.
        let monitors = vec![MonitorRect {
            x: 0.0,
            y: 0.0,
            width: 1920.0,
            height: 1080.0,
            work_x: 0.0,
            work_y: 0.0,
            work_width: 1920.0,
            work_height: 1040.0,
            scale_factor: 1.0,
            is_primary: true,
        }];
        let mut now = Instant::now();
        let mut rt = PetRuntime::new_at(now);
        rt.active = true;
        rt.pet_id = "cat-xiaoman".to_string();
        rt.pet_size = "xlarge".to_string();
        rt.body.sprite_width = resolve_pet_sprite_width("xlarge", "cat-xiaoman");
        rt.body.window_size = resolve_pet_window_size(rt.body.sprite_width);
        assert!((rt.body.window_size - 284.0).abs() < 0.5);
        rt.body.x = 240.0;
        rt.body.y = 1040.0 - rt.body.window_size;
        rt.body.surface = PetSurface::Floor;

        rt.start_taxi_off_work(now, &monitors, "下班咯".to_string());
        now += Duration::from_millis(1700);
        rt.step_taxi_commute(now, 0.033);
        now += Duration::from_millis(1200);
        rt.step_taxi_commute(now, 0.033);
        now += Duration::from_millis(800);
        rt.step_taxi_commute(now, 0.033);
        let mut hid = false;
        for _ in 0..160 {
            now += Duration::from_millis(33);
            if rt.step_taxi_commute(now, 0.033).1 {
                hid = true;
                break;
            }
        }
        assert!(hid && rt.off_work_away);
        assert!(
            (rt.body.x - (-71.0)).abs() < 1.0 && (rt.body.y - 756.0).abs() < 1.0,
            "expected off-edge parked coordinates (-71, 756), got ({}, {})",
            rt.body.x,
            rt.body.y
        );

        // Switching to BottomStrip while off-work must NOT trigger walking pose/activity if guarded
        rt.zone_mode = PetDesktopZoneMode::BottomStrip;
        if !rt.off_work_away {
            let _ = rt.ensure_inside_bottom_strip_smooth(now, &monitors);
        }
        assert!(rt.off_work_away);
        assert_eq!(rt.activity, PetActivity::Idle);

        // Recovering from off-work to visible (e.g. via pet switch or focus mode selection)
        // must clear `off_work_away`, clamp x back into [0, 1636], and settle into a non-walk Idle pose.
        let mv = rt.recover_from_off_work_to_visible(now, &monitors);
        assert!(!rt.off_work_away);
        let (rx, ry, rsize, rscale) = mv.expect("recovery must return window placement");
        assert!(
            rx >= 0.0 && rx <= 1920.0 - rsize,
            "recovered x={rx} must be clamped inside work area [0, {}]",
            1920.0 - rsize
        );
        assert!((ry - 756.0).abs() < 0.5, "recovered y={ry} must stay on floor");
        assert!((rscale - 1.0).abs() < 0.01);
        assert_eq!(rt.activity, PetActivity::Idle);
        assert_ne!(rt.body.pose, "walk");
        assert_ne!(rt.body.anim, "walk");
        assert!(rt.body.skit_prop.is_none());
    }

    #[test]
    fn blocked_mischief_never_leaves_a_past_deadline_and_night_sleep_is_kept() {
        let t0 = Instant::now();
        let late = t0 + Duration::from_secs(3600);
        for case in ["fullscreen", "meal", "night"] {
            let mut rt = PetRuntime::new_at(t0);
            rt.routine_enabled = true;
            if case == "meal" {
                rt.body.bowl_state = "waiting".to_string();
            }
            if case == "night" {
                rt.body.sleeping = true;
            }
            let hour = if case == "night" { 2 } else { 12 };
            assert!(rt.next_mischief_deadline().unwrap() <= late);
            assert!(rt.hold_mischief_if_blocked(late, hour, case == "fullscreen"), "{case}");
            assert!(rt.next_mischief_deadline().unwrap() > late, "{case} would spin");
        }
        let mut rt = PetRuntime::new_at(t0);
        assert!(!rt.hold_mischief_if_blocked(late, 12, false));
        rt.body.sleeping = true;
        assert!(rt.is_night_asleep(2) && !rt.is_night_asleep(14));
        rt.routine_enabled = false;
        assert!(!rt.is_night_asleep(2));
    }

    #[test]
    fn two_stage_idle_mischief_triggers_pranks_and_calms_on_forgiveness() {
        let monitors = vec![MonitorRect::simple(0.0, 0.0, 1920.0, 1080.0, true)];
        let compose = ExternalWindowRect::zmemo(600.0, 420.0, 336.0, 60.0, "compose", 101);
        let t0 = Instant::now();

        let mut rt = PetRuntime::new_at(t0);
        rt.active = true;
        rt.body.x = 200.0;
        rt.body.y = 1080.0 - PET_WINDOW_SIZE;
        rt.body.surface = PetSurface::Floor;

        // 1. Before 6 minutes idle -> calm
        let t_before = t0 + Duration::from_secs(359);
        assert!(!rt.evaluate_idle_mischief(t_before, &monitors, &[compose], true));
        assert_eq!(rt.mischief_stage, 0);

        // 2. When mischief is disabled -> never triggers even after 10 minutes
        rt.mischief_enabled = false;
        assert!(!rt.evaluate_idle_mischief(
            t0 + Duration::from_secs(600),
            &monitors,
            &[compose],
            true
        ));
        assert_eq!(rt.mischief_stage, 0);

        // 3. Re-enable mischief: at 6 minutes idle -> Stage 1 needy
        rt.mischief_enabled = true;
        let t_stage1 = t0 + MISCHIEF_STAGE1_IDLE;
        assert!(rt.evaluate_idle_mischief(t_stage1, &monitors, &[compose], true));
        assert_eq!(rt.mischief_stage, 1);
        assert_eq!(rt.body.mood, "needy");
        assert_eq!(rt.body.anim, "pout");
        assert_eq!(rt.body.bubble_kind, "mischief");
        assert_eq!(
            rt.body.bubble_text.as_deref(),
            Some("好久没摸我啦…戳我一下嘛 🥺")
        );
        assert!(matches!(
            rt.activity,
            PetActivity::ApproachCursor {
                stop_dist,
                is_prank: false,
                ..
            } if (stop_dist - NEEDY_CURSOR_STOP_DIST).abs() < 1e-6
        ));

        // Finish approach -> returns to Idle waiting for Stage 2 (+90s)
        rt.activity = PetActivity::Idle;
        assert!(!rt.evaluate_idle_mischief(
            t_stage1 + Duration::from_secs(89),
            &monitors,
            &[compose],
            true
        ));

        // 4. 90s later -> Stage 2 mischief triggers!
        let t_stage2 = t_stage1 + MISCHIEF_STAGE2_DELAY;
        assert!(rt.evaluate_idle_mischief(t_stage2, &monitors, &[compose], true));
        assert_eq!(rt.mischief_stage, 2);
        assert_eq!(rt.body.mood, "mischief");

        // Verify all 3 pranks explicitly:
        rt.trigger_mischief_stage2(t_stage2, &monitors, &[compose], Some(0));
        assert_eq!(rt.body.bubble_kind, "mischief");
        assert_eq!(
            rt.body.bubble_text.as_deref(),
            Some("抓到鼠标啦！摸一下头就放过你～")
        );
        match rt.activity {
            PetActivity::ApproachCursor {
                until,
                is_prank: true,
                ..
            } => {
                assert!(until.saturating_duration_since(t_stage2) <= Duration::from_millis(5500));
            }
            other => panic!("expected prank ApproachCursor, got {other:?}"),
        }

        rt.trigger_mischief_stage2(t_stage2, &monitors, &[compose], Some(1));
        assert_eq!(rt.body.bubble_kind, "note");
        assert!(HEALING_MINI_NOTES.contains(&rt.body.bubble_text.as_deref().unwrap()));
        assert_eq!(rt.activity, PetActivity::Idle);

        rt.body.x = 200.0;
        rt.body.y = 1080.0 - PET_WINDOW_SIZE;
        rt.body.surface = PetSurface::Floor;
        rt.trigger_mischief_stage2(t_stage2, &monitors, &[compose], Some(2));
        assert!(matches!(rt.activity, PetActivity::Airborne { .. }));
        assert_eq!(rt.body.bubble_text.as_deref(), Some("不摸我我就不下来啦～"));
        assert!(rt.body.vy < -200.0);

        // 5. Instant forgiveness resets mischief_stage = 0, updates last_interaction_at, boosts affection
        let t_forgive = t_stage2 + Duration::from_secs(2);
        rt.forgive_and_calm(t_forgive);
        let new_aff = rt.apply_affection_delta(4);
        assert_eq!(rt.mischief_stage, 0);
        assert_eq!(rt.stage1_entered_at, None);
        assert_eq!(rt.last_interaction_at, t_forgive);
        assert_eq!(new_aff, 24);
    }

    #[test]
    fn care_reminder_uses_care_bubble_kind_and_advances_deadline() {
        let t0 = Instant::now();
        let mut rt = PetRuntime::new_at(t0);
        rt.trigger_care_reminder(t0, 15);
        assert_eq!(rt.body.bubble_kind, "care");
        assert!(rt.body.bubble_text.is_some());
        assert_eq!(rt.body.mood, "cozy");
        assert_eq!(rt.next_care_at, t0 + CARE_REMINDER_INTERVAL);

        rt.trigger_care_reminder(t0, 23);
        assert_eq!(rt.body.mood, "sleepy");
        assert!(current_local_hour() < 24);
    }

    #[test]
    fn inwindow_single_pet_host_shuttles_evacuates_and_never_duplicates() {
        let drawer = InWindowPetTargetDto {
            label: "drawer".to_string(),
            kind: "drawer".to_string(),
            title: "主列表".to_string(),
        };
        let compose = InWindowPetTargetDto {
            label: "sticky-c1".to_string(),
            kind: "compose".to_string(),
            title: "速记栏".to_string(),
        };
        let note = InWindowPetTargetDto {
            label: "sticky-n1".to_string(),
            kind: "note".to_string(),
            title: "桌面便签".to_string(),
        };

        let (lbl, kind, changed) =
            resolve_next_inwindow_host("drawer", &[drawer.clone(), compose.clone()], None, "init");
        assert_eq!((lbl.as_str(), kind.as_str(), changed), ("drawer", "drawer", false));

        let all = vec![drawer.clone(), compose.clone(), note.clone()];
        let (h1, k1, c1) = resolve_next_inwindow_host("drawer", &all, None, "hop");
        assert_eq!((h1.as_str(), k1.as_str(), c1), ("sticky-c1", "compose", true));
        let (h2, k2, c2) = resolve_next_inwindow_host(&h1, &all, None, "autonomy");
        assert_eq!((h2.as_str(), k2.as_str(), c2), ("sticky-n1", "note", true));
        let (h3, k3, c3) = resolve_next_inwindow_host(&h2, &all, None, "hop");
        assert_eq!((h3.as_str(), k3.as_str(), c3), ("drawer", "drawer", true));

        let (ev_lbl, ev_kind, ev_changed) = resolve_next_inwindow_host(
            "drawer",
            &[compose.clone(), note.clone()],
            None,
            "evacuate",
        );
        assert_eq!(
            (ev_lbl.as_str(), ev_kind.as_str(), ev_changed),
            ("sticky-c1", "compose", true)
        );

        let (back_lbl, back_kind, back_changed) = resolve_next_inwindow_host(
            "sticky-c1",
            std::slice::from_ref(&drawer),
            None,
            "evacuate",
        );
        assert_eq!(
            (back_lbl.as_str(), back_kind.as_str(), back_changed),
            ("drawer", "drawer", true)
        );

        let (sum_lbl, sum_kind, sum_changed) =
            resolve_next_inwindow_host("drawer", &all, Some("sticky-n1"), "summon");
        assert_eq!(
            (sum_lbl.as_str(), sum_kind.as_str(), sum_changed),
            ("sticky-n1", "note", true)
        );
    }

    #[test]
    fn cat_tsundere_interaction_melts_into_purr_and_puppy_is_enthusiastic() {
        let t0 = Instant::now();
        let mut cat = PetRuntime::new_at(t0);
        cat.habit_profile = HabitProfile::Cat;
        cat.body.affection = 20;

        // First quick pat at low affection -> mild tsundere
        cat.handle_species_petted(t0);
        assert_eq!(cat.body.anim, "snub");
        assert_eq!(cat.pet_streak, 1);

        // Second pat shortly after -> melts into purring!
        cat.handle_species_petted(t0 + Duration::from_secs(2));
        assert_eq!(cat.body.anim, "pat");
        assert_eq!(cat.body.pose, "petted");
        assert_eq!(cat.pet_streak, 2);

        // Puppy is immediately enthusiastic on first pat!
        let mut pup = PetRuntime::new_at(t0);
        pup.habit_profile = HabitProfile::Puppy;
        pup.body.affection = 10;
        pup.handle_species_petted(t0);
        assert_eq!(pup.body.anim, "wag");
        assert_eq!(pup.body.mood, "excited");
    }

    #[test]
    fn adaptive_typing_pace_and_typing_guard_suppress_mischief() {
        let monitors = vec![MonitorRect::simple(0.0, 0.0, 1920.0, 1080.0, true)];
        let compose = ExternalWindowRect::zmemo(600.0, 420.0, 336.0, 60.0, "compose", 101);
        let t0 = Instant::now();
        let mut rt = PetRuntime::new_at(t0);
        rt.active = true;

        assert_eq!(rt.record_typing_signal(t0), "normal");
        assert_eq!(rt.record_typing_signal(t0 + Duration::from_millis(180)), "normal");
        assert_eq!(rt.record_typing_signal(t0 + Duration::from_millis(360)), "normal");
        assert_eq!(rt.record_typing_signal(t0 + Duration::from_millis(540)), "fast");

        // Even after long idle time, recent typing suppresses mischief completely!
        let t_idle = t0 + MISCHIEF_STAGE1_IDLE;
        rt.last_typing_at = Some(t_idle - Duration::from_secs(2));
        assert!(!rt.evaluate_idle_mischief(t_idle, &monitors, &[compose], true));
        assert_eq!(rt.mischief_stage, 0);
    }

    #[test]
    fn climb_request_walks_to_distant_visible_edge_instead_of_teleporting() {
        let monitors = vec![MonitorRect::simple(0.0, 0.0, 1920.0, 1080.0, true)];
        let win = ExternalWindowRect::external_with_key(900.0, 360.0, 480.0, 720.0, 55);
        let t0 = Instant::now();
        let mut rt = PetRuntime::new_at(t0);
        rt.body.x = 120.0;
        rt.body.y = 1080.0 - PET_WINDOW_SIZE;
        rt.body.surface = PetSurface::Floor;

        let snapped = rt.start_climb_request(t0, &monitors, &[win], false);
        assert!(snapped.is_none(), "distant climb request must NOT teleport immediately");
        assert_eq!(rt.body.x, 120.0);
        assert!(matches!(rt.activity, PetActivity::WalkToClimb { .. }));

        rt.body.x = 0.0;
        assert!(rt.start_climb_request(t0, &monitors, &[win], false).is_none());
        assert!(matches!(rt.activity, PetActivity::WalkToClimb {
            target: ClimbTarget { kind: ClimbTargetKind::WindowEdge { .. }, .. }, ..
        }));
        assert!(rt.start_climb_request(t0, &monitors, &[win], true).is_some());
        assert!(rt.body.screen_edge_climb.is_some());
    }

    #[test]
    fn screen_edge_pause_is_random_3_to_6s_and_walk_to_climb_handles_long_distance_and_planned_side()
    {
        let monitors = vec![
            MonitorRect::simple(0.0, 0.0, 1920.0, 1080.0, true),
            MonitorRect::simple(-2560.0, 0.0, 2560.0, 1080.0, false),
        ];
        let t0 = Instant::now();
        let mut rt = PetRuntime::new_at(t0);

        // 1. Screen-edge top pause stays randomly in 3..=6s (never fixed 1.6s)
        let mut min_ms = u64::MAX;
        let mut max_ms = 0u64;
        for _ in 0..40 {
            let ms = rt.next_screen_edge_pause_duration().as_millis() as u64;
            assert!((3000..=6000).contains(&ms), "pause {ms}ms out of 3000..=6000ms");
            min_ms = min_ms.min(ms);
            max_ms = max_ms.max(ms);
        }
        assert!(max_ms > min_ms, "pause duration should vary randomly within 3..=6s");

        // 2. Long cross-screen walk to climb scales timeout above 12s without teleporting
        rt.body.x = -2400.0;
        rt.body.y = 1080.0 - PET_WINDOW_SIZE;
        rt.body.surface = PetSurface::Floor;
        let far_win = ExternalWindowRect::external_with_key(1200.0, 260.0, 500.0, 820.0, 77);
        assert!(rt.start_climb_request(t0, &monitors, &[far_win], false).is_none());
        match rt.activity {
            PetActivity::WalkToClimb { target, until } => {
                assert!(matches!(target.kind, ClimbTargetKind::WindowEdge { .. }));
                let timeout = until.saturating_duration_since(t0);
                assert!(
                    timeout > Duration::from_secs(20) && timeout <= Duration::from_secs(60),
                    "long walk timeout {timeout:?} should exceed 20s and stay bounded <= 60s"
                );
            }
            other => panic!("expected WalkToClimb, got {other:?}"),
        }

        // 3. Standing next to a mid-path-blocked Left edge walks to the planned clear Right edge
        let win = ExternalWindowRect::external_with_key(420.0, 240.0, 500.0, 840.0, 81);
        let blocker = ExternalWindowRect::external_with_key(360.0, 512.0, 160.0, 100.0, 82);
        rt.body.x = 420.0 - PET_WINDOW_SIZE + 10.0;
        rt.body.y = 1080.0 - PET_WINDOW_SIZE;
        rt.body.surface = PetSurface::Floor;
        assert!(rt.start_climb_request(t0, &monitors[..1], &[blocker, win], false).is_none());
        assert!(matches!(
            rt.activity,
            PetActivity::WalkToClimb {
                target: ClimbTarget {
                    kind: ClimbTargetKind::WindowEdge {
                        window,
                        side: DockSide::Right,
                    },
                    ..
                },
                ..
            } if window == win
        ));
    }

    #[test]
    fn rest_pose_rotation_respects_high_priority_states_and_preserves_short_actions() {
        let t0 = Instant::now();
        let mut rt = PetRuntime::new_at(t0);
        rt.active = true;
        rt.habit_profile = HabitProfile::Cat;
        rt.body.surface = PetSurface::Floor;
        rt.body.pose = "lie".to_string();
        rt.body.anim = "none".to_string();
        rt.last_rest_pose = RestPose::Lie;
        rt.next_rest_pose_at = Some(t0 + Duration::from_secs(60));

        let t_due = t0 + Duration::from_secs(120);

        // 1. Dragging blocks rotation
        rt.dragging = true;
        assert!(!rt.evaluate_rest_pose_rotation(t_due, 14));
        rt.dragging = false;

        // 2. Climbing blocks rotation
        rt.activity = PetActivity::Climbing;
        rt.body.surface = PetSurface::ClimbRight;
        assert!(!rt.evaluate_rest_pose_rotation(t_due, 14));
        rt.activity = PetActivity::Idle;
        rt.body.surface = PetSurface::Floor;

        // 3. Airborne fall blocks rotation
        rt.activity = PetActivity::Airborne {
            allow_wall_catch: false,
        };
        rt.body.surface = PetSurface::Air;
        assert!(!rt.evaluate_rest_pose_rotation(t_due, 14));
        rt.activity = PetActivity::Idle;
        rt.body.surface = PetSurface::Floor;

        // 4. Petted / temporary action (`pose_reset_at`) blocks rotation
        rt.body.pose = "petted".to_string();
        rt.pose_reset_at = Some(t_due + Duration::from_secs(2));
        assert!(!rt.evaluate_rest_pose_rotation(t_due, 14));
        rt.body.pose = "lie".to_string();
        rt.pose_reset_at = None;

        // 5. Typing guard blocks rotation
        rt.last_typing_at = Some(t_due - Duration::from_secs(2));
        assert!(!rt.evaluate_rest_pose_rotation(t_due, 14));
        rt.last_typing_at = None;

        // 6. Active speech bubble blocks rotation
        rt.body.bubble_text = Some("气泡还在显示".to_string());
        assert!(!rt.evaluate_rest_pose_rotation(t_due, 14));
        rt.body.bubble_text = None;

        // 7. Overdue worried / needy stage 1 blocks rotation
        rt.body.pose = "worried".to_string();
        assert!(!rt.evaluate_rest_pose_rotation(t_due, 14));
        rt.body.pose = "lie".to_string();
        rt.mischief_stage = 1;
        assert!(!rt.evaluate_rest_pose_rotation(t_due, 14));
        rt.mischief_stage = 0;

        // 8. Sleeping blocks rotation
        rt.body.sleeping = true;
        rt.body.pose = "sleep".to_string();
        assert!(!rt.evaluate_rest_pose_rotation(t_due, 14));
        rt.body.sleeping = false;
        rt.body.pose = "lie".to_string();

        // 9. Active habit animation blocks rotation
        rt.body.anim = "lick-paw".to_string();
        assert!(!rt.evaluate_rest_pose_rotation(t_due, 14));

        // Short action finishing with `Preserve` restores original `lie` instead of resetting to `sit`
        rt.settle_to_rest(t0 + Duration::from_secs(20), 14, RestSettleKind::Preserve);
        assert_eq!(rt.body.pose, "lie");
        assert_eq!(rt.body.anim, "none");

        // Once clear and past deadline, rotation advances `lie -> sit` WITHOUT resetting `last_interaction_at`
        let orig_interaction = rt.last_interaction_at;
        assert!(rt.evaluate_rest_pose_rotation(t_due, 14));
        assert_eq!(rt.body.pose, "sit");
        assert_eq!(rt.last_interaction_at, orig_interaction);

        // After-move settle starts in `stand` for 5..=15s, then transitions to `sit`
        rt.settle_to_rest(t_due, 14, RestSettleKind::AfterMove);
        assert_eq!(rt.body.pose, "stand");
        let stand_due = rt.next_rest_pose_at.expect("after-move stand deadline");
        let stand_dwell = stand_due.saturating_duration_since(t_due);
        assert!(
            stand_dwell >= Duration::from_secs(5) && stand_dwell <= Duration::from_secs(15),
            "after-move stand dwell {stand_dwell:?} out of 5..=15s"
        );
        assert!(rt.evaluate_rest_pose_rotation(stand_due, 14));
        assert_eq!(rt.body.pose, "sit");

        // Explicit user sit keeps pose `sit` and schedules normal 60..=180s dwell
        rt.settle_to_rest(stand_due, 14, RestSettleKind::ExplicitSit);
        assert_eq!(rt.body.pose, "sit");
        let sit_due = rt.next_rest_pose_at.expect("explicit sit deadline");
        let sit_dwell = sit_due.saturating_duration_since(stand_due);
        assert!(sit_dwell >= Duration::from_secs(60) && sit_dwell <= Duration::from_secs(180));
    }

    #[test]
    fn rapid_twenty_clicks_progress_smoothly_without_interrupting_big_action_and_restore_rest_pose() {
        let species_cases = [
            ("xiaoman", HabitProfile::Cat),
            ("cat", HabitProfile::Cat),
            ("puppy", HabitProfile::Puppy),
            ("pixel", HabitProfile::Pixel),
        ];
        let start_poses = [RestPose::Stand, RestPose::Sit, RestPose::Lie];

        for (pet_id, profile) in species_cases {
            for start_pose in start_poses {
                for interval_ms in [120_u64, 300_u64] {
                    let t0 = Instant::now();
                    let mut rt = PetRuntime::new_at(t0);
                    rt.pet_id = pet_id.to_string();
                    rt.habit_profile = profile;
                    rt.body.surface = PetSurface::Floor;
                    rt.body.pose = start_pose.as_str().to_string();
                    rt.body.anim = "none".to_string();
                    rt.last_rest_pose = start_pose;
                    rt.body.affection = 20;

                    let mut saw_small_anims: Vec<String> = Vec::new();
                    let mut active_big: Option<(String, String, Instant)> = None;
                    let mut big_clicks_blocked = 0usize;

                    for i in 0..20_u64 {
                        let now = t0 + Duration::from_millis(i * interval_ms);
                        // Simulate timer expiry if previous action finished before this click
                        if let Some(reset_at) = rt.pose_reset_at {
                            if now >= reset_at {
                                let kind = rt.pending_reset_kind;
                                rt.settle_to_rest(reset_at, 14, kind);
                                active_big = None;
                            }
                        }

                        let prev_aff = rt.body.affection;
                        rt.handle_species_click(now);
                        // Affection always increments (+1, clamped at 100)
                        assert_eq!(rt.body.affection, (prev_aff + 1).min(100));

                        if let Some((ref big_pose, ref big_anim, big_until)) = active_big {
                            if now < big_until {
                                // Clicking while big action is active must NEVER interrupt pose, anim, or deadline!
                                assert_eq!(
                                    rt.body.pose, *big_pose,
                                    "{pet_id}({start_pose:?}) big pose interrupted on click {i}"
                                );
                                assert_eq!(
                                    rt.body.anim, *big_anim,
                                    "{pet_id}({start_pose:?}) big anim interrupted on click {i}"
                                );
                                assert_eq!(rt.pose_reset_at, Some(big_until));
                                big_clicks_blocked += 1;
                                continue;
                            }
                        }

                        if rt.big_action_until.map(|u| now < u).unwrap_or(false) {
                            // Entered a big action only AFTER 4 small reaction steps
                            assert!(
                                saw_small_anims.len() >= 4,
                                "{pet_id}({start_pose:?}) triggered big action too early after {:?}",
                                saw_small_anims
                            );
                            let until = rt.pose_reset_at.expect("big action must set pose_reset_at");
                            let expected_dur =
                                anim_visual_duration_ms(&rt.body.anim, pet_id == "xiaoman");
                            assert!(
                                until.saturating_duration_since(now)
                                    >= Duration::from_millis(expected_dur),
                                "{pet_id} big action {} cut short",
                                rt.body.anim
                            );
                            active_big = Some((rt.body.pose.clone(), rt.body.anim.clone(), until));
                        } else {
                            // Small reaction MUST preserve the exact starting rest pose and use allowed small anims!
                            assert_eq!(
                                rt.body.pose,
                                start_pose.as_str(),
                                "{pet_id}({start_pose:?}) click {i} jumped out of rest pose into {}",
                                rt.body.pose
                            );
                            assert!(
                                is_small_click_anim(&rt.body.anim),
                                "{pet_id}({start_pose:?}) click {i} used non-small anim {}",
                                rt.body.anim
                            );
                            if saw_small_anims.last().map(|s| s.as_str()) != Some(rt.body.anim.as_str()) {
                                saw_small_anims.push(rt.body.anim.clone());
                            }
                        }
                    }

                    // At 300ms spacing (6s total), 20 clicks definitely reach a big action and absorb clicks without interrupting it
                    if interval_ms == 300 {
                        assert!(
                            big_clicks_blocked >= 2,
                            "{pet_id}({start_pose:?}) expected clicks during big action to stay non-interrupting"
                        );
                    }

                    // Once the final action's deadline expires, pet MUST return to the exact starting rest pose!
                    let final_reset = rt
                        .pose_reset_at
                        .expect("active click reaction must schedule pose_reset_at");
                    let kind = rt.pending_reset_kind;
                    rt.settle_to_rest(final_reset, 14, kind);
                    assert_eq!(
                        rt.body.pose,
                        start_pose.as_str(),
                        "{pet_id}({start_pose:?}) did not restore original rest pose after clicks"
                    );
                    assert_eq!(rt.body.anim, "none");
                }
            }
        }
    }

    #[test]
    fn xiaoman_big_clicks_unlock_all_eight_real_cat_actions_and_petted_triggers_petted_pose() {
        let t0 = Instant::now();
        // 1. With XIAOMAN_ROLL_ENABLED=true, Xiaoman cycles through all 8 real-cat big actions!
        let mut xm = PetRuntime::new_at(t0);
        xm.pet_id = "xiaoman".to_string();
        xm.habit_profile = HabitProfile::Cat;
        xm.body.surface = PetSurface::Floor;
        xm.body.pose = "lie".to_string();
        xm.last_rest_pose = RestPose::Lie;
        let mut xm_big_anims: Vec<String> = Vec::new();
        let mut now = t0;
        // 8 big actions * 5 clicks/cycle = 40 clicks; run 50 clicks to wrap around cleanly.
        for _ in 0..50 {
            if let Some(reset_at) = xm.pose_reset_at {
                if now >= reset_at {
                    let kind = xm.pending_reset_kind;
                    xm.settle_to_rest(reset_at, 14, kind);
                }
            }
            xm.handle_species_click(now);
            assert_ne!(
                xm.body.pose, "petted",
                "xiaoman click must never enter supine petted pose"
            );
            if xm.big_action_until.map(|u| now < u).unwrap_or(false) {
                xm_big_anims.push(xm.body.anim.clone());
                now = xm.big_action_until.unwrap() + Duration::from_millis(50);
            } else {
                now += Duration::from_millis(320);
            }
        }
        for expected in [
            "stretch", "lick-paw", "roll", "knead", "scratch", "wave", "yawn", "pounce",
        ] {
            assert!(
                xm_big_anims.iter().any(|a| a == expected),
                "xiaoman big click cycle missing {expected}; got {:?}",
                xm_big_anims
            );
        }

        // 2. Xiaoman petted at high affection enters real-cat `petted` purr first, then rewards
        //    a continuous second petting streak with a belly `roll`.
        for start_pose in [RestPose::Stand, RestPose::Sit, RestPose::Lie] {
            let mut xp = PetRuntime::new_at(t0);
            xp.pet_id = "xiaoman".to_string();
            xp.habit_profile = HabitProfile::Cat;
            xp.body.affection = 80;
            xp.body.pose = start_pose.as_str().to_string();
            xp.last_rest_pose = start_pose;
            xp.handle_species_petted(t0);
            assert_eq!(xp.body.pose, "petted", "xiaoman petted must enter petted pose");
            assert_eq!(xp.body.anim, "petted", "first streak plays cozy purr");
            xp.handle_species_petted(t0 + Duration::from_secs(3));
            assert_eq!(xp.body.pose, "petted");
            assert_eq!(xp.body.anim, "roll", "second high-affection streak rewards belly roll");
        }

        // 3. Other species (`cat`, `puppy`, `pixel`) MUST still roll across 50 clicks!
        for (pet_id, profile) in [
            ("cat", HabitProfile::Cat),
            ("puppy", HabitProfile::Puppy),
            ("pixel", HabitProfile::Pixel),
        ] {
            let mut rt = PetRuntime::new_at(t0);
            rt.pet_id = pet_id.to_string();
            rt.habit_profile = profile;
            rt.body.surface = PetSurface::Floor;
            rt.body.pose = "sit".to_string();
            rt.last_rest_pose = RestPose::Sit;
            let mut saw_roll = false;
            let mut t = t0;
            for _ in 0..50 {
                if let Some(reset_at) = rt.pose_reset_at {
                    if t >= reset_at {
                        let kind = rt.pending_reset_kind;
                        rt.settle_to_rest(reset_at, 14, kind);
                    }
                }
                rt.handle_species_click(t);
                if rt.body.anim == "roll" {
                    saw_roll = true;
                }
                if let Some(until) = rt.big_action_until {
                    if t < until {
                        t = until + Duration::from_millis(50);
                        continue;
                    }
                }
                t += Duration::from_millis(320);
            }
            assert!(saw_roll, "non-xiaoman species {pet_id} must still perform roll");
        }
    }

    #[test]
    fn wave12_new_habits_selectable_without_duplicates_and_nap_yawns_before_sleeping() {
        use crate::window::pet_physics::habits::HABIT_TABLE;
        use std::collections::HashSet;

        let valid_anims: HashSet<&str> = [
            "none",
            "walk",
            "run",
            "hop",
            "celebrate",
            "wag",
            "tilt",
            "shy",
            "perk",
            "pat",
            "yawn",
            "worried-shake",
            "nod",
            "land",
            "type",
            "petted",
            "dangle",
            "climb",
            "eat",
            "pout",
            "roll",
            "wave",
            "mantle",
            "pickup",
            "alert",
            "scratch",
            "lick-paw",
            "stretch",
            "knead",
            "loaf",
            "pounce",
            "bat-edge",
            "push-ball",
            "snub",
            "chase-tail",
            "dig",
            "wait-lie",
            "greet",
            "fetch-ball",
            "pixel-beep",
            "pixel-scan",
            "pixel-charge",
        ]
        .into_iter()
        .collect();

        for h in HABIT_TABLE {
            assert!(
                valid_anims.contains(h.anim),
                "habit {} uses unknown PetAnim '{}'",
                h.id,
                h.anim
            );
            assert!(
                !h.lines.is_empty(),
                "habit {} must provide at least one bubble line",
                h.id
            );
        }

        let expected_new_ids: &[(HabitProfile, &[&str])] = &[
            (
                HabitProfile::Cat,
                &[
                    "cat_yawn_awake",
                    "cat_scratch_ear",
                    "cat_belly_roll",
                    "cat_wave_hi",
                    "cat_snack_nibble",
                ],
            ),
            (
                HabitProfile::Puppy,
                &[
                    "puppy_yawn_awake",
                    "puppy_scratch_ear",
                    "puppy_belly_roll",
                    "puppy_wave_paw",
                ],
            ),
            (
                HabitProfile::Pixel,
                &[
                    "pixel_happy_roll",
                    "pixel_wave_hello",
                    "pixel_sleepy_yawn",
                ],
            ),
        ];

        let t0 = Instant::now();
        for &(profile, new_ids) in expected_new_ids {
            let ctx = HabitContext {
                profile,
                idle_secs: 60,
                affection: 60,
                mood: "cozy",
                time_band: HabitTimeBand::Daytime,
                location: HabitLocation::Floor,
                has_cursor: true,
                has_zmemo_open: false,
                recent_return: false,
                mischief_enabled: false,
                user_typing: false,
                is_in_window: true,
            };

            // Verify zero back-to-back duplicates and that every new habit is selectable
            let mut seen: HashSet<&'static str> = HashSet::new();
            let mut last_id: Option<&'static str> = None;
            let cooldowns = HashMap::new();
            for roll in 0..400_u64 {
                let picked = select_habit(&ctx, t0, &cooldowns, last_id, roll)
                    .expect("eligible habit");
                if let Some(prev) = last_id {
                    assert_ne!(
                        picked.id, prev,
                        "select_habit repeated {} back-to-back for {profile:?}",
                        picked.id
                    );
                }
                seen.insert(picked.id);
                last_id = Some(picked.id);
            }
            for &id in new_ids {
                assert!(
                    seen.contains(id),
                    "new habit {id} was never selected for {profile:?}; seen={seen:?}"
                );
            }
        }

        // Verify cat_nap plays yawn visually (`pose="sit", anim="yawn", dto.sleeping=false`)
        // before settling into `pose="sleep", anim="none", dto.sleeping=true`.
        let mut rt = PetRuntime::new_at(t0);
        rt.pet_id = "xiaoman".to_string();
        rt.habit_profile = HabitProfile::Cat;
        rt.body.surface = PetSurface::Floor;
        rt.body.pose = "sit".to_string();
        rt.last_interaction_at = t0;
        let t_nap = t0 + Duration::from_secs(60);
        // Put every other cat habit on cooldown so `cat_nap` is guaranteed to fire.
        for h in HABIT_TABLE {
            if h.profile == HabitProfile::Cat && h.id != "cat_nap" {
                rt.habit_cooldowns.insert(h.id, t_nap);
            }
        }
        assert!(rt.trigger_species_habit(t_nap, &[], &[], false, 14));
        assert_eq!(rt.last_habit_id, Some("cat_nap"));
        assert!(rt.body.sleeping, "nap invariant: body.sleeping stays true");
        assert_eq!(rt.body.pose, "sit");
        assert_eq!(rt.body.anim, "yawn");
        let yawn_reset = rt
            .pose_reset_at
            .expect("cat_nap must schedule yawn->sleep settle");
        assert!(
            yawn_reset.saturating_duration_since(t_nap)
                >= Duration::from_millis(anim_visual_duration_ms("yawn", true))
        );
        let dto_yawn = rt.dto_at(t_nap, 14);
        assert_eq!(dto_yawn.pose, "sit");
        assert_eq!(dto_yawn.anim, "yawn");
        assert!(
            !dto_yawn.sleeping,
            "visual DTO must stay unpaused during pre-nap yawn"
        );

        // When pose_reset_at expires, pet curls cleanly into sleep!
        let kind = rt.pending_reset_kind;
        rt.settle_to_rest(yawn_reset, 14, kind);
        let dto_sleep = rt.dto_at(yawn_reset, 14);
        assert_eq!(dto_sleep.pose, "sleep");
        assert_eq!(dto_sleep.anim, "none");
        assert!(dto_sleep.sleeping);
    }

    #[test]
    fn trick_action_cycles_all_species_wakes_from_sleep_and_respects_visual_durations() {
        assert!(
            !quiet_ignores_action(false, "trick"),
            "trick menu command must remain available even with interaction off"
        );
        assert!(is_big_action_anim("yawn"));
        assert!(is_big_action_anim("scratch"));

        let t0 = Instant::now();
        for (pet_id, profile, expected_len) in [
            ("xiaoman", HabitProfile::Cat, 8usize),
            ("cat", HabitProfile::Cat, 8usize),
            ("puppy", HabitProfile::Puppy, 8usize),
            ("pixel", HabitProfile::Pixel, 6usize),
        ] {
            let mut rt = PetRuntime::new_at(t0);
            rt.pet_id = pet_id.to_string();
            rt.habit_profile = profile;
            rt.body.surface = PetSurface::Floor;
            // Start asleep / in deep sleep to verify clean wakeup
            rt.body.sleeping = true;
            rt.deep_sleep_active = true;
            rt.body.pose = "sleep".to_string();
            rt.body.anim = "none".to_string();

            let mut seen_anims: Vec<String> = Vec::new();
            let mut now = t0 + Duration::from_secs(10);
            for step in 0..expected_len {
                let prev_aff = rt.body.affection;
                let delta = rt.handle_trick_action(now);
                assert_eq!(delta, 1);
                assert_eq!(rt.body.affection, (prev_aff + 1).min(100));
                assert!(!rt.body.sleeping && !rt.deep_sleep_active);
                assert_eq!(rt.activity, PetActivity::Idle);
                assert!(rt.body.bubble_text.is_some());

                let expected_dur = anim_visual_duration_ms(&rt.body.anim, pet_id == "xiaoman");
                let expected_until = now + Duration::from_millis(expected_dur);
                assert_eq!(rt.big_action_until, Some(expected_until));
                assert_eq!(rt.pose_reset_at, Some(expected_until));
                assert_eq!(rt.pending_reset_kind, RestSettleKind::Natural);

                if let Some(prev) = seen_anims.last() {
                    assert_ne!(
                        prev, &rt.body.anim,
                        "{pet_id} trick step {step} repeated {prev} back-to-back"
                    );
                }
                seen_anims.push(rt.body.anim.clone());
                now = expected_until + Duration::from_millis(50);
            }

            let unique: std::collections::HashSet<&str> =
                seen_anims.iter().map(String::as_str).collect();
            assert_eq!(
                unique.len(),
                expected_len,
                "{pet_id} trick must visit all {expected_len} distinct actions; got {:?}",
                seen_anims
            );
        }

        // Climbing a wall -> hops off gracefully into Airborne instead of corrupting climb state
        let mut climb_rt = PetRuntime::new_at(t0);
        climb_rt.pet_id = "xiaoman".to_string();
        climb_rt.habit_profile = HabitProfile::Cat;
        climb_rt.body.surface = PetSurface::ClimbLeft;
        climb_rt.activity = PetActivity::Climbing;
        let delta = climb_rt.handle_trick_action(t0 + Duration::from_secs(1));
        assert_eq!(delta, 0);
        assert_eq!(climb_rt.body.surface, PetSurface::Air);
        assert!(matches!(
            climb_rt.activity,
            PetActivity::Airborne {
                allow_wall_catch: false
            }
        ));
    }

    #[test]
    fn habit_table_durations_never_truncate_visual_animations() {
        use crate::window::pet_physics::habits::HABIT_TABLE;
        for h in HABIT_TABLE {
            if h.anim == "yawn" && h.pose == "sleep" {
                assert!(h.duration_ms >= 2100, "habit {} too short", h.id);
                continue;
            }
            let min_cat_xiaoman = anim_visual_duration_ms(h.anim, true);
            let min_svg = anim_visual_duration_ms(h.anim, false);
            let required = if h.profile == HabitProfile::Cat {
                min_cat_xiaoman.max(min_svg)
            } else {
                min_svg
            };
            assert!(
                h.duration_ms >= required,
                "habit {} (anim={}) duration {}ms < required visual duration {}ms",
                h.id,
                h.anim,
                h.duration_ms,
                required
            );
        }
    }

    #[test]
    fn reminder_signal_prioritizes_over_toys_skits_climbing_and_supports_advance_pre_reminder() {
        let t0 = Instant::now();
        let mut rt = PetRuntime::new_at(t0);
        rt.active = true;
        rt.body.x = 120.0;
        rt.body.y = 924.0;
        rt.body.surface = PetSurface::Floor;

        // Dragging & Airborne -> busy (defer briefly until grounded)
        rt.dragging = true;
        assert!(rt.is_busy_for_reminder());
        rt.dragging = false;
        rt.activity = PetActivity::Airborne {
            allow_wall_catch: false,
        };
        assert!(rt.is_busy_for_reminder());
        rt.activity = PetActivity::Idle;

        // Toys, skits, big actions, and climbing must NOT block reminders
        rt.activity = PetActivity::PlayingToy;
        assert!(!rt.is_busy_for_reminder());
        rt.activity = PetActivity::PerformingSkit;
        assert!(!rt.is_busy_for_reminder());
        rt.big_action_until = Some(t0 + Duration::from_millis(3200));
        assert!(!rt.is_busy_for_reminder());

        // Wall climbing -> displays bubble immediately in-place without breaking ClimbRight surface
        rt.activity = PetActivity::Climbing;
        rt.body.surface = PetSurface::ClimbRight;
        rt.start_reminder_reaction(
            t0,
            1,
            Some("还有 5 分钟要「开周会」啦，先准备一下～".to_string()),
            true,
            Some((1600.0, 1025.0)),
        );
        assert_eq!(rt.activity, PetActivity::Climbing);
        assert_eq!(rt.body.surface, PetSurface::ClimbRight);
        assert_eq!(
            rt.body.bubble_text.as_deref(),
            Some("还有 5 分钟要「开周会」啦，先准备一下～")
        );

        // WindowTop -> reacts in-place without dragging pet into mid-air
        rt.activity = PetActivity::Idle;
        rt.body.surface = PetSurface::WindowTop;
        rt.start_reminder_reaction(
            t0,
            1,
            Some("还有 5 分钟要「开周会」啦，先准备一下～".to_string()),
            true,
            Some((1600.0, 1025.0)),
        );
        assert_eq!(rt.activity, PetActivity::Idle);
        assert_eq!(rt.body.surface, PetSurface::WindowTop);
        assert_eq!(rt.body.pose, "stand");
        assert_eq!(rt.body.anim, "alert");
        assert!(!rt.should_suppress_overdue_after_reminder(t0));

        // Floor + Free far target starts ApproachReminder instead of teleporting and preserves message
        rt.body.surface = PetSurface::Floor;
        rt.last_reminder_signal_at = Some(t0);
        rt.start_reminder_reaction(
            t0,
            2,
            Some("到点啦，有 2 件事要做哦".to_string()),
            false,
            Some((1600.0, 1025.0)),
        );
        assert!(matches!(
            rt.activity,
            PetActivity::ApproachReminder {
                count: 2,
                is_advance: false,
                ..
            }
        ));
        assert_eq!(
            rt.body.bubble_text.as_deref(),
            Some("到点啦，有 2 件事要做哦")
        );
        assert!(rt.should_suppress_overdue_after_reminder(t0 + Duration::from_secs(10)));

        // Arriving uses RestSettleKind::AfterMove rather than hardcoded sit
        rt.present_reminder_bubble(
            t0 + Duration::from_secs(2),
            1,
            Some("到点啦：「写周报」".to_string()),
            false,
            RestSettleKind::AfterMove,
        );
        assert_eq!(rt.activity, PetActivity::Idle);
        assert_eq!(rt.pending_reset_kind, RestSettleKind::AfterMove);
        assert_eq!(rt.body.pose, "happy");
        assert_eq!(rt.body.anim, "perk");
        assert_eq!(rt.body.bubble_text.as_deref(), Some("到点啦：「写周报」"));
    }

    #[test]
    fn interaction_off_keeps_desktop_pet_resting_without_habits_or_pose_rotation() {
        let monitors = vec![MonitorRect::simple(0.0, 0.0, 1920.0, 1080.0, true)];
        let t0 = Instant::now();
        let mut rt = PetRuntime::new_at(t0);
        rt.active = true;
        rt.habit_profile = HabitProfile::Pixel;
        rt.body.x = 200.0;
        rt.body.y = 1080.0 - PET_WINDOW_SIZE;
        rt.body.surface = PetSurface::Floor;
        rt.body.pose = "stand".to_string();
        rt.body.anim = "pixel-scan".to_string();
        rt.last_rest_pose = RestPose::Stand;
        rt.body.bubble_text = Some("SCANNING".to_string());
        rt.bubble_clear_at = Some(t0 + Duration::from_secs(2));
        rt.pose_reset_at = Some(t0 + Duration::from_secs(1));
        rt.next_rest_pose_at = Some(t0 + Duration::from_secs(1));
        rt.mischief_stage = 1;

        assert!(rt.apply_interactive_setting(false, t0));
        assert!(!rt.apply_interactive_setting(false, t0));
        assert_eq!(rt.body.pose, "stand");
        assert_eq!(rt.body.anim, "none");
        assert!(rt.body.bubble_text.is_none() && rt.bubble_clear_at.is_none());
        assert!(rt.pose_reset_at.is_none() && rt.next_rest_pose_at.is_none());
        assert_eq!(rt.mischief_stage, 0);
        assert!(rt.next_mischief_deadline().is_none());

        let late = t0 + Duration::from_secs(1800);
        assert!(!rt.can_rotate_rest_pose_at(late));
        for _ in 0..40 {
            assert!(!rt.evaluate_rest_pose_rotation(late, 12));
            assert!(!rt.trigger_species_habit(late, &monitors, &[], true, 12));
            assert!(!rt.evaluate_idle_mischief(late, &monitors, &[], true));
        }
        assert_eq!(rt.body.pose, "stand");
        assert_eq!(rt.activity, PetActivity::Idle);

        // Turning it back on restores the normal schedule without a restart.
        assert!(rt.apply_interactive_setting(true, late));
        assert!(rt.next_rest_pose_at.is_some());
        assert!(rt.next_mischief_deadline().is_some());
        let later = late + Duration::from_secs(600);
        assert!(rt.can_rotate_rest_pose_at(later));
        let habit_started = (0..40).any(|_| {
            rt.activity = PetActivity::Idle;
            rt.trigger_species_habit(later, &monitors, &[], true, 12)
        });
        assert!(habit_started);
    }

    #[test]
    fn interaction_off_still_allows_drag_and_menu_commands_then_rests_quietly() {
        let monitors = vec![MonitorRect::simple(0.0, 0.0, 1920.0, 1080.0, true)];
        let t0 = Instant::now();
        let mut rt = PetRuntime::new_at(t0);
        rt.active = true;
        rt.habit_profile = HabitProfile::Pixel;
        rt.body.x = 200.0;
        rt.body.y = 1080.0 - PET_WINDOW_SIZE;
        rt.body.surface = PetSurface::Floor;
        rt.body.pose = "sit".to_string();
        rt.last_rest_pose = RestPose::Sit;
        assert!(rt.apply_interactive_setting(false, t0));

        // Only left-click reactions and hover petting are ignored; menu commands still run.
        assert!(quiet_ignores_action(false, "click"));
        assert!(quiet_ignores_action(false, "petted"));
        for action in ["ball", "feed", "sit", "wander", "climb-edge", "jump-to-zmemo", "mischief-now"] {
            assert!(!quiet_ignores_action(false, action), "{action}");
        }
        assert!(!quiet_ignores_action(true, "click"));

        // A user drag still starts and, once landed, goes back to the last rest pose.
        rt.begin_drag(80.0, 80.0, Some((300.0, 900.0)), t0);
        assert!(rt.dragging);
        assert_eq!(rt.body.pose, "dangle");
        let t1 = t0 + Duration::from_secs(2);
        rt.dragging = false;
        rt.activity = PetActivity::Idle;
        rt.body.surface = PetSurface::Floor;
        rt.settle_to_rest(t1, 12, RestSettleKind::AfterMove);
        assert_eq!(rt.body.pose, "sit");
        assert_eq!(rt.body.anim, "none");
        assert!(rt.next_rest_pose_at.is_none());
        assert!(!rt.pending_sit_after_move);

        // A menu command (ball) runs, its bubble stays hidden, and it ends quietly too.
        rt.start_ball_play(t1, &monitors, Some("接球！"), "hop", true);
        assert!(matches!(rt.activity, PetActivity::PlayingBall { .. }));
        assert!(rt.dto().bubble_text.is_none());
        let t2 = t1 + Duration::from_secs(5);
        rt.body.ball_active = false;
        rt.activity = PetActivity::Idle;
        rt.settle_to_rest(t2, 12, RestSettleKind::Natural);
        assert_eq!(rt.body.pose, "sit");
        assert!(rt.next_rest_pose_at.is_none());

        // Nothing autonomous gets armed afterwards.
        let late = t2 + Duration::from_secs(1800);
        assert!(!rt.can_rotate_rest_pose_at(late));
        assert!(!rt.evaluate_rest_pose_rotation(late, 12));
        assert!(!rt.trigger_species_habit(late, &monitors, &[], true, 12));
        assert!(rt.next_mischief_deadline().is_none());
        assert_eq!(rt.body.pose, "sit");
    }

    #[test]
    fn interaction_off_drops_a_climbing_pet_instead_of_freezing_it_on_the_wall() {
        let t0 = Instant::now();
        let mut rt = PetRuntime::new_at(t0);
        rt.active = true;
        rt.body.surface = PetSurface::ClimbLeft;
        rt.activity = PetActivity::Climbing;
        assert!(rt.apply_interactive_setting(false, t0));
        assert_eq!(rt.body.surface, PetSurface::Air);
        assert!(matches!(rt.activity, PetActivity::Airborne { allow_wall_catch: false }));
    }

    #[test]
    fn deep_sleep_idle_backoff_respects_activity_level_and_wakes_on_interaction() {
        let t0 = Instant::now();
        let mut rt = PetRuntime::new_at(t0);
        rt.active = true;
        rt.body.surface = PetSurface::Floor;
        rt.activity = PetActivity::Idle;
        rt.activity_level = PetActivityLevel::Balanced;

        // Before 300s idle -> Balanced does NOT enter deep sleep
        assert_eq!(
            rt.evaluate_deep_idle_sleep(t0 + Duration::from_secs(299), false),
            (false, false)
        );
        assert!(!rt.body.sleeping);
        assert!(!rt.deep_sleep_active);

        // Active reminder blocks deep sleep even past 300s
        let t_idle = t0 + Duration::from_secs(300);
        assert_eq!(rt.evaluate_deep_idle_sleep(t_idle, true), (false, false));

        // WindowTop perch does NOT enter floor deep sleep
        rt.body.surface = PetSurface::WindowTop;
        assert_eq!(rt.evaluate_deep_idle_sleep(t_idle, false), (false, false));
        rt.body.surface = PetSurface::Floor;

        // Balanced mode at >= 300s enters deep sleep with 600..=900s backoff
        assert_eq!(rt.evaluate_deep_idle_sleep(t_idle, false), (true, true));
        assert!(rt.body.sleeping);
        assert!(rt.deep_sleep_active);
        assert_eq!(rt.body.pose, "sleep");
        assert_eq!(rt.body.anim, "none");
        assert_eq!(
            rt.next_deep_sleep_cursor_probe_at,
            t_idle + DEEP_SLEEP_CURSOR_PROBE_INTERVAL
        );
        let backoff = rt.next_autonomy_at.saturating_duration_since(t_idle);
        assert!(
            backoff >= Duration::from_secs(600) && backoff <= Duration::from_secs(900),
            "balanced deep sleep backoff {backoff:?} must be 600..=900s"
        );

        // Subsequent autonomy tick while still asleep stays asleep without force-waking
        let t_later = rt.next_autonomy_at;
        assert_eq!(rt.evaluate_deep_idle_sleep(t_later, false), (true, false));
        assert!(rt.body.sleeping && rt.deep_sleep_active);

        // User interaction immediately wakes it cleanly and refreshes cursor activity too
        let t_wake = t_later + Duration::from_secs(10);
        rt.handle_species_click(t_wake);
        assert!(!rt.body.sleeping);
        assert!(!rt.deep_sleep_active);
        assert_eq!(rt.last_user_interaction_at, t_wake);
        assert_eq!(rt.last_cursor_active_at, t_wake);

        // Quiet mode keeps 180s threshold and extends backoff to 1800s
        rt.activity_level = PetActivityLevel::Quiet;
        rt.activity = PetActivity::Idle;
        rt.body.surface = PetSurface::Floor;
        assert_eq!(
            rt.evaluate_deep_idle_sleep(t_wake + Duration::from_secs(179), false),
            (false, false)
        );
        let t_quiet = t_wake + Duration::from_secs(180);
        assert_eq!(rt.evaluate_deep_idle_sleep(t_quiet, false), (true, true));
        assert_eq!(
            rt.next_autonomy_at.saturating_duration_since(t_quiet),
            Duration::from_secs(1800)
        );

        // Lively mode never enters deep sleep even after 10 minutes idle,
        // and its awake autonomy cadence is shorter/livelier than Balanced & Quiet
        rt.record_user_activity(t_quiet);
        rt.activity_level = PetActivityLevel::Lively;
        assert_eq!(
            rt.evaluate_deep_idle_sleep(t_quiet + Duration::from_secs(600), false),
            (false, false)
        );
        assert!(!rt.body.sleeping);
        for _ in 0..20 {
            rt.activity_level = PetActivityLevel::Lively;
            let lively_d = rt.next_autonomy_delay();
            assert!(
                lively_d >= Duration::from_secs(16) && lively_d <= Duration::from_secs(32),
                "lively delay {lively_d:?} out of 16..=32s"
            );
            rt.activity_level = PetActivityLevel::Balanced;
            let balanced_d = rt.next_autonomy_delay();
            assert!(
                balanced_d >= Duration::from_secs(25) && balanced_d <= Duration::from_secs(48),
                "balanced delay {balanced_d:?} out of 25..=48s"
            );
            rt.activity_level = PetActivityLevel::Quiet;
            let quiet_d = rt.next_autonomy_delay();
            assert!(
                quiet_d >= Duration::from_secs(60) && quiet_d <= Duration::from_secs(120),
                "quiet delay {quiet_d:?} out of 60..=120s"
            );
        }
    }

    #[test]
    fn balanced_stays_awake_when_cursor_is_active_despite_old_user_interaction() {
        let t0 = Instant::now();
        let mut rt = PetRuntime::new_at(t0);
        rt.active = true;
        rt.body.surface = PetSurface::Floor;
        rt.activity = PetActivity::Idle;
        rt.activity_level = PetActivityLevel::Balanced;
        rt.last_user_interaction_at = t0;
        rt.last_cursor_pos = Some((100.0, 100.0));
        rt.last_cursor_active_at = t0;

        // User hasn't clicked ZMemo for > 10 minutes, but actively moved the cursor recently
        let t_cursor_move = t0 + Duration::from_secs(680);
        assert!(rt.update_cursor_presence(Some((260.0, 180.0)), t_cursor_move));
        assert_eq!(rt.last_cursor_active_at, t_cursor_move);

        let t_check = t0 + Duration::from_secs(700);
        assert_eq!(rt.evaluate_deep_idle_sleep(t_check, false), (false, false));
        assert!(!rt.deep_sleep_active);
        assert!(!rt.body.sleeping);
    }

    #[test]
    fn balanced_deep_sleep_at_300s_and_cursor_return_wake_respects_night_sleep() {
        let t0 = Instant::now();
        let mut rt = PetRuntime::new_at(t0);
        rt.active = true;
        rt.routine_enabled = true;
        rt.body.surface = PetSurface::Floor;
        rt.activity = PetActivity::Idle;
        rt.activity_level = PetActivityLevel::Balanced;
        rt.last_cursor_pos = Some((300.0, 300.0));
        rt.last_cursor_active_at = t0;
        rt.last_user_interaction_at = t0;

        // Both interaction & cursor idle -> stays awake at 299s, enters deep sleep at 300s
        assert_eq!(
            rt.evaluate_deep_idle_sleep(t0 + Duration::from_secs(299), false),
            (false, false)
        );
        let t_sleep = t0 + Duration::from_secs(300);
        assert_eq!(rt.evaluate_deep_idle_sleep(t_sleep, false), (true, true));
        assert!(rt.deep_sleep_active && rt.body.sleeping);
        assert_eq!(
            rt.next_deep_sleep_cursor_probe_at,
            t_sleep + DEEP_SLEEP_CURSOR_PROBE_INTERVAL
        );
        assert!(rt.should_probe_cursor_in_deep_sleep(false, 14));
        assert!(!rt.should_probe_cursor_in_deep_sleep(true, 14));
        assert!(!rt.should_probe_cursor_in_deep_sleep(false, 2));

        // defer_sampling_deadlines preserves the 30s probe; defer_system_paused_deadlines advances it
        let t_expired = t_sleep + Duration::from_secs(60);
        rt.defer_sampling_deadlines(t_expired);
        assert_eq!(
            rt.next_deep_sleep_cursor_probe_at,
            t_sleep + DEEP_SLEEP_CURSOR_PROBE_INTERVAL
        );
        rt.defer_system_paused_deadlines(t_expired);
        assert_eq!(
            rt.next_deep_sleep_cursor_probe_at,
            t_expired + DEEP_SLEEP_CURSOR_PROBE_INTERVAL
        );

        // Late-night sleep must NOT break on cursor movement
        let t_night = t_sleep + Duration::from_secs(90);
        assert!(rt.is_night_asleep(2));
        assert!(!rt.wake_from_deep_sleep_on_cursor_return(t_night, 2));
        assert!(rt.deep_sleep_active && rt.body.sleeping);

        // Daytime cursor return wakes cleanly and arms quick return-greeting autonomy
        let t_day_return = t_sleep + Duration::from_secs(120);
        assert!(rt.update_cursor_presence(Some((520.0, 420.0)), t_day_return));
        assert!(rt.pending_return_greeting);
        assert!(rt.wake_from_deep_sleep_on_cursor_return(t_day_return, 14));
        assert!(!rt.deep_sleep_active);
        assert!(!rt.body.sleeping);
        assert_ne!(rt.body.pose, "sleep");
        assert_eq!(rt.next_autonomy_at, t_day_return + Duration::from_secs(4));
        assert_eq!(rt.next_mouse_sample_at, t_day_return + Duration::from_secs(2));
        assert_eq!(rt.mouse_sample_interval_secs, 2);
    }

    #[test]
    fn balanced_nap_sleep_duration_stays_within_60_to_120s_below_deep_sleep_threshold() {
        let t0 = Instant::now();
        let mut rt = PetRuntime::new_at(t0);
        rt.active = true;
        rt.body.surface = PetSurface::Floor;
        rt.activity = PetActivity::Idle;

        for _ in 0..40 {
            rt.activity_level = PetActivityLevel::Balanced;
            let balanced_nap = rt.nap_sleep_duration();
            assert!(
                balanced_nap >= Duration::from_secs(60)
                    && balanced_nap <= Duration::from_secs(120),
                "balanced nap {balanced_nap:?} out of 60..=120s"
            );
            assert!(balanced_nap < DEEP_IDLE_SLEEP_THRESHOLD_BALANCED);
            // Waking right after a Balanced nap with activity at t0 never trips deep sleep
            assert_eq!(
                rt.evaluate_deep_idle_sleep(t0 + balanced_nap, false),
                (false, false)
            );

            rt.activity_level = PetActivityLevel::Lively;
            let lively_nap = rt.nap_sleep_duration();
            assert!(
                lively_nap >= Duration::from_secs(45) && lively_nap <= Duration::from_secs(75),
                "lively nap {lively_nap:?} out of 45..=75s"
            );

            rt.activity_level = PetActivityLevel::Quiet;
            assert_eq!(rt.nap_sleep_duration(), Duration::from_secs(1800));
        }
    }

    #[test]
    fn switching_activity_level_wakes_from_nap_and_deep_sleep() {
        let t0 = Instant::now();

        // 1. Balanced ordinary NapSleep -> Lively wakes immediately
        let mut rt = PetRuntime::new_at(t0);
        rt.active = true;
        rt.body.surface = PetSurface::Floor;
        rt.activity = PetActivity::Idle;
        rt.activity_level = PetActivityLevel::Balanced;
        rt.body.sleeping = true;
        rt.deep_sleep_active = false;
        rt.body.pose = "sleep".to_string();
        let t1 = t0 + Duration::from_secs(80);
        assert!(rt.apply_activity_level_setting(PetActivityLevel::Lively, t1, 14));
        assert!(!rt.body.sleeping && !rt.deep_sleep_active);
        assert_ne!(rt.body.pose, "sleep");
        assert_eq!(rt.last_user_interaction_at, t1);
        assert_eq!(rt.last_cursor_active_at, t1);
        assert!(rt.next_autonomy_at <= t1 + Duration::from_secs(10));

        // 2. Balanced deep sleep -> Lively wakes immediately
        rt.activity_level = PetActivityLevel::Balanced;
        rt.body.sleeping = true;
        rt.deep_sleep_active = true;
        rt.body.pose = "sleep".to_string();
        let t2 = t1 + Duration::from_secs(400);
        assert!(rt.apply_activity_level_setting(PetActivityLevel::Lively, t2, 14));
        assert!(!rt.body.sleeping && !rt.deep_sleep_active);
        assert_ne!(rt.body.pose, "sleep");
        assert!(rt.next_autonomy_at <= t2 + Duration::from_secs(10));

        // 3. Quiet deep sleep -> Balanced wakes immediately
        rt.activity_level = PetActivityLevel::Quiet;
        rt.body.sleeping = true;
        rt.deep_sleep_active = true;
        rt.body.pose = "sleep".to_string();
        let t3 = t2 + Duration::from_secs(400);
        assert!(rt.apply_activity_level_setting(PetActivityLevel::Balanced, t3, 14));
        assert!(!rt.body.sleeping && !rt.deep_sleep_active);
        assert_ne!(rt.body.pose, "sleep");
        assert!(rt.next_autonomy_at <= t3 + Duration::from_secs(10));

        // 4. Quiet ordinary NapSleep -> Balanced does not force-wake
        rt.activity_level = PetActivityLevel::Quiet;
        rt.body.sleeping = true;
        rt.deep_sleep_active = false;
        rt.body.pose = "sleep".to_string();
        let t4 = t3 + Duration::from_secs(100);
        assert!(!rt.apply_activity_level_setting(PetActivityLevel::Balanced, t4, 14));
        assert!(rt.body.sleeping && !rt.deep_sleep_active);
    }

    #[test]
    fn quiet_mode_keeps_180s_threshold_1800s_backoff_and_disables_deep_sleep_cursor_probe() {
        let t0 = Instant::now();
        let mut rt = PetRuntime::new_at(t0);
        rt.active = true;
        rt.body.surface = PetSurface::Floor;
        rt.activity = PetActivity::Idle;
        rt.activity_level = PetActivityLevel::Quiet;

        assert_eq!(
            rt.evaluate_deep_idle_sleep(t0 + Duration::from_secs(179), false),
            (false, false)
        );
        let t_sleep = t0 + Duration::from_secs(180);
        assert_eq!(rt.evaluate_deep_idle_sleep(t_sleep, false), (true, true));
        assert_eq!(
            rt.next_autonomy_at.saturating_duration_since(t_sleep),
            Duration::from_secs(1800)
        );

        // Quiet mode NEVER enables the 30s deep-sleep cursor probe or cursor-return wake
        assert!(!rt.should_probe_cursor_in_deep_sleep(false, 14));
        assert!(!rt.wake_from_deep_sleep_on_cursor_return(t_sleep + Duration::from_secs(45), 14));
        assert!(rt.deep_sleep_active && rt.body.sleeping);
    }

    #[test]
    fn fullscreen_interrupted_ordinary_nap_rechecks_fullscreen_while_deep_and_night_sleep_skip_scans()
    {
        let t0 = Instant::now();
        for level in [PetActivityLevel::Balanced, PetActivityLevel::Lively] {
            let mut rt = PetRuntime::new_at(t0);
            rt.active = true;
            rt.routine_enabled = true;
            rt.activity = PetActivity::Idle;
            rt.body.surface = PetSurface::Floor;
            rt.activity_level = level;
            // Ordinary daytime NapSleep (`body.sleeping == true && !deep_sleep_active`)
            rt.body.sleeping = true;
            rt.deep_sleep_active = false;
            rt.next_autonomy_at = t0 + Duration::from_secs(90);

            // 1. Nap expires while fullscreen was not yet detected -> refreshes & runs fullscreen check
            let t_nap_end = t0 + Duration::from_secs(90);
            assert!(rt.should_refresh_on_nap_wake(t_nap_end, false, 14));
            assert!(should_run_fullscreen_check(false, false, true));

            // 2. Fullscreen detected -> deadlines deferred while `body.sleeping` stays true
            rt.defer_system_paused_deadlines(t_nap_end);
            assert!(rt.body.sleeping && !rt.deep_sleep_active);
            assert_eq!(rt.next_autonomy_at, t_nap_end + FULLSCREEN_CHECK_INTERVAL);

            // 3. While fullscreen_active == true, 15s fullscreen exit recheck MUST stay armed & execute!
            assert!(rt.should_recheck_fullscreen_when_idle(true, false, 14));
            assert!(should_run_fullscreen_check(false, false, true));
            // Screen lock still blocks fullscreen checks cleanly
            assert!(!rt.should_recheck_fullscreen_when_idle(true, true, 14));
            assert!(!should_run_fullscreen_check(true, false, true));

            // 4. Once fullscreen exits 15s later, nap wake is immediately due & resumes cleanly
            let t_exit = t_nap_end + FULLSCREEN_CHECK_INTERVAL;
            assert!(rt.should_refresh_on_nap_wake(t_exit, false, 14));
            assert_eq!(rt.evaluate_deep_idle_sleep(t_exit, false), (false, false));
        }

        // Deep sleep performs ZERO fullscreen rechecks even if fullscreen_active is true
        let mut rt_deep = PetRuntime::new_at(t0);
        rt_deep.active = true;
        rt_deep.body.surface = PetSurface::Floor;
        rt_deep.activity = PetActivity::Idle;
        rt_deep.activity_level = PetActivityLevel::Balanced;
        rt_deep.body.sleeping = true;
        rt_deep.deep_sleep_active = true;
        rt_deep.next_autonomy_at = t0;
        assert!(!rt_deep.should_recheck_fullscreen_when_idle(true, false, 14));
        assert!(!rt_deep.should_refresh_on_nap_wake(t0, false, 14));
        assert!(!should_run_fullscreen_check(false, false, false));

        // Late-night sleep performs ZERO fullscreen rechecks or nap-wake refreshes
        let mut rt_night = PetRuntime::new_at(t0);
        rt_night.active = true;
        rt_night.routine_enabled = true;
        rt_night.body.surface = PetSurface::Floor;
        rt_night.activity = PetActivity::Idle;
        rt_night.body.sleeping = true;
        rt_night.deep_sleep_active = false;
        rt_night.next_autonomy_at = t0;
        assert!(rt_night.is_night_asleep(2));
        assert!(!rt_night.should_recheck_fullscreen_when_idle(true, false, 2));
        assert!(!rt_night.should_refresh_on_nap_wake(t0, false, 2));
        assert!(!should_run_fullscreen_check(false, false, false));
    }

    #[test]
    fn floor_idle_never_enumerates_windows_and_pacing_adapts_by_activity() {
        // Idle on Floor: ZERO proactive OS window enumeration across awake, sleeping, non-interactive
        assert!(!should_enumerate_perch_windows(
            PetActivity::Idle,
            PetSurface::Floor,
            false,
            true,
            true,
            PetDesktopZoneMode::Free
        ));
        assert!(!should_enumerate_perch_windows(
            PetActivity::Idle,
            PetSurface::Floor,
            true,
            true,
            true,
            PetDesktopZoneMode::Free
        ));
        assert!(!should_enumerate_perch_windows(
            PetActivity::Idle,
            PetSurface::Floor,
            false,
            false,
            true,
            PetDesktopZoneMode::Free
        ));

        // WindowTop idle enumerates ONLY when force_perch_refresh (every 2.5s or ZMemo move)
        assert!(!should_enumerate_perch_windows(
            PetActivity::Idle,
            PetSurface::WindowTop,
            false,
            true,
            false,
            PetDesktopZoneMode::Free
        ));
        assert!(should_enumerate_perch_windows(
            PetActivity::Idle,
            PetSurface::WindowTop,
            false,
            true,
            true,
            PetDesktopZoneMode::Free
        ));

        // Active climb / airborne always enumerate in Free mode, NEVER in BottomStrip mode
        assert!(should_enumerate_perch_windows(
            PetActivity::Climbing,
            PetSurface::ClimbLeft,
            false,
            true,
            false,
            PetDesktopZoneMode::Free
        ));
        assert!(should_enumerate_perch_windows(
            PetActivity::Airborne {
                allow_wall_catch: true
            },
            PetSurface::Air,
            false,
            true,
            false,
            PetDesktopZoneMode::Free
        ));
        assert!(!should_enumerate_perch_windows(
            PetActivity::Airborne {
                allow_wall_catch: false
            },
            PetSurface::Air,
            false,
            true,
            true,
            PetDesktopZoneMode::BottomStrip
        ));

        // Screen-edge climbing, distant WalkToClimb, and ZMemo-anchored perches avoid OS scans
        let t_climb = Instant::now();
        let window_target = ClimbTarget {
            edge_x: 400.0,
            approach_x: 420.0,
            kind: ClimbTargetKind::WindowEdge {
                window: ExternalWindowRect::external(400.0, 120.0, 500.0, 400.0),
                side: DockSide::Left,
            },
        };
        let screen_edge_target = ClimbTarget {
            edge_x: 0.0,
            approach_x: 0.0,
            kind: ClimbTargetKind::ScreenOuterEdge {
                monitor_index: 0,
                side: DockSide::Left,
            },
        };
        assert_eq!(
            plan_perch_window_refresh(
                PetActivity::Climbing,
                PetSurface::ClimbLeft,
                true,
                false,
                false,
                false,
                PetDesktopZoneMode::Free
            ),
            PerchRefreshPlan::None
        );
        assert_eq!(
            plan_perch_window_refresh(
                PetActivity::Climbing,
                PetSurface::ClimbLeft,
                false,
                true,
                false,
                false,
                PetDesktopZoneMode::Free
            ),
            PerchRefreshPlan::ZMemoOnly
        );
        assert_eq!(
            plan_perch_window_refresh(
                PetActivity::Mantling,
                PetSurface::ClimbRight,
                false,
                true,
                false,
                false,
                PetDesktopZoneMode::Free
            ),
            PerchRefreshPlan::ZMemoOnly
        );
        assert_eq!(
            plan_perch_window_refresh(
                PetActivity::WalkToClimb {
                    target: screen_edge_target,
                    until: t_climb + Duration::from_secs(4),
                },
                PetSurface::Floor,
                false,
                false,
                true,
                false,
                PetDesktopZoneMode::Free
            ),
            PerchRefreshPlan::None
        );
        assert_eq!(
            plan_perch_window_refresh(
                PetActivity::WalkToClimb {
                    target: window_target,
                    until: t_climb + Duration::from_secs(4),
                },
                PetSurface::Floor,
                false,
                false,
                false,
                false,
                PetDesktopZoneMode::Free
            ),
            PerchRefreshPlan::None
        );
        assert_eq!(
            plan_perch_window_refresh(
                PetActivity::WalkToClimb {
                    target: window_target,
                    until: t_climb + Duration::from_secs(4),
                },
                PetSurface::Floor,
                false,
                false,
                true,
                false,
                PetDesktopZoneMode::Free
            ),
            PerchRefreshPlan::All
        );
        assert_eq!(
            plan_perch_window_refresh(
                PetActivity::Strolling {
                    until: t_climb + Duration::from_secs(3),
                },
                PetSurface::WindowTop,
                false,
                true,
                false,
                false,
                PetDesktopZoneMode::Free
            ),
            PerchRefreshPlan::ZMemoOnly
        );
        assert_eq!(
            plan_perch_window_refresh(
                PetActivity::Strolling {
                    until: t_climb + Duration::from_secs(3),
                },
                PetSurface::WindowTop,
                false,
                false,
                false,
                false,
                PetDesktopZoneMode::Free
            ),
            PerchRefreshPlan::All
        );
    }

    #[test]
    fn focus_mode_transition_cleans_up_residual_interactions_and_restores_cleanly() {
        let t0 = Instant::now();
        let mut rt = PetRuntime::new_at(t0);
        rt.active = true;
        rt.dragging = true;
        rt.drag_started_at = Some(t0);
        rt.body.surface = PetSurface::Drag;
        rt.body.drag_tilt_deg = 14.0;
        rt.body.chasing_cursor = true;
        rt.body.ball_active = true;
        rt.body.active_micro_event = Some(PetMicroEventDto {
            id: "ev-1".to_string(),
            kind: "coin".to_string(),
            title: "小鱼干".to_string(),
            bubble_text: "捡到小鱼干".to_string(),
            coin_reward: 8,
        });

        // Normal -> Ghost clears active drag, chase, ball, and micro-event, and drops cleanly to air
        assert!(rt.apply_focus_mode_transition(PetFocusMode::Ghost, t0 + Duration::from_secs(1)));
        assert_eq!(rt.focus_mode, PetFocusMode::Ghost);
        assert_eq!(rt.body.focus_mode, "ghost");
        assert!(!rt.dragging);
        assert!(rt.drag_started_at.is_none());
        assert_eq!(rt.body.drag_tilt_deg, 0.0);
        assert!(!rt.body.chasing_cursor);
        assert!(!rt.body.ball_active);
        assert!(rt.body.active_micro_event.is_none());
        assert_eq!(rt.body.surface, PetSurface::Air);
        assert!(matches!(rt.activity, PetActivity::Airborne { allow_wall_catch: false }));

        // Ghost -> Muted clears residual speech bubble
        rt.body.bubble_text = Some("测试气泡".to_string());
        rt.bubble_clear_at = Some(t0 + Duration::from_secs(10));
        assert!(rt.apply_focus_mode_transition(PetFocusMode::Muted, t0 + Duration::from_secs(2)));
        assert_eq!(rt.focus_mode, PetFocusMode::Muted);
        assert!(rt.body.bubble_text.is_none());
        assert!(rt.bubble_clear_at.is_none());

        // Muted -> Hidden resets activity to Idle and pauses sedentary tracking
        rt.body.chasing_cursor = true;
        rt.body.bubble_text = Some("隐藏前残留".to_string());
        assert!(rt.apply_focus_mode_transition(PetFocusMode::Hidden, t0 + Duration::from_secs(3)));
        assert_eq!(rt.focus_mode, PetFocusMode::Hidden);
        assert_eq!(rt.activity, PetActivity::Idle);
        assert!(!rt.body.chasing_cursor);
        assert!(rt.body.bubble_text.is_none());

        // Hidden -> Normal restores activity tracking & mouse sample cadence
        let t_restore = t0 + Duration::from_secs(30);
        assert!(rt.apply_focus_mode_transition(PetFocusMode::Normal, t_restore));
        assert_eq!(rt.focus_mode, PetFocusMode::Normal);
        assert_eq!(rt.body.focus_mode, "normal");
        assert_eq!(rt.mouse_sample_interval_secs, 2);
        assert_eq!(rt.next_mouse_sample_at, t_restore + Duration::from_secs(2));
    }

    #[test]
    fn adaptive_motion_pacing_matches_activities() {
        // Adaptive motion frame pacing (strictly <= 30fps / 33ms hard perf redline)
        let t = Instant::now();
        assert_eq!(
            motion_frame_interval(PetActivity::Idle, true, false),
            Some(Duration::from_millis(33))
        );
        assert_eq!(
            motion_frame_interval(
                PetActivity::Airborne {
                    allow_wall_catch: false
                },
                false,
                false
            ),
            Some(Duration::from_millis(33))
        );
        assert_eq!(
            motion_frame_interval(
                PetActivity::Strolling {
                    until: t + Duration::from_secs(3)
                },
                false,
                false
            ),
            Some(Duration::from_millis(33))
        );
        assert_eq!(
            motion_frame_interval(PetActivity::Climbing, false, false),
            Some(Duration::from_millis(33))
        );
        assert_eq!(
            motion_frame_interval(PetActivity::Chasing { still_since: None }, false, false),
            Some(Duration::from_millis(33))
        );
        assert_eq!(
            motion_frame_interval(PetActivity::Chasing { still_since: Some(t) }, false, true),
            Some(Duration::from_millis(500))
        );

        // Climb request with no climbable edge must advance next_autonomy_at (prevents tight retry loop)
        let mut rt = PetRuntime::new_at(t);
        rt.next_autonomy_at = t;
        let snapped = rt.start_climb_request(t, &[], &[], false);
        assert!(snapped.is_none());
        assert!(rt.next_autonomy_at > t);
    }

    #[test]
    fn focus_mode_muted_suppresses_bubbles_and_bottom_strip_slides_smoothly() {
        let t0 = Instant::now();
        let monitors = vec![MonitorRect::simple(0.0, 0.0, 1920.0, 1080.0, true)];
        let mut rt = PetRuntime::new_at(t0);
        rt.body.x = 50.0;
        rt.body.y = 1080.0 - PET_WINDOW_SIZE;
        rt.body.surface = PetSurface::Floor;
        rt.body.bubble_text = Some("你好呀".to_string());

        rt.focus_mode = PetFocusMode::Normal;
        assert_eq!(rt.dto().focus_mode, "normal");
        assert_eq!(rt.dto().bubble_text.as_deref(), Some("你好呀"));

        rt.focus_mode = PetFocusMode::Muted;
        assert_eq!(rt.dto().focus_mode, "muted");
        assert_eq!(rt.dto().bubble_text, None, "muted mode must suppress bubbles");

        rt.focus_mode = PetFocusMode::Ghost;
        assert_eq!(rt.dto().focus_mode, "ghost");

        // Switching to bottom-strip center (60% -> min_x = 384) smoothly initiates walk without teleport
        rt.zone_mode = PetDesktopZoneMode::BottomStrip;
        rt.strip_width_pct = 60;
        rt.strip_align = PetStripAlign::Center;
        let started_slide = rt.ensure_inside_bottom_strip_smooth(t0, &monitors);
        assert!(started_slide);
        assert!((rt.body.x - 50.0).abs() < 1e-6, "must not teleport x immediately");
        assert!(matches!(rt.activity, PetActivity::DodgeCorner { target_x, .. } if (target_x - 384.0).abs() < 1e-6));
    }

    #[test]
    fn p2_micro_event_suppression_single_claim_dedup_and_expiry() {
        let t0 = Instant::now();
        let today = CivilDate::new(2026, 7, 13).unwrap();
        let mut rt = PetRuntime::new_at(t0);
        rt.event_frequency = PetEventFrequency::Active;
        rt.next_micro_event_at = Some(t0);

        // Suppressed in focus modes (hidden / ghost / muted), sleeping, fullscreen, locked, typing, reminder, pomodoro, hook
        for mode in [PetFocusMode::Hidden, PetFocusMode::Ghost, PetFocusMode::Muted] {
            rt.focus_mode = mode;
            assert!(!rt.can_trigger_micro_event(t0, false, false, false));
        }
        rt.focus_mode = PetFocusMode::Normal;
        rt.body.sleeping = true;
        assert!(!rt.can_trigger_micro_event(t0, false, false, false));
        rt.body.sleeping = false;
        assert!(!rt.can_trigger_micro_event(t0, true, false, false));
        assert!(!rt.can_trigger_micro_event(t0, false, true, false));
        assert!(!rt.can_trigger_micro_event(t0, false, false, true));

        rt.last_typing_at = Some(t0);
        assert!(!rt.can_trigger_micro_event(t0 + Duration::from_secs(7), false, false, false));
        assert!(rt.can_trigger_micro_event(t0 + Duration::from_secs(8), false, false, false));
        rt.last_typing_at = None;

        rt.body.pomodoro_active = true;
        assert!(!rt.can_trigger_micro_event(t0, false, false, false));
        rt.body.pomodoro_active = false;

        rt.body.hook_state = Some("coding".to_string());
        assert!(!rt.can_trigger_micro_event(t0, false, false, false));
        rt.body.hook_state = Some("idle".to_string());
        assert!(rt.can_trigger_micro_event(t0, false, false, false));

        // Holiday fires once on 10-24, then next due event on same day is non-holiday
        let programmers_day = CivilDate::new(2026, 10, 24).unwrap();
        rt.next_micro_event_at = Some(t0);
        assert!(rt.evaluate_micro_event(t0, programmers_day, false, false, false));
        assert_eq!(rt.last_holiday_shown_date, Some(programmers_day));
        assert!(rt.body.bubble_text.as_deref().unwrap_or("").contains("1024"));
        assert!(rt.body.active_micro_event.is_none());

        // Trigger a clickable coin event & verify single-claim dedup + expiry
        rt.body.bubble_text = None;
        rt.body.active_micro_event = Some(PetMicroEventDto {
            id: "coin-test-1".to_string(),
            kind: "coin".to_string(),
            title: "测试金币".to_string(),
            bubble_text: "捡到测试金币".to_string(),
            coin_reward: 12,
        });
        rt.micro_event_expires_at = Some(t0 + MICRO_EVENT_LIFETIME);

        // Wrong ID rejected without clearing active event
        assert!(rt.take_claimable_micro_event("wrong-id", t0 + Duration::from_secs(1)).is_err());
        assert!(rt.body.active_micro_event.is_some());

        // Matching ID succeeds once and clears immediately (prevents double-claim!)
        let claimed = rt
            .take_claimable_micro_event("coin-test-1", t0 + Duration::from_secs(2))
            .expect("first claim must succeed");
        assert_eq!(claimed.coin_reward, 12);
        assert!(rt.body.active_micro_event.is_none());
        assert!(rt.take_claimable_micro_event("coin-test-1", t0 + Duration::from_secs(3)).is_err());

        // Expired coin event (> 45s) is rejected cleanly
        rt.body.active_micro_event = Some(PetMicroEventDto {
            id: "coin-test-2".to_string(),
            kind: "coin".to_string(),
            title: "过期金币".to_string(),
            bubble_text: "即将过期".to_string(),
            coin_reward: 10,
        });
        rt.micro_event_expires_at = Some(t0 + MICRO_EVENT_LIFETIME);
        assert!(rt
            .take_claimable_micro_event("coin-test-2", t0 + MICRO_EVENT_LIFETIME + Duration::from_secs(1))
            .is_err());
        assert!(rt.body.active_micro_event.is_none());

        // Normal day with frequency == Off never schedules
        rt.event_frequency = PetEventFrequency::Off;
        rt.next_micro_event_at = Some(t0);
        assert!(!rt.evaluate_micro_event(t0, today, false, false, false));
        assert!(rt.next_micro_event_at.is_none());

        // When pet_rpg_enabled == false, coin micro-events are never spawned & active coin is hidden in DTO
        rt.event_frequency = PetEventFrequency::Active;
        rt.rpg_enabled = false;
        for step in 0..20_u64 {
            rt.body.bubble_text = None;
            rt.body.active_micro_event = None;
            rt.next_micro_event_at = Some(t0 + Duration::from_secs(step));
            assert!(rt.evaluate_micro_event(t0 + Duration::from_secs(step), today, false, false, false));
            assert!(
                rt.body.active_micro_event.is_none(),
                "coin micro-event must never spawn when pet_rpg_enabled == false"
            );
        }
        rt.body.active_micro_event = Some(PetMicroEventDto {
            id: "coin-hidden".to_string(),
            kind: "coin".to_string(),
            title: "t".to_string(),
            bubble_text: "捡到闪光小鱼干啦".to_string(),
            coin_reward: 10,
        });
        rt.body.bubble_text = Some("捡到闪光小鱼干啦".to_string());
        rt.bubble_clear_at = Some(t0 + Duration::from_secs(8));
        assert!(
            rt.dto().active_micro_event.is_none(),
            "active coin event must not leak into DTO when RPG is disabled"
        );
        // Turning RPG off also clears the matching coin bubble text & timer
        rt.rpg_enabled = true;
        assert!(rt.apply_rpg_enabled_setting(false));
        assert!(rt.body.active_micro_event.is_none());
        assert!(rt.body.bubble_text.is_none());
        assert!(rt.bubble_clear_at.is_none());
    }

    #[test]
    fn p2_sedentary_reminder_threshold_and_10min_rest_reset() {
        let t0 = Instant::now();
        let mut tracker = SedentaryTracker::new(t0);

        // Disabled when 0
        assert!(tracker.evaluate(t0 + Duration::from_secs(120 * 60), 0, false, false).is_none());

        // Re-start active session at t0, work 40 min, rest 5 min (< 10 min) -> does NOT reset!
        let mut tracker = SedentaryTracker::new(t0);
        assert!(tracker.evaluate(t0 + Duration::from_secs(40 * 60), 60, true, false).is_none());
        assert!(tracker.evaluate(t0 + Duration::from_secs(45 * 60), 60, false, false).is_none());
        // At t0 + 60 min (total continuous >= 60m), fires and resets!
        let fired = tracker.evaluate(t0 + Duration::from_secs(60 * 60), 60, false, false);
        assert_eq!(
            fired.as_deref(),
            Some("已经连续忙了 60 分钟啦，喝口水活动一下肩膀吧～")
        );
        // Immediately after firing, does not re-fire
        assert!(tracker.evaluate(t0 + Duration::from_secs(61 * 60), 60, false, false).is_none());

        // Work 40 min, then rest for 10 full minutes -> resets continuous session clock!
        let t1 = t0 + Duration::from_secs(100 * 60);
        let mut tracker2 = SedentaryTracker::new(t1);
        assert!(tracker2.evaluate(t1 + Duration::from_secs(40 * 60), 60, true, false).is_none());
        // Resume after 10 min rest at t1 + 50 min
        assert!(tracker2.evaluate(t1 + Duration::from_secs(50 * 60), 60, false, false).is_none());
        // At t1 + 65 min (only 15 min since resuming) must NOT fire!
        assert!(tracker2.evaluate(t1 + Duration::from_secs(65 * 60), 60, false, false).is_none());
        // At t1 + 110 min (60 min since resuming at t1 + 50m) fires!
        let fired2 = tracker2.evaluate(t1 + Duration::from_secs(110 * 60), 60, false, false);
        assert!(fired2.is_some());

        // Suppressed while typing -> retries cleanly after 30s once clear
        let t2 = t0 + Duration::from_secs(300 * 60);
        let mut tracker3 = SedentaryTracker::new(t2);
        assert!(tracker3.evaluate(t2 + Duration::from_secs(90 * 60), 90, false, true).is_none());
        assert!(tracker3
            .evaluate(t2 + Duration::from_secs(90 * 60 + 10), 90, false, false)
            .is_none());
        let delayed = tracker3.evaluate(t2 + Duration::from_secs(90 * 60 + 30), 90, false, false);
        assert_eq!(
            delayed.as_deref(),
            Some("已经连续忙了 90 分钟啦，喝口水活动一下肩膀吧～")
        );
    }

    #[test]
    fn p2_system_metrics_high_cpu_and_low_battery_cooldowns_and_suppression() {
        let t0 = Instant::now();
        let mut rt = PetRuntime::new_at(t0);

        // Default OFF -> never triggers
        let high_cpu = SystemMetricsSnapshot {
            cpu_load_pct: Some(92.0),
            battery_pct: Some(15),
            on_ac_power: Some(false),
        };
        assert!(!rt.evaluate_system_metrics(t0, high_cpu, false, false, false));

        // Enable metrics: exact >75% CPU threshold (75.0 does NOT trigger; 75.1 triggers on 2nd 15s sample)
        rt.system_metrics_enabled = true;
        let cpu_boundary = SystemMetricsSnapshot {
            cpu_load_pct: Some(75.0),
            battery_pct: None,
            on_ac_power: None,
        };
        assert!(!rt.evaluate_system_metrics(t0, cpu_boundary, false, false, false));
        assert!(!rt.evaluate_system_metrics(t0 + Duration::from_secs(15), cpu_boundary, false, false, false));

        // 1st >75% CPU sample does not fire yet (needs 2 consecutive > 75%)
        let cpu_only = SystemMetricsSnapshot {
            cpu_load_pct: Some(75.5),
            battery_pct: None,
            on_ac_power: None,
        };
        assert!(!rt.evaluate_system_metrics(t0 + Duration::from_secs(30), cpu_only, false, false, false));
        // 2nd consecutive >75% CPU sample fires exact care bubble
        assert!(rt.evaluate_system_metrics(t0 + Duration::from_secs(45), cpu_only, false, false, false));
        assert_eq!(
            rt.body.bubble_text.as_deref(),
            Some("电脑正在努力搬砖中，我也来打气！")
        );
        rt.body.bubble_text = None;

        // Within 10-min cooldown -> suppressed even after 2 consecutive high samples
        assert!(!rt.evaluate_system_metrics(t0 + Duration::from_secs(60), cpu_only, false, false, false));
        assert!(!rt.evaluate_system_metrics(t0 + Duration::from_secs(75), cpu_only, false, false, false));

        // Low battery boundary: 20% does NOT trigger (strict < 20%); on AC power -> ignored; <20% off AC -> fires
        let bat_20_dc = SystemMetricsSnapshot {
            cpu_load_pct: Some(10.0),
            battery_pct: Some(20),
            on_ac_power: Some(false),
        };
        assert!(!rt.evaluate_system_metrics(t0 + Duration::from_secs(90), bat_20_dc, false, false, false));

        let low_bat_ac = SystemMetricsSnapshot {
            cpu_load_pct: Some(10.0),
            battery_pct: Some(18),
            on_ac_power: Some(true),
        };
        assert!(!rt.evaluate_system_metrics(t0 + Duration::from_secs(105), low_bat_ac, false, false, false));

        let low_bat_dc = SystemMetricsSnapshot {
            cpu_load_pct: Some(10.0),
            battery_pct: Some(19),
            on_ac_power: Some(false),
        };
        // Suppressed in fullscreen or ghost/muted
        assert!(!rt.evaluate_system_metrics(t0 + Duration::from_secs(120), low_bat_dc, true, false, false));
        rt.focus_mode = PetFocusMode::Ghost;
        assert!(!rt.evaluate_system_metrics(t0 + Duration::from_secs(120), low_bat_dc, false, false, false));
        rt.focus_mode = PetFocusMode::Normal;

        assert!(rt.evaluate_system_metrics(t0 + Duration::from_secs(135), low_bat_dc, false, false, false));
        assert_eq!(
            rt.body.bubble_text.as_deref(),
            Some("电量低于 20% 啦，记得插电哦～")
        );
        rt.body.bubble_text = None;
        // Within 20-min cooldown -> suppressed
        assert!(!rt.evaluate_system_metrics(t0 + Duration::from_secs(600), low_bat_dc, false, false, false));

        // Sleep-pause ONLY defers sampling timers and preserves next_autonomy_at (NapSleep wakes on schedule!)
        let now_paused = t0 + Duration::from_secs(700);
        rt.next_mouse_sample_at = t0;
        rt.next_metrics_sample_at = t0;
        rt.next_autonomy_at = t0;
        rt.defer_sampling_deadlines(now_paused);
        assert!(rt.next_mouse_sample_at > now_paused);
        assert!(rt.next_metrics_sample_at > now_paused);
        assert_eq!(rt.next_autonomy_at, t0, "ordinary sleep must NOT push next_autonomy_at forward");

        // System-pause (hidden/locked/fullscreen) defers sampling AND autonomy/micro-event deadlines
        rt.next_mouse_sample_at = t0;
        rt.next_metrics_sample_at = t0;
        rt.next_micro_event_at = Some(t0);
        rt.next_autonomy_at = t0;
        rt.defer_system_paused_deadlines(now_paused);
        assert!(rt.next_mouse_sample_at > now_paused);
        assert!(rt.next_metrics_sample_at > now_paused);
        assert!(rt.next_micro_event_at.unwrap() > now_paused);
        assert!(rt.next_autonomy_at > now_paused);
    }

    #[test]
    fn mixed_dpi_drag_scale_stays_consistent_and_oscillation_free_across_seam() {
        let mut mon_1x = MonitorRect::simple(0.0, 0.0, 1920.0, 1080.0, true);
        mon_1x.scale_factor = 1.0;
        let mut mon_2x = MonitorRect::simple(1920.0, 0.0, 3840.0, 2160.0, false);
        mon_2x.scale_factor = 2.0;
        let monitors = vec![mon_1x, mon_2x];

        // Grabbed near right edge of a 156px logical pet window (anchor_x = 120 -> center is 42*scale left of cursor).
        let anchor = (120.0, 78.0);
        let win_size = PET_WINDOW_SIZE;

        // 1. Inside 1x monitor: scale is 1.0.
        let s1 = resolve_drag_anchor_scale(&monitors, (1000.0, 500.0), anchor, win_size, 1.0);
        assert_eq!(s1, 1.0);

        // 2. Just across seam on 2x monitor (cx=1925): window center at 1x is 1883 (still on 1x),
        // so holding prev_scale=1.0 stays a stable fixed point with ZERO seam jump or ping-pong!
        let s2 = resolve_drag_anchor_scale(&monitors, (1925.0, 500.0), anchor, win_size, s1);
        assert_eq!(s2, 1.0);
        let x2 = 1925.0 - anchor.0 * s2;
        assert!((x2 + anchor.0 * s2 - 1925.0).abs() < 1e-6);
        assert_eq!(
            monitor_scale_at(&monitors, x2 + win_size * s2 * 0.5, 500.0),
            s2
        );

        // 3. Well into 2x monitor (cx=2100): both cursor and window center are on 2x -> switches cleanly to 2.0.
        let s3 = resolve_drag_anchor_scale(&monitors, (2100.0, 500.0), anchor, win_size, s2);
        assert_eq!(s3, 2.0);
        let x3 = 2100.0 - anchor.0 * s3;
        assert!((x3 + anchor.0 * s3 - 2100.0).abs() < 1e-6);
        assert_eq!(
            monitor_scale_at(&monitors, x3 + win_size * s3 * 0.5, 500.0),
            s3
        );

        // 4. Dragging back into 1x monitor (cx=1800): both cursor and window center on 1x -> switches cleanly to 1.0.
        let s4 = resolve_drag_anchor_scale(&monitors, (1800.0, 500.0), anchor, win_size, s3);
        assert_eq!(s4, 1.0);
    }

    #[test]
    fn windows_hidpi_velocity_and_cursor_thresholds_scale_while_macos_stays_1x() {
        // Climb hop-off velocity
        assert_eq!(compute_climb_hop_off_velocity(100.0, 300.0, 1.0), (-140.0, -160.0));
        assert_eq!(compute_climb_hop_off_velocity(500.0, 300.0, 1.0), (140.0, -160.0));
        assert_eq!(compute_climb_hop_off_velocity(100.0, 300.0, 2.0), (-280.0, -320.0));
        assert_eq!(compute_climb_hop_off_velocity(500.0, 300.0, 1.5), (210.0, -240.0));

        // Cursor movement & charge distance thresholds
        assert_eq!(scaled_cursor_move_threshold(1.0), 12.0);
        assert_eq!(scaled_cursor_move_threshold(2.0), 24.0);
        assert_eq!(scaled_mouse_charge_distance(1.0), 24.0);
        assert_eq!(scaled_mouse_charge_distance(1.5), 36.0);
        assert_eq!(scaled_mouse_charge_distance(2.0), 48.0);

        // Verify `update_cursor_presence_scaled` honors 2x DPI threshold (18px ignored at 2x, 24px accepted)
        let t0 = Instant::now();
        let mut rt = PetRuntime::new_at(t0);
        assert!(!rt.update_cursor_presence_scaled(Some((100.0, 100.0)), 2.0, t0));
        assert!(!rt.update_cursor_presence_scaled(
            Some((118.0, 100.0)),
            2.0,
            t0 + Duration::from_secs(1)
        ));
        assert!(rt.update_cursor_presence_scaled(
            Some((124.0, 100.0)),
            2.0,
            t0 + Duration::from_secs(2)
        ));
    }

    #[test]
    fn w11_desktop_pet_dto_serde_defaults_and_roundtrip() {
        use crate::db::PetToyStateDto;

        let t0 = Instant::now();
        let rt = PetRuntime::new_at(t0);
        let mut legacy = serde_json::to_value(rt.dto_at(t0, 14)).unwrap();
        let obj = legacy.as_object_mut().unwrap();
        obj.remove("activeToy");
        obj.remove("sceneBadge");
        obj.remove("skitProp");

        let parsed_legacy: DesktopPetStateDto = serde_json::from_value(legacy).unwrap();
        assert_eq!(parsed_legacy.active_toy, None);
        assert_eq!(parsed_legacy.scene_badge, None);
        assert_eq!(parsed_legacy.skit_prop, None);

        let mut rt2 = PetRuntime::new_at(t0);
        rt2.body.active_toy = Some(PetToyStateDto {
            kind: "butterfly".to_string(),
            x: 84.5,
            y: 42.0,
            vx: 18.2,
            vy: -9.5,
            visible: true,
            clickable: true,
            phase: 2,
            count: 1,
            caught: false,
        });
        rt2.body.scene_badge = Some("sparkle".to_string());
        rt2.body.skit_prop = Some("box-hide".to_string());

        let serialized = serde_json::to_value(rt2.dto_at(t0, 14)).unwrap();
        assert_eq!(serialized["activeToy"]["kind"], "butterfly");
        assert_eq!(serialized["activeToy"]["clickable"], true);
        assert_eq!(serialized["activeToy"]["phase"], 2);
        assert_eq!(serialized["activeToy"]["count"], 1);
        assert_eq!(serialized["activeToy"]["caught"], false);
        assert_eq!(serialized["sceneBadge"], "sparkle");
        assert_eq!(serialized["skitProp"], "box-hide");

        let roundtrip: DesktopPetStateDto = serde_json::from_value(serialized).unwrap();
        assert_eq!(roundtrip.active_toy, rt2.body.active_toy);
        assert_eq!(roundtrip.scene_badge.as_deref(), Some("sparkle"));
        assert_eq!(roundtrip.skit_prop.as_deref(), Some("box-hide"));
    }

    #[test]
    fn w11_toy_laser_tracks_cursor_falls_back_pounces_and_ends_at_9s() {
        let monitors = vec![MonitorRect::simple(0.0, 0.0, 1440.0, 900.0, true)];
        let t0 = Instant::now();
        let mut rt = PetRuntime::new_at(t0);
        rt.body.x = 400.0;
        rt.body.y = 900.0 - PET_WINDOW_SIZE;
        rt.body.surface = PetSurface::Floor;
        rt.body.affection = 20;

        assert!(rt.start_toy_laser(t0, &monitors, Some((760.0, 820.0))));
        assert_eq!(rt.activity, PetActivity::PlayingToy);
        assert_eq!(
            rt.body.active_toy.as_ref().map(|t| t.kind.as_str()),
            Some("laser")
        );
        assert_eq!(rt.body.active_toy.as_ref().map(|t| t.clickable), Some(false));

        // 1. Cursor moves inside monitor work area -> pulls laser target & pet chases toward it
        let mut saw_run_or_walk = false;
        let mut saw_pounce_and_sparkle = false;
        for step in 1..=90 {
            let now = t0 + Duration::from_millis(step * 33);
            let cur = if step <= 10 {
                Some((780.0 + step as f64 * 4.0, 820.0))
            } else {
                // Keep cursor still so pet catches up and pounces!
                Some((820.0, 820.0))
            };
            rt.step_active_toy(now, 0.033, &monitors, cur, 14);
            if matches!(rt.body.anim.as_str(), "walk" | "run") {
                saw_run_or_walk = true;
            }
            if rt.body.anim == "pounce" && rt.body.scene_badge.as_deref() == Some("sparkle") {
                saw_pounce_and_sparkle = true;
            }
        }
        assert!(saw_run_or_walk, "pet should walk/run chasing laser dot");
        assert!(saw_pounce_and_sparkle, "reaching within 48px should trigger pounce + sparkle");

        // 2. Fallback orbit/hop with no cursor (`None`) in BottomStrip stays strictly inside strip
        let mut rt_strip = PetRuntime::new_at(t0);
        rt_strip.zone_mode = PetDesktopZoneMode::BottomStrip;
        rt_strip.strip_width_pct = 50;
        rt_strip.strip_align = PetStripAlign::Center;
        let (min_x, max_x) = compute_bottom_strip_x_bounds(
            &monitors[0],
            rt_strip.body.effective_window_size(),
            50,
            PetStripAlign::Center,
        );
        rt_strip.body.x = (min_x + max_x) * 0.5;
        rt_strip.body.y = 900.0 - PET_WINDOW_SIZE;
        assert!(rt_strip.start_toy_laser(t0, &monitors, None));
        let mut moved_any = false;
        for step in 1..=80 {
            let t = t0 + Duration::from_millis(step * 50);
            let (moved, _) = rt_strip.step_active_toy(t, 0.033, &monitors, None, 14);
            if moved {
                moved_any = true;
            }
            assert!(
                rt_strip.body.x >= min_x - 0.5 && rt_strip.body.x <= max_x + 0.5,
                "laser chase in BottomStrip must stay inside [{min_x}, {max_x}], got {}",
                rt_strip.body.x
            );
        }
        assert!(moved_any, "fallback laser orbit/hop must never stall when cursor is None");

        // 3. 9s auto-end -> clears active_toy, +2 affection, returns to Idle
        let (_, reward) =
            rt.step_active_toy(t0 + Duration::from_secs(9), 0.033, &monitors, None, 14);
        assert_eq!(reward, 2);
        assert_eq!(rt.body.affection, 22);
        assert_eq!(rt.body.active_toy, None);
        assert_eq!(rt.activity, PetActivity::Idle);
        assert!(rt.next_autonomy_at > t0 + Duration::from_secs(9));
    }

    #[test]
    fn w11_toy_bubbles_multi_pop_and_butterfly_timeout() {
        let monitors = vec![MonitorRect::simple(0.0, 0.0, 1440.0, 900.0, true)];
        let t0 = Instant::now();

        // 1. Bubbles multi-pop (3 -> 2 -> 1 -> caught celebration -> Idle)
        let mut rt = PetRuntime::new_at(t0);
        rt.body.affection = 30;
        assert!(rt.start_toy_floating(t0, &monitors, Some("bubbles"), TOY_FLOATING_DURATION, None));
        assert_eq!(rt.body.active_toy.as_ref().map(|t| t.count), Some(3));
        assert_eq!(rt.body.active_toy.as_ref().map(|t| t.clickable), Some(true));

        // Pop #1: 3 -> 2
        assert_eq!(rt.handle_toy_interact(t0 + Duration::from_millis(300)), 0);
        assert_eq!(rt.body.active_toy.as_ref().map(|t| t.count), Some(2));
        assert_eq!(rt.body.anim, "hop");
        assert_eq!(rt.body.scene_badge.as_deref(), Some("sparkle"));
        assert_eq!(rt.body.bubble_text.as_deref(), Some("啪！戳破一个泡泡～"));

        // Pop #2: 2 -> 1
        assert_eq!(rt.handle_toy_interact(t0 + Duration::from_millis(600)), 0);
        assert_eq!(rt.body.active_toy.as_ref().map(|t| t.count), Some(1));
        assert_eq!(rt.body.active_toy.as_ref().map(|t| t.caught), Some(false));

        // Pop #3 (last bubble): caught = true, clickable = false, +2 affection
        assert_eq!(rt.handle_toy_interact(t0 + Duration::from_millis(900)), 2);
        assert_eq!(rt.body.affection, 32);
        assert_eq!(rt.body.anim, "celebrate");
        assert_eq!(rt.body.pose, "happy");
        assert_eq!(rt.body.scene_badge.as_deref(), Some("sparkle"));
        let toy = rt.body.active_toy.as_ref().unwrap();
        assert!(toy.caught);
        assert!(!toy.clickable);

        // Still visible during ~650ms hold, then cleared cleanly after 650ms
        rt.step_active_toy(t0 + Duration::from_millis(1200), 0.033, &monitors, None, 14);
        assert!(rt.body.active_toy.is_some());
        rt.step_active_toy(t0 + Duration::from_millis(1600), 0.033, &monitors, None, 14);
        assert_eq!(rt.body.active_toy, None);
        assert_eq!(rt.activity, PetActivity::Idle);

        // 2. Butterfly phases at ~10Hz and auto-expires at 8s with cute bubble
        let mut rt_bf = PetRuntime::new_at(t0);
        assert!(rt_bf.start_toy_floating(
            t0,
            &monitors,
            Some("butterfly"),
            TOY_FLOATING_DURATION,
            None
        ));
        let mut seen_phases = std::collections::HashSet::new();
        for i in 1..=15 {
            rt_bf.step_active_toy(
                t0 + Duration::from_millis(i * 33),
                0.033,
                &monitors,
                None,
                14,
            );
            if let Some(t) = &rt_bf.body.active_toy {
                seen_phases.insert(t.phase);
                assert!(t.x >= 24.0 && t.x <= rt_bf.body.window_size - 24.0);
                let expected_min_y = (rt_bf.body.window_size * 0.30).max(58.0);
                let expected_max_y = (rt_bf.body.window_size * 0.62).max(expected_min_y + 20.0);
                assert!(t.y >= expected_min_y - 0.1 && t.y <= expected_max_y + 0.1);
            }
        }
        assert!(seen_phases.contains(&0) && seen_phases.contains(&1) && seen_phases.contains(&2));

        rt_bf.step_active_toy(t0 + Duration::from_secs(8), 0.033, &monitors, None, 14);
        assert_eq!(rt_bf.body.active_toy, None);
        assert_eq!(rt_bf.activity, PetActivity::Idle);
        assert_eq!(
            rt_bf.body.bubble_text.as_deref(),
            Some("飞走啦～下次一定抓到！")
        );
    }

    #[test]
    fn w11_toy_throw_maps_species_and_completes_at_5s() {
        let monitors = vec![MonitorRect::simple(0.0, 0.0, 1440.0, 900.0, true)];
        let t0 = Instant::now();

        let cases = [
            (HabitProfile::Puppy, "frisbee", "sparkle"),
            (HabitProfile::Cat, "paper-plane", "sparkle"),
            (HabitProfile::Pixel, "ufo", "idea"),
        ];

        for (profile, expected_kind, expected_badge) in cases {
            let mut rt = PetRuntime::new_at(t0);
            rt.habit_profile = profile;
            rt.body.affection = 10;
            assert!(rt.start_toy_throw(t0, &monitors));
            assert_eq!(rt.activity, PetActivity::PlayingToy);
            assert_eq!(
                rt.body.active_toy.as_ref().map(|t| t.kind.as_str()),
                Some(expected_kind)
            );
            assert_eq!(rt.body.active_toy.as_ref().map(|t| t.clickable), Some(false));

            // Advance into caught celebration window (~4.5s)
            rt.step_active_toy(t0 + Duration::from_millis(4500), 0.033, &monitors, None, 14);
            assert_eq!(rt.body.active_toy.as_ref().map(|t| t.caught), Some(true));
            assert_eq!(rt.body.scene_badge.as_deref(), Some(expected_badge));

            // Complete at 5s -> +2 affection, cleared, Idle
            let (_, reward) =
                rt.step_active_toy(t0 + Duration::from_secs(5), 0.033, &monitors, None, 14);
            assert_eq!(reward, 2);
            assert_eq!(rt.body.affection, 12);
            assert_eq!(rt.body.active_toy, None);
            assert_eq!(rt.activity, PetActivity::Idle);
        }
    }

    #[test]
    fn w11_skits_peekaboo_treasure_box_prop_play_and_perch_slip() {
        let monitors = vec![MonitorRect::simple(0.0, 0.0, 1440.0, 900.0, true)];
        let t0 = Instant::now();

        // 1. EdgePeekaboo: cursor within 120px immediately scares pet into shy retreat
        let mut rt = PetRuntime::new_at(t0);
        rt.body.x = 10.0;
        rt.body.y = 900.0 - PET_WINDOW_SIZE;
        assert!(rt.start_skit(t0, &monitors, 14, Some(SkitKind::EdgePeekaboo)));
        // Arrive at left edge -> enters Stage 1 (peek-edge + idea)
        rt.step_active_skit(t0 + Duration::from_millis(100), 0.033, &monitors, None, 14);
        assert_eq!(rt.body.skit_prop.as_deref(), Some("peek-edge"));
        assert_eq!(rt.body.scene_badge.as_deref(), Some("idea"));
        // Cursor moves within 120px of pet center -> immediately triggers Stage 2 (shy)
        let cx = rt.body.center_x();
        let cy = rt.body.center_y();
        rt.step_active_skit(
            t0 + Duration::from_millis(300),
            0.033,
            &monitors,
            Some((cx + 40.0, cy)),
            14,
        );
        assert_eq!(rt.body.skit_prop, None);
        assert_eq!(rt.body.anim, "shy");
        assert_eq!(rt.body.bubble_text.as_deref(), Some("哎呀被你发现啦！"));
        // Finishes cleanly after 1.4s
        rt.step_active_skit(t0 + Duration::from_millis(1900), 0.033, &monitors, None, 14);
        assert_eq!(rt.activity, PetActivity::Idle);
        assert_eq!(rt.body.skit_prop, None);
        assert_eq!(rt.body.scene_badge, None);

        // 2. TreasureHunt: alert -> stroll -> dig -> gift-* -> early claim via toy-interact (+2)
        let mut rt_th = PetRuntime::new_at(t0);
        rt_th.habit_profile = HabitProfile::Puppy;
        rt_th.body.x = 500.0;
        rt_th.body.y = 900.0 - PET_WINDOW_SIZE;
        rt_th.body.affection = 15;
        assert!(rt_th.start_skit(t0, &monitors, 14, Some(SkitKind::TreasureHunt)));
        assert_eq!(rt_th.body.anim, "alert");
        assert_eq!(rt_th.body.scene_badge.as_deref(), Some("idea"));
        // Stage 0 -> 1
        rt_th.step_active_skit(t0 + Duration::from_millis(950), 0.033, &monitors, None, 14);
        // Stage 1 -> 2 (force past 1.8s stroll)
        rt_th.step_active_skit(t0 + Duration::from_millis(2850), 0.033, &monitors, None, 14);
        assert_eq!(rt_th.body.anim, "dig");
        // Stage 2 -> 3 (gift presentation)
        rt_th.step_active_skit(t0 + Duration::from_millis(4250), 0.033, &monitors, None, 14);
        assert!(is_gift_badge(rt_th.body.scene_badge.as_deref()));
        // User clicks gift via toy-interact -> claims early with +2 affection + sparkle + celebrate
        let delta = rt_th.handle_toy_interact(t0 + Duration::from_millis(4600));
        assert_eq!(delta, 2);
        assert_eq!(rt_th.body.affection, 17);
        assert_eq!(rt_th.body.anim, "celebrate");
        assert_eq!(rt_th.body.scene_badge.as_deref(), Some("sparkle"));
        // Finishes cleanly
        rt_th.step_active_skit(t0 + Duration::from_millis(5600), 0.033, &monitors, None, 14);
        assert_eq!(rt_th.activity, PetActivity::Idle);
        assert_eq!(rt_th.body.scene_badge, None);

        // 3. BoxAmbush: box-hide -> click pop -> box-pop + +2 affection -> Idle
        let mut rt_box = PetRuntime::new_at(t0);
        rt_box.body.affection = 20;
        assert!(rt_box.start_skit(t0, &monitors, 14, Some(SkitKind::BoxAmbush)));
        assert_eq!(rt_box.body.skit_prop.as_deref(), Some("box-hide"));
        let box_delta = rt_box.handle_toy_interact(t0 + Duration::from_millis(500));
        assert_eq!(box_delta, 2);
        assert_eq!(rt_box.body.affection, 22);
        assert_eq!(rt_box.body.skit_prop.as_deref(), Some("box-pop"));
        assert_eq!(rt_box.body.scene_badge.as_deref(), Some("sparkle"));
        assert_eq!(rt_box.body.bubble_text.as_deref(), Some("啵！吓到你没有～"));
        rt_box.step_active_skit(t0 + Duration::from_millis(2100), 0.033, &monitors, None, 14);
        assert_eq!(rt_box.activity, PetActivity::Idle);
        assert_eq!(rt_box.body.skit_prop, None);

        // 4. PropPlay: prioritizes owned active props, routes cardboard-box to BoxAmbush, falls back when empty
        let mut rt_prop = PetRuntime::new_at(t0);
        rt_prop.body.active_props = vec!["prop-mini-plant".to_string()];
        assert!(rt_prop.start_skit(t0, &monitors, 14, Some(SkitKind::PropPlay)));
        assert_eq!(rt_prop.body.skit_prop.as_deref(), Some("plant-poke"));
        assert_eq!(rt_prop.body.scene_badge.as_deref(), Some("music"));

        rt_prop.body.active_props = vec!["prop-cardboard-box".to_string()];
        assert!(rt_prop.start_skit(t0, &monitors, 14, Some(SkitKind::PropPlay)));
        assert_eq!(rt_prop.body.skit_prop.as_deref(), Some("box-hide"));

        rt_prop.body.active_props = vec!["prop-night-lamp".to_string()];
        assert!(rt_prop.start_skit(t0, &monitors, 23, Some(SkitKind::PropPlay)));
        assert_eq!(rt_prop.body.skit_prop.as_deref(), Some("lamp-cozy"));
        assert_eq!(rt_prop.body.scene_badge.as_deref(), Some("night-moon"));

        rt_prop.body.active_props.clear();
        assert!(rt_prop.start_skit(t0, &monitors, 14, Some(SkitKind::PropPlay)));
        assert!(matches!(
            rt_prop.body.skit_prop.as_deref(),
            Some("coffee-sniff" | "book-read")
        ));

        // 5. PerchSlip: strictly gated to WindowTop
        for roll in 0..24 {
            assert_ne!(
                select_next_skit(PetSurface::Floor, None, roll),
                SkitKind::PerchSlip,
                "PerchSlip must never be selected on Floor"
            );
        }
        let mut rt_slip = PetRuntime::new_at(t0);
        rt_slip.body.surface = PetSurface::WindowTop;
        assert!(rt_slip.start_skit(t0, &monitors, 14, Some(SkitKind::PerchSlip)));
        assert_eq!(rt_slip.body.anim, "worried-shake");
        assert_eq!(rt_slip.body.scene_badge.as_deref(), Some("sweat"));
        rt_slip.step_active_skit(t0 + Duration::from_millis(1200), 0.033, &monitors, None, 14);
        assert_eq!(rt_slip.body.scene_badge.as_deref(), Some("sparkle"));
        rt_slip.step_active_skit(t0 + Duration::from_millis(3200), 0.033, &monitors, None, 14);
        assert_eq!(rt_slip.activity, PetActivity::Idle);
        assert_eq!(rt_slip.body.scene_badge, None);
    }

    #[test]
    fn w11_interruption_cleanup_contextual_badges_and_suppression() {
        let monitors = vec![MonitorRect::simple(0.0, 0.0, 1440.0, 900.0, true)];
        let t0 = Instant::now();

        // Explicit menu triggers remain allowed when interactive_enabled == false
        for action in [
            "toy-laser",
            "toy-butterfly",
            "toy-throw",
            "skit-now",
            "toy-interact",
        ] {
            assert!(!quiet_ignores_action(false, action));
        }

        // Motion tick gating: active while PlayingToy/PerformingSkit, None (0% CPU) on Idle
        assert!(motion_frame_interval(PetActivity::PlayingToy, false, false).is_some());
        assert!(motion_frame_interval(PetActivity::PerformingSkit, false, false).is_some());
        assert_eq!(motion_frame_interval(PetActivity::Idle, false, false), None);

        // 1. Drag clears active toy, skit prop & transient badge cleanly
        let mut rt = PetRuntime::new_at(t0);
        rt.active = true;
        assert!(rt.start_skit(t0, &monitors, 14, Some(SkitKind::BoxAmbush)));
        assert!(rt.body.skit_prop.is_some());
        rt.begin_drag(60.0, 60.0, Some((300.0, 500.0)), t0 + Duration::from_millis(100));
        assert_eq!(rt.body.skit_prop, None);
        assert_eq!(rt.body.active_toy, None);
        assert_eq!(rt.body.scene_badge, None);
        assert_eq!(rt.scene_badge_clear_at, None);
        assert_eq!(rt.activity, PetActivity::Idle);

        // 2. Hidden focus mode clears toy & blocks launching new toys/skits
        let mut rt_hid = PetRuntime::new_at(t0);
        assert!(rt_hid.start_toy_floating(
            t0,
            &monitors,
            Some("butterfly"),
            TOY_FLOATING_DURATION,
            None
        ));
        assert!(rt_hid.body.active_toy.is_some());
        rt_hid.apply_focus_mode_transition(PetFocusMode::Hidden, t0 + Duration::from_millis(200));
        assert_eq!(rt_hid.activity, PetActivity::Idle);
        assert_eq!(rt_hid.body.active_toy, None);
        assert_eq!(rt_hid.body.skit_prop, None);
        assert!(!rt_hid.start_toy_laser(t0 + Duration::from_millis(300), &monitors, None));
        assert!(!rt_hid.start_skit(t0 + Duration::from_millis(300), &monitors, 14, None));

        // 3. Pomodoro activation clears active toy/skit and blocks autonomous skits
        let mut rt_pomo = PetRuntime::new_at(t0);
        assert!(rt_pomo.start_toy_throw(t0, &monitors));
        let mut snap = PetRpgPetSnapshot::default();
        snap.pomodoro_active = true;
        rt_pomo.apply_rpg_snapshot(&snap);
        assert_eq!(rt_pomo.activity, PetActivity::Idle);
        assert_eq!(rt_pomo.body.active_toy, None);
        assert!(!rt_pomo.can_trigger_autonomous_skit(t0, 14, false, false));

        // 4. Deep sleep clears any lingering badge/prop and blocks autonomous skits
        let mut rt_sleep = PetRuntime::new_at(t0);
        rt_sleep.body.surface = PetSurface::Floor;
        rt_sleep.body.scene_badge = Some("sparkle".to_string());
        let late = t0 + Duration::from_secs(400);
        let (in_deep, changed) = rt_sleep.evaluate_deep_idle_sleep(late, false);
        assert!(in_deep && changed);
        assert_eq!(rt_sleep.body.scene_badge, None);
        assert!(!rt_sleep.can_trigger_autonomous_skit(late, 14, false, false));

        // 5. Fullscreen, Ghost, Hidden, interactive_enabled=false block autonomous play;
        // Muted allows silent autonomous play (bubbles stay suppressed in DTO);
        // NapSleep wake (body.sleeping=true, !deep_sleep_active, daytime) is NOT blocked and wakes cleanly;
        // Hook error/needs_attention only backs off for HOOK_ALERT_SKIT_BACKOFF (60s), not the full 10m TTL.
        let mut rt_sup = PetRuntime::new_at(t0);
        assert!(rt_sup.can_trigger_autonomous_skit(t0, 14, false, false));
        assert!(!rt_sup.can_trigger_autonomous_skit(t0, 14, true, false));
        rt_sup.focus_mode = PetFocusMode::Ghost;
        assert!(!rt_sup.can_trigger_autonomous_skit(t0, 14, false, false));
        rt_sup.focus_mode = PetFocusMode::Hidden;
        assert!(!rt_sup.can_trigger_autonomous_skit(t0, 14, false, false));
        rt_sup.focus_mode = PetFocusMode::Muted;
        assert!(rt_sup.can_trigger_autonomous_skit(t0, 14, false, false));
        assert!(rt_sup.start_autonomous_play(t0, &monitors, 14));
        assert_eq!(rt_sup.dto_at(t0, 14).bubble_text, None);
        rt_sup.clear_toy_and_skit();

        // Daytime NapSleep wake must NOT block autonomous play, and starting play clears body.sleeping
        rt_sup.focus_mode = PetFocusMode::Normal;
        rt_sup.body.sleeping = true;
        rt_sup.deep_sleep_active = false;
        assert!(rt_sup.can_trigger_autonomous_skit(t0, 14, false, false));
        assert!(!rt_sup.can_trigger_autonomous_skit(t0, 23, false, false)); // late-night sleep stays protected
        assert!(rt_sup.start_autonomous_play(t0, &monitors, 14));
        assert!(!rt_sup.body.sleeping);
        rt_sup.clear_toy_and_skit();

        // Hook alert backoff: blocked for first 60s, allowed after 60s even while stale error slot persists
        rt_sup.apply_hook_status(Some("error".to_string()), Some("err".to_string()), true, t0);
        assert!(!rt_sup.can_trigger_autonomous_skit(t0 + Duration::from_secs(30), 14, false, false));
        assert!(rt_sup.can_trigger_autonomous_skit(t0 + Duration::from_secs(61), 14, false, false));
        rt_sup.apply_hook_status(Some("idle".to_string()), None, true, t0 + Duration::from_secs(62));

        // Anti-drought pity guarantee & autonomous play variety (covers butterfly, bubbles, throw, and skits)
        rt_sup.autonomy_since_last_play = AUTONOMY_PLAY_PITY_THRESHOLD - 1;
        assert!(!rt_sup.should_force_autonomous_play(true));
        rt_sup.autonomy_since_last_play = AUTONOMY_PLAY_PITY_THRESHOLD;
        assert!(rt_sup.should_force_autonomous_play(true));
        let mut saw_butterfly = false;
        let mut saw_bubbles = false;
        let mut saw_throw = false;
        let mut saw_skit = false;
        let prev_explicit = rt_sup.last_explicit_interaction_at;
        for step in 0..40u64 {
            let ts = t0 + Duration::from_secs(70 + step);
            rt_sup.autonomy_since_last_play = AUTONOMY_PLAY_PITY_THRESHOLD;
            assert!(rt_sup.start_autonomous_play(ts, &monitors, 14));
            assert_eq!(rt_sup.autonomy_since_last_play, 0);
            assert_eq!(rt_sup.last_explicit_interaction_at, prev_explicit);
            if let Some(ref toy) = rt_sup.body.active_toy {
                match toy.kind.as_str() {
                    "butterfly" => saw_butterfly = true,
                    "bubbles" => saw_bubbles = true,
                    "paper-plane" | "frisbee" | "ufo" => saw_throw = true,
                    _ => {}
                }
            } else if rt_sup.activity == PetActivity::PerformingSkit {
                saw_skit = true;
            }
            rt_sup.clear_toy_and_skit();
        }
        assert!(saw_butterfly && saw_bubbles && saw_throw && saw_skit);

        rt_sup.interactive_enabled = false;
        assert!(!rt_sup.can_trigger_autonomous_skit(t0, 14, false, false));

        // 6. Contextual badges: hook states, typing, and late-night static night-moon
        let mut rt_ctx = PetRuntime::new_at(t0);
        rt_ctx.active = true;
        rt_ctx.apply_hook_status(Some("error".to_string()), None, true, t0);
        assert_eq!(rt_ctx.dto_at(t0, 14).scene_badge.as_deref(), Some("anger"));
        assert_eq!(
            rt_ctx.scene_badge_clear_at,
            Some(t0 + Duration::from_millis(2500))
        );

        rt_ctx.apply_hook_status(Some("needs_attention".to_string()), None, true, t0);
        assert_eq!(rt_ctx.dto_at(t0, 14).scene_badge.as_deref(), Some("idea"));

        rt_ctx.apply_hook_status(Some("success".to_string()), None, true, t0);
        assert_eq!(rt_ctx.dto_at(t0, 14).scene_badge.as_deref(), Some("confetti"));
        assert_eq!(
            rt_ctx.scene_badge_clear_at,
            Some(t0 + Duration::from_millis(1400))
        );

        // Clearing timed badge while hook is working yields static "work-laptop"
        rt_ctx.body.scene_badge = None;
        rt_ctx.scene_badge_clear_at = None;
        rt_ctx.apply_hook_status(Some("working".to_string()), None, true, t0);
        assert_eq!(
            rt_ctx.dto_at(t0, 14).scene_badge.as_deref(),
            Some("work-laptop")
        );
        rt_ctx.apply_hook_status(Some("idle".to_string()), None, true, t0);
        assert_eq!(rt_ctx.dto_at(t0, 14).scene_badge, None);

        // Typing yields "work-laptop" while active, clears after TYPING_QUIET_GUARD
        rt_ctx.record_typing_signal(t0);
        assert_eq!(
            rt_ctx.dto_at(t0 + Duration::from_secs(2), 14)
                .scene_badge
                .as_deref(),
            Some("work-laptop")
        );
        assert_eq!(
            rt_ctx.dto_at(t0 + TYPING_QUIET_GUARD + Duration::from_secs(1), 14)
                .scene_badge,
            None
        );

        // Late-night sleep yields static "night-moon" with zero timers
        rt_ctx.body.sleeping = true;
        rt_ctx.routine_enabled = true;
        assert_eq!(
            rt_ctx.dto_at(t0 + Duration::from_secs(20), 23)
                .scene_badge
                .as_deref(),
            Some("night-moon")
        );
        assert_eq!(rt_ctx.scene_badge_clear_at, None);
    }

    #[test]
    fn w11_screen_lock_emits_cleared_dto_window_top_toy_drop_and_selective_cursor_reads() {
        let monitors = vec![MonitorRect::simple(0.0, 0.0, 1440.0, 900.0, true)];
        let t0 = Instant::now();

        // B3: Screen lock clears active toy/skit/ball and returns an emit-ready DTO with clean fields
        let mut rt_lock = PetRuntime::new_at(t0);
        assert_eq!(rt_lock.cleanup_on_screen_lock(t0, 14), None);

        assert!(rt_lock.start_skit(t0, &monitors, 14, Some(SkitKind::BoxAmbush)));
        rt_lock.set_transient_scene_badge("sparkle", t0, Duration::from_secs(2));
        let cleared_skit = rt_lock
            .cleanup_on_screen_lock(t0 + Duration::from_millis(200), 14)
            .expect("screen lock during active skit must return an emit-ready DTO");
        assert_eq!(cleared_skit.active_toy, None);
        assert_eq!(cleared_skit.skit_prop, None);
        assert_eq!(cleared_skit.scene_badge, None);
        assert_eq!(rt_lock.activity, PetActivity::Idle);

        assert!(rt_lock.start_toy_laser(t0 + Duration::from_millis(300), &monitors, None));
        let cleared_toy = rt_lock
            .cleanup_on_screen_lock(t0 + Duration::from_millis(400), 14)
            .expect("screen lock during active toy must return an emit-ready DTO");
        assert_eq!(cleared_toy.active_toy, None);
        assert_eq!(cleared_toy.scene_badge, None);
        assert_eq!(rt_lock.activity, PetActivity::Idle);

        rt_lock.start_ball_play(t0 + Duration::from_millis(500), &monitors, None, "pat", false);
        assert!(rt_lock.body.ball_active);
        let cleared_ball = rt_lock
            .cleanup_on_screen_lock(t0 + Duration::from_millis(600), 14)
            .expect("screen lock during active ball must return an emit-ready DTO");
        assert!(!cleared_ball.ball_active);
        assert_eq!(rt_lock.activity, PetActivity::Idle);

        // N1: PlayingToy perched on WindowTop drops cleanly to Airborne and clears toy if window vanishes
        let mut rt_perch = PetRuntime::new_at(t0);
        let win = ExternalWindowRect {
            window_key: 901,
            x: 300.0,
            y: 360.0,
            width: 520.0,
            height: 360.0,
            zmemo_type: None,
        };
        rt_perch.body.surface = PetSurface::WindowTop;
        rt_perch.body.anchored_window = Some(win);
        rt_perch.body.x = 420.0;
        rt_perch.body.y = win.y - PET_WINDOW_SIZE;
        assert!(rt_perch.start_toy_laser(t0, &monitors, None));
        assert_eq!(rt_perch.activity, PetActivity::PlayingToy);
        assert!(rt_perch.body.active_toy.is_some());
        // Supporting window disappeared -> validate_supporting_surface detects loss and drops cleanly
        assert!(validate_supporting_surface(&mut rt_perch.body, &monitors, &[]));
        rt_perch.clear_toy_and_skit();
        rt_perch.activity = PetActivity::Airborne {
            allow_wall_catch: false,
        };
        assert_eq!(rt_perch.body.active_toy, None);
        assert_eq!(rt_perch.body.surface, PetSurface::Air);
        assert_eq!(
            rt_perch.activity,
            PetActivity::Airborne {
                allow_wall_catch: false
            }
        );

        // N2: Only Laser, EdgePeekaboo, and TreasureHunt request OS cursor coordinates
        let mut rt_cur = PetRuntime::new_at(t0);
        assert!(!rt_cur.active_toy_or_skit_needs_cursor());

        assert!(rt_cur.start_toy_laser(t0, &monitors, None));
        assert!(rt_cur.active_toy_or_skit_needs_cursor());

        assert!(rt_cur.start_toy_floating(t0, &monitors, Some("butterfly"), TOY_FLOATING_DURATION, None));
        assert!(!rt_cur.active_toy_or_skit_needs_cursor());

        assert!(rt_cur.start_toy_floating(t0, &monitors, Some("bubbles"), TOY_FLOATING_DURATION, None));
        assert!(!rt_cur.active_toy_or_skit_needs_cursor());

        assert!(rt_cur.start_toy_throw(t0, &monitors));
        assert!(!rt_cur.active_toy_or_skit_needs_cursor());

        assert!(rt_cur.start_skit(t0, &monitors, 14, Some(SkitKind::EdgePeekaboo)));
        assert!(rt_cur.active_toy_or_skit_needs_cursor());

        assert!(rt_cur.start_skit(t0, &monitors, 14, Some(SkitKind::TreasureHunt)));
        assert!(rt_cur.active_toy_or_skit_needs_cursor());

        assert!(rt_cur.start_skit(t0, &monitors, 14, Some(SkitKind::BoxAmbush)));
        assert!(!rt_cur.active_toy_or_skit_needs_cursor());

        assert!(rt_cur.start_skit(t0, &monitors, 14, Some(SkitKind::PropPlay)));
        assert!(!rt_cur.active_toy_or_skit_needs_cursor());

        rt_cur.body.surface = PetSurface::WindowTop;
        assert!(rt_cur.start_skit(t0, &monitors, 14, Some(SkitKind::PerchSlip)));
        assert!(!rt_cur.active_toy_or_skit_needs_cursor());
    }

    #[test]
    fn pet_menu_layout_places_side_by_side_without_occlusion_and_respects_hidpi() {
        let mac_mon = vec![MonitorRect::simple(0.0, 0.0, 1440.0, 900.0, true)];

        // 1. Mid-left on floor: places menu to the RIGHT, bottom-clamped above taskbar, 0 overlap
        let (wx, wy, right_layout) =
            compute_pet_menu_layout(&mac_mon, 200.0, 720.0, 180.0, 1.0);
        assert_eq!(right_layout.side, "right");
        assert!((wx + right_layout.stage_offset_x - 200.0).abs() < 0.01);
        assert!((wy + right_layout.stage_offset_y - 720.0).abs() < 0.01);
        assert!(
            right_layout.menu_left >= right_layout.stage_offset_x + 180.0 + PET_MENU_GAP - 0.5,
            "right-side menu must never overlap pet stage"
        );
        assert!(right_layout.stage_offset_y > 0.0, "floor menu extends upward above pet");
        assert!(right_layout.window_width >= right_layout.menu_left + right_layout.menu_width);
        assert!(right_layout.window_height >= right_layout.stage_offset_y + 180.0);

        // 2. Near right screen edge: flips to LEFT side with exact pet anchor & 0 overlap
        let (lwx, lwy, left_layout) =
            compute_pet_menu_layout(&mac_mon, 1240.0, 400.0, 180.0, 1.0);
        assert_eq!(left_layout.side, "left");
        assert!((lwx + left_layout.stage_offset_x - 1240.0).abs() < 0.01);
        assert!((lwy + left_layout.stage_offset_y - 400.0).abs() < 0.01);
        assert!(
            left_layout.stage_offset_x >= left_layout.menu_left + left_layout.menu_width + PET_MENU_GAP - 0.5,
            "left-side menu must never overlap pet stage"
        );

        // 3. Windows 1.5x HiDPI monitor (2880x1620 physical = 1920x1080 logical) near right edge
        let win_mon = vec![MonitorRect {
            x: 0.0,
            y: 0.0,
            width: 2880.0,
            height: 1620.0,
            work_x: 0.0,
            work_y: 0.0,
            work_width: 2880.0,
            work_height: 1548.0,
            scale_factor: 1.5,
            is_primary: true,
        }];
        let pet_px_x = 2560.0;
        let pet_px_y = 1278.0;
        let (hwx, hwy, hidpi_layout) =
            compute_pet_menu_layout(&win_mon, pet_px_x, pet_px_y, 180.0, 1.5);
        assert_eq!(hidpi_layout.side, "left");
        assert!(
            (hwx + hidpi_layout.stage_offset_x * 1.5 - pet_px_x).abs() < 0.01,
            "HiDPI expanded win_x must preserve exact pet screen X"
        );
        assert!(
            (hwy + hidpi_layout.stage_offset_y * 1.5 - pet_px_y).abs() < 0.01,
            "HiDPI expanded win_y must preserve exact pet screen Y"
        );
        assert!(hidpi_layout.menu_width >= 220.0);
        assert!(hidpi_layout.menu_max_height >= 400.0);
    }

    #[test]
    fn mischief_deadline_and_block_guard_prevent_spin_during_pomodoro_and_menu_open() {
        let t0 = Instant::now();
        let monitors = vec![MonitorRect::simple(0.0, 0.0, 1440.0, 900.0, true)];
        let mut rt = PetRuntime::new_at(t0);
        rt.active = true;
        rt.mischief_enabled = true;
        rt.interactive_enabled = true;
        let overdue = t0 + MISCHIEF_STAGE1_IDLE + Duration::from_secs(60);

        // Baseline: overdue mischief has a deadline when neither Pomodoro nor menu is open.
        assert!(rt.next_mischief_deadline().is_some());

        // During Pomodoro: deadline is None, blocked is true, evaluate returns false.
        rt.body.pomodoro_active = true;
        assert!(rt.next_mischief_deadline().is_none());
        assert!(rt.hold_mischief_if_blocked(overdue, 14, false));
        assert!(!rt.evaluate_idle_mischief(overdue, &monitors, &[], true));
        rt.body.pomodoro_active = false;

        // During open right-click menu: deadline is None, blocked is true, evaluate returns false.
        rt.menu_open = true;
        assert!(rt.next_mischief_deadline().is_none());
        assert!(rt.hold_mischief_if_blocked(overdue, 14, false));
        assert!(!rt.evaluate_idle_mischief(overdue, &monitors, &[], true));
        rt.menu_open = false;

        assert!(rt.next_mischief_deadline().is_some());
    }

    #[test]
    fn focus_mode_hidden_unhides_air_drag_climb_into_airborne_and_ghost_settles_toy_skit() {
        let t0 = Instant::now();
        let monitors = vec![MonitorRect::simple(0.0, 0.0, 1440.0, 900.0, true)];

        // 1. Hidden from Air / Drag / Climb remembers Air and unhides into Airborne (never frozen mid-air)
        for (surface, dragging, pose) in [
            (PetSurface::Air, false, "fall"),
            (PetSurface::Drag, true, "dangle"),
            (PetSurface::ClimbLeft, false, "climb"),
            (PetSurface::ClimbRight, false, "climb"),
        ] {
            let mut rt = PetRuntime::new_at(t0);
            rt.active = true;
            rt.dragging = dragging;
            rt.body.surface = surface;
            rt.body.pose = pose.to_string();
            rt.body.vx = 120.0;
            rt.body.vy = -80.0;

            rt.apply_focus_mode_transition(PetFocusMode::Hidden, t0 + Duration::from_secs(1));
            assert_eq!(rt.activity, PetActivity::Idle);
            assert_eq!(rt.body.surface, PetSurface::Air);
            assert_eq!(rt.body.vx, 0.0);
            assert_eq!(rt.body.vy, 0.0);
            assert!(rt.body.anchored_window.is_none());
            assert!(rt.body.screen_edge_climb.is_none());
            assert!(rt.body.mantle.is_none());

            rt.apply_focus_mode_transition(PetFocusMode::Normal, t0 + Duration::from_secs(5));
            assert_eq!(
                rt.activity,
                PetActivity::Airborne {
                    allow_wall_catch: false
                }
            );
            assert_eq!(rt.body.surface, PetSurface::Air);
            assert_eq!(rt.body.pose, "fall");
            assert_eq!(rt.body.anim, "fall");
            assert_eq!(rt.body.vy, 20.0);
        }

        // 2. Ghost from PlayingToy or PerformingSkit settles cleanly to rest pose (never stuck in toy/skit anim)
        let mut rt_toy = PetRuntime::new_at(t0);
        rt_toy.active = true;
        rt_toy.body.surface = PetSurface::Floor;
        assert!(rt_toy.start_toy_throw(t0, &monitors));
        rt_toy.body.pose = "run".to_string();
        rt_toy.body.anim = "fetch-ball".to_string();
        rt_toy.apply_focus_mode_transition(PetFocusMode::Ghost, t0 + Duration::from_secs(1));
        assert_eq!(rt_toy.activity, PetActivity::Idle);
        assert_eq!(rt_toy.body.anim, "none");
        assert!(matches!(rt_toy.body.pose.as_str(), "stand" | "sit" | "lie"));

        let mut rt_skit = PetRuntime::new_at(t0);
        rt_skit.active = true;
        rt_skit.body.surface = PetSurface::Floor;
        assert!(rt_skit.start_skit(t0, &monitors, 14, Some(SkitKind::TreasureHunt)));
        rt_skit.body.pose = "walk".to_string();
        rt_skit.body.anim = "dig".to_string();
        rt_skit.apply_focus_mode_transition(PetFocusMode::Ghost, t0 + Duration::from_secs(1));
        assert_eq!(rt_skit.activity, PetActivity::Idle);
        assert_eq!(rt_skit.body.anim, "none");
        assert!(matches!(rt_skit.body.pose.as_str(), "stand" | "sit" | "lie"));
    }

    #[test]
    fn toy_skit_and_ball_from_air_or_climb_ground_to_floor_and_return_snap_move() {
        let t0 = Instant::now();
        let monitors = vec![MonitorRect::simple(0.0, 0.0, 1440.0, 900.0, true)];
        let expected_floor_y = 900.0 - PET_WINDOW_SIZE;

        for surface in [PetSurface::Air, PetSurface::ClimbLeft, PetSurface::ClimbRight] {
            let mut rt = PetRuntime::new_at(t0);
            rt.active = true;
            rt.body.surface = surface;
            rt.body.x = 200.0;
            rt.body.y = 180.0;
            rt.body.vx = 90.0;
            rt.body.vy = -120.0;
            rt.activity = if surface == PetSurface::Air {
                PetActivity::Airborne {
                    allow_wall_catch: false,
                }
            } else {
                PetActivity::Climbing
            };

            assert!(rt.start_toy_laser(t0, &monitors, None));
            assert_eq!(rt.body.surface, PetSurface::Floor);
            assert_eq!(rt.body.y, expected_floor_y);
            assert_eq!(rt.body.vx, 0.0);
            assert_eq!(rt.body.vy, 0.0);
            let snap = rt.take_pending_snap_move();
            assert!(snap.is_some());
            assert_eq!(snap.unwrap().1, expected_floor_y);

            let mut rt_ball = PetRuntime::new_at(t0);
            rt_ball.active = true;
            rt_ball.body.surface = surface;
            rt_ball.body.x = 260.0;
            rt_ball.body.y = 220.0;
            let ball_snap = rt_ball.start_ball_play(t0, &monitors, Some("接球！"), "hop", true);
            assert_eq!(rt_ball.body.surface, PetSurface::Floor);
            assert_eq!(rt_ball.body.y, expected_floor_y);
            assert!(ball_snap.is_some());
            assert_eq!(ball_snap.unwrap().1, expected_floor_y);
        }
    }

    #[test]
    fn advance_pre_reminder_menu_guards_and_hidden_taxi_signal_suppression() {
        let t0 = Instant::now();
        let mut rt = PetRuntime::new_at(t0);
        rt.active = true;
        rt.body.surface = PetSurface::Floor;

        // 1. Advance pre-reminder skips when due reminder is pending or active/approaching
        assert!(!rt.should_skip_advance_pre_reminder());
        rt.pending_reminder = Some(PendingReminder {
            count: 1,
            message: Some("到点啦".to_string()),
            is_advance: false,
            target_point: None,
            expires_at: t0 + Duration::from_secs(30),
        });
        assert!(rt.should_skip_advance_pre_reminder());
        rt.pending_reminder = None;

        rt.active_reminder_message = Some("正在提醒".to_string());
        assert!(rt.should_skip_advance_pre_reminder());
        rt.active_reminder_message = None;

        rt.activity = PetActivity::ApproachReminder {
            target_x: 500.0,
            target_y: 700.0,
            until: t0 + Duration::from_secs(5),
            count: 1,
            is_advance: false,
        };
        assert!(rt.should_skip_advance_pre_reminder());
        rt.activity = PetActivity::Idle;

        // 2. Context menu guard rejects Airborne, Climbing, Mantling, and TaxiCommute
        assert!(rt.can_open_context_menu());
        rt.activity = PetActivity::Airborne {
            allow_wall_catch: false,
        };
        assert!(!rt.can_open_context_menu());
        rt.activity = PetActivity::Climbing;
        assert!(!rt.can_open_context_menu());
        rt.activity = PetActivity::Mantling;
        assert!(!rt.can_open_context_menu());
        rt.activity = PetActivity::TaxiCommute {
            stage: TaxiStage::HailTaxi,
            stage_ends_at: t0 + Duration::from_secs(2),
            drive_dir: 1.0,
            target_x: 1400.0,
            speed: 300.0,
            phase_accum: 0.0,
            phase_b: false,
        };
        assert!(!rt.can_open_context_menu());
        rt.activity = PetActivity::Idle;

        // 3. Signals & hook reactions suppressed while Hidden, off_work_away, Air/Climb, or TaxiCommute
        rt.body.pose = "sit".to_string();
        rt.body.anim = "none".to_string();
        rt.focus_mode = PetFocusMode::Hidden;
        assert!(!rt.apply_pet_signal("note-completed", None, t0));
        assert_eq!(rt.body.anim, "none");
        assert!(rt.apply_hook_status(
            Some("success".to_string()),
            Some("[CI] ok".to_string()),
            true,
            t0
        ));
        assert_eq!(rt.body.hook_state.as_deref(), Some("success"));
        assert_eq!(rt.body.anim, "none", "Hidden must update hook_state silently without anim");

        rt.focus_mode = PetFocusMode::Normal;
        rt.off_work_away = true;
        assert!(!rt.apply_pet_signal("note-added", None, t0));
        assert!(rt.apply_hook_status(
            Some("error".to_string()),
            Some("[CI] fail".to_string()),
            true,
            t0 + Duration::from_secs(1)
        ));
        assert_eq!(rt.body.hook_state.as_deref(), Some("error"));
        assert_eq!(rt.body.anim, "none", "off_work_away must update hook_state silently without anim");

        rt.off_work_away = false;
        rt.body.pose = "stand".to_string();
        rt.body.anim = "taxi-wave".to_string();
        rt.activity = PetActivity::TaxiCommute {
            stage: TaxiStage::HailTaxi,
            stage_ends_at: t0 + Duration::from_secs(2),
            drive_dir: 1.0,
            target_x: 1400.0,
            speed: 300.0,
            phase_accum: 0.0,
            phase_b: false,
        };
        assert!(!rt.apply_pet_signal("typing", None, t0));
        assert_eq!(rt.body.anim, "taxi-wave");
        assert!(rt.apply_hook_status(
            Some("needs_attention".to_string()),
            Some("[Agent] hi".to_string()),
            true,
            t0 + Duration::from_secs(2)
        ));
        assert_eq!(rt.body.hook_state.as_deref(), Some("needs_attention"));
        assert_eq!(rt.body.anim, "taxi-wave", "TaxiCommute must preserve taxi animation");

        rt.activity = PetActivity::Climbing;
        rt.body.surface = PetSurface::ClimbLeft;
        rt.body.pose = "climb".to_string();
        rt.body.anim = "climb".to_string();
        assert!(!rt.apply_pet_signal("all-done", None, t0));
        assert_eq!(rt.body.pose, "climb");
        assert_eq!(rt.body.anim, "climb");
    }

    #[test]
    fn bubble_layout_flips_away_from_top_overflow_and_walls() {
        let mon = MonitorRect {
            x: 0.0,
            y: 0.0,
            width: 1440.0,
            height: 900.0,
            work_x: 0.0,
            work_y: 25.0,
            work_width: 1440.0,
            work_height: 875.0,
            scale_factor: 1.0,
            is_primary: true,
        };
        let mut body = PetBody::default();
        body.sprite_width = 100.0;
        body.window_size = 244.0;
        body.current_scale = 1.0;
        body.pose = "sit".to_string();

        // 1. Perched on a high top input box (win.y = 135 -> body.y = -109): top is off-screen!
        body.x = 500.0;
        body.y = -109.0;
        body.surface = PetSurface::WindowTop;
        body.facing = PetFacing::Right;
        let (place, vis_top, wl, wr, wb) =
            compute_pet_bubble_layout(&[mon.clone()], &body, true, false, false);
        assert_eq!(place, "right");
        assert!((vis_top - 134.0).abs() < 0.2);
        assert_eq!(wl, 0.0);
        assert_eq!(wr, PET_BUBBLE_WING_HORIZ_MAX);
        assert_eq!(wb, 0.0);

        // Facing left with plenty of space on both sides prefers left wing
        body.facing = PetFacing::Left;
        let (place_l, _, wl_l, wr_l, _) =
            compute_pet_bubble_layout(&[mon.clone()], &body, true, false, false);
        assert_eq!(place_l, "left");
        assert_eq!(wl_l, PET_BUBBLE_WING_HORIZ_MAX);
        assert_eq!(wr_l, 0.0);

        // No bubble overlay -> still computes side placement, but zero wings
        let (place_idle, _, wl_i, wr_i, wb_i) =
            compute_pet_bubble_layout(&[mon.clone()], &body, false, false, false);
        assert_eq!(place_idle, "left");
        assert_eq!((wl_i, wr_i, wb_i), (0.0, 0.0, 0.0));

        // Menu open or dragging -> zero wings
        let (_, _, wl_m, wr_m, wb_m) =
            compute_pet_bubble_layout(&[mon.clone()], &body, true, true, false);
        assert_eq!((wl_m, wr_m, wb_m), (0.0, 0.0, 0.0));

        // 2. ClimbRight -> bubble placed on left away from wall
        body.x = 1196.0;
        body.y = 320.0;
        body.surface = PetSurface::ClimbRight;
        body.pose = "climb".to_string();
        let (place_cr, _, wl_cr, wr_cr, _) =
            compute_pet_bubble_layout(&[mon.clone()], &body, true, false, false);
        assert_eq!(place_cr, "left");
        assert_eq!(wl_cr, PET_BUBBLE_WING_HORIZ_MAX);
        assert_eq!(wr_cr, 0.0);

        // 3. ClimbLeft -> bubble placed on right away from wall
        body.x = 0.0;
        body.surface = PetSurface::ClimbLeft;
        let (place_cl, _, wl_cl, wr_cl, _) =
            compute_pet_bubble_layout(&[mon.clone()], &body, true, false, false);
        assert_eq!(place_cl, "right");
        assert_eq!(wl_cl, 0.0);
        assert_eq!(wr_cl, PET_BUBBLE_WING_HORIZ_MAX);

        // 4. Narrow screen top with neither side >= 120px -> falls back to bottom wing
        let narrow = MonitorRect {
            x: 0.0,
            y: 0.0,
            width: 320.0,
            height: 700.0,
            work_x: 0.0,
            work_y: 25.0,
            work_width: 320.0,
            work_height: 675.0,
            scale_factor: 1.0,
            is_primary: true,
        };
        body.x = 38.0;
        body.y = -109.0;
        body.surface = PetSurface::WindowTop;
        body.pose = "sit".to_string();
        let (place_b, _, wl_b, wr_b, wb_b) =
            compute_pet_bubble_layout(&[narrow], &body, true, false, false);
        assert_eq!(place_b, "bottom");
        assert_eq!((wl_b, wr_b, wb_b), (0.0, 0.0, PET_BUBBLE_WING_BOTTOM_MAX));

        // 5. Normal floor -> classic top with zero wings
        body.x = 600.0;
        body.y = 656.0;
        body.surface = PetSurface::Floor;
        let (place_f, vis_top_f, wl_f, wr_f, wb_f) =
            compute_pet_bubble_layout(&[mon], &body, true, false, false);
        assert_eq!(place_f, "top");
        assert_eq!(vis_top_f, 0.0);
        assert_eq!((wl_f, wr_f, wb_f), (0.0, 0.0, 0.0));
    }

    #[test]
    fn smooth_drag_scruff_ease_anti_jitter_facing_and_soft_put_down() {
        let mon = MonitorRect {
            x: 0.0,
            y: 0.0,
            width: 1440.0,
            height: 900.0,
            work_x: 0.0,
            work_y: 25.0,
            work_width: 1440.0,
            work_height: 875.0,
            scale_factor: 1.0,
            is_primary: true,
        };
        let t0 = Instant::now();
        let mut rt = PetRuntime::new_at(t0);
        rt.body.sprite_width = 100.0;
        rt.body.window_size = 244.0;
        rt.body.current_scale = 1.0;
        rt.body.x = 400.0;
        rt.body.y = 656.0;
        rt.body.facing = PetFacing::Right;
        rt.last_rest_pose = RestPose::Sit;

        // Grab belly/lower-right (160, 210) instead of scruff
        rt.begin_drag(160.0, 210.0, Some((560.0, 866.0)), t0);
        assert_eq!(rt.drag_grab_anchor, (160.0, 210.0));
        assert!(rt.drag_scruff_anchor.1 < 160.0);

        // Tiny 3px horizontal tremor must NOT flip facing
        let _ = step_active_drag(&mut rt, (557.0, 864.0), 1.0, t0 + Duration::from_millis(40));
        assert_eq!(rt.body.facing, PetFacing::Right);

        // After 180ms, effective drag_anchor has eased cleanly to scruff_anchor
        let _ = step_active_drag(&mut rt, (556.0, 845.0), 1.0, t0 + Duration::from_millis(180));
        assert!((rt.drag_anchor.0 - rt.drag_scruff_anchor.0).abs() < 0.01);
        assert!((rt.drag_anchor.1 - rt.drag_scruff_anchor.1).abs() < 0.01);

        // Deliberate fast leftward sweep flips facing cleanly
        let _ = step_active_drag(&mut rt, (520.0, 845.0), 1.0, t0 + Duration::from_millis(200));
        assert_eq!(rt.body.facing, PetFacing::Left);

        // Gentle put-down 16px above the floor settles directly onto Floor with soft land (NOT fall!)
        rt.body.x = 500.0;
        rt.body.y = (mon.work_y + mon.work_height - rt.body.window_size) - 16.0;
        rt.drag_samples.clear();
        rt.drag_samples
            .push((rt.body.x, rt.body.y, t0 + Duration::from_millis(260)));
        rt.drag_samples
            .push((rt.body.x, rt.body.y, t0 + Duration::from_millis(300)));
        let (dto, snap) = finish_drag_inner(&mut rt, &[mon.clone()], &[], t0 + Duration::from_millis(300));
        assert!(snap.is_some());
        assert_eq!(dto.surface, "floor");
        assert_eq!(dto.anim, "land");
        assert_eq!(dto.pose, "sit");
        assert!((dto.landing_impact - 0.14).abs() < 0.01);

        // Gentle put-down 20px above a visible perchable window top settles onto WindowTop!
        let perch_win = ExternalWindowRect {
            window_key: 42,
            x: 200.0,
            y: 380.0,
            width: 500.0,
            height: 360.0,
            zmemo_type: Some("compose"),
        };
        rt.begin_drag(122.0, 120.0, Some((450.0, 260.0)), t0 + Duration::from_secs(1));
        rt.body.x = 450.0 - rt.body.window_size * 0.5;
        rt.body.y = perch_win.y - rt.body.window_size - 20.0;
        rt.drag_samples.clear();
        rt.drag_samples
            .push((rt.body.x, rt.body.y, t0 + Duration::from_millis(1200)));
        let (dto_win, snap_win) =
            finish_drag_inner(&mut rt, &[mon], &[perch_win], t0 + Duration::from_millis(1240));
        assert!(snap_win.is_some());
        assert_eq!(dto_win.surface, "window-top");
        assert_eq!(dto_win.anim, "land");
    }

    #[test]
    fn zone_clicks_tease_paw_and_cursor_look_behave_naturally() {
        let t0 = Instant::now();
        let mut rt = PetRuntime::new_at(t0);
        rt.pet_id = "xiaoman".to_string();
        rt.habit_profile = HabitProfile::Cat;
        rt.body.surface = PetSurface::Floor;
        rt.body.pose = "sit".to_string();
        rt.body.facing = PetFacing::Right;
        rt.body.affection = 50;

        // Head click -> gentle pat/shy/tilt preserving rest pose
        assert_eq!(rt.handle_zone_click("head", t0), 1);
        assert!(matches!(rt.body.anim.as_str(), "pat" | "shy" | "tilt"));
        assert!(rt.body.bubble_text.is_some());

        // High-affection belly click -> belly_roll or knead
        let t1 = t0 + Duration::from_secs(4);
        assert_eq!(rt.handle_zone_click("belly", t1), 2);
        assert!(matches!(rt.body.anim.as_str(), "roll" | "knead"));

        // Tail click -> bat-edge or snub
        let t2 = t1 + Duration::from_secs(5);
        assert_eq!(rt.handle_zone_click("tail", t2), 1);
        assert!(matches!(rt.body.anim.as_str(), "bat-edge" | "snub" | "alert"));

        // Tease paw respects cooldown
        let t3 = t2 + Duration::from_secs(5);
        rt.big_action_until = None;
        rt.pose_reset_at = None;
        assert_eq!(rt.handle_tease_paw(t3), 1);
        assert_eq!(rt.body.anim, "bat-edge");
        rt.big_action_until = None;
        assert_eq!(rt.handle_tease_paw(t3 + Duration::from_secs(1)), 0);

        // Look-at turns facing quietly while awake & idle, ignored while sleeping
        let t4 = t3 + Duration::from_secs(6);
        rt.big_action_until = None;
        rt.pose_reset_at = None;
        assert!(rt.handle_cursor_look(PetFacing::Left, t4));
        assert_eq!(rt.body.facing, PetFacing::Left);
        rt.body.sleeping = true;
        assert!(!rt.handle_cursor_look(PetFacing::Right, t4 + Duration::from_secs(1)));

        // Hover greet fires silently without bubble spam and honors cooldown
        rt.body.sleeping = false;
        rt.body.bubble_text = None;
        assert!(rt.handle_hover_greet(t4 + Duration::from_secs(2)));
        assert!(rt.body.bubble_text.is_none());
        rt.pose_reset_at = None;
        assert!(!rt.handle_hover_greet(t4 + Duration::from_secs(5)));
    }

    #[test]
    fn wide_world_space_play_ball_floating_throw_and_laser_roam_safely() {
        let monitors = vec![MonitorRect::simple(0.0, 0.0, 1920.0, 1080.0, true)];
        let t0 = Instant::now();

        // 1. World-space ball genuinely rockets > 180px AHEAD of the pet (completely free of the
        //    pet window!), pet sprints > 260px across the desktop, AND brakes cleanly at paw reach
        //    (NEVER running forward while the ball is already at/under paws!)
        let mut rt_ball = PetRuntime::new_at(t0);
        rt_ball.body.sprite_width = 104.0;
        rt_ball.body.x = 120.0;
        rt_ball.body.y = 1080.0 - PET_WINDOW_SIZE;
        rt_ball.body.surface = PetSurface::Floor;
        rt_ball.start_ball_play(t0, &monitors, Some("接球！"), "hop", true);
        let (
            mut ball_world_x,
            mut ball_height,
            mut ball_world_vx,
            mut ball_height_vy,
            mut ball_rot_rad,
        ) = match rt_ball.activity {
            PetActivity::PlayingBall {
                ball_world_x,
                ball_height,
                ball_world_vx,
                ball_height_vy,
                ball_rot_rad,
                ..
            } => (
                ball_world_x,
                ball_height,
                ball_world_vx,
                ball_height_vy,
                ball_rot_rad,
            ),
            other => panic!("expected PlayingBall, got {other:?}"),
        };
        let (min_pet_x, max_pet_x, _, _, scale) = crate::window::pet_skits::allowed_pet_x_bounds(
            &rt_ball.body,
            &monitors,
            rt_ball.zone_mode,
            rt_ball.strip_width_pct,
            rt_ball.strip_align,
        );
        let start_ball_pet_x = rt_ball.body.x;
        let mut max_ball_travel = 0.0_f64;
        let mut max_separation_px = 0.0_f64;
        let mut saw_braked_at_paw_reach = false;
        for step in 1..=140 {
            let res = step_world_ball(
                &mut rt_ball.body,
                &mut ball_world_x,
                &mut ball_height,
                &mut ball_world_vx,
                &mut ball_height_vy,
                &mut ball_rot_rad,
                min_pet_x,
                max_pet_x,
                scale,
                step <= 10,
                0.033,
            );
            assert!(rt_ball.body.x >= min_pet_x - 0.5 && rt_ball.body.x <= max_pet_x + 0.5);
            let sep = (ball_world_x - rt_ball.body.center_x()).abs();
            max_separation_px = max_separation_px.max(sep);
            max_ball_travel = max_ball_travel.max((rt_ball.body.x - start_ball_pet_x).abs());
            if res.at_paw_reach && !res.pet_moved {
                saw_braked_at_paw_reach = true;
            }
            if !res.still_active {
                break;
            }
        }
        assert!(
            max_separation_px >= 180.0,
            "independent ball must fly >= 180px ahead of pet center, max sep was {max_separation_px:.1}px"
        );
        assert!(
            max_ball_travel >= 260.0,
            "world-space ball chase should move pet window >= 260px, moved {max_ball_travel:.1}px"
        );
        assert!(
            saw_braked_at_paw_reach,
            "pet must brake cleanly at paw reach instead of running forward over the ball"
        );

        // 2. Floating butterfly roams widely (> 220px) independently in Free mode, stays strictly
        //    clamped on WindowTop, and pet stops to watch (`perk`) instead of walking under it
        let mut rt_bf = PetRuntime::new_at(t0);
        rt_bf.body.x = 160.0;
        rt_bf.body.y = 1080.0 - PET_WINDOW_SIZE;
        rt_bf.body.surface = PetSurface::Floor;
        assert!(rt_bf.start_toy_floating(
            t0,
            &monitors,
            Some("butterfly"),
            TOY_FLOATING_DURATION,
            None
        ));
        let bf_start_x = rt_bf.body.x;
        let mut bf_max_travel = 0.0_f64;
        for step in 1..=140 {
            let now = t0 + Duration::from_millis(step * 33);
            rt_bf.step_active_toy(now, 0.033, &monitors, None, 14);
            bf_max_travel = bf_max_travel.max((rt_bf.body.x - bf_start_x).abs());
            let dto = rt_bf.dto_at(now, 14);
            assert!(dto.native_toy_active && dto.toy_world_x.is_some() && dto.toy_world_y.is_some());
        }
        assert!(
            bf_max_travel >= 220.0,
            "butterfly chase should roam >= 220px across desktop, moved {bf_max_travel:.1}px"
        );

        // WindowTop strict clamping for floating butterfly
        let mut rt_perch = PetRuntime::new_at(t0);
        let perch_win = ExternalWindowRect {
            window_key: 1,
            x: 500.0,
            y: 320.0,
            width: 360.0,
            height: 240.0,
            zmemo_type: None,
        };
        rt_perch.body.surface = PetSurface::WindowTop;
        rt_perch.body.anchored_window = Some(perch_win);
        rt_perch.body.x = 520.0;
        rt_perch.body.y = perch_win.y - PET_WINDOW_SIZE;
        assert!(rt_perch.start_toy_floating(
            t0,
            &monitors,
            Some("butterfly"),
            TOY_FLOATING_DURATION,
            None
        ));
        for step in 1..=100 {
            let now = t0 + Duration::from_millis(step * 33);
            rt_perch.step_active_toy(now, 0.033, &monitors, None, 14);
            assert!(
                rt_perch.body.x >= perch_win.x - 0.5
                    && rt_perch.body.x <= perch_win.right() - PET_WINDOW_SIZE + 0.5,
                "WindowTop butterfly chase must never step off anchored window, got {}",
                rt_perch.body.x
            );
        }

        // 3. Throw toy (paper-plane) flies strictly nose-forward (`vx * dir > 0`, NEVER backwards!)
        //    across >= 320px independently while pet runs to intercept landing spot!
        let mut rt_throw = PetRuntime::new_at(t0);
        rt_throw.habit_profile = HabitProfile::Cat;
        rt_throw.body.x = 140.0;
        rt_throw.body.y = 1080.0 - PET_WINDOW_SIZE;
        rt_throw.body.surface = PetSurface::Floor;
        assert!(rt_throw.start_toy_throw(t0, &monitors));
        let throw_start_x = rt_throw.body.x;
        let mut min_plane_x = f64::INFINITY;
        let mut max_plane_x = f64::NEG_INFINITY;
        for step in 1..=125 {
            let now = t0 + Duration::from_millis(step * 33);
            rt_throw.step_active_toy(now, 0.033, &monitors, None, 14);
            if let Some(toy) = &rt_throw.body.active_toy {
                if !toy.caught {
                    assert!(
                        toy.vx > 0.0,
                        "paper-plane flying left->right MUST have positive forward vx (never fly backwards!), got {}",
                        toy.vx
                    );
                }
            }
            if let Some(wx) = rt_throw.dto_at(now, 14).toy_world_x {
                min_plane_x = min_plane_x.min(wx);
                max_plane_x = max_plane_x.max(wx);
            }
        }
        let plane_span = max_plane_x - min_plane_x;
        let throw_travel = (rt_throw.body.x - throw_start_x).abs();
        assert!(
            plane_span >= 320.0,
            "paper-plane should glide >= 320px across desktop, span was {plane_span:.1}px"
        );
        assert!(
            throw_travel >= 220.0,
            "throw toy chase should sprint >= 220px, moved {throw_travel:.1}px"
        );
    }

    #[test]
    fn mixed_dpi_drag_release_across_seam_never_explodes_velocity() {
        let left_1x = MonitorRect {
            x: 0.0,
            y: 0.0,
            width: 1920.0,
            height: 1080.0,
            work_x: 0.0,
            work_y: 0.0,
            work_width: 1920.0,
            work_height: 1040.0,
            scale_factor: 1.0,
            is_primary: true,
        };
        let right_2x = MonitorRect {
            x: 1920.0,
            y: 0.0,
            width: 3840.0,
            height: 2160.0,
            work_x: 1920.0,
            work_y: 0.0,
            work_width: 3840.0,
            work_height: 2080.0,
            scale_factor: 2.0,
            is_primary: false,
        };
        let monitors = vec![left_1x, right_2x];

        let t0 = Instant::now();
        let mut rt = PetRuntime::new_at(t0);
        rt.active = true;
        rt.body.sprite_width = 128.0;
        rt.body.window_size = 284.0;
        rt.body.current_scale = 1.0;
        rt.body.x = 1770.0;
        rt.body.y = 500.0;

        // Gently drag rightward at +250 px/s (+4px per 16ms) across the 1.0x -> 2.0x seam at x=1920
        rt.begin_drag(142.0, 100.0, Some((1912.0, 600.0)), t0);
        let _ = step_active_drag(&mut rt, (1916.0, 600.0), 1.0, t0 + Duration::from_millis(16));
        let _ = step_active_drag(&mut rt, (1920.0, 600.0), 1.0, t0 + Duration::from_millis(32));
        // Seam crossed -> anchor_scale flips 1.0 -> 2.0, shifting window top-left by ~142px in 16ms
        let _ = step_active_drag(&mut rt, (1924.0, 600.0), 2.0, t0 + Duration::from_millis(48));
        let _ = step_active_drag(&mut rt, (1928.0, 600.0), 2.0, t0 + Duration::from_millis(64));

        // Release within 32ms of crossing the seam: must retain gentle +250 px/s velocity, NOT -2600 px/s!
        let _ = finish_drag_inner(&mut rt, &monitors, &[], t0 + Duration::from_millis(64));
        assert!(
            rt.body.vx > 0.0 && rt.body.vx < 500.0,
            "gentle drag across 1x->2x seam must release gently forward, got vx={:.1}",
            rt.body.vx
        );
        assert!(
            rt.body.vy.abs() < 80.0,
            "horizontal drag across 1x->2x seam must not explode vy, got vy={:.1}",
            rt.body.vy
        );

        // Also verify non-macOS `resolve_pet_window_frame_non_macos` preserves visual feet on scale delta
        let (fx, fy, fw, fh) = resolve_pet_window_frame_non_macos(
            &monitors,
            1940.0,
            500.0 - PET_WINDOW_SIZE,
            PET_WINDOW_SIZE,
            1.0,
            0.0,
            0.0,
            0.0,
        );
        assert!((fw - PET_WINDOW_SIZE * 2.0).abs() < 1e-6);
        assert!((fh - PET_WINDOW_SIZE * 2.0).abs() < 1e-6);
        assert!(
            ((fy + fh) - 500.0).abs() < 1e-6,
            "rescaled pet frame must preserve visual feet_y=500, got {}",
            fy + fh
        );
        assert!(
            ((fx + fw * 0.5) - (1940.0 + PET_WINDOW_SIZE * 0.5)).abs() < 1e-6,
            "rescaled pet frame must preserve visual center_x"
        );
    }

    #[test]
    fn dual_monitor_off_work_taxi_and_edge_peekaboo_use_outer_edges_only() {
        let left = MonitorRect::simple(-1920.0, 0.0, 1920.0, 1080.0, false);
        let right = MonitorRect::simple(0.0, 0.0, 1920.0, 1080.0, true);
        let monitors = vec![left, right];

        let mut now = Instant::now();

        // 1. Off-work taxi on Right monitor near inner seam (x=80) MUST drive RIGHT to true outer edge
        let mut rt_right = PetRuntime::new_at(now);
        rt_right.active = true;
        rt_right.body.x = 80.0;
        rt_right.body.y = 1080.0 - PET_WINDOW_SIZE;
        rt_right.body.surface = PetSurface::Floor;
        rt_right.start_taxi_off_work(now, &monitors, "bye".to_string());
        match rt_right.activity {
            PetActivity::TaxiCommute {
                drive_dir,
                target_x,
                ..
            } => {
                assert!(
                    drive_dir > 0.0,
                    "right-monitor taxi near seam must drive RIGHT to true outer edge"
                );
                assert!(target_x >= 1920.0 - PET_WINDOW_SIZE);
            }
            other => panic!("expected TaxiCommute, got {other:?}"),
        }

        // Complete departure & verify return taxi enters from the same true RIGHT outer edge
        now += Duration::from_millis(1700);
        rt_right.step_taxi_commute(now, 0.033);
        now += Duration::from_millis(1200);
        rt_right.step_taxi_commute(now, 0.033);
        now += Duration::from_millis(800);
        rt_right.step_taxi_commute(now, 0.033);
        let mut hid = false;
        for _ in 0..240 {
            now += Duration::from_millis(33);
            if rt_right.step_taxi_commute(now, 0.033).1 {
                hid = true;
                break;
            }
        }
        assert!(hid && rt_right.off_work_away);
        let _ = rt_right.start_taxi_work_return(now, &monitors);
        assert!((rt_right.body.x - (1920.0 - PET_WINDOW_SIZE)).abs() < 1.0);
        match rt_right.activity {
            PetActivity::TaxiCommute { drive_dir, .. } => assert!(drive_dir < 0.0),
            other => panic!("expected return TaxiCommute, got {other:?}"),
        }

        // 2. Off-work taxi on Left monitor near inner seam (x=-260) MUST drive LEFT to true outer edge
        let mut rt_left = PetRuntime::new_at(now);
        rt_left.active = true;
        rt_left.body.x = -260.0;
        rt_left.body.y = 1080.0 - PET_WINDOW_SIZE;
        rt_left.body.surface = PetSurface::Floor;
        rt_left.start_taxi_off_work(now, &monitors, "bye".to_string());
        match rt_left.activity {
            PetActivity::TaxiCommute {
                drive_dir,
                target_x,
                ..
            } => {
                assert!(
                    drive_dir < 0.0,
                    "left-monitor taxi near seam must drive LEFT to true outer edge"
                );
                assert!(target_x <= -1920.0);
            }
            other => panic!("expected TaxiCommute, got {other:?}"),
        }

        // 3. EdgePeekaboo on Right monitor near inner seam MUST target true Right outer edge (never x=0)
        let mut peek_right_body = PetBody {
            x: 80.0,
            y: 1080.0 - PET_WINDOW_SIZE,
            surface: PetSurface::Floor,
            ..Default::default()
        };
        let (skit_r, _) = SkitSession::start_edge_peekaboo(
            now,
            &mut peek_right_body,
            &monitors,
            PetDesktopZoneMode::Free,
            60,
            PetStripAlign::Center,
            0,
        );
        match skit_r {
            SkitSession::EdgePeekaboo {
                edge_is_right,
                edge_target_x,
                ..
            } => {
                assert!(edge_is_right, "EdgePeekaboo on Right monitor must pick Right outer edge");
                assert!((edge_target_x - (1920.0 - PET_WINDOW_SIZE)).abs() < 1.0);
            }
            other => panic!("expected EdgePeekaboo, got {other:?}"),
        }

        // 4. EdgePeekaboo on Left monitor near inner seam MUST target true Left outer edge (never x=0)
        let mut peek_left_body = PetBody {
            x: -260.0,
            y: 1080.0 - PET_WINDOW_SIZE,
            surface: PetSurface::Floor,
            ..Default::default()
        };
        let (skit_l, _) = SkitSession::start_edge_peekaboo(
            now,
            &mut peek_left_body,
            &monitors,
            PetDesktopZoneMode::Free,
            60,
            PetStripAlign::Center,
            0,
        );
        match skit_l {
            SkitSession::EdgePeekaboo {
                edge_is_right,
                edge_target_x,
                ..
            } => {
                assert!(!edge_is_right, "EdgePeekaboo on Left monitor must pick Left outer edge");
                assert!((edge_target_x - (-1920.0)).abs() < 1.0);
            }
            other => panic!("expected EdgePeekaboo, got {other:?}"),
        }

        // 5. Laser toy tracks cursor across connected monitors AND resolves toy DPI scale at toy coords
        let left_1x = MonitorRect {
            x: 0.0,
            y: 0.0,
            width: 1920.0,
            height: 1080.0,
            work_x: 0.0,
            work_y: 0.0,
            work_width: 1920.0,
            work_height: 1080.0,
            scale_factor: 1.0,
            is_primary: true,
        };
        let right_15x = MonitorRect {
            x: 1920.0,
            y: 0.0,
            width: 2560.0,
            height: 1080.0,
            work_x: 1920.0,
            work_y: 0.0,
            work_width: 2560.0,
            work_height: 1080.0,
            scale_factor: 1.5,
            is_primary: false,
        };
        let mixed = vec![left_1x, right_15x];
        let mut rt_laser = PetRuntime::new_at(now);
        rt_laser.active = true;
        rt_laser.update_cached_monitors(&mixed);
        rt_laser.body.x = 1600.0;
        rt_laser.body.y = 1080.0 - PET_WINDOW_SIZE;
        rt_laser.body.surface = PetSurface::Floor;
        assert!(rt_laser.start_toy_laser(now, &mixed, Some((1750.0, 960.0))));
        // Move cursor smoothly across onto the Right 1.5x monitor
        for step in 1..=45 {
            let t = now + Duration::from_millis(step * 33);
            let cursor_x = 2400.0 + (step as f64) * 5.0;
            rt_laser.step_active_toy(t, 0.033, &mixed, Some((cursor_x, 960.0)), 14);
        }
        let frame = rt_laser
            .active_native_toy_frame()
            .expect("laser native frame must be active");
        assert!(
            frame.world_x > 1920.0,
            "laser must follow cursor onto adjacent monitor, got world_x={:.1}",
            frame.world_x
        );
        assert!(
            (frame.scale - 1.5).abs() < 1e-6,
            "native toy frame on 1.5x monitor must resolve scale=1.5, got {}",
            frame.scale
        );
    }

    #[test]
    fn clicking_mischief_and_needy_emote_calms_mood_with_dedicated_lines() {
        let now = Instant::now();
        let monitors = vec![MonitorRect {
            x: 0.0,
            y: 0.0,
            width: 1920.0,
            height: 1080.0,
            work_x: 0.0,
            work_y: 0.0,
            work_width: 1920.0,
            work_height: 1040.0,
            scale_factor: 1.0,
            is_primary: true,
        }];

        // Even at low affection (< 45), calming "!" mischief or "?" needy must respond warmly (never snub).
        let mut rt = PetRuntime::new_at(now);
        rt.active = true;
        rt.pet_id = "xiaoman".to_string();
        rt.habit_profile = HabitProfile::Cat;
        rt.body.affection = 20;
        rt.update_cached_monitors(&monitors);

        rt.trigger_mischief_stage2(now, &monitors, &[], Some(0));
        assert_eq!(rt.body.mood, "mischief");
        assert_eq!(rt.mischief_stage, 2);

        let delta_m = rt.handle_species_petted(now + Duration::from_secs(2));
        assert_eq!(delta_m, 2);
        assert_eq!(rt.mischief_stage, 0);
        assert_eq!(rt.body.mood, "happy");
        let line_m = rt.body.bubble_text.as_deref().unwrap_or("");
        assert!(
            MISCHIEF_CALM_LINES_XIAOMAN.contains(&line_m),
            "expected Xiaoman mischief calm line, got {line_m:?}"
        );

        rt.trigger_needy_stage1(now + Duration::from_secs(5), false);
        assert_eq!(rt.body.mood, "needy");
        assert_eq!(rt.mischief_stage, 1);

        let delta_n = rt.handle_species_petted(now + Duration::from_secs(7));
        assert_eq!(delta_n, 2);
        assert_eq!(rt.mischief_stage, 0);
        assert_eq!(rt.body.mood, "happy");
        let line_n = rt.body.bubble_text.as_deref().unwrap_or("");
        assert!(
            NEEDY_CALM_LINES_XIAOMAN.contains(&line_n),
            "expected Xiaoman needy calm line, got {line_n:?}"
        );
    }

    #[test]
    fn custom_pack_runtime_width_and_habit_profile_resolution() {
        let puppy_meta = (132.0, "puppy".to_string());
        let pixel_meta = (250.0, "pixel".to_string());

        // Auto size uses custom pack's default_width (clamped to 68..=180); missing pack falls back to 100.0
        assert_eq!(
            resolve_runtime_pet_sprite_width("auto", "custom:shiba", Some(&puppy_meta)),
            132.0
        );
        assert_eq!(
            resolve_runtime_pet_sprite_width("auto", "custom:pix", Some(&pixel_meta)),
            180.0
        );
        assert_eq!(
            resolve_runtime_pet_sprite_width("auto", "custom:missing", None),
            100.0
        );
        // Explicit pet_size overrides custom pack default_width
        assert_eq!(
            resolve_runtime_pet_sprite_width("small", "custom:shiba", Some(&puppy_meta)),
            68.0
        );
        assert_eq!(
            resolve_runtime_pet_sprite_width("xlarge", "custom:shiba", Some(&puppy_meta)),
            180.0
        );

        // Habit profile comes from the custom pack metadata (not skin_id), defaulting to Cat when absent
        assert_eq!(
            resolve_runtime_habit_profile("custom:shiba", "cloud-cat", Some(&puppy_meta)),
            HabitProfile::Puppy
        );
        assert_eq!(
            resolve_runtime_habit_profile("custom:pix", "creamy-puppy", Some(&pixel_meta)),
            HabitProfile::Pixel
        );
        assert_eq!(
            resolve_runtime_habit_profile("custom:missing", "pixel-pet", None),
            HabitProfile::Cat
        );
        // Builtin pets remain unchanged
        assert_eq!(
            resolve_runtime_habit_profile("xiaoman", "pixel-pet", None),
            HabitProfile::Cat
        );
    }
}
