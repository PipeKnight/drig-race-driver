//! Headless soak/stress harness shared by `grid-soak` ([docs](../../../docs/SOAK_TESTING.md)).
//!
//! [`Session`] mirrors the windowed prototype's `--drive` tick (grid-app
//! `drive_tick`/`drive_actions`): the player runtime is built and configured
//! exactly as the app does, is swapped into slot 0 of the shared world for each
//! common tick, opponents are driven by the ported AI (grid revving during the
//! countdown) and `R` resets every car, the AI and the countdown. Keep the two
//! in step when the app's tick changes. [`Chaos`] is an AUTHORED adversarial
//! player driven only by a seeded [`Rng`] and the session state, so a seed
//! reproduces a run; [`Step`] records are the per-tick inputs a replay feeds
//! back without the chaos driver.
use grid_math::SimMath;
use crate::{
    ai_driver::{AiData, AiDriver, NORMAL_DIFFICULTY, Other, Parameters, View},
    car::Car,
    route::Route,
    source_vehicle::{
        Controls, DELTA, Runtime,
        assists::{Assists, Input, Shift, Transmission},
        multi::{DeformationParameters, MultiRuntime},
        player_reset::{Event as ResetEvent, PlayerReset, ResetLine},
    },
    time_trial::{Phase, State},
};
use std::{collections::BTreeMap, path::Path};

pub use crate::route::{
    DETROIT_STADIUM, DETROIT_STADIUM_SHORT, DONINGTON, HARUNA, ISTANBUL_PARK, JARAMA, LE_MANS,
    LONG_BEACH, MILAN, NURBURGRING, SAN_FRANCISCO, SHIBUYA, SPA, YOKOHAMA,
};
/// Donington's race start-light sequence; every race holds the grid for its
/// track's shipped sequence time (`start_lights::load`, grid-app StartLights).
pub const RACE_COUNTDOWN: f64 = 4.0;
/// The app's solo time-trial countdown (grid-app time_trial::Trial::new).
pub const TRIAL_COUNTDOWN: f64 = 3.0;
/// The shared world accepts 1..=12 cars (MultiRuntime, app `--opponents 1..11`).
pub const MAX_SHARED_CARS: usize = 12;

/// SplitMix64: small, seedable and identical on every platform.
#[derive(Clone, Debug)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    /// Uniform in [0, 1).
    pub fn unit(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1u64 << 24) as f32
    }
    pub fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.unit()
    }
    /// Uniform in 0..n (n > 0).
    pub fn below(&mut self, n: u64) -> u64 {
        self.next_u64() % n.max(1)
    }
    pub fn chance(&mut self, p: f64) -> bool {
        ((self.next_u64() >> 11) as f64 / (1u64 << 53) as f64) < p
    }
    pub fn sign(&mut self) -> f32 {
        if self.chance(0.5) { 1. } else { -1. }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Profile {
    Quick,
    Long,
}

impl Profile {
    pub fn name(self) -> &'static str {
        match self {
            Profile::Quick => "quick",
            Profile::Long => "long",
        }
    }
    pub fn parse(s: &str) -> Result<Self, String> {
        match s {
            "quick" => Ok(Profile::Quick),
            "long" => Ok(Profile::Long),
            _ => Err(format!("unknown profile `{s}` (quick or long)")),
        }
    }
}

/// Which private inputs exist on this machine (they gate scenario features).
#[derive(Clone, Copy, Debug, Default)]
pub struct Available {
    pub events: bool,
    pub deformation: bool,
    pub characteristics: bool,
}

/// One seeded run. Every field is written to the inputs file so a replay
/// rebuilds the same setup without the generator.
#[derive(Clone, Debug, PartialEq)]
pub struct Scenario {
    pub seed: u64,
    pub profile: Profile,
    pub route: String,
    /// Cars in the world including the player (car 0).
    pub cars: usize,
    /// Player grid position, 1-based (app `--grid-position`).
    pub grid_position: usize,
    pub assists: Assists,
    /// Body contacts (CD01) with breakable props, as the app's `--body-contacts`.
    pub body_contacts: bool,
    /// Breakable route props with body contacts (the app always enables them).
    pub props: bool,
    pub body_events: bool,
    pub deformation: bool,
    pub characteristics: bool,
    /// Event laps; `Some` runs the app's countdown hold first.
    pub laps: Option<u32>,
    /// Simulation ticks to run (resets do not count).
    pub ticks: u64,
    /// Expected chaos resets per 10 000 ticks.
    pub reset_rate: f64,
    /// Expected Reset Vehicle requests (pause menu) per 10 000 ticks.
    pub place_rate: f64,
    /// Force one chaos mode for the whole run (`None`: weighted mix).
    pub chaos: Option<Mode>,
    /// The player's car model (app `--car`).
    pub car: Car,
    /// Opponent models cycled over the opponents (app `--opponent-cars`);
    /// empty: the player's model.
    pub opponent_cars: Vec<Car>,
    /// A `drift_freestyle` event (app `--drift-format freestyle`): the route
    /// ignores race progress and keeps its close-drift flags (see
    /// `Route::ignoring_progress`, `Route::with_drift_flags`).
    pub freestyle: bool,
}

/// Car counts the quick profile cycles through: the owner's 12-car race
/// first, then solo and mid-size fields.
const QUICK_CARS: [usize; 8] = [12, 1, 12, 6, 2, 12, 9, 4];
/// Quick seeds 1..=12 keep their F326 routes; 13..=16 run Istanbul Park and
/// 17..=20 Long Beach (in the default set since its barrier stand-ins were
/// fixed, docs/LONG_BEACH.md section 5) and 21..=24 Jarama (in the default set
/// since its two piece losses count as expected losses,
/// docs/ROBUSTNESS_RESEARCH.md). Seeds 25..=28 run Yokohama, outside the
/// default set for now (docs/YOKOHAMA.md); `--seeds 25..28`. Seeds 29..=32
/// run Haruna's point-to-point road with one or two cars, also outside it
/// (docs/TOUGE.md); `--seeds 29..32`. Seeds 33..=36 run 12, 12, 6 and 12
/// stock cars on the Detroit stadium routes 8 and 9 (heavy contact, docs/
/// DEMOLITION_DERBY.md), also outside the default set; `--seeds 33..36`.
/// Seeds 37..=40 run Spa (docs/SPA.md), 41..=44 Milan, 45..=48 Shibuya and
/// 49..=52 San Francisco (docs/STREET_CIRCUITS.md), also outside it;
/// `--seeds 37..52`.
/// Seeds 53..=56 run Circuit de la Sarthe (docs/LE_MANS.md), outside it too;
/// `--seeds 53..56`.
pub const QUICK_SEEDS: (u64, u64) = (1, 24);
/// Quick seeds (12 cars each) that together race every car of the game.
pub const MODEL_SEEDS: [u64; 4] = [3, 11, 19, 22];

impl Scenario {
    /// Pure function of (seed, profile, availability, max cars).
    pub fn generate(seed: u64, profile: Profile, available: Available, max_cars: usize) -> Self {
        let mut rng = Rng::new(seed ^ 0x5eed_50a4_0000_0000);
        let max_cars = max_cars.max(1);
        let cars = match profile {
            // Derby seeds 33..=36: 12, 12, 6 and 12 stock cars.
            Profile::Quick if (33..=36).contains(&seed) => {
                [12, 12, 6, 12][((seed - 33) % 4) as usize].min(max_cars)
            }
            // Haruna's touge grids hold two cars.
            Profile::Quick if (29..=32).contains(&seed) => {
                [2, 1][(seed % 2) as usize].min(max_cars)
            }
            Profile::Quick => QUICK_CARS[(seed.wrapping_sub(1) % QUICK_CARS.len() as u64) as usize]
                .min(max_cars),
            // Full fields are weighted up: they are the owner's race.
            Profile::Long if rng.chance(0.35) => max_cars.min(MAX_SHARED_CARS),
            Profile::Long => 1 + rng.below(max_cars as u64) as usize,
        };
        let route = match profile {
            // Quick seeds 53..=56 (2, 12, 9 and 4 cars) on Circuit de la Sarthe.
            Profile::Quick if seed > 52 => LE_MANS,
            // Quick seeds 49..=52 on San Francisco.
            Profile::Quick if seed > 48 => SAN_FRANCISCO,
            // Quick seeds 45..=48 on Shibuya.
            Profile::Quick if seed > 44 => SHIBUYA,
            // Quick seeds 41..=44 on Milan.
            Profile::Quick if seed > 40 => MILAN,
            // Quick seeds 37..=40 on Spa.
            Profile::Quick if seed > 36 => SPA,
            // Quick seeds 33..=36 on the Detroit stadium, long and short in turn.
            Profile::Quick if seed > 32 && seed % 2 == 1 => DETROIT_STADIUM,
            Profile::Quick if seed > 32 => DETROIT_STADIUM_SHORT,
            // Quick seeds 29..=32 (1, 2, 1 and 2 cars) on Haruna's downhill run.
            Profile::Quick if seed > 28 => HARUNA,
            // Quick seeds 25..=28 (12, 1, 12 and 6 cars) on Yokohama.
            Profile::Quick if seed > 24 => YOKOHAMA,
            // Quick seeds 21..=24 (2, 12, 9 and 4 cars) on Jarama.
            Profile::Quick if seed > 20 => JARAMA,
            // Quick seeds 17..=20 (12, 1, 12 and 6 cars) on Long Beach.
            Profile::Quick if seed > 16 => LONG_BEACH,
            // Quick seeds 13..=16 (2, 12, 9 and 4 cars) on Istanbul Park.
            Profile::Quick if seed > 12 => ISTANBUL_PARK,
            // Odd quick seeds on Donington; the 12-car seeds 1 and 3 cover both.
            Profile::Quick if seed % 4 == 3 || seed % 4 == 2 => NURBURGRING,
            Profile::Quick => DONINGTON,
            Profile::Long if rng.chance(0.5) => NURBURGRING,
            Profile::Long => DONINGTON,
        };
        // A third of the long runs move to Istanbul Park, drawn from their own
        // stream so every other field of a seed stays as before.
        let route = if profile == Profile::Long
            && Rng::new(seed ^ 0x157a_0000_0000_0000).chance(1. / 3.)
        {
            ISTANBUL_PARK
        } else {
            route
        };
        // A quarter of the long runs then move to Long Beach (own stream too).
        let route = if profile == Profile::Long
            && Rng::new(seed ^ 0x10b3_0000_0000_0000).chance(0.25)
        {
            LONG_BEACH
        } else {
            route
        };
        // A fifth of the long runs then move to Jarama (own stream too).
        let route = if profile == Profile::Long
            && Rng::new(seed ^ 0x7a2a_0000_0000_0000).chance(0.2)
        {
            JARAMA
        } else {
            route
        };
        // A sixth of the long runs then move to Yokohama (own stream too).
        let route = if profile == Profile::Long
            && Rng::new(seed ^ 0x70c0_0000_0000_0000).chance(1. / 6.)
        {
            YOKOHAMA
        } else {
            route
        };
        // A seventh of the long runs then move to Spa (own stream too).
        let route = if profile == Profile::Long
            && Rng::new(seed ^ 0x5ba0_0000_0000_0000).chance(1. / 7.)
        {
            SPA
        } else {
            route
        };
        // An eighth, a ninth and a tenth of the long runs then move to Milan,
        // Shibuya and San Francisco (own streams too).
        let route = if profile == Profile::Long
            && Rng::new(seed ^ 0x3a10_0000_0000_0000).chance(1. / 8.)
        {
            MILAN
        } else {
            route
        };
        let route = if profile == Profile::Long
            && Rng::new(seed ^ 0x5b1b_0000_0000_0000).chance(1. / 9.)
        {
            SHIBUYA
        } else {
            route
        };
        let route = if profile == Profile::Long
            && Rng::new(seed ^ 0x5f40_0000_0000_0000).chance(0.1)
        {
            SAN_FRANCISCO
        } else {
            route
        };
        // An eleventh of the long runs then move to Circuit de la Sarthe (own
        // stream too).
        let route = if profile == Profile::Long
            && Rng::new(seed ^ 0x1e3a_0000_0000_0000).chance(1. / 11.)
        {
            LE_MANS
        } else {
            route
        }
        .to_string();
        let mut assists = Assists {
            traction_control: rng.chance(0.5).into(),
            stability_control: rng.chance(0.5),
            braking_assist: rng.chance(0.5).into(),
            transmission: if rng.chance(0.3) {
                Transmission::Manual
            } else {
                Transmission::Automatic
            },
            input: if rng.chance(0.2) {
                Input::Wheel
            } else {
                Input::Keyboard
            },
            ..Assists::default()
        };
        if assists.input == Input::Wheel {
            // Option `wheelLinearity` L in 0..1 gives (L - 0.5) * 2.
            assists.wheel_response = ((rng.below(11) as f32 / 10.) - 0.5) * 2.;
        }
        let grid_position = 1 + rng.below(cars as u64) as usize;
        let laps = if cars > 1 || rng.chance(0.5) {
            Some(3)
        } else {
            None
        };
        let ticks = match profile {
            Profile::Quick => 5000,
            Profile::Long => 6000 + rng.below(24_001),
        };
        Self {
            seed,
            profile,
            route,
            cars,
            grid_position,
            assists,
            body_contacts: true,
            props: true,
            body_events: available.events,
            deformation: available.deformation,
            characteristics: available.characteristics && cars > 1,
            laps,
            ticks,
            reset_rate: match profile {
                Profile::Quick => 2.,
                Profile::Long => 1.5,
            },
            place_rate: 4.,
            chaos: None,
            car: Car::default(),
            opponent_cars: Vec::new(),
            freestyle: false,
        }
        .with_all_models(seed, profile)
        .with_derby_models(seed, profile)
    }

    /// Derby quick seeds (33..=36) run the stock car (`stk`) for every car:
    /// heavy contact in the stadium's crossing (docs/DEMOLITION_DERBY.md).
    fn with_derby_models(mut self, seed: u64, profile: Profile) -> Self {
        if profile == Profile::Quick && (33..=36).contains(&seed) {
            // An empty opponent list gives every car the player's model.
            self.car = Car::new("stk").unwrap();
            self.opponent_cars.clear();
        }
        self
    }

    /// The seeds of [`MODEL_SEEDS`] race twelve different cars each, together
    /// every car of the game: an error of one car's data shows in no other
    /// (F1778, `gtr`). The other quick seeds stay all-Lacetti (derby seeds
    /// all-`stk`). Long runs draw from all cars, from their own stream, so
    /// every other field of a seed stays as before: half the races have a
    /// mixed field of up to eleven models, a quarter of the other runs put the
    /// player in another car.
    fn with_all_models(mut self, seed: u64, profile: Profile) -> Self {
        let car = |i: usize| Car::new(crate::car::ALL[i % crate::car::ALL.len()]).unwrap();
        if profile == Profile::Quick {
            if let Some(k) = MODEL_SEEDS.iter().position(|&s| s == seed) {
                self.car = car(12 * k);
                self.opponent_cars = (1..12).map(|i| car(12 * k + i)).collect();
            }
            return self;
        }
        let mut rng = Rng::new(seed ^ 0xca75_0000_0000_0000);
        let mixed = self.cars > 1 && rng.chance(0.5);
        if mixed || rng.chance(0.25) {
            let mut any = || car(rng.below(crate::car::ALL.len() as u64) as usize);
            self.car = any();
            if mixed {
                self.opponent_cars = (1..12).map(|_| any()).collect();
            }
        }
        self
    }

