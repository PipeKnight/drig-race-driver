//! Local unlocks for completed player races. An empty file is the unlock;
//! creating it exclusively makes repeats and simultaneous sessions harmless.

use std::{fs, io, path::Path};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Achievement {
    FirstFinish,
    FirstWin,
    FlashbackWin,
}

impl Achievement {
    fn id(self) -> &'static str {
        match self {
            Self::FirstFinish => "first-classified-finish",
            Self::FirstWin => "first-circuit-win",
            Self::FlashbackWin => "flashback-circuit-win",
        }
    }

    pub(crate) fn title(self) -> &'static str {
        match self {
            Self::FirstFinish => "Across the Stripe",
            Self::FirstWin => "Clear Air",
            Self::FlashbackWin => "Second Chance",
        }
    }
}

pub(crate) fn record_circuit_finish(data: &Path, position: usize, used_flashback: bool) -> Vec<Achievement> {
    race_unlocks(position, used_flashback)
        .iter()
        .copied()
        .filter(|achievement| {
            let id = achievement.id();
            match unlock(data, id) {
                Ok(true) => {
                    println!("achievement_unlocked {id}");
                    true
                }
                Ok(false) => false,
                Err(error) => {
                    eprintln!("Could not save achievement {id}: {error}");
                    false
                }
            }
        })
        .collect()
}

fn race_unlocks(position: usize, used_flashback: bool) -> &'static [Achievement] {
    use Achievement::{FirstFinish, FirstWin, FlashbackWin};
    match position {
        0 => &[],
        1 if used_flashback => &[FirstFinish, FirstWin, FlashbackWin],
        1 => &[FirstFinish, FirstWin],
        _ => &[FirstFinish],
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
    use Achievement::{FirstFinish, FirstWin, FlashbackWin};

    #[test]
    fn only_a_classified_finish_can_unlock_a_race_milestone() {
        assert!(race_unlocks(0, true).is_empty());
        assert_eq!(race_unlocks(4, true), &[FirstFinish]);
        assert_eq!(race_unlocks(1, false), &[FirstFinish, FirstWin]);
        assert_eq!(race_unlocks(1, true), &[FirstFinish, FirstWin, FlashbackWin]);
    }

    #[test]
    fn the_same_achievement_is_only_unlocked_once() {
        let dir = std::env::temp_dir().join(format!(
            "drig-achievements-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        ));
        assert_eq!(record_circuit_finish(&dir, 4, true), [FirstFinish]);
        assert_eq!(record_circuit_finish(&dir, 1, false), [FirstWin]);
        assert_eq!(record_circuit_finish(&dir, 1, true), [FlashbackWin]);
        assert!(record_circuit_finish(&dir, 1, true).is_empty());
        assert_eq!(FlashbackWin.title(), "Second Chance");
        fs::remove_dir_all(dir).unwrap();
    }
}
