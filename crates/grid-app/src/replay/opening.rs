//! How an Instant Replay opens and loops (docs/REPLAY.md §2.5).
//!
//! The flow [D: flow.bin `c_in_instant_replay*`, `c_pause_instant_replay*`]: `overlay_fade_on`
//! (1 s to black), `instant_replay_rewind`, `overlay_fade_off` (1 s to clear), and the `loop` link
//! back to the first of them. The rewind state 0x596C90 asks for 10 s and sets the replay engine's
//! +0xA00, with which 0x941170 winds back at ten times the frame time (its other branch is an
//! eased speed); it ends at the target, so ten recorded seconds take one second. The replay is in
//! play mode all along (0x63E7C0), so it runs while the picture clears.
//!
//! AUTHORED: the race stands still from the key press (the original's scheduler still runs its
//! race state until the rewind [I]); Replay Exit also works before the picture is back.
use super::{Kind, Replay, Session};
use crate::transition::{Fade, Speed};

/// Recorded seconds wound back per second (the double at 0xCB8538).
const SPEED: f64 = 10.;
/// On the grid nothing has moved yet: a replay of less than a second is refused (AUTHORED).
const SHORTEST: f64 = 1.;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Opening {
    /// The end was reached: it stands there until the screen is black.
    Cover,
    /// On the black screen; the recorded seconds left to wind back.
    Rewind(f64),
}

impl Replay {
    /// Holds a requested Instant Replay until the screen is black; whether [`Replay::start`] may
    /// run. The terminal replay has no rewind (`instant_race_replay_silent`), a capture skips it.
    pub(super) fn cover(&mut self, driving: &mut crate::Driving, fade: &mut Fade, exit: bool) -> bool {
        if !matches!(self.request, Some((Kind::Instant, _)))
            || self.terminal_request.is_some()
            || crate::settings::diagnostics().replay_capture.is_some()
        {
            return true;
        }
        if self.window(Kind::Instant).is_none_or(|(start, end)| end - start < SHORTEST) {
            self.request = None;
            return true;
        }
        match self.covered {
            None => {
                self.covered = Some(driving.paused);
                driving.paused = true;
                fade.fade_to_black(Speed::Normal, "instant_replay");
                false
            }
            Some(paused) if exit => {
                (self.covered, self.request, self.exited) = (None, None, true);
                driving.paused = paused;
                fade.fade_to_clear(Speed::Normal, "instant_replay_exit");
                false
            }
            Some(_) => fade.is_black(),
        }
    }
}

impl Session {
    /// The session starts on the black screen.
    pub(super) fn open(&mut self) {
        self.rewinds = true;
        self.opening = Some(Opening::Rewind(self.player.end - self.player.loop_from));
    }
    /// The end of the window: to black, then the rewind again.
    pub(super) fn close(&mut self, fade: &mut Fade) {
        self.player.time = self.player.end;
        self.opening = Some(Opening::Cover);
        fade.fade_to_black(Speed::Normal, "instant_replay_loop");
    }
    /// One frame of the opening; whether the replay still stands.
    pub(super) fn wind(&mut self, dt: f32, fade: Option<&mut Fade>) -> bool {
        match self.opening {
            None => false,
            Some(Opening::Cover) => {
                if fade.is_none_or(|f| f.is_black()) {
                    self.player.time = self.player.loop_from;
                    (self.last_time, self.shots, self.history) = (None, None, Default::default());
                    self.open();
                }
                true
            }
            Some(Opening::Rewind(left)) => {
                let left = left - SPEED * f64::from(dt);
                self.opening = (left > 0.).then_some(Opening::Rewind(left));
                if self.opening.is_none() && let Some(fade) = fade {
                    fade.fade_to_clear(Speed::Normal, "instant_replay");
                }
                self.opening.is_some()
            }
        }
    }
}
