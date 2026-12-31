//! What the tree page of a knockout shows after the player's match, and in
//! which order (`ScreenKnockOutTree`: 0x547460 fills it, 0x535AF0 opens it,
//! 0x548A40 is its step) [D]. The drawing is the application's.
use super::{Knockout, Match};
use crate::career::rules::Entrant;

/// The page's timers (`ko_tree_*` in persistentdatacommon.xml) [D], since
/// the round on the page began.
pub const ARROWS: f32 = 1.;
pub const MOVE: f32 = 1.9;
pub const FLIP: f32 = 2.5;

/// A match on the page: its round and its place in the round, from the top.
pub type Place = (usize, usize);

/// The colours of a bar, by their events.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    Player,
    Known,
    Loser,
    Winner,
}

impl Look {
    pub fn event(self) -> &'static str {
        match self {
            Self::Player => "ko_tree_player",
            Self::Known => "ko_tree_unraced_known",
            Self::Loser => "ko_tree_race_loser",
            Self::Winner => "ko_tree_winner",
        }
    }
}

/// A driver's bar in one match.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bar {
    pub place: Place,
    /// 0 is the upper bar of the match.
    pub side: usize,
    /// The place in the field.
    pub driver: usize,
    /// None before the match, `Some(None)` for a match without a result.
    pub result: Option<Option<f64>>,
    pub look: Look,
}

impl Bar {
    /// Whether the arrow to the next round stands behind the bar.
    pub fn arrow(&self) -> bool {
        self.look == Look::Winner
    }
}

/// Where the drivers stand in the tree. The page swaps some pairs of the
/// first round: 0x4D8B90 gives a mask that the event draws once. AUTHORED:
/// taken from the drawn results, which the event keeps anyway.
fn mask(tree: &Knockout) -> u64 {
    let drawn = tree.drawn.iter().flatten().fold(0xCBF2_9CE4_8422_2325_u64, |hash, value| (hash ^ value.to_bits()).wrapping_mul(0x0100_0000_01B3));
    drawn >> 40
}

fn slot(mask: u64, driver: usize) -> usize {
    driver ^ (mask >> (driver / 2) & 1) as usize
}

/// The bars of all matches that are over and of the next round.
pub fn bars(tree: &Knockout) -> Vec<Bar> {
    let mask = mask(tree);
    let mut bars = Vec::new();
    let mut add = |round: usize, driver: usize, own: Option<(&Match, usize)>| {
        let slot = slot(mask, driver) >> round;
        let entrant = tree.drivers[driver];
        let look = match own {
            Some((m, side)) if m.winner == side => Look::Winner,
            // The player's and the team mate's bars keep their colour.
            Some(_) if !matches!(entrant, Entrant::Player | Entrant::TeamMate) => Look::Loser,
            _ if entrant == Entrant::Player => Look::Player,
            _ => Look::Known,
        };
        bars.push(Bar { place: (round, slot / 2), side: slot % 2, driver, result: own.map(|(m, side)| m.results[side]), look });
    };
    for (round, matches) in tree.rounds.iter().enumerate() {
        for m in matches {
            (0..2).for_each(|side| add(round, m.drivers[side], Some((m, side))));
        }
    }
    for driver in tree.pairs().into_iter().flatten() {
        add(tree.rounds.len(), driver, None);
    }
    bars
}

/// The lines between the rounds that light up on the player's way: the match
/// they lead to, and whether it is the upper one.
pub fn way(tree: &Knockout) -> Vec<(Place, bool)> {
    let own = |bar: &&Bar| tree.drivers[bar.driver] == Entrant::Player && bar.look == Look::Winner;
    let lines = bars(tree).iter().filter(own).map(|bar| ((bar.place.0 + 1, bar.place.1 / 2), bar.place.1 % 2 == 0)).collect::<Vec<_>>();
    lines.into_iter().filter(|((round, _), _)| *round < tree.length()).collect()
}

/// What the page does next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    /// The camera travels to this match.
    Move(Place),
    /// The arrows of this round fall into place, or only those of one match.
    Arrows(usize, Option<usize>),
    /// The bars of this round turn over, and their arrows follow.
    Flip(usize),
    /// The player's bar in the next round takes the player's colour.
    Highlight,
    /// The page waits for the player: Continue shows.
    Ready,
}

/// The run of the page.
#[derive(Clone, Debug, PartialEq)]
pub struct Tour {
    /// The player's matches: the one that is over and, after a win, the next.
    over: Place,
    next: Option<Place>,
    mate: Option<Place>,
    length: usize,
    /// The round the page plays.
    round: usize,
    time: f32,
    arrows: bool,
    moved: bool,
    flipped: bool,
    started: bool,
    highlighted: bool,
    ready: bool,
    at_mate: bool,
}

