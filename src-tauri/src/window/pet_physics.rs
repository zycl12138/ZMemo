use std::collections::HashMap;
use std::time::{Duration, Instant};

use crate::db::{resolve_pet_window_size, DesktopPetStateDto, PetMicroEventDto, PetToyStateDto};
use crate::platform::ExternalWindowRect;
use crate::window::geometry::{find_preferred_monitor, is_outer_edge, vertical_overlap, DockSide, MonitorRect};

pub const PET_WINDOW_SIZE: f64 = 180.0;
pub const PET_DEFAULT_SPRITE_WIDTH: f64 = 68.0;
pub const PET_GRAVITY: f64 = 1650.0;
pub const PET_WALK_SPEED: f64 = 88.0;
pub const PET_WALK_ACCEL: f64 = 340.0;
pub const PET_CLIMB_SPEED: f64 = 78.0;
pub const PET_CHASE_SPEED: f64 = 250.0;
pub const PET_CHASE_ACCEL: f64 = 820.0;
pub const PET_CHASE_STOP_DIST: f64 = 48.0;
/// Hysteresis speed thresholds (logical px/s) switching between `walk` and `run`.
pub const PET_RUN_ENTER_SPEED: f64 = 145.0;
pub const PET_RUN_EXIT_SPEED: f64 = 115.0;
pub const PET_MAX_THROW_VX: f64 = 1400.0;
pub const PET_MAX_THROW_UP_VY: f64 = 1200.0;
pub const PET_MAX_THROW_DOWN_VY: f64 = 1400.0;
/// Minimum headroom above a third-party window top relative to monitor work_y so the perched pet stays visible.
pub const WINDOW_TOP_CLEARANCE: f64 = 44.0;
/// Logical horizontal inset from the pet window edge to the clinging paws in climb pose.
pub const CLIMB_GRIP_INSET: f64 = 10.0;
/// Maximum horizontal distance (logical px) from a visible edge to attach directly without walking first.
pub const MAX_DIRECT_CLIMB_ATTACH_DIST: f64 = 36.0;
/// Logical padding below monitor `work_y` when climbing a desktop outer screen edge.
const SCREEN_EDGE_TOP_PAD: f64 = 16.0;
/// Logical distance from the screen-edge climb top within which re-attaching climbs down instead of up.
const SCREEN_EDGE_NEAR_TOP_THRESHOLD: f64 = 48.0;
/// Brief occlusion grace window (seconds) during active window-edge climbing to absorb a single
/// stale 250ms window-cache snapshot without dropping mid-climb.
const CLIMB_OCCLUSION_GRACE_SECS: f64 = 0.30;
/// Seam tolerance for matching adjacent monitors.
const MONITOR_SEAM_TOLERANCE: f64 = 28.0;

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PetDesktopZoneMode {
    Free,
    BottomStrip,
}

impl PetDesktopZoneMode {
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "bottom-strip" => Self::BottomStrip,
            _ => Self::Free,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PetStripAlign {
    Left,
    Center,
    Right,
}

impl PetStripAlign {
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "left" => Self::Left,
            "right" => Self::Right,
            _ => Self::Center,
        }
    }
}

/// Compute horizontal `[min_x, max_x]` bounds for the pet window's top-left `x` inside `mon`'s
/// bottom floor strip, honoring `width_pct` (`30..=100`) and `align` (`left | center | right`).
/// Works uniformly on macOS logical coordinates and Windows DPI-scaled physical coordinates
/// because `pet_size` is already scaled by `mon.scale_factor` (`body.effective_window_size()`).
pub fn compute_bottom_strip_x_bounds(
    mon: &MonitorRect,
    pet_size: f64,
    width_pct: i32,
    align: PetStripAlign,
) -> (f64, f64) {
    let work_x = mon.work_x;
    let work_w = mon.work_width.max(0.0);
    let pet_w = pet_size.max(1.0);
    let full_max_x = (work_x + work_w - pet_w).max(work_x);

    let pct = (width_pct.clamp(30, 100) as f64) / 100.0;
    let strip_w = (work_w * pct).clamp(pet_w.min(work_w), work_w);
    let strip_left = match align {
        PetStripAlign::Left => work_x,
        PetStripAlign::Center => work_x + (work_w - strip_w) * 0.5,
        PetStripAlign::Right => work_x + (work_w - strip_w),
    };
    let strip_right = strip_left + strip_w;

    let min_x = strip_left.clamp(work_x, full_max_x);
    let max_x = (strip_right - pet_w).max(min_x).min(full_max_x);
    (min_x, max_x)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClimbDirection {
    Up,
    Down,
}

/// Active fullscreen screen-edge climb anchor (works even when zero floating windows exist).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScreenEdgeClimb {
    pub monitor_index: usize,
    pub side: DockSide,
    pub target_y: f64,
    pub direction: ClimbDirection,
}

/// Smooth multi-frame transition for vaulting over a window corner (either UP onto `WindowTop`
/// or DOWN onto `ClimbLeft`/`ClimbRight`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MantleState {
    pub start_x: f64,
    pub start_y: f64,
    pub end_x: f64,
    pub end_y: f64,
    pub elapsed: f64,
    pub duration: f64,
    pub target_surface: PetSurface,
    pub target_facing: PetFacing,
    pub target_climb_dir: ClimbDirection,
    pub window: ExternalWindowRect,
}

/// Resolved target edge for walking smoothly to a visible edge before climbing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ClimbTargetKind {
    WindowEdge {
        window: ExternalWindowRect,
        side: DockSide,
    },
    ScreenOuterEdge {
        monitor_index: usize,
        side: DockSide,
    },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClimbTarget {
    pub kind: ClimbTargetKind,
    pub edge_x: f64,
    pub approach_x: f64,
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
    pub sprite_width: f64,
    pub window_size: f64,
    pub current_scale: f64,
    pub drag_tilt_deg: f64,
    pub drag_tilt_vel: f64,
    pub landing_impact: f64,
    pub typing_pace: String,
    pub bowl_state: String,
    pub companion_days: u32,
    pub climb_phase: f64,
    pub climb_dir: ClimbDirection,
    pub climb_occluded_secs: f64,
    pub mantle: Option<MantleState>,
    pub focus_mode: String,
    pub pending_boxes: u32,
    pub pomodoro_active: bool,
    pub pomodoro_ends_at_ms: i64,
    pub pomodoro_note_id: Option<String>,
    pub pomodoro_note_title: Option<String>,
    pub active_props: Vec<String>,
    pub expedition_active: bool,
    pub hook_state: Option<String>,
    pub hook_summary: Option<String>,
    pub active_micro_event: Option<PetMicroEventDto>,
    pub active_toy: Option<PetToyStateDto>,
    pub scene_badge: Option<String>,
    pub skit_prop: Option<String>,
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
            sprite_width: PET_DEFAULT_SPRITE_WIDTH,
            window_size: PET_WINDOW_SIZE,
            current_scale: 1.0,
            drag_tilt_deg: 0.0,
            drag_tilt_vel: 0.0,
            landing_impact: 0.0,
            typing_pace: "normal".to_string(),
            bowl_state: "none".to_string(),
            companion_days: 1,
            climb_phase: 0.0,
            climb_dir: ClimbDirection::Up,
            climb_occluded_secs: 0.0,
            mantle: None,
            focus_mode: "normal".to_string(),
            pending_boxes: 0,
            pomodoro_active: false,
            pomodoro_ends_at_ms: 0,
            pomodoro_note_id: None,
            pomodoro_note_title: None,
            active_props: Vec::new(),
            expedition_active: false,
            hook_state: None,
            hook_summary: None,
            active_micro_event: None,
            active_toy: None,
            scene_badge: None,
            skit_prop: None,
        }
    }
}

impl PetBody {
    pub fn anchored_zmemo_type(&self) -> Option<&'static str> {
        self.anchored_window.and_then(|w| w.zmemo_type)
    }

    pub fn effective_window_size(&self) -> f64 {
        let scale = if self.current_scale > 0.1 {
            self.current_scale
        } else {
            1.0
        };
        let win = if self.window_size >= 68.0 {
            self.window_size
        } else {
            PET_WINDOW_SIZE
        };
        win * scale
    }

    pub fn gait_speed(&self) -> f64 {
        if self.sleeping || self.pose != "walk" {
            return 0.0;
        }
        let speed = if self.chasing_cursor || self.surface == PetSurface::Air {
            self.vx.hypot(self.vy)
        } else {
            self.vx.abs()
        };
        speed / sanitize_scale(self.current_scale)
    }

    pub fn to_dto(&self) -> DesktopPetStateDto {
        DesktopPetStateDto {
            x: self.x,
            y: self.y,
            move_speed: self.gait_speed(),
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
            sprite_width: self.sprite_width,
            window_size: self.window_size,
            drag_tilt_deg: (self.drag_tilt_deg * 10.0).round() / 10.0,
            landing_impact: (self.landing_impact * 100.0).round() / 100.0,
            typing_pace: self.typing_pace.clone(),
            bowl_state: self.bowl_state.clone(),
            companion_days: self.companion_days.max(1),
            focus_mode: self.focus_mode.clone(),
            pending_boxes: self.pending_boxes,
            pomodoro_active: self.pomodoro_active,
            pomodoro_ends_at_ms: self.pomodoro_ends_at_ms,
            pomodoro_note_id: self.pomodoro_note_id.clone(),
            pomodoro_note_title: self.pomodoro_note_title.clone(),
            active_props: self.active_props.clone(),
            expedition_active: self.expedition_active,
            hook_state: self.hook_state.clone(),
            hook_summary: self.hook_summary.clone(),
            active_micro_event: self.active_micro_event.clone(),
            active_toy: self.active_toy.clone(),
            scene_badge: self.scene_badge.clone(),
            skit_prop: self.skit_prop.clone(),
            bubble_placement: "top".to_string(),
            visible_top_in_stage: 0.0,
            bubble_wing_left: 0.0,
            bubble_wing_right: 0.0,
            bubble_wing_bottom: 0.0,
            native_toy_active: false,
            toy_world_x: None,
            toy_world_y: None,
        }
    }

    pub fn center_x(&self) -> f64 {
        self.x + self.effective_window_size() * 0.5
    }

    pub fn center_y(&self) -> f64 {
        self.y + self.effective_window_size() * 0.5
    }

    pub fn feet_y(&self) -> f64 {
        self.y + self.effective_window_size()
    }

    /// Resize the pet window/sprite while keeping visual feet planted at the exact same coordinate
    /// (and keeping wall-gripping paws flush when climbing).
    pub fn resize_keeping_feet(&mut self, new_sprite_width: f64, monitors: &[MonitorRect]) {
        let clamped_sprite = new_sprite_width.clamp(68.0, 220.0);
        let new_logical_win = resolve_pet_window_size(clamped_sprite);
        let scale = if self.current_scale > 0.1 {
            self.current_scale
        } else {
            1.0
        };
        let old_size = self.effective_window_size();
        let new_size = new_logical_win * scale;
        let old_cx = self.x + old_size * 0.5;
        let old_feet = self.y + old_size;

        self.sprite_width = clamped_sprite;
        self.window_size = new_logical_win;

        match self.surface {
            PetSurface::ClimbLeft | PetSurface::ClimbRight => {
                self.y = old_feet - new_size;
                if let Some(edge) = self.screen_edge_climb {
                    if let Some(mon) = monitors.get(edge.monitor_index) {
                        self.x = match edge.side {
                            DockSide::Left => mon.work_x,
                            DockSide::Right => {
                                (mon.work_x + mon.work_width - new_size).max(mon.work_x)
                            }
                        };
                    }
                } else if let Some(win) = self.anchored_window {
                    self.x = match self.surface {
                        PetSurface::ClimbLeft => win.x - new_size + CLIMB_GRIP_INSET * scale,
                        PetSurface::ClimbRight => win.right() - CLIMB_GRIP_INSET * scale,
                        _ => old_cx - new_size * 0.5,
                    };
                } else {
                    self.x = old_cx - new_size * 0.5;
                }
            }
            _ => {
                self.x = old_cx - new_size * 0.5;
                self.y = old_feet - new_size;
                if let Some(mon_idx) = find_nearest_monitor_index(monitors, old_cx, old_feet - 12.0 * scale) {
                    let mon = &monitors[mon_idx];
                    if !has_horizontal_neighbor(monitors, mon_idx, DockSide::Left) && self.x < mon.work_x {
                        self.x = mon.work_x;
                    }
                    if !has_horizontal_neighbor(monitors, mon_idx, DockSide::Right)
                        && self.x + new_size > mon.work_x + mon.work_width
                    {
                        self.x = (mon.work_x + mon.work_width - new_size).max(mon.work_x);
                    }
                }
            }
        }

        // Keep ball centered inside new window bounds if active
        let pad = 20.0;
        self.ball_x = self.ball_x.clamp(pad, (self.window_size - pad).max(pad));
        self.ball_y = self.ball_y.clamp(pad, (self.window_size - 16.0).max(pad));
    }

    /// Smoothly adapt `current_scale` when crossing between Windows monitors with different DPIs,
    /// keeping visual `(center_x, feet_y)` and logical speed continuous.
    pub fn sync_scale_preserving_feet(&mut self, new_scale: f64) {
        let target_scale = if new_scale > 0.1 { new_scale } else { 1.0 };
        let old_scale = if self.current_scale > 0.1 {
            self.current_scale
        } else {
            1.0
        };
        if (target_scale - old_scale).abs() < 1e-4 {
            return;
        }
        let cx = self.center_x();
        let feet = self.feet_y();
        let ratio = target_scale / old_scale;
        self.current_scale = target_scale;
        let new_size = self.effective_window_size();
        self.x = cx - new_size * 0.5;
        self.y = feet - new_size;
        self.vx *= ratio;
        self.vy *= ratio;
    }

    /// Adapt `current_scale` across a mid-air mixed-DPI seam while preserving both visual
    /// `(center_x, feet_y)` and virtual-desktop ballistic velocity `(vx, vy)` so targeted jumps
    /// and gentle throws never overshoot or jolt when crossing 1.0x <-> 2.0x seams mid-flight.
    pub fn sync_scale_preserving_feet_keep_velocity(&mut self, new_scale: f64) {
        let target_scale = if new_scale > 0.1 { new_scale } else { 1.0 };
        let old_scale = if self.current_scale > 0.1 {
            self.current_scale
        } else {
            1.0
        };
        if (target_scale - old_scale).abs() < 1e-4 {
            return;
        }
        let cx = self.center_x();
        let feet = self.feet_y();
        self.current_scale = target_scale;
        let new_size = self.effective_window_size();
        self.x = cx - new_size * 0.5;
        self.y = feet - new_size;
    }
}

#[inline]
pub fn sanitize_scale(scale_factor: f64) -> f64 {
    if scale_factor > 0.1 && scale_factor.is_finite() {
        scale_factor
    } else {
        1.0
    }
}

/// Effective coordinate scale factor at `(cx, cy)` (`1.0` on macOS unified logical space;
/// `1.25`/`1.5`/`2.0` on Windows HiDPI physical coordinate space).
pub fn monitor_scale_at(monitors: &[MonitorRect], cx: f64, cy: f64) -> f64 {
    let Some(idx) = find_nearest_monitor_index(monitors, cx, cy) else {
        return 1.0;
    };
    sanitize_scale(monitors[idx].scale_factor)
}

/// Pet window square dimension in monitor coordinate units using default `PET_WINDOW_SIZE`.
pub fn pet_window_size_at(monitors: &[MonitorRect], cx: f64, cy: f64) -> f64 {
    PET_WINDOW_SIZE * monitor_scale_at(monitors, cx, cy)
}

/// Pet window square dimension in monitor coordinate units for an explicit logical window size.
pub fn pet_window_size_for_logical_at(
    monitors: &[MonitorRect],
    logical_window_size: f64,
    cx: f64,
    cy: f64,
) -> f64 {
    logical_window_size.max(68.0) * monitor_scale_at(monitors, cx, cy)
}

fn body_scale(body: &PetBody, monitors: &[MonitorRect]) -> f64 {
    let approx_size = body.effective_window_size();
    monitor_scale_at(monitors, body.x + approx_size * 0.5, body.y + approx_size * 0.5)
}

/// Choose a clean initial floor spawn point on the cursor's (or primary) monitor for `logical_window_size`.
pub fn initial_pet_position_for_size(
    monitors: &[MonitorRect],
    cursor: Option<(f64, f64)>,
    logical_window_size: f64,
) -> (f64, f64) {
    let Some(idx) = find_preferred_monitor(monitors, cursor) else {
        return (200.0, 200.0);
    };
    let mon = &monitors[idx];
    let scale = sanitize_scale(mon.scale_factor);
    let pet_size = logical_window_size.max(68.0) * scale;
    let margin = 96.0 * scale;
    let max_x = (mon.work_x + mon.work_width - pet_size).max(mon.work_x);
    let x = (mon.work_x + mon.work_width - pet_size - margin).clamp(mon.work_x, max_x);
    let y = (mon.work_y + mon.work_height - pet_size).max(mon.work_y);
    (x, y)
}

/// Choose a clean initial floor spawn point on the cursor's (or primary) monitor (default 156px size).
pub fn initial_pet_position(monitors: &[MonitorRect], cursor: Option<(f64, f64)>) -> (f64, f64) {
    initial_pet_position_for_size(monitors, cursor, PET_WINDOW_SIZE)
}

/// Find the monitor strictly containing `(px, py)` in 2D bounds.
pub fn find_containing_monitor(monitors: &[MonitorRect], px: f64, py: f64) -> Option<usize> {
    monitors
        .iter()
        .position(|m| px >= m.x && px <= m.right() && py >= m.y && py <= m.bottom())
}

/// Find the monitor covering horizontal coordinate `cx` (preferring exact 2D containment, then closest vertical distance).
pub fn find_monitor_for_x(monitors: &[MonitorRect], cx: f64, ref_y: f64) -> Option<usize> {
    if monitors.is_empty() {
        return None;
    }

    if let Some(idx) = find_containing_monitor(monitors, cx, ref_y) {
        return Some(idx);
    }

    // Horizontal span match with closest vertical AABB distance
    let mut best: Option<(usize, f64)> = None;
    for (i, m) in monitors.iter().enumerate() {
        if cx >= m.x && cx <= m.right() {
            let clamped_y = ref_y.clamp(m.y, m.bottom());
            let dy = (ref_y - clamped_y).abs();
            if best.map(|(_, d)| dy < d).unwrap_or(true) {
                best = Some((i, dy));
            }
        }
    }
    best.map(|(i, _)| i)
}

/// Find the monitor containing `(cx, cy)` or with the shortest Euclidean distance from `(cx, cy)`
/// to the monitor's AABB (fixes wide-vs-narrow monitor center-distance bias!).
pub fn find_nearest_monitor_index(monitors: &[MonitorRect], cx: f64, cy: f64) -> Option<usize> {
    if monitors.is_empty() {
        return None;
    }
    if let Some(idx) = find_containing_monitor(monitors, cx, cy) {
        return Some(idx);
    }
    let mut best_idx = 0;
    let mut best_dist = f64::INFINITY;
    for (i, m) in monitors.iter().enumerate() {
        let clamped_x = cx.clamp(m.x, m.right());
        let clamped_y = cy.clamp(m.y, m.bottom());
        let dx = cx - clamped_x;
        let dy = cy - clamped_y;
        let dist = dx * dx + dy * dy;
        if dist < best_dist {
            best_dist = dist;
            best_idx = i;
        }
    }
    Some(best_idx)
}

/// Return the adjacent monitor sharing a vertical seam with `monitors[idx]` on `side`
/// (with vertical overlap >= 16px).
pub fn find_horizontal_neighbor(
    monitors: &[MonitorRect],
    idx: usize,
    side: DockSide,
) -> Option<usize> {
    let mon = monitors.get(idx)?;
    let mut best: Option<(usize, f64)> = None;
    for (j, other) in monitors.iter().enumerate() {
        if j == idx || vertical_overlap(mon, other) < 16.0 {
            continue;
        }
        let seam_gap = match side {
            DockSide::Left => (other.right() - mon.x).abs(),
            DockSide::Right => (other.x - mon.right()).abs(),
        };
        if seam_gap <= MONITOR_SEAM_TOLERANCE
            && best.map(|(_, g)| seam_gap < g).unwrap_or(true)
        {
            best = Some((j, seam_gap));
        }
    }
    best.map(|(j, _)| j)
}

pub fn has_horizontal_neighbor(monitors: &[MonitorRect], idx: usize, side: DockSide) -> bool {
    find_horizontal_neighbor(monitors, idx, side).is_some()
}

/// Check if an adjacent monitor borders `monitors[idx]` on `side` AND covers vertical coordinate `ref_y`.
fn find_horizontal_neighbor_at_y(
    monitors: &[MonitorRect],
    idx: usize,
    side: DockSide,
    ref_y: f64,
) -> Option<usize> {
    let mon = monitors.get(idx)?;
    for (j, other) in monitors.iter().enumerate() {
        if j == idx {
            continue;
        }
        if ref_y < other.y - 6.0 || ref_y > other.bottom() + 6.0 {
            continue;
        }
        let seam_gap = match side {
            DockSide::Left => (other.right() - mon.x).abs(),
            DockSide::Right => (other.x - mon.right()).abs(),
        };
        if seam_gap <= MONITOR_SEAM_TOLERANCE {
            return Some(j);
        }
    }
    None
}

/// Check if another monitor sits directly above `monitors[idx]` covering horizontal coordinate `cx`.
pub fn find_neighbor_above(monitors: &[MonitorRect], idx: usize, cx: f64) -> Option<usize> {
    let mon = monitors.get(idx)?;
    for (j, other) in monitors.iter().enumerate() {
        if j == idx {
            continue;
        }
        if (other.bottom() - mon.y).abs() <= MONITOR_SEAM_TOLERANCE
            && cx >= other.x - 6.0
            && cx <= other.right() + 6.0
        {
            return Some(j);
        }
    }
    None
}

/// Check if another monitor sits directly below `monitors[idx]` covering horizontal coordinate `cx`.
pub fn find_neighbor_below(monitors: &[MonitorRect], idx: usize, cx: f64) -> Option<usize> {
    let mon = monitors.get(idx)?;
    for (j, other) in monitors.iter().enumerate() {
        if j == idx {
            continue;
        }
        if (other.y - mon.bottom()).abs() <= MONITOR_SEAM_TOLERANCE
            && cx >= other.x - 6.0
            && cx <= other.right() + 6.0
        {
            return Some(j);
        }
    }
    None
}

/// Compute the contiguous horizontal monitor work-area span `[left, right]` containing `ref_x`
/// across horizontally adjacent monitors whose vertical work area covers `y`.
/// Keeps pets perched on windows spanning uneven-height monitors inside visible monitor bounds.
fn visible_monitor_x_span_for_y(
    monitors: &[MonitorRect],
    ref_x: f64,
    y: f64,
) -> Option<(f64, f64)> {
    if monitors.is_empty() {
        return None;
    }
    let covers_y = |m: &MonitorRect| -> bool {
        y >= m.work_y - 2.0 && y <= m.work_y + m.work_height + 2.0
    };
    let start_idx = monitors
        .iter()
        .position(|m| ref_x >= m.x && ref_x <= m.right() && covers_y(m))
        .or_else(|| {
            monitors
                .iter()
                .enumerate()
                .filter(|(_, m)| covers_y(m))
                .min_by(|(_, a), (_, b)| {
                    let da = (ref_x - ref_x.clamp(a.x, a.right())).abs();
                    let db = (ref_x - ref_x.clamp(b.x, b.right())).abs();
                    da.total_cmp(&db)
                })
                .map(|(i, _)| i)
        })?;

    let mut span_left = monitors[start_idx].work_x;
    let mut span_right = monitors[start_idx].work_x + monitors[start_idx].work_width;

    let mut visited = vec![false; monitors.len()];
    visited[start_idx] = true;
    let mut cur = start_idx;
    while let Some(left_idx) = find_horizontal_neighbor(monitors, cur, DockSide::Left) {
        if visited[left_idx] || !covers_y(&monitors[left_idx]) {
            break;
        }
        visited[left_idx] = true;
        span_left = span_left.min(monitors[left_idx].work_x);
        cur = left_idx;
    }

    cur = start_idx;
    while let Some(right_idx) = find_horizontal_neighbor(monitors, cur, DockSide::Right) {
        if visited[right_idx] || !covers_y(&monitors[right_idx]) {
            break;
        }
        visited[right_idx] = true;
        span_right = span_right.max(monitors[right_idx].work_x + monitors[right_idx].work_width);
        cur = right_idx;
    }

    Some((span_left, span_right))
}

/// Ensure the pet stays on visible monitors (e.g. after hot-unplugging an external display).
/// Returns `true` if the pet was off-screen and recovered into the nearest visible monitor.
pub fn ensure_pet_on_visible_monitors(body: &mut PetBody, monitors: &[MonitorRect]) -> bool {
    if monitors.is_empty() {
        return false;
    }
    let size = body.effective_window_size();
    let total_area = (size * size).max(1.0);
    let mut visible_area = 0.0;
    for m in monitors {
        let ox = ((body.x + size).min(m.right()) - body.x.max(m.x)).max(0.0);
        let oy = ((body.y + size).min(m.bottom()) - body.y.max(m.y)).max(0.0);
        visible_area += ox * oy;
    }
    if visible_area >= total_area * 0.35 {
        return false;
    }

    let cx = body.center_x();
    let cy = body.center_y();
    let Some(idx) = find_nearest_monitor_index(monitors, cx, cy) else {
        return false;
    };
    let mon = &monitors[idx];
    let scale = sanitize_scale(mon.scale_factor);
    body.current_scale = scale;
    let new_size = body.effective_window_size();
    let max_x = (mon.work_x + mon.work_width - new_size).max(mon.work_x);
    let floor_y = (mon.work_y + mon.work_height - new_size).max(mon.work_y);

    body.x = body.x.clamp(mon.work_x, max_x);
    body.y = body.y.clamp(mon.work_y, floor_y);
    body.vx = 0.0;
    body.vy = 0.0;
    body.anchored_window = None;
    body.screen_edge_climb = None;
    body.mantle = None;

    if (body.y - floor_y).abs() <= 16.0 * scale {
        body.y = floor_y;
        body.surface = PetSurface::Floor;
        body.pose = "sit".to_string();
        body.anim = "land".to_string();
        body.landing_impact = 0.25;
    } else {
        body.surface = PetSurface::Air;
        body.vy = 30.0 * scale;
        body.pose = "fall".to_string();
        body.anim = "fall".to_string();
    }
    true
}

