//! Input-to-display latency per stage (row 467, docs/PERFORMANCE.md
//! "Input-to-display latency"). `GRID_LATENCY_TRACE=1` prints a
//! `latency_stats` line every `WINDOW` rendered frames; `=frames` adds one
//! `latency_frame` line per frame.
//!
//! One main frame's input sample (`input::sample`, `PreUpdate`) is followed
//! to the first fixed tick that consumes it, the end of the main schedule,
//! the frame cap's sleep (`refresh_pace::pace`, `Last`), the render world
//! taking the frame (after the extract, which waits for the previous render
//! frame), the swap-chain acquire, the queue submit and the return of
//! `present`. The scan-out time is not known: no backend here reports it
//! (row 468). Every frame runs the same stages whether the controls come
//! from a device or from the autopilot, so autopilot runs measure the same
//! chain minus the device poll. Independently authored diagnostics; the
//! image and the simulation are unchanged.
use bevy::prelude::*;
use bevy::render::extract_resource::{ExtractResource, ExtractResourcePlugin};
use bevy::render::renderer::{RenderGraph, RenderGraphSystems};
use bevy::render::view::window::prepare_windows;
use bevy::render::{Render, RenderApp, RenderSystems};
use std::sync::OnceLock;
use std::time::Instant;

/// Rendered frames per `latency_stats` line.
const WINDOW: usize = 300;

/// `GRID_LATENCY_TRACE`: `None` off, `Some(false)` stats only, `Some(true)`
/// stats and one line per frame.
fn mode() -> Option<bool> {
    static MODE: OnceLock<Option<bool>> = OnceLock::new();
    *MODE.get_or_init(|| match crate::dev::var("GRID_LATENCY_TRACE").as_deref() {
        Ok("1") => Some(false),
        Ok("frames") => Some(true),
        _ => None,
    })
}

/// Milliseconds since the first call, shared by both worlds.
fn now_ms() -> f64 {
    static EPOCH: OnceLock<Instant> = OnceLock::new();
    EPOCH.get_or_init(Instant::now).elapsed().as_secs_f64() * 1e3
}

/// One main frame's times, carried to the render world by the extract.
#[derive(Resource, Clone, Copy, Debug, ExtractResource)]
pub(crate) struct Stamp {
    seq: u64,
    input: f64,
    tick_begin: f64,
    tick_end: f64,
    ticks: u32,
    main_end: f64,
    paced: f64,
    alpha: f32,
}

impl Default for Stamp {
    fn default() -> Self {
        Self {
            seq: 0,
            input: f64::NAN,
            tick_begin: f64::NAN,
            tick_end: f64::NAN,
            ticks: 0,
            main_end: f64::NAN,
            paced: f64::NAN,
            alpha: f32::NAN,
        }
    }
}

/// The render thread's times of the frame it draws.
#[derive(Resource, Clone, Copy, Debug)]
struct Marks {
    start: f64,
    acquired: f64,
    submit: f64,
}

impl Default for Marks {
    fn default() -> Self {
        Self { start: f64::NAN, acquired: f64::NAN, submit: f64::NAN }
    }
}

/// Stage names of a `latency_stats` line, in chain order; each is the time
/// from the previous stage's end (`tick` from the input sample).
const STAGES: [&str; 7] = ["tick", "main", "pace", "wait", "acquire", "submit", "present"];

/// One rendered frame's stage times in ms and its total, input to the
/// return of `present`. A frame that ran no tick has `tick` NaN, and `main`
/// counts from the input sample.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Frame {
    stages: [f64; 7],
    total: f64,
}

fn frame(stamp: &Stamp, marks: &Marks, presented: f64) -> Frame {
    let ticked = stamp.ticks > 0;
    let tick = if ticked { stamp.tick_end - stamp.input } else { f64::NAN };
    let main_from = if ticked { stamp.tick_end } else { stamp.input };
    Frame {
        stages: [
            tick,
            stamp.main_end - main_from,
            stamp.paced - stamp.main_end,
            marks.start - stamp.paced,
            marks.acquired - marks.start,
            marks.submit - marks.acquired,
            presented - marks.submit,
        ],
        total: presented - stamp.input,
    }
}

