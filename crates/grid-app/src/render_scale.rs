//! Render-height cap (`[video] render_height`, docs/SETTINGS.md): the 3D
//! view renders into an image of at most that many rows, and a second camera
//! stretches it over the window. Independently authored; GRID's PC renderer
//! always renders at the window size. On a phone, above Full HD costs GPU
//! time without a visible gain (owner, 2026-10-18); the mobile preset (Android
//! default, `mobile.rs`) renders between half the screen's rows and 720 rows
//! (owner, 2026-12-22: as on the Mac, not below half the screen). The Display
//! page shows the key as two lines (owner, 2027-01-01): "Dynamic resolution"
//! is `auto`, "Render resolution" a share of the window's rows. The window
//! camera draws the HUD at display resolution. How the image is stretched is
//! [`Upscaler`].
use bevy::asset::uuid_handle;
use bevy::camera::RenderTarget;
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, RenderPipelineDescriptor, TextureFormat};
use bevy::render::renderer::RenderAdapter;
use bevy::shader::ShaderRef;
use bevy::ui_render::prelude::{MaterialNode, UiMaterial, UiMaterialKey, UiMaterialPlugin};
use bevy::window::PrimaryWindow;

/// Marks an originally single-sampled SMAA camera borrowing MSAA for
/// Spatial. Crowd selection must retain its existing single-sample assets.
#[derive(Component)]
pub(crate) struct SpatialCoverage;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RenderHeight {
    Native,
    /// A fixed row count.
    Rows(u32),
    /// Percent of the window's rows, from [`LEAST_SHARE`] to below 100
    /// ([`Self::share`]).
    Share(u32),
    /// Dynamic, driven by the frame time ([`Dynamic`], F556/F559): with the
    /// mobile preset between half the screen's rows and
    /// `mobile::RENDER_ROWS`, on the desktop between half the window height
    /// and native (F573, [`auto_range`]).
    Auto,
}

/// "Render resolution" never goes below half the window's rows, as the
/// dynamic height does not (owner, 2026-12-22).
pub const LEAST_SHARE: u32 = 50;
/// The line's step, percent.
pub const SHARE_STEP: u32 = 5;

impl RenderHeight {
    pub fn parse(value: &str) -> Result<Self, String> {
        if value.eq_ignore_ascii_case("native") {
            return Ok(Self::Native);
        }
        if value.eq_ignore_ascii_case("auto") {
            return Ok(Self::Auto);
        }
        let number = |text: &str| text.trim().parse::<u32>().ok();
        let height = match value.strip_suffix('%') {
            Some(share) => number(share).filter(|n| (LEAST_SHARE..=100).contains(n)).map(Self::share),
            None => number(value).filter(|n| (240..=4320).contains(n)).map(Self::Rows),
        };
        height.ok_or_else(|| "`render_height` needs auto, native, 50%..100% or 240..4320 rows".into())
    }

    /// The settings-file value [`Self::parse`] reads back.
    pub fn key(self) -> String {
        match self {
            Self::Native => "native".into(),
            Self::Rows(rows) => rows.to_string(),
            Self::Share(share) => format!("{share}%"),
            Self::Auto => "auto".into(),
        }
    }

    /// `percent` of the window's rows; all of them draw straight to it.
    pub fn share(percent: u32) -> Self {
        if percent >= 100 { Self::Native } else { Self::Share(percent.max(LEAST_SHARE)) }
    }

    /// The rows drawn in a window `window` rows high; `None` for `Auto`.
    pub fn rows(self, window: u32) -> Option<u32> {
        match self {
            Self::Native => Some(window),
            Self::Rows(rows) => Some(rows.min(window)),
            Self::Share(share) => Some((window * share).div_ceil(100)),
            Self::Auto => None,
        }
    }

    /// Percent of a window `window` rows high (0: not known yet), at least
    /// [`LEAST_SHARE`].
    pub fn percent(self, window: u32) -> u32 {
        match self {
            Self::Share(share) => share,
            Self::Rows(rows) if window > 0 => (rows * 100 / window).clamp(LEAST_SHARE, 100),
            _ => 100,
        }
    }

    /// The next share on the "Render resolution" line, which ends at
    /// [`LEAST_SHARE`] and 100.
    pub fn step(self, window: u32, up: bool) -> Self {
        let now = self.percent(window);
        Self::share(if up {
            (now / SHARE_STEP + 1) * SHARE_STEP
        } else {
            (now.div_ceil(SHARE_STEP) - 1) * SHARE_STEP
        })
    }

    /// Dynamic everywhere but on Windows, which draws every row (owner,
    /// 2027-01-01). A Mac's built-in display is high-DPI, where `Auto` starts
    /// at half the physical height, subject to the 945-row minimum; Linux
    /// starts at the window's rows, and a phone at half the screen's.
    pub fn platform_default() -> Self {
        if Self::draws_all_rows() { Self::Native } else { Self::Auto }
    }

    /// What "Render resolution" is until the player sets it: 100 % on
    /// Windows, 50 % elsewhere (owner, 2027-01-01).
    pub fn platform_fixed() -> Self {
        Self::share(if Self::draws_all_rows() { 100 } else { LEAST_SHARE })
    }

