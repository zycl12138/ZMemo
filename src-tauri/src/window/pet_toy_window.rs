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
/// 64pt gives the photorealistic Monarch butterfly wingspan, soap bubbles, and paper plane
/// generous natural breathing room with zero edge clipping.
pub const NATIVE_TOY_WINDOW_LOGICAL_SIZE: f64 = 64.0;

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
    /// Continuous animation clock in seconds (60fps smooth wing flapping, bubble iridescence,
    /// laser speckle, and UFO rim glow while active).
    pub anim_t: f32,
    /// Height above the pet's desktop floor line in logical px (used to soften/shrink the yarn
    /// ball's ground contact shadow dynamically as it bounces).
    pub height_above_floor: f32,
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
// Embedded Photorealistic Toy Sprites (Lazy-Decoded Once via Tauri `image-png`)
// ============================================================================

struct SpriteTex {
    w: usize,
    h: usize,
    /// Premultiplied linear-ready float RGBA `[r*a, g*a, b*a, a]` so bilinear sampling along
    /// transparent edges NEVER bleeds dark grey halos.
    data: Vec<[f32; 4]>,
}

impl SpriteTex {
    fn from_png_bytes(bytes: &'static [u8]) -> Option<Self> {
        let img = tauri::image::Image::from_bytes(bytes).ok()?;
        let w = img.width() as usize;
        let h = img.height() as usize;
        let raw = img.rgba();
        if w == 0 || h == 0 || raw.len() != w * h * 4 {
            return None;
        }
        let mut data = Vec::with_capacity(w * h);
        for px in raw.chunks_exact(4) {
            let a = (px[3] as f32) / 255.0;
            let r = (px[0] as f32) / 255.0 * a;
            let g = (px[1] as f32) / 255.0 * a;
            let b = (px[2] as f32) / 255.0 * a;
            data.push([r, g, b, a]);
        }
        Some(Self { w, h, data })
    }

    #[inline]
    fn sample_bilinear(&self, u: f32, v: f32) -> [f32; 4] {
        if !(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&v) {
            return [0.0; 4];
        }
        let fx = (u * (self.w as f32) - 0.5).clamp(0.0, (self.w - 1) as f32);
        let fy = (v * (self.h as f32) - 0.5).clamp(0.0, (self.h - 1) as f32);
        let x0 = fx.floor() as usize;
        let y0 = fy.floor() as usize;
        let x1 = (x0 + 1).min(self.w - 1);
        let y1 = (y0 + 1).min(self.h - 1);
        let tx = fx - (x0 as f32);
        let ty = fy - (y0 as f32);
        let c00 = self.data[y0 * self.w + x0];
        let c10 = self.data[y0 * self.w + x1];
        let c01 = self.data[y1 * self.w + x0];
        let c11 = self.data[y1 * self.w + x1];
        let w00 = (1.0 - tx) * (1.0 - ty);
        let w10 = tx * (1.0 - ty);
        let w01 = (1.0 - tx) * ty;
        let w11 = tx * ty;
        [
            c00[0] * w00 + c10[0] * w10 + c01[0] * w01 + c11[0] * w11,
            c00[1] * w00 + c10[1] * w10 + c01[1] * w01 + c11[1] * w11,
            c00[2] * w00 + c10[2] * w10 + c01[2] * w01 + c11[2] * w11,
            c00[3] * w00 + c10[3] * w10 + c01[3] * w01 + c11[3] * w11,
        ]
    }
}

fn sprite_butterfly() -> Option<&'static SpriteTex> {
    static TEX: OnceLock<Option<SpriteTex>> = OnceLock::new();
    TEX.get_or_init(|| {
        SpriteTex::from_png_bytes(include_bytes!("../../assets/toys/butterfly.png"))
    })
    .as_ref()
}

fn sprite_yarn_ball() -> Option<&'static SpriteTex> {
    static TEX: OnceLock<Option<SpriteTex>> = OnceLock::new();
    TEX.get_or_init(|| {
        SpriteTex::from_png_bytes(include_bytes!("../../assets/toys/yarn_ball.png"))
    })
    .as_ref()
}

fn sprite_paper_plane() -> Option<&'static SpriteTex> {
    static TEX: OnceLock<Option<SpriteTex>> = OnceLock::new();
    TEX.get_or_init(|| {
        SpriteTex::from_png_bytes(include_bytes!("../../assets/toys/paper_plane.png"))
    })
    .as_ref()
}

fn sprite_frisbee() -> Option<&'static SpriteTex> {
    static TEX: OnceLock<Option<SpriteTex>> = OnceLock::new();
    TEX.get_or_init(|| SpriteTex::from_png_bytes(include_bytes!("../../assets/toys/frisbee.png")))
        .as_ref()
}

