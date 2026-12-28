//! Ultra-lightweight native OS transparent toy sprite window (ZERO WebView, ~0.2 MB RAM).
//!
//! Renders desktop pet toys (`ball`, `laser`, `butterfly`, `bubbles`, `paper-plane`, `frisbee`,
//! `ufo`) at their true independent desktop screen coordinates so toys genuinely fly, bounce,
//! flutter, and land hundreds of pixels away from the pet instead of being trapped inside the
//! pet's 180–220px window.
//!
//! - **macOS**: single lazily-created borderless transparent `NSWindow` + `CALayer` `CGImage`.
//! - **Windows**: single lazily-created `WS_POPUP | WS_EX_LAYERED | WS_EX_TOPMOST` `HWND`
//!   updated atomically via `UpdateLayeredWindow` (premultiplied BGRA DIB).
//! - **Idle overhead**: `orderOut:` / `SW_HIDE` when no toy is active -> **0.00% CPU**.
//! - **Click interaction**: passive toys are 100% click-through; clickable toys (`butterfly`,
//!   `bubbles`) receive native left-clicks without stealing focus and route directly into
//!   `pet::trigger_native_toy_interact`.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

use tauri::AppHandle;

/// Logical square window size (in points on macOS, scaled by `scale` on Windows).
pub const NATIVE_TOY_WINDOW_LOGICAL_SIZE: f64 = 56.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NativeToyKind {
    Ball,
    Laser,
    Butterfly,
    Bubbles,
    PaperPlane,
    Frisbee,
    Ufo,
}