    fn draws_all_rows() -> bool {
        cfg!(windows) && !crate::mobile::enabled()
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
    let rows = height.rows(physical.y)?;
    if physical.x == 0 || physical.y == 0 || rows >= physical.y {
        return None;
    }
    let width = (u64::from(physical.x) * u64::from(rows) + u64::from(physical.y) / 2)
        / u64::from(physical.y);
    Some(aligned(UVec2::new(width.max(1) as u32, rows), align()))
}

/// `GRID_RENDER_ALIGN=N` (issue 102, a test switch for tile-based GPUs): the
/// render width and height in whole multiples of N pixels, the nearest ones
/// (1160x540 is 1168x544 at 16 and 1152x544 at 32). 0 or unset: unchanged.
fn align() -> u32 {
    static ALIGN: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *ALIGN.get_or_init(|| {
        crate::dev::var("GRID_RENDER_ALIGN").ok().and_then(|v| v.parse().ok()).unwrap_or(0)
    })
}

/// Largest output in rows whose garages are drawn at twice its size (row 901).
const SUPERSAMPLED_ROWS: u32 = 1080;
/// GPU time of a garage frame above which that stops, ms: 100 frames a second
/// with a reserve.
const SUPERSAMPLED_GPU_MS: f32 = 9.;
/// It stops only where the GPU holds the frame up, by this share of the frame:
/// under a display's limit a GPU slows its clock down and seems slow.
const SUPERSAMPLED_GPU_SHARE: f32 = 0.8;
/// By the frame time where the GPU's is unknown, ms: below 50 FPS.
const SUPERSAMPLED_FRAME_MS: f32 = 20.;
/// The first seconds of a garage load textures and build pipelines.
const SUPERSAMPLED_SETTLE_SECONDS: f32 = 2.;
/// This many slow seconds in a row end it.
const SUPERSAMPLED_SLOW_SECONDS: u32 = 3;

/// A garage's still letters show steps at low resolution. Its frame is light,
/// so it is drawn at twice the output's size and averaged two by two.
fn supersampled_size(screen: UVec2) -> Option<UVec2> {
    (screen.x > 0 && (1..=SUPERSAMPLED_ROWS).contains(&screen.y)).then_some(screen * 2)
}

/// Whether a garage frame is too slow to be drawn at twice the size.
fn too_slow_to_supersample(gpu_ms: f32, frame_ms: f32) -> bool {
    if gpu_ms > 0. {
        gpu_ms > SUPERSAMPLED_GPU_MS && gpu_ms > SUPERSAMPLED_GPU_SHARE * frame_ms
    } else {
        frame_ms > SUPERSAMPLED_FRAME_MS
    }
}

/// Set for the rest of the run once a garage was too slow.
static TOO_SLOW: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// `GRID_SUPERSAMPLE=0|1` (developer builds): never, or without the time limit.
fn supersample_switch() -> Option<bool> {
    static SWITCH: std::sync::OnceLock<Option<bool>> = std::sync::OnceLock::new();
    *SWITCH.get_or_init(|| crate::dev::var("GRID_SUPERSAMPLE").ok().map(|v| v != "0"))
}

/// Windows and Linux only: phones keep their frame time, macOS has MetalFX.
fn may_supersample() -> bool {
    cfg!(any(windows, target_os = "linux"))
        && !crate::mobile::enabled()
        && supersample_switch()
            .unwrap_or_else(|| !TOO_SLOW.load(std::sync::atomic::Ordering::Relaxed))
}

/// Watches a garage drawn at twice the size: slow seconds in a row end it.
#[derive(Default)]
struct Watch {
    settled: f32,
    told: bool,
    slow: u32,
    seconds: f32,
    gpu_ms: f32,
    frames: u32,
}

impl Watch {
    /// Adds a frame; the GPU's and the frame's mean of the last second once
    /// they were slow often enough.
    fn frame(&mut self, dt: f32, gpu_ms: f32) -> Option<(f32, f32)> {
        self.settled += dt;
        if self.settled < SUPERSAMPLED_SETTLE_SECONDS {
            return None;
        }
        self.seconds += dt;
        self.gpu_ms += gpu_ms;
        self.frames += 1;
        if self.seconds < 1. {
            return None;
        }
        let n = self.frames as f32;
        let mean = (self.gpu_ms / n, self.seconds * 1000. / n);
        let slow = if too_slow_to_supersample(mean.0, mean.1) { self.slow + 1 } else { 0 };
        if !self.told {
            println!("render_scale supersampling=on gpu_ms={:.1} frame_ms={:.1}", mean.0, mean.1);
        }
        *self = Watch { settled: self.settled, told: true, slow, ..Watch::default() };
        (slow >= SUPERSAMPLED_SLOW_SECONDS).then_some(mean)
    }
}

fn watch_supersampling(
    mut watch: Local<Watch>,
    scale: Res<RenderScale>,
    time: Res<Time<Real>>,
    fade: Option<Res<crate::transition::Fade>>,
    warmup: Option<Res<crate::pipeline_warmup::Warmup>>,
) {
    let covered = fade.is_some_and(|f| f.loading) || warmup.is_some_and(|w| !w.ready());
    let watched = scale.supersampled && supersample_switch().is_none();
    crate::frame_split::watch_gpu(watched || scale.needs_gpu_time());
    if !watched || covered {
        *watch = Watch::default();
        return;
    }
    if let Some((gpu_ms, frame_ms)) =
        watch.frame(time.delta_secs(), crate::frame_split::last_gpu_ns() as f32 / 1e6)
    {
        TOO_SLOW.store(true, std::sync::atomic::Ordering::Relaxed);
        println!("render_scale supersampling=off gpu_ms={gpu_ms:.1} frame_ms={frame_ms:.1}");
    }
}

fn aligned(size: UVec2, align: u32) -> UVec2 {
    if align <= 1 {
        return size;
    }
    let round = |v: u32| ((v + align / 2) / align * align).max(align);
    UVec2::new(round(size.x), round(size.y))
}

/// Dynamic render height (`render_height = auto`, F556/F559): between `floor`
/// and the ceiling, driven by the frame time against
/// 60 FPS, or against [`Self::with_target`]'s rate (the mobile preset's
/// `mobile::TARGET_FPS`): the late, on-time, near and simulation limits below
/// are for 60 FPS and scale with the target. Lowered at most every [`DOWN_SECONDS`] while frames run late and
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
/// A hold also ends when the held height runs late but faster than the
/// probe's start by more than [`GPU_SHARE`] of its expected gain: the scene
/// changed, so the probe says nothing about it (a phone's race start at 72 ms
/// held 720 rows for a minute of 38 ms frames, 26 FPS where 540 rows gave 30).
/// A frame that got slower by more than the expected gain is taken back like
/// a step that did not help (issue 102: a phone's step under the pipeline
/// warm-up measured −32 ms and stayed at the floor). If the scene got heavier
/// instead (F642: −46 ms against 2 ms as smoke thickened), the hold's check
/// finds the held height slower than the probed one and steps down again.
///
/// The controller pauses while the pipeline warm-up or a loading cover is up
/// ([`Dynamic::pause`]): a covered frame neither shows the rows nor measures
/// the scene. Where the GPU's frame time is known ([`Dynamic::set_gpu_ms`]),
/// a frame whose GPU work is below [`GPU_BOUND_SHARE`] of its busy time is not
/// bound by the pixels, and the height holds as for a simulation-bound frame.
///
/// Between [`ON_TIME_MS`] and [`LATE_MS`] the height holds. Frames up to
/// [`NEAR_MS`] that would be on time without their swap-chain wait (the
/// smoothed frame time minus the acquire wait at most [`ON_TIME_MS`]) are
/// not late either: they waited for the display, which a lower height does
/// not change (the owner's Mac traces of F981: GPU 2 ms, acquire 9-11
/// ms, "late" moves at 17.6-18.4 ms between 1224 and 1440 rows). F932
/// counted such waits as GPU time inside the band; that rule is gone.
///
/// A phone's controller ([`Self::starting_low`]; owner, 2027-01-01) has one
/// rule instead: it starts at the floor, rises only while the target is
/// held, and steps down whenever frames run late, whatever made them late.
/// Its races are bound by the main thread for long stretches, and the rules
/// above would leave it at the height where it found them.
#[derive(Debug, Clone, PartialEq)]
pub struct Dynamic {
    pub floor: u32,
    /// The highest height ([`Self::set_range`]); 0 until the window is known.
    pub ceiling: u32,
    pub rows: u32,
    /// The frame time to hold, ms ([`TARGET_MS`] unless [`Self::with_target`]).
    pub target_ms: f32,
    /// [`Self::starting_low`].
    low: bool,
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
    /// During a hold: the probe it follows (F885).
    verify: Option<FailedProbe>,
    /// Consecutive late frames (the smoothed time has settled).
    late_frames: u32,
    /// Smoothed GPU time of a frame, ms; 0 where it is not measured.
    gpu_ms: f32,
    /// A phone held below 60 FPS by the player's own limit: the smoothed time
    /// of the processor's part of a frame, ms ([`Self::set_limit`]).
    limit_work_ms: Option<f32>,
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

/// A step down that did not help: the frame time it started from, the probed
/// height, its frame time and the expected gain, ms.
#[derive(Debug, Clone, Copy, PartialEq)]
struct FailedProbe {
    before_ms: f32,
    rows: u32,
    ms: f32,
    expected: f32,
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
/// The Mac's `Auto` ceiling on a high-DPI window (scale factor above 1):
/// 1440 rows (2K) upscaled instead of a 4K-class native height (owner,
/// 2026-10-29, F642: a Retina MacBook rendered 3024x1890).
pub const HIDPI_CEILING_ROWS: u32 = 1440;
const RETINA_FLOOR_ROWS: u32 = 945;
pub const DOWN_SECONDS: f32 = 0.5;
pub const UP_SECONDS: f32 = 3.;
pub const BLOCK_SECONDS: f32 = 15.;
/// A limit of the player's is always reached, so there the rows rise only
/// while the processor's and the GPU's part of a frame would take at most this
/// share of its time after the step. AUTHORED.
pub const SPARE_SHARE: f32 = 0.8;
/// Under such a limit late frames lower the rows only while the GPU takes more
/// than this share of a frame. On the Mali-G68 at Donington all ten steps down
/// were the processor's (24 to 29 ms, the GPU 16 to 20), and 540 to 720 rows
/// ran at the same 39 FPS. AUTHORED.
pub const GPU_LATE_SHARE: f32 = 0.9;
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
/// Below this share of the busy frame time the GPU is not what makes a frame
/// late (issue 102: a phone's frame of 63 ms with 22 ms of GPU work).
pub const GPU_BOUND_SHARE: f32 = 0.5;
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
            target_ms: TARGET_MS,
            low: false,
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
            gpu_ms: 0.,
            limit_work_ms: None,
            gain: (0., 0.),
            frames: [0.; WINDOW],
            busy: [0.; WINDOW],
            filled: 0,
            at: 0,
        }
    }

    /// The newest frame's GPU time, ms (0: not measured); call before [`Self::update`].
    pub fn set_gpu_ms(&mut self, ms: f32) {
        if ms <= 0. {
            self.gpu_ms = 0.;
        } else if self.gpu_ms == 0. {
            self.gpu_ms = ms;
        } else {
            self.gpu_ms += (ms - self.gpu_ms) * SMOOTHING;
        }
    }

    /// A frame under the pipeline warm-up or a loading cover: no decision,
    /// and after it the warm-up period and the frame window start again.
    /// A probe that was running is taken back; returns whether one was.
    pub fn pause(&mut self) -> bool {
        let back = self.probe.take().map(|(from, _, _)| from).filter(|from| *from > self.rows);
        if let Some(from) = back {
            self.rows = from.min(self.ceiling);
        }
        self.warm = 0.;
        self.since_change = 0.;
        self.good_for = 0.;
        self.cpu_held = 0.;
        self.late_frames = 0;
        self.filled = 0;
        self.at = 0;
        back.is_some()
    }

    /// A frame under a loading cover. What comes after it is another scene, so
    /// a phone starts at the floor again, however high a menu took it;
    /// returns whether the rows changed.
    pub fn load(&mut self) -> bool {
        let back = self.pause();
        let high = self.low && self.rows > self.floor;
        if high {
            (self.rows, self.blocked) = (self.floor, None);
        }
        back || high
    }

    /// The same controller for frames of `target_ms` instead of 60 FPS.
    pub fn with_target(self, target_ms: f32) -> Self {
        Self { target_ms, frame_ms: target_ms, recent_ms: target_ms, busy_ms: target_ms, ..self }
    }

    /// The phone's controller: it starts at the floor and stays there unless
    /// the target is held.
    pub fn starting_low(self) -> Self {
        Self { low: true, rows: self.floor, ..self }
    }

    /// Another frame time to hold (a frame rate limit, a slower display).
    pub fn set_target(&mut self, target_ms: f32) {
        self.target_ms = target_ms;
    }

    /// A phone's target: the rate it holds and the last frame's own time on the
    /// processor, ms, under a limit below 60 that the player chose (owner,
    /// 2027-01-01, Q92), else 60 FPS.
    fn set_limit(&mut self, limit: Option<(f32, f32)>) {
        self.target_ms = 1000. / limit.map_or(crate::mobile::TARGET_FPS, |(hz, _)| hz);
        self.limit_work_ms = limit.map(|(_, work)| match self.limit_work_ms {
            Some(smooth) => smooth + (work - smooth) * SMOOTHING,
            None => work,
        });
    }

    /// Whether the frame has time for `next` rows.
    fn has_room(&self, next: u32) -> bool {
        let Some(work) = self.limit_work_ms else { return true };
        let most = SPARE_SHARE * self.target_ms;
        let pixels = (next as f32 / self.rows as f32).powi(2);
        work <= most && self.gpu_ms > 0. && self.gpu_ms * pixels <= most
    }

