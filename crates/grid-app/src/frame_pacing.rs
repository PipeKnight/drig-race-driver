//! Frame pacing research trace (backlog row 116, docs/FRAME_STEPPING.md
//! section 6). `[diagnostics] present_trace = on` (`GRID_PRESENT_TRACE=1`;
//! on a phone through its settings file) prints, for each drawn frame, what the
//! main world drew (`present_frame`: the frame number, its start time, the
//! frame time, the tick, `alpha`, the simulation time drawn, the view and the
//! drawn car and camera) and, from the render world after the frame was
//! handed to the swap chain, `present_done` with the same frame number. The
//! render world presents one frame after the main world drew it (pipelined
//! rendering); in a GPU-bound window the swap chain's acquire holds it back,
//! so the `present_done` times follow the GPU's pace.
//!
//! `GRID_AUDIO=off` opens no audio device in a window (silent research runs;
//! offscreen captures never open one). `[diagnostics] window_shots = S,S,...`
//! (`GRID_WINDOW_SHOTS`) saves what the window shows, the HUD included, at
//! those seconds of real time to `<data dir>/window-shot-S.png`.
//! `GRID_WINDOW_SHOT_TICKS=T,T,...` saves the window at the first frame that
//! draws simulation tick T or later to `<data dir>/window-shot-tick-T.png`
//! and prints `window_shot tick=T drawn=N alpha=A`. With
//! `GRID_TICK_INTERPOLATION=0` and `GRID_MAX_TICKS_PER_FRAME=1` two runs of
//! the same seed draw the same state there, which gives matched frames of the
//! windowed render path (offscreen `--render` captures use another target).
//! `GRID_WINDOW_TICKS_PER_FRAME=N` moves the game clock by exactly N ticks a
//! frame, however long the frame took: 2 gives the frames of a steady 31 FPS
//! (for passes that read the frame before).
//! `[diagnostics] window_frames = START,SECONDS` (`GRID_WINDOW_FRAMES`)
//! captures every frame the window shows over that stretch of real time and
//! appends it, box-averaged by [`FRAME_SCALE`], to
//! `<data dir>/window-frames.rgb` for tools/blink_detect.py (row 115): per
//! frame a 16-byte header (u32 frame, f32 real seconds, u16 width, u16
//! height, u32 full width) and the RGB bytes.
//! `GRID_WINDOW_FRAME_TICKS=FROM,TO[,SCALE]` does it for these ticks of a
//! race, whole (SCALE 1) by default. Each capture also prints
//! `window_frame frame=N t_s=S` with Bevy's `FrameCount`, the number the
//! other per-frame traces (`shadow_dropout`, shadow_cull.rs) use.
use bevy::prelude::*;
use bevy::render::{
    extract_resource::{ExtractResource, ExtractResourcePlugin},
    Render, RenderApp, RenderSystems,
};
use std::sync::OnceLock;
use std::time::Instant;

fn trace_on() -> bool {
    crate::settings::diagnostics().present_trace
}

pub(crate) fn audio_off() -> bool {
    crate::dev::var("GRID_AUDIO").is_ok_and(|v| v == "off")
}

/// Milliseconds since the first call (shared by both worlds).
fn now_ms() -> f64 {
    static EPOCH: OnceLock<Instant> = OnceLock::new();
    EPOCH.get_or_init(Instant::now).elapsed().as_secs_f64() * 1e3
}

/// The main world's frame number, carried to the render world.
#[derive(Resource, Clone, Default, ExtractResource)]
pub(crate) struct Drawn {
    pub(crate) frame: u64,
}

/// The simulation clock uses the render world's previous timestamps. A
/// long/short pair can reach the swap chain in the opposite order. At low
/// frame rates even a smooth pass then appears to move back and forth.
/// Keep the *same* sampling time for the camera, player and whole field.
/// Never move the simulation clock, extrapolate or buffer another frame.
#[derive(Default)]
pub(crate) struct PresentationClock {
    last: Option<(u64, u64, u64, f32)>,
    period: f32,
    offset: f32,
}

