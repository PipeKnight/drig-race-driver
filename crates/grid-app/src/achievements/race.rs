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
//! A Flashback restores this race's measures (distance, top speed, airtime,
//! rolls, spins, contact) to their values at the rewind point, as the
//! original's car monitor recordable does (write 0x99E460, apply 0x99E990);
//! unlocks already granted stay.
//!
//! [`Tracker`] is pure logic; [`tick`] feeds it from the running race.

use std::{
    collections::{BTreeMap, BTreeSet, HashSet, VecDeque},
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
/// `secondsInAir`: the time with no wheel contact must reach it
/// (0x5D4200 `1.0 <= S+0xf8`).
pub(crate) const AIRTIME: f32 = 1.;
/// `rollCount`: the rolls must exceed it (0x5D4200, strict).
pub(crate) const ROLLS: u32 = 20;
/// `fastestSpeed`, mph, as m/s: the top speed must exceed it (strict).
pub(crate) const SPEED_DEMON: f32 = 200. * MILE as f32 / 3600.;
/// `driftKingCombo` and `longestDrift` (s).
pub(crate) const DRIFT_COMBO: i32 = 50;
pub(crate) const DRIFT_SECONDS: f32 = 5.;
/// `notPileUpSize`: a pile-up has more cars than this, the player included
/// (interpretation: "over 3 cars").
pub(crate) const PILEUP_OVER: usize = 3;
/// Contacts this close together (s) belong to one pile-up (interpretation).
pub(crate) const PILEUP_WINDOW: f32 = 2.;
/// `terminalDamageAchievement`: Car Wreck needs more lattice deformation
/// (0x99EBB0) than this, strict (0x5D4200).
pub(crate) const WRECK_DEFORMATION: f32 = 0.25;
/// Hard Charger, You Again? and Sunday Drivers need more than 11 cars
/// (0x5D0EF0 and 0x5D4200 test `count > 11`).
pub(crate) const BIG_FIELD: usize = 12;
/// The spin detector's period T (0x988B30): it arms at a yaw rate of
/// 2π/(1.5 T) (80°/s) and a spin must complete within 1.5 T.
pub(crate) const SPIN_T: f32 = 3.;
/// A spin: more yaw than this (rad, 306°) one way within 1.5 [`SPIN_T`].
pub(crate) const SPIN: f32 = 5.340_708;
/// Roll thresholds by the body's up axis (pose +Y column) height: an
/// episode starts below it; each crossing of −it or back above it is a half
/// roll (monitor +0x108 and +0x10c).
pub(crate) const UPRIGHT: f32 = 0.5;
/// A roll episode ends this long (s) after its start or last half roll
/// (monitor +0x114).
pub(crate) const ROLL_SETTLE: f32 = 1.5;
/// Moving backwards over the line faster than this (m/s) counts as reverse.
pub(crate) const REVERSE_SPEED: f32 = 0.5;
/// Driven time (s) between saves of the progress during a race.
pub(crate) const SAVE_EVERY: f32 = 30.;

/// `lemansCircuitId`: the `track_model` of Record Breaker (0x5C4520), the
/// Okutama Grand Circuit, and `recordBreaker`: a lap below this many seconds.
pub(crate) const RECORD_LAYOUT: i32 = 33;
pub(crate) const RECORD_SECONDS: f64 = 90.;
/// The cars, venues and city venues that count, for the achievements page.
/// The race itself counts them in the database ([`Places`]).
pub(crate) const CARS: u32 = 45;
pub(crate) const VENUES: u32 = 15;
pub(crate) const CITIES: u32 = 7;

/// One fixed tick of the player car and the field.
#[derive(Clone, Debug, Default)]
pub(crate) struct Sample {
    pub dt: f32,
    /// Column-major body pose: +X left, +Y up, +Z forward, translation [12..15].
    pub pose: [f32; 16],
    pub velocity: [f32; 3],
    pub wheels_in_contact: [bool; 4],
    /// The car is out of the running (0x99A720: terminal damage, a lost
    /// wheel or a disqualification).
    pub terminal: bool,
    /// Lattice deformation 0..1 (0x99EBB0); read only while terminal.
    pub deformation: f32,
    pub manual: bool,
    pub reverse_gear: bool,
    /// Car-to-car contacts this tick, field indices (0 is the player).
    pub car_contacts: Vec<(usize, usize)>,
    /// The player's drift combo multiplier and current drift length (s).
    pub drift: Option<(i32, f32)>,
    /// The race's best completed lap so far (s), as the race HUD shows it.
    pub best_lap: Option<f64>,
    /// The touge was just won, its penalties and both runs counted.
    pub touge_won: bool,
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
    /// The event's laps (0x5E62B0).
    pub event_laps: u32,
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
    /// The `world_record` of the layout and the car's grade (s).
    pub world_record: Option<f64>,
    /// The layout of Record Breaker, in its own direction.
    pub record_layout: bool,
    /// A touge outside the career: its difficulty, 0 (Basic) to 5 (Ninja).
    /// One of the career is decided when its event is paid.
    pub touge: Option<usize>,
}

/// The game's lists the race counts against: which layout stands at which
/// venue, and which venues and cars count.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub(crate) struct Places {
    /// Route folder -> (`track_model.id`, `track.id`).
    routes: BTreeMap<String, (i32, i32)>,
    /// `track.count_towards_stats` (0x5CBC30) and `city_track` (0x6091A0).
    venues: BTreeSet<i32>,
    cities: BTreeSet<i32>,
    /// `vehicle.count_towards_achievement` (0x5D5F00), by car stem.
    cars: BTreeSet<String>,
}

impl Places {
    pub(crate) fn read(db: &grid_formats::database::Database) -> Self {
        let ids = |flag: &str| {
            let rows = db.table("track").into_iter().flat_map(|t| t.rows());
            rows.filter(|r| r.int(flag).is_some_and(|v| v != 0)).filter_map(|r| r.int("id")).collect()
        };
        let layouts = crate::career_screen::track_routes(db);
        let models = db.table("track_model").into_iter().flat_map(|t| t.rows());
        Self {
            routes: models
                .filter_map(|r| Some((layouts.get(&r.int("id")?)?.clone(), (r.int("id")?, r.int("track_id")?))))
                .collect(),
            venues: ids("count_towards_stats"),
            cities: ids("city_track"),
            cars: db
                .table("vehicle")
                .into_iter()
                .flat_map(|t| t.rows())
                .filter(|r| r.int("count_towards_achievement").is_some_and(|v| v != 0))
                .filter_map(|r| r.text("file_string").map(str::to_ascii_lowercase))
                .collect(),
        }
    }

