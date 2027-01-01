//! The scene of a saved replay: the settings keys that build the same race
//! again, with every choice of the race written out (docs/REPLAY.md "Saved
//! replays"). The cars, their liveries and the grid of a random field are the
//! ones that raced, so nothing is drawn anew. The viewer's own picture, sound
//! and control settings stay.
use super::file::Error;
use crate::settings::Settings;
use grid_tools::{car::Car, route::Route};
use grid_world::mechanical_damage::Damage;
use std::{collections::BTreeMap, path::Path};

/// The settings a file may set. An older program must not guess at others.
const KEYS: [&str; 19] = [
    "game.route",
    "game.subroute",
    "game.car",
    "game.livery",
    "game.series",
    "game.opponent_cars",
    "game.opponent_liveries",
    "game.opponent_names",
    "game.opponent_drivers",
    "game.opponent_teams",
    "game.teammate",
    "game.team_livery",
    "game.race_song",
    "drive.discipline",
    "drive.laps",
    "drive.time_limit",
    "drive.opponents",
    "drive.grid_position",
    "assists.damage",
];
/// Every car of the world, a night touge's traffic included: compared when the race is built.
const CARS: &str = "check.cars";

/// The race that is being driven, for a save.
#[derive(bevy::prelude::Resource, Clone, Debug, Default, PartialEq)]
pub struct Scene(pub BTreeMap<String, String>);

/// What `main.rs` resolved from the settings, the command line and chance.
pub struct Race<'a> {
    pub route: &'a Route,
    pub car: &'a Car,
    /// The player's livery number; `None` for the hero package.
    pub livery: Option<usize>,
    /// Every car's model stem, the player's first.
    pub cars: Vec<&'a str>,
    /// Livery numbers of the opponents, traffic left out.
    pub liveries: &'a [usize],
    pub drivers: &'a [Option<i32>],
    pub series: Option<&'a str>,
    pub discipline: Option<&'a str>,
    pub laps: Option<u32>,
    pub player_slot: usize,
    pub damage: Damage,
    pub profile: &'a Settings,
}

fn list<T: ToString>(items: impl IntoIterator<Item = T>) -> String {
    items.into_iter().map(|i| i.to_string()).collect::<Vec<_>>().join(",")
}

impl Scene {
    pub fn of(race: &Race) -> Self {
        let mut out = BTreeMap::new();
        let mut put = |key: &str, value: Option<String>| {
            if let Some(value) = value {
                out.insert(key.to_owned(), value);
            }
        };
        let p = race.profile;
        let n = race.liveries.len();
        put("game.route", Some(race.route.path().to_owned()));
        put("game.subroute", Some(race.route.subroute().to_string()));
        put("game.car", Some(race.car.stem().to_owned()));
        put("game.livery", Some(race.livery.map_or_else(|| "hero".to_owned(), |l| l.to_string())));
        put("game.series", race.series.map(str::to_owned));
        put("game.team_livery", p.team_livery.as_ref().map(crate::team_livery::Design::write));
        put("drive.discipline", race.discipline.map(str::to_owned));
        put("drive.laps", race.laps.map(|l| l.to_string()));
        put("drive.time_limit", match p.time_limit {
            _ if p.no_time_limit => Some("none".to_owned()),
            limit => limit.map(|s| s.to_string()),
        });
        put("game.race_song", p.race_song.map(|n| n.to_string()));
        put("assists.damage", Some(match race.damage {
            Damage::Realistic => "realistic",
            Damage::Normal => "normal",
            Damage::Off => "off",
        }.to_owned()));
        if n > 0 {
            put("drive.opponents", Some(n.to_string()));
            put("drive.grid_position", Some((race.player_slot + 1).to_string()));
            put("game.opponent_cars", Some(race.cars[1..=n].join(",")));
            put("game.opponent_liveries", Some(list(race.liveries)));
            put("game.opponent_drivers", (!race.drivers.is_empty()).then(|| list(race.drivers.iter().map(|d| d.unwrap_or(0)))));
            // The settings format splits names at commas and ends a line at " #".
            put("game.opponent_names", p.opponent_names.as_ref().map(|names| {
                list(names.iter().map(|n| n.replace([',', '#', '"'], " ").split_whitespace().collect::<Vec<_>>().join(" ")))
            }));
            put("game.opponent_teams", p.opponent_teams.as_ref().map(list));
            put("game.teammate", p.teammate.map(|t| t.to_string()));
        }
        put(CARS, Some(race.cars.join(",")));
        Self(out)
    }

    /// The scene as a settings file. A key this version does not know could
    /// change what is shown, so the file is one of a newer version.
    fn text(&self) -> Result<String, Error> {
        let mut sections: BTreeMap<&str, String> = BTreeMap::new();
        for (key, value) in &self.0 {
            if key == CARS {
                continue;
            }
            let (section, name) = key.split_once('.').filter(|_| KEYS.contains(&key.as_str())).ok_or(Error::Newer)?;
            if value.chars().any(char::is_control) {
                return Err(Error::Damaged("scene"));
            }
            let lines = sections.entry(section).or_insert_with(|| format!("[{section}]\n"));
            *lines += &format!("{name} = {value}\n");
        }
        Ok(sections.into_values().collect::<String>()
            + "[drive]\nenabled = on\n[private]\nbody_contacts = derive\nbody_events = derive\ndeformation = derive\n")
    }

    /// `settings` with this scene in place of the race they describe.
    pub fn apply(&self, settings: &mut Settings, data_dir: &Path) -> Result<(), Error> {
        settings.clear_race();
        settings.apply(&self.text()?, data_dir).map_err(|_| Error::Damaged("scene"))
    }