impl Tour {
    /// The page after the player's last match. None before the first match
    /// and after a won final, which has no tree page [V].
    pub fn new(tree: &Knockout) -> Option<Self> {
        let bars = bars(tree);
        let last = |who: Entrant| bars.iter().filter(|bar| tree.drivers[bar.driver] == who).map(|bar| bar.place).collect::<Vec<_>>();
        let own = last(Entrant::Player);
        let on = tree.rival().is_some();
        if tree.rounds.is_empty() || tree.order().is_some_and(|order| order[0] == Entrant::Player) {
            return None;
        }
        let over = if on { *own.get(own.len().checked_sub(2)?)? } else { *own.last()? };
        let round = if on { over.0 } else { over.0 + 1 };
        let played = on || round >= tree.length();
        Some(Self {
            over,
            next: own.last().copied().filter(|_| on),
            mate: last(Entrant::TeamMate).last().copied(),
            length: tree.length(),
            round,
            time: 0.,
            arrows: false,
            moved: played,
            flipped: played,
            started: !on,
            highlighted: !on,
            ready: false,
            at_mate: false,
        })
    }

    /// Where the camera stands when the page opens.
    pub fn opening(&self) -> Place {
        self.over
    }

    /// Whether the player goes on to another match.
    pub fn goes_on(&self) -> bool {
        self.next.is_some()
    }

    pub fn ready(&self) -> bool {
        self.ready
    }

    /// The rounds that lie face down when the page opens.
    pub fn hidden(&self) -> std::ops::Range<usize> {
        if self.goes_on() { self.length..self.length } else { self.round..self.length }
    }

    /// The arrows that are away when the page opens: as [`Act::Arrows`].
    pub fn away(&self) -> (usize, Option<usize>) {
        if self.goes_on() { (self.round, None) } else { (self.over.0, Some(self.over.1)) }
    }

    /// Lets `dt` seconds pass, in the order of 0x548A40.
    pub fn step(&mut self, dt: f32) -> Vec<Act> {
        let mut acts = Vec::new();
        if self.ready {
            return acts;
        }
        self.time += dt;
        if self.time > MOVE && !self.started {
            self.started = true;
            acts.extend(self.next.map(Act::Move));
        }
        if self.time > ARROWS && !self.arrows {
            self.arrows = true;
            let (round, only) = self.away();
            acts.push(Act::Arrows(round, only));
        }
        if self.time > FLIP && !self.flipped {
            acts.push(Act::Flip(self.round));
            self.flipped = true;
            self.round += 1;
            self.moved = self.round >= self.length;
            if !self.moved {
                self.time = 0.;
            }
        }
        if self.time > MOVE && !self.moved {
            acts.push(Act::Move((self.round, 0)));
            self.moved = true;
            self.flipped = false;
        }
        if self.time > FLIP && !self.highlighted {
            self.highlighted = true;
            acts.push(Act::Highlight);
        }
        if self.started && self.arrows && self.highlighted && self.moved && self.flipped {
            self.ready = true;
            acts.push(Act::Ready);
        }
        acts
    }

    /// Whether Find My Team Mate shows, and then whether it reads Find Me.
    pub fn finder(&self) -> Option<bool> {
        (self.ready && self.mate.is_some()).then_some(self.at_mate)
    }