/// Returns `true` if `win` has valid dimensions and its top edge leaves enough room below the
/// monitor's top work area for a perched pet to stay visible.
pub fn is_window_perchable(monitors: &[MonitorRect], win: &ExternalWindowRect) -> bool {
    let cx = win.x + win.width * 0.5;
    let mon_idx = find_nearest_monitor_index(monitors, cx, win.y + 10.0);
    let scale = mon_idx
        .map(|i| sanitize_scale(monitors[i].scale_factor))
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

/// Returns `true` if a higher Z-order window in `external_windows[..index]` covers `(px, py)`.
pub fn is_point_occluded_by_front(
    external_windows: &[ExternalWindowRect],
    index: usize,
    px: f64,
    py: f64,
) -> bool {
    for front in &external_windows[..index.min(external_windows.len())] {
        if px >= front.x - 2.0
            && px <= front.right() + 2.0
            && py >= front.y - 2.0
            && py <= front.bottom() + 2.0
        {
            return true;
        }
    }
    false
}

/// Returns `true` if a higher Z-order window in `external_windows[..index]` covers `(cx, top_y)`.
pub fn is_window_top_occluded(
    external_windows: &[ExternalWindowRect],
    index: usize,
    cx: f64,
    top_y: f64,
) -> bool {
    for front in &external_windows[..index.min(external_windows.len())] {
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

/// Returns `true` if `edge_x` coincides with an inter-monitor seam (NOT an outer screen edge).
pub fn is_edge_on_inter_monitor_seam(monitors: &[MonitorRect], edge_x: f64, ref_y: f64) -> bool {
    for (idx, mon) in monitors.iter().enumerate() {
        if ref_y < mon.y - 8.0 || ref_y > mon.bottom() + 8.0 {
            continue;
        }
        if (edge_x - mon.x).abs() <= 8.0 && !is_outer_edge(monitors, idx, DockSide::Left) {
            return true;
        }
        if (edge_x - mon.right()).abs() <= 8.0 && !is_outer_edge(monitors, idx, DockSide::Right) {
            return true;
        }
    }
    false
}

/// Returns `true` if `external_windows[index]`'s vertical side edge (`Left` or `Right`) is occluded
/// by any front window in `external_windows[..index]` around `sample_y`.
pub fn is_window_side_occluded(
    external_windows: &[ExternalWindowRect],
    index: usize,
    side: DockSide,
    sample_y: f64,
    span_half: f64,
) -> bool {
    let Some(win) = external_windows.get(index) else {
        return true;
    };
    let edge_x = match side {
        DockSide::Left => win.x,
        DockSide::Right => win.right(),
    };
    let inward_x = match side {
        DockSide::Left => (win.x + 4.0).min(win.right()),
        DockSide::Right => (win.right() - 4.0).max(win.x),
    };
    let min_y = (win.y + 4.0).min(win.bottom());
    let max_y = (win.bottom() - 4.0).max(min_y);
    let mid_y = sample_y.clamp(min_y, max_y);
    let top_y = (sample_y - span_half).clamp(min_y, max_y);
    let bot_y = (sample_y + span_half).clamp(min_y, max_y);

    // If the center grip point is occluded on either the edge line or just inside the window frame -> occluded!
    if is_point_occluded_by_front(external_windows, index, edge_x, mid_y)
        || is_point_occluded_by_front(external_windows, index, inward_x, mid_y)
    {
        return true;
    }

    let mut blocked = 0;
    for y in [top_y, bot_y] {
        if is_point_occluded_by_front(external_windows, index, edge_x, y)
            || is_point_occluded_by_front(external_windows, index, inward_x, y)
        {
            blocked += 1;
        }
    }
    blocked >= 2
}

fn is_window_side_geometrically_climbable(
    win: &ExternalWindowRect,
    monitors: &[MonitorRect],
    side: DockSide,
    sample_y: f64,
) -> bool {
    let cx = win.x + win.width * 0.5;
    let scale = monitor_scale_at(monitors, cx, win.y + win.height * 0.5);
    let min_h = if win.zmemo_type.is_some() {
        96.0 * scale
    } else {
        120.0 * scale
    };
    let min_w = if win.zmemo_type.is_some() {
        140.0 * scale
    } else {
        180.0 * scale
    };
    if win.width < min_w || win.height < min_h {
        return false;
    }
    if win.zmemo_type == Some("compose") {
        // Compact pill compose bar has no vertical wall to climb (top perch only)
        return false;
    }
    let edge_x = match side {
        DockSide::Left => win.x,
        DockSide::Right => win.right(),
    };
    if is_edge_on_inter_monitor_seam(monitors, edge_x, sample_y) {
        return false;
    }
    // Check that the edge is actually inside some monitor horizontally
    if let Some(mon_idx) = find_nearest_monitor_index(monitors, edge_x, sample_y) {
        let mon = &monitors[mon_idx];
        // Ignore window edges flush with the desktop outer screen edge (those are climbed as screen outer edges)
        if is_outer_edge(monitors, mon_idx, DockSide::Left) && (edge_x - mon.work_x).abs() <= 6.0 {
            return false;
        }
        if is_outer_edge(monitors, mon_idx, DockSide::Right)
            && (edge_x - (mon.work_x + mon.work_width)).abs() <= 6.0
        {
            return false;
        }
        // Must have vertical room to stay visible on screen
        if win.bottom() < mon.work_y + 40.0 * scale || win.y > mon.work_y + mon.work_height - 20.0 * scale {
            return false;
        }
    }
    true
}

/// Returns `true` if `external_windows[index]` has a genuinely visible, unoccluded, climbable
/// vertical side edge at `sample_y` (not hidden behind a front window and not on an inter-monitor seam).
pub fn is_window_side_climbable(
    external_windows: &[ExternalWindowRect],
    index: usize,
    monitors: &[MonitorRect],
    side: DockSide,
    sample_y: f64,
    pet_size: f64,
) -> bool {
    let Some(win) = external_windows.get(index) else {
        return false;
    };
    is_window_side_geometrically_climbable(win, monitors, side, sample_y)
        && !is_window_side_occluded(external_windows, index, side, sample_y, pet_size * 0.3)
}

#[inline]
fn mantle_window_top_end_x(
    win: &ExternalWindowRect,
    side: DockSide,
    sprite_width: f64,
    pet_size: f64,
    scale: f64,
) -> f64 {
    let corner_pad = (sprite_width * 0.45).max(28.0) * scale;
    let min_x = win.x + corner_pad - pet_size * 0.5;
    let max_x = (win.right() - corner_pad - pet_size * 0.5).max(min_x);
    match side {
        DockSide::Left => (win.x + (corner_pad + 8.0 * scale) - pet_size * 0.5).clamp(min_x, max_x),
        DockSide::Right => (win.right() - (corner_pad + 8.0 * scale) - pet_size * 0.5).clamp(min_x, max_x),
    }
}

fn is_approach_x_reachable_on_floor(
    monitors: &[MonitorRect],
    approach_x: f64,
    edge_x: f64,
    sample_y: f64,
    pet_size: f64,
    scale: f64,
) -> bool {
    let Some(mon_idx) = find_nearest_monitor_index(monitors, edge_x, sample_y) else {
        return true;
    };
    let mon = &monitors[mon_idx];
    // Matches `step_walk_toward_x` arrival tolerance (14 logical px) when stopped at an outer edge.
    let tol = 14.0 * scale;
    if approach_x < mon.work_x - tol
        && !has_horizontal_neighbor(monitors, mon_idx, DockSide::Left)
    {
        return false;
    }
    let max_x = (mon.work_x + mon.work_width - pet_size).max(mon.work_x);
    if approach_x > max_x + tol
        && !has_horizontal_neighbor(monitors, mon_idx, DockSide::Right)
    {
        return false;
    }
    true
}

fn find_window_index_by_key_or_origin(
    external_windows: &[ExternalWindowRect],
    target: &ExternalWindowRect,
    pos_tol: f64,
) -> Option<usize> {
    if target.window_key != 0 {
        external_windows
            .iter()
            .position(|w| w.window_key == target.window_key)
    } else {
        external_windows
            .iter()
            .position(|w| (w.x - target.x).abs() <= pos_tol && (w.y - target.y).abs() <= pos_tol)
    }
}

fn is_window_side_climb_path_clear(
    external_windows: &[ExternalWindowRect],
    index: usize,
    side: DockSide,
    start_body_y: f64,
    pet_size: f64,
    scale: f64,
) -> bool {
    let Some(win) = external_windows.get(index) else {
        return false;
    };
    let edge_x = match side {
        DockSide::Left => win.x,
        DockSide::Right => win.right(),
    };
    let inward_x = match side {
        DockSide::Left => (win.x + 4.0).min(win.right()),
        DockSide::Right => (win.right() - 4.0).max(win.x),
    };
    let min_y_edge = (win.y + 4.0).min(win.bottom());
    let max_y_edge = (win.bottom() - 4.0).max(min_y_edge);
    let min_body_y = win.y - pet_size + 18.0 * scale;
    let max_body_y = (win.bottom() - pet_size * 0.45).max(min_body_y);
    let clamped_start = start_body_y.clamp(min_body_y, max_body_y);
    let low_y = (min_body_y + pet_size * 0.5).clamp(min_y_edge, max_y_edge);
    let high_y = (clamped_start + pet_size * 0.5).clamp(low_y, max_y_edge);

    !external_windows[..index].iter().any(|front| {
        let covers_x = (edge_x >= front.x - 2.0 && edge_x <= front.right() + 2.0)
            || (inward_x >= front.x - 2.0 && inward_x <= front.right() + 2.0);
        covers_x && front.bottom() + 2.0 >= low_y && front.y - 2.0 <= high_y
    })
}

fn can_mantle_window_top_from_side(
    external_windows: &[ExternalWindowRect],
    index: usize,
    monitors: &[MonitorRect],
    side: DockSide,
    sprite_width: f64,
    pet_size: f64,
    scale: f64,
) -> bool {
    let Some(win) = external_windows.get(index) else {
        return false;
    };
    if !is_window_perchable(monitors, win) {
        return false;
    }
    let end_x = mantle_window_top_end_x(win, side, sprite_width, pet_size, scale);
    let end_cx = end_x + pet_size * 0.5;
    !is_window_top_occluded(external_windows, index, end_cx, win.y)
}

fn window_side_climb_tier(
    external_windows: &[ExternalWindowRect],
    index: usize,
    monitors: &[MonitorRect],
    side: DockSide,
    start_body_y: f64,
    sprite_width: f64,
    pet_size: f64,
    scale: f64,
) -> u8 {
    let path_clear = is_window_side_climb_path_clear(
        external_windows,
        index,
        side,
        start_body_y,
        pet_size,
        scale,
    );
    let can_perch = can_mantle_window_top_from_side(
        external_windows,
        index,
        monitors,
        side,
        sprite_width,
        pet_size,
        scale,
    );
    match (path_clear, can_perch) {
        (true, true) => 0,
        (true, false) => 1,
        (false, true) => 2,
        (false, false) => 3,
    }
}

#[inline]
fn is_window_vertically_reachable_for_climb(
    body: &PetBody,
    win: &ExternalWindowRect,
    scale: f64,
) -> bool {
    let cy = body.center_y();
    let feet_y = body.feet_y();
    feet_y >= win.y + 16.0 * scale
        && cy >= win.y - 8.0 * scale
        && cy <= win.bottom() + 8.0 * scale
}

/// Compute release velocity `(vx, vy)` from recent drag position samples (~90ms window),
/// properly scaled for HiDPI displays.
pub fn compute_release_velocity_scaled(samples: &[(f64, f64, Instant)], scale: f64) -> (f64, f64) {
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

    let s = sanitize_scale(scale);
    let vx = ((last_x - base.0) / dt).clamp(-PET_MAX_THROW_VX * s, PET_MAX_THROW_VX * s);
    let vy = ((last_y - base.1) / dt).clamp(-PET_MAX_THROW_UP_VY * s, PET_MAX_THROW_DOWN_VY * s);
    (vx, vy)
}

/// Compute release velocity `(vx, vy)` from recent drag position samples (~90ms window).
pub fn compute_release_velocity(samples: &[(f64, f64, Instant)]) -> (f64, f64) {
    compute_release_velocity_scaled(samples, 1.0)
}

/// Update damped pendulum swing physics during dragging.
/// `accel_x_logical` is horizontal cursor acceleration in logical px/s².
pub fn step_drag_pendulum(body: &mut PetBody, accel_x_logical: f64, dt: f64) {
    step_drag_pendulum_with_velocity(body, 0.0, accel_x_logical, dt);
}

/// Update damped pendulum swing physics during dragging with both velocity air-drag
/// and acceleration inertia (all inputs in logical px/s and px/s²).
pub fn step_drag_pendulum_with_velocity(
    body: &mut PetBody,
    vx_logical: f64,
    accel_x_logical: f64,
    dt: f64,
) {
    let dt = dt.clamp(0.001, 0.05);
    let driven_accel = accel_x_logical.clamp(-2600.0, 2600.0);
    let driven_vel = vx_logical.clamp(-1400.0, 1400.0);
    let k_spring = 48.0;
    let c_damp = 6.8;
    // Physical pendulum drive: -(a_x / L) * (180 / pi) with L ≈ 125 px, plus gentle aerodynamic drag
    let k_drive_accel = 0.44;
    let k_drive_vel = 0.24;
    let alpha = -k_spring * body.drag_tilt_deg
        - c_damp * body.drag_tilt_vel
        - k_drive_accel * driven_accel
        - k_drive_vel * driven_vel;
    body.drag_tilt_vel = (body.drag_tilt_vel + alpha * dt).clamp(-540.0, 540.0);
    body.drag_tilt_deg = (body.drag_tilt_deg + body.drag_tilt_vel * dt).clamp(-28.0, 28.0);
}

/// Advance one airborne gravity/bounce/landing physics step across arbitrary multi-monitor layouts.
/// Returns `true` once the pet has landed on a visible window top edge or monitor floor.
pub fn step_air(
    body: &mut PetBody,
    dt: f64,
    monitors: &[MonitorRect],
    external_windows: &[ExternalWindowRect],
) -> bool {
    let dt = dt.clamp(0.001, 0.05);
    let scale = body_scale(body, monitors);
    body.sync_scale_preserving_feet_keep_velocity(scale);
    let pet_size = body.effective_window_size();
    let prev_cx = body.x + pet_size * 0.5;
    let prev_cy = body.y + pet_size * 0.5;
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

    // Bounce ONLY off true desktop outer walls (never inter-monitor seams, horizontal or vertical!)
    if let Some(cur_idx) = find_nearest_monitor_index(monitors, prev_cx, prev_cy) {
        let cur_mon = &monitors[cur_idx];
        let next_mid_y = next_y + pet_size * 0.5;
        let g = PET_GRAVITY * scale;
        let pad = 6.0 * scale;
        let can_cross_seam = |side: DockSide| -> bool {
            if find_horizontal_neighbor_at_y(monitors, cur_idx, side, next_mid_y).is_some()
                || find_containing_monitor(monitors, next_x + pet_size * 0.5, next_mid_y).is_some()
            {
                return true;
            }
            let Some(n_idx) = find_horizontal_neighbor(monitors, cur_idx, side) else {
                return false;
            };
            let n_mon = &monitors[n_idx];
            if next_mid_y >= n_mon.y - pad && next_mid_y <= n_mon.bottom() + pad {
                return true;
            }
            // Entering `cur_mon` from this horizontal neighbor -> never bounce/snap against entry seam
            let entering_from_neighbor = match side {
                DockSide::Left => body.vx > 0.0,
                DockSide::Right => body.vx < 0.0,
            };
            if entering_from_neighbor {
                return true;
            }
            // Rising from below a higher neighbor: allow crossing if ballistic apex reaches into it
            if body.vy < 0.0 && next_mid_y > n_mon.bottom() + pad {
                let apex_y = next_mid_y - (body.vy * body.vy) / (2.0 * g);
                return apex_y <= n_mon.bottom() + pad;
            }
            // Descending from above a lower-offset neighbor: allow crossing into its vertical span
            if body.vy >= 0.0 && next_mid_y < n_mon.y - pad {
                return true;
            }
            false
        };
        let has_left = can_cross_seam(DockSide::Left);
        let has_right = can_cross_seam(DockSide::Right);

        if next_x < cur_mon.work_x && !has_left {
            next_x = cur_mon.work_x;
            body.vx = body.vx.abs() * 0.55;
            body.facing = PetFacing::Right;
        } else if next_x + pet_size > cur_mon.work_x + cur_mon.work_width && !has_right {
            next_x = (cur_mon.work_x + cur_mon.work_width - pet_size).max(cur_mon.work_x);
            body.vx = -body.vx.abs() * 0.55;
            body.facing = PetFacing::Left;
        }
    }

    let cx = next_x + pet_size * 0.5;
    let next_cy = next_y + pet_size * 0.5;
    let next_feet = next_y + pet_size;

    // Ceiling clamp ONLY when there is no monitor directly above `cx`
    if let Some(mon_idx) = find_nearest_monitor_index(monitors, cx, next_cy) {
        let mon = &monitors[mon_idx];
        let mon_scale = sanitize_scale(mon.scale_factor);
        let mon_pet_size = body.window_size * mon_scale;
        let has_above = find_neighbor_above(monitors, mon_idx, cx).is_some();
        if !has_above {
            let min_y = mon.work_y - (mon_pet_size - 28.0 * mon_scale);
            if next_y < min_y {
                next_y = min_y;
                if body.vy < 0.0 {
                    body.vy = body.vy.abs() * 0.25;
                }
            }
        }
    }

    // Check landing on visible unoccluded window top edge when descending
    if body.vy >= 0.0 {
        for (idx, win) in external_windows.iter().enumerate() {
            if !is_window_perchable(monitors, win) {
                continue;
            }
            let win_scale = monitor_scale_at(monitors, cx, win.y);
            let win_pet_size = body.window_size * win_scale;
            let edge_margin = (body.sprite_width * 0.32).max(20.0) * win_scale;
            if cx < win.x + edge_margin || cx > win.right() - edge_margin {
                continue;
            }
            if prev_feet <= win.y + 18.0 * win_scale && next_feet >= win.y {
                if is_window_top_occluded(external_windows, idx, cx, win.y) {
                    continue;
                }
                let impact = ((body.vy / win_scale) / 900.0).clamp(0.15, 1.0);
                body.current_scale = win_scale;
                body.x = cx - win_pet_size * 0.5;
                body.y = win.y - win_pet_size;
                body.vx = 0.0;
                body.vy = 0.0;
                body.landing_impact = impact;
                body.surface = PetSurface::WindowTop;
                body.anchored_window = Some(*win);
                body.screen_edge_climb = None;
                body.mantle = None;
                body.pose = "sit".to_string();
                body.anim = "land".to_string();
                return true;
            }
        }
    }

    // Check landing on monitor work-area floor (skipping seams where another monitor lies below!)
    if body.vy >= 0.0 {
        if let Some(mon_idx) = find_nearest_monitor_index(monitors, cx, next_cy.max(prev_feet - 8.0 * scale)) {
            let mon = &monitors[mon_idx];
            let has_below = find_neighbor_below(monitors, mon_idx, cx).is_some();
            if !has_below {
                let mon_scale = sanitize_scale(mon.scale_factor);
                let mon_pet_size = body.window_size * mon_scale;
                let floor_y = mon.work_y + mon.work_height;
                if next_feet >= floor_y {
                    let impact = ((body.vy / mon_scale) / 900.0).clamp(0.15, 1.0);
                    body.current_scale = mon_scale;
                    let mut final_x = cx - mon_pet_size * 0.5;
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
                    body.x = final_x;
                    body.y = floor_y - mon_pet_size;
                    body.vx = 0.0;
                    body.vy = 0.0;
                    body.landing_impact = impact;
                    body.surface = PetSurface::Floor;
                    body.anchored_window = None;
                    body.screen_edge_climb = None;
                    body.mantle = None;
                    body.pose = "sit".to_string();
                    body.anim = "land".to_string();
                    return true;
                }
            }
        }
    }

    // Sync scale seamlessly if pet crossed into a different-DPI monitor mid-flight
    if let Some(new_idx) = find_containing_monitor(monitors, cx, next_y + pet_size * 0.5) {
        let new_scale = sanitize_scale(monitors[new_idx].scale_factor);
        body.x = next_x;
        body.y = next_y;
        body.sync_scale_preserving_feet_keep_velocity(new_scale);
    } else {
        body.x = next_x;
        body.y = next_y;
    }

    body.surface = PetSurface::Air;
    body.anchored_window = None;
    body.screen_edge_climb = None;
    body.mantle = None;
    body.pose = "fall".to_string();
    body.anim = "fall".to_string();
    false
}

/// Optional Shimeji-style mid-air wall catch when descending gently beside a visible edge well above floor.
pub fn try_air_wall_catch(
    body: &mut PetBody,
    monitors: &[MonitorRect],
    external_windows: &[ExternalWindowRect],
) -> bool {
    if body.surface != PetSurface::Air {
        return false;
    }
    let scale = body_scale(body, monitors);
    if body.vy <= 40.0 * scale || body.vy > 520.0 * scale || body.vx.abs() > 420.0 * scale {
        return false;
    }
    let size = body.effective_window_size();
    let cx = body.x + size * 0.5;
    let feet = body.y + size;
    if let Some(mon_idx) = find_nearest_monitor_index(monitors, cx, body.center_y()) {
        let floor_y = monitors[mon_idx].work_y + monitors[mon_idx].work_height;
        if feet >= floor_y - 110.0 * scale {
            return false;
        }
    }
    try_attach_window_climb(body, monitors, external_windows, 22.0, true)
        || try_attach_screen_edge_climb_within(body, monitors, 18.0)
}

/// Solve ballistic launch velocity `(vx, vy)` to arc smoothly from current feet to `(target_cx, target_feet)`.
pub fn compute_jump_to_point(
    body: &PetBody,
    target_cx: f64,
    target_feet: f64,
    monitors: &[MonitorRect],
) -> Option<(f64, f64)> {
    let start_scale = body_scale(body, monitors);
    let start_pet_size = body.window_size * start_scale;
    let start_cx = body.x + start_pet_size * 0.5;
    let start_feet = body.y + start_pet_size;
    let target_scale = monitor_scale_at(monitors, target_cx, target_feet);
    let dx = target_cx - start_cx;

    let start_min_apex_feet =
        find_nearest_monitor_index(monitors, start_cx, start_feet - 8.0 * start_scale)
            .filter(|&i| find_neighbor_above(monitors, i, start_cx).is_none())
            .map(|i| monitors[i].work_y + 30.0 * start_scale);
    let target_min_apex_feet = find_nearest_monitor_index(monitors, target_cx, target_feet)
        .filter(|&i| find_neighbor_above(monitors, i, target_cx).is_none())
        .map(|i| monitors[i].work_y + 30.0 * target_scale);
    let min_apex_feet = match (start_min_apex_feet, target_min_apex_feet) {
        (Some(a), Some(b)) => a.max(b),
        (Some(a), None) => a,
        (None, Some(b)) => b,
        (None, None) => 30.0 * target_scale,
    };

    let g = PET_GRAVITY * start_scale;
    let highest_feet = start_feet.min(target_feet);
    let mut rise = (82.0 * start_scale + dx.abs() * 0.12)
        .clamp(68.0 * start_scale, 220.0 * start_scale);
    let drag_k = -60.0 * 0.992_f64.ln();
    let max_jump_up_vy = 2800.0_f64 * start_scale;
    let max_jump_vx = 2200.0_f64 * start_scale;
    let max_h_up = (max_jump_up_vy * max_jump_up_vy) / (2.0 * g);

    let solve = |arc_rise: f64| -> (f64, f64) {
        let desired_apex = (highest_feet - arc_rise).max(min_apex_feet);
        let apex_feet = desired_apex.min(target_feet - 18.0 * target_scale);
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

    if !vx.is_finite() || !vy.is_finite() || vx.abs() > max_jump_vx {
        return None;
    }

    Some((vx, vy.clamp(-max_jump_up_vy, -180.0 * start_scale)))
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
    compute_jump_to_point(body, target.x + target.width * 0.5, target.y, monitors)
}

/// Verify that a perched or climbing pet's underlying window or screen outer edge still exists
/// and remains visible (unoccluded). Tracks both ZMemo and third-party window movement by `window_key`.
/// Returns `true` if the support vanished or became occluded and the pet transitioned to `Air`.
pub fn validate_supporting_surface(
    body: &mut PetBody,
    monitors: &[MonitorRect],
    external_windows: &[ExternalWindowRect],
) -> bool {
    let scale = body_scale(body, monitors);
    let pet_size = body.effective_window_size();

    match body.surface {
        PetSurface::WindowTop => {
            // 1. Track anchored window smoothly by stable `window_key` (ZMemo OR third-party)
            if let Some(prev) = body.anchored_window {
                if prev.window_key != 0 {
                    if let Some((idx, win)) = external_windows
                        .iter()
                        .enumerate()
                        .find(|(_, w)| w.window_key == prev.window_key)
                    {
                        if is_window_perchable(monitors, win) {
                            let dx = win.x - prev.x;
                            let dy = win.y - prev.y;
                            let prev_scale = sanitize_scale(body.current_scale);
                            let prev_size = body.effective_window_size();
                            let shifted_x = body.x + dx;
                            let shifted_cx = shifted_x + prev_size * 0.5;
                            let sample_x = shifted_cx.clamp(win.x, win.right());
                            let win_scale = monitor_scale_at(monitors, sample_x, win.y);
                            let win_pet_size = body.window_size * win_scale;
                            // If window teleported absurdly far in one poll (> 320px), drop instead of warping
                            if dx.hypot(dy) <= 320.0 * prev_scale.max(win_scale) {
                                let edge_pad = 20.0 * win_scale;
                                let mut min_x = win.x + edge_pad - win_pet_size * 0.5;
                                let mut max_x =
                                    (win.right() - edge_pad - win_pet_size * 0.5).max(min_x);
                                if let Some((vis_left, vis_right)) =
                                    visible_monitor_x_span_for_y(monitors, sample_x, win.y)
                                {
                                    let vis_min_x = vis_left;
                                    let vis_max_x = (vis_right - win_pet_size).max(vis_min_x);
                                    if vis_min_x <= max_x && vis_max_x >= min_x {
                                        min_x = min_x.max(vis_min_x);
                                        max_x = max_x.min(vis_max_x).max(min_x);
                                    }
                                }
                                let next_x = (shifted_cx - win_pet_size * 0.5).clamp(min_x, max_x);
                                let next_cx = next_x + win_pet_size * 0.5;
                                if !is_window_top_occluded(external_windows, idx, next_cx, win.y) {
                                    body.x = shifted_x;
                                    body.y = win.y - prev_size;
                                    body.sync_scale_preserving_feet(win_scale);
                                    body.x = body.x.clamp(min_x, max_x);
                                    body.y = win.y - win_pet_size;
                                    body.anchored_window = Some(*win);
                                    return false;
                                }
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
                let win_pet_size = body.window_size * win_scale;
                if (win.y - feet_y).abs() <= 20.0 * win_scale
                    && cx >= win.x + 16.0 * win_scale
                    && cx <= win.right() - 16.0 * win_scale
                    && !is_window_top_occluded(external_windows, idx, cx, win.y)
                {
                    body.sync_scale_preserving_feet(win_scale);
                    body.anchored_window = Some(*win);
                    body.y = win.y - win_pet_size;
                    return false;
                }
            }
            drop_to_air(body, scale);
            true
        }
        PetSurface::ClimbLeft | PetSurface::ClimbRight => {
            if let Some(edge) = body.screen_edge_climb {
                let expected_surface = match edge.side {
                    DockSide::Left => PetSurface::ClimbLeft,
                    DockSide::Right => PetSurface::ClimbRight,
                };
                if body.surface == expected_surface
                    && is_outer_edge(monitors, edge.monitor_index, edge.side)
                {
                    if let Some(mon) = monitors.get(edge.monitor_index) {
                        let mon_scale = sanitize_scale(mon.scale_factor);
                        let mon_pet_size = body.window_size * mon_scale;
                        let expected_x = match edge.side {
                            DockSide::Left => mon.work_x,
                            DockSide::Right => {
                                (mon.work_x + mon.work_width - mon_pet_size).max(mon.work_x)
                            }
                        };
                        let tol = 48.0 * scale.max(mon_scale);
                        let within_y = body.y + mon_pet_size >= mon.work_y - tol
                            && body.y <= mon.work_y + mon.work_height + tol;
                        if (body.x - expected_x).abs() <= tol && within_y {
                            body.sync_scale_preserving_feet(mon_scale);
                            body.x = expected_x;
                            return false;
                        }
                    }
                }
                drop_to_air(body, scale);
                return true;
            }

            match validate_window_climb_support(body, monitors, external_windows) {
                ClimbSupportCheck::Supported => {
                    body.climb_occluded_secs = 0.0;
                    false
                }
                ClimbSupportCheck::Occluded | ClimbSupportCheck::Lost => {
                    drop_to_air(body, scale);
                    true
                }
            }
        }
        _ => false,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ClimbSupportCheck {
    Supported,
    Occluded,
    Lost,
}

fn validate_window_climb_support(
    body: &mut PetBody,
    monitors: &[MonitorRect],
    external_windows: &[ExternalWindowRect],
) -> ClimbSupportCheck {
    let scale = body_scale(body, monitors);
    let pet_size = body.effective_window_size();
    let side = match body.surface {
        PetSurface::ClimbLeft => DockSide::Left,
        PetSurface::ClimbRight => DockSide::Right,
        _ => return ClimbSupportCheck::Lost,
    };

    // 1. Track anchored climbing window by stable `window_key`
    if let Some(prev) = body.anchored_window {
        if prev.window_key != 0 {
            if let Some((idx, win)) = external_windows
                .iter()
                .enumerate()
                .find(|(_, w)| w.window_key == prev.window_key)
            {
                let dx = win.x - prev.x;
                let dy = win.y - prev.y;
                let sample_x = body.center_x().clamp(win.x, win.right());
                let win_scale = monitor_scale_at(monitors, sample_x, win.y);
                let win_pet_size = body.window_size * win_scale;
                let candidate_y = body.y + dy;
                let sample_y = candidate_y + win_pet_size * 0.5;
                if dx.hypot(dy) <= 180.0 * scale.max(win_scale)
                    && candidate_y + win_pet_size >= win.y - 16.0 * win_scale
                    && candidate_y <= win.bottom() + 16.0 * win_scale
                    && is_window_side_geometrically_climbable(win, monitors, side, sample_y)
                {
                    body.y = candidate_y;
                    body.sync_scale_preserving_feet(win_scale);
                    body.anchored_window = Some(*win);
                    body.x = window_climb_x(win, side, win_pet_size, win_scale);
                    if !is_window_side_occluded(
                        external_windows,
                        idx,
                        side,
                        body.y + win_pet_size * 0.5,
                        win_pet_size * 0.3,
                    ) {
                        return ClimbSupportCheck::Supported;
                    }
                    return ClimbSupportCheck::Occluded;
                }
            }
            // Keyed window disappeared or became non-climbable -> detach immediately instead of latching onto another window!
            return ClimbSupportCheck::Lost;
        }
    }

    // 2. Fallback geometry match for unkeyed anchors only
    let grip_x = match side {
        DockSide::Left => body.x + pet_size - CLIMB_GRIP_INSET * scale,
        DockSide::Right => body.x + CLIMB_GRIP_INSET * scale,
    };
    let sample_y = body.y + pet_size * 0.5;
    let feet_y = body.y + pet_size;
    let mut saw_occluded_unkeyed = false;
    for (idx, win) in external_windows.iter().enumerate() {
        let edge_x = match side {
            DockSide::Left => win.x,
            DockSide::Right => win.right(),
        };
        if (edge_x - grip_x).abs() <= 24.0 * scale
            && feet_y >= win.y - 16.0 * scale
            && body.y <= win.bottom() + 20.0 * scale
            && is_window_side_geometrically_climbable(win, monitors, side, sample_y)
        {
            if !is_window_side_occluded(external_windows, idx, side, sample_y, pet_size * 0.3) {
                let sample_x = body.center_x().clamp(win.x, win.right());
                let win_scale = monitor_scale_at(monitors, sample_x, win.y);
                let win_pet_size = body.window_size * win_scale;
                body.sync_scale_preserving_feet(win_scale);
                body.anchored_window = Some(*win);
                body.x = window_climb_x(win, side, win_pet_size, win_scale);
                return ClimbSupportCheck::Supported;
            }
            saw_occluded_unkeyed = true;
        }
    }
    if saw_occluded_unkeyed {
        ClimbSupportCheck::Occluded
    } else {
        ClimbSupportCheck::Lost
    }
}

fn drop_to_air(body: &mut PetBody, scale: f64) {
    body.surface = PetSurface::Air;
    body.anchored_window = None;
    body.screen_edge_climb = None;
    body.climb_occluded_secs = 0.0;
    body.mantle = None;
    body.vy = 40.0 * scale;
    body.pose = "fall".to_string();
    body.anim = "fall".to_string();
}

#[inline]
fn window_climb_x(win: &ExternalWindowRect, side: DockSide, pet_size: f64, scale: f64) -> f64 {
    match side {
        DockSide::Left => win.x - pet_size + CLIMB_GRIP_INSET * scale,
        DockSide::Right => win.right() - CLIMB_GRIP_INSET * scale,
    }
}

/// Walk smoothly along monitor floors with acceleration/deceleration and jump/drop arcs across
/// uneven monitor floors (NEVER teleports vertically!).
/// Returns `true` if the pet hit an outer desktop edge (reversing direction) or launched into `Air`.
pub fn step_floor_walk_with_braking(
    body: &mut PetBody,
    dt: f64,
    monitors: &[MonitorRect],
    braking: bool,
) -> bool {
    let dt = dt.clamp(0.001, 0.05);
    let cur_scale = body_scale(body, monitors);
    body.sync_scale_preserving_feet(cur_scale);
    let cur_pet_size = body.effective_window_size();
    let dir = match body.facing {
        PetFacing::Left => -1.0,
        PetFacing::Right => 1.0,
    };

    // Smooth ease-in acceleration & ease-out braking
    let target_vx = if braking {
        0.0
    } else {
        dir * PET_WALK_SPEED * cur_scale
    };
    let max_dv = PET_WALK_ACCEL * cur_scale * dt;
    let dv = target_vx - body.vx;
    if dv.abs() <= max_dv {
        body.vx = target_vx;
    } else {
        body.vx += dv.signum() * max_dv;
    }

    if braking && body.vx.abs() < 3.0 * cur_scale {
        body.vx = 0.0;
        body.pose = "stand".to_string();
        body.anim = "none".to_string();
        return false;
    }

    let cur_cx = body.x + cur_pet_size * 0.5;
    let cur_feet = body.y + cur_pet_size;
    let next_x = body.x + body.vx * dt;
    let next_cx = next_x + cur_pet_size * 0.5;

    let Some(cur_idx) = find_nearest_monitor_index(monitors, cur_cx, cur_feet - 12.0 * cur_scale) else {
        return true;
    };
    let cur_mon = &monitors[cur_idx];
    let walk_side = if dir < 0.0 {
        DockSide::Left
    } else {
        DockSide::Right
    };
    let neighbor_idx = find_horizontal_neighbor(monitors, cur_idx, walk_side);

    // 1. No neighbor monitor on this side -> outer desktop edge turnaround
    if neighbor_idx.is_none() {
        if dir < 0.0 && next_x <= cur_mon.work_x {
            body.x = cur_mon.work_x;
            body.vx = 0.0;
            body.facing = PetFacing::Right;
            body.pose = "walk".to_string();
            body.anim = "walk".to_string();
            return true;
        }
        if dir > 0.0 && next_x + cur_pet_size >= cur_mon.work_x + cur_mon.work_width {
            body.x = (cur_mon.work_x + cur_mon.work_width - cur_pet_size).max(cur_mon.work_x);
            body.vx = 0.0;
            body.facing = PetFacing::Left;
            body.pose = "walk".to_string();
            body.anim = "walk".to_string();
            return true;
        }
    }

    // 2. Neighbor monitor exists -> check floor height difference BEFORE crossing seam!
    if let Some(n_idx) = neighbor_idx {
        let next_mon = &monitors[n_idx];
        let next_scale = sanitize_scale(next_mon.scale_factor);
        let next_floor = next_mon.work_y + next_mon.work_height;
        let floor_diff = next_floor - cur_feet; // negative => next floor is HIGHER; positive => LOWER

        // 2a. Next floor is HIGHER by > 4px -> launch parabolic jump-up arc near seam!
        if floor_diff < -4.0 * cur_scale {
            let seam_x = match walk_side {
                DockSide::Left => cur_mon.x,
                DockSide::Right => cur_mon.right(),
            };
            let dist_to_seam = (next_cx - seam_x).abs();
            let approaching_seam = match walk_side {
                DockSide::Left => next_cx <= seam_x + 44.0 * cur_scale,
                DockSide::Right => next_cx >= seam_x - 44.0 * cur_scale,
            };
            if approaching_seam || dist_to_seam <= 44.0 * cur_scale {
                let step_height = cur_feet - next_floor;
                if step_height <= 520.0 * cur_scale {
                    let next_pet_size = body.window_size * next_scale;
                    let target_cx = match walk_side {
                        DockSide::Left => {
                            (next_mon.right() - next_pet_size * 0.5 - 24.0 * next_scale)
                                .max(next_mon.work_x + next_pet_size * 0.5)
                        }
                        DockSide::Right => {
                            (next_mon.x + next_pet_size * 0.5 + 24.0 * next_scale)
                                .min(next_mon.work_x + next_mon.work_width - next_pet_size * 0.5)
                        }
                    };
                    if let Some((jvx, jvy)) =
                        compute_jump_to_point(body, target_cx, next_floor, monitors)
                    {
                        body.vx = jvx;
                        body.vy = jvy;
                        body.surface = PetSurface::Air;
                        body.anchored_window = None;
                        body.screen_edge_climb = None;
                        body.pose = "happy".to_string();
                        body.anim = "hop".to_string();
                        return true;
                    }
                }
                // Step unreachable (> 520px) -> turn around cleanly instead of teleporting
                body.vx = 0.0;
                body.facing = body.facing.flipped();
                return true;
            }
        }

        // 2b. Check if pet center actually stepped across the seam onto `next_mon`
        let crossed_seam = match walk_side {
            DockSide::Left => next_cx < cur_mon.x,
            DockSide::Right => next_cx > cur_mon.right(),
        };
        if crossed_seam {
            body.x = next_x;
            body.sync_scale_preserving_feet(next_scale);
            let new_size = body.effective_window_size();
            let post_feet = body.y + new_size;
            if next_floor > post_feet + 4.0 * next_scale {
                // Next floor is LOWER -> launch smooth step-off/drop arc (NEVER teleport!)
                body.vx = dir * body.vx.abs().max(95.0 * next_scale);
                body.vy = if next_floor - post_feet > 40.0 * next_scale {
                    -105.0 * next_scale
                } else {
                    -45.0 * next_scale
                };
                body.surface = PetSurface::Air;
                body.anchored_window = None;
                body.screen_edge_climb = None;
                body.pose = "fall".to_string();
                body.anim = "fall".to_string();
                return true;
            }
            // Aligned floor (<= 4px tolerance) -> smooth glide onto next monitor floor
            body.y = next_floor - new_size;
            body.surface = PetSurface::Floor;
            body.pose = "walk".to_string();
            body.anim = "walk".to_string();
            return false;
        }
    }

    // 3. Normal walking step on current monitor
    body.x = next_x;
    let target_floor = cur_mon.work_y + cur_mon.work_height;
    let cur_diff = target_floor - (body.y + cur_pet_size);
    if cur_diff > 4.0 * cur_scale {
        body.surface = PetSurface::Air;
        body.vy = 20.0 * cur_scale;
        body.pose = "fall".to_string();
        body.anim = "fall".to_string();
        return true;
    } else if cur_diff.abs() <= 4.0 * cur_scale {
        body.y = target_floor - cur_pet_size;
    }
    body.surface = PetSurface::Floor;
    body.pose = "walk".to_string();
    body.anim = "walk".to_string();
    false
}

/// Walk smoothly along monitor floors, seamlessly crossing inter-monitor seams.
pub fn step_floor_walk(body: &mut PetBody, dt: f64, monitors: &[MonitorRect]) -> bool {
    step_floor_walk_with_braking(body, dt, monitors, false)
}

/// Walk strictly inside the monitor's bottom floor strip `[min_x, max_x]`.
/// Never climbs walls, never crosses to another monitor, and smoothly walks back inside
/// `[min_x, max_x]` if currently outside (e.g. right after strip settings changed).
/// Returns `true` if the pet reached a strip boundary and reversed direction.
pub fn step_bottom_strip_walk_with_braking(
    body: &mut PetBody,
    dt: f64,
    monitors: &[MonitorRect],
    width_pct: i32,
    align: PetStripAlign,
    braking: bool,
) -> bool {
    let dt = dt.clamp(0.001, 0.05);
    let cur_scale = body_scale(body, monitors);
    body.sync_scale_preserving_feet(cur_scale);
    let cur_pet_size = body.effective_window_size();

    let cur_cx = body.x + cur_pet_size * 0.5;
    let cur_feet = body.y + cur_pet_size;
    let Some(cur_idx) = find_nearest_monitor_index(monitors, cur_cx, cur_feet - 12.0 * cur_scale) else {
        return true;
    };
    let cur_mon = &monitors[cur_idx];
    let (min_x, max_x) = compute_bottom_strip_x_bounds(cur_mon, cur_pet_size, width_pct, align);
    let floor_top_y = (cur_mon.work_y + cur_mon.work_height - cur_pet_size).max(cur_mon.work_y);

    // If currently outside strip bounds, face inward and walk smoothly back inside (zero teleport).
    let outside_left = body.x < min_x - 1.0;
    let outside_right = body.x > max_x + 1.0;
    if outside_left {
        body.facing = PetFacing::Right;
    } else if outside_right {
        body.facing = PetFacing::Left;
    }

    let dir = match body.facing {
        PetFacing::Left => -1.0,
        PetFacing::Right => 1.0,
    };

    let target_vx = if braking && !outside_left && !outside_right {
        0.0
    } else {
        dir * PET_WALK_SPEED * cur_scale
    };
    let max_dv = PET_WALK_ACCEL * cur_scale * dt;
    let dv = target_vx - body.vx;
    if dv.abs() <= max_dv {
        body.vx = target_vx;
    } else {
        body.vx += dv.signum() * max_dv;
    }

    if braking && !outside_left && !outside_right && body.vx.abs() < 3.0 * cur_scale {
        body.vx = 0.0;
        body.y = floor_top_y;
        body.surface = PetSurface::Floor;
        body.pose = "stand".to_string();
        body.anim = "none".to_string();
        return false;
    }

    let next_x = body.x + body.vx * dt;
    body.y = floor_top_y;
    body.surface = PetSurface::Floor;
    body.anchored_window = None;
    body.screen_edge_climb = None;

    if !outside_left && dir < 0.0 && next_x <= min_x {
        body.x = min_x;
        body.vx = 0.0;
        body.facing = PetFacing::Right;
        body.pose = "walk".to_string();
        body.anim = "walk".to_string();
        return true;
    }
    if !outside_right && dir > 0.0 && next_x >= max_x {
        body.x = max_x;
        body.vx = 0.0;
        body.facing = PetFacing::Left;
        body.pose = "walk".to_string();
        body.anim = "walk".to_string();
        return true;
    }

    body.x = if outside_left {
        next_x.min(min_x)
    } else if outside_right {
        next_x.max(max_x)
    } else {
        next_x.clamp(min_x, max_x)
    };
    body.pose = "walk".to_string();
    body.anim = "walk".to_string();
    false
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WalkTowardStatus {
    Walking,
    Arrived,
    Blocked,
}

/// Walk smoothly along the floor toward a horizontal target `target_x` (e.g. before climbing a visible edge).
pub fn step_walk_toward_x(
    body: &mut PetBody,
    target_x: f64,
    dt: f64,
    monitors: &[MonitorRect],
    arrival_tol_logical: f64,
) -> WalkTowardStatus {
    let scale = body_scale(body, monitors);
    let dx = target_x - body.x;
    let tol = arrival_tol_logical.max(4.0) * scale;
    if dx.abs() <= tol {
        body.vx = 0.0;
        return WalkTowardStatus::Arrived;
    }
    let desired_facing = if dx < 0.0 {
        PetFacing::Left
    } else {
        PetFacing::Right
    };
    if body.facing != desired_facing {
        body.facing = desired_facing;
        body.vx *= 0.25;
    }
    let prev_facing = body.facing;
    let hit = step_floor_walk_with_braking(body, dt, monitors, false);
    if body.surface == PetSurface::Air {
        // Launched a jump/drop arc across uneven monitors to keep heading to target!
        return WalkTowardStatus::Walking;
    }
    let rem_dx = (target_x - body.x).abs();
    if rem_dx <= tol {
        body.vx = 0.0;
        return WalkTowardStatus::Arrived;
    }
    // Smoothly taper walking speed in the final approach without ever stalling short of `tol`
    if rem_dx < 28.0 * scale {
        let cap = (rem_dx * 2.0).max(18.0 * scale);
        body.vx = body.vx.clamp(-cap, cap);
    }
    if hit && body.facing != prev_facing {
        // Hit an outer edge before reaching target
        return WalkTowardStatus::Blocked;
    }
    WalkTowardStatus::Walking
}

/// Walk back and forth along a perched window's top edge with smooth acceleration/deceleration.
/// Returns `true` if the window vanished (falling) or pet reached a corner.
pub fn step_window_top_walk_with_braking(
    body: &mut PetBody,
    dt: f64,
    monitors: &[MonitorRect],
    external_windows: &[ExternalWindowRect],
    braking: bool,
) -> bool {
    if validate_supporting_surface(body, monitors, external_windows) {
        return true;
    }
    let Some(win) = body.anchored_window else {
        body.surface = PetSurface::Air;
        return true;
    };

    let dt = dt.clamp(0.001, 0.05);
    let sample_x = body.center_x().clamp(win.x, win.right());
    let scale = monitor_scale_at(monitors, sample_x, win.y);
    body.sync_scale_preserving_feet(scale);
    let pet_size = body.effective_window_size();
    let dir = match body.facing {
        PetFacing::Left => -1.0,
        PetFacing::Right => 1.0,
    };

    let target_vx = if braking {
        0.0
    } else {
        dir * (PET_WALK_SPEED * 0.85 * scale)
    };
    let max_dv = PET_WALK_ACCEL * scale * dt;
    let dv = target_vx - body.vx;
    if dv.abs() <= max_dv {
        body.vx = target_vx;
    } else {
        body.vx += dv.signum() * max_dv;
    }

    if braking && body.vx.abs() < 3.0 * scale {
        body.vx = 0.0;
        body.pose = "stand".to_string();
        body.anim = "none".to_string();
        return false;
    }

    let corner_pad = (body.sprite_width * 0.36).max(24.0) * scale;
    let mut min_x = win.x + corner_pad - pet_size * 0.5;
    let mut max_x = (win.right() - corner_pad - pet_size * 0.5).max(min_x);
    if let Some((vis_left, vis_right)) = visible_monitor_x_span_for_y(monitors, sample_x, win.y) {
        let vis_min_x = vis_left;
        let vis_max_x = (vis_right - pet_size).max(vis_min_x);
        if vis_min_x <= max_x && vis_max_x >= min_x {
            min_x = min_x.max(vis_min_x);
            max_x = max_x.min(vis_max_x).max(min_x);
        }
    }
    let next_x = body.x + body.vx * dt;

    body.pose = "walk".to_string();
    body.anim = "walk".to_string();
    body.y = win.y - pet_size;

    if next_x <= min_x {
        body.x = min_x;
        body.vx = 0.0;
        body.facing = PetFacing::Right;
        return true;
    }
    if next_x >= max_x {
        body.x = max_x;
        body.vx = 0.0;
        body.facing = PetFacing::Left;
        return true;
    }
    body.x = next_x;
    let post_scale = monitor_scale_at(monitors, body.center_x().clamp(win.x, win.right()), win.y);
    if (post_scale - scale).abs() > 1e-4 {
        body.sync_scale_preserving_feet(post_scale);
        body.y = win.y - body.effective_window_size();
    }
    false
}

/// Walk back and forth along a perched window's top edge.
pub fn step_window_top_walk(
    body: &mut PetBody,
    dt: f64,
    monitors: &[MonitorRect],
    external_windows: &[ExternalWindowRect],
) -> bool {
    step_window_top_walk_with_braking(body, dt, monitors, external_windows, false)
}

/// Find the nearest **visible, unoccluded** climbable window edge for walking to and climbing.
/// Prefers sides with a clear full-height climb path and a perchable, unoccluded top landing.
pub fn find_nearest_visible_window_climb_target(
    body: &PetBody,
    monitors: &[MonitorRect],
    external_windows: &[ExternalWindowRect],
) -> Option<ClimbTarget> {
    let scale = body_scale(body, monitors);
    let cur_cy = body.center_y();
    let mut best: Option<(ClimbTarget, u8, f64)> = None;

    for (idx, win) in external_windows.iter().enumerate() {
        // Use the exact same vertical reachability check as actual attach so planned edges stay attachable.
        if !is_window_vertically_reachable_for_climb(body, win, scale) {
            continue;
        }
        for side in [DockSide::Left, DockSide::Right] {
            let edge_x = match side {
                DockSide::Left => win.x,
                DockSide::Right => win.right(),
            };
            let win_scale = monitor_scale_at(monitors, edge_x, cur_cy);
            let win_pet_size = body.window_size * win_scale;
            if !is_window_side_climbable(
                external_windows,
                idx,
                monitors,
                side,
                cur_cy,
                win_pet_size,
            ) {
                continue;
            }
            let approach_x = window_climb_x(win, side, win_pet_size, win_scale);
            if !is_approach_x_reachable_on_floor(
                monitors,
                approach_x,
                edge_x,
                cur_cy,
                win_pet_size,
                win_scale,
            ) {
                continue;
            }
            let tier = window_side_climb_tier(
                external_windows,
                idx,
                monitors,
                side,
                body.y,
                body.sprite_width,
                win_pet_size,
                win_scale,
            );
            let dist = (body.x - approach_x).abs();
            let better = best
                .map(|(_, best_tier, best_dist)| {
                    tier < best_tier || (tier == best_tier && dist < best_dist)
                })
                .unwrap_or(true);
            if better {
                best = Some((
                    ClimbTarget {
                        kind: ClimbTargetKind::WindowEdge { window: *win, side },
                        edge_x,
                        approach_x,
                    },
                    tier,
                    dist,
                ));
            }
        }
    }

    best.map(|(t, _, _)| t)
}

/// Find the nearest **desktop outermost** screen edge for walking to and climbing.
pub fn find_nearest_screen_outer_edge_target(
    body: &PetBody,
    monitors: &[MonitorRect],
) -> Option<ClimbTarget> {
    let cx = body.center_x();
    let cy = body.center_y();
    let cur_idx = find_nearest_monitor_index(monitors, cx, cy)?;

    let mut best: Option<(ClimbTarget, f64)> = None;
    let pick_candidate = |idx: usize, side: DockSide| -> Option<(ClimbTarget, f64)> {
        if !is_outer_edge(monitors, idx, side) {
            return None;
        }
        let mon = &monitors[idx];
        let mon_scale = sanitize_scale(mon.scale_factor);
        let mon_pet_size = body.window_size * mon_scale;
        let (edge_x, approach_x) = match side {
            DockSide::Left => (mon.work_x, mon.work_x),
            DockSide::Right => (
                mon.work_x + mon.work_width,
                (mon.work_x + mon.work_width - mon_pet_size).max(mon.work_x),
            ),
        };
        let dist = (cx - edge_x).abs();
        Some((
            ClimbTarget {
                kind: ClimbTargetKind::ScreenOuterEdge {
                    monitor_index: idx,
                    side,
                },
                edge_x,
                approach_x,
            },
            dist,
        ))
    };

    for side in [DockSide::Left, DockSide::Right] {
        if let Some(cand) = pick_candidate(cur_idx, side) {
            if best.as_ref().map(|(_, d)| cand.1 < *d).unwrap_or(true) {
                best = Some(cand);
            }
        }
    }
    if best.is_none() {
        for idx in 0..monitors.len() {
            for side in [DockSide::Left, DockSide::Right] {
                if let Some(cand) = pick_candidate(idx, side) {
                    if best.as_ref().map(|(_, d)| cand.1 < *d).unwrap_or(true) {
                        best = Some(cand);
                    }
                }
            }
        }
    }
    best.map(|(t, _)| t)
}

fn attach_body_to_window_side(
    body: &mut PetBody,
    win: ExternalWindowRect,
    side: DockSide,
    win_scale: f64,
) {
    body.sync_scale_preserving_feet(win_scale);
    let win_pet_size = body.effective_window_size();
    // Start strictly from current height (tiny safety clamp only within window span; never teleport!)
    let min_y = win.y - win_pet_size + 18.0 * win_scale;
    let max_y = (win.bottom() - win_pet_size * 0.45).max(min_y);
    body.y = body.y.clamp(min_y, max_y);
    body.vx = 0.0;
    body.vy = 0.0;
    body.climb_phase = 0.0;
    body.climb_dir = ClimbDirection::Up;
    body.climb_occluded_secs = 0.0;
    body.anchored_window = Some(win);
    body.screen_edge_climb = None;
    body.mantle = None;
    body.x = window_climb_x(&win, side, win_pet_size, win_scale);
    match side {
        DockSide::Left => {
            body.surface = PetSurface::ClimbLeft;
            body.facing = PetFacing::Right;
        }
        DockSide::Right => {
            body.surface = PetSurface::ClimbRight;
            body.facing = PetFacing::Left;
        }
    }
    body.pose = "climb".to_string();
    body.anim = "climb".to_string();
}

/// Attach the pet to an immediately adjacent, **visible, unoccluded** window vertical edge.
/// NEVER teleports across the screen: horizontal distance is strictly capped by `max_horizontal_dist`
/// (and clamped at most to `MAX_DIRECT_CLIMB_ATTACH_DIST`), and vertical position starts from current `body.y`.
pub fn try_attach_window_climb(
    body: &mut PetBody,
    monitors: &[MonitorRect],
    external_windows: &[ExternalWindowRect],
    max_horizontal_dist: f64,
    require_vertical_overlap: bool,
) -> bool {
    let cur_scale = body_scale(body, monitors);
    let cur_pet_size = body.effective_window_size();
    let cx = body.x + cur_pet_size * 0.5;
    let cy = body.y + cur_pet_size * 0.5;
    let feet_y = body.y + cur_pet_size;
    // Enforce strict proximity (plus half-window width since grip paws sit at the edge of the window)
    let clamped_dist = max_horizontal_dist.min(MAX_DIRECT_CLIMB_ATTACH_DIST);
    let eff_max_dist = clamped_dist * cur_scale;

    let mut best: Option<(ExternalWindowRect, DockSide, u8, f64)> = None;

    for (idx, win) in external_windows.iter().enumerate() {
        // Must vertically overlap the window's wall span so pet never climbs empty air above/below it
        if require_vertical_overlap {
            if !is_window_vertically_reachable_for_climb(body, win, cur_scale) {
                continue;
            }
        } else if feet_y < win.y || body.y > win.bottom() {
            continue;
        }

        for side in [DockSide::Left, DockSide::Right] {
            let edge_x = match side {
                DockSide::Left => win.x,
                DockSide::Right => win.right(),
            };
            let win_scale = monitor_scale_at(monitors, edge_x, cy);
            let win_pet_size = body.window_size * win_scale;
            if !is_window_side_climbable(
                external_windows,
                idx,
                monitors,
                side,
                cy,
                win_pet_size,
            ) {
                continue;
            }
            let target_x = window_climb_x(win, side, win_pet_size, win_scale);
            let dist = (body.x - target_x).abs();
            // Also check distance from pet center to edge for drop-near-edge ergonomics
            let center_dist = (cx - edge_x).abs();
            let effective_dist = dist.min(center_dist);
            if effective_dist <= eff_max_dist
                && dist <= (MAX_DIRECT_CLIMB_ATTACH_DIST + body.window_size * 0.5) * cur_scale
            {
                let tier = window_side_climb_tier(
                    external_windows,
                    idx,
                    monitors,
                    side,
                    body.y,
                    body.sprite_width,
                    win_pet_size,
                    win_scale,
                );
                let better = best
                    .map(|(_, _, best_tier, best_dist)| {
                        tier < best_tier || (tier == best_tier && effective_dist < best_dist)
                    })
                    .unwrap_or(true);
                if better {
                    best = Some((*win, side, tier, effective_dist));
                }
            }
        }
    }

    let Some((win, side, _, _)) = best else {
        return false;
    };

    let sample_x = match side {
        DockSide::Left => win.x,
        DockSide::Right => win.right(),
    };
    let win_scale = monitor_scale_at(monitors, sample_x, cy);
    attach_body_to_window_side(body, win, side, win_scale);
    true
}

/// Attach strictly to a previously planned `ClimbTarget` when the pet is within `max_horizontal_dist`
/// logical px of that target edge, keeping planned and actual wall-grabs consistent without teleporting.
pub fn try_attach_climb_target(
    body: &mut PetBody,
    target: &ClimbTarget,
    monitors: &[MonitorRect],
    external_windows: &[ExternalWindowRect],
    max_horizontal_dist: f64,
) -> bool {
    let cur_scale = body_scale(body, monitors);
    let clamped_dist = max_horizontal_dist.min(MAX_DIRECT_CLIMB_ATTACH_DIST);
    match target.kind {
        ClimbTargetKind::WindowEdge {
            window: planned,
            side,
        } => {
            let Some(idx) =
                find_window_index_by_key_or_origin(external_windows, &planned, 24.0 * cur_scale)
            else {
                return false;
            };
            let win = &external_windows[idx];
            if !is_window_vertically_reachable_for_climb(body, win, cur_scale) {
                return false;
            }
            let cy = body.center_y();
            let edge_x = match side {
                DockSide::Left => win.x,
                DockSide::Right => win.right(),
            };
            let win_scale = monitor_scale_at(monitors, edge_x, cy);
            let win_pet_size = body.window_size * win_scale;
            if !is_window_side_climbable(
                external_windows,
                idx,
                monitors,
                side,
                cy,
                win_pet_size,
            ) {
                return false;
            }
            let target_x = window_climb_x(win, side, win_pet_size, win_scale);
            if (body.x - target_x).abs() > clamped_dist * cur_scale {
                return false;
            }
            attach_body_to_window_side(body, *win, side, win_scale);
            true
        }
        ClimbTargetKind::ScreenOuterEdge {
            monitor_index,
            side,
        } => {
            let Some(mon) = monitors.get(monitor_index) else {
                return false;
            };
            if !is_outer_edge(monitors, monitor_index, side) {
                return false;
            }
            let mon_scale = sanitize_scale(mon.scale_factor);
            let mon_pet_size = body.window_size * mon_scale;
            let target_x = match side {
                DockSide::Left => mon.work_x,
                DockSide::Right => (mon.work_x + mon.work_width - mon_pet_size).max(mon.work_x),
            };
            if (body.x - target_x).abs() > clamped_dist * mon_scale {
                return false;
            }
            attach_body_to_screen_outer_edge(body, monitors, monitor_index, side)
        }
    }
}

/// Start climbing DOWN a visible side edge from a perched `WindowTop` corner!
pub fn try_start_window_climb_down(
    body: &mut PetBody,
    monitors: &[MonitorRect],
    external_windows: &[ExternalWindowRect],
) -> bool {
    if body.surface != PetSurface::WindowTop {
        return false;
    }
    let Some(prev) = body.anchored_window else {
        return false;
    };
    let Some(idx) = find_window_index_by_key_or_origin(external_windows, &prev, 4.0) else {
        return false;
    };
    let win = &external_windows[idx];
    let cx = body.center_x();
    let left_dist = (cx - win.x).abs();
    let right_dist = (cx - win.right()).abs();
    let side = if left_dist <= right_dist {
        DockSide::Left
    } else {
        DockSide::Right
    };
    let edge_x = match side {
        DockSide::Left => win.x,
        DockSide::Right => win.right(),
    };
    let scale = monitor_scale_at(monitors, edge_x, win.y);
    let pet_size = body.window_size * scale;
    let edge_dist = left_dist.min(right_dist);
    if edge_dist > (body.sprite_width * 0.75 + 24.0) * scale {
        return false;
    }
    let sample_y = win.y + 48.0 * scale;
    if !is_window_side_climbable(external_windows, idx, monitors, side, sample_y, pet_size) {
        return false;
    }

    let (target_surface, target_facing) = match side {
        DockSide::Left => (PetSurface::ClimbLeft, PetFacing::Right),
        DockSide::Right => (PetSurface::ClimbRight, PetFacing::Left),
    };
    let end_x = window_climb_x(win, side, pet_size, scale);
    let end_y = win.y - pet_size + 24.0 * scale;

    // Use a smooth reverse-mantle over the corner so transitioning from WindowTop to a side wall
    // NEVER teleports horizontally in a single frame!
    body.current_scale = scale;
    body.vx = 0.0;
    body.vy = 0.0;
    body.climb_phase = 0.0;
    body.climb_dir = ClimbDirection::Down;
    body.climb_occluded_secs = 0.0;
    body.anchored_window = Some(*win);
    body.screen_edge_climb = None;
    body.mantle = Some(MantleState {
        start_x: body.x,
        start_y: body.y,
        end_x,
        end_y,
        elapsed: 0.0,
        duration: 0.34,
        target_surface,
        target_facing,
        target_climb_dir: ClimbDirection::Down,
        window: *win,
    });
    body.pose = "climb".to_string();
    body.anim = "mantle".to_string();
    true
}

fn attach_body_to_screen_outer_edge(
    body: &mut PetBody,
    monitors: &[MonitorRect],
    cur_idx: usize,
    side: DockSide,
) -> bool {
    let Some(mon) = monitors.get(cur_idx) else {
        return false;
    };
    let mon_scale = sanitize_scale(mon.scale_factor);
    let mon_pet_size = body.window_size * mon_scale;
    let top_pad = SCREEN_EDGE_TOP_PAD * mon_scale;
    let floor_top_y = (mon.work_y + mon.work_height - mon_pet_size).max(mon.work_y);
    let top_target_y = (mon.work_y + top_pad).min(floor_top_y);
    let start_y = body.y.clamp(top_target_y, floor_top_y);
    let near_top_threshold =
        (top_target_y + SCREEN_EDGE_NEAR_TOP_THRESHOLD * mon_scale).min(floor_top_y);

    // Climb all the way to work_y + 16 logical px; only climb DOWN when already near that top!
    let (direction, target_y) =
        if start_y <= near_top_threshold && floor_top_y > top_target_y + 4.0 * mon_scale {
            (ClimbDirection::Down, floor_top_y)
        } else {
            (ClimbDirection::Up, top_target_y)
        };

    body.current_scale = mon_scale;
    body.y = start_y;
    body.vx = 0.0;
    body.vy = 0.0;
    body.climb_phase = 0.0;
    body.climb_dir = direction;
    body.climb_occluded_secs = 0.0;
    body.anchored_window = None;
    body.mantle = None;
    body.screen_edge_climb = Some(ScreenEdgeClimb {
        monitor_index: cur_idx,
        side,
        target_y,
        direction,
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

/// Latch onto the desktop's outermost vertical screen edge ONLY if the pet is already within
/// `max_horizontal_dist` logical px of that edge, and climb strictly from current height (no teleport!).
pub fn try_attach_screen_edge_climb_within(
    body: &mut PetBody,
    monitors: &[MonitorRect],
    max_horizontal_dist: f64,
) -> bool {
    let cur_pet_size = body.effective_window_size();
    let cx = body.x + cur_pet_size * 0.5;
    let cy = body.y + cur_pet_size * 0.5;
    let Some(cur_idx) = find_nearest_monitor_index(monitors, cx, cy) else {
        return false;
    };

    let mon = &monitors[cur_idx];
    let mon_scale = sanitize_scale(mon.scale_factor);
    let mon_pet_size = body.window_size * mon_scale;
    let max_dist = max_horizontal_dist.min(MAX_DIRECT_CLIMB_ATTACH_DIST) * mon_scale;

    let mut chosen: Option<(DockSide, f64)> = None;
    for side in [DockSide::Left, DockSide::Right] {
        if !is_outer_edge(monitors, cur_idx, side) {
            continue;
        }
        let target_x = match side {
            DockSide::Left => mon.work_x,
            DockSide::Right => (mon.work_x + mon.work_width - mon_pet_size).max(mon.work_x),
        };
        let dist = (body.x - target_x).abs();
        if dist <= max_dist && chosen.map(|(_, d)| dist < d).unwrap_or(true) {
            chosen = Some((side, dist));
        }
    }

    let Some((side, _)) = chosen else {
        return false;
    };

    attach_body_to_screen_outer_edge(body, monitors, cur_idx, side)
}

/// Latch onto the desktop outer edge only when already near it (`<= MAX_DIRECT_CLIMB_ATTACH_DIST`).
pub fn try_attach_screen_edge_climb(body: &mut PetBody, monitors: &[MonitorRect]) -> bool {
    try_attach_screen_edge_climb_within(body, monitors, MAX_DIRECT_CLIMB_ATTACH_DIST)
}

/// Step a Shimeji vertical window-edge or screen-edge climb (Up OR Down) with organic grip cadence.
/// Returns `true` when finished (entered `Mantle`, reached screen-edge target, stepped onto floor, or fell).
pub fn step_climb(
    body: &mut PetBody,
    dt: f64,
    monitors: &[MonitorRect],
    external_windows: &[ExternalWindowRect],
) -> bool {
    let dt = dt.clamp(0.001, 0.05);
    if matches!(body.surface, PetSurface::ClimbLeft | PetSurface::ClimbRight)
        && body.screen_edge_climb.is_none()
    {
        match validate_window_climb_support(body, monitors, external_windows) {
            ClimbSupportCheck::Supported => {}
            ClimbSupportCheck::Occluded => {
                body.climb_occluded_secs += dt;
                if body.climb_occluded_secs + 1e-6 >= CLIMB_OCCLUSION_GRACE_SECS {
                    let scale = body_scale(body, monitors);
                    drop_to_air(body, scale);
                    return true;
                }
                body.pose = "climb".to_string();
                body.anim = "climb".to_string();
                return false;
            }
            ClimbSupportCheck::Lost => {
                let scale = body_scale(body, monitors);
                drop_to_air(body, scale);
                return true;
            }
        }
    } else if validate_supporting_surface(body, monitors, external_windows) {
        return true;
    }

    let scale = body_scale(body, monitors);
    let pet_size = body.effective_window_size();

    // Gripping cadence synchronized with 440ms CSS paw-reach animation
    body.climb_phase = (body.climb_phase + dt * std::f64::consts::TAU / 0.44) % std::f64::consts::TAU;
    let grip_wave = 0.5 - 0.5 * body.climb_phase.cos();
    let grip_mod = 0.28 + 0.72 * grip_wave.powf(1.3);
    let step_dy = PET_CLIMB_SPEED * scale * grip_mod * dt;

    if let Some(edge) = body.screen_edge_climb {
        body.pose = "climb".to_string();
        body.anim = "climb".to_string();
        match edge.direction {
            ClimbDirection::Up => {
                body.y -= step_dy;
                if body.y <= edge.target_y {
                    body.y = edge.target_y;
                    body.pose = "happy".to_string();
                    body.anim = "hop".to_string();
                    return true;
                }
            }
            ClimbDirection::Down => {
                body.y += step_dy * 1.08;
                if body.y >= edge.target_y {
                    body.y = edge.target_y;
                    body.screen_edge_climb = None;
                    body.surface = PetSurface::Floor;
                    body.pose = "sit".to_string();
                    body.anim = "land".to_string();
                    body.landing_impact = 0.16;
                    return true;
                }
            }
        }
        return false;
    }

    let Some(win) = body.anchored_window else {
        drop_to_air(body, scale);
        return true;
    };

    let prev_surface = body.surface;
    body.pose = "climb".to_string();
    body.anim = "climb".to_string();

    match body.climb_dir {
        ClimbDirection::Up => {
            let next_y = body.y - step_dy;
            // Reached the top lip of the window -> vault smoothly onto WindowTop via Mantle!
            if next_y + pet_size <= win.y + 18.0 * scale {
                let (end_x, target_facing) = match prev_surface {
                    PetSurface::ClimbLeft => (
                        mantle_window_top_end_x(
                            &win,
                            DockSide::Left,
                            body.sprite_width,
                            pet_size,
                            scale,
                        ),
                        PetFacing::Right,
                    ),
                    PetSurface::ClimbRight => (
                        mantle_window_top_end_x(
                            &win,
                            DockSide::Right,
                            body.sprite_width,
                            pet_size,
                            scale,
                        ),
                        PetFacing::Left,
                    ),
                    _ => (body.x, body.facing),
                };
                let end_cx = end_x + pet_size * 0.5;
                let Some(win_idx) = find_window_index_by_key_or_origin(external_windows, &win, 2.0)
                else {
                    drop_to_air(body, scale);
                    return true;
                };

                if !is_window_perchable(monitors, &win) {
                    // Unperchable top (e.g. flush with top of screen) -> reverse smoothly and climb DOWN!
                    body.climb_occluded_secs = 0.0;
                    body.y = win.y - pet_size + 18.0 * scale;
                    body.climb_dir = ClimbDirection::Down;
                    return false;
                }

                if !is_window_top_occluded(external_windows, win_idx, end_cx, win.y) {
                    body.climb_occluded_secs = 0.0;
                    body.y = next_y;
                    body.mantle = Some(MantleState {
                        start_x: body.x,
                        start_y: body.y,
                        end_x,
                        end_y: win.y - pet_size,
                        elapsed: 0.0,
                        duration: 0.36,
                        target_surface: PetSurface::WindowTop,
                        target_facing,
                        target_climb_dir: ClimbDirection::Up,
                        window: win,
                    });
                    body.pose = "climb".to_string();
                    body.anim = "mantle".to_string();
                    return true;
                }

                // Perchable top is occluded at landing spot -> hold briefly (~300ms) for transient
                // stale snapshot recovery before reversing to climb DOWN.
                body.y = win.y - pet_size + 18.0 * scale;
                body.climb_occluded_secs += dt;
                if body.climb_occluded_secs + 1e-6 >= CLIMB_OCCLUSION_GRACE_SECS {
                    body.climb_occluded_secs = 0.0;
                    body.climb_dir = ClimbDirection::Down;
                }
                return false;
            }
            body.y = next_y;
            body.climb_occluded_secs = 0.0;
        }
        ClimbDirection::Down => {
            body.climb_occluded_secs = 0.0;
            body.y += step_dy * 1.08;
            let cx = body.center_x();
            if let Some(mon_idx) = find_nearest_monitor_index(monitors, cx, body.feet_y()) {
                let floor_y = monitors[mon_idx].work_y + monitors[mon_idx].work_height;
                if body.y + pet_size >= floor_y {
                    body.y = floor_y - pet_size;
                    body.surface = PetSurface::Floor;
                    body.anchored_window = None;
                    body.pose = "sit".to_string();
                    body.anim = "land".to_string();
                    body.landing_impact = 0.16;
                    return true;
                }
            }
            if body.y + pet_size * 0.55 >= win.bottom() {
                drop_to_air(body, scale);
                return true;
            }
        }
    }

    false
}

/// Step the smooth multi-frame mantle/vault transition from a vertical window edge onto `WindowTop`.
/// Returns `true` once completed (landed on `WindowTop`) or aborted into `Air`.
pub fn step_mantle(
    body: &mut PetBody,
    dt: f64,
    monitors: &[MonitorRect],
    external_windows: &[ExternalWindowRect],
) -> bool {
    let Some(mut m) = body.mantle else {
        return true;
    };
    let dt = dt.clamp(0.001, 0.05);
    let scale = body_scale(body, monitors);

    // Track window movement during mantle if keyed
    if m.window.window_key != 0 {
        if let Some(live) = external_windows
            .iter()
            .find(|w| w.window_key == m.window.window_key)
        {
            let dx = live.x - m.window.x;
            let dy = live.y - m.window.y;
            if dx.hypot(dy) <= 180.0 * scale {
                m.start_x += dx;
                m.start_y += dy;
                m.end_x += dx;
                m.end_y += dy;
                m.window = *live;
            } else {
                drop_to_air(body, scale);
                return true;
            }
        } else if !external_windows.is_empty() {
            drop_to_air(body, scale);
            return true;
        }
    }

    m.elapsed += dt;
    let t = (m.elapsed / m.duration.max(0.1)).clamp(0.0, 1.0);
    // Smoothstep S-curve for horizontal slide + subtle parabolic lift over the corner lip
    let s = t * t * (3.0 - 2.0 * t);
    let lift = (std::f64::consts::PI * t).sin() * 14.0 * scale;

    body.x = m.start_x + (m.end_x - m.start_x) * s;
    body.y = m.start_y + (m.end_y - m.start_y) * s - lift;
    body.anim = "mantle".to_string();

    if t >= 1.0 {
        body.x = m.end_x;
        body.y = m.end_y;
        body.facing = m.target_facing;
        body.surface = m.target_surface;
        body.climb_dir = m.target_climb_dir;
        body.climb_phase = 0.0;
        body.climb_occluded_secs = 0.0;
        body.anchored_window = Some(m.window);
        body.screen_edge_climb = None;
        body.mantle = None;
        if m.target_surface == PetSurface::WindowTop {
            body.pose = "happy".to_string();
            body.anim = "hop".to_string();
            body.landing_impact = 0.22;
        } else {
            body.pose = "climb".to_string();
            body.anim = "climb".to_string();
        }
        return true;
    }

    body.mantle = Some(m);
    false
}

/// Hysteresis classifier for locomotion animation (`walk` vs `run`) based on logical speed (px/s).
/// Uses two distinct thresholds (`PET_RUN_ENTER_SPEED` > `PET_RUN_EXIT_SPEED`) to prevent rapid flicker.
pub fn resolve_locomotion_anim(current_anim: &str, speed_logical: f64) -> &'static str {
    let speed = if speed_logical.is_finite() {
        speed_logical.abs()
    } else {
        0.0
    };
    if current_anim == "run" {
        if speed < PET_RUN_EXIT_SPEED {
            "walk"
        } else {
            "run"
        }
    } else if speed >= PET_RUN_ENTER_SPEED {
        "run"
    } else {
        "walk"
    }
}

/// Horizontal distance (in monitor coordinate space) from pet center to the front paw / nose
/// strike point so the pet ALWAYS stops right in front of a ball, toy, or cursor instead of
/// trampling over it or running while the toy is already at its feet.
pub fn paw_reach_physical(body: &PetBody, scale: f64) -> f64 {
    let half_body = (body.sprite_width.max(56.0) * 0.46).max(28.0);
    (half_body + 16.0) * sanitize_scale(scale)
}

/// Advance Oneko-style cursor chase across ALL monitor arrangements (horizontal, vertical, L-shaped,
/// negative coords, uneven heights, mixed DPI) with smooth acceleration/deceleration and zero teleports.
pub fn step_chase_cursor(
    body: &mut PetBody,
    cursor: (f64, f64),
    dt: f64,
    monitors: &[MonitorRect],
) -> bool {
    let stop_dist = (body.sprite_width * 0.5 + 16.0).max(PET_CHASE_STOP_DIST);
    step_chase_cursor_with_stop_dist(body, cursor, dt, monitors, stop_dist)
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
    body.sync_scale_preserving_feet(scale);
    let pet_size = body.effective_window_size();
    let stop_dist_scaled = stop_dist.max(24.0) * scale;
    let cx = body.x + pet_size * 0.5;
    let cy = body.y + pet_size * 0.65;
    let dx = cursor.0 - cx;
    let dy = cursor.1 - cy;
    let dist = dx.hypot(dy);

    if dist <= stop_dist_scaled {
        body.vx *= 0.5;
        body.vy *= 0.5;
        if body.vx.hypot(body.vy) < 8.0 * scale {
            body.vx = 0.0;
            body.vy = 0.0;
        }
        body.pose = "stand".to_string();
        body.anim = "wag".to_string();
        return false;
    }

    // Smooth acceleration & deceleration when approaching cursor
    let remaining = (dist - stop_dist_scaled).max(0.0);
    let desired_speed = (PET_CHASE_SPEED * scale).min((remaining * 5.0).max(52.0 * scale));
    let dir_x = dx / dist;
    let dir_y = dy / dist;
    let target_vx = dir_x * desired_speed;
    let target_vy = dir_y * desired_speed;
    let max_dv = PET_CHASE_ACCEL * scale * dt;
    let dvx = target_vx - body.vx;
    let dvy = target_vy - body.vy;
    let dv_mag = dvx.hypot(dvy);
    if dv_mag <= max_dv || dv_mag < 1e-6 {
        body.vx = target_vx;
        body.vy = target_vy;
    } else {
        body.vx += (dvx / dv_mag) * max_dv;
        body.vy += (dvy / dv_mag) * max_dv;
    }

    let mut nx = body.x + body.vx * dt;
    let mut ny = body.y + body.vy * dt;

    if dx < -2.0 {
        body.facing = PetFacing::Left;
    } else if dx > 2.0 {
        body.facing = PetFacing::Right;
    }

    // Navigate across the 2D union of monitors without ever teleporting or trapping at seams!
    let next_cx = nx + pet_size * 0.5;
    let next_cy = ny + pet_size * 0.5;
    if !monitors.is_empty() && find_containing_monitor(monitors, next_cx, next_cy).is_none() {
        // Straight-line step entered an L-shaped empty corner outside all monitors ->
        // slide smoothly along whichever single axis stays inside the monitor union!
        let try_y_only_ok = find_containing_monitor(monitors, cx, next_cy).is_some();
        let try_x_only_ok = find_containing_monitor(monitors, next_cx, body.y + pet_size * 0.5).is_some();
        if try_y_only_ok && (!try_x_only_ok || dy.abs() >= dx.abs() * 0.25) {
            nx = body.x;
        } else if try_x_only_ok {
            ny = body.y;
        } else if let Some(idx) = find_nearest_monitor_index(monitors, next_cx, next_cy) {
            // Softly project step onto nearest monitor's work area (clamped to max single-frame step)
            let mon = &monitors[idx];
            let m_scale = sanitize_scale(mon.scale_factor);
            let m_size = body.window_size * m_scale;
            let clamped_cx = next_cx.clamp(mon.work_x + m_size * 0.5, (mon.work_x + mon.work_width - m_size * 0.5).max(mon.work_x + m_size * 0.5));
            let clamped_cy = next_cy.clamp(mon.work_y + m_size * 0.5, (mon.work_y + mon.work_height - m_size * 0.5).max(mon.work_y + m_size * 0.5));
            let max_step = PET_CHASE_SPEED * scale * dt * 1.25;
            let sx = clamped_cx - cx;
            let sy = clamped_cy - (body.y + pet_size * 0.5);
            let sm = sx.hypot(sy);
            if sm > max_step && sm > 1e-6 {
                nx = body.x + (sx / sm) * max_step;
                ny = body.y + (sy / sm) * max_step;
            } else {
                nx = clamped_cx - pet_size * 0.5;
                ny = clamped_cy - pet_size * 0.5;
            }
        }
    }

    // Enforce outer work-area bounds ONLY on sides that have NO passable adjacent monitor!
    // Check that a horizontal neighbor can accept the pet's vertical span (including menu bars/docks)
    // so crossing from a taller screen into a shorter screen slides cleanly down to `neighbor.work_y`
    // before entering, eliminating any vertical teleport at uneven top/bottom seams.
    if let Some(mon_idx) = find_nearest_monitor_index(monitors, nx + pet_size * 0.5, ny + pet_size * 0.5) {
        let mon = &monitors[mon_idx];
        let mon_scale = sanitize_scale(mon.scale_factor);
        let mon_pet_size = body.window_size * mon_scale;
        let check_cx = nx + pet_size * 0.5;
        let check_cy = ny + pet_size * 0.5;
        let max_clamp_step = (PET_CHASE_SPEED * scale * dt * 1.25).max(8.0 * scale);

        let can_cross_horizontal = |side: DockSide| -> bool {
            let Some(n_idx) = find_horizontal_neighbor_at_y(monitors, mon_idx, side, check_cy)
            else {
                return false;
            };
            let n_mon = &monitors[n_idx];
            let n_scale = sanitize_scale(n_mon.scale_factor);
            let n_pet_size = body.window_size * n_scale;
            ny >= n_mon.work_y - 2.0 * n_scale
                && ny + n_pet_size <= n_mon.work_y + n_mon.work_height + 2.0 * n_scale
        };

        let clamp_smooth = |cur: f64, target: f64, limit: f64| -> f64 {
            let delta = target - cur;
            if delta.abs() <= limit {
                target
            } else {
                cur + delta.signum() * limit
            }
        };

        let bias_step = PET_CHASE_SPEED * scale * dt;
        let max_x = (mon.work_x + mon.work_width - mon_pet_size).max(mon.work_x);

        let blocked_side = if !can_cross_horizontal(DockSide::Left) && nx < mon.work_x {
            Some((DockSide::Left, mon.work_x))
        } else if !can_cross_horizontal(DockSide::Right) && nx > max_x {
            Some((DockSide::Right, max_x))
        } else {
            None
        };

        if let Some((side, seam_x)) = blocked_side {
            let cursor_past_seam = match side {
                DockSide::Left => cursor.0 < mon.x,
                DockSide::Right => cursor.0 > mon.right(),
            };
            let mut entered_corridor_now = false;
            if cursor_past_seam {
                if let Some(n_idx) = find_horizontal_neighbor(monitors, mon_idx, side) {
                    let n_mon = &monitors[n_idx];
                    let n_scale = sanitize_scale(n_mon.scale_factor);
                    let n_pet_size = body.window_size * n_scale;
                    let corr_min_y = n_mon.work_y;
                    let corr_max_y = (n_mon.work_y + n_mon.work_height
                        - n_pet_size.max(pet_size * 0.5))
                        .max(corr_min_y);
                    let target_ny = ny.clamp(corr_min_y, corr_max_y);
                    if (body.y - target_ny).abs() <= bias_step
                        && find_horizontal_neighbor_at_y(
                            monitors,
                            mon_idx,
                            side,
                            target_ny + pet_size * 0.5,
                        )
                        .is_some()
                    {
                        ny = target_ny;
                        entered_corridor_now = true;
                    } else {
                        nx = clamp_smooth(body.x, seam_x, max_clamp_step);
                        ny = clamp_smooth(body.y, target_ny, bias_step);
                        body.vy = (ny - body.y) / dt;
                    }
                } else {
                    nx = clamp_smooth(body.x, seam_x, max_clamp_step);
                }
            } else {
                nx = clamp_smooth(body.x, seam_x, max_clamp_step);
            }
            if entered_corridor_now {
                body.vy = (ny - body.y) / dt;
            }
        }
        if find_neighbor_above(monitors, mon_idx, check_cx).is_none() && ny < mon.work_y {
            ny = clamp_smooth(body.y, mon.work_y, max_clamp_step);
        }
        let max_y = (mon.work_y + mon.work_height - mon_pet_size).max(mon.work_y);
        if find_neighbor_below(monitors, mon_idx, check_cx).is_none() && ny > max_y {
            ny = clamp_smooth(body.y, max_y, max_clamp_step);
        }

        body.x = nx;
        body.y = ny;
        body.sync_scale_preserving_feet(mon_scale);

        let cur_size = body.effective_window_size();
        if ((body.y + cur_size) - (mon.work_y + mon.work_height)).abs() <= 4.0 * mon_scale
            && find_neighbor_below(monitors, mon_idx, body.center_x()).is_none()
        {
            body.surface = PetSurface::Floor;
        } else {
            body.surface = PetSurface::Air;
        }
    } else {
        body.x = nx;
        body.y = ny;
    }

    body.anchored_window = None;
    body.screen_edge_climb = None;
    body.mantle = None;
    body.sleeping = false;
    let eff_scale = if body.current_scale > 0.1 {
        body.current_scale
    } else {
        1.0
    };
    let speed_logical = body.vx.hypot(body.vy) / eff_scale;
    let next_anim = resolve_locomotion_anim(&body.anim, speed_logical);
    body.pose = "walk".to_string();
    body.anim = next_anim.to_string();
    true
}

/// Result of stepping an independent desktop wool ball + pet paw-reach chase.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorldBallStepResult {
    pub still_active: bool,
    pub pet_moved: bool,
    /// True when the pet has arrived right at paw-reach in front of the ball (not trampling it).
    pub at_paw_reach: bool,
    /// True when the pet is waiting in place looking up while the ball bounces high overhead.
    pub waiting_overhead: bool,
}

/// Step a completely independent desktop wool-ball (`ball_world_x`, `ball_height` above desktop
/// floor) across `[min_pet_x..max_pet_x]` with real gravity, floor bounces, rolling spin, and
/// authentic paw-reach cat chasing:
/// - The ball flies & bounces freely hundreds of pixels ahead of the pet (ZERO leash/tether!).
/// - The pet sprints toward `ball_world_x - side * paw_reach` and BRAKES cleanly right in front
///   of the ball so it NEVER runs forward while the ball is already at its feet.
/// - If the ball is bouncing high overhead, the pet pauses looking up instead of pacing blindly.
#[allow(clippy::too_many_arguments)]
pub fn step_world_ball(
    body: &mut PetBody,
    ball_world_x: &mut f64,
    ball_height: &mut f64,
    ball_world_vx: &mut f64,
    ball_height_vy: &mut f64,
    ball_rot_rad: &mut f64,
    min_pet_x: f64,
    max_pet_x: f64,
    scale: f64,
    hold_in_place: bool,
    dt: f64,
) -> WorldBallStepResult {
    if !body.ball_active {
        return WorldBallStepResult {
            still_active: false,
            pet_moved: false,
            at_paw_reach: false,
            waiting_overhead: false,
        };
    }
    let dt = dt.clamp(0.004, 0.05);
    let scale = sanitize_scale(scale);
    body.sync_scale_preserving_feet(scale);
    let stage = body.window_size.max(PET_WINDOW_SIZE);
    let pet_sz = stage * scale;
    let paw_reach = paw_reach_physical(body, scale);

    let ball_min_world_x = min_pet_x + 22.0 * scale;
    let ball_max_world_x = (max_pet_x + pet_sz - 22.0 * scale).max(ball_min_world_x + 24.0 * scale);
    let max_height = 240.0_f64;

    // 1. Free 2D ball flight + floor bounce + rolling friction + true rolling spin
    *ball_height_vy -= 1150.0 * dt;
    *ball_world_x += *ball_world_vx * scale * dt;
    *ball_height += *ball_height_vy * dt;

    if *ball_world_x < ball_min_world_x {
        *ball_world_x = ball_min_world_x;
        *ball_world_vx = ball_world_vx.abs() * 0.78;
    } else if *ball_world_x > ball_max_world_x {
        *ball_world_x = ball_max_world_x;
        *ball_world_vx = -ball_world_vx.abs() * 0.78;
    }

    if *ball_height > max_height {
        *ball_height = max_height;
        *ball_height_vy = -ball_height_vy.abs() * 0.45;
    } else if *ball_height <= 0.0 {
        *ball_height = 0.0;
        if ball_height_vy.abs() > 58.0 {
            *ball_height_vy = ball_height_vy.abs() * 0.64;
            *ball_world_vx *= 0.86;
        } else {
            *ball_height_vy = 0.0;
            *ball_world_vx *= 0.24_f64.powf(dt);
        }
    }

    *ball_rot_rad = (*ball_rot_rad + (*ball_world_vx * dt) / 10.5) % std::f64::consts::TAU;

    // 2. Smart paw-reach chasing: NEVER run forward while the ball is already at/under paws!
    let prev_x = body.x;
    let pet_cx = body.center_x();
    let dx_center = *ball_world_x - pet_cx;
    let side = if dx_center.abs() > 2.0 * scale {
        dx_center.signum()
    } else if ball_world_vx.abs() > 8.0 {
        ball_world_vx.signum()
    } else if body.facing == PetFacing::Left {
        -1.0
    } else {
        1.0
    };
    let paw_gap = dx_center.abs() - paw_reach;
    let at_paw_reach = paw_gap <= 18.0 * scale;
    let waiting_overhead = at_paw_reach && *ball_height > 48.0;

    if dx_center.abs() > 4.0 * scale {
        body.facing = if dx_center < 0.0 {
            PetFacing::Left
        } else {
            PetFacing::Right
        };
    }

    if hold_in_place || at_paw_reach {
        // Brake cleanly right in front of the ball (or during paw strike / reaction beat)
        body.vx *= 0.65;
        if body.vx.abs() < 6.0 * scale {
            body.vx = 0.0;
        }
    } else {
        // Sprint toward the paw-reach intercept point right beside the ball
        let stop_pet_x = (*ball_world_x - side * paw_reach - pet_sz * 0.5).clamp(min_pet_x, max_pet_x);
        let run_dx = stop_pet_x - body.x;
        if run_dx.abs() > 4.0 * scale {
            let desired_speed = (285.0 * scale).min((run_dx.abs() * 4.5).max(110.0 * scale));
            let target_vx = run_dx.signum() * desired_speed;
            let max_dv = PET_CHASE_ACCEL * 1.1 * scale * dt;
            body.vx += (target_vx - body.vx).clamp(-max_dv, max_dv);
            let next_x = body.x + body.vx * dt;
            body.x = if body.x < min_pet_x {
                next_x.max(body.x).min(max_pet_x)
            } else if body.x > max_pet_x {
                next_x.min(body.x).max(min_pet_x)
            } else {
                next_x.clamp(min_pet_x, max_pet_x)
            };
        } else {
            body.vx = 0.0;
        }
    }
    let pet_moved = (body.x - prev_x).abs() > 0.05;

    // Update fallback local coords for browser mock / diagnostics
    let floor_local_y = (stage - 16.0).max(36.0);
    body.ball_x = ((*ball_world_x - body.x) / scale).clamp(16.0, stage - 20.0);
    body.ball_y = (floor_local_y - *ball_height).clamp(18.0, floor_local_y);
    body.ball_vx = *ball_world_vx;
    body.ball_vy = -*ball_height_vy;

    let ball_stopped = *ball_height <= 0.5 && ball_height_vy.abs() < 25.0 && ball_world_vx.abs() < 18.0;
    let still_active = !(ball_stopped && (at_paw_reach || (body.x - prev_x).abs() < 0.05 && body.vx.abs() < 5.0 * scale));
    if !still_active {
        body.ball_active = false;
        body.ball_vx = 0.0;
        body.ball_vy = 0.0;
        body.vx = 0.0;
    }

    WorldBallStepResult {
        still_active,
        pet_moved,
        at_paw_reach,
        waiting_overhead,
    }
}

// ============================================================================
// Species-Specific Habit Data Table & Contextual Selector
// ============================================================================

pub mod habits {
    use super::*;

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub enum HabitProfile {
        Cat,
        Puppy,
        Pixel,
    }

    /// Map any `petId` + `skinId` to a species habit table.
    /// The real-photo pet `xiaoman` shares `HabitProfile::Cat`.
    pub fn resolve_habit_profile(pet_id: &str, skin_id: &str) -> HabitProfile {
        match pet_id.trim().to_lowercase().as_str() {
            "cat" | "xiaoman" => HabitProfile::Cat,
            "puppy" => HabitProfile::Puppy,
            "pixel" => HabitProfile::Pixel,
            _ => match skin_id.trim().to_lowercase().as_str() {
                "cloud-cat" | "strawberry-journal" => HabitProfile::Cat,
                "pixel-pet" | "cyber-neon" => HabitProfile::Pixel,
                _ => HabitProfile::Puppy,
            },
        }
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum HabitLocation {
        Floor,
        WindowTop,
        ZmemoWindow,
        ScreenEdge,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum HabitTimeBand {
        Morning,   // 5..=10
        Daytime,   // 11..=17
        Evening,   // 18..=22
        LateNight, // 23..=4
    }

    impl HabitTimeBand {
        pub fn from_hour(hour: u32) -> Self {
            match hour % 24 {
                5..=10 => Self::Morning,
                11..=17 => Self::Daytime,
                18..=22 => Self::Evening,
                _ => Self::LateNight,
            }
        }
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum HabitEffect {
        AnimateOnly,
        PounceNearCursor,
        PerchOnCompose,
        PushBallVisual,
        FetchBallVisual,
        NapSleep,
    }

    #[derive(Debug, Clone, Copy)]
    pub struct HabitTriggerCondition {
        pub min_idle_secs: u64,
        pub min_affection: i64,
        pub allowed_locations: &'static [HabitLocation],
        pub allowed_moods: &'static [&'static str],
        pub allowed_times: &'static [HabitTimeBand],
        pub requires_cursor: bool,
        pub requires_zmemo_open: bool,
        pub requires_recent_return: bool,
        pub is_mischief: bool,
        pub in_window_supported: bool,
    }

    #[derive(Debug, Clone, Copy)]
    pub struct HabitSpec {
        pub id: &'static str,
        pub profile: HabitProfile,
        pub pose: &'static str,
        pub anim: &'static str,
        pub mood: &'static str,
        pub bubble_kind: &'static str,
        pub lines: &'static [&'static str],
        pub weight: u32,
        pub cooldown_secs: u64,
        pub duration_ms: u64,
        pub condition: HabitTriggerCondition,
        pub effect: HabitEffect,
    }

    #[derive(Debug, Clone, Copy)]
    pub struct HabitContext<'a> {
        pub profile: HabitProfile,
        pub idle_secs: u64,
        pub affection: i64,
        pub mood: &'a str,
        pub time_band: HabitTimeBand,
        pub location: HabitLocation,
        pub has_cursor: bool,
        pub has_zmemo_open: bool,
        pub recent_return: bool,
        pub mischief_enabled: bool,
        pub user_typing: bool,
        pub is_in_window: bool,
    }

    pub const HABIT_TABLE: &[HabitSpec] = &[
        // ==================== CAT (also used by `xiaoman`) ====================
        HabitSpec {
            id: "cat_lick_paw",
            profile: HabitProfile::Cat,
            pose: "sit",
            anim: "lick-paw",
            mood: "cozy",
            bubble_kind: "chat",
            lines: &[
                "舔舔爪子洗把脸，本喵最爱干净～",
                "梳梳毛，形象绝对不能乱",
                "唔…毛毛顺滑多啦",
            ],
            weight: 26,
            cooldown_secs: 45,
            duration_ms: 2600,
            condition: HabitTriggerCondition {
                min_idle_secs: 15,
                min_affection: 0,
                allowed_locations: &[
                    HabitLocation::Floor,
                    HabitLocation::WindowTop,
                    HabitLocation::ZmemoWindow,
                ],
                allowed_moods: &[],
                allowed_times: &[],
                requires_cursor: false,
                requires_zmemo_open: false,
                requires_recent_return: false,
                is_mischief: false,
                in_window_supported: true,
            },
            effect: HabitEffect::AnimateOnly,
        },
        HabitSpec {
            id: "cat_stretch",
            profile: HabitProfile::Cat,
            pose: "stand",
            anim: "stretch",
            mood: "cozy",
            bubble_kind: "chat",
            lines: &["伸个大大大懒腰～骨头都松快啦", "抻一下背，舒服～"],
            weight: 22,
            cooldown_secs: 60,
            duration_ms: 3050,
            condition: HabitTriggerCondition {
                min_idle_secs: 20,
                min_affection: 0,
                allowed_locations: &[
                    HabitLocation::Floor,
                    HabitLocation::WindowTop,
                    HabitLocation::ZmemoWindow,
                ],
                allowed_moods: &[],
                allowed_times: &[
                    HabitTimeBand::Morning,
                    HabitTimeBand::Daytime,
                    HabitTimeBand::Evening,
                ],
                requires_cursor: false,
                requires_zmemo_open: false,
                requires_recent_return: false,
                is_mischief: false,
                in_window_supported: true,
            },
            effect: HabitEffect::AnimateOnly,
        },
        HabitSpec {
            id: "cat_knead",
            profile: HabitProfile::Cat,
            pose: "sit",
            anim: "knead",
            mood: "happy",
            bubble_kind: "chat",
            lines: &[
                "踩踩奶…勉强觉得你这里挺舒服的",
                "呼噜呼噜～踩踩软绵绵的桌面",
            ],
            weight: 20,
            cooldown_secs: 75,
            duration_ms: 2800,
            condition: HabitTriggerCondition {
                min_idle_secs: 18,
                min_affection: 35,
                allowed_locations: &[
                    HabitLocation::Floor,
                    HabitLocation::WindowTop,
                    HabitLocation::ZmemoWindow,
                ],
                allowed_moods: &["cozy", "happy", "excited"],
                allowed_times: &[],
                requires_cursor: false,
                requires_zmemo_open: false,
                requires_recent_return: false,
                is_mischief: false,
                in_window_supported: true,
            },
            effect: HabitEffect::AnimateOnly,
        },
        HabitSpec {
            id: "cat_loaf",
            profile: HabitProfile::Cat,
            pose: "sit",
            anim: "loaf",
            mood: "cozy",
            bubble_kind: "chat",
            lines: &["揣好小手手，变成一条暖呼呼的猫猫吐司", "手手藏起来，谁也别想摸"],
            weight: 22,
            cooldown_secs: 70,
            duration_ms: 2600,
            condition: HabitTriggerCondition {
                min_idle_secs: 25,
                min_affection: 0,
                allowed_locations: &[
                    HabitLocation::Floor,
                    HabitLocation::WindowTop,
                    HabitLocation::ZmemoWindow,
                ],
                allowed_moods: &[],
                allowed_times: &[],
                requires_cursor: false,
                requires_zmemo_open: false,
                requires_recent_return: false,
                is_mischief: false,
                in_window_supported: true,
            },
            effect: HabitEffect::AnimateOnly,
        },
        HabitSpec {
            id: "cat_nap",
            profile: HabitProfile::Cat,
            pose: "sleep",
            anim: "yawn",
            mood: "sleepy",
            bubble_kind: "care",
            lines: &["困了…咪一会儿，别吵本喵 💤", "先打个盹，有事叫我"],
            weight: 18,
            cooldown_secs: 120,
            duration_ms: 3000,
            condition: HabitTriggerCondition {
                min_idle_secs: 45,
                min_affection: 0,
                allowed_locations: &[
                    HabitLocation::Floor,
                    HabitLocation::WindowTop,
                    HabitLocation::ZmemoWindow,
                ],
                allowed_moods: &[],
                allowed_times: &[],
                requires_cursor: false,
                requires_zmemo_open: false,
                requires_recent_return: false,
                is_mischief: false,
                in_window_supported: true,
            },
            effect: HabitEffect::NapSleep,
        },
        HabitSpec {
            id: "cat_pounce_cursor",
            profile: HabitProfile::Cat,
            pose: "stand",
            anim: "pounce",
            mood: "excited",
            bubble_kind: "chat",
            lines: &["盯——锁定那个会动的小箭头！", "咻！差点扑到你的鼠标啦"],
            weight: 16,
            cooldown_secs: 80,
            duration_ms: 2250,
            condition: HabitTriggerCondition {
                min_idle_secs: 18,
                min_affection: 0,
                allowed_locations: &[HabitLocation::Floor, HabitLocation::WindowTop],
                allowed_moods: &["cozy", "happy", "excited"],
                allowed_times: &[
                    HabitTimeBand::Morning,
                    HabitTimeBand::Daytime,
                    HabitTimeBand::Evening,
                ],
                requires_cursor: true,
                requires_zmemo_open: false,
                requires_recent_return: false,
                is_mischief: false,
                in_window_supported: false,
            },
            effect: HabitEffect::PounceNearCursor,
        },
        HabitSpec {
            id: "cat_bat_note_edge",
            profile: HabitProfile::Cat,
            pose: "stand",
            anim: "bat-edge",
            mood: "mischief",
            bubble_kind: "mischief",
            lines: &[
                "用爪爪拨一拨便签边边…嗯，纹丝不动嘛",
                "爪子痒了，轻拍一下你的小本本（放心没弄乱）",
            ],
            weight: 18,
            cooldown_secs: 90,
            duration_ms: 2250,
            condition: HabitTriggerCondition {
                min_idle_secs: 22,
                min_affection: 0,
                allowed_locations: &[HabitLocation::ZmemoWindow, HabitLocation::WindowTop],
                allowed_moods: &[],
                allowed_times: &[],
                requires_cursor: false,
                requires_zmemo_open: false,
                requires_recent_return: false,
                is_mischief: true,
                in_window_supported: true,
            },
            effect: HabitEffect::AnimateOnly,
        },
        HabitSpec {
            id: "cat_squat_compose",
            profile: HabitProfile::Cat,
            pose: "sit",
            anim: "loaf",
            mood: "mischief",
            bubble_kind: "mischief",
            lines: &["输入框顶上暖呼呼的，本喵先占个座～", "先摸摸头再继续干活嘛"],
            weight: 14,
            cooldown_secs: 110,
            duration_ms: 2600,
            condition: HabitTriggerCondition {
                min_idle_secs: 30,
                min_affection: 0,
                allowed_locations: &[HabitLocation::Floor, HabitLocation::WindowTop],
                allowed_moods: &[],
                allowed_times: &[],
                requires_cursor: false,
                requires_zmemo_open: true,
                requires_recent_return: false,
                is_mischief: true,
                in_window_supported: false,
            },
            effect: HabitEffect::PerchOnCompose,
        },
        HabitSpec {
            id: "cat_push_ball",
            profile: HabitProfile::Cat,
            pose: "stand",
            anim: "push-ball",
            mood: "mischief",
            bubble_kind: "mischief",
            lines: &["桌边有个毛球？那本喵必须把它推下去！", "咕噜噜…掉下去啦，不是我推的"],
            weight: 16,
            cooldown_secs: 95,
            duration_ms: 2400,
            condition: HabitTriggerCondition {
                min_idle_secs: 26,
                min_affection: 0,
                allowed_locations: &[
                    HabitLocation::Floor,
                    HabitLocation::WindowTop,
                    HabitLocation::ZmemoWindow,
                ],
                allowed_moods: &[],
                allowed_times: &[],
                requires_cursor: false,
                requires_zmemo_open: false,
                requires_recent_return: false,
                is_mischief: true,
                in_window_supported: true,
            },
            effect: HabitEffect::PushBallVisual,
        },
        HabitSpec {
            id: "cat_yawn_awake",
            profile: HabitProfile::Cat,
            pose: "sit",
            anim: "yawn",
            mood: "cozy",
            bubble_kind: "chat",
            lines: &[
                "啊呜——打个大哈欠，瞬间清醒啦～",
                "哈欠打完舔舔鼻尖，继续陪你",
            ],
            weight: 20,
            cooldown_secs: 70,
            duration_ms: 3000,
            condition: HabitTriggerCondition {
                min_idle_secs: 20,
                min_affection: 0,
                allowed_locations: &[
                    HabitLocation::Floor,
                    HabitLocation::WindowTop,
                    HabitLocation::ZmemoWindow,
                ],
                allowed_moods: &[],
                allowed_times: &[],
                requires_cursor: false,
                requires_zmemo_open: false,
                requires_recent_return: false,
                is_mischief: false,
                in_window_supported: true,
            },
            effect: HabitEffect::AnimateOnly,
        },
        HabitSpec {
            id: "cat_scratch_ear",
            profile: HabitProfile::Cat,
            pose: "sit",
            anim: "scratch",
            mood: "cozy",
            bubble_kind: "chat",
            lines: &[
                "耳朵有点痒痒，后爪挠挠再甩甩头～",
                "挠完耳朵抖抖毛，蓬松度 +100%",
            ],
            weight: 22,
            cooldown_secs: 60,
            duration_ms: 2250,
            condition: HabitTriggerCondition {
                min_idle_secs: 16,
                min_affection: 0,
                allowed_locations: &[
                    HabitLocation::Floor,
                    HabitLocation::WindowTop,
                    HabitLocation::ZmemoWindow,
                ],
                allowed_moods: &[],
                allowed_times: &[],
                requires_cursor: false,
                requires_zmemo_open: false,
                requires_recent_return: false,
                is_mischief: false,
                in_window_supported: true,
            },
            effect: HabitEffect::AnimateOnly,
        },
        HabitSpec {
            id: "cat_belly_roll",
            profile: HabitProfile::Cat,
            pose: "happy",
            anim: "roll",
            mood: "happy",
            bubble_kind: "chat",
            lines: &[
                "翻个毛绒肚皮给你看…限时三秒哦",
                "打个滚举爪爪，今天也要开心呀～",
            ],
            weight: 18,
            cooldown_secs: 85,
            duration_ms: 3100,
            condition: HabitTriggerCondition {
                min_idle_secs: 24,
                min_affection: 25,
                allowed_locations: &[
                    HabitLocation::Floor,
                    HabitLocation::WindowTop,
                    HabitLocation::ZmemoWindow,
                ],
                allowed_moods: &["cozy", "happy", "excited"],
                allowed_times: &[],
                requires_cursor: false,
                requires_zmemo_open: false,
                requires_recent_return: false,
                is_mischief: false,
                in_window_supported: true,
            },
            effect: HabitEffect::AnimateOnly,
        },
        HabitSpec {
            id: "cat_wave_hi",
            profile: HabitProfile::Cat,
            pose: "sit",
            anim: "wave",
            mood: "happy",
            bubble_kind: "chat",
            lines: &[
                "招招小爪子～我就在你手边陪你呢",
                "啪啪拍拍空气，提醒你别忘了喝水～",
            ],
            weight: 18,
            cooldown_secs: 75,
            duration_ms: 2250,
            condition: HabitTriggerCondition {
                min_idle_secs: 15,
                min_affection: 0,
                allowed_locations: &[
                    HabitLocation::Floor,
                    HabitLocation::WindowTop,
                    HabitLocation::ZmemoWindow,
                ],
                allowed_moods: &[],
                allowed_times: &[],
                requires_cursor: false,
                requires_zmemo_open: false,
                requires_recent_return: false,
                is_mischief: false,
                in_window_supported: true,
            },
            effect: HabitEffect::AnimateOnly,
        },
        HabitSpec {
            id: "cat_snack_nibble",
            profile: HabitProfile::Cat,
            pose: "sit",
            anim: "eat",
            mood: "happy",
            bubble_kind: "chat",
            lines: &[
                "偷偷炫两口小零食，真香呀～",
                "吧唧吧唧…舔干净嘴角，继续营业！",
            ],
            weight: 14,
            cooldown_secs: 135,
            duration_ms: 2700,
            condition: HabitTriggerCondition {
                min_idle_secs: 30,
                min_affection: 0,
                allowed_locations: &[
                    HabitLocation::Floor,
                    HabitLocation::WindowTop,
                    HabitLocation::ZmemoWindow,
                ],
                allowed_moods: &[],
                allowed_times: &[
                    HabitTimeBand::Morning,
                    HabitTimeBand::Daytime,
                    HabitTimeBand::Evening,
                ],
                requires_cursor: false,
                requires_zmemo_open: false,
                requires_recent_return: false,
                is_mischief: false,
                in_window_supported: true,
            },
            effect: HabitEffect::AnimateOnly,
        },
        // ==================== PUPPY ====================
        HabitSpec {
            id: "puppy_greet_return",
            profile: HabitProfile::Puppy,
            pose: "happy",
            anim: "greet",
            mood: "excited",
            bubble_kind: "chat",
            lines: &[
                "你回来啦！！汪汪汪，尾巴都要摇飞啦 ✨",
                "欢迎回来！我一直在这里等你哦 💖",
            ],
            weight: 60,
            cooldown_secs: 60,
            duration_ms: 1900,
            condition: HabitTriggerCondition {
                min_idle_secs: 0,
                min_affection: 0,
                allowed_locations: &[],
                allowed_moods: &[],
                allowed_times: &[],
                requires_cursor: false,
                requires_zmemo_open: false,
                requires_recent_return: true,
                is_mischief: false,
                in_window_supported: true,
            },
            effect: HabitEffect::AnimateOnly,
        },
        HabitSpec {
            id: "puppy_wag_tail",
            profile: HabitProfile::Puppy,
            pose: "happy",
            anim: "wag",
            mood: "happy",
            bubble_kind: "chat",
            lines: &["尾巴摇成小风扇啦！随时待命 🐾", "汪！看我看我，我超乖的！"],
            weight: 26,
            cooldown_secs: 40,
            duration_ms: 1800,
            condition: HabitTriggerCondition {
                min_idle_secs: 14,
                min_affection: 0,
                allowed_locations: &[],
                allowed_moods: &[],
                allowed_times: &[],
                requires_cursor: false,
                requires_zmemo_open: false,
                requires_recent_return: false,
                is_mischief: false,
                in_window_supported: true,
            },
            effect: HabitEffect::AnimateOnly,
        },
        HabitSpec {
            id: "puppy_head_tilt",
            profile: HabitProfile::Puppy,
            pose: "sit",
            anim: "tilt",
            mood: "cozy",
            bubble_kind: "chat",
            lines: &["歪头杀～你在忙什么有趣的事呀？", "嗯？是在叫我吗 🐶"],
            weight: 22,
            cooldown_secs: 50,
            duration_ms: 1550,
            condition: HabitTriggerCondition {
                min_idle_secs: 16,
                min_affection: 0,
                allowed_locations: &[],
                allowed_moods: &[],
                allowed_times: &[],
                requires_cursor: false,
                requires_zmemo_open: false,
                requires_recent_return: false,
                is_mischief: false,
                in_window_supported: true,
            },
            effect: HabitEffect::AnimateOnly,
        },
        HabitSpec {
            id: "puppy_fetch_ball",
            profile: HabitProfile::Puppy,
            pose: "happy",
            anim: "fetch-ball",
            mood: "excited",
            bubble_kind: "chat",
            lines: &["我把毛球叼回来啦！再陪我玩一次嘛 🧶", "汪！稳稳接住，给你送回来啦！"],
            weight: 20,
            cooldown_secs: 85,
            duration_ms: 2600,
            condition: HabitTriggerCondition {
                min_idle_secs: 22,
                min_affection: 20,
                allowed_locations: &[
                    HabitLocation::Floor,
                    HabitLocation::WindowTop,
                    HabitLocation::ZmemoWindow,
                ],
                allowed_moods: &["cozy", "happy", "excited"],
                allowed_times: &[
                    HabitTimeBand::Morning,
                    HabitTimeBand::Daytime,
                    HabitTimeBand::Evening,
                ],
                requires_cursor: false,
                requires_zmemo_open: false,
                requires_recent_return: false,
                is_mischief: false,
                in_window_supported: true,
            },
            effect: HabitEffect::FetchBallVisual,
        },
        HabitSpec {
            id: "puppy_chase_tail",
            profile: HabitProfile::Puppy,
            pose: "happy",
            anim: "chase-tail",
            mood: "excited",
            bubble_kind: "chat",
            lines: &["转圈圈——咦，我的尾巴怎么跑这么快！", "再转一圈就能咬到尾巴啦！"],
            weight: 18,
            cooldown_secs: 75,
            duration_ms: 1950,
            condition: HabitTriggerCondition {
                min_idle_secs: 20,
                min_affection: 0,
                allowed_locations: &[
                    HabitLocation::Floor,
                    HabitLocation::WindowTop,
                    HabitLocation::ZmemoWindow,
                ],
                allowed_moods: &["cozy", "happy", "excited"],
                allowed_times: &[
                    HabitTimeBand::Morning,
                    HabitTimeBand::Daytime,
                    HabitTimeBand::Evening,
                ],
                requires_cursor: false,
                requires_zmemo_open: false,
                requires_recent_return: false,
                is_mischief: false,
                in_window_supported: true,
            },
            effect: HabitEffect::AnimateOnly,
        },
        HabitSpec {
            id: "puppy_dig",
            profile: HabitProfile::Puppy,
            pose: "stand",
            anim: "dig",
            mood: "mischief",
            bubble_kind: "mischief",
            lines: &["刨刨刨！这里好像藏了根大骨头 🦴", "嘿咻嘿咻，给你挖个小宝藏！"],
            weight: 16,
            cooldown_secs: 90,
            duration_ms: 1700,
            condition: HabitTriggerCondition {
                min_idle_secs: 26,
                min_affection: 0,
                allowed_locations: &[HabitLocation::Floor, HabitLocation::WindowTop],
                allowed_moods: &[],
                allowed_times: &[
                    HabitTimeBand::Morning,
                    HabitTimeBand::Daytime,
                    HabitTimeBand::Evening,
                ],
                requires_cursor: false,
                requires_zmemo_open: false,
                requires_recent_return: false,
                is_mischief: true,
                in_window_supported: true,
            },
            effect: HabitEffect::AnimateOnly,
        },
        HabitSpec {
            id: "puppy_wait_lie",
            profile: HabitProfile::Puppy,
            pose: "sit",
            anim: "wait-lie",
            mood: "cozy",
            bubble_kind: "care",
            lines: &["乖乖趴下等你忙完，绝对不吵你哦", "我就在旁边守着你，随时叫我 🐾"],
            weight: 22,
            cooldown_secs: 90,
            duration_ms: 2500,
            condition: HabitTriggerCondition {
                min_idle_secs: 35,
                min_affection: 0,
                allowed_locations: &[
                    HabitLocation::Floor,
                    HabitLocation::WindowTop,
                    HabitLocation::ZmemoWindow,
                ],
                allowed_moods: &[],
                allowed_times: &[],
                requires_cursor: false,
                requires_zmemo_open: false,
                requires_recent_return: false,
                is_mischief: false,
                in_window_supported: true,
            },
            effect: HabitEffect::AnimateOnly,
        },
        HabitSpec {
            id: "puppy_yawn_awake",
            profile: HabitProfile::Puppy,
            pose: "sit",
            anim: "yawn",
            mood: "cozy",
            bubble_kind: "chat",
            lines: &[
                "嗷呜——打个大哈欠，精神回来啦！",
                "哈欠打完甩甩耳朵，继续陪你加油 🐾",
            ],
            weight: 18,
            cooldown_secs: 75,
            duration_ms: 2150,
            condition: HabitTriggerCondition {
                min_idle_secs: 24,
                min_affection: 0,
                allowed_locations: &[],
                allowed_moods: &[],
                allowed_times: &[],
                requires_cursor: false,
                requires_zmemo_open: false,
                requires_recent_return: false,
                is_mischief: false,
                in_window_supported: true,
            },
            effect: HabitEffect::AnimateOnly,
        },
        HabitSpec {
            id: "puppy_scratch_ear",
            profile: HabitProfile::Puppy,
            pose: "sit",
            anim: "scratch",
            mood: "cozy",
            bubble_kind: "chat",
            lines: &[
                "挠挠软乎乎的小耳朵，好舒服呀～",
                "后腿啪嗒啪嗒挠耳朵，顺便活动一下！",
            ],
            weight: 20,
            cooldown_secs: 65,
            duration_ms: 1650,
            condition: HabitTriggerCondition {
                min_idle_secs: 16,
                min_affection: 0,
                allowed_locations: &[],
                allowed_moods: &[],
                allowed_times: &[],
                requires_cursor: false,
                requires_zmemo_open: false,
                requires_recent_return: false,
                is_mischief: false,
                in_window_supported: true,
            },
            effect: HabitEffect::AnimateOnly,
        },
        HabitSpec {
            id: "puppy_belly_roll",
            profile: HabitProfile::Puppy,
            pose: "happy",
            anim: "roll",
            mood: "happy",
            bubble_kind: "chat",
            lines: &[
                "翻肚皮求摸摸！今天也是元气满满的小狗 ✨",
                "咕噜咕噜打个滚，把好运滚到你桌边！",
            ],
            weight: 18,
            cooldown_secs: 80,
            duration_ms: 1400,
            condition: HabitTriggerCondition {
                min_idle_secs: 20,
                min_affection: 20,
                allowed_locations: &[],
                allowed_moods: &[],
                allowed_times: &[],
                requires_cursor: false,
                requires_zmemo_open: false,
                requires_recent_return: false,
                is_mischief: false,
                in_window_supported: true,
            },
            effect: HabitEffect::AnimateOnly,
        },
        HabitSpec {
            id: "puppy_wave_paw",
            profile: HabitProfile::Puppy,
            pose: "sit",
            anim: "wave",
            mood: "excited",
            bubble_kind: "chat",
            lines: &[
                "汪！举起小爪子跟你击个掌 🐾",
                "招招爪爪～忙累了记得看看我哦！",
            ],
            weight: 18,
            cooldown_secs: 70,
            duration_ms: 1550,
            condition: HabitTriggerCondition {
                min_idle_secs: 15,
                min_affection: 0,
                allowed_locations: &[],
                allowed_moods: &[],
                allowed_times: &[],
                requires_cursor: false,
                requires_zmemo_open: false,
                requires_recent_return: false,
                is_mischief: false,
                in_window_supported: true,
            },
            effect: HabitEffect::AnimateOnly,
        },
        // ==================== PIXEL (handheld retro) ====================
        HabitSpec {
            id: "pixel_beep",
            profile: HabitProfile::Pixel,
            pose: "happy",
            anim: "pixel-beep",
            mood: "excited",
            bubble_kind: "chat",
            lines: &["♪ BEEP-BOOP! 像素元气 +1", "8-bit 待机巡航中 ▸"],
            weight: 28,
            cooldown_secs: 45,
            duration_ms: 1750,
            condition: HabitTriggerCondition {
                min_idle_secs: 15,
                min_affection: 0,
                allowed_locations: &[],
                allowed_moods: &[],
                allowed_times: &[],
                requires_cursor: false,
                requires_zmemo_open: false,
                requires_recent_return: false,
                is_mischief: false,
                in_window_supported: true,
            },
            effect: HabitEffect::AnimateOnly,
        },
        HabitSpec {
            id: "pixel_scan",
            profile: HabitProfile::Pixel,
            pose: "stand",
            anim: "pixel-scan",
            mood: "cozy",
            bubble_kind: "chat",
            lines: &["SCANNING... 今日待办雷达状态正常 ✓", "滴——像素扫描完毕，一切安好"],
            weight: 24,
            cooldown_secs: 60,
            duration_ms: 1800,
            condition: HabitTriggerCondition {
                min_idle_secs: 20,
                min_affection: 0,
                allowed_locations: &[],
                allowed_moods: &[],
                allowed_times: &[],
                requires_cursor: false,
                requires_zmemo_open: false,
                requires_recent_return: false,
                is_mischief: false,
                in_window_supported: true,
            },
            effect: HabitEffect::AnimateOnly,
        },
        HabitSpec {
            id: "pixel_charge",
            profile: HabitProfile::Pixel,
            pose: "sit",
            anim: "pixel-charge",
            mood: "cozy",
            bubble_kind: "care",
            lines: &["HP ████████ 100% 掌机充能完成 ⚡", "省电回血完毕，陪你继续打怪！"],
            weight: 22,
            cooldown_secs: 75,
            duration_ms: 1850,
            condition: HabitTriggerCondition {
                min_idle_secs: 30,
                min_affection: 0,
                allowed_locations: &[],
                allowed_moods: &[],
                allowed_times: &[],
                requires_cursor: false,
                requires_zmemo_open: false,
                requires_recent_return: false,
                is_mischief: false,
                in_window_supported: true,
            },
            effect: HabitEffect::AnimateOnly,
        },
        HabitSpec {
            id: "pixel_happy_roll",
            profile: HabitProfile::Pixel,
            pose: "happy",
            anim: "roll",
            mood: "excited",
            bubble_kind: "chat",
            lines: &[
                "FLIP! 360° 像素翻滚特技达成 ★",
                "DO A BARREL ROLL! 今日心情值 +10",
            ],
            weight: 18,
            cooldown_secs: 75,
            duration_ms: 1400,
            condition: HabitTriggerCondition {
                min_idle_secs: 20,
                min_affection: 0,
                allowed_locations: &[],
                allowed_moods: &[],
                allowed_times: &[],
                requires_cursor: false,
                requires_zmemo_open: false,
                requires_recent_return: false,
                is_mischief: false,
                in_window_supported: true,
            },
            effect: HabitEffect::AnimateOnly,
        },
        HabitSpec {
            id: "pixel_wave_hello",
            profile: HabitProfile::Pixel,
            pose: "sit",
            anim: "wave",
            mood: "happy",
            bubble_kind: "chat",
            lines: &[
                "HI PLAYER! 像素挥手致意中 👋",
                "BEEP~ 随时待命，有新备忘录叫我！",
            ],
            weight: 20,
            cooldown_secs: 65,
            duration_ms: 1550,
            condition: HabitTriggerCondition {
                min_idle_secs: 16,
                min_affection: 0,
                allowed_locations: &[],
                allowed_moods: &[],
                allowed_times: &[],
                requires_cursor: false,
                requires_zmemo_open: false,
                requires_recent_return: false,
                is_mischief: false,
                in_window_supported: true,
            },
            effect: HabitEffect::AnimateOnly,
        },
        HabitSpec {
            id: "pixel_sleepy_yawn",
            profile: HabitProfile::Pixel,
            pose: "sit",
            anim: "yawn",
            mood: "cozy",
            bubble_kind: "chat",
            lines: &[
                "YAWN... CPU 温度正好，伸展待机中 💤",
                "打个像素哈欠，自动清理缓存 100%",
            ],
            weight: 16,
            cooldown_secs: 85,
            duration_ms: 2150,
            condition: HabitTriggerCondition {
                min_idle_secs: 28,
                min_affection: 0,
                allowed_locations: &[],
                allowed_moods: &[],
                allowed_times: &[],
                requires_cursor: false,
                requires_zmemo_open: false,
                requires_recent_return: false,
                is_mischief: false,
                in_window_supported: true,
            },
            effect: HabitEffect::AnimateOnly,
        },
    ];

    /// Select the next contextually appropriate species habit from `HABIT_TABLE`.
    /// Enforces strict species isolation, cooldowns, non-repetition, `mischief_enabled`, and typing guard.
    pub fn select_habit(
        ctx: &HabitContext<'_>,
        now: Instant,
        cooldowns: &HashMap<&'static str, Instant>,
        last_habit_id: Option<&'static str>,
        roll: u64,
    ) -> Option<&'static HabitSpec> {
        // Never interrupt active user typing with habits
        if ctx.user_typing {
            return None;
        }

        let mut candidates: Vec<&'static HabitSpec> = Vec::new();
        for habit in HABIT_TABLE {
            if habit.profile != ctx.profile {
                continue;
            }
            let cond = &habit.condition;
            if cond.is_mischief && !ctx.mischief_enabled {
                continue;
            }
            if ctx.is_in_window && !cond.in_window_supported {
                continue;
            }
            if cond.requires_recent_return && !ctx.recent_return {
                continue;
            }
            if ctx.idle_secs < cond.min_idle_secs {
                continue;
            }
            if ctx.affection < cond.min_affection {
                continue;
            }
            if cond.requires_cursor && !ctx.has_cursor {
                continue;
            }
            if cond.requires_zmemo_open && !ctx.has_zmemo_open {
                continue;
            }
            if !cond.allowed_locations.is_empty() && !cond.allowed_locations.contains(&ctx.location) {
                continue;
            }
            if !cond.allowed_moods.is_empty() && !cond.allowed_moods.contains(&ctx.mood) {
                continue;
            }
            if !cond.allowed_times.is_empty() && !cond.allowed_times.contains(&ctx.time_band) {
                continue;
            }
            if let Some(&last_used) = cooldowns.get(habit.id) {
                if now.saturating_duration_since(last_used) < Duration::from_secs(habit.cooldown_secs)
                {
                    continue;
                }
            }
            candidates.push(habit);
        }

        if candidates.is_empty() {
            return None;
        }

        // Prevent consecutive repetition whenever any other candidate is eligible
        if let Some(prev_id) = last_habit_id {
            if candidates.len() > 1 {
                candidates.retain(|h| h.id != prev_id);
            }
        }

        // Prioritize return greeting immediately when user returns for Puppy!
        if ctx.recent_return {
            if let Some(greet) = candidates.iter().find(|h| h.condition.requires_recent_return) {
                return Some(*greet);
            }
        }

        let total_weight: u64 = candidates.iter().map(|h| h.weight as u64).sum();
        if total_weight == 0 {
            return candidates.first().copied();
        }
        let mut cursor = roll % total_weight;
        for habit in &candidates {
            let w = habit.weight as u64;
            if cursor < w {
                return Some(*habit);
            }
            cursor -= w;
        }
        candidates.last().copied()
    }
}

// ============================================================================
// Species-Specific Rest Pose Rotation Data Table & Adjacent State Machine
// ============================================================================

pub mod rest_pose {
    use super::habits::{HabitProfile, HabitTimeBand};
    use std::time::Duration;

    pub const REST_DWELL_MIN_SECS: u64 = 60;
    pub const REST_DWELL_MAX_SECS: u64 = 180;
    pub const AFTER_MOVE_STAND_MIN_SECS: u64 = 5;
    pub const AFTER_MOVE_STAND_MAX_SECS: u64 = 15;
    pub const RECENT_INTERACTION_WINDOW_SECS: u64 = 60;

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub enum RestPose {
        Stand,
        Sit,
        Lie,
    }

    impl RestPose {
        pub fn as_str(self) -> &'static str {
            match self {
                Self::Stand => "stand",
                Self::Sit => "sit",
                Self::Lie => "lie",
            }
        }

        pub fn parse(raw: &str) -> Option<Self> {
            match raw {
                "stand" => Some(Self::Stand),
                "sit" => Some(Self::Sit),
                "lie" => Some(Self::Lie),
                _ => None,
            }
        }

        fn order(self) -> i32 {
            match self {
                Self::Stand => 0,
                Self::Sit => 1,
                Self::Lie => 2,
            }
        }

        pub fn is_adjacent(self, other: Self) -> bool {
            (self.order() - other.order()).abs() == 1
        }
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum RestSettleKind {
        Preserve,
        AfterMove,
        ExplicitSit,
        EnterLie,
        Natural,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct RestPoseWeights {
        pub stand: u32,
        pub sit: u32,
        pub lie: u32,
    }

    impl RestPoseWeights {
        pub fn for_pose(self, pose: RestPose) -> u32 {
            match pose {
                RestPose::Stand => self.stand,
                RestPose::Sit => self.sit,
                RestPose::Lie => self.lie,
            }
        }

        pub fn total(self) -> u32 {
            self.stand + self.sit + self.lie
        }
    }

    #[derive(Debug, Clone, Copy)]
    pub struct RestPoseScale {
        pub stand: f64,
        pub sit: f64,
        pub lie: f64,
    }

    #[derive(Debug, Clone, Copy)]
    pub struct RestPoseProfileSpec {
        pub profile: HabitProfile,
        pub morning: RestPoseWeights,
        pub daytime: RestPoseWeights,
        pub evening: RestPoseWeights,
        pub late_night: RestPoseWeights,
        pub recent_scale: RestPoseScale,
    }

    impl RestPoseProfileSpec {
        pub fn weights_for_time(&self, time_band: HabitTimeBand) -> RestPoseWeights {
            match time_band {
                HabitTimeBand::Morning => self.morning,
                HabitTimeBand::Daytime => self.daytime,
                HabitTimeBand::Evening => self.evening,
                HabitTimeBand::LateNight => self.late_night,
            }
        }
    }

    /// Data-driven species rest-pose instinct table (mirrors frontend `src/lib/pet/restPose.ts`).
    pub const REST_POSE_TABLE: &[RestPoseProfileSpec] = &[
        RestPoseProfileSpec {
            profile: HabitProfile::Cat,
            morning: RestPoseWeights { stand: 18, sit: 42, lie: 40 },
            daytime: RestPoseWeights { stand: 6, sit: 28, lie: 66 },
            evening: RestPoseWeights { stand: 18, sit: 42, lie: 40 },
            late_night: RestPoseWeights { stand: 4, sit: 20, lie: 76 },
            recent_scale: RestPoseScale { stand: 1.15, sit: 1.1, lie: 0.9 },
        },
        RestPoseProfileSpec {
            profile: HabitProfile::Puppy,
            morning: RestPoseWeights { stand: 28, sit: 40, lie: 32 },
            daytime: RestPoseWeights { stand: 22, sit: 40, lie: 38 },
            evening: RestPoseWeights { stand: 26, sit: 40, lie: 34 },
            late_night: RestPoseWeights { stand: 14, sit: 36, lie: 50 },
            recent_scale: RestPoseScale { stand: 1.85, sit: 1.35, lie: 0.25 },
        },
        RestPoseProfileSpec {
            profile: HabitProfile::Pixel,
            morning: RestPoseWeights { stand: 70, sit: 22, lie: 8 },
            daytime: RestPoseWeights { stand: 70, sit: 22, lie: 8 },
            evening: RestPoseWeights { stand: 68, sit: 24, lie: 8 },
            late_night: RestPoseWeights { stand: 56, sit: 28, lie: 16 },
            recent_scale: RestPoseScale { stand: 1.15, sit: 1.0, lie: 0.5 },
        },
    ];

    #[derive(Debug, Clone, Copy)]
    pub struct RestPoseContext {
        pub profile: HabitProfile,
        pub time_band: HabitTimeBand,
        pub recent_interaction: bool,
        pub recent_return: bool,
        pub allow_lie: bool,
    }

    fn spec_for_profile(profile: HabitProfile) -> &'static RestPoseProfileSpec {
        REST_POSE_TABLE
            .iter()
            .find(|s| s.profile == profile)
            .unwrap_or(&REST_POSE_TABLE[0])
    }

    pub fn resolve_weights(ctx: &RestPoseContext) -> RestPoseWeights {
        let spec = spec_for_profile(ctx.profile);
        let base = spec.weights_for_time(ctx.time_band);
        let boosted = ctx.recent_interaction || ctx.recent_return;
        let scale = |value: u32, factor: f64| -> u32 {
            if value == 0 {
                0
            } else if boosted {
                ((value as f64) * factor).round().max(1.0) as u32
            } else {
                value
            }
        };
        RestPoseWeights {
            stand: scale(base.stand, spec.recent_scale.stand),
            sit: scale(base.sit, spec.recent_scale.sit),
            lie: if ctx.allow_lie {
                scale(base.lie, spec.recent_scale.lie)
            } else {
                0
            },
        }
    }

    /// Advance one adjacent step along `Stand <-> Sit <-> Lie` (never jumping `Stand <-> Lie`).
    pub fn pick_next_rest_pose(
        current: RestPose,
        ctx: &RestPoseContext,
        after_move_stand: bool,
        roll: u64,
    ) -> RestPose {
        if after_move_stand && current == RestPose::Stand {
            return RestPose::Sit;
        }
        match current {
            RestPose::Stand | RestPose::Lie => RestPose::Sit,
            RestPose::Sit => {
                if !ctx.allow_lie {
                    return RestPose::Stand;
                }
                let weights = resolve_weights(ctx);
                let total = (weights.stand + weights.lie) as u64;
                if total == 0 {
                    return RestPose::Lie;
                }
                if (roll % total) < weights.stand as u64 {
                    RestPose::Stand
                } else {
                    RestPose::Lie
                }
            }
        }
    }

    /// Pick a species-appropriate rest pose when settling from an active behavior or on boot.
    /// Avoids jumping directly between `Stand` and `Lie` when `from_pose` is known.
    pub fn pick_natural_rest_pose(
        ctx: &RestPoseContext,
        from_pose: Option<RestPose>,
        roll: u64,
    ) -> RestPose {
        let weights = resolve_weights(ctx);
        let total = weights.total() as u64;
        let mut picked = if total == 0 {
            RestPose::Sit
        } else {
            let mut cursor = roll % total;
            if cursor < weights.stand as u64 {
                RestPose::Stand
            } else {
                cursor -= weights.stand as u64;
                if cursor < weights.sit as u64 {
                    RestPose::Sit
                } else {
                    RestPose::Lie
                }
            }
        };
        if !ctx.allow_lie && picked == RestPose::Lie {
            picked = RestPose::Sit;
        }
        if let Some(prev) = from_pose {
            if (prev.order() - picked.order()).abs() > 1 {
                return RestPose::Sit;
            }
        }
        picked
    }

    /// Compute dwell duration before the next rest-pose transition.
    /// - After moving (`after_move_stand`): 5..=15s in `Stand`.
    /// - Normal rest: 60..=180s (1..=3 min), biased longer for species-favored poses.
    pub fn pick_rest_dwell(
        pose: RestPose,
        ctx: &RestPoseContext,
        after_move_stand: bool,
        roll: u64,
    ) -> Duration {
        let unit = ((roll % 10_000) as f64) / 10_000.0;
        if after_move_stand && pose == RestPose::Stand {
            let span = (AFTER_MOVE_STAND_MAX_SECS - AFTER_MOVE_STAND_MIN_SECS) as f64;
            let secs = AFTER_MOVE_STAND_MIN_SECS + (unit * span).round() as u64;
            return Duration::from_secs(secs.clamp(AFTER_MOVE_STAND_MIN_SECS, AFTER_MOVE_STAND_MAX_SECS));
        }
        let weights = resolve_weights(ctx);
        let total = weights.total().max(1) as f64;
        let share = (weights.for_pose(pose) as f64 / total).clamp(0.0, 1.0);
        let min_secs = REST_DWELL_MIN_SECS + (share * 60.0).round() as u64;
        let max_secs = (75 + (share * 105.0).round() as u64).max(min_secs);
        let secs = min_secs + (unit * (max_secs - min_secs) as f64).round() as u64;
        Duration::from_secs(secs.clamp(REST_DWELL_MIN_SECS, REST_DWELL_MAX_SECS))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::window::pet_physics::habits::*;

    fn user_dual_monitors() -> Vec<MonitorRect> {
        // User's exact macOS setup:
        // Primary Retina 1710x1107 @2x (normalized logical scale=1.0), menu bar 34pt
        let primary = MonitorRect {
            x: 0.0,
            y: 0.0,
            width: 1710.0,
            height: 1107.0,
            work_x: 0.0,
            work_y: 34.0,
            work_width: 1710.0,
            work_height: 1073.0,
            scale_factor: 1.0,
            is_primary: true,
        };
        // Left DELL 2560x1440 @1x, bottom-aligned (y = 1107 - 1440 = -333)
        let dell = MonitorRect {
            x: -2560.0,
            y: -333.0,
            width: 2560.0,
            height: 1440.0,
            work_x: -2560.0,
            work_y: -333.0,
            work_width: 2560.0,
            work_height: 1440.0,
            scale_factor: 1.0,
            is_primary: false,
        };
        vec![primary, dell]
    }

    #[test]
    fn gravity_lands_pet_cleanly_on_monitor_floor_with_velocity_proportional_impact() {
        let monitors = vec![MonitorRect::simple(0.0, 0.0, 1920.0, 1080.0, true)];

        // Short gentle drop
        let mut low = PetBody {
            x: 500.0,
            y: 1080.0 - PET_WINDOW_SIZE - 24.0,
            vy: 0.0,
            surface: PetSurface::Air,
            ..Default::default()
        };
        let mut landed_low = false;
        for _ in 0..120 {
            if step_air(&mut low, 1.0 / 60.0, &monitors, &[]) {
                landed_low = true;
                break;
            }
        }
        assert!(landed_low);
        assert_eq!(low.surface, PetSurface::Floor);
        assert_eq!(low.y, 1080.0 - PET_WINDOW_SIZE);

        // High drop -> significantly higher landing_impact squash
        let mut high = PetBody {
            x: 500.0,
            y: 200.0,
            vx: 120.0,
            vy: 0.0,
            surface: PetSurface::Air,
            ..Default::default()
        };
        let mut landed_high = false;
        for _ in 0..180 {
            if step_air(&mut high, 1.0 / 60.0, &monitors, &[]) {
                landed_high = true;
                break;
            }
        }
        assert!(landed_high);
        assert_eq!(high.surface, PetSurface::Floor);
        assert_eq!(high.y, 1080.0 - PET_WINDOW_SIZE);
        assert_eq!(high.anim, "land");
        assert!(
            high.landing_impact > low.landing_impact + 0.3,
            "high drop impact ({}) must exceed low drop impact ({})",
            high.landing_impact,
            low.landing_impact
        );
    }

    #[test]
    fn pet_lands_on_third_party_window_top_and_falls_when_window_disappears() {
        let monitors = vec![MonitorRect::simple(0.0, 0.0, 1920.0, 1080.0, true)];
        let chrome_window = ExternalWindowRect::external_with_key(300.0, 360.0, 900.0, 600.0, 701);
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

        // Third-party window moves by (+45, +20) -> pet tracks smoothly by window_key!
        let prev_x = body.x;
        let moved_chrome = ExternalWindowRect::external_with_key(345.0, 380.0, 900.0, 600.0, 701);
        assert!(!validate_supporting_surface(
            &mut body,
            &monitors,
            &[moved_chrome]
        ));
        assert!((body.x - (prev_x + 45.0)).abs() < 1e-6);
        assert_eq!(body.y, 380.0 - PET_WINDOW_SIZE);

        // Window closes -> transitions to Air and lands on monitor floor
        assert!(validate_supporting_surface(&mut body, &monitors, &[]));
        assert_eq!(body.surface, PetSurface::Air);
        let mut landed_on_floor = false;
        for _ in 0..180 {
            if step_air(&mut body, 1.0 / 60.0, &monitors, &[]) {
                landed_on_floor = true;
                break;
            }
        }
        assert!(landed_on_floor);
        assert_eq!(body.surface, PetSurface::Floor);
    }

    #[test]
    fn side_edge_occlusion_blocks_climbing_hidden_windows_behind_maximized_orca() {
        // Exact user macOS scenario: #1 Orca maximized on DELL covers Chrome/WeChat/Finder/Terminal!
        let monitors = user_dual_monitors();
        let orca = ExternalWindowRect::external_with_key(-2560.0, -303.0, 2560.0, 1410.0, 1);
        let chrome = ExternalWindowRect::external_with_key(-2173.0, -154.0, 1710.0, 1073.0, 2);
        let wechat = ExternalWindowRect::external_with_key(-1874.0, 34.0, 1135.0, 832.0, 3);
        let finder = ExternalWindowRect::external_with_key(-1638.0, 465.0, 920.0, 436.0, 5);
        let windows = [orca, chrome, wechat, finder];

        // Every hidden window's left and right edges MUST be reported occluded
        for (idx, w) in windows.iter().enumerate().skip(1) {
            let mid_y = w.y + w.height * 0.5;
            assert!(
                is_window_side_occluded(&windows, idx, DockSide::Left, mid_y, 40.0),
                "hidden window #{idx} left edge must be occluded by Orca"
            );
            assert!(
                !is_window_side_climbable(&windows, idx, &monitors, DockSide::Left, mid_y, PET_WINDOW_SIZE),
                "hidden window #{idx} left edge must NOT be climbable"
            );
            assert!(
                !is_window_side_climbable(&windows, idx, &monitors, DockSide::Right, mid_y, PET_WINDOW_SIZE),
                "hidden window #{idx} right edge must NOT be climbable"
            );
        }

        // Standing directly beside hidden WeChat's left edge on DELL -> attach MUST fail!
        let mut body = PetBody {
            x: -1874.0 - PET_WINDOW_SIZE + CLIMB_GRIP_INSET,
            y: 500.0,
            surface: PetSurface::Floor,
            ..Default::default()
        };
        assert!(!try_attach_window_climb(&mut body, &monitors, &windows, 36.0, true));
        assert!(find_nearest_visible_window_climb_target(&body, &monitors, &windows).is_none());
    }

    #[test]
    fn pet_climbs_visible_window_edge_up_mantles_over_top_and_climbs_down_without_teleport() {
        let monitors = vec![MonitorRect::simple(0.0, 0.0, 1920.0, 1080.0, true)];
        let ide = ExternalWindowRect::external_with_key(420.0, 260.0, 800.0, 620.0, 88);

        // Far from window -> direct attach MUST refuse (no teleport!)
        let mut far = PetBody {
            x: 100.0,
            y: 620.0,
            surface: PetSurface::Floor,
            ..Default::default()
        };
        assert!(!try_attach_window_climb(&mut far, &monitors, &[ide], 36.0, true));

        // Positioned right next to visible left edge -> attaches from current height
        let mut body = PetBody {
            x: 420.0 - PET_WINDOW_SIZE + CLIMB_GRIP_INSET - 10.0,
            y: 620.0,
            surface: PetSurface::Floor,
            ..Default::default()
        };
        let y_before = body.y;
        assert!(try_attach_window_climb(&mut body, &monitors, &[ide], 36.0, true));
        assert_eq!(body.surface, PetSurface::ClimbLeft);
        assert_eq!(body.facing, PetFacing::Right);
        assert!((body.y - y_before).abs() < 1e-6, "climb must start at current height");

        // Climb up with grip cadence (check max frame displacement!)
        let mut entered_mantle = false;
        let mut prev_pos = (body.center_x(), body.feet_y());
        for _ in 0..900 {
            let done = step_climb(&mut body, 1.0 / 60.0, &monitors, &[ide]);
            let cur_pos = (body.center_x(), body.feet_y());
            assert!(
                (cur_pos.0 - prev_pos.0).hypot(cur_pos.1 - prev_pos.1) <= 12.0,
                "climb step must never teleport"
            );
            prev_pos = cur_pos;
            if done {
                entered_mantle = body.mantle.is_some();
                break;
            }
        }
        assert!(entered_mantle, "reaching window top must trigger smooth mantle transition");

        // Complete mantle smoothly over multiple frames onto WindowTop
        let mut mantle_frames = 0;
        let mut finished_mantle = false;
        for _ in 0..60 {
            mantle_frames += 1;
            let done = step_mantle(&mut body, 1.0 / 60.0, &monitors, &[ide]);
            let cur_pos = (body.center_x(), body.feet_y());
            assert!(
                (cur_pos.0 - prev_pos.0).hypot(cur_pos.1 - prev_pos.1) <= 16.0,
                "mantle frame must move smoothly without large jump"
            );
            prev_pos = cur_pos;
            if done {
                finished_mantle = true;
                break;
            }
        }
        assert!(finished_mantle && mantle_frames >= 10, "mantle must span multiple frames");
        assert_eq!(body.surface, PetSurface::WindowTop);
        assert_eq!(body.y, ide.y - PET_WINDOW_SIZE);

        // Now climb back DOWN the left edge via smooth reverse-mantle (no single-frame snap)!
        assert!(try_start_window_climb_down(&mut body, &monitors, &[ide]));
        assert!(body.mantle.is_some());
        for _ in 0..60 {
            if step_mantle(&mut body, 1.0 / 60.0, &monitors, &[ide]) {
                break;
            }
        }
        assert!(body.mantle.is_none());
        assert_eq!(body.surface, PetSurface::ClimbLeft);
        assert_eq!(body.climb_dir, ClimbDirection::Down);
        let start_down_y = body.y;
        let mut detached = false;
        for _ in 0..1200 {
            if step_climb(&mut body, 1.0 / 60.0, &monitors, &[ide]) {
                detached = true;
                break;
            }
        }
        assert!(detached && body.y > start_down_y + 200.0);

        // A single stale window snapshot must not end the climb.
        let mut mid = PetBody {
            x: 420.0 - PET_WINDOW_SIZE + CLIMB_GRIP_INSET,
            y: 500.0,
            surface: PetSurface::Floor,
            ..Default::default()
        };
        assert!(try_attach_window_climb(&mut mid, &monitors, &[ide], 36.0, true));
        let front_blocker = ExternalWindowRect::external_with_key(300.0, 200.0, 500.0, 600.0, 99);
        let y = mid.y;
        for _ in 0..15 {
            assert!(!step_climb(&mut mid, 1.0 / 60.0, &monitors, &[front_blocker, ide]));
        }
        assert_eq!(mid.y, y);
        assert!(!step_climb(&mut mid, 1.0 / 60.0, &monitors, &[ide]));
        assert!(mid.y < y);
        let mut closed = mid.clone();
        assert!(step_climb(&mut closed, 0.02, &monitors, &[]));
        assert_eq!(closed.surface, PetSurface::Air);
        for _ in 0..14 {
            assert!(!step_climb(&mut mid, 0.02, &monitors, &[front_blocker, ide]));
        }
        assert!(step_climb(&mut mid, 0.02, &monitors, &[front_blocker, ide]));
        assert_eq!(mid.surface, PetSurface::Air);
    }

    #[test]
    fn screen_edge_climb_uses_scaled_work_area_on_windows() {
        let mut mon = MonitorRect::simple(0.0, 0.0, 2560.0, 1440.0, true);
        mon.work_y = 60.0;
        mon.work_height = 1380.0;
        mon.scale_factor = 1.5;
        let mut body = PetBody {
            x: 0.0,
            y: 320.0,
            window_size: 244.0,
            current_scale: 1.5,
            ..Default::default()
        };
        assert!(try_attach_screen_edge_climb(&mut body, &[mon]));
        assert_eq!(body.climb_dir, ClimbDirection::Up);
        assert!((0..600).any(|_| step_climb(&mut body, 0.02, &[mon], &[])));
        assert_eq!(body.y, 84.0);
    }

    #[test]
    fn climb_target_prefers_clear_path_and_perch_over_nearest_side() {
        let monitors = [MonitorRect::simple(0.0, 0.0, 1920.0, 1080.0, true)];
        let body = PetBody {
            x: 420.0 - PET_WINDOW_SIZE + CLIMB_GRIP_INSET,
            y: 1080.0 - PET_WINDOW_SIZE,
            ..Default::default()
        };
        let win = ExternalWindowRect::external_with_key(420.0, 240.0, 500.0, 840.0, 1);
        for front in [
            ExternalWindowRect::external_with_key(360.0, 512.0, 160.0, 100.0, 2),
            ExternalWindowRect::external_with_key(426.0, 180.0, 160.0, 100.0, 3),
        ] {
            let target = find_nearest_visible_window_climb_target(&body, &monitors, &[front, win]).unwrap();
            assert_eq!(target.kind, ClimbTargetKind::WindowEdge { window: win, side: DockSide::Right });
        }
    }

    #[test]
    fn screen_edge_climb_requires_proximity_starts_at_current_height_and_supports_climb_down() {
        let monitors = user_dual_monitors();

        // Far from outer edge -> MUST refuse direct attach (no teleport!)
        let mut far = PetBody {
            x: 400.0,
            y: 1107.0 - PET_WINDOW_SIZE,
            surface: PetSurface::Floor,
            ..Default::default()
        };
        assert!(!try_attach_screen_edge_climb(&mut far, &monitors));

        // Near right outer edge of Primary -> attaches at exact current height
        let mut body = PetBody {
            x: 1710.0 - PET_WINDOW_SIZE - 8.0,
            y: 1107.0 - PET_WINDOW_SIZE,
            surface: PetSurface::Floor,
            ..Default::default()
        };
        let initial_y = body.y;
        assert!(try_attach_screen_edge_climb(&mut body, &monitors));
        assert_eq!(body.surface, PetSurface::ClimbRight);
        assert_eq!(body.facing, PetFacing::Right);
        assert_eq!(body.y, initial_y, "must start climbing from current height");
        assert_eq!(body.climb_dir, ClimbDirection::Up);

        let mut reached = false;
        for _ in 0..1800 {
            if step_climb(&mut body, 1.0 / 60.0, &monitors, &[]) {
                reached = true;
                break;
            }
        }
        assert!(reached);
        assert_eq!(body.y, monitors[0].work_y + 16.0);

        // Already high on outer edge -> re-attaching chooses ClimbDirection::Down (no warp to 0.68!)
        let high_y = body.y;
        assert!(try_attach_screen_edge_climb(&mut body, &monitors));
        assert_eq!(body.y, high_y);
        assert_eq!(body.climb_dir, ClimbDirection::Down);
        let mut back_on_floor = false;
        for _ in 0..1800 {
            if step_climb(&mut body, 1.0 / 60.0, &monitors, &[]) {
                back_on_floor = true;
                break;
            }
        }
        assert!(back_on_floor);
        assert_eq!(body.surface, PetSurface::Floor);
    }

    #[test]
    fn screen_edge_climb_secondary_monitor_reaches_work_top_plus_16_and_climbs_down_only_near_top() {
        let monitors = user_dual_monitors();
        // Left secondary DELL monitor: work_x=-2560, work_y=-303, work_height=1410, scale=1.0
        let mut mid_height = PetBody {
            x: -2560.0,
            y: 120.0,
            surface: PetSurface::Floor,
            ..Default::default()
        };
        assert!(try_attach_screen_edge_climb(&mut mid_height, &monitors));
        assert_eq!(mid_height.surface, PetSurface::ClimbLeft);
        assert_eq!(mid_height.climb_dir, ClimbDirection::Up);
        assert!((0..1800).any(|_| step_climb(&mut mid_height, 1.0 / 60.0, &monitors, &[])));
        assert_eq!(mid_height.y, monitors[1].work_y + 16.0);

        // Within 48 logical px of top_target -> climbs DOWN
        let mut near_top = mid_height.clone();
        near_top.y = monitors[1].work_y + 16.0 + 36.0;
        assert!(try_attach_screen_edge_climb(&mut near_top, &monitors));
        assert_eq!(near_top.climb_dir, ClimbDirection::Down);
    }

    #[test]
    fn planned_climb_target_attaches_consistently_without_teleport_and_rejects_closed_window() {
        let monitors = [MonitorRect::simple(0.0, 0.0, 1920.0, 1080.0, true)];
        let win = ExternalWindowRect::external_with_key(420.0, 240.0, 500.0, 840.0, 11);
        let front_left_blocker =
            ExternalWindowRect::external_with_key(360.0, 512.0, 160.0, 100.0, 12);
        let windows = [front_left_blocker, win];

        let mut body = PetBody {
            x: 420.0 - PET_WINDOW_SIZE + CLIMB_GRIP_INSET,
            y: 1080.0 - PET_WINDOW_SIZE,
            surface: PetSurface::Floor,
            ..Default::default()
        };

        let target = find_nearest_visible_window_climb_target(&body, &monitors, &windows).unwrap();
        assert_eq!(
            target.kind,
            ClimbTargetKind::WindowEdge {
                window: win,
                side: DockSide::Right,
            }
        );

        // Far from planned Right side -> must refuse attach instead of teleporting or grabbing Left
        assert!(!try_attach_climb_target(
            &mut body,
            &target,
            &monitors,
            &windows,
            MAX_DIRECT_CLIMB_ATTACH_DIST,
        ));
        assert_eq!(body.surface, PetSurface::Floor);

        // After walking to planned approach_x -> attaches to the exact planned Right side
        body.x = target.approach_x - 8.0;
        let mut closed_body = body.clone();
        assert!(!try_attach_climb_target(
            &mut closed_body,
            &target,
            &monitors,
            &[front_left_blocker],
            MAX_DIRECT_CLIMB_ATTACH_DIST,
        ));
        assert!(try_attach_climb_target(
            &mut body,
            &target,
            &monitors,
            &windows,
            MAX_DIRECT_CLIMB_ATTACH_DIST,
        ));
        assert_eq!(body.surface, PetSurface::ClimbRight);
        assert_eq!(body.anchored_window, Some(win));
    }

    #[test]
    fn climb_target_skips_unreachable_outer_edge_but_preserves_adjacent_monitor_and_handles_tiny_windows()
    {
        // 1. Single monitor: window at x=50 has Left approach_x=-120 (unreachable on floor) -> picks Right
        let single = [MonitorRect::simple(0.0, 0.0, 1920.0, 1080.0, true)];
        let near_left_win = ExternalWindowRect::external_with_key(50.0, 240.0, 500.0, 840.0, 21);
        let mut pet = PetBody {
            x: 0.0,
            y: 1080.0 - PET_WINDOW_SIZE,
            surface: PetSurface::Floor,
            ..Default::default()
        };
        let target = find_nearest_visible_window_climb_target(&pet, &single, &[near_left_win])
            .expect("right side should remain reachable");
        assert_eq!(
            target.kind,
            ClimbTargetKind::WindowEdge {
                window: near_left_win,
                side: DockSide::Right,
            }
        );

        // 2. Dual monitors: Primary (0..1710) has left neighbor DELL (-2560..0), so Left approach_x=-120 IS reachable!
        let dual = user_dual_monitors();
        pet.y = 1107.0 - PET_WINDOW_SIZE;
        let dual_win = ExternalWindowRect::external_with_key(50.0, 240.0, 500.0, 867.0, 22);
        let dual_target = find_nearest_visible_window_climb_target(&pet, &dual, &[dual_win])
            .expect("adjacent monitor allows walking past seam to Left side");
        assert_eq!(
            dual_target.kind,
            ClimbTargetKind::WindowEdge {
                window: dual_win,
                side: DockSide::Left,
            }
        );

        // 3. Extremely short window on HiDPI display must never panic on sample_y clamping,
        // and a thin 12px mid-path front blocker must be detected without 32px sampling misses.
        let mut hidpi = MonitorRect::simple(0.0, 0.0, 2560.0, 1440.0, true);
        hidpi.scale_factor = 1.5;
        let tiny_win = ExternalWindowRect::external_with_key(420.0, 1100.0, 300.0, 4.0, 23);
        let thin_blocker = ExternalWindowRect::external_with_key(360.0, 520.0, 160.0, 12.0, 24);
        let main_win = ExternalWindowRect::external_with_key(420.0, 240.0, 500.0, 840.0, 25);
        let mut hidpi_pet = PetBody {
            x: 420.0 - PET_WINDOW_SIZE * 1.5 + CLIMB_GRIP_INSET * 1.5,
            y: 1440.0 - PET_WINDOW_SIZE * 1.5,
            current_scale: 1.5,
            surface: PetSurface::Floor,
            ..Default::default()
        };
        assert!(!try_attach_window_climb(&mut hidpi_pet, &[hidpi], &[tiny_win], 36.0, true));
        assert!(find_nearest_visible_window_climb_target(&hidpi_pet, &[hidpi], &[tiny_win]).is_none());

        let thin_pet = PetBody {
            x: 420.0 - PET_WINDOW_SIZE + CLIMB_GRIP_INSET,
            y: 1080.0 - PET_WINDOW_SIZE,
            surface: PetSurface::Floor,
            ..Default::default()
        };
        let thin_target = find_nearest_visible_window_climb_target(
            &thin_pet,
            &single,
            &[thin_blocker, main_win],
        )
        .unwrap();
        assert_eq!(
            thin_target.kind,
            ClimbTargetKind::WindowEdge {
                window: main_win,
                side: DockSide::Right,
            }
        );
    }

    #[test]
    fn keyed_window_loss_detaches_immediately_and_top_landing_occlusion_uses_grace_and_exact_key() {
        let monitors = [MonitorRect::simple(0.0, 0.0, 1920.0, 1080.0, true)];
        let ide = ExternalWindowRect::external_with_key(420.0, 260.0, 800.0, 620.0, 88);
        let same_origin_other =
            ExternalWindowRect::external_with_key(420.0, 260.0, 800.0, 620.0, 99);

        // 1. Keyed window disappears -> MUST detach immediately even if another window shares exact bounds
        let mut vanished = PetBody {
            x: 420.0 - PET_WINDOW_SIZE + CLIMB_GRIP_INSET,
            y: 500.0,
            surface: PetSurface::Floor,
            ..Default::default()
        };
        assert!(try_attach_window_climb(&mut vanished, &monitors, &[ide], 36.0, true));
        assert!(step_climb(&mut vanished, 0.02, &monitors, &[same_origin_other]));
        assert_eq!(vanished.surface, PetSurface::Air);

        // 2. Only the top landing spot is occluded (side edge x=420/424 stays clear; blocker starts at x=430):
        // brief (~280ms) occlusion holds and recovers into Mantle; sustained (300ms) reverses to Down.
        let top_only_blocker = ExternalWindowRect::external_with_key(430.0, 180.0, 160.0, 100.0, 91);
        let mut at_lip = PetBody {
            x: 420.0 - PET_WINDOW_SIZE + CLIMB_GRIP_INSET,
            y: ide.y + 40.0,
            surface: PetSurface::Floor,
            ..Default::default()
        };
        assert!(try_attach_window_climb(&mut at_lip, &monitors, &[ide], 36.0, true));
        at_lip.y = ide.y - PET_WINDOW_SIZE + 18.2;
        for _ in 0..14 {
            assert!(!step_climb(&mut at_lip, 0.02, &monitors, &[top_only_blocker, ide]));
            assert_eq!(at_lip.climb_dir, ClimbDirection::Up);
            assert!(at_lip.mantle.is_none());
        }
        let mut sustained = at_lip.clone();
        // Clearing transient top occlusion recovers into Mantle
        assert!(step_climb(&mut at_lip, 0.02, &monitors, &[ide]));
        assert!(at_lip.mantle.is_some());
        // Sustaining occlusion to 300ms reverses to Down without dropping to Air
        assert!(!step_climb(&mut sustained, 0.02, &monitors, &[top_only_blocker, ide]));
        assert_eq!(sustained.climb_dir, ClimbDirection::Down);
        assert_eq!(sustained.surface, PetSurface::ClimbLeft);

        // 3. Same-origin front window ahead of keyed `ide` must NOT steal `win_idx` at top check
        // (pet climbs Right edge at x=1220; front strip at (420, 260, 780, 30) covers Right landing cx=1181.4
        // while leaving Right edge x=1220/1216 completely unoccluded).
        let same_origin_top_strip =
            ExternalWindowRect::external_with_key(420.0, 260.0, 780.0, 30.0, 92);
        let mut right_lip = PetBody {
            x: ide.right() - CLIMB_GRIP_INSET,
            y: ide.y + 40.0,
            surface: PetSurface::Floor,
            ..Default::default()
        };
        assert!(try_attach_window_climb(&mut right_lip, &monitors, &[ide], 36.0, true));
        assert_eq!(right_lip.surface, PetSurface::ClimbRight);
        right_lip.y = ide.y - PET_WINDOW_SIZE + 18.2;
        for _ in 0..14 {
            assert!(!step_climb(&mut right_lip, 0.02, &monitors, &[same_origin_top_strip, ide]));
            assert!(right_lip.mantle.is_none(), "front same-origin window must block mantle");
        }
        assert!(!step_climb(&mut right_lip, 0.02, &monitors, &[same_origin_top_strip, ide]));
        assert_eq!(right_lip.climb_dir, ClimbDirection::Down);

        // 4. Unperchable window top (flush with screen work_y) reverses immediately without 300ms hold
        let flush_top_win = ExternalWindowRect::external_with_key(420.0, 10.0, 800.0, 620.0, 93);
        let mut unperchable = PetBody {
            x: 420.0 - PET_WINDOW_SIZE + CLIMB_GRIP_INSET,
            y: flush_top_win.y + 40.0,
            surface: PetSurface::Floor,
            ..Default::default()
        };
        assert!(try_attach_window_climb(&mut unperchable, &monitors, &[flush_top_win], 36.0, true));
        unperchable.y = flush_top_win.y - PET_WINDOW_SIZE + 18.2;
        assert!(!step_climb(&mut unperchable, 0.02, &monitors, &[flush_top_win]));
        assert_eq!(unperchable.climb_dir, ClimbDirection::Down);
    }

    #[test]
    fn cross_screen_floor_walk_handles_aligned_and_uneven_floors_with_arcs_zero_teleport() {
        // 1. User's exact dual monitors (Primary 1710x1107 + Left DELL -2560..-333..1107)
        let monitors = user_dual_monitors();
        let mut body = PetBody {
            x: 80.0,
            y: 1107.0 - PET_WINDOW_SIZE,
            facing: PetFacing::Left,
            surface: PetSurface::Floor,
            ..Default::default()
        };
        let mut prev = (body.center_x(), body.feet_y());
        for _ in 0..240 {
            step_floor_walk(&mut body, 1.0 / 60.0, &monitors);
            let cur = (body.center_x(), body.feet_y());
            assert!(
                (cur.0 - prev.0).hypot(cur.1 - prev.1) <= 10.0,
                "aligned cross-screen walk must never jump"
            );
            prev = cur;
        }
        assert!(body.center_x() < -80.0, "must cross onto left DELL monitor");

        // 2. Uneven floors: Primary has 80px bottom Dock (work_bottom=1027), DELL has work_bottom=1107!
        let mut uneven = user_dual_monitors();
        uneven[0].work_height = 993.0; // 34 + 993 = 1027 (80px HIGHER than DELL's 1107)

        // Walk RIGHT from lower DELL (1107) to higher Primary (1027) -> MUST jump smoothly in an arc!
        let mut climber = PetBody {
            x: -200.0,
            y: 1107.0 - PET_WINDOW_SIZE,
            facing: PetFacing::Right,
            surface: PetSurface::Floor,
            ..Default::default()
        };
        let mut jumped = false;
        let mut landed_higher = false;
        let mut prev_pos = (climber.center_x(), climber.feet_y());
        for _ in 0..420 {
            if climber.surface == PetSurface::Air {
                if step_air(&mut climber, 1.0 / 60.0, &uneven, &[]) {
                    landed_higher = true;
                    break;
                }
            } else {
                step_floor_walk(&mut climber, 1.0 / 60.0, &uneven);
                if climber.surface == PetSurface::Air {
                    jumped = true;
                }
            }
            let cur_pos = (climber.center_x(), climber.feet_y());
            let delta = (cur_pos.0 - prev_pos.0).hypot(cur_pos.1 - prev_pos.1);
            assert!(
                delta <= 32.0,
                "uneven floor jump-up must never teleport: delta={delta}"
            );
            prev_pos = cur_pos;
        }
        assert!(jumped, "walking to higher monitor floor must trigger parabolic jump arc");
        assert!(landed_higher, "jump arc must land on higher monitor floor");
        assert!(climber.center_x() > 0.0);
        assert!((climber.feet_y() - 1027.0).abs() < 1.0);

        // Walk LEFT from higher Primary (1027) to lower DELL (1107) -> MUST hop/drop smoothly in Air!
        climber.facing = PetFacing::Left;
        climber.x = 60.0;
        climber.y = 1027.0 - PET_WINDOW_SIZE;
        climber.vx = 0.0;
        climber.surface = PetSurface::Floor;
        let mut dropped = false;
        let mut landed_lower = false;
        let mut prev_pos2 = (climber.center_x(), climber.feet_y());
        for _ in 0..420 {
            if climber.surface == PetSurface::Air {
                if step_air(&mut climber, 1.0 / 60.0, &uneven, &[]) {
                    landed_lower = true;
                    break;
                }
            } else {
                step_floor_walk(&mut climber, 1.0 / 60.0, &uneven);
                if climber.surface == PetSurface::Air {
                    dropped = true;
                }
            }
            let cur_pos = (climber.center_x(), climber.feet_y());
            let delta = (cur_pos.0 - prev_pos2.0).hypot(cur_pos.1 - prev_pos2.1);
            assert!(
                delta <= 32.0,
                "uneven floor drop must never teleport: delta={delta}"
            );
            prev_pos2 = cur_pos;
        }
        assert!(dropped, "walking to lower monitor floor must drop smoothly via Air");
        assert!(landed_lower && climber.center_x() < 0.0);
        assert!((climber.feet_y() - 1107.0).abs() < 1.0);
    }

    #[test]
    fn cross_screen_chase_and_throw_work_across_uneven_horizontal_and_vertical_monitors() {
        // 1. User's uneven horizontal setup: chase from DELL upper band (-250, -240) to Primary (400, 300)
        // Previously blocked by `desktop_horizontal_bounds` invisible wall at x = 0!
        let monitors = user_dual_monitors();
        let mut body = PetBody {
            x: -250.0,
            y: -240.0,
            chasing_cursor: true,
            ..Default::default()
        };
        let target = (400.0, 300.0);
        let mut prev = (body.center_x(), body.feet_y());
        let mut reached = false;
        for _ in 0..600 {
            let moved = step_chase_cursor(&mut body, target, 1.0 / 60.0, &monitors);
            let cur = (body.center_x(), body.feet_y());
            assert!(
                (cur.0 - prev.0).hypot(cur.1 - prev.1) <= 10.0,
                "chase across uneven horizontal monitors must never teleport"
            );
            prev = cur;
            if !moved {
                reached = true;
                break;
            }
        }
        assert!(reached, "pet must cross from DELL upper band onto Primary without seam wall");
        assert!(body.center_x() > 300.0);

        // 2. Vertically stacked monitors: Top [0..1920, -1080..0] + Bottom [0..1920, 0..1080]
        let top_mon = MonitorRect::simple(0.0, -1080.0, 1920.0, 1080.0, false);
        let bot_mon = MonitorRect::simple(0.0, 0.0, 1920.0, 1080.0, true);
        let v_mons = vec![bot_mon, top_mon];

        // Chase UP from Bottom to Top
        let mut v_pet = PetBody {
            x: 800.0,
            y: 400.0,
            chasing_cursor: true,
            ..Default::default()
        };
        let mut reached_top = false;
        for _ in 0..600 {
            if !step_chase_cursor(&mut v_pet, (850.0, -500.0), 1.0 / 60.0, &v_mons) {
                reached_top = true;
                break;
            }
        }
        assert!(reached_top && v_pet.center_y() < -350.0, "must chase upward across vertical seam");

        // Drop from Top monitor falls straight through vertical seam onto Bottom monitor floor!
        v_pet.surface = PetSurface::Air;
        v_pet.vx = 0.0;
        v_pet.vy = 200.0;
        v_pet.y = -200.0;
        let mut landed_bottom = false;
        for _ in 0..240 {
            if step_air(&mut v_pet, 1.0 / 60.0, &v_mons, &[]) {
                landed_bottom = true;
                break;
            }
        }
        assert!(landed_bottom, "pet falling from top monitor must land on bottom monitor floor");
        assert_eq!(v_pet.feet_y(), 1080.0);
    }

    #[test]
    fn windows_mixed_dpi_crossing_and_monitor_unplug_recovery() {
        // Windows mixed DPI: Left 100% [0..1920, 0..1080] + Right 150% [1920..4480, 0..1540]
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
            is_primary: false,
        };
        let right_15x = MonitorRect {
            x: 1920.0,
            y: 0.0,
            width: 2560.0,
            height: 1600.0,
            work_x: 1920.0,
            work_y: 0.0,
            work_width: 2560.0,
            work_height: 1540.0,
            scale_factor: 1.5,
            is_primary: true,
        };
        let monitors = vec![right_15x, left_1x];

        // Walk right from 1x screen across seam onto 1.5x screen (lower floor -> drops smoothly & rescales!)
        let mut body = PetBody {
            x: 1800.0,
            y: 1040.0 - PET_WINDOW_SIZE,
            facing: PetFacing::Right,
            surface: PetSurface::Floor,
            current_scale: 1.0,
            ..Default::default()
        };
        let mut landed_right = false;
        for _ in 0..420 {
            if body.surface == PetSurface::Air {
                if step_air(&mut body, 1.0 / 60.0, &monitors, &[]) {
                    landed_right = true;
                    break;
                }
            } else {
                step_floor_walk(&mut body, 1.0 / 60.0, &monitors);
            }
        }
        assert!(landed_right, "pet must cross 1x -> 1.5x Windows seam and land on right floor");
        assert!((body.current_scale - 1.5).abs() < 1e-6);
        assert_eq!(body.feet_y(), 1540.0);

        // Unplug the left monitor while pet is sitting on it -> must immediately recover onto primary!
        let mut stranded = PetBody {
            x: -1400.0,
            y: 900.0,
            surface: PetSurface::Floor,
            ..Default::default()
        };
        let primary_only = vec![MonitorRect::simple(0.0, 0.0, 1710.0, 1107.0, true)];
        assert!(ensure_pet_on_visible_monitors(&mut stranded, &primary_only));
        assert!(stranded.x >= 0.0 && stranded.x + stranded.effective_window_size() <= 1710.0);
        assert!(stranded.y >= 0.0 && stranded.feet_y() <= 1107.0);
    }

    #[test]
    fn resize_keeping_feet_preserves_exact_feet_y_and_center_x_across_sizes() {
        let monitors = vec![MonitorRect::simple(0.0, 0.0, 1920.0, 1080.0, true)];
        let mut body = PetBody {
            x: 600.0,
            y: 1080.0 - PET_WINDOW_SIZE,
            surface: PetSurface::Floor,
            ..Default::default()
        };
        let orig_cx = body.center_x();
        let orig_feet = body.feet_y();

        for width in [100.0, 140.0, 180.0, 68.0] {
            body.resize_keeping_feet(width, &monitors);
            assert_eq!(body.sprite_width, width);
            assert_eq!(body.window_size, resolve_pet_window_size(width));
            assert!(
                (body.feet_y() - orig_feet).abs() < 1e-6,
                "feet_y jumped after resizing to {width}: got {} vs {}",
                body.feet_y(),
                orig_feet
            );
            assert!(
                (body.center_x() - orig_cx).abs() < 1e-6,
                "center_x shifted after resizing to {width}"
            );
        }
    }

    #[test]
    fn drag_pendulum_swings_with_horizontal_acceleration_and_damps_to_zero() {
        let mut body = PetBody::default();
        // Whip cursor rightward -> pet swings negatively (lags behind)
        for _ in 0..8 {
            step_drag_pendulum(&mut body, 1800.0, 1.0 / 60.0);
        }
        assert!(body.drag_tilt_deg < -4.0, "rightward whip must tilt pet negatively");
        assert!(body.drag_tilt_deg >= -32.0);

        // Hold steady -> pendulum damps back toward 0 deg
        for _ in 0..180 {
            step_drag_pendulum(&mut body, 0.0, 1.0 / 60.0);
        }
        assert!(body.drag_tilt_deg.abs() < 0.8, "pendulum must damp smoothly to rest");
    }

    #[test]
    fn species_habit_selector_enforces_isolation_cooldown_mischief_toggle_and_xiaoman_reuse() {
        assert_eq!(resolve_habit_profile("cat", "macos-native"), HabitProfile::Cat);
        assert_eq!(resolve_habit_profile("xiaoman", "macos-native"), HabitProfile::Cat);
        assert_eq!(resolve_habit_profile("puppy", "cloud-cat"), HabitProfile::Puppy);
        assert_eq!(resolve_habit_profile("pixel", "creamy-puppy"), HabitProfile::Pixel);
        assert_eq!(resolve_habit_profile("auto", "cloud-cat"), HabitProfile::Cat);
        assert_eq!(resolve_habit_profile("auto", "pixel-pet"), HabitProfile::Pixel);

        let t0 = Instant::now();
        let mut cooldowns = HashMap::new();

        // 1. Species isolation: Cat only picks cat_* habits, Puppy only puppy_*, Pixel only pixel_*
        for (profile, prefix) in [
            (HabitProfile::Cat, "cat_"),
            (HabitProfile::Puppy, "puppy_"),
            (HabitProfile::Pixel, "pixel_"),
        ] {
            let ctx = HabitContext {
                profile,
                idle_secs: 60,
                affection: 50,
                mood: "cozy",
                time_band: HabitTimeBand::Daytime,
                location: HabitLocation::Floor,
                has_cursor: true,
                has_zmemo_open: true,
                recent_return: false,
                mischief_enabled: true,
                user_typing: false,
                is_in_window: false,
            };
            for roll in 0..20 {
                let picked = select_habit(&ctx, t0, &cooldowns, None, roll * 13)
                    .expect("eligible habit");
                assert!(
                    picked.id.starts_with(prefix),
                    "expected {prefix}* for {profile:?}, got {}",
                    picked.id
                );
            }
        }

        // 2. Mischief toggle OFF -> NEVER picks any mischief habit!
        let cat_calm_ctx = HabitContext {
            profile: HabitProfile::Cat,
            idle_secs: 60,
            affection: 50,
            mood: "cozy",
            time_band: HabitTimeBand::Daytime,
            location: HabitLocation::ZmemoWindow,
            has_cursor: true,
            has_zmemo_open: true,
            recent_return: false,
            mischief_enabled: false,
            user_typing: false,
            is_in_window: false,
        };
        for roll in 0..50 {
            let picked = select_habit(&cat_calm_ctx, t0, &cooldowns, None, roll * 7)
                .expect("calm cat habit");
            assert!(
                !picked.condition.is_mischief,
                "mischief habit {} must NOT trigger when mischief_enabled=false",
                picked.id
            );
        }

        // 3. Cooldown enforcement & non-repetition
        let first = select_habit(&cat_calm_ctx, t0, &cooldowns, None, 0).expect("first");
        cooldowns.insert(first.id, t0);
        let second = select_habit(
            &cat_calm_ctx,
            t0 + Duration::from_secs(5),
            &cooldowns,
            Some(first.id),
            0,
        )
        .expect("second");
        assert_ne!(first.id, second.id, "must not repeat habit while on cooldown");

        // 4. Typing guard -> returns None while user is typing
        let typing_ctx = HabitContext {
            user_typing: true,
            ..cat_calm_ctx
        };
        assert!(select_habit(&typing_ctx, t0, &HashMap::new(), None, 0).is_none());

        // 5. Puppy return greeting fires immediately on recent_return
        let puppy_return_ctx = HabitContext {
            profile: HabitProfile::Puppy,
            idle_secs: 0,
            affection: 30,
            mood: "cozy",
            time_band: HabitTimeBand::Daytime,
            location: HabitLocation::Floor,
            has_cursor: true,
            has_zmemo_open: false,
            recent_return: true,
            mischief_enabled: false,
            user_typing: false,
            is_in_window: false,
        };
        let greet = select_habit(&puppy_return_ctx, t0, &HashMap::new(), None, 0)
            .expect("puppy return greeting");
        assert_eq!(greet.id, "puppy_greet_return");
    }

    #[test]
    fn zmemo_perch_jump_landing_movement_tracking_and_close_fall() {
        let monitors = vec![MonitorRect::simple(0.0, 0.0, 1920.0, 1080.0, true)];
        let compose = ExternalWindowRect::zmemo(700.0, 380.0, 336.0, 60.0, "compose", 42);
        let backdrop_os = ExternalWindowRect::external_with_key(200.0, 120.0, 1400.0, 860.0, 999);
        assert!(is_window_perchable(&monitors, &compose));

        let mut body = PetBody {
            x: 320.0,
            y: 1080.0 - PET_WINDOW_SIZE,
            surface: PetSurface::Floor,
            ..Default::default()
        };

        let (vx, vy) =
            compute_jump_to_perch(&body, &compose, &monitors).expect("jump velocity onto compose");
        body.vx = vx;
        body.vy = vy;
        body.surface = PetSurface::Air;

        let windows = [compose, backdrop_os];
        let mut landed = false;
        for _ in 0..240 {
            if step_air(&mut body, 1.0 / 60.0, &monitors, &windows) {
                landed = true;
                break;
            }
        }
        assert!(landed);
        assert_eq!(body.surface, PetSurface::WindowTop);
        assert_eq!(body.anchored_zmemo_type(), Some("compose"));
        assert_eq!(body.y, compose.y - PET_WINDOW_SIZE);

        let prev_x = body.x;
        let moved_focused_compose =
            ExternalWindowRect::zmemo(790.0, 356.0, 336.0, 84.0, "compose", 42);
        assert!(!validate_supporting_surface(
            &mut body,
            &monitors,
            &[moved_focused_compose, backdrop_os]
        ));
        assert!((body.x - (prev_x + 90.0)).abs() < 1e-6);
        assert_eq!(body.y, 356.0 - PET_WINDOW_SIZE);

        assert!(validate_supporting_surface(&mut body, &monitors, &[]));
        assert_eq!(body.surface, PetSurface::Air);
    }

    #[test]
    fn windows_hidpi_150_percent_pet_lands_and_perches_flush() {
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
        let scaled_pet = PET_WINDOW_SIZE * 1.5;

        let (init_x, init_y) = initial_pet_position(&monitors, Some((1000.0, 800.0)));
        assert_eq!(init_y, 1540.0 - scaled_pet);
        assert_eq!(pet_window_size_at(&monitors, init_x, init_y), scaled_pet);

        let mut body = PetBody {
            x: 600.0,
            y: 300.0,
            surface: PetSurface::Air,
            current_scale: 1.5,
            ..Default::default()
        };
        let mut landed_floor = false;
        for _ in 0..240 {
            if step_air(&mut body, 1.0 / 60.0, &monitors, &[]) {
                landed_floor = true;
                break;
            }
        }
        assert!(landed_floor);
        assert_eq!(body.surface, PetSurface::Floor);
        assert_eq!(body.y, 1540.0 - scaled_pet);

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
        assert!(landed_compose);
        assert_eq!(body.surface, PetSurface::WindowTop);
        assert_eq!(body.y, compose_phys.y - scaled_pet);
    }

    #[test]
    fn no_unanimated_large_displacement_across_all_motion_transitions() {
        let monitors = vec![
            MonitorRect {
                x: 0.0,
                y: 0.0,
                width: 1710.0,
                height: 1107.0,
                work_x: 0.0,
                work_y: 34.0,
                work_width: 1710.0,
                work_height: 1039.0,
                scale_factor: 1.0,
                is_primary: true,
            },
            MonitorRect {
                x: -2560.0,
                y: -333.0,
                width: 2560.0,
                height: 1440.0,
                work_x: -2560.0,
                work_y: -333.0,
                work_width: 2560.0,
                work_height: 1440.0,
                scale_factor: 1.0,
                is_primary: false,
            },
        ];
        let win = ExternalWindowRect::external_with_key(420.0, 420.0, 520.0, 653.0, 101);
        let windows = [win];
        let dt = 1.0 / 60.0;

        let mut body = PetBody {
            x: 120.0,
            y: 1073.0 - PET_WINDOW_SIZE,
            facing: PetFacing::Right,
            surface: PetSurface::Floor,
            ..Default::default()
        };

        let assert_no_jump = |label: &str, prev: (f64, f64), cur: (f64, f64), max_px: f64| {
            let delta = (cur.0 - prev.0).hypot(cur.1 - prev.1);
            assert!(
                delta <= max_px,
                "{label}: frame displacement {delta:.2}px exceeded max {max_px:.2}px (prev={prev:?}, cur={cur:?})"
            );
        };

        // Phase 1: Walk smoothly toward visible window edge, then attach & climb UP -> mantle -> WindowTop
        let target = find_nearest_visible_window_climb_target(&body, &monitors, &windows)
            .expect("must find visible window climb target");
        let mut prev = (body.center_x(), body.feet_y());
        let mut attached = false;
        for _ in 0..420 {
            if body.surface == PetSurface::Air {
                step_air(&mut body, dt, &monitors, &windows);
            } else if step_walk_toward_x(&mut body, target.approach_x, dt, &monitors, 10.0)
                == WalkTowardStatus::Arrived
            {
                attached = try_attach_window_climb(
                    &mut body,
                    &monitors,
                    &windows,
                    MAX_DIRECT_CLIMB_ATTACH_DIST,
                    true,
                );
                let cur = (body.center_x(), body.feet_y());
                assert_no_jump("attach_window_climb", prev, cur, 32.0);
                prev = cur;
                break;
            }
            let cur = (body.center_x(), body.feet_y());
            assert_no_jump("walk_to_window_edge", prev, cur, 12.0);
            prev = cur;
        }
        assert!(attached, "must attach once walked right next to window edge");

        let mut reached_top = false;
        for _ in 0..900 {
            if body.mantle.is_some() {
                if step_mantle(&mut body, dt, &monitors, &windows) {
                    reached_top = true;
                }
            } else {
                step_climb(&mut body, dt, &monitors, &windows);
            }
            let cur = (body.center_x(), body.feet_y());
            assert_no_jump("climb_and_mantle", prev, cur, 16.0);
            prev = cur;
            if reached_top {
                break;
            }
        }
        assert!(reached_top && body.surface == PetSurface::WindowTop);

        // Phase 2: Start climb DOWN from window top back to floor via smooth reverse-mantle (zero teleport!)
        assert!(try_start_window_climb_down(&mut body, &monitors, &windows));
        assert!(body.mantle.is_some());
        for _ in 0..900 {
            if body.surface == PetSurface::Floor {
                break;
            }
            if body.mantle.is_some() {
                step_mantle(&mut body, dt, &monitors, &windows);
            } else if body.surface == PetSurface::Air {
                step_air(&mut body, dt, &monitors, &windows);
            } else {
                step_climb(&mut body, dt, &monitors, &windows);
            }
            let cur = (body.center_x(), body.feet_y());
            assert_no_jump("climb_down_to_floor", prev, cur, 28.0);
            prev = cur;
        }
        assert_eq!(body.surface, PetSurface::Floor);

        // Phase 3: Cross-screen walk from Primary floor (1073) to DELL floor (1107) -> drop arc, zero jump
        body.facing = PetFacing::Left;
        for _ in 0..900 {
            if body.surface == PetSurface::Air {
                step_air(&mut body, dt, &monitors, &[]);
            } else {
                step_floor_walk(&mut body, dt, &monitors);
            }
            let cur = (body.center_x(), body.feet_y());
            assert_no_jump("cross_screen_walk_and_drop", prev, cur, 32.0);
            prev = cur;
            if body.surface == PetSurface::Floor && body.center_x() < -80.0 {
                break;
            }
        }
        assert!(body.center_x() < -80.0 && body.surface == PetSurface::Floor);

        // Phase 4: Walk back right across DELL (1107) -> Primary (1073) -> jump-up arc, zero jump
        body.facing = PetFacing::Right;
        for _ in 0..600 {
            if body.surface == PetSurface::Air {
                step_air(&mut body, dt, &monitors, &[]);
            } else {
                step_floor_walk(&mut body, dt, &monitors);
            }
            let cur = (body.center_x(), body.feet_y());
            assert_no_jump("cross_screen_jump_up", prev, cur, 32.0);
            prev = cur;
            if body.surface == PetSurface::Floor && body.center_x() > 80.0 {
                break;
            }
        }
        assert!(body.center_x() > 80.0 && body.surface == PetSurface::Floor);
    }

    #[test]
    fn rest_pose_rotation_only_transitions_between_adjacent_poses_and_respects_dwell_ranges() {
        use crate::window::pet_physics::rest_pose::*;

        let profiles = [HabitProfile::Cat, HabitProfile::Puppy, HabitProfile::Pixel];
        let bands = [
            HabitTimeBand::Morning,
            HabitTimeBand::Daytime,
            HabitTimeBand::Evening,
            HabitTimeBand::LateNight,
        ];

        for profile in profiles {
            for time_band in bands {
                let ctx = RestPoseContext {
                    profile,
                    time_band,
                    recent_interaction: false,
                    recent_return: false,
                    allow_lie: true,
                };

                // Multi-step walk through the rest-pose chain must NEVER jump Stand <-> Lie
                let mut cur = RestPose::Stand;
                for step in 0..200_u64 {
                    let after_move = step == 0;
                    let dwell = pick_rest_dwell(cur, &ctx, after_move, step * 997 + 13);
                    if after_move {
                        assert!(
                            dwell >= Duration::from_secs(AFTER_MOVE_STAND_MIN_SECS)
                                && dwell <= Duration::from_secs(AFTER_MOVE_STAND_MAX_SECS),
                            "after-move stand dwell {dwell:?} out of 5..=15s"
                        );
                    } else {
                        assert!(
                            dwell >= Duration::from_secs(REST_DWELL_MIN_SECS)
                                && dwell <= Duration::from_secs(REST_DWELL_MAX_SECS),
                            "idle dwell {dwell:?} out of 60..=180s for {profile:?}/{time_band:?}/{cur:?}"
                        );
                    }

                    let next = pick_next_rest_pose(cur, &ctx, after_move, step * 7919 + 31);
                    assert!(
                        cur.is_adjacent(next),
                        "non-adjacent transition {cur:?} -> {next:?} for {profile:?}/{time_band:?}"
                    );
                    if after_move {
                        assert_eq!(next, RestPose::Sit, "after-move stand must transition to sit");
                    }
                    cur = next;
                }

                // Natural settle from Stand must never jump straight to Lie, and vice versa
                for roll in 0..50_u64 {
                    assert_ne!(
                        pick_natural_rest_pose(&ctx, Some(RestPose::Stand), roll * 17),
                        RestPose::Lie
                    );
                    assert_ne!(
                        pick_natural_rest_pose(&ctx, Some(RestPose::Lie), roll * 17),
                        RestPose::Stand
                    );
                }

                // Compose mode (allow_lie = false) must NEVER choose Lie
                let no_lie_ctx = RestPoseContext {
                    allow_lie: false,
                    ..ctx
                };
                for roll in 0..50_u64 {
                    assert_ne!(
                        pick_next_rest_pose(RestPose::Sit, &no_lie_ctx, false, roll * 29),
                        RestPose::Lie
                    );
                    assert_ne!(
                        pick_natural_rest_pose(&no_lie_ctx, None, roll * 29),
                        RestPose::Lie
                    );
                }
            }
        }
    }

    #[test]
    fn rest_pose_species_weights_reflect_animal_instincts_and_time_or_interaction_shifts() {
        use crate::window::pet_physics::rest_pose::*;

        // Cat & Xiaoman share HabitProfile::Cat
        assert_eq!(resolve_habit_profile("xiaoman", "macos-native"), HabitProfile::Cat);

        let cat_day = resolve_weights(&RestPoseContext {
            profile: HabitProfile::Cat,
            time_band: HabitTimeBand::Daytime,
            recent_interaction: false,
            recent_return: false,
            allow_lie: true,
        });
        let cat_night = resolve_weights(&RestPoseContext {
            profile: HabitProfile::Cat,
            time_band: HabitTimeBand::LateNight,
            recent_interaction: false,
            recent_return: false,
            allow_lie: true,
        });
        let cat_morning = resolve_weights(&RestPoseContext {
            profile: HabitProfile::Cat,
            time_band: HabitTimeBand::Morning,
            recent_interaction: false,
            recent_return: false,
            allow_lie: true,
        });
        let cat_evening = resolve_weights(&RestPoseContext {
            profile: HabitProfile::Cat,
            time_band: HabitTimeBand::Evening,
            recent_interaction: false,
            recent_return: false,
            allow_lie: true,
        });

        // Cat loves lying most, then sitting, rarely standing; midday & late-night are lazier
        assert!(cat_day.lie > cat_day.sit && cat_day.sit > cat_day.stand);
        assert!(cat_night.lie > cat_day.lie);
        assert!(cat_morning.stand + cat_morning.sit > cat_day.stand + cat_day.sit);
        assert!(cat_evening.stand + cat_evening.sit > cat_night.stand + cat_night.sit);

        // Puppy sits and lies plenty, stands noticeably more than cats, and leans stand/sit after interaction/return
        let puppy_day = resolve_weights(&RestPoseContext {
            profile: HabitProfile::Puppy,
            time_band: HabitTimeBand::Daytime,
            recent_interaction: false,
            recent_return: false,
            allow_lie: true,
        });
        let puppy_recent = resolve_weights(&RestPoseContext {
            profile: HabitProfile::Puppy,
            time_band: HabitTimeBand::Daytime,
            recent_interaction: true,
            recent_return: false,
            allow_lie: true,
        });
        let puppy_return = resolve_weights(&RestPoseContext {
            profile: HabitProfile::Puppy,
            time_band: HabitTimeBand::Daytime,
            recent_interaction: false,
            recent_return: true,
            allow_lie: true,
        });
        assert!(puppy_day.stand > cat_day.stand * 2);
        assert!(puppy_day.sit + puppy_day.lie > puppy_day.stand * 2);
        assert!(puppy_recent.stand + puppy_recent.sit > puppy_recent.lie * 5);
        assert!(puppy_return.stand + puppy_return.sit > puppy_return.lie * 5);

        // Pixel primarily stands, occasionally sits, rarely folds into standby (`lie`)
        let pixel_day = resolve_weights(&RestPoseContext {
            profile: HabitProfile::Pixel,
            time_band: HabitTimeBand::Daytime,
            recent_interaction: false,
            recent_return: false,
            allow_lie: true,
        });
        assert!(pixel_day.stand > pixel_day.sit && pixel_day.sit > pixel_day.lie);

        // Simulated dwell-time distribution reflects each species' instinct
        let simulate_time = |profile: HabitProfile, time_band: HabitTimeBand| -> (u64, u64, u64) {
            let ctx = RestPoseContext {
                profile,
                time_band,
                recent_interaction: false,
                recent_return: false,
                allow_lie: true,
            };
            let mut cur = RestPose::Sit;
            let (mut stand_s, mut sit_s, mut lie_s) = (0_u64, 0_u64, 0_u64);
            let mut rng = 0x1234_5678_9ABC_DEF0_u64;
            for _ in 0..400 {
                rng ^= rng << 13;
                rng ^= rng >> 7;
                rng ^= rng << 17;
                let dwell = pick_rest_dwell(cur, &ctx, false, rng).as_secs();
                match cur {
                    RestPose::Stand => stand_s += dwell,
                    RestPose::Sit => sit_s += dwell,
                    RestPose::Lie => lie_s += dwell,
                }
                rng ^= rng << 13;
                rng ^= rng >> 7;
                rng ^= rng << 17;
                cur = pick_next_rest_pose(cur, &ctx, false, rng);
            }
            (stand_s, sit_s, lie_s)
        };

        let (cat_st, cat_si, cat_li) = simulate_time(HabitProfile::Cat, HabitTimeBand::Daytime);
        assert!(cat_li > cat_si && cat_si > cat_st, "cat time share: stand={cat_st} sit={cat_si} lie={cat_li}");

        let (pup_st, pup_si, pup_li) = simulate_time(HabitProfile::Puppy, HabitTimeBand::Daytime);
        assert!(pup_st > cat_st * 2, "puppy must stand more than cat");
        assert!(pup_si + pup_li > pup_st * 2, "puppy sits and lies plenty");

        let (px_st, px_si, px_li) = simulate_time(HabitProfile::Pixel, HabitTimeBand::Daytime);
        assert!(px_st > px_si && px_si > px_li, "pixel time share: stand={px_st} sit={px_si} lie={px_li}");
    }

    #[test]
    fn gait_follows_the_full_stroll_and_brakes_on_mixed_dpi_desktops() {
        for scale in [1.0, 1.5, 2.0] {
            let mut monitor = MonitorRect::simple(0.0, 0.0, 3840.0, 2160.0, true);
            monitor.scale_factor = scale;
            let mut body = PetBody {
                x: 200.0,
                y: monitor.height - PET_WINDOW_SIZE * scale,
                current_scale: scale,
                facing: PetFacing::Right,
                ..Default::default()
            };
            for tick in 0..396 {
                let braking = tick >= 380;
                let previous = body.gait_speed();
                step_floor_walk_with_braking(&mut body, 1.0 / 60.0, &[monitor], braking);
                let speed = body.to_dto().move_speed;
                if braking {
                    assert!(speed < previous || speed == 0.0);
                } else if tick >= 16 {
                    assert_eq!(speed, PET_WALK_SPEED);
                } else {
                    assert!(speed > 0.0 && speed >= previous);
                }
            }
            assert_eq!(body.gait_speed(), 0.0);
            assert_eq!(body.pose, "stand");
        }
    }

    #[test]
    fn chase_uses_both_axes_but_perch_walk_ignores_vertical_velocity() {
        let mut body = PetBody {
            pose: "walk".into(),
            surface: PetSurface::Air,
            vx: -120.0,
            vy: 160.0,
            current_scale: 2.0,
            ..Default::default()
        };
        assert_eq!(body.to_dto().move_speed, 100.0);
        body.surface = PetSurface::WindowTop;
        assert_eq!(body.to_dto().move_speed, 60.0);
        body.sleeping = true;
        assert_eq!(body.to_dto().move_speed, 0.0);
    }

    #[test]
    fn locomotion_run_walk_hysteresis_prevents_flicker_and_chase_cursor_switches_smoothly() {
        // 1. Entering run requires >= PET_RUN_ENTER_SPEED; leaving requires < PET_RUN_EXIT_SPEED
        assert_eq!(resolve_locomotion_anim("walk", PET_WALK_SPEED), "walk");
        assert_eq!(resolve_locomotion_anim("walk", PET_RUN_EXIT_SPEED), "walk");
        assert_eq!(resolve_locomotion_anim("walk", PET_RUN_ENTER_SPEED - 0.1), "walk");
        assert_eq!(resolve_locomotion_anim("walk", PET_RUN_ENTER_SPEED), "run");
        assert_eq!(resolve_locomotion_anim("walk", PET_CHASE_SPEED), "run");

        // Inside the deadband [EXIT, ENTER), oscillating speed NEVER flickers
        let mut anim = "walk";
        for &spd in &[116.0, 144.0, 120.0, 143.0, 118.0, 140.0] {
            anim = resolve_locomotion_anim(anim, spd);
            assert_eq!(anim, "walk", "must stay walk inside deadband at {spd}");
        }
        anim = resolve_locomotion_anim(anim, 160.0);
        assert_eq!(anim, "run");
        for &spd in &[144.0, 116.0, 143.0, 120.0, 115.0, 138.0] {
            anim = resolve_locomotion_anim(anim, spd);
            assert_eq!(anim, "run", "must stay run inside deadband at {spd}");
        }
        anim = resolve_locomotion_anim(anim, PET_RUN_EXIT_SPEED - 0.1);
        assert_eq!(anim, "walk");

        // 2. Real cursor chase accelerates into `run`, then slows back to `walk` on approach without flicker
        let monitors = vec![MonitorRect::simple(0.0, 0.0, 1920.0, 1080.0, true)];
        let mut body = PetBody {
            x: 100.0,
            y: 1080.0 - PET_WINDOW_SIZE,
            surface: PetSurface::Floor,
            ..Default::default()
        };
        let cursor = (900.0, 1080.0 - PET_WINDOW_SIZE * 0.35);
        let mut saw_run = false;
        let mut saw_slow_walk_after_run = false;
        let mut switches = 0_u32;
        let mut prev_anim = String::new();
        for _ in 0..360 {
            let moved = step_chase_cursor(&mut body, cursor, 1.0 / 60.0, &monitors);
            if !moved {
                break;
            }
            if body.anim != prev_anim {
                if !prev_anim.is_empty() {
                    switches += 1;
                }
                prev_anim = body.anim.clone();
            }
            if body.anim == "run" {
                saw_run = true;
            } else if saw_run && body.anim == "walk" {
                saw_slow_walk_after_run = true;
            }
        }
        assert!(saw_run, "cursor chase must accelerate into run anim");
        assert!(saw_slow_walk_after_run, "cursor chase must slow back to walk before stopping");
        assert!(switches <= 2, "hysteresis must prevent walk/run flicker, got {switches} switches");
    }

    #[test]
    fn bottom_strip_bounds_clamp_across_alignments_and_mixed_dpi_scales() {
        // 1. macOS 1.0 logical monitor (1920x1080, work_width=1920, pet_size=156)
        let mac_mon = MonitorRect::simple(0.0, 0.0, 1920.0, 1080.0, true);
        let (l_min, l_max) = compute_bottom_strip_x_bounds(&mac_mon, 156.0, 50, PetStripAlign::Left);
        assert!((l_min - 0.0).abs() < 1e-6);
        assert!((l_max - (960.0 - 156.0)).abs() < 1e-6);

        let (c_min, c_max) =
            compute_bottom_strip_x_bounds(&mac_mon, 156.0, 50, PetStripAlign::Center);
        assert!((c_min - 480.0).abs() < 1e-6);
        assert!((c_max - (1440.0 - 156.0)).abs() < 1e-6);

        let (r_min, r_max) =
            compute_bottom_strip_x_bounds(&mac_mon, 156.0, 50, PetStripAlign::Right);
        assert!((r_min - 960.0).abs() < 1e-6);
        assert!((r_max - (1920.0 - 156.0)).abs() < 1e-6);

        // Clamping width_pct below 30 and above 100
        let (min30, max30) = compute_bottom_strip_x_bounds(&mac_mon, 156.0, 10, PetStripAlign::Left);
        let (min30_exact, max30_exact) =
            compute_bottom_strip_x_bounds(&mac_mon, 156.0, 30, PetStripAlign::Left);
        assert!((min30 - min30_exact).abs() < 1e-6);
        assert!((max30 - max30_exact).abs() < 1e-6);

        let (min100, max100) =
            compute_bottom_strip_x_bounds(&mac_mon, 156.0, 150, PetStripAlign::Center);
        assert!((min100 - 0.0).abs() < 1e-6);
        assert!((max100 - (1920.0 - 156.0)).abs() < 1e-6);

        // 2. Windows 1.5x HiDPI secondary monitor at x=1920, physical work_width=2880 (pet_size = 156 * 1.5 = 234)
        let win_hidpi = MonitorRect {
            x: 1920.0,
            y: 0.0,
            width: 2880.0,
            height: 1620.0,
            work_x: 1920.0,
            work_y: 0.0,
            work_width: 2880.0,
            work_height: 1560.0,
            scale_factor: 1.5,
            is_primary: false,
        };
        let pet_phys = PET_WINDOW_SIZE * 1.5; // 234.0
        let (h_min, h_max) =
            compute_bottom_strip_x_bounds(&win_hidpi, pet_phys, 60, PetStripAlign::Center);
        let expected_strip_w = 2880.0 * 0.60; // 1728.0
        let expected_left = 1920.0 + (2880.0 - expected_strip_w) * 0.5; // 2496.0
        assert!((h_min - expected_left).abs() < 1e-6);
        assert!((h_max - (expected_left + expected_strip_w - pet_phys)).abs() < 1e-6);

        // 3. Smooth bottom-strip walk returns smoothly into [min_x, max_x] without teleporting
        //    and bounces cleanly at both strip edges.
        let monitors = vec![win_hidpi];
        let mut body = PetBody {
            x: 1960.0, // outside left of center strip (h_min = 2496)
            y: 1560.0 - pet_phys,
            facing: PetFacing::Left,
            surface: PetSurface::Floor,
            current_scale: 1.5,
            ..Default::default()
        };
        let mut prev_x = body.x;
        let mut entered = false;
        let mut hit_right = false;
        for _ in 0..1200 {
            let hit = step_bottom_strip_walk_with_braking(
                &mut body,
                1.0 / 30.0,
                &monitors,
                60,
                PetStripAlign::Center,
                false,
            );
            assert!(
                (body.x - prev_x).abs() <= 16.0,
                "bottom-strip return must slide smoothly with zero teleport (step delta={})",
                (body.x - prev_x).abs()
            );
            prev_x = body.x;
            assert_eq!(body.surface, PetSurface::Floor);
            assert!((body.y - (1560.0 - pet_phys)).abs() < 1e-6);
            if body.x >= h_min - 0.5 && body.x <= h_max + 0.5 {
                entered = true;
            }
            if entered && hit {
                hit_right = true;
                assert!(body.x >= h_min - 1e-6 && body.x <= h_max + 1e-6);
                break;
            }
        }
        assert!(entered, "pet must smoothly walk into the bottom strip");
        assert!(hit_right, "pet must bounce at strip boundary");
    }

    #[test]
    fn cursor_chase_crosses_uneven_monitor_seam_without_deadlock() {
        // Left monitor is taller (0..1080), Right monitor has shorter work area (40..860).
        // Chasing a cursor near the bottom OR top of the Right monitor previously deadlocked
        // forever against the seam once `dy` reached 0 outside the neighbor's vertical corridor.
        let left = MonitorRect {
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
        let right = MonitorRect {
            x: 1920.0,
            y: 0.0,
            width: 1920.0,
            height: 900.0,
            work_x: 1920.0,
            work_y: 40.0,
            work_width: 1920.0,
            work_height: 820.0,
            scale_factor: 1.0,
            is_primary: false,
        };
        let monitors = vec![left, right];

        // 1. Lower band deadlock regression: pet near Left floor chasing near Right floor
        let mut body_low = PetBody {
            x: 1740.0,
            y: 880.0,
            chasing_cursor: true,
            ..Default::default()
        };
        let target_low = (2250.0, 820.0);
        let mut prev = (body_low.center_x(), body_low.feet_y());
        let mut reached_low = false;
        for _ in 0..600 {
            let moving = step_chase_cursor_with_stop_dist(
                &mut body_low,
                target_low,
                1.0 / 60.0,
                &monitors,
                48.0,
            );
            let cur = (body_low.center_x(), body_low.feet_y());
            assert!(
                (cur.0 - prev.0).hypot(cur.1 - prev.1) <= 10.0,
                "uneven seam corridor slide must stay smooth without teleports"
            );
            prev = cur;
            if !moving {
                reached_low = true;
                break;
            }
        }
        assert!(reached_low, "pet must cross lower uneven seam without deadlocking");
        assert!(body_low.center_x() > 2150.0);

        // 2. Upper band deadlock regression: pet at Left top chasing near Right top work_y
        let mut body_high = PetBody {
            x: 1740.0,
            y: 0.0,
            chasing_cursor: true,
            ..Default::default()
        };
        let target_high = (2250.0, 120.0);
        let mut prev_h = (body_high.center_x(), body_high.feet_y());
        let mut reached_high = false;
        for _ in 0..600 {
            let moving = step_chase_cursor_with_stop_dist(
                &mut body_high,
                target_high,
                1.0 / 60.0,
                &monitors,
                48.0,
            );
            let cur = (body_high.center_x(), body_high.feet_y());
            assert!((cur.0 - prev_h.0).hypot(cur.1 - prev_h.1) <= 10.0);
            prev_h = cur;
            if !moving {
                reached_high = true;
                break;
            }
        }
        assert!(reached_high, "pet must cross upper uneven seam without deadlocking");
        assert!(body_high.center_x() > 2150.0);
    }

    #[test]
    fn mid_air_jump_crosses_uneven_height_monitor_seam_without_bounce() {
        // Left monitor sits lower (y=200..1280, floor=1240); Right monitor sits higher (y=0..900, floor=860).
        let left = MonitorRect {
            x: 0.0,
            y: 200.0,
            width: 1920.0,
            height: 1080.0,
            work_x: 0.0,
            work_y: 200.0,
            work_width: 1920.0,
            work_height: 1040.0,
            scale_factor: 1.0,
            is_primary: true,
        };
        let right = MonitorRect {
            x: 1920.0,
            y: 0.0,
            width: 1920.0,
            height: 900.0,
            work_x: 1920.0,
            work_y: 0.0,
            work_width: 1920.0,
            work_height: 860.0,
            scale_factor: 1.0,
            is_primary: false,
        };
        let monitors = vec![left, right];

        // 1. Rising ballistic jump from lower Left floor up onto higher Right floor
        let mut rising = PetBody {
            x: 1720.0,
            y: 1240.0 - PET_WINDOW_SIZE,
            surface: PetSurface::Floor,
            ..Default::default()
        };
        let (vx, vy) = compute_jump_to_point(&rising, 2140.0, 860.0, &monitors)
            .expect("reachable jump up across uneven seam must succeed");
        rising.vx = vx;
        rising.vy = vy;
        rising.surface = PetSurface::Air;

        let mut landed_right = false;
        for _ in 0..300 {
            let landed = step_air(&mut rising, 1.0 / 60.0, &monitors, &[]);
            if landed {
                landed_right = true;
                break;
            }
            assert!(
                rising.vx > 0.0,
                "rising jump across uneven seam must never bounce off an invisible wall (vx={})",
                rising.vx
            );
        }
        assert!(landed_right, "rising jump must land cleanly on higher Right monitor");
        assert_eq!(rising.surface, PetSurface::Floor);
        assert!(rising.center_x() > 1920.0);
        assert!((rising.feet_y() - 860.0).abs() < 1e-6);

        // 2. Descending jump from upper band of higher Right monitor down onto lower-offset Left monitor
        let mut descending = PetBody {
            x: 1940.0,
            y: 20.0,
            vx: -260.0,
            vy: 40.0,
            surface: PetSurface::Air,
            ..Default::default()
        };
        let mut landed_left = false;
        for _ in 0..300 {
            let landed = step_air(&mut descending, 1.0 / 60.0, &monitors, &[]);
            if landed {
                landed_left = true;
                break;
            }
            assert!(
                descending.vx < 0.0,
                "descending jump into lower-offset neighbor must never bounce (vx={})",
                descending.vx
            );
        }
        assert!(landed_left, "descending jump must land cleanly on lower Left monitor");
        assert!(descending.center_x() < 1920.0);
        assert!((descending.feet_y() - 1240.0).abs() < 1e-6);

        // 3. Unreachable extreme cross-desktop jump returns None instead of launching a doomed arc
        assert!(
            compute_jump_to_point(&rising, rising.center_x() + 12000.0, 860.0, &monitors).is_none()
        );
    }

    #[test]
    fn mixed_dpi_spanning_window_perch_preserves_feet_and_stays_in_visible_monitors() {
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
        let right_15x_short = MonitorRect {
            x: 1920.0,
            y: 0.0,
            width: 1920.0,
            height: 800.0,
            work_x: 1920.0,
            work_y: 0.0,
            work_width: 1920.0,
            work_height: 800.0,
            scale_factor: 1.5,
            is_primary: false,
        };
        let monitors = vec![left_1x, right_15x_short];

        // 1. Spanning window at y=500 (visible on BOTH 1.0x Left and 1.5x Right; midpoint 2000 is on Right!)
        let span_win = ExternalWindowRect::external_with_key(1400.0, 500.0, 1200.0, 260.0, 77);
        let mut body = PetBody {
            x: 1560.0,
            y: 500.0 - PET_WINDOW_SIZE,
            facing: PetFacing::Right,
            surface: PetSurface::WindowTop,
            anchored_window: Some(span_win),
            current_scale: 1.0,
            ..Default::default()
        };

        // Must sample scale at pet's horizontal position (1.0x), NOT window midpoint (1.5x)
        assert!(!validate_supporting_surface(&mut body, &monitors, &[span_win]));
        assert!((body.current_scale - 1.0).abs() < 1e-6);
        assert!((body.feet_y() - 500.0).abs() < 1e-6);

        // Walk across the mixed-DPI seam onto the Right 1.5x portion -> feet stay glued to y=500
        let mut crossed_to_15x = false;
        for _ in 0..400 {
            let _ = step_window_top_walk_with_braking(
                &mut body,
                1.0 / 60.0,
                &monitors,
                &[span_win],
                false,
            );
            assert!(
                (body.feet_y() - 500.0).abs() < 1e-6,
                "feet must stay flush on spanning window top across mixed-DPI seam, got {}",
                body.feet_y()
            );
            if body.center_x() > 1920.0 {
                assert!((body.current_scale - 1.5).abs() < 1e-6);
                crossed_to_15x = true;
                break;
            }
        }
        assert!(crossed_to_15x, "pet must walk across mixed-DPI spanning window onto 1.5x side");

        // 2. Spanning window at y=880 (visible on Left 0..1080, OFF-SCREEN below shorter Right 0..800!)
        let low_span = ExternalWindowRect::external_with_key(1200.0, 880.0, 1200.0, 180.0, 88);
        let mut low_body = PetBody {
            x: 1650.0,
            y: 880.0 - PET_WINDOW_SIZE,
            facing: PetFacing::Right,
            surface: PetSurface::WindowTop,
            anchored_window: Some(low_span),
            current_scale: 1.0,
            ..Default::default()
        };
        let mut turned_at_visible_edge = false;
        for _ in 0..240 {
            let hit = step_window_top_walk_with_braking(
                &mut low_body,
                1.0 / 60.0,
                &monitors,
                &[low_span],
                false,
            );
            assert!(
                low_body.x + low_body.effective_window_size() <= 1920.0 + 1e-6,
                "pet must never walk off-screen beneath a shorter adjacent monitor (right={})",
                low_body.x + low_body.effective_window_size()
            );
            if hit && low_body.facing == PetFacing::Left {
                turned_at_visible_edge = true;
                break;
            }
        }
        assert!(
            turned_at_visible_edge,
            "pet must turn around at the visible monitor boundary on a low spanning window"
        );
    }

    #[test]
    fn screen_edge_climb_drops_cleanly_when_monitor_index_shifts_on_unplug() {
        let left = MonitorRect::simple(-1920.0, 0.0, 1920.0, 1080.0, false);
        let right = MonitorRect::simple(0.0, 0.0, 1920.0, 1080.0, true);
        let dual = vec![left, right];

        let mut body = PetBody {
            x: -1920.0,
            y: 500.0,
            surface: PetSurface::Floor,
            ..Default::default()
        };
        assert!(try_attach_screen_edge_climb(&mut body, &dual));
        assert_eq!(body.surface, PetSurface::ClimbLeft);
        assert_eq!(
            body.screen_edge_climb.map(|e| (e.monitor_index, e.side)),
            Some((0, DockSide::Left))
        );

        // Unplug Left monitor: Right shifts into index 0 (whose Left edge at x=0 is now an outer edge).
        // Validation MUST detect the horizontal mismatch (>48px) and drop cleanly instead of warping!
        let remaining = vec![right];
        assert!(
            validate_supporting_surface(&mut body, &remaining, &[]),
            "shifted monitor index after unplug must invalidate stale ScreenEdgeClimb"
        );
        assert_eq!(body.surface, PetSurface::Air);
        assert!(body.screen_edge_climb.is_none());

        // Recovery pulls the pet cleanly onto the remaining monitor
        assert!(ensure_pet_on_visible_monitors(&mut body, &remaining));
        assert!(body.x >= 0.0 && body.x + body.effective_window_size() <= 1920.0);
    }
}
