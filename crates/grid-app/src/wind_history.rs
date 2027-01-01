//! Presentation samples, separate from the live solvers. A replay can seek
//! either way without stepping the air field, advancing wakes or changing
//! the pending cloth solve. Times here are fractional race ticks.
//!
//! A saved replay has no race behind it that left samples. The solvers run
//! with it instead, wherever it plays for the first time ([`History::motion`]).
use crate::{Driving, replay::Replay};
use grid_tools::source_vehicle::DELTA;
use std::collections::VecDeque;

pub(crate) fn playing(replay: Option<&Replay>) -> Option<f64> {
    let session = replay?.session.as_ref()?;
    Some(session.player.time / f64::from(DELTA))
}

pub(crate) fn live(driving: &Driving) -> f64 {
    driving
        .shown
        .scene_tick(driving.segment, driving.runtime.ticks)
}

/// The longest step after a jump ahead, and the first one, in seconds.
const LONGEST: f64 = 0.1;
const FIRST: f64 = 1. / 60.;

/// What scene motion does in a frame of a replay.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Motion {
    /// Shows the samples of this tick.
    Show(f64),
    /// Runs on by `dt` seconds, as in a race, and is sampled at `tick`.
    Step { tick: f64, dt: f64 },
    /// Stays where the solver is.
    Hold,
}

struct Frame<T> {
    tick: f64,
    value: T,
    bytes: usize,
    cut: bool,
}

/// Keep one observation per replay interval, then thin older observations
/// to eight ticks. Bound both the index and variable-sized payloads.
pub(crate) struct History<T> {
    recent: VecDeque<Frame<T>>,
    older: VecDeque<Frame<T>>,
    bytes: usize,
    budget: usize,
    /// The tick the solver has reached in a saved replay.
    reached: Option<f64>,
}

impl<T> Default for History<T> {
    fn default() -> Self {
        Self::new(8 * 1024 * 1024)
    }
}

impl<T> History<T> {
    pub(crate) fn new(budget: usize) -> Self {
        Self {
            recent: VecDeque::new(),
            older: VecDeque::new(),
            bytes: 0,
            budget,
            reached: None,
        }
    }

    pub(crate) fn clear(&mut self) {
        self.recent.clear();
        self.older.clear();
        self.bytes = 0;
        self.reached = None;
    }

    /// The motion at the tick a replay shows; `None` in the race itself.
    /// `saved` is a replay from a file.
    pub(crate) fn motion(&mut self, playing: Option<f64>, saved: bool) -> Option<Motion> {
        let tick = playing?;
        if !saved {
            return Some(Motion::Show(tick));
        }
        if self.reached == Some(tick) {
            return Some(Motion::Hold);
        }
        let dt = match self.reached {
            Some(reached) if tick > reached => ((tick - reached) * f64::from(DELTA)).min(LONGEST),
            Some(_) if self.at(tick).is_some() => return Some(Motion::Show(tick)),
            // The start, or a rewind past what the history still holds.
            _ => {
                self.clear();
                FIRST
            }
        };
        self.reached = Some(tick);
        Some(Motion::Step { tick, dt })
    }

    pub(crate) fn record(&mut self, tick: f64, sample: impl FnOnce() -> (T, usize)) {
        self.push(tick, true, sample);
    }

    /// With shared payloads each frame is charged for its new allocations.
    /// Evict only from the ends, never from the middle of a shared run.
    pub(crate) fn record_shared(&mut self, tick: f64, sample: impl FnOnce() -> (T, usize)) {
        self.push(tick, false, sample);
    }

    fn push(&mut self, tick: f64, thin: bool, sample: impl FnOnce() -> (T, usize)) {
        let last = self.recent.back().or_else(|| self.older.back());
        let cut = last.is_some_and(|f| f.tick > tick);
        if cut {
            for frames in [&mut self.recent, &mut self.older] {
                while frames.back().is_some_and(|f| f.tick >= tick) {
                    self.bytes -= frames.pop_back().unwrap().bytes;
                }
            }
        } else if last.is_some_and(|f| (f.tick * 12. / 25.).floor() == (tick * 12. / 25.).floor()) {
            return;
        }
        let (value, bytes) = sample();
        let frame = Frame {
            tick,
            value,
            bytes,
            cut,
        };
        if thin && self.recent.len() == 512 {
            let first = self.recent.pop_front().unwrap();
            if first.cut
                || self
                    .older
                    .back()
                    .is_none_or(|f| (f.tick / 8.).floor() < (first.tick / 8.).floor())
            {
                if self.older.len() == 8192 {
                    self.bytes -= self.older.pop_front().unwrap().bytes;
                }
                self.older.push_back(first);
            } else {
                self.bytes -= first.bytes;
            }
        }
        self.bytes += bytes;
        self.recent.push_back(frame);
        while self.bytes > self.budget || self.recent.len() > 8192 {
            self.bytes -= self
                .older
                .pop_front()
                .or_else(|| self.recent.pop_front())
                .unwrap()
                .bytes;
        }
    }

