//! Close standing actors share one streamed pose per rig, detail and
//! reaction variant. Keep joint palettes, not a second full bank of meshes.
use super::{Baked, Motion, PoseSource, Source, sample_clip_frame};
use crate::{
    crowd_billboards::{ActorModel, CrowdClock, Prepared},
    crowd_recoil::Feed,
    crowd_selected_clip,
    mesh_stream::{self, MeshStream},
    replay,
};
use bevy::prelude::*;
use std::collections::{BTreeMap, VecDeque};

const RADIUS: f32 = 5.;
const HISTORY_LIMIT: usize = 16_384;
const VARIANT_LIMIT: usize = 4;

pub(super) struct MotionClip {
    ordinal: usize,
    palettes: Vec<Vec<[f32; 16]>>,
    duration: f64,
}

pub(super) struct Bank {
    rig: Source,
    clips: Vec<MotionClip>,
}

impl PoseSource<'_, '_, '_, '_, '_, '_, '_, '_> {
    pub(super) fn reactions(&self, motion: &Motion, idle: usize) -> Vec<MotionClip> {
        let count = |key| {
            crate::crowd_billboards::field(&self.template.map_fields, key)
                .ok()
                .and_then(|v| v.parse::<u8>().ok())
                .unwrap_or_default()
        };
        let limit = usize::from(count("numRecoilsPerInstance")).min(VARIANT_LIMIT);
        // All enabled standing maps in the dataset have one concurrent
        // instance. Walking, seated and role-action clips do not borrow it.
        if matches!(motion, Motion::Walking) || count("numRecoilInstances") != 1 || limit == 0 {
            return Vec::new();
        }
        let Some(performance) = crowd_selected_clip::performance_index("Danger") else {
            return Vec::new();
        };
        let mut clips = Vec::new();
        self.visit_clips(
            performance,
            Some(idle),
            |ordinal, name, clip, first, duration, samples| {
                let palettes = (0..samples)
                    .map(|i| {
                        let coordinate = first + duration * i as f32 / samples as f32;
                        sample_clip_frame(clip, coordinate, |channels| {
                            self.rig.sample_palette(self.prior, channels)
                        })
                    })
                    .collect::<super::AnyResult<Vec<_>>>();
                if let Ok(palettes) = palettes
                    && palettes.windows(2).any(|p| p[0] != p[1])
                {
                    println!(
                        "crowd_source_pose map={} performance={performance} clip={name} samples={samples} duration={duration}",
                        self.template.map_name,
                    );
                    clips.push(MotionClip {
                        ordinal,
                        palettes,
                        duration: duration.into(),
                    });
                }
                clips.len() == limit
            },
        );
        clips
    }
}

pub(super) fn attach(body: &mut Baked, rig: Source, clips: Vec<MotionClip>) {
    if !clips.is_empty() {
        body.recoil = Some(Bank { rig, clips });
    }
}

// Reserve complete LOD sets, one variant across every eligible group
// before any second variant. Never evict ordinary poses or actor slots.
pub(in crate::crowd_billboards) fn reserve<'a>(
    actors: impl Iterator<Item = &'a mut ActorModel>,
    spare: usize,
) -> usize {
    let mut groups = Vec::new();
    for model in actors {
        let levels: Vec<_> = std::iter::once(&mut model.body)
            .chain(&mut model.other_lods)
            .collect();
        let ordinals = |level: &Baked| {
            level
                .recoil
                .iter()
                .flat_map(|b| b.clips.iter().map(|c| c.ordinal))
                .collect::<Vec<_>>()
        };
        let first = ordinals(levels[0]);
        let matching = levels.iter().all(|l| ordinals(l) == first);
        let width: usize = levels.iter().map(|l| l.uv.len()).sum();
        groups.push((levels, width, if matching { first.len() } else { 0 }, 0));
    }
    let mut used = 0;
    for variant in 0..VARIANT_LIMIT {
        for (_, width, count, admitted) in &mut groups {
            if variant < *count && *admitted == variant && used + *width <= spare {
                used += *width;
                *admitted += 1;
            }
        }
    }
    for (levels, _, _, count) in groups {
        for level in levels {
            if count == 0 {
                level.recoil = None;
            } else if let Some(bank) = &mut level.recoil {
                bank.clips.truncate(count);
            }
        }
    }
    used
}

struct Wave {
    start: f64,
    duration: f64,
    points: Vec<Vec3>,
}

fn in_range(points: &[Vec3], position: Vec3) -> bool {
    points
        .iter()
        .any(|p| position.distance_squared(*p) < RADIUS * RADIUS)
}

#[derive(Default, Resource)]
pub(in crate::crowd_billboards) struct History {
    segment: u64,
    last_tick: u64,
    groups: BTreeMap<usize, VecDeque<Wave>>,
}

impl History {
    fn advance(&mut self, segment: u64, tick: u64) {
        if self.segment != segment {
            self.groups.clear();
        } else if self.last_tick > tick {
            for waves in self.groups.values_mut() {
                waves.truncate(waves.partition_point(|w| w.start <= replay::seconds(tick)));
            }
        }
        self.segment = segment;
        self.last_tick = tick;
    }

    fn admit(&mut self, group: usize, wave: Wave) -> bool {
        let waves = self.groups.entry(group).or_default();
        if waves
            .back()
            .is_some_and(|prev| wave.start < prev.start + prev.duration)
        {
            return false;
        }
        if waves.len() == HISTORY_LIMIT {
            waves.pop_front();
        }
        waves.push_back(wave);
        true
    }