impl PresentationClock {
    fn sample(&mut self, segment: u64, tick: u64, steps: u64, alpha: f32) -> f32 {
        let last = self.last.replace((segment, tick, steps, alpha));
        let Some((old_segment, old_tick, old_steps, old_alpha)) = last else {
            return alpha;
        };
        // Work in ticks. Subtract integer counters first, even late in a race.
        let ticks = tick.saturating_sub(old_tick);
        let dt = ticks as f32 + (alpha - old_alpha);
        // An unusually short frame can still be in the same interval.
        // Never step backwards when dropping a positive phase adjustment.
        if segment == old_segment && tick == old_tick && steps == old_steps && dt < 0.5 {
            self.period = 0.;
            self.offset = (self.offset - dt).max(0.);
            return (alpha + self.offset).min(1.);
        }
        if segment != old_segment
            || tick < old_tick
            || steps.checked_sub(old_steps) != Some(ticks)
            || !(0.5..3.999).contains(&dt)
        {
            // Holds, resets, very fast frames and the four-tick catch-up
            // cap break the estimate. Never pay back a freeze on later frames.
            self.period = 0.;
            self.offset = 0.;
            return alpha;
        }
        if self.period == 0. {
            self.period = dt;
        }
        // Estimate the period over a few frames. Pull the proposed sample
        // back towards real simulation time every frame to avoid drift.
        self.period += 0.25 * (dt - self.period);
        // Fade in below the tick rate and out again near the catch-up
        // cap. Repeated capped frames have already lost wall-clock time.
        // Leave those alone instead of oscillating in and out of smoothing.
        let weight = (self.period - 1.).min(2. * (3.5 - self.period)).clamp(0., 1.);
        // At most 6 ms, always inside the two available poses.
        let shift = 0.75 * weight * (self.offset + self.period - dt);
        let shown = (alpha + shift.clamp(-0.375, 0.375)).clamp(0., 1.);
        self.offset = shown - alpha;
        shown
    }
}

pub(crate) fn smooth_presentation(
    driving: Option<ResMut<crate::Driving>>,
    mut clock: Local<PresentationClock>,
) {
    let Some(mut d) = driving else { return };
    if !crate::driving_state::tick_interpolation() || d.paused || d.runtime.ticks == 0 {
        *clock = PresentationClock::default();
        return;
    }
    let segment = d.segment << 32 | u64::from(d.auto_reset.placements);
    d.shown.alpha = clock.sample(segment, d.runtime.ticks, d.shown.steps, d.shown.alpha);
}

pub(crate) fn install(app: &mut App) {
    install_window_shots(app);
    if !tick_shot_list().is_empty() {
        app.add_systems(Last, tick_shots);
    }
    if !crate::settings::diagnostics().window_frames.is_empty() || frame_ticks().is_some() {
        app.add_systems(Last, window_frames.before(bevy::diagnostic::update_frame_count));
    }
    if let Some((ms, every)) = crate::settings::diagnostics().frame_stall {
        // A forced long frame: the next frame's delta spans several ticks
        // (the catch-up cap, interpolation and car batches across it).
        app.add_systems(Last, move |mut frames: Local<u32>| {
            *frames += 1;
            if frames.is_multiple_of(every) {
                std::thread::sleep(std::time::Duration::from_secs_f64(ms / 1e3));
            }
        });
    }
    if !trace_on() {
        return;
    }
    now_ms();
    app.init_resource::<Drawn>()
        .add_plugins(ExtractResourcePlugin::<Drawn>::default());
    if let Some(render) = app.get_sub_app_mut(RenderApp) {
        render.add_systems(Render, presented.in_set(RenderSystems::Cleanup));
    }
}

/// What one frame drew.
pub(crate) struct Frame<'a> {
    pub frame_ms: f64,
    pub ticks: u64,
    pub alpha: f32,
    pub view: &'a str,
    pub car: Option<Mat4>,
    pub eye: Vec3,
    pub rotation: Quat,
}

