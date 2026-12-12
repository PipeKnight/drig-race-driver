//! Drift GP: the results scene after the finish, before the stats
//! (`c_post_drift_gp_results_sequence`, the StateRaceIntroDrift state
//! `drift_results_sequence`; docs/DISCIPLINES.md section 7).
//!
//! It plays where the intro staged the pair (race_start::drift_stage): the
//! camera plays `drift_results_intro` and then the two results loops in
//! turn (0x59D4F0) on the scene placed from that pair, the player's car is
//! drawn on slot 0 and the rival's car stands on slot 1 again. The timing is
//! 0x599A30's: after `pre_score_count_delay` both drift scores count up over
//! `points_countup_time`, `pre_result_text_delay` later the winner or loser
//! text shows, and `pre_fade_timeout` after that the scene leaves. Continue
//! finishes the counts first and leaves on a second press (0x59D220).
//! Not ported: the score panels, the winner/loser text and its cue and the
//! wheel locks.

use super::{PostRace, Stage};
use crate::race_start::{self, drift_stage, Reveal};
use bevy::prelude::*;
use grid_tools::{route::Route, track::Track};
use std::{error::Error, path::Path};

/// The scene's parameters (`drift_results_sequence`, states.bin) [D].
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Timing {
    pub score_delay: f32,
    pub countup: f32,
    pub text_delay: f32,
    pub pre_fade: f32,
}

/// Where 0x599A30 stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Beat {
    /// Before `pre_score_count_delay`.
    Opening,
    /// Both scores counting up.
    Counting,
    /// The counts done, before `pre_result_text_delay` ends.
    Counted,
    /// The winner or loser text, for `pre_fade_timeout`.
    Result,
    /// The scene leaves.
    Done,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Clock {
    timing: Timing,
    pub elapsed: f32,
    /// When Continue finished the counts early.
    counted_at: Option<f32>,
    left: bool,
}

impl Clock {
    pub(crate) fn new(timing: Timing) -> Self {
        Self { timing, elapsed: 0., counted_at: None, left: false }
    }

    fn counted(&self) -> f32 {
        self.counted_at.unwrap_or(self.timing.score_delay + self.timing.countup)
    }

    pub(crate) fn beat(&self) -> Beat {
        let t = self.elapsed;
        let counted = self.counted();
        if self.left || t >= counted + self.timing.text_delay + self.timing.pre_fade {
            Beat::Done
        } else if t >= counted + self.timing.text_delay {
            Beat::Result
        } else if t >= counted {
            Beat::Counted
        } else if t >= self.timing.score_delay {
            Beat::Counting
        } else {
            Beat::Opening
        }
    }

    /// The share of the final scores shown: 0x599A30 counts both at the
    /// larger score over `points_countup_time`. Only the tests read it
    /// until the score panels are ported.
    #[cfg(test)]
    pub(crate) fn counts(&self) -> f32 {
        if self.elapsed >= self.counted() {
            1.
        } else {
            ((self.elapsed - self.timing.score_delay) / self.timing.countup.max(f32::EPSILON)).clamp(0., 1.)
        }
    }

    pub(crate) fn advance(&mut self, dt: f32) {
        self.elapsed += dt.max(0.);
    }

    /// Continue (action 0x25): the counts end at once; once they have
    /// ended, the scene leaves.
    pub(crate) fn press(&mut self) {
        if self.elapsed < self.counted() {
            self.counted_at = Some(self.elapsed);
        } else {
            self.left = true;
        }
    }
}

#[derive(Resource)]
pub(crate) struct DriftScene {
    reveal: Reveal,
    /// The player's standing pose on slot 0 of the pair ([`drift_stage::Stage`]).
    player_pose: Mat4,
    timing: Timing,
    clock: Clock,
    playing: bool,
}

impl DriftScene {
    /// The scene's camera while the post-race flow holds it.
    pub(crate) fn shot(&self, post: &PostRace) -> Option<crate::camera::Shot> {
        (post.stage == Stage::DriftScene && self.playing).then(|| self.reveal.results_shot(self.clock.elapsed))
    }

