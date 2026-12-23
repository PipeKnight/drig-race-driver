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
        // When the immediately preceding callback has already arrived,
        // schedule from that actual presentation. Never wait for it.
        if let Some(recent) = self.timestamp(id - 1) {
            let target = recent + PERIOD - SLACK;
            return (last < recent && recent <= now && now < target).then_some(target);
        }

        // G497: break a one/three-refresh oscillation at 120 Hz.
        let three_refreshes = (interval - 1.5 * PERIOD).abs() < SLACK;
        let alternating = three_refreshes
            && id
                .checked_sub(4)
                .and_then(|i| self.timestamp(i))
                .is_some_and(|earlier| (before - earlier - 0.5 * PERIOD).abs() < SLACK);
        // Keep a full pair after a short frame. Positive feedback there
        // pushes k past the refresh if k-1 has already returned to 60 Hz.
        // After 20.83 or 25 ms allow a 12.5 ms catch-up (G506/G507).
        // Ignore small timestamp errors and cap recovery at a quarter period.
        let correction = if alternating {
            -0.5 * PERIOD
        } else if (PERIOD - interval).abs() <= 0.002 {
            (PERIOD - interval) * 0.45
        } else {
            (PERIOD - interval).clamp(-0.25 * PERIOD, 0.0)
        };
        let target = last + 2.0 * PERIOD - SLACK + correction;
        // A fast GPU can submit more than 26 ms early. Dropping the
        // deadline here lets k race ahead of the pair. Since last <= now
        // and the small jitter term is bounded, lead stays below 34 ms.
        (target > now && target < now + 0.034).then_some(target)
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
        assert_eq!(h.deadline(13, 1.015), None);
        assert!(h.deadline(13, 1.016).is_some());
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
    fn early_submit_keeps_the_pair_including_after_a_short_interval() {
        let period: f64 = 1.0 / 60.0;
        for dt in [0.00833, 0.012, 0.0125, 0.013, period] {
            let mut h = History::default();
            h.record(10, 1.0 - dt);
            h.record(11, 1.0);
            let target = 1.0 + 2.0 * period - 0.0007;
            for now in [1.0, 1.003, 1.010] {
                assert!((h.deadline(13, now).unwrap() - target).abs() < 1e-10);
            }
            assert_eq!(h.deadline(13, target), None);
        }
    }

    #[test]
    fn use_the_last_callback_only_if_it_is_ordered_and_already_visible() {
        for recent in [0.999, 1.0, 1.0125, 1.021] {
            let mut h = History::default();
            h.record(10, 0.98);
            h.record(11, 1.0);
            h.record(12, recent);
            let t = h.deadline(13, 1.020);
            if recent == 1.0125 {
                let target = recent + 1.0 / 60.0 - 0.0007;
                assert!((t.unwrap() - target).abs() < 1e-10);
                assert_eq!(h.deadline(13, target), None);
            } else {
                assert_eq!(t, None);
            }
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
    fn a_late_frame_can_recover_without_extending_a_short_long_sequence() {
        let period: f64 = 1.0 / 60.0;
        for interval in [0.020, 0.02083333, 0.022, 0.0242, 0.0258, 0.027] {
            let mut h = History::default();
            h.record(10, 1.0 - interval);
            h.record(11, 1.0);
            let target = h.deadline(13, 1.0).unwrap();
            let recovery = (2.0 * period - interval).max(0.0125);
            assert!((target - (1.0 + period + recovery - 0.0007)).abs() < 1e-10);
        }
    }

    #[test]
    fn feedback_is_bounded_and_late_callbacks_cannot_replace_newer_ones() {
        for (dt, correction) in [
            (0.01, 0.0),
            (1.0 / 60.0, 0.0),
            (0.023, -0.25 / 60.0),
            (0.025, -0.25 / 60.0),
            (1.0 / 60.0 - 0.001, 0.00045),
            (1.0 / 60.0 + 0.001, -0.00045),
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
