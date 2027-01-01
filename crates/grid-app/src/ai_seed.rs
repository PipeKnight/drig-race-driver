//! The per-race seed of the opponents' AI drivers (docs/START_FORMATION.md §4).
//!
//! [D] Each original AI driver (ctor 0x79EA20) seeds its own Mersenne Twister
//! from the timer (0xA6BBF0 × 10000), and that stream feeds the start-line
//! reaction draws (0x78A8F0, 0x78A740) and the driver's later behaviour
//! draws, so the reactions differ from race to race. Owner decision
//! (2026-12-12): keep that variation, but not the timer seed (F320, no
//! hardware-dependent behaviour). Every race and every Restart Race draw a
//! fresh base; opponent `i` (0-based, the player excluded) gets
//! `base + i + 1`, and the race manager (conveyor cars, scripted mistakes;
//! its generator is seeded from the clock too, 0x7785E0) gets the base
//! itself. The base is logged (`ai_seed base=0x... source=...`), and
//! `[diagnostics] ai_seed` (`GRID_AI_SEED`) fixes it for re-simulations.
//! Scripted runs (`--drive-ticks`) keep the fixed base [`PINNED`] unless the
//! override says otherwise, so captures, smoke steps and checks stay
//! reproducible; grid-tools (soak, grid-opponent-race and its identity
//! digests) seeds its own drivers with the same fixed base.

use std::hash::{BuildHasher, Hasher};

/// The fixed base of scripted runs, tests and the grid-tools drivers.
pub(crate) const PINNED: u32 = 0x5eed;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Source {
    /// A scripted run without an override: [`PINNED`].
    Pinned,
    /// `[diagnostics] ai_seed` / `GRID_AI_SEED`.
    Override,
    /// A fresh base for this race (and again at every restart).
    Race,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RaceSeed {
    pub(crate) base: u32,
    pub(crate) source: Source,
}

impl RaceSeed {
    /// The base for a new race: the override, else [`PINNED`] in a scripted
    /// run, else `fresh()`.
    pub(crate) fn choose(override_base: Option<u32>, scripted: bool, fresh: impl FnOnce() -> u32) -> Self {
        match (override_base, scripted) {
            (Some(base), _) => Self { base, source: Source::Override },
            (None, true) => Self::pinned(),
            (None, false) => Self { base: fresh(), source: Source::Race },
        }
    }

    pub(crate) fn pinned() -> Self {
        Self { base: PINNED, source: Source::Pinned }
    }

    /// The seed of the civilian traffic, apart from every driver's.
    pub(crate) fn traffic(self) -> u32 {
        self.base ^ 0x7452_4146
    }

    /// The base after Restart Race: a fixed base stays, a race base is drawn
    /// anew (a restart is a new start, as a new race is in the original).
    pub(crate) fn restarted(self, fresh: impl FnOnce() -> u32) -> Self {
        match self.source {
            Source::Race => Self { base: fresh(), source: Source::Race },
            Source::Pinned | Source::Override => self,
        }
    }

    /// The base after the `n`-th scripted wreck restart (diagnostics
    /// `wreck_restart`, row 414): a fixed base moves to the next of a fixed
    /// sequence, so the restarted race differs from the wrecked one and the
    /// run stays reproducible; a race base is drawn anew as on any restart.
    pub(crate) fn after_wreck(self, n: u32) -> Self {
        match self.source {
            Source::Race => self,
            Source::Pinned | Source::Override => {
                // A 32-bit finaliser (MurmurHash3 fmix32) of the base and the
                // restart number.
                let mut x = self.base ^ n.wrapping_mul(0x9e37_79b9);
                x = (x ^ (x >> 16)).wrapping_mul(0x85eb_ca6b);
                x = (x ^ (x >> 13)).wrapping_mul(0xc2b2_ae35);
                Self { base: x ^ (x >> 16), source: self.source }
            }
        }
    }

    /// The seed of opponent `i` (0-based; the player's slot is not counted).
    pub(crate) fn driver(self, i: usize) -> u32 {
        self.base.wrapping_add(i as u32).wrapping_add(1)
    }

    pub(crate) fn source_name(self) -> &'static str {
        match self.source {
            Source::Pinned => "pinned",
            Source::Override => "override",
            Source::Race => "race",
        }
    }

    pub(crate) fn log(self, event: &str) {
        log_line!("ai_seed base={:#x} source={} event={event}", self.base, self.source_name());
    }
}

