//! Reduced smoke using the same view, source draws and depth as thin coverage.
#[path = "native_thin_reduced_bindings.rs"]
mod bindings;

use super::{FORMAT, Pipelines, SCALE};
use crate::tyre_smoke::ThinSmokeMaterials;
use bevy::{
    core_pipeline::core_3d::Transparent3d,
    diagnostic::FrameCount,
    pbr::DrawMaterial,
    prelude::*,
    render::{
        RenderApp,
        render_asset::RenderAssets,
        render_phase::{
            AddRenderCommand, DrawFunctions, PhaseItem, SortedRenderPhase, ViewSortedRenderPhases,
        },
        render_resource::*,
        renderer::{RenderContext, RenderDevice},
        texture::GpuImage,
        view::{ExtractedView, RetainedViewEntity, ViewDepthTexture},
    },
};

#[derive(Resource)]
struct Reduced {
    frame: u32,
    key: RetainedViewEntity,
    view: Entity,
    extent: UVec2,
    depth: TextureView,
    reduce: CachedRenderPipelineId,
    compose: CachedRenderPipelineId,
    draws: SortedRenderPhase<Transparent3d>,
}

#[derive(Resource, Default)]
struct Colour(Option<(UVec2, TextureView, Buffer)>);

pub(crate) fn install(app: &mut App) {
    app.sub_app_mut(RenderApp)
        .init_resource::<Colour>()
        .add_render_command::<Transparent3d, bindings::DrawThinSmoke>();
}

pub(crate) fn prepare(
    world: &mut World,
    frame: u32,
    main: RetainedViewEntity,
    companion: Entity,
    extent: UVec2,
) {
    world.remove_resource::<bindings::Bindings>();
    world.remove_resource::<Reduced>();
    let Some((reduced, bindings)) = plan(world, frame, main, companion, extent) else {
        return;
    };
    resize_colour(world, extent);
    world.insert_resource(bindings);
    world.insert_resource(reduced);
}

pub(crate) fn prepared(world: &World, frame: u32, key: RetainedViewEntity) -> bool {
    world
        .get_resource::<Reduced>()
        .is_some_and(|state| state.frame == frame && state.key == key)
        && world
            .get_resource::<bindings::Bindings>()
            .is_some_and(|bindings| bindings.ready(frame, key))
}

fn plan(
    world: &mut World,
    frame: u32,
    main: RetainedViewEntity,
    companion: Entity,
    extent: UVec2,
) -> Option<(Reduced, bindings::Bindings)> {
    world.get_resource::<Pipelines>()?;
    let (active, ordinary_reduced) =
        crate::smoke_boundary::current_optical_smoke(world, main, frame)?;
    let camera = world.get::<ExtractedView>(companion)?;
    let key = camera.retained_view_entity;
    let groups: Vec<_> = active
        .owned
        .items
        .values()
        .map(PhaseItem::main_entity)
        .collect();
    if groups.is_empty() {
        return None;
    }
    let ordinary_depth = ordinary_reduced?.depth.clone();
    let registry = world.get_resource::<DrawFunctions<Transparent3d>>()?.read();
    let ordinary = registry.get_id::<DrawMaterial>()?;
    let special = registry.get_id::<bindings::DrawThinSmoke>()?;
    drop(registry);
    let phase = world
        .get_resource::<ViewSortedRenderPhases<Transparent3d>>()?
        .get(&key)?;
    let mut draws = Vec::with_capacity(groups.len());
    for row in phase
        .items
        .values()
        .filter(|row| groups.contains(&row.main_entity()))
    {
        if row.batch_range.len() != 1 || row.draw_function != ordinary {
            return None;
        }
        let mut copy = crate::smoke_boundary_core::copy_item(row);
        copy.draw_function = special;
        draws.push(copy);
    }
    // The companion holds only the groups inside the thin parts' screen
    // rectangle (row 550), in the main view's order.
    if !crate::native_thin_geometry::in_order(
        draws.iter().map(PhaseItem::main_entity),
        groups.iter().copied(),
    ) {
        return None;
    }
    let (reduce, compose) = world.resource_scope(|world, mut pipelines: Mut<Pipelines>| {
        let cache = world.resource::<PipelineCache>();
        let reduce = pipelines.reduce(cache, true);
        let compose = pipelines.compose(cache, FORMAT, 4);
        for row in &mut draws {
            cache.get_render_pipeline(row.pipeline)?;
            row.pipeline = pipelines.smoke(cache, row.pipeline)?;
        }
        // Even when there is no smoke, queue the actual companion variants.
        // They are ready when the first sprite opens a Reduced route.
        cache.get_render_pipeline(reduce)?;
        cache.get_render_pipeline(compose)?;
        draws
            .iter()
            .all(|row| cache.get_render_pipeline(row.pipeline).is_some())
            .then_some((reduce, compose))
    })?;
    let mirrors = world.get_resource::<ThinSmokeMaterials>()?;
    let depth = mirrors.depth(
        world.resource::<RenderAssets<GpuImage>>(),
        &ordinary_depth,
        extent,
    )?;
    let binding = bindings::Bindings::prepare(world, frame, key, &groups, mirrors)?;
    let mut ordered = SortedRenderPhase::default();
    for draw in draws {
        ordered.add_retained(draw);
    }
    Some((
        Reduced {
            frame,
            key,
            view: companion,
            extent,
            depth,
            reduce,
            compose,
            draws: ordered,
        },
        binding,
    ))
}

