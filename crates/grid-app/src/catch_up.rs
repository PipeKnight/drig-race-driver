//! How many 16 ms ticks a rendered frame may run (docs/FRAME_STEPPING.md
//! section 5). Four, the owner's choice of F544: a tick near 16 ms must not
//! feed longer frames with more ticks. Below 15.6 FPS the race then runs in
//! slow motion. A phone therefore gets up to [`SLOW_TICKS`] while its frames
//! stay that long and its ticks are cheap (owner, 25 December 2026). One long
//! frame, after a load for example, still runs four. A set
//! `max_ticks_per_frame` is a fixed limit, for comparisons.

use super::*;
use std::time::Instant;

/// The catch-up cap of the interactive app, in fixed ticks per frame.
pub(crate) const MAX_TICKS_PER_FRAME: u32 = 4;
/// The cap while a phone's frames are too long for four ticks.
const SLOW_TICKS: u32 = 8;
/// Frames must ask for the other cap this long before it changes.
const HOLD: Duration = Duration::from_millis(500);
/// The most one frame adds to that time, so that a few frames have to agree.
const FRAME_COUNTS: Duration = Duration::from_millis(125);
/// Seconds of a tick above which the cap returns to four at once.
const TICK_MOST: f32 = 0.008;
/// Seconds of a tick up to which the cap may rise. The gap to [`TICK_MOST`]
/// keeps a tick time near the limit from switching back and forth.
const TICK_RAISE: f32 = 0.006;
/// The newest frame's share in the smoothed tick time: single slow ticks (a
/// crash, a page fault) change nothing, a lasting change counts in 1-2 s.
const TICK_BLEND: f32 = 0.05;
/// The cap stays at four this long after slow ticks took it back.
const REST: Duration = Duration::from_secs(10);

#[derive(Resource, Default)]
struct CatchUp {
    raised: bool,
    /// How long the frames in a row have asked for the other cap.
    held: Duration,
    /// What is left of [`REST`].
    rest: Duration,
    /// Smoothed wall time of a tick, seconds.
    tick: Option<f32>,
    /// The start of this frame's fixed loop, and the race's tick then.
    begin: Option<(Instant, u64)>,
    /// A clock that stands still, so that no busy machine changes a test.
    #[cfg(test)]
    stopped: Option<Instant>,
}

impl CatchUp {
    fn cap(&self) -> u32 {
        if self.raised { SLOW_TICKS } else { MAX_TICKS_PER_FRAME }
    }

    fn now(&self) -> Instant {
        #[cfg(test)]
        if let Some(stopped) = self.stopped {
            return stopped;
        }
        Instant::now()
    }

    /// Takes one frame: its length, its ticks and their wall time.
    fn frame(&mut self, length: Duration, ticks: u32, spent: Duration) {
        if ticks > 0 {
            let now = spent.as_secs_f32() / ticks as f32;
            self.tick = Some(self.tick.map_or(now, |t| t + (now - t) * TICK_BLEND));
        }
        let tick = self.tick.unwrap_or(f32::MAX);
        if self.raised && tick > TICK_MOST {
            (self.raised, self.held, self.rest) = (false, Duration::ZERO, REST);
            return;
        }
        self.rest = self.rest.saturating_sub(length);
        // Frames that need just about four ticks ask for neither change.
        let other = if self.raised {
            ticks < MAX_TICKS_PER_FRAME
        } else {
            ticks >= MAX_TICKS_PER_FRAME && tick <= TICK_RAISE && self.rest.is_zero()
        };
        self.held = if other { self.held + length.min(FRAME_COUNTS) } else { Duration::ZERO };
        if self.held >= HOLD {
            (self.raised, self.held) = (!self.raised, Duration::ZERO);
        }
    }
}

/// A whole number of fixed timesteps (the same Duration as
/// `Time::<Fixed>::from_seconds(DELTA)`).
fn delta_of(ticks: u32) -> Duration {
    Duration::from_secs_f64(f64::from(grid_tools::source_vehicle::DELTA)) * ticks
}

