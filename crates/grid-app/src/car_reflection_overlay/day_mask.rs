//! Before-opaque daylight visibility for the current view.
#[path = "day_mask/wedge.rs"]
mod wedge;

use super::{Draw, DrawKind, ExteriorWindow};
use bevy::{
    asset::{InvalidGenerationError, UntypedAssetId},
    camera::{Camera3dDepthLoadOp, MainPassResolutionOverride},
    core_pipeline::{
        core_3d::{Transparent3d, prepare_core_3d_depth_textures},
        oit::OrderIndependentTransparencySettings,
        prepass::{AlphaMask3dPrepass, DeferredPrepass, Opaque3dPrepass, ViewPrepassTextures},
        schedule::{Core3d, Core3dSystems},
    },
    pbr::{
        DayShadowMaskEnabled, DayShadowMaskFrame, DayShadowMaskView, LATE_SHADOW_PASS,
        MaterialBindGroupAllocators, MeshPipeline, MeshViewBindGroup, PreparedMaterial,
        RenderMaterialInstances,
        main_build_indirect_parameters, per_view_shadow_pass, prepare_mesh_view_bind_groups,
        shared_shadow_pass,
    },
    platform::collections::HashMap,
    prelude::*,
    diagnostic::FrameCount,
    ecs::schedule::ApplyDeferred,
    render::{
        Extract, ExtractSchedule, Render, RenderApp, RenderStartup, RenderSystems,
        camera::{ExtractedCamera, TemporalJitter},
        erased_render_asset::ErasedRenderAssets,
        render_phase::{
            PhaseItem, SortedRenderPhase, ViewBinnedRenderPhases, ViewSortedRenderPhases,
        },
        render_resource::*,
        renderer::{RenderAdapter, RenderContext, RenderDevice, ViewQuery},
        sync_world::MainEntity,
        view::{ExtractedView, ViewDepthTexture, ViewTarget},
    },
    shader::ShaderDefVal,
};

const DEPTH: TextureFormat = TextureFormat::Depth32Float;

#[derive(Resource, Default)]
struct Owners {
    viewer: Option<MainEntity>,
    sun: Option<MainEntity>,
    // A visible stock-fallback exterior pane is not interchangeable with an
    // authored window. Preserve it as a refusal, rather than losing it here.
    windows: HashMap<MainEntity, Option<UntypedAssetId>>,
}

#[derive(Resource, Default)]
struct DayMaskEpoch(u64);

pub(crate) fn install(
    app: &mut App,
    quality: crate::shadow_layout::Quality,
) -> Result<(), InvalidGenerationError> {
    use crate::{dev, shadow_layout::Quality};
    // G644 is the four-tap shadow profile with unmodified filter and bias.
    if quality != Quality::High
        || [
            "GRID_SHADOW_FILTER",
            "GRID_SHADOW_SOFT",
            "GRID_SHADOW_CAR_SOFT",
            "GRID_SHADOW_BIAS",
        ]
        .into_iter()
        .any(|key| dev::var_os(key).is_some())
        || app.get_sub_app(RenderApp).is_none()
    {
        return Ok(());
    }
    wedge::install(app)?;
    app.sub_app_mut(RenderApp)
        .insert_resource(DayShadowMaskEnabled)
        .insert_resource(bevy::pbr::FirstCascadeSignedDepth)
        .init_resource::<Owners>()
        .init_resource::<DayMaskEpoch>()
        .add_systems(RenderStartup, reset_targets)
        .add_systems(ExtractSchedule, extract)
        .add_systems(
            Render,
            prepare_targets
                .after(prepare_core_3d_depth_textures)
                .before(prepare_mesh_view_bind_groups)
                .in_set(RenderSystems::PrepareResources),
        )
        .add_systems(
            Core3d,
            (record, ApplyDeferred)
                .chain()
                .after(Core3dSystems::Prepass)
                .after(per_view_shadow_pass::<LATE_SHADOW_PASS>)
                .after(shared_shadow_pass::<LATE_SHADOW_PASS>)
                .after(main_build_indirect_parameters)
                .before(Core3dSystems::MainPass),
        );
    Ok(())
}

