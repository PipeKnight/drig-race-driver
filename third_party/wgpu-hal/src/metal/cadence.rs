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
        // Dampen the alternating short/long pattern. Move the pair by at
        // most 2 ms and allow 0.7 ms for rounding to the display boundary.
        const PERIOD: f64 = 1.0 / 60.0;
        // DRIG G492. A catch-up frame can occupy just one 120 Hz refresh.
        // Adding 2 ms then puts the next pair past its intended boundary,
        // repeating a long frame followed by two short ones. Keep the
        // normal pair target for a single refresh (with timestamp jitter).
        let correction = if interval <= 0.009 {
            0.0
        } else {
            ((PERIOD - interval) * 0.45).clamp(-0.002, 0.002)
        };
        let target = last + 2.0 * PERIOD - 0.0007 + correction;
        (target > now && target < now + 0.026).then_some(target)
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
    fn feedback_is_bounded_and_late_callbacks_cannot_replace_newer_ones() {
        for (dt, correction) in [(0.01, 0.002), (1.0 / 60.0, 0.0), (0.025, -0.002)] {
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