/// The seed of the cars and the grid (`car_load::series_seed`) in a run that
/// must repeat: the one the settings name, else the base of the drivers where
/// that is fixed. `None`, in every other race, leaves it to the clock. Without
/// this two scripted runs lined up different cars: the same drivers' seeds,
/// another race.
pub(crate) fn field(named: Option<u32>, override_base: Option<u32>, scripted: bool) -> Option<u32> {
    named.or(override_base).or(scripted.then_some(PINNED))
}

/// A fresh base: the clock mixed with the process's random hash keys and a
/// counter, so two races in one second still differ.
pub(crate) fn fresh() -> u32 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos() as u64);
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u64(nanos);
    h.write_u64(COUNT.fetch_add(1, Ordering::Relaxed));
    let x = h.finish();
    (x ^ (x >> 32)) as u32
}

/// `0x5eed` or `24301`.
pub(crate) fn parse(value: &str) -> Option<u32> {
    let value = value.trim();
    match value.strip_prefix("0x").or_else(|| value.strip_prefix("0X")) {
        Some(hex) => u32::from_str_radix(hex, 16).ok(),
        None => value.parse().ok(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scripted_runs_pin_the_base_and_an_override_wins() {
        let never = || -> u32 { panic!("no fresh draw expected") };
        assert_eq!(RaceSeed::choose(None, true, never), RaceSeed::pinned());
        let o = RaceSeed::choose(Some(7), true, never);
        assert_eq!((o.base, o.source), (7, Source::Override));
        assert_eq!(RaceSeed::choose(Some(7), false, never), o);
        let r = RaceSeed::choose(None, false, || 42);
        assert_eq!((r.base, r.source), (42, Source::Race));
    }

    #[test]
    fn a_run_with_fixed_drivers_has_a_fixed_field() {
        assert_eq!(field(None, None, true), Some(PINNED));
        assert_eq!(field(None, Some(7), true), Some(7));
        assert_eq!(field(None, Some(7), false), Some(7));
        assert_eq!(field(Some(3), Some(7), true), Some(3), "the settings name one");
        assert_eq!(field(None, None, false), None, "a player's race still differs each time");
    }

    #[test]
    fn a_restart_redraws_only_a_race_base() {
        let never = || -> u32 { panic!("no fresh draw expected") };
        assert_eq!(RaceSeed::pinned().restarted(never), RaceSeed::pinned());
        let o = RaceSeed::choose(Some(9), false, never);
        assert_eq!(o.restarted(never), o);
        let r = RaceSeed::choose(None, false, || 1).restarted(|| 2);
        assert_eq!((r.base, r.source), (2, Source::Race));
    }

    #[test]
    fn a_wreck_restart_moves_a_fixed_base_reproducibly() {
        let p = RaceSeed::pinned();
        let (a, b) = (p.after_wreck(1), p.after_wreck(2));
        assert_eq!(a, RaceSeed::pinned().after_wreck(1));
        assert_ne!(a.base, p.base);
        assert_ne!(a.base, b.base);
        assert_eq!(a.source, Source::Pinned);
        // The restart that follows keeps the moved base.
        assert_eq!(a.restarted(|| panic!("no fresh draw expected")), a);
        let r = RaceSeed { base: 5, source: Source::Race };
        assert_eq!(r.after_wreck(1), r);
    }

    #[test]
    fn the_pinned_base_keeps_the_previous_driver_seeds() {
        // Opponent i was seeded 0x5eed + i + 1 before the per-race seed.
        let p = RaceSeed::pinned();
        assert_eq!((0..3).map(|i| p.driver(i)).collect::<Vec<_>>(), [0x5eee, 0x5eef, 0x5ef0]);
        let wrap = RaceSeed { base: u32::MAX, source: Source::Override };
        assert_eq!(wrap.driver(0), 0);
    }

    #[test]
    fn fresh_bases_differ_and_values_parse() {
        let a: std::collections::BTreeSet<u32> = (0..64).map(|_| fresh()).collect();
        assert!(a.len() > 60, "{} distinct of 64", a.len());
        assert_eq!(parse("0x5eed"), Some(0x5eed));
        assert_eq!(parse(" 24301 "), Some(24301));
        assert_eq!(parse("0X1f"), Some(31));
        assert_eq!(parse("seed"), None);
    }
}
