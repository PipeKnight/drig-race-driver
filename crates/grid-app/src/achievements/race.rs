//! Race-side achievements: the conditions one race or one event decides by
//! itself, without career state (docs/ACHIEVEMENTS.md, "Race-side
//! achievements"; original sites in docs/re/ACHIEVEMENTS_RE.md).
//!
//! One shared mechanism per kind of condition, for every track, layout, car
//! and discipline:
//! - telemetry of the player car each fixed tick (airtime, spin, rolls,
//!   speed, damage, distance, drift combo and length);
//! - car-to-car contacts of the whole field (pile-ups, the clean-event flag);
//! - the standings at the player's finish (wins and their conditions,
//!   lapping, the derby's survivor, the Le Mans finish);
//! - long-term progress kept in `achievements/progress.json` beside the
//!   unlock files (odometers, rolls, the current event's rounds).
//!
//! [`Tracker`] is pure logic; [`tick`] feeds it from the running race.

use std::{
    collections::{BTreeMap, HashSet},
    f32::consts::{PI, TAU},
    path::{Path, PathBuf},
};

use bevy::prelude::*;
use grid_tools::race::Status;
use serde_json::{Value, json};

use super::Achievement;

/// Metres in a mile.
pub(crate) const MILE: f64 = 1609.344;
/// `firstDistanceAchievement`, `secondDistanceAchievement` and
/// `favouriteCarDistance` (gameconfig achievements.xml), miles.
pub(crate) const SHORT_HAUL_MILES: f64 = 500.;
pub(crate) const LONG_HAUL_MILES: f64 = 1000.;
pub(crate) const ONE_CAR_MILES: f64 = 750.;
/// `secondsInAir`: the time off the ground must exceed it.
pub(crate) const AIRTIME: f32 = 1.;
/// `rollCount`.
pub(crate) const ROLLS: u32 = 20;
/// `fastestSpeed`, mph, as m/s.
pub(crate) const SPEED_DEMON: f32 = 200. * MILE as f32 / 3600.;
/// `driftKingCombo` and `longestDrift` (s).
pub(crate) const DRIFT_COMBO: i32 = 50;
pub(crate) const DRIFT_SECONDS: f32 = 5.;
/// `notPileUpSize`: a pile-up has more cars than this, the player included
/// (interpretation: "over 3 cars").
pub(crate) const PILEUP_OVER: usize = 3;
/// Contacts this close together (s) belong to one pile-up (interpretation).
pub(crate) const PILEUP_WINDOW: f32 = 2.;
/// `terminalDamageAchievement` 0.25 read as 25 % of the total damage
/// (0x424650; interpretation).
pub(crate) const SEVERE_DAMAGE_PERCENT: f32 = 25.;
/// Hard Charger: a win from the last grid slot of more than 11 cars
/// (0x5D0EF0 tests `count > 11`).
pub(crate) const HARD_CHARGER_GRID: usize = 12;
/// A full spin: the unwrapped slip angle turns this far (interpretation:
/// 360° less a 20° tolerance for where the spin settles).
pub(crate) const SPIN: f32 = TAU - 20. * PI / 180.;
/// Below this horizontal speed (m/s) the slip angle is not measured.
pub(crate) const SPIN_MIN_SPEED: f32 = 3.;
/// Slower than [`SPIN_MIN_SPEED`] this long (s) starts a new slip reference.
pub(crate) const SPIN_REST: f32 = 1.;
/// Upright and upside down by the body's up axis (pose +Y column) height.
pub(crate) const UPRIGHT: f32 = 0.5;
/// Moving backwards over the line faster than this (m/s) counts as reverse.
pub(crate) const REVERSE_SPEED: f32 = 0.5;
/// Driven time (s) between saves of the progress during a race.
pub(crate) const SAVE_EVERY: f32 = 30.;

/// One fixed tick of the player car and the field.
#[derive(Clone, Debug, Default)]
pub(crate) struct Sample {
    pub dt: f32,
    /// Column-major body pose: +X left, +Y up, +Z forward, translation [12..15].
    pub pose: [f32; 16],
    pub velocity: [f32; 3],
    pub wheels_in_contact: [bool; 4],
    /// The body touched anything this tick (track, props, cars, walls).
    pub body_contact: bool,
    pub damage_percent: f32,
    /// Terminal damage (a wheel, engine or gearbox failure).
    pub wrecked: bool,
    pub manual: bool,
    pub reverse_gear: bool,
    /// Car-to-car contacts this tick, field indices (0 is the player).
    pub car_contacts: Vec<(usize, usize)>,
    /// The player's drift combo multiplier and current drift length (s).
    pub drift: Option<(i32, f32)>,
    pub field: Option<Field>,
}

/// The standings as one tick sees them; index 0 is the player.
#[derive(Clone, Debug, Default)]
pub(crate) struct Field {
    /// One-based position of the player (0: none).
    pub position: usize,
    pub laps: Vec<f64>,
    pub status: Vec<Status>,
    pub over: bool,
}

/// What kind of race this is, fixed for the race.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Kind {
    /// A classified circuit race (the generic Results flow): its position 1
    /// is a win, as for First Win.
    pub circuit: bool,
    /// A Demolition Derby: no laps; the survivor wins.
    pub derby: bool,
    /// The time-limited Le Mans endurance race.
    pub le_mans: bool,
    /// A career event's round: event id and zero-based round. `None`: a
    /// single race is its own event (Race Day).
    pub round: Option<(i32, usize)>,
}

/// Long-term progress, saved beside the unlocks.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Progress {
    /// Metres driven in all cars.
    pub total_m: f64,
    /// Metres driven per car (the car stem).
    pub car_m: BTreeMap<String, f64>,
    pub rolls: u32,
    pub event: Option<EventRounds>,
}

/// The rounds of the current career event so far.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct EventRounds {
    pub id: i32,
    /// Per round in order: (won, contact with another car).
    pub rounds: Vec<(bool, bool)>,
    /// The last round's finish tick (the launcher frame of the event's unlocks).
    pub tick: u64,
}

