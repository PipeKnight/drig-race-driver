//! Race standings and classification for a shared-world event, following the
//! original race manager where it is recovered (docs/RACE_RULES_RESEARCH.md):
//!
//! - a car finishes on the line crossing that completes the event's laps,
//!   lapped cars included; a single-player lap race is over once every car
//!   has finished [V 0x912170, 0x90e1b0 type 1];
//! - finished cars rank by finish time ahead of every unfinished car, and
//!   unfinished cars rank by race progress [V 0x908cf0];
//! - when the race is ended early ([`Standings::finalize`]), a car still
//!   racing above 5 mph gets its remaining distance estimated, a slower one
//!   and an unfinished human are retired [V 0x90fcd0, 0x911f30];
//! - the chequered flag is shown when the leader is on the last lap within
//!   250 m of the line [V 0x94aa70, rules.xml end_race].
//!
//! A time-limited race (the original's race type 3, Le Mans) is over when its
//! time limit expires: nobody finishes at the line, laps count up to the
//! event laps (unlimited for 0 or 52+), every car still racing at expiry is
//! classified, and classified cars rank by race progress [V 0x669700,
//! 0x912170, 0x90E1B0, 0x90F880, 0x908CF0; docs/LE_MANS.md §2].
//!
//! Race progress is the distance along the AI racing line from the
//! start-finish line, unwrapped tick by tick (the original uses its own lap
//! count plus lap fraction). A car ended early is estimated lap by lap with
//! the circuit race's lap estimator when one is attached (0x67FFB0,
//! [`crate::virtual_race::LapEstimator`]); without one the AUTHORED
//! mean-speed estimate.
use crate::ai_driver::Line;
use crate::virtual_race::{LapEstimator, LapRecord, micros, seconds};

/// Below this speed a car still racing at the end is retired instead of
/// estimated: 5 mph (0xCB093C converted by 0xA7DDB0, x 1.609344 / 3.6).
pub const FINALIZE_MINIMUM_SPEED: f64 = 5. * 1.609_344 / 3.6;
/// rules.xml `end_race distance_to_line` (single_race rule set).
pub const END_RACE_DISTANCE: f64 = 250.;
/// Event lap counts of 0 or at least 52 mean unlimited laps (counted up to
/// 50 internally) [V 0x90E020].
pub const UNLIMITED_LAPS: u32 = 52;

/// Why a car left the race.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Out {
    /// Below 5 mph when the race was ended [V].
    Stopped,
    /// Terminal damage (wheel, engine or gearbox failure) [V for the human:
    /// the wrecked screen retires; AI cars retired on it are AUTHORED].
    Wrecked,
    /// Retired by the player, or a human still racing when the race ended [V].
    Retired,
    /// Disqualified (Demolition Derby: 0x9E64E0(6, 0) for a flipped player
    /// or an AI car that stopped; docs/DEMOLITION_DERBY.md) [V].
    Disqualified,
}

/// Classification state of one car.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Racing,
    Finished,
    /// Finish time estimated when the race was ended (in a time-limited
    /// race: distance projected to the limit, entry +0xBF4).
    Estimated,
    Out(Out),
}

/// Flag shown for the race leader.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flag {
    Chequered,
}

#[derive(Clone, Debug)]
struct Car {
    distance: f64,
    last_arc: f64,
    finish: Option<f64>,
    status: Status,
    /// Race time at each completed lap (distance past k line lengths).
    laps: Vec<f64>,
}

#[derive(Clone, Debug)]
pub struct Standings {
    laps: u32,
    length: f64,
    start_arc: f64,
    cars: Vec<Car>,
    finalized: bool,
    /// [`Self::hold_end`]: the race goes on although nobody may be racing.
    held: bool,
    /// Real time limit (s) of a time-limited race (race type 3).
    limit: Option<f64>,
    /// The circuit race's lap estimator (0x67FFB0) for cars ended early;
    /// without one the AUTHORED mean-speed estimate.
    estimator: Option<LapEstimator>,
    /// Point-to-point Results use the progress track's signed fraction and
    /// pass no previous lap or clamp flag (0x63C830).
    run_estimate: Option<RunEstimate>,
    /// The route's progress line and each car's tracker on it: the race
    /// distances (0x908CF0 ranks by them). `None` measures along the AI
    /// racing line instead.
    track: Option<Track>,
}

#[derive(Clone, Debug)]
struct Track {
    line: grid_world::reset_lines::TrackerLine,
    cars: Vec<grid_world::reset_lines::Tracker>,
}

impl Track {
    fn place(&mut self, positions: &[[f32; 3]]) {
        self.cars.clear();
        self.cars.resize_with(positions.len(), Default::default);
        self.advance(positions);
    }
    fn advance(&mut self, positions: &[[f32; 3]]) {
        for (car, &p) in self.cars.iter_mut().zip(positions) {
            car.update(&self.line, p);
        }
    }
}

#[derive(Clone, Debug)]
struct RunEstimate {
    lap: LapEstimator,
    line: grid_world::reset_lines::TrackerLine,
    distance: f32,
    entries: Vec<RunEntry>,
}

#[derive(Clone, Debug, Default)]
struct RunEntry {
    tracker: grid_world::reset_lines::Tracker,
    /// Port race clock sampled while this entrant's lap is still live.
    elapsed: f64,
}

impl RunEstimate {
    fn fraction(&self, car: usize) -> f32 {
        (self.entries[car].tracker.distance / self.distance).clamp(0., 1.)
    }

    fn seconds(estimator: &mut LapEstimator, fraction: f32, elapsed: f64) -> f64 {
        let mut lap = LapRecord::new(micros(elapsed));
        estimator.estimate(&mut lap, 1., None, fraction, false);
        seconds(lap.total)
    }
}

/// The race estimator needs the signed progress line around the assigned
/// start split. The reset line is trimmed to the first point after that
/// split, which can make a car still on the grid look as if it has advanced.
pub fn run_estimate_line(
    root: &std::path::Path,
    route: &crate::route::Route,
    finish: f32,
) -> Result<Option<crate::source_vehicle::player_reset::ResetLine>, Box<dyn std::error::Error>> {
    use grid_formats::progress::SplitKind;
    use grid_world::reset_lines::TrackerLine;

    let progress = crate::lap_progress::read_route(root, route)?;
    let run = progress.routes.get(usize::from(route.subroute())).ok_or("run estimator subroute missing")?;
    let gates_of = |kind| -> Vec<usize> { run.splits.iter().filter(|s| s.kind == kind).map(|s| s.gate).collect() };
    let (start, _) = crate::lap_progress::run_ends(&gates_of(SplitKind::Start), &gates_of(SplitKind::Finish), run.reverse)?;
    let origin = progress.gates[start].distance;
    let sign = if run.reverse { -1. } else { 1. };
    let mut points: Vec<_> = progress.points.iter().map(|point| {
        (point.position, (point.distance - origin) * sign)
    }).collect();
    let mut gates: Vec<_> = progress.gates.iter().map(|gate| {
        (gate.left, gate.right, (gate.distance - origin) * sign)
    }).collect();
    if run.reverse {
        points.reverse();
        gates.reverse();
    }
    Ok(TrackerLine::new(&points, false, run.reverse, finish).map(|line| {
        let line = line.with_gates(&gates);
        crate::source_vehicle::player_reset::ResetLine { line, finish: Some(finish) }
    }))
}

/// The line a race on `route` is measured on ([`Standings::with_track`]):
/// the circuit's progress line from its finish, or a point-to-point run's
/// signed line, on which cars gridded behind the start gate still differ.
pub fn track_line(
    root: &std::path::Path,
    route: &crate::route::Route,
    progress: &grid_formats::progress::Progress,
) -> Result<Option<crate::source_vehicle::player_reset::ResetLine>, Box<dyn std::error::Error>> {
    if progress.kind == grid_formats::progress::TrackKind::PointToPoint {
        run_estimate_line(root, route, progress.total_distance)
    } else {
        Ok(crate::source_vehicle::player_reset::ResetLine::from_progress(progress))
    }
}

