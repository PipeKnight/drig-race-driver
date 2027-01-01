// DRIG: schedule a pair of FIFO drawables against real presentation times.
// The render thread normally has frame k-2 back when it presents frame k.
// Do not extrapolate across a missing callback or a display stall.
#[derive(Default)]
pub(super) struct History {
    displayed: [Option<(usize, f64)>; 8],
    requested: Option<(usize, f64)>,
    offset: DisplayOffset,
}

impl History {
    pub(super) fn record(&mut self, id: usize, time: f64) {
        let index = id % self.displayed.len();
        let slot = &mut self.displayed[index];
        if slot.is_none_or(|(old, _)| old < id) {
            *slot = Some((id, time));
            self.offset.observe(id, time);
        }
    }

    fn timestamp(&self, id: usize) -> Option<f64> {
        let (key, time) = self.displayed[id % self.displayed.len()]?;
        (key == id && time > 0.0 && time.is_finite()).then_some(time)
    }

    // With composition, a drawable can return before k-2 scans out.
    // Once direct display resumes, blocked acquisitions instead complete
    // just after k-2. Require two consecutive waits in that narrow window.
    pub(super) fn acquired(&mut self, id: usize, waited_until: Option<f64>) {
        if !self.offset.active || self.offset.direct {
            return;
        }
        let prior = self.offset.returned.take();
        let at = id.checked_sub(2).and_then(|k| self.timestamp(k));
        if waited_until.zip(at).is_some_and(|(ready, time)| {
            (0.0..0.001).contains(&(ready - time))
        }) {
            if prior == Some(id - 1) {
                self.offset = DisplayOffset::default();
            } else {
                self.offset.returned = Some(id);
            }
        }
    }

    pub(super) fn deadline(&mut self, id: usize, now: f64) -> Option<f64> {
        let target = self.next_target(id, now);
        // An untimed present breaks the chain, including after a stall.
        self.requested = target.map(|time| (id, time));
        // Keep the paired clock in display time. Only the time handed
        // to Metal is advanced when a sustained offset is detected.
        let pending = id.checked_sub(2).is_some_and(|k| {
            self.displayed[k % self.displayed.len()].is_none_or(|(seen, _)| seen < k)
        });
        // In direct scanout, feedback can arrive on time while Metal
        // consistently presents each pair one refresh late. Look for
        // three complete five-refresh pairs and qualified late requests.
        if target.is_some()
            && !pending
            && !self.offset.active
            && self.offset.pending & 0xff == 0
            && self.offset.votes >= 8
            && self.five_refresh_pairs(id)
            && self.offset.direct_evidence == Some(id - 2)
        {
            self.offset.active = true;
            self.offset.direct = true;
        }
        // A compositor can delay two timed presents, then return two
        // drawables early. A full-pair restart repeats the long interval.
        if !self.offset.active
            && !pending
            && self.offset.pending & 0x0f == 0x03
            && self.offset.votes >= 2
            && target.is_some_and(|t| t - now >= 0.023)
            && self.composited_restart(id)
        {
            self.offset.active = true;
        }
        self.offset.schedule(id, now, target, pending)
    }

    fn composited_restart(&self, id: usize) -> bool {
        if id < 5 {
            return false;
        }
        let [Some(a), Some(b), Some(c), Some(d)] = [5, 4, 3, 2].map(|n| self.timestamp(id - n))
        else {
            return false;
        };
        const STEP: f64 = 1.0 / 120.0;
        let close = |gap: f64, steps: f64| (gap - steps * STEP).abs() < 0.0007;
        (close(b - a, 3.0) || close(b - a, 4.0)) && close(c - b, 2.0) && close(d - c, 1.0)
    }

    fn five_refresh_pairs(&self, id: usize) -> bool {
        id >= 8 && (0..3).all(|j| {
            let k = id - 2 - 2 * j;
            self.timestamp(k).zip(self.timestamp(k - 2))
                .is_some_and(|(b, a)| (b - a - 5.0 / 120.0).abs() < 0.0007)
        })
    }

