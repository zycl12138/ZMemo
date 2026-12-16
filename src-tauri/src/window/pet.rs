use std::sync::{Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use crate::db::{
    DesktopPetStateDto, InWindowPetHostDto, InWindowPetTargetDto, PetSignalPayload,
    UpdateSettingsInput,
};
use crate::platform::{self, normalize_zmemo_perch_type, ExternalWindowRect};
use crate::state::AppState;
use crate::window::drawer::{collect_monitors, DRAWER_LABEL, EVENT_SETTINGS_CHANGED};
use crate::window::geometry::{DockSide, MonitorRect};
#[cfg(not(target_os = "macos"))]
use crate::window::pet_physics::monitor_scale_at;
use crate::window::pet_physics::{
    compute_jump_to_perch, compute_release_velocity, initial_pet_position, step_air, step_ball,
    step_chase_cursor, step_chase_cursor_with_stop_dist, step_climb, step_floor_walk,
    step_window_top_walk, try_attach_screen_edge_climb, try_attach_window_climb,
    validate_supporting_surface, PetBody, PetFacing, PetSurface, PET_WINDOW_SIZE,
};

pub const DESKTOP_PET_LABEL: &str = "desktop-pet";
pub const EVENT_DESKTOP_PET_STATE: &str = "zmemo://desktop-pet-state";
pub const EVENT_PET_SIGNAL: &str = "zmemo://pet-signal";
pub const EVENT_INWINDOW_PET_HOST: &str = "zmemo://inwindow-pet-host";

const MISCHIEF_STAGE1_IDLE: Duration = Duration::from_secs(360);
const MISCHIEF_STAGE2_DELAY: Duration = Duration::from_secs(90);
const MISCHIEF_COOLDOWN_AFTER_STAGE2: Duration = Duration::from_secs(300);
const CARE_REMINDER_INTERVAL: Duration = Duration::from_secs(40 * 60);
const NEEDY_APPROACH_MAX_DURATION: Duration = Duration::from_millis(3200);
const MISCHIEF_CHASE_MAX_DURATION: Duration = Duration::from_millis(5200);
const NEEDY_CURSOR_STOP_DIST: f64 = 64.0;
const MISCHIEF_CURSOR_STOP_DIST: f64 = 56.0;
const SCREEN_EDGE_PAUSE_DURATION: Duration = Duration::from_millis(1600);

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

const FEED_LINES: &[&str] = &[
    "咔嚓咔嚓～小零食真好吃！好感度 +4 💖",
    "啊呜！谢谢投喂，元气满格啦 🍪",
    "最喜欢你给我带好吃的啦～ ✨",
    "嚼嚼嚼…幸福感爆棚！",
];

const HEALING_MINI_NOTES: &[&str] = &[
    "本喵颁布：现在立刻喝一口水！",
    "偷偷给你塞了一张今日好运券 🎫",
    "工作先暂停 5 秒，夸我可爱！",
    "抬头看看远处 10 秒钟，眼睛会感谢你 ✨",
];

#[derive(Debug, Clone, Copy, PartialEq)]
enum PetActivity {
    Idle,
    Airborne,
    Strolling { until: Instant },
    Climbing,
    ScreenEdgePause { until: Instant },
    Chasing,
    ApproachCursor {
        until: Instant,
        stop_dist: f64,
        is_prank: bool,
    },
    PlayingBall { until: Instant },
}

struct PetRuntime {
    generation: u64,
    active: bool,
    body: PetBody,
    activity: PetActivity,
    dragging: bool,
    drag_anchor: (f64, f64),
    drag_samples: Vec<(f64, f64, Instant)>,
    last_drag_emit: Option<Instant>,
    bubble_clear_at: Option<Instant>,
    pose_reset_at: Option<Instant>,
    next_autonomy_at: Instant,
    next_window_check_at: Instant,
    last_interaction_at: Instant,
    next_care_at: Instant,
    mischief_enabled: bool,
    mischief_stage: u8,
    stage1_entered_at: Option<Instant>,
    next_mischief_cooldown_at: Option<Instant>,
    rng_state: u64,
    line_index: usize,
    feed_line_index: usize,
    mini_note_index: usize,
    prank_cycle: usize,
    click_cycle: usize,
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
            dragging: false,
            drag_anchor: (PET_WINDOW_SIZE * 0.5, PET_WINDOW_SIZE * 0.5),
            drag_samples: Vec::with_capacity(16),
            last_drag_emit: None,
            bubble_clear_at: None,
            pose_reset_at: None,
            next_autonomy_at: now + Duration::from_secs(20),
            next_window_check_at: now + Duration::from_millis(1500),
            last_interaction_at: now,
            next_care_at: now + CARE_REMINDER_INTERVAL,
            mischief_enabled: true,
            mischief_stage: 0,
            stage1_entered_at: None,
            next_mischief_cooldown_at: None,
            rng_state: 0x9E37_79B9_7F4A_7C15,
            line_index: 0,
            feed_line_index: 0,
            mini_note_index: 0,
            prank_cycle: 0,
            click_cycle: 0,
        }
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
        let secs = 18 + (self.next_rand() % 18); // 18..=35s
        Duration::from_secs(secs)
    }

    fn next_warm_bubble(&mut self) -> String {
        let pool = if self.body.affection >= 75 {
            WARM_LINES_TIER_2
        } else if self.body.affection >= 40 {
            WARM_LINES_TIER_1
        } else {
            WARM_LINES_TIER_0
        };
        let idx = self.line_index % pool.len();
        self.line_index = self.line_index.wrapping_add(1);
        pool[idx].to_string()
    }

    fn next_feed_bubble(&mut self) -> String {
        let idx = self.feed_line_index % FEED_LINES.len();
        self.feed_line_index = self.feed_line_index.wrapping_add(1);
        FEED_LINES[idx].to_string()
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

    /// Instant forgiveness: any warm interaction calms needy/mischief state immediately.
    fn forgive_and_calm(&mut self, now: Instant) {
        self.last_interaction_at = now;
        self.mischief_stage = 0;
        self.stage1_entered_at = None;
        self.next_mischief_cooldown_at = None;
        self.body.sleeping = false;
        if matches!(self.activity, PetActivity::ApproachCursor { .. }) {
            if self.body.surface == PetSurface::Air {
                self.body.vx = 0.0;
                self.body.vy = 20.0;
                self.activity = PetActivity::Airborne;
            } else {
                self.activity = PetActivity::Idle;
            }
        }
    }

    fn next_mischief_deadline(&self) -> Option<Instant> {
        if !self.mischief_enabled {
            return None;
        }
        match self.mischief_stage {
            0 => Some(self.last_interaction_at + MISCHIEF_STAGE1_IDLE),
            1 => self.stage1_entered_at.map(|t| t + MISCHIEF_STAGE2_DELAY),
            _ => self.next_mischief_cooldown_at,
        }
    }

    fn trigger_needy_stage1(&mut self, now: Instant, has_cursor: bool) {
        self.mischief_stage = 1;
        self.stage1_entered_at = Some(now);
        self.next_mischief_cooldown_at = None;
        self.body.sleeping = false;
        self.body.chasing_cursor = false;
        self.body.ball_active = false;
        self.body.screen_edge_climb = None;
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
        self.body.mood = "mischief".to_string();

        let prank = prank_override.unwrap_or_else(|| (self.next_rand() % 3) as usize) % 3;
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
                    self.activity = PetActivity::Airborne;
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
        if !self.mischief_enabled || self.dragging || self.activity != PetActivity::Idle {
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
        self.body.mood = if local_hour >= 23 || local_hour < 5 {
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
            self.activity = PetActivity::Airborne;
            true
        } else {
            self.body.pose = "happy".to_string();
            self.body.anim = "tilt".to_string();
            self.body.mood = "cozy".to_string();
            self.body.bubble_kind = "chat".to_string();
            self.body.bubble_text = Some("先钉一个速记栏或便签，我再跳上去哦～".to_string());
            self.bubble_clear_at = Some(now + Duration::from_millis(3000));
            self.pose_reset_at = Some(now + Duration::from_millis(1600));
            false
        }
    }
}

struct PetEngine {
    inner: Mutex<PetRuntime>,
    wake: Condvar,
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
    #[cfg(unix)]
    {
        #[repr(C)]
        struct LibcTm {
            tm_sec: i32,
            tm_min: i32,
            tm_hour: i32,
            tm_mday: i32,
            tm_mon: i32,
            tm_year: i32,
            tm_wday: i32,
            tm_yday: i32,
            tm_isdst: i32,
            _pad: [i64; 4],
        }
        extern "C" {
            fn localtime_r(timep: *const i64, result: *mut LibcTm) -> *mut LibcTm;
        }
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as i64;
        let mut out = LibcTm {
            tm_sec: 0,
            tm_min: 0,
            tm_hour: 12,
            tm_mday: 1,
            tm_mon: 0,
            tm_year: 0,
            tm_wday: 0,
            tm_yday: 0,
            tm_isdst: 0,
            _pad: [0; 4],
        };
        // SAFETY: `secs` and `out` are valid stack locals; `localtime_r` is thread-safe POSIX API.
        let ptr = unsafe { localtime_r(&secs, &mut out) };
        if !ptr.is_null() && (0..24).contains(&out.tm_hour) {
            return out.tm_hour as u32;
        }
    }

    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    ((secs / 3600) % 24) as u32
}

fn pick_zmemo_jump_target(
    body: &PetBody,
    zmemo_windows: &[ExternalWindowRect],
    monitors: &[MonitorRect],
) -> Option<(ExternalWindowRect, f64, f64)> {
    let current_key = body.anchored_window.map(|w| w.window_key).unwrap_or(0);
    // Prefer a ZMemo perch we aren't already sitting on; fall back to any perchable ZMemo window.
    let candidates = zmemo_windows
        .iter()
        .filter(|w| w.zmemo_type.is_some())
        .filter(|w| current_key == 0 || w.window_key != current_key)
        .chain(
            zmemo_windows
                .iter()
                .filter(|w| w.zmemo_type.is_some() && current_key != 0 && w.window_key == current_key),
        );

    for win in candidates {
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
/// For `compose` stickies, aligns the perch top edge to the visible input pill (`y + 52.0` unfocused)
/// or capsule roof (`y + 28.0` focused).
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
            if kind == "compose" {
                let focused = win.is_focused().unwrap_or(false);
                let top_inset = if focused { 28.0 } else { 52.0 } * scale;
                let perch_y = y + top_inset;
                let perch_h = (h - top_inset).max(28.0 * scale);
                compose_perches.push(ExternalWindowRect::zmemo(
                    x, perch_y, w, perch_h, kind, key,
                ));
            } else {
                other_sticky_perches.push(ExternalWindowRect::zmemo(x, y, w, h, kind, key));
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

fn move_pet_window(win: &WebviewWindow, _monitors: &[MonitorRect], x: f64, y: f64) {
    #[cfg(target_os = "macos")]
    {
        let _ = platform::set_window_frame_logical(win, x, y, PET_WINDOW_SIZE, PET_WINDOW_SIZE, None);
    }
    #[cfg(not(target_os = "macos"))]
    {
        let scale = if !_monitors.is_empty() {
            monitor_scale_at(
                _monitors,
                x + PET_WINDOW_SIZE * 0.5,
                y + PET_WINDOW_SIZE * 0.5,
            )
        } else {
            win.scale_factor().unwrap_or(1.0).max(0.5)
        };
        let size = PET_WINDOW_SIZE * scale;
        let _ = platform::set_window_frame_desktop(win, x, y, size, size, None);
    }
}

fn persist_affection(app: &AppHandle, score: i64) {
    if let Some(state) = app.try_state::<AppState>() {
        let _ = state.repo.set_pet_affection(score);
    }
}

pub fn get_pet_affection(app: &AppHandle) -> i64 {
    app.try_state::<AppState>()
        .map(|s| s.repo.get_pet_affection())
        .unwrap_or(20)
}

pub fn bump_pet_affection(app: &AppHandle, delta: i64) -> Result<i64, String> {
    let clamped_delta = delta.clamp(-20, 20);
    let next_score = if let Some(state) = app.try_state::<AppState>() {
        let current = state.repo.get_pet_affection();
        state.repo.set_pet_affection(current + clamped_delta)?
    } else {
        (20 + clamped_delta).clamp(0, 100)
    };
    if let Ok(mut rt) = engine().inner.lock() {
        rt.body.affection = next_score;
    }
    Ok(next_score)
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

    // Current host closed or collapsed -> evacuate to best visible window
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

fn emit_state(app: &AppHandle, dto: &DesktopPetStateDto) {
    let _ = app.emit(EVENT_DESKTOP_PET_STATE, dto);
}

/// Wake the pet controller immediately when an anchored ZMemo window moves, focuses, collapses, or closes.
/// Zero-cost no-op when the desktop pet is inactive or not perched on a ZMemo window.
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
                rt.body.pose = "sit".to_string();
                rt.body.anim = "none".to_string();
            }
            if rt.active {
                Some(rt.body.to_dto())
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

/// Synchronize the standalone `desktop-pet` window lifecycle with current settings:
/// - `pet_mode == "desktop" && pet_id != "none"` => ensure window exists and start controller
/// - otherwise => stop controller immediately and destroy window so RAM & CPU return to 0.
pub fn sync_desktop_pet_window(app: &AppHandle) {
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
        rt.generation = rt.generation.wrapping_add(1);
        rt.dragging = false;
        rt.activity = PetActivity::Idle;
        rt.body.chasing_cursor = false;
        rt.body.ball_active = false;
        rt.body.bubble_text = None;
        rt.body.anchored_window = None;
        rt.body.screen_edge_climb = None;
    }
    engine().wake.notify_all();

    if let Some(win) = app.get_webview_window(DESKTOP_PET_LABEL) {
        if win.destroy().is_err() {
            let _ = win.close();
        }
    }
}

fn ensure_desktop_pet_running(app: &AppHandle) {
    let monitors = collect_desktop_monitors(app);
    let cursor = platform::get_cursor_logical_position();
    let (init_x, init_y) = initial_pet_position(&monitors, cursor);

    let (persisted_affection, mischief_enabled) = app
        .try_state::<AppState>()
        .map(|s| {
            let aff = s.repo.get_pet_affection();
            let mis = s
                .repo
                .get_settings()
                .map(|cfg| cfg.pet_mischief_enabled)
                .unwrap_or(true);
            (aff, mis)
        })
        .unwrap_or((20, true));

    let local_hour = current_local_hour();

    let (generation, dto, need_spawn_thread) = {
        let mut rt = match engine().inner.lock() {
            Ok(g) => g,
            Err(_) => return,
        };
        let was_active = rt.active;
        rt.mischief_enabled = mischief_enabled;
        if !was_active {
            let now = Instant::now();
            rt.generation = rt.generation.wrapping_add(1);
            rt.active = true;
            rt.dragging = false;
            rt.activity = PetActivity::Idle;
            rt.last_interaction_at = now;
            rt.next_care_at = now + CARE_REMINDER_INTERVAL;
            rt.mischief_stage = 0;
            rt.stage1_entered_at = None;
            rt.next_mischief_cooldown_at = None;
            rt.body = PetBody {
                x: init_x,
                y: init_y,
                facing: PetFacing::Left,
                surface: PetSurface::Floor,
                pose: "happy".to_string(),
                anim: "hop".to_string(),
                mood: if local_hour >= 23 || local_hour < 5 {
                    "sleepy".to_string()
                } else {
                    "cozy".to_string()
                },
                affection: persisted_affection,
                bubble_kind: "care".to_string(),
                bubble_text: Some(greeting_for_hour(local_hour).to_string()),
                ..Default::default()
            };
            let delay = rt.next_autonomy_delay();
            rt.next_autonomy_at = now + delay;
            rt.pose_reset_at = Some(now + Duration::from_millis(1100));
            rt.bubble_clear_at = Some(now + Duration::from_millis(3400));
        }
        (rt.generation, rt.body.to_dto(), !was_active)
    };

    if app.get_webview_window(DESKTOP_PET_LABEL).is_none() {
        let url = WebviewUrl::App("pet.html".into());
        match WebviewWindowBuilder::new(app, DESKTOP_PET_LABEL, url)
            .title("ZMemo Pet")
            .inner_size(PET_WINDOW_SIZE, PET_WINDOW_SIZE)
            .position(dto.x, dto.y)
            .transparent(true)
            .decorations(false)
            .shadow(false)
            .resizable(false)
            .always_on_top(true)
            .skip_taskbar(true)
            .visible(true)
            .build()
        {
            Ok(win) => {
                platform::configure_desktop_pet_window(&win);
                move_pet_window(&win, &monitors, dto.x, dto.y);
                let destroyed_gen = generation;
                win.on_window_event(move |event| {
                    if let tauri::WindowEvent::Destroyed = event {
                        if let Ok(mut rt) = engine().inner.lock() {
                            if rt.generation == destroyed_gen {
                                rt.active = false;
                                rt.dragging = false;
                                rt.activity = PetActivity::Idle;
                            }
                        }
                        engine().wake.notify_all();
                    }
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
        let _ = win.show();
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

pub fn get_desktop_pet_state(_app: &AppHandle) -> Result<DesktopPetStateDto, String> {
    let rt = engine()
        .inner
        .lock()
        .map_err(|e| format!("pet engine lock poisoned: {e}"))?;
    Ok(rt.body.to_dto())
}

pub fn pet_drag_start(
    app: &AppHandle,
    anchor_x: f64,
    anchor_y: f64,
) -> Result<DesktopPetStateDto, String> {
    let dto = {
        let mut rt = engine()
            .inner
            .lock()
            .map_err(|e| format!("pet engine lock poisoned: {e}"))?;
        let now = Instant::now();
        rt.forgive_and_calm(now);
        rt.dragging = true;
        rt.drag_anchor = (
            anchor_x.clamp(0.0, PET_WINDOW_SIZE),
            anchor_y.clamp(0.0, PET_WINDOW_SIZE),
        );
        rt.drag_samples.clear();
        let (init_x, init_y) = (rt.body.x, rt.body.y);
        rt.drag_samples.push((init_x, init_y, now));
        rt.last_drag_emit = Some(now);
        rt.activity = PetActivity::Idle;
        rt.body.chasing_cursor = false;
        rt.body.ball_active = false;
        rt.body.sleeping = false;
        rt.body.surface = PetSurface::Drag;
        rt.body.anchored_window = None;
        rt.body.screen_edge_climb = None;
        rt.body.vx = 0.0;
        rt.body.vy = 0.0;
        rt.body.pose = "dangle".to_string();
        rt.body.anim = "dangle".to_string();
        rt.body.mood = "excited".to_string();
        rt.pose_reset_at = None;
        rt.body.to_dto()
    };
    engine().wake.notify_all();
    emit_state(app, &dto);
    Ok(dto)
}

pub fn pet_drag_move(app: &AppHandle) -> Result<(), String> {
    let Some((cursor_x, cursor_y)) = platform::get_cursor_logical_position() else {
        return Ok(());
    };
    let Some(win) = app.get_webview_window(DESKTOP_PET_LABEL) else {
        return Ok(());
    };

    #[cfg(target_os = "macos")]
    let (monitors, anchor_scale) = (Vec::<MonitorRect>::new(), 1.0);
    #[cfg(not(target_os = "macos"))]
    let (monitors, anchor_scale) = {
        let mons = collect_desktop_monitors(app);
        let scale = if !mons.is_empty() {
            monitor_scale_at(&mons, cursor_x, cursor_y)
        } else {
            win.scale_factor().unwrap_or(1.0).max(0.5)
        };
        (mons, scale)
    };

    let (new_x, new_y, maybe_emit) = {
        let mut rt = engine()
            .inner
            .lock()
            .map_err(|e| format!("pet engine lock poisoned: {e}"))?;
        if !rt.dragging {
            return Ok(());
        }
        let next_x = cursor_x - rt.drag_anchor.0 * anchor_scale;
        let next_y = cursor_y - rt.drag_anchor.1 * anchor_scale;
        let dx = next_x - rt.body.x;
        let prev_facing = rt.body.facing;
        if dx > 2.5 {
            rt.body.facing = PetFacing::Right;
        } else if dx < -2.5 {
            rt.body.facing = PetFacing::Left;
        }
        rt.body.x = next_x;
        rt.body.y = next_y;

        let now = Instant::now();
        rt.drag_samples.push((next_x, next_y, now));
        if rt.drag_samples.len() > 12 {
            let excess = rt.drag_samples.len() - 12;
            rt.drag_samples.drain(0..excess);
        }

        let facing_changed = rt.body.facing != prev_facing;
        let throttle_ok = rt
            .last_drag_emit
            .map(|t| now.duration_since(t) >= Duration::from_millis(33))
            .unwrap_or(true);
        let emit_dto = if facing_changed || throttle_ok {
            rt.last_drag_emit = Some(now);
            Some(rt.body.to_dto())
        } else {
            None
        };

        (next_x, next_y, emit_dto)
    };

    move_pet_window(&win, &monitors, new_x, new_y);
    if let Some(dto) = maybe_emit {
        emit_state(app, &dto);
    }
    Ok(())
}

pub fn pet_drag_end(app: &AppHandle) -> Result<DesktopPetStateDto, String> {
    let monitors = collect_desktop_monitors(app);
    let (_zmemo_windows, all_windows) = collect_all_perch_windows(app);

    let (dto, snap_pos) = {
        let mut rt = engine()
            .inner
            .lock()
            .map_err(|e| format!("pet engine lock poisoned: {e}"))?;
        rt.dragging = false;
        rt.last_interaction_at = Instant::now();
        let (vx, vy) = compute_release_velocity(&rt.drag_samples);
        rt.drag_samples.clear();

        // If gently dropped right against a climbable window vertical edge (ZMemo or external), latch & climb!
        let gentle_release = vx.abs() < 220.0 && vy.abs() < 260.0;
        let attached_climb = gentle_release
            && try_attach_window_climb(&mut rt.body, &monitors, &all_windows, 32.0, true);

        if attached_climb {
            rt.activity = PetActivity::Climbing;
            let pos = (rt.body.x, rt.body.y);
            (rt.body.to_dto(), Some(pos))
        } else {
            rt.body.vx = vx;
            rt.body.vy = vy;
            rt.body.surface = PetSurface::Air;
            rt.body.anchored_window = None;
            rt.body.screen_edge_climb = None;
            rt.body.pose = "fall".to_string();
            rt.body.anim = "fall".to_string();
            rt.activity = PetActivity::Airborne;
            (rt.body.to_dto(), None)
        }
    };

    if let (Some(win), Some((x, y))) = (app.get_webview_window(DESKTOP_PET_LABEL), snap_pos) {
        move_pet_window(&win, &monitors, x, y);
    }
    engine().wake.notify_all();
    emit_state(app, &dto);
    Ok(dto)
}

pub fn pet_set_chase_cursor(app: &AppHandle, enabled: bool) -> Result<DesktopPetStateDto, String> {
    let dto = {
        let mut rt = engine()
            .inner
            .lock()
            .map_err(|e| format!("pet engine lock poisoned: {e}"))?;
        let now = Instant::now();
        rt.forgive_and_calm(now);
        rt.body.chasing_cursor = enabled;
        rt.body.sleeping = false;
        rt.body.screen_edge_climb = None;
        if enabled {
            rt.dragging = false;
            rt.body.ball_active = false;
            rt.activity = PetActivity::Chasing;
            rt.body.mood = "excited".to_string();
            rt.body.bubble_kind = "chat".to_string();
            rt.body.bubble_text = Some("来抓鼠标啦！".to_string());
            rt.bubble_clear_at = Some(now + Duration::from_secs(2));
        } else if rt.body.surface == PetSurface::Air {
            rt.body.vx = 0.0;
            rt.body.vy = 20.0;
            rt.activity = PetActivity::Airborne;
        } else {
            rt.activity = PetActivity::Idle;
            rt.body.pose = "sit".to_string();
            rt.body.anim = "none".to_string();
            rt.body.mood = "cozy".to_string();
            let delay = rt.next_autonomy_delay();
            rt.next_autonomy_at = now + delay;
        }
        rt.body.to_dto()
    };
    engine().wake.notify_all();
    emit_state(app, &dto);
    Ok(dto)
}

pub fn pet_trigger_action(app: &AppHandle, action: &str) -> Result<DesktopPetStateDto, String> {
    let normalized = action.trim().to_lowercase();
    if normalized == "return-to-window" {
        if let Some(state) = app.try_state::<AppState>() {
            if let Ok(updated) = state.repo.update_settings(UpdateSettingsInput {
                pet_mode: Some("in-window".to_string()),
                ..Default::default()
            }) {
                let _ = app.emit(EVENT_SETTINGS_CHANGED, &updated);
            }
        }
        let dto = get_desktop_pet_state(app)?;
        destroy_desktop_pet(app);
        return Ok(dto);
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

    let (dto, move_to, new_affection) = {
        let mut rt = engine()
            .inner
            .lock()
            .map_err(|e| format!("pet engine lock poisoned: {e}"))?;
        let now = Instant::now();
        rt.body.sleeping = false;
        let mut move_to = None;
        let mut new_affection: Option<i64> = None;

        match normalized.as_str() {
            "petted" => {
                rt.forgive_and_calm(now);
                new_affection = Some(rt.apply_affection_delta(2));
                rt.body.mood = "happy".to_string();
                rt.body.pose = "petted".to_string();
                rt.body.anim = "pat".to_string();
                rt.body.bubble_kind = "chat".to_string();
                let line = rt.next_warm_bubble();
                rt.body.bubble_text = Some(line);
                rt.bubble_clear_at = Some(now + Duration::from_millis(3200));
                rt.pose_reset_at = Some(now + Duration::from_millis(2400));
                let delay = rt.next_autonomy_delay();
                rt.next_autonomy_at = now + delay;
            }
            "click" => {
                rt.forgive_and_calm(now);
                new_affection = Some(rt.apply_affection_delta(1));
                let anims = ["hop", "wag", "roll"];
                let anim = anims[rt.click_cycle % anims.len()];
                rt.click_cycle = rt.click_cycle.wrapping_add(1);
                rt.body.mood = "happy".to_string();
                rt.body.pose = "happy".to_string();
                rt.body.anim = anim.to_string();
                rt.body.bubble_kind = "chat".to_string();
                let line = rt.next_warm_bubble();
                rt.body.bubble_text = Some(line);
                rt.bubble_clear_at = Some(now + Duration::from_millis(2800));
                rt.pose_reset_at = Some(now + Duration::from_millis(1600));
                let delay = rt.next_autonomy_delay();
                rt.next_autonomy_at = now + delay;
            }
            "feed" => {
                rt.forgive_and_calm(now);
                new_affection = Some(rt.apply_affection_delta(4));
                rt.body.mood = "happy".to_string();
                rt.body.pose = "happy".to_string();
                rt.body.anim = "munch".to_string();
                rt.body.bubble_kind = "chat".to_string();
                let line = rt.next_feed_bubble();
                rt.body.bubble_text = Some(line);
                rt.bubble_clear_at = Some(now + Duration::from_millis(3200));
                rt.pose_reset_at = Some(now + Duration::from_millis(2200));
                let delay = rt.next_autonomy_delay();
                rt.next_autonomy_at = now + delay;
            }
            "ball" => {
                rt.forgive_and_calm(now);
                rt.body.chasing_cursor = false;
                rt.body.screen_edge_climb = None;
                rt.body.ball_active = true;
                rt.body.ball_x = 78.0;
                rt.body.ball_y = 66.0;
                let dir = if rt.next_rand() % 2 == 0 { 1.0 } else { -1.0 };
                rt.body.ball_vx = dir * (135.0 + (rt.next_rand() % 65) as f64);
                rt.body.ball_vy = -280.0;
                rt.body.mood = "excited".to_string();
                rt.body.pose = "happy".to_string();
                rt.body.anim = "hop".to_string();
                rt.body.bubble_kind = "chat".to_string();
                rt.body.bubble_text = Some("接球！".to_string());
                rt.bubble_clear_at = Some(now + Duration::from_millis(2200));
                rt.activity = PetActivity::PlayingBall {
                    until: now + Duration::from_millis(3600),
                };
            }
            "wander" => {
                rt.body.chasing_cursor = false;
                rt.body.ball_active = false;
                rt.body.screen_edge_climb = None;
                rt.body.mood = "cozy".to_string();
                if rt.next_rand() % 2 == 0 {
                    rt.body.facing = rt.body.facing.flipped();
                }
                if rt.body.surface == PetSurface::Air
                    || rt.body.surface == PetSurface::ClimbLeft
                    || rt.body.surface == PetSurface::ClimbRight
                {
                    rt.body.surface = PetSurface::Air;
                    rt.body.anchored_window = None;
                    rt.activity = PetActivity::Airborne;
                } else {
                    rt.activity = PetActivity::Strolling {
                        until: now + Duration::from_millis(3800),
                    };
                    rt.body.pose = "walk".to_string();
                    rt.body.anim = "walk".to_string();
                }
            }
            "sit" => {
                rt.body.chasing_cursor = false;
                rt.body.ball_active = false;
                rt.body.screen_edge_climb = None;
                rt.body.mood = "cozy".to_string();
                if rt.body.surface == PetSurface::Air
                    || rt.body.surface == PetSurface::ClimbLeft
                    || rt.body.surface == PetSurface::ClimbRight
                {
                    rt.body.surface = PetSurface::Air;
                    rt.body.anchored_window = None;
                    rt.activity = PetActivity::Airborne;
                } else {
                    rt.activity = PetActivity::Idle;
                    rt.body.pose = "sit".to_string();
                    rt.body.anim = "none".to_string();
                    rt.pose_reset_at = None;
                    let delay = rt.next_autonomy_delay();
                    rt.next_autonomy_at = now + delay;
                }
            }
            "climb-nearest" => {
                rt.body.chasing_cursor = false;
                rt.body.ball_active = false;
                rt.body.screen_edge_climb = None;
                if try_attach_window_climb(&mut rt.body, &monitors, &all_windows, 4000.0, false) {
                    rt.activity = PetActivity::Climbing;
                    rt.body.mood = "excited".to_string();
                    rt.body.bubble_kind = "chat".to_string();
                    rt.body.bubble_text = Some("爬窗去啦！".to_string());
                    rt.bubble_clear_at = Some(now + Duration::from_millis(1800));
                    move_to = Some((rt.body.x, rt.body.y));
                } else if try_attach_screen_edge_climb(&mut rt.body, &monitors) {
                    rt.activity = PetActivity::Climbing;
                    rt.body.mood = "excited".to_string();
                    rt.body.bubble_kind = "chat".to_string();
                    rt.body.bubble_text = Some("全屏也挡不住我爬边边看你～".to_string());
                    rt.bubble_clear_at = Some(now + Duration::from_millis(2400));
                    move_to = Some((rt.body.x, rt.body.y));
                } else {
                    rt.body.pose = "happy".to_string();
                    rt.body.anim = "hop".to_string();
                    rt.body.bubble_kind = "chat".to_string();
                    rt.body.bubble_text = Some("附近没有可爬的窗口哦".to_string());
                    rt.bubble_clear_at = Some(now + Duration::from_millis(2400));
                    rt.pose_reset_at = Some(now + Duration::from_millis(1400));
                }
            }
            "climb-edge" => {
                rt.body.chasing_cursor = false;
                rt.body.ball_active = false;
                rt.body.anchored_window = None;
                if try_attach_screen_edge_climb(&mut rt.body, &monitors) {
                    rt.activity = PetActivity::Climbing;
                    rt.body.mood = "excited".to_string();
                    rt.body.bubble_kind = "chat".to_string();
                    rt.body.bubble_text = Some("全屏也挡不住我爬边边看你～".to_string());
                    rt.bubble_clear_at = Some(now + Duration::from_millis(2600));
                    move_to = Some((rt.body.x, rt.body.y));
                } else {
                    rt.body.pose = "happy".to_string();
                    rt.body.anim = "hop".to_string();
                    rt.body.bubble_kind = "chat".to_string();
                    rt.body.bubble_text = Some("找不到屏幕边边啦".to_string());
                    rt.bubble_clear_at = Some(now + Duration::from_millis(2200));
                    rt.pose_reset_at = Some(now + Duration::from_millis(1400));
                }
            }
            "jump-to-zmemo" => {
                rt.forgive_and_calm(now);
                rt.launch_jump_to_zmemo(now, &monitors, &zmemo_windows);
            }
            "mischief-now" => {
                let choice = rt.prank_cycle % 3;
                rt.prank_cycle = rt.prank_cycle.wrapping_add(1);
                rt.trigger_mischief_stage2(now, &monitors, &zmemo_windows, Some(choice));
            }
            other => {
                return Err(format!("unsupported desktop pet action '{other}'"));
            }
        }

        (rt.body.to_dto(), move_to, new_affection)
    };

    if let Some(score) = new_affection {
        persist_affection(app, score);
    }
    if let (Some(win), Some((x, y))) = (app.get_webview_window(DESKTOP_PET_LABEL), move_to) {
        move_pet_window(&win, &monitors, x, y);
    }
    engine().wake.notify_all();
    emit_state(app, &dto);
    Ok(dto)
}

pub fn pet_set_click_through(app: &AppHandle, enabled: bool) -> Result<(), String> {
    if let Some(win) = app.get_webview_window(DESKTOP_PET_LABEL) {
        win.set_ignore_cursor_events(enabled)
            .map_err(|e| format!("failed to toggle desktop-pet click-through: {e}"))?;
    }
    Ok(())
}

/// Broadcast `zmemo://pet-signal` to all windows AND animate the desktop pet if active.
pub fn emit_pet_signal(app: &AppHandle, signal: &str, count: Option<i64>) -> Result<(), String> {
    let trimmed = signal.trim().to_string();
    let payload = PetSignalPayload {
        signal: trimmed.clone(),
        count,
    };
    let _ = app.emit(EVENT_PET_SIGNAL, &payload);

    let (maybe_dto, new_affection) = {
        let mut rt = engine()
            .inner
            .lock()
            .map_err(|e| format!("pet engine lock poisoned: {e}"))?;
        if !rt.active || rt.dragging {
            (None, None)
        } else {
            let now = Instant::now();
            let perched_zmemo = rt.body.anchored_zmemo_type();
            let mut new_affection = None;
            rt.body.sleeping = false;
            match trimmed.as_str() {
                "note-added" => {
                    rt.body.mood = "happy".to_string();
                    rt.body.pose = "happy".to_string();
                    rt.body.anim = "perk".to_string();
                    rt.body.bubble_kind = "chat".to_string();
                    rt.body.bubble_text = Some(
                        if perched_zmemo == Some("compose") {
                            "叮！速记栏新记了一条，超麻利 ✨"
                        } else {
                            "记好啦！"
                        }
                        .to_string(),
                    );
                    rt.bubble_clear_at = Some(now + Duration::from_millis(2400));
                    rt.pose_reset_at = Some(now + Duration::from_millis(1800));
                }
                "typing" => {
                    if rt.activity == PetActivity::Idle || perched_zmemo.is_some() {
                        rt.body.pose = "stand".to_string();
                        rt.body.anim = "type".to_string();
                        if perched_zmemo.is_some() {
                            rt.body.mood = "excited".to_string();
                        }
                        rt.pose_reset_at = Some(now + Duration::from_millis(900));
                    }
                }
                "note-completed" => {
                    rt.forgive_and_calm(now);
                    new_affection = Some(rt.apply_affection_delta(2));
                    rt.body.mood = "happy".to_string();
                    rt.body.pose = "happy".to_string();
                    rt.body.anim = "hop".to_string();
                    rt.body.bubble_kind = "chat".to_string();
                    rt.body.bubble_text = Some(
                        if perched_zmemo.is_some() {
                            "在你便签顶上给你鼓掌！划掉一条超棒 👏"
                        } else {
                            "划掉一条，超棒！"
                        }
                        .to_string(),
                    );
                    rt.bubble_clear_at = Some(now + Duration::from_millis(2600));
                    rt.pose_reset_at = Some(now + Duration::from_millis(1800));
                }
                "all-done" | "celebrate" => {
                    rt.forgive_and_calm(now);
                    new_affection = Some(rt.apply_affection_delta(5));
                    rt.body.mood = "excited".to_string();
                    rt.body.pose = "happy".to_string();
                    rt.body.anim = "celebrate".to_string();
                    rt.body.bubble_kind = "chat".to_string();
                    rt.body.bubble_text = Some("全部搞定！今天闪闪发光 ✨".to_string());
                    rt.bubble_clear_at = Some(now + Duration::from_millis(3600));
                    rt.pose_reset_at = Some(now + Duration::from_millis(2600));
                }
                "overdue" => {
                    if matches!(count, Some(n) if n <= 0) {
                        if rt.body.pose == "worried" {
                            rt.body.pose = "sit".to_string();
                            rt.body.anim = "none".to_string();
                            rt.body.mood = "cozy".to_string();
                            rt.body.bubble_text = None;
                            rt.body.bubble_kind = "chat".to_string();
                            rt.bubble_clear_at = None;
                            rt.pose_reset_at = None;
                        } else {
                            return Ok(());
                        }
                    } else {
                        rt.body.mood = "needy".to_string();
                        rt.body.pose = "worried".to_string();
                        rt.body.anim = "worried-shake".to_string();
                        rt.body.bubble_kind = "care".to_string();
                        let text = match count {
                            Some(n) if n > 0 => format!("有 {n} 条待办过期啦"),
                            _ => "有事过期啦".to_string(),
                        };
                        rt.body.bubble_text = Some(text);
                        rt.bubble_clear_at = Some(now + Duration::from_millis(3400));
                        rt.pose_reset_at = Some(now + Duration::from_millis(2600));
                    }
                }
                _ => {}
            }
            (Some(rt.body.to_dto()), new_affection)
        }
    };

    if let Some(score) = new_affection {
        persist_affection(app, score);
    }
    if let Some(dto) = maybe_dto {
        engine().wake.notify_all();
        emit_state(app, &dto);
    }
    Ok(())
}

// ============================================================================
// Single Event-Driven Controller Thread (0% Idle CPU via Condvar blocking)
// ============================================================================

fn controller_loop(app: AppHandle, my_gen: u64) {
    let mut last_tick = Instant::now();
    let mut last_emit = Instant::now();

    loop {
        let (activity, dragging, surface, wait_duration, need_cursor_for_idle) = {
            let mut rt = match engine().inner.lock() {
                Ok(g) => g,
                Err(_) => return,
            };
            if !rt.active || rt.generation != my_gen {
                return;
            }

            let now = Instant::now();
            let mut expired_emit = false;

            if let Some(t) = rt.bubble_clear_at {
                if now >= t {
                    rt.bubble_clear_at = None;
                    rt.body.bubble_text = None;
                    rt.body.bubble_kind = "chat".to_string();
                    expired_emit = true;
                }
            }
            if let Some(t) = rt.pose_reset_at {
                if now >= t {
                    rt.pose_reset_at = None;
                    if rt.activity == PetActivity::Idle && !rt.dragging {
                        rt.body.pose = if rt.mischief_stage == 1 {
                            "worried"
                        } else {
                            "sit"
                        }
                        .to_string();
                        rt.body.anim = if rt.mischief_stage == 1 {
                            "pout"
                        } else {
                            "none"
                        }
                        .to_string();
                        if rt.mischief_stage == 0 && !rt.body.sleeping {
                            rt.body.mood = "cozy".to_string();
                        }
                        expired_emit = true;
                    }
                }
            }
            if expired_emit {
                let dto = rt.body.to_dto();
                drop(rt);
                emit_state(&app, &dto);
                last_emit = Instant::now();
                continue;
            }

            if rt.dragging {
                // Dragging is driven directly by `pet_drag_move`; sleep completely until drag ends.
                drop(engine().wake.wait(rt));
                last_tick = Instant::now();
                continue;
            }

            let mut need_cursor_for_idle = false;
            let wait = match rt.activity {
                PetActivity::Airborne | PetActivity::PlayingBall { .. } => {
                    Some(Duration::from_millis(16))
                }
                PetActivity::Strolling { .. } | PetActivity::Climbing => {
                    Some(Duration::from_millis(33))
                }
                PetActivity::Chasing | PetActivity::ApproachCursor { .. } => {
                    Some(Duration::from_millis(24))
                }
                PetActivity::ScreenEdgePause { until } => {
                    if until > now {
                        let dur = until.saturating_duration_since(now);
                        drop(engine().wake.wait_timeout(rt, dur));
                        last_tick = Instant::now();
                        continue;
                    }
                    None
                }
                PetActivity::Idle => {
                    // Compute earliest future deadline across all idle timers (0% CPU between wakes).
                    let mut next_wake = rt.next_autonomy_at.min(rt.next_care_at);
                    if let Some(t) = rt.bubble_clear_at {
                        next_wake = next_wake.min(t);
                    }
                    if let Some(t) = rt.pose_reset_at {
                        next_wake = next_wake.min(t);
                    }
                    if let Some(t) = rt.next_mischief_deadline() {
                        if now >= t {
                            need_cursor_for_idle = true;
                        }
                        next_wake = next_wake.min(t);
                    }
                    if rt.body.surface == PetSurface::WindowTop {
                        next_wake = next_wake.min(rt.next_window_check_at);
                    }
                    if next_wake > now {
                        let dur = next_wake.saturating_duration_since(now);
                        drop(engine().wake.wait_timeout(rt, dur));
                        last_tick = Instant::now();
                        continue;
                    }
                    None
                }
            };

            (
                rt.activity,
                rt.dragging,
                rt.body.surface,
                wait,
                need_cursor_for_idle,
            )
        };

        if dragging {
            continue;
        }

        // If active animation/physics, pace frame cleanly while staying interruptible via Condvar.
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

        // Fetch OS geometry outside the engine mutex
        let monitors = collect_desktop_monitors(&app);
        let need_perch_windows = matches!(
            activity,
            PetActivity::Airborne | PetActivity::Climbing | PetActivity::Idle
        ) || surface == PetSurface::WindowTop;
        let (zmemo_windows, all_windows) = if need_perch_windows {
            collect_all_perch_windows(&app)
        } else {
            (Vec::new(), Vec::new())
        };
        let cursor = if matches!(
            activity,
            PetActivity::Chasing | PetActivity::ApproachCursor { .. }
        ) || need_cursor_for_idle
        {
            platform::get_cursor_logical_position()
        } else {
            None
        };

        let mut moved_to: Option<(f64, f64)> = None;
        let mut emit_dto: Option<DesktopPetStateDto> = None;
        let mut extra_chase_sleep = false;

        {
            let mut rt = match engine().inner.lock() {
                Ok(g) => g,
                Err(_) => return,
            };
            if !rt.active || rt.generation != my_gen || rt.dragging {
                continue;
            }

            let prev_x = rt.body.x;
            let prev_y = rt.body.y;
            let prev_pose = rt.body.pose.clone();
            let prev_anim = rt.body.anim.clone();
            let prev_surface = rt.body.surface;
            let prev_facing = rt.body.facing;
            let prev_zmemo = rt.body.anchored_zmemo_type();

            match rt.activity {
                PetActivity::Airborne => {
                    let landed = step_air(&mut rt.body, dt, &monitors, &all_windows);
                    moved_to = Some((rt.body.x, rt.body.y));
                    if landed {
                        rt.activity = PetActivity::Idle;
                        let delay = rt.next_autonomy_delay();
                        rt.next_autonomy_at = now + delay;
                        rt.next_window_check_at = now + Duration::from_millis(1500);
                        if rt.mischief_stage == 1 {
                            rt.body.pose = "worried".to_string();
                            rt.body.anim = "pout".to_string();
                            rt.pose_reset_at = None;
                        } else {
                            rt.pose_reset_at = Some(now + Duration::from_millis(650));
                        }
                        emit_dto = Some(rt.body.to_dto());
                    }
                }
                PetActivity::Strolling { until } => {
                    let hit = match rt.body.surface {
                        PetSurface::WindowTop => {
                            step_window_top_walk(&mut rt.body, dt, &monitors, &all_windows)
                        }
                        _ => step_floor_walk(&mut rt.body, dt, &monitors),
                    };
                    moved_to = Some((rt.body.x, rt.body.y));

                    if rt.body.surface == PetSurface::Air {
                        rt.activity = PetActivity::Airborne;
                        emit_dto = Some(rt.body.to_dto());
                    } else if now >= until {
                        rt.activity = PetActivity::Idle;
                        rt.body.pose = "sit".to_string();
                        rt.body.anim = "none".to_string();
                        let delay = rt.next_autonomy_delay();
                        rt.next_autonomy_at = now + delay;
                        rt.next_window_check_at = now + Duration::from_millis(1500);
                        emit_dto = Some(rt.body.to_dto());
                    } else if hit && rt.body.surface == PetSurface::Floor {
                        let roll = rt.next_rand() % 4;
                        if roll == 0
                            && try_attach_window_climb(
                                &mut rt.body,
                                &monitors,
                                &all_windows,
                                42.0,
                                true,
                            )
                        {
                            rt.activity = PetActivity::Climbing;
                            moved_to = Some((rt.body.x, rt.body.y));
                            emit_dto = Some(rt.body.to_dto());
                        }
                    }
                }
                PetActivity::Climbing => {
                    let done = step_climb(&mut rt.body, dt, &monitors, &all_windows);
                    moved_to = Some((rt.body.x, rt.body.y));
                    if done {
                        if rt.body.surface == PetSurface::Air {
                            rt.activity = PetActivity::Airborne;
                        } else if rt.body.screen_edge_climb.is_some() {
                            // Pause & wave playfully on the fullscreen outer edge before hopping back down!
                            rt.body.bubble_kind = "chat".to_string();
                            rt.body.bubble_text = Some("全屏也挡不住我爬边边看你～".to_string());
                            rt.bubble_clear_at = Some(now + Duration::from_millis(2800));
                            rt.activity = PetActivity::ScreenEdgePause {
                                until: now + SCREEN_EDGE_PAUSE_DURATION,
                            };
                        } else {
                            rt.activity = PetActivity::Idle;
                            let delay = rt.next_autonomy_delay();
                            rt.next_autonomy_at = now + delay;
                            rt.next_window_check_at = now + Duration::from_millis(1500);
                            rt.pose_reset_at = Some(now + Duration::from_millis(900));
                        }
                        emit_dto = Some(rt.body.to_dto());
                    }
                }
                PetActivity::ScreenEdgePause { until } => {
                    if now >= until {
                        let hop_vx = match rt.body.screen_edge_climb.map(|e| e.side) {
                            Some(DockSide::Left) => 195.0,
                            Some(DockSide::Right) => -195.0,
                            None => 0.0,
                        };
                        rt.body.screen_edge_climb = None;
                        rt.body.anchored_window = None;
                        rt.body.surface = PetSurface::Air;
                        rt.body.vx = hop_vx;
                        rt.body.vy = -260.0;
                        rt.body.facing = if hop_vx < 0.0 {
                            PetFacing::Left
                        } else {
                            PetFacing::Right
                        };
                        rt.body.pose = "happy".to_string();
                        rt.body.anim = "hop".to_string();
                        rt.activity = PetActivity::Airborne;
                        emit_dto = Some(rt.body.to_dto());
                    }
                }
                PetActivity::Chasing => {
                    if let Some(cur) = cursor {
                        let moved = step_chase_cursor(&mut rt.body, cur, dt, &monitors);
                        if moved {
                            moved_to = Some((rt.body.x, rt.body.y));
                        } else {
                            extra_chase_sleep = true;
                        }
                    } else {
                        extra_chase_sleep = true;
                    }
                }
                PetActivity::ApproachCursor {
                    until,
                    stop_dist,
                    is_prank,
                } => {
                    let reached_or_expired = if now >= until {
                        true
                    } else if let Some(cur) = cursor {
                        let moved = step_chase_cursor_with_stop_dist(
                            &mut rt.body,
                            cur,
                            dt,
                            &monitors,
                            stop_dist,
                        );
                        if moved {
                            moved_to = Some((rt.body.x, rt.body.y));
                        }
                        !moved
                    } else {
                        true
                    };

                    if reached_or_expired {
                        if rt.body.surface == PetSurface::Air {
                            rt.body.vx = 0.0;
                            rt.body.vy = 20.0;
                            rt.activity = PetActivity::Airborne;
                        } else {
                            rt.activity = PetActivity::Idle;
                            if !is_prank && rt.mischief_stage == 1 {
                                rt.body.pose = "worried".to_string();
                                rt.body.anim = "pout".to_string();
                                rt.body.mood = "needy".to_string();
                            } else {
                                rt.body.pose = "sit".to_string();
                                rt.body.anim = "wag".to_string();
                                rt.pose_reset_at = Some(now + Duration::from_millis(1400));
                            }
                            let delay = rt.next_autonomy_delay();
                            rt.next_autonomy_at = now + delay;
                        }
                        emit_dto = Some(rt.body.to_dto());
                    }
                }
                PetActivity::PlayingBall { until } => {
                    let still_bouncing = step_ball(&mut rt.body, dt);
                    if !still_bouncing || now >= until {
                        rt.body.ball_active = false;
                        rt.activity = PetActivity::Idle;
                        rt.body.pose = "sit".to_string();
                        rt.body.anim = "none".to_string();
                        rt.body.mood = "cozy".to_string();
                        let delay = rt.next_autonomy_delay();
                        rt.next_autonomy_at = now + delay;
                    }
                    emit_dto = Some(rt.body.to_dto());
                }
                PetActivity::Idle => {
                    // 1. Check perched window stability (and smoothly follow ZMemo window movement)
                    if rt.body.surface == PetSurface::WindowTop && now >= rt.next_window_check_at {
                        rt.next_window_check_at = now + Duration::from_millis(1500);
                        if validate_supporting_surface(&mut rt.body, &monitors, &all_windows) {
                            rt.activity = PetActivity::Airborne;
                            emit_dto = Some(rt.body.to_dto());
                        } else if (rt.body.x - prev_x).abs() > 0.5
                            || (rt.body.y - prev_y).abs() > 0.5
                        {
                            moved_to = Some((rt.body.x, rt.body.y));
                            emit_dto = Some(rt.body.to_dto());
                        }
                    }

                    // 2. ~40-minute emotional care / hydration / time-of-day reminder
                    if rt.activity == PetActivity::Idle && now >= rt.next_care_at {
                        rt.trigger_care_reminder(now, current_local_hour());
                        emit_dto = Some(rt.body.to_dto());
                    }

                    // 3. 2-Stage Idle Mischief (Stage 1 needy @ 6min, Stage 2 prank @ +90s)
                    if rt.activity == PetActivity::Idle
                        && rt.evaluate_idle_mischief(
                            now,
                            &monitors,
                            &zmemo_windows,
                            cursor.is_some(),
                        )
                    {
                        emit_dto = Some(rt.body.to_dto());
                    }

                    // 4. Low-frequency autonomy wake (every 18..35s)
                    if rt.activity == PetActivity::Idle && now >= rt.next_autonomy_at {
                        let choice = rt.next_rand() % 10;
                        if choice == 0
                            && !zmemo_windows.is_empty()
                            && rt.launch_jump_to_zmemo(now, &monitors, &zmemo_windows)
                        {
                            emit_dto = Some(rt.body.to_dto());
                        } else if choice < 2 && rt.body.surface == PetSurface::Floor {
                            if try_attach_window_climb(
                                &mut rt.body,
                                &monitors,
                                &all_windows,
                                280.0,
                                false,
                            ) || (all_windows.is_empty()
                                && try_attach_screen_edge_climb(&mut rt.body, &monitors))
                            {
                                rt.activity = PetActivity::Climbing;
                                moved_to = Some((rt.body.x, rt.body.y));
                                emit_dto = Some(rt.body.to_dto());
                            } else {
                                let delay = rt.next_autonomy_delay();
                                rt.next_autonomy_at = now + delay;
                            }
                        } else if choice < 8 {
                            if rt.next_rand() % 2 == 0 {
                                rt.body.facing = rt.body.facing.flipped();
                            }
                            let walk_ms = 2400 + (rt.next_rand() % 2600);
                            rt.activity = PetActivity::Strolling {
                                until: now + Duration::from_millis(walk_ms),
                            };
                            rt.body.sleeping = false;
                            rt.body.pose = "walk".to_string();
                            rt.body.anim = "walk".to_string();
                            emit_dto = Some(rt.body.to_dto());
                        } else {
                            // Gentle nap/yawn without running a loop (0% CPU!)
                            rt.body.sleeping = true;
                            rt.body.mood = "sleepy".to_string();
                            rt.body.pose = "sleep".to_string();
                            rt.body.anim = "yawn".to_string();
                            let delay = rt.next_autonomy_delay();
                            rt.next_autonomy_at = now + delay;
                            emit_dto = Some(rt.body.to_dto());
                        }
                    }
                }
            }

            if emit_dto.is_none() {
                let state_changed = rt.body.pose != prev_pose
                    || rt.body.anim != prev_anim
                    || rt.body.surface != prev_surface
                    || rt.body.facing != prev_facing
                    || rt.body.anchored_zmemo_type() != prev_zmemo;
                let pos_changed =
                    (rt.body.x - prev_x).abs() >= 1.5 || (rt.body.y - prev_y).abs() >= 1.5;
                if state_changed
                    || (pos_changed && now.duration_since(last_emit) >= Duration::from_millis(50))
                {
                    emit_dto = Some(rt.body.to_dto());
                }
            }
        }

        if let (Some(win), Some((x, y))) = (app.get_webview_window(DESKTOP_PET_LABEL), moved_to) {
            move_pet_window(&win, &monitors, x, y);
        }
        if let Some(dto) = emit_dto {
            emit_state(&app, &dto);
            last_emit = Instant::now();
        }

        // When chasing cursor and already resting beside a stationary cursor, pause lazily (~140ms)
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
        // Prank 0: brief cursor chase strictly <= 5.5s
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

        // Prank 1: Desktop Goose healing mini-note
        rt.trigger_mischief_stage2(t_stage2, &monitors, &[compose], Some(1));
        assert_eq!(rt.body.bubble_kind, "note");
        assert!(HEALING_MINI_NOTES.contains(&rt.body.bubble_text.as_deref().unwrap()));
        assert_eq!(rt.activity, PetActivity::Idle);

        // Prank 2: Parabolic jump onto open ZMemo compose bar
        rt.body.x = 200.0;
        rt.body.y = 1080.0 - PET_WINDOW_SIZE;
        rt.body.surface = PetSurface::Floor;
        rt.trigger_mischief_stage2(t_stage2, &monitors, &[compose], Some(2));
        assert_eq!(rt.activity, PetActivity::Airborne);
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

        // 1. Default stays on drawer when open
        let (lbl, kind, changed) =
            resolve_next_inwindow_host("drawer", &[drawer.clone(), compose.clone()], None, "init");
        assert_eq!((lbl.as_str(), kind.as_str(), changed), ("drawer", "drawer", false));

        // 2. Round-robin hop cycles cleanly across drawer -> compose -> note -> drawer
        let all = vec![drawer.clone(), compose.clone(), note.clone()];
        let (h1, k1, c1) = resolve_next_inwindow_host("drawer", &all, None, "hop");
        assert_eq!((h1.as_str(), k1.as_str(), c1), ("sticky-c1", "compose", true));
        let (h2, k2, c2) = resolve_next_inwindow_host(&h1, &all, None, "autonomy");
        assert_eq!((h2.as_str(), k2.as_str(), c2), ("sticky-n1", "note", true));
        let (h3, k3, c3) = resolve_next_inwindow_host(&h2, &all, None, "hop");
        assert_eq!((h3.as_str(), k3.as_str(), c3), ("drawer", "drawer", true));

        // 3. Drawer collapses while hosting -> immediately evacuates to compose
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

        // 4. Compose closes while hosting -> evacuates back to drawer
        let (back_lbl, back_kind, back_changed) =
            resolve_next_inwindow_host("sticky-c1", &[drawer.clone()], None, "evacuate");
        assert_eq!(
            (back_lbl.as_str(), back_kind.as_str(), back_changed),
            ("drawer", "drawer", true)
        );

        // 5. Explicit summon moves directly to requested sticky
        let (sum_lbl, sum_kind, sum_changed) =
            resolve_next_inwindow_host("drawer", &all, Some("sticky-n1"), "summon");
        assert_eq!(
            (sum_lbl.as_str(), sum_kind.as_str(), sum_changed),
            ("sticky-n1", "note", true)
        );
    }
}
