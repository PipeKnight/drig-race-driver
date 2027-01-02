// The player's own career events: one mod with a database pack, built from
// `events.json` inside it. DRIG lists its events as a line of their own under
// GRID World > Race Events (docs/DLC_PACKS.md section 4.2). The list names
// tracks by folder, because their numbers change when a track is installed anew.
use crate::install;
use grid_formats::{
    database::{self, Database, Row, Table, Value},
    language::{self, Language},
};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, fs, path::Path};

/// The mod's folder.
pub const FOLDER: &str = "my-events";
const FILE: &str = "events.json";
/// Above the ids of the added tracks (7400 to 7999) and of DRIG's own rows (from 8001).
const FIRST_ID: i32 = 20_000;
/// Rows of one event in a table: its number times this, from [`FIRST_ID`].
const STEP: i32 = 100;
/// GRID's longest events have five races.
pub const MOST_RACES: usize = 5;
/// Cars on the grid; every added layout has this many start slots.
const FIELD: usize = 12;

type Result<T> = std::result::Result<T, String>;

#[derive(Serialize, Deserialize, Clone, Default, PartialEq, Debug)]
pub struct Events {
    /// The number of the next new event. None is used twice: a saved career knows events by it.
    next: i32,
    pub list: Vec<Event>,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Event {
    /// `None` until it is saved for the first time.
    pub number: Option<i32>,
    pub name: String,
    /// The GRID event whose cars, opponents and rules it takes.
    pub like: i32,
    pub prize: i32,
    pub races: Vec<Race>,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Race {
    /// `tracks/europe/dubai_3/route_0`
    pub route: String,
    /// Shown also when the track is no longer installed.
    pub title: String,
    pub laps: i32,
}

/// A GRID event that can be copied.
pub struct Template {
    pub id: i32,
    pub name: String,
    pub kind: String,
    pub drift: bool,
    pub cars: Vec<String>,
    pub prize: i32,
}

/// A layout that events can use.
pub struct Course {
    model: i32,
    pub route: String,
    pub place: String,
    pub name: String,
    pub km: f32,
    pub race: bool,
    pub drift: bool,
    /// From a mod, not GRID's own.
    pub added: bool,
}

impl Course {
    pub fn fits(&self, drift: bool) -> bool {
        if drift { self.drift } else { self.race }
    }
}

/// What the installed GRID offers.
pub struct Game {
    schema: Vec<u8>,
    db: Database,
    pub templates: Vec<Template>,
    courses: Vec<Course>,
}

fn rows<'a>(db: &'a Database, table: &str) -> impl Iterator<Item = Row<'a>> + use<'a> {
    db.table(table).into_iter().flat_map(Table::rows)
}

fn named(texts: &Language, key: Option<&str>) -> String {
    let key = key.unwrap_or_default();
    texts.get(&format!("db_{key}")).map(str::trim).filter(|t| !t.is_empty()).unwrap_or(key).to_owned()
}

fn on(row: &Row, column: &str) -> bool {
    row.int(column) == Some(1)
}

fn courses(db: &Database, texts: &Language, added: bool) -> Vec<Course> {
    let offers = |model: Option<i32>, fits: &dyn Fn(&Row) -> bool| {
        rows(db, "free_race_track_pool").any(|r| r.int("track_model_id") == model && fits(&r))
    };
    rows(db, "track_model")
        .filter(|m| m.int("track_type_id") == Some(1)) // no mountain road, derby or freestyle arena
        .filter_map(|m| {
            let id = m.int("id");
            let route = format!("tracks/{}/{}/{}", m.text("folder_string")?, m.text("file_string")?, m.text("route_string")?);
            let place = rows(db, "track").find(|t| t.int("id") == m.int("track_id"));
            Some(Course {
                model: id?,
                route: route.to_lowercase(),
                place: named(texts, place.and_then(|t| t.text("name_string_id"))),
                name: named(texts, m.text("name_string_id")),
                km: m.float("length")?,
                race: offers(id, &|r| r.int("max_cars") == Some(FIELD as i32)),
                drift: offers(id, &|r| r.text("name") == Some("drift_battle")),
                added,
            })
        })
        .filter(|c| c.race || c.drift)
        .collect()
}

fn templates(db: &Database, texts: &Language) -> Vec<Template> {
    let career: BTreeSet<_> = rows(db, "tier")
        .filter(|t| t.int("career_id") == Some(1) && !on(t, "is_driver_offer_tier") && !on(t, "is_network_tier"))
        .map(|t| t.int("id"))
        .collect();
    let car = |id: Option<i32>| {
        let car = rows(db, "vehicle").find(|v| v.int("id") == id)?;
        let model = rows(db, "vehicle_model").find(|m| m.int("id") == car.int("vehicle_model_id"))?;
        Some(named(texts, model.text("name_string_id")))
    };
    let mut out: Vec<_> = rows(db, "event")
        // 1 is a race, 3 a drift battle. The others need tracks or rules of their own.
        .filter(|e| career.contains(&e.int("tier_id")) && matches!(e.int("competition_format_id"), Some(1 | 3)))
        .filter(|e| !on(e, "head_to_head") && !on(e, "use_lemans_selection"))
        .filter_map(|e| {
            let of_event = |r: &Row| r.int("event_id") == e.int("id");
            let cars: BTreeSet<_> = rows(db, "event_vehicle").filter(of_event).filter_map(|r| car(r.int("vehicle_id"))).collect();
            let kind = rows(db, "discipline").find(|d| d.int("id") == e.int("discipline"));
            Some(Template {
                id: e.int("id")?,
                name: named(texts, e.text("name_string_id")),
                kind: named(texts, kind.and_then(|d| d.text("name_string_id"))).replace('_', " "),
                drift: e.int("competition_format_id") == Some(3),
                cars: cars.into_iter().collect(),
                prize: e.int("prize_money_for_first")?,
            })
        })
        .collect();
    out.sort_by(|a, b| (a.drift, &a.kind, &a.name).cmp(&(b.drift, &b.kind, &b.name)));
    out
}

impl Game {
    pub fn read(grid: &Path) -> Result<Self> {
        let file = |name: &str| fs::read(grid.join(name)).map_err(|e| format!("{name}: {e}"));
        let schema = file("database/schema.bin")?;
        let db = database::read(&schema, &file("database/database.bin")?).map_err(|e| format!("database.bin: {e:?}"))?;
        let texts = language::read(&file("language/language_eng.lng")?).map_err(|e| format!("language_eng.lng: {e:?}"))?;
        Ok(Self { templates: templates(&db, &texts), courses: courses(&db, &texts, false), schema, db })
    }

