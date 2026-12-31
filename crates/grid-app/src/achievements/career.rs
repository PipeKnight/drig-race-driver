//! Career-side achievements: what the saved career proves, what an event's
//! end earns, and the trades in the garage (docs/ACHIEVEMENTS.md, "Career
//! achievements"; the original's sites in docs/re/ACHIEVEMENTS_RE.md).
//!
//! The original looks at the career's state all the time (0x5D4200) and at
//! an event's end once (0x5C47B0). Here [`standing`] follows every save of
//! the career, and once its loading, which credits a career from before
//! these achievements. [`Ended::earned`] follows the payout.

use std::path::Path;

use grid_tools::career::data::{Catalogue, Region};
use grid_tools::career::leaderboard::{Entry, PLAYER};
use grid_tools::career::rules::{self, Entrant, RaceResult, RaceSettings};
use grid_tools::career::state::{self, Career};

use super::Achievement;
use super::race::{Places, Progress};

/// `moneyAchievement`: Filthy Rich needs more than this (strict).
pub(crate) const RICH: i64 = 1_400_000;
/// Seasoned Pro: the events with a trophy (0x5D4200 compares with 0x33).
pub(crate) const TROPHIES: u32 = 51;
/// Driver for Hire: the regions with driver offers (0x5D57D0).
pub(crate) const REGIONS: u32 = 3;
/// The places of a Hall of Fame that count (0x5F9DA0).
const FAMOUS: usize = 5;
/// The rank of the Global licence, by `Career::rank`.
const GLOBAL: usize = 3;
/// "On EXTREME": this star level or above (0x5C47B0 `3 < level`).
pub(crate) const EXTREME: i32 = 4;

/// The career's figures the achievements page shows, saved with the progress.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Counts {
    pub regions: u32,
    pub sponsors: u32,
    pub trophies: u32,
    pub money: i64,
}

impl Counts {
    pub(crate) fn of(cat: &Catalogue, career: &Career) -> Self {
        // 0x5D57D0: the regions of the driver offers already driven.
        let raced_in = |region: Region| {
            career.completed_offers.iter().any(|id| {
                cat.driver_offers.get(id).and_then(|o| cat.tier(o.tier_id)).is_some_and(|t| t.region == region)
            })
        };
        // 0x65D440: the reward routine of the team's own events keeps each
        // event won; head-to-heads (0x6788D0) and Le Mans (0x6781F0) have
        // their own routines without it.
        let trophy = |id: &i32| {
            let event = cat.event(*id).filter(|e| !e.head_to_head);
            event.and_then(|e| cat.tier(e.tier_id)).is_some_and(|t| {
                matches!(t.region, Region::Europe | Region::UnitedStates | Region::Japan | Region::International)
            })
        };
        Self {
            regions: [Region::Europe, Region::UnitedStates, Region::Japan].into_iter().filter(|&r| raced_in(r)).count() as u32,
            sponsors: (career.major_sponsor.iter().count() + career.minor_sponsors.iter().flatten().count()) as u32,
            trophies: career.event_results.iter().filter(|(id, place)| **place == 0 && trophy(id)).count() as u32,
            money: career.money,
        }
    }
}

/// Corporate Power: the major sponsor's place and the minor ones.
pub(crate) const SPONSOR_SLOTS: u32 = state::SPONSOR_SLOTS as u32;

