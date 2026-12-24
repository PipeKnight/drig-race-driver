//! On-screen frame-rate counter (`[osd] fps`, docs/SETTINGS.md): frames per
//! second, the mean frame time and the worst frame of the last second, plus
//! one `frame_stats` log line per second (on Android also in the Download log
//! file), so a phone run gives numbers for P12. Independently authored
//! diagnostics; GRID has no such display. It only reads real time and the
//! simulation tick counter, so the simulation is unaffected.
use bevy::prelude::*;
use bevy::window::{Monitor, PrimaryWindow};

/// Frame times of the current one-second window.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Window {
    frames: u32,
    elapsed: f64,
    worst: f64,
    /// Every frame time of the window (s), for the percentile and the histogram.
    times: Vec<f64>,
}

/// Summary of one finished window.
#[derive(Clone, Debug, PartialEq)]
pub struct Stats {
    pub fps: f64,
    pub mean_ms: f64,
    pub worst_ms: f64,
    pub frames: u32,
    pub seconds: f64,
    /// 99th-percentile frame time (nearest rank).
    pub p99_ms: f64,
    /// Frames over 10 ms (below 100 fps) and over 16.7 ms (below 60 fps).
    pub over10: u32,
    pub over16: u32,
    /// Sparse frame-time histogram `lower_edge_ms:count,...` (`HIST_EDGES_MS`), so a log
    /// reader can add windows and take an exact-to-the-bucket 1 % low of a whole run.
    pub hist: String,
}

/// Lower bucket edges of `Stats::hist` (ms): half-millisecond steps around the 100 and
/// 60 fps marks; above 20 ms the steps a phone needs around 30 and 40 fps.
pub const HIST_EDGES_MS: [f64; 41] = [
    0., 5., 5.5, 6., 6.5, 7., 7.5, 8., 8.5, 9., 9.5, 10., 10.5, 11., 11.5, 12., 12.5, 13., 13.5,
    14., 14.5, 15., 15.5, 16., 16.5, 17., 17.5, 18., 18.5, 19., 19.5, 20., 22., 25.,
    28.6, 33.3, 36., 40., 50., 66.7, 100.,
];

fn histogram(times_ms: &[f64]) -> String {
    let mut counts = [0u32; HIST_EDGES_MS.len()];
    for &t in times_ms {
        let i = HIST_EDGES_MS.partition_point(|&e| e <= t).saturating_sub(1);
        counts[i] += 1;
    }
    HIST_EDGES_MS
        .iter()
        .zip(counts)
        .filter(|(_, n)| *n > 0)
        .map(|(e, n)| format!("{e}:{n}"))
        .collect::<Vec<_>>()
        .join(",")
}

impl Window {
    /// Adds one frame of `dt` seconds; returns the summary when at least one
    /// second has been collected, and starts a new window.
    pub fn push(&mut self, dt: f64) -> Option<Stats> {
        if !dt.is_finite() || dt <= 0. {
            return None;
        }
        self.frames += 1;
        self.elapsed += dt;
        self.worst = self.worst.max(dt);
        self.times.push(dt * 1000.);
        (self.elapsed >= 1.).then(|| self.finish())
    }

    /// Ends the window early (the frames so far), as at the warm-up cover's
    /// lift; `None` without frames.
    pub fn flush(&mut self) -> Option<Stats> {
        (self.frames > 0).then(|| self.finish())
    }

    fn finish(&mut self) -> Stats {
        {
            let mut sorted = std::mem::take(&mut self.times);
            sorted.sort_by(f64::total_cmp);
            // Nearest rank: the smallest time with at least 99 % of the frames at or below it.
            let rank = (sorted.len() * 99).div_ceil(100).max(1);
            let stats = Stats {
                fps: f64::from(self.frames) / self.elapsed,
                mean_ms: self.elapsed * 1000. / f64::from(self.frames),
                worst_ms: self.worst * 1000.,
                frames: self.frames,
                seconds: self.elapsed,
                p99_ms: sorted[rank - 1],
                over10: sorted.iter().filter(|&&t| t > 10.).count() as u32,
                over16: sorted.iter().filter(|&&t| t > 1000. / 60.).count() as u32,
                hist: histogram(&sorted),
            };
            *self = Self::default();
            // Keep the allocation for the next window.
            sorted.clear();
            self.times = sorted;
            stats
        }
    }
}