    pub fn template(&self, id: i32) -> Option<&Template> {
        self.templates.iter().find(|t| t.id == id)
    }

    /// The layouts of the installed mods, then GRID's own, by place.
    pub fn courses(&self, drig: &Path) -> Vec<Course> {
        let mut out = Vec::new();
        for item in install::list(drig, Path::new("")).iter().filter(|i| i.name != FOLDER) {
            let folder = install::mods(drig).join(&item.name);
            let read = |name: String| fs::read(folder.join(name)).ok();
            let db = read(format!("database/dlc-database-a{}.bin", item.pack)).and_then(|b| database::read(&self.schema, &b).ok());
            let texts = read(format!("language/language_eng_dlc_{}.lng", item.pack)).and_then(|b| language::read(&b).ok());
            if let Some(db) = db {
                out.extend(courses(&db, &texts.unwrap_or_default(), true));
            }
        }
        out.extend(self.courses.iter().map(|c| Course { place: c.place.clone(), name: c.name.clone(), route: c.route.clone(), ..*c }));
        out.sort_by(|a, b| (!a.added, &a.place).cmp(&(!b.added, &b.place)));
        out
    }

    /// Copies of a table's rows, each changed by `change(column, number of the copy)`.
    fn copied(&self, name: &str, pick: impl Fn(&Row) -> bool, most: usize, change: impl Fn(&str, i32) -> Option<Value>) -> Result<Table> {
        let table = self.db.table(name).ok_or(format!("GRID's database has no table {name}"))?;
        let picked = table.rows().zip(&table.rows).filter(|(r, _)| pick(r)).take(most);
        let rows: Vec<Vec<Value>> = picked
            .enumerate()
            .map(|(i, (_, values))| {
                values.iter().zip(&table.columns).map(|(v, c)| change(c, i as i32).unwrap_or_else(|| v.clone())).collect()
            })
            .collect();
        if rows.is_empty() {
            return Err(format!("GRID's table {name} lacks the rows to copy"));
        }
        Ok(Table { name: name.into(), columns: table.columns.clone(), rows })
    }

