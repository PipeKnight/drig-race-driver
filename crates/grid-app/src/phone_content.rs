//! `grid-app --phone-content [--check] [--game-root DIR]`, from the repository's root: the tracks, cars and events that a phone's import can add to
//! its base list, with every file each one needs (docs/ANDROID_TRACKS.md).
//!
//! Nothing here names a track or a car. The event menu's own catalog of the full installation gives the events
//! with their cars and tracks, and each track's and car's data names the files outside its folder:
//! - a track: its folder with all routes, the crowd its `organism_track_dataset.xml` lists, and the sound bank
//!   of its ambience (`track_model.local_audio_ambience`); where a layout is a road or a drift area, also what the
//!   format needs that a Custom Race runs as there;
//! - a car: its two folders, the sounds its `audio/carsetup.bin` row names, the driver's clips for its
//!   `vehicle_interior` row and the fonts of its cockpit's displays;
//! - an event: the rules of its format, the lines only its format speaks, the road's traffic, and the team's design
//!   where the menu has no other livery for one of its cars.
//!
//! The list goes into the APK beside `import.txt`: names, sizes and checksums, never contents.
use crate::event_menu::{Catalog, Kind, rules_file, traffic_car};
use crate::pause_menu::Labels;
use grid_formats::database::Database;
use grid_formats::game_fs;
use grid_tools::private_parameters::{hex, sha256};
use grid_tools::route::Route;
use grid_tools::speech::{Bank, Line};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;

/// The committed list.
const LIST: &str = "android/app/src/main/assets/grid-import/content.txt";
type Error = Box<dyn std::error::Error>;
type Files = BTreeSet<String>;

/// Files of a track or car folder that no reader opens: the original streams the props' larger textures from
/// `objectmips.nfs`, the port reads them from the props' own packages. A cockpit's `int_*_anim.xml` holds the same
/// values for every car (`reach.rs` has them), and its environment map belongs to a reflection the port does not draw.
fn unread(path: &str) -> bool {
    let path = path.to_ascii_lowercase();
    path.ends_with(".nfs")
        || path.starts_with("interiors/") && (path.ends_with("_anim.xml") || path.ends_with("_environmentmap.pssg"))
}

/// A name that the language file writes in capitals ("TIME TRIAL") like the others; short ones such as GT1 stay.
fn plain_name(label: &str) -> String {
    let word = |w: &str| {
        if w.len() < 4 || w.chars().any(|c| !c.is_uppercase()) {
            return w.to_owned();
        }
        let mut letters = w.chars();
        letters.next().into_iter().chain(letters.flat_map(char::to_lowercase)).collect()
    };
    label.split(' ').map(word).collect::<Vec<_>>().join(" ")
}

type Wanted = fn(Kind) -> bool;

/// The speech folders that only one format of event uses.
const SPEECH: [(&str, Wanted); 4] = [
    ("12_touge", |k| matches!(k, Kind::Touge | Kind::ProTouge)),
    ("13_drift", |k| matches!(k, Kind::DriftBattle | Kind::DriftGp | Kind::Freestyle)),
    ("14_dderby", |k| k == Kind::Demolition),
    ("15_Lemans", |k| k == Kind::LeMans),
];

/// The speeches that open an event of a format, one line of one of them (`race_start::Presentation::intro_cue`).
fn opening(kind: Kind) -> &'static [&'static str] {
    match kind {
        Kind::Touge | Kind::ProTouge => &[crate::race_start::TOUGE_CUE],
        Kind::DriftGp => &crate::race_start::RIVAL_CUES,
        _ => &[],
    }
}

/// `tracks/europe/milan/route_0` -> `europe/milan`.
fn track_of(route: &str) -> Option<String> {
    let mut parts = route.split('/').skip(1);
    Some(format!("{}/{}", parts.next()?, parts.next()?))
}

/// One event of the menu.
struct Event {
    key: String,
    name: String,
    /// It starts with any one of its cars; the others need them all, because their field draws from the pool.
    any_car: bool,
    cars: Vec<String>,
    tracks: Vec<String>,
}

/// What an installation offers a phone.
struct Content {
    tracks: BTreeMap<String, String>,
    cars: BTreeMap<String, String>,
    events: Vec<Event>,
    /// File -> the items that need it (`track:…`, `car:…`, `event:…`).
    files: BTreeMap<String, BTreeSet<String>>,
}

struct Finder<'a> {
    root: &'a Path,
    /// Every file by its name in lower case, with its own spelling.
    names: BTreeMap<String, String>,
    db: Database,
}