    /// A limit given for 60 FPS, at this target.
    fn at_target(&self, limit_ms: f32) -> f32 {
        limit_ms * (self.target_ms / TARGET_MS)
    }

    /// A new range (the desktop window changed size): start again at the
    /// ceiling, a phone at the floor. Returns whether it changed.
    pub fn set_range(&mut self, floor: u32, ceiling: u32) -> bool {
        if (floor.min(ceiling), ceiling) == (self.floor, self.ceiling) {
            return false;
        }
        let rows = match self.low {
            // Another ceiling alone (the thermal governor) is no new start.
            true if floor == self.floor => self.rows.clamp(floor, ceiling),
            true => floor.min(ceiling),
            false => ceiling,
        };
        *self = Self {
            rows,
            low: self.low,
            target_ms: self.target_ms,
            limit_work_ms: self.limit_work_ms,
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
        *self = Self::new(floor, ceiling).with_target(self.target_ms);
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
    /// take the target, in whole [`UP_ROWS`], within the step limits.
    fn step_down(&self) -> u32 {
        let wanted = self.rows as f32 * (self.target_ms / self.frame_ms).sqrt();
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
        let (late_ms, on_time_ms) = (self.at_target(LATE_MS), self.at_target(ON_TIME_MS));
        let (near_ms, cpu_ms) = (self.at_target(NEAR_MS), self.at_target(CPU_MS));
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
        if self.low {
            let frame = self.window_ms().0;
            self.late_frames = if frame > late_ms { self.late_frames + 1 } else { 0 };
            self.good_for = if frame < on_time_ms { self.good_for + dt } else { 0. };
            let rows_help = self.limit_work_ms.is_none()
                || self.gpu_ms <= 0.
                || self.gpu_ms > GPU_LATE_SHARE * self.target_ms;
            if self.late_frames >= LATE_FRAMES
                && rows_help
                && self.since_change >= DOWN_SECONDS
                && self.rows > self.floor
            {
                return Some(self.lower());
            }
            return self.rise(ceiling);
        }
        if let Some((from, to, before)) = self.probe {
            if self.since_change < PROBE_SECONDS {
                return None;
            }
            self.probe = None;
            let pixels = (to as f32 / from as f32).powi(2);
            // A synchronised display shows no frame below its period: the
            // step can gain at most how late the frame was.
            let expected = (before * (1. - pixels)).min((before - self.target_ms).max(0.));
            self.gain = (before - self.recent_ms, expected);
            // A faster step from frames just above the refresh period is
            // inconclusive: their mean counts missed refreshes, not the work
            // (F885). A slower one is taken back (issue 102); the hold's check
            // below steps down again if the scene got heavier.
            let inconclusive = before <= near_ms && self.gain.0 >= NEAR_SHARE * self.gain.1;
            let on_time = self.recent_ms <= late_ms;
            if !inconclusive && !on_time && self.gain.0 < GPU_SHARE * self.gain.1 {
                self.rows = from.min(ceiling);
                self.blocked = None;
                self.held = HOLD_SECONDS;
                self.verify = Some(FailedProbe {
                    before_ms: before,
                    rows: to,
                    ms: self.recent_ms,
                    expected,
                });
                self.since_change = 0.;
                self.good_for = 0.;
                return Some("ineffective");
            }
        }
        if self.held == 0. {
            self.verify = None;
        }
        if let Some(failed) = self.verify
            && self.since_change >= PROBE_SECONDS
            && self.recent_ms > late_ms
            && failed.before_ms - self.recent_ms > GPU_SHARE * failed.expected
        {
            // The held height is this much faster than when it was probed:
            // another scene, so probe again.
            self.held = 0.;
            self.verify = None;
        }
        if let Some(failed) = self.verify
            && self.since_change >= PROBE_SECONDS
            && self.recent_ms > late_ms
            && self.recent_ms - failed.ms > failed.expected
            && failed.rows < self.rows
        {
            // The held height runs later than the probed one by more than the
            // probe's whole pixel gain: the rows matter, so do not hold here.
            self.blocked = Some((self.rows, BLOCK_SECONDS));
            self.rows = failed.rows;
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
        let display_bound = frame <= near_ms && busy <= on_time_ms;
        let late = frame > late_ms && !display_bound;
        self.late_frames = if late { self.late_frames + 1 } else { 0 };
        let gpu_light = self.gpu_ms > 0. && self.gpu_ms < GPU_BOUND_SHARE * self.busy_ms;
        let cpu_bound =
            self.work_ms > CPU_SHARE * self.frame_ms || self.work_ms > cpu_ms || gpu_light;
        self.good_for = if frame < on_time_ms { self.good_for + dt } else { 0. };
        if self.late_frames >= LATE_FRAMES
            && !cpu_bound
            && self.held == 0.
            && self.since_change >= DOWN_SECONDS
            && self.rows > self.floor
        {
            self.probe = Some((self.rows, self.step_down(), self.recent_ms));
            return Some(self.lower());
        }
        self.cpu_held = if late && cpu_bound { self.cpu_held + dt } else { 0. };
        if self.cpu_held >= CPU_REPORT_SECONDS {
            self.cpu_held = 0.;
            return Some("cpu_bound");
        }
        self.rise(ceiling)
    }

    /// A step down from rows that ran late.
    fn lower(&mut self) -> &'static str {
        self.blocked = Some((self.rows, BLOCK_SECONDS));
        self.rows = self.step_down();
        self.since_change = 0.;
        self.good_for = 0.;
        "late"
    }

    /// A step up after [`UP_SECONDS`] on time.
    fn rise(&mut self, ceiling: u32) -> Option<&'static str> {
        let next = (self.rows + UP_ROWS).min(ceiling);
        if self.good_for >= UP_SECONDS
            && self.since_change >= UP_SECONDS
            && next > self.rows
            && !self.blocked.is_some_and(|(rows, _)| next >= rows)
            && self.has_room(next)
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
    /// The view is a garage drawn at twice the window's size.
    supersampled: bool,
    /// The dynamic height, while the setting is `Auto`.
    pub dynamic: Option<Dynamic>,
    /// The Performance test holds the setting (no dynamic height).
    pub hold: bool,
    /// The most rows while heat protection holds them down (thermal.rs), for
    /// the dynamic height and a fixed one.
    heat: Option<u32>,
    #[cfg(target_os = "macos")]
    metalfx: Option<crate::settings::MetalFx>,
    image: Option<Handle<Image>>,
    display: Option<Entity>,
    /// `GRID_UPSCALER`.
    upscaler: Upscaler,
    /// GSR 2 draws the image for the screen (temporal_upscale.rs).
    temporal: bool,
}

impl RenderScale {
    /// GSR 2 on or off from the Video screen, applied on the next frame. Only
    /// a phone has the choice.
    pub(crate) fn set_upscaler(&mut self, setting: crate::settings::PhoneUpscaler) {
        if crate::mobile::enabled() {
            self.set_temporal(crate::temporal_upscale::wanted(setting));
        }
    }

    pub(crate) fn set_temporal(&mut self, temporal: bool) {
        if self.temporal != temporal {
            self.temporal = temporal;
            self.screen = UVec2::ZERO;
        }
    }

    #[cfg(test)]
    pub(crate) fn at_rows(rows: u32) -> Self {
        Self {
            height: RenderHeight::Rows(rows),
            screen: UVec2::ZERO,
            scale_factor: 1.,
            render: UVec2::ZERO,
            supersampled: false,
            dynamic: None,
            hold: false,
            heat: None,
            #[cfg(target_os = "macos")]
            metalfx: Some(crate::settings::MetalFx::Off),
            image: None,
            display: None,
            upscaler: Upscaler::Bilinear,
            temporal: false,
        }
    }

    /// MetalFX from the Display page, applied on the next frame.
    #[cfg(target_os = "macos")]
    pub(crate) fn set_metalfx(&mut self, setting: Option<crate::settings::MetalFx>) {
        if self.metalfx != setting {
            self.metalfx = setting;
            self.screen = UVec2::ZERO;
        }
    }

    /// The dynamic height's range in this window; the thermal governor lowers
    /// its ceiling.
    fn range(&self, rows: u32, scale_factor: f32) -> (u32, u32) {
        let (floor, ceiling) = auto_range(rows, scale_factor);
        (floor, self.heat.map_or(ceiling, |heat| ceiling.min(heat).max(floor)))
    }

    /// The rows drawn now and those of heat protection's step
    /// ([`crate::thermal::SCALE_SHARE`]), which ends at the dynamic height's
    /// floor; `None` before the screen is known.
    pub fn cooler_rows(&self) -> Option<(u32, u32)> {
        let window = self.screen.y;
        let now = self.effective().rows(window).filter(|rows| *rows > 0)?;
        let floor = auto_range(window, self.scale_factor).0;
        let fewer = (now as f32 * crate::thermal::SCALE_SHARE) as u32 / UP_ROWS * UP_ROWS;
        Some((now, fewer.max(floor).min(now)))
    }

    /// At most this many rows from the next frame on, `None`: no such limit.
    pub fn set_heat(&mut self, rows: Option<u32>) {
        self.heat = rows;
    }

    /// The dynamic height of a PC holds its rows while the processor makes the
    /// frames late ([`GPU_BOUND_SHARE`]), which takes the GPU's time. A phone's
    /// ([`Dynamic::starting_low`]) asks only under a limit of the player's
    /// ([`Dynamic::has_room`]), and a Mac's markers cost more.
    fn needs_gpu_time(&self) -> bool {
        let pc = cfg!(any(windows, target_os = "linux"));
        let asks = |d: &Dynamic| if d.low { d.limit_work_ms.is_some() } else { pc };
        !self.hold && self.dynamic.as_ref().is_some_and(asks)
    }

    /// Every row of a window `rows` high is drawn now: by the player's choice,
    /// or because the dynamic height had no reason to go lower.
    fn draws_all(&self, rows: u32) -> bool {
        match self.effective() {
            RenderHeight::Native => true,
            RenderHeight::Rows(drawn) => self.height == RenderHeight::Auto && drawn >= rows,
            _ => false,
        }
    }

    pub fn rows(&self) -> Rows {
        let known = |rows: u32| Some(rows).filter(|rows| *rows > 0);
        Rows {
            window: known(self.screen.y),
            dynamic: self.dynamic.as_ref().filter(|_| !self.hold).and_then(|d| known(d.rows)),
        }
    }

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
        self.effective_on(self.screen.y)
    }

    /// The same for a window `window` rows high.
    fn effective_on(&self, window: u32) -> RenderHeight {
        let wanted = self.wanted();
        match self.heat.filter(|_| !self.hold) {
            Some(heat) if wanted.rows(window).is_some_and(|rows| rows > heat) => RenderHeight::Rows(heat),
            _ => wanted,
        }
    }

    fn wanted(&self) -> RenderHeight {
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
/// mobile preset [`mobile_range`]; on the desktop native
/// down to half of it, rounded up to [`UP_ROWS`] (owner, 2026-10-26), with
/// the ceiling at most [`HIDPI_CEILING_ROWS`] on a Mac's high-DPI window
/// (F642). Elsewhere a fast card draws every row, also on a scaled desktop
/// (`Auto` is the default on Linux; owner, 2027-01-01).
pub fn auto_range(rows: u32, scale_factor: f32) -> (u32, u32) {
    if crate::mobile::enabled() {
        mobile_range(rows)
    } else {
        let hidpi = cfg!(target_os = "macos") && scale_factor > 1.;
        let ceiling = if hidpi { rows.min(HIDPI_CEILING_ROWS) } else { rows };
        let floor = (ceiling / 2).div_ceil(UP_ROWS) * UP_ROWS;
        if hidpi {
            // Keep at least 1512x945 on a 16:10 Retina display. Small
            // windows stay native. Very tall displays can still start at 2:1.
            (RETINA_FLOOR_ROWS.min(rows), ceiling.max(rows.div_ceil(2)))
        } else {
            (floor, ceiling)
        }
    }
}

/// The mobile preset's range on a screen of `rows`: from half of them (owner,
/// 2026-12-22: 480 of 1080 rows looks too soft) to [`crate::mobile::RENDER_ROWS`],
/// or the screen if it has fewer. A 1440-row phone gets one height, 720. The
/// ceiling alone before the screen is known (`rows` 0).
fn mobile_range(rows: u32) -> (u32, u32) {
    let ceiling = crate::mobile::RENDER_ROWS;
    if rows == 0 {
        return (ceiling, ceiling);
    }
    let ceiling = ceiling.min(rows);
    (rows.div_ceil(2).min(ceiling), ceiling)
}

/// The dynamic height for `Auto`, unless `GRID_DYNAMIC_RES=0`.
fn auto_dynamic(height: RenderHeight) -> Option<Dynamic> {
    let off = crate::dev::var("GRID_DYNAMIC_RES").is_ok_and(|v| v == "0");
    // The desktop range waits for the window size (`adjust_height`).
    let (floor, ceiling) = if crate::mobile::enabled() { auto_range(0, 1.) } else { (0, 0) };
    let target_ms =
        if crate::mobile::enabled() { 1000. / crate::mobile::TARGET_FPS } else { TARGET_MS };
    (height == RenderHeight::Auto && !off).then(|| {
        let dynamic = Dynamic::new(floor, ceiling).with_target(target_ms);
        if crate::mobile::enabled() { dynamic.starting_low() } else { dynamic }
    })
}

/// The frame time the desktop's dynamic height holds: 60 FPS, or the rate of
/// a slower display or a lower frame rate limit. Frames that wait for those
/// are not late, and fewer rows would not show more of them.
fn desktop_target_ms(most_hz: Option<f32>) -> f32 {
    most_hz.map_or(TARGET_MS, |hz| (1000. / hz.max(1.)).max(TARGET_MS))
}

/// What the Display page shows beside its two resolution lines; `None` until
/// a frame was drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rows {
    pub window: Option<u32>,
    /// The dynamic height drawn now.
    pub dynamic: Option<u32>,
}

/// The window's rows, 0 until a frame was drawn: the Display page steps a
/// row count from the settings file to the nearest share of them.
static WINDOW_ROWS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

pub(crate) fn window_rows() -> u32 {
    WINDOW_ROWS.load(std::sync::atomic::Ordering::Relaxed)
}

/// Window camera that shows the scaled image.
#[derive(Component)]
struct DisplayCamera;

/// The node that shows the scene when it is drawn at another size than the window's.
#[derive(Component)]
#[require(crate::replay::StaysInReplay)]
pub(crate) struct DisplayImage;

/// How the scaled image is stretched over the window (`GRID_UPSCALER`,
/// default bilinear).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Upscaler {
    #[default]
    Bilinear,
    /// Snapdragon Game Super Resolution 1: one pass that also sharpens. It
    /// needs no motion vectors, only `textureGather` ([`Self::on_device`]).
    Gsr,
}

impl Upscaler {
    fn parse(value: &str) -> Result<Self, String> {
        match value.to_ascii_lowercase().as_str() {
            // GSR 2 replaces the image itself (temporal_upscale.rs).
            "bilinear" | "gsr2" => Ok(Self::Bilinear),
            "gsr" => Ok(Self::Gsr),
            _ => Err(format!("GRID_UPSCALER needs bilinear, gsr or gsr2, not {value:?}")),
        }
    }

