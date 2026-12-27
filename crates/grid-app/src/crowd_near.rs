//! Shared pose banks for nearby spectators and officials.
use crate::{
    crowd_population::{Prepared as Metadata, Template},
    crowd_pose::{Head, Look, PoseChannel, PosePolicy, Source, VertexBuffers},
    crowd_preview::{shader_texture, unique_texture},
    crowd_selected_clip::{self, BoundClip, ExplicitClipBinding},
};
use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use grid_formats::{mesh, pssg, scene, texture};
use grid_tools::crowd_selection::Library;
use std::{error::Error, path::Path, sync::Arc};

#[path = "crowd_near/actions.rs"]
pub(super) mod actions;
#[path = "crowd_near/budget.rs"]
mod budget;
#[path = "crowd_near/recoil.rs"]
pub(super) mod recoil;
#[path = "crowd_near/flag_bank.rs"]
pub(super) mod flag_bank;
#[path = "crowd_near/flag_rod.rs"]
pub(super) mod flag_rod;
pub(super) use budget::{MAX_FRAME_VERTICES as NEAR_FRAME_VERTEX_LIMIT, REGULAR_FRAME_VERTEX_LIMIT};

type AnyResult<T> = Result<T, Box<dyn Error>>;
const MAX_VARIANTS: usize = 24;

struct Clip {
    frames: Vec<VertexBuffers>,
    hands: Vec<Hands>,
    /// The joints of every frame, only for people who turn their heads.
    palettes: Arc<Vec<Vec<[f32; 16]>>>,
    duration: f32,
    raw_ordinal: usize,
    channels: crowd_selected_clip::BodyChannels,
}

pub(super) type Hands = [Option<Vec3>; 2];

fn hands(rig: &Source, palette: &[[f32; 16]]) -> Hands {
    [b"Bip_01 L Hand", b"Bip_01 R Hand"].map(|name| rig.joint_origin(palette, name))
}

pub(super) enum Motion {
    Standing,
    StandingIdle,
    Walking,
}

pub(super) struct Baked {
    idle: Clip,
    alternate_walk: Option<Clip>,
    rig: Option<Source>,
    /// Present for the maps with `hasHeadLook`.
    head: Option<Head>,
    actions: Option<Arc<actions::Bank>>,
    recoil: Option<recoil::Bank>,
    pub(super) diffuse: Vec<u8>,
    pub(super) tint: Vec<u8>,
    pub(super) foot_offset: Vec3,
    uv: Vec<[f32; 2]>,
    indices: Vec<u16>,
}

pub(super) struct PoseMeshes {
    idle: Cycle,
    alternate_walk: Option<Cycle>,
    actions: Vec<actions::Slot>,
    recoil: Vec<recoil::Slot>,
    ready: Ready,
}

/// What a pose mesh shows: the arguments its vertices follow from.
#[derive(Clone, Copy, Debug, PartialEq)]
enum PoseKey {
    /// Place within a walk or idle cycle, in frames.
    Cycle(f64, Option<Look>),
    Action(actions::Choice, Option<Look>),
    Response(f64, Option<actions::Choice>, Option<Look>),
}

/// Poses made ahead of the actor loop, by mesh (row 541). `None` is a pose
/// that could not be deformed.
#[derive(Default)]
struct Ready(bevy::platform::collections::HashMap<AssetId<Mesh>, (PoseKey, Option<crate::mesh_stream::Swap>)>);

impl Ready {
    /// Puts pose `key` on `mesh`: the one made ahead, or else `make`'s.
    /// `None` when the pose cannot be deformed; the mesh is then unchanged.
    fn publish(
        &mut self,
        assets: &mut Assets<Mesh>,
        mesh: &Handle<Mesh>,
        key: PoseKey,
        stream: Option<&crate::mesh_stream::MeshStream>,
        make: impl FnOnce() -> Option<VertexBuffers>,
    ) -> Option<()> {
        // Any publication makes a pose that was derived from the drawn mesh
        // stale, so the entry goes either way.
        if let Some((planned, swap)) = self.0.remove(&mesh.id())
            && planned == key
            && let Some(stream) = stream
        {
            swap?.publish(assets, mesh, stream);
            return Some(());
        }
        publish_frame(assets, mesh, make()?, stream);
        Some(())
    }
}