fn sprite_ufo() -> Option<&'static SpriteTex> {
    static TEX: OnceLock<Option<SpriteTex>> = OnceLock::new();
    TEX.get_or_init(|| SpriteTex::from_png_bytes(include_bytes!("../../assets/toys/ufo.png")))
        .as_ref()
}

// ============================================================================
// Pure-Rust Anti-Aliased Software Sprite & Optical Shader Rasterizer
// ============================================================================

struct SoftCanvas {
    size: usize,
    /// Premultiplied RGBA float channels (`0.0..=1.0`) for crisp compositing.
    buf: Vec<[f32; 4]>,
    /// Logical coordinate scale: maps `[-32..+32]` into `[0..size]`.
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
        (1.15 / self.px_per_unit).max(0.42)
    }

    /// Porter-Duff source-over blend for straight RGB + alpha.
    #[inline]
    fn blend_pixel(&mut self, idx: usize, r: f32, g: f32, b: f32, a: f32) {
        if a <= 0.001 {
            return;
        }
        let sa = a.clamp(0.0, 1.0);
        let dst = self.buf[idx];
        let inv = 1.0 - sa;
        self.buf[idx] = [
            (r * sa + dst[0] * inv).clamp(0.0, 1.0),
            (g * sa + dst[1] * inv).clamp(0.0, 1.0),
            (b * sa + dst[2] * inv).clamp(0.0, 1.0),
            (sa + dst[3] * inv).clamp(0.0, 1.0),
        ];
    }

    /// Porter-Duff source-over blend for already-premultiplied `[pr, pg, pb, a]`.
    #[inline]
    fn blend_premul(&mut self, idx: usize, src: [f32; 4]) {
        let sa = src[3].clamp(0.0, 1.0);
        if sa <= 0.001 {
            return;
        }
        let dst = self.buf[idx];
        let inv = 1.0 - sa;
        self.buf[idx] = [
            (src[0].clamp(0.0, sa) + dst[0] * inv).clamp(0.0, 1.0),
            (src[1].clamp(0.0, sa) + dst[1] * inv).clamp(0.0, 1.0),
            (src[2].clamp(0.0, sa) + dst[2] * inv).clamp(0.0, 1.0),
            (sa + dst[3] * inv).clamp(0.0, 1.0),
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

    fn fill_ellipse_shadow(&mut self, cx: f32, cy: f32, rx: f32, ry: f32, color: [f32; 4]) {
        let sz = self.size;
        let inv_rx = 1.0 / rx.max(0.1);
        let inv_ry = 1.0 / ry.max(0.1);
        for py in 0..sz {
            for px in 0..sz {
                let (lx, ly) = self.to_logical(px, py);
                let r = ((lx - cx) * inv_rx).hypot((ly - cy) * inv_ry);
                if r < 1.0 {
                    let falloff = (1.0 - r * r).powf(1.6);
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

    fn export_bytes(&self, bgra: bool, opacity: f32) -> Vec<u8> {
        let op = opacity.clamp(0.05, 1.0);
        let mut out = Vec::with_capacity(self.buf.len() * 4);
        for px in &self.buf {
            let a = (px[3] * op * 255.0).round().clamp(0.0, 255.0) as u8;
            let r = (px[0] * op * 255.0).round().clamp(0.0, a as f32) as u8;
            let g = (px[1] * op * 255.0).round().clamp(0.0, a as f32) as u8;
            let b = (px[2] * op * 255.0).round().clamp(0.0, a as f32) as u8;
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

/// Delicate sunlit stardust burst for caught butterfly/throw celebration.
fn draw_sparkle_burst(c: &mut SoftCanvas, t: f32, primary: [f32; 4], secondary: [f32; 4]) {
    let pulse = 0.88 + 0.16 * (t * 10.0).sin();
    c.fill_radial_glow(0.0, 0.0, 19.0 * pulse, [primary[0], primary[1], primary[2], 0.34]);
    c.stroke_circle(
        0.0,
        0.0,
        13.5 * pulse,
        1.1,
        [primary[0], primary[1], primary[2], 0.65],
    );
    for i in 0..8 {
        let ang = (i as f32) * std::f32::consts::TAU / 8.0 + t * 0.6;
        let inner = 6.5 * pulse;
        let outer = if i % 2 == 0 { 18.5 } else { 13.8 } * pulse;
        let p0 = (ang.cos() * inner, ang.sin() * inner);
        let p1 = (ang.cos() * outer, ang.sin() * outer);
        c.fill_capsule(p0.0, p0.1, p1.0, p1.1, 0.85, primary);
        let dot_ang = ang + std::f32::consts::FRAC_PI_8;
        c.fill_circle(
            dot_ang.cos() * 17.0 * pulse,
            dot_ang.sin() * 17.0 * pulse,
            1.45,
            secondary,
        );
    }
}

/// Delicate watery droplet pop ring when the user clicks a soap bubble.
fn draw_water_pop(c: &mut SoftCanvas, t: f32) {
    let spread = 1.0 + 0.22 * (t * 7.5).sin().abs();
    c.stroke_circle(0.0, 0.0, 14.5 * spread, 1.1, [0.36, 0.72, 0.94, 0.68]);
    for i in 0..10 {
        let ang = (i as f32) * std::f32::consts::TAU / 10.0 + 0.2;
        let dist = (13.0 + ((i * 5) % 4) as f32 * 2.2) * spread;
        let r = if i % 3 == 0 { 1.9 } else { 1.25 };
        let dx = ang.cos() * dist;
        let dy = ang.sin() * dist;
        c.fill_circle(dx, dy, r, [0.34, 0.74, 0.96, 0.88]);
        c.fill_circle(dx - r * 0.28, dy - r * 0.28, r * 0.45, [1.0, 1.0, 1.0, 0.94]);
    }
}

/// Render a photorealistic Monarch butterfly with continuous 60fps 3D hinged wing-flapping,
/// flexible wingtip lag, perspective foreshortening, aerodynamic lift bob, and natural sunlit
/// scale sheen.
fn render_realistic_butterfly(c: &mut SoftCanvas, tex: &SpriteTex, frame: &NativeToyFrame) {
    let t = frame.anim_t;
    let tau = std::f32::consts::TAU;

    // Natural Monarch wingbeat (~4.8 Hz) with organic glide-envelope modulation & brisk downstroke
    let omega = t * 4.8 * tau;
    let glide_env = 0.78 + 0.22 * (t * 1.25).sin();
    let stroke = omega.sin() + 0.22 * (2.0 * omega - 0.72).sin();
    // Sweep smoothly from -24° (full downstroke below horizontal) to +74° (steep upward clap)
    let theta = (0.34 + 0.82 * glide_env * stroke).clamp(-0.42, 1.29);
    let flap_vel = omega.cos();

    // Aerodynamic lift bob: body rises gently on every power downstroke
    let bob_y = -2.1 * (-theta.sin()).clamp(-1.0, 1.0);

    // 3/4 natural flight heading: head leads gracefully toward velocity (never pinned flat at 12:00)
    let facing = if frame.vx < -1.0 { -1.0_f32 } else { 1.0_f32 };
    let vy_pitch = (frame.vy as f32 / 240.0).clamp(-0.28, 0.28);
    let flight_angle = facing * 0.64 + facing * vy_pitch;
    let cos_f = (-flight_angle).cos();
    let sin_f = (-flight_angle).sin();

    // Sprite physical wingspan in logical units (within 64pt window, leaving safe margin for bob/tilt)
    let span: f32 = 49.0;
    let half_span = span * 0.5;
    let hinge_x: f32 = 2.55; // half-width of solid thorax/abdomen along symmetry axis
    let max_wing = (half_span - hinge_x).max(1.0);
    let cos_base = theta.cos().max(0.24);

    let sz = c.size;
    for py in 0..sz {
        for px in 0..sz {
            let (lx, ly) = c.to_logical(px, py);
            let dy_b = ly - bob_y;
            // Inverse-rotate into butterfly dorsal space (head at -Y, wings along ±X)
            let bx = lx * cos_f - dy_b * sin_f;
            let by = lx * sin_f + dy_b * cos_f;

            // Subtle 3/4 pitch foreshortening along body axis
            let by_pitched = by / 0.94;
            if by_pitched.abs() > half_span + 3.0 {
                continue;
            }

            let (src_x, src_y, light_mul) = if bx.abs() <= hinge_x {
                // Solid body / head / antennae: zero wing-fold distortion
                (bx, by_pitched, 1.0_f32)
            } else {
                let side = bx.signum();
                let dx_out = bx.abs() - hinge_x;
                // Estimate normalized wing span fraction for flexible wingtip lag & 3D perspective
                let f = (dx_out / (max_wing * cos_base)).clamp(0.0, 1.15);
                if f > 1.08 {
                    continue;
                }
                let f_clamped = f.min(1.0);
                let local_theta = (theta - 0.24 * f_clamped * flap_vel).clamp(-0.48, 1.34);
                let cos_t = local_theta.cos().max(0.20);
                let sin_t = local_theta.sin();
                // 3D perspective: wings folding up toward viewer loom gently larger & sweep slightly aft
                let persp = 1.0 + 0.13 * f_clamped * sin_t;
                let u_wing = dx_out / (cos_t * persp);
                if u_wing > max_wing + 1.5 {
                    continue;
                }
                let sy = (by_pitched / persp) + 1.9 * f_clamped * sin_t;
                // Dynamic sunlit wing-scale shimmer as angle to overhead light changes
                let side_bias = if side < 0.0 { 1.0 } else { 0.84 };
                let sheen = 1.0 + 0.12 * sin_t * (0.35 + 0.65 * f_clamped) * side_bias;
                (side * (hinge_x + u_wing), sy, sheen)
            };

            let u = src_x / span + 0.5;
            let v = src_y / span + 0.5;
            let mut sample = tex.sample_bilinear(u, v);
            if sample[3] <= 0.002 {
                continue;
            }
            if (light_mul - 1.0).abs() > 0.002 {
                let a = sample[3];
                sample[0] = (sample[0] * light_mul).clamp(0.0, a);
                sample[1] = (sample[1] * light_mul).clamp(0.0, a);
                sample[2] = (sample[2] * light_mul).clamp(0.0, a);
            }
            c.blend_premul(py * sz + px, sample);
        }
    }
}

/// Render a photorealistic knit yarn ball rotating smoothly by `rot_rad` under fixed top-left
/// 3D studio lighting, with a soft dynamic contact shadow when rolling near the floor.
fn render_realistic_yarn_ball(c: &mut SoftCanvas, tex: &SpriteTex, frame: &NativeToyFrame) {
    let radius: f32 = 12.6;
    let span = radius * 2.0;
    // Soft ground contact shadow fades & widens subtly as the ball bounces upward
    let h_norm = (frame.height_above_floor / 42.0).clamp(0.0, 1.0);
    let shadow_alpha = 0.26 * (1.0 - h_norm * 0.72);
    if shadow_alpha > 0.02 {
        let shadow_rx = radius * (0.90 + h_norm * 0.20);
        let shadow_ry = 3.0 * (1.0 - h_norm * 0.25);
        c.fill_ellipse_shadow(
            0.0,
            radius - 0.6 + h_norm * 3.5,
            shadow_rx,
            shadow_ry,
            [0.08, 0.06, 0.05, shadow_alpha],
        );
    }

    let cos_r = (-frame.rot_rad as f32).cos();
    let sin_r = (-frame.rot_rad as f32).sin();
    let sz = c.size;
    for py in 0..sz {
        for px in 0..sz {
            let (lx, ly) = c.to_logical(px, py);
            if lx.abs() > radius + 1.5 || ly.abs() > radius + 1.5 {
                continue;
            }
            let rx = lx * cos_r - ly * sin_r;
            let ry = lx * sin_r + ly * cos_r;
            let u = rx / span + 0.5;
            let v = ry / span + 0.5;
            let mut sample = tex.sample_bilinear(u, v);
            let a = sample[3];
            if a <= 0.002 {
                continue;
            }
            // World-space fixed 3D spherical light (top-left studio key light, bottom-right bounce)
            let nx = (lx / radius).clamp(-1.0, 1.0);
            let ny = (ly / radius).clamp(-1.0, 1.0);
            let r2 = nx * nx + ny * ny;
            let nz = (1.0 - r2.min(1.0)).sqrt();
            let ndotl = (nx * -0.45 + ny * -0.55 + nz * 0.70).clamp(-0.4, 1.0);
            let shade = 0.84 + 0.22 * ndotl;
            sample[0] = (sample[0] * shade).clamp(0.0, a);
            sample[1] = (sample[1] * shade).clamp(0.0, a);
            sample[2] = (sample[2] * shade).clamp(0.0, a);
            c.blend_premul(py * sz + px, sample);
        }
    }
}

/// Render a single optical thin-film iridescent soap bubble with Fresnel transparency,
/// swirling rainbow interference, curved sky/window reflection, and organic surface wobble.
fn draw_optical_soap_bubble(
    c: &mut SoftCanvas,
    cx: f32,
    cy: f32,
    radius: f32,
    t: f32,
    seed: f32,
) {
    let aa = c.aa_width();
    // Subtle living soap-film elasticity (gentle area-preserving squash/stretch wobble)
    let wobble = 1.0 + 0.032 * (t * 3.1 + seed).sin();
    let rx = radius * wobble;
    let ry = radius / wobble;
    let inv_rx = 1.0 / rx.max(0.5);
    let inv_ry = 1.0 / ry.max(0.5);
    let sz = c.size;

    for py in 0..sz {
        for px in 0..sz {
            let (lx, ly) = c.to_logical(px, py);
            let nx = (lx - cx) * inv_rx;
            let ny = (ly - cy) * inv_ry;
            let r = nx.hypot(ny);
            let edge_d = (r - 1.0) * radius;
            if edge_d >= aa {
                continue;
            }
            let edge_cov = ((aa - edge_d) / (2.0 * aa)).clamp(0.0, 1.0);
            let r_clamped = r.min(0.999);
            let nz = (1.0 - r_clamped * r_clamped).sqrt();
            let fresnel = (1.0 - nz).powf(2.1);

            // Real thin-film soap interference (swirling film thickness -> RGB spectral waves)
            let swirl = 0.55 * (nx * 2.8 + t * 1.45 + seed).sin()
                + 0.45 * (ny * 2.4 - t * 1.15 + seed * 1.7).cos();
            let film_d = 2.4 + 2.1 * nz + swirl;
            let ir_r = 0.55 + 0.45 * (film_d * 2.10 + 0.0).cos();
            let ir_g = 0.55 + 0.45 * (film_d * 2.58 + 1.9).cos();
            let ir_b = 0.58 + 0.42 * (film_d * 3.16 + 3.8).cos();

            // Rim iridescence blends softly into delicate luminous edge (crisp on both dark & light!)
            let rim_band = (-(r_clamped - 0.94).powi(2) / (2.0 * 0.055 * 0.055)).exp();
            let base_alpha = (0.05 + 0.60 * fresnel + 0.30 * rim_band).clamp(0.0, 0.92);
            let mix_white = 0.22 + 0.28 * rim_band;
            let mut col_r = ir_r * (1.0 - mix_white) + mix_white * 0.94;
            let mut col_g = ir_g * (1.0 - mix_white) + mix_white * 0.98;
            let mut col_b = ir_b * (1.0 - mix_white) + mix_white;
            let mut alpha = base_alpha;

            // Curved upper-left window-pane specular highlight (iconic real bubble reflection!)
            let hx = nx + 0.38;
            let hy = ny + 0.38;
            let h_rad = ((nx * nx + ny * ny).sqrt() - 0.62).abs();
            let h_ang = (ny.atan2(nx) - (-2.35)).abs();
            let window_arc =
                (-(h_rad * h_rad) / (2.0 * 0.085 * 0.085) - (h_ang * h_ang) / (2.0 * 0.34 * 0.34))
                    .exp();
            let dot_glint = (-((hx - 0.14).powi(2) + (hy + 0.16).powi(2)) / (2.0 * 0.075 * 0.075)).exp();
            let spec = (window_arc * 0.92 + dot_glint * 0.55).clamp(0.0, 1.0);
            if spec > 0.01 {
                col_r = col_r * (1.0 - spec) + spec;
                col_g = col_g * (1.0 - spec) + spec;
                col_b = col_b * (1.0 - spec) + spec;
                alpha = alpha.max(spec * 0.94);
            }

            // Soft warm-pastel internal caustic bounce at lower-right
            let bx = nx - 0.36;
            let by = ny - 0.40;
            let bounce = (-(bx * bx + by * by) / (2.0 * 0.24 * 0.24)).exp() * 0.42;
            if bounce > 0.01 {
                col_r = (col_r + bounce * 0.32).min(1.0);
                col_g = (col_g + bounce * 0.26).min(1.0);
                col_b = (col_b + bounce * 0.36).min(1.0);
                alpha = (alpha + bounce * 0.35).min(0.95);
            }

            c.blend_pixel(py * sz + px, col_r, col_g, col_b, alpha * edge_cov);
        }
    }
}

/// Render a rotated photorealistic sprite centered at `(ox, oy)` with optional vertical flip
/// (used so paper plane's upper sunlit wing always faces UP when gliding left).
#[allow(clippy::too_many_arguments)]
fn draw_transformed_sprite(
    c: &mut SoftCanvas,
    tex: &SpriteTex,
    ox: f32,
    oy: f32,
    span: f32,
    angle_rad: f32,
    flip_y: f32,
) {
    let cos_a = (-angle_rad).cos();
    let sin_a = (-angle_rad).sin();
    let half = span * 0.5 + 2.0;
    let sz = c.size;
    for py in 0..sz {
        for px in 0..sz {
            let (lx, ly) = c.to_logical(px, py);
            let dx = lx - ox;
            let dy = ly - oy;
            if dx.abs() > half || dy.abs() > half {
                continue;
            }
            let rx = dx * cos_a - dy * sin_a;
            let ry = (dx * sin_a + dy * cos_a) * flip_y;
            let u = rx / span + 0.5;
            let v = ry / span + 0.5;
            let sample = tex.sample_bilinear(u, v);
            if sample[3] > 0.002 {
                c.blend_premul(py * sz + px, sample);
            }
        }
    }
}

/// Render a premultiplied sprite buffer (`px_size * px_size * 4` bytes) for `frame`.
pub fn render_toy_pixels(frame: &NativeToyFrame, px_size: usize, bgra: bool) -> Vec<u8> {
    let mut c = SoftCanvas::new(px_size);
    let t = frame.anim_t;

    match frame.kind {
        NativeToyKind::Ball => {
            if let Some(tex) = sprite_yarn_ball() {
                render_realistic_yarn_ball(&mut c, tex, frame);
            } else {
                c.fill_circle(0.0, 0.0, 11.5, [0.86, 0.48, 0.44, 1.0]);
            }
        }
        NativeToyKind::Laser => {
            // Real optical laser pointer dot: Gaussian crimson bloom + vivid scarlet ring +
            // overexposed white-pink specular core + delicate laser speckle shimmer.
            let speckle = 1.0 + 0.045 * (t * 29.0).sin() + 0.025 * (t * 47.0).cos();
            let sz = c.size;
            for py in 0..sz {
                for px in 0..sz {
                    let (lx, ly) = c.to_logical(px, py);
                    let r2 = lx * lx + ly * ly;
                    if r2 > 22.0 * 22.0 {
                        continue;
                    }
                    // Subtle optical floor projection slight ellipticity
                    let re2 = lx * lx + (ly * 1.12) * (ly * 1.12);
                    let bloom = (-re2 / (2.0 * 6.8 * 6.8 * speckle)).exp() * 0.34;
                    let mid = (-re2 / (2.0 * 2.65 * 2.65 * speckle)).exp() * 0.90;
                    let core = (-r2 / (2.0 * 1.12 * 1.12)).exp();
                    let a = (bloom + mid * (1.0 - bloom) + core * 0.5).clamp(0.0, 1.0);
                    if a <= 0.004 {
                        continue;
                    }
                    let r = (0.98 + 0.02 * core).min(1.0);
                    let g = (0.06 * bloom + 0.14 * mid + 0.88 * core).clamp(0.0, 1.0);
                    let b = (0.10 * bloom + 0.22 * mid + 0.90 * core).clamp(0.0, 1.0);
                    c.blend_pixel(py * sz + px, r, g, b, a);
                }
            }
        }
        NativeToyKind::Butterfly => {
            if frame.caught {
                draw_sparkle_burst(&mut c, t, [1.0, 0.84, 0.32, 1.0], [1.0, 0.56, 0.34, 0.92]);
            } else if let Some(tex) = sprite_butterfly() {
                render_realistic_butterfly(&mut c, tex, frame);
            } else {
                c.fill_circle(0.0, 0.0, 10.0, [0.96, 0.55, 0.18, 1.0]);
            }
        }
        NativeToyKind::Bubbles => {
            if frame.caught {
                draw_water_pop(&mut c, t);
            } else {
                let count = frame.count.clamp(1, 3);
                let specs: [(f32, f32, f32, f32); 3] = [
                    (
                        -2.2 + (t * 1.6).sin() * 1.6,
                        2.0 + (t * 2.1).cos() * 1.8,
                        12.4,
                        0.0,
                    ),
                    (
                        12.6 + (t * 1.9 + 1.4).cos() * 1.5,
                        -9.8 + (t * 1.7 + 0.7).sin() * 1.7,
                        8.4,
                        2.1,
                    ),
                    (
                        -12.5 + (t * 2.2 + 2.8).sin() * 1.4,
                        -8.8 + (t * 1.5 + 2.0).cos() * 1.6,
                        6.8,
                        4.3,
                    ),
                ];
                for &(bx, by, br, seed) in specs.iter().take(count as usize) {
                    draw_optical_soap_bubble(&mut c, bx, by, br, t, seed);
                }
            }
        }
        NativeToyKind::PaperPlane => {
            if frame.caught {
                draw_sparkle_burst(&mut c, t, [0.46, 0.78, 1.0, 1.0], [1.0, 0.90, 0.44, 0.92]);
            } else {
                // Exact true flight direction: nose ALWAYS points along `(vx, vy)`!
                let base_angle = if frame.vx.hypot(frame.vy) > 1.0 {
                    (frame.vy as f32).atan2(frame.vx as f32)
                } else {
                    0.0
                };
                // Subtle natural gliding bank oscillation
                let angle = base_angle + 0.035 * (t * 4.5).sin();
                let flip_y = if angle.cos() < 0.0 { -1.0_f32 } else { 1.0_f32 };

                // Delicate faint slipstream wisps trailing behind tail
                for (i, &(dist, alpha)) in
                    [(-18.0_f32, 0.34_f32), (-23.0, 0.20), (-27.0, 0.11)].iter().enumerate()
                {
                    let tp = rot_pt((dist, 1.0 * flip_y), angle);
                    c.fill_circle(
                        tp.0,
                        tp.1,
                        1.55 - (i as f32) * 0.28,
                        [0.95, 0.97, 1.0, alpha],
                    );
                }

                if let Some(tex) = sprite_paper_plane() {
                    draw_transformed_sprite(&mut c, tex, 0.0, 0.0, 44.0, angle, flip_y);
                } else {
                    c.fill_circle(0.0, 0.0, 9.0, [0.96, 0.96, 0.94, 1.0]);
                }
            }
        }
        NativeToyKind::Frisbee => {
            if frame.caught {
                draw_sparkle_burst(&mut c, t, [0.98, 0.56, 0.18, 1.0], [1.0, 0.88, 0.32, 0.92]);
            } else {
                let tilt = (frame.vy as f32 / frame.vx.abs().max(40.0) as f32)
                    .atan()
                    .clamp(-0.38, 0.38)
                    * if frame.vx < 0.0 { -1.0 } else { 1.0 };
                let hover_bob = (t * 5.2).sin() * 0.9;
                if let Some(tex) = sprite_frisbee() {
                    draw_transformed_sprite(&mut c, tex, 0.0, hover_bob, 40.0, tilt, 1.0);
                    // Live spinning specular gleam sweeping across upper rim
                    let sweep = ((t * 5.5).sin()) * 9.5;
                    let g = rot_pt((sweep, -3.2 + hover_bob), tilt);
                    c.fill_radial_glow(g.0, g.1, 5.2, [1.0, 0.96, 0.88, 0.42]);
                } else {
                    c.fill_circle(0.0, 0.0, 10.0, [0.98, 0.48, 0.16, 1.0]);
                }
            }
        }
        NativeToyKind::Ufo => {
            let hover_y = (t * 3.8).sin() * 1.6 - 2.0;
            let bank = (frame.vx as f32 / 320.0).clamp(-0.14, 0.14);
            if frame.caught {
                // Soft volumetric cyan tractor beam cone beneath saucer
                let sz = c.size;
                for py in 0..sz {
                    for px in 0..sz {
                        let (lx, ly) = c.to_logical(px, py);
                        let dy = ly - (hover_y + 4.0);
                        if dy > 0.0 && dy < 24.0 {
                            let half_w = 5.5 + dy * 0.58;
                            let x_norm = (lx.abs() / half_w).min(1.5);
                            if x_norm < 1.0 {
                                let edge = (1.0 - x_norm * x_norm).powf(1.4);
                                let fade = (1.0 - dy / 24.0).powf(1.25);
                                let shimmer = 0.86 + 0.14 * (dy * 0.6 - t * 9.0).sin();
                                c.blend_pixel(
                                    py * sz + px,
                                    0.24,
                                    0.90,
                                    0.88,
                                    0.46 * edge * fade * shimmer,
                                );
                            }
                        }
                    }
                }
            }
            if let Some(tex) = sprite_ufo() {
                draw_transformed_sprite(&mut c, tex, 0.0, hover_y, 46.0, bank, 1.0);
                // Chasing jewel LED micro-glow pulses along metallic saucer rim
                let active_idx = ((t * 5.5) as usize) % 3;
                let lights: [(f32, f32, [f32; 4]); 3] = [
                    (-11.8, hover_y + 2.8, [0.30, 0.95, 0.96, 0.72]),
                    (0.0, hover_y + 3.6, [1.0, 0.76, 0.24, 0.78]),
                    (11.8, hover_y + 2.8, [1.0, 0.42, 0.78, 0.72]),
                ];
                let (lx, ly, col) = lights[active_idx];
                let p = rot_pt((lx, ly - hover_y), bank);
                c.fill_radial_glow(p.0, p.1 + hover_y, 4.4, col);
            } else {
                c.fill_circle(0.0, hover_y, 10.0, [0.58, 0.64, 0.72, 1.0]);
            }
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
        NSBackingStoreType, NSEvent, NSPanel, NSScreen, NSStatusWindowLevel, NSView,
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
        window: Retained<NSPanel>,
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
        // `NSPanel` with `NonactivatingPanel` + `becomesKeyOnlyIfNeeded(true)` guarantees
        // clicking interactive toys (butterfly/bubbles) triggers `mouseDown:` WITHOUT activating
        // ZMemo or stealing macOS focus from the user's active app!
        let window = NSPanel::initWithContentRect_styleMask_backing_defer(
            mtm.alloc(),
            init_rect,
            NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
            NSBackingStoreType::Buffered,
            false,
        );
        let view = ZMemoNativeToyView::new(mtm, init_rect);
        unsafe {
            window.setFloatingPanel(true);
            window.setBecomesKeyOnlyIfNeeded(true);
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
                64,
                64,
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
                .clamp(32.0, 256.0) as usize;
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
    fn embedded_realistic_toy_sprites_decode_to_valid_premultiplied_textures() {
        for (name, tex) in [
            ("butterfly", sprite_butterfly()),
            ("yarn_ball", sprite_yarn_ball()),
            ("paper_plane", sprite_paper_plane()),
            ("frisbee", sprite_frisbee()),
            ("ufo", sprite_ufo()),
        ] {
            let tex = tex.unwrap_or_else(|| panic!("embedded PNG sprite `{name}` failed to decode"));
            assert_eq!((tex.w, tex.h), (128, 128), "unexpected sprite size for {name}");
            let opaque = tex.data.iter().filter(|p| p[3] > 0.5).count();
            assert!(opaque >= 600, "sprite `{name}` appears empty ({opaque} opaque px)");
            for p in &tex.data {
                assert!(
                    p[0] <= p[3] + 1e-4 && p[1] <= p[3] + 1e-4 && p[2] <= p[3] + 1e-4,
                    "premultiplied invariant violated in `{name}`"
                );
            }
        }
    }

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
                    anim_t: 0.35,
                    height_above_floor: 4.0,
                    phase: 1,
                    count: 3,
                    caught,
                    clickable: matches!(kind, NativeToyKind::Butterfly | NativeToyKind::Bubbles),
                    opacity: 1.0,
                };
                let bytes = render_toy_pixels(&frame, 96, false);
                assert_eq!(bytes.len(), 96 * 96 * 4);
                let opaque_pixels = bytes.chunks_exact(4).filter(|px| px[3] > 20).count();
                assert!(
                    opaque_pixels >= 40,
                    "expected visible pixels for {kind:?} (caught={caught}), got {opaque_pixels}"
                );
                // Verify premultiplied invariant: r,g,b <= a
                for px in bytes.chunks_exact(4) {
                    assert!(px[0] <= px[3] && px[1] <= px[3] && px[2] <= px[3]);
                }
            }
        }
    }

    #[test]
    fn realistic_butterfly_flaps_continuously_and_soap_bubbles_have_transparent_interiors() {
        let base = NativeToyFrame {
            kind: NativeToyKind::Butterfly,
            world_x: 500.0,
            world_y: 400.0,
            scale: 2.0,
            vx: 165.0,
            vy: -18.0,
            rot_rad: 0.0,
            anim_t: 0.0,
            height_above_floor: 80.0,
            phase: 0,
            count: 1,
            caught: false,
            clickable: true,
            opacity: 1.0,
        };
        let f0 = render_toy_pixels(&NativeToyFrame { anim_t: 0.02, ..base }, 96, false);
        let f1 = render_toy_pixels(&NativeToyFrame { anim_t: 0.07, ..base }, 96, false);
        let f2 = render_toy_pixels(&NativeToyFrame { anim_t: 0.13, ..base }, 96, false);
        let diff01 = f0.iter().zip(&f1).filter(|(a, b)| a.abs_diff(**b) > 8).count();
        let diff12 = f1.iter().zip(&f2).filter(|(a, b)| a.abs_diff(**b) > 8).count();
        assert!(diff01 > 200 && diff12 > 200, "butterfly must flap smoothly across continuous anim_t");

        // Optical soap bubble: near-transparent center + luminous iridescent rim
        let b_frame = NativeToyFrame {
            kind: NativeToyKind::Bubbles,
            count: 1,
            anim_t: 0.4,
            ..base
        };
        let b_px = render_toy_pixels(&b_frame, 128, false);
        // Primary bubble center sits near (-2.2, +2.0) -> roughly (60, 68) in 128x128
        let center_a = b_px[(68 * 128 + 60) * 4 + 3];
        let max_a = b_px.chunks_exact(4).map(|p| p[3]).max().unwrap_or(0);
        assert!(
            center_a < 70 && max_a > 140,
            "soap bubble should have clear interior (center_a={center_a}) and crisp rim/highlight (max_a={max_a})"
        );
    }
}
