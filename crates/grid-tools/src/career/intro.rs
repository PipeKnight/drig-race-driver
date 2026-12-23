//! Which car a career race's grid intro introduces, and the line spoken over
//! it (0x6B9AD0, 0x6AEB50; docs/FRONT_END_FLOW.md "Race-intro shot rules").

use crate::series::Mt;

/// Why a car is introduced, in the original's record order (0xDB4F70) [D].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Reason {
    KeyTeamDriver,
    DriverInPole,
    LastRaceWinner,
    EventLeader,
    EventChallenger,
    LastSeasonChampion,
    CircuitFavourite,
    OnForm,
    ReturnToForm,
    Underperformer,
    OfferRival,
    OfferNoDamage,
    OfferPosition,
    Ravenwest,
}

impl Reason {
    pub const ALL: [Reason; 14] = [
        Self::KeyTeamDriver,
        Self::DriverInPole,
        Self::LastRaceWinner,
        Self::EventLeader,
        Self::EventChallenger,
        Self::LastSeasonChampion,
        Self::CircuitFavourite,
        Self::OnForm,
        Self::ReturnToForm,
        Self::Underperformer,
        Self::OfferRival,
        Self::OfferNoDamage,
        Self::OfferPosition,
        Self::Ravenwest,
    ];

    /// The speech event (0xDB4FA8) [D].
    pub fn speech(self) -> &'static str {
        match self {
            Self::KeyTeamDriver => "AIgridQuick",
            Self::DriverInPole => "AIgridExpectation",
            Self::LastRaceWinner => "AIgridPrevious",
            Self::EventLeader => "AIgridLeader",
            Self::EventChallenger => "AIgridPreviousGood",
            Self::LastSeasonChampion => "AIgridChamp",
            Self::CircuitFavourite => "AIgridCircuit",
            Self::OnForm => "AIgridOnForm",
            Self::ReturnToForm => "AIgridReturnForm",
            Self::Underperformer => "AIgridUnderAch",
            Self::OfferRival => "AIgridDriverOfferRival",
            Self::OfferNoDamage => "PlayergridDriverOfferNoDamage",
            Self::OfferPosition => "PlayergridDriverOfferPosition",
            Self::Ravenwest => "Ravenwest_intro",
        }
    }
}

/// `team_type.type`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Team {
    #[default]
    Other,
    Key,
    PrimaryKey,
}

/// A car on the grid, in slot order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Car {
    pub player: bool,
    pub team_mate: bool,
    pub team: Team,
    /// Points in the event before this race.
    pub points: i32,
    pub won_last_race: bool,
    /// In an endurance race, another class than the player's.
    pub other_class: bool,
    /// The team a beat-rival offer names.
    pub offer_rival: bool,
}

/// The driver offer's objective.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Offer {
    NoDamage,
    FinishingPlace,
    BeatRival,
    /// Another objective introduces nobody.
    Other,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Race {
    /// The race's index in its event, and the event's race count.
    pub index: usize,
    pub count: usize,
    pub offer: Option<Offer>,
    /// The grid index of the car introduced before this event's last race.
    pub introduced_last: Option<usize>,
}

