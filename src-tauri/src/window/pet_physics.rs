use std::time::{Duration, Instant};

use crate::db::DesktopPetStateDto;
use crate::platform::ExternalWindowRect;
use crate::window::geometry::{find_preferred_monitor, is_outer_edge, DockSide, MonitorRect};

pub const PET_WINDOW_SIZE: f64 = 156.0;
pub const PET_GRAVITY: f64 = 1650.0;
pub const PET_WALK_SPEED: f64 = 84.0;
pub const PET_CLIMB_SPEED: f64 = 78.0;
pub const PET_CHASE_SPEED: f64 = 240.0;
pub const PET_CHASE_STOP_DIST: f64 = 48.0;
pub const PET_MAX_THROW_VX: f64 = 1400.0;
pub const PET_MAX_THROW_UP_VY: f64 = 1200.0;
pub const PET_MAX_THROW_DOWN_VY: f64 = 1400.0;
/// Minimum headroom above a third-party window top relative to monitor work_y so the perched pet stays visible.
pub const WINDOW_TOP_CLEARANCE: f64 = 44.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PetFacing {
    Left,
    Right,
}

impl PetFacing {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
        }
    }

    pub fn flipped(self) -> Self {
        match self {
            Self::Left => Self::Right,
            Self::Right => Self::Left,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PetSurface {
    Floor,
    WindowTop,
    ClimbLeft,
    ClimbRight,
    Air,
    Drag,
}

impl PetSurface {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Floor => "floor",
            Self::WindowTop => "window-top",
            Self::ClimbLeft => "climb-left",
            Self::ClimbRight => "climb-right",
            Self::Air => "air",
            Self::Drag => "drag",
        }
    }
}

/// Active fullscreen screen-edge climb anchor (works even when zero floating windows exist).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScreenEdgeClimb {
    pub monitor_index: usize,
    pub side: DockSide,
    pub target_y: f64,
}

#[derive(Debug, Clone)]
pub struct PetBody {
    pub x: f64,
    pub y: f64,
    pub vx: f64,
    pub vy: f64,
    pub facing: PetFacing,
    pub surface: PetSurface,
    pub pose: String,
    pub anim: String,
    pub chasing_cursor: bool,
    pub sleeping: bool,
    pub bubble_text: Option<String>,
    pub ball_active: bool,
    pub ball_x: f64,
    pub ball_y: f64,
    pub ball_vx: f64,
    pub ball_vy: f64,
    pub mood: String,
    pub affection: i64,
    pub bubble_kind: String,
    pub anchored_window: Option<ExternalWindowRect>,
    pub screen_edge_climb: Option<ScreenEdgeClimb>,
}

impl Default for PetBody {
    fn default() -> Self {
        Self {
            x: 200.0,
            y: 200.0,
            vx: 0.0,
            vy: 0.0,
            facing: PetFacing::Left,
            surface: PetSurface::Floor,
            pose: "sit".to_string(),
            anim: "none".to_string(),
            chasing_cursor: false,
            sleeping: false,
            bubble_text: None,
            ball_active: false,
            ball_x: 78.0,
            ball_y: 120.0,
            ball_vx: 0.0,
            ball_vy: 0.0,
            mood: "cozy".to_string(),
            affection: 20,
            bubble_kind: "chat".to_string(),
            anchored_window: None,
            screen_edge_climb: None,
        }
    }
}

impl PetBody {
    pub fn anchored_zmemo_type(&self) -> Option<&'static str> {
        self.anchored_window.and_then(|w| w.zmemo_type)
    }

    pub fn to_dto(&self) -> DesktopPetStateDto {
        DesktopPetStateDto {
            x: self.x,
            y: self.y,
            facing: self.facing.as_str().to_string(),
            surface: self.surface.as_str().to_string(),
            pose: self.pose.clone(),
            anim: self.anim.clone(),
            chasing_cursor: self.chasing_cursor,
            sleeping: self.sleeping,
            bubble_text: self.bubble_text.clone(),
            ball_active: self.ball_active,
            ball_x: self.ball_x,
            ball_y: self.ball_y,
            mood: self.mood.clone(),
            affection: self.affection.clamp(0, 100),
            bubble_kind: self.bubble_kind.clone(),
            anchored_zmemo_type: self.anchored_zmemo_type().map(str::to_string),
        }
    }

    pub fn center_x(&self) -> f64 {
        self.x + PET_WINDOW_SIZE * 0.5
    }

    pub fn feet_y(&self) -> f64 {
        self.y + PET_WINDOW_SIZE
    }
}

/// Effective coordinate scale factor at `(cx, cy)` (`1.0` on macOS unified logical space;
/// `1.25`/`1.5`/`2.0` on Windows HiDPI physical coordinate space).
pub fn monitor_scale_at(monitors: &[MonitorRect], cx: f64, cy: f64) -> f64 {
    let Some(idx) = find_nearest_monitor_index(monitors, cx, cy) else {
        return 1.0;
    };
    let s = monitors[idx].scale_factor;
    if s > 0.1 {
        s
    } else {
        1.0
    }
}

/// Pet window square dimension in monitor coordinate units (`156.0` on macOS / 100% Win,
/// `234.0` on 150% Win, `312.0` on 200% Win).
pub fn pet_window_size_at(monitors: &[MonitorRect], cx: f64, cy: f64) -> f64 {
    PET_WINDOW_SIZE * monitor_scale_at(monitors, cx, cy)
}

fn body_scale(body: &PetBody, monitors: &[MonitorRect]) -> f64 {
    monitor_scale_at(
        monitors,
        body.x + PET_WINDOW_SIZE * 0.5,
        body.y + PET_WINDOW_SIZE * 0.5,
    )
}

/// Choose a clean initial floor spawn point on the cursor's (or primary) monitor.
pub fn initial_pet_position(monitors: &[MonitorRect], cursor: Option<(f64, f64)>) -> (f64, f64) {
    let Some(idx) = find_preferred_monitor(monitors, cursor) else {
        return (200.0, 200.0);
    };
    let mon = &monitors[idx];
    let scale = if mon.scale_factor > 0.1 {
        mon.scale_factor
    } else {
        1.0
    };
    let pet_size = PET_WINDOW_SIZE * scale;
    let margin = 96.0 * scale;
    let max_x = (mon.work_x + mon.work_width - pet_size).max(mon.work_x);
    let x = (mon.work_x + mon.work_width - pet_size - margin).clamp(mon.work_x, max_x);
    let y = (mon.work_y + mon.work_height - pet_size).max(mon.work_y);
    (x, y)
}

/// Find the monitor covering horizontal coordinate `cx` (preferring one matching `ref_y`).
pub fn find_monitor_for_x(monitors: &[MonitorRect], cx: f64, ref_y: f64) -> Option<usize> {
    if monitors.is_empty() {
        return None;
    }

    // Exact 2D containment first
    if let Some(idx) = monitors
        .iter()
        .position(|m| cx >= m.x && cx <= m.right() && ref_y >= m.y && ref_y <= m.bottom())
    {
        return Some(idx);
    }

    // Horizontal span match with closest vertical center (for crossing seams of uneven monitor heights)
    let mut best: Option<(usize, f64)> = None;
    for (i, m) in monitors.iter().enumerate() {
        if cx >= m.x && cx <= m.right() {
            let dy = (ref_y - m.center_y()).abs();
            if best.map(|(_, d)| dy < d).unwrap_or(true) {
                best = Some((i, dy));
            }
        }
    }
    best.map(|(i, _)| i)
}

