// Mods in the DRIG folder: which are there, putting one in, taking one out.
// What an install displaces moves to `local/track-converter/previous`, one version
// per mod, where Undo finds it. A removal deletes the track with that version.
use grid_formats::database;
use std::{
    fs, io,
    path::{Path, PathBuf},
    process::Command,
};

pub struct Installed {
    /// The mod's folder.
    pub name: String,
    /// The track's name in the menus.
    pub title: String,
    pub pack: u32,
    /// Track folders, one per layout.
    pub layouts: Vec<String>,
    /// What the menus call each layout.
    pub called: Vec<String>,
    /// DRIG's name for each layout's route.
    pub routes: Vec<String>,
    /// Whether races and drift events are offered on each layout.
    pub events: Vec<Events>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Events {
    pub race: bool,
    pub drift: bool,
}

pub fn mods(drig: &Path) -> PathBuf {
    drig.join("DRIG-data").join("mods")
}

/// The game's executable: the newest by name, as `DRIG-v0.1.5-windows-x86_64.exe`.
pub fn executable(drig: &Path) -> Option<PathBuf> {
    let mut found: Vec<_> = names(drig).into_iter().filter(|n| n.to_lowercase().starts_with("drig") && n.ends_with(".exe")).collect();
    found.sort();
    found.pop().map(|n| drig.join(n))
}

fn names(folder: &Path) -> Vec<String> {
    let mut out: Vec<_> = fs::read_dir(folder)
        .map(|d| d.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect())
        .unwrap_or_default();
    out.sort();
    out
}

fn pack(folder: &Path) -> Option<u32> {
    names(&folder.join("database"))
        .iter()
        .find_map(|n| n.strip_prefix("dlc-database-a")?.strip_suffix(".bin")?.parse().ok())
        .filter(|n| (4..=9).contains(n))
}

/// The keys and texts of a DRIG language file: a table of offset pairs, then all keys, then all texts.
fn texts(bytes: &[u8]) -> Option<Vec<(String, String)>> {
    let word = |at: usize| Some(u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?) as usize);
    let text = |at: usize| {
        let rest = bytes.get(at..)?;
        Some(String::from_utf8_lossy(&rest[..rest.iter().position(|b| *b == 0)?]).into_owned())
    };
    let table = bytes.windows(4).position(|w| w == b"SIDA")? + 8;
    let count = word(table)?;
    let keys = table.checked_add(count.checked_mul(8)?)? + 4;
    if bytes.get(keys..keys + 4)? != b"SIDB" {
        return None;
    }
    let values = keys + 8 + word(keys + 4)?;
    if bytes.get(values..values + 4)? != b"LNGB" {
        return None;
    }
    (0..count)
        .map(|i| Some((text(keys + 8 + word(table + 4 + 8 * i)?)?, text(values + 8 + word(table + 8 + 8 * i)?)?)))
        .collect()
}

/// The English names a mod brings: `db_chicago` for the track, `db_chicago_2_0` for a layout.
fn menu_names(folder: &Path) -> Vec<(String, String)> {
    let languages = folder.join("language");
    names(&languages)
        .iter()
        .find(|n| n.starts_with("language_eng_dlc_"))
        .and_then(|n| texts(&fs::read(languages.join(n)).ok()?))
        .unwrap_or_default()
}

/// The track's name in the menus, or its folder's when the mod brings none.
pub fn title(folder: &Path) -> String {
    menu_names(folder)
        .into_iter()
        .filter(|(key, text)| key.starts_with("db_") && !text.trim().is_empty())
        .min_by_key(|(key, _)| key.len())
        .map(|(_, text)| text)
        .unwrap_or_else(|| folder.file_name().unwrap_or_default().to_string_lossy().into_owned())
}