    /// Whether the race just built has the recorded cars in their order.
    pub fn same_cars(&self, built: &Self) -> bool {
        self.0.get(CARS) == built.0.get(CARS)
    }

    pub fn route(&self) -> Option<Route> {
        let subroute = self.0.get("game.subroute").and_then(|s| s.parse().ok()).unwrap_or(0);
        Route::new(self.0.get("game.route")?).ok()?.with_subroute(subroute).ok()
    }

    pub fn car(&self) -> Option<&str> {
        self.0.get("game.car").map(String::as_str)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene(profile: &Settings) -> Scene {
        let route = Route::new("tracks/japan/haruna/route_1").unwrap().with_subroute(1).unwrap();
        let car = Car::new("stk").unwrap();
        Scene::of(&Race {
            route: &route,
            car: &car,
            livery: Some(3),
            cars: vec!["stk", "lac", "stk", "van"],
            liveries: &[2, 5],
            drivers: &[Some(12), None],
            series: None,
            discipline: Some("midnight_touge"),
            laps: Some(1),
            player_slot: 1,
            damage: Damage::Normal,
            profile,
        })
    }

    #[test]
    fn a_scene_replaces_the_race_and_keeps_the_viewers_settings() {
        let dir = Path::new(".");
        let mut raced = Settings::new();
        raced.apply("[game]\nopponent_names = A. Driver, B\nteammate = 1\nteam_livery = simple_01.pssg,010203,0a0b0c,ffffff\n", dir).unwrap();
        raced.opponent_names.as_mut().unwrap()[1] = "No, 1 #x".into();
        let scene = scene(&raced);
        let mut viewer = Settings::new();
        viewer
            .apply(
                "[game]\nroute = tracks/a/b/route_0\nseries = gt1\nopponent_cars = r8\nseries_seed = 4\ncareer_dirt = 0.5\n\
                 points = 1,2\nplayer_name = Me\n[drive]\nopponents = 11\ngrid_position = back\ntime_limit = 90\n\
                 [assists]\ndamage = off\ntcs = off\n[sound]\neffects = 40\n[osd]\nspeed_units = mph\n",
                dir,
            )
            .unwrap();
        scene.apply(&mut viewer, dir).unwrap();
        assert_eq!((viewer.route.as_deref(), viewer.subroute), (Some("tracks/japan/haruna/route_1"), Some(1)));
        assert_eq!((viewer.car.as_deref(), viewer.livery), (Some("stk"), Some(3)));
        assert_eq!(viewer.opponent_cars.as_deref(), Some("lac,stk"));
        assert_eq!(viewer.opponent_liveries, Some(vec![2, 5]));
        assert_eq!(viewer.opponent_drivers, Some(vec![12, 0]));
        assert_eq!(viewer.opponent_names, Some(vec!["A. Driver".into(), "No 1 x".into()]));
        assert_eq!((viewer.teammate, &viewer.team_livery), (Some(1), &raced.team_livery));
        assert_eq!((viewer.opponents, viewer.grid_position, viewer.grid_option), (Some(2), Some(2), None));
        assert_eq!((viewer.laps, viewer.time_limit, viewer.series.as_deref()), (Some(1), None, None));
        assert_eq!((viewer.points.is_none(), viewer.career_dirt, viewer.series_seed), (true, None, None));
        assert!(viewer.drive && viewer.deformation.is_some());
        // The viewer's own.
        assert_eq!((viewer.sound_effects, viewer.osd_mph, viewer.player_name.as_deref()), (Some(40), Some(true), Some("Me")));
        let aids = grid_tools::source_vehicle::assists::Assists::parse(&viewer.assists);
        assert_eq!(aids.unwrap().damage, Damage::Normal, "{}", viewer.assists);
        assert_eq!(scene.route().unwrap().subroute(), 1);
        assert!(scene.same_cars(&scene) && !scene.same_cars(&Scene::default()));
    }

    #[test]
    fn an_open_run_and_a_key_races_song_stay_and_the_viewers_go() {
        let dir = Path::new(".");
        let set = "[game]\nrace_song = 5\ncareer_test_offer = speed 100\nonline_join = 127.0.0.1:1\nonline_guest = 127.0.0.1\n[drive]\ntime_limit = none\nreset = start\n";
        let mut viewer = Settings::new();
        viewer.apply(set, dir).unwrap();
        let open = scene(&viewer);
        scene(&Settings::new()).apply(&mut viewer, dir).unwrap();
        assert_eq!((viewer.race_song, viewer.no_time_limit, viewer.reset_to_start), (None, false, false));
        assert!(viewer.career_test_offer.is_none());
        // A saved race for two waits for nobody.
        assert!(viewer.online.is_none() && viewer.online_guest.is_none());
        open.apply(&mut viewer, dir).unwrap();
        assert_eq!((viewer.race_song, viewer.no_time_limit, viewer.time_limit), (Some(5), true, None));
    }

    #[test]
    fn a_file_cannot_set_anything_else() {
        for (key, value) in [("game.root", "C:/x"), ("private.deformation", "off"), ("video.look", "x"), ("route", "x")] {
            let scene = Scene([(key.to_owned(), value.to_owned())].into());
            assert!(matches!(scene.apply(&mut Settings::new(), Path::new(".")), Err(Error::Newer)), "{key}");
        }
        let scene = Scene([("game.car".to_owned(), "stk\n[game]\nroot = x".to_owned())].into());
        assert!(matches!(scene.apply(&mut Settings::new(), Path::new(".")), Err(Error::Damaged(_))));
    }
}