fn find_nearest_monitor_index(monitors: &[MonitorRect], cx: f64, cy: f64) -> Option<usize> {
    if monitors.is_empty() {
        return None;
    }
    if let Some(idx) = find_monitor_for_x(monitors, cx, cy) {
        return Some(idx);
    }
    let mut best_idx = 0;
    let mut best_dist = f64::INFINITY;
    for (i, m) in monitors.iter().enumerate() {
        let dx = cx - m.center_x();
        let dy = cy - m.center_y();
        let dist = dx * dx + dy * dy;
        if dist < best_dist {
            best_dist = dist;
            best_idx = i;
        }
    }
    Some(best_idx)
}

fn desktop_horizontal_bounds(monitors: &[MonitorRect], ref_y: f64) -> (f64, f64) {
    let mut min_x = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    for m in monitors {
        if ref_y >= m.y - 120.0 && ref_y <= m.bottom() + 120.0 {
            min_x = min_x.min(m.work_x);
            max_x = max_x.max(m.work_x + m.work_width);
        }
    }
    if !min_x.is_finite() || !max_x.is_finite() {
        for m in monitors {
            min_x = min_x.min(m.work_x);
            max_x = max_x.max(m.work_x + m.work_width);
        }
    }
    if !min_x.is_finite() || !max_x.is_finite() {
        (0.0, 1920.0)
    } else {
        (min_x, max_x)
    }
}

/// Returns `true` if `win` has valid dimensions and its top edge leaves enough room below the
/// monitor's top work area for a perched pet to stay visible.
/// ZMemo's own windows (including compact frameless compose pills) use tailored lower minimums.
pub fn is_window_perchable(monitors: &[MonitorRect], win: &ExternalWindowRect) -> bool {
    let cx = win.x + win.width * 0.5;
    let mon_idx = find_nearest_monitor_index(monitors, cx, win.y + 10.0);
    let scale = mon_idx
        .map(|i| {
            let s = monitors[i].scale_factor;
            if s > 0.1 { s } else { 1.0 }
        })
        .unwrap_or(1.0);
    let is_zmemo = win.zmemo_type.is_some();
    let (min_w, min_h, top_clearance, bottom_margin) = if is_zmemo {
        (140.0 * scale, 24.0 * scale, 28.0 * scale, 20.0 * scale)
    } else {
        (
            180.0 * scale,
            100.0 * scale,
            WINDOW_TOP_CLEARANCE * scale,
            32.0 * scale,
        )
    };
    if win.width < min_w || win.height < min_h {
        return false;
    }
    let Some(idx) = mon_idx else {
        return true;
    };
    let mon = &monitors[idx];
    win.y >= mon.work_y + top_clearance && win.y <= mon.work_y + mon.work_height - bottom_margin
}

/// Returns `true` if a higher Z-order window in `external_windows[..index]` covers `(cx, top_y)`.
pub fn is_window_top_occluded(
    external_windows: &[ExternalWindowRect],
    index: usize,
    cx: f64,
    top_y: f64,
) -> bool {
    for front in &external_windows[..index] {
        if cx >= front.x
            && cx <= front.right()
            && top_y >= front.y - 4.0
            && top_y <= front.bottom()
        {
            return true;
        }
    }
    false
}

/// Compute release velocity `(vx, vy)` from recent drag position samples (~90ms window).
pub fn compute_release_velocity(samples: &[(f64, f64, Instant)]) -> (f64, f64) {
    if samples.len() < 2 {
        return (0.0, 0.0);
    }
    let Some(&(last_x, last_y, last_t)) = samples.last() else {
        return (0.0, 0.0);
    };

    let cutoff = last_t
        .checked_sub(Duration::from_millis(90))
        .unwrap_or(last_t);
    let mut base = samples[0];
    for &sample in samples {
        if sample.2 >= cutoff {
            base = sample;
            break;
        }
    }

    let dt = last_t.duration_since(base.2).as_secs_f64();
    if dt < 0.008 {
        return (0.0, 0.0);
    }

    let vx = ((last_x - base.0) / dt).clamp(-PET_MAX_THROW_VX, PET_MAX_THROW_VX);
    let vy = ((last_y - base.1) / dt).clamp(-PET_MAX_THROW_UP_VY, PET_MAX_THROW_DOWN_VY);
    (vx, vy)
}

/// Advance one airborne gravity/bounce/landing physics step.
/// Returns `true` once the pet has landed on a window top edge or monitor floor.
pub fn step_air(
    body: &mut PetBody,
    dt: f64,
    monitors: &[MonitorRect],
    external_windows: &[ExternalWindowRect],
) -> bool {
    let dt = dt.clamp(0.001, 0.05);
    let scale = body_scale(body, monitors);
    let pet_size = PET_WINDOW_SIZE * scale;
    let prev_feet = body.y + pet_size;

    body.vy = (body.vy + (PET_GRAVITY * scale) * dt).min(1800.0 * scale);
    body.vx *= 0.992_f64.powf(dt * 60.0);

    let mut next_x = body.x + body.vx * dt;
    let mut next_y = body.y + body.vy * dt;

    if body.vx > 25.0 * scale {
        body.facing = PetFacing::Right;
    } else if body.vx < -25.0 * scale {
        body.facing = PetFacing::Left;
    }

    // Bounce off extreme outer desktop horizontal walls
    let (min_x, max_x) = desktop_horizontal_bounds(monitors, next_y + pet_size * 0.5);
    if next_x < min_x {
        next_x = min_x;
        body.vx = body.vx.abs() * 0.55;
        body.facing = PetFacing::Right;
    } else if next_x + pet_size > max_x {
        next_x = (max_x - pet_size).max(min_x);
        body.vx = -body.vx.abs() * 0.55;
        body.facing = PetFacing::Left;
    }

    let cx = next_x + pet_size * 0.5;
    let next_feet = next_y + pet_size;

    // Prevent bouncing above top of visible work area while still letting feet clear high perches
    if let Some(mon_idx) = find_nearest_monitor_index(monitors, cx, next_y + pet_size * 0.5) {
        let mon = &monitors[mon_idx];
        let mon_scale = if mon.scale_factor > 0.1 {
            mon.scale_factor
        } else {
            1.0
        };
        let mon_pet_size = PET_WINDOW_SIZE * mon_scale;
        let min_y = mon.work_y - (mon_pet_size - 28.0 * mon_scale);
        if next_y < min_y {
            next_y = min_y;
            if body.vy < 0.0 {
                body.vy = body.vy.abs() * 0.25;
            }
        }
    }

    // Check landing on visible window top edge when descending (ZMemo windows are prepended first)
    if body.vy >= 0.0 {
        for (idx, win) in external_windows.iter().enumerate() {
            if !is_window_perchable(monitors, win) {
                continue;
            }
            let win_scale = monitor_scale_at(monitors, cx, win.y);
            let win_pet_size = PET_WINDOW_SIZE * win_scale;
            let edge_margin = 24.0 * win_scale;
            if cx < win.x + edge_margin || cx > win.right() - edge_margin {
                continue;
            }
            if prev_feet <= win.y + 18.0 * win_scale && next_feet >= win.y {
                if is_window_top_occluded(external_windows, idx, cx, win.y) {
                    continue;
                }
                body.x = next_x;
                body.y = win.y - win_pet_size;
                body.vx = 0.0;
                body.vy = 0.0;
                body.surface = PetSurface::WindowTop;
                body.anchored_window = Some(*win);
                body.screen_edge_climb = None;
                body.pose = "sit".to_string();
                body.anim = "land".to_string();
                return true;
            }
        }
    }

    // Check landing on monitor work-area floor
    if body.vy >= 0.0 {
        if let Some(mon_idx) = find_nearest_monitor_index(monitors, cx, next_feet) {
            let mon = &monitors[mon_idx];
            let mon_scale = if mon.scale_factor > 0.1 {
                mon.scale_factor
            } else {
                1.0
            };
            let mon_pet_size = PET_WINDOW_SIZE * mon_scale;
            let floor_y = mon.work_y + mon.work_height;
            if next_y + mon_pet_size >= floor_y {
                let max_win_x = (mon.work_x + mon.work_width - mon_pet_size).max(mon.work_x);
                body.x = next_x.clamp(mon.work_x, max_win_x);
                body.y = floor_y - mon_pet_size;
                body.vx = 0.0;
                body.vy = 0.0;
                body.surface = PetSurface::Floor;
                body.anchored_window = None;
                body.screen_edge_climb = None;
                body.pose = "sit".to_string();
                body.anim = "land".to_string();
                return true;
            }
        }
    }

    body.x = next_x;
    body.y = next_y;
    body.surface = PetSurface::Air;
    body.anchored_window = None;
    body.screen_edge_climb = None;
    body.pose = "fall".to_string();
    body.anim = "fall".to_string();
    false
}

