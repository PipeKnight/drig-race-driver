//! Touge formats. Pro Touge (docs/TOUGE.md §7): two runs against one AI car on a Haruna
//! road, the second in the reverse direction from the subroute's own grid
//! slots, collision penalties per run (`grid_tools::touge`), and the results by
//! total time with the Round 1, Round 2 and Total Times columns
//! (`touge_round_one_results_table_title`, `touge_round_two_results_table_title`,
//! `touge_race_results_table_title` [D]).
//!
//! Race Day opens each leg's Results before continuing. Unattended runs
//! still move on once both cars are done, or after the 30 s wait.
use bevy::prelude::*;
use grid_tools::touge::{Frame, Penalties, Settings, Standing, classify, fault};

/// One road may host both events. Only Pro owns a reverse run and a
/// two-leg classification; Midnight races the selected direction once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Format {
    Midnight,
    Pro,
}

impl Format {
    pub(crate) fn from_discipline(discipline: Option<&str>) -> Option<Self> {
        match discipline? {
            "midnight_touge" => Some(Self::Midnight),
            "pro_touge" => Some(Self::Pro),
            _ => None,
        }
    }

    pub(crate) fn pool(self) -> &'static str {
        match self {
            Self::Midnight => "illegal_touge",
            Self::Pro => "legal_touge",
        }
    }
}

/// Seconds the event waits after the player's run-1 finish for the other
/// car before ending the run (AUTHORED).
pub const RUN_WAIT: f64 = 30.;

/// The parked run. Initially the reverse subroute, with the same slot numbers.
pub(crate) struct NextRun {
    pub runtime: grid_tools::source_vehicle::Runtime,
    pub geometry: Option<grid_tools::body_geometry::BodyGeometry>,
    pub opponents: Option<crate::Opponents>,
    pub reset_line: Option<grid_tools::ai_driver::Line>,
    pub reset_tracker: Option<grid_tools::source_vehicle::player_reset::ResetLine>,
}

/// The player's latest counted penalty, for the HUD pill (0x64E1E0 calls
/// 0x6B3500 / 0x6B3630 only for the player's car [D]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PenaltyPill {
    /// Counts the player's penalties of the event; a new value shows the pill.
    pub serial: u32,
    pub major: bool,
    /// `minorPenaltyTimePenalty` or `majorPenaltyTimePenalty`.
    pub seconds: f32,
}

#[derive(Resource)]
pub(crate) struct TougeEvent {
    settings: Settings,
    /// 0 or 1.
    pub run: usize,
    other: NextRun,
    pub penalties: [Penalties; 2],
    /// Finish time per run and car (s from GO; `None` unfinished).
    pub times: [[Option<f64>; 2]; 2],
    /// The cinematic keeps a duration for the staged rival even on a DNF.
    rival_scene_time: [Option<f64>; 2],
    /// The player's latest penalty (`None` before the first).
    pub pill: Option<PenaltyPill>,
    /// Smoke only: `GRID_SMOKE_CONTACT=S` counts one contact for the player
    /// S seconds after GO in run 1, so an interactive check sees the pill
    /// whether or not the autopilot touches the other car.
    smoke_contact: Option<f64>,
    waiting: f64,
    last_tick: u64,
    reported: bool,
}

/// Only the active race's mutable state belongs to a Flashback. The other
/// grid and its physics world stay parked for the whole recording.
#[derive(Clone, Debug)]
pub(crate) struct Checkpoint {
    pub run: usize,
    penalties: [Penalties; 2],
    times: [Option<f64>; 2],
    pill: Option<PenaltyPill>,
    smoke_contact: Option<f64>,
    waiting: f64,
    last_tick: u64,
    reported: bool,
}

impl TougeEvent {
    pub fn checkpoint(&self) -> Checkpoint {
        Checkpoint {
            run: self.run,
            penalties: self.penalties.clone(),
            times: self.times[self.run],
            pill: self.pill,
            smoke_contact: self.smoke_contact,
            waiting: self.waiting,
            last_tick: self.last_tick,
            reported: self.reported,
        }
    }

