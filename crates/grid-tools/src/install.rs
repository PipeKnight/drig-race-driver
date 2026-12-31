//! Finding the purchased installation and reading its Windows-cased paths on
//! case-sensitive filesystems (docs/PLATFORMS_AND_INPUT_RESEARCH.md 1.4, P5).
//!
//! Discovery reads the Steam library manifests and, on Windows, the GOG
//! installation path from the registry. On macOS also try Feral GRID.app.
//! Nothing is written.
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Steam app id of Race Driver: GRID (from the owner's `appmanifest_12750.acf`).
pub const STEAM_APP_ID: u32 = 12750;
/// A file every supported installation has; used to accept a candidate folder.
pub const MARKER: &str = "cars/lac/lac.ned";

/// Case-insensitive view of one installation directory. Data files name each
/// other with Windows casing; on Linux and Android the real names can differ.
/// The index is built once from a directory listing.
pub struct FileIndex {
    root: PathBuf,
    names: HashMap<String, PathBuf>,
}

impl FileIndex {
    /// Lists every file under `root` (no symlink following, depth 32).
    pub fn build(root: &Path) -> std::io::Result<Self> {
        let mut names = HashMap::new();
        let mut stack = vec![(PathBuf::new(), 0)];
        while let Some((relative, depth)) = stack.pop() {
            for entry in std::fs::read_dir(root.join(&relative))? {
                let entry = entry?;
                let kind = entry.file_type()?;
                let path = relative.join(entry.file_name());
                if kind.is_dir() && depth < 32 {
                    stack.push((path.clone(), depth + 1));
                }
                if kind.is_dir() || kind.is_file() {
                    // The first spelling wins if two names differ only in case.
                    names.entry(key(&path.to_string_lossy())).or_insert(path);
                }
            }
        }
        Ok(Self {
            root: root.to_path_buf(),
            names,
        })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Number of indexed files and directories.
    pub fn len(&self) -> usize {
        self.names.len()
    }

    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }

    /// The real path of `relative` (`/` or `\` separated, any casing), or None.
    pub fn find(&self, relative: &str) -> Option<PathBuf> {
        self.names.get(&key(relative)).map(|p| self.root.join(p))
    }

    /// The exact path when it exists, else the indexed spelling, else the
    /// exact path (so the caller's open reports the missing file).
    pub fn resolve(&self, relative: &str) -> PathBuf {
        let exact = self.root.join(relative);
        if grid_formats::game_fs::exists(&exact) {
            return on_disk(exact);
        }
        self.find(relative).unwrap_or(exact)
    }
}

/// `root/relative` for a name the code derives (for example
/// `interiors/{stem}/int_{stem}_anims.pssg`) when the shipped file spells it
/// differently: the exact path when it exists, else the path whose components
/// match ignoring ASCII case, else the exact path (so the caller's open or
/// `is_file` reports it missing). Windows and macOS find every spelling
/// anyway; Linux and Android storage do not, where the Viper's
/// `int_VIP_anims.pssg` was missed and its cockpit wheel stood still (F921).
/// Only a miss lists directories, one per path component.
pub fn resolve_case(root: &Path, relative: &str) -> PathBuf {
    let exact = root.join(relative);
    if grid_formats::game_fs::exists(&exact) {
        return on_disk(exact);
    }
    walk_case(root, relative).unwrap_or(exact)
}

/// `exact` as spelled on disk. Off Windows `game_fs::exists` also finds a
/// name stored in another ASCII case (row 86), so the caller must not keep
/// the derived spelling, which a case-sensitive filesystem does not open.
fn on_disk(exact: PathBuf) -> PathBuf {
    if exact.exists() {
        return exact;
    }
    grid_formats::game_fs::case_variant(&exact).unwrap_or(exact)
}

/// The on-disk spelling of `root/relative`, matching each component exactly
/// first and then ignoring ASCII case; None when a component has no match.
fn walk_case(root: &Path, relative: &str) -> Option<PathBuf> {
    let mut path = root.to_path_buf();
    for part in relative.split(['/', '\\']).filter(|p| !p.is_empty() && *p != ".") {
        let names: Vec<_> = std::fs::read_dir(&path).ok()?.flatten().map(|e| e.file_name()).collect();
        let name = names
            .iter()
            .find(|n| n.to_str() == Some(part))
            .or_else(|| names.iter().find(|n| n.to_str().is_some_and(|n| n.eq_ignore_ascii_case(part))))?;
        path.push(name);
    }
    Some(path)
}

fn key(relative: &str) -> String {
    relative
        .split(['/', '\\'])
        .filter(|part| !part.is_empty() && *part != ".")
        .collect::<Vec<_>>()
        .join("/")
        .to_lowercase()
}

/// Library folders listed in `libraryfolders.vdf` (both the current
/// `"N" { "path" "..." }` form and the old `"N" "path"` form).
pub fn library_folders(vdf: &str) -> Vec<PathBuf> {
    let tokens = tokens(vdf);
    let mut out = Vec::new();
    let mut depth = 0usize;
    let mut i = 0;
    while i < tokens.len() {
        match &tokens[i] {
            Token::Open => depth += 1,
            Token::Close => depth = depth.saturating_sub(1),
            Token::Text(key) => {
                if let Some(Token::Text(value)) = tokens.get(i + 1) {
                    let new_form = depth == 2 && key.eq_ignore_ascii_case("path");
                    let old_form = depth == 1 && key.bytes().all(|b| b.is_ascii_digit());
                    if new_form || old_form {
                        out.push(PathBuf::from(value));
                    }
                    i += 1;
                }
            }
        }
        i += 1;
    }
    out
}

/// `installdir` of an app manifest (`.acf`), if present.
pub fn install_dir(acf: &str) -> Option<String> {
    let tokens = tokens(acf);
    tokens.windows(2).find_map(|w| match w {
        [Token::Text(k), Token::Text(v)] if k.eq_ignore_ascii_case("installdir") => Some(v.clone()),
        _ => None,
    })
}

/// The installed game's language: what the original reads, the registry value `LANGUAGE`
/// (0x5B3AB0), else the language Steam keeps in the app manifest beside the installation. `None`
/// without either (a copied folder, a phone) or in a language the game does not have.
pub fn game_language(root: &Path) -> Option<crate::voices::Voices> {
    if let Some(code) = registry_language() {
        return crate::voices::Voices::parse(&code);
    }
    let apps = root.parent()?.parent()?;
    let acf = grid_formats::game_fs::read_to_string(apps.join(format!("appmanifest_{STEAM_APP_ID}.acf"))).ok()?;
    crate::voices::Voices::parse(&manifest_language(&acf)?)
}

/// `language` of an app manifest (`UserConfig` or `MountedConfig`).
fn manifest_language(acf: &str) -> Option<String> {
    tokens(acf).windows(2).find_map(|w| match w {
        [Token::Text(k), Token::Text(v)] if k.eq_ignore_ascii_case("language") => Some(v.clone()),
        _ => None,
    })
}

#[cfg(not(windows))]
fn registry_language() -> Option<String> {
    None
}

#[cfg(windows)]
fn registry_language() -> Option<String> {
    use windows_sys::{
        Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RRF_SUBKEY_WOW6432KEY, RegGetValueW},
        w,
    };
    let mut text = [0u16; 32];
    let mut size = size_of_val(&text) as u32;
    // SAFETY: the key and value names are null-terminated, and `size` gives the writable byte
    // capacity of `text`. The original is a 32-bit program, so its key is in the 32-bit view.
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!(r"SOFTWARE\Codemasters\GRID"),
            w!("LANGUAGE"),
            RRF_RT_REG_SZ | RRF_SUBKEY_WOW6432KEY,
            std::ptr::null_mut(),
            text.as_mut_ptr().cast(),
            &mut size,
        )
    };
    let len = text.iter().position(|&unit| unit == 0)?;
    (status == 0 && len > 0).then(|| String::from_utf16_lossy(&text[..len]))
}