/// The fewest cars a derby needs for Last Man Standing (0x64E130 [V]).
const DERBY_MIN_FIELD: usize = 8;

impl Progress {
    pub(crate) fn path(data: &Path) -> PathBuf {
        data.join("achievements").join("progress.json")
    }

    pub(crate) fn load(data: &Path) -> Self {
        std::fs::read_to_string(Self::path(data))
            .ok()
            .and_then(|text| serde_json::from_str::<Value>(&text).ok())
            .map(|v| Self::from_json(&v))
            .unwrap_or_default()
    }

    pub(crate) fn save(&self, data: &Path) {
        let path = Self::path(data);
        let result =
            std::fs::create_dir_all(path.parent().expect("achievement folder")).and_then(|()| {
                crate::settings::write_replacing(
                    &path,
                    serde_json::to_string_pretty(&self.to_json()).unwrap_or_default(),
                )
            });
        if let Err(error) = result {
            eprintln!("Could not save achievement progress: {error}");
        }
    }

    fn to_json(&self) -> Value {
        json!({
            "version": 1,
            "total_m": self.total_m,
            "car_m": self.car_m,
            "rolls": self.rolls,
            "event": self.event.as_ref().map(|e| json!({
                "id": e.id,
                "rounds": e.rounds.iter().map(|&(won, contact)| json!({"won": won, "contact": contact})).collect::<Vec<_>>(),
                "tick": e.tick,
            })),
        })
    }

    fn from_json(v: &Value) -> Self {
        let f = |v: &Value| {
            v.as_f64()
                .filter(|x| x.is_finite() && *x >= 0.)
                .unwrap_or(0.)
        };
        Self {
            total_m: f(&v["total_m"]),
            car_m: v["car_m"]
                .as_object()
                .map(|cars| cars.iter().map(|(k, m)| (k.clone(), f(m))).collect())
                .unwrap_or_default(),
            rolls: v["rolls"].as_u64().unwrap_or(0).min(u32::MAX as u64) as u32,
            event: v["event"].as_object().and_then(|e| {
                Some(EventRounds {
                    id: e.get("id")?.as_i64()? as i32,
                    rounds: e
                        .get("rounds")?
                        .as_array()?
                        .iter()
                        .map(|r| {
                            (
                                r["won"].as_bool().unwrap_or(false),
                                r["contact"].as_bool().unwrap_or(true),
                            )
                        })
                        .collect(),
                    tick: e.get("tick").and_then(Value::as_u64).unwrap_or(0),
                })
            }),
        }
    }

    /// Adds driven distance; the odometer achievements whose line it crossed.
    pub(crate) fn drive(&mut self, car: &str, metres: f64) -> Vec<Achievement> {
        let mut out = Vec::new();
        let crossed =
            |before: f64, after: f64, miles: f64| before < miles * MILE && after >= miles * MILE;
        let total = self.total_m + metres;
        if crossed(self.total_m, total, SHORT_HAUL_MILES) {
            out.push(Achievement::ShortHaul);
        }
        if crossed(self.total_m, total, LONG_HAUL_MILES) {
            out.push(Achievement::LongHaul);
        }
        self.total_m = total;
        let one = self.car_m.entry(car.to_owned()).or_insert(0.);
        if crossed(*one, *one + metres, ONE_CAR_MILES) {
            out.push(Achievement::HighMileage);
        }
        *one += metres;
        out
    }

    /// Records a finished career round. A round out of order (a missed or
    /// unrecorded round) makes the event ineligible.
    pub(crate) fn record_round(
        &mut self,
        event: i32,
        round: usize,
        won: bool,
        contact: bool,
        tick: u64,
    ) {
        let rounds = match &mut self.event {
            Some(e) if e.id == event && round > 0 && e.rounds.len() >= round => {
                e.rounds.truncate(round);
                e
            }
            _ => self.event.insert(EventRounds {
                id: event,
                rounds: Vec::new(),
                tick,
            }),
        };
        // An unseen earlier round counts as lost with contact.
        rounds.rounds.resize(round, (false, true));
        rounds.rounds.push((won, contact));
        rounds.tick = tick;
    }

    /// The career event was paid: the event achievements it earns, given
    /// how many rounds it had and whether the player won the event.
    /// Clears the event's rounds.
    pub(crate) fn event_paid(
        &mut self,
        event: i32,
        rounds: usize,
        won: bool,
    ) -> (Vec<Achievement>, u64) {
        let Some(e) = self.event.take_if(|e| e.id == event) else {
            return (Vec::new(), 0);
        };
        let mut out = Vec::new();
        if rounds == 0 || e.rounds.len() != rounds {
            return (out, e.tick);
        }
        if won && e.rounds.iter().all(|&(_, contact)| !contact) {
            out.push(Achievement::GentlemanDriver);
        }
        if rounds >= 2 && e.rounds.iter().all(|&(won, _)| won) {
            out.push(Achievement::WinningStreak);
        }
        (out, e.tick)
    }
}

/// The state of one race attempt (a segment).
#[derive(Clone, Debug, Default)]
pub(crate) struct Tracker {
    kind: Kind,
    /// Seconds with no wheel or body contact.
    air: f32,
    /// Unwrapped slip angle (rad) and the last raw one; `None`: no reference.
    slip: Option<(f32, f32)>,
    /// Seconds below [`SPIN_MIN_SPEED`].
    slow: f32,
    spun: bool,
    /// The car has been upright since the last roll.
    upright: bool,
    /// Recent car-to-car contacts: (age s, a, b).
    contacts: Vec<(f32, usize, usize)>,
    /// The player touched another car.
    car_contact: bool,
    /// Manual gears at every tick so far.
    manual: bool,
    /// Grid: (start position, cars), from the first tick with standings.
    grid: Option<(usize, usize)>,
    finished: bool,
    started: bool,
    /// Already reported this race.
    fired: HashSet<Achievement>,
    /// Driven seconds since the last save.
    unsaved: f32,
}

