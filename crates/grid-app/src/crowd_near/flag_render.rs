//! The flag officials use the same admitted body and rigid rod sample.
use super::{AnyResult, near};
use crate::{
    crowd_preview::{CrowdMaterial, DEFAULT_LIGHT, Tint},
    timeline_lighting::shared_uniform::Shared,
    graphics,
    replay::{Replay, flag_demand, flag_phase},
    texture_upload,
};
use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::NoFrustumCulling,
    light::NotShadowCaster,
    pbr::ExtendedMaterial,
    prelude::*,
};
use grid_tools::crowd_flags::Role;

pub(super) struct Placement {
    group: usize,
    pub(super) position: Vec3,
    body: Transform,
}

pub(super) struct Prepared {
    bank: near::flag_bank::Prepared,
    pub(super) rods: near::flag_rod::Rods,
    pub(super) rows: Vec<Placement>,
}

impl Prepared {
    pub(super) fn new(
        bank: near::flag_bank::Prepared,
        rods: near::flag_rod::Rods,
    ) -> AnyResult<Self> {
        let mut rows = Vec::new();
        for (index, group) in bank.groups.iter().enumerate() {
            bank.phase_clips(group)
                .ok_or("invalid source marshal flag clock")?;
            for id in group.clips {
                let clip = &bank.clips[&id];
                if !clip.first.is_finite() {
                    return Err("invalid source flag bank coordinate".into());
                }
                for frame in &clip.frames {
                    if !frame
                        .body
                        .positions
                        .iter()
                        .chain(&frame.body.normals)
                        .flatten()
                        .all(|value| value.is_finite())
                    {
                        return Err("invalid prepared flag body pose".into());
                    }
                    rods.check_pose(group.role, frame.hand, Transform::IDENTITY)?;
                }
            }
            for point in &group.placements {
                let position = Vec3::from_array(point.position);
                let yaw = super::facing(point.orientation_pair);
                let body = Transform::from_translation(position + yaw * bank.foot_offset)
                    .with_rotation(yaw);
                if !body.to_matrix().is_finite() {
                    return Err("invalid prepared standing flag placement".into());
                }
                rows.push(Placement {
                    group: index,
                    position,
                    body,
                });
            }
        }
        Ok(Self {
            bank,
            rods,
            rows,
        })
    }

    #[cfg(test)]
    pub(super) fn bank(&self) -> &near::flag_bank::Prepared {
        &self.bank
    }

    pub(super) fn total_vertices(&self) -> usize {
        self.bank.total_vertices
    }

