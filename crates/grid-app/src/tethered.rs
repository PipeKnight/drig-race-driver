//! Non-contact tether assemblies use the scene wind and the physical player's
//! parking reference. Their draw nodes move independently within one root.
mod load;
mod solver;

use crate::{Driving, replay, route_cloth_live::ActiveWind};
use bevy::prelude::*;
use grid_tools::source_vehicle::DELTA;
use solver::{Island, Motion};
use std::collections::{BTreeMap, VecDeque};

pub(crate) use load::prepare;

#[derive(Component, Clone, Copy)]
#[cfg_attr(test, derive(Default))]
pub(crate) struct Binding {
    island: usize,
    body: usize,
    local: Mat4,
}

#[derive(Default, Resource)]
pub(crate) struct Scene {
    pub(crate) parts: BTreeMap<String, BTreeMap<usize, Binding>>,
    islands: Vec<Island>,
    last: Option<(u64, u64)>,
    viewer_elapsed: f64,
    fixed_delta: Option<f64>,
}

// Keep the live solution separate from the position shown by a replay.
// The cap counts moving ticks. Parked spans only need their endpoints.
// Keep full momentum for recent Flashbacks, and every eighth sample of
// older motion for full-race replay, without growing with race duration.
const MAX_SAMPLES: usize = 16_384;
const ARCHIVE_STEP: u64 = 8;

#[derive(Default)]
struct History {
    recent: VecDeque<(u64, Motion)>,
    older: VecDeque<(u64, Motion)>,
    keep_next: bool,
}

impl History {
    fn push(&mut self, tick: u64, motion: Motion) {
        if self.recent.len() == MAX_SAMPLES {
            let (old, pose) = self.recent.pop_front().unwrap();
            // Keep both sides of each gap, even if they fall off the grid.
            let gap = self.recent[0].0 != old + 1;
            if old.is_multiple_of(ARCHIVE_STEP) || gap || self.keep_next || self.older.is_empty() {
                if self.older.len() == MAX_SAMPLES / 2 {
                    self.older.pop_front();
                }
                self.older.push_back((old, pose));
            }
            self.keep_next = gap;
        }
        self.recent.push_back((tick, motion));
    }

    fn record(&mut self, tick: u64, rest: Motion, after: Motion) {
        let last = self.recent.back().copied();
        if last.is_none_or(|(t, _)| t != tick - 1) {
            self.push(tick - 1, last.map_or(rest, |(_, m)| m));
        }
        self.push(tick, after);
    }

    fn cut(&mut self, tick: u64, rest: Motion) -> Motion {
        let pose = self.shown(tick as f64, rest);
        for samples in [&mut self.recent, &mut self.older] {
            samples.truncate(samples.partition_point(|(t, _)| *t <= tick));
        }
        if self.recent.is_empty() {
            if self.older.back().is_some_and(|(t, _)| *t == tick) {
                self.older.pop_back();
            }
            self.keep_next = true;
            self.push(tick, pose);
        }
        pose
    }

    fn shown(&self, tick: f64, rest: Motion) -> Motion {
        let (samples, following) = if self.recent.front().is_some_and(|(t, _)| *t as f64 <= tick) {
            (&self.recent, None)
        } else {
            (&self.older, self.recent.front())
        };
        let next = samples.partition_point(|(t, _)| *t as f64 <= tick);
        if next == 0 {
            return rest;
        }
        let (t, a) = samples[next - 1];
        if tick == t as f64 {
            return a;
        }
        let Some(&(end, b)) = samples.get(next).or(following) else {
            return a;
        };
        if end - t > ARCHIVE_STEP {
            return a;
        }
        let fraction = ((tick - t as f64) / (end - t) as f64) as f32;
        Motion::rest(
            a.position.lerp(b.position, fraction),
            a.orientation.slerp(b.orientation, fraction),
        )
    }
}

impl Scene {
    fn drive(&mut self, segment: u64, tick: u64, focus: Vec3, air: impl Fn(Vec3, f64) -> Vec3) {
        let previous = self.last.replace((segment, tick));
        let start = match previous {
            Some((s, last)) if s == segment && tick < last => {
                for island in &mut self.islands {
                    island.cut(tick);
                }
                return;
            }
            Some((s, last)) if s == segment => last,
            _ => {
                for island in &mut self.islands {
                    island.reset();
                }
                0
            }
        };
        // Limit catch-up to the live scene; loading a save must not re-run
        // the entire drive at the restored car's position.
        for t in start.max(tick.saturating_sub(32))..tick {
            let elapsed = replay::seconds(t);
            for island in &mut self.islands {
                island.advance(t + 1, focus, |p| air(p, elapsed));
            }
        }
    }

    fn viewer(&mut self, delta: f64, wind: &ActiveWind) {
        let dt = self.fixed_delta.unwrap_or(delta).min(0.1);
        if dt <= 0. {
            return;
        }
        let count = (dt / f64::from(DELTA)).ceil() as usize;
        let step = dt / count as f64;
        for _ in 0..count {
            for island in &mut self.islands {
                island.step(None, step as f32, |p| wind.rigid(p, self.viewer_elapsed));
            }
            self.viewer_elapsed += step;
        }
    }

    fn transform(&self, binding: &Binding, shown: Option<f64>) -> Transform {
        let island = &self.islands[binding.island];
        let pose = island.pose(binding.body, shown);
        let frame =
            Mat4::from_rotation_translation(pose.orientation, island.origin + pose.position);
        Transform::from_matrix(frame * binding.local)
    }
}

pub(crate) fn install(app: &mut App, mut scene: Scene, fixed_delta: Option<f64>) {
    scene.fixed_delta = fixed_delta;
    println!(
        "tethered islands={} bodies={} draws={}",
        scene.islands.len(),
        scene.islands.iter().map(|i| i.bodies.len()).sum::<usize>(),
        scene.parts.values().map(BTreeMap::len).sum::<usize>()
    );
    app.insert_resource(scene).add_systems(
        PostUpdate,
        present
            .after(replay::present)
            .before(bevy::transform::TransformSystems::Propagate)
            .run_if(resource_exists::<ActiveWind>),
    );
}

fn present(
    time: Res<Time>,
    driving: Option<Res<Driving>>,
    replay: Option<Res<replay::Replay>>,
    wind: Res<ActiveWind>,
    mut scene: ResMut<Scene>,
    mut pieces: Query<(&Binding, &mut Transform)>,
) {
    let mut shown = replay
        .as_deref()
        .and_then(|r| r.session.as_ref())
        .map(|session| session.player.time / f64::from(DELTA));
    if shown.is_none() {
        if let Some(d) = driving {
            let focus = Vec3::from_slice(&d.runtime.pose()[12..15]);
            scene.drive(d.segment, d.runtime.ticks, focus, |p, t| wind.rigid(p, t));
            shown = Some(d.shown.scene_tick(d.segment, d.runtime.ticks));
        } else {
            scene.viewer(time.delta_secs_f64(), &wind);
        }
    }
    for (binding, mut transform) in &mut pieces {
        transform.set_if_neq(scene.transform(binding, shown));
    }
}

#[cfg(test)]
mod tests;
