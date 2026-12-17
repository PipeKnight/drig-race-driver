//! Render-height cap (`[video] render_height`, docs/SETTINGS.md): the 3D
//! view renders into an image of at most that many rows, and a second camera
//! stretches it over the window. Independently authored; GRID's PC renderer
//! always renders at the window size. On a phone, above Full HD costs GPU
//! time without a visible gain (owner, 2026-10-18); the mobile preset (Android
//! default, `mobile.rs`) renders 720 rows (owner, 2026-10-22: a PS3-era
//! picture on the phone is fine for a steady 60 FPS). The window
//! camera draws the HUD at display resolution.
use bevy::asset::uuid_handle;
use bevy::camera::RenderTarget;
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, RenderPipelineDescriptor, TextureFormat};
use bevy::shader::ShaderRef;
use bevy::ui_render::prelude::{MaterialNode, UiMaterial, UiMaterialKey, UiMaterialPlugin};
use bevy::window::PrimaryWindow;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RenderHeight {
    Native,
    /// A fixed row count.
    Rows(u32),
    /// Dynamic, driven by the frame time ([`Dynamic`], F556/F559): with the
    /// mobile preset between `mobile::DYNAMIC_FLOOR_ROWS` and
    /// `mobile::RENDER_ROWS`, on the desktop between half the window height
    /// and native (F573, [`auto_range`]).
    Auto,
}

impl RenderHeight {
    pub fn parse(value: &str) -> Result<Self, String> {
        if value.eq_ignore_ascii_case("native") {
            return Ok(Self::Native);
        }
        if value.eq_ignore_ascii_case("auto") {
            return Ok(Self::Auto);
        }
        match value.parse::<u32>() {
            Ok(rows) if (240..=4320).contains(&rows) => Ok(Self::Rows(rows)),
            _ => Err("`render_height` needs auto, native or 240..4320".into()),
        }
    }

    /// The mobile preset (Android) and macOS: auto; other desktops: native.
    /// A Mac's built-in display is high-DPI, where `Auto` starts
    /// at half the physical height, subject to the 945-row minimum.
    pub fn platform_default() -> Self {
        if crate::mobile::enabled() || cfg!(target_os = "macos") {
            Self::Auto
        } else {
            Self::Native
        }
    }
}

/// `[video] present_mode`: only modes with a fallback chain, so an
/// unsupported choice cannot fail at swapchain set-up. Default `fifo` (Bevy's
/// default, strict vsync).
pub fn present_mode(value: &str) -> Result<bevy::window::PresentMode, String> {
    use bevy::window::PresentMode;
    match value.to_ascii_lowercase().as_str() {
        "fifo" => Ok(PresentMode::Fifo),
        "auto_vsync" => Ok(PresentMode::AutoVsync),
        "auto_no_vsync" => Ok(PresentMode::AutoNoVsync),
        _ => Err("`present_mode` needs fifo, auto_vsync or auto_no_vsync".into()),
    }
}

/// `[video] refresh_hz`: `system` (`None`, the desktop default) or 30..240 Hz,
/// a hint for the display rate (Android `ANativeWindow_setFrameRate`) and the
/// frame cap on Android (`settings::MOBILE_REFRESH_HZ` by default there).
pub fn refresh_hz(value: &str) -> Result<Option<f32>, String> {
    if value.eq_ignore_ascii_case("system") {
        return Ok(None);
    }
    match value.parse::<f32>() {
        Ok(hz) if (30. ..=240.).contains(&hz) => Ok(Some(hz)),
        _ => Err("`refresh_hz` needs system or 30..240".into()),
    }
}

/// Frame cap at the end of a frame: how long to sleep and when the next frame
/// is due, from the due time `due` (`None` on the first frame). Frames are
/// due every `period` on a fixed schedule, so a slightly late frame lets the
/// next one catch up and the average stays at the cap; a frame more than a
/// whole period late restarts the schedule. AUTHORED.
// Used by refresh_pace.rs and the tests.
pub fn pace(
    now: std::time::Instant,
    due: Option<std::time::Instant>,
    period: std::time::Duration,
) -> (std::time::Duration, std::time::Instant) {
    let due = due.unwrap_or(now);
    let next = if now > due + period { now + period } else { due + period };
    (due.saturating_duration_since(now), next)
}

/// `[video] frame_latency`: 1..3 frames in flight (`None`: wgpu's default 2).
pub fn frame_latency(value: &str) -> Result<std::num::NonZero<u32>, String> {
    value
        .parse::<u32>()
        .ok()
        .filter(|n| (1..=3).contains(n))
        .and_then(std::num::NonZero::new)
        .ok_or_else(|| "`frame_latency` needs 1..3".into())
}

/// Render size for a window of `physical` pixels: `None` renders straight to
/// the window (native, or a cap at or above the window height, so never an
/// upscale beyond native). The width keeps the window's aspect ratio.
pub fn scaled_size(physical: UVec2, height: RenderHeight) -> Option<UVec2> {
    let RenderHeight::Rows(rows) = height else {
        return None;
    };
    if physical.x == 0 || physical.y == 0 || rows >= physical.y {
        return None;
    }
    let width = (u64::from(physical.x) * u64::from(rows) + u64::from(physical.y) / 2)
        / u64::from(physical.y);
    Some(UVec2::new(width.max(1) as u32, rows))
}

/// Dynamic render height (`render_height = auto`, F556/F559): between `floor`
/// and the ceiling `mobile::RENDER_ROWS`, driven by the frame time against
/// 60 FPS. Lowered at most every [`DOWN_SECONDS`] while frames run late and
/// the simulation is not the reason, by the rows a pixel-bound frame would need
/// to be on time, at least [`DOWN_ROWS`] and at most [`MAX_DOWN_SHARE`] of the
/// height (F642: 48-row steps were 2.5 % of the pixels at 1890 rows, lost in
/// the noise of a 68 ms smoke frame); raised by [`UP_ROWS`] after
/// [`UP_SECONDS`] of frames on time, never back to a height that ran late in
/// the last [`BLOCK_SECONDS`], so the sharpness does not "breathe".
///
/// Each step down is a probe (F571): [`PROBE_SECONDS`] later the frame must
/// have gained at least [`GPU_SHARE`] of what a frame bound only by the
/// pixel count would gain, but never more than the frame was late: a
/// display synchronised to its refresh shows no frame faster than
/// [`TARGET_MS`], and a step whose frames are no longer late stays (F885: a
/// MacBook's frames sat at the refresh period). Otherwise the rows were not
/// what made it late (the phone's race, F571: 41 -> 36 ms from 720 to 480
/// rows while the CPU work holds it near 26 ms), so the height returns to
/// where the probe started (the ceiling on the first probe; heights above it
/// were left by probes that worked, F885) and stays there for
/// [`HOLD_SECONDS`] before the next probe. The hold is checked: if the height
/// it holds runs late and slower than the probed height by more than the
/// probe's whole pixel gain, the rows do matter after all; the height returns
/// to the probed one, the held height is blocked and probing resumes (F885).
/// A frame that got slower by more than the expected gain says the scene
/// changed, not that the pixels do not matter (F642: −46 ms against 2 ms as
/// smoke thickened): the probe is inconclusive and the lower height stays.
///
/// Between [`ON_TIME_MS`] and [`LATE_MS`] the height holds. Frames up to
/// [`NEAR_MS`] that would be on time without their swap-chain wait (the
/// smoothed frame time minus the acquire wait at most [`ON_TIME_MS`]) are
/// not late either: they waited for the display, which a lower height does
/// not change (the owner's Mac traces of F981: GPU 2 ms, acquire 9-11
/// ms, "late" moves at 17.6-18.4 ms between 1224 and 1440 rows). F932
/// counted such waits as GPU time inside the band; that rule is gone.
#[derive(Debug, Clone, PartialEq)]
pub struct Dynamic {
    pub floor: u32,
    /// The highest height ([`Self::set_range`]); 0 until the window is known.
    pub ceiling: u32,
    pub rows: u32,
    /// Smoothed frame time and fixed-step simulation time, ms.
    pub frame_ms: f32,
    /// Frame time smoothed over a few frames, for judging a probe.
    recent_ms: f32,
    pub work_ms: f32,
    /// Smoothed frame time without the swap-chain (acquire) wait, ms.
    pub busy_ms: f32,
    warm: f32,
    since_change: f32,
    good_for: f32,
    /// Seconds late but simulation bound since the last `cpu_bound` report.
    cpu_held: f32,
    /// A height that ran late, and the seconds it stays blocked.
    blocked: Option<(u32, f32)>,
    /// The last step down under test: rows before and after, recent frame
    /// time before.
    probe: Option<(u32, u32, f32)>,
    /// Seconds left at the probe's start height after a step that did not
    /// help.
    held: f32,
    /// During a hold: the probed height, its recent frame time and the
    /// probe's expected gain, ms (F885).
    verify: Option<(u32, f32, f32)>,
    /// Consecutive late frames (the smoothed time has settled).
    late_frames: u32,
    /// The last probe's gain and the gain of a pixel-bound frame, ms (log).
    pub gain: (f32, f32),
    /// The last [`WINDOW`] frame times and busy times (without the
    /// swap-chain wait), ms, for the late decision; `filled` of them are
    /// set, the next goes at `at`.
    frames: [f32; WINDOW],
    busy: [f32; WINDOW],
    filled: usize,
    at: usize,
}