    pub(super) fn source_groups(&self) -> impl Iterator<Item = usize> + '_ {
        self.bank.groups.iter().map(|group| group.source_group)
    }

    pub(super) fn role(&self, row: usize) -> Role {
        self.bank.groups[self.rows[row].group].role
    }

    pub(super) fn publish(
        &self,
        replay: &mut Replay,
        segment: u64,
        tick: u64,
        selected: impl Iterator<Item = usize>,
    ) {
        let mask = selected.fold(0, |mask, row| mask | 1 << (self.role(row) as u8 - 1));
        replay.publish_crowd_flag_demand(
            segment,
            tick,
            flag_demand::Demand::observed(mask).unwrap(),
        );
    }

    pub(super) fn install(
        &self,
        replay: &mut Replay,
        settings: &graphics::Settings,
        meshes: &mut Assets<Mesh>,
        images: &mut Assets<Image>,
        materials: &mut Assets<CrowdMaterial>,
        rod_materials: &mut Assets<StandardMaterial>,
    ) -> AnyResult<Installed> {
        let profiles = self
            .bank
            .groups
            .iter()
            .map(|group| {
                self.bank
                    .phase_clips(group)
                    .map(|clips| (group.role, clips))
                    .ok_or("invalid installed marshal flag clock")
            })
            .collect::<Result<Vec<_>, _>>()?;
        let diffuse = texture_upload::image(
            &self.bank.diffuse,
            settings.sampler(false),
            RenderAssetUsages::default(),
        )?;
        let tint = texture_upload::image_linear(
            &self.bank.tint,
            settings.sampler(false),
            RenderAssetUsages::default(),
        )?;
        let rods = self.rods.install(settings, meshes, images, rod_materials)?;
        let diffuse = images.add(diffuse);
        let tint = images.add(tint);
        let materials = self
            .bank
            .groups
            .iter()
            .map(|group| {
                materials.add(ExtendedMaterial {
                    base: StandardMaterial {
                        base_color_texture: Some(diffuse.clone()),
                        perceptual_roughness: 1.,
                        reflectance: 0.,
                        cull_mode: None,
                        double_sided: true,
                        ..default()
                    },
                    extension: Shared::new(Tint {
                        map: tint.clone(),
                        colour0: group.colours[0],
                        colour1: group.colours[1],
                        colour2: group.colours[2],
                        billboard_light: Default::default(),
                        source_sample_coverage: false,
                        distance_fade: false,
                        standing_coverage: false,
                        standing_palettes: None,
                    }, DEFAULT_LIGHT),
                })
            })
            .collect();
        // All placements of one group share the role clock. Keep separate
        // streams even when two groups reference the same source clip.
        let meshes = near::upload_frames(
            self.bank.groups.iter().map(|group| &self.bank.clips[&group.clips[0]].frames[0].body),
            &self.bank.uv,
            &self.bank.indices,
            meshes,
        );
        replay.install_crowd_flag_profiles(profiles);
        println!(
            "crowd_flag_bank groups={} placements={} modifier={:?} total_vertices={}",
            self.bank.groups.len(),
            self.rows.len(),
            String::from_utf8_lossy(&self.bank.modifier),
            self.bank.total_vertices,
        );
        Ok(Installed {
            meshes,
            materials,
            rods,
        })
    }

    pub(super) fn sample(
        &self,
        installed: &Installed,
        index: usize,
        (choice, look): (flag_phase::Pose, Option<crate::crowd_pose::Look>),
        meshes: &mut Assets<Mesh>,
        stream: Option<&crate::mesh_stream::MeshStream>,
    ) -> Option<Sample> {
        let group = self.bank.groups.get(index)?;
        let ordinal = group.clips[choice.phase as usize];
        let clip = self.bank.clips.get(&ordinal)?;
        let last = clip.frames.len() - 1;
        let t = choice.fraction * last as f64;
        let i = (t as usize).min(last - 1);
        let w = (t - i as f64) as f32;
        let a = &clip.frames[i];
        let b = &clip.frames[i + 1];
        // Rotate about the hand helper, then apply the rigid attachment.
        // Interpolating the rod's world translation would shorten its arc.
        let from = Transform::from_matrix(Mat4::from_cols_array(&a.hand));
        let to = Transform::from_matrix(Mat4::from_cols_array(&b.hand));
        let hand = Transform {
            translation: from.translation.lerp(to.translation, w),
            rotation: from.rotation.slerp(to.rotation, w),
            scale: from.scale.lerp(to.scale, w),
        };
        let rod = self.rods.pose(group.role, hand.to_matrix().to_cols_array()).ok()?;
        let mesh = &installed.meshes[index];
        match look.and_then(|look| self.bank.looking(a, b, w, look)) {
            Some(frame) => near::publish_frame(meshes, mesh, frame, stream),
            None => near::publish_blend(meshes, mesh, &a.body, &b.body, w, stream),
        }
        Some(Sample { phase: choice.phase, rod })
    }

    pub(super) fn group(&self, row: usize) -> usize {
        self.rows[row].group
    }

    pub(super) fn pose<'a>(
        &'a self,
        installed: &'a Installed,
        row: usize,
        choice: Sample,
    ) -> Option<Presented<'a>> {
        let placement = self.rows.get(row)?;
        let group = self.bank.groups.get(placement.group)?;
        let phase = choice.phase as usize;
        let ordinal = group.clips[phase];
        Some(Presented {
            body: placement.body,
            // Idle resolves to the common single-frame spectator pose. Its
            // resting hand is not a flag action and can be behind the body.
            on_duty: choice.phase != flag_phase::Phase::Idle,
            mesh: installed.meshes.get(placement.group)?,
            material: installed.materials.get(placement.group)?,
            hand: choice.rod,
            role: group.role,
            group: group.source_group,
            clip: self.bank.clips.get(&ordinal)?.id.as_str(),
        })
    }

    pub(super) fn spawn(
        &self,
        installed: &Installed,
        commands: &mut Commands,
        pose: &Presented<'_>,
        tick: u64,
        cast: bool,
    ) -> Live {
        let body = commands
            .spawn((
                Name::new("crowd/source-flag-body"),
                Mesh3d(pose.mesh.clone()),
                MeshMaterial3d(pose.material.clone()),
                pose.body,
                NoFrustumCulling,
            ))
            .id();
        if !cast {
            commands.entity(body).insert(NotShadowCaster);
        }
        let mut rod = commands.spawn(self.rods.child(&installed.rods, pose.role, body, pose.hand));
        if !pose.on_duty {
            rod.insert(Visibility::Hidden);
        }
        if let (Some(panels), Some(materials)) = (&self.rods.panels, &installed.rods.panels) {
            panels.attach(materials, pose.role, pose.body, &mut rod);
        }
        let rod = rod.id();
        println!(
            "crowd_flag_visible group={} role={:?} tick={tick} clip={}",
            pose.group, pose.role, pose.clip
        );
        Live { body, rod, on_duty: pose.on_duty }
    }
}

#[derive(Resource)]
pub(super) struct Installed {
    meshes: Vec<Handle<Mesh>>,
    materials: Vec<Handle<CrowdMaterial>>,
    rods: near::flag_rod::Draws,
}

#[derive(Clone, Copy)]
pub(super) struct Sample {
    phase: flag_phase::Phase,
    rod: Transform,
}

pub(super) struct Presented<'a> {
    body: Transform,
    on_duty: bool,
    pub(super) mesh: &'a Handle<Mesh>,
    material: &'a Handle<CrowdMaterial>,
    pub(super) hand: Transform,
    role: Role,
    group: usize,
    clip: &'a str,
}

pub(super) struct Live {
    pub(super) body: Entity,
    pub(super) rod: Entity,
    on_duty: bool,
}

impl Live {
    pub(super) fn set_duty(&mut self, commands: &mut Commands, pose: &Presented<'_>) {
        if self.on_duty != pose.on_duty {
            self.on_duty = pose.on_duty;
            commands.entity(self.rod).insert(if self.on_duty {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            });
        }
    }
}
