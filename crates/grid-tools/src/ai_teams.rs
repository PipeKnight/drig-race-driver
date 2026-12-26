//! The drivers the original's AI Manager treats specially (0x409F90 fills its
//! driver map through 0x409600) [V]: exactly those who race above the event's
//! difficulty ([`crate::ai_difficulty::Rules::bonus`], which alone decides and
//! adds the bonus):
//! - the player's hired team mate in an event of his favourite discipline;
//! - a driver of a `primary_key` team (Ravenwest), except in a head-to-head.
//!
//! Such a driver's eight `ai_driver` characteristics are all 1.0 (0x407450,
//! [`crate::ai_skills::Field::with_specials`]), and the choreographer gives
//! his car its own conveyor slot (state 5,
//! [`crate::ai_pacing::Field::with_teams`]).
use crate::ai_difficulty::{Race, Rules};
use grid_formats::database::Database;
use std::path::Path;

/// The special drivers of one race and the hired team mate; car 0 is the
/// player.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Specials {
    /// Opponent k (car k + 1).
    cars: Vec<bool>,
    team_mate: Option<usize>,
}

impl Specials {
    /// `drivers` are opponent k's `driver.id`; `team_mate` is the hired team
    /// mate's opponent number, from 1.
    pub fn load(
        root: &Path,
        race: Race,
        drivers: &[Option<i32>],
        team_mate: Option<usize>,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        if drivers.iter().all(Option::is_none) {
            return Ok(Self::of_cars(&[], team_mate));
        }
        Ok(Self::new(&crate::read_database(root)?, race, drivers, team_mate))
    }

    pub fn new(db: &Database, race: Race, drivers: &[Option<i32>], team_mate: Option<usize>) -> Self {
        let rules = Rules::of(db, race);
        let special = |(k, &id): (usize, &Option<i32>)| rules.bonus(db, id, team_mate == Some(k + 1)).is_some();
        Self {
            cars: drivers.iter().enumerate().map(special).collect(),
            team_mate: team_mate.filter(|&car| car > 0),
        }
    }

    /// The given cars as special drivers (a replayed race's log line).
    pub fn of_cars(cars: &[usize], team_mate: Option<usize>) -> Self {
        let last = cars.iter().copied().max().unwrap_or(0);
        Self {
            cars: (1..=last).map(|car| cars.contains(&car)).collect(),
            team_mate: team_mate.filter(|&car| car > 0),
        }
    }

    /// Whether `car`'s driver is special.
    pub fn is_special(&self, car: usize) -> bool {
        car.checked_sub(1).and_then(|k| self.cars.get(k)).copied().unwrap_or(false)
    }

    /// The hired team mate's car.
    pub fn team_mate(&self) -> Option<usize> {
        self.team_mate
    }

    /// The race's log line, which a log replay reads back
    /// ([`Self::parse`]); `None` when nobody is special or a team mate.
    pub fn log_line(&self) -> Option<String> {
        let cars: Vec<String> =
            (1..=self.cars.len()).filter(|&car| self.is_special(car)).map(|car| car.to_string()).collect();
        (!cars.is_empty() || self.team_mate.is_some()).then(|| {
            format!("drive_ai_special_drivers cars={} team_mate={}", cars.join(","), self.team_mate.unwrap_or(0))
        })
    }