pub const TARGET_MS: f32 = 1000. / 60.;
/// Late: the smoothed frame time is above this (below about 55 FPS).
pub const LATE_MS: f32 = 18.;
/// On time: below this (60 FPS with vsync jitter).
pub const ON_TIME_MS: f32 = 17.2;
pub const DOWN_ROWS: u32 = 48;
/// The largest step down, as a share of the height (56 % of the pixels).
pub const MAX_DOWN_SHARE: f32 = 0.25;
pub const UP_ROWS: u32 = 24;
/// The desktop `Auto` ceiling on a high-DPI window (scale factor above 1):
/// 1440 rows (2K) upscaled instead of a 4K-class native height (owner,
/// 2026-10-29, F642: a Retina MacBook rendered 3024x1890).
pub const HIDPI_CEILING_ROWS: u32 = 1440;
const RETINA_FLOOR_ROWS: u32 = 945;
pub const DOWN_SECONDS: f32 = 0.5;
pub const UP_SECONDS: f32 = 3.;
pub const BLOCK_SECONDS: f32 = 15.;
/// Simulation bound: the fixed-step loop (driving ticks) takes this share of
/// the frame, or more than [`CPU_MS`], a whole 60 FPS frame (a tyre pile):
/// the height holds. The phone's paused pre-race ticks took 10.7 ms (F549).
pub const CPU_SHARE: f32 = 0.5;
pub const CPU_MS: f32 = 16.;
const CPU_REPORT_SECONDS: f32 = 10.;
/// A step down is judged this long after it (the smoothing settles).
pub const PROBE_SECONDS: f32 = 1.;
/// A step must gain this share of a pixel-bound frame's gain to stay.
pub const GPU_SHARE: f32 = 0.5;
/// Near the refresh period: a display synchronised to it shows most frames
/// at [`TARGET_MS`] and the rest a period later, so a mean below this
/// measures the share of missed refreshes, which does not follow the pixel
/// count (F885: a MacBook at 19.8 and 18.5 ms). A step from such frames
/// that gains at least [`NEAR_SHARE`] of the pixel gain is inconclusive.
pub const NEAR_MS: f32 = 1.25 * TARGET_MS;
pub const NEAR_SHARE: f32 = 0.25;
/// Seconds at the probe's start height after a step that did not help.
pub const HOLD_SECONDS: f32 = 60.;
/// A step down waits for this many late frames, so that a sudden load is
/// probed against a settled frame time (88 % of the change).
pub const LATE_FRAMES: u32 = 20;
/// Frames longer than this (loading, a pause) are ignored. F642: dense smoke
/// on a MacBook held 87-102 ms frames for seconds, which 100 ms ignored.
const HITCH_MS: f32 = 250.;
const SMOOTHING: f32 = 0.1;
/// A probe second at 80 ms frames is 13 frames: the slow smoothing would
/// still be settling (F573).
const PROBE_SMOOTHING: f32 = 0.25;
const WARM_SECONDS: f32 = 3.;
/// The late and on-time decisions read the last this many frames: the mean
/// frame time without its isolated hitches ([`crate::refresh_pace::robust_mean`])
/// and the busy time's [`BUSY_PERCENTILE`]. Owner Mac traces of v0.1.1 (F1111): one
/// 100-200 ms frame raised the smoothed time past [`LATE_MS`] for more than
/// [`LATE_FRAMES`], so a single hitch stepped the height down (and a probe
/// that could not gain then held the height for [`HOLD_SECONDS`]).
const WINDOW: usize = 30;
/// The busy time's percentile for the late decision: up to six slow frames
/// of the [`WINDOW`] are left out, while a load that runs late every third
/// frame (a median would miss it) still counts.
const BUSY_PERCENTILE: f32 = 0.8;

impl Dynamic {
    pub fn new(floor: u32, ceiling: u32) -> Self {
        Self {
            floor: floor.min(ceiling),
            ceiling,
            rows: ceiling,
            frame_ms: TARGET_MS,
            recent_ms: TARGET_MS,
            work_ms: 0.,
            busy_ms: TARGET_MS,
            warm: 0.,
            since_change: 0.,
            good_for: 0.,
            cpu_held: 0.,
            blocked: None,
            probe: None,
            held: 0.,
            verify: None,
            late_frames: 0,
            gain: (0., 0.),
            frames: [0.; WINDOW],
            busy: [0.; WINDOW],
            filled: 0,
            at: 0,
        }
    }

    /// A new range (the desktop window changed size): start again at the
    /// ceiling. Returns whether it changed.
    pub fn set_range(&mut self, floor: u32, ceiling: u32) -> bool {
        if (floor.min(ceiling), ceiling) == (self.floor, self.ceiling) {
            return false;
        }
        *self = Self {
            warm: self.warm,
            frame_ms: self.frame_ms,
            recent_ms: self.recent_ms,
            frames: self.frames,
            busy: self.busy,
            filled: self.filled,
            at: self.at,
            ..Self::new(floor, ceiling)
        };
        true
    }

    #[cfg(target_os = "macos")]
    fn start_window(&mut self, height: u32, factor: f32) {
        let (floor, ceiling) = auto_range(height, factor);
        *self = Self::new(floor, ceiling);
        if factor > 1. {
            self.rows = height.div_ceil(2).clamp(floor, ceiling);
        }
    }

    /// The window's frame time without isolated hitches and its busy-time
    /// percentile, ms ([`WINDOW`]); the smoothed times before any frame.
    fn window_ms(&self) -> (f32, f32) {
        if self.filled == 0 {
            return (self.frame_ms, self.busy_ms);
        }
        let frame = crate::refresh_pace::robust_mean(&self.frames[..self.filled]);
        let mut busy = self.busy;
        let busy = &mut busy[..self.filled];
        busy.sort_unstable_by(f32::total_cmp);
        (frame, busy[((self.filled - 1) as f32 * BUSY_PERCENTILE).round() as usize])
    }

