//! Drift GP: the results scene between the stats and the replay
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
//!
//! A career head-to-head ends in the same scene
//! (`head_to_head_results_sequence`): the two cars that raced, their race
//! times, and [`Kind::HeadToHead`]'s longer delays before the result.
//!
//! The two scores count in float [`Counter`]s with the original's tick
//! sounds (a loop while counting, a finish tick), and the result plays the
//! winner/loser stingers from the panels' `show_winner_loser` keys.
//! The paired score panels are placed beside the loaded cars.

pub(crate) mod panels;

use super::{PostRace, Stage};
use crate::hud_sound::{HudSink, Message};
use crate::race_start::{self, drift_stage, Reveal};
use crate::transition::{Borders, Leave, Speed};
use bevy::prelude::*;
use grid_formats::{osd, pssg};
use grid_tools::hud_audio::Cue;
use grid_tools::route::Route;
use std::{error::Error, path::Path};

pub(crate) struct Source {
    pub(crate) reveal: Reveal,
    pub(crate) timing: Timing,
    pub(crate) stingers: Vec<Stinger>,
    pub(crate) panels: Result<panels::Design, Box<dyn Error>>,
}

/// The scene's parameters (`drift_results_sequence`, states.bin) [D].
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Timing {
    pub score_delay: f32,
    pub countup: f32,
    pub text_delay: f32,
    pub pre_fade: f32,
}

/// Whose scene the pair plays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    DriftGp,
    /// Pro Touge's combined result, reached from its boards.
    Touge,
    /// A career head-to-head or Midnight Touge.
    HeadToHead,
}

impl Kind {
    /// The StateRaceIntroDrift state with its parameters.
    fn state_id(self) -> &'static str {
        match self {
            Kind::DriftGp => "drift_results_sequence",
            Kind::Touge => "touge_round_2_results_sequence",
            Kind::HeadToHead => "head_to_head_results_sequence",
        }
    }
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

/// What a counter's tick asks of the HUD voices.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tick {
    Quiet,
    /// The count moved for the first time: its loop starts.
    LoopStart,
    /// The count reached its target: the loop stops (if it started) and
    /// the finish tick plays.
    Finish { stop_loop: bool },
}

/// One side's score count: counter 0x49E2F0 with one rate command
/// (0x474C00). It counts in float, so the count takes the same time at any
/// frame rate (the original adds `(int)(rate × dt)` per frame); reaching
/// the target finishes it (0x49E510) [D; float I].
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Counter {
    target: f32,
    rate: f32,
    value: f32,
    looping: bool,
    finished: bool,
}

impl Counter {
    /// Both counters run at the larger score's rate over
    /// `points_countup_time`, so the smaller score stops first.
    pub(crate) fn pair(player: i64, rival: i64, countup: f32) -> [Self; 2] {
        let rate = player.max(rival).max(0) as f32 / countup.max(f32::EPSILON);
        [player, rival].map(|target| Self { target: target.max(0) as f32, rate, value: 0., looping: false, finished: false })
    }

    /// One Touge side starts at its first adjusted time and adds its own
    /// second duration over the full count-up, in hundredths of a second.
    fn for_leg_times([first, second]: [f64; 2], countup: f32) -> Self {
        let value = super::touge_hundredths(first) as f32;
        let increment = super::touge_hundredths(second) as f32;
        let rate = increment / countup.max(f32::EPSILON);
        Self { target: value + increment, rate, value, looping: false, finished: false }
    }

    /// The whole displayed point or hundredth of a second.
    pub(crate) fn shown(&self) -> i64 {
        self.value.floor() as i64
    }

    pub(crate) fn tick(&mut self, dt: f32) -> Tick {
        if self.finished {
            return Tick::Quiet;
        }
        let before = self.value;
        self.value += self.rate * dt.max(0.);
        if self.value >= self.target {
            return self.finish();
        }
        if self.value != before && !self.looping {
            self.looping = true;
            return Tick::LoopStart;
        }
        Tick::Quiet
    }

    /// Skip 0x4A0F50: the count jumps to its target and finishes.
    pub(crate) fn finish(&mut self) -> Tick {
        if self.finished {
            return Tick::Quiet;
        }
        self.value = self.target;
        self.finished = true;
        Tick::Finish { stop_loop: std::mem::take(&mut self.looping) }
    }
}