    /// The values of [`Self::log_line`].
    pub fn parse(cars: &str, team_mate: &str) -> Option<Self> {
        let cars: Vec<usize> =
            cars.split(',').filter(|car| !car.is_empty()).map(|car| car.parse().ok()).collect::<Option<_>>()?;
        Some(Self::of_cars(&cars, Some(team_mate.parse().ok()?)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source_vehicle::assists::Assists;
    use grid_formats::database::{Table, Value};

    fn table(name: &str, columns: &[&str], rows: Vec<Vec<Value>>) -> Table {
        Table {
            name: name.into(),
            columns: columns.iter().map(|c| c.to_string()).collect(),
            rows,
        }
    }

    fn database() -> Database {
        let ints = |v: &[i32]| v.iter().map(|&i| Value::Int(i)).collect::<Vec<_>>();
        let kind = |id, name: &str| vec![Value::Int(id), Value::Text(name.into())];
        let format = |id, name: &str| vec![Value::Int(id), Value::Text(name.into()), Value::Float(0.)];
        Database {
            tables: vec![
                table(
                    "competition_format",
                    &["id", "format", "ai_base_difficulty"],
                    vec![format(1, "single_race"), format(9, "head_to_head")],
                ),
                table(
                    "event",
                    &["id", "competition_format_id", "discipline", "head_to_head"],
                    vec![ints(&[1, 1, 24, 0]), ints(&[2, 1, 24, 1])],
                ),
                table("team_type", &["id", "type"], vec![kind(1, "normal"), kind(3, "primary_key")]),
                table("team", &["id", "team_type_id"], vec![ints(&[10, 3]), ints(&[11, 1])]),
                table(
                    "driver",
                    &["id", "team_id", "favourite_discipline_id"],
                    vec![ints(&[100, 10, 24]), ints(&[101, 11, 24]), ints(&[102, 11, 7])],
                ),
            ],
        }
    }

    const DRIVERS: [Option<i32>; 4] = [Some(100), Some(101), Some(102), None];

    fn race(event: Option<i32>) -> Race<'static> {
        Race { event, format: "single_race", no_team: false }
    }

    #[test]
    fn the_rival_team_and_the_team_mate_are_special() {
        let db = database();
        let special = |event, team_mate| {
            let s = Specials::new(&db, race(event), &DRIVERS, team_mate);
            assert!(!s.is_special(0) && !s.is_special(9));
            (1..=4).filter(|&car| s.is_special(car)).collect::<Vec<_>>()
        };
        // Outside the career: only the primary_key driver.
        assert_eq!(special(None, None), [1]);
        // The team mate in his favourite discipline, and not in another.
        assert_eq!(special(Some(1), Some(2)), [1, 2]);
        assert_eq!(special(Some(1), Some(3)), [1]);
        // A head-to-head leaves the primary_key driver out, not the mate.
        assert!(special(Some(2), None).is_empty());
        assert_eq!(special(Some(2), Some(2)), [2]);
    }

    /// The bonus reaches a car once: his difficulty is the event's plus
    /// 0.5 or 0.25, and a driver who is not special races at the event's.
    #[test]
    fn a_special_driver_gets_the_bonus_exactly_once() {
        use crate::ai_difficulty::Field;
        let db = database();
        let cars = ["a"; 5];
        for (event, mate, more) in [
            (None, None, [0.5, 0., 0., 0.]),
            (Some(1), Some(2), [0.5, 0.25, 0., 0.]),
            (Some(1), Some(1), [0.25, 0., 0., 0.]),
            (Some(2), None, [0.; 4]),
            (Some(2), Some(2), [0., 0.25, 0., 0.]),
        ] {
            let field = Field::new(&db, race(event), 0.3, &cars, &Assists::default(), &DRIVERS, mate);
            let specials = Specials::new(&db, race(event), &DRIVERS, mate);
            for (k, more) in more.into_iter().enumerate() {
                let car = k + 1;
                assert!((field.car(car) - (0.3 + more)).abs() < 1e-6, "{event:?} {mate:?} {car}: {}", field.car(car));
                assert_eq!(specials.is_special(car), more > 0., "{event:?} {mate:?} {car}");
            }
        }
    }

    #[test]
    fn the_log_line_reads_back() {
        for s in [
            Specials::of_cars(&[1, 4], Some(3)),
            Specials::of_cars(&[2], None),
            Specials::of_cars(&[], Some(1)),
        ] {
            let line = s.log_line().unwrap();
            let value = |name: &str| line.split(' ').find_map(|part| part.strip_prefix(name)).unwrap().to_owned();
            assert_eq!(Specials::parse(&value("cars="), &value("team_mate=")).unwrap(), s, "{line}");
        }
        assert_eq!(Specials::default().log_line(), None);
        assert_eq!(Specials::of_cars(&[], Some(0)).log_line(), None);
        assert!(Specials::parse("1,x", "0").is_none());
    }

    /// The shipped `primary_key` team is Ravenwest, whose drivers race the
    /// career's guest cars.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn shipped_primary_key_team() {
        let root = std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT required");
        let db = crate::read_database(Path::new(&root)).unwrap();
        let ids: Vec<Option<i32>> = db.table("driver").unwrap().rows().map(|r| r.int("id")).collect();
        let s = Specials::new(&db, race(None), &ids, None);
        let special: Vec<i32> =
            (1..=ids.len()).filter(|&c| s.is_special(c)).filter_map(|c| ids[c - 1]).collect();
        assert_eq!(special, [489, 490]);
    }
}
