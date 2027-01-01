//! Close standing actors share one streamed pose per rig, detail and
//! reaction variant. Keep joint palettes, not a second full bank of meshes.
use super::{Baked, Look, Motion, PoseSource, actions::Choice, sample_clip_frame};
use crate::{
    crowd_billboards::{ActorModel, CrowdClock, Prepared},
    crowd_recoil::Feed,
    crowd_selected_clip,
    mesh_stream::MeshStream,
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
    clips: Vec<MotionClip>,
    joints: crate::crowd_pose::JointBlend,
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
            None,
            |ordinal, name, clip, first, duration, samples| {
                let palettes = (0..samples)
                    .map(|i| {
                        // Bounded like the other poses, with the final key
                        // included for interpolation through the release.
                        let coordinate = first + duration * i as f32 / (samples - 1) as f32;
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

impl Bank {
    pub(super) fn new(clips: Vec<MotionClip>, rig: &crate::crowd_pose::Source) -> Option<Self> {
        (!clips.is_empty()).then(|| Self {
            clips,
            joints: rig.joint_blend(),
        })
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
        let width: usize = levels
            .iter()
            .map(|l| l.response_stride() * l.uv.len())
            .sum();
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
                if level.actions.is_none() && level.head.is_none() {
                    level.rig = None;
                }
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

    pub(super) fn start(&self, clock: &CrowdClock, group: usize, position: Vec3) -> Option<f64> {
        if self.segment != clock.segment {
            return None;
        }
        let waves = self.groups.get(&group)?;
        let index = waves.partition_point(|w| w.start <= clock.seconds);
        let wave = waves.get(index.checked_sub(1)?)?;
        let age = clock.seconds - wave.start;
        (age < wave.duration && in_range(&wave.points, position)).then_some(wave.start)
    }

    /// Only waves overlapping this particular run can keep a returning
    /// actor in Base Idle. Query the shown clock, also after a replay seek.
    pub(in crate::crowd_billboards) fn interrupted(
        &self,
        clock: &CrowdClock,
        group: usize,
        position: Vec3,
        actor: usize,
        body: &Baked,
        choice: super::actions::Choice,
    ) -> bool {
        let Some(bank) = &body.recoil else {
            return false;
        };
        let duration = bank.clips[actor % bank.clips.len()].duration;
        self.missed_join(clock, group, position, duration, choice.join_deadline())
    }

    fn missed_join(
        &self,
        clock: &CrowdClock,
        group: usize,
        position: Vec3,
        duration: f64,
        deadline: f64,
    ) -> bool {
        let Some(waves) = self.groups.get(&group) else {
            return false;
        };
        let until = waves.partition_point(|wave| wave.start <= clock.seconds);
        self.segment == clock.segment
            && waves
                .range(..until)
                .rev()
                .take_while(|wave| wave.start + duration >= deadline)
                .any(|wave| in_range(&wave.points, position))
    }
}

pub(in crate::crowd_billboards) fn record(
    mut feed: ResMut<Feed>,
    driving: Res<crate::Driving>,
    prepared: Res<Prepared>,
    mut history: ResMut<History>,
) {
    let tick = driving.runtime.ticks;
    history.advance(driving.segment, tick);
    // A saved race brings all of its waves; the shown clock picks one.
    let saved = feed.bypass_change_detection().take_saved();
    for wave in saved.chunk_by(|a, b| a.0 == b.0) {
        let points = wave.iter().map(|(_, p)| Vec3::from_array(*p)).collect();
        admit(&mut history, &prepared, driving.segment, wave[0].0, points);
    }
    if !feed.broadcasts().is_empty() {
        let points = feed.broadcasts().iter().map(|r| Vec3::from_array(r.position)).collect();
        admit(&mut history, &prepared, driving.segment, tick, points);
    }
}

fn admit(history: &mut History, prepared: &Prepared, segment: u64, tick: u64, points: Vec<Vec3>) {
    // One broadcast can include several cars. The static-wall flag filters
    // audio only. Reserve a slot only where a placement is actually in range.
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
                "crowd_recoil segment={segment} tick={tick} group={group} variants={} duration={duration:.3}",
                bank.clips.len()
            );
        }
    }
}

/// Age of the reaction, the gesture it broke off and where the head looks.
pub(super) type Sample = (f64, Option<Choice>, Option<Look>);

pub(super) struct Slot {
    handle: Handle<Mesh>,
    sample: Option<Sample>,
}

impl Baked {
    // Each variant needs a shared mesh plus one entry per interrupted
    // action lane. After the crossfade only the shared mesh is updated.
    fn response_stride(&self) -> usize {
        1 + self.action_count()
    }

    fn response_slot(&self, age: f64, outgoing: Option<Choice>, actor: usize) -> Option<usize> {
        let (choice, _) = self.recoil_sample(age, actor)?;
        Some(choice * self.response_stride() + outgoing.map_or(0, |c| 1 + c.lane()))
    }

    pub(super) fn reacting(&self, age: f64, actor: usize) -> bool {
        self.recoil_sample(age, actor).is_some()
    }

    fn recoil_sample(&self, age: f64, actor: usize) -> Option<(usize, &MotionClip)> {
        let bank = self.recoil.as_ref()?;
        let choice = actor % bank.clips.len();
        let clip = &bank.clips[choice];
        if !(0.0..clip.duration).contains(&age) {
            return None;
        }
        Some((choice, clip))
    }

    fn response_palette(
        &self,
        clip: &MotionClip,
        age: f64,
        outgoing: Option<Choice>,
    ) -> (Vec<[f32; 16]>, usize, f32) {
        let mut palette = super::interpolate(&clip.palettes, age / clip.duration);
        let (base, weight) = super::blend_sample(&self.idle, clip.duration as f32, age as f32);
        if weight < 1.
            && age < clip.duration * 0.5
            && let Some(from) = outgoing.and_then(|choice| self.action_palette(choice))
            && let Some(bank) = &self.recoil
        {
            // Rotating each limb about its parent avoids collapsing a raised
            // arm onto the torso part way through a vertex-space blend.
            bank.joints.apply(&from, &mut palette, weight);
            return (palette, base, 1.);
        }
        (palette, base, weight)
    }

    pub(super) fn response_frame(
        &self,
        age: f64,
        actor: usize,
        outgoing: Option<Choice>,
        look: Option<Look>,
    ) -> Option<super::VertexBuffers> {
        let (_, clip) = self.recoil_sample(age, actor)?;
        let (palette, base, weight) = self.response_palette(clip, age, outgoing);
        let mut frame = self.rig.as_ref()?.deform_palette(&self.looking(palette, look)).ok()?;
        if weight < 1. {
            super::mix_frame(&mut frame, &self.cycle_frame(&self.idle, base as f64, look), weight);
        }
        Some(frame)
    }

    pub(super) fn recoil_hands(
        &self,
        age: f64,
        actor: usize,
        outgoing: Option<Choice>,
    ) -> Option<super::Hands> {
        let (_, clip) = self.recoil_sample(age, actor)?;
        let (palette, base, weight) = self.response_palette(clip, age, outgoing);
        let posed = super::hands(self.rig.as_ref()?, &palette);
        if weight == 1. {
            return Some(posed);
        }
        Some(std::array::from_fn(|i| {
            Some(self.idle.hands[base][i]?.lerp(posed[i]?, weight))
        }))
    }

    pub(super) fn slots(&self, meshes: &mut Assets<Mesh>) -> Vec<Slot> {
        let n = self
            .recoil
            .as_ref()
            .map_or(0, |b| b.clips.len() * self.response_stride());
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
        self.recoil.as_ref().map_or(0, |b| {
            b.clips.len() * self.response_stride() * self.uv.len()
        })
    }
}

impl super::PoseMeshes {
    pub(in crate::crowd_billboards) fn response(
        &mut self,
        body: &Baked,
        sample: Sample,
        actor: usize,
        meshes: &mut Assets<Mesh>,
        stream: Option<&MeshStream>,
    ) -> Option<Handle<Mesh>> {
        let (age, outgoing, look) = sample;
        let slot = self.recoil.get_mut(body.response_slot(age, outgoing, actor)?)?;
        if slot.sample != Some(sample) {
            let key = super::PoseKey::Response(age, outgoing, look);
            let make = || body.response_frame(age, actor, outgoing, look);
            self.ready.publish(meshes, &slot.handle, key, stream, make)?;
            slot.sample = Some(sample);
        }
        Some(slot.handle.clone())
    }

    /// The mesh `response` would write; `None` when it shows that sample.
    pub(super) fn response_mesh(
        &self,
        body: &Baked,
        sample: Sample,
        actor: usize,
    ) -> Option<AssetId<Mesh>> {
        let slot = self.recoil.get(body.response_slot(sample.0, sample.1, actor)?)?;
        (slot.sample != Some(sample)).then(|| slot.handle.id())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recoil_release_uses_the_actor_clip_and_the_shown_run_on_rewind() {
        let mut history = History::default();
        history.advance(3, 500);
        for (start, centre) in [(1., Vec3::ZERO), (4., Vec3::X * 40.)] {
            assert!(history.admit(
                2,
                Wave {
                    start,
                    duration: 2.,
                    points: vec![centre]
                }
            ));
        }
        let missed = |seconds, segment, position, duration, deadline| {
            let clock = CrowdClock {
                seconds,
                segment,
                replaying: true,
                ..default()
            };
            history.missed_join(&clock, 2, position, duration, deadline)
        };
        // The group is occupied until 3, but these actors finish at 2 and 2.5.
        assert!(!missed(2.6, 3, Vec3::ZERO, 1., 2.5));
        assert!(missed(2.6, 3, Vec3::ZERO, 1.5, 2.5));
        assert!(!missed(5., 3, Vec3::ZERO, 1.5, 4.1));
        assert!(!missed(0.9, 3, Vec3::ZERO, 1.5, 0.1));
        assert!(!missed(2.6, 4, Vec3::ZERO, 1.5, 2.5));
        assert!(missed(2.6, 3, Vec3::ZERO, 1.5, 2.5));
    }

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
        assert_eq!(
            history.start(&clock, 2, Vec3::X * 4.99),
            Some(clock.seconds)
        );
        assert_eq!(history.start(&clock, 2, Vec3::X * 20.), Some(clock.seconds));
        assert_eq!(history.start(&clock, 2, Vec3::Y * 5.), None);
        assert_eq!(history.start(&clock, 3, Vec3::ZERO), None);
        clock.seconds += 1.01;
        assert_eq!(history.start(&clock, 2, Vec3::ZERO), None);
        clock.seconds = replay::seconds(91);
        assert_eq!(
            history.start(&clock, 2, Vec3::ZERO),
            Some(replay::seconds(90))
        );
        history.advance(5, 24);
        assert_eq!(history.start(&clock, 2, Vec3::ZERO), None);
        history.advance(6, 0);
        clock.seconds = replay::seconds(10);
        assert_eq!(history.start(&clock, 2, Vec3::ZERO), None);
    }
}