    /// Model of every car, the player's first (app `--opponent-cars` order).
    pub fn field_models(&self) -> Vec<Car> {
        std::iter::once(self.car.clone())
            .chain((0..self.cars.saturating_sub(1)).map(|i| {
                if self.opponent_cars.is_empty() {
                    self.car.clone()
                } else {
                    self.opponent_cars[i % self.opponent_cars.len()].clone()
                }
            }))
            .collect()
    }

    /// Countdown seconds the app runs before GO (0 without an event); a race
    /// holds the grid for the track's start-light sequence `race`.
    pub fn countdown(&self, race: f64) -> f64 {
        match self.laps {
            Some(_) if self.cars > 1 => race,
            Some(_) => TRIAL_COUNTDOWN,
            None => 0.,
        }
    }

    pub fn header(&self) -> String {
        let flag = |b: bool| u8::from(b);
        format!(
            "seed={} profile={} route={} cars={} grid_position={} assists={} body_contacts={} props={} body_events={} deformation={} characteristics={} laps={} ticks={} reset_rate={} chaos={}",
            self.seed,
            self.profile.name(),
            self.route,
            self.cars,
            self.grid_position,
            self.assists,
            flag(self.body_contacts),
            flag(self.props),
            flag(self.body_events),
            flag(self.deformation),
            flag(self.characteristics),
            self.laps.map_or_else(|| "none".into(), |l| l.to_string()),
            self.ticks,
            self.reset_rate,
            self.chaos.map_or("mixed", Mode::name)
        ) + &(if self.place_rate > 0. { format!(" place_rate={}", self.place_rate) } else { String::new() })
            + &self.models_field()
            // Absent for every other event, so existing headers keep their form.
            + if self.freestyle { " freestyle=1" } else { "" }
    }

    /// ` car=.. opponent_cars=..` for a non-Lacetti field (as the app's
    /// `drive_replay`), empty otherwise so default headers keep their form.
    fn models_field(&self) -> String {
        if self.car.is_default() && self.opponent_cars.iter().all(Car::is_default) {
            return String::new();
        }
        let list = if self.opponent_cars.is_empty() {
            self.car.to_string()
        } else {
            self.opponent_cars
                .iter()
                .map(Car::stem)
                .collect::<Vec<_>>()
                .join(",")
        };
        format!(" car={} opponent_cars={list}", self.car)
    }

    pub fn parse(text: &str) -> Result<Self, String> {
        let fields: BTreeMap<&str, &str> = text
            .split_whitespace()
            .filter_map(|item| item.split_once('='))
            .collect();
        let get = |k: &str| fields.get(k).copied().ok_or(format!("scenario lacks {k}"));
        let num = |k: &str| -> Result<u64, String> {
            get(k)?.parse().map_err(|e| format!("scenario {k}: {e}"))
        };
        let flag = |k: &str| -> Result<bool, String> { Ok(get(k)? == "1") };
        // Inputs files written before mixed fields are all-Lacetti.
        let car = match fields.get("car") {
            Some(stem) => Car::new(stem).map_err(|e| format!("scenario car: {e}"))?,
            None => Car::default(),
        };
        Ok(Self {
            seed: num("seed")?,
            profile: Profile::parse(get("profile")?)?,
            route: get("route")?.to_string(),
            cars: num("cars")? as usize,
            grid_position: num("grid_position")? as usize,
            assists: Assists::parse(get("assists")?)?,
            body_contacts: flag("body_contacts")?,
            // Inputs files written before the switch always had props.
            props: fields.get("props").is_none_or(|v| *v == "1"),
            body_events: flag("body_events")?,
            deformation: flag("deformation")?,
            characteristics: flag("characteristics")?,
            laps: match get("laps")? {
                "none" => None,
                l => Some(l.parse().map_err(|e| format!("scenario laps: {e}"))?),
            },
            ticks: num("ticks")?,
            reset_rate: get("reset_rate")?
                .parse()
                .map_err(|e| format!("scenario reset_rate: {e}"))?,
            // Inputs files written before the requests had none.
            place_rate: fields
                .get("place_rate")
                .map_or(Ok(0.), |v| v.parse())
                .map_err(|e| format!("scenario place_rate: {e}"))?,
            chaos: match fields.get("chaos").copied() {
                None | Some("mixed") => None,
                Some(name) => Some(Mode::parse(name)?),
            },
            car: car.clone(),
            // `opponent_cars=<car>` is the header form of "the player's model".
            opponent_cars: match fields.get("opponent_cars") {
                Some(list) => {
                    let list =
                        Car::list(list).map_err(|e| format!("scenario opponent_cars: {e}"))?;
                    if list == [car] { Vec::new() } else { list }
                }
                None => Vec::new(),
            },
            freestyle: fields.get("freestyle").is_some_and(|v| *v == "1"),
        })
    }
}

/// Private machine-local inputs (never committed).
#[derive(Clone, Default)]
pub struct Private {
    pub table: Option<Vec<u8>>,
    pub events: Option<grid_world::body_impact::Parameters>,
    pub deformation: Option<DeformationParameters>,
    pub characteristics: Vec<BTreeMap<String, f32>>,
    /// Opponent k's difficulty in a replayed app race (empty: Normal for all).
    pub difficulties: Vec<f32>,
    /// The replayed race's special drivers and team mate.
    pub specials: crate::ai_teams::Specials,
}

impl Private {
    pub fn available(&self) -> Available {
        Available {
            events: self.events.is_some(),
            deformation: self.deformation.is_some(),
            characteristics: !self.characteristics.is_empty(),
        }
    }
}

/// One recorded input step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    /// A simulation tick with the player's controls and an optional gear request.
    Tick(Controls, Option<Shift>),
    /// `R`: reset every car, the AI and the countdown before the next tick.
    Reset,
    /// The pause menu's Reset Vehicle before the next tick.
    Place,
}

pub fn shift_name(shift: Option<Shift>) -> String {
    match shift {
        None => "-".into(),
        Some(Shift::Up) => "up".into(),
        Some(Shift::Down) => "down".into(),
        Some(Shift::Gear(g)) => format!("g{g}"),
    }
}

pub fn parse_shift(s: &str) -> Result<Option<Shift>, String> {
    Ok(match s {
        "-" | "none" => None,
        "up" => Some(Shift::Up),
        "down" => Some(Shift::Down),
        g => Some(Shift::Gear(
            g.strip_prefix('g')
                .and_then(|g| g.parse().ok())
                .ok_or(format!("bad shift `{s}`"))?,
        )),
    })
}

impl Step {
    /// One TSV line; floats use Rust's round-trip formatting.
    pub fn line(&self, note: &str) -> String {
        match self {
            Step::Tick(c, shift) => format!(
                "T\t{}\t{}\t{}\t{}\t{}\t{note}",
                c.throttle,
                c.brake,
                c.steering,
                u8::from(c.handbrake),
                shift_name(*shift)
            ),
            Step::Reset => format!("R\t{note}"),
            Step::Place => format!("P\t{note}"),
        }
    }

    pub fn parse(line: &str) -> Result<Self, String> {
        let f: Vec<&str> = line.split('\t').collect();
        match f.first() {
            Some(&"R") => Ok(Step::Reset),
            Some(&"P") => Ok(Step::Place),
            Some(&"T") if f.len() >= 6 => {
                let num = |i: usize| -> Result<f32, String> {
                    f[i].parse().map_err(|e| format!("input `{line}`: {e}"))
                };
                Ok(Step::Tick(
                    Controls {
                        throttle: num(1)?,
                        brake: num(2)?,
                        steering: num(3)?,
                        handbrake: f[4] == "1",
                    },
                    parse_shift(f[5])?,
                ))
            }
            _ => Err(format!("bad input line `{line}`")),
        }
    }
}

/// The app's opponents: the shared world and its AI drivers.
pub struct Race {
    pub multi: MultiRuntime,
    pub drivers: Vec<AiDriver>,
    /// AI data of each opponent's model (driver `i` drives car `i + 1`).
    pub car_ai: Vec<AiData>,
    /// The app's race manager with its default `--ai` settings.
    pub pacing: crate::ai_pacing::Field,
}

impl Race {
    /// Grid/current positions; car 0 is the player runtime held outside `multi`.
    fn positions(&self, player: &Runtime) -> Vec<[f32; 3]> {
        std::iter::once(player)
            .chain(self.multi.cars.iter().skip(1))
            .map(|c| {
                let p = c.pose();
                [p[12], p[13], p[14]]
            })
            .collect()
    }
}

/// Failure classes the harness reports.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// The tick returned an error: the app shows "driving paused".
    WorldError,
    Panic,
    NonFinite,
    OutOfBounds,
    Speed,
    /// Set-up refused the scenario.
    Setup,
    /// The scenario process aborted or hung (orchestrator only).
    Crash,
    Hang,
    /// A car's own tick stage failed and the shared world retired it
    /// (the race goes on without it, MultiRuntime S3).
    Retired,
    /// A shared step failed and ran again without the bodies it came from.
    Contained,
    /// A contact query had no answer; that pair had no contact in the step.
    PairDropped,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::WorldError => "world-error",
            Kind::Panic => "panic",
            Kind::NonFinite => "non-finite",
            Kind::OutOfBounds => "out-of-bounds",
            Kind::Speed => "implausible-speed",
            Kind::Setup => "setup",
            Kind::Crash => "crash",
            Kind::Hang => "hang",
            Kind::Retired => "car-retired",
            Kind::Contained => "step-contained",
            Kind::PairDropped => "pair-dropped",
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        [
            Kind::WorldError,
            Kind::Panic,
            Kind::NonFinite,
            Kind::OutOfBounds,
            Kind::Speed,
            Kind::Setup,
            Kind::Crash,
            Kind::Hang,
            Kind::Retired,
            Kind::Contained,
            Kind::PairDropped,
        ]
        .into_iter()
        .find(|k| k.name() == s)
    }
}

/// Grouping key: the failure text without a trailing ` (detail)` and with
/// every number replaced by `#`.
pub fn group_key(kind: Kind, text: &str) -> String {
    let text = match text.rfind(" (") {
        Some(i) if text.ends_with(')') => &text[..i],
        _ => text,
    };
    let mut out = String::with_capacity(text.len() + 16);
    out.push_str(kind.name());
    out.push_str(": ");
    let mut digits = false;
    for ch in text.chars() {
        if ch.is_ascii_digit() {
            if !digits {
                out.push('#');
            }
            digits = true;
        } else {
            // Keep "1.5" as one number.
            if !(digits && ch == '.') {
                digits = false;
            }
            if ch != '.' || !digits {
                out.push(ch);
            }
        }
    }
    out
}

/// Speeds no Lacetti or prop piece reaches without a solver explosion (AUTHORED).
pub const MAX_CAR_SPEED: f32 = 120.;
pub const MAX_PIECE_SPEED: f32 = 300.;
/// Downward speed that only a body falling through the ground reaches (AUTHORED).
pub const MAX_FALL_SPEED: f32 = 25.;
/// Margin around the road chunks before a body counts as outside the world.
pub const BOUNDS_MARGIN: [f32; 3] = [150., 60., 150.];

/// Physical body words: pose 0x1D0 (16), angular velocity 0x210, velocity 0x220.
fn body_floats(body: &grid_world::contact_groups::Body, offset: usize, n: usize) -> Vec<f32> {
    (0..n)
        .map(|k| f32::from_bits(body[offset / 4 + k]))
        .collect()
}

/// The app's player runtime plus, with opponents, the shared world; see the module docs.
pub struct Session {
    pub scenario: Scenario,
    pub runtime: Runtime,
    pub geometry: Option<crate::body_geometry::BodyGeometry>,
    pub race: Option<Race>,
    /// The player model's AI data; `None` on a player-only route without AI
    /// waypoints (a race always has it).
    pub ai: Option<AiData>,
    pub countdown: Option<State>,
    /// The track's start-light sequence seconds (race countdown).
    pub start_sequence: f64,
    /// Route centreline (distance, position) for the chaos driver.
    pub centreline: Vec<(f32, [f32; 3])>,
    /// Allowed region (min xyz, max xyz).
    pub bounds: [f32; 6],
    /// Ticks run in the current segment / in the whole session.
    pub total_ticks: u64,
    pub resets: u64,
    /// The player's reset job (grid-app `drive_tick`, row 43).
    pub auto_reset: PlayerReset,
    /// The route's track tracker line the job places the car on.
    pub reset_line: Option<ResetLine>,
    /// Reset jobs started (or derby disqualifications) in the whole session.
    pub auto_resets: u64,
    /// Expected losses: world bodies that fell below the world after the
    /// original's own static geometry pressed them down at their spawn pose
    /// (`PropWorld::pressed_down_at_spawn`, docs/ROBUSTNESS_RESEARCH.md).
    /// They are reported, not failed. Body indices are reused after a reset,
    /// so each entry carries its segment (`resets` at the time).
    pub expected_losses: std::cell::RefCell<Vec<ExpectedLoss>>,
    /// Per (segment, moving prop body): the last tick with a downward route
    /// entity box contact, the first tick with a deep road contact
    /// (`PropWorld::pressing_now`), and whether that first deep contact came
    /// in the same or the step after a box contact (the in-run counter (ii)).
    piece_history: std::cell::RefCell<BTreeMap<(u64, usize), PieceHistory>>,
}

/// One moving prop body's pressing history (`Session::piece_history`).
#[derive(Clone, Copy, Debug, Default)]
struct PieceHistory {
    /// Last tick with a downward route entity box contact.
    entity: Option<u64>,
    /// A deep or downward road contact came with or one step after a box
    /// contact (any of them, not only the first: a fast piece can press a
    /// kerb 0.1 m deep before a box drives it in, F680 seed 18).
    boxed: bool,
    /// Parked (byte +0x413) at the last check.
    parked: bool,
    /// The tick of the last park, when a deep road contact pressed the
    /// body at its frozen pose.
    parked_deep: Option<u64>,
    /// The tick it woke from that deep park.
    woke: Option<u64>,
    /// A road contact since that wake.
    road_since_wake: bool,
    /// The body's xz at its last tick with a supporting contact (see
    /// [`supported`]): where a free fall began.
    contact_xz: Option<[f32; 2]>,
    /// The body's xz at its last tick with any contact (see [`touching`])
    /// before its first tick without one since `contact_xz`: where its
    /// flight began.
    launch_xz: Option<[f32; 2]>,
    /// A tick without any contact since `contact_xz`.
    flown: bool,
    /// The body's xz at its first tick with a contact after that flight.
    touched_xz: Option<[f32; 2]>,
    /// Its centre was below the road chunk surface over it at a tick since
    /// its last support (or since it appeared): it went through the road.
    below_road: bool,
    /// Its xz at the first tick since its last support (or since it
    /// appeared) with no road chunk under it, while it had not been below
    /// the road: where it left the collision ground over its edge.
    left_ground_xz: Option<[f32; 2]>,
}

