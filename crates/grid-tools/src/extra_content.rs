//! Extra content: cars and tracks that the original's game mode does not offer
//! (backlog rows 138, 828 and 861, docs/DLC_PACKS.md, docs/CUT_CONTENT.md).
//!
//! The player's [`Content`] decides: the original game, also the downloadable
//! packs of the player's own folder, or also what the original holds without
//! offering it (the default on computers, owner, 29 December 2026). For the
//! original game, and for packs without one, nothing here runs and every reader
//! sees the original's files. That is also so in every program that does not call
//! [`install`], such as the headless races. Otherwise [`apply`] changes the
//! database after it is read:
//! - rows of the packs (`database/dlc-database-aN.bin`, in the game folder or the
//!   mods folder), without the cars and tracks whose files are missing or cut off
//!   ([`report`] names them);
//! - every extra car (a pack's car and, with [`Content::All`], a car of the base
//!   game that counts as a model, is not for sale and has its folder: the Porsche
//!   911 GT3) gets a price, a place in the career events of its class and, where
//!   it has none, a Race Day discipline;
//! - with [`Content::All`], a layout that no career event uses joins the events
//!   of its closest sibling (row 841), and the events of Europe, America and
//!   Japan score with their region's points tables (row 836).
//!
//! No car is named here: the rules read the database only. Prices and places
//! are AUTHORED, because the original holds none for these cars. A pack may also
//! hold cars without any database row (the V8 pack); their rows are data of our
//! own, `data/extra_rows.tsv`, used only when the player has the cars.
use grid_formats::database::{Database, Table, Value};
use grid_formats::{ai, audio_car_setup, audio_dictionary, binxml, game_fs, language::Language, xml_document};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError, RwLock};

/// Pack numbers looked for (`dlc-database-a1.bin`…; the original's
/// `system/dlc_data.xml` lists 0 to 9).
const PACKS: std::ops::RangeInclusive<u32> = 1..=9;
/// Tables taken from a pack.
const MERGED: [&str; 18] = [
    "country", "driver", "event", "event_driver", "event_track_pool", "event_vehicle", "free_race_restrictions",
    "free_race_track_pool", "manufacturer", "team", "tier", "track", "track_model", "vehicle", "vehicle_interior",
    "vehicle_livery", "vehicle_model", "world_record",
];
/// `tier.career_region_id` of the extra championships
/// ([`crate::career::Region::Extra`]); the game's own regions are 1 to 5.
pub const EXTRA_REGION: i32 = 6;
/// Cars of a championship race: the size of the career's circuit fields.
const FIELD: usize = 12;
/// Rows of our own for pack cars that have none (its header explains the form).
const OWN_ROWS: &str = include_str!("../data/extra_rows.tsv");
/// First id of a track pool that [`OWN_ROWS`] copies; its rows refer to it.
const FIRST_OWN_POOL: i32 = 8001;
/// `event_driver.event_id` of a driver who belongs to a livery wherever it races.
pub const NO_EVENT: i32 = -1;
/// Ids of the rows made here start above every id of the game and the packs.
const FIRST_OWN_ID: i32 = 9000;

/// What the game offers beyond the original (`[game] extra_content`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Content {
    Off,
    /// The downloadable packs that the player has.
    Packs,
    /// These, and what the original holds without offering it (docs/CUT_CONTENT.md).
    All,
}

impl Default for Content {
    /// Packs are a desktop feature so far.
    fn default() -> Self {
        if cfg!(target_os = "android") { Self::Off } else { Self::All }
    }
}

impl Content {
    pub const ALL: [Self; 3] = [Self::Off, Self::Packs, Self::All];

    /// Its value in the settings file.
    pub fn name(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Packs => "packs",
            Self::All => "on",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.name() == name)
    }
}

/// A pack that was found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pack {
    /// Its name in its own texts, else its number.
    pub name: String,
    pub cars: usize,
    /// The places of its tracks.
    pub tracks: Vec<String>,
    /// Folders of the cars and tracks left out: files missing or cut off.
    pub left_out: Vec<String>,
}

/// What a start found of the packs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub packs: Vec<Pack>,
    /// Pack databases that cannot be read.
    pub damaged: Vec<String>,
}

/// The cars and routes that one pack's database names, before any is left out.
#[derive(Debug, Default)]
struct Named {
    /// `tier.name_string_id`: the pack's name.
    tier: Option<String>,
    /// `vehicle.file_string` and the row's id.
    cars: BTreeMap<String, i32>,
    routes: BTreeSet<String>,
    /// The cars that the other tables refer to (`vehicle_id`).
    uses: BTreeSet<i32>,
}

impl Named {
    fn of(tables: &[Table]) -> Self {
        let rows = |name: &'static str| tables.iter().filter(move |t| t.name == name).flat_map(Table::rows);
        let tier = rows("tier").find_map(|t| t.text("name_string_id").map(str::to_owned));
        let cars = rows("vehicle").filter_map(|v| Some((v.text("file_string")?.to_ascii_lowercase(), v.int("id")?)));
        Self {
            tier,
            cars: cars.collect(),
            routes: rows("track_model").map(|r| route_folder(&r)).collect(),
            uses: tables.iter().flat_map(Table::rows).filter_map(|r| r.int("vehicle_id")).collect(),
        }
    }

    /// One entry for each pack. A pack's rows may lie in more than one database
    /// (`dlc-database-a9` holds most cars of `a2` [O]): a database without a name
    /// gives its cars to the pack whose rows refer to them. Of the rest only what
    /// is `installed` counts.
    fn join(all: Vec<Self>, installed: impl Fn(&str) -> bool) -> Vec<Self> {
        let (mut packs, others): (Vec<_>, Vec<_>) = all.into_iter().partition(|n| n.tier.is_some());
        for mut other in others {
            for (car, id) in std::mem::take(&mut other.cars) {
                match packs.iter_mut().find(|p| p.uses.contains(&id)) {
                    Some(pack) => {
                        pack.cars.insert(car, id);
                    }
                    None if installed(&car) => {
                        other.cars.insert(car, id);
                    }
                    None => {}
                }
            }
            if !other.cars.is_empty() || !other.routes.is_empty() {
                packs.push(other);
            }
        }
        packs
    }
}

/// The route folder of a `track_model` row.
fn route_folder(row: &grid_formats::database::Row<'_>) -> String {
    let text = |c| row.text(c).unwrap_or("").to_ascii_lowercase();
    format!("tracks/{}/{}/{}", text("folder_string"), text("file_string"), text("route_string"))
}

/// The files that every car of the original has [O], `@` for its folder name.
const CAR_FILES: [&str; 15] = [
    "cars/@/@.csv",
    "cars/@/@.ned",
    "cars/@/@_AO.pssg",
    "cars/@/@_gen_high.pssg",
    "cars/@/@_gen_low.pssg",
    "cars/@/@_highLOD.pssg",
    "cars/@/@_livery.pssg",
    "cars/@/@_lowLOD.pssg",
    "cars/@/decals.xml",
    "cars/@/livery_00/textures_high/@_tex_high_00.pssg",
    "cars/@/livery_00/textures_low/@_tex_low_00.pssg",
    "cars/@/livery_user/textures_high/@_tex_high_user.pssg",
    "cars/@/livery_user/textures_low/@_tex_low_user.pssg",
    "interiors/@/int_@.pssg",
    "interiors/@/int_@.xml",
];
/// The files that every track of the original has [O].
const TRACK_FILES: [&str; 19] = [
    "ambience_triggers.xml",
    "basewind.xml",
    "cloth.xml",
    "effects.xml",
    "ground_cover.xml",
    "intro_sequence.xml",
    "land.pssg",
    "lighting.xml",
    "mud.xml",
    "objects.pssg",
    "objectstextures.pssg",
    "objecttypes.pssg",
    "organism_track_dataset.xml",
    "patchup_ot.pssg",
    "sky.pssg",
    "start_lights.xml",
    "tracksplit.pssg",
    "trees.pssg",
    "treestextures.pssg",
];
/// The files that every route of the original has [O].
const ROUTE_FILES: [&str; 17] = [
    "ai_track.xml",
    "ai_vehicle_track.xml",
    "boundarylines.cqtc",
    "clothFile.bin",
    "crowd_standing.bin",
    "grids.pssg",
    "objects.ens",
    "ornament_attributes.xml",
    "ornaments.bin",
    "progress_track.xml",
    "reducedmechanics.jpk",
    "replay_camera_config.xml",
    "route.clm",
    "track.jpk",
    "track.vis",
    "tree_attributes.xml",
    "trees.bin",
];

/// Whether `file` is there and complete, as far as it says itself: a PSSG file
/// starts with its length.
fn is_whole(file: &Path) -> bool {
    use std::io::Read;
    let Ok(size) = game_fs::metadata(file).map(|m| m.len()) else { return false };
    if !file.extension().is_some_and(|e| e.eq_ignore_ascii_case("pssg")) {
        return size > 0;
    }
    let mut head = [0; 8];
    let read = game_fs::open(file).and_then(|mut f| f.read_exact(&mut head)).is_ok();
    let [b'P', b'S', b'S', b'G', length @ ..] = head else { return false };
    read && u64::from(u32::from_be_bytes(length)) + 8 == size
}

/// A name for the settings page: a text in capitals as words.
fn as_words(name: &str) -> String {
    if name.chars().any(char::is_lowercase) {
        return name.to_owned();
    }
    let word = |w: &str| {
        let mut chars = w.chars();
        // A name such as V8 keeps its form.
        if w.len() < 3 { w.to_owned() } else { chars.next().into_iter().chain(chars.flat_map(char::to_lowercase)).collect() }
    };
    name.split_whitespace().map(word).collect::<Vec<_>>().join(" ")
}

#[derive(Debug, Default)]
struct State {
    root: PathBuf,
    /// Also what the original holds without offering it.
    cut: bool,
    named: Vec<Named>,
    report: Report,
    /// Rows of the packs, by table, without the cars and tracks whose folder
    /// is missing.
    rows: Vec<Table>,
    cars: BTreeSet<String>,
    /// Route folders of the packs' tracks.
    routes: BTreeSet<String>,
    packs: Vec<u32>,
    /// Maker and model of each pack car. Kept for the whole run, as the names in
    /// `car::Car::label` are: a run installs the packs once.
    names: BTreeMap<String, &'static str>,
    /// Track pools to copy: the new name and the pool it copies.
    pools: Vec<(String, String)>,
    /// Race Day disciplines of [`OWN_ROWS`].
    disciplines: BTreeSet<String>,
}

