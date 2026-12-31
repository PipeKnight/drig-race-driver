//! The knockout of a career Drift GP or touge: the event's drivers meet in
//! pairs, the winner of a pair goes on, and the last pair is the final.
//!
//! Original [D, vtable 0xCE93F0]: a list of rounds (0xCEA128), each a list of
//! matches. The first round takes the career field in its order, two by two
//! (0x672240); the next one takes the winners in the order of their matches
//! (0x672590, 0x671950). No pair is drawn. The player heads the field
//! (0x649E90), so they always drive in the first match. The pairs without the
//! player are decided by the virtual race (0x66B410).
pub mod page;

use super::rules::Entrant;
use crate::virtual_race::{VirtualRace, difficulty, seconds};

/// The `competition_format.id` of the knockouts: Drift GP, Pro Touge and
/// Midnight Touge (3, 5 and 6 in the code, which counts from 0) [D 0x4EF3B0].
pub fn is_knockout(format: i32) -> bool {
    matches!(format, 4 | 6 | 7)
}

/// One pair of a round: places in the field, their results and who won.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Match {
    pub drivers: [usize; 2],
    /// Points of a Drift GP, seconds of a touge; none without a result.
    pub results: [Option<f64>; 2],
    /// 0 or 1: the side of `drivers` that went on.
    pub winner: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Knockout {
    drivers: Vec<Entrant>,
    /// Results are times, the smaller one wins; else points.
    time: bool,
    /// The result of driver `d` in round `r` if they meet another computer
    /// driver there. AUTHORED: drawn when the event starts and saved with it,
    /// so that the loading pages and the payout see the same tree; the
    /// original draws at the end of a round.
    drawn: Vec<Vec<f64>>,
    /// The rounds that are over.
    rounds: Vec<Vec<Match>>,
}

/// Draws the results of [`Knockout`]: one for each driver and round from the
/// virtual race of the event's `base_result_list`. A Pro Touge match has two
/// legs, the other formats one [D 0x66B410, 0x661720].
pub fn draw(format: i32, base_results: &[i64], (rank, star): (usize, usize), performance: &[f32], seed: u32) -> Vec<Vec<f64>> {
    let difficulty = difficulty(rank, star);
    let mut race = VirtualRace::career(base_results, difficulty, seed);
    let mut one = |performance: f32| match format {
        4 => seconds(race.result(performance)),
        6 => race.time(performance, difficulty) + race.time(performance, difficulty),
        _ => race.time(performance, difficulty),
    };
    let rounds = performance.len().max(1).ilog2();
    (0..rounds).map(|_| performance.iter().map(|&p| one(p)).collect()).collect()
}

impl Knockout {
    /// The knockout of `drivers`, the event's field with the player first,
    /// and the results drawn for them ([`draw`]). None unless they fill a
    /// tree of 2, 4, 8 or 16 (0x62B400); the shipped events have 8 or 16.
    pub fn new(drivers: Vec<Entrant>, time: bool, drawn: Vec<Vec<f64>>) -> Option<Self> {
        let whole = matches!(drivers.len(), 2 | 4 | 8 | 16) && drivers[0] == Entrant::Player;
        let tree = Self { drivers, time, drawn, rounds: Vec::new() };
        let row = |row: &Vec<f64>| row.len() == tree.drivers.len() && row.iter().all(|v| v.is_finite());
        (whole && tree.drawn.len() == tree.length() && tree.drawn.iter().all(row)).then_some(tree)
    }

    pub fn drivers(&self) -> &[Entrant] {
        &self.drivers
    }

    /// Whether results are times.
    pub fn time(&self) -> bool {
        self.time
    }

    pub fn drawn(&self) -> &[Vec<f64>] {
        &self.drawn
    }

    pub fn rounds(&self) -> &[Vec<Match>] {
        &self.rounds
    }

    /// How many rounds there are up to the final (0x4EC4C0: 3 for 8 drivers,
    /// 4 for 16).
    pub fn length(&self) -> usize {
        self.drivers.len().ilog2() as usize
    }

    /// The pairs of the next round; none after the final.
    pub fn pairs(&self) -> Vec<[usize; 2]> {
        let left: Vec<usize> = match self.rounds.last() {
            None => (0..self.drivers.len()).collect(),
            Some(round) => round.iter().map(|m| m.drivers[m.winner]).collect(),
        };
        left.as_chunks::<2>().0.to_vec()
    }

    /// Whom the player meets in the next round, as a place in the field.
    /// None once they are out or have won the final.
    pub fn rival(&self) -> Option<usize> {
        let [first, second] = *self.pairs().first()?;
        (self.drivers[first] == Entrant::Player).then_some(second)
    }

    /// Everyone the player meets if they go on winning, the next match's rival
    /// first. The other matches are drawn already, so this is known.
    pub fn rivals_ahead(&self) -> Vec<usize> {
        let mut tree = self.clone();
        std::iter::from_fn(|| {
            let rival = tree.rival()?;
            tree.finish_round(true, [None; 2]);
            Some(rival)
        })
        .collect()
    }