    pub(crate) fn load(root: &Path) -> Self {
        grid_tools::read_database(root).map_or_else(|_| Self::default(), |db| Self::read(&db))
    }

    /// The layout and the venue of a route folder.
    fn of(&self, route: &str) -> Option<(i32, i32)> {
        self.routes.get(&route.replace('\\', "/").to_ascii_lowercase()).copied()
    }
}

/// A touge race outside the career, with its difficulty ([`Kind::touge`]).
#[derive(Resource, Clone, Copy, Debug)]
pub(crate) struct TougeLevel(pub usize);

/// Long-term progress, saved beside the unlocks.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Progress {
    /// Metres driven in all cars.
    pub total_m: f64,
    /// Accepted laps from attempts that reached the race-history boundary.
    pub total_laps: u64,
    /// Fastest speed (m/s) on a timeline that reached post-race.
    pub top_speed_mps: f64,
    pub lap_bests: LapBests,
    /// Metres driven per car (the car stem).
    pub car_m: BTreeMap<String, f64>,
    pub rolls: u32,
    pub event: Option<EventRounds>,
    /// The venues raced at (`track.id`; the original's list +0x200).
    pub venues: BTreeSet<i32>,
    /// How many of the cars, venues and cities that count are done.
    pub done: [u32; 3],
    /// The career's figures at its last save.
    pub career: super::career::Counts,
}

/// Seconds for a specific course, direction and vehicle, independent of the
/// number of laps requested. The legacy solo trial file has a different key.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct LapBests(BTreeMap<String, f64>);

impl LapBests {
    fn key(route: &str, side: u8, car: &str) -> String {
        format!("{route}:{side}:{car}").to_ascii_lowercase()
    }

    pub(crate) fn get(&self, route: &str, side: u8, car: &str) -> Option<f64> {
        self.0.get(&Self::key(route, side, car)).copied()
    }

    fn record(&mut self, route: &str, side: u8, car: &str, seconds: f64) {
        if seconds.is_finite() && seconds > 0. {
            self.0.entry(Self::key(route, side, car))
                .and_modify(|best| *best = best.min(seconds))
                .or_insert(seconds);
        }
    }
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

