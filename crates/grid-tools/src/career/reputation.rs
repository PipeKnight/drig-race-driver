//! The count on the reputation page after an event
//! (`ScreenReputationReward` of the original, docs/CAREER_RESEARCH.md §17):
//! the points run from the big number into the region and the total, slowly
//! once a licence is a few points away, and stop where the licence is won.
//! Drawn by grid-app `career_reputation`.
use super::data::{Catalogue, Region};
use super::state::Career;

/// `initial_pause` of the page (states.bin) [D].
pub const INITIAL_PAUSE: f32 = 0.5;
/// `jitter_start_fraction`: the bar trembles from this share of the limit [D].
pub const JITTER_START: f32 = 0.95;
/// `min_time_step` [D].
const MIN_STEP: f32 = 0.001;
/// Time runs a tenth as fast while a bar bursts (0x537740) [D].
pub const BURST_SPEED: f32 = 0.1;

/// Whether a region has licences of its own (0x4CAF50): the events of the
/// others count for the total alone, without a slow count [D].
pub fn has_licences(region: Region) -> bool {
    matches!(region, Region::Europe | Region::UnitedStates | Region::Japan)
}

/// The next licence and what is left to it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Licence {
    pub region: Region,
    /// 1 (pro) to 3 (International, won with the total).
    pub rank: usize,
    pub limit: i64,
}

impl Licence {
    /// `pro_`, `expert_slow_start_fraction` and `intl_start_fraction` [D].
    fn slow_start(self) -> f32 {
        match self.rank {
            1 => 0.954,
            2 => 0.98,
            _ => 0.994,
        }
    }

    /// The guide's line for the licence, a message of `eventSpeech.bin` (0x5209B0) [D].
    pub fn line(self) -> &'static str {
        match (self.rank, self.region) {
            (1, Region::Europe) => "New_licence_euro_b",
            (2, Region::Europe) => "New_licence_euro_a",
            (1, Region::UnitedStates) => "New_licence_arl_pro",
            (2, Region::UnitedStates) => "New_licence_arl_national",
            (1, _) => "New_licence_super_two",
            (2, _) => "New_licence_super_one",
            _ => "New_licence_international",
        }
    }
}

/// What an event's reputation does to the player's.
#[derive(Clone, Debug, PartialEq)]
pub struct Gain {
    pub points: i64,
    pub region: Region,
    /// The five regions' reputation before.
    pub before: [i64; 5],
    /// The licence the points win.
    pub won: Option<Licence>,
    /// The licence in reach, won or not.
    pub next: Option<Licence>,
    /// The regions' ranks after the points, 0 (rookie) to 3 (International).
    pub ranks: [usize; 5],
    /// The reputation each rank asks for.
    pub limits: [i64; 4],
}

impl Gain {
    /// The gain between two states of the career: `points` for `region`.
    /// `None` without points.
    pub fn new(catalogue: &Catalogue, before: &Career, after: &Career, region: Region, points: i64) -> Option<Self> {
        if points <= 0 {
            return None;
        }
        let limit = |rank: usize| catalogue.ranks.get(rank).map(|r| r.reputation_to_unlock);
        let licence = |rank: usize| {
            let region = if rank == 3 { Region::International } else { region };
            limit(rank).map(|limit| Licence { region, rank, limit })
        };
        let (from, to) = (before.rank(catalogue, region), after.rank(catalogue, region));
        // A region's own licence counts up in its bar, the International one
        // in the total [D 0x520BB0]. Two at once show the higher one.
        let won = (to > from).then(|| licence(to)).flatten();
        let next = won.or_else(|| (from < 3 && has_licences(region)).then(|| licence(from + 1)).flatten());
        let ranks = Region::ALL.map(|region| after.rank(catalogue, region));
        let limits = std::array::from_fn(|rank| limit(rank).unwrap_or(0));
        Some(Self { points, region, before: before.reputation, won, next, ranks, limits })
    }

    pub fn total_before(&self) -> i64 {
        self.before.iter().sum()
    }

    /// What `licence` counts, after `added` points.
    fn toward(&self, licence: Licence, added: i64) -> i64 {
        let start = if licence.rank == 3 { self.total_before() } else { self.before[self.region as usize] };
        start + added
    }

    /// Whether the licence boxes show the International one (+0x24A of the
    /// page): once a region's rank is International [D 0x538950].
    pub fn international(&self) -> bool {
        self.ranks.contains(&3)
    }

    /// Whether the box of `region`'s licence `rank` shows its card from the
    /// start: the new one is still to come (0x5303E0) [D].
    pub fn has_card(&self, region: Region, rank: usize) -> bool {
        let new = self.won.is_some_and(|won| won.region == region && won.rank == rank);
        let have = if region == Region::International { self.international() } else { self.ranks[region as usize] >= rank };
        have && !new
    }