    /// Find My Team Mate or Find Me: where the camera goes.
    pub fn find(&mut self) -> Option<Place> {
        self.finder()?;
        self.at_mate = !self.at_mate;
        if self.at_mate { self.mate } else { Some(self.next.unwrap_or(self.over)) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(n: i32, mate: Option<i32>) -> Knockout {
        let other = |driver| if Some(driver) == mate { Entrant::TeamMate } else { Entrant::Ai { driver, team: driver } };
        let drivers = std::iter::once(Entrant::Player).chain((1..n).map(other)).collect();
        Knockout::new(drivers, false, vec![(0..n).map(f64::from).collect(); n.ilog2() as usize]).unwrap()
    }

    /// The acts with the time they come at.
    fn run(tour: &mut Tour) -> Vec<(f32, Act)> {
        let (mut acts, mut time) = (Vec::new(), 0_f32);
        while !tour.ready() && time < 60. {
            time += 1. / 64.;
            acts.extend(tour.step(1. / 64.).into_iter().map(|act| ((time * 10.).floor() / 10., act)));
        }
        acts
    }

    #[test]
    fn after_a_win_the_page_moves_to_the_next_match() {
        let mut k = tree(8, None);
        assert_eq!(Tour::new(&k), None);
        for round in 0..2 {
            k.finish_round(true, [Some(9.), None]);
            let mut tour = Tour::new(&k).unwrap();
            assert!(tour.goes_on() && tour.hidden().is_empty());
            assert_eq!((tour.opening(), tour.away()), ((round, 0), (round, None)));
            assert_eq!(run(&mut tour), [
                (1., Act::Arrows(round, None)),
                (1.9, Act::Move((round + 1, 0))),
                (2.5, Act::Highlight),
                (2.5, Act::Ready),
            ]);
            assert_eq!((tour.finder(), tour.find()), (None, None));
        }
        k.finish_round(true, [None; 2]);
        assert_eq!(Tour::new(&k), None);
    }

    #[test]
    fn after_a_defeat_the_page_plays_the_other_rounds() {
        let mut k = tree(8, Some(5));
        k.finish_round(false, [None, Some(9.)]);
        let mut tour = Tour::new(&k).unwrap();
        assert_eq!((tour.goes_on(), tour.opening(), tour.hidden(), tour.away()), (false, (0, 0), 1..3, (0, Some(0))));
        assert_eq!(run(&mut tour), [
            (1., Act::Arrows(0, Some(0))),
            (1.9, Act::Move((1, 0))),
            (2.5, Act::Flip(1)),
            (4.4, Act::Move((2, 0))),
            (5., Act::Flip(2)),
            (5., Act::Ready),
        ]);
        // Driver 5 beat 4 and lost to 7.
        assert_eq!((tour.finder(), tour.find()), (Some(false), Some((1, 1))));
        assert_eq!((tour.finder(), tour.find()), (Some(true), Some((0, 0))));
        // A lost final has nothing left to play.
        let mut k = tree(4, None);
        k.finish_round(true, [None; 2]);
        k.finish_round(false, [None; 2]);
        let mut tour = Tour::new(&k).unwrap();
        assert_eq!((tour.opening(), run(&mut tour)), ((1, 0), vec![(1., Act::Arrows(1, Some(0))), (1., Act::Ready)]));
    }

    #[test]
    fn every_bar_has_its_own_place() {
        let mut k = tree(16, Some(6));
        k.finish_round(true, [Some(12.5), None]);
        let bars = bars(&k);
        assert_eq!(bars.len(), 16 + 8);
        for bar in &bars {
            assert_eq!(bars.iter().filter(|b| (b.place, b.side) == (bar.place, bar.side)).count(), 1);
            assert!(bar.place.1 < 8 >> bar.place.0);
        }
        let of = |driver, round| bars.iter().find(|b| (b.driver, b.place.0) == (driver, round)).unwrap();
        let look = |driver, round| (of(driver, round).look, of(driver, round).result);
        assert_eq!((look(0, 0), look(0, 1)), ((Look::Winner, Some(Some(12.5))), (Look::Player, None)));
        assert_eq!((look(1, 0), look(6, 0)), ((Look::Loser, Some(None)), (Look::Known, Some(Some(6.)))));
        assert_eq!((look(7, 0), look(7, 1)), ((Look::Winner, Some(Some(7.))), (Look::Known, None)));
        assert!(of(7, 0).arrow() && !of(6, 0).arrow() && !of(7, 1).arrow());
        // The player's match is the first in every round; only its line lights up.
        assert_eq!((of(0, 0).place, of(0, 1).place, way(&k)), ((0, 0), (1, 0), vec![((1, 0), true)]));
    }

    #[test]
    fn the_page_swaps_only_drivers_of_a_pair() {
        let swapped = (0..32).map(|seed| {
            let drivers = (0..8).map(|driver| if driver == 0 { Entrant::Player } else { Entrant::Ai { driver, team: 1 } }).collect();
            let k = Knockout::new(drivers, true, vec![vec![49. + f64::from(seed) / 7.; 8]; 3]).unwrap();
            let mask = mask(&k);
            let mut slots: Vec<usize> = (0..8).map(|d| slot(mask, d)).collect();
            assert!(slots.iter().enumerate().all(|(d, s)| d / 2 == s / 2));
            let first = slots[0];
            slots.sort_unstable();
            assert_eq!(slots, (0..8).collect::<Vec<_>>());
            first
        });
        // Both orders come up.
        assert!((4..=28).contains(&swapped.sum::<usize>()));
    }
}