/// The HUD orders of one counter's tick: the player's loop is
/// `raceout_drift_tick_loop_r`, the rival's `raceout_drift_tick_loop_l`.
/// The Pro Touge flag empties the left finish sound (0x5A1E70).
fn tick_orders(tick: Tick, loop_cue: Cue, finish_tick: bool) -> Vec<Message> {
    match tick {
        Tick::Quiet => Vec::new(),
        Tick::LoopStart => vec![Message::Play(loop_cue)],
        Tick::Finish { stop_loop } => {
            let mut orders = Vec::new();
            if stop_loop {
                orders.push(Message::Stop(loop_cue));
            }
            if finish_tick {
                orders.push(Message::Play(Cue::RaceoutTickFinish));
            }
            orders
        }
    }
}

/// One results panel's winner/loser reveal: the `show_winner_loser` event
/// of `prerace_info_left_root` or `prerace_info_right_root`
/// (fePersistentDatabase). Its `sfx` keys name the stingers in a `sample`
/// attribute (`raceout_winlose_prewhoosh`, `raceout_winlose_whack`) [D].
#[derive(Clone, Debug)]
pub(crate) struct Stinger {
    event: osd::Event,
    from: f32,
}

impl Stinger {
    /// The `sample` keys reached `t` seconds into the reveal after the
    /// first `sent` cues, and the new cue count.
    pub(crate) fn samples(&self, sent: usize, t: f32) -> (usize, Vec<&str>) {
        let (_, cues, _) = self.event.sample(self.from, t);
        let new = cues.get(sent..).unwrap_or_default();
        (cues.len().max(sent), new.iter().filter(|cue| cue.name == "sfx").filter_map(|cue| cue.attribute("sample")).collect())
    }

    #[cfg(test)]
    pub(crate) fn seconds(&self) -> f32 {
        self.event.seconds(self.from)
    }
}

/// Both panels' reveals, the player's first.
pub(crate) fn stingers(tree: &pssg::Tree<'_>, scene: &osd::Scene<'_>) -> Result<Vec<Stinger>, String> {
    ["prerace_info_left_root", "prerace_info_right_root"]
        .into_iter()
        .map(|name| {
            let root = scene.node(name).or_else(|| scene.nodes.iter().position(|n| n.name() == name)).ok_or(format!("{name} missing"))?;
            let animations = scene.root_animations(tree, root).map_err(|e| format!("{name}: {e}"))?;
            animations
                .into_iter()
                .find_map(|a| a.event("show_winner_loser").map(|event| Stinger { event: event.clone(), from: a.default_frame }))
                .ok_or(format!("{name}: show_winner_loser missing"))
        })
        .collect()
}

/// The counts, the result and their sounds, driven by the clock.
#[derive(Clone, Debug)]
pub(crate) struct Score {
    pub counters: [Counter; 2],
    /// Larger drift score, smaller combined Touge duration or the
    /// head-to-head's order wins (0x599A30).
    pub player_wins: bool,
    /// What a head-to-head shows from the start, player first: the race
    /// times, in a drift event the points (0x599A30 on discipline 3).
    pub standing: Option<[String; 2]>,
    /// Who is out of the race: RETIRED instead of the loser's text.
    pub out: [bool; 2],
    finish_ticks: [bool; 2],
    stingers: Vec<Stinger>,
    /// Cues already dispatched per stinger.
    sent: Vec<usize>,
    /// When the result beat began.
    result_at: Option<f32>,
}

impl Score {
    pub(crate) fn new(player: i64, rival: i64, timing: Timing, stingers: Vec<Stinger>) -> Self {
        Self::with_counters(Counter::pair(player, rival, timing.countup), player > rival, [true; 2], stingers)
    }

    /// Adjusted leg durations in `[player, rival]`, then `[leg 1, leg 2]` order.
    pub(super) fn touge(legs: [[f64; 2]; 2], timing: Timing, stingers: Vec<Stinger>) -> Self {
        let [player, rival] = legs.map(|legs| Counter::for_leg_times(legs, timing.countup));
        Self::with_counters([player, rival], player.target < rival.target, [true, false], stingers)
    }