    fn from_env() -> Self {
        match crate::dev::var("GRID_UPSCALER").map(|v| Self::parse(&v)) {
            Ok(Ok(upscaler)) => upscaler,
            Ok(Err(e)) => {
                eprintln!("{e}; using bilinear");
                Self::Bilinear
            }
            Err(_) => Self::Bilinear,
        }
    }

    /// Bilinear where the device cannot gather one colour channel, which
    /// takes shader model 5 (GSR 1 reads green that way).
    fn on_device(self, model: wgpu::ShaderModel) -> Self {
        if self == Self::Gsr && model != wgpu::ShaderModel::Sm5 {
            println!("render_scale upscaler=Gsr unsupported shader_model={model:?} using=Bilinear");
            return Self::Bilinear;
        }
        self
    }

    /// The filter of the pass that draws to the window.
    fn window_filter(self) -> Filter {
        match self {
            Self::Bilinear => Filter::Bilinear,
            Self::Gsr => Filter::Gsr,
        }
    }
}

const DISPLAY_SHADER: Handle<Shader> = uuid_handle!("5b0f7e2c-8d4a-4c61-9a3e-71f2c0d84b19");
const UPSCALE_SHADER: Handle<Shader> = uuid_handle!("0c6f1a52-7be3-4d0e-8f27-c41d95a6e3b8");

/// The filter of one [`SceneDisplay`] pass.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Filter {
    Bilinear,
    /// Bilinear with a bounded high-pass, after a temporal upscaler (macOS).
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    TemporalSharpen,
    /// The output of GSR 2, which holds square roots of the colours, with a
    /// high-pass that leaves out single pixels.
    Reconstructed,
    Gsr,
}

impl Filter {
    /// The definition that selects it in `scene_upscale.wgsl`.
    fn upscale_def(self) -> Option<&'static str> {
        match self {
            Self::Bilinear | Self::TemporalSharpen | Self::Reconstructed => None,
            Self::Gsr => Some("DRIG_UPSCALE_GSR"),
        }
    }
}

/// The scaled 3D image shown opaque (F835): its colour replaces the
/// window, and its alpha is ignored. Scene passes may leave any alpha in the
/// image, e.g. the source-coverage objects' saved ZERO/ZERO separate alpha
/// (`foundation_backing.rs`, docs/STATIC_OBJECT_MATERIALS.md); the original
/// presents its back buffer without blending, so an alpha-blended display
/// let the window clear colour through those pixels, also through smoke.
#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
#[bind_group_data(Filter)]
pub struct SceneDisplay {
    #[texture(0)]
    #[sampler(1)]
    pub(crate) image: Handle<Image>,
    pub(crate) filter: Filter,
}

impl From<&SceneDisplay> for Filter {
    fn from(display: &SceneDisplay) -> Self {
        display.filter
    }
}