/// `m:ss.mmm`.
pub fn format_time(seconds: f64) -> String {
    let milliseconds = (seconds.max(0.) * 1000.).round() as u64;
    format!(
        "{}:{:02}.{:03}",
        milliseconds / 60000,
        milliseconds / 1000 % 60,
        milliseconds % 1000
    )
}

/// Le Mans results time `MM:SS.cc` with total minutes (`%02u:%02u.%02u`,
/// 0x908860; 24 h prints as `1440:00.00`), `--:--:--` for zero [V 0x53FE10].
pub fn format_lemans_time(seconds: f64) -> String {
    let centiseconds = (seconds.max(0.) * 100.).round() as u64;
    if centiseconds == 0 {
        return "--:--:--".into();
    }
    format!(
        "{:02}:{:02}.{:02}",
        centiseconds / 6000,
        centiseconds / 100 % 60,
        centiseconds % 100
    )
}

fn wrap(delta: f64, length: f64) -> f64 {
    (delta + length / 2.).rem_euclid(length) - length / 2.
}

/// Zero-based grid slot from an event's one-based `base` and `range`
/// (event_track_pool player_grid_position_base/range, event_driver_grid_position
/// grid_position_base/range) in a field of `field` cars [V 0x5BE470, 0x5C2AC0]:
/// base is clamped to the field, range to the slots behind it, and the slot is
/// base - 1 plus `draw(range)`, the original's random integer below `range`
/// (0xA683E0; exclusive upper bound [I]).
pub fn grid_slot(base: u32, range: u32, field: usize, draw: impl FnOnce(u32) -> u32) -> usize {
    let first = (base.max(1) as usize).min(field.max(1)) - 1;
    let range = (range as usize).min(field.saturating_sub(first));
    if range > 0 {
        first + (draw(range as u32) as usize).min(range - 1)
    } else {
        first
    }
}

/// 0x90FCD0 for an AI car still racing: estimate the lap it is on and each
/// lap still to run (skill 1.0, 0x916FE0), add them to its laps and finish
/// it at the sum of its lap times. The lap it is on carries the time since
/// its last line crossing and the fraction of the line length covered since
/// (0 before the first crossing) [I: the original's entry +0x70 lap
/// fraction from its own track tracker].
fn estimate_laps(
    estimator: &mut LapEstimator,
    car: &mut Car,
    (laps, length): (u32, f64),
    time: f64,
    unfinished_human: bool,
) {
    let done = car.laps.len();
    let start = car.laps.last().copied().unwrap_or(0.);
    let mut previous = (done > 0).then(|| {
        let before = if done > 1 { car.laps[done - 2] } else { 0. };
        LapRecord::new(micros(start - before))
    });
    let mut fraction = (car.distance / length - done as f64).clamp(0., 1.) as f32;
    let mut lap = LapRecord::new(micros(time - start));
    let mut total = micros(start);
    for _ in done..laps as usize {
        estimator.estimate(&mut lap, 1., previous.as_ref(), fraction, unfinished_human);
        total = total.wrapping_add(lap.total);
        car.laps.push(seconds(total));
        previous = Some(std::mem::take(&mut lap));
        fraction = 0.;
    }
    car.finish = Some(seconds(total));
}

/// 0x90F880 in a timed race for an AI car still racing when the human ended
/// early: estimate the lap it is on and the laps after it (skill 1.0) and add
/// them while they end before `limit`; the lap the limit falls in adds the
/// covered fraction, `(limit - lap start) / lap time` [V], interpolated from
/// the car's place at `time` on the lap it is on [I]. Laps past the event's
/// lap cap add distance but no lap times (`progress` caps them).
fn estimate_until(
    estimator: &mut LapEstimator,
    car: &mut Car,
    (length, cap): (f64, Option<usize>),
    time: f64,
    limit: f64,
) {
    /// A guard against a degenerate estimate; 24 h of 30 s laps is 2,880.
    const MAX_LAPS: usize = 100_000;
    let done = car.laps.len();
    let mut start = car.laps.last().copied().unwrap_or(0.);
    let mut previous = (done > 0).then(|| {
        let before = if done > 1 { car.laps[done - 2] } else { 0. };
        LapRecord::new(micros(start - before))
    });
    let mut fraction = (car.distance / length - done as f64).clamp(0., 1.);
    let (mut from, mut laps) = (time, done as f64);
    let mut lap = LapRecord::new(micros(time - start));
    for _ in 0..MAX_LAPS {
        estimator.estimate(&mut lap, 1., previous.as_ref(), fraction as f32, true);
        let end = start + seconds(lap.total);
        if end > limit || end <= from {
            if end > from {
                fraction += (1. - fraction) * (limit - from) / (end - from);
            }
            car.distance = (laps + fraction.clamp(0., 1.)) * length;
            return;
        }
        laps += 1.;
        if cap.is_none_or(|cap| car.laps.len() < cap) {
            car.laps.push(end);
        }
        (start, from, fraction) = (end, end, 0.);
        previous = Some(std::mem::take(&mut lap));
    }
    car.distance = laps * length;
}

impl Standings {
    /// `start` is a point on the start-finish line; `positions` are the cars' grid positions.
    pub fn new(line: &Line, laps: u32, start: [f32; 3], positions: &[[f32; 3]]) -> Self {
        let length = f64::from(line.length);
        let start_arc = f64::from(line.arc(start));
        let mut standings = Self {
            laps,
            length,
            start_arc,
            cars: Vec::new(),
            finalized: false,
            held: false,
            limit: None,
            estimator: None,
            run_estimate: None,
            track: None,
        };
        standings.reset(line, positions);
        standings
    }

    /// Standings of a point-to-point run (one "lap" from `start` to
    /// `finish`, both points on the open line): the target is the line
    /// distance between them instead of the line length. [D] Touge events
    /// run one lap (`event_track_pool.num_laps` 1).
    pub fn new_run(line: &Line, start: [f32; 3], finish: [f32; 3], positions: &[[f32; 3]]) -> Self {
        let start_arc = f64::from(line.arc(start));
        let length = (f64::from(line.arc(finish)) - start_arc).max(1.);
        let mut standings = Self {
            laps: 1,
            length,
            start_arc,
            cars: Vec::new(),
            finalized: false,
            held: false,
            limit: None,
            estimator: None,
            run_estimate: None,
            track: None,
        };
        standings.reset(line, positions);
        standings
    }

    /// Restart from grid positions (cars behind the line start below zero).
    pub fn reset(&mut self, line: &Line, positions: &[[f32; 3]]) {
        self.finalized = false;
        self.held = false;
        if let Some(run) = &mut self.run_estimate {
            run.entries.resize(positions.len(), RunEntry::default());
            run.entries.fill(RunEntry::default());
            for (entry, &position) in run.entries.iter_mut().zip(positions) {
                entry.tracker.update(&run.line, position);
            }
        }
        if let Some(track) = &mut self.track {
            track.place(positions);
        }
        let origin = if self.track.is_some() { 0. } else { self.start_arc };
        self.cars = self
            .arcs(line, positions)
            .into_iter()
            .map(|arc| {
                Car {
                    distance: wrap(arc - origin, self.length),
                    last_arc: arc,
                    finish: None,
                    status: Status::Racing,
                    laps: Vec::new(),
                }
            })
            .collect();
    }