    /// How full the box of `region`'s licence `rank` is after the points, 0
    /// to 1. Only the licence after the region's rank fills, and the
    /// International one with the total (0x521460) [D].
    pub fn filled(&self, region: Region, rank: usize) -> f32 {
        let (reached, from) = if rank == 3 {
            (self.total_before() + self.points, 0)
        } else if rank == self.ranks[region as usize] + 1 {
            let added = if region == self.region { self.points } else { 0 };
            (self.before[region as usize] + added, if rank == 2 { self.limits[1] } else { 0 })
        } else {
            return 0.;
        };
        let whole = self.limits[rank] - from;
        if whole <= 0 { 0. } else { ((reached - from) as f32 / whole as f32).clamp(0., 1.) }
    }

    /// The points up to the licence won, where its bar bursts.
    pub fn burst(&self) -> Option<i64> {
        self.won.map(|l| (l.limit - self.toward(l, 0)).clamp(0, self.points))
    }

    /// How much of the last stretch to the licence is left after `added`
    /// points, 1 to 0, while its bar trembles (0x520BB0) [D].
    pub fn tremble(&self, added: i64) -> Option<f32> {
        let licence = self.next.filter(|l| l.limit > 0)?;
        let share = self.toward(licence, added) as f32 / licence.limit as f32;
        (JITTER_START < share && share < 1.).then(|| (1. - share) / (1. - JITTER_START))
    }

    /// The length of the count: `reputation_sphere_fast_`, `_med_`,
    /// `_slow_empty` (0x520710) [D].
    pub fn seconds(&self) -> f32 {
        match self.points {
            ..1_000 => 2.5,
            1_000..10_000 => 3.5,
            _ => 4.5,
        }
    }
}

/// The running count.
#[derive(Clone, Debug)]
pub struct Count {
    gain: Gain,
    ran: f32,
    /// How fast the page's time runs, 1 to nearly 0.
    speed: f32,
    slow: bool,
    /// The licence's bar has burst; the rest runs on.
    burst: bool,
}

impl Count {
    pub fn new(gain: Gain) -> Self {
        Self { gain, ran: 0., speed: 1., slow: false, burst: false }
    }

    pub fn gain(&self) -> &Gain {
        &self.gain
    }

    fn stop(&self) -> i64 {
        self.gain.burst().filter(|_| !self.burst).unwrap_or(self.gain.points)
    }

    /// The points counted so far.
    pub fn added(&self) -> i64 {
        (self.ran as i64).min(self.stop())
    }

    /// The share of the count that has run.
    pub fn share(&self) -> f32 {
        self.added() as f32 / self.gain.points as f32
    }

    /// Whether the count waits for the licence's bar to burst.
    pub fn at_licence(&self) -> bool {
        !self.burst && self.gain.burst().is_some_and(|at| self.added() >= at)
    }

    pub fn done(&self) -> bool {
        !self.at_licence() && self.added() >= self.gain.points
    }

    pub fn speed(&self) -> f32 {
        self.speed
    }

    /// Whether the count crawls towards a licence.
    pub fn slow(&self) -> bool {
        self.slow
    }

    /// Runs the count on by `dt` seconds of the player's time.
    ///
    /// Slow motion (0x520BB0) [D]: only towards a licence that is won, above
    /// its share of the limit, and once the factor what-is-left / (1 - share)
    /// is below a hundred steps; never slower than the least step, which is
    /// longer for few points (0x508C00).
    pub fn step(&mut self, dt: f32) {
        if self.done() || self.at_licence() {
            return;
        }
        self.ran = (self.ran + self.gain.points as f32 / self.gain.seconds() * dt * self.speed).min(self.stop() as f32);
        let slow = self.gain.won.filter(|l| l.limit > 0 && !self.burst && has_licences(self.gain.region));
        let Some(licence) = slow else { return };
        let least = MIN_STEP
            * match self.gain.points {
                ..1_000 => 400.,
                1_000..10_000 => 80.,
                _ => 1.,
            };
        let left = 1. - self.gain.toward(licence, self.added()) as f32 / licence.limit as f32;
        let factor = left / (1. - licence.slow_start());
        if self.slow || factor < MIN_STEP * 100. {
            self.slow = true;
            self.speed = factor.max(least).min(1.);
        }
    }

    /// The bar has burst: the rest counts on at full speed (0x521630) [D].
    pub fn resume(&mut self) {
        (self.burst, self.slow, self.speed) = (true, false, 1.);
    }

