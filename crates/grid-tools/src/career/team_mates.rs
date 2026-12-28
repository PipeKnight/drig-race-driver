//! The search of the Team Mate page (`ScreenTeamMates`, docs/CAREER_SCREEN.md
//! "Team mate and sponsors") and the five values of its chart.

use super::data::{Catalogue, Hireable, Region};
use super::state::Career;

/// How many drivers a search shows (`team_mate_item_0` to `_2`) [D].
pub const RESULTS: usize = 3;
/// The shares of the winnings to choose from: up to 10, 20, .. 80 percent
/// [D `system/states.bin`].
pub const SHARES: usize = 8;
/// The limits of a search: 0 to 10,000,000 and 0 to 100 percent [D 0x62BAF0].
const MOST_FEE: i64 = 10_000_000;
const MOST_SHARE: i32 = 100;
/// How far each step of a search without a result widens it [D 0x67F140].
const FEE_STEP: i64 = 5000;
const SHARE_STEP: i32 = 5;

/// What a team mate is looked for by; `None` takes any.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Search {
    /// Which `team_mate_fee_range`.
    pub fee: Option<usize>,
    pub region: Option<Region>,
    /// Which share of the winnings, 0 to [`SHARES`] - 1.
    pub share: Option<usize>,
}

/// The shares in percent of choice `i`: 0 to 10, 11 to 20, .. [D 0x4D3190].
pub fn share_range(i: usize) -> (i32, i32) {
    let from = i as i32 * 10;
    (from + i32::from(from > 0), from + 10)
}

impl Career {
    /// The drivers a search shows [D 0x551270, 0x4E6F40, 0x6630D0]: the first
    /// three of the pool, in the pool's order, that the filters (0x638A60)
    /// let through. Without one the filters widen step by step, and at their
    /// widest the region is dropped too.
    pub fn team_mate_search<'a>(&self, catalogue: &'a Catalogue, search: &Search) -> Vec<&'a Hireable> {
        let pool: Vec<&Hireable> = self
            .team_mate_pool
            .iter()
            .filter_map(|id| catalogue.hireable.iter().find(|h| h.driver_id == *id))
            .collect();
        let mut fee = search.fee.and_then(|i| catalogue.fee_ranges.get(i)).copied().unwrap_or((0, MOST_FEE));
        let mut share = search.share.map_or((0, MOST_SHARE), share_range);
        let mut region = search.region.map(Region::id);
        loop {
            let found: Vec<&Hireable> = pool
                .iter()
                .filter(|h| (fee.0..=fee.1).contains(&h.signing_fee))
                .filter(|h| (share.0..=share.1).contains(&h.winnings_percentage))
                .filter(|h| region.is_none_or(|r| r == h.region_id))
                .take(RESULTS)
                .copied()
                .collect();
            if !found.is_empty() {
                return found;
            }
            if (fee, share) == ((0, MOST_FEE), (0, MOST_SHARE)) {
                if region.take().is_none() {
                    return found;
                }
                continue;
            }
            fee = ((fee.0 - FEE_STEP).max(0), (fee.1 + FEE_STEP).min(MOST_FEE));
            share = ((share.0 - SHARE_STEP).max(0), (share.1 + SHARE_STEP).min(MOST_SHARE));
        }
    }
}

/// A driver as the page's chart shows him, each 0 to 100 (0x641FB0) [D].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Chart {
    pub aggression: i32,
    pub awareness: i32,
    pub reactions: i32,
    pub skill: i32,
    pub consistency: i32,
}

/// The parts of an `ai_driver` row the chart is made of.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Temper {
    pub aggression: f32,
    pub speed_in: f32,
    pub speed_out: f32,
    pub reaction: f32,
    pub variance: f32,
    pub mistakes: f32,
}

impl Chart {
    /// The original adds a random -5 to 5 to each value when the profile's
    /// drivers are made. AUTHORED: here it depends on the driver alone, so
    /// that it stays the same without a place in the save. Which value a
    /// slice shows is read off one picture of the original [I].
    pub fn new(driver_id: i32, skill: f32, temper: &Temper) -> Self {
        let mut random = crate::series::Mt::new(driver_id as u32);
        let mut value = |share: f32| {
            let value = (share * 100.) as i32;
            // From -5 or what is left to 0, to 5 or what is left to 100.
            let (from, to) = ((-value).max(-5), (100 - value).min(5));
            value + from + random.range(0, (to - from + 1) as u32) as i32
        };
        Self {
            aggression: value(temper.aggression),
            reactions: value((temper.speed_in + temper.speed_out) / 2.),
            awareness: value((temper.reaction + temper.variance) / 2.),
            consistency: value(temper.mistakes),
            skill: value(skill),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_share_is_ten_percent_wide() {
        assert_eq!([share_range(0), share_range(1), share_range(7)], [(0, 10), (11, 20), (71, 80)]);
    }

    /// The pool's order counts, three are shown, and a search widens until it
    /// finds somebody.
    #[test]
    fn a_search_shows_the_pools_first_three_and_widens() {
        let hireable = [(1, 40_000, 20, 2), (2, 5000, 5, 1), (3, 6000, 10, 1), (4, 7000, 10, 1), (5, 8000, 10, 1)]
            .map(|(driver_id, signing_fee, winnings_percentage, region_id)| Hireable {
                driver_id,
                first_name: String::new(),
                surname: String::new(),
                rank_id: 1,
                region_id,
                signing_fee,
                winnings_percentage,
                skill: 0.5,
                team_id: 0,
            })
            .to_vec();
        let cat = Catalogue { hireable, fee_ranges: vec![(0, 10_000), (10_000, 50_000)], ..Default::default() };
        let mut career = Career::new();
        career.team_mate_pool = vec![5, 4, 3, 2, 1];
        let ids = |career: &Career, search: Search| -> Vec<i32> {
            career.team_mate_search(&cat, &search).iter().map(|h| h.driver_id).collect()
        };
        assert_eq!(ids(&career, Search::default()), [5, 4, 3]);
        let europe = Region::from_id(1).unwrap();
        let narrow = Search { fee: Some(0), region: Some(europe), share: Some(0) };
        assert_eq!(ids(&career, narrow), [5, 4, 3]);
        // Nobody of that region takes 41 to 50 percent: it widens until the
        // drivers with 10 percent are in.
        assert_eq!(ids(&career, Search { share: Some(4), ..narrow }), [5, 4, 3]);
        // A region without drivers is dropped at the end.
        let japan = Search { region: Region::from_id(3).ok(), ..Search::default() };
        assert_eq!(ids(&career, japan), [5, 4, 3]);
        career.team_mate_pool.clear();
        assert!(ids(&career, japan).is_empty());
    }

    #[test]
    fn a_chart_stays_within_five_of_its_values() {
        // Howie Stepperman's row: in the original's picture aggression and
        // reactions are full, consistency is almost nothing.
        let temper = Temper { aggression: 1., speed_in: 1., speed_out: 1., reaction: 0., variance: 0.5, mistakes: 0. };
        for driver in 0..200 {
            let c = Chart::new(driver, 0.2, &temper);
            assert!((95..=100).contains(&c.aggression) && (95..=100).contains(&c.reactions));
            assert!((20..=30).contains(&c.awareness) && (0..=5).contains(&c.consistency) && (15..=25).contains(&c.skill));
            assert_eq!(c, Chart::new(driver, 0.2, &temper));
        }
    }
}