    pub(crate) fn save(&self, data: &Path) -> bool {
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
            return false;
        }
        true
    }

    fn to_json(&self) -> Value {
        json!({
            "version": 1,
            "total_m": self.total_m,
            "total_laps": self.total_laps,
            "top_speed_mps": self.top_speed_mps,
            "lap_bests": self.lap_bests.0,
            "car_m": self.car_m,
            "rolls": self.rolls,
            "venues": self.venues,
            "done": self.done,
            "career": json!({
                "regions": self.career.regions,
                "sponsors": self.career.sponsors,
                "trophies": self.career.trophies,
                "money": self.career.money,
            }),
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
        let count = |v: &Value| v.as_u64().unwrap_or(0).min(u32::MAX as u64) as u32;
        Self {
            total_m: f(&v["total_m"]),
            total_laps: v["total_laps"].as_u64().unwrap_or_default(),
            top_speed_mps: f(&v["top_speed_mps"]),
            lap_bests: LapBests(v["lap_bests"].as_object().into_iter().flatten()
                .filter_map(|(key, value)| {
                    let seconds = f(value);
                    (seconds > 0.).then(|| (key.clone(), seconds))
                })
                .collect()),
            car_m: v["car_m"]
                .as_object()
                .map(|cars| cars.iter().map(|(k, m)| (k.clone(), f(m))).collect())
                .unwrap_or_default(),
            rolls: count(&v["rolls"]),
            venues: v["venues"].as_array().into_iter().flatten().filter_map(|id| id.as_i64()?.try_into().ok()).collect(),
            done: [0, 1, 2].map(|i| count(&v["done"][i])),
            career: super::career::Counts {
                regions: count(&v["career"]["regions"]),
                sponsors: count(&v["career"]["sponsors"]),
                trophies: count(&v["career"]["trophies"]),
                money: v["career"]["money"].as_i64().unwrap_or(0),
            },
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

    /// Gotta Drive 'Em All, Globe Hopper and City Slicker (0x5D5F00): every
    /// car, venue or city that counts has been driven. Laps kept from before
    /// the venues were kept count too.
    pub(crate) fn history_unlocks(&mut self, places: &Places) -> Vec<Achievement> {
        let raced = self.lap_bests.0.keys().filter_map(|key| places.of(key.rsplitn(3, ':').nth(2)?));
        self.venues.extend(raced.map(|(_, venue)| venue));
        let driven = |car: &&String| self.car_m.iter().any(|(stem, m)| *m > 0. && stem.eq_ignore_ascii_case(car));
        self.done = [
            places.cars.iter().filter(driven).count() as u32,
            places.venues.intersection(&self.venues).count() as u32,
            places.cities.intersection(&self.venues).count() as u32,
        ];
        let all = [places.cars.len(), places.venues.len(), places.cities.len()];
        [Achievement::EveryCar, Achievement::GlobeHopper, Achievement::CitySlicker]
            .into_iter()
            .zip(self.done.into_iter().zip(all))
            .filter(|&(_, (done, all))| all > 0 && done as usize == all)
            .map(|(achievement, _)| achievement)
            .collect()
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

/// The measures of one race a Flashback restores (the car monitor's
/// recordable 0x99E460/0x99E990: distance +0x60, top speed +0x70, airtime
/// +0xf8, the roll episode and total, the spin detector with its count, the
/// contact byte +0x154).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Stats {
    /// Metres driven this race.
    pub distance_m: f64,
    /// Top speed this race (m/s).
    pub top_speed: f32,
    /// Seconds with no wheel contact.
    air: f32,
    roll: Option<Roll>,
    /// Rolls this race: the rounded half rolls of finished episodes.
    pub rolls: u32,
    /// The body's last heading (rad) about the vertical axis.
    heading: Option<f32>,
    /// The armed spin detector: yaw so far (rad) and its time (s).
    turning: Option<(f32, f32)>,
    pub spins: u32,
    /// The player touched another car.
    pub car_contact: bool,
}

/// A roll episode (monitor +0x118 timer, +0x11c half rolls, +0x129 side).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Roll {
    inverted: bool,
    timer: f32,
    halves: f32,
}

/// The state of one race attempt (a segment).
#[derive(Clone, Debug, Default)]
pub(crate) struct Tracker {
    kind: Kind,
    stats: Stats,
    /// Recent car-to-car contacts: (age s, a, b).
    contacts: Vec<(f32, usize, usize)>,
    /// The car was out of the running at the last tick.
    terminal: bool,
    /// Times the car became terminal this race (monitor +0x98; a Flashback
    /// does not restore it).
    wrecks: u32,
    /// Manual gears at every tick so far.
    manual: bool,
    /// Grid: (start position, cars), from the first tick with standings.
    grid: Option<(usize, usize)>,
    finished: bool,
    /// Ticks since the finish.
    after_finish: u32,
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
            ..Self::default()
        }
    }

    /// The measures a Flashback restores.
    pub(crate) fn stats(&self) -> Stats {
        self.stats
    }

    /// A Flashback rewound the race to where the measures were `to`: this
    /// race's distance and rolls leave the long-term progress again.
    pub(crate) fn restore(&mut self, to: Stats, car: &str, progress: &mut Progress) {
        let metres = to.distance_m - self.stats.distance_m;
        progress.total_m = (progress.total_m + metres).max(0.);
        if let Some(m) = progress.car_m.get_mut(car) {
            *m = (*m + metres).max(0.);
        }
        progress.rolls = progress
            .rolls
            .saturating_add(to.rolls)
            .saturating_sub(self.stats.rolls);
        self.stats = to;
        self.contacts.clear();
    }

    /// A Flashback rewound the race to a point with no recorded measures:
    /// the continuous ones restart.
    pub(crate) fn rewound(&mut self) {
        self.stats.air = 0.;
        self.stats.roll = None;
        self.stats.heading = None;
        self.stats.turning = None;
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
        // Car Wreck (0x5D4200): the car became terminal this race, is still
        // terminal and its lattice is deformed by more than 0.25.
        if s.terminal && !self.terminal {
            self.wrecks += 1;
        }
        self.terminal = s.terminal;
        if !self.finished && self.wrecks > 0 && s.terminal && s.deformation > WRECK_DEFORMATION {
            out.push(Achievement::CarWreck);
        }
        self.pileup(s, &mut out);
        // The last lap may reach the timer a tick after the finish; laps of
        // the cool-down are nobody's.
        self.after_finish += u32::from(self.finished);
        if self.after_finish <= 2 {
            self.lap(s, &mut out);
        }
        if s.touge_won && self.kind.touge.is_some_and(|star| star as i32 >= super::career::EXTREME) {
            out.push(Achievement::TougeKing);
        }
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
        let metres = f64::from(speed * s.dt);
        self.stats.distance_m += metres;
        out.extend(progress.drive(car, metres));
        self.unsaved += s.dt;
        let stats = &mut self.stats;
        stats.top_speed = stats.top_speed.max(speed);
        if stats.top_speed > SPEED_DEMON {
            out.push(Achievement::SpeedDemon);
        }
        if !s.manual {
            self.manual = false;
        }
        // Airtime: no wheel contact (a body scraping a wall does not stop it).
        if s.wheels_in_contact.iter().any(|&c| c) {
            stats.air = 0.;
        } else {
            stats.air += s.dt;
            if stats.air >= AIRTIME {
                out.push(Achievement::Airborne);
            }
        }
        self.roll(s, progress, out);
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

    /// Roll episodes (0xA053F0): the up axis below [`UPRIGHT`] starts one;
    /// each crossing below −[`UPRIGHT`] or back above [`UPRIGHT`] adds a half
    /// roll and restarts the timer; [`ROLL_SETTLE`] without one ends the
    /// episode, which adds its half rolls rounded (to even, as the x87
    /// default) to the rolls.
    fn roll(&mut self, s: &Sample, progress: &mut Progress, out: &mut Vec<Achievement>) {
        let up = s.pose[5];
        let Some(roll) = &mut self.stats.roll else {
            if up < UPRIGHT {
                self.stats.roll = Some(Roll::default());
            }
            return;
        };
        roll.timer += s.dt;
        if roll.timer >= ROLL_SETTLE {
            let rolls = roll.halves.round_ties_even() as u32;
            self.stats.roll = None;
            self.stats.rolls += rolls;
            progress.rolls = progress.rolls.saturating_add(rolls);
            if progress.rolls > ROLLS {
                out.push(Achievement::KeepRolling);
            }
        } else if (!roll.inverted && up < -UPRIGHT) || (roll.inverted && up > UPRIGHT) {
            roll.halves += 0.5;
            roll.inverted = !roll.inverted;
            roll.timer = 0.;
        }
    }

    /// The spin detector (0x988B30) on the body's heading about the vertical
    /// axis: a yaw rate of at least 2π/(1.5 T) arms it; yaw one way of more
    /// than [`SPIN`] within 1.5 T is a spin; turning back or running out of
    /// time disarms it. There is no speed minimum.
    fn spin(&mut self, s: &Sample) {
        let stats = &mut self.stats;
        let (fx, fz) = (s.pose[8], s.pose[10]);
        if fx.hypot(fz) < 1e-3 || s.dt <= 0. {
            stats.heading = None;
            stats.turning = None;
            return;
        }
        let heading = fx.atan2(fz);
        let Some(last) = stats.heading.replace(heading) else {
            return;
        };
        let mut d = heading - last;
        if d > PI {
            d -= TAU;
        } else if d < -PI {
            d += TAU;
        }
        let window = 1.5 * SPIN_T;
        stats.turning = match stats.turning {
            Some((angle, _)) if angle * d < 0. => None,
            Some((angle, time)) => {
                let (angle, time) = (angle + d, time + s.dt);
                if angle.abs() > SPIN {
                    stats.spins += 1;
                    None
                } else if time > window {
                    None
                } else {
                    Some((angle, time))
                }
            }
            None if (d / s.dt).abs() >= TAU / window => Some((d, s.dt)),
            None => None,
        };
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
                    self.stats.car_contact = true;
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

    /// Hot Lap (0x5C3890): below the original's record for the layout and the
    /// car's grade, as the HUD's "World record". Record Breaker (0x5C4520):
    /// the Okutama Grand Circuit in under 90 s, whatever the car; the
    /// original leaves out laps of a second or less.
    fn lap(&self, s: &Sample, out: &mut Vec<Achievement>) {
        let Some(lap) = s.best_lap.filter(|lap| *lap > 1.) else {
            return;
        };
        if self.kind.world_record.is_some_and(|record| lap < record) {
            out.push(Achievement::HotLap);
        }
        if self.kind.record_layout && lap < RECORD_SECONDS {
            out.push(Achievement::RecordBreaker);
        }
    }

    fn field(&mut self, s: &Sample, f: &Field, out: &mut Vec<Achievement>) {
        let Some(&player) = f.status.first() else {
            return;
        };
        let laps = f.laps.first().copied().unwrap_or(0.);
        let rivals = || f.status.iter().zip(&f.laps).skip(1);
        // You Again? (0x5D4200): more than 11 cars, game mode 0 (a career
        // round), event laps > 1, the player not finished; not in the derby
        // arena, which has no laps.
        if !self.kind.derby
            && self.kind.round.is_some()
            && f.status.len() >= BIG_FIELD
            && f.event_laps > 1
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
        // Sunday Drivers (0x5D0EF0): at the player's finish, win or not, more
        // than 11 cars, event laps > 1 and every other car (finished, running
        // or out) at least a lap behind.
        if self.kind.circuit
            && f.status.len() >= BIG_FIELD
            && f.event_laps > 1
            && f.laps.iter().skip(1).all(|&l| laps - l >= 1.)
        {
            out.push(Achievement::SundayDrivers);
        }
        let won = self.kind.circuit && f.position == 1 && self.started;
        if won {
            if self.stats.spins > 0 {
                out.push(Achievement::SpinWin);
            }
            if self.manual {
                out.push(Achievement::StickShift);
            }
            if self
                .grid
                .is_some_and(|(slot, cars)| cars >= BIG_FIELD && slot == cars)
            {
                out.push(Achievement::HardCharger);
            }
            let forward =
                s.pose[8] * s.velocity[0] + s.pose[9] * s.velocity[1] + s.pose[10] * s.velocity[2];
            if s.reverse_gear || forward < -REVERSE_SPEED {
                out.push(Achievement::BackToFront);
            }
            // A single race is its own event (Race Day).
            if self.kind.round.is_none() && !self.stats.car_contact {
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
            self.stats.car_contact,
        ))
    }
}

// ---- The running race ----------------------------------------------------

/// The race tracker of the running race and the progress it adds to.
#[derive(Resource, Default)]
pub(crate) struct RaceAchievements {
    circuit: bool,
    tracker: Tracker,
    progress: Progress,
    places: Places,
    last: Option<(u64, u64)>,
    /// The tracker's measures after each processed tick, kept while the
    /// Instant Replay window (the reach of a Flashback) covers it.
    history: VecDeque<(u64, Stats)>,
    /// Unlocked in this segment, for the results screen.
    earned: Vec<Achievement>,
    shown: usize,
    round_recorded: bool,
    history_segment: Option<u64>,
    progress_dirty: bool,
}

impl RaceAchievements {
    /// Adopt the completed Flashback before the player can pause or retire.
    /// There need not be another driving tick before history is saved.
    pub(crate) fn rewind_to(&mut self, segment: u64, tick: u64, car: &str) {
        if self.last.is_none_or(|(s, _)| s != segment) || self.history.is_empty() {
            return;
        }
        self.last = Some((segment, tick));
        self.history.truncate(self.history.partition_point(|&(t, _)| t <= tick));
        if let Some(&(_, stats)) = self.history.back() {
            self.tracker.restore(stats, car, &mut self.progress);
            self.progress_dirty = true;
        } else {
            self.tracker.rewound();
        }
    }

    fn save_progress(&mut self, data: &Path) {
        self.progress_dirty = !self.progress.save(data);
        if !self.progress_dirty {
            self.tracker.unsaved = 0.;
        }
    }

    /// Mirrors the profile-history update on post-race entry. Pausing and
    /// restarting the live attempt do not pass through this boundary.
    pub(crate) fn record_history(&mut self, driving: &crate::Driving, trial: &crate::time_trial::Trial) {
        if self.history_segment == Some(driving.segment) || !tracked_player(driving) {
            return;
        }
        self.history_segment = Some(driving.segment);
        self.count_places(driving);
        let laps = trial.state.completed_laps() as u64;
        // Unlike distance, do not persist a transient peak during the race:
        // the player can still rewind or discard this attempt.
        let speed = f64::from(self.tracker.stats().top_speed);
        if self.last.is_some_and(|(segment, _)| segment == driving.segment)
            && speed.is_finite() && speed > self.progress.top_speed_mps
        {
            self.progress.top_speed_mps = speed;
        } else if laps == 0 {
            return;
        }
        self.progress.total_laps = self.progress.total_laps.saturating_add(laps);
        if let Some(seconds) = trial.state.best_completed_lap() {
            let route = driving.runtime.route();
            self.progress.lap_bests.record(
                route.path(), route.subroute(), driving.runtime.car().stem(), seconds,
            );
        }
        self.save_progress(crate::settings::data_dir());
        log_line!(
            "drive_race_history version=1 segment={} accepted_laps={laps} total_laps={} saved={}",
            driving.segment, self.progress.total_laps, !self.progress_dirty
        );
    }

    /// The venue of a race the player drove, and what the cars and venues so
    /// far earn.
    fn count_places(&mut self, driving: &crate::Driving) {
        if !self.tracker.started || self.last.is_none_or(|(segment, _)| segment != driving.segment) {
            return;
        }
        let before = (self.progress.venues.len(), self.progress.done);
        self.progress.venues.extend(self.places.of(driving.runtime.route().path()).map(|(_, venue)| venue));
        let earned = self.progress.history_unlocks(&self.places);
        if before != (self.progress.venues.len(), self.progress.done) {
            self.save_progress(crate::settings::data_dir());
        }
        let check = crate::settings::diagnostics().achievements_check;
        let new = super::record(crate::settings::data_dir(), &earned, (!check).then_some(driving.runtime.ticks));
        self.earned.extend(new);
    }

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
        progress: Progress::load(crate::settings::data_dir()),
        ..default()
    })
    .add_systems(FixedUpdate, tick.after(crate::drive_tick).before(crate::touge_event::tick))
    .add_systems(Last, flush_progress_on_exit);
}

fn flush_progress_on_exit(mut exit: MessageReader<bevy::app::AppExit>, mut state: ResMut<RaceAchievements>) {
    if exit.read().next().is_some() && state.progress_dirty {
        state.save_progress(crate::settings::data_dir());
    }
}

pub(crate) fn tracked_player(driving: &crate::Driving) -> bool {
    crate::settings::diagnostics().achievements_check
        || (driving.scripted_ticks.is_none()
            && driving.opponents.as_ref().is_none_or(|o| o.autopilot.is_none()))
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
    (places, world, touge, touge_level): Measures,
) {
    let now = (driving.segment, driving.runtime.ticks);
    let state = &mut *state;
    let data = crate::settings::data_dir();
    let new_segment = state.last.is_none_or(|(segment, _)| segment != now.0);
    if new_segment {
        // Distance driven since the last save of a restarted race; then the
        // file again, which a paid career event may have changed.
        if state.progress_dirty || state.tracker.unsaved > 0. {
            state.save_progress(data);
        }
        if !state.progress_dirty {
            state.progress = Progress::load(data);
        }
        if let Some(places) = &places {
            state.places.clone_from(places);
        }
        let route = driving.runtime.route();
        state.tracker = Tracker::new(Kind {
            circuit: state.circuit,
            derby: derby.is_some(),
            le_mans: le_mans.as_ref().is_some_and(|l| l.limit.is_some()),
            round: result_path.as_ref().and_then(|r| r.round()),
            world_record: world.as_ref().and_then(|w| w.0),
            record_layout: route.subroute() == 0
                && state.places.of(route.path()).is_some_and(|(layout, _)| layout == RECORD_LAYOUT),
            touge: touge_level.as_ref().map(|level| level.0),
        });
        state.earned.clear();
        state.shown = 0;
        state.round_recorded = false;
        state.history.clear();
    } else if state.last == Some(now) {
        return;
    }
    state.last = Some(now);
    if now.1 == 0
        || driving.paused
        || driving.failure.is_some()
        // Replay still owns the exit key on the first live frame. That
        // frame's physics ticks count even though menus cannot take input.
        || replay.as_ref().is_some_and(|r| r.session.is_some())
    {
        return;
    }
    let check = crate::settings::diagnostics().achievements_check;
    // Scripted and autopilot races unlock nothing, except in the
    // diagnostics achievements_check validation run.
    if !tracked_player(&driving) {
        return;
    }
    let runtime = &driving.runtime;
    let car = runtime.car().stem();
    let field = driving.opponents.as_ref().map(|o| {
        let s = &o.standings;
        Field {
            position: s.position(0),
            laps: (0..s.len()).map(|c| s.laps_covered(c)).collect(),
            status: (0..s.len()).map(|c| s.status(c)).collect(),
            over: s.over(),
            event_laps: s.laps(),
        }
    });
    let [vx, vy, vz, _] = runtime.velocity();
    let terminal = runtime.not_running();
    let sample = Sample {
        dt: grid_tools::source_vehicle::DELTA,
        pose: runtime.pose(),
        velocity: [vx, vy, vz],
        wheels_in_contact: runtime.wheels_in_contact(),
        terminal,
        deformation: if terminal {
            grid_tools::speech::lattice_deformation(&runtime.state.car.owner.vehicle)
        } else {
            0.
        },
        manual: runtime.assists.transmission
            == grid_tools::source_vehicle::assists::Transmission::Manual,
        reverse_gear: runtime.reverse_gear(),
        car_contacts: car_contacts(&driving),
        drift: drift
            .as_ref()
            .and_then(|d| d.entries.first())
            .map(|e| (e.scorer.combo, e.scorer.drift_duration)),
        best_lap: runtime.lap.as_ref().and_then(|lap| lap.best_lap),
        touge_won: touge_level.is_some() && touge_won(touge.as_deref(), field.as_ref()),
        field,
    };
    let finished = state.tracker.finished;
    let earned = state.tracker.tick(&sample, car, &mut state.progress);
    // The measures for a later Flashback, back to the replay window's start.
    match &replay {
        Some(replay) => {
            state.history.push_back((now.1, state.tracker.stats()));
            let start = replay.stream.memory_start();
            if start < replay.stream.frames().end {
                let oldest = replay.stream.tick(start);
                while state.history.len() > 1 && state.history[1].0 <= oldest {
                    state.history.pop_front();
                }
            }
        }
        None => state.history.clear(),
    }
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
        state.save_progress(data);
    }
}

