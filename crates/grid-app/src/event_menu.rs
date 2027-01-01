//! Event selection before the race (docs/EVENT_MENU.md): the original's Race
//! Day screen `f_m_selectrace` (`ScreenGarageFreeRaceSelect`, states.bin [D]:
//! buttons discipline, car, track_select, track_type, laps, team), then the
//! race process with its Race Options front end (`f_m_event_options`).
//!
//! - Disciplines, their cars and track pools come from the user's
//!   `database.bin` (`free_race_discipline`, `free_race_restrictions`,
//!   `free_race_track_pool`, `track_model`, `free_race_times`) and their
//!   names from `language_eng.lng` (`db_<name_string_id>`) [D]. The port
//!   offers the disciplines it can run, the routes it has raced and the
//!   cars it can race; Race and Time Trial (the launchers' events) are
//!   AUTHORED entries. Opponents and Direction rows are AUTHORED; the
//!   panel is the pause menu's AUTHORED look.
//! - Difficulty, Grid Position and Driver Assists are on a separate Race
//!   Options page (`f_m_event_options` [D]) before the race builds its grid.
//! - The choice is saved in `<data dir>/settings.ini` `[event]` (read only
//!   here, so the launchers' profiles are unaffected) and written as a
//!   settings profile `<data dir>/event-menu.ini` equal to the launchers'
//!   `settings/*.ini` for the same event.
//! - Screens end with exit codes [`MENU_GO`] and [`BACK_TO_MENU`]. On the
//!   desktop `grid-app --menu` shows the menu and the race in one window, each
//!   its own app ([`screen_app`], `crate::race_app`) attached by the host in
//!   front_end_host.rs (docs/FRONT_END_FLOW.md section 5);
//!   `GRID_FRONT_END=processes` keeps [`supervise`], one process per screen.
//!   Android runs the same host in its one activity. Leaving a race that was started
//!   from the menu (results Continue/Exit, Retire, Finish Test Drive) returns
//!   here, as the original's `end_race_finish_race` returns to its front end.
use crate::pause_menu::{Labels, Nav, Repeat, View};
use crate::settings::GridOption;
use bevy::prelude::*;
use grid_tools::car::Car;
use grid_tools::route;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

#[path = "race_for_two.rs"]
#[cfg_attr(target_os = "android", allow(dead_code))]
mod two;

/// Exit code of the menu process: the event profile is written, start it.
pub const MENU_GO: i32 = 20;
/// Exit code of a race started from the menu: back to the menu.
pub const BACK_TO_MENU: i32 = 21;
/// Set by the one-window host when Race Day opens under the main menu
/// (front_end_host.rs `run_main_menu`, home Career): Back then leaves to the
/// main menu instead of asking to close the game.
pub static UNDER_MAIN_MENU: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
/// The event profile the menu writes into the data dir.
pub const PROFILE: &str = "event-menu.ini";
/// Android, before the one-window host: present when the next start was the
/// chosen race. No longer written; an old build's leftover is removed.
#[cfg(target_os = "android")]
const OLD_GO_MARKER: &str = "event-menu.go";
/// Android, developer builds: the next start's arguments, one per line, for
/// an unattended bench run (tools/android_bench.ps1; consumed on start).
#[cfg(target_os = "android")]
pub const BENCH_ARGS: &str = "bench-args.txt";

/// The arguments in a bench file: one per line, blank lines and `#` comments
/// skipped.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
fn bench_args(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(String::from)
        .collect()
}

/// Developer bench lines `env NAME=VALUE` (`android_bench.ps1 -SetEnv`): the
/// phone has no shell environment, so they set a developer switch such as
/// `GRID_PERF_TIMING`; the other lines are the arguments.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
fn bench_split(lines: Vec<String>) -> (Vec<String>, Vec<(String, String)>) {
    let mut env = Vec::new();
    let mut args = Vec::new();
    for line in lines {
        match line.strip_prefix("env ").and_then(|v| v.trim().split_once('=')) {
            Some((name, value)) if name.starts_with("GRID_") => {
                env.push((name.to_string(), value.to_string()));
            }
            _ => args.push(line),
        }
    }
    (args, env)
}

/// Laps a lapped event offers (AUTHORED range; the original's free-race
/// lap choices are not decoded).
pub const MAX_LAPS: u32 = 10;
/// The key of the Custom Race: any car on any track. The launchers' race
/// and the Viper race were entries of their own ([`OLD_RACES`]).
pub const CUSTOM_RACE: &str = "custom_race";
/// `[event] type` of the two entries the Custom Race replaced. Settings
/// files that name them open it, with the opponents in the player's car.
const OLD_RACES: [&str; 2] = ["race", "race_viper"];

/// What a layout's own files allow (`course`); never decided by a name.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Course {
    /// A closed lap.
    #[default]
    Circuit,
    /// A road from a start to a finish, `both` ways if the files hold both.
    Road { both: bool },
    /// No lap and no racing line: a drift area.
    DriftArea,
}

/// The opponents' cars of a Custom Race.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Rivals {
    #[default]
    Class,
    Same,
    Mixed,
}

impl Rivals {
    const MENU: [Self; 3] = [Self::Class, Self::Same, Self::Mixed];

    fn key(self) -> &'static str {
        match self {
            Self::Class => "class",
            Self::Same => "same",
            Self::Mixed => "mixed",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Class => "Same class",
            Self::Same => "Same car",
            Self::Mixed => "Mixed",
        }
    }
}

/// A Custom Race as it starts: the layout's course, its field size and the
/// opponents' cars (none: the player's car).
struct CustomRun {
    course: Course,
    opponents: usize,
    cars: Vec<String>,
    /// `driver.id` of each opponent; empty without the database.
    drivers: Vec<i32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Any car on any track (AUTHORED entry, docs/EVENT_MENU.md "Custom
    /// Race"): a race, a duel on a road, or a run in a drift area.
    Custom,
    /// Solo laps with personal bests (AUTHORED entry; the original's Time
    /// Trial is a separate main-menu mode).
    TimeTrial,
    /// A circuit series of the free race (`single_race`, docs/SERIES.md).
    Series,
    DriftBattle,
    DriftGp,
    Freestyle,
    /// Midnight Touge: one run, either direction.
    Touge,
    /// Pro Touge: two runs, downhill then uphill (F412, docs/TOUGE.md).
    ProTouge,
    /// Demolition Derby: the stadium laps with disqualification (F421,
    /// docs/DEMOLITION_DERBY.md).
    Demolition,
    /// The 24 Hours of Le Mans (free race `Le_Mans`): a time-limited race of
    /// `free_race_times` minutes on Circuit de la Sarthe (docs/LE_MANS.md).
    LeMans,
    /// A race of two games, hosted or joined (`race_for_two.rs`).
    Two,
}

/// One layout a discipline offers.
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub route: String,
    /// Venue (Location) and layout (Route) names.
    pub venue: String,
    pub name: String,
    /// Authored Race Day layout-art key, from `track_model.minimap_file_string`.
    minimap: Option<String>,
    /// The Custom Race's rule for the layout, and its grid places.
    pub course: Course,
    pub slots: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct EventType {
    pub kind: Kind,
    /// `[event] type`: the `free_race_discipline` name, or `race` /
    /// `time_trial`.
    pub key: String,
    pub label: String,
    pub layouts: Vec<Layout>,
    /// Car stems the player may choose.
    pub cars: Vec<String>,
    pub default_laps: Option<u32>,
    /// Opponents: (most, default).
    pub opponents: Option<(usize, usize)>,
    /// Freestyle: `free_race_times` minutes with their labels.
    pub times: Vec<(u32, String)>,
    /// Touge: downhill (subroute 0) or uphill (1).
    pub directions: bool,
    /// A series whose fields still hold cars that cannot race
    /// (`series::is_experimental`; none since F420): the race runs with
    /// GRID_SERIES_EXPERIMENTAL=1.
    pub experimental: bool,
}

/// The player's livery in a saved Race Day setup.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Livery {
    Number(usize),
    Hero,
    Team,
}

impl Livery {
    fn from_file(stem: &str, file: &str) -> Option<Self> {
        if file.is_empty() || file.contains("_user") {
            return Some(Self::Team);
        }
        match file.strip_prefix(stem)?.strip_prefix('_')? {
            "hero" => Some(Self::Hero),
            digits => digits.parse().ok().map(Self::Number),
        }
    }

    fn read(value: &str) -> Self {
        match value {
            "hero" => Self::Hero,
            "user" => Self::Team,
            value => Self::Number(value.parse().unwrap_or(0)),
        }
    }

    fn key(self) -> String {
        match self {
            Self::Number(index) => index.to_string(),
            Self::Hero => "hero".into(),
            Self::Team => "user".into(),
        }
    }
}

/// A menu preference, distinct from the concrete subroute used for a race.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Direction {
    Random,
    Downhill,
    Uphill,
}

impl Direction {
    fn subroute(self) -> Option<u8> {
        match self {
            Self::Random => None,
            Self::Downhill => Some(0),
            Self::Uphill => Some(1),
        }
    }

    fn resolve(self, seed: u32) -> u8 {
        // StateMidnightTouge, docs/TOUGE.md §2: state 2 (reverse) above
        // 5, otherwise 3 (forward). The seed source is the menu's own.
        self.subroute().unwrap_or_else(|| u8::from(grid_tools::series::Mt::new(seed).range(0, 10) > 5))
    }
}

/// What the user picked (`[event]` keys).
#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    pub key: String,
    pub route: String,
    pub car: String,
    pub laps: u32,
    pub opponents: usize,
    pub minutes: u32,
    direction: Direction,
    /// Race Options Difficulty: the star level, 0 Basic .. 4 Extreme
    /// (`difficulty_1..5` [D]); the AI's `[ai] difficulty` is
    /// `flashback::AI_RATIOS[level]`.
    pub difficulty: usize,
    /// Race Options Grid Position (default Random, `default_index=3` [D]).
    pub grid: GridOption,
    pub livery: Livery,
    /// The opponents' cars of a Custom Race.
    pub rivals: Rivals,
}

impl Default for Choice {
    fn default() -> Self {
        Self {
            key: String::new(),
            route: String::new(),
            car: String::new(),
            laps: 0,
            opponents: 0,
            minutes: 0,
            direction: Direction::Random,
            difficulty: NORMAL,
            grid: GridOption::default(),
            livery: Livery::Number(0),
            rivals: Rivals::Class,
        }
    }
}

/// The settings values of the star levels; the screen's labels are
/// `difficulty_1..6` (Basic, Normal, Serious, Savage, Extreme, Ninja) [D].
const DIFFICULTIES: [&str; 6] = ["basic", "normal", "serious", "savage", "extreme", "ninja"];
/// Normal, the launchers' `[ai] difficulty = 0.606` (AI_RATIOS[1]).
const NORMAL: usize = 1;
/// Levels offered while Ninja is locked: the original lists
/// `difficulty_1..5`, and all six once the career unlocks Ninja
/// (`unlockedDifficulty` [D], `Career::unlocked_difficulties`).
const OFFERED_DIFFICULTIES: usize = 5;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Catalog {
    pub types: Vec<EventType>,
    /// Car stem -> the liveries only mods supply (number, mod folder name);
    /// the Livery row offers them after the original 00.
    pub extra_liveries: BTreeMap<String, Vec<(usize, String)>>,
    stock_liveries: BTreeMap<String, BTreeMap<String, Vec<LiveryRow>>>,
    car_labels: BTreeMap<String, String>,
    /// Car stem -> `vehicle_class_id`.
    classes: BTreeMap<String, i32>,
    /// The original's free-race drivers and, for larger fields than those
    /// (AUTHORED), the career's drivers for hire.
    drivers: [Vec<i32>; 2],
    team_design: Option<crate::team_livery::Design>,
    /// The world records of the layouts: route -> car stem -> seconds.
    records: BTreeMap<String, BTreeMap<String, f64>>,
}

type LiveryRow = (Livery, String);

/// The language text of `id`, or `fallback` when the file lacks it.
fn label(labels: &Labels, id: &str, fallback: &str) -> String {
    let text = labels.get(id);
    if text == id {
        fallback.into()
    } else {
        text.into()
    }
}

/// Use the actual vehicle row: several vehicles can share a file stem.
pub(crate) fn vehicle_name(
    db: &grid_formats::database::Database,
    vehicle: &grid_formats::database::Row<'_>,
    labels: &Labels,
) -> Option<String> {
    let (make, model) = make_and_model(db, vehicle, labels)?;
    Some(make.map_or_else(|| model.clone(), |make| format!("{make} {model}")))
}

/// The two parts of [`vehicle_name`]; a few cars have no maker.
pub(crate) fn make_and_model(
    db: &grid_formats::database::Database,
    vehicle: &grid_formats::database::Row<'_>,
    labels: &Labels,
) -> Option<(Option<String>, String)> {
    let model_id = vehicle.int("vehicle_model_id")?;
    let model = db.table("vehicle_model")?.rows().find(|row| row.int("id") == Some(model_id))?;
    let language = labels.0.as_ref()?;
    let localized = |key: &str| {
        let prefixed = format!("db_{key}");
        language.get(&prefixed).or_else(|| language.get(key))
            .or_else(|| language.get(&prefixed.to_ascii_lowercase()))
            .map(str::trim).filter(|text| !text.is_empty())
    };
    let name = localized(model.text("name_string_id")?)?;
    let make = model.int("manufacturer_id")
        .and_then(|id| db.table("manufacturer")?.rows().find(|row| row.int("id") == Some(id)))
        .and_then(|row| row.text("name_string_id"))
        .and_then(localized);
    Some((make.map(str::to_owned), name.to_owned()))
}

/// Names of route folders from `track_model` and `track` [D].
#[derive(Default)]
struct Names {
    routes: std::collections::HashMap<String, RouteNames>,
}

struct RouteNames {
    /// The row's place in `track_model`.
    order: usize,
    track_type: Option<i32>,
    venue: String,
    layout: String,
    minimap: Option<String>,
}

impl Names {
    // A Race Day series already restricts the route to its own pool.
    // Do not filter that pool a second time by a historical AI survey.
    fn allows(&self, kind: Kind, route: &str) -> bool {
        let track_type = self.routes.get(route).and_then(|n| n.track_type);
        match kind {
            Kind::Series | Kind::DriftBattle | Kind::LeMans => track_type == Some(1),
            Kind::DriftGp => matches!(track_type, Some(1 | 2)),
            Kind::Touge | Kind::ProTouge => track_type == Some(2),
            Kind::Freestyle => track_type == Some(4),
            Kind::Demolition => track_type == Some(5),
            Kind::Custom | Kind::TimeTrial | Kind::Two => supported(kind, route),
        }
    }

    /// Every layout of the database, the venues in the order of their first
    /// row; without a database the surveyed circuits.
    fn all(&self) -> Vec<String> {
        if self.routes.is_empty() {
            return route::CIRCUITS.iter().map(|r| r.to_string()).collect();
        }
        let mut first: BTreeMap<&str, usize> = BTreeMap::new();
        for names in self.routes.values() {
            let at = first.entry(&names.venue).or_insert(names.order);
            *at = (*at).min(names.order);
        }
        let mut all: Vec<_> = self.routes.iter().collect();
        all.sort_by_key(|(_, names)| (first[names.venue.as_str()], names.order));
        all.into_iter().map(|(route, _)| route.clone()).collect()
    }

    fn layout(&self, labels: &Labels, route: &str) -> Layout {
        let parts: Vec<&str> = route.split('/').collect();
        let track = parts.get(2).copied().unwrap_or(route);
        let leg = parts.get(3).copied().unwrap_or("");
        match self.routes.get(route) {
            Some(names) => Layout {
                route: route.into(),
                venue: label(labels, &format!("db_{}", names.venue), &names.venue),
                name: label(labels, &format!("db_{}", names.layout), &names.layout),
                minimap: names.minimap.clone(),
                course: Course::Circuit,
                slots: 0,
            },
            None => Layout {
                route: route.into(),
                venue: track.replace('_', " "),
                name: leg.replace('_', " "),
                minimap: None,
                course: Course::Circuit,
                slots: 0,
            },
        }
    }
}

fn names(db: Option<&grid_formats::database::Database>) -> Names {
    let mut names = Names::default();
    let Some(db) = db else { return names };
    let (Some(models), Some(tracks)) = (db.table("track_model"), db.table("track")) else {
        return names;
    };
    for (order, m) in models.rows().enumerate() {
        let (Some(folder), Some(file), Some(leg), Some(name)) = (
            m.text("folder_string"),
            m.text("file_string"),
            m.text("route_string"),
            m.text("name_string_id"),
        ) else {
            continue;
        };
        let venue = tracks
            .rows()
            .find(|t| t.int("id") == m.int("track_id"))
            .and_then(|t| t.text("name_string_id"))
            .unwrap_or(file);
        names.routes.insert(
            format!("tracks/{folder}/{file}/{}", leg.to_ascii_lowercase()),
            RouteNames {
                order,
                track_type: m.int("track_type_id"),
                venue: venue.into(),
                layout: name.into(),
                minimap: m.text("minimap_file_string")
                    .filter(|key| !key.is_empty())
                    .map(str::to_ascii_lowercase),
            },
        );
    }
    names
}

impl Kind {
    /// The kind of a career event's `competition_format_id` [D
    /// competition_format: 1 single_race, 2 single_demolition_race,
    /// 3 drift_battle, 4 drift_grand_prix, 5 drift_freestyle, 6 pro_touge,
    /// 7 midnight_touge, 8 endurance, 9 head_to_head]; `None` for the formats
    /// no career event uses with a race of its own (8, 9).
    pub fn from_competition_format(format: i32) -> Option<Self> {
        Some(match format {
            1 => Kind::Series,
            2 => Kind::Demolition,
            3 => Kind::DriftBattle,
            4 => Kind::DriftGp,
            5 => Kind::Freestyle,
            6 => Kind::ProTouge,
            7 => Kind::Touge,
            _ => return None,
        })
    }
}

/// The Demolition Derby's stock car (`Stock_Car` discipline) [D].
pub(crate) const DEMOLITION_CAR: &str = "stk";

/// The team's design: the career's `own`, else the one that a new career starts with.
pub(crate) fn team_design(
    root: &Path,
    db: &grid_formats::database::Database,
    own: Option<grid_tools::career::TeamLivery>,
) -> Option<crate::team_livery::Design> {
    let mut catalogue = grid_tools::career::data::Catalogue::from_database(db).ok()?;
    if let Err(error) = catalogue.read_default_livery(root) {
        eprintln!("default livery: {error}");
    }
    let design = own.or_else(|| catalogue.start_livery())?;
    crate::team_livery::Design::from_choice(&catalogue.livery_choices, design)
}

/// The rules file of a format, if it has one of its own. A phone may lack it (docs/ANDROID_TRACKS.md).
pub(crate) fn rules_file(kind: Kind) -> Option<&'static str> {
    match kind {
        Kind::DriftBattle | Kind::DriftGp | Kind::Freestyle => Some("gameconfig/drift.xml"),
        Kind::Touge | Kind::ProTouge => Some("gameconfig/touge.xml"),
        Kind::Demolition => Some("gameconfig/demolition_derby.xml"),
        _ => None,
    }
}

impl Course {
    /// The original's format that a Custom Race runs as here; a lap needs none.
    pub(crate) fn format(self) -> Option<Kind> {
        match self {
            Self::Circuit => None,
            Self::Road { .. } => Some(Kind::Touge),
            Self::DriftArea => Some(Kind::Freestyle),
        }
    }

    /// Whether the installation has what that format needs beside the track; a phone may lack it
    /// (docs/ANDROID_TRACKS.md).
    pub(crate) fn runs(self, there: impl Fn(&str) -> bool) -> bool {
        self.format().is_none_or(|kind| {
            rules_file(kind).is_none_or(&there) && traffic_car(kind).is_none_or(|car| there(&format!("cars/{car}")))
        })
    }
}

/// The civilian car on the road of a format (docs/TOUGE.md "Traffic").
pub(crate) fn traffic_car(kind: Kind) -> Option<&'static str> {
    (kind == Kind::Touge).then_some(grid_tools::touge_traffic::MODEL)
}

/// Whether a discipline's field takes a car: the demolition stock car, else
/// the raceable cars (`series::is_raceable`).
pub(crate) fn runs_car(kind: Kind, stem: &str) -> bool {
    match kind {
        Kind::Demolition => stem == DEMOLITION_CAR,
        _ => grid_tools::series::is_raceable(stem),
    }
}

/// Surveyed routes for career events and standalone launcher modes.
/// Race Day disciplines have their own route pools and grid requirements.
pub(crate) fn supported(kind: Kind, route: &str) -> bool {
    match kind {
        Kind::Custom | Kind::TimeTrial | Kind::Two => route::CIRCUITS.contains(&route),
        Kind::Series | Kind::DriftBattle | Kind::DriftGp => {
            grid_tools::series::route_supported(route)
        }
        Kind::Freestyle => route.starts_with("tracks/japan/yokohama_docks/"),
        Kind::Touge | Kind::ProTouge => route::HARUNA_RACED.contains(&route),
        Kind::Demolition => {
            route == route::DETROIT_STADIUM || route == route::DETROIT_STADIUM_SHORT
        }
        Kind::LeMans => route == route::LE_MANS,
    }
}

/// Number of contiguous grid markers usable by the same reader as the
/// vehicle runtime. Only paired events require a second, reverse grid.
fn grid_capacity(root: &Path, path: &str, paired: bool) -> usize {
    use grid_formats::{game_fs, grid, pssg};
    let Ok(route) = route::Route::new(path) else { return 0 };
    if !game_fs::is_file(root.join(route.file("track.jpk")))
        || !game_fs::is_file(root.join(route.file("progress_track.xml")))
        || !game_fs::is_file(root.join(route.file("ai_track.xml")))
    {
        return 0;
    }
    let Ok(bytes) = game_fs::read(root.join(route.file("grids.pssg"))) else { return 0 };
    let Ok(tree) = pssg::read_tree(&bytes) else { return 0 };
    // A real opponent also needs AiData::load_named's per-vehicle lines.
    // A solo event with virtual scores only needs the player's slot.
    let limit = if game_fs::is_file(root.join(route.file("ai_vehicle_track.xml"))) {
        tree.nodes.len()
    } else {
        1
    };
    // read_slot may use an unnumbered group's slot for either subroute.
    // That is not a second start at the far end of a point-to-point road.
    (0..limit).take_while(|i| {
        let name = format!("slot_{i:02}");
        let Ok(start) = grid::read_slot(&tree, name.as_bytes(), 0) else { return false };
        !paired || grid::read_slot(&tree, name.as_bytes(), 1)
            .is_ok_and(|reverse| reverse.center != start.center)
    }).count()
}

