//! Build a mod folder that offers a copy of an installed route as a new track.
//! With `--layout STEM NAME DIR KM`, once per layout, the new track takes the files
//! of each DIR (a converted track folder with one route) and only its database
//! rows from the installed route. Every layout keeps a track folder of its own;
//! the menus group them by the shared `track` row. `--drift STEM` offers a layout
//! for Drift Battle and Drift GP instead of races, `--also-drift STEM` for both.
//! `--career REGION` (1 Europe, 2 USA, 3 Japan) also puts the layouts into the pools
//! of that region's career events and of the global ones.
//! The files are the games' own: the pack stays private under local/.
use grid_formats::{
    database::{self, Database, Row, Table, Value},
    language,
};
use std::{
    fs,
    path::{Path, PathBuf},
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

/// Above the ids of the game and its packs, below DRIG's own rows (8001, 9000).
/// Pack N takes the hundred ids from 7000 + 100 N, so several packs fit together.
const FIRST_ID: i32 = 7000;

fn copy_tree(from: &Path, to: &Path, skip: &dyn Fn(&str) -> bool) -> Result<u64> {
    fs::create_dir_all(to)?;
    let mut bytes = 0;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let name = entry.file_name();
        if skip(&name.to_string_lossy().to_ascii_lowercase()) {
            continue;
        }
        bytes += if entry.file_type()?.is_dir() {
            copy_tree(&entry.path(), &to.join(name), &|_| false)?
        } else {
            fs::copy(entry.path(), to.join(name))?
        };
    }
    Ok(bytes)
}

/// The rows of `name` that `keep` takes, with new consecutive ids and `changes`.
fn copied(db: &Database, first: i32, name: &str, keep: impl Fn(&Row) -> bool, changes: &[(&str, Value)]) -> Result<Table> {
    let table = db.table(name).ok_or(format!("table {name} absent"))?;
    let column = |c: &str| {
        table.columns.iter().position(|have| have == c).ok_or(format!("column {name}.{c} absent"))
    };
    let id = column("id")?;
    let mut rows = Vec::new();
    for (row, values) in table.rows().zip(&table.rows) {
        if matches!(row.int("id"), Some(i) if i >= FIRST_ID) {
            return Err(format!("{name} already holds ids from {FIRST_ID}").into());
        }
        if keep(&row) {
            let mut values = values.clone();
            values[id] = Value::Int(first + rows.len() as i32);
            for (c, value) in changes {
                values[column(c)?] = value.clone();
            }
            rows.push(values);
        }
    }
    if rows.len() > 100 {
        return Err(format!("too many {name} rows for one pack").into());
    }
    if rows.is_empty() {
        return Err(format!("no {name} row to copy").into());
    }
    Ok(Table { name: name.into(), columns: table.columns.clone(), rows })
}

/// A layout as the career sees it.
struct Raced {
    model: i32,
    km: f32,
    slots: usize,
    race: bool,
    drift: bool,
}

/// The start slots of a layout's `grids.pssg`, from the names of its nodes.
fn start_slots(route: &Path) -> Result<usize> {
    let data = fs::read(route.join("grids.pssg"))?;
    let name = b"\0\0\0\x07slot_";
    Ok(data.windows(name.len() + 2).filter(|w| w.starts_with(name) && w[name.len()..].iter().all(u8::is_ascii_digit)).count())
}