/// One pose to make on a worker thread.
pub(super) struct PoseJob<'a> {
    body: &'a Baked,
    mesh: AssetId<Mesh>,
    key: PoseKey,
    alternate: bool,
    actor: usize,
}

/// A made pose, for [`PoseMeshes::supply`].
pub(super) struct Made {
    mesh: AssetId<Mesh>,
    key: PoseKey,
    swap: Option<crate::mesh_stream::Swap>,
}

impl PoseJob<'_> {
    pub(super) fn run(&self, assets: &Assets<Mesh>) -> Made {
        let frame = match self.key {
            PoseKey::Cycle(at, look) => self.body.cycle_clip(self.alternate).map(|clip| self.body.cycle_frame(clip, at, look)),
            PoseKey::Action(choice, look) => self.body.action_frame(choice, look),
            PoseKey::Response(age, outgoing, look) => self.body.response_frame(age, self.actor, outgoing, look),
        };
        let swap = frame.map(|frame| {
            let centre = sort_centre(&frame);
            crate::mesh_stream::Swap::new(assets.get(self.mesh), frame.positions, frame.normals, centre)
        });
        Made { mesh: self.mesh, key: self.key, swap }
    }
}

/// How one actor is posed in a frame.
#[derive(Clone, Copy)]
pub(super) struct Posing {
    pub(super) choice: Option<actions::Choice>,
    pub(super) age: Option<f64>,
    pub(super) seconds: f64,
    pub(super) alternate: bool,
    /// Where the crowd looks; only a body with a [`Head`] follows it.
    pub(super) look: Option<Look>,
}

impl Clip {
    /// Place of `seconds` in the cycle, in frames.
    fn place(&self, seconds: f64) -> f64 {
        let duration = f64::from(self.duration);
        seconds.rem_euclid(duration) / duration * self.frames.len() as f64
    }

    fn blend(&self, at: f64) -> VertexBuffers {
        let count = self.frames.len();
        let i = (at as usize).min(count - 1);
        blend(&self.frames[i], &self.frames[(i + 1) % count], (at - i as f64) as f32)
    }
}

struct Cycle {
    meshes: Vec<Handle<Mesh>>,
    /// Place and look each mesh shows.
    shown: Vec<Option<(f64, Option<Look>)>>,
}

impl Cycle {
    /// The mesh for `seconds` and the place it is to show. A cycle of still
    /// frames has a mesh for each; any other streams through one mesh. All
    /// actors of one walk variant share its clock. A long idle or a slowed
    /// path must not hold one of the 48 samples for 0.2 s.
    fn target(&self, clip: &Clip, seconds: f64) -> (usize, f64) {
        let count = clip.frames.len();
        let t = clip.place(seconds);
        if self.meshes.len() == count {
            let frame = (t as usize).min(count - 1);
            (frame, frame as f64)
        } else {
            (0, t)
        }
    }

    fn show(
        &mut self,
        body: &Baked,
        (clip, seconds, look): (&Clip, f64, Option<Look>),
        assets: &mut Assets<Mesh>,
        stream: Option<&crate::mesh_stream::MeshStream>,
        ready: &mut Ready,
    ) -> &Handle<Mesh> {
        let (mesh, at) = self.target(clip, seconds);
        if self.shown[mesh] != Some((at, look)) {
            let key = PoseKey::Cycle(at, look);
            ready.publish(assets, &self.meshes[mesh], key, stream, || Some(body.cycle_frame(clip, at, look)));
            self.shown[mesh] = Some((at, look));
        }
        &self.meshes[mesh]
    }
}

impl PoseMeshes {
    /// Borrow an existing layout without advancing or publishing a pose.
    pub(super) fn warm_mesh(&self) -> Option<&Handle<Mesh>> {
        self.idle.meshes.first()
    }