/// Compute ballistic launch velocity `(vx, vy)` so the pet arcs smoothly in a real parabola under
/// `step_air` gravity & horizontal air drag and lands squarely on `target`'s top edge.
pub fn compute_jump_to_perch(
    body: &PetBody,
    target: &ExternalWindowRect,
    monitors: &[MonitorRect],
) -> Option<(f64, f64)> {
    if !is_window_perchable(monitors, target) {
        return None;
    }

    let start_scale = body_scale(body, monitors);
    let start_pet_size = PET_WINDOW_SIZE * start_scale;
    let start_cx = body.x + start_pet_size * 0.5;
    let start_feet = body.y + start_pet_size;
    let target_cx = target.x + target.width * 0.5;
    let target_feet = target.y;
    let target_scale = monitor_scale_at(monitors, target_cx, target_feet);
    let dx = target_cx - start_cx;

    let min_apex_feet = find_nearest_monitor_index(monitors, target_cx, target_feet)
        .map(|i| monitors[i].work_y + 30.0 * target_scale)
        .unwrap_or(30.0 * target_scale);

    let g = PET_GRAVITY * start_scale;
    let highest_feet = start_feet.min(target_feet);
    let mut rise = (86.0 * start_scale + dx.abs() * 0.12)
        .clamp(76.0 * start_scale, 220.0 * start_scale);
    // Air drag decay constant per second matching `0.992_f64.powf(dt * 60.0)` in `step_air`.
    let drag_k = -60.0 * 0.992_f64.ln();
    // Programmatic jumps can span the full vertical height of a 1440p/4K display.
    let max_jump_up_vy = 2800.0_f64 * start_scale;
    let max_jump_vx = 2200.0_f64 * start_scale;
    let max_h_up = (max_jump_up_vy * max_jump_up_vy) / (2.0 * g);

    let solve = |arc_rise: f64| -> (f64, f64) {
        let desired_apex = (highest_feet - arc_rise).max(min_apex_feet);
        let apex_feet = desired_apex.min(target_feet - 20.0 * target_scale);
        // Add small discrete semi-implicit Euler margin (+18pt) so apex clears `target_feet` cleanly.
        let h_up = (start_feet - apex_feet + 18.0 * start_scale).clamp(24.0 * start_scale, max_h_up);
        let h_down = (target_feet - apex_feet).max(18.0 * start_scale);
        let vy = -(2.0 * g * h_up).sqrt();
        let t_up = -vy / g;
        let t_down = (2.0 * h_down / g).sqrt();
        let total_t = (t_up + t_down).max(0.18);
        let drag_factor = (1.0 - (-drag_k * total_t).exp()) / drag_k;
        let vx = if drag_factor > 1e-4 {
            dx / drag_factor
        } else {
            dx / total_t
        };
        (vx, vy)
    };

    let (mut vx, mut vy) = solve(rise);
    if vx.abs() > max_jump_vx * 0.92 {
        rise = (rise + 140.0 * start_scale).min(360.0 * start_scale);
        (vx, vy) = solve(rise);
    }

    Some((
        vx.clamp(-max_jump_vx, max_jump_vx),
        vy.clamp(-max_jump_up_vy, -180.0 * start_scale),
    ))
}

/// Verify that a perched or climbing pet's underlying window or screen outer edge still exists.
/// Smoothly tracks ZMemo window movement (including compose focus/unfocus perch top shifts).
/// Returns `true` if the support vanished and the pet transitioned to `Air`.
pub fn validate_supporting_surface(
    body: &mut PetBody,
    monitors: &[MonitorRect],
    external_windows: &[ExternalWindowRect],
) -> bool {
    let scale = body_scale(body, monitors);
    let pet_size = PET_WINDOW_SIZE * scale;

    match body.surface {
        PetSurface::WindowTop => {
            // 1. Track anchored ZMemo window smoothly by stable `window_key`
            if let Some(prev) = body.anchored_window {
                if prev.window_key != 0 {
                    if let Some((idx, win)) = external_windows
                        .iter()
                        .enumerate()
                        .find(|(_, w)| w.window_key == prev.window_key)
                    {
                        if is_window_perchable(monitors, win) {
                            let win_scale =
                                monitor_scale_at(monitors, win.x + win.width * 0.5, win.y);
                            let win_pet_size = PET_WINDOW_SIZE * win_scale;
                            let dx = win.x - prev.x;
                            let min_x = win.x + 20.0 * win_scale - win_pet_size * 0.5;
                            let max_x =
                                (win.right() - 20.0 * win_scale - win_pet_size * 0.5).max(min_x);
                            let next_x = (body.x + dx).clamp(min_x, max_x);
                            let next_cx = next_x + win_pet_size * 0.5;
                            if !is_window_top_occluded(external_windows, idx, next_cx, win.y) {
                                body.x = next_x;
                                body.y = win.y - win_pet_size;
                                body.anchored_window = Some(*win);
                                return false;
                            }
                        }
                    }
                }
            }

            // 2. Match any visible perchable window directly beneath feet
            let cx = body.x + pet_size * 0.5;
            let feet_y = body.y + pet_size;
            for (idx, win) in external_windows.iter().enumerate() {
                if !is_window_perchable(monitors, win) {
                    continue;
                }
                let win_scale = monitor_scale_at(monitors, cx, win.y);
                let win_pet_size = PET_WINDOW_SIZE * win_scale;
                if (win.y - feet_y).abs() <= 20.0 * win_scale
                    && cx >= win.x + 16.0 * win_scale
                    && cx <= win.right() - 16.0 * win_scale
                    && !is_window_top_occluded(external_windows, idx, cx, win.y)
                {
                    body.anchored_window = Some(*win);
                    body.y = win.y - win_pet_size;
                    return false;
                }
            }
            body.surface = PetSurface::Air;
            body.anchored_window = None;
            body.screen_edge_climb = None;
            body.vy = 40.0 * scale;
            body.pose = "fall".to_string();
            body.anim = "fall".to_string();
            true
        }
        PetSurface::ClimbLeft => {
            if let Some(edge) = body.screen_edge_climb {
                if edge.side == DockSide::Left
                    && is_outer_edge(monitors, edge.monitor_index, DockSide::Left)
                {
                    if let Some(mon) = monitors.get(edge.monitor_index) {
                        body.x = mon.work_x;
                        return false;
                    }
                }
                body.surface = PetSurface::Air;
                body.screen_edge_climb = None;
                body.anchored_window = None;
                body.vy = 40.0 * scale;
                body.pose = "fall".to_string();
                body.anim = "fall".to_string();
                return true;
            }

            let cling_offset = 108.0 * scale;
            let cling_x = body.x + cling_offset;
            let feet_y = body.y + pet_size;
            for win in external_windows {
                if is_window_perchable(monitors, win)
                    && (win.x - cling_x).abs() <= 24.0 * scale
                    && feet_y >= win.y - 12.0 * scale
                    && body.y <= win.bottom() + 24.0 * scale
                {
                    body.anchored_window = Some(*win);
                    body.x = win.x - cling_offset;
                    return false;
                }
            }
            body.surface = PetSurface::Air;
            body.anchored_window = None;
            body.screen_edge_climb = None;
            body.vy = 40.0 * scale;
            body.pose = "fall".to_string();
            body.anim = "fall".to_string();
            true
        }
        PetSurface::ClimbRight => {
            if let Some(edge) = body.screen_edge_climb {
                if edge.side == DockSide::Right
                    && is_outer_edge(monitors, edge.monitor_index, DockSide::Right)
                {
                    if let Some(mon) = monitors.get(edge.monitor_index) {
                        let mon_scale = if mon.scale_factor > 0.1 {
                            mon.scale_factor
                        } else {
                            1.0
                        };
                        let mon_pet_size = PET_WINDOW_SIZE * mon_scale;
                        body.x = (mon.work_x + mon.work_width - mon_pet_size).max(mon.work_x);
                        return false;
                    }
                }
                body.surface = PetSurface::Air;
                body.screen_edge_climb = None;
                body.anchored_window = None;
                body.vy = 40.0 * scale;
                body.pose = "fall".to_string();
                body.anim = "fall".to_string();
                return true;
            }

            let cling_offset = 48.0 * scale;
            let cling_x = body.x + cling_offset;
            let feet_y = body.y + pet_size;
            for win in external_windows {
                if is_window_perchable(monitors, win)
                    && (win.right() - cling_x).abs() <= 24.0 * scale
                    && feet_y >= win.y - 12.0 * scale
                    && body.y <= win.bottom() + 24.0 * scale
                {
                    body.anchored_window = Some(*win);
                    body.x = win.right() - cling_offset;
                    return false;
                }
            }
            body.surface = PetSurface::Air;
            body.anchored_window = None;
            body.screen_edge_climb = None;
            body.vy = 40.0 * scale;
            body.pose = "fall".to_string();
            body.anim = "fall".to_string();
            true
        }
        _ => false,
    }
}