    /// The height for the next step down: where a pixel-bound frame would
    /// take [`TARGET_MS`], in whole [`UP_ROWS`], within the step limits.
    fn step_down(&self) -> u32 {
        let wanted = self.rows as f32 * (TARGET_MS / self.frame_ms).sqrt();
        let step = (self.rows as f32 - wanted).min(self.rows as f32 * MAX_DOWN_SHARE);
        let step = (step as u32 / UP_ROWS * UP_ROWS).max(DOWN_ROWS);
        self.rows.saturating_sub(step).max(self.floor)
    }

    /// One frame of `frame_ms` with `work_ms` of simulation, of which
    /// `wait_ms` waited for the swap chain (acquire); returns the
    /// reason when `rows` changed (`ineffective`: back to where a probe
    /// started; `verify_late`: a hold ran late, back to the probed height),
    /// or `cpu_bound` every [`CPU_REPORT_SECONDS`] of late frames it held
    /// (for the log; `rows` unchanged).
    pub fn update(
        &mut self,
        frame_ms: f32,
        work_ms: f32,
        wait_ms: f32,
        ceiling: u32,
    ) -> Option<&'static str> {
        if !(0. ..HITCH_MS).contains(&frame_ms) {
            return None;
        }
        let dt = frame_ms / 1000.;
        self.frame_ms += (frame_ms - self.frame_ms) * SMOOTHING;
        self.recent_ms += (frame_ms - self.recent_ms) * PROBE_SMOOTHING;
        self.work_ms += (work_ms - self.work_ms) * SMOOTHING;
        self.busy_ms += ((frame_ms - wait_ms).max(0.) - self.busy_ms) * SMOOTHING;
        self.frames[self.at] = frame_ms;
        self.busy[self.at] = (frame_ms - wait_ms).max(0.);
        self.at = (self.at + 1) % WINDOW;
        self.filled = (self.filled + 1).min(WINDOW);
        self.warm += dt;
        self.since_change += dt;
        if let Some((_, left)) = &mut self.blocked {
            *left -= dt;
        }
        self.blocked = self.blocked.filter(|(_, left)| *left > 0.);
        self.held = (self.held - dt).max(0.);
        if self.rows > ceiling {
            self.rows = ceiling;
            self.since_change = 0.;
            self.probe = None;
            self.verify = None;
            return Some("ceiling");
        }
        if self.warm < WARM_SECONDS {
            return None;
        }
        if let Some((from, to, before)) = self.probe {
            if self.since_change < PROBE_SECONDS {
                return None;
            }
            self.probe = None;
            let pixels = (to as f32 / from as f32).powi(2);
            // A synchronised display shows no frame below its period: the
            // step can gain at most how late the frame was.
            let expected = (before * (1. - pixels)).min((before - TARGET_MS).max(0.));
            self.gain = (before - self.recent_ms, expected);
            // Slower by more than the step could gain: inconclusive, it stays.
            // So does a faster step from frames just above the refresh period:
            // their mean counts missed refreshes, not the work (F885).
            let inconclusive = self.gain.0 < -self.gain.1
                || (before <= NEAR_MS && self.gain.0 >= NEAR_SHARE * self.gain.1);
            let on_time = self.recent_ms <= LATE_MS;
            if !inconclusive && !on_time && self.gain.0 < GPU_SHARE * self.gain.1 {
                self.rows = from.min(ceiling);
                self.blocked = None;
                self.held = HOLD_SECONDS;
                self.verify = Some((to, self.recent_ms, expected));
                self.since_change = 0.;
                self.good_for = 0.;
                return Some("ineffective");
            }
        }
        if self.held == 0. {
            self.verify = None;
        }
        if let Some((to, to_ms, expected)) = self.verify
            && self.since_change >= PROBE_SECONDS
            && self.recent_ms > LATE_MS
            && self.recent_ms - to_ms > expected
            && to < self.rows
        {
            // The held height runs later than the probed one by more than the
            // probe's whole pixel gain: the rows matter, so do not hold here.
            self.blocked = Some((self.rows, BLOCK_SECONDS));
            self.rows = to;
            self.held = 0.;
            self.verify = None;
            self.since_change = 0.;
            self.good_for = 0.;
            return Some("verify_late");
        }
        // Within a missed refresh of the target and on time without the
        // swap-chain wait: the frames waited for the display, not late.
        // Read over the last frames without their isolated hitches.
        let (frame, busy) = self.window_ms();
        let display_bound = frame <= NEAR_MS && busy <= ON_TIME_MS;
        let late = frame > LATE_MS && !display_bound;
        self.late_frames = if late { self.late_frames + 1 } else { 0 };
        let cpu_bound = self.work_ms > CPU_SHARE * self.frame_ms || self.work_ms > CPU_MS;
        self.good_for = if frame < ON_TIME_MS { self.good_for + dt } else { 0. };
        if self.late_frames >= LATE_FRAMES
            && !cpu_bound
            && self.held == 0.
            && self.since_change >= DOWN_SECONDS
            && self.rows > self.floor
        {
            let to = self.step_down();
            self.probe = Some((self.rows, to, self.recent_ms));
            self.blocked = Some((self.rows, BLOCK_SECONDS));
            self.rows = to;
            self.since_change = 0.;
            self.good_for = 0.;
            return Some("late");
        }
        self.cpu_held = if late && cpu_bound { self.cpu_held + dt } else { 0. };
        if self.cpu_held >= CPU_REPORT_SECONDS {
            self.cpu_held = 0.;
            return Some("cpu_bound");
        }
        let next = (self.rows + UP_ROWS).min(ceiling);
        if self.good_for >= UP_SECONDS
            && self.since_change >= UP_SECONDS
            && next > self.rows
            && !self.blocked.is_some_and(|(rows, _)| next >= rows)
        {
            self.rows = next;
            self.since_change = 0.;
            self.good_for = 0.;
            return Some("on_time");
        }
        None
    }
}

/// The setting and the sizes in use, read by the frame-rate counter.
#[derive(Resource, Debug)]
pub struct RenderScale {
    /// The setting.
    pub height: RenderHeight,
    /// Window size in physical pixels.
    pub screen: UVec2,
    /// The window's scale factor (above 1 on a high-DPI display).
    pub scale_factor: f32,
    /// Size the 3D view renders at (equal to `screen` when native).
    pub render: UVec2,
    /// The dynamic height, while the setting is `Auto`.
    pub dynamic: Option<Dynamic>,
    /// The Performance test holds the setting (no dynamic height).
    pub hold: bool,
    /// The thermal governor's `scale` step (thermal.rs, F935): the dynamic
    /// height's ceiling as a share of its normal value (never below the floor).
    pub thermal_share: Option<f32>,
    #[cfg(target_os = "macos")]
    metalfx: Option<crate::settings::MetalFx>,
    image: Option<Handle<Image>>,
    display: Option<Entity>,
}

impl RenderScale {
    /// A new cap from the Video screen, applied on the next frame.
    pub fn set_height(&mut self, height: RenderHeight) {
        if self.height != height {
            self.height = height;
            self.screen = UVec2::ZERO;
            self.dynamic = auto_dynamic(height);
        }
    }

    /// The height rendered now: under `Auto` the dynamic rows (the ceiling
    /// while held, with `GRID_DYNAMIC_RES=0` or before the desktop window is
    /// known: 720 rows with the mobile preset, else native).
    pub fn effective(&self) -> RenderHeight {
        match (&self.dynamic, self.height) {
            (Some(d), RenderHeight::Auto) if !self.hold && d.rows > 0 => RenderHeight::Rows(d.rows),
            (_, RenderHeight::Auto) if crate::mobile::enabled() => {
                RenderHeight::Rows(crate::mobile::RENDER_ROWS)
            }
            (_, RenderHeight::Auto) => RenderHeight::Native,
            _ => self.height,
        }
    }
}