impl NativeToyKind {
    pub fn from_toy_str(kind: &str) -> Option<Self> {
        match kind {
            "ball" => Some(Self::Ball),
            "laser" => Some(Self::Laser),
            "butterfly" => Some(Self::Butterfly),
            "bubbles" => Some(Self::Bubbles),
            "paper-plane" => Some(Self::PaperPlane),
            "frisbee" => Some(Self::Frisbee),
            "ufo" => Some(Self::Ufo),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NativeToyFrame {
    pub kind: NativeToyKind,
    /// Center X in desktop coordinates (logical points on macOS; physical pixels on Windows).
    pub world_x: f64,
    /// Center Y in desktop coordinates (logical points on macOS; physical pixels on Windows).
    pub world_y: f64,
    /// Monitor scale factor (`1.0..=4.0`).
    pub scale: f64,
    /// True world horizontal velocity (logical px/s) for orientation.
    pub vx: f64,
    /// True world vertical velocity (logical px/s; positive downward) for flight pitch.
    pub vy: f64,
    /// Rotation angle in radians (used for rolling yarn ball).
    pub rot_rad: f64,
    /// Discrete sprite phase (`0..=2`).
    pub phase: u8,
    /// Item count (`1..=3` for bubbles).
    pub count: u8,
    /// True during catch / pop celebration burst.
    pub caught: bool,
    /// True when the native toy window should accept left-clicks (`butterfly`, `bubbles`).
    pub clickable: bool,
    /// Visual opacity (`0.1..=1.0`).
    pub opacity: f64,
}

// ============================================================================
// Coalesced Main-Thread Dispatch State
// ============================================================================

struct PendingToyUpdate {
    frame: Option<NativeToyFrame>,
    visible: bool,
}

fn pending_slot() -> &'static Mutex<PendingToyUpdate> {
    static SLOT: OnceLock<Mutex<PendingToyUpdate>> = OnceLock::new();
    SLOT.get_or_init(|| {
        Mutex::new(PendingToyUpdate {
            frame: None,
            visible: false,
        })
    })
}

static FLUSH_SCHEDULED: AtomicBool = AtomicBool::new(false);

fn click_app_handle() -> &'static Mutex<Option<AppHandle>> {
    static APP: OnceLock<Mutex<Option<AppHandle>>> = OnceLock::new();
    APP.get_or_init(|| Mutex::new(None))
}

/// Sync the native desktop toy window to `frame` (`None` hides the window immediately).
/// Safe to call at 60fps from the background physics thread: updates are coalesced so the UI
/// thread always paints only the latest frame with zero queue backlog.
pub fn sync_native_toy(app: &AppHandle, frame: Option<NativeToyFrame>) {
    if let Ok(mut guard) = click_app_handle().lock() {
        if guard.is_none() {
            *guard = Some(app.clone());
        }
    }

    let should_schedule = {
        let Ok(mut slot) = pending_slot().lock() else {
            return;
        };
        if frame.is_none() && !slot.visible && slot.frame.is_none() {
            return;
        }
        slot.frame = frame;
        if frame.is_some() {
            slot.visible = true;
        }
        !FLUSH_SCHEDULED.swap(true, Ordering::AcqRel)
    };

    if !should_schedule {
        return;
    }

    let app_clone = app.clone();
    let _ = app.run_on_main_thread(move || {
        FLUSH_SCHEDULED.store(false, Ordering::Release);
        let next = {
            let Ok(mut slot) = pending_slot().lock() else {
                return;
            };
            let f = slot.frame;
            if f.is_none() {
                slot.visible = false;
            }
            f
        };
        apply_native_toy_on_main(&app_clone, next);
    });
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
fn dispatch_native_toy_click() {
    let app_opt = click_app_handle().lock().ok().and_then(|g| g.clone());
    if let Some(app) = app_opt {
        std::thread::spawn(move || {
            let _ = crate::window::pet::interact_desktop_pet_toy(&app);
        });
    }
}

#[cfg(target_os = "macos")]
fn apply_native_toy_on_main(_app: &AppHandle, frame: Option<NativeToyFrame>) {
    macos_impl::apply_on_main(frame);
}

#[cfg(target_os = "windows")]
fn apply_native_toy_on_main(_app: &AppHandle, frame: Option<NativeToyFrame>) {
    windows_impl::apply_on_main(frame);
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn apply_native_toy_on_main(_app: &AppHandle, _frame: Option<NativeToyFrame>) {}

// ============================================================================
// Pure-Rust Anti-Aliased Software Sprite Rasterizer (RGBA or BGRA premultiplied)
// ============================================================================

struct SoftCanvas {
    size: usize,
    /// Premultiplied RGBA float channels (`0.0..=1.0`) for crisp compositing.
    buf: Vec<[f32; 4]>,
    /// Logical coordinate scale: maps `[-28..+28]` into `[0..size]`.
    px_per_unit: f32,
    half: f32,
}

impl SoftCanvas {
    fn new(size: usize) -> Self {
        let sz = size.max(16);
        Self {
            size: sz,
            buf: vec![[0.0; 4]; sz * sz],
            px_per_unit: (sz as f32) / (NATIVE_TOY_WINDOW_LOGICAL_SIZE as f32),
            half: (sz as f32) * 0.5,
        }
    }

    #[inline]
    fn to_logical(&self, px: usize, py: usize) -> (f32, f32) {
        (
            (px as f32 + 0.5 - self.half) / self.px_per_unit,
            (py as f32 + 0.5 - self.half) / self.px_per_unit,
        )
    }

    #[inline]
    fn aa_width(&self) -> f32 {
        (1.15 / self.px_per_unit).max(0.45)
    }

    #[inline]
    fn blend_pixel(&mut self, idx: usize, r: f32, g: f32, b: f32, a: f32) {
        if a <= 0.001 {
            return;
        }
        let sa = a.clamp(0.0, 1.0);
        let dst = self.buf[idx];
        let inv = 1.0 - sa;
        self.buf[idx] = [
            r * sa + dst[0] * inv,
            g * sa + dst[1] * inv,
            b * sa + dst[2] * inv,
            sa + dst[3] * inv,
        ];
    }

    fn fill_circle(&mut self, cx: f32, cy: f32, radius: f32, color: [f32; 4]) {
        let aa = self.aa_width();
        let sz = self.size;
        for py in 0..sz {
            for px in 0..sz {
                let (lx, ly) = self.to_logical(px, py);
                let d = (lx - cx).hypot(ly - cy) - radius;
                if d < aa {
                    let cov = ((aa - d) / (2.0 * aa)).clamp(0.0, 1.0);
                    self.blend_pixel(py * sz + px, color[0], color[1], color[2], color[3] * cov);
                }
            }
        }
    }

    fn stroke_circle(&mut self, cx: f32, cy: f32, radius: f32, thickness: f32, color: [f32; 4]) {
        let aa = self.aa_width();
        let half_t = thickness * 0.5;
        let sz = self.size;
        for py in 0..sz {
            for px in 0..sz {
                let (lx, ly) = self.to_logical(px, py);
                let d = ((lx - cx).hypot(ly - cy) - radius).abs() - half_t;
                if d < aa {
                    let cov = ((aa - d) / (2.0 * aa)).clamp(0.0, 1.0);
                    self.blend_pixel(py * sz + px, color[0], color[1], color[2], color[3] * cov);
                }
            }
        }
    }

    fn fill_radial_glow(&mut self, cx: f32, cy: f32, radius: f32, color: [f32; 4]) {
        let sz = self.size;
        for py in 0..sz {
            for px in 0..sz {
                let (lx, ly) = self.to_logical(px, py);
                let r = (lx - cx).hypot(ly - cy) / radius.max(0.01);
                if r < 1.0 {
                    let falloff = (1.0 - r) * (1.0 - r);
                    self.blend_pixel(
                        py * sz + px,
                        color[0],
                        color[1],
                        color[2],
                        color[3] * falloff,
                    );
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn fill_ellipse_rot(
        &mut self,
        cx: f32,
        cy: f32,
        rx: f32,
        ry: f32,
        angle_rad: f32,
        color: [f32; 4],
    ) {
        let aa = self.aa_width();
        let cos_a = angle_rad.cos();
        let sin_a = angle_rad.sin();
        let inv_rx = 1.0 / rx.max(0.1);
        let inv_ry = 1.0 / ry.max(0.1);
        let scale_r = rx.min(ry).max(0.5);
        let sz = self.size;
        for py in 0..sz {
            for px in 0..sz {
                let (lx, ly) = self.to_logical(px, py);
                let dx = lx - cx;
                let dy = ly - cy;
                let rx_p = dx * cos_a + dy * sin_a;
                let ry_p = -dx * sin_a + dy * cos_a;
                let norm = (rx_p * inv_rx).hypot(ry_p * inv_ry);
                let d = (norm - 1.0) * scale_r;
                if d < aa {
                    let cov = ((aa - d) / (2.0 * aa)).clamp(0.0, 1.0);
                    self.blend_pixel(py * sz + px, color[0], color[1], color[2], color[3] * cov);
                }
            }
        }
    }

    fn fill_capsule(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, radius: f32, color: [f32; 4]) {
        let aa = self.aa_width();
        let vx = x1 - x0;
        let vy = y1 - y0;
        let len_sq = vx * vx + vy * vy;
        let sz = self.size;
        for py in 0..sz {
            for px in 0..sz {
                let (lx, ly) = self.to_logical(px, py);
                let t = if len_sq > 1e-5 {
                    (((lx - x0) * vx + (ly - y0) * vy) / len_sq).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let proj_x = x0 + vx * t;
                let proj_y = y0 + vy * t;
                let d = (lx - proj_x).hypot(ly - proj_y) - radius;
                if d < aa {
                    let cov = ((aa - d) / (2.0 * aa)).clamp(0.0, 1.0);
                    self.blend_pixel(py * sz + px, color[0], color[1], color[2], color[3] * cov);
                }
            }
        }
    }

    fn fill_triangle(&mut self, p0: (f32, f32), p1: (f32, f32), p2: (f32, f32), color: [f32; 4]) {
        let aa = self.aa_width();
        let sz = self.size;
        // Signed area orientation
        let area = (p1.0 - p0.0) * (p2.1 - p0.1) - (p2.0 - p0.0) * (p1.1 - p0.1);
        if area.abs() < 1e-4 {
            return;
        }
        let sign = area.signum();
        let edges = [(p0, p1), (p1, p2), (p2, p0)];
        let edge_lens: [f32; 3] = [
            (p1.0 - p0.0).hypot(p1.1 - p0.1).max(1e-4),
            (p2.0 - p1.0).hypot(p2.1 - p1.1).max(1e-4),
            (p0.0 - p2.0).hypot(p0.1 - p2.1).max(1e-4),
        ];
        for py in 0..sz {
            for px in 0..sz {
                let (lx, ly) = self.to_logical(px, py);
                let mut max_out = f32::NEG_INFINITY;
                for (i, &(a, b)) in edges.iter().enumerate() {
                    let cross = (b.0 - a.0) * (ly - a.1) - (b.1 - a.1) * (lx - a.0);
                    let dist_outside = -(cross * sign) / edge_lens[i];
                    if dist_outside > max_out {
                        max_out = dist_outside;
                    }
                }
                if max_out < aa {
                    let cov = ((aa - max_out) / (2.0 * aa)).clamp(0.0, 1.0);
                    self.blend_pixel(py * sz + px, color[0], color[1], color[2], color[3] * cov);
                }
            }
        }
    }

    fn fill_rect(&mut self, x: f32, y: f32, w: f32, h: f32, color: [f32; 4]) {
        let aa = self.aa_width();
        let sz = self.size;
        let x1 = x + w;
        let y1 = y + h;
        for py in 0..sz {
            for px in 0..sz {
                let (lx, ly) = self.to_logical(px, py);
                let dx = (x - lx).max(lx - x1);
                let dy = (y - ly).max(ly - y1);
                let d = dx.max(dy);
                if d < aa {
                    let cov = ((aa - d) / (2.0 * aa)).clamp(0.0, 1.0);
                    self.blend_pixel(py * sz + px, color[0], color[1], color[2], color[3] * cov);
                }
            }
        }
    }

    fn export_bytes(&self, bgra: bool, opacity: f32) -> Vec<u8> {
        let op = opacity.clamp(0.05, 1.0);
        let mut out = Vec::with_capacity(self.buf.len() * 4);
        for px in &self.buf {
            let r = (px[0] * op * 255.0).round().clamp(0.0, 255.0) as u8;
            let g = (px[1] * op * 255.0).round().clamp(0.0, 255.0) as u8;
            let b = (px[2] * op * 255.0).round().clamp(0.0, 255.0) as u8;
            let a = (px[3] * op * 255.0).round().clamp(0.0, 255.0) as u8;
            if bgra {
                out.push(b);
                out.push(g);
                out.push(r);
                out.push(a);
            } else {
                out.push(r);
                out.push(g);
                out.push(b);
                out.push(a);
            }
        }
        out
    }
}

#[inline]
fn rot_pt(pt: (f32, f32), angle: f32) -> (f32, f32) {
    let c = angle.cos();
    let s = angle.sin();
    (pt.0 * c - pt.1 * s, pt.0 * s + pt.1 * c)
}

fn draw_sparkle_burst(c: &mut SoftCanvas, primary: [f32; 4], secondary: [f32; 4]) {
    c.stroke_circle(0.0, 0.0, 12.5, 1.8, [primary[0], primary[1], primary[2], 0.85]);
    for i in 0..6 {
        let ang = (i as f32) * std::f32::consts::TAU / 6.0;
        let p0 = (ang.cos() * 6.0, ang.sin() * 6.0);
        let p1 = (ang.cos() * 18.0, ang.sin() * 18.0);
        c.fill_capsule(p0.0, p0.1, p1.0, p1.1, 1.35, primary);
        let dot_ang = ang + std::f32::consts::FRAC_PI_6;
        c.fill_circle(dot_ang.cos() * 16.5, dot_ang.sin() * 16.5, 2.0, secondary);
    }
}

/// Render a premultiplied sprite buffer (`px_size * px_size * 4` bytes) for `frame`.
pub fn render_toy_pixels(frame: &NativeToyFrame, px_size: usize, bgra: bool) -> Vec<u8> {
    let mut c = SoftCanvas::new(px_size);
    let phase = frame.phase % 3;

    match frame.kind {
        NativeToyKind::Ball => {
            // Soft contact aura
            c.fill_radial_glow(0.0, 1.5, 13.5, [0.06, 0.14, 0.28, 0.26]);
            // Vibrant coral-sky yarn ball with 3D depth shading
            c.fill_circle(0.0, 0.0, 10.6, [0.16, 0.56, 0.94, 1.0]);
            c.fill_circle(-1.4, -1.6, 8.6, [0.35, 0.76, 0.99, 0.85]);
            c.stroke_circle(0.0, 0.0, 10.2, 1.1, [0.09, 0.36, 0.72, 0.9]);
            // Rotating yarn strands so spin is unmistakable across the desktop
            let r = frame.rot_rad as f32;
            let stripe = [0.95, 0.98, 1.0, 0.86];
            for k in 0..3 {
                let a = r + (k as f32) * (std::f32::consts::TAU / 3.0);
                let p0 = rot_pt((-7.2, -3.4), a);
                let p1 = rot_pt((7.2, 2.6), a);
                c.fill_capsule(p0.0, p0.1, p1.0, p1.1, 0.95, stripe);
            }
            // Crisp specular dot
            c.fill_circle(-3.8, -4.0, 2.2, [1.0, 1.0, 1.0, 0.75]);
        }
        NativeToyKind::Laser => {
            let pulse = match phase {
                0 => 1.0_f32,
                1 => 1.14,
                _ => 0.92,
            };
            c.fill_radial_glow(0.0, 0.0, 15.0 * pulse, [1.0, 0.14, 0.20, 0.58]);
            c.fill_circle(0.0, 0.0, 5.4 * pulse, [1.0, 0.16, 0.24, 0.96]);
            c.fill_circle(0.0, 0.0, 2.6, [1.0, 0.90, 0.92, 1.0]);
        }
        NativeToyKind::Butterfly => {
            if frame.caught {
                draw_sparkle_burst(&mut c, [1.0, 0.82, 0.24, 1.0], [1.0, 0.45, 0.65, 0.95]);
            } else {
                let flap = match phase {
                    0 => 1.0_f32,
                    1 => 0.62,
                    _ => 0.32,
                };
                let facing = if frame.vx < -1.0 { -1.0_f32 } else { 1.0_f32 };
                let tilt = (frame.vy as f32 / frame.vx.abs().max(24.0) as f32)
                    .atan()
                    .clamp(-0.42, 0.42)
                    * facing;
                // Soft glow for visibility on dark & light wallpapers
                c.fill_radial_glow(0.0, 0.0, 18.0, [1.0, 0.74, 0.38, 0.22]);
                // Upper & lower wings (symmetrical, flapping via horizontal/vertical scale)
                let wing_rx = 8.4 * flap + 2.2;
                let wing_ry = 6.2;
                let upper_l = rot_pt((-6.2 * flap - 1.8, -3.2), tilt);
                let upper_r = rot_pt((6.2 * flap + 1.8, -3.2), tilt);
                let lower_l = rot_pt((-4.8 * flap - 1.4, 4.2), tilt);
                let lower_r = rot_pt((4.8 * flap + 1.4, 4.2), tilt);

                let coral = [1.0, 0.48, 0.42, 0.98];
                let amber = [1.0, 0.76, 0.26, 0.96];
                let spot = [0.24, 0.12, 0.14, 0.82];
                let body_col = [0.22, 0.16, 0.18, 1.0];

                c.fill_ellipse_rot(upper_l.0, upper_l.1, wing_rx, wing_ry, tilt - 0.35, coral);
                c.fill_ellipse_rot(upper_r.0, upper_r.1, wing_rx, wing_ry, tilt + 0.35, coral);
                c.fill_ellipse_rot(
                    lower_l.0,
                    lower_l.1,
                    wing_rx * 0.76,
                    wing_ry * 0.74,
                    tilt + 0.25,
                    amber,
                );
                c.fill_ellipse_rot(
                    lower_r.0,
                    lower_r.1,
                    wing_rx * 0.76,
                    wing_ry * 0.74,
                    tilt - 0.25,
                    amber,
                );
                c.fill_circle(upper_l.0, upper_l.1, 1.9 * flap + 0.6, spot);
                c.fill_circle(upper_r.0, upper_r.1, 1.9 * flap + 0.6, spot);

                // Body + tiny antennae
                let b0 = rot_pt((0.0, -5.8), tilt);
                let b1 = rot_pt((0.0, 6.2), tilt);
                c.fill_capsule(b0.0, b0.1, b1.0, b1.1, 1.75, body_col);
                let a_l = rot_pt((-3.8, -11.0), tilt);
                let a_r = rot_pt((3.8, -11.0), tilt);
                c.fill_capsule(b0.0, b0.1, a_l.0, a_l.1, 0.65, body_col);
                c.fill_capsule(b0.0, b0.1, a_r.0, a_r.1, 0.65, body_col);
            }
        }
        NativeToyKind::Bubbles => {
            if frame.caught {
                draw_sparkle_burst(&mut c, [0.49, 0.83, 0.99, 1.0], [0.98, 0.66, 0.83, 0.95]);
            } else {
                let count = frame.count.clamp(1, 3);
                let bob = match phase {
                    0 => -1.2_f32,
                    1 => 0.0,
                    _ => 1.2,
                };
                let specs: [(f32, f32, f32, [f32; 4]); 3] = [
                    (-1.0, 1.0 + bob, 9.6, [0.49, 0.83, 0.99, 0.92]),
                    (9.5, -7.5 - bob * 0.7, 6.6, [0.98, 0.66, 0.83, 0.90]),
                    (-10.0, -6.5 + bob * 0.5, 5.4, [0.37, 0.92, 0.83, 0.88]),
                ];
                for &(bx, by, br, rim) in specs.iter().take(count as usize) {
                    c.fill_circle(bx, by, br, [rim[0], rim[1], rim[2], 0.24]);
                    c.stroke_circle(bx, by, br, 1.35, rim);
                    c.fill_circle(bx - br * 0.34, by - br * 0.34, (br * 0.24).max(1.2), [1.0, 1.0, 1.0, 0.85]);
                }
            }
        }
        NativeToyKind::PaperPlane => {
            if frame.caught {
                draw_sparkle_burst(&mut c, [0.38, 0.75, 1.0, 1.0], [1.0, 0.88, 0.38, 0.95]);
            } else {
                // Exact true flight direction: nose ALWAYS points along `(vx, vy)`!
                let angle = if frame.vx.hypot(frame.vy) > 1.0 {
                    (frame.vy as f32).atan2(frame.vx as f32)
                } else {
                    0.0
                };
                let flip_y = if angle.cos() < 0.0 { -1.0_f32 } else { 1.0_f32 };
                let p = |x: f32, y: f32| rot_pt((x, y * flip_y), angle);
                let nose = p(16.0, 0.0);
                let wing_top = p(-12.0, -9.8);
                let fold_mid = p(-5.5, 0.8);
                let keel = p(-3.5, 8.0);
                let wing_bot = p(1.8, 3.2);

                // Subtle contrail dots behind tail
                for (i, d) in [(-16.5_f32, 0.45_f32), (-21.0, 0.25)].iter().enumerate() {
                    let tp = p(d.0, 0.6);
                    c.fill_circle(tp.0, tp.1, 1.8 - (i as f32) * 0.4, [1.0, 1.0, 1.0, d.1]);
                }
                // Crisp outline shadow
                c.fill_triangle(nose, wing_top, keel, [0.18, 0.28, 0.44, 0.32]);
                // Upper bright wing
                c.fill_triangle(nose, wing_top, fold_mid, [0.98, 0.99, 1.0, 1.0]);
                // Shaded inner fold
                c.fill_triangle(nose, fold_mid, keel, [0.74, 0.82, 0.91, 1.0]);
                // Lower sunlit wing
                c.fill_triangle(nose, keel, wing_bot, [0.89, 0.94, 0.98, 1.0]);
                // Crisp leading-edge stroke for light wallpapers
                c.fill_capsule(nose.0, nose.1, wing_top.0, wing_top.1, 0.7, [0.35, 0.46, 0.60, 0.9]);
                c.fill_capsule(nose.0, nose.1, fold_mid.0, fold_mid.1, 0.6, [0.35, 0.46, 0.60, 0.75]);
            }
        }
        NativeToyKind::Frisbee => {
            if frame.caught {
                draw_sparkle_burst(&mut c, [0.98, 0.56, 0.16, 1.0], [0.99, 0.88, 0.28, 0.95]);
            } else {
                let tilt = (frame.vy as f32 / frame.vx.abs().max(40.0) as f32)
                    .atan()
                    .clamp(-0.4, 0.4)
                    * if frame.vx < 0.0 { -1.0 } else { 1.0 };
                c.fill_ellipse_rot(0.0, 1.2, 14.2, 5.8, tilt, [0.76, 0.26, 0.05, 0.95]);
                c.fill_ellipse_rot(0.0, 0.0, 13.4, 5.0, tilt, [0.98, 0.48, 0.14, 1.0]);
                c.fill_ellipse_rot(0.0, -0.4, 8.4, 2.8, tilt, [0.99, 0.86, 0.26, 0.98]);
                let g0 = rot_pt((-7.5, -1.6), tilt);
                let g1 = rot_pt((4.5, -2.2), tilt);
                c.fill_capsule(g0.0, g0.1, g1.0, g1.1, 0.85, [1.0, 1.0, 1.0, 0.82]);
            }
        }
        NativeToyKind::Ufo => {
            if frame.caught {
                // Glowing teal tractor beam cone underneath
                c.fill_triangle((-6.0, 2.0), (6.0, 2.0), (15.0, 22.0), [0.18, 0.84, 0.75, 0.34]);
                c.fill_triangle((-6.0, 2.0), (-15.0, 22.0), (15.0, 22.0), [0.18, 0.84, 0.75, 0.28]);
            }
            // Retro pixel glass dome
            c.fill_rect(-5.5, -11.5, 11.0, 3.5, [0.40, 0.91, 0.98, 0.95]);
            c.fill_rect(-8.0, -8.0, 16.0, 3.5, [0.13, 0.82, 0.93, 0.98]);
            c.fill_rect(-5.0, -10.5, 3.5, 2.2, [0.93, 1.0, 1.0, 0.95]);
            // Metallic saucer hull
            c.fill_rect(-12.5, -4.5, 25.0, 3.8, [0.58, 0.64, 0.72, 1.0]);
            c.fill_rect(-15.0, -0.8, 30.0, 4.0, [0.39, 0.45, 0.55, 1.0]);
            c.fill_rect(-9.0, 3.2, 18.0, 2.5, [0.28, 0.33, 0.41, 1.0]);
            // Rim lights shifted by phase
            let c0 = if phase == 0 { [0.99, 0.88, 0.28, 1.0] } else { [0.22, 0.74, 0.97, 1.0] };
            let c1 = if phase == 1 { [0.96, 0.45, 0.71, 1.0] } else { [0.99, 0.88, 0.28, 1.0] };
            let c2 = if phase == 2 { [0.20, 0.83, 0.60, 1.0] } else { [0.96, 0.45, 0.71, 1.0] };
            c.fill_rect(-10.5, -0.2, 3.6, 2.4, c0);
            c.fill_rect(-1.8, -0.2, 3.6, 2.4, c1);
            c.fill_rect(6.9, -0.2, 3.6, 2.4, c2);
        }
    }

    c.export_bytes(bgra, frame.opacity as f32)
}

// ============================================================================
// macOS Implementation (Zero-WebView Borderless Transparent NSWindow + CGImage)
// ============================================================================

#[cfg(target_os = "macos")]
mod macos_impl {
    use std::cell::RefCell;
    use std::ffi::c_void;

    use objc2::rc::Retained;
    use objc2::runtime::AnyObject;
    use objc2::{class, define_class, msg_send, MainThreadOnly};
    use objc2_app_kit::{
        NSBackingStoreType, NSEvent, NSScreen, NSStatusWindowLevel, NSView, NSWindow,
        NSWindowCollectionBehavior, NSWindowStyleMask,
    };
    use objc2_core_graphics::{CGDisplayBounds, CGMainDisplayID};
    use objc2_foundation::{MainThreadMarker, NSPoint, NSRect, NSSize};

    use super::{
        dispatch_native_toy_click, render_toy_pixels, NativeToyFrame, NATIVE_TOY_WINDOW_LOGICAL_SIZE,
    };
    use crate::platform::macos::top_left_to_appkit_rect;

    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGColorSpaceCreateDeviceRGB() -> *mut c_void;
        fn CGColorSpaceRelease(space: *mut c_void);
        fn CGDataProviderCreateWithData(
            info: *mut c_void,
            data: *const c_void,
            size: usize,
            release_data: Option<extern "C" fn(*mut c_void, *const c_void, usize)>,
        ) -> *mut c_void;
        fn CGDataProviderRelease(provider: *mut c_void);
        fn CGImageCreate(
            width: usize,
            height: usize,
            bits_per_component: usize,
            bits_per_pixel: usize,
            bytes_per_row: usize,
            space: *mut c_void,
            bitmap_info: u32,
            provider: *mut c_void,
            decode: *const f64,
            should_interpolate: bool,
            intent: i32,
        ) -> *mut c_void;
        fn CGImageRelease(image: *mut c_void);
    }

    extern "C" fn release_boxed_pixels(info: *mut c_void, _data: *const c_void, _size: usize) {
        if !info.is_null() {
            // SAFETY: `info` was produced by `Box::into_raw(Box::new(pixels))`.
            unsafe {
                let _ = Box::from_raw(info as *mut Vec<u8>);
            }
        }
    }

    define_class!(
        #[unsafe(super(NSView))]
        #[thread_kind = MainThreadOnly]
        struct ZMemoNativeToyView;

        impl ZMemoNativeToyView {
            #[unsafe(method(mouseDown:))]
            fn mouse_down(&self, _event: Option<&NSEvent>) {
                dispatch_native_toy_click();
            }

            #[unsafe(method(acceptsFirstMouse:))]
            fn accepts_first_mouse(&self, _event: Option<&NSEvent>) -> bool {
                true
            }
        }
    );

    impl ZMemoNativeToyView {
        fn new(mtm: MainThreadMarker, frame: NSRect) -> Retained<Self> {
            let this = mtm.alloc::<Self>().set_ivars(());
            // SAFETY: Standard designated initializer `initWithFrame:` on `NSView`.
            unsafe { msg_send![super(this), initWithFrame: frame] }
        }
    }

    struct MacToyHolder {
        window: Retained<NSWindow>,
        view: Retained<ZMemoNativeToyView>,
        visible: bool,
        last_clickable: bool,
    }

    thread_local! {
        static HOLDER: RefCell<Option<MacToyHolder>> = const { RefCell::new(None) };
    }

    fn primary_height(mtm: MainThreadMarker) -> f64 {
        let screens = NSScreen::screens(mtm);
        if let Some(primary) = screens.firstObject() {
            let h = primary.frame().size.height;
            if h > 0.0 {
                return h;
            }
        }
        let b = CGDisplayBounds(CGMainDisplayID());
        if b.size.height > 0.0 {
            b.size.height
        } else {
            1080.0
        }
    }

    fn create_holder(mtm: MainThreadMarker) -> MacToyHolder {
        let init_rect = NSRect::new(
            NSPoint::new(0.0, 0.0),
            NSSize::new(NATIVE_TOY_WINDOW_LOGICAL_SIZE, NATIVE_TOY_WINDOW_LOGICAL_SIZE),
        );
        // SAFETY: Executed on AppKit main thread (`MainThreadMarker`).
        let window = unsafe {
            NSWindow::initWithContentRect_styleMask_backing_defer(
                mtm.alloc(),
                init_rect,
                NSWindowStyleMask::Borderless,
                NSBackingStoreType::Buffered,
                false,
            )
        };
        let view = ZMemoNativeToyView::new(mtm, init_rect);
        unsafe {
            let clear_color: *mut AnyObject = msg_send![class!(NSColor), clearColor];
            let _: () = msg_send![&*window, setBackgroundColor: clear_color];
            window.setOpaque(false);
            window.setHasShadow(false);
            window.setIgnoresMouseEvents(true);
            window.setHidesOnDeactivate(false);
            window.setLevel(NSStatusWindowLevel + 1);
            window.setCollectionBehavior(
                NSWindowCollectionBehavior::CanJoinAllSpaces
                    | NSWindowCollectionBehavior::FullScreenAuxiliary
                    | NSWindowCollectionBehavior::Stationary
                    | NSWindowCollectionBehavior::IgnoresCycle,
            );
            let _: () = msg_send![&*view, setWantsLayer: true];
            let _: () = msg_send![&*window, setContentView: &*view];
        }
        MacToyHolder {
            window,
            view,
            visible: false,
            last_clickable: false,
        }
    }

    pub fn apply_on_main(frame: Option<NativeToyFrame>) {
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        HOLDER.with(|cell| {
            let mut slot = cell.borrow_mut();
            let Some(frame) = frame else {
                if let Some(holder) = slot.as_mut() {
                    if holder.visible {
                        holder.window.orderOut(None);
                        holder.visible = false;
                    }
                }
                return;
            };

            let holder = slot.get_or_insert_with(|| create_holder(mtm));
            let size = NATIVE_TOY_WINDOW_LOGICAL_SIZE;
            let top_left_x = frame.world_x - size * 0.5;
            let top_left_y = frame.world_y - size * 0.5;
            let primary_h = primary_height(mtm);
            let ns_rect = top_left_to_appkit_rect(top_left_x, top_left_y, size, size, primary_h);

            // Position window BEFORE querying backingScaleFactor & updating layer contents so
            // moving from a 2x Retina display to a 1x external monitor never resets contentsScale.
            // SAFETY: Valid AppKit main-thread window call (`MainThreadMarker` checked above).
            let raw_backing_scale: f64 = unsafe {
                holder.window.setFrameOrigin(ns_rect.origin);
                msg_send![&*holder.window, backingScaleFactor]
            };
            let backing_scale = if raw_backing_scale.is_finite() && raw_backing_scale > 0.0 {
                raw_backing_scale.clamp(1.0, 3.0)
            } else {
                2.0
            };
            let px_size = (size * backing_scale).round().max(16.0) as usize;
            let pixels = render_toy_pixels(&frame, px_size, false);
            let boxed = Box::new(pixels);
            let data_ptr = boxed.as_ptr() as *const c_void;
            let data_len = boxed.len();
            let info_ptr = Box::into_raw(boxed) as *mut c_void;

            // SAFETY: Valid AppKit main-thread window/layer calls and owned pixel buffer handed to CGDataProvider.
            unsafe {
                let space = CGColorSpaceCreateDeviceRGB();
                let provider =
                    CGDataProviderCreateWithData(info_ptr, data_ptr, data_len, Some(release_boxed_pixels));
                if !space.is_null() && !provider.is_null() {
                    // kCGBitmapByteOrderDefault (0) | kCGImageAlphaPremultipliedLast (1)
                    let cg_img = CGImageCreate(
                        px_size,
                        px_size,
                        8,
                        32,
                        px_size * 4,
                        space,
                        1,
                        provider,
                        std::ptr::null(),
                        true,
                        0,
                    );
                    if !cg_img.is_null() {
                        let layer: *mut AnyObject = msg_send![&*holder.view, layer];
                        if !layer.is_null() {
                            let _: () = msg_send![layer, setContentsScale: backing_scale];
                            let _: () = msg_send![layer, setContents: cg_img as *mut AnyObject];
                        }
                        CGImageRelease(cg_img);
                    }
                } else {
                    if provider.is_null() {
                        release_boxed_pixels(info_ptr, data_ptr, data_len);
                    }
                }
                if !provider.is_null() {
                    CGDataProviderRelease(provider);
                }
                if !space.is_null() {
                    CGColorSpaceRelease(space);
                }

                if holder.last_clickable != frame.clickable {
                    holder.window.setIgnoresMouseEvents(!frame.clickable);
                    holder.last_clickable = frame.clickable;
                }
                if !holder.visible {
                    holder.window.orderFrontRegardless();
                    holder.visible = true;
                }
            }
        });
    }
}

// ============================================================================
// Windows Implementation (Zero-WebView WS_EX_LAYERED HWND + UpdateLayeredWindow)
// ============================================================================

#[cfg(target_os = "windows")]
mod windows_impl {
    use std::cell::RefCell;
    use std::ffi::c_void;
    use std::mem::size_of;
    use std::sync::atomic::{AtomicBool, Ordering};

    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::{
        CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject, AC_SRC_ALPHA,
        AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS, RGBQUAD,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, GetWindowLongPtrW, RegisterClassExW, SetWindowLongPtrW,
        SetWindowPos, ShowWindow, UpdateLayeredWindow, GWL_EXSTYLE, HTCLIENT, HTTRANSPARENT,
        HWND_TOPMOST, MA_NOACTIVATE, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
        SW_HIDE, SW_SHOWNOACTIVATE, ULW_ALPHA, WM_LBUTTONDOWN, WM_MOUSEACTIVATE, WM_NCHITTEST,
        WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
        WS_EX_TRANSPARENT, WS_POPUP,
    };

    use super::{
        dispatch_native_toy_click, render_toy_pixels, NativeToyFrame, NATIVE_TOY_WINDOW_LOGICAL_SIZE,
    };

    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleHandleW(lpModuleName: *const u16) -> *mut c_void;
    }

    static CLICKABLE_STATE: AtomicBool = AtomicBool::new(false);

    struct WinToyHolder {
        hwnd: HWND,
        visible: bool,
        last_clickable: bool,
    }

    thread_local! {
        static HOLDER: RefCell<Option<WinToyHolder>> = const { RefCell::new(None) };
    }

    fn class_name_wide() -> Vec<u16> {
        "ZMemoNativeToyWnd\0".encode_utf16().collect()
    }

    unsafe extern "system" fn toy_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match msg {
            WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
            WM_NCHITTEST => {
                if CLICKABLE_STATE.load(Ordering::Acquire) {
                    HTCLIENT as LRESULT
                } else {
                    HTTRANSPARENT as LRESULT
                }
            }
            WM_LBUTTONDOWN => {
                if CLICKABLE_STATE.load(Ordering::Acquire) {
                    dispatch_native_toy_click();
                }
                0
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }

    fn create_holder() -> Option<WinToyHolder> {
        let cls = class_name_wide();
        // SAFETY: Called on main UI thread; registers a private popup layered window class.
        unsafe {
            let hinst = GetModuleHandleW(std::ptr::null());
            let wc = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                style: 0,
                lpfnWndProc: Some(toy_wnd_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: hinst,
                hIcon: std::ptr::null_mut(),
                hCursor: std::ptr::null_mut(),
                hbrBackground: std::ptr::null_mut(),
                lpszMenuName: std::ptr::null(),
                lpszClassName: cls.as_ptr(),
                hIconSm: std::ptr::null_mut(),
            };
            let _ = RegisterClassExW(&wc);

            let ex_style = WS_EX_LAYERED
                | WS_EX_TOPMOST
                | WS_EX_TOOLWINDOW
                | WS_EX_NOACTIVATE
                | WS_EX_TRANSPARENT;
            let hwnd = CreateWindowExW(
                ex_style,
                cls.as_ptr(),
                cls.as_ptr(),
                WS_POPUP,
                0,
                0,
                56,
                56,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                hinst,
                std::ptr::null(),
            );
            if hwnd.is_null() {
                return None;
            }
            Some(WinToyHolder {
                hwnd,
                visible: false,
                last_clickable: false,
            })
        }
    }

    pub fn apply_on_main(frame: Option<NativeToyFrame>) {
        HOLDER.with(|cell| {
            let mut slot = cell.borrow_mut();
            let Some(frame) = frame else {
                CLICKABLE_STATE.store(false, Ordering::Release);
                if let Some(holder) = slot.as_mut() {
                    if holder.visible {
                        unsafe {
                            ShowWindow(holder.hwnd, SW_HIDE);
                        }
                        holder.visible = false;
                    }
                }
                return;
            };

            if slot.is_none() {
                *slot = create_holder();
            }
            let Some(holder) = slot.as_mut() else {
                return;
            };

            let scale = frame.scale.clamp(0.5, 4.0);
            let px_size = (NATIVE_TOY_WINDOW_LOGICAL_SIZE * scale)
                .round()
                .clamp(32.0, 224.0) as usize;
            let pixels = render_toy_pixels(&frame, px_size, true);

            CLICKABLE_STATE.store(frame.clickable, Ordering::Release);

            // SAFETY: Valid main-thread HWND and GDI objects created & destroyed in this scope.
            unsafe {
                let clickable_changed = holder.last_clickable != frame.clickable;
                if clickable_changed {
                    let cur = GetWindowLongPtrW(holder.hwnd, GWL_EXSTYLE);
                    let next = if frame.clickable {
                        cur & !(WS_EX_TRANSPARENT as isize)
                    } else {
                        cur | (WS_EX_TRANSPARENT as isize)
                    };
                    SetWindowLongPtrW(holder.hwnd, GWL_EXSTYLE, next);
                    holder.last_clickable = frame.clickable;
                }

                let mem_dc = CreateCompatibleDC(std::ptr::null_mut());
                if mem_dc.is_null() {
                    return;
                }

                let bmi = BITMAPINFO {
                    bmiHeader: BITMAPINFOHEADER {
                        biSize: size_of::<BITMAPINFOHEADER>() as u32,
                        biWidth: px_size as i32,
                        biHeight: -(px_size as i32), // top-down DIB
                        biPlanes: 1,
                        biBitCount: 32,
                        biCompression: BI_RGB,
                        biSizeImage: 0,
                        biXPelsPerMeter: 0,
                        biYPelsPerMeter: 0,
                        biClrUsed: 0,
                        biClrImportant: 0,
                    },
                    bmiColors: [RGBQUAD {
                        rgbBlue: 0,
                        rgbGreen: 0,
                        rgbRed: 0,
                        rgbReserved: 0,
                    }; 1],
                };

                let mut bits_ptr: *mut c_void = std::ptr::null_mut();
                let hbmp = CreateDIBSection(
                    mem_dc,
                    &bmi,
                    DIB_RGB_COLORS,
                    &mut bits_ptr,
                    std::ptr::null_mut(),
                    0,
                );
                if !hbmp.is_null() && !bits_ptr.is_null() {
                    std::ptr::copy_nonoverlapping(
                        pixels.as_ptr(),
                        bits_ptr as *mut u8,
                        pixels.len(),
                    );
                    let old_bmp = SelectObject(mem_dc, hbmp);
                    let pt_dst = POINT {
                        x: (frame.world_x - (px_size as f64) * 0.5).round() as i32,
                        y: (frame.world_y - (px_size as f64) * 0.5).round() as i32,
                    };
                    let pt_src = POINT { x: 0, y: 0 };
                    let sz = SIZE {
                        cx: px_size as i32,
                        cy: px_size as i32,
                    };
                    let blend = BLENDFUNCTION {
                        BlendOp: AC_SRC_OVER as u8,
                        BlendFlags: 0,
                        SourceConstantAlpha: 255,
                        AlphaFormat: AC_SRC_ALPHA as u8,
                    };
                    let _ = UpdateLayeredWindow(
                        holder.hwnd,
                        std::ptr::null_mut(),
                        &pt_dst,
                        &sz,
                        mem_dc,
                        &pt_src,
                        0,
                        &blend,
                        ULW_ALPHA,
                    );
                    SelectObject(mem_dc, old_bmp);
                }
                if !hbmp.is_null() {
                    DeleteObject(hbmp);
                }
                DeleteDC(mem_dc);

                if !holder.visible {
                    ShowWindow(holder.hwnd, SW_SHOWNOACTIVATE);
                    SetWindowPos(
                        holder.hwnd,
                        HWND_TOPMOST,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE
                            | SWP_NOSIZE
                            | SWP_NOACTIVATE
                            | if clickable_changed {
                                SWP_FRAMECHANGED
                            } else {
                                0
                            },
                    );
                    holder.visible = true;
                } else if clickable_changed {
                    SetWindowPos(
                        holder.hwnd,
                        HWND_TOPMOST,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                    );
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_toy_rasterizer_renders_visible_nonempty_premultiplied_sprites_for_all_kinds() {
        let kinds = [
            NativeToyKind::Ball,
            NativeToyKind::Laser,
            NativeToyKind::Butterfly,
            NativeToyKind::Bubbles,
            NativeToyKind::PaperPlane,
            NativeToyKind::Frisbee,
            NativeToyKind::Ufo,
        ];
        for kind in kinds {
            for caught in [false, true] {
                let frame = NativeToyFrame {
                    kind,
                    world_x: 500.0,
                    world_y: 400.0,
                    scale: 2.0,
                    vx: 180.0,
                    vy: 20.0,
                    rot_rad: 1.2,
                    phase: 1,
                    count: 3,
                    caught,
                    clickable: matches!(kind, NativeToyKind::Butterfly | NativeToyKind::Bubbles),
                    opacity: 1.0,
                };
                let bytes = render_toy_pixels(&frame, 64, false);
                assert_eq!(bytes.len(), 64 * 64 * 4);
                let opaque_pixels = bytes.chunks_exact(4).filter(|px| px[3] > 20).count();
                assert!(
                    opaque_pixels >= 20,
                    "expected visible pixels for {kind:?} (caught={caught}), got {opaque_pixels}"
                );
                // Verify premultiplied invariant: r,g,b <= a
                for px in bytes.chunks_exact(4) {
                    assert!(px[0] <= px[3] && px[1] <= px[3] && px[2] <= px[3]);
                }
            }
        }
    }
}