/// Walk smoothly along monitor floors, seamlessly crossing inter-monitor seams.
/// Returns `true` if the pet hit an extreme desktop edge (reversing direction) or dropped into `Air`.
pub fn step_floor_walk(body: &mut PetBody, dt: f64, monitors: &[MonitorRect]) -> bool {
    let dt = dt.clamp(0.001, 0.05);
    let cur_scale = body_scale(body, monitors);
    let cur_pet_size = PET_WINDOW_SIZE * cur_scale;
    let dir = match body.facing {
        PetFacing::Left => -1.0,
        PetFacing::Right => 1.0,
    };
    let next_x = body.x + dir * (PET_WALK_SPEED * cur_scale) * dt;
    let cx = next_x + cur_pet_size * 0.5;
    let cur_feet = body.y + cur_pet_size;

    let Some(mon_idx) = find_monitor_for_x(monitors, cx, cur_feet - 12.0 * cur_scale) else {
        body.facing = body.facing.flipped();
        if let Some(nearest) = find_nearest_monitor_index(
            monitors,
            body.x + cur_pet_size * 0.5,
            cur_feet - 12.0 * cur_scale,
        ) {
            let m = &monitors[nearest];
            let m_scale = if m.scale_factor > 0.1 {
                m.scale_factor
            } else {
                1.0
            };
            let m_pet_size = PET_WINDOW_SIZE * m_scale;
            let max_x = (m.work_x + m.work_width - m_pet_size).max(m.work_x);
            body.x = body.x.clamp(m.work_x, max_x);
            body.y = m.work_y + m.work_height - m_pet_size;
        }
        return true;
    };

    let mon = &monitors[mon_idx];
    let mon_scale = if mon.scale_factor > 0.1 {
        mon.scale_factor
    } else {
        1.0
    };
    let mon_pet_size = PET_WINDOW_SIZE * mon_scale;
    let has_left_neighbor =
        find_monitor_for_x(monitors, mon.x - 10.0, cur_feet - 12.0 * mon_scale).is_some();
    let has_right_neighbor =
        find_monitor_for_x(monitors, mon.right() + 10.0, cur_feet - 12.0 * mon_scale).is_some();

    if !has_left_neighbor && next_x < mon.work_x {
        body.x = mon.work_x;
        body.facing = PetFacing::Right;
        body.pose = "walk".to_string();
        body.anim = "walk".to_string();
        return true;
    }
    if !has_right_neighbor && next_x + mon_pet_size > mon.work_x + mon.work_width {
        body.x = (mon.work_x + mon.work_width - mon_pet_size).max(mon.work_x);
        body.facing = PetFacing::Left;
        body.pose = "walk".to_string();
        body.anim = "walk".to_string();
        return true;
    }

    body.x = next_x;
    let target_floor = mon.work_y + mon.work_height;
    if target_floor > cur_feet + 36.0 * mon_scale {
        body.surface = PetSurface::Air;
        body.vy = 30.0 * mon_scale;
        body.pose = "fall".to_string();
        body.anim = "fall".to_string();
        return true;
    }
    body.y = target_floor - mon_pet_size;
    body.surface = PetSurface::Floor;
    body.pose = "walk".to_string();
    body.anim = "walk".to_string();
    false
}

/// Walk back and forth along a perched third-party window's top edge.
/// Returns `true` if the window vanished (falling) or pet reversed at a corner.
pub fn step_window_top_walk(
    body: &mut PetBody,
    dt: f64,
    monitors: &[MonitorRect],
    external_windows: &[ExternalWindowRect],
) -> bool {
    if validate_supporting_surface(body, monitors, external_windows) {
        return true;
    }
    let Some(win) = body.anchored_window else {
        body.surface = PetSurface::Air;
        return true;
    };

    let dt = dt.clamp(0.001, 0.05);
    let scale = monitor_scale_at(monitors, win.x + win.width * 0.5, win.y);
    let pet_size = PET_WINDOW_SIZE * scale;
    let dir = match body.facing {
        PetFacing::Left => -1.0,
        PetFacing::Right => 1.0,
    };
    let min_x = win.x + 28.0 * scale - pet_size * 0.5;
    let max_x = (win.right() - 28.0 * scale - pet_size * 0.5).max(min_x);
    let next_x = body.x + dir * (PET_WALK_SPEED * 0.85 * scale) * dt;

    body.pose = "walk".to_string();
    body.anim = "walk".to_string();
    body.y = win.y - pet_size;

    if next_x <= min_x {
        body.x = min_x;
        body.facing = PetFacing::Right;
        return true;
    }
    if next_x >= max_x {
        body.x = max_x;
        body.facing = PetFacing::Left;
        return true;
    }
    body.x = next_x;
    false
}

