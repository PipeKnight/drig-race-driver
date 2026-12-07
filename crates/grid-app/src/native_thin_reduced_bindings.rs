//! Prepared material binding for the ordinary smoke draw with private sample depth.
use std::{
    any::TypeId,
    sync::atomic::{AtomicUsize, Ordering},
};

use bevy::{
    core_pipeline::core_3d::Transparent3d,
    diagnostic::FrameCount,
    ecs::{
        query::ROQueryItem,
        system::{SystemParamItem, lifetimeless::SRes},
    },
    pbr::{
        DrawMesh, MATERIAL_BIND_GROUP_INDEX, MaterialBindGroupAllocator,
        MaterialBindGroupAllocators, MaterialBindingId, PreparedMaterial, RenderMaterialBindings,
        RenderMaterialInstances, RenderMeshInstances, SetMeshBindGroup, SetMeshViewBindGroup,
        SetMeshViewBindingArrayBindGroup,
    },
    prelude::*,
    render::{
        erased_render_asset::ErasedRenderAssets,
        render_phase::{
            PhaseItem, RenderCommand, RenderCommandResult, SetItemPipeline, TrackedRenderPass,
        },
        render_resource::BindGroup,
        sync_world::MainEntity,
        view::{ExtractedView, RetainedViewEntity},
    },
};

use crate::tyre_smoke::{SmokeMaterial, ThinSmokeMaterials};

#[derive(Resource)]
pub(super) struct Bindings {
    frame: u32,
    view: RetainedViewEntity,
    groups: Vec<(MainEntity, BindGroup)>,
    reached: AtomicUsize,
}

fn same_slot(a: MaterialBindingId, b: MaterialBindingId) -> bool {
    a.group == b.group && a.slot == b.slot
}

impl Bindings {
    pub(super) fn prepare(
        world: &World,
        frame: u32,
        view: RetainedViewEntity,
        owners: &[MainEntity],
        mirrors: &ThinSmokeMaterials,
    ) -> Option<Self> {
        if world.resource::<FrameCount>().0 != frame || owners.is_empty() {
            return None;
        }
        let instances = world.resource::<RenderMaterialInstances>();
        let meshes = world.resource::<RenderMeshInstances>();
        let assets = world.resource::<ErasedRenderAssets<PreparedMaterial>>();
        let slots = world.resource::<RenderMaterialBindings>();
        let allocators = world.resource::<MaterialBindGroupAllocators>();
        let mut groups = Vec::with_capacity(owners.len());
        for &owner in owners {
            if groups.iter().any(|(previous, _)| *previous == owner) {
                return None;
            }
            let source = instances.instances.get(&owner)?.asset_id;
            if source.type_id() != TypeId::of::<SmokeMaterial>() {
                return None;
            }
            let target = mirrors.material(source.typed::<SmokeMaterial>())?.untyped();
            if source == target {
                return None;
            }
            let ordinary = assets.get(source)?;
            let mirror = assets.get(target)?;
            let mesh = meshes.render_mesh_queue_data(owner)?;
            if [ordinary, mirror].iter().any(|material| {
                material.binding.slot.0 != 0 || material.properties.alpha_mode != AlphaMode::Blend
            }) || mirror.properties.material_layout != ordinary.properties.material_layout
                || !same_slot(*slots.get(&source)?, ordinary.binding)
                || !same_slot(*slots.get(&target)?, mirror.binding)
                || !same_slot(mesh.shared.material_bindings_index(), ordinary.binding)
            {
                return None;
            }
            let allocator @ MaterialBindGroupAllocator::NonBindless(_) =
                allocators.get(&source.type_id())?
            else {
                return None;
            };
            let original = allocator.get(ordinary.binding.group)?.bind_group()?;
            let variant = allocator.get(mirror.binding.group)?.bind_group()?;
            if original.id() == variant.id() {
                return None;
            }
            groups.push((owner, variant.clone()));
        }
        Some(Self {
            frame,
            view,
            groups,
            reached: AtomicUsize::new(0),
        })
    }

    pub(super) fn ready(&self, frame: u32, view: RetainedViewEntity) -> bool {
        self.frame == frame && self.view == view && self.reached.load(Ordering::Acquire) == 0
    }

    pub(super) fn complete(&self) -> bool {
        self.reached.load(Ordering::Acquire) == self.groups.len()
    }

    fn matches(&self, view: &ExtractedView, clock: &FrameCount) -> bool {
        self.frame == clock.0 && self.view == view.retained_view_entity
    }
}

pub(super) struct SetThinSmokeBinding;
impl RenderCommand<Transparent3d> for SetThinSmokeBinding {
    type Param = (SRes<Bindings>, SRes<FrameCount>);
    type ViewQuery = &'static ExtractedView;
    type ItemQuery = ();

    fn render<'w>(
        item: &Transparent3d,
        view: ROQueryItem<'w, '_, Self::ViewQuery>,
        _: Option<()>,
        (bindings, clock): SystemParamItem<'w, '_, Self::Param>,
        pass: &mut TrackedRenderPass<'w>,
    ) -> RenderCommandResult {
        let bindings = bindings.into_inner();
        let slot = bindings.reached.load(Ordering::Acquire);
        let Some((owner, group)) = bindings.groups.get(slot) else {
            return RenderCommandResult::Failure("missing current thin smoke bind group");
        };
        if !bindings.matches(view, &clock)
            || item.batch_range.len() != 1
            || item.main_entity() != *owner
        {
            return RenderCommandResult::Failure("thin smoke draw view or owner changed");
        }
        pass.set_bind_group(MATERIAL_BIND_GROUP_INDEX, group, &[]);
        RenderCommandResult::Success
    }
}

pub(super) struct ConfirmThinSmokeDraw;
impl RenderCommand<Transparent3d> for ConfirmThinSmokeDraw {
    type Param = (SRes<Bindings>, SRes<FrameCount>);
    type ViewQuery = &'static ExtractedView;
    type ItemQuery = ();

    fn render<'w>(
        item: &Transparent3d,
        view: ROQueryItem<'w, '_, Self::ViewQuery>,
        _: Option<()>,
        (bindings, clock): SystemParamItem<'w, '_, Self::Param>,
        _: &mut TrackedRenderPass<'w>,
    ) -> RenderCommandResult {
        if !bindings.matches(view, &clock) {
            return RenderCommandResult::Failure("thin smoke terminal changed view");
        }
        let incremented =
            bindings
                .reached
                .try_update(Ordering::AcqRel, Ordering::Acquire, |index| {
                    bindings
                        .groups
                        .get(index)
                        .filter(|(owner, _)| *owner == item.main_entity())
                        .map(|_| index + 1)
                });
        if incremented.is_ok() {
            RenderCommandResult::Success
        } else {
            RenderCommandResult::Failure("thin smoke terminal owner missing or duplicated")
        }
    }
}

pub(super) type DrawThinSmoke = (
    SetItemPipeline,
    SetMeshViewBindGroup<0>,
    SetMeshViewBindingArrayBindGroup<1>,
    SetMeshBindGroup<2>,
    SetThinSmokeBinding,
    DrawMesh,
    ConfirmThinSmokeDraw,
);