impl UiMaterial for SceneDisplay {
    fn fragment_shader() -> ShaderRef {
        DISPLAY_SHADER.into()
    }
    fn specialize(descriptor: &mut RenderPipelineDescriptor, key: UiMaterialKey<Self>) {
        if let Some(def) = key.bind_group_data.upscale_def()
            && let Some(fragment) = &mut descriptor.fragment
        {
            fragment.shader = UPSCALE_SHADER;
            fragment.shader_defs.push(def.into());
        }
        if key.bind_group_data == Filter::TemporalSharpen
            && let Some(fragment) = &mut descriptor.fragment
        {
            fragment.shader_defs.push("DRIG_TEMPORAL_SHARPEN".into());
            if crate::dev::var("GRID_METALFX_SHARPEN").as_deref() != Ok("1") {
                fragment.shader_defs.push("DRIG_TEMPORAL_SOFT".into());
            }
        }
        if key.bind_group_data == Filter::Reconstructed
            && let Some(fragment) = &mut descriptor.fragment
        {
            fragment.shader_defs.push("DRIG_RECONSTRUCTED".into());
        }
        for target in descriptor.fragment.iter_mut().flat_map(|f| f.targets.iter_mut().flatten()) {
            target.blend = None;
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn apply(
    mut commands: Commands,
    mut scale: ResMut<RenderScale>,
    window: Query<&Window, With<PrimaryWindow>>,
    viewer: Query<(Entity, Has<bevy::anti_alias::smaa::Smaa>), With<crate::ViewerCamera>>,
    garage: Option<Res<crate::garage_world::GarageCamera>>,
    mut images: ResMut<Assets<Image>>,
    shown: Query<&MaterialNode<SceneDisplay>, With<DisplayImage>>,
    mut displays: ResMut<Assets<SceneDisplay>>,
    touch: Option<Res<crate::touch_controls::Mobile>>,
    mut ui_scale: ResMut<UiScale>,
    mut history: Query<&mut crate::temporal_upscale::History>,
    #[cfg(target_os = "macos")] previous: Query<(Option<&crate::spatial::Spatial>, Has<bevy::anti_alias::taa::TemporalAntiAliasing>)>,
) {
    let (Some(w), Some((camera, smooth))) = (window.iter().next(), viewer.iter().next()) else {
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
    // The same on a phone, whose range is known only with the screen.
    if screen.y != 0 && !scale.hold && crate::mobile::enabled() && screen != scale.screen {
        let (floor, ceiling) = scale.range(screen.y, w.scale_factor());
        if let Some(dynamic) = &mut scale.dynamic {
            dynamic.set_range(floor, ceiling);
        }
    }
    // A player who chose a lower height or no anti-aliasing keeps that.
    let double = (garage.is_some() && smooth && scale.draws_all(screen.y) && may_supersample())
        .then(|| supersampled_size(screen))
        .flatten();
    let wanted = double.or_else(|| scaled_size(screen, scale.effective_on(screen.y)));
    #[cfg(target_os = "macos")]
    if let Ok((Some(old), _)) = previous.get(camera)
        && old.temporal_failed()
    {
        // Keep this decision across dynamic resizes, without editing the saved
        // setting. Invalidate the target even when the size did not change.
        scale.metalfx = Some(crate::settings::MetalFx::Spatial);
        scale.screen = UVec2::ZERO;
        println!("metalfx temporal=disabled reason=unavailable using=spatial");
    }
    if !factor_changed && screen == scale.screen && wanted.unwrap_or(screen) == scale.render {
        return;
    }
    scale.screen = screen;
    WINDOW_ROWS.store(screen.y, std::sync::atomic::Ordering::Relaxed);
    scale.supersampled = double.is_some();
    if garage.is_some() {
        // Always present, so that the render world sees it end.
        commands.entity(camera).insert(crate::track_grade::Supersampled(if double.is_some() { 2 } else { 1 }));
    }
    let Some(size) = wanted else {
        // Native: the 3D camera draws to the window as before.
        if scale.image.take().is_some() {
            commands.entity(camera).insert(RenderTarget::default());
            if history.contains(camera) {
                commands.entity(camera).remove::<crate::temporal_upscale::Owned>();
            }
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
        .insert(RenderTarget::Image(bevy::camera::ImageRenderTarget {
            handle: image.clone(),
            // Positions in the view stay the window's (the mouse on the letters).
            scale_factor: if double.is_some() { 2. * w.scale_factor() } else { 1. },
        }));
    // The garage stays with the plain stretch: its people have no motion here.
    let temporal = scale.temporal && double.is_none() && garage.is_none();
    // Another height on the same screen: GSR 2 goes on with what it has.
    let kept = temporal && history.get_mut(camera).is_ok_and(|mut h| h.rescale(&image, screen));
    if temporal && !kept {
        let history = crate::temporal_upscale::History::new(image.clone(), screen, &mut images);
        commands.entity(camera).insert(history);
    } else if !temporal && history.contains(camera) {
        commands.entity(camera).remove::<crate::temporal_upscale::Owned>();
    }
    #[cfg(target_os = "macos")]
    if scale.metalfx != Some(crate::settings::MetalFx::Off) {
        let (old, taa) = previous.get(camera).unwrap_or_default();
        let temporal = scale.metalfx != Some(crate::settings::MetalFx::Spatial);
        if temporal && taa {
            println!("metalfx temporal=disabled reason=existing_taa using=spatial");
        }
        commands.entity(camera).insert(crate::spatial::Spatial::new(
            image.clone(), screen, &mut images, old, temporal && !taa,
        ));
    } else {
        commands.entity(camera).remove::<crate::spatial::Spatial>();
    }
    // Bilinear at exactly half the size is the average of two by two pixels.
    let filter = if double.is_some() { Filter::Bilinear } else { scale.upscaler.window_filter() };
    match scale.display {
        // The screen shows an output of GSR 2, which stays.
        Some(_) if kept => {}
        Some(_) => {
            for node in &shown {
                if let Some(mut display) = displays.get_mut(&node.0) {
                    display.image = image.clone();
                    display.filter = filter;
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
                MaterialNode(displays.add(SceneDisplay { image: image.clone(), filter })),
                GlobalZIndex(i32::MIN),
                UiTargetCamera(display),
            ));
            scale.display = Some(display);
        }
    }
    scale.image = Some(image);
    scale.render = size;
    // The UI is on the window camera, as when native.
    if touch.is_none() {
        ui_scale.0 = 1.;
    }
    println!(
        "render_scale height={:?} render={}x{} screen={}x{} mode={} hud=window upscaler={:?}",
        scale.effective(), size.x, size.y, screen.x, screen.y,
        if double.is_some() { "supersampled-garage" } else { "upscaled-image" }, scale.upscaler
    );
}

/// Falls back to bilinear before the first frame on a device without GSR's needs.
fn check_upscaler(mut scale: ResMut<RenderScale>, adapter: Option<Res<RenderAdapter>>) {
    if let Some(adapter) = adapter {
        scale.upscaler =
            scale.upscaler.on_device(adapter.get_downlevel_capabilities().shader_model);
    }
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

fn adjust_height(
    mut scale: ResMut<RenderScale>,
    mut work: ResMut<Work>,
    time: Res<Time<Real>>,
    fade: Option<Res<crate::transition::Fade>>,
    warmup: Option<Res<crate::pipeline_warmup::Warmup>>,
    pace: Option<Res<crate::refresh_pace::RefreshPace>>,
) {
    let work_ms = std::mem::take(&mut work.ms);
    // A garage at twice the size has its own watch ([`watch_supersampling`]).
    let loading = fade.is_some_and(|f| f.loading);
    // Frames at the resting rate are late on purpose (rest_pace.rs).
    let covered = warmup.is_some_and(|w| !w.ready())
        || scale.supersampled
        || pace.as_ref().is_some_and(|p| p.resting());
    if scale.height != RenderHeight::Auto || scale.hold || scale.screen.y == 0 {
        return;
    }
    let scale_factor = scale.scale_factor;
    let (floor, ceiling) = scale.range(scale.screen.y, scale_factor);
    let hot = scale.heat.is_some();
    let Some(d) = scale.dynamic.as_mut() else {
        return;
    };
    // A phone's rows rise at 60 FPS only, or under the player's own lower
    // limit with time to spare; not while heat protection holds them (Q92).
    if crate::mobile::enabled() {
        d.set_limit(pace.and_then(|p| p.phone_limit()).filter(|_| !hot));
    } else {
        d.set_target(desktop_target_ms(pace.and_then(|p| p.most_hz())));
    }
    if d.set_range(floor, ceiling) {
        println!(
            "render_dynamic version=5 event=range floor={floor} ceiling={ceiling} scale_factor={scale_factor}"
        );
    }
    let from = d.rows;
    if loading || covered {
        if if loading { d.load() } else { d.pause() } {
            let reason = if loading { "loading" } else { "covered" };
            println!("render_dynamic version=5 rows={} from={from} reason={reason}", d.rows);
        }
        return;
    }
    let wait_ms = crate::frame_split::last_acquire_ms();
    d.set_gpu_ms(crate::frame_split::last_gpu_ns() as f32 / 1e6);
    if let Some(reason) = d.update(time.delta_secs() * 1000., work_ms, wait_ms, ceiling) {
        println!(
            "render_dynamic version=5 rows={} from={from} reason={reason} frame_ms={:.1} work_ms={:.1} probe_gain_ms={:.2} pixel_gain_ms={:.2} floor={} ceiling={ceiling} busy_ms={:.2} gpu_ms={:.2} limit_work_ms={:.1}",
            d.rows, d.frame_ms, d.work_ms, d.gain.0, d.gain.1, d.floor, d.busy_ms, d.gpu_ms, d.limit_work_ms.unwrap_or(0.)
        );
    }
}

#[cfg(target_os = "macos")]
fn present_spatial(
    viewer: Query<&crate::spatial::Spatial, With<crate::ViewerCamera>>,
    shown: Query<&MaterialNode<SceneDisplay>, With<DisplayImage>>,
    mut displays: ResMut<Assets<SceneDisplay>>,
) {
    let Ok(spatial) = viewer.single() else { return };
    let (image, sharpen) = spatial.presentation();
    let filter = if sharpen { Filter::TemporalSharpen } else { Filter::Bilinear };
    for node in &shown {
        if displays.get(&node.0).is_some_and(|d| &d.image != image || d.filter != filter)
            && let Some(mut display) = displays.get_mut(&node.0)
        {
            display.image = image.clone();
            display.filter = filter;
        }
    }
}

/// Windowed runs only (offscreen captures keep their own image target).
pub fn install(app: &mut App, profile: &crate::settings::Settings) {
    let height = profile.video_render_height();
    #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
    crate::sky_filter::install(app);
    #[cfg(target_os = "macos")]
    {
        crate::spatial::install(app);
        app.add_systems(
            PostUpdate,
            (
                crate::spatial::select_draw_path.run_if(resource_exists::<crate::Driving>),
                crate::spatial::prepare_camera,
                present_spatial,
            ).after(apply).before(bevy::ui::UiSystems::Prepare),
        );
    }
    let dynamic = auto_dynamic(height);
    if let Some(d) = &dynamic {
        println!(
            "render_dynamic version=5 event=install floor={} ceiling={} target_ms={:.2} late_ms={:.1} on_time_ms={:.1} down_rows={DOWN_ROWS}..{MAX_DOWN_SHARE}/{DOWN_SECONDS}s hidpi_ceiling={HIDPI_CEILING_ROWS} hitch_ms={HITCH_MS} up_rows={UP_ROWS}/{UP_SECONDS}s block_s={BLOCK_SECONDS} cpu_share={CPU_SHARE} cpu_ms={:.1} probe_s={PROBE_SECONDS} gpu_share={GPU_SHARE} near_ms={:.1}..{NEAR_SHARE} hold_s={HOLD_SECONDS} display_bound=near_ms+on_time_ms",
            d.floor, d.ceiling, d.target_ms, d.at_target(LATE_MS), d.at_target(ON_TIME_MS),
            d.at_target(CPU_MS), d.at_target(NEAR_MS)
        );
    }
    app.add_plugins(UiMaterialPlugin::<SceneDisplay>::default());
    let shader = Shader::from_wgsl(include_str!("scene_display.wgsl"), "grid_scene_display.wgsl");
    let _ = app.world_mut().resource_mut::<Assets<Shader>>().insert(DISPLAY_SHADER.id(), shader);
    let shader = Shader::from_wgsl(include_str!("scene_upscale.wgsl"), "grid_scene_upscale.wgsl");
    let _ = app.world_mut().resource_mut::<Assets<Shader>>().insert(UPSCALE_SHADER.id(), shader);
    let upscaler = Upscaler::from_env();
    let temporal = crate::temporal_upscale::wanted(profile.upscaler);
    // A phone's player can turn it on in a race.
    if temporal || crate::mobile::enabled() {
        crate::temporal_upscale::install(app);
    }
    // MetalFX already returns a window-sized image.
    #[cfg(target_os = "macos")]
    let upscaler = if profile.metalfx == Some(crate::settings::MetalFx::Off) {
        upscaler
    } else {
        Upscaler::Bilinear
    };
    app.insert_resource(RenderScale {
        height,
        screen: UVec2::ZERO,
        scale_factor: 1.,
        render: UVec2::ZERO,
        supersampled: false,
        dynamic,
        hold: false,
        heat: None,
        #[cfg(target_os = "macos")]
        metalfx: profile.metalfx,
        image: None,
        display: None,
        upscaler,
        temporal,
    })
    .init_resource::<Work>()
    .add_systems(Startup, check_upscaler)
    .add_systems(
        RunFixedMainLoop,
        (
            work_start.in_set(RunFixedMainLoopSystems::BeforeFixedMainLoop),
            work_end.in_set(RunFixedMainLoopSystems::AfterFixedMainLoop),
        ),
    )
    .add_systems(Last, (adjust_height, watch_supersampling))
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

    /// Heat protection takes rows off a fixed height as off the dynamic one,
    /// never below the dynamic height's floor, and gives them back.
    #[test]
    fn heat_holds_the_rows_down_at_every_height() {
        let window = 1200;
        let floor = auto_range(window, 1.).0;
        for height in [RenderHeight::Native, RenderHeight::Share(75), RenderHeight::Rows(700)] {
            let mut scale = RenderScale { height, screen: UVec2::new(2670, window), ..RenderScale::at_rows(0) };
            let (now, then) = scale.cooler_rows().unwrap();
            assert_eq!(Some(now), height.rows(window));
            assert!(then < now && then >= floor && (then == floor || then >= now * 3 / 4), "{height:?} {now} {then}");
            scale.set_heat(Some(then));
            assert_eq!(scale.effective(), RenderHeight::Rows(then));
            // Known in the frame after a change of the setting too.
            scale.screen = UVec2::ZERO;
            assert_eq!(scale.effective_on(window), RenderHeight::Rows(then));
            scale.set_heat(None);
            assert_eq!(scale.effective(), height);
        }
        // Nothing to take at the floor; fewer rows by choice stay as they are.
        for rows in [floor, 300] {
            let screen = UVec2::new(2670, window);
            let scale = RenderScale { screen, ..RenderScale::at_rows(rows) };
            assert_eq!(scale.cooler_rows(), Some((rows, rows)));
        }
        let mut scale = RenderScale { height: RenderHeight::Auto, ..RenderScale::at_rows(0) };
        let (_, ceiling) = scale.range(window, 1.);
        scale.set_heat(Some(floor + 24));
        assert_eq!(scale.range(window, 1.), (floor, ceiling.min(floor + 24)));
        scale.set_heat(Some(floor));
        assert_eq!(scale.range(window, 1.), (floor, floor), "no row comes back while it is hot");
    }

    #[test]
    fn garages_are_drawn_at_twice_the_size_up_to_1080_rows() {
        assert_eq!(supersampled_size(UVec2::new(1280, 720)), Some(UVec2::new(2560, 1440)));
        assert_eq!(supersampled_size(UVec2::new(1920, 1080)), Some(UVec2::new(3840, 2160)));
        assert_eq!(supersampled_size(UVec2::new(2560, 1440)), None);
        assert_eq!(supersampled_size(UVec2::ZERO), None);
        // A slow display is no reason, and neither is a GPU that idles under it.
        assert!(!too_slow_to_supersample(4., 16.7) && !too_slow_to_supersample(11., 16.7));
        assert!(!too_slow_to_supersample(8., 8.3) && too_slow_to_supersample(12., 12.5));
        assert!(!too_slow_to_supersample(0., 16.7) && too_slow_to_supersample(0., 25.));
        // Slow while it loads: it stays. Slow for good: it ends after five seconds.
        let mut watch = Watch::default();
        assert!((0..45).all(|_| watch.frame(0.04, 38.).is_none()));
        assert!((0..600).all(|_| watch.frame(0.01, 6.).is_none()));
        let mut watch = Watch::default();
        let ends = (0..).find(|_| watch.frame(0.04, 38.).is_some()).unwrap();
        assert!((120..=130).contains(&ends), "{ends}");
    }

    #[test]
    fn parse_native_and_rows() {
        assert_eq!(RenderHeight::parse("native"), Ok(RenderHeight::Native));
        assert_eq!(RenderHeight::parse("NATIVE"), Ok(RenderHeight::Native));
        assert_eq!(RenderHeight::parse("1080"), Ok(RenderHeight::Rows(1080)));
        assert_eq!(RenderHeight::parse("Auto"), Ok(RenderHeight::Auto));
        assert_eq!(RenderHeight::parse("75%"), Ok(RenderHeight::Share(75)));
        assert_eq!(RenderHeight::parse("100%"), Ok(RenderHeight::Native));
        for bad in ["0", "100", "5000", "full", "-1080", "40%", "120%", "%"] {
            assert!(RenderHeight::parse(bad).is_err(), "{bad}");
        }
        for height in [RenderHeight::Native, RenderHeight::Rows(900), RenderHeight::Share(65), RenderHeight::Auto] {
            assert_eq!(RenderHeight::parse(&height.key()), Ok(height));
        }
    }

    #[test]
    fn a_share_of_the_rows_steps_and_sizes() {
        use RenderHeight::{Native, Rows, Share};
        let screen = UVec2::new(2400, 1080);
        assert_eq!(scaled_size(screen, Share(50)), scaled_size(screen, Rows(540)));
        assert_eq!(scaled_size(screen, Share(75)), Some(UVec2::new(1800, 810)));
        assert_eq!(Share(50).rows(1369), Some(685), "never below half");
        assert_eq!((Share(95).step(1080, true), Native.step(1080, true)), (Native, Native));
        assert_eq!((Native.step(1080, false), Share(55).step(1080, false), Share(50).step(1080, false)), (Share(95), Share(50), Share(50)));
        // A row count goes to the next share of this window, an odd share too.
        assert_eq!((Rows(720).step(1080, true), Rows(720).step(1080, false)), (Share(70), Share(65)));
        assert_eq!((Rows(1080).step(720, false), Rows(240).step(1080, true)), (Share(95), Share(55)));
        assert_eq!((Share(72).step(1080, true), Share(72).step(1080, false)), (Share(75), Share(70)));
        assert_eq!(Rows(720).step(0, false), Share(95), "before the window is known");
    }

    /// The phone's controller (owner, 2027-01-01): half the screen's rows
    /// until 60 FPS is held.
    fn phone() -> Dynamic {
        let mut d = Dynamic::new(720, 720).with_target(1000. / crate::mobile::TARGET_FPS).starting_low();
        assert!(d.set_range(540, 720));
        d
    }

    #[test]
    fn a_phone_rises_from_half_the_screen_only_at_60_fps() {
        assert_eq!(crate::mobile::TARGET_FPS, 60.);
        let mut d = phone();
        assert_eq!((d.rows, d.target_ms), (540, TARGET_MS));
        // 45 FPS and 55 FPS: it stays. 60: up to the ceiling.
        assert!(run(&mut d, 60., 22., 5.).is_empty());
        assert!(run(&mut d, 60., 18.1, 5.).is_empty());
        let up = run(&mut d, 60., 16.7, 5.);
        assert!(up.windows(2).all(|w| w[1] == (w[0] + UP_ROWS).min(720)) && up.last() == Some(&720), "{up:?}");
        // The thermal governor's ceiling and its end are no new start.
        assert!(d.set_range(540, 576) && d.rows == 576 && d.set_range(540, 720) && d.rows == 576);
    }

    /// The player's own 30, 40 or 45 FPS (owner, 2027-01-01): always reached, so
    /// the time to spare decides, and the rows do not climb into late frames.
    #[test]
    fn a_phone_rises_under_the_players_own_limit_while_there_is_time_to_spare() {
        // `gpu_ms`: at the floor, growing with the pixels.
        let rows = |hz: f32, work_ms: f32, gpu_ms: f32| {
            let mut d = phone();
            let period = 1000. / hz;
            for _ in 0..(90. * hz) as u32 {
                let gpu = gpu_ms * (d.rows as f32 / 540.).powi(2);
                d.set_limit(Some((hz, work_ms)));
                d.set_gpu_ms(gpu);
                let from = d.rows;
                let reason = d.update(period.max(work_ms).max(gpu), 5., 0., 720);
                assert!(reason.is_none_or(|r| r != "late"), "{hz} {work_ms} {gpu_ms}: late at {from}");
            }
            d.rows
        };
        for hz in [30., 40., 45.] {
            let most = SPARE_SHARE * 1000. / hz;
            assert_eq!(rows(hz, 0.5 * most, 0.5 * most), 720, "{hz}");
            assert_eq!(rows(hz, 1.05 * most, 0.3 * most), 540, "{hz}: the processor has no time");
            assert_eq!(rows(hz, 0.3 * most, 0.98 * most), 540, "{hz}: the GPU has no time");
            assert_eq!(rows(hz, 0.3 * most, 0.), 540, "{hz}: its time is not known");
            let between = rows(hz, 0.3 * most, 0.75 * most);
            assert!((564..720).contains(&between), "{hz}: {between}");
        }
        // A stretch that is late for the processor keeps the rows, one that is
        // late for the GPU lowers them, and so does one of an unknown cause.
        for (work_ms, gpu_ms, after) in [(28., 20., 720), (20., 24., 540), (28., 24., 540), (28., 0., 540)] {
            let mut d = phone();
            d.rows = 720;
            d.warm = WARM_SECONDS;
            for _ in 0..600 {
                d.set_limit(Some((40., work_ms)));
                d.set_gpu_ms(gpu_ms);
                d.update(28., 5., 0., 720);
            }
            assert_eq!(d.rows, after, "{work_ms} {gpu_ms}");
        }
        // Without the limit 40 FPS is late again.
        let mut d = phone();
        d.set_limit(Some((40., 5.)));
        d.rows = 720;
        d.set_limit(None);
        assert_eq!(d.target_ms, TARGET_MS);
        (0..600).for_each(|_| _ = d.update(25., 5., 0., 720));
        assert_eq!(d.rows, 540);
        // The GPU's time is measured only for this.
        let mut scale = RenderScale { height: RenderHeight::Auto, dynamic: Some(phone()), ..RenderScale::at_rows(0) };
        assert!(!scale.needs_gpu_time());
        scale.dynamic.as_mut().unwrap().set_limit(Some((40., 5.)));
        assert!(scale.needs_gpu_time());
    }

    /// Washington's main thread takes 26 to 27 ms on the phone. The rules for
    /// a computer hold the rows they find there, or go back to them.
    #[test]
    fn a_phone_goes_to_half_the_screen_whatever_makes_it_late() {
        let late = |gpu_ms: f32, work_ms: f32, wait_ms: f32| {
            let mut d = phone();
            d.rows = 720;
            for _ in 0..600 {
                d.set_gpu_ms(gpu_ms);
                let from = d.rows;
                let reason = d.update(27., work_ms, wait_ms, 720);
                assert!(d.rows <= from && reason.is_none_or(|r| r == "late"), "{reason:?} at {}", d.rows);
            }
            d.rows
        };
        // The simulation, the main thread beside it, a light GPU, a wait for the display.
        for (gpu_ms, work_ms, wait_ms) in [(0., 20., 0.), (0., 5., 0.), (8., 5., 0.), (8., 5., 14.)] {
            assert_eq!(late(gpu_ms, work_ms, wait_ms), 540);
        }
        // 50 FPS with the time spent on the display's refresh.
        let mut d = phone();
        d.rows = 720;
        (0..600).for_each(|_| _ = d.update(20., 5., 10., 720));
        assert_eq!(d.rows, 540);
        // Single hitches do not count, and a warm-up of pipelines keeps the rows.
        let mut d = phone();
        d.rows = 720;
        (0..1200).for_each(|n| _ = d.update(if n % 180 == 179 { 150. } else { 16.7 }, 5., 0., 720));
        assert!(d.rows == 720 && !d.pause() && d.rows == 720);
    }

    #[test]
    fn a_phone_starts_low_again_after_a_loading_cover() {
        // A menu at 60 FPS took it to the ceiling; then a race loads.
        let mut d = phone();
        run(&mut d, 60., 16.7, 5.);
        assert_eq!(d.rows, 720);
        assert!(d.load() && d.rows == 540 && !d.load());
        assert!(run(&mut d, 30., 27., 5.).is_empty() && d.rows == 540);
        // A computer keeps its height, and only takes a running step back.
        let mut d = Dynamic::new(540, 1080);
        assert!(!d.load() && d.rows == 1080);
        d.rows = 900;
        d.probe = Some((1080, 900, 25.));
        assert!(d.load() && d.rows == 1080);
    }

    #[test]
    fn a_frame_rate_limit_or_a_slow_display_is_not_late() {
        assert_eq!(desktop_target_ms(None), TARGET_MS);
        assert_eq!(desktop_target_ms(Some(144.)), TARGET_MS);
        assert_eq!(desktop_target_ms(Some(30.)), 1000. / 30.);
        let mut d = Dynamic::new(540, 1080);
        d.set_target(desktop_target_ms(Some(40.)));
        assert!(run_with_ceiling(&mut d, 60., |_| 25., 5., 1080).is_empty() && d.rows == 1080);
    }

    /// Row 901's garages keep their double size on Linux, where the dynamic
    /// height is the default since 2027-01-01.
    #[test]
    fn a_dynamic_height_at_every_row_counts_as_full_size() {
        let mut scale = RenderScale::at_rows(1080);
        assert!(!scale.draws_all(1080), "chosen as a row count");
        scale.height = RenderHeight::Native;
        assert!(scale.draws_all(1080));
        scale.height = RenderHeight::Share(75);
        assert!(!scale.draws_all(1080));
        scale.height = RenderHeight::Auto;
        if !crate::mobile::enabled() {
            scale.dynamic = Some(Dynamic::new(0, 0));
            assert!(scale.draws_all(1080), "before the first frame");
        }
        scale.dynamic = Some(Dynamic::new(540, 1080));
        assert!(scale.draws_all(1080));
        scale.dynamic.as_mut().unwrap().rows = 1032;
        assert!(!scale.draws_all(1080));
        // Its rows wait for the GPU's time on a PC, a phone's do not.
        assert_eq!(scale.needs_gpu_time(), cfg!(any(windows, target_os = "linux")));
        scale.dynamic = Some(phone());
        assert!(!scale.needs_gpu_time());
        assert!(!RenderScale::at_rows(1080).needs_gpu_time());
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

    /// The late frames of a rest (rest_pace.rs) take no rows away: the player
    /// comes back to the height they left. Late frames without a rest do.
    #[test]
    fn a_rest_keeps_the_rows() {
        use crate::refresh_pace::{Limit, Mode, RefreshPace};
        // Whether the rows left the ceiling over `seconds` of frames of `ms`.
        fn moved(app: &mut App, ms: u64, seconds: u64) -> bool {
            let mut moved = false;
            for _ in 0..seconds * 1000 / ms {
                let mut time = app.world_mut().resource_mut::<Time<Real>>();
                let now = time.last_update().unwrap_or_else(std::time::Instant::now);
                time.update_with_instant(now + std::time::Duration::from_millis(ms));
                app.update();
                let d = app.world().resource::<RenderScale>().dynamic.as_ref().unwrap();
                moved |= d.rows != d.ceiling;
            }
            moved
        }
        let race = || {
            let (floor, ceiling) = auto_range(1080, 1.);
            let mut app = App::new();
            app.insert_resource(RenderScale {
                height: RenderHeight::Auto,
                screen: UVec2::new(2400, 1080),
                scale_factor: 1.,
                render: UVec2::new(1600, 720),
                supersampled: false,
                dynamic: Some(Dynamic::new(floor, ceiling)),
                hold: false,
                heat: None,
                #[cfg(target_os = "macos")]
                metalfx: None,
                image: None,
                display: None,
                upscaler: Upscaler::default(),
                temporal: false,
            })
            .init_resource::<Work>()
            .init_resource::<Time<Real>>()
            .insert_resource(RefreshPace::new(Mode::Off, None, Limit::Off))
            .add_systems(Update, adjust_height);
            app
        };
        let mut app = race();
        assert!(!moved(&mut app, 17, 1));
        app.world_mut().resource_mut::<RefreshPace>().set_rest(Some(30.));
        assert!(!moved(&mut app, 33, 60));
        app.world_mut().resource_mut::<RefreshPace>().set_rest(None);
        assert!(!moved(&mut app, 17, 1), "the race goes on with the same rows");
        assert!(moved(&mut race(), 33, 60), "without a rest the same frames ask for fewer");
    }

    #[test]
    fn render_align_rounds_to_whole_tiles() {
        assert_eq!(aligned(UVec2::new(1160, 540), 16), UVec2::new(1168, 544));
        assert_eq!(aligned(UVec2::new(1160, 540), 32), UVec2::new(1152, 544));
        assert_eq!(aligned(UVec2::new(1547, 720), 0), UVec2::new(1547, 720));
        assert_eq!(aligned(UVec2::new(5, 3), 16), UVec2::new(16, 16));
    }

    #[test]
    fn mobile_floor_is_half_the_screen() {
        assert_eq!(mobile_range(1080), (540, 720));
        assert_eq!(mobile_range(1200), (600, 720));
        assert_eq!(mobile_range(1440), (720, 720));
        assert_eq!(mobile_range(720), (360, 720));
        assert_eq!(mobile_range(600), (300, 600));
        assert_eq!(mobile_range(0), (720, 720));
    }

    #[test]
    fn a_lower_target_holds_the_height_at_a_reachable_rate() {
        const FPS: f32 = 35.;
        let target = 1000. / FPS;
        // The target outlives a new range.
        let mut d = Dynamic::new(720, 720).with_target(target);
        assert!(d.set_range(540, 720));
        assert_eq!(d.target_ms, target);
        // On target: late for 60 FPS, not for the phone.
        let mut d = Dynamic::new(540, 720).with_target(target);
        run(&mut d, 20., target, 5.);
        assert_eq!(d.rows, 720);
        let mut d = Dynamic::new(540, 720);
        run_with(&mut d, 20., pixel_bound(target), 5.);
        assert!(d.rows < 600, "{}", d.rows);
        // Pixel bound and 25 % late at 720 rows: lower, but not to the floor.
        let mut d = Dynamic::new(540, 720).with_target(target);
        run_with(&mut d, 20., pixel_bound(target * 1.25), 5.);
        assert!((600..720).contains(&d.rows), "{}", d.rows);
        // Never below the floor.
        let mut d = Dynamic::new(540, 720).with_target(target);
        run_with(&mut d, 60., pixel_bound(target * 3.), 5.);
        assert_eq!(d.rows, 540);
    }

    /// A probe that starts in the race's slow first second says nothing about
    /// the race after it: the hold ends and the height reaches what the GPU
    /// can hold (phone, Washington, `s12-02-V`).
    #[test]
    fn a_hold_from_the_start_spike_ends_when_the_scene_calms() {
        let mut d = Dynamic::new(540, 720).with_target(1000. / 35.);
        let mut seconds = 0.;
        let mut held = false;
        while seconds < 30. {
            let gpu = 38. * (d.rows as f32 / 720.).powi(2) + 4.;
            // 72 ms at the start; the first probe falls into its tail.
            let ms = if seconds < 4.5 { 72. } else if seconds < 6. { 62. } else { gpu };
            held |= d.update(ms, 6., 0., 720) == Some("ineffective");
            seconds += ms / 1000.;
        }
        assert!(held, "the start must reproduce the failed probe");
        assert!(d.rows <= 600, "{}", d.rows);
    }

    #[test]
    fn upscaler_parses() {
        assert_eq!(Upscaler::parse("GSR"), Ok(Upscaler::Gsr));
        assert_eq!(Upscaler::Gsr.on_device(wgpu::ShaderModel::Sm5), Upscaler::Gsr);
        assert_eq!(Upscaler::Gsr.on_device(wgpu::ShaderModel::Sm4), Upscaler::Bilinear);
        assert_eq!(Upscaler::parse("bilinear"), Ok(Upscaler::default()));
        assert!(Upscaler::parse("on").is_err());
    }

    /// Each variant of the upscale shader is valid WGSL (the import and the
    /// definitions resolved by hand).
    #[test]
    fn upscale_shader_variants_validate() {
        let source = include_str!("scene_upscale.wgsl");
        for filter in [Filter::Gsr] {
            let def = filter.upscale_def().unwrap();
            let mut keep = true;
            let mut text = String::from("struct UiVertexOutput { @location(0) uv: vec2f }\n");
            for line in source.lines() {
                if let Some(name) = line.strip_prefix("#ifdef ") {
                    keep = name.trim() == def;
                } else if line.starts_with("#endif") {
                    keep = true;
                } else if keep && !line.starts_with("#import") {
                    text.push_str(line);
                    text.push('\n');
                }
            }
            let module = naga::front::wgsl::parse_str(&text)
                .unwrap_or_else(|e| panic!("{def}: {}", e.emit_to_string(&text)));
            naga::valid::Validator::new(
                naga::valid::ValidationFlags::all(),
                naga::valid::Capabilities::empty(),
            )
            .validate(&module)
            .unwrap_or_else(|e| panic!("{def}: {e:?}"));
        }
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
        // A computer's range; the mobile preset has its own.
        if crate::mobile::enabled() {
            return;
        }
        assert_eq!(auto_range(1890, 1.), (960, 1890));
        if cfg!(target_os = "macos") {
            assert_eq!(auto_range(1890, 2.), (945, 1440));
            assert_eq!(auto_range(1080, 1.5), (945, 1080));
            assert_eq!(auto_range(3384, 2.), (945, 1692));
        } else {
            // A fast card draws every row, on a scaled desktop too.
            assert_eq!(auto_range(1890, 2.), (960, 1890));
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
    /// expected. The slower step is taken back (issue 102), and the hold's
    /// check finds the held height slower than the probed one by more than the
    /// pixels promised, so the height goes down again and on to the floor.
    #[test]
    fn dynamic_height_steps_down_again_when_the_scene_gets_slower() {
        let mut d = Dynamic::new(480, 720);
        assert!(run(&mut d, 2.9, 30., 1.).is_empty());
        let mut reasons = Vec::new();
        let mut t = 0.;
        let mut heavy = false;
        while t < 6000. {
            // 30 ms frames until the first step, then a heavier scene: 60 ms
            // at 540 rows, still bound by the pixels.
            heavy |= d.rows < 720;
            let ms = if heavy { 60. * (d.rows as f32 / 540.).powi(2) } else { 30. };
            t += ms;
            if let Some(reason) = d.update(ms, 1., 0., 720) {
                reasons.push((reason, d.rows));
            }
        }
        let steps: Vec<_> = reasons.iter().map(|(r, _)| *r).collect();
        assert_eq!(&steps[..3], &["late", "ineffective", "verify_late"], "{reasons:?}");
        assert_eq!(d.rows, 480, "{reasons:?}");
    }

    /// Issue 102: a Mali phone stepped 720 -> 552 -> 540 under the pipeline
    /// warm-up's cover, measured the second step 32 ms slower and stayed at
    /// the floor for the race. Under a cover nothing is decided, a running
    /// probe is taken back, and a slower step returns to where it started.
    #[test]
    fn dynamic_height_pauses_under_a_cover_and_takes_back_a_slower_step() {
        let mut d = Dynamic::new(540, 720);
        assert!(run(&mut d, 2.9, 63., 0.6).is_empty());
        assert_eq!(run(&mut d, 1.5, 63., 0.6), vec![552]);
        // The cover comes up mid-probe: the probe is taken back.
        assert!(d.pause());
        assert_eq!(d.rows, 720);
        // Covered frames decide nothing; afterwards the warm-up period runs again.
        assert!(!d.pause());
        assert!(run(&mut d, 2.9, 63., 0.6).is_empty());
        // A step that makes the frame slower than before is taken back.
        let worse = |rows: u32| if rows < 720 { 95. } else { 63. };
        let seen = run_with(&mut d, 2.5, worse, 0.6);
        assert_eq!(seen, vec![552, 720], "{seen:?}");
        assert!(d.gain.0 < -20., "{:?}", d.gain);
    }

    /// Issue 102: where the GPU time is measured, a late frame with light GPU
    /// work (63 ms frames, 22 ms of GPU) keeps its height; a GPU-bound one
    /// still drops.
    #[test]
    fn dynamic_height_holds_when_the_gpu_is_not_the_limit() {
        let mut d = Dynamic::new(540, 720);
        let mut seen = Vec::new();
        for _ in 0..200 {
            d.set_gpu_ms(22.);
            let from = d.rows;
            if d.update(63., 0.6, 0., 720).is_some() && d.rows != from {
                seen.push(d.rows);
            }
        }
        assert!(seen.is_empty(), "{seen:?}");
        for _ in 0..60 {
            d.set_gpu_ms(58. * (d.rows as f32 / 720.).powi(2));
            let from = d.rows;
            let ms = 63. * (d.rows as f32 / 720.).powi(2);
            if d.update(ms, 0.6, 0., 720).is_some() && d.rows != from {
                seen.push(d.rows);
            }
        }
        assert_eq!(seen.first(), Some(&552), "{seen:?}");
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
        d.verify = Some(FailedProbe { before_ms: 19.8, rows: 984, ms: 17.5, expected: 2.61 });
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