/// Attach the pet to the nearest climbable third-party window vertical edge within `max_horizontal_dist`.
/// When `require_vertical_overlap` is true (e.g. drop-against-edge), the pet must also be alongside
/// the window's vertical span.
pub fn try_attach_window_climb(
    body: &mut PetBody,
    monitors: &[MonitorRect],
    external_windows: &[ExternalWindowRect],
    max_horizontal_dist: f64,
    require_vertical_overlap: bool,
) -> bool {
    let cur_scale = body_scale(body, monitors);
    let cur_pet_size = PET_WINDOW_SIZE * cur_scale;
    let cx = body.x + cur_pet_size * 0.5;
    let cy = body.y + cur_pet_size * 0.5;
    let eff_max_dist = max_horizontal_dist * cur_scale;
    let mut best: Option<(ExternalWindowRect, PetSurface, f64)> = None;

    for win in external_windows {
        if !is_window_perchable(monitors, win) {
            continue;
        }
        if require_vertical_overlap && (cy < win.y || cy > win.bottom()) {
            continue;
        }

        let left_dist = (cx - win.x).abs();
        if left_dist <= eff_max_dist
            && best.map(|(_, _, d)| left_dist < d).unwrap_or(true)
        {
            best = Some((*win, PetSurface::ClimbLeft, left_dist));
        }

        let right_dist = (cx - win.right()).abs();
        if right_dist <= eff_max_dist
            && best.map(|(_, _, d)| right_dist < d).unwrap_or(true)
        {
            best = Some((*win, PetSurface::ClimbRight, right_dist));
        }
    }

    let Some((win, climb_surface, _)) = best else {
        return false;
    };

    let win_scale = monitor_scale_at(monitors, win.x + win.width * 0.5, win.y);
    let win_pet_size = PET_WINDOW_SIZE * win_scale;
    let min_y = win.y - win_pet_size + 28.0 * win_scale;
    let max_y = (win.bottom() - win_pet_size).max(min_y);
    body.y = body.y.clamp(min_y, max_y);
    body.vx = 0.0;
    body.vy = 0.0;
    body.anchored_window = Some(win);
    body.screen_edge_climb = None;
    body.surface = climb_surface;
    match climb_surface {
        PetSurface::ClimbLeft => {
            body.x = win.x - 108.0 * win_scale;
            body.facing = PetFacing::Right;
        }
        PetSurface::ClimbRight => {
            body.x = win.right() - 48.0 * win_scale;
            body.facing = PetFacing::Left;
        }
        _ => {}
    }
    body.pose = "climb".to_string();
    body.anim = "climb".to_string();
    true
}

/// Latch the pet onto the nearest monitor's outer vertical edge for Shimeji-style fullscreen
/// screen-edge climbing (works cleanly in Fullscreen Spaces with zero floating windows).
pub fn try_attach_screen_edge_climb(body: &mut PetBody, monitors: &[MonitorRect]) -> bool {
    let cur_scale = body_scale(body, monitors);
    let cur_pet_size = PET_WINDOW_SIZE * cur_scale;
    let cx = body.x + cur_pet_size * 0.5;
    let cy = body.y + cur_pet_size * 0.5;
    let Some(cur_idx) = find_nearest_monitor_index(monitors, cx, cy) else {
        return false;
    };

    let mut chosen: Option<(usize, DockSide, f64)> = None;
    for side in [DockSide::Left, DockSide::Right] {
        if !is_outer_edge(monitors, cur_idx, side) {
            continue;
        }
        let mon = &monitors[cur_idx];
        let edge_x = match side {
            DockSide::Left => mon.work_x,
            DockSide::Right => mon.work_x + mon.work_width,
        };
        let dist = (cx - edge_x).abs();
        if chosen.map(|(_, _, d)| dist < d).unwrap_or(true) {
            chosen = Some((cur_idx, side, dist));
        }
    }

    // Middle monitor in 3+ horizontal setup: choose nearest monitor outer edge across all monitors.
    if chosen.is_none() {
        for (idx, mon) in monitors.iter().enumerate() {
            for side in [DockSide::Left, DockSide::Right] {
                if !is_outer_edge(monitors, idx, side) {
                    continue;
                }
                let edge_x = match side {
                    DockSide::Left => mon.work_x,
                    DockSide::Right => mon.work_x + mon.work_width,
                };
                let dist = (cx - edge_x).abs();
                if chosen.map(|(_, _, d)| dist < d).unwrap_or(true) {
                    chosen = Some((idx, side, dist));
                }
            }
        }
    }

    let Some((mon_idx, side, _)) = chosen else {
        return false;
    };
    let mon = &monitors[mon_idx];
    let mon_scale = if mon.scale_factor > 0.1 {
        mon.scale_factor
    } else {
        1.0
    };
    let mon_pet_size = PET_WINDOW_SIZE * mon_scale;
    let top_pad = 16.0 * mon_scale;
    let max_y = (mon.work_y + mon.work_height - mon_pet_size).max(mon.work_y);
    let mut target_y = (mon.work_y + mon.work_height * 0.30).clamp(mon.work_y + top_pad, max_y);
    let mut start_y = body.y.clamp(mon.work_y + top_pad, max_y);

    if start_y <= target_y + 48.0 * mon_scale {
        let higher_target = (start_y - 110.0 * mon_scale).max(mon.work_y + top_pad);
        if start_y > higher_target + 32.0 * mon_scale {
            target_y = higher_target;
        } else {
            start_y = (mon.work_y + mon.work_height * 0.68).clamp(mon.work_y + top_pad, max_y);
            target_y = (mon.work_y + mon.work_height * 0.30).clamp(mon.work_y + top_pad, start_y);
        }
    }

    body.y = start_y;
    body.vx = 0.0;
    body.vy = 0.0;
    body.anchored_window = None;
    body.screen_edge_climb = Some(ScreenEdgeClimb {
        monitor_index: mon_idx,
        side,
        target_y,
    });
    match side {
        DockSide::Left => {
            body.surface = PetSurface::ClimbLeft;
            body.x = mon.work_x;
            body.facing = PetFacing::Left;
        }
        DockSide::Right => {
            body.surface = PetSurface::ClimbRight;
            body.x = (mon.work_x + mon.work_width - mon_pet_size).max(mon.work_x);
            body.facing = PetFacing::Right;
        }
    }
    body.pose = "climb".to_string();
    body.anim = "climb".to_string();
    true
}

/// Step a Shimeji vertical window-edge or screen-edge climb upward.
/// Returns `true` when finished (reached screen-edge pause target, hopped onto `WindowTop`, or fell).
pub fn step_climb(
    body: &mut PetBody,
    dt: f64,
    monitors: &[MonitorRect],
    external_windows: &[ExternalWindowRect],
) -> bool {
    if validate_supporting_surface(body, monitors, external_windows) {
        return true;
    }

    let dt = dt.clamp(0.001, 0.05);
    let scale = body_scale(body, monitors);
    let pet_size = PET_WINDOW_SIZE * scale;

    if let Some(edge) = body.screen_edge_climb {
        body.y -= (PET_CLIMB_SPEED * scale) * dt;
        body.pose = "climb".to_string();
        body.anim = "climb".to_string();
        if body.y <= edge.target_y {
            body.y = edge.target_y;
            body.pose = "happy".to_string();
            body.anim = "hop".to_string();
            return true;
        }
        return false;
    }

    let Some(win) = body.anchored_window else {
        body.surface = PetSurface::Air;
        return true;
    };

    let prev_surface = body.surface;
    body.y -= (PET_CLIMB_SPEED * scale) * dt;
    body.pose = "climb".to_string();
    body.anim = "climb".to_string();

    if body.y + pet_size <= win.y + 6.0 * scale {
        body.surface = PetSurface::WindowTop;
        body.y = win.y - pet_size;
        let min_x = win.x + 28.0 * scale - pet_size * 0.5;
        let max_x = (win.right() - 28.0 * scale - pet_size * 0.5).max(min_x);
        match prev_surface {
            PetSurface::ClimbLeft => {
                body.x = (win.x + 36.0 * scale - pet_size * 0.5).clamp(min_x, max_x);
                body.facing = PetFacing::Right;
            }
            PetSurface::ClimbRight => {
                body.x = (win.right() - 36.0 * scale - pet_size * 0.5).clamp(min_x, max_x);
                body.facing = PetFacing::Left;
            }
            _ => {}
        }
        body.pose = "happy".to_string();
        body.anim = "hop".to_string();
        return true;
    }

    false
}

