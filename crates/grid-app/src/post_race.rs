//! The original's post-race flow for a Race Day free race
//! ([research](../../../docs/RACE_HUD.md), section "Post-race").
//!
//! Flow `system/flow.bin` branch `f_post` [D]:
//! - finish: `post_race_entry` → OSD off → `post_race_cutscene` →
//!   `post_race_stats_free_race` (stats `position` and `fastest_lap`, select =
//!   Continue) → `stats_flow_looper` → `post_race_results_generic`;
//! - Retire from Race: `retire_race` → replay → `results_show_screen` →
//!   `post_race_results_generic` (no stats screen);
//! - results pills (itemflow order): Continue (`end_race_finish_race`, back
//!   to the front end), View Replay, Exit (`exit_race_confirm`), Restart Race
//!   (`restart_race_confirm`);
//! - terminal damage: `terminal_flash` 1 s and `terminal_fade` 1 s, then
//!   `fr_terminal_damage` (Restart Race, Retire → `retire_race_confirm` →
//!   `end_race_exit_event`, Instant Replay) or `td_terminal_damage` for a test
//!   drive (Restart Test Drive, Finish Test Drive, Instant Replay).
//!
//! Results columns [D 0x52E4F0..0x52E6A8, `race_results`]: position, driver,
//! time, car and team (points only in career events).
//!
//! Drift events (docs/DISCIPLINES.md) [D `f_post` drift links]: finish →
//! `post_race_stats_drift_scores` (`drift_total`) → `post_race_drift_scoreboard`
//! (the same four pills; Continue opens the results) → `post_race_results_drift`;
//! Retire → the scoreboard.
//!
//! Leaving the event (Continue, Exit, Retire from the wreck screen, Finish
//! Test Drive) returns to the event menu when the race was started from it
//! (event_menu.rs), as the original returns to its front end; a race started
//! by a launcher closes the app, back to the launcher.
//! The finish cutscene and some of the original presentation remain open.
pub(crate) mod drift_scene;
mod results_camera;
mod stats_camera;
pub(crate) use results_camera::ResultsCamera;
pub(crate) use stats_camera::StatsCamera;

use crate::input::{Actions, ShiftQueue};
use crate::menu_panel::{Owner, Page, Painter, Pointer};
use crate::pause_menu::{Confirm, Labels, Nav, Repeat, Variant};
use bevy::prelude::*;
use grid_tools::race::{Out, Standings, Status};

/// The time cell of a results row.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cell {
    /// The winner's race time.
    Total(f64),
    /// Behind the winner (finished or estimated).
    Gap(f64),
    /// Out of the race, with the laps completed.
    Out(Out, u32),
    /// Still racing (results shown before the race was finalised).
    Running,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub position: usize,
    pub car: usize,
    pub name: String,
    pub time: Cell,
    /// Finish time was estimated when the race was ended [V 0x90FCD0].
    pub estimated: bool,
    /// (seconds, one-based lap).
    pub best: Option<(f64, usize)>,
    pub vehicle: String,
    /// Drift events: the drift score (a zero score replaced by the virtual
    /// race's estimate, docs/DISCIPLINES.md).
    pub score: Option<i64>,
    /// Pro Touge: each run's time with its penalty (`None` unfinished);
    /// the time column then holds the total (docs/TOUGE.md §7).
    pub touge: Option<TougeTimes>,
    /// Le Mans Series: the car's class name key (`db_lmp1`, ...), shown in
    /// the Class column (`post_race_results_lemans`, F413).
    pub class: Option<String>,
    /// A career race: the points this position scores (the event's points
    /// table, 0 past it), shown in the Points column.
    pub points: Option<i32>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TougeTimes {
    Leg { penalty: f64 },
    Total([Option<f64>; 2]),
}

/// Each car's class name key by car index (the player first) in a Le Mans
/// Series race (docs/SERIES.md).
#[derive(Resource, Clone, Debug, Default)]
pub struct CarClasses(pub Vec<String>);

#[derive(Clone, Debug, Default, PartialEq)]
struct DriverIdentity {
    name: Option<String>,
    /// The first name and the surname, for the race intro's panel.
    names: Option<[String; 2]>,
    team: Option<String>,
    flag: Option<String>,
    vehicle: Option<String>,
}

/// Entrant metadata in runtime car order. The player has a livery at index
/// zero; driver IDs start with the first opponent.
pub(crate) struct ResultEntrants<'a> {
    pub drivers: &'a [Option<i32>],
    pub liveries: &'a [String],
    pub race_day_player_team: bool,
}

/// Presentation metadata keyed by runtime car index, not grid or finish position.
#[derive(Resource)]
pub(crate) struct DriverRoster {
    drivers: Vec<DriverIdentity>,
    class_badges: std::collections::BTreeMap<String, String>,
}

impl DriverRoster {
    pub(crate) fn load(
        root: &std::path::Path,
        profile: &crate::settings::Settings,
        labels: &Labels,
        entrants: ResultEntrants<'_>,
    ) -> Self {
        Self::with_staged_rival(root, profile, labels, entrants, None)
    }

    pub(crate) fn with_staged_rival(
        root: &std::path::Path,
        profile: &crate::settings::Settings,
        labels: &Labels,
        entrants: ResultEntrants<'_>,
        staged_rival: Option<&crate::race_start::drift_stage::Stage>,
    ) -> Self {
        let own_team = profile.results_team.as_ref().filter(|name| !name.is_empty());
        // The original's results row takes the player's name from the profile
        // and shows no flag for him (0x4DF740, 0x5E8790) [D].
        let player = DriverIdentity { team: own_team.cloned(), name: profile.player_name.clone(), ..default() };
        let mut identities = vec![player];
        let Ok(db) = grid_tools::read_database(root) else {
            return Self { drivers: identities, class_badges: default() };
        };
        // The label key and the badge's file stem are separate database
        // columns. Neither depends on the current language or finishing rank.
        let class_badges = db.table("vehicle_class").into_iter().flat_map(|table| table.rows())
            .filter(|class| class.int("lemans_sort_order").is_some_and(|order| order > 0))
            .filter_map(|class| {
                let key = class.text("type_string_id")?;
                let file = class.text("file_string")?;
                Some((format!("db_{key}"), format!("le_mans_class_le_mans_{file}")))
            }).collect();
        let entries = db.table("driver");
        let teams = db.table("team");
        let nations = db.table("nationality");
        let localized = |key: &str| {
            labels.0.as_ref().and_then(|language| {
                language.get(&format!("db_{key}")).or_else(|| language.get(key))
            }).unwrap_or(key).to_owned()
        };
        if let Some(livery) = entrants.liveries.first().and_then(|file| livery_row(&db, file)) {
            identities[0].vehicle = results_vehicle_name(&db, &livery, labels);
            if own_team.is_none() && entrants.race_day_player_team {
                identities[0].team = Some(race_day_livery_team(&db, &livery).map(localized)
                    .unwrap_or_else(|| labels.get("race_results_no_team").to_owned()));
            }
        } else if own_team.is_none() && entrants.race_day_player_team {
            identities[0].team = Some(labels.get("race_results_no_team").to_owned());
        }
        let cars = entrants.liveries.len().max(entrants.drivers.len() + 1)
            .max(1 + usize::from(staged_rival.is_some()));
        for car in 1..cars {
            let i = car - 1;
            // Drift GP's staged last rival is not a car in the live solo field.
            let staged = staged_rival.filter(|_| car + 1 == cars);
            let file = staged.map(|stage| &stage.rival_livery).or_else(|| entrants.liveries.get(car));
            let vehicle = file.and_then(|file| livery_row(&db, file))
                .and_then(|livery| results_vehicle_name(&db, &livery, labels));
            let mut identity = DriverIdentity { vehicle, ..default() };
            let id = staged.and_then(|stage| stage.rival_driver).or_else(|| entrants.drivers.get(i).copied().flatten());
            if let Some(id) = id
                && let Some(entry) = entries.and_then(|table| table.rows().find(|row| row.int("id") == Some(id)))
            {
                let alias = profile.opponent_names.as_ref().and_then(|names| names.get(i))
                    .is_some_and(|alias| !alias.is_empty());
                if !alias {
                    let names = ["first_name_string_id", "surname_string_id"]
                        .map(|field| entry.text(field).map(localized).unwrap_or_default());
                    let name = names.iter().filter(|name| !name.is_empty()).map(String::as_str)
                        .collect::<Vec<_>>().join(" ");
                    identity.name = (!name.is_empty()).then_some(name);
                    identity.names = Some(names);
                }
                let team_id = profile.opponent_teams.as_ref().and_then(|teams| teams.get(i)).copied()
                    .filter(|&id| id > 0).or_else(|| entry.int("team_id"));
                identity.team = team_id.and_then(|id| teams?.rows().find(|row| row.int("id") == Some(id)))
                    .and_then(|team| team.text("name_string_id")).map(localized);
                identity.flag = entry.int("nationality_id")
                    .and_then(|id| nations?.rows().find(|row| row.int("id") == Some(id)))
                    .and_then(|nation| nation.text("file_string"))
                    .filter(|name| !name.is_empty()).map(|name| format!("image_flag_{name}"));
            }
            if profile.teammate == Some(i + 1) && own_team.is_some() {
                identity.team = own_team.cloned();
            }
            identities.push(identity);
        }
        Self { drivers: identities, class_badges }
    }

    /// The name of runtime car `car`: for the player (0) `[game]
    /// player_name`, for the others the database's. `None` without one, or
    /// where the profile gives an alias or the driver is unknown.
    pub(crate) fn name(&self, car: usize) -> Option<&str> {
        self.drivers.get(car).and_then(|driver| driver.name.as_deref())
    }

    /// First name, surname and team of the car a grid intro introduces
    /// (0x58C150). An alias, the player's name and a driver the database does
    /// not know stand whole on the surname's line.
    pub(crate) fn introduced(&self, labels: &Labels, profile: &crate::settings::Settings, car: usize) -> [String; 3] {
        let identity = self.drivers.get(car);
        let alias = car.checked_sub(1).and_then(|i| profile.opponent_names.as_deref()?.get(i))
            .filter(|name| !name.is_empty());
        let [first, name] = match (alias, identity.and_then(|driver| driver.names.clone())) {
            (Some(alias), _) => [String::new(), alias.clone()],
            (None, Some(names)) => names,
            (None, None) => [String::new(), self.name(car).map(str::to_owned).unwrap_or_else(|| {
                if car == 0 { labels.get("default_player_name").to_owned() } else { format!("AI {car}") }
            })],
        };
        [first, name, identity.and_then(|driver| driver.team.clone()).unwrap_or_default()]
    }

    pub(crate) fn paired_drivers(
        &self, labels: &Labels, profile: &crate::settings::Settings, touge: bool,
    ) -> [drift_scene::panels::Driver; 2] {
        let rival = if touge { 1 } else { self.drivers.len().saturating_sub(1).max(1) };
        let rival_alias = profile.opponent_names.as_deref().and_then(|names| names.get(rival - 1))
            .filter(|name| !name.is_empty()).map(String::as_str);
        let rival_name = rival_alias.or_else(|| self.name(rival)).map(str::to_owned)
            .unwrap_or_else(|| format!("AI {rival}"));
        let driver = |index, name| {
            let identity = self.drivers.get(index);
            drift_scene::panels::Driver {
                name,
                team: identity.and_then(|driver: &DriverIdentity| driver.team.clone()).unwrap_or_default(),
                vehicle: identity.and_then(|driver| driver.vehicle.clone()).unwrap_or_default(),
            }
        };
        let player = self.name(0).unwrap_or_else(|| labels.get("default_player_name"));
        [driver(0, player.to_owned()), driver(rival, rival_name)]
    }

    pub(crate) fn badge_textures(&self) -> impl Iterator<Item = &str> {
        self.drivers.iter().filter_map(|driver| driver.flag.as_deref())
            .chain(self.class_badges.values().map(String::as_str))
    }

    fn fill_view(&self, rows: &mut [Row]) -> Vec<ResultIdentity> {
        rows.iter_mut().map(|row| {
            let class = row.class.as_ref().and_then(|key| self.class_badges.get(key)).cloned();
            let Some(driver) = self.drivers.get(row.car) else {
                return ResultIdentity { class, ..default() };
            };
            if let Some(name) = &driver.name {
                row.name.clone_from(name);
            }
            if let Some(vehicle) = &driver.vehicle {
                row.vehicle.clone_from(vehicle);
            }
            ResultIdentity {
                team: driver.team.clone(),
                flag: driver.flag.clone(),
                class,
            }
        }).collect()
    }
}

fn livery_row<'db>(
    db: &'db grid_formats::database::Database,
    file: &str,
) -> Option<grid_formats::database::Row<'db>> {
    db.table("vehicle_livery")?.rows()
        .find(|row| row.text("file_string").is_some_and(|name| file.eq_ignore_ascii_case(name)))
}

/// 0x4D6860: resolve the entrant's livery to its vehicle before localizing
/// its manufacturer and model. A single asset stem can denote multiple cars.
fn results_vehicle_name(
    db: &grid_formats::database::Database,
    livery: &grid_formats::database::Row<'_>,
    labels: &Labels,
) -> Option<String> {
    let vehicle = livery.int("vehicle_id")?;
    let vehicle = db.table("vehicle")?.rows().find(|row| row.int("id") == Some(vehicle))?;
    crate::event_menu::vehicle_name(db, &vehicle, labels)
}

/// 0x51D360: the first named event driver assigned to the player's livery,
/// or the livery's own name (user liveries use the no-team fallback).
fn race_day_livery_team<'db>(
    db: &'db grid_formats::database::Database,
    livery: &grid_formats::database::Row<'db>,
) -> Option<&'db str> {
    if let Some(livery_id) = livery.int("id")
        && let (Some(assignments), Some(drivers), Some(teams)) =
            (db.table("event_driver"), db.table("driver"), db.table("team"))
        && let Some(team) = assignments.rows()
            .filter(|row| row.int("vehicle_livery_id") == Some(livery_id))
            .find_map(|assignment| {
                let id = assignment.int("driver_id")?;
                let driver = drivers.rows().find(|row| row.int("id") == Some(id))?;
                let id = driver.int("team_id")?;
                teams.rows().find(|row| row.int("id") == Some(id))?.text("name_string_id")
            })
    {
        return Some(team);
    }
    livery.text("livery_name_string_id")
        .filter(|name| !name.is_empty() && !name.ends_with("User") && !name.ends_with("user"))
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ResultIdentity {
    pub team: Option<String>,
    pub flag: Option<String>,
    pub class: Option<String>,
}

/// A career race's points table by finishing position (`[game] points`,
/// docs/CAREER_SCREEN.md).
#[derive(Resource, Clone, Debug, Default)]
pub struct RacePoints(pub Vec<i32>);

/// Results rows in classification order. `player_best` replaces car 0's
/// line-timed best lap with its gate-timed one.
pub fn rows(
    standings: &Standings,
    names: &[String],
    vehicles: &[String],
    player_best: Option<(f64, usize)>,
) -> Vec<Row> {
    let order = standings.order();
    let leader = order.first().and_then(|&c| standings.finished(c));
    order
        .iter()
        .enumerate()
        .map(|(rank, &car)| {
            let status = standings.status(car);
            let time = match (status, standings.finished(car), leader) {
                (Status::Out(why), _, _) => {
                    Cell::Out(why, standings.laps_covered(car).floor().max(0.) as u32)
                }
                (_, Some(t), Some(l)) if rank > 0 => Cell::Gap(t - l),
                (_, Some(t), _) => Cell::Total(t),
                _ => Cell::Running,
            };
            Row {
                position: rank + 1,
                car,
                name: names.get(car).cloned().unwrap_or_default(),
                time,
                estimated: status == Status::Estimated,
                best: if car == 0 {
                    player_best.or_else(|| standings.best_lap(car))
                } else {
                    standings.best_lap(car)
                },
                vehicle: vehicles.get(car).cloned().unwrap_or_default(),
                score: None,
                touge: None,
                class: None,
                points: None,
            }
        })
        .collect()
}

/// A solo timed event: the player alone.
pub fn solo_row(name: &str, vehicle: &str, result: Option<&grid_tools::time_trial::Results>) -> Row {
    Row {
        position: 1,
        car: 0,
        name: name.into(),
        time: result.map_or(Cell::Out(Out::Retired, 0), |r| Cell::Total(r.seconds)),
        estimated: false,
        best: result.and_then(|r| {
            r.laps
                .iter()
                .enumerate()
                .min_by(|a, b| a.1.seconds.total_cmp(&b.1.seconds))
                .map(|(i, l)| (l.seconds, i + 1))
        }),
        vehicle: vehicle.into(),
        score: None,
        touge: None,
        class: None,
        points: None,
    }
}

/// Results pill links, itemflow order [D].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pill {
    Continue,
    Replay,
    Exit,
    Restart,
    /// Wreck screen: retire (free race) or finish the test drive.
    Retire,
    /// Wreck screen: the final crash in slow motion, an extra.
    CrashSlow,
}

const CONTINUE: (Pill, &str) = (Pill::Continue, "post_race_menu_continue_button_header");
const VIEW_REPLAY: (Pill, &str) = (Pill::Replay, "post_race_menu_replay_button_header");
const EXIT: (Pill, &str) = (Pill::Exit, "post_race_menu_quit");
const RESTART: (Pill, &str) = (Pill::Restart, "terminal_damage_restart_button_header");
pub const RESULTS_PILLS: [(Pill, &str); 4] = [CONTINUE, VIEW_REPLAY, EXIT, RESTART];

/// The generic offline Results itemflow (0x54DD70). Other screens keep
/// their own rules, including the separately configured special events.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ResultsMode {
    #[default]
    Other,
    RaceDay,
    /// Shared field controls without treating the result as an ordinary
    /// circuit win (Derby and timed endurance have their own achievements).
    RaceDayField,
    RaceDayDrift,
    /// Race Day's Pro Touge, or one from a settings file.
    RaceDayTouge,
    /// An own event's Pro Touge race: the leg boards of flow.xml `c_post_*`.
    CareerTouge { has_next_race: bool },
    Career { has_next_race: bool, pro_mode: bool },
    /// A career race with a classification of its own (Le Mans, derby,
    /// Midnight Touge, a test offer): `Career`'s buttons, as all six results
    /// classes of the original enter through 0x550E00 [D], without its
    /// circuit achievements and its zero points for a DNF.
    CareerField { has_next_race: bool, pro_mode: bool },
    /// The same for a drift event, whose scoreboard comes first.
    CareerDrift { has_next_race: bool, pro_mode: bool },
    /// Against another player: one side alone cannot restart (AUTHORED).
    Online,
}

