//! A private two-sample colour/depth span for source mesh cutouts and panes.
use bevy::{
    asset::uuid_handle,
    pbr::{MainTransmissivePassDelegate, MainTransmissivePassInput, Transmissive3d},
    prelude::*,
    render::{
        RenderApp, RenderStartup,
        render_phase::SortedRenderPhase,
        render_resource::*,
        renderer::{RenderAdapter, RenderContext, RenderDevice},
    },
    shader::ShaderDefVal,
};
use std::{
    collections::HashMap,
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

const SHADER: Handle<Shader> = uuid_handle!("05b397e7-f815-4c14-86d5-3d3cc235ebe8");
const MAIN: TextureFormat = TextureFormat::Rgba16Float;
const CODE: TextureFormat = TextureFormat::Rgb10a2Unorm;
const TOUCHED: TextureFormat = TextureFormat::R8Unorm;
const DEPTH: TextureFormat = TextureFormat::Depth32Float;
const TWO: TextureUsages = TextureUsages::RENDER_ATTACHMENT.union(TextureUsages::TEXTURE_BINDING);

pub(crate) fn supported(adapter: &RenderAdapter, device: &RenderDevice) -> bool {
    device
        .features()
        .contains(wgpu::Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES)
        && adapter
            .get_downlevel_capabilities()
            .flags
            .contains(wgpu::DownlevelFlags::DEPTH_TEXTURE_AND_BUFFER_COPIES)
        && [CODE, TOUCHED, DEPTH].into_iter().all(|format| {
            let caps = adapter.get_texture_format_features(format);
            caps.allowed_usages.contains(TWO)
                && caps
                    .flags
                    .contains(TextureFormatFeatureFlags::MULTISAMPLE_X2)
        })
}

#[derive(Resource)]
struct Pipeline {
    seed: CachedRenderPipelineId,
    copy: [CachedRenderPipelineId; 2],
    resolve: CachedRenderPipelineId,
    seed_layout: BindGroupLayoutDescriptor,
    copy_layout: BindGroupLayoutDescriptor,
    resolve_layout: BindGroupLayoutDescriptor,
    state: Mutex<State>,
    reported: AtomicBool,
    draw_failed: AtomicBool,
}

#[derive(Default)]
struct State {
    variants: HashMap<(CachedRenderPipelineId, Pass), CachedRenderPipelineId>,
    targets: Option<Targets>,
}

struct Targets {
    extent: Extent3d,
    prior_depth: Texture,
    prior_depth_view: TextureView,
    colour: TextureView,
    touched: TextureView,
    depth: TextureView,
    lane_colour: Texture,
    lane_view: TextureView,
}

#[derive(Clone, Copy, Hash, Eq, PartialEq)]
enum Pass {
    Rail,
    Pane(usize),
}

pub(crate) fn install(app: &mut App) {
    app.world_mut()
        .resource_mut::<Assets<Shader>>()
        .insert(
            SHADER.id(),
            Shader::from_wgsl(include_str!("object_samples.wgsl"), "object_samples.wgsl"),
        )
        .expect("install object sample shader");
    if let Some(render) = app.get_sub_app_mut(RenderApp) {
        render
            .insert_resource(MainTransmissivePassDelegate(draw))
            .add_systems(RenderStartup, prepare);
    }
}

fn view_binding(binding: u32, depth: bool, multisampled: bool) -> BindGroupLayoutEntry {
    BindGroupLayoutEntry {
        binding,
        visibility: ShaderStages::FRAGMENT,
        ty: BindingType::Texture {
            sample_type: if depth {
                TextureSampleType::Depth
            } else {
                TextureSampleType::Float { filterable: false }
            },
            view_dimension: TextureViewDimension::D2,
            multisampled,
        },
        count: None,
    }
}

fn colour_target(format: TextureFormat) -> Option<ColorTargetState> {
    Some(ColorTargetState {
        format,
        blend: None,
        write_mask: ColorWrites::ALL,
    })
}

fn prepare(
    mut commands: Commands,
    cache: Res<PipelineCache>,
    adapter: Res<RenderAdapter>,
    device: Res<RenderDevice>,
) {
    if !supported(&adapter, &device) {
        return;
    }
    let seed_layout = BindGroupLayoutDescriptor::new(
        "mesh samples seed",
        &[view_binding(0, false, false), view_binding(1, true, false)],
    );
    let copy_layout =
        BindGroupLayoutDescriptor::new("mesh samples pane input", &[view_binding(0, false, true)]);
    let resolve_layout = BindGroupLayoutDescriptor::new(
        "mesh samples resolve",
        &[
            view_binding(0, false, true),
            view_binding(1, false, true),
            view_binding(2, true, true),
        ],
    );
    let queue = |name: &'static str,
                 definitions,
                 layout: &BindGroupLayoutDescriptor,
                 targets,
                 count,
                 depth| {
        cache.queue_render_pipeline(RenderPipelineDescriptor {
            label: Some(name.into()),
            layout: vec![layout.clone()],
            vertex: VertexState {
                shader: SHADER,
                entry_point: Some("fullscreen".into()),
                ..default()
            },
            fragment: Some(FragmentState {
                shader: SHADER,
                entry_point: Some(name.into()),
                shader_defs: definitions,
                targets,
            }),
            multisample: MultisampleState { count, ..default() },
            depth_stencil: if depth {
                Some(DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(CompareFunction::Always),
                    stencil: default(),
                    bias: default(),
                })
            } else {
                None
            },
            ..default()
        })
    };
    commands.insert_resource(Pipeline {
        seed: queue(
            "seed",
            vec!["GRID_OBJECT_SAMPLE_SEED".into()],
            &seed_layout,
            vec![colour_target(CODE), colour_target(TOUCHED)],
            2,
            true,
        ),
        copy: std::array::from_fn(|lane| {
            queue(
                "copy_lane",
                vec![
                    "GRID_OBJECT_SAMPLE_COPY".into(),
                    ShaderDefVal::Int("GRID_OBJECT_SAMPLE_LANE".into(), lane as i32),
                ],
                &copy_layout,
                vec![colour_target(MAIN)],
                1,
                false,
            )
        }),
        resolve: queue(
            "resolve",
            vec!["GRID_OBJECT_SAMPLE_RESOLVE".into()],
            &resolve_layout,
            vec![colour_target(MAIN)],
            1,
            true,
        ),
        seed_layout,
        copy_layout,
        resolve_layout,
        state: Mutex::default(),
        reported: AtomicBool::new(false),
        draw_failed: AtomicBool::new(false),
    });
}