impl Tracker {
    pub(crate) fn new(kind: Kind) -> Self {
        Self {
            kind,
            manual: true,
            upright: true,
            ..Self::default()
        }
    }

    /// A flashback rewound the race: the continuous measures restart.
    pub(crate) fn rewound(&mut self) {
        self.air = 0.;
        self.slip = None;
        self.contacts.clear();
    }

    /// The progress needs saving (driven time since the last save).
    pub(crate) fn save_due(&mut self) -> bool {
        let due = self.unsaved >= SAVE_EVERY;
        if due {
            self.unsaved = 0.;
        }
        due
    }

    /// One fixed tick: the achievements it earns. `car` names the player
    /// car for the per-car odometer.
    pub(crate) fn tick(
        &mut self,
        s: &Sample,
        car: &str,
        progress: &mut Progress,
    ) -> Vec<Achievement> {
        let mut out = Vec::new();
        let racing = s
            .field
            .as_ref()
            .is_none_or(|f| f.status.first() == Some(&Status::Racing));
        if let Some(f) = &s.field
            && self.grid.is_none()
            && f.position > 0
        {
            self.grid = Some((f.position, f.status.len()));
        }
        // After the finish the cool-down lap drives the car.
        if racing && !self.finished {
            self.started = true;
            self.drive(s, car, progress, &mut out);
        }
        self.pileup(s, &mut out);
        if let Some(f) = &s.field {
            self.field(s, f, &mut out);
        }
        out.retain(|a| self.fired.insert(*a));
        out
    }

    fn drive(
        &mut self,
        s: &Sample,
        car: &str,
        progress: &mut Progress,
        out: &mut Vec<Achievement>,
    ) {
        let [vx, vy, vz] = s.velocity;
        let speed = (vx * vx + vy * vy + vz * vz).sqrt();
        out.extend(progress.drive(car, f64::from(speed * s.dt)));
        self.unsaved += s.dt;
        if speed >= SPEED_DEMON {
            out.push(Achievement::SpeedDemon);
        }
        if !s.manual {
            self.manual = false;
        }
        // Airtime: no wheel and no body contact.
        if s.wheels_in_contact.iter().any(|&c| c) || s.body_contact {
            self.air = 0.;
        } else {
            self.air += s.dt;
            if self.air > AIRTIME {
                out.push(Achievement::Airborne);
            }
        }
        // Rolls: upside down after being upright.
        let up = s.pose[5];
        if up > UPRIGHT {
            self.upright = true;
        } else if up < -UPRIGHT && self.upright {
            self.upright = false;
            progress.rolls += 1;
            if progress.rolls == ROLLS {
                out.push(Achievement::KeepRolling);
            }
        }
        if s.damage_percent >= SEVERE_DAMAGE_PERCENT || s.wrecked {
            out.push(Achievement::CarWreck);
        }
        if let Some((combo, length)) = s.drift {
            if combo >= DRIFT_COMBO {
                out.push(Achievement::ComboKing);
            }
            if length >= DRIFT_SECONDS {
                out.push(Achievement::KeepDrifting);
            }
        }
        self.spin(s);
    }

    /// Slip angle between the body's forward axis and the horizontal
    /// velocity, unwrapped: a full turn of it is a spin.
    fn spin(&mut self, s: &Sample) {
        let (fx, fz) = (s.pose[8], s.pose[10]);
        let (vx, vz) = (s.velocity[0], s.velocity[2]);
        let speed = (vx * vx + vz * vz).sqrt();
        if speed < SPIN_MIN_SPEED || fx.hypot(fz) < 1e-3 {
            self.slow += s.dt;
            if self.slow >= SPIN_REST {
                self.slip = None;
            }
            return;
        }
        self.slow = 0.;
        let raw = (fx * vz - fz * vx).atan2(fx * vx + fz * vz);
        let total = match self.slip {
            None => raw,
            Some((total, last)) => {
                let mut d = raw - last;
                if d > PI {
                    d -= TAU;
                } else if d < -PI {
                    d += TAU;
                }
                total + d
            }
        };
        if total.abs() >= SPIN {
            self.spun = true;
        }
        self.slip = Some((total, raw));
    }

    /// A connected group of cars in contact within [`PILEUP_WINDOW`] that
    /// includes the player.
    fn pileup(&mut self, s: &Sample, out: &mut Vec<Achievement>) {
        for c in &mut self.contacts {
            c.0 += s.dt;
        }
        self.contacts.retain(|c| c.0 <= PILEUP_WINDOW);
        for &(a, b) in &s.car_contacts {
            if a != b {
                self.contacts.push((0., a, b));
                if a == 0 || b == 0 {
                    self.car_contact = true;
                }
            }
        }
        if s.car_contacts.is_empty() {
            return;
        }
        let mut group = vec![0usize];
        let mut grew = true;
        while grew {
            grew = false;
            for &(_, a, b) in &self.contacts {
                for (x, y) in [(a, b), (b, a)] {
                    if group.contains(&x) && !group.contains(&y) {
                        group.push(y);
                        grew = true;
                    }
                }
            }
        }
        if group.len() > PILEUP_OVER {
            out.push(Achievement::RoadBlock);
        }
    }

    fn field(&mut self, s: &Sample, f: &Field, out: &mut Vec<Achievement>) {
        let Some(&player) = f.status.first() else {
            return;
        };
        let laps = f.laps.first().copied().unwrap_or(0.);
        let rivals = || f.status.iter().zip(&f.laps).skip(1);
        // Lapping needs laps: not in the derby arena.
        if !self.kind.derby
            && player == Status::Racing
            && rivals().any(|(&st, &l)| st == Status::Racing && laps - l >= 1.)
        {
            out.push(Achievement::YouAgain);
        }
        // 0x64E130 (its only caller is the award routine 0x5D4200): at least
        // 8 cars, the human not out and every AI out [V].
        if self.kind.derby
            && !matches!(player, Status::Out(_))
            && f.status.len() >= DERBY_MIN_FIELD
            && rivals().all(|(st, _)| matches!(st, Status::Out(_)))
        {
            out.push(Achievement::LastManStanding);
        }
        if self.kind.le_mans && f.over && matches!(player, Status::Finished | Status::Estimated) {
            out.push(Achievement::LeMansRookie);
        }
        if player == Status::Finished && !self.finished {
            self.finished = true;
            self.finish(s, f, laps, out);
        }
    }