    /// A head-to-head from the classification: the times stand from the start.
    pub(super) fn head_to_head(rows: &[super::Row], stingers: Vec<Stinger>) -> Self {
        use super::Cell;
        let row = |car: usize| rows.iter().find(|row| row.car == car);
        let total = rows.iter().find_map(|row| match row.time {
            Cell::Total(time) => Some(time),
            _ => None,
        });
        let time = |car| match row(car)? {
            super::Row { time: Cell::Total(time), .. } => Some(*time),
            super::Row { time: Cell::Gap(gap), estimated: false, .. } => total.map(|total| total + gap),
            _ => None,
        };
        let standing = |car| match row(car).and_then(|row| row.score) {
            Some(points) => crate::drift_event::grouped(points),
            None => time(car).map_or_else(|| "--:--.--".into(), crate::race_hud::osd_clock),
        };
        let mut score = Self::with_counters(Counter::pair(0, 0, 0.), row(0).is_some_and(|row| row.position == 1), [false; 2], stingers);
        score.standing = Some([standing(0), standing(1)]);
        score.out = [0, 1].map(|car| row(car).is_some_and(|row| matches!(row.time, Cell::Out(..))));
        score
    }

    fn with_counters(
        counters: [Counter; 2], player_wins: bool, finish_ticks: [bool; 2], stingers: Vec<Stinger>,
    ) -> Self {
        let sent = vec![0; stingers.len()];
        Self { counters, player_wins, standing: None, out: [false; 2], finish_ticks, stingers, sent, result_at: None }
    }

    /// Advances the counts and the reveal from the clock's step `before` →
    /// `clock`, returning the HUD orders in play order.
    pub(crate) fn step(&mut self, before: f32, clock: &Clock) -> Vec<Message> {
        let mut orders = Vec::new();
        let cues = [Cue::RaceoutTickLoopRight, Cue::RaceoutTickLoopLeft];
        let beat = clock.beat();
        let start = clock.timing.score_delay;
        for ((counter, cue), finish_tick) in self.counters.iter_mut().zip(cues).zip(self.finish_ticks) {
            let tick = if beat == Beat::Opening {
                Tick::Quiet
            } else if beat == Beat::Counting {
                counter.tick(clock.elapsed - before.max(start))
            } else {
                counter.finish()
            };
            orders.extend(tick_orders(tick, cue, finish_tick));
        }
        if matches!(beat, Beat::Result | Beat::Done) {
            let at = *self.result_at.get_or_insert(clock.elapsed);
            for (stinger, sent) in self.stingers.iter().zip(&mut self.sent) {
                let (count, samples) = stinger.samples(*sent, clock.elapsed - at);
                *sent = count;
                orders.extend(samples.into_iter().map(|name| Message::Sample(name.to_owned())));
            }
        }
        orders
    }
}

#[derive(Resource)]
pub(crate) struct DriftScene {
    kind: Kind,
    reveal: Reveal,
    /// The player's standing pose on slot 0 of the pair ([`drift_stage::Stage`]).
    player_pose: Mat4,
    /// Pro Touge and a head-to-head use the live rival model. Drift GP stages its separate model.
    rival_pose: Option<Mat4>,
    timing: Timing,
    clock: Clock,
    stingers: Vec<Stinger>,
    score: Option<Score>,
    winner_reveal_seconds: f32,
    captured: [bool; 2],
    playing: bool,
    fading: bool,
}

impl DriftScene {
    /// The scene's camera while the post-race flow holds it.
    pub(crate) fn shot(&self, post: &PostRace) -> Option<crate::camera::Shot> {
        self.shows(post).then(|| self.reveal.results_shot(self.clock.elapsed))
    }

    /// The scene has the staged intros' picture effect: `flow.bin` sets it up the
    /// same way before all three (`drift_intro_copy_game_pps`, `drift_intro_enable_blur`).
    pub(crate) fn picture(&self, post: &PostRace) -> Option<race_start::Picture> {
        self.shows(post).then_some(race_start::Picture::Staged)
    }

    fn shows(&self, post: &PostRace) -> bool {
        post.stage == Stage::DriftScene && self.playing
    }