/// Interactive play: caps the fixed ticks per rendered frame. Bevy's default
/// clamp of 250 ms let one slow frame run about 15 catch-up ticks, so a tick
/// near 16 ms collapsed the frame rate (F540). Beyond the cap the game time
/// runs slower than the wall clock. The original takes one step of the frame
/// time per frame instead (A72930); the port keeps its fixed 16 ms tick.
pub(crate) fn cap_catch_up(app: &mut App) {
    let set = settings::diagnostics().max_ticks_per_frame;
    let ticks = set.unwrap_or(MAX_TICKS_PER_FRAME);
    let mut time = app.world_mut().resource_mut::<Time<Virtual>>();
    // 0: Bevy's own clamp, for comparisons.
    if ticks > 0 {
        time.set_max_delta(delta_of(ticks));
    }
    let slow = set.is_none() && mobile::enabled();
    println!(
        "frame_catch_up max_ticks_per_frame={ticks} max_delta_ms={:.1} slow_frames={}",
        time.max_delta().as_secs_f64() * 1000.,
        if slow { SLOW_TICKS } else { ticks }
    );
    if slow {
        install(app, |driving: Option<Res<Driving>>| driving.filter(|d| !d.paused).map(|d| d.runtime.ticks));
    }
}

/// `race` gives the race's tick, none while it is paused. Only its ticks count:
/// before the start the fixed loop runs without a car, in next to no time.
fn install<M>(app: &mut App, race: impl IntoSystem<(), Option<u64>, M> + Copy + 'static) {
    app.init_resource::<CatchUp>().add_systems(
        RunFixedMainLoop,
        (
            race.pipe(begin)
                .after(RunFixedMainLoopSystems::BeforeFixedMainLoop)
                .before(RunFixedMainLoopSystems::FixedMainLoop),
            race.pipe(end)
                .after(RunFixedMainLoopSystems::FixedMainLoop)
                .before(RunFixedMainLoopSystems::AfterFixedMainLoop),
        ),
    );
}

fn begin(tick: In<Option<u64>>, mut c: ResMut<CatchUp>) {
    c.begin = tick.map(|tick| (c.now(), tick));
}