impl<'a> Finder<'a> {
    fn new(root: &'a Path) -> Result<Self, Error> {
        let mut names = BTreeMap::new();
        let mut folders = vec![String::new()];
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(root.join(&folder))? {
                let entry = entry?;
                let name = format!("{folder}{}", entry.file_name().to_string_lossy());
                if entry.file_type()?.is_dir() {
                    folders.push(name + "/");
                } else {
                    names.insert(name.to_ascii_lowercase(), name);
                }
            }
        }
        Ok(Self { root, names, db: grid_tools::read_database(root)? })
    }

    /// The file `name` in its own spelling.
    fn file(&self, name: &str) -> Result<String, Error> {
        let found = self.names.get(&name.to_ascii_lowercase());
        Ok(found.ok_or_else(|| format!("{name}: named by the game's data, not there"))?.clone())
    }

    /// Every file below `folder` that some reader opens.
    fn below(&self, folder: &str) -> impl Iterator<Item = String> + '_ {
        let folder = format!("{}/", folder.to_ascii_lowercase());
        let all = self.names.range(folder.clone()..).take_while(move |(name, _)| name.starts_with(&folder));
        all.filter(|(name, _)| !unread(name)).map(|(_, own)| own.clone())
    }

    fn track(&self, track: &str, routes: &[&str]) -> Result<Files, Error> {
        let folder = format!("tracks/{track}");
        let mut files: Files = self.below(&folder).collect();
        let crowd = grid_tools::tyre_smoke::read_xml(&self.root.join(self.file(&format!("{folder}/organism_track_dataset.xml"))?))?;
        for entry in &crowd.children {
            if let Some(name) = entry.attr("filename") {
                files.insert(self.file(name.trim_start_matches("/data/"))?);
            }
        }
        for route in routes {
            if let Some(name) = grid_tools::ambience_audio::location(self.root, &Route::new(route)?)?
                && let Some(bank) = grid_tools::ambience_audio::AutoPlay::bank_file(self.root, &name)?
            {
                files.insert(self.file(&bank)?);
            }
        }
        Ok(files)
    }

    fn car(&self, stem: &str) -> Result<Files, Error> {
        let mut files: Files = self.below(&format!("cars/{stem}")).chain(self.below(&format!("interiors/{stem}"))).collect();
        let setup = grid_tools::extra_content::car_setup(self.root, stem)?;
        let setup = setup.document();
        let setup = grid_formats::audio_car_setup::select(&setup, stem)?;
        for name in [setup.engine_ini, setup.gear_ini] {
            files.insert(self.file(name)?);
        }
        for bank in [setup.engine_bank, setup.mechanics_bank] {
            files.insert(self.file(&format!("audio/{bank}.WIP"))?);
        }
        if let Some(setup) = crate::reach::Setup::read(&self.db, stem)? {
            files.insert(self.file(crate::driver::clip_set(setup.small))?);
        }
        // The road's traffic has no interior.
        if let Ok(interior) = self.file(&format!("interiors/{stem}/int_{stem}.xml")) {
            let displays = grid_formats::interior::read_displays(&game_fs::read_to_string(self.root.join(interior))?)?;
            for font in displays.iter().filter_map(|d| d.font.as_deref()) {
                files.insert(self.file(&crate::dash::font_file(font))?);
            }
        }
        Ok(files)
    }

    fn event(&self, kind: Kind, lines: &[String], bank: &Bank) -> Result<Files, Error> {
        let mut files = Files::new();
        if let Some(car) = traffic_car(kind) {
            files = self.car(car)?;
        }
        for line in opening(kind).iter().flat_map(|cue| bank.lines(cue)) {
            files.insert(self.file(&line_path(&line))?);
        }
        if let Some(rules) = rules_file(kind) {
            files.insert(self.file(rules)?);
        }
        for (folder, has) in SPEECH {
            if has(kind) {
                let part = format!("/{folder}/").to_ascii_lowercase();
                for line in lines.iter().filter(|l| l.to_ascii_lowercase().contains(&part)) {
                    files.insert(self.file(line)?);
                }
            }
        }
        Ok(files)
    }
}

/// The English lines the ported events can play.
fn speech_lines(root: &Path) -> Result<Vec<String>, Error> {
    let lines = grid_tools::speech::Rules::load(root)?.playable_lines();
    Ok(lines.iter().map(line_path).filter(|p| game_fs::is_file(root.join(p))).collect())
}

fn line_path(line: &Line) -> String {
    line.path(Path::new(""), "en").to_string_lossy().replace('\\', "/")
}

