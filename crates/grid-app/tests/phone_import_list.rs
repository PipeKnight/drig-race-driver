//! A phone has only the game files of the import list (docs/ANDROID.md
//! "Importing the game data"). Code that opens another one works on every
//! desktop and fails on every phone: v0.1.4 was silent in collisions that way,
//! and the race numbers of F1982 were skipped on all cars (F1998).
//!
//! This test needs no game files, so it runs in every gate: each path of a game
//! file that the sources spell out is on the list, or stands in
//! `NOT_ON_A_PHONE` with the reason why no phone opens it. Paths put together
//! from single names are out of its reach; the race that
//! `tools/build_android.ps1 -Player` runs on the listed files alone covers them.
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

/// The folders at the top of the installation.
const FOLDERS: [&str; 26] = [
    "actionmap",
    "ai",
    "anims",
    "audio",
    "cars",
    "characters",
    "cutscene",
    "database",
    "dlc_info",
    "effects",
    "forcefeedback",
    "frontend",
    "gameconfig",
    "ghostlaps",
    "interiors",
    "language",
    "openal",
    "osd",
    "postprocess",
    "shaderpack",
    "simplefonts",
    "skidmarks",
    "system",
    "track_sponsors",
    "tracks",
    "video",
];

/// `extra_content::CAR_FILES`, `@` for a car's folder name.
const PACK_CHECK: &str =
    "names for the completeness check of an extra-content pack's cars; the import brings no pack";

const MUSIC: &str =
    "the music, 333 MB: the import does not bring it, and the game looks whether it is there first";

/// Paths no phone opens (`@` for any car's folder), each with the reason. An entry that the sources no
/// longer spell out, or that is on the list by now, fails the test as well.
const NOT_ON_A_PHONE: &[(&str, &str)] = &[
    (
        "audio/carsetup_*.xml",
        "an extra-content pack's; the import brings no pack, and a missing one is skipped",
    ),
    ("audio/dlc*", "an extra-content pack's"),
    ("cars/@/@.csv", PACK_CHECK),
    ("cars/@/@.ned", PACK_CHECK),
    ("cars/@/@_ao.pssg", PACK_CHECK),
    ("cars/@/@_gen_high.pssg", PACK_CHECK),
    ("cars/@/@_gen_low.pssg", PACK_CHECK),
    ("cars/@/@_highlod.pssg", PACK_CHECK),
    ("cars/@/@_livery.pssg", PACK_CHECK),
    ("cars/@/@_lowlod.pssg", PACK_CHECK),
    ("cars/@/decals.xml", PACK_CHECK),
    (
        "cars/@/livery_00/textures_high/@_tex_high_00.pssg",
        PACK_CHECK,
    ),
    (
        "cars/@/livery_00/textures_low/@_tex_low_00.pssg",
        PACK_CHECK,
    ),
    (
        "cars/@/livery_user/textures_high/@_tex_high_user.pssg",
        PACK_CHECK,
    ),
    (
        "cars/@/livery_user/textures_low/@_tex_low_user.pssg",
        PACK_CHECK,
    ),
    ("interiors/@/int_@.pssg", PACK_CHECK),
    ("interiors/@/int_@.xml", PACK_CHECK),
    ("database/dlc-database-a*.bin", "an extra-content pack's"),
    ("language/language_*_dlc_*.lng", "an extra-content pack's"),
    (
        "cars/@/livery_hero/textures_high/*_tex_high_hero.pssg",
        "most cars have no such livery; the menu asks before it offers one",
    ),
    (
        "frontend/b_garage.pssg",
        "the career's podium and livery pages",
    ),
    ("frontend/b_garage_01.pssg", "the career's livery page"),
    ("audio/*.wio", MUSIC),
    ("audio/music/music0*.wim", MUSIC),
    ("audio/music/raceend.wim", MUSIC),
    ("audio/music/replay*.wim", MUSIC),
    ("gameconfig/ebay.xml", "the career"),
    ("gameconfig/rewards.xml", "the career"),
    ("gameconfig/season_leaderboards_setup.xml", "the career"),
];