impl PieceHistory {
    /// Records one tick of the body's support and flight: whether a contact
    /// holds it from below ([`supported`]), whether it has any contact
    /// ([`touching`]), and its xz. A support restarts the record there.
    fn observe(&mut self, supported: bool, touching: bool, xz: [f32; 2]) {
        if supported {
            self.contact_xz = Some(xz);
            self.launch_xz = Some(xz);
            self.flown = false;
            self.touched_xz = None;
            return;
        }
        if self.contact_xz.is_none() {
            return;
        }
        match (touching, self.flown) {
            (true, false) => self.launch_xz = Some(xz),
            (true, true) if self.touched_xz.is_none() => self.touched_xz = Some(xz),
            (false, _) => self.flown = true,
            _ => {}
        }
    }

    /// Records one tick of the body's height against the road: `y` is its
    /// centre's height and `road` the top road chunk surface over its xz
    /// ([`road_top`]), `None` where it has left the collision ground. A
    /// support starts the record again from the current tick. Unlike the
    /// flight record this starts when the body appears, so a break piece
    /// that spawns in the air and leaves over the edge without landing
    /// counts (quick seed 15, row 445), but a body that went below the road
    /// first never does, wherever it drifts afterwards.
    fn observe_ground(&mut self, supported: bool, xz: [f32; 2], y: f32, road: Option<f32>) {
        if supported {
            self.below_road = false;
            self.left_ground_xz = None;
        }
        match road {
            Some(top) if y < top => self.below_road = true,
            None if !self.below_road && self.left_ground_xz.is_none() => self.left_ground_xz = Some(xz),
            _ => {}
        }
    }
}

/// The height of the top road chunk surface over `xz`, the first hit of a
/// vertical segment from [`NO_GROUND_SPAN`] down to its negative; `None`
/// where there is no road chunk (expected loss (i)).
fn road_top(track: &crate::track::Track, xz: [f32; 2]) -> Option<f32> {
    let mut cache = grid_world::rectangle_cull::Cache::default();
    let q = track
        .query(
            [xz[0], NO_GROUND_SPAN, xz[1], 0.],
            [xz[0], -NO_GROUND_SPAN, xz[1], 0.],
            &mut cache,
        )
        .ok()?;
    q.hit
        .map(|hit| NO_GROUND_SPAN - 2. * NO_GROUND_SPAN * hit.contact.fraction)
}

/// Contacts farther than this from a body's centre are pool records kept
/// from earlier steps, not touching it now (AUTHORED, grid-soak only).
const SUPPORT_REACH: f32 = 2.;

/// Whether a body at `centre` is held from below: one of its contacts, as
/// (body is the first side, normal pushing the first side, point), lies
/// within [`SUPPORT_REACH`] and pushes the body up (normal y above 0.5 on
/// its side). A wall beside a falling body does not count.
fn supported(
    contacts: impl IntoIterator<Item = (bool, [f32; 3], [f32; 3])>,
    centre: [f32; 3],
) -> bool {
    contacts.into_iter().any(|(first, n, p)| {
        let d = [p[0] - centre[0], p[1] - centre[1], p[2] - centre[2]];
        let up = if first { n[1] } else { -n[1] };
        d[0] * d[0] + d[1] * d[1] + d[2] * d[2] < SUPPORT_REACH * SUPPORT_REACH && up > 0.5
    })
}

/// Whether a body at `centre` has any contact within [`SUPPORT_REACH`]: a
/// wall, a car or the ground, whatever its normal.
fn touching(contacts: &[(bool, [f32; 3], [f32; 3])], centre: [f32; 3]) -> bool {
    contacts.iter().any(|(_, _, p)| {
        let d = [p[0] - centre[0], p[1] - centre[1], p[2] - centre[2]];
        d[0] * d[0] + d[1] * d[1] + d[2] * d[2] < SUPPORT_REACH * SUPPORT_REACH
    })
}

/// A point every [`PATH_STEP`] along the xz segment from `from` to `to`
/// (both ends included) over which no packed road triangle lies
/// ([`crate::track::Track::triangles_under`]).
fn hole_on_path(track: &crate::track::Track, from: [f32; 2], to: [f32; 2]) -> Option<[f32; 2]> {
    let length = (to[0] - from[0]).sim_hypot(to[1] - from[1]);
    let steps = (length / PATH_STEP).ceil() as usize;
    (0..=steps)
        .map(|k| {
            let t = if steps == 0 { 0. } else { k as f32 / steps as f32 };
            [from[0] + (to[0] - from[0]) * t, from[1] + (to[1] - from[1]) * t]
        })
        .find(|&xz| track.triangles_under(xz) == 0)
}

/// Sample spacing of [`hole_on_path`] (AUTHORED, grid-soak only).
const PATH_STEP: f32 = 1.;

/// The contacts of `body` (index) in a world contact list, as
/// [`supported`] takes them (normal +0x60, point +0x50).
fn contacts_of(
    contacts: &[grid_world::contact_groups::Contact],
    body: usize,
) -> Vec<(bool, [f32; 3], [f32; 3])> {
    let g = |c: &grid_world::contact_groups::Contact, o: usize| f32::from_bits(c[o / 4]);
    contacts
        .iter()
        .filter(|c| **c != grid_world::contact_groups::EMPTY_CONTACT)
        .filter(|c| c[1] as usize == body + 1 || c[2] as usize == body + 1)
        .map(|c| {
            (
                c[1] as usize == body + 1,
                [g(c, 0x60), g(c, 0x64), g(c, 0x68)],
                [g(c, 0x50), g(c, 0x54), g(c, 0x58)],
            )
        })
        .collect()
}

/// Whether a vertical segment of [`NO_GROUND_SPAN`] up and down at `xz`
/// finds no road chunk (expected loss (i)).
fn no_road_at(track: &crate::track::Track, xz: [f32; 2]) -> bool {
    let mut cache = grid_world::rectangle_cull::Cache::default();
    matches!(
        track.query(
            [xz[0], NO_GROUND_SPAN, xz[1], 0.],
            [xz[0], -NO_GROUND_SPAN, xz[1], 0.],
            &mut cache,
        ),
        Ok(q) if q.hit.is_none()
    )
}

/// Vertical half span of the no-ground query (expected loss (i)).
const NO_GROUND_SPAN: f32 = 5000.;
/// Prop bodies slower than this are not checked for in-run pressing.
const PRESSING_SPEED: f32 = 0.5;

/// A body counted as an expected loss: segment, session tick, body and position.
#[derive(Clone, Debug)]
pub struct ExpectedLoss {
    pub segment: u64,
    pub tick: u64,
    pub body: usize,
    pub position: [f32; 3],
    pub pressed: crate::dynamic_props::Pressed,
}

/// Snapshot used by the chaos driver and the failure checks.
pub struct Snapshot<'a> {
    pub bodies: &'a [grid_world::contact_groups::Body],
    pub cars: usize,
}

/// Diagnostics for the owner's derby report of 23 October 2026, enabled by
/// environment: `GRID_SINK_CHECK=D` prints every tick the pieces whose hull
/// bottom is more than D m below the road (`PropWorld::road_depths`),
/// `GRID_HANG_CHECK=N` every N ticks the bodies asleep or parked without
/// support (`MultiRuntime::unsupported`).
fn sink_and_hang_check(multi: &MultiRuntime) {
    let player = &multi.cars[0];
    let tick = player.ticks;
    if let Some(limit) = std::env::var("GRID_SINK_CHECK").ok().and_then(|v| v.parse::<f32>().ok())
        && let Some(props) = multi.dynamic_props()
    {
        let sunk: Vec<_> = (props.road_depths(player.track(), multi.bodies()).into_iter())
            .filter(|d| d.depth > limit)
            .collect();
        if !sunk.is_empty() {
            let line: Vec<String> = sunk
                .iter()
                .map(|d| {
                    format!(
                        "{}:{:.3}{}@{:.2},{:.2},{:.2}",
                        d.body,
                        d.depth,
                        if d.asleep { "z" } else { "" },
                        d.centre[0],
                        d.centre[1],
                        d.centre[2]
                    )
                })
                .collect();
            println!("sink tick={tick} n={} {}", sunk.len(), line.join(" "));
        }
    }
    if let Some(every) = std::env::var("GRID_HANG_CHECK").ok().and_then(|v| v.parse::<u64>().ok())
        && every > 0
        && tick.is_multiple_of(every)
        && multi.dynamic_props().is_some()
    {
        match multi.unsupported(120) {
            Ok(found) => {
                for u in found.iter().filter(|u| !u.held) {
                    println!("hang tick={tick} {u:?}");
                }
            }
            Err(e) => println!("hang tick={tick} error={e}"),
        }
    }
}

/// The route's progress line; a route that ignores progress (the Yokohama
/// Freestyle arenas, whose files hold placeholder gates that cannot time a
/// lap) uses the file as it is, as `player_reset::ResetLine` does.
fn route_progress(
    root: &Path,
    route: &Route,
) -> Result<grid_formats::progress::Progress, Box<dyn std::error::Error>> {
    if route.ignores_progress() {
        return crate::lap_progress::read_route(root, route);
    }
    Ok(crate::lap_progress::load_route(root, route)?.progress)
}

impl Session {
    /// Build the app's driving state for `scenario` (grid-app `run`, `--drive`).
    pub fn new(
        root: &Path,
        scenario: &Scenario,
        private: &Private,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        if !(1..=99).contains(&scenario.cars) || scenario.grid_position == 0 {
            return Err("scenario needs at least one car and a 1-based grid position".into());
        }
        if scenario.grid_position > scenario.cars {
            return Err("grid position beyond the field".into());
        }
        let mut route = Route::new(&scenario.route)?;
        if scenario.freestyle {
            // As the app's `--drift-format freestyle` (grid-app main.rs).
            route = route.ignoring_progress().with_drift_flags();
        }
        let start_sequence = f64::from(crate::start_lights::load(root, &route)?.seconds);
        let opponents = scenario.cars - 1;
        if opponents > 0 && !scenario.body_contacts {
            return Err("opponents require body contacts (app --opponents)".into());
        }
        let player_slot = scenario.grid_position - 1;
        let models = scenario.field_models();
        let mut runtime = Runtime::load(
            root,
            &route,
            &models[0],
            &format!("slot_{player_slot:02}"),
            200679,
        )?;
        runtime.set_assists(scenario.assists)?;
        runtime.enable_lap_timing(root)?;
        if scenario.body_events {
            runtime.body_events = Some(private.events.ok_or("missing private BP01")?);
        }
        let deformation = if scenario.deformation {
            Some(
                private
                    .deformation
                    .clone()
                    .ok_or("missing private DF01")?,
            )
        } else {
            None
        };
        let geometry = if scenario.body_contacts {
            let table = private.table.as_ref().ok_or("missing private CD01")?;
            let mut geometry = runtime.prepare_body_geometry(root, table)?;
            if let Some((limit, bulk)) = &deformation {
                runtime.enable_deformation(root, &mut geometry)?;
                runtime.register_deformation_callbacks(*limit, bulk.clone(), 1)?;
            }
            if scenario.props {
                runtime.enable_dynamic_props(root)?;
            }
            Some(geometry)
        } else {
            None
        };
        // Every model's own AI classes and statistics (database vehicle row).
        // A player-only route may have no AI waypoints (Freestyle areas such as
        // Yokohama route_3, L31): the chaos driver then runs without an autopilot.
        let mut by_model = BTreeMap::new();
        for model in &models {
            if !by_model.contains_key(model) {
                match AiData::load_route(root, &route, model, None) {
                    Ok(data) => {
                        by_model.insert(model.clone(), data);
                    }
                    Err(_) if opponents == 0 => {}
                    Err(e) => return Err(e),
                }
            }
        }
        let ai = by_model.get(&models[0]).cloned();
        let race = if let (true, Some(ai)) = (opponents > 0, &ai) {
            let table = private.table.as_ref().ok_or("missing private CD01")?;
            let slots: Vec<String> = std::iter::once(player_slot)
                .chain((0..=opponents).filter(|&i| i != player_slot))
                .map(|i| format!("slot_{i:02}"))
                .collect();
            let entries: Vec<(&str, &Car)> =
                slots.iter().map(String::as_str).zip(models.iter()).collect();
            let mut multi = MultiRuntime::load_deforming_on(
                root,
                &route,
                &entries,
                table,
                runtime.body_events,
                deformation,
            )?;
            if scenario.props {
                multi.enable_dynamic_props(root)?;
            }
            let characteristics: &[BTreeMap<String, f32>] = if scenario.characteristics {
                &private.characteristics
            } else {
                &[]
            };
            let car_ai: Vec<AiData> = models[1..].iter().map(|m| by_model[m].clone()).collect();
            // Opponent k uses driver row k (row 0 is the player's slot).
            let drivers = (0..opponents)
                .map(|i| -> Result<AiDriver, String> {
                    let row = characteristics.get((i + 1) % characteristics.len().max(1));
                    let difficulty = private.difficulties.get(i).copied();
                    let difficulty = difficulty.unwrap_or(NORMAL_DIFFICULTY);
                    let p = Parameters::new(&car_ai[i], difficulty, |name| {
                        row.and_then(|r| r.get(name).copied()).unwrap_or(1.)
                    })?;
                    Ok(AiDriver::new(p, 0x5eed + i as u32 + 1))
                })
                .collect::<Result<Vec<_>, _>>()?;
            let settings = crate::ai_pacing::Settings::default();
            let route_gates = route_progress(root, &route)?;
            let start = {
                let gate = &route_gates.gates[0];
                std::array::from_fn(|k| (gate.left[k] + gate.right[k]) * 0.5)
            };
            let classes = crate::series::lemans_sort_orders(
                root,
                std::iter::once(runtime.car()).chain(multi.cars.iter().skip(1).map(|c| c.car())),
            );
            let mut race = Race {
                multi,
                drivers,
                car_ai,
                pacing: crate::ai_pacing::Field::new(
                    crate::ai_pacing::Data::load(root, &settings)?,
                    settings,
                    &ai.line,
                    scenario.laps.unwrap_or(1),
                    start,
                    &[],
                    0,
                    (0..=opponents)
                        .map(|k| {
                            characteristics
                                .get(k % characteristics.len().max(1))
                                .and_then(|r| r.get("mistakes").copied())
                                .unwrap_or(1.)
                        })
                        .collect(),
                    0x5eed,
                )
                .with_teams(&ai.line, private.specials.clone(), &[])
                .with_progress(&ai.line, &route_gates, &[])
                .with_classes(&ai.line, classes, &[]),
            };
            let positions = race.positions(&runtime);
            race.pacing.reset(&ai.line, &positions);
            Some(race)
        } else {
            None
        };
        let countdown = match scenario.laps {
            Some(laps) => Some(State::new(
                laps,
                f64::from(DELTA),
                scenario.countdown(start_sequence),
            )?),
            None => None,
        };
        let progress = route_progress(root, &route)?;
        let reset_line = ResetLine::from_progress(&progress);
        let centreline = progress
            .points
            .iter()
            .map(|p| (p.distance, p.position))
            .collect();
        let road = runtime.track().bounds();
        let bounds = std::array::from_fn(|k| {
            if k < 3 {
                road[k] - BOUNDS_MARGIN[k]
            } else {
                road[k] + BOUNDS_MARGIN[k - 3] * if k == 4 { 3. } else { 1. }
            }
        });
        Ok(Self {
            scenario: scenario.clone(),
            runtime,
            geometry,
            race,
            ai,
            countdown,
            start_sequence,
            centreline,
            bounds,
            total_ticks: 0,
            resets: 0,
            auto_reset: PlayerReset::default(),
            reset_line,
            auto_resets: 0,
            expected_losses: Default::default(),
            piece_history: Default::default(),
        })
    }