impl ResultsMode {
    fn pills(self, replay: bool) -> &'static [(Pill, &'static str)] {
        match (self, replay) {
            (Self::Other, _) => &RESULTS_PILLS,
            (Self::RaceDay | Self::RaceDayField | Self::RaceDayDrift | Self::RaceDayTouge, true) => {
                &[CONTINUE, VIEW_REPLAY, RESTART]
            }
            (Self::RaceDay | Self::RaceDayField | Self::RaceDayDrift | Self::RaceDayTouge, false) => {
                &[CONTINUE, RESTART]
            }
            (
                Self::Career { has_next_race: true, pro_mode: false }
                | Self::CareerField { has_next_race: true, pro_mode: false }
                | Self::CareerDrift { has_next_race: true, pro_mode: false }
                | Self::Online,
                replay,
            ) => if replay { &[CONTINUE, VIEW_REPLAY, EXIT] } else { &[CONTINUE, EXIT] },
            // Round 2 of a Pro Touge links no way out of the event (flow.xml).
            (
                Self::Career { .. } | Self::CareerField { .. } | Self::CareerDrift { .. } | Self::CareerTouge { .. },
                replay,
            ) => if replay { &[CONTINUE, VIEW_REPLAY] } else { &[CONTINUE] },
        }
    }

    /// A race of the career: Exit leaves the event with this race undriven.
    fn career(self) -> bool {
        matches!(
            self,
            Self::Career { .. } | Self::CareerField { .. } | Self::CareerDrift { .. } | Self::CareerTouge { .. }
        )
    }

    fn drift(self) -> bool {
        matches!(self, Self::RaceDayDrift | Self::CareerDrift { .. })
    }

    fn records_circuit_results(self) -> bool {
        matches!(self, Self::RaceDay | Self::Career { .. })
    }
}
/// The original has the slow final crash as a state (`terminal_damage_slowmo_replay`)
/// that nothing leads to, so it has no text for it either.
const CRASH_SLOW: (Pill, &str) = (Pill::CrashSlow, "Slow Motion");
pub const WRECK_PILLS: [(Pill, &str); 4] = [
    (Pill::Restart, "terminal_damage_restart_button_header"),
    (Pill::Retire, "terminal_damage_retire_button_header"),
    (Pill::Replay, "terminal_damage_replay_button_header"),
    CRASH_SLOW,
];
/// `intro_terminal_damage`: the career's first race has no Retire [D].
pub const FIRST_RACE_WRECK_PILLS: [(Pill, &str); 3] = [WRECK_PILLS[0], WRECK_PILLS[2], CRASH_SLOW];
/// Pro Mode hides Restart (0x54F3C0) [D].
pub const PRO_MODE_WRECK_PILLS: [(Pill, &str); 3] = [WRECK_PILLS[1], WRECK_PILLS[2], CRASH_SLOW];
pub const TEST_DRIVE_WRECK_PILLS: [(Pill, &str); 4] = [
    (Pill::Restart, "pause_mainmenu_button_restart_test_drive"),
    (Pill::Retire, "pause_mainmenu_button_finish_test_drive"),
    (Pill::Replay, "terminal_damage_replay_button_header"),
    CRASH_SLOW,
];

/// `terminal_flash` + `terminal_fade` time delays (1.0 s each) [D].
pub const WRECK_TRANSITIONS: f32 = 2.;
/// `terminal_flash` slowMo: the time scale 0.1 (0xCAFCD4) [D].
pub const WRECK_SLOW: f32 = 0.1;

/// The race is over and the player is out without terminal damage (which has
/// its own wreck screen) or a finish: the results follow (AUTHORED: in the
/// original only Retire from Race takes the player out this way; here the
/// autopilot's removal request does too). `player` is the standings'
/// `(over, player status)`, `None` without opponents.
pub(crate) fn ended_with_player_out(finished: bool, wrecked: bool, player: Option<(bool, Status)>) -> bool {
    !finished && !wrecked && matches!(player, Some((true, Status::Out(_))))
}

/// The game-time scale `elapsed` real seconds into the wreck transitions:
/// `terminal_flash` holds [`WRECK_SLOW`] for its 1 s, then `terminal_fade`
/// rampSlowMo (0x57A140) gives min(0.1 + (2 × its elapsed)², 1) [D]. The
/// states' clocks are taken as real time [I].
pub fn wreck_time_scale(elapsed: f32) -> f32 {
    let fade = elapsed - 1.;
    if fade < 0. {
        WRECK_SLOW
    } else {
        (WRECK_SLOW + (2. * fade).powi(2)).min(1.)
    }
}
/// `StateTerminalDamageDelay` then waits for the player's car to come to
/// rest, giving up this long after entering the state (0x57F1A0) [D] ...
pub const WRECK_REST_LIMIT: f32 = 2.;
/// ... and returns "done" this long after the rest (0x58E2E0) [D].
pub const WRECK_AFTER_REST: f32 = 1.;
/// At rest: angular speed at most 0.1 and linear speed at most 0.5
/// (0xCAFCD4, 0xCAF88C) [D values; I: rad/s and m/s, as magnitudes].
pub const REST_ANGULAR: f32 = 0.1;
pub const REST_LINEAR: f32 = 0.5;

/// The car rests by the terminal-damage delay's thresholds.
pub fn at_rest(linear: [f32; 4], angular: [f32; 4]) -> bool {
    let len = |v: [f32; 4]| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    len(angular) <= REST_ANGULAR && len(linear) <= REST_LINEAR
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Hidden,
    Stats,
    /// The finish flow's replay, before the classification is finalised.
    FinishReplay,
    /// The staged results scene between the stats and the replay
    /// (`c_post_drift_gp_results_sequence`, [`drift_scene`]).
    DriftScene,
    Results,
    /// Drift events: the player's drift scoreboard before the results
    /// (`post_race_drift_scoreboard` [D]).
    Scoreboard,
    Wreck,
    /// The tree of a career knockout, on the way out ([`crate::career_tree`]).
    Tree,
    /// A confirmation and the stage it returns to.
    Confirm(Confirm, Return),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Return {
    Results,
    Scoreboard,
    Wreck,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    /// Stats → results: end the race (finalisation from the front end, 0x583B00).
    Finalize,
    /// Accept the classification and advance the race flow.
    Continue,
    Restart,
    /// Leave the event: close the app.
    Exit,
    /// Retire from the wreck screen, then leave the event.
    RetireAndExit,
    /// View Replay (`c_post_replay_interface`, the whole race); back to
    /// this screen on Replay Exit.
    Replay(crate::replay::Kind),
    /// The wreck screen's Replay: the terminal-damage replay
    /// (`crate::replay::Replay::request_terminal`).
    TerminalReplay,
    /// The wreck screen's Slow Motion (`crate::replay::Replay::request_crash_slow`).
    CrashSlowReplay,
}

#[derive(Resource, Clone, Debug, PartialEq)]
pub struct PostRace {
    pub variant: Variant,
    /// A drift event: stats, scoreboard, drift results (`f_post` drift links).
    pub drift: bool,
    /// The regular race's Stats → replay → Results branch.
    pub(crate) finish_replay: bool,
    /// A Drift GP or a career head-to-head with its results scene loaded
    /// ([`drift_scene`]): it follows the stats and leads to the replay.
    pub(crate) drift_scene: bool,
    /// A career head-to-head or Midnight Touge: the replay after its scene ends the race
    /// (flow.xml `c_post_post_replay_current_event_type_decision` [D, V]).
    head_to_head: bool,
    /// A Midnight Touge of Race Day or the career. Every way to its results,
    /// a retirement and a race without a replay too, ends the race
    /// (`post_touge_round_decision_maker`, link `midnight` [D]).
    pub(crate) midnight: bool,
    /// `[game] extra_content` is on.
    pub(crate) extras: bool,
    /// Continue pressed during the results scene, for [`drift_scene`].
    scene_continue: bool,
    /// A Drift GP, on a Race Day or in the career: its scoreboard is the last page
    /// (`to_results` in flow.xml [D], recording of a career event [V]).
    pub(crate) drift_gp: bool,
    scene_replay_pending: bool,
    pub(crate) results_mode: ResultsMode,
    /// The career race is in Pro Mode, or the career's first race.
    pub(crate) wreck_rules: (bool, bool),
    /// `[game] player_name`.
    pub(crate) player_name: Option<String>,
    results_replay: bool,
    touge_round: usize,
    pub(crate) touge_continue: bool,
    /// Camera and both loaded car poses are available for the combined scene.
    touge_scene: bool,
    /// Adjusted leg durations, by car then leg, held through the board's fade.
    touge_combined: Option<[[f64; 2]; 2]>,
    retired_from_race: bool,
    pub stage: Stage,
    cursor: usize,
    answer: usize,
    wreck_timer: f32,
    /// The simulation tick of the terminal damage (the original stores the
    /// crash time in P+0xA18 from 0x59D870), the terminal replay's anchor.
    pub wreck_tick: Option<u64>,
    /// The tick at which the wreck screen opened; a race of one car goes on under it.
    pub wreck_shown: Option<u64>,
    crash: Crash,
    /// Seconds since the wrecked car came to rest (or the rest wait gave up).
    wreck_rest: Option<f32>,
    /// The wreck screen just opened: [`update`] plays the crash replay first.
    crash_replay: bool,
    /// Wreck screens a scripted run has left through Restart Race
    /// (diagnostics `wreck_restart`); kept across the restarts.
    wreck_restarts: u32,
    segment: u64,
    repeat: Repeat,
    /// The stats screen's page ([`PostRace::stat_kinds`]) and the seconds
    /// it has shown ([`STAT_PAUSE`]).
    stat_page: usize,
    stat_time: f32,
    /// Keep the last Stats page up until the quick no-replay fade is black.
    stats_to_results: bool,
    /// Replay or Restart, chosen on a board: it waits until the screen is black
    /// (flow.bin `c_post_generic_replay_darken`, `c_post_generic_restart_darken`) [D].
    darkened: Option<Command>,
    new_achievements: Vec<crate::achievements::Achievement>,
    /// Menu widget and popup sounds of the last steps (drained to the
    /// race's HUD sink by `update`).
    pub(crate) sounds: Vec<grid_tools::hud_audio::Cue>,
}

impl PostRace {
    pub fn new(variant: Variant) -> Self {
        Self {
            variant,
            drift: false,
            finish_replay: false,
            drift_scene: false,
            head_to_head: false,
            midnight: false,
            extras: grid_tools::extra_content::cut_content(),
            scene_continue: false,
            drift_gp: false,
            scene_replay_pending: false,
            results_mode: ResultsMode::Other,
            wreck_rules: (false, false),
            player_name: None,
            results_replay: false,
            touge_round: 0,
            touge_continue: false,
            touge_scene: false,
            touge_combined: None,
            retired_from_race: false,
            stage: Stage::Hidden,
            cursor: 0,
            answer: 1,
            wreck_timer: 0.,
            wreck_tick: None,
            wreck_shown: None,
            crash: Crash::default(),
            wreck_rest: None,
            crash_replay: false,
            wreck_restarts: 0,
            segment: 0,
            repeat: Repeat::default(),
            stat_page: 0,
            stat_time: 0.,
            stats_to_results: false,
            darkened: None,
            new_achievements: Vec::new(),
            sounds: Vec::new(),
        }
    }

    /// The post-race screens own the input (no pause menu).
    pub fn active(&self) -> bool {
        self.stage != Stage::Hidden
    }

    /// A board or its question stands over the race: the statistics and the
    /// results set the pause effect at once (flow.bin
    /// `c_post_stats_increase_blur` and `c_post_results_increase_blur`, state
    /// `post_race_blur_instant`) [D], and nothing between them takes it back.
    pub(crate) fn board_effect(&self) -> bool {
        matches!(
            self.stage,
            Stage::Stats | Stage::Scoreboard | Stage::Results | Stage::Confirm(_, Return::Results | Return::Scoreboard)
        )
    }

    /// The wreck page or its question: the pause effect comes in over its
    /// 0.3 s (flow.bin `c_ingame_game_terminal_damage_copy_pps` →
    /// `pause_increase_blur`) [D].
    pub(crate) fn wreck_effect(&self) -> bool {
        matches!(self.stage, Stage::Wreck | Stage::Confirm(_, Return::Wreck))
    }

    /// The mode in which the original leaves the boards: their darkening stands inside
    /// `*_replay_audio` (Transition), Continue after a touge's first run inside
    /// `c_post_set_audio_paused` [D flow.bin].
    pub(crate) fn darken_mode(&self) -> Option<usize> {
        use grid_tools::audio_mix::{PAUSED, TRANSITION};
        self.board().map(|_| if self.touge_continue { PAUSED } else { TRANSITION })
    }

    #[cfg(test)]
    pub(crate) fn choose(&mut self, pill: Pill) {
        self.cursor = self.pills().iter().position(|(p, _)| *p == pill).expect("the board has this button");
    }

    /// The board on show, also behind its question.
    fn board(&self) -> Option<Stage> {
        match self.stage {
            Stage::Results | Stage::Confirm(_, Return::Results) => Some(Stage::Results),
            Stage::Scoreboard | Stage::Confirm(_, Return::Scoreboard) => Some(Stage::Scoreboard),
            _ => None,
        }
    }

    pub(crate) fn shows_results(&self) -> bool {
        matches!(self.stage, Stage::Results | Stage::Confirm(_, Return::Results))
    }

    pub(crate) fn uses_generic_offline_results(&self) -> bool {
        self.results_mode.records_circuit_results()
            || matches!(
                self.results_mode,
                ResultsMode::RaceDayField
                    | ResultsMode::RaceDayTouge
                    | ResultsMode::CareerTouge { .. }
                    | ResultsMode::CareerField { .. }
            )
    }

    pub(crate) fn has_next_career_race(&self) -> bool {
        matches!(
            self.results_mode,
            ResultsMode::Career { has_next_race: true, .. }
                | ResultsMode::CareerField { has_next_race: true, .. }
                | ResultsMode::CareerDrift { has_next_race: true, .. }
                | ResultsMode::CareerTouge { has_next_race: true }
        )
    }

    pub(crate) fn shows_touge_legs(&self) -> bool {
        matches!(self.results_mode, ResultsMode::RaceDayTouge | ResultsMode::CareerTouge { .. })
    }

    pub(crate) fn on_race_retirement(
        &mut self,
        driving: &mut crate::Driving,
        touge: Option<&mut crate::touge_event::TougeEvent>,
        drift: Option<&mut crate::drift_event::DriftEvent>,
    ) {
        self.retired_from_race = true;
        if driving.opponents.is_none() && let Some(drift) = drift {
            drift.finish_solo(driving, "Retired");
            driving.paused = true;
        }
        if self.shows_touge_legs() && let Some(touge) = touge {
            touge.record_leg(driving);
            self.touge_round = touge.run;
        }
        if self.drift_gp {
            self.cursor = 0;
            if self.drift_scene {
                self.stage = Stage::DriftScene;
            } else {
                self.queue_scene_replay();
            }
        } else {
            self.on_retire();
        }
    }

    fn queue_scene_replay(&mut self) {
        self.stage = Stage::FinishReplay;
        self.scene_replay_pending = true;
    }

    pub fn wreck_pills(&self) -> &'static [(Pill, &'static str)] {
        let pills: &[_] = match self.variant {
            Variant::FreeRace if self.wreck_rules.1 => &FIRST_RACE_WRECK_PILLS,
            Variant::FreeRace if self.wreck_rules.0 || self.results_mode == ResultsMode::Online => &PRO_MODE_WRECK_PILLS,
            Variant::FreeRace => &WRECK_PILLS,
            Variant::TestDrive => &TEST_DRIVE_WRECK_PILLS,
        };
        // Slow Motion, the last one, belongs to the extra content.
        if self.extras { pills } else { &pills[..pills.len() - 1] }
    }

    fn pills(&self) -> &'static [(Pill, &'static str)] {
        match self.stage {
            Stage::Wreck | Stage::Confirm(_, Return::Wreck) => self.wreck_pills(),
            Stage::Results | Stage::Confirm(_, Return::Results)
                if self.shows_touge_legs() && self.touge_round == 0 =>
            {
                // An own event can be left between the legs, as between two
                // races (flow.xml `c_post_post_race_results_touge_round_1`
                // links `save_and_exit` to the generic screen's exit [D]).
                match (matches!(self.results_mode, ResultsMode::CareerTouge { .. }), self.results_replay) {
                    (true, true) => &[CONTINUE, VIEW_REPLAY, EXIT],
                    (true, false) => &[CONTINUE, EXIT],
                    (false, true) => &[CONTINUE, VIEW_REPLAY],
                    (false, false) => &[CONTINUE],
                }
            }
            Stage::Results | Stage::Confirm(_, Return::Results) => {
                self.results_mode.pills(self.results_replay)
            }
            Stage::Scoreboard | Stage::Confirm(_, Return::Scoreboard)
                if self.results_mode.drift() =>
            {
                if self.drift_gp {
                    self.results_mode.pills(self.results_replay)
                } else if self.results_replay {
                    &[CONTINUE, VIEW_REPLAY]
                } else {
                    &[CONTINUE]
                }
            }
            _ => &RESULTS_PILLS,
        }
    }

    fn set_results_replay(&mut self, available: bool) {
        if self.results_replay == available {
            return;
        }
        let scoreboard = matches!(self.stage, Stage::Scoreboard | Stage::Confirm(_, Return::Scoreboard));
        if !self.shows_results() && !scoreboard {
            self.results_replay = available;
            return;
        }
        let selected = self.pills()[self.cursor].0;
        self.results_replay = available;
        self.cursor = self.pills().iter().position(|(pill, _)| *pill == selected).unwrap_or(0);
    }

    /// The player crossed the line for the last time.
    pub fn on_finish(&mut self) {
        if self.stage == Stage::Hidden {
            self.stage = Stage::Stats;
            self.stat_page = 0;
            self.stat_time = 0.;
        }
    }

    /// The paired scene leads to the replay.
    pub(crate) fn end_drift_scene(&mut self) {
        if self.stage == Stage::DriftScene {
            self.queue_scene_replay();
        }
    }

    /// The stats screen's pages: the stat types of `post_race_stats_free_race`
    /// and `post_race_stats_drift_scores` [D].
    pub fn stat_kinds(&self) -> &'static [StatKind] {
        if self.drift {
            &[StatKind::DriftTotal]
        } else if self.shows_touge_legs() || self.midnight {
            // `post_race_stats_touge` [D].
            &[StatKind::Position, StatKind::TougeDifference]
        } else {
            &[StatKind::Position, StatKind::FastestLap]
        }
    }

    /// The ScreenPostRaceStats id of the stats screen (`f_post` links [D]).
    pub(crate) fn stats_screen(&self) -> &'static str {
        if self.drift { "post_race_stats_drift_scores" } else { "post_race_stats_free_race" }
    }

    /// The stats screen shows each page for [`STAT_PAUSE`] seconds, then
    /// the next one; after the last page `navigate` moves on to the
    /// results (ScreenPostRaceStats 0x5426F0 sends `per_set_pause` after
    /// each page and acts on its `pausecomplete` trigger [D]).
    pub fn on_stats_time(&mut self, dt: f32) {
        if self.stage != Stage::Stats {
            return;
        }
        self.stat_time += dt;
        while self.stat_time >= STAT_PAUSE && self.stat_page < self.stat_kinds().len() {
            self.stat_time -= STAT_PAUSE;
            self.stat_page += 1;
        }
    }

    /// Retire from Race (pause menu): straight to the results (a drift
    /// event's scoreboard first, `f_post_retire_discipline_decision` [D]).
    pub fn on_retire(&mut self) {
        self.stage = self.first_results();
        self.cursor = 0;
    }

    fn first_results(&self) -> Stage {
        if self.midnight {
            // No board: the end of the replay, which leaves the event.
            Stage::FinishReplay
        } else if self.drift {
            Stage::Scoreboard
        } else {
            Stage::Results
        }
    }

    /// A wreck now leads to the wreck screen ([`Self::on_wreck`]); the field
    /// drives on until it opens.
    pub(crate) fn awaits_wreck(&self) -> bool {
        self.stage == Stage::Hidden
    }

    /// Terminal damage this frame (`dt` real seconds, `rest` the car's
    /// [`at_rest`]): the two transitions, the rest wait (at most
    /// [`WRECK_REST_LIMIT`]), then [`WRECK_AFTER_REST`] and the wreck screen.
    /// [`update`] then plays the crash replay; the menu shows on its exit.
    pub fn on_wreck(&mut self, wrecked: bool, rest: bool, dt: f32) {
        if !wrecked || self.stage != Stage::Hidden {
            self.wreck_timer = 0.;
            self.wreck_rest = None;
            return;
        }
        self.wreck_timer += dt;
        let in_state = self.wreck_timer - WRECK_TRANSITIONS;
        if in_state < 0. {
            return;
        }
        match &mut self.wreck_rest {
            Some(t) => *t += dt,
            None if rest || in_state > WRECK_REST_LIMIT => self.wreck_rest = Some(0.),
            None => {}
        }
        if self.wreck_rest.is_some_and(|t| t >= WRECK_AFTER_REST) {
            self.stage = Stage::Wreck;
            self.cursor = 0;
            self.crash_replay = true;
        }
    }

    /// The wreck screen's pill an unattended scripted run takes: Restart Race
    /// while fewer than `allowed` restarts were taken (diagnostics
    /// `wreck_restart`, row 414), else Retire.
    pub(crate) fn scripted_wreck_pill(&self, allowed: u32) -> Pill {
        if self.wreck_restarts < allowed { Pill::Restart } else { Pill::Retire }
    }

    /// Real seconds into the wreck's `terminal_flash` and `terminal_fade`
    /// (the first [`WRECK_TRANSITIONS`] seconds of the terminal damage).
    pub fn wreck_transition(&self) -> Option<f32> {
        (self.stage == Stage::Hidden
            && self.wreck_timer > 0.
            && self.wreck_timer < WRECK_TRANSITIONS)
            .then_some(self.wreck_timer)
    }

    /// A Flashback from the wreck screen's replay: the race goes on.
    pub fn resume_race(&mut self) {
        if matches!(self.stage, Stage::Wreck | Stage::Confirm(_, Return::Wreck)) {
            self.stage = Stage::Hidden;
        }
        self.wreck_timer = 0.;
        self.wreck_rest = None;
    }

    /// Achievements to show on the stats and results screens, once each.
    fn add_achievements(&mut self, earned: Vec<crate::achievements::Achievement>) {
        for a in earned {
            if !self.new_achievements.contains(&a) {
                self.new_achievements.push(a);
            }
        }
    }

    /// The next match of a career knockout begins in the same app.
    #[cfg(not(target_os = "android"))]
    pub(crate) fn next_match(&mut self, segment: u64, more: bool) {
        if let ResultsMode::CareerDrift { has_next_race, .. } = &mut self.results_mode {
            *has_next_race = more;
        }
        self.wreck_restarts = 0;
        self.reset(segment);
    }

    pub fn reset(&mut self, segment: u64) {
        let (drift_gp, wreck_rules) = (self.drift_gp, self.wreck_rules);
        let (touge_scene, head_to_head, midnight) = (self.touge_scene, self.head_to_head, self.midnight);
        let player_name = self.player_name.take();
        let (repeat, drift, finish_replay, drift_scene, results_mode, wreck_restarts) = (
            self.repeat,
            self.drift,
            self.finish_replay,
            self.drift_scene,
            self.results_mode,
            self.wreck_restarts,
        );
        *self = Self::new(self.variant);
        (self.drift_gp, self.wreck_rules) = (drift_gp, wreck_rules);
        self.touge_scene = touge_scene;
        self.head_to_head = head_to_head;
        self.midnight = midnight;
        self.player_name = player_name;
        self.segment = segment;
        self.wreck_restarts = wreck_restarts;
        self.repeat = repeat;
        self.drift = drift;
        self.finish_replay = finish_replay;
        self.drift_scene = drift_scene;
        self.results_mode = results_mode;
    }

    /// One input frame, queueing its sounds: a pill move or a Yes/No
    /// change, activate or back (hud_sound::menu_cue), and the popup sound
    /// when a confirmation (a `ScreenYesNo` such as `exit_race_confirm`)
    /// opens or closes.
    pub fn step(&mut self, nav: Nav) -> Option<Command> {
        let (stage, place) = (self.stage, (self.cursor, self.answer));
        let command = self.navigate(nav);
        if stage == Stage::Hidden {
            return command;
        }
        let left = stage != self.stage || command.is_some();
        let cursor = place != (self.cursor, self.answer);
        self.sounds.extend(crate::hud_sound::menu_cue(&nav, left, cursor, false, false));
        let popup = |s: Stage| matches!(s, Stage::Confirm(..));
        self.sounds.extend(crate::hud_sound::overlay_cue(popup(stage), popup(self.stage) && command.is_none()));
        command
    }

    fn navigate(&mut self, nav: Nav) -> Option<Command> {
        let n = self.pills().len();
        match self.stage {
            Stage::Hidden | Stage::FinishReplay | Stage::Tree => None,
            Stage::DriftScene => {
                self.scene_continue |= nav.select;
                None
            }
            Stage::Stats => {
                if nav.select || self.stat_page >= self.stat_kinds().len() {
                    self.stage = self.first_results();
                    self.cursor = 0;
                    return Some(Command::Finalize);
                }
                None
            }
            Stage::Results | Stage::Scoreboard | Stage::Wreck => {
                if nav.left || nav.up {
                    self.cursor = (self.cursor + n - 1) % n;
                }
                if nav.right || nav.down {
                    self.cursor = (self.cursor + 1) % n;
                }
                if !nav.select {
                    return None;
                }
                let back = match self.stage {
                    Stage::Wreck => Return::Wreck,
                    Stage::Scoreboard => Return::Scoreboard,
                    _ => Return::Results,
                };
                let (pill, _) = self.pills()[self.cursor];
                let confirm = |c| Stage::Confirm(c, back);
                match pill {
                    // The scoreboard's Continue opens the drift results.
                    Pill::Continue if self.stage == Stage::Scoreboard && !self.drift_gp => {
                        self.stage = Stage::Results;
                        self.cursor = 0;
                        return None;
                    }
                    Pill::Continue => return Some(Command::Continue),
                    Pill::CrashSlow => return Some(Command::CrashSlowReplay),
                    Pill::Replay => {
                        return Some(if self.stage == Stage::Wreck {
                            Command::TerminalReplay
                        } else {
                            Command::Replay(crate::replay::Kind::Full)
                        });
                    }
                    Pill::Exit => self.stage = confirm(Confirm::Exit),
                    Pill::Restart => self.stage = confirm(Confirm::Restart),
                    Pill::Retire => {
                        self.stage = confirm(match self.variant {
                            Variant::FreeRace => Confirm::RetireRace,
                            Variant::TestDrive => Confirm::FinishTestDrive,
                        })
                    }
                }
                self.answer = 1;
                None
            }
            Stage::Confirm(confirm, back) => {
                if nav.left || nav.right || nav.up || nav.down {
                    self.answer = 1 - self.answer;
                }
                let previous = match back {
                    Return::Results => Stage::Results,
                    Return::Scoreboard => Stage::Scoreboard,
                    Return::Wreck => Stage::Wreck,
                };
                if nav.back || (nav.select && self.answer == 0) {
                    self.stage = previous;
                    return None;
                }
                if !nav.select {
                    return None;
                }
                Some(match confirm {
                    Confirm::Restart => {
                        self.stage = Stage::Hidden;
                        Command::Restart
                    }
                    Confirm::RetireRace => Command::RetireAndExit,
                    _ => Command::Exit,
                })
            }
        }
    }
}