    pub fn restore(&mut self, saved: &Checkpoint) {
        debug_assert_eq!(self.run, saved.run);
        self.penalties.clone_from(&saved.penalties);
        self.times[self.run] = saved.times;
        self.pill = saved.pill;
        self.smoke_contact = saved.smoke_contact;
        self.waiting = saved.waiting;
        self.last_tick = saved.last_tick;
        self.reported = saved.reported;
    }

    pub fn new(settings: Settings, next: NextRun) -> Self {
        Self {
            settings,
            run: 0,
            other: next,
            penalties: Default::default(),
            times: [[None; 2]; 2],
            rival_scene_time: [None; 2],
            pill: None,
            smoke_contact: crate::dev::var("GRID_SMOKE_CONTACT").ok().and_then(|v| v.parse().ok()),
            waiting: 0.,
            last_tick: 0,
            reported: false,
        }
    }

    /// Both runs are over and their result stands.
    pub(crate) fn decided(&self) -> bool {
        self.reported
    }

    /// Both runs' standings in result order.
    pub fn standings(&self) -> Vec<Standing> {
        classify(
            (0..2)
                .map(|car| Standing {
                    car,
                    runs: [self.times[0][car], self.times[1][car]],
                    penalties: [0, 1].map(|r| self.penalties[car].seconds(&self.settings, r)),
                })
                .collect(),
        )
    }

    /// Take the leg's standings at the finish/retire boundary, before the
    /// presentation opens. An absent time is never promoted to a completion.
    pub(crate) fn record_leg(&mut self, driving: &crate::Driving) {
        if let Some(field) = &driving.opponents {
            let [player, rival] = [0, 1].map(|car| field.standings.finished(car));
            self.times[self.run] = [player, rival];
            // A DNF retains a timing record for the combined scene. Its
            // elapsed input belongs to the rival, not to the player's finish.
            self.rival_scene_time[self.run] = rival.or_else(|| field.standings.out_run_time(1));
        }
    }

    pub(crate) fn player_completed_leg(&self) -> bool {
        self.times[self.run][0].is_some()
    }

    /// Adjusted scene times in actor order. The leg boards retain a DNF even
    /// when the placed rival has a separate time estimate for the scene.
    pub(crate) fn combined_leg_times(&self) -> Option<[[f64; 2]; 2]> {
        if self.run != 1 {
            return None;
        }
        let adjusted = |car: usize, leg: usize, raw: Option<f64>| {
            Some(raw? + self.penalties[car].seconds(&self.settings, leg))
        };
        Some([
            [adjusted(0, 0, self.times[0][0])?, adjusted(0, 1, self.times[1][0])?],
            [adjusted(1, 0, self.rival_scene_time[0])?, adjusted(1, 1, self.rival_scene_time[1])?],
        ])
    }

    /// Both legs driven: the player was the faster car, and the penalties turned the result.
    pub(crate) fn penalties_cost_the_win(&self) -> bool {
        let fines = [0, 1].map(|car| [0, 1].map(|leg| self.penalties[car].seconds(&self.settings, leg)).iter().sum());
        self.run == 1 && penalties_turned(self.times, fines)
    }

    pub(crate) fn leg_results(&self, rows: Vec<crate::post_race::Row>) -> Vec<crate::post_race::Row> {
        leg_rows(rows, self.times[self.run], [0, 1].map(|car| self.penalty_seconds(car)))
    }

    /// The same rows while the stats pages are up: the leg is not recorded
    /// yet and the other car may still be driving.
    pub(crate) fn live_leg_results(
        &self,
        driving: &crate::Driving,
        rows: Vec<crate::post_race::Row>,
    ) -> Vec<crate::post_race::Row> {
        let field = driving.opponents.as_ref();
        let times = [0, 1].map(|car| field.and_then(|o| o.standings.finished(car)));
        leg_rows(rows, times, [0, 1].map(|car| self.penalty_seconds(car)))
    }

    /// The penalty seconds counted for a car (0 the player) in this run.
    pub(crate) fn penalty_seconds(&self, car: usize) -> f64 {
        self.penalties[car].seconds(&self.settings, self.run)
    }