impl Content {
    fn read(root: &Path) -> Result<Self, Error> {
        let labels = Labels::load(root);
        let catalog = Catalog::load(root, &labels);
        let finder = Finder::new(root)?;
        let lines = speech_lines(root)?;
        let bank = Bank::load(root)?;
        let mut out = Self {
            tracks: BTreeMap::new(),
            cars: BTreeMap::new(),
            events: Vec::new(),
            files: BTreeMap::new(),
        };
        let mut routes: BTreeMap<String, BTreeSet<&str>> = BTreeMap::new();
        for event in &catalog.types {
            let mut tracks = Vec::new();
            for layout in &event.layouts {
                let track = track_of(&layout.route).ok_or("a route without a track")?;
                out.tracks.entry(track.clone()).or_insert_with(|| layout.venue.clone());
                routes.entry(track.clone()).or_default().insert(&layout.route);
                if !tracks.contains(&track) {
                    tracks.push(track);
                }
            }
            // A Custom Race runs as the format of the layout's course, with any car: what that needs comes with the track.
            for layout in &event.layouts {
                if let (Kind::Custom, Some(format)) = (event.kind, layout.course.format()) {
                    let files = finder.event(format, &lines, &bank)?;
                    out.own(&format!("track:{}", track_of(&layout.route).ok_or("a route without a track")?), files);
                }
            }
            for car in &event.cars {
                out.cars.entry(car.clone()).or_insert_with(|| catalog.car_label(car));
            }
            let mut files = finder.event(event.kind, &lines, &bank)?;
            if catalog.needs_team_design(&event.key)
                && let Some(design) = crate::event_menu::team_design(root, &finder.db, None)
            {
                files.insert(finder.file("frontend/persistentdataupdate.xml")?);
                files.insert(finder.file(&format!("cars/user_liveries/liveries/{}", design.pattern))?);
            }
            out.own(&format!("event:{}", event.key), files);
            out.events.push(Event {
                key: event.key.clone(),
                name: plain_name(&event.label),
                any_car: matches!(event.kind, Kind::Custom | Kind::TimeTrial),
                cars: event.cars.clone(),
                tracks,
            });
        }
        for (track, routes) in &routes {
            let routes: Vec<&str> = routes.iter().copied().collect();
            out.own(&format!("track:{track}"), finder.track(track, &routes)?);
        }
        for car in out.cars.keys().cloned().collect::<Vec<_>>() {
            let files = finder.car(&car)?;
            out.own(&format!("car:{car}"), files);
        }
        Ok(out)
    }

    fn own(&mut self, item: &str, files: Files) {
        for file in files {
            self.files.entry(file).or_default().insert(item.to_owned());
        }
    }

    /// The list for `ContentList.java`: tab-separated lines, a version over all of them.
    fn text(&self, root: &Path) -> Result<String, Error> {
        let mut body = String::new();
        for (key, name) in &self.tracks {
            writeln!(body, "track\t{key}\t{name}")?;
        }
        for (key, name) in &self.cars {
            writeln!(body, "car\t{key}\t{name}")?;
        }
        for e in &self.events {
            let cars = if e.any_car { "any" } else { "all" };
            writeln!(body, "event\t{}\t{}\t{cars}\t{}\t{}", e.key, e.name, e.cars.join(","), e.tracks.join(","))?;
        }
        let names: Vec<&String> = self.files.keys().collect();
        let sums = grid_tools::parallel::map(names.len(), true, |i| -> Result<(usize, String), String> {
            let bytes = std::fs::read(root.join(names[i])).map_err(|e| format!("{}: {e}", names[i]))?;
            Ok((bytes.len(), hex(&sha256(&bytes))))
        });
        for ((file, items), sum) in self.files.iter().zip(sums) {
            let (size, sha) = sum?;
            writeln!(body, "{size}\t{sha}\t{file}\t{}", items.iter().cloned().collect::<Vec<_>>().join(","))?;
        }
        let version = hex(&sha256(body.as_bytes()));
        Ok(format!("grid-content 1\nversion {version}\n{body}"))
    }
}

