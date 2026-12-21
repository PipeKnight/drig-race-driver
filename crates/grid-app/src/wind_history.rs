//! Presentation samples, separate from the live solvers. A replay can seek
//! either way without stepping the air field, advancing wakes or changing
//! the pending cloth solve. Times here are fractional race ticks.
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
        }
    }

    pub(crate) fn clear(&mut self) {
        self.recent.clear();
        self.older.clear();
        self.bytes = 0;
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