    pub(super) fn cycle(
        &mut self,
        body: &Baked,
        (seconds, look): (f64, Option<Look>),
        alternate: bool,
        assets: &mut Assets<Mesh>,
        stream: Option<&crate::mesh_stream::MeshStream>,
    ) -> &Handle<Mesh> {
        if alternate
            && let (Some(walk), Some(clip)) = (&mut self.alternate_walk, &body.alternate_walk)
        {
            return walk.show(body, (clip, seconds, look), assets, stream, &mut self.ready);
        }
        self.idle.show(body, (&body.idle, seconds, look), assets, stream, &mut self.ready)
    }

    /// Shows one actor's pose and returns its mesh: the reaction, else the
    /// chosen action, else the walk or idle cycle.
    pub(super) fn pose(
        &mut self,
        body: &Baked,
        posing: Posing,
        actor: usize,
        assets: &mut Assets<Mesh>,
        stream: Option<&crate::mesh_stream::MeshStream>,
    ) -> Handle<Mesh> {
        let Posing { choice, age, seconds, alternate, .. } = posing;
        let look = posing.look.filter(|_| body.head.is_some());
        let streamed = if let Some(age) = age {
            self.response(body, (age, choice, look), actor, assets, stream)
        } else {
            choice.and_then(|choice| self.action_pose(body, (choice, look), assets, stream))
        };
        streamed.unwrap_or_else(|| self.cycle(body, (seconds, look), alternate, assets, stream).clone())
    }

    /// Drops poses made ahead that no actor took.
    pub(super) fn begin(&mut self) {
        self.ready.0.clear();
    }

    /// The pose the first actor posed so would publish, if its mesh does not
    /// show it yet and no job makes one for that mesh already.
    pub(super) fn plan<'a>(&mut self, body: &'a Baked, posing: Posing, actor: usize) -> Option<PoseJob<'a>> {
        let Posing { choice, age, seconds, alternate, .. } = posing;
        let look = posing.look.filter(|_| body.head.is_some());
        let mut alternate_clip = false;
        let (mesh, key) = if let Some(age) = age {
            (self.response_mesh(body, (age, choice, look), actor)?, PoseKey::Response(age, choice, look))
        } else if let Some(choice) = choice {
            (self.action_mesh(choice, look)?, PoseKey::Action(choice, look))
        } else {
            alternate_clip = alternate && self.alternate_walk.is_some() && body.alternate_walk.is_some();
            let cycle = if alternate_clip { self.alternate_walk.as_ref()? } else { &self.idle };
            let clip = body.cycle_clip(alternate_clip)?;
            let (mesh, at) = cycle.target(clip, seconds);
            if cycle.shown[mesh] == Some((at, look)) {
                return None;
            }
            (cycle.meshes[mesh].id(), PoseKey::Cycle(at, look))
        };
        if self.ready.0.contains_key(&mesh) {
            return None;
        }
        self.ready.0.insert(mesh, (key, None));
        Some(PoseJob { body, mesh, key, alternate: alternate_clip, actor })
    }

    pub(super) fn supply(&mut self, made: Made) {
        self.ready.0.insert(made.mesh, (made.key, made.swap));
    }
}

impl Baked {
    fn cycle_clip(&self, alternate: bool) -> Option<&Clip> {
        if alternate { self.alternate_walk.as_ref() } else { Some(&self.idle) }
    }

    /// The cycle at `at` frames, with the head turned to `look`.
    fn cycle_frame(&self, clip: &Clip, at: f64, look: Option<Look>) -> VertexBuffers {
        let mut frame = clip.blend(at);
        // Only what hangs from the head joint is skinned anew.
        let _ = look.and_then(|look| {
            let (rig, head) = self.rig.as_ref().zip(self.head.as_ref())?;
            let count = clip.palettes.len();
            let i = (at as usize).min(count.checked_sub(1)?);
            let mut palette = between(&clip.palettes[i], &clip.palettes[(i + 1) % count], (at - i as f64) as f32);
            head.turn(&mut palette, look);
            rig.deform_head(head, &palette, &mut frame).ok()
        });
        frame
    }