/// One `present_frame` line (main world, after the camera shot).
pub(crate) fn drawn(drawn: Option<&mut Drawn>, frame: Frame) {
    let Some(drawn) = drawn else {
        return;
    };
    drawn.frame += 1;
    let (car, car_rotation) = frame.car.map_or((Vec3::NAN, Quat::NAN), |p| {
        let (_, r, t) = p.to_scale_rotation_translation();
        (t, r)
    });
    // The simulation time drawn: between the last two ticks by alpha.
    let shown_ms = (frame.ticks as f64 - 1. + f64::from(frame.alpha))
        * f64::from(grid_tools::source_vehicle::DELTA)
        * 1e3;
    let (e, q, c, cq) = (frame.eye, frame.rotation, car, car_rotation);
    println!(
        "present_frame frame={} t_ms={:.3} dt_ms={:.3} tick={} alpha={:.3} shown_ms={shown_ms:.3} view={} car={:.3},{:.3},{:.3} car_q={:.5},{:.5},{:.5},{:.5} eye={:.3},{:.3},{:.3} eye_q={:.5},{:.5},{:.5},{:.5}",
        drawn.frame,
        now_ms(),
        frame.frame_ms,
        frame.ticks,
        frame.alpha,
        frame.view,
        c.x, c.y, c.z,
        cq.x, cq.y, cq.z, cq.w,
        e.x, e.y, e.z,
        q.x, q.y, q.z, q.w,
    );
}

/// After the render world presented the frame it extracted.
fn presented(drawn: Option<Res<Drawn>>) {
    if let Some(drawn) = drawn {
        println!("present_done frame={} t_ms={:.3}", drawn.frame, now_ms());
    }
}

/// The clock of `menu_presses` and `window_shots`: real time by default. With
/// `GRID_SCRIPT_CLOCK=ready` it runs only while the player could act, not
/// under a loading cover or a fade, and at most 50 ms a frame, so that a slow
/// machine neither loses a key nor photographs a loading screen.
#[derive(Resource, Default)]
pub(crate) struct ScriptClock(pub f32);

fn ready_only() -> bool {
    static READY: OnceLock<bool> = OnceLock::new();
    *READY.get_or_init(|| crate::dev::var("GRID_SCRIPT_CLOCK").is_ok_and(|v| v == "ready"))
}

fn script_clock(
    mut clock: ResMut<ScriptClock>,
    time: Res<Time<Real>>,
    fade: Option<Res<crate::transition::Fade>>,
    warmup: Option<Res<crate::pipeline_warmup::Warmup>>,
) {
    if !ready_only() {
        clock.0 = time.elapsed_secs();
    } else if !fade.is_some_and(|f| f.loading || f.alpha() > 0.) && !warmup.is_some_and(|w| w.covers_menu()) {
        clock.0 += time.delta_secs().min(0.05);
    }
}

/// `window_shots` alone, for the front-end screens (event menu, career).
pub(crate) fn install_window_shots(app: &mut App) {
    install_window_shots_as(app, "");
}

/// `window_shots` of a screen whose shots must not replace another
/// screen's of the same time: `window-shot-<screen>-<t>.png`.
pub(crate) fn install_window_shots_as(app: &mut App, screen: &'static str) {
    if !crate::settings::diagnostics().window_shots.is_empty() {
        app.init_resource::<ScriptClock>();
        // The loading screen is an app of its own; its clock stands still.
        if ready_only() && screen.starts_with("loading") {
            return;
        }
        app.add_systems(PreUpdate, script_clock.before(bevy::input::InputSystems));
        app.add_systems(
            Last,
            move |commands: Commands, time: Res<ScriptClock>, next: Local<usize>, fade: Option<Res<crate::transition::Fade>>| {
                let covered = fade.is_some_and(|f| f.loading || f.alpha() > 0.);
                window_shots(screen, commands, time, next, covered)
            },
        );
    }
}

fn window_shots(screen: &str, mut commands: Commands, clock: Res<ScriptClock>, mut next: Local<usize>, covered: bool) {
    use bevy::render::view::screenshot::{save_to_disk, Screenshot};
    while let Some(&at) = crate::settings::diagnostics().window_shots.get(*next)
        && clock.0 >= at
    {
        let name = if screen.is_empty() { String::new() } else { format!("{screen}-") };
        let path = crate::settings::data_dir().join(format!("window-shot-{name}{at:05.1}.png"));
        // Keep intentional transition captures, but identify them at request time.
        let overlay = if covered { " covered=true" } else { "" };
        println!("window_shot at_s={at}{overlay} path={}", path.display());
        commands.spawn(Screenshot::primary_window()).observe(save_to_disk(path));
        *next += 1;
    }
}