    /// The countdown holds the cars (app `held`).
    pub fn held(&self) -> bool {
        matches!(
            self.countdown.as_ref().map(State::phase),
            Some(Phase::Countdown(_))
        )
    }

    /// One app tick (grid-app `drive_tick`) with the player's controls.
    pub fn step(&mut self, player: Controls, shift: Option<Shift>) -> Result<(), grid_world::Error> {
        let held = self.held();
        if held && let Some(c) = &mut self.countdown {
            c.countdown_tick();
        }
        if let Some(shift) = shift {
            // The app ignores rejected requests (only invalid direct gears fail).
            let _ = self.runtime.request_shift(shift);
        }
        let controls = if held {
            Controls {
                throttle: player.throttle,
                handbrake: true,
                ..Default::default()
            }
        } else {
            player
        };
        // The reset job ignores input until its placement, as in the app.
        let controls = self.auto_reset.controls(controls);
        let result = if let Some(race) = &mut self.race {
            let mut all = vec![controls];
            let cars: Vec<Other> = std::iter::once(&self.runtime)
                .chain(race.multi.cars.iter().skip(1))
                .enumerate()
                .map(|(i, c)| Other::of(i as u32 + 1, c).human(i == 0))
                .collect();
            // The app's race manager (no standings here: retired cars stop racing
            // and nobody finishes).
            if !held {
                let racing: Vec<bool> = (0..race.multi.cars.len())
                    .map(|i| race.multi.retirement(i).is_none())
                    .collect();
                // The chaos player stands for a human, autopilot mode
                // included: no AI grips on the player's car.
                race.pacing.tick_with_player(
                    &self.ai.as_ref().expect("a race has AI data").line,
                    &mut self.runtime,
                    None,
                    &mut race.multi,
                    &mut race.drivers,
                    &racing,
                    &[],
                    DELTA,
                );
            }
            for (i, driver) in race.drivers.iter_mut().enumerate() {
                let car = &race.multi.cars[i + 1];
                all.push(if race.multi.hidden(i + 1) {
                    Controls::default()
                } else if held {
                    Controls {
                        throttle: driver.held_throttle(crate::ai_driver::START_STATE_AT_LIGHTS, DELTA),
                        handbrake: true,
                        ..Default::default()
                    }
                } else {
                    let others: Vec<Other> = cars
                        .iter()
                        .enumerate()
                        .filter(|&(j, _)| j != i + 1 && !race.multi.hidden(j))
                        .map(|(_, o)| *o)
                        .collect();
                    let view = View::of(car, race.multi.obstruction(i + 1));
                    driver.controls(&race.car_ai[i], &view, &others, DELTA)
                });
            }
            if !held {
                for (car, driver) in race.multi.cars[1..].iter_mut().zip(&race.drivers) {
                    car.set_ai_packet(driver.reverse_request());
                }
            }
            std::mem::swap(&mut self.runtime, &mut race.multi.cars[0]);
            let result = race.multi.tick(&all);
            if result.is_ok() {
                sink_and_hang_check(&race.multi);
            }
            std::mem::swap(&mut self.runtime, &mut race.multi.cars[0]);
            if result.is_ok() {
                // The player's own records, as the app reports them.
                self.runtime.last_body_contacts = race.multi.body_contacts_of(0);
            }
            result
        } else if let Some(geometry) = &mut self.geometry {
            if self.runtime.deformation_enabled {
                self.runtime
                    .tick_with_deforming_body_geometry(controls, geometry)
            } else {
                self.runtime.tick_with_body_geometry(controls, geometry)
            }
        } else {
            self.runtime.tick(controls)
        };
        if result.is_ok() {
            self.total_ticks += 1;
            // The app logs a failed placement and drives on; here it is a
            // failure to report. AUTHORED: the clock is the segment's ticks,
            // the app's fallback without a race trial.
            let clock = self.runtime.ticks as f32 * DELTA;
            let event = self.auto_reset.update(
                &mut self.runtime,
                self.race.as_mut().map(|r| &mut r.multi),
                self.reset_line.as_ref(),
                clock,
            )?;
            if matches!(
                event,
                Some(ResetEvent::Started { .. } | ResetEvent::Disqualified)
            ) {
                self.auto_resets += 1;
            }
        }
        result
    }

    /// The pause menu's Reset Vehicle (grid-app `pause_menu::reset_car`).
    pub fn place(&mut self) {
        if self.reset_line.is_some() {
            self.auto_reset.request();
        }
    }

    /// `R` (grid-app `drive_actions`).
    pub fn reset(&mut self) {
        self.runtime.reset();
        // As the app's restart: the field is placed again, continuing the
        // formation stream (docs/START_FORMATION.md section 8).
        if let Some(race) = &mut self.race {
            race.multi.reset();
            std::mem::swap(&mut self.runtime, &mut race.multi.cars[0]);
            let regrid = race.multi.regrid();
            std::mem::swap(&mut self.runtime, &mut race.multi.cars[0]);
            regrid.expect("a loaded field takes its grid slots again");
            for driver in &mut race.drivers {
                driver.reset();
            }
            let positions = race.positions(&self.runtime);
            race.pacing.reset(&self.ai.as_ref().expect("a race has AI data").line, &positions);
        } else {
            self.runtime.regrid().expect("a loaded car takes its grid slot again");
        }
        if let Some(c) = &mut self.countdown {
            c.reset();
        }
        self.auto_reset.reset();
        self.resets += 1;
    }

    /// World bodies after the last tick: cars first, then live prop pieces.
    pub fn snapshot(&self) -> Snapshot<'_> {
        match &self.race {
            Some(race) => Snapshot {
                bodies: race.multi.bodies(),
                cars: race.multi.cars.len(),
            },
            None => Snapshot {
                bodies: &self.runtime.state.world.groups.bodies,
                cars: 1,
            },
        }
    }

    pub fn props(&self) -> Option<&crate::dynamic_props::PropWorld> {
        match &self.race {
            Some(race) => race.multi.dynamic_props(),
            None => self.runtime.dynamic_props(),
        }
    }

    /// Car `i` runtime (0 is the player).
    pub fn car(&self, i: usize) -> &Runtime {
        match (&self.race, i) {
            (_, 0) | (None, _) => &self.runtime,
            (Some(race), i) => &race.multi.cars[i],
        }
    }

    pub fn car_count(&self) -> usize {
        self.race.as_ref().map_or(1, |r| r.multi.cars.len())
    }

    /// Whether prop body `i`, found below the world or falling through it,
    /// is an expected loss (see `expected_losses`); records it the first time.
    fn expected_loss(&self, i: usize, position: [f32; 3]) -> bool {
        if self
            .expected_losses
            .borrow()
            .iter()
            .any(|l| l.body == i && l.segment == self.resets)
        {
            return true;
        }
        let (Some(props), Some(geometry)) = (self.props(), &self.geometry) else {
            return false;
        };
        let car = match &self.race {
            Some(race) => &race.multi.cars[0],
            None => &self.runtime,
        };
        // (iii) Parked while pressed deep into the road, woken with no road
        // contact since (F546).
        let parked_deep = self
            .piece_history
            .borrow()
            .get(&(self.resets, i))
            .is_some_and(|h| h.parked_deep.is_some() && h.woke.is_some() && !h.road_since_wake);
        let pressed = match props.pressed_down_at_spawn(
            i,
            car.track(),
            car.surfaces(),
            geometry.query(),
        ) {
            Ok(Some(pressed)) => pressed,
            _ => {
                // (i) No road chunk under the body: it left the collision
                // ground, which the original shares [I].
                let mut cache = grid_world::rectangle_cull::Cache::default();
                let ground = car.track().query(
                    [position[0], NO_GROUND_SPAN, position[2], 0.],
                    [position[0], -NO_GROUND_SPAN, position[2], 0.],
                    &mut cache,
                );
                // (ii) Driven into the ground by a route entity box in one
                // step: the box contact in the same or the previous step as
                // a deep road contact.
                let in_run = self
                    .piece_history
                    .borrow()
                    .get(&(self.resets, i))
                    .is_some_and(|h| h.boxed);
                // (i) also where its free fall began: no road chunk under
                // its last contact (it drifted over road while falling).
                let history = self.piece_history.borrow().get(&(self.resets, i)).copied();
                let fall_start = history.and_then(|h| h.contact_xz);
                // (i) over a hole in the collision data on the way: a prop
                // or detached piece (never a car) that, after its last
                // support, flew from its last contact, touching nothing,
                // over a point with no packed triangle at all (F606,
                // coordinator's approval of 27 October 2026).
                let flew_over_hole = i >= self.car_count()
                    && history.is_some_and(|h| {
                        h.flown
                            && h.launch_xz.is_some_and(|from| {
                                let to = h.touched_xz.unwrap_or([position[0], position[2]]);
                                hole_on_path(car.track(), from, to).is_some()
                            })
                    });
                // (i) over the collision ground's edge: a prop or detached
                // piece (never a car) whose centre stood over no road chunk
                // at a tick since its last support or its spawn, without
                // having been below the road before (row 445).
                let left_ground = i >= self.car_count()
                    && history.is_some_and(|h| h.left_ground_xz.is_some());
                if matches!(ground, Ok(q) if q.hit.is_none()) {
                    crate::dynamic_props::Pressed::NoGround
                } else if fall_start.is_some_and(|xz| no_road_at(car.track(), xz)) {
                    crate::dynamic_props::Pressed::NoGroundAtFall
                } else if flew_over_hole {
                    crate::dynamic_props::Pressed::NoGroundOnPath
                } else if left_ground {
                    crate::dynamic_props::Pressed::NoGroundOffEdge
                } else if in_run {
                    crate::dynamic_props::Pressed::EntityBoxInRun
                } else if parked_deep {
                    crate::dynamic_props::Pressed::ParkedDeep
                } else {
                    return false;
                }
            }
        };
        self.expected_losses.borrow_mut().push(ExpectedLoss {
            segment: self.resets,
            tick: self.total_ticks,
            body: i,
            position,
            pressed,
        });
        true
    }

    /// Updates `piece_history` for the moving prop bodies (above
    /// [`PRESSING_SPEED`]) at their current pose.
    fn record_piece_pressing(&self, snapshot: &Snapshot<'_>) {
        let (Some(props), Some(geometry)) = (self.props(), &self.geometry) else {
            return;
        };
        let car = match &self.race {
            Some(race) => &race.multi.cars[0],
            None => &self.runtime,
        };
        let mut history = self.piece_history.borrow_mut();
        for (i, body) in snapshot.bodies.iter().enumerate().skip(snapshot.cars) {
            let v = body_floats(body, 0x220, 3);
            if v[0] * v[0] + v[1] * v[1] + v[2] * v[2] < PRESSING_SPEED * PRESSING_SPEED {
                continue;
            }
            // The world's solved contacts: a route entity box that pushed the
            // body down (within SUPPORT_REACH, which drops records kept from
            // earlier steps). A deep push can carry the body out of the box
            // within the step, so the query at the end pose below no longer
            // finds it (quick seed 19 after row 289).
            let centre = body_floats(body, 0x200, 3);
            let solved_down = self.race.as_ref().is_some_and(|race| {
                race.multi.contacts_with(i).into_iter().any(|(a, other, n, point, _, _, tokens)| {
                    let d = [0, 1, 2].map(|k| point[k] - centre[k]);
                    let near = d[0] * d[0] + d[1] * d[1] + d[2] * d[2] < SUPPORT_REACH * SUPPORT_REACH;
                    let down = if a == i { n[1] } else { -n[1] } < -0.5;
                    other.is_none() && near && down && car.track().is_props_token(tokens[1])
                })
            });
            let Ok(Some(p)) = props.pressing_now(
                i,
                snapshot.bodies,
                car.track(),
                car.surfaces(),
                geometry.query(),
            ) else {
                continue;
            };
            let tick = self.total_ticks;
            let entry = history.entry((self.resets, i)).or_default();
            let entity_down = p.entity_down || solved_down;
            let into_road = p.deep_road || (solved_down && p.road_down);
            if into_road && (entity_down || entry.entity.is_some_and(|e| e + 1 == tick)) {
                entry.boxed = true;
            }
            if entity_down {
                entry.entity = Some(tick);
            }
        }
        // Where each prop body was last supported (expected loss (i) at
        // the fall start).
        for (i, body) in snapshot.bodies.iter().enumerate().skip(snapshot.cars) {
            let p = body_floats(body, 0x200, 3);
            let centre = [p[0], p[1], p[2]];
            let contacts: Vec<_> = match &self.race {
                Some(race) => race
                    .multi
                    .contacts_with(i)
                    .into_iter()
                    .map(|(a, _, n, point, ..)| (a == i, n, point))
                    .collect(),
                None => contacts_of(&self.runtime.state.world.groups.contacts, i),
            };
            let held = supported(contacts.iter().copied(), centre);
            let entry = history.entry((self.resets, i)).or_default();
            entry.observe(held, touching(&contacts, centre), [p[0], p[2]]);
            // A parked body keeps its pose, so its record stands.
            if (body[0x410 / 4] >> 24) & 255 == 0 {
                entry.observe_ground(held, [p[0], p[2]], p[1], road_top(car.track(), [p[0], p[2]]));
            }
        }
        // Parks and wakes of every prop body (expected loss ParkedDeep).
        for (i, body) in snapshot.bodies.iter().enumerate().skip(snapshot.cars) {
            let parked = (body[0x410 / 4] >> 24) & 255 != 0;
            let tick = self.total_ticks;
            let entry = history.entry((self.resets, i)).or_default();
            let pressing = || {
                props
                    .pressing_now(i, snapshot.bodies, car.track(), car.surfaces(), geometry.query())
                    .ok()
                    .flatten()
            };
            if parked && !entry.parked {
                entry.parked_deep = pressing().is_some_and(|p| p.deep_road).then_some(tick);
                entry.woke = None;
                entry.road_since_wake = false;
            } else if !parked && entry.parked && entry.parked_deep.is_some() {
                entry.woke = Some(tick);
            }
            entry.parked = parked;
            if !parked && entry.woke.is_some() && !entry.road_since_wake {
                entry.road_since_wake = pressing().is_some_and(|p| p.road);
            }
        }
    }

    /// Distance (xz) to the nearest route centreline point and its height.
    fn line_note(&self, position: [f32; 3]) -> String {
        self.centreline
            .iter()
            .map(|(_, p)| ((p[0] - position[0]).sim_hypot(p[2] - position[2]), p[1]))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map_or_else(String::new, |(d, y)| {
                format!("{d:.0} m from the centreline at height {y:.0}")
            })
    }

    /// A car retired by its own failed stage, non-finite state, a body outside
    /// the world or an implausible speed.
    pub fn check(&self) -> Option<(Kind, String)> {
        if let Some(race) = &self.race
            && let Some(&i) = race.multi.newly_retired().first()
            && let Some(retirement) = race.multi.retirement(i)
        {
            // The app keeps racing without the car (S3); it is still a failed stage.
            return Some((
                Kind::Retired,
                format!(
                    "car retired: {} (car {i} at tick {})",
                    retirement.error, retirement.tick
                ),
            ));
        }
        // So it does without the bodies a failed shared step comes from.
        if let Some(contained) = self.race.as_ref().and_then(|r| r.multi.contained()) {
            return Some((
                Kind::Contained,
                format!(
                    "shared step failed at tick {}: {}; left out {:?}",
                    contained.tick, contained.error, contained.left_out
                ),
            ));
        }
        if let Some((pairs, error)) = grid_world::unanswered::take() {
            return Some((Kind::PairDropped, format!("contact query without an answer for {pairs} pairs: {error}")));
        }
        let snapshot = self.snapshot();
        self.record_piece_pressing(&snapshot);
        for (i, body) in snapshot.bodies.iter().enumerate() {
            let what = if i < snapshot.cars {
                format!("car {i}")
            } else {
                format!("prop piece body {i}")
            };
            let pose = body_floats(body, 0x1d0, 16);
            let angular = body_floats(body, 0x210, 3);
            let velocity = body_floats(body, 0x220, 3);
            if pose
                .iter()
                .chain(&angular)
                .chain(&velocity)
                .any(|v| !v.is_finite())
            {
                return Some((
                    Kind::NonFinite,
                    format!("non-finite pose or velocity of {what}"),
                ));
            }
            let position = [pose[12], pose[13], pose[14]];
            // A wreck the race manager took off the track stands far away.
            if i < snapshot.cars && self.race.as_ref().is_some_and(|r| r.multi.hidden(i)) {
                continue;
            }
            // A piece without a collision shape (a shapeless armco post)
            // falls through the world once its joints let go, in the
            // original too [I]; it is held below the world.
            if i >= snapshot.cars && self.props().is_some_and(|p| !p.collides(i)) {
                continue;
            }
            let lost = (0..3)
                .any(|k| position[k] < self.bounds[k] || position[k] > self.bounds[k + 3])
                || velocity[1] < -MAX_FALL_SPEED;
            if lost && i >= snapshot.cars && self.expected_loss(i, position) {
                continue;
            }
            if (0..3).any(|k| position[k] < self.bounds[k] || position[k] > self.bounds[k + 3]) {
                let way = if position[1] < self.bounds[1] {
                    "fell below the world"
                } else if position[1] > self.bounds[4] {
                    "rose above the world"
                } else {
                    "left the world bounds horizontally"
                };
                return Some((
                    Kind::OutOfBounds,
                    format!(
                        "{} {way} (body {i} at {:.0},{:.0},{:.0}, {})",
                        if i < snapshot.cars { "car" } else { "prop piece" },
                        position[0],
                        position[1],
                        position[2],
                        self.line_note(position)
                    ),
                ));
            }
            // No circuit has a drop long enough for 25 m/s of free fall
            // (about 32 m): the body has lost the ground.
            if velocity[1] < -MAX_FALL_SPEED {
                return Some((
                    Kind::OutOfBounds,
                    format!(
                        "{} falling through the world (body {i} at {:.0},{:.0},{:.0}, {})",
                        if i < snapshot.cars { "car" } else { "prop piece" },
                        position[0],
                        position[1],
                        position[2],
                        self.line_note(position)
                    ),
                ));
            }
            let speed = velocity.iter().map(|v| v * v).sum::<f32>().sqrt();
            let limit = if i < snapshot.cars {
                MAX_CAR_SPEED
            } else {
                MAX_PIECE_SPEED
            };
            if speed > limit {
                return Some((
                    Kind::Speed,
                    format!(
                        "{} faster than {limit} m/s",
                        if i < snapshot.cars { "car" } else { "prop piece" }
                    ),
                ));
            }
        }
        None
    }
}