/// The introduced car's grid index and the reason. The original keeps up to
/// 14 records but shows one car: its queue length is always 1 (0x6AEB66).
/// [I] Its car list is taken to be in grid order.
pub fn choose(cars: &[Car], race: Race, random: &mut Mt) -> Option<(usize, Reason)> {
    let last_race = race.count >= 2 && race.index + 1 == race.count;
    let first_race = race.index == 0;
    // 0x6AD730.
    let eligible = |i: usize| {
        let car = &cars[i];
        !car.player && !car.team_mate && !car.other_class && (last_race || race.introduced_last != Some(i))
    };
    let mut records: [Option<usize>; 14] = [None; 14];
    let all = 0..cars.len();
    let last_of = |team: Team| all.clone().rev().find(|&i| cars[i].team == team && eligible(i));
    let set = |records: &mut [Option<usize>; 14], reason: Reason, car: Option<usize>| records[reason as usize] = car;

    set(&mut records, Reason::DriverInPole, all.clone().next().filter(|&i| eligible(i)));
    set(&mut records, Reason::KeyTeamDriver, last_of(Team::Key));
    if first_race {
        set(&mut records, Reason::Ravenwest, last_of(Team::PrimaryKey));
    } else {
        // The first car with the most points, 0x6ADE00.
        let most = cars.iter().map(|c| c.points).max();
        let leader = all.clone().find(|&i| Some(cars[i].points) == most);
        set(&mut records, Reason::EventLeader, leader.filter(|&i| eligible(i)));
        if last_race && records[Reason::EventLeader as usize].is_none() {
            // 0x6ADFE0: the runner-up of a sole leader.
            let sole = cars.iter().filter(|c| Some(c.points) == most).count() == 1;
            let second = cars.iter().map(|c| c.points).filter(|&p| Some(p) != most).max();
            let runner_up = all.clone().find(|&i| sole && Some(cars[i].points) == second);
            set(&mut records, Reason::EventChallenger, runner_up.filter(|&i| eligible(i)));
        }
        set(&mut records, Reason::LastRaceWinner, all.clone().find(|&i| cars[i].won_last_race).filter(|&i| eligible(i)));
    }
    // 0x6B6120: cars no record names yet, three from the front and one from the back.
    let unnamed = |records: &[Option<usize>; 14], i: usize| !records.contains(&Some(i)) && eligible(i);
    for reason in [Reason::CircuitFavourite, Reason::OnForm, Reason::ReturnToForm] {
        let car = all.clone().find(|&i| unnamed(&records, i));
        set(&mut records, reason, car);
    }
    let back = all.clone().rev().find(|&i| unnamed(&records, i));
    set(&mut records, Reason::Underperformer, back);
    // 0x6AE790: any other, the last one found from a random start.
    if !cars.is_empty() {
        let start = random.range(0, 1000) as usize;
        let car = all.clone().map(|i| (start + i) % cars.len()).rfind(|&i| unnamed(&records, i));
        set(&mut records, Reason::LastSeasonChampion, car);
    }

    let named = |reason: Reason| records[reason as usize].map(|car| (car, reason));
    if let Some(ravenwest) = named(Reason::Ravenwest) {
        return Some(ravenwest);
    }
    if let Some(offer) = race.offer {
        let player = all.clone().find(|&i| cars[i].player);
        return match offer {
            Offer::NoDamage => player.map(|car| (car, Reason::OfferNoDamage)),
            Offer::FinishingPlace => player.map(|car| (car, Reason::OfferPosition)),
            Offer::BeatRival => all.clone().find(|&i| cars[i].offer_rival).map(|car| (car, Reason::OfferRival)),
            Offer::Other => None,
        };
    }
    if last_race && let Some(rival) = named(Reason::EventLeader).or(named(Reason::EventChallenger)) {
        return Some(rival);
    }
    // One entry per car, under its first reason (0x6AEB80).
    let mut pool: Vec<(usize, Reason)> = Vec::new();
    for entry in Reason::ALL.into_iter().filter_map(named) {
        if !pool.iter().any(|(car, _)| *car == entry.0) {
            pool.push(entry);
        }
    }
    (!pool.is_empty()).then(|| pool[(random.range(0, 1000) as usize + 1) % pool.len()])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(n: usize) -> Vec<Car> {
        let mut cars = vec![Car::default(); n];
        cars[n - 1].player = true;
        cars
    }

    fn reasons(cars: &[Car], race: Race) -> Vec<(usize, Reason)> {
        let mut seen: Vec<_> = (0..400).filter_map(|seed| choose(cars, race, &mut Mt::new(seed))).collect();
        seen.sort();
        seen.dedup();
        seen
    }

    #[test]
    fn an_ordinary_race_draws_one_of_the_named_cars() {
        let race = Race { index: 1, count: 3, ..Default::default() };
        let mut cars = field(8);
        cars[2].points = 10;
        cars[4].won_last_race = true;
        cars[6].team_mate = true;
        let seen = reasons(&cars, race);
        assert!(seen.contains(&(0, Reason::DriverInPole)) && seen.contains(&(2, Reason::EventLeader)));
        assert!(seen.contains(&(4, Reason::LastRaceWinner)) && seen.contains(&(1, Reason::CircuitFavourite)));
        assert!(seen.contains(&(3, Reason::OnForm)) && seen.contains(&(5, Reason::ReturnToForm)));
        assert!(seen.iter().all(|&(car, _)| car < 6), "{seen:?}");
        // Not the car introduced before the last race.
        let seen = reasons(&cars, Race { introduced_last: Some(2), ..race });
        assert!(!seen.is_empty() && seen.iter().all(|&(car, _)| car != 2));
        cars[4].other_class = true;
        assert!(reasons(&cars, race).iter().all(|&(car, _)| car != 4));
    }

    #[test]
    fn ravenwest_opens_an_event_and_the_leader_closes_it() {
        let mut cars = field(6);
        cars[3].team = Team::PrimaryKey;
        cars[1].team = Team::Key;
        let first = Race { index: 0, count: 3, ..Default::default() };
        assert_eq!(reasons(&cars, first), [(3, Reason::Ravenwest)]);
        cars[1].points = 20;
        cars[2].points = 12;
        let last = Race { index: 2, count: 3, introduced_last: Some(1), ..Default::default() };
        assert_eq!(reasons(&cars, last), [(1, Reason::EventLeader)]);
        // The player leads: the runner-up, unless the lead is shared.
        cars[5].points = 30;
        assert_eq!(reasons(&cars, last), [(1, Reason::EventChallenger)]);
        cars[2].points = 30;
        cars[2].team_mate = true;
        assert!(reasons(&cars, last).len() > 1);
    }

    #[test]
    fn a_driver_offer_introduces_its_objective() {
        let mut cars = field(5);
        cars[2].offer_rival = true;
        let race = |offer| Race { index: 0, count: 1, offer: Some(offer), introduced_last: None };
        assert_eq!(reasons(&cars, race(Offer::BeatRival)), [(2, Reason::OfferRival)]);
        assert_eq!(reasons(&cars, race(Offer::NoDamage)), [(4, Reason::OfferNoDamage)]);
        assert_eq!(reasons(&cars, race(Offer::FinishingPlace)), [(4, Reason::OfferPosition)]);
        assert!(reasons(&cars, race(Offer::Other)).is_empty());
        assert!(choose(&[], race(Offer::Other), &mut Mt::new(1)).is_none());
    }
}
