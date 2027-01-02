//! The game folder lookup and the player's mods overlay, moved out of main.rs (FIDELITY_BACKLOG row 143).

use super::*;

/// The game folder: `[game] root` / `--game-root`, else on Android the data
/// pushed or imported into the app's storage (docs/ANDROID.md), else the
/// desktop installation discovery. A configured desktop root that is not a
/// GRID install is an error, the same as a failed discovery: before L02 (F909)
/// it gave an empty catalog, so `--list-tracks` and the menu showed nothing
/// and exited 0.
pub(crate) fn game_root(root: Option<PathBuf>) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let root = match root {
        Some(root) if cfg!(not(target_os = "android")) => {
            if !grid_tools::install::is_install(&root) {
                return Err(GameInstallNotFound::Wrong(root).into());
            }
            grid_tools::install::data_root(&root)
        }
        Some(root) => root,
        None if cfg!(target_os = "android") => settings::data_dir().join("Grid"),
        None => grid_tools::install::discover_desktop().map_err(GameInstallNotFound::Nowhere)?,
    };
    install_mods(&root);
    crate::nationality::install(&root);
    static EXTRA: std::sync::Once = std::sync::Once::new();
    EXTRA.call_once(|| println!("{}", grid_tools::extra_content::install(&root, settings::extra_content())));
    Ok(root)
}

/// No game to run: the desktop front end shows its own page for this error
/// (event_menu.rs `missing_install_app`).
#[derive(Debug)]
pub(crate) enum GameInstallNotFound {
    /// Not in the usual places, which are listed.
    Nowhere(Vec<PathBuf>),
    /// The folder the player set holds no GRID.
    Wrong(PathBuf),
}

#[cfg(not(target_os = "android"))]
impl GameInstallNotFound {
    /// What the player reads on that page.
    pub fn advice(&self) -> String {
        let found = match self {
            Self::Nowhere(_) if cfg!(target_os = "macos") => "DRIG could not find GRID (2008) in Steam or Applications.".to_owned(),
            Self::Nowhere(_) => format!("DRIG needs your own PC copy of Race Driver: GRID (2008) and did not find it{}.", if cfg!(windows) { " in the Steam and GOG folders" } else { " in the Steam folders" }),
            Self::Wrong(root) => format!("There is no GRID (2008) in the folder that is set for it:\n{}", root.display()),
        };
        if cfg!(target_os = "macos") {
            return format!(
                "{found}\n\nSet the path to your Feral GRID.app or Windows GRID folder (with grid.exe) in {}:\n[game]\nroot = /Applications/GRID.app",
                settings::data_dir().join("settings.ini").display()
            );
        }
        format!(
            "{found}\n\nInstall the game and start DRIG again. If it is somewhere else, open this text file (make it if it is not there):\n{}\nand write these two lines into it:\n[game]\nroot = {}\nThe right folder has grid.exe and the folders cars and tracks in it. In Steam its name is Grid, in steamapps/common.",
            settings::data_dir().join("settings.ini").display(),
            if cfg!(windows) { "D:\\Games\\Grid" } else { "/home/me/Games/Grid" },
        )
    }
}

impl std::fmt::Display for GameInstallNotFound {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Nowhere(looked) => write!(
                out,
                "GRID was not found automatically ({looked:?}); set [game] root in the settings file or pass --game-root"
            ),
            Self::Wrong(root) => out.write_str(&not_an_install(root)),
        }
    }
}

impl std::error::Error for GameInstallNotFound {}

pub(crate) fn not_an_install(root: &Path) -> String {
    format!(
        "the game folder {} is not a GRID installation (no {}); set [game] root in the settings file or pass --game-root",
        root.display(),
        grid_tools::install::MARKER
    )
}

static MODS: std::sync::OnceLock<grid_formats::game_fs::Report> = std::sync::OnceLock::new();

/// What this start found in the mods folder.
pub(crate) fn mods_report() -> grid_formats::game_fs::Report {
    MODS.get().cloned().unwrap_or_default()
}

/// Applies the player's mods folder over `root` once per process (docs/MODS.md),
/// with one `mods ...` summary line. Without mod files nothing is installed and
/// every read takes the original path. On a computer the folder is made, so that
/// the player finds it.
pub(crate) fn install_mods(root: &Path) {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let Some(dir) = settings::mods_dir() else {
            println!("mods off");
            return;
        };
        if cfg!(not(any(target_os = "android", test))) {
            // A folder that cannot be made is the same as an empty one.
            let _ = std::fs::create_dir_all(&dir);
        }
        match grid_formats::game_fs::Overlay::scan(root, &dir) {
            Ok(overlay) => {
                let _ = MODS.set(overlay.report().clone());
                println!("{}", overlay.report().line());
                grid_formats::game_fs::install(overlay);
            }
            Err(error) => eprintln!("mods dir={}: {error}; running without mods", dir.display()),
        }
    });
}

#[cfg(all(test, not(target_os = "android")))]
mod game_root_tests {
    #[test]
    fn a_folder_without_grid_data_is_an_error() {
        let dir = std::env::temp_dir().join(format!("drig-not-grid-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let error = super::game_root(Some(dir.clone())).unwrap_err();
        std::fs::remove_dir_all(&dir).ok();
        // The front end's page names the folder and the way out.
        let advice = error.downcast_ref::<super::GameInstallNotFound>().unwrap().advice();
        assert!(advice.contains(&dir.display().to_string()) && advice.contains("settings.ini"), "{advice}");
        assert!(advice.contains("grid.exe") && advice.contains("[game]\nroot = "), "{advice}");
        let error = error.to_string();
        assert!(error.contains("is not a GRID installation"), "{error}");
        assert!(error.contains("--game-root"), "{error}");
    }
}