/// The base list, which every import copies, and the files the player may add (docs/ANDROID_TRACKS.md): those of
/// a track or car come with it, the rest with an event.
fn list() -> Vec<String> {
    let base = include_str!("../../../android/app/src/main/assets/grid-import/import.txt");
    let added = include_str!("../../../android/app/src/main/assets/grid-import/content.txt");
    let base = base.lines().filter_map(|line| line.split('\t').nth(2));
    let added = added.lines().filter_map(|line| {
        let mut parts = line.split('\t').skip(2);
        let (path, owners) = (parts.next()?, parts.next()?);
        let own = ["cars/", "characters/", "interiors/", "simplefonts/", "tracks/"].iter().any(|f| path.starts_with(f));
        (path.contains('/') && (own || owners.contains("event:"))).then_some(path)
    });
    base.chain(added).map(str::to_ascii_lowercase).collect()
}

/// `text` without its `#[cfg(test)] mod … { … }` blocks and comment lines,
/// with the line numbers kept.
fn code(text: &str) -> Vec<(usize, &str)> {
    let mut out = Vec::new();
    let mut lines = text.lines().enumerate().peekable();
    while let Some((n, line)) = lines.next() {
        if line.trim() == "#[cfg(test)]"
            && let Some((_, next)) = lines.peek()
            && next.trim_start().starts_with("mod ")
            && next.ends_with('{')
        {
            let end = format!("{}}}", &line[..line.len() - line.trim_start().len()]);
            for (_, inner) in lines.by_ref() {
                if inner == end {
                    break;
                }
            }
        } else if !line.trim_start().starts_with("//") {
            out.push((n + 1, line));
        }
    }
    out
}

/// The string literals of one line; a literal over several lines is no path.
fn literals(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut open: Option<String> = None;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match (&mut open, c) {
            (Some(text), '\\') => text.extend(chars.next()),
            (Some(_), '"') => out.extend(open.take()),
            (Some(text), c) => text.push(c),
            (None, '\'') if chars.peek() == Some(&'"') => drop(chars.next()),
            (None, '"') => open = Some(String::new()),
            (None, _) => {}
        }
    }
    out
}

/// The game path a literal spells out, lower case, `*` for each `{…}`.
fn game_path(literal: &str) -> Option<String> {
    let lower = literal.to_ascii_lowercase();
    let (folder, rest) = lower.split_once('/')?;
    if !FOLDERS.contains(&folder) || rest.is_empty() {
        return None;
    }
    // "effects/weather_fx.xml: {e}" is an error's text.
    let path = lower.split(": ").next()?.trim_end_matches('/');
    let mut out = String::new();
    let mut inside = false;
    for c in path.chars() {
        match c {
            '{' => inside = true,
            '}' => {
                inside = false;
                out.push('*');
            }
            c if !inside => out.push(c),
            _ => {}
        }
    }
    (!out.contains(' ')).then_some(out)
}

/// Whether `pattern` (`*` for any text) is `path` or a folder above it.
fn names(pattern: &str, path: &str) -> bool {
    match pattern.split_once('*') {
        None => path
            .strip_prefix(pattern)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/')),
        Some((head, tail)) => path.strip_prefix(head).is_some_and(|rest| {
            (0..=rest.len()).any(|i| rest.is_char_boundary(i) && names(tail, &rest[i..]))
        }),
    }
}

/// The paths to look up for one spelled-out path: a car's file for each car on
/// the phone. None for a track the phone does not have: the menu offers only
/// the routes whose files are there.
fn wanted(path: &str, cars: &BTreeSet<&str>, list: &[String]) -> Vec<String> {
    let parts: Vec<&str> = path.split('/').collect();
    match parts[..] {
        ["cars" | "interiors", "*", ..] => cars
            .iter()
            // Nobody sits in the road's traffic: the game has no interior of it.
            .filter(|car| parts[0] == "cars" || **car != grid_tools::touge_traffic::MODEL)
            .map(|car| path.replacen("/*", &format!("/{car}"), 1))
            .collect(),
        ["tracks", region, track, ..] if !region.contains('*') && !track.contains('*') => {
            let route = parts.get(3).filter(|r| r.starts_with("route_"));
            let folder = route.map_or(format!("tracks/{region}/{track}"), |r| {
                format!("tracks/{region}/{track}/{r}")
            });
            if list.iter().any(|f| names(&folder, f)) {
                vec![path.to_owned()]
            } else {
                Vec::new()
            }
        }
        _ => vec![path.to_owned()],
    }
}

