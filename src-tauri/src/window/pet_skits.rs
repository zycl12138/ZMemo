use std::time::{Duration, Instant};

use crate::db::PetToyStateDto;
use crate::window::geometry::MonitorRect;
use crate::window::pet_physics::habits::HabitProfile;
use crate::window::pet_physics::{
    compute_bottom_strip_x_bounds, find_nearest_monitor_index, resolve_locomotion_anim,
    sanitize_scale, step_walk_toward_x, PetBody, PetDesktopZoneMode, PetFacing, PetStripAlign,
    PetSurface, WalkTowardStatus, PET_CHASE_ACCEL, PET_WINDOW_SIZE,
};

pub const TOY_LASER_DURATION: Duration = Duration::from_secs(9);
pub const TOY_FLOATING_DURATION: Duration = Duration::from_secs(8);
pub const TOY_WILD_BUTTERFLY_DURATION: Duration = Duration::from_secs(12);
pub const TOY_AUTONOMOUS_BUBBLES_DURATION: Duration = Duration::from_secs(11);
pub const TOY_THROW_DURATION: Duration = Duration::from_secs(5);
pub const TOY_CAUGHT_HOLD: Duration = Duration::from_millis(650);
pub const TOY_PHASE_INTERVAL_SECS: f64 = 0.10; // ~10 Hz discrete sprite stepping while active

pub const GIFT_BADGES: &[&str] = &["gift-star", "gift-fish", "gift-clover", "gift-crane"];

