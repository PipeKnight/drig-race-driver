//! Race manager pacing of the AI field, ported from the original
//! choreographer (`ai/ai_choreographer.xml`, game code 0x401000-0x40C000) and
//! catch-up (`ai/catchup.xml`, 0x90A000-0x917000): per AI car a corner-speed
//! scale A and floor B, an engine torque factor (engine +0xE8), a tyre grip
//! factor (wheel +0x80), the conveyor belt, race-start factors, the off-line
//! grip assist, lapping yield and scripted events (mistakes, tyre blow-outs,
//! engine failures) on cars just ahead of the human player.
//! docs/AI_MISTAKES_PACING_RESEARCH.md §2.6, §4 and
//! docs/AI_CHOREOGRAPHER_CATCHUP_RESEARCH.md (owner's research copy) §2-§3.
//!
//! The manager needs a reference car (the human player). Without one nothing
//! is computed and no vehicle field is written, so AI-only runs are unchanged.
//!
//! Race distance is progress-track metres when [`Field::with_progress`] maps
//! it, as in the original. The conveyor and the `fast_higher_classes` floor
//! follow the cars' Le Mans classes ([`Field::with_classes`], 0x403D80).
//!
//! The choreographer owns its RNG object (ctor 0x407C90 builds it at +0x20
//! through 0x7785E0, which seeds it with the Knuth seeder 0xA68440); every
//! draw goes through it [V, docs/AI_RULES_RE_2026_12.md section 4.5], so the
//! port uses the same generator, [`crate::series::Mt`]. The original seeds it
//! from the clock (0xA6BBF0); the port takes the caller's seed: the game
//! passes the race's fresh base (`ai_seed`, as for the drivers), scripted runs
//! a fixed one, so those are repeatable (owner decision 2026-12-12).
//!
//! The special drivers ([`crate::ai_teams::Specials`]) get their own conveyor
//! slot and the player's hired team mate lets the player past
//! ([`Field::with_teams`]).
//!
//! AUTHORED where not recovered: places are 0-based [I strong].
use crate::ai_driver::{AiDriver, Line, NORMAL_DIFFICULTY};
use grid_formats::{
    ai::{self, EventKind},
    binxml,
};
use std::{fmt, path::Path};

/// Race settings that pace the AI field.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// AI difficulty 0..1 for the parameter mappings (live Normal 0.606).
    pub difficulty: f32,
    /// The difficulty's star level where the ratio alone does not tell it: a
    /// career rank has its own `difficulty.ai_ratio` row per level (rank 4
    /// Basic is 0.575, nearer to rank 2's Normal). `None`: the nearest level.
    pub star: Option<usize>,
    /// catchup.xml `user` config name, `None` = off.
    pub catch_up: Option<String>,
    /// Choreographer manager (conveyor, race-start factors, grip assist,
    /// yield, events).
    pub choreographer: bool,
    /// Choreographer events (mistakes, tyre blow-outs, engine failures).
    pub mistakes: bool,
    /// Cars whose class a route does not list drive on the nearest listed
    /// class's brake lines (AUTHORED, the Custom Race;
    /// `ai_driver::AiData::load_route_nearest`).
    pub nearest_class: bool,
}

/// The Race Day catch-up config of the default difficulty (Normal, star
/// level 1): [`race_day_catch_up`]`(NORMAL_DIFFICULTY, false)`.
pub const DEFAULT_CATCH_UP: &str = "rd_2_star";

/// The catch-up config a Race Day event selects (0x5D5530, game mode 5):
/// `rd_%d_star` with the event's star level + 1, and `_touge` appended for
/// the pro/midnight touge formats (enums 5/6). The star level is that of the
/// AI difficulty (`difficulty.ai_ratio`, [`crate::flashback::star_level`]);
/// Normal is level 1, so `rd_2_star`
/// (docs/AI_CHOREOGRAPHER_PORT.md §1).
pub fn race_day_catch_up(difficulty: f32, touge: bool) -> String {
    race_day_config(crate::flashback::star_level(difficulty), touge)
}

fn race_day_config(level: usize, touge: bool) -> String {
    format!("rd_{}_star{}", level + 1, if touge { "_touge" } else { "" })
}

/// The catch-up config of a career head-to-head (0x5D5530, game mode 0 with
/// the event's `head_to_head`, 0x637930): `gw_%d_star_h2h`. It wins over the
/// `_touge` suffix. Every other career event selects `gw_%d_star[_touge]`,
/// whose configs are the same as `rd_%d_star[_touge]` in the data.
pub fn head_to_head_catch_up(difficulty: f32) -> String {
    head_to_head_config(crate::flashback::star_level(difficulty))
}

fn head_to_head_config(level: usize) -> String {
    format!("gw_{}_star_h2h", level + 1)
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            difficulty: NORMAL_DIFFICULTY,
            star: None,
            catch_up: Some(race_day_catch_up(NORMAL_DIFFICULTY, false)),
            choreographer: true,
            mistakes: true,
            nearest_class: false,
        }
    }
}

impl Settings {
    pub const HELP: &str = "--ai SPEC (or an [ai] section in a settings file): AI race pacing, comma-separated, e.g. difficulty=0.606,catchup=on|touge|h2h|off|rd_2_star,choreographer=on|off,mistakes=on|off (default: difficulty 0.606, catch-up on = the Race Day config of the difficulty's star level, rd_2_star at Normal; touge = its _touge variant; h2h = the career head-to-head config; choreographer and mistakes on).";

    /// `key=value` items separated by commas or new lines; `#` comments.
    pub fn parse(spec: &str) -> Result<Self, String> {
        let mut out = Self::default();
        // `on`, `touge` and `h2h` follow the final difficulty.
        let mut auto: Option<fn(usize) -> String> = Some(|level| race_day_config(level, false));
        for item in spec
            .lines()
            .map(|l| {
                // `key = value` (settings file) as well as `key=value`.
                let l = l.split('#').next().unwrap_or("");
                l.split('=').map(str::trim).collect::<Vec<_>>().join("=")
            })
            .collect::<Vec<_>>()
            .iter()
            .flat_map(|l| l.split(|c: char| c == ',' || c.is_whitespace()))
            .filter(|i| !i.is_empty())
        {
            let (key, value) = item
                .split_once('=')
                .ok_or(format!("AI setting {item:?} needs key=value"))?;
            let (key, value) = (key.trim(), value.trim());
            let on = || match value {
                "on" | "true" | "1" => Ok(true),
                "off" | "false" | "0" => Ok(false),
                _ => Err(format!("AI setting {key} must be on or off")),
            };
            match key {
                "difficulty" => {
                    out.difficulty = match value {
                        "normal" => NORMAL_DIFFICULTY,
                        _ => value
                            .parse()
                            .ok()
                            .filter(|d: &f32| (0. ..=1.).contains(d))
                            .ok_or("AI difficulty must be 0..1 or normal")?,
                    }
                }
                "star" => {
                    out.star = Some(
                        value
                            .parse()
                            .ok()
                            .filter(|s: &usize| *s < crate::flashback::AI_RATIOS.len())
                            .ok_or("AI star must be 0..5")?,
                    )
                }
                "catchup" => {
                    auto = None;
                    out.catch_up = match value {
                        "off" | "none" | "false" | "0" => None,
                        "on" | "true" | "1" => {
                            auto = Some(|level| race_day_config(level, false));
                            None
                        }
                        "touge" => {
                            auto = Some(|level| race_day_config(level, true));
                            None
                        }
                        "h2h" => {
                            auto = Some(head_to_head_config);
                            None
                        }
                        name if !name.is_empty()
                            && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') =>
                        {
                            Some(name.into())
                        }
                        _ => return Err("invalid catch-up config name".into()),
                    }
                }
                "choreographer" => out.choreographer = on()?,
                "mistakes" => out.mistakes = on()?,
                "nearest_class" => out.nearest_class = on()?,
                _ => return Err(format!("unknown AI setting {key}")),
            }
        }
        if let Some(config) = auto {
            out.catch_up = Some(config(out.star_level()));
        }
        Ok(out)
    }

    /// The difficulty's star level 0..5.
    pub fn star_level(&self) -> usize {
        self.star.unwrap_or_else(|| crate::flashback::star_level(self.difficulty))
    }

    /// The ratio whose nearest level is [`Self::star_level`], for the rules
    /// that read the level from a ratio (drift and sector virtual races).
    pub fn level_ratio(&self) -> f32 {
        self.star.map_or(self.difficulty, |s| crate::flashback::AI_RATIOS[s])
    }
}

impl fmt::Display for Settings {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let on = |b: bool| if b { "on" } else { "off" };
        write!(
            f,
            "difficulty={},catchup={},choreographer={},mistakes={}",
            self.difficulty,
            self.catch_up.as_deref().unwrap_or("off"),
            on(self.choreographer),
            on(self.mistakes)
        )?;
        if self.nearest_class {
            f.write_str(",nearest_class=on")?;
        }
        self.star.map_or(Ok(()), |s| write!(f, ",star={s}"))
    }
}

/// The kind of race that picks the race manager's rules besides its format.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Race,
    /// Race mode 6, the career's first race.
    FirstRace,
    /// Race mode 4.
    TestDrive,
    /// The time-limited Le Mans 24 Hours (race vf +0x98), not `le_mans_series`.
    LeMans24,
}

/// The name under which the original looks up a race's set in
/// `ai_choreographer.xml` (0x404F40): the race mode first, then the 24 Hours,
/// then the event's `format` (0xDB39CC; `None` = `single_race`). A single race
/// takes `city` or `circuit` by its track, which share one set.
pub fn rules_name(kind: Kind, format: Option<&str>) -> &str {
    match kind {
        Kind::FirstRace => "first_race",
        Kind::TestDrive => "test_drive",
        Kind::LeMans24 => "le_mans",
        Kind::Race => format.unwrap_or("circuit"),
    }
}

/// Shipped pacing data: the selected catch-up config and one choreographer
/// set ([`rules_name`]).
#[derive(Clone, Debug)]
pub struct Data {
    pub catch_up: Option<ai::CatchUp>,
    pub choreographer: ai::Choreographer,
}

impl Data {
    pub fn load(root: &Path, settings: &Settings) -> Result<Self, Box<dyn std::error::Error>> {
        Self::load_for(root, settings, "circuit")
    }

    /// [`Self::load`] with the choreographer set of `discipline` (e.g.
    /// `drift_battle`: manager on, no conveyor, events or race-start factors).
    pub fn load_for(
        root: &Path,
        settings: &Settings,
        discipline: &str,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let catch_up = match &settings.catch_up {
            Some(user) => {
                let bytes = grid_formats::game_fs::read(root.join("ai/catchup.xml"))?;
                Some(
                    ai::catch_up(&binxml::read(&bytes)?, user)?
                        .ok_or(format!("catchup.xml has no config {user}"))?,
                )
            }
            None => None,
        };
        let bytes = grid_formats::game_fs::read(root.join("ai/ai_choreographer.xml"))?;
        let choreographer = ai::choreographer(&binxml::read(&bytes)?, discipline)?;
        Ok(Self {
            catch_up,
            choreographer,
        })
    }
}