/// The render world's window of frames.
#[derive(Resource, Default)]
struct Window {
    frames: Vec<Frame>,
    untick: usize,
    repeated: usize,
    last_seq: u64,
    alpha: f64,
}

fn quantile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return f64::NAN;
    }
    sorted[((sorted.len() - 1) as f64 * p).round() as usize]
}

fn mean(values: impl Iterator<Item = f64>) -> f64 {
    let (sum, n) = values.filter(|v| v.is_finite()).fold((0., 0), |(s, n), v| (s + v, n + 1));
    if n == 0 { f64::NAN } else { sum / n as f64 }
}

/// The `latency_stats` line of a window.
fn stats_line(window: &Window) -> String {
    let mut totals: Vec<f64> = window.frames.iter().map(|f| f.total).filter(|t| t.is_finite()).collect();
    totals.sort_by(f64::total_cmp);
    let mut line = format!(
        "latency_stats version=1 frames={} untick={} repeated={} alpha={:.3} p50_ms={:.3} p90_ms={:.3} p99_ms={:.3} max_ms={:.3} mean_ms={:.3}",
        window.frames.len(),
        window.untick,
        window.repeated,
        window.alpha / window.frames.len().max(1) as f64,
        quantile(&totals, 0.5),
        quantile(&totals, 0.9),
        quantile(&totals, 0.99),
        totals.last().copied().unwrap_or(f64::NAN),
        mean(totals.iter().copied()),
    );
    for (i, name) in STAGES.iter().enumerate() {
        line += &format!(" {name}={:.3}", mean(window.frames.iter().map(|f| f.stages[i])));
    }
    line
}

/// Installs the trace when `GRID_LATENCY_TRACE` asks for it.
pub(crate) fn install(app: &mut App) {
    if mode().is_none() {
        return;
    }
    now_ms();
    app.init_resource::<Stamp>()
        .add_plugins(ExtractResourcePlugin::<Stamp>::default())
        .add_systems(PreUpdate, sampled.after(crate::input::sample))
        .add_systems(FixedFirst, tick_begin)
        .add_systems(FixedLast, tick_end)
        .add_systems(
            Last,
            (
                main_end.before(crate::refresh_pace::pace),
                paced.after(crate::refresh_pace::pace),
            ),
        );
    let Some(render) = app.get_sub_app_mut(RenderApp) else {
        return;
    };
    render
        .init_resource::<Marks>()
        .init_resource::<Window>()
        .add_systems(
            Render,
            (
                render_start.before(RenderSystems::ExtractCommands),
                acquired.in_set(RenderSystems::PrepareViews).after(prepare_windows),
                presented.in_set(RenderSystems::Cleanup),
            ),
        )
        .add_systems(
            RenderGraph,
            submit.after(RenderGraphSystems::Render).before(RenderGraphSystems::Submit),
        );
}

fn sampled(mut stamp: ResMut<Stamp>) {
    *stamp = Stamp { seq: stamp.seq + 1, input: now_ms(), ..Stamp::default() };
}

fn tick_begin(mut stamp: ResMut<Stamp>) {
    if stamp.ticks == 0 {
        stamp.tick_begin = now_ms();
    }
}

fn tick_end(mut stamp: ResMut<Stamp>) {
    stamp.tick_end = now_ms();
    stamp.ticks += 1;
}

fn main_end(mut stamp: ResMut<Stamp>, fixed: Res<Time<Fixed>>) {
    stamp.main_end = now_ms();
    stamp.alpha = fixed.overstep_fraction();
}

fn paced(mut stamp: ResMut<Stamp>) {
    stamp.paced = now_ms();
}