static STATE: RwLock<Option<Arc<State>>> = RwLock::new(None);
static REPORT: RwLock<Option<Report>> = RwLock::new(None);

fn state() -> Option<Arc<State>> {
    STATE.read().unwrap_or_else(PoisonError::into_inner).clone()
}

/// Chooses the extra content for the installation at `root` and returns a
/// summary line. What cannot be read of a pack is left out. Without a pack
/// [`Content::Packs`] is the same as [`Content::Off`].
pub fn install(root: &Path, content: Content) -> String {
    let new = (content != Content::Off).then(|| State::load(root, content == Content::All));
    let mut line = format!("extra_content {}", content.name());
    if let Some(s) = &new {
        line += &format!(" packs={:?} pack_cars={}", s.packs, s.cars.len());
        let found = s.report.packs.iter().map(|p| format!("{}: {} cars {}", p.name, p.cars, p.tracks.join(" ")));
        line += &format!(" found={:?}", found.map(|f| f.trim_end().to_owned()).collect::<Vec<_>>());
        for pack in s.report.packs.iter().filter(|p| !p.left_out.is_empty()) {
            line += &format!(" left_out={:?}:{:?}", pack.name, pack.left_out);
        }
        if !s.report.damaged.is_empty() {
            line += &format!(" damaged={:?}", s.report.damaged);
        }
    }
    *REPORT.write().unwrap_or_else(PoisonError::into_inner) = new.as_ref().map(|s| s.report.clone());
    let new = new.filter(|s| s.cut || !s.rows.is_empty());
    *STATE.write().unwrap_or_else(PoisonError::into_inner) = new.map(Arc::new);
    line
}

/// What was found of the packs; `None` when nobody looked for them.
pub fn report() -> Option<Report> {
    REPORT.read().unwrap_or_else(PoisonError::into_inner).clone()
}

/// Whether the game offers what the original holds without offering it.
pub fn cut_content() -> bool {
    state().is_some_and(|s| s.cut)
}

/// Whether the player has a pack in use, or the original's cut content.
pub fn in_use() -> bool {
    state().is_some()
}

/// Whether `stem` is a car of an installed pack.
pub fn is_pack_car(stem: &str) -> bool {
    state().is_some_and(|s| s.cars.contains(stem))
}

/// Whether `route` (`tracks/…/route_N`) is a route of an installed pack.
pub fn is_pack_route(route: &str) -> bool {
    state().is_some_and(|s| s.routes.contains(route))
}

/// The Race Day disciplines that only the extra content has, as `series` names.
pub fn extra_series() -> Vec<String> {
    state().map_or_else(Vec::new, |s| s.disciplines.iter().map(|d| d.to_ascii_lowercase()).collect())
}

/// Whether `name` is a Race Day discipline that only the extra content has.
pub fn is_extra_series(name: &str) -> bool {
    state().is_some_and(|s| s.disciplines.iter().any(|d| d.eq_ignore_ascii_case(name)))
}

/// The liveries that mods add to `stem` (docs/MODS.md section 5). A pack's car
/// lies in the mods folder too, but its liveries are its own.
pub fn mod_liveries(stem: &str) -> Vec<(usize, &'static str)> {
    if is_pack_car(stem) { Vec::new() } else { game_fs::extra_liveries(stem) }
}

/// Whether `file`, a livery package of `stem`, came with the car: in the game
/// folder, or with the pack that brings the car.
pub fn ships_livery(stem: &str, file: &Path) -> bool {
    file.is_file() || is_pack_car(stem) && game_fs::is_file(file)
}

/// Maker and model of a pack's car.
pub fn car_name(stem: &str) -> Option<&'static str> {
    state()?.names.get(stem).copied()
}

/// The cars of the installed packs, by folder name.
pub fn pack_cars() -> Vec<String> {
    state().map_or_else(Vec::new, |s| s.cars.iter().cloned().collect())
}

fn read(root: &Path, name: &str) -> std::io::Result<Vec<u8>> {
    game_fs::read(crate::install::resolve_case(root, name))
}

fn column(table: &Table, name: &str) -> Option<usize> {
    table.columns.iter().position(|c| c == name)
}

fn set(table: &mut Table, id: i32, name: &str, value: i32) {
    let (Some(key), Some(at)) = (column(table, "id"), column(table, name)) else { return };
    for row in table.rows.iter_mut().filter(|r| r[key] == Value::Int(id)) {
        write(&mut row[at], value);
    }
}

fn write(cell: &mut Value, value: i32) {
    match cell {
        Value::Int(v) => *v = value,
        Value::Bool(v) => *v = value != 0,
        Value::Float(v) => *v = value as f32,
        Value::Text(_) => {}
    }
}

/// Appends a copy of `row` with the given columns changed and an id of our own.
fn copy_row(table: &mut Table, mut row: Vec<Value>, changes: &[(&str, i32)]) {
    let Some(key) = column(table, "id") else { return };
    let next = table.rows.iter().filter_map(|r| match r[key] {
        Value::Int(v) => Some(v + 1),
        _ => None,
    });
    let id = next.max().unwrap_or(0).max(FIRST_OWN_ID);
    for (name, value) in changes {
        if let Some(at) = column(table, name) {
            write(&mut row[at], *value);
        }
    }
    row[key] = Value::Int(id);
    table.rows.push(row);
}

impl State {
    fn load(root: &Path, cut: bool) -> Self {
        let mut out = Self { root: root.to_path_buf(), cut, ..Self::default() };
        // Most players have no pack: their start reads nothing more.
        let car = |stem: &str| game_fs::is_dir(root.join("cars").join(stem));
        let packs = PACKS.map(|pack| format!("database/dlc-database-a{pack}.bin"));
        if !packs.into_iter().any(|file| game_fs::is_file(root.join(file))) && !own_cars(OWN_ROWS).any(car) {
            return out;
        }
        let Ok(schema) = read(root, "database/schema.bin") else { return out };
        let base = read(root, "database/database.bin").ok().and_then(|b| grid_formats::database::read(&schema, &b).ok());
        let Some(base) = base else { return out };
        for pack in PACKS {
            let name = format!("database/dlc-database-a{pack}.bin");
            let Ok(bytes) = read(root, &name) else { continue };
            match grid_formats::database::read(&schema, &bytes) {
                Ok(db) => {
                    out.packs.push(pack);
                    out.named.push(Named::of(&db.tables));
                    out.add(db);
                }
                Err(e) => {
                    eprintln!("extra_content: {name}: {e:?}; this pack is left out");
                    out.report.damaged.push(name);
                }
            }
        }
        out.add_own_rows(&base, car);
        out.named = Named::join(std::mem::take(&mut out.named), car);
        out.drop_missing();
        out.name_cars(base);
        out
    }

    /// Whether the player's copy of a car or a route is complete. A car is also
    /// left out without its sounds.
    fn is_complete(&self, folder: &str) -> bool {
        let whole = |file: &str| is_whole(&crate::install::resolve_case(&self.root, file));
        if let Some(stem) = folder.strip_prefix("cars/") {
            CAR_FILES.iter().all(|f| whole(&f.replace('@', stem))) && self.has_sounds(stem)
        } else {
            let track = folder.rsplit_once('/').map_or(folder, |(track, _)| track);
            TRACK_FILES.iter().all(|f| whole(&format!("{track}/{f}")))
                && ROUTE_FILES.iter().all(|f| whole(&format!("{folder}/{f}")))
        }
    }

    fn has_sounds(&self, stem: &str) -> bool {
        let Ok(setup) = self.car_setup(&self.root, stem) else { return false };
        let document = setup.document();
        let Ok(setup) = audio_car_setup::select(&document, stem) else { return false };
        let Ok((list, file)) = self.sound_bank(&self.root, setup.engine_bank) else { return false };
        let Ok(list) = audio_dictionary::read(&list) else { return false };
        let bank = list.banks.iter().find(|b| b.name == setup.engine_bank);
        let need = bank.and_then(|b| b.samples.iter().map(|s| s.end).max()).unwrap_or(usize::MAX);
        game_fs::metadata(&file).is_ok_and(|m| m.len() >= need as u64)
    }

    /// Adds [`OWN_ROWS`] when one of their cars is `installed` and no database
    /// of the game, a pack or a mod has a row for any of them.
    fn add_own_rows(&mut self, base: &Database, installed: impl Fn(&str) -> bool) {
        let own = match own_rows(OWN_ROWS, base) {
            Ok(own) => own,
            Err(e) => return eprintln!("extra_content: own rows: {e}"),
        };
        let stems = |tables: &[Table]| -> BTreeSet<String> {
            let vehicles = tables.iter().filter(|t| t.name == "vehicle").flat_map(Table::rows);
            vehicles.filter_map(|v| v.text("file_string").map(str::to_owned)).collect()
        };
        let cars = stems(&own.tables);
        let named = Named::of(&own.tables);
        if !cars.iter().any(|c| installed(c)) || !cars.is_disjoint(&(&stems(&base.tables) | &stems(&self.rows))) {
            return;
        }
        let disciplines = own.tables.iter().filter(|t| t.name == "free_race_discipline").flat_map(Table::rows);
        self.disciplines = disciplines.filter_map(|d| d.text("name_string_id").map(str::to_owned)).collect();
        self.pools = own.pools;
        self.named.push(named);
        for table in own.tables {
            self.add_table(table);
        }
    }