enum Token {
    Text(String),
    Open,
    Close,
}

/// Valve KeyValues text: quoted strings with `\\` and `\"` escapes, braces,
/// `//` comments. Unquoted words are accepted as text.
fn tokens(text: &str) -> Vec<Token> {
    let mut out = Vec::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '{' => out.push(Token::Open),
            '}' => out.push(Token::Close),
            '"' => {
                let mut s = String::new();
                while let Some(c) = chars.next() {
                    match c {
                        '"' => break,
                        '\\' => match chars.next() {
                            Some('n') => s.push('\n'),
                            Some('t') => s.push('\t'),
                            Some(other) => s.push(other),
                            None => {}
                        },
                        _ => s.push(c),
                    }
                }
                out.push(Token::Text(s));
            }
            '/' if chars.peek() == Some(&'/') => {
                for c in chars.by_ref() {
                    if c == '\n' {
                        break;
                    }
                }
            }
            c if c.is_whitespace() => {}
            c => {
                let mut s = String::from(c);
                while let Some(&n) = chars.peek() {
                    if n.is_whitespace() || n == '"' || n == '{' || n == '}' {
                        break;
                    }
                    s.push(n);
                    chars.next();
                }
                out.push(Token::Text(s));
            }
        }
    }
    out
}

/// Steam client folders to try, most likely first, for this platform.
pub fn steam_roots() -> Vec<PathBuf> {
    let mut out = Vec::new();
    let env = |name: &str| std::env::var_os(name).map(PathBuf::from);
    if cfg!(windows) {
        for name in ["ProgramFiles(x86)", "ProgramFiles"] {
            if let Some(p) = env(name) {
                out.push(p.join("Steam"));
            }
        }
        out.push(PathBuf::from(r"C:\Program Files (x86)\Steam"));
    } else if let Some(home) = env("HOME") {
        if cfg!(target_os = "macos") {
            out.push(home.join("Library/Application Support/Steam"));
        } else {
            out.push(home.join(".steam/steam"));
            out.push(home.join(".local/share/Steam"));
            out.push(home.join(".var/app/com.valvesoftware.Steam/.local/share/Steam"));
            // The Windows Steam client run under Wine (Lutris, Bottles, plain wine):
            // the game sits inside the prefix. Native Steam with Proton installs it in
            // the ordinary library above; its compatdata prefix holds only saves.
            let prefix = env("WINEPREFIX").unwrap_or_else(|| home.join(".wine"));
            for programs in ["Program Files (x86)", "Program Files"] {
                out.push(prefix.join("drive_c").join(programs).join("Steam"));
            }
        }
    }
    out
}