fn sources(folder: &Path, out: &mut Vec<std::path::PathBuf>) {
    for entry in fs::read_dir(folder).unwrap().map(|e| e.unwrap().path()) {
        let name = entry.file_name().unwrap().to_string_lossy().into_owned();
        if entry.is_dir() {
            // The command line tools never run on a phone.
            if name != "bin" && name != "tests" {
                sources(&entry, out);
            }
        } else if name.ends_with(".rs") && !name.ends_with("tests.rs") {
            out.push(entry);
        }
    }
}

#[test]
fn every_game_file_the_sources_name_is_on_the_phones_import_list() {
    let list = list();
    let cars: BTreeSet<&str> = list
        .iter()
        .filter_map(|f| f.strip_prefix("cars/")?.split_once('/'))
        .filter(|(car, file)| *file == format!("{car}.ned"))
        .map(|(car, _)| car)
        .collect();
    assert!(
        list.len() > 1500 && cars.len() > 1,
        "{} files, cars {cars:?}",
        list.len()
    );

    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut files = Vec::new();
    for name in ["grid-app", "grid-formats", "grid-tools", "grid-world"] {
        sources(&crates.join(name).join("src"), &mut files);
    }
    let mut spelled: BTreeMap<String, String> = BTreeMap::new();
    for file in &files {
        let text = fs::read_to_string(file).unwrap();
        for (n, line) in code(&text) {
            for path in literals(line).iter().filter_map(|l| game_path(l)) {
                let place = file
                    .strip_prefix(crates)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                spelled
                    .entry(path)
                    .or_insert_with(|| format!("{place}:{n}"));
            }
        }
    }
    assert!(
        spelled.len() > 60,
        "only {} paths found in {} sources",
        spelled.len(),
        files.len()
    );

    let mut unknown = Vec::new();
    let mut used = BTreeSet::new();
    for (path, place) in &spelled {
        for path in wanted(path, &cars, &list) {
            if list.iter().any(|f| names(&path, f)) {
                continue;
            }
            // The same file of any car.
            let any_car = path.strip_prefix("cars/").and_then(|p| p.split_once('/')).map(|(_, file)| format!("cars/@/{file}"));
            match NOT_ON_A_PHONE.iter().position(|(known, _)| *known == path || any_car.as_deref() == Some(*known)) {
                Some(i) => drop(used.insert(i)),
                None => unknown.push(format!("{path} ({place})")),
            }
        }
    }
    assert!(
        unknown.is_empty(),
        "game files that a phone does not have. Add them to tools/push_android_data.ps1 and run tools/make_import_manifest.ps1, \
         or, if no phone opens them, to NOT_ON_A_PHONE with the reason:\n{}",
        unknown.join("\n")
    );
    let stale: Vec<_> = NOT_ON_A_PHONE
        .iter()
        .enumerate()
        .filter(|(i, _)| !used.contains(i))
        .map(|(_, (path, _))| path)
        .collect();
    assert!(
        stale.is_empty(),
        "entries of NOT_ON_A_PHONE without use: {stale:?}"
    );
}

#[test]
fn paths_are_read_from_code_only() {
    let text = "let a = \"cars/x/y.ned\"; // see\n// \"cars/no.xml\"\n#[cfg(test)]\nmod tests {\n    \"cars/test.xml\"\n}\nlet b = ['\"', 'c'];\n";
    let found: Vec<_> = code(text)
        .iter()
        .flat_map(|(n, l)| literals(l).into_iter().map(move |t| (*n, t)))
        .collect();
    assert_eq!(found, [(1, "cars/x/y.ned".to_owned())]);
    assert_eq!(
        game_path("cars/{stem}/{stem}_highLOD.pssg").unwrap(),
        "cars/*/*_highlod.pssg"
    );
    assert_eq!(
        game_path("effects/weather_fx.xml: {e}").unwrap(),
        "effects/weather_fx.xml"
    );
    assert_eq!(game_path("application/json"), None);
    assert!(names(
        "cars/lac/*_highlod.pssg",
        "cars/lac/lac_highlod.pssg"
    ));
    assert!(names("cars/lac", "cars/lac/lac.ned") && !names("cars/la", "cars/lac/lac.ned"));
}