/// The `Auto` range for a window `rows` high at `scale_factor`: with the
/// mobile preset 480-720 rows (owner, 2026-10-22); on the desktop native
/// down to half of it, rounded up to [`UP_ROWS`] (owner, 2026-10-26), with
/// the ceiling at most [`HIDPI_CEILING_ROWS`] on a high-DPI window (F642).
/// Native is the default on other desktops; `Auto` is chosen on the Video
/// screen.
pub fn auto_range(rows: u32, scale_factor: f32) -> (u32, u32) {
    if crate::mobile::enabled() {
        (crate::mobile::DYNAMIC_FLOOR_ROWS, crate::mobile::RENDER_ROWS)
    } else {
        let ceiling = if scale_factor > 1. { rows.min(HIDPI_CEILING_ROWS) } else { rows };
        let floor = (ceiling / 2).div_ceil(UP_ROWS) * UP_ROWS;
        if cfg!(target_os = "macos") && scale_factor > 1. {
            // Keep at least 1512x945 on a 16:10 Retina display. Small
            // windows stay native. Very tall displays can still start at 2:1.
            (RETINA_FLOOR_ROWS.min(rows), ceiling.max(rows.div_ceil(2)))
        } else {
            (floor, ceiling)
        }
    }
}

/// The dynamic height for `Auto`, unless `GRID_DYNAMIC_RES=0`.
fn auto_dynamic(height: RenderHeight) -> Option<Dynamic> {
    let off = crate::dev::var("GRID_DYNAMIC_RES").is_ok_and(|v| v == "0");
    // The desktop range waits for the window size (`adjust_height`).
    let (floor, ceiling) = if crate::mobile::enabled() { auto_range(0, 1.) } else { (0, 0) };
    (height == RenderHeight::Auto && !off).then(|| Dynamic::new(floor, ceiling))
}

/// Window camera that shows the scaled image.
#[derive(Component)]
struct DisplayCamera;

#[derive(Component)]
struct DisplayImage;

const DISPLAY_SHADER: Handle<Shader> = uuid_handle!("5b0f7e2c-8d4a-4c61-9a3e-71f2c0d84b19");

/// The scaled 3D image shown opaque (F835): its colour replaces the
/// window, and its alpha is ignored. Scene passes may leave any alpha in the
/// image, e.g. the source-coverage objects' saved ZERO/ZERO separate alpha
/// (`foundation_backing.rs`, docs/STATIC_OBJECT_MATERIALS.md); the original
/// presents its back buffer without blending, so an alpha-blended display
/// let the window clear colour through those pixels, also through smoke.
#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
#[bind_group_data(bool)]
pub struct SceneDisplay {
    #[texture(0)]
    #[sampler(1)]
    image: Handle<Image>,
    sharpen: bool,
}

impl From<&SceneDisplay> for bool {
    fn from(display: &SceneDisplay) -> Self {
        display.sharpen
    }
}