    /// A palette with the head turned to `look`.
    fn looking(&self, mut palette: Vec<[f32; 16]>, look: Option<Look>) -> Vec<[f32; 16]> {
        if let Some((head, look)) = self.head.as_ref().zip(look) {
            head.turn(&mut palette, look);
        }
        palette
    }

    pub(super) fn frame_vertices(&self) -> usize {
        (self.idle.frames.len()
            + self.action_count()
            + self
                .alternate_walk
                .as_ref()
                .map_or(0, |clip| clip.frames.len()))
            * self.uv.len()
    }

    /// Which way the body faces, from its hands, and how fast the lowest
    /// point of its soles moves along Z, metres a clip second (median).
    #[cfg(test)]
    pub(super) fn gait(&self, alternate: bool) -> Option<(Vec3, f32)> {
        let clip = self.cycle_clip(alternate)?;
        let across: Vec3 = clip.hands.iter().map(|[left, right]| right.unwrap() - left.unwrap()).sum();
        let step = clip.duration / clip.frames.len() as f32;
        let mut planted: Vec<_> = clip.frames.windows(2).map(|pair| {
            let both = pair[0].positions.iter().zip(&pair[1].positions);
            let (a, b) = both.min_by(|p, q| (p.0[1] + p.1[1]).total_cmp(&(q.0[1] + q.1[1]))).unwrap();
            (b[2] - a[2]) / step
        }).collect();
        planted.sort_by(f32::total_cmp);
        Some((Vec3::Y.cross(across).normalize(), planted[planted.len() / 2]))
    }

    /// Whether this person turns the head; checks the joint and the turn.
    #[cfg(test)]
    pub(super) fn check_head(&self) -> bool {
        let Some((head, rig)) = self.head.as_ref().zip(self.rig.as_ref()) else { return false };
        let rest = &self.idle.palettes[0];
        let [front, up] = head.faces(rest);
        println!("head front={front:.2} up={up:.2}");
        assert!(front.z > 0.5 && up.y > 0.5, "{front} {up}");
        // To the side the clip does not look at.
        let towards = Vec3::new(-0.6 * front.x.signum(), -0.2, 1.).normalize();
        let mut palette = rest.clone();
        head.turn(&mut palette, Look { towards, weight: 1. });
        let [front, up] = head.faces(&palette);
        assert!(front.abs_diff_eq(towards, 1e-3) && up.y > 0.9, "{front} {up}");
        // The body below the neck stays.
        let (a, b) = (rig.deform_palette(rest).unwrap(), rig.deform_palette(&palette).unwrap());
        let moved = |i: &usize| a.positions[*i] != b.positions[*i];
        let count = (0..a.positions.len()).filter(moved).count();
        assert!(count > 0 && count < a.positions.len(), "{count} of {}", a.positions.len());
        let far = (0..a.positions.len()).map(|i| Vec3::from(a.positions[i]).distance(b.positions[i].into())).fold(0., f32::max);
        assert!((0.03..0.4).contains(&far), "{far}");
        // Skinning the head alone gives what skinning everything gives.
        let mut only = rig.deform_palette(rest).unwrap();
        rig.deform_head(head, &palette, &mut only).unwrap();
        assert_eq!((only.positions, only.normals), (b.positions.clone(), b.normals.clone()));
        // Idle frames with and without a look agree when nothing turns.
        let still = self.cycle_frame(&self.idle, 0., Some(Look { towards, weight: 0. }));
        assert!(still.positions.iter().zip(&a.positions).all(|(a, b)| Vec3::from(*a).distance((*b).into()) < 1e-4));
        true
    }

    #[cfg(test)]
    pub(super) fn has_animated_idle(&self) -> bool {
        self.idle
            .frames
            .windows(2)
            .any(|pair| pair[0].positions != pair[1].positions)
    }