fn render_start(mut marks: ResMut<Marks>) {
    *marks = Marks { start: now_ms(), ..Marks::default() };
}

fn acquired(mut marks: ResMut<Marks>) {
    marks.acquired = now_ms();
}

fn submit(mut marks: ResMut<Marks>) {
    marks.submit = now_ms();
}

fn presented(stamp: Option<Res<Stamp>>, marks: Res<Marks>, mut window: ResMut<Window>) {
    let Some(stamp) = stamp else {
        return;
    };
    let now = now_ms();
    let one = frame(&stamp, &marks, now);
    if mode() == Some(true) {
        let stages: Vec<String> = STAGES.iter().zip(one.stages).map(|(n, v)| format!("{n}={v:.3}")).collect();
        println!(
            "latency_frame seq={} ticks={} alpha={:.3} total_ms={:.3} {}",
            stamp.seq,
            stamp.ticks,
            stamp.alpha,
            one.total,
            stages.join(" ")
        );
    }
    window.untick += usize::from(stamp.ticks == 0);
    window.repeated += usize::from(stamp.seq == window.last_seq);
    window.last_seq = stamp.seq;
    window.alpha += f64::from(stamp.alpha);
    window.frames.push(one);
    if window.frames.len() >= WINDOW {
        println!("{}", stats_line(&window));
        *window = Window { last_seq: stamp.seq, ..Window::default() };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stamp(ticks: u32) -> Stamp {
        Stamp {
            seq: 7,
            input: 100.,
            tick_begin: 101.,
            tick_end: 103.,
            ticks,
            main_end: 106.,
            paced: 110.,
            alpha: 0.5,
        }
    }

    #[test]
    fn a_frame_splits_its_latency_into_chained_stages() {
        let marks = Marks { start: 115., acquired: 117., submit: 121. };
        let one = frame(&stamp(2), &marks, 122.);
        assert_eq!(one.stages, [3., 3., 4., 5., 2., 4., 1.]);
        assert_eq!(one.total, 22.);
        assert_eq!(one.stages.iter().sum::<f64>(), one.total);
        // No tick consumed the sample: the main stage counts from the input.
        let untick = frame(&stamp(0), &marks, 122.);
        assert!(untick.stages[0].is_nan());
        assert_eq!(untick.stages[1], 6.);
        assert_eq!(untick.stages[1..].iter().sum::<f64>(), untick.total);
    }

    #[test]
    fn the_stats_line_reports_quantiles_and_stage_means() {
        let marks = Marks { start: 115., acquired: 117., submit: 121. };
        let mut window = Window::default();
        for present in [122., 124., 130.] {
            window.frames.push(frame(&stamp(1), &marks, present));
            window.alpha += 0.5;
        }
        let line = stats_line(&window);
        assert!(line.contains("frames=3 untick=0 repeated=0 alpha=0.500"), "{line}");
        assert!(line.contains("p50_ms=24.000 p90_ms=30.000 p99_ms=30.000 max_ms=30.000"), "{line}");
        assert!(line.contains(" tick=3.000 main=3.000 pace=4.000 wait=5.000 acquire=2.000 submit=4.000 present=4.333"), "{line}");
    }

    #[test]
    fn main_world_systems_follow_one_sample_through_its_ticks() {
        let mut app = App::new();
        app.init_resource::<Stamp>()
            .init_resource::<Time<Fixed>>()
            .add_systems(Update, (sampled, tick_begin, tick_end, tick_begin, tick_end, main_end, paced).chain());
        app.update();
        let first = *app.world().resource::<Stamp>();
        assert_eq!((first.seq, first.ticks), (1, 2));
        assert!(first.input <= first.tick_begin && first.tick_begin <= first.tick_end);
        assert!(first.tick_end <= first.main_end && first.main_end <= first.paced);
        app.update();
        assert_eq!(app.world().resource::<Stamp>().seq, 2);
    }
}