    /// The player crossed the line for the last time.
    fn finish(&mut self, s: &Sample, f: &Field, laps: f64, out: &mut Vec<Achievement>) {
        let won = self.kind.circuit && f.position == 1 && self.started;
        if won {
            if self.spun {
                out.push(Achievement::SpinWin);
            }
            if self.manual {
                out.push(Achievement::StickShift);
            }
            if self
                .grid
                .is_some_and(|(slot, cars)| cars >= HARD_CHARGER_GRID && slot == cars)
            {
                out.push(Achievement::HardCharger);
            }
            let forward =
                s.pose[8] * s.velocity[0] + s.pose[9] * s.velocity[1] + s.pose[10] * s.velocity[2];
            if s.reverse_gear || forward < -REVERSE_SPEED {
                out.push(Achievement::BackToFront);
            }
            let mut racing = rivals_on(f).peekable();
            if racing.peek().is_some() && racing.all(|l| laps - l >= 1.) {
                out.push(Achievement::SundayDrivers);
            }
            // A single race is its own event (Race Day).
            if self.kind.round.is_none() && !self.car_contact {
                out.push(Achievement::GentlemanDriver);
            }
        }
    }

    /// The finished round for the career event record: (event, round, won, contact).
    pub(crate) fn round(&self, position: usize) -> Option<(i32, usize, bool, bool)> {
        let (event, round) = self.kind.round?;
        Some((
            event,
            round,
            self.kind.circuit && position == 1,
            self.car_contact,
        ))
    }
}

/// Laps of the rivals still on the track (racing or classified).
fn rivals_on(f: &Field) -> impl Iterator<Item = f64> + '_ {
    f.status
        .iter()
        .zip(&f.laps)
        .skip(1)
        .filter(|(st, _)| !matches!(st, Status::Out(_)))
        .map(|(_, &l)| l)
}

// ---- The running race ----------------------------------------------------

/// The race tracker of the running race and the progress it adds to.
#[derive(Resource)]
pub(crate) struct RaceAchievements {
    circuit: bool,
    tracker: Tracker,
    progress: Progress,
    last: Option<(u64, u64)>,
    /// Unlocked in this segment, for the results screen.
    earned: Vec<Achievement>,
    shown: usize,
    round_recorded: bool,
}

impl RaceAchievements {
    /// Newly unlocked achievements of `segment` not yet taken.
    pub(crate) fn take_new(&mut self, segment: u64) -> Vec<Achievement> {
        if self.last.is_none_or(|(s, _)| s != segment) {
            return Vec::new();
        }
        let new = self.earned[self.shown..].to_vec();
        self.shown = self.earned.len();
        new
    }
}

