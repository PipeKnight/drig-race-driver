//! Local unlocks for player races. An empty file is the unlock; creating it
//! exclusively makes repeats and simultaneous sessions harmless. The race-side
//! conditions (telemetry, results, odometers, event rounds) live in [`race`]
//! (docs/ACHIEVEMENTS.md, "Race-side achievements").

use std::{
    fs, io,
    path::{Path, PathBuf},
};

pub(crate) mod launcher;
pub(crate) mod race;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Achievement {
    FirstFinish,
    FirstWin,
    FlashbackWin,
    SpinWin,
    Airborne,
    RoadBlock,
    CarWreck,
    ComboKing,
    StickShift,
    GentlemanDriver,
    HardCharger,
    HighMileage,
    ShortHaul,
    LongHaul,
    KeepRolling,
    SundayDrivers,
    YouAgain,
    LastManStanding,
    LeMansRookie,
    KeepDrifting,
    SpeedDemon,
    BackToFront,
    WinningStreak,
}

impl Achievement {
    const ALL: [Self; 23] = [
        Self::FirstFinish,
        Self::FirstWin,
        Self::FlashbackWin,
        Self::SpinWin,
        Self::Airborne,
        Self::RoadBlock,
        Self::CarWreck,
        Self::ComboKing,
        Self::StickShift,
        Self::GentlemanDriver,
        Self::HardCharger,
        Self::HighMileage,
        Self::ShortHaul,
        Self::LongHaul,
        Self::KeepRolling,
        Self::SundayDrivers,
        Self::YouAgain,
        Self::LastManStanding,
        Self::LeMansRookie,
        Self::KeepDrifting,
        Self::SpeedDemon,
        Self::BackToFront,
        Self::WinningStreak,
    ];

    fn id(self) -> &'static str {
        match self {
            Self::FirstFinish => "first-classified-finish",
            Self::FirstWin => "first-circuit-win",
            Self::FlashbackWin => "flashback-circuit-win",
            Self::SpinWin => "win-after-full-spin",
            Self::Airborne => "airtime-one-second",
            Self::RoadBlock => "multi-car-pileup",
            Self::CarWreck => "severe-car-damage",
            Self::ComboKing => "drift-chain-50",
            Self::StickShift => "win-with-manual-gears",
            Self::GentlemanDriver => "win-event-without-rival-contact",
            Self::HardCharger => "win-from-last-in-twelve-car-grid",
            Self::HighMileage => "drive-750-miles-in-one-car",
            Self::ShortHaul => "drive-500-miles-total",
            Self::LongHaul => "drive-1000-miles-total",
            Self::KeepRolling => "roll-over-20-times",
            Self::SundayDrivers => "win-a-lap-clear",
            Self::YouAgain => "lap-a-rival",
            Self::LastManStanding => "win-demolition-derby",
            Self::LeMansRookie => "finish-le-mans-endurance",
            Self::KeepDrifting => "drift-five-seconds",
            Self::SpeedDemon => "career-reach-200-mph",
            Self::BackToFront => "win-crossing-line-in-reverse",
            Self::WinningStreak => "win-every-event-round",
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
            Self::SpinWin => "Spin & Win",
            Self::Airborne => "Airborne",
            Self::RoadBlock => "Road Block",
            Self::CarWreck => "Car Wreck",
            Self::ComboKing => "Combo King",
            Self::StickShift => "Stick Shift",
            Self::GentlemanDriver => "Gentleman Driver",
            Self::HardCharger => "Hard Charger",
            Self::HighMileage => "High Mileage",
            Self::ShortHaul => "Short Haul",
            Self::LongHaul => "Long Haul",
            Self::KeepRolling => "Keep Rolling",
            Self::SundayDrivers => "Sunday Drivers",
            Self::YouAgain => "You Again?",
            Self::LastManStanding => "Last Man Standing",
            Self::LeMansRookie => "Le Mans Rookie",
            Self::KeepDrifting => "Keep Drifting",
            Self::SpeedDemon => "Speed Demon",
            Self::BackToFront => "Back To Front",
            Self::WinningStreak => "Winning Streak",
        }
    }
}

pub(crate) fn record_circuit_finish(
    data: &Path,
    position: usize,
    used_flashback: bool,
    launcher_frame: Option<u64>,
) -> Vec<Achievement> {
    record(data, race_unlocks(position, used_flashback), launcher_frame)
}

/// Saves each achievement's unlock and reports it: the newly unlocked ones.
/// A live `launcher_frame` also re-sends earlier unlocks, which a fresh
/// qualifying race can promote to Ranked.
pub(crate) fn record(data: &Path, achievements: &[Achievement], launcher_frame: Option<u64>) -> Vec<Achievement> {
    achievements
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