pub(crate) fn shade(
    world: &World,
    context: &mut RenderContext,
    view: Entity,
    depth: &ViewDepthTexture,
    shaded: &TextureView,
) -> bool {
    let (Some(state), Some(bindings), Some(colour)) = (
        world.get_resource::<Reduced>(),
        world.get_resource::<bindings::Bindings>(),
        world.get_resource::<Colour>(),
    ) else {
        return false;
    };
    let frame = world.resource::<FrameCount>().0;
    let source = &depth.texture;
    if state.frame != frame
        || state.view != view
        || !bindings.ready(frame, state.key)
        || source.sample_count() != 4
        || source.format() != TextureFormat::Depth32Float
        || !source.usage().contains(TextureUsages::TEXTURE_BINDING)
        || shaded.texture().size() != source.size()
        || shaded.texture().sample_count() != 4
        || state.extent != UVec2::new(source.width(), source.height())
    {
        return false;
    }
    let Some((extent, colour, viewport)) = &colour.0 else {
        return false;
    };
    if *extent != state.extent {
        return false;
    }
    let cache = world.resource::<PipelineCache>();
    let (Some(reduce), Some(compose)) = (
        cache.get_render_pipeline(state.reduce),
        cache.get_render_pipeline(state.compose),
    ) else {
        return false;
    };
    let resources = world.resource::<Pipelines>();
    let device = context.render_device();
    let downsample = device.create_bind_group(
        "thin coverage smoke depth source",
        &cache.get_bind_group_layout(&resources.reduce_layouts[1]),
        &BindGroupEntries::with_indices((
            (0, depth.view()),
            (3, viewport.as_entire_buffer_binding()),
        )),
    );
    let join = device.create_bind_group(
        "thin coverage smoke composition",
        &cache.get_bind_group_layout(&resources.compose_layouts[1]),
        &BindGroupEntries::sequential((
            depth.view(), colour, &state.depth, viewport.as_entire_buffer_binding(),
        )),
    );
    {
        let mut pass = context.begin_tracked_render_pass(RenderPassDescriptor {
            label: Some("reduce current thin geometry depth for smoke"),
            depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                view: &state.depth,
                depth_ops: Some(Operations {
                    load: LoadOp::Clear(0.0),
                    store: StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            ..default()
        });
        pass.set_render_pipeline(reduce);
        pass.set_bind_group(0, &downsample, &[]);
        pass.draw(0..3, 0..1);
    }
    {
        let mut pass = context.begin_tracked_render_pass(RenderPassDescriptor {
            label: Some("reduced smoke over current thin geometry"),
            color_attachments: &[Some(RenderPassColorAttachment {
                view: colour,
                depth_slice: None,
                resolve_target: None,
                ops: Operations {
                    load: LoadOp::Clear(bevy::color::LinearRgba::new(0.0, 0.0, 0.0, 1.0).into()),
                    store: StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                view: &state.depth,
                depth_ops: None,
                stencil_ops: None,
            }),
            ..default()
        });
        let viewport = state.extent.as_vec2() / SCALE as f32;
        pass.set_viewport(0.0, 0.0, viewport.x, viewport.y, 0.0, 1.0);
        if state.draws.render(&mut pass, world, view).is_err() || !bindings.complete() {
            return false;
        }
    }
    {
        let mut pass = context.begin_tracked_render_pass(RenderPassDescriptor {
            label: Some("compose reduced smoke on selected physical samples"),
            color_attachments: &[Some(RenderPassColorAttachment {
                view: shaded,
                depth_slice: None,
                resolve_target: None,
                ops: Operations {
                    load: LoadOp::Load,
                    store: StoreOp::Store,
                },
            })],
            ..default()
        });
        pass.set_render_pipeline(compose);
        pass.set_bind_group(0, &join, &[]);
        pass.draw(0..3, 0..1);
    }
    true
}

fn resize_colour(world: &mut World, extent: UVec2) {
    if world
        .resource::<Colour>()
        .0
        .as_ref()
        .is_some_and(|(current, _, _)| *current == extent)
    {
        return;
    }
    let device = world.resource::<RenderDevice>();
    let colour = device
        .create_texture(&TextureDescriptor {
            label: Some("reduced colour and transmittance for thin geometry"),
            size: Extent3d {
                width: extent.x.div_ceil(SCALE),
                height: extent.y.div_ceil(SCALE),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: FORMAT,
            usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        })
        .create_view(&TextureViewDescriptor::default());
    // The main smoke viewport may be smaller under DLSS. Reduce and
    // composite the companion's private depth at its own output extent.
    let viewport = super::viewport_uniform(device, extent);
    world.resource_mut::<Colour>().0 = Some((extent, colour, viewport));
}