/// A scripted run leaves the wreck screen through Restart Race (diagnostics
/// `wreck_restart`, row 414): a pinned or overridden AI base would replay the
/// same race into the same wreck, so the restart takes the next base of a
/// fixed sequence ([`crate::ai_seed::RaceSeed::after_wreck`]); the run stays
/// reproducible. AUTHORED bench mechanism: the original has no scripted runs.
fn scripted_wreck_restart(post: &mut PostRace, driving: &mut crate::Driving) {
    post.wreck_restarts += 1;
    let restart = post.wreck_restarts;
    let base = driving.opponents.as_mut().map(|opponents| {
        opponents.ai_seed = opponents.ai_seed.after_wreck(restart);
        opponents.ai_seed.base
    });
    log_line!(
        "drive_wreck_restart version=1 segment={} tick={} restart={restart} ai_base={}",
        driving.segment,
        driving.runtime.ticks,
        base.map_or_else(|| "none".to_owned(), |b| format!("{b:#x}"))
    );
}

pub(crate) fn install(app: &mut App, variant: Variant, finish_replay: bool, results_mode: ResultsMode) {
    crate::text_layers::install(app);
    crate::menu_panel::install(app, Owner::Page);
    let mut post = PostRace::new(variant);
    post.finish_replay = finish_replay;
    post.results_mode = results_mode;
    // The race-side achievements (achievements/race.rs): the classified
    // circuit races decide wins.
    crate::achievements::race::install(app, results_mode.records_circuit_results());
    app.insert_resource(post)
        .add_systems(
            Update,
            update
                .before(crate::pause_menu::update)
                .before(crate::drive_actions),
        )
        .add_systems(
            Update,
            (record_history.before(crate::drive_actions), spawn, present, present_page, show_unlocks)
                .chain()
                .after(crate::pause_menu::update),
        )
        .add_systems(Update, (wreck_slow_motion, results_sound).after(update));
}

/// The results screens' enter sound (0x507B70), once when the table opens.
/// The original plays it with the full `enter` animation and not when the
/// table returns at once (`enterinstant`): the port keeps the stage through
/// a confirmation or a replay, so those returns are silent [I]. Leaving the
/// results is silent there too (0x507BA0).
fn results_sound(post: Res<PostRace>, sink: Option<Res<crate::hud_sound::HudSink>>, mut open: Local<bool>) {
    if results_open(&mut open, post.stage) && let Some(sink) = sink {
        sink.play(grid_tools::hud_audio::Cue::ResultsEnter);
    }
}

/// Whether the results table opened: `open` keeps it through a confirmation.
fn results_open(open: &mut bool, stage: Stage) -> bool {
    let before = *open;
    *open = matches!(stage, Stage::Results | Stage::Confirm(_, Return::Results));
    *open && !before
}

/// Record the outgoing attempt before presenting its first post-race frame.
/// A Pause retirement enters this sequence after the post-race input system.
fn record_history(
    post: Res<PostRace>,
    driving: Res<crate::Driving>,
    trial: Option<Res<crate::time_trial::Trial>>,
    mut race: ResMut<crate::achievements::race::RaceAchievements>,
) {
    if post.variant == Variant::FreeRace
        && post.segment == driving.segment
        && matches!(
            post.stage,
            Stage::Stats | Stage::FinishReplay | Stage::DriftScene | Stage::Scoreboard | Stage::Results
        )
        && let Some(trial) = trial.as_deref()
    {
        race.record_history(&driving, trial);
    }
}

/// The wreck transitions' slow motion on the game clock; back to 1 after.
fn wreck_slow_motion(
    post: Res<PostRace>,
    time: Option<ResMut<Time<Virtual>>>,
    mut scaled: Local<bool>,
) {
    let Some(mut time) = time else {
        return;
    };
    match post.wreck_transition().map(wreck_time_scale) {
        Some(scale) => {
            time.set_relative_speed(scale);
            *scaled = true;
        }
        None if *scaled => {
            time.set_relative_speed(1.);
            *scaled = false;
        }
        None => {}
    }
}