const MAC_DATA: &str = "Contents/Resources/Data";

/// Normalize both a Finder application and its actual data directory. Keep
/// Windows installs flat. A private DRIG bundle preserves the same layout.
pub fn data_root(dir: &Path) -> PathBuf {
    let nested = dir.join(MAC_DATA);
    if nested.is_dir() && !dir.join(MARKER).is_file() {
        nested
    } else {
        dir.to_owned()
    }
}

/// The executable is read as data for collision and damage parameters.
pub fn parameter_image(root: &Path) -> PathBuf {
    if root.ends_with(MAC_DATA) && !root.join("grid.exe").is_file() {
        // The suffix guarantees both parents.
        root.parent().unwrap().parent().unwrap().join("MacOS/GRID")
    } else {
        resolve_case(root, "grid.exe")
    }
}

/// Whether `dir` looks like a GRID installation (marker file, any casing).
pub fn is_install(dir: &Path) -> bool {
    let root = data_root(dir);
    resolve_case(&root, MARKER).is_file()
        && (!root.ends_with(MAC_DATA) || parameter_image(&root).is_file())
}

/// Check the parts of a desktop copy that DRIG uses at startup. This is a
/// content check for PC copies. A Mac bundle must also have a supported
/// parameter image, since the executable layout differs across platforms.
pub fn validate_desktop_copy(dir: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let root = data_root(dir);
    let dir = root.as_path();
    if dir.ends_with(MAC_DATA) {
        let image = parameter_image(dir);
        let bytes = std::fs::read(&image).map_err(|error| format!("{}: {error}", image.display()))?;
        crate::private_parameters::body_impact(&bytes)?;
    }
    for name in ["cars", "tracks"] {
        if !resolve_case(dir, name).is_dir() {
            return Err(format!("Missing {name}/. Select the installed GRID (2008) folder.").into());
        }
    }
    let database = crate::read_database(dir)?;
    for table in ["vehicle", "free_race_discipline"] {
        if !database.table(table).is_some_and(|table| !table.rows.is_empty()) {
            return Err(format!("The GRID database is missing {table} data.").into());
        }
    }
    let archive = std::fs::read(resolve_case(dir, "raceload.jpk")).map_err(|error| format!("raceload.jpk: {error}"))?;
    if grid_formats::jpk::inspect(&archive).map_err(|error| format!("raceload.jpk: {error}"))?.entries.is_empty() {
        return Err("raceload.jpk has no race assets.".into());
    }
    Ok(())
}

