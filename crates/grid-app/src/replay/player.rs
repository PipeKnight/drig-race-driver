//! Replay time control: play, pause, the rewind/fast-forward shuttle and the
//! end-of-replay loop (docs/REPLAY.md).
//!
//! From the original's replay controller [D]:
//! - 0x944430 advances replay time per frame by mode: play `shuttle x dt`,
//!   paused 0, scrub `+0xA84 x shuttle x dt` (+0xA84 starts at 1.0, 0x943FF0);
//! - 0x944710 reads the rewind and fast-forward actions: when either is above
//!   0.1, `f = (ff - 0.1)/0.9 - (rw - 0.1)/0.9`; playing, the shuttle is
//!   `3f + 1` (f >= 0) or `3f - 1` (f < 0), so a full key press runs at
//!   +/-4.33x; paused, a press scrubs with shuttle `f`; released, the shuttle
//!   returns to 1 and a scrub back to pause. Replay Pause toggles play/pause;
//! - slow motion (mode 5) runs at `shuttle x dt x 0.1`, slow reverse
//!   (mode 6) at `-0.1 x dt`; frame step (modes 8/9) moves `+/-1/60 s` and
//!   pauses. The shipped presets bind no key to them; the port's
//!   Replay Slow Motion and Replay Step actions are AUTHORED;
//! - seeks clamp to the oldest buffered time (0x91CC00);
//! - the flow's `loop` links: Instant Replay rewinds again
//!   (`c_pause_instant_race_replay` -> `..._hide_screen` -> rewind), the
//!   post-race replay begins again (`c_post_post_race_replay_loop`). The
//!   terminal-damage replay (`*_terminal_damage_loop`, state
//!   `instant_race_replay_silent`) has no `loop` link [O: flow.bin, all six
//!   nodes]: its player stops at END and pauses (0x944430 -> 0x944220 stop at
//!   the window's ends [D]), so its sound falls to the paused replay level
//!   (0x4430C0) instead of the crash playing again (row 95).

/// Rewind/fast-forward dead zone (0xCAFCD4) and scale 1/0.9 (0xCECA4C).
const DEAD_ZONE: f32 = 0.1;
const AXIS_SCALE: f32 = 1. / 0.9;
/// Shuttle gain while playing (0xCB1790).
const SHUTTLE_GAIN: f32 = 3.;
/// The final crash in slow motion starts this long before the crash (0xDB4FE8)
/// and runs at full speed again this long before its end (0xDB4FE0).
const CRASH_LEAD: f64 = 0.6;
const CRASH_FULL_SPEED: f64 = 1.;
/// Its time scale (0xDB4FF0), which 0x91CEE0 writes to the shuttle (+0xA7C) [D].
const CRASH_SHUTTLE: f32 = 0.1;
/// Slow motion rate (modes 5/6) and the frame step (modes 8/9) [D 0x944430].
const SLOW: f64 = 0.1;
pub const FRAME_STEP: f64 = 1. / 60.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Play,
    Pause,
    /// Paused with rewind or fast-forward held (mode 0xB).
    Scrub,
}

/// One frame of replay input.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Input {
    pub pause: bool,
    /// Action values 0..1.
    pub rewind: f32,
    pub fast_forward: f32,
    pub next_lap: bool,
    pub previous_lap: bool,
    /// Toggles slow motion.
    pub slow: bool,
    /// One frame back or forward, then paused.
    pub step_back: bool,
    pub step_forward: bool,
}

