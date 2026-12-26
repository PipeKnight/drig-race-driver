//! Regular spectator action slots. The shown clock, not the set of
//! visible meshes, determines who shares a clip (including after a seek).
use super::{Baked, Look, PoseSource, crowd_selected_clip, sample_clip_frame};
use crate::{crowd_billboards::appearance::draw, mesh_stream::MeshStream};
use bevy::prelude::*;
use std::{collections::BTreeMap, sync::Arc};

/// How late a spectator may enter a running clip. The original allows 0.1 s
/// (0x763A30), which skips up to three 30 Hz keys of the gesture in one frame
/// (row 492). One key hides the step; a later entrant waits in Base Idle for
/// the next clip, as it already does past the window.
const JOIN_WINDOW: f64 = 1. / 30.;
const MAX_SLOTS: usize = 63; // Placement +0x32, six bits, zero reserved.
// Bound a malformed or unusually large bank independently of the vertex
// budget. The largest installed group fits in one shared 8 MiB allocation.
const MAX_MATRICES: usize = (8 << 20) / size_of::<[f32; 16]>();

struct Take {
    ordinal: usize,
    duration: f64,
    // Sampled joint transforms, not deformed bodies. Include the last key
    // so the last fraction of a clip can interpolate up to its endpoint.
    palettes: Vec<Vec<[f32; 16]>>,
}

pub(super) struct Bank {
    slots: usize,
    takes: Vec<Take>,
}

impl Bank {
    pub(super) fn same_clips(&self, other: &Self) -> bool {
        self.slots == other.slots
            && self
                .takes
                .iter()
                .map(|t| (t.ordinal, t.duration))
                .eq(other.takes.iter().map(|t| (t.ordinal, t.duration)))
    }

    #[cfg(test)]
    pub(super) fn animated(&self) -> bool {
        self.takes
            .iter()
            .any(|t| t.palettes.windows(2).any(|p| p[0] != p[1]))
    }
}

impl PoseSource<'_, '_, '_, '_, '_, '_, '_, '_> {
    pub(super) fn actions(
        &self,
        previous: Option<&Baked>,
        channels: &crowd_selected_clip::BodyChannels,
    ) -> Option<Arc<Bank>> {
        if let Some(other) = previous
            && let Some(rig) = &other.rig
            && other.idle.channels == *channels
            && self.rig.same_palette(rig)
        {
            return other.actions.clone();
        }
        let slots = crate::crowd_billboards::field(&self.template.map_fields, "numRandomAnims")
            .ok()?
            .parse::<usize>()
            .ok()?;
        if !(1..=MAX_SLOTS).contains(&slots) {
            return None;
        }
        // The shipped race excitement starts at 1, with no decay, and
        // selects Action at the upper knot (see CROWD_ANIMATION_RESEARCH).
        let performance = crowd_selected_clip::performance_index("Action")?;
        let mut takes = Vec::new();
        let mut matrices = 0;
        let mut over_budget = false;
        self.visit_clips(
            performance,
            None,
            Some(channels),
            |ordinal, _, clip, first, duration, _| {
                // All installed body keys are on the 30 Hz bank grid. Use the
                // actual clip duration to avoid accumulating a rounded period.
                let count = (duration * 30.).round().max(1.) as usize;
                let palettes = (0..=count)
                    .map(|i| {
                        let t = first + duration * i as f32 / count as f32;
                        let palette = sample_clip_frame(clip, t, |channels| {
                            self.rig.sample_palette(self.prior, channels)
                        })?;
                        matrices += palette.len();
                        if matrices > MAX_MATRICES {
                            over_budget = true;
                            return Err("action palette budget exceeded".into());
                        }
                        Ok(palette)
                    })
                    .collect::<super::AnyResult<Vec<_>>>();
                if let Ok(palettes) = palettes {
                    takes.push(Take {
                        ordinal,
                        duration: duration.into(),
                        palettes,
                    });
                }
                over_budget
            },
        );
        if takes.is_empty() || over_budget {
            return None;
        }
        println!(
            "crowd_actions map={} slots={slots} clips={} matrices={matrices}",
            self.template.map_name,
            takes.len()
        );
        Some(Arc::new(Bank { slots, takes }))
    }
}

#[derive(Clone, Copy)]
struct Run {
    start: f64,
    end: f64,
    take: usize,
}

#[derive(Default)]
struct Lane(Vec<Run>);

impl Lane {
    fn at(&self, seconds: f64) -> Option<Run> {
        self.0
            .get(self.0.partition_point(|r| r.end <= seconds))
            .copied()
    }
}

struct Member {
    random: u32,
    lane: usize,
    since: f64,
    until: f64,
    waiting: bool,
}

impl Member {
    fn new(seed: u32) -> Self {
        Self {
            random: seed,
            lane: 0,
            since: 0.,
            until: 0.,
            waiting: false,
        }
    }
}

#[derive(Default)]
struct Group {
    random: u32,
    next: f64,
    lanes: Vec<Lane>,
    members: BTreeMap<usize, Member>,
}

#[derive(Default)]
pub(in crate::crowd_billboards) struct Schedule(BTreeMap<usize, Group>);