#[allow(clippy::too_many_arguments)]
pub fn update(
    mut post: ResMut<PostRace>,
    mut driving: ResMut<crate::Driving>,
    (mut actions, mut pointer, pointed_pill): (ResMut<Actions>, Pointer, Option<Res<crate::results_art::PointedPill>>),
    mut shifts: ResMut<ShiftQueue>,
    mut trial: Option<ResMut<crate::time_trial::Trial>>,
    (time, mut leave): (Option<Res<Time<Real>>>, crate::transition::Leave),
    sink: Option<Res<crate::hud_sound::HudSink>>,
    mut replay: Option<ResMut<crate::replay::Replay>>,
    flashback: Option<Res<crate::flashback::Flashback>>,
    mut touge: Option<ResMut<crate::touge_event::TougeEvent>>,
    result_path: Option<Res<crate::career_screen::ResultPath>>,
    mut race: Option<ResMut<crate::achievements::race::RaceAchievements>>,
    mut waited: Local<f32>,
    cine: Option<Res<crate::cine::Cine>>,
    mut saver: Option<ResMut<crate::replay::save::Saver>>,
) {
    let mut pointed = pointer.read(Owner::Page);
    if let Some(pill) = pointed_pill.filter(|pill| pill.0.line.is_some() && !matches!(post.stage, Stage::Confirm(..))) {
        pointed = pill.0;
    }
    // A staged crash must run to the end of its shot. The terminal-damage
    // fade, automatic replay and wreck menu would obscure or pause it.
    if cine.as_ref().is_some_and(|c| c.staged()) {
        return;
    }
    // A replay owns the input; its exit returns here. Nothing more after
    // leaving (the fade to black runs).
    if replay.as_ref().is_some_and(|r| r.owns_input()) || leave.leaving() {
        return;
    }
    let dt = time.map_or(0., |t| t.delta_secs());
    if post.stage == Stage::Results && post.touge_combined.is_some() {
        if leave.overlay().is_none_or(|fade| fade.is_black()) {
            post.stage = Stage::DriftScene;
        }
        return;
    }
    if post.touge_continue {
        if leave.overlay().is_none_or(|fade| fade.is_black()) {
            if let (Some(touge), Some(trial)) = (touge.as_deref_mut(), trial.as_deref_mut()) {
                touge.begin_reverse(&mut driving, trial);
                post.reset(driving.segment);
            }
            post.touge_continue = false;
            if let Some(fade) = leave.overlay() {
                fade.fade_to_clear(crate::transition::Speed::Normal, "touge_reverse_leg");
            }
        }
        return;
    }
    if post.segment != driving.segment {
        let segment = driving.segment;
        if post.stats_to_results && let Some(fade) = leave.overlay() {
            fade.fade_to_clear(crate::transition::Speed::Quick, "post_race_restart");
        } else if post.darkened.is_some() && let Some(fade) = leave.overlay() {
            fade.fade_to_clear(crate::transition::Speed::Normal, "post_race_restart");
        }
        post.reset(segment);
    }
    if let Some(command) = post.darkened {
        if leave.overlay().is_some_and(|fade| !fade.is_black()) {
            return;
        }
        if let (Command::Replay(kind), Some(replay)) = (command, replay.as_mut()) {
            post.darkened = None;
            replay.request(kind, crate::replay::Origin::Results);
        } else {
            // The new segment clears the picture and `darkened` on the next frame.
            post.stage = Stage::Hidden;
            crate::touge_event::restart_event(&mut driving, trial.as_deref_mut(), Some(&post), touge.as_deref_mut());
        }
        return;
    }
    if let Some(touge) = touge.as_ref() {
        post.touge_round = touge.run;
    }
    if post.results_mode != ResultsMode::Other {
        post.set_results_replay(
            replay.as_ref().is_some_and(|r| r.window(crate::replay::Kind::Full).is_some()),
        );
    }
    let finished = trial.as_ref().is_some_and(|t| t.finished())
        && (post.shows_touge_legs() || touge.as_ref().is_none_or(|t| t.run == 1));
    if finished && post.stage == Stage::Hidden {
        post.on_finish();
        log_line!(
            "drive_post_race version=1 segment={} tick={} stage={}",
            driving.segment,
            driving.runtime.ticks,
            if post.stage == Stage::DriftScene { "drift_scene" } else { "stats" }
        );
        if post.results_mode.records_circuit_results()
            && let Some(opponents) = &driving.opponents
            // Scripted and autopilot races unlock nothing, except in the
            // diagnostics achievements_check validation run.
            && (crate::settings::diagnostics().achievements_check
                || (driving.scripted_ticks.is_none() && opponents.autopilot.is_none()))
            && !opponents.drivers.is_empty()
            && opponents.standings.status(0) == Status::Finished
        {
            let earned = crate::achievements::record_circuit_finish(
                crate::settings::data_dir(),
                opponents.standings.position(0),
                flashback.as_ref().is_some_and(|flashback| flashback.manager.used > 0),
                // The autoplay validation switch only grants local unlocks.
                (!crate::settings::diagnostics().achievements_check).then_some(driving.runtime.ticks),
            );
            post.add_achievements(earned);
        }
    }
    // Unlocked by the race itself (achievements/race.rs).
    if let Some(race) = race.as_deref_mut() {
        let earned = race.take_new(driving.segment);
        post.add_achievements(earned);
    }
    // A disqualified player (Demolition Derby) goes to the results.
    if driving.runtime.disqualified() && post.stage == Stage::Hidden {
        log_line!(
            "drive_post_race version=1 segment={} tick={} stage=results reason=disqualified",
            driving.segment,
            driving.runtime.ticks
        );
        post.on_retire();
    }
    let wrecked = driving.runtime.wrecked() && !finished;
    // The race ended with the player out by some other path than terminal
    // damage (the autopilot's removal request, drive_tick): the results, as
    // after Retire from Race. Without it the frozen race never leaves.
    let player = driving.opponents.as_ref().map(|o| (o.standings.over(), o.standings.status(0)));
    if post.stage == Stage::Hidden && ended_with_player_out(finished, wrecked, player) {
        log_line!(
            "drive_post_race version=1 segment={} tick={} stage=results reason=out",
            driving.segment,
            driving.runtime.ticks
        );
        post.on_retire();
    }
    if !wrecked {
        (post.wreck_tick, post.wreck_shown) = (None, None);
    } else if post.wreck_tick.is_none() {
        post.wreck_tick = Some(driving.runtime.ticks);
        post.crash = Crash::read(&driving.runtime.state.car.owner.vehicle);
    }
    let before = post.stage;
    let rest = at_rest(driving.runtime.velocity(), driving.runtime.angular_velocity());
    post.on_wreck(wrecked, rest, if driving.paused { 0. } else { dt });
    if before != post.stage {
        post.wreck_shown = Some(driving.runtime.ticks);
        log_line!(
            "drive_post_race version=1 segment={} tick={} stage=wreck",
            driving.segment,
            driving.runtime.ticks
        );
    }
    // The field drove on until here (`drive_tick`); a page that opened some
    // other way ends the race too.
    if post.stage != Stage::Hidden && driving.opponents.as_ref().is_some_and(|o| o.standings.end_held()) {
        finalize_standings(&mut driving, trial.as_deref(), None);
    }
    // The shipped flow plays the crash replay by itself after
    // `terminal_damage_delay` (`instant_race_replay_silent`, terminal) and
    // shows the wreck menu on its exit [O: flow.bin]; the menu's Instant
    // Replay plays the same window again. An unattended scripted run
    // (diagnostics results_continue) goes straight to the menu.
    if std::mem::take(&mut post.crash_replay) {
        let unattended =
            crate::settings::diagnostics().results_continue.is_some() && driving.scripted_ticks.is_some();
        if !unattended && let Some(replay) = replay.as_mut() {
            replay.request_terminal(post.wreck_tick.map(crate::replay::seconds));
        }
    }
    if !post.stats_to_results {
        post.on_stats_time(dt);
    }
    let mut repeat = post.repeat;
    let mut nav = crate::pause_menu::nav(&actions, &mut repeat, dt);
    post.repeat = repeat;
    if !post.active() {
        return;
    }
    nav = pointed.merge(nav, &mut actions);
    if let Some(line) = pointed.line {
        post.point(line);
    }
    if nav.button3 && post.shows_results() && let Some(saver) = saver.as_mut() {
        saver.ask();
    }
    // Diagnostics results_continue: a scripted run selects Continue on the
    // stats, drift scoreboard and results screens by itself (unattended checks); on the wreck
    // screen it retires and confirms, so an unattended career race still
    // reports a result. With diagnostics wreck_restart = N it takes Restart
    // Race instead, up to N times, so a bench drive whose car is wrecked
    // still reaches its tick count (row 414).
    let scripted_continue = crate::settings::diagnostics().results_continue
        .filter(|_| driving.scripted_ticks.is_some());
    let wreck_restart = crate::settings::diagnostics().wreck_restart.unwrap_or(0);
    if let Some(after) = scripted_continue
        && matches!(
            post.stage,
            Stage::Stats
                | Stage::Results
                | Stage::Scoreboard
                | Stage::Wreck
                | Stage::Confirm(Confirm::RetireRace | Confirm::Restart, Return::Wreck)
        )
    {
        *waited += dt;
        if f64::from(*waited) >= after {
            *waited = 0.;
            post.cursor = match post.stage {
                Stage::Wreck => {
                    let pill = post.scripted_wreck_pill(wreck_restart);
                    post.wreck_pills().iter().position(|(p, _)| *p == pill).unwrap_or(0)
                }
                _ => 0,
            };
            nav.select = true;
        }
    } else {
        *waited = 0.;
    }
    // The car is held while the screens are up (no gear edges leak).
    *shifts = ShiftQueue::default();
    let leaving_stats = post.stage == Stage::Stats && !post.stats_to_results;
    let wreck_confirm = post.stage == Stage::Confirm(Confirm::Restart, Return::Wreck);
    let board = post.board();
    let command = if post.stats_to_results {
        if leave.overlay().is_some_and(|fade| !fade.is_black()) {
            return;
        }
        post.stats_to_results = false;
        if let Some(fade) = leave.overlay().filter(|_| !post.midnight) {
            fade.fade_to_clear(crate::transition::Speed::Quick, "post_race_no_replay");
        }
        post.stage = post.first_results();
        Some(Command::Finalize)
    } else if post.stage == Stage::FinishReplay {
        if leave.leaving() {
            return;
        }
        if std::mem::take(&mut post.scene_replay_pending) && scripted_continue.is_none()
            && let Some(replay) = replay.as_mut()
            && replay.window(crate::replay::Kind::Full).is_some_and(|(start, end)| start < end)
        {
            replay.request(crate::replay::Kind::Full, crate::replay::Origin::Results);
            log_line!(
                "drive_post_race version=1 segment={} tick={} stage=finish_replay reason=scene",
                driving.segment, driving.runtime.ticks,
            );
            return;
        }
        // The replay owns even its exit frame. Advance here on the next
        // frame, also covering a request that could not start.
        if post.head_to_head || post.midnight {
            leave.event();
            return;
        }
        if let Some(fade) = leave.overlay() {
            fade.fade_to_clear(crate::transition::Speed::Normal, "post_race_results");
        }
        post.stage = post.first_results();
        Some(Command::Finalize)
    } else {
        post.step(nav)
    };
    crate::hud_sound::drain(&mut post.sounds, sink.as_deref());
    let Some(command) = command else {
        return;
    };
    // Without a replay the stats lead to the results (`no_replay` [D]).
    if command == Command::Finalize && leaving_stats && post.drift_scene
        && replay.as_ref().is_some_and(|replay| {
            replay.window(crate::replay::Kind::Full).is_some_and(|(start, end)| start < end)
        })
    {
        post.stage = Stage::DriftScene;
        if post.head_to_head {
            finalize_standings(&mut driving, trial.as_deref(), None);
        }
        if let Some(fade) = leave.overlay() {
            fade.fade_to_black(crate::transition::Speed::Normal, "paired_results");
        }
        return;
    }
    if command == Command::Finalize && leaving_stats && post.finish_replay && scripted_continue.is_none() {
        if let Some(replay) = replay.as_mut()
            && replay.window(crate::replay::Kind::Full).is_some_and(|(start, end)| start < end)
        {
            post.stage = Stage::FinishReplay;
            // The race ends here, not after the replay: the replay pauses the
            // cars, so the classification is the same, and the cars still
            // racing cannot tick (and sound) on the frame the replay exits
            // before `Finalize` (row 276).
            finalize_standings(&mut driving, trial.as_deref(), None);
            replay.request(crate::replay::Kind::Full, crate::replay::Origin::Results);
            log_line!(
                "drive_post_race version=1 segment={} tick={} stage=finish_replay",
                driving.segment,
                driving.runtime.ticks
            );
            return;
        }
        if let Some(fade) = leave.overlay() {
            post.stage = Stage::Stats;
            post.stat_page = post.stat_page.min(post.stat_kinds().len() - 1);
            post.stats_to_results = true;
            fade.fade_to_black(crate::transition::Speed::Quick, "post_race_no_replay");
            return;
        }
    }
    log_line!(
        "drive_post_race version=1 segment={} tick={} command={command:?} stage={:?}",
        driving.segment,
        driving.runtime.ticks,
        post.stage
    );
    let darkens = match command {
        Command::Restart => Some("post_race_restart"),
        Command::Replay(kind) if replay.as_ref().is_some_and(|r| r.window(kind).is_some_and(|(start, end)| start < end)) => {
            Some("post_race_replay")
        }
        _ => None,
    };
    if let (Some(reason), Some(board), Some(fade)) = (darkens, board, leave.overlay()) {
        fade.fade_to_black(crate::transition::Speed::Normal, reason);
        // The question goes; the board stays under the darkening.
        post.stage = board;
        post.darkened = Some(command);
        return;
    }
    match command {
        Command::Finalize => {
            finalize_standings(&mut driving, trial.as_deref(), None);
            if post.shows_touge_legs() && let Some(touge) = touge.as_deref_mut() {
                touge.record_leg(&driving);
            }
        }
        Command::Restart => {
            if wreck_confirm && scripted_continue.is_some() && wreck_restart > 0 {
                scripted_wreck_restart(&mut post, &mut driving);
            }
            crate::touge_event::restart_event(&mut driving, trial.as_deref_mut(), Some(&post), touge.as_deref_mut());
        }
        Command::Exit
            if post.shows_results()
                && post.results_mode.career() =>
        {
            leave.career_save_exit();
        }
        Command::Continue
            if post.shows_touge_legs()
                && !post.retired_from_race
                && touge.as_ref().is_some_and(|event| event.run == 0 && event.player_completed_leg()) =>
        {
            post.touge_continue = true;
            if let Some(fade) = leave.overlay() {
                fade.fade_to_black(crate::transition::Speed::Normal, "touge_continue");
            }
        }
        Command::Continue if post.touge_scene && !post.retired_from_race && finished
            && let Some(times) = touge.as_ref().and_then(|event| event.combined_leg_times()) =>
        {
            post.touge_combined = Some(times);
            if let Some(fade) = leave.overlay() {
                fade.fade_to_black(crate::transition::Speed::Normal, "touge_combined_intro");
            }
        }
        Command::Continue
            if (finished || post.retired_from_race)
                && matches!(post.stage, Stage::Results)
                && post.has_next_career_race()
                && result_path.as_ref().is_some_and(|path| path.leads_on()) =>
        {
            leave.career_next_round();
        }
        // Back to the event menu when the race came from it (the original's
        // `end_race_finish_race` returns to its front end).
        Command::Continue | Command::Exit => leave.event(),
        Command::RetireAndExit => {
            crate::pause_menu::retire_player(&mut driving, trial.as_deref_mut());
            if post.variant == Variant::FreeRace
                && let (Some(race), Some(trial)) = (race, trial.as_deref())
            {
                race.into_inner().record_history(&driving, trial);
            }
            leave.event();
        }
        Command::Replay(kind) => {
            if let Some(replay) = replay.as_mut() {
                replay.request(kind, crate::replay::Origin::Results);
            }
        }
        Command::CrashSlowReplay => {
            if let Some(replay) = replay.as_mut() {
                let [wreck, shown] = [post.wreck_tick, post.wreck_shown].map(|t| t.map(crate::replay::seconds));
                replay.request_crash_slow(wreck, shown);
            }
        }
        Command::TerminalReplay => {
            if let Some(replay) = replay.as_mut() {
                replay.request_terminal(post.wreck_tick.map(crate::replay::seconds));
            }
        }

    }
}

/// Classify the cars still racing (`Standings::finalize`) once; the race is
/// over from then on (`race_frozen`).
pub(crate) fn finalize_standings(
    driving: &mut crate::Driving,
    trial: Option<&crate::time_trial::Trial>,
    player_out: Option<Out>,
) {
    if let Some(opponents) = &mut driving.opponents
        && (opponents.standings.release_end() || !opponents.standings.over())
    {
        // Mark the player before timed classification can award a finish,
        // but after the guard: this may be the last car still racing.
        if let Some(reason) = player_out {
            opponents.standings.retire(0, reason);
        }
        // The other player's result comes from its owner, never as an estimate.
        if opponents.online.is_some() {
            return;
        }
        let speeds = opponents.speeds(&driving.runtime);
        let time = trial.and_then(|t| t.race_time(driving.runtime.ticks)).unwrap_or(0.);
        opponents.standings.finalize(&speeds, time, &[0]);
        for line in opponents.standings.classification(&opponents.names) {
            log_line!("drive_race_result {line}");
        }
    }
}

/// The results table of the event (empty in free practice).
pub(crate) fn table(driving: &crate::Driving, trial: Option<&crate::time_trial::Trial>) -> Vec<Row> {
    let vehicle = driving.runtime.car().label().to_string();
    let player_best = driving
        .runtime
        .lap
        .as_ref()
        .and_then(|l| l.best_lap)
        .map(|t| (t, 0));
    match (&driving.opponents, trial) {
        (Some(o), _) => {
            let vehicles: Vec<String> = std::iter::once(vehicle)
                .chain(o.multi.cars.iter().skip(1).map(|c| c.car().label().to_string()))
                .collect();
            // The gate-timed best lap of the player, numbered from the event's laps.
            let best = trial.and_then(|t| t.state.best_completed_lap_with_number()).or(player_best);
            rows(&o.standings, &o.names, &vehicles, best)
        }
        (None, Some(t)) => {
            let result = match t.state.phase() {
                grid_tools::time_trial::Phase::Finished(r) => Some(r),
                _ => None,
            };
            let mut row = solo_row("You", &vehicle, result);
            if t.solo_retired {
                row.time = Cell::Out(Out::Retired, t.state.completed_laps() as u32);
                row.best = t.state.best_completed_lap_with_number();
            }
            vec![row]
        }
        (None, None) => Vec::new(),
    }
}

/// The results list's difference text (0x4C8280, written into
/// `list.%d.anim.content.difference`): `+%02u.%02u` under a minute, else
/// `+%02u:%02u.%02u` with whole minutes, truncated hundredths; a zero
/// difference is a blank [D]. The `*` for an estimated finish is AUTHORED.
fn results_gap(seconds: f64) -> String {
    results_gap_hundredths((seconds.max(0.) * 1000.).round() as u64 / 10)
}

fn results_gap_hundredths(hundredths: u64) -> String {
    let (minutes, seconds, hundredths) = (hundredths / 6000, hundredths / 100 % 60, hundredths % 100);
    match (minutes, seconds, hundredths) {
        (0, 0, 0) => " ".into(),
        (0, _, _) => format!("+{seconds:02}.{hundredths:02}"),
        _ => format!("+{minutes:02}:{seconds:02}.{hundredths:02}"),
    }
}

/// The penalty text of a leg without one.
const NO_PENALTY: &str = "--:--:--";

/// 0x541990 truncates from the recorded microseconds before subtracting.
fn touge_hundredths(seconds: f64) -> u64 {
    (seconds * 1_000_000.).round() as u64 / 10_000
}

fn time_text(row: &Row, l: &dyn Fn(&'static str) -> String) -> String {
    let est = if row.estimated { " *" } else { "" };
    match row.time {
        // The results list's time text, `list.%d.anim.content.time`
        // (0x4C8200 -> 0x908860 [D], the Le Mans results' format).
        Cell::Total(t) => format!("{}{est}", grid_tools::race::format_lemans_time(t)),
        Cell::Gap(g) => format!("{}{est}", results_gap(g)),
        // [M] The original's results have DNF for a driver who retired [I: and
        // for every other way to stop].
        Cell::Out(Out::Disqualified, _) => l("net_race_results_disqualified"),
        Cell::Out(..) => l("net_lobby_status_dnf"),
        Cell::Running => "--".into(),
    }
}

/// Ordinal for the stats screen: 1st, 2nd, 3rd, 4th… (`ordinalsuffix_*l`).
pub(crate) fn ordinal(n: usize, l: &dyn Fn(&'static str) -> String) -> String {
    let suffix = match (n % 10, n % 100) {
        (1, x) if x != 11 => "ordinalsuffix_1l",
        (2, x) if x != 12 => "ordinalsuffix_2l",
        (3, x) if x != 13 => "ordinalsuffix_3l",
        _ => "ordinalsuffix_4l",
    };
    format!("{n}{}", l(suffix))
}

#[derive(Component)]
struct Panel;
/// The panel's own box (transparent while the results art draws the table).
#[derive(Component)]
struct Inner;
#[derive(Component)]
enum Part {
    Title,
    Body,
    Table(usize),
    Pills,
}

/// Keep unlocks inside the space above the board title. A long list rotates
/// independently of the cached table, so it never forces a standings redraw.
#[derive(Component, Default)]
struct UnlockNotice {
    count: usize,
    elapsed: f32,
}

fn show_unlocks(
    post: Res<PostRace>,
    time: Res<Time<Real>>,
    replay: Option<Res<crate::replay::Replay>>,
    mut notices: Query<(&mut UnlockNotice, &mut Text, &mut Node)>,
) {
    const PER_PAGE: usize = 3;
    const SECONDS: f32 = 3.;
    let earned = &post.new_achievements;
    for (mut notice, mut text, mut node) in &mut notices {
        if earned.is_empty() || !(post.stage == Stage::Stats || post.shows_results()) {
            if notice.count != 0 {
                *notice = UnlockNotice::default();
                node.display = Display::None;
            }
            continue;
        }
        // Replay hides the parent panel. Resume on the same names.
        if replay.as_ref().is_some_and(|r| r.owns_input()) {
            continue;
        }
        let pages = earned.len().div_ceil(PER_PAGE);
        let old_page = (notice.elapsed / SECONDS) as usize;
        if notice.count != earned.len() {
            notice.count = earned.len();
            notice.elapsed = 0.;
            node.display = Display::Flex;
        } else {
            if pages == 1 {
                continue;
            }
            notice.elapsed = (notice.elapsed + time.delta_secs()) % (pages as f32 * SECONDS);
            if old_page == (notice.elapsed / SECONDS) as usize {
                continue;
            }
        }
        let page = (notice.elapsed / SECONDS) as usize;
        let names = earned[page * PER_PAGE..].iter().take(PER_PAGE)
            .map(|a| a.title()).collect::<Vec<_>>().join(" / ");
        text.0 = if pages > 1 {
            format!("Unlocked ({}/{pages}): {names}", page + 1)
        } else if earned.len() == 1 {
            format!("Achievement unlocked: {names}")
        } else {
            format!("Unlocked: {names}")
        };
    }
}

const COLUMNS: [(&str, f32); 5] = [
    ("post_race_positions_table_positions_column", 50.),
    ("post_race_positions_table_name_column", 170.),
    ("post_race_positions_table_time_header", 170.),
    ("post_race_positions_table_vehicle_column", 230.),
    ("post_race_positions_table_team_column", 90.),
];
const BEST_COLUMN: f32 = 130.;
const DIM: Color = Color::srgba(0., 0., 0., 0.5);
const PANEL: Color = Color::srgba(0.025, 0.04, 0.065, 0.94);
/// The header and up to 20 cars (the routes' grid slots; Le Mans Series
/// fields have 15-17, F409).
const TABLE_ROWS: usize = 21;

fn spawn(
    mut commands: Commands,
    camera: Query<Entity, With<crate::ViewerCamera>>,
    mut done: Local<bool>,
) {
    let Some(camera) = camera.iter().next().filter(|_| !*done) else {
        return;
    };
    *done = true;
    let font = |size: f32| TextFont {
        font_size: FontSize::Px(size),
        ..default()
    };
    commands
        .spawn((
            Panel,
            crate::text_layers::TextLayer::Results,
            Node {
                position_type: PositionType::Absolute,
                width: percent(100.),
                height: percent(100.),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(DIM),
            Visibility::Hidden,
            GlobalZIndex(9),
            UiTargetCamera(camera),
        ))
        .with_children(|screen| {
            screen.spawn((
                UnlockNotice::default(),
                Node {
                    display: Display::None,
                    position_type: PositionType::Absolute,
                    right: percent(2.),
                    max_width: percent(96.),
                    top: vmin(0.7),
                    padding: UiRect::axes(vmin(1.5), vmin(0.55)),
                    ..default()
                },
                Text::new(""),
                TextFont { font_size: FontSize::VMin(2.4), ..default() },
                TextColor(Color::srgb(1., 0.83, 0.36)),
                BackgroundColor(PANEL),
                GlobalZIndex(10),
            ));
            screen
                .spawn((
                    Inner,
                    Node {
                        flex_direction: FlexDirection::Column,
                        padding: UiRect::all(px(24.)),
                        row_gap: px(6.),
                        ..default()
                    },
                    BackgroundColor(PANEL),
                ))
                .with_children(|panel| {
                    panel.spawn((Part::Title, Text::new(""), font(30.), TextColor(Color::WHITE)));
                    panel.spawn((
                        Part::Body,
                        Text::new(""),
                        font(20.),
                        TextColor(Color::srgb(0.85, 0.9, 0.95)),
                    ));
                    for row in 0..TABLE_ROWS {
                        panel
                            .spawn(Node {
                                flex_direction: FlexDirection::Row,
                                ..default()
                            })
                            .with_children(|r| {
                                for (column, (_, width)) in COLUMNS
                                    .iter()
                                    .chain(std::iter::once(&("", BEST_COLUMN)))
                                    .enumerate()
                                {
                                    r.spawn((
                                        Part::Table(row * 8 + column),
                                        Node {
                                            width: px(*width),
                                            ..default()
                                        },
                                        Text::new(""),
                                        font(if row == 0 { 15. } else { 18. }),
                                        TextColor(Color::WHITE),
                                    ));
                                }
                            });
                    }
                    panel.spawn((
                        Part::Pills,
                        Text::new(""),
                        font(20.),
                        TextColor(Color::srgb(1., 0.78, 0.2)),
                    ));
                });
        });
}

/// What the panel shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct View {
    pub title: String,
    pub body: String,
    /// Header row then one row per car: six cells.
    pub table: Vec<[String; 6]>,
    /// The separate `difference` glyph of each Touge leg row.
    pub(crate) touge_gaps: Vec<String>,
    /// Team text and flag texture for each displayed data row, without the header.
    pub(crate) identities: Vec<ResultIdentity>,
    pub(crate) team_header: String,
    pub player_row: Option<usize>,
    pub pills: String,
    /// The pill labels in itemflow order and the lit one, which the
    /// front-end art draws (results_art.rs); empty without pills.
    pub buttons: Vec<String>,
    pub button: usize,
    /// The drift scoreboard's statistics, label and value, in the order of
    /// [`DRIFT_STATS`].
    pub stats: Vec<[String; 2]>,
    /// Driver and event names drawn on the personal drift scoreboard.
    pub(crate) scoreboard_headings: Option<[String; 2]>,
    /// The stats screen's page, drawn by the front-end art.
    pub stat: Option<StatPage>,
    /// The wreck page: header, subheader, then label and value of the three
    /// rows.
    pub(crate) wreck: Option<[String; 8]>,
}

/// What the wreck page tells of the crash, stored when the car is wrecked
/// (0x5A0000) [D].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Crash {
    /// `terminal_damage_speed` in m/s: 0.95 of the greatest of the car's last
    /// ten speeds (0x9B8680).
    speed: f32,
    /// `terminal_damage_force` in g.
    force: f32,
}

impl Crash {
    fn read(vehicle: &[u32]) -> Self {
        let f = |o: usize| f32::from_bits(vehicle[o / 4]);
        let speed = (0..10).map(|i| f(0x2b8 + 4 * i)).fold(f32::MIN, f32::max);
        // The speed the impact took: its strength in the body's units, at
        // least 0.77 of the speed and at most all of it; then v² / 2g over
        // one metre (0.050968397).
        let lost = (f(0xd16c) * 0.44803 * f(0xd22c) * f(0xc754)).max(speed * 0.77).min(speed);
        Self { speed: speed * 0.95, force: lost * lost * 0.050_968_397 }
    }
}

/// The share of `Total Damage` (0x9C5AA0): the greatest of the six component
/// levels; a wrecked car's is raised to 0.8 or more [D].
fn wreck_damage(vehicle: &[u32]) -> f32 {
    let mut level = (0..6).map(|i| f32::from_bits(vehicle[(0xcdf0 + 4 * i) / 4])).fold(f32::MIN, f32::max);
    if vehicle[0xd234 / 4] != 7 {
        while level < 0.8 {
            level = (level + 0.01) * 1.1;
        }
    }
    level
}

/// The seconds each stats page shows: the nested event of `per_set_pause`
/// in `post_race_stats`'s FEANIMDATA has durationOverride 2 [D].
pub const STAT_PAUSE: f32 = 2.;

/// A statistic the stats screen pages through (the presenter 0x53D460
/// dispatches on the stat id: 1 position 0x537270, 6 fastest lap 0x51E0D0,
/// 9 drift total 0x51E4A0 [D]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatKind {
    Position,
    FastestLap,
    DriftTotal,
    /// `post_race_stats_touge_time_difference_title` (filler 0x51E7E0 [D]).
    TougeDifference,
}