    #[cfg(test)]
    pub(crate) fn playing(source: Source) -> Self {
        Self {
            kind: Kind::DriftGp, reveal: source.reveal, player_pose: Mat4::IDENTITY, rival_pose: None, timing: source.timing,
            clock: Clock::new(source.timing), stingers: source.stingers, score: None, winner_reveal_seconds: 0.,
            captured: [false; 2], playing: true, fading: false,
        }
    }

    fn restore(&mut self, driving: &mut crate::Driving, borders: Option<&mut Borders>, sink: Option<&HudSink>) {
        self.playing = false;
        self.fading = false;
        driving.shown.stage = None;
        if let Some(borders) = borders {
            borders.slide_off();
        }
        stop_loops(sink);
    }
}

/// Drift GP reuses its intro pair, a head-to-head its own. Pro Touge places the two loaded cars on
/// the same type-5 grid, without touching either driving runtime.
pub(crate) fn install(
    app: &mut App,
    root: &Path,
    route: &Route,
    driving: &crate::Driving,
    profile: &crate::settings::Settings,
    kind: Kind,
) -> Result<(), Box<dyn Error>> {
    if kind == Kind::DriftGp && !app.world().contains_resource::<drift_stage::Stage>() {
        return Ok(());
    }
    panels::plugin(app);
    stage(app.world_mut(), root, route, driving, profile, kind)?;
    app.add_systems(Update, advance.after(super::update));
    Ok(())
}

/// The scene of the pair on the track now, in place of another pair's.
pub(crate) fn stage(
    world: &mut World,
    root: &Path,
    route: &Route,
    driving: &crate::Driving,
    profile: &crate::settings::Settings,
    kind: Kind,
) -> Result<(), Box<dyn Error>> {
    let loaded_pair;
    let touge = kind == Kind::Touge;
    let live_rival = kind != Kind::DriftGp;
    let (markers, player_pose, staged_rival) = if live_rival {
        let pair = if let Some(pair) = world.get_resource::<drift_stage::LoadedPair>() {
            pair
        } else {
            loaded_pair = drift_stage::LoadedPair::load(root, route, driving)?;
            &loaded_pair
        };
        (pair.markers, pair.player_pose, pair.rival_pose)
    } else if let Some(stage) = world.get_resource::<drift_stage::Stage>() {
        (stage.markers, stage.player_pose, stage.rival_pose)
    } else {
        return Ok(())
    };
    let grid = race_start::Grid {
        route, track: driving.runtime.track(), cars: 2, player_slot: 0, introduces: None,
        intro: if world.get_resource::<PostRace>().is_some_and(|post| post.midnight) {
            race_start::Intro::Touge(crate::touge_event::Format::Midnight, Some(&markers))
        } else {
            race_start::Intro::DriftGp(&markers)
        },
    };
    let Source { mut reveal, mut timing, stingers, panels } = race_start::drift_results(root, grid, kind.state_id())?;
    if kind == Kind::HeadToHead {
        // Nothing counts: 0x599A30 takes both counters as done.
        timing.countup = 0.;
    }
    let winner_reveal_seconds = panels.as_ref().map_or(0., panels::Design::winner_reveal_seconds);
    let bodies = [player_pose, staged_rival];
    reveal.look_at_pair(bodies.map(|body| body.w_axis.truncate()));
    let panel_corners = markers.each_ref().map(|marker| marker.corners);
    let install_panels = || -> Result<(), Box<dyn Error>> {
        let zone = reveal.lighting().ok_or("paired scene has no lighting cue")?;
        let labels = world.resource::<crate::pause_menu::Labels>();
        let drivers = world.resource::<super::DriverRoster>().paired_drivers(labels, profile, live_rival);
        panels?.place_results(world, root, zone, (driving.runtime.track(), panel_corners, bodies), drivers)
    };
    if let Err(error) = install_panels() {
        warn!("Staged results panels unavailable for {}: {error}", route.path());
    }
    let mut post = world.resource_mut::<PostRace>();
    post.drift_scene = !touge;
    post.touge_scene = touge;
    post.head_to_head = kind == Kind::HeadToHead;
    world.insert_resource(DriftScene {
        kind, reveal, player_pose, rival_pose: live_rival.then_some(staged_rival), timing, clock: Clock::new(timing), stingers,
        score: None, winner_reveal_seconds, captured: [false; 2], playing: false, fading: false,
    });
    Ok(())
}