impl Input {
    /// Any of the playback controls is used.
    fn touched(&self) -> bool {
        self.rewind > DEAD_ZONE
            || self.fast_forward > DEAD_ZONE
            || self.pause
            || self.next_lap
            || self.previous_lap
            || self.slow
            || self.step_back
            || self.step_forward
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// Reached the end while playing forward: the flow loops.
    Loop,
    /// Reached the end of a window without a `loop` link: paused there.
    End,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Player {
    /// Replay time, simulation seconds.
    pub time: f64,
    /// The readable window, simulation seconds.
    pub start: f64,
    pub end: f64,
    /// Where the loop restarts.
    pub loop_from: f64,
    /// The flow node has a `loop` link; without one the end pauses.
    pub loops: bool,
    pub mode: Mode,
    pub shuttle: f32,
    /// Slow motion: play and its shuttle run at a tenth.
    pub slow: bool,
    /// The final crash's own slow motion ([`Player::crash`]): it ends and repeats here, a
    /// second before which play has a shuttle of a tenth; `slow` stays off.
    pub crash_end: Option<f64>,
}

impl Player {
    pub fn new(start: f64, end: f64, from: f64) -> Self {
        let from = from.clamp(start, end);
        Self {
            time: from,
            start,
            end,
            loop_from: from,
            loops: true,
            mode: Mode::Play,
            shuttle: 1.,
            slow: false,
            crash_end: None,
        }
    }

    /// The crash at `wreck` in slow motion, over and over, until the player
    /// takes the controls: `StateTerminalDamageReplay` with `slowmo`, a state
    /// of the original that its flow never enters. Each frame it sets the time
    /// scale to 0.1 until 1 s before the end of the window, then to 1
    /// (0x57F770 [D]); its rewind goes back to 0.6 s before the crash (0x596C90
    /// [D]: the wait at the wreck, 2 s for the two picture transitions, and
    /// that lead). At the end the state takes a `loop` link.
    pub fn crash(start: f64, end: f64, wreck: f64) -> Self {
        Self { crash_end: Some(end), ..Self::new(start, end, wreck - CRASH_LEAD) }
    }

    /// Ends [`Player::crash`] where the wreck screen opened. The original's
    /// rewind counts back from now, so its state belongs at the end of the
    /// wait, and the full speed is the second after the car came to rest. The
    /// port has the wreck menu in between, under which a race of one car goes
    /// on.
    pub fn until(mut self, shown: Option<f64>) -> Self {
        if let (Some(end), Some(shown)) = (&mut self.crash_end, shown) {
            *end = shown.clamp(self.time, self.end);
        }
        self
    }

    /// A window without a `loop` link paused at its END (nothing plays on).
    pub fn at_end(&self) -> bool {
        !self.loops && self.mode == Mode::Pause && self.time >= self.end
    }

    /// Simulation seconds per real second. Scrubbing a paused replay is
    /// independent of the slow setting used when playback resumes.
    pub(super) fn rate(&self) -> f64 {
        match self.mode {
            Mode::Pause => 0.,
            Mode::Play if self.slow => f64::from(self.shuttle) * SLOW,
            Mode::Play | Mode::Scrub => f64::from(self.shuttle),
        }
    }

    pub(super) fn status(&self) -> String {
        match self.mode {
            Mode::Pause if self.slow => "PAUSED (slow)".into(),
            Mode::Pause => "PAUSED".into(),
            Mode::Play if !self.slow && self.shuttle == 1. => "PLAY".into(),
            _ => format!("{:+.2}x", self.rate()),
        }
    }

    /// Lap markers (seconds): Next Lap jumps to the first after now,
    /// Previous Lap to the last more than a second before now (AUTHORED).
    pub fn step(&mut self, mut input: Input, dt: f64, laps: &[f64]) -> Option<Event> {
        if self.crash_end.is_some() && input.touched() {
            // The `interact` link (0x57F630 [D]): the ordinary crash replay
            // takes over, paused here, with its whole window.
            self.crash_end = None;
            self.loops = false;
            self.mode = Mode::Pause;
            input.pause = false;
        }
        if input.pause {
            self.mode = match self.mode {
                Mode::Play => Mode::Pause,
                Mode::Pause | Mode::Scrub => Mode::Play,
            };
            self.shuttle = 1.;
        }
        if input.slow {
            self.slow = !self.slow;
        }
        if input.step_back || input.step_forward {
            let sign = if input.step_forward { 1. } else { -1. };
            self.mode = Mode::Pause;
            self.shuttle = 1.;
            self.time = (self.time + sign * FRAME_STEP).clamp(self.start, self.end);
            return None;
        }
        let held = input.rewind > DEAD_ZONE || input.fast_forward > DEAD_ZONE;
        let f = (input.fast_forward - DEAD_ZONE) * AXIS_SCALE - (input.rewind - DEAD_ZONE) * AXIS_SCALE;
        match (self.mode, held) {
            (Mode::Play, true) => {
                self.shuttle = if f < 0. {
                    f * SHUTTLE_GAIN - 1.
                } else {
                    f * SHUTTLE_GAIN + 1.
                };
            }
            (Mode::Play, false) => {
                let crash = self.crash_end.is_some_and(|t| self.time < t - CRASH_FULL_SPEED);
                self.shuttle = if crash { CRASH_SHUTTLE } else { 1. };
            }
            (Mode::Pause, true) | (Mode::Scrub, true) => {
                self.mode = Mode::Scrub;
                self.shuttle = f;
            }
            (Mode::Scrub, false) => {
                self.mode = Mode::Pause;
                self.shuttle = 1.;
            }
            (Mode::Pause, false) => {}
        }
        if input.next_lap
            && let Some(&t) = laps.iter().find(|&&t| t > self.time + 1e-6 && t <= self.end)
        {
            self.time = t;
        }
        if input.previous_lap {
            let before = laps
                .iter()
                .rev()
                .find(|&&t| t < self.time - 1. && t >= self.start);
            self.time = before.copied().unwrap_or(self.start);
        }
        let rate = self.rate();
        let next = self.time + rate * dt;
        if next >= self.crash_end.unwrap_or(self.end) && self.mode == Mode::Play && rate > 0. {
            if !self.loops {
                self.time = self.end;
                self.mode = Mode::Pause;
                self.shuttle = 1.;
                return Some(Event::End);
            }
            self.time = self.loop_from;
            return Some(Event::Loop);
        }
        self.time = next.clamp(self.start, self.end);
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(rewind: f32, fast_forward: f32) -> Input {
        Input {
            rewind,
            fast_forward,
            ..Default::default()
        }
    }

    #[test]
    fn the_shuttle_follows_the_original_controller() {
        let mut p = Player::new(0., 100., 10.);
        assert_eq!(p.step(Input::default(), 0.5, &[]), None);
        assert_eq!(p.time, 10.5);
        // Fast forward held fully: 3 x 1/0.9 + 1 = 4.333x.
        p.step(input(0., 1.), 1., &[]);
        assert!((p.shuttle - (3. / 0.9 + 1.)).abs() < 1e-5, "{}", p.shuttle);
        assert!((p.time - (10.5 + f64::from(p.shuttle))).abs() < 1e-9);
        // Rewind: -4.333x; released: back to 1x.
        p.step(input(1., 0.), 1., &[]);
        assert!((p.shuttle + (3. / 0.9 + 1.)).abs() < 1e-5);
        p.step(Input::default(), 0., &[]);
        assert_eq!(p.shuttle, 1.);
        // Below the dead zone nothing changes.
        p.step(input(0.1, 0.), 0., &[]);
        assert_eq!(p.shuttle, 1.);
    }

    #[test]
    fn pause_scrub_and_clamping() {
        let mut p = Player::new(0., 20., 5.);
        p.step(Input { pause: true, ..Default::default() }, 1., &[]);
        assert_eq!((p.mode, p.time), (Mode::Pause, 5.));
        // Paused, a held key scrubs at shuttle f.
        p.step(input(1., 0.), 1., &[]);
        assert_eq!(p.mode, Mode::Scrub);
        assert!((p.time - (5. - 1. / 0.9)).abs() < 1e-6);
        p.step(Input::default(), 1., &[]);
        assert_eq!(p.mode, Mode::Pause);
        // Rewinding past the start stops there.
        p.step(Input { pause: true, ..Default::default() }, 0., &[]);
        for _ in 0..10 {
            p.step(input(1., 0.), 1., &[]);
        }
        assert_eq!(p.time, 0.);
    }

    /// The race of one car goes on under the wreck menu: the show does not grow with the time
    /// spent there, and the player's controls still give the whole recording.
    #[test]
    fn the_show_ends_where_the_wreck_screen_opened() {
        let rounds = |end: f64| {
            let mut p = Player::crash(10., end, 20.).until(Some(23.));
            let (mut times, mut slow) = (Vec::new(), 0);
            for frame in 0..60 * 60u32 {
                slow += usize::from(times.is_empty() && p.rate() < 1.);
                if p.step(Input::default(), 1. / 60., &[]) == Some(Event::Loop) {
                    assert!((p.time - 19.4).abs() < 1e-9);
                    times.push(frame);
                }
            }
            (times, slow)
        };
        // Opened at once, a while later, and much later: 26 s slowly and one at full speed.
        let at_once = rounds(23.);
        assert_eq!(at_once.0.len(), 2, "it repeats: {at_once:?}");
        assert!((60 * 27 - 3..=60 * 27 + 3).contains(&at_once.0[0]), "{at_once:?}");
        assert!((60 * 26 - 3..=60 * 26 + 3).contains(&at_once.1), "{at_once:?}");
        for end in [22.98, 28., 500.] {
            let later = rounds(end);
            assert!(later.0.iter().zip(&at_once.0).all(|(a, b)| a.abs_diff(*b) <= 24), "{end}: {later:?}");
        }
        let mut p = Player::crash(10., 60., 20.).until(Some(23.));
        p.step(Input { pause: true, ..Default::default() }, 1., &[]);
        assert_eq!((p.crash_end, p.start, p.end, p.loops), (None, 10., 60., false));
        p.step(Input { pause: true, ..Default::default() }, 0., &[]);
        for _ in 0..50 {
            p.step(Input::default(), 1., &[]);
        }
        assert!(p.at_end() && p.time == 60.);
        assert_eq!(Player::crash(10., 20., 20.).until(Some(25.)).crash_end, Some(20.), "not past the recording");
    }

    #[test]
    fn the_final_crash_plays_slowly_until_the_player_takes_the_controls() {
        // Crash at 20 s, the car at rest and the wait over at 23 s.
        let show = Player::crash(10., 23., 20.);
        let mut p = show.clone();
        assert!((p.time - 19.4).abs() < 1e-9);
        p.step(Input::default(), 1., &[]);
        assert!((p.time - 19.5).abs() < 1e-6 && !p.slow && p.shuttle == 0.1);
        // Full speed for the last second, then the same again.
        p.time = 22.;
        assert_eq!(p.step(Input::default(), 0.5, &[]), None);
        assert_eq!((p.time, p.shuttle), (22.5, 1.));
        assert_eq!(p.step(Input::default(), 0.6, &[]), Some(Event::Loop));
        assert!((p.time - 19.4).abs() < 1e-9);
        p.step(Input::default(), 0., &[]);
        assert_eq!(p.shuttle, 0.1);
        // Pause stops it; play then runs at full speed to the end, once.
        p.step(Input { pause: true, ..Default::default() }, 1., &[]);
        assert_eq!((p.mode, p.crash_end), (Mode::Pause, None));
        p.step(Input { pause: true, ..Default::default() }, 1., &[]);
        assert_eq!(p.rate(), 1.);
        assert_eq!(p.step(Input::default(), 10., &[]), Some(Event::End));
        // Rewind goes back past the start of the slow part.
        let mut p = show;
        p.step(input(1., 0.), 5., &[]);
        assert_eq!(p.mode, Mode::Scrub);
        assert!(p.time < 15. && p.time >= 10.);
    }

    #[test]
    fn slow_motion_and_frame_step() {
        let mut p = Player::new(0., 20., 5.);
        p.step(Input { slow: true, ..Default::default() }, 1., &[]);
        assert!(p.slow);
        assert_eq!(p.status(), "+0.10x");
        assert!((p.time - 5.1).abs() < 1e-9, "{}", p.time);
        // Slow reverse: -4.33 x 0.1.
        p.step(input(1., 0.), 1., &[]);
        assert_eq!(p.status(), "-0.43x");
        assert!((p.time - (5.1 - (3. / 0.9 + 1.) * 0.1)).abs() < 1e-5);
        // A frame step pauses one frame on; paused time stays.
        let t = p.time;
        p.step(Input { step_forward: true, ..Default::default() }, 1., &[]);
        assert_eq!(p.status(), "PAUSED (slow)");
        assert_eq!(p.mode, Mode::Pause);
        assert!((p.time - (t + FRAME_STEP)).abs() < 1e-12);
        p.step(Input::default(), 1., &[]);
        assert!((p.time - (t + FRAME_STEP)).abs() < 1e-12);
        p.step(Input { step_back: true, ..Default::default() }, 1., &[]);
        p.step(Input { step_back: true, ..Default::default() }, 1., &[]);
        assert!((p.time - (t - FRAME_STEP)).abs() < 1e-12);
        // Toggled off: play at 1x again.
        p.step(Input { pause: true, slow: true, ..Default::default() }, 1., &[]);
        assert!(!p.slow);
        assert_eq!(p.status(), "PLAY");
        assert!((p.time - (t - FRAME_STEP + 1.)).abs() < 1e-9);
        // Steps stop at the window.
        let mut p = Player::new(0., 20., 0.);
        p.step(Input { step_back: true, ..Default::default() }, 1., &[]);
        assert_eq!(p.time, 0.);
    }

    #[test]
    fn the_end_loops_and_laps_jump() {
        let mut p = Player::new(0., 20., 12.);
        assert_eq!(p.step(Input::default(), 9., &[]), Some(Event::Loop));
        assert_eq!(p.time, 12.);
        let laps = [1., 8., 15.];
        p.step(Input { next_lap: true, ..Default::default() }, 0., &laps);
        assert_eq!(p.time, 15.);
        p.step(Input { previous_lap: true, ..Default::default() }, 0., &laps);
        assert_eq!(p.time, 8.);
        p.step(Input { previous_lap: true, ..Default::default() }, 0., &laps);
        assert_eq!(p.time, 1.);
        p.step(Input { previous_lap: true, ..Default::default() }, 0., &laps);
        assert_eq!(p.time, 0.);
    }

    #[test]
    fn a_window_without_a_loop_link_pauses_at_its_end() {
        // The terminal-damage replay (row 95): once to END, then paused there.
        let mut p = Player::new(0., 4., 0.);
        p.loops = false;
        assert_eq!(p.step(Input::default(), 3., &[]), None);
        assert_eq!(p.step(input(0., 1.), 3., &[]), Some(Event::End));
        assert_eq!((p.mode, p.time, p.shuttle), (Mode::Pause, 4., 1.));
        for _ in 0..10 {
            assert_eq!(p.step(Input::default(), 1., &[]), None);
            assert_eq!(p.time, 4.);
        }
        // Play again at END pauses at once; a rewind plays it again.
        assert_eq!(p.step(Input { pause: true, ..Default::default() }, 1., &[]), Some(Event::End));
        p.step(Input { previous_lap: true, pause: true, ..Default::default() }, 0., &[]);
        assert_eq!((p.mode, p.time), (Mode::Play, 0.));
        assert_eq!(p.step(Input::default(), 1., &[]), None);
        assert_eq!(p.time, 1.);
    }
}