    /// Names the cars, and the packs with what was found of them.
    fn name_cars(&mut self, mut db: Database) {
        self.apply(&mut db);
        let mut texts = read(&self.root, "language/language_eng.lng")
            .ok()
            .and_then(|b| grid_formats::language::read(&b).ok())
            .unwrap_or_default();
        self.add_texts("eng", &mut texts);
        let row = |table: &str, id: Option<i32>| db.table(table)?.rows().find(|r| r.int("id") == id);
        let text = |row: grid_formats::database::Row<'_>| {
            let key = row.text("name_string_id")?;
            let found = texts.get(&format!("db_{key}")).or_else(|| texts.get(key))?.trim();
            (!found.is_empty()).then(|| found.to_owned())
        };
        let mut names = BTreeMap::new();
        for car in db.table("vehicle").into_iter().flat_map(Table::rows) {
            let Some(stem) = car.text("file_string").filter(|s| self.cars.contains(*s)) else { continue };
            let Some(model) = row("vehicle_model", car.int("vehicle_model_id")) else { continue };
            let Some(mut name) = text(model) else { continue };
            if let Some(maker) = row("manufacturer", model.int("manufacturer_id")).and_then(text) {
                name = format!("{maker} {name}");
            }
            names.entry(stem.to_owned()).or_insert_with(|| &*name.leak());
        }
        self.names = names;
        let said = |key: &str| {
            let found = texts.get(&format!("db_{key}")).or_else(|| texts.get(key))?.trim();
            (!found.is_empty()).then(|| as_words(found))
        };
        for pack in &self.named {
            let folders = pack.cars.keys().map(|c| format!("cars/{c}")).chain(pack.routes.iter().cloned());
            let left_out: Vec<String> = folders
                .filter(|f| !f.strip_prefix("cars/").map_or(self.routes.contains(f), |c| self.cars.contains(c)))
                .collect();
            let cars = pack.cars.keys().filter(|c| self.cars.contains(*c)).count();
            if cars == 0 && left_out.is_empty() && pack.routes.is_empty() {
                continue;
            }
            // A track by its name, or by its folder's without a `track` row.
            let models = db.table("track_model").into_iter().flat_map(Table::rows);
            let mut tracks: Vec<String> = models
                .map(|m| (route_folder(&m), m.int("track_id"), m.text("file_string").unwrap_or("").to_owned()))
                .filter(|(route, ..)| pack.routes.contains(route) && self.routes.contains(route))
                .map(|(_, track, folder)| row("track", track).and_then(text).unwrap_or_else(|| as_words(&folder)))
                .collect();
            tracks.dedup();
            let name = pack.tier.as_deref().and_then(said).unwrap_or_else(|| "Other pack".into());
            self.report.packs.push(Pack { name, cars, tracks, left_out });
        }
    }

    fn add_texts(&self, code: &str, language: &mut Language) {
        for pack in PACKS.filter(|_| !self.packs.is_empty()) {
            let name = format!("language/language_{code}_dlc_{pack}.lng");
            let Ok(bytes) = read(&self.root, &name) else { continue };
            match grid_formats::language::read(&bytes) {
                Ok(texts) => language.add(texts),
                Err(e) => eprintln!("extra_content: {name}: {e:?}"),
            }
        }
    }

    fn add(&mut self, db: Database) {
        for table in db.tables {
            if MERGED.contains(&table.name.as_str()) && !table.rows.is_empty() {
                self.add_table(table);
            }
        }
    }

    fn add_table(&mut self, table: Table) {
        match self.rows.iter_mut().find(|t| t.name == table.name) {
            Some(have) => have.rows.extend(table.rows),
            None => self.rows.push(table),
        }
    }

    /// Removes the cars and routes that the player does not have complete, with
    /// the rows that name them: a list with a missing car hides its discipline.
    fn drop_missing(&mut self) {
        let mut gone: Vec<(&str, BTreeSet<i32>)> = Vec::new();
        for (name, owner) in [("vehicle", "vehicle_id"), ("track_model", "track_model_id")] {
            let Some(at) = self.rows.iter().position(|t| t.name == name) else { continue };
            let folder = |row: &grid_formats::database::Row<'_>| match name {
                "vehicle" => format!("cars/{}", row.text("file_string").unwrap_or("").to_ascii_lowercase()),
                _ => route_folder(row),
            };
            let folders: BTreeSet<String> = self.rows[at].rows().map(|r| folder(&r)).collect();
            let complete: BTreeSet<String> = folders.into_iter().filter(|f| self.is_complete(f)).collect();
            let missing: BTreeSet<i32> =
                self.rows[at].rows().filter(|r| !complete.contains(&folder(r))).filter_map(|r| r.int("id")).collect();
            for folder in complete {
                match folder.strip_prefix("cars/") {
                    Some(stem) => self.cars.insert(stem.to_owned()),
                    None => self.routes.insert(folder),
                };
            }
            let table = &mut self.rows[at];
            if let Some(key) = column(table, "id") {
                table.rows.retain(|r| !matches!(r[key], Value::Int(id) if missing.contains(&id)));
            }
            gone.push((owner, missing));
        }
        for (owner, missing) in gone {
            for table in &mut self.rows {
                if let Some(at) = column(table, owner) {
                    table.rows.retain(|r| !matches!(r[at], Value::Int(id) if missing.contains(&id)));
                }
            }
        }
    }

    fn apply(&self, db: &mut Database) {
        // The base game's own rows only: the packs' tracks have their own events.
        if self.cut {
            race_unused_layouts(db);
            score_by_region(db);
        }
        for added in &self.rows {
            let Some(table) = db.tables.iter_mut().find(|t| t.name == added.name) else { continue };
            let Some(key) = column(table, "id").filter(|_| table.columns == added.columns) else { continue };
            // A mod may bring a database that holds these rows already.
            let have: BTreeSet<i32> = table.rows().filter_map(|r| r.int("id")).collect();
            table.rows.extend(
                added.rows.iter().filter(|r| !matches!(r[key], Value::Int(id) if have.contains(&id))).cloned(),
            );
        }
        self.copy_pools(db);
        self.add_championships(db);
        // The packs' vehicles do not count as models of the base game; Race Day
        // takes a car by its counting row.
        if let Some(table) = db.tables.iter_mut().find(|t| t.name == "vehicle") {
            let ids: Vec<i32> = table
                .rows()
                .filter(|v| v.text("file_string").is_some_and(|s| self.cars.contains(s)))
                .filter_map(|v| v.int("id"))
                .collect();
            for id in ids {
                set(table, id, "count_towards_achievement", 1);
            }
        }
        offer_cars(db, |stem| self.cars.contains(stem) || self.cut && game_fs::is_dir(self.root.join("cars").join(stem)));
    }
}

impl State {
    /// Makes the packs' online events, and those of [`OWN_ROWS`], championships
    /// of the career in a region of their own. They pay money only: the
    /// original's licences, seasons and leaderboards stay as they are.
    fn add_championships(&self, db: &mut Database) {
        let ids = |name: &str| -> BTreeSet<i32> {
            let rows = self.rows.iter().filter(|t| t.name == name).flat_map(Table::rows);
            rows.filter_map(|r| r.int("id")).collect()
        };
        let tiers = ids("tier");
        let events: BTreeSet<i32> = db
            .table("event")
            .into_iter()
            .flat_map(Table::rows)
            .filter(|e| e.int("tier_id").is_some_and(|t| tiers.contains(&t)))
            .filter_map(|e| e.int("id"))
            .collect();
        let prizes = prizes(db, &events);
        for table in &mut db.tables {
            let changes: &[(&str, i32)] = match table.name.as_str() {
                "tier" => &[("career_id", 1), ("career_region_id", EXTRA_REGION)],
                // The online drivers and teams all have the same place.
                "driver" | "team" => &[("leaderboard_rank", 0)],
                _ => continue,
            };
            for id in ids(&table.name) {
                for (name, value) in changes {
                    set(table, id, name, *value);
                }
            }
        }
        if let Some(table) = db.tables.iter_mut().find(|t| t.name == "event") {
            for &id in &events {
                for name in ["reputation_pot", "reputation_pot_min", "percentage_towards_completion"] {
                    set(table, id, name, 0);
                }
                if let Some(&prize) = prizes.get(&id) {
                    set(table, id, "prize_money_for_first", prize);
                }
            }
        }
        // A driver whose car the player does not have stays away.
        let liveries: BTreeSet<i32> =
            db.table("vehicle_livery").into_iter().flat_map(Table::rows).filter_map(|r| r.int("id")).collect();
        if let Some(table) = db.tables.iter_mut().find(|t| t.name == "event_driver")
            && let (Some(event), Some(livery)) = (column(table, "event_id"), column(table, "vehicle_livery_id"))
        {
            table.rows.retain(|r| {
                !matches!((&r[event], &r[livery]), (Value::Int(e), Value::Int(l)) if events.contains(e) && !liveries.contains(l))
            });
        }
        for event in events {
            let more = more_drivers(db, event).unwrap_or_default();
            if let Some(table) = db.tables.iter_mut().find(|t| t.name == "event_driver") {
                for row in more {
                    copy_row(table, row, &[("event_id", event)]);
                }
            }
        }
    }

    /// Adds the track pools of [`OWN_ROWS`]: the rows of another pool under a new
    /// name, the tracks of the packs first.
    fn copy_pools(&self, db: &mut Database) {
        let packs = self.rows.iter().filter(|t| t.name == "free_race_track_pool").flat_map(Table::rows);
        let packs: BTreeSet<i32> = packs.filter_map(|r| r.int("id")).collect();
        let Some(table) = db.tables.iter_mut().find(|t| t.name == "free_race_track_pool") else { return };
        let (Some(key), Some(name)) = (column(table, "id"), column(table, "name")) else { return };
        let mut id = FIRST_OWN_POOL;
        for (new, from) in &self.pools {
            if table.rows().any(|r| r.text("name") == Some(new)) {
                continue;
            }
            let mut rows: Vec<Vec<Value>> =
                table.rows.iter().filter(|r| matches!(&r[name], Value::Text(n) if n == from)).cloned().collect();
            rows.sort_by_key(|r| !matches!(r[key], Value::Int(id) if packs.contains(&id)));
            for mut row in rows {
                row[key] = Value::Int(id);
                row[name] = Value::Text(new.clone());
                table.rows.push(row);
                id += 1;
            }
        }
    }
}

/// The Race Day pools that hold each layout, which are the kinds of race it is
/// made for, with its reference results there (`base_result_list`).
fn layout_pools(db: &Database) -> BTreeMap<i32, BTreeMap<String, String>> {
    let mut pools: BTreeMap<i32, BTreeMap<String, String>> = BTreeMap::new();
    for r in db.table("free_race_track_pool").into_iter().flat_map(Table::rows) {
        if let (Some(layout), Some(pool)) = (r.int("track_model_id"), r.text("name")) {
            let base = r.text("base_result_list").unwrap_or_default();
            pools.entry(layout).or_default().insert(pool.to_owned(), base.to_owned());
        }
    }
    pools
}