    /// The pack's rows and texts. Races on tracks that are not there are left out, and so is an event without races.
    fn pack(&self, events: &Events, courses: &[Course]) -> Result<(Database, Vec<(String, String)>)> {
        let (mut tables, mut texts): (Vec<Table>, _) = (Vec::new(), Vec::new());
        let mut add = |table: Table| match tables.iter_mut().find(|t| t.name == table.name) {
            Some(have) => have.rows.extend(table.rows),
            None => tables.push(table),
        };
        for (order, event) in events.list.iter().enumerate() {
            let template = self.template(event.like).ok_or(format!("{}: GRID has no event {}", event.name, event.like))?;
            let number = event.number.ok_or("an event without a number")?;
            let (id, first) = (FIRST_ID + number, FIRST_ID + number * STEP);
            let races: Vec<_> = (event.races.iter())
                .filter_map(|r| Some((courses.iter().find(|c| c.route == r.route && c.fits(template.drift))?.model, r.laps)))
                .collect();
            if races.is_empty() {
                continue;
            }
            let key = format!("my_events_{number}");
            let int = |v: i32| Some(Value::Int(v));
            if texts.is_empty() {
                // One tier is one line in the menu. DRIG makes it a region of its own, open to every team.
                let tier = self.db.table("event").and_then(|t| t.rows().find(|e| e.int("id") == Some(event.like))?.int("tier_id"));
                add(self.copied("tier", |t| t.int("id") == tier, 1, |c, _| match c {
                    "id" => int(FIRST_ID),
                    "career_rank_id" => int(1), // the rookies' opponents, as the original packs have
                    "name_string_id" => Some(Value::Text("my_events".into())),
                    _ => None,
                })?);
                texts.push(("db_my_events".to_owned(), "MY EVENTS".to_owned()));
            }
            add(self.copied("event", |e| e.int("id") == Some(event.like), 1, |c, _| match c {
                "id" => int(id),
                "tier_id" => int(FIRST_ID),
                "name_string_id" => Some(Value::Text(key.clone())),
                "num_competitions" => int(races.len() as i32),
                "order_index" => int(order as i32),
                "prize_money_for_first" => int(event.prize.max(1)), // DRIG replaces 0 by a prize of its own
                _ => None,
            })?);
            for (table, most) in [("event_driver", FIELD), ("event_vehicle", STEP as usize)] {
                add(self.copied(table, |r| r.int("event_id") == Some(event.like), most, |c, i| match c {
                    "id" => int(first + i),
                    "event_id" => int(id),
                    _ => None,
                })?);
            }
            for (i, (model, laps)) in races.into_iter().enumerate() {
                add(self.copied("event_track_pool", |r| r.int("event_id") == Some(event.like), 1, |c, _| match c {
                    "id" => int(first + i as i32),
                    "event_id" => int(id),
                    "track_model_id" => int(model),
                    "num_laps" => int(laps),
                    "time_limit_seconds" => int(0),
                    "order_index" => int(i as i32),
                    _ => None,
                })?);
            }
            texts.push((format!("db_{key}"), event.name.trim().to_owned()));
        }
        Ok((Database { tables }, texts))
    }
}

/// The events in DRIG; none when there is no such mod.
pub fn load(drig: &Path) -> Result<Events> {
    match fs::read(install::mods(drig).join(FOLDER).join(FILE)) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Events::default()),
        read => serde_json::from_slice(&read.map_err(|e| e.to_string())?).map_err(|e| format!("{FILE}: {e}")),
    }
}