    #[cfg(test)]
    pub(super) fn has_animated_action(&self) -> bool {
        self.actions.as_ref().is_some_and(|bank| bank.animated())
            || self.alternate_walk.as_ref().is_some_and(|clip| {
                clip.frames
                    .windows(2)
                    .any(|pair| pair[0].positions != pair[1].positions)
            })
    }

    pub(super) fn meshes(&self, assets: &mut Assets<Mesh>) -> PoseMeshes {
        let mut cycle = |clip: &Clip| {
            // Keep the tiny Base Idle stills as separate handles. Animated
            // cycles retain the bounded CPU samples and stream one mesh.
            let frames = if clip.frames.len() <= 2 {
                &clip.frames[..]
            } else {
                &clip.frames[..1]
            };
            Cycle {
                meshes: upload_frames(frames.iter(), &self.uv, &self.indices, assets),
                shown: (0..frames.len()).map(|frame| Some((frame as f64, None))).collect(),
            }
        };
        let idle = cycle(&self.idle);
        let alternate_walk = self.alternate_walk.as_ref().map(cycle);
        PoseMeshes {
            actions: self.action_slots(assets),
            recoil: self.slots(assets),
            idle,
            alternate_walk,
            ready: Ready::default(),
        }
    }
}

pub(super) fn upload_frames<'a>(
    frames: impl Iterator<Item = &'a VertexBuffers>,
    uv: &[[f32; 2]],
    indices: &[u16],
    assets: &mut Assets<Mesh>,
) -> Vec<Handle<Mesh>> {
    frames
        .map(|frame| {
            let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
            mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, frame.positions.clone());
            mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, frame.normals.clone());
            mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv.to_vec());
            mesh.insert_indices(Indices::U16(indices.to_vec()));
            assets.add(mesh)
        })
        .collect()
}

pub(super) fn publish_blend(
    assets: &mut Assets<Mesh>,
    mesh: &Handle<Mesh>,
    a: &VertexBuffers,
    b: &VertexBuffers,
    weight: f32,
    stream: Option<&crate::mesh_stream::MeshStream>,
) {
    publish_frame(assets, mesh, blend(a, b, weight), stream);
}

fn blend(a: &VertexBuffers, b: &VertexBuffers, weight: f32) -> VertexBuffers {
    let mut frame = VertexBuffers {
        positions: b.positions.clone(),
        normals: b.normals.clone(),
    };
    mix_frame(&mut frame, a, weight);
    frame
}

pub(super) fn publish_frame(
    assets: &mut Assets<Mesh>,
    mesh: &Handle<Mesh>,
    frame: VertexBuffers,
    stream: Option<&crate::mesh_stream::MeshStream>,
) {
    let centre = sort_centre(&frame);
    crate::mesh_stream::replace_vertices(
        assets,
        mesh,
        frame.positions,
        frame.normals,
        stream,
        centre,
    );
}

fn sort_centre(frame: &VertexBuffers) -> Vec3 {
    // Every actor that shares the mesh applies its own world transform.
    // The sort centre must stay in the local coordinates of the pose.
    let (min, max) = frame.positions.iter().fold(
        (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)),
        |(lo, hi), &p| (lo.min(p.into()), hi.max(p.into())),
    );
    (min + max) * 0.5
}

pub(super) fn bake(
    root: &Path,
    template: &Template,
    metadata: &Metadata<'_, '_, '_, '_>,
    library: &Library<'_>,
    bank: &pssg::Tree<'_>,
    motion: Motion,
) -> AnyResult<Option<Baked>> {
    Ok(bake_modifiers(root, template, metadata, library, bank, motion, None)?.pop())
}

pub(super) fn bake_standing(
    root: &Path,
    template: &Template,
    metadata: &Metadata<'_, '_, '_, '_>,
    library: &Library<'_>,
    bank: &pssg::Tree<'_>,
    slots: usize,
) -> AnyResult<Vec<Baked>> {
    bake_modifiers(root, template, metadata, library, bank, Motion::Standing, Some(slots))
}

