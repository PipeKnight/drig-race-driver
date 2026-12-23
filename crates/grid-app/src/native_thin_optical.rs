//! Replay the optical foreground on the exact samples owned by thin geometry.
use std::sync::Mutex;

use bevy::{
    asset::uuid_handle,
    core_pipeline::{FullscreenShader, core_3d::Transparent3d},
    diagnostic::FrameCount,
    pbr::Transmissive3d,
    prelude::*,
    render::{
        RenderApp, RenderStartup,
        render_phase::{SortedRenderPhase, ViewSortedRenderPhases},
        render_resource::*,
        renderer::{RenderContext, RenderDevice},
        view::{RetainedViewEntity, ViewDepthTexture, ViewTarget},
    },
};

const SHADER: Handle<Shader> = uuid_handle!("c194ad20-3afb-4a46-869b-ecaaa96779a7");
const FORMAT: TextureFormat = TextureFormat::Rgba16Float;
const SAMPLES: u32 = 4;

#[derive(Clone)]
pub(super) struct Layers {
    pub(super) extent: UVec2,
    mask: TextureView,
    foreground: TextureView,
}

impl Layers {
    pub(super) fn mask(&self) -> &TextureView {
        &self.mask
    }
}

#[derive(Resource)]
pub(super) struct Pipelines {
    seed: (BindGroupLayoutDescriptor, CachedRenderPipelineId),
    finish: (BindGroupLayoutDescriptor, CachedRenderPipelineId),
    layers: Mutex<Option<Layers>>,
    refusal: Mutex<Option<&'static str>>,
}

pub(super) fn install(app: &mut App) -> bool {
    let shader = Shader::from_wgsl(
        include_str!("native_thin_optical.wgsl"),
        "native_thin_optical.wgsl",
    );
    if let Err(error) = app
        .world_mut()
        .resource_mut::<Assets<Shader>>()
        .insert(SHADER.id(), shader)
    {
        error!("Could not register optical coverage replay: {error}");
        return false;
    }
    app.sub_app_mut(RenderApp)
        .add_systems(RenderStartup, initialize);
    true
}

fn initialize(mut commands: Commands, cache: Res<PipelineCache>, shader: Res<FullscreenShader>) {
    let binding = |multisampled| BindingType::Texture {
        sample_type: TextureSampleType::Float { filterable: false },
        view_dimension: TextureViewDimension::D2,
        multisampled,
    };
    let capture = BindGroupLayoutDescriptor::new(
        "current thin sample source",
        &BindGroupLayoutEntries::sequential(ShaderStages::FRAGMENT, (binding(true),)),
    );
    let composite = BindGroupLayoutDescriptor::new(
        "current thin coverage and foreground",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::FRAGMENT,
            (binding(true), binding(true), binding(false)),
        ),
    );
    let queue = |label, entry, layout: &BindGroupLayoutDescriptor, count, depth_stencil| {
        cache.queue_render_pipeline(RenderPipelineDescriptor {
            label: Some(label),
            layout: vec![layout.clone()],
            vertex: shader.to_vertex_state(),
            fragment: Some(FragmentState {
                shader: SHADER,
                entry_point: Some(entry),
                targets: vec![Some(FORMAT.into())],
                ..default()
            }),
            multisample: MultisampleState { count, ..default() },
            depth_stencil,
            ..default()
        })
    };
    let depth = DepthStencilState {
        format: TextureFormat::Depth32Float,
        depth_write_enabled: Some(false),
        depth_compare: Some(CompareFunction::Always),
        stencil: StencilState::default(),
        bias: DepthBiasState::default(),
    };
    commands.insert_resource(Pipelines {
        seed: (
            capture.clone(),
            queue(
                "seed thin foreground samples".into(),
                "seed".into(),
                &capture,
                SAMPLES,
                Some(depth),
            ),
        ),
        finish: (
            composite.clone(),
            queue(
                "merge thin foreground samples".into(),
                "finish".into(),
                &composite,
                1,
                None,
            ),
        ),
        layers: Mutex::default(),
        refusal: Mutex::default(),
    });
}