/// Catch-up power of one car (0x90CCE0): `gap` = car ahead of the reference
/// (positive), `distance` its race distance, `max_distance` the useLead-
/// extended maximum. `None` when inactive.
pub fn catch_up_power(
    c: &ai::CatchUp,
    speed: f32,
    distance: f32,
    reference: f32,
    max_distance: f32,
) -> Option<f32> {
    let v2 = speed * speed;
    let slow = v2 <= c.min_speed * c.min_speed || distance <= c.min_race_distance;
    let gap = if c.player_catchup {
        reference - distance
    } else {
        distance - reference
    };
    if c.enabled && !slow && gap > c.min_distance {
        let t = if max_distance == c.min_distance {
            0.
        } else {
            (gap - c.min_distance) / (max_distance - c.min_distance)
        };
        let (a, b) = (c.power_at_min_distance, c.power_at_max_distance);
        return Some((a + (b - a) * t).clamp(a.min(b), a.max(b)));
    }
    let behind = reference - distance;
    if c.reverse_enabled && !slow && behind > c.reverse_min_distance {
        let (x0, x1) = (c.reverse_min_distance, c.reverse_max_distance);
        let (y0, y1) = (
            c.reverse_power_at_min_distance,
            c.reverse_power_at_max_distance,
        );
        let t = if x1 == x0 {
            0.
        } else {
            (behind - x0) / (x1 - x0)
        };
        return Some((y0 + (y1 - y0) * t).clamp(y0.min(y1), y0.max(y1)));
    }
    None
}

/// Catch-up maximum distance with useLeadForMaxDistance (0x911590).
pub fn catch_up_max_distance(c: &ai::CatchUp, leader: f32, reference: f32) -> f32 {
    if c.use_lead_for_max_distance && leader - reference >= c.max_distance {
        leader - reference
    } else {
        c.max_distance
    }
}

/// Engine torque factor clamp (0x98F2D0).
pub fn torque_factor(f: f32) -> f32 {
    f.clamp(0.1, 2.)
}

/// Off-line grip assist and race-start grip factor (0x404C90): `distance`
/// is the car's race distance, `lateral` its front's signed offset from the
/// racing line (positive right) and `curvature` the look-ahead curvature
/// (0x798E90, positive for a bend toward positive offsets). The original
/// takes max_assist_inside when `lateral · curvature >= 0`, the inside of
/// the bend.
pub fn grip_factor(
    m: &ai::Manager,
    speed: f32,
    distance: f32,
    lateral: f32,
    curvature: f32,
) -> f32 {
    if speed <= 10. {
        return 1.;
    }
    if distance < m.race_start_distance[1] {
        return m.race_start_factor[1];
    }
    if curvature.abs() <= m.min_curve_offline {
        return 1.;
    }
    let assist = if lateral * curvature >= 0. {
        m.max_assist_inside
    } else {
        m.max_assist_outside
    };
    let span = m.max_distance_offline - m.min_distance_offline;
    let t = if span == 0. {
        0.
    } else {
        (lateral.abs() - m.min_distance_offline) / span
    };
    1. + (t * assist).clamp(0., assist)
}

/// One car of the field this tick.
pub struct Car<'a> {
    pub position: [f32; 3],
    pub velocity: [f32; 4],
    pub racing: bool,
    /// Finish time (s) of a car classified as finished (entry status 1).
    /// Finished cars rank ahead of the rest by it, as `order` 0x908CF0 does;
    /// a time-limited race finishes nobody at the line, so its cars all rank
    /// by progress, as the original does for race type 3.
    pub finish: Option<f64>,
    /// Engine damage level of the vehicle (+0xCDFC, 0x401080): contacts and
    /// blow_engine both raise it.
    pub damage: f32,
    /// The AI driver, `None` for the human player.
    pub driver: Option<&'a mut AiDriver>,
}

/// Vehicle inputs for one AI car: engine torque factor (clamped) and wheel
/// grip scales (rear L/R, front L/R).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Output {
    pub torque: f32,
    pub grip: [f32; 4],
    /// Inertia factor (0x98DC60): below 1 while a crashing car may flip.
    pub inertia: f32,
    /// Wheel whose tyre blew this tick (0x404200).
    pub blown: Option<usize>,
    /// Damage levels an engine failure of this tick raises (0x401730).
    pub engine: Option<EngineFailure>,
}

/// Lowest radiator and engine damage levels after a blow_engine event.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EngineFailure {
    pub radiator: f32,
    pub engine: f32,
}

impl Output {
    /// Writes the inputs and the failures of this tick to the vehicle.
    pub fn apply(&self, car: &mut crate::source_vehicle::Runtime) {
        car.set_ai_pacing(self.torque, self.grip);
        car.set_ai_inertia(self.inertia);
        if let Some(wheel) = self.blown {
            car.blow_tyre(wheel);
        }
        if let Some(e) = self.engine {
            car.raise_engine_damage(e.radiator, e.engine);
        }
    }
}

#[derive(Clone, Default)]
struct Record {
    distance: f64,
    last_arc: f64,
    grid: usize,
    a: f32,
    b: f32,
    power: f32,
    grip: f32,
    backwards: bool,
    failures: [bool; 4],
    /// Vehicle writes of this tick's events, taken by the next output.
    blown: Option<usize>,
    engine: Option<EngineFailure>,
    gate: bool,
    /// The car raced at the last manager tick.
    raced: bool,
    /// Retired and stopped (vehicle +0x2E64 = 3).
    out: bool,
    /// Taken off the track (vehicle +0x2E68).
    away: bool,
}

#[derive(Clone)]
struct Candidate {
    car: usize,
    selected: bool,
    max: f32,
    current: f32,
}

#[derive(Clone)]
struct TriggerState {
    timer: f32,
    last: f32,
    count: u32,
    successes: u32,
    /// Pending event (index into the choreographer's events).
    pending: Option<usize>,
    window: (f32, f32),
    allowed: Vec<bool>,
    candidates: Vec<Candidate>,
}

#[derive(Clone, Copy, Debug)]
struct Running {
    trigger: usize,
    event: usize,
    car: usize,
    state: u8,
    elapsed: f32,
    /// +0xBDC: the "on" message of this event was sent.
    sent: bool,
}

/// An `AIChoreographerEvent` (vtable 0xCAFE10) that the runner 0x408E50
/// broadcasts: +4 the event's `message_type`, +8 the car, +0xC on (the event
/// became active) or off (it ended).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Message {
    pub kind: u8,
    pub car: usize,
    pub on: bool,
}

/// Conveyor slot: 1/3 sleeping before forward/backward, 2 forward, 4 backward,
/// 5 a special driver, who pushes for the lead all race.
#[derive(Clone, Copy, Debug)]
struct Slot {
    car: usize,
    state: u8,
    threshold: f64,
    target: i64,
}

/// The race manager for one race.
#[derive(Clone)]
pub struct Field {
    data: Data,
    settings: Settings,
    length: f64,
    laps: u32,
    /// The race's time limit in seconds, 0 without one.
    time_limit: f32,
    /// Seconds the manager has run: the race clock of `use_time_limit`.
    clock: f32,
    start_arc: f64,
    /// Race distances in progress-track metres ([`Self::with_progress`]).
    metric: Option<Metric>,
    reference: usize,
    mistakes: Vec<f32>,
    seed: u32,
    rng: crate::series::Mt,
    records: Vec<Record>,
    triggers: Vec<TriggerState>,
    running: Option<Running>,
    /// The trigger selected last (manager +0xBD4). It outlives an aborted
    /// event and clears when an event ends.
    selected_trigger: Option<usize>,
    slots: Vec<Slot>,
    /// Per car `vehicle_class.lemans_sort_order` (drv+0x2E58; LMP1 1, LMP2
    /// 2, GT1 3, GT2 4, others 0); empty = unclassed.
    classes: Vec<i32>,
    /// The special drivers and the player's team mate.
    teams: crate::ai_teams::Specials,
    /// Diagnostics of the last tick (events, conveyor changes).
    pub log: Vec<String>,
    /// The choreographer messages of the last tick.
    pub messages: Vec<Message>,
    /// The car whose running event has the `tyre_smoke` flag (participant +0x64,
    /// 0x401690): its kick-up rate is three times the usual (0x6358B0).
    pub smoking: Option<usize>,
    /// The wrecks the last tick takes off the track (0x401CB0). The caller
    /// carries it out with `MultiRuntime::leave`, as
    /// [`Self::tick_with_player`] does.
    pub removals: Vec<usize>,
}

/// Race distance on the progress track. The original's race distance is
/// the participant's laps-completed fraction times the lap length (0x4022A0),
/// both of the progress track; [V] its catch-up starts where a car is 500 m
/// of progress-track distance past the finish gate (Yokohama route_0 and
/// route_7 captures, docs/AI_MISTAKES_PACING_RESEARCH.md). The AI line is
/// shorter than the progress track (Yokohama: 2337 m against 2527 m), so
/// distances measured along it start catch-up 40 to 90 m late. This maps an
/// AI-line arc to the progress distance, linearly between the gates'
/// projections on the line. The finish gate keeps its file distance (0 to
/// 72 m on the shipped circuits); race distances are differences, so that
/// offset cancels.
///
/// On a point-to-point run the race distance is in progress metres too, and
/// the lap length (route +0x70, progress_route_finalize 0x912E70) is the
/// distance from the start split to the finish split: the run's
/// `total_distance` as `lap_progress::load_route` prepares it, with the
/// start gate at distance 0 and the gates in travel order. The map then
/// starts at the start gate and continues straight past both end knots.
#[derive(Clone, Debug)]
struct Metric {
    line_length: f64,
    /// Line arc of the finish gate's centre (a run's start gate).
    origin: f64,
    /// (line arc after `origin`, progress distance), both increasing; the
    /// first knot is (0, finish distance) and the map closes at
    /// (line_length, finish distance + total). A run's knots end at its
    /// last kept gate.
    knots: Vec<(f64, f64)>,
    total: f64,
    /// A point-to-point run: no wrap at the line's ends.
    open: bool,
}

fn gate_centre(g: &grid_formats::progress::Gate) -> [f32; 3] {
    std::array::from_fn(|k| (g.left[k] + g.right[k]) * 0.5)
}

impl Metric {
    /// `None` unless `progress` is a circuit whose gates start at the
    /// finish gate, or a run whose gates start at its start gate (distance
    /// 0) and end at its finish gate (both as `lap_progress::load_route`
    /// prepares them), the line is closed or open like the track, and at
    /// least eight gates project on the line in order. A gate whose
    /// projection moves less than half or more than twice the expected arc
    /// from the previous kept gate is left out. The expected arc per
    /// progress metre is the line length over the lap on a circuit, and on a
    /// run the arc from its start gate to its finish gate over the run
    /// length: one AI line can cover more of the track than the run (the
    /// Haruna routes share one line for runs of 3 to 8.6 km).
    fn new(line: &Line, progress: &grid_formats::progress::Progress) -> Option<Self> {
        use grid_formats::progress::{SplitKind, TrackKind};
        let total = f64::from(progress.total_distance);
        let line_length = f64::from(line.length);
        let open = progress.kind == TrackKind::PointToPoint;
        if open != line.is_open() || total <= 0. || line_length <= 0. {
            return None;
        }
        let first = progress.gates.first()?;
        let d0 = f64::from(first.distance);
        if !(0. ..total).contains(&d0) {
            return None;
        }
        if open {
            let split = |kind| {
                progress.routes.first().and_then(|r| {
                    r.splits.iter().find(|s| s.kind == kind).map(|s| s.gate)
                })
            };
            let last = progress.gates.len() - 1;
            let prepared = d0 == 0.
                && split(SplitKind::Start) == Some(0)
                && split(SplitKind::Finish) == Some(last)
                && (f64::from(progress.gates[last].distance) - total).abs() < 1.;
            if !prepared {
                return None;
            }
        }
        let origin = f64::from(line.arc(gate_centre(first)));
        let scale = if open {
            let span = f64::from(line.arc(gate_centre(progress.gates.last()?))) - origin;
            if span <= 0. {
                return None;
            }
            span / total
        } else {
            line_length / total
        };
        let mut knots = vec![(0., d0)];
        for g in &progress.gates[1..] {
            let d = f64::from(g.distance);
            let (d, a) = if open {
                (d, f64::from(line.arc(gate_centre(g))) - origin)
            } else {
                (
                    if d < d0 { d + total } else { d },
                    (f64::from(line.arc(gate_centre(g))) - origin).rem_euclid(line_length),
                )
            };
            let (a0, d0) = *knots.last().unwrap();
            let (da, dd) = (a - a0, d - d0);
            if dd > 0. && d < d0 + total && da > 0.5 * dd * scale && da < 2. * dd * scale {
                knots.push((a, d));
            }
        }
        if knots.len() < 8 {
            return None;
        }
        if !open {
            knots.push((line_length, d0 + total));
        }
        Some(Self {
            line_length,
            origin,
            knots,
            total,
            open,
        })
    }