/// Writes the events' mod into DRIG in place of the one there. `work` is a folder for the unfinished mod.
pub fn save(game: &Game, drig: &Path, work: &Path, mut events: Events) -> Result<Events> {
    for event in &mut events.list {
        event.number.get_or_insert_with(|| {
            events.next += 1;
            events.next
        });
    }
    let (new, previous) = (work.join("new").join(FOLDER), work.join("previous"));
    if events.list.is_empty() {
        install::remove(drig, &previous, FOLDER).map_err(|e| e.to_string())?;
        return Ok(Events::default());
    }
    let pack = install::pack_for(&install::list(drig, Path::new("")), FOLDER)
        .ok_or("the events need one of DRIG's six places for added content: remove a track first")?;
    let (rows, texts) = game.pack(&events, &game.courses(drig))?;
    let bytes = database::write(&game.schema, &rows).map_err(|e| format!("the events' database: {e:?}"))?;
    let texts: Vec<_> = texts.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    let write = || {
        if new.exists() {
            fs::remove_dir_all(&new)?;
        }
        for folder in ["database", "language"] {
            fs::create_dir_all(new.join(folder))?;
        }
        fs::write(new.join(format!("database/dlc-database-a{pack}.bin")), &bytes)?;
        for code in ["eng", "use", "fre", "ger", "ita", "spa", "jpn"] {
            fs::write(new.join(format!("language/language_{code}_dlc_{pack}.lng")), language::write(&texts))?;
        }
        fs::write(new.join(FILE), serde_json::to_vec_pretty(&events)?)?;
        install::install(drig, &previous, &new, FOLDER)
    };
    write().map_err(|e| e.to_string())?;
    Ok(events)
}