impl Pipelines {
    pub(super) fn layers(
        &self,
        extent: UVec2,
        render_device: &RenderDevice,
        cache: &PipelineCache,
    ) -> Option<Layers> {
        cache.get_render_pipeline(self.seed.1)?;
        cache.get_render_pipeline(self.finish.1)?;
        let mut current = self.layers.lock().unwrap();
        if current.as_ref().is_none_or(|value| value.extent != extent) {
            let allocate = |label| {
                render_device
                    .create_texture(&TextureDescriptor {
                        label: Some(label),
                        size: Extent3d {
                            width: extent.x,
                            height: extent.y,
                            depth_or_array_layers: 1,
                        },
                        mip_level_count: 1,
                        sample_count: SAMPLES,
                        dimension: TextureDimension::D2,
                        format: FORMAT,
                        usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
                        view_formats: &[],
                    })
                    .create_view(&TextureViewDescriptor::default())
            };
            *current = Some(Layers {
                extent,
                mask: allocate("opaque thin sample mask"),
                foreground: allocate("shaded opaque thin samples"),
            });
        }
        current.clone()
    }
}

// Screen-space refraction needs the main HDR colour. Neither scratch pass
// supplies it, so check both live views before recording their commands.
pub(super) fn transmission_clear(
    world: &World,
    key: RetainedViewEntity,
    native: RetainedViewEntity,
    pipeline: &Pipelines,
) -> bool {
    let reason = match world.get_resource::<ViewSortedRenderPhases<Transmissive3d>>() {
        None => "missing transmission phase resource",
        Some(phases) => {
            if [key, native]
                .iter()
                .all(|key| phases.get(key).is_some_and(|phase| phase.items.is_empty()))
            {
                return true;
            }
            "active screen-space transmission"
        }
    };
    trace_refusal(pipeline, Some(reason));
    false
}

/// Keep the engine's full-size smoke replay after ordinary transparency.
fn split_phase(
    world: &World,
    key: RetainedViewEntity,
    native: RetainedViewEntity,
    cache: &PipelineCache,
) -> Result<
    (
        SortedRenderPhase<Transparent3d>,
        SortedRenderPhase<Transparent3d>,
        bool,
    ),
    &'static str,
> {
    let frame = world.resource::<FrameCount>().0;
    let optical_smoke = crate::smoke_boundary::current_optical_smoke(world, native, frame);
    let reduced = optical_smoke.is_some_and(|(_, reduced)| reduced.is_some());
    if reduced && !crate::smoke_reduced::thin_coverage::prepared(world, frame, key) {
        return Err("current reduced smoke bindings not prepared");
    }
    let phases = world
        .get_resource::<ViewSortedRenderPhases<Transparent3d>>()
        .ok_or("missing transparent phase resource")?;
    let companion = &phases
        .get(&key)
        .ok_or("missing companion transparent phase")?
        .items;
    let main = &phases
        .get(&native)
        .ok_or("missing native transparent phase")?
        .items;
    if !super::in_order(
        companion.values().map(|row| row.entity.1),
        main.values().map(|row| row.entity.1),
    ) {
        // The companion sees only the thin parts' screen rectangle (row
        // 550), so it may hold fewer items, but in the same optical order.
        return Err("companion optical order differs");
    }
    let mut surface = SortedRenderPhase::default();
    let mut smoke = SortedRenderPhase::default();
    for row in companion.values() {
        cache
            .get_render_pipeline(row.pipeline)
            .ok_or("companion optical pipeline is not ready")?;
        let pipeline = cache.get_render_pipeline_descriptor(row.pipeline);
        if pipeline.multisample.count != SAMPLES
            || pipeline
                .depth_stencil
                .as_ref()
                .is_none_or(|depth| depth.format != TextureFormat::Depth32Float)
            || !pipeline.fragment.as_ref().is_some_and(|fragment| {
                fragment.targets.len() == 1
                    && fragment.targets[0]
                        .as_ref()
                        .is_some_and(|output| output.format == FORMAT)
            })
        {
            return Err("incompatible companion optical attachments");
        }
        let pass = if optical_smoke
            .is_some_and(|(smoke, _)| smoke.owned.items.contains_key(&row.entity))
        {
            if row.batch_range.len() > 1 {
                return Err("companion smoke item owns adjacent draws");
            }
            &mut smoke
        } else {
            &mut surface
        };
        pass.add_retained(crate::smoke_boundary_core::copy_item(row));
    }
    Ok((surface, smoke, reduced))
}