    fn swap_run(&mut self, driving: &mut crate::Driving) {
        let other = &mut self.other;
        std::mem::swap(&mut driving.runtime, &mut other.runtime);
        std::mem::swap(&mut driving.geometry, &mut other.geometry);
        std::mem::swap(&mut driving.opponents, &mut other.opponents);
        std::mem::swap(&mut driving.reset_line, &mut other.reset_line);
        std::mem::swap(&mut driving.reset_tracker, &mut other.reset_tracker);
        // The roster names the drivers of the run on the road only
        // (`race_screens::install`); both runs have the same field.
        if let (Some(now), Some(before)) = (&mut driving.opponents, &other.opponents) {
            now.names.clone_from(&before.names);
        }
        self.run ^= 1;
    }

    /// The normal forward-to-reverse handoff, or a fresh reverse start after
    /// restarting the full event. Keep the completed forward result.
    pub(crate) fn begin_reverse(&mut self, driving: &mut crate::Driving, trial: &mut crate::time_trial::Trial) {
        debug_assert_eq!(self.run, 0);
        log_line!(
            "drive_touge version=1 event=run_end run=1 times={:?} penalties={:?}",
            self.times[0],
            [0, 1].map(|car| self.penalties[car].counts[0])
        );
        self.swap_run(driving);
        if driving.runtime.ticks == 0 {
            // The initially prepared reverse run already owns its fresh grid.
            driving.auto_reset.reset();
            driving.segment += 1;
            driving.last_controls = None;
            driving.failure = None;
            driving.notices.clear();
            trial.reset();
        } else {
            crate::restart(driving, Some(trial));
        }
        self.last_tick = 0;
        for penalty in &mut self.penalties {
            penalty.reset_window();
        }
        log_line!("drive_touge version=1 event=run_start run=2 subroute=1 slots=kept");
    }

    /// Native Restart Race (as opposed to Restart Leg) clears the two
    /// times and both penalty counters and puts the first route back live.
    fn restart_race(
        &mut self,
        driving: &mut crate::Driving,
        trial: Option<&mut crate::time_trial::Trial>,
    ) {
        let previous_run = self.run + 1;
        if self.run == 1 {
            self.swap_run(driving);
        }
        self.times = [[None; 2]; 2];
        self.rival_scene_time = [None; 2];
        self.penalties = Default::default();
        self.pill = None;
        self.reported = false;
        self.waiting = 0.;
        self.last_tick = 0;
        crate::restart(driving, trial);
        log_line!("drive_touge version=1 event=restart_race run=1 previous_run={previous_run} segment={}", driving.segment);
    }

    /// The results rows ordered and filled by both runs once run 2 is on.
    pub fn results(&self, rows: Vec<crate::post_race::Row>) -> Vec<crate::post_race::Row> {
        if self.run == 0 {
            return rows;
        }
        let standings = self.standings();
        let winner = standings.first().and_then(Standing::total);
        standings
            .iter()
            .enumerate()
            .filter_map(|(place, s)| {
                let mut row = rows.iter().find(|r| r.car == s.car)?.clone();
                row.position = place + 1;
                row.time = match (s.total(), winner) {
                    (Some(t), Some(w)) if place > 0 => crate::post_race::Cell::Gap(t - w),
                    (Some(t), _) => crate::post_race::Cell::Total(t),
                    _ => crate::post_race::Cell::Out(grid_tools::race::Out::Retired, 0),
                };
                row.estimated = false;
                row.touge = Some(crate::post_race::TougeTimes::Total([s.run_total(0), s.run_total(1)]));
                Some(row)
            })
            .collect()
    }
}

/// `times[leg][car]`, car 0 the player: ahead on the road over both legs, behind with the penalties.
fn penalties_turned(times: [[Option<f64>; 2]; 2], fines: [f64; 2]) -> bool {
    let driven = |car: usize| Some(times[0][car]? + times[1][car]?);
    let (Some(me), Some(rival)) = (driven(0), driven(1)) else {
        return false;
    };
    me < rival && me + fines[0] > rival + fines[1]
}

