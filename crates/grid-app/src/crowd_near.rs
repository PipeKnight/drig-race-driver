//! Baked ordinary source clip poses for nearby spectators.
use crate::{
    crowd_population::{Prepared as Metadata, Template},
    crowd_pose::{PoseChannel, PosePolicy, Source, VertexBuffers},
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
use std::{error::Error, path::Path};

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
    duration: f32,
    raw_ordinal: usize,
}

pub(super) enum Motion {
    Standing,
    StandingIdle,
    Walking,
}

pub(super) struct Baked {
    idle: Clip,
    action: Option<Clip>,
    recoil: Option<recoil::Bank>,
    pub(super) diffuse: Vec<u8>,
    pub(super) tint: Vec<u8>,
    pub(super) foot_offset: Vec3,
    uv: Vec<[f32; 2]>,
    indices: Vec<u16>,
}

pub(super) struct PoseMeshes {
    idle: Vec<Handle<Mesh>>,
    idle_duration: f64,
    action: Vec<Handle<Mesh>>,
    action_duration: f64,
    recoil: Vec<recoil::Slot>,
}

impl PoseMeshes {
    /// Stagger authored cheers. The cycle starts at an idle-loop boundary so
    /// the baked pose blend lands on the same idle timeline before and after.
    pub(super) fn frame(&self, seconds: f64, actor_phase: f64) -> &Handle<Mesh> {
        let interval = ((self.action_duration + 8.0) / self.idle_duration)
            .ceil()
            .max(1.0)
            * self.idle_duration;
        let phase = (seconds + interval * actor_phase).rem_euclid(interval);
        let (frames, duration, coord) = if !self.action.is_empty() && phase < self.action_duration {
            (&self.action, self.action_duration, phase)
        } else {
            (
                &self.idle,
                self.idle_duration,
                phase.rem_euclid(self.idle_duration),
            )
        };
        let frame = (coord / duration * frames.len() as f64) as usize;
        &frames[frame.min(frames.len() - 1)]
    }

    pub(super) fn walking_frame(&self, seconds: f64, actor_phase: f64) -> &Handle<Mesh> {
        let (frames, duration) = if actor_phase >= 0.5 && !self.action.is_empty() {
            (&self.action, self.action_duration)
        } else {
            (&self.idle, self.idle_duration)
        };
        let frame = (seconds.rem_euclid(duration) / duration * frames.len() as f64) as usize;
        &frames[frame.min(frames.len() - 1)]
    }
}

impl Baked {
    pub(super) fn frame_vertices(&self) -> usize {
        (self.idle.frames.len() + self.action.as_ref().map_or(0, |clip| clip.frames.len()))
            * self.uv.len()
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
        self.action.as_ref().is_some_and(|clip| {
            clip.frames
                .windows(2)
                .any(|pair| pair[0].positions != pair[1].positions)
        })
    }

    pub(super) fn meshes(&self, assets: &mut Assets<Mesh>) -> PoseMeshes {
        let mut meshes = |frames: &[VertexBuffers]| {
            upload_frames(frames.iter(), &self.uv, &self.indices, assets)
        };
        let idle = meshes(&self.idle.frames);
        let (action, action_duration) = self.action.as_ref().map_or_else(
            || (Vec::new(), 0.),
            |clip| (meshes(&clip.frames), f64::from(clip.duration)),
        );
        PoseMeshes {
            recoil: self.slots(assets),
            idle,
            idle_duration: f64::from(self.idle.duration),
            action,
            action_duration,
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
        let Some(bake) = bake_rig(&geometry, rig, metadata, template, library, bank, &motion, foot_offset)? else {
            return Ok(Vec::new());
        };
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
    let Some(idle) = sample(2, matches!(motion, Motion::Walking), None) else {
        return Ok(None);
    };
    let action = match motion {
        Motion::Standing => sample(3, true, None).map(|mut clip| {
            blend_action_with_idle(&mut clip, &idle);
            clip
        }),
        // A no-action skin has its authored idle without a cheer fallback.
        Motion::StandingIdle => None,
        // Walkers declare two uniform Base Idle leaves. Keep the choices so
        // placements can select a stable variant across replay and restart.
        Motion::Walking => sample(2, true, Some(idle.raw_ordinal)),
    };
    let clips = pose_source.reactions(motion, idle.raw_ordinal);
    let mut body = Baked {
        recoil: None,
        idle,
        action,
        diffuse,
        tint,
        foot_offset,
        uv: rig.uv.clone(),
        indices: rig.indices.clone(),
    };
    recoil::attach(&mut body, rig, clips);
    Ok(Some(body))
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
        self.visit_clips(performance, exclude, |ordinal, name, clip, left, duration, count| {
            let frames = (0..count)
                .map(|i| -> AnyResult<VertexBuffers> {
                    let coordinate = left + duration * i as f32 / count as f32;
                    sample_clip_frame(clip, coordinate, |channels| {
                        self.rig.sample(
                            self.prior,
                            channels,
                            PosePolicy::AbsoluteLocalChannelsIgnoringSourceDelta { mirrored: false },
                        )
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
                    duration,
                    raw_ordinal: ordinal,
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
        mut visit: impl FnMut(usize, &str, &BoundClip<'_>, f32, f32, usize) -> bool,
    ) {
        let mut random = 1u32;
        let mut draw = || {
            random = random.wrapping_mul(214_013).wrapping_add(2_531_011);
            (random >> 16) & 0x7fff
        };
        let mut attempted = std::collections::BTreeSet::new();
        for _ in 0..MAX_VARIANTS {
            let Ok(Some(selected)) = crowd_selected_clip::select_template(
                self.metadata,
                self.template,
                self.library,
                Some(performance),
                &mut draw,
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
            let Ok(clip) = BoundClip::read(&selected, bind, self.bank) else {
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

fn blend_action_with_idle(action: &mut Clip, idle: &Clip) {
    let count = action.frames.len();
    for (i, frame) in action.frames.iter_mut().enumerate() {
        blend_frame(frame, idle, action.duration, i, count);
    }
}

fn blend_frame(frame: &mut VertexBuffers, idle: &Clip, duration: f32, index: usize, count: usize) {
    let blend_duration = 0.2f32.min(duration * 0.25);
    let seconds = duration * index as f32 / count as f32;
    let weight = (seconds.min(duration - seconds) / blend_duration).min(1.);
    if weight >= 1. {
        return;
    }
    let coordinate = seconds.rem_euclid(idle.duration) / idle.duration;
    let base = &idle.frames
        [((coordinate * idle.frames.len() as f32) as usize).min(idle.frames.len() - 1)];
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