fn trace_refusal(pipeline: &Pipelines, reason: Option<&'static str>) {
    if crate::dev::var("GRID_NATIVE_THIN_TRACE").as_deref() == Ok("1") {
        let mut last = pipeline.refusal.lock().unwrap();
        if *last != reason {
            if let Some(reason) = reason {
                println!("native_thin_optical refusal={reason}");
            }
            *last = reason;
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn shade(
    world: &World,
    view: Entity,
    key: RetainedViewEntity,
    main: RetainedViewEntity,
    layers: &Layers,
    depth: &ViewDepthTexture,
    pipeline: &Pipelines,
    ctx: &mut RenderContext,
) -> bool {
    let cache = world.resource::<PipelineCache>();
    let planned = split_phase(world, key, main, cache);
    trace_refusal(pipeline, planned.as_ref().err().copied());
    let Ok((surface, smoke, reduced)) = planned else {
        return false;
    };
    let Some(seed) = cache.get_render_pipeline(pipeline.seed.1) else {
        return false;
    };
    let layout = cache.get_bind_group_layout(&pipeline.seed.0);
    let sources = ctx.render_device().create_bind_group(
        "thin samples for optical shading",
        &layout,
        &BindGroupEntries::sequential((&layers.mask,)),
    );
    let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
        label: Some("optical foreground on thin samples"),
        color_attachments: &[Some(RenderPassColorAttachment {
            view: &layers.foreground,
            depth_slice: None,
            resolve_target: None,
            ops: Operations {
                load: LoadOp::Clear(bevy::color::LinearRgba::NONE.into()),
                store: StoreOp::Store,
            },
        })],
        depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
            view: depth.view(),
            depth_ops: Some(Operations {
                load: LoadOp::Load,
                store: StoreOp::Store,
            }),
            stencil_ops: None,
        }),
        ..default()
    });
    pass.set_render_pipeline(seed);
    pass.set_bind_group(0, &sources, &[]);
    pass.draw(0..3, 0..1);
    let surfaces_drawn = surface.render(&mut pass, world, view).is_ok();
    if !reduced {
        return surfaces_drawn && smoke.render(&mut pass, world, view).is_ok();
    }
    drop(pass);
    let drawn = surfaces_drawn
        && crate::smoke_reduced::thin_coverage::shade(world, ctx, view, depth, &layers.foreground);
    if drawn && crate::dev::var("GRID_NATIVE_THIN_TRACE").as_deref() == Ok("1") {
        println!(
            "native_thin_reduced_smoke drawn=true frame={}",
            world.resource::<FrameCount>().0
        );
    }
    drawn
}

pub(super) fn compose(
    target: &ViewTarget,
    layers: &Layers,
    pipeline: &Pipelines,
    cache: &PipelineCache,
    context: &mut RenderContext,
) -> bool {
    let texture = target.main_texture();
    if UVec2::new(texture.width(), texture.height()) != layers.extent
        || texture.sample_count() != 1
        || texture.format() != FORMAT
    {
        return false;
    }
    let Some(finish) = cache.get_render_pipeline(pipeline.finish.1) else {
        return false;
    };
    let layout = cache.get_bind_group_layout(&pipeline.finish.0);
    let write = target.post_process_write();
    let sources = context.render_device().create_bind_group(
        "thin foreground with native scene",
        &layout,
        &BindGroupEntries::sequential((&layers.mask, &layers.foreground, write.source)),
    );
    let mut pass = context
        .command_encoder()
        .begin_render_pass(&RenderPassDescriptor {
            label: Some("composite optical foreground on thin geometry"),
            color_attachments: &[Some(RenderPassColorAttachment {
                view: write.destination,
                depth_slice: None,
                resolve_target: None,
                ops: Operations::default(),
            })],
            ..default()
        });
    pass.set_pipeline(finish);
    pass.set_bind_group(0, &sources, &[]);
    pass.draw(0..3, 0..1);
    true
}