type SceneTransition<'w> =
    (Option<Res<'w, Time<Real>>>, Leave<'w>, Option<ResMut<'w, Borders>>, Option<Res<'w, crate::career_screen::ResultPath>>);

#[allow(clippy::type_complexity)]
fn advance(
    mut commands: Commands,
    (time, mut leave, mut borders, result_path): SceneTransition,
    mut post: ResMut<PostRace>,
    mut driving: ResMut<crate::Driving>,
    mut scene: ResMut<DriftScene>,
    (event, trial, touge_event): (
        Option<Res<crate::drift_event::DriftEvent>>,
        Option<Res<crate::time_trial::Trial>>,
        Option<Res<crate::touge_event::TougeEvent>>,
    ),
    sink: Option<Res<HudSink>>,
) {
    if post.stage != Stage::DriftScene {
        if scene.playing {
            if scene.fading && let Some(fade) = leave.overlay().filter(|fade| !fade.leaving()) {
                fade.fade_to_clear(crate::transition::Speed::Normal, "paired_scene_interrupted");
            }
            scene.restore(&mut driving, borders.as_deref_mut(), sink.as_deref());
        }
        post.scene_continue = false;
        return;
    }
    let touge = scene.kind == Kind::Touge;
    if !scene.playing {
        if let Some(fade) = leave.overlay() {
            if !fade.done() {
                return;
            }
            if fade.is_black() {
                fade.fade_to_clear(Speed::Normal, if touge { "touge_combined_intro" } else { "paired_results" });
            }
        }
        // The player's car stands on slot 0 again, as the intro staged it.
        driving.shown.stage = Some(drift_stage::Poses {
            player: scene.player_pose,
            rival: scene.rival_pose,
            locks: scene.reveal.wheel_locks,
        });
        // StateRaceIntroDrift enables the same overlay bars at scene entry
        // (0x5A2019); teardown takes them off again (0x59845B).
        if let Some(borders) = borders.as_deref_mut() {
            *borders = Borders::over_scene();
        }
        scene.clock = Clock::new(scene.timing);
        scene.captured = [false; 2];
        // The player's score and the last virtual rival's (0x4D9AB0).
        let (player, rival) = event
            .as_deref()
            .map_or((0, 0), |e| (e.entries.first().map_or(0, |x| x.score()), e.entries.last().map_or(0, |x| x.score())));
        scene.score = Some(if let Some(legs) = post.touge_combined.take() {
            log_line!(
                "drive_touge version=1 event=combined_start legs={legs:?} player={:?} rival={:?}",
                scene.player_pose.w_axis.truncate(),
                scene.rival_pose.map(|pose| pose.w_axis.truncate()),
            );
            Score::touge(legs, scene.timing, scene.stingers.clone())
        } else if scene.kind == Kind::HeadToHead {
            let rows = super::classification(&driving, trial.as_deref(), event.as_deref(), touge_event.as_deref(), None);
            let score = Score::head_to_head(&rows, scene.stingers.clone());
            log_line!(
                "drive_head_to_head version=1 event=results_scene player_wins={} standing={:?} out={:?}",
                score.player_wins, score.standing, score.out
            );
            score
        } else {
            Score::new(player, rival, scene.timing, scene.stingers.clone())
        });
        scene.playing = true;
        log_line!(
            "drive_post_race version=1 segment={} tick={} drift_scene=start player={:?} score={player} rival_score={rival}",
            driving.segment,
            driving.runtime.ticks,
            scene.player_pose.w_axis.truncate()
        );
    }
    let before = scene.clock.beat();
    let elapsed = scene.clock.elapsed;
    scene.clock.advance(time.map_or(0., |time| time.delta_secs().min(0.1)));
    if std::mem::take(&mut post.scene_continue)
        && (!touge || leave.overlay().is_none_or(|fade| fade.done()))
        && before != Beat::Done
    {
        scene.clock.press();
    }
    let beat = scene.clock.beat();
    let clock = scene.clock;
    let orders = scene.score.as_mut().map(|score| score.step(elapsed, &clock)).unwrap_or_default();
    if let Some(sink) = sink.as_deref() {
        orders.into_iter().for_each(|order| sink.send(order));
    }
    if beat != before {
        let (shown, wins) = scene.score.as_ref().map_or(([0, 0], false), |s| (s.counters.map(|c| c.shown()), s.player_wins));
        log_line!(
            "drive_post_race version=1 segment={} tick={} drift_scene={beat:?} time_s={:.3} counts={shown:?} player_wins={wins}",
            driving.segment,
            driving.runtime.ticks,
            scene.clock.elapsed
        );
    }
    if crate::settings::diagnostics().results_shot.is_some() {
        // Take the counter during its hold and the outcome after the authored
        // reveal. The first Result frame starts the animation at its hidden pose.
        let capture = match beat {
            Beat::Counted if clock.elapsed - clock.counted() >= 0.1 => Some((0, "window-shot-drift-counts.png")),
            Beat::Result if scene.score.as_ref().and_then(|score| score.result_at)
                .is_some_and(|at| clock.elapsed - at >= scene.winner_reveal_seconds) =>
            {
                Some((1, "window-shot-drift-scene.png"))
            }
            _ => None,
        };
        if let Some((index, name)) = capture
            && !std::mem::replace(&mut scene.captured[index], true)
        {
            use bevy::render::view::screenshot::{Screenshot, save_to_disk};
            let path = crate::settings::data_dir().join(name);
            log_line!("drift_scene_shot path={} beat={beat:?} time_s={:.3}", path.display(), clock.elapsed);
            commands.spawn(Screenshot::primary_window()).observe(save_to_disk(path));
        }
    }
    if beat == Beat::Done {
        if touge {
            if !scene.fading {
                scene.fading = true;
                let speed = if scene.clock.left { Speed::Quick } else { Speed::Normal };
                if post.has_next_career_race() && result_path.as_ref().is_some_and(|path| path.leads_on()) {
                    leave.career_next_round();
                } else {
                    leave.event_at(speed, "touge_combined_exit");
                }
            }
            if leave.overlay().is_some_and(|fade| !fade.is_black()) {
                return;
            }
            post.stage = Stage::Hidden;
        } else if let Some(fade) = leave.overlay() {
            if !scene.fading {
                scene.fading = true;
                fade.fade_to_black(crate::transition::Speed::Quick, "paired_finish_replay");
            }
            if !fade.is_black() {
                return;
            }
        }
        post.end_drift_scene();
        scene.restore(&mut driving, borders.as_deref_mut(), sink.as_deref());
    }
}

