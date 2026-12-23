//! The skills an AI driver races with [D]: `driver.ai_driver_id` names a row of
//! the installed game's `ai_driver` table (0x409600, 0x407450), whose eight
//! columns feed the difficulty mappings (docs/AI_DRIVER_PORT.md "Per-driver
//! characteristics"). A car without a driver has no row: 1.0 everywhere, as the
//! original's human record.
use grid_formats::database::Database;
use std::{collections::BTreeMap, path::Path};

/// The `ai_driver` columns in the original's order (the names at 0xDA83E8).
const COLUMNS: [&str; 8] = [
    "Aggression",
    "Control",
    "Mistakes",
    "Reaction",
    "Variance",
    "Speed_In",
    "Speed_Out",
    "Virtual_Performance",
];

/// One driver's skills by lower-case column name.
pub type Skills = BTreeMap<String, f32>;

/// The skills of `driver.id`; `None` without a driver or an `ai_driver` row.
pub fn of_driver(db: &Database, driver: i32) -> Option<Skills> {
    let row = |table: &str, id: i32| db.table(table)?.rows().find(|r| r.int("id") == Some(id));
    let skills = row("ai_driver", row("driver", driver)?.int("ai_driver_id")?)?;
    COLUMNS
        .iter()
        .map(|&name| Some((name.to_ascii_lowercase(), skills.float(name)?.clamp(0., 1.))))
        .collect()
}

/// The skills of a race's cars; car 0 is the player.
#[derive(Clone, Debug, Default)]
pub struct Field {
    /// Opponent k (car k + 1): its driver's id and skills.
    drivers: Vec<Option<(i32, Skills)>>,
    /// The optional characteristics file: row k serves car k, cyclically,
    /// when the car has no driver.
    file: Vec<Skills>,
}

impl Field {
    /// Opponent k's `driver.id` in car order, and the characteristics file.
    pub fn load(
        root: &Path,
        drivers: &[Option<i32>],
        file: Option<&Path>,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let file = match file {
            Some(path) => {
                crate::ai_driver::read_characteristics(&grid_formats::game_fs::read_to_string(path)?)?
            }
            None => Vec::new(),
        };
        Self::with_file(root, drivers, file)
    }

    /// The same with the file's rows already read.
    pub fn with_file(
        root: &Path,
        drivers: &[Option<i32>],
        file: Vec<Skills>,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let drivers = if drivers.iter().any(Option::is_some) {
            let db = crate::read_database(root)?;
            drivers.iter().map(|d| Some(((*d)?, of_driver(&db, (*d)?)?))).collect()
        } else {
            Vec::new()
        };
        Ok(Self { drivers, file })
    }

    /// The same with every skill of the special drivers at 1.0 (0x407450).
    pub fn with_specials(mut self, specials: &crate::ai_teams::Specials) -> Self {
        for (k, driver) in self.drivers.iter_mut().enumerate() {
            if let Some((_, skills)) = driver.as_mut().filter(|_| specials.is_special(k + 1)) {
                skills.values_mut().for_each(|value| *value = 1.);
            }
        }
        self
    }

    /// Skill `name` of `car`; 1.0 when nothing names it.
    pub fn value(&self, car: usize, name: &str) -> f32 {
        self.row(car).and_then(|skills| skills.get(name).copied()).unwrap_or(1.)
    }

    fn row(&self, car: usize) -> Option<&Skills> {
        let own = car.checked_sub(1).and_then(|k| self.drivers.get(k)?.as_ref());
        own.map(|(_, skills)| skills).or_else(|| self.file.get(car % self.file.len().max(1)))
    }

    /// One row for each of `cars` cars (empty: 1.0 everywhere).
    pub fn rows(&self, cars: usize) -> Vec<Skills> {
        (0..cars).map(|car| self.row(car).cloned().unwrap_or_default()).collect()
    }