/// The rows of one leg, ordered by its times with the penalties. A car
/// without a time stands last, as retired.
pub(crate) fn leg_rows(
    mut rows: Vec<crate::post_race::Row>,
    times: [Option<f64>; 2],
    penalties: [f64; 2],
) -> Vec<crate::post_race::Row> {
    use crate::post_race::{Cell, TougeTimes};
    for row in &mut rows {
        let penalty = penalties.get(row.car).copied().unwrap_or(0.);
        row.touge = Some(TougeTimes::Leg { penalty });
        if let Some(time) = times.get(row.car).copied().flatten() {
            row.time = Cell::Total(time + penalty);
        } else if !matches!(row.time, Cell::Out(..)) {
            row.time = Cell::Out(grid_tools::race::Out::Retired, 0);
        }
    }
    let order = |row: &crate::post_race::Row| match row.time {
        Cell::Total(time) => time,
        _ => f64::INFINITY,
    };
    rows.sort_by(|a, b| order(a).total_cmp(&order(b)));
    for (i, row) in rows.iter_mut().enumerate() {
        row.position = i + 1;
    }
    rows
}

/// The pill after the player's counts went from `before` to `after` in one
/// update: a newly counted penalty replaces the shown one (a major wins if
/// both counted in the same update).
fn player_pill(pill: Option<PenaltyPill>, before: [u32; 2], after: [u32; 2], settings: &Settings) -> Option<PenaltyPill> {
    let major = after[1] > before[1];
    if !major && after[0] <= before[0] {
        return pill;
    }
    Some(PenaltyPill {
        serial: pill.map_or(1, |p| p.serial + 1),
        major,
        seconds: if major { settings.major_penalty } else { settings.minor_penalty },
    })
}

/// Restart Race from Pause, Results or the in-race shortcut.
pub(crate) fn restart_event(
    driving: &mut crate::Driving,
    trial: Option<&mut crate::time_trial::Trial>,
    post: Option<&crate::post_race::PostRace>,
    touge: Option<&mut TougeEvent>,
) {
    if let Some(touge) = touge.filter(|_| post.is_some_and(crate::post_race::PostRace::shows_touge_legs)) {
        touge.restart_race(driving, trial);
    } else {
        crate::restart(driving, trial);
    }
}

fn damaged(runtime: &grid_tools::source_vehicle::Runtime) -> bool {
    (runtime.state.car.owner.vehicle[0xba5 / 4] >> 8) & 255 != 0
}

/// Advance only the current leg. A Flashback replays the contact windows
/// and crossings, never the finish presentation or handoff to another grid.
pub(crate) fn advance_leg(
    driving: &crate::Driving,
    trial: &crate::time_trial::Trial,
    event: &mut TougeEvent,
) -> u64 {
    let ticks = driving.runtime.ticks;
    let advanced = ticks.saturating_sub(event.last_tick);
    event.last_tick = ticks;
    let Some(o) = &driving.opponents else {
        return advanced;
    };
    if advanced > 0
        && let Some(time) = trial.race_time(ticks)
    {
        if event.run == 0 && event.smoke_contact.is_some_and(|at| time >= at) {
            event.smoke_contact = None;
            event.penalties[0].contact(&event.settings, false);
        }
        // Between the two racers; hitting a civilian car is no fault.
        let racers = o.race_cars();
        if o.multi.contact_pairs().iter().any(|&(a, b)| a < racers && b < racers) {
            let hit = damaged(&driving.runtime) || o.multi.cars[1..racers].iter().any(damaged);
            let (a, b) = fault(&Frame::of(&driving.runtime), &Frame::of(&o.multi.cars[1]), &event.settings);
            for (i, on) in [a, b].into_iter().enumerate() {
                if on {
                    event.penalties[i].contact(&event.settings, hit);
                }
            }
        }
        let before = event.penalties[0].counts[event.run];
        for (i, p) in event.penalties.iter_mut().enumerate() {
            let racing = o.standings.status(i) == grid_tools::race::Status::Racing;
            for _ in 0..advanced {
                p.tick(f64::from(grid_tools::source_vehicle::DELTA), event.run, racing);
            }
        }
        event.pill = player_pill(event.pill, before, event.penalties[0].counts[event.run], &event.settings);
    }
    event.times[event.run] = [0, 1].map(|car| o.standings.finished(car));
    advanced
}