impl Stats {
    pub fn label(&self) -> String {
        format!(
            "{:.0} FPS  {:.1} ms  max {:.1}",
            self.fps, self.mean_ms, self.worst_ms
        )
    }
}

#[derive(Resource, Debug)]
pub struct FpsCounter {
    pub shown: bool,
    window: Window,
    last_ticks: Option<u64>,
    /// Window size of the last `frame_setup` line: logged again on a change,
    /// since Android sizes the window after the first frames (a phone log
    /// showed the requested 1280x800 first).
    reported_setup: Option<UVec2>,
    /// Frames of the current window drawn while the primary window had no
    /// focus (`unfocused=`): a driver or the OS may limit a background
    /// window to 60 fps, which is not the engine's cost (F895).
    unfocused: u32,
}

#[derive(Component)]
struct FpsText;

/// The text's sizes, UI pixels: the largest one that finds room is used.
const FONTS: [f32; 5] = [24., 20., 17., 14., 12.];
/// Room for "100 FPS  100.0 ms  max 100.0" over the two sizes of the picture.
const TEXT: Vec2 = Vec2::new(28., 2.);

/// The counter's box in half screen heights, on a screen `height` UI pixels high.
pub(crate) fn size(font: f32, height: f32) -> Vec2 {
    // The fixed-width font: 0.6 wide, 1.2 high; the padding of `spawn`.
    (TEXT * Vec2::new(0.6, 1.2) * font + Vec2::new(12., 4.)) * 2. / height
}

/// Where the counter stands clear of the race HUD and the touch buttons: its
/// font and its shares of the screen from the right and the upper edge.
pub(crate) fn place(taken: &crate::hud_layout::Taken, height: f32) -> Option<(f32, Vec2)> {
    FONTS.into_iter().find_map(|font| Some((font, taken.free(size(font, height))?)))
}

/// Moves the counter when the race HUD is arranged anew.
fn arrange(
    taken: Option<Res<crate::hud_layout::Taken>>,
    scale: Res<UiScale>,
    windows: Query<&bevy::window::Window, With<PrimaryWindow>>,
    mut text: Query<(&mut Node, &mut TextFont), With<FpsText>>,
) {
    let Some(taken) = taken else { return };
    let Some(window) = windows.iter().next() else { return };
    if !taken.is_changed() && !scale.is_changed() {
        return;
    }
    let Some((font, at)) = place(&taken, window.height() / scale.0) else { return };
    for (mut node, mut text) in &mut text {
        node.right = percent(at.x * 100.);
        node.top = percent(at.y * 100.);
        text.font_size = FontSize::Px(font);
    }
}

fn spawn(
    mut commands: Commands,
    camera: Query<Entity, With<crate::ViewerCamera>>,
    mut done: Local<bool>,
) {
    let Some(camera) = camera.iter().next().filter(|_| !*done) else {
        return;
    };
    *done = true;
    // Its place without a race HUD; [`arrange`] finds the free one beside it.
    commands.spawn((
        FpsText,
        Node {
            position_type: PositionType::Absolute,
            right: percent(1.),
            top: percent(12.),
            padding: UiRect::axes(px(6.), px(2.)),
            ..default()
        },
        BackgroundColor(Color::srgba(0., 0., 0., 0.45)),
        Text::new(""),
        TextFont {
            font_size: FontSize::Px(24.),
            ..default()
        },
        TextColor(Color::srgb(0.75, 1., 0.75)),
        crate::text_layers::TextLayer::Over,
        UiTargetCamera(camera),
    ));
}