    pub(crate) fn at(&self, tick: f64) -> Option<(&T, &T, f32)> {
        let (samples, next) = if self.recent.front().is_some_and(|f| f.tick <= tick) {
            (&self.recent, None)
        } else {
            (&self.older, self.recent.front())
        };
        let n = samples.partition_point(|f| f.tick <= tick);
        let a = samples.get(n.checked_sub(1)?)?;
        if let Some(b) = samples.get(n).or(next)
            && !b.cut
            && b.tick - a.tick <= 16.
        {
            return Some((
                &a.value,
                &b.value,
                ((tick - a.tick) / (b.tick - a.tick)) as f32,
            ));
        }
        Some((&a.value, &a.value, 0.))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rewind_drops_future_without_blending_across_the_branch() {
        let mut h = History::new(4096);
        for i in 0..2000 {
            h.record(i as f64, || (i, 1));
        }
        let read = |h: &History<u32>, t| {
            let (&a, &b, u) = h.at(t).unwrap();
            a as f32 + (b as f32 - a as f32) * u
        };
        for t in [1988.5, 120.5, h.recent[0].tick - 0.25, 50.25] {
            assert_eq!(read(&h, t), t as f32);
        }
        h.record(124., || (5000, 1));
        assert!(read(&h, 123.9) < 124.);
        assert_eq!(read(&h, 124.), 5000.);
        assert_eq!(read(&h, 1999.), 5000.);
        h.record(127., || (5003, 1));
        assert_eq!(read(&h, 125.5), 5001.5);
        h.clear();
        assert!(h.at(127.).is_none());
        assert_eq!(h.bytes, 0);
    }

    #[test]
    fn a_saved_replay_runs_where_it_was_not_yet_and_shows_where_it_was() {
        let mut h = History::new(4096);
        assert_eq!(h.motion(None, true), None);
        let go = |h: &mut History<u32>, tick: f64| {
            let motion = h.motion(Some(tick), true).unwrap();
            if let Motion::Step { tick, .. } = motion {
                h.record(tick, || (tick as u32, 1));
            }
            motion
        };
        assert_eq!(go(&mut h, 10.), Motion::Step { tick: 10., dt: FIRST });
        for t in 1..=100 {
            let Motion::Step { tick, dt } = go(&mut h, 10. + f64::from(t)) else { panic!("{t}") };
            assert_eq!(tick, 10. + f64::from(t));
            assert!((dt - f64::from(DELTA)).abs() < 1e-9, "{dt}");
        }
        assert_eq!(go(&mut h, 110.), Motion::Hold);
        // Back over the same ground nothing runs a second time.
        assert_eq!(go(&mut h, 40.), Motion::Show(40.));
        assert_eq!(go(&mut h, 109.), Motion::Show(109.));
        assert_eq!(go(&mut h, 110.), Motion::Hold);
        assert!(matches!(go(&mut h, 111.), Motion::Step { .. }));
        // A jump ahead is one short step.
        assert_eq!(go(&mut h, 9000.), Motion::Step { tick: 9000., dt: LONGEST });
        // Before everything it still holds, it starts anew.
        assert_eq!(go(&mut h, 2.), Motion::Step { tick: 2., dt: FIRST });
        assert!(h.at(1.).is_none() && h.at(500.) == Some((&2, &2, 0.)));
        // A replay of the running race only ever shows.
        assert_eq!(h.motion(Some(2.), false), Some(Motion::Show(2.)));
    }

    #[test]
    fn repeated_displays_do_not_evict_history_or_sample_more_often_than_replay() {
        let mut h = History::new(8);
        h.record(0., || (0, 4));
        h.record(0.5, || unreachable!());
        h.record(2., || unreachable!());
        h.record(3., || (1, 4));
        assert_eq!(h.at(1.5), Some((&0, &1, 0.5)));
        h.record(5., || (2, 4));
        assert!(h.at(0.).is_none());
        assert_eq!(h.at(4.), Some((&1, &2, 0.5)));
        h.record(30., || (3, 4));
        assert_eq!(h.at(20.), Some((&2, &2, 0.)));
    }
}