/// The GRID folder in the first Steam library that has it, searching the
/// given Steam client folders and every library their `libraryfolders.vdf`
/// lists. Returns the candidates tried when nothing is found.
pub fn discover(steam_roots: &[PathBuf]) -> Result<PathBuf, Vec<PathBuf>> {
    let mut libraries: Vec<PathBuf> = Vec::new();
    for steam in steam_roots {
        let vdf = steam.join("steamapps").join("libraryfolders.vdf");
        if let Ok(text) = grid_formats::game_fs::read_to_string(&vdf) {
            libraries.extend(library_folders(&text));
        }
        libraries.push(steam.clone());
    }
    let mut tried = Vec::new();
    for library in libraries {
        let apps = library.join("steamapps");
        let dir = grid_formats::game_fs::read_to_string(apps.join(format!("appmanifest_{STEAM_APP_ID}.acf")))
            .ok()
            .and_then(|acf| install_dir(&acf))
            .unwrap_or_else(|| "Grid".into());
        let candidate = apps.join("common").join(dir);
        if tried.contains(&candidate) {
            continue;
        }
        if is_install(&candidate) {
            return Ok(data_root(&candidate));
        }
        tried.push(candidate);
    }
    Err(tried)
}

/// Discover a desktop installation, preserving Steam's precedence if both
/// editions are installed. Copies without installer metadata can be selected
/// explicitly with `--game-root`.
pub fn discover_desktop() -> Result<PathBuf, Vec<PathBuf>> {
    let mut fallback: Vec<_> = gog_install_paths().collect();
    if cfg!(target_os = "macos") {
        fallback.push(PathBuf::from("/Applications/GRID.app"));
        if let Some(home) = std::env::var_os("HOME") {
            fallback.push(PathBuf::from(home).join("Applications/GRID.app"));
        }
    }
    discover_with_fallback(&steam_roots(), fallback.into_iter())
}

fn discover_with_fallback(
    steam_roots: &[PathBuf],
    fallback_paths: impl Iterator<Item = PathBuf>,
) -> Result<PathBuf, Vec<PathBuf>> {
    discover(steam_roots).or_else(|mut tried| {
        for candidate in fallback_paths {
            if is_install(&candidate) {
                return Ok(data_root(&candidate));
            }
            tried.push(candidate);
        }
        Err(tried)
    })
}

#[cfg(not(windows))]
fn gog_install_paths() -> impl Iterator<Item = PathBuf> {
    std::iter::empty()
}

#[cfg(windows)]
fn gog_install_paths() -> impl Iterator<Item = PathBuf> {
    use windows_sys::Win32::System::Registry::{RRF_SUBKEY_WOW6432KEY, RRF_SUBKEY_WOW6464KEY};

    [RRF_SUBKEY_WOW6432KEY, RRF_SUBKEY_WOW6464KEY]
        .into_iter()
        .filter_map(gog_install_path)
}