    /// The player does not wait: the rest at once. Not before a licence.
    pub fn skip(&mut self) {
        if self.gain.won.is_none() {
            self.ran = self.gain.points as f32;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gain(points: i64, before: [i64; 5], won: Option<Licence>) -> Gain {
        Gain { points, region: Region::Europe, before, won, next: won, ranks: [0; 5], limits: [0, 80_000, 250_000, 1_000_000] }
    }
    const PRO: Licence = Licence { region: Region::Europe, rank: 1, limit: 80_000 };

    /// Europe's Pro licence as the original counted it (recorded 27 December
    /// 2026): 18,000 points from 79,500, what was left at each moment.
    #[test]
    fn the_count_crawls_to_a_licence_as_recorded() {
        let mut europe = [0; 5];
        europe[Region::Europe as usize] = 79_500;
        let mut count = Count::new(gain(18_000, europe, Some(PRO)));
        assert_eq!(count.gain().burst(), Some(500));
        // Seconds since the picture's clock started, the count at 0.99.
        let recorded = [(1., 441), (2.515, 62), (3., 38), (3.5, 23), (4., 14), (4.5, 9), (5., 5), (5.5, 3), (6., 2)];
        let (mut t, dt) = (0.99f32, 1. / 60.);
        for (at, left) in recorded {
            while t < at {
                count.step(dt);
                t += dt;
            }
            let now = 500 - count.added();
            assert!((now - left).abs() <= 11, "{left} left at {at}: {now}");
        }
        while !count.at_licence() {
            count.step(dt);
            t += dt;
        }
        assert!((5.5..6.5).contains(&t), "{t}");
        // The number stays while the bar bursts, and cannot be skipped.
        count.step(1.);
        count.skip();
        assert_eq!((count.added(), count.done()), (500, false));
        // Then the rest, at full speed.
        count.resume();
        let mut rest = 0f32;
        while !count.done() {
            count.step(dt);
            rest += dt;
        }
        assert_eq!(count.added(), 18_000);
        assert!((rest - 4.375).abs() < 0.05, "{rest}");
    }

    #[test]
    fn a_count_without_a_licence_runs_evenly_and_can_be_skipped() {
        for (points, seconds) in [(225, 2.5), (5_000, 3.5), (18_000, 4.5)] {
            let mut count = Count::new(gain(points, [0; 5], None));
            let mut t = 0f32;
            while !count.done() {
                count.step(1. / 64.);
                t += 1. / 64.;
                assert_eq!(count.speed(), 1.);
            }
            assert!((t - seconds).abs() < 0.05, "{points}: {t}");
            let mut count = Count::new(gain(points, [0; 5], None));
            count.step(0.5);
            count.skip();
            assert_eq!(count.added(), points);
        }
    }

    /// Few points never crawl: the least step is 0.4 of the full speed.
    #[test]
    fn few_points_reach_a_licence_quickly() {
        let mut europe = [0; 5];
        europe[Region::Europe as usize] = 79_900;
        let mut count = Count::new(gain(225, europe, Some(PRO)));
        let mut t = 0f32;
        while !count.at_licence() {
            count.step(1. / 64.);
            t += 1. / 64.;
            assert!(count.speed() >= 0.4 && t < 4.);
        }
        assert!(count.slow());
    }

    /// The boxes after Europe's Pro licence, as in the recording of 29
    /// December 2026 (14,400 points from 79,500).
    #[test]
    fn the_new_card_is_still_to_come() {
        let mut europe = [0; 5];
        europe[Region::Europe as usize] = 79_500;
        let mut gain = gain(14_400, europe, Some(PRO));
        gain.ranks[Region::Europe as usize] = 1;
        let cards = |region| [0, 1, 2].map(|rank| gain.has_card(region, rank));
        assert_eq!(cards(Region::Europe), [true, false, false]);
        assert_eq!(cards(Region::Japan), [true, false, false]);
        assert!(!gain.international() && !gain.has_card(Region::International, 3));
        assert!((gain.filled(Region::Europe, 2) - 13_900. / 170_000.).abs() < 1e-6);
        assert_eq!((gain.filled(Region::Europe, 1), gain.filled(Region::Japan, 1)), (0., 0.));
        assert!((gain.filled(Region::International, 3) - 0.0939).abs() < 1e-6);
        // The next event finds the card in its box.
        gain.won = None;
        assert!(gain.has_card(Region::Europe, 1));
    }

    #[test]
    fn a_bar_trembles_on_the_last_stretch_only() {
        let mut europe = [0; 5];
        europe[Region::Europe as usize] = 75_000;
        let gain = gain(18_000, europe, Some(PRO));
        assert_eq!(gain.tremble(0), None);
        assert!(gain.tremble(2_000).is_some_and(|left| (left - 0.75).abs() < 1e-3));
        assert!(gain.tremble(4_999).is_some_and(|left| left < 0.001));
        assert_eq!(gain.tremble(5_000), None);
    }
}