#[allow(clippy::too_many_arguments)]
fn update(
    mut counter: ResMut<FpsCounter>,
    time: Res<Time<Real>>,
    keys: Option<Res<ButtonInput<KeyCode>>>,
    driving: Option<Res<crate::Driving>>,
    windows: Query<&bevy::window::Window, With<PrimaryWindow>>,
    monitors: Query<&Monitor>,
    scale: Option<Res<crate::render_scale::RenderScale>>,
    mut text: Query<(&mut Text, &mut Visibility), With<FpsText>>,
    warmup: Option<Res<crate::pipeline_warmup::Warmup>>,
    pace: Option<Res<crate::refresh_pace::RefreshPace>>,
    mut was_ready: Local<bool>,
) {
    // The window ends when the warm-up cover lifts, so its covered frames
    // (`cover=tail`) do not mix with the first visible ones.
    let ready = warmup.is_some_and(|w| w.ready());
    let lift = ready && !*was_ready;
    *was_ready = ready;
    // F9 toggles the display (desktop); the log line follows it.
    if keys.is_some_and(|k| k.just_pressed(KeyCode::F9)) {
        counter.shown = !counter.shown;
        counter.window = Window::default();
        counter.unfocused = 0;
        // The frame split's window starts with the counter's.
        let _ = crate::frame_split::window_report(0.);
    }
    crate::frame_split::set_shown(counter.shown);
    for (_, mut visibility) in &mut text {
        visibility.set_if_neq(if counter.shown {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
    if !counter.shown {
        counter.last_ticks = None;
        return;
    }
    if let Some(w) = windows.iter().next()
        && counter.reported_setup != Some(UVec2::new(w.physical_width(), w.physical_height()))
    {
        counter.reported_setup = Some(UVec2::new(w.physical_width(), w.physical_height()));
        let refresh: Vec<String> = monitors
            .iter()
            .map(|m| {
                m.refresh_rate_millihertz
                    .map_or("unknown".into(), |r| format!("{:.2}", f64::from(r) / 1000.))
            })
            .collect();
        // winit reports no refresh rate on Android; ask the Display (JNI).
        #[cfg(target_os = "android")]
        let display = format!(" display_hz={:?}", crate::android::display_refresh_hz());
        #[cfg(not(target_os = "android"))]
        let display = String::new();
        println!(
            "frame_setup present_mode={:?} frame_latency={:?} physical={}x{} logical={}x{} scale={} monitor_hz=[{}]{display} update_mode=continuous refresh_pacing={}",
            w.present_mode,
            w.desired_maximum_frame_latency,
            w.physical_width(),
            w.physical_height(),
            w.width(),
            w.height(),
            w.scale_factor(),
            refresh.join(","),
            pace.as_ref().map_or("none".into(), |p| p.enabled().to_string())
        );
    }
    if windows.iter().next().is_some_and(|w| !w.focused) {
        counter.unfocused += 1;
    }
    let pushed = counter.window.push(time.delta_secs_f64());
    let Some(stats) = pushed.or_else(|| if lift { counter.window.flush() } else { None }) else {
        return;
    };
    let ticks = driving.map(|d| d.runtime.ticks);
    let rate = match (counter.last_ticks, ticks) {
        (Some(a), Some(b)) if b >= a => format!("{:.1}", (b - a) as f64 / stats.seconds),
        _ => "-".into(),
    };
    counter.last_ticks = ticks;
    // Render size of the 3D view against the window (render_scale.rs).
    let sizes = scale
        .as_ref()
        .filter(|s| s.render != UVec2::ZERO)
        .map(|s| (s.render, s.screen));
    let mut res = sizes.map_or(String::new(), |(r, s)| {
        format!(" render={}x{} screen={}x{}", r.x, r.y, s.x, s.y)
    });
    // Vulkan pre-rotation test switch (F927): the rotation the swapchain really uses
    // (0 when the display reported none), so an A/B cannot compare two identical paths.
    #[cfg(not(target_arch = "wasm32"))]
    if wgpu::hal::drig_pre_rotation::ENABLED.load(std::sync::atomic::Ordering::Relaxed) {
        res += &format!(" pre_rotation_deg={}", bevy::render::view::window::drig_pre_rotation_degrees());
    }
    // The rate frames are held to (refresh_pace.rs): the pace or a fixed cap.
    if let Some(p) = &pace {
        res += &p.target_hz().map_or(" pace_hz=vsync".into(), |hz| format!(" pace_hz={hz:.2}"));
    }
    // Where the frame's time went (frame_split.rs, docs/PERFORMANCE.md).
    let (split, detail) = crate::frame_split::window_report(stats.seconds);
    println!(
        "frame_stats fps={:.1} avg_ms={:.2} max_ms={:.2} p99_ms={:.2} over10={} over16={} frames={} sim_ticks_per_s={rate}{res}{}{}{split}{} unfocused={} ft_hist={}",
        stats.fps,
        stats.mean_ms,
        stats.worst_ms,
        stats.p99_ms,
        stats.over10,
        stats.over16,
        stats.frames,
        crate::perf_test::stats_suffix(),
        crate::cpu_place::window_report(stats.frames) + &crate::thermal::window_report(),
        if lift { " cover=tail" } else { "" },
        std::mem::take(&mut counter.unfocused),
        stats.hist
    );
    for line in detail {
        println!("{line}");
    }
    for (mut t, _) in &mut text {
        t.0 = match sizes {
            Some((r, s)) => format!("{}\n{}x{} of {}x{}", stats.label(), r.x, r.y, s.x, s.y),
            None => stats.label(),
        };
    }
}

pub fn install(app: &mut App, shown: bool) {
    app.insert_resource(FpsCounter {
        shown,
        window: Window::default(),
        last_ticks: None,
        reported_setup: None,
        unfocused: 0,
    })
    .add_systems(Update, (spawn, update).chain())
    .add_systems(PostUpdate, arrange.before(bevy::ui::UiSystems::Layout));
    // Diagnostic frame cap (docs/AUDIO_RESEARCH.md 8): GRID_FRAME_CAP_HZ=20
    // sleeps at the end of each frame so a slow device's frame rate can be
    // reproduced on the desktop. Off by default.
    if let Some(hz) = crate::dev::var("GRID_FRAME_CAP_HZ")
        .ok()
        .and_then(|v| v.parse::<f64>().ok())
        .filter(|hz| (1. ..=1000.).contains(hz))
    {
        println!("frame_cap_diagnostic hz={hz}");
        let period = std::time::Duration::from_secs_f64(1. / hz);
        app.add_systems(
            Last,
            move |mut last: Local<Option<std::time::Instant>>| {
                if let Some(previous) = *last {
                    let elapsed = previous.elapsed();
                    if elapsed < period {
                        std::thread::sleep(period - elapsed);
                    }
                }
                *last = Some(std::time::Instant::now());
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flush_ends_a_short_window_and_starts_a_fresh_one() {
        let mut w = Window::default();
        assert_eq!(w.flush(), None, "no frames, no line");
        assert_eq!(w.push(0.05), None);
        assert_eq!(w.push(0.01), None);
        let s = w.flush().unwrap();
        assert_eq!(s.frames, 2);
        assert!((s.worst_ms - 50.).abs() < 1e-9);
        assert!((s.seconds - 0.06).abs() < 1e-9);
        assert_eq!(w, Window::default());
        // The next window counts only later frames.
        assert_eq!(w.push(0.01), None);
        assert_eq!(w.flush().unwrap().frames, 1);
    }

    #[test]
    fn one_second_windows_give_fps_mean_and_worst() {
        let mut w = Window::default();
        for _ in 0..29 {
            assert_eq!(w.push(1. / 30.), None);
        }
        // The 30th frame is a 100 ms hitch: the window closes after it.
        let s = w.push(0.1).unwrap();
        assert_eq!(s.frames, 30);
        let elapsed = 29. / 30. + 0.1;
        assert!((s.fps - 30. / elapsed).abs() < 1e-9);
        assert!((s.mean_ms - elapsed * 1000. / 30.).abs() < 1e-9);
        assert!((s.worst_ms - 100.).abs() < 1e-9);
        assert_eq!(
            s.label(),
            format!(
                "{:.0} FPS  {:.1} ms  max 100.0",
                30. / elapsed,
                elapsed * 1000. / 30.
            )
        );
        // A fresh window starts.
        assert_eq!(w, Window::default());
    }

    #[test]
    fn windows_give_p99_slow_frame_counts_and_a_histogram() {
        let mut w = Window::default();
        // 96 frames of 9.75 ms, three of 12 ms and one of 30 ms: the window closes on the
        // 100th frame (1.002 s).
        for i in 0..99 {
            let dt = match i {
                10 | 50 | 90 => 0.012,
                60 => 0.030,
                _ => 0.00975,
            };
            assert_eq!(w.push(dt), None);
        }
        let s = w.push(0.00975).unwrap();
        assert_eq!(s.frames, 100);
        // Nearest rank 99 of 100: below the 30 ms frame, a 12 ms one.
        assert!((s.p99_ms - 12.).abs() < 1e-9);
        assert_eq!((s.over10, s.over16), (4, 1));
        assert_eq!(s.hist, "9.5:96,12:3,28.6:1");
        assert_eq!(w, Window::default());
    }

    #[test]
    fn zero_and_invalid_frames_are_ignored() {
        let mut w = Window::default();
        assert_eq!(w.push(0.), None);
        assert_eq!(w.push(f64::NAN), None);
        assert_eq!(w.push(-1.), None);
        assert_eq!(w, Window::default());
        let s = w.push(1.5).unwrap();
        assert_eq!((s.frames, s.fps), (1, 1. / 1.5));
    }
}