    fn next_target(&self, id: usize, now: f64) -> Option<f64> {
        // A longer history can still contain the timestamps for an old
        // request after a newer drawable has already reached the display.
        if self.displayed.iter().flatten().any(|&(seen, _)| seen >= id) {
            return None;
        }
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

        // The last confirmed frame is normally k-2. Recomputing both
        // deadlines independently from that delayed signal can repeat
        // alternating 12.5 and 20.83 ms intervals on ProMotion. Advance
        // consecutive requests by one period, bounded by the actual display.
        let pair = last + 2.0 * PERIOD - SLACK;
        if let Some((_, requested)) = self.requested.filter(|(prior, _)| *prior == id - 1) {
            let predicted = requested + PERIOD;
            // On ProMotion, even requests can still land on alternating
            // 20.83 / 12.5 ms intervals. After two full pairs shift to the
            // upper bound once. The next request carries the new phase.
            // Leave single catch-ups and requests already correcting alone.
            let target = if (interval - 0.75 * PERIOD).abs() < SLACK
                && (predicted - pair).abs() < SLACK
                && id >= 6
                && [1.25, 0.75, 1.25].into_iter().enumerate().all(|(j, scale)| {
                    self.timestamp(id - 3 - j)
                        .zip(self.timestamp(id - 4 - j))
                        .is_some_and(|(b, a)| (b - a - scale * PERIOD).abs() < SLACK)
                })
            {
                pair + PERIOD * 0.25
            } else {
                predicted.clamp(pair - PERIOD * 0.25, pair + PERIOD * 0.25)
            };
            // The positive quarter-period bound allows up to 36.8 ms lead.
            return (target > now && target < now + 0.038).then_some(target);
        }

        // Without an adjacent request, bootstrap from displayed times.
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
        let target = pair + correction;
        // A fast GPU can submit more than 26 ms early. Dropping the
        // deadline here lets k race ahead of the pair. Since last <= now
        // and the small jitter term is bounded, lead stays below 34 ms.
        (target > now && target < now + 0.034).then_some(target)
    }
}

// A composited FIFO surface can consistently land one extra 120 Hz
// refresh late. Look for both a deeper queue and a sustained offset on
// requests sent well ahead of time. A single stall cannot arm this.
#[derive(Default)]
struct DisplayOffset {
    sent: [Option<(usize, f64)>; 8],
    pending: u32,
    votes: u8,
    early: u8,
    returned: Option<usize>,
    active: bool,
    // Returning just after scanout is normal for direct output.
    // Use prompt presentations to retire this correction.
    direct: bool,
    direct_evidence: Option<usize>,
}

impl DisplayOffset {
    fn schedule(&mut self, id: usize, now: f64, target: Option<f64>, pending: bool) -> Option<f64> {
        self.pending = (self.pending << 1) | u32::from(pending);
        let slot = &mut self.sent[id % 8];
        *slot = None;
        let mut time = target?;
        if self.active && time - now > 0.009 {
            time -= 1.0 / 120.0;
        }
        // A late submission could mimic the extra refresh when arming.
        // Once active, even a short-lead request can prove recovery if
        // it reaches the screen before that refresh would have elapsed.
        if self.active || time - now >= 0.023 {
            *slot = Some((id, time));
        }
        Some(time)
    }

    fn observe(&mut self, id: usize, displayed: f64) {
        let slot = &mut self.sent[id % 8];
        let Some((key, target)) = *slot else { return };
        if key != id {
            return;
        }
        *slot = None;
        let late = displayed - target;
        let prompt = (0.0..0.0079).contains(&late);
        if self.active {
            // GPU-bound frames can interrupt a run of early replies.
            // Require three prompt replies among the last eight samples.
            self.early = (self.early << 1) | u8::from(prompt);
            if self.early.count_ones() >= 3 {
                *self = Self::default();
            }
            return;
        }

        // Observed 0.7 ms on the normal path and 9.0 or 13.2 ms
        // with the extra refresh. Ignore larger stalls. For the compositor require at
        // least 16 supporting samples and 8 pending pairs in 32 frames.
        const REQUIRED: u8 = 16;
        // In the five-refresh pattern the request misses by a refresh
        // plus the quarter-period clamp and scheduling slack (~13.2 ms).
        if (late - 0.0132).abs() < 0.0007 {
            self.direct_evidence = Some(id);
        }
        if late > 0.0079 && late < 0.0145 {
            self.votes = (self.votes + 1).min(REQUIRED);
            if self.votes == REQUIRED && self.pending.count_ones() >= 8 {
                self.active = true;
            }
        } else if prompt {
            self.votes = self.votes.saturating_sub(3);
        }
    }
}

// DRIG: do not let an uncapped view exhaust the drawable pool.
// Each callback owns just its sender. A late completion cannot release
// a different frame, even after reconfiguration or a timeout.
#[derive(Default)]
pub(super) struct Immediate {
    previous: Option<std::sync::mpsc::Receiver<()>>,
}