/// Rows that put one of `layouts` into every fitting career event of `region` (4: global).
/// Left out are head-to-heads, Le Mans, events of one race, which are about their
/// track, and fields that the start grid has no room for.
fn career_rows(db: &Database, first: i32, region: i32, layouts: &[Raced]) -> Result<Option<Table>> {
    let table = |name: &str| db.table(name).ok_or(format!("table {name} absent"));
    let is = |r: &Row, c: &str| matches!(r.get(c), Some(Value::Bool(true)));
    let tiers: Vec<_> = table("tier")?
        .rows()
        .filter(|t| t.int("career_id") == Some(1) && !is(t, "is_driver_offer_tier") && !is(t, "is_network_tier"))
        .filter(|t| matches!(t.int("career_region_id"), Some(r) if r == region || r == 4))
        .map(|t| t.int("id"))
        .collect();
    let pool = table("event_track_pool")?;
    let column = |c: &str| pool.columns.iter().position(|have| have == c).ok_or(format!("column event_track_pool.{c} absent"));
    let (id, model, laps, order) = (column("id")?, column("track_model_id")?, column("num_laps")?, column("order_index")?);
    let length = |r: &Row| table("track_model").ok()?.rows().find(|m| m.int("id") == r.int("track_model_id"))?.float("length");
    let mut rows = Vec::new();
    for event in table("event")?.rows() {
        let format = event.int("competition_format_id");
        if !tiers.contains(&event.int("tier_id"))
            || is(&event, "head_to_head")
            || is(&event, "use_lemans_selection")
            || event.int("num_competitions").unwrap_or(0) < 2
            || !matches!(format, Some(1 | 3))
        {
            continue;
        }
        let of_event = |t: &'_ Table| t.rows().filter(|r| r.int("event_id") == event.int("id")).count();
        let cars = of_event(table("event_driver")?);
        let fit: Vec<_> = layouts.iter().filter(|l| l.slots >= cars && if format == Some(3) { l.drift } else { l.race }).collect();
        // The event's races are about equally long; the new one keeps their distance.
        let mut races: Vec<_> = pool
            .rows()
            .zip(&pool.rows)
            .filter(|(r, _)| r.int("event_id") == event.int("id"))
            .filter_map(|(r, values)| Some((length(&r)? * r.int("num_laps")? as f32, values)))
            .collect();
        races.sort_by(|a, b| a.0.total_cmp(&b.0));
        if fit.is_empty() || races.is_empty() {
            continue;
        }
        let layout = fit[rows.len() % fit.len()];
        let (distance, like) = races[races.len() / 2];
        let mut values = like.clone();
        values[id] = Value::Int(first + rows.len() as i32);
        values[model] = Value::Int(layout.model);
        values[laps] = Value::Int(((distance / layout.km).round() as i32).clamp(1, 20));
        // An event's first run takes its layouts in this order, one per location.
        values[order] = Value::Int(-1);
        rows.push(values);
    }
    Ok((!rows.is_empty()).then(|| Table { name: pool.name.clone(), columns: pool.columns.clone(), rows }))
}