#[expect(clippy::type_complexity)] // The window marker and optional authored draw are read together.
fn extract(
    viewer: Extract<Query<Entity, With<crate::ViewerCamera>>>,
    sun: Extract<Query<Entity, With<crate::source_light_trial::SourceSun>>>,
    windows: Extract<Query<(Entity, Option<&Draw>), With<ExteriorWindow>>>,
    mut owners: ResMut<Owners>,
) {
    owners.viewer = viewer.single().ok().map(MainEntity::from);
    owners.sun = sun.single().ok().map(MainEntity::from);
    owners.windows.clear();
    owners.windows.extend(windows.iter().map(|(entity, draw)| {
        let authored = draw
            .filter(|draw| draw.kind == DrawKind::Window)
            .map(Draw::asset_id);
        (entity.into(), authored)
    }));
}

#[derive(Default)]
struct State {
    epoch: u64,
    variants: HashMap<CachedRenderPipelineId, CachedRenderPipelineId>,
    last: Option<Result<(), &'static str>>,
}

type ReceiverView = (
    &'static ExtractedCamera,
    &'static ExtractedView,
    &'static ViewTarget,
    &'static ViewDepthTexture,
    &'static ViewPrepassTextures,
    &'static Camera3d,
);
// MetalFX and the temporal upscaler reconstruct receiver positions with the
// current jittered projection. Other temporal renderers retain their existing
// admission rules.
#[cfg(target_os = "macos")]
type SupportedProjection = Or<(
    Without<TemporalJitter>,
    With<crate::spatial::OriginalView>,
    With<crate::temporal_upscale::History>,
)>;
#[cfg(not(target_os = "macos"))]
type SupportedProjection = Or<(Without<TemporalJitter>, With<crate::temporal_upscale::History>)>;

type Unsupported = (
    Without<DeferredPrepass>,
    Without<OrderIndependentTransparencySettings>,
    Without<MainPassResolutionOverride>,
    SupportedProjection,
);

fn reset_targets(
    mut commands: Commands,
    mut epoch: ResMut<DayMaskEpoch>,
    views: Query<Entity, With<wedge::Targets>>,
) {
    epoch.0 += 1;
    for entity in &views {
        commands
            .entity(entity)
            .remove::<(wedge::Targets, DayShadowMaskView, DayShadowMaskFrame)>();
    }
}

fn prepare_targets(
    mut commands: Commands,
    device: Res<RenderDevice>,
    pipeline: Res<MeshPipeline>,
    owners: Res<Owners>,
    views: Query<(Entity, &ExtractedView, &ViewDepthTexture, Option<&wedge::Targets>), Unsupported>,
) {
    if !pipeline.view_layouts.day_shadow_mask() {
        return;
    }
    for (entity, view, depth, previous) in &views {
        let retained = view.retained_view_entity;
        if owners.viewer != Some(retained.main_entity) || retained.subview_index != 0 {
            continue;
        }
        let extent = depth.texture.size();
        if depth.texture.sample_count() != 1
            || extent.width <= 1
            || extent.height <= 1
            || u64::from(extent.width) * u64::from(extent.height) > 3840 * 2160
        {
            continue;
        }
        if previous.is_none_or(|targets| !targets.matches(entity, extent)) {
            let targets = wedge::Targets::new(&device, entity, extent);
            commands.entity(entity).insert((DayShadowMaskView(targets.tent.clone()), targets));
        }
    }
}

