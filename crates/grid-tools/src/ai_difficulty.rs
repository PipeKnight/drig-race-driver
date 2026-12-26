//! The difficulty the AI races at [D]: 0x4037C0 turns the chosen level's
//! `ai_ratio` into the event's value, 0x409600 adjusts it for each car
//! (docs/AI_DRIVER_PORT.md "Difficulty of the event and of each car").
//! Flashback stars, catch-up configs and prize money keep the plain ratio.
use crate::source_vehicle::assists::{Assists, Level};
use grid_formats::database::{Database, Row};

/// The format a head-to-head event is judged by, whatever it runs (0x4037C0).
const HEAD_TO_HEAD: &str = "head_to_head";
/// The event with its own rule: its `ai_ratio` is scaled by
/// [`CHAMPION_SCALE`] when only the player drives a [`CHAMPION_CAR`].
const CHAMPION_EVENT: &str = "pro_touge_champ";
const CHAMPION_CAR: &str = "bos";
const CHAMPION_SCALE: f32 = 0.75;
/// The deductions for aids the player races without.
const NO_BRAKING_ASSIST: f32 = 0.025;
const NO_TRACTION_CONTROL: f32 = 0.025;
const NO_STABILITY_CONTROL: f32 = 0.05;
/// The deduction of a career event before the player's team is founded.
const NO_TEAM: f32 = 0.05;
/// The team-mate in the discipline its driver favours.
const FAVOURITE_DISCIPLINE: f32 = 0.25;
/// A driver of the rival team (`team_type` `primary_key`).
const PRIMARY_KEY_TEAM: f32 = 0.5;

/// What the race is.
#[derive(Clone, Copy, Debug)]
pub struct Race<'a> {
    /// `event.id` of a career event.
    pub event: Option<i32>,
    /// `competition_format.format` of a race outside the career.
    pub format: &'a str,
    /// A career event (game mode 0) of a player without a team of their own:
    /// 0x66F640 sets the flag 0x628F20 reads when it founds the team.
    pub no_team: bool,
}

fn row<'a>(db: &'a Database, table: &str, id: i32) -> Option<Row<'a>> {
    db.table(table)?.rows().find(|r| r.int("id") == Some(id))
}

/// The rules of one race, read from the installed game's database.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rules {
    base: f32,
    head_to_head: bool,
    champion: bool,
    discipline: Option<i32>,
    no_team: bool,
}

impl Rules {
    pub fn of(db: &Database, race: Race) -> Self {
        let event = race.event.and_then(|id| row(db, "event", id));
        let int = |name: &str| event.as_ref().and_then(|e| e.int(name));
        let head_to_head = int("head_to_head").is_some_and(|v| v != 0);
        let formats = || db.table("competition_format").into_iter().flat_map(|t| t.rows());
        let format = if head_to_head {
            formats().find(|r| r.text("format") == Some(HEAD_TO_HEAD))
        } else if let Some(id) = int("competition_format_id") {
            formats().find(|r| r.int("id") == Some(id))
        } else {
            formats().find(|r| r.text("format") == Some(race.format))
        };
        Self {
            base: format.and_then(|r| r.float("ai_base_difficulty")).unwrap_or(0.),
            head_to_head,
            champion: event.as_ref().and_then(|e| e.text("name_string_id")) == Some(CHAMPION_EVENT),
            discipline: int("discipline"),
            no_team: race.no_team,
        }
    }

    /// The event's difficulty. `cars` are the vehicle stems, the player's
    /// first; `aids` are the player's.
    pub fn event(&self, ai_ratio: f32, cars: &[&str], aids: &Assists) -> f32 {
        let only_the_player = cars.first() == Some(&CHAMPION_CAR)
            && !cars[1..].contains(&CHAMPION_CAR);
        let value = if self.champion && only_the_player {
            ai_ratio * CHAMPION_SCALE
        } else {
            ((1. - self.base) * ai_ratio + self.base).clamp(self.base, 1.)
        };
        // The port's graded levels (25, 50 %) count as on (AUTHORED).
        let off = |off: bool, by: f32| if off { by } else { 0. };
        let less = off(aids.braking_assist == Level::OFF, NO_BRAKING_ASSIST)
            + off(aids.traction_control == Level::OFF, NO_TRACTION_CONTROL)
            + off(!aids.stability_control, NO_STABILITY_CONTROL)
            + off(self.no_team, NO_TEAM);
        (value - less).clamp(0., 1.)
    }

    /// What a special driver races above the event's difficulty; `None` for
    /// everybody else. The other rules of the special drivers follow from
    /// this one ([`crate::ai_teams::Specials`]).
    pub fn bonus(&self, db: &Database, driver: Option<i32>, team_mate: bool) -> Option<f32> {
        let driver = driver.filter(|&id| id != 0).and_then(|id| row(db, "driver", id))?;
        if team_mate {
            let favourite = driver.int("favourite_discipline_id");
            (favourite.is_some() && favourite == self.discipline).then_some(FAVOURITE_DISCIPLINE)
        } else {
            let team = driver.int("team_id").and_then(|id| row(db, "team", id));
            let kind = team.and_then(|t| t.int("team_type_id")).and_then(|id| row(db, "team_type", id));
            let rival = kind.is_some_and(|k| k.text("type") == Some("primary_key"));
            (rival && !self.head_to_head).then_some(PRIMARY_KEY_TEAM)
        }
    }