/// AUTHORED: a layout of Race Day that no career event uses joins the track
/// pools of the events that race its closest sibling: a layout of the same track
/// for the same kinds of race, the nearest in length. It takes that row's laps
/// and grid and the last place in the pool, so an event's first run is the
/// original's; the reference result is the layout's own of Race Day. Duels keep
/// their one layout.
fn race_unused_layouts(db: &mut Database) {
    let pools = layout_pools(db);
    let int_rows = |name: &str| db.table(name).into_iter().flat_map(Table::rows);
    let duels: BTreeSet<i32> =
        int_rows("event").filter(|e| e.int("head_to_head") != Some(0)).filter_map(|e| e.int("id")).collect();
    let used: BTreeSet<i32> = int_rows("event_track_pool").filter_map(|r| r.int("track_model_id")).collect();
    let raced: BTreeSet<i32> = int_rows("event_track_pool")
        .filter(|r| r.int("event_id").is_some_and(|e| !duels.contains(&e)))
        .filter_map(|r| r.int("track_model_id"))
        .collect();
    // Layout, its track and its length.
    let layouts: Vec<(i32, i32, f32)> = int_rows("track_model")
        .filter_map(|m| Some((m.int("id")?, m.int("track_id")?, m.float("length")?)))
        .collect();
    let mut siblings: Vec<(i32, i32)> = layouts
        .iter()
        .filter(|(id, ..)| !used.contains(id))
        .filter_map(|&(id, track, length)| {
            let kinds = pools.get(&id)?;
            let same = |other| pools.get(other).is_some_and(|p| p.keys().eq(kinds.keys()));
            let near = layouts.iter().filter(|l| l.1 == track && raced.contains(&l.0) && same(&l.0));
            let away = |l: &(i32, i32, f32)| (l.2 - length).abs();
            Some((id, near.min_by(|a, b| away(a).total_cmp(&away(b)))?.0))
        })
        .collect();
    siblings.sort_unstable();
    let Some(table) = db.tables.iter_mut().find(|t| t.name == "event_track_pool") else { return };
    for (layout, sibling) in siblings {
        let events: BTreeSet<i32> = table
            .rows()
            .filter(|r| r.int("track_model_id") == Some(sibling))
            .filter_map(|r| r.int("event_id"))
            .filter(|e| !duels.contains(e))
            .collect();
        for event in events {
            let of_event = || table.rows().enumerate().filter(|(_, r)| r.int("event_id") == Some(event));
            let last = of_event().filter_map(|(_, r)| r.int("order_index")).max().unwrap_or(0);
            let Some((at, _)) = of_event().find(|(_, r)| r.int("track_model_id") == Some(sibling)) else { continue };
            let mut row = table.rows[at].clone();
            if let Some(base) = column(table, "base_result_list")
                && let Value::Text(raced) = &row[base]
                && let Some((kind, _)) = pools[&sibling].iter().find(|(_, b)| *b == raced)
            {
                row[base] = Value::Text(pools[&layout][kind].clone());
            }
            copy_row(table, row, &[("track_model_id", layout), ("order_index", last + 1)]);
        }
    }
}

/// The points table (`points.description`) of a region's events, by
/// `career_region_id` and `career_rank_id`. The original holds these tables and
/// scores every event with `US_Rookie`. [I] from the names; AUTHORED: the
/// Japanese rookies share the lower of the two GT tables, and the International
/// and Le Mans events keep the original's.
const REGION_POINTS: [(i32, i32, &str); 9] = [
    (1, 1, "eur_rookie"),
    (1, 2, "eur_class_B"),
    (1, 3, "eur_class_A"),
    (2, 1, "US_Rookie"),
    (2, 2, "US_ARL_National"),
    (2, 3, "US_ARL_Pro"),
    (3, 1, "Japan_GT_J2"),
    (3, 2, "Japan_GT_J2"),
    (3, 3, "Japan_GT_J1"),
];
/// The Japanese drift events' table, whatever their rank.
const JAPAN_DRIFT: (i32, &str) = (3, "Japan_Drift");

/// Gives the career's events the points table of their region and rank.
fn score_by_region(db: &mut Database) {
    let rows = |name: &str| db.table(name).into_iter().flat_map(Table::rows);
    let tables: BTreeMap<&str, i32> =
        rows("points").filter_map(|r| Some((r.text("description")?, r.int("id")?))).collect();
    let drifts: BTreeSet<i32> = rows("competition_format")
        .filter(|f| f.text("format").is_some_and(|f| f.starts_with("drift")))
        .filter_map(|f| f.int("id"))
        .collect();
    let tiers: BTreeMap<i32, (i32, i32)> = rows("tier")
        .filter_map(|t| Some((t.int("id")?, (t.int("career_region_id")?, t.int("career_rank_id")?))))
        .collect();
    let changes: Vec<(i32, i32)> = rows("event")
        .filter_map(|e| {
            let &(region, rank) = tiers.get(&e.int("tier_id")?)?;
            let drift = e.int("competition_format_id").is_some_and(|f| drifts.contains(&f));
            let name = if drift && region == JAPAN_DRIFT.0 {
                JAPAN_DRIFT.1
            } else {
                REGION_POINTS.iter().find(|p| (p.0, p.1) == (region, rank))?.2
            };
            Some((e.int("id")?, *tables.get(name)?))
        })
        .collect();
    let Some(table) = db.tables.iter_mut().find(|t| t.name == "event") else { return };
    for (event, points) in changes {
        set(table, event, "points_id", points);
    }
}

/// AUTHORED prizes, to the nearest 500, for the `events` that pay nothing, as online events did. An
/// event with the name of a career event pays the same, as the packs' own prizes
/// do; another pays, for each of its races, the lowest prize for a race among
/// the career events of its discipline.
fn prizes(db: &Database, events: &BTreeSet<i32>) -> BTreeMap<i32, i32> {
    let Some(table) = db.table("event") else { return BTreeMap::new() };
    let career = || {
        table.rows().filter(|e| {
            e.int("id").is_some_and(|id| !events.contains(&id))
                && e.int("head_to_head") != Some(1)
                && e.int("prize_money_for_first").is_some_and(|p| p > 0)
        })
    };
    let races = |e: &grid_formats::database::Row<'_>| e.int("num_competitions").unwrap_or(1).max(1);
    let mut out = BTreeMap::new();
    for e in table.rows().filter(|e| e.int("prize_money_for_first") == Some(0)) {
        let Some(id) = e.int("id").filter(|id| events.contains(id)) else { continue };
        let name = e.text("name_string_id");
        let same = career().find(|c| c.text("name_string_id") == name).and_then(|c| c.int("prize_money_for_first"));
        let kind = e.int("discipline");
        let lowest = || {
            let of_kind = career().filter(|c| c.int("discipline") == kind);
            let share = |c: grid_formats::database::Row<'_>| Some(c.int("prize_money_for_first")? * races(&e) / races(&c));
            Some((of_kind.filter_map(share).min()? + 250) / 500 * 500)
        };
        if let Some(prize) = same.or_else(lowest) {
            out.insert(id, prize);
        }
    }
    out
}

/// `event_driver` rows of other events that fill a circuit championship's
/// [`FIELD`]: online, players took the places that its own rows leave free.
/// AUTHORED: first the event's own models, then the classes of its discipline,
/// then the own models in a livery that is there already; each driver once, and
/// always the model with the fewest cars so far.
fn more_drivers(db: &Database, event: i32) -> Option<Vec<Vec<Value>>> {
    let events = db.table("event")?;
    let this = events.rows().find(|e| e.int("id") == Some(event))?;
    let circuit = db.table("competition_format")?.rows().find(|f| f.int("id") == this.int("competition_format_id"))?;
    if circuit.text("format") != Some("single_race") {
        return None;
    }
    let vehicles: BTreeMap<i32, (&str, Option<i32>)> = db
        .table("vehicle")?
        .rows()
        .filter_map(|v| Some((v.int("id")?, (v.text("file_string")?, v.int("vehicle_class_id")))))
        .collect();
    let liveries: BTreeMap<i32, i32> = db
        .table("vehicle_livery")?
        .rows()
        .filter_map(|l| Some((l.int("id")?, l.int("vehicle_id")?)))
        .collect();
    let disciplines: BTreeMap<i32, Option<i32>> =
        events.rows().filter_map(|e| Some((e.int("id")?, e.int("discipline")))).collect();
    struct Seat<'a> {
        row: usize,
        event: i32,
        driver: i32,
        livery: i32,
        model: &'a str,
        class: Option<i32>,
    }
    let table = db.table("event_driver")?;
    let seats = table.rows().enumerate().filter_map(|(row, r)| {
        let livery = r.int("vehicle_livery_id")?;
        let &(model, class) = vehicles.get(liveries.get(&livery)?)?;
        Some(Seat { row, event: r.int("event_id")?, driver: r.int("driver_id")?, livery, model, class })
    });
    let (mut field, mut others): (Vec<Seat<'_>>, Vec<_>) = seats.partition(|s| s.event == event);
    let have = field.len();
    let mut models: BTreeSet<&str> = field.iter().map(|s| s.model).collect();
    let allowed = db.table("event_vehicle")?.rows().filter(|r| r.int("event_id") == Some(event));
    models.extend(allowed.filter_map(|r| Some(vehicles.get(&r.int("vehicle_id")?)?.0)));
    let classes: BTreeSet<Option<i32>> = field.iter().map(|s| s.class).collect();
    let own = |s: &Seat<'_>| models.contains(s.model);
    let kin = |s: &Seat<'_>| {
        classes.contains(&s.class) && disciplines.get(&s.event) == Some(&this.int("discipline"))
    };
    // Whether a step takes the classes, and whether it repeats liveries.
    for (by_class, livery_again) in [(false, false), (true, false), (false, true)] {
        let fits = |s: &Seat<'_>| if by_class { kin(s) } else { own(s) };
        while field.len() < FIELD {
            let next = others
                .iter()
                .enumerate()
                .filter(|(_, s)| {
                    fits(s) && field.iter().all(|f| f.driver != s.driver && (livery_again || f.livery != s.livery))
                })
                .min_by_key(|(at, s)| (field.iter().filter(|f| f.model == s.model).count(), *at));
            let Some((at, _)) = next else { break };
            field.push(others.remove(at));
        }
    }
    Some(field[have..].iter().map(|s| table.rows[s.row].clone()).collect())
}

/// The folders of the cars of [`OWN_ROWS`], read without a database.
fn own_cars(text: &str) -> impl Iterator<Item = &str> {
    let mut lines = text.lines().skip_while(|l| !l.starts_with("[vehicle]\t"));
    let at = lines.next().and_then(|head| head.split('\t').skip(1).position(|c| c == "file_string"));
    lines
        .take_while(|l| !l.is_empty() && !l.starts_with(['[', '@', '#']))
        .filter_map(move |l| l.split('\t').nth(at?))
}

struct OwnRows {
    tables: Vec<Table>,
    pools: Vec<(String, String)>,
}