    /// Ends the player's match, and with it the round: whether they won, and
    /// their result and the rival's. The other matches get the drawn results;
    /// an equal one keeps the first of the pair [I]. After a defeat all later
    /// rounds are decided too [V: the page plays on to the final].
    pub fn finish_round(&mut self, won: bool, results: [Option<f64>; 2]) {
        let mut player = self.rival().map(|_| Match { drivers: [0; 2], results, winner: usize::from(!won) });
        while player.is_some() || (self.rival().is_none() && self.rounds.len() < self.length()) {
            let drawn = &self.drawn[self.rounds.len()];
            let round = self.pairs().into_iter().map(|drivers| {
                if let Some(own) = player.take() {
                    return Match { drivers, ..own };
                }
                let [a, b] = drivers.map(|d| drawn[d]);
                let second = if self.time { b < a } else { b > a };
                Match { drivers, results: [Some(a), Some(b)], winner: usize::from(second) }
            });
            let round = round.collect();
            self.rounds.push(round);
        }
    }

    /// The final order (0x673630) [D]: the winner of the final, then the
    /// losers from the final back to the first round, each round from its
    /// last match to its first (0x661E90). None before the final is over.
    pub fn order(&self) -> Option<Vec<Entrant>> {
        let last = self.rounds.last().filter(|_| self.rounds.len() == self.length())?.first()?;
        let losers = self.rounds.iter().rev().flat_map(|round| round.iter().rev()).map(|m| m.drivers[1 - m.winner]);
        Some(std::iter::once(last.drivers[last.winner]).chain(losers).map(|d| self.drivers[d]).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tree in which a higher driver number has the higher result.
    fn tree(n: i32, time: bool) -> Option<Knockout> {
        let drivers = std::iter::once(Entrant::Player).chain((1..n).map(|driver| Entrant::Ai { driver, team: driver })).collect();
        let rounds = n.max(1).ilog2() as usize;
        Knockout::new(drivers, time, vec![(0..n).map(f64::from).collect(); rounds])
    }
    fn ids(order: &[Entrant]) -> Vec<i32> {
        order.iter().map(|e| if let Entrant::Ai { driver, .. } = e { *driver } else { 0 }).collect()
    }

    #[test]
    fn the_player_meets_the_winners_of_the_neighbouring_matches() {
        let mut k = tree(8, false).unwrap();
        assert_eq!((k.length(), k.pairs()), (3, vec![[0, 1], [2, 3], [4, 5], [6, 7]]));
        assert_eq!(k.rivals_ahead(), [1, 3, 7]);
        let mut rivals = Vec::new();
        while let Some(rival) = k.rival() {
            assert_eq!(k.order(), None);
            rivals.push(rival);
            k.finish_round(true, [Some(9.), None]);
        }
        assert_eq!(rivals, [1, 3, 7]);
        assert!(k.rivals_ahead().is_empty());
        assert_eq!(ids(&k.order().unwrap()), [0, 7, 5, 3, 6, 4, 2, 1]);
        assert_eq!(tree(16, false).unwrap().length(), 4);
    }

    #[test]
    fn a_defeat_gives_the_last_place_of_its_round() {
        for (lost_in, place) in [(0, 7), (1, 3), (2, 1)] {
            let mut k = tree(8, false).unwrap();
            for round in 0..=lost_in {
                assert_eq!((k.rounds().len(), k.order()), (round, None));
                k.finish_round(round < lost_in, [None, Some(1.)]);
            }
            assert_eq!((k.rival(), k.rounds().len()), (None, 3));
            let order = k.order().unwrap();
            assert_eq!((order.len(), order.iter().position(|e| *e == Entrant::Player)), (8, Some(place)));
            // Nothing is left to end.
            let before = k.clone();
            k.finish_round(true, [None; 2]);
            assert_eq!(k, before);
        }
    }

    #[test]
    fn the_smaller_time_wins_a_touge() {
        let mut k = tree(8, true).unwrap();
        k.finish_round(true, [Some(80.), Some(81.)]);
        assert_eq!(k.pairs(), [[0, 2], [4, 6]]);
    }

    #[test]
    fn only_whole_trees_and_the_three_formats() {
        assert!(tree(12, false).is_none() && tree(1, false).is_none());
        let short = Knockout::new(vec![Entrant::Player, Entrant::TeamMate], false, vec![vec![1.]]);
        assert!(short.is_none());
        assert_eq!((1..=9).filter(|f| is_knockout(*f)).collect::<Vec<_>>(), [4, 6, 7]);
    }

    #[test]
    fn a_pro_touge_match_has_the_times_of_two_legs() {
        let skills = [1., 0.5, 0., 0.3, 0.7, 0.2, 0.9, 0.1];
        let draw = |format| draw(format, &[49, 0, 0, 0], (1, 1), &skills, 3);
        for (format, legs) in [(6, 2.), (7, 1.)] {
            let drawn = draw(format);
            assert_eq!((drawn.len(), drawn[0].len()), (3, 8));
            assert!(drawn.iter().flatten().all(|t| (49. * legs..=49. * 1.65 * legs).contains(t)), "{drawn:?}");
        }
        assert_eq!(draw(6), draw(6));
    }
}