    /// Progress distance (finish distance .. finish distance + total) of
    /// the line arc `arc`; on a run, the distance from the start gate,
    /// negative behind it.
    fn map(&self, arc: f64) -> f64 {
        let a = arc - self.origin;
        let a = if self.open {
            a
        } else {
            a.rem_euclid(self.line_length)
        };
        let i = self
            .knots
            .partition_point(|k| k.0 <= a)
            .clamp(1, self.knots.len() - 1);
        let ((a0, d0), (a1, d1)) = (self.knots[i - 1], self.knots[i]);
        d0 + (a - a0) / (a1 - a0).max(1e-9) * (d1 - d0)
    }
}

fn wrap(delta: f64, length: f64) -> f64 {
    (delta + length / 2.).rem_euclid(length) - length / 2.
}

/// The track distance from the reference to a car `delta` ahead of it in race
/// distance (0x9094F0, through 0x90BEA0): 0..length on a circuit, signed and
/// at most `length` either way on a point-to-point route.
fn track_ahead(delta: f64, length: f64, open: bool) -> f64 {
    if open {
        delta.clamp(-length, length)
    } else {
        delta.rem_euclid(length)
    }
}
/// Least conveyor sleep distance: the threshold 0x4027B0 draws
/// uniform(+0xC, +0x10) of the conveyor record, and +0xC is 1.0 (0xCAF888).
const MIN_SLEEP_DISTANCE: f32 = 1.;

/// 0x403D80: every one of the `n` cars has a Le Mans class 1..4.
fn fully_classed(classes: &[i32], n: usize) -> bool {
    n > 0 && classes.len() >= n && classes[..n].iter().all(|c| (1..=4).contains(c))
}

/// The `fast_higher_classes` floor of 0x404C90: in a fully classed field,
/// `car` is of a faster class (lower sort order) than `reference`.
fn faster_class(classes: &[i32], n: usize, car: usize, reference: usize) -> bool {
    fully_classed(classes, n) && classes[car] < classes[reference]
}

/// Runner step 3 of 0x408E50: an event still pending (state 1) is aborted
/// unless this tick selects the same event on the same car again, which
/// includes a tick without any selection.
fn runner_aborts(
    pending: Option<(u8, (usize, usize, usize))>,
    selection: Option<(usize, usize, usize)>,
) -> bool {
    matches!(pending, Some((1, key)) if selection != Some(key))
}

fn speed(v: [f32; 4]) -> f32 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

