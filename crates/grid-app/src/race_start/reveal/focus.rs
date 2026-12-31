//! The `race_intro` dolly clock and the independent camera look animation.
use super::{Pose, attribute, scalar};
use crate::results_art;
use bevy::prelude::*;
use grid_formats::{binxml, osd, pssg};
use std::error::Error;

pub(in crate::race_start) struct Source {
    dolly_clock: DistanceClock,
    enter: osd::Event,
    default_key: f32,
    eye: [f32; 16],
    eye_channels: [osd::Channel; 2],
    target: [f32; 16],
    target_channel: osd::Channel,
    instance: Mat4,
    hold: f32,
    magnet: Magnet,
    /// Look time of the enter event's `start_look_at` cue.
    look_cue: f32,
}

/// The look magnet's way from the clip's target to a point (0x47DCC0).
#[derive(Clone, Copy, Debug)]
pub(super) struct Magnet {
    /// `target_magnet_speed`: seconds.
    seconds: f32,
    /// `target_magnet_max_fraction`.
    strength: f32,
}

impl Magnet {
    pub(super) fn load(state: &binxml::Element<'_>) -> Result<Self, Box<dyn Error>> {
        let magnet = Self {
            seconds: scalar(state, "target_magnet_speed")?,
            strength: scalar(state, "target_magnet_max_fraction")?,
        };
        if magnet.seconds > 0. && (0. ..=1.).contains(&magnet.strength) {
            Ok(magnet)
        } else {
            Err("invalid look magnet".into())
        }
    }

    /// The share of the way done after `elapsed` seconds: the same cubic as
    /// the FE event easing, with tangents 0/max fraction.
    pub(super) fn share(self, elapsed: f32) -> f32 {
        let t = (elapsed / self.seconds).clamp(0., self.strength);
        ((self.strength - 2.) * t * t * t + (3. - self.strength) * t * t).clamp(0., 1.)
    }

    /// `point` as far from the eye as the clip's target.
    pub(super) fn project(pose: Pose, point: Vec3) -> Option<Vec3> {
        Some(pose.eye + (point - pose.eye).try_normalize()? * pose.eye.distance(pose.target))
    }
}

struct DistanceClock {
    start: f32,
    trigger: f32,
    finish: f32,
    fraction: f32,
    steps: u32,
    recover: f32,
}

#[derive(Default)]
pub(in crate::race_start) struct Playback {
    pub(super) animation_time: f32,
    recovery: Option<f32>,
    look: Option<Look>,
}

struct Look {
    elapsed: f32,
    projected: Option<Vec3>,
}

impl Playback {
    /// The dolly came near enough: the look clip runs and the line is due.
    pub(in crate::race_start) fn looking(&self) -> bool {
        self.look.is_some()
    }

    #[cfg(test)]
    pub(in crate::race_start) fn focusing(&self) -> bool {
        self.look
            .as_ref()
            .is_some_and(|look| look.projected.is_some())
    }
}

impl Source {
    pub(super) fn load(
        tree: &pssg::Tree<'_>,
        scene: &osd::Scene<'_>,
        instance: Mat4,
        intro: &binxml::Element<'_>,
        route: Option<&binxml::Element<'_>>,
        slot: usize,
    ) -> Result<Self, Box<dyn Error>> {
        let root = scene
            .node("prerace_camera_root")
            .ok_or("prerace_camera root missing")?;
        let eye = scene
            .node_in(root, "camera=pre_race")
            .ok_or("look camera missing")?;
        let target = scene
            .node_in(root, "target=pre_race")
            .ok_or("look target missing")?;
        let inverted = route.and_then(|node| attribute(node, "inverted_grid")) == Some("true");
        let right = slot.is_multiple_of(2) != inverted;
        let enter = if right { "center_right" } else { "center_left" };
        let (animation, enter) = scene
            .root_animations(tree, root)?
            .into_iter()
            .find_map(|animation| Some((animation, animation.event(enter)?)))
            .ok_or("prerace_camera focus clips missing")?;
        let channel = |node, semantic| {
            animation
                .channels
                .iter()
                .find(|channel| {
                    results_art::targets(channel, &scene.nodes[node])
                        && channel.semantic == semantic
                        && channel.components.len() == 3
                        && channel.components.iter().all(|curve| !curve.0.is_empty())
                })
                .cloned()
                .ok_or("prerace_camera focus channel missing")
        };
        let modifier = route
            .filter(|node| attribute(node, "stop_distance_modifier").is_some())
            .map(|node| scalar(node, "stop_distance_modifier"))
            .transpose()?
            .unwrap_or(0.);
        let distance = |name| scalar(intro, name).map(|value| (value + modifier) * 0.01);
        let clock = DistanceClock {
            start: distance("slow_start_distance")?,
            trigger: distance("look_trigger_distance")?,
            finish: distance("slow_finish_distance")?,
            fraction: scalar(intro, "slow_motion_fraction")?,
            steps: scalar(intro, "slow_motion_accuracy")? as u32,
            recover: scalar(intro, "full_speed_revert_time")?,
        };
        let hold = scalar(intro, "minimum_look_duration")?;
        let magnet = Magnet::load(intro)?;
        let default_key = animation.default_frame;
        let enter_time = enter.seconds(default_key);
        if !(clock.start > clock.trigger
            && clock.trigger > clock.finish
            && clock.finish > 0.
            && clock.fraction > 0.
            && clock.fraction <= 1.
            && (1..=64).contains(&clock.steps)
            && clock.recover > 0.
            && hold > enter_time
            && enter
                .at(default_key, enter_time)
                .1
                .contains(&"start_look_at"))
        {
            return Err("invalid prerace_camera focus timings or distance thresholds".into());
        }
        Ok(Self {
            dolly_clock: clock,
            enter: enter.clone(),
            default_key,
            eye: scene.nodes[eye].local,
            eye_channels: [
                channel(eye, osd::Semantic::Translation)?,
                channel(eye, osd::Semantic::Rotation)?,
            ],
            target: scene.nodes[target].local,
            target_channel: channel(target, osd::Semantic::Translation)?,
            instance,
            hold,
            magnet,
            look_cue: super::cue_time(enter, default_key, "start_look_at")?,
        })
    }