pub(crate) fn install(app: &mut App, circuit: bool) {
    app.insert_resource(RaceAchievements {
        circuit,
        tracker: Tracker::default(),
        progress: Progress::load(crate::settings::data_dir()),
        last: None,
        earned: Vec::new(),
        shown: 0,
        round_recorded: false,
    })
    .add_systems(FixedUpdate, tick.after(crate::drive_tick));
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn tick(
    mut state: ResMut<RaceAchievements>,
    driving: Res<crate::Driving>,
    drift: Option<Res<crate::drift_event::DriftEvent>>,
    derby: Option<Res<crate::demolition_event::DemolitionEvent>>,
    le_mans: Option<Res<crate::le_mans_event::LeMansEvent>>,
    result_path: Option<Res<crate::career_screen::ResultPath>>,
    replay: Option<Res<crate::replay::Replay>>,
) {
    let now = (driving.segment, driving.runtime.ticks);
    let state = &mut *state;
    let data = crate::settings::data_dir();
    let new_segment = state.last.is_none_or(|(segment, _)| segment != now.0);
    if new_segment {
        // Distance driven since the last save of a restarted race; then the
        // file again, which a paid career event may have changed.
        if state.tracker.unsaved > 0. {
            state.progress.save(data);
        }
        state.progress = Progress::load(data);
        state.tracker = Tracker::new(Kind {
            circuit: state.circuit,
            derby: derby.is_some(),
            le_mans: le_mans.as_ref().is_some_and(|l| l.limit.is_some()),
            round: result_path.as_ref().and_then(|r| r.round()),
        });
        state.earned.clear();
        state.shown = 0;
        state.round_recorded = false;
    } else if state.last == Some(now) {
        return;
    } else if state.last.is_some_and(|(_, tick)| now.1 < tick) {
        state.tracker.rewound();
    }
    state.last = Some(now);
    if now.1 == 0
        || driving.paused
        || driving.failure.is_some()
        || replay.is_some_and(|r| r.owns_input())
    {
        return;
    }
    let check = crate::settings::diagnostics().achievements_check;
    // Scripted and autopilot races unlock nothing, except in the
    // diagnostics achievements_check validation run.
    let player = check
        || (driving.scripted_ticks.is_none()
            && driving
                .opponents
                .as_ref()
                .is_none_or(|o| o.autopilot.is_none()));
    if !player {
        return;
    }
    let runtime = &driving.runtime;
    let (car_contacts, body_contact) = contacts(&driving);
    let field = driving.opponents.as_ref().map(|o| {
        let s = &o.standings;
        Field {
            position: s.position(0),
            laps: (0..s.len()).map(|c| s.laps_covered(c)).collect(),
            status: (0..s.len()).map(|c| s.status(c)).collect(),
            over: s.over(),
        }
    });
    let [vx, vy, vz, _] = runtime.velocity();
    let sample = Sample {
        dt: grid_tools::source_vehicle::DELTA,
        pose: runtime.pose(),
        velocity: [vx, vy, vz],
        wheels_in_contact: runtime.wheels_in_contact(),
        body_contact,
        damage_percent: grid_tools::speech::total_damage_percent(&runtime.state.car.owner.vehicle),
        wrecked: runtime.terminal_wheel().is_some(),
        manual: runtime.assists.transmission
            == grid_tools::source_vehicle::assists::Transmission::Manual,
        reverse_gear: runtime.reverse_gear(),
        car_contacts,
        drift: drift
            .as_ref()
            .and_then(|d| d.entries.first())
            .map(|e| (e.scorer.combo, e.scorer.drift_duration)),
        field,
    };
    let finished = state.tracker.finished;
    let earned = state
        .tracker
        .tick(&sample, runtime.car().stem(), &mut state.progress);
    // Saved every SAVE_EVERY driven seconds and at the finish.
    let mut save = state.tracker.save_due() || (!finished && state.tracker.finished);
    // A finished career round joins the event's record.
    if !state.round_recorded
        && let Some(o) = &driving.opponents
        && o.standings.status(0) == Status::Finished
        && let Some((event, round, won, contact)) = state.tracker.round(o.standings.position(0))
    {
        state.round_recorded = true;
        state
            .progress
            .record_round(event, round, won, contact, now.1);
        save = true;
    }
    if !earned.is_empty() {
        save = true;
        let frame = (!check).then_some(now.1);
        let new = super::record(data, &earned, frame);
        state.earned.extend(new);
    }
    if save {
        state.tracker.unsaved = 0.;
        state.progress.save(data);
    }
}

/// This tick's car-to-car contacts of the field and whether the player's
/// body touched anything.
fn contacts(driving: &crate::Driving) -> (Vec<(usize, usize)>, bool) {
    use grid_tools::source_vehicle::multi::Contacted;
    match &driving.opponents {
        Some(o) => {
            let mut pairs = Vec::new();
            let mut body = false;
            for k in 0..o.multi.cars.len() {
                for (_, contacted) in o.multi.contact_impacts(k) {
                    body |= k == 0;
                    if let Contacted::Car(j) = contacted
                        && j != k
                    {
                        pairs.push((k.min(j), k.max(j)));
                    }
                }
            }
            pairs.sort_unstable();
            pairs.dedup();
            (pairs, body)
        }
        None => (Vec::new(), !driving.runtime.contact_impacts().is_empty()),
    }
}

/// A career event was paid (career_screen): its event achievements.
pub(crate) fn event_paid(event: i32, rounds: usize, won: bool) {
    let data = crate::settings::data_dir();
    let mut progress = Progress::load(data);
    let (earned, tick) = progress.event_paid(event, rounds, won);
    progress.save(data);
    if !earned.is_empty() {
        super::record(
            data,
            &earned,
            (!crate::settings::diagnostics().achievements_check).then_some(tick),
        );
    }
}

#[cfg(test)]
mod tests {
    use grid_tools::race::Out;

    use super::*;

    const DT: f32 = 1. / 60.;

    /// An upright car driving forward (+Z) at `speed` on four wheels.
    fn driving(speed: f32) -> Sample {
        let mut pose = [0.; 16];
        pose[0] = 1.;
        pose[5] = 1.;
        pose[10] = 1.;
        pose[15] = 1.;
        Sample {
            dt: DT,
            pose,
            velocity: [0., 0., speed],
            wheels_in_contact: [true; 4],
            ..Sample::default()
        }
    }

    fn field(position: usize, status: &[Status], laps: &[f64]) -> Field {
        Field {
            position,
            laps: laps.to_vec(),
            status: status.to_vec(),
            over: false,
        }
    }

    fn circuit() -> Tracker {
        Tracker::new(Kind {
            circuit: true,
            ..Kind::default()
        })
    }

    /// Runs `n` ticks of `s`; everything they earn.
    fn run(t: &mut Tracker, p: &mut Progress, s: &Sample, n: usize) -> Vec<Achievement> {
        (0..n).flat_map(|_| t.tick(s, "car", p)).collect()
    }

    /// A racing field of `cars` with the player at `position`.
    fn racing(position: usize, cars: usize) -> Field {
        field(position, &vec![Status::Racing; cars], &vec![0.; cars])
    }

    /// The player finishes first of `cars`, the rivals racing behind on the same lap.
    fn win(cars: usize) -> Field {
        let mut status = vec![Status::Racing; cars];
        status[0] = Status::Finished;
        field(1, &status, &vec![0.5; cars])
    }

    fn finish(t: &mut Tracker, p: &mut Progress, f: Field) -> Vec<Achievement> {
        let mut s = driving(30.);
        s.field = Some(f);
        t.tick(&s, "car", p)
    }

    #[test]
    fn airtime_over_one_second_without_any_contact() {
        let (mut t, mut p) = (circuit(), Progress::default());
        let mut air = driving(30.);
        air.wheels_in_contact = [false; 4];
        assert!(run(&mut t, &mut p, &air, 59).is_empty(), "under one second");
        assert_eq!(run(&mut t, &mut p, &air, 3), [Achievement::Airborne]);
        // The body scraping a wall is not flight.
        let (mut t, mut p) = (circuit(), Progress::default());
        let mut scrape = air.clone();
        scrape.body_contact = true;
        assert!(run(&mut t, &mut p, &scrape, 120).is_empty());
        // A wheel touching restarts the count.
        let (mut t, mut p) = (circuit(), Progress::default());
        run(&mut t, &mut p, &air, 50);
        run(&mut t, &mut p, &driving(30.), 1);
        assert!(run(&mut t, &mut p, &air, 50).is_empty());
    }

    #[test]
    fn a_flashback_restarts_the_airtime() {
        let (mut t, mut p) = (circuit(), Progress::default());
        let mut air = driving(30.);
        air.wheels_in_contact = [false; 4];
        run(&mut t, &mut p, &air, 50);
        t.rewound();
        assert!(run(&mut t, &mut p, &air, 50).is_empty());
    }

    /// The car turns from `from` to `to` degrees about its up axis while the
    /// velocity keeps its heading.
    fn spin(t: &mut Tracker, p: &mut Progress, from: f32, to: f32) {
        let steps = 120;
        for i in 0..=steps {
            let a = (from + (to - from) * i as f32 / steps as f32).to_radians();
            let mut s = driving(20.);
            s.pose[8] = a.sin();
            s.pose[10] = a.cos();
            s.pose[0] = a.cos();
            s.pose[2] = -a.sin();
            s.field = Some(racing(1, 2));
            t.tick(&s, "car", p);
        }
    }

    #[test]
    fn a_full_spin_then_a_win_is_spin_and_win() {
        let (mut t, mut p) = (circuit(), Progress::default());
        spin(&mut t, &mut p, 0., 360.);
        assert!(finish(&mut t, &mut p, win(2)).contains(&Achievement::SpinWin));
        // Half a spin is a slide, not a spin.
        let (mut t, mut p) = (circuit(), Progress::default());
        spin(&mut t, &mut p, 0., 180.);
        assert!(!finish(&mut t, &mut p, win(2)).contains(&Achievement::SpinWin));
        // A slide one way and back does not add up.
        let (mut t, mut p) = (circuit(), Progress::default());
        spin(&mut t, &mut p, 0., 170.);
        spin(&mut t, &mut p, 170., -170.);
        assert!(!finish(&mut t, &mut p, win(2)).contains(&Achievement::SpinWin));
        // A spin and a loss earns nothing.
        let (mut t, mut p) = (circuit(), Progress::default());
        spin(&mut t, &mut p, 0., -360.);
        let mut lost = win(2);
        lost.position = 2;
        assert!(!finish(&mut t, &mut p, lost).contains(&Achievement::SpinWin));
    }

    #[test]
    fn a_pileup_needs_more_than_three_cars_with_the_player() {
        let (mut t, mut p) = (circuit(), Progress::default());
        let mut s = driving(10.);
        s.car_contacts = vec![(0, 1), (1, 2)];
        assert!(t.tick(&s, "car", &mut p).is_empty(), "three cars");
        s.car_contacts = vec![(2, 3)];
        assert_eq!(
            t.tick(&s, "car", &mut p),
            [Achievement::RoadBlock],
            "chained within the window"
        );
        // Rivals crashing among themselves do not count.
        let (mut t, mut p) = (circuit(), Progress::default());
        s.car_contacts = vec![(1, 2), (2, 3), (3, 4), (0, 5)];
        assert!(t.tick(&s, "car", &mut p).is_empty());
        // Contacts further apart than the window are separate incidents.
        let (mut t, mut p) = (circuit(), Progress::default());
        s.car_contacts = vec![(0, 1), (1, 2)];
        t.tick(&s, "car", &mut p);
        run(
            &mut t,
            &mut p,
            &driving(10.),
            (PILEUP_WINDOW / DT) as usize + 2,
        );
        s.car_contacts = vec![(2, 3)];
        assert!(t.tick(&s, "car", &mut p).is_empty());
    }

    #[test]
    fn severe_damage_at_a_quarter_or_terminal_damage() {
        let (mut t, mut p) = (circuit(), Progress::default());
        let mut s = driving(10.);
        s.damage_percent = 24.9;
        assert!(t.tick(&s, "car", &mut p).is_empty());
        s.damage_percent = 25.;
        assert_eq!(t.tick(&s, "car", &mut p), [Achievement::CarWreck]);
        assert!(t.tick(&s, "car", &mut p).is_empty(), "once per race");
        let (mut t, mut p) = (circuit(), Progress::default());
        let mut s = driving(10.);
        s.wrecked = true;
        assert_eq!(t.tick(&s, "car", &mut p), [Achievement::CarWreck]);
    }

    #[test]
    fn drift_combo_and_drift_length() {
        let (mut t, mut p) = (circuit(), Progress::default());
        let mut s = driving(10.);
        s.drift = Some((49, 4.9));
        assert!(t.tick(&s, "car", &mut p).is_empty());
        s.drift = Some((50, 4.9));
        assert_eq!(t.tick(&s, "car", &mut p), [Achievement::ComboKing]);
        s.drift = Some((1, 5.));
        assert_eq!(t.tick(&s, "car", &mut p), [Achievement::KeepDrifting]);
    }

    fn finish_manual(t: &mut Tracker, p: &mut Progress) -> Vec<Achievement> {
        let mut s = driving(30.);
        s.manual = true;
        s.field = Some(win(2));
        t.tick(&s, "car", p)
    }

    #[test]
    fn manual_gears_for_the_whole_race() {
        let (mut t, mut p) = (circuit(), Progress::default());
        let mut s = driving(10.);
        s.manual = true;
        run(&mut t, &mut p, &s, 10);
        assert!(finish_manual(&mut t, &mut p).contains(&Achievement::StickShift));
        let (mut t, mut p) = (circuit(), Progress::default());
        run(&mut t, &mut p, &s, 10);
        run(&mut t, &mut p, &driving(10.), 1);
        assert!(!finish_manual(&mut t, &mut p).contains(&Achievement::StickShift));
    }

    #[test]
    fn hard_charger_from_the_last_slot_of_twelve() {
        for (cars, slot, expected) in [
            (12, 12, true),
            (16, 16, true),
            (12, 11, false),
            (11, 11, false),
        ] {
            let (mut t, mut p) = (circuit(), Progress::default());
            let mut s = driving(10.);
            s.field = Some(racing(slot, cars));
            t.tick(&s, "car", &mut p);
            s.field = Some(racing(1, cars));
            t.tick(&s, "car", &mut p);
            assert_eq!(
                finish(&mut t, &mut p, win(cars)).contains(&Achievement::HardCharger),
                expected,
                "{cars} {slot}"
            );
        }
    }

    #[test]
    fn crossing_the_line_backwards_to_win() {
        let (mut t, mut p) = (circuit(), Progress::default());
        run(&mut t, &mut p, &driving(10.), 1);
        let mut s = driving(-5.);
        s.field = Some(win(2));
        assert!(
            t.tick(&s, "car", &mut p)
                .contains(&Achievement::BackToFront)
        );
        let (mut t, mut p) = (circuit(), Progress::default());
        run(&mut t, &mut p, &driving(10.), 1);
        let mut s = driving(0.2);
        s.reverse_gear = true;
        s.field = Some(win(2));
        assert!(
            t.tick(&s, "car", &mut p)
                .contains(&Achievement::BackToFront)
        );
        let (mut t, mut p) = (circuit(), Progress::default());
        run(&mut t, &mut p, &driving(10.), 1);
        assert!(!finish(&mut t, &mut p, win(2)).contains(&Achievement::BackToFront));
    }

    #[test]
    fn a_win_with_every_rival_a_lap_down() {
        let st = [
            Status::Finished,
            Status::Racing,
            Status::Racing,
            Status::Out(Out::Wrecked),
        ];
        let (mut t, mut p) = (circuit(), Progress::default());
        run(&mut t, &mut p, &driving(10.), 1);
        assert!(
            finish(&mut t, &mut p, field(1, &st, &[5., 3.9, 4., 1.]))
                .contains(&Achievement::SundayDrivers)
        );
        let (mut t, mut p) = (circuit(), Progress::default());
        run(&mut t, &mut p, &driving(10.), 1);
        assert!(
            !finish(&mut t, &mut p, field(1, &st, &[5., 3.9, 4.1, 1.]))
                .contains(&Achievement::SundayDrivers)
        );
    }

    #[test]
    fn lapping_a_rival_on_track() {
        let (mut t, mut p) = (circuit(), Progress::default());
        let mut s = driving(10.);
        let st = [Status::Racing, Status::Racing, Status::Out(Out::Retired)];
        s.field = Some(field(1, &st, &[3.95, 3., 0.]));
        assert!(
            t.tick(&s, "car", &mut p).is_empty(),
            "the retired car does not count"
        );
        s.field = Some(field(1, &st, &[4., 3., 0.]));
        assert_eq!(t.tick(&s, "car", &mut p), [Achievement::YouAgain]);
        // No laps in the derby arena.
        let mut t = Tracker::new(Kind {
            derby: true,
            ..Kind::default()
        });
        assert!(!t.tick(&s, "car", &mut p).contains(&Achievement::YouAgain));
    }

    #[test]
    fn last_car_running_in_the_derby() {
        let mut p = Progress::default();
        let mut t = Tracker::new(Kind {
            derby: true,
            ..Kind::default()
        });
        let mut s = driving(5.);
        let derby = |n: usize, racing_rival: bool| {
            let mut status = vec![Status::Out(Out::Wrecked); n];
            status[0] = Status::Racing;
            status[n - 1] = if racing_rival { Status::Racing } else { Status::Out(Out::Disqualified) };
            field(0, &status, &vec![0.; n])
        };
        s.field = Some(derby(8, true));
        assert!(t.tick(&s, "car", &mut p).is_empty());
        // Below 8 cars there is no award.
        s.field = Some(derby(7, false));
        assert!(t.tick(&s, "car", &mut p).is_empty());
        s.field = Some(derby(8, false));
        assert_eq!(t.tick(&s, "car", &mut p), [Achievement::LastManStanding]);
        // Out with the last rival is no survivor; a circuit race is no derby.
        let mut t = Tracker::new(Kind {
            derby: true,
            ..Kind::default()
        });
        s.field = Some(field(
            0,
            &[Status::Out(Out::Wrecked), Status::Out(Out::Wrecked)],
            &[0.; 2],
        ));
        assert!(t.tick(&s, "car", &mut p).is_empty());
        let mut t = circuit();
        s.field = Some(field(
            1,
            &[Status::Racing, Status::Out(Out::Wrecked)],
            &[0.; 2],
        ));
        assert!(t.tick(&s, "car", &mut p).is_empty());
    }

    #[test]
    fn finishing_the_le_mans_race() {
        let mut p = Progress::default();
        let mut t = Tracker::new(Kind {
            le_mans: true,
            ..Kind::default()
        });
        let mut s = driving(30.);
        let mut f = field(5, &[Status::Estimated, Status::Racing], &[50., 51.]);
        s.field = Some(f.clone());
        assert!(t.tick(&s, "car", &mut p).is_empty(), "not over yet");
        f.over = true;
        s.field = Some(f.clone());
        assert_eq!(
            t.tick(&s, "car", &mut p),
            [Achievement::LeMansRookie],
            "any position"
        );
        let mut t = Tracker::new(Kind {
            le_mans: true,
            ..Kind::default()
        });
        f.status[0] = Status::Out(Out::Retired);
        s.field = Some(f);
        assert!(t.tick(&s, "car", &mut p).is_empty());
    }

    #[test]
    fn rolls_count_across_races() {
        let mut p = Progress {
            rolls: ROLLS - 2,
            ..Progress::default()
        };
        let mut t = circuit();
        let mut over = driving(5.);
        over.pose[5] = -1.;
        assert!(t.tick(&over, "car", &mut p).is_empty());
        assert!(
            t.tick(&over, "car", &mut p).is_empty(),
            "still the same roll"
        );
        let mut tilted = driving(5.);
        tilted.pose[5] = 0.;
        t.tick(&tilted, "car", &mut p);
        assert!(
            t.tick(&over, "car", &mut p).is_empty(),
            "not upright in between"
        );
        assert_eq!(p.rolls, ROLLS - 1);
        let mut t = circuit();
        t.tick(&driving(5.), "car", &mut p);
        assert_eq!(t.tick(&over, "car", &mut p), [Achievement::KeepRolling]);
        assert_eq!(p.rolls, ROLLS);
    }

    #[test]
    fn two_hundred_mph() {
        let (mut t, mut p) = (circuit(), Progress::default());
        assert!(
            t.tick(&driving(SPEED_DEMON - 0.1), "car", &mut p)
                .is_empty()
        );
        assert_eq!(
            t.tick(&driving(SPEED_DEMON + 0.1), "car", &mut p),
            [Achievement::SpeedDemon]
        );
    }

    #[test]
    fn odometers_total_and_per_car() {
        let mut p = Progress::default();
        assert!(p.drive("a", 499. * MILE).is_empty());
        assert_eq!(p.drive("b", 2. * MILE), [Achievement::ShortHaul]);
        assert!(p.drive("a", 200. * MILE).is_empty());
        assert_eq!(p.drive("a", 51. * MILE), [Achievement::HighMileage]);
        assert_eq!(p.drive("b", 249. * MILE), [Achievement::LongHaul]);
        assert!(p.drive("a", 1000. * MILE).is_empty(), "each line once");
        assert!((p.car_m["a"] - 1750. * MILE).abs() < 1e-6);
    }

    #[test]
    fn the_odometer_runs_while_racing_only() {
        let (mut t, mut p) = (circuit(), Progress::default());
        let mut s = driving(10.);
        s.field = Some(racing(1, 2));
        run(&mut t, &mut p, &s, 60);
        let raced = p.total_m;
        assert!((raced - 10.).abs() < 1e-3, "{raced}");
        finish(&mut t, &mut p, win(2));
        s.field = Some(win(2));
        run(&mut t, &mut p, &s, 60);
        assert!(
            p.total_m == raced,
            "the finish tick and the cool-down lap do not count"
        );
        assert!((p.car_m["car"] - p.total_m).abs() < 1e-9);
    }

    #[test]
    fn progress_survives_a_save() {
        let mut p = Progress {
            total_m: 1234.5,
            rolls: 7,
            ..Progress::default()
        };
        p.car_m.insert("ford_gt".into(), 99.);
        p.record_round(42, 0, true, false, 900);
        p.record_round(42, 1, false, true, 1800);
        assert_eq!(Progress::from_json(&p.to_json()), p);
        let dir = std::env::temp_dir().join(format!("drig-race-ach-{}", std::process::id()));
        p.save(&dir);
        assert_eq!(Progress::load(&dir), p);
        let _ = std::fs::remove_dir_all(&dir);
        // A damaged file starts over.
        assert_eq!(
            Progress::from_json(&json!({"total_m": -5, "rolls": "x"})),
            Progress::default()
        );
    }

    #[test]
    fn a_clean_single_race_win_is_a_gentleman_drive() {
        let (mut t, mut p) = (circuit(), Progress::default());
        run(&mut t, &mut p, &driving(10.), 1);
        assert!(finish(&mut t, &mut p, win(2)).contains(&Achievement::GentlemanDriver));
        let (mut t, mut p) = (circuit(), Progress::default());
        let mut s = driving(10.);
        s.car_contacts = vec![(0, 1)];
        t.tick(&s, "car", &mut p);
        assert!(!finish(&mut t, &mut p, win(2)).contains(&Achievement::GentlemanDriver));
        // Rivals touching each other do not spoil it.
        let (mut t, mut p) = (circuit(), Progress::default());
        s.car_contacts = vec![(1, 2)];
        t.tick(&s, "car", &mut p);
        assert!(finish(&mut t, &mut p, win(3)).contains(&Achievement::GentlemanDriver));
        // A career round waits for the event's end.
        let mut t = Tracker::new(Kind {
            circuit: true,
            round: Some((7, 0)),
            ..Kind::default()
        });
        run(&mut t, &mut p, &driving(10.), 1);
        assert!(!finish(&mut t, &mut p, win(2)).contains(&Achievement::GentlemanDriver));
        assert_eq!(t.round(1), Some((7, 0, true, false)));
    }

    #[test]
    fn career_events_decide_gentleman_and_the_streak() {
        let mut p = Progress::default();
        p.record_round(7, 0, true, false, 100);
        p.record_round(7, 1, true, false, 200);
        assert_eq!(
            p.event_paid(7, 2, true),
            (
                vec![Achievement::GentlemanDriver, Achievement::WinningStreak],
                200
            )
        );
        assert_eq!(p.event, None);
        // Contact in any round; a lost round; a missing round.
        p.record_round(7, 0, true, true, 100);
        p.record_round(7, 1, true, false, 200);
        assert_eq!(p.event_paid(7, 2, true).0, [Achievement::WinningStreak]);
        p.record_round(8, 0, false, false, 100);
        p.record_round(8, 1, true, false, 200);
        assert_eq!(p.event_paid(8, 2, true).0, [Achievement::GentlemanDriver]);
        p.record_round(9, 1, true, false, 200);
        assert!(p.event_paid(9, 2, true).0.is_empty(), "round 0 unseen");
        // A restarted round replaces its earlier record.
        p.record_round(9, 0, true, true, 100);
        p.record_round(9, 0, true, false, 150);
        p.record_round(9, 1, true, false, 200);
        assert_eq!(
            p.event_paid(9, 2, false).0,
            [Achievement::WinningStreak],
            "event lost on points"
        );
        // Another event's round replaces the record; a one-race event is no streak.
        p.record_round(10, 0, true, false, 100);
        p.record_round(11, 0, true, false, 100);
        assert!(p.event_paid(10, 1, true).0.is_empty());
        assert_eq!(p.event_paid(11, 1, true).0, [Achievement::GentlemanDriver]);
    }

    #[test]
    fn only_a_classified_circuit_race_has_wins() {
        let (mut t, mut p) = (Tracker::new(Kind::default()), Progress::default());
        let mut s = driving(10.);
        s.manual = true;
        run(&mut t, &mut p, &s, 1);
        s.field = Some(win(2));
        assert!(t.tick(&s, "car", &mut p).is_empty());
    }

    #[test]
    fn each_achievement_once_per_race() {
        let (mut t, mut p) = (circuit(), Progress::default());
        let fast = driving(SPEED_DEMON + 1.);
        assert_eq!(run(&mut t, &mut p, &fast, 10), [Achievement::SpeedDemon]);
    }
}