impl Field {
    /// `start` is a point on the start-finish line, `positions` the grid,
    /// `reference` the human car and `mistakes` each car's `mistakes`
    /// characteristic.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        data: Data,
        settings: Settings,
        line: &Line,
        laps: u32,
        start: [f32; 3],
        positions: &[[f32; 3]],
        reference: usize,
        mistakes: Vec<f32>,
        seed: u32,
    ) -> Self {
        let mut field = Self {
            data,
            settings,
            length: f64::from(line.length),
            laps,
            time_limit: 0.,
            clock: 0.,
            start_arc: f64::from(line.arc(start)),
            metric: None,
            reference,
            mistakes,
            seed,
            rng: crate::series::Mt::new(seed),
            records: Vec::new(),
            triggers: Vec::new(),
            running: None,
            selected_trigger: None,
            slots: Vec::new(),
            classes: Vec::new(),
            teams: Default::default(),
            log: Vec::new(),
            messages: Vec::new(),
            smoking: None,
            removals: Vec::new(),
        };
        field.reset(line, positions);
        field
    }

    /// The same field with each car's Le Mans class (`lemans_sort_order`,
    /// [`crate::series::lemans_class`]). A fully classed field (every car in
    /// 1..4) runs no conveyor, and with `fast_higher_classes` a car of a
    /// faster class than the reference keeps the corner-speed floor B = 1.
    /// Records are rebuilt as at race start.
    pub fn with_classes(mut self, line: &Line, classes: Vec<i32>, positions: &[[f32; 3]]) -> Self {
        self.classes = classes;
        self.reset(line, positions);
        self
    }

    /// The same field in a race over after `seconds` of race time (0x402B50
    /// reads the limit from the race block): the length its `use_time_limit`
    /// triggers are spread over.
    pub fn with_time_limit(mut self, seconds: f64) -> Self {
        self.time_limit = seconds as f32;
        self
    }

    /// The same field with the race's special drivers and the player's hired
    /// team mate. Records are rebuilt as at race start.
    pub fn with_teams(
        mut self,
        line: &Line,
        teams: crate::ai_teams::Specials,
        positions: &[[f32; 3]],
    ) -> Self {
        self.teams = teams;
        self.reset(line, positions);
        self
    }

    /// The same field measuring race distance on the progress track, as the
    /// original does ([`Metric`]). `progress` is the route's circuit with
    /// the finish gate first (`lap_progress::load_route`), which must also be
    /// the `start` given to [`Self::new`]; a point-to-point run's start
    /// gate is first, and its length is the start-to-finish distance
    /// (route +0x70). Progress files that ignore race progress and gates
    /// that do not follow the line keep the AI-line distance. Records are
    /// rebuilt as at race start.
    pub fn with_progress(
        mut self,
        line: &Line,
        progress: &grid_formats::progress::Progress,
        positions: &[[f32; 3]],
    ) -> Self {
        if let Some(m) = Metric::new(line, progress) {
            self.length = m.total;
            self.start_arc = m.map(self.start_arc);
            self.metric = Some(m);
            self.reset(line, positions);
        }
        self
    }

    /// Whether race distances are progress-track metres.
    pub fn uses_progress(&self) -> bool {
        self.metric.is_some()
    }

    /// Whether the route is a point-to-point run.
    fn open(&self) -> bool {
        self.metric.as_ref().is_some_and(|m| m.open)
    }

    /// The race-distance position of `p`: progress distance or line arc.
    fn arc(&self, line: &Line, p: [f32; 3]) -> f64 {
        let a = f64::from(line.arc(p));
        match &self.metric {
            Some(m) => m.map(a),
            None => a,
        }
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// Validation: fail one wheel of an AI car now, as a blow_tyre event does.
    pub fn blow_tyre(&mut self, car: usize, wheel: usize) {
        if car != self.reference && wheel < 4 {
            self.records[car].failures[wheel] = true;
            self.records[car].blown = Some(wheel);
        }
    }

    /// The seed of the next [`Self::reset`]: a restarted race draws its
    /// conveyor cars and mistakes anew, as a new race does.
    pub fn reseed(&mut self, seed: u32) {
        self.seed = seed;
    }

    /// The seed of the running race.
    pub fn seed(&self) -> u32 {
        self.seed
    }

    /// Race start (0x407EB0): records, triggers and the conveyor.
    pub fn reset(&mut self, line: &Line, positions: &[[f32; 3]]) {
        self.rng = crate::series::Mt::new(self.seed);
        self.clock = 0.;
        self.running = None;
        self.selected_trigger = None;
        self.log.clear();
        self.messages.clear();
        self.removals.clear();
        self.smoking = None;
        self.records = positions
            .iter()
            .map(|&p| {
                let arc = self.arc(line, p);
                Record {
                    distance: wrap(arc - self.start_arc, self.length),
                    last_arc: arc,
                    a: 1.,
                    power: 1.,
                    grip: 1.,
                    ..Record::default()
                }
            })
            .collect();
        let n = self.records.len();
        let mut grid: Vec<usize> = (0..n).collect();
        grid.sort_by(|&a, &b| {
            self.records[b]
                .distance
                .total_cmp(&self.records[a].distance)
        });
        for (g, &car) in grid.iter().enumerate() {
            self.records[car].grid = g;
        }
        let ai: Vec<usize> = (0..n).filter(|&i| i != self.reference).collect();
        self.triggers = self
            .data
            .choreographer
            .triggers
            .iter()
            .map(|t| TriggerState {
                timer: t.min_time,
                last: -f32::MAX,
                count: 0,
                successes: 0,
                pending: None,
                window: (0., 0.),
                allowed: vec![true; t.positions.len()],
                candidates: ai
                    .iter()
                    .map(|&car| {
                        let max =
                            (1. - self.mistakes.get(car).copied().unwrap_or(1.)).clamp(0., 1.);
                        Candidate {
                            car,
                            selected: false,
                            max,
                            current: 0.5 * max,
                        }
                    })
                    .collect(),
            })
            .collect();
        self.slots.clear();
        // Conveyor start (0x407940), in car order: a special driver's car
        // gets a slot of its own; of the others, one front-third car will
        // drop back and one back-third car will push forward, not in a fully
        // classed field (0x403D80). Both grid slots are drawn in any case.
        if let Some(c) = self
            .manager_on()
            .then(|| self.data.choreographer.conveyor.clone())
            .flatten()
            && n >= c.min_grid_size as usize
        {
            let classed = fully_classed(&self.classes, n);
            let n = n as i64;
            let back = self.rng.int(0, n / 3);
            let forward = self.rng.int(2 * n / 3, n - 1);
            for car in ai {
                if self.teams.is_special(car) {
                    self.slots.push(Slot {
                        car,
                        state: 5,
                        threshold: 0.,
                        target: 0,
                    });
                    continue;
                }
                for (state, g) in [(3, back), (1, forward)] {
                    if classed || self.records[car].grid as i64 != g {
                        continue;
                    }
                    let threshold = self.records[car].distance
                        + f64::from(self.rng.float(MIN_SLEEP_DISTANCE, c.max_sleep_distance));
                    self.slots.push(Slot {
                        car,
                        state,
                        threshold,
                        target: 0,
                    });
                }
            }
        }
    }

    fn manager_on(&self) -> bool {
        self.settings.choreographer && self.data.choreographer.manager.enable
    }

    /// One manager tick, before the AI drivers update. Writes each driver's
    /// [`crate::ai_driver::Pace`] and returns the vehicle inputs of the AI
    /// cars (`None` for the human, an AI-driven reference gets its grips).
    pub fn tick(&mut self, line: &Line, cars: &mut [Car<'_>], dt: f32) -> Vec<Option<Output>> {
        self.log.clear();
        self.messages.clear();
        self.removals.clear();
        // 0x408E50 clears every car's flag before the running event sets its own.
        self.smoking = None;
        let arcs: Vec<Option<f64>> = cars
            .iter()
            .zip(&self.records)
            .map(|(c, r)| (c.racing && !r.away).then(|| self.arc(line, c.position)))
            .collect();
        for (r, arc) in self.records.iter_mut().zip(arcs) {
            if let Some(arc) = arc {
                r.distance += wrap(arc - r.last_arc, self.length);
                r.last_arc = arc;
            }
        }
        let n = cars.len();
        let distances: Vec<f64> = self.records.iter().map(|r| r.distance).collect();
        let finishes: Vec<Option<f64>> = cars.iter().map(|c| c.finish).collect();
        let order = race_order(&distances, &finishes);
        let mut place = vec![0usize; n];
        for (p, &car) in order.iter().enumerate() {
            place[car] = p;
        }
        // The conveyor reads the place within the car's class (entry vf
        // +0x10, 0x90EED0); event selection the overall place (vf +8,
        // 0x406CF0).
        let class_place = class_places(&order, &self.classes);
        let reference = self.records[self.reference].distance as f32;
        if self.manager_on() && manager_ticks(cars.iter().map(|c| c.racing)) {
            // 0x404B50 reset; A persists.
            for (i, r) in self.records.iter_mut().enumerate() {
                if i != self.reference {
                    r.power = 1.;
                    r.grip = 1.;
                    r.b = 0.;
                    r.backwards = false;
                }
            }
            self.clock += dt;
            self.conveyor(&class_place, n);
            if self.settings.mistakes {
                self.events(cars, &place, reference, dt);
            }
            self.take_wrecks_away(line, cars);
            self.lapping_yield();
            self.race_start(cars, reference);
        }
        // Catch-up (0x911590) and application (0x5C5B50, 0x408710).
        let leader = self
            .records
            .iter()
            .map(|r| r.distance as f32)
            .fold(f32::MIN, f32::max);
        let catch_up = self
            .data
            .catch_up
            .clone()
            .filter(|c| c.enabled || c.reverse_enabled);
        let max_distance = catch_up
            .as_ref()
            .map(|c| catch_up_max_distance(c, leader, reference));
        let mut out = Vec::with_capacity(n);
        for (i, car) in cars.iter_mut().enumerate() {
            let blown = self.records[i].blown.take();
            let engine = self.records[i].engine.take();
            let r = &self.records[i];
            let Some(driver) = car.driver.as_deref_mut() else {
                out.push(None);
                continue;
            };
            if i == self.reference {
                // An AI-driven reference (the app's autopilot, a headless
                // GRID_REFERENCE_CAR) gets the vehicle inputs every AI car
                // of the original drives with: its request grips and the
                // race-start and off-line grip factor (0x404C90), without
                // catch-up or events, which are relative to the reference
                // (AUTHORED: the original's reference is always the human,
                // who gets neither; audit L30).
                let factor = if self.manager_on() && car.racing {
                    grip_factor(
                        &self.data.choreographer.manager,
                        speed(car.velocity),
                        r.distance as f32,
                        driver.telemetry.front_lateral,
                        driver.telemetry.curvature,
                    )
                } else {
                    1.
                };
                out.push(Some(Output {
                    torque: torque_factor(1.),
                    grip: driver.request_grip().map(|g| g * factor),
                    inertia: driver.request_inertia(),
                    blown,
                    engine,
                }));
                continue;
            }
            driver.pace.a = r.a;
            driver.pace.b = r.b;
            driver.pace.backwards = r.backwards;
            driver.pace.failures = r.failures;
            driver.pace.damage = engine.map_or(car.damage, |e| car.damage.max(e.engine));
            driver.pace.damage_gate = r.gate;
            let power = match (&catch_up, max_distance) {
                (Some(c), Some(m)) => {
                    catch_up_power(c, speed(car.velocity), r.distance as f32, reference, m)
                        .unwrap_or(1.)
                }
                _ => 1.,
            };
            let grip = driver.request_grip().map(|g| g * r.grip);
            out.push(Some(Output {
                torque: torque_factor(power * r.power),
                grip,
                inertia: driver.request_inertia(),
                blown,
                engine,
            }));
        }
        out
    }

    /// [`Self::tick`] for a shared world whose car 0 is the human player held
    /// outside `multi` (grid-app and grid-soak; opponent k-1 drives car k),
    /// writing the AI cars' vehicle inputs. `pilot` is the AI driver of the
    /// player's car when an autopilot drives it: the player's car then gets
    /// the AI grips too. `finishes` holds the finish time of each finished
    /// car ([`Car::finish`]; missing entries are unfinished).
    #[allow(clippy::too_many_arguments)]
    pub fn tick_with_player(
        &mut self,
        line: &Line,
        player: &mut crate::source_vehicle::Runtime,
        pilot: Option<&mut AiDriver>,
        multi: &mut crate::source_vehicle::multi::MultiRuntime,
        drivers: &mut [AiDriver],
        racing: &[bool],
        finishes: &[Option<f64>],
        dt: f32,
    ) {
        let at = |c: &crate::source_vehicle::Runtime| {
            let p = c.pose();
            [p[12], p[13], p[14]]
        };
        let mut cars = vec![Car {
            position: at(player),
            velocity: player.velocity(),
            racing: racing[0],
            finish: finishes.first().copied().flatten(),
            damage: player.engine_damage(),
            driver: pilot,
        }];
        for (k, driver) in drivers.iter_mut().enumerate() {
            let c = &multi.cars[k + 1];
            cars.push(Car {
                position: at(c),
                velocity: c.velocity(),
                racing: racing[k + 1],
                finish: finishes.get(k + 1).copied().flatten(),
                damage: c.engine_damage(),
                driver: Some(driver),
            });
        }
        let mut outputs = self.tick(line, &mut cars, dt);
        drop(cars);
        if let Some(o) = outputs[0].take() {
            o.apply(player);
        }
        for (car, output) in multi.cars.iter_mut().zip(outputs) {
            if let Some(o) = output {
                o.apply(car);
            }
        }
        self.carry_out_removals(multi);
    }

    /// Takes this tick's [`Self::removals`] out of the shared world.
    pub fn carry_out_removals(&mut self, multi: &mut crate::source_vehicle::multi::MultiRuntime) {
        for &car in &self.removals {
            // Refused for a car held after a failed stage of its own: it stays.
            if let Err(error) = multi.leave(car) {
                self.log.push(format!("removed car={car} refused={:?}", error.0));
            }
        }
    }

    /// Conveyor belt slots (0x403E20).
    fn conveyor(&mut self, place: &[usize], n: usize) {
        let Some(c) = self.data.choreographer.conveyor.clone() else {
            return;
        };
        for k in 0..self.slots.len() {
            let mut s = self.slots[k];
            let car = s.car;
            let mut a = 1.;
            let p = place[car] as i64;
            match s.state {
                1 | 3 if self.records[car].distance > s.threshold => {
                    if s.state == 1 {
                        s.state = 2;
                        s.target = self
                            .rng
                            .int(c.forwards_place[0].into(), c.forwards_place[1].into());
                    } else {
                        s.state = 4;
                        s.target = n as i64
                            - self
                                .rng
                                .int(c.backwards_place[0].into(), c.backwards_place[1].into())
                            - 1;
                    }
                    self.log.push(format!(
                        "conveyor car={car} state={} target_place={} place={p}",
                        s.state, s.target
                    ));
                }
                2 if p > s.target => {
                    a = c.forwards_multiple;
                    self.records[car].power = c.forwards_multiple;
                }
                4 if p < s.target => {
                    a = c.backwards_multiple;
                    self.records[car].power = c.backwards_multiple;
                    self.records[car].backwards = true;
                }
                // The engine power only: +0x20, not the corner speed A.
                5 if p > 0 => self.records[car].power = c.forwards_multiple,
                2 | 4 => {
                    s.state = if s.state == 2 { 3 } else { 1 };
                    s.threshold = self.records[car].distance
                        + f64::from(self.rng.float(MIN_SLEEP_DISTANCE, c.max_sleep_distance));
                    self.log.push(format!(
                        "conveyor car={car} state={} place={p} threshold={:.0}",
                        s.state, s.threshold
                    ));
                }
                _ => {}
            }
            self.records[car].a = a;
            self.slots[k] = s;
        }
    }

    /// The retired cars (0x4047E0, 0x401CB0). An AI car that has retired and
    /// stopped goes off the track, with the format's `remove_unsafe_retires`,
    /// once the reference car is farther than both removal distances: along
    /// the track (either way round, 0x90BDB0) and in a straight line. A car
    /// that stands at its retire point stays, and so does a finished one
    /// (vehicle +0x2E64 = 1).
    fn take_wrecks_away(&mut self, line: &Line, cars: &[Car<'_>]) {
        let Some(player) = cars.get(self.reference).map(|c| c.position) else {
            return;
        };
        for (i, car) in cars.iter().enumerate() {
            if let Some(driver) = car.driver.as_deref().filter(|_| i != self.reference) {
                let stopped = driver.removal_requested();
                self.wreck(line, i, car, player, stopped, driver.at_retire_point());
            }
        }
    }

    /// One car of [`Self::take_wrecks_away`]: `stopped` is the driver's removal
    /// request, `beside` that it stands at its retire point.
    fn wreck(&mut self, line: &Line, i: usize, car: &Car<'_>, player: [f32; 3], stopped: bool, beside: bool) {
        // The standings retire a car at the end of the tick its driver asks in.
        let raced = std::mem::replace(&mut self.records[i].raced, car.racing) || car.racing;
        let r = &self.records[i];
        if !r.out {
            self.records[i].out = raced && car.finish.is_none() && stopped;
            return;
        }
        let m = &self.data.choreographer.manager;
        if r.away || beside || !m.remove_unsafe_retires {
            return;
        }
        let gap = self.arc(line, car.position) - self.arc(line, player);
        let gap = if self.open() { gap } else { wrap(gap, self.length) }.abs() as f32;
        let straight = (0..3).map(|k| (car.position[k] - player[k]).powi(2)).sum::<f32>().sqrt();
        if gap > m.removal_distance_track && straight > m.removal_distance_crow {
            self.records[i].away = true;
            self.removals.push(i);
            self.log.push(format!("removed car={i} track={gap:.0} straight={straight:.0}"));
        }
    }

    /// Lapping yield (0x404860): a car about to be lapped by any other car
    /// within lapping_yield_distance sets the backwards flag, and so does the
    /// player's team mate with the player within team_mate_yield_distance
    /// behind.
    fn lapping_yield(&mut self) {
        let m = &self.data.choreographer.manager;
        let length = self.length;
        let distances: Vec<f64> = self.records.iter().map(|r| r.distance).collect();
        for (i, r) in self.records.iter_mut().enumerate() {
            if i == self.reference {
                continue;
            }
            let (lo, hi) = (
                r.distance + length - f64::from(m.lapping_yield_distance),
                r.distance + length,
            );
            if distances
                .iter()
                .enumerate()
                .any(|(j, &d)| j != i && lo < d && d < hi)
            {
                r.backwards = true;
            }
            let behind = r.distance - distances[self.reference];
            if self.teams.team_mate() == Some(i)
                && behind > 0.
                && behind < f64::from(m.team_mate_yield_distance)
            {
                r.backwards = true;
            }
        }
    }

    /// Race-start factors and the off-line grip assist (0x404C90).
    fn race_start(&mut self, cars: &[Car<'_>], reference: f32) {
        let m = self.data.choreographer.manager.clone();
        for (i, car) in cars.iter().enumerate() {
            let Some(driver) = car.driver.as_deref().filter(|_| i != self.reference) else {
                continue;
            };
            let faster = m.fast_higher_classes
                && faster_class(&self.classes, cars.len(), i, self.reference);
            let r = &mut self.records[i];
            let d = r.distance as f32;
            if reference < d && d < m.race_start_distance[0] {
                r.power = m.race_start_factor[0];
                r.b = 1.;
            } else if faster {
                r.b = 1.;
            }
            r.grip = grip_factor(
                &m,
                speed(car.velocity),
                d,
                driver.telemetry.front_lateral,
                driver.telemetry.curvature,
            );
        }
    }

    /// What a trigger measures its windows and pauses in (0x402CD0): the
    /// reference car's race distance, or the race time with `use_time_limit`.
    fn progress_of(&self, trigger: &ai::Trigger, reference: f32) -> f32 {
        if trigger.use_time_limit {
            self.clock
        } else {
            reference
        }
    }

    /// Triggers (0x4059F0 roll, 0x406CF0 selection) and the single event
    /// runner (0x408E50).
    fn events(&mut self, cars: &mut [Car<'_>], place: &[usize], reference: f32, dt: f32) {
        let chor = self.data.choreographer.clone();
        let race = self.laps as f32 * self.length as f32;
        let (clock, time_limit) = (self.clock, self.time_limit);
        let (track_length, open) = (self.length, self.open());
        self.update_event(cars, reference, dt);
        // A mistake or failure under way stops the triggers and their timers.
        if self.running.is_some_and(|r| r.state == 3) {
            return;
        }
        // Each trigger either rolls its next event or looks for a car (0x408AB0),
        // never both in one tick. The first trigger with a car whose event can
        // start wins, but the later ones still roll and expire.
        let mut selection = None;
        for (t, (trigger, ts)) in chor.triggers.iter().zip(&mut self.triggers).enumerate() {
            // Both in seconds with `use_time_limit`, else in metres (0x402B50).
            let (reference, race) = if trigger.use_time_limit {
                (clock, time_limit)
            } else {
                (reference, race)
            };
            let Some(event) = ts.pending else {
                if trigger.events.is_empty()
                    || (trigger.max_events != 0 && ts.count >= trigger.max_events)
                {
                    continue;
                }
                ts.timer -= dt;
                let gap = ts.last + trigger.min_event_separation - reference;
                if !(ts.timer < 0. && gap < 0.) {
                    continue;
                }
                for c in &mut ts.candidates {
                    c.selected = self.rng.float(0., 1.) < c.current * trigger.chance;
                    c.current = (c.current + 0.1 * c.max).clamp(0., c.max);
                }
                for (allowed, &(_, chance)) in ts.allowed.iter_mut().zip(&trigger.positions) {
                    *allowed = self.rng.float(0., 1.) < chance;
                }
                let end = if trigger.max_distance > 0. && !trigger.use_time_limit {
                    trigger.max_distance.min(race)
                } else {
                    race
                };
                let start = (trigger.min_race_distance * race).max(trigger.min_distance);
                if end > start && trigger.max_events > 0 {
                    let step = ((end - start) / trigger.max_events as f32)
                        .max(trigger.min_event_separation);
                    let lo = start + ts.count as f32 * step;
                    ts.window = (lo.clamp(start, end), (lo + step).min(end));
                }
                ts.count += 1;
                let k = self.rng.int(0, trigger.events.len() as i64 - 1) as usize;
                ts.pending = Some(trigger.events[k]);
                continue;
            };
            if reference > ts.window.1 {
                ts.pending = None;
                continue;
            }
            if reference <= ts.window.0 {
                continue;
            }
            let mut target: Option<(usize, f32)> = None;
            for c in ts
                .candidates
                .iter()
                .filter(|c| c.selected && cars[c.car].racing)
            {
                let disallowed = trigger
                    .positions
                    .iter()
                    .zip(&ts.allowed)
                    .any(|(&(index, _), &allowed)| index as i64 == place[c.car] as i64 && !allowed);
                if disallowed {
                    continue;
                }
                let ahead = track_ahead(
                    self.records[c.car].distance - self.records[self.reference].distance,
                    track_length,
                    open,
                ) as f32;
                if !(trigger.min_distance_ahead < ahead && ahead < trigger.max_distance_ahead) {
                    continue;
                }
                if target.is_none()
                    || (trigger.select_closest && target.is_some_and(|(_, a)| ahead < a))
                {
                    target = Some((c.car, ahead));
                }
                if !trigger.select_closest {
                    break;
                }
            }
            if let Some((car, _)) = target
                && selection.is_none()
                && speed(cars[car].velocity) >= chor.events[event].min_speed
            {
                selection = Some((t, event, car));
            }
        }
        // A trigger that takes over from another re-arms the old one (0x4060D0),
        // which then waits for its next window.
        if let Some((trigger, ..)) = selection
            && let Some(old) = self.selected_trigger.replace(trigger)
            && old != trigger
        {
            self.triggers[old].pending = None;
        }
        // Runner: a pending (state 1) event is aborted when this tick selects
        // another event or none (0x408E50).
        let pending = self.running.map(|r| (r.state, (r.trigger, r.event, r.car)));
        if runner_aborts(pending, selection)
            && let Some(r) = self.running
        {
            if let EventKind::Mistake { .. } = chor.events[r.event].kind
                && let Some(d) = cars[r.car].driver.as_deref_mut()
            {
                d.disarm_mistake();
            }
            self.log.push(format!(
                "event={} car={} aborted",
                chor.events[r.event].name, r.car
            ));
            self.running = None;
        }
        if self.running.is_none()
            && let Some(s) = selection
        {
            self.start(cars, s);
        }
    }

    /// First step of the runner 0x408E50: the running event's own update
    /// (vfunc +0x10), its message, and the end of a finished (4) or failed (2)
    /// event, which re-arms the trigger selected last (0x406EE0).
    fn update_event(&mut self, cars: &[Car<'_>], reference: f32, dt: f32) {
        let chor = self.data.choreographer.clone();
        let Some(mut r) = self.running else {
            return;
        };
        let event = &chor.events[r.event];
        let previous = r.state;
        match event.kind {
            EventKind::Mistake { id, .. } => {
                let (armed, active) = cars[r.car]
                    .driver
                    .as_deref()
                    .map_or((None, None), AiDriver::mistake);
                if r.state == 1 && active == Some(id) {
                    r.state = 3;
                    r.elapsed = 0.;
                } else if r.state == 1 && armed != Some(id) {
                    r.state = 2;
                } else if r.state == 3 && active != Some(id) {
                    r.state = 4;
                }
            }
            // Done after 2 s; blow_engine then sets the damage gate.
            EventKind::BlowTyre | EventKind::BlowEngine { .. }
                if r.state == 3 && r.elapsed >= 2. =>
            {
                if let EventKind::BlowEngine { .. } = event.kind {
                    self.records[r.car].gate = true;
                }
                r.state = 4;
            }
            _ => {}
        }
        if r.state == 3 {
            r.elapsed += dt;
            if r.elapsed > event.max_active_time || !cars[r.car].racing {
                r.state = 2;
            }
        }
        self.smoking = (r.state == 3 && event.tyre_smoke).then_some(r.car);
        if r.state != previous {
            self.log.push(format!(
                "event={} car={} trigger={} state={}",
                event.name, r.car, chor.triggers[r.trigger].name, r.state
            ));
        }
        // 0x408E50: an event with a message type sends it "on" once in state 3 and
        // "off" when it ends (state 2 or 4).
        if event.message_type != 0 {
            let on = r.state == 3 && !r.sent;
            if on || matches!(r.state, 2 | 4) {
                self.messages.push(Message {
                    kind: event.message_type,
                    car: r.car,
                    on,
                });
                r.sent |= on;
            }
        }
        let now = self.progress_of(&chor.triggers[r.trigger], reference);
        match r.state {
            4 => {
                let ts = &mut self.triggers[r.trigger];
                ts.successes += 1;
                if let Some(c) = ts.candidates.iter_mut().find(|c| c.car == r.car) {
                    c.current *= 0.5;
                }
                ts.timer = chor.triggers[r.trigger].min_time;
                ts.last = now;
                ts.pending = None;
                self.running = None;
                self.selected_trigger = None;
            }
            2 => {
                self.triggers[r.trigger].pending = None;
                self.running = None;
                self.selected_trigger = None;
            }
            _ => self.running = Some(r),
        }
    }

    /// Event start (0x4018A0 mistake, 0x404200 blow_tyre, 0x401730 blow_engine).
    fn start(&mut self, cars: &mut [Car<'_>], (trigger, event, car): (usize, usize, usize)) {
        let e = self.data.choreographer.events[event].clone();
        let mut state = 1;
        let mut detail = String::new();
        match e.kind {
            EventKind::Mistake { id, timeout } => {
                if let Some(d) = cars[car].driver.as_deref_mut() {
                    d.arm_mistake(id, timeout);
                }
            }
            EventKind::BlowTyre => {
                let w = self.rng.int(0, 3) as usize;
                self.records[car].failures[w] = true;
                self.records[car].blown = Some(w);
                state = 3;
                detail = format!(" wheel={w}");
            }
            EventKind::BlowEngine { radiator, engine } => {
                self.records[car].engine = Some(EngineFailure { radiator, engine });
                state = 3;
                detail = format!(" engine={engine} radiator={radiator}");
            }
        }
        self.log.push(format!(
            "event={} car={car} trigger={} start ahead={:.1}{detail}",
            e.name,
            self.data.choreographer.triggers[trigger].name,
            track_ahead(
                self.records[car].distance - self.records[self.reference].distance,
                self.length,
                self.open(),
            )
        ));
        self.running = Some(Running {
            trigger,
            event,
            car,
            state,
            elapsed: 0.,
            sent: false,
        });
    }
}

/// Whether the race manager ticks this frame. 0x4093B0 checks only its enable
/// byte and the race clock, never the reference (player) car: in the capture of
/// 2026-12-12 the conveyor and lapping yield kept running after the parked player
/// retired (docs/AI_LIVE_ROWS_2026_12.md section 3). The port has no separate
/// race clock here, so it runs while any car races.
/// Race order (`order` 0x908CF0 as class_positions 0x90B5B0 sorts with
/// it): finished cars first by finish time, then every other car by race
/// distance, larger first. A retired car has no rank of its own: it keeps
/// its frozen distance.
fn race_order(distances: &[f64], finishes: &[Option<f64>]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..distances.len()).collect();
    let finish = |c: usize| finishes.get(c).copied().flatten();
    order.sort_by(|&a, &b| match (finish(a), finish(b)) {
        (Some(x), Some(y)) => x.total_cmp(&y),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => distances[b].total_cmp(&distances[a]),
    });
    order
}

/// 0-based place of each car within its class (entry +0x10, written by
/// class_positions 0x90B5B0): the race order counted separately per class
/// `clamp(class, 0, 5)`. Without class data every car is class 0, so the
/// class place is the overall place.
fn class_places(order: &[usize], classes: &[i32]) -> Vec<usize> {
    let mut place = vec![0; order.len()];
    let mut next = [0usize; 6];
    for &car in order {
        let class = classes.get(car).copied().unwrap_or(0).clamp(0, 5) as usize;
        place[car] = next[class];
        next[class] += 1;
    }
    place
}

fn manager_ticks(mut racing: impl Iterator<Item = bool>) -> bool {
    racing.any(|r| r)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rd(min: f32, max: f32, p_max: f32) -> ai::CatchUp {
        ai::CatchUp {
            enabled: true,
            min_distance: min,
            max_distance: max,
            power_at_min_distance: 1.,
            power_at_max_distance: p_max,
            min_speed: 12.,
            min_race_distance: 500.,
            use_lead_for_max_distance: true,
            reverse_enabled: true,
            reverse_min_distance: 50.,
            reverse_max_distance: 400.,
            reverse_power_at_min_distance: 1.,
            reverse_power_at_max_distance: 1.2,
            ..ai::CatchUp::default()
        }
    }

    #[test]
    fn choreographer_draws_follow_the_original_seeder() {
        // The choreographer's RNG object (0x7785E0) seeds the MT19937 with
        // 0xA68440: mt[0] = seed | 1, mt[i] = mt[i - 1] * 69069, index 624.
        // Expected values from an independent model of 0xA68440, Mt_next
        // 0xA682A0, rng_int 0x778610 and the float draw 0xA683B0 (seed
        // 0x5eed, the opponent race's caller seed).
        let mut raw = crate::series::Mt::new(0x5eed);
        let first: Vec<u32> = (0..4).map(|_| raw.next_u32()).collect();
        assert_eq!(first, [0x5efa_beb4, 0xda6b_2cf6, 0x5ea1_9019, 0x05d6_873e]);
        let mut mt = crate::series::Mt::new(0x5eed);
        // Conveyor on a 12-car grid (0x403F2B / 0x403F43).
        assert_eq!((mt.int(0, 12 / 3), mt.int(2 * 12 / 3, 12 - 1)), (4, 10));
        assert_eq!(mt.float(0., 1.), 0.369_652_75);
        assert_eq!(mt.float(0.5, 1.), 0.511_402_37);
        assert_eq!(mt.int(0, 3), 1);
        // A span that wraps to 0 returns hi and consumes no draw.
        assert_eq!(mt.int(0, -1), -1);
        assert_eq!(mt.int(0, 3), 2);
    }

    #[test]
    fn choreographer_draws_stay_in_their_bounds() {
        let mut mt = crate::series::Mt::new(1);
        for _ in 0..1000 {
            let x = mt.int(0, 3);
            assert!((0..=3).contains(&x));
            let u = mt.float(0., 1.);
            assert!((0. ..=1.).contains(&u));
        }
    }

    #[test]
    fn catch_up_tables() {
        let c = rd(50., 200., 0.5);
        let p = |gap: f32| catch_up_power(&c, 30., 2000. + gap, 2000., 200.);
        // rd_3_star ahead: 50 m -> inactive (gap must exceed minDistance).
        assert_eq!(p(50.), None);
        assert_eq!(p(125.), Some(0.75));
        assert_eq!(p(200.), Some(0.5));
        assert_eq!(p(300.), Some(0.5));
        // Behind: 50 m inactive, 225 m 1.1, 400 m+ 1.2.
        assert_eq!(p(-50.), None);
        assert!((p(-225.).unwrap() - 1.1).abs() < 1e-6);
        assert_eq!(p(-400.), Some(1.2));
        assert_eq!(p(-600.), Some(1.2));
        // Slow cars and the first 500 m are never paced.
        assert_eq!(catch_up_power(&c, 12., 1125., 1000., 200.), None);
        assert_eq!(catch_up_power(&c, 30., 400., 275., 200.), None);
        // useLeadForMaxDistance stretches the ramp to the leader's gap.
        assert_eq!(catch_up_max_distance(&c, 1100., 1000.), 200.);
        assert_eq!(catch_up_max_distance(&c, 1400., 1000.), 400.);
        assert_eq!(catch_up_power(&c, 30., 1225., 1000., 400.), Some(0.75));
        // 5-6 stars: forward off, the reverse boost stays.
        let off = ai::CatchUp {
            enabled: false,
            ..c.clone()
        };
        assert_eq!(catch_up_power(&off, 30., 1200., 1000., 200.), None);
        assert_eq!(catch_up_power(&off, 30., 600., 1000., 200.), Some(1.2));
        // The engine factor clamp.
        assert_eq!(torque_factor(0.05), 0.1);
        assert_eq!(torque_factor(2.5), 2.);
        assert_eq!(torque_factor(1.05 * 1.2), 1.05 * 1.2);
    }

    #[test]
    fn conveyor_class_gate_and_fast_higher_classes() {
        // Unclassed (no data, or any class-0 car): conveyor on, no class floor.
        assert!(!fully_classed(&[], 4));
        assert!(!fully_classed(&[0, 0, 0, 0], 4));
        assert!(!fully_classed(&[1, 2, 0, 4], 4));
        // Le Mans field: every car in LMP1..GT2.
        assert!(fully_classed(&[1, 2, 3, 4], 4));
        assert!(!fully_classed(&[1, 2, 3, 5], 4));
        let le_mans = [3, 1, 2, 3, 4];
        assert!(faster_class(&le_mans, 5, 1, 0));
        assert!(faster_class(&le_mans, 5, 2, 0));
        assert!(!faster_class(&le_mans, 5, 3, 0), "same class");
        assert!(!faster_class(&le_mans, 5, 4, 0), "slower class");
        assert!(!faster_class(&[0, 1, 2], 3, 1, 0), "not fully classed");
    }

    /// A field of `n` cars 10 m apart, car 0 in front, with the conveyor on.
    fn conveyor_field(n: usize, reference: usize) -> (Field, Line, Vec<[f32; 3]>) {
        let line = Line::test_polyline((0..200).map(|i| [i as f32 * 10., 0., 0.]).collect(), true);
        let positions: Vec<[f32; 3]> = (0..n).map(|i| [500. - 10. * i as f32, 0., 0.]).collect();
        let data = Data {
            catch_up: None,
            choreographer: ai::Choreographer {
                manager: ai::Manager {
                    enable: true,
                    team_mate_yield_distance: 25.,
                    ..ai::Manager::default()
                },
                rev_length: 10.,
                conveyor: Some(ai::Conveyor {
                    min_grid_size: 6,
                    forwards_multiple: 1.1,
                    backwards_multiple: 0.9,
                    max_sleep_distance: 1000.,
                    forwards_place: [0, 1],
                    backwards_place: [0, 1],
                }),
                events: Vec::new(),
                triggers: Vec::new(),
                traffic: None,
            },
        };
        let field = Field::new(
            data,
            Settings::default(),
            &line,
            3,
            [0.; 3],
            &positions,
            reference,
            vec![1.; n],
            7,
        );
        (field, line, positions)
    }

    /// 0x407940 and state 5 of 0x403E20: a special driver has his own slot
    /// from the start, also in a fully classed field, and gets more engine
    /// power but no more corner speed while another car is ahead.
    #[test]
    fn special_drivers_push_for_the_lead() {
        use crate::ai_teams::Specials;
        let slots = |f: &Field| f.slots.iter().map(|s| (s.car, s.state)).collect::<Vec<_>>();
        let (field, line, positions) = conveyor_field(8, 0);
        let mut plain = slots(&field);
        plain.sort_by_key(|s| s.1);
        // Without special drivers: at most one of each kind, none of them 5.
        assert!(
            plain.len() <= 2 && plain.iter().all(|s| s.1 == 1 || s.1 == 3),
            "{plain:?}"
        );
        let all = Specials::of_cars(&[1, 2, 3, 4, 5, 6, 7], None);
        let field = field.with_teams(&line, all, &positions);
        assert_eq!(slots(&field), (1..8).map(|c| (c, 5)).collect::<Vec<_>>());
        // A fully classed field keeps the special slots only.
        let mut field = field
            .with_teams(&line, Specials::of_cars(&[3, 5], None), &positions)
            .with_classes(&line, vec![3; 8], &positions);
        assert_eq!(slots(&field), [(3, 5), (5, 5)]);
        let mut place: Vec<usize> = (0..8).collect();
        field.conveyor(&place, 8);
        assert_eq!((field.records[3].power, field.records[3].a), (1.1, 1.));
        assert!(!field.records[3].backwards);
        // Leading: normal power.
        place.swap(0, 3);
        field.records[3].power = 1.;
        field.conveyor(&place, 8);
        assert_eq!(field.records[3].power, 1.);
        // A field below min_grid_size has no slots at all.
        let (field, line, positions) = conveyor_field(5, 0);
        let field = field.with_teams(&line, Specials::of_cars(&[2], None), &positions);
        assert!(field.slots.is_empty());
    }

    /// The manager's seed decides the conveyor cars: the same seed repeats
    /// them, and a race with another seed gets others (0x7785E0 seeds the
    /// original's generator from the clock).
    #[test]
    fn another_seed_picks_other_conveyor_cars() {
        let (mut field, line, positions) = conveyor_field(12, 0);
        let mut slots = |seed: u32| {
            field.reseed(seed);
            field.reset(&line, &positions);
            assert_eq!(field.seed(), seed);
            field
                .slots
                .iter()
                .map(|s| (s.car, s.state))
                .collect::<Vec<_>>()
        };
        let first = slots(0x5eed);
        let all: std::collections::HashSet<_> = (0..64).map(&mut slots).collect();
        assert!(all.len() > 4, "{all:?}");
        assert_eq!(slots(0x5eed), first);
    }

    /// 0x404860: the team mate lets the player past from
    /// team_mate_yield_distance; nobody else does.
    #[test]
    fn the_team_mate_yields_to_the_player() {
        use crate::ai_teams::Specials;
        let yields = |reference: usize, mate: Option<usize>| {
            let (field, line, positions) = conveyor_field(8, reference);
            let mut field = field.with_teams(&line, Specials::of_cars(&[], mate), &positions);
            field.lapping_yield();
            (0..8)
                .filter(|&i| field.records[i].backwards)
                .collect::<Vec<_>>()
        };
        // The player runs 10 m, then 20 m, then 30 m behind the team mate.
        assert_eq!(yields(3, Some(2)), [2]);
        assert_eq!(yields(3, Some(1)), [1]);
        assert!(yields(3, Some(0)).is_empty());
        // The player ahead, and no team mate.
        assert!(yields(3, Some(4)).is_empty());
        assert!(yields(3, None).is_empty());
    }

    #[test]
    fn race_order_puts_finished_cars_first_by_finish_time() {
        // Cars 2 and 3 finished (3 first); 0 retired with a frozen distance
        // ahead of the running car 1's: it ranks by that distance.
        let distances = [900., 300., 200., 50.];
        let finishes = [None, None, Some(90.), Some(80.)];
        assert_eq!(race_order(&distances, &finishes), [3, 2, 0, 1]);
        // Nobody finished (a time-limited race): progress alone.
        assert_eq!(race_order(&distances, &[]), [0, 1, 2, 3]);
    }

    #[test]
    fn class_places_count_within_each_class() {
        let order = [3, 2, 1, 0, 4];
        // Unclassed: the overall place.
        assert_eq!(class_places(&order, &[]), [3, 2, 1, 0, 4]);
        // Classes 1 and 2 count apart; 7 clamps to 5 and -1 to 0.
        assert_eq!(class_places(&order, &[1, 2, 1, 2, 7]), [1, 1, 0, 0, 0]);
        assert_eq!(class_places(&order, &[-1, 0, 5, 7, 0]), [1, 0, 1, 0, 2]);
    }

    /// 0x9094F0: a car just behind the reference is a lap minus the gap ahead
    /// on a circuit and at a negative distance on a run.
    #[test]
    fn track_distance_is_signed_on_a_run() {
        assert_eq!(track_ahead(-30., 1000., false), 970.);
        assert_eq!(track_ahead(-30., 1000., true), -30.);
        assert_eq!(track_ahead(2040., 1000., false), 40.);
        assert_eq!(track_ahead(40., 1000., true), 40.);
    }

    /// A point-to-point run measures race distance in progress metres from
    /// its start gate, with the start-to-finish distance as its length
    /// (route +0x70); cars behind the start gate are at negative distance.
    #[test]
    fn progress_metric_on_a_point_to_point_run() {
        use grid_formats::progress::{Gate, Progress, Route, Split, SplitKind, TrackKind};
        // AI line from x = -50 to 1050; gates every 50 m from 0 to 1000 whose
        // progress distance runs 1.1 times the line.
        let line = Line::test_polyline((0..=110).map(|i| [i as f32 * 10. - 50., 0., 0.]).collect(), true);
        let gate = |x: f32| Gate {
            distance: 1.1 * x,
            left: [x, 0., -5.],
            right: [x, 0., 5.],
        };
        let run = |kind, splits: Vec<Split>| Progress {
            kind,
            total_distance: 1100.,
            gates: (0..=20).map(|i| gate(i as f32 * 50.)).collect(),
            points: Vec::new(),
            routes: vec![Route { splits, reverse: false }],
        };
        let splits = || {
            vec![
                Split { kind: SplitKind::Start, gate: 0 },
                Split { kind: SplitKind::Finish, gate: 20 },
            ]
        };
        let m = Metric::new(&line, &run(TrackKind::PointToPoint, splits())).unwrap();
        assert_eq!(m.total, 1100.);
        let at = |x: f64| m.map(x + 50.);
        assert!(at(0.).abs() < 1e-3);
        assert!((at(500.) - 550.).abs() < 1e-3);
        assert!((at(1000.) - 1100.).abs() < 1e-3);
        assert!((at(-20.) + 22.).abs() < 1e-3, "behind the start: {}", at(-20.));
        // A run over the first 400 m of the same 1100 m line: the expected
        // arc comes from the run, not the whole line.
        let short = Progress {
            total_distance: 440.,
            gates: (0..=8).map(|i| gate(i as f32 * 50.)).collect(),
            routes: vec![Route {
                splits: vec![
                    Split { kind: SplitKind::Start, gate: 0 },
                    Split { kind: SplitKind::Finish, gate: 8 },
                ],
                reverse: false,
            }],
            ..run(TrackKind::PointToPoint, Vec::new())
        };
        let m = Metric::new(&line, &short).expect("short run");
        assert_eq!(m.knots.len(), 9);
        assert!((m.map(450.) - 440.).abs() < 1e-3);
        // Not a run prepared by load_route (no start split at gate 0), a
        // circuit on an open line, a run on a closed line: no metric.
        assert!(Metric::new(&line, &run(TrackKind::PointToPoint, splits().into_iter().skip(1).collect())).is_none());
        assert!(Metric::new(&line, &run(TrackKind::Circuit, splits())).is_none());
        let closed = Line::test_polyline((0..=110).map(|i| [i as f32 * 10. - 50., 0., 0.]).collect(), false);
        assert!(Metric::new(&closed, &run(TrackKind::PointToPoint, splits())).is_none());
    }

    #[test]
    fn manager_keeps_ticking_after_the_reference_retires() {
        // Reference (car 11) retired, the field still racing.
        let mut field = [true; 12];
        field[11] = false;
        assert!(manager_ticks(field.into_iter()));
        assert!(manager_ticks([false, true].into_iter()));
        assert!(!manager_ticks([false; 12].into_iter()), "nobody racing");
        assert!(!manager_ticks(std::iter::empty()));
    }

    /// Runner 0x408E50: a trigger that takes over re-arms the one selected
    /// before it (0x4060D0), and an event under way (state 3) stops the
    /// triggers and their timers.
    #[test]
    fn a_trigger_taking_over_rearms_the_old_one_and_an_event_stops_the_timers() {
        let (mut field, line, positions) = conveyor_field(8, 7);
        let trigger = |name: &str, event, ahead: [f32; 2]| ai::Trigger {
            name: name.into(),
            priority: 0,
            min_distance: 1.,
            max_distance: 0.,
            min_race_distance: 0.,
            min_event_separation: 500.,
            min_time: 0.,
            min_distance_ahead: ahead[0],
            max_distance_ahead: ahead[1],
            select_closest: false,
            max_events: 10,
            // Every weight starts at half of 1 - mistakes, so 2 takes every car.
            chance: 2.,
            affect_higher_classes: true,
            use_time_limit: false,
            events: vec![event],
            positions: Vec::new(),
        };
        let event = |name: &str| ai::Event {
            name: name.into(),
            min_speed: 30.,
            tyre_smoke: true,
            max_active_time: 60.,
            message_type: 0,
            kind: EventKind::BlowTyre,
        };
        // Nobody is far enough ahead for the first trigger any more.
        field.data.choreographer.events = vec![event("major"), event("minor")];
        field.data.choreographer.triggers =
            vec![trigger("major", 0, [900., 950.]), trigger("minor", 1, [0., 200.])];
        field.mistakes = vec![0.; 8];
        field.reset(&line, &positions);
        field.selected_trigger = Some(0);
        let place: Vec<usize> = (0..8).collect();
        let mut cars: Vec<Car> = positions
            .iter()
            .map(|&position| Car {
                position,
                velocity: [40., 0., 0., 0.],
                racing: true,
                finish: None,
                damage: 0.,
                driver: None,
            })
            .collect();
        // One tick arms both triggers without a selection, the next selects.
        field.events(&mut cars, &place, 100., 0.1);
        assert!(field.triggers.iter().all(|t| t.pending.is_some()));
        assert!(field.running.is_none());
        field.events(&mut cars, &place, 100., 0.1);
        assert_eq!(field.running.map(|r| (r.trigger, r.state)), Some((1, 3)));
        assert_eq!(field.selected_trigger, Some(1));
        assert!(field.triggers[0].pending.is_none(), "the old trigger waits for its next window");
        assert_eq!(field.smoking, None, "the event marks its car from its first own step");
        field.events(&mut cars, &place, 100., 0.);
        assert_eq!(field.smoking, field.running.map(|r| r.car));
        // Two seconds of event: no roll, no timer.
        let timer = field.triggers[0].timer;
        for _ in 0..15 {
            field.events(&mut cars, &place, 100., 0.1);
        }
        assert_eq!(field.triggers[0].timer, timer);
        assert!(field.triggers[0].pending.is_none());
        for _ in 0..10 {
            field.events(&mut cars, &place, 100., 0.1);
        }
        assert!(field.running.is_none());
        assert_eq!(field.smoking, None);
        assert_eq!(field.triggers[1].successes, 1);
        assert_eq!(field.triggers[0].count, 2, "it rolls again after the event");
    }

    /// 0x404F40: the race mode comes before the 24 Hours, that before the format.
    #[test]
    fn each_race_asks_for_the_rules_of_its_format() {
        assert_eq!(rules_name(Kind::Race, None), "circuit");
        for format in ["single_demolition_race", "drift_battle", "pro_touge", "midnight_touge"] {
            assert_eq!(rules_name(Kind::Race, Some(format)), format);
            assert_eq!(rules_name(Kind::FirstRace, Some(format)), "first_race");
        }
        assert_eq!(rules_name(Kind::LeMans24, None), "le_mans");
        assert_eq!(rules_name(Kind::TestDrive, None), "test_drive");
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT"]
    fn the_shipped_rules_differ_by_format() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let load = |kind, format| {
            let name = rules_name(kind, format);
            Data::load_for(&root, &Settings::default(), name).unwrap().choreographer
        };
        let race = load(Kind::Race, None);
        let c = race.conveyor.unwrap();
        assert_eq!((c.min_grid_size, c.backwards_multiple, c.forwards_place), (6, 0.7, [2, 3]));
        let derby = load(Kind::Race, Some("single_demolition_race"));
        let c = derby.conveyor.unwrap();
        assert_eq!((c.min_grid_size, c.backwards_multiple, c.forwards_place), (10, 0.5, [2, 8]));
        assert!(race.manager.lapping_yield_distance > 0. && derby.triggers.len() == 3);
        for format in ["pro_touge", "midnight_touge", "drift_battle"] {
            let touge = load(Kind::Race, Some(format));
            assert!(touge.manager.enable && touge.conveyor.is_none(), "{format}");
            assert!(touge.triggers.is_empty() && touge.events.is_empty(), "{format}");
            assert_eq!(touge.manager.race_start_distance, [0.; 2], "{format}");
        }
        let removes = |kind, format| {
            let m = load(kind, format).manager;
            m.remove_unsafe_retires.then_some([m.removal_distance_track, m.removal_distance_crow])
        };
        for (kind, format) in [
            (Kind::Race, None), (Kind::Race, Some("drift_battle")), (Kind::FirstRace, None), (Kind::LeMans24, None),
        ] {
            assert_eq!(removes(kind, format), Some([350., 125.]), "{kind:?} {format:?}");
        }
        for format in ["single_demolition_race", "pro_touge", "midnight_touge", "drift_grand_prix", "drift_freestyle"] {
            assert_eq!(removes(Kind::Race, Some(format)), None, "{format}");
        }
        let day = load(Kind::LeMans24, None);
        assert!(day.triggers.len() == 3 && day.triggers.iter().all(|t| t.use_time_limit));
        let first = load(Kind::FirstRace, None);
        assert!(first.conveyor.is_none() && first.triggers.len() == 3);
        assert!(!load(Kind::TestDrive, None).manager.enable);
    }

    /// 0x4047E0 and 0x401CB0: a rival that has retired and stopped goes once
    /// the player is beyond both distances; the San Francisco recordings show
    /// 128 m straight with 444 m of track, and 340 m of track with 340 m straight.
    #[test]
    fn a_wreck_goes_once_the_player_is_far_away_both_ways() {
        let points = |f: fn(f32) -> [f32; 3]| (0..200).map(|i| f(i as f32 * 10.)).collect::<Vec<_>>();
        // 2 km out and back, 100 m apart: near in a straight line, far along the track.
        let hairpin = points(|s| if s < 1000. { [s, 0., 0.] } else { [2000. - s, 0., 100.] });
        let line = Line::test_polyline(hairpin, false);
        let (mut field, _, positions) = conveyor_field(8, 7);
        field.length = f64::from(line.length);
        let m = &mut field.data.choreographer.manager;
        m.remove_unsafe_retires = true;
        (m.removal_distance_track, m.removal_distance_crow) = (350., 125.);
        let at = |position: [f32; 3], racing| Car {
            position, velocity: [0.; 4], racing, finish: None, damage: 0., driver: None,
        };
        let wreck = [500., 0., 0.];
        // Whether the wreck goes with the player at `player`, after its retirement there.
        let goes = |field: &mut Field, player: [f32; 3], beside: bool| {
            field.reset(&line, &positions);
            field.removals.clear();
            field.wreck(&line, 1, &at(wreck, true), player, false, false);
            assert!(field.removals.is_empty(), "it races");
            field.wreck(&line, 1, &at(wreck, false), player, true, beside);
            assert!(field.removals.is_empty(), "retired this tick");
            field.wreck(&line, 1, &at(wreck, false), player, true, beside);
            let gone = field.removals == [1];
            field.removals.clear();
            field.wreck(&line, 1, &at(wreck, false), player, true, beside);
            assert!(!gone || field.removals.is_empty(), "only once");
            gone
        };
        assert!(!goes(&mut field, [509., 0., 0.], false), "9 m away");
        assert!(!goes(&mut field, [840., 0., 0.], false), "340 m along the track");
        assert!(goes(&mut field, [860., 0., 0.], false), "360 m ahead");
        assert!(goes(&mut field, [140., 0., 0.], false), "360 m behind");
        // On the way back: the track is long, the straight line decides.
        assert!(!goes(&mut field, [570., 0., 100.], false), "122 m straight");
        assert!(goes(&mut field, [580., 0., 100.], false), "128 m straight");
        assert!(!goes(&mut field, [860., 0., 0.], true), "it stands at its retire point");
        field.data.choreographer.manager.remove_unsafe_retires = false;
        assert!(!goes(&mut field, [860., 0., 0.], false), "a derby keeps its wrecks");
        // A car that finished before it stopped stays.
        field.data.choreographer.manager.remove_unsafe_retires = true;
        field.reset(&line, &positions);
        for _ in 0..3 {
            let car = Car { finish: Some(90.), ..at(wreck, false) };
            field.wreck(&line, 1, &car, [860., 0., 0.], true, false);
        }
        assert!(field.removals.is_empty());
    }

    /// A `use_time_limit` trigger (the 24 Hours) opens its windows and counts
    /// its pauses in race seconds, whatever distance the player has covered.
    #[test]
    fn a_timed_trigger_follows_the_race_clock() {
        let (field, line, positions) = conveyor_field(8, 7);
        let mut field = field.with_time_limit(100.);
        field.data.choreographer.events = vec![ai::Event {
            name: "tyre".into(),
            min_speed: 0.,
            tyre_smoke: false,
            max_active_time: 60.,
            message_type: 0,
            kind: EventKind::BlowTyre,
        }];
        field.data.choreographer.triggers = vec![ai::Trigger {
            name: "timed".into(),
            priority: 0,
            min_distance: 20.,
            max_distance: 0.,
            min_race_distance: 0.,
            min_event_separation: 30.,
            min_time: 1.,
            min_distance_ahead: -1000.,
            max_distance_ahead: 1000.,
            select_closest: false,
            max_events: 2,
            chance: 2.,
            affect_higher_classes: true,
            use_time_limit: true,
            events: vec![0],
            positions: Vec::new(),
        }];
        field.mistakes = vec![0.; 8];
        field.reset(&line, &positions);
        let mut cars: Vec<Car> = positions
            .iter()
            .map(|&position| Car {
                position,
                velocity: [40., 0., 0., 0.],
                racing: true,
                finish: None,
                damage: 0.,
                driver: None,
            })
            .collect();
        let mut starts = Vec::new();
        for tick in 1..=1000 {
            field.tick(&line, &mut cars, 0.1);
            if field.log.iter().any(|l| l.starts_with("event=tyre") && l.contains(" start ")) {
                starts.push(tick as f32 * 0.1);
            }
        }
        // Two windows of 40 s from second 20 on.
        assert_eq!(starts.len(), 2, "{starts:?}");
        assert!((20. ..21.).contains(&starts[0]) && (60. ..61.).contains(&starts[1]), "{starts:?}");
    }

    #[test]
    fn runner_aborts_a_pending_event_without_the_same_selection() {
        let key = (1, 2, 3);
        assert!(!runner_aborts(None, Some(key)));
        assert!(!runner_aborts(Some((1, key)), Some(key)));
        assert!(runner_aborts(Some((1, key)), Some((1, 2, 4))));
        assert!(runner_aborts(Some((1, key)), None), "no selection aborts too");
        // An executing (3) event is never aborted.
        assert!(!runner_aborts(Some((3, key)), None));
        assert!(!runner_aborts(Some((3, key)), Some((0, 0, 0))));
    }

    #[test]
    fn race_start_and_off_line_grip() {
        let m = ai::Manager {
            enable: true,
            race_start_distance: [100., 750.],
            race_start_factor: [1.05, 1.25],
            min_distance_offline: 0.,
            max_distance_offline: 4.,
            max_assist_inside: 0.25,
            max_assist_outside: 0.5,
            min_curve_offline: 0.001,
            ..ai::Manager::default()
        };
        assert_eq!(grip_factor(&m, 30., 500., 2., 0.01), 1.25);
        assert_eq!(grip_factor(&m, 9., 500., 2., 0.01), 1.);
        // Right-hand bend (curvature > 0): right of the line (positive) is inside.
        assert_eq!(grip_factor(&m, 30., 1000., 2., 0.01), 1.125);
        assert_eq!(grip_factor(&m, 30., 1000., -2., 0.01), 1.25);
        assert_eq!(grip_factor(&m, 30., 1000., -6., 0.01), 1.5);
        assert_eq!(grip_factor(&m, 30., 1000., 2., 0.0005), 1.);
    }

    #[test]
    fn settings_parse_and_print() {
        let s = Settings::parse("difficulty = 0.8, catchup=off\nmistakes = off # x").unwrap();
        assert_eq!(s.difficulty, 0.8);
        assert_eq!(s.catch_up, None);
        assert!(s.choreographer && !s.mistakes);
        assert_eq!(Settings::parse(&s.to_string()).unwrap(), s);
        assert_eq!(
            Settings::parse("catchup=on").unwrap().catch_up.as_deref(),
            Some(DEFAULT_CATCH_UP)
        );
        // 0x5D5530: star level + 1, whatever the order of the items.
        let name = |s: &str| Settings::parse(s).unwrap().catch_up.unwrap();
        assert_eq!(name("catchup=on, difficulty=0.506"), "rd_1_star");
        assert_eq!(name("difficulty=0.706, catchup=on"), "rd_3_star");
        assert_eq!(name("difficulty=1"), "rd_6_star");
        assert_eq!(name("catchup=touge"), "rd_2_star_touge");
        assert_eq!(name("catchup=h2h"), "gw_2_star_h2h");
        assert_eq!(name("catchup=h2h, difficulty=1"), "gw_6_star_h2h");
        assert_eq!(name("catchup=gw_4_star_h2h"), "gw_4_star_h2h");
        assert_eq!(Settings::parse("").unwrap(), Settings::default());
        assert!(Settings::parse("difficulty=2").is_err());
        assert!(Settings::parse("speed=1").is_err());
        assert!(Settings::parse("mistakes=maybe").is_err());
    }

    /// Every shipped circuit route maps its AI line onto the progress track:
    /// the finish gate is distance 0, the map rises along the line, and
    /// every kept gate lands on its own progress distance.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT"]
    fn progress_metric_on_every_circuit() {
        use grid_formats::progress::TrackKind;
        let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
        let root = Path::new(&root);
        let (mut circuits, mut mapped, mut runs, mut runs_mapped) = (0, 0, 0, 0);
        let dirs = |p: &Path| -> Vec<std::path::PathBuf> {
            let mut v: Vec<_> = std::fs::read_dir(p)
                .map(|d| d.filter_map(|e| Some(e.ok()?.path())).collect())
                .unwrap_or_default();
            v.sort();
            v
        };
        for region in dirs(&root.join("tracks")) {
            for track in dirs(&region) {
                for dir in dirs(&track) {
                    let name = dir.file_name().unwrap().to_string_lossy().into_owned();
                    if !name.starts_with("route_") || !dir.join("ai_track.xml").exists() {
                        continue;
                    }
                    let path = format!(
                        "tracks/{}/{}/{name}",
                        region.file_name().unwrap().to_string_lossy(),
                        track.file_name().unwrap().to_string_lossy()
                    );
                    let Ok(route) = crate::route::Route::new(&path) else {
                        continue;
                    };
                    let Ok(prepared) = crate::lap_progress::load_route(root, &route) else {
                        continue;
                    };
                    let progress = prepared.progress;
                    if progress.kind == TrackKind::PointToPoint {
                        let Ok(line) = Line::load_route(root, &route) else {
                            continue;
                        };
                        runs += 1;
                        let Some(m) = Metric::new(&line, &progress) else {
                            eprintln!("{path}: no run metric");
                            continue;
                        };
                        runs_mapped += 1;
                        assert!(m.knots.windows(2).all(|w| w[1].0 > w[0].0 && w[1].1 > w[0].1));
                        let on = |g| m.map(f64::from(line.arc(gate_centre(g))));
                        let finish = on(progress.gates.last().unwrap());
                        assert!((on(&progress.gates[0])).abs() < 1e-6, "{path}");
                        assert!((finish - m.total).abs() < 5., "{path}: finish at {finish:.1} of {:.1}", m.total);
                        eprintln!(
                            "{path}: run line {:.0} m, progress {:.0} m, {} knots of {} gates",
                            m.line_length,
                            m.total,
                            m.knots.len(),
                            progress.gates.len()
                        );
                        continue;
                    }
                    if progress.kind != TrackKind::Circuit || progress.gates.len() < 20 {
                        continue;
                    }
                    let Ok(line) = Line::load_route(root, &route) else {
                        continue;
                    };
                    circuits += 1;
                    let Some(m) = Metric::new(&line, &progress) else {
                        eprintln!("{path}: no progress metric");
                        continue;
                    };
                    mapped += 1;
                    let gates = progress.gates.len();
                    assert!(
                        m.knots.len() * 4 >= gates * 3,
                        "{path}: {} knots of {gates} gates",
                        m.knots.len()
                    );
                    assert!(
                        m.knots
                            .windows(2)
                            .all(|w| w[1].0 > w[0].0 && w[1].1 > w[0].1)
                    );
                    let on = |g| m.map(f64::from(line.arc(gate_centre(g))));
                    let d0 = f64::from(progress.gates[0].distance);
                    assert!((on(&progress.gates[0]) - d0).abs() < 1e-6);
                    let unwrap = |d: f64| if d < d0 { d + m.total } else { d };
                    let kept = m.knots.len() - 2;
                    let near = progress.gates[1..]
                        .iter()
                        .filter(|g| (on(g) - unwrap(f64::from(g.distance))).abs() < 0.01)
                        .count();
                    assert!(near >= kept, "{path}: {near} gates on their distance, {kept} knots");
                    eprintln!(
                        "{path}: line {:.0} m, progress {:.0} m, {kept} of {} gates",
                        m.line_length,
                        m.total,
                        gates - 1
                    );
                }
            }
        }
        assert!(
            circuits > 20 && mapped == circuits,
            "{mapped} of {circuits} circuits mapped"
        );
        assert!(runs > 0 && runs_mapped == runs, "{runs_mapped} of {runs} runs mapped");
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT"]
    fn shipped_pacing_data() {
        let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
        let data = Data::load(Path::new(&root), &Settings::default()).unwrap();
        let c = data.catch_up.unwrap();
        assert_eq!((c.min_distance, c.max_distance), (50., 200.));
        // rd_2_star, the Normal Race Day config (F439).
        assert_eq!(c.power_at_max_distance, 0.45);
        assert!(c.reverse_enabled && c.use_lead_for_max_distance && !c.player_catchup);
        let chor = &data.choreographer;
        assert!(chor.manager.enable);
        assert_eq!(chor.manager.race_start_factor, [1.05, 1.25]);
        assert_eq!(chor.rev_length, 10.);
        let belt = chor.conveyor.as_ref().unwrap();
        assert_eq!((belt.min_grid_size, belt.forwards_multiple), (6, 1.1));
        assert_eq!(belt.backwards_place, [0, 1]);
        let names: Vec<&str> = chor.triggers.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(
            names,
            ["mechanical_failures", "major_errors", "minor_errors"]
        );
        assert_eq!(chor.triggers[1].positions, [(0, 0.33), (1, 0.66)]);
        assert_eq!(chor.triggers[2].max_events, 100);
        let lock = &chor.events[chor.triggers[2].events[0]];
        assert_eq!(
            lock.kind,
            EventKind::Mistake {
                id: crate::ai_driver::BRAKE_LOCK,
                timeout: 60.
            }
        );
        assert_eq!(lock.min_speed, 30.);
        // `common.message_type` (0x402830): the events' AIChoreographerEvent types.
        let types: Vec<(&str, u8)> = chor
            .events
            .iter()
            .map(|e| (e.name.as_str(), e.message_type))
            .collect();
        assert_eq!(
            types,
            [
                ("powerout_spin", 4),
                ("brake_spin", 3),
                ("blow_tyre_slow", 1),
                ("blow_tyre_fast", 1),
                ("blow_engine_slight", 2),
                ("blow_engine_total", 2),
                ("brake_lock", 7)
            ]
        );
        let smoky: Vec<&str> =
            chor.events.iter().filter(|e| e.tyre_smoke).map(|e| e.name.as_str()).collect();
        assert_eq!(
            smoky,
            ["powerout_spin", "brake_spin", "blow_tyre_slow", "blow_tyre_fast", "brake_lock"]
        );
        let s5 = ai::catch_up(
            &binxml::read(&grid_formats::game_fs::read(Path::new(&root).join("ai/catchup.xml")).unwrap())
                .unwrap(),
            "rd_5_star",
        )
        .unwrap()
        .unwrap();
        assert!(!s5.enabled && s5.reverse_enabled);
    }
}