/// Reads the form of [`OWN_ROWS`] with the columns of `base`.
fn own_rows(text: &str, base: &Database) -> Result<OwnRows, String> {
    let mut out = OwnRows { tables: Vec::new(), pools: Vec::new() };
    // The columns that the rows below give, as places in the table's row.
    let mut given: Vec<usize> = Vec::new();
    let mut empty: Vec<Value> = Vec::new();
    for (line, text) in (1..).zip(text.lines()).filter(|(_, l)| !l.is_empty() && !l.starts_with('#')) {
        let mut cells = text.split('\t');
        let first = cells.next().unwrap_or("");
        if first == "@pool" {
            let (Some(new), Some(from)) = (cells.next(), cells.next()) else {
                return Err(format!("line {line}: a pool needs two names"));
            };
            out.pools.push((new.into(), from.into()));
        } else if let Some(name) = first.strip_prefix('[').and_then(|n| n.strip_suffix(']')) {
            let table = base.table(name).ok_or(format!("line {line}: no table {name}"))?;
            let row = table.rows.first().ok_or(format!("line {line}: table {name} has no row"))?;
            empty = row
                .iter()
                .map(|v| match v {
                    Value::Int(_) => Value::Int(0),
                    Value::Float(_) => Value::Float(0.),
                    Value::Bool(_) => Value::Bool(false),
                    Value::Text(_) => Value::Text(String::new()),
                })
                .collect();
            given = cells
                .map(|c| column(table, c).ok_or(format!("line {line}: {name} has no column {c}")))
                .collect::<Result<_, _>>()?;
            out.tables.push(Table { name: name.into(), columns: table.columns.clone(), rows: Vec::new() });
        } else {
            let table = out.tables.last_mut().ok_or(format!("line {line}: a row before a table"))?;
            let cells: Vec<&str> = text.split('\t').collect();
            if cells.len() != given.len() {
                return Err(format!("line {line}: {} cells for {} columns", cells.len(), given.len()));
            }
            let mut row = empty.clone();
            for (&at, cell) in given.iter().zip(cells) {
                let bad = || format!("line {line}: `{cell}` in {}", table.columns[at]);
                row[at] = match &row[at] {
                    Value::Int(_) => Value::Int(cell.parse().map_err(|_| bad())?),
                    Value::Float(_) => Value::Float(cell.parse().map_err(|_| bad())?),
                    Value::Bool(_) => Value::Bool(cell.parse::<u8>().map_err(|_| bad())? != 0),
                    Value::Text(_) => Value::Text(cell.into()),
                };
            }
            table.rows.push(row);
        }
    }
    Ok(out)
}

/// What [`offer_cars`] needs to know of one car.
struct Plan {
    vehicle: i32,
    /// Purchase and sale price; `None` when there is nothing to compare with.
    prices: Option<(i32, i32)>,
    /// `free_race_restrictions` rows to copy for the car.
    disciplines: Vec<Vec<Value>>,
    /// Livery rows to copy without their discipline limit.
    liveries: Vec<Vec<Value>>,
    /// `event_vehicle` rows to copy.
    events: Vec<Vec<Value>>,
}

/// More than half of `all` (at least one) are in `some`.
fn most(some: &BTreeSet<i32>, all: &BTreeSet<i32>) -> bool {
    2 * some.intersection(all).count() > all.len()
}

/// Puts every model that counts, is not for sale and has its folder on sale,
/// into Race Day and into the career events of its kind. Its peers are the cars
/// on sale of its Race Day disciplines (Le Mans, where many classes meet, does
/// not count), else of its class.
fn offer_cars(db: &mut Database, installed: impl Fn(&str) -> bool) {
    let plans = plans(db, installed).unwrap_or_default();
    for table in &mut db.tables {
        for plan in &plans {
            let to_car = ("vehicle_id", plan.vehicle);
            match table.name.as_str() {
                "vehicle" => {
                    if let Some((purchase, sale)) = plan.prices {
                        set(table, plan.vehicle, "purchasable", 1);
                        set(table, plan.vehicle, "purchase_price", purchase);
                        set(table, plan.vehicle, "sale_price", sale);
                    }
                }
                "free_race_restrictions" => {
                    for row in &plan.disciplines {
                        copy_row(table, row.clone(), &[to_car]);
                    }
                }
                "vehicle_livery" => {
                    for row in &plan.liveries {
                        copy_row(table, row.clone(), &[("limit_to_free_race_discipline", -1), ("not_in_free_race", 0)]);
                    }
                }
                "event_vehicle" => {
                    for row in &plan.events {
                        copy_row(table, row.clone(), &[to_car]);
                    }
                }
                _ => {}
            }
        }
    }
}

fn plans(db: &Database, installed: impl Fn(&str) -> bool) -> Option<Vec<Plan>> {
    let vehicles = db.table("vehicle")?;
    let restrictions = db.table("free_race_restrictions")?;
    let on_sale: BTreeSet<i32> =
        vehicles.rows().filter(|v| v.int("purchasable") == Some(1)).filter_map(|v| v.int("id")).collect();
    let le_mans: BTreeSet<i32> = db
        .table("free_race_discipline")?
        .rows()
        .filter(|d| d.text("name_string_id").is_some_and(|n| n.to_ascii_lowercase().starts_with("le_mans")))
        .filter_map(|d| d.int("id"))
        .collect();
    let cars_of = |discipline: i32| -> BTreeSet<i32> {
        restrictions
            .rows()
            .filter(|r| r.int("free_race_discipline_id") == Some(discipline))
            .filter_map(|r| r.int("vehicle_id"))
            .collect()
    };
    let disciplines_of = |vehicle: i32| -> BTreeSet<i32> {
        restrictions
            .rows()
            .filter(|r| r.int("vehicle_id") == Some(vehicle))
            .filter_map(|r| r.int("free_race_discipline_id"))
            .filter(|d| !le_mans.contains(d))
            .collect()
    };
    let mut out = Vec::new();
    for v in vehicles.rows() {
        let (Some(id), Some(stem)) = (v.int("id"), v.text("file_string")) else { continue };
        if v.int("count_towards_achievement") != Some(1) || on_sale.contains(&id) || !installed(stem) {
            continue;
        }
        let own = disciplines_of(id);
        let mut peers: BTreeSet<i32> =
            own.iter().flat_map(|d| cars_of(*d)).filter(|p| on_sale.contains(p)).collect();
        if peers.is_empty() {
            peers = vehicles
                .rows()
                .filter(|p| p.int("vehicle_class_id") == v.int("vehicle_class_id"))
                .filter_map(|p| p.int("id"))
                .filter(|p| on_sale.contains(p))
                .collect();
        }
        let mean = |name: &str| -> Option<i32> {
            let prices: Vec<i64> = vehicles
                .rows()
                .filter(|p| p.int("id").is_some_and(|p| peers.contains(&p)))
                .filter_map(|p| p.int(name).map(i64::from))
                .collect();
            let count = i64::try_from(prices.len()).ok().filter(|n| *n > 0)?;
            // To the nearest 500, as the game's own prices.
            i32::try_from((prices.iter().sum::<i64>() / count + 250) / 500 * 500).ok()
        };
        let mut disciplines = Vec::new();
        if own.is_empty() {
            let shared: BTreeSet<i32> = peers.iter().flat_map(|p| disciplines_of(*p)).collect();
            for d in shared.into_iter().filter(|d| most(&cars_of(*d), &peers)) {
                let row = restrictions.rows().position(|r| {
                    r.int("free_race_discipline_id") == Some(d) && r.int("vehicle_id").is_some_and(|p| peers.contains(&p))
                });
                disciplines.extend(row.map(|i| restrictions.rows[i].clone()));
            }
        }
        // A car whose liveries all belong to other disciplines gets them for
        // every discipline.
        let mut liveries = Vec::new();
        if let Some(table) = db.table("vehicle_livery") {
            let shipped = |l: &grid_formats::database::Row<'_>| {
                l.int("vehicle_id") == Some(id)
                    && l.text("file_string").is_some_and(|f| !f.contains("_hero") && !f.contains("_user"))
            };
            if table.rows().filter(shipped).all(|l| l.int("limit_to_free_race_discipline").unwrap_or(-1) > 0) {
                liveries.extend(table.rows().zip(&table.rows).filter(|(l, _)| shipped(l)).map(|(_, r)| r.clone()));
            }
        }
        out.push(Plan {
            vehicle: id,
            prices: mean("purchase_price").zip(mean("sale_price")),
            disciplines,
            liveries,
            events: events(db, id, &peers),
        });
    }
    Some(out)
}

/// One `event_vehicle` row of every event that allows most of the peers, and
/// at least two of them: not the events for a single model or a duel.
/// A Le Mans event also needs a field for the car (`lemans_restrictions`).
fn events(db: &Database, vehicle: i32, peers: &BTreeSet<i32>) -> Vec<Vec<Value>> {
    let (Some(table), Some(events)) = (db.table("event_vehicle"), db.table("event")) else { return Vec::new() };
    let le_mans = db
        .table("lemans_restrictions")
        .is_some_and(|t| t.rows().any(|r| r.int("player_vehicle_id") == Some(vehicle)));
    let extra: BTreeSet<Option<i32>> = db
        .table("tier")
        .into_iter()
        .flat_map(Table::rows)
        .filter(|t| t.int("career_region_id") == Some(EXTRA_REGION))
        .map(|t| t.int("id"))
        .collect();
    let mut out = Vec::new();
    // The extra championships keep the cars their pack names.
    for event in events.rows().filter(|e| !extra.contains(&e.int("tier_id"))) {
        let id = event.int("id");
        let allowed: BTreeSet<i32> =
            table.rows().filter(|r| r.int("event_id") == id).filter_map(|r| r.int("vehicle_id")).collect();
        if allowed.contains(&vehicle)
            || allowed.intersection(peers).count() < 2
            || !most(&allowed, peers)
            || event.int("head_to_head") == Some(1)
            || event.int("use_lemans_selection") == Some(1) && !le_mans
        {
            continue;
        }
        out.extend(table.rows().position(|r| r.int("event_id") == id).map(|i| table.rows[i].clone()));
    }
    out
}

/// Adds the extra content to a database just read from `root`. Does nothing
/// when it is off, or when only packs may join and the player has none.
pub(crate) fn apply(root: &Path, db: &mut Database) {
    if let Some(state) = state().filter(|s| s.root == root) {
        state.apply(db);
    }
}

/// The packs' menu picture files (`frontend/b_DLC_N.pssg`), as paths in the
/// game folder.
pub fn picture_files() -> Vec<String> {
    menu_files("b_DLC_")
}

/// The packs' menu scenes (`frontend/fe_DLC_N.pssg`), which hold the maps of
/// their tracks, as paths in the game folder.
pub fn map_files() -> Vec<String> {
    menu_files("fe_DLC_")
}

fn menu_files(prefix: &str) -> Vec<String> {
    state().map_or_else(Vec::new, |s| {
        if s.packs.is_empty() {
            return Vec::new();
        }
        PACKS.map(|n| format!("frontend/{prefix}{n}.pssg")).filter(|f| game_fs::is_file(s.root.join(f))).collect()
    })
}

