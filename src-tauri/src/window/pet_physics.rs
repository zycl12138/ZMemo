use std::time::{Duration, Instant};

use crate::db::DesktopPetStateDto;
use crate::platform::ExternalWindowRect;
use crate::window::geometry::{find_preferred_monitor, MonitorRect};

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
    pub anchored_window: Option<ExternalWindowRect>,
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
            anchored_window: None,
        }
    }
}

impl PetBody {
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
        }
    }

    pub fn center_x(&self) -> f64 {
        self.x + PET_WINDOW_SIZE * 0.5
    }

    pub fn feet_y(&self) -> f64 {
        self.y + PET_WINDOW_SIZE
    }
}

/// Choose a clean initial floor spawn point on the cursor's (or primary) monitor.
pub fn initial_pet_position(monitors: &[MonitorRect], cursor: Option<(f64, f64)>) -> (f64, f64) {
    let Some(idx) = find_preferred_monitor(monitors, cursor) else {
        return (200.0, 200.0);
    };
    let mon = &monitors[idx];
    let max_x = (mon.work_x + mon.work_width - PET_WINDOW_SIZE).max(mon.work_x);
    let x = (mon.work_x + mon.work_width - PET_WINDOW_SIZE - 96.0).clamp(mon.work_x, max_x);
    let y = (mon.work_y + mon.work_height - PET_WINDOW_SIZE).max(mon.work_y);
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
pub fn is_window_perchable(monitors: &[MonitorRect], win: &ExternalWindowRect) -> bool {
    if win.width < 180.0 || win.height < 100.0 {
        return false;
    }
    let cx = win.x + win.width * 0.5;
    let Some(idx) = find_nearest_monitor_index(monitors, cx, win.y + 10.0) else {
        return true;
    };
    let mon = &monitors[idx];
    win.y >= mon.work_y + WINDOW_TOP_CLEARANCE && win.y <= mon.work_y + mon.work_height - 32.0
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
    let prev_feet = body.feet_y();

    body.vy = (body.vy + PET_GRAVITY * dt).min(1800.0);
    body.vx *= 0.992_f64.powf(dt * 60.0);

    let mut next_x = body.x + body.vx * dt;
    let mut next_y = body.y + body.vy * dt;

    if body.vx > 25.0 {
        body.facing = PetFacing::Right;
    } else if body.vx < -25.0 {
        body.facing = PetFacing::Left;
    }

    // Bounce off extreme outer desktop horizontal walls
    let (min_x, max_x) = desktop_horizontal_bounds(monitors, next_y + PET_WINDOW_SIZE * 0.5);
    if next_x < min_x {
        next_x = min_x;
        body.vx = body.vx.abs() * 0.55;
        body.facing = PetFacing::Right;
    } else if next_x + PET_WINDOW_SIZE > max_x {
        next_x = (max_x - PET_WINDOW_SIZE).max(min_x);
        body.vx = -body.vx.abs() * 0.55;
        body.facing = PetFacing::Left;
    }

    let cx = next_x + PET_WINDOW_SIZE * 0.5;
    let next_feet = next_y + PET_WINDOW_SIZE;

    // Prevent bouncing above top of work area
    if let Some(mon_idx) = find_nearest_monitor_index(monitors, cx, next_y + PET_WINDOW_SIZE * 0.5)
    {
        let mon = &monitors[mon_idx];
        if next_y < mon.work_y {
            next_y = mon.work_y;
            if body.vy < 0.0 {
                body.vy = body.vy.abs() * 0.25;
            }
        }
    }

    // Check landing on visible third-party app window top edge when descending
    if body.vy >= 0.0 {
        for (idx, win) in external_windows.iter().enumerate() {
            if !is_window_perchable(monitors, win) {
                continue;
            }
            if cx < win.x + 24.0 || cx > win.right() - 24.0 {
                continue;
            }
            if prev_feet <= win.y + 18.0 && next_feet >= win.y {
                if is_window_top_occluded(external_windows, idx, cx, win.y) {
                    continue;
                }
                body.x = next_x;
                body.y = win.y - PET_WINDOW_SIZE;
                body.vx = 0.0;
                body.vy = 0.0;
                body.surface = PetSurface::WindowTop;
                body.anchored_window = Some(*win);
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
            let floor_y = mon.work_y + mon.work_height;
            if next_feet >= floor_y {
                let max_win_x = (mon.work_x + mon.work_width - PET_WINDOW_SIZE).max(mon.work_x);
                body.x = next_x.clamp(mon.work_x, max_win_x);
                body.y = floor_y - PET_WINDOW_SIZE;
                body.vx = 0.0;
                body.vy = 0.0;
                body.surface = PetSurface::Floor;
                body.anchored_window = None;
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
    body.pose = "fall".to_string();
    body.anim = "fall".to_string();
    false
}

/// Verify that a perched or climbing pet's underlying third-party window still exists.
/// Returns `true` if the window vanished or moved away and the pet transitioned to `Air`.
pub fn validate_supporting_surface(
    body: &mut PetBody,
    monitors: &[MonitorRect],
    external_windows: &[ExternalWindowRect],
) -> bool {
    match body.surface {
        PetSurface::WindowTop => {
            let cx = body.center_x();
            let feet_y = body.feet_y();
            for (idx, win) in external_windows.iter().enumerate() {
                if !is_window_perchable(monitors, win) {
                    continue;
                }
                if (win.y - feet_y).abs() <= 20.0
                    && cx >= win.x + 16.0
                    && cx <= win.right() - 16.0
                    && !is_window_top_occluded(external_windows, idx, cx, win.y)
                {
                    body.anchored_window = Some(*win);
                    body.y = win.y - PET_WINDOW_SIZE;
                    return false;
                }
            }
            body.surface = PetSurface::Air;
            body.anchored_window = None;
            body.vy = 40.0;
            body.pose = "fall".to_string();
            body.anim = "fall".to_string();
            true
        }
        PetSurface::ClimbLeft => {
            let cling_x = body.x + 108.0;
            let feet_y = body.feet_y();
            for win in external_windows {
                if is_window_perchable(monitors, win)
                    && (win.x - cling_x).abs() <= 24.0
                    && feet_y >= win.y - 12.0
                    && body.y <= win.bottom() + 24.0
                {
                    body.anchored_window = Some(*win);
                    body.x = win.x - 108.0;
                    return false;
                }
            }
            body.surface = PetSurface::Air;
            body.anchored_window = None;
            body.vy = 40.0;
            body.pose = "fall".to_string();
            body.anim = "fall".to_string();
            true
        }
        PetSurface::ClimbRight => {
            let cling_x = body.x + 48.0;
            let feet_y = body.feet_y();
            for win in external_windows {
                if is_window_perchable(monitors, win)
                    && (win.right() - cling_x).abs() <= 24.0
                    && feet_y >= win.y - 12.0
                    && body.y <= win.bottom() + 24.0
                {
                    body.anchored_window = Some(*win);
                    body.x = win.right() - 48.0;
                    return false;
                }
            }
            body.surface = PetSurface::Air;
            body.anchored_window = None;
            body.vy = 40.0;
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
    let dir = match body.facing {
        PetFacing::Left => -1.0,
        PetFacing::Right => 1.0,
    };
    let next_x = body.x + dir * PET_WALK_SPEED * dt;
    let cx = next_x + PET_WINDOW_SIZE * 0.5;
    let cur_feet = body.feet_y();

    let Some(mon_idx) = find_monitor_for_x(monitors, cx, cur_feet - 12.0) else {
        body.facing = body.facing.flipped();
        if let Some(nearest) = find_nearest_monitor_index(monitors, body.center_x(), cur_feet - 12.0)
        {
            let m = &monitors[nearest];
            let max_x = (m.work_x + m.work_width - PET_WINDOW_SIZE).max(m.work_x);
            body.x = body.x.clamp(m.work_x, max_x);
            body.y = m.work_y + m.work_height - PET_WINDOW_SIZE;
        }
        return true;
    };

    let mon = &monitors[mon_idx];
    let has_left_neighbor = find_monitor_for_x(monitors, mon.x - 10.0, cur_feet - 12.0).is_some();
    let has_right_neighbor =
        find_monitor_for_x(monitors, mon.right() + 10.0, cur_feet - 12.0).is_some();

    if !has_left_neighbor && next_x < mon.work_x {
        body.x = mon.work_x;
        body.facing = PetFacing::Right;
        body.pose = "walk".to_string();
        body.anim = "walk".to_string();
        return true;
    }
    if !has_right_neighbor && next_x + PET_WINDOW_SIZE > mon.work_x + mon.work_width {
        body.x = (mon.work_x + mon.work_width - PET_WINDOW_SIZE).max(mon.work_x);
        body.facing = PetFacing::Left;
        body.pose = "walk".to_string();
        body.anim = "walk".to_string();
        return true;
    }

    body.x = next_x;
    let target_floor = mon.work_y + mon.work_height;
    if target_floor > cur_feet + 36.0 {
        body.surface = PetSurface::Air;
        body.vy = 30.0;
        body.pose = "fall".to_string();
        body.anim = "fall".to_string();
        return true;
    }
    body.y = target_floor - PET_WINDOW_SIZE;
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
    let dir = match body.facing {
        PetFacing::Left => -1.0,
        PetFacing::Right => 1.0,
    };
    let min_x = win.x + 28.0 - PET_WINDOW_SIZE * 0.5;
    let max_x = (win.right() - 28.0 - PET_WINDOW_SIZE * 0.5).max(min_x);
    let next_x = body.x + dir * (PET_WALK_SPEED * 0.85) * dt;

    body.pose = "walk".to_string();
    body.anim = "walk".to_string();
    body.y = win.y - PET_WINDOW_SIZE;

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
    let cx = body.center_x();
    let cy = body.y + PET_WINDOW_SIZE * 0.5;
    let mut best: Option<(ExternalWindowRect, PetSurface, f64)> = None;

    for win in external_windows {
        if !is_window_perchable(monitors, win) {
            continue;
        }
        if require_vertical_overlap && (cy < win.y || cy > win.bottom()) {
            continue;
        }

        let left_dist = (cx - win.x).abs();
        if left_dist <= max_horizontal_dist
            && best.map(|(_, _, d)| left_dist < d).unwrap_or(true)
        {
            best = Some((*win, PetSurface::ClimbLeft, left_dist));
        }

        let right_dist = (cx - win.right()).abs();
        if right_dist <= max_horizontal_dist
            && best.map(|(_, _, d)| right_dist < d).unwrap_or(true)
        {
            best = Some((*win, PetSurface::ClimbRight, right_dist));
        }
    }

    let Some((win, climb_surface, _)) = best else {
        return false;
    };

    let min_y = win.y - PET_WINDOW_SIZE + 28.0;
    let max_y = (win.bottom() - PET_WINDOW_SIZE).max(min_y);
    body.y = body.y.clamp(min_y, max_y);
    body.vx = 0.0;
    body.vy = 0.0;
    body.anchored_window = Some(win);
    body.surface = climb_surface;
    match climb_surface {
        PetSurface::ClimbLeft => {
            body.x = win.x - 108.0;
            body.facing = PetFacing::Right;
        }
        PetSurface::ClimbRight => {
            body.x = win.right() - 48.0;
            body.facing = PetFacing::Left;
        }
        _ => {}
    }
    body.pose = "climb".to_string();
    body.anim = "climb".to_string();
    true
}

/// Step a Shimeji vertical window-edge climb upward.
/// Returns `true` when finished (either hopped onto `WindowTop` or fell because the window vanished).
pub fn step_climb(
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
    let prev_surface = body.surface;
    body.y -= PET_CLIMB_SPEED * dt;
    body.pose = "climb".to_string();
    body.anim = "climb".to_string();

    if body.feet_y() <= win.y + 6.0 {
        body.surface = PetSurface::WindowTop;
        body.y = win.y - PET_WINDOW_SIZE;
        let min_x = win.x + 28.0 - PET_WINDOW_SIZE * 0.5;
        let max_x = (win.right() - 28.0 - PET_WINDOW_SIZE * 0.5).max(min_x);
        match prev_surface {
            PetSurface::ClimbLeft => {
                body.x = (win.x + 36.0 - PET_WINDOW_SIZE * 0.5).clamp(min_x, max_x);
                body.facing = PetFacing::Right;
            }
            PetSurface::ClimbRight => {
                body.x = (win.right() - 36.0 - PET_WINDOW_SIZE * 0.5).clamp(min_x, max_x);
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
    let dt = dt.clamp(0.001, 0.05);
    let cx = body.center_x();
    let cy = body.y + PET_WINDOW_SIZE * 0.65;
    let dx = cursor.0 - cx;
    let dy = cursor.1 - cy;
    let dist = dx.hypot(dy);

    if dist <= PET_CHASE_STOP_DIST {
        body.pose = "sit".to_string();
        body.anim = "wag".to_string();
        return false;
    }

    let step = (PET_CHASE_SPEED * dt).min((dist - PET_CHASE_STOP_DIST + 4.0).max(0.0));
    let nx = body.x + (dx / dist) * step;
    let ny = body.y + (dy / dist) * step;

    if dx < -2.0 {
        body.facing = PetFacing::Left;
    } else if dx > 2.0 {
        body.facing = PetFacing::Right;
    }

    let (min_x, max_x) = desktop_horizontal_bounds(monitors, ny + PET_WINDOW_SIZE * 0.5);
    body.x = nx.clamp(min_x, (max_x - PET_WINDOW_SIZE).max(min_x));
    body.y = ny;

    if let Some(mon_idx) = find_nearest_monitor_index(monitors, body.center_x(), body.feet_y()) {
        let mon = &monitors[mon_idx];
        let max_y = (mon.work_y + mon.work_height - PET_WINDOW_SIZE).max(mon.work_y);
        body.y = body.y.clamp(mon.work_y, max_y);
        if (body.feet_y() - (mon.work_y + mon.work_height)).abs() <= 4.0 {
            body.surface = PetSurface::Floor;
        } else {
            body.surface = PetSurface::Air;
        }
    }

    body.anchored_window = None;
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
        let chrome_window = ExternalWindowRect {
            x: 300.0,
            y: 360.0,
            width: 900.0,
            height: 600.0,
        };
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
        let ide_window = ExternalWindowRect {
            x: 420.0,
            y: 260.0,
            width: 800.0,
            height: 620.0,
        };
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
        let front_window = ExternalWindowRect {
            x: 200.0,
            y: 120.0,
            width: 800.0,
            height: 700.0,
        };
        let occluded_back_window = ExternalWindowRect {
            x: 300.0,
            y: 420.0,
            width: 600.0,
            height: 400.0,
        };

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
}
