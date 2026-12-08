//! Local unlocks for completed player races. An empty file is the unlock;
//! creating it exclusively makes repeats and simultaneous sessions harmless.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

pub(crate) mod launcher;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Achievement {
    FirstFinish,
    FirstWin,
    FlashbackWin,
}

impl Achievement {
    const ALL: [Self; 3] = [Self::FirstFinish, Self::FirstWin, Self::FlashbackWin];

    fn id(self) -> &'static str {
        match self {
            Self::FirstFinish => "first-classified-finish",
            Self::FirstWin => "first-circuit-win",
            Self::FlashbackWin => "flashback-circuit-win",
        }
    }

    fn unlock_path(self, data: &Path) -> PathBuf {
        data.join("achievements")
            .join(format!("{}.unlock", self.id()))
    }

    pub(crate) fn title(self) -> &'static str {
        match self {
            Self::FirstFinish => "New Kid on the Block",
            Self::FirstWin => "First Win!",
            Self::FlashbackWin => "Flashback & Win",
        }
    }
}

pub(crate) fn record_circuit_finish(
    data: &Path,
    position: usize,
    used_flashback: bool,
    launcher_frame: Option<u64>,
) -> Vec<Achievement> {
    race_unlocks(position, used_flashback)
        .iter()
        .copied()
        .filter(|achievement| {
            let id = achievement.id();
            match unlock(&achievement.unlock_path(data)) {
                Ok(new) => {
                    if new {
                        println!("achievement_unlocked {id}");
                    }
                    // A fresh qualifying race can promote a prior offline unlock to Ranked.
                    if let Some(frame) = launcher_frame {
                        launcher::earned(*achievement, frame);
                    }
                    new
                }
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

fn unlock(path: &Path) -> io::Result<bool> {
    fs::create_dir_all(path.parent().expect("achievement folder"))?;
    match fs::File::create_new(path) {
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
        assert_eq!(
            race_unlocks(1, true),
            &[FirstFinish, FirstWin, FlashbackWin]
        );
    }

    #[test]
    fn the_same_achievement_is_only_unlocked_once() {
        let dir = std::env::temp_dir().join(format!(
            "drig-achievements-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        assert_eq!(record_circuit_finish(&dir, 4, true, None), [FirstFinish]);
        assert_eq!(record_circuit_finish(&dir, 1, false, None), [FirstWin]);
        assert_eq!(record_circuit_finish(&dir, 1, true, None), [FlashbackWin]);
        assert!(record_circuit_finish(&dir, 1, true, None).is_empty());
        assert_eq!(FlashbackWin.title(), "Flashback & Win");
        fs::remove_dir_all(dir).unwrap();
    }
}