impl Targets {
    fn new(device: &RenderDevice, extent: Extent3d) -> Self {
        let texture = |label, format, sample_count, usage| {
            device.create_texture(&TextureDescriptor {
                label: Some(label),
                size: extent,
                mip_level_count: 1,
                sample_count,
                dimension: TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
            })
        };
        let prior_depth = texture(
            "mesh samples centre depth",
            DEPTH,
            1,
            TextureUsages::COPY_DST | TextureUsages::TEXTURE_BINDING,
        );
        let lane_colour = texture(
            "mesh samples transmission snapshot",
            MAIN,
            1,
            TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC,
        );
        Self {
            extent,
            prior_depth_view: prior_depth.create_view(&default()),
            prior_depth,
            colour: texture("mesh samples RGB10A2", CODE, 2, TWO).create_view(&default()),
            touched: texture("mesh samples activity", TOUCHED, 2, TWO).create_view(&default()),
            depth: texture("mesh samples Depth32", DEPTH, 2, TWO).create_view(&default()),
            lane_view: lane_colour.create_view(&default()),
            lane_colour,
        }
    }
}

fn pass_kind(d: &RenderPipelineDescriptor) -> Option<Pass> {
    let f = d.fragment.as_ref()?;
    let has = |name| {
        f.shader_defs
            .iter()
            .any(|d| matches!(d, ShaderDefVal::Bool(key, true) if key == name))
    };
    if f.shader == super::foundation_backing::SHADER && has("OBJECT_COVERAGE_QUARTER") {
        Some(Pass::Rail)
    } else if has("GRID_SCENERY_GLASS_ENCODED") {
        Some(Pass::Pane(0))
    } else {
        None
    }
}