/// After each fixed tick: penalties, run times and the switch to run 2.
pub(crate) fn tick(
    mut driving: ResMut<crate::Driving>,
    trial: Option<ResMut<crate::time_trial::Trial>>,
    mut event: ResMut<TougeEvent>,
    history: Option<ResMut<crate::achievements::race::RaceAchievements>>,
    post: Option<Res<crate::post_race::PostRace>>,
) {
    let Some(mut trial) = trial else {
        return;
    };
    let driving = &mut *driving;
    let event = &mut *event;
    let advanced = advance_leg(driving, &trial, event);
    let Some(o) = &mut driving.opponents else {
        return;
    };
    let ticks = driving.runtime.ticks;
    if event.run == 1 && trial.finished() && o.standings.over() && !event.reported {
        event.reported = true;
        for (place, s) in event.standings().iter().enumerate() {
            let f = |t: Option<f64>| t.map_or_else(|| "DNF".into(), grid_tools::race::format_time);
            log_line!(
                "drive_touge version=1 event=result place={} car={} round1={} round2={} penalties={:?} total={}",
                place + 1,
                s.car,
                f(s.run_total(0)),
                f(s.run_total(1)),
                s.penalties,
                f(s.total())
            );
        }
    }
    if event.run != 0 || !trial.finished() || post.is_some_and(|post| post.shows_touge_legs()) {
        return;
    }
    // Run 1 is over once both cars are done, or after the wait.
    if !o.standings.over() {
        event.waiting += f64::from(advanced as f32 * grid_tools::source_vehicle::DELTA);
        if event.waiting < RUN_WAIT {
            return;
        }
        let speeds = o.speeds(&driving.runtime);
        let time = trial.race_time(ticks).unwrap_or(0.);
        o.standings.finalize(&speeds, time, &[0]);
        for car in 0..2 {
            event.times[0][car] = o.standings.finished(car);
        }
    }
    // The first leg switches directly to the return grid. Its accepted
    // crossings would otherwise disappear with the outgoing trial below.
    if let Some(mut history) = history {
        history.record_history(driving, &trial);
    }
    event.begin_reverse(driving, &mut trial);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> Settings {
        Settings {
            minor_penalty: 2.,
            major_penalty: 10.,
            ignore_collision_time: 2.,
            alongside_length_offset: 0.,
            alongside_threshold_tweak_max: 0.,
        }
    }

    #[test]
    fn the_penalties_cost_the_win_only_after_two_legs_won_on_the_road() {
        let won = [[Some(53.0), Some(52.9)], [Some(53.0), Some(53.9)]];
        assert!(penalties_turned(won, [2., 0.]));
        assert!(!penalties_turned(won, [0., 0.]) && !penalties_turned(won, [2., 2.]));
        assert!(!penalties_turned([won[0], [Some(53.0), None]], [2., 0.]), "the rival still drives");
        assert!(!penalties_turned([won[0], [Some(54.0), Some(53.0)]], [2., 0.]), "lost on the road");
    }

    #[test]
    fn each_counted_player_penalty_raises_a_new_pill() {
        let s = settings();
        assert_eq!(player_pill(None, [0, 0], [0, 0], &s), None);
        let minor = player_pill(None, [0, 0], [1, 0], &s).unwrap();
        assert_eq!((minor.serial, minor.major, minor.seconds), (1, false, 2.));
        assert_eq!(player_pill(Some(minor), [1, 0], [1, 0], &s), Some(minor));
        let major = player_pill(Some(minor), [1, 0], [1, 1], &s).unwrap();
        assert_eq!((major.serial, major.major, major.seconds), (2, true, 10.));
    }
}
