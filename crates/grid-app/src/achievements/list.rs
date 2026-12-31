//! All 54 achievements with their state, for the achievements page: earned,
//! when, how far, and why one cannot be earned yet (docs/ACHIEVEMENTS.md,
//! "The list for the page"). Reads files only; needs no open career.

use std::{path::Path, time::{Duration, SystemTime, UNIX_EPOCH}};

use super::{Achievement, career, race};

/// The reference catalogue: the order, the event names and the texts.
const CATALOGUE: &str = include_str!("../../../../docs/recomplauncher-achievements.json");

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Entry {
    /// The event name: the only key. Catalogue and launcher number them differently.
    pub id: String,
    pub title: String,
    pub description: String,
    pub earned: bool,
    /// `None` when not earned, or when the time cannot be read.
    pub date: Option<Date>,
    /// Only where something is counted; not clamped to the target.
    pub progress: Option<Progress>,
    pub available: Available,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Date {
    pub time: SystemTime,
    /// Written by the unlock itself. Otherwise it is the file's time, which
    /// a copy of the folder changes.
    pub exact: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Progress {
    pub now: f64,
    pub target: f64,
    pub unit: Unit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Unit {
    Count,
    Metres,
    Money,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Available {
    Now,
    NeedsOnline,
    NeedsDlc,
    /// This version has no trigger for it.
    NotYet,
}

/// The achievements that only a race against people can earn.
const ONLINE: [&str; 6] = [
    "reach-elite-online-rank",
    "reach-top-online-rank",
    "beat-marked-online-opponent",
    "first-ranked-online-win",
    "five-ranked-online-wins",
    "8-ball-win-online-in-every-car",
];

/// Every achievement in the catalogue's order.
pub(crate) fn overview(data: &Path) -> Vec<Entry> {
    let counted = race::Progress::load(data);
    let catalogue: serde_json::Value = serde_json::from_str(CATALOGUE).unwrap_or_default();
    let rows = catalogue["achievements"].as_array().cloned().unwrap_or_default();
    rows.iter()
        .map(|row| {
            let text = |key: &str| row[key].as_str().unwrap_or_default().to_owned();
            let id = text("event");
            let known = Achievement::ALL.into_iter().find(|a| a.id() == id);
            let file = super::unlock_file(data, &id);
            let earned = file.is_file();
            Entry {
                title: text("title"),
                description: text("description"),
                earned,
                date: earned.then(|| date(&file)).flatten(),
                progress: known.and_then(|a| progress(a, &counted)),
                available: match known {
                    Some(_) => Available::Now,
                    None if ONLINE.contains(&id.as_str()) => Available::NeedsOnline,
                    None => Available::NotYet,
                },
                id,
            }
        })
        .collect()
}

/// The seconds since 1970 that the unlock wrote; an older, empty file has
/// only its own time.
fn date(file: &Path) -> Option<Date> {
    let written = std::fs::read_to_string(file).ok().and_then(|text| text.trim().parse().ok());
    if let Some(time) = written.and_then(|seconds| UNIX_EPOCH.checked_add(Duration::from_secs(seconds))) {
        return Some(Date { time, exact: true });
    }
    let time = std::fs::metadata(file).ok()?.modified().ok()?;
    Some(Date { time, exact: false })
}

fn progress(achievement: Achievement, counted: &race::Progress) -> Option<Progress> {
    let miles = |now: f64, miles: f64| Progress { now, target: miles * race::MILE, unit: Unit::Metres };
    let count = |now: u32, target: u32| Progress { now: now.into(), target: target.into(), unit: Unit::Count };
    let ([cars, venues, cities], career) = (counted.done, &counted.career);
    Some(match achievement {
        Achievement::EveryCar => count(cars, race::CARS),
        Achievement::GlobeHopper => count(venues, race::VENUES),
        Achievement::CitySlicker => count(cities, race::CITIES),
        Achievement::DriverForHire => count(career.regions, career::REGIONS),
        Achievement::CorporatePower => count(career.sponsors, career::SPONSOR_SLOTS),
        Achievement::SeasonedPro => count(career.trophies, career::TROPHIES),
        // More than this earns it.
        Achievement::FilthyRich => Progress { now: career.money as f64, target: career::RICH as f64, unit: Unit::Money },
        Achievement::ShortHaul => miles(counted.total_m, race::SHORT_HAUL_MILES),
        Achievement::LongHaul => miles(counted.total_m, race::LONG_HAUL_MILES),
        Achievement::HighMileage => {
            miles(counted.car_m.values().copied().fold(0., f64::max), race::ONE_CAR_MILES)
        }
        // More than 20 rolls earn it.
        Achievement::KeepRolling => Progress {
            now: f64::from(counted.rolls),
            target: f64::from(race::ROLLS + 1),
            unit: Unit::Count,
        },
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_has_every_achievement_with_its_state() {
        let dir = std::env::temp_dir().join(format!("drig-achievement-list-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let find = |list: &[Entry], id: &str| list.iter().find(|e| e.id == id).unwrap().clone();

        let list = overview(&dir);
        assert_eq!(list.len(), 54);
        assert!(list.iter().all(|e| !e.earned && e.date.is_none() && !e.title.is_empty() && !e.description.is_empty()));
        assert_eq!((list[0].id.as_str(), list[53].id.as_str()), ("win-after-full-spin", "8-ball-win-online-in-every-car"));
        for known in Achievement::ALL {
            let entry = find(&list, known.id());
            assert_eq!((entry.title.as_str(), entry.available), (known.title(), Available::Now));
        }
        assert_eq!(list.iter().filter(|e| e.available == Available::Now).count(), Achievement::ALL.len());
        assert_eq!(list.iter().filter(|e| e.available == Available::NeedsOnline).count(), ONLINE.len());

        // A new unlock knows its time, an old empty file only its own.
        let before = SystemTime::now() - Duration::from_secs(2);
        assert_eq!(super::super::record(&dir, &[Achievement::FirstWin], None), [Achievement::FirstWin]);
        std::fs::write(dir.join("achievements/airtime-one-second.unlock"), "").unwrap();
        let counted = race::Progress { total_m: 1000., rolls: 30, car_m: [("a".into(), 400.), ("b".into(), 600.)].into(), ..Default::default() };
        assert!(counted.save(&dir));
        let list = overview(&dir);
        let win = find(&list, "first-circuit-win");
        assert!(win.earned && win.date.is_some_and(|d| d.exact && d.time >= before));
        let old = find(&list, "airtime-one-second");
        assert!(old.earned && old.date.is_some_and(|d| !d.exact));

        let now = |id: &str| find(&list, id).progress.map(|p| (p.now, p.target, p.unit));
        assert_eq!(now("drive-500-miles-total"), Some((1000., 500. * race::MILE, Unit::Metres)));
        assert_eq!(now("drive-750-miles-in-one-car"), Some((600., 750. * race::MILE, Unit::Metres)));
        assert_eq!(now("roll-over-20-times"), Some((30., 21., Unit::Count)));
        assert_eq!(now("first-circuit-win"), None);
        assert_eq!(now("race-at-every-venue"), Some((0., 15., Unit::Count)));
        let counted = race::Progress {
            done: [44, 15, 7],
            career: career::Counts { regions: 2, sponsors: 5, trophies: 50, money: 900_000 },
            ..Default::default()
        };
        assert!(counted.save(&dir));
        let list = overview(&dir);
        let now = |id: &str| find(&list, id).progress.map(|p| (p.now, p.target, p.unit));
        assert_eq!(now("drive-base-roster"), Some((44., 45., Unit::Count)));
        assert_eq!(now("race-at-every-city-venue"), Some((7., 7., Unit::Count)));
        assert_eq!(now("race-for-teams-in-every-region"), Some((2., 3., Unit::Count)));
        assert_eq!(now("fill-sponsor-slots"), Some((5., 8., Unit::Count)));
        assert_eq!(now("win-all-career-event-trophies"), Some((50., 51., Unit::Count)));
        assert_eq!(now("afford-murcielago-gtr"), Some((900_000., 1_400_000., Unit::Money)));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
