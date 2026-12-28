pub const DRAWER_EXPANDED_WIDTH: f64 = 348.0;
pub const DRAWER_EXPANDED_HEIGHT: f64 = 580.0;
pub const DRAWER_MIN_WIDTH: f64 = 300.0;
pub const DRAWER_MAX_WIDTH: f64 = 640.0;
pub const DRAWER_MIN_HEIGHT: f64 = 400.0;
pub const DRAWER_MAX_HEIGHT: f64 = 920.0;
pub const DRAWER_COLLAPSED_WIDTH: f64 = 6.0;
pub const DRAWER_COLLAPSED_WIDTH_WIDE: f64 = 10.0;
pub const DRAWER_COLLAPSED_HEIGHT: f64 = 136.0;
pub const DRAWER_PEEK_WIDTH: f64 = 36.0;
pub const DRAWER_PEEK_HEIGHT: f64 = 180.0;
pub const DRAWER_WORK_AREA_MARGIN: f64 = 16.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DrawerDimensions {
    pub expanded_width: f64,
    pub expanded_height: f64,
    pub collapsed_width: f64,
}

impl Default for DrawerDimensions {
    fn default() -> Self {
        Self {
            expanded_width: DRAWER_EXPANDED_WIDTH,
            expanded_height: DRAWER_EXPANDED_HEIGHT,
            collapsed_width: DRAWER_COLLAPSED_WIDTH,
        }
    }
}

impl DrawerDimensions {
    pub fn clamped(w: f64, h: f64, collapsed_w: f64) -> Self {
        let expanded_width = if w.is_finite() {
            w.clamp(DRAWER_MIN_WIDTH, DRAWER_MAX_WIDTH)
        } else {
            DRAWER_EXPANDED_WIDTH
        };
        let expanded_height = if h.is_finite() {
            h.clamp(DRAWER_MIN_HEIGHT, DRAWER_MAX_HEIGHT)
        } else {
            DRAWER_EXPANDED_HEIGHT
        };
        let collapsed_width = if collapsed_w.is_finite() && collapsed_w >= 8.0 {
            DRAWER_COLLAPSED_WIDTH_WIDE
        } else {
            DRAWER_COLLAPSED_WIDTH
        };
        Self {
            expanded_width,
            expanded_height,
            collapsed_width,
        }
    }
}

pub fn is_valid_resize_edge(edge: &str) -> bool {
    let (w, h) = resize_edge_axes(edge);
    w || h
}