fn bake_modifiers(
    root: &Path,
    template: &Template,
    metadata: &Metadata<'_, '_, '_, '_>,
    library: &Library<'_>,
    bank: &pssg::Tree<'_>,
    motion: Motion,
    standing_slots: Option<usize>,
) -> AnyResult<Vec<Baked>> {
    let Some(resource) = &template.mesh else {
        return Ok(Vec::new());
    };
    let bytes = grid_formats::game_fs::read(grid_tools::install::resolve_case(root, &resource.relative_path))?;
    let geometry = pssg::read_tree(&bytes)?;
    let catalogue = mesh::read_object_meshes(&geometry)?;

    // The skin's own modifiers supply the body detail variants. The regular
    // standing loader retains the coarser authored suffix after sorting.
    let skins: Vec<_> = (0..geometry.nodes.len())
        .filter(|&node| geometry.name(node) == b"SKINNODE")
        .collect();
    let [skin] = skins.as_slice() else {
        return Ok(Vec::new());
    };
    let skin_id = geometry.string(*skin, b"id")?;
    let skin = scene::read_skin(&geometry, &catalogue, skin_id)?;
    let mut rigs: Vec<_> = skin.instances.iter()
        .filter_map(|&(modifier, _, _)| Source::read(&geometry, skin_id, modifier).ok())
        .collect();
    rigs.sort_by_key(|rig| std::cmp::Reverse(rig.indices.len()));
    let Some(anchor_rig) = rigs.first() else { return Ok(Vec::new()) };
    let policy = PosePolicy::AbsoluteLocalChannelsIgnoringSourceDelta { mirrored: false };
    let foot_offset = foot_offset(&anchor_rig.sample(&anchor_rig.saved_locals(), &[], policy)?)?;
    if let Some(slots) = standing_slots {
        if slots == 0 || slots > rigs.len() || rigs.len() != skin.instances.len()
            || rigs.windows(2).any(|pair| pair[0].indices.len() == pair[1].indices.len())
        {
            return Ok(Vec::new());
        }
        rigs.drain(..rigs.len() - slots);
    } else {
        rigs.truncate(1);
    }
    let mut bakes = Vec::with_capacity(rigs.len());
    for rig in rigs {
        let Some(bake) = bake_rig(
            &geometry,
            rig,
            metadata,
            template,
            library,
            bank,
            &motion,
            foot_offset,
            bakes.first(),
        )?
        else {
            return Ok(Vec::new());
        };
        if let Some(first) = bakes.first()
            && !bake.same_actions(first)
        {
            // The caller can still use the single-detail fallback.
            return Ok(Vec::new());
        }
        bakes.push(bake);
    }
    Ok(bakes)
}

#[allow(clippy::too_many_arguments)]
fn bake_rig(
    geometry: &pssg::Tree<'_>,
    rig: Source,
    metadata: &Metadata<'_, '_, '_, '_>,
    template: &Template,
    library: &Library<'_>,
    bank: &pssg::Tree<'_>,
    motion: &Motion,
    foot_offset: Vec3,
    previous: Option<&Baked>,
) -> AnyResult<Option<Baked>> {
    let prior = rig.saved_locals();

    let texture_bindings = grid_formats::material::read_texture_bindings(geometry)?;
    let diffuse_id = shader_texture(&texture_bindings, &rig.material_shader, b"TDiffuseAlphaMap")?;
    let tint_id = shader_texture(&texture_bindings, &rig.material_shader, b"TTintMap")?;
    let textures = texture::read_named(geometry, &[diffuse_id, tint_id])?;
    let diffuse = unique_texture(&textures, diffuse_id)?.validated_dds().0;
    let tint = unique_texture(&textures, tint_id)?.validated_dds().0;

    let pose_source = PoseSource {
        metadata,
        template,
        library,
        bank,
        rig: &rig,
        prior: &prior,
    };
    let sample = |performance, require_motion, exclude| {
        pose_source.sample(performance, require_motion, exclude)
    };
    let Some(mut idle) = sample(2, matches!(motion, Motion::Walking), None) else {
        return Ok(None);
    };
    // The detail levels of one person share the joints.
    if let Some(first) = previous && first.idle.palettes == idle.palettes {
        idle.palettes = first.idle.palettes.clone();
    }
    let (actions, alternate_walk) = match motion {
        Motion::Standing => (pose_source.actions(previous, &idle.channels), None),
        Motion::StandingIdle => (None, None),
        Motion::Walking => (None, sample(2, true, Some(idle.raw_ordinal))),
    };
    let clips = pose_source.reactions(motion, idle.raw_ordinal);
    // 0x75BDF2 reads the attribute; the clips' own `headlookat` is set on
    // every one of the 184 installed clips.
    let head = turns_head(template).then(|| rig.head()).flatten();
    let keep_rig = actions.is_some() || !clips.is_empty() || head.is_some();
    let mut rig = rig;
    let uv = std::mem::take(&mut rig.uv);
    let indices = std::mem::take(&mut rig.indices);
    Ok(Some(Baked {
        recoil: recoil::Bank::new(clips, &rig),
        rig: keep_rig.then_some(rig),
        head,
        idle,
        alternate_walk,
        actions,
        diffuse,
        tint,
        foot_offset,
        uv,
        indices,
    }))
}