    /// Measure the race on the route's progress line, as the original does:
    /// a circuit from its finish around the lap, a point-to-point run from
    /// its start gate to `finish`. Each car keeps its own place on the line
    /// from tick to tick ([`grid_world::reset_lines::Tracker`]). A line
    /// without gates changes nothing.
    pub fn with_track(
        mut self,
        line: &Line,
        track: &crate::source_vehicle::player_reset::ResetLine,
        positions: &[[f32; 3]],
    ) -> Self {
        // The finish gate can be the open line's last one, where the
        // trackpos stops: a millimetre keeps rounding from holding it short.
        let length = track.finish.map_or(track.line.length(), |finish| finish - 1e-3);
        if track.line.gate_count() >= 2 && length > 0. {
            self.length = f64::from(length);
            self.track = Some(Track { line: track.line.clone(), cars: Vec::new() });
            self.reset(line, positions);
        }
        self
    }

    /// Where each car is on the line the race is measured on.
    fn arcs(&self, line: &Line, positions: &[[f32; 3]]) -> Vec<f64> {
        match &self.track {
            Some(track) => track.cars.iter().map(|car| f64::from(car.distance)).collect(),
            None => positions.iter().map(|&p| f64::from(line.arc(p))).collect(),
        }
    }

    /// Standings on an abstract loop of `length` m with the cars at the given
    /// distances from the line (arc = distance mod length): tests and tools
    /// that drive [`Self::step_arcs`] directly.
    pub fn on_loop(laps: u32, length: f64, distances: &[f64]) -> Self {
        Self {
            laps,
            length,
            start_arc: 0.,
            cars: distances
                .iter()
                .map(|&d| Car {
                    distance: d,
                    last_arc: d.rem_euclid(length),
                    finish: None,
                    status: Status::Racing,
                    laps: Vec::new(),
                })
                .collect(),
            finalized: false,
            held: false,
            limit: None,
            estimator: None,
            run_estimate: None,
            track: None,
        }
    }

    /// A time-limited race (race type 3) of `seconds` real race time from GO:
    /// over when the race time reaches it, no finish at the line [V].
    pub fn with_time_limit(mut self, seconds: f64) -> Self {
        self.limit = (seconds.is_finite() && seconds > 0.).then_some(seconds);
        self
    }

    /// Estimate the cars ended early with the circuit race's lap estimator
    /// (0x67FFB0) instead of the AUTHORED mean race speed.
    pub fn with_estimator(mut self, estimator: LapEstimator) -> Self {
        // A missing world record is -1 s. It is not a lap: converting a
        // negative estimate to unsigned microseconds would wrap. Keep the
        // mean-speed fallback for events without a usable timing source.
        self.estimator = (estimator.base > 0).then_some(estimator);
        self
    }

    /// Set up a single-leg estimator using the selected subroute's progress
    /// line (0x90D850). The standings keep their existing finish clock and
    /// ranking; these track distances are used only for the estimate.
    pub fn with_run_estimator(
        mut self,
        lap: LapEstimator,
        progress: crate::source_vehicle::player_reset::ResetLine,
        positions: &[[f32; 3]],
    ) -> Self {
        if let Some(distance) = progress.finish.filter(|distance| *distance > 0.) {
            let mut entries = vec![RunEntry::default(); self.cars.len()];
            for (entry, &position) in entries.iter_mut().zip(positions) {
                entry.tracker.update(&progress.line, position);
            }
            self.run_estimate = Some(RunEstimate { lap, line: progress.line, distance, entries });
        }
        self
    }

    /// The real time limit (s) of a time-limited race.
    pub fn time_limit(&self) -> Option<f64> {
        self.limit
    }

    /// Laps a time-limited race counts: the event laps, unlimited for 0 or
    /// [`UNLIMITED_LAPS`]+ [V 0x90E020, 0x912170].
    fn lap_cap(&self) -> Option<usize> {
        (self.laps > 0 && self.laps < UNLIMITED_LAPS).then_some(self.laps as usize)
    }

    /// [`Self::update`] with the cars' arc positions along the line.
    pub fn step_arcs(&mut self, arcs: &[f64], time: f64, external: &[usize]) {
        self.step(arcs, time, external);
    }

    pub fn laps(&self) -> u32 {
        self.laps
    }
    pub fn len(&self) -> usize {
        self.cars.len()
    }
    pub fn is_empty(&self) -> bool {
        self.cars.is_empty()
    }
    fn target(&self) -> f64 {
        f64::from(self.laps) * self.length
    }

    /// Advance with the cars' current positions at race time `time` (s from GO).
    /// Cars listed in `external` finish only through [`Self::finish`] or
    /// [`Self::line_crossing`] (every car with lap timing).
    pub fn update(&mut self, line: &Line, positions: &[[f32; 3]], time: f64, external: &[usize]) {
        if let Some(run) = &mut self.run_estimate {
            for ((entry, car), &position) in run.entries.iter_mut().zip(&self.cars).zip(positions) {
                entry.tracker.update(&run.line, position);
                // 0x90E870 stops writing a non-racing entrant's lap clock.
                // The progress tracker used by 0x63C830 is separate.
                if car.status == Status::Racing {
                    entry.elapsed = time;
                }
            }
        }
        if let Some(track) = &mut self.track {
            track.advance(positions);
        }
        let arcs = self.arcs(line, positions);
        self.step(&arcs, time, external);
    }

    /// [`Self::update`] with the cars' arc positions along the line.
    fn step(&mut self, arcs: &[f64], time: f64, external: &[usize]) {
        let timed = self.limit.is_some();
        if timed && self.finalized {
            return;
        }
        let target = self.target();
        let cap = if timed {
            self.lap_cap()
        } else {
            Some(self.laps as usize)
        };
        for (i, (car, &arc)) in self.cars.iter_mut().zip(arcs).enumerate() {
            if car.status != Status::Racing {
                continue;
            }
            car.distance += wrap(arc - car.last_arc, self.length);
            car.last_arc = arc;
            while cap.is_none_or(|c| car.laps.len() < c)
                && car.distance >= (car.laps.len() + 1) as f64 * self.length
            {
                car.laps.push(time);
            }
            // [V 0x912170] no finish at the line in a time-limited race.
            if !timed && car.distance >= target && !external.contains(&i) {
                car.finish = Some(time);
                car.status = Status::Finished;
            }
        }
        // [V 0x90E1B0 type 3, 0x90F880] at the limit the race ends at once and
        // every car still racing is classified with the limit as its time.
        if let Some(limit) = self.limit
            && time >= limit
        {
            for car in &mut self.cars {
                if car.status == Status::Racing {
                    car.finish = Some(limit);
                    car.status = Status::Finished;
                }
            }
            self.finalized = true;
        }
    }

    /// Race progress of `car` in laps: completed laps (capped at the counted
    /// laps in a time-limited race) plus the fraction of the current lap
    /// (the original's vf18, laps + lap fraction).
    pub fn progress(&self, car: usize) -> f64 {
        let laps = self.cars[car].distance / self.length;
        match (self.limit, self.lap_cap()) {
            (Some(_), Some(cap)) if laps >= cap as f64 => cap as f64 + laps.fract(),
            _ => laps,
        }
    }

    /// A car finishes (the player through its lap timing); ignored in a
    /// time-limited race, where nobody finishes at the line [V].
    pub fn finish(&mut self, car: usize, time: f64) {
        if self.limit.is_none()
            && let Some(c) = self.cars.get_mut(car)
            && c.status == Status::Racing
        {
            c.finish = Some(time);
            c.status = Status::Finished;
        }
    }

    /// A lap-timing line crossing that completes lap `number` of `car`: the car
    /// finishes when it completes the event laps [V 0x912170: every car's
    /// laps come from its line crossings]. Cars with lap timing are passed
    /// to [`Self::update`] as `external`, so the racing-line distance never
    /// finishes them: from a wide, slanted start gate (Okutama route 2) that
    /// distance runs out before the car reaches the gate.
    pub fn line_crossing(&mut self, car: usize, number: u32, time: f64) {
        if number >= self.laps {
            self.finish(car, time);
        }
    }