fn tick_shot_list() -> &'static [u64] {
    static LIST: OnceLock<Vec<u64>> = OnceLock::new();
    LIST.get_or_init(|| {
        crate::dev::var("GRID_WINDOW_SHOT_TICKS")
            .map(|v| v.split(',').filter_map(|t| t.trim().parse().ok()).collect())
            .unwrap_or_default()
    })
}

fn tick_shots(
    mut commands: Commands,
    driving: Option<Res<crate::driving_state::Driving>>,
    mut next: Local<usize>,
) {
    use bevy::render::view::screenshot::{save_to_disk, Screenshot};
    let Some(driving) = driving else {
        return;
    };
    let ticks = driving.runtime.ticks;
    let mut spawned = false;
    while let Some(&at) = tick_shot_list().get(*next)
        && ticks >= at
    {
        *next += 1;
        if spawned {
            continue;
        }
        spawned = true;
        let path = crate::settings::data_dir().join(format!("window-shot-tick-{at}.png"));
        println!("window_shot tick={at} drawn={ticks} alpha={:.3} path={}", driving.shown.alpha, path.display());
        commands.spawn(Screenshot::primary_window()).observe(save_to_disk(path));
    }
}

/// The box size `window_frames` averages each captured frame over.
pub(crate) const FRAME_SCALE: u32 = 8;

/// `GRID_WINDOW_FRAME_TICKS=FROM,TO[,SCALE]`: `window_frames` for a stretch of
/// the race, for films of it; the time written is that of the race.
fn frame_ticks() -> Option<(u64, u64, u32)> {
    static RANGE: OnceLock<Option<(u64, u64, u32)>> = OnceLock::new();
    *RANGE.get_or_init(|| {
        let text = crate::dev::var("GRID_WINDOW_FRAME_TICKS").ok()?;
        let mut parts = text.split(',').map(|v| v.trim().parse::<u64>().ok());
        let (from, to) = (parts.next()??, parts.next()??);
        Some((from, to, parts.next().flatten().map_or(1, |s| s.clamp(1, 8) as u32)))
    })
}

fn window_frames(
    mut commands: Commands,
    time: Res<Time<Real>>,
    frame: Res<bevy::diagnostic::FrameCount>,
    driving: Option<Res<crate::driving_state::Driving>>,
) {
    use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
    let n = frame.0;
    let (t, scale) = if let Some((from, to, scale)) = frame_ticks() {
        let Some(ticks) = driving.map(|d| d.runtime.ticks).filter(|t| (from..=to).contains(t)) else {
            return;
        };
        (ticks as f32 * grid_tools::source_vehicle::DELTA, scale)
    } else {
        let &[start, seconds] = &crate::settings::diagnostics().window_frames[..] else {
            return;
        };
        let t = time.elapsed_secs();
        if t < start || t > start + seconds {
            return;
        }
        (t, FRAME_SCALE)
    };
    println!("window_frame frame={n} t_s={t:.4}");
    commands
        .spawn(Screenshot::primary_window())
        .observe(move |shot: On<ScreenshotCaptured>| append_frame(n, t, scale, &shot.image));
}

/// One frame of `window-frames.rgb` (the file is replaced by the first).
fn append_frame(frame: u32, t: f32, scale: u32, image: &Image) {
    use std::io::Write;
    use std::sync::Mutex;
    static FILE: Mutex<Option<std::fs::File>> = Mutex::new(None);
    let Ok(rgb) = image.clone().try_into_dynamic().map(|i| i.to_rgb8()) else {
        return;
    };
    let block = reduce_frame(frame, t, rgb.width(), rgb.height(), rgb.as_raw(), scale);
    let mut file = FILE.lock().unwrap_or_else(|e| e.into_inner());
    if file.is_none() {
        *file = std::fs::File::create(crate::settings::data_dir().join("window-frames.rgb")).ok();
    }
    if let Some(f) = file.as_mut() {
        let _ = f.write_all(&block);
    }
}