/// Advance Oneko-style cursor chase across screens.
/// Returns `true` if the pet moved toward the cursor, `false` if already resting playfully beside it.
pub fn step_chase_cursor(
    body: &mut PetBody,
    cursor: (f64, f64),
    dt: f64,
    monitors: &[MonitorRect],
) -> bool {
    step_chase_cursor_with_stop_dist(body, cursor, dt, monitors, PET_CHASE_STOP_DIST)
}

/// Advance cursor approach stopping cleanly at `stop_dist` so clicks are never blocked.
pub fn step_chase_cursor_with_stop_dist(
    body: &mut PetBody,
    cursor: (f64, f64),
    dt: f64,
    monitors: &[MonitorRect],
    stop_dist: f64,
) -> bool {
    let dt = dt.clamp(0.001, 0.05);
    let scale = body_scale(body, monitors);
    let pet_size = PET_WINDOW_SIZE * scale;
    let stop_dist = stop_dist.max(24.0) * scale;
    let cx = body.x + pet_size * 0.5;
    let cy = body.y + pet_size * 0.65;
    let dx = cursor.0 - cx;
    let dy = cursor.1 - cy;
    let dist = dx.hypot(dy);

    if dist <= stop_dist {
        body.pose = "sit".to_string();
        body.anim = "wag".to_string();
        return false;
    }

    let step = (PET_CHASE_SPEED * scale * dt).min((dist - stop_dist + 4.0 * scale).max(0.0));
    let nx = body.x + (dx / dist) * step;
    let ny = body.y + (dy / dist) * step;

    if dx < -2.0 {
        body.facing = PetFacing::Left;
    } else if dx > 2.0 {
        body.facing = PetFacing::Right;
    }

    let (min_x, max_x) = desktop_horizontal_bounds(monitors, ny + pet_size * 0.5);
    body.x = nx.clamp(min_x, (max_x - pet_size).max(min_x));
    body.y = ny;

    if let Some(mon_idx) =
        find_nearest_monitor_index(monitors, body.x + pet_size * 0.5, body.y + pet_size)
    {
        let mon = &monitors[mon_idx];
        let mon_scale = if mon.scale_factor > 0.1 {
            mon.scale_factor
        } else {
            1.0
        };
        let mon_pet_size = PET_WINDOW_SIZE * mon_scale;
        let max_y = (mon.work_y + mon.work_height - mon_pet_size).max(mon.work_y);
        body.y = body.y.clamp(mon.work_y, max_y);
        if ((body.y + mon_pet_size) - (mon.work_y + mon.work_height)).abs() <= 4.0 * mon_scale {
            body.surface = PetSurface::Floor;
        } else {
            body.surface = PetSurface::Air;
        }
    }

    body.anchored_window = None;
    body.screen_edge_climb = None;
    body.sleeping = false;
    body.pose = "walk".to_string();
    body.anim = "walk".to_string();
    true
}