fn run() -> Result<()> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    // Also whole database and text files holding the new rows, for DRIG up to
    // v0.1.4, which reads no packs. They shadow the game's files, so such a
    // mod conflicts with any other that replaces them.
    let merged = args.last().is_some_and(|a| a == "--merged");
    if merged {
        args.pop();
    }
    let mut layouts = Vec::new();
    while let Some(at) = args.iter().position(|a| a == "--layout") {
        let given: Vec<String> = args.drain(at..args.len().min(at + 5)).skip(1).collect();
        let [stem, name, dir, km] = given.try_into().map_err(|_| "--layout takes STEM NAME DIR KM")?;
        layouts.push((stem, name, PathBuf::from(dir), Some(km.parse::<f32>()?)));
    }
    let mut career = None;
    if let Some(at) = args.iter().position(|a| a == "--career") {
        career = args.drain(at..args.len().min(at + 2)).nth(1).and_then(|r| r.parse().ok()).filter(|r| (1..=3).contains(r));
        if career.is_none() {
            return Err("--career takes 1 (Europe), 2 (USA) or 3 (Japan)".into());
        }
    }
    let (mut drifts, mut both) = (Vec::new(), Vec::new());
    for (option, stems) in [("--drift", &mut drifts), ("--also-drift", &mut both)] {
        while let Some(at) = args.iter().position(|a| a == option) {
            stems.extend(args.drain(at..args.len().min(at + 2)).nth(1));
        }
        if !stems.iter().all(|d| layouts.iter().any(|l| l.0 == *d)) {
            return Err(format!("{option} names no layout").into());
        }
    }
    let [root, route, stem, title, pack, out] = args.as_slice() else {
        return Err("usage: grid-track-pack GAME_ROOT tracks/REGION/TRACK/route_N NEW_STEM TITLE PACK_4_TO_9 local/NEW_MOD_DIR [--layout STEM NAME DIR KM]... [--drift STEM]... [--also-drift STEM]... [--career REGION] [--merged]".into());
    };
    let root = Path::new(root);
    let ["tracks", region, track, leg] = route.split('/').collect::<Vec<_>>()[..] else {
        return Err("route must be tracks/REGION/TRACK/route_N".into());
    };
    if layouts.is_empty() {
        layouts.push((stem.clone(), "Circuit".into(), root.join(format!("tracks/{region}/{track}")), None));
    }
    let plain = |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_');
    if !plain(stem) || !layouts.iter().all(|l| plain(&l.0)) {
        return Err("the new stems take a-z, 0-9 and _".into());
    }
    // 1 to 3 are the original packs' numbers.
    if !matches!(pack.parse(), Ok(4..=9)) {
        return Err("the pack number must be 4 to 9".into());
    }
    let first = FIRST_ID + 100 * pack.parse::<i32>()?;
    let new = |stem: &str| format!("tracks/{region}/{stem}");
    if layouts.iter().any(|l| root.join(new(&l.0)).exists()) || root.join(format!("database/dlc-database-a{pack}.bin")).exists() {
        return Err("the game folder already has this track or pack number".into());
    }
    let out = PathBuf::from(out);
    let parent = out.parent().ok_or("output parent absent")?.canonicalize()?;
    if !parent.starts_with(Path::new("local").canonicalize()?) {
        return Err("output must remain under local/".into());
    }
    let out = parent.join(out.file_name().ok_or("output name absent")?);

    let schema = fs::read(root.join("database/schema.bin"))?;
    let db = database::read(&schema, &fs::read(root.join("database/database.bin"))?)?;
    let is = |r: &Row, c: &str, v: &str| r.text(c).is_some_and(|t| t.eq_ignore_ascii_case(v));
    let model = db
        .table("track_model")
        .ok_or("track_model absent")?
        .rows()
        .find(|r| is(r, "folder_string", region) && is(r, "file_string", track) && is(r, "route_string", leg))
        .ok_or("the route has no track_model row")?;
    let (model_id, track_id) = (model.int("id"), model.int("track_id"));
    let text = |s: &str| Value::Text(s.into());
    let mut tables = vec![copied(&db, first, "track", |r| r.int("id") == track_id, &[("name_string_id", text(stem))])?];
    let (mut models, mut pools): (Option<Table>, Option<Table>) = (None, None);
    let mut names = vec![(format!("db_{stem}"), title.clone())];
    // The event rows of GRID's own drift tracks: eight cars, and the score its virtual rivals start from.
    let drift_rows: Vec<Option<i32>> = ["drift_battle", "drift_gp"]
        .iter()
        .filter_map(|event| {
            let rows = db.table("free_race_track_pool")?.rows();
            rows.filter(|r| is(r, "name", event) && r.int("max_cars") == Some(8)).map(|r| r.int("id")).next()
        })
        .collect();
    if !(drifts.is_empty() && both.is_empty()) && drift_rows.len() != 2 {
        return Err("the game has no drift events to copy".into());
    }
    let mut raced = Vec::new();
    for (stem, name, dir, km) in &layouts {
        let (races, drift) = (!drifts.contains(stem), drifts.contains(stem) || both.contains(stem));
        let layout = format!("{stem}_0");
        let next = |t: &Option<Table>| first + t.as_ref().map_or(0, |t| t.rows.len() as i32);
        let id = next(&models);
        let mut changes = vec![
            ("file_string", text(stem)),
            ("name_string_id", text(&layout)),
            ("minimap_file_string", text(&layout)),
            ("track_id", Value::Int(first)),
        ];
        changes.extend(km.map(|km| ("length", Value::Float(km))));
        let model = copied(&db, id, "track_model", |r| r.int("id") == model_id, &changes)?;
        let pool = copied(
            &db,
            next(&pools),
            "free_race_track_pool",
            |r| drift && drift_rows.contains(&r.int("id")) || races && r.int("track_model_id") == model_id,
            &[("track_model_id", Value::Int(id))],
        )?;
        for (all, more) in [(&mut models, model), (&mut pools, pool)] {
            match all {
                Some(all) => all.rows.extend(more.rows),
                None => *all = Some(more),
            }
        }
        names.push((format!("db_{layout}"), name.clone()));
        if let (Some(_), Some(km)) = (career, km) {
            raced.push(Raced { model: id, km: *km, slots: start_slots(&dir.join(leg))?, race: races, drift });
        }
    }
    let events = match career {
        Some(region) => career_rows(&db, first, region, &raced)?,
        None => None,
    };
    let entered = events.as_ref().map_or(0, |t| t.rows.len());
    tables.extend(models.into_iter().chain(pools).chain(events));
    if tables.iter().any(|t| t.rows.len() > 100) {
        return Err("too many rows for one pack".into());
    }
    let rows = Database { tables };
    let bytes = database::write(&schema, &rows)?;
    let again = database::read(&schema, &bytes)?;
    for table in &rows.tables {
        if again.table(&table.name).map(|t| &t.rows) != Some(&table.rows) {
            return Err("the written database reads back differently".into());
        }
    }
    let names: Vec<_> = names.iter().map(|(id, name)| (id.as_str(), name.as_str())).collect();
    let texts = language::write(&names);
    language::read(&texts)?;

    fs::create_dir(&out)?;
    fs::create_dir(out.join("database"))?;
    fs::write(out.join(format!("database/dlc-database-a{pack}.bin")), bytes)?;
    fs::create_dir(out.join("language"))?;
    for code in ["eng", "use", "fre", "ger", "ita", "spa", "jpn"] {
        fs::write(out.join(format!("language/language_{code}_dlc_{pack}.lng")), &texts)?;
    }
    if merged {
        let mut whole = db.clone();
        for table in &rows.tables {
            let have = whole.tables.iter_mut().find(|t| t.name == table.name).ok_or("table absent")?;
            have.rows.extend(table.rows.iter().cloned());
        }
        fs::write(out.join("database/database.bin"), database::write(&schema, &whole)?)?;
        for code in ["eng", "use", "fre", "ger", "ita", "spa"] {
            let file = format!("language/language_{code}.lng");
            if !root.join(&file).is_file() {
                continue;
            }
            let have = language::read(&fs::read(root.join(&file))?)?;
            let mut all: Vec<_> = have.ids().filter_map(|id| Some((id, have.get(id)?))).collect();
            all.extend(&names);
            all.sort_unstable();
            fs::write(out.join(file), language::write(&all))?;
        }
    }
    // Per layout the track's shared files, then its one route.
    let mut size = 0;
    for (stem, _, source, _) in &layouts {
        let new = out.join(new(stem));
        size += copy_tree(source, &new, &|n| n.starts_with("route_"))?;
        size += copy_tree(&source.join(leg), &new.join(leg), &|_| false)?;
    }
    println!(
        "pack a{pack}: \"{title}\", {} layouts with the rows of {route}, {} Race Day pools, {entered} career events, {} MB copied",
        layouts.len(),
        rows.tables[2].rows.len(),
        size / 1_000_000
    );
    Ok(())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("grid-track-pack: {error}");
        std::process::exit(1);
    }
}
