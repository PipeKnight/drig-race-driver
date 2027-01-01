//! Store only successful two-sided uploads, never the solver's pending step.
//! Parked panels share their last upload across consecutive observations.
use super::{Actor, Prepared};
use crate::wind_history::{History, Motion};
use bevy::prelude::*;
use std::sync::Arc;

struct Panel {
    step: u64,
    points: Box<[Vec3]>,
    normals: Box<[Vec3]>,
}

type Frame = Box<[Option<Arc<Panel>>]>;

#[derive(Default)]
pub(super) struct Display {
    live: Option<Arc<Panel>>,
    // Zero denotes the cache draw, None an interpolated replay pose.
    visible: Option<u64>,
}

impl Display {
    pub(super) fn save(&mut self, step: u64, points: &[Vec3], normals: &[Vec3]) {
        if let Some(panel) = self.live.as_mut().and_then(Arc::get_mut) {
            panel.step = step;
            panel.points.copy_from_slice(points);
            panel.normals.copy_from_slice(normals);
        } else {
            self.live = Some(Arc::new(Panel {
                step,
                points: points.into(),
                normals: normals.into(),
            }));
        }
        self.visible = Some(step);
    }

    fn select<'a>(
        &'a self,
        index: usize,
        frames: Option<(&'a Frame, &'a Frame, f32)>,
        live: bool,
    ) -> Draw<'a> {
        let pair = if live {
            self.live.as_deref().map(|p| (p, p, 0.))
        } else {
            frames.and_then(|(a, b, u)| {
                let p = a[index].as_deref()?;
                Some((p, b[index].as_deref().unwrap_or(p), u))
            })
        };
        match pair {
            Some((a, b, u)) if a.step != b.step && u > 0. => Draw::Mix(a, b, u),
            Some((a, _, _)) if self.visible != Some(a.step) => Draw::Pose(a),
            None if self.visible != Some(0) => Draw::Rest,
            _ => Draw::Keep,
        }
    }
}

enum Draw<'a> {
    Keep,
    Rest,
    Pose(&'a Panel),
    Mix(&'a Panel, &'a Panel, f32),
}

pub(super) struct Playback {
    history: History<Frame>,
    showing: Option<f64>,
    points: Vec<Vec3>,
    normals: Vec<Vec3>,
}

impl Playback {
    pub(super) fn new() -> Self {
        Self {
            history: History::new(32 * 1024 * 1024),
            showing: None,
            points: Vec::new(),
            normals: Vec::new(),
        }
    }

    pub(super) fn motion(&mut self, playing: Option<f64>, saved: bool) -> Option<Motion> {
        self.history.motion(playing, saved)
    }

    pub(super) fn record(&mut self, actors: &[Actor], tick: f64) {
        self.history.record_shared(tick, || {
            // After FIFO eviction at most one older shared pose per actor
            // can still be referenced by the retained prefix.
            let mut bytes = actors.len() * size_of::<Option<Arc<Panel>>>();
            let frame = actors
                .iter()
                .map(|actor| {
                    let pose = actor.display.live.as_ref()?;
                    if Arc::strong_count(pose) == 1 {
                        bytes += size_of::<Panel>()
                            + 2 * size_of::<usize>()
                            + 2 * size_of_val(&*pose.points);
                    }
                    Some(pose.clone())
                })
                .collect();
            (frame, bytes)
        });
    }

    pub(super) fn show(
        &mut self,
        actors: &mut [Actor],
        tick: Option<f64>,
        prepared: &mut Prepared,
        world: &mut World,
    ) {
        if self.showing == tick {
            return;
        }
        self.showing = tick;
        let frames = tick.and_then(|t| self.history.at(t));
        for (i, actor) in actors.iter_mut().enumerate() {
            if !actor.usable || !actor.drawn {
                continue;
            }
            let (result, visible) = match actor.display.select(i, frames, tick.is_none()) {
                Draw::Keep => continue,
                Draw::Rest => (prepared.restore(i, world), Some(0)),
                Draw::Pose(p) => (
                    prepared.publish(i, &p.points, &p.normals, world),
                    Some(p.step),
                ),
                Draw::Mix(a, b, u) => {
                    self.points.clear();
                    self.normals.clear();
                    self.points
                        .extend(a.points.iter().zip(&b.points).map(|(&p, &q)| p.lerp(q, u)));
                    self.normals.extend(
                        a.normals
                            .iter()
                            .zip(&b.normals)
                            .map(|(&n, &m)| n.lerp(m, u).try_normalize().unwrap_or(n)),
                    );
                    (
                        prepared.publish(i, &self.points, &self.normals, world),
                        None,
                    )
                }
            };
            match result {
                Ok(()) => actor.display.visible = visible,
                Err(reason) => {
                    actor.usable = false;
                    println!(
                        "cloth_live event=publication_refused actor={i} replay=true reason={reason:?}"
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parked_panels_keep_their_pose_and_exit_recovers_the_last_published_step() {
        let mut d = Display::default();
        d.save(1, &[Vec3::X], &[Vec3::Y]);
        let a: Frame = Box::new([d.live.clone()]);
        d.save(2, &[Vec3::Z], &[Vec3::X]);
        let b: Frame = Box::new([d.live.clone()]);
        let Draw::Mix(p, q, u) = d.select(0, Some((&a, &b, 0.5)), false) else {
            panic!()
        };
        assert_eq!(p.points[0].lerp(q.points[0], u), Vec3::new(0.5, 0., 0.5));
        assert_eq!(p.normals[0], Vec3::Y);
        d.visible = Some(1);
        assert!(matches!(
            d.select(0, Some((&a, &a, 0.6)), false),
            Draw::Keep
        ));
        assert!(matches!(d.select(0, None, false), Draw::Rest));
        let Draw::Pose(p) = d.select(0, None, true) else {
            panic!()
        };
        assert_eq!(p.points[0], Vec3::Z);
        assert_eq!(p.normals[0], Vec3::X);
    }
}