/// Writes the list, or with `--check` compares it with the committed one.
pub(crate) fn command(args: &[String]) -> Result<(), Error> {
    let check = args.first().is_some_and(|a| a == "--check");
    let root = crate::game_root(crate::settings::load(if check { &args[1..] } else { args })?.root)?;
    // Phones offer the original's content only (`Content::default`).
    grid_tools::extra_content::install(&root, grid_tools::extra_content::Content::Off);
    let content = Content::read(&root)?;
    let text = content.text(&root)?;
    println!(
        "phone_content tracks={} cars={} events={} files={}",
        content.tracks.len(), content.cars.len(), content.events.len(), content.files.len()
    );
    if check {
        if std::fs::read_to_string(LIST)?.replace("\r\n", "\n") != text {
            return Err(format!("{LIST} is stale: run grid-app --phone-content and commit it").into());
        }
        println!("phone_content current");
    } else {
        std::fs::write(LIST, text)?;
        println!("phone_content wrote {LIST}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: &str = include_str!("../../../android/app/src/main/assets/grid-import/import.txt");

    fn root() -> std::path::PathBuf {
        std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT").into()
    }

    /// The paths of the import's base list, lower case.
    fn base() -> BTreeSet<String> {
        BASE.lines().filter_map(|l| l.split('\t').nth(2)).map(str::to_ascii_lowercase).collect()
    }

    #[test]
    fn a_track_is_named_by_its_place_and_streamed_mips_stay_behind() {
        assert_eq!(track_of("tracks/europe/milan/route_0").as_deref(), Some("europe/milan"));
        assert_eq!(track_of("tracks/europe"), None);
        assert!(unread("tracks/europe/milan/objectmips.nfs") && !unread("tracks/europe/milan/objects.pssg"));
        assert!(unread("interiors/lac/int_lac_anim.xml") && !unread("interiors/lac/int_lac.xml"));
    }

    #[test]
    fn names_in_capitals_are_written_like_the_others() {
        assert_eq!(plain_name("TIME TRIAL"), "Time Trial");
        assert_eq!(plain_name("GT1"), "GT1");
        assert_eq!(plain_name("24 Hours of Le Mans"), "24 Hours of Le Mans");
    }

    /// The import's list would else call a car of the base import incomplete, and ask for an event at a track
    /// where the race already runs.
    #[test]
    fn the_cars_of_the_base_list_lack_nothing() {
        let base = base();
        let list = include_str!("../../../android/app/src/main/assets/grid-import/content.txt");
        let mut cars = BTreeSet::new();
        for file in &base {
            if let Some((car, _)) = file.strip_prefix("cars/").and_then(|f| f.split_once('/')) {
                cars.insert(format!("car:{car}"));
            }
        }
        assert!(!cars.is_empty());
        for line in list.lines() {
            let fields: Vec<&str> = line.split('\t').collect();
            if let [_, _, file, items] = fields[..]
                && !base.contains(&file.to_ascii_lowercase())
            {
                assert!(!items.split(',').any(|i| cars.contains(i)), "{file} is not in the base list");
            }
        }
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT purchased source"]
    fn the_committed_list_is_the_installations() {
        let root = root();
        let text = Content::read(&root).unwrap().text(&root).unwrap();
        let committed = include_str!("../../../android/app/src/main/assets/grid-import/content.txt");
        assert!(committed.replace("\r\n", "\n") == text, "run grid-app --phone-content and commit content.txt");
    }

    /// A speech folder is in the base list, comes with an event, or belongs to the career, which phones lack.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT purchased source"]
    fn every_speech_folder_has_its_place() {
        const CAREER: [&str; 2] = ["00_garage", "02_intro_race"];
        let base = base();
        for line in speech_lines(&root()).unwrap() {
            let folder = line.split('/').nth(3).unwrap();
            let known = CAREER.contains(&folder) || SPEECH.iter().any(|(f, _)| *f == folder);
            assert!(known || base.contains(&line.to_ascii_lowercase()), "{line}");
        }
    }

    /// For every event with one of its tracks: a phone with the base list and just that choice is offered that
    /// event on every route of the track that the full installation offers, in the menu's own words.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT purchased source"]
    fn each_choice_brings_what_the_menu_asks_for() {
        let root = root();
        let labels = Labels::load(&root);
        let full = Catalog::load(&root, &labels);
        let content = Content::read(&root).unwrap();
        let db = grid_tools::read_database(&root).unwrap();
        let mut checked = 0;
        for event in &content.events {
            for track in &event.tracks {
                let mut items: BTreeSet<String> = [format!("track:{track}"), format!("event:{}", event.key)].into();
                items.extend(event.cars.iter().map(|c| format!("car:{c}")));
                let mut phone = base();
                phone.extend(content.files.iter().filter(|(_, i)| !i.is_disjoint(&items)).map(|(f, _)| f.to_ascii_lowercase()));
                let present = |path: &str| {
                    let folder = format!("{}/", path.to_ascii_lowercase());
                    phone.range(folder.clone()..).next().is_some_and(|f| f.starts_with(&folder))
                };
                let menu = Catalog::build(Some(&db), &labels, &present, |route, _| {
                    let files = ["track.jpk", "progress_track.xml", "ai_track.xml", "grids.pssg"];
                    if files.iter().all(|f| phone.contains(&format!("{route}/{f}"))) { 99 } else { 0 }
                }, |route| crate::event_menu::known_course(&root, route).filter(|(course, _)| course.runs(|file| {
                    phone.contains(&file.to_ascii_lowercase()) || present(file)
                })));
                let routes = |c: &Catalog| -> BTreeSet<String> {
                    let own = c.find(&event.key).map(|e| e.layouts.iter().map(|l| l.route.clone()));
                    own.into_iter().flatten().filter(|r| track_of(r).as_ref() == Some(track)).collect()
                };
                assert!(routes(&full).is_subset(&routes(&menu)), "{} at {track}", event.key);
                checked += 1;
            }
        }
        assert!(checked > 100, "{checked}");
    }
}