/// What the career's state earns by itself (0x5D4200, 0x5D5F00).
pub(crate) fn standing(cat: &Catalogue, career: &Career) -> Vec<Achievement> {
    let counts = Counts::of(cat, career);
    let boards = &career.leaderboards;
    // The first line of a list. A new entry stands last with place 0 until
    // the next event sorts the lists, and the original looks at the team's
    // place only then (0x67B910).
    let leads = |list: &[Entry]| list.first().is_some_and(|entry| entry.id == PLAYER);
    // Each event's Hall of Fame: the legends and the player, by wins.
    let famous = |(&event, &wins): (&i32, &u32)| {
        let place = state::hall_of_fame(cat, event, wins).iter().position(|line| line.driver_id.is_none());
        place.is_some_and(|place| place < FAMOUS)
    };
    let head_to_head_won =
        |(id, place): (&i32, &usize)| *place == 0 && cat.event(*id).is_some_and(|event| event.head_to_head);
    [
        (Achievement::DriverForHire, counts.regions == REGIONS),
        (Achievement::Famous, career.event_wins.iter().any(famous)),
        (
            Achievement::GlobalLicense,
            [Region::Europe, Region::UnitedStates, Region::Japan, Region::International]
                .into_iter()
                .any(|region| career.rank(cat, region) == GLOBAL),
        ),
        (Achievement::CorporatePower, counts.sponsors == SPONSOR_SLOTS),
        (Achievement::HeadToHead, career.event_results.iter().any(head_to_head_won)),
        (Achievement::FilthyRich, counts.money > RICH),
        // Both only while the own team exists (0x628F20).
        (Achievement::TopOfTheTree, career.team_founded && leads(&boards.drivers)),
        (Achievement::TopTeam, career.team_founded && leads(&boards.teams)),
        (Achievement::SeasonedPro, counts.trophies >= TROPHIES),
    ]
    .into_iter()
    .filter_map(|(achievement, holds)| holds.then_some(achievement))
    .collect()
}

/// A paid event, as 0x5C47B0 sees it. A driver offer is an event here too.
pub(crate) struct Ended<'a> {
    pub event_id: i32,
    /// Driven for another team.
    pub offer: bool,
    pub results: &'a [RaceResult],
    pub settings: RaceSettings,
    /// The player's zero-based place in the event.
    pub position: Option<usize>,
    /// The team's points are the most (the team win bonus).
    pub team_first: bool,
}

impl Ended<'_> {
    pub(crate) fn earned(&self, cat: &Catalogue) -> Vec<Achievement> {
        let Some(event) = cat.event(self.event_id) else { return Vec::new() };
        let region = cat.tier(event.tier_id).map(|t| t.region);
        let won = self.position == Some(0);
        let s = &self.settings;
        let extreme = s.star_level >= EXTREME;
        // `competition_format.id`. [I] The original numbers them from 0 in
        // the table's order and leaves out 4, 7 and 8: the drift freestyle,
        // the endurance race and the head-to-head.
        let format = event.competition_format_id;
        let every_bonus = s.pro_mode
            && s.head_camera_only
            && s.manual_gears
            && s.realistic_damage
            && !(s.traction_control || s.steering_assist || s.braking_assist);
        [
            (Achievement::FullRep, won && extreme && every_bonus && matches!(format, 1..=4 | 6 | 7)),
            // Pro and midnight touge.
            (Achievement::TougeKing, won && extreme && matches!(format, 6 | 7)),
            (Achievement::LeMansLegend, won && s.pro_mode && region == Some(Region::LeMans)),
            (Achievement::TeamWin, !self.offer && self.team_first),
            (
                Achievement::GlobalOneTwo,
                !self.offer && !event.head_to_head && region == Some(Region::International) && self.one_two(cat),
            ),
        ]
        .into_iter()
        .filter_map(|(achievement, holds)| holds.then_some(achievement))
        .collect()
    }

    /// The player and the team mate are first and second (0x6707A0: their
    /// places add up to 1).
    fn one_two(&self, cat: &Catalogue) -> bool {
        let points = cat.event(self.event_id).and_then(|e| cat.points.get(&e.points_id));
        let table = rules::event_standings(cat, self.event_id, points.map_or(&[], Vec::as_slice), self.results);
        let place = |who| table.iter().find(|line| line.entrant == who && line.races > 0).map(|line| line.rank);
        place(Entrant::Player).zip(place(Entrant::TeamMate)).is_some_and(|(player, mate)| player + mate == 1)
    }
}

/// Hire & Fire (0x5821F0): the new team mate's rank is above the old one's.
pub(crate) fn better_mate(cat: &Catalogue, old: Option<i32>, new: Option<i32>) -> bool {
    let rank = |driver: Option<i32>| cat.hireable.iter().find(|h| Some(h.driver_id) == driver).map(|h| h.rank_id);
    rank(old).zip(rank(new)).is_some_and(|(old, new)| new > old)
}

/// Power Seller (0x653B60): sold for more than it cost; a car the team was
/// given has no price.
pub(crate) fn profit(paid: i64, sold_for: i64) -> bool {
    paid != 0 && sold_for > paid
}