#[cfg(windows)]
fn gog_install_path(view: u32) -> Option<PathBuf> {
    use std::{ffi::OsString, os::windows::ffi::OsStringExt};
    use windows_sys::{
        Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW},
        w,
    };

    // The offline installer writes this product ID to the 32-bit view.
    let mut path = vec![0u16; 32_768];
    let mut size = (path.len() * size_of::<u16>()) as u32;
    // SAFETY: the key and value names are null-terminated, and `size` gives
    // the writable byte capacity of `path`.
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!(r"SOFTWARE\GOG.com\Games\1207659233"),
            w!("path"),
            RRF_RT_REG_SZ | view,
            std::ptr::null_mut(),
            path.as_mut_ptr().cast(),
            &mut size,
        )
    };
    if status != 0 {
        return None;
    }
    let len = path.iter().position(|&unit| unit == 0)?;
    let path = PathBuf::from(OsString::from_wide(&path[..len]));
    path.is_absolute().then_some(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mac_bundle_resolves_data_without_a_windows_executable() {
        let temp = std::env::temp_dir().join(format!("drig-feral-{}", std::process::id()));
        let app = temp.join("My Games/GRID.app");
        let data = app.join("Contents/Resources/Data");
        let image = app.join("Contents/MacOS/GRID");
        std::fs::create_dir_all(data.join("cars/lac")).unwrap();
        std::fs::write(data.join(MARKER), b"fixture").unwrap();
        assert!(!is_install(&app));
        std::fs::create_dir_all(image.parent().unwrap()).unwrap();
        std::fs::write(&image, [0xce, 0xfa, 0xed, 0xfe]).unwrap();
        for path in [&app, &data] {
            assert!(is_install(path));
            assert_eq!(data_root(path), data);
            assert_eq!(parameter_image(&data_root(path)), image);
            assert!(validate_desktop_copy(path).unwrap_err().to_string().contains("unsupported Mac"));
        }
        let fallback = [temp.join("missing"), app.clone()];
        assert_eq!(discover_with_fallback(&[], fallback.into_iter()), Ok(data.clone()));
        let flat = temp.join("Grid");
        std::fs::create_dir_all(flat.join("Cars/LAC")).unwrap();
        std::fs::write(flat.join("Cars/LAC/LAC.NED"), b"fixture").unwrap();
        assert!(is_install(&flat));
        assert_eq!(data_root(&flat), flat);
        assert_eq!(parameter_image(&flat), flat.join("grid.exe"));
        std::fs::remove_dir_all(temp).unwrap();
    }

    #[test]
    fn copy_validation_rejects_an_incomplete_install() {
        let root = std::env::temp_dir().join(format!("drig-incomplete-copy-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let error = validate_desktop_copy(&root).unwrap_err();
        std::fs::remove_dir(&root).unwrap();
        assert!(error.to_string().contains("Missing cars/"));
    }

    #[test]
    fn copy_validation_reaches_other_letter_case() {
        // Only the directory checks run here: past them the empty database is
        // reported, so `Cars`/`TRACKS` were found.
        let root = std::env::temp_dir().join(format!("drig-cased-copy-{}", std::process::id()));
        std::fs::create_dir_all(root.join("Cars")).unwrap();
        std::fs::create_dir_all(root.join("TRACKS")).unwrap();
        let error = validate_desktop_copy(&root).unwrap_err().to_string();
        std::fs::remove_dir_all(&root).unwrap();
        assert!(!error.contains("Missing"), "{error}");
        assert!(error.contains("schema.bin"), "{error}");
    }

    #[test]
    #[ignore = "needs an installed GRID folder in GRID_GAME_ROOT"]
    fn copy_validation_reads_an_installed_game() {
        let root = std::env::var_os("GRID_GAME_ROOT").expect("set GRID_GAME_ROOT");
        validate_desktop_copy(Path::new(&root)).unwrap();
    }

    #[test]
    fn library_folders_reads_both_vdf_forms() {
        let current = r#""libraryfolders"
{
	"0"
	{
		"path"		"C:\\Program Files (x86)\\Steam"
		"label"		""
		"apps" { "12750" "123" }
	}
	"1" { "path" "D:\\Games\\Steam Library" "apps" { } }
}"#;
        assert_eq!(
            library_folders(current),
            [
                PathBuf::from(r"C:\Program Files (x86)\Steam"),
                PathBuf::from(r"D:\Games\Steam Library")
            ]
        );
        let old = "\"LibraryFolders\" { \"TimeNextStatsReport\" \"1\" \"1\" \"/home/u/steam lib\" // note\n }";
        assert_eq!(library_folders(old), [PathBuf::from("/home/u/steam lib")]);
    }

    #[test]
    fn the_games_language_is_steams_choice() {
        let acf = |name: &str| format!("\"AppState\"\n{{\n\t\"installdir\"\t\t\"Grid\"\n\t\"UserConfig\"\n\t{{\n\t\t\"language\"\t\t\"{name}\"\n\t}}\n}}");
        assert_eq!(manifest_language(&acf("german")).as_deref(), Some("german"));
        assert_eq!(manifest_language("\"AppState\" { \"appid\" \"12750\" }"), None);
        let dir = std::env::temp_dir().join(format!("grid-language-{}", std::process::id()));
        let root = dir.join("steamapps/common/Grid");
        std::fs::create_dir_all(&root).unwrap();
        // On a PC with the game's registry value, that one counts.
        if registry_language().is_none() {
            assert_eq!(game_language(&root), None);
            for (name, language) in [("german", Some(crate::voices::Voices::German)), ("russian", None)] {
                std::fs::write(dir.join("steamapps/appmanifest_12750.acf"), acf(name)).unwrap();
                assert_eq!(game_language(&root), language);
            }
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn install_dir_reads_the_manifest() {
        let acf = "\"AppState\"\n{\n\t\"appid\"\t\t\"12750\"\n\t\"name\"\t\t\"GRID\"\n\t\"installdir\"\t\t\"Grid\"\n}";
        assert_eq!(install_dir(acf).as_deref(), Some("Grid"));
        assert_eq!(install_dir("\"AppState\" { }"), None);
    }

    #[test]
    fn index_resolves_other_casing_and_discovery_follows_libraries() {
        let base = std::env::temp_dir().join(format!("grid-install-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let steam = base.join("Steam");
        let library = base.join("Lib Two");
        let grid = library.join("steamapps/common/GRID_dir");
        std::fs::create_dir_all(grid.join("Cars/LAC")).unwrap();
        std::fs::write(grid.join("Cars/LAC/Lac.NED"), b"x").unwrap();
        std::fs::create_dir_all(steam.join("steamapps")).unwrap();
        let escaped = library.to_string_lossy().replace('\\', "\\\\");
        std::fs::write(
            steam.join("steamapps/libraryfolders.vdf"),
            format!("\"libraryfolders\" {{ \"0\" {{ \"path\" \"{escaped}\" }} }}"),
        )
        .unwrap();
        std::fs::write(
            library.join("steamapps/appmanifest_12750.acf"),
            "\"AppState\" { \"installdir\" \"GRID_dir\" }",
        )
        .unwrap();

        let index = FileIndex::build(&grid).unwrap();
        assert_eq!(index.len(), 3);
        let found = index.find("cars\\lac\\lac.ned").unwrap();
        assert!(found.ends_with("Cars/LAC/Lac.NED"));
        assert!(index.resolve("CARS/lac/LAC.ned").is_file());
        assert_eq!(index.find("cars/lac/missing.ned"), None);
        let steam_roots = std::slice::from_ref(&steam);
        assert_eq!(discover(steam_roots), Ok(grid.clone()));
        let gog = base.join("GOG Games/Race Driver GRID");
        std::fs::create_dir_all(gog.join("cars/lac")).unwrap();
        std::fs::write(gog.join(MARKER), b"x").unwrap();
        let stale_gog = base.join("Moved GOG Install");
        assert_eq!(
            discover_with_fallback(steam_roots, [gog.clone()].into_iter()),
            Ok(grid)
        );
        assert_eq!(
            discover_with_fallback(&[], [stale_gog.clone(), gog.clone()].into_iter()),
            Ok(gog)
        );
        assert_eq!(
            discover_with_fallback(&[], [stale_gog.clone()].into_iter()),
            Err(vec![stale_gog])
        );
        std::fs::remove_dir_all(&base).unwrap();
    }

    /// A derived lowercase name finds the shipped mixed-case file on every
    /// filesystem (the walk itself is checked, since Windows would find the
    /// exact path anyway).
    #[test]
    fn resolve_case_finds_the_shipped_spelling() {
        let base = std::env::temp_dir().join(format!("grid-resolve-case-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("Interiors/vip")).unwrap();
        std::fs::write(base.join("Interiors/vip/int_VIP_anims.pssg"), b"x").unwrap();
        let walked = walk_case(&base, "interiors/vip/int_vip_anims.pssg").unwrap();
        assert!(walked.ends_with("Interiors/vip/int_VIP_anims.pssg"), "{walked:?}");
        assert!(resolve_case(&base, "interiors/vip/int_vip_anims.pssg").is_file());
        assert!(resolve_case(&base, "INTERIORS\\VIP\\INT_VIP_ANIMS.PSSG").is_file());
        assert_eq!(walk_case(&base, "interiors/vip/int_vip_driver_anims.pssg"), None);
        let missing = resolve_case(&base, "interiors/sal/int_sal_anims.pssg");
        assert_eq!(missing, base.join("interiors/sal/int_sal_anims.pssg"));
        assert!(!missing.exists());
        std::fs::remove_dir_all(&base).unwrap();
    }

    /// Every interior's derived animation names reach the shipped files (the
    /// Viper and Saleen spell them `int_VIP_*` and `int_Sal_*`, F921).
    #[test]
    #[ignore = "needs the purchased installation"]
    fn derived_interior_names_resolve_in_the_installation() {
        let root = PathBuf::from(std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT required"));
        let mut mixed = 0;
        for entry in std::fs::read_dir(root.join("interiors")).unwrap().flatten() {
            let stem = entry.file_name().to_string_lossy().into_owned();
            for suffix in ["", "_anims", "_driver_anims"] {
                let relative = format!("interiors/{stem}/int_{stem}{suffix}.pssg");
                let Some(found) = walk_case(&root, &relative) else { continue };
                assert!(found.is_file(), "{relative}");
                mixed += usize::from(!found.ends_with(&relative));
            }
        }
        // int_VIP_anims, int_VIP_driver_anims, int_Sal_anims, int_Sal_driver_anims.
        assert!(mixed >= 4, "only {mixed} mixed-case interior files");
    }

    /// The owner's Steam install is found by default. When a GOG fixture is
    /// supplied, also check its registered path through the fallback.
    #[test]
    #[ignore = "needs the purchased installation"]
    fn discovers_the_installed_game() {
        let root = std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT required");
        let found = discover_desktop().expect("discovery");
        assert_eq!(
            found.canonicalize().unwrap(),
            PathBuf::from(root).canonicalize().unwrap()
        );
        let index = FileIndex::build(&found).unwrap();
        assert!(index.find("CARS/LAC/LAC.NED").is_some());

        #[cfg(windows)]
        if let Some(gog) = std::env::var_os("GRID_GOG_GAME_ROOT") {
            let gog_found = discover_with_fallback(&[], gog_install_paths()).expect("GOG discovery");
            assert_eq!(
                gog_found.canonicalize().unwrap(),
                PathBuf::from(gog).canonicalize().unwrap()
            );
        }
    }
}
