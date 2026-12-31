//! Local unlocks for player races. A file is the unlock; creating it
//! exclusively makes repeats and simultaneous sessions harmless. It holds the
//! time in seconds since 1970 (empty in files from before January 2027). The race-side
//! conditions (telemetry, results, odometers, event rounds) live in [`race`],
//! those of GRID World in [`career`] (docs/ACHIEVEMENTS.md).

use std::{
    fs, io,
    path::{Path, PathBuf},
};

pub(crate) mod career;
pub(crate) mod launcher;
#[allow(dead_code, reason = "the achievements page reads it (row 222)")]
pub(crate) mod list;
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
    EveryCar,
    DriverForHire,
    Famous,
    GlobalLicense,
    FirstWheels,
    FullRep,
    CorporatePower,
    HeadToHead,
    HireAndFire,
    FilthyRich,
    PowerSeller,
    GlobeHopper,
    TopOfTheTree,
    TopTeam,
    RecordBreaker,
    SeasonedPro,
    CitySlicker,
    GlobalOneTwo,
    HotLap,
    TougeKing,
    LeMansLegend,
    TeamWin,
}

impl Achievement {
    const ALL: [Self; 45] = [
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
        Self::EveryCar,
        Self::DriverForHire,
        Self::Famous,
        Self::GlobalLicense,
        Self::FirstWheels,
        Self::FullRep,
        Self::CorporatePower,
        Self::HeadToHead,
        Self::HireAndFire,
        Self::FilthyRich,
        Self::PowerSeller,
        Self::GlobeHopper,
        Self::TopOfTheTree,
        Self::TopTeam,
        Self::RecordBreaker,
        Self::SeasonedPro,
        Self::CitySlicker,
        Self::GlobalOneTwo,
        Self::HotLap,
        Self::TougeKing,
        Self::LeMansLegend,
        Self::TeamWin,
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
            Self::EveryCar => "drive-base-roster",
            Self::DriverForHire => "race-for-teams-in-every-region",
            Self::Famous => "enter-hall-of-fame",
            Self::GlobalLicense => "unlock-global-license",
            Self::FirstWheels => "first-career-car-purchase",
            Self::FullRep => "max-race-reputation",
            Self::CorporatePower => "fill-sponsor-slots",
            Self::HeadToHead => "first-career-head-to-head-win",
            Self::HireAndFire => "hire-higher-ranked-teammate",
            Self::FilthyRich => "afford-murcielago-gtr",
            Self::PowerSeller => "sell-car-for-profit",
            Self::GlobeHopper => "race-at-every-venue",
            Self::TopOfTheTree => "lead-career-driver-standings",
            Self::TopTeam => "lead-career-team-standings",
            Self::RecordBreaker => "okatama-full-under-90-seconds",
            Self::SeasonedPro => "win-all-career-event-trophies",
            Self::CitySlicker => "race-at-every-city-venue",
            Self::GlobalOneTwo => "finish-team-one-two-at-global-tier",
            Self::HotLap => "beat-authored-lap-benchmark",
            Self::TougeKing => "win-touge-on-highest-difficulty",
            Self::LeMansLegend => "win-le-mans-in-pro-mode",
            Self::TeamWin => "first-career-team-event-win",
        }
    }

    fn unlock_path(self, data: &Path) -> PathBuf {
        unlock_file(data, self.id())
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
            Self::EveryCar => "Gotta Drive 'Em All",
            Self::DriverForHire => "Driver for Hire",
            Self::Famous => "When Will I Be Famous?",
            Self::GlobalLicense => "Global License",
            Self::FirstWheels => "First Wheels",
            Self::FullRep => "Full Rep",
            Self::CorporatePower => "Corporate Power",
            Self::HeadToHead => "Head 2 Head",
            Self::HireAndFire => "Hire & Fire",
            Self::FilthyRich => "Filthy Rich",
            Self::PowerSeller => "Power Seller",
            Self::GlobeHopper => "Globe Hopper",
            Self::TopOfTheTree => "Top of the Tree",
            Self::TopTeam => "Top of Team Leaderboard",
            Self::RecordBreaker => "Record Breaker",
            Self::SeasonedPro => "Seasoned Pro",
            Self::CitySlicker => "City Slicker",
            Self::GlobalOneTwo => "1st and 2nd at Global",
            Self::HotLap => "Hot Lap",
            Self::TougeKing => "Touge King",
            Self::LeMansLegend => "Le Mans Legend",
            Self::TeamWin => "Team Win",
        }
    }
}

fn unlock_file(data: &Path, id: &str) -> PathBuf {
    data.join("achievements").join(format!("{id}.unlock"))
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

/// The launcher's frame of an unlock outside a race, which has no ticks: the
/// time since the first one, in 60ths of a second.
pub(crate) fn frame() -> u64 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    1 + (START.get_or_init(std::time::Instant::now).elapsed().as_millis() * 60 / 1000) as u64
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
        Ok(mut file) => {
            // Without its time the unlock still counts.
            if let Ok(now) = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) {
                let _ = io::Write::write_all(&mut file, format!("{}\n", now.as_secs()).as_bytes());
            }
            Ok(true)
        }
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