/// The career was saved: what it now earns, and its figures for the page.
/// `live`: it happened just now, so the launcher hears of it at once.
pub(crate) fn saved(data: &Path, cat: &Catalogue, career: &Career, live: bool) -> Vec<Achievement> {
    let counts = Counts::of(cat, career);
    let mut progress = Progress::load(data);
    if progress.career != counts {
        progress.career = counts;
        progress.save(data);
    }
    record(data, &standing(cat, career), live)
}

/// The career was opened: credits what a career from before these
/// achievements proves. The rest counts from now on.
pub(crate) fn opened(data: &Path, cat: &Catalogue, career: &Career, places: &Places) -> Vec<Achievement> {
    let mut progress = Progress::load(data);
    let before = progress.venues.len();
    progress.venues.extend(career.layout_races.keys().filter_map(|layout| cat.venues.get(layout)));
    if progress.venues.len() != before {
        progress.save(data);
    }
    let mut earned = progress.history_unlocks(places);
    // First Wheels: every car but the first one was bought, until the last
    // head-to-head gives the team all of them.
    let bought = |car: &state::OwnedCar| car.paid != 0 || !career.game_completed && car.vehicle_id != cat.initial_vehicle_id;
    if career.cars.iter().chain(&career.parked_cars).any(bought) {
        earned.push(Achievement::FirstWheels);
    }
    let mut new = record(data, &earned, false);
    new.extend(saved(data, cat, career, false));
    new
}

pub(crate) fn record(data: &Path, earned: &[Achievement], live: bool) -> Vec<Achievement> {
    let live = live && !crate::settings::diagnostics().achievements_check;
    super::record(data, earned, live.then(super::frame))
}

#[cfg(test)]
mod tests {
    use grid_tools::career::rules::Classified;
    use super::*;
    use Achievement::*;

    fn race(order: &[Entrant]) -> RaceResult {
        let order = order.iter().map(|&entrant| Classified { entrant, finished: true, undamaged: true }).collect();
        RaceResult { order, flashbacks: None }
    }

    const ALL_OUT: RaceSettings = RaceSettings {
        star_level: EXTREME,
        head_camera_only: true,
        pro_mode: true,
        manual_gears: true,
        traction_control: false,
        steering_assist: false,
        braking_assist: false,
        realistic_damage: true,
    };

    fn catalogue() -> Catalogue {
        let root = std::path::PathBuf::from(std::env::var("GRID_GAME_ROOT").unwrap());
        Catalogue::from_database(&grid_tools::read_database(&root).unwrap()).unwrap()
    }