/// Builds the events anew after a track was installed or removed.
pub fn refresh(grid: &Path, drig: &Path, work: &Path) -> Result<()> {
    let events = load(drig)?;
    if !events.list.is_empty() {
        save(&Game::read(grid)?, drig, work, events)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// Needs GRID (TRACK_CONVERTER_GRID). The added tracks are packs without folders of a real track.
    #[test]
    #[ignore = "reads the installed game"]
    fn events_follow_the_tracks() {
        if install::running() {
            return; // installing refuses while a game is open
        }
        let game = Game::read(&PathBuf::from(std::env::var("TRACK_CONVERTER_GRID").unwrap())).unwrap();
        let base = std::env::temp_dir().join(format!("track-converter-events-{}", std::process::id()));
        let (drig, work) = (base.join("drig"), base.join("work"));
        // A mod `paris` whose layouts are copies of Donington's rows.
        let paris = |first: i32, stems: &[&str]| {
            let folder = install::mods(&drig).join("paris");
            let _ = fs::remove_dir_all(&folder);
            let mut tables: Vec<Table> = Vec::new();
            for (i, stem) in stems.iter().enumerate() {
                let id = Some(Value::Int(first + i as i32));
                for (name, key) in [("track_model", "id"), ("free_race_track_pool", "track_model_id")] {
                    let table = game.copied(name, |r| r.int(key) == Some(12), 1, |c, _| match c {
                        "id" | "track_model_id" => id.clone(),
                        "file_string" => Some(Value::Text((*stem).into())),
                        _ => None,
                    });
                    match tables.iter_mut().find(|t| t.name == name) {
                        Some(have) => have.rows.extend(table.unwrap().rows),
                        None => tables.push(table.unwrap()),
                    }
                }
            }
            fs::create_dir_all(folder.join("database")).unwrap();
            fs::write(folder.join("database/dlc-database-a4.bin"), database::write(&game.schema, &Database { tables }).unwrap()).unwrap();
        };
        let built = || {
            let folder = install::mods(&drig).join(FOLDER);
            let pack = install::list(&drig, Path::new("")).into_iter().find(|i| i.name == FOLDER).unwrap().pack;
            let db = database::read(&game.schema, &fs::read(folder.join(format!("database/dlc-database-a{pack}.bin"))).unwrap()).unwrap();
            let texts = language::read(&fs::read(folder.join(format!("language/language_eng_dlc_{pack}.lng"))).unwrap()).unwrap();
            (pack, db, texts)
        };
        let models = |db: &Database| rows(db, "event_track_pool").map(|r| r.int("track_model_id").unwrap()).collect::<Vec<_>>();
        let route = |stem: &str| format!("tracks/europe/{stem}/route_0");
        let race = |stem: &str, laps| Race { route: route(stem), title: stem.into(), laps };

        // GRID's own: races on circuits only, drift battles only where Race Day has them.
        let donington = game.courses.iter().find(|c| c.route == route("donington")).unwrap();
        assert!((donington.race, donington.drift, donington.added) == (true, false, false) && donington.place == "Donington Park");
        assert!(game.courses.iter().all(|c| !c.route.contains("haruna") && !c.route.contains("frontend")));
        assert!(game.courses.iter().any(|c| c.drift));
        assert!(game.templates.iter().any(|t| t.drift) && game.templates.iter().all(|t| !t.cars.is_empty() && !t.name.is_empty()));
        let tuned = game.templates.iter().find(|t| t.id == 48).unwrap();
        assert!(!tuned.drift && tuned.cars.iter().any(|c| c.eq_ignore_ascii_case("supra")), "{:?}", tuned.cars);

        paris(7400, &["paris", "paris_1"]);
        let event = |name: &str, like, races| Event { number: None, name: name.into(), like, prize: 5000, races };
        let list = vec![event("One", 48, vec![race("paris_1", 3), race("donington", 2)]), event("Two", 7, vec![race("paris", 1)])];
        let saved = save(&game, &drig, &work, Events { next: 0, list }).unwrap();
        assert_eq!(saved, load(&drig).unwrap());
        let (pack, db, texts) = built();
        assert_eq!((pack, models(&db)), (5, vec![7401, 12, 7400]));
        assert_eq!((texts.get("db_my_events"), texts.get("db_my_events_1"), texts.get("db_my_events_2")), (Some("MY EVENTS"), Some("One"), Some("Two")));
        let events: Vec<_> = rows(&db, "event").map(|e| (e.int("id").unwrap(), e.int("num_competitions").unwrap())).collect();
        assert_eq!((events, rows(&db, "tier").count()), (vec![(20_001, 2), (20_002, 1)], 1));
        // GRID's event 7 has 20 drivers.
        assert!([20_001, 20_002].iter().all(|id| rows(&db, "event_driver").filter(|r| r.int("event_id") == Some(*id)).count() == FIELD));
        for table in &db.tables {
            let ids: Vec<_> = table.rows().filter_map(|r| r.int("id")).collect();
            assert_eq!(ids.iter().collect::<BTreeSet<_>>().len(), ids.len(), "{}", table.name);
        }

        // Installed anew under other numbers and without one layout: the event follows, the other waits.
        paris(7460, &["paris_1"]);
        let again = |events| save(&game, &drig, &work, events).unwrap();
        again(load(&drig).unwrap());
        let (_, db, _) = built();
        assert_eq!((models(&db), rows(&db, "event").count()), (vec![7460, 12], 1));
        assert_eq!(load(&drig).unwrap(), saved);
        // Without any race left the list stays.
        let mut last = saved.clone();
        last.list.remove(0);
        again(last);
        assert_eq!((rows(&built().1, "event").count(), load(&drig).unwrap().list.len()), (0, 1));
        // A new event never takes the number of a deleted one, and the last one takes the mod with it.
        let mut more = load(&drig).unwrap();
        more.list = vec![event("Three", 48, vec![race("donington", 2)])];
        assert_eq!(again(more.clone()).list[0].number, Some(3));
        more.list.clear();
        again(more);
        assert!(!install::mods(&drig).join(FOLDER).exists() && install::mods(&drig).join("paris").exists());
        fs::remove_dir_all(base).unwrap();
    }
}