    /// The look has passed its `start_look_at` cue: the cue handler 0x59BE60
    /// sets S = 3 for the looked-at car (FIRST_CORNER_LIVE §24).
    pub(super) fn looks_at(&self, playback: &Playback) -> bool {
        playback.look.as_ref().is_some_and(|look| look.elapsed >= self.look_cue)
    }

    pub(super) fn pose(&self, playback: &Playback) -> (Mat4, Vec3) {
        let elapsed = playback.look.as_ref().map_or(0., |look| look.elapsed);
        let frame = self.enter.at(self.default_key, elapsed).0;
        let channels = [&self.eye_channels[0], &self.eye_channels[1]];
        let eye = results_art::animated(&self.eye, &channels, frame);
        let target = results_art::animated(&self.target, &[&self.target_channel], frame);
        (
            self.instance * Mat4::from_cols_array(&eye),
            self.instance
                .transform_point3(Vec3::from_slice(&target[12..15])),
        )
    }

    fn offset(&self, look: &Look, target: Vec3) -> Vec3 {
        let Some(point) = look.projected else {
            return Vec3::ZERO;
        };
        (point - target) * self.magnet.share(look.elapsed - self.enter.seconds(self.default_key))
    }

    pub(super) fn aim(&self, playback: &mut Playback, pose: Pose, body: Option<Vec3>) -> Vec3 {
        let Some(look) = &mut playback.look else {
            return pose.target;
        };
        if look.elapsed >= self.enter.seconds(self.default_key)
            && look.projected.is_none()
            && let Some(point) = body.and_then(|body| Magnet::project(pose, body))
        {
            look.projected = Some(point);
        }
        pose.target + self.offset(look, pose.target)
    }

    /// Runs the dolly towards its `end` cue. The intro is over when that
    /// comes, or once the car has been looked at for longer than
    /// `minimum_look_duration` and its line has ended (`holds`): the
    /// original's queue holds one car, so nothing leads the camera on
    /// (0x597FB0, 0x6AEB66) [D].
    pub(super) fn advance(
        &self,
        playback: &mut Playback,
        dt: f32,
        target: Option<Vec3>,
        duration: f32,
        holds: bool,
        camera: impl Fn(&Playback) -> Pose,
    ) -> bool {
        let clock = &self.dolly_clock;
        let step = dt / clock.steps as f32;
        for _ in 0..clock.steps {
            let pose = camera(playback);
            let distance = target.map_or(f32::INFINITY, |target| target.distance(pose.eye));
            if playback.look.is_none()
                && distance < clock.trigger
                && playback.animation_time < duration
            {
                playback.look = Some(Look {
                    elapsed: 0.,
                    projected: None,
                });
            }
            if let Some(look) = &mut playback.look {
                look.elapsed += step;
            }
            let speed = clock.rate(playback, distance, step);
            playback.animation_time = (playback.animation_time + step * speed).min(duration);
        }
        playback.animation_time >= duration
            || !holds && playback.look.as_ref().is_some_and(|look| look.elapsed > self.hold)
    }
}

impl DistanceClock {
    fn rate(&self, playback: &mut Playback, distance: f32, dt: f32) -> f32 {
        if distance < self.start {
            playback.recovery = Some(0.);
            let penetration = ((self.start - distance) / (self.start - self.finish)).min(1.);
            return 1. + (self.fraction - 1.) * penetration;
        }
        let Some(elapsed) = &mut playback.recovery else {
            return 1.;
        };
        *elapsed = (*elapsed + dt).min(self.recover);
        self.fraction + (1. - self.fraction) * (*elapsed / self.recover)
    }
}