/// How a Custom Race runs on a layout and how many cars its grid holds, from
/// the layout's own files; `None` when it cannot be driven at all.
///
/// A direction can be raced when its progress file gives a lap or a run from
/// start to finish and its AI file a line along it. A layout with a start
/// place but no such direction is a drift area (Yokohama's four arenas,
/// whose progress files are placeholders).
fn course(root: &Path, path: &str) -> Option<(Course, usize)> {
    use grid_formats::{game_fs, progress::TrackKind};
    use grid_tools::{ai_driver::Line, lap_progress, start_grid::StartGrid};
    let route = route::Route::new(path).ok()?;
    if !game_fs::is_file(root.join(route.file("track.jpk"))) {
        return None;
    }
    let kind = lap_progress::read_route(root, &route).ok()?.kind;
    let slots = |subroute: u8| -> Option<usize> {
        let route = route.clone().with_subroute(subroute).ok()?;
        lap_progress::load_route(root, &route).ok()?;
        Line::load_route(root, &route).ok()?;
        let places = StartGrid::read(root, &route).ok()?.len();
        // An opponent also needs the per-class lines (AiData::load_named).
        let field = game_fs::is_file(root.join(route.file("ai_vehicle_track.xml")));
        (places > 0).then_some(if field { places } else { 1 })
    };
    match (kind, slots(0)) {
        (TrackKind::Circuit, Some(places)) => Some((Course::Circuit, places)),
        (TrackKind::PointToPoint, Some(places)) => {
            let back = slots(1);
            Some((Course::Road { both: back.is_some() }, places.min(back.unwrap_or(places))))
        }
        (_, None) => {
            StartGrid::read(root, &route).ok()?.slot("slot_00").ok()?;
            Some((Course::DriftArea, 1))
        }
    }
}

/// [`course`], read once per run of the game: the menu opens again after
/// every race.
pub(crate) fn known_course(root: &Path, path: &str) -> Option<(Course, usize)> {
    type Known = BTreeMap<(PathBuf, String), Option<(Course, usize)>>;
    static KNOWN: std::sync::Mutex<Known> = std::sync::Mutex::new(BTreeMap::new());
    let key = (root.to_owned(), path.to_owned());
    if let Some(known) = KNOWN.lock().ok().and_then(|known| known.get(&key).copied()) {
        return known;
    }
    let found = course(root, path);
    if let Ok(mut known) = KNOWN.lock() {
        known.insert(key, found);
    }
    found
}

impl Catalog {
    /// The events the user's installation can run: database and language
    /// from `root`, a route or car whose folder is missing is left out (the
    /// phone's data subset).
    pub fn load(root: &Path, labels: &Labels) -> Self {
        let db = grid_tools::read_database(root).ok();
        let present = |path: &str| grid_formats::game_fs::is_dir(root.join(path));
        let mut capacities = BTreeMap::new();
        let mut catalog = Self::build(db.as_ref(), labels, &present, |path, paired| {
            *capacities.entry((path.to_owned(), paired))
                .or_insert_with(|| grid_capacity(root, path, paired))
        }, |path| known_course(root, path).filter(|(course, _)| course.runs(|file| grid_formats::game_fs::exists(root.join(file)))));
        catalog.types.retain(|t| rules_file(t.kind).is_none_or(|f| grid_formats::game_fs::is_file(root.join(f))));
        if let Some(db) = &db {
            catalog.read_stock_liveries(root, labels, db);
            catalog.read_records(db);
        }
        let stems: BTreeSet<String> = catalog.types.iter().flat_map(|t| t.cars.iter().cloned()).collect();
        for stem in stems {
            let Ok(model) = grid_tools::car::Car::new(&stem) else { continue };
            let extras: Vec<(usize, String)> = grid_tools::extra_content::mod_liveries(&stem)
                .into_iter()
                .filter(|(n, _)| grid_formats::game_fs::is_file(root.join(model.livery(*n))))
                .map(|(n, m)| (n, m.to_owned()))
                .collect();
            if !extras.is_empty() {
                catalog.extra_liveries.insert(stem, extras);
            }
        }
        catalog
    }