impl Immediate {
    pub(super) fn advance(
        &mut self,
    ) -> (std::sync::mpsc::SyncSender<()>, Option<std::sync::mpsc::Receiver<()>>) {
        let (signal, done) = std::sync::mpsc::sync_channel(1);
        (signal, self.previous.replace(done))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::TryRecvError;

    #[test]
    fn two_delayed_requests_and_two_pending_callbacks_can_restart_early() {
        let step = 1.0 / 120.0;
        for (now, advance) in [(0.057, true), (0.062, false)] {
            let mut h = super::History::default();
            // The first two requests each land one refresh late. Neither
            // of the next two submissions has the k-2 callback yet.
            h.record(8, 1.0 - 4.0 * step);
            h.record(9, 1.0 - 2.0 * step);
            assert!(h.deadline(11, 0.991).is_some());
            h.record(10, 1.0);
            assert!(h.deadline(12, 1.007).is_some());
            assert_eq!(h.deadline(13, 1.023), None);
            h.record(11, 1.0 + 3.0 * step);
            assert_eq!(h.deadline(14, 1.039), None);
            h.record(12, 1.0 + 5.0 * step);
            h.record(13, 1.0 + 6.0 * step);
            let sent = h.deadline(15, 1.0 + now).unwrap();
            let pair = 1.0 + 10.0 * step - 0.0007;
            let expected = if advance { pair - step } else { pair };
            assert!((sent - expected).abs() < 1e-10);
            assert_eq!(h.offset.active, advance);
            assert!((h.requested.unwrap().1 - pair).abs() < 1e-10);
        }
    }

    #[test]
    fn only_a_confirmed_compositor_restart_can_advance_a_pair() {
        for (long, middle, short, votes, bits, arm) in [
            (3., 2., 1., 2, 3, true),
            (4., 2., 1., 2, 3, true),
            (2., 2., 1., 2, 3, false),
            (3., 1., 1., 2, 3, false),
            (3., 2., 2., 2, 3, false),
            (3., 2., 1., 1, 3, false),
            (3., 2., 1., 2, 1, false),
            (3., 2., 1., 2, 7, false),
        ] {
            let mut h = super::History::default();
            let step = 1.0 / 120.0;
            h.record(10, 1.0 - (long + middle + short) * step);
            h.record(11, 1.0 - (middle + short) * step);
            h.record(12, 1.0 - short * step);
            h.record(13, 1.0);
            h.offset.votes = votes;
            h.offset.pending = bits;
            let sent = h.deadline(15, 1.006).unwrap();
            let expected = 1.0 + 4.0 * step - 0.0007;
            assert_eq!(h.offset.active, arm);
            assert!((sent - (expected - if arm { step } else { 0.0 })).abs() < 1e-8);
            assert!((h.requested.unwrap().1 - expected).abs() < 1e-8);
        }
    }

    #[test]
    fn offset_needs_both_a_deep_queue_and_sustained_late_presentations() {
        for (lag, pending, lead) in [
            (0.009, false, 0.030),
            (0.0007, true, 0.030),
            (0.035, true, 0.030),
            (0.009, true, 0.012),
            (f64::NAN, true, 0.030),
        ] {
            let mut offset = super::DisplayOffset::default();
            for id in 0..64 {
                let t = 1.0 + id as f64 / 60.0;
                let sent = offset.schedule(id, t - lead, Some(t), pending);
                assert_eq!(sent, Some(t));
                offset.observe(id, t + lag);
            }
            assert!(!offset.active);
        }
    }

    #[test]
    fn detect_repeated_five_refresh_pairs_with_no_missing_callbacks() {
        for (latency, expected) in [(0.004, true), (0.012, false)] {
            let mut h = History::default();
            for id in 2..40 {
                // Display intervals alternate between two and three refreshes.
                // Every acquisition returns promptly after k-2 scans out.
                let k = id - 2;
                let at = 1.0 + ((k / 2) * 5 + (k % 2) * 2) as f64 / 120.0;
                h.record(k, at);
                h.acquired(id, Some(at + 0.0003));
                let sent = h.deadline(id, at + latency);
                if h.offset.direct {
                    assert!(expected);
                    assert!(id >= 12);
                    assert_eq!(sent, Some(h.requested.unwrap().1 - 1.0 / 120.0));
                    break;
                }
            }
            assert_eq!(h.offset.direct, expected);
        }
    }

    #[test]
    fn direct_late_pairs_require_matching_feedback_and_recover_on_prompt_display() {
        for (pair, votes, seen, pending, armed) in [
            (5., 8, 18, 0, true),
            (5., 7, 18, 0, false),
            (5., 8, 17, 0, false),
            (5., 8, 18, 1, false),
            (4., 8, 18, 0, false),
        ] {
            let mut h = History::default();
            let period = pair / 120.;
            for k in 12..=18 {
                h.record(k, 1.0 + ((k - 12) / 2) as f64 * period + (k % 2) as f64 / 60.);
            }
            h.offset.votes = votes;
            h.offset.pending = pending;
            h.offset.direct_evidence = Some(seen);
            let sent = h.deadline(20, 1.0 + 3. * period + 0.004).unwrap();
            let requested = h.requested.unwrap().1;
            assert_eq!(h.offset.active, armed);
            assert_eq!(h.offset.direct, armed);
            if !armed {
                assert_eq!(sent, requested);
                continue;
            }
            assert_eq!(sent, requested - 1.0 / 120.);
            for k in [17, 18] {
                h.acquired(k + 2, Some(h.timestamp(k).unwrap() + 0.0003));
            }
            assert!(h.offset.active);
            h.record(20, sent + 0.0007);
            for k in [21, 22] {
                let t = 1.25 + (k - 21) as f64 / 60.;
                let adjusted = h.offset.schedule(k, t - 0.022, Some(t), false).unwrap();
                h.record(k, adjusted + 0.0007);
            }
            assert!(!h.offset.active);
            assert!(!h.offset.direct);
        }
    }

    #[test]
    fn compensate_one_refresh_and_restore_the_clock_after_recovery() {
        let mut offset = super::DisplayOffset::default();
        for id in 0..16 {
            let t = 1.0 + id as f64 / 60.0;
            assert_eq!(offset.schedule(id, t - 0.030, Some(t), true), Some(t));
            offset.observe(id, t + 0.009);
        }
        assert!(offset.active);
        assert!(offset.schedule(24, 1.4, None, true).is_none());
        assert_eq!(offset.schedule(25, 1.42, Some(1.425), true), Some(1.425));
        for id in 26..29 {
            let t = 1.0 + id as f64 / 60.0;
            let sent = offset.schedule(id, t - 0.030, Some(t), false).unwrap();
            assert_eq!(sent, t - 1.0 / 120.0);
            offset.observe(id - 8, sent + 0.009);
            offset.observe(id, sent + 0.0007);
            offset.observe(id, sent + 0.0007);
        }
        assert!(!offset.active);
        assert_eq!(offset.schedule(29, 1.46, Some(1.49), false), Some(1.49));
    }

    #[test]
    fn short_lead_evidence_can_only_disarm_a_sustained_offset() {
        let mut offset = super::DisplayOffset::default();
        for id in 0..16 {
            let time = 1.0 + id as f64 / 60.0;
            assert!(!offset.active);
            let sent = offset.schedule(id, time - 0.029, Some(time), true).unwrap();
            offset.observe(id, sent + 0.009);
        }
        // Two isolated fast replies age out. Then three fast replies,
        // separated by slow frames, arrive on just 14 ms of lead.
        for id in 16..31 {
            assert!(offset.active);
            let time = 1.0 + id as f64 / 60.0;
            let sent = offset.schedule(id, time - 0.022, Some(time), false).unwrap();
            assert!(sent < time);
            let lag = if matches!(id, 16 | 17 | 26 | 28 | 30) { 0.00487 } else { 0.00903 };
            offset.observe(id, sent + lag);
        }
        assert!(!offset.active);
        for id in 31..64 {
            let time = 1.0 + id as f64 / 60.0;
            assert_eq!(offset.schedule(id, time - 0.014, Some(time), true), Some(time));
            offset.observe(id, time + 0.00903);
        }
        assert!(!offset.active);
    }

    #[test]
    fn only_consecutive_waits_ending_just_after_display_restore_the_phase() {
        let mut h = History::default();
        h.offset.active = true;
        for (id, delta) in [(7, 0.0003), (9, 0.0003), (10, -0.001), (11, 0.0003),
                            (12, 0.002), (13, 0.0003), (14, 0.0004)] {
            let at = id as f64 / 60.0;
            h.record(id - 2, at);
            h.acquired(id, Some(at + delta));
            assert_eq!(h.offset.active, id != 14);
        }
    }

    #[test]
    fn immediate_waits_only_for_the_preceding_commit() {
        let mut h = super::Immediate::default();
        let (first, empty) = h.advance();
        assert!(empty.is_none());
        let (second, previous) = h.advance();
        let previous = previous.unwrap();
        second.try_send(()).unwrap();
        assert_eq!(previous.try_recv(), Err(TryRecvError::Empty));
        first.try_send(()).unwrap();
        assert_eq!(previous.try_recv(), Ok(()));
        assert_eq!(h.advance().1.unwrap().try_recv(), Ok(()));
    }

    #[test]
    fn dropped_waits_and_surface_resets_isolate_late_completions() {
        let mut h = super::Immediate::default();
        let (late, _) = h.advance();
        let (pending, _) = h.advance();
        assert!(late.try_send(()).is_err());
        h = super::Immediate::default();
        assert!(pending.try_send(()).is_err());
        assert!(h.advance().1.is_none());
    }

    use super::*;

    #[test]
    fn consecutive_requests_advance_by_one_period_through_a_mixed_refresh_pair() {
        let period = 1.0 / 60.0;
        let mut h = History::default();
        h.record(10, 1.0 - period);
        h.record(11, 1.0);
        let first = h.deadline(13, 1.008).unwrap();
        h.record(12, 1.0 + 1.25 * period);
        let next = h.deadline(14, 1.027).unwrap();
        assert!((next - first - period).abs() < 1e-10);
        h.record(13, 1.0 + 2.0 * period);
        let third = h.deadline(15, 1.044).unwrap();
        assert!((third - next - period).abs() < 1e-10);
    }

    #[test]
    fn shift_once_after_two_full_long_short_pairs() {
        let p = 1.0 / 60.0;
        let mut h = History::default();
        for (i, phase) in [0.0, 1.25, 2.0, 3.25, 4.0].into_iter().enumerate() {
            h.record(14 + i, 1.0 + phase * p);
        }
        let pair = 1.0 + 6.0 * p - 0.0007;
        h.requested = Some((19, pair - p));
        let shifted = h.deadline(20, 1.0 + 4.5 * p).unwrap();
        assert!((shifted - pair - 0.25 * p).abs() < 1e-10);
        h.record(19, 1.0 + 5.25 * p);
        let next = h.deadline(21, 1.0 + 5.75 * p).unwrap();
        assert!((next - shifted - p).abs() < 1e-10);
        h.record(20, 1.0 + 6.25 * p);
        let settled = h.deadline(22, 1.0 + 6.75 * p).unwrap();
        assert!((settled - next - p).abs() < 1e-10);
    }

    #[test]
    fn incomplete_or_misaligned_pairs_keep_the_existing_phase() {
        let p = 1.0 / 60.0;
        let pair = 1.0 + 6.0 * p - 0.0007;
        for (first, correction) in [(0.0, 0.0), (1.0 + 0.25 * p, 0.0), (1.0, -0.002)] {
            let mut h = History::default();
            h.record(2, first);
            for (i, phase) in [1.25, 2.0, 3.25, 4.0].into_iter().enumerate() {
                h.record(3 + i, 1.0 + phase * p);
            }
            h.requested = Some((7, pair - p + correction));
            let next = h.deadline(8, 1.0 + 4.5 * p).unwrap();
            assert!((next - pair - correction).abs() < 1e-10);
        }
    }

    #[test]
    fn carried_deadlines_stay_within_a_quarter_period_of_the_display_pair() {
        let period = 1.0 / 60.0;
        let pair = 1.0 + 2.0 * period - 0.0007;
        for sign in [-1.0, 1.0] {
            let mut h = History::default();
            h.record(10, 1.0 - period);
            h.record(11, 1.0);
            h.requested = Some((12, pair - period + sign * period * 0.5));
            let target = h.deadline(13, 1.0).unwrap();
            assert!((target - (pair + sign * period * 0.25)).abs() < 1e-10);
        }
    }

    #[test]
    fn immediate_callback_takes_priority_over_carried_deadline() {
        let mut h = History::default();
        h.record(10, 0.984);
        h.record(11, 1.0);
        h.record(12, 1.0125);
        h.requested = Some((12, 1.018));
        let target = h.deadline(13, 1.020).unwrap();
        assert!((target - (1.0125 + 1.0 / 60.0 - 0.0007)).abs() < 1e-10);
        h.record(13, 1.065);
        assert_eq!(h.deadline(14, 1.066), None);
        assert!(h.requested.is_none());
    }

    #[test]
    fn untimed_or_nonconsecutive_frames_cannot_carry_a_request_forward() {
        let mut h = History::default();
        h.record(10, 1.0);
        h.record(11, 1.016);
        assert!(h.deadline(13, 1.025).is_some());
        assert_eq!(h.deadline(14, 1.041), None);
        assert!(h.requested.is_none());
        h.record(12, 1.037);
        h.record(13, 1.0495);
        let fresh = h.deadline(15, 1.061).unwrap();
        h.requested = Some((13, fresh - 0.010));
        assert_eq!(h.deadline(15, 1.061), Some(fresh));
    }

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