    /// The first own event that `pick` takes.
    fn event(cat: &Catalogue, pick: impl Fn(&grid_tools::career::data::Event, Region) -> bool) -> i32 {
        let own = |e: &&grid_tools::career::data::Event| {
            cat.tier(e.tier_id).is_some_and(|tier| !tier.driver_offers && pick(e, tier.region))
        };
        cat.events.values().find(own).unwrap().id
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn the_career_proves_its_achievements() {
        let cat = catalogue();
        let mut c = Career::new();
        assert!(standing(&cat, &c).is_empty());

        // Two regions are not enough; Le Mans is none of the three.
        let offer = |region| cat.driver_offers.values().find(|o| cat.tier(o.tier_id).unwrap().region == region).unwrap().id;
        c.completed_offers.extend([Region::Europe, Region::Japan, Region::LeMans].map(offer));
        assert_eq!((Counts::of(&cat, &c).regions, standing(&cat, &c)), (2, vec![]));
        c.completed_offers.insert(offer(Region::UnitedStates));
        assert_eq!(standing(&cat, &c), [DriverForHire]);
        c.completed_offers.clear();

        c.major_sponsor = Some(1);
        c.minor_sponsors = [Some(2); state::MINOR_SLOTS];
        assert_eq!(standing(&cat, &c), [CorporatePower]);
        c.minor_sponsors[3] = None;
        assert_eq!(standing(&cat, &c), []);
        c.major_sponsor = None;

        c.money = RICH;
        assert_eq!(standing(&cat, &c), []);
        c.money += 1;
        assert_eq!(standing(&cat, &c), [FilthyRich]);
        c.money = 0;

        // The Global licence is the total reputation's.
        c.reputation[0] = cat.ranks[2].reputation_to_unlock;
        assert_eq!(standing(&cat, &c), []);
        c.reputation[0] = cat.ranks[3].reputation_to_unlock;
        assert_eq!(standing(&cat, &c), [GlobalLicense]);
        c.reputation[0] = 0;

        // The boards count only with the own team.
        c.ensure_leaderboards(&cat);
        c.leaderboards.drivers.rotate_right(1);
        assert_eq!(standing(&cat, &c), []);
        c.team_founded = true;
        assert_eq!(standing(&cat, &c), [TopOfTheTree]);
        c.leaderboards.drivers.rotate_left(1);
        // The new team stands last, with place 0.
        c.leaderboards.add_player_team();
        assert_eq!(c.leaderboards.player_team().unwrap().rank, 0);
        assert_eq!(standing(&cat, &c), []);
        c.leaderboards.teams.rotate_right(1);
        assert_eq!(standing(&cat, &c), [TopTeam]);
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn trophies_head_to_heads_and_the_hall_of_fame() {
        let cat = catalogue();
        let mut c = Career::new();
        // The game has exactly the original's number of trophies.
        c.event_results = cat.events.keys().map(|&id| (id, 1)).collect();
        assert_eq!(Counts::of(&cat, &c).trophies, 0);
        c.event_results.values_mut().for_each(|place| *place = 0);
        assert_eq!(Counts::of(&cat, &c).trophies, TROPHIES);
        assert_eq!(standing(&cat, &c), [HeadToHead, SeasonedPro]);
        let duel = event(&cat, |e, _| e.head_to_head);
        c.event_results.retain(|id, _| *id == duel);
        assert_eq!(standing(&cat, &c), [HeadToHead]);
        c.event_results.insert(duel, 1);
        assert_eq!(standing(&cat, &c), []);

        // Among the first five of an event's list.
        let long = cat.legends.iter().find(|(_, l)| l.len() >= FAMOUS).map(|(id, l)| (*id, l.clone()));
        if let Some((id, legends)) = long {
            let mut wins: Vec<u32> = legends.iter().map(|l| l.wins).collect();
            wins.sort_by_key(|w| std::cmp::Reverse(*w));
            let needed = wins[FAMOUS - 1];
            c.event_wins.insert(id, needed);
            assert_eq!(standing(&cat, &c), [Famous]);
            if needed > 1 {
                c.event_wins.insert(id, needed - 1);
                assert_eq!(standing(&cat, &c), []);
            }
        }
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn what_an_event_earns_at_its_end() {
        let cat = catalogue();
        let (me, mate) = (Entrant::Player, Entrant::TeamMate);
        let rival = Entrant::Ai { driver: 5, team: 9 };
        let ended = |event_id, settings, position| Ended { event_id, offer: false, results: &[], settings, position, team_first: false };
        let circuit = event(&cat, |e, r| e.competition_format_id == 1 && r == Region::Europe);
        assert_eq!(ended(circuit, ALL_OUT, Some(0)).earned(&cat), [FullRep]);
        assert_eq!(ended(circuit, ALL_OUT, Some(1)).earned(&cat), []);
        assert_eq!(ended(circuit, ALL_OUT, None).earned(&cat), []);
        // Every one of the options is needed.
        for change in [
            |s: &mut RaceSettings| s.star_level = 3,
            |s: &mut RaceSettings| s.pro_mode = false,
            |s: &mut RaceSettings| s.head_camera_only = false,
            |s: &mut RaceSettings| s.manual_gears = false,
            |s: &mut RaceSettings| s.realistic_damage = false,
            |s: &mut RaceSettings| s.traction_control = true,
            |s: &mut RaceSettings| s.steering_assist = true,
            |s: &mut RaceSettings| s.braking_assist = true,
        ] {
            let mut settings = ALL_OUT;
            change(&mut settings);
            assert_eq!(ended(circuit, settings, Some(0)).earned(&cat), []);
        }
        let level = |star_level| RaceSettings { star_level, ..Default::default() };
        for format in [6, 7] {
            let touge = event(&cat, |e, _| e.competition_format_id == format);
            assert_eq!(ended(touge, level(5), Some(0)).earned(&cat), [TougeKing]);
            assert_eq!(ended(touge, level(3), Some(0)).earned(&cat), []);
            assert_eq!(ended(touge, level(4), Some(1)).earned(&cat), []);
        }
        let le_mans = event(&cat, |_, r| r == Region::LeMans);
        let pro = RaceSettings { pro_mode: true, ..Default::default() };
        assert_eq!(ended(le_mans, pro, Some(0)).earned(&cat), [LeMansLegend]);
        assert_eq!(ended(le_mans, level(5), Some(0)).earned(&cat), []);

        let team = Ended { team_first: true, ..ended(circuit, level(1), Some(2)) };
        assert_eq!(team.earned(&cat), [TeamWin]);
        assert_eq!(Ended { offer: true, ..team }.earned(&cat), []);

        let global = event(&cat, |e, r| r == Region::International && !e.head_to_head);
        let two = |results: &[RaceResult], event_id| Ended { results, ..ended(event_id, level(1), Some(0)) }.earned(&cat);
        assert_eq!(two(&[race(&[mate, me, rival]), race(&[me, mate, rival])], global), []);
        assert_eq!(two(&[race(&[mate, me, rival]), race(&[mate, rival, me]), race(&[mate, rival, me])], global), []);
        assert_eq!(two(&[race(&[mate, me, rival]), race(&[mate, me, rival])], global), [GlobalOneTwo]);
        assert_eq!(two(&[race(&[me, mate, rival])], global), [GlobalOneTwo]);
        assert_eq!(two(&[race(&[me, rival, mate])], global), []);
        assert_eq!(two(&[race(&[me, mate, rival])], circuit), []);
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn an_older_career_is_credited_once_when_it_opens() {
        let root = std::path::PathBuf::from(std::env::var("GRID_GAME_ROOT").unwrap());
        let db = grid_tools::read_database(&root).unwrap();
        let (cat, places) = (Catalogue::from_database(&db).unwrap(), Places::read(&db));
        let dir = std::env::temp_dir().join(format!("drig-career-achievements-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut c = Career::new();
        assert!(opened(&dir, &cat, &c, &places).is_empty());
        // The first car comes with the team; the next one is bought.
        c.add_money(&cat, cat.start_money);
        assert!(c.team_founded && !c.cars.is_empty());
        assert!(opened(&dir, &cat, &c, &places).is_empty());
        let other = cat.vehicles.values().find(|v| v.purchasable && v.id != cat.initial_vehicle_id).unwrap();
        c.money = RICH + 1 + other.purchase_price;
        c.buy_car(&cat, other.id).unwrap();
        assert_eq!(c.cars.last().unwrap().paid, other.purchase_price);
        // Every layout raced: all venues.
        c.layout_races = cat.venues.keys().map(|&layout| (layout, 1)).collect();
        assert_eq!(opened(&dir, &cat, &c, &places), [GlobeHopper, CitySlicker, FirstWheels, FilthyRich]);
        assert!(opened(&dir, &cat, &c, &places).is_empty() && saved(&dir, &cat, &c, true).is_empty());
        assert_eq!(Progress::load(&dir).career.money, RICH + 1);
        // Cars the last head-to-head gave prove nothing.
        c.cars.iter_mut().for_each(|car| car.paid = 0);
        c.game_completed = true;
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(!opened(&dir, &cat, &c, &places).contains(&FirstWheels));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_sale_needs_a_price_and_a_profit() {
        assert!(profit(20_000, 20_001));
        assert!(!profit(20_000, 20_000) && !profit(0, 30_000));
    }

    #[test]
    fn a_better_mate_replaces_a_lower_ranked_one() {
        let driver = |driver_id, rank_id| grid_tools::career::data::Hireable {
            driver_id, rank_id, first_name: String::new(), surname: String::new(), region_id: 1, signing_fee: 0,
            winnings_percentage: 0, skill: 0., team_id: 0,
        };
        let cat = Catalogue { hireable: vec![driver(1, 1), driver(2, 2), driver(3, 2)], ..Default::default() };
        assert!(better_mate(&cat, Some(1), Some(2)));
        assert!(!better_mate(&cat, Some(2), Some(3)) && !better_mate(&cat, Some(2), Some(1)));
        assert!(!better_mate(&cat, None, Some(2)));
    }
}