/// Whether the people of this map look at passing cars.
fn turns_head(template: &Template) -> bool {
    crate::crowd_billboards::field(&template.map_fields, "hasHeadLook").is_ok_and(|value| value == "1")
}

fn foot_offset(neutral: &VertexBuffers) -> AnyResult<Vec3> {
    let min = neutral
        .positions
        .iter()
        .copied()
        .map(Vec3::from_array)
        .fold(Vec3::splat(f32::INFINITY), Vec3::min);
    let max = neutral
        .positions
        .iter()
        .copied()
        .map(Vec3::from_array)
        .fold(Vec3::splat(f32::NEG_INFINITY), Vec3::max);
    let foot_offset = Vec3::new(-(min.x + max.x) * 0.5, -min.y, -(min.z + max.z) * 0.5);
    if !foot_offset.is_finite() {
        return Err("invalid source spectator mesh anchor".into());
    }
    Ok(foot_offset)
}

fn sample_clip_frame<T>(
    clip: &BoundClip<'_>,
    coordinate: f32,
    sample: impl FnOnce(&[PoseChannel<'_>]) -> AnyResult<T>,
) -> AnyResult<T> {
    let samples = clip.sample(coordinate)?;
    let channels: Vec<_> = samples
        .iter()
        .map(|channel| PoseChannel {
            target: channel.target.as_bytes(),
            kind: channel.kind,
            raw: channel.raw,
        })
        .collect();
    sample(&channels)
}

struct PoseSource<'r, 'lib, 'tree, 'm, 'p, 'layout, 'd, 'def> {
    metadata: &'m Metadata<'p, 'layout, 'd, 'def>,
    template: &'m Template,
    library: &'r Library<'lib>,
    bank: &'r pssg::Tree<'tree>,
    rig: &'r Source,
    prior: &'r [[f32; 16]],
}

impl PoseSource<'_, '_, '_, '_, '_, '_, '_, '_> {
    fn sample(
        &self,
        performance: u32,
        require_motion: bool,
        exclude: Option<usize>,
    ) -> Option<Clip> {
        let mut result = None;
        self.visit_clips(performance, exclude, None, |ordinal, name, clip, left, duration, count| {
            let mut origins = Vec::with_capacity(count);
            let mut palettes = Vec::new();
            let frames = (0..count)
                .map(|i| -> AnyResult<VertexBuffers> {
                    let coordinate = left + duration * i as f32 / count as f32;
                    sample_clip_frame(clip, coordinate, |channels| {
                        let palette = self.rig.sample_palette(self.prior, channels)?;
                        origins.push(hands(self.rig, &palette));
                        let frame = self.rig.deform_palette(&palette);
                        if turns_head(self.template) {
                            palettes.push(palette);
                        }
                        frame
                    })
                })
                .collect::<AnyResult<Vec<_>>>();
            if let Ok(frames) = frames
                && (!require_motion
                    || frames
                        .windows(2)
                        .any(|pair| pair[0].positions != pair[1].positions))
            {
                println!(
                    "crowd_source_pose map={} performance={performance} clip={} samples={} duration={duration}",
                    self.template.map_name,
                    name,
                    frames.len()
                );
                result = Some(Clip {
                    frames,
                    hands: origins,
                    palettes: Arc::new(palettes),
                    duration,
                    raw_ordinal: ordinal,
                    channels: clip.body_channels(),
                });
            }
            result.is_some()
        });
        result
    }

    // Both ordinary bakes and streamed reactions must resolve the same
    // variant and binding on every detail level.
    fn visit_clips(
        &self,
        performance: u32,
        exclude: Option<usize>,
        body: Option<&crowd_selected_clip::BodyChannels>,
        mut visit: impl FnMut(usize, &str, &BoundClip<'_>, f32, f32, usize) -> bool,
    ) {
        let mut random = 1u32;
        let mut draw = || {
            random = random.wrapping_mul(214_013).wrapping_add(2_531_011);
            (random >> 16) & 0x7fff
        };
        let mut attempted = std::collections::BTreeSet::new();
        for variant in 0..MAX_VARIANTS {
            // The ordinary Action branch has one uniform choice. Enumerate
            // its children in file order; repeated random draws miss clips.
            let mut select = || {
                if body.is_some() {
                    variant as u32
                } else {
                    draw()
                }
            };
            let Ok(Some(selected)) = crowd_selected_clip::select_template(
                self.metadata,
                self.template,
                self.library,
                Some(performance),
                &mut select,
            ) else {
                continue;
            };
            if exclude == Some(selected.raw_ordinal)
                || !attempted.insert(selected.raw_ordinal)
                || selected.candidate.mirrored
            {
                continue;
            }
            let bind = ExplicitClipBinding {
                raw_ordinal: selected.raw_ordinal,
                clip_id: selected.candidate.raw_name.as_bytes(),
            };
            let Ok(clip) = BoundClip::read_channels(&selected, bind, self.bank, body) else {
                continue;
            };
            let Ok((left, right)) = clip.key_range() else {
                continue;
            };
            let duration = right - left;
            let Some(count) = budget::frame_count(duration) else {
                continue;
            };
            if visit(selected.raw_ordinal, selected.candidate.raw_name, &clip, left, duration, count) {
                break;
            }
        }
    }
}

fn interpolate(palettes: &[Vec<[f32; 16]>], phase: f64) -> Vec<[f32; 16]> {
    let last = palettes.len() - 1;
    let t = phase * last as f64;
    let i = (t as usize).min(last - 1);
    between(&palettes[i], &palettes[i + 1], (t - i as f64) as f32)
}

fn between(a: &[[f32; 16]], b: &[[f32; 16]], weight: f32) -> Vec<[f32; 16]> {
    a.iter()
        .zip(b)
        .map(|(a, b)| std::array::from_fn(|j| a[j] + weight * (b[j] - a[j])))
        .collect()
}

const ENTRY_SECONDS: f32 = 0.2;

fn blend_sample(idle: &Clip, duration: f32, seconds: f32) -> (usize, f32) {
    let blend_duration = ENTRY_SECONDS.min(duration * 0.25);
    let weight = (seconds.min(duration - seconds) / blend_duration).min(1.);
    let coordinate = seconds.rem_euclid(idle.duration) / idle.duration;
    (
        ((coordinate * idle.frames.len() as f32) as usize).min(idle.frames.len() - 1),
        weight,
    )
}

fn mix_frame(frame: &mut VertexBuffers, base: &VertexBuffers, weight: f32) {
    for (action, idle) in frame.positions.iter_mut().zip(&base.positions) {
        *action = Vec3::from_array(*idle)
            .lerp(Vec3::from_array(*action), weight)
            .to_array();
    }
    for (action, idle) in frame.normals.iter_mut().zip(&base.normals) {
        *action = Vec3::from_array(*idle)
            .lerp(Vec3::from_array(*action), weight)
            .normalize_or_zero()
            .to_array();
    }
}