/// One page of the stats screen.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StatPage {
    /// The big first page (`post_race_stats_chunky`), shown when there are
    /// two stats or more (ScreenPostRaceStats +0x1CA, 0x542560 [D]); the
    /// others use `post_race_stats_normal`.
    pub big: bool,
    /// Title, value and detail.
    pub lines: [String; 3],
}

/// The drift scoreboard's statistic glyphs (`component/drift_cursor_half`
/// and `drift_cursor_total` of `drift_scoreboard`), in the order
/// `View::stats` holds them; states.xml `post_race_drift_scoreboard` binds
/// each one's `drift_type` (`total` for the total) to the label [D].
pub const DRIFT_STATS: [&str; 7] = ["drift_speed", "drift_time", "drift_score", "avg_speed", "avg_dist", "avg_angle", "total"];

impl PostRace {
    /// The stats page on show, filled as the original fillers do: the
    /// title in the first line, the value (0x4707C0, a number as text) in
    /// the second, the detail in the third [D].
    fn stat_page(&self, rows: &[Row], labels: &Labels, board: Option<&crate::drift_event::Board>) -> Option<StatPage> {
        let kinds = self.stat_kinds();
        let kind = *kinds.get(self.stat_page)?;
        let l = |id: &'static str| labels.get(id).to_owned();
        let player = rows.iter().find(|r| r.car == 0);
        let lines = match kind {
            StatKind::Position => [
                l("post_race_stats_position_title"),
                player.map_or(0, |r| r.position).max(1).to_string(),
                String::new(),
            ],
            StatKind::FastestLap => {
                let best = player.and_then(|r| r.best);
                [
                    l("post_race_stats_fastest_lap_title"),
                    // [M] The clock of the race display: 01:27.86.
                    best.map_or_else(String::new, |(t, _)| crate::race_hud::split_clock(t)),
                    best.map_or_else(String::new, |(_, lap)| {
                        l("post_race_stats_fastest_lap_details").replace("[LAPNO]", &lap.to_string())
                    }),
                ]
            }
            // The leg's difference to the other car, whoever was faster, in
            // the results list's form, and the player's penalty time [O, D
            // 0x51E7E0]. Blank unless both finished.
            StatKind::TougeDifference => {
                let winner = rows.iter().find_map(|r| match r.time {
                    Cell::Total(t) => Some(t),
                    _ => None,
                });
                let total = |row: &Row| match row.time {
                    Cell::Total(t) => Some(touge_hundredths(t)),
                    // A Midnight's rows hold the second car's gap.
                    Cell::Gap(gap) => winner.map(|t| touge_hundredths(t + gap)),
                    _ => None,
                };
                let rival = rows.iter().find(|r| r.car != 0);
                let gap = player.and_then(total).zip(rival.and_then(total)).map_or(0, |(a, b)| a.abs_diff(b));
                let penalty = match player.and_then(|r| r.touge) {
                    Some(TougeTimes::Leg { penalty }) => grid_tools::race::format_lemans_time(penalty),
                    _ => NO_PENALTY.into(),
                };
                [
                    l("post_race_stats_touge_time_difference_title"),
                    results_gap_hundredths(gap),
                    l("post_race_stats_touge_penalty_time").replace("[AMOUNT]", &penalty),
                ]
            }
            // The detail is the best combo's score: the language texts read
            // "Best Combo: [AMOUNT] Points", the single form "1 Point" [D].
            // The filler 0x51E4A0 formats the total (0x4D1720) and [AMOUNT]
            // (0x4D17D0) through the same number formatter 0x4E3660, which
            // groups thousands with the currency's separator (0x4DF2F0; comma
            // for the default dollars) [D].
            StatKind::DriftTotal => [
                l("post_race_stats_drift_total_title"),
                crate::drift_event::grouped(board.map_or(0, |b| b.total)),
                board.map_or_else(String::new, |b| {
                    let amount = b.best_combo.round() as i64;
                    if amount == 1 {
                        l("post_race_stats_best_combo_single")
                    } else {
                        l("post_race_stats_best_combo_multiple").replace("[AMOUNT]", &crate::drift_event::grouped(amount))
                    }
                }),
            ],
        };
        Some(StatPage { big: kinds.len() >= 2 && self.stat_page == 0, lines })
    }

    #[cfg(test)]
    pub fn view(&self, rows: &[Row], labels: &Labels) -> View {
        self.view_with(rows, labels, None)
    }

    /// `board`: the player's drift scoreboard in a drift event.
    /// The wreck page and the questions, in the menus' shared panel. A
    /// question stands alone: the screen it came from is not drawn under it
    /// and returns with No (text_layers.rs).
    pub(crate) fn page(&self, labels: &Labels) -> Option<Page> {
        let l = |id: &'static str| labels.get(id).to_owned();
        match self.stage {
            Stage::Confirm(confirm, _) => {
                let (title, question) = confirm.strings(self.variant);
                // The board stays under its question, as in the original.
                let over = matches!(self.stage, Stage::Confirm(..));
                let page = Page::yes_no(l(title), l(question), self.answer, labels);
                Some(Page { over: over.then_some(crate::text_layers::TextLayer::Results), ..page })
            }
            Stage::Wreck => {
                let (title, text) = self.wreck_strings();
                let question = format!("{}\n{}", l("terminal_damage_screen_info_box_header"), l(text));
                let pills = self.wreck_pills().iter().map(|(_, id)| l(id));
                let mut page = Page::question(l(title), question, pills, self.cursor, labels);
                // The original has plates here, not metal entries.
                page.popup = false;
                // The wreck cannot be left without a choice.
                page.prompts.truncate(1);
                Some(page)
            }
            _ => None,
        }
    }

    /// The wreck page as the front-end art draws it (0x532080): the title,
    /// the two headings of the glyph and the rows "%d %s", "%.2fG" and "%d%%"
    /// [D].
    fn wreck_view(&self, labels: &Labels, damage: f32, imperial: bool) -> View {
        let l = |id: &'static str| labels.get(id).to_owned();
        let (title, text) = self.wreck_strings();
        let (factor, unit) = if imperial { (2.236_936_3, "mph") } else { (3.6, "kph") };
        let Crash { speed, force } = self.crash;
        View {
            title: l(title),
            wreck: Some([
                l("terminal_damage_screen_info_box_header"),
                l(text),
                l("terminal_damage_stats_crash_speed"),
                format!("{} {}", (speed * factor + 0.5) as i32, l(unit)),
                l("terminal_damage_stats_crash_force"),
                format!("{force:.2}G"),
                l("terminal_damage_stats_damage_percentage"),
                format!("{}%", (damage * 100.) as i32),
            ]),
            buttons: self.wreck_pills().iter().map(|(_, id)| l(id)).collect(),
            button: self.cursor,
            ..View::default()
        }
    }

    /// The wreck page's title and text.
    fn wreck_strings(&self) -> (&'static str, &'static str) {
        match self.variant {
            Variant::FreeRace => ("terminal_damage_screen_title", "terminal_damage_screen_info_box_subheader"),
            Variant::TestDrive => ("terminal_damage_test_drive_screen_title", "terminal_damage_screen_subheader_test_drive"),
        }
    }

    /// The pointer stands on line `line` of [`Self::page`], or on that pill.
    fn point(&mut self, line: usize) {
        let place = match self.stage {
            Stage::Confirm(..) => &mut self.answer,
            Stage::Wreck | Stage::Results | Stage::Scoreboard => &mut self.cursor,
            _ => return,
        };
        if *place != line {
            *place = line;
            self.sounds.push(grid_tools::hud_audio::Cue::UdlrMove);
        }
    }

    pub fn view_with(
        &self,
        rows: &[Row],
        labels: &Labels,
        board: Option<&crate::drift_event::Board>,
    ) -> View {
        let l = |id: &'static str| labels.get(id).to_owned();
        let pill_line = |pills: &[(Pill, &'static str)], cursor: usize| {
            pills
                .iter()
                .enumerate()
                .map(|(i, (_, id))| {
                    if i == cursor {
                        format!("[ {} ]", l(id))
                    } else {
                        format!("  {}  ", l(id))
                    }
                })
                .collect::<Vec<_>>()
                .join("   ")
        };
        let mut view = View::default();
        let player = rows.iter().find(|r| r.car == 0);
        let points = |n: i64| {
            if n == 1 {
                l("post_race_stats_drift_score_single")
            } else {
                l("post_race_stats_drift_score_multiple")
                    .replace("[SCORE]", &crate::drift_event::grouped(n))
            }
        };
        match self.stage {
            Stage::Hidden | Stage::FinishReplay | Stage::DriftScene | Stage::Wreck | Stage::Tree | Stage::Confirm(..) => {}
            // `post_race_stats_drift_scores`: `stat type="drift_total"` [D].
            Stage::Stats if self.drift => {
                let board = board.cloned();
                view.title = l("post_race_stats_drift_total_title");
                view.body = board.as_ref().map_or_else(String::new, |b| {
                    let drifts = if b.drifts == 1 {
                        l("post_race_stats_drift_amount_single")
                    } else {
                        l("post_race_stats_drift_amount_multiple")
                            .replace("[AMOUNT]", &b.drifts.to_string())
                    };
                    format!("{}\n{drifts}", points(b.total))
                });
                view.stat = self.stat_page(rows, labels, board.as_ref());
            }
            Stage::Scoreboard => {
                view.title = l("drift_scoreboard_screen_title");
                // 0x52E160 [D]: the driver, and Race Day or the career event.
                // The career hands no event name to this screen yet.
                let event = if self.results_mode.career() { String::new() } else { l("free_race_menu_screen_title") };
                view.scoreboard_headings = Some([self.player_name.clone().unwrap_or_else(|| l("default_player_name")), event]);
                if let Some(b) = board {
                    // [M] "0 mph", "0 ft", "00:00.00" and "0.0" with the degree sign.
                    let speed = |mph: f32| if b.imperial { format!("{mph:.0} {}", l("mph")) } else { format!("{:.0} {}", mph * 1.609_344, l("kph")) };
                    let distance = if b.imperial { format!("{:.0} {}", b.average_distance / 0.3048, l("feet_short")) } else { format!("{:.0} {}", b.average_distance, l("meters_short")) };
                    let time = (b.longest.max(0.) * 100.).round() as u32;
                    view.stats = [
                        (l("drift_scoreboard_fastest_speed"), speed(b.fastest)),
                        (l("drift_scoreboard_longest_drift_time"), format!("{:02}:{:02}.{:02}", time / 6000, time / 100 % 60, time % 100)),
                        (
                            l("drift_scoreboard_largest_combo_score"),
                            crate::drift_event::grouped(b.best_combo as i64),
                        ),
                        (l("drift_scoreboard_average_speed"), speed(b.average_speed)),
                        (l("drift_scoreboard_average_distance"), distance),
                        (l("drift_scoreboard_average_angle"), format!("{:.1}{}", b.average_angle, l("angle_in_degrees_unit"))),
                        (l("drift_scoreboard_total_score"), crate::drift_event::grouped(b.total)),
                    ]
                    .into_iter()
                    .map(|(k, v)| [k, v])
                    .collect();
                    view.body = view.stats.iter().map(|[k, v]| format!("{k}: {v}")).collect::<Vec<_>>().join("\n");
                    view.table.push([
                        l("drift_leaderboard_drift_type_column"),
                        l("drift_leaderboard_drift_count_column"),
                        l("drift_leaderboard_drift_score_column"),
                        String::new(),
                        String::new(),
                        String::new(),
                    ]);
                    for (name, count, score) in &b.ratings {
                        view.table.push([
                            labels.get(name).to_owned(),
                            count.to_string(),
                            crate::drift_event::grouped(*score as i64),
                            String::new(),
                            String::new(),
                            String::new(),
                        ]);
                    }
                }
                view.pills = pill_line(self.pills(), self.cursor);
                view.buttons = self.pills().iter().map(|(_, id)| l(id)).collect();
                view.button = self.cursor;
            }
            Stage::Stats => {
                // `stat type="position"` and `stat type="fastest_lap"` [D].
                let position = player.map_or(0, |r| r.position);
                view.title = l(match position {
                    1 => "post_race_stats_position_winner_title",
                    2 | 3 => "post_race_stats_position_podium_title",
                    _ => "post_race_stats_position_title",
                });
                let mut body = format!("{} / {}", ordinal(position.max(1), &l), rows.len().max(1));
                if let Some((t, lap)) = player.and_then(|r| r.best) {
                    body.push_str(&format!(
                        "\n\n{}  {}\n{}",
                        l("post_race_stats_fastest_lap_title"),
                        crate::race_hud::lap_time(t),
                        l("post_race_stats_fastest_lap_details").replace("[LAPNO]", &lap.to_string())
                    ));
                }
                view.body = body;
                view.stat = self.stat_page(rows, labels, None);
            }
            Stage::Results => {
                view.title = l("post_race_results_screen_title");
                view.body = l(if self.drift {
                    "post_race_drift_results_table_title"
                } else if self.shows_touge_legs() {
                    if self.touge_round == 0 { "touge_round_one_results_table_title" } else { "touge_round_two_results_table_title" }
                } else {
                    "post_race_results_table_title"
                });
                let mut header: [String; 6] = std::array::from_fn(|i| {
                    COLUMNS.get(i).map_or_else(|| l("osd_best"), |(id, _)| l(id))
                });
                header[5] = l("post_race_stats_fastest_lap_title");
                if self.drift {
                    // Score in place of the time [I: the drift results
                    // columns were not traced].
                    header[2] = l("drift_leaderboard_drift_score_column");
                    header[5] = String::new();
                }
                if rows.iter().any(|r| matches!(r.touge, Some(TougeTimes::Total(_)))) {
                    // Total Times, Round 1, Round 2 [D strings; layout I].
                    header[2] = l("touge_race_results_table_title");
                    header[4] = l("touge_round_one_results_table_title");
                    header[5] = l("touge_round_two_results_table_title");
                }
                let touge_leg = self.shows_touge_legs();
                if touge_leg {
                    header[5] = l("post_race_positions_table_penalties_column");
                }
                let classes = rows.iter().any(|r| r.class.is_some());
                if classes {
                    // Plain text uses column 4. The art has a separate team
                    // column and reads the class badge from the same row.
                    header[4] = l("post_race_positions_table_car_class_header");
                } else if !touge_leg && rows.iter().any(|r| r.points.is_some()) {
                    // A career race's Points column [D string
                    // post_race_positions_table_points_column, the first of
                    // its two entries; its place is I: the team column's]. A
                    // Pro Touge leg pays none: its board names the teams.
                    header[4] = l("post_race_positions_table_points_column");
                }
                view.table.push(header);
                let leg_winner = rows.first().and_then(|row| match row.time {
                    Cell::Total(t) if touge_leg => Some(touge_hundredths(t)),
                    _ => None,
                });
                for (i, row) in rows.iter().enumerate() {
                    if row.car == 0 {
                        view.player_row = Some(i + 1);
                    }
                    let leg_time = match row.time {
                        Cell::Total(time) => Some(touge_hundredths(time)),
                        _ => None,
                    };
                    if touge_leg {
                        let gap = leg_time.zip(leg_winner).map_or_else(String::new, |(time, winner)| {
                            results_gap_hundredths(time.saturating_sub(winner))
                        });
                        view.touge_gaps.push(gap);
                    }
                    view.table.push([
                        // Two digits everywhere: 0x541990 writes a leg's place
                        // with `%02d` [D], and so do the original's pictures of
                        // race and drift results [M].
                        format!("{:02}", row.position),
                        row.name.clone(),
                        match row.score {
                            // [M] A retired driver has DNF in the score column.
                            Some(_) if matches!(row.time, Cell::Out(..)) => time_text(row, &l),
                            Some(score) => crate::drift_event::grouped(score),
                            None if touge_leg => leg_time.map_or_else(
                                || l("net_lobby_status_dnf"),
                                |time| grid_tools::race::format_lemans_time(time as f64 / 100.),
                            ),
                            None if classes && matches!(row.time, Cell::Out(..)) => l("net_lobby_status_dnf"),
                            None => time_text(row, &l),
                        },
                        row.vehicle.clone(),
                        match (row.touge, &row.class, row.points) {
                            (Some(TougeTimes::Total([run, _])), _, _) => run.map_or_else(|| "DNF".into(), crate::race_hud::lap_time),
                            (_, Some(class), _) => labels.get(class).to_owned(),
                            // Two digits on the drift board, one on the others [M].
                            (_, None, Some(points)) if row.score.is_some() => format!("{points:02}"),
                            (_, None, Some(points)) if !touge_leg => points.to_string(),
                            (_, None, _) => "--".into(),
                        },
                        match (row.touge, row.score) {
                            (Some(TougeTimes::Total([_, run])), _) => run.map_or_else(|| "DNF".into(), crate::race_hud::lap_time),
                            (Some(TougeTimes::Leg { penalty }), _) => grid_tools::race::format_lemans_time(penalty),
                            (_, _) if touge_leg => NO_PENALTY.into(),
                            (None, Some(_)) => String::new(),
                            (None, None) => row
                                .best
                                .map_or_else(|| "--".into(), |(t, _)| crate::race_hud::lap_time(t)),
                        },
                    ]);
                }
                view.pills = pill_line(self.pills(), self.cursor);
                view.buttons = self.pills().iter().map(|(_, id)| l(id)).collect();
                view.button = self.cursor;
            }
        }
        view
    }
}

/// The event resources the results depend on.
/// The event's classification: the race table, ordered by the drift scores
/// (with a Drift GP's virtual rivals), the touge rules or the Le Mans class
/// results. The results screen shows it and the career writes it back, so
/// both agree on every discipline.
pub(crate) fn classification(
    driving: &crate::Driving,
    trial: Option<&crate::time_trial::Trial>,
    drift: Option<&crate::drift_event::DriftEvent>,
    touge: Option<&crate::touge_event::TougeEvent>,
    le_mans: Option<&crate::le_mans_event::LeMansEvent>,
) -> Vec<Row> {
    let standings = driving.opponents.as_ref().map(|o| &o.standings);
    let mut rows = table(driving, trial);
    if let Some(d) = drift {
        rows = d.results(standings, rows);
    }
    if let Some(t) = touge {
        rows = t.results(rows);
    }
    if let Some(e) = le_mans {
        rows = e.results(standings, rows);
    }
    rows
}

type Events<'w> = (
    Option<Res<'w, crate::time_trial::Trial>>,
    Option<Res<'w, crate::drift_event::DriftEvent>>,
    Option<Res<'w, crate::touge_event::TougeEvent>>,
    Option<Res<'w, CarClasses>>,
    Option<Res<'w, crate::le_mans_event::LeMansEvent>>,
    Option<Res<'w, RacePoints>>,
    Option<Res<'w, DriverRoster>>,
    Option<Res<'w, crate::pause_menu::PauseMenu>>,
    Option<Res<'w, crate::replay::Replay>>,
);