fn variant(mut d: RenderPipelineDescriptor, pass: Pass) -> Option<RenderPipelineDescriptor> {
    let z = d.depth_stencil.as_ref()?;
    if d.multisample.count != 1
        || z.format != DEPTH
        || z.depth_compare != Some(CompareFunction::GreaterEqual)
        || z.depth_write_enabled != Some(true)
    {
        return None;
    }
    let f = d.fragment.as_mut()?;
    let [Some(target)] = f.targets.as_mut_slice() else {
        return None;
    };
    if target.format != MAIN || target.write_mask != ColorWrites::ALL {
        return None;
    }
    target.format = CODE;
    f.targets.push(colour_target(TOUCHED));
    d.multisample.count = 2;
    match pass {
        Pass::Rail => {
            f.shader_defs.push("GRID_OBJECT_SAMPLE_RAIL".into());
            d.multisample.alpha_to_coverage_enabled = true;
            d.label = Some("mesh samples rail".into());
        }
        Pass::Pane(lane) => {
            f.shader_defs.push("GRID_OBJECT_SAMPLE_PANE".into());
            d.multisample.mask = 1 << lane;
            d.label = Some("mesh samples pane".into());
        }
    }
    Some(d)
}

#[derive(Default)]
struct Ordered {
    rails: SortedRenderPhase<Transmissive3d>,
    panes: [SortedRenderPhase<Transmissive3d>; 2],
}

fn plan(
    cache: &PipelineCache,
    state: &mut State,
    phase: &SortedRenderPhase<Transmissive3d>,
) -> Option<Ordered> {
    let mut phases = Ordered::default();
    let mut ready = true;
    for item in phase.items.values() {
        let desc = cache.get_render_pipeline_descriptor(item.pipeline);
        let kind = pass_kind(desc)?;
        let mut append = |target: &mut SortedRenderPhase<Transmissive3d>, pass| {
            let key = (item.pipeline, pass);
            let id = if let Some(&id) = state.variants.get(&key) {
                id
            } else {
                let id = cache.queue_render_pipeline(variant(desc.clone(), pass)?);
                state.variants.insert(key, id);
                id
            };
            ready &= cache.get_render_pipeline(id).is_some();
            target.add_retained(Transmissive3d {
                sorting_info: item.sorting_info,
                distance: item.distance,
                pipeline: id,
                entity: item.entity,
                draw_function: item.draw_function,
                batch_range: item.batch_range.clone(),
                extra_index: item.extra_index.clone(),
                indexed: item.indexed,
            });
            Some(())
        };
        match kind {
            Pass::Rail => append(&mut phases.rails, Pass::Rail)?,
            Pass::Pane(_) => {
                for (lane, pane) in phases.panes.iter_mut().enumerate() {
                    append(pane, Pass::Pane(lane))?;
                }
            }
        }
    }
    (ready && !phases.rails.items.is_empty()).then_some(phases)
}

fn load_colour(view: &TextureView) -> RenderPassColorAttachment<'_> {
    RenderPassColorAttachment {
        view,
        depth_slice: None,
        resolve_target: None,
        ops: Operations {
            load: LoadOp::Load,
            store: StoreOp::Store,
        },
    }
}