/// The new cap holds from the next frame's clock update.
fn end(tick: In<Option<u64>>, mut c: ResMut<CatchUp>, real: Res<Time<Real>>, mut time: ResMut<Time<Virtual>>) {
    let (Some((begin, first)), Some(last)) = (c.begin.take(), *tick) else {
        return;
    };
    let (before, spent) = (c.raised, c.now() - begin);
    c.frame(real.delta(), last.saturating_sub(first) as u32, spent);
    if c.raised != before {
        time.set_max_delta(delta_of(c.cap()));
        println!(
            "frame_catch_up max_ticks_per_frame={} tick_ms={:.1} frame_ms={:.1}",
            c.cap(),
            c.tick.unwrap_or(0.) * 1000.,
            real.delta().as_secs_f64() * 1000.
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::time::TimeUpdateStrategy;

    const MS: Duration = Duration::from_millis(1);

    /// The fixed loop's ticks, and the race's: it starts when told to.
    #[derive(Resource, Default)]
    struct Ticks(u32, Option<u64>);

    fn app() -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(Time::<Fixed>::from_seconds(f64::from(grid_tools::source_vehicle::DELTA)))
            .init_resource::<Ticks>()
            .add_systems(FixedUpdate, |mut n: ResMut<Ticks>| {
                n.0 += 1;
                n.1 = n.1.map(|t| t + 1);
            });
        app.world_mut().resource_mut::<Time<Virtual>>().set_max_delta(delta_of(MAX_TICKS_PER_FRAME));
        install(&mut app, |n: Res<Ticks>| Some(n.1.unwrap_or(0)));
        app.world_mut().resource_mut::<CatchUp>().stopped = Some(Instant::now());
        app.world_mut().resource_mut::<Ticks>().1 = Some(0);
        // The first update only starts the clocks.
        app.insert_resource(TimeUpdateStrategy::ManualDuration(MS));
        app.update();
        app
    }

    /// The ticks of `frames` frames of `length`.
    fn run(app: &mut App, length: Duration, frames: u32) -> u32 {
        app.insert_resource(TimeUpdateStrategy::ManualDuration(length));
        app.world_mut().resource_mut::<Ticks>().0 = 0;
        for _ in 0..frames {
            app.update();
        }
        app.world().resource::<Ticks>().0
    }

    /// On the app's own clocks: 80 ms frames start with four ticks, keep up
    /// with the wall clock after half a second, and a quick stretch brings the
    /// four back.
    #[test]
    fn long_frames_get_more_ticks_and_quick_ones_take_them_back() {
        let mut app = app();
        assert_eq!(run(&mut app, 80 * MS, 5), 20);
        run(&mut app, 80 * MS, 3);
        assert!(app.world().resource::<CatchUp>().raised);
        // 100 frames of 80 ms are 500 ticks: full speed.
        let ticks = run(&mut app, 80 * MS, 100);
        assert!((499..=501).contains(&ticks), "{ticks}");
        // Never more than eight, however long the frame.
        assert!(run(&mut app, 3000 * MS, 1) <= 8);
        run(&mut app, 33 * MS, 20);
        assert!(!app.world().resource::<CatchUp>().raised);
        assert!(run(&mut app, 3000 * MS, 1) <= 4);
    }

    /// Ticks before the start simulate no car: they cost nothing and say
    /// nothing about the race.
    #[test]
    fn the_wait_before_the_start_does_not_count() {
        let mut app = app();
        app.world_mut().resource_mut::<Ticks>().1 = None;
        assert_eq!(run(&mut app, 80 * MS, 50), 200);
        let c = app.world().resource::<CatchUp>();
        assert!(!c.raised && c.tick.is_none());
        app.world_mut().resource_mut::<Ticks>().1 = Some(0);
        run(&mut app, 80 * MS, 8);
        assert!(app.world().resource::<CatchUp>().raised);
    }

    /// One long frame, or a few of them between quick ones, change nothing.
    #[test]
    fn single_long_frames_keep_four() {
        let mut app = app();
        for _ in 0..40 {
            assert!(run(&mut app, 3000 * MS, 1) <= 4);
            run(&mut app, 100 * MS, 2);
            run(&mut app, 16 * MS, 3);
            assert!(!app.world().resource::<CatchUp>().raised);
        }
    }

    /// How often the cap changes over frames of (length, ticks asked, tick ms).
    fn changes(c: &mut CatchUp, frames: impl Iterator<Item = (u64, f32)>) -> u32 {
        let (mut changes, mut owed) = (0, 0f32);
        for (length, tick) in frames {
            owed += (length as f32).min(16. * c.cap() as f32);
            let ticks = (owed / 16.) as u32;
            owed -= ticks as f32 * 16.;
            let before = c.raised;
            c.frame(length as u32 * MS, ticks, Duration::from_secs_f32(ticks as f32 * tick / 1000.));
            changes += u32::from(c.raised != before);
        }
        changes
    }

    /// Frames around the four-tick length and ticks around the limit settle
    /// instead of switching to and fro.
    #[test]
    fn the_cap_does_not_flutter() {
        for lengths in [[62, 62], [64, 64], [65, 65], [66, 60], [70, 58], [80, 50]] {
            let mut c = CatchUp::default();
            let n = changes(&mut c, (0..2000).map(|i| (lengths[i % 2], 4.)));
            assert!(n <= 1, "{lengths:?}: {n} changes");
        }
        for ticks in [[5., 5.], [7., 7.], [8., 7.], [9., 6.], [8.5, 7.6]] {
            let mut c = CatchUp::default();
            let n = changes(&mut c, (0..2000).map(|i| (90, ticks[i % 2])));
            assert!(n <= 1, "tick {ticks:?}: {n} changes");
        }
        // Half an hour with tick times that scatter by 3 ms to both sides, and
        // every fiftieth three times as long.
        let mut seed = 5u32;
        for mean in [4., 5., 5.5, 6., 6.5, 7., 8., 9.] {
            let mut c = CatchUp::default();
            let n = changes(&mut c, (0..20_000).map(|_| {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                let tick = mean - 3. + ((seed >> 8) % 6001) as f32 / 1000.;
                (90, if (seed >> 8).is_multiple_of(50) { tick * 3. } else { tick })
            }));
            assert!(n <= 20, "mean tick {mean}: {n} changes");
        }
    }

    /// Slow ticks never raise the cap, and a raised cap falls within a few
    /// frames when the ticks become slow.
    #[test]
    fn slow_ticks_keep_or_restore_four() {
        let mut c = CatchUp::default();
        assert_eq!(changes(&mut c, (0..500).map(|_| (90, 9.))), 0);
        assert!(!c.raised);
        let mut c = CatchUp::default();
        assert_eq!(changes(&mut c, (0..20).map(|_| (90, 4.))), 1);
        assert!(c.raised);
        assert_eq!(changes(&mut c, (0..25).map(|_| (90, 12.))), 1);
        assert!(!c.raised);
        // Quick ticks again: not before the rest is over.
        assert_eq!(changes(&mut c, (0..100).map(|_| (90, 2.))), 0);
        assert_eq!(changes(&mut c, (0..40).map(|_| (90, 2.))), 1);
        assert!(c.raised);
    }
}