/// What a race is measured against: the game's lists, the lap record, and a
/// touge with its difficulty.
type Measures<'w> = (
    Option<Res<'w, Places>>,
    Option<Res<'w, crate::race_hud::WorldRecord>>,
    Option<Res<'w, crate::touge_event::TougeEvent>>,
    Option<Res<'w, TougeLevel>>,
);

/// The player won the touge: by the total of its two runs, or by the only run
/// of a midnight one.
fn touge_won(event: Option<&crate::touge_event::TougeEvent>, field: Option<&Field>) -> bool {
    match event {
        Some(event) => {
            event.decided() && event.standings().first().is_some_and(|first| first.car == 0 && first.total().is_some())
        }
        None => field.is_some_and(|f| f.position == 1 && f.status.first() == Some(&Status::Finished)),
    }
}

/// This tick's car-to-car contacts of the field.
fn car_contacts(driving: &crate::Driving) -> Vec<(usize, usize)> {
    use grid_tools::source_vehicle::multi::Contacted;
    match &driving.opponents {
        Some(o) => {
            let mut pairs = Vec::new();
            // Civilian cars count towards no achievement (database vehicle 57).
            for k in 0..o.race_cars() {
                for (_, contacted) in o.multi.contact_impacts(k) {
                    if let Contacted::Car(j) = contacted
                        && j != k
                        && j < o.race_cars()
                    {
                        pairs.push((k.min(j), k.max(j)));
                    }
                }
            }
            pairs.sort_unstable();
            pairs.dedup();
            pairs
        }
        None => Vec::new(),
    }
}