fn load_depth(view: &TextureView) -> RenderPassDepthStencilAttachment<'_> {
    RenderPassDepthStencilAttachment {
        view,
        depth_ops: Some(Operations {
            load: LoadOp::Load,
            store: StoreOp::Store,
        }),
        stencil_ops: None,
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

fn draw(input: MainTransmissivePassInput, ctx: &mut RenderContext) -> bool {
    let world = input.world;
    let Some(p) = world.get_resource::<Pipeline>() else {
        return false;
    };
    let Some(transmission) = input.transmission else {
        return false;
    };
    let main = input.target.main_texture();
    let depth = &input.depth.texture;
    let extent = main.size();
    if input.settings.steps != 1
        || input.target.sampled_main_texture().is_some()
        || input.camera.physical_target_size != Some(UVec2::new(extent.width, extent.height))
        || main.format() != MAIN
        || !main.usage().contains(TextureUsages::TEXTURE_BINDING)
        || depth.format() != DEPTH
        || depth.sample_count() != 1
        || depth.size() != extent
        || !depth.usage().contains(TextureUsages::COPY_SRC)
        || transmission.texture.size() != extent
        || transmission.texture.format() != MAIN
        || p.draw_failed.load(Ordering::Relaxed)
    {
        return false;
    }
    let cache = world.resource::<PipelineCache>();
    let (Some(seed), [Some(copy_a), Some(copy_b)], Some(resolve)) = (
        cache.get_render_pipeline(p.seed),
        p.copy.map(|id| cache.get_render_pipeline(id)),
        cache.get_render_pipeline(p.resolve),
    ) else {
        return false;
    };
    let mut state = p.state.lock().expect("mesh samples state");
    let Some(phases) = plan(cache, &mut state, input.phase) else {
        return false;
    };
    let device = ctx.render_device();
    if state.targets.as_ref().is_none_or(|t| t.extent != extent) {
        state.targets = Some(Targets::new(device, extent));
    }
    let targets = state.targets.as_ref().unwrap();
    let seed_group = device.create_bind_group(
        "mesh samples seed",
        &cache.get_bind_group_layout(&p.seed_layout),
        &BindGroupEntries::sequential((
            input.target.main_texture_view(),
            &targets.prior_depth_view,
        )),
    );
    let copy_group = device.create_bind_group(
        "mesh samples lane snapshot",
        &cache.get_bind_group_layout(&p.copy_layout),
        &BindGroupEntries::sequential((&targets.colour,)),
    );
    let resolve_group = device.create_bind_group(
        "mesh samples resolve",
        &cache.get_bind_group_layout(&p.resolve_layout),
        &BindGroupEntries::sequential((&targets.colour, &targets.touched, &targets.depth)),
    );
    ctx.command_encoder().copy_texture_to_texture(
        depth_copy(depth),
        depth_copy(&targets.prior_depth),
        extent,
    );
    let lanes = [
        Some(load_colour(&targets.colour)),
        Some(load_colour(&targets.touched)),
    ];
    {
        let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
            label: Some("mesh samples seed and rail"),
            color_attachments: &lanes,
            depth_stencil_attachment: Some(load_depth(&targets.depth)),
            ..default()
        });
        pass.set_render_pipeline(seed);
        pass.set_bind_group(0, &seed_group, &[]);
        pass.draw(0..3, 0..1);
        if let Err(error) = phases.rails.render(&mut pass, world, input.view_entity) {
            error!("mesh sample rail draw failed: {error:?}");
            p.draw_failed.store(true, Ordering::Relaxed);
            return false;
        }
    }
    for (phase, copy) in phases.panes.iter().zip([copy_a, copy_b]) {
        if phase.items.is_empty() {
            break;
        }
        {
            let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
                label: Some("mesh samples pane backing"),
                color_attachments: &[Some(load_colour(&targets.lane_view))],
                ..default()
            });
            pass.set_render_pipeline(copy);
            pass.set_bind_group(0, &copy_group, &[]);
            pass.draw(0..3, 0..1);
        }
        ctx.command_encoder().copy_texture_to_texture(
            targets.lane_colour.as_image_copy(),
            transmission.texture.as_image_copy(),
            extent,
        );
        let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
            label: Some("mesh samples pane with lane depth"),
            color_attachments: &lanes,
            depth_stencil_attachment: Some(load_depth(&targets.depth)),
            ..default()
        });
        if let Err(error) = phase.render(&mut pass, world, input.view_entity) {
            error!("mesh sample pane draw failed: {error:?}");
            p.draw_failed.store(true, Ordering::Relaxed);
            return false;
        }
    }
    let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
        label: Some("mesh samples resolve after pane"),
        color_attachments: &[Some(input.target.get_color_attachment())],
        depth_stencil_attachment: Some(input.depth.get_attachment(StoreOp::Store)),
        ..default()
    });
    pass.set_render_pipeline(resolve);
    pass.set_bind_group(0, &resolve_group, &[]);
    pass.draw(0..3, 0..1);
    if !p.reported.swap(true, Ordering::Relaxed) {
        println!(
            "mesh_sample_coverage samples=2 rails={} panes={} pane_backing=per_lane",
            phases.rails.items.len(),
            phases.panes[0].items.len()
        );
    }
    true
}