#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::crowd_billboards) struct Choice {
    lane: usize,
    take: usize,
    start: f64,
    phase: f64,
}

impl Choice {
    pub(super) fn lane(self) -> usize {
        self.lane
    }

    pub(super) fn join_deadline(self) -> f64 {
        self.start + JOIN_WINDOW
    }
}

impl Group {
    // One stream per group, drawn in time order, breaking ties by lane.
    // Adjacent integer seeds correlate the first clip across nearby lanes.
    fn advance(&mut self, bank: &Bank, seconds: f64) -> Option<()> {
        while seconds >= self.next {
            let mut next = f64::INFINITY;
            for lane in &mut self.lanes {
                let start = lane.0.last().map_or(0., |r| r.end);
                let end = if start == self.next {
                    // The shortest installed action takes over 42 hours
                    // of shown time to reach this history limit.
                    if lane.0.len() >= 65_536 {
                        return None;
                    }
                    let take = draw(&mut self.random, bank.takes.len());
                    let end = start + bank.takes[take].duration;
                    lane.0.push(Run { start, end, take });
                    end
                } else {
                    start
                };
                next = next.min(end);
            }
            self.next = next;
        }
        Some(())
    }

    fn choose(&mut self, bank: &Bank, group: usize, actor: usize, seconds: f64) -> Option<Choice> {
        // Scene-local CRT streams stand in for the unknown process stream.
        // Draw order cannot depend on the camera or on render frame rate.
        let seed = (group as u32 + 1).wrapping_mul(0x9e37_79b9);
        if self.lanes.is_empty() {
            self.random = seed;
            self.lanes.resize_with(bank.slots, Lane::default);
        }
        self.advance(bank, seconds)?;
        let init = || Member::new(seed ^ (actor as u32).wrapping_mul(0x85eb_ca6b));
        let member = self.members.entry(actor).or_insert_with(init);
        if seconds < member.since {
            *member = init();
        }
        // 0x763A30: an outgoing actor draws a candidate once. A late
        // join waits in Base Idle, retaining that candidate until it wraps.
        while seconds >= member.until {
            member.since = member.until;
            if !member.waiting {
                member.lane = draw(&mut member.random, bank.slots);
            }
            let target = self.lanes[member.lane].at(member.since)?;
            member.waiting = member.since >= target.start + JOIN_WINDOW;
            member.until = target.end;
        }
        if member.waiting {
            return None;
        }
        let run = self.lanes[member.lane].at(seconds)?;
        Some(Choice {
            lane: member.lane,
            take: run.take,
            start: run.start,
            phase: (seconds - run.start) / (run.end - run.start),
        })
    }
}

impl Schedule {
    pub(in crate::crowd_billboards) fn current(
        &mut self,
        body: &Baked,
        group: usize,
        actor: usize,
        position: Vec3,
        clock: &crate::crowd_billboards::CrowdClock,
        reactions: &super::recoil::History,
    ) -> (Option<Choice>, Option<f64>) {
        let mut action = |at: &crate::crowd_billboards::CrowdClock| {
            self.choose(body, group, actor, at.seconds)
                .filter(|&choice| !reactions.interrupted(at, group, position, actor, body, choice))
        };
        if let Some(start) = reactions.start(clock, group, position) {
            let age = clock.seconds - start;
            if body.reacting(age, actor) {
                // Reconstruct the outgoing slot immediately before the cue,
                // even if this actor was culled or drawn as a card at the time.
                let outgoing = if age < f64::from(super::ENTRY_SECONDS) {
                    action(&crate::crowd_billboards::CrowdClock {
                        seconds: start.next_down(),
                        ..*clock
                    })
                } else {
                    None
                };
                return (outgoing, Some(age));
            }
        }
        (action(clock), None)
    }

    pub(in crate::crowd_billboards) fn choose(
        &mut self,
        body: &Baked,
        group: usize,
        actor: usize,
        seconds: f64,
    ) -> Option<Choice> {
        let bank = body.actions.as_ref()?;
        if !seconds.is_finite() || seconds < 0. {
            return None;
        }
        self.0
            .entry(group)
            .or_default()
            .choose(bank, group, actor, seconds)
    }
}

pub(super) struct Slot {
    mesh: Handle<Mesh>,
    shown: Option<(Choice, Option<Look>)>,
}

impl Baked {
    pub(super) fn action_palette(&self, choice: Choice) -> Option<Vec<[f32; 16]>> {
        let take = self.actions.as_ref()?.takes.get(choice.take)?;
        Some(super::interpolate(&take.palettes, choice.phase))
    }

    pub(super) fn action_frame(&self, choice: Choice, look: Option<Look>) -> Option<super::VertexBuffers> {
        self.rig.as_ref()?.deform_palette(&self.looking(self.action_palette(choice)?, look)).ok()
    }

    pub(super) fn same_actions(&self, other: &Self) -> bool {
        match (&self.actions, &other.actions) {
            (Some(a), Some(b)) => a.same_clips(b),
            (None, None) => true,
            _ => false,
        }
    }

