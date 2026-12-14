pub const DRAWER_EXPANDED_WIDTH: f64 = 348.0;
pub const DRAWER_EXPANDED_HEIGHT: f64 = 580.0;
pub const DRAWER_COLLAPSED_WIDTH: f64 = 6.0;
pub const DRAWER_COLLAPSED_HEIGHT: f64 = 136.0;
pub const DRAWER_PEEK_WIDTH: f64 = 36.0;
pub const DRAWER_PEEK_HEIGHT: f64 = 180.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrawerSizeMode {
    Expanded,
    Collapsed,
    Peek,
}

pub const STICKY_DEFAULT_WIDTH: f64 = 280.0;
pub const STICKY_DEFAULT_HEIGHT: f64 = 300.0;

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
            let dx = px - m.center_x();
            let dy = py - m.center_y();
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

/// Compute exact flush edge-docked placement for expanded, collapsed, or peek drawer modes.
pub fn compute_drawer_rect_for_mode(
    monitors: &[MonitorRect],
    side: DockSide,
    mode: DrawerSizeMode,
    current_rect: Option<WindowRect>,
) -> Option<ResolvedDrawerPlacement> {
    let current_center = current_rect.map(|r| r.center());
    let prev_monitor = find_preferred_monitor(monitors, current_center);
    let target_idx = select_dock_monitor(monitors, side, current_center)?;
    let mon = &monitors[target_idx];
    let scale = if mon.scale_factor > 0.0 {
        mon.scale_factor
    } else {
        1.0
    };

    let (logical_w, logical_h) = match mode {
        DrawerSizeMode::Expanded => (DRAWER_EXPANDED_WIDTH, DRAWER_EXPANDED_HEIGHT),
        DrawerSizeMode::Collapsed => (DRAWER_COLLAPSED_WIDTH, DRAWER_COLLAPSED_HEIGHT),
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

/// Compute cascaded logical initial position for a new torn-off sticky window.
pub fn compute_sticky_initial_position(monitors: &[MonitorRect], open_count: usize) -> (f64, f64) {
    let Some(idx) = find_preferred_monitor(monitors, None) else {
        let offset = ((open_count % 6) as f64) * 28.0;
        return (120.0 + offset, 120.0 + offset);
    };
    let mon = &monitors[idx];
    let scale = if mon.scale_factor > 0.0 {
        mon.scale_factor
    } else {
        1.0
    };

    let work_x = mon.work_x / scale;
    let work_y = mon.work_y / scale;
    let work_w = mon.work_width / scale;
    let work_h = mon.work_height / scale;

    let step = ((open_count % 6) as f64) * 28.0;
    let base_x = work_x + (work_w - STICKY_DEFAULT_WIDTH - 400.0).max(40.0);
    let base_y = work_y + ((work_h - STICKY_DEFAULT_HEIGHT) * 0.25).max(40.0);

    let max_x = (work_x + work_w - STICKY_DEFAULT_WIDTH).max(work_x);
    let max_y = (work_y + work_h - STICKY_DEFAULT_HEIGHT).max(work_y);

    (
        (base_x + step).clamp(work_x, max_x),
        (base_y + step).clamp(work_y, max_y),
    )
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
}