fn speed_of(runtime: &Runtime) -> f32 {
    let v = runtime.velocity();
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

/// Chaos player modes (AUTHORED adversarial behaviour, not original GRID).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mode {
    /// The ported AI drives the player's car (app GRID_AUTOPILOT), so chaos
    /// happens all around the lap.
    Autopilot,
    /// Random held inputs, often at the extremes.
    Random,
    /// Full lock and full throttle, random handbrake.
    FullLock,
    /// Aim at the nearest intact breakable prop ahead.
    Prop,
    /// Aim at a point well beyond the track edge (barriers, walls).
    Wall,
    /// Aim at the nearest other car.
    Ram,
    /// Steady part lock off the road.
    OffTrack,
    /// Brake-to-reverse (automatic) or reverse gear (manual).
    Reverse,
    /// GRID_SPIN_CAR0 style: full lock, throttle and handbrake.
    Spin,
    /// Stop on the racing line and wait (GRID_STOP_CAR0 style).
    Stop,
}

impl Mode {
    pub fn name(self) -> &'static str {
        match self {
            Mode::Autopilot => "autopilot",
            Mode::Random => "random",
            Mode::FullLock => "full-lock",
            Mode::Prop => "prop",
            Mode::Wall => "wall",
            Mode::Ram => "ram",
            Mode::OffTrack => "off-track",
            Mode::Reverse => "reverse",
            Mode::Spin => "spin",
            Mode::Stop => "stop",
        }
    }
    pub fn parse(s: &str) -> Result<Self, String> {
        MODES
            .iter()
            .map(|m| m.0)
            .find(|m| m.name() == s)
            .ok_or(format!("unknown chaos mode `{s}`"))
    }
}

const MODES: [(Mode, u32); 10] = [
    (Mode::Autopilot, 26),
    (Mode::Random, 10),
    (Mode::FullLock, 7),
    (Mode::Prop, 18),
    (Mode::Wall, 9),
    (Mode::Ram, 10),
    (Mode::OffTrack, 6),
    (Mode::Reverse, 5),
    (Mode::Spin, 6),
    (Mode::Stop, 3),
];

pub struct Decision {
    pub step: Step,
    pub mode: Mode,
}

/// The adversarial player. Every choice comes from its seeded RNG and the
/// session state, so (scenario, seed) reproduces the run exactly.
pub struct Chaos {
    rng: Rng,
    /// Draws the Reset Vehicle requests; apart, so they do not shift the inputs.
    places: Rng,
    pub mode: Mode,
    left: u32,
    held: Controls,
    held_left: u32,
    side: f32,
    /// The app's autopilot; `None` without AI data (then `Autopilot` is never
    /// picked and the fallbacks cruise along the centreline).
    pilot: Option<(AiDriver, Parameters)>,
    reversing: bool,
    /// Breakable being aimed at and the ticks spent on it; given-up targets.
    aim: Option<(usize, u32)>,
    skipped: Vec<usize>,
    /// The last step was a Reset Vehicle request; a tick follows.
    placed: bool,
}

/// Angle of a world point from the car's forward axis (positive to the left).
fn bearing(pose: [f32; 16], aim: [f32; 3]) -> f32 {
    let to = [aim[0] - pose[12], aim[2] - pose[14]];
    let x = to[0] * pose[0] + to[1] * pose[2];
    let z = to[0] * pose[8] + to[1] * pose[10];
    x.sim_atan2(z)
}

/// Steering toward a world point (as `dynamic_props::PropPursuit`).
fn steer_to(pose: [f32; 16], aim: [f32; 3]) -> f32 {
    (1.5 * bearing(pose, aim)).clamp(-1., 1.)
}

fn distance2(a: [f32; 3], b: [f32; 3]) -> f32 {
    (a[0] - b[0]).powi(2) + (a[2] - b[2]).powi(2)
}

impl Chaos {
    pub fn new(seed: u64, session: &Session) -> Result<Self, String> {
        let pilot = match &session.ai {
            Some(ai) => {
                let parameters = Parameters::new(ai, NORMAL_DIFFICULTY, |_| 1.)?;
                Some((AiDriver::new(parameters.clone(), 0x5eed), parameters))
            }
            None if session.scenario.chaos == Some(Mode::Autopilot) => {
                return Err("chaos autopilot needs AI waypoints on the route".into());
            }
            None => None,
        };
        Ok(Self {
            rng: Rng::new(seed ^ 0xc4a0_5000_0000_0001),
            places: Rng::new(seed ^ 0xc4a0_5000_0000_0002),
            placed: false,
            mode: Mode::Autopilot,
            left: 0,
            held: Controls::default(),
            held_left: 0,
            side: 1.,
            pilot,
            reversing: false,
            aim: None,
            skipped: Vec::new(),
        })
    }

    /// After `R`: the app's autopilot is rebuilt and the countdown restarts.
    pub fn on_reset(&mut self) {
        if let Some((pilot, parameters)) = &mut self.pilot {
            *pilot = AiDriver::new(parameters.clone(), 0x5eed);
        }
        self.left = 0;
        self.reversing = false;
        self.aim = None;
        self.skipped.clear();
    }

    fn pick_mode(&mut self, forced: Option<Mode>) {
        let piloted = self.pilot.is_some();
        let modes = MODES.iter().filter(|m| piloted || m.0 != Mode::Autopilot);
        let total: u32 = modes.clone().map(|m| m.1).sum();
        let mut r = self.rng.below(u64::from(total)) as u32;
        for &(mode, weight) in modes {
            if r < weight {
                self.mode = mode;
                break;
            }
            r -= weight;
        }
        if let Some(mode) = forced {
            self.mode = mode;
        }
        self.left = match self.mode {
            Mode::Spin => 60,
            Mode::Autopilot => 150 + self.rng.below(600) as u32,
            Mode::Stop => 120 + self.rng.below(300) as u32,
            _ => 60 + self.rng.below(300) as u32,
        };
        self.side = self.rng.sign();
        self.held_left = 0;
    }

    fn autopilot(&mut self, session: &Session) -> Controls {
        let car = &session.runtime;
        let (others, obstruction) = match &session.race {
            Some(race) => (
                race.multi
                    .cars
                    .iter()
                    .enumerate()
                    .skip(1)
                    .map(|(i, c)| Other::of(i as u32 + 1, c))
                    .collect(),
                race.multi.obstruction(0),
            ),
            None => (Vec::new(), [0.; 3]),
        };
        let view = View::of(car, obstruction);
        match (&mut self.pilot, &session.ai) {
            (Some((pilot, _)), Some(ai)) => pilot.controls(ai, &view, &others, DELTA),
            _ => Self::cruise(session),
        }
    }

    /// Without AI data: follow the route centreline at part throttle (the
    /// fallback of the aiming modes on a player-only route).
    fn cruise(session: &Session) -> Controls {
        let pose = session.runtime.pose();
        let position = [pose[12], pose[13], pose[14]];
        let n = session.centreline.len();
        let nearest = (0..n)
            .min_by(|&a, &b| {
                distance2(session.centreline[a].1, position)
                    .total_cmp(&distance2(session.centreline[b].1, position))
            })
            .unwrap_or(0);
        let aim = (1..n)
            .map(|k| session.centreline[(nearest + k) % n].1)
            .find(|p| distance2(*p, position) > 25. * 25.)
            .unwrap_or(position);
        Controls {
            throttle: 0.6,
            steering: steer_to(pose, aim),
            ..Default::default()
        }
    }

    fn random_controls(&mut self) -> Controls {
        let pick = |rng: &mut Rng, lo: f32| match rng.below(4) {
            0 => lo,
            1 => 1.,
            2 => 0.,
            _ => rng.range(lo, 1.),
        };
        Controls {
            throttle: pick(&mut self.rng, 0.),
            brake: if self.rng.chance(0.3) {
                pick(&mut self.rng, 0.)
            } else {
                0.
            },
            steering: pick(&mut self.rng, -1.),
            handbrake: self.rng.chance(0.2),
        }
    }

    /// Manual gearbox: shift with speed, plus occasional random requests.
    fn manual_shift(&mut self, session: &Session) -> Option<Shift> {
        if session.runtime.assists.transmission != Transmission::Manual || self.reversing {
            return None;
        }
        if self.rng.chance(0.002) {
            return Some(match self.rng.below(3) {
                0 => Shift::Up,
                1 => Shift::Down,
                _ => Shift::Gear(1 + self.rng.below(6) as i8),
            });
        }
        if !session.total_ticks.is_multiple_of(30) {
            return None;
        }
        let gear = session.runtime.gear();
        let target = (1 + (speed_of(&session.runtime) / 9.) as u32).clamp(1, 6);
        if gear == 0 || gear == 9 {
            Some(Shift::Gear(1))
        } else if gear < target {
            Some(Shift::Up)
        } else if gear > target + 1 {
            Some(Shift::Down)
        } else {
            None
        }
    }