/// The events of every layout in a mod's database pack, by the layout's folder.
fn events(game: &Path, folder: &Path, pack: u32) -> Option<Vec<(String, Events)>> {
    let schema = fs::read(game.join("database/schema.bin")).ok()?;
    let db = database::read(&schema, &fs::read(folder.join(format!("database/dlc-database-a{pack}.bin"))).ok()?).ok()?;
    let offered: Vec<_> = db
        .table("free_race_track_pool")?
        .rows()
        .filter_map(|r| Some((r.int("track_model_id")?, matches!(r.text("name")?, "drift_battle" | "drift_gp"))))
        .collect();
    let models = db.table("track_model")?.rows();
    Some(
        models
            .filter_map(|m| {
                let has = |drift| offered.iter().any(|o| *o == (m.int("id").unwrap_or(-1), drift));
                Some((m.text("file_string")?.to_owned(), Events { race: has(false), drift: has(true) }))
            })
            .collect(),
    )
}

/// DRIG's settings with this event as the last one chosen, which `--race` starts.
/// DRIG takes the car, laps and opponents that fit when the kept ones do not.
fn choose(settings: &str, kind: &str, route: &str) -> String {
    let (mut out, mut inside, mut found) = (Vec::new(), false, false);
    let event = [format!("type = {kind}"), format!("route = {route}")];
    for line in settings.lines() {
        if line.trim_start().starts_with('[') {
            inside = line.trim() == "[event]";
        } else if inside && line.split_once('=').is_some_and(|(key, _)| matches!(key.trim(), "type" | "route")) {
            continue;
        }
        out.push(line.to_owned());
        if inside && !found {
            found = true;
            out.extend(event.clone());
        }
    }
    if !found {
        out.push("[event]".into());
        out.extend(event);
    }
    out.join("\n") + "\n"
}

/// Makes this the event that DRIG starts with `--race`.
pub fn choose_event(drig: &Path, kind: &str, route: &str) -> io::Result<()> {
    let file = drig.join("DRIG-data/settings.ini");
    let now = match fs::read_to_string(&file) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
        now => now?,
    };
    // Written beside it first, so that a failure leaves the settings whole.
    let new = file.with_extension("ini.new");
    fs::write(&new, choose(&now, kind, route))?;
    fs::rename(new, file)
}

/// The mods that add tracks: those with a database pack of their own. `game` is the GRID folder.
pub fn list(drig: &Path, game: &Path) -> Vec<Installed> {
    let mods = mods(drig);
    names(&mods)
        .into_iter()
        .filter_map(|name| {
            let folder = mods.join(&name);
            let pack = pack(&folder)?;
            let regions = folder.join("tracks");
            let found: Vec<_> =
                names(&regions).into_iter().flat_map(|r| names(&regions.join(&r)).into_iter().map(move |l| (r.clone(), l))).collect();
            let routes = found.iter().map(|(r, l)| format!("tracks/{r}/{l}/route_0")).collect();
            let layouts: Vec<_> = found.into_iter().map(|(_, l)| l).collect();
            let offered = events(game, &folder, pack).unwrap_or_default();
            let events = layouts
                .iter()
                .map(|l| offered.iter().find(|o| o.0 == *l).map_or(Events { race: true, drift: false }, |o| o.1))
                .collect();
            let known = menu_names(&folder);
            let called = layouts
                .iter()
                .map(|l| known.iter().find(|(key, _)| *key == format!("db_{l}_0")).map_or_else(|| l.clone(), |(_, text)| text.clone()))
                .collect();
            Some(Installed { title: title(&folder), name, pack, layouts, called, routes, events })
        })
        .collect()
}

/// The pack number for a mod: its present one, else the first free one.
pub fn pack_for(installed: &[Installed], name: &str) -> Option<u32> {
    installed
        .iter()
        .find(|i| i.name == name)
        .map(|i| i.pack)
        .or_else(|| (4..=9).find(|n| installed.iter().all(|i| i.pack != *n)))
}

/// Whether a DRIG is running; its files must not change under it. An answer
/// that cannot be had counts as yes.
pub fn running() -> bool {
    let mut command = Command::new("tasklist");
    crate::hidden(&mut command).args(["/FO", "CSV", "/NH"]).output().map_or(true, |out| {
        !out.status.success()
            || String::from_utf8_lossy(&out.stdout).lines().any(|l| l.to_lowercase().starts_with("\"drig"))
    })
}