impl UiMaterial for SceneDisplay {
    fn fragment_shader() -> ShaderRef {
        DISPLAY_SHADER.into()
    }
    fn specialize(descriptor: &mut RenderPipelineDescriptor, key: UiMaterialKey<Self>) {
        if key.bind_group_data && let Some(fragment) = &mut descriptor.fragment {
            fragment.shader_defs.push("DRIG_TEMPORAL_SHARPEN".into());
        }
        for target in descriptor.fragment.iter_mut().flat_map(|f| f.targets.iter_mut().flatten()) {
            target.blend = None;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn apply(
    mut commands: Commands,
    mut scale: ResMut<RenderScale>,
    window: Query<&Window, With<PrimaryWindow>>,
    viewer: Query<Entity, With<crate::ViewerCamera>>,
    mut images: ResMut<Assets<Image>>,
    shown: Query<&MaterialNode<SceneDisplay>, With<DisplayImage>>,
    mut displays: ResMut<Assets<SceneDisplay>>,
    touch: Option<Res<crate::touch_controls::Mobile>>,
    mut ui_scale: ResMut<UiScale>,
    #[cfg(target_os = "macos")] previous: Query<(Option<&crate::spatial::Spatial>, Has<bevy::anti_alias::taa::TemporalAntiAliasing>)>,
) {
    let (Some(w), Some(camera)) = (window.iter().next(), viewer.iter().next()) else {
        return;
    };
    let screen = UVec2::new(w.physical_width(), w.physical_height());
    let factor_changed = scale.scale_factor != w.scale_factor();
    if factor_changed {
        scale.scale_factor = w.scale_factor();
    }
    // Set the initial extent before the first target allocation. Waiting for
    // Last would render one native frame and then start at the HiDPI ceiling.
    #[cfg(target_os = "macos")]
    if screen.y != 0 && !scale.hold && !crate::mobile::enabled()
        && (screen != scale.screen || factor_changed)
        && let Some(dynamic) = &mut scale.dynamic
    {
        dynamic.start_window(screen.y, w.scale_factor());
    }
    let wanted = scaled_size(screen, scale.effective());
    if !factor_changed && screen == scale.screen && wanted.unwrap_or(screen) == scale.render {
        return;
    }
    scale.screen = screen;
    let Some(size) = wanted else {
        // Native: the 3D camera draws to the window as before.
        if scale.image.take().is_some() {
            commands.entity(camera).insert(RenderTarget::default());
            #[cfg(target_os = "macos")]
            commands.entity(camera).remove::<crate::spatial::Spatial>();
            if let Some(display) = scale.display.take() {
                commands.entity(display).despawn();
            }
        }
        scale.render = screen;
        if touch.is_none() {
            ui_scale.0 = 1.;
        }
        println!(
            "render_scale height={:?} render={}x{} screen={}x{} mode=native",
            scale.effective(), screen.x, screen.y, screen.x, screen.y
        );
        return;
    };
    let image = images.add(Image::new_target_texture(
        size.x,
        size.y,
        TextureFormat::Rgba8UnormSrgb,
        None,
    ));
    commands
        .entity(camera)
        .insert(RenderTarget::Image(image.clone().into()));
    #[cfg(target_os = "macos")]
    if scale.metalfx.map_or(w.scale_factor() > 1., |mode| mode != crate::settings::MetalFx::Off) {
        let (old, taa) = previous.get(camera).unwrap_or_default();
        let temporal = scale.metalfx == Some(crate::settings::MetalFx::Temporal);
        if temporal && taa {
            println!("metalfx temporal=disabled reason=existing_taa using=spatial");
        }
        commands.entity(camera).insert(crate::spatial::Spatial::new(
            image.clone(), screen, &mut images, old, temporal && !taa,
        ));
    } else {
        commands.entity(camera).remove::<crate::spatial::Spatial>();
    }
    match scale.display {
        Some(_) => {
            for node in &shown {
                if let Some(mut display) = displays.get_mut(&node.0) {
                    display.image = image.clone();
                    display.sharpen = false;
                }
            }
        }
        None => {
            let display = commands
                .spawn((
                    DisplayCamera,
                    Camera2d,
                    Camera {
                        order: 1,
                        ..default()
                    },
                    Msaa::Off,
                    // The UI is drawn here, at the window's resolution (F556).
                    IsDefaultUiCamera,
                ))
                .id();
            commands.spawn((
                DisplayImage,
                Node {
                    position_type: PositionType::Absolute,
                    width: percent(100.),
                    height: percent(100.),
                    ..default()
                },
                MaterialNode(displays.add(SceneDisplay { image: image.clone(), sharpen: false })),
                GlobalZIndex(i32::MIN),
                UiTargetCamera(display),
            ));
            scale.display = Some(display);
        }
    }
    // Only the dedicated UI camera may skip its final full-screen copy.
    // Re-evaluate the opt-in on resize, including moves between monitors.
    #[cfg(target_os = "macos")]
    if let Some(display) = scale.display {
        if spatial_display(scale.metalfx, w.scale_factor())
            && crate::dev::var("GRID_METAL_DIRECT_DISPLAY").as_deref() != Ok("0")
        {
            commands.entity(display).insert(bevy::render::camera::DirectDisplay);
        } else {
            commands.entity(display).remove::<bevy::render::camera::DirectDisplay>();
        }
    }
    scale.image = Some(image);
    scale.render = size;
    // The UI is on the window camera, as when native.
    if touch.is_none() {
        ui_scale.0 = 1.;
    }
    println!(
        "render_scale height={:?} render={}x{} screen={}x{} mode=upscaled-image hud=window",
        scale.effective(), size.x, size.y, screen.x, screen.y
    );
}

/// Marks UI roots moved from the 3D camera to the window camera.
#[derive(Component)]
struct OnWindow;

/// With the scaled image shown, UI roots aimed at the 3D camera are drawn by
/// the window camera instead, so the HUD, menus and touch zones keep the
/// screen's full resolution (F556); back again when native.
fn ui_on_window(
    mut commands: Commands,
    scale: Res<RenderScale>,
    viewer: Query<Entity, With<crate::ViewerCamera>>,
    mut roots: Query<(Entity, &mut UiTargetCamera, Has<OnWindow>), Without<DisplayImage>>,
) {
    let Some(viewer) = viewer.iter().next() else {
        return;
    };
    let (mut to_window, mut back) = (0, 0);
    for (entity, mut target, moved) in &mut roots {
        match scale.display {
            Some(display) if target.0 == viewer => {
                target.0 = display;
                commands.entity(entity).insert(OnWindow);
                to_window += 1;
            }
            None if moved => {
                target.0 = viewer;
                commands.entity(entity).remove::<OnWindow>();
                back += 1;
            }
            _ => {}
        }
    }
    if to_window + back > 0 {
        println!("render_scale ui_roots to_window={to_window} back_to_view={back}");
    }
}

/// Simulation time of this frame, ms: the fixed-step loop (the driving
/// ticks), which a lower resolution cannot speed up. F556 used the whole main
/// schedule, which on the phone is about as long as the frame (pipelined
/// rendering), so the height never dropped (F559).
#[derive(Resource, Default)]
struct Work {
    started: Option<std::time::Instant>,
    ms: f32,
}

fn work_start(mut work: ResMut<Work>) {
    work.started = Some(std::time::Instant::now());
}

fn work_end(mut work: ResMut<Work>) {
    if let Some(t) = work.started.take() {
        work.ms += t.elapsed().as_secs_f32() * 1000.;
    }
}

fn adjust_height(mut scale: ResMut<RenderScale>, mut work: ResMut<Work>, time: Res<Time<Real>>) {
    let work_ms = std::mem::take(&mut work.ms);
    if scale.height != RenderHeight::Auto || scale.hold || scale.screen.y == 0 {
        return;
    }
    let scale_factor = scale.scale_factor;
    let (floor, ceiling) = auto_range(scale.screen.y, scale_factor);
    let ceiling = match scale.thermal_share {
        Some(share) => ((ceiling as f32 * share) as u32).max(floor),
        None => ceiling,
    };
    let Some(d) = scale.dynamic.as_mut() else {
        return;
    };
    if d.set_range(floor, ceiling) {
        println!(
            "render_dynamic version=5 event=range floor={floor} ceiling={ceiling} scale_factor={scale_factor}"
        );
    }
    let from = d.rows;
    let wait_ms = crate::frame_split::last_acquire_ms();
    if let Some(reason) = d.update(time.delta_secs() * 1000., work_ms, wait_ms, ceiling) {
        println!(
            "render_dynamic version=5 rows={} from={from} reason={reason} frame_ms={:.1} work_ms={:.1} probe_gain_ms={:.2} pixel_gain_ms={:.2} floor={} ceiling={ceiling} busy_ms={:.2}",
            d.rows, d.frame_ms, d.work_ms, d.gain.0, d.gain.1, d.floor, d.busy_ms
        );
    }
}

#[cfg(target_os = "macos")]
fn spatial_display(mode: Option<crate::settings::MetalFx>, scale: f32) -> bool {
    mode.map_or(scale > 1., |mode| mode == crate::settings::MetalFx::Spatial)
}

#[cfg(target_os = "macos")]
fn present_spatial(
    viewer: Query<&crate::spatial::Spatial, With<crate::ViewerCamera>>,
    shown: Query<&MaterialNode<SceneDisplay>, With<DisplayImage>>,
    mut displays: ResMut<Assets<SceneDisplay>>,
) {
    let Ok(spatial) = viewer.single() else { return };
    let (image, sharpen) = spatial.presentation();
    for node in &shown {
        if displays.get(&node.0).is_some_and(|d| &d.image != image || d.sharpen != sharpen)
            && let Some(mut display) = displays.get_mut(&node.0)
        {
            display.image = image.clone();
            display.sharpen = sharpen;
        }
    }
}

/// Windowed runs only (offscreen captures keep their own image target).
pub fn install(app: &mut App, profile: &crate::settings::Settings) {
    let height = profile.video_render_height();
    #[cfg(target_os = "macos")]
    {
        app.add_plugins(bevy::render::extract_component::ExtractComponentPlugin::<
            bevy::render::camera::DirectDisplay,
        >::default());
        crate::spatial::install(app);
        app.add_systems(PostUpdate, (crate::spatial::prepare_camera, present_spatial)
            .after(apply).before(bevy::ui::UiSystems::Prepare));
    }
    let dynamic = auto_dynamic(height);
    if let Some(d) = &dynamic {
        println!(
            "render_dynamic version=5 event=install floor={} ceiling={} target_ms={TARGET_MS:.2} late_ms={LATE_MS} on_time_ms={ON_TIME_MS} down_rows={DOWN_ROWS}..{MAX_DOWN_SHARE}/{DOWN_SECONDS}s hidpi_ceiling={HIDPI_CEILING_ROWS} hitch_ms={HITCH_MS} up_rows={UP_ROWS}/{UP_SECONDS}s block_s={BLOCK_SECONDS} cpu_share={CPU_SHARE} cpu_ms={CPU_MS} probe_s={PROBE_SECONDS} gpu_share={GPU_SHARE} near_ms={NEAR_MS:.1}..{NEAR_SHARE} hold_s={HOLD_SECONDS} display_bound=near_ms+on_time_ms",
            d.floor, d.rows
        );
    }
    app.add_plugins(UiMaterialPlugin::<SceneDisplay>::default());
    let shader = Shader::from_wgsl(include_str!("scene_display.wgsl"), "grid_scene_display.wgsl");
    let _ = app.world_mut().resource_mut::<Assets<Shader>>().insert(DISPLAY_SHADER.id(), shader);
    app.insert_resource(RenderScale {
        height,
        screen: UVec2::ZERO,
        scale_factor: 1.,
        render: UVec2::ZERO,
        dynamic,
        hold: false,
        thermal_share: None,
        #[cfg(target_os = "macos")]
        metalfx: profile.metalfx,
        image: None,
        display: None,
    })
    .init_resource::<Work>()
    .add_systems(
        RunFixedMainLoop,
        (
            work_start.in_set(RunFixedMainLoopSystems::BeforeFixedMainLoop),
            work_end.in_set(RunFixedMainLoopSystems::AfterFixedMainLoop),
        ),
    )
    .add_systems(Last, adjust_height)
    .add_systems(
        PostUpdate,
        (apply, ui_on_window)
            .chain()
            .before(bevy::ui::UiSystems::Prepare),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "macos")]
    #[test]
    fn direct_display_follows_the_spatial_policy() {
        use crate::settings::MetalFx;
        assert!(!spatial_display(None, 1.));
        assert!(spatial_display(None, 2.));
        assert!(spatial_display(Some(MetalFx::Spatial), 1.));
        assert!(!spatial_display(Some(MetalFx::Temporal), 2.));
        assert!(!spatial_display(Some(MetalFx::Off), 2.));
    }

    #[test]
    fn parse_native_and_rows() {
        assert_eq!(RenderHeight::parse("native"), Ok(RenderHeight::Native));
        assert_eq!(RenderHeight::parse("NATIVE"), Ok(RenderHeight::Native));
        assert_eq!(RenderHeight::parse("1080"), Ok(RenderHeight::Rows(1080)));
        assert_eq!(RenderHeight::parse("Auto"), Ok(RenderHeight::Auto));
        for bad in ["0", "100", "5000", "full", "-1080"] {
            assert!(RenderHeight::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn video_options_parse() {
        use bevy::window::PresentMode;
        assert_eq!(present_mode("FIFO"), Ok(PresentMode::Fifo));
        assert_eq!(present_mode("auto_no_vsync"), Ok(PresentMode::AutoNoVsync));
        assert!(present_mode("mailbox").is_err());
        assert_eq!(refresh_hz("system"), Ok(None));
        assert_eq!(refresh_hz("120"), Ok(Some(120.)));
        assert!(refresh_hz("10").is_err() && refresh_hz("fast").is_err());
        assert_eq!(frame_latency("1").map(|n| n.get()), Ok(1));
        assert!(frame_latency("0").is_err() && frame_latency("4").is_err());
    }

    #[test]
    fn pace_keeps_a_fixed_schedule() {
        use std::time::{Duration, Instant};
        let ms = Duration::from_millis;
        let t0 = Instant::now();
        let period = ms(16);
        // First frame: no sleep, the next is due a period later.
        assert_eq!(pace(t0, None, period), (ms(0), t0 + ms(16)));
        // Early: sleep to the due time.
        assert_eq!(pace(t0 + ms(10), Some(t0 + ms(16)), period), (ms(6), t0 + ms(32)));
        // A little late: no sleep, and the next stays on the schedule.
        assert_eq!(pace(t0 + ms(36), Some(t0 + ms(32)), period), (ms(0), t0 + ms(48)));
        // More than a period late: the schedule restarts from now.
        assert_eq!(pace(t0 + ms(70), Some(t0 + ms(48)), period), (ms(0), t0 + ms(86)));
    }

    /// Feeds `seconds` of frames of `frame_ms` with `work_ms` of main work.
    fn run(d: &mut Dynamic, seconds: f32, frame_ms: f32, work_ms: f32) -> Vec<u32> {
        run_with(d, seconds, |_| frame_ms, work_ms)
    }

    /// Frames whose time depends on the rows rendered.
    fn run_with(d: &mut Dynamic, seconds: f32, frame: impl Fn(u32) -> f32, work_ms: f32) -> Vec<u32> {
        run_with_ceiling(d, seconds, frame, work_ms, 720)
    }

    fn run_with_ceiling(
        d: &mut Dynamic,
        seconds: f32,
        frame: impl Fn(u32) -> f32,
        work_ms: f32,
        ceiling: u32,
    ) -> Vec<u32> {
        let mut seen = Vec::new();
        let mut t = 0.;
        while t < seconds * 1000. {
            let ms = frame(d.rows);
            t += ms;
            let from = d.rows;
            if d.update(ms, work_ms, 0., ceiling).is_some() && d.rows != from {
                seen.push(d.rows);
            }
        }
        seen
    }

    /// A frame bound by the pixel count: `ms` at 720 rows.
    fn pixel_bound(ms: f32) -> impl Fn(u32) -> f32 {
        move |rows| ms * (rows as f32 / 720.).powi(2)
    }

    #[test]
    fn dynamic_height_drops_fast_when_late_and_rises_slowly() {
        let mut d = Dynamic::new(480, 720);
        // Warm-up: no change in the first seconds.
        assert!(run_with(&mut d, 2.5, pixel_bound(45.), 5.).is_empty());
        // Frames bound by the pixel count (45 ms at 720 rows): a quarter of
        // the height in whole 24-row units (168 rows), then to the floor;
        // each step gains what it should.
        let down = run_with(&mut d, 6., pixel_bound(45.), 5.);
        assert_eq!(down, vec![552, 480]);
        // On time: up 24 rows every 3 s, but not back to 552 (late 1 s ago)
        // until its block ends.
        assert_eq!(run(&mut d, 10., 16.7, 5.), vec![504, 528]);
        // Then up 24 rows every 3 s to the ceiling.
        let later = run(&mut d, 60., 16.7, 5.);
        assert!(later.windows(2).all(|w| w[1] == w[0] + 24), "{later:?}");
        assert_eq!(later.last(), Some(&720));
    }

    #[test]
    fn dynamic_height_ignores_a_main_thread_bound_frame() {
        let mut d = Dynamic::new(480, 720);
        // A tyre pile: 40 ms frames, 35 ms of them simulation.
        assert!(run(&mut d, 10., 40., 35.).is_empty());
        assert_eq!(d.rows, 720);
        // The hold is reported every 10 s of late frames (log only).
        let reports = (0..250).filter(|_| d.update(40., 35., 0., 720) == Some("cpu_bound")).count();
        assert_eq!(reports, 1);
        assert_eq!(d.rows, 720);
        // Late with a light simulation and pixel-bound frames: the height
        // drops.
        assert_eq!(run_with(&mut d, 2., pixel_bound(30.), 4.), vec![552]);
        // Loading hitches are ignored too.
        assert!(run(&mut d, 10., 500., 1.).is_empty());
        // A lower ceiling (the Video screen) applies at once.
        assert_eq!(d.update(16.7, 1., 0., 504), Some("ceiling"));
        assert_eq!(d.rows, 504);
    }

    /// F571: the phone's race (36-41 ms frames, a light fixed step) went
    /// 720 -> 480 rows and stayed there, although the rows hardly changed the
    /// frame. A step that does not help returns to the ceiling and holds.
    #[test]
    fn dynamic_height_returns_when_a_step_does_not_help() {
        let mut d = Dynamic::new(480, 720);
        assert!(run(&mut d, 2.9, 37., 1.5).is_empty());
        // CPU-bound: 37 ms whatever the rows. One probe, then back.
        assert_eq!(run(&mut d, 2., 37., 1.5), vec![552, 720]);
        assert!(d.gain.0.abs() < 0.5 && d.gain.1 > 4.5, "{:?}", d.gain);
        // Held at the ceiling for HOLD_SECONDS, then one more probe.
        assert!(run(&mut d, 58., 37., 1.5).is_empty());
        assert_eq!(run(&mut d, 4., 37., 1.5), vec![552, 720]);
        // Mostly CPU-bound (a quarter of the frame scales with the pixels):
        // still back.
        let mostly_cpu = |rows: u32| 28. + 9. * (rows as f32 / 720.).powi(2);
        assert!(run_with(&mut d, 57., mostly_cpu, 1.5).is_empty());
        assert_eq!(run_with(&mut d, 4., mostly_cpu, 1.5), vec![552, 720]);
        assert_eq!(d.rows, 720);
    }

    /// F573: desktop Auto runs from native down to half of it; at full speed
    /// it stays native.
    #[test]
    fn desktop_auto_range_starts_native_and_stays_there_on_time() {
        let (floor, ceiling) = (684u32.div_ceil(UP_ROWS) * UP_ROWS, 1369);
        assert_eq!((floor, ceiling), (696, 1369));
        let mut d = Dynamic::new(0, 0);
        assert!(d.set_range(floor, ceiling));
        assert!(!d.set_range(floor, ceiling));
        assert_eq!(d.rows, 1369);
        // 7 ms frames for a minute: no change, and native means no image.
        assert!(run_with_ceiling(&mut d, 60., |_| 7., 1., 1369).is_empty());
        assert_eq!(d.rows, 1369);
        assert_eq!(scaled_size(UVec2::new(2560, 1369), RenderHeight::Rows(d.rows)), None);
        // Pixel-bound late frames step down to the floor and not below.
        let frame = |rows: u32| 80. * (rows as f32 / 1369.).powi(2);
        let down = run_with_ceiling(&mut d, 30., frame, 1., 1369);
        assert_eq!(down.last(), Some(&floor), "{down:?}");
        // A resized window starts again at its native height.
        assert!(d.set_range(540, 1080));
        assert_eq!(d.rows, 1080);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn retina_starts_at_half_and_respects_the_floor() {
        let mut d = Dynamic::new(0, 0);
        d.start_window(1890, 2.);
        assert_eq!(
            scaled_size(UVec2::new(3024, 1890), RenderHeight::Rows(d.rows)),
            Some(UVec2::new(1512, 945))
        );
        assert_eq!(d.floor, d.rows);
        assert!(!d.set_range(945, 1440));
        run_with_ceiling(&mut d, 8., |_| 12., 1., 1440);
        assert!(d.rows > 945);
        d.start_window(1890, 2.);
        run_with_ceiling(&mut d, 8., pixel_bound(25.), 1., 1440);
        assert_eq!(d.rows, 945);
        d.start_window(2160, 2.);
        assert_eq!(d.rows, 1080);
        run_with_ceiling(&mut d, 8., pixel_bound(35.), 1., 1440);
        assert_eq!(d.rows, 945);
        d.start_window(1080, 2.);
        assert_eq!(d.rows, 945);
        d.start_window(800, 2.);
        assert_eq!((d.rows, d.floor, d.ceiling), (800, 800, 800));
        d.start_window(1080, 1.);
        assert_eq!(d.rows, 1080);
    }

    /// F642: a Retina MacBook (3024 × 1890, scale factor 2) rendered 1890
    /// rows under Auto; a high-DPI window now tops out at 1440.
    #[test]
    fn dynamic_height_hidpi_range() {
        assert_eq!(auto_range(1890, 1.), (960, 1890));
        if cfg!(target_os = "macos") {
            assert_eq!(auto_range(1890, 2.), (945, 1440));
            assert_eq!(auto_range(1080, 1.5), (945, 1080));
            assert_eq!(auto_range(3384, 2.), (945, 1692));
        } else {
            assert_eq!(auto_range(1890, 2.), (720, 1440));
            assert_eq!(auto_range(1080, 1.5), (552, 1080));
        }
        assert_eq!(
            scaled_size(UVec2::new(3024, 1890), RenderHeight::Rows(1440)),
            Some(UVec2::new(2304, 1440))
        );
    }

    /// F642: 48-row steps were 2.5 % of the pixels at 1890 rows. A step now
    /// aims at an on-time pixel-bound frame, at most a quarter of the height.
    #[test]
    fn dynamic_height_steps_by_the_frame_time() {
        let mut d = Dynamic::new(0, 0);
        d.set_range(720, 1440);
        assert!(run_with_ceiling(&mut d, 2.9, |_| 7., 1., 1440).is_empty());
        // Dense smoke: 68 ms at 1440 rows, bound by the pixels.
        let frame = |rows: u32| 68. * (rows as f32 / 1440.).powi(2);
        let down = run_with_ceiling(&mut d, 5., frame, 2., 1440);
        assert_eq!(down, vec![1080, 816, 720]);
        // Slightly late at the ceiling: still the smallest step.
        let mut d = Dynamic::new(480, 720);
        let down = run_with(&mut d, 6., pixel_bound(19.), 1.);
        assert_eq!(down.first(), Some(&672), "{down:?}");
        // Frames of 100-250 ms count; longer ones are hitches.
        let mut d = Dynamic::new(480, 720);
        assert_eq!(run(&mut d, 8., 120., 1.).first(), Some(&552));
        let mut d = Dynamic::new(480, 720);
        assert!(run(&mut d, 10., 300., 1.).is_empty());
    }

    /// F642: as smoke thickened, a probe measured −46 ms against 2 ms
    /// expected and went back to native. A frame slower by more than the
    /// expected gain is inconclusive: the step stays.
    #[test]
    fn dynamic_height_keeps_a_step_when_the_scene_gets_slower() {
        let mut d = Dynamic::new(480, 720);
        assert!(run(&mut d, 2.9, 30., 1.).is_empty());
        let mut reasons = Vec::new();
        let mut t = 0.;
        while t < 3000. {
            // 30 ms frames until the first step, then a heavier scene: 60 ms
            // at 540 rows, still bound by the pixels.
            let ms = if d.rows == 720 { 30. } else { 60. * (d.rows as f32 / 540.).powi(2) };
            t += ms;
            if let Some(reason) = d.update(ms, 1., 0., 720) {
                reasons.push((reason, d.rows));
            }
        }
        assert_eq!(reasons.first(), Some(&("late", 552)), "{reasons:?}");
        assert!(reasons.iter().all(|(r, _)| *r != "ineffective"), "{reasons:?}");
        // The next step, to the floor, gained what the pixels promised.
        assert_eq!(d.rows, 480, "{reasons:?}");
        assert!(d.gain.0 > GPU_SHARE * d.gain.1, "{:?}", d.gain);
    }

    /// The owner's MacBook M4 (F885, build f8b67a22): frames at the refresh
    /// period's edge. 25-33 ms at 1440 rows, 19.8 at 1056, 18.5 at 984,
    /// 17.5 below. The probe 1056 -> 984 gained 1.27 ms against 2.61 and
    /// went back to the 1440 ceiling for 60 s of 30-44 fps.
    fn mac_frame(rows: u32, n: u32) -> f32 {
        match rows {
            1300.. => if n.is_multiple_of(2) { 25. } else { 33. },
            1057..1300 => 21.,
            1056 => 19.8,
            984..1056 => 18.5,
            _ => 17.5,
        }
    }

    /// Feeds `seconds` of [`mac_frame`]; returns each change and the seconds
    /// spent late at 1440 rows.
    fn run_mac(d: &mut Dynamic, seconds: f32) -> (Vec<(&'static str, u32)>, f32) {
        let (mut seen, mut late_at_top, mut t, mut n) = (Vec::new(), 0., 0., 0);
        while t < seconds * 1000. {
            let ms = mac_frame(d.rows, n);
            (t, n) = (t + ms, n + 1);
            if d.rows == 1440 && d.frame_ms > LATE_MS {
                late_at_top += ms / 1000.;
            }
            if let Some(reason) = d.update(ms, 4.5, 0., 1440) {
                seen.push((reason, d.rows));
            }
        }
        (seen, late_at_top)
    }

    /// The Mac's probe again, from the state it was judged in: frames just
    /// above the refresh period are not judged, so the step stays; and if a
    /// hold does put the height back where frames run late, it comes down
    /// within seconds instead of holding there.
    #[test]
    fn dynamic_height_does_not_hold_where_frames_run_late() {
        let mut d = Dynamic::new(0, 0);
        d.set_range(720, 1440);
        run_mac(&mut d, 3.);
        // The probe 1056 -> 984 from 19.8 ms frames, judged a second later.
        d.rows = 984;
        d.recent_ms = 19.8;
        d.frame_ms = 19.8;
        d.probe = Some((1056, 984, 19.8));
        d.since_change = 0.;
        let (judged, _) = run_mac(&mut d, 1.1);
        assert!((d.gain.0 - 1.27).abs() < 0.05 && (d.gain.1 - 2.61).abs() < 0.05, "{:?}", d.gain);
        assert!(judged.is_empty(), "{judged:?}");
        assert_eq!(d.rows, 984);
        let (seen, late_at_top) = run_mac(&mut d, 60.);
        assert!(seen.iter().all(|(r, _)| *r != "ineffective"), "{seen:?}");
        assert_eq!(late_at_top, 0., "{seen:?}");
        assert!(d.rows <= 984, "{seen:?}");

        // The hold the old controller took: back at 1440 after the probe of
        // 984 at 17.5 ms. 1440 runs 25-33 ms, more than the probe's whole
        // gain slower: back to 984 within a few seconds, 1440 blocked.
        let mut d = Dynamic::new(0, 0);
        d.set_range(720, 1440);
        run_mac(&mut d, 3.);
        d.rows = 1440;
        d.recent_ms = 17.5;
        d.frame_ms = 17.5;
        d.held = HOLD_SECONDS;
        d.verify = Some((984, 17.5, 2.61));
        d.since_change = 0.;
        let (seen, late_at_top) = run_mac(&mut d, 60.);
        assert_eq!(seen.first(), Some(&("verify_late", 984)), "{seen:?}");
        assert!(late_at_top < 2., "{late_at_top} s late at 1440: {seen:?}");
        assert_eq!(d.held, 0.);
        assert!(d.rows <= 984, "{seen:?}");

        // A whole race from the ceiling never sits late at 1440.
        let mut d = Dynamic::new(0, 0);
        d.set_range(720, 1440);
        let (seen, late_at_top) = run_mac(&mut d, 120.);
        assert!(late_at_top < 4., "{late_at_top} s late at 1440: {seen:?}");
        assert!(seen.iter().all(|(r, _)| *r != "ineffective"), "{seen:?}");
    }

    /// Feeds `seconds` of frames from `frame(rows, n)` = (frame ms, swap-chain
    /// wait ms) with 4.5 ms of main work; returns each change with its time.
    fn run_waits(
        d: &mut Dynamic,
        seconds: f32,
        frame: impl Fn(u32, u32) -> (f32, f32),
    ) -> Vec<(f32, &'static str, u32)> {
        let (mut seen, mut t, mut n) = (Vec::new(), 0., 0);
        while t < seconds * 1000. {
            let (ms, wait) = frame(d.rows, n);
            (t, n) = (t + ms, n + 1);
            if let Some(reason) = d.update(ms, 4.5, wait, 1440) {
                seen.push((t / 1000., reason, d.rows));
            }
        }
        seen
    }

    fn mac_range() -> Dynamic {
        let mut d = Dynamic::new(0, 0);
        d.set_range(720, 1440);
        d
    }

    /// Frames that only waited for the display keep the height (F981).
    #[test]
    fn dynamic_height_holds_when_frames_only_wait_for_the_display() {
        // The Mac's countdown (F929/F932): every eighth frame missed the 120 Hz
        // refresh (25 ms, the rest 16.67: 17.7 ms on average, inside the hold
        // band) with 4.5 ms of CPU and the rest waiting. F932 stepped down here.
        let mut d = mac_range();
        let seen = run_waits(&mut d, 60., |_, n| {
            let ms = if n.is_multiple_of(8) { 25. } else { TARGET_MS };
            (ms, ms - 4.5)
        });
        assert!(seen.is_empty() && d.rows == 1440, "{seen:?}");

        // The Mac at vsync (F981): every third frame a refresh late, 19.4 ms on
        // average (late before this rule) with 6 ms of render work and the rest
        // waiting for a drawable, whatever the height.
        let mac_vsync = |_: u32, n: u32| {
            let ms = if n.is_multiple_of(3) { 25. } else { TARGET_MS };
            (ms, ms - 6.)
        };
        let mut d = mac_range();
        let seen = run_waits(&mut d, 60., mac_vsync);
        assert!(seen.is_empty() && d.rows == 1440, "{seen:?}");
        assert!(d.frame_ms > LATE_MS && d.frame_ms <= NEAR_MS, "{}", d.frame_ms);
        assert!(d.busy_ms < 6.5, "{}", d.busy_ms);

        // The same frame times without the wait (the frame's own work): late.
        let mut d = mac_range();
        let seen = run_waits(&mut d, 10., |rows, n| (mac_vsync(rows, n).0, 0.3));
        assert_eq!(seen.first().map(|c| c.1), Some("late"), "{seen:?}");

        // On-time frames at a 60 Hz refresh wait for vsync most of the frame:
        // not late, and the height stays at the ceiling.
        let mut d = mac_range();
        let seen = run_waits(&mut d, 60., |_, n| {
            let ms = TARGET_MS + if n.is_multiple_of(2) { 0.3 } else { -0.3 };
            (ms, ms - 3.)
        });
        assert!(seen.is_empty() && d.rows == 1440, "{seen:?}");
    }

    /// A GPU-bound frame waits for a drawable too (Metal, F929): beyond a
    /// missed refresh ([`NEAR_MS`]) the frame is late, wait or not. GPU time
    /// 30 ms at 1440 rows, following the pixels; 4.5 ms of CPU.
    #[test]
    fn dynamic_height_steps_down_when_the_gpu_holds_the_drawable() {
        let mut d = mac_range();
        let seen = run_waits(&mut d, 30., |rows, _| {
            let ms = (30. * (rows as f32 / 1440.).powi(2)).max(TARGET_MS);
            (ms, ms - 4.5)
        });
        let (t, reason, rows) = seen[0];
        assert!(reason == "late" && rows <= 1104 && t < WARM_SECONDS + 1.5, "{seen:?}");
        assert!(seen.iter().all(|(_, r, _)| *r != "ineffective"), "{seen:?}");
        assert!((1080..=1104).contains(&d.rows), "{seen:?}");
    }

    /// Owner Mac traces of v0.1.1 (F1111): frames paced to 60 on 120 Hz
    /// (the pacing sleep counts as busy time, the drawable wait is near 0)
    /// with a single 100-200 ms frame every few seconds. Smoothed, a hitch
    /// held the frame time late for more than [`LATE_FRAMES`] and stepped
    /// down; read over the window, the height stays. Steady late frames
    /// still step down.
    #[test]
    fn dynamic_height_ignores_isolated_hitches() {
        let paced = |hitch: f32, every: u32, run: u32| {
            move |_: u32, n: u32| if n % every >= every - run { (hitch, 0.) } else { (TARGET_MS, 0.) }
        };
        let mut d = mac_range();
        let seen = run_waits(&mut d, 60., paced(150., 180, 1));
        assert!(seen.is_empty() && d.rows == 1440, "{seen:?}");
        // Two hitches in a row, too.
        let mut d = mac_range();
        let seen = run_waits(&mut d, 60., paced(120., 180, 2));
        assert!(seen.is_empty() && d.rows == 1440, "{seen:?}");
        // Steady 20 ms frames: late.
        let mut d = mac_range();
        let seen = run_waits(&mut d, 10., |_, _| (20., 0.));
        assert_eq!(seen.first().map(|c| c.1), Some("late"), "{seen:?}");
    }

    #[test]
    fn caps_height_keeps_aspect_and_never_upscales() {
        let rows = RenderHeight::Rows(1080);
        // Xiaomi 13 Ultra WQHD+ landscape.
        assert_eq!(
            scaled_size(UVec2::new(3200, 1440), rows),
            Some(UVec2::new(2400, 1080))
        );
        // Already at or below the cap: straight to the window.
        assert_eq!(scaled_size(UVec2::new(2400, 1080), rows), None);
        assert_eq!(scaled_size(UVec2::new(1280, 800), rows), None);
        assert_eq!(
            scaled_size(UVec2::new(3200, 1440), RenderHeight::Native),
            None
        );
        assert_eq!(scaled_size(UVec2::ZERO, rows), None);
        // Odd ratios round to the nearest column.
        assert_eq!(
            scaled_size(UVec2::new(3088, 1440), RenderHeight::Rows(720)),
            Some(UVec2::new(1544, 720))
        );
        assert_eq!(
            scaled_size(UVec2::new(2001, 1000), RenderHeight::Rows(500)),
            Some(UVec2::new(1001, 500))
        );
    }
}