pub fn is_gift_badge(badge: Option<&str>) -> bool {
    badge.map(|b| GIFT_BADGES.contains(&b)).unwrap_or(false)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkitKind {
    EdgePeekaboo,
    TreasureHunt,
    BoxAmbush,
    PropPlay,
    WildButterfly,
    PerchSlip,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PropPlayVariant {
    CoffeeSniff,
    PlantPoke,
    LampCozy,
    BookRead,
}

impl PropPlayVariant {
    pub fn skit_prop_str(self) -> &'static str {
        match self {
            Self::CoffeeSniff => "coffee-sniff",
            Self::PlantPoke => "plant-poke",
            Self::LampCozy => "lamp-cozy",
            Self::BookRead => "book-read",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PropPlaySelection {
    RouteToBoxAmbush,
    Variant(PropPlayVariant),
}

/// Inspect `active_props` first so owned enabled props take priority; `prop-cardboard-box`
/// routes to `BoxAmbush`. When the user has no active props, fall back to a temporary cup or
/// book prop so non-RPG / new users still enjoy `PropPlay`.
pub fn select_prop_play_target(active_props: &[String], roll: u64) -> PropPlaySelection {
    let mut owned: Vec<PropPlaySelection> = Vec::with_capacity(active_props.len());
    for prop in active_props {
        match prop.as_str() {
            "prop-coffee-mug" => owned.push(PropPlaySelection::Variant(PropPlayVariant::CoffeeSniff)),
            "prop-mini-plant" => owned.push(PropPlaySelection::Variant(PropPlayVariant::PlantPoke)),
            "prop-cardboard-box" => owned.push(PropPlaySelection::RouteToBoxAmbush),
            "prop-night-lamp" => owned.push(PropPlaySelection::Variant(PropPlayVariant::LampCozy)),
            "prop-story-book" => owned.push(PropPlaySelection::Variant(PropPlayVariant::BookRead)),
            _ => {}
        }
    }
    if !owned.is_empty() {
        return owned[(roll as usize) % owned.len()];
    }
    if (roll & 1) == 0 {
        PropPlaySelection::Variant(PropPlayVariant::CoffeeSniff)
    } else {
        PropPlaySelection::Variant(PropPlayVariant::BookRead)
    }
}

/// Select the next eligible skit, avoiding repeating `last_skit`.
/// `PerchSlip` is strictly eligible ONLY when `surface == PetSurface::WindowTop`.
pub fn select_next_skit(
    surface: PetSurface,
    last_skit: Option<SkitKind>,
    roll: u64,
) -> SkitKind {
    let mut pool = vec![
        SkitKind::EdgePeekaboo,
        SkitKind::TreasureHunt,
        SkitKind::BoxAmbush,
        SkitKind::PropPlay,
        SkitKind::WildButterfly,
    ];
    if surface == PetSurface::WindowTop {
        pool.push(SkitKind::PerchSlip);
    }
    if let Some(last) = last_skit {
        if pool.len() > 1 {
            pool.retain(|&k| k != last);
        }
    }
    pool[(roll as usize) % pool.len()]
}

/// Resolve the species-specific throw toy kind (`"frisbee" | "paper-plane" | "ufo"`).
pub fn throw_toy_kind_for_profile(profile: HabitProfile) -> &'static str {
    match profile {
        HabitProfile::Puppy => "frisbee",
        HabitProfile::Cat => "paper-plane",
        HabitProfile::Pixel => "ufo",
    }
}

/// Resolve the horizontal `(min_x, max_x)` bounds for the pet window's top-left `x` inside the
/// current allowed zone (anchored `WindowTop`, `BottomStrip`, or full monitor work area).
pub fn allowed_pet_x_bounds(
    body: &PetBody,
    monitors: &[MonitorRect],
    zone_mode: PetDesktopZoneMode,
    strip_width_pct: i32,
    strip_align: PetStripAlign,
) -> (f64, f64, f64, f64, f64) {
    let scale = body.current_scale.clamp(0.5, 4.0);
    let pet_sz = body.effective_window_size();

    if let Some(idx) = find_nearest_monitor_index(monitors, body.center_x(), body.center_y()) {
        let mon = &monitors[idx];
        let m_scale = sanitize_scale(mon.scale_factor);
        let m_pet_sz = body.window_size.max(PET_WINDOW_SIZE) * m_scale;

        if body.surface == PetSurface::WindowTop {
            if let Some(win) = body.anchored_window {
                let min_x = win.x;
                let max_x = (win.right() - m_pet_sz).max(min_x);
                return (
                    min_x,
                    max_x,
                    mon.work_y,
                    mon.work_y + mon.work_height,
                    m_scale,
                );
            }
        }

        if zone_mode == PetDesktopZoneMode::BottomStrip {
            let (min_x, max_x) =
                compute_bottom_strip_x_bounds(mon, m_pet_sz, strip_width_pct, strip_align);
            return (
                min_x,
                max_x,
                mon.work_y,
                mon.work_y + mon.work_height,
                m_scale,
            );
        }

        let min_x = mon.work_x;
        let max_x = (mon.work_x + mon.work_width - m_pet_sz).max(min_x);
        return (
            min_x,
            max_x,
            mon.work_y,
            mon.work_y + mon.work_height,
            m_scale,
        );
    }

    (
        body.x - 240.0 * scale,
        body.x + 240.0 * scale,
        body.y - 200.0 * scale,
        body.y + pet_sz,
        scale,
    )
}

// ============================================================================
// Interactive Toy Sessions (`PetActivity::PlayingToy`)
// ============================================================================

#[derive(Debug, Clone)]
pub struct LaserToyState {
    pub ends_at: Instant,
    pub target_x: f64,
    pub target_y: f64,
    pub anchor_x: f64,
    pub anchor_y: f64,
    pub last_cursor: Option<(f64, f64)>,
    pub last_cursor_moved_at: Option<Instant>,
    pub pounce_until: Option<Instant>,
    pub next_hop_at: Instant,
    pub phase: u8,
    pub phase_accum: f64,
    pub orbit_angle: f64,
    pub pounce_count: u32,
}

#[derive(Debug, Clone)]
pub struct FloatingToyState {
    pub kind: &'static str, // "butterfly" | "bubbles"
    pub ends_at: Instant,
    pub elapsed: f64,
    pub x: f64,
    pub y: f64,
    pub vx: f64,
    pub vy: f64,
    pub base_x: f64,
    pub base_y: f64,
    pub drift_seed: f64,
    pub phase: u8,
    pub phase_accum: f64,
    pub count: u8,
    pub caught: bool,
    pub caught_until: Option<Instant>,
    pub next_bat_at: Instant,
    pub bat_anim_until: Option<Instant>,
}

#[derive(Debug, Clone)]
pub struct ThrowToyState {
    pub kind: &'static str, // "frisbee" | "paper-plane" | "ufo"
    pub profile: HabitProfile,
    pub started_at: Instant,
    pub ends_at: Instant,
    pub from_left: bool,
    pub x: f64,
    pub y: f64,
    pub vx: f64,
    pub vy: f64,
    pub phase: u8,
    pub phase_accum: f64,
    pub caught: bool,
    pub catch_announced: bool,
}

#[derive(Debug, Clone)]
pub enum ToySession {
    Laser(LaserToyState),
    Floating(FloatingToyState),
    Throw(ThrowToyState),
}

#[derive(Debug, Clone)]
pub struct ToyStepEffect {
    pub moved: bool,
    pub finished: bool,
    pub reward_affection: i64,
    pub bubble: Option<String>,
    pub transient_badge: Option<(&'static str, Duration)>,
    pub settle_anim: Option<&'static str>,
}

impl Default for ToyStepEffect {
    fn default() -> Self {
        Self {
            moved: false,
            finished: false,
            reward_affection: 0,
            bubble: None,
            transient_badge: None,
            settle_anim: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToyInteractEffect {
    Ignored,
    BubblePopped {
        remaining: u8,
        bubble: String,
    },
    Caught {
        reward_affection: i64,
        bubble: String,
    },
}

fn pick_laser_hop_x(
    current_center_x: f64,
    zone_left: f64,
    zone_right: f64,
    scale: f64,
    min_dist_logical: f64,
    max_dist_logical: f64,
    rng: u64,
) -> f64 {
    let span = (zone_right - zone_left).max(1.0);
    let span_dist = (max_dist_logical - min_dist_logical).max(1.0) as u64;
    let dist = (min_dist_logical + (rng % span_dist) as f64) * scale;
    let room_left = (current_center_x - zone_left).max(0.0);
    let room_right = (zone_right - current_center_x).max(0.0);

    let go_right = if room_right < dist * 0.7 && room_left > room_right {
        false
    } else if room_left < dist * 0.7 && room_right > room_left {
        true
    } else {
        (rng & 1) == 0
    };

    let candidate = if go_right {
        current_center_x + dist
    } else {
        current_center_x - dist
    };
    if span <= 4.0 * scale {
        (zone_left + zone_right) * 0.5
    } else {
        candidate.clamp(zone_left, zone_right)
    }
}

impl ToySession {
    pub fn start_laser(
        now: Instant,
        body: &mut PetBody,
        monitors: &[MonitorRect],
        zone_mode: PetDesktopZoneMode,
        strip_width_pct: i32,
        strip_align: PetStripAlign,
        cursor: Option<(f64, f64)>,
        rng: u64,
    ) -> Self {
        let (min_x, max_x, work_top, work_bottom, scale) =
            allowed_pet_x_bounds(body, monitors, zone_mode, strip_width_pct, strip_align);
        let pet_sz = body.effective_window_size();
        let zone_left = min_x + pet_sz * 0.12;
        let zone_right = (max_x + pet_sz * 0.88).max(zone_left);
        let floor_dot_y = (body.y + pet_sz * 0.78).clamp(work_top + 16.0 * scale, work_bottom - 8.0 * scale);

        let initial_x = if let Some((cx, cy)) = cursor {
            if cx >= min_x && cx <= max_x + pet_sz && cy >= work_top && cy <= work_bottom {
                cx.clamp(zone_left, zone_right)
            } else {
                pick_laser_hop_x(body.center_x(), zone_left, zone_right, scale, 110.0, 200.0, rng)
            }
        } else {
            pick_laser_hop_x(body.center_x(), zone_left, zone_right, scale, 110.0, 200.0, rng)
        };

        let stage = body.window_size.max(PET_WINDOW_SIZE);
        let local_x = (initial_x - body.x) / scale;
        let local_y = (floor_dot_y - body.y) / scale;
        let visible = local_x >= 8.0
            && local_x <= stage - 8.0
            && local_y >= 8.0
            && local_y <= stage - 8.0;

        body.facing = if initial_x < body.center_x() {
            PetFacing::Left
        } else {
            PetFacing::Right
        };
        body.pose = "stand".to_string();
        body.anim = "alert".to_string();
        body.mood = "excited".to_string();
        body.active_toy = Some(PetToyStateDto {
            kind: "laser".to_string(),
            x: local_x,
            y: local_y,
            vx: 0.0,
            vy: 0.0,
            visible,
            clickable: false,
            phase: 0,
            count: 1,
            caught: false,
        });

        Self::Laser(LaserToyState {
            ends_at: now + TOY_LASER_DURATION,
            target_x: initial_x,
            target_y: floor_dot_y,
            anchor_x: initial_x,
            anchor_y: floor_dot_y,
            last_cursor: cursor,
            last_cursor_moved_at: None,
            pounce_until: None,
            next_hop_at: now + Duration::from_millis(1600),
            phase: 0,
            phase_accum: 0.0,
            orbit_angle: 0.0,
            pounce_count: 0,
        })
    }

    pub fn start_floating(
        now: Instant,
        body: &mut PetBody,
        kind: &'static str,
        duration: Duration,
        rng: u64,
    ) -> Self {
        let stage = body.window_size.max(PET_WINDOW_SIZE);
        let min_x = 24.0;
        let max_x = (stage - 24.0).max(min_x + 20.0);
        let min_y = (stage * 0.30).max(58.0);
        let max_y = (stage * 0.62).max(min_y + 20.0);
        let base_x = (stage * 0.5).clamp(min_x, max_x);
        let base_y = ((min_y + max_y) * 0.5).clamp(min_y, max_y);
        let seed = ((rng % 360) as f64).to_radians();
        let init_x = (base_x + seed.cos() * (stage * 0.22)).clamp(min_x, max_x);
        let init_y = (base_y + seed.sin() * (stage * 0.10)).clamp(min_y, max_y);
        let count = if kind == "bubbles" { 3 } else { 1 };

        body.vx = 0.0;
        body.facing = if init_x < stage * 0.5 {
            PetFacing::Left
        } else {
            PetFacing::Right
        };
        body.mood = "excited".to_string();
        body.pose = "stand".to_string();
        body.anim = "perk".to_string();
        body.active_toy = Some(PetToyStateDto {
            kind: kind.to_string(),
            x: init_x,
            y: init_y,
            vx: 24.0,
            vy: -10.0,
            visible: true,
            clickable: true,
            phase: 0,
            count,
            caught: false,
        });

        Self::Floating(FloatingToyState {
            kind,
            ends_at: now + duration,
            elapsed: 0.0,
            x: init_x,
            y: init_y,
            vx: 24.0,
            vy: -10.0,
            base_x,
            base_y,
            drift_seed: seed,
            phase: 0,
            phase_accum: 0.0,
            count,
            caught: false,
            caught_until: None,
            next_bat_at: now + Duration::from_millis(1200),
            bat_anim_until: None,
        })
    }

    pub fn start_throw(
        now: Instant,
        body: &mut PetBody,
        profile: HabitProfile,
        rng: u64,
    ) -> Self {
        let kind = throw_toy_kind_for_profile(profile);
        let stage = body.window_size.max(PET_WINDOW_SIZE);
        let from_left = (rng & 1) == 0;
        let init_x = if from_left { 16.0 } else { stage - 16.0 };
        let init_y = match profile {
            HabitProfile::Puppy => stage * 0.44,
            HabitProfile::Cat => stage * 0.30,
            HabitProfile::Pixel => stage * 0.28,
        };
        let init_vx = if from_left { 120.0 } else { -120.0 };

        body.vx = 0.0;
        body.facing = if from_left {
            PetFacing::Left
        } else {
            PetFacing::Right
        };
        body.mood = "excited".to_string();
        body.pose = match profile {
            HabitProfile::Puppy => "walk",
            HabitProfile::Cat => "stand",
            HabitProfile::Pixel => "stand",
        }
        .to_string();
        body.anim = match profile {
            HabitProfile::Puppy => "fetch-ball",
            HabitProfile::Cat => "perk",
            HabitProfile::Pixel => "pixel-scan",
        }
        .to_string();

        body.active_toy = Some(PetToyStateDto {
            kind: kind.to_string(),
            x: init_x,
            y: init_y,
            vx: init_vx,
            vy: 0.0,
            visible: true,
            clickable: false,
            phase: 0,
            count: 1,
            caught: false,
        });

        Self::Throw(ThrowToyState {
            kind,
            profile,
            started_at: now,
            ends_at: now + TOY_THROW_DURATION,
            from_left,
            x: init_x,
            y: init_y,
            vx: init_vx,
            vy: 0.0,
            phase: 0,
            phase_accum: 0.0,
            caught: false,
            catch_announced: false,
        })
    }

    pub fn interact(&mut self, now: Instant, body: &mut PetBody, rng: u64) -> ToyInteractEffect {
        let Self::Floating(st) = self else {
            return ToyInteractEffect::Ignored;
        };
        if st.caught {
            return ToyInteractEffect::Ignored;
        }
        let stage = body.window_size.max(PET_WINDOW_SIZE);
        if st.kind == "bubbles" && st.count > 1 {
            st.count -= 1;
            // Shift remaining bubbles slightly for crisp pop feedback
            let min_x = 24.0;
            let max_x = (stage - 24.0).max(min_x + 20.0);
            let min_y = (stage * 0.30).max(58.0);
            let max_y = (stage * 0.62).max(min_y + 20.0);
            let dir = if (rng & 1) == 0 { 1.0 } else { -1.0 };
            st.x = (st.x + dir * 24.0).clamp(min_x, max_x);
            st.y = (st.y - 10.0).clamp(min_y, max_y);
            st.drift_seed += 1.1;
            st.bat_anim_until = Some(now + Duration::from_millis(420));
            body.pose = "happy".to_string();
            body.anim = "hop".to_string();
            body.mood = "excited".to_string();
            body.active_toy = Some(PetToyStateDto {
                kind: st.kind.to_string(),
                x: st.x,
                y: st.y,
                vx: st.vx,
                vy: st.vy,
                visible: true,
                clickable: true,
                phase: st.phase,
                count: st.count,
                caught: false,
            });
            return ToyInteractEffect::BubblePopped {
                remaining: st.count,
                bubble: "啪！戳破一个泡泡～".to_string(),
            };
        }

        // Butterfly or final bubble -> caught celebration (~650ms)
        st.caught = true;
        st.caught_until = Some(now + TOY_CAUGHT_HOLD);
        st.vx = 0.0;
        st.vy = 0.0;
        body.pose = "happy".to_string();
        body.anim = "celebrate".to_string();
        body.mood = "excited".to_string();
        body.active_toy = Some(PetToyStateDto {
            kind: st.kind.to_string(),
            x: st.x,
            y: st.y,
            vx: 0.0,
            vy: 0.0,
            visible: true,
            clickable: false,
            phase: st.phase,
            count: st.count,
            caught: true,
        });
        let bubble = if st.kind == "bubbles" {
            "啪啪啪！泡泡全戳破啦，好解压 ✨".to_string()
        } else {
            "抓住小蝴蝶啦！✨".to_string()
        };
        ToyInteractEffect::Caught {
            reward_affection: 2,
            bubble,
        }
    }

    pub fn step(
        &mut self,
        now: Instant,
        dt: f64,
        body: &mut PetBody,
        monitors: &[MonitorRect],
        zone_mode: PetDesktopZoneMode,
        strip_width_pct: i32,
        strip_align: PetStripAlign,
        cursor: Option<(f64, f64)>,
        rng: u64,
    ) -> ToyStepEffect {
        let dt = dt.clamp(0.004, 0.05);
        match self {
            Self::Laser(st) => step_laser_toy(
                st,
                now,
                dt,
                body,
                monitors,
                zone_mode,
                strip_width_pct,
                strip_align,
                cursor,
                rng,
            ),
            Self::Floating(st) => step_floating_toy(st, now, dt, body, rng),
            Self::Throw(st) => step_throw_toy(st, now, dt, body),
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn step_laser_toy(
    st: &mut LaserToyState,
    now: Instant,
    dt: f64,
    body: &mut PetBody,
    monitors: &[MonitorRect],
    zone_mode: PetDesktopZoneMode,
    strip_width_pct: i32,
    strip_align: PetStripAlign,
    cursor: Option<(f64, f64)>,
    rng: u64,
) -> ToyStepEffect {
    let mut eff = ToyStepEffect::default();

    if now >= st.ends_at {
        body.vx = 0.0;
        body.vy = 0.0;
        body.active_toy = None;
        eff.finished = true;
        eff.reward_affection = 2;
        eff.settle_anim = Some("lick-paw");
        eff.bubble = Some("呼哧呼哧…红点点跑得真快，休息一下～".to_string());
        return eff;
    }

    let (min_x, max_x, work_top, work_bottom, scale) =
        allowed_pet_x_bounds(body, monitors, zone_mode, strip_width_pct, strip_align);
    body.sync_scale_preserving_feet(scale);
    let pet_sz = body.effective_window_size();
    let stage = body.window_size.max(PET_WINDOW_SIZE);

    let zone_left = min_x + pet_sz * 0.12;
    let zone_right = (max_x + pet_sz * 0.88).max(zone_left);
    let band_top = (body.y + pet_sz * 0.48).clamp(work_top + 10.0 * scale, work_bottom - 12.0 * scale);
    let band_bottom = (body.y + pet_sz * 0.88).clamp(band_top, work_bottom - 6.0 * scale);
    let floor_dot_y = (body.y + pet_sz * 0.78).clamp(band_top, band_bottom);

    st.orbit_angle += dt * 3.8;
    st.phase_accum += dt;
    while st.phase_accum >= TOY_PHASE_INTERVAL_SECS {
        st.phase_accum -= TOY_PHASE_INTERVAL_SECS;
        st.phase = (st.phase + 1) % 3;
    }

    // Track cursor motion inside the monitor work area without OS hooks
    let mut cursor_in_work_area = false;
    if let Some((cx, cy)) = cursor {
        let in_mon = if let Some(idx) =
            find_nearest_monitor_index(monitors, body.center_x(), body.center_y())
        {
            let m = &monitors[idx];
            cx >= m.work_x
                && cx <= m.work_x + m.work_width
                && cy >= m.work_y
                && cy <= m.work_y + m.work_height
        } else {
            true
        };
        if in_mon {
            cursor_in_work_area = true;
            let moved_cursor = st
                .last_cursor
                .map(|(px, py)| (cx - px).hypot(cy - py) >= 4.0 * scale)
                .unwrap_or(false);
            if moved_cursor {
                st.last_cursor_moved_at = Some(now);
            }
            st.last_cursor = Some((cx, cy));
        }
    }

    let cursor_active = cursor_in_work_area
        && st
            .last_cursor_moved_at
            .map(|t| now.saturating_duration_since(t) <= Duration::from_millis(1400))
            .unwrap_or(false);

    let prev_tx = st.target_x;
    let prev_ty = st.target_y;

    if cursor_active {
        if let Some((cx, cy)) = st.last_cursor {
            let jitter_x = (st.orbit_angle * 1.4).sin() * 12.0 * scale;
            let jitter_y = (st.orbit_angle * 2.1).cos() * 6.0 * scale;
            let goal_x = (cx + jitter_x).clamp(zone_left, zone_right);
            let goal_y = (cy + jitter_y).clamp(band_top, band_bottom);
            let alpha = (dt * 8.0).min(1.0);
            st.target_x += (goal_x - st.target_x) * alpha;
            st.target_y += (goal_y - st.target_y) * alpha;
            st.anchor_x = st.target_x;
            st.anchor_y = st.target_y;
            st.next_hop_at = now + Duration::from_millis(1500);
        }
    } else {
        // Fallback autonomous orbit/hop 90..=220 logical px ahead so the laser NEVER stalls!
        if now >= st.next_hop_at {
            let hop_x = pick_laser_hop_x(
                body.center_x(),
                zone_left,
                zone_right,
                scale,
                90.0,
                220.0,
                rng,
            );
            st.anchor_x = hop_x;
            st.anchor_y = floor_dot_y;
            let next_ms = 1450 + (rng % 700);
            st.next_hop_at = now + Duration::from_millis(next_ms);
        }
        let jitter_x = st.orbit_angle.sin() * 14.0 * scale;
        let jitter_y = (st.orbit_angle * 1.7).cos() * 7.0 * scale;
        let goal_x = (st.anchor_x + jitter_x).clamp(zone_left, zone_right);
        let goal_y = (st.anchor_y + jitter_y).clamp(band_top, band_bottom);
        let alpha = (dt * 6.5).min(1.0);
        st.target_x += (goal_x - st.target_x) * alpha;
        st.target_y += (goal_y - st.target_y) * alpha;
    }

    st.target_x = st.target_x.clamp(zone_left, zone_right);
    st.target_y = st.target_y.clamp(band_top, band_bottom);

    let in_pounce = st.pounce_until.map(|t| now < t).unwrap_or(false);
    if in_pounce {
        body.vx *= 0.7;
        if body.vx.abs() < 6.0 * scale {
            body.vx = 0.0;
        }
        body.pose = "happy".to_string();
        body.anim = "pounce".to_string();
    } else {
        st.pounce_until = None;
        let pet_cx = body.center_x();
        let dx = st.target_x - pet_cx;
        if dx.abs() <= 48.0 * scale {
            // Caught up to the dot -> brief pounce (380ms) + jump dot 110..=210px away!
            st.pounce_count = st.pounce_count.saturating_add(1);
            st.pounce_until = Some(now + Duration::from_millis(380));
            body.vx = 0.0;
            body.pose = "happy".to_string();
            body.anim = "pounce".to_string();
            eff.transient_badge = Some(("sparkle", Duration::from_millis(600)));

            let jumped_x = pick_laser_hop_x(
                pet_cx,
                zone_left,
                zone_right,
                scale,
                110.0,
                210.0,
                rng.wrapping_add(st.pounce_count as u64 * 31),
            );
            st.target_x = jumped_x;
            st.anchor_x = jumped_x;
            st.target_y = floor_dot_y;
            st.anchor_y = floor_dot_y;
            st.last_cursor_moved_at = None;
            st.next_hop_at = now + Duration::from_millis(1800);
        } else {
            let desired_dir = dx.signum();
            let desired_speed = (215.0 * scale).min((dx.abs() * 3.8).max(75.0 * scale));
            let target_vx = desired_dir * desired_speed;
            let max_dv = PET_CHASE_ACCEL * scale * dt;
            let dv = (target_vx - body.vx).clamp(-max_dv, max_dv);
            body.vx += dv;

            let old_x = body.x;
            body.x = (body.x + body.vx * dt).clamp(min_x, max_x);
            if (body.x - old_x).abs() > 0.05 {
                eff.moved = true;
            }
            if dx < -2.0 {
                body.facing = PetFacing::Left;
            } else if dx > 2.0 {
                body.facing = PetFacing::Right;
            }
            let speed_logical = body.vx.abs() / scale;
            body.pose = "walk".to_string();
            body.anim = resolve_locomotion_anim(&body.anim, speed_logical).to_string();
        }
    }

    let local_x = (st.target_x - body.x) / scale;
    let local_y = (st.target_y - body.y) / scale;
    let visible = local_x >= 8.0
        && local_x <= stage - 8.0
        && local_y >= 8.0
        && local_y <= stage - 8.0;
    let vx_logical = ((st.target_x - prev_tx) / (scale * dt)).clamp(-600.0, 600.0);
    let vy_logical = ((st.target_y - prev_ty) / (scale * dt)).clamp(-600.0, 600.0);

    body.active_toy = Some(PetToyStateDto {
        kind: "laser".to_string(),
        x: local_x,
        y: local_y,
        vx: vx_logical,
        vy: vy_logical,
        visible,
        clickable: false,
        phase: st.phase,
        count: 1,
        caught: false,
    });
    eff
}

fn step_floating_toy(
    st: &mut FloatingToyState,
    now: Instant,
    dt: f64,
    body: &mut PetBody,
    rng: u64,
) -> ToyStepEffect {
    let mut eff = ToyStepEffect::default();
    let stage = body.window_size.max(PET_WINDOW_SIZE);

    if st.caught {
        if st.caught_until.map(|t| now >= t).unwrap_or(true) {
            body.active_toy = None;
            eff.finished = true;
        }
        return eff;
    }

    if now >= st.ends_at {
        body.active_toy = None;
        eff.finished = true;
        eff.bubble = Some("飞走啦～下次一定抓到！".to_string());
        return eff;
    }

    st.elapsed += dt;
    st.phase_accum += dt;
    while st.phase_accum >= TOY_PHASE_INTERVAL_SECS {
        st.phase_accum -= TOY_PHASE_INTERVAL_SECS;
        st.phase = (st.phase + 1) % 3;
    }

    let min_x = 24.0;
    let max_x = (stage - 24.0).max(min_x + 20.0);
    let min_y = (stage * 0.30).max(58.0);
    let max_y = (stage * 0.62).max(min_y + 20.0);
    let amp_x = ((max_x - min_x) * 0.42).max(16.0);
    let amp_y = ((max_y - min_y) * 0.36).max(10.0);
    let t = st.elapsed + st.drift_seed;

    let nx = (st.base_x + (t * 1.45).sin() * amp_x).clamp(min_x, max_x);
    let ny = (st.base_y + (t * 2.25).cos() * amp_y).clamp(min_y, max_y);
    st.vx = ((nx - st.x) / dt).clamp(-300.0, 300.0);
    st.vy = ((ny - st.y) / dt).clamp(-300.0, 300.0);
    st.x = nx;
    st.y = ny;

    body.facing = if st.x < stage * 0.5 {
        PetFacing::Left
    } else {
        PetFacing::Right
    };

    if now >= st.next_bat_at {
        let bat_anim = match rng % 3 {
            0 => "hop",
            1 => "pounce",
            _ => "bat-edge",
        };
        body.pose = "happy".to_string();
        body.anim = bat_anim.to_string();
        st.bat_anim_until = Some(now + Duration::from_millis(450));
        st.next_bat_at = now + Duration::from_millis(1450 + (rng % 700));
    } else if st.bat_anim_until.map(|t| now >= t).unwrap_or(false) {
        st.bat_anim_until = None;
        body.pose = "stand".to_string();
        body.anim = "perk".to_string();
    }

    body.active_toy = Some(PetToyStateDto {
        kind: st.kind.to_string(),
        x: st.x,
        y: st.y,
        vx: st.vx,
        vy: st.vy,
        visible: true,
        clickable: true,
        phase: st.phase,
        count: st.count,
        caught: false,
    });
    eff
}

fn step_throw_toy(
    st: &mut ThrowToyState,
    now: Instant,
    dt: f64,
    body: &mut PetBody,
) -> ToyStepEffect {
    let mut eff = ToyStepEffect::default();
    let stage = body.window_size.max(PET_WINDOW_SIZE);

    if now >= st.ends_at {
        body.active_toy = None;
        eff.finished = true;
        eff.reward_affection = 2;
        return eff;
    }

    st.phase_accum += dt;
    while st.phase_accum >= TOY_PHASE_INTERVAL_SECS {
        st.phase_accum -= TOY_PHASE_INTERVAL_SECS;
        st.phase = (st.phase + 1) % 3;
    }

    let elapsed = now.saturating_duration_since(st.started_at).as_secs_f64();
    let catch_start = (TOY_THROW_DURATION.as_secs_f64() - TOY_CAUGHT_HOLD.as_secs_f64()).max(3.5);

    if elapsed >= catch_start {
        st.caught = true;
        st.vx = 0.0;
        st.vy = 0.0;
        st.x = stage * 0.5;
        st.y = match st.profile {
            HabitProfile::Puppy => stage * 0.48,
            HabitProfile::Cat => stage * 0.38,
            HabitProfile::Pixel => stage * 0.34,
        };
        if !st.catch_announced {
            st.catch_announced = true;
            body.pose = "happy".to_string();
            match st.profile {
                HabitProfile::Puppy => {
                    body.anim = "celebrate".to_string();
                    eff.transient_badge = Some(("sparkle", TOY_CAUGHT_HOLD));
                    eff.bubble = Some("汪！稳稳接住飞盘啦！🥏".to_string());
                }
                HabitProfile::Cat => {
                    body.anim = "pat".to_string();
                    eff.transient_badge = Some(("sparkle", TOY_CAUGHT_HOLD));
                    eff.bubble = Some("啪！纸飞机被本喵截获啦 ✈️".to_string());
                }
                HabitProfile::Pixel => {
                    body.anim = "celebrate".to_string();
                    eff.transient_badge = Some(("idea", TOY_CAUGHT_HOLD));
                    eff.bubble = Some("UFO 牵引光束捕获成功！🛸".to_string());
                }
            }
        }
    } else {
        // Smooth two-phase flight across the upper/mid stage converging at mid-stage for catch
        let progress = (elapsed / catch_start).clamp(0.0, 1.0);
        let dir = if st.from_left { 1.0 } else { -1.0 };
        let center = stage * 0.5;
        let span = (stage * 0.38).max(40.0);

        let (nx, ny) = match st.profile {
            HabitProfile::Puppy => {
                // Frisbee sweeps across and arcs smoothly into mid-stage catch
                let x = center + dir * (progress * std::f64::consts::PI * 1.5).cos() * -span * (1.0 - progress * 0.65);
                let y = stage * 0.44 - (progress * std::f64::consts::PI * 2.0).sin().abs() * (stage * 0.14);
                (x, y)
            }
            HabitProfile::Cat => {
                // Paper-plane glides in a graceful loop across the upper stage
                let x = center + dir * ((progress * std::f64::consts::PI * 2.0).sin()) * span * (1.0 - progress * 0.35);
                let y = stage * 0.28 + (progress * std::f64::consts::PI * 2.5).sin() * (stage * 0.10);
                (x, y)
            }
            HabitProfile::Pixel => {
                // UFO zips briskly across upper stage then hovers to center for beam capture
                let x = center + dir * (progress * std::f64::consts::PI * 3.0).cos() * -span * (1.0 - progress * 0.7);
                let y = stage * 0.26 + (progress * std::f64::consts::PI * 4.0).sin() * (stage * 0.06);
                (x, y)
            }
        };

        let clamped_x = nx.clamp(16.0, (stage - 16.0).max(16.0));
        let clamped_y = ny.clamp(18.0, (stage * 0.62).max(18.0));
        st.vx = ((clamped_x - st.x) / dt).clamp(-500.0, 500.0);
        st.vy = ((clamped_y - st.y) / dt).clamp(-500.0, 500.0);
        st.x = clamped_x;
        st.y = clamped_y;

        body.facing = if st.x < stage * 0.5 {
            PetFacing::Left
        } else {
            PetFacing::Right
        };

        match st.profile {
            HabitProfile::Puppy => {
                if progress >= 0.62 {
                    body.pose = "happy".to_string();
                    body.anim = "hop".to_string();
                } else {
                    body.pose = "walk".to_string();
                    body.anim = "fetch-ball".to_string();
                }
            }
            HabitProfile::Cat => {
                if progress >= 0.55 {
                    body.pose = "happy".to_string();
                    body.anim = "bat-edge".to_string();
                } else {
                    body.pose = "stand".to_string();
                    body.anim = "perk".to_string();
                }
            }
            HabitProfile::Pixel => {
                body.pose = "stand".to_string();
                body.anim = "pixel-scan".to_string();
            }
        }
    }

    body.active_toy = Some(PetToyStateDto {
        kind: st.kind.to_string(),
        x: st.x,
        y: st.y,
        vx: st.vx,
        vy: st.vy,
        visible: true,
        clickable: false,
        phase: st.phase,
        count: 1,
        caught: st.caught,
    });
    eff
}

// ============================================================================
// Multi-Stage Skit Choreography (`PetActivity::PerformingSkit`)
// ============================================================================

#[derive(Debug, Clone)]
pub enum SkitSession {
    EdgePeekaboo {
        stage: u8, // 0: walk to edge, 1: peek, 2: shy retreat
        stage_until: Instant,
        edge_target_x: f64,
        edge_is_right: bool,
        retreat_target_x: f64,
    },
    TreasureHunt {
        stage: u8, // 0: alert, 1: stroll to spot, 2: dig/sniff, 3: present gift, 4: claimed celebrate
        stage_until: Instant,
        spot_x: f64,
        gift_badge: &'static str,
        claimed: bool,
    },
    BoxAmbush {
        stage: u8, // 0: box-hide (clickable), 1: box-pop
        stage_until: Instant,
        popped_by_click: bool,
    },
    PropPlay {
        variant: PropPlayVariant,
        stage: u8,
        stage_until: Instant,
    },
    PerchSlip {
        stage: u8, // 0: slip wobble, 1: recover pretending nothing happened
        stage_until: Instant,
    },
}

#[derive(Debug, Clone, Default)]
pub struct SkitStepEffect {
    pub moved: bool,
    pub finished: bool,
    pub bubble: Option<(String, Duration)>,
    pub reward_affection: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SkitInteractEffect {
    Ignored,
    BoxPopped {
        reward_affection: i64,
        bubble: String,
    },
    GiftClaimed {
        reward_affection: i64,
        bubble: String,
    },
}

impl SkitSession {
    pub fn kind(&self) -> SkitKind {
        match self {
            Self::EdgePeekaboo { .. } => SkitKind::EdgePeekaboo,
            Self::TreasureHunt { .. } => SkitKind::TreasureHunt,
            Self::BoxAmbush { .. } => SkitKind::BoxAmbush,
            Self::PropPlay { .. } => SkitKind::PropPlay,
            Self::PerchSlip { .. } => SkitKind::PerchSlip,
        }
    }

    pub fn start_edge_peekaboo(
        now: Instant,
        body: &mut PetBody,
        monitors: &[MonitorRect],
        zone_mode: PetDesktopZoneMode,
        strip_width_pct: i32,
        strip_align: PetStripAlign,
        rng: u64,
    ) -> (Self, Option<(String, Duration)>) {
        let (min_x, max_x, _wt, _wb, scale) =
            allowed_pet_x_bounds(body, monitors, zone_mode, strip_width_pct, strip_align);
        let dist_left = (body.x - min_x).abs();
        let dist_right = (max_x - body.x).abs();
        let edge_is_right = if (dist_left - dist_right).abs() < 40.0 * scale {
            (rng & 1) == 0
        } else {
            dist_right < dist_left
        };
        let edge_target_x = if edge_is_right { max_x } else { min_x };
        let retreat_offset = 32.0 * scale;
        let retreat_target_x = if edge_is_right {
            (edge_target_x - retreat_offset).clamp(min_x, max_x)
        } else {
            (edge_target_x + retreat_offset).clamp(min_x, max_x)
        };

        body.skit_prop = None;
        body.scene_badge = None;
        body.mood = "cozy".to_string();
        body.pose = "walk".to_string();
        body.anim = "walk".to_string();
        body.facing = if edge_target_x < body.x {
            PetFacing::Left
        } else {
            PetFacing::Right
        };

        (
            Self::EdgePeekaboo {
                stage: 0,
                stage_until: now + Duration::from_millis(2800),
                edge_target_x,
                edge_is_right,
                retreat_target_x,
            },
            None,
        )
    }

    pub fn start_treasure_hunt(
        now: Instant,
        body: &mut PetBody,
        monitors: &[MonitorRect],
        zone_mode: PetDesktopZoneMode,
        strip_width_pct: i32,
        strip_align: PetStripAlign,
        rng: u64,
    ) -> (Self, Option<(String, Duration)>) {
        let (min_x, max_x, _wt, _wb, scale) =
            allowed_pet_x_bounds(body, monitors, zone_mode, strip_width_pct, strip_align);
        let offset = (80.0 + (rng % 85) as f64) * scale;
        let go_right = if body.x + offset <= max_x {
            (rng & 1) == 0 || body.x - offset < min_x
        } else {
            false
        };
        let spot_x = if go_right {
            (body.x + offset).clamp(min_x, max_x)
        } else {
            (body.x - offset).clamp(min_x, max_x)
        };
        let gift_badge = GIFT_BADGES[((rng >> 4) as usize) % GIFT_BADGES.len()];

        body.vx = 0.0;
        body.skit_prop = None;
        body.scene_badge = Some("idea".to_string());
        body.mood = "excited".to_string();
        body.pose = "stand".to_string();
        body.anim = "alert".to_string();

        (
            Self::TreasureHunt {
                stage: 0,
                stage_until: now + Duration::from_millis(900),
                spot_x,
                gift_badge,
                claimed: false,
            },
            Some(("咦？那边好像藏着什么好东西…".to_string(), Duration::from_millis(1400))),
        )
    }

    pub fn start_box_ambush(
        now: Instant,
        body: &mut PetBody,
    ) -> (Self, Option<(String, Duration)>) {
        body.vx = 0.0;
        body.skit_prop = Some("box-hide".to_string());
        body.scene_badge = None;
        body.mood = "cozy".to_string();
        body.pose = "sit".to_string();
        body.anim = "perk".to_string();

        (
            Self::BoxAmbush {
                stage: 0,
                stage_until: now + Duration::from_millis(3600),
                popped_by_click: false,
            },
            Some(("躲进纸箱里…看不见我～".to_string(), Duration::from_millis(3400))),
        )
    }

    pub fn start_prop_play(
        now: Instant,
        body: &mut PetBody,
        variant: PropPlayVariant,
        profile: HabitProfile,
        is_night: bool,
    ) -> (Self, Option<(String, Duration)>) {
        body.vx = 0.0;
        body.skit_prop = Some(variant.skit_prop_str().to_string());
        body.mood = "cozy".to_string();

        match variant {
            PropPlayVariant::CoffeeSniff => {
                body.scene_badge = Some("steam".to_string());
                body.pose = "sit".to_string();
                body.anim = "tilt".to_string();
                (
                    Self::PropPlay {
                        variant,
                        stage: 0,
                        stage_until: now + Duration::from_millis(1300),
                    },
                    Some(("凑近闻一下咖啡香…".to_string(), Duration::from_millis(1400))),
                )
            }
            PropPlayVariant::PlantPoke => {
                body.scene_badge = Some("music".to_string());
                body.pose = "sit".to_string();
                body.anim = if profile == HabitProfile::Cat {
                    "lick-paw"
                } else {
                    "pat"
                }
                .to_string();
                (
                    Self::PropPlay {
                        variant,
                        stage: 0,
                        stage_until: now + Duration::from_millis(2600),
                    },
                    Some((
                        "帮小绿植数数长了几片新叶子～".to_string(),
                        Duration::from_millis(2600),
                    )),
                )
            }
            PropPlayVariant::LampCozy => {
                body.scene_badge = Some(if is_night { "night-moon" } else { "music" }.to_string());
                body.pose = "lie".to_string();
                body.anim = if profile == HabitProfile::Cat {
                    "loaf"
                } else {
                    "wait-lie"
                }
                .to_string();
                (
                    Self::PropPlay {
                        variant,
                        stage: 0,
                        stage_until: now + Duration::from_millis(3200),
                    },
                    Some((
                        "窝在小夜灯旁边暖呼呼的～".to_string(),
                        Duration::from_millis(3200),
                    )),
                )
            }
            PropPlayVariant::BookRead => {
                body.scene_badge = Some("idea".to_string());
                body.pose = "sit".to_string();
                body.anim = "nod".to_string();
                (
                    Self::PropPlay {
                        variant,
                        stage: 0,
                        stage_until: now + Duration::from_millis(3000),
                    },
                    Some((
                        "认真翻两页故事书，假装很有学问".to_string(),
                        Duration::from_millis(3000),
                    )),
                )
            }
        }
    }

    pub fn start_perch_slip(
        now: Instant,
        body: &mut PetBody,
    ) -> (Self, Option<(String, Duration)>) {
        body.vx = 0.0;
        body.skit_prop = None;
        body.scene_badge = Some("sweat".to_string());
        body.mood = "needy".to_string();
        body.pose = "worried".to_string();
        body.anim = "worried-shake".to_string();
        (
            Self::PerchSlip {
                stage: 0,
                stage_until: now + Duration::from_millis(1100),
            },
            Some(("哎呀差点脚滑！".to_string(), Duration::from_millis(1200))),
        )
    }

    pub fn interact(&mut self, now: Instant, body: &mut PetBody) -> SkitInteractEffect {
        match self {
            Self::BoxAmbush {
                stage,
                stage_until,
                popped_by_click,
            } if *stage == 0 => {
                *stage = 1;
                *popped_by_click = true;
                *stage_until = now + Duration::from_millis(1400);
                body.skit_prop = Some("box-pop".to_string());
                body.scene_badge = Some("sparkle".to_string());
                body.pose = "happy".to_string();
                body.anim = "celebrate".to_string();
                body.mood = "excited".to_string();
                SkitInteractEffect::BoxPopped {
                    reward_affection: 2,
                    bubble: "啵！吓到你没有～".to_string(),
                }
            }
            Self::TreasureHunt {
                stage,
                stage_until,
                claimed,
                ..
            } if *stage == 3 && !*claimed => {
                *stage = 4;
                *claimed = true;
                *stage_until = now + Duration::from_millis(900);
                body.scene_badge = Some("sparkle".to_string());
                body.pose = "happy".to_string();
                body.anim = "celebrate".to_string();
                body.mood = "excited".to_string();
                SkitInteractEffect::GiftClaimed {
                    reward_affection: 2,
                    bubble: "收好这份小宝藏啦！✨".to_string(),
                }
            }
            _ => SkitInteractEffect::Ignored,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn step(
        &mut self,
        now: Instant,
        dt: f64,
        body: &mut PetBody,
        profile: HabitProfile,
        monitors: &[MonitorRect],
        zone_mode: PetDesktopZoneMode,
        strip_width_pct: i32,
        strip_align: PetStripAlign,
        cursor: Option<(f64, f64)>,
    ) -> SkitStepEffect {
        let mut eff = SkitStepEffect::default();
        let (min_x, max_x, _wt, _wb, scale) =
            allowed_pet_x_bounds(body, monitors, zone_mode, strip_width_pct, strip_align);

        match self {
            Self::EdgePeekaboo {
                stage,
                stage_until,
                edge_target_x,
                edge_is_right,
                retreat_target_x,
            } => match *stage {
                0 => {
                    let reached = walk_skit_toward_x(body, *edge_target_x, min_x, max_x, dt, monitors, zone_mode);
                    if reached.moved {
                        eff.moved = true;
                    }
                    if reached.arrived || now >= *stage_until {
                        *stage = 1;
                        *stage_until = now + Duration::from_millis(3200);
                        body.vx = 0.0;
                        body.facing = if *edge_is_right {
                            PetFacing::Left
                        } else {
                            PetFacing::Right
                        };
                        body.skit_prop = Some("peek-edge".to_string());
                        body.pose = "sit".to_string();
                        body.anim = "perk".to_string();
                        body.scene_badge = Some("idea".to_string());
                        eff.bubble = Some((
                            "悄悄偷看你在干嘛…".to_string(),
                            Duration::from_millis(3000),
                        ));
                    }
                }
                1 => {
                    let cursor_near = cursor
                        .map(|(cx, cy)| {
                            (cx - body.center_x()).hypot(cy - body.center_y()) <= 120.0 * scale
                        })
                        .unwrap_or(false);
                    if cursor_near || now >= *stage_until {
                        *stage = 2;
                        *stage_until = now + Duration::from_millis(1400);
                        body.skit_prop = None;
                        body.scene_badge = None;
                        body.pose = "sit".to_string();
                        body.anim = "shy".to_string();
                        body.mood = "cozy".to_string();
                        eff.bubble = Some((
                            "哎呀被你发现啦！".to_string(),
                            Duration::from_millis(1800),
                        ));
                    }
                }
                _ => {
                    // Gently retreat slightly inward without teleporting
                    let dx = *retreat_target_x - body.x;
                    if dx.abs() > 1.5 * scale {
                        let step = (90.0 * scale * dt).min(dx.abs());
                        body.x = (body.x + dx.signum() * step).clamp(min_x, max_x);
                        eff.moved = true;
                    }
                    if now >= *stage_until {
                        body.skit_prop = None;
                        body.scene_badge = None;
                        body.vx = 0.0;
                        eff.finished = true;
                    }
                }
            },
            Self::TreasureHunt {
                stage,
                stage_until,
                spot_x,
                gift_badge,
                ..
            } => match *stage {
                0 => {
                    if now >= *stage_until {
                        *stage = 1;
                        *stage_until = now + Duration::from_millis(1800);
                        body.scene_badge = None;
                        body.pose = "walk".to_string();
                        body.anim = "walk".to_string();
                    }
                }
                1 => {
                    let walked = walk_skit_toward_x(body, *spot_x, min_x, max_x, dt, monitors, zone_mode);
                    if walked.moved {
                        eff.moved = true;
                    }
                    if walked.arrived || now >= *stage_until {
                        *stage = 2;
                        *stage_until = now + Duration::from_millis(1300);
                        body.vx = 0.0;
                        body.pose = "stand".to_string();
                        body.anim = match profile {
                            HabitProfile::Puppy => "dig",
                            HabitProfile::Cat => "pounce",
                            HabitProfile::Pixel => "pixel-scan",
                        }
                        .to_string();
                    }
                }
                2 => {
                    if now >= *stage_until {
                        *stage = 3;
                        *stage_until = now + Duration::from_millis(4200);
                        if let Some((cx, _)) = cursor {
                            body.facing = if cx < body.center_x() {
                                PetFacing::Left
                            } else {
                                PetFacing::Right
                            };
                        }
                        body.scene_badge = Some((*gift_badge).to_string());
                        body.pose = "happy".to_string();
                        body.anim = "greet".to_string();
                        body.mood = "happy".to_string();
                        eff.bubble = Some((
                            "寻到宝啦！点一下收下吧～".to_string(),
                            Duration::from_millis(4000),
                        ));
                    }
                }
                3 | 4 => {
                    if now >= *stage_until {
                        body.scene_badge = None;
                        body.skit_prop = None;
                        eff.finished = true;
                    }
                }
                _ => {
                    body.scene_badge = None;
                    body.skit_prop = None;
                    eff.finished = true;
                }
            },
            Self::BoxAmbush {
                stage,
                stage_until,
                popped_by_click,
            } => match *stage {
                0 => {
                    if now >= *stage_until {
                        *stage = 1;
                        *stage_until = now + Duration::from_millis(1400);
                        body.skit_prop = Some("box-pop".to_string());
                        body.scene_badge = Some("sparkle".to_string());
                        body.pose = "happy".to_string();
                        body.anim = "hop".to_string();
                        body.mood = "excited".to_string();
                        let line = if *popped_by_click {
                            "啵！吓到你没有～"
                        } else {
                            match profile {
                                HabitProfile::Cat => "啵！本喵闪亮登场！",
                                HabitProfile::Puppy => "啵！汪！本汪闪亮登场！",
                                HabitProfile::Pixel => "啵！8-BIT 惊喜箱开启！",
                            }
                        };
                        eff.bubble = Some((line.to_string(), Duration::from_millis(1800)));
                    }
                }
                _ => {
                    if now >= *stage_until {
                        body.skit_prop = None;
                        body.scene_badge = None;
                        eff.finished = true;
                    }
                }
            },
            Self::PropPlay {
                variant,
                stage,
                stage_until,
            } => match variant {
                PropPlayVariant::CoffeeSniff if *stage == 0 => {
                    if now >= *stage_until {
                        *stage = 1;
                        *stage_until = now + Duration::from_millis(1500);
                        body.skit_prop = Some("coffee-sniff".to_string());
                        body.scene_badge = Some("steam".to_string());
                        body.pose = "stand".to_string();
                        body.anim = "alert".to_string();
                        eff.bubble = Some((
                            "闻一下咖啡…哇好烫！".to_string(),
                            Duration::from_millis(1800),
                        ));
                    }
                }
                _ => {
                    if now >= *stage_until {
                        body.skit_prop = None;
                        body.scene_badge = None;
                        eff.finished = true;
                    }
                }
            },
            Self::PerchSlip { stage, stage_until } => match *stage {
                0 => {
                    if now >= *stage_until {
                        *stage = 1;
                        *stage_until = now + Duration::from_millis(1800);
                        body.pose = "sit".to_string();
                        body.anim = match profile {
                            HabitProfile::Cat => "lick-paw",
                            HabitProfile::Puppy => "wag",
                            HabitProfile::Pixel => "snub",
                        }
                        .to_string();
                        body.mood = "cozy".to_string();
                        body.scene_badge = Some("sparkle".to_string());
                        eff.bubble = Some((
                            "咳咳，刚才是在热身，什么都没发生～".to_string(),
                            Duration::from_millis(2200),
                        ));
                    }
                }
                _ => {
                    if now >= *stage_until {
                        body.scene_badge = None;
                        body.skit_prop = None;
                        eff.finished = true;
                    }
                }
            },
        }

        eff
    }
}

struct SkitWalkResult {
    moved: bool,
    arrived: bool,
}

fn walk_skit_toward_x(
    body: &mut PetBody,
    target_x: f64,
    min_x: f64,
    max_x: f64,
    dt: f64,
    monitors: &[MonitorRect],
    zone_mode: PetDesktopZoneMode,
) -> SkitWalkResult {
    let clamped_target = target_x.clamp(min_x, max_x);
    let scale = body.current_scale.clamp(0.5, 4.0);
    let prev_x = body.x;

    // On WindowTop or in BottomStrip, glide smoothly clamped strictly to `[min_x, max_x]`
    // without risking crossing off the window or strip.
    if body.surface == PetSurface::WindowTop || zone_mode == PetDesktopZoneMode::BottomStrip {
        let dx = clamped_target - body.x;
        if dx.abs() <= 10.0 * scale {
            body.vx = 0.0;
            return SkitWalkResult {
                moved: false,
                arrived: true,
            };
        }
        body.facing = if dx < 0.0 {
            PetFacing::Left
        } else {
            PetFacing::Right
        };
        let speed = (88.0 * scale).min(dx.abs() / dt.max(0.01));
        body.vx = dx.signum() * speed;
        body.x = (body.x + body.vx * dt).clamp(min_x, max_x);
        body.pose = "walk".to_string();
        body.anim = "walk".to_string();
        let arrived = (clamped_target - body.x).abs() <= 10.0 * scale
            || (body.x - prev_x).abs() < 0.05;
        if arrived {
            body.vx = 0.0;
        }
        return SkitWalkResult {
            moved: (body.x - prev_x).abs() > 0.05,
            arrived,
        };
    }

    match step_walk_toward_x(body, clamped_target, dt, monitors, 12.0) {
        WalkTowardStatus::Arrived | WalkTowardStatus::Blocked => {
            body.x = body.x.clamp(min_x, max_x);
            body.vx = 0.0;
            SkitWalkResult {
                moved: (body.x - prev_x).abs() > 0.05,
                arrived: true,
            }
        }
        WalkTowardStatus::Walking => {
            body.x = body.x.clamp(min_x, max_x);
            SkitWalkResult {
                moved: (body.x - prev_x).abs() > 0.05,
                arrived: false,
            }
        }
    }
}