/// The game's texts in `code` (`eng`…) with those of the installed packs; an
/// id of the base game keeps its own text.
pub fn add_texts(root: &Path, code: &str, language: &mut Language) {
    if let Some(state) = state().filter(|s| s.root == root) {
        state.add_texts(code, language);
    }
}

impl State {
    fn car_setup(&self, root: &Path, stem: &str) -> Result<xml_document::OwnedDocument, String> {
        let base = open_setup(root, "audio/carsetup.bin")?;
        if !self.packs.is_empty() && !audio_car_setup::has(&base.document(), stem) {
            for pack in PACKS {
                if let Ok(doc) = open_setup(root, &format!("audio/carsetup_{pack}.xml"))
                    && audio_car_setup::has(&doc.document(), stem)
                {
                    return Ok(doc);
                }
            }
        }
        Ok(base)
    }

    fn sound_bank(&self, root: &Path, bank: &str) -> Result<(Vec<u8>, PathBuf), String> {
        let base = "audio/CMSamples.dic";
        let list = read(root, base).map_err(|e| format!("{base}: {e}"))?;
        let holds =
            |bytes: &[u8]| audio_dictionary::read(bytes).is_ok_and(|d| d.banks.iter().any(|b| b.name == bank));
        let file = root.join(format!("audio/{bank}.WIP"));
        if !self.packs.is_empty() && !holds(&list) {
            for pack in PACKS {
                let folder = format!("audio/DLC{pack}");
                if let Ok(bytes) = read(root, &format!("{folder}/CMSamples.dic"))
                    && holds(&bytes)
                {
                    let own = root.join(format!("{folder}/{bank}.WIP"));
                    return Ok((bytes, if game_fs::is_file(&own) { own } else { file }));
                }
            }
        }
        Ok((list, file))
    }
}

fn open_setup(root: &Path, name: &str) -> Result<xml_document::OwnedDocument, String> {
    let bytes = read(root, name).map_err(|e| format!("{name}: {e}"))?;
    xml_document::read(&bytes).map_err(|e| format!("{name}: {e:?}"))
}

/// The sound set-up file that names `stem`: the base game's, else a pack's
/// `audio/carsetup_N.xml`, else the base game's (its first car).
pub fn car_setup(root: &Path, stem: &str) -> Result<xml_document::OwnedDocument, String> {
    state().map_or_else(|| State::default().car_setup(root, stem), |s| s.car_setup(root, stem))
}

/// The sound list that holds `bank`, and the bank's file: those of the base
/// game, else of a pack (`audio/DLCN/`). A pack may list a bank whose file is
/// in the base game (the Ferraris).
pub fn sound_bank(root: &Path, bank: &str) -> Result<(Vec<u8>, PathBuf), String> {
    state().map_or_else(|| State::default().sound_bank(root, bank), |s| s.sound_bank(root, bank))
}

/// The AI's grip tables of a car (`ai/ai_vehicle_statistics.xml`). With a
/// pack or extra content, a car without an entry takes a pack's, else `default`.
pub fn ai_statistics(root: &Path, car: &str) -> Result<ai::Statistics, Box<dyn std::error::Error>> {
    let bytes = game_fs::read(root.join("ai/ai_vehicle_statistics.xml"))?;
    let doc = binxml::read(&bytes)?;
    let base = ai::statistics(&doc, car);
    if base.is_ok() || !in_use() {
        return Ok(base?);
    }
    for pack in PACKS {
        let Ok(bytes) = read(root, &format!("ai/ai_vehicle_statistics{pack}.xml")) else { continue };
        if let Ok(found) = ai::statistics(&binxml::read(&bytes)?, car) {
            return Ok(found);
        }
    }
    Ok(ai::statistics(&doc, "default")?)
}