    /// Take a car still racing out of the race.
    pub fn retire(&mut self, car: usize, why: Out) {
        if let Some(c) = self.cars.get_mut(car)
            && c.status == Status::Racing
        {
            c.status = Status::Out(why);
        }
    }

    /// End the race at `time` (the original's finalisation when a race is
    /// skipped, retired from or left). `speeds` are the cars' speeds (m/s) and
    /// `humans` the human-driven cars.
    ///
    /// - A human still racing is retired [V].
    /// - If a human did not finish, every other car still racing is estimated;
    ///   otherwise only cars above [`FINALIZE_MINIMUM_SPEED`] are, and the rest
    ///   are retired as stopped [V].
    /// - Estimate: with a lap estimator ([`Self::with_estimator`]) the
    ///   original's lap by lap prediction [V 0x90FCD0, 0x67FFB0]; without one
    ///   (AUTHORED) the remaining distance at the car's mean race speed so
    ///   far, or its current speed (floor 1 m/s) before it has covered any.
    pub fn finalize(&mut self, speeds: &[f64], time: f64, humans: &[usize]) {
        if let Some(limit) = self.limit {
            self.finalize_timed(speeds, time, limit, humans);
            return;
        }
        let target = self.target();
        let (laps, length) = (self.laps, self.length);
        let human_unfinished = humans.iter().any(|&h| {
            self.cars
                .get(h)
                .is_some_and(|c| !matches!(c.status, Status::Finished))
        });
        for (i, (car, &speed)) in self.cars.iter_mut().zip(speeds).enumerate() {
            if car.status != Status::Racing {
                continue;
            }
            if humans.contains(&i) {
                car.status = Status::Out(Out::Retired);
            } else if !(human_unfinished || speed > FINALIZE_MINIMUM_SPEED) {
                car.status = Status::Out(Out::Stopped);
            } else if let Some(run) = &mut self.run_estimate {
                let fraction = run.fraction(i);
                car.finish = Some(RunEstimate::seconds(&mut run.lap, fraction, time));
                car.status = Status::Estimated;
            } else if let Some(estimator) = self.estimator.as_mut() {
                estimate_laps(estimator, car, (laps, length), time, human_unfinished);
                car.status = Status::Estimated;
            } else {
                let mean = if car.distance > 0. && time > 0. {
                    car.distance / time
                } else {
                    speed
                };
                car.finish = Some(time + (target - car.distance).max(0.) / mean.max(1.));
                car.status = Status::Estimated;
            }
        }
        self.finalized = true;
    }

    /// Time-limited finalisation [V 0x911F30, 0x90F880]: at or past the limit
    /// every car still racing is classified with the limit as its time; a
    /// human ending the race early retires and every AI car still racing is
    /// projected to the limit and marked estimated. Projection: with a lap
    /// estimator the original's estimator laps until the limit, the last one
    /// as a fraction [V 0x90F880, 0x67FFB0]; without one (AUTHORED, as in
    /// [`Self::finalize`]) the car's mean race speed so far.
    fn finalize_timed(&mut self, speeds: &[f64], time: f64, limit: f64, humans: &[usize]) {
        let short = time < limit;
        let (length, cap) = (self.length, self.lap_cap());
        for (i, (car, &speed)) in self.cars.iter_mut().zip(speeds).enumerate() {
            if car.status != Status::Racing {
                continue;
            }
            if !short {
                car.finish = Some(limit);
                car.status = Status::Finished;
            } else if humans.contains(&i) {
                car.status = Status::Out(Out::Retired);
            } else if let Some(estimator) = self.estimator.as_mut() {
                estimate_until(estimator, car, (length, cap), time, limit);
                car.finish = Some(limit);
                car.status = Status::Estimated;
            } else {
                let mean = if car.distance > 0. && time > 0. {
                    car.distance / time
                } else {
                    speed
                };
                car.distance += (limit - time) * mean.max(0.);
                car.finish = Some(limit);
                car.status = Status::Estimated;
            }
        }
        self.finalized = true;
    }

    /// The race is over: ended with [`Self::finalize`], or no car is still
    /// racing (every car finished, or finished or out).
    pub fn over(&self) -> bool {
        !self.held && (self.finalized || self.cars.iter().all(|c| c.status != Status::Racing))
    }

    /// Keep the race going ([`Self::over`] is false) until [`Self::release_end`]:
    /// the player's car is wrecked and the wreck screen has not opened yet. The
    /// original has no freeze there and ends the race only from that screen
    /// (0x585E00), so until then its cars drive on and may finish.
    pub fn hold_end(&mut self) {
        self.held = true;
    }

    /// Whether [`Self::hold_end`] holds.
    pub fn end_held(&self) -> bool {
        self.held
    }

    /// Take [`Self::hold_end`] back; whether it held.
    pub fn release_end(&mut self) -> bool {
        std::mem::take(&mut self.held)
    }

    pub fn status(&self, car: usize) -> Status {
        self.cars[car].status
    }

    pub fn finished(&self, car: usize) -> Option<f64> {
        self.cars.get(car).and_then(|c| c.finish)
    }

    /// Timing-only result for a dropped point-to-point entrant (0x63C830).
    /// Keep race classification and the estimator's live random stream intact.
    pub fn out_run_time(&self, car: usize) -> Option<f64> {
        if !matches!(self.cars.get(car)?.status, Status::Out(_)) {
            return None;
        }
        let run = self.run_estimate.as_ref()?;
        let estimate = RunEstimate::seconds(&mut run.lap.clone(), run.fraction(car), run.entries[car].elapsed);
        (estimate.is_finite() && estimate > 0.).then_some(estimate)
    }

    /// Completed laps of `car` and their times (s), measured on the race
    /// progress line from GO (AUTHORED: the original times each car's laps
    /// with its own track tracker). Laps estimated by the lap estimator are
    /// included, as the original records them [V 0x90FCD0].
    pub fn lap_times(&self, car: usize) -> Vec<f64> {
        let mut previous = 0.;
        self.cars[car]
            .laps
            .iter()
            .map(|&t| {
                let lap = t - previous;
                previous = t;
                lap
            })
            .collect()
    }