/// The header and the frame averaged over boxes of `scale`.
fn reduce_frame(frame: u32, t: f32, width: u32, height: u32, rgb: &[u8], scale: u32) -> Vec<u8> {
    let (w, h) = (width / scale, height / scale);
    let mut out = Vec::with_capacity(16 + (w * h * 3) as usize);
    out.extend_from_slice(&frame.to_le_bytes());
    out.extend_from_slice(&t.to_le_bytes());
    out.extend_from_slice(&(w as u16).to_le_bytes());
    out.extend_from_slice(&(h as u16).to_le_bytes());
    out.extend_from_slice(&width.to_le_bytes());
    for y in 0..h {
        for x in 0..w {
            let mut sum = [0u32; 3];
            for dy in 0..scale {
                let row = ((y * scale + dy) * width + x * scale) as usize * 3;
                for px in rgb[row..row + scale as usize * 3].as_chunks::<3>().0 {
                    for (s, &v) in sum.iter_mut().zip(px) {
                        *s += u32::from(v);
                    }
                }
            }
            out.extend(sum.map(|s| (s / (scale * scale)) as u8));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presentation_clock_damps_alternating_intervals_without_drift() {
        let mut clock = PresentationClock::default();
        let mut previous = 0.5;
        let mut worst = 0_f32;
        for i in 0..100 {
            let raw = if i % 2 == 0 { 0.5 } else { 0.875 };
            let shown = clock.sample(1, i * 2, i * 2, raw);
            assert!((0. ..=1.).contains(&shown) && (shown - raw).abs() <= 0.375);
            if i >= 20 {
                worst = worst.max((shown - previous).abs());
            }
            previous = shown;
        }
        assert!(worst < 0.15, "remaining step variation {worst}");
        for i in 100..140 {
            previous = clock.sample(1, i * 2, i * 2, 0.5);
        }
        assert!((previous - 0.5).abs() < 0.001);
    }

    #[test]
    fn presentation_clock_respects_holds_cuts_fast_frames_and_stalls() {
        let mut clock = PresentationClock::default();
        for tick in 0..8 {
            assert_eq!(clock.sample(1, tick, tick, 0.3), 0.3);
        }
        assert_eq!(clock.sample(1, 7, 8, 0.7), 0.7); // pause
        assert_eq!(clock.sample(1, 10, 11, 0.7), 0.7);
        let shifted = clock.sample(1, 12, 13, 0.4);
        assert!(shifted > 0.4);
        assert!(clock.sample(1, 12, 13, 0.45) >= shifted);
        assert_eq!(clock.sample(1, 16, 17, 0.45), 0.45); // capped stall
        assert_eq!(clock.sample(1, 18, 19, 0.45), 0.45);
        assert_eq!(clock.sample(2, 20, 21, 0.1), 0.1); // reset
        assert_eq!(clock.sample(2, 1, 1, 0.9), 0.9); // rewind
        assert_eq!(clock.sample(2, 5, 5, 0.8), 0.8);
        assert_eq!(clock.sample(2, 9, 9, 0.5), 0.5); // near the catch-up cap
    }

    #[test]
    fn a_reduced_frame_has_the_header_and_box_averages() {
        let (width, height) = (2 * FRAME_SCALE + 3, FRAME_SCALE + 1);
        let rgb: Vec<u8> = (0..width * height)
            .flat_map(|i| {
                let x = i % width;
                if x < FRAME_SCALE { [10, 20, 30] } else { [200, 100, 0] }
            })
            .collect();
        let block = reduce_frame(7, 1.5, width, height, &rgb, FRAME_SCALE);
        assert_eq!(&block[..4], &7u32.to_le_bytes());
        assert_eq!(&block[4..8], &1.5f32.to_le_bytes());
        assert_eq!(&block[8..12], &[2, 0, 1, 0]);
        assert_eq!(&block[12..16], &width.to_le_bytes());
        assert_eq!(&block[16..], &[10, 20, 30, 200, 100, 0]);
    }
}
