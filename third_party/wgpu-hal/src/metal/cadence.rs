// DRIG: schedule a pair of FIFO drawables against real presentation times.
// The render thread normally has frame k-2 back when it presents frame k.
// Do not extrapolate across a missing callback or a display stall.
#[derive(Default)]
pub(super) struct History([Option<(usize, f64)>; 4]);

impl History {
    pub(super) fn record(&mut self, id: usize, time: f64) {
        let slot = &mut self.0[id % 4];
        if slot.is_none_or(|(old, _)| old < id) {
            *slot = Some((id, time));
        }
    }

    fn timestamp(&self, id: usize) -> Option<f64> {
        let (key, time) = self.0[id % 4]?;
        (key == id && time > 0.0 && time.is_finite()).then_some(time)
    }

    pub(super) fn deadline(&self, id: usize, now: f64) -> Option<f64> {
        let before = self.timestamp(id.checked_sub(3)?)?;
        let last = self.timestamp(id - 2)?;
        let interval = last - before;
        if !(interval > 0.0 && interval < 0.028 && last <= now && now - last < 0.032) {
            return None;
        }
        const PERIOD: f64 = 1.0 / 60.0;
        const SLACK: f64 = 0.0007;
        // DRIG G497. After one refresh then three at 120 Hz, k-1 can
        // already be catching up in one refresh. A four-refresh pair
        // would force k to take three again. Permit it after two instead.
        // Require both intervals. A lone late frame keeps bounded feedback.
        let three_refreshes = (interval - 1.5 * PERIOD).abs() < SLACK;
        let alternating = three_refreshes
            && id
                .checked_sub(4)
                .and_then(|i| self.timestamp(i))
                .is_some_and(|earlier| (before - earlier - 0.5 * PERIOD).abs() < SLACK);
        // DRIG G492. A catch-up frame can occupy just one 120 Hz refresh.
        // Adding 2 ms then puts the next pair past its intended boundary,
        // repeating a long frame followed by two short ones. Keep the
        // normal pair target for a single refresh (with timestamp jitter).
        let correction = if alternating {
            -0.5 * PERIOD
        } else if three_refreshes {
            // G506: ProMotion can follow 25 ms with a 12.5 ms catch-up.
            // Target 12.5 + 16.67 ms minus slack. A 2 ms correction
            // would still request the next frame after that refresh.
            -0.25 * PERIOD
        } else if interval <= 0.009 {
            0.0
        } else {
            ((PERIOD - interval) * 0.45).clamp(-0.002, 0.002)
        };
        let target = last + 2.0 * PERIOD - SLACK + correction;
        // DRIG G504. After a 12.5 ms interval, the next drawable may
        // take 20.83 ms. Dropping this pair's target on early submission
        // can then repeat the short/long sequence. Keep the same target
        // and accept a little more lead only for that short interval.
        let max_lead = if (interval - 0.75 * PERIOD).abs() < SLACK {
            0.0295
        } else {
            0.026
        };
        (target > now && target < now + max_lead).then_some(target)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_recent_contiguous_pair_can_schedule() {
        let mut h = History::default();
        assert_eq!(h.deadline(1, 1.0), None);
        h.record(10, 1.0);
        h.record(11, 1.016);
        assert!(h.deadline(13, 1.026).is_some());
        assert_eq!(h.deadline(14, 1.041), None);
        assert_eq!(h.deadline(13, 1.016), None);
        assert_eq!(h.deadline(13, 1.055), None);
        h.record(12, 0.0);
        assert_eq!(h.deadline(14, 1.040), None);
        h.record(13, 1.052);
        h.record(14, 1.089);
        assert_eq!(h.deadline(16, 1.100), None);
        assert_eq!(h.deadline(13, 1.026), None);
    }

    #[test]
    fn one_refresh_catchup_does_not_push_the_pair_past_two_periods() {
        let period = 1.0 / 60.0;
        for dt in [period / 2.0, 0.0089] {
            let mut h = History::default();
            h.record(10, 1.0 - dt);
            h.record(11, 1.0);
            let target = h.deadline(13, 1.013).unwrap();
            assert!((target - (1.0 + 2.0 * period - 0.0007)).abs() < 1e-10);
            assert_eq!(h.deadline(13, target), None);
        }
    }

    #[test]
    fn early_submit_keeps_the_same_target_after_a_short_interval() {
        for dt in [0.012, 0.0125, 0.013] {
            let mut h = History::default();
            h.record(10, 1.0 - dt);
            h.record(11, 1.0);
            let target = h.deadline(13, 1.010).unwrap();
            assert_eq!(h.deadline(13, target - 0.0294), Some(target));
            assert_eq!(h.deadline(13, target - 0.0296), None);
            assert_eq!(h.deadline(13, target), None);
        }
    }

    #[test]
    fn other_intervals_retain_the_original_lead_limit() {
        for dt in [1.0 / 120.0, 0.0117, 0.0133, 1.0 / 60.0, 0.02083, 0.025] {
            let mut h = History::default();
            h.record(10, 1.0 - dt);
            h.record(11, 1.0);
            let target = h.deadline(13, 1.010).unwrap();
            assert_eq!(h.deadline(13, target - 0.0259), Some(target));
            assert_eq!(h.deadline(13, target - 0.0261), None);
        }
    }

    #[test]
    fn one_then_three_refreshes_break_the_repeating_pair() {
        for (short, long) in [(1.0 / 120.0, 0.025), (0.0088, 0.0246)] {
            let mut h = History::default();
            h.record(10, 1.0 - long - short);
            h.record(11, 1.0 - long);
            h.record(12, 1.0);
            let target = h.deadline(14, 1.010).unwrap();
            assert!((target - 1.0243).abs() < 1e-10);
            assert_eq!(h.deadline(14, target), None);
        }
    }

    #[test]
    fn three_refreshes_allow_a_partial_catch_up_without_assuming_alternation() {
        for (id, short, long) in [
            (10, 1.0 / 60.0, 0.025),
            (10, 0.0125, 0.0246),
            (10, 0.0167, 0.0254),
            (6, 1.0 / 120.0, 0.025),
        ] {
            let mut h = History::default();
            h.record(id, 1.0 - long - short);
            h.record(11, 1.0 - long);
            h.record(12, 1.0);
            let target = h.deadline(14, 1.010).unwrap();
            let catch_up = 0.0125;
            assert!((target - (1.0 + catch_up + 1.0 / 60.0 - 0.0007)).abs() < 1e-10);
            assert_eq!(h.deadline(14, target), None);
        }
    }

    #[test]
    fn recovery_only_changes_the_three_refresh_window() {
        for interval in [0.022, 0.0242, 0.0258, 0.027] {
            let mut h = History::default();
            h.record(9, 1.0 - interval - 1.0 / 120.0);
            h.record(10, 1.0 - interval);
            h.record(11, 1.0);
            let target = h.deadline(13, 1.010).unwrap();
            assert!((target - (1.0 + 2.0 / 60.0 - 0.0007 - 0.002)).abs() < 1e-10);
        }
    }

    #[test]
    fn feedback_is_bounded_and_late_callbacks_cannot_replace_newer_ones() {
        for (dt, correction) in [
            (0.01, 0.002),
            (1.0 / 60.0, 0.0),
            (0.023, -0.002),
            (0.025, -0.25 / 60.0),
        ] {
            let mut h = History::default();
            h.record(21, 1.0);
            h.record(20, 1.0 - dt);
            h.record(17, 0.5);
            let target = h.deadline(23, 1.010).unwrap();
            assert!((target - (1.0 + 2.0 / 60.0 - 0.0007 + correction)).abs() < 1e-10);
            assert_eq!(h.deadline(23, target), None);
        }
    }
}