/// A route's `ai_vehicle_track.xml`: the braking data of each AI class. The
/// packs bring a copy of every base route's file (`ai_vehicle_trackN.xml`) with
/// their own classes; it is taken only when the game's file lists none of
/// `classes` for the track `ai_track`.
pub fn ai_vehicle_track(
    root: &Path,
    route: &str,
    ai_track: &str,
    classes: [&str; 2],
) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let folder = root.join(route);
    let base = game_fs::read(folder.join("ai_vehicle_track.xml"))?;
    if !in_use() {
        return Ok(base);
    }
    let lists = |bytes: &[u8]| -> Result<bool, grid_formats::Error> {
        let doc = binxml::read(bytes)?;
        let names = ai::class_names_on(&doc, ai_track)?;
        Ok(classes.iter().any(|c| names.iter().any(|n| n == c)))
    };
    if !lists(&base)? {
        for pack in PACKS {
            let Ok(bytes) = game_fs::read(folder.join(format!("ai_vehicle_track{pack}.xml"))) else { continue };
            if lists(&bytes)? {
                return Ok(bytes);
            }
        }
    }
    Ok(base)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(name: &str, columns: &str, rows: &[&[i32]]) -> Table {
        let columns: Vec<String> = columns.split(' ').map(str::to_owned).collect();
        Table {
            name: name.into(),
            rows: rows
                .iter()
                .map(|r| {
                    assert_eq!(r.len(), columns.len());
                    (r.iter().zip(&columns))
                        .map(|(v, c)| match c.as_str() {
                            "file_string" => Value::Text(format!("car{v}")),
                            "name_string_id" if *v == 0 => Value::Text("Le_Mans".into()),
                            "name_string_id" => Value::Text(format!("name{v}")),
                            "purchasable" | "not_in_free_race" | "head_to_head" => Value::Bool(*v != 0),
                            _ => Value::Int(*v),
                        })
                        .collect()
                })
                .collect(),
            columns,
        }
    }

    /// Cars 1, 2 and 3 of class 7 are on sale; car 4 is hidden and raced only
    /// at Le Mans; car 5 has no folder; car 6 is a second row that does not count.
    fn database() -> Database {
        Database {
            tables: vec![
                table(
                    "vehicle",
                    "id file_string vehicle_class_id purchasable purchase_price sale_price count_towards_achievement",
                    &[
                        &[1, 1, 7, 1, 280000, 170000, 1],
                        &[2, 2, 7, 1, 275000, 165000, 1],
                        &[3, 3, 7, 1, 276000, 166000, 1],
                        &[4, 4, 7, 0, 0, 0, 1],
                        &[5, 5, 7, 0, 0, 0, 1],
                        &[6, 1, 7, 0, 0, 0, 0],
                    ],
                ),
                table("free_race_discipline", "id name_string_id", &[&[5, 5], &[18, 0], &[6, 6]]),
                table(
                    "free_race_restrictions",
                    "id vehicle_id free_race_discipline_id free_race_track_pool_id",
                    &[&[10, 1, 5, 333], &[11, 2, 5, 333], &[12, 3, 6, 9], &[13, 4, 18, 1], &[14, 1, 18, 1]],
                ),
                table(
                    "vehicle_livery",
                    "id vehicle_id file_string limit_to_free_race_discipline not_in_free_race",
                    &[&[100, 1, 1, -1, 0], &[101, 4, 4, 18, 1]],
                ),
                table("event", "id head_to_head", &[&[1, 0], &[2, 0], &[3, 1]]),
                table(
                    "event_vehicle",
                    "id event_id vehicle_id",
                    &[&[1, 1, 1], &[2, 1, 2], &[3, 2, 1], &[4, 3, 1], &[5, 3, 2]],
                ),
            ],
        }
    }

    #[test]
    fn a_hidden_car_takes_its_price_race_day_and_events_from_its_class() {
        let mut db = database();
        offer_cars(&mut db, |stem| stem != "car5");
        let vehicle = |id| db.table("vehicle").unwrap().rows().find(|r| r.int("id") == Some(id)).unwrap();
        let price = |id| ["purchasable", "purchase_price", "sale_price"].map(|c| vehicle(id).int(c).unwrap());
        assert_eq!(price(4), [1, 277000, 167000]);
        assert_eq!((price(5), price(6)), ([0; 3], [0; 3]));
        let new = |name: &str| -> Vec<Vec<Value>> {
            db.table(name).unwrap().rows.iter().filter(|r| r.contains(&Value::Int(FIRST_OWN_ID))).cloned().collect()
        };
        let ints = |v: &[i32]| v.iter().map(|v| Value::Int(*v)).collect::<Vec<_>>();
        // Two of the three peers race discipline 5; one races 6.
        assert_eq!(new("free_race_restrictions"), [ints(&[9000, 4, 5, 333])]);
        // Event 2 is for one model, event 3 is a duel.
        assert_eq!(new("event_vehicle"), [ints(&[9000, 1, 4])]);
        assert_eq!(new("vehicle_livery").len(), 1);
        assert_eq!(db.table("vehicle_livery").unwrap().rows[2][3..], [Value::Int(-1), Value::Bool(false)]);
        // The rows of the other cars are as they were.
        let old = database();
        for (now, was) in db.tables.iter().zip(&old.tables).filter(|(t, _)| t.name != "vehicle") {
            assert_eq!(now.rows[..was.rows.len()], was.rows[..], "{}", now.name);
        }
    }

    #[test]
    fn pack_rows_join_once_and_only_where_the_columns_agree() {
        let mut db = database();
        let mut state = State { cars: ["car9".to_owned()].into(), ..State::default() };
        state.add(Database {
            tables: vec![
                table(
                    "vehicle",
                    "id file_string vehicle_class_id purchasable purchase_price sale_price count_towards_achievement",
                    &[&[9, 9, 8, 0, 0, 0, 0], &[1, 1, 7, 0, 0, 0, 0]],
                ),
                table("event", "id head_to_head", &[&[70, 0]]),
                table("free_race_restrictions", "id vehicle_id", &[&[90, 9]]),
            ],
        });
        state.apply(&mut db);
        state.apply(&mut db);
        let vehicles = db.table("vehicle").unwrap();
        assert_eq!(vehicles.rows.len(), 7);
        let nine = vehicles.rows().find(|r| r.int("id") == Some(9)).unwrap();
        assert_eq!(nine.int("count_towards_achievement"), Some(1));
        assert_eq!(vehicles.rows().find(|r| r.int("id") == Some(1)).unwrap().int("purchasable"), Some(1));
        assert_eq!(db.table("event").unwrap().rows().filter(|r| r.int("id") == Some(70)).count(), 1);
        assert_eq!(db.table("free_race_restrictions").unwrap().rows.len(), 5);
    }

    #[test]
    fn a_file_that_is_cut_off_or_missing_is_not_whole() {
        let dir = std::env::temp_dir().join(format!("drig-pack-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let whole = |name: &str, bytes: &[u8]| {
            std::fs::write(dir.join(name), bytes).unwrap();
            is_whole(&dir.join(name))
        };
        assert!(whole("a.pssg", b"PSSG\0\0\0\x02ab") && whole("a.xml", b"x"));
        assert!(!whole("b.PSSG", b"PSSG\0\0\0\x02a") && !whole("c.pssg", b"PSS") && !whole("d.pssg", b"Rar!\0\0\0\x02ab"));
        assert!(!whole("b.xml", b"") && !is_whole(&dir.join("none.xml")));
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(["8 BALL PACK", "V8 Supercars", "PRESTIGE PACK"].map(as_words), ["8 Ball Pack", "V8 Supercars", "Prestige Pack"]);
        assert_eq!(own_cars(OWN_ROWS).collect::<Vec<_>>(), ["fbf", "hve"]);
        assert!(Content::ALL.iter().all(|c| Content::parse(c.name()) == Some(*c)) && Content::parse("yes").is_none());
    }

    #[test]
    fn a_database_without_a_name_belongs_to_the_pack_that_uses_its_cars() {
        let named = |tier: Option<&str>, cars: &[(&str, i32)], uses: &[i32]| Named {
            tier: tier.map(str::to_owned),
            cars: cars.iter().map(|(c, id)| ((*c).to_owned(), *id)).collect(),
            uses: uses.iter().copied().collect(),
            ..Named::default()
        };
        let all = || vec![named(Some("one"), &[("s20", 1)], &[1]), named(None, &[("lgt", 7), ("fur", 8), ("abc", 9)], &[])];
        let two = named(Some("two"), &[("l56", 2)], &[2, 7, 8]);
        let cars = |packs: &[Named]| -> Vec<(bool, String)> {
            let said = |p: &Named| p.cars.keys().cloned().collect::<Vec<_>>().join(" ");
            packs.iter().map(|p| (p.tier.is_some(), said(p))).collect()
        };
        let mut both = all();
        both.push(two);
        assert_eq!(cars(&Named::join(both, |_| false)), [(true, "s20".into()), (true, "fur l56 lgt".into())]);
        assert_eq!(cars(&Named::join(all(), |c| c == "abc")), [(true, "s20".into()), (false, "abc".into())]);
        assert_eq!(cars(&Named::join(all(), |_| false)), [(true, "s20".into())]);
    }

    /// Without a pack, asking for packs changes nothing and reads no database.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn without_a_pack_packs_only_is_the_original() {
        let root = PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let none = State::load(&root, false);
        assert!(none.rows.is_empty() && none.report == Report::default());
        // Other tests read at the same time: only this folder's reads count.
        let alone = std::env::temp_dir().join(format!("drig-no-pack-{}", std::process::id()));
        let (_, asked) = game_fs::recorded(|| State::load(&alone, false));
        let extra: Vec<_> = asked.iter().filter(|f| f.starts_with(&alone) && f.ends_with("schema.bin")).collect();
        assert!(extra.is_empty(), "{extra:?}");
        let file = |name: &str| read(&root, name).unwrap();
        let base =
            grid_formats::database::read(&file("database/schema.bin"), &file("database/database.bin")).unwrap();
        let mut db = base.clone();
        none.apply(&mut db);
        assert!(db.tables.iter().zip(&base.tables).all(|(a, b)| a.name == b.name && a.rows == b.rows));
        // The rule for a complete car or track holds for the original's own.
        let raced = crate::series::RACEABLE.iter().map(|stem| format!("cars/{stem}"));
        let routes = crate::route::CIRCUITS.iter().chain(&crate::series::SURVEYED_ROUTES).map(|r| (*r).to_owned());
        let broken: Vec<String> = raced.chain(routes).filter(|f| !none.is_complete(f)).collect();
        assert!(broken.is_empty(), "{broken:?}");
    }

    #[test]
    fn an_online_event_pays_like_its_namesake_or_the_lowest_of_its_kind() {
        let columns = "id name_string_id discipline num_competitions prize_money_for_first head_to_head";
        let events: &[&[i32]] = &[
            &[1, 1, 5, 3, 90000, 0],
            &[2, 2, 5, 2, 50000, 0],
            &[3, 3, 5, 1, 9000, 1],
            &[70, 1, 5, 2, 0, 0],
            &[71, 9, 5, 3, 0, 0],
            &[72, 9, 5, 3, 7000, 0],
            &[73, 9, 6, 3, 0, 0],
        ];
        let db = Database { tables: vec![table("event", columns, events)] };
        assert_eq!(prizes(&db, &[70, 71, 72, 73].into()), [(70, 90000), (71, 75000)].into());
    }

    #[test]
    fn own_rows_take_the_tables_columns_and_refuse_what_does_not_fit() {
        let base = database();
        let text = "# note\n@pool\tnew\told\n\n[event]\tid\thead_to_head\n8001\t1\n[vehicle]\tid\tfile_string\n8002\tabc\n";
        let own = own_rows(text, &base).unwrap();
        assert_eq!(own.pools, [("new".to_owned(), "old".to_owned())]);
        assert_eq!(own.tables[0].rows, [[Value::Int(8001), Value::Bool(true)]]);
        assert_eq!(own.tables[1].rows[0][..2], [Value::Int(8002), Value::Text("abc".into())]);
        assert_eq!(own.tables[1].rows[0][2..], base.tables[0].rows[0][2..].iter().map(|v| match v {
            Value::Bool(_) => Value::Bool(false),
            _ => Value::Int(0),
        }).collect::<Vec<_>>());
        for bad in ["[nothing]\tid", "[event]\twidth", "8001\t1", "[event]\tid\n1\t2", "[event]\tid\nx", "@pool\tnew"] {
            assert!(own_rows(bad, &base).is_err(), "{bad}");
        }
    }

    /// The cars that the V8 pack holds without rows: with their folders in place
    /// they make a series of their own, each livery with its driver.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn own_rows_make_a_series_for_the_v8_cars() {
        let root = PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let file = |name: &str| read(&root, name).unwrap();
        let base =
            grid_formats::database::read(&file("database/schema.bin"), &file("database/database.bin")).unwrap();
        let mut state = State { root: root.clone(), cut: true, ..State::default() };
        state.add_own_rows(&base, |_| false);
        assert!(state.rows.is_empty() && state.disciplines.is_empty());
        state.add_own_rows(&base, |stem| stem == "hve");
        let mut db = base.clone();
        state.apply(&mut db);
        // Every id is new and every reference leads to a row.
        for own in &state.rows {
            let ids = |db: &Database| -> Vec<i32> { db.table(&own.name).unwrap().rows().filter_map(|r| r.int("id")).collect() };
            let was: BTreeSet<i32> = ids(&base).into_iter().collect();
            let new: Vec<i32> = own.rows().filter_map(|r| r.int("id")).collect();
            assert!(new.iter().all(|id| !was.contains(id)), "{}", own.name);
            assert_eq!(ids(&db).iter().collect::<BTreeSet<_>>().len(), ids(&db).len(), "{}", own.name);
        }
        for (table, column, to) in [
            ("vehicle", "vehicle_model_id", "vehicle_model"),
            ("vehicle", "vehicle_class_id", "vehicle_class"),
            ("vehicle", "vehicle_interior_id", "vehicle_interior"),
            ("vehicle", "vehicle_grade_id", "vehicle_grade"),
            ("vehicle_model", "manufacturer_id", "manufacturer"),
            ("vehicle_livery", "vehicle_id", "vehicle"),
            ("vehicle_livery", "driver_suit_id", "driver_suit"),
            ("driver", "team_id", "team"),
            ("driver", "ai_driver_id", "ai_driver"),
            ("driver", "nationality_id", "nationality"),
            ("event_driver", "driver_id", "driver"),
            ("event_driver", "vehicle_livery_id", "vehicle_livery"),
            ("event", "tier_id", "tier"),
            ("event", "competition_format_id", "competition_format"),
            ("event", "money_string_id", "event_money_reward"),
            ("event", "points_id", "points"),
            ("event", "sponsor_id", "sponsor"),
            ("event", "minor_sponsor_id", "sponsor"),
            ("event_vehicle", "event_id", "event"),
            ("event_vehicle", "vehicle_id", "vehicle"),
            ("event_track_pool", "event_id", "event"),
            ("free_race_restrictions", "vehicle_id", "vehicle"),
            ("free_race_restrictions", "free_race_discipline_id", "free_race_discipline"),
            ("free_race_restrictions", "free_race_track_pool_id", "free_race_track_pool"),
        ] {
            for row in state.rows.iter().find(|t| t.name == table).unwrap().rows() {
                let id = row.int(column);
                assert!(db.table(to).unwrap().rows().any(|r| r.int("id") == id), "{table}.{column} {id:?}");
            }
        }
        let series = crate::series::Series::from_database(&db, "v8").unwrap();
        assert_eq!(series.cars.iter().map(|c| c.stem()).collect::<Vec<_>>(), ["fbf", "hve"]);
        let touring = crate::series::Series::from_database(&db, "touring").unwrap();
        assert_eq!(series.layouts.len(), touring.layouts.len());
        assert_eq!(touring, crate::series::Series::from_database(&base, "touring").unwrap());
        for seed in 0..20 {
            let field = crate::series::build_field(&db, "v8", 12, &series.cars[1], seed).unwrap();
            assert!(field.own_drivers);
            let liveries: BTreeSet<&str> = field.entries.iter().map(|e| e.livery.as_str()).collect();
            let drivers: BTreeSet<Option<i32>> = field.entries.iter().map(|e| e.driver).collect();
            assert_eq!((liveries.len(), drivers.len()), (12, 12));
        }
        // The career's lists have neither the drivers nor the teams.
        use crate::career::{self, Region};
        let (own, was) = [&db, &base].map(|db| career::data::Catalogue::from_database(db).unwrap()).into();
        assert_eq!((&own.driver_leaderboard, &own.team_leaderboard), (&was.driver_leaderboard, &was.team_leaderboard));
        assert_eq!((&own.hireable, &own.le_mans_teams), (&was.hireable, &was.le_mans_teams));
        // Its three series are open to every team, with full fields of both cars.
        let new: Vec<_> = own.events.values().filter(|e| !was.events.contains_key(&e.id)).collect();
        assert_eq!(new.iter().map(|e| e.num_competitions).collect::<Vec<_>>(), [1, 3, 5]);
        // The original's events stay, but for the Porsche that joins two, the new
        // layouts at the end of their pools and the regions' points.
        assert!(was.events.iter().all(|(id, e)| {
            let now = &own.events[id];
            let as_was = career::data::Event {
                vehicles: e.vehicles.clone(),
                races: e.races.clone(),
                points_id: e.points_id,
                ..now.clone()
            };
            now.vehicles.starts_with(&e.vehicles) && now.races.starts_with(&e.races) && as_was == *e
        }));
        // A driver whose name is a key without a text has the team's name.
        let mut named = own.clone();
        named.localize_names(|key| (key == "db_fbf_team_00").then(|| "Team\u{a0}One ".into()));
        let name = |id: i32| (named.drivers[&id].first_name.as_str(), named.drivers[&id].surname.as_str());
        assert_eq!((name(8002), name(8003)), (("Team One", ""), ("fbf_02_driver1f", "fbf_02_driver1s")));
        let mut team = career::Career::new();
        assert!(!team.event_open(&own, new[0].id));
        team.add_money(&own, own.start_money + 150_000);
        team.ensure_leaderboards(&own);
        team.buy_car(&own, new[0].vehicles[0]).unwrap();
        for event in new {
            assert_eq!(own.tier(event.tier_id).unwrap().region, Region::Extra);
            assert!(team.event_open(&own, event.id) && event.races.len() >= event.num_competitions as usize);
            let cars: Vec<i32> = event.drivers.iter().map(|d| own.liveries[&d.livery_id].0).collect();
            let drivers: BTreeSet<i32> = event.drivers.iter().map(|d| d.driver_id).collect();
            let teams: BTreeSet<i32> = drivers.iter().map(|d| own.drivers[d].team_id).collect();
            assert_eq!((cars.len(), drivers.len(), teams.len()), (12, 12, 6));
            assert!(event.vehicles.iter().all(|v| cars.iter().filter(|c| *c == v).count() == 6));
            // A win pays its money and leaves the original's career alone.
            let order = [career::Entrant::Player, career::Entrant::Ai { driver: 8001, team: 8001 }];
            let race = career::RaceResult {
                order: order.map(|entrant| career::Classified { entrant, finished: true, undamaged: true }).to_vec(),
                flashbacks: None,
            };
            let before = team.clone();
            let settings = career::RaceSettings::default();
            let paid = career::apply_event(&own, &mut team, event.id, &[race], &settings).unwrap();
            assert_eq!((paid.prize, paid.reputation()), (event.prize_money_for_first, 0));
            assert_eq!(team.money, before.money + paid.money());
            assert_eq!((&team.reputation, &team.season), (&before.reputation, &before.season));
            assert_eq!((&team.leaderboards, team.season_event_wins), (&before.leaderboards, before.season_event_wins));
            assert_eq!((team.guests_due, team.guests_raced), (before.guests_due, before.guests_raced));
        }
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn purchased_database_offers_only_the_porsche() {
        let root = PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let file = |name: &str| read(&root, name).unwrap();
        let base =
            grid_formats::database::read(&file("database/schema.bin"), &file("database/database.bin")).unwrap();
        let mut db = base.clone();
        State { root: root.clone(), cut: true, ..State::default() }.apply(&mut db);
        let on_sale = |db: &Database| -> BTreeSet<String> {
            let rows = db.table("vehicle").unwrap().rows();
            rows.filter(|v| v.int("purchasable") == Some(1)).map(|v| v.text("file_string").unwrap().to_owned()).collect()
        };
        let new: Vec<String> = on_sale(&db).difference(&on_sale(&base)).cloned().collect();
        assert_eq!(new, ["911"]);
        let porsche = db.table("vehicle").unwrap().rows().find(|v| v.text("file_string") == Some("911")).unwrap();
        assert_eq!((porsche.int("purchase_price"), porsche.int("sale_price")), (Some(277500), Some(167500)));
        let series = crate::series::Series::from_database(&db, "gt2").unwrap();
        assert_eq!(series.cars.iter().map(|c| c.stem()).collect::<Vec<_>>(), ["spk", "esp", "911"]);
        // In its new series it is the player's car and an opponent's.
        let car = crate::car::Car::new("911").unwrap();
        for seed in 0..8 {
            let field = crate::series::build_field(&db, "gt2", 12, &car, seed).unwrap();
            assert_eq!(field.entries.len(), 12);
            assert!(field.entries.iter().any(|e| e.car == car));
        }
        // The team can buy it, and the two GT2 events of its class take it.
        let cat = crate::career::Catalogue::from_database(&db).unwrap();
        let id = porsche.int("id").unwrap();
        let mut team = crate::career::Career::new();
        team.money = 300_000;
        team.buy_car(&cat, id).unwrap();
        assert_eq!((team.money, team.cars[0].vehicle_id), (22_500, id));
        let events: Vec<&str> =
            cat.events.values().filter(|e| e.vehicles.contains(&id)).map(|e| e.name.as_str()).collect();
        assert_eq!(events, ["gt2_leman24", "lms_gt2"]);
        // A team whose only car is an extra one has none while the setting is off,
        // and has it again afterwards.
        let bought = team.clone();
        let off = crate::career::Catalogue::from_database(&base).unwrap();
        team.park_cars(&off);
        assert!(team.cars.is_empty() && team.parked_cars.len() == 1);
        team.buy_car(&off, id).unwrap_err();
        team.park_cars(&cat);
        assert_eq!(team, bought);
        // An update keeps an existing career as it was, with the Porsche in the
        // shop; switched off and on again, nothing is lost. Each step goes
        // through the save file, as between two starts.
        let restart = |c: &crate::career::Career, now: &crate::career::Catalogue| {
            let mut c = crate::career::save::read(&crate::career::save::write(c).unwrap()).unwrap();
            c.park_cars(now);
            c
        };
        let mut old = crate::career::Career::new();
        old.money = 9_000_000;
        (old.team_founded, old.races_won, old.races_lost) = (true, 40, 12);
        old.unlock_all_cars(&off);
        for (n, car) in old.cars.iter_mut().enumerate() {
            (car.race_wins, car.odometer_m) = (n as _, 1000. * n as f64);
        }
        let mut updated = restart(&old, &cat);
        assert_eq!(updated, old);
        updated.buy_car(&cat, id).unwrap();
        assert!(updated.record_race(id, 5000., true, false));
        let without = restart(&updated, &off);
        assert_eq!((&without.cars, without.money, without.parked_cars.len()), (&old.cars, updated.money, 1));
        assert_eq!(restart(&without, &off), without);
        assert_eq!(restart(&without, &cat), updated);
        // Off, the readers see the original database.
        let read_now = crate::read_database(&root).unwrap();
        for (now, was) in read_now.tables.iter().zip(&base.tables) {
            assert_eq!((&now.name, &now.rows), (&was.name, &was.rows));
        }
        assert_eq!(crate::career::Catalogue::from_database(&read_now).unwrap(), off);
        // Only these tables grow, by the new car's rows; Le Mans stays as it is.
        let grown: Vec<(&str, usize)> = (db.tables.iter().zip(&base.tables))
            .map(|(now, was)| (now.name.as_str(), now.rows.len() - was.rows.len()))
            .filter(|(_, n)| *n > 0)
            .collect();
        println!("{grown:?}");
        assert_eq!(
            grown.iter().map(|g| g.0).collect::<BTreeSet<_>>(),
            ["event_track_pool", "event_vehicle", "free_race_restrictions", "vehicle_livery"].into()
        );
        // The five layouts that no career event uses join their siblings' events,
        // last in the pool and with the sibling's laps; the others stay.
        let model = |id: i32| {
            let m = db.table("track_model").unwrap().rows().find(|m| m.int("id") == Some(id)).unwrap();
            format!("{} {}", m.text("file_string").unwrap(), m.text("route_string").unwrap())
        };
        let (pools, was) = (db.table("event_track_pool").unwrap(), base.table("event_track_pool").unwrap());
        assert_eq!(pools.rows[..was.rows.len()], was.rows[..]);
        let joined: Vec<(String, i32, i32, i32, String)> = (pools.rows().skip(was.rows.len()))
            .map(|r| {
                let int = |c| r.int(c).unwrap();
                let base = r.text("base_result_list").unwrap().split(',').next().unwrap().to_owned();
                (model(int("track_model_id")), int("event_id"), int("num_laps"), int("order_index"), base)
            })
            .collect();
        let row = |m: &str, event, laps, order, base: &str| (m.to_owned(), event, laps, order, base.to_owned());
        assert_eq!(
            joined,
            [
                row("haruna Route_8", 10, 1, 1, "49"),
                row("haruna Route_1", 10, 1, 2, "125"),
                row("haruna Route_2", 40, 1, 1, "125"),
                row("haruna Route_2", 45, 1, 1, "125"),
                row("haruna Route_3", 10, 1, 3, "146"),
                row("long_beach Route_5", 22, 8, 5, ""),
            ]
        );
        // The career draws only from the layouts that the engine runs.
        for (layout, ..) in &joined {
            let path = layout.to_lowercase().replace(' ', "/");
            let touge = crate::route::HARUNA_RACED.iter().any(|r| r.ends_with(&path));
            assert!(touge || crate::series::route_supported(&format!("tracks/usa/{path}")), "{layout}");
        }
        // The first run of an event is the original's draw.
        for event in [10, 22, 40, 45] {
            let draw = |c: &crate::career::Catalogue, first: bool| {
                let e = &c.events[&event];
                let mut raced = BTreeMap::new();
                if !first {
                    raced = off.events[&event].races.iter().map(|r| (r.track_model_id, 1)).collect();
                }
                let races = crate::career::field::draw_races(c, &e.races, e.num_competitions as usize, first, &raced);
                races.iter().map(|r| r.track_model_id).collect::<Vec<_>>()
            };
            assert_eq!(draw(&cat, true), draw(&off, true), "{event}");
            assert_ne!(draw(&cat, false), draw(&off, false), "{event}: a new layout comes next");
        }
        // Points by region and rank; Le Mans and the International events keep theirs.
        let scored = |id: i32| cat.points[&cat.events[&id].points_id][0];
        assert_eq!(
            [7, 8, 9, 1, 4, 68, 17, 42, 55, 37, 11, 12, 61, 13].map(scored),
            [10, 12, 16, 20, 120, 160, 30, 30, 50, 9, 9, 9, 20, 20]
        );
        assert!(off.events.values().all(|e| off.points[&e.points_id][0] == 20));
        for series in ["Le_Mans", "le_mans_series"] {
            let field = |db| crate::series::build_lemans_field_for(db, &car, series == "Le_Mans").unwrap();
            assert_eq!(
                field(&db).iter().map(|e| &e.livery).collect::<Vec<_>>(),
                field(&base).iter().map(|e| &e.livery).collect::<Vec<_>>()
            );
        }
    }
}