/// A career event was paid (career_screen): its newly unlocked event
/// achievements.
pub(crate) fn event_paid(event: i32, rounds: usize, won: bool) -> Vec<Achievement> {
    let data = crate::settings::data_dir();
    let mut progress = Progress::load(data);
    let (earned, tick) = progress.event_paid(event, rounds, won);
    progress.save(data);
    super::record(data, &earned, (!crate::settings::diagnostics().achievements_check).then_some(tick))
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
            event_laps: 5,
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
    fn airtime_of_one_second_without_wheel_contact() {
        let (mut t, mut p) = (circuit(), Progress::default());
        let mut air = driving(30.);
        air.wheels_in_contact = [false; 4];
        assert!(run(&mut t, &mut p, &air, 59).is_empty(), "under one second");
        assert_eq!(run(&mut t, &mut p, &air, 3), [Achievement::Airborne]);
        // One wheel down is not flight; the body touching does not matter
        // (the sample has no body contact).
        let (mut t, mut p) = (circuit(), Progress::default());
        let mut one = air.clone();
        one.wheels_in_contact[2] = true;
        assert!(run(&mut t, &mut p, &one, 120).is_empty());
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

    /// The car turns from `from` to `to` degrees in `seconds` at `speed`.
    fn turn(t: &mut Tracker, p: &mut Progress, from: f32, to: f32, seconds: f32, speed: f32) {
        let steps = (seconds / DT).round() as usize;
        for i in 0..=steps {
            let a = (from + (to - from) * i as f32 / steps as f32).to_radians();
            let mut s = driving(speed);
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
        assert_eq!(t.stats().spins, 1);
        assert!(finish(&mut t, &mut p, win(2)).contains(&Achievement::SpinWin));
        // Half a spin is a slide, not a spin.
        let (mut t, mut p) = (circuit(), Progress::default());
        spin(&mut t, &mut p, 0., 180.);
        assert!(!finish(&mut t, &mut p, win(2)).contains(&Achievement::SpinWin));
        // A slide one way and back does not add up.
        let (mut t, mut p) = (circuit(), Progress::default());
        spin(&mut t, &mut p, 0., 170.);
        spin(&mut t, &mut p, 170., 0.);
        assert!(!finish(&mut t, &mut p, win(2)).contains(&Achievement::SpinWin));
        // Just over 306° within 4.5 s counts, 300° does not.
        for (degrees, spun) in [(310., 1), (300., 0)] {
            let (mut t, mut p) = (circuit(), Progress::default());
            turn(&mut t, &mut p, 0., degrees, 2., 20.);
            assert_eq!(t.stats().spins, spun, "{degrees}");
        }
        // Too slow to arm (36°/s), or armed but past 306° only after 4.5 s.
        let (mut t, mut p) = (circuit(), Progress::default());
        turn(&mut t, &mut p, 0., 360., 10., 20.);
        assert_eq!(t.stats().spins, 0);
        let (mut t, mut p) = (circuit(), Progress::default());
        turn(&mut t, &mut p, 0., 100., 1., 20.);
        turn(&mut t, &mut p, 100., 330., 4., 20.);
        assert_eq!(t.stats().spins, 0);
        // No speed minimum: a car spinning on the spot.
        let (mut t, mut p) = (circuit(), Progress::default());
        turn(&mut t, &mut p, 0., -360., 2., 0.);
        assert_eq!(t.stats().spins, 1);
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
    fn a_wreck_is_terminal_damage_with_a_deformed_lattice() {
        let out = |status| {
            let mut st = vec![Status::Racing; 2];
            st[0] = status;
            Some(field(1, &st, &[1., 1.]))
        };
        let (mut t, mut p) = (circuit(), Progress::default());
        let mut s = driving(10.);
        s.field = out(Status::Racing);
        t.tick(&s, "car", &mut p);
        // Terminal, but the lattice is barely bent; the player is out at once.
        s.terminal = true;
        s.deformation = 0.25;
        s.field = out(Status::Out(Out::Wrecked));
        assert!(t.tick(&s, "car", &mut p).is_empty(), "strictly above 0.25");
        s.deformation = 0.26;
        assert_eq!(t.tick(&s, "car", &mut p), [Achievement::CarWreck]);
        assert!(t.tick(&s, "car", &mut p).is_empty(), "once per race");
        // Deformed but running: no wreck.
        let (mut t, mut p) = (circuit(), Progress::default());
        let mut s = driving(10.);
        s.deformation = 0.9;
        assert!(run(&mut t, &mut p, &s, 10).is_empty());
        // Terminal again after a Flashback to before the failure still counts:
        // the failure count is not restored.
        let (mut t, mut p) = (circuit(), Progress::default());
        let mut s = driving(10.);
        let before = t.stats();
        s.terminal = true;
        t.tick(&s, "car", &mut p);
        t.restore(before, "car", &mut p);
        s.deformation = 0.5;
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

    /// The player finished `cars` cars with 5 laps; rivals on 3.9 laps, one
    /// out on 1.
    fn lapped_field(cars: usize) -> Field {
        let mut status = vec![Status::Racing; cars];
        status[0] = Status::Finished;
        status[cars - 1] = Status::Out(Out::Wrecked);
        let mut laps = vec![3.9; cars];
        laps[0] = 5.;
        laps[cars - 1] = 1.;
        field(1, &status, &laps)
    }

    #[test]
    fn every_other_car_a_lap_down_at_the_finish() {
        let sunday = |t: &mut Tracker, f: Field| {
            let mut p = Progress::default();
            run(t, &mut p, &driving(10.), 1);
            finish(t, &mut p, f).contains(&Achievement::SundayDrivers)
        };
        assert!(sunday(&mut circuit(), lapped_field(12)));
        // In a career round too, and not only for a win: the finish decides.
        let mut career = Tracker::new(Kind {
            circuit: true,
            round: Some((3, 1)),
            ..Kind::default()
        });
        let mut not_won = lapped_field(12);
        not_won.position = 2;
        assert!(sunday(&mut career, not_won));
        // 11 cars; one car (even a finished one) less than a lap behind;
        // a one-lap event; no circuit race.
        assert!(!sunday(&mut circuit(), lapped_field(11)));
        let mut close = lapped_field(12);
        close.status[4] = Status::Finished;
        close.laps[4] = 4.1;
        assert!(!sunday(&mut circuit(), close));
        let mut one_lap = lapped_field(12);
        one_lap.event_laps = 1;
        assert!(!sunday(&mut circuit(), one_lap));
        assert!(!sunday(&mut Tracker::new(Kind::default()), lapped_field(12)));
    }

    #[test]
    fn lapping_a_rival_on_track() {
        let career = || {
            Tracker::new(Kind {
                circuit: true,
                round: Some((3, 0)),
                ..Kind::default()
            })
        };
        let field = |cars: usize, lead: f64| {
            let mut status = vec![Status::Racing; cars];
            status[cars - 1] = Status::Out(Out::Retired);
            let mut laps = vec![3.5; cars];
            laps[0] = 3. + lead;
            laps[cars - 1] = 0.;
            field(1, &status, &laps)
        };
        let lapping = |t: &mut Tracker, f: Field| {
            let mut s = driving(10.);
            s.field = Some(f);
            t.tick(&s, "car", &mut Progress::default())
                .contains(&Achievement::YouAgain)
        };
        assert!(
            !lapping(&mut career(), field(12, 1.45)),
            "the retired car does not count"
        );
        assert!(lapping(&mut career(), field(12, 1.5)));
        // 11 cars; a one-lap event; Race Day (game mode 0 is the career).
        assert!(!lapping(&mut career(), field(11, 1.5)));
        let mut one_lap = field(12, 1.5);
        one_lap.event_laps = 1;
        assert!(!lapping(&mut career(), one_lap));
        assert!(!lapping(&mut circuit(), field(12, 1.5)));
        // No laps in the derby arena.
        let mut derby = Tracker::new(Kind {
            derby: true,
            round: Some((3, 0)),
            ..Kind::default()
        });
        assert!(!lapping(&mut derby, field(12, 1.5)));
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

    /// The body's up axis at height `up` for `seconds`.
    fn lean(t: &mut Tracker, p: &mut Progress, up: f32, seconds: f32) -> Vec<Achievement> {
        let mut s = driving(5.);
        s.pose[5] = up;
        run(t, p, &s, (seconds / DT).round() as usize)
    }

    #[test]
    fn rolls_are_rounded_half_rolls_per_episode() {
        // A full roll: over onto the roof and back onto the wheels; the
        // episode ends 1.5 s after the last half roll.
        let (mut t, mut p) = (circuit(), Progress::default());
        lean(&mut t, &mut p, 0., 0.2);
        lean(&mut t, &mut p, -1., 0.5);
        lean(&mut t, &mut p, 1., 1.4);
        assert_eq!(p.rolls, 0, "the episode is still open");
        lean(&mut t, &mut p, 1., 0.2);
        assert_eq!((p.rolls, t.stats().rolls), (1, 1));
        // Onto the roof and resting there: half a roll rounds to none.
        let (mut t, mut p) = (circuit(), Progress::default());
        lean(&mut t, &mut p, -1., 3.);
        assert_eq!(p.rolls, 0);
        // One and a half rolls round to two; on the side for long is none.
        let (mut t, mut p) = (circuit(), Progress::default());
        for up in [-1., 1., -1.] {
            lean(&mut t, &mut p, up, 0.5);
        }
        lean(&mut t, &mut p, -1., 1.6);
        assert_eq!(p.rolls, 2);
        let (mut t, mut p) = (circuit(), Progress::default());
        lean(&mut t, &mut p, 0., 5.);
        assert_eq!(p.rolls, 0, "lying on the side");
    }

    #[test]
    fn keep_rolling_above_twenty_across_races() {
        let mut p = Progress {
            rolls: ROLLS - 1,
            ..Progress::default()
        };
        let roll = |t: &mut Tracker, p: &mut Progress| {
            lean(t, p, -1., 0.5);
            lean(t, p, 1., 2.)
        };
        assert!(roll(&mut circuit(), &mut p).is_empty());
        assert_eq!(p.rolls, ROLLS, "twenty is not enough");
        assert_eq!(roll(&mut circuit(), &mut p), [Achievement::KeepRolling]);
        assert_eq!(p.rolls, ROLLS + 1);
    }

    #[test]
    fn a_rewind_discards_future_records_before_an_immediate_retirement() {
        let mut race = RaceAchievements { last: Some((1, 3)), ..default() };
        for (tick, speed) in [(1, 10.), (2, 30.), (3, 65.)] {
            race.tracker.tick(&driving(speed), "car", &mut race.progress);
            race.history.push_back((tick, race.tracker.stats()));
        }
        let retained = race.history[1].1;
        race.rewind_to(1, 2, "car");
        assert_eq!(race.tracker.stats().top_speed, 30.);
        assert_eq!(race.history.back(), Some(&(2, retained)));
        assert!((race.progress.total_m - retained.distance_m).abs() < 1e-6);
        assert!(race.progress_dirty);
        // A second jump must not find the discarded peak at the same tick.
        race.tracker.tick(&driving(20.), "car", &mut race.progress);
        race.history.push_back((3, race.tracker.stats()));
        race.rewind_to(1, 3, "car");
        assert_eq!(race.tracker.stats().top_speed, 30.);
    }

    #[test]
    fn a_flashback_restores_the_race_measures() {
        let (mut t, mut p) = (circuit(), Progress::default());
        let mut s = driving(20.);
        s.field = Some(racing(1, 2));
        run(&mut t, &mut p, &s, 60);
        let at = t.stats();
        let (total, car) = (p.total_m, p.car_m["car"]);
        // Past the rewind point: faster, a roll, a spin, contact.
        let mut fast = driving(80.);
        fast.field = Some(racing(1, 2));
        fast.car_contacts = vec![(0, 1)];
        run(&mut t, &mut p, &fast, 60);
        lean(&mut t, &mut p, -1., 0.5);
        lean(&mut t, &mut p, 1., 2.);
        spin(&mut t, &mut p, 0., 360.);
        let later = t.stats();
        assert!(later.top_speed > at.top_speed && later.rolls == 1 && later.spins == 1);
        assert!(later.car_contact && later.distance_m > at.distance_m);
        p.rolls += 5; // rolls of earlier races stay
        t.restore(at, "car", &mut p);
        assert_eq!(t.stats(), at);
        assert!((p.total_m - total).abs() < 1e-6 && (p.car_m["car"] - car).abs() < 1e-6);
        assert_eq!(p.rolls, 5);
        assert!(finish(&mut t, &mut p, win(2)).contains(&Achievement::GentlemanDriver));
    }

    #[test]
    fn two_hundred_mph() {
        let (mut t, mut p) = (circuit(), Progress::default());
        assert!(
            t.tick(&driving(SPEED_DEMON), "car", &mut p)
                .is_empty(),
            "strictly above"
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
    fn personal_bests_separate_layout_direction_and_car_and_ignore_bad_times() {
        let mut p = Progress::from_json(&json!({
            "version": 1,
            "lap_bests": {"a:0:x": -1, "b:0:y": null, "c:0:z": "unknown"}
        }));
        assert!(p.lap_bests.0.is_empty());
        p.lap_bests.record("a", 0, "x", f64::NAN);
        p.lap_bests.record("a", 0, "x", 94.);
        p.lap_bests.record("a", 0, "X", 93.5);
        p.lap_bests.record("a", 0, "x", 95.);
        p.lap_bests.record("a", 1, "x", 101.);
        p.lap_bests.record("b", 0, "x", 62.);
        let bests = Progress::from_json(&p.to_json()).lap_bests;
        assert_eq!(bests.get("a", 0, "x"), Some(93.5));
        assert_eq!(bests.get("a", 1, "x"), Some(101.));
        assert_eq!(bests.get("b", 0, "x"), Some(62.));
        assert_eq!(bests.get("a", 0, "y"), None);
    }

    #[test]
    fn progress_survives_a_save() {
        let mut p = Progress {
            total_m: 1234.5,
            total_laps: 41,
            top_speed_mps: 60.25,
            rolls: 7,
            ..Progress::default()
        };
        p.car_m.insert("ford_gt".into(), 99.);
        p.venues = [2, 36].into();
        p.done = [44, 2, 1];
        p.career = super::super::career::Counts { regions: 3, sponsors: 8, trophies: 51, money: 1_500_000 };
        p.record_round(42, 0, true, false, 900);
        p.record_round(42, 1, false, true, 1800);
        assert_eq!(Progress::from_json(&p.to_json()), p);
        let dir = std::env::temp_dir().join(format!("drig-race-ach-{}", std::process::id()));
        assert!(p.save(&dir));
        assert_eq!(Progress::load(&dir), p);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(
            Progress::from_json(&json!({"version": 1, "total_m": 1234.5, "rolls": 7})),
            Progress { total_m: 1234.5, rolls: 7, ..Progress::default() }
        );
        // A damaged file starts over.
        assert_eq!(
            Progress::from_json(&json!({"total_m": -5, "rolls": "x"})),
            Progress::default()
        );
    }

    fn places() -> Places {
        let route = |name: &str, layout, venue| (format!("tracks/{name}/route_0"), (layout, venue));
        Places {
            routes: [route("japan/okutama", RECORD_LAYOUT, 36), route("usa/detroit", 7, 3), route("test", 1, 1)].into(),
            venues: [3, 36].into(),
            cities: [3].into(),
            cars: ["bmw".to_owned(), "gto".to_owned()].into(),
        }
    }

    #[test]
    fn venues_and_cars_count_from_every_race_and_from_older_laps() {
        let places = places();
        let mut p = Progress::default();
        assert!(p.history_unlocks(&places).is_empty() && p.done == [0; 3]);
        // The test track counts for nothing; a lap of before does.
        p.venues.insert(1);
        p.lap_bests.record("tracks/usa/detroit/route_0", 1, "bmw", 80.);
        assert_eq!(p.history_unlocks(&places), [Achievement::CitySlicker]);
        assert_eq!((p.done, p.venues.len()), ([0, 1, 1], 2));
        p.venues.insert(36);
        p.drive("BMW", 5.);
        p.car_m.insert("gto".into(), 0.);
        assert_eq!(p.history_unlocks(&places), [Achievement::GlobeHopper, Achievement::CitySlicker]);
        p.drive("gto", 0.1);
        assert_eq!(p.done, [1, 2, 1]);
        assert!(p.history_unlocks(&places).contains(&Achievement::EveryCar));
        // Without the game's lists nothing is complete.
        assert!(p.history_unlocks(&Places::default()).is_empty());
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn the_games_lists_have_the_numbers_of_the_page() {
        let root = PathBuf::from(std::env::var("GRID_GAME_ROOT").unwrap());
        let places = Places::load(&root);
        assert_eq!([places.cars.len(), places.venues.len(), places.cities.len()], [CARS, VENUES, CITIES].map(|n| n as usize));
        assert!(places.cities.is_subset(&places.venues));
        assert_eq!(places.of("tracks\\Japan/Okutama/Route_0").map(|(layout, _)| layout), Some(RECORD_LAYOUT));
    }

    #[test]
    fn a_lap_below_the_record_and_one_below_ninety_seconds() {
        let lap = |kind: Kind, best_lap: f64| {
            let mut t = Tracker::new(kind);
            t.tick(&Sample { best_lap: Some(best_lap), ..driving(20.) }, "car", &mut Progress::default())
        };
        let record = Kind { circuit: true, world_record: Some(105.5), ..Kind::default() };
        assert_eq!(lap(record, 105.4), [Achievement::HotLap]);
        assert_eq!(lap(record, 105.5), []);
        assert_eq!(lap(Kind { world_record: None, ..record }, 50.), []);
        let okutama = Kind { record_layout: true, ..Kind::default() };
        assert_eq!(lap(okutama, 89.99), [Achievement::RecordBreaker]);
        assert_eq!(lap(okutama, 90.), []);
        // A crossing at once is no lap.
        assert_eq!(lap(Kind { record_layout: true, ..record }, 0.5), []);

        // The finishing lap counts, one of the cool-down does not.
        for (wait, earned) in [(0, vec![Achievement::RecordBreaker]), (1, vec![Achievement::RecordBreaker]), (200, vec![])] {
            let (mut t, mut p) = (Tracker::new(okutama), Progress::default());
            let mut s = Sample { field: Some(racing(3, 2)), ..driving(20.) };
            t.tick(&s, "car", &mut p);
            s.field = Some(field(3, &[Status::Finished, Status::Racing], &[2., 1.5]));
            t.tick(&s, "car", &mut p);
            for _ in 0..wait {
                t.tick(&s, "car", &mut p);
            }
            s.best_lap = Some(80.);
            assert_eq!(t.tick(&s, "car", &mut p), earned, "{wait} ticks later");
        }
    }

    #[test]
    fn a_touge_of_race_day_won_on_extreme() {
        let win = |touge, touge_won| {
            let mut t = Tracker::new(Kind { touge, ..Kind::default() });
            t.tick(&Sample { touge_won, ..driving(20.) }, "car", &mut Progress::default())
        };
        assert_eq!(win(Some(4), true), [Achievement::TougeKing]);
        assert_eq!(win(Some(5), true), [Achievement::TougeKing]);
        for (level, won) in [(Some(3), true), (Some(4), false), (None, true)] {
            assert_eq!(win(level, won), []);
        }
        assert!(touge_won(None, Some(&win_of_two(1))) && !touge_won(None, Some(&win_of_two(2))) && !touge_won(None, None));
    }

    fn win_of_two(position: usize) -> Field {
        field(position, &[Status::Finished, Status::Racing], &[1., 0.9])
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