#[expect(clippy::too_many_arguments)] // Separate render-world borrows for the Day receiver pass.
fn record(
    world: &World,
    view: ViewQuery<ReceiverView, Unsupported>,
    owners: Res<Owners>,
    frame: Res<FrameCount>,
    epoch: Res<DayMaskEpoch>,
    mut commands: Commands,
    mut state: Local<State>,
    mut ctx: RenderContext,
) {
    let entity = view.entity();
    let (camera, view, target, depth, prepass, camera_3d) = view.into_inner();
    let retained = view.retained_view_entity;
    if owners.viewer != Some(retained.main_entity) || retained.subview_index != 0 {
        return;
    }
    if world.get_resource::<bevy::pbr::ProjectedLightView>()
        .is_some_and(|mask| mask.unit_for(retained.main_entity, retained.subview_index) > 0.)
    {
        // Do not publish a Day texture while NightLights supplies visibility.
        // The ordinary view group has the 1x1 fallback and the same camera's
        // directional shadow flag is clear. Keep the targets for dawn.
        commands.entity(entity).remove::<DayShadowMaskFrame>();
        return;
    }
    if state.epoch != epoch.0 {
        *state = State { epoch: epoch.0, ..default() };
    }
    let result = (|| {
        let src = &depth.texture;
        let extent = src.size();
        let size = UVec2::new(extent.width, extent.height);
        let adapter = world.resource::<RenderAdapter>();
        if !adapter
            .get_downlevel_capabilities()
            .flags
            .contains(wgpu::DownlevelFlags::DEPTH_TEXTURE_AND_BUFFER_COPIES)
            || camera.viewport.is_some()
            || camera.physical_target_size != Some(size)
            || view.viewport != UVec4::new(0, 0, size.x, size.y)
            || view.clip_from_world.is_some()
            || !matches!(camera_3d.depth_load_op, Camera3dDepthLoadOp::Clear(clear) if clear == 0.0)
            || prepass.depth.is_none()
            || prepass.size != extent
            || target.main_texture().sample_count() != 1
            || target.sampled_main_texture().is_some()
            || src.sample_count() != 1
            || src.dimension() != TextureDimension::D2
            || src.format() != DEPTH
            || !src.usage().contains(TextureUsages::COPY_SRC)
            || extent.depth_or_array_layers != 1
            || size.x == 0
            || size.y == 0
            || u64::from(size.x) * u64::from(size.y) > 3840 * 2160
        {
            return Err("unsupported viewer, prepass or depth target");
        }
        let opaque = world.resource::<ViewBinnedRenderPhases<Opaque3dPrepass>>();
        let alpha = world.resource::<ViewBinnedRenderPhases<AlphaMask3dPrepass>>();
        if opaque.get(&retained).is_none_or(|phase| phase.is_empty())
            || alpha.get(&retained).is_none()
        {
            return Err("no prepared forward opaque depth phase");
        }
        let transparent = world.resource::<ViewSortedRenderPhases<Transparent3d>>();
        let transparent = transparent.get(&retained).ok_or("no transparent phase")?;
        let windows = plan_windows(world, &owners, transparent, &mut state.variants)?;
        let ready = wedge::prepare(world, entity, view, owners.sun)?;
        let targets = world.get::<wedge::Targets>(entity)
            .filter(|targets| targets.matches(entity, extent))
            .ok_or("no current view targets")?;
        if world
            .get::<MeshViewBindGroup>(entity)
            .is_none_or(|group| group.day_shadow_mask_frame != Some(frame.0))
        {
            return Err("no current mask bind group");
        }
        // A reversed-Z GreaterEqual replay stores max(scene, windows).
        // On macOS we can take that max in the wedge shader instead of
        // copying the whole scene depth and loading it into the window pass.
        let separate = cfg!(target_os = "macos")
            && src.usage().contains(TextureUsages::TEXTURE_BINDING);
        if !separate {
            let encoder = ctx.command_encoder();
            encoder.push_debug_group("DAY copy real prepass into private receiver");
            encoder.copy_texture_to_texture(depth_copy(src), depth_copy(&targets.receiver), extent);
            encoder.pop_debug_group();
        }
        if !windows.items.is_empty() || separate {
            let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
                label: Some("DAY mask authored exterior window depth"),
                depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                    view: &targets.receiver_view,
                    depth_ops: Some(Operations {
                        load: if separate { LoadOp::Clear(0.) } else { LoadOp::Load },
                        store: StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                ..default()
            });
            windows
                .render(&mut pass, world, entity)
                .map_err(|_| "private window replay failed")?;
        }
        ready.record(
            &mut ctx,
            targets,
            #[cfg(target_os = "macos")]
            if separate { depth.view() } else { &targets.receiver_view },
        );
        commands.entity(entity).insert(DayShadowMaskFrame(frame.0));
        Ok(())
    })();
    if state.last != Some(result) {
        match result {
            Ok(()) => info!("DAY shadow mask recorded for authored paint"),
            Err(reason) => info!("DAY shadow mask candidate skipped: {reason}"),
        }
        state.last = Some(result);
    }
}