    /// The next step: a reset, a Reset Vehicle or a tick with the player's inputs.
    pub fn decide(&mut self, session: &Session) -> Decision {
        let segment_ticks = session.runtime.ticks;
        let place = !self.placed && segment_ticks > 300 && self.places.chance(session.scenario.place_rate / 10_000.);
        self.placed = place;
        if place {
            return Decision {
                step: Step::Place,
                mode: self.mode,
            };
        }
        if segment_ticks > 300
            && self
                .rng
                .chance(session.scenario.reset_rate / 10_000.)
        {
            return Decision {
                step: Step::Reset,
                mode: self.mode,
            };
        }
        // Leaving manual reverse selects first gear again.
        let mut shift = None;
        if self.left == 0 {
            if self.reversing {
                self.reversing = false;
                shift = Some(Shift::Gear(1));
            }
            self.pick_mode(session.scenario.chaos);
        }
        self.left -= 1;
        let pose = session.runtime.pose();
        let position = [pose[12], pose[13], pose[14]];
        let controls = match self.mode {
            Mode::Autopilot => self.autopilot(session),
            Mode::Random => {
                if self.held_left == 0 {
                    self.held = self.random_controls();
                    self.held_left = 1 + self.rng.below(20) as u32;
                }
                self.held_left -= 1;
                self.held
            }
            Mode::FullLock => Controls {
                throttle: 1.,
                steering: self.side,
                handbrake: self.rng.chance(0.1),
                ..Default::default()
            },
            Mode::Spin => Controls {
                throttle: 1.,
                steering: self.side,
                handbrake: true,
                ..Default::default()
            },
            Mode::Prop => {
                // Follow the AI line until an intact breakable is close and
                // nearly ahead, then drive straight at it; give up after 3 s.
                let props = session.props();
                if let Some((index, ticks)) = self.aim {
                    let broken = props.is_none_or(|p| p.broken.get(index).copied().unwrap_or(true));
                    if broken || ticks >= 190 {
                        if !broken {
                            self.skipped.push(index);
                        }
                        self.aim = None;
                    }
                }
                if self.aim.is_none()
                    && let Some(props) = props
                {
                    self.aim = props
                        .catalog
                        .breakables
                        .iter()
                        .enumerate()
                        .filter(|(i, _)| !props.broken[*i] && !self.skipped.contains(i))
                        .map(|(i, b)| (i, [b.placement[12], b.placement[13], b.placement[14]]))
                        .filter(|(_, p)| {
                            distance2(*p, position) < 45. * 45. && bearing(pose, *p).abs() < 0.9
                        })
                        .min_by(|a, b| {
                            distance2(a.1, position).total_cmp(&distance2(b.1, position))
                        })
                        .map(|(i, _)| (i, 0));
                }
                match (self.aim, props) {
                    (Some((index, ticks)), Some(props)) => {
                        self.aim = Some((index, ticks + 1));
                        let b = &props.catalog.breakables[index];
                        Controls {
                            throttle: 1.,
                            steering: steer_to(pose, [b.placement[12], b.placement[13], b.placement[14]]),
                            ..Default::default()
                        }
                    }
                    _ => self.autopilot(session),
                }
            }
            Mode::Ram => {
                let target = (1..session.car_count())
                    .map(|i| {
                        let p = session.car(i).pose();
                        [p[12], p[13], p[14]]
                    })
                    .filter(|p| distance2(*p, position) < 40. * 40. && bearing(pose, *p).abs() < 1.2)
                    .min_by(|a, b| distance2(*a, position).total_cmp(&distance2(*b, position)));
                match target {
                    Some(p) => Controls {
                        throttle: 1.,
                        steering: steer_to(pose, p),
                        ..Default::default()
                    },
                    None => self.autopilot(session),
                }
            }
            Mode::Wall => {
                // 40 m sideways from the nearest centreline point, 15 m ahead.
                let nearest = session
                    .centreline
                    .iter()
                    .enumerate()
                    .min_by(|a, b| {
                        distance2(a.1.1, position).total_cmp(&distance2(b.1.1, position))
                    })
                    .map_or(0, |(i, _)| i);
                let n = session.centreline.len().max(1);
                let a = session.centreline.get(nearest).map_or(position, |p| p.1);
                let b = session
                    .centreline
                    .get((nearest + 3) % n)
                    .map_or(position, |p| p.1);
                let d = [b[0] - a[0], b[2] - a[2]];
                let l = (d[0] * d[0] + d[1] * d[1]).sqrt().max(1e-3);
                let (dx, dz) = (d[0] / l, d[1] / l);
                let aim = [
                    a[0] + dx * 15. - dz * 40. * self.side,
                    a[1],
                    a[2] + dz * 15. + dx * 40. * self.side,
                ];
                Controls {
                    throttle: 1.,
                    steering: steer_to(pose, aim),
                    ..Default::default()
                }
            }
            Mode::OffTrack => Controls {
                throttle: 0.8,
                steering: 0.45 * self.side,
                ..Default::default()
            },
            Mode::Reverse => {
                let manual = session.runtime.assists.transmission == Transmission::Manual;
                if manual && !self.reversing {
                    self.reversing = true;
                    shift = Some(Shift::Gear(-1));
                }
                Controls {
                    throttle: if manual { 1. } else { 0. },
                    brake: if manual { 0. } else { 1. },
                    steering: 0.6 * self.side,
                    ..Default::default()
                }
            }
            Mode::Stop => Controls {
                brake: 1.,
                ..Default::default()
            },
        };
        if shift.is_none() {
            shift = self.manual_shift(session);
        }
        Decision {
            step: Step::Tick(controls, shift),
            mode: self.mode,
        }
    }
}

/// One segment of an app playtest log (between resets).
#[derive(Clone, Debug, Default)]
pub struct LogSegment {
    /// (1-based tick index, controls, shift) change points.
    pub inputs: Vec<(u64, Controls, Option<Shift>)>,
    /// Ticks completed when the pause menu's Reset Vehicle was accepted.
    pub places: Vec<u64>,
    /// Ticks the app completed in this segment.
    pub ticks: u64,
    /// The failure the app reported at tick `ticks + 1`, if any.
    pub failure: Option<String>,
    /// Logged player poses after tick n (drive_sample), for verification.
    pub poses: Vec<(u64, [f32; 16])>,
    /// How the segment ended (reset, failure, exit or end of log).
    pub end: String,
}

/// Setup and inputs recovered from a grid-app `--drive` log.
#[derive(Clone, Debug, Default)]
pub struct AppLog {
    pub route: Option<String>,
    /// `drive_replay` car and opponent_cars (absent: all-Lacetti).
    pub car: Option<Car>,
    pub opponent_cars: Option<Vec<Car>>,
    pub opponents: usize,
    pub grid_position: Option<usize>,
    pub assists: Option<Assists>,
    pub body_contacts: bool,
    pub body_events: bool,
    pub deformation: bool,
    pub characteristics: bool,
    /// Opponent k's `driver.id` when the log names them (skills from the
    /// installed database, [`crate::ai_skills`]).
    pub drivers: Vec<Option<i32>>,
    /// Opponent k's difficulty ([`crate::ai_difficulty`]).
    pub difficulties: Vec<f32>,
    /// The special drivers and the team mate ([`crate::ai_teams`]).
    pub specials: crate::ai_teams::Specials,
    pub laps: Option<u32>,
    /// `drive_lap_timing enabled=false reason=progress-ignored`: a Freestyle run.
    pub freestyle: bool,
    /// The log carries explicit `drive_input` lines (otherwise the
    /// `drive_sample` control changes are used).
    pub explicit_inputs: bool,
    pub segments: Vec<LogSegment>,
}

fn field<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    line.split_whitespace()
        .find_map(|item| item.strip_prefix(key)?.strip_prefix('='))
}

fn bracket<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let start = line.find(&format!(" {key}=["))? + key.len() + 3;
    let end = line[start..].find(']')? + start;
    Some(&line[start..end])
}

fn controls_of(line: &str) -> Option<Controls> {
    Some(Controls {
        throttle: field(line, "throttle")?.parse().ok()?,
        brake: field(line, "brake")?.parse().ok()?,
        steering: field(line, "steering")?.parse().ok()?,
        handbrake: field(line, "handbrake")? == "true",
    })
}