/// Step the mini-ball bounce inside the pet's 156×156 canvas.
/// Returns `true` while the ball is still actively bouncing, `false` when finished.
pub fn step_ball(body: &mut PetBody, dt: f64) -> bool {
    if !body.ball_active {
        return false;
    }
    let dt = dt.clamp(0.001, 0.05);
    body.ball_vy += 980.0 * dt;
    body.ball_x += body.ball_vx * dt;
    body.ball_y += body.ball_vy * dt;

    if body.ball_x < 22.0 {
        body.ball_x = 22.0;
        body.ball_vx = body.ball_vx.abs() * 0.82;
    } else if body.ball_x > 134.0 {
        body.ball_x = 134.0;
        body.ball_vx = -body.ball_vx.abs() * 0.82;
    }

    if body.ball_y < 24.0 {
        body.ball_y = 24.0;
        body.ball_vy = body.ball_vy.abs() * 0.75;
    } else if body.ball_y >= 140.0 {
        body.ball_y = 140.0;
        body.ball_vy = -body.ball_vy.abs() * 0.72;
        body.ball_vx *= 0.88;
        if body.ball_vy.abs() < 45.0 && body.ball_vx.abs() < 18.0 {
            body.ball_active = false;
            body.ball_vx = 0.0;
            body.ball_vy = 0.0;
            return false;
        }
    }

    body.facing = if body.ball_x < 78.0 {
        PetFacing::Left
    } else {
        PetFacing::Right
    };
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gravity_lands_pet_cleanly_on_monitor_floor() {
        let monitors = vec![MonitorRect::simple(0.0, 0.0, 1920.0, 1080.0, true)];
        let mut body = PetBody {
            x: 500.0,
            y: 200.0,
            vx: 120.0,
            vy: 0.0,
            surface: PetSurface::Air,
            pose: "fall".to_string(),
            anim: "fall".to_string(),
            ..Default::default()
        };

        let mut landed = false;
        for _ in 0..180 {
            if step_air(&mut body, 1.0 / 60.0, &monitors, &[]) {
                landed = true;
                break;
            }
        }
        assert!(landed, "pet must land on monitor floor under gravity");
        assert_eq!(body.surface, PetSurface::Floor);
        assert_eq!(body.y, 1080.0 - PET_WINDOW_SIZE);
        assert_eq!(body.anim, "land");
        assert_eq!(body.pose, "sit");
    }

    #[test]
    fn pet_lands_on_third_party_window_top_and_falls_when_window_disappears() {
        let monitors = vec![MonitorRect::simple(0.0, 0.0, 1920.0, 1080.0, true)];
        let chrome_window = ExternalWindowRect::external(300.0, 360.0, 900.0, 600.0);
        let mut body = PetBody {
            x: 520.0,
            y: 120.0,
            vx: 0.0,
            vy: 40.0,
            surface: PetSurface::Air,
            ..Default::default()
        };

        let mut landed = false;
        for _ in 0..120 {
            if step_air(&mut body, 1.0 / 60.0, &monitors, &[chrome_window]) {
                landed = true;
                break;
            }
        }
        assert!(landed, "pet must land on external window top edge");
        assert_eq!(body.surface, PetSurface::WindowTop);
        assert_eq!(body.y, 360.0 - PET_WINDOW_SIZE);
        assert_eq!(body.anchored_window, Some(chrome_window));

        // While window still exists, pet remains safely perched
        assert!(!validate_supporting_surface(
            &mut body,
            &monitors,
            &[chrome_window]
        ));
        assert_eq!(body.surface, PetSurface::WindowTop);

        // Window closes/disappears -> pet transitions to Air and falls to monitor floor
        assert!(validate_supporting_surface(&mut body, &monitors, &[]));
        assert_eq!(body.surface, PetSurface::Air);
        assert_eq!(body.pose, "fall");

        let mut landed_on_floor = false;
        for _ in 0..180 {
            if step_air(&mut body, 1.0 / 60.0, &monitors, &[]) {
                landed_on_floor = true;
                break;
            }
        }
        assert!(landed_on_floor);
        assert_eq!(body.surface, PetSurface::Floor);
        assert_eq!(body.y, 1080.0 - PET_WINDOW_SIZE);
    }

    #[test]
    fn pet_climbs_window_vertical_edge_and_hops_onto_window_top() {
        let monitors = vec![MonitorRect::simple(0.0, 0.0, 1920.0, 1080.0, true)];
        let ide_window = ExternalWindowRect::external(420.0, 260.0, 800.0, 620.0);
        let mut body = PetBody {
            x: 340.0,
            y: 620.0,
            surface: PetSurface::Floor,
            ..Default::default()
        };

        assert!(try_attach_window_climb(
            &mut body,
            &monitors,
            &[ide_window],
            120.0,
            false
        ));
        assert_eq!(body.surface, PetSurface::ClimbLeft);
        assert_eq!(body.pose, "climb");
        assert_eq!(body.facing, PetFacing::Right);

        let mut reached_top = false;
        for _ in 0..600 {
            if step_climb(&mut body, 1.0 / 30.0, &monitors, &[ide_window]) {
                reached_top = true;
                break;
            }
        }
        assert!(reached_top, "climbing pet must reach top corner");
        assert_eq!(body.surface, PetSurface::WindowTop);
        assert_eq!(body.y, ide_window.y - PET_WINDOW_SIZE);
        assert_eq!(body.pose, "happy");
        assert_eq!(body.anim, "hop");
        assert!(
            body.center_x() >= ide_window.x + 24.0 && body.center_x() <= ide_window.right() - 24.0
        );

        // Also test climbing right edge and falling if the window vanishes mid-climb
        let mut right_climber = PetBody {
            x: ide_window.right() - 30.0,
            y: 620.0,
            surface: PetSurface::Floor,
            ..Default::default()
        };
        assert!(try_attach_window_climb(
            &mut right_climber,
            &monitors,
            &[ide_window],
            120.0,
            false
        ));
        assert_eq!(right_climber.surface, PetSurface::ClimbRight);
        assert!(step_climb(&mut right_climber, 1.0 / 30.0, &monitors, &[]));
        assert_eq!(right_climber.surface, PetSurface::Air);
    }

    #[test]
    fn pet_walks_seamlessly_across_dual_monitor_floor_seam() {
        // Left 2K external [-2560, 0] + Right Retina laptop [0, 1710]
        let left_external = MonitorRect::simple(-2560.0, 0.0, 2560.0, 1107.0, false);
        let right_laptop = MonitorRect::simple(0.0, 0.0, 1710.0, 1107.0, true);
        let monitors = vec![right_laptop, left_external];

        let mut body = PetBody {
            x: 120.0,
            y: 1107.0 - PET_WINDOW_SIZE,
            facing: PetFacing::Left,
            surface: PetSurface::Floor,
            ..Default::default()
        };

        // Walk leftward across x = 0 seam from right laptop onto left external monitor
        for _ in 0..160 {
            step_floor_walk(&mut body, 1.0 / 30.0, &monitors);
        }
        assert!(
            body.center_x() < -50.0,
            "pet must walk across seam onto left external monitor, got center_x={}",
            body.center_x()
        );
        assert_eq!(body.surface, PetSurface::Floor);
        assert_eq!(body.facing, PetFacing::Left);

        // Now walk rightward back across x = 0 seam onto right laptop
        body.facing = PetFacing::Right;
        for _ in 0..240 {
            step_floor_walk(&mut body, 1.0 / 30.0, &monitors);
        }
        assert!(
            body.center_x() > 50.0,
            "pet must walk back across seam onto right laptop, got center_x={}",
            body.center_x()
        );
        assert_eq!(body.surface, PetSurface::Floor);
    }

    #[test]
    fn chase_cursor_stops_playfully_within_threshold() {
        let monitors = vec![MonitorRect::simple(0.0, 0.0, 1920.0, 1080.0, true)];
        let mut body = PetBody {
            x: 100.0,
            y: 800.0,
            chasing_cursor: true,
            ..Default::default()
        };
        let target = (420.0, 760.0);

        let mut stopped = false;
        for _ in 0..180 {
            if !step_chase_cursor(&mut body, target, 1.0 / 30.0, &monitors) {
                stopped = true;
                break;
            }
        }
        assert!(stopped, "chase must stop playfully near cursor");
        assert_eq!(body.pose, "sit");
        let dist = (target.0 - body.center_x()).hypot(target.1 - (body.y + PET_WINDOW_SIZE * 0.65));
        assert!(dist <= PET_CHASE_STOP_DIST + 1.0);
    }

    #[test]
    fn thrown_pet_bounces_off_outer_wall_and_skips_occluded_window_top() {
        let monitors = vec![MonitorRect::simple(0.0, 0.0, 1920.0, 1080.0, true)];
        let front_window = ExternalWindowRect::external(200.0, 120.0, 800.0, 700.0);
        let occluded_back_window = ExternalWindowRect::external(300.0, 420.0, 600.0, 400.0);

        // Back window's top edge at (500, 420) is covered by front_window -> must be detected as occluded
        assert!(is_window_top_occluded(
            &[front_window, occluded_back_window],
            1,
            500.0,
            420.0
        ));

        // Throw pet hard into the left outer wall -> must bounce inward with reversed facing
        let mut body = PetBody {
            x: 10.0,
            y: 300.0,
            vx: -900.0,
            vy: -100.0,
            facing: PetFacing::Left,
            surface: PetSurface::Air,
            ..Default::default()
        };
        step_air(&mut body, 1.0 / 30.0, &monitors, &[]);
        assert!(body.x >= 0.0);
        assert!(body.vx > 0.0, "pet must bounce rightward off left outer wall");
        assert_eq!(body.facing, PetFacing::Right);
    }

    #[test]
    fn zmemo_perch_jump_landing_movement_tracking_and_close_fall() {
        let monitors = vec![MonitorRect::simple(0.0, 0.0, 1920.0, 1080.0, true)];
        // Unfocused frameless compose pill has compact visual height (60px) and must be perchable!
        let compose = ExternalWindowRect::zmemo(700.0, 380.0, 336.0, 60.0, "compose", 42);
        let backdrop_os = ExternalWindowRect::external(200.0, 120.0, 1400.0, 860.0);
        assert!(is_window_perchable(&monitors, &compose));

        let mut body = PetBody {
            x: 320.0,
            y: 1080.0 - PET_WINDOW_SIZE,
            surface: PetSurface::Floor,
            ..Default::default()
        };

        let (vx, vy) =
            compute_jump_to_perch(&body, &compose, &monitors).expect("jump velocity onto compose");
        assert!(vx > 0.0);
        assert!(vy < -200.0);

        body.vx = vx;
        body.vy = vy;
        body.surface = PetSurface::Air;

        // ZMemo windows are prepended ahead of external OS windows -> lands on compose, not backdrop
        let windows = [compose, backdrop_os];
        let mut landed = false;
        for _ in 0..240 {
            if step_air(&mut body, 1.0 / 60.0, &monitors, &windows) {
                landed = true;
                break;
            }
        }
        assert!(landed, "parabolic jump must land cleanly on compose pill");
        assert_eq!(body.surface, PetSurface::WindowTop);
        assert_eq!(body.anchored_zmemo_type(), Some("compose"));
        assert_eq!(body.to_dto().anchored_zmemo_type.as_deref(), Some("compose"));
        assert_eq!(body.y, compose.y - PET_WINDOW_SIZE);

        // Moving the compose bar AND focusing it (perch top shifts up by 24px: y+52 -> y+28)
        let prev_x = body.x;
        let moved_focused_compose =
            ExternalWindowRect::zmemo(790.0, 356.0, 336.0, 84.0, "compose", 42);
        assert!(!validate_supporting_surface(
            &mut body,
            &monitors,
            &[moved_focused_compose, backdrop_os]
        ));
        assert_eq!(body.surface, PetSurface::WindowTop);
        assert_eq!(body.anchored_zmemo_type(), Some("compose"));
        assert!((body.x - (prev_x + 90.0)).abs() < 1e-6);
        assert_eq!(body.y, 356.0 - PET_WINDOW_SIZE);

        // Closing the compose bar -> pet falls gracefully with gravity
        assert!(validate_supporting_surface(&mut body, &monitors, &[]));
        assert_eq!(body.surface, PetSurface::Air);
        assert_eq!(body.anchored_zmemo_type(), None);
        assert_eq!(body.to_dto().anchored_zmemo_type, None);

        // Also verify jumping from the floor of a tall 2K monitor up to a high compose bar (y = 160)
        let tall_monitors = vec![MonitorRect::simple(0.0, 0.0, 2560.0, 1440.0, true)];
        let high_compose = ExternalWindowRect::zmemo(1400.0, 160.0, 336.0, 60.0, "compose", 99);
        let mut jumper = PetBody {
            x: 500.0,
            y: 1440.0 - PET_WINDOW_SIZE,
            surface: PetSurface::Floor,
            ..Default::default()
        };
        let (jvx, jvy) =
            compute_jump_to_perch(&jumper, &high_compose, &tall_monitors).expect("tall jump");
        jumper.vx = jvx;
        jumper.vy = jvy;
        jumper.surface = PetSurface::Air;
        let mut landed_high = false;
        for _ in 0..300 {
            if step_air(&mut jumper, 1.0 / 60.0, &tall_monitors, &[high_compose]) {
                landed_high = true;
                break;
            }
        }
        assert!(landed_high, "pet must land on high compose bar on 1440p monitor");
        assert_eq!(jumper.surface, PetSurface::WindowTop);
        assert_eq!(jumper.anchored_zmemo_type(), Some("compose"));
    }

    #[test]
    fn fullscreen_screen_edge_climb_latches_outer_edge_and_completes_with_zero_windows() {
        // Dual horizontal monitors: left external [-2560, 0] + right primary [0, 1710]
        let left_ext = MonitorRect::simple(-2560.0, 0.0, 2560.0, 1440.0, false);
        let right_pri = MonitorRect::simple(0.0, 0.0, 1710.0, 1107.0, true);
        let monitors = vec![right_pri, left_ext];

        // Pet near right laptop seam (x = 40) -> must latch onto right laptop's OUTER right edge, never seam!
        let mut body = PetBody {
            x: 40.0,
            y: 1107.0 - PET_WINDOW_SIZE,
            surface: PetSurface::Floor,
            ..Default::default()
        };
        assert!(try_attach_screen_edge_climb(&mut body, &monitors));
        assert_eq!(body.surface, PetSurface::ClimbRight);
        assert_eq!(body.x, 1710.0 - PET_WINDOW_SIZE);
        assert!(body.screen_edge_climb.is_some());
        assert_eq!(body.anchored_window, None);

        // Zero external windows (Fullscreen Space) -> validate keeps clinging cleanly
        assert!(!validate_supporting_surface(&mut body, &monitors, &[]));

        let start_y = body.y;
        let mut reached = false;
        for _ in 0..600 {
            if step_climb(&mut body, 1.0 / 30.0, &monitors, &[]) {
                reached = true;
                break;
            }
        }
        assert!(reached, "screen-edge climb must reach target pause height");
        assert!(body.y < start_y - 100.0);
        assert_eq!(body.pose, "happy");
        assert_eq!(body.anim, "hop");
        assert!(body.screen_edge_climb.is_some());
    }

    #[test]
    fn windows_hidpi_150_percent_pet_lands_and_perches_flush() {
        // Windows 150% DPI laptop: 2560x1600 physical pixels, 60px taskbar at bottom -> work_height = 1540
        let win_hidpi = MonitorRect {
            x: 0.0,
            y: 0.0,
            width: 2560.0,
            height: 1600.0,
            work_x: 0.0,
            work_y: 0.0,
            work_width: 2560.0,
            work_height: 1540.0,
            scale_factor: 1.5,
            is_primary: true,
        };
        let monitors = vec![win_hidpi];
        let scaled_pet = PET_WINDOW_SIZE * 1.5; // 234.0 physical px

        // 1. Initial spawn rests flush on the taskbar top edge without sinking
        let (init_x, init_y) = initial_pet_position(&monitors, Some((1000.0, 800.0)));
        assert_eq!(init_y, 1540.0 - scaled_pet);
        assert!(init_x + scaled_pet <= 2560.0);
        assert_eq!(pet_window_size_at(&monitors, init_x, init_y), scaled_pet);

        // 2. Gravity landing sits flush at work_height - 234.0 (never sinking 78px into taskbar)
        let mut body = PetBody {
            x: 600.0,
            y: 300.0,
            vx: 0.0,
            vy: 0.0,
            surface: PetSurface::Air,
            ..Default::default()
        };
        let mut landed_floor = false;
        for _ in 0..240 {
            if step_air(&mut body, 1.0 / 60.0, &monitors, &[]) {
                landed_floor = true;
                break;
            }
        }
        assert!(landed_floor, "HiDPI pet must land on monitor floor");
        assert_eq!(body.surface, PetSurface::Floor);
        assert_eq!(body.y, 1540.0 - scaled_pet);

        // 3. Parabolic jump onto a 150%-scaled ZMemo compose pill lands flush at compose.y - 234.0
        let compose_phys = ExternalWindowRect::zmemo(
            1200.0,
            620.0,
            336.0 * 1.5,
            60.0 * 1.5,
            "compose",
            77,
        );
        let (vx, vy) = compute_jump_to_perch(&body, &compose_phys, &monitors)
            .expect("HiDPI jump velocity onto compose pill");
        body.vx = vx;
        body.vy = vy;
        body.surface = PetSurface::Air;
        let mut landed_compose = false;
        for _ in 0..300 {
            if step_air(&mut body, 1.0 / 60.0, &monitors, &[compose_phys]) {
                landed_compose = true;
                break;
            }
        }
        assert!(landed_compose, "HiDPI pet must land squarely on scaled compose pill");
        assert_eq!(body.surface, PetSurface::WindowTop);
        assert_eq!(body.anchored_zmemo_type(), Some("compose"));
        assert_eq!(body.y, compose_phys.y - scaled_pet);

        // 4. Fullscreen right outer screen-edge climb aligns flush against right border at 2560 - 234
        body.surface = PetSurface::Floor;
        body.y = 1540.0 - scaled_pet;
        body.x = 2000.0;
        assert!(try_attach_screen_edge_climb(&mut body, &monitors));
        assert_eq!(body.surface, PetSurface::ClimbRight);
        assert_eq!(body.x, 2560.0 - scaled_pet);
    }
}