fn copy(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

/// Moves a folder, by copying when the target is on another drive. The source
/// goes only after a complete copy.
fn shift(from: &Path, to: &Path) -> io::Result<()> {
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent)?;
    }
    if fs::rename(from, to).is_ok() {
        return Ok(());
    }
    copy(from, to)?;
    fs::remove_dir_all(from)
}

fn clear(folder: &Path) -> io::Result<()> {
    if folder.exists() { fs::remove_dir_all(folder) } else { Ok(()) }
}

/// Puts the finished mod at `new` into DRIG; the version it replaces goes to `previous`.
pub fn install(drig: &Path, previous: &Path, new: &Path, name: &str) -> io::Result<()> {
    if running() {
        return Err(io::Error::other("DRIG is running: close it first"));
    }
    // Copied beside the mods first, so that DRIG never sees half a mod.
    let incoming = drig.join("DRIG-data").join("incoming-tracks").join(name);
    clear(&incoming)?;
    shift(new, &incoming)?;
    let place = mods(drig).join(name);
    if place.exists() {
        clear(&previous.join(name))?;
        shift(&place, &previous.join(name))?;
    } else {
        clear(&previous.join(name))?; // of a track that has been removed since
    }
    fs::create_dir_all(mods(drig))?;
    fs::rename(&incoming, &place)?;
    // Only goes when it is empty.
    let _ = fs::remove_dir(drig.join("DRIG-data").join("incoming-tracks"));
    Ok(())
}

pub fn remove(drig: &Path, previous: &Path, name: &str) -> io::Result<()> {
    if running() {
        return Err(io::Error::other("DRIG is running: close it first"));
    }
    clear(&mods(drig).join(name))?;
    clear(&previous.join(name))
}