/// Returns `(affects_width, affects_height)` for a drawer resize edge.
pub fn resize_edge_axes(edge: &str) -> (bool, bool) {
    match edge.trim().to_ascii_lowercase().as_str() {
        "e" | "w" => (true, false),
        "n" | "s" => (false, true),
        "ne" | "nw" | "se" | "sw" => (true, true),
        _ => (false, false),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrawerSizeMode {
    Expanded,
    Collapsed,
    Peek,
}

pub const STICKY_DEFAULT_WIDTH: f64 = 280.0;
pub const STICKY_DEFAULT_HEIGHT: f64 = 300.0;
pub const DOCK_PROXIMITY_THRESHOLD: f64 = 56.0;

/// Returns `(default_width, default_height, min_width, min_height)` for each sticky target type.
pub fn sticky_size_spec(target_type: &str) -> (f64, f64, f64, f64) {
    match target_type.trim().to_lowercase().as_str() {
        "group" => (292.0, 348.0, 240.0, 220.0),
        "list" => (300.0, 380.0, 250.0, 240.0),
        "compose" => (336.0, 144.0, 260.0, 140.0),
        _ => (280.0, 300.0, 220.0, 200.0),
    }
}

/// Tolerance in physical pixels when checking whether another monitor lies past an edge.
const SEAM_OVERLAP_TOLERANCE: f64 = 24.0;
/// Minimum vertical overlap in pixels for two monitors to share a horizontal seam band.
const MIN_VERTICAL_OVERLAP: f64 = 16.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DockSide {
    Left,
    Right,
}

impl DockSide {
    pub fn parse(raw: &str) -> Result<Self, String> {
        match raw.trim().to_lowercase().as_str() {
            "left" => Ok(Self::Left),
            "right" => Ok(Self::Right),
            _ => Err(format!("invalid dock side '{raw}': expected 'left' or 'right'")),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
        }
    }

    pub fn opposite(self) -> Self {
        match self {
            Self::Left => Self::Right,
            Self::Right => Self::Left,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MonitorRect {
    /// Full display bounds in virtual desktop physical coordinates (used for seam detection).
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    /// Usable work area excluding menu bar / dock / taskbar (used for window snapping).
    pub work_x: f64,
    pub work_y: f64,
    pub work_width: f64,
    pub work_height: f64,
    pub scale_factor: f64,
    pub is_primary: bool,
}

impl MonitorRect {
    pub fn simple(x: f64, y: f64, width: f64, height: f64, is_primary: bool) -> Self {
        Self {
            x,
            y,
            width,
            height,
            work_x: x,
            work_y: y,
            work_width: width,
            work_height: height,
            scale_factor: 1.0,
            is_primary,
        }
    }

    pub fn right(&self) -> f64 {
        self.x + self.width
    }

    pub fn bottom(&self) -> f64 {
        self.y + self.height
    }

    pub fn center_x(&self) -> f64 {
        self.x + self.width / 2.0
    }

    pub fn center_y(&self) -> f64 {
        self.y + self.height / 2.0
    }

    pub fn contains_point(&self, px: f64, py: f64) -> bool {
        px >= self.x && px <= self.right() && py >= self.y && py <= self.bottom()
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WindowRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl WindowRect {
    pub fn center(&self) -> (f64, f64) {
        (self.x + self.width / 2.0, self.y + self.height / 2.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ResolvedDrawerPlacement {
    pub monitor_index: usize,
    pub physical_x: i32,
    pub physical_y: i32,
    pub logical_width: f64,
    pub logical_height: f64,
    pub physical_width: u32,
    pub physical_height: u32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DockProximityResult {
    pub monitor_index: usize,
    pub side: DockSide,
    /// Distance in logical pixels to the nearest safe outer edge.
    pub distance: f64,
    /// Magnetic dock strength in `0.0..=1.0`, growing linearly within `threshold`.
    pub strength: f64,
}

pub fn vertical_overlap(a: &MonitorRect, b: &MonitorRect) -> f64 {
    let top = a.y.max(b.y);
    let bottom = a.bottom().min(b.bottom());
    (bottom - top).max(0.0)
}

/// Returns `true` if monitor `monitors[idx]` has an unobstructed outer edge on `side`
/// (i.e. not an inter-monitor seam where another monitor sits past that edge in the same
/// vertical band).
pub fn is_outer_edge(monitors: &[MonitorRect], idx: usize, side: DockSide) -> bool {
    let Some(m) = monitors.get(idx) else {
        return false;
    };

    for (j, other) in monitors.iter().enumerate() {
        if j == idx {
            continue;
        }
        if vertical_overlap(m, other) < MIN_VERTICAL_OVERLAP {
            continue;
        }
        match side {
            DockSide::Right => {
                // Another monitor lies past `m`'s right edge -> inter-monitor seam
                if other.x >= m.right() - SEAM_OVERLAP_TOLERANCE {
                    return false;
                }
            }
            DockSide::Left => {
                // Another monitor lies past `m`'s left edge -> inter-monitor seam
                if other.right() <= m.x + SEAM_OVERLAP_TOLERANCE {
                    return false;
                }
            }
        }
    }

    true
}

/// Find the monitor containing (or nearest to) `point`, falling back to primary or index 0.
pub fn find_preferred_monitor(monitors: &[MonitorRect], point: Option<(f64, f64)>) -> Option<usize> {
    if monitors.is_empty() {
        return None;
    }

    if let Some((px, py)) = point {
        if let Some(idx) = monitors.iter().position(|m| m.contains_point(px, py)) {
            return Some(idx);
        }
        let mut best_idx = 0;
        let mut best_dist = f64::INFINITY;
        for (i, m) in monitors.iter().enumerate() {
            let clamped_x = px.clamp(m.x, m.right());
            let clamped_y = py.clamp(m.y, m.bottom());
            let dx = px - clamped_x;
            let dy = py - clamped_y;
            let dist = dx * dx + dy * dy;
            if dist < best_dist {
                best_dist = dist;
                best_idx = i;
            }
        }
        return Some(best_idx);
    }

    monitors
        .iter()
        .position(|m| m.is_primary)
        .or(Some(0))
}

/// Select the safest monitor to dock onto `side`, strictly avoiding inter-monitor seams.
pub fn select_dock_monitor(
    monitors: &[MonitorRect],
    side: DockSide,
    current_center: Option<(f64, f64)>,
) -> Option<usize> {
    let preferred = find_preferred_monitor(monitors, current_center)?;
    if is_outer_edge(monitors, preferred, side) {
        return Some(preferred);
    }

    let pref_mon = &monitors[preferred];
    let safe_candidates: Vec<usize> = (0..monitors.len())
        .filter(|&i| is_outer_edge(monitors, i, side))
        .collect();

    if !safe_candidates.is_empty() {
        return safe_candidates.into_iter().min_by(|&a, &b| {
            let ma = &monitors[a];
            let mb = &monitors[b];
            // Prefer monitor in the same vertical row as preferred monitor
            let v_dist_a = (ma.center_y() - pref_mon.center_y()).abs();
            let v_dist_b = (mb.center_y() - pref_mon.center_y()).abs();
            v_dist_a
                .total_cmp(&v_dist_b)
                .then_with(|| mb.is_primary.cmp(&ma.is_primary))
                .then_with(|| {
                    let h_dist_a = (ma.center_x() - pref_mon.center_x()).abs();
                    let h_dist_b = (mb.center_x() - pref_mon.center_x()).abs();
                    h_dist_a.total_cmp(&h_dist_b)
                })
        });
    }

    // Degenerate fallback: extreme outer monitor along requested direction
    match side {
        DockSide::Right => (0..monitors.len()).max_by(|&a, &b| {
            monitors[a].right().total_cmp(&monitors[b].right())
        }),
        DockSide::Left => (0..monitors.len()).min_by(|&a, &b| {
            monitors[a].x.total_cmp(&monitors[b].x)
        }),
    }
}

/// Compute exact flush edge-docked placement for the unified single-window drawer.
pub fn compute_drawer_rect(
    monitors: &[MonitorRect],
    side: DockSide,
    collapsed: bool,
    current_rect: Option<WindowRect>,
) -> Option<ResolvedDrawerPlacement> {
    let mode = if collapsed {
        DrawerSizeMode::Collapsed
    } else {
        DrawerSizeMode::Expanded
    };
    compute_drawer_rect_for_mode(monitors, side, mode, current_rect)
}

/// Compute proximity to the nearest safe outer edge while dragging the drawer.
/// Returns logical distance and linear strength (`0.0` at `>= threshold`, `0.5` at `threshold / 2`, `1.0` at `0`).
pub fn compute_dock_proximity(
    monitors: &[MonitorRect],
    window_rect: WindowRect,
    threshold: f64,
) -> Option<DockProximityResult> {
    let idx = find_preferred_monitor(monitors, Some(window_rect.center()))?;
    let mon = &monitors[idx];
    let scale = if mon.scale_factor > 0.0 {
        mon.scale_factor
    } else {
        1.0
    };
    let eff_threshold = threshold.max(1.0);

    let mut best: Option<(usize, DockSide, f64)> = None;

    for side in [DockSide::Left, DockSide::Right] {
        if !is_outer_edge(monitors, idx, side) {
            continue;
        }
        let raw_dist = match side {
            DockSide::Left => (window_rect.x - mon.work_x).max(0.0),
            DockSide::Right => {
                ((mon.work_x + mon.work_width) - (window_rect.x + window_rect.width)).max(0.0)
            }
        };
        let logical_dist = raw_dist / scale;
        if best.map(|(_, _, d)| logical_dist < d).unwrap_or(true) {
            best = Some((idx, side, logical_dist));
        }
    }

    // Middle monitor in a 3+ horizontal setup: check outer edges of monitors sharing this row.
    if best.is_none() {
        for (other_idx, other) in monitors.iter().enumerate() {
            if other_idx == idx || vertical_overlap(mon, other) < MIN_VERTICAL_OVERLAP {
                continue;
            }
            let other_scale = if other.scale_factor > 0.0 {
                other.scale_factor
            } else {
                1.0
            };
            for side in [DockSide::Left, DockSide::Right] {
                if !is_outer_edge(monitors, other_idx, side) {
                    continue;
                }
                let raw_dist = match side {
                    DockSide::Left => (window_rect.x - other.work_x).abs(),
                    DockSide::Right => {
                        ((other.work_x + other.work_width) - (window_rect.x + window_rect.width))
                            .abs()
                    }
                };
                let logical_dist = raw_dist / other_scale;
                if best.map(|(_, _, d)| logical_dist < d).unwrap_or(true) {
                    best = Some((other_idx, side, logical_dist));
                }
            }
        }
    }

    let (monitor_index, side, distance) = best?;
    let strength = if distance >= eff_threshold {
        0.0
    } else {
        (1.0 - distance / eff_threshold).clamp(0.0, 1.0)
    };

    Some(DockProximityResult {
        monitor_index,
        side,
        distance,
        strength,
    })
}

/// Outcome of completing a drawer drag under V3 edge-only magnetic docking.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DragDropResolution {
    Docked {
        monitor_index: usize,
        side: DockSide,
    },
    Floating {
        x: f64,
        y: f64,
        nearest_side: DockSide,
    },
}

/// Gently clamp a freely dropped floating drawer `(x, y)` inside its current monitor's work area
/// without ever snapping or jumping to a screen edge.
pub fn clamp_floating_drawer_to_monitor(monitors: &[MonitorRect], rect: WindowRect) -> (f64, f64) {
    let Some(idx) = find_preferred_monitor(monitors, Some(rect.center())) else {
        return (rect.x, rect.y);
    };
    let mon = &monitors[idx];
    let max_x = (mon.work_x + mon.work_width - rect.width).max(mon.work_x);
    let max_y = (mon.work_y + mon.work_height - rect.height).max(mon.work_y);
    (rect.x.clamp(mon.work_x, max_x), rect.y.clamp(mon.work_y, max_y))
}

/// Resize a floating drawer strictly within its original monitor's usable work area using that
/// monitor's own DPI scale factor. Selecting the monitor from `current_rect.center()` BEFORE
/// changing width/height prevents expanding near an inter-monitor seam from shifting across to a
/// neighbouring monitor with stale DPI-scaled physical dimensions.
pub fn compute_floating_drawer_resize_on_current_monitor(
    monitors: &[MonitorRect],
    current_rect: WindowRect,
    dims: DrawerDimensions,
) -> WindowRect {
    let safe_dims = DrawerDimensions::clamped(
        dims.expanded_width,
        dims.expanded_height,
        dims.collapsed_width,
    );
    let Some(idx) = find_preferred_monitor(monitors, Some(current_rect.center())) else {
        return WindowRect {
            x: current_rect.x,
            y: current_rect.y,
            width: safe_dims.expanded_width,
            height: safe_dims.expanded_height,
        };
    };

    let mon = &monitors[idx];
    let scale = if mon.scale_factor > 0.0 {
        mon.scale_factor
    } else {
        1.0
    };
    let work_w = mon.work_width.max(1.0);
    let work_h = mon.work_height.max(1.0);
    let max_w_logical = ((work_w / scale) - DRAWER_WORK_AREA_MARGIN)
        .max(1.0)
        .min(DRAWER_MAX_WIDTH);
    let max_h_logical = ((work_h / scale) - DRAWER_WORK_AREA_MARGIN)
        .max(1.0)
        .min(DRAWER_MAX_HEIGHT);
    let target_w_phys = (safe_dims.expanded_width.min(max_w_logical) * scale)
        .round()
        .min(work_w)
        .max(1.0);
    let target_h_phys = (safe_dims.expanded_height.min(max_h_logical) * scale)
        .round()
        .min(work_h)
        .max(1.0);
    let max_x = (mon.work_x + work_w - target_w_phys).max(mon.work_x);
    let max_y = (mon.work_y + work_h - target_h_phys).max(mon.work_y);

    WindowRect {
        x: current_rect.x.clamp(mon.work_x, max_x),
        y: current_rect.y.clamp(mon.work_y, max_y),
        width: target_w_phys,
        height: target_h_phys,
    }
}

/// Decide on `drawer_drag_end` whether the drawer magnetically snaps to a safe outer edge
/// (`distance <= threshold`) or stays freely floating right where the user dropped it.
pub fn resolve_edge_only_drag_drop(
    monitors: &[MonitorRect],
    current_rect: WindowRect,
    previous_side: DockSide,
    threshold: f64,
) -> DragDropResolution {
    if let Some(prox) = compute_dock_proximity(monitors, current_rect, threshold) {
        if prox.distance <= threshold {
            return DragDropResolution::Docked {
                monitor_index: prox.monitor_index,
                side: prox.side,
            };
        }
        let (x, y) = clamp_floating_drawer_to_monitor(monitors, current_rect);
        return DragDropResolution::Floating {
            x,
            y,
            nearest_side: prox.side,
        };
    }

    let (x, y) = clamp_floating_drawer_to_monitor(monitors, current_rect);
    DragDropResolution::Floating {
        x,
        y,
        nearest_side: previous_side,
    }
}

/// Resolve the final `(monitor_index, side)` when the user finishes dragging the drawer.
/// Always keeps the drawer on the monitor where it was dropped whenever that monitor has at least
/// one safe outer edge (e.g., dropping onto the left external monitor docks Left and NEVER
/// teleports back to the previous monitor).
pub fn resolve_drag_drop_dock(
    monitors: &[MonitorRect],
    current_rect: WindowRect,
    previous_side: DockSide,
) -> Option<(usize, DockSide)> {
    let idx = find_preferred_monitor(monitors, Some(current_rect.center()))?;
    let mon = &monitors[idx];
    let left_outer = is_outer_edge(monitors, idx, DockSide::Left);
    let right_outer = is_outer_edge(monitors, idx, DockSide::Right);

    match (left_outer, right_outer) {
        (true, false) => Some((idx, DockSide::Left)),
        (false, true) => Some((idx, DockSide::Right)),
        (true, true) => {
            let dist_left = (current_rect.x - mon.work_x).max(0.0);
            let dist_right =
                ((mon.work_x + mon.work_width) - (current_rect.x + current_rect.width)).max(0.0);
            if (dist_left - dist_right).abs() < 1.0 {
                Some((idx, previous_side))
            } else if dist_left < dist_right {
                Some((idx, DockSide::Left))
            } else {
                Some((idx, DockSide::Right))
            }
        }
        (false, false) => {
            // Dropped on a middle monitor with seams on both sides -> snap to closest outer monitor in row.
            let mut best: Option<(usize, DockSide, f64)> = None;
            for (other_idx, other) in monitors.iter().enumerate() {
                if other_idx == idx || vertical_overlap(mon, other) < MIN_VERTICAL_OVERLAP {
                    continue;
                }
                for side in [DockSide::Left, DockSide::Right] {
                    if !is_outer_edge(monitors, other_idx, side) {
                        continue;
                    }
                    let dist = match side {
                        DockSide::Left => (current_rect.x - other.work_x).abs(),
                        DockSide::Right => ((other.work_x + other.work_width)
                            - (current_rect.x + current_rect.width))
                            .abs(),
                    };
                    let better = match best {
                        None => true,
                        Some((_, prev_best_side, prev_dist)) => {
                            if (dist - prev_dist).abs() < 1.0 {
                                side == previous_side && prev_best_side != previous_side
                            } else {
                                dist < prev_dist
                            }
                        }
                    };
                    if better {
                        best = Some((other_idx, side, dist));
                    }
                }
            }
            if let Some((m, s, _)) = best {
                Some((m, s))
            } else {
                select_dock_monitor(monitors, previous_side, Some(current_rect.center()))
                    .map(|m| (m, previous_side))
            }
        }
    }
}

/// Resolve `(monitor_index, side)` for Strategy A (hotkey/tray expand following cursor).
/// Keeps `preferred_side` if it is a safe outer edge on the cursor's monitor, otherwise switches
/// to that monitor's safe outer edge so the drawer opens right where the user is working.
pub fn resolve_cursor_expand_dock(
    monitors: &[MonitorRect],
    cursor: (f64, f64),
    preferred_side: DockSide,
) -> Option<(usize, DockSide)> {
    let idx = find_preferred_monitor(monitors, Some(cursor))?;
    if is_outer_edge(monitors, idx, preferred_side) {
        return Some((idx, preferred_side));
    }
    let alt = preferred_side.opposite();
    if is_outer_edge(monitors, idx, alt) {
        return Some((idx, alt));
    }
    select_dock_monitor(monitors, preferred_side, Some(cursor)).map(|m| (m, preferred_side))
}

/// Compute exact flush edge-docked placement for expanded, collapsed, or peek drawer modes
/// using default drawer dimensions.
pub fn compute_drawer_rect_for_mode(
    monitors: &[MonitorRect],
    side: DockSide,
    mode: DrawerSizeMode,
    current_rect: Option<WindowRect>,
) -> Option<ResolvedDrawerPlacement> {
    compute_drawer_rect_for_mode_with_dims(
        monitors,
        side,
        mode,
        current_rect,
        DrawerDimensions::default(),
    )
}

/// Compute exact flush edge-docked placement for expanded, collapsed, or peek drawer modes
/// using custom user-configured `DrawerDimensions`.
pub fn compute_drawer_rect_for_mode_with_dims(
    monitors: &[MonitorRect],
    side: DockSide,
    mode: DrawerSizeMode,
    current_rect: Option<WindowRect>,
    dims: DrawerDimensions,
) -> Option<ResolvedDrawerPlacement> {
    let current_center = current_rect.map(|r| r.center());
    let target_idx = select_dock_monitor(monitors, side, current_center)?;
    compute_drawer_rect_on_monitor_with_dims(monitors, target_idx, side, mode, current_rect, dims)
}

/// Compute exact flush edge-docked placement on a specific resolved `target_idx` and `side`
/// using default drawer dimensions.
pub fn compute_drawer_rect_on_monitor(
    monitors: &[MonitorRect],
    target_idx: usize,
    side: DockSide,
    mode: DrawerSizeMode,
    current_rect: Option<WindowRect>,
) -> Option<ResolvedDrawerPlacement> {
    compute_drawer_rect_on_monitor_with_dims(
        monitors,
        target_idx,
        side,
        mode,
        current_rect,
        DrawerDimensions::default(),
    )
}

/// Compute exact flush edge-docked placement on a specific resolved `target_idx` and `side`
/// using custom `DrawerDimensions`, clamping expanded size safely inside the target monitor's
/// usable work area (`work_width - 16`, `work_height - 16`).
pub fn compute_drawer_rect_on_monitor_with_dims(
    monitors: &[MonitorRect],
    target_idx: usize,
    side: DockSide,
    mode: DrawerSizeMode,
    current_rect: Option<WindowRect>,
    dims: DrawerDimensions,
) -> Option<ResolvedDrawerPlacement> {
    let mon = monitors.get(target_idx)?;
    let current_center = current_rect.map(|r| r.center());
    let prev_monitor = find_preferred_monitor(monitors, current_center);
    let scale = if mon.scale_factor > 0.0 {
        mon.scale_factor
    } else {
        1.0
    };

    let safe_dims = DrawerDimensions::clamped(
        dims.expanded_width,
        dims.expanded_height,
        dims.collapsed_width,
    );
    let logical_work_w = (mon.work_width / scale).max(1.0);
    let logical_work_h = (mon.work_height / scale).max(1.0);
    let max_w_on_mon = (logical_work_w - DRAWER_WORK_AREA_MARGIN)
        .max(1.0)
        .min(logical_work_w);
    let max_h_on_mon = (logical_work_h - DRAWER_WORK_AREA_MARGIN)
        .max(1.0)
        .min(logical_work_h);

    let (logical_w, logical_h) = match mode {
        DrawerSizeMode::Expanded => (
            safe_dims.expanded_width.min(max_w_on_mon),
            safe_dims.expanded_height.min(max_h_on_mon),
        ),
        DrawerSizeMode::Collapsed => (safe_dims.collapsed_width, DRAWER_COLLAPSED_HEIGHT),
        DrawerSizeMode::Peek => (DRAWER_PEEK_WIDTH, DRAWER_PEEK_HEIGHT),
    };

    let phys_w = (logical_w * scale).round().max(1.0);
    let phys_h = (logical_h * scale).round().max(1.0);

    let phys_x = match side {
        DockSide::Left => mon.work_x,
        DockSide::Right => mon.work_x + mon.work_width - phys_w,
    };

    let min_y = mon.work_y;
    let max_y = (mon.work_y + mon.work_height - phys_h).max(min_y);

    let desired_y = match (current_rect, prev_monitor) {
        (Some(rect), Some(prev_idx)) if prev_idx == target_idx => {
            let center_y = rect.y + rect.height / 2.0;
            (center_y - phys_h / 2.0).clamp(min_y, max_y)
        }
        _ => (mon.work_y + (mon.work_height - phys_h) / 2.0).clamp(min_y, max_y),
    };

    Some(ResolvedDrawerPlacement {
        monitor_index: target_idx,
        physical_x: phys_x.round() as i32,
        physical_y: desired_y.round() as i32,
        logical_width: logical_w,
        logical_height: logical_h,
        physical_width: phys_w as u32,
        physical_height: phys_h as u32,
    })
}

/// Pure geometry helper computing the next drawer frame while pointer-captured resizing along
/// `"e" | "w" | "s" | "n" | "se" | "sw" | "ne" | "nw"`.
///
/// All coordinates (`initial`, `monitor`, `(dx, dy)`, and the returned `WindowRect`) are in the
/// unified `MonitorRect` desktop coordinate space:
/// - macOS: logical points (`monitor.scale_factor == 1.0`)
/// - Windows: virtual desktop physical pixels (`monitor.scale_factor == DPI scale`)
///
/// Enforces logical bounds `300..=640` width and `400..=920` height (further capped to
/// `monitor logical work_width - 16` / `work_height - 16`), keeps the docked outer edge strictly
/// flush when `docked == true`, and anchors the opposite edge cleanly inside the work area when
/// `docked == false`.
pub fn compute_resized_drawer_rect(
    initial: WindowRect,
    monitor: &MonitorRect,
    edge: &str,
    dx: f64,
    dy: f64,
    docked: bool,
    dock_side: DockSide,
) -> WindowRect {
    let scale = if monitor.scale_factor > 0.0 {
        monitor.scale_factor
    } else {
        1.0
    };
    let dx = if dx.is_finite() { dx } else { 0.0 };
    let dy = if dy.is_finite() { dy } else { 0.0 };

    let work_left = monitor.work_x;
    let work_top = monitor.work_y;
    let work_w = monitor.work_width.max(1.0);
    let work_h = monitor.work_height.max(1.0);
    let work_right = work_left + work_w;
    let work_bottom = work_top + work_h;

    let max_w_logical = ((work_w / scale) - DRAWER_WORK_AREA_MARGIN)
        .max(1.0)
        .min(DRAWER_MAX_WIDTH);
    let max_h_logical = ((work_h / scale) - DRAWER_WORK_AREA_MARGIN)
        .max(1.0)
        .min(DRAWER_MAX_HEIGHT);
    let max_w_phys = (max_w_logical * scale).min(work_w).max(1.0);
    let max_h_phys = (max_h_logical * scale).min(work_h).max(1.0);
    let min_w_phys = (DRAWER_MIN_WIDTH * scale).min(max_w_phys);
    let min_h_phys = (DRAWER_MIN_HEIGHT * scale).min(max_h_phys);

    let edge_norm = edge.trim().to_ascii_lowercase();
    let moves_west = matches!(edge_norm.as_str(), "w" | "nw" | "sw");
    let moves_east = matches!(edge_norm.as_str(), "e" | "ne" | "se");
    let moves_north = matches!(edge_norm.as_str(), "n" | "nw" | "ne");
    let moves_south = matches!(edge_norm.as_str(), "s" | "sw" | "se");

    let init_w = if initial.width.is_finite() && initial.width > 0.0 {
        initial.width
    } else {
        DRAWER_EXPANDED_WIDTH * scale
    };
    let init_h = if initial.height.is_finite() && initial.height > 0.0 {
        initial.height
    } else {
        DRAWER_EXPANDED_HEIGHT * scale
    };
    let init_left = if initial.x.is_finite() {
        initial.x
    } else {
        work_left
    };
    let init_top = if initial.y.is_finite() {
        initial.y
    } else {
        work_top
    };
    let init_right = init_left + init_w;
    let init_bottom = init_top + init_h;

    let (x, width) = if docked {
        match dock_side {
            DockSide::Right => {
                let raw_w = if moves_west { init_w - dx } else { init_w };
                let width = raw_w.clamp(min_w_phys, max_w_phys);
                (work_right - width, width)
            }
            DockSide::Left => {
                let raw_w = if moves_east { init_w + dx } else { init_w };
                let width = raw_w.clamp(min_w_phys, max_w_phys);
                (work_left, width)
            }
        }
    } else if moves_west {
        let anchor_right = init_right.clamp(work_left + min_w_phys, work_right);
        let avail_w = (anchor_right - work_left).clamp(min_w_phys, max_w_phys);
        let raw_w = anchor_right - (init_left + dx);
        let width = raw_w.clamp(min_w_phys, avail_w);
        (anchor_right - width, width)
    } else if moves_east {
        let anchor_left = init_left.clamp(work_left, work_right - min_w_phys);
        let avail_w = (work_right - anchor_left).clamp(min_w_phys, max_w_phys);
        let raw_w = (init_right + dx) - anchor_left;
        let width = raw_w.clamp(min_w_phys, avail_w);
        (anchor_left, width)
    } else {
        let width = init_w.clamp(min_w_phys, max_w_phys);
        let max_x = (work_right - width).max(work_left);
        (init_left.clamp(work_left, max_x), width)
    };

    let (y, height) = if moves_north {
        let anchor_bottom = init_bottom.clamp(work_top + min_h_phys, work_bottom);
        let avail_h = (anchor_bottom - work_top).clamp(min_h_phys, max_h_phys);
        let raw_h = anchor_bottom - (init_top + dy);
        let height = raw_h.clamp(min_h_phys, avail_h);
        (anchor_bottom - height, height)
    } else if moves_south {
        let anchor_top = init_top.clamp(work_top, work_bottom - min_h_phys);
        let avail_h = (work_bottom - anchor_top).clamp(min_h_phys, max_h_phys);
        let raw_h = (init_bottom + dy) - anchor_top;
        let height = raw_h.clamp(min_h_phys, avail_h);
        (anchor_top, height)
    } else {
        let height = init_h.clamp(min_h_phys, max_h_phys);
        let max_y = (work_bottom - height).max(work_top);
        (init_top.clamp(work_top, max_y), height)
    };

    WindowRect {
        x,
        y,
        width,
        height,
    }
}

/// Compute cascaded logical initial position for a new torn-off sticky window (primary fallback).
pub fn compute_sticky_initial_position(monitors: &[MonitorRect], open_count: usize) -> (f64, f64) {
    compute_sticky_initial_position_near_drawer(
        monitors,
        None,
        STICKY_DEFAULT_WIDTH,
        STICKY_DEFAULT_HEIGHT,
        open_count,
    )
}

/// Compute cascaded initial position `(x, y)` in unified `MonitorRect` desktop coordinates
/// (logical points on macOS where `scale_factor == 1.0`; virtual desktop physical pixels on
/// Windows where `scale_factor` is the monitor's DPI scale) for a new sticky window of logical
/// CSS dimensions `(width, height)`, offset cleanly away from the drawer so it never obscures it.
pub fn compute_sticky_initial_position_near_drawer(
    monitors: &[MonitorRect],
    drawer_rect: Option<WindowRect>,
    width: f64,
    height: f64,
    open_count: usize,
) -> (f64, f64) {
    let drawer_center = drawer_rect.map(|r| r.center());
    let Some(idx) = find_preferred_monitor(monitors, drawer_center) else {
        let offset = ((open_count % 6) as f64) * 28.0;
        return (120.0 + offset, 120.0 + offset);
    };
    let mon = &monitors[idx];
    let scale = if mon.scale_factor > 0.0 {
        mon.scale_factor
    } else {
        1.0
    };

    let work_x = mon.work_x;
    let work_y = mon.work_y;
    let work_w = mon.work_width;
    let work_h = mon.work_height;

    let phys_w = width * scale;
    let phys_h = height * scale;
    let step = ((open_count % 6) as f64) * 28.0 * scale;
    let gap = 24.0 * scale;
    let drawer_w = DRAWER_EXPANDED_WIDTH * scale;

    let (base_x, cascade_dir) = if let Some(d_rect) = drawer_rect {
        let d_left = d_rect.x;
        let d_right = d_rect.x + d_rect.width;
        let d_center_x = d_rect.center().0;
        let mon_mid_x = work_x + work_w / 2.0;

        if d_center_x < mon_mid_x {
            // Drawer is on the left side -> spawn to the right of drawer and cascade rightward
            let clear_left = d_right.max(work_x + drawer_w);
            (clear_left + gap, 1.0)
        } else {
            // Drawer is on the right side -> spawn to the left of drawer and cascade leftward
            let clear_right = d_left.min(work_x + work_w - drawer_w);
            (clear_right - phys_w - gap, -1.0)
        }
    } else {
        (work_x + (work_w - phys_w - 400.0 * scale).max(40.0 * scale), 1.0)
    };

    let base_y = work_y + ((work_h - phys_h) * 0.25).max(36.0 * scale);
    let max_x = (work_x + work_w - phys_w).max(work_x);
    let max_y = (work_y + work_h - phys_h).max(work_y);

    (
        (base_x + cascade_dir * step).clamp(work_x, max_x),
        (base_y + step).clamp(work_y, max_y),
    )
}

/// Clamp restored or reopened sticky window bounds `(x, y, width, height)` into the current
/// active monitor work areas so unplugging an external monitor or changing DPI never leaves a
/// window off-screen. `(x, y)` are in unified `MonitorRect` desktop coordinates (logical on macOS,
/// physical virtual desktop on Windows) and `(width, height)` are logical CSS dimensions.
pub fn clamp_window_to_monitors(
    monitors: &[MonitorRect],
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    min_width: f64,
    min_height: f64,
) -> (f64, f64, f64, f64) {
    let w = width.max(min_width);
    let h = height.max(min_height);
    if monitors.is_empty() {
        return (x, y, w, h);
    }

    // Pick monitor with largest visible intersection area using each monitor's real desktop bounds.
    let mut best_overlap_idx: Option<usize> = None;
    let mut best_overlap_area = 0.0_f64;
    for (i, m) in monitors.iter().enumerate() {
        let scale = if m.scale_factor > 0.0 {
            m.scale_factor
        } else {
            1.0
        };
        let pw = w * scale;
        let ph = h * scale;
        // A higher-DPI neighbour can appear to overlap more pixels when the
        // window is already fully inside the lower-DPI screen at their seam.
        if x >= m.work_x
            && y >= m.work_y
            && x + pw <= m.work_x + m.work_width
            && y + ph <= m.work_y + m.work_height
        {
            return (x, y, w, h);
        }
        let ox = ((x + pw).min(m.work_x + m.work_width) - x.max(m.work_x)).max(0.0);
        let oy = ((y + ph).min(m.work_y + m.work_height) - y.max(m.work_y)).max(0.0);
        let area = ox * oy;
        if area > best_overlap_area {
            best_overlap_area = area;
            best_overlap_idx = Some(i);
        }
    }

    // If completely off-screen, pick nearest visible monitor (preferring primary on tie).
    let target_idx = best_overlap_idx.unwrap_or_else(|| {
        let primary_scale = monitors
            .iter()
            .find(|m| m.is_primary)
            .or_else(|| monitors.first())
            .map(|m| if m.scale_factor > 0.0 { m.scale_factor } else { 1.0 })
            .unwrap_or(1.0);
        let cx = x + (w * primary_scale) / 2.0;
        let cy = y + (h * primary_scale) / 2.0;
        let mut nearest = monitors.iter().position(|m| m.is_primary).unwrap_or(0);
        let mut best_dist = f64::INFINITY;
        for (i, m) in monitors.iter().enumerate() {
            let mcx = m.work_x + m.work_width / 2.0;
            let mcy = m.work_y + m.work_height / 2.0;
            let dist = (cx - mcx) * (cx - mcx) + (cy - mcy) * (cy - mcy);
            if dist < best_dist {
                best_dist = dist;
                nearest = i;
            }
        }
        nearest
    });

    let target = &monitors[target_idx];
    let scale = if target.scale_factor > 0.0 {
        target.scale_factor
    } else {
        1.0
    };
    let max_logical_w = (target.work_width / scale).max(min_width);
    let max_logical_h = (target.work_height / scale).max(min_height);
    let clamped_w = w.min(max_logical_w);
    let clamped_h = h.min(max_logical_h);
    let phys_w = clamped_w * scale;
    let phys_h = clamped_h * scale;
    let max_x = (target.work_x + target.work_width - phys_w).max(target.work_x);
    let max_y = (target.work_y + target.work_height - phys_h).max(target.work_y);

    (
        x.clamp(target.work_x, max_x),
        y.clamp(target.work_y, max_y),
        clamped_w,
        clamped_h,
    )
}

/// Convert a legacy non-macOS sticky window position `(old_x, old_y)` (previously persisted as
/// `physical_pos / window_scale_factor`) into unified `MonitorRect` virtual-desktop physical
/// coordinates.
///
/// Matches `(old_x, old_y, width, height)` against each monitor's legacy logical work area
/// (`work_* / scale_factor`), then multiplies `(old_x, old_y)` by that monitor's `scale_factor`
/// and clamps inside its physical work area. If no monitor matches (e.g. an unplugged display or
/// non-finite coordinates), falls back safely onto the primary monitor's physical work area.
///
/// Returns `None` when `monitors` is empty so callers never transform or mark migration complete
/// without monitor geometry.
pub fn convert_legacy_sticky_coords_to_physical(
    monitors: &[MonitorRect],
    old_x: f64,
    old_y: f64,
    width: f64,
    height: f64,
) -> Option<(f64, f64)> {
    if monitors.is_empty() {
        return None;
    }

    let w = width.max(1.0);
    let h = height.max(1.0);
    let finite_pos = old_x.is_finite() && old_y.is_finite();

    let mut best_match: Option<(usize, f64, bool)> = None;
    if finite_pos {
        for (i, m) in monitors.iter().enumerate() {
            let scale = if m.scale_factor > 0.0 {
                m.scale_factor
            } else {
                1.0
            };
            let lwx = m.work_x / scale;
            let lwy = m.work_y / scale;
            let lww = m.work_width / scale;
            let lwh = m.work_height / scale;

            let ox = ((old_x + w).min(lwx + lww) - old_x.max(lwx)).max(0.0);
            let oy = ((old_y + h).min(lwy + lwh) - old_y.max(lwy)).max(0.0);
            let area = ox * oy;
            if area <= 0.0 {
                continue;
            }
            let better = match best_match {
                None => true,
                Some((_, prev_area, prev_primary)) => {
                    area > prev_area + 1e-6
                        || ((area - prev_area).abs() <= 1e-6 && m.is_primary && !prev_primary)
                }
            };
            if better {
                best_match = Some((i, area, m.is_primary));
            }
        }
    }

    let target_idx = match best_match {
        Some((idx, _, _)) => idx,
        None => monitors.iter().position(|m| m.is_primary).unwrap_or(0),
    };

    let target = &monitors[target_idx];
    let scale = if target.scale_factor > 0.0 {
        target.scale_factor
    } else {
        1.0
    };
    let phys_w = (w * scale).min(target.work_width.max(1.0));
    let phys_h = (h * scale).min(target.work_height.max(1.0));
    let max_x = (target.work_x + target.work_width - phys_w).max(target.work_x);
    let max_y = (target.work_y + target.work_height - phys_h).max(target.work_y);

    if finite_pos {
        let raw_x = old_x * scale;
        let raw_y = old_y * scale;
        Some((
            raw_x.clamp(target.work_x, max_x),
            raw_y.clamp(target.work_y, max_y),
        ))
    } else {
        let safe_x = (target.work_x + 40.0 * scale).clamp(target.work_x, max_x);
        let safe_y = (target.work_y + 40.0 * scale).clamp(target.work_y, max_y);
        Some((safe_x, safe_y))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_monitor_expand_and_collapse_snaps_flush_and_preserves_midpoint() {
        let monitors = vec![MonitorRect::simple(0.0, 0.0, 1920.0, 1080.0, true)];

        let expanded = compute_drawer_rect(&monitors, DockSide::Right, false, None)
            .expect("expanded placement");
        assert_eq!(expanded.monitor_index, 0);
        assert_eq!(expanded.logical_width, 348.0);
        assert_eq!(expanded.logical_height, 580.0);
        assert_eq!(expanded.physical_x, 1920 - 348);
        assert_eq!(expanded.physical_y, (1080 - 580) / 2);

        let cur = WindowRect {
            x: expanded.physical_x as f64,
            y: expanded.physical_y as f64,
            width: expanded.physical_width as f64,
            height: expanded.physical_height as f64,
        };
        let collapsed = compute_drawer_rect(&monitors, DockSide::Right, true, Some(cur))
            .expect("collapsed placement");
        assert_eq!(collapsed.logical_width, 6.0);
        assert_eq!(collapsed.logical_height, 136.0);
        assert_eq!(collapsed.physical_x, 1920 - 6);
        assert_eq!(collapsed.physical_y, (1080 - 136) / 2);

        // Round-trip back to expanded preserves exact Y
        let collapsed_rect = WindowRect {
            x: collapsed.physical_x as f64,
            y: collapsed.physical_y as f64,
            width: collapsed.physical_width as f64,
            height: collapsed.physical_height as f64,
        };
        let re_expanded =
            compute_drawer_rect(&monitors, DockSide::Right, false, Some(collapsed_rect))
                .expect("re-expanded");
        assert_eq!(re_expanded.physical_y, expanded.physical_y);
    }

    #[test]
    fn dual_horizontal_monitors_strictly_avoid_inter_monitor_seam() {
        let left_mon = MonitorRect::simple(0.0, 0.0, 1920.0, 1080.0, true);
        let right_mon = MonitorRect::simple(1920.0, 0.0, 1920.0, 1080.0, false);
        let monitors = vec![left_mon, right_mon];

        assert!(is_outer_edge(&monitors, 0, DockSide::Left));
        assert!(!is_outer_edge(&monitors, 0, DockSide::Right));
        assert!(!is_outer_edge(&monitors, 1, DockSide::Left));
        assert!(is_outer_edge(&monitors, 1, DockSide::Right));

        // Currently on left monitor, request Right dock -> jumps across seam to right monitor's outer right edge
        let on_left = WindowRect {
            x: 100.0,
            y: 200.0,
            width: 348.0,
            height: 580.0,
        };
        let right_dock =
            compute_drawer_rect(&monitors, DockSide::Right, true, Some(on_left)).expect("right");
        assert_eq!(right_dock.monitor_index, 1);
        assert_eq!(right_dock.physical_x, 3840 - 6);

        // Currently on right monitor, request Left dock -> jumps across seam to left monitor's outer left edge
        let on_right = WindowRect {
            x: 3400.0,
            y: 200.0,
            width: 348.0,
            height: 580.0,
        };
        let left_dock =
            compute_drawer_rect(&monitors, DockSide::Left, true, Some(on_right)).expect("left");
        assert_eq!(left_dock.monitor_index, 0);
        assert_eq!(left_dock.physical_x, 0);
    }

    #[test]
    fn triple_horizontal_monitors_never_dock_on_middle_monitor() {
        let monitors = vec![
            MonitorRect::simple(-1920.0, 0.0, 1920.0, 1080.0, false),
            MonitorRect::simple(0.0, 0.0, 1920.0, 1080.0, true),
            MonitorRect::simple(1920.0, 0.0, 1920.0, 1080.0, false),
        ];

        assert!(!is_outer_edge(&monitors, 1, DockSide::Left));
        assert!(!is_outer_edge(&monitors, 1, DockSide::Right));

        let on_middle = WindowRect {
            x: 500.0,
            y: 200.0,
            width: 348.0,
            height: 580.0,
        };

        let left = compute_drawer_rect(&monitors, DockSide::Left, false, Some(on_middle)).unwrap();
        assert_eq!(left.monitor_index, 0);
        assert_eq!(left.physical_x, -1920);

        let right =
            compute_drawer_rect(&monitors, DockSide::Right, false, Some(on_middle)).unwrap();
        assert_eq!(right.monitor_index, 2);
        assert_eq!(right.physical_x, 3840 - 348);
    }

    #[test]
    fn vertically_stacked_monitors_keep_independent_outer_edges() {
        let top = MonitorRect::simple(0.0, -1080.0, 1920.0, 1080.0, false);
        let bottom = MonitorRect::simple(0.0, 0.0, 1920.0, 1080.0, true);
        let monitors = vec![top, bottom];

        assert!(is_outer_edge(&monitors, 0, DockSide::Right));
        assert!(is_outer_edge(&monitors, 1, DockSide::Right));

        let on_top = WindowRect {
            x: 1500.0,
            y: -800.0,
            width: 348.0,
            height: 580.0,
        };
        let top_right =
            compute_drawer_rect(&monitors, DockSide::Right, true, Some(on_top)).unwrap();
        assert_eq!(top_right.monitor_index, 0);
        assert_eq!(top_right.physical_x, 1920 - 6);
    }

    #[test]
    fn retina_scale_and_work_area_insets_snap_pixel_exact() {
        let retina = MonitorRect {
            x: 0.0,
            y: 0.0,
            width: 2880.0,
            height: 1800.0,
            work_x: 0.0,
            work_y: 50.0, // 25pt menu bar at 2x scale
            work_width: 2880.0,
            work_height: 1650.0, // 50pt dock at bottom
            scale_factor: 2.0,
            is_primary: true,
        };
        let monitors = vec![retina];

        let collapsed = compute_drawer_rect(&monitors, DockSide::Right, true, None).unwrap();
        assert_eq!(collapsed.physical_width, 12); // 6pt * 2x
        assert_eq!(collapsed.physical_height, 272); // 136pt * 2x
        assert_eq!(collapsed.physical_x, 2880 - 12);
        assert!(collapsed.physical_y >= 50);
    }

    #[test]
    fn mixed_dpi_normalized_logical_monitors_avoid_seam_on_both_sides() {
        // Simulates macOS unified logical space: 2K external (1x) left of Retina laptop (2x normalized to logical)
        let left_external = MonitorRect::simple(-2560.0, 0.0, 2560.0, 1440.0, false);
        let right_retina = MonitorRect {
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
        let monitors = vec![right_retina, left_external];

        // Seam between x=0 on laptop and right=0 on external must never be chosen
        assert!(!is_outer_edge(&monitors, 0, DockSide::Left));
        assert!(is_outer_edge(&monitors, 0, DockSide::Right));
        assert!(is_outer_edge(&monitors, 1, DockSide::Left));
        assert!(!is_outer_edge(&monitors, 1, DockSide::Right));

        let on_laptop = WindowRect {
            x: 1362.0,
            y: 281.0,
            width: 348.0,
            height: 580.0,
        };
        let left_dock =
            compute_drawer_rect(&monitors, DockSide::Left, false, Some(on_laptop)).unwrap();
        assert_eq!(left_dock.monitor_index, 1);
        assert_eq!(left_dock.physical_x, -2560);

        let right_collapsed =
            compute_drawer_rect(&monitors, DockSide::Right, true, Some(on_laptop)).unwrap();
        assert_eq!(right_collapsed.monitor_index, 0);
        assert_eq!(right_collapsed.physical_x, 1710 - 6);
    }

    #[test]
    fn peek_mode_keeps_edge_flush_and_preserves_vertical_center_on_both_sides() {
        let monitors = vec![MonitorRect::simple(0.0, 0.0, 1920.0, 1080.0, true)];

        // Right dock: collapsed -> peek -> collapsed -> expanded preserves vertical center
        let collapsed_right = compute_drawer_rect_for_mode(
            &monitors,
            DockSide::Right,
            DrawerSizeMode::Collapsed,
            None,
        )
        .expect("collapsed right");
        let collapsed_right_rect = WindowRect {
            x: collapsed_right.physical_x as f64,
            y: collapsed_right.physical_y as f64,
            width: collapsed_right.physical_width as f64,
            height: collapsed_right.physical_height as f64,
        };

        let peek_right = compute_drawer_rect_for_mode(
            &monitors,
            DockSide::Right,
            DrawerSizeMode::Peek,
            Some(collapsed_right_rect),
        )
        .expect("peek right");
        assert_eq!(peek_right.logical_width, 36.0);
        assert_eq!(peek_right.logical_height, 180.0);
        assert_eq!(peek_right.physical_width, 36);
        assert_eq!(peek_right.physical_height, 180);
        assert_eq!(peek_right.physical_x, 1920 - 36);
        assert_eq!(
            peek_right.physical_y + (peek_right.physical_height as i32) / 2,
            collapsed_right.physical_y + (collapsed_right.physical_height as i32) / 2
        );

        // Left dock at a non-center vertical offset on Retina 2x display
        let retina = MonitorRect {
            x: 0.0,
            y: 0.0,
            width: 2880.0,
            height: 1800.0,
            work_x: 0.0,
            work_y: 50.0,
            work_width: 2880.0,
            work_height: 1650.0,
            scale_factor: 2.0,
            is_primary: true,
        };
        let retina_monitors = vec![retina];
        let custom_left_collapsed = WindowRect {
            x: 0.0,
            y: 400.0,
            width: 12.0,  // 6pt * 2x
            height: 272.0, // 136pt * 2x
        };
        let peek_left = compute_drawer_rect_for_mode(
            &retina_monitors,
            DockSide::Left,
            DrawerSizeMode::Peek,
            Some(custom_left_collapsed),
        )
        .expect("peek left");
        assert_eq!(peek_left.logical_width, 36.0);
        assert_eq!(peek_left.logical_height, 180.0);
        assert_eq!(peek_left.physical_width, 72);
        assert_eq!(peek_left.physical_height, 360);
        assert_eq!(peek_left.physical_x, 0);
        // Center Y = 400 + 136 = 536 -> peek top = 536 - 180 = 356
        assert_eq!(peek_left.physical_y, 356);
    }

    #[test]
    fn cross_screen_drag_drop_keeps_target_monitor_and_never_teleports_back() {
        // Left 2K external [-2560, 0] + Right Retina laptop [0, 1710]
        let left_external = MonitorRect::simple(-2560.0, 0.0, 2560.0, 1440.0, false);
        let right_retina = MonitorRect {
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
        let monitors = vec![right_retina, left_external];

        // Previously docked Right on laptop, user drags drawer onto Left external monitor ->
        // must snap to Left external monitor's Left outer edge, NEVER teleport back to Right laptop!
        let dropped_on_left = WindowRect {
            x: -800.0,
            y: 300.0,
            width: 348.0,
            height: 580.0,
        };
        let (mon_idx, side) =
            resolve_drag_drop_dock(&monitors, dropped_on_left, DockSide::Right).expect("drop left");
        assert_eq!(mon_idx, 1);
        assert_eq!(side, DockSide::Left);

        // Previously docked Left on external, user drags drawer onto Right laptop ->
        // must snap to Right laptop's Right outer edge, NEVER teleport back to Left external!
        let dropped_on_right = WindowRect {
            x: 400.0,
            y: 260.0,
            width: 348.0,
            height: 580.0,
        };
        let (mon_idx_r, side_r) =
            resolve_drag_drop_dock(&monitors, dropped_on_right, DockSide::Left)
                .expect("drop right");
        assert_eq!(mon_idx_r, 0);
        assert_eq!(side_r, DockSide::Right);

        // Single monitor: drops near left snap left, drops near right snap right
        let single = vec![MonitorRect::simple(0.0, 0.0, 1920.0, 1080.0, true)];
        let near_left = WindowRect {
            x: 120.0,
            y: 200.0,
            width: 348.0,
            height: 580.0,
        };
        assert_eq!(
            resolve_drag_drop_dock(&single, near_left, DockSide::Right),
            Some((0, DockSide::Left))
        );
        let near_right = WindowRect {
            x: 1450.0,
            y: 200.0,
            width: 348.0,
            height: 580.0,
        };
        assert_eq!(
            resolve_drag_drop_dock(&single, near_right, DockSide::Left),
            Some((0, DockSide::Right))
        );
    }

    #[test]
    fn cursor_expand_follows_cursor_monitor_and_chooses_safe_outer_edge() {
        let left_external = MonitorRect::simple(-2560.0, 0.0, 2560.0, 1440.0, false);
        let right_retina = MonitorRect::simple(0.0, 0.0, 1710.0, 1107.0, true);
        let monitors = vec![right_retina, left_external];

        // Preferred side is Right, cursor is on Left monitor -> switches to Left outer edge on Left monitor
        assert_eq!(
            resolve_cursor_expand_dock(&monitors, (-1200.0, 500.0), DockSide::Right),
            Some((1, DockSide::Left))
        );
        // Cursor is on Right monitor -> stays Right outer edge on Right monitor
        assert_eq!(
            resolve_cursor_expand_dock(&monitors, (800.0, 400.0), DockSide::Right),
            Some((0, DockSide::Right))
        );
        // Single monitor keeps user's preferred side
        let single = vec![MonitorRect::simple(0.0, 0.0, 1920.0, 1080.0, true)];
        assert_eq!(
            resolve_cursor_expand_dock(&single, (200.0, 200.0), DockSide::Right),
            Some((0, DockSide::Right))
        );
    }

    #[test]
    fn dock_proximity_strength_scales_linearly_and_ignores_seams() {
        let single = vec![MonitorRect::simple(0.0, 0.0, 1920.0, 1080.0, true)];

        // dist > 56 -> strength == 0.0
        let far = WindowRect {
            x: 1920.0 - 348.0 - 80.0,
            y: 200.0,
            width: 348.0,
            height: 580.0,
        };
        let p_far = compute_dock_proximity(&single, far, 56.0).expect("far");
        assert_eq!(p_far.side, DockSide::Right);
        assert_eq!(p_far.strength, 0.0);

        // dist == 28 -> strength == 0.5
        let half = WindowRect {
            x: 1920.0 - 348.0 - 28.0,
            y: 200.0,
            width: 348.0,
            height: 580.0,
        };
        let p_half = compute_dock_proximity(&single, half, 56.0).expect("half");
        assert_eq!(p_half.side, DockSide::Right);
        assert!((p_half.distance - 28.0).abs() < 1e-6);
        assert!((p_half.strength - 0.5).abs() < 1e-6);

        // dist == 0 -> strength == 1.0
        let flush_left = WindowRect {
            x: 0.0,
            y: 200.0,
            width: 348.0,
            height: 580.0,
        };
        let p_flush = compute_dock_proximity(&single, flush_left, 56.0).expect("flush");
        assert_eq!(p_flush.side, DockSide::Left);
        assert_eq!(p_flush.distance, 0.0);
        assert_eq!(p_flush.strength, 1.0);

        // Dual monitors: right next to the inter-monitor seam at x = 0 must NOT produce proximity > 0
        let dual = vec![
            MonitorRect::simple(-2560.0, 0.0, 2560.0, 1440.0, false),
            MonitorRect::simple(0.0, 0.0, 1710.0, 1107.0, true),
        ];
        let at_seam = WindowRect {
            x: 2.0,
            y: 200.0,
            width: 348.0,
            height: 580.0,
        };
        let p_seam = compute_dock_proximity(&dual, at_seam, 56.0).expect("seam");
        assert_eq!(p_seam.side, DockSide::Right);
        assert_eq!(p_seam.strength, 0.0);
    }

    #[test]
    fn sticky_sizes_cross_screen_spawning_and_offscreen_clamping() {
        // Verify exact size specifications from UPGRADE_CONTRACT Section 2
        assert_eq!(sticky_size_spec("note"), (280.0, 300.0, 220.0, 200.0));
        assert_eq!(sticky_size_spec("group"), (292.0, 348.0, 240.0, 220.0));
        assert_eq!(sticky_size_spec("list"), (300.0, 380.0, 250.0, 240.0));
        assert_eq!(sticky_size_spec("compose"), (336.0, 144.0, 260.0, 140.0));

        let left_external = MonitorRect::simple(-2560.0, 0.0, 2560.0, 1440.0, false);
        let right_retina = MonitorRect {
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
        let dual = vec![right_retina, left_external];

        // Drawer is docked Left on external monitor -> new 'compose' sticky spawns on Left external
        // monitor and does not overlap drawer [ -2560, -2560 + 348 ]
        let drawer_on_left = WindowRect {
            x: -2560.0,
            y: 400.0,
            width: 348.0,
            height: 580.0,
        };
        let (sx, sy) =
            compute_sticky_initial_position_near_drawer(&dual, Some(drawer_on_left), 336.0, 144.0, 0);
        assert!(sx >= -2560.0 + 348.0, "must clear left-docked drawer, got {sx}");
        assert!(sx + 336.0 <= 0.0, "must remain on left external monitor, got {sx}");
        assert!(sy >= 0.0 && sy + 144.0 <= 1440.0);

        // Legacy 112/113px compose sticky records upgrade cleanly to min_h=140 without clipping
        let (_, _, min_cw, min_ch) = sticky_size_spec("compose");
        let (lx, ly, lw, lh) = clamp_window_to_monitors(&dual, -810.0, 80.0, 336.0, 113.0, min_cw, min_ch);
        assert_eq!((lx, ly, lw, lh), (-810.0, 80.0, 336.0, 140.0));

        // Drawer is docked Right on Retina laptop -> new 'list' sticky spawns on Retina laptop
        // to the left of drawer [ 1710 - 348, 1710 ]
        let drawer_on_right = WindowRect {
            x: 1710.0 - 348.0,
            y: 260.0,
            width: 348.0,
            height: 580.0,
        };
        let (rx, ry) =
            compute_sticky_initial_position_near_drawer(&dual, Some(drawer_on_right), 300.0, 380.0, 0);
        assert!(rx >= 0.0 && rx + 300.0 <= 1710.0 - 348.0, "must clear right drawer, got {rx}");
        assert!(ry >= 34.0 && ry + 380.0 <= 1107.0);

        // Unplug external monitor -> only right_retina remains; saved sticky from external (-1400, 220)
        // must clamp cleanly inside remaining laptop work area!
        let remaining = vec![right_retina];
        let (cx, cy, cw, ch) =
            clamp_window_to_monitors(&remaining, -1400.0, 220.0, 300.0, 380.0, 250.0, 240.0);
        assert!(cx >= 0.0 && cx + cw <= 1710.0, "clamped x={cx} w={cw}");
        assert!(cy >= 34.0 && cy + ch <= 1107.0, "clamped y={cy} h={ch}");
        assert_eq!(cw, 300.0);
        assert_eq!(ch, 380.0);
    }

    #[test]
    fn external_monitor_drop_collapse_peek_expand_round_trip_never_returns_to_primary() {
        // Exact user dual-monitor topology: primary Retina on right, taller 2K external on left
        let right_retina = MonitorRect {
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
        let left_external = MonitorRect::simple(-2560.0, -333.0, 2560.0, 1440.0, false);
        let dual = vec![right_retina, left_external];

        // User drags drawer from right_retina across seam onto left_external near top-left
        let dropped = WindowRect {
            x: -2420.0,
            y: -120.0,
            width: DRAWER_EXPANDED_WIDTH,
            height: DRAWER_EXPANDED_HEIGHT,
        };
        let (mon_idx, side) =
            resolve_drag_drop_dock(&dual, dropped, DockSide::Right).expect("resolved drop");
        assert_eq!(mon_idx, 1);
        assert_eq!(side, DockSide::Left);

        let snapped = compute_drawer_rect_on_monitor(
            &dual,
            mon_idx,
            side,
            DrawerSizeMode::Expanded,
            Some(dropped),
        )
        .expect("snapped expanded");
        assert_eq!(snapped.monitor_index, 1);
        assert_eq!(snapped.physical_x, -2560);
        assert!(snapped.physical_y >= -333 && snapped.physical_y <= 1107 - 580);

        let snapped_rect = WindowRect {
            x: snapped.physical_x as f64,
            y: snapped.physical_y as f64,
            width: snapped.logical_width,
            height: snapped.logical_height,
        };

        // Collapsing, peeking, and expanding again must all stay flush on left_external (-2560)
        let collapsed = compute_drawer_rect_for_mode(
            &dual,
            side,
            DrawerSizeMode::Collapsed,
            Some(snapped_rect),
        )
        .expect("collapsed");
        assert_eq!(collapsed.monitor_index, 1);
        assert_eq!(collapsed.physical_x, -2560);
        assert_eq!(collapsed.logical_width, DRAWER_COLLAPSED_WIDTH);

        let collapsed_rect = WindowRect {
            x: collapsed.physical_x as f64,
            y: collapsed.physical_y as f64,
            width: collapsed.logical_width,
            height: collapsed.logical_height,
        };
        let peek = compute_drawer_rect_for_mode(
            &dual,
            side,
            DrawerSizeMode::Peek,
            Some(collapsed_rect),
        )
        .expect("peek");
        assert_eq!(peek.monitor_index, 1);
        assert_eq!(peek.physical_x, -2560);

        let re_expanded = compute_drawer_rect_for_mode(
            &dual,
            side,
            DrawerSizeMode::Expanded,
            Some(collapsed_rect),
        )
        .expect("re-expanded");
        assert_eq!(re_expanded.monitor_index, 1);
        assert_eq!(re_expanded.physical_x, -2560);
    }

    #[test]
    fn edge_only_magnetic_docking_vs_free_floating_on_primary_and_external_monitors() {
        let right_retina = MonitorRect {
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
        let left_external = MonitorRect::simple(-2560.0, 0.0, 2560.0, 1440.0, false);
        let dual = vec![right_retina, left_external];

        // 1. Dropped in middle of primary monitor (> 56px from outer right edge) -> free-floating in place
        let mid_primary = WindowRect {
            x: 620.0,
            y: 220.0,
            width: DRAWER_EXPANDED_WIDTH,
            height: DRAWER_EXPANDED_HEIGHT,
        };
        assert_eq!(
            resolve_edge_only_drag_drop(&dual, mid_primary, DockSide::Right, DOCK_PROXIMITY_THRESHOLD),
            DragDropResolution::Floating {
                x: 620.0,
                y: 220.0,
                nearest_side: DockSide::Right,
            }
        );

        // 2. Dropped in middle of external monitor (> 56px from outer left edge) -> free-floating on external
        let mid_external = WindowRect {
            x: -1400.0,
            y: 300.0,
            width: DRAWER_EXPANDED_WIDTH,
            height: DRAWER_EXPANDED_HEIGHT,
        };
        assert_eq!(
            resolve_edge_only_drag_drop(&dual, mid_external, DockSide::Right, DOCK_PROXIMITY_THRESHOLD),
            DragDropResolution::Floating {
                x: -1400.0,
                y: 300.0,
                nearest_side: DockSide::Left,
            }
        );

        // 3. Dropped right against the inter-monitor seam at x = 8 -> NEVER snaps to seam, stays floating
        let near_seam = WindowRect {
            x: 8.0,
            y: 240.0,
            width: DRAWER_EXPANDED_WIDTH,
            height: DRAWER_EXPANDED_HEIGHT,
        };
        assert_eq!(
            resolve_edge_only_drag_drop(&dual, near_seam, DockSide::Right, DOCK_PROXIMITY_THRESHOLD),
            DragDropResolution::Floating {
                x: 8.0,
                y: 240.0,
                nearest_side: DockSide::Right,
            }
        );

        // 4. Dropped within <= 56px of external left outer edge -> snaps Left on external monitor
        let near_external_outer = WindowRect {
            x: -2560.0 + 44.0,
            y: 260.0,
            width: DRAWER_EXPANDED_WIDTH,
            height: DRAWER_EXPANDED_HEIGHT,
        };
        assert_eq!(
            resolve_edge_only_drag_drop(
                &dual,
                near_external_outer,
                DockSide::Right,
                DOCK_PROXIMITY_THRESHOLD
            ),
            DragDropResolution::Docked {
                monitor_index: 1,
                side: DockSide::Left,
            }
        );

        // 5. Dropped within <= 56px of primary right outer edge -> snaps Right on primary monitor
        let near_primary_outer = WindowRect {
            x: 1710.0 - DRAWER_EXPANDED_WIDTH - 56.0,
            y: 260.0,
            width: DRAWER_EXPANDED_WIDTH,
            height: DRAWER_EXPANDED_HEIGHT,
        };
        assert_eq!(
            resolve_edge_only_drag_drop(
                &dual,
                near_primary_outer,
                DockSide::Left,
                DOCK_PROXIMITY_THRESHOLD
            ),
            DragDropResolution::Docked {
                monitor_index: 0,
                side: DockSide::Right,
            }
        );

        // 6. Partially offscreen free-floating drop clamps softly into current monitor work area
        let offscreen_top = WindowRect {
            x: 500.0,
            y: -40.0,
            width: DRAWER_EXPANDED_WIDTH,
            height: DRAWER_EXPANDED_HEIGHT,
        };
        let (cx, cy) = clamp_floating_drawer_to_monitor(&dual, offscreen_top);
        assert_eq!(cx, 500.0);
        assert_eq!(cy, 34.0); // clamped below menu bar, X untouched!

        let offscreen_bottom_ext = WindowRect {
            x: -1200.0,
            y: 1100.0,
            width: DRAWER_EXPANDED_WIDTH,
            height: DRAWER_EXPANDED_HEIGHT,
        };
        let (ex, ey) = clamp_floating_drawer_to_monitor(&dual, offscreen_bottom_ext);
        assert_eq!(ex, -1200.0);
        assert_eq!(ey, 1440.0 - DRAWER_EXPANDED_HEIGHT);
    }

    #[test]
    fn windows_mixed_dpi_edge_dock_and_free_float() {
        // Windows physical desktop: primary laptop 150% (2560x1600, taskbar 60px) on left [0, 2560],
        // external 1080p 100% monitor on right [2560, 4480] (taskbar 40px).
        let primary_150 = MonitorRect {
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
        let external_100 = MonitorRect {
            x: 2560.0,
            y: 0.0,
            width: 1920.0,
            height: 1080.0,
            work_x: 2560.0,
            work_y: 0.0,
            work_width: 1920.0,
            work_height: 1040.0,
            scale_factor: 1.0,
            is_primary: false,
        };
        let monitors = vec![primary_150, external_100];

        // 1. On 150% primary monitor, 60px physical from left edge == 40 logical px (<= 56) -> docks Left!
        let near_left_150 = WindowRect {
            x: 60.0,
            y: 200.0,
            width: DRAWER_EXPANDED_WIDTH * 1.5,
            height: DRAWER_EXPANDED_HEIGHT * 1.5,
        };
        assert_eq!(
            resolve_edge_only_drag_drop(
                &monitors,
                near_left_150,
                DockSide::Right,
                DOCK_PROXIMITY_THRESHOLD
            ),
            DragDropResolution::Docked {
                monitor_index: 0,
                side: DockSide::Left,
            }
        );

        // 2. On 150% primary monitor, 120px physical from left edge == 80 logical px (> 56) -> free-floats!
        let mid_150 = WindowRect {
            x: 120.0,
            y: 200.0,
            width: DRAWER_EXPANDED_WIDTH * 1.5,
            height: DRAWER_EXPANDED_HEIGHT * 1.5,
        };
        assert_eq!(
            resolve_edge_only_drag_drop(
                &monitors,
                mid_150,
                DockSide::Right,
                DOCK_PROXIMITY_THRESHOLD
            ),
            DragDropResolution::Floating {
                x: 120.0,
                y: 200.0,
                nearest_side: DockSide::Left,
            }
        );

        // 3. On 100% external monitor right next to seam (x = 2570) -> NEVER snaps to seam, stays floating
        let seam_ext = WindowRect {
            x: 2570.0,
            y: 180.0,
            width: DRAWER_EXPANDED_WIDTH,
            height: DRAWER_EXPANDED_HEIGHT,
        };
        assert_eq!(
            resolve_edge_only_drag_drop(
                &monitors,
                seam_ext,
                DockSide::Left,
                DOCK_PROXIMITY_THRESHOLD
            ),
            DragDropResolution::Floating {
                x: 2570.0,
                y: 180.0,
                nearest_side: DockSide::Right,
            }
        );

        // 4. On 100% external monitor within 40px of outer right edge (4480) -> docks Right flush
        let near_right_ext = WindowRect {
            x: 4480.0 - DRAWER_EXPANDED_WIDTH - 40.0,
            y: 180.0,
            width: DRAWER_EXPANDED_WIDTH,
            height: DRAWER_EXPANDED_HEIGHT,
        };
        assert_eq!(
            resolve_edge_only_drag_drop(
                &monitors,
                near_right_ext,
                DockSide::Left,
                DOCK_PROXIMITY_THRESHOLD
            ),
            DragDropResolution::Docked {
                monitor_index: 1,
                side: DockSide::Right,
            }
        );
        let placed = compute_drawer_rect_on_monitor(
            &monitors,
            1,
            DockSide::Right,
            DrawerSizeMode::Expanded,
            Some(near_right_ext),
        )
        .expect("placed on 100% external");
        assert_eq!(placed.physical_x, (4480.0 - DRAWER_EXPANDED_WIDTH) as i32);
        assert_eq!(placed.physical_width, DRAWER_EXPANDED_WIDTH as u32);
    }

    #[test]
    fn windows_dpi_scaling_125_150_200_and_all_four_taskbar_edges() {
        // Test drawer & sticky geometry under Windows 125%, 150%, and 200% DPI with taskbar
        // placed on Bottom, Top, Left, and Right edges.
        let cases: [(f64, f64, f64, f64, f64); 4] = [
            // (scale, work_x, work_y, work_w, work_h)
            (1.25, 0.0, 0.0, 1920.0, 1030.0),    // 125% taskbar bottom (50px)
            (1.50, 0.0, 60.0, 2560.0, 1380.0),   // 150% taskbar top (60px)
            (1.50, 96.0, 0.0, 2464.0, 1440.0),   // 150% taskbar left (96px)
            (2.00, 0.0, 0.0, 3712.0, 2160.0),    // 200% taskbar right (128px)
        ];

        for (scale, wx, wy, ww, wh) in cases {
            let full_w = if wx > 0.0 { wx + ww } else { ww.max(1920.0) };
            let full_h = if wy > 0.0 { wy + wh } else { wh.max(1080.0) };
            let mon = MonitorRect {
                x: 0.0,
                y: 0.0,
                width: full_w,
                height: full_h,
                work_x: wx,
                work_y: wy,
                work_width: ww,
                work_height: wh,
                scale_factor: scale,
                is_primary: true,
            };
            let monitors = vec![mon];

            for side in [DockSide::Left, DockSide::Right] {
                for mode in [
                    DrawerSizeMode::Expanded,
                    DrawerSizeMode::Collapsed,
                    DrawerSizeMode::Peek,
                ] {
                    let placed = compute_drawer_rect_for_mode(&monitors, side, mode, None)
                        .expect("drawer placement");
                    let expected_x = match side {
                        DockSide::Left => wx.round() as i32,
                        DockSide::Right => (wx + ww - placed.physical_width as f64).round() as i32,
                    };
                    assert_eq!(placed.physical_x, expected_x);
                    assert!(placed.physical_y >= wy.round() as i32);
                    assert!(
                        placed.physical_y + placed.physical_height as i32
                            <= (wy + wh).round() as i32 + 1
                    );
                }

                // Spawn sticky next to expanded drawer and verify it never overlaps taskbar or drawer
                let exp = compute_drawer_rect_for_mode(&monitors, side, DrawerSizeMode::Expanded, None)
                    .expect("expanded");
                let drawer_rect = WindowRect {
                    x: exp.physical_x as f64,
                    y: exp.physical_y as f64,
                    width: exp.physical_width as f64,
                    height: exp.physical_height as f64,
                };
                let (sx, sy) = compute_sticky_initial_position_near_drawer(
                    &monitors,
                    Some(drawer_rect),
                    STICKY_DEFAULT_WIDTH,
                    STICKY_DEFAULT_HEIGHT,
                    0,
                );
                let phys_sw = STICKY_DEFAULT_WIDTH * scale;
                let phys_sh = STICKY_DEFAULT_HEIGHT * scale;
                assert!(sx >= wx && sx + phys_sw <= wx + ww + 0.5);
                assert!(sy >= wy && sy + phys_sh <= wy + wh + 0.5);
                match side {
                    DockSide::Left => assert!(sx >= drawer_rect.x + drawer_rect.width),
                    DockSide::Right => assert!(sx + phys_sw <= drawer_rect.x),
                }
            }
        }
    }

    #[test]
    fn windows_mixed_dpi_dual_monitors_sticky_position_and_clamp_have_no_gap_or_overlap() {
        // Case A: Primary 4K laptop at 200% (0..3840) + Right 1080p external at 100% (3840..5760)
        let primary_200 = MonitorRect {
            x: 0.0,
            y: 0.0,
            width: 3840.0,
            height: 2160.0,
            work_x: 0.0,
            work_y: 0.0,
            work_width: 3840.0,
            work_height: 2080.0,
            scale_factor: 2.0,
            is_primary: true,
        };
        let ext_100 = MonitorRect {
            x: 3840.0,
            y: 540.0,
            width: 1920.0,
            height: 1080.0,
            work_x: 3840.0,
            work_y: 540.0,
            work_width: 1920.0,
            work_height: 1040.0,
            scale_factor: 1.0,
            is_primary: false,
        };
        let dual_a = vec![primary_200, ext_100];

        // Sticky saved on 200% laptop at physical x=2400 (which used to fall into the fake gap 1920..3840!)
        let (cx, cy, cw, ch) =
            clamp_window_to_monitors(&dual_a, 2400.0, 400.0, 280.0, 260.0, 220.0, 180.0);
        assert_eq!((cx, cy, cw, ch), (2400.0, 400.0, 280.0, 260.0));

        // Sticky saved on 100% right external at physical x=4200 stays on external monitor
        let (ex, ey, ew, eh) =
            clamp_window_to_monitors(&dual_a, 4200.0, 700.0, 280.0, 260.0, 220.0, 180.0);
        assert_eq!((ex, ey, ew, eh), (4200.0, 700.0, 280.0, 260.0));

        // Case B: Primary 1080p at 100% (0..1920) + Right 4K at 200% (1920..5760)
        // Old code divided 4K monitor to [960..2880] causing huge overlap with primary!
        let primary_100 = MonitorRect {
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
        let ext_200 = MonitorRect {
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
        let dual_b = vec![primary_100, ext_200];

        // Sticky on right 200% monitor stays right there without jumping to primary
        let (bx, by, bw, bh) =
            clamp_window_to_monitors(&dual_b, 2600.0, 500.0, 280.0, 260.0, 220.0, 180.0);
        assert_eq!((bx, by, bw, bh), (2600.0, 500.0, 280.0, 260.0));

        // Drawer on right 200% monitor -> new sticky spawns cleanly on that monitor left of drawer
        let drawer_ext = WindowRect {
            x: 5760.0 - DRAWER_EXPANDED_WIDTH * 2.0,
            y: 400.0,
            width: DRAWER_EXPANDED_WIDTH * 2.0,
            height: DRAWER_EXPANDED_HEIGHT * 2.0,
        };
        let (sx, sy) = compute_sticky_initial_position_near_drawer(
            &dual_b,
            Some(drawer_ext),
            STICKY_DEFAULT_WIDTH,
            STICKY_DEFAULT_HEIGHT,
            0,
        );
        assert!(sx >= 1920.0 && sx + STICKY_DEFAULT_WIDTH * 2.0 <= drawer_ext.x);
        assert!(sy >= 0.0 && sy + STICKY_DEFAULT_HEIGHT * 2.0 <= 2080.0);
    }

    #[test]
    fn legacy_sticky_coords_conversion_handles_100_150_mixed_dpi_negative_offscreen_and_empty() {
        // 1. Empty monitor list -> None (never transform or mark migrated)
        assert_eq!(
            convert_legacy_sticky_coords_to_physical(&[], 400.0, 200.0, 280.0, 260.0),
            None
        );

        // 2. Single monitor at 100% DPI -> coordinates unchanged
        let mon_100 = MonitorRect {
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
        assert_eq!(
            convert_legacy_sticky_coords_to_physical(&[mon_100], 500.0, 240.0, 280.0, 260.0),
            Some((500.0, 240.0))
        );

        // 3. Single monitor at 150% DPI -> legacy (physical / 1.5) scales back to exact physical
        let mon_150 = MonitorRect {
            x: 0.0,
            y: 0.0,
            width: 2880.0,
            height: 1620.0,
            work_x: 0.0,
            work_y: 0.0,
            work_width: 2880.0,
            work_height: 1560.0,
            scale_factor: 1.5,
            is_primary: true,
        };
        assert_eq!(
            convert_legacy_sticky_coords_to_physical(&[mon_150], 1000.0, 300.0, 280.0, 260.0),
            Some((1500.0, 450.0))
        );

        // 4. Mixed-DPI dual monitors: Primary 150% (0..2880) + Right 100% (2880..4800)
        let right_100 = MonitorRect {
            x: 2880.0,
            y: 270.0,
            width: 1920.0,
            height: 1080.0,
            work_x: 2880.0,
            work_y: 270.0,
            work_width: 1920.0,
            work_height: 1040.0,
            scale_factor: 1.0,
            is_primary: false,
        };
        let mixed = vec![mon_150, right_100];
        // On 150% primary (physical 1500, 450 -> legacy 1000, 300)
        assert_eq!(
            convert_legacy_sticky_coords_to_physical(&mixed, 1000.0, 300.0, 280.0, 260.0),
            Some((1500.0, 450.0))
        );
        // On 100% right secondary (physical 3200, 400 -> legacy 3200, 400)
        assert_eq!(
            convert_legacy_sticky_coords_to_physical(&mixed, 3200.0, 400.0, 280.0, 260.0),
            Some((3200.0, 400.0))
        );

        // 5. Negative coordinates: Left external at 150% (-2880..0) + Primary at 100% (0..1920)
        let left_150 = MonitorRect {
            x: -2880.0,
            y: 0.0,
            width: 2880.0,
            height: 1620.0,
            work_x: -2880.0,
            work_y: 0.0,
            work_width: 2880.0,
            work_height: 1560.0,
            scale_factor: 1.5,
            is_primary: false,
        };
        let neg_dual = vec![mon_100, left_150];
        // Physical (-1800, 300) was saved as (-1200, 200) -> converts back to (-1800, 300)
        assert_eq!(
            convert_legacy_sticky_coords_to_physical(&neg_dual, -1200.0, 200.0, 280.0, 260.0),
            Some((-1800.0, 300.0))
        );

        // 6. Unplugged external monitor / offscreen legacy coordinate -> lands safely on primary
        let (fx, fy) = convert_legacy_sticky_coords_to_physical(
            &[mon_150],
            -1200.0,
            200.0,
            280.0,
            260.0,
        )
        .expect("fallback on primary");
        assert!(fx >= mon_150.work_x && fx + 280.0 * 1.5 <= mon_150.work_x + mon_150.work_width);
        assert!(fy >= mon_150.work_y && fy + 260.0 * 1.5 <= mon_150.work_y + mon_150.work_height);
    }

    #[test]
    fn drawer_rect_with_custom_dims_clamps_to_small_screen_and_supports_10px_strip() {
        // 1. Large 2K monitor uses full custom 480x760 expanded size and 10px collapsed strip
        let desktop_2k = vec![MonitorRect::simple(0.0, 0.0, 2560.0, 1440.0, true)];
        let custom_dims = DrawerDimensions::clamped(480.0, 760.0, 10.0);
        let expanded = compute_drawer_rect_for_mode_with_dims(
            &desktop_2k,
            DockSide::Right,
            DrawerSizeMode::Expanded,
            None,
            custom_dims,
        )
        .expect("custom expanded");
        assert_eq!(expanded.logical_width, 480.0);
        assert_eq!(expanded.logical_height, 760.0);
        assert_eq!(expanded.physical_x, 2560 - 480);
        assert_eq!(expanded.physical_y, (1440 - 760) / 2);

        let collapsed = compute_drawer_rect_for_mode_with_dims(
            &desktop_2k,
            DockSide::Right,
            DrawerSizeMode::Collapsed,
            None,
            custom_dims,
        )
        .expect("10px collapsed");
        assert_eq!(collapsed.logical_width, 10.0);
        assert_eq!(collapsed.physical_width, 10);
        assert_eq!(collapsed.physical_x, 2560 - 10);

        // 2. Small laptop screen (work area 600x680) safely clamps saved 640x920 to (work - 16)
        let small_laptop = vec![MonitorRect {
            x: 0.0,
            y: 0.0,
            width: 600.0,
            height: 720.0,
            work_x: 0.0,
            work_y: 40.0,
            work_width: 600.0,
            work_height: 680.0,
            scale_factor: 1.0,
            is_primary: true,
        }];
        let huge_dims = DrawerDimensions::clamped(640.0, 920.0, 10.0);
        let clamped_exp = compute_drawer_rect_for_mode_with_dims(
            &small_laptop,
            DockSide::Left,
            DrawerSizeMode::Expanded,
            None,
            huge_dims,
        )
        .expect("small laptop expanded");
        assert_eq!(clamped_exp.logical_width, 600.0 - 16.0);
        assert_eq!(clamped_exp.logical_height, 680.0 - 16.0);
        assert_eq!(clamped_exp.physical_x, 0);
        assert!(clamped_exp.physical_y >= 40);
        assert!(clamped_exp.physical_y + clamped_exp.physical_height as i32 <= 720);

        // 3. Windows 150% DPI monitor with 10px collapsed strip scales cleanly to 15px physical
        let win_150 = vec![MonitorRect {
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
        }];
        let collapsed_150 = compute_drawer_rect_for_mode_with_dims(
            &win_150,
            DockSide::Right,
            DrawerSizeMode::Collapsed,
            None,
            DrawerDimensions::clamped(400.0, 620.0, 10.0),
        )
        .expect("win 150 collapsed");
        assert_eq!(collapsed_150.logical_width, 10.0);
        assert_eq!(collapsed_150.physical_width, 15);
        assert_eq!(collapsed_150.physical_x, 2560 - 15);
    }

    #[test]
    fn compute_resized_drawer_rect_handles_floating_8_edges_docked_flush_clamps_and_windows_dpi() {
        let mon = MonitorRect {
            x: 0.0,
            y: 0.0,
            width: 1920.0,
            height: 1080.0,
            work_x: 0.0,
            work_y: 30.0,
            work_width: 1920.0,
            work_height: 1050.0,
            scale_factor: 1.0,
            is_primary: true,
        };

        // 1. Floating 8-edge resize anchors opposite edge cleanly
        let floating_init = WindowRect {
            x: 600.0,
            y: 220.0,
            width: 348.0,
            height: 580.0,
        };
        let init_right = floating_init.x + floating_init.width; // 948
        let init_bottom = floating_init.y + floating_init.height; // 800

        let e = compute_resized_drawer_rect(floating_init, &mon, "e", 60.0, 0.0, false, DockSide::Right);
        assert_eq!((e.x, e.y, e.width, e.height), (600.0, 220.0, 408.0, 580.0));

        let w = compute_resized_drawer_rect(floating_init, &mon, "w", -52.0, 0.0, false, DockSide::Right);
        assert_eq!(w.x + w.width, init_right);
        assert_eq!((w.x, w.width, w.y, w.height), (548.0, 400.0, 220.0, 580.0));

        let s = compute_resized_drawer_rect(floating_init, &mon, "s", 0.0, 80.0, false, DockSide::Right);
        assert_eq!((s.x, s.y, s.width, s.height), (600.0, 220.0, 348.0, 660.0));

        let n = compute_resized_drawer_rect(floating_init, &mon, "n", 0.0, -70.0, false, DockSide::Right);
        assert_eq!(n.y + n.height, init_bottom);
        assert_eq!((n.x, n.y, n.width, n.height), (600.0, 150.0, 348.0, 650.0));

        let se = compute_resized_drawer_rect(floating_init, &mon, "se", 52.0, 40.0, false, DockSide::Right);
        assert_eq!((se.x, se.y, se.width, se.height), (600.0, 220.0, 400.0, 620.0));

        let sw = compute_resized_drawer_rect(floating_init, &mon, "sw", -52.0, 40.0, false, DockSide::Right);
        assert_eq!(sw.x + sw.width, init_right);
        assert_eq!((sw.x, sw.y, sw.width, sw.height), (548.0, 220.0, 400.0, 620.0));

        let ne = compute_resized_drawer_rect(floating_init, &mon, "ne", 52.0, -40.0, false, DockSide::Right);
        assert_eq!(ne.y + ne.height, init_bottom);
        assert_eq!((ne.x, ne.y, ne.width, ne.height), (600.0, 180.0, 400.0, 620.0));

        let nw = compute_resized_drawer_rect(floating_init, &mon, "nw", -52.0, -40.0, false, DockSide::Right);
        assert_eq!(nw.x + nw.width, init_right);
        assert_eq!(nw.y + nw.height, init_bottom);
        assert_eq!((nw.x, nw.y, nw.width, nw.height), (548.0, 180.0, 400.0, 620.0));

        // 2. Min / max clamping & work-area bounds clamping in floating mode
        let min_clamp = compute_resized_drawer_rect(floating_init, &mon, "se", -400.0, -400.0, false, DockSide::Right);
        assert_eq!((min_clamp.width, min_clamp.height), (300.0, 400.0));
        assert_eq!((min_clamp.x, min_clamp.y), (600.0, 220.0));

        let max_clamp = compute_resized_drawer_rect(floating_init, &mon, "nw", -900.0, -900.0, false, DockSide::Right);
        assert_eq!(max_clamp.width, 640.0);
        assert_eq!(max_clamp.x + max_clamp.width, init_right);
        // Anchored at init_bottom=800, work_top=30 => max available height = 770 (<= 920)
        assert_eq!(max_clamp.y, 30.0);
        assert_eq!(max_clamp.height, 770.0);

        // 3. Right-docked flush resize keeps right edge locked to work_x + work_width (1920)
        let right_docked = WindowRect {
            x: 1920.0 - 348.0,
            y: 250.0,
            width: 348.0,
            height: 580.0,
        };
        let rd_w = compute_resized_drawer_rect(right_docked, &mon, "w", -120.0, 0.0, true, DockSide::Right);
        assert_eq!(rd_w.width, 468.0);
        assert_eq!(rd_w.x + rd_w.width, 1920.0);

        let rd_sw = compute_resized_drawer_rect(right_docked, &mon, "sw", -500.0, 90.0, true, DockSide::Right);
        assert_eq!(rd_sw.width, 640.0);
        assert_eq!(rd_sw.x + rd_sw.width, 1920.0);
        assert_eq!((rd_sw.y, rd_sw.height), (250.0, 670.0));

        let rd_nw = compute_resized_drawer_rect(right_docked, &mon, "nw", 100.0, -60.0, true, DockSide::Right);
        assert_eq!(rd_nw.width, 300.0); // 348 - 100 = 248 -> clamped to 300
        assert_eq!(rd_nw.x + rd_nw.width, 1920.0);
        assert_eq!(rd_nw.y + rd_nw.height, 250.0 + 580.0);
        assert_eq!(rd_nw.height, 640.0);

        // 4. Left-docked flush resize keeps left edge locked to work_x (0)
        let left_docked = WindowRect {
            x: 0.0,
            y: 250.0,
            width: 348.0,
            height: 580.0,
        };
        let ld_e = compute_resized_drawer_rect(left_docked, &mon, "e", 152.0, 0.0, true, DockSide::Left);
        assert_eq!(ld_e.x, 0.0);
        assert_eq!(ld_e.width, 500.0);

        let ld_se = compute_resized_drawer_rect(left_docked, &mon, "se", 600.0, 100.0, true, DockSide::Left);
        assert_eq!(ld_se.x, 0.0);
        assert_eq!(ld_se.width, 640.0);
        assert_eq!((ld_se.y, ld_se.height), (250.0, 680.0));

        let ld_ne = compute_resized_drawer_rect(left_docked, &mon, "ne", -200.0, -50.0, true, DockSide::Left);
        assert_eq!(ld_ne.x, 0.0);
        assert_eq!(ld_ne.width, 300.0);
        assert_eq!(ld_ne.y, 200.0);
        assert_eq!(ld_ne.height, 630.0);

        // 5. Windows 150% DPI math (physical pixels in MonitorRect & WindowRect)
        let win_150 = MonitorRect {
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
        let win_init = WindowRect {
            x: 2560.0 - 348.0 * 1.5, // 2038.0
            y: 300.0,
            width: 348.0 * 1.5,  // 522.0
            height: 580.0 * 1.5, // 870.0
        };
        // Drag west by -150 physical px (-100 logical px) and south by +150 physical px (+100 logical px)
        let win_resized = compute_resized_drawer_rect(
            win_init,
            &win_150,
            "sw",
            -150.0,
            150.0,
            true,
            DockSide::Right,
        );
        assert_eq!(win_resized.width, 448.0 * 1.5); // 672.0 physical == 448 logical
        assert_eq!(win_resized.height, 680.0 * 1.5); // 1020.0 physical == 680 logical
        assert_eq!(win_resized.x + win_resized.width, 2560.0);
        assert_eq!(win_resized.y, 300.0);

        // Exceed max logical width (640 * 1.5 = 960 physical) and shrink below min (300 * 1.5 = 450)
        let win_max = compute_resized_drawer_rect(
            win_init,
            &win_150,
            "w",
            -900.0,
            0.0,
            true,
            DockSide::Right,
        );
        assert_eq!(win_max.width, 640.0 * 1.5);
        assert_eq!(win_max.x + win_max.width, 2560.0);

        let win_min = compute_resized_drawer_rect(
            win_init,
            &win_150,
            "w",
            400.0,
            0.0,
            true,
            DockSide::Right,
        );
        assert_eq!(win_min.width, 300.0 * 1.5);
        assert_eq!(win_min.x + win_min.width, 2560.0);

        // Small Windows 150% screen (1920x1080 -> 1280x680 logical work area) caps max height to (680 - 16) * 1.5 = 996
        let win_small_150 = MonitorRect {
            x: 0.0,
            y: 0.0,
            width: 1920.0,
            height: 1080.0,
            work_x: 0.0,
            work_y: 0.0,
            work_width: 1920.0,
            work_height: 1020.0,
            scale_factor: 1.5,
            is_primary: true,
        };
        let win_small_init = WindowRect {
            x: 0.0,
            y: 0.0,
            width: 348.0 * 1.5,
            height: 500.0 * 1.5,
        };
        let win_small_cap = compute_resized_drawer_rect(
            win_small_init,
            &win_small_150,
            "s",
            0.0,
            600.0,
            true,
            DockSide::Left,
        );
        assert!((win_small_cap.height - (680.0 - 16.0) * 1.5).abs() < 1e-6);
    }

    #[test]
    fn floating_resize_near_mixed_dpi_seam_stays_on_original_monitor_and_clamps_inside_work_area() {
        // Exact dual-monitor regression: left 1920x1080 @ 150% + right 1920x1080 @ 100%
        let left_150 = MonitorRect {
            x: 0.0,
            y: 0.0,
            width: 1920.0,
            height: 1080.0,
            work_x: 0.0,
            work_y: 0.0,
            work_width: 1920.0,
            work_height: 1020.0,
            scale_factor: 1.5,
            is_primary: true,
        };
        let right_100 = MonitorRect {
            x: 1920.0,
            y: 0.0,
            width: 1920.0,
            height: 1080.0,
            work_x: 1920.0,
            work_y: 0.0,
            work_width: 1920.0,
            work_height: 1040.0,
            scale_factor: 1.0,
            is_primary: false,
        };
        let monitors = vec![left_150, right_100];

        // Floating drawer near the seam on left monitor: x=1470, logical 300x580 -> physical 450x870.
        // Center X = 1470 + 225 = 1695 (< 1920, clearly on left monitor).
        // Expanding width 300 -> 640 would shift naïve center to 1470 + 480 = 1950 (past seam 1920!).
        let floating_on_left = WindowRect {
            x: 1470.0,
            y: 120.0,
            width: 300.0 * 1.5,
            height: 580.0 * 1.5,
        };
        let expanded = compute_floating_drawer_resize_on_current_monitor(
            &monitors,
            floating_on_left,
            DrawerDimensions::clamped(640.0, 580.0, 6.0),
        );
        assert_eq!(expanded.width, 640.0 * 1.5); // 960px physical at left monitor's 150% DPI
        assert_eq!(expanded.height, 580.0 * 1.5); // 870px physical
        assert_eq!(expanded.x, 1920.0 - 960.0); // clamped inside left work area, never jumps to x=1920!
        assert!(expanded.x >= left_150.work_x);
        assert!(expanded.x + expanded.width <= left_150.work_x + left_150.work_width);
        assert_eq!(expanded.y, 120.0);
        assert!(expanded.y + expanded.height <= left_150.work_y + left_150.work_height);

        // Expanding height to 920px logical on the same 150% screen (logical work_h = 680) caps to (680 - 16) * 1.5 = 996
        let tall = compute_floating_drawer_resize_on_current_monitor(
            &monitors,
            floating_on_left,
            DrawerDimensions::clamped(640.0, 920.0, 6.0),
        );
        assert_eq!(tall.x, 960.0);
        assert_eq!(tall.width, 960.0);
        assert_eq!(tall.height, ((1020.0_f64 / 1.5 - 16.0) * 1.5).round()); // 996.0
        assert!(tall.y >= left_150.work_y);
        assert!(tall.y + tall.height <= left_150.work_y + left_150.work_height);
    }
}