fn depth_copy(texture: &Texture) -> TexelCopyTextureInfo<'_> {
    TexelCopyTextureInfo {
        texture,
        mip_level: 0,
        origin: Origin3d::ZERO,
        aspect: TextureAspect::DepthOnly,
    }
}

fn window_descriptor(mut desc: RenderPipelineDescriptor) -> Option<RenderPipelineDescriptor> {
    let depth = desc.depth_stencil.as_mut()?;
    if desc.multisample.count != 1
        || desc.multisample.alpha_to_coverage_enabled
        || desc.primitive.cull_mode.is_some()
        || depth.format != DEPTH
        || !desc.fragment.as_ref().is_some_and(|fragment| {
            fragment.shader.id() == super::SHADER.id()
                && fragment.shader_defs.iter().any(|def| {
                    matches!(def, ShaderDefVal::Bool(name, true) if name == "GRID_LINEAR_LAMP_COVER")
                })
        })
    {
        return None;
    }
    depth.depth_compare = Some(CompareFunction::GreaterEqual);
    depth.depth_write_enabled = Some(true);
    depth.bias = Default::default();
    desc.fragment = None;
    desc.label = Some("DAY mask window depth".into());
    Some(desc)
}

fn plan_windows(
    world: &World,
    owners: &Owners,
    stock: &SortedRenderPhase<Transparent3d>,
    variants: &mut HashMap<CachedRenderPipelineId, CachedRenderPipelineId>,
) -> Result<SortedRenderPhase<Transparent3d>, &'static str> {
    let instances = world.resource::<RenderMaterialInstances>();
    let prepared = world.resource::<ErasedRenderAssets<PreparedMaterial>>();
    let allocators = world.resource::<MaterialBindGroupAllocators>();
    let pipelines = world.resource::<PipelineCache>();
    let items = &stock.items;
    let window = |item: &Transparent3d| owners.windows.get(&item.main_entity());
    let mut phase = SortedRenderPhase::default();
    let mut start = 0;
    let mut pending = false;
    while start < items.len() {
        let (_, leader) = items
            .get_index(start)
            .ok_or("missing transparent phase item")?;
        let count = leader.batch_range.len();
        let end = start + count.max(1);
        let batch = items
            .get_range(start..end)
            .ok_or("invalid transparent batch")?;
        let is_window = window(leader).is_some();
        if batch
            .iter()
            .any(|(_, item)| window(item).is_some() != is_window)
        {
            return Err("mixed window and stock batch");
        }
        start = end;
        if !is_window {
            continue;
        }
        if count == 0 || pipelines.get_render_pipeline(leader.pipeline).is_none() {
            return Err("window batch or colour pipeline not ready");
        }
        for (_, item) in batch.iter() {
            let asset = window(item)
                .copied()
                .flatten()
                .ok_or("stock exterior pane")?;
            if item.pipeline != leader.pipeline
                || !instances
                    .instances
                    .get(&item.main_entity())
                    .is_some_and(|instance| instance.asset_id == asset)
            {
                return Err("window phase/material mismatch");
            }
            let material = prepared.get(asset).ok_or("window material not prepared")?;
            allocators
                .get(&asset.type_id())
                .and_then(|allocator| allocator.get(material.binding.group))
                .and_then(|entry| entry.bind_group())
                .ok_or("window bind group not prepared")?;
        }
        let variant = if let Some(id) = variants.get(&leader.pipeline) {
            *id
        } else {
            let desc = window_descriptor(
                pipelines
                    .get_render_pipeline_descriptor(leader.pipeline)
                    .clone(),
            )
            .ok_or("unsupported window pipeline")?;
            let id = pipelines.queue_render_pipeline(desc);
            variants.insert(leader.pipeline, id);
            id
        };
        pending |= pipelines.get_render_pipeline(variant).is_none();
        for (_, item) in batch.iter() {
            phase.add_retained(Transparent3d {
                sorting_info: item.sorting_info,
                distance: item.distance,
                pipeline: variant,
                entity: item.entity,
                draw_function: item.draw_function,
                batch_range: item.batch_range.clone(),
                extra_index: item.extra_index.clone(),
                indexed: item.indexed,
            });
        }
    }
    if pending {
        return Err("window depth pipeline pending or failed");
    }
    Ok(phase)
}
