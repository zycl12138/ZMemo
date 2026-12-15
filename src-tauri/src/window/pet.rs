use std::sync::{Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use crate::db::{DesktopPetStateDto, PetSignalPayload, UpdateSettingsInput};
use crate::platform;
use crate::state::AppState;
use crate::window::drawer::{collect_monitors, DRAWER_LABEL, EVENT_SETTINGS_CHANGED};
use crate::window::pet_physics::{
    compute_release_velocity, initial_pet_position, step_air, step_ball, step_chase_cursor,
    step_climb, step_floor_walk, step_window_top_walk, try_attach_window_climb,
    validate_supporting_surface, PetBody, PetFacing, PetSurface, PET_WINDOW_SIZE,
};

pub const DESKTOP_PET_LABEL: &str = "desktop-pet";
pub const EVENT_DESKTOP_PET_STATE: &str = "zmemo://desktop-pet-state";
pub const EVENT_PET_SIGNAL: &str = "zmemo://pet-signal";

const WARM_PET_BUBBLES: &[&str] = &[
    "摸摸头，今天也很棒呀",
    "乖乖在桌面陪着你～",
    "累了就抬头休息三秒钟哦",
    "嘿咻！有我在旁边守着",
    "慢慢来，每一件小事都算数",
    "给你加满元气 ✨",
];

#[derive(Debug, Clone, Copy, PartialEq)]
enum PetActivity {
    Idle,
    Airborne,
    Strolling { until: Instant },
    Climbing,
    Chasing,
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
    rng_state: u64,
    line_index: usize,
    click_cycle: usize,
}

impl PetRuntime {
    fn new() -> Self {
        let now = Instant::now();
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
            rng_state: 0x9E37_79B9_7F4A_7C15,
            line_index: 0,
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
        let idx = self.line_index % WARM_PET_BUBBLES.len();
        self.line_index = self.line_index.wrapping_add(1);
        WARM_PET_BUBBLES[idx].to_string()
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

fn collect_desktop_monitors(app: &AppHandle) -> Vec<crate::window::geometry::MonitorRect> {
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

fn move_pet_window(win: &WebviewWindow, x: f64, y: f64) {
    #[cfg(target_os = "macos")]
    {
        let _ = platform::set_window_frame_logical(win, x, y, PET_WINDOW_SIZE, PET_WINDOW_SIZE, None);
    }
    #[cfg(not(target_os = "macos"))]
    {
        let scale = win.scale_factor().unwrap_or(1.0).max(0.5);
        let size = PET_WINDOW_SIZE * scale;
        let _ = platform::set_window_frame_desktop(win, x, y, size, size, None);
    }
}

fn emit_state(app: &AppHandle, dto: &DesktopPetStateDto) {
    let _ = app.emit(EVENT_DESKTOP_PET_STATE, dto);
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

    let (generation, dto, need_spawn_thread) = {
        let mut rt = match engine().inner.lock() {
            Ok(g) => g,
            Err(_) => return,
        };
        let was_active = rt.active;
        if !was_active {
            rt.generation = rt.generation.wrapping_add(1);
            rt.active = true;
            rt.dragging = false;
            rt.activity = PetActivity::Idle;
            rt.body = PetBody {
                x: init_x,
                y: init_y,
                facing: PetFacing::Left,
                surface: PetSurface::Floor,
                pose: "sit".to_string(),
                anim: "hop".to_string(),
                ..Default::default()
            };
            let delay = rt.next_autonomy_delay();
            rt.next_autonomy_at = Instant::now() + delay;
            rt.pose_reset_at = Some(Instant::now() + Duration::from_millis(900));
            rt.bubble_clear_at = None;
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
                move_pet_window(&win, dto.x, dto.y);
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
        rt.dragging = true;
        rt.drag_anchor = (
            anchor_x.clamp(0.0, PET_WINDOW_SIZE),
            anchor_y.clamp(0.0, PET_WINDOW_SIZE),
        );
        rt.drag_samples.clear();
        let (init_x, init_y) = (rt.body.x, rt.body.y);
        rt.drag_samples.push((init_x, init_y, Instant::now()));
        rt.last_drag_emit = Some(Instant::now());
        rt.activity = PetActivity::Idle;
        rt.body.chasing_cursor = false;
        rt.body.ball_active = false;
        rt.body.sleeping = false;
        rt.body.surface = PetSurface::Drag;
        rt.body.anchored_window = None;
        rt.body.vx = 0.0;
        rt.body.vy = 0.0;
        rt.body.pose = "dangle".to_string();
        rt.body.anim = "dangle".to_string();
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
    let anchor_scale = 1.0;
    #[cfg(not(target_os = "macos"))]
    let anchor_scale = win.scale_factor().unwrap_or(1.0).max(0.5);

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

    move_pet_window(&win, new_x, new_y);
    if let Some(dto) = maybe_emit {
        emit_state(app, &dto);
    }
    Ok(())
}

pub fn pet_drag_end(app: &AppHandle) -> Result<DesktopPetStateDto, String> {
    let monitors = collect_desktop_monitors(app);
    let external_windows = platform::list_visible_external_windows();

    let (dto, snap_pos) = {
        let mut rt = engine()
            .inner
            .lock()
            .map_err(|e| format!("pet engine lock poisoned: {e}"))?;
        rt.dragging = false;
        let (vx, vy) = compute_release_velocity(&rt.drag_samples);
        rt.drag_samples.clear();

        // If gently dropped right against a climbable third-party window vertical edge, latch & climb!
        let gentle_release = vx.abs() < 220.0 && vy.abs() < 260.0;
        let attached_climb = gentle_release
            && try_attach_window_climb(&mut rt.body, &monitors, &external_windows, 32.0, true);

        if attached_climb {
            rt.activity = PetActivity::Climbing;
            let pos = (rt.body.x, rt.body.y);
            (rt.body.to_dto(), Some(pos))
        } else {
            rt.body.vx = vx;
            rt.body.vy = vy;
            rt.body.surface = PetSurface::Air;
            rt.body.anchored_window = None;
            rt.body.pose = "fall".to_string();
            rt.body.anim = "fall".to_string();
            rt.activity = PetActivity::Airborne;
            (rt.body.to_dto(), None)
        }
    };

    if let (Some(win), Some((x, y))) = (app.get_webview_window(DESKTOP_PET_LABEL), snap_pos) {
        move_pet_window(&win, x, y);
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
        rt.body.chasing_cursor = enabled;
        rt.body.sleeping = false;
        if enabled {
            rt.dragging = false;
            rt.body.ball_active = false;
            rt.activity = PetActivity::Chasing;
            rt.body.bubble_text = Some("来抓鼠标啦！".to_string());
            rt.bubble_clear_at = Some(Instant::now() + Duration::from_secs(2));
        } else if rt.body.surface == PetSurface::Air {
            rt.body.vx = 0.0;
            rt.body.vy = 20.0;
            rt.activity = PetActivity::Airborne;
        } else {
            rt.activity = PetActivity::Idle;
            rt.body.pose = "sit".to_string();
            rt.body.anim = "none".to_string();
            let delay = rt.next_autonomy_delay();
            rt.next_autonomy_at = Instant::now() + delay;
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
    let external_windows = if normalized == "climb-nearest" {
        platform::list_visible_external_windows()
    } else {
        Vec::new()
    };

    let (dto, move_to) = {
        let mut rt = engine()
            .inner
            .lock()
            .map_err(|e| format!("pet engine lock poisoned: {e}"))?;
        let now = Instant::now();
        rt.body.sleeping = false;
        let mut move_to = None;

        match normalized.as_str() {
            "petted" => {
                rt.body.pose = "petted".to_string();
                rt.body.anim = "pat".to_string();
                let line = rt.next_warm_bubble();
                rt.body.bubble_text = Some(line);
                rt.bubble_clear_at = Some(now + Duration::from_millis(3200));
                rt.pose_reset_at = Some(now + Duration::from_millis(2400));
                let delay = rt.next_autonomy_delay();
                rt.next_autonomy_at = now + delay;
            }
            "click" => {
                let anims = ["hop", "wag", "roll"];
                let anim = anims[rt.click_cycle % anims.len()];
                rt.click_cycle = rt.click_cycle.wrapping_add(1);
                rt.body.pose = "happy".to_string();
                rt.body.anim = anim.to_string();
                let line = rt.next_warm_bubble();
                rt.body.bubble_text = Some(line);
                rt.bubble_clear_at = Some(now + Duration::from_millis(2800));
                rt.pose_reset_at = Some(now + Duration::from_millis(1600));
                let delay = rt.next_autonomy_delay();
                rt.next_autonomy_at = now + delay;
            }
            "ball" => {
                rt.body.chasing_cursor = false;
                rt.body.ball_active = true;
                rt.body.ball_x = 78.0;
                rt.body.ball_y = 66.0;
                let dir = if rt.next_rand() % 2 == 0 { 1.0 } else { -1.0 };
                rt.body.ball_vx = dir * (135.0 + (rt.next_rand() % 65) as f64);
                rt.body.ball_vy = -280.0;
                rt.body.pose = "happy".to_string();
                rt.body.anim = "hop".to_string();
                rt.body.bubble_text = Some("接球！".to_string());
                rt.bubble_clear_at = Some(now + Duration::from_millis(2200));
                rt.activity = PetActivity::PlayingBall {
                    until: now + Duration::from_millis(3600),
                };
            }
            "wander" => {
                rt.body.chasing_cursor = false;
                rt.body.ball_active = false;
                if rt.next_rand() % 2 == 0 {
                    rt.body.facing = rt.body.facing.flipped();
                }
                if rt.body.surface == PetSurface::Air {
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
                rt.activity = PetActivity::Idle;
                rt.body.pose = "sit".to_string();
                rt.body.anim = "none".to_string();
                rt.pose_reset_at = None;
                let delay = rt.next_autonomy_delay();
                rt.next_autonomy_at = now + delay;
            }
            "climb-nearest" => {
                rt.body.chasing_cursor = false;
                rt.body.ball_active = false;
                if try_attach_window_climb(&mut rt.body, &monitors, &external_windows, 4000.0, false)
                {
                    rt.activity = PetActivity::Climbing;
                    rt.body.bubble_text = Some("爬窗去啦！".to_string());
                    rt.bubble_clear_at = Some(now + Duration::from_millis(1800));
                    move_to = Some((rt.body.x, rt.body.y));
                } else {
                    rt.body.pose = "happy".to_string();
                    rt.body.anim = "hop".to_string();
                    rt.body.bubble_text = Some("附近没有可爬的窗口哦".to_string());
                    rt.bubble_clear_at = Some(now + Duration::from_millis(2400));
                    rt.pose_reset_at = Some(now + Duration::from_millis(1400));
                }
            }
            other => {
                return Err(format!("unsupported desktop pet action '{other}'"));
            }
        }

        (rt.body.to_dto(), move_to)
    };

    if let (Some(win), Some((x, y))) = (app.get_webview_window(DESKTOP_PET_LABEL), move_to) {
        move_pet_window(&win, x, y);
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

    let maybe_dto = {
        let mut rt = engine()
            .inner
            .lock()
            .map_err(|e| format!("pet engine lock poisoned: {e}"))?;
        if !rt.active || rt.dragging {
            None
        } else {
            let now = Instant::now();
            rt.body.sleeping = false;
            match trimmed.as_str() {
                "note-added" => {
                    rt.body.pose = "happy".to_string();
                    rt.body.anim = "perk".to_string();
                    rt.body.bubble_text = Some("记好啦！".to_string());
                    rt.bubble_clear_at = Some(now + Duration::from_millis(2200));
                    rt.pose_reset_at = Some(now + Duration::from_millis(1800));
                }
                "typing" => {
                    if rt.activity == PetActivity::Idle {
                        rt.body.pose = "stand".to_string();
                        rt.body.anim = "type".to_string();
                        rt.pose_reset_at = Some(now + Duration::from_millis(900));
                    }
                }
                "note-completed" => {
                    rt.body.pose = "happy".to_string();
                    rt.body.anim = "hop".to_string();
                    rt.body.bubble_text = Some("划掉一条，超棒！".to_string());
                    rt.bubble_clear_at = Some(now + Duration::from_millis(2500));
                    rt.pose_reset_at = Some(now + Duration::from_millis(1800));
                }
                "all-done" | "celebrate" => {
                    rt.body.pose = "happy".to_string();
                    rt.body.anim = "celebrate".to_string();
                    rt.body.bubble_text = Some("全部搞定！今天闪闪发光 ✨".to_string());
                    rt.bubble_clear_at = Some(now + Duration::from_millis(3600));
                    rt.pose_reset_at = Some(now + Duration::from_millis(2600));
                }
                "overdue" => {
                    rt.body.pose = "worried".to_string();
                    rt.body.anim = "worried-shake".to_string();
                    let text = match count {
                        Some(n) if n > 0 => format!("有 {n} 条待办过期啦"),
                        _ => "有事过期啦".to_string(),
                    };
                    rt.body.bubble_text = Some(text);
                    rt.bubble_clear_at = Some(now + Duration::from_millis(3400));
                    rt.pose_reset_at = Some(now + Duration::from_millis(2600));
                }
                _ => {}
            }
            Some(rt.body.to_dto())
        }
    };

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
        let (activity, dragging, surface, wait_duration) = {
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
                    expired_emit = true;
                }
            }
            if let Some(t) = rt.pose_reset_at {
                if now >= t {
                    rt.pose_reset_at = None;
                    if rt.activity == PetActivity::Idle && !rt.dragging {
                        rt.body.pose = "sit".to_string();
                        rt.body.anim = "none".to_string();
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

            let wait = match rt.activity {
                PetActivity::Airborne | PetActivity::PlayingBall { .. } => {
                    Some(Duration::from_millis(16))
                }
                PetActivity::Strolling { .. } | PetActivity::Climbing => {
                    Some(Duration::from_millis(33))
                }
                PetActivity::Chasing => Some(Duration::from_millis(24)),
                PetActivity::Idle => {
                    // Compute earliest future event: bubble clear, pose reset, window check (if perched), or autonomy wake.
                    let mut next_wake = rt.next_autonomy_at;
                    if let Some(t) = rt.bubble_clear_at {
                        next_wake = next_wake.min(t);
                    }
                    if let Some(t) = rt.pose_reset_at {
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

            (rt.activity, rt.dragging, rt.body.surface, wait)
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
        let need_external_windows = matches!(
            activity,
            PetActivity::Airborne | PetActivity::Climbing | PetActivity::Idle
        ) || surface == PetSurface::WindowTop;
        let external_windows = if need_external_windows {
            platform::list_visible_external_windows()
        } else {
            Vec::new()
        };
        let cursor = if activity == PetActivity::Chasing {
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

            match rt.activity {
                PetActivity::Airborne => {
                    let landed = step_air(&mut rt.body, dt, &monitors, &external_windows);
                    moved_to = Some((rt.body.x, rt.body.y));
                    if landed {
                        rt.activity = PetActivity::Idle;
                        let delay = rt.next_autonomy_delay();
                        rt.next_autonomy_at = now + delay;
                        rt.next_window_check_at = now + Duration::from_millis(1500);
                        rt.pose_reset_at = Some(now + Duration::from_millis(650));
                        emit_dto = Some(rt.body.to_dto());
                    }
                }
                PetActivity::Strolling { until } => {
                    let hit = match rt.body.surface {
                        PetSurface::WindowTop => {
                            step_window_top_walk(&mut rt.body, dt, &monitors, &external_windows)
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
                        // Occasionally latch onto a climbable window when bumping near one
                        let roll = rt.next_rand() % 4;
                        if roll == 0
                            && try_attach_window_climb(
                                &mut rt.body,
                                &monitors,
                                &external_windows,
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
                    let done = step_climb(&mut rt.body, dt, &monitors, &external_windows);
                    moved_to = Some((rt.body.x, rt.body.y));
                    if done {
                        if rt.body.surface == PetSurface::Air {
                            rt.activity = PetActivity::Airborne;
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
                PetActivity::PlayingBall { until } => {
                    let still_bouncing = step_ball(&mut rt.body, dt);
                    if !still_bouncing || now >= until {
                        rt.body.ball_active = false;
                        rt.activity = PetActivity::Idle;
                        rt.body.pose = "sit".to_string();
                        rt.body.anim = "none".to_string();
                        let delay = rt.next_autonomy_delay();
                        rt.next_autonomy_at = now + delay;
                    }
                    emit_dto = Some(rt.body.to_dto());
                }
                PetActivity::Idle => {
                    // 1. Check perched window stability every ~1.5s
                    if rt.body.surface == PetSurface::WindowTop && now >= rt.next_window_check_at {
                        rt.next_window_check_at = now + Duration::from_millis(1500);
                        if validate_supporting_surface(&mut rt.body, &monitors, &external_windows) {
                            rt.activity = PetActivity::Airborne;
                            emit_dto = Some(rt.body.to_dto());
                        } else if (rt.body.y - prev_y).abs() > 0.5 {
                            moved_to = Some((rt.body.x, rt.body.y));
                        }
                    }

                    // 2. Low-frequency autonomy wake (every 18..35s)
                    if rt.activity == PetActivity::Idle && now >= rt.next_autonomy_at {
                        let choice = rt.next_rand() % 10;
                        if choice < 2
                            && rt.body.surface == PetSurface::Floor
                            && try_attach_window_climb(
                                &mut rt.body,
                                &monitors,
                                &external_windows,
                                280.0,
                                false,
                            )
                        {
                            rt.activity = PetActivity::Climbing;
                            moved_to = Some((rt.body.x, rt.body.y));
                            emit_dto = Some(rt.body.to_dto());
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
                    || rt.body.facing != prev_facing;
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
            move_pet_window(&win, x, y);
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