    pub(in crate::crowd_billboards) fn age(
        &self,
        clock: &CrowdClock,
        group: usize,
        position: Vec3,
    ) -> Option<f64> {
        if self.segment != clock.segment {
            return None;
        }
        let waves = self.groups.get(&group)?;
        let index = waves.partition_point(|w| w.start <= clock.seconds);
        let wave = waves.get(index.checked_sub(1)?)?;
        let age = clock.seconds - wave.start;
        (age < wave.duration && in_range(&wave.points, position)).then_some(age)
    }
}

pub(in crate::crowd_billboards) fn record(
    feed: Res<Feed>,
    driving: Res<crate::Driving>,
    prepared: Res<Prepared>,
    mut history: ResMut<History>,
) {
    let tick = driving.runtime.ticks;
    history.advance(driving.segment, tick);
    if feed.broadcasts().is_empty() {
        return;
    }
    // One broadcast can include several cars. The static-wall flag filters
    // audio only. Reserve a slot only where a placement is actually in range.
    let points: Vec<_> = feed
        .broadcasts()
        .iter()
        .map(|r| Vec3::from_array(r.position))
        .collect();
    let mut touched = BTreeMap::new();
    for row in prepared.rows.iter().chain(&prepared.skin_only) {
        if let Some(bank) = prepared.actors[row.material]
            .as_ref()
            .and_then(|m| m.body.recoil.as_ref())
            && in_range(&points, row.position)
        {
            touched.insert(row.material, bank);
        }
    }
    for (group, bank) in touched {
        let duration = bank.clips.iter().map(|c| c.duration).fold(0., f64::max);
        if history.admit(
            group,
            Wave {
                start: replay::seconds(tick),
                points: points.clone(),
                duration,
            },
        ) {
            println!(
                "crowd_recoil segment={} tick={tick} group={group} variants={} duration={duration:.3}",
                driving.segment,
                bank.clips.len()
            );
        }
    }
}

pub(super) struct Slot {
    handle: Handle<Mesh>,
    sample: Option<usize>,
}

impl Baked {
    pub(super) fn slots(&self, meshes: &mut Assets<Mesh>) -> Vec<Slot> {
        let n = self.recoil.as_ref().map_or(0, |b| b.clips.len());
        super::upload_frames(
            std::iter::repeat_n(&self.idle.frames[0], n),
            &self.uv,
            &self.indices,
            meshes,
        )
        .into_iter()
        .map(|handle| Slot {
            handle,
            sample: None,
        })
        .collect()
    }

    #[cfg(test)]
    pub(in crate::crowd_billboards) fn recoil_vertices(&self) -> usize {
        self.recoil
            .as_ref()
            .map_or(0, |b| b.clips.len() * self.uv.len())
    }
}

impl super::PoseMeshes {
    pub(in crate::crowd_billboards) fn response(
        &mut self,
        body: &Baked,
        age: f64,
        actor: usize,
        meshes: &mut Assets<Mesh>,
        stream: Option<&MeshStream>,
        position: Vec3,
    ) -> Option<Handle<Mesh>> {
        let bank = body.recoil.as_ref()?;
        let choice = actor % bank.clips.len();
        let clip = &bank.clips[choice];
        if !(0.0..clip.duration).contains(&age) {
            return None;
        }
        let index = (age / clip.duration * clip.palettes.len() as f64) as usize;
        let slot = self.recoil.get_mut(choice)?;
        if slot.sample != Some(index) {
            let mut frame = bank.rig.deform_palette(clip.palettes.get(index)?).ok()?;
            super::blend_frame(
                &mut frame,
                &body.idle,
                clip.duration as f32,
                index,
                clip.palettes.len(),
            );
            mesh_stream::replace_vertices(
                meshes,
                &slot.handle,
                frame.positions,
                frame.normals,
                stream,
                position,
            );
            slot.sample = Some(index);
        }
        Some(slot.handle.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn previous_impact_has_local_reach_and_a_bounded_slot_on_the_shown_clock() {
        let mut history = History::default();
        history.advance(5, 10);
        let wave = |tick| Wave {
            start: replay::seconds(tick),
            duration: 1.,
            points: vec![Vec3::ZERO, Vec3::X * 20.],
        };
        assert!(history.admit(2, wave(10)));
        assert!(!history.admit(2, wave(20)));
        assert!(history.admit(3, wave(20)));
        history.advance(5, 90);
        assert!(history.admit(2, wave(90)));
        let mut clock = CrowdClock {
            segment: 5,
            seconds: replay::seconds(10),
            replaying: true,
            ..default()
        };
        assert_eq!(history.age(&clock, 2, Vec3::X * 4.99), Some(0.));
        assert_eq!(history.age(&clock, 2, Vec3::X * 20.), Some(0.));
        assert_eq!(history.age(&clock, 2, Vec3::Y * 5.), None);
        assert_eq!(history.age(&clock, 3, Vec3::ZERO), None);
        clock.seconds += 1.01;
        assert_eq!(history.age(&clock, 2, Vec3::ZERO), None);
        clock.seconds = replay::seconds(91);
        assert!(history.age(&clock, 2, Vec3::ZERO).is_some());
        history.advance(5, 24);
        assert_eq!(history.age(&clock, 2, Vec3::ZERO), None);
        history.advance(6, 0);
        clock.seconds = replay::seconds(10);
        assert_eq!(history.age(&clock, 2, Vec3::ZERO), None);
    }
}
