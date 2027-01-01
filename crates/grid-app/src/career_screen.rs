//! Career entry (docs/CAREER_SCREEN.md): one own-team career event at a
//! time, run with the race code and paid with `grid_tools::career` (F416,
//! docs/CAREER_RESEARCH.md).
//!
//! - The screen shows money, the five regional reputations, the licences and
//!   the season, and lists the open events (`Career::event_open`) that the
//!   port can run: circuit races (`competition_format` 1, head-to-heads and
//!   Le Mans selection events too, F478/F507) with a raceable car (`series::RACEABLE`) and
//!   enough surveyed layouts in their `event_track_pool`.
//! - An event's races are the first `num_competitions` pool layouts by
//!   `order_index` (AUTHORED: the original's draw is not traced), each with
//!   the player's slot from `player_grid_position_base/range`
//!   (`race::grid_slot`, docs/RACE_RULES_RESEARCH.md §5) on a 12-car grid of
//!   the event's cars (AUTHORED field; the career grid fill 0x5C7D40 is not
//!   traced).
//! - `grid-app --career` uses the shared one-window host: exit [`CAREER_GO`]
//!   after writing the race profile, then run `--from-menu --career-result PATH`.
//!   The race writes its classification and driver aids when it leaves;
//!   GRID World adds it to the event and shows the payout after the last race.
//!   `GRID_FRONT_END=processes` keeps the standalone screen and race supervisor.
//! - Files in the data dir: the save `career.save` (`career::save`), the
//!   event in progress `career-event.txt`, the race profile
//!   `career-race.ini` and the race's result `career-race.result`.
//! - The `--career` entry is desktop only.
use crate::achievements::{Achievement, career as achievements};
use crate::menu_panel::{Key, Kind, Line, Owner, Page as Sheet, Painter, Pointer, Prompt};
use crate::career_podium::Content;
use crate::pause_menu::{Labels, Nav, Repeat};
use bevy::prelude::*;
use grid_tools::career::data::EventRace;
use grid_tools::career::knockout::{self, Knockout};
use grid_tools::career::podium::box_name;
use grid_tools::career::rules::Standing;
use grid_tools::career::{
    Career, Catalogue, Classified, Entrant, Flashbacks, GarageScene, Payout, Prize, RaceResult, RaceSettings, Region,
    SeasonEntry, SeasonState, SeasonTotals, TeamLivery, apply_driver_offer, apply_event_in_classes, apply_knockout, apply_retired_event,
    save,
};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

mod car_pages;
mod designers;
mod films;
mod look_input;
mod options;
mod panel_sound;
mod status_bar;
mod team_mate;
mod voice;
pub(crate) use options::Rules;
use options::{Choice, Entry};
pub use panel_sound::Reward;

/// Exit code of the career screen: the race profile is written, start it.
pub const CAREER_GO: i32 = 22;
#[cfg(not(target_os = "android"))]
pub(crate) const CAREER_RACE_DAY: i32 = 23;
/// Confirmed Exit on Results: keep the unfinished event without collecting this race.
pub(crate) const CAREER_SAVE_EXIT: i32 = 24;
pub(crate) const CAREER_NEXT_ROUND: i32 = 25;
pub(crate) const CAREER_RETIRE_EVENT: i32 = 26;
pub const SAVE: &str = "career.save";
pub const EVENT: &str = "career-event.txt";
pub const PROFILE: &str = "career-race.ini";
pub const RESULT: &str = "career-race.result";
/// AUTHORED career grid: 12 cars, the size of the free-race pools of the
/// rookie circuit layouts (`free_race_track_pool.max_cars`).
pub const FIELD: usize = 12;
/// The AI difficulty the profile writers start from; `options::with_rules`
/// puts the event's rank and the player's choice in its place.
pub const DIFFICULTY: f32 = 0.606;

/// Normal's star level, for results and events from before the Race Options
/// page (`rep_bonus_factor` −0.1 [D]).
pub fn star_level() -> i32 {
    grid_tools::flashback::star_level(DIFFICULTY) as i32
}

const REGIONS: [(Region, &str); 5] = [
    (Region::Europe, "Europe"),
    (Region::UnitedStates, "United States"),
    (Region::Japan, "Japan"),
    (Region::International, "International"),
    (Region::LeMans, "Le Mans"),
];

// ---- Plans, results and the event in progress ---------------------------

/// One race of the event: route folder, laps and the player's 0-based slot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Planned {
    pub route: String,
    pub laps: i32,
    pub slot: usize,
    /// `track_model.id` (0 unknown): the race count the draw reads.
    pub layout: i32,
    /// The race's opponents in grid order as field indices (car k of the
    /// race is `field[cars[k - 1]]`); empty for a race without a field.
    pub cars: Vec<usize>,
}

/// One car of the career field (`career::field`), as the race needs it.
#[derive(Clone, Debug, PartialEq)]
pub struct FieldEntry {
    pub entrant: Entrant,
    /// Model stem and livery package index (`livery_NN`).
    pub stem: String,
    pub livery: usize,
    pub name: String,
}

impl FieldEntry {
    /// `driver.id`, 0 for the player and for a team mate nobody hired.
    fn driver(&self, mate: Option<i32>) -> i32 {
        match self.entrant {
            Entrant::Ai { driver, .. } => driver,
            Entrant::TeamMate => mate.unwrap_or(0),
            Entrant::Player => 0,
        }
    }

    fn write(&self) -> String {
        let (kind, id, team) = match self.entrant {
            Entrant::Player => ("p", 0, 0),
            Entrant::TeamMate => ("t", 0, 0),
            Entrant::Ai { driver, team } => ("a", driver, team),
        };
        format!("entrant {kind} {id} {team} {} {} {}\n", self.stem, self.livery, self.name)
    }

    fn read<'a>(mut f: impl Iterator<Item = &'a str>) -> Result<Self, String> {
        let mut next = || f.next().ok_or("short entrant line");
        let kind = next()?;
        let id: i32 = next()?.parse().map_err(|_| "bad entrant id")?;
        let team: i32 = next()?.parse().map_err(|_| "bad entrant team")?;
        let stem = next()?.to_owned();
        let livery = next()?.parse().map_err(|_| "bad entrant livery")?;
        let name: Vec<&str> = std::iter::from_fn(|| f.next()).collect();
        Ok(Self {
            entrant: match kind {
                "p" => Entrant::Player,
                "t" => Entrant::TeamMate,
                _ => Entrant::Ai { driver: id, team },
            },
            stem,
            livery,
            name: name.join(" "),
        })
    }
}

/// The livery package index of a `vehicle_livery.file_string` (`bmw_12` →
/// 12; `bmw_hero` and others → 0).
fn livery_index(file: &str) -> usize {
    file.rsplit('_').next().and_then(|n| n.parse().ok()).unwrap_or(0)
}

/// The career field and each race's grid (docs/CAREER_RESEARCH.md §12):
/// `career::field::field` once per event, then `field::grid` per race with
/// the race's pool row; a Le Mans selection event has `field::lemans_field`
/// and `field::lemans_grid`. AUTHORED: an AI car whose model the port cannot
/// race drives the player's model in livery 0; the player wears
/// `player_livery`; the seed is the clock's.
#[allow(clippy::too_many_arguments)]
pub fn career_plan(
    cat: &Catalogue,
    career: &Career,
    entry: grid_tools::career::field::Entry,
    player_stem: &str,
    player_livery: usize,
    races: &[(EventRace, String)],
    exists: impl Fn(&str) -> bool,
    seed: u32,
) -> (Vec<FieldEntry>, Vec<Planned>) {
    use grid_tools::career::field;
    let mut rng = grid_tools::series::Mt::new(seed);
    let event = match entry {
        field::Entry::Event(id) => Some(id),
        field::Entry::Offer(id) => cat.driver_offers.get(&id).map(|o| o.event_id),
    }
    .and_then(|id| cat.event(id));
    let lemans = event.filter(|e| e.use_lemans_selection);
    let cars = match lemans {
        Some(event) => {
            // The owned car of the model: two DBR9 rows share a stem.
            let of_model = |v: &&i32| cat.vehicles.get(v).is_some_and(|v| v.stem == player_stem);
            let owned = event.vehicles.iter().filter(of_model).find(|&&v| career.cars.iter().any(|c| c.vehicle_id == v));
            let vehicle = owned.or(event.vehicles.iter().find(of_model)).copied().unwrap_or(0);
            field::lemans_field(cat, career, entry, field::LeMansCar::own(cat, vehicle))
        }
        None => field::field(cat, career, entry, 0, &mut rng),
    };
    let entries: Vec<FieldEntry> = cars
        .iter()
        .map(|c| {
            let model = cat.liveries.get(&c.livery_id).and_then(|(vehicle, file)| {
                let stem = &cat.vehicles.get(vehicle)?.stem;
                (grid_tools::series::is_raceable(stem) && exists(&format!("cars/{stem}")))
                    .then(|| (stem.clone(), livery_index(file)))
            });
            let (stem, livery) = match c.entrant {
                Entrant::Player => (player_stem.to_owned(), player_livery),
                _ => model.unwrap_or((player_stem.to_owned(), 0)),
            };
            let name = match c.driver_id.and_then(|d| cat.drivers.get(&d)) {
                Some(d) => format!("{} {}", d.first_name, d.surname).trim().to_owned(),
                None => "You".into(),
            };
            FieldEntry {
                entrant: c.entrant,
                stem,
                livery,
                name: name.replace(',', " "),
            }
        })
        .collect();
    let offer = matches!(entry, field::Entry::Offer(_));
    let planned = races
        .iter()
        .map(|(r, route)| {
            let order = if lemans.is_some() {
                field::lemans_grid(&field::lemans_keys(cat, &cars), &mut rng)
            } else {
                field::grid(
                    cat,
                    &cars,
                    (!offer).then_some(r.id),
                    r.player_grid_position_base,
                    r.player_grid_position_range,
                    &mut rng,
                )
            };
            Planned {
                route: route.clone(),
                laps: r.laps,
                slot: order.iter().position(|&i| i == 0).unwrap_or(0),
                layout: r.track_model_id,
                cars: order.into_iter().filter(|&i| i != 0).collect(),
            }
        })
        .collect();
    (entries, planned)
}

/// The race profile of a race with the career field: its cars, liveries
/// and names in grid order (the opponents take the free slots in car
/// order), the player in `slot`. `mate` is the hired team mate's
/// `driver.id`: with it the profile names the opponents' drivers and the
/// team mate's car for the race engineer (docs/SPEECH_AUDIO_RESEARCH.md).
pub fn field_profile(field: &[FieldEntry], race: &Planned, mate: Option<i32>) -> String {
    let player = &field[0];
    let cars: Vec<&FieldEntry> = race.cars.iter().filter_map(|&i| field.get(i)).collect();
    let list = |f: &dyn Fn(&FieldEntry) -> String| cars.iter().map(|c| f(c)).collect::<Vec<_>>().join(",");
    let teammate = cars
        .iter()
        .position(|c| c.entrant == Entrant::TeamMate)
        .filter(|_| mate.is_some())
        .map_or(0, |k| k + 1);
    format!(
        "# Written by the career screen (docs/CAREER_SCREEN.md) for the next career race.\n\
         [game]\nroute = {}\ncar = {}\n{}opponent_cars = {}\nopponent_liveries = {}\nopponent_names = {}\n\
         opponent_drivers = {}\nopponent_teams = {}\nteammate = {teammate}\n\
         [drive]\nenabled = on\nlaps = {}\nopponents = {}\ngrid_position = {}\n\
         ai_characteristics = ai-driver-characteristics.tsv\n\
         [ai]\ndifficulty = {DIFFICULTY}\ncatchup = on\nchoreographer = on\nmistakes = on\n\
         [private]\nbody_contacts = derive\nbody_events = derive\ndeformation = derive\n",
        race.route,
        player.stem,
        // The player's livery: a driver offer's car, or a mod livery the
        // team chose for its car; 0 (the default) leaves the line out.
        if player.livery == 0 { String::new() } else { format!("livery = {}\n", player.livery) },
        list(&|c| c.stem.clone()),
        list(&|c| c.livery.to_string()),
        list(&|c| c.name.clone()),
        list(&|c| c.driver(mate).to_string()),
        list(&|c| match c.entrant {
            Entrant::Ai { team, .. } => team.to_string(),
            _ => "0".into(),
        }),
        race.laps,
        cars.len(),
        race.slot + 1,
    )
}

/// The event's format and the race row of a planned race (its layout).
pub fn career_race<'a>(cat: &'a Catalogue, event_id: i32, next: &Planned) -> Option<(i32, &'a EventRace)> {
    let event = cat.event(event_id)?;
    let race = event.races.iter().find(|r| r.track_model_id == next.layout)?;
    Some((event.competition_format_id, race))
}

/// The format and the race of a driver offer: its own row
/// (`driver_offer_track`: laps, time limit), with the rivals' scores of its
/// event's row on the same layout.
fn offer_race(cat: &Catalogue, offer: &grid_tools::career::data::DriverOffer) -> Option<(i32, EventRace)> {
    let event = cat.event(offer.event_id)?;
    let own = offer.races.first()?;
    let pool = event.races.iter().find(|r| r.track_model_id == own.track_model_id);
    let race = EventRace { base_results: pool.map(|r| r.base_results.clone()).unwrap_or_default(), ..own.clone() };
    Some((event.competition_format_id, race))
}

/// `profile` with `key = value` in `[section]` (the old line dropped;
/// `None` only drops it). A missing section is appended.
fn set_key(profile: &str, section: &str, key: &str, value: Option<&str>) -> String {
    let header = format!("[{section}]");
    let mut out = String::new();
    let mut current = String::new();
    let mut placed = value.is_none();
    for line in profile.lines() {
        if line.starts_with('[') {
            current = line.to_owned();
        } else if current == header && line.split_once('=').is_some_and(|(k, _)| k.trim() == key) {
            continue;
        }
        out.push_str(line);
        out.push('\n');
        if line == header
            && let Some(value) = value.filter(|_| !placed)
        {
            out.push_str(&format!("{key} = {value}\n"));
            placed = true;
        }
    }
    if let Some(value) = value.filter(|_| !placed) {
        out.push_str(&format!("{header}\n{key} = {value}\n"));
    }
    out
}

/// A career race of another `competition_format` than `single_race`: the
/// field profile set up the way the event menu sets up the discipline
/// (`event_menu::profile`, docs/DISCIPLINES.md). `race` is the event's race
/// row (its time limit and `base_result_list`); `seed` draws a Midnight
/// Touge's direction.
pub fn with_competition_format(profile: String, format: i32, race: &EventRace, seed: u32) -> String {
    let set = |p: String, section: &str, key: &str, value: Option<&str>| set_key(&p, section, key, value);
    // [D] the race's base_result_list, summed as 0x680CE0 sums a pool row's.
    let base: i64 = race.base_results.iter().sum();
    let base = (base > 0).then(|| base.to_string());
    // A Drift GP or a freestyle runs the player alone: the field's other
    // cars are virtual rivals named by `opponent_names` (no car models).
    // A Drift GP keeps the last field driver's car and livery: the scenes
    // before and after the race stage that rival beside the player (the
    // last non-human driver record, 0x58B460 / 0x4D9AB0).
    let solo = |p: String, discipline: &str, stage_rival: bool| {
        let line = |key: &str| p.lines().find_map(|l| l.strip_prefix(key)).map(str::to_owned);
        let rivals = line("opponents = ").unwrap_or_else(|| "0".into());
        let last = |key: &str| line(key).and_then(|v| v.rsplit(',').next().map(str::trim).filter(|v| !v.is_empty()).map(str::to_owned));
        let rival_car = last("opponent_cars = ").filter(|_| stage_rival);
        let rival_livery = last("opponent_liveries = ").filter(|_| rival_car.is_some());
        let p = set(p, "drive", "drift_rival_car", rival_car.as_deref());
        let p = set(p, "drive", "drift_rival_livery", rival_livery.as_deref());
        let p = set(p, "drive", "opponents", None);
        let p = set(p, "drive", "grid_position", None);
        let p = set(p, "game", "opponent_cars", None);
        let p = set(p, "game", "opponent_liveries", None);
        let p = set(p, "game", "teammate", None);
        let p = set(p, "drive", "drift_rivals", Some(&rivals));
        let p = set(p, "drive", "drift_base_result", base.as_deref());
        set(p, "drive", "discipline", Some(discipline))
    };
    // A touge pair: the player takes slot 0 of the start grid. The field
    // puts the player first (0x649E90); a career Pro Touge gives car i slot
    // i (0x5B60B0), a Midnight Touge the human slot 0 (0x5B6050) [D].
    let touge = |p: String| {
        // The team mate drives only as that one opponent.
        let mate = p.lines().find_map(|l| l.strip_prefix("teammate = ")).unwrap_or("0") == "1";
        let p = set(p, "game", "teammate", Some(if mate { "1" } else { "0" }));
        let p = set(p, "drive", "laps", Some("1"));
        let p = set(p, "drive", "opponents", Some("1"));
        let p = set(p, "drive", "grid_position", Some("front"));
        set(p, "ai", "catchup", Some("touge"))
    };
    match format {
        2 => set(profile, "drive", "discipline", Some("demolition_derby")),
        3 => set(profile, "drive", "discipline", Some("drift_battle")),
        4 => solo(profile, "drift_grand_prix", true),
        5 => {
            let p = set(profile, "drive", "laps", None);
            let p = set(p, "drive", "time_limit", Some(&race.time_limit_seconds.to_string()));
            solo(p, "drift_freestyle", false)
        }
        6 => set(touge(profile), "drive", "discipline", Some("pro_touge")),
        // [I] the original draws the direction (StateMidnightTouge: 2 →
        // reverse, 3 → forwards; docs/TOUGE.md); AUTHORED seeded draw.
        7 => {
            let p = set(touge(profile), "game", "subroute", Some(if seed & 1 == 1 { "1" } else { "0" }));
            set(p, "drive", "discipline", Some("midnight_touge"))
        }
        _ => profile,
    }
}

/// The liveries mods add to the catalogue's car models
/// ([`grid_formats::game_fs::extra_liveries`] whose package resolves, as the
/// event menu lists them).
fn mod_liveries(cat: &Catalogue, root: &Path) -> BTreeMap<String, Vec<(usize, String)>> {
    let mut out = BTreeMap::new();
    for v in cat.vehicles.values() {
        let Ok(model) = grid_tools::car::Car::new(&v.stem) else { continue };
        let extras: Vec<(usize, String)> = grid_tools::extra_content::mod_liveries(&v.stem)
            .into_iter()
            .filter(|(n, _)| grid_formats::game_fs::is_file(root.join(model.livery(*n))))
            .map(|(n, m)| (n, m.to_owned()))
            .collect();
        if !extras.is_empty() {
            out.insert(v.stem.clone(), extras);
        }
    }
    out
}

/// The race's result in field entrants: car k of the race is
/// `field[race.cars[k - 1]]`.
pub fn to_field(result: &mut RaceResult, field: &[FieldEntry], race: &Planned) {
    for c in &mut result.order {
        if let Entrant::Ai { driver, .. } = c.entrant
            && let Some(e) = race.cars.get((driver - 1).max(0) as usize).and_then(|&i| field.get(i))
            && driver >= 1
        {
            c.entrant = e.entrant;
        }
    }
}

/// An event the port can run, with its drawn layouts (not yet the slots).
#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    pub event_id: i32,
    pub label: String,
    /// The player's car stem and the field's stems (the event's raceable
    /// `event_vehicle` models, each once).
    pub car: String,
    pub field_cars: Vec<String>,
    pub races: Vec<(EventRace, String)>,
}

/// `track_model.id` → route folder (`tracks/<folder>/<file>/<route>`).
pub fn track_routes(db: &grid_formats::database::Database) -> BTreeMap<i32, String> {
    let mut out = BTreeMap::new();
    if let Some(models) = db.table("track_model") {
        for m in models.rows() {
            if let (Some(id), Some(folder), Some(file), Some(route)) = (
                m.int("id"),
                m.text("folder_string"),
                m.text("file_string"),
                m.text("route_string"),
            ) {
                out.insert(id, format!("tracks/{folder}/{file}/{}", route.to_ascii_lowercase()));
            }
        }
    }
    out
}

/// A layout the port has raced (the rule of `Series::supported_layouts`).
pub fn surveyed(route: &str) -> bool {
    grid_tools::series::route_supported(route)
}

/// An event's name in the player's language. The game has no text for its ten
/// head-to-heads, only for their kind, which extra content shows instead of the
/// internal name.
fn event_name(cat: &Catalogue, labels: &Labels, event: &grid_tools::career::Event) -> String {
    let named = |key: &str, other: &str| Some(labels.get(key)).filter(|t| *t != key).unwrap_or(other).to_owned();
    if cat.extras && event.head_to_head {
        named("cpodium_h2h_title", "Head-to-head")
    } else {
        named(&format!("db_{}", event.name), &event.name)
    }
}

/// The open events this port can run, in tier then event order.
pub fn offers(
    cat: &Catalogue,
    career: &Career,
    routes: &BTreeMap<i32, String>,
    labels: &Labels,
    exists: impl Fn(&str) -> bool,
) -> Vec<Offer> {
    let mut out = Vec::new();
    for event in cat.events.values() {
        if !career.event_open(cat, event.id)
            || event.use_lemans_selection && event.head_to_head
            || event.num_competitions < 1
        {
            continue;
        }
        // Every format the port runs (row 182): the event menu's rule of
        // routes per discipline decides the layouts.
        let Some(kind) = crate::event_menu::Kind::from_competition_format(event.competition_format_id) else {
            continue;
        };
        let mut field_cars: Vec<String> = Vec::new();
        for v in &event.vehicles {
            if let Some(vehicle) = cat.vehicles.get(v)
                && crate::event_menu::runs_car(kind, &vehicle.stem)
                && exists(&format!("cars/{}", vehicle.stem))
                && !field_cars.contains(&vehicle.stem)
            {
                field_cars.push(vehicle.stem.clone());
            }
        }
        // A model the team owns comes first (the garage's car), else the
        // first raceable one (AUTHORED: the port does not require owning it).
        let owned = |stem: &String| {
            career
                .cars
                .iter()
                .any(|c| cat.vehicles.get(&c.vehicle_id).is_some_and(|v| &v.stem == stem))
        };
        let Some(car) = field_cars.iter().find(|s| owned(s)).or(field_cars.first()).cloned() else {
            continue;
        };
        // AUTHORED: the pool is cut to the layouts the port runs before the
        // draw, so an event whose pool holds enough of them is offered on
        // those (the original draws from the whole pool). An event with too
        // few runnable layouts is not offered (no substitute layout).
        let runnable: Vec<EventRace> = event
            .races
            .iter()
            .filter(|r| match kind {
                // A freestyle is one timed run.
                crate::event_menu::Kind::Freestyle => r.time_limit_seconds > 0,
                _ => r.laps > 0 && (r.time_limit_seconds == 0 || lemans_series(cat, event) == Some(LE_MANS_24)),
            })
            .filter(|r| {
                routes
                    .get(&r.track_model_id)
                    .is_some_and(|route| crate::event_menu::supported(kind, route) && exists(route))
            })
            .cloned()
            .collect();
        // The original's draw [V 0x67BC80]: by order_index on a first entry,
        // by the races driven per layout afterwards; venues first. [I] An
        // event counts as completed once it has been paid.
        let drawn = grid_tools::career::field::draw_races(
            cat,
            &runnable,
            event.num_competitions as usize,
            !career.event_results.contains_key(&event.id),
            &career.layout_races,
        );
        let races: Vec<(EventRace, String)> = drawn
            .into_iter()
            .filter_map(|r| {
                let route = routes.get(&r.track_model_id)?.clone();
                Some((r, route))
            })
            .collect();
        if races.len() < event.num_competitions as usize {
            continue;
        }
        let mut label = event_name(cat, labels, event);
        if event.head_to_head && !cat.extras {
            label = format!("Head-to-head: {label}");
        }
        out.push(Offer {
            event_id: event.id,
            label,
            car,
            field_cars,
            races,
        });
    }
    out
}

/// A driver offer on show (`Career::driver_offers_shown`) that the port can
/// run: its car is raceable and its one race (`driver_offer_track`) a lap
/// race on a surveyed layout.
#[derive(Clone, Debug, PartialEq)]
pub struct OfferRun {
    pub offer_id: i32,
    pub label: String,
    pub car: String,
    /// The field's stems: the offer event's raceable cars (race offers), the
    /// car alone (test offers run solo).
    pub field_cars: Vec<String>,
    pub race: (EventRace, String),
}

/// The place an objective asks for, `3rd`.
fn objective_place(place: i32, labels: &Labels) -> String {
    crate::post_race::ordinal(usize::try_from(place).unwrap_or(0), &|key| {
        let suffix = labels.get(key);
        match key {
            _ if suffix != key => suffix.to_owned(),
            "ordinalsuffix_1l" => "st".to_owned(),
            "ordinalsuffix_2l" => "nd".to_owned(),
            "ordinalsuffix_3l" => "rd".to_owned(),
            _ => "th".to_owned(),
        }
    })
}

/// A driver offer's objective in words (`db_race_offer_*`,
/// `driver_offer_desc_*` [D], English).
pub fn objective_text(
    cat: &Catalogue,
    offer: &grid_tools::career::data::DriverOffer,
    labels: &Labels,
    star: usize,
) -> String {
    use grid_tools::career::data::OfferObjective as O;
    let text = |key: &str, fallback: &str| {
        let text = labels.get(key);
        if text == key { fallback.to_owned() } else { text.to_owned() }
    };
    let place = || objective_place(offer.objective_finishing_place, labels);
    match offer.objective {
        O::FinishingPlace => {
            text("db_race_offer_finishing_place", "Finish no lower than [POSITION]").replace("[POSITION]", &place())
        }
        O::FinishingPlaceLeMans => {
            text("db_race_offer_finishing_place_le_mans", "Finish no lower than [POSITION] in your class")
                .replace("[POSITION]", &place())
        }
        O::BeatRival => text("db_race_offer_beat_rival", "Finish ahead of [RIVAL]")
            .replace("[RIVAL]", &team_name(cat, offer.objective_team_id, labels)),
        O::NoDamage => text("db_race_offer_no_damage", "Finish without damage"),
        O::TimeTrial => text("db_test_offer_time_trial", "Lap faster than [TIME]").replace(
            "[TIME]",
            &offer.target_times.get(star).map_or("?".into(), |t| lap_text(f64::from(*t))),
        ),
        O::SpeedTest => text("db_test_offer_speed_test", "Exceed [SPEED]").replace(
            "[SPEED]",
            &offer.target_speeds_mph.get(star).map_or("?".into(), |v| format!("{v:.0} mph")),
        ),
    }
}

/// A sponsor's name: `db_<sponsor.name_string_id>` when the language has it.
fn sponsor_name(cat: &Catalogue, labels: &Labels, sponsor_id: i32) -> String {
    let Some(s) = cat.sponsors.get(&sponsor_id) else {
        return format!("sponsor {sponsor_id}");
    };
    let key = format!("db_{}", s.name);
    let text = labels.get(&key);
    if text == key { s.name.clone() } else { text.to_owned() }
}

/// A sponsor's objective in the language's words (0x4D2B70):
/// `db_<sponsor_objective_type.type_string_id>`, `[POSITION]` the place [D].
fn sponsor_objective(labels: &Labels, offer: &grid_tools::career::data::SponsorOffer) -> String {
    use grid_tools::career::data::SponsorObjective as O;
    labels
        .get(match offer.objective {
            O::FinishingPlace => "db_sponsor_offer_finishing_place",
            O::FinishingPlaceNoDamage => "db_sponsor_offer_finishing_place_no_damage",
            O::Finish => "db_sponsor_offer_finish",
            O::FinishNoDamage => "db_sponsor_offer_finish_no_damage",
        })
        .replace("[POSITION]", &objective_place(offer.objective_details, labels))
}

/// The pause menu's Sponsor Objectives rows (0x54CFA0, slot order 0x4CB690)
/// [D] for the career race that runs from `dir`; `None` for a driver offer,
/// whose pause menu has no such button.
pub(crate) fn pause_sponsors(dir: &Path, root: &Path) -> Option<Vec<crate::pause_menu::SponsorRow>> {
    let event = InProgress::read(&grid_formats::game_fs::read_to_string(dir.join(EVENT)).ok()?).ok()?;
    if event.offer.is_some() {
        return None;
    }
    let career = save::load(&dir.join(SAVE)).ok()?;
    let labels = Labels::load(root);
    let cat = catalogue(root, &labels, crate::nationality::chosen()).inspect_err(|e| eprintln!("pause menu: no sponsor objectives ({e})")).ok()?;
    Some(sponsor_rows(&cat, &career, &labels))
}

fn sponsor_rows(cat: &Catalogue, career: &Career, labels: &Labels) -> Vec<crate::pause_menu::SponsorRow> {
    (0..grid_tools::career::state::SPONSOR_SLOTS)
        .filter_map(|slot| {
            let offer = cat.sponsor_offer(career.slot_sponsor(slot)?)?;
            Some(crate::pause_menu::SponsorRow {
                name: sponsor_name(cat, labels, offer.sponsor_id),
                major: slot == 0,
                objective: format!("{}: {}", sponsor_objective(labels, offer), cat.money(offer.money_reward)),
            })
        })
        .collect()
}

/// The vehicles' full names (maker and model) by file stem.
pub(crate) type CarNames = BTreeMap<String, String>;

pub(crate) fn car_names(root: &Path, labels: &Labels) -> CarNames {
    let Ok(db) = grid_tools::read_database(root) else { return CarNames::new() };
    let Some(vehicles) = db.table("vehicle") else { return CarNames::new() };
    vehicles
        .rows()
        .filter_map(|row| Some((row.text("file_string")?.to_owned(), crate::event_menu::vehicle_name(&db, &row, labels)?)))
        .collect()
}

/// The flag of each driver's nationality, for the loading screen's tables.
pub(crate) fn flags(root: &Path) -> BTreeMap<i32, String> {
    grid_tools::read_database(root).map_or_else(|_| BTreeMap::new(), |db| driver_flags(&db))
}

/// The cars' and layouts' names on the career pages, in the player's language.
#[derive(Default)]
struct Names {
    cars: CarNames,
    /// Venue and layout by route folder.
    routes: BTreeMap<String, String>,
    /// The flag of each driver's nationality.
    flags: BTreeMap<i32, String>,
    tracks: BTreeMap<i32, TrackCard>,
    /// By the car's file name.
    ratings: BTreeMap<String, CarCard>,
    disciplines: BTreeMap<i32, String>,
    /// The drivers a team can hire.
    mates: BTreeMap<i32, team_mate::MateCard>,
}

/// What an offer's Event pane shows of a layout (`track_model` [D]).
#[derive(Clone, Debug, Default, PartialEq)]
struct TrackCard {
    title: String,
    flag: String,
    kilometres: f32,
    /// `minimap_file_string`: the outline's name in the front end.
    route: String,
}

/// What its Car pane shows of a car (`vehicle` [D]).
#[derive(Clone, Debug, Default, PartialEq)]
struct CarCard {
    /// Top speed, acceleration, grip, brakes, cornering: 1 to 10.
    ratings: [i32; 5],
    grade: String,
    /// `GT2`, `Touring`: what it races in.
    class: String,
    /// The file name of the maker's logo.
    maker: String,
    /// The maker's and the model's name in the player's language.
    names: Option<(String, String)>,
}

/// The tracks, cars and disciplines of the offers' panes.
fn offer_cards(
    db: &grid_formats::database::Database,
    layouts: &BTreeMap<i32, (String, String)>,
    labels: &Labels,
) -> (BTreeMap<i32, TrackCard>, BTreeMap<String, CarCard>, BTreeMap<i32, String>) {
    let column = |table: &str, name: &str| -> BTreeMap<i32, String> {
        db.table(table).into_iter().flat_map(|t| t.rows())
            .filter_map(|r| Some((r.int("id")?, r.text(name)?.to_owned())))
            .collect()
    };
    let link = |table: &str, name: &str| -> BTreeMap<i32, i32> {
        db.table(table).into_iter().flat_map(|t| t.rows()).filter_map(|r| Some((r.int("id")?, r.int(name)?))).collect()
    };
    let nations = column("nationality", "file_string");
    let homes = link("track", "nationality_id");
    let tracks = db.table("track_model").into_iter().flat_map(|t| t.rows())
        .filter_map(|r| {
            let id = r.int("id")?;
            let (venue, layout) = layouts.get(&id)?;
            Some((id, TrackCard {
                title: format!("{venue} - {layout}"),
                flag: r.int("track_id").and_then(|t| nations.get(homes.get(&t)?)).cloned().unwrap_or_default(),
                kilometres: r.float("length")?,
                route: r.text("minimap_file_string")?.to_owned(),
            }))
        })
        .collect();
    let makers = column("manufacturer", "file_string");
    let models = link("vehicle_model", "manufacturer_id");
    let grades = column("vehicle_grade", "name_string_id");
    let classes = column("vehicle_class", "type_string_id");
    let cars = db.table("vehicle").into_iter().flat_map(|t| t.rows())
        .filter_map(|r| Some((r.text("file_string")?.to_owned(), CarCard {
            ratings: ["top_speed", "acceleration", "grip", "brakes", "cornering"].map(|name| r.int(name).unwrap_or(0)),
            grade: r.int("vehicle_grade_id").and_then(|g| grades.get(&g))
                .map(|g| labels.get(&format!("db_{g}")).to_owned()).unwrap_or_default(),
            class: r.int("vehicle_class_id").and_then(|c| classes.get(&c))
                .map(|c| labels.get(&format!("db_{c}")).to_owned()).unwrap_or_default(),
            maker: r.int("vehicle_model_id").and_then(|m| makers.get(models.get(&m)?)).cloned().unwrap_or_default(),
            names: crate::event_menu::make_and_model(db, &r, labels).and_then(|(make, model)| Some((make?, model))),
        })))
        .collect();
    let disciplines = column("discipline", "name_string_id").into_iter()
        .map(|(id, name)| (id, labels.get(&format!("db_{name}")).to_owned()))
        .collect();
    (tracks, cars, disciplines)
}

impl Names {
    fn load(root: &Path, db: &grid_formats::database::Database, routes: &BTreeMap<i32, String>, labels: &Labels) -> Self {
        let layouts = options::layout_names(db, labels);
        let (tracks, ratings, disciplines) = offer_cards(db, &layouts, labels);
        Self {
            tracks,
            ratings,
            disciplines,
            mates: team_mate::cards(db),
            cars: car_names(root, labels),
            flags: driver_flags(db),
            routes: layouts
                .into_iter()
                .filter_map(|(id, (venue, layout))| Some((routes.get(&id)?.clone(), format!("{venue}, {layout}"))))
                .collect(),
        }
    }

    /// The car's maker and model; without a language file its file name.
    fn car(&self, stem: &str) -> String {
        self.cars.get(stem).map_or_else(|| stem.to_owned(), String::clone)
    }

    fn list(&self, stems: &[String]) -> String {
        stems.iter().map(|s| self.car(s)).collect::<Vec<_>>().join(", ")
    }

    fn route(&self, route: &str) -> String {
        self.routes.get(route).map_or_else(|| route_name(route), String::clone)
    }
}

/// `nationality.file_string` by driver.
fn driver_flags(db: &grid_formats::database::Database) -> BTreeMap<i32, String> {
    let (Some(drivers), Some(nations)) = (db.table("driver"), db.table("nationality")) else { return BTreeMap::new() };
    let nations: BTreeMap<i32, String> =
        nations.rows().filter_map(|n| Some((n.int("id")?, n.text("file_string")?.to_owned()))).collect();
    drivers.rows().filter_map(|d| Some((d.int("id")?, nations.get(&d.int("nationality_id")?)?.clone()))).collect()
}

/// The catalogue with the drivers' names in the player's language and the
/// money of the player's `nationality` (`[game] nationality`).
pub(crate) fn catalogue(root: &Path, labels: &Labels, nationality: Option<&str>) -> Result<Catalogue, Box<dyn std::error::Error>> {
    let mut cat = Catalogue::load(root)?;
    if let Some(name) = nationality
        && !cat.set_nationality(name)
    {
        eprintln!("settings: [game] nationality: the game knows no `{name}`");
    }
    cat.localize_names(|key| labels.0.as_ref().and_then(|l| l.get(key)).map(str::to_owned));
    Ok(cat)
}

/// A team's name: `db_<team.name_string_id>` when the language has it.
fn team_name(cat: &Catalogue, team_id: i32, labels: &Labels) -> String {
    let Some(name) = cat.teams.get(&team_id) else {
        return format!("team {team_id}");
    };
    let key = format!("db_{name}");
    let text = labels.get(&key);
    if text == key { name.clone() } else { text.to_owned() }
}

fn lap_text(seconds: f64) -> String {
    let m = (seconds / 60.).floor();
    format!("{}:{:06.3}", m as i64, seconds - m * 60.)
}

/// The driver offers on show that the port can run.
pub fn offer_runs(
    cat: &Catalogue,
    ids: &[i32],
    routes: &BTreeMap<i32, String>,
    labels: &Labels,
    star: usize,
    exists: impl Fn(&str) -> bool,
) -> Vec<OfferRun> {
    let raceable = |id: &i32| {
        cat.vehicles
            .get(id)
            .map(|v| v.stem.clone())
            .filter(|stem| grid_tools::series::is_raceable(stem) && exists(&format!("cars/{stem}")))
    };
    let mut out = Vec::new();
    for &id in ids {
        let Some(offer) = cat.driver_offers.get(&id) else {
            continue;
        };
        // A time trial or speed test runs on its own, whatever the event is.
        let format = cat.event(offer.event_id).map_or(1, |e| e.competition_format_id);
        let format = if grid_tools::career::rules::is_test_offer(offer) { 1 } else { format };
        let Some(kind) = crate::event_menu::Kind::from_competition_format(format) else {
            continue;
        };
        let Some(car) = offer.vehicle_id.as_ref().and_then(raceable) else {
            continue;
        };
        let Some(race) = offer.races.first() else {
            continue;
        };
        let Some(route) = routes.get(&race.track_model_id) else {
            continue;
        };
        // The time limit counts for a freestyle; offer 5 has one of 4 s in a
        // race of two laps, which the original drives by its laps [V recorded].
        let runs = match kind {
            crate::event_menu::Kind::Freestyle => race.time_limit_seconds > 0 && crate::event_menu::supported(kind, route),
            _ => race.laps > 0 && surveyed(route),
        };
        if !runs || !exists(route) {
            continue;
        }
        let mut field_cars = vec![car.clone()];
        if !grid_tools::career::rules::is_test_offer(offer) {
            for stem in cat
                .event(offer.event_id)
                .map(|e| e.vehicles.as_slice())
                .unwrap_or_default()
                .iter()
                .filter_map(raceable)
            {
                if !field_cars.contains(&stem) {
                    field_cars.push(stem);
                }
            }
        }
        let event = cat.event(offer.event_id).map_or("", |e| e.name.as_str());
        let key = format!("db_{event}");
        let text = labels.get(&key);
        let event = if text == key { event.to_owned() } else { text.to_owned() };
        let kind = if grid_tools::career::rules::is_test_offer(offer) { "Test" } else { "Race" };
        out.push(OfferRun {
            offer_id: id,
            label: format!(
                "{kind} for {}: {event} - {} (fee {}, bonus {})",
                team_name(cat, offer.team_id, labels),
                objective_text(cat, offer, labels, star),
                cat.money(grid_tools::career::rules::appearance_fee(offer)),
                cat.money(offer.objective_money_bonus),
            ),
            car,
            field_cars,
            race: (race.clone(), route.clone()),
        });
    }
    out
}

/// AUTHORED: in an own-team event, the hired team mate drives AI car 1 (the
/// career field, where he takes a team's second car, is item 3 of
/// docs/CAREER_SCREEN.md).
pub const TEAMMATE_CAR: i32 = 1;

/// Marks [`TEAMMATE_CAR`] as the team mate in a race result.
pub fn teammate_car(result: &mut RaceResult) {
    for c in &mut result.order {
        if matches!(c.entrant, Entrant::Ai { driver, .. } if driver == TEAMMATE_CAR) {
            c.entrant = Entrant::TeamMate;
        }
    }
}

/// AUTHORED: in a driver offer race, AI cars 1 and 2 drive for the rival
/// team of a beat-rival objective (the career field's teams are not traced).
pub const RIVAL_CARS: [i32; 2] = [1, 2];

/// Whether the offer's objective was met by the race (`rules::
/// offer_objective_met`, [V] objective classes), with the rival team given to
/// [`RIVAL_CARS`].
pub fn offer_met(cat: &Catalogue, offer_id: i32, out: &RaceOut, rival_cars: bool) -> bool {
    let Some(offer) = cat.driver_offers.get(&offer_id) else {
        return false;
    };
    let mut result = out.result.clone();
    for c in result.order.iter_mut().filter(|_| rival_cars) {
        if let Entrant::Ai { driver, team } = &mut c.entrant
            && RIVAL_CARS.contains(driver)
        {
            *team = offer.objective_team_id;
        }
    }
    grid_tools::career::rules::offer_objective_met(
        offer,
        &result,
        out.settings.star_level,
        out.best_lap.map(|v| v as f32),
        out.top_mph,
    )
}

/// The race profile of one planned race: the event menu's keys for a race.
pub fn race_profile(car: &str, field_cars: &[String], race: &Planned, solo: bool) -> String {
    let head = "# Written by the career screen (docs/CAREER_SCREEN.md) for the next career race.\n";
    let tail = "[private]\nbody_contacts = derive\nbody_events = derive\ndeformation = derive\n";
    if solo {
        // A test offer: the port's Time Trial (no opponents) on the layout.
        return format!(
            "{head}[game]\nroute = {}\ncar = {car}\n[drive]\nenabled = on\nlaps = {}\n{tail}",
            race.route, race.laps
        );
    }
    format!(
        "{head}[game]\nroute = {}\ncar = {car}\nopponent_cars = {}\n\
         [drive]\nenabled = on\nlaps = {}\nopponents = {}\ngrid_position = {}\n\
         ai_characteristics = ai-driver-characteristics.tsv\n\
         [ai]\ndifficulty = {DIFFICULTY}\ncatchup = on\nchoreographer = on\nmistakes = on\n{tail}",
        race.route,
        field_cars.join(","),
        race.laps,
        FIELD - 1,
        race.slot + 1,
    )
}

/// The series of a Le Mans selection event (`use_lemans_selection`): the
/// 24 Hours (`lemans_24` rows) in the `le_mans`-region tiers, else the Le
/// Mans Series.
pub fn lemans_series(cat: &Catalogue, event: &grid_tools::career::data::Event) -> Option<&'static str> {
    if !event.use_lemans_selection {
        return None;
    }
    cat.tier(event.tier_id)?;
    Some(if grid_tools::career::field::is_lemans_24(cat, event) { LE_MANS_24 } else { "le_mans_series" })
}

pub const LE_MANS_24: &str = "le_mans";

/// A classification token: car index (0 the player), `d` when damaged, `x`
/// when out.
fn token(c: &Classified) -> String {
    let out = match (c.undamaged, c.finished) {
        (true, true) => "",
        (true, false) => "x",
        (false, true) => "d",
        (false, false) => "dx",
    };
    match c.entrant {
        Entrant::Player => format!("0{out}"),
        Entrant::TeamMate => format!("t{out}"),
        Entrant::Ai { driver, .. } => format!("{driver}{out}"),
    }
}

/// AUTHORED: each AI car is its own driver and team (car index); the
/// career field's drivers and teams are not traced.
fn classified(token: &str) -> Result<Classified, String> {
    let (num, finished) = match token.strip_suffix('x') {
        Some(n) => (n, false),
        None => (token, true),
    };
    let (num, undamaged) = match num.strip_suffix('d') {
        Some(n) => (n, false),
        None => (num, true),
    };
    if num == "t" {
        return Ok(Classified {
            entrant: Entrant::TeamMate,
            finished,
            undamaged,
        });
    }
    let car: i32 = num.parse().map_err(|_| format!("bad car {token:?}"))?;
    Ok(Classified {
        entrant: if car == 0 {
            Entrant::Player
        } else {
            Entrant::Ai {
                driver: car,
                team: car,
            }
        },
        finished,
        undamaged,
    })
}

fn settings_text(s: &RaceSettings) -> String {
    let b = |v: bool| u8::from(v);
    format!(
        "star={} head={} pro={} manual={} tc={} steer={} brake={} damage={}",
        s.star_level,
        b(s.head_camera_only),
        b(s.pro_mode),
        b(s.manual_gears),
        b(s.traction_control),
        b(s.steering_assist),
        b(s.braking_assist),
        b(s.realistic_damage)
    )
}

fn parse_settings<'a>(items: impl Iterator<Item = &'a str>) -> Result<RaceSettings, String> {
    let mut s = RaceSettings {
        star_level: star_level(),
        traction_control: true,
        steering_assist: true,
        braking_assist: true,
        ..RaceSettings::default()
    };
    for item in items {
        let (k, v) = item.split_once('=').ok_or(format!("bad setting {item:?}"))?;
        let on = v == "1";
        match k {
            "star" => s.star_level = v.parse().map_err(|_| format!("bad star {v:?}"))?,
            "head" => s.head_camera_only = on,
            "pro" => s.pro_mode = on,
            "manual" => s.manual_gears = on,
            "tc" => s.traction_control = on,
            "steer" => s.steering_assist = on,
            "brake" => s.braking_assist = on,
            "damage" => s.realistic_damage = on,
            _ => return Err(format!("unknown setting {k}")),
        }
    }
    Ok(s)
}

/// What a race reports when it leaves to the career screen.
#[derive(Clone, Debug, PartialEq)]
pub struct RaceOut {
    pub result: RaceResult,
    /// The player's car was wrecked (terminal damage).
    pub wrecked: bool,
    pub settings: RaceSettings,
    /// The player's best lap in seconds (time-trial offers).
    pub best_lap: Option<f64>,
    /// The player's top speed in mph (speed-test offers; AUTHORED: sampled
    /// once per frame, the original's +0x28 is per result [V 0x655C80]).
    pub top_mph: Option<f32>,
    /// Metres the player drove, when the race carries an owned car's wear
    /// (the team's user livery; 0x60F950 adds stats+0x60, row 144).
    pub distance_m: Option<f32>,
    /// The player's packed deformation body at the race end (0x60F950 →
    /// 0x98A5E0, row 144). None when the race ran without deformation.
    pub deformation: Option<grid_tools::career::carry::Snapshot>,
    /// A race of two: the player's and the rival's points or seconds, for
    /// the tree of a knockout; none without a result.
    pub duel: Option<[Option<f64>; 2]>,
}

pub fn write_race_out(out: &RaceOut) -> String {
    let order: Vec<String> = out.result.order.iter().map(token).collect();
    let mut s = format!(
        "grid-career-race 1\nsettings {}\norder {}\n",
        settings_text(&out.settings),
        order.join(" ")
    );
    if out.wrecked {
        s += "wrecked\n";
    }
    if let Some(b) = out.best_lap {
        s += &format!("best {b}\n");
    }
    if let Some(t) = out.top_mph {
        s += &format!("top {t}\n");
    }
    if let Some(d) = out.distance_m {
        s += &format!("distance {d}\n");
    }
    if let Some(d) = &out.deformation {
        s += &format!("deformation {}\n", grid_tools::career::carry::snapshot_hex(d));
    }
    if let Some(f) = out.result.flashbacks {
        s += &format!("flashbacks {} {}\n", f.used, f.maximum);
    }
    if let Some(duel) = out.duel {
        s += &duel_line(duel);
    }
    s
}

/// `duel PLAYER RIVAL`, `-` without a result.
fn duel_line(duel: [Option<f64>; 2]) -> String {
    let [a, b] = duel.map(|v| v.map_or("-".to_owned(), |v| v.to_string()));
    format!("duel {a} {b}\n")
}

fn duel<'a>(mut f: impl Iterator<Item = &'a str>) -> Result<[Option<f64>; 2], String> {
    let mut one = || match f.next() {
        Some("-") => Ok(None),
        v => v.and_then(|v| v.parse::<f64>().ok()).filter(|v| v.is_finite()).map(Some).ok_or_else(|| "bad duel".to_owned()),
    };
    Ok([one()?, one()?])
}

fn flashbacks<'a>(mut f: impl Iterator<Item = &'a str>) -> Result<Flashbacks, String> {
    let mut n = || {
        f.next()
            .and_then(|v| v.parse::<u32>().ok())
            .ok_or_else(|| "bad flashbacks".to_string())
    };
    Ok(Flashbacks { used: n()?, maximum: n()? })
}

pub fn read_race_out(text: &str) -> Result<RaceOut, String> {
    let mut lines = text.lines();
    if lines.next() != Some("grid-career-race 1") {
        return Err("not a career race result".into());
    }
    let (mut result, mut settings, mut best_lap, mut top_mph, mut fb) = (None, None, None, None, None);
    let (mut distance_m, mut deformation, mut wrecked, mut pair) = (None, None, false, None);
    for line in lines {
        let mut f = line.split_whitespace();
        match f.next() {
            Some("settings") => settings = Some(parse_settings(f)?),
            Some("wrecked") => wrecked = true,
            Some("best") => best_lap = f.next().and_then(|v| v.parse().ok()),
            Some("top") => top_mph = f.next().and_then(|v| v.parse().ok()),
            Some("distance") => distance_m = f.next().and_then(|v| v.parse().ok()).filter(|d: &f32| d.is_finite() && *d >= 0.),
            Some("deformation") => {
                deformation = Some(f.next().and_then(grid_tools::career::carry::snapshot_from_hex).ok_or("bad deformation")?)
            }
            Some("order") => {
                result = Some(RaceResult {
                    order: f.map(classified).collect::<Result<_, _>>()?,
                    flashbacks: None,
                })
            }
            Some("flashbacks") => fb = Some(flashbacks(f)?),
            Some("duel") => pair = Some(duel(f)?),
            None => {}
            Some(other) => return Err(format!("unknown line {other}")),
        }
    }
    let mut result = result.ok_or("no order")?;
    result.flashbacks = fb;
    if result.position(Entrant::Player).is_none() {
        return Err("the player is not classified".into());
    }
    Ok(RaceOut {
        result,
        wrecked,
        settings: settings.ok_or("no settings")?,
        best_lap,
        top_mph,
        distance_m,
        deformation,
        duel: pair,
    })
}

/// The event in progress (`career-event.txt`, AUTHORED format).
#[derive(Clone, Debug, PartialEq)]
pub struct InProgress {
    /// A driver offer (`driver_offer.id`) instead of an own-team event.
    pub offer: Option<i32>,
    pub event_id: i32,
    pub car: String,
    pub field_cars: Vec<String>,
    pub races: Vec<Planned>,
    /// The career field (empty: the AUTHORED field of `field_cars`, as
    /// F424/F464 and for Le Mans selection events).
    pub field: Vec<FieldEntry>,
    pub results: Vec<RaceResult>,
    /// The last race's settings (the original reads them at the event end).
    pub settings: Option<RaceSettings>,
    /// The last race's best lap and top speed (driver offers).
    pub best_lap: Option<f64>,
    pub top_mph: Option<f32>,
    /// A Le Mans selection event's series: the race's classes and, for the
    /// 24 Hours, its time limit.
    pub lemans: Option<String>,
    /// The tree of a career Drift GP or touge: `races` are the player's
    /// matches, and each win adds the next one.
    pub knockout: Option<Knockout>,
}

impl InProgress {
    /// Old return-to-garage results are untagged. A direct handoff requires
    /// its own round tag so a result left behind by a crash cannot advance
    /// the saved event twice.
    fn pending_result(&self, text: &str, required_tag: bool) -> Result<Option<RaceOut>, String> {
        if let Some((tag, body)) = text.split_once('\n')
            && let Some(tag) = tag.strip_prefix("round ")
        {
            let expected = format!("{} {}", self.event_id, self.results.len());
            return if tag == expected { read_race_out(body).map(Some) } else { Ok(None) };
        }
        if required_tag { Ok(None) } else { read_race_out(text).map(Some) }
    }

    /// Interpret car slots the same way for result collection and loading standings.
    fn classify_result(&self, out: &mut RaceOut, career: &Career) {
        if let Some(race) = self.next()
            && !self.field.is_empty()
        {
            to_field(&mut out.result, &self.field, race);
        } else if self.field.is_empty() && self.offer.is_none() && career.team_mate.is_some() {
            teammate_car(&mut out.result);
        }
    }

    fn accept_result(&mut self, mut out: RaceOut, career: &mut Career, cat: &Catalogue) {
        self.classify_result(&mut out, career);
        self.carry_wear(&out, career, cat);
        if let Some(race) = self.next().filter(|race| race.layout > 0) {
            career.count_race(race.layout);
        }
        log_line!(
            "drive_career version=1 event=race_added event_id={} race={} position={}",
            self.event_id,
            self.results.len() + 1,
            out.result.position(Entrant::Player).unwrap_or(0) + 1
        );
        self.add(out);
    }

    /// The last race as a [`RaceOut`] (driver offers).
    pub fn last_out(&self) -> Option<RaceOut> {
        Some(RaceOut {
            result: self.results.last()?.clone(),
            wrecked: false,
            settings: self.settings.unwrap_or_default(),
            best_lap: self.best_lap,
            top_mph: self.top_mph,
            distance_m: None,
            deformation: None,
            duel: None,
        })
    }

    pub fn done(&self) -> bool {
        self.results.len() >= self.races.len()
    }

    pub fn next(&self) -> Option<&Planned> {
        self.races.get(self.results.len())
    }

    /// How many races the event has for a player who wins: a knockout plans
    /// its matches one by one.
    fn rounds(&self) -> usize {
        self.knockout.as_ref().map_or(self.races.len(), Knockout::length)
    }

    /// The player's car in the database.
    fn vehicle<'a>(&self, cat: &'a Catalogue) -> Option<&'a grid_tools::career::data::Vehicle> {
        cat.vehicles.values().find(|v| v.stem == self.car)
    }

    /// Adds the race to the owned car's carried wear (row 144): the metres
    /// driven and a terminal-damage count, as 0x60F950 does for a car in a
    /// `_user` livery (stats+0x60, stats+0x98). The race reports a distance
    /// only when the player wore the team's user livery.
    fn carry_wear(&self, out: &RaceOut, career: &mut Career, cat: &Catalogue) {
        let wrecked = out.wrecked;
        career.wrecked_races += u32::from(wrecked);
        let Some(vehicle) = self.vehicle(cat) else { return };
        // The history an owned car takes to eBay counts the team's own races.
        if self.offer.is_none() {
            let won = out.result.position(Entrant::Player) == Some(0);
            career.record_race(vehicle.id, out.distance_m.unwrap_or(0.) as f64, won, wrecked);
        }
        // 0x60F950 packs the deformation body into the vehicle history
        // whenever the team owns the model, without the livery test [D].
        if let Some(snapshot) = out.deformation
            && career.record_deformation(vehicle.id, snapshot)
        {
            log_line!("drive_career version=1 event=carried_deformation vehicle={}", vehicle.id);
        }
        let Some(distance) = out.distance_m else { return };
        if career.record_carried_wear(vehicle.id, distance, u32::from(wrecked))
            && let Some(car) = career.cars.iter().find(|c| c.vehicle_id == vehicle.id)
        {
            let level = grid_tools::career::carry::maintained(vehicle, &car.carry);
            log_line!(
                "drive_career version=1 event=carried_wear vehicle={} distance_m={distance} wrecked={wrecked} wash_m={} terminal_damage={} dirt={} scratches={} dents={}",
                vehicle.id,
                car.carry.wash_m,
                car.carry.terminal_damage,
                level.dirt,
                level.scratches,
                level.dents
            );
        }
    }

    /// The standings after the races so far: the event's points, or the
    /// places of a finished knockout.
    pub fn standings(&self, cat: &Catalogue, points: &[i32]) -> Vec<Standing> {
        match self.knockout.as_ref().and_then(Knockout::order) {
            Some(order) => grid_tools::career::rules::placed(points, &order),
            None => grid_tools::career::rules::event_standings(cat, self.event_id, points, &self.results),
        }
    }

    /// Takes the player's match into the tree. A win plans the next one: the
    /// same race against the winner of the neighbouring match.
    fn end_round(&mut self, won: bool, duel: [Option<f64>; 2]) {
        let Some(tree) = &mut self.knockout else { return };
        tree.finish_round(won, duel);
        if let (Some(rival), Some(race)) = (tree.rival(), self.races.last())
            && self.races.len() == tree.rounds().len()
        {
            let next = Planned { cars: vec![rival], ..race.clone() };
            self.races.push(next);
        }
    }

    pub fn add(&mut self, out: RaceOut) {
        if !self.done() {
            let won = out.result.position(Entrant::Player) == Some(0);
            self.results.push(out.result);
            self.end_round(won, out.duel.unwrap_or_default());
            self.settings = Some(out.settings);
            self.best_lap = out.best_lap;
            self.top_mph = out.top_mph;
        }
    }

    pub fn write(&self) -> String {
        let mut s = format!(
            "grid-career-event 1\nevent {}\ncar {}\nfield {}\n",
            self.event_id,
            self.car,
            self.field_cars.join(",")
        );
        for r in &self.races {
            let cars: Vec<String> = r.cars.iter().map(|c| c.to_string()).collect();
            s += &format!("race {} {} {} {} {}\n", r.route, r.laps, r.slot, r.layout, cars.join(","));
        }
        for c in &self.field {
            s += &c.write();
        }
        if let Some(tree) = &self.knockout {
            s += &format!("tree {}\n", if tree.time() { "times" } else { "points" });
            for round in tree.drawn() {
                let drawn: Vec<String> = round.iter().map(f64::to_string).collect();
                s += &format!("drawn {}\n", drawn.join(" "));
            }
        }
        for (i, r) in self.results.iter().enumerate() {
            let order: Vec<String> = r.order.iter().map(token).collect();
            s += &format!("result {}\n", order.join(" "));
            if let Some(f) = r.flashbacks {
                s += &format!("flashbacks {} {}\n", f.used, f.maximum);
            }
            if let Some(own) = self.knockout.as_ref().and_then(|tree| tree.rounds().get(i)?.first()) {
                s += &duel_line(own.results);
            }
        }
        if let Some(settings) = &self.settings {
            s += &format!("settings {}\n", settings_text(settings));
        }
        if let Some(o) = self.offer {
            s += &format!("offer {o}\n");
        }
        if let Some(b) = self.best_lap {
            s += &format!("best {b}\n");
        }
        if let Some(t) = self.top_mph {
            s += &format!("top {t}\n");
        }
        if let Some(series) = &self.lemans {
            s += &format!("lemans {series}\n");
        }
        s
    }

    /// A result line keeps a rival's driver but not the team. The field gives
    /// the team back: points add up by driver and team, so a rival's saved
    /// races would else count apart from the newest one.
    fn restore_teams(&mut self) {
        for car in self.results.iter_mut().flat_map(|race| &mut race.order) {
            if let Entrant::Ai { driver, .. } = car.entrant
                && let Some(field) = self.field.iter().find(|f| matches!(f.entrant, Entrant::Ai { driver: id, .. } if id == driver))
            {
                car.entrant = field.entrant;
            }
        }
    }

    pub fn read(text: &str) -> Result<Self, String> {
        let mut lines = text.lines();
        if lines.next() != Some("grid-career-event 1") {
            return Err("not a career event".into());
        }
        let mut e = Self {
            offer: None,
            event_id: 0,
            car: String::new(),
            field_cars: Vec::new(),
            races: Vec::new(),
            field: Vec::new(),
            results: Vec::new(),
            settings: None,
            best_lap: None,
            top_mph: None,
            lemans: None,
            knockout: None,
        };
        let num = |v: Option<&str>| -> Result<i64, String> {
            v.and_then(|v| v.parse().ok()).ok_or("bad number".into())
        };
        let (mut times, mut drawn, mut duels) = (None, Vec::new(), Vec::new());
        for line in lines {
            let mut f = line.split_whitespace();
            match f.next() {
                Some("event") => e.event_id = num(f.next())? as i32,
                Some("car") => e.car = f.next().ok_or("no car")?.into(),
                Some("field") => {
                    e.field_cars = f.next().unwrap_or("").split(',').map(String::from).collect()
                }
                Some("race") => e.races.push(Planned {
                    route: f.next().ok_or("no route")?.into(),
                    laps: num(f.next())? as i32,
                    slot: num(f.next())? as usize,
                    layout: f.next().map_or(Ok(0), |v| num(Some(v)))? as i32,
                    cars: f
                        .next()
                        .unwrap_or("")
                        .split(',')
                        .filter(|v| !v.is_empty())
                        .map(|v| num(Some(v)).map(|n| n as usize))
                        .collect::<Result<_, _>>()?,
                }),
                Some("entrant") => e.field.push(FieldEntry::read(f)?),
                Some("result") => e.results.push(RaceResult {
                    order: f.map(classified).collect::<Result<_, _>>()?,
                    flashbacks: None,
                }),
                Some("flashbacks") => {
                    let fb = flashbacks(f)?;
                    e.results.last_mut().ok_or("flashbacks before a result")?.flashbacks = Some(fb);
                }
                Some("tree") => times = Some(f.next() == Some("times")),
                Some("drawn") => drawn.push(f.map(|v| v.parse().map_err(|_| "bad tree")).collect::<Result<_, _>>()?),
                Some("duel") => duels.push(duel(f)?),
                Some("settings") => e.settings = Some(parse_settings(f)?),
                Some("offer") => e.offer = Some(num(f.next())? as i32),
                Some("best") => e.best_lap = f.next().and_then(|v| v.parse().ok()),
                Some("top") => e.top_mph = f.next().and_then(|v| v.parse().ok()),
                Some("lemans") => e.lemans = Some(f.next().ok_or("no series")?.to_owned()),
                None => {}
                Some(other) => return Err(format!("unknown line {other}")),
            }
        }
        if e.races.is_empty() || e.car.is_empty() {
            return Err("career event without races".into());
        }
        e.restore_teams();
        if let Some(times) = times {
            let field = e.field.iter().map(|f| f.entrant).collect();
            e.knockout = Some(Knockout::new(field, times, drawn).ok_or("bad tree")?);
            for (i, duel) in (0..e.results.len()).zip(duels.into_iter().chain(std::iter::repeat([None; 2]))) {
                e.end_round(e.results[i].position(Entrant::Player) == Some(0), duel);
            }
        }
        Ok(e)
    }
}

/// A new career starts in Arc 1 [V 0x674610]: no team and no money; the
/// player drives driver offers until the bank reaches `start_race_team`
/// (40,000), which founds the team.
/// Diagnostics `GRID_CAREER_SEED=season` (a new career only): a founded,
/// unnamed team with four events of the season done, so Le Mans is pending
/// (the team name keyboard, Team Branding, the Le Mans choice and the
/// season screens without racing a season).
fn seed_season(cat: &Catalogue, c: &mut Career) {
    c.first_race_done = true;
    c.team_founded = true;
    c.money = c.money.max(cat.start_money);
    for &id in cat.events.keys().take(4) {
        c.count_in_season(SeasonEntry::Event(id));
    }
}

pub fn new_career(_cat: &Catalogue) -> Career {
    Career::new()
}

/// The car the grid intro of race `race` introduces (port car index) and why
/// (`career::intro`). The original remembers the car of the race before, so
/// that no car is introduced twice in a row; here every race's draw follows
/// from the event's drawn field, which gives that car again.
fn introduces(
    cat: &Catalogue,
    e: &InProgress,
    race: usize,
    points: Option<&[i32]>,
) -> Option<(usize, grid_tools::career::intro::Reason)> {
    use grid_tools::career::data::OfferObjective;
    use grid_tools::career::intro::{self, Car, Offer, Race, Team};
    /// `discipline.id` of `Endurance` [V].
    const ENDURANCE: i32 = 11;
    let next = e.races.get(race).filter(|_| !e.field.is_empty())?;
    let results = e.results.get(..race)?;
    let class = |stem: &str| cat.vehicles.values().find(|v| v.stem == stem).map(|v| v.class_id);
    let endurance = cat.event(e.event_id).is_some_and(|event| event.discipline_id == ENDURANCE);
    let table = points.map(|p| grid_tools::career::rules::event_standings(cat, e.event_id, p, results)).unwrap_or_default();
    let offer = e.offer.and_then(|id| cat.driver_offers.get(&id));
    let winner = results.last().and_then(|r| r.order.first()).filter(|c| c.finished).map(|c| c.entrant);
    let car = |entrant: Entrant, stem: &str| {
        let team = match entrant {
            Entrant::Ai { team, .. } => Some(team),
            _ => None,
        };
        Car {
            player: entrant == Entrant::Player,
            team_mate: entrant == Entrant::TeamMate,
            team: match team.and_then(|id| cat.team_types.get(&id)) {
                Some(2) => Team::Key,
                Some(3) => Team::PrimaryKey,
                _ => Team::Other,
            },
            points: table.iter().find(|s| s.entrant == entrant).map_or(0, |s| s.points),
            won_last_race: winner == Some(entrant),
            other_class: endurance && class(stem) != class(&e.car),
            offer_rival: offer.is_some_and(|o| team == Some(o.objective_team_id)),
        }
    };
    let mut cars: Vec<Car> = next.cars.iter().filter_map(|&i| e.field.get(i)).map(|f| car(f.entrant, &f.stem)).collect();
    let player_slot = next.slot.min(cars.len());
    cars.insert(player_slot, car(Entrant::Player, &e.car));
    // The other cars fill the slots around the player's in order.
    let port = |slot: usize| if slot == player_slot { 0 } else { slot + usize::from(slot < player_slot) };
    let before = race.checked_sub(1).and_then(|k| Some((k, introduces(cat, e, k, points)?)));
    let introduced_last = before.and_then(|(k, (car, _))| {
        let who = car.checked_sub(1).and_then(|i| e.field.get(*e.races[k].cars.get(i)?))?.entrant;
        let index = next.cars.iter().position(|&i| e.field.get(i).is_some_and(|f| f.entrant == who))?;
        Some(index + usize::from(index >= player_slot))
    });
    let race = Race {
        index: race,
        count: e.rounds(),
        offer: offer.map(|o| match o.objective {
            OfferObjective::NoDamage => Offer::NoDamage,
            OfferObjective::FinishingPlace => Offer::FinishingPlace,
            OfferObjective::BeatRival => Offer::BeatRival,
            _ => Offer::Other,
        }),
        introduced_last,
    };
    let drawn = InProgress { results: Vec::new(), settings: None, best_lap: None, top_mph: None, ..e.clone() };
    let seed = drawn.write().bytes().fold(race.index as u32, |h, b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193));
    let (slot, reason) = intro::choose(&cars, race, &mut grid_tools::series::Mt::new(seed))?;
    Some((port(slot), reason))
}

/// The race engineer's career values for the next race
/// (docs/SPEECH_AUDIO_RESEARCH.md §19) as `[game] speech_*` lines.
/// `points` is the own event's points table (none: no standings).
pub fn speech_lines(
    cat: &Catalogue,
    career: &Career,
    e: &InProgress,
    next: &Planned,
    points: Option<&[i32]>,
) -> String {
    use grid_tools::career::rules::{self, Entrant};
    let on = |b: bool| if b { "on" } else { "off" };
    let own = e.offer.is_none();
    // isFinalRace (0x640800): an own event's last race.
    let final_race = own && e.results.len() + 1 == e.rounds();
    // isFinalCareerEvent (0x637930, 0x637B10): a head-to-head of an international-rank tier.
    let international = |event: &grid_tools::career::data::Event| {
        let tier = cat.tiers.iter().find(|t| t.id == event.tier_id);
        let rank = tier.and_then(|t| cat.ranks.iter().find(|r| r.id == t.rank_id));
        rank.is_some_and(|r| r.name.ends_with("international"))
    };
    let rival = cat.event(e.event_id).filter(|ev| own && ev.head_to_head);
    let final_event = rival.is_some_and(international);
    // The race history (§19): numRaceWins counts the career races won before this one
    // (0x6105F0, per race end). The career counts an event's races when the event ends, so the
    // wins earlier in this event are added. numEventWins counts the own events won (0x60A960);
    // [I] the career keeps each event's best place, so an event won twice counts once. Both
    // drive only `== 0` tests (firstWinEver, wonChampionshipFirstTime).
    let won_here = e.results.iter().filter(|r| r.position(Entrant::Player) == Some(0)).count();
    let race_wins = career.races_won.max(0) as usize + won_here;
    let event_wins = career.event_results.values().filter(|&&place| place == 0).count();
    // The touge, drift and derby races before this one (0x60FD5E, by competition format): a
    // first-time line needs 0. [I] The career keeps finished events, not their race counts, so
    // each counts once.
    let run: Vec<i32> = career
        .event_results
        .keys()
        .copied()
        .chain((own && !e.results.is_empty()).then_some(e.event_id))
        .filter_map(|id| cat.event(id).map(|event| event.competition_format_id))
        .collect();
    let [touge, drift, derby] = [6..=7, 3..=5, 2..=2].map(|formats| run.iter().filter(|&&f| formats.contains(&f)).count());
    let mut lines = format!(
        "speech_final_race = {}
speech_final_event = {}
speech_head_to_head = {}
speech_race_wins = {race_wins}
speech_event_wins = {event_wins}
speech_discipline_races = {touge},{drift},{derby}
speech_wrecked_races = {}
",
        on(final_race),
        on(final_event),
        on(rival.is_some()),
        career.wrecked_races
    );
    // The standings before this race, by the race's cars (the player first).
    if let Some(points) = points.filter(|_| !e.field.is_empty()) {
        let table = rules::event_standings(cat, e.event_id, points, &e.results);
        let of = |who: Entrant| table.iter().find(|s| s.entrant == who);
        let cars: Vec<Entrant> = std::iter::once(Entrant::Player)
            .chain(next.cars.iter().filter_map(|&i| e.field.get(i)).map(|f| f.entrant))
            .collect();
        let standing: Vec<String> = cars.iter().map(|&c| of(c).map_or(0, |s| s.points).to_string()).collect();
        lines += &format!("speech_standing = {}
", standing.join(","));
        if let Some(best) = table.iter().filter(|s| !cars.contains(&s.entrant)).map(|s| s.points).max() {
            lines += &format!("speech_standing_absent = {best}
");
        }
        // 1_2Finish (0x4EF9C0): the player and the teammate are ranks 0 and 1.
        let one_two = matches!((of(Entrant::Player), of(Entrant::TeamMate)), (Some(p), Some(t)) if p.rank + t.rank == 1);
        lines += &format!("speech_one_two = {}
", on(final_race && one_two));
    }
    // A race driver offer's objective (0x62A8D0, 0x451A20 +0x7C).
    if let Some(offer) = e.offer.and_then(|o| cat.driver_offers.get(&o)) {
        use grid_tools::career::data::OfferObjective;
        let place = matches!(offer.objective, OfferObjective::FinishingPlace | OfferObjective::FinishingPlaceLeMans);
        lines += &format!(
            "speech_bonus_place = {}
speech_no_damage = {}
",
            if place { offer.objective_finishing_place } else { 0 },
            on(offer.objective == OfferObjective::NoDamage)
        );
        if !offer.intro_speech.is_empty() {
            lines += &format!("speech_offer_intro = {}
", offer.intro_speech);
        }
    } else if grid_tools::extra_content::cut_content() && career.sponsor_forbids_damage(cat) {
        lines += "speech_sponsor_no_damage = on
";
    }
    lines
}

/// The career rival tag of the next race as a `[game] rival` line
/// ([D 0x6BCE60, 0x6BD0B0]; `name_tag::RivalRule`): only in the player's
/// own events with a field (event kind 0; never driver offers). The
/// event's first race tags the race leader (`leader`); a later race tags
/// the car of the driver who leads the event standings, nothing when that
/// is the player or a driver not in this race. The race drops a rival who
/// is the team mate. A driver offer that asks to beat a team gives a
/// `rival_team` line instead ([D 0x6BD480]: objective type 2).
pub fn rival_line(cat: &Catalogue, e: &InProgress, next: &Planned, points: Option<&[i32]>) -> String {
    use crate::name_tag::RivalRule;
    if let Some(offer) = e.offer.and_then(|o| cat.driver_offers.get(&o))
        && offer.objective == grid_tools::career::data::OfferObjective::BeatRival
        && !e.field.is_empty()
    {
        return format!("rival_team = {}\n", offer.objective_team_id);
    }
    if e.offer.is_some() || e.field.is_empty() {
        return String::new();
    }
    let leader = points
        .and_then(|p| grid_tools::career::rules::event_standings(cat, e.event_id, p, &e.results).first().map(|s| s.entrant))
        .and_then(|who| next.cars.iter().position(|&i| e.field.get(i).is_some_and(|f| f.entrant == who)))
        .map(|k| k + 1);
    match RivalRule::for_event_race(e.results.len(), leader) {
        Some(RivalRule::Leader) => "rival = leader
".into(),
        Some(RivalRule::Car(k)) => format!("rival = {k}
"),
        None => String::new(),
    }
}

/// Adds `[game] points` (the event's points table, the results' Points
/// column) to a race profile.
pub fn with_points(profile: &str, points: &[i32]) -> String {
    let list: Vec<String> = points.iter().map(i32::to_string).collect();
    profile.replacen("[game]\n", &format!("[game]\npoints = {}\n", list.join(",")), 1)
}

/// The event standings so far (`driver_event_standings_*` [D]; the lines
/// are AUTHORED text): rank, name, points, by `rules::standings`. The player
/// shows as `player` (`[game] player_name`), whatever the event file holds.
pub fn standings_lines(
    standings: &[grid_tools::career::rules::Standing],
    e: &InProgress,
    player: &str,
    team_mate: &str,
) -> Vec<String> {
    standings
        .iter()
        .map(|s| {
            let name = e
                .field
                .iter()
                .find(|f| f.entrant == s.entrant && s.entrant != Entrant::Player)
                .map(|f| f.name.clone())
                .unwrap_or_else(|| match s.entrant {
                    Entrant::Player => player.into(),
                    Entrant::TeamMate => team_mate.into(),
                    Entrant::Ai { driver, .. } => format!("Car {driver}"),
                });
            format!("    {:>2}. {name} - {} pts", s.rank + 1, s.points)
        })
        .collect()
}

/// The payout lines: the bank, the reputation and the news, in that order
/// (the reward screens' text, [`payout_text`]).
#[cfg(test)]
pub fn payout_lines(cat: &Catalogue, p: &Payout, c: &Career) -> Vec<String> {
    let t = payout_text(cat, p, c);
    [t.bank, t.reputation, t.news].concat()
}

/// A payout's text by reward screen.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PayoutText {
    /// Bank Account (`bank_rewards_*` [D] names, English): the paid items,
    /// the total, the balance and the season's earnings.
    pub bank: Vec<String>,
    /// The reputation earned and the region it goes to.
    pub reputation: Vec<String>,
    /// The bank screen's amounts, row by row, and the points earned: what
    /// the screens' counters count (`panel_sound`).
    pub bank_rows: Vec<i64>,
    pub points: i64,
    /// The new sponsor offers, a line each.
    pub sponsors: Vec<String>,
    /// Team news: unlocked cars, the founded team.
    pub news: Vec<String>,
}

/// The payout's text by reward screen (the original's bank text names,
/// English; `bank_rewards_balance_desc`, `bank_rewards_season_earnings_desc`
/// [D]).
pub fn payout_text(cat: &Catalogue, p: &Payout, c: &Career) -> PayoutText {
    let money = |v: i64| cat.money(v);
    let offer = p.driver_offer_wages != 0 || p.driver_offer_bonus != 0 || p.driver_offer_reputation != 0;
    let mut lines = Vec::new();
    let mut bank_rows = Vec::new();
    let mut news = Vec::new();
    if p.head_to_head {
        // A head-to-head pays its prize for a win and no reputation
        // [V 0x6788D0]; the text is AUTHORED.
        lines.push(format!("Head-to-head: {}", if p.position == Some(0) { "won" } else { "lost" }));
        lines.push(format!("Prize Money: {}", money(p.prize)));
        lines.push(format!("Flashback Bonus: {}", money(p.flashback_bonus)));
        bank_rows.extend([p.prize, p.flashback_bonus]);
        if let Some(Prize::Money { amount, .. }) = p.rival_prize {
            lines.push(format!("Prize instead of the car: {}", money(amount)));
        }
    } else if offer || p.position.is_none() && p.prize == 0 && p.sponsor_money == 0 {
        // A driver offer pays its own lines (bank_rewards_do_*) [D]; the
        // team win row stays, with nothing in it [V 27 December 2026].
        lines.push(format!("Driver Offer Wages: {}", money(p.driver_offer_wages)));
        lines.push(format!("Driver Offer Rewards: {}", money(p.driver_offer_bonus)));
        lines.push(format!("Team Win Bonus: {}", money(p.team_win_bonus)));
        lines.push(format!("Flashback Bonus: {}", money(p.flashback_bonus)));
        bank_rows.extend([p.driver_offer_wages, p.driver_offer_bonus, p.team_win_bonus, p.flashback_bonus]);
    } else {
        lines.push(match p.position {
            Some(pos) => format!("Championship position: {}", pos + 1),
            None => "Not classified".into(),
        });
        // The bank screen's rows (0x555620) [V]: prize, sponsorship, team
        // win, flashback, then the teammate's share with a team mate.
        lines.push(format!("Prize Money: {}", money(p.prize)));
        lines.push(format!("Sponsorship Money: {}", money(p.sponsor_money)));
        lines.push(format!("Team Win Bonus: {}", money(p.team_win_bonus)));
        lines.push(format!("Flashback Bonus: {}", money(p.flashback_bonus)));
        bank_rows.extend([p.prize, p.sponsor_money, p.team_win_bonus, p.flashback_bonus]);
        if c.team_mate.is_some() || p.team_mate_prize != 0 {
            bank_rows.push(p.team_mate_prize);
            lines.push(format!("Teammate Prize Money: {}", money(p.team_mate_prize)));
        }
    }
    lines.push(format!("Total: {}", money(p.money())));
    lines.push(format!("Balance: {}", money(c.money)));
    lines.push(format!("Season's Earnings: {}", money(c.season_earnings)));
    if !p.unlocked_cars.is_empty() {
        // AUTHORED text: the original shows no popup for it (0x65AD90).
        news.push(format!("Every car is unlocked: {} join your garage.", p.unlocked_cars.len()));
    }
    if p.team_founded {
        news.push("Your race team is founded: the founding sum is paid, and the rookie licences and the free car come with it.".into());
    }
    let region = p
        .region
        .and_then(|r| REGIONS.iter().find(|(x, _)| *x == r))
        .map_or("", |(_, n)| *n);
    let reputation = vec![if p.region == Some(Region::Extra) {
        "Reputation: none for an extra championship".into()
    } else if offer || p.head_to_head {
        format!("Reputation: {} pts to {region}", thousands(p.reputation()))
    } else {
        format!(
            "Reputation: {} pts ({} + bonus {}) to {region}",
            thousands(p.reputation()),
            thousands(p.reputation_base),
            thousands(p.reputation_bonus)
        )
    }];
    PayoutText { bank: lines, reputation, bank_rows, points: p.reputation(), sponsors: Vec::new(), news }
}

/// A sale listing's state in words (the `ebay_msg_*` popups [D]).
fn listing_state(state: grid_tools::career::ebay::ListingState) -> &'static str {
    use grid_tools::career::ebay::ListingState as S;
    match state {
        S::Listed => "listed",
        S::Bidding => "bidding in progress",
        S::FixedPriceMet => "sold at the fixed price",
        S::Sold => "sold at the last bid",
        S::Unsold => "the auction ended without a bid at the start price",
        S::NoBids => "no bids yet",
    }
}

fn thousands(v: i64) -> String {
    crate::drift_event::grouped(v)
}

/// Money, reputations, licences and season (the screen's status lines).
pub fn status_lines(cat: &Catalogue, c: &Career) -> Vec<String> {
    let rank_name = |r: usize| {
        cat.ranks
            .get(r)
            .map_or("?".to_owned(), |rank| rank.name.clone())
    };
    let mut lines = vec![
        format!("Money: {}", cat.money(c.money)),
        format!(
            "Reputation: {} pts (overall rank {})",
            thousands(c.total_reputation()),
            rank_name(c.overall_rank(cat))
        ),
    ];
    for (region, name) in REGIONS {
        lines.push(format!(
            "    {name}: {} pts, {}",
            thousands(c.reputation[region as usize]),
            rank_name(c.rank(cat, region))
        ));
    }
    lines.push(format!("Licences: {} / 10", c.licences_held(cat)));
    let state = match c.season_state() {
        SeasonState::Running => "running",
        SeasonState::LeMansPending => "Le Mans pending",
        SeasonState::Ended => "ended",
    };
    lines.push(format!(
        "Season {}: {state}, {} of 5 entries",
        c.season_number,
        c.season.len()
    ));
    lines
}

// ---- The race side -------------------------------------------------------

/// In a career race: where the race writes its result when it leaves.
#[derive(Resource)]
pub struct ResultPath {
    path: PathBuf,
    /// Round captured when the race starts, before the next host changes the save.
    next_round: Option<(i32, usize)>,
    /// This race's round of a career event (event id, zero-based round);
    /// `None` for a driver offer or a race outside the career.
    round: Option<(i32, usize)>,
    knockout: bool,
    /// The race's options, for the payout.
    rules: Option<Rules>,
}

impl ResultPath {
    pub(crate) fn new(path: PathBuf, rules: Option<Rules>) -> Self {
        let event = (path.file_name().and_then(|name| name.to_str()) == Some(RESULT))
            .then(|| path.with_file_name(EVENT))
            .and_then(|event| grid_formats::game_fs::read_to_string(event).ok())
            .and_then(|text| InProgress::read(&text).ok())
            .filter(|event| event.offer.is_none() && event.results.len() < event.races.len());
        let round = event.as_ref().map(|event| (event.event_id, event.results.len()));
        let knockout = event.as_ref().is_some_and(|event| event.knockout.is_some());
        let next_round = event
            .filter(|event| event.results.len() + 1 < event.rounds())
            .map(|event| (event.event_id, event.results.len()));
        Self { path, next_round, round, knockout, rules }
    }

    /// This race's round of a career event (race-side achievements).
    pub(crate) fn round(&self) -> Option<(i32, usize)> {
        self.round
    }

    /// Where the career's files lie, for a race of a knockout.
    pub(crate) fn knockout(&self) -> Option<&Path> {
        self.path.parent().filter(|_| self.knockout)
    }

    /// Whether a round follows this one (in a knockout, for a winner), so
    /// that the player can give up the event.
    pub(crate) fn has_next_round(&self) -> bool {
        self.next_round.is_some()
    }

    /// Whether the race leads straight to the next one. A knockout's match
    /// always leaves with its result: [`next_match`] reads it.
    pub(crate) fn leads_on(&self) -> bool {
        self.has_next_round() && !self.knockout
    }
}

/// In a career race: the player's top speed so far, m/s (speed-test offers).
#[derive(Resource, Default)]
pub struct TopSpeed(pub f32);

/// Samples the player's speed once per frame (AUTHORED sampling).
pub fn track_top_speed(driving: Res<crate::Driving>, mut top: ResMut<TopSpeed>) {
    let v = driving.runtime.velocity();
    let speed = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if speed.is_finite() && speed > top.0 {
        top.0 = speed;
    }
}

/// In a career race where the player wears the team's user livery: the
/// metres driven, for the owned car's carried wear (row 144; the original
/// adds the race distance stats+0x60 at 0x60F950). AUTHORED: integrated
/// per simulation tick like the HUD odometer; a restart keeps the metres
/// already driven.
#[derive(Resource, Default)]
pub struct RaceDistance {
    counts: bool,
    metres: f64,
    last: Option<u64>,
}

impl RaceDistance {
    pub fn new(counts: bool) -> Self {
        Self { counts, ..Self::default() }
    }

    /// The next match's, in the same app.
    #[cfg(not(target_os = "android"))]
    pub(crate) fn begin_again(&mut self) {
        *self = Self::new(self.counts);
    }

    /// Whether the player wears the team's user livery, which carries dirt.
    #[cfg(not(target_os = "android"))]
    pub(crate) fn carries_wear(&self) -> bool {
        self.counts
    }

    /// The race's distance when it counts toward the car's wear.
    pub fn metres(&self) -> Option<f32> {
        self.counts.then_some(self.metres as f32)
    }

    fn sample(&mut self, ticks: u64, speed: f32) {
        if let Some(last) = self.last.filter(|&last| ticks > last)
            && speed.is_finite()
        {
            self.metres += f64::from(speed) * (ticks - last) as f64 * f64::from(grid_tools::source_vehicle::DELTA);
        }
        self.last = Some(ticks);
    }
}

pub fn track_race_distance(driving: Res<crate::Driving>, mut distance: ResMut<RaceDistance>) {
    if distance.counts {
        let v = driving.runtime.velocity();
        distance.sample(driving.runtime.ticks, (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt());
    }
}

/// Which cars (0 the player) show damage, for the "no damage" goals: any
/// damage icon of the HUD's dial is lit (0x640FD0 → 0x8EEF60) [D]. The
/// original asks it for the player and the hired team mate (entrants of kind
/// 2 and 1), the only drivers with such goals, when it opens the results
/// (StatePostRace, 0x583B00 → 0x670D00 → 0x650A30) [D]. No car moves once the
/// race is over (`drive_tick::race_frozen`), so the state then is the state
/// the race leaves with.
fn shown_damage(driving: &crate::Driving) -> Vec<bool> {
    let opponents = driving.opponents.as_ref();
    let cars = opponents.map_or(1, |o| o.race_cars().max(1));
    (0..cars)
        .map(|k| if k == 0 { Some(&driving.runtime) } else { opponents.and_then(|o| o.multi.cars.get(k)) })
        .map(|car| {
            car.and_then(|c| grid_tools::source_vehicle::assists::mechanical_damage::indicators(&c.state.car.owner.vehicle))
                .is_some_and(|icons| icons.any)
        })
        .collect()
}

const MPS_TO_MPH: f32 = 3600. / 1609.344;

/// A race of two as the tree of a knockout shows it: the player's and the
/// rival's points or times. The virtual rival of a Drift GP never finishes,
/// so its row has a score and still runs.
fn pair_results(rows: &[crate::post_race::Row]) -> Option<[Option<f64>; 2]> {
    use crate::post_race::Cell;
    if rows.len() != 2 {
        return None;
    }
    let first = rows.iter().find_map(|row| if let Cell::Total(time) = row.time { Some(time) } else { None });
    let result = |row: &crate::post_race::Row| match (row.score, row.time) {
        (_, Cell::Out(..)) => None,
        (Some(score), _) => Some(score as f64),
        (None, Cell::Running) => None,
        (None, Cell::Total(time)) => Some(time),
        (None, Cell::Gap(gap)) => first.map(|time| time + gap),
    };
    let player = rows.iter().find(|row| row.car == 0)?;
    let rival = rows.iter().find(|row| row.car != 0)?;
    Some([result(player), result(rival)])
}

/// The race's classification as car tokens (`post_race::table` order).
pub fn race_out(
    rows: &[crate::post_race::Row],
    damaged: &[bool],
    settings: RaceSettings,
    top_mps: f32,
    flashbacks: Option<Flashbacks>,
    distance_m: Option<f32>,
    deformation: Option<grid_tools::career::carry::Snapshot>,
) -> RaceOut {
    let order = rows
        .iter()
        .map(|row| Classified {
            entrant: if row.car == 0 {
                Entrant::Player
            } else {
                Entrant::Ai {
                    driver: row.car as i32,
                    team: row.car as i32,
                }
            },
            finished: !matches!(row.time, crate::post_race::Cell::Out(..)),
            undamaged: !damaged.get(row.car).copied().unwrap_or(false),
        })
        .collect();
    RaceOut {
        result: RaceResult { order, flashbacks },
        wrecked: rows
            .iter()
            .any(|r| r.car == 0 && matches!(r.time, crate::post_race::Cell::Out(grid_tools::race::Out::Wrecked, _))),
        settings,
        best_lap: rows.iter().find(|r| r.car == 0).and_then(|r| r.best).map(|b| b.0),
        top_mph: (top_mps > 0.).then_some(top_mps * MPS_TO_MPH),
        distance_m,
        deformation,
        duel: pair_results(rows),
    }
}

/// The discipline resources `write_result` classifies by.
type DisciplineEvents<'w> = (
    Option<Res<'w, crate::drift_event::DriftEvent>>,
    Option<Res<'w, crate::touge_event::TougeEvent>>,
    Option<Res<'w, crate::le_mans_event::LeMansEvent>>,
);

/// Writes the result when the race accepts its classification, at fade start
/// (the process supervisor can start the destination before this race exits)
/// or at AppExit without a fade. Once.
#[allow(clippy::too_many_arguments)]
pub fn write_result(
    mut exits: MessageReader<AppExit>,
    fade: Option<Res<crate::transition::Fade>>,
    // Once for each race: a knockout's next match may follow in the same app.
    mut written: Local<Option<u64>>,
    path: Res<ResultPath>,
    driving: Res<crate::Driving>,
    trial: Option<Res<crate::time_trial::Trial>>,
    (top, distance): (Option<Res<TopSpeed>>, Option<Res<RaceDistance>>),
    flashback: Option<Res<crate::flashback::Flashback>>,
    (drift, touge, le_mans): DisciplineEvents,
) {
    let codes = [CAREER_NEXT_ROUND as u8, crate::event_menu::BACK_TO_MENU as u8, CAREER_RETIRE_EVENT as u8];
    let exiting = exits.read().find_map(|e| codes.into_iter().find(|code| *e == AppExit::from_code(*code)));
    let leaving = fade.and_then(|f| f.next()).and_then(|next| {
        codes.into_iter().find(|code| next == crate::transition::Next::Code(*code))
    });
    let Some(code) = leaving.or(exiting).filter(|_| *written != Some(driving.segment)) else {
        return;
    };
    *written = Some(driving.segment);
    if code == CAREER_RETIRE_EVENT as u8 {
        let Some((event, round)) = path.next_round else {
            log_line!("drive_career version=1 event=retire_event_failed round=unknown");
            return;
        };
        if let Err(error) = crate::settings::write_replacing(&path.path, format!("retire_event {event} {round}\n")) {
            log_line!("drive_career version=1 event=retire_event_failed error={error:?}");
        }
        return;
    }
    // The results screen's order: drift scores, touge and Le Mans rules.
    let rows = crate::post_race::classification(
        &driving,
        trial.as_deref(),
        drift.as_deref(),
        touge.as_deref(),
        le_mans.as_deref(),
    );
    let fb = flashback.map(|f| Flashbacks {
        used: f.manager.used,
        maximum: f.manager.maximum,
    });
    let settings = options::race_settings(path.rules.unwrap_or_default().options, &driving.runtime.assists);
    let out = race_out(&rows, &shown_damage(&driving), settings, top.map_or(0., |t| t.0), fb, distance.and_then(|d| d.metres()), driving.runtime.deformation_snapshot());
    if out.result.position(Entrant::Player).is_none() {
        log_line!("drive_career version=1 event=race_result_missing");
        return;
    }
    let mut text = write_race_out(&out);
    if code == CAREER_NEXT_ROUND as u8 {
        let Some((event, round)) = path.next_round else {
            log_line!("drive_career version=1 event=race_result_missing round=unknown");
            return;
        };
        text.insert_str(0, &format!("round {event} {round}\n"));
    }
    match crate::settings::write_replacing(&path.path, text) {
        Ok(()) => log_line!(
            "drive_career version=1 event=race_result position={} cars={} flashbacks_used={} flashbacks_maximum={}",
            out.result.position(Entrant::Player).unwrap_or(0) + 1,
            out.result.order.len(),
            fb.map_or(-1, |f| f.used as i64),
            fb.map_or(-1, |f| f.maximum as i64)
        ),
        Err(e) => log_line!("drive_career version=1 event=race_result_failed error={e:?}"),
    }
}

// ---- Processes -----------------------------------------------------------

/// Diagnostics `GRID_CAREER_AUTO=EVENT_ID` (unattended checks, desktop): the
/// screen enters that event, starts each next race and quits after the
/// payout; the supervisor runs the races as scripted runs (`--drive-ticks`),
/// so `GRID_AUTOPILOT` drives and `GRID_RESULTS_CONTINUE` leaves the results.
fn auto() -> Option<Auto> {
    let v = crate::dev::var("GRID_CAREER_AUTO").ok()?;
    if v == "offer" {
        return Some(Auto::FirstOffer);
    }
    if v == "season" {
        return Some(Auto::Season);
    }
    if v == "first" {
        return Some(Auto::FirstRace);
    }
    match v.strip_prefix('o') {
        Some(o) => o.parse().ok().map(Auto::Offer),
        None => v.parse().ok().map(Auto::Event),
    }
}

/// Whether this career unlocks achievements: not one that a script or the
/// autopilot plays, but in the diagnostics achievements_check run.
fn counts() -> bool {
    let d = crate::settings::diagnostics();
    d.achievements_check || !d.autopilot && auto().is_none() && crate::dev::var("GRID_CAREER_SEED").is_err()
}

/// What `GRID_CAREER_AUTO` takes: an event id, `o` and a driver offer id,
/// or `offer` (the first driver offer on show).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Auto {
    Event(i32),
    Offer(i32),
    FirstOffer,
    /// The career's first race, then quit.
    FirstRace,
    /// The season walk: name the team, Team Branding, skip Le Mans, the
    /// season screens, quit (with `GRID_CAREER_SEED=season`).
    Season,
}

/// Scripted ticks of an unattended career race: 576 s, and 800 s for the
/// Le Mans 24 Hours (its 720 s limit and the start).
#[cfg(not(target_os = "android"))]
fn auto_ticks(profile: &str) -> &'static str {
    if profile.contains(&format!("
series = {LE_MANS_24}
")) { "50000" } else { "36000" }
}

/// `grid-app --career ...` uses the same window and loading screen as Race Day.
#[cfg(not(target_os = "android"))]
pub fn run(args: &[String]) -> Result<i32, Box<dyn std::error::Error>> {
    if crate::dev::var("GRID_FRONT_END").is_ok_and(|value| value == "processes") {
        supervise(args)
    } else {
        crate::front_end_host::run_career(args)
    }
}

/// The race requested by the career screen, for either front-end runner.
#[cfg(not(target_os = "android"))]
pub fn race_args(dir: &Path, mut flags: Vec<String>) -> Vec<String> {
    let profile = dir.join(PROFILE);
    let result = dir.join(RESULT);
    let _ = std::fs::remove_file(&result);
    if auto().is_some() {
        let contents = grid_formats::game_fs::read_to_string(&profile).unwrap_or_default();
        flags.extend(["--drive-ticks".into(), auto_ticks(&contents).into()]);
    }
    flags.extend(["--settings".into(), profile.to_string_lossy().into_owned(), "--from-menu".into()]);
    // A test drive has no result.
    let test_drive = grid_formats::game_fs::read_to_string(&profile).is_ok_and(|text| options::profile_is_test_drive(&text));
    if !test_drive {
        flags.extend(["--career-result".into(), result.to_string_lossy().into_owned()]);
    }
    flags
}

/// The original multi-process runner, kept for diagnostics.
#[cfg(not(target_os = "android"))]
fn supervise(args: &[String]) -> Result<i32, Box<dyn std::error::Error>> {
    let exe = std::env::current_exe()?;
    let mut flags = crate::event_menu::passed_on(args);
    // The player's window flags reach the screen and the race (row 147).
    flags.extend(crate::settings::window_flags(args));
    let dir = flags
        .windows(2)
        .rev()
        .find(|w| w[0] == "--data-dir")
        .map(|w| PathBuf::from(&w[1]))
        .unwrap_or_else(crate::settings::default_data_dir);
    let screen = || {
        let mut screen = std::process::Command::new(&exe);
        screen.arg("--career-screen").args(&flags);
        screen
    };
    // The screen and the race hand over with the shared fade
    // (`transition::run_supervised`, docs/SCREEN_FLOW.md §2.4): the leaving
    // one stays black with "Loading" until the next one shows.
    let mut failure = None;
    let code = crate::transition::run_supervised(screen(), None, |code| match code {
        CAREER_GO | CAREER_NEXT_ROUND => {
            if code == CAREER_NEXT_ROUND
                && let Err(error) = prepare_next_round(&dir, &flags)
            {
                failure = Some(error);
                return None;
            }
            let mut race = std::process::Command::new(&exe);
            race.args(race_args(&dir, flags.clone()));
            Some(race)
        }
        crate::event_menu::BACK_TO_MENU if next_match(&dir) => match prepare_next_round(&dir, &flags) {
            Ok(()) => {
                let mut race = std::process::Command::new(&exe);
                race.args(race_args(&dir, flags.clone()));
                Some(race)
            }
            Err(error) => {
                failure = Some(error);
                None
            }
        },
        crate::event_menu::BACK_TO_MENU | CAREER_SAVE_EXIT | CAREER_RETIRE_EVENT => Some(screen()),
        _ => None,
    })?;
    if let Some(error) = failure { Err(error) } else { Ok(code) }
}

/// The career whose files lie in `dir`, as last saved.
pub(crate) fn saved_career(dir: &Path) -> Option<Career> {
    save::load(&dir.join(SAVE)).ok()
}

/// Whether the race just left was a won match of a knockout that goes on:
/// the next one follows without the garage [V].
#[cfg(not(target_os = "android"))]
pub(crate) fn next_match(dir: &Path) -> bool {
    LoadingStandings::capture(dir, true).is_some_and(|after| after.event.knockout.is_some() && !after.event.done())
}

/// Takes the race's result into the event and writes the profile of the next
/// race.
#[cfg(not(target_os = "android"))]
pub(crate) fn prepare_next_round(dir: &Path, args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let profile = crate::settings::load(args)?;
    let root = crate::game_root(profile.root)?;
    next_round(dir, &root, &Labels::load(&root), profile.nationality.as_deref())?.commit()
}

/// The event with the last race's result in it, whose next race has its
/// profile written; [`Self::commit`] makes it the saved one.
#[cfg(not(target_os = "android"))]
#[must_use]
pub(crate) struct NextRound {
    dir: PathBuf,
    event: InProgress,
}

#[cfg(not(target_os = "android"))]
impl NextRound {
    pub(crate) fn commit(self) -> Result<(), Box<dyn std::error::Error>> {
        crate::settings::write_replacing(&self.dir.join(EVENT), self.event.write())?;
        std::fs::remove_file(self.dir.join(RESULT))?;
        Ok(())
    }
}

#[cfg(not(target_os = "android"))]
pub(crate) fn next_round(dir: &Path, root: &Path, labels: &Labels, nationality: Option<&str>) -> Result<NextRound, Box<dyn std::error::Error>> {
    let mut event = InProgress::read(&grid_formats::game_fs::read_to_string(dir.join(EVENT))?)?;
    let mut career = save::load(&dir.join(SAVE))?;
    let cat = catalogue(root, labels, nationality)?;
    if event.offer.is_some()
        || event.results.len() + 1 >= event.rounds()
        || !cat.event(event.event_id).is_some_and(|row| !row.head_to_head)
    {
        return Err("Career event has no ordinary next round".into());
    }
    let result = event
        .pending_result(&grid_formats::game_fs::read_to_string(dir.join(RESULT))?, event.knockout.is_none())?
        .ok_or("pending result does not match the saved Career round")?;
    event.accept_result(result, &mut career, &cat);
    // Prepare the profile before committing the new event. If either write
    // fails, never launch the successor with an old or incomplete profile.
    write_next_profile(dir, &cat, labels, &career, &event)?;
    Ok(NextRound { dir: dir.to_owned(), event })
}

// ---- The screen ----------------------------------------------------------

/// The career screen's pages: the original's GRID World screens
/// (`states.xml`/`flow.xml`, docs/CAREER_SCREEN.md "Pages") as text lists.
#[derive(Clone, Debug, PartialEq)]
enum Page {
    /// GRID World (`career_menu`): the profile and the four buttons.
    Home,
    /// Race Events (`career_podium_choose_region`): the regions.
    Regions,
    /// A region's open events by tier (`podium_choose_event_*`).
    Events(Region),
    /// The open events of one tier of the extra content's championships.
    ExtraEvents(i32),
    /// One open event (`career_podium_event_details`): `offers[i]`.
    Details(usize),
    /// Select Car (`event_vehicle_select`, `buy_vehicle_buttons`) for
    /// `offers[i]`.
    Cars(usize),
    /// Driver Offers (`driver_offers_select`).
    DriverOffers,
    /// One driver offer (`driver_offers_details`): `driver_offers[i]`.
    OfferDetails(usize),
    /// My Team (`team_management`).
    Team,
    /// Team Mate: search and hiring.
    TeamMate,
    /// Sponsors (`sponsor_designer`): the eight slots, Major and Minor
    /// 1-7.
    Sponsors,
    /// One designer slot: its replacements (`s_d_replacement_sponsors`),
    /// Remove and Swap.
    SponsorSlot(usize),
    /// Swap (`s_d_swap_view`): the slot to swap the given one with.
    SponsorSwap(usize),
    /// Remove's `ScreenYesNo` (`s_d_clear_confirm`) for the slot.
    SponsorClear(usize),
    /// The `ScreenOK` for the slot when every offer is on the car
    /// (`s_d_no_offers`).
    SponsorNone(usize),
    /// View Cars (`view_vehicles`): the team's cars.
    Garage,
    /// One team car (`view_vehicle_buttons`): sell, sell on eBay.
    Car(usize),
    /// Race Options (`event_options`) before a chosen race.
    Options(Entry),
    /// Driver Assists (`driver_aids`) from Race Options or the test drive.
    Aids(Entry),
    /// Test Drive (`select_track`) of the team's car `i`.
    TestTrack(usize),
    /// Buy On eBay: used cars of one open event's models (`Some(i)`, from
    /// Select Car) or of every open event's (from View Cars).
    Ebay(Option<usize>),
    /// The event in progress: its races and the next one.
    Event,
    /// Main-menu overlays for a saved unfinished event.
    ResumeEvent,
    DiscardEvent,
    /// The update question over the main menu (docs/UPDATES.md), as on Race
    /// Day: asked once per run in `ask` mode, No selected.
    UpdateAsk,
    /// Before the first race, with extra content: whether the player raced
    /// off-road before (row 832). The game has no text for it [AUTHORED].
    OffRoadAsk,
    /// Exit in the main menu asks first (`pc_exit_prompt_*`), as on Race Day.
    ExitAsk,
    /// The screens after an event, in the original's order, and the one
    /// on show.
    Rewards(Vec<RewardPage>, usize),
    /// End Of Season (`season_end_info`, `end_of_season` on): the season's
    /// figures; Continue ends the season.
    SeasonEnd,
    /// Start Of Season (`season_start_info`): the new season's number and
    /// the last season's figures [I].
    SeasonStart,
    /// The Le Mans choice (`lemans_select`) while Le Mans is pending:
    /// Driver Offers, Team Entry, Skip Le Mans 24hr.
    LeMans,
    /// Skip Le Mans 24hr (`confirm_reject_lemans`): Yes / No.
    ConfirmSkipLeMans,
    /// Sell Car's question (`sell_vehicle_confirm`) for the team's car `i`.
    SellConfirm(usize),
    /// Sell on eBay (`sell_vehicle_ebay`): the team's car `i`, the terms.
    SellEbay(usize, grid_tools::career::ebay::SaleTerms),
    /// The question before the auction (`confirm_ebay_auction_begin`).
    SellEbayConfirm(usize, grid_tools::career::ebay::SaleTerms),
    /// The team name keyboard (`keyboard_title_*_team_name_pc`): the text
    /// typed so far.
    TeamName(String),
    /// Team Branding (`livery_designer`): the livery being designed.
    Livery(TeamLivery),
    /// Undo's `ScreenYesNo` (`l_d_undo_confirm`) over the designed livery.
    LiveryUndo(TeamLivery),
    /// Driver Rankings / Team Rankings (`eos_driver_leaderboard`,
    /// `eos_team_leaderboard`, My Team's leaderboard buttons): the season
    /// leaderboard from row `top`; after End Of Season (`season_end`)
    /// Continue leads on instead of Back.
    /// The first entry on show and the chosen one.
    Rankings { board: Board, top: usize, at: usize, season_end: bool },
    /// Hire driver (`driver_leaderboard_purchase_driver`, the in-season
    /// Driver Rankings' button4, 0x546ED0): the drivers on show from row
    /// `top` that the button is live for, one row each ([I] the original
    /// presses it on the list's selected row).
    RankHire(usize),
    /// The question before a team mate is hired (`team_mates_hire_new`).
    MateHire(i32),
}

/// The leaderboard a Rankings page shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Board {
    Drivers,
    Teams,
}

/// Rows on show (`IBLeaderboardList visible_items=12`) and the row a found
/// entry lands on (`find_offset=6`) [D].
const RANK_ROWS: usize = 12;
const RANK_FIND_OFFSET: usize = 6;

/// The part of the livery a Team Branding row changes
/// (`livery_designer_main_menu_edit_*`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LiveryPart {
    Pattern,
    /// Base, primary, secondary colour.
    Colour(usize),
    Number,
}

/// The longest team name (AUTHORED: the original's keyboard limit was not
/// traced).
const TEAM_NAME_MAX: usize = 20;

/// One screen after an event: its title and lines.
#[derive(Clone, Debug, PartialEq)]
pub struct RewardPage {
    pub title: String,
    pub lines: Vec<String>,
    /// What the screen counts, for its sounds.
    pub reward: Reward,
    /// Also a page of the loading screen after the race.
    pub on_loading: bool,
}

#[derive(Clone, Debug, PartialEq)]
enum Action {
    /// Opens a page.
    Go(Page),
    /// Go To Race: `offers[i]` with an owned car, a driver offer, or a test
    /// drive.
    Enter(Entry),
    /// The career's first race.
    FirstRace,
    /// The answer to [`Page::OffRoadAsk`], then the first race.
    OffRoad(bool),
    /// The next value of an options row.
    Step(Choice),
    /// Buys a new car (Select Car: Buy New).
    BuyNew(i32),
    CycleRegion,
    CycleFee,
    CycleShare,
    /// Fire and Replace: the team mate search opens.
    OpenMateSearch,
    /// Its filters are set: search.
    FindMates,
    Hire(i32),
    /// Approaches a driver from the Driver Rankings
    /// ([`grid_tools::career::Career::leaderboard_hire`]).
    RankHire(i32),
    /// Places the offer in the designer slot (Replace,
    /// `sponsor_buttontext_replace`).
    PlaceSponsor(usize, i32),
    /// Swaps the two designer slots (`sponsor_buttontext_swap_confirm`).
    SwapSponsors(usize, usize),
    /// Empties the designer slot (Remove's confirm "yes").
    ClearSponsorSlot(usize),
    /// Buys `used[i]`.
    BuyUsed(usize),
    /// Lists the team's car `i` on eBay at the page's terms.
    ListCar(usize),
    /// Washes the team's car `i`.
    WashCar(usize),
    /// Sells the team's car `i` to the dealer.
    SellCar(usize),
    /// Races the team's cars of vehicle `.0` in livery `.1` (0: the team
    /// livery; otherwise a mod livery, docs/MODS.md section 5).
    CarLivery(i32, usize),
    NextRace,
    Abandon,
    /// The next reward screen, then GRID World.
    Continue,
    /// Ends the season (End Of Season's Continue), then Start Of Season.
    EndSeason,
    /// Skips Le Mans: the season ends.
    RefuseLeMans,
    /// Names the team.
    NameTeam(String),
    /// The next choice of a livery part (Select; Left/Right step it as the
    /// original's carousel does, `step_livery`).
    CycleLivery(LiveryPart),
    /// Randomise (`livery_buttontext_randomise`): every part at random.
    RandomiseLivery,
    /// Keeps the designed livery.
    PaintTeam(TeamLivery),
    /// The answer to the update question (update::answer), then the main menu.
    UpdateAnswer(bool),
    Quit,
}

impl Action {
    /// Left and Right step the row's value.
    fn steps(&self) -> bool {
        matches!(self, Action::CycleRegion | Action::CycleFee | Action::CycleShare | Action::CycleLivery(_) | Action::Step(_))
    }
}

#[derive(Resource)]
struct Screen {
    cat: Catalogue,
    career: Career,
    offers: Vec<Offer>,
    driver_offers: Vec<OfferRun>,
    current: Option<InProgress>,
    /// This screen loaded an unfinished save without an incoming race result.
    saved_unfinished: bool,
    page: Page,
    cursor: usize,
    /// The pane in front on a driver offer's page.
    offer_tab: usize,
    repeat: Repeat,
    showroom: car_pages::Showroom,
    /// Help was pressed; the guide's voice answers.
    help: bool,
    dir: PathBuf,
    message: String,
    labels: Labels,
    root: PathBuf,
    /// The team mate search's filters, and where its page is while it is open.
    mate_search: grid_tools::career::team_mates::Search,
    mate_desk: Option<team_mate::Desk>,
    /// The garage shows Sponsors and Team Branding itself, and where they are.
    designers: bool,
    bench: designers::Bench,
    /// The garage shows the car cards itself; the chosen button of Select
    /// Car's front card while they are out, and the card that was left.
    cards: bool,
    pill: Option<usize>,
    car_left: usize,
    /// The one model whose offers eBay shows then.
    used_model: Option<i32>,
    /// The eBay used cars on show (`Ebay::offers` of the shown models).
    used: Vec<grid_tools::career::ebay::UsedCar>,
    /// The 3D garage is there to play its scenes; set by [`Screen::play_scenes`].
    scenes: bool,
    /// The one that plays now.
    scene: Option<GarageScene>,
    /// The page on show stands on the way to GRID World: the founded team's
    /// first look, or the team mate page that opened by itself.
    on_way_in: bool,
    /// The last step on the eBay sale page: row, direction, time and how many
    /// before it without a pause.
    sale_run: Option<(Choice, bool, std::time::Instant, u32)>,
    /// Widget and popup sounds not yet played (`hud_sound::drain`).
    sounds: Vec<grid_tools::hud_audio::Cue>,
    /// The panels' own animation sounds.
    panel_sound: panel_sound::PanelSound,
    /// The liveries mods add to each car model (stem -> number and mod
    /// folder), as the event menu's Livery row offers them.
    extra_liveries: BTreeMap<String, Vec<(usize, String)>>,
    /// Driver Assists as the options page shows them.
    aids: crate::front_end::DriverAids,
    /// `[game] nationality`, which the catalogue's money follows, and
    /// whether lengths are in miles (`[osd] speed_units`).
    nationality: Option<&'static str>,
    imperial: bool,
    /// The test drive's layouts and the one chosen.
    test_layouts: Vec<options::TestLayout>,
    names: Names,
    /// What the last event brought, for the guide's comment on the Rewards pages.
    rewarded: Option<voice::Rewarded>,
    /// The loading screen has shown the reputation of `rewarded`.
    reputation_shown: bool,
    test_layout: usize,
    /// The player's name on the standings ([`crate::settings::Settings::player_label`]).
    player: String,
    /// The same on the line over the career pages: the original's own default.
    player_name: String,
    /// This career unlocks achievements ([`counts`]).
    counts: bool,
    /// Unlocked since they were last shown.
    unlocked: Vec<Achievement>,
}

impl Page {
    /// A `ScreenYesNo` popup over its page (overlay_on / overlay_off).
    fn popup(&self) -> bool {
        matches!(
            self,
            Page::LiveryUndo(_) | Page::SponsorNone(_) | Page::ConfirmSkipLeMans | Page::SellConfirm(_) | Page::SellEbayConfirm(..) | Page::SponsorClear(_) | Page::MateHire(_) | Page::ResumeEvent | Page::DiscardEvent | Page::UpdateAsk | Page::OffRoadAsk | Page::ExitAsk
        )
    }

    /// A question of the original with No before Yes, and Yes chosen
    /// (`ScreenYesNo`, `active_default`) [D].
    fn yes_no(&self) -> bool {
        self.saved_event_prompt()
            || matches!(self, Page::LiveryUndo(_) | Page::MateHire(_) | Page::SponsorClear(_) | Page::SellConfirm(_) | Page::SellEbayConfirm(..) | Page::ConfirmSkipLeMans)
    }

    /// A No/Yes popup over the main menu (zone 1 or GRID World's home).
    fn saved_event_prompt(&self) -> bool {
        matches!(self, Page::ResumeEvent | Page::DiscardEvent | Page::UpdateAsk | Page::OffRoadAsk | Page::ExitAsk)
    }
}

/// The regions of the Race Events page, in the original's header order
/// (`cpodium_region_header_*` [D]; Le Mans AUTHORED).
const EVENT_REGIONS: [(Region, &str); 5] = [
    (Region::Europe, "cpodium_region_header_eu"),
    (Region::UnitedStates, "cpodium_region_header_us"),
    (Region::Japan, "cpodium_region_header_jp"),
    (Region::International, "cpodium_region_header_int"),
    (Region::LeMans, ""),
];

impl Screen {
    fn new(cat: Catalogue, career: Career, dir: PathBuf, labels: Labels, root: PathBuf) -> Self {
        Self {
            cat,
            career,
            offers: Vec::new(),
            driver_offers: Vec::new(),
            current: None,
            saved_unfinished: false,
            page: Page::Home,
            cursor: 0,
            offer_tab: 0,
            repeat: Repeat::default(),
            showroom: Default::default(),
            help: false,
            dir,
            message: String::new(),
            labels,
            root,
            mate_search: team_mate::first_search(),
            mate_desk: None,
            designers: false,
            bench: designers::Bench::default(),
            cards: false,
            pill: None,
            car_left: 0,
            used_model: None,
            used: Vec::new(),
            scenes: false,
            scene: None,
            on_way_in: false,
            sale_run: None,
            sounds: Vec::new(),
            panel_sound: Default::default(),
            extra_liveries: BTreeMap::new(),
            aids: crate::front_end::DriverAids::new(Default::default()),
            nationality: None,
            imperial: false,
            test_layouts: Vec::new(),
            names: Names::default(),
            rewarded: None,
            reputation_shown: false,
            test_layout: 0,
            player: "You".into(),
            player_name: "Player One".into(),
            counts: false,
            unlocked: Vec::new(),
        }
    }

    /// A language string, or `fallback` when the language file lacks it.
    fn text(&self, key: &str, fallback: &str) -> String {
        let text = self.labels.get(key);
        if key.is_empty() || text == key { fallback.to_owned() } else { text.to_owned() }
    }

    fn region_name(&self, region: Region) -> String {
        let key = EVENT_REGIONS.iter().find(|(r, _)| *r == region).map_or("", |(_, k)| *k);
        let name = REGIONS.iter().find(|(r, _)| *r == region).map_or("?", |(_, n)| *n);
        self.text(key, name)
    }

    fn event_region(&self, event_id: i32) -> Option<Region> {
        let event = self.cat.event(event_id)?;
        self.cat.tier(event.tier_id).map(|t| t.region)
    }

    /// The page that lists the event.
    fn events_page(&self, event_id: i32) -> Page {
        match (self.event_region(event_id), self.cat.event(event_id)) {
            (Some(Region::Extra), Some(event)) => Page::ExtraEvents(event.tier_id),
            (Some(region), _) => Page::Events(region),
            _ => Page::Regions,
        }
    }

    fn tier_name(&self, tier_id: i32) -> String {
        self.cat
            .tier(tier_id)
            .map_or(format!("tier {tier_id}"), |t| self.text(&format!("db_{}", t.name), &t.name))
    }

    /// Whether the team owns a car of the model.
    fn owns(&self, stem: &str) -> bool {
        self.career
            .cars
            .iter()
            .any(|c| self.cat.vehicles.get(&c.vehicle_id).is_some_and(|v| v.stem == stem))
    }

    /// The event's `event_vehicle` row of the model, one on sale first.
    fn event_vehicle(&self, event_id: i32, stem: &str) -> Option<&grid_tools::career::data::Vehicle> {
        self.cat.event_vehicle(event_id, stem)
    }

    /// The page Back leads to (`None`: GRID World quits, the event page
    /// leaves the event in progress).
    fn parent(&self) -> Option<Page> {
        Some(match &self.page {
            // The season's team rankings lead back to the drivers' [M].
            Page::Rankings { board: Board::Teams, season_end: true, .. } => {
                self.rank_page(Board::Drivers, grid_tools::career::leaderboard::PLAYER, true)
            }
            Page::Home
            | Page::Event
            | Page::Rewards(..)
            | Page::SeasonEnd
            | Page::SeasonStart
            | Page::Rankings { season_end: true, .. }
            | Page::LeMans => return None,
            Page::Rankings { .. } => Page::Team,
            Page::RankHire(top) => Page::Rankings { board: Board::Drivers, top: *top, at: *top, season_end: false },
            Page::DriverOffers | Page::Events(Region::LeMans) if self.lemans_pending() => Page::LeMans,
            Page::DriverOffers if self.offers_first() => return None,
            Page::Regions | Page::DriverOffers | Page::Team | Page::Garage => Page::Home,
            Page::Events(_) | Page::ExtraEvents(_) => Page::Regions,
            Page::ConfirmSkipLeMans => Page::LeMans,
            Page::SellConfirm(i) | Page::SellEbay(i, _) => Page::Car(*i),
            Page::SellEbayConfirm(i, terms) => Page::SellEbay(*i, *terms),
            Page::ResumeEvent | Page::DiscardEvent | Page::UpdateAsk | Page::OffRoadAsk | Page::ExitAsk => Page::Home,
            // The founded team's first name and look lead on to GRID World.
            Page::Livery(_) | Page::TeamMate if self.on_way_in => Page::Home,
            Page::MateHire(_) => Page::TeamMate,
            Page::TeamName(_) | Page::Livery(_) => Page::Team,
            Page::Details(i) => match self.offers.get(*i).and_then(|o| self.event_region(o.event_id)) {
                Some(_) => self.offers.get(*i).map_or(Page::Regions, |o| self.events_page(o.event_id)),
                None => Page::Regions,
            },
            Page::Cars(i) => Page::Details(*i),
            Page::OfferDetails(_) => Page::DriverOffers,
            Page::Options(Entry::Event(i, _)) => Page::Cars(*i),
            Page::Options(Entry::Offer(i)) => Page::OfferDetails(*i),
            Page::Options(Entry::TestDrive(i)) | Page::TestTrack(i) => Page::Car(*i),
            Page::Aids(Entry::TestDrive(i)) => Page::TestTrack(*i),
            Page::Aids(entry) => Page::Options(entry.clone()),
            Page::TeamMate | Page::Sponsors => Page::Team,
            Page::SponsorSlot(_) => Page::Sponsors,
            Page::SponsorNone(_) => Page::Sponsors,
            // In the garage both are asked for beside the ring [D].
            Page::SponsorSwap(_) | Page::SponsorClear(_) if self.designers => Page::Sponsors,
            Page::SponsorSwap(i) | Page::SponsorClear(i) => Page::SponsorSlot(*i),
            Page::LiveryUndo(l) => Page::Livery(*l),
            Page::Car(_) => Page::Garage,
            Page::Ebay(Some(i)) => Page::Cars(*i),
            Page::Ebay(None) => Page::Garage,
        })
    }

    /// Whether Back leads from here to an earlier page: not over the screens
    /// after an event, whose only way is on.
    fn goes_back(&self) -> bool {
        match &self.page {
            Page::Home | Page::Event => true,
            Page::DriverOffers if self.offers_first() => true,
            // A new team must be named.
            Page::TeamName(_) if self.career.team_name.is_empty() => false,
            _ => self.parent().is_some(),
        }
    }

    /// The page in the menus' shared panel.
    fn sheet(&self) -> Sheet {
        let mut text = self.info();
        let notes = [self.help(), self.message.clone()].into_iter().filter(|n| !n.is_empty());
        // The menus' face has no underscore; the routes' file names do.
        for line in &mut text {
            *line = line.replace('_', " ");
        }
        let rows = self.actions();
        if self.page.popup() {
            text.extend(notes);
            let answers = rows.into_iter().map(|r| r.0);
            return Sheet::question(self.title(), text.join("\n"), answers, self.cursor, &self.labels);
        }
        let mut prompts = Vec::new();
        // The original's Driving Assists have no hint for changing a value.
        if let Some((_, action)) = rows.get(self.cursor).filter(|_| !matches!(self.page, Page::Aids(_))) {
            prompts.push(match action.steps() {
                true => Prompt::new(Key::Change, "Change"),
                false => Prompt::new(Key::Select, self.text("default_buttontext_select", "Select")),
            });
        }
        if self.goes_back() {
            prompts.push(Prompt::new(Key::Back, self.text("default_buttontext_back", "Back")));
        }
        if matches!(self.page, Page::Aids(_)) {
            prompts.push(Prompt::new(Key::Button3, self.text("default_buttontext_undo", "Undo")));
        }
        prompts.extend(self.help_prompt());
        if matches!(self.page, Page::Options(_)) {
            prompts.extend(self.view_prompt());
        }
        prompts.extend(self.film_prompt());
        Sheet {
            title: self.title(),
            body: text.join("\n"),
            help: notes.collect::<Vec<_>>().join("\n"),
            lines: rows
                .into_iter()
                .enumerate()
                .map(|(i, (row, action))| {
                    let row = row.replace('_', " ");
                    let (label, value) = row.split_once(": ").unwrap_or((&row, ""));
                    Line {
                        value: value.into(),
                        kind: if action.steps() { Kind::Choice } else { Kind::Button },
                        ..Line::button(label, i == self.cursor)
                    }
                })
                .collect(),
            prompts,
            wide: true,
            // Only My Team's buttons have a help text each.
            snug: self.page != Page::Team,
            // The carousel's pills stand below the page.
            top: matches!(self.page, Page::Livery(_)) && !crate::settings::diagnostics().livery_carousel_off,
            ..Sheet::default()
        }
    }

    /// The page's title (language strings where the original has them).
    fn title(&self) -> String {
        match &self.page {
            Page::Home => self.text("career_menu_screen_title", "GRID World"),
            Page::Regions => self.text("career_menu_choose_region_button_title", "Race Events"),
            Page::Events(r) => self.region_name(*r),
            Page::ExtraEvents(tier) => self.tier_name(*tier),
            Page::Details(i) => self.offers.get(*i).map_or_else(String::new, |o| o.label.clone()),
            Page::Cars(_) => self.text("vehicle_select_title", "Select Car"),
            Page::DriverOffers | Page::OfferDetails(_) => self.text("driver_offers_screen_title", "Driver Offers"),
            Page::Team => self.text("team_management_screen_title", "My Team"),
            Page::TeamMate => self.text("team_management_team_mates_button_title", "Team Mate"),
            Page::MateHire(driver) => self.hire_question(*driver).0,
            Page::Sponsors | Page::SponsorSlot(_) | Page::SponsorSwap(_) => {
                self.text("team_management_current_sponsors_button_title", "Sponsors")
            }
            Page::SponsorClear(_) => self.text("sponsor_empty_slot_confirm_title", "Remove Sponsor"),
            Page::SponsorNone(_) => self.text("sponsor_no_available_offers_title", "No More Sponsor Offers"),
            Page::LiveryUndo(_) => self.text("livery_designer_undo_confirm_title", "Are You Sure?"),
            Page::Garage | Page::Car(_) => self.text("career_menu_view_vehicles_button_title", "View Cars"),
            Page::Options(_) | Page::Aids(_) | Page::TestTrack(_) => self.options_title(&self.page),
            Page::Ebay(_) => self.text("buy_on_ebay_button_header", "Buy On eBay"),
            Page::Event => self
                .current
                .as_ref()
                .and_then(|e| self.cat.event(e.event_id))
                .map_or("Event".into(), |ev| event_name(&self.cat, &self.labels, ev)),
            Page::Rewards(pages, at) => pages.get(*at).map_or_else(String::new, |p| p.title.clone()),
            Page::SeasonEnd => self.text("season_end_info_title", "End Of Season"),
            Page::SeasonStart => self.text("season_start_info_title", "Start Of Season"),
            Page::LeMans => self.text("lemans_driver_offers_trackinfo_title", "Le Mans"),
            Page::ConfirmSkipLeMans => self.text("lemans_confirm_exit_title", "Skip Le Mans 24hr"),
            Page::SellConfirm(_) => self.text("are_you_sure", "Are you sure?"),
            Page::SellEbayConfirm(..) => self.text("ebay_sell_auction_begin_title", "Are you sure?"),
            Page::SellEbay(..) => self.text("sell_on_ebay_button_header", "Sell on eBay"),
            Page::ResumeEvent => self.text("confirm_load_saved_event_title", "Unfinished Event"),
            Page::DiscardEvent => self.text("confirm_discard_saved_event_title", "Retire from event?"),
            Page::UpdateAsk => "Updates".into(),
            Page::OffRoadAsk => "Your Past".into(),
            Page::ExitAsk => self.text("pc_exit_prompt_title", "Exit Game"),
            Page::TeamName(_) => self.text(self.name_key(true), "Team Name"),
            Page::Livery(_) => self.text("livery_designer_title", "Team Branding"),
            Page::Rankings { board: Board::Drivers, .. } => self.text("driver_leaderboard_title", "Driver Rankings"),
            Page::Rankings { board: Board::Teams, .. } => self.text("team_leaderboard_title", "Team Rankings"),
            Page::RankHire(_) => self.text("driver_leaderboard_purchase_driver", "Hire driver"),
        }
    }

    /// A leaderboard's entries in rank order.
    fn board(&self, board: Board) -> &[grid_tools::career::leaderboard::Entry] {
        let l = &self.career.leaderboards;
        match board {
            Board::Drivers => &l.drivers,
            Board::Teams => &l.teams,
        }
    }

    /// The Rankings page with entry `id` on the find row (the top when it
    /// is not on the board).
    fn rank_page(&self, board: Board, id: i32, season_end: bool) -> Page {
        let entries = self.board(board);
        let at = entries.iter().position(|e| e.id == id).unwrap_or(0);
        let top = at.saturating_sub(RANK_FIND_OFFSET).min(entries.len().saturating_sub(RANK_ROWS));
        Page::Rankings { board, top, at, season_end }
    }

    /// Moves the chosen entry of the garage's table by `by`, or to the entry
    /// `to`, and the list by `scroll` rows; the chosen one stays on show.
    fn rank_move(&mut self, by: i32, to: Option<usize>, scroll: i32) -> bool {
        let Page::Rankings { board, top, at, season_end } = self.page else { return false };
        let len = self.board(board).len();
        let Some(last) = len.checked_sub(1) else { return false };
        let slid = top.saturating_add_signed(scroll as isize).min(len.saturating_sub(RANK_ROWS));
        let at_now = to.unwrap_or(at).saturating_add_signed(by as isize).min(last);
        let at_now = if scroll == 0 { at_now } else { at_now.clamp(slid, (slid + RANK_ROWS - 1).min(last)) };
        let top_now = slid.min(at_now).max((at_now + 1).saturating_sub(RANK_ROWS));
        self.page = Page::Rankings { board, top: top_now, at: at_now, season_end };
        (top, at) != (top_now, at_now)
    }

    /// Whom the find button looks for: the player, and once he is chosen the
    /// team mate (`stringid`, `stringid1` of its hint [D]).
    fn rank_find(&self) -> Option<(i32, String)> {
        use grid_tools::career::leaderboard::PLAYER;
        let Page::Rankings { board, at, .. } = self.page else { return None };
        let entries = self.board(board);
        let mate = self.career.team_mate.as_ref().map(|t| t.driver_id)
            .filter(|id| board == Board::Drivers && entries.iter().any(|e| e.id == *id));
        let (key, fallback, id) = match (board, mate) {
            (Board::Teams, _) => ("team_leaderboard_goto_player", "Find my team", PLAYER),
            (_, Some(mate)) if entries.get(at).is_some_and(|e| e.id == PLAYER) => {
                ("driver_leaderboard_goto_team_mate", "Find my team mate", mate)
            }
            _ => ("driver_leaderboard_goto_player", "Find me", PLAYER),
        };
        entries.iter().any(|e| e.id == id).then(|| (id, self.text(key, fallback)))
    }

    /// The chosen driver, where the hire button is live.
    fn rank_hireable(&self) -> Option<i32> {
        use grid_tools::career::LeaderboardHire;
        let Page::Rankings { board: Board::Drivers, at, season_end: false, .. } = self.page else { return None };
        let id = self.board(Board::Drivers).get(at)?.id;
        (self.career.leaderboard_hire(&self.cat, id) != LeaderboardHire::Unavailable).then_some(id)
    }

    /// The garage's table of the open Rankings page.
    fn rank_table(&self) -> Option<crate::garage_menu::rankings::Table> {
        use crate::garage_menu::rankings::{Kind, Row, Table};
        use grid_tools::career::leaderboard::PLAYER;
        let Page::Rankings { board, top, at, season_end } = self.page else { return None };
        let entries = self.board(board);
        let events = self.career.season.len();
        let own_team = || {
            if self.career.team_name.is_empty() { self.default_team_name() } else { self.career.team_name.clone() }
        };
        let place = self.text("driver_leaderboard_table_position", "Pos");
        let team = self.text("driver_leaderboard_table_team", "Team");
        let row = |e: &grid_tools::career::leaderboard::Entry| match board {
            Board::Drivers => Row {
                position: (e.rank + 1).to_string(),
                name: match self.cat.drivers.get(&e.id) {
                    _ if e.id == PLAYER => self.player_name.clone(),
                    Some(d) => format!("{} {}", d.first_name, d.surname),
                    None => String::new(),
                },
                team: match self.cat.drivers.get(&e.id) {
                    _ if e.id == PLAYER => own_team(),
                    Some(d) => team_name(&self.cat, d.team_id, &self.labels),
                    None => String::new(),
                },
                value: thousands(i64::from(e.value)),
                // [M] The player without a nationality has the Earth.
                flag: Some(match self.names.flags.get(&e.id) {
                    _ if e.id == PLAYER => self.cat.player_flag.clone(),
                    flag => flag.cloned(),
                }.unwrap_or_else(|| "f_earth".into())),
                change: Some(e.change),
            },
            // [M] No places before the first event, and no mark of a change.
            Board::Teams => Row {
                position: if events == 0 { "-".into() } else { (e.rank + 1).to_string() },
                name: if e.id == PLAYER { own_team() } else { team_name(&self.cat, e.id, &self.labels) },
                value: self.cat.money(i64::from(e.value)),
                ..Row::default()
            },
        };
        Some(Table {
            kind: match board {
                Board::Drivers => Kind::Drivers,
                Board::Teams => Kind::Teams,
            },
            title: self.title(),
            caption: match board {
                Board::Drivers => self.text("driver_leaderboard_table_title2", "All Time Standings"),
                Board::Teams if season_end => self.text("table_title_end_of_season", "End of Season"),
                Board::Teams => self.after_events(),
            },
            headings: match board {
                Board::Drivers => Row {
                    position: place,
                    name: self.text("driver_leaderboard_table_name", "Driver"),
                    team,
                    value: self.text("driver_leaderboard_table_reputation", "Reputation"),
                    ..Row::default()
                },
                Board::Teams => Row {
                    position: place,
                    name: team,
                    value: self.text("team_leaderboard_table_earnings", "Earnings"),
                    ..Row::default()
                },
            },
            rows: entries.iter().skip(top).take(RANK_ROWS).map(row).collect(),
            top,
            total: entries.len(),
            chosen: at.saturating_sub(top),
        })
    }

    /// The page the garage shows with the original's own glyph.
    fn glyph_page(&self) -> Option<crate::garage_menu::pages::View> {
        let end = match self.page {
            Page::DriverOffers | Page::OfferDetails(_) => return self.offers_page(),
            Page::TeamMate | Page::MateHire(_) => return self.mate_page(),
            Page::Ebay(_) | Page::SellEbay(..) | Page::SellEbayConfirm(..) => return self.ebay_view(),
            Page::Options(_) | Page::Aids(_) => return self.options_view(),
            Page::SeasonEnd => true,
            Page::SeasonStart => false,
            _ => return None,
        };
        let mut texts = std::collections::HashMap::from([("wreath/season".to_owned(), format!("{:02}", self.career.season_number))]);
        if end {
            let t = self.career.season_totals();
            texts.insert("title".into(), self.text("season_end_info_title", "End Of Season"));
            for (item, key, fallback, value) in [
                ("stat_1", "eos_event_wins_header", "Event Wins:", t.event_wins.to_string()),
                ("stat_2", "eos_money_won_header", "Money Won:", self.cat.money(t.money)),
                ("stat_3", "eos_rep_earned_header", "Reputation Earned:", thousands(t.reputation)),
            ] {
                texts.insert(format!("{item}/header"), self.text(key, fallback));
                texts.insert(format!("{item}/content"), value);
            }
        } else {
            texts.insert("title".into(), self.text("season_start_info_title", "Start Of Season"));
        }
        Some(crate::garage_menu::pages::View {
            glyph: crate::garage_menu::pages::SEASON,
            page: u8::from(end),
            texts,
            ..Default::default()
        })
    }

    /// Driver Offers' boards; `None` without an offer the port can run.
    fn offers_page(&self) -> Option<crate::garage_menu::pages::View> {
        use crate::garage_menu::pages::{BOARDS, OFFER_CARS, OFFERS, View};
        if self.driver_offers.is_empty() {
            return None;
        }
        let settings = self.chosen_settings(self.career.race_options);
        let star = self.career.race_options.star_level;
        let open = match self.page {
            Page::OfferDetails(i) => Some(i),
            _ => None,
        };
        let chosen = open.unwrap_or(self.cursor);
        let mut view = View {
            glyph: OFFERS,
            choices: Some((&BOARDS, chosen)),
            open,
            tab: self.offer_tab,
            // The classes of Le Mans.
            hidden: vec!["class".to_owned()],
            ..View::default()
        };
        view.texts.insert("title".into(), self.text("driver_offers_screen_title", "Driver Offers"));
        for (i, board) in BOARDS.iter().enumerate() {
            let run = self.driver_offers.get(i);
            let Some((run, offer)) = run.and_then(|r| Some((r, self.cat.driver_offers.get(&r.offer_id)?))) else {
                view.hidden.push((*board).to_owned());
                continue;
            };
            let fee = self.cat.money(grid_tools::career::rules::appearance_fee(offer));
            for (item, text) in [
                ("header", team_name(&self.cat, offer.team_id, &self.labels)),
                ("subheader", self.names.car(&run.car)),
                ("details", self.text("driver_offers_summary_1", "Appearance Fee: [FEE]").replace("[FEE]", &fee)),
                ("details2", self.text("driver_offers_summary_2", "[OBJECTIVE]: [REWARD]")
                    .replace("[OBJECTIVE]", &objective_text(&self.cat, offer, &self.labels, star))
                    .replace("[REWARD]", &self.cat.money(offer.objective_money_bonus))),
                ("icon_rp/rp_points", thousands(grid_tools::career::rules::offer_reputation(&self.cat, offer, &settings))),
            ] {
                view.texts.insert(format!("{board}/pill/{item}"), text);
            }
            view.pictures.insert((*board).to_owned(), format!("{OFFER_CARS}{}", offer.livery));
            if i == chosen {
                self.offer_panes(&mut view, &run.car, offer);
            }
        }
        Some(view)
    }

    /// Takes the player's nationality and units from the options, which the
    /// player can change while this screen is up.
    fn follow(&mut self, options: &crate::pause_menu::Options) {
        self.imperial = options.mph;
        if self.nationality == options.nationality {
            return;
        }
        self.nationality = options.nationality;
        if !options.nationality.is_some_and(|name| self.cat.set_nationality(name)) {
            self.cat.clear_nationality();
        }
        crate::nationality::choose(options.nationality);
    }

    /// The panes of the chosen offer: its event and its car
    /// (`driver_offers_tracks`, `driver_offers_car_detail` [D]).
    fn offer_panes(
        &self,
        view: &mut crate::garage_menu::pages::View,
        car: &str,
        offer: &grid_tools::career::data::DriverOffer,
    ) {
        let mut text = |key: &str, text: String| {
            view.texts.insert(key.to_owned(), text);
        };
        let event = self.text("driver_offers_pane_title_event", "Event");
        let title = self.text("driver_offers_pane_title_car", "Car");
        text("pane_0/tab/tab_header", event.clone());
        text("pane_0/header", event);
        text("pane_1/tab/tab_header", title.clone());
        // The original heads the pane with the maker, over the model [O].
        let (header, subheader) = self.names.ratings.get(car).and_then(|card| card.names.clone())
            .unwrap_or_else(|| (title, self.names.car(car)));
        text("pane_1/header", header);
        text("pane_1/subheader", subheader);
        if let Some(event) = self.cat.event(offer.event_id) {
            let name = self.text(&format!("db_{}", event.name), &event.name);
            let line = self.names.disciplines.get(&event.discipline_id).map_or(name.clone(), |d| format!("{d} - {name}"));
            text("pane_0/subheader", line);
        }
        if let Some(track) = offer.races.first().and_then(|race| self.names.tracks.get(&race.track_model_id)) {
            text("pane_0/info/header", track.title.clone());
            text("pane_0/info/content", crate::nationality::length(track.kilometres, self.imperial, 2, |key, english| self.text(key, english)));
            view.pictures.insert("flag".to_owned(), format!("image_flag_{}", track.flag));
            view.pictures.insert("grid".to_owned(), crate::garage_menu::pages::ROUTE_GRID.to_owned());
            view.route = Some(track.route.clone());
        }
        let mut text = |key: String, text: String| {
            view.texts.insert(key, text);
        };
        let headers = [
            ("top_speed_rating_header", "Top Speed"),
            ("acceleration_rating_header", "Acceleration"),
            ("grip_rating_header", "Grip"),
            ("brakes_rating_header", "Brakes"),
            ("cornering_rating_header", "Cornering"),
            ("vehicle_grade_header", "Grade"),
        ];
        for (i, (id, fallback)) in headers.into_iter().enumerate() {
            text(format!("pane_1/stat_{}/header", i + 1), self.text(id, fallback));
        }
        if let Some(card) = self.names.ratings.get(car) {
            text("pane_1/stat_6/content".to_owned(), card.grade.clone());
            for (i, rating) in card.ratings.into_iter().enumerate() {
                view.dots.insert(format!("stat_{}", i + 1), rating);
            }
            view.pictures.insert("manufacturer_logo".to_owned(), format!("manufacturer_images_l_{}", card.maker));
        }
    }

    /// `After N Events`, the season's.
    fn after_events(&self) -> String {
        let events = self.career.season.len();
        let plural = if events == 1 { ("event_non_plural", "Event") } else { ("event_plural", "Events") };
        self.text("driver_leaderboard_table_title1", "After [EVENT_COUNT] [EVENT_PLURAL]")
            .replace("[EVENT_COUNT]", &events.to_string())
            .replace("[EVENT_PLURAL]", &self.text(plural.0, plural.1))
    }

    /// Hire driver on a Driver Rankings row (0x546ED0 input) [V]: the
    /// approach is turned down (`leaderboards_driver_not_hireable`, one of
    /// three lines), fails for money (`leaderboards_hire_funds_error`, [I]
    /// the team mate screen's Insufficient Funds strings) or hires him;
    /// the team mate page shows the driver, and hires after its question.
    fn rank_hire(&mut self, driver: i32) -> Result<bool, String> {
        use grid_tools::career::LeaderboardHire;
        let outcome = self.career.leaderboard_hire(&self.cat, driver);
        log_line!("drive_career version=1 event=leaderboard_hire driver={driver} outcome={outcome:?}");
        let name = self.driver_name(driver);
        match outcome {
            LeaderboardHire::Unavailable => {}
            LeaderboardHire::Rejected => {
                // AUTHORED: a clock seed (the port does not keep the
                // career's generator, +0xA0).
                let seed = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(1, |d| d.subsec_nanos());
                let line =
                    self.career.rejection_line(&self.cat, |lo, hi| grid_tools::series::Mt::new(seed).range(lo, hi));
                let fallback = [
                    "",
                    "[NAME] feels joining your team would be a step down.",
                    "[NAME] doesn't want to join a less successful team in his home region.",
                    "[NAME] prefers to continue racing at a higher licence level in his home region.",
                ];
                let text = self.text(
                    &format!("leaderboards_driver_not_hireable_subtitle{line}"),
                    fallback[(line as usize).min(3)],
                );
                self.message = format!(
                    "{} {}",
                    self.text("leaderboards_driver_not_hireable_title", "Approach Rejected!"),
                    text.replace("[NAME]", &name).trim_end()
                );
            }
            LeaderboardHire::InsufficientFunds => {
                self.message = format!(
                    "{}: {}",
                    self.text("team_mate_hire_insufficient_funds_title", "Insufficient Funds"),
                    self.text(
                        "team_mate_hire_insufficient_funds_subtitle",
                        "You do not have enough money to hire the selected teammate"
                    )
                );
            }
            LeaderboardHire::Hire => {
                self.show_applicant(driver);
                self.page = Page::TeamMate;
            }
        }
        Ok(false)
    }

    /// The Hire driver picks: the drivers on show from row `top` the button
    /// is live for (not the player, not the team mate, a team mate slot
    /// open), whatever the approach's outcome.
    fn rank_hire_rows(&self, top: usize) -> Vec<(String, Action)> {
        use grid_tools::career::LeaderboardHire;
        self.board(Board::Drivers)
            .iter()
            .skip(top)
            .take(RANK_ROWS)
            .filter(|e| self.career.leaderboard_hire(&self.cat, e.id) != LeaderboardHire::Unavailable)
            .map(|e| (self.rank_line(Board::Drivers, e), Action::RankHire(e.id)))
            .collect()
    }

    /// A Rankings row: the place, the driver and team or the team, the
    /// reputation or earnings and the change since the last update [I].
    fn rank_line(&self, board: Board, e: &grid_tools::career::leaderboard::Entry) -> String {
        use grid_tools::career::leaderboard::PLAYER;
        let own_team = || {
            if self.career.team_name.is_empty() { self.default_team_name() } else { self.career.team_name.clone() }
        };
        let name = match (board, e.id) {
            (Board::Drivers, PLAYER) => {
                format!("You - {}", if self.career.team_founded { own_team() } else { "-".into() })
            }
            (Board::Drivers, id) => match self.cat.drivers.get(&id) {
                Some(d) => format!("{} {} - {}", d.first_name, d.surname, team_name(&self.cat, d.team_id, &self.labels)),
                None => format!("driver {id}"),
            },
            (Board::Teams, PLAYER) => own_team(),
            (Board::Teams, id) => team_name(&self.cat, id, &self.labels),
        };
        let value = match board {
            Board::Drivers => format!("{} pts", thousands(i64::from(e.value))),
            Board::Teams => self.cat.money(i64::from(e.value)),
        };
        let change = match e.change {
            0 => String::new(),
            c => format!(" ({c:+})"),
        };
        let mark = if e.id == PLAYER { ">" } else { " " };
        format!("{mark}{:>4}. {name} - {value}{change}", e.rank + 1)
    }

    fn lemans_pending(&self) -> bool {
        self.career.season_state() == SeasonState::LeMansPending
    }

    /// The team name keyboard's strings: enter (no name yet) or edit.
    fn name_key(&self, title: bool) -> &'static str {
        match (self.career.team_name.is_empty(), title) {
            (true, true) => "keyboard_title_enter_team_name_pc_title",
            (true, false) => "keyboard_title_enter_team_name_pc_subtitle",
            (false, true) => "keyboard_title_edit_team_name_pc_title",
            (false, false) => "keyboard_title_edit_team_name_pc_subtitle",
        }
    }

    /// What beginning the career does: the first race, or a question before it.
    fn begin(&self) -> Action {
        let asks = self.cat.extras && self.career.off_road == grid_tools::career::OffRoad::Unasked;
        if asks { Action::Go(Page::OffRoadAsk) } else { Action::FirstRace }
    }

    /// Whether the career opens on Driver Offers in place of GRID World:
    /// after the first race, until the team exists [V 27 December 2026].
    /// Back leads from there to the main menu.
    fn offers_first(&self) -> bool {
        self.career.first_race_done && !self.career.team_founded
    }

    /// Whether the page is the one the career opens on.
    fn on_front(&self) -> bool {
        self.page == Page::Home || self.page == Page::DriverOffers && self.offers_first()
    }

    /// Where a walk to GRID World lands: Driver Offers until the team
    /// exists, the team name keyboard once it is founded without a name, the
    /// team mate page once after the first Pro licence, End Of Season once
    /// the season has ended (no event in progress), else
    /// GRID World.
    fn landing(&self, page: Page) -> Page {
        if page != Page::Home {
            page
        } else if self.offers_first() {
            Page::DriverOffers
        } else if self.current.is_some() {
            page
        } else if self.career.team_founded && self.career.team_name.is_empty() {
            Page::TeamName(String::new())
        } else if self.career.team_mate_due(&self.cat) {
            Page::TeamMate
        } else if self.career.season_state() == SeasonState::Ended {
            Page::SeasonEnd
        } else {
            Page::Home
        }
    }

    /// The scene the garage plays before the page on show. They stand on the
    /// way into the career: before the page it opens on, and between the name
    /// and the look of the founded team.
    fn next_scene(&self, zone: u8) -> Option<GarageScene> {
        let way_in = zone == 2
            && match self.page {
                Page::DriverOffers => self.offers_first(),
                Page::Livery(_) | Page::TeamMate => self.on_way_in,
                Page::TeamName(_) | Page::SeasonEnd | Page::Home => true,
                _ => false,
            };
        let due = way_in.then(|| self.career.due_scene(&self.cat)).flatten();
        due.filter(|&scene| match self.page {
            Page::Livery(_) => scene == GarageScene::NewCar,
            // The second garage leads on to its team mate; the podium waits.
            Page::TeamMate => scene.licence().is_none(),
            _ => true,
        })
    }

    /// Whether the page on show waits for the garage's scenes.
    fn behind_scene(&self, camera: Option<&crate::garage_world::GarageCamera>) -> bool {
        self.scene.is_some() || self.showroom.viewing || camera.is_some_and(|c| self.next_scene(c.zone()).is_some())
    }

    /// Starts the scene that is due and ends the one that has played; true
    /// while one runs.
    fn play_scenes(&mut self, camera: &mut crate::garage_world::GarageCamera) -> bool {
        self.scenes = true;
        if self.scene.is_some() && camera.presenting() {
            return true;
        }
        if let Some(scene) = self.scene.take() {
            self.career.scene_shown(scene);
            if let Err(error) = self.save() {
                warn!("career: {error}");
            }
            // What stands behind it is a frame away.
            return true;
        }
        let Some(scene) = self.next_scene(camera.zone()) else { return false };
        let shows = match scene.licence().and_then(|(region, rank)| box_name(region, rank)) {
            Some(glyph) => camera.present_box(&glyph, scene.animation()),
            None => camera.present(scene.animation()),
        };
        if shows {
            log_line!("drive_career version=1 event=garage_scene scene={}", scene.flag());
            self.scene = Some(scene);
            true
        } else {
            self.career.scene_shown(scene);
            false
        }
    }

    /// The podium's boxes that wait for their scene, and its animation.
    fn podium_scenes(&self) -> Vec<(String, &'static str)> {
        let mut career = self.career.clone();
        let mut all = Vec::new();
        while let Some(scene) = career.due_scene(&self.cat) {
            career.scene_shown(scene);
            all.extend(scene.licence().and_then(|(region, rank)| Some((box_name(region, rank)?, scene.animation()))));
        }
        all
    }

    /// Notes that the way to GRID World has led over the team mate page.
    fn present_team_mates(&mut self) -> Result<(), String> {
        if !matches!(self.page, Page::TeamMate | Page::MateHire(_)) {
            self.mate_desk = None;
        }
        if !matches!(self.page, Page::TeamMate | Page::MateHire(_) | Page::Livery(_) | Page::LiveryUndo(_)) {
            self.on_way_in = false;
        } else if self.page == Page::TeamMate && self.career.team_mate_due(&self.cat) {
            self.on_way_in = true;
            // The scene in front of the page notes itself at its end.
            if !self.scenes {
                self.career.scene_shown(GarageScene::SecondGarage);
                return self.save();
            }
        }
        Ok(())
    }

    /// The team's name, or the one it starts with.
    fn team_title(&self) -> String {
        if self.career.team_name.is_empty() { self.default_team_name() } else { self.career.team_name.clone() }
    }

    /// The default team name (`default_player_team_name`).
    fn default_team_name(&self) -> String {
        self.text("default_player_team_name", "My Team")
    }

    /// The livery the designer opens with: the team's, else a new
    /// profile's.
    fn livery_draft(&self) -> Option<TeamLivery> {
        self.career.team_livery.or_else(|| self.cat.start_livery())
    }

    /// The livery being designed, or the one to be.
    fn livery_on_show(&self) -> Option<TeamLivery> {
        match self.page {
            Page::Livery(l) | Page::LiveryUndo(l) => Some(l),
            _ => self.livery_draft(),
        }
    }

    /// A Team Branding row: the part's header and its choice.
    fn livery_row(&self, l: &TeamLivery, part: LiveryPart) -> String {
        let choices = &self.cat.livery_choices;
        let of = |at: Option<usize>, n: usize| at.map_or("?".to_owned(), |i| format!("{} of {n}", i + 1));
        match part {
            LiveryPart::Pattern => {
                let at = choices.patterns.iter().position(|p| p.0 == l.pattern);
                format!(
                    "{}: {}",
                    self.text("livery_designer_patterns_subheader", "Pattern"),
                    of(at, choices.patterns.len())
                )
            }
            LiveryPart::Colour(c) => {
                let key = [
                    "livery_designer_primary_colour_subheader",
                    "livery_designer_secondary_colour_subheader",
                    "livery_designer_tertiary_colour_subheader",
                ][c];
                let fallback = ["Base Colour", "Primary Colour", "Secondary Colour"][c];
                let at = choices.colours.iter().position(|x| x.0 == l.colours[c]);
                format!("{}: {}", self.text(key, fallback), of(at, choices.colours.len()))
            }
            LiveryPart::Number => {
                let at = choices.numbers.iter().position(|n| n.0 == l.number);
                format!(
                    "{}: {}",
                    self.text("livery_designer_numbers_subheader", "Number"),
                    at.map_or("?", |i| choices.numbers[i].1.as_str())
                )
            }
        }
    }

    /// A season's figures (`eos_*_header`).
    fn totals_lines(&self, t: SeasonTotals) -> Vec<String> {
        vec![
            format!("{} {}", self.text("eos_event_wins_header", "Event Wins:"), t.event_wins),
            format!("{} {}", self.text("eos_money_won_header", "Money Won:"), self.cat.money(t.money)),
            format!(
                "{} {} pts",
                self.text("eos_rep_earned_header", "Reputation Earned:"),
                thousands(t.reputation)
            ),
        ]
    }

    /// The selected row's help line (the buttons' `_subtitle` strings).
    fn help(&self) -> String {
        match &self.page {
            Page::Ebay(_) => {
                return self.used.get(self.cursor).map_or_else(String::new, |u| self.used_history(u));
            }
            Page::Events(_) => {
                return match self.actions().get(self.cursor) {
                    Some((_, Action::Go(Page::Details(i)))) => format!(
                        "{} races; the money is for first place.",
                        self.offers.get(*i).map_or(0, |o| o.races.len())
                    ),
                    _ => String::new(),
                };
            }
            Page::DriverOffers => {
                return self.driver_offers.get(self.cursor).map_or_else(String::new, |o| {
                    let (_, objective) = o.label.split_once(" - ").unwrap_or_default();
                    format!("{objective}. Car: {}.", self.names.car(&o.car))
                });
            }
            Page::Options(_) | Page::Aids(_) => return self.options_help(),
            _ => {}
        }
        let key = match (&self.page, self.cursor) {
            (Page::Home, 0) => "career_menu_choose_region_button_subtitle",
            (Page::Home, 1) => "career_menu_driver_offers_button_subtitle",
            (Page::Home, 2) => "career_menu_team_management_button_subtitle",
            (Page::Home, 3) => "career_menu_view_vehicles_button_subtitle",
            // No team yet: no buttons to explain.
            (Page::Team, _) if self.actions().is_empty() => return String::new(),
            (Page::Team, 0) => "team_management_team_mates_button_subtitle",
            (Page::Team, 1) => "team_management_current_sponsors_button_subtitle",
            (Page::Team, 2) => "team_management_team_name_button_subtitle",
            (Page::Team, 3) => "team_management_design_livery_button_subtitle",
            (Page::LeMans, 2) | (Page::ConfirmSkipLeMans, _) => "lemans_confirm_exit_subtitle",
            (Page::SellConfirm(_), _) => "sell_vehicle_confirm_subtitle",
            (Page::SellEbayConfirm(..), _) => "ebay_sell_auction_begin_subtitle",
            (Page::SponsorClear(_), _) => "sponsor_empty_slot_confirm_subtitle",
            (Page::SponsorNone(_), _) => "sponsor_no_available_offers_subtitle",
            (Page::LiveryUndo(_), _) => "livery_designer_undo_confirm_subtitle",
            (Page::TeamName(_), _) => self.name_key(false),
            _ => return String::new(),
        };
        let text = self.text(key, "");
        match &self.page {
            Page::SellConfirm(i) => text.replace("[VALUE]", &self.cat.money(self.sale_value(*i))),
            _ => text,
        }
    }

    /// What selling the car `i` of the team brings.
    fn sale_value(&self, i: usize) -> i64 {
        let car = self.career.cars.get(i).and_then(|car| self.cat.vehicles.get(&car.vehicle_id));
        car.map_or(0, |v| v.sale_price)
    }

    /// The garage's 3D words stand for this page: GRID World, and My Team
    /// once there is one.
    fn garage_words(&self) -> bool {
        match self.page {
            Page::Home => true,
            Page::Team => self.career.team_founded,
            _ => false,
        }
    }

    /// Whether the garage is seen through the pages' own camera: the
    /// original's words stand before the zone's camera, its tables and value
    /// pages before `zone_NN_sub` (`persistentdatacommon.xml`, `camera` [D]).
    /// `None` leaves it as it is (a question over a page).
    fn turns(&self, zone: u8, options: bool) -> Option<bool> {
        match zone {
            OPTIONS_ZONE => Some(options),
            2 if self.page.popup() => None,
            2 => Some(!self.garage_words() && !matches!(self.page, Page::TeamName(_))),
            crate::career_cards::ZONE if self.page.popup() => None,
            crate::career_cards::ZONE => Some(self.cars_zone()),
            _ => Some(false),
        }
    }

    /// A page of values that stands in the cars' zone.
    fn cars_zone(&self) -> bool {
        self.ebay_page() || self.option_cars()
    }

    /// What a button of My Team opens (`team_management` [D]).
    fn team_action(&self, link: &str) -> Option<Action> {
        let me = grid_tools::career::leaderboard::PLAYER;
        Some(Action::Go(match link {
            "team_name" => Page::TeamName(self.career.team_name.clone()),
            "team_branding" => Page::Livery(self.livery_draft()?),
            "team_mates" => Page::TeamMate,
            "sponsors" => Page::Sponsors,
            "tleaderboard" => self.rank_page(Board::Teams, me, false),
            "dleaderboard" => self.rank_page(Board::Drivers, me, false),
            _ => return None,
        }))
    }

    fn home_action(&self, link: &str) -> Option<Action> {
        let pending = self.lemans_pending();
        Some(Action::Go(match link {
            "event_mode" if self.current.is_some() => Page::Event,
            "event_mode" if pending => Page::LeMans,
            "event_mode" => Page::Regions,
            "driver_offers" if pending => Page::LeMans,
            "driver_offers" => Page::DriverOffers,
            "team_management" => Page::Team,
            "view_vehicles" => Page::Garage,
            _ => return None,
        }))
    }

    fn actions(&self) -> Vec<(String, Action)> {
        let mut rows: Vec<(String, Action)> = Vec::new();
        // While Le Mans is pending, Race Events and Driver Offers open the
        // Le Mans choice (AUTHORED: the original's route to `lemans_select`
        // from GRID World was not traced).
        let pending = self.lemans_pending();
        match &self.page {
            Page::Home if !self.career.first_race_done => {
                rows.push((self.text("main_menu_career_button_subtitle_race", "Begin your career"), self.begin()));
                rows.push((self.text("career_menu_buttontext_back", "Main Menu"), Action::Quit));
                return rows;
            }
            Page::Home => {
                rows.push((
                    format!(
                        "{} ({} open)",
                        self.text("career_menu_choose_region_button_title", "Race Events"),
                        self.offers.len()
                    ),
                    Action::Go(if pending { Page::LeMans } else { Page::Regions }),
                ));
                rows.push((
                    format!(
                        "{} ({})",
                        self.text("career_menu_driver_offers_button_title", "Driver Offers"),
                        self.driver_offers.len()
                    ),
                    Action::Go(if pending { Page::LeMans } else { Page::DriverOffers }),
                ));
                rows.push((self.text("career_menu_team_management_button_title", "My Team"), Action::Go(Page::Team)));
                rows.push((
                    format!(
                        "{} ({})",
                        self.text("career_menu_view_vehicles_button_title", "View Cars"),
                        self.career.cars.len()
                    ),
                    Action::Go(Page::Garage),
                ));
                if self.current.is_some() {
                    rows.push(("Event in progress".into(), Action::Go(Page::Event)));
                }
                rows.push((self.text("career_menu_buttontext_back", "Main Menu"), Action::Quit));
                return rows;
            }
            Page::Regions => {
                for (region, _) in EVENT_REGIONS {
                    let n = self
                        .offers
                        .iter()
                        .filter(|o| self.event_region(o.event_id) == Some(region))
                        .count();
                    rows.push((format!("{} ({n} open)", self.region_name(region)), Action::Go(Page::Events(region))));
                }
                // AUTHORED: the extra content's championships, by pack.
                for tier in self.cat.tiers.iter().filter(|t| t.region == Region::Extra) {
                    let of_tier = |o: &&Offer| self.cat.event(o.event_id).is_some_and(|e| e.tier_id == tier.id);
                    let n = self.offers.iter().filter(of_tier).count();
                    if n > 0 {
                        rows.push((format!("{} ({n} open)", self.tier_name(tier.id)), Action::Go(Page::ExtraEvents(tier.id))));
                    }
                }
            }
            Page::ExtraEvents(tier) => {
                for (i, o) in self.offers.iter().enumerate() {
                    if let Some(e) = self.cat.event(o.event_id).filter(|e| e.tier_id == *tier) {
                        let races = if o.races.len() == 1 { "race" } else { "races" };
                        rows.push((
                            format!("{}: {} {races} - {}", o.label, o.races.len(), self.cat.money(e.prize_money_for_first)),
                            Action::Go(Page::Details(i)),
                        ));
                    }
                }
            }
            Page::Events(region) => {
                let mut list: Vec<(i32, i32, usize)> = self
                    .offers
                    .iter()
                    .enumerate()
                    .filter_map(|(i, o)| {
                        let event = self.cat.event(o.event_id)?;
                        let tier = self.cat.tier(event.tier_id)?;
                        (tier.region == *region).then_some((tier.order_index, event.order_index, i))
                    })
                    .collect();
                list.sort();
                for (_, _, i) in list.into_iter().take(ROWS - 1) {
                    let o = &self.offers[i];
                    let e = &self.cat.events[&o.event_id];
                    rows.push((
                        format!("{}: {} - {}", o.label, self.tier_name(e.tier_id), self.cat.money(e.prize_money_for_first)),
                        Action::Go(Page::Details(i)),
                    ));
                }
            }
            Page::Details(i) => {
                if self.offers.get(*i).is_some() {
                    rows.push((self.text("vehicle_select_title", "Select Car"), Action::Go(Page::Cars(*i))));
                }
            }
            Page::Cars(i) => {
                if let Some(o) = self.offers.get(*i) {
                    for stem in &o.field_cars {
                        if self.owns(stem) {
                            rows.push((format!("{} (in your garage)", self.names.car(stem)), Action::Go(Page::Options(Entry::Event(*i, stem.clone())))));
                        } else if let Some(v) = self.event_vehicle(o.event_id, stem).filter(|v| v.purchasable) {
                            rows.push((
                                format!(
                                    "{}: {} - {}",
                                    self.text("buy_new_button_header", "Buy New"),
                                    self.names.car(stem),
                                    self.cat.money(v.purchase_price)
                                ),
                                Action::BuyNew(v.id),
                            ));
                        }
                    }
                    rows.push((self.text("buy_on_ebay_button_header", "Buy On eBay"), Action::Go(Page::Ebay(Some(*i)))));
                }
            }
            Page::DriverOffers => {
                for (i, o) in self.driver_offers.iter().enumerate().take(ROWS - 1) {
                    let (name, _) = o.label.split_once(" - ").unwrap_or((&o.label, ""));
                    rows.push((name.to_owned(), Action::Go(Page::OfferDetails(i))));
                }
                if self.offers_first() {
                    if self.current.is_some() {
                        rows.push(("Event in progress".into(), Action::Go(Page::Event)));
                    }
                    rows.push((self.text("career_menu_buttontext_back", "Main Menu"), Action::Quit));
                }
            }
            Page::OfferDetails(i) => {
                if self.driver_offers.get(*i).is_some() {
                    rows.push(("Accept the offer".into(), Action::Go(Page::Options(Entry::Offer(*i)))));
                }
            }
            Page::Team => {
                if self.career.team_founded {
                    let mate = self
                        .career
                        .team_mate
                        .as_ref()
                        .map_or("none".to_owned(), |t| self.driver_name(t.driver_id));
                    rows.push((
                        format!("{}: {mate}", self.text("team_management_team_mates_button_title", "Team Mate")),
                        Action::Go(Page::TeamMate),
                    ));
                    rows.push((
                        format!(
                            "{}: {} received, {} placed",
                            self.text("team_management_current_sponsors_button_title", "Sponsors"),
                            self.career.sponsor_offers.len(),
                            self.career.major_sponsor.iter().count()
                                + self.career.minor_sponsors.iter().flatten().count()
                        ),
                        Action::Go(Page::Sponsors),
                    ));
                    rows.push((
                        format!(
                            "{}: {}",
                            self.text("team_management_team_name_button_title", "Change Name"),
                            self.career.team_name
                        ),
                        Action::Go(Page::TeamName(self.career.team_name.clone())),
                    ));
                    if let Some(l) = self.livery_draft() {
                        rows.push((
                            self.text("team_management_design_livery_button_title", "Branding"),
                            Action::Go(Page::Livery(l)),
                        ));
                    }
                    for (board, key, fallback) in [
                        (Board::Teams, "team_leaderboard_title", "Team Rankings"),
                        (Board::Drivers, "driver_leaderboard_title", "Driver Rankings"),
                    ] {
                        let p = self.rank_page(board, grid_tools::career::leaderboard::PLAYER, false);
                        rows.push((self.text(key, fallback), Action::Go(p)));
                    }
                }
            }
            Page::TeamMate => rows.extend(self.mate_rows()),
            Page::MateHire(driver) => {
                rows.push((self.text("no", "No"), Action::Go(Page::TeamMate)));
                rows.push((self.text("yes", "Yes"), Action::Hire(*driver)));
                return rows;
            }
            Page::Sponsors => {
                for slot in 0..grid_tools::career::state::SPONSOR_SLOTS {
                    rows.push((self.slot_row(slot), Action::Go(Page::SponsorSlot(slot))));
                }
            }
            Page::SponsorSlot(slot) => {
                let replace = self.text("sponsor_buttontext_replace", "Replace");
                for o in self.career.available_sponsors(&self.cat).into_iter().take(ROWS - 3) {
                    rows.push((format!("{replace}: {}", self.sponsor_row(o)), Action::PlaceSponsor(*slot, o)));
                }
                // Remove and Swap act on a filled slot only (0x5093B0, 0x509420).
                if self.career.slot_sponsor(*slot).is_some() {
                    rows.push((self.text("sponsor_buttontext_remove", "Remove"), Action::Go(Page::SponsorClear(*slot))));
                    rows.push((self.text("sponsor_buttontext_swap", "Swap"), Action::Go(Page::SponsorSwap(*slot))));
                }
            }
            Page::SponsorSwap(from) => {
                for to in (0..grid_tools::career::state::SPONSOR_SLOTS).filter(|t| t != from) {
                    rows.push((self.slot_row(to), Action::SwapSponsors(*from, to)));
                }
            }
            Page::SponsorClear(slot) => {
                let no = self.parent().unwrap_or(Page::SponsorSlot(*slot));
                rows.push((self.text("no", "No"), Action::Go(no)));
                rows.push((self.text("yes", "Yes"), Action::ClearSponsorSlot(*slot)));
                return rows;
            }
            Page::SponsorNone(_) => {
                rows.push((self.text("ok", "OK"), Action::Go(Page::Sponsors)));
                return rows;
            }
            Page::LiveryUndo(l) => {
                rows.push((self.text("no", "No"), Action::Go(Page::Livery(*l))));
                rows.push((self.text("yes", "Yes"), Action::Go(Page::Livery(self.undone_livery(*l)))));
                return rows;
            }
            Page::Options(entry) => rows.extend(self.options_rows(entry)),
            Page::Aids(_) => rows.extend(self.aid_rows()),
            Page::TestTrack(car) => rows.extend(self.test_rows(*car)),
            Page::Garage => {
                for (i, c) in self.career.cars.iter().enumerate().take(ROWS - 2) {
                    rows.push((self.garage_row(c), Action::Go(Page::Car(i))));
                }
                rows.push((self.text("buy_on_ebay_button_header", "Buy On eBay"), Action::Go(Page::Ebay(None))));
            }
            Page::Car(i) => rows.extend(self.car_rows(*i)),
            Page::Ebay(_) => {
                for (i, u) in self.used.iter().enumerate().take(ROWS - 1) {
                    rows.push((self.used_row(u), Action::BuyUsed(i)));
                }
            }
            Page::Event => {
                let e = self.current.as_ref();
                if let Some((n, next)) = e.and_then(|e| e.next().map(|r| (e.results.len() + 1, r))) {
                    rows.push((
                        format!(
                            "Race {n}: {} ({} laps, grid {})",
                            self.names.route(&next.route),
                            next.laps,
                            next.slot + 1
                        ),
                        Action::NextRace,
                    ));
                }
                rows.push(("Abandon event".into(), Action::Abandon));
                rows.push((self.text("career_menu_screen_title", "GRID World"), Action::Go(Page::Home)));
                return rows;
            }
            Page::Rewards(..) => return vec![("Continue".into(), Action::Continue)],
            Page::SeasonEnd => {
                let p = self.rank_page(Board::Drivers, grid_tools::career::leaderboard::PLAYER, true);
                return vec![("Continue".into(), Action::Go(p))];
            }
            Page::Rankings { board, top, season_end, .. } => {
                use grid_tools::career::leaderboard::PLAYER;
                let (board, top, season_end) = (*board, *top, *season_end);
                if season_end {
                    let next = match board {
                        Board::Drivers => Action::Go(self.rank_page(Board::Teams, PLAYER, true)),
                        Board::Teams => Action::EndSeason,
                    };
                    rows.push(("Continue".into(), next));
                }
                let mate = self.career.team_mate.as_ref().map(|t| t.driver_id);
                let finds = match board {
                    Board::Drivers => vec![
                        ("driver_leaderboard_goto_player", "Find me", Some(PLAYER)),
                        ("driver_leaderboard_goto_team_mate", "Find my team mate", mate),
                    ],
                    Board::Teams => vec![("team_leaderboard_goto_player", "Find my team", Some(PLAYER))],
                };
                for (key, fallback, id) in finds {
                    if let Some(id) = id
                        && self.board(board).iter().any(|e| e.id == id)
                    {
                        rows.push((self.text(key, fallback), Action::Go(self.rank_page(board, id, season_end))));
                    }
                }
                // Paging stands in for the list's scrolling (AUTHORED).
                let len = self.board(board).len();
                if top > 0 {
                    let top = top.saturating_sub(RANK_ROWS);
                    rows.push(("Previous".into(), Action::Go(Page::Rankings { board, top, at: top, season_end })));
                }
                if top + RANK_ROWS < len {
                    let top = (top + RANK_ROWS).min(len.saturating_sub(RANK_ROWS));
                    rows.push(("Next".into(), Action::Go(Page::Rankings { board, top, at: top, season_end })));
                }
                if season_end {
                    return rows;
                }
                // Hire driver: in-season driver board only, greyed (left
                // out) while no driver on show can be approached.
                if board == Board::Drivers && !self.rank_hire_rows(top).is_empty() {
                    rows.push((
                        self.text("driver_leaderboard_purchase_driver", "Hire driver"),
                        Action::Go(Page::RankHire(top)),
                    ));
                }
            }
            Page::RankHire(top) => rows.extend(self.rank_hire_rows(*top)),
            Page::SeasonStart => return vec![("Continue".into(), Action::Go(Page::Home))],
            Page::LeMans => {
                rows.push((
                    format!(
                        "{} ({})",
                        self.text("lemans_select_driver_offers", "Driver Offers"),
                        self.driver_offers.len()
                    ),
                    Action::Go(Page::DriverOffers),
                ));
                rows.push((
                    format!("{} ({} open)", self.text("lemans_select_team_entry", "Team Entry"), self.offers.len()),
                    Action::Go(Page::Events(Region::LeMans)),
                ));
                rows.push((self.text("lemans_select_reject", "Skip Le Mans 24hr"), Action::Go(Page::ConfirmSkipLeMans)));
                rows.push((self.text("career_menu_screen_title", "GRID World"), Action::Go(Page::Home)));
                return rows;
            }
            Page::SellConfirm(i) => {
                rows.push((self.text("no", "No"), Action::Go(Page::Car(*i))));
                rows.push((self.text("yes", "Yes"), Action::SellCar(*i)));
                return rows;
            }
            Page::SellEbay(i, terms) => {
                let events = match terms.events {
                    1 => self.text("ebay_event_non_plural", "event"),
                    _ => self.text("ebay_event_plural", "events"),
                };
                for (key, fallback, value, choice) in [
                    ("ebay_sell_auction_duration", "Duration", format!("{} {events}", terms.events), Choice::SaleEvents),
                    ("ebay_sell_start_price", "Start price", self.cat.money(terms.start), Choice::SaleStart),
                    ("ebay_sell_fixed_price", "Buy It Now", self.cat.money(terms.fixed), Choice::SaleFixed),
                ] {
                    let name = self.text(key, fallback);
                    rows.push((format!("{}: {value}", name.trim_end_matches(':')), Action::Step(choice)));
                }
                rows.push((self.text("sell_on_ebay_button_header", "Sell on eBay"), Action::Go(Page::SellEbayConfirm(*i, *terms))));
            }
            Page::SellEbayConfirm(i, terms) => {
                return vec![
                    (self.text("overlay_popup_generic_decline", "No"), Action::Go(Page::SellEbay(*i, *terms))),
                    (self.text("overlay_popup_generic_accept", "Yes"), Action::ListCar(*i)),
                ];
            }
            Page::ConfirmSkipLeMans => {
                rows.push((self.text("no", "No"), Action::Go(Page::LeMans)));
                rows.push((self.text("yes", "Yes"), Action::RefuseLeMans));
                return rows;
            }
            Page::ResumeEvent | Page::DiscardEvent => {
                let (no, yes) = if self.page == Page::ResumeEvent {
                    (Action::Go(Page::DiscardEvent), Action::NextRace)
                } else {
                    (Action::Go(Page::Home), Action::Abandon)
                };
                return vec![
                    (self.text("overlay_popup_generic_decline", "No"), no),
                    (self.text("overlay_popup_generic_accept", "Yes"), yes),
                ];
            }
            Page::ExitAsk => {
                return vec![
                    (self.text("overlay_popup_generic_decline", "No"), Action::Go(Page::Home)),
                    (self.text("overlay_popup_generic_accept", "Yes"), Action::Quit),
                ];
            }
            Page::OffRoadAsk => {
                return vec![
                    (self.text("overlay_popup_generic_decline", "No"), Action::OffRoad(false)),
                    (self.text("overlay_popup_generic_accept", "Yes"), Action::OffRoad(true)),
                ];
            }
            Page::UpdateAsk => {
                return vec![
                    (self.text("overlay_popup_generic_decline", "No"), Action::UpdateAnswer(false)),
                    (self.text("overlay_popup_generic_accept", "Yes"), Action::UpdateAnswer(true)),
                ];
            }
            Page::TeamName(typed) => {
                let name = if typed.trim().is_empty() { self.default_team_name() } else { typed.trim().to_owned() };
                rows.push((format!("{}: {name}", self.text("ok", "OK")), Action::NameTeam(name)));
            }
            Page::Livery(l) => {
                for part in [
                    LiveryPart::Pattern,
                    LiveryPart::Colour(0),
                    LiveryPart::Colour(1),
                    LiveryPart::Colour(2),
                    LiveryPart::Number,
                ] {
                    rows.push((self.livery_row(l, part), Action::CycleLivery(part)));
                }
                rows.push((self.text("livery_buttontext_randomise", "Randomise"), Action::RandomiseLivery));
                rows.push((self.text("livery_designer_main_menu_confirm", "Confirm"), Action::PaintTeam(*l)));
            }
        }
        rows
    }

    /// A team car in View Cars: model, history and dealer value.
    /// What can be done with one's own car `i`.
    fn car_rows(&self, i: usize) -> Vec<(String, Action)> {
        let mut rows = Vec::new();
        if let Some(c) = self.career.cars.get(i) {
            let value = self.cat.vehicles.get(&c.vehicle_id).map_or(0, |v| v.sale_price);
            let listed = self.career.ebay.listings.iter().any(|l| l.vehicle_id == c.vehicle_id);
            if !listed {
                rows.push((
                    format!("{} - you receive {}", self.text("sell_vehicle_button_header", "Sell Car"), self.cat.money(value)),
                    Action::Go(Page::SellConfirm(i)),
                ));
                let terms = self.cat.vehicles.get(&c.vehicle_id).map_or(0, |v| v.purchase_price);
                let terms = grid_tools::career::ebay::SaleTerms::of(terms);
                rows.push((
                    self.text("sell_on_ebay_button_header", "Sell on eBay"),
                    Action::Go(Page::SellEbay(i, terms)),
                ));
            }
            rows.push((self.text("wash_vehicle_button_header", "Wash Car"), Action::WashCar(i)));
            if !self.test_layouts.is_empty() {
                let test = self.text("testdrive_button_header", "Test Drive");
                rows.insert(0, (test, Action::Go(Page::TestTrack(i))));
            }
            if let Some(row) = self.car_livery_row(c.vehicle_id) {
                rows.push(row);
            }
        }
        rows
    }

    fn garage_row(&self, c: &grid_tools::career::state::OwnedCar) -> String {
        let v = self.cat.vehicles.get(&c.vehicle_id);
        format!(
            "{}{}: {} race wins, {} event wins - value {}",
            self.car_name(c.vehicle_id),
            v.and_then(|v| v.region).map_or(String::new(), |r| format!(" ({})", self.region_name(r))),
            c.race_wins,
            c.event_wins,
            self.cat.money(v.map_or(0, |v| v.sale_price))
        )
    }

    fn stem(&self, vehicle_id: i32) -> String {
        self.cat.vehicles.get(&vehicle_id).map_or(format!("car {vehicle_id}"), |v| v.stem.clone())
    }

    /// The model's name for the player.
    fn car_name(&self, vehicle_id: i32) -> String {
        self.names.car(&self.stem(vehicle_id))
    }

    /// The livery the team's cars of `vehicle_id` race in: the chosen mod
    /// livery while a mod still supplies it, else 0 (the team livery).
    fn car_livery(&self, vehicle_id: i32) -> usize {
        let stem = self.stem(vehicle_id);
        self.career
            .mod_liveries
            .get(&vehicle_id)
            .copied()
            .filter(|n| self.extra_liveries.get(&stem).is_some_and(|e| e.iter().any(|(m, _)| m == n)))
            .unwrap_or(0)
    }

    /// A livery's name on the Car page: the team livery or the mod folder.
    fn livery_name(&self, stem: &str, livery: usize) -> String {
        self.extra_liveries
            .get(stem)
            .and_then(|e| e.iter().find(|(n, _)| *n == livery))
            .map_or_else(|| "Team livery".to_owned(), |(_, m)| m.clone())
    }

    /// Keeps `livery` for the team's cars of `vehicle_id` (0: the team
    /// livery) and saves.
    fn set_car_livery(&mut self, vehicle_id: i32, livery: usize) -> Result<bool, String> {
        if livery == 0 {
            self.career.mod_liveries.remove(&vehicle_id);
        } else {
            self.career.mod_liveries.insert(vehicle_id, livery);
        }
        self.save()?;
        log_line!("drive_career version=1 event=car_livery vehicle={vehicle_id} livery={livery}");
        let stem = self.stem(vehicle_id);
        self.message = format!("The {} races in {}.", self.names.car(&stem), self.livery_name(&stem, livery));
        Ok(false)
    }

    /// The Car page's Livery row when mods add liveries for the model: it
    /// shows the current one and steps to the next (team livery, then each
    /// mod livery in number order).
    fn car_livery_row(&self, vehicle_id: i32) -> Option<(String, Action)> {
        let stem = self.stem(vehicle_id);
        let extras = self.extra_liveries.get(&stem).filter(|e| !e.is_empty())?;
        let options: Vec<usize> = std::iter::once(0).chain(extras.iter().map(|(n, _)| *n)).collect();
        let now = self.car_livery(vehicle_id);
        let k = options.iter().position(|&n| n == now).unwrap_or(0);
        Some((
            format!("Livery: {}", self.livery_name(&stem, now)),
            Action::CarLivery(vehicle_id, options[(k + 1) % options.len()]),
        ))
    }

    /// One eBay offer: the history the buy screen shows (`ebay_buy_screen_*`
    /// [D]) and the Buy It Now price.
    fn used_row(&self, u: &grid_tools::career::ebay::UsedCar) -> String {
        format!(
            "{}: {} - {}",
            self.car_name(u.vehicle_id),
            self.length(f64::from(u.miles) * car_pages::METRES_A_MILE),
            self.cat.money(u.price)
        )
    }

    /// The history of the used car under the cursor.
    fn used_history(&self, u: &grid_tools::career::ebay::UsedCar) -> String {
        format!(
            "{} events, {} event wins, {} race wins, {} times wrecked, performance {:+.1}%. Seller: {}.",
            u.events,
            u.event_wins,
            u.race_wins,
            u.major_crashes,
            u.performance_percent,
            u.seller.map_or("?".into(), |d| self.driver_name(d))
        )
    }

    /// Where a listed car's auction stands.
    fn listing_line(&self, c: &grid_tools::career::state::OwnedCar) -> Option<String> {
        let l = self.career.ebay.listings.iter().find(|l| l.vehicle_id == c.vehicle_id)?;
        Some(format!(
            "On eBay: {} - bid {}, {} event(s) left (start {}, Buy It Now {})",
            listing_state(l.state),
            self.cat.money(l.bid),
            l.remaining,
            self.cat.money(l.start_price),
            self.cat.money(l.fixed_price)
        ))
    }

    /// The used cars of the models an open event races (`Some(i)`: offer
    /// `i`, from its Select Car page; `None`: every open event's) that the
    /// team does not own (the original offers "Buy On eBay" for a model the
    /// player does not own on the event's car list [D]; which models its
    /// eBay list shows was not traced).
    fn refresh_used(&mut self, of: Option<usize>) {
        let mut models: Vec<i32> = Vec::new();
        let shown = self.offers.iter().enumerate().filter(|(i, _)| of.is_none_or(|of| of == *i));
        for (_, o) in shown {
            for &v in self.cat.event(o.event_id).map(|e| e.vehicles.as_slice()).unwrap_or_default() {
                let raceable = self
                    .cat
                    .vehicles
                    .get(&v)
                    .is_some_and(|x| x.purchasable && o.field_cars.contains(&x.stem));
                let wanted = !self.cards || of.is_none() || self.used_model.is_none_or(|model| model == v);
                if raceable && wanted && !models.contains(&v) && !self.career.cars.iter().any(|c| c.vehicle_id == v) {
                    models.push(v);
                }
            }
        }
        let mate = self.career.team_mate.as_ref().map(|t| t.driver_id);
        self.used = models
            .into_iter()
            .flat_map(|v| self.career.ebay.offers(&self.cat, v, mate))
            .collect();
    }

    /// The eBay lines of a career event's end (the popups, `ebay_msg_*`).
    fn ebay_lines(&mut self) -> Vec<String> {
        let outcomes = self.career.ebay_after_event(&self.cat);
        if outcomes.iter().any(|o| o.paid.is_some_and(|sold| achievements::profit(o.bought_for, sold))) {
            self.earn(&[Achievement::PowerSeller]);
        }
        outcomes
            .iter()
            .map(|o| {
                let l = &o.listing;
                log_line!(
                    "drive_career version=1 event=ebay vehicle={} state={:?} bid={} paid={:?} money={}",
                    l.vehicle_id,
                    l.state,
                    l.bid,
                    o.paid,
                    self.career.money
                );
                match o.paid {
                    Some(amount) => format!(
                        "eBay: your {} sold for {}; it has been removed from your garage.",
                        self.car_name(l.vehicle_id),
                        self.cat.money(amount)
                    ),
                    None => format!(
                        "eBay: {} - {}{}",
                        self.car_name(l.vehicle_id),
                        listing_state(l.state),
                        if l.remaining > 0 { format!(", {} event(s) left", l.remaining) } else { String::new() }
                    ),
                }
            })
            .collect()
    }

    fn driver_name(&self, driver_id: i32) -> String {
        self.cat
            .hireable
            .iter()
            .find(|h| h.driver_id == driver_id)
            .map_or(format!("driver {driver_id}"), |h| format!("{} {}", h.first_name, h.surname))
    }

    fn sponsor_name(&self, sponsor_id: i32) -> String {
        sponsor_name(&self.cat, &self.labels, sponsor_id)
    }

    /// A designer slot's name: Major, Minor 1-7.
    fn slot_name(slot: usize) -> String {
        if slot == 0 { "Major (pays double)".to_owned() } else { format!("Minor {slot}") }
    }

    /// "Slot: sponsor, objective, $ per race" or "Slot: empty".
    fn slot_row(&self, slot: usize) -> String {
        match self.career.slot_sponsor(slot) {
            Some(o) => format!("{}: {}", Self::slot_name(slot), self.sponsor_row(o)),
            None => format!("{}: empty", Self::slot_name(slot)),
        }
    }

    /// "Sponsor: objective, $ per race - slot".
    fn sponsor_row(&self, offer_id: i32) -> String {
        use grid_tools::career::data::SponsorObjective as O;
        let Some(o) = self.cat.sponsor_offer(offer_id) else {
            return format!("offer {offer_id}");
        };
        let objective = match o.objective {
            O::FinishingPlace => format!("finish no lower than {}", o.objective_details),
            O::FinishingPlaceNoDamage => {
                format!("finish no lower than {} with no damage", o.objective_details)
            }
            O::Finish => "finish the race".into(),
            O::FinishNoDamage => "finish the race with no damage".into(),
        };
        let slot = if self.career.major_sponsor == Some(offer_id) {
            "Major (pays double)".to_owned()
        } else if let Some(i) = self.career.minor_sponsors.iter().position(|s| *s == Some(offer_id)) {
            format!("Minor {}", i + 1)
        } else {
            "not on the car".into()
        };
        format!(
            "{}: {objective}, {} per race - {slot}",
            self.sponsor_name(o.sponsor_id),
            self.cat.money(o.money_reward)
        )
    }

    /// The last race's sponsor objectives (paid with the event): one line
    /// and its money each.
    fn sponsor_lines(&self, last: &RaceResult, team_mate: bool) -> Vec<(String, i64)> {
        self.career
            .sponsor_pay(&self.cat, last)
            .into_iter()
            .filter_map(|p| {
                let met = if team_mate { p.teammate_met } else { p.player_met };
                let paid = grid_tools::career::rules::sponsor_race_pay(self.cat.sponsor_offer(p.offer_id)?, p.major, met, false);
                let line = format!(
                    "{}{}: {} - {}",
                    self.sponsor_name(p.sponsor_id),
                    if p.major { " (major)" } else { "" },
                    if met { "met" } else { "failed" },
                    self.cat.money(paid)
                );
                Some((line, paid))
            })
            .collect()
    }

    /// One open event's details (`career_podium_event_details`: Race Info).
    fn details_lines(&self, o: &Offer) -> Vec<String> {
        let Some(e) = self.cat.event(o.event_id) else {
            return Vec::new();
        };
        let mut lines = vec![
            match self.event_region(o.event_id) {
                Some(Region::Extra) => self.tier_name(e.tier_id),
                region => {
                    format!("{} - {}", region.map_or_else(String::new, |r| self.region_name(r)), self.tier_name(e.tier_id))
                }
            },
            match self.event_region(o.event_id) {
                Some(Region::Extra) => format!(
                    "Prize money for first: {}   No reputation, and it does not count towards the season.",
                    self.cat.money(e.prize_money_for_first)
                ),
                _ => format!(
                    "Prize money for first: {}   Reputation pot: {} pts",
                    self.cat.money(e.prize_money_for_first),
                    thousands(e.reputation_pot)
                ),
            },
            format!("{}:", self.text("cpodium_details_raceinfo_tab", "Race Info")),
        ];
        lines.splice(2..2, self.first_win_line(e));
        for (i, (r, route)) in o.races.iter().enumerate() {
            lines.push(format!("    Race {}: {} - {} laps", i + 1, self.names.route(route), r.laps));
        }
        lines.push(format!("Cars: {}", self.names.list(&o.field_cars)));
        if !o.field_cars.iter().any(|s| self.owns(s)) {
            lines.push(format!(
                "You don't own a car for this event: buy one new or on eBay ({}).",
                self.text("vehicle_select_title", "Select Car")
            ));
        }
        lines
    }

    /// What the first win of a head-to-head still brings with extra content:
    /// the car, or its sum to a team that has the model. Most of these events
    /// admit only the model that they give, so their winner has it.
    fn first_win_line(&self, event: &grid_tools::career::Event) -> Option<String> {
        let &(car, sum) = self.cat.head_to_head_rewards.get(&event.id).filter(|_| self.cat.extras)?;
        let stem = |id: &i32| self.cat.vehicles.get(id).map(|v| v.stem.as_str());
        let prize = stem(&car)?;
        (self.career.event_results.get(&event.id) != Some(&0)).then(|| {
            if self.owns(prize) || event.vehicles.iter().all(|v| stem(v) == Some(prize)) {
                format!("Extra prize for the first win: {}", self.cat.money(sum))
            } else {
                format!("Prize car for the first win: {}", self.car_name(car))
            }
        })
    }

    /// What a head-to-head's first win brought, for the team news (AUTHORED).
    fn prize_news(&self, payout: &Payout) -> Option<String> {
        Some(match payout.rival_prize? {
            Prize::Car(id) => format!("You have won the {}: it joins your garage.", self.car_name(id)),
            Prize::Money { vehicle_id, amount } => {
                format!("You have the {} already: you receive {} instead.", self.car_name(vehicle_id), self.cat.money(amount))
            }
        })
    }

    /// The header's `amount_required_for_team` (0x4E3C60): what the bank
    /// still lacks for the own team [V].
    fn cash_required(&self) -> String {
        let missing = self.cat.money((self.cat.start_money - self.career.money).max(0));
        self.text("amount_required_for_team", "Cash required: [VALUE]").replace("[VALUE]", &missing)
    }

    /// What an offer pays in reputation when its objective is met, with the
    /// race options and aids as they stand [V 27 December 2026].
    fn offer_reputation(&self, o: &grid_tools::career::data::DriverOffer) -> String {
        let settings = self.chosen_settings(self.career.race_options);
        let points = grid_tools::career::rules::offer_reputation(&self.cat, o, &settings);
        format!("Reputation: {} pts", thousands(points))
    }

    fn info(&self) -> Vec<String> {
        let mut lines = match &self.page {
            Page::Home => status_lines(&self.cat, &self.career),
            // The money stands on the line over the page (`status_bar`).
            _ => Vec::new(),
        };
        match &self.page {
            Page::Home => {
                if !self.career.team_founded {
                    lines.push("No race team yet: drive for other teams to earn the money for your own.".into());
                    lines.push(self.cash_required());
                }
                if self.offers.is_empty() && self.driver_offers.is_empty() {
                    lines.push("No open event or driver offer can run in the port yet.".into());
                }
            }
            // Pages of values only: the figures stand in the help line.
            Page::Options(_) | Page::Aids(_) | Page::TestTrack(_) => {}
            Page::Regions => lines.push("Choose a region: its open events by tier.".into()),
            Page::Events(_) | Page::ExtraEvents(_) => {
                if self.actions().is_empty() {
                    lines.push("No open event in this region that the port can run.".into());
                }
            }
            Page::Details(i) => {
                if let Some(o) = self.offers.get(*i) {
                    lines.extend(self.details_lines(o));
                }
            }
            Page::Cars(i) => {
                if let Some(o) = self.offers.get(*i) {
                    lines.push(format!("{}: {}", o.label, self.names.list(&o.field_cars)));
                    if !o.field_cars.iter().any(|s| self.owns(s)) {
                        lines.push(self.text(
                            "no_vehicles_in_region_subtitle",
                            "You don't own any cars from this region.",
                        ));
                    }
                }
            }
            Page::DriverOffers => {
                if self.offers_first() {
                    lines.push(self.cash_required());
                }
                if self.driver_offers.is_empty() {
                    lines.push("No driver offer that the port can run.".into());
                }
            }
            Page::OfferDetails(i) => {
                if let Some(run) = self.driver_offers.get(*i)
                    && let Some(o) = self.cat.driver_offers.get(&run.offer_id)
                {
                    lines.push(run.label.clone());
                    lines.push(format!("Car: {}   Track: {}", self.names.car(&run.car), self.names.route(&run.race.1)));
                    let star = self.career.race_options.star_level;
                    lines.push(format!("Objective: {}", objective_text(&self.cat, o, &self.labels, star)));
                    lines.push(self.offer_reputation(o));
                }
            }
            Page::Team => {
                if !self.career.team_founded {
                    lines.push("You have no team yet.".into());
                }
            }
            Page::Event => {
                if let Some(e) = &self.current {
                    let name = self.cat.event(e.event_id).map_or("?".into(), |ev| event_name(&self.cat, &self.labels, ev));
                    let car = self.names.car(&e.car);
                    match e.offer.and_then(|o| self.cat.driver_offers.get(&o)) {
                        Some(o) => lines.push(format!(
                            "Driver offer {} ({name}), car {car}: {}",
                            o.id,
                            objective_text(&self.cat, o, &self.labels, self.career.race_options.star_level)
                        )),
                        None => lines.push(format!("Event {name}, car {car}")),
                    }
                    for (i, r) in e.races.iter().enumerate() {
                        let place = e.results.get(i).and_then(|res| res.position(Entrant::Player));
                        lines.push(format!(
                            "    Race {}: {}{}",
                            i + 1,
                            self.names.route(&r.route),
                            place.map_or(String::new(), |p| format!(" - finished {}", p + 1))
                        ));
                    }
                    if let Some(points) = event_points(&self.cat, e).filter(|_| e.knockout.is_none())
                        && !e.results.is_empty()
                    {
                        lines.push(format!(
                            "{} - {}:",
                            self.text("driver_event_standings_title", "Event Standings"),
                            self.text("driver_event_standings_subtitle", "Drivers")
                        ));
                        let mate = self
                            .career
                            .team_mate
                            .as_ref()
                            .map_or_else(|| "Team mate".into(), |t| self.driver_name(t.driver_id));
                        let rows = e.standings(&self.cat, &points);
                        lines.extend(standings_lines(&rows, e, &self.player, &mate));
                    }
                }
            }
            Page::Rewards(pages, at) => {
                if let Some(p) = pages.get(*at) {
                    lines.extend(p.lines.iter().cloned());
                }
            }
            Page::SeasonEnd => {
                lines.push(format!("Season {}", self.career.season_number));
                lines.extend(self.totals_lines(self.career.season_totals()));
                lines.push(String::new());
                lines.push("Continue: the driver and team rankings, then the new season.".into());
            }
            Page::RankHire(_) => {
                lines.push("Hire driver: pick a driver on show to approach for your team.".into());
            }
            Page::Rankings { board, top, .. } => {
                let entries = self.board(*board);
                if entries.is_empty() {
                    lines.push("The rankings start when your team is founded.".into());
                }
                let after = self.after_events();
                lines.push(match board {
                    Board::Drivers => format!(
                        "{} - {}",
                        self.text("driver_leaderboard_table_title2", "All Time Standings"),
                        self.text("driver_leaderboard_table_reputation", "Reputation")
                    ),
                    Board::Teams => format!(
                        "{} - {after} - {}",
                        self.text("team_leaderboard_table_title", "Team Rankings"),
                        self.text("team_leaderboard_table_earnings", "Earnings")
                    ),
                });
                for e in entries.iter().skip(*top).take(RANK_ROWS) {
                    lines.push(self.rank_line(*board, e));
                }
                if !entries.is_empty() {
                    lines.push(format!("{}-{} of {}", top + 1, (top + RANK_ROWS).min(entries.len()), entries.len()));
                }
            }
            Page::SeasonStart => {
                lines.push(format!("Season {}", self.career.season_number));
                lines.push(format!("Last season (season {}):", self.career.season_number - 1));
                lines.extend(self.totals_lines(self.career.previous_totals));
            }
            Page::LeMans => {
                lines.push(
                    "Four events of the season are done. Race the Le Mans 24hr for another team (Driver Offers) or your own (Team Entry), or skip it: either ends the season."
                        .into(),
                );
                if self.driver_offers.is_empty() {
                    lines.push("No Le Mans driver offer can run in the port.".into());
                }
                if self.offers.is_empty() {
                    lines.push("No Le Mans event open to your team can run in the port.".into());
                }
            }
            Page::ConfirmSkipLeMans => {}
            Page::ResumeEvent => lines.push(self.text(
                "confirm_load_saved_event_subtitle",
                "You didn't finish the last event. Do you want to resume?",
            )),
            Page::DiscardEvent => lines.push(self.text(
                "confirm_discard_saved_event_subtitle", "Your progress in this event will be lost.",
            )),
            Page::UpdateAsk => lines.push(crate::update::QUESTION.into()),
            Page::OffRoadAsk => lines.push("Have you raced off-road before?".into()),
            Page::ExitAsk => lines.push(self.text("pc_exit_prompt_subtitle", "Are you sure you wish to exit the game?")),
            Page::TeamName(typed) => {
                lines.push(format!("{}: {typed}", self.text(self.name_key(true), "Team Name")));
                lines.push(format!(
                    "Type up to {TEAM_NAME_MAX} letters, digits and spaces; Backspace deletes. Empty: {}.",
                    self.default_team_name()
                ));
            }
            Page::Livery(l) => {
                lines.push(self.career.team_name.clone());
                if self.career.team_livery != Some(*l)
                    && let Some(name) = lines.last_mut()
                {
                    name.push_str(" (changed: Confirm keeps it)");
                }
            }
            Page::TeamMate => lines.extend(self.mate_info()),
            Page::MateHire(driver) => lines.push(self.hire_question(*driver).1),
            Page::Sponsors => {
                lines.push(if self.career.sponsor_offers.is_empty() {
                    "Finish in the top three and sponsorship offers will start rolling in.".into()
                } else {
                    "Select a slot to replace, remove or swap its sponsor.".into()
                });
            }
            Page::SponsorSlot(slot) => {
                lines.push(self.slot_row(*slot));
                if self.career.available_sponsors(&self.cat).is_empty() {
                    lines.push(self.text("sponsor_no_available_offers_title", "No Available Offers"));
                    lines.push(self.text("sponsor_no_available_offers_subtitle", ""));
                }
            }
            Page::SponsorNone(_) | Page::LiveryUndo(_) => {}
            Page::SponsorClear(_) if self.designers => {}
            Page::SponsorSwap(from) | Page::SponsorClear(from) => lines.push(self.slot_row(*from)),
            Page::Garage => {
                if self.career.cars.is_empty() {
                    lines.push("Your team owns no cars yet.".into());
                }
                lines.push(format!(
                    "eBay: {} listed, {} sold for {} so far.",
                    self.career.ebay.listings.len(),
                    self.career.ebay.sold,
                    self.cat.money(self.career.ebay.earned)
                ));
            }
            Page::Car(i) => {
                if let Some(c) = self.career.cars.get(*i) {
                    lines.push(self.garage_row(c));
                    lines.extend(self.listing_line(c));
                }
            }
            // The question over the cards says it in the original's words.
            Page::SellConfirm(i) => {
                if !self.cards && let Some(v) = self.career.cars.get(*i).and_then(|c| self.cat.vehicles.get(&c.vehicle_id)) {
                    lines.push(format!("{} - you receive {}", self.car_name(v.id), self.cat.money(v.sale_price)));
                }
            }
            Page::SellEbay(i, _) | Page::SellEbayConfirm(i, _) => {
                if !self.cards && let Some(c) = self.career.cars.get(*i) {
                    lines.push(self.garage_row(c));
                }
            }
            Page::Ebay(_) => {
                lines.push(if self.used.is_empty() {
                    "No used cars of these models on offer (or you own them all).".into()
                } else {
                    "Used cars at their Buy It Now price; select one to buy it. The offers change after every event.".into()
                });
            }
        }
        lines
    }

    fn save(&mut self) -> Result<(), String> {
        save::store(&self.dir.join(SAVE), &self.career).map_err(|e| e.to_string())?;
        if self.counts {
            self.unlocked.extend(achievements::saved(&self.dir, &self.cat, &self.career, true));
        }
        Ok(())
    }

    /// Records what a trade or an event's end earned.
    fn earn(&mut self, earned: &[Achievement]) {
        if self.counts {
            self.unlocked.extend(achievements::record(&self.dir, earned, true));
        }
    }

    /// The new unlocks not shown yet, one line each (AUTHORED).
    fn unlock_lines(&mut self) -> Vec<String> {
        self.unlocked.drain(..).map(|a| format!("Achievement unlocked: {}", a.title())).collect()
    }

    /// Adds a race result waiting from the race, and pays a finished event.
    fn collect(&mut self) -> Result<(), String> {
        let result_path = self.dir.join(RESULT);
        let event_path = self.dir.join(EVENT);
        let mut retired = false;
        if let (Some(e), Ok(text)) = (&mut self.current, grid_formats::game_fs::read_to_string(&result_path)) {
            if text.starts_with("retire_event ") {
                retired = e.offer.is_none() && e.lemans.is_none() && e.results.len() + 1 < e.rounds()
                    && text.trim_end() == format!("retire_event {} {}", e.event_id, e.results.len());
            } else if let Some(out) = e.pending_result(&text, false)? {
                e.accept_result(out, &mut self.career, &self.cat);
                crate::settings::write_replacing(&event_path, e.write()).map_err(|err| err.to_string())?;
            }
        }
        if !retired {
            let _ = std::fs::remove_file(&result_path);
        }
        let Some(e) = self.current.clone() else {
            return Ok(());
        };
        if options::is_first_race(&self.cat, &e) {
            return self.end_first_race();
        }
        if !retired && !e.done() {
            self.page = Page::Event;
            return Ok(());
        }
        if let Some(offer_id) = e.offer {
            let out = e.last_out().ok_or("driver offer without a result")?;
            let met = offer_met(&self.cat, offer_id, &out, e.field.is_empty());
            let licences = self.career.licences(&self.cat);
            let payout = apply_driver_offer(
                &self.cat,
                &mut self.career,
                offer_id,
                met,
                &e.results,
                &e.settings.unwrap_or_default(),
            )?;
            let ended = achievements::Ended {
                event_id: e.event_id,
                offer: true,
                results: &e.results,
                settings: e.settings.unwrap_or_default(),
                position: out.result.position(Entrant::Player),
                team_first: false,
            };
            self.earn(&ended.earned(&self.cat));
            let mut ebay = self.ebay_lines();
            self.save()?;
            ebay.extend(self.unlock_lines());
            let _ = std::fs::remove_file(&event_path);
            log_line!(
                "drive_career version=1 event=offer_paid offer={offer_id} met={met} position={} best_lap={:?} top_mph={:?} wages={} bonus={} flashback={} reputation={} money={} team_founded={}",
                out.result.position(Entrant::Player).map_or(0, |p| p + 1),
                out.best_lap,
                out.top_mph,
                payout.driver_offer_wages,
                payout.driver_offer_bonus,
                payout.flashback_bonus,
                payout.reputation(),
                self.career.money,
                self.career.team_founded
            );
            let pages = reward_pages(
                |k, f| self.text(k, f),
                Vec::new(),
                [Vec::new(), Vec::new()],
                Some(met),
                false,
                payout_text(&self.cat, &payout, &self.career),
                ebay,
            );
            self.rewarded = Some(voice::Rewarded {
                event: None,
                offer: self.cat.driver_offers.get(&offer_id).map(|o| (o.objective, met)),
                first: out.result.position(Entrant::Player) == Some(0),
                licence: self.career.licences(&self.cat) > licences,
                payout,
            });
            self.current = None;
            self.cursor = 0;
            self.page = Page::Rewards(pages, 0);
            return Ok(());
        }
        // The standings and the last race's sponsor objectives, as the
        // reward screens show them, before the event pays.
        let standings = match event_points(&self.cat, &e).filter(|_| !retired) {
            Some(points) => {
                let boards = LoadingStandings { event: e.clone(), career: self.career.clone(), won_now: true };
                let rest = boards.pages(&self.cat, &self.labels, &self.player, &CarNames::new(), &BTreeMap::new());
                let mate = self
                    .career
                    .team_mate
                    .as_ref()
                    .map_or_else(|| "Team mate".into(), |t| self.driver_name(t.driver_id));
                let rows = e.standings(&self.cat, &points);
                let mut pages = vec![(
                    format!(
                        "{} - {}",
                        self.text("driver_event_standings_title", "Event Standings"),
                        self.text("driver_event_standings_subtitle", "Drivers")
                    ),
                    standings_lines(&rows, &e, &self.player, &mate),
                )];
                pages.extend(rest.into_iter().filter_map(board_text));
                pages
            }
            None => Vec::new(),
        };
        let head_to_head = self.cat.event(e.event_id).is_some_and(|ev| ev.head_to_head);
        let mate_raced = e.results.iter().flat_map(|r| &r.order).any(|c| c.entrant == Entrant::TeamMate);
        let sponsors = [false, true].map(|mate| match e.results.last() {
            Some(last) if !head_to_head && (!mate || mate_raced) => self.sponsor_lines(last, mate),
            _ => Vec::new(),
        });
        let cat = &self.cat;
        let licences = self.career.licences(cat);
        let payout = pay_event(cat, &mut self.career, &e, retired)?;
        // The event achievements of its recorded rounds (Gentleman Driver,
        // Winning Streak).
        let mut earned =
            crate::achievements::race::event_paid(e.event_id, e.results.len(), !retired && payout.position == Some(0));
        if let Some(vehicle) = e.vehicle(cat).filter(|_| payout.position == Some(0)) {
            self.career.record_event_win(vehicle.id);
        }
        self.unlocked.append(&mut earned);
        if !retired {
            let ended = achievements::Ended {
                event_id: e.event_id,
                offer: false,
                results: &e.results,
                settings: e.settings.unwrap_or_default(),
                position: payout.position,
                team_first: payout.team_win_bonus > 0,
            };
            self.earn(&ended.earned(&self.cat));
        }
        let mut ebay = self.ebay_lines();
        self.save()?;
        ebay.extend(self.unlock_lines());
        let _ = std::fs::remove_file(&event_path);
        if retired {
            let _ = std::fs::remove_file(&result_path);
            log_line!("drive_career version=1 event=retired_event event_id={}", e.event_id);
        }
        log_line!(
            "drive_career version=1 event=paid event_id={} position={} prize={} team_mate={} team_win={} flashback={} sponsors={} reputation={} money={} total_reputation={}",
            e.event_id,
            payout.position.map_or(0, |p| p + 1),
            payout.prize,
            payout.team_mate_prize,
            payout.team_win_bonus,
            payout.flashback_bonus,
            payout.sponsor_money,
            payout.reputation(),
            self.career.money,
            self.career.total_reputation()
        );
        if let Some(prize) = payout.rival_prize {
            log_line!("drive_career version=1 event=rival_prize event_id={} prize={prize:?}", e.event_id);
        }
        self.current = None;
        let mut text = payout_text(&self.cat, &payout, &self.career);
        text.sponsors = payout.new_sponsor_offers.iter().map(|&id| self.sponsor_row(id)).collect();
        text.news.splice(..0, self.prize_news(&payout));
        let mut pages = reward_pages(|k, f| self.text(k, f), standings, sponsors, None, head_to_head, text, ebay);
        if retired {
            pages = pages_after_giving_up(pages);
        }
        self.rewarded = Some(voice::Rewarded {
            event: Some(e.event_id),
            offer: None,
            first: payout.position == Some(0),
            licence: self.career.licences(&self.cat) > licences,
            payout,
        });
        self.cursor = 0;
        self.page = if pages.is_empty() { Page::Home } else { Page::Rewards(pages, 0) };
        Ok(())
    }

    fn refresh_offers(&mut self, routes: &BTreeMap<i32, String>, labels: &Labels, root: &Path) {
        self.offers = offers(&self.cat, &self.career, routes, labels, |p| grid_formats::game_fs::exists(root.join(p)));
        // While Le Mans is pending, Team Entry lists the Le Mans events and
        // Driver Offers the Le Mans offers (0x651A10) [V].
        let pending = self.lemans_pending();
        if pending {
            let cat = &self.cat;
            self.offers.retain(|o| cat.event(o.event_id).and_then(|e| cat.tier(e.tier_id)).is_some_and(|t| t.region == Region::LeMans));
        }
        let ids = if pending {
            self.career.lemans_offers_shown(&self.cat)
        } else {
            self.career.driver_offers_shown(&self.cat)
        };
        self.driver_offers = offer_runs(&self.cat, &ids, routes, labels, self.career.race_options.star_level, |p| grid_formats::game_fs::exists(root.join(p)));
    }

    /// Takes a driver offer: one race in the offer's car, solo for a test
    /// offer (AUTHORED: the original's test session is a separate mode).
    fn take_offer(&mut self, index: usize) -> Result<(), String> {
        let run = self.driver_offers.get(index).ok_or("no such offer")?.clone();
        let offer = &self.cat.driver_offers[&run.offer_id];
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(1, |d| d.as_secs() as u32);
        let mut rng = grid_tools::series::Mt::new(seed);
        let (race, route) = &run.race;
        let series = self.cat.event(offer.event_id).and_then(|e| lemans_series(&self.cat, e));
        let test = grid_tools::career::rules::is_test_offer(offer);
        let (field, races) = if test {
            let planned = Planned {
                route: route.clone(),
                laps: race.laps,
                slot: grid_tools::race::grid_slot(
                    race.player_grid_position_base.max(0) as u32,
                    race.player_grid_position_range.max(0) as u32,
                    FIELD,
                    |n| rng.range(0, n),
                ),
                layout: race.track_model_id,
                cars: Vec::new(),
            };
            (Vec::new(), vec![planned])
        } else {
            let root = self.root.clone();
            career_plan(
                &self.cat,
                &self.career,
                grid_tools::career::field::Entry::Offer(run.offer_id),
                &run.car,
                livery_index(&offer.livery),
                std::slice::from_ref(&run.race),
                |p| grid_formats::game_fs::exists(root.join(p)),
                seed,
            )
        };
        let e = InProgress {
            offer: Some(run.offer_id),
            event_id: offer.event_id,
            car: run.car.clone(),
            field_cars: run.field_cars.clone(),
            races,
            field,
            results: Vec::new(),
            settings: None,
            best_lap: None,
            top_mph: None,
            lemans: series.map(str::to_owned),
            knockout: None,
        };
        crate::settings::write_replacing(&self.dir.join(EVENT), e.write()).map_err(|err| err.to_string())?;
        log_line!(
            "drive_career version=1 event=offer_taken offer={} car={} route={} laps={} grid={} seed={seed}",
            run.offer_id,
            run.car,
            route,
            race.laps,
            e.races[0].slot + 1
        );
        self.current = Some(e);
        self.page = Page::Event;
        self.cursor = 0;
        Ok(())
    }

    /// Enters `offers[index]` with a car of the model `car` the team owns
    /// (`event_vehicle_select` lists the team's cars of the event [D]).
    fn start(&mut self, index: usize, car: &str) -> Result<(), String> {
        let mut offer = self.offers.get(index).ok_or("no such event")?.clone();
        if !offer.field_cars.iter().any(|c| c == car) || !self.owns(car) {
            return Err(format!("the team owns no {car} for this event"));
        }
        offer.car = car.to_owned();
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(1, |d| d.as_secs() as u32);
        let root = self.root.clone();
        let series = self.cat.event(offer.event_id).and_then(|ev| lemans_series(&self.cat, ev));
        let (field, races) = career_plan(
            &self.cat,
            &self.career,
            grid_tools::career::field::Entry::Event(offer.event_id),
            &offer.car,
            self.cat
                .vehicles
                .iter()
                .find(|(_, v)| v.stem == offer.car)
                .map_or(0, |(&id, _)| self.car_livery(id)),
            &offer.races,
            |p| grid_formats::game_fs::exists(root.join(p)),
            seed,
        );
        let mut e = InProgress {
            offer: None,
            event_id: offer.event_id,
            car: offer.car.clone(),
            field_cars: offer.field_cars.clone(),
            races,
            field,
            results: Vec::new(),
            settings: None,
            best_lap: None,
            top_mph: None,
            lemans: series.map(str::to_owned),
            knockout: None,
        };
        start_knockout(&self.cat, &self.career, &mut e, seed);
        crate::settings::write_replacing(&self.dir.join(EVENT), e.write()).map_err(|err| err.to_string())?;
        // 0x5E94A0: an own event entered.
        self.career.guide.own_events += 1;
        self.save()?;
        log_line!(
            "drive_career version=1 event=entered event_id={} car={} races={} seed={seed}",
            e.event_id,
            e.car,
            e.races
                .iter()
                .map(|r| format!("{}:{}:{}", r.route, r.laps, r.slot + 1))
                .collect::<Vec<_>>()
                .join(",")
        );
        self.current = Some(e);
        self.page = Page::Event;
        self.cursor = 0;
        Ok(())
    }

    /// Writes the next race's profile.
    /// Leaves the event in progress without a result. The original counts an
    /// event or an offer for the season when its first race loads (0x67BDA0)
    /// and never takes it back [D]; one stored here has started its race.
    fn abandon(&mut self) -> Result<(), String> {
        match std::fs::remove_file(self.dir.join(EVENT)) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.to_string()),
        }
        if let Some(e) = self.current.take() {
            self.career.count_in_season(e.offer.map_or(SeasonEntry::Event(e.event_id), SeasonEntry::DriverOffer));
            self.save()?;
        }
        log_line!("drive_career version=1 event=abandoned season={}", self.career.season.len());
        self.saved_unfinished = false;
        self.page = self.landing(Page::Home);
        self.cursor = 0;
        Ok(())
    }

    fn go(&self) -> Result<(), String> {
        let e = self.current.as_ref().ok_or("no event")?;
        write_next_profile(&self.dir, &self.cat, &self.labels, &self.career, e)
    }
}

/// Makes a career Drift GP or touge a knockout: the player first meets the
/// second driver of the field (0x672240). A field that fills no tree keeps
/// its one race.
fn start_knockout(cat: &Catalogue, career: &Career, e: &mut InProgress, seed: u32) {
    let Some((format, race)) = e.races.first().and_then(|race| career_race(cat, e.event_id, race)) else { return };
    if !knockout::is_knockout(format) || cat.event(e.event_id).is_none_or(|event| event.head_to_head) {
        return;
    }
    let mate = career.team_mate.as_ref().map(|t| t.driver_id);
    let performance: Vec<f32> = e
        .field
        .iter()
        .map(|f| match f.entrant {
            Entrant::Player => None,
            Entrant::TeamMate => mate,
            Entrant::Ai { driver, .. } => Some(driver),
        })
        .map(|driver| driver.and_then(|id| cat.drivers.get(&id)).map_or(1., |d| d.virtual_performance))
        .collect();
    let rules = options::event_rules(cat, career, e);
    let drawn = knockout::draw(format, &race.base_results, (rules.rank, rules.options.star_level), &performance, seed);
    e.knockout = Knockout::new(e.field.iter().map(|f| f.entrant).collect(), format != 4, drawn);
    if e.knockout.is_some() {
        e.races.truncate(1);
        e.races[0].cars = vec![1];
    }
}

/// An own-team event's points table (none for driver offers and
/// head-to-heads, which pay without standings).
fn event_points(cat: &Catalogue, event: &InProgress) -> Option<Vec<i32>> {
    let row = cat.event(event.event_id).filter(|row| event.offer.is_none() && !row.head_to_head)?;
    cat.points.get(&row.points_id).cloned()
}

/// `[game] team_livery` (docs/TEAM_LIVERY.md): an event of the player's
/// own team (no driver offer) once the team has a livery; the race puts
/// it on the player and the team mate where the model has a
/// `livery_user` package. The order of the three colours matches the
/// shader's red, green and blue weights [I].
fn team_livery_line(cat: &Catalogue, career: &Career, e: &InProgress) -> String {
    let Some(l) = career.team_livery.filter(|_| e.offer.is_none() && career.team_founded) else {
        return String::new();
    };
    let Some(design) = crate::team_livery::Design::from_choice(&cat.livery_choices, l) else {
        return String::new();
    };
    format!("team_livery = {}\n", design.write())
}

/// `[drive] drift_later_rivals`: the cars the player meets after this match of
/// a Drift GP, should they win. They are loaded with the race, so that the
/// next match starts without a loading screen (crate::next_match).
fn later_rivals(e: &InProgress, mate: Option<i32>) -> Option<String> {
    let later = e.knockout.as_ref()?.rivals_ahead().into_iter().skip(1).filter_map(|i| e.field.get(i));
    let list: Vec<_> = later.map(|c| format!("{}:{}:{}", c.stem, c.livery, c.driver(mate))).collect();
    (!list.is_empty()).then(|| list.join(","))
}

/// `[game] career_dirt` (row 144, docs/CAREER_DAMAGE_CARRY.md): the owned
/// car's carried dirt (0x63D0B0) in a race of the player's own team with a
/// team livery; the race applies it only where the model has a
/// `livery_user` package, as the original carries wear only for a `_user`
/// livery. Nothing for a clean car.
fn career_dirt_line(cat: &Catalogue, career: &Career, e: &InProgress) -> String {
    if career.team_livery.is_none() || e.offer.is_some() || !career.team_founded {
        return String::new();
    }
    let Some(vehicle) = cat.vehicles.values().find(|v| v.stem == e.car) else {
        return String::new();
    };
    let Some(car) = career.cars.iter().find(|c| c.vehicle_id == vehicle.id) else {
        return String::new();
    };
    let dirt = grid_tools::career::carry::maintained(vehicle, &car.carry).dirt.clamp(0., 1.);
    if dirt > 0. { format!("career_dirt = {dirt}\n") } else { String::new() }
}

/// `[game] career_damage`: the owned car's carried deformation snapshot.
/// 0x656F80 restores it for the player's car whenever the team owns the
/// model and the snapshot is valid (0x5E9860), with no livery or offer test
/// [D] (docs/CAREER_DAMAGE_CARRY.md).
fn career_damage_line(cat: &Catalogue, career: &Career, e: &InProgress) -> String {
    cat.vehicles
        .values()
        .find(|v| v.stem == e.car)
        .and_then(|vehicle| career.cars.iter().find(|c| c.vehicle_id == vehicle.id))
        .and_then(|car| car.carry.deformation)
        .map_or(String::new(), |d| format!("career_damage = {}\n", grid_tools::career::carry::snapshot_hex(&d)))
}

/// An own head-to-head event's `_h2h` catch-up config, whatever its
/// discipline (0x5D5530). An offer is never a head-to-head (0x637930 answers
/// false for its kinds 1 and 2).
fn with_event_ai(profile: String, cat: &Catalogue, event_id: i32, offer: bool) -> String {
    if !offer && cat.event(event_id).is_some_and(|event| event.head_to_head) {
        set_key(&profile, "ai", "catchup", Some("h2h"))
    } else {
        profile
    }
}

fn write_next_profile(dir: &Path, cat: &Catalogue, labels: &Labels, career: &Career, e: &InProgress) -> Result<(), String> {
    let next = e.next().ok_or("event finished")?;
    let offer = e.offer.and_then(|id| cat.driver_offers.get(&id));
    let mut profile = if e.field.is_empty() {
        // A test offer runs solo (AUTHORED).
        race_profile(&e.car, &e.field_cars, next, offer.is_some_and(grid_tools::career::rules::is_test_offer))
    } else {
        let mut profile = field_profile(&e.field, next, career.team_mate.as_ref().map(|t| t.driver_id));
        // The series gives a Le Mans race its classes and time limit.
        if let Some(series) = &e.lemans {
            profile = set_key(&profile, "game", "series", Some(series));
        }
        let race = match offer {
            Some(offer) => offer_race(cat, offer),
            None => career_race(cat, e.event_id, next).map(|(format, race)| (format, race.clone())),
        };
        match race {
            Some((format, race)) => {
                // AUTHORED: the clock draws a Midnight Touge's direction.
                let seed = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.subsec_nanos() >> 10);
                let profile = with_competition_format(profile, format, &race, seed);
                let mate = career.team_mate.as_ref().map(|t| t.driver_id);
                match later_rivals(e, mate).filter(|_| format == 4) {
                    Some(later) => set_key(&profile, "drive", "drift_later_rivals", Some(&later)),
                    None => profile,
                }
            }
            None => profile,
        }
    };
    profile = with_event_ai(profile, cat, e.event_id, offer.is_some());
    let rules = options::event_rules(cat, career, e);
    profile = options::with_rules(cat, &profile, rules);
    if rules.first_race() {
        profile = set_key(&profile, "game", "livery", Some("hero"));
        profile = set_key(&profile, "game", "speech_intro_race", Some("on"));
    }
    let points = event_points(cat, e);
    if let Some(points) = &points {
        profile = with_points(&profile, points);
    }
    // The first race opens on its film and then the start, without the
    // grid reveal (flow.bin `c_pre_prerace_video_delay`) [D].
    let introduced_field = !rules.first_race();
    let ordinary = e.lemans.is_some() || cat.event(e.event_id).is_some_and(|event| !event.head_to_head);
    // The results' buttons; a head-to-head ends in its own scene.
    let results = if ordinary {
        let more = if e.results.len() + 1 < e.rounds() { "on" } else { "off" };
        format!("career_results_more_races = {more}\n")
    } else {
        String::new()
    };
    let team = offer.map_or_else(|| career.team_name.clone(), |offer| team_name(cat, offer.team_id, labels));
    let team = team.replace(['\r', '\n'], " ");
    let reveal = if ordinary && introduced_field { "career_grid_reveal = on\n" } else { "" };
    let test = offer.and_then(|offer| crate::race_start::TestTarget::of(offer, career.race_options.star_level))
        .map_or(String::new(), |target| format!("career_test_offer = {target}\n"));
    let mut speech = speech_lines(cat, career, e, next, points.as_deref());
    // The song of a key race (docs/MUSIC_RESEARCH.md §5).
    let ahead = grid_tools::career::music::NextRace {
        event_id: e.event_id,
        offer: e.offer,
        results: &e.results,
        races: e.races.len(),
        settings: &e.settings.unwrap_or_else(|| RaceSettings { star_level: star_level(), ..RaceSettings::default() }),
    };
    if let Some(song) = grid_tools::career::music::key_song(cat, career, &ahead) {
        speech += &format!("race_song = {song}\n");
    }
    let rival = rival_line(cat, e, next, points.as_deref());
    let introduced = introduces(cat, e, e.results.len(), points.as_deref())
        .filter(|_| introduced_field)
        .map_or(String::new(), |(car, reason)| format!("career_introduces = {car} {}\n", reason.speech()));
    let livery = team_livery_line(cat, career, e);
    let dirt = career_dirt_line(cat, career, e);
    let damage = career_damage_line(cat, career, e);
    profile = profile.replacen("[game]\n", &format!("[game]\ncareer_event = {}\n{reveal}{results}results_team = {team}\n{test}{speech}{rival}{introduced}{livery}{dirt}{damage}", e.event_id), 1);
    crate::settings::write_replacing(&dir.join(PROFILE), profile).map_err(|err| err.to_string())?;
    log_line!(
        "drive_career version=1 event=go event_id={} race={} route={} laps={} grid={}",
        e.event_id,
        e.results.len() + 1,
        next.route,
        next.laps,
        next.slot + 1
    );
    Ok(())
}

/// Pays the finished or left event `e` to `career`.
fn pay_event(cat: &Catalogue, career: &mut Career, e: &InProgress, retired: bool) -> Result<Payout, String> {
    let settings = e.settings.unwrap_or_default();
    // Each car's class: the `vehicle_class_id` of its model (AUTHORED: the
    // first vehicle row of the stem; the original reads the driver's livery
    // row, 0x66BBA0). The F424 field has none.
    let class_of = |who: Entrant| {
        let stem = &e.field.iter().find(|f| f.entrant == who)?.stem;
        cat.vehicles.values().find(|v| &v.stem == stem).map(|v| v.class_id)
    };
    if retired {
        apply_retired_event(cat, career, e.event_id, &e.results, &settings)
    } else if let Some(order) = e.knockout.as_ref().and_then(Knockout::order) {
        apply_knockout(cat, career, e.event_id, &e.results, &settings, &order)
    } else {
        apply_event_in_classes(cat, career, e.event_id, &e.results, &settings, &class_of)
    }
}

/// Read-only snapshot for the loader, taken before the destination Career
/// app can consume the race result and remove the finished event.
pub(crate) struct LoadingStandings {
    event: InProgress,
    career: Career,
    /// The event ended with this return: its win is not in the save yet.
    won_now: bool,
}

impl LoadingStandings {
    pub(crate) fn capture(dir: &Path, exit: bool) -> Option<Self> {
        let career = save::load(&dir.join(SAVE)).ok()?;
        let mut event = InProgress::read(&grid_formats::game_fs::read_to_string(dir.join(EVENT)).ok()?).ok()?;
        let running = !event.done();
        if exit {
            let mut out = event.pending_result(&grid_formats::game_fs::read_to_string(dir.join(RESULT)).ok()?, false).ok()??;
            event.classify_result(&mut out, &career);
            event.add(out);
        }
        // The host chooses the loading route. A standings route still needs
        // a collected classification (or the final result captured above).
        let won_now = exit && running && event.done();
        (!event.results.is_empty()).then_some(Self { event, career, won_now })
    }

    /// Original `can_show_loading_standings` (0x4CA6A0). A knockout has them
    /// once its final stands (0x4EC4C0) [D]: Drift GP, Pro Touge and Midnight
    /// Touge, `competition_format.id` 4, 6 and 7 (3, 5 and 6 in the code,
    /// which counts from 0) [D 0x4EF3B0].
    fn points<'a>(&self, cat: &'a Catalogue) -> Option<&'a [i32]> {
        let event = cat.event(self.event.event_id)?;
        // [I] The first race has no event standings: it belongs to no tier of
        // the career and pays nothing.
        let open = knockout::is_knockout(event.competition_format_id)
            && self.event.knockout.as_ref().and_then(Knockout::order).is_none();
        if self.event.offer.is_some() || event.head_to_head || open
            || options::is_first_race(cat, &self.event)
        {
            return None;
        }
        cat.points.get(&event.points_id).map(Vec::as_slice)
    }

    /// The pages before the facts or the rewards: the driver and team
    /// standings, then the Hall of Fame when the event's win moved the player
    /// in it, then what the sponsors made of the last race, for the player and
    /// for a team mate in the standings. The last three follow only the
    /// standings (flow.xml `select_loading_screen`) [D].
    pub(crate) fn pages(&self, cat: &Catalogue, labels: &Labels, player: &str, cars: &CarNames, flags: &BTreeMap<i32, String>) -> Vec<crate::results_art::LoadingBoard> {
        use crate::results_art::LoadingBoard;
        let Some([drivers, teams]) = self.boards(cat, labels, player, cars, flags) else {
            return Vec::new();
        };
        let mate = self.team_mate_raced().then(|| self.team_mate_name(cat)).flatten();
        let fame = self.hall_of_fame(cat, labels, player, &drivers);
        let mut pages = vec![LoadingBoard::Drivers(drivers), LoadingBoard::Teams(teams)];
        pages.extend(fame.map(LoadingBoard::HallOfFame));
        for (name, team_mate) in [(Some(player.to_owned()), false), (mate, true)] {
            pages.extend(name.and_then(|name| self.sponsors(cat, labels, name, team_mate)).map(LoadingBoard::Sponsors));
        }
        pages
    }

    /// The career before the event is paid.
    pub(crate) fn career(&self) -> &Career {
        &self.career
    }

    /// What the event that ended just now does to the reputation, for the
    /// last page before the rewards. A driver offer's update comes first,
    /// and a head-to-head pays none.
    pub(crate) fn reputation(&self, cat: &Catalogue) -> Option<grid_tools::career::reputation::Gain> {
        if !self.won_now || self.event.offer.is_some() || options::is_first_race(cat, &self.event) {
            return None;
        }
        // On a copy: the career itself is paid once, by `collect`.
        let mut after = self.career.clone();
        let payout = pay_event(cat, &mut after, &self.event, false).ok().filter(|p| !p.head_to_head)?;
        grid_tools::career::reputation::Gain::new(cat, &self.career, &after, payout.region?, payout.reputation())
    }

    fn team_mate_raced(&self) -> bool {
        self.event.results.iter().flat_map(|r| &r.order).any(|c| c.entrant == Entrant::TeamMate)
    }

    fn team_mate_name(&self, cat: &Catalogue) -> Option<String> {
        let driver = cat.drivers.get(&self.career.team_mate.as_ref()?.driver_id)?;
        Some(format!("{} {}", driver.first_name, driver.surname).trim().to_owned())
    }

    /// `hof_reward` (rows 0x5136F0, predicate 0x585F70): the first five of
    /// the event's Hall of Fame, when the player won the event just now and
    /// the win moved them in it. Not in a Le Mans tier [D].
    fn hall_of_fame(&self, cat: &Catalogue, labels: &Labels, player: &str, drivers: &crate::post_race::View) -> Option<crate::post_race::View> {
        use grid_tools::career::state::{hall_of_fame, hall_of_fame_moved};
        const LINES: usize = 5;
        let id = self.event.event_id;
        let first = drivers.player_row == Some(1);
        let le_mans = cat.event(id).and_then(|e| cat.tier(e.tier_id)).is_some_and(|t| t.region == Region::LeMans);
        let wins = self.career.event_wins.get(&id).copied().unwrap_or(0) + 1;
        if !self.won_now || !first || le_mans || !hall_of_fame_moved(cat, id, wins) {
            return None;
        }
        let label = |key: &str| labels.get(key).to_owned();
        let mut view = crate::post_race::View {
            title: label("hall_of_fame_screen_title"),
            body: label("hall_of_fame_table_title"),
            table: vec![[
                label("hall_of_fame_table_positions_column"),
                label("hall_of_fame_table_driver_name_column"),
                label("hall_of_fame_table_driver_team_column"),
                String::new(),
                label("hall_of_fame_table_wins_column"),
                String::new(),
            ]],
            ..Default::default()
        };
        for (i, line) in hall_of_fame(cat, id, wins).into_iter().take(LINES).enumerate() {
            let (name, team) = match line.driver_id.and_then(|id| cat.drivers.get(&id)) {
                Some(d) => (format!("{} {}", d.first_name, d.surname).trim().to_owned(), team_name(cat, d.team_id, labels)),
                None => {
                    view.player_row = Some(i + 1);
                    (player.to_owned(), self.own_team(labels))
                }
            };
            view.table.push([(i + 1).to_string(), name, team, String::new(), line.wins.to_string(), String::new()]);
        }
        Some(view)
    }

    /// The sponsors' verdict on the last race for the player or the team
    /// mate, whose sponsors are the same (0x54E580) [D].
    fn sponsors(&self, cat: &Catalogue, labels: &Labels, name: String, team_mate: bool) -> Option<crate::results_art::SponsorUpdate> {
        let lines: Vec<_> = self
            .career
            .sponsor_pay(cat, self.event.results.last()?)
            .into_iter()
            .filter_map(|pay| {
                let offer = cat.sponsor_offer(pay.offer_id)?;
                let met = if team_mate { pay.teammate_met } else { pay.player_met };
                let paid = grid_tools::career::rules::sponsor_race_pay(offer, pay.major, met, false);
                Some(crate::results_art::SponsorLine {
                    // The first of the sponsor's logos [I] (`<file>_%d`, 0x4CB3D0).
                    logo: format!("sponsor_logo_{}_0", cat.sponsors.get(&pay.sponsor_id)?.file),
                    major: if pay.major { labels.get("major_sponsor_objective_identifier").to_owned() } else { String::new() },
                    met,
                    money: paid,
                    reward: if met { cat.money(paid) } else { labels.get("sponsor_objective_failed_report").to_owned() },
                })
            })
            .collect();
        (!lines.is_empty()).then(|| crate::results_art::SponsorUpdate {
            currency: cat.currency.clone(),
            team_mate,
            title: labels.get("sponsor_objectives_update_title").to_owned(),
            name,
            total: labels.get("sponsor_objective_update_total_header").to_owned(),
            lines,
        })
    }

    /// The tree of a knockout with the names and teams on its bars.
    pub(crate) fn tree(&self, cat: &Catalogue, labels: &Labels, player: &str) -> Option<crate::career_tree::Content> {
        let tree = self.event.knockout.clone()?;
        let drivers = self.event.field.iter().map(|f| match f.entrant {
            Entrant::Player => (player.to_owned(), self.own_team(labels)),
            Entrant::TeamMate => (f.name.clone(), self.own_team(labels)),
            Entrant::Ai { team, .. } => (f.name.clone(), team_name(cat, team, labels)),
        });
        Some(crate::career_tree::Content { drivers: drivers.collect(), tree })
    }

    /// The player's team on the standings.
    fn own_team(&self, labels: &Labels) -> String {
        if self.career.team_name.is_empty() { labels.get("default_player_team_name").to_owned() } else { self.career.team_name.clone() }
    }

    /// The tables count their rows: equal points stand on places of their
    /// own, and places and points have two digits [M]. The player's flag is
    /// the globe [M].
    fn boards(&self, cat: &Catalogue, labels: &Labels, player: &str, cars: &CarNames, flags: &BTreeMap<i32, String>) -> Option<[crate::post_race::View; 2]> {
        use crate::post_race::View;
        let points = self.points(cat)?;
        let e = &self.event;
        let label = |key: &str| labels.get(key).to_owned();
        let header = [
            label("post_race_positions_table_positions_column"),
            label("post_race_positions_table_name_column"),
            label("post_race_position_table_team_column"),
            label("post_race_positions_table_vehicle_column"),
            label("post_race_positions_table_points_column"),
            String::new(),
        ];
        let mut drivers = View {
            title: label("driver_event_standings_title"),
            body: label("driver_event_standings_subtitle"),
            table: vec![header.clone()],
            ..View::default()
        };
        let mut teams = View {
            title: label("team_event_standings_title"),
            body: label("team_event_standings_subtitle"),
            table: vec![header],
            ..View::default()
        };
        let team_text = |team| {
            if team == 0 { self.own_team(labels) } else { team_name(cat, team, labels) }
        };
        let mut standings = e.standings(cat, points);
        let rank = standings.last().map_or(0, |row| row.rank + usize::from(row.points != 0));
        let legacy_entrant = |slot| match slot {
            0 => Entrant::Player,
            TEAMMATE_CAR if self.career.team_mate.is_some() => Entrant::TeamMate,
            driver => Entrant::Ai { driver, team: driver },
        };
        let field: Vec<_> = if e.field.is_empty() {
            (0..FIELD as i32).map(legacy_entrant).collect()
        } else {
            e.field.iter().map(|driver| driver.entrant).collect()
        };
        for entrant in field {
            if !standings.iter().any(|r| r.entrant == entrant) {
                standings.push(grid_tools::career::rules::Standing { entrant, points: 0, wins: 0, races: 0, rank });
            }
        }
        let mut team_points = Vec::<(i32, i32)>::new();
        for row in standings {
            let field = e.field.iter().find(|f| f.entrant == row.entrant);
            let (fallback_name, team) = match row.entrant {
                Entrant::Player => (player.to_owned(), 0),
                Entrant::TeamMate => ("Team mate".into(), 0),
                Entrant::Ai { driver, team } => (format!("Car {driver}"), team),
            };
            if row.entrant == Entrant::Player {
                drivers.player_row = Some(drivers.table.len());
            }
            let slot = match row.entrant {
                Entrant::Player => None,
                Entrant::TeamMate => Some(TEAMMATE_CAR),
                Entrant::Ai { driver, .. } => Some(driver),
            };
            let legacy_model = || slot.and_then(|slot| {
                let i = usize::try_from(slot.checked_sub(1)?).ok()?;
                let count = e.field_cars.len().max(1);
                e.field_cars.get(i % count).map(String::as_str).filter(|stem| !stem.is_empty())
            }).unwrap_or(&e.car);
            let stem = field.map_or_else(legacy_model, |f| f.stem.as_str());
            let car = cars.get(stem).cloned().unwrap_or_else(|| {
                grid_tools::car::Car::new(stem).map_or_else(|_| stem.to_owned(), |car| car.label().to_owned())
            });
            let nation = match row.entrant {
                Entrant::Player => None,
                Entrant::TeamMate => self.career.team_mate.as_ref().and_then(|mate| flags.get(&mate.driver_id)),
                Entrant::Ai { driver, .. } => flags.get(&driver),
            };
            drivers.identities.push(crate::post_race::ResultIdentity {
                flag: Some(format!("image_flag_{}", nation.map_or("f_earth", String::as_str))),
                ..Default::default()
            });
            drivers.table.push([
                format!("{:02}", drivers.table.len()),
                // The event file's own name for the player is a placeholder.
                field.filter(|_| row.entrant != Entrant::Player).map_or(fallback_name, |f| f.name.clone()),
                team_text(team),
                car,
                format!("{:02}", row.points),
                String::new(),
            ]);
            match team_points.iter_mut().find(|t| t.0 == team) {
                Some(line) => line.1 += row.points,
                None => team_points.push((team, row.points)),
            }
        }
        // On equal points the player's team stands first, the others as
        // their drivers do [D 0x4EC220, 0x4F8230].
        let mut ranked = team_points;
        ranked.sort_by_key(|&(team, points)| (std::cmp::Reverse(points), team != 0));
        for (team, points) in ranked {
            if team == 0 {
                teams.player_row = Some(teams.table.len());
            }
            let place = format!("{:02}", teams.table.len());
            teams.table.push([place, String::new(), team_text(team), String::new(), format!("{points:02}"), String::new()]);
        }
        Some([drivers, teams])
    }
}

#[cfg(all(test, not(target_os = "android")))]
#[test]
#[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
fn loading_standings_snapshot_uses_latest_classification_without_consuming_it() {
    let root = PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
    let mut cat = Catalogue::load(&root).unwrap();
    let id = cat.events.values().find(|e| !e.head_to_head && e.competition_format_id == 1
        && cat.points.get(&e.points_id).is_some_and(|p| matches!(p.as_slice(), [first, second, ..] if first > second))).unwrap().id;
    let mut event = InProgress::read(&format!(
        "grid-career-event 1\nevent {id}\ncar bmw_si_tour\nfield bmw_si_tour\n\
         race tracks/europe/donington/route_0 1 0 0 1\n\
         entrant p 0 0 bmw_si_tour 0 You\nentrant a 43 2 bmw_si_tour 0 Rival\n",
    )).unwrap();
    let out = RaceOut {
        result: RaceResult {
            order: [Entrant::Ai { driver: 1, team: 0 }, Entrant::Player].map(|entrant| Classified {
                entrant, finished: true, undamaged: true,
            }).to_vec(),
            flashbacks: None,
        },
        wrecked: false,
        settings: RaceSettings::default(),
        best_lap: None,
        top_mph: None,
        distance_m: None,
        deformation: None,
        duel: None,
    };
    let dir = std::env::temp_dir().join(format!("drig-loading-fixture-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    save::store(&dir.join(SAVE), &Career::new()).unwrap();
    std::fs::write(dir.join(EVENT), event.write()).unwrap();
    std::fs::write(dir.join(RESULT), write_race_out(&out)).unwrap();
    assert!(LoadingStandings::capture(&dir, false).is_none());
    let exit = LoadingStandings::capture(&dir, true).unwrap();
    assert_eq!(std::fs::read_to_string(dir.join(RESULT)).unwrap(), write_race_out(&out));
    assert_eq!(InProgress::read(&std::fs::read_to_string(dir.join(EVENT)).unwrap()).unwrap(), event);
    std::fs::write(dir.join(EVENT), exit.event.write()).unwrap();
    let entry = LoadingStandings::capture(&dir, false).unwrap();
    for file in [SAVE, EVENT, RESULT] {
        std::fs::remove_file(dir.join(file)).unwrap();
    }
    std::fs::remove_dir(dir).unwrap();

    let labels = Labels::load(&root);
    let [exit_drivers, exit_teams] = exit.boards(&cat, &labels, "Jo Bloggs", &CarNames::new(), &BTreeMap::new()).unwrap();
    assert_eq!(exit_drivers.table[1][1], "Rival");
    assert_eq!(exit_drivers.table[2][1], "Jo Bloggs");
    assert_eq!(exit_drivers.player_row, Some(2));
    assert_eq!(exit_teams.player_row, Some(2));
    assert!(exit_drivers.table[1][4].parse::<i32>().unwrap() > 0);

    assert_eq!(entry.boards(&cat, &labels, "Jo Bloggs", &CarNames::new(), &BTreeMap::new()).unwrap(), [exit_drivers, exit_teams]);
    event.offer = Some(2);
    assert!(LoadingStandings { event, career: Career::new(), won_now: false }.boards(&cat, &labels, "You", &CarNames::new(), &BTreeMap::new()).is_none());
    cat.events.get_mut(&id).unwrap().head_to_head = true;
    assert!(entry.pages(&cat, &labels, "You", &CarNames::new(), &BTreeMap::new()).is_empty());
    cat.events.get_mut(&id).unwrap().head_to_head = false;
    // Only the bracket events go without; a Drift Battle (3) and a Freestyle
    // Drift (5) are ordinary series.
    for format in 1..=7 {
        cat.events.get_mut(&id).unwrap().competition_format_id = format;
        let none = entry.pages(&cat, &labels, "You", &CarNames::new(), &BTreeMap::new()).is_empty();
        assert_eq!(none, matches!(format, 4 | 6 | 7), "{format}");
    }
}

/// The reputation page counts what the event pays, in the career's own
/// numbers, and leaves the career alone.
#[cfg(all(test, not(target_os = "android")))]
#[test]
#[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
fn the_reputation_page_counts_what_the_event_pays() {
    let root = PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
    let cat = catalogue(&root, &Labels::load(&root), None).unwrap();
    for region in [Region::Europe, Region::UnitedStates, Region::Japan] {
        let of = |e: &&grid_tools::career::data::Event| !e.head_to_head && cat.tier(e.tier_id).is_some_and(|t| t.region == region);
        let id = cat.events.values().filter(of).map(|e| e.id).min().unwrap();
        let mut event = InProgress::read(&format!(
            "grid-career-event 1\nevent {id}\ncar bmw\nfield bmw\nrace tracks/europe/donington/route_0 1 0 0 1\n\
             entrant p 0 0 bmw 0 You\nentrant a 43 2 bmw 0 Rival\n",
        ))
        .unwrap();
        let order = [Entrant::Player, Entrant::Ai { driver: 43, team: 2 }];
        event.results = vec![RaceResult {
            order: order.map(|entrant| Classified { entrant, finished: true, undamaged: true }).to_vec(),
            flashbacks: None,
        }];
        // A few points before the region's Pro licence.
        let limit = cat.ranks[1].reputation_to_unlock;
        let mut career = Career::new();
        career.reputation[region as usize] = limit - 500;
        let mut snapshot = LoadingStandings { event, career: career.clone(), won_now: true };
        let gain = snapshot.reputation(&cat).unwrap();
        assert_eq!(snapshot.career, career);
        let payout = pay_event(&cat, &mut career, &snapshot.event, false).unwrap();
        println!("event {id} {region:?} pays {}", gain.points);
        assert_eq!((gain.points, gain.region), (payout.reputation(), region));
        assert_eq!(gain.before[region as usize] + gain.points, career.reputation[region as usize]);
        assert_eq!(gain.won.map(|l| (l.region, l.rank, l.limit)), Some((region, 1, limit)));
        assert_eq!(gain.burst(), Some(500));
        // Nothing for a licence that is far away, a race in between or an offer.
        snapshot.career.reputation = [0; 5];
        assert!(snapshot.reputation(&cat).is_some_and(|g| g.won.is_none() && g.next.is_some_and(|l| l.rank == 1)));
        snapshot.won_now = false;
        assert!(snapshot.reputation(&cat).is_none());
        (snapshot.won_now, snapshot.event.offer) = (true, Some(2));
        assert!(snapshot.reputation(&cat).is_none());
    }
}

/// The optional pages after the standings: the Hall of Fame only for the win
/// that moves the player, and the sponsors for the player and a team mate who
/// raced.
#[cfg(all(test, not(target_os = "android")))]
#[test]
#[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
fn loading_pages_follow_the_standings() {
    use crate::results_art::LoadingBoard;
    let root = PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
    let labels = Labels::load(&root);
    let cat = catalogue(&root, &labels, None).unwrap();
    for d in cat.legends.values().flatten().filter_map(|l| cat.drivers.get(&l.driver_id)) {
        assert!(!d.first_name.starts_with("leg_") && !d.surname.starts_with("leg_"), "{d:?}");
    }
    // Bay Bridge Trophy: circuit races, five legends.
    let id = 1;
    assert_eq!(cat.legends[&id].len(), 5);
    let event = InProgress::read(&format!(
        "grid-career-event 1\nevent {id}\ncar bmw\nfield bmw\n\
         race tracks/europe/donington/route_0 1 0 0 1\n\
         entrant p 0 0 bmw 0 You\nentrant t 0 0 bmw 0 Mate\nentrant a 43 2 bmw 0 Rival\n",
    ));
    let mut event = match event {
        Ok(event) => event,
        Err(error) => panic!("{error}"),
    };
    let order = |who: &[Entrant]| RaceResult {
        order: who.iter().map(|&entrant| Classified { entrant, finished: true, undamaged: true }).collect(),
        flashbacks: None,
    };
    let rival = Entrant::Ai { driver: 43, team: 2 };
    event.results = vec![order(&[Entrant::Player, rival, Entrant::TeamMate])];
    let mut career = Career::new();
    // A place objective the winner meets and the third misses.
    let offer = |place: i32| {
        cat.events.values().flat_map(|e| &e.sponsor_offers)
            .find(|o| o.objective == grid_tools::career::data::SponsorObjective::FinishingPlace && o.objective_details == place)
            .unwrap().clone()
    };
    let (major, minor) = (offer(1), offer(3));
    career.major_sponsor = Some(major.id);
    career.minor_sponsors[2] = Some(minor.id);
    career.team_mate = Some(grid_tools::career::state::HiredTeamMate { driver_id: 43, winnings_percentage: 10 });
    let mut standings = LoadingStandings { event, career, won_now: true };
    let names = |s: &LoadingStandings| s.pages(&cat, &labels, "Jo Bloggs", &CarNames::new(), &BTreeMap::new()).iter().map(LoadingBoard::name).collect::<Vec<_>>();
    assert_eq!(names(&standings), ["drivers", "teams", "hall_of_fame", "sponsors", "teammate_sponsors"]);
    let pages = standings.pages(&cat, &labels, "Jo Bloggs", &car_names(&root, &labels), &flags(&root));
    // The Car pane of an offer: the maker over the model, as the original's.
    let db = grid_tools::read_database(&root).unwrap();
    let (_, cards, _) = offer_cards(&db, &BTreeMap::new(), &labels);
    let full = car_names(&root, &labels);
    let parted: Vec<_> = cards.iter().filter_map(|(stem, card)| Some((stem, card.names.as_ref()?))).collect();
    assert!(parted.len() > 40, "{}", parted.len());
    assert!(parted.iter().any(|(_, (maker, model))| maker == "FORD" && model == "DORAN JE4"), "{parted:?}");
    for (stem, (maker, model)) in parted {
        assert_eq!(full[stem], format!("{maker} {model}"));
    }
    let LoadingBoard::Drivers(drivers) = &pages[0] else { panic!("{pages:?}") };
    assert!(drivers.table[1][3].contains("320si"), "{:?}", drivers.table);
    let places: Vec<_> = drivers.table[1..].iter().map(|row| row[0].as_str()).collect();
    assert_eq!(places[..2], ["01", "02"], "each row its own place");
    // Nobody with the player's points stands before the player.
    let own = drivers.player_row.unwrap();
    assert!(own == 1 || drivers.table[own - 1][4] != drivers.table[own][4], "{:?}", drivers.table);
    // Teams with equal points stand as their first drivers do.
    let LoadingBoard::Teams(teams) = &pages[1] else { panic!("{pages:?}") };
    let first = |team: &str| drivers.table[1..].iter().position(|row| row[2] == team);
    for (i, pair) in teams.table[1..].windows(2).enumerate() {
        if pair[0][4] == pair[1][4] {
            assert!(teams.player_row == Some(i + 1) || first(&pair[0][2]) < first(&pair[1][2]), "{:?}", teams.table);
        }
    }
    let flags: Vec<_> = drivers.identities.iter().map(|i| i.flag.as_deref().unwrap()).collect();
    assert_eq!(flags.len(), places.len());
    assert_eq!(flags[drivers.player_row.unwrap() - 1], "image_flag_f_earth");
    assert!(flags.iter().any(|flag| *flag != "image_flag_f_earth"), "{flags:?}");
    let [_, _, LoadingBoard::HallOfFame(fame), LoadingBoard::Sponsors(own), LoadingBoard::Sponsors(mate)] = &pages[..] else {
        panic!("{pages:?}")
    };
    // One win is below every legend of this event: five lines without the player.
    assert_eq!((fame.table.len(), fame.player_row), (6, None));
    assert_eq!((own.name.as_str(), own.lines.len()), ("Jo Bloggs", 2));
    assert_eq!((own.lines[0].met, own.lines[0].money), (true, 2 * major.money_reward));
    assert_eq!(own.lines[0].major, labels.get("major_sponsor_objective_identifier"));
    assert_eq!((own.lines[1].met, own.lines[1].money), (true, minor.money_reward));
    assert_eq!((mate.lines[0].met, mate.lines[0].money), (false, 0));
    assert_eq!(mate.lines[0].reward, labels.get("sponsor_objective_failed_report"));
    assert!(mate.lines[1].met);
    // Enough wins to lead the table: the next one changes nothing.
    let most = cat.legends[&id].iter().map(|l| l.wins).max().unwrap();
    standings.career.event_wins.insert(id, most - 1);
    let pages = standings.pages(&cat, &labels, "Jo Bloggs", &CarNames::new(), &BTreeMap::new());
    let LoadingBoard::HallOfFame(fame) = &pages[2] else { panic!("{pages:?}") };
    assert_eq!((fame.player_row, fame.table[1][1].as_str()), (Some(1), "Jo Bloggs"));
    standings.career.event_wins.insert(id, most);
    assert_eq!(names(&standings), ["drivers", "teams", "sponsors", "teammate_sponsors"]);
    // Not while the event is still running, nor without sponsors or a mate.
    standings.career.event_wins.clear();
    standings.won_now = false;
    standings.career.team_mate = None;
    assert_eq!(names(&standings), ["drivers", "teams", "sponsors"]);
    standings.career.major_sponsor = None;
    standings.career.minor_sponsors[2] = None;
    assert_eq!(names(&standings), ["drivers", "teams"]);
}

pub(crate) fn loading_auto() -> bool {
    auto().is_some()
}

/// Leaves out the pages the loading screen has shown.
#[cfg(not(target_os = "android"))]
pub(crate) fn skip_shown_rewards(app: &mut App, shown: crate::loading_screen::Shown) {
    let Some(mut screen) = app.world_mut().get_resource_mut::<Screen>() else { return };
    let seen = |p: &RewardPage| {
        p.on_loading && if matches!(p.reward, Reward::Reputation(_)) { shown.reputation } else { shown.standings }
    };
    if let Page::Rewards(pages, 0) = &mut screen.page
        && pages.iter().any(|p| !seen(p))
    {
        let count = pages.iter().filter(|p| seen(p) && matches!(p.reward, Reward::Reputation(_))).count();
        pages.retain(|p| !seen(p));
        screen.reputation_shown = count > 0;
    }
}

fn route_name(route: &str) -> String {
    let mut parts = route.rsplit('/');
    let r = parts.next().unwrap_or("");
    let t = parts.next().unwrap_or("");
    format!("{t} {r}")
}

#[derive(Resource)]
struct Lookup {
    routes: BTreeMap<i32, String>,
    root: PathBuf,
}

/// Runs the career screen as its own app (`--career-screen`).
pub fn screen(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    match screen_app(args, false)?.run() {
        AppExit::Error(code) => crate::log_out::exit(i32::from(code.get())),
        AppExit::Success => Ok(()),
    }
}

/// Builds the GRID World app without running its event loop.
pub fn screen_app(args: &[String], hosted: bool) -> Result<App, Box<dyn std::error::Error>> {
    let profile = crate::settings::load(args)?;
    let root = match crate::game_root(profile.root.clone()) {
        #[cfg(not(target_os = "android"))]
        Err(error) if error.is::<crate::GameInstallNotFound>() => {
            eprintln!("DRIG: {error}");
            return Ok(crate::event_menu::missing_install_app(hosted, error));
        }
        root => root?,
    };
    println!("game_root path={}", root.display());
    let labels = Labels::load(&root);
    let db = grid_tools::read_database(&root)?;
    let routes = track_routes(&db);
    let cat = catalogue(&root, &labels, profile.nationality.as_deref())?;
    let dir = crate::settings::data_dir().to_path_buf();
    std::fs::create_dir_all(&dir)?;
    let test_drive = options::take_test_drive(&dir.join(PROFILE));
    let returning = dir.join(RESULT).is_file() || test_drive.is_some();
    let save_path = dir.join(SAVE);
    let mut career = if save_path.is_file() {
        save::load(&save_path)?
    } else {
        let mut c = new_career(&cat);
        if crate::dev::var("GRID_CAREER_SEED").as_deref() == Ok("season") {
            seed_season(&cat, &mut c);
        }
        save::store(&save_path, &c)?;
        log_line!("drive_career version=1 event=new_career team_founded={} money={}", c.team_founded, c.money);
        c
    };
    // The diagnostics' events and offers come after the first race.
    career.first_race_done |= auto().is_some_and(|a| a != Auto::FirstRace);
    // A save from before the leaderboards port, or a seeded founded team.
    career.ensure_leaderboards(&cat);
    career.ensure_scenes(&cat);
    let current = match grid_formats::game_fs::read_to_string(dir.join(EVENT)) {
        Ok(text) => Some(InProgress::read(&text)?),
        Err(_) => None,
    };
    // A first race left without a result starts again from the main menu.
    let current = current.filter(|e| returning || !options::is_first_race(&cat, e));
    // Nor does an event whose cars are not in the game now (extra content
    // turned off since).
    let known = |stem: &str| cat.vehicles.values().any(|v| v.stem == stem);
    let current = current.filter(|e| cat.event(e.event_id).is_some() && e.field.iter().all(|f| known(&f.stem)));
    // An event under way still counts its race into the car that drives it.
    if current.is_none() {
        career.park_cars(&cat);
    }
    let saved_unfinished = !returning && current.as_ref().and_then(InProgress::next).is_some();
    let mut screen = Screen::new(cat, career, dir, Labels::load(&root), root.clone());
    screen.current = current;
    screen.saved_unfinished = saved_unfinished;
    screen.aids = crate::front_end::DriverAids::new(profile.assists().unwrap_or_default());
    screen.follow(&crate::pause_menu::initial_options(&profile, None));
    screen.test_layouts = options::test_layouts(&db, &labels);
    screen.names = Names::load(&root, &db, &routes, &labels);
    screen.player = profile.player_label().to_owned();
    screen.player_name = profile.player_name.clone().unwrap_or_else(|| screen.text("default_player_name", "Player One"));
    screen.extra_liveries = mod_liveries(&screen.cat, &root);
    screen.counts = counts();
    if screen.counts {
        let places = crate::achievements::race::Places::read(&db);
        achievements::opened(&screen.dir, &screen.cat, &screen.career, &places);
    }
    let completed = screen.career.game_completed;
    screen.collect()?;
    // The International final won: the credits, then the garage (flow.bin
    // `race_w_ebay_game_complete_video`) [D].
    let credits = !completed && screen.career.game_completed && crate::film::wanted();
    screen.page = screen.landing(screen.page.clone());
    screen.present_team_mates()?;
    if let Some(stem) = &test_drive
        && screen.page == Page::Home
        && let Some(car) = screen.career.cars.iter().position(|c| screen.stem(c.vehicle_id) == *stem)
    {
        screen.page = Page::Car(car);
    }
    screen.refresh_offers(&routes, &labels, &root);
    log_line!(
        "drive_career version=1 event=open money={} reputation={:?} licences={} season={} offers={}",
        screen.career.money,
        screen.career.reputation,
        screen.career.licences(&screen.cat),
        screen.career.season_number,
        screen
            .offers
            .iter()
            .map(|o| format!("{}:{}", o.event_id, o.car))
            .collect::<Vec<_>>()
            .join(",")
    );
    let input_settings = profile.input()?;
    let (actions, pad) = crate::input::load(&root, &input_settings, false)?;
    println!("drive_input {input_settings} pad_preset={pad} menu=on");
    let garage = if hosted {
        let phase = crate::garage_world::career_phase(&screen.career, &screen.cat);
        // Returning from a race must keep the collected page/reward visible;
        // otherwise the main menu (zone 1) opens, GRID World one choice away.
        let zone = if returning && screen.career.first_race_done { 2 } else { 1 };
        match crate::garage_world::prepare(&root, &db, Some(&screen.career), phase, zone)
            .and_then(|garage| crate::hosted_garage_app(
                &root, &profile, garage, crate::garage_world::HostedMenu::MainAndCareer,
            ))
        {
            Ok(app) => {
                log_line!("career_garage event=ready phase={phase} zone={zone:02}");
                Some(app)
            }
            Err(error) => {
                eprintln!("Career garage unavailable: {error}");
                None
            }
        }
    } else {
        None
    };
    let mut app = if let Some(mut app) = garage {
        let phase = crate::garage_world::career_phase(&screen.career, &screen.cat);
        let cards = crate::garage_world::room(&db, phase).and_then(|room| crate::career_cards::install(&mut app, &root, &room));
        screen.cards = cards.is_ok();
        if let Err(error) = cards {
            eprintln!("Car cards unavailable: {error}");
        }
        // A licence is won in a race, and the garage loads after it.
        let scenes = screen.podium_scenes();
        if !scenes.is_empty() {
            let content = Content::new(&screen.career, &screen.cat, &screen.labels, screen.team_title());
            let shown = crate::garage_world::room(&db, phase)
                .and_then(|room| crate::career_podium::install(&mut app, &root, &room, &content, &scenes));
            if let Err(error) = shown {
                eprintln!("Career podium unavailable: {error}");
            }
        }
        app
    } else {
        if screen.saved_unfinished && auto().is_none() {
            screen.page = Page::ResumeEvent;
            screen.cursor = 1;
        }
        let mut app = App::new();
        let (career_mode, career_size) = profile.window_shape(crate::settings::WINDOW_SIZE);
        let plugins = crate::with_profile(DefaultPlugins.set(WindowPlugin {
            // Centred like a supervised race window, or where the last race's
            // window was (transition::window).
            primary_window: Some(crate::transition::window(
                &mut app,
                Window {
                    title: "DRIG - Career".into(),
                    // The player's window preferences (row 147).
                    resolution: career_size.into(),
                    mode: career_mode,
                    position: bevy::window::WindowPosition::Centered(bevy::window::MonitorSelection::Primary),
                    present_mode: profile.present_mode.unwrap_or_default(),
                    ..default()
                },
            )),
            exit_condition: if hosted {
                bevy::window::ExitCondition::DontExit
            } else {
                bevy::window::ExitCondition::OnAllClosed
            },
            ..default()
        }), false);
        #[cfg(target_os = "macos")]
        let plugins = if hosted { plugins } else { plugins.disable::<bevy::gilrs::GilrsPlugin>() };
        let plugins = crate::texture_upload::ui_device(plugins);
        app.add_plugins(if hosted { crate::front_end_host::hosted(plugins, crate::front_end_host::Gpu::Ui) } else { plugins });
        #[cfg(target_os = "macos")]
        if !hosted {
            crate::macos_pad::install(&mut app);
        }
        crate::ui_font::install(&mut app);
        // The frame rate limit and refresh pacing, as on the event menu (the
        // garage app above has them through app_plugins; docs/VRR.md).
        crate::refresh_pace::install(
            &mut app,
            profile.video_refresh_pacing(),
            crate::android_cap(&profile),
            profile.video_fps_limit(),
        );
        crate::rest_pace::install_menu(&mut app);
        app.insert_resource(ClearColor(Color::srgb(0.055, 0.07, 0.095)))
            .add_systems(Startup, spawn_camera);
        app
    };
    // The original's overlay fade (docs/SCREEN_FLOW.md): GRID World fades
    // in from black, and out to "Loading" when a race starts.
    crate::transition::install(&mut app, labels.get("loading"), crate::transition::Start::Screen);
    // The overlay's letterbox bars, as on the event menu (SCREEN_FLOW §1.4).
    crate::transition::borders(&mut app);
    // The screen whooshes and the loading sounds (unprefixed front-end set);
    // `update` plays the widget and popup sounds through the same sink.
    let effects = profile.sound_effects.unwrap_or(crate::pause_menu::Options::default().effects);
    crate::hud_sound::install_front_end(&mut app, &root, effects);
    let music = profile.sound_music.unwrap_or(crate::pause_menu::Options::default().music);
    crate::music_sound::install_menu(&mut app, &root, music);
    let voice_level = profile.sound_speech.unwrap_or(crate::pause_menu::Options::default().speech);
    crate::guide_voice::install(&mut app, &root, voice_level, crate::speech_sound::Voice::of(&profile, &root), &screen.career);
    crate::frame_pacing::install_window_shots(&mut app);
    // The main menu's Options list (Sound, Screen, Advanced, PC Settings; row 411).
    let options_list = crate::pause_menu::PauseMenu::menu_options(
        input_settings.device == crate::input::Device::Wheel,
        crate::pause_menu::initial_options(&profile, Some(&actions)),
    );
    crate::input::install(&mut app, actions);
    // The livery designer's pill carousel under the Team Branding panel.
    let patterns = screen.cat.livery_choices.patterns.iter().map(|p| p.1.clone()).collect();
    crate::livery_carousel::install(&mut app, &root, patterns);
    // The update check and question over the main menu (docs/UPDATES.md),
    // as on Race Day: hosted only (the player start), not in automation.
    if hosted && auto().is_none() && crate::event_menu::auto_ticks().is_none() {
        app.insert_resource(crate::update::config(&profile, screen.dir.join("settings.ini")));
    }
    // The main menu's Options link: PC Settings (rows 411, 423).
    crate::front_font::install(&mut app, &root);
    crate::button_art::install(&mut app, &root);
    let aids = profile.assists().unwrap_or_default();
    crate::front_end::install_options(&mut app, crate::front_end::Video::from_settings(&profile), aids);
    crate::input_options::install(&mut app, &root, &input_settings, false);
    crate::pause_menu::install_menu_options(&mut app, options_list);
    app.configure_sets(Update, crate::front_end::OptionsMenu.after(update));
    crate::menu_panel::install(&mut app, Owner::Page);
    status_bar::install(&mut app, &root);
    if ["GRID_LOOK_FINGERS", "GRID_LOOK_FILM"].iter().any(|name| crate::dev::var_os(name).is_some()) {
        app.add_systems(PreUpdate, look_input::rehearse.before(bevy::input::InputSystems));
    }
    crate::film::install(&mut app, &root, crate::pause_menu::initial_options(&profile, None).effects);
    if credits {
        crate::film::queue(&mut app, crate::film::CREDITS);
    }
    app.insert_resource(screen)
        .insert_resource(Lookup { routes, root })
        .insert_resource(labels)
        .add_systems(PostStartup, spawn)
        .add_systems(Update, voice::speak.after(update).run_if(crate::film::none))
        .add_systems(Update, look_input::look.before(update))
        .add_systems(Update, (update, present_garage, present, livery_carousel)
            .chain().before(crate::garage_world::GarageCameraUpdate));
    Ok(app)
}

const ROWS: usize = 18;

fn spawn_camera(mut commands: Commands) {
    commands.spawn((Camera2d, crate::ViewerCamera));
}

fn spawn(
    mut commands: Commands,
    viewer: Single<Entity, With<crate::ViewerCamera>>,
    menu: Option<Res<crate::garage_menu::Menu>>,
) {
    let camera = *viewer;
    if let Some(menu) = menu {
        for i in 0..menu.main_button_count() {
            commands.spawn((
                UiTargetCamera(camera),
                crate::garage_menu::GarageHit(i),
                Button,
                Node { display: Display::None, position_type: PositionType::Absolute, ..default() },
            ));
        }
    }
}

use crate::garage_menu::OPTIONS_ZONE;

/// What `GRID_CAREER_AUTO` (diagnostics) picks on a page: the walk through
/// GRID World to the target, one page at a time (time for a window shot).
fn auto_action(s: &Screen, target: Auto) -> Action {
    let offer = |id: i32| s.offers.iter().position(|o| o.event_id == id);
    let driver_offer = || match target {
        Auto::Offer(id) => s.driver_offers.iter().position(|o| o.offer_id == id),
        _ => (!s.driver_offers.is_empty()).then_some(0),
    };
    let first = || s.actions().into_iter().next().map_or(Action::Quit, |r| r.1);
    match (&s.page, target) {
        (Page::Home, Auto::FirstRace) if !s.career.first_race_done => Action::FirstRace,
        (Page::OffRoadAsk, _) => first(),
        (Page::SeasonStart | Page::SeasonEnd | Page::Rankings { season_end: true, .. } | Page::TeamName(_), _) => {
            first()
        }
        (Page::Home, Auto::Season) if s.career.team_founded && s.career.team_livery.is_none() => {
            Action::Go(Page::Team)
        }
        (Page::Home, Auto::Season) if s.lemans_pending() => Action::Go(Page::LeMans),
        (Page::Team, Auto::Season) => match s.livery_draft() {
            Some(l) if s.career.team_livery.is_none() => Action::Go(Page::Livery(l)),
            _ => Action::Go(Page::Home),
        },
        (Page::Livery(l), Auto::Season) if Some(*l) == s.livery_draft() => Action::CycleLivery(LiveryPart::Pattern),
        (Page::Livery(l), Auto::Season) => Action::PaintTeam(*l),
        (Page::LeMans, Auto::Season) => Action::Go(Page::ConfirmSkipLeMans),
        (Page::ConfirmSkipLeMans, Auto::Season) => Action::RefuseLeMans,
        (Page::LeMans, Auto::Event(_)) => Action::Go(Page::Events(Region::LeMans)),
        (Page::LeMans, Auto::Offer(_) | Auto::FirstOffer) => Action::Go(Page::DriverOffers),
        (Page::Home, _) if s.current.is_some() => Action::Go(Page::Event),
        // A head-to-head comes back without reward pages.
        (Page::Home, Auto::Event(_)) if s.rewarded.is_some() => Action::Quit,
        (Page::Home, Auto::Event(id)) if offer(id).is_some() => Action::Go(Page::Regions),
        (Page::Home, Auto::Offer(_) | Auto::FirstOffer) if driver_offer().is_some() => {
            Action::Go(Page::DriverOffers)
        }
        (Page::Regions, Auto::Event(id)) => s.event_region(id).map_or(Action::Quit, |_| Action::Go(s.events_page(id))),
        (Page::Events(_) | Page::ExtraEvents(_), Auto::Event(id)) => offer(id).map_or(Action::Quit, |i| Action::Go(Page::Details(i))),
        (Page::Details(i), _) => Action::Go(Page::Cars(*i)),
        (Page::Cars(i), _) => s
            .actions()
            .into_iter()
            .map(|r| r.1)
            .find(|a| matches!(a, Action::Go(Page::Options(_))))
            .or_else(|| {
                // The cheapest new car of the event the team can afford.
                let o = s.offers.get(*i)?;
                o.field_cars
                    .iter()
                    .filter_map(|stem| s.event_vehicle(o.event_id, stem))
                    .filter(|v| v.purchasable && v.purchase_price <= s.career.money)
                    .min_by_key(|v| v.purchase_price)
                    .map(|v| Action::BuyNew(v.id))
            })
            .unwrap_or(Action::Quit),
        (Page::DriverOffers, _) if s.offers_first() && s.current.is_some() => Action::Go(Page::Event),
        (Page::DriverOffers, Auto::Event(_) | Auto::Season | Auto::FirstRace) if s.offers_first() => Action::Quit,
        (Page::DriverOffers, _) => driver_offer().map_or(Action::Quit, |i| Action::Go(Page::OfferDetails(i))),
        (Page::OfferDetails(i), _) => Action::Go(Page::Options(Entry::Offer(*i))),
        (Page::Options(entry), _) => Action::Enter(entry.clone()),
        (Page::Event, _) if s.current.as_ref().is_some_and(|e| e.next().is_some()) => Action::NextRace,
        (Page::Rewards(pages, at), _) if at + 1 < pages.len() => Action::Continue,
        // After an own event back to GRID World, which quits.
        (Page::Rewards(..), Auto::Event(_)) => Action::Continue,
        (
            Page::Home | Page::Event | Page::Rewards(..) | Page::Regions | Page::Events(_) | Page::ExtraEvents(_) | Page::ConfirmSkipLeMans,
            _,
        ) => Action::Quit,
        _ => Action::Go(Page::Home),
    }
}

/// The garage's Options (`optionsmain`) and its Driving page [D
/// `system/states.bin`, `system/flow.bin`]: each button opens the page of
/// the port that has its settings; Back goes one screen up.
fn options_menu(
    screen: &mut Screen,
    nav: &mut Nav,
    clicks: &Query<(&Interaction, &crate::garage_menu::GarageHit), Changed<Interaction>>,
    camera: &mut crate::garage_world::GarageCamera,
    garage: &mut crate::garage_menu::Menu,
    options: Option<&mut crate::front_end::FrontEnd>,
    labels: &Labels,
) {
    use crate::{garage_menu::{DRIVING, DRIVING_FEEDBACK, PC_SETTINGS}, pause_menu::Setup, pc_settings::{Category, Setting}};
    let mut moved = garage.step(OPTIONS_ZONE, nav.up, nav.down);
    if *nav == Nav::default()
        && let Some((_, hit)) = clicks.iter().find(|(state, _)| **state == Interaction::Pressed)
        && let Some(activate) = garage.press_main(hit.0)
    {
        nav.select = activate;
        moved = !activate;
    }
    let left = nav.back || nav.pause;
    if left || nav.select || moved {
        screen.message.clear();
    }
    if left {
        if garage.deeper() || camera.enter_zone(1, false) {
            garage.open(None, true);
        }
    } else if nav.select && let (Some(link), Some(front)) = (garage.selected_link(OPTIONS_ZONE).map(str::to_owned), options) {
        log_line!("drive_career version=1 event=options_menu link={link}");
        match link.as_str() {
            "driving" => {
                let keyboard = front.input.device == crate::input::Device::Keyboard;
                garage.open(Some(if keyboard { DRIVING } else { DRIVING_FEEDBACK }), false);
            }
            "osd" => front.ask_setup(Setup::Screen),
            "graphicspc" => front.open_page(Category::Graphics, None),
            "sound" => front.ask_setup(Setup::Sound),
            PC_SETTINGS => front.open_settings(),
            "driveraids" => front.open_aids(),
            "controllersetup" => front.open_page(Category::Keys, None),
            "ffb" => front.open_page(Category::Controls, Some(Setting::Input(crate::input_options::Row::Feedback))),
            "advsetup" => front.ask_setup(Setup::Advanced),
            // The profile is row 573.
            _ => screen.message = format!("{}: not in DRIG yet", labels.get("options_menu_profile_options_button_title")),
        }
    }
    let cues = crate::hud_sound::menu_cue(nav, nav.select || left, moved, false, false);
    screen.sounds.extend(cues);
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn update(
    mut screen: ResMut<Screen>,
    lookup: Res<Lookup>,
    labels: Res<Labels>,
    (mut actions, mut pointer, mut commands, film): (
        ResMut<crate::input::Actions>,
        Pointer,
        Commands,
        Option<Res<crate::film::HoldsInput>>,
    ),
    main_clicks: Query<(&Interaction, &crate::garage_menu::GarageHit), Changed<Interaction>>,
    time: Res<Time<Real>>,
    mut fade: ResMut<crate::transition::Fade>,
    mut keys: MessageReader<bevy::input::keyboard::KeyboardInput>,
    mut done: Local<bool>,
    mut auto_wait: Local<f32>,
    sink: Option<Res<crate::hud_sound::HudSink>>,
    mut camera: Option<ResMut<crate::garage_world::GarageCamera>>,
    mut garage: Option<ResMut<crate::garage_menu::Menu>>,
    updates: Option<Res<crate::update::Config>>,
    (mut options, chosen): (Option<ResMut<crate::front_end::FrontEnd>>, Option<Res<crate::pause_menu::PauseMenu>>),
    (mut rankings, mut pages, mut designer, mut cards): (
        Option<ResMut<crate::garage_menu::rankings::Rankings>>,
        Option<ResMut<crate::garage_menu::pages::Pages>>,
        Option<ResMut<crate::garage_menu::designer::Designer>>,
        Option<ResMut<crate::career_cards::Cards>>,
    ),
) {
    let mut pointed = pointer.read(Owner::Page);
    // In-app update (docs/UPDATES.md), as on Race Day: the health report of
    // a new version (the main menu is the player start's first screen), the
    // daily check and the question once per run over the main menu.
    crate::update::tick(updates.as_deref(), time.elapsed_secs());
    if *done || !fade.accepts_menu_input() {
        keys.clear();
        return;
    }
    // The Options overlay (front_end::install_options) has the input.
    if options.as_deref().is_some_and(|o| o.busy()) {
        keys.clear();
        return;
    }
    if let Some(menu) = chosen.as_deref() {
        screen.follow(&menu.values);
    }
    if let Some(config) = updates.as_deref()
        && screen.on_front()
        && crate::update::ask_due(config)
    {
        screen.page = Page::UpdateAsk;
        screen.cursor = 0;
        screen.sounds.extend(crate::hud_sound::overlay_cue(false, true));
        log_line!("drive_career version=1 event=update_prompt");
    }
    let mut repeat = screen.repeat;
    let mut nav: Nav = crate::pause_menu::nav(&actions, &mut repeat, time.delta_secs());
    screen.repeat = repeat;
    // A right click must not leave a page that offers no way back.
    pointed.nav.back &= screen.goes_back();
    nav = pointed.merge(nav, &mut actions);
    if screen.showroom.viewing {
        keys.clear();
        match camera.as_deref_mut().filter(|camera| camera.presenting()) {
            Some(camera) if nav.select || nav.back || nav.pause || pointed.line.is_some() => camera.skip(),
            Some(_) => {}
            None => screen.showroom.viewing = false,
        }
        return;
    }
    if let Some(camera) = camera.as_deref_mut()
        && screen.play_scenes(camera)
    {
        keys.clear();
        return;
    }
    if let (Some(camera), Some(garage)) = (camera.as_deref_mut(), garage.as_deref_mut())
        && camera.zone() == OPTIONS_ZONE
    {
        keys.clear();
        options_menu(&mut screen, &mut nav, &main_clicks, camera, garage, options.as_deref_mut(), &labels);
        crate::hud_sound::drain(&mut screen.sounds, sink.as_deref());
        return;
    }
    if let (Some(camera), Some(garage)) = (camera.as_deref_mut(), garage.as_deref_mut())
        && camera.zone() == 1 && !screen.page.saved_event_prompt()
    {
        keys.clear();
        // Diagnostics GRID_CAREER_AUTO: GRID World after 3 s, as the player
        // enters it from the main menu.
        if auto().is_some() {
            *auto_wait += time.delta_secs();
            if *auto_wait >= 3. && garage.select_link(1, "career") {
                *auto_wait = 0.;
                nav.select = true;
            }
        }
        let mut moved = garage.step(1, nav.up, nav.down);
        if nav == Nav::default()
            && let Some((_, hit)) = main_clicks.iter().find(|(state, _)| **state == Interaction::Pressed)
            && let Some(activate) = garage.press_main(hit.0)
        {
            nav.select = activate;
            moved = !activate;
        }
        if nav.back || nav.pause {
            act(&mut screen, Action::Go(Page::ExitAsk), &mut fade, &mut done, &lookup, &labels);
            screen.sounds.extend(crate::hud_sound::overlay_cue(false, true));
        } else if nav.select {
            if let Some(link) = garage.selected_link(1) {
                log_line!("drive_career version=1 event=main_menu link={link}");
            }
            match garage.selected_link(1) {
                Some("career") if !screen.career.first_race_done => {
                    let begin = screen.begin();
                    let asks = begin != Action::FirstRace;
                    act(&mut screen, begin, &mut fade, &mut done, &lookup, &labels);
                    if asks {
                        screen.sounds.extend(crate::hud_sound::overlay_cue(false, true));
                    }
                }
                Some("career") => {
                    // The automation keeps driving the saved event (as the
                    // text pages, which skip the question under it).
                    if screen.saved_unfinished && auto().is_none() {
                        act(&mut screen, Action::Go(Page::ResumeEvent), &mut fade, &mut done, &lookup, &labels);
                        screen.sounds.extend(crate::hud_sound::overlay_cue(false, true));
                    } else if camera.enter_zone(2, false) {
                        garage.open(None, false);
                        let page = if screen.current.is_some() { Page::Event } else { screen.page.clone() };
                        act(&mut screen, Action::Go(page), &mut fade, &mut done, &lookup, &labels);
                    }
                }
                Some("free_race") => {
                    #[cfg(not(target_os = "android"))]
                    fade.leave(crate::transition::Next::Code(CAREER_RACE_DAY as u8),
                        crate::transition::Speed::Quick, "garage_race_day");
                }
                Some("exit") => {
                    act(&mut screen, Action::Go(Page::ExitAsk), &mut fade, &mut done, &lookup, &labels);
                    screen.sounds.extend(crate::hud_sound::overlay_cue(false, true));
                }
                // The original's Options, a screen of the garage. A garage
                // without that zone has the plain list (row 411).
                Some("options") if options.is_some() => {
                    screen.message.clear();
                    if camera.enter_zone(OPTIONS_ZONE, false) {
                        garage.open(None, false);
                    } else if let Some(options) = options.as_deref_mut() {
                        options.ask_options_list();
                    }
                }
                Some(link) => screen.message = format!("{}: not in DRIG yet", labels.get(&format!("main_menu_{link}_button_title"))),
                None => {}
            }
        } else if moved {
            screen.message.clear();
        }
        let cues = crate::hud_sound::menu_cue(&nav, nav.select, moved, false, false);
        screen.sounds.extend(cues);
        crate::hud_sound::drain(&mut screen.sounds, sink.as_deref());
        return;
    }
    if let Page::TeamName(typed) = &mut screen.page {
        type_name(typed, keys.read());
        // Letters type: P (Pause) and the numpad's menu keys do not act.
        nav.up = false;
        nav.down = false;
        nav.pause = false;
    } else {
        keys.clear();
    }
    screen.tidy_bench();
    if screen.designing() && !screen.page.popup() {
        let pressed = designer.as_deref_mut().and_then(|designer| designer.pointed());
        // The page's parts come in when the camera has arrived.
        if camera.as_deref().is_some_and(|c| c.moving() || c.zone() != crate::garage_menu::designer::ZONE) {
            return;
        }
        let mut action = screen.design(&nav, designers::Hold::read(&actions), pressed, time.delta_secs());
        if let Some(target) = auto() {
            *auto_wait += time.delta_secs();
            if *auto_wait >= 3. {
                *auto_wait = 0.;
                action = Some(auto_action(&screen, target));
            }
        }
        if let Some(action) = action {
            let pressed = action.clone();
            act(&mut screen, action, &mut fade, &mut done, &lookup, &labels);
            let popup = screen.page.popup();
            sounds(&mut screen.sounds, &nav, Some(&pressed), false, false, popup, sink.as_deref());
        } else {
            crate::hud_sound::drain(&mut screen.sounds, sink.as_deref());
        }
        return;
    }
    if screen.car_page() {
        let pressed = cards.as_deref_mut().and_then(|cards| cards.pointed());
        // The cards come in when the camera has arrived.
        if camera.as_deref().is_some_and(|c| c.moving() || !matches!(c.zone(), crate::career_cards::ZONE | crate::career_cards::VIEW_ZONE)) {
            return;
        }
        screen.rest_car(time.delta_secs());
        if nav.button3 && let Some(camera) = camera.as_deref_mut() {
            screen.view_car(camera);
        }
        let mut action = screen.choose_car(&nav, pressed);
        if let Some(target) = auto() {
            *auto_wait += time.delta_secs();
            if *auto_wait >= 3. {
                *auto_wait = 0.;
                action = Some(auto_action(&screen, target));
            }
        }
        if let Some(action) = action {
            let pressed = action.clone();
            act(&mut screen, action, &mut fade, &mut done, &lookup, &labels);
            let popup = screen.page.popup();
            sounds(&mut screen.sounds, &nav, Some(&pressed), false, false, popup, sink.as_deref());
        } else {
            crate::hud_sound::drain(&mut screen.sounds, sink.as_deref());
        }
        panel_sound::play_frame(&mut screen, time.delta_secs(), sink.as_deref());
        return;
    }
    let garage_words = garage.is_some() && screen.garage_words();
    let main_menu = nav.back || nav.pause
        || nav.select && screen.page != Page::Home && screen.actions().get(pointed.line.unwrap_or(screen.cursor)).is_some_and(|r| r.1 == Action::Quit);
    if garage.is_some() && screen.on_front() && main_menu {
        if let Some(camera) = camera.as_deref_mut()
            && camera.enter_zone(1, false)
        {
            if let Some(garage) = garage.as_deref_mut() {
                garage.open(None, true);
            }
            screen.message.clear();
            screen.cursor = 0;
        }
        sounds(&mut screen.sounds, &nav, Some(&Action::Quit), false, false, false, sink.as_deref());
        return;
    }
    let garage_moved = garage.as_deref_mut().filter(|_| garage_words).is_some_and(|menu| {
        let mut moved = menu.step(2, nav.up, nav.down);
        if nav == Nav::default()
            && let Some((_, hit)) = main_clicks.iter().find(|(state, _)| **state == Interaction::Pressed)
            && let Some(activate) = menu.press_main(hit.0)
        {
            nav.select = activate;
            moved = !activate;
        }
        moved
    });
    // The garage's table of a Rankings page: the keys move the chosen entry.
    let table = rankings.as_deref_mut().filter(|_| matches!(screen.page, Page::Rankings { .. }));
    let in_table = table.is_some();
    let mut table_moved = false;
    if let Some(table) = table {
        let (pressed, scroll) = table.pointed();
        let on = |way: bool| i32::from(way);
        // Left and right turn a whole table (AUTHORED).
        let by = on(nav.down) - on(nav.up) + (on(nav.right) - on(nav.left)) * RANK_ROWS as i32;
        let to = match screen.page {
            Page::Rankings { top, .. } => pressed.map(|row| top + row),
            _ => None,
        };
        table_moved = screen.rank_move(by, to, scroll);
        if nav.button3 && let Some((id, _)) = screen.rank_find()
            && let Page::Rankings { board, season_end, .. } = screen.page
        {
            let found = screen.rank_page(board, id, season_end);
            table_moved |= found != screen.page;
            screen.page = found;
        }
        if table_moved {
            screen.message.clear();
        }
        screen.cursor = 0;
    }
    let rows = if garage_words || in_table { Vec::new() } else { screen.actions() };
    // Select lists the car from any of the three terms.
    let listing = screen.ebay_page() && matches!(screen.page, Page::SellEbay(..));
    let n = rows.len().max(1) - usize::from(listing);
    let mut chosen = None;
    let cursor_before = screen.cursor;
    let popup_before = screen.page.popup();
    if let Some(line) = pointed.line {
        screen.cursor = line;
    }
    // A press on another board chooses it, on the chosen one opens it.
    // On an open one a press on its board goes on, on a tab turns its panes.
    {
        use crate::garage_menu::pages::Pressed;
        match (pages.as_deref_mut().and_then(|pages| pages.pointed()), &screen.page) {
            (Some(Pressed::Choice(board)), Page::DriverOffers) if board < n => {
                nav.select = screen.cursor == board;
                screen.cursor = board;
            }
            (Some(Pressed::Choice(board)), Page::OfferDetails(open)) if board == *open => nav.select = true,
            (Some(Pressed::Tab(tab)), Page::OfferDetails(_)) => screen.offer_tab = tab,
            (None, Page::OfferDetails(_)) if nav.left != nav.right => screen.offer_tab = usize::from(nav.right),
            (Some(pressed), Page::TeamMate) => nav.select |= screen.mate_pressed(pressed),
            (Some(Pressed::Choice(car)), Page::Ebay(_)) if car < n => {
                nav.select = screen.cursor == car;
                screen.cursor = car;
            }
            (Some(pressed), Page::Options(_) | Page::Aids(_)) => screen.option_pressed(pressed, &mut nav),
            (Some(Pressed::Choice(row)), Page::SellEbay(..)) => screen.cursor = row,
            (Some(Pressed::Arrow(row, left)), Page::SellEbay(..)) => {
                screen.cursor = row;
                (nav.left, nav.right) = (left, !left);
            }
            _ => {}
        }
    }
    if screen.page == Page::TeamMate {
        screen.compare(&actions, nav.button4);
    }
    screen.chosen_car();
    if nav.button3 && matches!(screen.page, Page::Options(_)) && let Some(camera) = camera.as_deref_mut() {
        screen.view_car(camera);
    }
    if nav.button4 && screen.help_prompt().is_some() {
        screen.help = true;
    }
    if nav.up {
        screen.cursor = (screen.cursor + n - 1) % n;
    }
    if nav.down {
        screen.cursor = (screen.cursor + 1) % n;
    }
    if screen.page.yes_no() && nav.left != nav.right {
        screen.cursor = 1 - screen.cursor;
    }
    screen.cursor = screen.cursor.min(n - 1);
    // Left/Right step a value: a Team Branding part along its carousel, a
    // filter of the team mate search round its choices.
    let side = match (rows.get(screen.cursor).map(|r| &r.1), nav.left != nav.right) {
        (Some(Action::CycleLivery(part)), true) => {
            let s = &mut *screen;
            match &mut s.page {
                Page::Livery(l) => Some(step_livery(l, *part, if nav.left { -1 } else { 1 }, &s.cat.livery_choices)),
                _ => None,
            }
        }
        (Some(action @ (Action::CycleRegion | Action::CycleFee | Action::CycleShare)), true) => {
            screen.turn_filter(action, nav.left);
            Some(true)
        }
        (Some(Action::Step(choice)), true) => {
            let before = screen.career.race_options;
            screen.step_choice(*choice, nav.left);
            // The difficulty stops at its ends.
            Some(*choice != Choice::Difficulty || screen.career.race_options != before)
        }
        _ => None,
    };
    if nav.button3 && matches!(screen.page, Page::Aids(_)) {
        screen.undo_aids();
    }
    if nav.select {
        chosen = if garage_words {
            garage.as_deref().and_then(|menu| menu.selected_link(2)).and_then(|link| match screen.page {
                Page::Team => screen.team_action(link),
                _ => screen.home_action(link),
            })
        } else if in_table {
            // After a season Continue leads on; else a row opens nothing.
            matches!(screen.page, Page::Rankings { season_end: true, .. })
                .then(|| screen.actions().into_iter().next()).flatten().map(|r| r.1)
        } else if listing {
            rows.last().map(|r| r.1.clone())
        } else {
            rows.get(screen.cursor).map(|r| r.1.clone())
        };
    }
    // Select searches with the filters as they are; a click on a line of the
    // text page turns that filter.
    if nav.select && pointed.line.is_none() && matches!(chosen, Some(Action::CycleRegion | Action::CycleFee | Action::CycleShare)) {
        chosen = Some(Action::FindMates);
    }
    if nav.button3 && crate::film::wanted() && let Some(film) = screen.explain_discipline(true) {
        commands.insert_resource(crate::film::Queued(film));
    }
    if nav.button3 && screen.page == Page::TeamMate && matches!(rows.first(), Some((_, Action::OpenMateSearch))) {
        chosen = Some(Action::OpenMateSearch);
    }
    if nav.button4 && in_table {
        chosen = screen.rank_hireable().map(Action::RankHire);
    }
    if (nav.back || nav.pause) && screen.page == Page::TeamMate && screen.step_back() {
        chosen = None;
    } else if nav.back || nav.pause {
        chosen = Some(match (&screen.page, screen.parent()) {
            (_, Some(page)) => Action::Go(page),
            (Page::Rewards(..), None) => Action::Continue,
            (Page::Event, None) => Action::Go(Page::Home),
            _ => Action::Quit,
        });
    }
    // Diagnostics GRID_CAREER_AUTO: each page acts by itself after 3 s (time
    // for a screenshot).
    if chosen.is_none()
        && film.is_none()
        && let Some(target) = auto()
    {
        *auto_wait += time.delta_secs();
        if *auto_wait >= 3. {
            *auto_wait = 0.;
            chosen = Some(auto_action(&screen, target));
        }
    }
    let Some(action) = chosen else {
        let moved = garage_moved || !in_table && screen.cursor != cursor_before;
        screen.sounds.extend(in_table.then(|| table_cue(&nav, table_moved)).flatten());
        if let Some(changed) = side {
            screen.sounds.extend(crate::hud_sound::menu_cue(&nav, false, false, changed, true));
        }
        sounds(&mut screen.sounds, &nav, None, moved, popup_before, popup_before, sink.as_deref());
        panel_sound::play_frame(&mut screen, time.delta_secs(), sink.as_deref());
        return;
    };
    // The press's widget sound follows its action, the popup's after the
    // page it lands on is known (below).
    let pressed = action.clone();
    if let (Action::UpdateAnswer(yes), Some(config)) = (&action, updates.as_deref()) {
        crate::update::answer(*yes, config);
    }
    // The next page waits under the film.
    if matches!(action, Action::Go(Page::Cars(_) | Page::Options(_)))
        && crate::film::wanted()
        && let Some(film) = screen.explain_discipline(false)
    {
        commands.insert_resource(crate::film::Queued(film));
    }
    act(&mut screen, action, &mut fade, &mut done, &lookup, &labels);
    if popup_before && pressed == Action::Abandon && screen.current.is_none()
        && let Some(camera) = camera.as_deref_mut()
        && camera.zone() == 1
    {
        camera.enter_zone(2, false);
    }
    let popup_after = screen.page.popup();
    sounds(&mut screen.sounds, &nav, Some(&pressed), false, popup_before, popup_after, sink.as_deref());
    panel_sound::play_frame(&mut screen, time.delta_secs(), sink.as_deref());
}

/// The widget and popup sounds of one input frame (`hud_sound::menu_cue`,
/// `overlay_cue`; the list widget 0x490F40, the itemflow 0x49DA70, the
/// screen back 0x479930, `ScreenOverlay` 0x49CFA0 / 0x4936A0), played now.
/// A row that cycles a value (region, fee, sponsor slot, livery part) is an
/// itemflow step; every other action is an activate, or a back when Back
/// was pressed. Mouse clicks play the key cues (F772 [I]).
fn sounds(
    queue: &mut Vec<grid_tools::hud_audio::Cue>,
    nav: &Nav,
    action: Option<&Action>,
    moved: bool,
    popup_before: bool,
    popup_after: bool,
    sink: Option<&crate::hud_sound::HudSink>,
) {
    queue.extend(step_cues(nav, action, moved, popup_before, popup_after));
    crate::hud_sound::drain(queue, sink);
}

/// The sound of a step in the garage's rankings, which is not the menus' own.
fn table_cue(nav: &Nav, moved: bool) -> Option<grid_tools::hud_audio::Cue> {
    use grid_tools::hud_audio::Cue;
    if moved {
        Some(Cue::LeaderboardMove)
    } else {
        (nav.up || nav.down || nav.left || nav.right).then_some(Cue::DeadEnd)
    }
}

/// The cues of [`sounds`], in order.
fn step_cues(
    nav: &Nav,
    action: Option<&Action>,
    moved: bool,
    popup_before: bool,
    popup_after: bool,
) -> Vec<grid_tools::hud_audio::Cue> {
    let value = action.is_some_and(Action::steps);
    if matches!(action, Some(Action::RandomiseLivery)) {
        // The button plays its own sample, no activate (0x5043F0).
        return vec![grid_tools::hud_audio::Cue::Randomize];
    }
    let place = action.is_some() && !value;
    let mut cues: Vec<_> = crate::hud_sound::menu_cue(nav, place, moved, value, false).into_iter().collect();
    cues.extend(crate::hud_sound::overlay_cue(popup_before, popup_after));
    cues
}

/// Carries out a chosen action; a race start or Quit fades the screen out.
fn act(
    screen: &mut Screen,
    action: Action,
    fade: &mut crate::transition::Fade,
    done: &mut bool,
    lookup: &Lookup,
    labels: &Labels,
) {
    screen.message.clear();
    let result = match action {
        Action::Go(page) => {
            if let Page::Ebay(of) = page {
                screen.refresh_used(of);
            }
            let page = screen.landing(page);
            // `cant_sell_last_vehicle`: the car's page stays.
            if matches!(page, Page::SellConfirm(_) | Page::SellEbay(..)) && !screen.career.can_sell() {
                screen.message = screen.text("cant_sell_last_vehicle_subtitle", "You cannot sell your last car.");
                return;
            }
            log_line!("drive_career version=1 event=page page={}", page_name(&page));
            // Finding and paging keep the cursor on its row.
            let same = matches!((&screen.page, &page),
                (Page::Rankings { board: a, .. }, Page::Rankings { board: b, .. }) if a == b);
            let kept = screen.keep_options();
            // Race Options opens on Go To Race (`active_default`) [D]; back from
            // Driver Assists the cursor is on that row again.
            let aids = matches!(screen.page, Page::Aids(_)).then(|| Action::Go(screen.page.clone()));
            // Back from an offer, its board is the chosen one; back from the
            // question before a hire, its driver.
            let offer = match (&screen.page, &page) {
                (Page::SponsorSlot(slot) | Page::SponsorClear(slot) | Page::SponsorSwap(slot) | Page::SponsorNone(slot), Page::Sponsors) => Some(*slot),
                (Page::MateHire(driver), Page::TeamMate) => Some(screen.result_place(*driver)),
                (Page::OfferDetails(i), Page::DriverOffers) => Some(*i),
                (Page::DriverOffers, Page::OfferDetails(_)) => {
                    screen.offer_tab = 0;
                    None
                }
                _ => None,
            };
            let from = std::mem::replace(&mut screen.page, page);
            screen.pill = None;
            if !same {
                screen.cursor = match screen.page {
                    Page::Cars(_) | Page::Garage if screen.cards => screen.first_card(&from),
                    Page::Options(_) | Page::TestTrack(_) if aids.is_some() => {
                        screen.actions().iter().position(|(_, a)| Some(a) == aids.as_ref()).unwrap_or(0)
                    }
                    Page::Options(_) => screen.actions().len() - 1,
                    Page::DriverOffers | Page::TeamMate | Page::Sponsors => offer.unwrap_or(0),
                    _ => usize::from(screen.page.yes_no()),
                };
            }
            kept.map(|()| false)
        }
        Action::Enter(entry) => screen.enter(entry, &lookup.routes).map(|()| true),
        Action::FirstRace => screen.start_first_race(&lookup.routes).map(|()| true),
        Action::OffRoad(yes) => {
            use grid_tools::career::OffRoad;
            screen.career.off_road = if yes { OffRoad::Yes } else { OffRoad::No };
            log_line!("drive_career version=1 event=off_road answer={yes}");
            screen.save().and_then(|()| screen.start_first_race(&lookup.routes)).map(|()| true)
        }
        Action::Step(choice) => {
            screen.step_choice(choice, false);
            Ok(false)
        }
        Action::NextRace => screen.go().map(|()| true),
        Action::Abandon => screen.abandon().map(|()| false),
        Action::Continue => {
            screen.page = match std::mem::replace(&mut screen.page, Page::Home) {
                Page::Rewards(pages, at) if at + 1 < pages.len() => Page::Rewards(pages, at + 1),
                _ => screen.landing(Page::Home),
            };
            log_line!("drive_career version=1 event=page page={}", page_name(&screen.page));
            screen.cursor = 0;
            Ok(false)
        }
        Action::BuyNew(vehicle) => {
            let s = &mut *screen;
            s.career.buy_car(&s.cat, vehicle).and_then(|()| s.save()).map(|()| {
                let price = s.cat.vehicles.get(&vehicle).map_or(0, |v| v.purchase_price);
                log_line!(
                    "drive_career version=1 event=bought vehicle={vehicle} price={price} money={}",
                    s.career.money
                );
                s.message = format!("Bought a new {} for {}.", s.car_name(vehicle), s.cat.money(price));
                if price != 0 {
                    s.earn(&[Achievement::FirstWheels]);
                }
                false
            })
        }
        Action::SellCar(i) => {
            let s = &mut *screen;
            let vehicle = s.career.cars.get(i).map(|c| c.vehicle_id);
            let paid = s.career.cars.get(i).map_or(0, |c| c.paid);
            s.career.sell_car(&s.cat, i).and_then(|price| s.save().map(|()| price)).map(|price| {
                let vehicle = vehicle.unwrap_or(0);
                log_line!(
                    "drive_career version=1 event=sold vehicle={vehicle} price={price} money={}",
                    s.career.money
                );
                s.message = format!("Sold the {} for {}.", s.car_name(vehicle), s.cat.money(price));
                if achievements::profit(paid, price) {
                    s.earn(&[Achievement::PowerSeller]);
                }
                s.page = Page::Garage;
                s.cursor = 0;
                false
            })
        }
        Action::CarLivery(vehicle, livery) => screen.set_car_livery(vehicle, livery),
        Action::BuyUsed(i) => {
            let s = &mut *screen;
            match s.used.get(i).cloned() {
                Some(u) => s.career.buy_used(&s.cat, &u).and_then(|()| s.save()).map(|()| {
                    log_line!(
                        "drive_career version=1 event=ebay_bought vehicle={} price={} money={}",
                        u.vehicle_id,
                        u.price,
                        s.career.money
                    );
                    s.message = format!("Bought a used {} for {}.", s.car_name(u.vehicle_id), s.cat.money(u.price));
                    if u.price != 0 {
                        s.earn(&[Achievement::FirstWheels]);
                    }
                    let of = match s.page {
                        Page::Ebay(of) => of,
                        _ => None,
                    };
                    s.refresh_used(of);
                    if let (true, Some(i)) = (s.cards, of) {
                        s.page = Page::Cars(i);
                        s.cursor = s.car_left;
                    }
                    false
                }),
                None => Ok(false),
            }
        }
        Action::WashCar(i) => {
            let s = &mut *screen;
            s.career.wash_car(i).and_then(|()| s.save()).map(|()| {
                s.message = s.text("wash_vehicle_confirm_subtitle", "Your car has been washed.");
                log_line!("drive_career version=1 event=washed car={i}");
                false
            })
        }
        Action::ListCar(i) => {
            let s = &mut *screen;
            match s.career.cars.get(i).cloned() {
                Some(car) => {
                    let Page::SellEbayConfirm(_, terms) = s.page else { return };
                    let (start, fixed, duration) = (terms.start, terms.fixed, terms.events);
                    s.career.list_on_ebay(&s.cat, i, start, fixed, duration).and_then(|()| s.save()).map(|()| {
                        log_line!(
                            "drive_career version=1 event=ebay_listed vehicle={} start={start} fixed={fixed} duration={duration}",
                            car.vehicle_id
                        );
                        s.message = format!("{} listed on eBay.", s.car_name(car.vehicle_id));
                        s.page = Page::Garage;
                        s.cursor = 0;
                        false
                    })
                }
                None => Ok(false),
            }
        }
        Action::OpenMateSearch => {
            screen.open_search();
            Ok(false)
        }
        Action::FindMates => {
            screen.run_search();
            Ok(false)
        }
        Action::CycleRegion | Action::CycleFee | Action::CycleShare => {
            screen.turn_filter(&action, false);
            Ok(false)
        }
        Action::Hire(driver) => screen.hire_mate(driver).map(|()| false),
        Action::RankHire(driver) => screen.rank_hire(driver),
        Action::PlaceSponsor(slot, offer) => {
            let s = &mut *screen;
            s.career.place_in_slot(offer, slot).and_then(|()| s.save()).map(|()| {
                s.bench.flips += 1;
                s.page = Page::Sponsors;
                s.cursor = slot;
                false
            })
        }
        Action::SwapSponsors(from, to) => {
            let s = &mut *screen;
            s.career.swap_sponsor_slots(from, to);
            s.save().map(|()| {
                s.bench.flips += u32::from(from != to);
                s.page = Page::Sponsors;
                s.cursor = to;
                false
            })
        }
        Action::ClearSponsorSlot(slot) => {
            let s = &mut *screen;
            s.career.clear_sponsor_slot(slot);
            s.save().map(|()| {
                s.bench.flips += 1;
                s.page = Page::Sponsors;
                s.cursor = slot;
                false
            })
        }
        Action::EndSeason => {
            let s = &mut *screen;
            if s.career.end_season(&s.cat) {
                s.save().map(|()| {
                    log_line!(
                        "drive_career version=1 event=season_ended season={} event_wins={} money_won={} reputation_earned={}",
                        s.career.season_number,
                        s.career.previous_totals.event_wins,
                        s.career.previous_totals.money,
                        s.career.previous_totals.reputation
                    );
                    s.page = Page::SeasonStart;
                    log_line!("drive_career version=1 event=page page={}", page_name(&s.page));
                    s.cursor = 0;
                    false
                })
            } else {
                s.page = s.landing(Page::Home);
                s.cursor = 0;
                Ok(false)
            }
        }
        Action::RefuseLeMans => {
            let s = &mut *screen;
            s.career.refuse_lemans();
            s.save().map(|()| {
                log_line!("drive_career version=1 event=lemans_refused season={}", s.career.season_number);
                s.page = s.landing(Page::Home);
                log_line!("drive_career version=1 event=page page={}", page_name(&s.page));
                s.cursor = 0;
                false
            })
        }
        Action::NameTeam(name) => {
            let s = &mut *screen;
            let first = s.career.team_name.is_empty();
            s.career.team_name = name;
            s.save().map(|()| {
                log_line!("drive_career version=1 event=team_named name={:?}", s.career.team_name);
                // The founded team's look comes next (`present_f_main_livery_designer`) [D].
                s.page = match s.livery_draft() {
                    Some(l) if first && s.career.team_livery.is_none() => {
                        s.on_way_in = true;
                        Page::Livery(l)
                    }
                    _ if first => s.landing(Page::Home),
                    _ => Page::Team,
                };
                log_line!("drive_career version=1 event=page page={}", page_name(&s.page));
                s.cursor = 0;
                false
            })
        }
        Action::CycleLivery(part) => {
            let s = &mut *screen;
            if let Page::Livery(l) = &mut s.page {
                next_livery(l, part, &s.cat.livery_choices);
            }
            Ok(false)
        }
        Action::RandomiseLivery => {
            let s = &mut *screen;
            if let Page::Livery(l) = &mut s.page {
                // AUTHORED: the seed is the clock's (the original's generator
                // state was not traced).
                let seed = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(1, |d| d.subsec_nanos() ^ d.as_secs() as u32);
                randomise_livery(l, &s.cat.livery_choices, &mut grid_tools::series::Mt::new(seed));
            }
            Ok(false)
        }
        Action::PaintTeam(l) => {
            let s = &mut *screen;
            s.career.team_livery = Some(l);
            s.save().map(|()| {
                log_line!(
                    "drive_career version=1 event=team_livery pattern={} colours={},{},{} number={}",
                    l.pattern,
                    l.colours[0],
                    l.colours[1],
                    l.colours[2],
                    l.number
                );
                s.page = if s.on_way_in { s.landing(Page::Home) } else { Page::Team };
                log_line!("drive_career version=1 event=page page={}", page_name(&s.page));
                s.cursor = 0;
                false
            })
        }
        // Answered in `update`, which holds the update config.
        Action::UpdateAnswer(_) => {
            screen.page = screen.landing(Page::Home);
            screen.cursor = 0;
            Ok(false)
        }
        Action::Quit => {
            *done = true;
            log_line!("drive_career version=1 event=quit");
            // The original's `fade_to_black_quickest` back to the front end.
            fade.leave(crate::transition::Next::Close, crate::transition::Speed::Quick, "career_quit");
            return;
        }
    };
    if let Err(error) = screen.present_team_mates() {
        warn!("career: {error}");
    }
    let unlocks = screen.unlock_lines();
    if !unlocks.is_empty() {
        let message = std::mem::take(&mut screen.message);
        screen.message = std::iter::once(message).filter(|m| !m.is_empty()).chain(unlocks).collect::<Vec<_>>().join(" ");
    }
    match result {
        Ok(true) => {
            *done = true;
            // Out to "Loading" while the race starts (transition.rs).
            fade.leave(
                crate::transition::Next::Code(CAREER_GO as u8),
                crate::transition::Speed::Quick,
                "career_go",
            );
        }
        Ok(false) => {
            screen.refresh_offers(&lookup.routes, labels, &lookup.root);
        }
        Err(e) => {
            warn!("career: {e}");
            log_line!("drive_career version=1 event=refused error={e:?}");
            screen.message = format!("Error: {e}");
        }
    }
}

/// A page's name in the log (`event=page`).
fn page_name(page: &Page) -> String {
    match page {
        Page::Events(r) => format!("events:{r:?}"),
        Page::ExtraEvents(tier) => format!("extra_events:{tier}"),
        Page::Details(i) | Page::Cars(i) | Page::OfferDetails(i) | Page::Car(i) => {
            format!("{}:{i}", format!("{page:?}").split('(').next().unwrap_or("?").to_lowercase())
        }
        Page::Ebay(of) => format!("ebay:{of:?}"),
        Page::Rewards(pages, at) => format!("rewards:{at}/{}", pages.len()),
        Page::TeamName(_) => "team_name".into(),
        Page::Livery(_) => "livery".into(),
        Page::LiveryUndo(_) => "livery_undo".into(),
        Page::SeasonEnd => "season_end".into(),
        Page::Rankings { board, top, .. } => format!("rankings:{}:{top}", format!("{board:?}").to_lowercase()),
        Page::RankHire(top) => format!("rank_hire:{top}"),
        Page::MateHire(driver) => format!("mate_hire:{driver}"),
        Page::SeasonStart => "season_start".into(),
        Page::Options(_) => "race_options".into(),
        Page::Aids(_) => "driver_assists".into(),
        Page::TestTrack(car) => format!("test_track:{car}"),
        Page::LeMans => "lemans".into(),
        Page::ConfirmSkipLeMans => "confirm_skip_lemans".into(),
        Page::SellConfirm(i) => format!("sell_confirm:{i}"),
        Page::SellEbayConfirm(i, _) => format!("sell_ebay_confirm:{i}"),
        Page::SellEbay(i, _) => format!("sell_ebay:{i}"),
        Page::ResumeEvent => "resume_event".into(),
        Page::DiscardEvent => "discard_event".into(),
        Page::UpdateAsk => "update_ask".into(),
        Page::OffRoadAsk => "off_road_ask".into(),
        Page::ExitAsk => "exit_ask".into(),
        _ => format!("{page:?}").to_lowercase(),
    }
}

/// Typed text on the team name keyboard: printable ASCII letters, digits,
/// spaces and `-.&'`, up to `TEAM_NAME_MAX`; Backspace deletes (AUTHORED
/// character set).
fn type_name<'a>(typed: &mut String, keys: impl Iterator<Item = &'a bevy::input::keyboard::KeyboardInput>) {
    use bevy::input::ButtonState;
    use bevy::input::keyboard::KeyCode;
    for k in keys.filter(|k| k.state == ButtonState::Pressed) {
        if k.key_code == KeyCode::Backspace {
            typed.pop();
            continue;
        }
        for c in k.text.as_deref().unwrap_or_default().chars() {
            if typed.chars().count() < TEAM_NAME_MAX
                && (c.is_ascii_alphanumeric() || " -.&'".contains(c))
                && !(c == ' ' && typed.is_empty())
            {
                typed.push(c);
            }
        }
    }
}

/// The next choice of a livery part, after the last the first.
fn next_livery(l: &mut TeamLivery, part: LiveryPart, choices: &grid_tools::career::LiveryChoices) {
    fn next(ids: impl Iterator<Item = i32> + Clone, current: i32) -> i32 {
        let first = ids.clone().next().unwrap_or(current);
        ids.skip_while(|&id| id != current).nth(1).unwrap_or(first)
    }
    match part {
        LiveryPart::Pattern => l.pattern = next(choices.patterns.iter().map(|p| p.0), l.pattern),
        LiveryPart::Colour(c) => l.colours[c] = next(choices.colours.iter().map(|x| x.0), l.colours[c]),
        LiveryPart::Number => l.number = next(choices.numbers.iter().map(|n| n.0), l.number),
    }
}

/// Steps a livery part `delta` choices along its table (in `order`) as the
/// designer's carousels do (CarouselBase update 0x500E40, index `order` − 1,
/// 0x4C97B0): no wrap, an end holds and plays `dead_end`. Returns whether
/// the choice changed; an id not in the table moves to the first choice.
fn step_livery(l: &mut TeamLivery, part: LiveryPart, delta: i32, choices: &grid_tools::career::LiveryChoices) -> bool {
    fn step(ids: Vec<i32>, current: &mut i32, delta: i32) -> bool {
        let Some(last) = ids.len().checked_sub(1) else {
            return false;
        };
        let to = match ids.iter().position(|&id| id == *current) {
            Some(at) => (at as i64 + i64::from(delta)).clamp(0, last as i64) as usize,
            None => 0,
        };
        let changed = ids[to] != *current;
        *current = ids[to];
        changed
    }
    match part {
        LiveryPart::Pattern => step(choices.patterns.iter().map(|p| p.0).collect(), &mut l.pattern, delta),
        LiveryPart::Colour(c) => step(choices.colours.iter().map(|x| x.0).collect(), &mut l.colours[c], delta),
        LiveryPart::Number => step(choices.numbers.iter().map(|n| n.0).collect(), &mut l.number, delta),
    }
}

/// The main menu's Randomise (0x5043F0): pattern, number and the three
/// colours, in that order, each the choice at `range(0, count)` of its table
/// in `order` (0x4CF9E0, 0x4CFA10, 0x4CFA40).
fn randomise_livery(l: &mut TeamLivery, choices: &grid_tools::career::LiveryChoices, rng: &mut grid_tools::series::Mt) {
    let mut pick = |ids: Vec<i32>, current: &mut i32| {
        if !ids.is_empty() {
            *current = ids[rng.range(0, ids.len() as u32) as usize];
        }
    };
    pick(choices.patterns.iter().map(|p| p.0).collect(), &mut l.pattern);
    pick(choices.numbers.iter().map(|n| n.0).collect(), &mut l.number);
    for c in 0..3 {
        pick(choices.colours.iter().map(|x| x.0).collect(), &mut l.colours[c]);
    }
}

/// The text of the team standings and the Hall of Fame (the drivers and
/// the sponsors have lines of their own).
fn board_text(board: crate::results_art::LoadingBoard) -> Option<(String, Vec<String>)> {
    use crate::results_art::LoadingBoard as B;
    let (B::Teams(view) | B::HallOfFame(view)) = board else { return None };
    let lines = view.table.iter().skip(1).map(|[place, name, team, _, count, _]| {
        let who = [name.as_str(), team].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(", ");
        format!("    {place:>2}. {who} - {count}")
    });
    Some((format!("{} - {}", view.title, view.body), lines.collect()))
}

/// The title of the page of unlocked cars, the founded team and eBay sales.
const TEAM_NEWS: &str = "Team News";

/// An event given up from the pause menu leads straight to GRID World: no
/// standings, reputation or bank page [M]. DRIG's own Team News stays, which
/// says what the season's step sold.
fn pages_after_giving_up(mut pages: Vec<RewardPage>) -> Vec<RewardPage> {
    pages.retain(|page| page.title == TEAM_NEWS);
    pages
}

/// The screens after an event in the original's order (drivers', teams'
/// standings, Hall of Fame, the player's and the team mate's sponsors,
/// reputation, bank, new sponsor offers; a driver offer's update in place
/// of the standings and sponsors) [V 27 December 2026], then the team news
/// and the eBay messages. Empty screens are left out, the reputation's when
/// none was earned. `text(key, fallback)` gives a title.
pub fn reward_pages(
    text: impl Fn(&str, &str) -> String,
    standings: Vec<(String, Vec<String>)>,
    sponsors: [Vec<(String, i64)>; 2],
    objective: Option<bool>,
    head_to_head: bool,
    t: PayoutText,
    ebay: Vec<String>,
) -> Vec<RewardPage> {
    let mut pages = Vec::new();
    let mut page = |title: String, lines: Vec<String>, reward: Reward| {
        if !lines.is_empty() {
            pages.push(RewardPage { title, lines, reward, on_loading: false });
        }
    };
    let boards = !standings.is_empty();
    for (title, lines) in standings {
        page(title, lines, Reward::Quiet);
    }
    let sponsor_title = text("sponsor_objectives_update_title", "Sponsor Objectives");
    for (lines, whose) in sponsors.into_iter().zip(["", "Team Mate"]) {
        let (lines, money) = lines.into_iter().unzip();
        let title = if whose.is_empty() { sponsor_title.clone() } else { format!("{sponsor_title} - {whose}") };
        page(title, lines, Reward::Sponsors(money));
    }
    if let Some(met) = objective {
        // The offer's total is its wages and reward, the bank's first rows.
        let total = t.bank_rows.iter().take(2).sum();
        let mut lines = vec![format!("Objective: {}", if met { "achieved" } else { "failed" })];
        lines.extend(t.bank.iter().take(2).cloned());
        page(text("do_update_screen_title", "Driver Offer Update"), lines, Reward::Offer(total));
    }
    // A head-to-head pays no reputation [V 0x6788D0].
    if !head_to_head && t.points > 0 {
        page(
            text("eos_rep_earned_header", "Reputation Earned:").trim_end_matches(':').to_owned(),
            t.reputation,
            Reward::Reputation(t.points),
        );
    }
    // Nor a bank page: the race's closing scene leads straight on [V recorded].
    if !head_to_head {
        page(text("bank_rewards_screen_title", "Bank Account"), t.bank, Reward::Bank(t.bank_rows));
    }
    page(text("rewards_sponsors_title", "New Sponsor Offers"), t.sponsors, Reward::Quiet);
    page(TEAM_NEWS.into(), [t.news, ebay].concat(), Reward::Quiet);
    // What the loading screen shows before the rewards where it can
    // (`LoadingStandings::pages`).
    for page in &mut pages {
        page.on_loading = match page.reward {
            Reward::Reputation(_) => objective.is_none(),
            Reward::Offer(_) | Reward::Bank(_) => false,
            _ => boards,
        };
        if matches!(page.reward, Reward::Reputation(_) | Reward::Bank(_)) {
            break;
        }
    }
    pages
}

/// The carousel of the livery part under the cursor (docs/LIVERY_CAROUSEL.md).
fn carousel_view(
    l: &TeamLivery,
    part: LiveryPart,
    choices: &grid_tools::career::LiveryChoices,
) -> crate::livery_carousel::View {
    use crate::livery_carousel::{Kind, View};
    match part {
        LiveryPart::Pattern => View::of(Kind::Pattern, choices, l.pattern),
        LiveryPart::Colour(c) => View::of(Kind::Colour, choices, l.colours[c]),
        LiveryPart::Number => View::of(Kind::Number, choices, l.number),
    }
}

/// Shows the carousel on the Team Branding page, below the panel.
fn livery_carousel(
    screen: Res<Screen>,
    camera: Option<Res<crate::garage_world::GarageCamera>>,
    mut shown: ResMut<crate::livery_carousel::Shown>,
) {
    let view = match &screen.page {
        Page::Livery(l) if !screen.designing() && !crate::settings::diagnostics().livery_carousel_off && !screen.behind_scene(camera.as_deref()) => Some(
            screen
                .actions()
                .get(screen.cursor)
                .and_then(|a| match a.1 {
                    Action::CycleLivery(part) => Some(part),
                    _ => None,
                })
                .map(|part| carousel_view(l, part, &screen.cat.livery_choices)),
        ),
        _ => None,
    };
    let view = view.flatten();
    if shown.view != view {
        shown.view = view;
    }
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn present_garage(
    mut screen: ResMut<Screen>,
    camera: Option<ResMut<crate::garage_world::GarageCamera>>,
    menu: Option<ResMut<crate::garage_menu::Menu>>,
    rankings: Option<ResMut<crate::garage_menu::rankings::Rankings>>,
    pages: Option<ResMut<crate::garage_menu::pages::Pages>>,
    (designer, cards, repaint, floor): (
        Option<ResMut<crate::garage_menu::designer::Designer>>,
        Option<ResMut<crate::career_cards::Cards>>,
        Option<ResMut<crate::garage_repaint::Repaint>>,
        Option<ResMut<crate::garage_floor::Floor>>,
    ),
    options: Option<Res<crate::front_end::FrontEnd>>,
    mut painted: Local<Option<TeamLivery>>,
    mut parked: Local<Option<String>>,
    mut turned: Local<(u8, bool)>,
    mut zoomed: Local<bool>,
) {
    let (Some(mut camera), Some(mut menu)) = (camera, menu) else { return };
    // A move to another zone leaves the pages' camera by itself.
    // So does a scene: it has its own camera and ends at the zone's.
    let scene = screen.behind_scene(Some(&camera));
    let screen = &mut *screen;
    // The parked cars wear the livery on the bench, else the team's.
    if let (Some(mut repaint), Some(livery)) = (repaint, screen.livery_on_show())
        && *painted != Some(livery)
    {
        *painted = Some(livery);
        match crate::garage_cars::Team::wear(&screen.cat.livery_choices, livery) {
            Ok(wear) => repaint.want(wear),
            Err(error) => warn!("career: {error}"),
        }
    }
    // The car of the card on show, in the team's look.
    match floor {
        Some(mut floor) => {
            if *parked != screen.showroom.asked
                && let (Some(car), Some(livery)) = (&screen.showroom.asked, screen.livery_on_show())
            {
                parked.clone_from(&screen.showroom.asked);
                match crate::garage_cars::Team::wear(&screen.cat.livery_choices, livery) {
                    Ok(wear) => floor.want(car, wear),
                    Err(error) => warn!("career: {error}"),
                }
            } else if !floor.busy() {
                camera.release();
            }
        }
        None => camera.release(),
    }
    let mut case = None;
    if let Some(mut cards) = cards {
        use crate::career_cards::{VIEW_ZONE, ZONE};
        let view = screen.car_view();
        // The garage's own way there and back is through View Cars' zone.
        let to = match &view {
            Some(view) if view.garage => VIEW_ZONE,
            None if !screen.cars_zone() => 2,
            _ => ZONE,
        };
        let way: &[u8] = match (camera.zone(), to) {
            (from, to) if from == to || !matches!(from, 2 | VIEW_ZONE | ZONE) => &[],
            (2, ZONE) => &[VIEW_ZONE, ZONE],
            (ZONE, 2) => &[VIEW_ZONE, 2],
            (_, VIEW_ZONE) => &[VIEW_ZONE],
            (_, ZONE) => &[ZONE],
            _ => &[2],
        };
        if !scene && !way.is_empty() {
            let there = way.iter().all(|&zone| camera.enter_zone(zone, false));
            // A garage without that way keeps the text pages.
            screen.cards = there || to == 2 && screen.cards;
        }
        let there = camera.zone() == to && !camera.moving() && !scene;
        // The way to View Cars ends before the region page.
        case = (there && to == VIEW_ZONE).then_some(cards.camera);
        cards.show(view.filter(|_| there));
    }
    if let Some(mut designer) = designer {
        use crate::garage_menu::designer::ZONE;
        let to = if screen.page.designer() { ZONE } else { 2 };
        if matches!(camera.zone(), 2 | ZONE) && !scene && camera.zone() != to {
            // A garage without the way there keeps the text pages.
            screen.designers = camera.enter_zone(to, false) || to == 2 && screen.designers;
        }
        let view = screen.designer_view().filter(|_| camera.zone() == ZONE && !camera.moving() && !scene);
        camera.orbit = screen.orbit().filter(|_| view.is_some()).and_then(|(glyph, turn)| designer.turned(glyph, turn));
        designer.show(view);
    }
    if scene || turned.0 != camera.zone() {
        *turned = (camera.zone(), false);
        *zoomed = false;
    }
    if !scene
        && let Some(sub) = screen.turns(camera.zone(), options.is_some_and(|o| o.busy()))
    {
        // An open offer has its glyph's own camera.
        let page = pages.as_ref().and_then(|pages| pages.camera()).filter(|_| sub).or(case);
        let moved = match page {
            Some(page) if !*zoomed => camera.set_page_camera(&page),
            None if *zoomed || sub != turned.1 => camera.set_screen_camera(if sub { "_sub" } else { "" }),
            _ => false,
        };
        if moved {
            turned.1 = sub;
            *zoomed = page.is_some();
        }
    }
    let in_main = matches!(camera.zone(), 1 | OPTIONS_ZONE);
    menu.visible = !scene && (in_main || screen.garage_words());
    if let Some(mut rankings) = rankings {
        rankings.show(screen.rank_table().filter(|_| !in_main && !scene));
    }
    if let Some(mut pages) = pages {
        let there = !screen.cars_zone() || camera.zone() == crate::career_cards::ZONE && !camera.moving();
        pages.show(screen.glyph_page().filter(|_| !in_main && !scene && there));
    }
    // A page over My Team leaves its words, so that they come back at the
    // button that opened it.
    match screen.page {
        Page::Team if !in_main => menu.show(Some(crate::garage_menu::TEAM)),
        Page::Home if camera.zone() == 2 => menu.show(None),
        _ => {}
    }
    menu.asleep = screen.page.popup();
}

/// The page, where the garage's 3D words do not stand for it.
fn present(
    screen: Res<Screen>,
    camera: Option<Res<crate::garage_world::GarageCamera>>,
    menu: Option<Res<crate::garage_menu::Menu>>,
    (rankings, pages): (
        Option<Res<crate::garage_menu::rankings::Rankings>>,
        Option<Res<crate::garage_menu::pages::Pages>>,
    ),
    actions: Option<Res<crate::input::Actions>>,
    mut painter: Painter,
) {
    let main = camera.as_ref().is_some_and(|c| c.zone() == 1);
    let options = camera.as_ref().is_some_and(|c| c.zone() == OPTIONS_ZONE);
    let table = rankings.is_some() && !main && !options && matches!(screen.page, Page::Rankings { .. });
    let glyphs = pages.is_some() && !main && !options && !screen.page.popup() && screen.glyph_page().is_some();
    let designing = screen.designing() && !screen.page.popup();
    let cards = screen.car_page();
    let words = table || glyphs || designing || cards || camera.is_some() && menu.is_some_and(|m| m.visible) && !screen.page.saved_event_prompt();
    let device = actions.map(|a| a.menu_device()).unwrap_or_default();
    // Under the garage's words: the button hints, and in the main menu what a
    // choice answered, or a found update, which is installed from Race Day
    // (its update row).
    let foot = || {
        let update = || crate::update::row().map(|row| format!("Race Day: {row}"));
        let note = Some(screen.message.clone()).filter(|m| !m.is_empty()).or_else(|| update().filter(|_| main)).filter(|_| main || options || table || designing || cards || screen.page == Page::TeamMate || screen.option_page());
        let mut prompts = vec![Prompt::new(Key::Select, screen.text("default_buttontext_select", "Select"))];
        if !main {
            let (key, fallback) = match screen.page {
                // Options opens over whichever career page waits behind it.
                _ if options => ("default_buttontext_back", "Back"),
                Page::Home => ("career_menu_buttontext_back", "Main Menu"),
                Page::DriverOffers if screen.parent().is_none() => ("career_menu_buttontext_back", "Main Menu"),
                _ => ("default_buttontext_back", "Back"),
            };
            prompts.push(Prompt::new(Key::Back, screen.text(key, fallback)));
        }
        prompts.extend(screen.help_prompt().filter(|_| glyphs));
        prompts.extend(screen.view_prompt().filter(|_| cards && !main && !options));
        if matches!(screen.page, Page::OfferDetails(_)) {
            prompts[0].text = screen.text("enter_event_text", "Enter");
            prompts.extend(screen.film_prompt());
        } else if designing {
            let there = camera.as_ref().is_some_and(|c| c.zone() == crate::garage_menu::designer::ZONE && !c.moving());
            prompts = if there { screen.design_prompts() } else { Vec::new() };
        } else if glyphs && screen.page == Page::TeamMate {
            prompts = screen.mate_prompts();
        } else if glyphs && screen.option_page() {
            prompts = screen.option_prompts();
        } else if matches!(screen.page, Page::SellEbay(..)) {
            prompts[0].text = screen.text("ebay_sell_select_overlay", "List on eBay");
        } else if glyphs && !matches!(screen.page, Page::DriverOffers | Page::Ebay(_)) {
            prompts.truncate(1);
            prompts[0].text = screen.text("default_buttontext_continue", "Continue");
        }
        if table {
            // As the original's own screens: Back, find, hire; after a
            // season Continue first, and Back only on the teams'.
            if matches!(screen.page, Page::Rankings { season_end: true, .. }) {
                prompts[0].text = screen.text("default_buttontext_continue", "Continue");
                prompts.truncate(1 + usize::from(screen.goes_back()));
            } else {
                prompts.remove(0);
            }
            prompts.extend(screen.rank_find().map(|(_, label)| Prompt::new(Key::Button3, label)));
            prompts.extend(screen.rank_hireable().map(|_| {
                Prompt::new(Key::Button4, screen.text("driver_leaderboard_purchase_driver", "Hire driver"))
            }));
        }
        let help = if glyphs && screen.option_page() { screen.option_help() } else { String::new() };
        Sheet { body: note.unwrap_or_default(), help, prompts, foot: true, ..Sheet::default() }
    };
    let page = if screen.behind_scene(camera.as_deref()) {
        // View Car's picture has hints of its own (AUTHORED).
        camera.as_ref().is_some_and(|c| c.may_look()).then(|| screen.look_sheet())
    } else {
        Some(if words { foot() } else { screen.sheet() })
    };
    painter.show(Owner::Page, page, device);
}

#[cfg(test)]
mod tests {
    use super::*;
    use grid_tools::career::apply_event;

    fn out(order: &[i32], aids_off: bool) -> RaceOut {
        RaceOut {
            result: RaceResult {
                order: order.iter().map(|&c| classified(&c.to_string()).unwrap()).collect(),
                flashbacks: None,
            },
            wrecked: false,
            settings: RaceSettings {
                star_level: star_level(),
                traction_control: !aids_off,
                steering_assist: !aids_off,
                braking_assist: !aids_off,
                manual_gears: aids_off,
                ..RaceSettings::default()
            },
            best_lap: None,
            top_mph: None,
            distance_m: None,
            deformation: None,
            duel: None,
        }
    }

    /// The garage's scenes on the way into the career, each once, with the
    /// page behind them out of sight and saved as seen.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn the_garage_shows_its_scenes_once() {
        let root = PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let cat = Catalogue::load(&root).unwrap();
        let dir = std::env::temp_dir().join(format!("grid-scenes-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut s = Screen::new(cat, Career::new(), dir.clone(), Labels::default(), root.clone());
        let mut camera = crate::garage_world::GarageCamera::load(&root, crate::garage_world::DATABASE, "garage_01", 2).unwrap();
        // The licence it will win.
        let mut winner = s.career.clone();
        winner.reputation[Region::Europe as usize] = 97_500;
        let content = Content::new(&winner, &s.cat, &s.labels, String::new());
        let scene = GarageScene::EuropePro;
        let glyph = scene.licence().and_then(|(region, rank)| box_name(region, rank)).unwrap();
        camera.pans = crate::career_podium::flights(&root, "garage_01", &content, &[(glyph, scene.animation())]);
        // Runs the scene that is due to its end; its name and its length.
        let mut run = |s: &mut Screen| {
            let hidden = s.behind_scene(Some(&camera));
            if !s.play_scenes(&mut camera) {
                assert!(!hidden);
                return None;
            }
            let scene = s.scene.unwrap();
            let mut seconds = 0.;
            while s.scene.is_some() {
                assert!(hidden && s.behind_scene(Some(&camera)));
                camera.step(1. / 32.);
                seconds += 1. / 32.;
                s.play_scenes(&mut camera);
            }
            assert_ne!(save::load(&dir.join(SAVE)).unwrap().due_scene(&s.cat), Some(scene));
            Some((scene, f32::round(seconds)))
        };
        s.career.first_race_done = true;
        s.page = s.landing(Page::Home);
        assert_eq!(s.page, Page::DriverOffers);
        assert_eq!(run(&mut s), Some((GarageScene::FirstGarage, 31.)));
        assert_eq!(run(&mut s), None, "once");
        // The founded team: its name, its car, its look.
        s.career.team_founded = true;
        s.page = s.landing(Page::Home);
        assert!(matches!(s.page, Page::TeamName(_)) && run(&mut s).is_none());
        // A team founded before the first garage was seen: that comes first.
        s.career.presented = Some(Default::default());
        assert_eq!(run(&mut s), Some((GarageScene::FirstGarage, 31.)));
        s.career.team_name = "Test".into();
        s.career.sponsor_offers.push(71);
        s.page = Page::Livery(s.livery_draft().unwrap());
        assert_eq!(run(&mut s), None, "Team Branding from My Team");
        s.on_way_in = true;
        assert_eq!(run(&mut s), Some((GarageScene::NewCar, 20.)));
        assert_eq!(run(&mut s), None, "the first sponsor waits for the next page");
        s.career.team_livery = s.livery_draft();
        s.career.sponsor_offers.clear();
        s.page = s.landing(Page::Home);
        assert_eq!((s.page.clone(), run(&mut s)), (Page::Home, None));
        // The first Pro licence and the first sponsor.
        s.career.reputation[Region::Europe as usize] = 97_500;
        s.career.sponsor_offers.push(71);
        s.page = s.landing(Page::Home);
        s.present_team_mates().unwrap();
        assert_eq!(s.page, Page::TeamMate);
        assert_eq!(run(&mut s), Some((GarageScene::SecondGarage, 31.)));
        assert_eq!(run(&mut s), Some((GarageScene::FirstSponsor, 20.)));
        assert_eq!(run(&mut s), None, "the licence waits for the team mate");
        s.page = Page::Home;
        assert_eq!(run(&mut s), Some((GarageScene::EuropePro, 10.)));
        assert_eq!(run(&mut s), None);
        // A save from before the scenes has nothing to catch up on, nor one
        // from before the licences' scenes.
        let seen = s.career.presented.take();
        s.career.ensure_scenes(&s.cat);
        assert_eq!(s.career.due_scene(&s.cat), None);
        s.career.presented = seen;
        s.career.licence_scenes = false;
        s.career.reputation = [250_000, 80_000, 80_000, 0, 0];
        s.career.ensure_scenes(&s.cat);
        assert_eq!(s.career.due_scene(&s.cat), Some(GarageScene::ThirdGarage), "none of the licences");
        s.career.scene_shown(GarageScene::ThirdGarage);
        assert_eq!(s.career.due_scene(&s.cat), None);
        // Every other licence, in the flow's order.
        s.career.presented = Some(GarageScene::ALL[..6].iter().copied().filter(|&s| s != GarageScene::CarWon).collect());
        s.career.reputation = [400_000, 300_000, 300_000, 0, 0];
        let mut order = Vec::new();
        while let Some(scene) = s.career.due_scene(&s.cat) {
            s.career.scene_shown(scene);
            order.push(scene);
        }
        assert_eq!(order, GarageScene::ALL[6..]);
        // A car won in a head-to-head: every time, and never after the fact.
        for _ in 0..2 {
            s.career.car_won = Some(43);
            assert_eq!(run(&mut s), Some((GarageScene::CarWon, 20.)));
            assert_eq!((run(&mut s), s.career.car_won), (None, None));
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn race_results_and_events_round_trip() {
        let mut o = out(&[3, 0, 1, 2], true);
        o.result.order[3].finished = false;
        o.result.flashbacks = Some(Flashbacks { used: 1, maximum: 4 });
        let back = read_race_out(&write_race_out(&o)).unwrap();
        assert_eq!(back.result.flashbacks, o.result.flashbacks);
        assert!(!back.result.order[3].finished);
        assert_eq!(back.result.order[3].entrant, Entrant::Ai { driver: 2, team: 2 });
        assert_eq!(back.settings, o.settings);
        // Realistic Damage comes back; a file from before it was written loads as off.
        o.settings.realistic_damage = true;
        let text = write_race_out(&o);
        assert!(read_race_out(&text).unwrap().settings.realistic_damage);
        let old = text.replace(" damage=1", "");
        assert!(old != text && !read_race_out(&old).unwrap().settings.realistic_damage);
        assert_eq!(back.result.position(Entrant::Player), Some(1));
        assert!(read_race_out("grid-career-race 1\nsettings star=2\norder 1 2\n").is_err());

        let mut e = InProgress {
            offer: None,
            event_id: 7,
            car: "bmw".into(),
            field_cars: vec!["bmw".into()],
            races: vec![
                Planned {
                    route: "tracks/europe/nurburgring/route_1".into(),
                    laps: 3,
                    slot: 11,
                    layout: 24,
                    cars: vec![2, 1],
                },
                Planned { route: "tracks/europe/nurburgring/route_2".into(), laps: 2, slot: 11, layout: 99, cars: vec![] },
            ],
            field: vec![
                FieldEntry { entrant: Entrant::Player, stem: "bmw".into(), livery: 0, name: "You".into() },
                FieldEntry {
                    entrant: Entrant::Ai { driver: 238, team: 116 },
                    stem: "bmw".into(),
                    livery: 3,
                    name: "Lee Niven".into(),
                },
                FieldEntry { entrant: Entrant::TeamMate, stem: "bmw".into(), livery: 5, name: "Ann Example".into() },
            ],
            results: Vec::new(),
            settings: None,
            best_lap: None,
            top_mph: None,
            lemans: None,
            knockout: None,
        };
        assert_eq!(InProgress::read(&e.write()).unwrap(), e);
        let legacy = write_race_out(&back);
        let pending = format!("round 7 0\n{legacy}");
        assert_eq!(e.pending_result(&legacy, false).unwrap(), Some(back.clone()));
        assert_eq!(e.pending_result(&legacy, true).unwrap(), None);
        assert_eq!(e.pending_result(&pending, true).unwrap(), Some(back.clone()));
        e.add(back.clone());
        assert!(!e.done());
        assert_eq!(e.pending_result(&pending, false).unwrap(), None);
        assert_eq!(e.next().unwrap().laps, 2);
        e.add(back.clone());
        e.add(back);
        assert!(e.done());
        assert_eq!(e.results.len(), 2);
        assert_eq!(InProgress::read(&e.write()).unwrap(), e);
        // A Le Mans selection event keeps its series; an older file also has
        // a seed.
        e.lemans = Some("le_mans_series".into());
        assert_eq!(InProgress::read(&e.write()).unwrap(), e);
        let older = e.write().replace("lemans le_mans_series\n", "lemans le_mans_series 41\n");
        assert_eq!(InProgress::read(&older).unwrap(), e);

        // A driver offer keeps its id, best lap and top speed.
        let mut o = out(&[0], false);
        o.best_lap = Some(106.25);
        o.top_mph = Some(151.5);
        let back = read_race_out(&write_race_out(&o)).unwrap();
        assert_eq!((back.best_lap, back.top_mph), (Some(106.25), Some(151.5)));
        let mut e = InProgress {
            offer: Some(16),
            races: vec![Planned {
                route: "tracks/europe/nurburgring/route_0".into(),
                laps: 3,
                slot: 0,
                layout: 0,
                cars: vec![],
            }],
            field: Vec::new(),
            ..e
        };
        e.results.clear();
        e.add(back);
        assert!(e.done());
        let again = InProgress::read(&e.write()).unwrap();
        assert_eq!(again, e);
        assert_eq!(again.last_out().unwrap().best_lap, Some(106.25));
    }

    #[test]
    fn the_race_profile_is_a_twelve_car_race_of_the_event_cars() {
        let p = race_profile(
            "bmw",
            &["bmw".into()],
            &Planned { route: "tracks/europe/nurburgring/route_1".into(), laps: 3, slot: 11, layout: 0, cars: vec![] },
            false,
        );
        let mut s = crate::settings::Settings::new();
        s.apply(&p, Path::new(".")).unwrap();
        assert_eq!((s.laps, s.opponents, s.grid_position), (Some(3), Some(11), Some(12)));
        assert_eq!(s.opponent_cars.as_deref(), Some("bmw"));
        // The catch-up follows the difficulty, as the launchers (F439).
        assert!(p.contains("difficulty = 0.606\ncatchup = on\n"));
        // A test offer runs alone, from the front.
        let solo = race_profile(
            "bmw",
            &["bmw".into()],
            &Planned { route: "tracks/europe/nurburgring/route_0".into(), laps: 3, slot: 7, layout: 0, cars: vec![] },
            true,
        );
        let mut s = crate::settings::Settings::new();
        s.apply(&solo, Path::new(".")).unwrap();
        assert_eq!((s.opponents, s.laps), (None, Some(3)));
    }

    #[test]
    fn points_standings_and_bank_lines() {
        // The profile carries the event's points table.
        let race = Planned { route: "tracks/europe/nurburgring/route_1".into(), laps: 3, slot: 11, layout: 0, cars: vec![] };
        let p = with_points(&race_profile("bmw", &["bmw".into()], &race, false), &[20, 18, 16]);
        let mut s = crate::settings::Settings::new();
        s.apply(&p, Path::new(".")).unwrap();
        assert_eq!(s.points, Some(vec![20, 18, 16]));
        assert_eq!(s.laps, Some(3));
        // Standings over two races: names from the field, dense ranks.
        let mate = Entrant::TeamMate;
        let rival = Entrant::Ai { driver: 238, team: 116 };
        let e = InProgress {
            offer: None,
            event_id: 7,
            car: "bmw".into(),
            field_cars: vec!["bmw".into()],
            races: vec![race.clone(), race],
            field: vec![
                FieldEntry { entrant: Entrant::Player, stem: "bmw".into(), livery: 0, name: "You".into() },
                FieldEntry { entrant: rival, stem: "bmw".into(), livery: 3, name: "Lee Niven".into() },
            ],
            results: vec![
                grid_tools::career::state::result(&[Entrant::Player, rival, mate]),
                grid_tools::career::state::result(&[rival, Entrant::Player, mate]),
            ],
            settings: None,
            best_lap: None,
            top_mph: None,
            lemans: None,
            knockout: None,
        };
        assert_eq!(
            standings_lines(&grid_tools::career::rules::standings(&[20, 18, 16], &e.results), &e, "Jo Bloggs", "Ann Example"),
            ["     1. Jo Bloggs - 38 pts", "     1. Lee Niven - 38 pts", "     2. Ann Example - 32 pts"]
        );
        // The bank shows the balance and the season's earnings.
        let mut c = Career::new();
        c.money = 52000;
        c.season_earnings = 61500;
        let lines = payout_lines(&Catalogue::default(), &Payout { position: Some(0), prize: 30000, ..Payout::default() }, &c);
        let at = lines.iter().position(|l| l == "Total: $60,000").unwrap();
        assert_eq!(lines[at + 1..at + 3], ["Balance: $104,000", "Season's Earnings: $123,000"]);
        // The original's first driver offer, won: 8,000 more in its save,
        // and the rows of its bank page (27 December 2026).
        c.money = 8000;
        let offer = Payout { driver_offer_wages: 4000, driver_offer_bonus: 1000, flashback_bonus: 3000, ..Payout::default() };
        assert_eq!(
            payout_lines(&Catalogue::default(), &offer, &c)[..6],
            [
                "Driver Offer Wages: $8,000",
                "Driver Offer Rewards: $2,000",
                "Team Win Bonus: $0",
                "Flashback Bonus: $6,000",
                "Total: $16,000",
                "Balance: $16,000"
            ]
        );
    }

    #[test]
    fn the_team_mate_is_car_one_and_round_trips() {
        let mut o = out(&[2, 1, 0, 3], false);
        teammate_car(&mut o.result);
        assert_eq!(o.result.position(Entrant::TeamMate), Some(1));
        o.result.order[3].finished = false;
        // A finished car with a lit damage icon, and one that is out with it.
        o.result.order[1].undamaged = false;
        o.result.order[3].undamaged = false;
        let back = read_race_out(&write_race_out(&o)).unwrap();
        assert_eq!(back.result, o.result);
        assert!(write_race_out(&o).contains("order 2 td 0 3dx"));
    }

    /// A lit damage icon fails the goal without a wreck, and a retirement is
    /// no wreck (0x640FD0, 0x655C80) [D].
    #[test]
    fn a_damaged_car_is_not_a_wrecked_one() {
        use crate::post_race::{Cell, Row};
        let row = |car: usize, time: Cell| Row { position: car + 1, car, time, ..crate::post_race::solo_row("Car", "BMW", None) };
        let race = |time: Cell, damaged: [bool; 2]| {
            race_out(&[row(0, time), row(1, Cell::Gap(1.)), row(2, Cell::Gap(2.))], &damaged, RaceSettings::default(), 0., None, None, None)
        };
        let out = race(Cell::Total(60.), [true, false]);
        assert!(!out.wrecked);
        assert_eq!(out.result.order.iter().map(|c| (c.finished, c.undamaged)).collect::<Vec<_>>(), [(true, false), (true, true), (true, true)]);
        let out = race(Cell::Out(grid_tools::race::Out::Retired, 0), [false, true]);
        assert!(!out.wrecked && !out.result.order[0].finished && out.result.order[0].undamaged && !out.result.order[1].undamaged);
        assert!(race(Cell::Out(grid_tools::race::Out::Wrecked, 0), [true, false]).wrecked);
        assert_eq!(read_race_out(&write_race_out(&out)).unwrap(), out);
    }

    /// bmw_si_tour with a hired team mate and placed sponsors on the
    /// purchased data: the team mate's share, the team win and the per-race
    /// sponsor money (docs/CAREER_RESEARCH.md §3.1, §5).
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn a_team_mate_and_sponsors_pay_in_bmw_si_tour() {
        let (cat, _, _) = catalogue();
        let mut c = new_career(&cat);
        c.add_money(&cat, cat.start_money);
        c.reputation[Region::Europe as usize] = 80000;
        c.money = 100000;
        assert!(c.can_hire(&cat));
        c.ensure_leaderboards(&cat);
        let pool = cat.hireable.iter().filter(|h| c.team_mate_pool.contains(&h.driver_id) && h.region_id == Region::Europe.id());
        let cheapest = pool.min_by_key(|h| h.signing_fee).unwrap().clone();
        c.hire_driver(&cat, cheapest.driver_id).unwrap();
        assert_eq!(c.money, 100000 - cheapest.signing_fee);
        // bmw_si_tour's offers: 5 (finish, no damage, 3,000), 64 (finish,
        // 2,150), 65 (finish, 1,350) [D].
        c.sponsor_offers = vec![5, 64];
        c.place_sponsor(5, None).unwrap();
        c.place_sponsor(64, Some(0)).unwrap();
        let mut race = out(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11], false).result;
        teammate_car(&mut race);
        let before = c.money;
        let p = apply_event(&cat, &mut c, 7, &[race.clone(), race], &out(&[0], false).settings).unwrap();
        // Team mate 2nd: 25,500 less his share.
        let share = (25500.0 * (1.0 - f64::from(cheapest.winnings_percentage) * 0.01)) as i64;
        assert_eq!(p.team_mate_prize, share);
        // Per race: major 3,000 x2 x(player + team mate) + minor 2,150 x(player + team mate).
        assert_eq!(p.sponsor_money, 2 * (3000 * 2 * 2 + 2150 * 2));
        assert_eq!(p.team_win_bonus, 20000);
        assert_eq!(c.money - before, 30000 + share + 20000 + p.sponsor_money);
    }

    #[test]
    #[ignore = "requires the purchased GRID installation (GRID_GAME_ROOT)"]
    fn the_international_head_to_head_is_the_final_career_event() {
        let (cat, _, _) = catalogue();
        let race = Planned { route: String::new(), laps: 1, slot: 0, layout: 0, cars: Vec::new() };
        let lines = |event_id: i32| {
            let e = InProgress {
                offer: None,
                event_id,
                car: String::new(),
                field_cars: Vec::new(),
                races: vec![race.clone()],
                field: Vec::new(),
                results: Vec::new(),
                settings: None,
                best_lap: None,
                top_mph: None,
                lemans: None,
                knockout: None,
            };
            speech_lines(&cat, &Career::new(), &e, &race, None)
        };
        // 78 `i_h2h` (international rank); 73 is the United States rookie head-to-head.
        assert_eq!(
            lines(78),
            "speech_final_race = on
speech_final_event = on
speech_head_to_head = on
speech_race_wins = 0
speech_event_wins = 0
speech_discipline_races = 0,0,0
speech_wrecked_races = 0
"
        );
        assert_eq!(
            lines(73),
            "speech_final_race = on
speech_final_event = off
speech_head_to_head = on
speech_race_wins = 0
speech_event_wins = 0
speech_discipline_races = 0,0,0
speech_wrecked_races = 0
"
        );
    }

    #[test]
    fn thousands_groups_digits() {
        assert_eq!(thousands(0), "0");
        assert_eq!(thousands(30000), "30,000");
        assert_eq!(thousands(-1234567), "-1,234,567");
    }

    pub(super) fn catalogue() -> (Catalogue, BTreeMap<i32, String>, PathBuf) {
        let root = PathBuf::from(std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT required"));
        let schema = grid_formats::game_fs::read(root.join("database/schema.bin")).unwrap();
        let data = grid_formats::game_fs::read(root.join("database/database.bin")).unwrap();
        let db = grid_formats::database::read(&schema, &data).unwrap();
        (Catalogue::load(&root).unwrap(), track_routes(&db), root)
    }

    /// bmw_si_tour on the purchased data: offered with the BMW, its two races
    /// are the pool's first two Nurburgring layouts with the player in slot
    /// 12 of 12, and two wins pay as docs/CAREER_RESEARCH.md §3 predicts.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn bmw_si_tour_is_offered_planned_and_paid() {
        let (cat, routes, root) = catalogue();
        // A founded team (Arc 1 done): the bank is back at 0.
        let mut career = new_career(&cat);
        assert!(!career.team_founded);
        career.add_money(&cat, cat.start_money);
        assert!(career.team_founded);
        assert_eq!(career.money, 0);
        let offers = offers(&cat, &career, &routes, &Labels::default(), |p| grid_formats::game_fs::exists(root.join(p)));
        let bmw = offers.iter().find(|o| o.event_id == 7).expect("bmw_si_tour offered");
        assert_eq!(bmw.car, "bmw");
        assert_eq!(bmw.field_cars, ["bmw"]);
        // The original's draw: Nurburgring Sprint (layout 24) then GP
        // reverse (99); the field is the event's 20 cars with the player in
        // one team's car, from slot 14 or 15 [V rules, CAREER_RESEARCH §12].
        let layouts: Vec<i32> = bmw.races.iter().map(|(r, _)| r.track_model_id).collect();
        assert_eq!(layouts, [24, 99]);
        let (field, planned) = career_plan(
            &cat,
            &career,
            grid_tools::career::field::Entry::Event(7),
            "bmw",
            0,
            &bmw.races,
            |p| grid_formats::game_fs::exists(root.join(p)),
            1,
        );
        assert_eq!(field.len(), 20);
        assert_eq!((field[0].entrant, field[0].stem.as_str()), (Entrant::Player, "bmw"));
        assert!(field.iter().all(|c| c.stem == "bmw"));
        assert!(field[1..].iter().all(|c| !c.name.is_empty() && c.livery >= 2));
        assert_eq!(planned.iter().map(|r| r.laps).collect::<Vec<_>>(), [3, 2]);
        for r in &planned {
            assert!(r.slot == 13 || r.slot == 14, "slot {}", r.slot);
            assert_eq!(r.cars.len(), 19);
        }
        // The profile lists 19 opponents with liveries and names in grid order.
        // bmw_si_tour scores with points table 6 (US_Rookie) [D].
        let points = &cat.points[&cat.event(7).unwrap().points_id];
        assert_eq!(points[..3], [20, 18, 16]);
        let profile = with_points(&field_profile(&field, &planned[0], None), points);
        let mut s = crate::settings::Settings::new();
        s.apply(&profile, Path::new(".")).unwrap();
        assert_eq!(s.points.as_ref(), Some(points));
        assert_eq!((s.opponents, s.grid_position), (Some(19), Some(planned[0].slot + 1)));
        assert_eq!(s.opponent_liveries.as_ref().map(Vec::len), Some(19));
        assert_eq!(s.opponent_names.as_ref().map(Vec::len), Some(19));
        let drivers = s.opponent_drivers.as_ref().unwrap();
        assert!(drivers.len() == 19 && drivers.iter().all(|&d| d > 0));
        let teams = s.opponent_teams.as_ref().unwrap();
        assert_eq!(teams.len(), planned[0].cars.len());
        for (&team, &entrant) in teams.iter().zip(&planned[0].cars) {
            assert!(matches!(field[entrant].entrant, Entrant::Ai { team: expected, .. } if team == expected));
        }
        assert_eq!(s.teammate, Some(0));
        // A race result maps back to the field's drivers and teams.
        let mut result = out(&(0..20).collect::<Vec<_>>(), false).result;
        to_field(&mut result, &field, &planned[0]);
        let first_ai = &field[planned[0].cars[0]];
        assert_eq!(result.order[1].entrant, first_ai.entrant);
        // The race engineer's values for race 2, the event's last, after a win in race 1.
        let e = InProgress {
            offer: None,
            event_id: 7,
            car: "bmw".into(),
            field_cars: Vec::new(),
            races: planned.clone(),
            field: field.clone(),
            results: vec![result.clone()],
            settings: None,
            best_lap: None,
            top_mph: None,
            lemans: None,
            knockout: None,
        };
        let mut history = career.clone();
        history.races_won = 3;
        history.event_results = BTreeMap::from([(1, 0), (2, 1), (3, 0)]);
        let lines = speech_lines(&cat, &history, &e, &planned[1], Some(points));
        let mut s = crate::settings::Settings::new();
        s.apply(&format!("[game]
{lines}"), Path::new(".")).unwrap();
        let speech = s.career_speech.clone().unwrap();
        assert!(speech.final_race && !speech.final_event && !speech.one_two && !speech.head_to_head, "{lines}");
        // The player won race 1 (20 points); each opponent has the points of its place.
        assert_eq!(speech.standing.len(), 20);
        assert_eq!(speech.standing[0], 20);
        assert_eq!(speech.standing.iter().filter(|&&p| p == 18).count(), 1, "{lines}");
        assert_eq!((speech.absent_best, speech.bonus_place, speech.no_damage), (None, 0, false));
        // Three earlier career wins plus race 1 of this event; two events won.
        assert_eq!((speech.race_wins, speech.event_wins), (Some(4), Some(2)), "{lines}");
        // The last race's intro shows the runner-up while the player leads.
        use grid_tools::career::intro::Reason;
        let second = speech.standing.iter().position(|&p| p == 18).unwrap();
        assert_eq!(introduces(&cat, &e, 1, Some(points)), Some((second, Reason::EventChallenger)));
        // The same after a save and load, and the rivals' races still add up.
        let mut saved = InProgress::read(&e.write()).unwrap();
        assert_eq!(introduces(&cat, &saved, 1, Some(points)), Some((second, Reason::EventChallenger)));
        saved.results.push(e.results[0].clone());
        let rows = grid_tools::career::rules::event_standings(&cat, e.event_id, points, &saved.results);
        assert!(rows.len() == 20 && rows.iter().all(|row| row.races == 2), "{rows:?}");
        let (car, reason) = introduces(&cat, &e, 0, Some(points)).unwrap();
        assert!((1..20).contains(&car) && introduces(&cat, &e, 0, Some(points)) == Some((car, reason)));
        s.apply("[game]\ncareer_introduces = 4 AIgridLeader", Path::new(".")).unwrap();
        assert_eq!(s.career_introduces, Some((4, Reason::EventLeader)));
        assert!(s.apply("[game]\ncareer_introduces = 4 other", Path::new(".")).is_err());
        // The rival tag: race 1 tags the race leader; race 2 none while the player leads the
        // standings, else the standings leader's car in race 2's numbering.
        let first = InProgress { results: Vec::new(), ..e.clone() };
        assert_eq!(rival_line(&cat, &first, &planned[0], Some(points)), "rival = leader
");
        assert_eq!(rival_line(&cat, &e, &planned[1], Some(points)), "");
        let mut ai_won = e.clone();
        ai_won.results[0].order.swap(0, 1);
        let k = planned[1].cars.iter().position(|&i| i == planned[0].cars[0]).unwrap() + 1;
        assert_eq!(rival_line(&cat, &ai_won, &planned[1], Some(points)), format!("rival = {k}
"));
        let offer = InProgress { offer: Some(1), ..e.clone() };
        let beats = |o: &i32| cat.driver_offers[o].objective == grid_tools::career::data::OfferObjective::BeatRival;
        assert!(!beats(&1));
        assert_eq!(rival_line(&cat, &offer, &planned[1], Some(points)), "");
        // An offer to beat a team names the team, and the race profile takes it.
        let id = *cat.driver_offers.keys().find(|o| beats(o)).unwrap();
        let offer = InProgress { offer: Some(id), ..e.clone() };
        let line = rival_line(&cat, &offer, &planned[1], Some(points));
        assert_eq!(line, format!("rival_team = {}\n", cat.driver_offers[&id].objective_team_id));
        s.apply(&format!("[game]\n{line}"), Path::new(".")).unwrap();
        assert_eq!(s.rival_team, Some(cat.driver_offers[&id].objective_team_id));
        let mut c = career.clone();
        let win = out(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11], false);
        let p = apply_event(&cat, &mut c, 7, &[win.result.clone(), win.result], &win.settings).unwrap();
        // The win also leads the team standings: the rookie Team Win Bonus.
        // Normal (star level 1) takes 10 % off the base reputation.
        assert_eq!(star_level(), 1);
        assert_eq!((p.prize, p.team_win_bonus), (30000, 20000));
        assert_eq!((p.reputation_base, p.reputation_bonus), (20000, -2000));
        assert_eq!(c.money, 50000);
        assert_eq!(c.reputation[Region::Europe as usize], 18000);
        // 2nd and 5th place: 25,500 / 16,000 (§3.2 table) in a fresh career.
        let mut c = career.clone();
        let second = out(&[1, 0, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11], false).result;
        let p = apply_event(&cat, &mut c, 7, &[second.clone(), second], &win.settings).unwrap();
        assert_eq!((p.prize, p.reputation_base, p.team_win_bonus), (25500, 16000, 0));
        // Aids off and manual gears at Normal: F = 0.2 − 0.1 (§3.2).
        let mut c = career;
        let off = out(&[0, 1, 2], true);
        let p = apply_event(&cat, &mut c, 7, &[off.result.clone(), off.result], &off.settings).unwrap();
        assert_eq!(p.reputation(), 22000);
    }

    /// Head-to-heads on the purchased data: offered once open, raced
    /// against the event's one rival with no team mate, and paid by the
    /// prize for a win only (docs/CAREER_SCREEN.md, F478).
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn head_to_heads_race_the_rival_alone() {
        let (cat, routes, root) = catalogue();
        let exists = |p: &str| grid_formats::game_fs::exists(root.join(p));
        let mut c = new_career(&cat);
        c.add_money(&cat, cat.start_money);
        c.reputation = [2_000_000; 5];
        c.team_mate = Some(grid_tools::career::state::HiredTeamMate { driver_id: -1, winnings_percentage: 20 });
        let all = |c: &Career| -> Vec<Offer> {
            offers(&cat, c, &routes, &Labels::default(), exists)
                .into_iter()
                .filter(|o| cat.event(o.event_id).unwrap().head_to_head)
                .collect()
        };
        assert!(all(&c).is_empty(), "closed until the tier's other events are won");
        c.head_to_heads = cat.events.values().filter(|e| e.head_to_head).map(|e| e.id).collect();
        let h2h = all(&c);
        let ids: Vec<i32> = h2h.iter().map(|o| o.event_id).collect();
        eprintln!("runnable head-to-heads: {ids:?}");
        assert!(!h2h.is_empty());
        // The locations added for the career (docs/CAREER_LOCATIONS.md): US
        // pro on Washington GP (Viper), Japan rookie on Haruna route 9 (350Z)
        // and Japan expert on route 4 (787B).
        for (id, route, car) in [
            (73, "tracks/usa/washington/route_0", "vip"),
            (75, "tracks/japan/haruna/route_9", "350"),
            (77, "tracks/japan/haruna/route_4", "787"),
        ] {
            let o = h2h.iter().find(|o| o.event_id == id).unwrap_or_else(|| panic!("{id} in {ids:?}"));
            assert_eq!((o.races.len(), o.races[0].1.as_str(), o.car.as_str()), (1, route, car), "{id}");
        }
        let o = &h2h[0];
        assert!(o.label.starts_with("Head-to-head: "));
        let extras = Catalogue { extras: true, ..cat.clone() };
        assert_eq!(event_name(&extras, &Labels::default(), extras.event(o.event_id).unwrap()), "Head-to-head");
        let event = cat.event(o.event_id).unwrap();
        let (field, planned) = career_plan(
            &cat,
            &c,
            grid_tools::career::field::Entry::Event(o.event_id),
            &o.car,
            0,
            &o.races,
            exists,
            1,
        );
        // The rows plus the player [V 0x66D1C0]: one rival, no team mate.
        assert_eq!(field.len(), event.drivers.len() + 1);
        assert_eq!(field.len(), 2);
        assert_eq!(field[0].entrant, Entrant::Player);
        assert!(matches!(field[1].entrant, Entrant::Ai { .. }) && !field[1].name.is_empty());
        assert_eq!(planned.len(), 1);
        assert_eq!(planned[0].cars, [1]);
        let mut s = crate::settings::Settings::new();
        s.apply(&field_profile(&field, &planned[0], None), Path::new(".")).unwrap();
        assert_eq!((s.opponents, s.points.as_ref()), (Some(1), None));
        // Every head-to-head races with the `_h2h` catch-up config, a touge
        // one included; an offer on the same event does not.
        let catch_up = |id: i32, format: i32, offer: bool| {
            let p = field_profile(&field, &planned[0], None);
            let race = &cat.event(id).unwrap().races[0];
            let p = with_event_ai(with_competition_format(p, format, race, 1), &cat, id, offer);
            let mut s = crate::settings::Settings::new();
            s.apply(&p, Path::new(".")).unwrap();
            p.lines().find_map(|l| l.strip_prefix("catchup = ")).unwrap().to_owned()
        };
        for &id in &ids {
            assert_eq!(catch_up(id, cat.event(id).unwrap().competition_format_id, false), "h2h", "{id}");
        }
        assert_eq!(catch_up(o.event_id, 7, false), "h2h");
        assert_eq!(catch_up(o.event_id, 7, true), "touge");
        assert_eq!(catch_up(o.event_id, 1, true), "on");
        // Lost: nothing but sponsor money; won: the prize, no reputation.
        let rival = field[1].entrant;
        let lost = grid_tools::career::state::result(&[rival, Entrant::Player]);
        let mut lose = c.clone();
        let p = apply_event(&cat, &mut lose, o.event_id, &[lost], &RaceSettings::default()).unwrap();
        assert_eq!((p.prize, p.reputation()), (0, 0));
        assert_eq!(payout_lines(&cat, &p, &lose)[0], "Head-to-head: lost");
        let won = grid_tools::career::state::result(&[Entrant::Player, rival]);
        let mut win = c.clone();
        let p = apply_event(&cat, &mut win, o.event_id, &[won], &RaceSettings::default()).unwrap();
        assert_eq!((p.prize, p.reputation()), (event.prize_money_for_first, 0));
        let lines = payout_lines(&cat, &p, &win);
        assert_eq!(lines[0], "Head-to-head: won");
        assert!(lines.contains(&format!("Prize Money: {}", cat.money(event.prize_money_for_first))));
    }

    /// eBay on the purchased data: a used Lacetti bought for the team
    /// becomes euro_touring's car (event 36 races the BMW and the Lacetti).
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn an_ebay_car_becomes_the_events_car() {
        let (cat, routes, root) = catalogue();
        let exists = |p: &str| grid_formats::game_fs::exists(root.join(p));
        let mut c = new_career(&cat);
        c.add_money(&cat, cat.start_money);
        c.reputation[Region::Europe as usize] = 80000;
        c.money = 500_000;
        let event = |c: &Career| {
            offers(&cat, c, &routes, &Labels::default(), exists)
                .into_iter()
                .find(|o| o.event_id == 36)
                .unwrap()
        };
        let before = event(&c);
        assert_eq!(before.car, "bmw");
        assert!(before.field_cars.contains(&"lac".to_owned()));
        let lac = cat.event(36).unwrap().vehicles.iter().copied().find(|v| cat.vehicles[v].stem == "lac").unwrap();
        let used = c.ebay.offers(&cat, lac, None);
        assert_eq!(used.len(), 3);
        let cheapest = used.iter().min_by_key(|u| u.price).unwrap().clone();
        assert!(cheapest.price < cat.vehicles[&lac].purchase_price);
        c.buy_used(&cat, &cheapest).unwrap();
        assert_eq!(event(&c).car, "lac");
        // The offers changed with the purchase (a seed refresh).
        assert_ne!(c.ebay.offers(&cat, lac, None), used);
    }

    /// Every Le Mans selection event entered with each of its cars: named
    /// rivals in their own cars, the hired team mate in the player's model,
    /// and a race profile that hands this field to the race.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn le_mans_selection_events_build_their_fields() {
        let (cat, routes, root) = catalogue();
        let mut career = new_career(&cat);
        career.team_founded = true;
        let mate = cat.hireable[0].driver_id;
        career.team_mate = Some(grid_tools::career::state::HiredTeamMate { driver_id: mate, winnings_percentage: 20 });
        let exists = |p: &str| grid_formats::game_fs::exists(root.join(p));
        for id in [13, 14, 15, 16, 31, 35, 50, 51] {
            let event = cat.event(id).unwrap();
            let series = lemans_series(&cat, event).unwrap();
            assert_eq!(series == LE_MANS_24, (13..=16).contains(&id));
            let drawn = grid_tools::career::field::draw_races(&cat, &event.races, event.num_competitions as usize, true, &Default::default());
            let races: Vec<(EventRace, String)> =
                drawn.into_iter().filter_map(|r| Some((r.clone(), routes.get(&r.track_model_id)?.clone()))).collect();
            assert_eq!(races.len(), event.num_competitions as usize);
            let stems: std::collections::BTreeSet<&str> = event.vehicles.iter().map(|v| cat.vehicles[v].stem.as_str()).collect();
            for stem in stems {
                let entry = grid_tools::career::field::Entry::Event(id);
                let (field, planned) = career_plan(&cat, &career, entry, stem, 0, &races, exists, 7);
                assert!((13..=17).contains(&field.len()), "event {id} {stem}: {} cars", field.len());
                assert!(field[1..].iter().all(|f| f.name != "You" && !f.name.is_empty() && !f.name.starts_with("Car ")));
                let mates: Vec<&FieldEntry> = field.iter().filter(|f| f.entrant == Entrant::TeamMate).collect();
                assert_eq!(mates.iter().map(|m| m.stem.as_str()).collect::<Vec<_>>(), [stem], "event {id}");
                for p in &planned {
                    let mut seen = p.cars.clone();
                    seen.sort_unstable();
                    assert_eq!(seen, (1..field.len()).collect::<Vec<_>>(), "event {id}: one slot per car");
                }
                let e = InProgress {
                    offer: None,
                    event_id: id,
                    car: stem.into(),
                    field_cars: vec![stem.into()],
                    races: planned,
                    field: field.clone(),
                    results: Vec::new(),
                    settings: None,
                    best_lap: None,
                    top_mph: None,
                    lemans: Some(series.into()),
                    knockout: None,
                };
                let dir = std::env::temp_dir().join(format!("grid-career-lemans-{}-{id}-{stem}", std::process::id()));
                std::fs::create_dir_all(&dir).unwrap();
                write_next_profile(&dir, &cat, &Labels::default(), &career, &e).unwrap();
                let mut set = crate::settings::Settings::new();
                set.apply(&std::fs::read_to_string(dir.join(PROFILE)).unwrap(), Path::new(".")).unwrap();
                let _ = std::fs::remove_dir_all(&dir);
                assert_eq!(set.series.as_deref(), Some(series));
                assert_eq!(set.career_results_more_races, Some(e.rounds() > 1), "event {id}");
                assert_eq!(set.opponents, Some(field.len() - 1));
                assert_eq!(set.grid_position, Some(e.races[0].slot + 1));
                let drivers = set.opponent_drivers.unwrap();
                assert_eq!(drivers[set.teammate.unwrap() - 1], mate);
                assert!(drivers.iter().all(|d| cat.drivers.contains_key(d)));
            }
        }
    }

    /// A new career on the purchased data: no team, no own events, and the
    /// driver offers the port can run (15: Porsche 911 at Jarama,
    /// finish 3rd or better; 16: BMW time trial at the Nurburgring).
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn a_new_career_drives_offers_until_the_team_is_founded() {
        let (cat, routes, root) = catalogue();
        let mut career = new_career(&cat);
        let exists = |p: &str| grid_formats::game_fs::exists(root.join(p));
        assert!(offers(&cat, &career, &routes, &Labels::default(), exists).is_empty());
        let runs = offer_runs(&cat, &career.driver_offers_shown(&cat), &routes, &Labels::default(), 1, exists);
        let ids: Vec<i32> = runs.iter().map(|r| r.offer_id).collect();
        // US 2 (Lacetti, Washington), Europe 15, Japan 25 (350Z, Yokohama).
        assert_eq!(ids, [2, 15, 25]);
        // The port can run every offer the slots come to, test offers too.
        let all: Vec<i32> = cat.driver_offers.keys().copied().collect();
        let runs_all = offer_runs(&cat, &all, &routes, &Labels::default(), 1, exists);
        let missing: Vec<&i32> = all.iter().filter(|id| !runs_all.iter().any(|r| r.offer_id == **id)).collect();
        assert!(missing.is_empty(), "{missing:?}");
        // A lap race whose row has a stray time limit, and a freestyle.
        let race = |id: i32| offer_race(&cat, &cat.driver_offers[&id]).unwrap();
        assert_eq!((race(5).0, race(5).1.laps, race(5).1.time_limit_seconds), (1, 2, 4));
        let (format, freestyle) = race(60);
        let profile = with_competition_format("[drive]\nlaps = 1\nopponents = 7\n[game]\n".into(), format, &freestyle, 1);
        assert!(profile.contains("discipline = drift_freestyle") && profile.contains("time_limit = 90"), "{profile}");
        assert!(!profile.contains("laps"), "{profile}");
        let r15 = &runs[1];
        assert_eq!(r15.car, "911");
        assert_eq!(r15.race.1, "tracks/europe/jarama/route_0");
        assert!(r15.field_cars.len() > 1, "race offers have a field");
        let r16 = runs_all.iter().find(|r| r.offer_id == 16).unwrap();
        assert_eq!(r16.field_cars, ["bmw"], "test offers run solo");
        // Offer 15 (finish no lower than 3rd): 2nd meets it, 4th does not.
        assert!(offer_met(&cat, 15, &out(&[1, 0, 2, 3], false), true));
        assert!(!offer_met(&cat, 15, &out(&[1, 2, 3, 0], false), true));
        // Offer 16 (time trial): 107 s at Normal (star level 1) [D].
        let mut lap = out(&[0], false);
        lap.best_lap = Some(106.9);
        assert!(offer_met(&cat, 16, &lap, true));
        lap.best_lap = Some(107.2);
        assert!(!offer_met(&cat, 16, &lap, true));
        // Paying 15 met: 3,000 fee + 2,000 bonus, 180 reputation to Europe.
        let plain = RaceSettings { star_level: 2, traction_control: true, steering_assist: true, braking_assist: true, ..Default::default() };
        let p = apply_driver_offer(&cat, &mut career, 15, true, &[out(&[1, 0, 2, 3], false).result], &plain).unwrap();
        assert_eq!((p.driver_offer_wages, p.driver_offer_bonus, p.reputation()), (3000, 2000, 180));
        assert_eq!(career.reputation[Region::Europe as usize], 180);
        // The slot moves on to offer 16, the next one by order_index.
        let ids: Vec<i32> = offer_runs(&cat, &career.driver_offers_shown(&cat), &routes, &Labels::default(), 1, exists)
            .iter()
            .map(|r| r.offer_id)
            .collect();
        assert_eq!(ids, [2, 16, 25]);
        // Rival objective: AI cars 1 and 2 drive for the rival team.
        assert!(offer_met(&cat, 19, &out(&[0, 3, 1, 2], false), true));
        assert!(!offer_met(&cat, 19, &out(&[3, 1, 0, 2], false), true));
    }

    /// The screens after an event come in the original's order, each
    /// payout line on its screen, and empty screens are left out.
    #[test]
    fn rewards_follow_the_original_order() {
        let mut c = Career::new();
        c.money = 52000;
        let p = Payout {
            position: Some(0),
            prize: 30000,
            reputation_base: 400,
            new_sponsor_offers: vec![7],
            ..Payout::default()
        };
        let t = payout_text(&Catalogue::default(), &p, &c);
        assert!(t.bank.contains(&"Balance: $104,000".to_owned()));
        assert!(t.reputation[0].starts_with("Reputation: 400 pts"));
        let t = PayoutText { sponsors: vec!["NOS".into()], ..t };
        let text = |_: &str, fallback: &str| fallback.to_owned();
        let titles = |pages: &[RewardPage]| pages.iter().map(|p| p.title.clone()).collect::<Vec<_>>();
        let event = reward_pages(
            text,
            [("Drivers", "     1. You - 20 pts"), ("Teams", "     1. My Team - 20")]
                .map(|(title, line)| (title.to_owned(), vec![line.to_owned()]))
                .into(),
            [("Sponsor X: met - $1".to_owned(), 1), ("Sponsor X: failed - $0".to_owned(), 0)].map(|l| vec![l]),
            None,
            false,
            t.clone(),
            vec!["eBay: sold".into()],
        );
        assert_eq!(
            titles(&event),
            [
                "Drivers",
                "Teams",
                "Sponsor Objectives",
                "Sponsor Objectives - Team Mate",
                "Reputation Earned",
                "Bank Account",
                "New Sponsor Offers",
                "Team News"
            ]
        );
        assert_eq!((&event[6].lines[0], &event[7].lines[0]), (&"NOS".to_owned(), &"eBay: sold".to_owned()));
        assert_eq!(titles(&pages_after_giving_up(event.clone())), ["Team News"]);
        // The loading screen has shown what comes before the bank.
        assert_eq!(event.iter().map(|p| p.on_loading).collect::<Vec<_>>(), [true, true, true, true, true, false, false, false]);
        let offer = reward_pages(text, Vec::new(), Default::default(), Some(true), false, t.clone(), Vec::new());
        assert_eq!(titles(&offer), ["Driver Offer Update", "Reputation Earned", "Bank Account", "New Sponsor Offers"]);
        assert!(offer.iter().all(|p| !p.on_loading));
        assert_eq!(offer[0].lines[0], "Objective: achieved");
        // Nothing earned: no reputation page.
        let failed = PayoutText { points: 0, sponsors: Vec::new(), ..t.clone() };
        let failed = reward_pages(text, Vec::new(), Default::default(), Some(false), false, failed, Vec::new());
        assert_eq!(titles(&failed), ["Driver Offer Update", "Bank Account"]);
        let h2h = reward_pages(text, Vec::new(), Default::default(), None, true, PayoutText { sponsors: Vec::new(), ..t }, Vec::new());
        assert_eq!(titles(&h2h), [""; 0]);
    }

    fn key(text: &str, code: bevy::input::keyboard::KeyCode) -> bevy::input::keyboard::KeyboardInput {
        bevy::input::keyboard::KeyboardInput {
            key_code: code,
            logical_key: bevy::input::keyboard::Key::Unidentified(bevy::input::keyboard::NativeKey::Unidentified),
            state: bevy::input::ButtonState::Pressed,
            text: (!text.is_empty()).then(|| text.into()),
            repeat: false,
            window: Entity::PLACEHOLDER,
        }
    }

    #[test]
    fn the_team_name_keyboard_types_and_deletes() {
        use bevy::input::keyboard::KeyCode;
        let mut typed = String::new();
        let keys = [
            key(" ", KeyCode::Space),
            key("A", KeyCode::KeyA),
            key("é", KeyCode::KeyE),
            key(" ", KeyCode::Space),
            key("1", KeyCode::Digit1),
            key("", KeyCode::Backspace),
            key("&", KeyCode::Digit7),
        ];
        type_name(&mut typed, keys.iter());
        assert_eq!(typed, "A &", "no leading space, ASCII only, Backspace deletes");
        let long: Vec<_> = (0..30).map(|_| key("x", KeyCode::KeyX)).collect();
        type_name(&mut typed, long.iter());
        assert_eq!(typed.len(), TEAM_NAME_MAX);
    }

    #[test]
    fn livery_parts_cycle_through_their_tables() {
        let choices = grid_tools::career::LiveryChoices {
            patterns: vec![(4, "pattern_0".into()), (7, "pattern_1".into())],
            pattern_files: vec![(4, "simple_01.pssg".into()), (7, "simple_02.pssg".into())],
            colours: vec![(1, [255, 0, 0]), (2, [0, 255, 0]), (3, [0, 0, 255])],
            numbers: vec![(10, "00".into()), (11, "01".into())],
        };
        let mut l = TeamLivery::first(&choices).unwrap();
        assert_eq!(l, TeamLivery { pattern: 4, colours: [1, 2, 3], number: 10 });
        next_livery(&mut l, LiveryPart::Pattern, &choices);
        next_livery(&mut l, LiveryPart::Colour(2), &choices);
        next_livery(&mut l, LiveryPart::Number, &choices);
        assert_eq!(l, TeamLivery { pattern: 7, colours: [1, 2, 1], number: 11 });
        next_livery(&mut l, LiveryPart::Pattern, &choices);
        assert_eq!(l.pattern, 4, "after the last, the first");
    }

    /// Left/Right step a part along its table without wrapping (CarouselBase
    /// update 0x500E40); Randomise picks every part from its table.
    #[test]
    fn livery_carousels_clamp_and_randomise_picks_from_the_tables() {
        use grid_tools::hud_audio::Cue;
        let choices = grid_tools::career::LiveryChoices {
            patterns: vec![(4, "pattern_0".into()), (7, "pattern_1".into())],
            pattern_files: vec![(4, "simple_01.pssg".into()), (7, "simple_02.pssg".into())],
            colours: vec![(1, [255, 0, 0]), (2, [0, 255, 0]), (3, [0, 0, 255])],
            numbers: vec![(10, "00".into()), (11, "01".into())],
        };
        let mut l = TeamLivery::first(&choices).unwrap();
        assert!(!step_livery(&mut l, LiveryPart::Colour(0), -1, &choices), "the first holds");
        assert!(step_livery(&mut l, LiveryPart::Colour(0), 1, &choices));
        assert!(step_livery(&mut l, LiveryPart::Colour(0), 1, &choices));
        assert!(!step_livery(&mut l, LiveryPart::Colour(0), 1, &choices), "the last holds");
        assert_eq!(l.colours, [3, 2, 3]);
        l.number = 99;
        assert!(step_livery(&mut l, LiveryPart::Number, -1, &choices), "an unknown id moves to the first");
        assert_eq!(l.number, 10);
        let mut seen = std::collections::HashSet::new();
        let mut rng = grid_tools::series::Mt::new(5);
        for _ in 0..64 {
            randomise_livery(&mut l, &choices, &mut rng);
            assert!([4, 7].contains(&l.pattern) && [10, 11].contains(&l.number));
            assert!(l.colours.iter().all(|c| (1..=3).contains(c)));
            seen.insert(l.colours[1]);
        }
        assert_eq!(seen.len(), 3, "every colour can come up");
        let nav = Nav { right: true, ..Nav::default() };
        assert_eq!(crate::hud_sound::menu_cue(&nav, false, false, false, true), Some(Cue::DeadEnd));
        assert_eq!(crate::hud_sound::menu_cue(&nav, false, false, true, true), Some(Cue::ItemDiscrete));
        let nav = Nav { select: true, ..Nav::default() };
        assert_eq!(step_cues(&nav, Some(&Action::RandomiseLivery), false, false, false), [Cue::Randomize]);
    }

    #[test]
    fn a_step_in_the_rankings_has_the_leaderboards_sound() {
        use grid_tools::hud_audio::Cue;
        let down = Nav { down: true, ..Default::default() };
        assert_eq!(table_cue(&down, true), Some(Cue::LeaderboardMove));
        assert_eq!(table_cue(&down, false), Some(Cue::DeadEnd), "the last entry");
        assert_eq!(table_cue(&Nav::default(), true), Some(Cue::LeaderboardMove), "the wheel and the find button");
        assert_eq!(table_cue(&Nav::default(), false), None);
    }

    /// The career pages' widget and popup sounds: a cursor move, an
    /// activate, a value row's step, Back, and the Skip Le Mans popup's
    /// overlay_on / overlay_off after the press that opened or closed it.
    #[test]
    fn steps_queue_the_widget_and_popup_sounds() {
        use grid_tools::hud_audio::Cue;
        let press = |f: fn(&mut Nav)| {
            let mut nav = Nav::default();
            f(&mut nav);
            nav
        };
        let (down, select, back) = (press(|n| n.down = true), press(|n| n.select = true), press(|n| n.back = true));
        let idle = Nav::default();
        assert_eq!(step_cues(&down, None, true, false, false), [Cue::UdlrMove]);
        assert_eq!(step_cues(&down, None, false, false, false), [], "a one-row list does not move");
        assert_eq!(step_cues(&idle, None, false, false, false), []);
        let go = Action::Go(Page::Team);
        assert_eq!(step_cues(&select, Some(&go), false, false, false), [Cue::Select]);
        // A click or GRID_CAREER_AUTO acts without a key: the activate cue.
        assert_eq!(step_cues(&idle, Some(&go), false, false, false), [Cue::Select]);
        let cycle = Action::CycleLivery(LiveryPart::Pattern);
        assert_eq!(step_cues(&select, Some(&cycle), false, false, false), [Cue::ItemDiscrete]);
        assert_eq!(step_cues(&back, Some(&Action::Go(Page::Home)), false, false, false), [Cue::Back]);
        // Skip Le Mans 24hr opens the popup; No (Back) and Yes close it.
        let skip = Action::Go(Page::ConfirmSkipLeMans);
        assert_eq!(step_cues(&select, Some(&skip), false, false, true), [Cue::Select, Cue::OverlayOn]);
        assert_eq!(step_cues(&down, None, true, true, true), [Cue::UdlrMove]);
        assert_eq!(step_cues(&back, Some(&Action::Go(Page::LeMans)), false, true, false), [Cue::Back, Cue::OverlayOff]);
        assert_eq!(step_cues(&select, Some(&Action::RefuseLeMans), false, true, false), [Cue::Select, Cue::OverlayOff]);
        assert!(Page::ConfirmSkipLeMans.popup() && !Page::LeMans.popup() && !Page::TeamName(String::new()).popup());
    }

    /// The sponsor designer pages (F808): eight slots; a slot lists the
    /// available offers best first, with Remove and Swap only when filled;
    /// Remove opens a Yes/No popup; Swap lists the other seven slots.
    /// The page of the free car: Sell asks first, eBay opens its terms, and a
    /// listed car can only be washed.
    fn a_car_page_sells_and_washes(cat: &Catalogue, career: &Career, root: &Path) {
        let mut s = Screen::new(cat.clone(), career.clone(), std::env::temp_dir(), Labels::default(), root.into());
        let of = |s: &Screen| s.actions().into_iter().map(|r| r.1).collect::<Vec<_>>();
        s.page = Page::Car(0);
        let terms = grid_tools::career::ebay::SaleTerms { events: 1, start: 22_000, fixed: 55_000 };
        assert_eq!(of(&s), [Action::Go(Page::SellConfirm(0)), Action::Go(Page::SellEbay(0, terms)), Action::WashCar(0)]);
        s.page = Page::SellConfirm(0);
        assert_eq!((of(&s), s.parent()), (vec![Action::Go(Page::Car(0)), Action::SellCar(0)], Some(Page::Car(0))));
        s.page = Page::SellEbay(0, terms);
        assert_eq!(of(&s).last(), Some(&Action::Go(Page::SellEbayConfirm(0, terms))));
        s.page = Page::SellEbayConfirm(0, terms);
        assert_eq!((of(&s), s.parent()), (vec![Action::Go(Page::SellEbay(0, terms)), Action::ListCar(0)], Some(Page::SellEbay(0, terms))));
        s.page = Page::SellEbay(0, terms);
        s.step_choice(Choice::SaleStart, true);
        s.step_choice(Choice::SaleEvents, false);
        assert_eq!(s.page, Page::SellEbay(0, grid_tools::career::ebay::SaleTerms { events: 2, start: 21_500, fixed: 55_000 }));
        // Held, a price speeds up.
        (0..10).for_each(|_| s.step_choice(Choice::SaleFixed, false));
        s.step_choice(Choice::SaleFixed, false);
        assert!(matches!(s.page, Page::SellEbay(_, t) if t.fixed == 55_000 + 20 * 500), "{:?}", s.page);
        s.career.list_on_ebay(cat, 0, 21_500, 65_000, 2).unwrap();
        s.page = Page::Car(0);
        assert_eq!(of(&s), [Action::WashCar(0)]);
        assert!(s.info().iter().any(|l| l.starts_with("On eBay: listed")), "{:?}", s.info());
    }

    /// Mod liveries in the career (docs/MODS.md section 5): the Car page of
    /// a model a mod adds liveries for steps through the team livery and
    /// each mod livery; the choice is saved, the player's car in the
    /// team's events wears it and the race profile names it.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn a_mod_livery_chosen_on_the_car_page_reaches_the_race() {
        use grid_tools::career::state::OwnedCar;
        let (cat, routes, root) = catalogue();
        let mut career = new_career(&cat);
        career.add_money(&cat, cat.start_money);
        career.cars.push(OwnedCar {
            vehicle_id: 9,
            livery: 0,
            race_wins: 0,
            event_wins: 0,
            major_crashes: 0,
            odometer_m: 0.0,
            paid: 0,
            carry: Default::default(),
        });
        let car = career.cars.len() - 1;
        a_car_page_sells_and_washes(&cat, &career, &root);
        let dir = std::env::temp_dir().join(format!("grid-career-livery-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut s = Screen::new(cat, career, dir.clone(), Labels::default(), root.clone());
        s.page = Page::Car(car);
        assert_eq!(s.stem(9), "bmw");
        // Without a mod livery the page has no Livery row.
        assert!(!s.actions().iter().any(|(_, a)| matches!(a, Action::CarLivery(..))));
        s.extra_liveries.insert("bmw".into(), vec![(20, "my-mod".into()), (21, "other".into())]);
        let row = |s: &Screen| s.actions().into_iter().find(|(_, a)| matches!(a, Action::CarLivery(..))).unwrap();
        assert_eq!(row(&s), ("Livery: Team livery".to_owned(), Action::CarLivery(9, 20)));
        s.set_car_livery(9, 20).unwrap();
        assert_eq!(s.message, "The bmw races in my-mod.");
        assert_eq!(row(&s), ("Livery: my-mod".to_owned(), Action::CarLivery(9, 21)));
        s.set_car_livery(9, 21).unwrap();
        assert_eq!(row(&s).1, Action::CarLivery(9, 0));
        s.set_car_livery(9, 20).unwrap();
        let saved = grid_tools::career::save::load(&dir.join(SAVE)).unwrap();
        assert_eq!(saved.mod_liveries, BTreeMap::from([(9, 20)]));
        // A livery whose mod is gone falls back to the team livery.
        let mods = std::mem::take(&mut s.extra_liveries);
        assert_eq!(s.car_livery(9), 0);
        s.extra_liveries = mods;
        assert_eq!(s.car_livery(9), 20);
        // bmw_si_tour with the team's BMW: the player's car is livery 20 and
        // the profile says so.
        s.refresh_offers(&routes, &Labels::default(), &root);
        let index = s.offers.iter().position(|o| o.event_id == 7).expect("bmw_si_tour offered");
        s.start(index, "bmw").unwrap();
        let e = s.current.as_ref().unwrap();
        assert_eq!((e.field[0].entrant, e.field[0].livery), (Entrant::Player, 20));
        let profile = field_profile(&e.field, &e.races[0], None);
        assert!(profile.contains("\ncar = bmw\nlivery = 20\n"), "{profile}");
        let mut set = crate::settings::Settings::new();
        set.apply(&profile, Path::new(".")).unwrap();
        assert_eq!(set.livery, Some(20));
        // Back on the team livery the line is left out.
        s.set_car_livery(9, 0).unwrap();
        assert!(s.career.mod_liveries.is_empty());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn the_sponsor_designer_lists_slots_replacements_remove_and_swap() {
        use grid_tools::career::state::SPONSOR_SLOTS;
        let (cat, _, root) = catalogue();
        let mut career = new_career(&cat);
        // bmw_si_tour's offers 5 (3,000), 64 (2,150), 65 (1,350) [D].
        career.sponsor_offers = vec![64, 65, 5];
        let mut s = Screen::new(cat, career, std::env::temp_dir(), Labels::default(), root.clone());
        s.page = Page::Sponsors;
        let rows = s.actions();
        assert_eq!(rows.len(), SPONSOR_SLOTS, "{rows:?}");
        assert_eq!(rows[0], ("Major (pays double): empty".to_owned(), Action::Go(Page::SponsorSlot(0))));
        assert_eq!(rows[7].1, Action::Go(Page::SponsorSlot(7)));
        s.page = Page::SponsorSlot(0);
        let places: Vec<Action> = s.actions().into_iter().map(|r| r.1).filter(|a| matches!(a, Action::PlaceSponsor(..))).collect();
        assert_eq!(places, [Action::PlaceSponsor(0, 5), Action::PlaceSponsor(0, 64), Action::PlaceSponsor(0, 65)]);
        assert!(!s.actions().iter().any(|r| matches!(r.1, Action::Go(Page::SponsorClear(_) | Page::SponsorSwap(_)))));
        s.career.place_in_slot(5, 0).unwrap();
        let rows = s.actions();
        assert!(rows.iter().any(|r| r.1 == Action::Go(Page::SponsorClear(0))), "{rows:?}");
        assert!(rows.iter().any(|r| r.1 == Action::Go(Page::SponsorSwap(0))));
        assert!(!rows.iter().any(|r| r.1 == Action::PlaceSponsor(0, 5)), "a placed offer is not available");
        assert_eq!(s.parent(), Some(Page::Sponsors));
        // Exit in the main menu asks first; No and Back keep the game.
        s.page = Page::ExitAsk;
        assert!(s.page.popup() && s.page.saved_event_prompt());
        assert_eq!(s.actions().into_iter().map(|r| r.1).collect::<Vec<_>>(), [Action::Go(Page::Home), Action::Quit]);
        assert_eq!((s.parent(), s.sheet().lines.len()), (Some(Page::Home), 2));
        s.page = Page::SponsorClear(0);
        assert!(s.page.popup());
        assert_eq!(s.actions()[1].1, Action::ClearSponsorSlot(0));
        assert!(s.page.yes_no(), "No first, Yes chosen");
        // A question on the shared panel: its text, two answers, no facts.
        let sheet = s.sheet();
        assert_eq!((sheet.lines.len(), sheet.prompts.len(), sheet.wide), (2, 2, false));
        assert!(!sheet.question.is_empty() && sheet.body.is_empty());
        assert_eq!(s.parent(), Some(Page::SponsorSlot(0)));
        // The team mate search's filters step both ways round, any region included.
        s.page = Page::TeamMate;
        assert!(s.actions().is_empty() && s.mate_page().is_none(), "no mate before the first licence");
        s.career.team_founded = true;
        s.career.reputation[Region::Europe as usize] = 97_500;
        s.open_search();
        assert_eq!(s.sheet().lines.iter().map(|l| l.kind).collect::<Vec<_>>(), [Kind::Choice; 3]);
        s.turn_filter(&Action::CycleRegion, true);
        assert_eq!(s.mate_search.region, None);
        s.turn_filter(&Action::CycleRegion, false);
        assert_eq!(s.mate_search.region, Some(Region::Europe));
        s.page = Page::SponsorSwap(0);
        let to: Vec<Action> = s.actions().into_iter().map(|r| r.1).filter(|a| matches!(a, Action::SwapSponsors(..))).collect();
        assert_eq!(to, (1..SPONSOR_SLOTS).map(|t| Action::SwapSponsors(0, t)).collect::<Vec<_>>());
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn the_garage_shows_both_designers_as_the_original() {
        use crate::garage_menu::designer::{BRANDING, Content, Pressed, SPONSORS};
        let (cat, _, root) = catalogue();
        let mut career = new_career(&cat);
        career.sponsor_offers = vec![64, 65, 5, 71, 72, 73];
        let dir = std::env::temp_dir().join(format!("grid-career-designers-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut s = Screen::new(cat, career, dir.clone(), Labels::default(), root);
        let hold = designers::Hold::default();
        let press = |s: &mut Screen, nav: Nav, pressed| s.design(&nav, hold, pressed, 0.02);
        let (right, down) = (Nav { right: true, ..default() }, Nav { down: true, ..default() });
        let (select, back) = (Nav { select: true, ..default() }, Nav { back: true, ..default() });
        s.page = Page::Sponsors;
        assert!(s.designer_view().is_none(), "no garage, no glyph");
        s.designers = true;
        let view = s.designer_view().unwrap();
        assert_eq!((view.glyph, view.ring.as_ref().unwrap().items.len()), (SPONSORS, 8));
        assert!(!view.hidden.iter().any(|part| part.ends_with("x2")), "the major one pays double");
        // A step along the ring, then the list of four of the six offers.
        assert_eq!(press(&mut s, right, None), None);
        assert_eq!(s.cursor, 1);
        assert!(s.designer_view().unwrap().hidden.iter().any(|part| part.ends_with("x2")));
        assert_eq!(press(&mut s, select, None), Some(Action::Go(Page::SponsorSlot(1))));
        (s.page, s.cursor) = (Page::SponsorSlot(1), 0);
        let new = |s: &Screen| s.designer_view().unwrap().contents.keys().filter(|key| key.ends_with("new_icon")).count();
        assert_eq!((new(&s), s.designer_view().unwrap().ring), (4, None));
        for _ in 0..7 {
            press(&mut s, down, None);
        }
        assert_eq!((s.cursor, s.designer_view().unwrap().chosen), (5, vec!["main/menu/available/3".to_owned()]));
        let offers = s.career.available_sponsors(&s.cat);
        assert_eq!(press(&mut s, Nav::default(), Some(Pressed::Choice(3))), Some(Action::PlaceSponsor(1, offers[5])));
        assert_eq!(new(&s), 0, "the list has shown them");
        s.career.place_in_slot(offers[5], 1).unwrap();
        // Remove and Swap stand beside the ring.
        (s.page, s.cursor) = (Page::Sponsors, 1);
        assert_eq!(press(&mut s, Nav { button3: true, ..default() }, None), Some(Action::Go(Page::SponsorClear(1))));
        assert_eq!(press(&mut s, Nav { button4: true, ..default() }, None), Some(Action::Go(Page::SponsorSwap(1))));
        s.page = Page::SponsorClear(1);
        assert_eq!(s.parent(), Some(Page::Sponsors));
        s.page = Page::SponsorSwap(1);
        press(&mut s, right, None);
        assert_eq!(s.designer_view().unwrap().ring.unwrap().marked, Some(1));
        assert_eq!(press(&mut s, select, None), Some(Action::SwapSponsors(1, 2)));
        // Team Branding: Colours, Base, one pill on; Back twice, and out.
        s.page = Page::Home;
        s.tidy_bench();
        let first = s.livery_draft().unwrap();
        s.page = Page::Livery(first);
        s.tidy_bench();
        assert_eq!(s.designer_view().unwrap().glyph, BRANDING);
        press(&mut s, down, None);
        press(&mut s, select, None);
        assert!(s.designer_view().unwrap().shown.contains(&("main/liv_titles/4_c_button", "menu_in")));
        press(&mut s, select, None);
        let ring = s.designer_view().unwrap().ring.unwrap();
        assert!(ring.pills == "colour_pills" && matches!(ring.items[0], Content::Colour(_)), "{ring:?}");
        press(&mut s, Nav { left: ring.index > 0, right: ring.index == 0, ..default() }, None);
        let Page::Livery(now) = s.page else { panic!("the page stays") };
        assert!(now.colours[0] != first.colours[0] && now.colours[1..] == first.colours[1..]);
        assert_eq!(press(&mut s, Nav { button3: true, ..default() }, None), Some(Action::Go(Page::LiveryUndo(now))));
        s.page = Page::LiveryUndo(now);
        assert_eq!(s.actions()[1].1, Action::Go(Page::Livery(first)), "Undo brings the first livery back");
        s.page = Page::Livery(now);
        assert_eq!([press(&mut s, back, None), press(&mut s, back, None)], [None, None]);
        // In the free view there is only the car, and Back ends it.
        press(&mut s, Nav { button6: true, ..default() }, None);
        assert!(s.designer_view().unwrap().shown.is_empty() && s.design_prompts().len() == 1);
        assert_eq!(press(&mut s, back, None), None);
        assert_eq!(press(&mut s, back, None), Some(Action::PaintTeam(now)), "the way out keeps the livery");
        std::fs::remove_dir_all(&dir).ok();
    }

    /// The season pages on the purchased data: a seeded season lands on
    /// the team name keyboard, GRID World routes to the Le Mans choice
    /// while Le Mans is pending, its driver offers are the Le Mans ones,
    /// skipping lands on End Of Season and Continue starts season 2.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn a_seeded_season_walks_le_mans_and_the_season_screens() {
        let (cat, routes, root) = catalogue();
        let mut career = new_career(&cat);
        seed_season(&cat, &mut career);
        assert_eq!(career.season_state(), SeasonState::LeMansPending);
        let dir = std::env::temp_dir().join(format!("grid-career-season-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut s = Screen::new(cat, career, dir.clone(), Labels::default(), root.clone());
        let db = grid_tools::read_database(&root).unwrap();
        s.names = Names::load(&root, &db, &routes, &s.labels);
        assert_eq!(s.landing(Page::Home), Page::TeamName(String::new()));
        s.page = Page::TeamName(String::new());
        assert_eq!(s.actions(), vec![("OK: My Team".to_owned(), Action::NameTeam("My Team".into()))]);
        s.career.team_name = "My Team".into();
        assert_eq!(s.landing(Page::Home), Page::Home);
        // The founded team's designer leads on to GRID World.
        s.page = Page::Livery(s.livery_draft().unwrap());
        assert_eq!(s.parent(), Some(Page::Team));
        s.on_way_in = true;
        assert_eq!(s.parent(), Some(Page::Home));
        // The first Pro licence brings the team mate page once.
        s.career.reputation[Region::Europe as usize] = 97_500;
        assert_eq!(s.landing(Page::Home), Page::TeamMate);
        s.page = s.landing(Page::Home);
        s.present_team_mates().unwrap();
        assert_eq!((s.parent(), s.landing(Page::Home)), (Some(Page::Home), Page::Home));
        assert!(save::load(&dir.join(SAVE)).unwrap().scene_seen(GarageScene::SecondGarage));
        s.page = Page::Team;
        s.present_team_mates().unwrap();
        s.page = Page::TeamMate;
        assert_eq!(s.parent(), Some(Page::Team), "from My Team later on");
        the_team_mate_page_goes_through_its_steps(&mut s);
        s.career.reputation[Region::Europe as usize] = 0;
        s.refresh_offers(&routes, &Labels::default(), &root);
        let lemans = s.career.lemans_offers_shown(&s.cat);
        eprintln!(
            "le mans offers shown {lemans:?}, runnable {:?}, team entries {:?}",
            s.driver_offers.iter().map(|o| o.offer_id).collect::<Vec<_>>(),
            s.offers.iter().map(|o| o.event_id).collect::<Vec<_>>()
        );
        assert!(s.driver_offers.iter().all(|o| lemans.contains(&o.offer_id)));
        assert!(!s.driver_offers.is_empty(), "a Le Mans driver offer runs");
        assert!(s.offers.iter().all(|o| s.event_region(o.event_id) == Some(Region::LeMans)));
        s.page = Page::Home;
        assert_eq!(s.actions()[0].1, Action::Go(Page::LeMans));
        assert_eq!(s.actions()[1].1, Action::Go(Page::LeMans));
        s.page = Page::DriverOffers;
        assert_eq!(s.parent(), Some(Page::LeMans));
        // Taking the Le Mans offer races the series' field.
        s.take_offer(0).unwrap();
        let e = s.current.take().unwrap();
        assert!(e.lemans.is_some() && e.field.len() > 12, "{e:?}");
        assert!(e.field.iter().all(|f| f.entrant != Entrant::TeamMate));
        let offer = &s.cat.driver_offers[&e.offer.unwrap()];
        assert_eq!((e.field[0].stem.as_str(), e.field[0].livery), (offer.livery.split('_').next().unwrap(), livery_index(&offer.livery)));
        // The team livery goes to own-team events only, as a pattern file
        // that exists and three table colours.
        s.career.team_founded = true;
        s.career.team_livery = TeamLivery::first(&s.cat.livery_choices);
        assert_eq!(team_livery_line(&s.cat, &s.career, &e), "", "a driver offer races in its team's livery");
        let own = InProgress { offer: None, ..e.clone() };
        let line = team_livery_line(&s.cat, &s.career, &own);
        let mut settings = crate::settings::Settings::new();
        settings.apply(&format!("[game]\n{line}"), Path::new(".")).unwrap();
        let design = settings.team_livery.unwrap_or_else(|| panic!("{line:?}"));
        assert!(grid_formats::game_fs::is_file(root.join("cars/user_liveries/liveries").join(&design.pattern)), "{line}");
        // An event or an offer left without a result counts for the season
        // (0x67BDA0).
        s.career.season.clear();
        for (left, count) in [(e, 1), (own, 2)] {
            std::fs::write(dir.join(EVENT), left.write()).unwrap();
            s.current = Some(left);
            s.abandon().unwrap();
            assert!(s.current.is_none() && !dir.join(EVENT).exists());
            assert_eq!(s.career.season.len(), count);
            assert_eq!(save::load(&dir.join(SAVE)).unwrap().season.len(), s.career.season.len());
        }
        s.career.season = vec![SeasonEntry::Event(0); 4];
        s.career.refuse_lemans();
        assert_eq!(s.landing(Page::Home), Page::SeasonEnd);
        // End Of Season leads through Driver Rankings and Team Rankings,
        // each opened on the player's row, before the season ends.
        s.career.ensure_leaderboards(&s.cat);
        s.page = Page::SeasonEnd;
        let Action::Go(drivers @ Page::Rankings { board: Board::Drivers, season_end: true, .. }) = s.actions()[0].1.clone()
        else {
            panic!("{:?}", s.actions())
        };
        s.page = drivers;
        assert_eq!(s.parent(), None);
        let lines = s.info();
        eprintln!("{}", lines.join("
"));
        assert!(lines.iter().any(|l| l.starts_with('>') && l.contains("You")), "{lines:?}");
        assert!(lines.iter().filter(|l| l.contains(". ")).count() == RANK_ROWS, "{lines:?}");
        let Action::Go(teams @ Page::Rankings { board: Board::Teams, season_end: true, .. }) = s.actions()[0].1.clone()
        else {
            panic!("{:?}", s.actions())
        };
        s.page = Page::SeasonEnd;
        let end = s.glyph_page().unwrap();
        assert_eq!(end.texts["stat_2/content"], s.cat.money(s.career.season_totals().money));
        assert_eq!((end.texts.len(), end.texts["title"].as_str()), (8, "End Of Season"));
        s.page = teams;
        assert_eq!(s.rank_table().unwrap().caption, "End of Season");
        assert!(matches!(s.parent(), Some(Page::Rankings { board: Board::Drivers, season_end: true, .. })));
        assert!(s.info().iter().any(|l| l.starts_with("> ") || l.starts_with('>')));
        assert_eq!(s.actions()[0].1, Action::EndSeason);
        assert!(s.actions().iter().all(|(label, _)| label != "Back"));
        // From My Team the boards have Back.
        s.page = Page::Team;
        let rows = s.actions();
        assert!(rows.iter().any(|(_, a)| matches!(a, Action::Go(Page::Rankings { board: Board::Teams, season_end: false, .. }))));
        s.page = s.rank_page(Board::Drivers, grid_tools::career::leaderboard::PLAYER, false);
        assert_eq!(s.parent(), Some(Page::Team));
        assert_eq!((s.turns(2, false), s.turns(1, false), s.turns(OPTIONS_ZONE, true)), (Some(true), Some(false), Some(true)));
        // The garage's table: the player is chosen and on show; the keys and
        // the list's own movement keep the chosen entry on it.
        let table = s.rank_table().unwrap();
        assert_eq!((table.rows.len(), table.total), (RANK_ROWS, s.career.leaderboards.drivers.len()));
        assert_eq!(table.rows[table.chosen].name, "Player One");
        assert_eq!(table.rows[table.chosen].flag.as_deref(), Some("f_earth"));
        let start = s.page.clone();
        assert!(s.rank_move(-100_000, None, 0));
        assert!(matches!(s.page, Page::Rankings { top: 0, at: 0, .. }), "{:?}", s.page);
        assert!(!s.rank_move(-1, None, 0));
        assert!(s.rank_move(RANK_ROWS as i32, None, 0));
        assert!(matches!(s.page, Page::Rankings { top: 1, at: 12, .. }), "{:?}", s.page);
        assert!(s.rank_move(0, None, 20));
        assert!(matches!(s.page, Page::Rankings { top: 21, at: 21, .. }), "{:?}", s.page);
        assert!(s.rank_move(0, Some(25), 0));
        assert!(matches!(s.page, Page::Rankings { top: 21, at: 25, .. }), "{:?}", s.page);
        let (me, _) = s.rank_find().unwrap();
        s.page = s.rank_page(Board::Drivers, me, false);
        assert_eq!(s.page, start);
        let next = s.actions().into_iter().find(|(l, _)| l == "Next" || l == "Previous");
        assert!(next.is_some(), "{:?}", s.actions());
        // Hire driver: on the in-season driver board once a team mate can be
        // hired; every driver on show but the player can be approached.
        let europe = &mut s.career.reputation[Region::Europe as usize];
        *europe = (*europe).max(s.cat.ranks[1].reputation_to_unlock);
        assert!(s.career.can_hire(&s.cat));
        let Some((label, Action::Go(pick @ Page::RankHire(_)))) =
            s.actions().into_iter().find(|(_, a)| matches!(a, Action::Go(Page::RankHire(_))))
        else {
            panic!("{:?}", s.actions())
        };
        assert_eq!(label, "Hire driver");
        s.page = pick;
        assert_eq!(s.parent().map(|p| matches!(p, Page::Rankings { board: Board::Drivers, season_end: false, .. })), Some(true));
        let picks: Vec<i32> = s
            .actions()
            .into_iter()
            .filter_map(|(_, a)| if let Action::RankHire(id) = a { Some(id) } else { None })
            .collect();
        assert_eq!(picks.len(), RANK_ROWS - 1, "{:?}", s.actions());
        assert!(!picks.contains(&grid_tools::career::leaderboard::PLAYER));
        // Without money every approach is turned down or fails for funds.
        s.career.money = 0;
        s.rank_hire(picks[0]).unwrap();
        assert!(
            s.message.starts_with("Approach Rejected! ") || s.message.starts_with("Insufficient Funds"),
            "{}",
            s.message
        );
        assert!(matches!(s.page, Page::RankHire(_)));
        // A pool driver within the player's rank is hired and shown.
        s.career.money = 100_000_000;
        let ok = s
            .cat
            .hireable
            .iter()
            .map(|h| h.driver_id)
            .find(|&id| s.career.leaderboard_hire(&s.cat, id) == grid_tools::career::LeaderboardHire::Hire)
            .expect("a hireable driver");
        s.rank_hire(ok).unwrap();
        assert_eq!(s.page, Page::TeamMate);
        assert_eq!(s.actions().into_iter().map(|r| r.1).collect::<Vec<_>>(), [Action::Go(Page::MateHire(ok))]);
        s.hire_mate(ok).unwrap();
        assert_eq!(s.career.team_mate.as_ref().map(|t| t.driver_id), Some(ok));
        s.page = s.rank_page(Board::Drivers, grid_tools::career::leaderboard::PLAYER, false);
        assert!(s.career.end_season(&s.cat));
        assert_eq!(s.career.season_number, 2);
        assert_eq!(s.landing(Page::Home), Page::Home);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Three applicants, the question, the hired mate, the search and its
    /// results, on a career that may hire and has no mate.
    fn the_team_mate_page_goes_through_its_steps(s: &mut Screen) {
        use crate::garage_menu::pages::Pressed;
        let before = (s.career.money, s.career.team_mate_pool.clone(), s.career.team_mate.take(), s.career.team_mate_spending);
        s.career.money = 5_000_000;
        s.career.team_mate_pool = s.cat.hireable.iter().filter(|h| h.rank_id == 1).map(|h| h.driver_id).collect();
        s.page = Page::TeamMate;
        s.mate_desk = None;
        let shown = |s: &Screen| s.mate_page().expect("the page in the garage");
        let view = shown(s);
        assert_eq!((view.event.as_deref(), view.hidden.as_slice()), (Some("first_enter"), &["pill_current".to_owned()][..]));
        assert_eq!((s.actions().len(), view.choices.map(|c| c.1), s.mate_prompts().len()), (3, Some(1), 2));
        assert!(!s.step_back(), "nothing to go back to");
        // The second applicant's card, his chart and the question.
        assert!(!s.mate_pressed(Pressed::Choice(2)));
        assert!(s.mate_pressed(Pressed::Choice(2)), "a second press asks");
        let Action::Go(Page::MateHire(driver)) = s.actions()[1].1 else { panic!("a question before the hire") };
        let view = shown(s);
        assert_eq!(view.texts["pill_result_2/header"], s.driver_name(driver));
        assert!(view.texts["pill_result_2/fee_content"].contains("% of winnings"));
        assert!(!view.texts["pill_result_2/rank_content"].is_empty() && !view.texts["pill_result_2/speciality_content"].is_empty());
        assert!(view.pictures["pill_result_2/flag"].starts_with("image_flag_"));
        assert!(view.slices.len() == 5 && view.slices.values().any(|v| *v > 0.));
        s.page = Page::MateHire(driver);
        assert!(s.page.popup() && s.parent() == Some(Page::TeamMate));
        assert_eq!(shown(s).choices.map(|c| c.1), Some(2), "his card stays chosen under the question");
        s.hire_mate(driver).unwrap();
        // Up goes his card; Fire and Replace opens the filters.
        assert_eq!((s.page.clone(), s.career.team_mate.as_ref().map(|t| t.driver_id)), (Page::TeamMate, Some(driver)));
        let view = shown(s);
        assert_eq!((view.event.as_deref(), &view.texts["pill_current/header"]), (Some("first_select_2"), &s.driver_name(driver)));
        assert_eq!(s.actions()[0].1, Action::OpenMateSearch);
        s.open_search();
        assert_eq!((shown(s).event.as_deref(), s.actions().len()), (Some("search"), 3));
        s.mate_pressed(Pressed::Arrow(6, false));
        assert_eq!((s.cursor, s.mate_search.share), (2, Some(1)));
        assert_eq!(shown(s).texts["winnings/content"], "11-20%");
        s.run_search();
        let results = s.desk().results;
        assert!(!results.is_empty() && !results.contains(&driver), "{results:?}");
        assert_eq!((shown(s).event.as_deref(), s.mate_prompts().len()), (Some("results"), 3));
        // Another mate takes the place without a refund; Back leads step by step.
        assert!(s.step_back() && s.step_back() && !s.step_back());
        assert_eq!(shown(s).event.as_deref(), Some("search_cancel"));
        s.run_search();
        let money = s.career.money;
        s.hire_mate(results[0]).unwrap();
        assert_eq!(shown(s).event.as_deref(), Some("select_1"));
        assert!(s.career.money <= money);
        // Without the money the page says so and nobody is hired.
        s.run_search();
        s.career.money = -1;
        let next = s.desk().results[0];
        s.hire_mate(next).unwrap();
        assert!(s.career.team_mate.as_ref().is_some_and(|t| t.driver_id == results[0]) && !s.message.is_empty());
        s.message.clear();
        s.mate_desk = None;
        s.cursor = 0;
        s.mate_search = team_mate::first_search();
        (s.career.money, s.career.team_mate_pool, s.career.team_mate, s.career.team_mate_spending) = before;
    }

    /// The garage's trades and a paid event unlock their achievements once,
    /// show them, and leave a script's career alone.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn trades_and_a_paid_event_unlock_achievements() {
        use grid_tools::career::state::HiredTeamMate;
        let (cat, routes, root) = catalogue();
        let dir = std::env::temp_dir().join(format!("grid-career-unlocks-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut career = new_career(&cat);
        career.add_money(&cat, cat.start_money);
        career.money = 900_000;
        let car = cat.vehicles.values().find(|v| v.purchasable && v.id != cat.initial_vehicle_id).unwrap().clone();
        let id = |a: Achievement| dir.join("achievements").join(match a {
            Achievement::FirstWheels => "first-career-car-purchase.unlock",
            Achievement::PowerSeller => "sell-car-for-profit.unlock",
            Achievement::HireAndFire => "hire-higher-ranked-teammate.unlock",
            Achievement::TeamWin => "first-career-team-event-win.unlock",
            Achievement::FullRep => "max-race-reputation.unlock",
            _ => unreachable!(),
        });
        let lookup = Lookup { routes, root: root.clone() };
        for counts in [false, true] {
            let mut s = Screen::new(cat.clone(), career.clone(), dir.clone(), Labels::default(), root.clone());
            s.counts = counts;
            let go = |s: &mut Screen, action| act(s, action, &mut crate::transition::Fade::clear(), &mut false, &lookup, &Labels::default());
            go(&mut s, Action::BuyNew(car.id));
            let at = s.career.cars.iter().position(|c| c.vehicle_id == car.id).unwrap();
            assert_eq!(s.career.cars[at].paid, car.purchase_price);
            assert_eq!(id(Achievement::FirstWheels).exists(), counts);
            assert_eq!(s.message.ends_with("Achievement unlocked: First Wheels"), counts, "{}", s.message);
            // Sold to the dealer below its price, then one bought cheaply.
            go(&mut s, Action::SellCar(at));
            assert!(!id(Achievement::PowerSeller).exists() && !s.message.contains("Achievement"), "{}", s.message);
            go(&mut s, Action::BuyNew(car.id));
            assert!(!s.message.contains("Achievement"), "once only: {}", s.message);
            let at = s.career.cars.iter().position(|c| c.vehicle_id == car.id).unwrap();
            s.career.cars[at].paid = car.sale_price - 1;
            go(&mut s, Action::SellCar(at));
            assert_eq!(id(Achievement::PowerSeller).exists(), counts);

            // A better ranked team mate for the old one.
            let ranked = |rank| cat.hireable.iter().find(|h| h.rank_id == rank).unwrap().driver_id;
            s.career.reputation[Region::Europe as usize] = 97_500;
            s.career.team_mate = Some(HiredTeamMate { driver_id: ranked(1), winnings_percentage: 10 });
            s.career.team_mate_pool = vec![ranked(2)];
            s.hire_mate(ranked(2)).unwrap();
            assert_eq!(s.career.team_mate.as_ref().map(|t| t.driver_id), Some(ranked(2)));
            assert_eq!(id(Achievement::HireAndFire).exists(), counts);

            // A won event of the team: on the rewards' last page.
            let mut event = InProgress::read(
                "grid-career-event 1\nevent 1\ncar bmw\nfield bmw\nrace tracks/europe/donington/route_0 1 0 0 1\n\
                 entrant p 0 0 bmw 0 You\nentrant a 43 2 bmw 0 Rival\n",
            ).unwrap();
            event.event_id = cat.events.values().find(|e| {
                e.competition_format_id == 1 && !e.head_to_head && cat.tier(e.tier_id).is_some_and(|t| t.region == Region::Europe && !t.driver_offers)
            }).unwrap().id;
            let order = [Entrant::Player, Entrant::Ai { driver: 43, team: 2 }];
            event.results = vec![RaceResult {
                order: order.map(|entrant| Classified { entrant, finished: true, undamaged: true }).to_vec(),
                flashbacks: None,
            }];
            // On Extreme with every option that counts, as the race hands it over.
            let options = grid_tools::career::state::RaceOptions { star_level: 4, pro_mode: true, head_camera: true, ..Default::default() };
            let settings = options::race_settings(options, &grid_tools::source_vehicle::assists::Assists::none());
            event.settings = Some(settings);
            let handed_over = InProgress::read(&event.write()).unwrap();
            assert_eq!(handed_over.settings, Some(settings));
            s.current = Some(handed_over);
            s.collect().unwrap();
            assert_eq!(id(Achievement::TeamWin).exists(), counts);
            assert_eq!(id(Achievement::FullRep).exists(), counts);
            let Page::Rewards(pages, _) = &s.page else { panic!("{:?}", s.page) };
            let shown = pages.iter().flat_map(|p| &p.lines).any(|l| l == "Achievement unlocked: Team Win");
            assert_eq!(shown, counts, "{pages:?}");
            assert!(s.unlocked.is_empty());
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Every career event on the purchased data is offered once its tier
    /// and head-to-head are open (row 182: the multi-round formats run
    /// through the shared career path), and every planned race's profile
    /// loads with its format's discipline.
    /// Where a match's two results stand in the classification: scores in a
    /// Drift GP, whose virtual rival never finishes, else total and gap.
    #[test]
    fn a_race_of_two_gives_the_tree_both_results() {
        use crate::post_race::{Cell, Row};
        let row = |car: usize, time: Cell, score: Option<i64>| Row {
            position: car,
            car,
            name: String::new(),
            time,
            estimated: false,
            best: None,
            vehicle: String::new(),
            score,
            touge: None,
            class: None,
            points: None,
        };
        let out = Cell::Out(grid_tools::race::Out::Wrecked, 0);
        for (rows, expected) in [
            ([row(1, Cell::Running, Some(56_027)), row(0, Cell::Total(80.), Some(41_670))], [Some(41_670.), Some(56_027.)]),
            ([row(1, Cell::Running, Some(56_027)), row(0, out, Some(0))], [None, Some(56_027.)]),
            ([row(0, Cell::Total(80.), None), row(1, Cell::Gap(1.5), None)], [Some(80.), Some(81.5)]),
            ([row(1, Cell::Total(80.), None), row(0, Cell::Gap(0.), None)], [Some(80.), Some(80.)]),
            ([row(1, Cell::Total(80.), None), row(0, out, None)], [None, Some(80.)]),
            ([row(1, out, None), row(0, out, None)], [None, None]),
        ] {
            assert_eq!(pair_results(&rows), Some(expected));
        }
        assert_eq!(pair_results(&[row(0, Cell::Total(80.), None)]), None);
    }

    /// A career knockout in the save: a win plans the next match against the
    /// winner of the neighbouring one, a defeat ends the event with a place
    /// for everybody, and the file keeps the tree.
    #[test]
    fn a_knockout_goes_on_until_the_player_loses() {
        let entrants: String = (1..8).map(|d| format!("entrant a {d} {d} s15 0 Driver {d}\n")).collect();
        let row = (0..8).map(|d| d.to_string()).collect::<Vec<_>>().join(" ");
        let start = InProgress::read(&format!(
            "grid-career-event 1\nevent 37\ncar s15\nfield s15\nrace tracks/japan/haruna/route_1 1 0 5 1\n\
             entrant p 0 0 s15 0 You\n{entrants}tree points\ndrawn {row}\ndrawn {row}\ndrawn {row}\n"
        ))
        .unwrap();
        let play = |won: bool| RaceOut {
            result: RaceResult {
                order: (if won { [0, 1] } else { [1, 0] })
                    .map(|slot| Classified {
                        entrant: if slot == 0 { Entrant::Player } else { Entrant::Ai { driver: 1, team: 1 } },
                        finished: true,
                        undamaged: true,
                    })
                    .to_vec(),
                flashbacks: None,
            },
            duel: Some([Some(50_000.), if won { None } else { Some(60_000.5) }]),
            ..out(&[0], false)
        };
        // The race of a match loads the rivals of those after it.
        assert_eq!(later_rivals(&start, None).as_deref(), Some("s15:0:3,s15:0:7"));
        for (wins, place) in [(0, 8), (1, 4), (2, 2), (3, 1)] {
            let mut e = start.clone();
            for (round, rival) in [1, 3, 7].into_iter().enumerate().take((wins + 1).min(3)) {
                assert!(!e.done());
                assert_eq!(e.next().unwrap().cars, [rival]);
                assert_eq!(later_rivals(&e, None).is_none(), round == 2);
                let mut out = play(round < wins);
                assert_eq!(read_race_out(&write_race_out(&out)).unwrap().duel, out.duel);
                e.classify_result(&mut out, &Career::new());
                assert!(out.result.order.iter().any(|c| c.entrant == e.field[rival].entrant));
                e.add(out);
                assert_eq!(InProgress::read(&e.write()).unwrap(), e);
            }
            assert!(e.done());
            let order = e.knockout.as_ref().unwrap().order().unwrap();
            assert_eq!(order.iter().position(|who| *who == Entrant::Player), Some(place - 1));
            let own = e.knockout.as_ref().unwrap().rounds()[0][0].results;
            assert_eq!(own, [Some(50_000.), if wins > 0 { None } else { Some(60_000.5) }]);
        }
        assert!(InProgress::read(&start.write().replacen("drawn", "drawn 1", 1)).is_err());
        // An event begun before the knockouts were there stays one race.
        let old: String = start.write().lines().filter(|l| !l.starts_with("tree") && !l.starts_with("drawn")).map(|l| format!("{l}\n")).collect();
        let mut e = InProgress::read(&old).unwrap();
        e.add(play(true));
        assert!(e.done() && e.knockout.is_none() && e.races.len() == 1);
    }

    /// A won match leads straight to the next one, a lost one and a won final
    /// to the garage; before the final the player can give up the event.
    #[test]
    fn a_won_match_leads_to_the_next() {
        let dir = std::env::temp_dir().join(format!("grid-app-next-match-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        save::store(&dir.join(SAVE), &Career::new()).unwrap();
        let entrants: String = (1..4).map(|d| format!("entrant a {d} {d} s15 0 Driver {d}\n")).collect();
        let mut e = InProgress::read(&format!(
            "grid-career-event 1\nevent 37\ncar s15\nfield s15\nrace tracks/japan/haruna/route_1 1 0 5 1\n\
             entrant p 0 0 s15 0 You\n{entrants}tree times\ndrawn 1 2 3 4\ndrawn 1 2 3 4\n"
        ))
        .unwrap();
        for (round, won) in [(0, false), (0, true), (1, true)] {
            std::fs::write(dir.join(EVENT), e.write()).unwrap();
            let path = ResultPath::new(dir.join(RESULT), None);
            assert_eq!((path.has_next_round(), path.leads_on(), path.knockout()), (round == 0, false, Some(dir.as_path())));
            let mut result = out(&if won { [0, 1] } else { [1, 0] }, false);
            result.duel = Some([Some(60.), Some(61.)]);
            std::fs::write(dir.join(RESULT), write_race_out(&result)).unwrap();
            assert_eq!(next_match(&dir), won && round == 0, "round {round} won {won}");
            if won {
                e.classify_result(&mut result, &Career::new());
                e.add(result);
            }
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Every knockout of the database fills its tree, and the prizes of the
    /// places are those of the recordings TX, TW, MT and DF (30 and 31 December 2026).
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn the_career_knockouts_pay_the_recorded_prizes() {
        let (cat, routes, root) = catalogue();
        let exists = |p: &str| grid_formats::game_fs::exists(root.join(p));
        let mut career = new_career(&cat);
        career.add_money(&cat, cat.start_money);
        career.reputation = [2_000_000; 5];
        career.head_to_heads = cat.events.values().filter(|e| e.head_to_head).map(|e| e.id).collect();
        let offered = offers(&cat, &career, &routes, &Labels::default(), exists);
        let mut seen = Vec::new();
        for o in offered.iter().filter(|o| knockout::is_knockout(cat.event(o.event_id).unwrap().competition_format_id)) {
            let entry = grid_tools::career::field::Entry::Event(o.event_id);
            let (field, races) = career_plan(&cat, &career, entry, &o.car, 0, &o.races, exists, 1);
            let mut e = InProgress {
                offer: None,
                event_id: o.event_id,
                car: o.car.clone(),
                field_cars: o.field_cars.clone(),
                races,
                field,
                results: Vec::new(),
                settings: None,
                best_lap: None,
                top_mph: None,
                lemans: None,
                knockout: None,
            };
            start_knockout(&cat, &career, &mut e, 1);
            let rounds = e.knockout.as_ref().unwrap_or_else(|| panic!("event {} has {} drivers", o.event_id, e.field.len())).length();
            seen.push((o.event_id, rounds));
            assert_eq!((e.races.len(), e.races[0].cars.as_slice()), (1, [1].as_slice()));
            assert_eq!(InProgress::read(&e.write()).unwrap(), e);
            let prize = |wins: usize| {
                let mut e = e.clone();
                while let Some(rival) = e.next().map(|race| race.cars[0]) {
                    let won = e.results.len() < wins;
                    let mut order = [Entrant::Player, e.field[rival].entrant];
                    if !won {
                        order.reverse();
                    }
                    let order = order.map(|entrant| Classified { entrant, finished: true, undamaged: true }).to_vec();
                    e.add(RaceOut { result: RaceResult { order, flashbacks: None }, ..out(&[0], false) });
                }
                let paid = pay_event(&cat, &mut career.clone(), &e, false).unwrap();
                (paid.position.unwrap() + 1, paid.prize)
            };
            match o.event_id {
                45 => assert_eq!([prize(3), prize(1)], [(1, 20_000), (4, 12_000)]),
                10 => assert_eq!(prize(0), (8, 17_000)),
                46 => assert_eq!(prize(0), (13, 1_750)),
                // Places without points are one.
                id => {
                    let paid = cat.points[&cat.event(id).unwrap().points_id].len();
                    assert_eq!((prize(0).0, prize(rounds).0), ((1 << rounds).min(paid + 1), 1), "event {id}");
                }
            }
        }
        seen.sort_unstable();
        assert_eq!(seen, [(10, 3), (12, 4), (21, 3), (37, 3), (40, 3), (45, 3), (46, 4), (59, 4)]);
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn every_career_event_is_offered_with_its_discipline() {
        let (cat, routes, root) = catalogue();
        let exists = |p: &str| grid_formats::game_fs::exists(root.join(p));
        let mut c = new_career(&cat);
        c.add_money(&cat, cat.start_money);
        c.reputation = [2_000_000; 5];
        c.head_to_heads = cat.events.values().filter(|e| e.head_to_head).map(|e| e.id).collect();
        // The Le Mans 24 tiers open while Le Mans is pending (four counted
        // entries, not refused).
        let mut pending = c.clone();
        pending.season = vec![grid_tools::career::state::SeasonEntry::Event(0); 4];
        let mut offered: BTreeMap<i32, Offer> =
            offers(&cat, &c, &routes, &Labels::default(), exists).into_iter().map(|o| (o.event_id, o)).collect();
        for o in offers(&cat, &pending, &routes, &Labels::default(), exists) {
            offered.entry(o.event_id).or_insert(o);
        }
        // Le Mans selection head-to-heads are the Le Mans tier's rival
        // pairings, run through the Le Mans selection (docs/LE_MANS.md).
        // The events of no career tier are the front end's other modes
        // (garage, network, test drive, free race; CAREER_RESEARCH §1.3).
        let career_events: Vec<_> = cat
            .events
            .values()
            .filter(|e| !(e.use_lemans_selection && e.head_to_head) && cat.tier(e.tier_id).is_some())
            .collect();
        // An event left out must lack runnable layouts for its races: fewer
        // pool layouts that its discipline runs than races (the layouts the
        // port does not load or the AI does not finish, FIDELITY_BACKLOG
        // rows 41 and 82).
        let mut short = Vec::new();
        for e in &career_events {
            if offered.contains_key(&e.id) {
                continue;
            }
            let kind = crate::event_menu::Kind::from_competition_format(e.competition_format_id)
                .unwrap_or_else(|| panic!("event {} format {}", e.id, e.competition_format_id));
            let runnable: std::collections::BTreeSet<&str> = e
                .races
                .iter()
                .filter_map(|r| routes.get(&r.track_model_id))
                .filter(|route| crate::event_menu::supported(kind, route) && exists(route))
                .map(String::as_str)
                .collect();
            let cars = e.vehicles.iter().filter_map(|v| cat.vehicles.get(v)).any(|v| {
                crate::event_menu::runs_car(kind, &v.stem) && exists(&format!("cars/{}", v.stem))
            });
            assert!(cars, "event {} {}: no car of its field runs", e.id, e.name);
            assert!(
                runnable.len() < e.num_competitions as usize,
                "event {} {} not offered with {} runnable layouts for {} races",
                e.id,
                e.name,
                runnable.len(),
                e.num_competitions
            );
            short.push((e.id, e.name.as_str(), runnable.len(), e.num_competitions));
        }
        eprintln!("career events {} offered {} short of layouts {short:?}", career_events.len(), offered.len());
        assert_eq!(offered.len() + short.len(), career_events.len());
        let mut formats = BTreeMap::<i32, usize>::new();
        for o in offered.values() {
            let event = cat.event(o.event_id).unwrap();
            *formats.entry(event.competition_format_id).or_default() += 1;
            if event.use_lemans_selection {
                continue;
            }
            let (field, planned) =
                career_plan(&cat, &c, grid_tools::career::field::Entry::Event(o.event_id), &o.car, 0, &o.races, exists, 1);
            assert_eq!(planned.len(), event.num_competitions as usize, "event {}", o.event_id);
            for r in &planned {
                let (format, race) = career_race(&cat, o.event_id, r).unwrap();
                let profile = with_competition_format(field_profile(&field, r, None), format, race, 1);
                let mut s = crate::settings::Settings::new();
                s.apply(&profile, Path::new(".")).unwrap_or_else(|e| panic!("event {}: {e}\n{profile}", o.event_id));
                let expected = match format {
                    2 => Some("demolition_derby"),
                    3 => Some("drift_battle"),
                    4 => Some("drift_grand_prix"),
                    5 => Some("drift_freestyle"),
                    6 => Some("pro_touge"),
                    7 => Some("midnight_touge"),
                    _ => None,
                };
                assert_eq!(s.discipline.as_deref(), expected, "event {} format {format}", o.event_id);
                match format {
                    4 | 5 => {
                        assert_eq!((s.opponents, s.grid_position), (None, None), "event {}", o.event_id);
                        assert_eq!(s.drift_rivals, Some(r.cars.len()), "event {}", o.event_id);
                        assert!(s.drift_base_result.is_some(), "event {}: base_result_list", o.event_id);
                        assert_eq!(s.time_limit.is_some(), format == 5);
                    }
                    6 | 7 => {
                        assert_eq!((s.opponents, s.laps), (Some(1), Some(1)), "event {}", o.event_id);
                        assert_eq!(s.subroute.is_some(), format == 7);
                    }
                    _ => assert_eq!(s.opponents, Some(r.cars.len()), "event {}", o.event_id),
                }
            }
        }
        eprintln!("offered by format: {formats:?}");
    }

    /// The format lines of a career race (row 182): a Drift GP and a
    /// freestyle run the player alone with the field as named virtual
    /// rivals, a touge pair one opponent from the back.
    #[test]
    fn competition_formats_set_up_the_discipline() {
        let field: Vec<FieldEntry> = (0..4)
            .map(|k| FieldEntry {
                entrant: if k == 0 { Entrant::Player } else { Entrant::Ai { driver: k, team: k } },
                stem: "s15".into(),
                livery: 2,
                name: format!("Driver {k}"),
            })
            .collect();
        let planned = Planned { route: "tracks/japan/haruna/route_1".into(), laps: 2, slot: 1, layout: 5, cars: vec![2, 1, 3] };
        let race = EventRace {
            id: 1,
            track_model_id: 5,
            laps: 2,
            time_limit_seconds: 90,
            order_index: 0,
            player_grid_position_base: 0,
            player_grid_position_range: 0,
            base_results: vec![1_000, 148],
        };
        let load = |format: i32, seed: u32| {
            let mut s = crate::settings::Settings::new();
            s.apply(&with_competition_format(field_profile(&field, &planned, None), format, &race, seed), Path::new("."))
                .unwrap();
            s
        };
        let race_profile = load(1, 0);
        assert_eq!((race_profile.discipline, race_profile.opponents), (None, Some(3)));
        let gp = load(4, 0);
        assert_eq!(gp.discipline.as_deref(), Some("drift_grand_prix"));
        assert_eq!((gp.opponents, gp.grid_position, gp.drift_rivals), (None, None, Some(3)));
        assert_eq!((gp.laps, gp.drift_base_result), (Some(2), Some(1_148.)));
        assert_eq!(gp.opponent_names.as_deref().map(|n| n[0].as_str()), Some("Driver 2"));
        // The staged rival is the last field driver (car 3: its car and livery).
        assert_eq!((gp.drift_rival_car.as_deref(), gp.drift_rival_livery), (Some("s15"), Some(2)));
        assert_eq!(gp.opponent_names.as_deref().and_then(|n| n.last()).map(String::as_str), Some("Driver 3"));
        let later = |value: &str| {
            let mut s = crate::settings::Settings::new();
            s.apply(&format!("[drive]\ndrift_later_rivals = {value}\n"), Path::new(".")).map(|()| s.drift_later_rivals)
        };
        assert_eq!(later("s15:2:24, fd3:0:0").unwrap(), [("s15".to_owned(), 2, 24), ("fd3".to_owned(), 0, 0)]);
        assert!(["", "s15", "s15:2", "s15:2:24:1", "s15:x:24"].iter().all(|value| later(value).is_err()));
        let freestyle = load(5, 0);
        assert_eq!(freestyle.discipline.as_deref(), Some("drift_freestyle"));
        assert_eq!((freestyle.laps, freestyle.time_limit), (None, Some(90.)));
        assert_eq!(freestyle.drift_rival_car, None, "a freestyle stages no rival");
        let pro = load(6, 0);
        assert_eq!(pro.discipline.as_deref(), Some("pro_touge"));
        assert_eq!((pro.laps, pro.opponents, pro.grid_position), (Some(1), Some(1), None));
        let (down, up) = (load(7, 0), load(7, 1));
        for pair in [&pro, &down, &up] {
            assert_eq!(pair.grid_option, crate::settings::GridOption::parse("front"), "the player has slot 0");
        }
        assert_eq!([&down, &up].map(|s| s.discipline.as_deref()), [Some("midnight_touge"); 2]);
        assert_eq!((down.subroute, up.subroute), (Some(0), Some(1)));
        assert_eq!(down.opponents, Some(1));
        assert_eq!(load(2, 0).discipline.as_deref(), Some("demolition_derby"));
        assert_eq!(load(3, 0).discipline.as_deref(), Some("drift_battle"));
    }
}

/// Row 144: an owned car's carried wear (docs/CAREER_DAMAGE_CARRY.md).
#[cfg(test)]
mod carry_tests {
    use super::*;
    use grid_tools::career::data::Vehicle;
    use grid_tools::career::state::TeamLivery;

    fn setup() -> (Catalogue, Career, InProgress) {
        let mut cat = Catalogue::default();
        cat.vehicles.insert(43, Vehicle {
            id: 43,
            stem: "bmw_si_tour".into(),
            region: None,
            class_id: 1,
            purchasable: true,
            purchase_price: 1000,
            sale_price: 500,
            can_enter_le_mans: false,
            max_maintained_dirt: 0.8,
            max_maintained_scratches: 0.5,
            max_maintained_dents: 1.,
        });
        let mut career = Career::new();
        career.money = 10_000;
        career.team_founded = true;
        career.team_livery = Some(TeamLivery { pattern: 0, colours: [0, 1, 2], number: 7 });
        career.buy_car(&cat, 43).unwrap();
        let e = InProgress::read(
            "grid-career-event 1\nevent 7\ncar bmw_si_tour\nfield bmw_si_tour\n\
             race tracks/europe/donington/route_0 1 0 0 1\n\
             entrant p 0 0 bmw_si_tour 0 You\nentrant a 43 2 bmw_si_tour 0 Rival\n",
        )
        .unwrap();
        (cat, career, e)
    }

    fn result(distance_m: Option<f32>, undamaged: bool) -> RaceOut {
        RaceOut {
            result: RaceResult {
                order: [Entrant::Player, Entrant::Ai { driver: 43, team: 43 }]
                    .map(|entrant| Classified { entrant, finished: true, undamaged: undamaged || entrant != Entrant::Player })
                    .to_vec(),
                flashbacks: None,
            },
            wrecked: !undamaged,
            settings: RaceSettings::default(),
            best_lap: None,
            top_mph: None,
            distance_m,
            deformation: None,
            duel: None,
        }
    }

    #[test]
    fn a_race_in_the_user_livery_wears_the_owned_car_and_the_next_race_starts_dirty() {
        let (cat, mut career, e) = setup();
        assert_eq!(career_dirt_line(&cat, &career, &e), "", "a clean car carries nothing");
        // Without a distance (no user livery) nothing is recorded.
        e.carry_wear(&result(None, true), &mut career, &cat);
        assert_eq!(career.cars[0].carry, Default::default());
        // 40 233.6 m = 25 miles → a quarter of the car's maximum dirt.
        e.carry_wear(&result(Some(40_233.6), false), &mut career, &cat);
        assert_eq!(career.cars[0].carry.terminal_damage, 1);
        assert_eq!(career.wrecked_races, 1, "the race engineer's count of earlier wrecks");
        let line = career_dirt_line(&cat, &career, &e);
        let dirt: f32 = line.strip_prefix("career_dirt = ").and_then(|v| v.trim().parse().ok()).unwrap_or_else(|| panic!("{line:?}"));
        assert!((dirt - 0.2).abs() < 1e-4, "{line}");
        let mut settings = crate::settings::Settings::new();
        settings.apply(&format!("[game]\n{line}"), Path::new(".")).unwrap();
        assert_eq!(settings.career_dirt, Some(dirt));
        // A driver offer, an unfounded team or no team livery carry nothing.
        assert_eq!(career_dirt_line(&cat, &career, &InProgress { offer: Some(16), ..e.clone() }), "");
        let mut plain = career.clone();
        plain.team_livery = None;
        assert_eq!(career_dirt_line(&cat, &plain, &e), "");
        // Selling the car drops its wear.
        let mut sold = career.clone();
        sold.sell_car(&cat, 0).unwrap();
        assert_eq!(career_dirt_line(&cat, &sold, &e), "");
    }

    /// Row 144: the race-end snapshot is kept for an owned car whatever the
    /// livery (0x60F950) and goes into the next race's profile (0x656F80).
    #[test]
    fn the_race_end_deformation_snapshot_is_carried_to_the_next_race() {
        let (cat, mut career, e) = setup();
        assert_eq!(career_damage_line(&cat, &career, &e), "");
        let mut snapshot = [0x88; grid_world::deformation_snapshot::BYTES];
        snapshot[0x20] = 0x13;
        let out = RaceOut { deformation: Some(snapshot), ..result(None, true) };
        let back = read_race_out(&write_race_out(&out)).unwrap();
        assert_eq!(back, out);
        // No distance (no user livery): the dirt is not carried, the dents are.
        e.carry_wear(&back, &mut career, &cat);
        assert_eq!(career.cars[0].carry.wash_m, 0.);
        assert_eq!(career.cars[0].carry.deformation, Some(snapshot));
        let line = career_damage_line(&cat, &career, &e);
        let mut plain = career.clone();
        plain.team_livery = None;
        assert_eq!(career_damage_line(&cat, &plain, &e), line, "no livery test");
        let mut settings = crate::settings::Settings::new();
        settings.apply(&format!("[game]\n{line}"), Path::new(".")).unwrap();
        assert_eq!(settings.career_damage, Some(snapshot));
        assert!(crate::settings::Settings::new().apply("[game]\ncareer_damage = 88\n", Path::new(".")).is_err());
        let bad = write_race_out(&out).replace("deformation 88", "deformation 8");
        assert!(read_race_out(&bad).is_err());
        let mut sold = career.clone();
        sold.sell_car(&cat, 0).unwrap();
        assert_eq!(career_damage_line(&cat, &sold, &e), "");
    }

    #[test]
    fn the_result_file_keeps_the_distance_and_rejects_a_bad_one() {
        let out = result(Some(1234.5), true);
        let text = write_race_out(&out);
        assert!(text.contains("distance 1234.5\n"), "{text}");
        assert_eq!(read_race_out(&text).unwrap(), out);
        assert_eq!(read_race_out(&write_race_out(&result(None, true))).unwrap().distance_m, None);
        let bad = text.replace("distance 1234.5", "distance -3");
        assert_eq!(read_race_out(&bad).unwrap().distance_m, None);
    }

    #[test]
    fn race_distance_counts_simulation_ticks_only_in_a_counted_race() {
        let mut d = RaceDistance::new(true);
        d.sample(10, 20.);
        assert_eq!(d.metres(), Some(0.));
        d.sample(15, 20.);
        assert!((d.metres().unwrap() - 20. * 5. * grid_tools::source_vehicle::DELTA).abs() < 1e-3);
        let before = d.metres();
        // A restart (ticks back) keeps the metres driven and re-anchors.
        d.sample(0, 20.);
        assert_eq!(d.metres(), before);
        d.sample(0, f32::NAN);
        assert_eq!(d.metres(), before);
        assert_eq!(RaceDistance::new(false).metres(), None);
    }

    #[test]
    fn the_profile_rejects_a_dirt_level_outside_zero_to_one() {
        let mut settings = crate::settings::Settings::new();
        assert!(settings.apply("[game]\ncareer_dirt = 1.5\n", Path::new(".")).is_err());
        assert!(settings.apply("[game]\ncareer_dirt = dirty\n", Path::new(".")).is_err());
        settings.apply("[game]\ncareer_dirt = 0\n", Path::new(".")).unwrap();
        assert_eq!(settings.career_dirt, Some(0.));
    }
}