    /// The scene holds both cars on the pair.
    pub(crate) fn holds_pair(&self) -> bool {
        self.playing
    }
}

/// Loads the scene where a Drift GP staged its pair ([`drift_stage::Stage`]);
/// elsewhere, or if it fails, the post-race flow goes straight to the stats.
pub(crate) fn install(app: &mut App, root: &Path, route: &Route, track: &Track) -> Result<(), Box<dyn Error>> {
    let Some(stage) = app.world().get_resource::<drift_stage::Stage>() else {
        return Ok(());
    };
    let grid = race_start::Grid {
        route, track, cars: 2, player_slot: 0, focus_car: None,
        intro: race_start::Intro::DriftGp(&stage.markers),
    };
    let player_pose = stage.player_pose;
    let (reveal, timing) = race_start::drift_results(root, grid)?;
    app.world_mut().resource_mut::<PostRace>().drift_scene = true;
    app.insert_resource(DriftScene { reveal, player_pose, timing, clock: Clock::new(timing), playing: false })
        .add_systems(Update, advance.after(super::update));
    Ok(())
}

fn advance(
    time: Option<Res<Time<Real>>>,
    mut post: ResMut<PostRace>,
    mut driving: ResMut<crate::Driving>,
    mut scene: ResMut<DriftScene>,
) {
    if post.stage != Stage::DriftScene {
        if scene.playing {
            scene.playing = false;
            driving.shown.stage = None;
        }
        post.scene_continue = false;
        return;
    }
    if !scene.playing {
        // The player's car stands on slot 0 again, as the intro staged it.
        driving.shown.stage = Some(scene.player_pose);
        scene.clock = Clock::new(scene.timing);
        scene.playing = true;
        log_line!(
            "drive_post_race version=1 segment={} tick={} drift_scene=start player={:?}",
            driving.segment,
            driving.runtime.ticks,
            scene.player_pose.w_axis.truncate()
        );
    }
    let before = scene.clock.beat();
    scene.clock.advance(time.map_or(0., |time| time.delta_secs().min(0.1)));
    if std::mem::take(&mut post.scene_continue) {
        scene.clock.press();
    }
    let beat = scene.clock.beat();
    if beat != before {
        log_line!(
            "drive_post_race version=1 segment={} tick={} drift_scene={beat:?} time_s={:.3}",
            driving.segment,
            driving.runtime.ticks,
            scene.clock.elapsed
        );
    }
    if beat == Beat::Done {
        post.end_drift_scene();
        scene.playing = false;
        driving.shown.stage = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TIMING: Timing = Timing { score_delay: 1., countup: 5., text_delay: 1.2, pre_fade: 2. };

    #[test]
    fn the_scene_counts_shows_the_result_and_leaves() {
        let mut clock = Clock::new(TIMING);
        let mut beats = vec![clock.beat()];
        for _ in 0..1000 {
            clock.advance(0.01);
            if beats.last() != Some(&clock.beat()) {
                beats.push(clock.beat());
            }
        }
        assert_eq!(beats, [Beat::Opening, Beat::Counting, Beat::Counted, Beat::Result, Beat::Done]);
        let mut clock = Clock::new(TIMING);
        clock.advance(3.5);
        assert!((clock.counts() - 0.5).abs() < 1e-5);
        clock.advance(9.2 - 3.5 - 0.01);
        assert_eq!(clock.beat(), Beat::Result);
        clock.advance(0.02);
        assert_eq!(clock.beat(), Beat::Done);
    }

    #[test]
    fn continue_finishes_the_counts_then_leaves() {
        let mut clock = Clock::new(TIMING);
        clock.advance(2.);
        clock.press();
        assert_eq!((clock.beat(), clock.counts()), (Beat::Counted, 1.));
        clock.advance(1.2);
        assert_eq!(clock.beat(), Beat::Result);
        clock.press();
        assert_eq!(clock.beat(), Beat::Done);
        // The opening's press also ends the counts first.
        let mut clock = Clock::new(TIMING);
        clock.press();
        assert_eq!(clock.beat(), Beat::Counted);
    }
}