    /// The log line of a field of `opponents` cars, with the driver ids a
    /// log replay needs (0 = none); `None` when every skill is 1.0.
    pub fn log_line(&self, opponents: usize) -> Option<String> {
        let ids: Vec<i32> = (0..opponents)
            .map(|k| self.drivers.get(k).and_then(|d| d.as_ref()).map_or(0, |d| d.0))
            .collect();
        let named = ids.iter().filter(|&&id| id > 0).count();
        if named > 0 {
            let ids: Vec<String> = ids.iter().map(i32::to_string).collect();
            return Some(format!(
                "drive_ai_characteristics drivers={named} source=database ids={}",
                ids.join(",")
            ));
        }
        (!self.file.is_empty()).then(|| {
            format!("drive_ai_characteristics drivers={} source=private-table", self.file.len())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use grid_formats::database::{Table, Value};

    fn skills(value: f32) -> Skills {
        COLUMNS.iter().map(|n| (n.to_ascii_lowercase(), value)).collect()
    }

    #[test]
    fn a_driver_reads_the_ai_row_it_names() {
        let mut columns = vec!["id".to_string()];
        columns.extend(COLUMNS.map(String::from));
        let row = |id: i32, v: f32| {
            let mut row = vec![Value::Int(id)];
            row.extend((0..8).map(|k| Value::Float(v + k as f32 * 0.01)));
            row
        };
        let db = Database {
            tables: vec![
                Table {
                    name: "driver".into(),
                    columns: vec!["id".into(), "ai_driver_id".into()],
                    rows: vec![
                        vec![Value::Int(7), Value::Int(2)],
                        vec![Value::Int(8), Value::Int(0)],
                    ],
                },
                Table { name: "ai_driver".into(), columns, rows: vec![row(1, 0.1), row(2, 0.5)] },
            ],
        };
        let own = of_driver(&db, 7).unwrap();
        assert_eq!(own.len(), 8);
        assert_eq!(own["aggression"], 0.5);
        assert!((own["virtual_performance"] - 0.57).abs() < 1e-6);
        assert!(of_driver(&db, 8).is_none(), "no ai_driver row");
        assert!(of_driver(&db, 9).is_none(), "no driver");
    }

    #[test]
    fn a_car_takes_its_driver_then_the_file_then_full_skill() {
        let field = Field {
            drivers: vec![Some((35, skills(0.3))), None],
            file: vec![skills(1.), skills(0.8), skills(0.6)],
        };
        let speed = |f: &Field, car| f.value(car, "speed_in");
        assert_eq!([0, 1, 2, 3, 4].map(|car| speed(&field, car)), [1., 0.3, 0.6, 1., 0.8]);
        assert_eq!(
            field.log_line(2).unwrap(),
            "drive_ai_characteristics drivers=1 source=database ids=35,0"
        );
        let rows = field.rows(5);
        assert_eq!([0, 1, 2, 3, 4].map(|car: usize| rows[car]["speed_in"]), [1., 0.3, 0.6, 1., 0.8]);
        // A special driver has every skill, whatever his row says; the log
        // still names him.
        let field = Field { drivers: vec![Some((35, skills(0.3))), Some((36, skills(0.4)))], file: Vec::new() }
            .with_specials(&crate::ai_teams::Specials::of_cars(&[2], None));
        assert_eq!([1, 2].map(|car| speed(&field, car)), [0.3, 1.]);
        assert!(COLUMNS.iter().all(|n| field.value(2, &n.to_ascii_lowercase()) == 1.));
        assert!(field.log_line(2).unwrap().ends_with("ids=35,36"));
        let none = Field::default();
        assert_eq!([0, 1, 5].map(|car| speed(&none, car)), [1.; 3]);
        assert_eq!(none.log_line(5), None);
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn every_shipped_driver_has_skills() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT required"));
        let db = crate::read_database(&root).unwrap();
        let ids: Vec<i32> = db.table("driver").unwrap().rows().filter_map(|r| r.int("id")).collect();
        assert_eq!(ids.len(), 703);
        let speeds: std::collections::BTreeSet<u32> =
            ids.iter().map(|&id| of_driver(&db, id).unwrap()["speed_in"].to_bits()).collect();
        assert!(speeds.len() > 3, "the drivers differ");
        let field = Field::load(&root, &[Some(ids[0]), None], None).unwrap();
        assert_eq!(field.value(1, "speed_in"), of_driver(&db, ids[0]).unwrap()["speed_in"]);
        assert_eq!(field.value(2, "speed_in"), 1.);
    }
}