    #[cfg(test)]
    pub(in crate::crowd_billboards) fn action_shape(&self) -> (usize, usize) {
        (
            self.action_count(),
            self.actions.as_ref().map_or(0, |b| b.takes.len()),
        )
    }

    pub(super) fn action_count(&self) -> usize {
        self.actions.as_ref().map_or(0, |b| b.slots)
    }

    pub(super) fn action_slots(&self, assets: &mut Assets<Mesh>) -> Vec<Slot> {
        super::upload_frames(
            std::iter::repeat_n(&self.idle.frames[0], self.action_count()),
            &self.uv,
            &self.indices,
            assets,
        )
        .into_iter()
        .map(|mesh| Slot { mesh, shown: None })
        .collect()
    }
}

impl Baked {
    /// Camera flashes can select actors currently drawn as cards. Sample
    /// only the selected actor's pose, without publishing a mesh.
    pub(in crate::crowd_billboards) fn flash_hands(
        &self,
        seconds: f64,
        choice: Option<Choice>,
        recoil: Option<f64>,
        actor: usize,
    ) -> super::Hands {
        if let Some(hands) = recoil.and_then(|age| self.recoil_hands(age, actor, choice)) {
            return hands;
        }
        if let Some(palette) = choice.and_then(|choice| self.action_palette(choice))
            && let Some(rig) = &self.rig
        {
            return super::hands(rig, &palette);
        }
        let duration = f64::from(self.idle.duration);
        let phase = seconds.rem_euclid(duration) / duration;
        let count = self.idle.hands.len();
        self.idle.hands[((phase * count as f64) as usize).min(count - 1)]
    }
}

impl super::PoseMeshes {
    pub(in crate::crowd_billboards) fn action_pose(
        &mut self,
        body: &Baked,
        (choice, look): (Choice, Option<Look>),
        meshes: &mut Assets<Mesh>,
        stream: Option<&MeshStream>,
    ) -> Option<Handle<Mesh>> {
        let slot = self.actions.get_mut(choice.lane)?;
        if slot.shown != Some((choice, look)) {
            let key = super::PoseKey::Action(choice, look);
            self.ready.publish(meshes, &slot.mesh, key, stream, || body.action_frame(choice, look))?;
            slot.shown = Some((choice, look));
        }
        Some(slot.mesh.clone())
    }

    /// The mesh `action_pose` would write; `None` when it shows `choice`.
    pub(super) fn action_mesh(&self, choice: Choice, look: Option<Look>) -> Option<AssetId<Mesh>> {
        let slot = self.actions.get(choice.lane)?;
        (slot.shown != Some((choice, look))).then(|| slot.mesh.id())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bank() -> Bank {
        let takes = [1., 1.5, 2., 2.25]
            .into_iter()
            .enumerate()
            .map(|(ordinal, duration)| Take {
                ordinal,
                duration,
                palettes: Vec::new(),
            })
            .collect();
        Bank { slots: 3, takes }
    }

    #[test]
    fn a_late_entrant_skips_less_than_one_key() {
        let mut bank = bank();
        bank.slots = 1;
        for (elapsed, joins) in [(0.033, true), (1. / 30., false), (0.099, false)] {
            let mut group = Group::default();
            group.members.insert(
                1,
                Member {
                    until: elapsed,
                    ..Member::new(1)
                },
            );
            let choice = group.choose(&bank, 0, 1, elapsed);
            assert_eq!(choice.is_some(), joins);
            if let Some(pose) = choice {
                assert_eq!(Some(pose), group.choose(&bank, 0, 2, elapsed));
            }
        }
    }

    #[test]
    fn a_late_join_waits_for_the_chosen_lane_without_rerolling() {
        let bank = bank();
        let mut group = Group::default();
        for id in 0..96 {
            group.choose(&bank, 0, id, 0.).unwrap();
        }
        let actor = (0..96)
            .find(|&id| group.choose(&bank, 0, id, 1.01).is_none())
            .unwrap();
        let lane = group.members[&actor].lane;
        let until = group.members[&actor].until;
        assert!(group.choose(&bank, 0, actor, until - 0.001).is_none());
        let next = group.choose(&bank, 0, actor, until).unwrap();
        assert_eq!(next.lane, lane);
        assert_eq!(next.phase, 0.);
    }

    #[test]
    fn group_pose_is_independent_of_draw_order_absence_and_replay_seeks() {
        let bank = bank();
        let mut continuous = Group::default();
        let mut seeking = Group::default();
        let mut expected = Vec::new();
        for i in 0..=400 {
            let now = i as f64 / 20.;
            let poses = (0..48)
                .map(|id| continuous.choose(&bank, 7, id, now))
                .collect::<Vec<_>>();
            for pose in poses.iter().flatten() {
                assert!(
                    poses
                        .iter()
                        .flatten()
                        .all(|other| other.lane != pose.lane || other == pose)
                );
            }
            expected.push(poses);
        }
        for i in [355, 14, 14, 400, 0, 100, 4] {
            for id in (0..48).rev() {
                assert_eq!(
                    seeking.choose(&bank, 7, id, i as f64 / 20.),
                    expected[i][id]
                );
            }
        }
    }
}