    pub fn build(
        db: Option<&grid_formats::database::Database>,
        labels: &Labels,
        present: &dyn Fn(&str) -> bool,
        mut capacity: impl FnMut(&str, bool) -> usize,
        mut course: impl FnMut(&str) -> Option<(Course, usize)>,
    ) -> Self {
        let names = names(db);
        let cars = |stems: &[&str]| -> Vec<String> {
            stems
                .iter()
                .filter(|s| present(&format!("cars/{s}")))
                .map(|s| s.to_string())
                .collect()
        };
        let layouts = |kind: Kind, routes: &mut dyn Iterator<Item = String>| -> Vec<Layout> {
            let mut out: Vec<Layout> = Vec::new();
            for r in routes {
                if names.allows(kind, &r) && present(&r) && !out.iter().any(|l| l.route == r) {
                    out.push(names.layout(labels, &r));
                }
            }
            out
        };
        let packs = grid_tools::extra_content::pack_cars();
        // Every car that can race, the launchers' Lacetti first, then the
        // packs' cars and the derby's stock car.
        let mut every = cars(&grid_tools::series::RACEABLE);
        every.extend(cars(&packs.iter().map(String::as_str).collect::<Vec<_>>()));
        every.extend(cars(&[DEMOLITION_CAR]));
        let any: Vec<Layout> = names
            .all()
            .into_iter()
            .filter(|route| present(route))
            .filter_map(|route| {
                let (course, slots) = course(&route)?;
                Some(Layout { course, slots, ..names.layout(labels, &route) })
            })
            .collect();
        let circuits = any.iter().filter(|l| l.course == Course::Circuit).cloned().collect();
        let mut types = vec![
            EventType {
                kind: Kind::Custom,
                key: CUSTOM_RACE.into(),
                label: "Custom Race".into(),
                layouts: any,
                cars: every.clone(),
                default_laps: Some(3),
                opponents: Some((MOST_OPPONENTS, 11)),
                times: Vec::new(),
                directions: false,
                experimental: false,
            },
            EventType {
                kind: Kind::TimeTrial,
                key: "time_trial".into(),
                label: label(labels, "main_menu_time_trial_button_title", "Time Trial"),
                layouts: circuits,
                cars: every,
                default_laps: Some(3),
                opponents: None,
                times: Vec::new(),
                directions: false,
                experimental: false,
            },
        ];
        if let Some(db) = db {
            let mut disciplines: Vec<(i32, i32, String)> = db
                .table("free_race_discipline")
                .map(|t| {
                    t.rows()
                        .filter_map(|r| {
                            Some((
                                r.int("sort_order").unwrap_or(0),
                                r.int("id")?,
                                r.text("name_string_id")?.to_string(),
                            ))
                        })
                        .collect()
                })
                .unwrap_or_default();
            disciplines.sort();
            // Pool row order gives the first appearance of each location.
            // sort_order is local to a location, not a rank across tracks.
            let pool_order: BTreeMap<_, _> = db.table("free_race_track_pool")
                .map(|table| table.rows().enumerate()
                    .filter_map(|(i, row)| Some((row.int("id")?, i)))
                    .collect())
                .unwrap_or_default();
            for (_, id, name) in disciplines {
                let kind = match name.as_str() {
                    "pro_tuned" | "touring" | "gt1" | "gt2" | "le_mans_series" | "prototype"
                    | "pro_muscle" | "open_wheel" | "gt_club" | "prestige" => Kind::Series,
                    "drift_battle" => Kind::DriftBattle,
                    "drift_gp" => Kind::DriftGp,
                    "Free_Drift" => Kind::Freestyle,
                    "illegal_touge" => Kind::Touge,
                    "legal_touge" => Kind::ProTouge,
                    "Demolition_D" => Kind::Demolition,
                    "Le_Mans" => Kind::LeMans,
                    name if grid_tools::extra_content::is_extra_series(name) => Kind::Series,
                    // Any other free-race discipline is not offered
                    // (docs/EVENT_MENU.md).
                    _ => continue,
                };
                let Ok(series) = grid_tools::series::Series::from_database(db, &name) else {
                    continue;
                };
                // Series already ranks the routes within each location. Keep
                // that order and group by the untranslated parent, so the
                // initial selection does not depend on the display language.
                let mut first = BTreeMap::new();
                for l in &series.layouts {
                    if let (Some(n), Some(&position)) = (names.routes.get(&l.route), pool_order.get(&l.id)) {
                        let rank = first.entry(&n.venue).or_insert(position);
                        *rank = (*rank).min(position);
                    }
                }
                let mut pool: Vec<_> = series.layouts.iter().map(|l| l.route.clone()).collect();
                pool.sort_by_key(|r| names.routes.get(r)
                    .and_then(|n| first.get(&n.venue)).copied().unwrap_or(usize::MAX));
                // Also support the launcher's extra road, after pool choices.
                if kind == Kind::ProTouge {
                    pool.push(route::HARUNA.to_string());
                }
                let cars = match kind {
                    // The field draws from every one of them, so a series
                    // with one missing from the data subset is left out
                    // (F539: Touring Cars on the Donington bundle needs the BMW).
                    // The drift formats draw their cars from their own pools
                    // (`drift_battle`, `drift_gp`, `Free_Drift`) like a series
                    // (docs/SERIES.md); Drift GP and Freestyle race solo against
                    // virtual rivals, so the list is the player's choice.
                    Kind::Series
                    | Kind::LeMans
                    | Kind::DriftBattle
                    | Kind::DriftGp
                    | Kind::Freestyle => {
                        let raceable = series.raceable_cars();
                        let stems: Vec<&str> = raceable.iter().map(Car::stem).collect();
                        let found = cars(&stems);
                        if found.len() == stems.len() { found } else { Vec::new() }
                    }
                    // The event's stock car (`Stock_Car` discipline) [D].
                    Kind::Demolition => cars(&[DEMOLITION_CAR]),
                    // The pool's raceable cars after the launcher's Lacetti.
                    _ => {
                        let mut list = vec![grid_tools::car::LACETTI.to_string()];
                        list.extend(series.raceable_cars().iter().map(|c| c.stem().to_string()));
                        let stems: Vec<&str> = list.iter().map(String::as_str).collect();
                        let found = cars(&stems);
                        // The opponent is drawn from the whole pool too, and Midnight has traffic.
                        let traffic = traffic_car(kind).is_none_or(|car| present(&format!("cars/{car}")));
                        if traffic && found.len() == stems.len() { found } else { Vec::new() }
                    }
                };
                if cars.is_empty() {
                    continue;
                }
                let max_cars = series.layouts.first().map_or(12, |l| l.max_cars);
                // Le Mans fills from a separate class roster. The virtual
                // drift rivals do not take standing-grid slots.
                let fixed_field = match kind {
                    Kind::DriftGp | Kind::Freestyle => Some(1),
                    Kind::Touge | Kind::ProTouge => Some(2),
                    Kind::Demolition => Some(12),
                    _ if kind == Kind::LeMans || name == "le_mans_series" => {
                        let size = cars.iter().try_fold(0, |largest, stem| {
                            let car = Car::new(stem).ok()?;
                            let field = grid_tools::series::build_lemans_field_for(
                                db, &car, kind == Kind::LeMans,
                            ).ok()?;
                            Some(largest.max(field.len()))
                        });
                        let Some(size) = size else { continue };
                        Some(size)
                    }
                    _ => None,
                };
                let paired = matches!(kind, Kind::Touge | Kind::ProTouge);
                let mut offered = layouts(kind, &mut pool.into_iter());
                offered.retain(|l| {
                    let needed = fixed_field.or_else(|| series.layout(&l.route).map(|row| row.max_cars));
                    needed.is_some_and(|cars| cars > 0 && cars <= capacity(&l.route, paired))
                });
                let times: Vec<(u32, String)> = if matches!(kind, Kind::Freestyle | Kind::LeMans) {
                    let mut rows: Vec<(u32, String)> = db
                        .table("free_race_times")
                        .map(|t| {
                            t.rows()
                                .filter(|r| r.int("free_race_discipline_id") == Some(id))
                                .filter_map(|r| {
                                    let minutes = u32::try_from(r.int("minutes")?).ok()?;
                                    let text = r.text("time_string_id")?;
                                    Some((
                                        minutes,
                                        label(
                                            labels,
                                            &format!("db_{text}"),
                                            &format!("{minutes} min"),
                                        ),
                                    ))
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    rows.sort();
                    rows.dedup_by_key(|r| r.0);
                    rows
                } else {
                    Vec::new()
                };
                types.push(EventType {
                    kind,
                    key: name.clone(),
                    label: label(labels, &format!("db_{name}"), &name),
                    layouts: offered,
                    cars,
                    default_laps: match kind {
                        Kind::Series => Some(3),
                        // The free race Le Mans is time only: 0x646B70 stores
                        // the chosen minutes and laps 0 (unlimited) for every
                        // format but freestyle [V]; see [`le_mans_drive`].
                        Kind::DriftBattle | Kind::DriftGp => Some(2),
                        // Western_states_D: 6 laps on both stadium routes [D].
                        Kind::Demolition => Some(6),
                        _ => None,
                    },
                    opponents: match kind {
                        Kind::DriftBattle => {
                            let most = max_cars.saturating_sub(1).clamp(1, 11);
                            Some((most, most))
                        }
                        Kind::Demolition => Some((11, 11)),
                        _ => None,
                    },
                    times,
                    directions: kind == Kind::Touge,
                    experimental: grid_tools::series::is_experimental(&name),
                });
            }
        }
        // The drift areas' times are the original's Freestyle ones and, for
        // practice, a run without a limit (AUTHORED).
        let mut times = types.iter().find(|t| t.kind == Kind::Freestyle)
            .map_or_else(|| vec![(2, "2 min".to_owned())], |t| t.times.clone());
        times.push((0, "No time limit".into()));
        types[0].times = times;
        types.retain(|t| {
            !t.layouts.is_empty()
                && !t.cars.is_empty()
                && (!matches!(t.kind, Kind::Freestyle | Kind::LeMans) || !t.times.is_empty())
        });
        let mut car_labels = BTreeMap::new();
        let mut classes = BTreeMap::new();
        if let Some(db) = db
            && let Some(vehicles) = db.table("vehicle")
        {
            for vehicle in vehicles.rows().filter(|v| v.int("count_towards_achievement") == Some(1)) {
                if let Some(stem) = vehicle.text("file_string")
                    && let Some(name) = vehicle_name(db, &vehicle, labels)
                {
                    car_labels.entry(stem.to_owned()).or_insert(name);
                }
                if let (Some(stem), Some(class)) = (vehicle.text("file_string"), vehicle.int("vehicle_class_id")) {
                    classes.entry(stem.to_owned()).or_insert(class);
                }
            }
        }
        let ids = |table: &str, id: &str, hired: bool| -> Vec<i32> {
            db.and_then(|db| db.table(table)).into_iter().flat_map(|t| t.rows())
                .filter(|row| !hired || row.int("can_be_hired") == Some(1))
                .filter_map(|row| row.int(id)).collect()
        };
        let drivers = [ids("free_race_drivers", "driver_id", false), ids("driver", "id", true)];
        Self { types, car_labels, classes, drivers, ..Default::default() }
    }

    /// The Custom Race of `choice` as it starts; `seed` draws the opponents.
    fn custom_run(&self, choice: &Choice, seed: u32) -> CustomRun {
        let kind = self.find(CUSTOM_RACE);
        let layout = kind.and_then(|t| t.layouts.iter().find(|l| l.route == choice.route));
        let every = kind.map_or(&[][..], |t| t.cars.as_slice());
        let mut cars: Vec<String> = match choice.rivals {
            Rivals::Same => Vec::new(),
            Rivals::Class => {
                let class = self.classes.get(&choice.car);
                every.iter().filter(|c| class.is_some() && self.classes.get(*c) == class).cloned().collect()
            }
            Rivals::Mixed => every.to_vec(),
        };
        // Shuffled decks, dealt round by round.
        fn shuffle<T>(deck: &mut [T], random: &mut grid_tools::series::Mt) {
            for i in (1..deck.len()).rev() {
                deck.swap(i, random.next_u32() as usize % (i + 1));
            }
        }
        let mut random = grid_tools::series::Mt::new(seed);
        shuffle(&mut cars, &mut random);
        let mut drivers = Vec::new();
        for deck in &self.drivers {
            let mut deck: Vec<i32> = deck.iter().copied().filter(|id| !drivers.contains(id)).collect();
            shuffle(&mut deck, &mut random);
            drivers.extend(deck);
        }
        if cars.iter().all(|c| *c == choice.car) {
            cars.clear();
        }
        let opponents = layout.map_or(choice.opponents, |l| choice.opponents.min(l.most_opponents()));
        cars.truncate(opponents);
        drivers.truncate(opponents);
        CustomRun { course: layout.map_or(Course::Circuit, |l| l.course), opponents, cars, drivers }
    }

    /// Whether the menu offers some car of an event in the team's design alone.
    #[cfg(not(target_os = "android"))]
    pub(crate) fn needs_team_design(&self, event: &str) -> bool {
        let cars = self.stock_liveries.get(event);
        cars.is_some_and(|cars| cars.values().any(|rows| rows.iter().all(|(livery, _)| *livery == Livery::Team)))
    }

    /// A car's name in the menu.
    pub(crate) fn car_label(&self, stem: &str) -> String {
        self.car_labels.get(stem).cloned().unwrap_or_else(|| {
            Car::new(stem).map_or_else(|_| stem.to_owned(), |car| car.label().to_string())
        })
    }

    pub fn find(&self, key: &str) -> Option<&EventType> {
        self.types.iter().find(|t| t.key.eq_ignore_ascii_case(key))
    }
}

/// The routes' grids hold 20 cars.
const MOST_OPPONENTS: usize = 19;

impl Layout {
    /// The Custom Race's largest field here, the player not counted. A road
    /// is a duel.
    fn most_opponents(&self) -> usize {
        match self.course {
            Course::Circuit => self.slots.saturating_sub(1).min(MOST_OPPONENTS),
            Course::Road { .. } => 1,
            Course::DriftArea => 0,
        }
    }
}

impl EventType {
    /// A valid choice of this type, keeping what `old` picked where possible.
    pub fn choice(&self, old: &Choice) -> Choice {
        let route = self
            .layouts
            .iter()
            .find(|l| l.route == old.route)
            .unwrap_or(&self.layouts[0])
            .route
            .clone();
        let car = self
            .cars
            .iter()
            .find(|c| **c == old.car)
            .unwrap_or(&self.cars[0])
            .clone();
        // Laps and opponents carry over within a type; a new type starts
        // from its defaults.
        let same = old.key == self.key;
        let laps = match self.default_laps {
            Some(_) if same && (1..=MAX_LAPS).contains(&old.laps) => old.laps,
            Some(d) => d,
            None => 1,
        };
        let opponents = match self.opponents {
            Some((most, _)) if same && (1..=most).contains(&old.opponents) => old.opponents,
            Some((_, d)) => d,
            None => 0,
        };
        let minutes = if self.times.iter().any(|t| t.0 == old.minutes) {
            old.minutes
        } else {
            // AUTHORED default: 2 minutes, else the shortest.
            self.times
                .iter()
                .find(|t| t.0 == 2)
                .or(self.times.first())
                .map_or(0, |t| t.0)
        };
        // The livery belongs to its car.
        let livery = if car == old.car { old.livery } else { Livery::Number(0) };
        Choice {
            key: self.key.clone(),
            route,
            car,
            laps,
            opponents,
            minutes,
            direction: if !self.directions && self.kind != Kind::Custom {
                Direction::Downhill
            } else if same {
                old.direction
            } else {
                Direction::Random
            },
            // Race Options carry over between types; the menu keeps the
            // level within the unlocked ones (Menu::difficulties).
            difficulty: old.difficulty.min(DIFFICULTIES.len() - 1),
            grid: old.grid,
            livery,
            rivals: old.rivals,
        }
    }
}

const AI: &str = "catchup = on\nchoreographer = on\nmistakes = on\n";
/// Touge formats use the `_touge` catch-up configs (0x5D5530, F439).
const AI_TOUGE: &str = "catchup = touge\nchoreographer = on\nmistakes = on\n";
/// A Custom Race's AI: a car of a class the track does not list brakes like
/// the nearest listed class.
const AI_CUSTOM: &str = "catchup = on\nchoreographer = on\nmistakes = on\nnearest_class = on\n";
const AI_CUSTOM_ROAD: &str = "catchup = touge\nchoreographer = on\nmistakes = on\nnearest_class = on\n";
const PRIVATE: &str =
    "[private]\nbody_contacts = derive\nbody_events = derive\ndeformation = derive\n";

/// The settings profile of a choice: the same keys as the launchers'
/// `settings/*.ini` for that event.
#[cfg(test)]
fn race_profile(kind: Kind, c: &Choice, subroute: u8) -> String {
    let run = CustomRun { course: Course::Circuit, opponents: c.opponents, cars: Vec::new(), drivers: Vec::new() };
    race_profile_of(kind, c, subroute, &run)
}

/// [`race_profile`]; `run` is read for a Custom Race only.
fn race_profile_of(kind: Kind, c: &Choice, subroute: u8, run: &CustomRun) -> String {
    let mut game = format!("[game]\nroute = {}\ncar = {}\n", c.route, c.car);
    let mut drive = String::from("[drive]\nenabled = on\n");
    let characteristics = "ai_characteristics = ai-driver-characteristics.tsv\n";
    // Midnight Touge hides Grid Position and starts the player first. A Pro
    // Touge offers it [O]; each car keeps its slot number in both runs.
    let field = format!("grid_position = {}\n{characteristics}", c.grid.key());
    let ai = match kind {
        Kind::Custom => {
            if !run.cars.is_empty() && run.course != Course::DriftArea {
                game += &format!("opponent_cars = {}\n", run.cars.join(","));
            }
            if !run.drivers.is_empty() && run.course != Course::DriftArea {
                let ids: Vec<String> = run.drivers.iter().map(i32::to_string).collect();
                game += &format!("opponent_drivers = {}\n", ids.join(","));
            }
            match run.course {
                Course::Circuit => {
                    // A grid of one place is a drive alone.
                    drive += &format!("laps = {}\n", c.laps);
                    if run.opponents > 0 {
                        drive += &format!("opponents = {}\n{field}", run.opponents);
                    }
                    AI_CUSTOM
                }
                // The original's one-run duel down or up a road.
                Course::Road { .. } => {
                    game += &format!("subroute = {subroute}\n");
                    drive += &format!("discipline = midnight_touge\nlaps = 1\nopponents = 1\ngrid_position = front\n{characteristics}");
                    AI_CUSTOM_ROAD
                }
                // The Freestyle run, alone.
                Course::DriftArea => {
                    let limit = if c.minutes == 0 { "none".to_owned() } else { (c.minutes * 60).to_string() };
                    drive += &format!("discipline = drift_freestyle\ntime_limit = {limit}\ndrift_rivals = 0\nreset = start\n");
                    ""
                }
            }
        }
        // The other car and the grid follow from `online_host`/`online_join`.
        Kind::TimeTrial | Kind::Two => {
            drive += &format!("laps = {}\n", c.laps);
            ""
        }
        Kind::Series => {
            game = format!(
                "[game]\nseries = {}\nroute = {}\ncar = {}\n",
                c.key, c.route, c.car
            );
            drive += &format!("laps = {}\n{field}", c.laps);
            AI
        }
        Kind::DriftBattle => {
            // The free-race field of the `drift_battle` pool (docs/SERIES.md).
            game = format!(
                "[game]\nseries = drift_battle\nroute = {}\ncar = {}\n",
                c.route, c.car
            );
            drive += &format!(
                "discipline = drift_battle\nlaps = {}\nopponents = {}\n{field}",
                c.laps, c.opponents
            );
            AI
        }
        Kind::DriftGp => {
            drive += &format!("discipline = drift_grand_prix\nlaps = {}\n", c.laps);
            ""
        }
        Kind::Freestyle => {
            drive += &format!(
                "discipline = drift_freestyle\ntime_limit = {}\n",
                c.minutes * 60
            );
            ""
        }
        Kind::Touge => {
            game += &format!("subroute = {subroute}\n");
            drive += &format!("discipline = midnight_touge\nlaps = 1\nopponents = 1\ngrid_position = front\n{characteristics}");
            AI_TOUGE
        }
        Kind::ProTouge => {
            drive += &format!("discipline = pro_touge\nlaps = 1\nopponents = 1\n{field}");
            AI_TOUGE
        }
        Kind::LeMans => {
            game = format!(
                "[game]\nseries = {}\nroute = {}\ncar = {}\n",
                c.key.to_ascii_lowercase(),
                c.route,
                c.car
            );
            drive += &format!("{}{field}", le_mans_drive(c.minutes));
            AI
        }
        Kind::Demolition => {
            game += &format!("opponent_cars = {}\n", c.car);
            drive += &format!(
                "discipline = demolition_derby\nlaps = {}\nopponents = {}\n{field}",
                c.laps, c.opponents
            );
            AI
        }
    };
    if kind == Kind::Series || (kind == Kind::Custom && run.course == Course::Circuit && run.opponents > 0) {
        game += "race_day_circuit_results = on\n";
    }
    if matches!(c.livery, Livery::Number(index) if index != 0) || c.livery == Livery::Hero {
        game += &format!("livery = {}\n", c.livery.key());
    }
    let ai = match kind {
        Kind::TimeTrial | Kind::Two => String::new(),
        _ => format!(
            "[ai]\ndifficulty = {}\n{ai}",
            grid_tools::flashback::AI_RATIOS[c.difficulty.min(DIFFICULTIES.len() - 1)]
        ),
    };
    format!(
        "# Written by the event menu (docs/EVENT_MENU.md); chosen again in the menu.\n{game}{drive}{ai}{PRIVATE}"
    )
}

/// Whether a type offers Grid Position: the events with a starting grid of
/// the player's choice (Midnight Touge supplies its own slots; a Pro Touge
/// offers the row, and Front starts the player ahead in run 1 [O]).
fn has_grid(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::Custom | Kind::Series | Kind::DriftBattle | Kind::ProTouge | Kind::LeMans | Kind::Demolition
    )
}

/// `[event]` keys of the choice (settings::with_keys).
pub fn keys(c: &Choice) -> Vec<(&'static str, Option<String>)> {
    vec![
        ("type", Some(c.key.clone())),
        ("route", Some(c.route.clone())),
        ("car", Some(c.car.clone())),
        ("laps", Some(c.laps.to_string())),
        ("opponents", Some(c.opponents.to_string())),
        ("time", Some(c.minutes.to_string())),
        ("direction", Some(match c.direction {
            Direction::Random => "random",
            Direction::Downhill => "downhill",
            Direction::Uphill => "uphill",
        }.into())),
        (
            "difficulty",
            Some(DIFFICULTIES[c.difficulty.min(DIFFICULTIES.len() - 1)].into()),
        ),
        ("grid", Some(c.grid.key().into())),
        ("livery", (c.livery != Livery::Number(0)).then(|| c.livery.key())),
        ("rivals", (c.rivals != Rivals::Class).then(|| c.rivals.key().into())),
    ]
}

/// The saved choice from `[event]` (settings::Settings::event).
pub fn saved(event: &[(String, String)]) -> Choice {
    let mut c = Choice::default();
    for (key, value) in event {
        match key.as_str() {
            "type" => c.key.clone_from(value),
            "route" => c.route.clone_from(value),
            "car" => c.car.clone_from(value),
            "laps" => c.laps = value.parse().unwrap_or(0),
            "opponents" => c.opponents = value.parse().unwrap_or(0),
            "time" => c.minutes = value.parse().unwrap_or(0),
            "direction" => c.direction = match value.as_str() {
                "downhill" => Direction::Downhill,
                "uphill" => Direction::Uphill,
                _ => Direction::Random,
            },
            "difficulty" => {
                if let Some(level) = DIFFICULTIES.iter().position(|d| value == d) {
                    c.difficulty = level;
                }
            }
            "grid" => c.grid = GridOption::parse(value).unwrap_or_default(),
            "livery" => c.livery = Livery::read(value),
            "rivals" => c.rivals = Rivals::MENU.into_iter().find(|r| r.key() == value).unwrap_or_default(),
            _ => {}
        }
    }
    if OLD_RACES.iter().any(|old| c.key.eq_ignore_ascii_case(old)) {
        c.key = CUSTOM_RACE.into();
        c.rivals = Rivals::Same;
    }
    c
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row {
    Discipline,
    Car,
    /// Offered when the car has more than one eligible paint.
    Livery,
    Location,
    Route,
    Laps,
    Time,
    Opponents,
    /// The opponents' cars of a Custom Race.
    Rivals,
    Direction,
    Difficulty,
    Grid,
    DriverAids,
    Advanced,
    GoToRace,
    /// Race for two: where the host waits.
    Address,
    /// Race for two: who is there.
    OtherPlayer,
    /// The last row of the selection on a phone that can import more tracks and events (docs/ANDROID_TRACKS.md).
    MoreTracks,
    /// The first row while a new DRIG version is known (update.rs).
    Update,
    /// The saved races (replay/theatre.rs), with the extra content.
    Replays,
}

impl Row {
    /// Select acts on the row itself: it opens or starts something and has no value to change.
    fn acts(self) -> bool {
        matches!(self, Self::DriverAids | Self::Advanced | Self::GoToRace | Self::MoreTracks | Self::Replays | Self::Update)
    }

    /// The plate of a Race Options row; the first page's rows take its plates
    /// in order ([`crate::garage_menu::RACE_DAY_PLATES`]).
    fn garage_item(self) -> Option<&'static str> {
        Some(match self {
            Self::Difficulty | Self::Address => "difficulty",
            Self::Grid | Self::OtherPlayer => "gridpos",
            Self::DriverAids => "driveraids",
            Self::GoToRace => "race",
            _ => return None,
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    /// Go To Race or launch the live video/performance settings.
    Go { choice: Choice, live_options: bool },
    SaveAids(grid_tools::source_vehicle::assists::Assists),
    /// Yes on the exit prompt (Back, then Yes): close the game.
    Quit,
    /// Back under the main menu ([`UNDER_MAIN_MENU`]): leave to it, no prompt.
    Back,
    /// Select on the update row (update::select).
    Update,
    /// Select on [`Row::MoreTracks`]: leave for the import's list.
    MoreTracks,
    /// The answer to the update question (update::answer).
    UpdateAnswer(bool),
    /// Play the race the Replay Theatre chose (replay::save::choose).
    Replay,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Selection,
    Options,
    DriverAids,
}

impl Page {
    fn garage_screen(self) -> &'static str {
        use crate::garage_menu::{RACE_DAY_AIDS, RACE_DAY_OPTIONS, RACE_DAY_SELECT};
        match self {
            Self::Selection => RACE_DAY_SELECT,
            Self::Options => RACE_DAY_OPTIONS,
            Self::DriverAids => RACE_DAY_AIDS,
        }
    }
}

/// The menu's state: the catalog, the current choice and the cursor.
#[derive(Resource, Clone, Debug)]
pub struct Menu {
    pub catalog: Catalog,
    pub choice: Choice,
    lap_bests: crate::achievements::race::LapBests,
    page: Page,
    aids: crate::front_end::DriverAids,
    /// Tyre temperature and brake fade, which a race for two offers.
    heat: grid_tools::heat::Options,
    live_options: bool,
    selection_cursor: usize,
    cursor: usize,
    repeat: Repeat,
    /// Menu widget sounds of the last steps (hud_sound::menu_cue).
    pub(crate) sounds: Vec<grid_tools::hud_audio::Cue>,
    /// The exit prompt (`pc_exit_prompt_*`) Back opens on this top screen:
    /// the selected answer, 0 = No, 1 = Yes (row 159).
    exit_prompt: Option<usize>,
    /// The rows on the shared panel, line by line ([`Self::sheet`]).
    on_panel: Vec<usize>,
    /// The first page's row on its top plate.
    top_row: usize,
    /// The open prompt is the update question, not the exit prompt
    /// (docs/UPDATES.md).
    update_prompt: bool,
    /// Difficulty levels on offer: [`OFFERED_DIFFICULTIES`], or all six
    /// once the career unlocked Ninja (`unlockedDifficulty`).
    difficulties: usize,
    /// Race Day is the top screen (no main menu above it, Android and
    /// `--menu`): Back asks before the game closes. Under the main menu
    /// ([`UNDER_MAIN_MENU`]) Back returns to it.
    top: bool,
    /// The update row's value (update::row); None: no row.
    update_row: Option<String>,
    /// The row for the saved races is offered (`[game] extra_content`).
    replays: bool,
    /// Their page is open over this one.
    theatre: Option<crate::replay::theatre::Theatre>,
    /// A race for two (`race_for_two.rs`).
    two: two::Two,
    /// The page that the garage shows.
    drawn: Page,
    /// The phone's import can add tracks and events ([`Row::MoreTracks`]).
    more_tracks: bool,
}

fn step_in<T: Clone + PartialEq>(list: &[T], current: &T, right: bool) -> T {
    let n = list.len();
    let i = list.iter().position(|x| x == current).unwrap_or(0);
    list[if right { (i + 1) % n } else { (i + n - 1) % n }].clone()
}

impl Menu {
    #[cfg(test)]
    pub fn new(catalog: Catalog, saved: &Choice) -> Self {
        Self::with_difficulties(catalog, saved, OFFERED_DIFFICULTIES)
    }

    /// The menu offering `difficulties` levels (5, or 6 with Ninja
    /// unlocked: [`unlocked_difficulties`]).
    pub fn with_difficulties(mut catalog: Catalog, saved: &Choice, difficulties: usize) -> Self {
        // Keep the database disciplines together in sort_order. Extra
        // launcher modes remain selectable, including from old saves.
        // Route audits and quick-start resolve against the unmodified catalog.
        catalog.types.sort_by_key(|t| match t.kind {
            Kind::TimeTrial => 1,
            Kind::Custom => 2,
            Kind::Two => 3,
            _ => 0,
        });
        let difficulties = difficulties.clamp(1, DIFFICULTIES.len());
        let kind = catalog
            .find(&saved.key)
            .or_else(|| catalog.types.iter().find(|t| t.kind != Kind::TimeTrial))
            .or(catalog.types.first())
            .expect("a catalog with an event");
        let mut choice = kind.choice(saved);
        choice.difficulty = choice.difficulty.min(difficulties - 1);
        catalog.validate_livery(&mut choice);
        Self {
            catalog,
            choice,
            lap_bests: Default::default(),
            page: Page::Selection,
            aids: crate::front_end::DriverAids::new(Default::default()),
            heat: Default::default(),
            live_options: true,
            selection_cursor: 0,
            // Discipline, as in the original; Select goes on from every row.
            cursor: 0,
            repeat: Repeat::default(),
            sounds: Vec::new(),
            exit_prompt: None,
            on_panel: Vec::new(),
            top_row: 0,
            update_prompt: false,
            difficulties,
            top: !UNDER_MAIN_MENU.load(std::sync::atomic::Ordering::Relaxed),
            update_row: None,
            replays: false,
            theatre: None,
            two: two::Two::default(),
            drawn: Page::Selection,
            more_tracks: false,
        }
    }

    /// Opens the page of the saved races, the cursor on `at`.
    fn open_theatre(&mut self, at: Option<&Path>) {
        use crate::replay::{save, theatre};
        let routes = self.catalog.routes();
        let names = theatre::Names {
            track: &|route| routes.iter().find(|r| r.0 == route).map(|r| r.1.clone()),
            car: &|stem| self.catalog.car_labels.get(stem).cloned(),
        };
        let theatre = theatre::Theatre::open(&save::folder(crate::settings::data_dir()), &names, at);
        self.theatre = Some(theatre);
    }

    /// The row from which Select goes on to the next page or the race.
    fn go_on(&self) -> usize {
        self.rows().iter().rposition(|r| !matches!(r, Row::Replays | Row::MoreTracks)).unwrap_or(0)
    }

    pub fn kind(&self) -> &EventType {
        self.catalog
            .find(&self.choice.key)
            .expect("the choice's type is in the catalog")
    }

    /// Rows of the selection or options page; Driver Assists has its own view.
    pub fn rows(&self) -> Vec<Row> {
        let t = self.kind();
        if self.page == Page::Options && t.kind == Kind::Two {
            return vec![Row::Address, Row::OtherPlayer, Row::DriverAids, Row::GoToRace];
        }
        if self.page == Page::Options {
            let mut rows = Vec::new();
            if t.kind != Kind::TimeTrial {
                rows.push(Row::Difficulty);
            }
            // A Custom Race has a grid to choose from only in a lap race.
            if has_grid(t.kind) && (t.kind != Kind::Custom || self.most_opponents() > 1) {
                rows.push(Row::Grid);
            }
            rows.push(Row::DriverAids);
            if self.live_options {
                rows.push(Row::Advanced);
            }
            rows.push(Row::GoToRace);
            return rows;
        }
        let mut rows = Vec::new();
        if self.update_row.is_some() {
            rows.push(Row::Update);
        }
        rows.push(Row::Discipline);
        if self.joins() {
            // In sight without sliding the page.
            rows.push(Row::Address);
        }
        rows.extend([Row::Car, Row::Location, Row::Route]);
        let custom = (t.kind == Kind::Custom).then(|| self.layout().course);
        if t.default_laps.is_some() && custom.is_none_or(|course| course == Course::Circuit) {
            rows.push(Row::Laps);
        }
        if !t.times.is_empty() && custom.is_none_or(|course| course == Course::DriftArea) {
            rows.push(Row::Time);
        }
        // The original's last row; the rows it does not have follow.
        if self.catalog.liveries(&self.choice).len() > 1 && !self.not_known_yet(Row::Car) {
            rows.push(Row::Livery);
        }
        if t.opponents.is_some() && self.most_opponents() > 0 {
            rows.push(Row::Opponents);
            if custom.is_some() {
                rows.push(Row::Rivals);
            }
        }
        if t.directions || custom == Some(Course::Road { both: true }) {
            rows.push(Row::Direction);
        }
        if self.replays {
            rows.push(Row::Replays);
        }
        if self.more_tracks {
            rows.push(Row::MoreTracks);
        }
        rows
    }

    /// The plate of each row of the shown page; the first page's list slides
    /// when it is longer than its plates.
    fn plates(&mut self) -> Vec<Option<&'static str>> {
        let rows = self.rows();
        if self.page != Page::Selection {
            return rows.into_iter().map(Row::garage_item).collect();
        }
        self.top_row = slide(self.top_row, self.cursor, rows.len());
        (0..rows.len())
            .map(|i| i.checked_sub(self.top_row).and_then(|i| crate::garage_menu::RACE_DAY_PLATES.get(i).copied()))
            .collect()
    }

    /// The most opponents of the chosen type on the chosen layout.
    fn most_opponents(&self) -> usize {
        let t = self.kind();
        match t.kind {
            Kind::Custom => self.layout().most_opponents(),
            _ => t.opponents.map_or(0, |o| o.0),
        }
    }

    fn venues(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for l in &self.kind().layouts {
            if !out.contains(&l.venue) {
                out.push(l.venue.clone());
            }
        }
        out
    }

    fn layout(&self) -> &Layout {
        let t = self.kind();
        t.layouts
            .iter()
            .find(|l| l.route == self.choice.route)
            .unwrap_or(&t.layouts[0])
    }

    /// Left (`right = false`) or right on a row.
    fn change(&mut self, row: Row, right: bool) {
        if !self.usable(row) {
            return;
        }
        let t = self.kind().clone();
        let venue = self.layout().venue.clone();
        let venues = self.venues();
        let difficulties = self.difficulties;
        let most = self.most_opponents().max(1);
        let c = &mut self.choice;
        match row {
            Row::Discipline => {
                let keys: Vec<String> = self.catalog.types.iter().map(|t| t.key.clone()).collect();
                let key = step_in(&keys, &c.key, right);
                let next = self.catalog.find(&key).expect("listed type");
                *c = next.choice(c);
                self.catalog.validate_livery(c);
                self.two.hang_up();
            }
            Row::Car => {
                c.car = step_in(&t.cars, &c.car, right);
                c.livery = Livery::Number(0);
                self.catalog.validate_livery(c);
            }
            Row::Livery => {
                let liveries: Vec<_> = self.catalog.liveries(c).iter().map(|(livery, _)| *livery).collect();
                c.livery = step_in(&liveries, &c.livery, right);
            }
            Row::Location => {
                let next = step_in(&venues, &venue, right);
                if let Some(l) = t.layouts.iter().find(|l| l.venue == next) {
                    c.route = l.route.clone();
                }
            }
            Row::Route => {
                let routes: Vec<String> = t
                    .layouts
                    .iter()
                    .filter(|l| l.venue == venue)
                    .map(|l| l.route.clone())
                    .collect();
                c.route = step_in(&routes, &c.route, right);
            }
            Row::Laps => {
                let laps: Vec<u32> = (1..=MAX_LAPS).collect();
                c.laps = step_in(&laps, &c.laps, right);
            }
            Row::Time => {
                let times: Vec<u32> = t.times.iter().map(|t| t.0).collect();
                c.minutes = step_in(&times, &c.minutes, right);
            }
            Row::Opponents => {
                let list: Vec<usize> = (1..=most).collect();
                c.opponents = step_in(&list, &c.opponents.min(most), right);
            }
            Row::Rivals => c.rivals = step_in(&Rivals::MENU, &c.rivals, right),
            Row::Direction => c.direction = step_in(
                &[Direction::Random, Direction::Downhill, Direction::Uphill], &c.direction, right,
            ),
            Row::Difficulty => {
                c.difficulty = if right {
                    (c.difficulty + 1).min(difficulties - 1)
                } else {
                    c.difficulty.saturating_sub(1)
                };
            }
            Row::Grid => c.grid = step_in(&GridOption::MENU, &c.grid, right),
            Row::DriverAids | Row::Advanced | Row::GoToRace | Row::MoreTracks | Row::Address | Row::OtherPlayer | Row::Update | Row::Replays => {}
        }
    }

    /// Shows, changes or removes the update row; the cursor stays on its row.
    pub(crate) fn set_update(&mut self, text: Option<String>) {
        if text.is_some() != self.update_row.is_some() {
            let cursor = if self.page == Page::Selection { &mut self.cursor } else { &mut self.selection_cursor };
            *cursor = if text.is_some() { *cursor + 1 } else { cursor.saturating_sub(1) };
        }
        self.update_row = text;
    }

    /// The update question (`ask` mode), No selected.
    pub(crate) fn ask_update(&mut self) {
        self.exit_prompt = Some(0);
        self.update_prompt = true;
    }

    /// The question over the page, drawn in the menus' shared panel.
    fn question(&self, labels: &Labels) -> Option<crate::menu_panel::Page> {
        let answer = self.exit_prompt?;
        let l = |id: &str, fallback: &str| label(labels, id, fallback);
        if !self.update_prompt {
            let title = l("pc_exit_prompt_title", "Exit Game");
            let question = l("pc_exit_prompt_subtitle", "Are you sure you wish to exit the game?");
            return Some(crate::menu_panel::Page::yes_no(title, question, answer, labels));
        }
        let mut page = crate::menu_panel::Page::yes_no("Updates".into(), crate::update::QUESTION.into(), answer, labels);
        if let Some(back) = page.prompts.last_mut() {
            back.text = "Ask next time".into();
        }
        Some(page)
    }

    /// The page's rows `shown` on the menus' shared panel: all of them, or
    /// under the garage's 3D menu (`foot`) those it has no place for.
    fn sheet(&self, view: &View, shown: &[usize], foot: bool, labels: &Labels) -> crate::menu_panel::Page {
        use crate::menu_panel::{Key, Kind as Item, Line, Prompt};
        let aids = self.page == Page::DriverAids;
        let lines = shown.iter().filter_map(|&i| Some((i, view.rows.get(i)?))).map(|(i, (label, value, enabled, selected))| Line {
            value: value.clone(),
            kind: if value.is_empty() || self.fixed(i) { Item::Button } else { Item::Choice },
            enabled: *enabled,
            ..Line::button(label.clone(), *selected)
        });
        let prompts = if aids {
            view.prompts.clone()
        } else {
            let mut prompts = Vec::new();
            let steps = view.rows.get(self.cursor).is_some_and(|row| !row.1.is_empty());
            // On Race Day's first page Select goes on from every row.
            if self.page == Page::Selection {
                prompts.push(Prompt::new(Key::Select, label(labels, "raceday_buttontext_to_race", "Continue")));
            } else if !steps {
                prompts.push(Prompt::new(Key::Select, labels.get("default_buttontext_select")));
            }
            prompts.push(Prompt::new(Key::Back, labels.get("default_buttontext_back")));
            prompts
        };
        crate::menu_panel::Page {
            title: if foot { String::new() } else { view.title.clone() },
            body: if foot || aids { String::new() } else { view.subtitle.clone() },
            help: if aids { view.subtitle.clone() } else { view.help.clone() },
            lines: lines.collect(),
            prompts,
            wide: !foot,
            snug: !aids,
            foot,
            ..default()
        }
    }

    /// The pointer stands on line `line` of the shared panel.
    fn point(&mut self, line: usize) {
        let row = self.on_panel.get(line).copied()
            .filter(|&row| self.page == Page::DriverAids || self.rows().get(row).is_none_or(|row| self.usable(*row)));
        if let Some(theatre) = &mut self.theatre {
            return theatre.point(line);
        }
        let moved = if let Some(answer) = &mut self.exit_prompt {
            std::mem::replace(answer, line) != line
        } else if let Some(row) = row {
            if self.page == Page::DriverAids {
                let before = self.aids.focused();
                self.aids.focus(row);
                before != row
            } else {
                std::mem::replace(&mut self.cursor, row) != row
            }
        } else {
            false
        };
        if moved {
            self.sounds.push(grid_tools::hud_audio::Cue::UdlrMove);
        }
    }

    /// Pointer hits belong to the page visible before this frame's navigation.
    /// Never apply one to a page just opened by a key or controller action.
    fn input(&mut self, nav: Nav, hit: Option<usize>) -> Option<Command> {
        if let Some(theatre) = &mut self.theatre {
            use crate::replay::theatre::Step;
            let step = theatre.step(nav);
            self.sounds.append(&mut theatre.sounds);
            match step {
                Step::Stay => {}
                Step::Back => self.theatre = None,
                Step::Play => return Some(Command::Replay),
            }
            return None;
        }
        if nav == Nav::default() && let Some(row) = hit {
            trace!("Garage press page={:?} row={row}", self.page);
            self.click(row)
        } else {
            self.step(nav)
        }
    }

    /// One frame of input; queues its widget sound in `sounds`.
    pub fn step(&mut self, nav: Nav) -> Option<Command> {
        let (cursor, choice, prompt) = (self.cursor, self.choice.clone(), self.exit_prompt);
        let (page, aids, aid_row) = (self.page, self.aids.values, self.aids.focused());
        let command = self.navigate(nav);
        let side = self.exit_prompt.is_none()
            && (self.page == Page::DriverAids
                || !matches!(self.rows().get(self.cursor), Some(Row::GoToRace | Row::MoreTracks | Row::Address | Row::Update | Row::Replays)));
        let place = command.is_some() || page != self.page || prompt.is_some() != self.exit_prompt.is_some();
        let moved = self.cursor != cursor
            || self.aids.focused() != aid_row
            || prompt.zip(self.exit_prompt).is_some_and(|(a, b)| a != b);
        let cue = crate::hud_sound::menu_cue(&nav, place, moved, self.choice != choice || self.aids.values != aids, side);
        self.sounds.extend(cue);
        self.sounds.extend(crate::hud_sound::overlay_cue(prompt.is_some(), self.exit_prompt.is_some()));
        command
    }

    fn navigate(&mut self, nav: Nav) -> Option<Command> {
        // The exit prompt, as the pause menu's ScreenYesNo: any direction
        // flips the answer, Back is No, Select takes the answer.
        if let Some(answer) = self.exit_prompt {
            if nav.left || nav.right || nav.up || nav.down {
                self.exit_prompt = Some(1 - answer);
            }
            if nav.back || (nav.select && answer == 0) {
                self.exit_prompt = None;
                // The update question: No saves `off`, Back asks next start.
                if std::mem::take(&mut self.update_prompt) && !nav.back {
                    return Some(Command::UpdateAnswer(false));
                }
            } else if nav.select {
                if std::mem::take(&mut self.update_prompt) {
                    self.exit_prompt = None;
                    return Some(Command::UpdateAnswer(true));
                }
                return Some(Command::Quit);
            }
            return None;
        }
        if self.page == Page::DriverAids {
            if self.aids.step(nav) {
                self.page = Page::Options;
                return self.aids.changed().then_some(Command::SaveAids(self.aids.values));
            }
            return None;
        }
        if nav.back && self.page == Page::Options && std::mem::take(&mut self.two.ready) {
            // First the word given to the other player.
            return None;
        }
        if nav.back && self.page == Page::Options {
            self.page = Page::Selection;
            self.cursor = self.selection_cursor.min(self.rows().len() - 1);
            return None;
        }
        let rows = self.rows();
        let n = rows.len();
        self.cursor = self.cursor.min(n - 1);
        for (pressed, step) in [(nav.up, n - 1), (nav.down, 1)] {
            if pressed {
                self.cursor = (1..=n).map(|i| (self.cursor + i * step) % n)
                    .find(|&i| self.usable(rows[i])).unwrap_or(self.cursor);
            }
        }
        let row = rows[self.cursor];
        if nav.left || nav.right {
            self.change(row, nav.right);
            // A new discipline may have other rows; stay on Discipline.
            self.cursor = self.rows().iter().position(|r| *r == row).unwrap_or(0);
        }
        if nav.select {
            if self.page == Page::Selection && !row.acts() {
                if !self.may_continue() {
                    return None;
                }
                self.selection_cursor = self.cursor;
                self.page = Page::Options;
                self.cursor = self.rows().len() - 1;
                return None;
            }
            return self.select(row);
        }
        // The top screen: Back asks before the game closes. Under the main
        // menu Race Day is one of its pages: Back returns there.
        if nav.back {
            if !self.top {
                return Some(Command::Back);
            }
            self.exit_prompt = Some(1);
        }
        None
    }

    fn select(&mut self, row: Row) -> Option<Command> {
        match row {
            Row::DriverAids => {
                self.aids = crate::front_end::DriverAids::new(self.aids.values);
                self.page = Page::DriverAids;
            }
            // The other player has to be there and ready as well (`two::talk`).
            Row::GoToRace if self.for_two() => self.two.ready = self.two.somebody(),
            Row::GoToRace | Row::Advanced => {
                return Some(Command::Go { choice: self.choice.clone(), live_options: row == Row::Advanced });
            }
            Row::Update => return Some(Command::Update),
            Row::Replays => self.open_theatre(None),
            Row::MoreTracks => return Some(Command::MoreTracks),
            _ => self.cursor = (self.cursor + 1).min(self.rows().len() - 1),
        }
        None
    }

    /// Mouse: a click selects a row; a click on the selected row changes it
    /// to the next value, or on Go To Race starts the event.
    pub fn click(&mut self, index: usize) -> Option<Command> {
        let (cursor, choice, prompt) = (self.cursor, self.choice.clone(), self.exit_prompt);
        let (page, aids, aid_row) = (self.page, self.aids.values, self.aids.focused());
        let command = self.pick(index);
        let nav = Nav {
            select: true,
            ..default()
        };
        let place = command.is_some() || page != self.page || prompt.is_some() != self.exit_prompt.is_some();
        let moved = self.cursor != cursor
            || self.aids.focused() != aid_row
            || prompt.zip(self.exit_prompt).is_some_and(|(a, b)| a != b);
        let cue = crate::hud_sound::menu_cue(&nav, place, moved, self.choice != choice || self.aids.values != aids, false);
        self.sounds.extend(cue);
        self.sounds.extend(crate::hud_sound::overlay_cue(prompt.is_some(), self.exit_prompt.is_some()));
        command
    }

    fn pick(&mut self, index: usize) -> Option<Command> {
        if self.page == Page::DriverAids {
            self.aids.click(index);
            return None;
        }
        let rows = self.rows();
        let row = *rows.get(index).filter(|row| self.usable(**row))?;
        if self.cursor != index {
            self.cursor = index;
            return None;
        }
        if row.acts() {
            return self.select(row);
        }
        self.change(row, true);
        None
    }

    /// The line under Race Options, its words and its number.
    fn flashbacks(&self, labels: &Labels) -> Option<[String; 2]> {
        (self.page == Page::Options && !matches!(self.kind().kind, Kind::TimeTrial | Kind::Two)).then(|| {
            let available = grid_tools::flashback::AVAILABLE[self.choice.difficulty];
            [label(labels, "flashbacks_available", "Flashbacks available:"), available.to_string()]
        })
    }

    pub fn view(&self, labels: &Labels) -> View {
        let t = self.kind();
        let c = &self.choice;
        let l = |id: &str, fallback: &str| label(labels, id, fallback);
        if self.page == Page::DriverAids {
            return self.aids.view(labels);
        }
        let rows = self
            .rows()
            .into_iter()
            .enumerate()
            .map(|(i, row)| {
                let (name, mut value) = match row {
                    Row::Discipline => (
                        l("free_race_button_discipline", "Discipline"),
                        t.label.clone(),
                    ),
                    Row::Car => (
                        l("free_race_button_car", "Car"),
                        self.catalog.car_label(&c.car),
                    ),
                    Row::Livery => (
                        l("free_race_button_livery", "Livery"),
                        self.catalog
                            .liveries(c)
                            .into_iter()
                            .find(|(n, _)| *n == c.livery)
                            .map_or_else(String::new, |(_, name)| name),
                    ),
                    Row::Location => (
                        l("free_race_button_track_select", "Location"),
                        self.layout().venue.clone(),
                    ),
                    Row::Route => (
                        l("free_race_button_track_type", "Route"),
                        self.layout().name.clone(),
                    ),
                    Row::Laps => (l("free_race_button_laps", "Laps"), c.laps.to_string()),
                    Row::Time => (
                        l("free_race_button_time", "Time"),
                        t.times
                            .iter()
                            .find(|x| x.0 == c.minutes)
                            .map_or(String::new(), |x| x.1.clone()),
                    ),
                    Row::Opponents => ("Opponents".into(), c.opponents.min(self.most_opponents()).to_string()),
                    Row::Rivals => ("Opponents' Cars".into(), c.rivals.label().into()),
                    Row::Direction => (
                        "Direction".into(),
                        match c.direction {
                            Direction::Random => l(GridOption::Random.label_id(), "Random"),
                            Direction::Downhill => "Downhill".into(),
                            Direction::Uphill => "Uphill".into(),
                        },
                    ),
                    Row::Difficulty => (
                        l("event_options_difficulty_setting_title", "Difficulty"),
                        l(
                            &format!("difficulty_{}", c.difficulty + 1),
                            DIFFICULTIES[c.difficulty.min(DIFFICULTIES.len() - 1)],
                        ),
                    ),
                    Row::Grid => (
                        l("event_options_grid_position_title", "Grid Position"),
                        l(c.grid.label_id(), c.grid.key()),
                    ),
                    Row::DriverAids => (
                        l("event_options_driver_aids_button_title", "Driver Assists"),
                        String::new(),
                    ),
                    Row::Advanced => ("Live Video / Performance Options".into(), String::new()),
                    Row::GoToRace => (
                        l("event_options_exit_to_race_button_title", "Go To Race"),
                        String::new(),
                    ),
                    Row::Address => self.address_row(),
                    Row::OtherPlayer => self.other_row(),
                    Row::MoreTracks => ("More Tracks and Events".into(), String::new()),
                    Row::Update => ("Update".into(), self.update_row.clone().unwrap_or_default()),
                    Row::Replays => (l(crate::replay::theatre::TITLE, "Replay Theatre"), String::new()),
                };
                if self.not_known_yet(row) {
                    value = "The host chooses".into();
                }
                (name, value, self.usable(row) || self.page == Page::Options, i == self.cursor)
            })
            .collect();
        let mut help = String::new();
        if let Some([title, available]) = self.flashbacks(labels) {
            help = format!("{title} {available}");
        }
        if self.for_two() {
            help = self.help_for_two();
        }
        if t.experimental {
            let note = "Experimental: some cars of this series cannot race yet.";
            help = if help.is_empty() { note.into() } else { format!("{help}. {note}") };
        }
        View {
            title: if self.page == Page::Options {
                l("event_options_screen_title", "Race Options")
            } else {
                l("free_race_menu_screen_title", "Race Day")
            },
            subtitle: if self.not_known_yet(Row::Location) {
                t.label.clone()
            } else {
                format!("{} - {}", t.label, self.layout().venue)
            },
            rows,
            help,
            ..View::default()
        }
    }
}

// ---- Processes -----------------------------------------------------------

/// Present in a race started from the menu: leaving the event goes back.
#[derive(Resource)]
pub struct FromMenu;

/// Leaves the event: back to the menu when the race came from it, else
/// closes the app (the launchers' behaviour).
pub fn leave(exit: &mut MessageWriter<AppExit>, from_menu: bool) {
    if !from_menu {
        exit.write(AppExit::Success);
        return;
    }
    log_line!("drive_event_menu version=1 event=back_to_menu");
    exit.write(AppExit::from_code(BACK_TO_MENU as u8));
}

/// Set by a launcher's race left to the menu (`run` in main.rs): `main`
/// then opens the event menu in this process, once the race app is gone.
pub static MENU_AFTER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The menu supervisor a launcher's race started (`spawn_menu`).
#[cfg(not(target_os = "android"))]
static MENU_PROCESS: std::sync::Mutex<Option<std::process::Child>> = std::sync::Mutex::new(None);

/// A launcher's race leaving to the menu (`transition::SelfHandoff`): starts
/// `grid-app --menu` with the launcher's flags, at the race window's place.
/// Its menu writes the returned marker once it shows, and the race, black
/// with "Loading" until then, exits: no desktop shows between them.
/// Both front ends keep that contract: the one-window host
/// (front_end_host.rs, the default) and the per-process supervisor
/// (`GRID_FRONT_END=processes`, which the menu inherits).
#[cfg(not(target_os = "android"))]
pub fn spawn_menu(code: i32, at: Option<String>) -> std::io::Result<PathBuf> {
    if code != BACK_TO_MENU {
        return Err(std::io::Error::other(format!("no screen follows exit code {code}")));
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    let ready = std::env::temp_dir().join(format!("grid-handoff-{}-menu.ready", std::process::id()));
    let _ = std::fs::remove_file(&ready);
    let mut menu = std::process::Command::new(std::env::current_exe()?);
    menu.arg("--menu")
        .args(launcher_menu_flags(&args))
        .env(crate::transition::OUTER_READY_ENV, &ready);
    match at {
        Some(at) => menu.env(crate::transition::AT_ENV, at),
        None => menu.env_remove(crate::transition::AT_ENV),
    };
    let child = menu.spawn()?;
    *MENU_PROCESS.lock().unwrap_or_else(|e| e.into_inner()) = Some(child);
    Ok(ready)
}

/// After a launcher's race left to the menu: waits for the menu `spawn_menu`
/// started, or, when the race left without the fade, runs it here.
#[cfg(not(target_os = "android"))]
pub fn menu_after(flags: &[String]) -> Result<i32, Box<dyn std::error::Error>> {
    let child = MENU_PROCESS.lock().unwrap_or_else(|e| e.into_inner()).take();
    match child {
        Some(mut child) => Ok(child.wait()?.code().unwrap_or(1)),
        None => supervise(flags),
    }
}

/// The menu's flags after a launcher's race: the launcher's, without its
/// race profile (the menu reads its own saved choice).
/// The `[drive]` length lines of a free race Le Mans of `minutes`: the
/// original's free race start (0x4D4F40 → 0x67B790 → 0x646B70) stores
/// `free_race_times.minutes` × 60 s as the race time limit and laps 0, which
/// the race manager counts as unlimited (0x90E020) [V]. The career's 24 h
/// events keep their `num_laps` 8 instead (`[drive] laps` default). The
/// port's unlimited lap count is [`grid_tools::race::UNLIMITED_LAPS`]: laps
/// 0 is not a valid `[drive] laps`.
fn le_mans_drive(minutes: u32) -> String {
    format!(
        "laps = {}\ntime_limit = {}\n",
        grid_tools::race::UNLIMITED_LAPS,
        minutes * 60
    )
}

pub(crate) fn launcher_menu_flags(args: &[String]) -> Vec<String> {
    let mut flags = forwarded_flags(args, false);
    // The player's window flags (the menu's window follows them).
    flags.extend(crate::settings::window_flags(args));
    flags
}

/// The flags a supervised child gets from the supervisor's own arguments.
pub(crate) fn passed_on(args: &[String]) -> Vec<String> {
    forwarded_flags(args, true)
}

fn forwarded_flags(args: &[String], keep_settings: bool) -> Vec<String> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < args.len() {
        if crate::player::POSTPROCESS_SWITCHES.contains(&args[i].as_str()) {
            out.push(args[i].clone());
            i += 1;
        } else if matches!(
            args[i].as_str(),
            "--game-root" | "--data-dir" | "--settings" | "--aa" | "--tone-map" | "--post-saturation"
                | "--graphics" | "--grade" | "--motion-shutter" | "--lamp-signals"
                // The player's render scale and quality (player.rs).
                | "--render-height" | "--quality" | "--light-shafts" | "--mist"
        ) && i + 1 < args.len()
        {
            if keep_settings || args[i] != "--settings" {
                out.extend_from_slice(&args[i..i + 2]);
            }
            i += 2;
        } else {
            i += 1;
        }
    }
    out
}

/// `grid-app --menu ...` on the desktop: the menu process, then the chosen
/// race, and again while the race ends with "back to menu". Each is a new
/// process because winit allows one event loop per process; the leaving one
/// stays black with "Loading" until the next one shows
/// (`transition::run_supervised`, docs/SCREEN_FLOW.md). Returns the exit
/// code.
#[cfg(not(target_os = "android"))]
pub fn supervise(args: &[String]) -> Result<i32, Box<dyn std::error::Error>> {
    let exe = std::env::current_exe()?;
    let mut flags = passed_on(args);
    // The player's window flags reach the menu screen and the race (row 147).
    flags.extend(crate::settings::window_flags(args));
    let dir = flags
        .windows(2)
        .rev()
        .find(|w| w[0] == "--data-dir")
        .map(|w| PathBuf::from(&w[1]))
        .unwrap_or_else(crate::settings::default_data_dir);
    let menu = |round: u32| {
        let mut menu = std::process::Command::new(&exe);
        menu.arg("--menu-screen").args(&flags).env(ROUND_ENV, round.to_string());
        menu
    };
    let mut round = 0;
    // Started by a launcher's race that is still black (`spawn_menu`).
    let outer = std::env::var_os(crate::transition::OUTER_READY_ENV).map(PathBuf::from);
    let at = outer.as_ref().and_then(|_| std::env::var(crate::transition::AT_ENV).ok());
    let code = crate::transition::run_supervised_from(menu(0), at, outer, |code| match code {
        MENU_GO => {
            // An experimental series runs with the gate (none since F420).
            let mut race = std::process::Command::new(&exe);
            if experimental(&dir) {
                race.env("GRID_SERIES_EXPERIMENTAL", "1");
            }
            race.args(&flags)
                .arg("--settings")
                .arg(dir.join(PROFILE))
                .arg("--from-menu");
            if let Some(ticks) = race_ticks() {
                race.args(["--drive-ticks", &ticks.to_string()]);
            }
            Some(race)
        }
        BACK_TO_MENU => {
            round += 1;
            Some(menu(round))
        }
        _ => None,
    })?;
    Ok(code)
}

/// The menu's round under the supervisor: 0, then one more after each race
/// (`GRID_MENU_AUTO_RACES`).
#[cfg(not(target_os = "android"))]
const ROUND_ENV: &str = "GRID_MENU_ROUND";

/// The menu's round in the one-window front end (front_end_host.rs), which
/// counts the menu's own Go presses instead of setting `GRID_MENU_ROUND`; a
/// launcher race the host started with (`run_race`) does not count.
pub(crate) static HOST_ROUND: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Diagnostics `GRID_MENU_AUTO`: whether this menu presses Continue (its
/// round is below `GRID_MENU_AUTO_RACES`, default 1) or Back (quits).
#[cfg(not(target_os = "android"))]
fn auto_continue() -> bool {
    let number = |name: &str| std::env::var(name).ok().and_then(|v| v.parse::<u32>().ok());
    let round = number(ROUND_ENV).unwrap_or_else(|| HOST_ROUND.load(std::sync::atomic::Ordering::Relaxed));
    round < number("GRID_MENU_AUTO_RACES").unwrap_or(1)
}

/// Diagnostics `GRID_MENU_AUTO=TICKS` (unattended checks, desktop; the build
/// gate's event-menu default, docs/TOOLCHAIN.md "Build gate"): the menu
/// presses Continue after 3 s with its current choice, and the supervisor
/// runs that race as a scripted run of TICKS ticks, so `GRID_AUTOPILOT` drives.
pub(crate) fn auto_ticks() -> Option<u64> {
    crate::dev::var("GRID_MENU_AUTO").ok()?.parse().ok()
}

/// A bounded diagnostic race need not trigger menu input. In particular a
/// window test can choose a *different* second race after the first finish.
pub(crate) fn race_ticks() -> Option<u64> {
    auto_ticks().or_else(|| crate::dev::var("GRID_MENU_DRIVE_TICKS").ok()?.parse().ok())
}

/// Whether the saved choice is an experimental event (Le Mans Series).
pub(crate) fn experimental(dir: &Path) -> bool {
    let mut s = crate::settings::Settings::new();
    grid_formats::game_fs::read_to_string(dir.join("settings.ini"))
        .is_ok_and(|text| s.apply(text.trim_start_matches('\u{feff}'), dir).is_ok())
        && grid_tools::series::is_experimental(&saved(&s.event).key)
}

/// Android developer bench: sets the bench file's `env` lines (row 504). Called
/// at the start of `main`, before anything reads and keeps a switch such as
/// `GRID_MOBILE_PRESET` or `GRID_COMPUTE_THREADS`; [`android_args`] reads the
/// arguments and consumes the file later, once the game data is ready.
#[cfg(target_os = "android")]
pub fn android_bench_env() {
    let bench = crate::settings::default_data_dir().join(BENCH_ARGS);
    if crate::dev::ENABLED && let Ok(text) = grid_formats::game_fs::read_to_string(&bench) {
        for (name, value) in bench_split(bench_args(&text)).1 {
            // SAFETY: the developer bench start, before the app is built: no
            // thread of ours reads the environment yet.
            unsafe { std::env::set_var(name, value) };
        }
    }
}

/// Android: the arguments of this start: the menu (its races run in the same
/// host, front_end_host.rs), unless `[front_end] event_menu = off`, which
/// keeps the old direct start, or a developer bench.
#[cfg(target_os = "android")]
pub fn android_args() -> Vec<String> {
    let dir = crate::settings::default_data_dir();
    // Developer bench (tools/android_bench.ps1, docs/ANDROID_GPU.md): one
    // argument per line, e.g. `--settings <dir>/bench.ini` and `--drive-ticks
    // N`. Consumed first, like the marker, so the next start is normal.
    let bench = dir.join(BENCH_ARGS);
    if crate::dev::ENABLED && let Ok(text) = grid_formats::game_fs::read_to_string(&bench) {
        let _ = std::fs::remove_file(&bench);
        let (args, env) = bench_split(bench_args(&text));
        // [`android_bench_env`] has set the switches already.
        println!("android_bench args={args:?} env={env:?} mobile_preset={}", crate::mobile::enabled());
        return args;
    }
    // The menu now starts its races in the same activity (front_end_host.rs);
    // a marker an older build left would otherwise never go.
    let _ = std::fs::remove_file(dir.join(OLD_GO_MARKER));
    let menu = crate::settings::load(&[])
        .map(|s| s.event_menu != Some(false))
        .unwrap_or(true);
    if menu {
        vec!["--menu-screen".into()]
    } else {
        Vec::new()
    }
}

/// The menu's starting choice (F451): `settings.ini`'s `[event]` (the last
/// Continue), unless the bundled APK's `event.ini` is newer than the last
/// menu profile (`event-menu.ini`). A new bundle (the drift APK) then opens
/// on its own event even when an earlier APK left a saved Race choice, which
/// otherwise always wins because `settings.ini` is read after `event.ini`.
fn starting_event(merged: &[(String, String)], dir: &std::path::Path) -> Vec<(String, String)> {
    let modified = |name: &str| {
        grid_formats::game_fs::metadata(dir.join(name))
            .and_then(|m| m.modified())
            .ok()
    };
    let newer = match (modified("event.ini"), modified(PROFILE)) {
        (Some(_), None) => true,
        (Some(event), Some(profile)) => event > profile,
        _ => false,
    };
    if newer && let Ok(text) = grid_formats::game_fs::read_to_string(dir.join("event.ini")) {
        let mut seed = crate::settings::Settings::default();
        if seed.apply(text.trim_start_matches('\u{feff}'), dir).is_ok() && !seed.event.is_empty() {
            log_line!("drive_event_menu version=1 event=start source=event.ini");
            return seed.event;
        }
    }
    merged.to_vec()
}

// ---- The menu screen -----------------------------------------------------

#[derive(Resource)]
struct Saving {
    game_root: PathBuf,
    settings: PathBuf,
    profile: PathBuf,
}

/// `--menu-routes`: prints one `menu_route` line per route the menu offers
/// with every event type that runs it and the first car each offers
/// (tools/route_graphics_audit.py).
/// `--menu-routes [DIR]`: every route the menu offers. With DIR, also
/// writes for each the settings profile the menu would write for the first
/// event type offering it, with that type's defaults
/// (`DIR/<route slug>.ini`; a Touge layout also uphill, `-up.ini`), the
/// profiles tools/route_graphics_audit.py drives.
#[cfg(not(target_os = "android"))]
pub fn list_routes(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let out = args.first().filter(|a| !a.starts_with("--")).map(PathBuf::from);
    let profile_args = if out.is_some() { &args[1..] } else { args };
    let settings = crate::settings::load(profile_args)?;
    let root = crate::game_root(settings.root.clone())?;
    let labels = Labels::load(&root);
    let catalog = Catalog::load(&root, &labels);
    if let Some(dir) = &out {
        std::fs::create_dir_all(dir)?;
    }
    for (route, venue, events) in catalog.routes() {
        println!("menu_route route={route} venue={venue:?} events={}", events.join(","));
        let Some(dir) = &out else { continue };
        for (kind, choice) in catalog.route_choices(&route) {
            let slug = route.trim_start_matches("tracks/").replace('/', "-");
            let subroute = choice.direction.subroute().expect("route audits use explicit directions");
            let up = if subroute == 1 { "-up" } else { "" };
            let path = dir.join(format!("{slug}{up}.ini"));
            std::fs::write(&path, race_profile_of(kind, &choice, subroute, &catalog.custom_run(&choice, 0)))?;
            println!(
                "menu_route_profile route={route} type={} car={} subroute={} path={}",
                choice.key,
                choice.car,
                subroute,
                path.display()
            );
        }
    }
    Ok(())
}

impl Catalog {
    fn read_records(&mut self, db: &grid_formats::database::Database) {
        for kind in &self.types {
            for layout in &kind.layouts {
                let known = self.records.entry(layout.route.clone()).or_default();
                let missing: Vec<_> = kind.cars.iter().filter(|car| !known.contains_key(*car)).collect();
                if missing.is_empty() { continue; }
                let Some(model) = crate::race_osd::track_model(db, &layout.route).and_then(|m| m.int("id")) else { continue };
                known.extend(missing.into_iter().filter_map(|car| Some((car.clone(), crate::race_hud::WorldRecord::on(db, model, car)?))));
            }
        }
    }

    /// Player's IBLiveryCombo (0x4EA3B0): table order, selected vehicle ID
    /// and discipline limit. `not_in_free_race` belongs to the AI picker.
    fn read_stock_liveries(
        &mut self,
        root: &Path,
        labels: &Labels,
        db: &grid_formats::database::Database,
    ) {
        let (Some(vehicles), Some(liveries), Some(disciplines)) = (
            db.table("vehicle"), db.table("vehicle_livery"), db.table("free_race_discipline"),
        ) else {
            return;
        };
        let team = grid_tools::career::save::load(&crate::settings::data_dir().join(crate::career_screen::SAVE)).ok();
        let named_team = team.as_ref().is_some_and(|team| team.team_founded && !team.team_name.trim().is_empty());
        self.team_design = team_design(root, db, team.as_ref().and_then(|team| team.team_livery));
        for event in &self.types {
            let discipline = disciplines.rows()
                .find(|row| row.text("name_string_id").is_some_and(|name| name.eq_ignore_ascii_case(&event.key)))
                .and_then(|row| row.int("id"));
            let le_mans = event.key.eq_ignore_ascii_case("Le_Mans") || event.key.eq_ignore_ascii_case("le_mans_series");
            let mut models = BTreeMap::new();
            for stem in &event.cars {
                let Ok(model) = Car::new(stem) else { continue };
                let Some(vehicle) = vehicles.rows()
                    .find(|r| r.text("file_string") == Some(stem.as_str()) && r.int("count_towards_achievement") == Some(1))
                    .and_then(|r| r.int("id")) else { continue };
                let mut admitted = Vec::new();
                let mut fallback = None;
                for row in liveries.rows().filter(|r| r.int("vehicle_id") == Some(vehicle)) {
                    let file = row.text("file_string").unwrap_or("");
                    let Some(selection) = Livery::from_file(stem, file) else { continue };
                    let available = match selection {
                        Livery::Number(index) => grid_formats::game_fs::is_file(root.join(model.livery(index))),
                        Livery::Hero => grid_formats::game_fs::is_file(root.join(crate::car_load::hero_livery(&model))),
                        Livery::Team => self.team_design.is_some() && crate::team_livery::available(root, &model),
                    };
                    if !available {
                        continue;
                    }
                    let name = row.text("livery_name_string_id").filter(|name| !name.is_empty())
                        .map(|id| label(labels, &format!("db_{id}"), id))
                        .unwrap_or_else(|| label(labels, "free_race_button_livery", "Livery"));
                    if selection == Livery::Team && fallback.is_none() {
                        fallback = Some((selection, name.clone()));
                    }
                    let limit = row.int("limit_to_free_race_discipline").unwrap_or(-1);
                    let allowed = if limit > 0 { Some(limit) == discipline } else { !le_mans || selection == Livery::Team };
                    if allowed && (selection != Livery::Team || named_team)
                        && !admitted.iter().any(|(old, _)| *old == selection)
                    {
                        admitted.push((selection, name));
                    }
                }
                if admitted.is_empty() {
                    admitted.extend(fallback);
                }
                if !admitted.is_empty() {
                    models.insert(stem.clone(), admitted);
                }
            }
            self.stock_liveries.insert(event.key.clone(), models);
        }
    }

    fn validate_livery(&self, choice: &mut Choice) {
        let rows = self.liveries(choice);
        if !rows.iter().any(|(livery, _)| *livery == choice.livery) {
            choice.livery = rows[0].0;
        }
    }

    pub fn liveries(&self, choice: &Choice) -> Vec<LiveryRow> {
        let mut out = self.stock_liveries.get(&choice.key)
            .and_then(|models| models.get(&choice.car)).cloned()
            .unwrap_or_else(|| vec![(Livery::Number(0), "Original".to_owned())]);
        if let Some(extra) = self.extra_liveries.get(&choice.car) {
            out.extend(extra.iter().map(|(index, name)| (Livery::Number(*index), name.clone())));
        }
        out
    }

    /// Every route the menu offers, in first-offered order, with its venue
    /// and `KEY:CAR` for each event type that runs it.
    pub fn routes(&self) -> Vec<(String, String, Vec<String>)> {
        let mut out: Vec<(String, String, Vec<String>)> = Vec::new();
        for t in &self.types {
            for l in &t.layouts {
                let event = format!("{}:{}", t.key, t.cars.first().map_or("-", String::as_str));
                match out.iter_mut().find(|(r, ..)| *r == l.route) {
                    Some((.., events)) => events.push(event),
                    None => out.push((l.route.clone(), format!("{} {}", l.venue, l.name), vec![event])),
                }
            }
        }
        out
    }

    /// The default choice of the first event type offering `route`, and
    /// for a type with directions also the other direction.
    pub fn route_choices(&self, route: &str) -> Vec<(Kind, Choice)> {
        let offering = || self.types.iter().filter(|t| t.layouts.iter().any(|l| l.route == route));
        // The original's own events first; the surveyed circuits keep the
        // launchers' race.
        let own = |t: &&EventType| matches!(t.kind, Kind::Custom | Kind::TimeTrial);
        let first = if route::CIRCUITS.contains(&route) { None } else { offering().find(|t| !own(t)) };
        let Some(t) = first.or_else(|| offering().next()) else {
            return Vec::new();
        };
        let old = Choice {
            key: t.key.clone(), route: route.to_owned(), direction: Direction::Downhill,
            rivals: Rivals::Same, ..Choice::default()
        };
        let first = t.choice(&old);
        let mut out = vec![(t.kind, first.clone())];
        let road = |l: &Layout| l.route == route && l.course == Course::Road { both: true };
        if t.directions || (t.kind == Kind::Custom && t.layouts.iter().any(road)) {
            out.push((t.kind, t.choice(&Choice { direction: Direction::Uphill, ..old })));
        }
        out
    }
}

/// Runs the menu as its own app (`--menu-screen`). Exits with [`MENU_GO`]
/// after Continue, 0 after Back.
pub fn screen(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    match screen_app(args, false)?.run() {
        AppExit::Error(code) => crate::log_out::exit(i32::from(code.get())),
        AppExit::Success => Ok(()),
    }
}

/// The menu app, built but not run. Its app exit is [`MENU_GO`] after
/// Continue, success after Back. `hosted`: driven inside the one-window
/// front end (front_end_host.rs), without a winit plugin of its own.
pub fn screen_app(args: &[String], hosted: bool) -> Result<App, Box<dyn std::error::Error>> {
    let profile = crate::settings::load(args)?;
    let trouble = crate::online::take_trouble();
    let root = match crate::game_root(profile.root.clone()) {
        #[cfg(not(target_os = "android"))]
        Err(error) if error.is::<crate::GameInstallNotFound>() => {
            eprintln!("DRIG: {error}");
            return Ok(missing_install_app(hosted, error));
        }
        root => root?,
    };
    println!("game_root path={}", root.display());
    let labels = Labels::load(&root);
    #[cfg_attr(target_os = "android", allow(unused_mut))]
    let mut catalog = Catalog::load(&root, &labels);
    if catalog.types.is_empty() {
        return Err(format!(
            "no event can run with the game data in {} (docs/EVENT_MENU.md)",
            root.display()
        )
        .into());
    }
    let start = starting_event(&profile.event, crate::settings::data_dir());
    let (first, quick) = quick_start(&catalog, saved(&start));
    let difficulties = unlocked_difficulties(&root, crate::settings::data_dir());
    // Not on phones yet: nothing there types an address.
    #[cfg(not(target_os = "android"))]
    catalog.add_race_for_two();
    let mut menu = Menu::with_difficulties(catalog, &first, difficulties);
    #[cfg(target_os = "android")]
    {
        menu.more_tracks = crate::android::can_add_content();
    }
    log_line!(
        "drive_event_menu version=1 event=open types={}",
        menu.catalog
            .types
            .iter()
            .map(|t| format!("{}:{}x{}", t.key, t.layouts.len(), t.cars.len()))
            .collect::<Vec<_>>()
            .join(",")
    );
    log_line!(
        "drive_event_menu version=1 event=selection type={} route={} car={} laps={}",
        menu.choice.key, menu.choice.route, menu.choice.car, menu.choice.laps,
    );
    menu.aids = crate::front_end::DriverAids::new(profile.assists()?);
    menu.heat = profile.heat;
    menu.live_options = profile.front_end != Some(false);
    // The one-window front end alone can start a saved race.
    menu.replays = hosted && grid_tools::extra_content::cut_content();
    if let Some(played) = crate::replay::save::take_played().filter(|_| menu.replays) {
        menu.open_theatre(Some(&played));
    }
    let address = start.iter().rev().find(|(key, _)| key == "address").map(|(_, value)| value.clone());
    if let Some(why) = &trouble {
        log_line!("race_for_two version=1 event=back why={why:?}");
    }
    menu.two = two::Two::new(address.unwrap_or_default(), trouble);
    let input_settings = profile.input()?;
    #[cfg(target_os = "android")]
    let touch_screen = crate::android::touch_screen();
    #[cfg(not(target_os = "android"))]
    let touch_screen = false;
    let touch = input_settings.touch_active(touch_screen);
    let (actions, pad) = crate::input::load(&root, &input_settings, touch)?;
    println!("drive_input {input_settings} pad_preset={pad} menu=on");
    let data = crate::settings::data_dir();
    menu.lap_bests = crate::achievements::race::Progress::load(data).lap_bests;
    // Phones have no garage behind the menu (below). The mobile preset leaves
    // it out on a desktop as well: the APK's file check (trace_bundle_files.ps1)
    // runs the menu that way and must read the files a phone reads.
    #[cfg(not(target_os = "android"))]
    let garage = if hosted && !crate::mobile::enabled() {
        match crate::garage_world::prepare_race_day(&root, data).and_then(|garage| {
            crate::hosted_garage_app(&root, &profile, garage, crate::garage_world::HostedMenu::RaceDay)
        }) {
            Ok(app) => {
                log_line!("raceday_garage event=ready zone=01 suffix=_sub");
                Some(app)
            }
            Err(error) => {
                eprintln!("Race Day garage unavailable: {error}");
                None
            }
        }
    } else {
        None
    };
    #[cfg(not(target_os = "android"))]
    let mut app = garage.unwrap_or_else(|| plain_menu_app(&profile, hosted));
    #[cfg(target_os = "android")]
    let mut app = plain_menu_app(&profile, hosted);
    // The overlay fades in from black and out to "Loading" on Go To Race.
    crate::transition::install(&mut app, labels.get("loading"), crate::transition::Start::Screen);
    crate::transition::borders(&mut app);
    let effects = profile.sound_effects.unwrap_or(crate::pause_menu::Options::default().effects);
    crate::hud_sound::install_front_end(&mut app, &root, effects);
    let music = profile.sound_music.unwrap_or(crate::pause_menu::Options::default().music);
    crate::music_sound::install_menu(&mut app, &root, music);
    crate::frame_pacing::install_window_shots(&mut app);
    crate::input::install(&mut app, actions);
    #[cfg(target_os = "android")]
    crate::android_pad::install(&mut app);
    if touch {
        // The P11 menu zones (UP/DOWN, < >, OK, BACK); the driving layer never shows.
        crate::touch_controls::install(
            &mut app,
            crate::touch_controls::Steering::Buttons.into(),
            input_settings.device == crate::input::Device::Auto,
        );
    }
    if quick {
        app.insert_resource(QuickGo(false));
    }
    // No update question in a quick start or automatic menu run.
    if !quick && auto_ticks().is_none() {
        app.insert_resource(crate::update::config(&profile, data.join("settings.ini")));
    }
    crate::front_font::install(&mut app, &root);
    crate::button_art::install(&mut app, &root);
    crate::menu_panel::install(&mut app, crate::menu_panel::Owner::Page);
    app.insert_resource(menu)
        .insert_resource(labels)
        .insert_resource(Saving {
            game_root: root,
            settings: data.join("settings.ini"),
            profile: data.join(PROFILE),
        })
        .add_systems(PostStartup, spawn)
        .add_systems(Update, (update, present).chain().before(crate::garage_world::GarageCameraUpdate));
    #[cfg(not(target_os = "android"))]
    app.insert_resource(two::Room::new(profile.player_name.as_deref()))
        .add_systems(Update, two::talk.before(update));
    Ok(app)
}

fn plain_menu_app(profile: &crate::settings::Settings, hosted: bool) -> App {
    let mut app = App::new();
    // The player's window preferences (row 147).
    let (shown, size) = profile.window_shape(crate::settings::WINDOW_SIZE);
    let plugins = crate::with_profile(DefaultPlugins.set(WindowPlugin {
        // Centred like a supervised race window, or where the last race's
        // window was (transition::window).
        primary_window: Some(crate::transition::window(&mut app, Window {
            title: "DRIG".into(),
            resolution: size.into(),
            mode: shown,
            position: bevy::window::WindowPosition::Centered(bevy::window::MonitorSelection::Primary),
            present_mode: profile.present_mode.unwrap_or_default(),
            ..default()
        })),
        exit_condition: if hosted {
            bevy::window::ExitCondition::DontExit
        } else {
            bevy::window::ExitCondition::OnAllClosed
        },
        ..default()
    }), false);
    // GRID_AUDIO=off: no audio device (silent research runs).
    let plugins = if crate::frame_pacing::audio_off() {
        plugins.disable::<bevy::audio::AudioPlugin>()
    } else {
        plugins
    };
    #[cfg(target_os = "macos")]
    let plugins = if hosted { plugins } else { plugins.disable::<bevy::gilrs::GilrsPlugin>() };
    let plugins = crate::texture_upload::ui_device(plugins);
    app.add_plugins(if hosted { crate::front_end_host::hosted(plugins, crate::front_end_host::Gpu::Ui) } else { plugins });
    #[cfg(target_os = "macos")]
    if !hosted {
        crate::macos_pad::install(&mut app);
    }
    crate::ui_font::install(&mut app);
    crate::refresh_pace::install(
        &mut app,
        profile.video_refresh_pacing(),
        crate::android_cap(profile),
        profile.video_fps_limit(),
    );
    crate::rest_pace::install_menu(&mut app);
    #[cfg(target_os = "android")]
    crate::android_display::install(&mut app, profile.video_refresh_hz());
    app.insert_resource(ClearColor(Color::srgb(0.055, 0.07, 0.095)))
        .add_systems(Startup, |mut commands: Commands| {
            commands.spawn((Camera2d, crate::ViewerCamera));
        });
    app
}

/// A fresh Linux install can open the engine before the owner has selected GRID.
/// This screen uses the engine's bundled font and needs no game data.
/// The page for a start without a game. Escape or Enter closes the program.
#[cfg(not(target_os = "android"))]
pub(crate) fn missing_install_app(hosted: bool, error: Box<dyn std::error::Error>) -> App {
    let advice =
        error.downcast_ref::<crate::GameInstallNotFound>().map_or_else(|| error.to_string(), |e| e.advice());
    let mut app = App::new();
    let plugins = DefaultPlugins
        .set(WindowPlugin {
            primary_window: Some(crate::transition::window(&mut app, Window {
                title: "DRIG".into(),
                resolution: (720, 420).into(),
                ..default()
            })),
            ..default()
        })
        .disable::<bevy::audio::AudioPlugin>();
    let plugins = crate::texture_upload::ui_device(plugins);
    app.add_plugins(if hosted {
        crate::front_end_host::hosted(plugins, crate::front_end_host::Gpu::Ui)
    } else {
        plugins
    });
    crate::ui_font::install(&mut app);
    app.insert_resource(ClearColor(Color::srgb(0.055, 0.07, 0.095)))
        .add_systems(Update, |keys: Res<ButtonInput<KeyCode>>, mut exit: MessageWriter<AppExit>| {
            if keys.any_just_pressed([KeyCode::Escape, KeyCode::Enter]) {
                exit.write(AppExit::Success);
            }
        })
        .add_systems(Startup, move |mut commands: Commands| {
            let camera = commands.spawn(Camera2d).id();
            commands.spawn((
                Node {
                    width: percent(100.),
                    height: percent(100.),
                    flex_direction: FlexDirection::Column,
                    justify_content: JustifyContent::Center,
                    padding: UiRect::all(px(32.)),
                    row_gap: px(16.),
                    ..default()
                },
                crate::text_layers::TextLayer::Pages,
                UiTargetCamera(camera),
            )).with_children(|panel| {
                panel.spawn((
                    Text::new("GRID (2008) files required"),
                    TextFont { font_size: FontSize::VMin(5.6), ..default() },
                    TextColor(Color::WHITE),
                ));
                panel.spawn((
                    Text::new(format!("{advice}\n\nEsc: close")),
                    TextFont { font_size: FontSize::VMin(3.2), ..default() },
                    TextColor(Color::WHITE),
                ));
            });
        });
    app
}

/// The player's quick start (`--race`, `--track`, player.rs): the first menu
/// of the run continues at once, with `saved` or the track's first event.
/// An unknown track opens the menu as usual.
/// The Race Options levels the player's career unlocked
/// (`Career::unlocked_difficulties`, 0x657280 [V]): [`OFFERED_DIFFICULTIES`]
/// without a readable career save or game data.
fn unlocked_difficulties(root: &Path, data: &Path) -> usize {
    let path = data.join(crate::career_screen::SAVE);
    if !path.exists() {
        return OFFERED_DIFFICULTIES;
    }
    let levels = grid_tools::career::save::load(&path)
        .map_err(|e| e.to_string())
        .and_then(|career| {
            let catalogue = grid_tools::career::Catalogue::load(root).map_err(|e| e.to_string())?;
            Ok(career.unlocked_difficulties(&catalogue))
        });
    match levels {
        Ok(levels) => {
            println!("drive_event_menu difficulties={levels}");
            levels
        }
        Err(error) => {
            println!("drive_event_menu difficulties={OFFERED_DIFFICULTIES} career={error}");
            OFFERED_DIFFICULTIES
        }
    }
}

fn quick_start(catalog: &Catalog, saved: Choice) -> (Choice, bool) {
    let Some(quick) = crate::player::take_quick_start() else {
        return (saved, false);
    };
    let Some(track) = quick.track.as_deref() else {
        return (saved, true);
    };
    let routes = catalog.routes();
    let route = crate::player::resolve_track(
        track,
        routes.iter().map(|(route, venue, _)| (route.as_str(), venue.as_str())),
    );
    match route.and_then(|route| catalog.route_choices(&route).into_iter().next()) {
        Some((_, choice)) => {
            println!("quick_start track={track} route={} type={}", choice.route, choice.key);
            (choice, true)
        }
        None => {
            println!("DRIG: no track matches {track:?} (--list-tracks lists them); the menu opens");
            (saved, false)
        }
    }
}

/// Present while a quick start is due; true once it pressed Continue.
#[derive(Resource)]
struct QuickGo(bool);

const PLATES: usize = crate::garage_menu::RACE_DAY_PLATES.len();

/// The first row to show of `count`: the chosen one keeps a neighbour in view
/// on either side, so a click on the last plate goes on.
fn slide(first: usize, cursor: usize, count: usize) -> usize {
    first
        .min(cursor.saturating_sub(1))
        .max((cursor + 2).saturating_sub(PLATES))
        .min(count.saturating_sub(PLATES))
}

#[derive(Component)]
struct RowText(usize);
/// Room for every selection row, including the Update row and mod livery.
const ROWS: usize = 12;

/// The click areas of the garage's 3D rows.
fn spawn(
    mut commands: Commands,
    camera: Single<Entity, With<crate::ViewerCamera>>,
    mut images: ResMut<Assets<Image>>,
) {
    let arrow = images.add(crate::menu_panel::triangle());
    commands
        .spawn((
            Node { width: percent(100.), height: percent(100.), ..default() },
            crate::text_layers::TextLayer::Menu,
            UiTargetCamera(*camera),
        ))
        .with_children(|screen| {
            for i in 0..ROWS {
                screen.spawn((
                    RowText(i),
                    crate::garage_menu::GarageHit(i),
                    Button,
                    Node { display: Display::None, position_type: PositionType::Absolute, ..default() },
                ));
            }
            for below in [false, true] {
                screen.spawn((
                    crate::garage_menu::MoreRows(below),
                    ImageNode {
                        image: arrow.clone(),
                        // The plates' own arrows.
                        color: Color::srgb(0.83, 0.79, 0.71),
                        ..default()
                    },
                    UiTransform {
                        // Centred on the plate's height, half its own width away.
                        translation: Val2::percent(-150., -50.),
                        rotation: Rot2::degrees(if below { 90. } else { -90. }),
                        ..default()
                    },
                    Node { display: Display::None, position_type: PositionType::Absolute, aspect_ratio: Some(1.), ..default() },
                ));
            }
        });
}

// Android has no GRID_MENU_AUTO diagnostics (`time`, `auto_quit`).
#[cfg_attr(target_os = "android", allow(unused_variables, unused_mut))]
#[allow(clippy::too_many_arguments)]
fn update(
    mut menu: ResMut<Menu>,
    (mut actions, mut pointer): (ResMut<crate::input::Actions>, crate::menu_panel::Pointer),
    clicks: Query<(&Interaction, &RowText), Changed<Interaction>>,
    saving: Res<Saving>,
    time: Res<Time<Real>>,
    mut fade: ResMut<crate::transition::Fade>,
    mut done: Local<bool>,
    sink: Option<Res<crate::hud_sound::HudSink>>,
    quick: Option<ResMut<QuickGo>>,
    updates: Option<Res<crate::update::Config>>,
    mut art: Option<ResMut<crate::garage_menu::Menu>>,
) {
    let pointed = pointer.read(crate::menu_panel::Owner::Page);
    if *done || !fade.accepts_menu_input() {
        return;
    }
    // In-app update (docs/UPDATES.md): the health report of a new version,
    // the daily check, the question once per run, the row.
    crate::update::tick(updates.as_deref(), time.elapsed_secs());
    if let Some(config) = updates.as_deref()
        && menu.page == Page::Selection
        && menu.exit_prompt.is_none()
        && crate::update::ask_due(config)
    {
        menu.ask_update();
        log_line!("drive_event_menu version=1 event=update_prompt");
        // The sampled controls still belong to Selection, not the new prompt.
        if let Some(art) = art.as_deref_mut() {
            art.asleep = true;
        }
        crate::hud_sound::drain(&mut menu.sounds, sink.as_deref());
        return;
    }
    menu.set_update(crate::update::row());
    let mut repeat = menu.repeat;
    let mut nav = crate::pause_menu::nav(&actions, &mut repeat, time.delta_secs());
    menu.repeat = repeat;
    // Escape is both Pause and Menu Back.
    nav.back |= nav.pause;
    if std::mem::take(&mut menu.two.typed) {
        // The digits of the number pad are menu keys elsewhere.
        nav = Nav::default();
    }
    // The mouse or a finger on the shared panel.
    nav = pointed.merge(nav, &mut actions);
    if let Some(line) = pointed.line {
        menu.point(line);
    }
    // The player's quick start: select the event's Race Options, leaving Go
    // To Race for the player.
    if let Some(mut quick) = quick
        && !quick.0
        && time.elapsed_secs() >= 0.5
    {
        quick.0 = true;
        menu.cursor = menu.go_on();
        nav.select = true;
    }
    // Diagnostics GRID_MENU_AUTO: Continue with the current choice 3 s after
    // start (each menu is its own process or, in the host, its own app), or
    // close without the exit prompt once its rounds are done.
    let mut auto_quit = false;
    #[cfg(not(target_os = "android"))]
    if auto_ticks().is_some() && time.elapsed_secs() >= 3. {
        if auto_continue() {
            menu.cursor = menu.go_on();
            nav.select = true;
        } else {
            auto_quit = true;
        }
    }
    let prompt = menu.exit_prompt.is_some();
    let page = menu.drawn;
    let theatre = menu.theatre.is_some();
    let hit = clicks.iter().find_map(|(interaction, row)| {
        // The garage's rows stay behind a question, which has its own answers.
        (!prompt && !theatre && *interaction == Interaction::Pressed).then_some(row.0)
    });
    let command = if auto_quit { Some(Command::Quit) } else { menu.input(nav, hit) };
    let command = if menu.two.go.is_some() {
        Some(Command::Go { choice: menu.choice.clone(), live_options: false })
    } else {
        command
    };
    if menu.exit_prompt.is_some() != prompt {
        log_line!("drive_event_menu version=1 event=exit_prompt open={}", u8::from(!prompt));
    }
    if menu.page != page {
        menu.drawn = menu.page;
        log_line!("drive_event_menu version=1 event=page page={:?}", menu.page);
        if let Some(art) = art.as_deref_mut() {
            let backwards = matches!((page, menu.page),
                (Page::Options | Page::DriverAids, Page::Selection) | (Page::DriverAids, Page::Options));
            art.race_day_page(menu.page.garage_screen(), backwards);
        }
    }
    if let Some(art) = art.as_deref_mut() {
        art.asleep = menu.exit_prompt.is_some();
        // The garage's words make room for the page.
        if menu.theatre.is_some() {
            art.show(None);
        } else if theatre {
            art.race_day_page(menu.page.garage_screen(), true);
        }
    }
    crate::hud_sound::drain(&mut menu.sounds, sink.as_deref());
    match command {
        Some(Command::Go { choice, live_options }) => {
            *done = true;
            let kind = menu.kind().kind;
            match go(&saving, kind, &choice, menu.aids.values, live_options, &menu.catalog, &menu.two) {
                Ok(subroute) => {
                    log_line!(
                        "drive_event_menu version=1 event=go type={} route={} car={} laps={} opponents={} time={} subroute={}",
                        choice.key,
                        choice.route,
                        choice.car,
                        choice.laps,
                        choice.opponents,
                        choice.minutes,
                        subroute
                    );
                    // The original's `fade_to_black_quickest`, then the
                    // loading overlay until the race shows (transition.rs).
                    fade.leave(
                        crate::transition::Next::Code(MENU_GO as u8),
                        crate::transition::Speed::Quick,
                        "menu_go",
                    );
                }
                Err(error) => {
                    *done = false;
                    menu.two.failed("The race could not be prepared");
                    warn!("event not started: {error}");
                    log_line!("drive_event_menu version=1 event=go_failed error={error:?}");
                }
            }
        }
        Some(Command::SaveAids(aids)) => {
            match crate::settings::save_driver_aids(&saving.settings, &aids) {
                Ok(()) => log_line!("drive_event_menu version=1 event=save_aids assists={aids}"),
                Err(error) => warn!("driver aids not saved: {error}"),
            }
        }
        Some(Command::Update) => {
            if crate::update::select() == crate::update::Selected::Restart {
                *done = true;
                log_line!("drive_event_menu version=1 event=update_restart");
                fade.leave(
                    crate::transition::Next::Code(crate::update::RESTART as u8),
                    crate::transition::Speed::Quick,
                    "update_restart",
                );
            }
        }
        Some(Command::MoreTracks) => {
            *done = true;
            let kept = remember(&saving, menu.kind().kind, &menu.choice, &menu.two);
            log_line!("drive_event_menu version=1 event=more_tracks choice_kept={}", kept.is_ok());
            // The import's screens are Android's own; they open in a new process, whose menu then finds the files.
            #[cfg(target_os = "android")]
            crate::android::add_content();
        }
        Some(Command::UpdateAnswer(yes)) => {
            if let Some(config) = updates.as_deref() {
                crate::update::answer(yes, config);
            }
        }
        Some(Command::Replay) => {
            *done = true;
            log_line!("drive_event_menu version=1 event=replay");
            fade.leave(
                crate::transition::Next::Code(MENU_GO as u8),
                crate::transition::Speed::Quick,
                "menu_replay",
            );
        }
        Some(Command::Quit) => {
            // Yes on the exit prompt: the game closes on every platform
            // (Android: main.rs `hosted` finishes the activity).
            *done = true;
            log_line!("drive_event_menu version=1 event=quit");
            fade.leave(
                crate::transition::Next::Close,
                crate::transition::Speed::Quick,
                "menu_quit",
            );
        }
        Some(Command::Back) => {
            // The same success exit; the host opens the main menu
            // (front_end_host.rs, home Career).
            *done = true;
            log_line!("drive_event_menu version=1 event=back_to_main_menu");
            fade.leave(
                crate::transition::Next::Close,
                crate::transition::Speed::Quick,
                "menu_back",
            );
        }
        None => {}
    }
}

/// Keeps the choice for the next start of the menu.
fn remember(saving: &Saving, kind: Kind, choice: &Choice, two: &two::Two) -> Result<(), String> {
    let old = match grid_formats::game_fs::read_to_string(&saving.settings) {
        Ok(text) => text.trim_start_matches('\u{feff}').to_owned(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(format!("{}: {e}", saving.settings.display())),
    };
    let mut keys = keys(choice);
    if kind == Kind::Two && !two.address.is_empty() {
        keys.push(("address", Some(two.address.clone())));
    }
    let new = crate::settings::with_keys(&old, "event", &keys);
    let mut check = crate::settings::Settings::new();
    let dir = saving.settings.parent().unwrap_or(Path::new("."));
    check.apply(&new, dir)?;
    if saved(&check.event) != *choice {
        return Err("saved event choice does not read back".into());
    }
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    crate::settings::write_replacing(&saving.settings, new)
        .map_err(|e| format!("{}: {e}", saving.settings.display()))
}

/// Save the preference, then draw once for the whole race, including restarts.
fn go(
    saving: &Saving,
    kind: Kind,
    choice: &Choice,
    aids: grid_tools::source_vehicle::assists::Assists,
    live_options: bool,
    catalog: &Catalog,
    two: &two::Two,
) -> Result<u8, String> {
    remember(saving, kind, choice, two)?;
    let seed = crate::car_load::series_seed(None);
    let run = catalog.custom_run(choice, seed);
    let subroute = match (kind, run.course) {
        (Kind::Touge, _) | (Kind::Custom, Course::Road { both: true }) => choice.direction.resolve(seed),
        _ => 0,
    };
    let mut race = crate::settings::with_driver_aids(&race_profile_of(kind, choice, subroute, &run), &aids);
    if matches!(kind, Kind::Touge | Kind::ProTouge) {
        match touge_opponent(&saving.game_root, choice) {
            Ok(opponent) => {
                race = crate::settings::with_keys(&race, "game", &[
                    ("opponent_cars", Some(opponent.car.to_string())),
                    ("opponent_liveries", opponent.livery_index.map(|index| index.to_string())),
                    ("opponent_drivers", opponent.driver.map(|driver| driver.to_string())),
                ]);
            }
            Err(error) => {
                // Stand-ins and custom routes outside the installed pool
                // still race against the caller's car.
                warn!("Race Day Touge field unavailable: {error}");
            }
        }
    }
    if choice.livery == Livery::Team
        && let Some(design) = &catalog.team_design
    {
        race = crate::settings::with_keys(&race, "game", &[("team_livery", Some(design.write()))]);
    }
    if let Some(go) = &two.go {
        race = crate::settings::with_keys(&race, "game", &[
            (go.side, Some(go.address.to_string())),
            ("online_guest", go.guest.map(|ip| ip.to_string())),
        ]);
        race = two.with_rules(&race);
    }
    if !live_options {
        race.push_str("\n[front_end]\nshow = off\n");
    }
    crate::settings::write_replacing(&saving.profile, race)
        .map_err(|e| format!("{}: {e}", saving.profile.display()))?;
    Ok(subroute)
}

/// Draw the two-car free-race field once. The hosted profile carries the
/// same opponent through setup, both leg runtimes, restart and Results.
fn touge_opponent(root: &Path, choice: &Choice) -> Result<grid_tools::series::Entry, Box<dyn std::error::Error>> {
    let route = route::Route::new(&choice.route)?;
    let car = Car::new(&choice.car)?;
    let seed = crate::car_load::series_seed(None);
    grid_tools::series::Event::prepare(root, &choice.key, &route, Some(&car), Some(1), true, seed)?
        .opponents.into_iter().next().ok_or_else(|| "missing opponent in the Touge field".into())
}

#[allow(clippy::type_complexity)]
fn present(
    mut menu: ResMut<Menu>,
    labels: Res<Labels>,
    actions: Option<Res<crate::input::Actions>>,
    mut painter: crate::menu_panel::Painter,
    mut shown: Local<Option<(View, bool, Option<crate::garage_menu::RaceDayPreview>)>>,
    mut art: Option<ResMut<crate::garage_menu::Menu>>,
    warmup: Option<Res<crate::pipeline_warmup::Warmup>>,
) {
    let device = actions.map(|a| a.menu_device()).unwrap_or_default();
    if let Some(theatre) = &menu.theatre {
        painter.show(crate::menu_panel::Owner::Page, Some(theatre.page(&labels)), device);
        *shown = None;
        return;
    }
    // The page under a question stays and comes back anew.
    if let Some(question) = menu.question(&labels) {
        painter.show(crate::menu_panel::Owner::Page, Some(question), device);
        *shown = None;
        return;
    }
    let mut view = menu.view(&labels);
    // Without the garage's 3D menu (no artwork, Android) the panel is the
    // whole page.
    let authored = art.is_some() && warmup.is_none_or(|warmup| warmup.ready());
    let preview = (authored && menu.page == Page::Selection).then(|| {
        if menu.not_known_yet(Row::Car) {
            return crate::garage_menu::RaceDayPreview {
                // A blank, since the garage keeps its own words for an empty text.
                picture: String::new(), personal_best: " ".into(), world_record: " ".into(), route: None,
            };
        }
        let car = &menu.choice.car;
        let liveried = match menu.choice.livery {
            Livery::Number(index) => format!("{car}_{index:02}"),
            Livery::Hero => format!("{car}_hero"),
            Livery::Team => format!("{car}_user"),
        };
        crate::garage_menu::RaceDayPreview {
            picture: format!("car_free_race_{liveried}"),
            route: menu.layout().minimap.clone(),
            personal_best: labels.get("free_race_text_pbest").replace(
                "[PB]",
                menu.choice.direction.subroute().and_then(|side| menu.lap_bests.get(&menu.choice.route, side, car))
                    .map(crate::race_hud::osd_clock).as_deref()
                    .unwrap_or_else(|| labels.get("test_track_select_no_recorded_time")),
            ),
            world_record: labels.get("free_race_text_wrecord").replace(
                "[WR]",
                menu.catalog.records.get(&menu.choice.route).and_then(|cars| cars.get(car))
                    .map(|&seconds| crate::race_hud::osd_clock(seconds)).as_deref()
                    .unwrap_or_else(|| labels.get("test_track_select_no_recorded_time")),
            ),
        }
    });
    // The garage's page has its own place for the flashback line.
    if let Some(art) = art.as_deref_mut().filter(|_| authored) {
        let line = menu.flashbacks(&labels);
        if art.has_info_line() && let Some([title, number]) = &line {
            let line = format!("{title} {number}");
            view.help = view.help.replacen(&line, "", 1).trim_start_matches(". ").to_owned();
        }
        art.bind_info_line(line);
    }
    let same = shown.as_ref().is_some_and(|(previous, was_authored, previous_preview)| {
        previous == &view && *was_authored == authored && previous_preview == &preview
    });
    if same {
        let page = menu.sheet(&view, &menu.on_panel, authored, &labels);
        painter.show(crate::menu_panel::Owner::Page, Some(page), device);
        return;
    }
    *shown = Some((view.clone(), authored, preview.clone()));
    let mut bound = Vec::new();
    if let Some(art) = art.as_deref_mut().filter(|_| authored) {
        if let Some(preview) = preview {
            art.bind_preview(preview);
        }
        let page = menu.page.garage_screen();
        // Only the difficulty has ends (`wrap=false`), the rest goes round.
        let difficulty = menu.rows().iter().position(|row| *row == Row::Difficulty).filter(|_| menu.page != Page::DriverAids);
        let level = menu.choice.difficulty;
        let items = if menu.page == Page::DriverAids {
            ["traction", "gearbox", "brake", "steering"].into_iter().map(Some).collect()
        } else {
            menu.plates()
        };
        let rows = items.into_iter().zip(&view.rows).enumerate()
            .filter_map(|(index, (item, (header, value, _, selected)))| {
                let item = item.filter(|item| art.has_race_day_row(page, item))?;
                bound.push(index);
                Some(crate::garage_menu::RaceDayRow {
                    item, header: header.clone(), value: value.clone(), selected: *selected, index, fixed: menu.fixed(index),
                    ends: if difficulty == Some(index) { [level == 0, level + 1 >= menu.difficulties] } else { [false; 2] },
                })
            }).collect();
        art.bind_race_day_rows(page, rows);
        let end = menu.top_row + PLATES;
        let long = menu.page == Page::Selection && view.rows.len() > PLATES;
        art.bind_more_rows(long && menu.top_row > 0, long && end < view.rows.len());
        if long {
            // Slid past the plates, not without a place.
            bound.extend((0..menu.top_row).chain(end..view.rows.len()));
        }
    }
    menu.on_panel = (0..view.rows.len()).filter(|i| !bound.contains(i)).collect();
    let page = menu.sheet(&view, &menu.on_panel, authored, &labels);
    painter.show(crate::menu_panel::Owner::Page, Some(page), device);
}

#[cfg(test)]
mod tests {
    fn profile(kind: Kind, choice: &Choice) -> String {
        race_profile(kind, choice, choice.direction.resolve(0))
    }

    #[test]
    fn bench_file_gives_one_argument_per_line() {
        let text = "# bench
--settings
/data/bench.ini

  --drive-ticks 
30000
";
        assert_eq!(
            super::bench_args(text),
            ["--settings", "/data/bench.ini", "--drive-ticks", "30000"]
        );
    }

    #[test]
    fn bench_env_lines_set_only_grid_switches() {
        let (args, env) = super::bench_split(super::bench_args(
            "--settings
/data/bench.ini
env GRID_PERF_TIMING=1
env PATH=/x
--drive-ticks
30000
",
        ));
        assert_eq!(args, ["--settings", "/data/bench.ini", "env PATH=/x", "--drive-ticks", "30000"]);
        assert_eq!(env, [("GRID_PERF_TIMING".to_string(), "1".to_string())]);
    }

    use super::*;

    #[test]
    #[cfg(not(target_os = "android"))]
    fn supervised_races_keep_explicit_aa_without_forwarding_event_or_capture_flags() {
        let args: Vec<String> = [
            "--menu",
            "--data-dir",
            "profile with spaces",
            "--aa",
            "smaa",
            "--render",
            "capture.png",
            "--settings",
            "chosen.ini",
            "--aa",
            "dlaa",
            "--drive-ticks",
            "60",
            "--game-root",
            "purchased game",
        ]
        .into_iter()
        .map(String::from)
        .collect();
        let forwarded = passed_on(&args);
        assert_eq!(
            forwarded,
            [
                "--data-dir",
                "profile with spaces",
                "--aa",
                "smaa",
                "--settings",
                "chosen.ini",
                "--aa",
                "dlaa",
                "--game-root",
                "purchased game",
            ]
        );
        // A menu -> race -> menu cycle retains ordering, including last CLI AA wins.
        assert_eq!(passed_on(&forwarded), forwarded);
        assert_eq!(passed_on(&["--aa".into()]), Vec::<String>::new());
        assert_eq!(
            passed_on(&["--settings".into(), "chosen.ini".into()]),
            ["--settings", "chosen.ini"]
        );
    }

    #[test]
    fn a_newer_bundled_event_ini_sets_the_starting_choice() {
        let dir = std::env::temp_dir().join(format!("grid-menu-start-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let saved = vec![("type".to_string(), "race".to_string())];
        let at = |name: &str, seconds: u64| {
            let file = std::fs::OpenOptions::new()
                .write(true)
                .open(dir.join(name))
                .unwrap();
            file.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(seconds))
                .unwrap();
        };
        // No event.ini: the saved choice.
        assert_eq!(starting_event(&saved, &dir), saved);
        std::fs::write(
            dir.join("event.ini"),
            "[event]\ntype = drift_battle\nroute = tracks/europe/nurburgring/route_1\n",
        )
        .unwrap();
        // event.ini and no menu profile yet: the bundle's choice.
        let start = starting_event(&saved, &dir);
        assert_eq!(saved_choice_key(&start), "drift_battle");
        // A menu profile written after the install: the owner's choice.
        std::fs::write(dir.join(PROFILE), "").unwrap();
        at("event.ini", 1_000);
        at(PROFILE, 2_000);
        assert_eq!(starting_event(&saved, &dir), saved);
        // A newer install (event.ini replaced): the bundle's choice again.
        at("event.ini", 3_000);
        assert_eq!(
            saved_choice_key(&starting_event(&saved, &dir)),
            "drift_battle"
        );
        // An event.ini without [event] (the Donington bundle) keeps the saved one.
        std::fs::write(dir.join("event.ini"), "# Donington\n").unwrap();
        at("event.ini", 4_000);
        assert_eq!(starting_event(&saved, &dir), saved);
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn saved_choice_key(event: &[(String, String)]) -> String {
        saved(event).key
    }

    /// Without the garage's 3D menu the page stands on the shared panel, and
    /// a question takes its place.
    #[test]
    fn the_page_and_its_question_use_the_shared_panel() {
        use crate::menu_panel::{Owner, Panels};
        use crate::text_layers::{TextLayer, tests::one_text_layer};
        let mut app = App::new();
        app.insert_resource(Menu::new(catalog(), &Choice::default()))
            .insert_resource(Labels::default())
            .init_resource::<Assets<Image>>()
            .add_systems(Startup, spawn)
            .add_systems(Update, present);
        crate::menu_panel::install(&mut app, Owner::Page);
        app.world_mut().spawn(crate::ViewerCamera);
        let title = |app: &App| app.world().resource::<Panels>().page(Owner::Page).map(|p| p.title.clone());
        app.update();
        app.update();
        assert_eq!(title(&app).as_deref(), Some("Race Day"));
        assert_eq!(one_text_layer(&mut app), Some(TextLayer::Pages));
        app.world_mut().resource_mut::<Menu>().exit_prompt = Some(1);
        app.update();
        assert_eq!(title(&app).as_deref(), Some("Exit Game"));
        assert_eq!(one_text_layer(&mut app), Some(TextLayer::Pages));
    }

    /// The strip under the 3D menu keeps the rows it has no place for, and
    /// pointing at a line there chooses the page's row.
    #[test]
    fn the_strip_names_the_rows_without_a_place_in_the_garage() {
        let labels = Labels::default();
        let mut m = Menu::new(catalog(), &Choice::default());
        let last = m.rows().len() - 1;
        m.on_panel = vec![last];
        let page = m.sheet(&m.view(&labels), &m.on_panel, true, &labels);
        assert_eq!((page.lines.len(), page.title.as_str(), page.foot), (1, "", true));
        assert!(!page.lines[0].selected);
        assert_eq!(page.prompts.len(), 2, "Continue, Back, as in the original");
        m.point(0);
        assert_eq!(m.cursor, last);
        assert!(m.sheet(&m.view(&labels), &m.on_panel, true, &labels).lines[0].selected);
    }

    /// [M] The original's Race Day card: Okutama Grand Circuit, Toyota Supra.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT purchased source"]
    fn the_card_has_the_world_record_of_the_layout_and_the_car() {
        let root = PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let catalog = Catalog::load(&root, &Labels::default());
        let times: BTreeSet<String> = catalog.records.iter()
            .filter(|(route, _)| route.to_ascii_lowercase().contains("okutama"))
            .flat_map(|(_, cars)| cars.values().map(|&s| crate::race_hud::osd_clock(s)))
            .collect();
        assert!(times.contains("01:53.97"), "{times:?}");
    }

    fn catalog() -> Catalog {
        Catalog::build(None, &Labels::default(), &|_| true, |_, _| 20, circuit)
    }

    /// Every layout a circuit with a full grid.
    fn circuit(_: &str) -> Option<(Course, usize)> {
        Some((Course::Circuit, 20))
    }

    fn press(f: impl Fn(&mut Nav)) -> Nav {
        let mut nav = Nav::default();
        f(&mut nav);
        nav
    }

    /// The widget sounds (AUDIO_RESEARCH.md "Menu sounds"): a move, a value
    /// step, Continue and Back, by keys and by mouse.
    #[test]
    fn steps_queue_the_menu_widget_sounds() {
        use grid_tools::hud_audio::Cue;
        let mut menu = Menu::new(catalog(), &Choice::default());
        menu.step(Nav::default());
        assert!(menu.sounds.is_empty());
        assert_eq!(menu.rows()[menu.cursor], Row::Discipline);
        menu.step(press(|n| n.down = true));
        menu.step(press(|n| n.right = true));
        menu.step(press(|n| n.left = true));
        menu.step(press(|n| n.up = true));
        assert_eq!(menu.step(press(|n| n.select = true)), None);
        assert_eq!(menu.page, Page::Options);
        assert_eq!(menu.step(press(|n| n.back = true)), None);
        assert_eq!(menu.page, Page::Selection);
        assert_eq!(menu.step(press(|n| n.back = true)), None);
        assert_eq!(menu.step(press(|n| n.back = true)), None);
        assert_eq!(
            std::mem::take(&mut menu.sounds),
            [
                Cue::UdlrMove,
                Cue::ItemDiscrete,
                Cue::ItemDiscrete,
                Cue::UdlrMove,
                Cue::Select,
                Cue::Back,
                Cue::Back,
                Cue::OverlayOn,
                Cue::Back,
                Cue::OverlayOff
            ]
        );
        // Mouse: selecting a row moves, a click on the selected row steps it;
        // the hint in the lower strip goes on.
        menu.click(1);
        menu.click(1);
        assert_eq!(menu.sounds, [Cue::UdlrMove, Cue::ItemDiscrete]);
        assert_eq!(menu.input(press(|n| n.select = true), None), None);
        assert_eq!(menu.page, Page::Options);
    }

    #[test]
    fn simultaneous_confirm_and_click_do_not_cross_pages() {
        let mut menu = Menu::new(catalog(), &Choice::default());
        assert_eq!(menu.input(press(|n| n.select = true), Some(0)), None);
        assert_eq!(menu.page, Page::Options);
        assert_eq!(menu.rows()[menu.cursor], Row::GoToRace);
        assert_eq!(menu.input(press(|n| n.back = true), Some(0)), None);
        assert_eq!(menu.page, Page::Selection);
        assert_eq!(menu.rows()[menu.cursor], Row::Discipline);
        assert_eq!(menu.input(Nav::default(), Some(1)), None);
        assert_eq!(menu.rows()[menu.cursor], Row::Car);
    }

    #[test]
    fn routes_merge_the_event_types_of_each_layout() {
        let routes = catalog().routes();
        let donington = routes.iter().find(|(r, ..)| r == route::DONINGTON).unwrap();
        assert!(donington.2.iter().any(|e| e.starts_with("custom_race:")));
        assert!(donington.2.iter().any(|e| e.starts_with("time_trial:")));
        let mut seen: Vec<&String> = routes.iter().map(|(r, ..)| r).collect();
        seen.sort();
        seen.dedup();
        assert_eq!(seen.len(), routes.len());
        // The audit profile of a route is the menu's own for its first type.
        let choices = catalog().route_choices(route::DONINGTON);
        assert_eq!(choices.len(), 1);
        let (kind, choice) = &choices[0];
        assert_eq!((*kind, choice.key.as_str(), choice.route.as_str()), (Kind::Custom, CUSTOM_RACE, route::DONINGTON));
        assert!(profile(*kind, choice).contains("body_contacts = derive"));
        assert!(catalog().route_choices("tracks/nowhere/route_0").is_empty());
    }

    #[test]
    fn without_a_database_custom_race_and_time_trial_remain() {
        let c = catalog();
        let keys: Vec<&str> = c.types.iter().map(|t| t.key.as_str()).collect();
        assert_eq!(keys, [CUSTOM_RACE, "time_trial"]);
        assert_eq!(c.types[0].cars.len(), grid_tools::series::RACEABLE.len() + 1);
        assert_eq!(c.types[0].layouts.len(), route::CIRCUITS.len());
        // The phone's subset: only Donington and the Lacetti.
        let phone = Catalog::build(None, &Labels::default(), &|p| {
            p.starts_with("tracks/europe/donington") || p == "cars/lac"
        }, |_, _| 20, circuit);
        assert_eq!(phone.types[0].layouts.len(), 1);
        assert_eq!(phone.types[0].cars, ["lac"]);
    }

    /// The bundles' subsets with the database (F539): the Donington bundle
    /// has no BMW, so Touring Cars (whose field draws BMWs) is not offered;
    /// the drift bundle has both touring cars and offers it.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT purchased source"]
    fn a_series_with_a_missing_car_is_left_out() {
        let root = PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let db = grid_tools::read_database(&root).unwrap();
        let keys = |cars: &[&str]| -> Vec<String> {
            Catalog::build(Some(&db), &Labels::default(), &|p| {
                p.starts_with("tracks/europe/donington")
                    || p.starts_with("tracks/europe/nurburgring")
                    || cars.iter().any(|c| p == format!("cars/{c}"))
            }, |_, _| 20, circuit)
            .types
            .into_iter()
            .map(|t| t.key)
            .collect()
        };
        let donington = keys(&["lac"]);
        assert!(donington.contains(&CUSTOM_RACE.to_string()), "{donington:?}");
        assert!(!donington.contains(&"touring".to_string()), "{donington:?}");
        assert!(keys(&["lac", "bmw"]).contains(&"touring".to_string()));
        // A touge draws its opponent from the pool: the Lacetti alone cannot start one.
        let roads = |cars: &[&str]| -> Vec<String> {
            let there = |p: &str| p.starts_with("tracks/japan/haruna") || cars.iter().any(|c| p == format!("cars/{c}"));
            Catalog::build(Some(&db), &Labels::default(), &there, |_, _| 20, circuit).types.into_iter().map(|t| t.key).collect()
        };
        assert!(!roads(&["lac"]).contains(&"legal_touge".to_string()));
        let pool = grid_tools::series::Series::from_database(&db, "legal_touge").unwrap().raceable_cars();
        let pool: Vec<&str> = pool.iter().map(Car::stem).chain(["lac"]).collect();
        assert!(roads(&pool).contains(&"legal_touge".to_string()));
    }

    #[test]
    fn the_menu_opens_on_discipline_and_walks_the_original_button_order() {
        let mut m = Menu::new(catalog(), &Choice::default());
        assert_eq!(
            m.rows(),
            [
                Row::Discipline,
                Row::Car,
                Row::Location,
                Row::Route,
                Row::Laps,
                Row::Opponents,
                Row::Rivals
            ]
        );
        let view = m.view(&Labels::default());
        assert_eq!(view.title, "Race Day");
        assert!(view.rows[0].3);
        assert_eq!(m.step(press(|n| n.select = true)), None);
        assert_eq!(m.view(&Labels::default()).title, "Race Options");
        assert_eq!(m.rows()[m.cursor], Row::GoToRace);
        assert_eq!(m.step(press(|n| n.select = true)), Some(Command::Go {
            choice: m.choice.clone(), live_options: false,
        }));
        m.step(press(|n| n.back = true));
        // Right picks Time Trial, which has no opponents row.
        m.step(press(|n| n.right = true));
        assert_eq!(m.choice.key, "time_trial");
        assert!(!m.rows().contains(&Row::Opponents));
        assert!(!m.rows().contains(&Row::Difficulty) && !m.rows().contains(&Row::Grid));
        assert_eq!(m.step(press(|n| n.back = true)), None);
        assert_eq!(m.step(press(|n| n.select = true)), Some(Command::Quit));
    }

    #[test]
    fn a_phone_ends_the_rows_with_more_tracks() {
        let mut m = Menu::new(catalog(), &Choice::default());
        assert!(!m.rows().contains(&Row::MoreTracks));
        m.more_tracks = true;
        assert_eq!(m.rows().last(), Some(&Row::MoreTracks));
        // By keys: Up from the first row wraps to the last, Select leaves for the import's list.
        assert_eq!(m.step(press(|n| n.up = true)), None);
        assert_eq!(m.rows()[m.cursor], Row::MoreTracks);
        m.sounds.clear();
        assert_eq!(m.step(press(|n| n.right = true)), None);
        assert!(m.sounds.is_empty(), "no value to change, no sound");
        assert_eq!(m.step(press(|n| n.select = true)), Some(Command::MoreTracks));
        assert_eq!(m.page, Page::Selection);
        // By touch: the first tap selects the row, the second one takes it.
        let last = m.rows().len() - 1;
        m.cursor = 0;
        assert_eq!(m.click(last), None);
        assert_eq!(m.click(last), Some(Command::MoreTracks));
        // The rows with values still lead to Race Options.
        m.cursor = 0;
        assert_eq!(m.step(press(|n| n.select = true)), None);
        assert_eq!(m.page, Page::Options);
        m.step(press(|n| n.back = true));
        assert_eq!(m.view(&Labels::default()).rows.last().unwrap().0, "More Tracks and Events");
        // The list ends the game's process: the next one finds the choice again, and the player's other settings.
        let dir = std::env::temp_dir().join(format!("grid-menu-more-tracks-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let saving = Saving { game_root: dir.clone(), settings: dir.join("settings.ini"), profile: dir.join(PROFILE) };
        std::fs::write(&saving.settings, "[game]\nplayer_name = Anna\n").unwrap();
        m.choice.laps = 7;
        remember(&saving, m.kind().kind, &m.choice, &m.two).unwrap();
        let mut kept = crate::settings::Settings::new();
        kept.apply(&std::fs::read_to_string(&saving.settings).unwrap(), &dir).unwrap();
        assert_eq!((saved(&kept.event), kept.player_name.as_deref()), (m.choice.clone(), Some("Anna")));
        assert!(!saving.profile.exists(), "no race starts");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Back on the menu (the top screen; Escape, the menu's Back zone or the
    /// phone's Back key) opens Exit Game on Yes: Back or No returns to the
    /// menu as it was, Yes quits; a click on the other answer moves to it, a
    /// click on the selected answer takes it (row 159).
    #[test]
    fn back_asks_before_the_game_closes() {
        use grid_tools::hud_audio::Cue;
        let labels = Labels::default();
        let mut m = Menu::new(catalog(), &Choice::default());
        let (cursor, choice) = (m.cursor, m.choice.clone());
        assert_eq!(m.step(press(|n| n.back = true)), None);
        let page = m.question(&labels).unwrap();
        assert_eq!((page.title.as_str(), page.lines.len()), ("Exit Game", 2));
        assert!(page.lines[1].selected && !page.lines[0].selected, "Yes is selected first");
        // Back closes the prompt; the menu is unchanged.
        assert_eq!(m.step(press(|n| n.back = true)), None);
        assert_eq!((m.cursor, &m.choice, m.exit_prompt), (cursor, &choice, None));
        assert_eq!(m.question(&labels), None);
        // No closes it too; a direction flips the answer without changing the menu.
        m.step(press(|n| n.back = true));
        m.step(press(|n| n.right = true));
        assert_eq!(m.step(press(|n| n.select = true)), None);
        assert_eq!((m.cursor, &m.choice, m.exit_prompt), (cursor, &choice, None));
        // Mouse or touch: pointing chooses an answer, a click takes it.
        m.step(press(|n| n.back = true));
        m.sounds.clear();
        m.point(0);
        assert_eq!(m.exit_prompt, Some(0));
        m.point(1);
        m.point(1);
        assert_eq!(m.step(press(|n| n.select = true)), Some(Command::Quit));
        assert_eq!(m.sounds, [Cue::UdlrMove, Cue::UdlrMove, Cue::Select]);
    }

    /// Under the main menu (front_end_host.rs `run_main_menu`) Race Day is
    /// one of its pages: Back leaves to it at once, without Exit Game, and
    /// the choice is kept for the next visit.
    #[test]
    fn back_under_the_main_menu_returns_to_it() {
        let mut m = Menu::new(catalog(), &Choice::default());
        m.top = false;
        let (cursor, choice) = (m.cursor, m.choice.clone());
        assert_eq!(m.step(press(|n| n.back = true)), Some(Command::Back));
        assert_eq!((m.cursor, &m.choice, m.exit_prompt), (cursor, &choice, None));
        assert_eq!(m.question(&Labels::default()), None);
    }

    /// A car with a mod livery gets a Livery row after Car: Original (00)
    /// first, then the mod's number; it reaches the profile and the saved
    /// keys, and a new car starts on 00 again.
    #[test]
    fn stock_and_special_livery_keys_keep_old_numeric_choices() {
        for (input, expected) in [("07", Livery::Number(7)), ("hero", Livery::Hero), ("user", Livery::Team)] {
            let event = vec![("livery".into(), input.into())];
            let choice = saved(&event);
            assert_eq!(choice.livery, expected);
            let settings = crate::settings::with_keys("", "event", &keys(&choice));
            let mut saved_settings = crate::settings::Settings::new();
            saved_settings.apply(&settings, Path::new("d")).unwrap();
            assert_eq!(saved(&saved_settings.event).livery, expected);
            let race = parsed(&profile(Kind::Custom, &choice));
            assert_eq!(race.livery_hero, expected == Livery::Hero);
            if let Livery::Number(index) = expected {
                assert_eq!(race.livery, Some(index));
            }
        }
    }

    #[test]
    fn mod_liveries_add_a_livery_row_and_keep_the_original() {
        let mut catalog = catalog();
        let car = catalog.types[0].cars[0].clone();
        catalog.extra_liveries.insert(car.clone(), vec![(10, "my-livery".into())]);
        let mut m = Menu::new(catalog, &Choice::default());
        assert_eq!(m.choice.car, car);
        assert_eq!(&m.rows()[..6], [Row::Discipline, Row::Car, Row::Location, Row::Route, Row::Laps, Row::Livery]);
        assert_eq!(m.choice.livery, Livery::Number(0), "the original livery is the default");
        m.change(Row::Livery, true);
        assert_eq!(m.choice.livery, Livery::Number(10));
        let livery_row = m.view(&Labels::default()).rows[5].clone();
        assert_eq!((livery_row.0.as_str(), livery_row.1.as_str()), ("Livery", "my-livery"));
        assert_eq!(parsed(&profile(Kind::Custom, &m.choice)).livery, Some(10));
        let event: Vec<(String, String)> = keys(&m.choice)
            .into_iter()
            .filter_map(|(k, v)| v.map(|v| (k.to_owned(), v)))
            .collect();
        assert_eq!(saved(&event).livery, Livery::Number(10));
        m.change(Row::Livery, true);
        assert_eq!(m.choice.livery, Livery::Number(0), "Right wraps back to the original");
        m.change(Row::Livery, true);
        m.change(Row::Car, true);
        assert_eq!(m.choice.livery, Livery::Number(0), "a new car starts on its original livery");
        assert!(parsed(&profile(Kind::Custom, &m.choice)).livery.is_none());
    }

    #[test]
    fn ninja_is_offered_once_the_career_unlocked_it() {
        let ninja = Choice { difficulty: DIFFICULTIES.len() - 1, ..Choice::default() };
        // Locked: a saved Ninja falls back to Extreme and cannot be raised.
        let mut m = Menu::new(catalog(), &ninja);
        assert_eq!(m.choice.difficulty, OFFERED_DIFFICULTIES - 1);
        m.change(Row::Difficulty, true);
        assert_eq!(m.choice.difficulty, OFFERED_DIFFICULTIES - 1);
        // Unlocked (`Career::unlocked_difficulties` = 6): Ninja stays, runs
        // the AI at ratio 1 and carries over to another type.
        let mut m = Menu::with_difficulties(catalog(), &ninja, DIFFICULTIES.len());
        assert_eq!(m.choice.difficulty, 5);
        assert!(profile(Kind::Custom, &m.choice).contains("difficulty = 1
"));
        m.change(Row::Discipline, true);
        assert_eq!(m.choice.difficulty, 5);
        m.change(Row::Difficulty, true);
        assert_eq!(m.choice.difficulty, 5);
        m.change(Row::Difficulty, false);
        assert_eq!(m.choice.difficulty, 4);
        // No career save: five levels.
        let none = std::env::temp_dir().join(format!("drig-no-career-{}", std::process::id()));
        assert_eq!(unlocked_difficulties(Path::new("."), &none), OFFERED_DIFFICULTIES);
    }

    #[test]
    fn race_options_match_the_live_flashback_allowance_at_every_difficulty() {
        use grid_tools::flashback::{Manager, star_level};
        let mut m = Menu::with_difficulties(catalog(), &Choice::default(), DIFFICULTIES.len());
        let labels = Labels::default();
        assert!(!m.view(&labels).help.contains("Flashbacks"));
        m.step(press(|nav| nav.select = true));
        m.change(Row::Difficulty, false);
        for difficulty in 0..DIFFICULTIES.len() {
            assert_eq!(m.choice.difficulty, difficulty);
            let ini = profile(m.kind().kind, &m.choice);
            let ratio = ini.lines().find_map(|s| s.strip_prefix("difficulty = ")).unwrap();
            let expected = Manager::new(star_level(ratio.parse().unwrap()), 2, false).remaining();
            assert!(m.view(&labels).help.starts_with(&format!("Flashbacks available: {expected}")));
            m.change(Row::Difficulty, true);
        }
        m.step(press(|nav| nav.back = true));
        m.change(Row::Discipline, true);
        assert_eq!(m.kind().kind, Kind::TimeTrial);
        m.step(press(|nav| nav.select = true));
        assert!(!m.view(&labels).help.contains("Flashbacks"));
    }

    #[test]
    fn race_options_default_and_write_the_ai_and_grid() {
        let mut m = Menu::new(catalog(), &Choice::default());
        // Normal and Random [D]; the labels come from the language file.
        assert_eq!((m.choice.difficulty, m.choice.grid), (NORMAL, GridOption::Random));
        let s = parsed(&profile(Kind::Custom, &m.choice));
        assert_eq!(s.grid_option, Some(GridOption::Random));
        m.change(Row::Difficulty, true);
        m.change(Row::Grid, true);
        assert_eq!((m.choice.difficulty, m.choice.grid), (2, GridOption::Front));
        let text = profile(Kind::Custom, &m.choice);
        assert!(text.contains("difficulty = 0.706\n"), "{text}");
        assert!(text.contains("grid_position = front\n"), "{text}");
        // The screen's order wraps: Front, Middle, Back, Random.
        for want in [GridOption::Middle, GridOption::Back, GridOption::Random] {
            m.change(Row::Grid, true);
            assert_eq!(m.choice.grid, want);
            // A Pro Touge offers the same choice; Midnight Touge does not.
            let key = format!("grid_position = {}\n", want.key());
            assert!(has_grid(Kind::ProTouge) && race_profile(Kind::ProTouge, &m.choice, 0).contains(&key));
        }
        assert!(!has_grid(Kind::Touge) && race_profile(Kind::Touge, &m.choice, 0).contains("grid_position = front\n"));
        // Ninja stays locked.
        for _ in 0..OFFERED_DIFFICULTIES {
            m.change(Row::Difficulty, true);
        }
        assert_eq!(m.choice.difficulty, OFFERED_DIFFICULTIES - 1);
        for _ in 0..OFFERED_DIFFICULTIES {
            m.change(Row::Difficulty, false);
        }
        assert_eq!(m.choice.difficulty, 0);
        // Both carry over to another type and through the saved keys.
        m.change(Row::Discipline, true);
        assert_eq!(m.choice.difficulty, 0);
        let saved_text = crate::settings::with_keys("", "event", &keys(&m.choice));
        let mut s = crate::settings::Settings::new();
        s.apply(&saved_text, Path::new("d")).unwrap();
        assert_eq!(saved(&s.event), m.choice);
    }

    #[test]
    fn options_aids_and_back_keep_the_selection_in_the_same_menu() {
        // The page opens on Discipline, and Select goes on from there.
        let mut m = Menu::new(catalog(), &Choice::default());
        assert_eq!(m.rows()[m.cursor], Row::Discipline);
        let choice = m.choice.clone();
        assert_eq!(m.step(press(|n| n.select = true)), None);
        let rows = m.rows();
        assert_eq!(&rows[..3], &[Row::Difficulty, Row::Grid, Row::DriverAids]);
        m.step(press(|n| n.up = true));
        m.step(press(|n| n.up = true));
        assert_eq!(m.rows()[m.cursor], Row::DriverAids);
        assert_eq!(m.step(press(|n| n.select = true)), None);
        assert_eq!(m.page, Page::DriverAids);
        m.step(press(|n| n.right = true));
        let values = m.aids.values;
        assert_eq!(values.traction_control.percent(), 0);
        assert_eq!(m.step(press(|n| n.back = true)), Some(Command::SaveAids(values)));
        assert_eq!(m.rows()[m.cursor], Row::DriverAids);
        assert_eq!(m.step(press(|n| n.back = true)), None);
        assert_eq!(m.rows()[m.cursor], Row::Discipline);
        assert_eq!(m.choice, choice);
    }

    #[test]
    fn location_and_route_cycle_and_match_the_launchers_race_settings() {
        let mut m = Menu::new(catalog(), &Choice::default());
        let start = m.choice.route.clone();
        m.change(Row::Location, true);
        assert_ne!(m.choice.route, start);
        m.change(Row::Location, false);
        assert_eq!(m.choice.route, start);
        // The launchers start from the back.
        m.choice.grid = GridOption::Back;
        let text = profile(Kind::Custom, &m.choice);
        assert!(text.contains(CUSTOM_LINE));
        let mut menu = parsed(&text.replace(CUSTOM_LINE, ""));
        assert!(std::mem::take(&mut menu.race_day_circuit_results));
        assert_eq!(menu, launcher("race").0);
    }

    /// What a Custom Race sets beyond the launchers' race.
    const CUSTOM_LINE: &str = "nearest_class = on\n";

    /// A settings text as the race reads it; the defaults of route, car and
    /// subroute made explicit, comment-only text before the first section
    /// dropped.
    fn parsed(text: &str) -> crate::settings::Settings {
        let mut s = crate::settings::Settings::new();
        s.apply(text, Path::new("d")).unwrap();
        s.route.get_or_insert_with(|| route::DONINGTON.into());
        s.car.get_or_insert_with(|| "lac".into());
        if s.subroute == Some(0) {
            s.subroute = None;
        }
        s.assists = s.assists.trim().into();
        s
    }

    fn launcher(name: &str) -> (crate::settings::Settings, String) {
        let text = grid_formats::game_fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../settings/{name}.ini")),
        )
        .unwrap();
        (parsed(&text), text)
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT purchased source"]
    fn first_visit_and_saved_events_have_distinct_defaults() {
        let root = PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let db = grid_tools::read_database(&root).unwrap();
        let catalog = || Catalog::build(Some(&db), &Labels::default(), &|_| true, |_, _| 20, circuit);
        let mut menu = Menu::new(catalog(), &Choice::default());
        let c = &menu.choice;
        assert_eq!((c.key.as_str(), c.route.as_str(), c.car.as_str()),
            ("pro_tuned", "tracks/japan/okutama/route_0", "sup"));
        menu.change(Row::Discipline, true);
        assert_eq!(menu.choice.key, "pro_muscle");
        let saved = Choice {
            key: CUSTOM_RACE.into(), car: "lac".into(), route: route::DONINGTON.into(),
            laps: 7, opponents: 5, direction: Direction::Downhill, ..Choice::default()
        };
        let menu = Menu::new(catalog(), &saved);
        assert_eq!(menu.choice, saved);
        let pro = menu.catalog.find("legal_touge").unwrap();
        assert_ne!(pro.layouts[0].route, route::HARUNA);
        assert!(pro.layouts.iter().any(|l| l.route == route::HARUNA));
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT purchased source"]
    fn midnight_keeps_the_preference_but_launches_one_concrete_direction() {
        let root = PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let catalog = Catalog::load(&root, &Labels::default());
        let mut menu = Menu::new(catalog, &Choice { key: "illegal_touge".into(), ..Choice::default() });
        assert_eq!(menu.choice.direction, Direction::Random);
        assert!(menu.rows().contains(&Row::Direction));
        let mut sides = BTreeSet::new();
        for seed in 0..32 {
            sides.insert(menu.choice.direction.resolve(seed));
        }
        assert_eq!(sides, BTreeSet::from([0, 1]));
        for direction in [Direction::Downhill, Direction::Uphill, Direction::Random] {
            menu.change(Row::Direction, true);
            assert_eq!(menu.choice.direction, direction);
            let race = parsed(&profile(menu.kind().kind, &menu.choice));
            assert_eq!(race.discipline.as_deref(), Some("midnight_touge"));
            assert_eq!(race.grid_option, Some(GridOption::Front));
            assert_eq!((race.laps, race.opponents), (Some(1), Some(1)));
            if let Some(side) = direction.subroute() {
                assert_eq!(race.subroute.unwrap_or(0), side);
            }
            let mut s = crate::settings::Settings::new();
            s.apply(&crate::settings::with_keys("", "event", &keys(&menu.choice)), Path::new("d")).unwrap();
            assert_eq!(saved(&s.event), menu.choice);
        }
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT purchased source"]
    fn installed_pools_have_grids_and_subsets_do_not_offer_an_undersized_field() {
        let root = PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let db = grid_tools::read_database(&root).unwrap();
        let catalog = Catalog::load(&root, &Labels::default());
        assert_eq!(grid_capacity(&root, route::DONINGTON, true), 0);
        assert!(grid_capacity(&root, route::HARUNA, true) >= 2);
        let menu = Menu::new(catalog.clone(), &Choice::default());
        assert_eq!(&menu.rows()[..4], [Row::Discipline, Row::Car, Row::Location, Row::Route]);
        assert!(menu.rows().contains(&Row::Livery));
        let mut pairs = 0;
        for row in db.table("free_race_discipline").unwrap().rows() {
            let key = row.text("name_string_id").unwrap();
            let offered = catalog.find(key).unwrap();
            let pool = grid_tools::series::Series::from_database(&db, key).unwrap();
            for layout in &pool.layouts {
                assert!(offered.layouts.iter().any(|l| l.route == layout.route), "{key} {}", layout.route);
                pairs += 1;
            }
        }
        assert_eq!(pairs, 754);
        let small = Catalog::build(Some(&db), &Labels::default(), &|_| true,
            |_, paired| if paired { 1 } else { 8 }, circuit);
        assert!(small.find("legal_touge").is_none());
        assert!(small.find("illegal_touge").is_none());
        let tuned = small.find("pro_tuned").unwrap();
        assert!(tuned.layouts.iter().any(|l| l.route == "tracks/japan/okutama/route_0"));
        assert!(!tuned.layouts.iter().any(|l| l.route == route::DONINGTON));
        assert!(small.find("drift_battle").is_some());
    }

    /// The menu offers every launcher's event and writes the same race
    /// settings, plus its own Results presentation context.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT purchased source"]
    fn every_launcher_event_is_offered_with_the_same_race_settings() {
        let root = PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let labels = Labels::load(&root);
        let catalog = Catalog::load(&root, &labels);
        let mut names: Vec<String> =
            std::fs::read_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../settings"))
                .unwrap()
                .filter_map(|e| {
                    e.ok()?
                        .file_name()
                        .into_string()
                        .ok()?
                        .strip_suffix(".ini")
                        .map(String::from)
                })
                .collect();
        names.sort();
        let mut checked = 0;
        for name in names {
            // Practice and the body-contact test drive are not events.
            if name == "practice" || name == "body-contacts" {
                continue;
            }
            let (ini, _) = launcher(&name);
            let key = match (&ini.series, ini.discipline.as_deref(), ini.opponents) {
                (Some(series), _, _) => series.clone(),
                (None, Some("drift_battle"), _) => "drift_battle".into(),
                (None, Some("drift_grand_prix"), _) => "drift_gp".into(),
                (None, Some("drift_freestyle"), _) => "Free_Drift".into(),
                (None, Some("pro_touge"), _) => "legal_touge".into(),
                (None, Some("midnight_touge"), _) => "illegal_touge".into(),
                (None, Some("demolition_derby"), _) => "Demolition_D".into(),
                (None, _, Some(_)) => CUSTOM_RACE.into(),
                (None, _, None) => "time_trial".into(),
            };
            let t = catalog
                .find(&key)
                .unwrap_or_else(|| panic!("{name}: no type {key}"));
            let choice = Choice {
                key: key.clone(),
                route: ini.route.clone().unwrap(),
                car: ini.car.clone().unwrap(),
                laps: ini.laps.unwrap_or(1),
                opponents: ini.opponents.unwrap_or(0),
                minutes: ini.time_limit.map_or(0, |s| (s / 60.).round() as u32),
                direction: if ini.subroute == Some(1) { Direction::Uphill } else { Direction::Downhill },
                // The launchers: Normal, from their own grid choice (the
                // drift battles draw the slot, the original's default).
                difficulty: NORMAL,
                grid: ini.grid_option.unwrap_or(GridOption::Back),
                livery: Livery::Number(ini.livery.unwrap_or(0)),
                rivals: Rivals::Same,
            };
            assert!(
                t.layouts.iter().any(|l| l.route == choice.route),
                "{name}: route"
            );
            assert!(t.cars.contains(&choice.car), "{name}: car");
            let mut menu = parsed(&profile(t.kind, &choice).replace(CUSTOM_LINE, ""));
            assert_eq!(
                std::mem::take(&mut menu.race_day_circuit_results),
                matches!(t.kind, Kind::Custom | Kind::Series),
                "{name}: Results presentation context"
            );
            let mut want = ini.clone();
            if t.kind == Kind::Freestyle {
                // The launcher's 90 s is not one of the original's times
                // (free_race_times: whole minutes) [D].
                assert!(t.times.iter().any(|x| x.0 == 1) && t.times.iter().any(|x| x.0 == 2));
                want.time_limit = None;
                menu.time_limit = None;
            }
            if t.kind == Kind::LeMans {
                // The launcher runs the career's 8-lap cap; the free race
                // has no laps choice and counts laps without a cap.
                assert_eq!(menu.laps, Some(grid_tools::race::UNLIMITED_LAPS), "{name}");
                assert!(t.default_laps.is_none(), "{name}: no Laps row");
                menu.laps = want.laps;
            }
            assert_eq!(menu, want, "{name}");
            checked += 1;
        }
        assert!(checked >= 18, "{checked}");
    }

    /// Row 157 (claim 1): the free race Le Mans runs the chosen
    /// `free_race_times` minutes with unlimited laps, as 0x646B70 sets it up
    /// [V]. With the career's 8-lap cap a car past lap 8 would freeze at
    /// 8 + fraction and fall behind a slower car still on lap 8.
    #[test]
    fn free_race_le_mans_runs_its_minutes_with_unlimited_laps() {
        use grid_tools::race::{Standings, UNLIMITED_LAPS};
        let choice = Choice {
            key: "Le_Mans".into(),
            route: route::LE_MANS.into(),
            car: "dbr".into(),
            minutes: 60,
            ..Choice::default()
        };
        let s = parsed(&profile(Kind::LeMans, &choice));
        assert_eq!(s.laps, Some(UNLIMITED_LAPS));
        assert_eq!(s.time_limit, Some(3600.));
        // 9.2 laps against 8.5 laps, an hour-long race.
        let ahead = |laps| {
            let s = Standings::on_loop(laps, 1000., &[9200., 8500.]).with_time_limit(3600.);
            s.progress(0) > s.progress(1)
        };
        assert!(ahead(UNLIMITED_LAPS));
        assert!(!ahead(8), "the capped count is the defect this avoids");
    }

    /// The two entries the Custom Race replaced open it with their car and
    /// track, and race the same field.
    #[test]
    fn old_race_entries_open_the_custom_race() {
        for (key, route, car) in [("race", route::JARAMA, "bmw"), ("race_viper", "tracks/usa/long_beach/route_0", "vip")] {
            let event: Vec<(String, String)> = [("type", key), ("route", route), ("car", car), ("laps", "4"), ("opponents", "7")]
                .map(|(k, v)| (k.to_owned(), v.to_owned()))
                .into();
            let m = Menu::new(catalog(), &saved(&event));
            let c = &m.choice;
            assert_eq!((c.key.as_str(), c.route.as_str(), c.car.as_str()), (CUSTOM_RACE, route, car));
            assert_eq!((c.laps, c.opponents, c.rivals), (4, 7, Rivals::Same));
            let run = m.catalog.custom_run(c, 5);
            let race = parsed(&race_profile_of(Kind::Custom, c, 0, &run));
            assert_eq!((race.opponents, race.opponent_cars, race.discipline), (Some(7), None, None));
        }
    }

    /// Every row stands on one of the original's plates; a longer list slides
    /// and never leaves the chosen row or its neighbours out.
    #[test]
    fn a_long_list_slides_over_the_plates() {
        let mut catalog = catalog();
        let car = catalog.types[0].cars[0].clone();
        catalog.extra_liveries.insert(car, vec![(10, "my-livery".into())]);
        let mut m = Menu::new(catalog, &Choice::default());
        let n = m.rows().len();
        assert_eq!(n, 8, "{:?}", m.rows());
        let shown = |m: &mut Menu| {
            let plates = m.plates();
            assert_eq!(plates.iter().flatten().copied().collect::<Vec<_>>(), crate::garage_menu::RACE_DAY_PLATES);
            plates.iter().position(Option::is_some).unwrap()
        };
        let down = Nav { down: true, ..Default::default() };
        let up = Nav { up: true, ..Default::default() };
        let mut tops = vec![shown(&mut m)];
        for _ in 1..n {
            m.step(down);
            tops.push(shown(&mut m));
        }
        assert_eq!(tops, [0, 0, 0, 0, 0, 1, 2, 2]);
        for _ in 1..n {
            m.step(up);
            tops.push(shown(&mut m));
        }
        assert_eq!(tops[n..], [2, 2, 2, 2, 1, 0, 0]);
        m.step(up);
        assert_eq!((m.cursor, shown(&mut m)), (n - 1, 2), "Up from the first row goes to the last");
        // As many rows as plates: none moves.
        assert_eq!((slide(0, 5, 6), slide(3, 0, 6), slide(0, 3, 4)), (0, 0, 0));
    }

    /// A phone with a road or a drift area is offered it only with the files of the format it runs as.
    #[test]
    fn a_course_needs_the_files_of_its_format() {
        let road = Course::Road { both: true };
        assert!(Course::Circuit.runs(|_| false));
        assert!(!road.runs(|file| file == "gameconfig/touge.xml"), "no traffic");
        assert!(road.runs(|file| ["gameconfig/touge.xml", "cars/tra"].contains(&file)));
        assert!(!Course::DriftArea.runs(|file| file == "gameconfig/touge.xml"));
        assert!(Course::DriftArea.runs(|file| file == "gameconfig/drift.xml"));
    }

    /// The rows and the race of each course: a lap race, a duel on a road,
    /// a drift run alone.
    #[test]
    fn a_custom_race_follows_the_layouts_course() {
        let of = |path: &str| match path {
            route::DONINGTON => Some((Course::Circuit, 20)),
            route::JARAMA => Some((Course::Road { both: true }, 2)),
            route::SPA => Some((Course::DriftArea, 1)),
            route::MILAN => Some((Course::Circuit, 6)),
            _ => None,
        };
        let catalog = Catalog::build(None, &Labels::default(), &|_| true, |_, _| 20, of);
        assert_eq!(catalog.types[0].layouts.len(), 4);
        // Time Trial needs a lap.
        assert_eq!(catalog.find("time_trial").unwrap().layouts.len(), 2);
        let mut m = Menu::new(catalog, &Choice { key: CUSTOM_RACE.into(), opponents: 15, ..Choice::default() });
        let race = |m: &Menu| {
            let run = m.catalog.custom_run(&m.choice, 3);
            parsed(&race_profile_of(Kind::Custom, &m.choice, 1, &run))
        };
        let tail = |m: &Menu| m.rows().into_iter().skip_while(|r| *r != Row::Route).skip(1).collect::<Vec<_>>();
        m.choice.route = route::DONINGTON.into();
        m.choice.opponents = 15;
        assert_eq!(tail(&m), [Row::Laps, Row::Opponents, Row::Rivals]);
        assert_eq!((race(&m).opponents, race(&m).laps), (Some(15), Some(3)));
        // Six places: five opponents; the wish stays for the next track.
        m.choice.route = route::MILAN.into();
        assert_eq!((race(&m).opponents, m.choice.opponents), (Some(5), 15));
        m.choice.route = route::JARAMA.into();
        assert_eq!(tail(&m), [Row::Opponents, Row::Rivals, Row::Direction]);
        let duel = race(&m);
        assert_eq!((duel.discipline.as_deref(), duel.opponents, duel.subroute), (Some("midnight_touge"), Some(1), Some(1)));
        m.choice.route = route::SPA.into();
        assert_eq!(tail(&m), [Row::Time]);
        m.choice.minutes = 2;
        let drift = race(&m);
        assert_eq!(drift.discipline.as_deref(), Some("drift_freestyle"));
        assert_eq!((drift.time_limit, drift.no_time_limit, drift.reset_to_start), (Some(120.), false, true));
        assert_eq!((drift.opponents, drift.drift_rivals, drift.opponent_cars.is_none()), (None, Some(0), true));
        m.choice.minutes = 0;
        assert_eq!((race(&m).time_limit, race(&m).no_time_limit), (None, true));
        assert_eq!(m.view(&Labels::default()).rows.last().unwrap().1, "No time limit");
        // Options: a grid position only in a lap race.
        m.step(press(|n| n.select = true));
        assert!(!m.rows().contains(&Row::Grid));
    }

    /// Same class, same car and mixed fields, from the installed database.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT purchased source"]
    fn custom_fields_come_from_the_cars_class() {
        let root = PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let db = grid_tools::read_database(&root).unwrap();
        let catalog = Catalog::build(Some(&db), &Labels::default(), &|_| true, |_, _| 20, circuit);
        let choice = |car: &str, rivals| Choice {
            key: CUSTOM_RACE.into(), route: route::DONINGTON.into(), car: car.into(), opponents: 19, rivals, ..Choice::default()
        };
        let class = |car: &str| catalog.classes[car];
        for car in ["911", "vip", "lac", "ccx"] {
            let run = catalog.custom_run(&choice(car, Rivals::Class), 7);
            assert!(!run.cars.is_empty(), "{car}");
            assert!(run.cars.iter().all(|c| class(c) == class(car)), "{car}: {:?}", run.cars);
            assert!(catalog.custom_run(&choice(car, Rivals::Same), 7).cars.is_empty());
        }
        let mixed = catalog.custom_run(&choice("lac", Rivals::Mixed), 7);
        assert_eq!(mixed.cars.len(), 19);
        // Every opponent is a driver of the game: the 16 of its free races
        // first, nobody twice, and each with a name.
        let drivers = &mixed.drivers;
        assert_eq!((drivers.len(), drivers.iter().collect::<BTreeSet<_>>().len()), (19, 19));
        assert_eq!((catalog.drivers[0].len(), drivers[..16].iter().all(|d| catalog.drivers[0].contains(d))), (16, true));
        let race = parsed(&race_profile_of(Kind::Custom, &choice("lac", Rivals::Mixed), 0, &mixed));
        assert_eq!(race.opponent_drivers.as_ref(), Some(drivers));
        let mut labels = Labels::load(&root);
        let names = |labels: &Labels| {
            let opponents: Vec<_> = drivers.iter().map(|&d| Some(d)).collect();
            let roster = crate::post_race::DriverRoster::load(&root, &race, labels, crate::post_race::ResultEntrants {
                drivers: &opponents, liveries: &[], race_day_player_team: false,
            });
            (1..=19).filter_map(|car| roster.name(car).map(str::to_owned)).collect::<BTreeSet<_>>()
        };
        assert_eq!(names(&labels).len(), 19);
        labels.0 = None;
        assert_eq!(names(&labels).len(), 19);
        assert!(mixed.cars.iter().map(|c| class(c)).collect::<BTreeSet<_>>().len() > 4, "{:?}", mixed.cars);
        assert_ne!(mixed.cars, catalog.custom_run(&choice("lac", Rivals::Mixed), 8).cars);
    }

    /// The installed layouts: the rule read from the files finds the
    /// database's own drift areas and roads, and every direction of Haruna.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT purchased source"]
    fn courses_come_from_the_layouts_files() {
        let root = PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let db = grid_tools::read_database(&root).unwrap();
        let started = std::time::Instant::now();
        let mut found = [0; 3];
        for (path, names) in names(Some(&db)).routes {
            if !grid_formats::game_fs::is_dir(root.join(&path)) {
                continue;
            }
            // The database lists the garages as layouts too; nobody races there.
            if path.starts_with("tracks/frontend/") {
                assert_eq!(course(&root, &path), None, "{path}");
                continue;
            }
            let (course, slots) = course(&root, &path).unwrap_or_else(|| panic!("{path}: no course"));
            let (at, kind) = match course {
                Course::Circuit => (0, matches!(names.track_type, Some(1 | 5))),
                Course::Road { both } => (1, both && slots == 2 && names.track_type == Some(2)),
                Course::DriftArea => (2, names.track_type == Some(4)),
            };
            assert!(kind, "{path}: {course:?} {slots} against database type {:?}", names.track_type);
            found[at] += 1;
        }
        println!("circuits, roads, drift areas: {found:?} in {:.2} s", started.elapsed().as_secs_f32());
        assert_eq!(found, [78, 10, 4]);
    }

    #[test]
    fn the_saved_choice_round_trips_through_settings_keys() {
        let c = Choice {
            key: "illegal_touge".into(),
            route: route::HARUNA.into(),
            car: "sup".into(),
            laps: 1,
            opponents: 0,
            minutes: 0,
            direction: Direction::Uphill,
            difficulty: 3,
            grid: GridOption::Middle,
            livery: Livery::Number(12),
            rivals: Rivals::Mixed,
        };
        let text = crate::settings::with_keys("# mine\n[osd]\nfps = on\n", "event", &keys(&c));
        let mut s = crate::settings::Settings::new();
        s.apply(&text, Path::new("d")).unwrap();
        assert_eq!(saved(&s.event), c);
        assert!(text.starts_with("# mine\n[osd]\nfps = on\n"));
    }
}

#[cfg(all(test,not(target_os="android")))]
mod shared_display_forwarding_tests {
    #[test]
    fn shared_menu_career_supervisor_filter_roundtrips_display_order() {
        let input:Vec<String>=["--tone-map","agx","--post-saturation","1","--render","x.png","--tone-map","reinhard","--post-saturation","0.9","--aa","dlaa"].into_iter().map(String::from).collect();
        let forwarded=super::passed_on(&input);
        let expected:Vec<String>=["--tone-map","agx","--post-saturation","1","--tone-map","reinhard","--post-saturation","0.9","--aa","dlaa"].into_iter().map(String::from).collect();
        assert_eq!(forwarded,expected); assert_eq!(super::passed_on(&forwarded),expected);
        assert!(super::passed_on(&["--tone-map".into()]).is_empty());
    }

    #[test]
    fn menu_preserves_explicit_lamp_off_at_each_race_launch() {
        let args = ["--menu", "--route", "ignored", "--lamp-signals", "off"].map(String::from);
        let expected = ["--lamp-signals", "off"].map(String::from);
        assert_eq!(super::passed_on(&args), expected);
        assert_eq!(super::launcher_menu_flags(&args), expected);
    }

    #[test]
    fn menu_forwards_source_grade_on_every_race_launch() {
        let display = ["--graphics", "enhanced", "--grade", "track", "--motion-shutter", "0.25"];
        let args: Vec<_> = ["--menu", "--route", "ignored-route"]
            .into_iter()
            .chain(display)
            .map(String::from)
            .collect();
        let expected = display.map(String::from);
        assert_eq!(super::passed_on(&args), expected);
        assert_eq!(super::launcher_menu_flags(&args), expected);
    }

    #[test]
    fn type2_opt_outs_round_trip_through_menu_and_launchers() {
        let args = ["--no-tint", "--settings", "race.ini", "--no-bloom", "--aa", "off",
                    "--no-vignette", "--no-type2"].map(String::from);
        let menu = ["--no-tint", "--no-bloom", "--aa", "off", "--no-vignette", "--no-type2"]
            .map(String::from);
        assert_eq!(super::passed_on(&args), args);
        assert_eq!(super::launcher_menu_flags(&args), menu);
        assert_eq!(super::passed_on(&menu), menu);
        let player_flags = crate::player::POSTPROCESS_SWITCHES.iter().map(|&s| s.to_owned()).collect::<Vec<_>>();
        assert!(crate::player::refusal(&player_flags, false).is_none());
        assert_eq!(crate::player::start(&player_flags), crate::player::Start::Menu);
        for flag in player_flags {
            assert!(crate::player::help().contains(&flag));
        }
    }
}