    /// The difficulty of an AI car in an event of difficulty `event`.
    pub fn car(&self, db: &Database, event: f32, driver: Option<i32>, team_mate: bool) -> f32 {
        self.bonus(db, driver, team_mate).map_or(event, |more| (event + more).clamp(0., 1.))
    }
}

/// The difficulties of a race's cars; car 0 is the player.
#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    ratio: f32,
    /// The event's value, which a car without a rule of its own races at.
    pub event: f32,
    opponents: Vec<f32>,
}

impl Field {
    /// `cars` are the vehicle stems, the player's first; `drivers` opponent
    /// k's `driver.id`; `team_mate` the team-mate's opponent number, from 1.
    pub fn new(
        db: &Database,
        race: Race,
        ratio: f32,
        cars: &[&str],
        aids: &Assists,
        drivers: &[Option<i32>],
        team_mate: Option<usize>,
    ) -> Self {
        let rules = Rules::of(db, race);
        let event = rules.event(ratio, cars, aids);
        let opponents = (1..cars.len())
            .map(|k| rules.car(db, event, drivers.get(k - 1).copied().flatten(), team_mate == Some(k)))
            .collect();
        Self { ratio, event, opponents }
    }

    /// [`Field::new`] with the installed game's database.
    pub fn load(
        root: &std::path::Path,
        race: Race,
        ratio: f32,
        cars: &[&str],
        aids: &Assists,
        drivers: &[Option<i32>],
        team_mate: Option<usize>,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        Ok(Self::new(&crate::read_database(root)?, race, ratio, cars, aids, drivers, team_mate))
    }

    pub fn car(&self, car: usize) -> f32 {
        car.checked_sub(1).and_then(|k| self.opponents.get(k)).copied().unwrap_or(self.event)
    }
}

impl std::fmt::Display for Field {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let cars: Vec<String> = self.opponents.iter().map(f32::to_string).collect();
        write!(
            f,
            "drive_ai_difficulty version=1 ratio={} event={} cars={}",
            self.ratio,
            self.event,
            cars.join(",")
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use grid_formats::database::{Table, Value};
    const NORMAL: f32 = 0.606;

    fn table(name: &str, columns: &[&str], rows: Vec<Vec<Value>>) -> Table {
        Table { name: name.into(), columns: columns.iter().map(|c| c.to_string()).collect(), rows }
    }
    fn text(s: &str) -> Value {
        Value::Text(s.into())
    }
    use Value::{Float, Int};

    fn db() -> Database {
        let event = |id, format, head_to_head, discipline, name: &str| {
            vec![Int(id), Int(format), Value::Bool(head_to_head), Int(discipline), text(name)]
        };
        Database {
            tables: vec![
                table("competition_format", &["id", "format", "ai_base_difficulty"], vec![
                    vec![Int(1), text("single_race"), Float(0.)],
                    vec![Int(6), text("pro_touge"), Float(0.75)],
                    vec![Int(9), text("head_to_head"), Float(0.5)],
                ]),
                table("event", &["id", "competition_format_id", "head_to_head", "discipline", "name_string_id"], vec![
                    event(10, 1, false, 3, "a"),
                    event(11, 1, true, 3, "b"),
                    event(12, 6, false, 4, CHAMPION_EVENT),
                ]),
                table("driver", &["id", "team_id", "favourite_discipline_id"], vec![
                    vec![Int(1), Int(1), Int(3)],
                    vec![Int(2), Int(2), Int(3)],
                ]),
                table("team", &["id", "team_type_id"], vec![vec![Int(1), Int(1)], vec![Int(2), Int(3)]]),
                table("team_type", &["id", "type"], vec![
                    vec![Int(1), text("normal")],
                    vec![Int(3), text("primary_key")],
                ]),
            ],
        }
    }

    fn close(a: f32, b: f32) {
        assert!((a - b).abs() < 1e-6, "{a} is not {b}");
    }
    fn race(event: Option<i32>, format: &str) -> Race<'_> {
        Race { event, format, no_team: false }
    }
    /// The event's value with every aid on.
    fn event(r: Race, cars: &[&str]) -> f32 {
        Rules::of(&db(), r).event(NORMAL, cars, &all_on())
    }
    /// Every aid on is the default.
    fn all_on() -> Assists {
        Assists::default()
    }