impl AppLog {
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut log = AppLog {
            explicit_inputs: text.contains("drive_input version=1"),
            ..Default::default()
        };
        let mut current = LogSegment::default();
        let mut segment = 0u64;
        let mut pending_failure: Option<String> = None;
        let finish = |log: &mut AppLog, current: &mut LogSegment, end: &str| {
            current.end = end.to_string();
            log.segments.push(std::mem::take(current));
        };
        for raw in text.lines() {
            let line = raw.trim();
            if let Some(rest) = line.strip_prefix("drive_replay ") {
                log.route = field(rest, "route").map(str::to_string);
                log.grid_position = field(rest, "grid_position").and_then(|v| v.parse().ok());
                log.car = field(rest, "car")
                    .map(Car::new)
                    .transpose()
                    .map_err(|e| format!("drive_replay car: {e}"))?;
                log.opponent_cars = field(rest, "opponent_cars")
                    .map(Car::list)
                    .transpose()
                    .map_err(|e| format!("drive_replay opponent_cars: {e}"))?;
            } else if let Some(rest) = line.strip_prefix("drive_assists ") {
                let mut assists = Assists::parse(rest.trim())?;
                // Builds before F333 drove the player at damage gain 1.0.
                if !rest.contains("damage=") {
                    assists.damage = grid_world::mechanical_damage::Damage::Normal;
                }
                log.assists = Some(assists);
            } else if line.starts_with("drive_opponents enabled=true") {
                log.opponents = field(line, "count")
                    .and_then(|v| v.parse().ok())
                    .ok_or("drive_opponents without count")?;
            } else if line.starts_with("drive_body_geometry enabled=true") {
                log.body_contacts = true;
            } else if line.starts_with("drive_body_events enabled=true") {
                log.body_events = true;
            } else if line.starts_with("drive_deformation enabled=true") {
                log.deformation = true;
            } else if line.starts_with("drive_ai_difficulty ") {
                if let Some(cars) = field(line, "cars").filter(|cars| !cars.is_empty()) {
                    log.difficulties = cars
                        .split(',')
                        .map(str::parse)
                        .collect::<Result<_, _>>()
                        .map_err(|_| "bad AI difficulties")?;
                }
            } else if line.starts_with("drive_ai_special_drivers ") {
                let value = |name| field(line, name).unwrap_or_default();
                log.specials = crate::ai_teams::Specials::parse(value("cars"), value("team_mate"))
                    .ok_or("bad special drivers")?;
            } else if line.starts_with("drive_ai_characteristics ") {
                log.characteristics = true;
                if let Some(ids) = field(line, "ids") {
                    log.drivers = ids
                        .split(',')
                        .map(|id| id.parse().map(|id: i32| (id > 0).then_some(id)))
                        .collect::<Result<_, _>>()
                        .map_err(|_| "bad driver ids")?;
                }
            } else if line.starts_with("drive_lap_timing enabled=false reason=progress-ignored") {
                log.freestyle = true;
            } else if line.starts_with("drive_trial_event version=1 type=countdown")
                && log.laps.is_none()
                && let Some(laps) = field(line, "laps")
            {
                log.laps = Some(laps.parse().map_err(|_| "bad trial laps")?);
            } else if let Some(i) = line.find("driving paused: ") {
                pending_failure = Some(line[i + "driving paused: ".len()..].to_string());
            } else if line.starts_with("drive_input version=1") {
                let tick: u64 = field(line, "tick")
                    .and_then(|v| v.parse().ok())
                    .ok_or("drive_input without tick")?;
                let c = controls_of(line).ok_or("drive_input without controls")?;
                let shift = parse_shift(field(line, "shift").unwrap_or("-"))?;
                current.inputs.push((tick, c, shift));
            } else if line.starts_with("drive_menu_reset version=2") {
                if field(line, "accepted") == Some("true") {
                    let tick = field(line, "tick").and_then(|v| v.parse().ok());
                    current.places.push(tick.ok_or("drive_menu_reset without tick")?);
                }
            } else if line.starts_with("drive_sample version=1") {
                let event = field(line, "event").unwrap_or("");
                let seg: u64 = field(line, "segment")
                    .and_then(|v| v.parse().ok())
                    .ok_or("drive_sample without segment")?;
                let tick: u64 = field(line, "tick")
                    .and_then(|v| v.parse().ok())
                    .ok_or("drive_sample without tick")?;
                if seg != segment {
                    // A reset sample always precedes a new segment; be robust anyway.
                    if !current.inputs.is_empty() || current.ticks > 0 {
                        finish(&mut log, &mut current, "segment-change");
                    }
                    segment = seg;
                }
                let c = controls_of(line).ok_or("drive_sample without controls")?;
                match event {
                    "tick" => {
                        current.ticks = current.ticks.max(tick);
                        if !log.explicit_inputs
                            && current.inputs.last().is_none_or(|last| last.1 != c)
                        {
                            current.inputs.push((tick, c, None));
                        }
                        if let Some(pose) = bracket(line, "pose") {
                            let values: Vec<f32> = pose
                                .split(',')
                                .filter_map(|v| v.trim().parse().ok())
                                .collect();
                            if let Ok(pose) = <[f32; 16]>::try_from(values) {
                                current.poses.push((tick, pose));
                            }
                        }
                    }
                    "failure" => {
                        current.ticks = tick;
                        if !log.explicit_inputs
                            && current.inputs.last().is_none_or(|last| last.1 != c)
                        {
                            current.inputs.push((tick + 1, c, None));
                        }
                        current.failure = Some(
                            pending_failure
                                .take()
                                .unwrap_or_else(|| "unknown failure".into()),
                        );
                    }
                    "reset" => {
                        current.ticks = tick;
                        finish(&mut log, &mut current, "reset");
                        segment += 1;
                    }
                    "exit" => {
                        current.ticks = tick;
                        finish(&mut log, &mut current, "exit");
                    }
                    _ => {}
                }
            }
        }
        if !current.inputs.is_empty() || current.ticks > 0 || current.failure.is_some() {
            finish(&mut log, &mut current, "end-of-log");
        }
        if log.segments.is_empty() {
            return Err("no drive_sample or drive_input lines: not a grid-app --drive log".into());
        }
        Ok(log)
    }

    /// The scenario the app ran (grid position defaults to the race
    /// launcher's back of the grid when the log predates `drive_replay`).
    pub fn scenario(&self, grid_position: Option<usize>, route: Option<&str>) -> Scenario {
        let cars = self.opponents + 1;
        Scenario {
            seed: 0,
            profile: Profile::Quick,
            route: route
                .map(str::to_string)
                .or_else(|| self.route.clone())
                .unwrap_or_else(|| DONINGTON.into()),
            cars,
            grid_position: grid_position.or(self.grid_position).unwrap_or(cars),
            assists: self.assists.unwrap_or_default(),
            body_contacts: self.body_contacts,
            props: self.body_contacts,
            body_events: self.body_events,
            deformation: self.deformation,
            characteristics: self.characteristics,
            laps: self.laps,
            ticks: self.segments.iter().map(|s| s.ticks + 1).sum(),
            reset_rate: 0.,
            place_rate: 0.,
            chaos: None,
            car: self.car.clone().unwrap_or_default(),
            opponent_cars: self.opponent_cars.clone().unwrap_or_default(),
            freestyle: self.freestyle,
        }
    }

    /// The input steps of every segment, resets in between. A segment that
    /// ended in a failure includes the failing tick.
    pub fn steps(&self) -> Vec<Step> {
        let mut steps = Vec::new();
        for (k, segment) in self.segments.iter().enumerate() {
            if k > 0 {
                steps.push(Step::Reset);
            }
            let end = segment.ticks + u64::from(segment.failure.is_some());
            let mut next = 0;
            let mut controls = Controls::default();
            for tick in 1..=end {
                if segment.places.contains(&(tick - 1)) {
                    steps.push(Step::Place);
                }
                let mut shift = None;
                while next < segment.inputs.len() && segment.inputs[next].0 <= tick {
                    controls = segment.inputs[next].1;
                    if segment.inputs[next].0 == tick {
                        shift = shift.or(segment.inputs[next].2);
                    }
                    next += 1;
                }
                steps.push(Step::Tick(controls, shift));
            }
        }
        steps
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    /// The private tables from the GRID_* variables the ignored tests name.
    fn env_private() -> Private {
        let read = |name| grid_formats::game_fs::read(std::env::var_os(name).unwrap()).unwrap();
        Private {
            table: Some(read("GRID_CONTACT_DIRECTIONS")),
            events: Some(crate::body_impact_parameters::read(&read("GRID_BODY_EVENT_PARAMETERS")).unwrap()),
            deformation: Some(crate::deformation_parameters::read(&read("GRID_DEFORMATION_PARAMETERS")).unwrap()),
            // Optional: the pre-push gate unsets it for tests.
            characteristics: std::env::var_os("GRID_AI_CHARACTERISTICS")
                .map(|p| {
                    let text = grid_formats::game_fs::read(p).unwrap();
                    crate::ai_driver::read_characteristics(&String::from_utf8(text).unwrap()).unwrap()
                })
                .unwrap_or_default(),
            ..Default::default()
        }
    }

    /// L31 of LEFTOVER_AUDIT_2026-12-02: the Freestyle layout (Yokohama
    /// route_3) has no AI waypoints, so a one-car soak failed to start with
    /// "AI waypoint absent". A run without opponents needs no AI data, and
    /// chaos leaves out the autopilot mode when the route has none.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS / GRID_BODY_EVENT_PARAMETERS / GRID_DEFORMATION_PARAMETERS"]
    fn freestyle_layout_soaks_without_ai_waypoints() {
        std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn(|| {
                let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
                let root = Path::new(&root);
                let private = env_private();
                let mut scenario = Scenario::generate(1, Profile::Quick, private.available(), 1);
                scenario.route = "tracks/japan/yokohama_docks/route_3".into();
                scenario.cars = 1;
                scenario.grid_position = 1;
                scenario.freestyle = true;
                scenario.characteristics = !private.characteristics.is_empty();
                scenario.opponent_cars.clear();
                let mut session = Session::new(root, &scenario, &private).unwrap();
                assert!(session.ai.is_none(), "route_3 grew AI data: test the autopilot path instead");
                let mut chaos = Chaos::new(scenario.seed, &session).unwrap();
                while session.total_ticks < 2000 {
                    let decision = chaos.decide(&session);
                    assert!(decision.mode != Mode::Autopilot, "autopilot picked without AI data");
                    match decision.step {
                        Step::Reset => {
                            session.reset();
                            chaos.on_reset();
                        }
                        Step::Place => session.place(),
                        Step::Tick(controls, shift) => session.step(controls, shift).unwrap(),
                    }
                }
            })
            .unwrap()
            .join()
            .unwrap();
    }

    /// The drift areas (Yokohama route_3 to route_6) as the Custom Race and
    /// Freestyle use them (backlog row 56): drift cars and others start there,
    /// a slide at speed scores (`drift.xml` counts one from 50 mph and 15
    /// degrees), and the Custom Race's reset puts the car back on its start
    /// place, at rest and on its wheels.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS / GRID_BODY_EVENT_PARAMETERS / GRID_DEFORMATION_PARAMETERS"]
    fn drift_areas_score_and_put_the_car_back() {
        std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn(|| {
                let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
                let root = Path::new(&root);
                let private = env_private();
                // As the app sets a Freestyle run up (grid-app drift_event.rs).
                let settings = crate::drift::Settings {
                    ignore_progress: true,
                    ..crate::drift::Settings::load(root).unwrap()
                };
                // Routes 5 and 6 have a wall to the left of the start place, and
                // route 6 one ahead: a slide ends there before it scores much.
                for (route, car, side, points) in
                    [(3, "ccx", -1., 100), (4, "s15", -1., 100), (5, "cor", 1., 100), (6, "s15", 1., 0)]
                {
                    let mut scenario = Scenario::generate(1, Profile::Quick, private.available(), 1);
                    scenario.route = format!("tracks/japan/yokohama_docks/route_{route}");
                    scenario.cars = 1;
                    scenario.grid_position = 1;
                    scenario.freestyle = true;
                    scenario.laps = None;
                    scenario.car = Car::new(car).unwrap();
                    scenario.assists = Assists::default();
                    scenario.opponent_cars.clear();
                    let speed = |s: &Session| {
                        let v = s.runtime.velocity();
                        (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
                    };
                    // At rest until the car has settled on its springs (else
                    // millimetres decide how it launches), straight on up to 52
                    // mph, a pull of the handbrake for `pull` ticks, then on the
                    // throttle to that side.
                    let drive = |pull: i32| {
                        let mut session = Session::new(root, &scenario, &private).unwrap();
                        let start = session.runtime.pose();
                        let mut entry = crate::drift::Entry::new(false, None, true);
                        let mut sliding = 0;
                        for _ in 0..40 {
                            session.step(Controls::default(), None).unwrap();
                        }
                        for _ in 0..800 {
                            if sliding > 0 || speed(&session) > 23.5 {
                                sliding += 1;
                            }
                            let controls = if sliding == 0 {
                                Controls { throttle: 1., ..Default::default() }
                            } else if sliding <= pull {
                                Controls { throttle: 0.3, steering: side, handbrake: true, ..Default::default() }
                            } else {
                                Controls { throttle: 1., steering: side * 0.3, ..Default::default() }
                            };
                            session.step(controls, None).unwrap();
                            let sample = crate::drift::Sample::of(&session.runtime, 0., 0, 1, 0.);
                            entry.update(&settings, &[], &sample, DELTA);
                        }
                        println!("route_{route} {car}: score {} with a pull of {pull} ticks", entry.score());
                        (session, start, entry.score())
                    };
                    // Several pulls, because chance decides whether one exact pull
                    // becomes a slide: of nine pulls (21 to 29 ticks) five to nine
                    // scored over the area's limit.
                    // The test fails when none of the three pulls scores over the
                    // area's limit: 100 points, on route 6 any point at all.
                    let (mut session, start, _) = [25, 27, 29]
                        .into_iter()
                        .map(drive)
                        .find(|(.., score)| *score > points)
                        .unwrap_or_else(|| panic!("route_{route} {car}: no slide at speed scores over {points}"));

                    session.reset_line = ResetLine::start_place(root, &Route::new(&scenario.route).unwrap()).unwrap();
                    let before = session.auto_resets;
                    let placed = session.auto_reset.placements;
                    session.place();
                    for _ in 0..600 {
                        session.step(Controls::default(), None).unwrap();
                    }
                    assert_eq!(
                        (session.auto_resets, session.auto_reset.placements),
                        (before + 1, placed + 1),
                        "route_{route} {car}: one reset"
                    );
                    let p = session.runtime.pose();
                    let at = start;
                    let off = ((p[12] - at[12]).powi(2) + (p[14] - at[14]).powi(2)).sqrt();
                    println!("  back {off:.2} m from the start, up {:.3}, speed {:.2}", p[5], speed(&session));
                    assert!(off < 4. && p[5] > 0.95 && speed(&session) < 1., "route_{route} {car}: not put back");
                    assert!(p[8] * at[8] + p[10] * at[10] > 0.95, "route_{route} {car}: facing the wrong way");
                }
            })
            .unwrap()
            .join()
            .unwrap();
    }

    /// Owner report 2026-11-30 (F1017): AI Silvias retired on the grid of a
    /// Yokohama race ("suspension/grip wrapper exceeds finite range"). The
    /// countdown hold revs the AI at full throttle in first gear from tick 1,
    /// when +1648 is still the exact zero of placement; the drift cars' equal
    /// zero low-speed bounds made the grip amount 0/0. Each drift model's field
    /// starts on a Yokohama race layout, a Long Beach race and a Long Beach
    /// Drift GP layout (two cars) without a retirement or world error.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS / GRID_BODY_EVENT_PARAMETERS / GRID_DEFORMATION_PARAMETERS (GRID_AI_CHARACTERISTICS optional)"]
    fn drift_fields_start_without_retiring_on_the_grid() {
        std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn(|| {
                let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
                let root = Path::new(&root);
                let private = env_private();
                let layouts = [
                    (crate::route::YOKOHAMA, 12),
                    (crate::route::LONG_BEACH, 12),
                    ("tracks/usa/long_beach/route_1", 2),
                ];
                for stem in ["cor", "imp", "mop", "gto", "soa", "s15", "rx7"] {
                    for (route, cars) in layouts {
                        let mut scenario = Scenario::generate(1, Profile::Quick, private.available(), cars);
                        scenario.route = route.into();
                        scenario.cars = cars;
                        scenario.grid_position = scenario.grid_position.min(cars);
                        scenario.characteristics = !private.characteristics.is_empty();
                        scenario.laps = Some(3);
                        scenario.car = Car::new(stem).unwrap();
                        scenario.opponent_cars.clear();
                        let mut session = Session::new(root, &scenario, &private).unwrap();
                        let held = Controls { throttle: 1., ..Default::default() };
                        for tick in 1..=30 {
                            let step = session.step(held, None);
                            assert!(step.is_ok(), "{stem} {route} tick {tick}: {step:?}");
                            if let Some((Kind::Retired, message)) = session.check() {
                                panic!("{stem} {route} tick {tick}: {message}");
                            }
                        }
                    }
                }
            })
            .unwrap()
            .join()
            .unwrap();
    }

    #[test]
    fn support_needs_a_near_contact_pushing_up() {
        let centre = [590., 21.3, 12.];
        // The road under it (body is the first side, normal up).
        assert!(supported([(true, [0., 1., 0.], [590., 21., 12.])], centre));
        // A car on top of it pushes the car up: down on the body (second side).
        assert!(!supported([(false, [0., 1., 0.], [590., 21.6, 12.])], centre));
        // The body on top of a car: the car is pushed down, the body up.
        assert!(supported([(false, [0., -1., 0.], [590., 21., 12.])], centre));
        // A wall beside it, and a stale road record 25 m above.
        assert!(!supported([(true, [-0.38, 0., -0.93], [590.3, 21.3, 12.])], centre));
        assert!(!supported([(true, [0., 1., 0.], [587., 21., 12.])], [600., -3., 11.]));
        // Contacts read back from the world list.
        use grid_world::contact_groups::EMPTY_CONTACT;
        let mut c = EMPTY_CONTACT;
        c[1] = 14;
        c[0x64 / 4] = 1f32.to_bits();
        c[0x50 / 4] = 590f32.to_bits();
        c[0x54 / 4] = 21f32.to_bits();
        c[0x58 / 4] = 12f32.to_bits();
        assert!(supported(contacts_of(&[EMPTY_CONTACT, c], 13), centre));
        assert!(contacts_of(&[c], 12).is_empty());
    }

    /// Quick seed 15 (F585 trajectories): the player's lost wheel 13 rolls
    /// off Istanbul Park's road chunks at about (590, 12) and fails at
    /// (604, 10), where road lies 24 m above it.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn no_road_at_tells_the_fall_start_from_the_failure_point() {
        let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
        let route = crate::route::Route::new("tracks/europe/istanbul_park/route_0").unwrap();
        let bytes = grid_formats::game_fs::read(std::path::Path::new(&root).join(route.file("track.jpk"))).unwrap();
        let track = crate::track::Track::read(&bytes).unwrap();
        assert!(no_road_at(&track, [590.0, 11.95]));
        assert!(!no_road_at(&track, [604.14, 10.21]));
    }

    #[test]
    fn touching_takes_any_near_contact() {
        let centre = [590., 21.3, 12.];
        assert!(touching(&[(true, [-0.38, 0., -0.93], [590.3, 21.3, 12.])], centre));
        assert!(touching(&[(false, [0., 1., 0.], [590., 21.6, 12.])], centre));
        assert!(!touching(&[(true, [0., 1., 0.], [587., 21., 12.])], [600., -3., 11.]));
        assert!(!touching(&[], centre));
    }

    /// Quick seed 15 on F606: piece 19 flies from (569.2, 16.4), beside the road at (572.9, 12.9),
    /// over a pocket of Istanbul with no packed triangle at all (586.7, -0.1
    /// to 620.7, -31.5) to the boundary sheet at (628.9, -38.8).
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn hole_on_path_finds_the_pocket_a_piece_flew_over() {
        let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
        let route = crate::route::Route::new("tracks/europe/istanbul_park/route_0").unwrap();
        let bytes = grid_formats::game_fs::read(std::path::Path::new(&root).join(route.file("track.jpk"))).unwrap();
        let track = crate::track::Track::read(&bytes).unwrap();
        assert_eq!(track.triangles_under([572.9, 12.9]), 1);
        assert_eq!(track.triangles_under([600.7, -13.2]), 0);
        let hole = hole_on_path(&track, [572.9, 12.9], [628.9, -38.8]).unwrap();
        assert!(hole[0] > 572.9 && hole[0] <= 587., "{hole:?}");
        assert_eq!(hole_on_path(&track, [572.9, 12.9], [572.9, 12.9]), None);
    }

    /// The edge record counts a body that left the collision ground while
    /// above the road, from its first tick, and never one that went below
    /// the road over road triangles first (row 445).
    #[test]
    fn piece_history_counts_leaving_over_the_edge_not_going_through_the_road() {
        // Spawned in the air over road, flies over the edge: counted where
        // it crossed, even though it drifts back under the road while falling.
        let mut h = PieceHistory::default();
        h.observe_ground(false, [0., 0.], 15.8, Some(14.8));
        h.observe_ground(false, [0., -1.], 15.2, Some(14.6));
        h.observe_ground(false, [0., -1.2], 15.1, None);
        h.observe_ground(false, [0., -1.1], -19., Some(14.6));
        assert_eq!(h.left_ground_xz, Some([0., -1.2]));
        // Spawned or wedged with road triangles beneath, goes below that
        // road, then drifts off the edge under it: never counted.
        let mut h = PieceHistory::default();
        h.observe_ground(false, [0., 0.], 14.9, Some(14.8));
        h.observe_ground(false, [0., 0.], 14.5, Some(14.8));
        h.observe_ground(false, [0., -1.2], 10., None);
        assert_eq!((h.below_road, h.left_ground_xz), (true, None));
        // Spawned with its centre under the road: never counted.
        let mut h = PieceHistory::default();
        h.observe_ground(false, [0., 0.], 14.6, Some(14.8));
        h.observe_ground(false, [0., -1.2], 14., None);
        assert_eq!(h.left_ground_xz, None);
        // A support above the road starts the record again; a support below
        // the road does not clear it.
        h.observe_ground(true, [0., 0.], 15., Some(14.8));
        assert_eq!((h.below_road, h.left_ground_xz), (false, None));
        h.observe_ground(true, [0., 0.], 14., Some(14.8));
        h.observe_ground(false, [0., -1.2], 13., None);
        assert_eq!((h.below_road, h.left_ground_xz), (true, None));
    }

    /// The flight record still starts only at a support.
    #[test]
    fn piece_history_flight_starts_at_a_support() {
        let mut h = PieceHistory::default();
        h.observe(false, false, [1., 2.]);
        assert_eq!((h.launch_xz, h.flown), (None, false));
        h.observe(true, true, [1., 2.]);
        h.observe(false, true, [1.5, 2.]);
        h.observe(false, false, [2., 2.]);
        h.observe(false, true, [4., 2.]);
        h.observe(false, true, [5., 2.]);
        assert_eq!((h.launch_xz, h.flown, h.touched_xz), (Some([1.5, 2.]), true, Some([4., 2.])));
    }

    /// Quick seed 15 on Istanbul Park route 0 (row 445): break piece 160
    /// spawns 1 m above the road at (721.89, -173.74), crosses the mesh edge
    /// near z -175.15 at (722.39, -175.24), and falls 34 m while drifting
    /// back to (722.32, -175.13), where road lies over it.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn road_top_sees_the_edge_piece_160_crossed() {
        let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
        let route = crate::route::Route::new("tracks/europe/istanbul_park/route_0").unwrap();
        let bytes = grid_formats::game_fs::read(std::path::Path::new(&root).join(route.file("track.jpk"))).unwrap();
        let track = crate::track::Track::read(&bytes).unwrap();
        let spawn = road_top(&track, [721.891, -173.738]).unwrap();
        assert!((spawn - 14.77).abs() < 0.05 && spawn < 15.803, "{spawn}");
        assert_eq!(road_top(&track, [722.39, -175.235]), None);
        assert!(road_top(&track, [722.32, -175.128]).is_some());
        let mut h = PieceHistory::default();
        for (xz, y) in [([721.891, -173.738], 15.803), ([722.344, -175.109], 15.332), ([722.39, -175.235], 15.157), ([722.32, -175.128], -19.629)] {
            h.observe_ground(false, xz, y, road_top(&track, xz));
        }
        assert_eq!(h.left_ground_xz, Some([722.39, -175.235]));
    }

    #[test]
    fn rng_is_reproducible_and_in_range() {
        let mut a = Rng::new(7);
        let mut b = Rng::new(7);
        for _ in 0..1000 {
            let (x, y) = (a.unit(), b.unit());
            assert_eq!(x.to_bits(), y.to_bits());
            assert!((0. ..1.).contains(&x));
        }
        assert_ne!(Rng::new(1).next_u64(), Rng::new(2).next_u64());
    }

    #[test]
    fn scenarios_round_trip_through_the_header() {
        let available = Available {
            events: true,
            deformation: true,
            characteristics: true,
        };
        for seed in 1..200 {
            for profile in [Profile::Quick, Profile::Long] {
                let s = Scenario::generate(seed, profile, available, 12);
                assert_eq!(Scenario::parse(&s.header()).unwrap(), s, "{}", s.header());
                assert!((1..=s.cars).contains(&s.grid_position));
                assert!((1..=12).contains(&s.cars));
            }
        }
        assert_eq!(Scenario::generate(1, Profile::Quick, available, 12).cars, 12);
    }

    #[test]
    fn long_runs_mix_models_and_four_quick_seeds_race_every_car() {
        let available = Available {
            events: true,
            deformation: true,
            characteristics: true,
        };
        let mixed = (1..200)
            .map(|seed| Scenario::generate(seed, Profile::Long, available, 12))
            .filter(|s| s.field_models().iter().collect::<BTreeSet<_>>().len() > 1)
            .count();
        assert!((60..140).contains(&mixed), "{mixed}");
        let all: BTreeSet<Car> = crate::car::ALL.iter().map(|c| Car::new(c).unwrap()).collect();
        let raced: BTreeSet<Car> = (1..200)
            .flat_map(|seed| Scenario::generate(seed, Profile::Long, available, 12).field_models())
            .collect();
        assert_eq!(raced, all);
        let fixed: BTreeSet<Car> = (MODEL_SEEDS.iter())
            .flat_map(|&seed| {
                let s = Scenario::generate(seed, Profile::Quick, available, 12);
                assert_eq!((s.cars, s.field_models().iter().collect::<BTreeSet<_>>().len()), (12, 12), "{seed}");
                assert_eq!(Scenario::parse(&s.header()).unwrap(), s);
                s.field_models()
            })
            .collect();
        assert_eq!(fixed, all);
        for seed in (QUICK_SEEDS.0..=QUICK_SEEDS.1).filter(|s| !MODEL_SEEDS.contains(s)) {
            let s = Scenario::generate(seed, Profile::Quick, available, 12);
            assert!(s.field_models().iter().all(Car::is_default));
            assert!(!s.header().contains("car="));
        }
        let mut s = Scenario::generate(1, Profile::Quick, available, 12);
        s.car = Car::new("bmw").unwrap();
        s.cars = 4;
        let stems = |s: &Scenario| s.field_models().iter().map(|c| c.to_string()).collect::<Vec<_>>();
        assert_eq!(stems(&s), ["bmw"; 4]);
        s.opponent_cars = Car::list("lac,bmw").unwrap();
        assert_eq!(stems(&s), ["bmw", "lac", "bmw", "lac"]);
        assert!(s.header().ends_with(" car=bmw opponent_cars=lac,bmw"));
        assert_eq!(Scenario::parse(&s.header()).unwrap(), s);
    }

    #[test]
    fn new_circuits_join_without_moving_the_earlier_seeds() {
        let available = Available {
            events: true,
            deformation: true,
            characteristics: true,
        };
        let quick = |seed| Scenario::generate(seed, Profile::Quick, available, 12);
        // F326 assignment of quick seeds 1..=12.
        for seed in 1..=12 {
            let route = if seed % 4 >= 2 { NURBURGRING } else { DONINGTON };
            assert_eq!(quick(seed).route, route, "{seed}");
        }
        let istanbul: Vec<_> = (13..=16).map(quick).collect();
        assert!(istanbul.iter().all(|s| s.route == ISTANBUL_PARK));
        assert_eq!(istanbul.iter().map(|s| s.cars).collect::<Vec<_>>(), [2, 12, 9, 4]);
        assert_eq!(QUICK_SEEDS, (1, 24));
        let long_beach: Vec<_> = (17..=20).map(quick).collect();
        assert!(long_beach.iter().all(|s| s.route == LONG_BEACH));
        assert_eq!(
            long_beach.iter().map(|s| s.cars).collect::<Vec<_>>(),
            [12, 1, 12, 6]
        );
        let jarama: Vec<_> = (21..=24).map(quick).collect();
        assert!(jarama.iter().all(|s| s.route == JARAMA));
        assert_eq!(
            jarama.iter().map(|s| s.cars).collect::<Vec<_>>(),
            [2, 12, 9, 4]
        );
        let derby: Vec<_> = (33..=36).map(quick).collect();
        assert_eq!(
            derby.iter().map(|s| (s.route.as_str(), s.cars)).collect::<Vec<_>>(),
            [
                (DETROIT_STADIUM, 12),
                (DETROIT_STADIUM_SHORT, 12),
                (DETROIT_STADIUM, 6),
                (DETROIT_STADIUM_SHORT, 12)
            ]
        );
        assert!(derby.iter().all(|s| s.car.stem() == "stk"));
        let haruna: Vec<_> = (29..=32).map(quick).collect();
        assert!(haruna.iter().all(|s| s.route == HARUNA));
        assert_eq!(haruna.iter().map(|s| s.cars).collect::<Vec<_>>(), [1, 2, 1, 2]);
        for (seeds, route, cars) in [
            (37..=40, SPA, [2, 12, 9, 4]),
            (41..=44, MILAN, [12, 1, 12, 6]),
            (45..=48, SHIBUYA, [2, 12, 9, 4]),
            (49..=52, SAN_FRANCISCO, [12, 1, 12, 6]),
        ] {
            let s: Vec<_> = seeds.map(quick).collect();
            assert!(s.iter().all(|s| s.route == route), "{route}");
            assert_eq!(s.iter().map(|s| s.cars).collect::<Vec<_>>(), cars, "{route}");
            assert!(s.iter().all(|s| s.car.stem() == "lac"), "{route}");
        }
        let yokohama: Vec<_> = (25..=28).map(quick).collect();
        assert!(yokohama.iter().all(|s| s.route == YOKOHAMA));
        assert_eq!(
            yokohama.iter().map(|s| s.cars).collect::<Vec<_>>(),
            [12, 1, 12, 6]
        );
        let le_mans: Vec<_> = (53..=56).map(quick).collect();
        assert!(le_mans.iter().all(|s| s.route == LE_MANS));
        assert_eq!(
            le_mans.iter().map(|s| s.cars).collect::<Vec<_>>(),
            [2, 12, 9, 4]
        );
        // Long runs: about a seventh each on Istanbul Park (a third, less the later
        // moves), Long Beach (a quarter, less the later moves), Jarama (a fifth,
        // less Yokohama's), Yokohama and Spa (a seventh), Milan, Shibuya, San
        // Francisco and Circuit de la Sarthe (an eleventh), from their own
        // streams, so the other fields of a seed keep their F326 draws.
        let on = |route: &str| {
            (1001..1401)
                .filter(|&seed| Scenario::generate(seed, Profile::Long, available, 12).route == route)
                .count()
        };
        for route in [ISTANBUL_PARK, LONG_BEACH, JARAMA, YOKOHAMA, SPA] {
            assert!((25..95).contains(&on(route)), "{route} {}", on(route));
        }
        for route in [MILAN, SHIBUYA, SAN_FRANCISCO, LE_MANS] {
            assert!((25..70).contains(&on(route)), "{route} {}", on(route));
        }
    }

    #[test]
    fn app_logs_name_a_mixed_field() {
        let parsed = AppLog::parse(
            "drive_replay version=1 route=tracks/europe/donington/route_0 opponents=3 grid_position=2 car=bmw opponent_cars=lac,bmw\n\
             drive_opponents enabled=true count=3 world=shared\n\
             drive_sample version=1 event=tick segment=0 tick=1 seconds=0.016 wall_seconds=1 throttle=0 brake=0 steering=0 handbrake=true gear=1\n",
        )
        .unwrap();
        let s = parsed.scenario(None, None);
        assert_eq!(s.car, Car::new("bmw").unwrap());
        assert_eq!(s.opponent_cars, Car::list("lac,bmw").unwrap());
        assert_eq!(s.grid_position, 2);
        let default = AppLog::parse(
            "drive_replay version=1 route=r opponents=0 grid_position=1\ndrive_sample version=1 event=tick segment=0 tick=1 seconds=0.016 wall_seconds=1 throttle=0 brake=0 steering=0 handbrake=true gear=1\n",
        )
        .unwrap()
        .scenario(None, None);
        assert!(default.car.is_default() && default.opponent_cars.is_empty());
    }

    #[test]
    fn steps_round_trip_exactly() {
        let steps = [
            Step::Tick(
                Controls {
                    throttle: 0.1 + 0.2,
                    brake: 1.,
                    steering: -0.333_333_34,
                    handbrake: true,
                },
                Some(Shift::Gear(-1)),
            ),
            Step::Tick(Controls::default(), Some(Shift::Up)),
            Step::Reset,
            Step::Place,
        ];
        for s in steps {
            assert_eq!(Step::parse(&s.line("note")).unwrap(), s);
        }
    }

    #[test]
    fn failures_group_without_numbers() {
        assert_eq!(
            group_key(Kind::Panic, "index out of bounds: the len is 16 but the index is 17"),
            "panic: index out of bounds: the len is # but the index is #"
        );
        assert_eq!(
            group_key(Kind::Speed, "car faster than 1.5 m/s"),
            "implausible-speed: car faster than # m/s"
        );
    }

    #[test]
    fn app_logs_rebuild_inputs_resets_and_failures() {
        let log = "\
drive_assists tcs=on,stability=off,braking=on,gearbox=manual,input=keyboard
drive_body_geometry enabled=true pool=20
drive_opponents enabled=true count=11 world=shared
drive_trial_event version=1 type=countdown laps=3 mode=deformation persistent=false
drive_sample version=1 event=tick segment=0 tick=1 seconds=0.016 wall_seconds=1 throttle=0 brake=0 steering=0 handbrake=true gear=1 wheel_hits=4 pose=[1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 5.0, 6.0, 7.0, 1.0] velocity=[0.0, 0.0, 0.0, 0.0]
drive_sample version=1 event=tick segment=0 tick=3 seconds=0.048 wall_seconds=1 throttle=1 brake=0 steering=0 handbrake=true gear=1
drive_menu_reset version=2 segment=0 tick=3 accepted=true
drive_menu_reset version=2 segment=0 tick=3 accepted=false
drive_sample version=1 event=reset segment=0 tick=4 seconds=0.064 wall_seconds=1 throttle=1 brake=0 steering=0 handbrake=true gear=1
drive_sample version=1 event=tick segment=1 tick=1 seconds=0.016 wall_seconds=1 throttle=0 brake=0 steering=-1 handbrake=false gear=1
\x1b[31mERROR\x1b[0m grid_app: driving paused: tick 3: invalid contact-group counts or selector; R resets
drive_sample version=1 event=failure segment=1 tick=2 seconds=0.032 wall_seconds=1 throttle=0 brake=1 steering=-1 handbrake=false gear=1
";
        let parsed = AppLog::parse(log).unwrap();
        assert_eq!(parsed.opponents, 11);
        assert_eq!(parsed.laps, Some(3));
        assert_eq!(parsed.segments.len(), 2);
        assert_eq!(parsed.segments[0].ticks, 4);
        assert_eq!(parsed.segments[0].poses[0].1[12], 5.);
        assert_eq!(
            parsed.segments[1].failure.as_deref(),
            Some("tick 3: invalid contact-group counts or selector; R resets")
        );
        let s = parsed.scenario(None, None);
        assert_eq!((s.cars, s.grid_position), (12, 12));
        assert_eq!(s.assists.transmission, Transmission::Manual);
        let throttle: Vec<f32> = parsed
            .steps()
            .iter()
            .map(|s| match s {
                Step::Tick(c, _) => c.throttle + c.brake * 10.,
                Step::Reset => -1.,
                Step::Place => -2.,
            })
            .collect();
        // Segment 0: ticks 1-2 idle, 3-4 throttle with a Reset Vehicle between;
        // reset; segment 1: tick 1-2 steer only, failing tick 3 brakes.
        assert_eq!(throttle, [0., 0., 1., -2., 1., -1., 0., 0., 10.]);
    }

    #[test]
    fn explicit_input_lines_carry_shifts() {
        let log = "\
drive_ai_difficulty version=1 ratio=0.606 event=0.556 cars=0.556,0.806
drive_ai_characteristics drivers=1 source=database ids=35,0
drive_ai_special_drivers cars=2 team_mate=1
drive_input version=1 segment=0 tick=1 throttle=1 brake=0 steering=0 handbrake=false shift=up hold=0
drive_input version=1 segment=0 tick=3 throttle=0.5 brake=0 steering=0.25 handbrake=false shift=- hold=0
drive_sample version=1 event=tick segment=0 tick=2 seconds=0.032 wall_seconds=1 throttle=1 brake=0 steering=0 handbrake=false gear=2
drive_sample version=1 event=exit segment=0 tick=3 seconds=0.048 wall_seconds=1 throttle=0.5 brake=0 steering=0.25 handbrake=false gear=2
";
        let parsed = AppLog::parse(log).unwrap();
        assert!(parsed.explicit_inputs && parsed.characteristics);
        assert_eq!(parsed.drivers, [Some(35), None]);
        assert_eq!(parsed.difficulties, [0.556, 0.806]);
        assert_eq!(parsed.specials, crate::ai_teams::Specials::of_cars(&[2], Some(1)));
        assert_eq!(
            parsed.steps(),
            [
                Step::Tick(
                    Controls {
                        throttle: 1.,
                        ..Default::default()
                    },
                    Some(Shift::Up)
                ),
                Step::Tick(
                    Controls {
                        throttle: 1.,
                        ..Default::default()
                    },
                    None
                ),
                Step::Tick(
                    Controls {
                        throttle: 0.5,
                        steering: 0.25,
                        ..Default::default()
                    },
                    None
                ),
            ]
        );
    }
}