    /// Fastest completed lap of `car`: (seconds, one-based lap number).
    pub fn best_lap(&self, car: usize) -> Option<(f64, usize)> {
        self.lap_times(car)
            .into_iter()
            .enumerate()
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, t)| (t, i + 1))
    }

    /// Completed race distance of `car` in laps (may be negative before the line).
    pub fn laps_covered(&self, car: usize) -> f64 {
        self.cars[car].distance / self.length
    }

    /// Race distance of `car` in metres (may be negative before the line).
    pub fn distance(&self, car: usize) -> f64 {
        self.cars[car].distance
    }

    /// Racing-line arc of the start-finish line.
    pub fn line_arc(&self) -> f64 {
        self.start_arc
    }

    /// Distance from `car` forward to the start-finish line (race_start
    /// 0x94A1E0 measures the leader's).
    pub fn to_line(&self, car: usize) -> f64 {
        (-self.cars[car].distance).rem_euclid(self.length)
    }

    /// Car indices from first to last: finishers by time, then estimated
    /// finishers by estimated time, then every other car by race progress
    /// (cars still racing and cars out alike, as in 0x908CF0).
    pub fn order(&self) -> Vec<usize> {
        if self.limit.is_some() {
            // [V 0x908CF0 type 3] classified cars first, then the rest, each
            // by progress.
            let classified =
                |c: usize| matches!(self.cars[c].status, Status::Finished | Status::Estimated);
            let mut order: Vec<usize> = (0..self.cars.len()).collect();
            order.sort_by(|&a, &b| {
                classified(b)
                    .cmp(&classified(a))
                    .then_with(|| self.progress(b).total_cmp(&self.progress(a)))
            });
            return order;
        }
        let rank = |c: &Car| match c.status {
            Status::Finished => 0,
            Status::Estimated => 1,
            Status::Racing | Status::Out(_) => 2,
        };
        let mut order: Vec<usize> = (0..self.cars.len()).collect();
        order.sort_by(|&a, &b| {
            let (ca, cb) = (&self.cars[a], &self.cars[b]);
            rank(ca)
                .cmp(&rank(cb))
                .then_with(|| match (ca.finish, cb.finish) {
                    (Some(x), Some(y)) if rank(ca) < 2 => x.total_cmp(&y),
                    _ => cb.distance.total_cmp(&ca.distance),
                })
        });
        order
    }

    /// Le Mans results order [V 0x4EC820]: every car by progress, times its
    /// `vehicle_class.lemans_progress_adjustment` (`adjustment[car]`) when its
    /// distance was estimated, descending, with no priority for classified
    /// cars; ties keep the running order.
    pub fn lemans_results_order(&self, adjustment: &[f64]) -> Vec<usize> {
        let value = |c: usize| {
            let scale = if self.cars[c].status == Status::Estimated {
                adjustment.get(c).copied().unwrap_or(1.)
            } else {
                1.
            };
            self.progress(c) * scale
        };
        let mut order = self.order();
        order.sort_by(|&a, &b| value(b).total_cmp(&value(a)));
        order
    }

    /// Zero-based position of each car within its class in the running
    /// order [V 0x90B5B0]: the class is `vehicle_class.lemans_sort_order`
    /// (LMP1 1, LMP2 2, GT1 3, GT2 4, other cars 0) clamped to 0..=5.
    pub fn class_positions(&self, classes: &[i32]) -> Vec<usize> {
        let mut counters = [0usize; 6];
        let mut positions = vec![0; self.cars.len()];
        for c in self.order() {
            let class = classes.get(c).copied().unwrap_or(0).clamp(0, 5) as usize;
            positions[c] = counters[class];
            counters[class] += 1;
        }
        positions
    }

    /// Flag for the race leader: chequered once the leader is on the last
    /// lap within [`END_RACE_DISTANCE`] of the line, or has finished.
    pub fn leader_flag(&self) -> Option<Flag> {
        if self.limit.is_some() {
            return None;
        }
        let leader = &self.cars[*self.order().first()?];
        let to_go = self.target() - leader.distance;
        (leader.finish.is_some() || (to_go <= END_RACE_DISTANCE && to_go < self.length))
            .then_some(Flag::Chequered)
    }

    /// Race distance (m) to the car directly ahead and directly behind `car`
    /// in the running order; `None` at the ends or once either is no longer racing.
    pub fn neighbour_gaps(&self, car: usize) -> (Option<f64>, Option<f64>) {
        let order = self.order();
        let Some(at) = order.iter().position(|&c| c == car) else {
            return (None, None);
        };
        let gap = |other: usize| {
            let (a, b) = (&self.cars[car], &self.cars[other]);
            (a.status == Status::Racing && b.status == Status::Racing)
                .then(|| (b.distance - a.distance).abs())
        };
        (
            at.checked_sub(1).and_then(|i| gap(order[i])),
            order.get(at + 1).and_then(|&c| gap(c)),
        )
    }

    /// One-based position of `car`.
    pub fn position(&self, car: usize) -> usize {
        self.order()
            .iter()
            .position(|&c| c == car)
            .map_or(0, |p| p + 1)
    }

    /// Classification lines: the winner's time, gaps to the winner, the
    /// laps completed by cars out of the race and the distance still to
    /// cover for cars racing on.
    pub fn classification(&self, names: &[String]) -> Vec<String> {
        let order = self.order();
        let leader = order.first().and_then(|&c| self.cars[c].finish);
        let target = self.target();
        order
            .iter()
            .enumerate()
            .map(|(rank, &c)| {
                let car = &self.cars[c];
                let laps = (car.distance / self.length).floor().max(0.) as u32;
                let lap_word = if laps == 1 { "lap" } else { "laps" };
                let result = match (car.status, car.finish, leader) {
                    (Status::Out(why), _, _) => format!(
                        "{}, {laps} {lap_word}",
                        match why {
                            Out::Stopped => "DNF",
                            Out::Wrecked => "Wrecked",
                            Out::Retired => "Retired",
                            Out::Disqualified => "Disqualified",
                        }
                    ),
                    (Status::Finished | Status::Estimated, _, _) if self.limit.is_some() => {
                        let mark = if car.status == Status::Estimated {
                            " (est.)"
                        } else {
                            ""
                        };
                        format!("{:.3} laps{mark}", self.progress(c))
                    }
                    (Status::Racing, _, _) => {
                        format!("running, {:.0} m to go", (target - car.distance).max(0.))
                    }
                    (status, Some(t), Some(l)) => {
                        let mark = if status == Status::Estimated {
                            " (est.)"
                        } else {
                            ""
                        };
                        if rank > 0 {
                            format!("+{:.3}{mark}", t - l)
                        } else {
                            format!("{}{mark}", format_time(t))
                        }
                    }
                    _ => String::new(),
                };
                format!(
                    "{}. {}  {}",
                    rank + 1,
                    names.get(c).map_or("?", String::as_str),
                    result
                )
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Standings on a 1000 m loop with cars at the given distances from the line.
    fn standings(laps: u32, distances: &[f64]) -> Standings {
        Standings {
            laps,
            length: 1000.,
            start_arc: 0.,
            cars: distances
                .iter()
                .map(|&d| Car {
                    distance: d,
                    last_arc: d.rem_euclid(1000.),
                    finish: None,
                    status: Status::Racing,
                    laps: Vec::new(),
                })
                .collect(),
            finalized: false,
            held: false,
            limit: None,
            estimator: None,
            run_estimate: None,
            track: None,
        }
    }

    /// A wrecked player waits for the wreck screen: the race goes on, a car may
    /// still finish, and only the release ends it, also when nobody races any more.
    #[test]
    fn a_held_end_waits_for_its_release() {
        for others_finish in [false, true] {
            let mut s = Standings::on_loop(1, 100., &[0., 0., 0.]);
            s.retire(0, Out::Wrecked);
            s.hold_end();
            s.finish(1, 50.);
            if others_finish {
                s.finish(2, 51.);
            }
            assert!(s.end_held() && !s.over());
            assert!(s.release_end() && !s.release_end());
            assert_eq!(s.over(), others_finish);
            s.finalize(&[0., 30., 30.], 60., &[0]);
            assert!(s.over());
            assert_eq!(s.finished(1), Some(50.));
            assert_eq!(s.status(0), Status::Out(Out::Wrecked));
            assert_eq!(s.status(2), if others_finish { Status::Finished } else { Status::Estimated });
        }
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT purchased source"]
    fn point_to_point_scene_estimate_keeps_the_rivals_clock_and_dnf_on_both_legs() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        for (number, base) in [(2, 125.), (4, 146.), (5, 76.), (7, 49.)] {
            let route = crate::route::Route::new(&format!("tracks/japan/haruna/route_{number}")).unwrap();
            for leg in 0..=1 {
                let route = route.clone().with_subroute(leg).unwrap();
                let progress = crate::lap_progress::load_route(&root, &route).unwrap().progress;
                let line = Line::load_route(&root, &route).unwrap();
                let source = run_estimate_line(&root, &route, progress.total_distance).unwrap().unwrap();
                // At a gate's centre the tracked distance is the gate's own;
                // between two gates it is interpolated by their planes.
                let gate = progress.gates.iter().min_by(|a, b| {
                    let off = |g: &grid_formats::progress::Gate| (g.distance - progress.total_distance * 0.25).abs();
                    off(a).total_cmp(&off(b))
                }).unwrap();
                let quarter: [f32; 3] = std::array::from_fn(|k| (gate.left[k] + gate.right[k]) * 0.5);
                let expected = 56. * f64::from(progress.total_distance) / f64::from(gate.distance);
                let grid = [source.line.point_at(0.).0, source.line.point_at(-5.).0];
                let finish = source.line.point_at(progress.total_distance).0;
                let estimator = crate::virtual_race::free_run_estimator(&root, route.path(), "legal_touge", 0.606)
                    .unwrap().unwrap();
                assert_eq!(estimator.base, micros(base));
                let mut race = Standings::new_run(&line, grid[0], finish, &grid)
                    .with_run_estimator(estimator, source, &grid);
                race.update(&line, &[grid[0], quarter], 56., &[0, 1]);
                race.retire(1, Out::Wrecked);
                race.update(&line, &[finish, quarter], 120., &[0, 1]);
                race.finish(0, 120.);
                assert_eq!(race.out_run_time(0), None);
                let scene = race.out_run_time(1).unwrap();
                assert!((scene - expected).abs() < 0.001, "route {number} leg {leg}: {scene} for {expected}");
                assert_eq!(race.out_run_time(1), Some(scene));
                assert_eq!(race.status(1), Status::Out(Out::Wrecked));
                assert_eq!(race.finished(1), None);
                assert!(race.lap_times(1).is_empty());

                // A restart discards both progress and elapsed time. When the
                // human retires on the grid the still-live rival is estimated.
                race.reset(&line, &grid);
                race.finalize(&[0., 0.], 0., &[0]);
                assert_eq!(race.status(0), Status::Out(Out::Retired));
                assert_eq!(race.status(1), Status::Estimated);
                assert!((base..=base * 1.13).contains(&race.finished(1).unwrap()));
                assert!(race.lap_times(1).is_empty());
            }
        }
    }

    /// One lap or run of every shipped layout, on the racing line and to
    /// either side of it: the tracked distance follows the car all the way.
    /// The whole-line projection it replaces is counted beside it.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT purchased source"]
    fn tracked_distance_follows_a_car_around_every_layout() {
        const STEP: f32 = 2.;
        const JUMP: f64 = 60.;
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let routes = crate::lap_progress::shipped_routes(&root);
        let results: Vec<(String, f64, f64, usize, usize)> = std::thread::scope(|scope| {
            let chunk = routes.len().div_ceil(4).max(1);
            let workers: Vec<_> = routes.chunks(chunk).map(|routes| {
                let root = &root;
                scope.spawn(move || {
                    let mut out = Vec::new();
                    for route in routes {
                        let Ok(prepared) = crate::lap_progress::load_route(root, route) else { continue };
                        // A freestyle arena whose placeholder run has no gate between
                        // its start and finish: nothing to follow, never timed.
                        if prepared.progress.gates.len() < 3 {
                            continue;
                        }
                        let line = Line::load_route(root, route).unwrap();
                        let progress = prepared.progress;
                        let track = track_line(root, route, &progress).unwrap().unwrap();
                        assert!(track.line.gate_count() >= 2, "{route:?}");
                        let length = f64::from(progress.total_distance);
                        for side in [-6_f32, 0., 6.] {
                            let at = |d: f32| {
                                let (p, h) = track.line.point_at(d);
                                [p[0] - h[2] * side, p[1], p[2] + h[0] * side]
                            };
                            let mut tracker = grid_world::reset_lines::Tracker::default();
                            tracker.update(&track.line, at(0.));
                            let (mut last, mut arc) = (f64::from(tracker.distance), f64::from(line.arc(at(0.))));
                            let (mut covered, mut worst, mut jumps, mut old) = (0_f64, 0_f64, 0, 0);
                            for k in 1..=(progress.total_distance / STEP) as usize {
                                let p = at(k as f32 * STEP);
                                tracker.update(&track.line, p);
                                let now = f64::from(tracker.distance);
                                let step = wrap(now - last, length);
                                covered += step;
                                jumps += usize::from(step.abs() > JUMP);
                                worst = worst.max((covered - k as f64 * f64::from(STEP)).abs());
                                last = now;
                                let a = f64::from(line.arc(p));
                                old += usize::from(wrap(a - arc, f64::from(line.length)).abs() > JUMP);
                                arc = a;
                            }
                            out.push((format!("{} leg {} side {side}", route.path(), route.subroute()), covered / length, worst, jumps, old));
                        }
                    }
                    out
                })
            }).collect();
            workers.into_iter().flat_map(|w| w.join().unwrap()).collect()
        });
        let mut wrong = 0;
        for (name, covered, worst, jumps, old) in &results {
            let bad = *jumps > 0 || (covered - 1.).abs() > 0.01;
            wrong += usize::from(bad);
            if bad || *old > 0 {
                println!("{} {name}: covered {covered:.4} worst {worst:.1} m jumps {jumps} nearest-point jumps {old}", if bad { "BAD" } else { "ok" });
            }
        }
        let worst = results.iter().map(|r| r.2).fold(0., f64::max);
        println!("{} runs, {wrong} wrong, worst offset {worst:.1} m, {} with nearest-point jumps", results.len(), results.iter().filter(|r| r.4 > 0).count());
        assert!(results.len() >= 3 * 98, "{} runs", results.len());
        assert_eq!(wrong, 0);
    }

    #[test]
    fn a_tracked_run_ranks_the_grid_behind_its_start_and_finishes_at_its_end() {
        use grid_world::reset_lines::TrackerLine;
        let points: Vec<_> = (-2..=10).map(|i| ([i as f32 * 100., 0., 0.], i as f32 * 100.)).collect();
        let gates: Vec<_> = points.iter().map(|&(p, d)| ([p[0], 0., -8.], [p[0], 0., 8.], d)).collect();
        let track = crate::source_vehicle::player_reset::ResetLine {
            line: TrackerLine::new(&points, false, false, 1000.).unwrap().with_gates(&gates),
            finish: Some(1000.),
        };
        let line = Line::test_polyline(vec![[0., 0., 0.], [500., 0., 0.], [1000., 0., 0.]], true);
        let grid = [[-10., 0., 0.], [-20., 0., 0.]];
        let mut race = Standings::new_run(&line, [0.; 3], [1000., 0., 0.], &grid).with_track(&line, &track, &grid);
        assert_eq!(race.order(), [0, 1]);
        assert!((race.cars[1].distance + 20.).abs() < 1e-3);
        for k in 0..=205 {
            let x = k as f32 * 5.;
            race.update(&line, &[[x - 10., 0., 0.], [x - 20., 0., 0.]], f64::from(k), &[]);
        }
        assert_eq!((race.finished(0), race.finished(1)), (Some(202.), Some(204.)));
        race.reset(&line, &grid);
        assert!((race.cars[0].distance + 10.).abs() < 1e-3);
    }

    #[test]
    fn lap_times_and_best_lap_follow_the_line_crossings() {
        let mut s = standings(3, &[-5., -10.]);
        s.cars[0].last_arc = 995.;
        s.cars[1].last_arc = 990.;
        // Car 0: laps at 60, 115 (55 s) and 175 (60 s); car 1 crosses once, at 70.
        for (t, a0, a1) in [
            (10., 245., 230.),
            (20., 495., 470.),
            (30., 745., 710.),
            (40., 995., 950.),
            (60., 5., 980.),
            (70., 255., 5.),
            (80., 505., 255.),
            (90., 755., 505.),
            (115., 2., 755.),
            (125., 252., 800.),
            (135., 502., 850.),
            (150., 752., 900.),
            (175., 3., 950.),
        ] {
            s.step(&[a0, a1], t, &[]);
        }
        assert_eq!(s.lap_times(0), vec![60., 55., 60.]);
        assert_eq!(s.best_lap(0), Some((55., 2)));
        assert_eq!(s.status(0), Status::Finished);
        assert_eq!(s.finished(0), Some(175.));
        assert_eq!(s.lap_times(1), vec![70.]);
        assert_eq!(s.best_lap(1), Some((70., 1)));
        assert_eq!(standings(2, &[0.]).best_lap(0), None);
    }
    fn names(n: usize) -> Vec<String> {
        (0..n).map(|i| format!("car{i}")).collect()
    }

    #[test]
    fn wrap_keeps_small_deltas_across_the_seam() {
        assert_eq!(wrap(3940. - 10., 3944.), 3930. - 3944.);
        assert_eq!(wrap(-3930., 3944.), 14.);
        assert_eq!(wrap(5., 3944.), 5.);
    }

    #[test]
    fn five_mph_threshold() {
        assert!((FINALIZE_MINIMUM_SPEED - 2.2352).abs() < 1e-9);
    }

    #[test]
    fn finishers_rank_by_time_ahead_of_everyone_else() {
        let mut s = standings(2, &[1500., 1990., 1200.]);
        s.finish(0, 120.);
        // Car 1 is further along but has not finished.
        assert_eq!(s.order(), vec![0, 1, 2]);
        s.finish(2, 119.);
        assert_eq!(s.order(), vec![2, 0, 1]);
        assert!(!s.over());
        s.finish(1, 121.);
        assert!(s.over());
    }

    #[test]
    fn lapped_cars_must_complete_the_full_distance() {
        let mut s = standings(2, &[1999., 900.]);
        s.cars[0].last_arc = 999.;
        s.cars[1].last_arc = 900.;
        // The leader crosses the line for the last time; the lapped car does not finish.
        s.step(&[2., 905.], 100., &[]);
        assert_eq!(s.status(0), Status::Finished);
        assert_eq!(s.status(1), Status::Racing);
        assert!(!s.over());
    }

    #[test]
    fn finalize_estimates_moving_cars_and_retires_stopped_ones() {
        let mut s = standings(2, &[2000., 1800., 1700., 1500.]);
        s.finish(0, 100.);
        s.finalize(&[0., 30., 2.0, 3.0], 100., &[0]);
        assert_eq!(s.status(1), Status::Estimated);
        assert_eq!(s.status(2), Status::Out(Out::Stopped));
        assert_eq!(s.status(3), Status::Estimated);
        // Mean race speed: 1800 m in 100 s -> 200 m at 18 m/s.
        assert!((s.finished(1).unwrap() - (100. + 200. / 18.)).abs() < 1e-9);
        assert_eq!(s.order(), vec![0, 1, 3, 2]);
        assert!(s.over());
        let lines = s.classification(&names(4));
        assert_eq!(lines[0], "1. car0  1:40.000");
        assert_eq!(lines[1], "2. car1  +11.111 (est.)");
        assert_eq!(lines[3], "4. car2  DNF, 1 lap");
    }

    fn estimator(record: f32, seed: u32) -> LapEstimator {
        LapEstimator::new(record, crate::virtual_race::difficulty(2, 1), seed)
    }

    #[test]
    fn missing_lap_base_uses_motion_instead_of_unsigned_time() {
        for base in [crate::virtual_race::NO_WORLD_RECORD, 0.] {
            let mut s = standings(1, &[0., -10.]).with_estimator(estimator(base, 1));
            s.finalize(&[0., 20.], 2., &[0]);
            assert_eq!(s.status(1), Status::Estimated);
            assert_eq!(s.finished(1), Some(52.5));
            assert_eq!(s.best_lap(1), None);
        }
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT purchased source"]
    fn derby_early_exit_estimates_the_field_from_the_selected_pool() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        for (route, base) in [(crate::route::DETROIT_STADIUM, 30.), (crate::route::DETROIT_STADIUM_SHORT, 25.)] {
            for why in [Out::Retired, Out::Disqualified] {
                let lap = crate::virtual_race::circuit_estimator(&root, route, 0.606, true).unwrap();
                let mut s = standings(6, &[0., -5., 1.]).with_estimator(lap);
                s.retire(0, why);
                s.finalize(&[0., 5., 5.], 2., &[0]);
                assert_eq!(s.status(0), Status::Out(why));
                assert_eq!(s.finished(0), None);
                for car in [1, 2] {
                    assert_eq!(s.status(car), Status::Estimated);
                    assert_eq!(s.lap_times(car).len(), 6);
                    let seconds = s.finished(car).unwrap();
                    assert!((base * 6. ..=base * 6. * 1.13).contains(&seconds), "{route}: {seconds}");
                }
            }
        }
    }

    #[test]
    fn the_lap_estimator_projects_the_current_lap_and_repeats_it() {
        let mut s = standings(3, &[3000., 1600., 900., 1500.]).with_estimator(estimator(48., 1));
        s.cars[0].laps = vec![45., 92., 140.];
        s.finish(0, 140.);
        s.cars[1].laps = vec![50.];
        s.finalize(&[0., 30., 30., 1.], 80., &[0]);
        // Car 1: 30 s into lap 2 at 0.6 of it -> 50 s laps; finish 50 + 2 x 50.
        assert_eq!(s.status(1), Status::Estimated);
        assert!((s.finished(1).unwrap() - 150.).abs() < 1e-3, "{:?}", s.finished(1));
        assert_eq!(s.lap_times(1).len(), 3);
        // Car 2: 80 s at 0.9 of lap 1 -> 88.9 s laps.
        assert!((s.finished(2).unwrap() - 3. * 80. / 0.9).abs() < 1e-3);
        // Below 5 mph without an unfinished human: stopped.
        assert_eq!(s.status(3), Status::Out(Out::Stopped));
        assert_eq!(s.order(), vec![0, 1, 2, 3]);
        // The estimated laps count for the best lap [V 0x90FCD0].
        assert!((s.best_lap(1).unwrap().0 - 50.).abs() < 1e-3);
    }

    #[test]
    fn with_an_unfinished_human_implausible_laps_fall_back() {
        // Base 60 s. Car 1 at 0.05 of lap 2 after 20 s (400 s projected,
        // over twice the base): its previous 55 s lap instead. Car 2 before
        // the line on lap 1: a fresh lap of base + base x U(0, 0.13).
        let mut s = standings(2, &[600., 1050., -20.]).with_estimator(estimator(60., 7));
        s.cars[1].laps = vec![55.];
        s.finalize(&[20., 20., 20.], 75., &[0]);
        assert_eq!(s.status(0), Status::Out(Out::Retired));
        assert!((s.finished(1).unwrap() - 110.).abs() < 1e-3, "{:?}", s.finished(1));
        let lap = s.finished(2).unwrap() / 2.;
        assert!((60. ..=60. * 1.13 + 1e-3).contains(&lap), "{lap}");
        // Without the flag the projection stands.
        let mut s = standings(2, &[2000., 1050.]).with_estimator(estimator(60., 7));
        s.cars[0].laps = vec![50., 100.];
        s.finish(0, 100.);
        s.cars[1].laps = vec![55.];
        s.finalize(&[0., 20.], 75., &[0]);
        assert!((s.finished(1).unwrap() - (55. + 400. * 1.)).abs() < 1e-2);
    }

    #[test]
    fn lap_estimates_are_seeded_and_repeat_exactly() {
        let run = |seed| {
            let mut s = standings(4, &[700., -10., 300.]).with_estimator(estimator(80., seed));
            s.finalize(&[20.; 3], 30., &[0]);
            (s.finished(1).unwrap(), s.finished(2).unwrap())
        };
        assert_eq!(run(5), run(5));
        assert_ne!(run(5).0, run(6).0);
    }

    #[test]
    fn unfinished_human_is_retired_and_everyone_else_estimated() {
        let mut s = standings(3, &[1200., 1500., 900.]);
        s.retire(0, Out::Wrecked);
        s.finalize(&[0., 0.5, 0.], 60., &[0]);
        assert_eq!(s.status(0), Status::Out(Out::Wrecked));
        assert_eq!(s.status(1), Status::Estimated);
        assert_eq!(s.status(2), Status::Estimated);
        assert_eq!(s.order(), vec![1, 2, 0]);
        assert_eq!(s.classification(&names(3))[2], "3. car0  Wrecked, 1 lap");
        let mut s = standings(3, &[1200., 1500.]);
        s.finalize(&[20., 0.], 60., &[0]);
        assert_eq!(s.status(0), Status::Out(Out::Retired));
        assert_eq!(s.status(1), Status::Estimated);
    }

    #[test]
    fn cars_out_rank_by_distance_with_unfinished_cars() {
        let mut s = standings(3, &[1200., 1500., 900.]);
        s.retire(1, Out::Wrecked);
        assert_eq!(s.order(), vec![1, 0, 2]);
        assert_eq!(s.neighbour_gaps(0), (None, Some(300.)));
        assert!(!s.over());
        s.retire(0, Out::Retired);
        s.retire(2, Out::Retired);
        assert!(s.over());
    }

    #[test]
    fn chequered_flag_for_the_leader_on_the_final_approach() {
        let s = standings(3, &[2700., 1500.]);
        assert_eq!(s.leader_flag(), None);
        let s = standings(3, &[2760., 1500.]);
        assert_eq!(s.leader_flag(), Some(Flag::Chequered));
        // 250 m from the line on the second-to-last lap: no flag.
        let s = standings(3, &[1760., 1500.]);
        assert_eq!(s.leader_flag(), None);
    }

    #[test]
    fn a_time_limited_race_ends_at_the_limit_and_ranks_by_progress() {
        let mut s = standings(8, &[-5., -10., -20.]).with_time_limit(100.);
        s.cars[0].last_arc = 995.;
        s.cars[1].last_arc = 990.;
        s.cars[2].last_arc = 980.;
        // The line is no finish: car 0 keeps racing after its laps.
        for (t, a) in [(30., [400., 300., 200.]), (60., [800., 600., 400.])] {
            s.step(&a, t, &[]);
            s.finish(0, t);
        }
        assert_eq!(s.status(0), Status::Racing);
        assert!(!s.over());
        assert_eq!(s.leader_flag(), None);
        s.step(&[100., 700., 850.], 90., &[]);
        assert_eq!(s.lap_times(0), vec![90.]);
        assert!(!s.over());
        s.step(&[500., 750., 950.], 100., &[]);
        assert!(s.over());
        for c in 0..3 {
            assert_eq!(s.status(c), Status::Finished);
            assert_eq!(s.finished(c), Some(100.));
        }
        assert_eq!(s.order(), vec![0, 2, 1]);
        assert!((s.progress(0) - 1.5).abs() < 1e-9);
        // Nothing moves after the end.
        s.step(&[900., 760., 960.], 110., &[]);
        assert!((s.progress(0) - 1.5).abs() < 1e-9);
        assert_eq!(s.classification(&names(3))[0], "1. car0  1.500 laps");
    }

    #[test]
    fn laps_count_up_to_the_event_laps_unless_unlimited() {
        let mut s = standings(2, &[2950.]).with_time_limit(1000.);
        s.cars[0].last_arc = 950.;
        s.step(&[50.], 10., &[]);
        assert_eq!(s.lap_times(0).len(), 2);
        assert!((s.progress(0) - 2.05).abs() < 1e-9);
        let mut s = standings(0, &[2950.]).with_time_limit(1000.);
        s.cars[0].last_arc = 950.;
        s.step(&[50.], 10., &[]);
        assert_eq!(s.lap_times(0).len(), 3);
        assert!((s.progress(0) - 3.05).abs() < 1e-9);
    }

    #[test]
    fn an_early_human_end_projects_the_ai_to_the_limit() {
        let mut s = standings(8, &[1000., 1500., 600.]).with_time_limit(200.);
        s.retire(2, Out::Wrecked);
        s.finalize(&[30., 30., 0.], 100., &[0]);
        assert_eq!(s.status(0), Status::Out(Out::Retired));
        assert_eq!(s.status(1), Status::Estimated);
        assert_eq!(s.status(2), Status::Out(Out::Wrecked));
        // 1500 m in 100 s, 100 s more at 15 m/s.
        assert!((s.progress(1) - 3.).abs() < 1e-9);
        assert_eq!(s.order(), vec![1, 0, 2]);
        // Results: the estimated car's progress times its class adjustment;
        // an unclassified car with more progress may rank above it.
        let mut s = standings(8, &[1000., 1500., 3100.]).with_time_limit(200.);
        s.retire(2, Out::Wrecked);
        s.finalize(&[30., 30., 0.], 100., &[0]);
        assert_eq!(s.lemans_results_order(&[1., 1., 1.]), vec![2, 1, 0]);
        assert_eq!(s.lemans_results_order(&[1., 1.08, 1.]), vec![1, 2, 0]);
        // At the limit nobody is estimated.
        let mut s = standings(8, &[1000., 1500.]).with_time_limit(200.);
        s.finalize(&[30., 30.], 200., &[0]);
        assert_eq!(s.status(0), Status::Finished);
        assert_eq!(s.status(1), Status::Finished);
    }

    #[test]
    fn an_early_human_end_projects_estimator_laps_to_the_limit() {
        // 1000 m laps; car 1 has run 1500 m of a 48 s-record track in 100 s.
        let mut s = standings(8, &[1000., 1500.])
            .with_time_limit(400.)
            .with_estimator(estimator(48., 3));
        s.cars[1].laps = vec![60.];
        s.finalize(&[30., 30.], 100., &[0]);
        assert_eq!(s.status(1), Status::Estimated);
        let laps = s.lap_times(1).len();
        let progress = s.progress(1);
        // Every estimated lap ended before the limit, the next one after it.
        assert!(s.cars[1].laps.iter().all(|&t| t <= 400.), "{:?}", s.cars[1].laps);
        assert!(progress >= laps as f64 && progress < laps as f64 + 1., "{progress} {laps}");
        assert!(laps >= 3, "{laps}");
        // The same car without the estimator keeps the mean-speed projection.
        let mut m = standings(8, &[1000., 1500.]).with_time_limit(400.);
        m.finalize(&[30., 30.], 100., &[0]);
        assert!((m.progress(1) - 6.).abs() < 1e-9);
    }

    #[test]
    fn class_positions_count_within_each_class() {
        let s = standings(2, &[500., 900., 700., 100.]);
        // Order 1, 2, 0, 3; classes LMP1, LMP1, GT1, GT1.
        assert_eq!(s.class_positions(&[1, 1, 3, 3]), vec![1, 0, 0, 1]);
        assert_eq!(s.class_positions(&[9, -1, 0, 5]), vec![0, 0, 1, 1]);
    }

    #[test]
    fn le_mans_times_print_total_minutes() {
        assert_eq!(format_lemans_time(86_400.), "1440:00.00");
        assert_eq!(format_lemans_time(754.236), "12:34.24");
        assert_eq!(format_lemans_time(0.), "--:--:--");
    }

    #[test]
    fn grid_slot_clamps_base_and_range_to_the_field() {
        // Most common shipped placement: base 8, range 19 in a 12-car field -> slots 7..=11.
        assert_eq!(grid_slot(8, 19, 12, |r| r - 1), 11);
        assert_eq!(
            grid_slot(8, 19, 12, |r| {
                assert_eq!(r, 5);
                0
            }),
            7
        );
        // Base beyond the field clamps to the last slot.
        assert_eq!(grid_slot(15, 1, 12, |_| 0), 11);
        // Range 0 is a fixed slot.
        assert_eq!(grid_slot(2, 0, 12, |_| unreachable!()), 1);
        assert_eq!(grid_slot(1, 12, 12, |r| r - 1), 11);
    }
}