    #[test]
    fn the_format_raises_the_floor() {
        close(event(race(None, "single_race"), &["a", "b"]), NORMAL);
        close(event(race(None, "pro_touge"), &["a", "b"]), 0.9015);
        close(event(race(None, "unknown"), &["a", "b"]), NORMAL);
        // The event's own format wins over the race's, head-to-head over both.
        close(event(race(Some(10), "pro_touge"), &["a", "b"]), NORMAL);
        close(event(race(Some(11), "single_race"), &["a", "b"]), 0.803);
    }

    #[test]
    fn the_champion_event_is_easier_in_the_champion_car() {
        let r = race(Some(12), "pro_touge");
        close(event(r, &[CHAMPION_CAR, "b"]), NORMAL * 0.75);
        close(event(r, &[CHAMPION_CAR, CHAMPION_CAR]), 0.9015);
        close(event(r, &["a", CHAMPION_CAR]), 0.9015);
        close(event(race(None, "pro_touge"), &[CHAMPION_CAR, "b"]), 0.9015);
    }

    #[test]
    fn a_career_without_a_team_is_easier() {
        let of = |r: Race| event(Race { no_team: true, ..r }, &["a", "b"]);
        close(of(race(Some(10), "")), NORMAL - 0.05);
        close(of(race(Some(12), "")), 0.9015 - 0.05);
    }

    #[test]
    fn each_aid_switched_off_makes_the_field_easier() {
        let rules = Rules::of(&db(), race(None, "single_race"));
        let with = |edit: &dyn Fn(&mut Assists)| {
            let mut aids = all_on();
            edit(&mut aids);
            rules.event(NORMAL, &["a", "b"], &aids)
        };
        close(with(&|a| a.braking_assist = Level::OFF), NORMAL - 0.025);
        close(with(&|a| a.traction_control = Level::OFF), NORMAL - 0.025);
        close(with(&|a| a.stability_control = false), NORMAL - 0.05);
        // A graded aid is still on.
        close(with(&|a| a.traction_control = Level::new(25).unwrap()), NORMAL);
        let mut none = all_on();
        (none.braking_assist, none.traction_control, none.stability_control) = (Level::OFF, Level::OFF, false);
        close(rules.event(0.05, &["a", "b"], &none), 0.);
    }

    #[test]
    fn the_team_mate_and_the_rival_team_race_harder() {
        let field = |r, drivers: &[Option<i32>], mate| {
            Field::new(&db(), r, 0.3, &["a", "b", "c", "d"], &all_on(), drivers, mate)
        };
        // Driver 1 of a normal team, driver 2 of the primary_key team.
        let f = field(race(Some(10), "single_race"), &[Some(1), Some(2), None], None);
        assert_eq!(f.to_string(), "drive_ai_difficulty version=1 ratio=0.3 event=0.3 cars=0.3,0.8,0.3");
        // The team-mate in the favourite discipline; no team bonus for it.
        let f = field(race(Some(10), "single_race"), &[Some(1), Some(2), None], Some(2));
        close(f.car(2), 0.55);
        close(f.car(1), 0.3);
        close(f.car(0), 0.3);
        // Another discipline: nothing.
        let f = field(race(None, "single_race"), &[Some(1)], Some(1));
        close(f.car(1), 0.3);
        // Head-to-head: no team bonus. 1 is the most.
        let f = field(race(Some(11), "single_race"), &[Some(2)], None);
        close(f.car(1), 0.65);
        let f = field(race(Some(12), "pro_touge"), &[Some(2)], None);
        close(f.car(1), 1.);
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn the_shipped_formats_and_teams_are_found() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT required"));
        let db = crate::read_database(&root).unwrap();
        let of = |r| Rules::of(&db, r).event(NORMAL, &["a", "b"], &all_on());
        // The names the app passes for the races of its menus.
        for (format, expected) in [
            ("single_race", NORMAL),
            ("single_demolition_race", NORMAL),
            ("drift_battle", NORMAL),
            ("pro_touge", 0.9015),
            ("midnight_touge", 0.9015),
        ] {
            assert!(db.table("competition_format").unwrap().rows().any(|r| r.text("format") == Some(format)), "{format}");
            close(of(race(None, format)), expected);
        }
        let events = db.table("event").unwrap();
        assert_eq!(events.rows().filter(|e| e.text("name_string_id") == Some(CHAMPION_EVENT)).count(), 1);
        for e in events.rows() {
            let rules = Rules::of(&db, race(e.int("id"), "single_race"));
            assert!(rules.discipline.is_some());
            if e.int("head_to_head") == Some(1) {
                close(rules.event(NORMAL, &["a", "b"], &all_on()), 0.9015);
            }
        }
        // Some, not all, drivers race for the rival team.
        let rules = Rules::of(&db, race(None, "single_race"));
        let ids: Vec<i32> = db.table("driver").unwrap().rows().filter_map(|r| r.int("id")).collect();
        let hard = ids.iter().filter(|&&id| rules.car(&db, 0.3, Some(id), false) > 0.3).count();
        assert!(hard > 0 && hard < 10, "{hard}");
    }
}
