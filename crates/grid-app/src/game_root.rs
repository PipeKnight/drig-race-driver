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
        Some(root) if cfg!(not(target_os = "android")) && !grid_tools::install::is_install(&root) => {
            return Err(not_an_install(&root).into());
        }
        Some(root) => root,
        None if cfg!(target_os = "android") => settings::data_dir().join("Grid"),
        None => grid_tools::install::discover_desktop().map_err(GameInstallNotFound)?,
    };
    install_mods(&root);
    Ok(root)
}

#[derive(Debug)]
pub(crate) struct GameInstallNotFound(Vec<PathBuf>);

impl std::fmt::Display for GameInstallNotFound {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            out,
            "GRID was not found automatically ({:?}); set [game] root in the settings file or pass --game-root",
            self.0
        )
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

/// Applies the player's mods folder over `root` once per process (docs/MODS.md),
/// with one `mods ...` summary line. Without mod files nothing is installed and
/// every read takes the original path.
pub(crate) fn install_mods(root: &Path) {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let Some(dir) = settings::mods_dir() else {
            println!("mods off");
            return;
        };
        match grid_formats::game_fs::Overlay::scan(root, &dir) {
            Ok(overlay) => {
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
        let error = super::game_root(Some(dir.clone())).unwrap_err().to_string();
        std::fs::remove_dir_all(&dir).ok();
        assert!(error.contains("is not a GRID installation"), "{error}");
        assert!(error.contains("--game-root"), "{error}");
    }
}