#[allow(clippy::type_complexity)]
fn present_page(
    post: Res<PostRace>,
    replay: Option<Res<crate::replay::Replay>>,
    labels: Res<Labels>,
    actions: Option<Res<Actions>>,
    (ready, pills): (Option<Res<crate::results_art::Ready>>, Option<Res<crate::results_art::PointedPill>>),
    (tree, saver, driving): (
        Option<Res<crate::career_tree::TreePage>>,
        Option<Res<crate::replay::save::Saver>>,
        Res<crate::Driving>,
    ),
    mut painter: Painter,
) {
    // The art draws the wreck page once it is loaded.
    let art = ready.is_some_and(|ready| ready.0);
    // The bars, strips and button hint around the board [M]; the statistics
    // before it have a hint text of their own [D].
    let hint = match post.stage {
        Stage::Results => Some("default_buttontext_continue"),
        Stage::Scoreboard => Some("default_buttontext_select"),
        Stage::Wreck if art => Some("default_buttontext_select"),
        Stage::Stats => Some("post_race_stats_buttontext_continue"),
        _ => None,
    }
    .filter(|_| !replay.is_some_and(|replay| replay.owns_input()));
    // Saving the race's replay, an extra (replay/save.rs).
    let save = saver.filter(|_| post.shows_results()).map(|s| s.state(driving.segment).words(&labels));
    let frame = |hint| Page {
        prompts: std::iter::once(crate::menu_panel::Prompt::new(crate::menu_panel::Key::Select, labels.get(hint)))
            .chain(save.clone().map(|words| crate::menu_panel::Prompt::new(crate::menu_panel::Key::Button3, words)))
            .collect(),
        foot: true,
        under: pills.as_ref().and_then(|pills| pills.1),
        over: Some(crate::text_layers::TextLayer::Results),
        ..Page::default()
    };
    let page = match tree.filter(|_| post.stage == Stage::Tree) {
        Some(tree) => tree.prompts(&labels).map(|prompts| Page { prompts, ..frame("") }),
        None => post.page(&labels),
    };
    let page = page.filter(|_| !(art && post.stage == Stage::Wreck)).or_else(|| hint.map(frame));
    painter.show(Owner::Page, page, actions.map(|a| a.menu_device()).unwrap_or_default());
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn present(
    post: Res<PostRace>,
    labels: Res<Labels>,
    driving: Res<crate::Driving>,
    (trial, drift, touge, classes, le_mans, points, roster, menu, replay): Events,
    mut panel: Query<&mut Visibility, With<Panel>>,
    mut boxes: Query<(&mut BackgroundColor, &mut Node, Has<Panel>), (Or<(With<Panel>, With<Inner>)>, Without<Part>)>,
    mut parts: Query<(&Part, &mut Text, &mut TextColor, &mut Node)>,
    (mut art, ready): (Option<ResMut<crate::results_art::Shown>>, Option<Res<crate::results_art::Ready>>),
    mut shown: Local<Option<(View, bool)>>,
) {
    let visible = matches!(post.stage, Stage::Stats | Stage::Results | Stage::Scoreboard);
    for mut visibility in &mut panel {
        let want = if visible {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *visibility != want {
            *visibility = want;
        }
    }
    let results = post.stage == Stage::Results;
    let scoreboard = post.stage == Stage::Scoreboard;
    let stats = post.stage == Stage::Stats;
    // The wreck page comes in anew after each crash replay.
    let wreck = post.stage == Stage::Wreck && !replay.is_some_and(|replay| replay.owns_input());
    let art_stage = results || scoreboard || stats || wreck;
    // Under its question the board stays: the results without their buttons,
    // the wreck page with all of them dark [M].
    let asked = matches!(post.stage, Stage::Confirm(..));
    if asked
        && let Some(board) = art.as_mut().filter(|a| {
            a.board.as_ref().is_some_and(|b| !b.view.buttons.is_empty() && b.view.button != usize::MAX)
        })
    {
        let view = &mut board.board.as_mut().unwrap().view;
        if view.wreck.is_some() {
            view.button = usize::MAX;
        } else {
            view.buttons.clear();
        }
    }
    if !art_stage && !asked
        && let Some(art) = art.as_mut().filter(|a| a.board.is_some())
    {
        art.board = None;
    }
    let imperial = menu.is_some_and(|menu| menu.values.mph);
    if wreck && let Some(art) = art.as_mut() {
        let view = post.wreck_view(&labels, wreck_damage(&driving.runtime.state.car.owner.vehicle), imperial);
        let board = Some(crate::results_art::Board {
            view,
            drift: false,
            fourth: crate::results_art::Fourth::Team,
            screen: crate::results_art::Screen::Wreck,
        });
        if art.board != board {
            art.board = board;
        }
    }
    if !visible {
        *shown = None;
        return;
    }
    let board = drift.as_ref().and_then(|d| d.board()).map(|board| crate::drift_event::Board { imperial, ..board });
    let mut rows = if results && post.shows_touge_legs() && let Some(touge) = touge.as_deref() {
        touge.leg_results(table(&driving, trial.as_deref()))
    } else if stats && post.shows_touge_legs() && let Some(touge) = touge.as_deref() {
        // The place and the difference are the leg's, as on its board; the
        // event's order adds both runs.
        touge.live_leg_results(&driving, table(&driving, trial.as_deref()))
    } else {
        classification(&driving, trial.as_deref(), drift.as_deref(), touge.as_deref(), le_mans.as_deref())
    };
    if let Some(c) = &classes {
        for row in &mut rows {
            row.class = c.0.get(row.car).cloned();
        }
    }
    if let Some(p) = &points {
        for row in &mut rows {
            // Career Results writes zero for a DNF, regardless of its
            // displayed position (0x540452), in a drift event too [M]. The
            // exception is the derby, one of the `CareerField` races.
            let points = if matches!(post.results_mode, ResultsMode::Career { .. } | ResultsMode::CareerDrift { .. })
                && matches!(row.time, Cell::Out(..))
            {
                0
            } else {
                p.0.get(row.position.saturating_sub(1)).copied().unwrap_or(0)
            };
            row.points = Some(points);
        }
    }
    let identities = if results {
        roster.as_ref().map_or_else(Vec::new, |roster| roster.fill_view(&mut rows))
    } else {
        Vec::new()
    };
    let mut view = post.view_with(&rows, &labels, board.as_ref());
    if !identities.is_empty() {
        view.team_header = labels.get("post_race_positions_table_team_column").to_owned();
    }
    view.identities = identities;
    // The results table in the front-end art once it is loaded
    // (results_art.rs); this panel keeps the other stages and the pills.
    // The drift scoreboard in the art once its statistics are known.
    // The stats screen in the art too (`screen/post_race_stats`).
    let wanted = results || (scoreboard && !view.stats.is_empty()) || (stats && view.stat.is_some());
    let art_on = wanted && ready.is_some_and(|r| r.0);
    if !wanted && let Some(art) = art.as_mut().filter(|a| a.board.is_some()) {
        art.board = None;
    }
    if wanted && let Some(art) = art.as_mut() {
        let fourth = if results && post.shows_touge_legs() {
            crate::results_art::Fourth::TougeLeg
        } else if rows.iter().any(|r| matches!(r.touge, Some(TougeTimes::Total(_)))) {
            crate::results_art::Fourth::Round
        } else if rows.iter().any(|r| r.class.is_some()) {
            crate::results_art::Fourth::Class
        } else if rows.iter().any(|r| r.points.is_some()) {
            crate::results_art::Fourth::Points
        } else {
            crate::results_art::Fourth::Team
        };
        let screen = if scoreboard {
            crate::results_art::Screen::DriftScoreboard
        } else if stats {
            crate::results_art::Screen::Stats
        } else {
            crate::results_art::Screen::Results
        };
        let board = Some(crate::results_art::Board { view: view.clone(), drift: post.drift, fourth, screen });
        if art.board != board {
            art.board = board;
        }
    }
    if shown.as_ref().is_some_and(|(v, a)| *v == view && *a == art_on) {
        return;
    }
    for (mut colour, mut node, outer) in &mut boxes {
        colour.0 = match (art_on, outer) {
            (true, _) => Color::NONE,
            (false, true) => DIM,
            (false, false) => PANEL,
        };
        // Over the art only the button pills remain, at the foot of the screen.
        if outer {
            node.align_items = if art_on { AlignItems::FlexEnd } else { AlignItems::Center };
        }
    }
    let pill_trace = match post.stage {
        Stage::Results if post.results_mode != ResultsMode::Other => Some("drive_post_race_pills"),
        Stage::Scoreboard if post.results_mode.drift() => Some("drive_drift_scoreboard_pills"),
        _ => None,
    };
    if let Some(trace) = pill_trace {
        let pills: Vec<_> = post.pills().iter().map(|(pill, _)| pill).collect();
        log_line!("{trace} version=1 items={pills:?} focus={} art={art_on}", view.button);
    }
    // The shown field table, one line per row (unattended runs check it).
    if matches!(post.stage, Stage::Results) {
        for (i, row) in view.table.iter().enumerate() {
            log_line!("drive_post_race_table version=1 row={i} cells={}", row.join("|"));
        }
    }
    for (part, mut text, mut colour, mut node) in &mut parts {
        let drawn = |on: bool| if on && !art_on { Display::Flex } else { Display::None };
        let value = match part {
            Part::Title => {
                node.display = drawn(true);
                view.title.clone()
            }
            Part::Body => {
                node.display = drawn(true);
                view.body.clone()
            }
            // The art draws the pills; the stats screen, which has none,
            // keeps its Continue hint.
            Part::Pills if art_on && post.stage != Stage::Stats => String::new(),
            Part::Pills => view.pills.clone(),
            Part::Table(cell) => {
                let (row, column) = (cell / 8, cell % 8);
                let value = view.table.get(row).map(|r| r[column].clone());
                node.display = if value.is_some() && !art_on {
                    Display::Flex
                } else {
                    Display::None
                };
                colour.0 = if Some(row) == view.player_row {
                    Color::srgb(1., 0.78, 0.2)
                } else if row == 0 {
                    Color::srgb(0.6, 0.65, 0.7)
                } else {
                    Color::WHITE
                };
                value.unwrap_or_default()
            }
        };
        if text.0 != value {
            text.0 = value;
        }
    }
    *shown = Some((view, art_on));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Row 214: the table's enter sound plays once per opening, not on a
    /// return from its own confirmation.
    #[test]
    fn the_results_enter_sounds_once() {
        let mut open = false;
        assert!(!results_open(&mut open, Stage::Hidden));
        assert!(results_open(&mut open, Stage::Results));
        assert!(!results_open(&mut open, Stage::Results));
        assert!(!results_open(&mut open, Stage::Confirm(Confirm::Restart, Return::Results)));
        assert!(!results_open(&mut open, Stage::Results));
        assert!(!results_open(&mut open, Stage::Hidden));
        assert!(!results_open(&mut open, Stage::Confirm(Confirm::Restart, Return::Wreck)));
        assert!(results_open(&mut open, Stage::Results));
    }

    fn press(f: impl Fn(&mut Nav)) -> Nav {
        let mut nav = Nav::default();
        f(&mut nav);
        nav
    }

    #[test]
    fn unlocks_rotate_without_a_focus_change_and_reset_on_restart() {
        use crate::achievements::Achievement::*;
        let mut app = App::new();
        let id = app.world_mut().spawn((UnlockNotice::default(), Text::new(""), Node::default())).id();
        let mut post = PostRace::new(Variant::FreeRace);
        post.on_finish();
        post.add_achievements(vec![FirstFinish, FirstWin, SpinWin, FirstWin, Airborne]);
        app.insert_resource(post).init_resource::<Time<Real>>().add_systems(Update, show_unlocks);
        app.update();
        let line = |app: &App| app.world().get::<Text>(id).unwrap().0.clone();
        assert_eq!(line(&app), "Unlocked (1/2): New Kid on the Block / First Win! / Spin & Win");
        app.world_mut().resource_mut::<Time<Real>>().advance_by(std::time::Duration::from_secs(3));
        app.update();
        assert_eq!(line(&app), "Unlocked (2/2): Airborne");
        app.world_mut().resource_mut::<PostRace>().reset(1);
        app.update();
        assert_eq!(app.world().get::<Node>(id).unwrap().display, Display::None);
        let mut post = app.world_mut().resource_mut::<PostRace>();
        post.on_retire();
        post.add_achievements(vec![RoadBlock]);
        app.update();
        assert_eq!(line(&app), "Achievement unlocked: Road Block");
        assert_eq!(app.world().get::<Node>(id).unwrap().display, Display::Flex);
    }

    #[test]
    fn finish_shows_stats_then_results_then_leaves() {
        let mut post = PostRace::new(Variant::FreeRace);
        assert_eq!(post.step(press(|n| n.select = true)), None);
        post.on_finish();
        assert_eq!(post.stage, Stage::Stats);
        assert_eq!(post.step(press(|n| n.select = true)), Some(Command::Finalize));
        assert_eq!(post.stage, Stage::Results);
        // Continue leaves the event.
        assert_eq!(post.step(press(|n| n.select = true)), Some(Command::Continue));
    }

    #[test]
    fn generic_results_actions_follow_mode_progress_and_replay_after_finish_or_retire() {
        use Pill::*;

        for (mode, last_pill) in [
            (ResultsMode::RaceDay, Some(Restart)),
            (ResultsMode::RaceDayField, Some(Restart)),
            (ResultsMode::RaceDayDrift, Some(Restart)),
            (ResultsMode::Career { has_next_race: true, pro_mode: false }, Some(Exit)),
            (ResultsMode::Career { has_next_race: false, pro_mode: false }, None),
            (ResultsMode::Online, Some(Exit)),
            (ResultsMode::Career { has_next_race: true, pro_mode: true }, None),
            (ResultsMode::CareerField { has_next_race: true, pro_mode: false }, Some(Exit)),
            (ResultsMode::CareerField { has_next_race: false, pro_mode: false }, None),
            (ResultsMode::CareerField { has_next_race: true, pro_mode: true }, None),
            (ResultsMode::CareerDrift { has_next_race: true, pro_mode: false }, Some(Exit)),
            (ResultsMode::CareerDrift { has_next_race: false, pro_mode: false }, None),
        ] {
            for replay in [false, true] {
                for retired in [false, true] {
                    let mut post = PostRace::new(Variant::FreeRace);
                    post.results_mode = mode;
                    post.reset(1);
                    if mode == ResultsMode::Online {
                        // Retire and the replay; what an extra adds comes after them.
                        assert_eq!(post.wreck_pills()[..2], PRO_MODE_WRECK_PILLS[..2]);
                    }
                    post.set_results_replay(replay);
                    if retired {
                        post.on_retire();
                    } else {
                        post.on_finish();
                        assert_eq!(post.step(press(|n| n.select = true)), Some(Command::Finalize));
                    }
                    assert_eq!(post.stage, Stage::Results);
                    let expected: Vec<_> = [Some(Continue), replay.then_some(Replay), last_pill]
                        .into_iter().flatten().collect();
                    assert_eq!(post.pills().iter().map(|(pill, _)| *pill).collect::<Vec<_>>(), expected);
                    let view = post.view(&[], &Labels::default());
                    let buttons: Vec<_> = expected.iter().map(|pill| {
                        RESULTS_PILLS.iter().find(|(candidate, _)| candidate == pill).unwrap().1
                    }).collect();
                    assert_eq!(view.buttons, buttons);
                    assert_eq!(view.button, 0);
                    post.step(press(|n| n.left = true));
                    assert_eq!(post.view(&[], &Labels::default()).button, expected.len() - 1);
                    let action = post.step(press(|n| n.select = true));
                    match *expected.last().unwrap() {
                        Restart => {
                            assert_eq!(post.stage, Stage::Confirm(Confirm::Restart, Return::Results));
                            assert_eq!(post.step(press(|n| n.select = true)), Some(Command::Restart));
                        }
                        Exit => {
                            assert_eq!(post.stage, Stage::Confirm(Confirm::Exit, Return::Results));
                            assert_eq!(post.step(press(|n| n.select = true)), Some(Command::Exit));
                        }
                        Replay => assert_eq!(action, Some(Command::Replay(crate::replay::Kind::Full))),
                        Continue => assert_eq!(action, Some(Command::Continue)),
                        Retire | CrashSlow => unreachable!(),
                    }
                }
            }
        }
    }

    /// A question over the results shows its own text only.
    #[test]
    fn a_question_does_not_carry_the_screen_under_it() {
        for back in [Return::Results, Return::Scoreboard, Return::Wreck] {
            let mut post = PostRace::new(Variant::FreeRace);
            post.stage = Stage::Confirm(Confirm::Restart, back);
            assert_eq!(post.view(&[], &Labels::default()), View::default());
            let page = post.page(&Labels::default()).unwrap();
            let (title, question) = Confirm::Restart.strings(Variant::FreeRace);
            assert_eq!((page.title.as_str(), page.question.as_str()), (title, question));
            assert_eq!(page.lines.len(), 2);
            // The mouse on the other answer, then a click on it.
            post.answer = 1;
            post.point(0);
            assert!(post.page(&Labels::default()).unwrap().lines[0].selected);
            assert_eq!(post.step(press(|n| n.select = true)), None);
            assert!(!matches!(post.stage, Stage::Confirm(..)));
        }
    }

    #[test]
    fn generic_results_keeps_the_focused_action_when_replay_appears() {
        let mut post = PostRace::new(Variant::FreeRace);
        post.results_mode = ResultsMode::RaceDay;
        post.on_retire();
        post.step(press(|n| n.left = true));
        assert_eq!(post.cursor, 1);
        post.set_results_replay(true);
        assert_eq!(post.cursor, 2);
        post.step(press(|n| n.select = true));
        assert_eq!(post.stage, Stage::Confirm(Confirm::Restart, Return::Results));
        post.step(press(|n| n.back = true));
        post.step(press(|n| n.left = true));
        assert_eq!(post.pills()[post.cursor].0, Pill::Replay);
        post.set_results_replay(false);
        assert_eq!(post.pills()[post.cursor].0, Pill::Continue);
    }

    #[test]
    fn race_day_drift_scoreboard_shares_replay_availability_and_only_gp_can_restart() {
        let mut post = PostRace::new(Variant::FreeRace);
        post.results_mode = ResultsMode::RaceDayDrift;
        post.stage = Stage::Scoreboard;
        assert_eq!(post.pills(), &[CONTINUE]);
        post.set_results_replay(true);
        assert_eq!(post.pills(), &[CONTINUE, VIEW_REPLAY]);
        post.step(press(|nav| nav.right = true));
        assert_eq!(post.cursor, 1);
        post.set_results_replay(false);
        assert_eq!(post.cursor, 0);
        assert_eq!(post.step(press(|nav| nav.select = true)), None);
        assert_eq!(post.stage, Stage::Results);
        assert_eq!(post.pills(), &[CONTINUE, RESTART]);

        post.drift_gp = true;
        post.stage = Stage::Scoreboard;
        assert_eq!(post.pills(), &[CONTINUE, RESTART]);
        post.step(press(|nav| nav.right = true));
        post.set_results_replay(true);
        assert_eq!(post.pills(), &[CONTINUE, VIEW_REPLAY, RESTART]);
        assert_eq!(post.cursor, 2);
        post.set_results_replay(false);
        assert_eq!(post.cursor, 1);
        post.step(press(|nav| nav.left = true));
        assert_eq!(post.step(press(|nav| nav.select = true)), Some(Command::Continue));
    }

    #[test]
    fn a_career_drift_leaves_from_its_results_and_not_from_the_scoreboard() {
        let mut post = PostRace::new(Variant::FreeRace);
        post.results_mode = ResultsMode::CareerDrift { has_next_race: true, pro_mode: false };
        post.set_results_replay(true);
        post.stage = Stage::Scoreboard;
        assert_eq!(post.pills(), &[CONTINUE, VIEW_REPLAY]);
        assert_eq!(post.step(press(|nav| nav.select = true)), None);
        assert_eq!(post.stage, Stage::Results);
        assert_eq!(post.pills(), &[CONTINUE, VIEW_REPLAY, EXIT]);
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT purchased source"]
    fn results_roster_resolves_the_assigned_driver_and_preserves_a_caller_alias() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let mut profile = crate::settings::Settings::new();
        profile.opponent_names = Some(vec![String::new(), "Rival".into()]);
        profile.results_team = Some("My Team".into());
        profile.teammate = Some(2);
        let labels = Labels::load(&root);
        let roster = DriverRoster::load(&root, &profile, &labels, ResultEntrants {
            drivers: &[Some(289), Some(289), None],
            liveries: &["tch_00".into(), "ply_00".into(), "350_00".into(), "missing".into()],
            race_day_player_team: false,
        });
        assert_eq!(roster.drivers[0].team.as_deref(), Some("My Team"));
        assert_eq!(roster.drivers[1].name.as_deref(), Some("Daniel Lee"));
        assert_eq!(roster.drivers[1].team.as_deref(), Some("KenDrift"));
        assert_eq!(roster.drivers[2].name, None);
        assert_eq!(roster.drivers[2].team.as_deref(), Some("My Team"));
        assert_eq!(roster.drivers[3], DriverIdentity::default());
        let row = |car| Row { car, ..solo_row("Rival", "BMW", None) };
        let mut rows = [row(3), row(2), row(0), row(1)];
        let metadata = roster.fill_view(&mut rows);
        assert_eq!(rows.each_ref().map(|row| row.name.as_str()), ["Rival", "Rival", "Rival", "Daniel Lee"]);
        assert_eq!(rows.each_ref().map(|row| row.vehicle.as_str()),
            ["BMW", "NISSAN 350Z", "TVR TUSCAN CHALLENGE", "PLYMOUTH AAR CUDA"]);
        assert_eq!(metadata[1].flag.as_deref(), Some("image_flag_f_usa"));
        assert_eq!(metadata[3].team.as_deref(), Some("KenDrift"));
        assert_eq!(metadata[0].flag, None);
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT purchased source"]
    fn race_day_results_resolve_the_first_team_for_the_selected_livery() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let db = grid_tools::read_database(&root).unwrap();
        for (livery, key) in [
            ("gto_00", Some("RMR_Red_Bull_Rac")),
            ("tch_00", Some("Aarron_Hance_Aut")),
            ("tch_01", Some("Lumenition")),
            ("tch_hero", Some("Ravenwest_Motors")),
            ("gto_user", None),
        ] {
            let row = livery_row(&db, livery).unwrap();
            assert_eq!(race_day_livery_team(&db, &row), key, "{livery}");
        }
    }

    /// The stats screen pages by itself: a big position page, then the
    /// fastest lap, [`STAT_PAUSE`] seconds each, then the results.
    #[test]
    fn stats_pages_time_out_into_the_results() {
        let mut post = PostRace::new(Variant::FreeRace);
        post.on_finish();
        let page = |post: &PostRace| post.view(&[], &Labels::default()).stat;
        let first = page(&post).unwrap();
        assert!(first.big);
        assert_eq!(first.lines, ["post_race_stats_position_title".to_owned(), "1".into(), String::new()]);
        post.on_stats_time(STAT_PAUSE - 0.1);
        assert_eq!(post.step(Nav::default()), None);
        post.on_stats_time(0.2);
        let second = page(&post).unwrap();
        assert!(!second.big);
        assert_eq!(second.lines[0], "post_race_stats_fastest_lap_title");
        let lap = Row { best: Some((87.867, 1)), ..solo_row("You", "BMW", None) };
        assert_eq!(post.view(&[lap], &Labels::default()).stat.unwrap().lines[1], "01:27.86");
        assert_eq!(post.step(Nav::default()), None);
        assert_eq!(post.stage, Stage::Stats);
        post.on_stats_time(STAT_PAUSE);
        assert_eq!(post.step(Nav::default()), Some(Command::Finalize));
        assert_eq!(post.stage, Stage::Results);
        // The timer runs only on the stats screen.
        post.on_stats_time(10.);
        assert_eq!(post.stage, Stage::Results);
        assert_eq!(page(&post), None);
    }

    #[test]
    fn results_pills_confirm_exit_and_restart() {
        let mut post = PostRace::new(Variant::FreeRace);
        post.on_retire();
        assert_eq!(post.stage, Stage::Results);
        // View Replay: the whole race.
        post.step(press(|n| n.right = true));
        assert_eq!(
            post.step(press(|n| n.select = true)),
            Some(Command::Replay(crate::replay::Kind::Full))
        );
        assert_eq!(post.stage, Stage::Results);
        post.step(press(|n| n.right = true));
        post.step(press(|n| n.select = true));
        assert_eq!(post.stage, Stage::Confirm(Confirm::Exit, Return::Results));
        // Back returns to the results.
        post.step(press(|n| n.back = true));
        assert_eq!(post.stage, Stage::Results);
        post.step(press(|n| n.right = true));
        post.step(press(|n| n.select = true));
        assert_eq!(post.stage, Stage::Confirm(Confirm::Restart, Return::Results));
        assert_eq!(post.step(press(|n| n.select = true)), Some(Command::Restart));
        assert!(!post.active());
    }

    /// Pill moves, activates and the confirmation popup's sounds; a hidden
    /// screen stays silent.
    #[test]
    fn steps_queue_the_widget_and_popup_sounds() {
        use grid_tools::hud_audio::Cue;
        let mut post = PostRace::new(Variant::FreeRace);
        post.step(press(|n| n.select = true));
        assert!(post.sounds.is_empty());
        post.on_retire();
        post.step(press(|n| n.right = true));
        post.step(press(|n| n.right = true));
        post.step(press(|n| n.select = true));
        assert_eq!(post.stage, Stage::Confirm(Confirm::Exit, Return::Results));
        post.step(press(|n| n.left = true));
        post.step(press(|n| n.back = true));
        post.step(press(|n| n.right = true));
        post.step(press(|n| n.select = true));
        assert_eq!(post.stage, Stage::Confirm(Confirm::Restart, Return::Results));
        assert_eq!(post.step(press(|n| n.select = true)), Some(Command::Restart));
        assert_eq!(
            post.sounds,
            [
                Cue::UdlrMove,
                Cue::UdlrMove,
                Cue::Select,
                Cue::OverlayOn,
                Cue::UdlrMove,
                Cue::Back,
                Cue::OverlayOff,
                Cue::UdlrMove,
                Cue::Select,
                Cue::OverlayOn,
                Cue::Select,
                Cue::OverlayOff,
            ]
        );
    }

    #[test]
    fn a_staged_scene_follows_the_stats_and_leads_to_the_replay() {
        for (race_day, head_to_head) in [(true, false), (false, false), (false, true)] {
            let mut post = PostRace::new(Variant::FreeRace);
            post.drift_scene = true;
            post.drift_gp = race_day;
            post.head_to_head = head_to_head;
            post.on_finish();
            assert_eq!(post.stage, Stage::Stats);
            post.stage = Stage::DriftScene;
            post.end_drift_scene();
            assert_eq!(post.stage, Stage::FinishReplay);
            assert!(post.scene_replay_pending);
            post.reset(1);
            assert!(post.drift_scene && post.head_to_head == head_to_head && !post.scene_replay_pending);
        }
    }

    /// The next match in the same app keeps the event's rules; the final has
    /// none after it.
    #[test]
    fn the_next_match_starts_from_a_clean_page() {
        let mut post = PostRace::new(Variant::FreeRace);
        (post.drift_gp, post.drift_scene, post.wreck_rules, post.wreck_restarts) = (true, true, (true, false), 1);
        post.results_mode = ResultsMode::CareerDrift { has_next_race: true, pro_mode: true };
        post.stage = Stage::Tree;
        post.next_match(1, false);
        assert_eq!((post.stage, post.segment, post.wreck_restarts), (Stage::Hidden, 1, 0));
        assert_eq!(post.results_mode, ResultsMode::CareerDrift { has_next_race: false, pro_mode: true });
        assert!(post.drift_gp && post.drift_scene && post.wreck_rules == (true, false));
    }

    #[test]
    fn a_drift_gp_uses_stats_then_exits_from_its_scoreboard() {
        let mut post = PostRace::new(Variant::FreeRace);
        post.drift = true;
        post.drift_gp = true;
        post.drift_scene = true;
        post.on_finish();
        assert_eq!(post.stage, Stage::Stats);
        for (segment, retired) in [false, true].into_iter().enumerate() {
            post.retired_from_race = retired;
            post.stage = Stage::DriftScene;
            post.end_drift_scene();
            assert_eq!(post.stage, Stage::FinishReplay);
            assert!(post.scene_replay_pending);
            post.stage = post.first_results();
            assert_eq!(post.stage, Stage::Scoreboard);
            assert_eq!(post.step(press(|n| n.select = true)), Some(Command::Continue));
            assert_eq!(post.stage, Stage::Scoreboard);
            post.reset(segment as u64 + 1);
            assert!(post.drift_gp && !post.retired_from_race);
            assert!(!post.scene_replay_pending);
        }
    }

    #[test]
    fn drift_events_show_the_scoreboard_before_the_results() {
        let mut post = PostRace::new(Variant::FreeRace);
        post.drift = true;
        post.on_finish();
        assert_eq!(post.step(press(|n| n.select = true)), Some(Command::Finalize));
        assert_eq!(post.stage, Stage::Scoreboard);
        // Restart's confirmation returns to the scoreboard.
        for _ in 0..3 {
            post.step(press(|n| n.right = true));
        }
        post.step(press(|n| n.select = true));
        assert_eq!(post.stage, Stage::Confirm(Confirm::Restart, Return::Scoreboard));
        post.step(press(|n| n.back = true));
        assert_eq!(post.stage, Stage::Scoreboard);
        // Continue (first pill): the drift results, then out of the event.
        post.step(press(|n| n.right = true));
        assert_eq!(post.step(press(|n| n.select = true)), None);
        assert_eq!(post.stage, Stage::Results);
        assert_eq!(post.step(press(|n| n.select = true)), Some(Command::Continue));
        // Retire goes to the scoreboard too; a restart keeps the discipline.
        post.reset(1);
        assert!(post.drift && !post.active());
        post.on_retire();
        assert_eq!(post.stage, Stage::Scoreboard);
        let board = crate::drift_event::Board {
            total: 12345,
            drifts: 3,
            fastest: 71.,
            longest: 4.5,
            best_combo: 9000.,
            average_speed: 60.,
            average_distance: 80.,
            average_angle: 33.,
            imperial: true,
            ratings: vec![("osd_drift".into(), 2, 300.), ("osd_great_drift".into(), 1, 2000.)],
        };
        let view = post.view_with(&[], &Labels::default(), Some(&board));
        assert_eq!(view.title, "drift_scoreboard_screen_title");
        assert!(view.body.ends_with("drift_scoreboard_total_score: 12,345"), "{}", view.body);
        assert_eq!(view.table.len(), 3);
        assert_eq!(view.table[2][..3], ["osd_great_drift", "1", "2,000"]);
        let values = |view: &View| view.stats.iter().map(|[_, value]| value.clone()).collect::<Vec<_>>();
        assert_eq!(values(&view)[..6], ["71 mph", "00:04.50", "9,000", "60 mph", "262 feet_short", "33.0angle_in_degrees_unit"]);
        let metric = crate::drift_event::Board { imperial: false, longest: 65.257, ..board.clone() };
        let metric = values(&post.view_with(&[], &Labels::default(), Some(&metric)));
        assert_eq!([&metric[0], &metric[1], &metric[4]], ["114 kph", "01:05.26", "80 meters_short"]);
        post.stage = Stage::Stats;
        let view = post.view_with(&[], &Labels::default(), Some(&board));
        assert_eq!(view.title, "post_race_stats_drift_total_title");
        assert_eq!(
            view.body,
            "post_race_stats_drift_score_multiple\npost_race_stats_drift_amount_multiple"
        );
        // One stat: the normal page only, with the total and the combos.
        let stat = view.stat.unwrap();
        assert!(!stat.big);
        assert_eq!(stat.lines, ["post_race_stats_drift_total_title".to_owned(), "12,345".into(), "post_race_stats_best_combo_multiple".into()]);
    }

    #[test]
    fn a_race_over_with_the_player_out_goes_to_the_results() {
        let out = Some((true, Status::Out(Out::Wrecked)));
        assert!(ended_with_player_out(false, false, out));
        // Terminal damage keeps its wreck screen; a finish its stats.
        assert!(!ended_with_player_out(false, true, out));
        assert!(!ended_with_player_out(true, false, out));
        // The race goes on, or the player is still classified.
        assert!(!ended_with_player_out(false, false, Some((false, Status::Out(Out::Wrecked)))));
        assert!(!ended_with_player_out(false, false, Some((true, Status::Estimated))));
        assert!(!ended_with_player_out(false, false, Some((true, Status::Racing))));
        assert!(!ended_with_player_out(false, false, None));
        let mut post = PostRace::new(Variant::FreeRace);
        post.on_retire();
        assert_eq!(post.stage, Stage::Results);
    }

    #[test]
    fn wreck_transitions_slow_the_game_then_ramp_back() {
        let mut post = PostRace::new(Variant::FreeRace);
        assert_eq!(post.wreck_transition(), None);
        post.on_wreck(true, false, 0.5);
        assert_eq!(post.wreck_transition(), Some(0.5));
        assert_eq!(wreck_time_scale(0.5), WRECK_SLOW);
        assert!((wreck_time_scale(1.25) - 0.35).abs() < 1e-6);
        assert_eq!(wreck_time_scale(1.5), 1.);
        post.on_wreck(true, false, 1.5);
        assert_eq!(post.wreck_transition(), None);
    }

    #[test]
    fn wreck_screen_replay_is_the_terminal_damage_replay() {
        let mut post = PostRace::new(Variant::FreeRace);
        post.on_wreck(true, true, 2.0);
        post.on_wreck(true, true, 1.0);
        assert_eq!(post.stage, Stage::Wreck);
        let page = post.page(&Labels::default()).unwrap();
        assert_eq!((page.lines.len(), page.prompts.len()), (post.wreck_pills().len(), 1));
        // The crash replay plays first, once [O: flow.bin
        // `terminal_damage_delay` -> `instant_race_replay_silent`].
        assert!(std::mem::take(&mut post.crash_replay));
        post.on_wreck(true, true, 1.0);
        assert!(!post.crash_replay);
        post.step(press(|n| n.down = true));
        post.step(press(|n| n.down = true));
        assert_eq!(post.step(press(|n| n.select = true)), Some(Command::TerminalReplay));
        assert_eq!(post.stage, Stage::Wreck);
        // The menu is the original's without the extra content.
        post.extras = false;
        assert!(post.wreck_pills().iter().all(|(p, _)| *p != Pill::CrashSlow));
        post.extras = true;
        assert_eq!(post.wreck_pills().len(), WRECK_PILLS.len());
        post.step(press(|n| n.down = true));
        assert_eq!(post.step(press(|n| n.select = true)), Some(Command::CrashSlowReplay));
        assert_eq!(post.stage, Stage::Wreck);
    }

    #[test]
    fn the_wreck_page_tells_the_crash() {
        let mut vehicle = vec![0u32; 0xd238 / 4];
        let mut set = |at: usize, value: f32| vehicle[at / 4] = value.to_bits();
        // A wall at 40 m/s: the last ten speeds still hold it.
        for i in 0..10 {
            set(0x2b8 + 4 * i, 4. * (i + 1) as f32);
        }
        for i in 0..6 {
            set(0xcdf0 + 4 * i, 0.1 * i as f32);
        }
        vehicle[0xd234 / 4] = 7;
        assert_eq!(wreck_damage(&vehicle), 0.5);
        vehicle[0xd234 / 4] = 5;
        assert!((0.8..0.9).contains(&wreck_damage(&vehicle)));
        // A weak strength counts as 0.77 of the speed, a strong one as all.
        let crash = Crash::read(&vehicle);
        assert!((crash.speed - 38.).abs() < 1e-4 && (crash.force - 30.8 * 30.8 * 0.050_968_397).abs() < 1e-3);
        vehicle[0xd16c / 4] = 100_f32.to_bits();
        vehicle[0xd22c / 4] = 1_f32.to_bits();
        vehicle[0xc754 / 4] = 10_f32.to_bits();
        assert!((Crash::read(&vehicle).force - 1600. * 0.050_968_397).abs() < 1e-3);
        let mut post = PostRace::new(Variant::FreeRace);
        post.stage = Stage::Wreck;
        post.crash = Crash::read(&vehicle);
        let texts = |imperial| post.wreck_view(&Labels::default(), 0.857, imperial).wreck.unwrap();
        let (mph, metric) = (texts(true), texts(false));
        assert!(mph[3].starts_with("85 ") && metric[3].starts_with("137 "), "{mph:?} {metric:?}");
        assert_eq!((mph[5].as_str(), mph[7].as_str()), ("81.55G", "85%"));
        assert_eq!(post.wreck_view(&Labels::default(), 0.8, true).buttons.len(), 3);
        assert!(post.wreck_effect() && !post.board_effect());
    }

    #[test]
    fn a_scripted_wreck_restarts_up_to_its_limit_then_retires() {
        let mut post = PostRace::new(Variant::FreeRace);
        // Without wreck_restart a scripted run retires, as before.
        assert_eq!(post.scripted_wreck_pill(0), Pill::Retire);
        assert_eq!(post.scripted_wreck_pill(2), Pill::Restart);
        post.on_wreck(true, true, 2.0);
        post.on_wreck(true, true, 1.0);
        assert_eq!(post.stage, Stage::Wreck);
        // The pill the scripted run takes, then Yes: Restart Race.
        post.cursor = post.wreck_pills().iter().position(|(p, _)| *p == Pill::Restart).unwrap();
        post.step(press(|n| n.select = true));
        assert_eq!(post.stage, Stage::Confirm(Confirm::Restart, Return::Wreck));
        assert_eq!(post.step(press(|n| n.select = true)), Some(Command::Restart));
        // The count survives the restart's reset; at the limit it retires.
        post.wreck_restarts = 2;
        post.reset(1);
        assert_eq!(post.wreck_restarts, 2);
        assert_eq!(post.stage, Stage::Hidden);
        assert_eq!(post.scripted_wreck_pill(2), Pill::Retire);
    }

    #[test]
    fn wreck_screen_after_the_rest_wait_and_retire_leaves() {
        // A car at rest: the 2 s transitions, then 1 s.
        let mut post = PostRace::new(Variant::FreeRace);
        post.on_wreck(true, true, 1.5);
        post.on_wreck(true, true, 0.5);
        assert!(!post.active());
        post.on_wreck(true, true, 0.9);
        assert!(!post.active());
        post.on_wreck(true, true, 0.1);
        assert_eq!(post.stage, Stage::Wreck);
        post.step(press(|n| n.down = true));
        post.step(press(|n| n.select = true));
        assert_eq!(post.stage, Stage::Confirm(Confirm::RetireRace, Return::Wreck));
        assert_eq!(
            post.step(press(|n| n.select = true)),
            Some(Command::RetireAndExit)
        );
        let mut td = PostRace::new(Variant::TestDrive);
        // Still sliding: the rest wait gives up after 2 s, then 1 s.
        for _ in 0..49 {
            td.on_wreck(true, false, 0.1);
        }
        assert!(!td.active());
        td.on_wreck(true, false, 0.3);
        assert!(td.active());
        td.step(press(|n| n.down = true));
        td.step(press(|n| n.select = true));
        assert_eq!(td.stage, Stage::Confirm(Confirm::FinishTestDrive, Return::Wreck));
        assert_eq!(td.step(press(|n| n.select = true)), Some(Command::Exit));
        // A restart clears everything.
        td.reset(3);
        assert!(!td.active());
    }

    /// Moves `car` once round a 1000 m loop, crossing the line at `time`.
    fn lap(s: &mut Standings, arcs: &mut [f64; 4], car: usize, time: f64) {
        for k in 1..=4 {
            arcs[car] = (arcs[car] + 250.) % 1000.;
            s.step_arcs(&arcs[..], time - 4. + f64::from(k), &[0]);
        }
    }

    #[test]
    fn results_rows_order_gaps_out_and_best_laps() {
        let mut s = Standings::on_loop(2, 1000., &[0.; 4]);
        let mut arcs = [0.; 4];
        // Car 2 wins in 100 s (laps 50, 50); the player, car 0, is second in
        // 101.5 s; car 1 is estimated; car 3 retires after one lap of 60 s.
        lap(&mut s, &mut arcs, 2, 50.);
        lap(&mut s, &mut arcs, 2, 100.);
        lap(&mut s, &mut arcs, 0, 49.);
        lap(&mut s, &mut arcs, 0, 101.5);
        s.finish(0, 101.5);
        lap(&mut s, &mut arcs, 3, 60.);
        s.retire(3, Out::Retired);
        arcs[1] = 900.;
        s.step_arcs(&arcs, 101.9, &[0]);
        s.finalize(&[0., 30., 0., 0.], 102., &[0]);
        assert_eq!(s.status(2), Status::Finished);
        let names: Vec<String> = (0..4).map(|i| format!("car {i}")).collect();
        let vehicles = vec!["Lacetti".to_string(); 4];
        let rows = rows(&s, &names, &vehicles, Some((48.5, 1)));
        let order: Vec<usize> = rows.iter().map(|r| r.car).collect();
        assert_eq!(order, [2, 0, 1, 3]);
        assert_eq!(rows[0].time, Cell::Total(100.));
        assert_eq!(rows[1].time, Cell::Gap(1.5));
        assert!(matches!(rows[2].time, Cell::Gap(g) if g > 2.) && rows[2].estimated);
        assert_eq!(rows[3].time, Cell::Out(Out::Retired, 1));
        assert_eq!(rows[0].best, Some((50., 1)));
        // The player's gate-timed best lap replaces the line-timed one.
        assert_eq!(rows[1].best, Some((48.5, 1)));
        assert_eq!(rows[2].best, None);
        assert_eq!(rows[3].best, Some((60., 1)));
        assert_eq!(
            rows.iter().map(|r| r.position).collect::<Vec<_>>(),
            [1, 2, 3, 4]
        );
        assert_eq!(rows[1].name, "car 0");
    }

    #[test]
    fn pro_touge_results_show_both_runs_and_the_total() {
        let mut post = PostRace::new(Variant::FreeRace);
        post.stage = Stage::Results;
        let row = |position, car, time, touge| Row {
            position,
            car,
            name: format!("car {car}"),
            time,
            estimated: false,
            best: None,
            vehicle: "Lacetti".into(),
            score: None,
            touge: Some(TougeTimes::Total(touge)),
            class: None,
            points: None,
        };
        let rows = [
            row(1, 1, Cell::Total(299.136), [Some(152.272), Some(146.864)]),
            row(2, 0, Cell::Gap(3.072), [Some(153.968), None]),
        ];
        let view = post.view(&rows, &Labels::default());
        assert_eq!(view.table[0][2], "touge_race_results_table_title");
        assert_eq!(view.table[0][4], "touge_round_one_results_table_title");
        assert_eq!(view.table[0][5], "touge_round_two_results_table_title");
        assert_eq!(view.table[1][4], crate::race_hud::lap_time(152.272));
        assert_eq!(view.table[1][5], crate::race_hud::lap_time(146.864));
        assert_eq!(view.table[2][5], "DNF");
        assert_eq!(view.player_row, Some(2));
    }

    #[test]
    fn race_day_touge_buttons_and_heading_follow_the_leg() {
        let mut post = PostRace::new(Variant::FreeRace);
        post.results_mode = ResultsMode::RaceDayTouge;
        post.stage = Stage::Results;
        assert_eq!(post.pills(), &[CONTINUE]);
        post.set_results_replay(true);
        assert_eq!(post.pills(), &[CONTINUE, VIEW_REPLAY]);
        let mut rows = ["Winner", "Second", "Retired"].map(|name| solo_row(name, "TVR", None));
        rows[0].time = Cell::Total(82.1299);
        rows[1].time = Cell::Total(82.131);
        rows[2].time = Cell::Out(Out::Retired, 0);
        rows[1].touge = Some(TougeTimes::Leg { penalty: 2. });
        let labels = Labels(None);
        assert_eq!(post.view_with(&rows, &labels, None).body, "touge_round_one_results_table_title");
        post.touge_round = 1;
        assert_eq!(post.pills(), &[CONTINUE, VIEW_REPLAY, RESTART]);
        post.results_mode = ResultsMode::CareerTouge { has_next_race: true };
        assert!(post.shows_touge_legs() && post.has_next_career_race() && post.uses_generic_offline_results());
        assert_eq!(post.pills(), &[CONTINUE, VIEW_REPLAY]);
        // An own event can be left on the first board, not on the second.
        post.touge_round = 0;
        assert_eq!(post.pills(), &[CONTINUE, VIEW_REPLAY, EXIT]);
        post.set_results_replay(false);
        assert_eq!(post.pills(), &[CONTINUE, EXIT]);
        post.set_results_replay(true);
        post.touge_round = 1;
        // The event's points belong to the race, not to a leg.
        for (row, points) in rows.iter_mut().zip([20, 18, 16]) {
            row.points = Some(points);
        }
        let view = post.view_with(&rows, &labels, None);
        assert_eq!(view.body, "touge_round_two_results_table_title");
        assert_eq!((&*view.table[0][4], &*view.table[1][4]), ("post_race_positions_table_team_column", "--"));
        assert_eq!(view.table[0][5], "post_race_positions_table_penalties_column");
        assert_eq!((&*view.table[1][2], &*view.table[1][5]), ("01:22.12", "--:--:--"));
        assert_eq!((&*view.table[2][2], &*view.table[2][5]), ("01:22.13", "00:02.00"));
        assert_eq!((&*view.table[3][2], &*view.table[3][5]), ("net_lobby_status_dnf", "--:--:--"));
        assert_eq!(view.touge_gaps, [" ", "+00.01", ""]);
        assert_eq!(&*view.table[1][0], "01");
        // The stats: the place, then the difference with the player's penalty.
        assert_eq!(post.stat_kinds(), &[StatKind::Position, StatKind::TougeDifference]);
        post.stat_page = 1;
        // Rows as the running race gives them: the second car holds a gap, no
        // penalties. The player won this leg on the road by 1 s.
        let mut live = vec![rows[0].clone(), rows[1].clone()];
        (live[0].car, live[1].car) = (0, 1);
        (live[0].time, live[1].time) = (Cell::Total(52.46), Cell::Gap(1.01));
        (live[0].touge, live[1].touge) = (None, None);
        let page = |times, penalties| {
            let leg = crate::touge_event::leg_rows(live.clone(), times, penalties);
            let place = leg.iter().find(|r| r.car == 0).unwrap().position;
            (place, post.stat_page(&leg, &labels, None).unwrap().lines[1].clone())
        };
        assert_eq!(page([Some(52.46), Some(53.47)], [0., 0.]), (1, "+01.01".into()));
        assert_eq!(page([Some(52.46), Some(53.47)], [2., 0.]), (2, "+00.99".into()));
        // The other car is still driving: no difference yet.
        assert_eq!(page([Some(52.46), None], [2., 0.]), (1, " ".into()));
        assert_eq!(touge_hundredths(0.29), 29);
    }

    #[test]
    fn a_midnight_touge_shows_the_difference_of_its_one_run() {
        let mut post = PostRace::new(Variant::FreeRace);
        post.results_mode = ResultsMode::RaceDayField;
        assert_eq!(post.stat_kinds(), &[StatKind::Position, StatKind::FastestLap]);
        post.midnight = true;
        post.head_to_head = true;
        post.reset(1);
        assert!(post.midnight && post.head_to_head);
        assert_eq!(post.stat_kinds(), &[StatKind::Position, StatKind::TougeDifference]);
        post.stat_page = 1;
        let labels = Labels(None);
        let mut rows = vec![solo_row("Rival", "", None), solo_row("Player", "", None)];
        (rows[0].car, rows[1].car) = (1, 0);
        rows[0].time = Cell::Total(82.1299);
        rows[1].time = Cell::Gap(3.35);
        let line = |rows: &[Row]| post.stat_page(rows, &labels, None).unwrap().lines[1].clone();
        assert_eq!(line(&rows), "+03.35");
        rows[1].time = Cell::Running;
        assert_eq!(line(&rows), " ");
        // No results table: a retirement leaves the event.
        post.reset(2);
        post.on_retire();
        assert_eq!(post.stage, Stage::FinishReplay);
        assert!(!post.shows_results() && !post.scene_replay_pending);
        assert_eq!(post.view(&rows, &labels), View::default());
    }

    #[test]
    fn le_mans_results_show_the_class_column() {
        let mut post = PostRace::new(Variant::FreeRace);
        post.stage = Stage::Results;
        let row = |position, car, class: &str| Row {
            position,
            car,
            name: format!("car {car}"),
            time: Cell::Running,
            estimated: false,
            best: None,
            vehicle: "Aston Martin DBR9".into(),
            score: None,
            touge: None,
            class: Some(class.into()),
            points: None,
        };
        let rows: Vec<Row> = (0..16)
            .map(|i| row(i + 1, i, if i < 3 { "db_lmp1" } else { "db_gt1" }))
            .collect();
        let view = post.view(&rows, &Labels::default());
        assert_eq!(view.table[0][4], "post_race_positions_table_car_class_header");
        assert_eq!(view.table[1][4], "db_lmp1");
        assert_eq!(view.table[16][4], "db_gt1");
        // Header plus 16 cars fit the table.
        assert!(view.table.len() <= TABLE_ROWS);
    }

    #[test]
    fn career_results_show_the_points_column() {
        let mut post = PostRace::new(Variant::FreeRace);
        post.stage = Stage::Results;
        let rows: Vec<Row> = (0..12)
            .map(|i| Row {
                position: i + 1,
                car: i,
                name: format!("car {i}"),
                time: Cell::Running,
                estimated: false,
                best: None,
                vehicle: "BMW 320si".into(),
                score: None,
                touge: None,
                class: None,
                points: Some([20, 18, 16][..].get(i).copied().unwrap_or(0)),
            })
            .collect();
        let view = post.view(&rows, &Labels::default());
        assert_eq!(view.table[0][4], "post_race_positions_table_points_column");
        assert_eq!((view.table[1][4].as_str(), view.table[3][4].as_str()), ("20", "16"));
        assert_eq!(view.table[12][4], "0");
        let mut drift = rows;
        for row in &mut drift {
            row.score = Some(100);
        }
        let view = post.view(&drift, &Labels::default());
        assert_eq!((view.table[1][4].as_str(), view.table[12][4].as_str()), ("20", "00"));
    }

    #[test]
    fn ordinals_follow_the_english_suffixes() {
        let l = |id: &'static str| {
            match id {
                "ordinalsuffix_1l" => "st",
                "ordinalsuffix_2l" => "nd",
                "ordinalsuffix_3l" => "rd",
                _ => "th",
            }
            .to_string()
        };
        let got: Vec<String> = [1, 2, 3, 4, 11, 12, 13, 21, 22].iter().map(|&n| ordinal(n, &l)).collect();
        assert_eq!(got, ["1st", "2nd", "3rd", "4th", "11th", "12th", "13th", "21st", "22nd"]);
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT purchased source"]
    fn screens_match_the_original_states_file() {
        let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
        let root = std::path::Path::new(&root);
        let bytes = grid_formats::game_fs::read(root.join("system/states.bin")).unwrap();
        let doc = grid_formats::binxml::read(&bytes).unwrap();
        let attr = |i: usize, key: &str| {
            doc.elements[i]
                .attributes
                .iter()
                .find(|(k, _)| *k == key)
                .map(|(_, v)| *v)
        };
        let child = |i: usize, name: &str| {
            doc.elements[i]
                .children
                .clone()
                .find(|&c| doc.elements[c].name == name)
        };
        let pills = |id: &str| -> Vec<(String, String)> {
            let s = (0..doc.elements.len())
                .find(|&i| attr(i, "id") == Some(id))
                .unwrap_or_else(|| panic!("{id}"));
            let flow = child(s, "itemflow").unwrap();
            doc.elements[flow]
                .value
                .unwrap()
                .split_whitespace()
                .map(|item| {
                    let e = doc.elements[s]
                        .children
                        .clone()
                        .find(|&c| attr(c, "id") == Some(item))
                        .unwrap();
                    let link = child(e, "IBSelectableSimple").and_then(|c| attr(c, "link"));
                    let string = child(e, "IBTextStatic").and_then(|c| attr(c, "string"));
                    (link.unwrap().to_owned(), string.unwrap().to_owned())
                })
                .collect()
        };
        let link = |p: Pill, variant: Variant| match p {
            Pill::Continue => "continue",
            Pill::Replay => "replay",
            Pill::Exit => "save_and_exit",
            Pill::Restart => "restart",
            Pill::Retire if variant == Variant::FreeRace => "exit",
            Pill::Retire => "exit",
            Pill::CrashSlow => unreachable!("an extra"),
        };
        for (id, list, variant) in [
            ("post_race_results_generic", &RESULTS_PILLS[..], Variant::FreeRace),
            ("fr_terminal_damage", &WRECK_PILLS[..], Variant::FreeRace),
            ("td_terminal_damage", &TEST_DRIVE_WRECK_PILLS[..], Variant::TestDrive),
        ] {
            let ours: Vec<(String, String)> = list
                .iter()
                .filter(|pill| **pill != CRASH_SLOW)
                .map(|(p, s)| (link(*p, variant).to_owned(), (*s).to_owned()))
                .collect();
            assert_eq!(pills(id), ours, "{id}");
        }
        // The free-race stats screen shows the position and the fastest lap.
        let s = (0..doc.elements.len())
            .find(|&i| attr(i, "id") == Some("post_race_stats_free_race"))
            .unwrap();
        let stats: Vec<&str> = doc.elements[s]
            .children
            .clone()
            .filter(|&c| doc.elements[c].name == "stat")
            .filter_map(|c| attr(c, "type"))
            .collect();
        assert_eq!(stats, ["position", "fastest_lap"]);
        let labels = Labels::load(root);
        let language = labels.0.as_ref().unwrap();
        for id in RESULTS_PILLS
            .iter()
            .chain(&WRECK_PILLS)
            .chain(&TEST_DRIVE_WRECK_PILLS)
            .filter(|pill| **pill != CRASH_SLOW)
            .map(|(_, s)| *s)
            .chain(COLUMNS.iter().map(|(s, _)| *s))
        {
            assert!(language.get(id).is_some(), "{id}");
        }
    }

    #[test]
    fn results_times_use_the_original_formats() {
        assert_eq!(results_gap(3.072), "+03.07");
        assert_eq!(results_gap(83.5), "+01:23.50");
        assert_eq!(results_gap(0.), " ");
        let row = |time| Row { time, ..solo_row("You", "car", None) };
        let l = |k: &'static str| k.to_owned();
        assert_eq!(time_text(&row(Cell::Total(299.136)), &l), "04:59.14");
        assert_eq!(time_text(&row(Cell::Gap(3.072)), &l), "+03.07");
    }
}