/// Brings the previous version back; the present one becomes the previous.
pub fn undo(drig: &Path, previous: &Path, name: &str) -> io::Result<()> {
    let waiting = previous.with_file_name("undo").join(name);
    clear(&waiting)?;
    shift(&previous.join(name), &waiting)?;
    let used = pack(&waiting);
    let clash = list(drig, Path::new("")).into_iter().find(|i| Some(i.pack) == used && i.name != name);
    let result = match clash {
        Some(other) => Err(io::Error::other(format!("{} now has its pack number {}", other.name, other.pack))),
        None => install(drig, previous, &waiting, name),
    };
    if result.is_err() && waiting.exists() {
        shift(&waiting, &previous.join(name))?;
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a_mod(folder: &Path, pack: u32, mark: &str) {
        fs::create_dir_all(folder.join("database")).unwrap();
        fs::create_dir_all(folder.join("tracks/europe/sepang/route_0")).unwrap();
        fs::write(folder.join(format!("database/dlc-database-a{pack}.bin")), mark).unwrap();
    }

    fn mark(folder: &Path, pack: u32) -> String {
        fs::read_to_string(folder.join(format!("database/dlc-database-a{pack}.bin"))).unwrap()
    }

    #[test]
    fn install_update_undo_and_remove() {
        if running() {
            return; // the functions refuse while a game is open
        }
        let base = std::env::temp_dir().join(format!("track-converter-{}", std::process::id()));
        let (drig, previous, new) = (base.join("drig"), base.join("previous"), base.join("new/sepang"));
        let place = mods(&drig).join("sepang");
        a_mod(&new, 4, "one");
        install(&drig, &previous, &new, "sepang").unwrap();
        assert!(!new.exists() && !drig.join("DRIG-data/incoming-tracks").exists());
        let found = list(&drig, &base);
        assert_eq!((found[0].pack, found[0].layouts.as_slice()), (4, ["sepang".to_owned()].as_slice()));
        assert_eq!((pack_for(&found, "sepang"), pack_for(&found, "hockenheim")), (Some(4), Some(5)));
        a_mod(&new, 4, "two");
        install(&drig, &previous, &new, "sepang").unwrap();
        assert_eq!((mark(&place, 4), mark(&previous.join("sepang"), 4)), ("two".into(), "one".into()));
        undo(&drig, &previous, "sepang").unwrap();
        assert_eq!((mark(&place, 4), mark(&previous.join("sepang"), 4)), ("one".into(), "two".into()));
        // The number of the version before belongs to another track: Undo refuses and keeps both.
        a_mod(&mods(&drig).join("paris"), 5, "paris");
        clear(&previous.join("sepang")).unwrap();
        a_mod(&previous.join("sepang"), 5, "five");
        assert!(undo(&drig, &previous, "sepang").is_err());
        assert_eq!((mark(&place, 4), mark(&previous.join("sepang"), 5)), ("one".into(), "five".into()));
        remove(&drig, &previous, "sepang").unwrap();
        assert!(!place.exists() && !previous.join("sepang").exists() && mods(&drig).join("paris").exists());
        // A version left over from a removed track is not what a new install replaces.
        a_mod(&previous.join("sepang"), 4, "old");
        a_mod(&new, 4, "new");
        install(&drig, &previous, &new, "sepang").unwrap();
        assert!(!previous.join("sepang").exists());
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn names_come_from_the_language_file() {
        let entries = [("db_chicago", "Chicago New"), ("db_chicago_0", "THE LOOP"), ("db_chicago_2_0", "WABASH RUN")];
        let (mut table, mut keys, mut values) = (vec![], vec![], vec![]);
        for (key, text) in entries {
            table.extend((keys.len() as u32).to_be_bytes());
            table.extend((values.len() as u32).to_be_bytes());
            keys.extend([key.as_bytes(), &[0]].concat());
            values.extend([text.as_bytes(), &[0]].concat());
        }
        let size = |v: &[u8]| (v.len() as u32).to_be_bytes().to_vec();
        let file = [b"LNGT\0\0\0\0SIDA".to_vec(), size(&table), 3u32.to_be_bytes().to_vec(), table.clone(),
            b"SIDB".to_vec(), size(&keys), keys.clone(), b"LNGB".to_vec(), size(&values), values.clone()].concat();
        let drig = std::env::temp_dir().join(format!("track-converter-names-{}", std::process::id()));
        let folder = mods(&drig).join("chicago");
        a_mod(&folder, 8, "x");
        fs::rename(folder.join("tracks/europe/sepang"), folder.join("tracks/europe/chicago_2")).unwrap();
        assert_eq!(title(&folder), "chicago");
        fs::create_dir_all(folder.join("language")).unwrap();
        fs::write(folder.join("language/language_eng_dlc_8.lng"), &file).unwrap();
        let found = list(&drig, &drig);
        assert_eq!(found[0].routes, ["tracks/europe/chicago_2/route_0"]);
        assert_eq!((found[0].title.as_str(), found[0].called.as_slice()), ("Chicago New", ["WABASH RUN".to_owned()].as_slice()));
        assert!((0..file.len()).all(|end| texts(&file[..end]).is_none()));
        fs::remove_dir_all(drig).unwrap();
    }

    #[test]
    fn a_chosen_event_changes_nothing_else() {
        let before = "[video]\ntype = x\n[event]\ntype = gt1\nroute = a\ncar = sup\n[sound]\nmusic = 50\n";
        let after = "[video]\ntype = x\n[event]\ntype = drift_gp\nroute = b\ncar = sup\n[sound]\nmusic = 50\n";
        assert_eq!(choose(before, "drift_gp", "b"), after);
        assert_eq!(choose(after, "drift_gp", "b"), after);
        assert_eq!(choose("[sound]\n", "gt1", "a"), "[sound]\n[event]\ntype = gt1\nroute = a\n");
    }

    #[test]
    fn six_tracks_are_the_limit() {
        let full: Vec<_> = (4..=9).map(|pack| Installed { name: pack.to_string(), title: String::new(), pack, layouts: vec![], called: vec![], routes: vec![], events: vec![] }).collect();
        assert_eq!((pack_for(&full, "new"), pack_for(&full, "7")), (None, Some(7)));
    }
}
