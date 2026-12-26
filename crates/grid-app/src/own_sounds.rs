//! The project's own damage sounds: WAV files of `assets/sounds/`, built into the program (and so
//! into the Android library), that replace samples of the "Extra damage sounds"
//! (`grid_tools::extra_damage_audio::OWN`). `assets/sounds/README.md` says how to add one.
use grid_tools::{collision_audio::Bank, extra_damage_audio};

/// Each file by its name. None yet.
const FILES: &[(&str, &[u8])] = &[];

/// Adds the own sounds to `bank`: the files of `[diagnostics] extra_sounds` if set, else [`FILES`].
pub(crate) fn add(bank: &mut Bank) {
    let mut add = |name: &str, bytes: &[u8]| match extra_damage_audio::add_own(bank, name, bytes) {
        Ok(()) => println!("extra_damage_audio version=1 event=own file={name}"),
        Err(error) => eprintln!("extra_damage_audio version=1 event=refused {error}"),
    };
    let Some(folder) = &crate::settings::diagnostics().extra_sounds else {
        FILES.iter().for_each(|(name, bytes)| add(name, bytes));
        return;
    };
    let mut files: Vec<_> = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|f| f.path()).collect();
    files.sort();
    for file in files.iter().filter(|f| f.extension().is_some_and(|e| e == "wav")) {
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        match std::fs::read(file) {
            Ok(bytes) => add(&name, &bytes),
            Err(error) => eprintln!("extra_damage_audio version=1 event=refused {}: {error}", file.display()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every WAV of the folder is built in, loads and has its origin written down.
    #[test]
    fn every_own_sound_loads_and_names_its_source() {
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/sounds");
        let mut files: Vec<_> = std::fs::read_dir(&folder)
            .unwrap()
            .map(|f| f.unwrap().file_name().into_string().unwrap())
            .filter(|n| n.ends_with(".wav"))
            .collect();
        files.sort();
        let mut built: Vec<_> = FILES.iter().map(|f| f.0.to_owned()).collect();
        built.sort();
        assert_eq!(files, built);
        let sources = std::fs::read_to_string(folder.join("README.md")).unwrap();
        for (name, bytes) in FILES {
            extra_damage_audio::add_own(&mut Bank::default(), name, bytes).unwrap();
            assert!(sources.contains(&format!("| `{name}` |")), "{name} has no row in assets/sounds/README.md");
        }
    }
}
