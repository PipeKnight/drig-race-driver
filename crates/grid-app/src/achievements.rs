//! Local unlocks for completed player races. An empty file is the unlock;
//! creating it exclusively makes repeats and simultaneous sessions harmless.

use std::{fs, io, path::Path};

const FIRST_FINISH: &str = "first-classified-finish";
const FIRST_WIN: &str = "first-circuit-win";

pub(crate) fn record_circuit_finish(data: &Path, position: usize) -> io::Result<()> {
    for id in race_unlocks(position) {
        if unlock(data, id)? {
            println!("achievement_unlocked {id}");
        }
    }
    Ok(())
}

fn race_unlocks(position: usize) -> &'static [&'static str] {
    match position {
        0 => &[],
        1 => &[FIRST_FINISH, FIRST_WIN],
        _ => &[FIRST_FINISH],
    }
}

fn unlock(data: &Path, id: &str) -> io::Result<bool> {
    let dir = data.join("achievements");
    fs::create_dir_all(&dir)?;
    match fs::File::create_new(dir.join(format!("{id}.unlock"))) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Ok(false),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_classified_finish_can_unlock_a_race_milestone() {
        assert!(race_unlocks(0).is_empty());
        assert_eq!(race_unlocks(4), &[FIRST_FINISH]);
        assert_eq!(race_unlocks(1), &[FIRST_FINISH, FIRST_WIN]);
    }

    #[test]
    fn the_same_achievement_is_only_unlocked_once() {
        let dir = std::env::temp_dir().join(format!(
            "drig-achievements-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        ));
        record_circuit_finish(&dir, 4).unwrap();
        assert!(!unlock(&dir, FIRST_FINISH).unwrap());
        assert!(!dir.join("achievements").join("first-circuit-win.unlock").exists());
        record_circuit_finish(&dir, 1).unwrap();
        assert!(!unlock(&dir, FIRST_WIN).unwrap());
        fs::remove_dir_all(dir).unwrap();
    }
}