/// Leaving the scene never leaves a tick loop running.
fn stop_loops(sink: Option<&HudSink>) {
    if let Some(sink) = sink {
        sink.stop(Cue::RaceoutTickLoopRight);
        sink.stop(Cue::RaceoutTickLoopLeft);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The recorded head-to-head: the time stands from 1 s on, 3 s later the
    /// winner, 4 s after that the scene leaves; the one who retired has
    /// dashes and RETIRED.
    #[test]
    fn a_head_to_head_shows_both_times_and_who_won() {
        use super::super::{Cell, Out, Row};
        let row = |car, position, time, estimated| Row {
            position, car, name: String::new(), time, estimated, best: None, vehicle: String::new(),
            score: None, touge: None, class: None, points: None,
        };
        let shown = |rows: &[Row]| {
            let score = Score::head_to_head(rows, Vec::new());
            (score.player_wins, score.standing.unwrap(), score.out)
        };
        let dashes = "--:--.--";
        assert_eq!(
            shown(&[row(0, 1, Cell::Total(93.06), false), row(1, 2, Cell::Out(Out::Retired, 0), false)]),
            (true, ["01:33.06", dashes].map(String::from), [false, true])
        );
        assert_eq!(
            shown(&[row(1, 1, Cell::Total(90.), false), row(0, 2, Cell::Gap(1.5), false)]),
            (false, ["01:31.50", "01:30.00"].map(String::from), [false; 2])
        );
        // An estimated finish is no time of the driver's own.
        assert_eq!(shown(&[row(0, 1, Cell::Total(90.), false), row(1, 2, Cell::Gap(9.), true)]).1[1], dashes);
        // The drift head-to-head shows points.
        let points = |car, position, score| Row { score: Some(score), ..row(car, position, Cell::Running, false) };
        assert_eq!(shown(&[points(1, 1, 90_500), points(0, 2, 400)]), (false, ["400", "90,500"].map(String::from), [false; 2]));
        let mut clock = Clock::new(Timing { score_delay: 1., countup: 0., text_delay: 3., pre_fade: 4. });
        for (seconds, beat) in [(0.9, Beat::Opening), (0.2, Beat::Counted), (3., Beat::Result), (3.8, Beat::Result), (0.2, Beat::Done)] {
            clock.advance(seconds);
            assert_eq!(clock.beat(), beat);
        }
    }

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

    fn stinger(samples: &[(&str, f32)]) -> Stinger {
        // Triggers spaced by play steps of the given lengths (seconds = frames here).
        let mut steps = Vec::new();
        let mut frame = 0.;
        for &(name, gap) in samples {
            frame += gap;
            steps.push(osd::Step::PlayTo(frame));
            steps.push(osd::Step::Trigger(osd::Cue {
                name: "sfx".into(),
                clock: osd::Clock::default(),
                attributes: vec![("sample".into(), name.into())],
            }));
        }
        steps.push(osd::Step::Trigger(osd::Cue { name: "complete".into(), clock: osd::Clock::default(), attributes: Vec::new() }));
        Stinger { event: osd::Event { name: "show_winner_loser".into(), duration: 0., tangents: [1., 1.], steps }, from: 0. }
    }

    /// Runs the scene at a fixed frame step, pressing at the given times;
    /// returns each order with the time it was sent.
    fn run(player: i64, rival: i64, dt: f32, presses: &[f32]) -> (Vec<(f32, Message)>, Score) {
        let mut clock = Clock::new(TIMING);
        let mut score = Score::new(player, rival, TIMING, vec![stinger(&[("pre", 0.2), ("whack", 0.3)])]);
        let mut orders = Vec::new();
        let mut presses = presses.iter().peekable();
        while clock.beat() != Beat::Done {
            let before = clock.elapsed;
            clock.advance(dt);
            if presses.peek().is_some_and(|&&t| clock.elapsed >= t) {
                presses.next();
                clock.press();
            }
            orders.extend(score.step(before, &clock).into_iter().map(|o| (clock.elapsed, o)));
        }
        (orders, score)
    }

    #[test]
    fn the_counts_loop_and_tick_with_the_smaller_score_first() {
        let (orders, score) = run(30_000, 12_000, 1. / 60., &[]);
        let names: Vec<_> = orders.iter().map(|(_, o)| o.clone()).collect();
        use Message::*;
        assert_eq!(
            names,
            [
                Play(Cue::RaceoutTickLoopRight),
                Play(Cue::RaceoutTickLoopLeft),
                Stop(Cue::RaceoutTickLoopLeft),
                Play(Cue::RaceoutTickFinish),
                Stop(Cue::RaceoutTickLoopRight),
                Play(Cue::RaceoutTickFinish),
                Sample("pre".into()),
                Sample("whack".into()),
            ]
        );
        // Both count at the larger score's rate: the rival's 12 000 of
        // 30 000 is done 2 s into the 5 s count, the player's at its end.
        let at = |order: &Message| orders.iter().find(|(_, o)| o == order).unwrap().0;
        assert!((at(&Stop(Cue::RaceoutTickLoopLeft)) - 3.).abs() < 0.02);
        assert!((at(&Stop(Cue::RaceoutTickLoopRight)) - 6.).abs() < 0.02);
        // The stingers follow the result beat (6 + 1.2 s) by their keys.
        assert!((at(&Sample("pre".into())) - 7.4).abs() < 0.02);
        assert!((at(&Sample("whack".into())) - 7.7).abs() < 0.02);
        assert_eq!(score.counters.map(|c| c.shown()), [30_000, 12_000]);
        assert!(score.player_wins);
    }

    #[test]
    fn a_zero_score_ticks_once_without_a_loop_and_a_tie_loses() {
        let (orders, score) = run(0, 0, 1. / 60., &[]);
        let ticks: Vec<_> = orders.iter().map(|(_, o)| o.clone()).filter(|o| !matches!(o, Message::Sample(_))).collect();
        assert_eq!(ticks, [Message::Play(Cue::RaceoutTickFinish), Message::Play(Cue::RaceoutTickFinish)]);
        assert!(orders[0].0 <= TIMING.score_delay + 0.02, "finishes on its first counting frame");
        assert!(!score.player_wins, "a tie is the player's loss (rival < player is false)");
        let (orders, _) = run(5_000, 0, 1. / 60., &[]);
        // The rival's zero finishes on the first counting frame, with no loop.
        assert_eq!(orders[0].1, Message::Play(Cue::RaceoutTickLoopRight));
        assert_eq!(orders[1].1, Message::Play(Cue::RaceoutTickFinish));
        assert_eq!(orders[0].0, orders[1].0);
        assert!(orders.iter().all(|(_, o)| *o != Message::Play(Cue::RaceoutTickLoopLeft)));
    }

    #[test]
    fn continue_ends_both_counts_with_their_ticks() {
        let (orders, score) = run(30_000, 12_000, 1. / 60., &[2.]);
        let early: Vec<_> = orders.iter().filter(|(t, _)| *t <= 2. + 2. / 60.).map(|(_, o)| o.clone()).collect();
        use Message::*;
        assert_eq!(
            early,
            [
                Play(Cue::RaceoutTickLoopRight),
                Play(Cue::RaceoutTickLoopLeft),
                Stop(Cue::RaceoutTickLoopRight),
                Play(Cue::RaceoutTickFinish),
                Stop(Cue::RaceoutTickLoopLeft),
                Play(Cue::RaceoutTickFinish),
            ]
        );
        assert_eq!(score.counters.map(|c| c.shown()), [30_000, 12_000]);
        // A press in the opening finishes both before they move: no loops.
        let (orders, _) = run(30_000, 12_000, 1. / 60., &[0.5]);
        assert!(orders.iter().all(|(_, o)| !matches!(o, Play(Cue::RaceoutTickLoopRight | Cue::RaceoutTickLoopLeft))));
    }

    #[test]
    fn the_count_takes_the_same_time_at_any_frame_rate() {
        let finish = |dt| run(30_000, 12_000, dt, &[]).0.iter().find(|(_, o)| *o == Message::Stop(Cue::RaceoutTickLoopLeft)).unwrap().0;
        assert!((finish(1. / 30.) - finish(1. / 240.)).abs() < 0.04);
    }

    #[test]
    fn touge_counts_from_each_adjusted_leg_and_only_the_right_finishes_audibly() {
        let timing = Timing { score_delay: 1.6, countup: 5., text_delay: 3., pre_fade: 4. };
        let mut clock = Clock::new(timing);
        let mut score = Score::touge([[50.009, 48.009], [37.999, 61.999]], timing, Vec::new());
        assert_eq!(score.counters.map(|c| c.shown()), [5000, 3799]);
        clock.advance(4.1);
        assert_eq!(clock.beat(), Beat::Counting);
        assert_eq!(score.step(0., &clock), [
            Message::Play(Cue::RaceoutTickLoopRight),
            Message::Play(Cue::RaceoutTickLoopLeft),
        ]);
        assert_eq!(score.counters.map(|c| c.shown()), [7400, 6898]);
        let before = clock.elapsed;
        clock.advance(2.51);
        assert_eq!(score.step(before, &clock), [
            Message::Stop(Cue::RaceoutTickLoopRight),
            Message::Play(Cue::RaceoutTickFinish),
            Message::Stop(Cue::RaceoutTickLoopLeft),
        ]);
        assert_eq!(clock.beat(), Beat::Counted);
        assert_eq!(score.counters.map(|c| c.shown()), [9800, 9998]);
        assert!(score.player_wins);
        assert!(score.step(clock.elapsed, &clock).is_empty());

        let tied = Score::touge([[50.009, 48.009], [49., 49.]], timing, Vec::new());
        assert!(!tied.player_wins);
    }
}
