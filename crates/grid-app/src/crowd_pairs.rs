//! Resolve spectator coverage from two actual opaque scene lanes before transparent draws.
use bevy::{
    asset::uuid_handle,
    core_pipeline::{
        core_3d::{AlphaMask3d, Opaque3d, main_opaque_pass_3d, main_transparent_pass_3d},
        prepass::DeferredPrepass,
        schedule::{Core3d, Core3dSystems},
    },
    pbr::{DrawMaterial, MainPassZeroAlphaMaterial, main_transmissive_pass_3d},
    prelude::*,
    render::{
        RenderApp, RenderStartup,
        camera::{ExtractedCamera, TemporalJitter},
        render_phase::{DrawFunctions, ViewBinnedRenderPhases},
        render_resource::*,
        renderer::{RenderAdapter, RenderContext, RenderDevice, ViewQuery},
        view::{ExtractedView, ViewDepthTexture, ViewTarget},
    },
    shader::ShaderDefVal,
};
use std::{
    collections::{HashMap, HashSet},
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

const SHADER: Handle<Shader> = uuid_handle!("d7af8795-9713-408c-a75f-68c64048bc3d");
const COLOUR: TextureFormat = TextureFormat::Rgba16Float;
const DEPTH: TextureFormat = TextureFormat::Depth32Float;
const DRAW_SAMPLE: TextureUsages =
    TextureUsages::RENDER_ATTACHMENT.union(TextureUsages::TEXTURE_BINDING);

/// Set by the `no_crowd_pairs` perf switch (`perf_test.rs`, in the mobile
/// base): [`draw`] does nothing, so the crowd cards keep the single-sample
/// edges of the main pass.
pub(crate) static SKIP: AtomicBool = AtomicBool::new(false);

#[derive(Resource)]
struct Pipeline {
    resolve: CachedRenderPipelineId,
    merge: CachedRenderPipelineId,
    resolve_layout: BindGroupLayoutDescriptor,
    merge_layout: BindGroupLayoutDescriptor,
    state: Mutex<State>,
    reported: AtomicBool,
}

#[derive(Default)]
struct State {
    variants: HashMap<CachedRenderPipelineId, [CachedRenderPipelineId; 2]>,
    targets: Option<Targets>,
}

pub(crate) fn install(app: &mut App) {
    app.world_mut()
        .resource_mut::<Assets<Shader>>()
        .insert(
            SHADER.id(),
            Shader::from_wgsl(include_str!("crowd_pairs.wgsl"), "crowd_pairs.wgsl"),
        )
        .expect("install paired crowd resolve shader");
    // The resolve shader imports the lamp attachment codes (row 350).
    crate::car_reflection_overlay::lamp_linear_trial::encoded_lamp_owner::register_attachments(app)
        .expect("install the lamp attachment import of the paired crowd resolve");
    if let Some(render) = app.get_sub_app_mut(RenderApp) {
        render.add_systems(RenderStartup, prepare).add_systems(
            Core3d,
            draw.in_set(Core3dSystems::MainPass)
                .after(main_opaque_pass_3d)
                .before(main_transmissive_pass_3d)
                .before(main_transparent_pass_3d),
        );
    }
}

fn binding(binding: u32, depth: bool, multisampled: bool) -> BindGroupLayoutEntry {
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

fn prepare(
    mut commands: Commands,
    cache: Res<PipelineCache>,
    adapter: Res<RenderAdapter>,
    device: Res<RenderDevice>,
) {
    if !device
        .features()
        .contains(wgpu::Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES)
        || ![COLOUR, DEPTH].into_iter().all(|format| {
            let caps = adapter.get_texture_format_features(format);
            caps.allowed_usages.contains(DRAW_SAMPLE)
                && caps
                    .flags
                    .contains(TextureFormatFeatureFlags::MULTISAMPLE_X2)
        })
    {
        return;
    }
    let resolve_layout = BindGroupLayoutDescriptor::new(
        "crowd 2x resolve",
        &[
            binding(0, false, false),
            binding(1, true, false),
            binding(2, false, false),
            binding(3, true, false),
            binding(4, false, true),
            binding(5, true, true),
        ],
    );
    let merge_layout =
        BindGroupLayoutDescriptor::new("crowd 2x merge", &[binding(0, false, false)]);
    let pass = |entry: &'static str, layout: &BindGroupLayoutDescriptor, defs, write_mask| {
        cache.queue_render_pipeline(RenderPipelineDescriptor {
            label: Some(entry.into()),
            layout: vec![layout.clone()],
            vertex: VertexState {
                shader: SHADER,
                entry_point: Some("fullscreen".into()),
                ..default()
            },
            fragment: Some(FragmentState {
                shader: SHADER,
                shader_defs: defs,
                entry_point: Some(entry.into()),
                targets: vec![Some(ColorTargetState {
                    format: COLOUR,
                    blend: None,
                    write_mask,
                })],
            }),
            ..default()
        })
    };
    commands.insert_resource(Pipeline {
        resolve: pass(
            "resolve_pair",
            &resolve_layout,
            vec!["GRID_CROWD_PAIR_RESOLVE".into()],
            ColorWrites::ALL,
        ),
        merge: pass(
            "merge_pair",
            &merge_layout,
            Vec::new(),
            ColorWrites::ALL - ColorWrites::ALPHA,
        ),
        resolve_layout,
        merge_layout,
        state: Mutex::default(),
        reported: AtomicBool::new(false),
    });
}

struct Layer {
    colour: TextureView,
    depth: TextureView,
}

struct Targets {
    extent: Extent3d,
    layers: [Layer; 2],
    depth_copy: Texture,
    depth_view: TextureView,
    resolved: TextureView,
}

impl Targets {
    fn new(device: &RenderDevice, extent: Extent3d) -> Self {
        let texture = |label, size, format, sample_count| {
            device
                .create_texture(&TextureDescriptor {
                    label: Some(label),
                    size,
                    mip_level_count: 1,
                    sample_count,
                    dimension: TextureDimension::D2,
                    format,
                    usage: DRAW_SAMPLE,
                    view_formats: &[],
                })
                .create_view(&default())
        };
        let layers = std::array::from_fn(|i| {
            // Vulkan's (.25,.25)/(.75,.75) with a .5 viewport offset
            // are the native −.25/+ .25 sites around the integer raster centre.
            let offset = i as u32;
            let size = Extent3d {
                width: extent.width + offset,
                height: extent.height + offset,
                ..extent
            };
            let samples = 1 + offset;
            Layer {
                colour: texture("crowd opaque colour and owner", size, COLOUR, samples),
                depth: texture("crowd opaque depth", size, DEPTH, samples),
            }
        });
        let depth_copy = device.create_texture(&TextureDescriptor {
            label: Some("crowd source depth copy"),
            size: extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: DEPTH,
            usage: TextureUsages::COPY_DST | TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let depth_view = depth_copy.create_view(&default());
        Self {
            extent,
            layers,
            depth_copy,
            depth_view,
            resolved: texture("crowd resolved colour", extent, COLOUR, 1),
        }
    }
}

fn crowd_role(desc: &RenderPipelineDescriptor) -> Option<(bool, bool)> {
    let fragment = desc.fragment.as_ref()?;
    let has = |name| {
        fragment
            .shader_defs
            .iter()
            .any(|d| crate::foundation_backing::def_name(d) == name)
    };
    let card = fragment.shader == crate::crowd_preview::SHADER && has("GRID_CROWD_DISTANCE_FADE");
    let standing =
        fragment.shader == crate::crowd_preview::SHADER && has("GRID_CROWD_STANDING_COVERAGE");
    Some((card, standing))
}

fn replay_variant(
    desc: &RenderPipelineDescriptor,
    two_samples: bool,
) -> Option<RenderPipelineDescriptor> {
    if desc.multisample.count != 1
        || desc.multisample.alpha_to_coverage_enabled
        || desc
            .depth_stencil
            .as_ref()
            .is_none_or(|depth| depth.format != DEPTH)
    {
        return None;
    }
    let (card, standing) = crowd_role(desc)?;
    let mut desc = desc.clone();
    let fragment = desc.fragment.as_mut()?;
    let [Some(target)] = fragment.targets.as_mut_slice() else {
        return None;
    };
    if target.format != COLOUR
        || !target
            .write_mask
            .contains(ColorWrites::ALL - ColorWrites::ALPHA)
    {
        return None;
    }
    let replace_alpha = if card || standing {
        fragment.shader_defs.push("GRID_CROWD_PAIR_OWNER".into());
        BlendComponent::REPLACE
    } else {
        BlendComponent {
            src_factor: BlendFactor::Zero,
            dst_factor: BlendFactor::Zero,
            operation: BlendOperation::Add,
        }
    };
    target.write_mask |= ColorWrites::ALPHA;
    target.blend = Some(BlendState {
        color: target
            .blend
            .map_or(BlendComponent::REPLACE, |blend| blend.color),
        alpha: replace_alpha,
    });
    if two_samples {
        desc.multisample.count = 2;
        fragment.shader_defs.retain(|d| {
            !matches!(
                crate::foundation_backing::def_name(d),
                "GRID_PAINT_INTEGER_PHASE" | "GRID_POD_INTEGER_UV"
            )
        });
        if card {
            fragment
                .shader_defs
                .retain(|d| crate::foundation_backing::def_name(d) != "ALPHA_TO_COVERAGE");
            fragment.shader_defs.extend(
                [
                    "GRID_CROWD_PAIR_CARD",
                    "GRID_SOURCE_CARD_COVERAGE",
                    "GRID_CARD_COVERAGE_2",
                ]
                .map(ShaderDefVal::from),
            );
        }
    }
    Some(desc)
}

fn draw(
    world: &World,
    view: ViewQuery<(
        &ExtractedView,
        &ExtractedCamera,
        &ViewTarget,
        &ViewDepthTexture,
        &Msaa,
    )>,
    mut ctx: RenderContext,
) {
    let view_entity = view.entity();
    // MetalFX views already have a complete centre sample. Keep the
    // ordinary spectators and avoid two more full opaque/cutout passes.
    #[cfg(target_os = "macos")]
    if crate::spatial::uses_scene_sample(world, view_entity) {
        return;
    }
    let (view, camera, target, depth, msaa) = view.into_inner();
    let extent = target.main_texture().size();
    if SKIP.load(Ordering::Relaxed)
        || *msaa != Msaa::Off
        || world
            .get::<MainPassZeroAlphaMaterial>(view_entity)
            .is_none()
        || world.get::<DeferredPrepass>(view_entity).is_some()
        || world.get::<TemporalJitter>(view_entity).is_some()
        || camera.viewport.is_some()
        || camera.physical_target_size != Some(UVec2::new(extent.width, extent.height))
        || target.main_texture().format() != COLOUR
        || depth.texture.size() != extent
        || depth.texture.format() != DEPTH
        || !depth
            .texture
            .usage()
            .intersects(TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_SRC)
    {
        return;
    }
    let Some(pipeline) = world.get_resource::<Pipeline>() else {
        return;
    };
    let device = ctx.render_device();
    if extent.width.max(extent.height) >= device.limits().max_texture_dimension_2d {
        return;
    }
    let cache = world.resource::<PipelineCache>();
    let (Some(resolve), Some(merge)) = (
        cache.get_render_pipeline(pipeline.resolve),
        cache.get_render_pipeline(pipeline.merge),
    ) else {
        return;
    };
    let Some(opaque) = world
        .resource::<ViewBinnedRenderPhases<Opaque3d>>()
        .get(&view.retained_view_entity)
    else {
        return;
    };
    let Some(cutout) = world
        .resource::<ViewBinnedRenderPhases<AlphaMask3d>>()
        .get(&view.retained_view_entity)
    else {
        return;
    };
    let mut ids = HashSet::new();
    // Both phases retain the prepared draw order and the physical main view's bindings.
    macro_rules! collect_bins {
        ($phase:expr, $item:ty) => {{
            let Some(draw) = world
                .resource::<DrawFunctions<$item>>()
                .read()
                .get_id::<DrawMaterial>()
            else {
                return;
            };
            if !$phase.non_mesh_items.is_empty() {
                return;
            }
            for key in $phase
                .multidrawable_meshes
                .keys()
                .chain($phase.batchable_meshes.keys().map(|(key, _)| key))
                .chain($phase.unbatchable_meshes.keys().map(|(key, _)| key))
            {
                if key.draw_function != draw {
                    return;
                }
                ids.insert(key.pipeline);
            }
        }};
    }
    collect_bins!(opaque, Opaque3d);
    collect_bins!(cutout, AlphaMask3d);
    if !ids.iter().any(|&id| {
        crowd_role(cache.get_render_pipeline_descriptor(id))
            .is_some_and(|(card, standing)| card || standing)
    }) {
        return;
    }

    let Ok(mut state) = pipeline.state.lock() else {
        return;
    };
    let mut variants = [
        bevy::platform::collections::HashMap::default(),
        bevy::platform::collections::HashMap::default(),
    ];
    let mut ready = true;
    for id in ids {
        let keys = if let Some(keys) = state.variants.get(&id) {
            *keys
        } else {
            let desc = cache.get_render_pipeline_descriptor(id);
            let (Some(centre), Some(pair)) =
                (replay_variant(desc, false), replay_variant(desc, true))
            else {
                return;
            };
            let keys = [
                cache.queue_render_pipeline(centre),
                cache.queue_render_pipeline(pair),
            ];
            state.variants.insert(id, keys);
            keys
        };
        for (map, key) in variants.iter_mut().zip(keys) {
            if let (Some(stock), Some(replay)) = (
                cache.get_render_pipeline(id),
                cache.get_render_pipeline(key),
            ) {
                map.insert(stock.id(), replay);
            } else {
                ready = false;
            }
        }
    }
    if !ready {
        return;
    }
    if state
        .targets
        .as_ref()
        .is_none_or(|targets| targets.extent != extent)
    {
        state.targets = Some(Targets::new(device, extent));
    }
    let targets = state.targets.as_ref().expect("paired targets allocated");
    for (i, (layer, variants)) in targets.layers.iter().zip(variants).enumerate() {
        let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
            label: Some(if i == 0 {
                "crowd centre ownership"
            } else {
                "crowd paired ownership and colour"
            }),
            color_attachments: &[Some(colour_attachment(&layer.colour, true))],
            depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                view: &layer.depth,
                depth_ops: Some(Operations {
                    load: LoadOp::Clear(0.0),
                    store: StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            ..default()
        });
        pass.set_pipeline_variants(variants);
        if i == 1 {
            pass.set_viewport(
                0.5,
                0.5,
                extent.width as f32,
                extent.height as f32,
                0.0,
                1.0,
            );
            pass.set_scissor_rect(0, 0, extent.width, extent.height);
        }
        if let Err(error) = opaque
            .render(&mut pass, world, view_entity)
            .and_then(|()| cutout.render(&mut pass, world, view_entity))
        {
            warn!("crowd opaque replay declined: {error:?}");
            return;
        }
    }

    let [centre, pair] = &targets.layers;
    let scene_depth = if depth
        .texture
        .usage()
        .contains(TextureUsages::TEXTURE_BINDING)
    {
        depth.view()
    } else {
        let mut source = depth.texture.as_image_copy();
        source.aspect = TextureAspect::DepthOnly;
        let mut copy = targets.depth_copy.as_image_copy();
        copy.aspect = TextureAspect::DepthOnly;
        ctx.command_encoder()
            .copy_texture_to_texture(source, copy, extent);
        &targets.depth_view
    };
    let resolve_group = ctx.render_device().create_bind_group(
        "crowd 2x resolve",
        &cache.get_bind_group_layout(&pipeline.resolve_layout),
        &BindGroupEntries::sequential((
            target.main_texture_view(),
            scene_depth,
            &centre.colour,
            &centre.depth,
            &pair.colour,
            &pair.depth,
        )),
    );
    let merge_group = ctx.render_device().create_bind_group(
        "crowd 2x merge",
        &cache.get_bind_group_layout(&pipeline.merge_layout),
        &BindGroupEntries::sequential((&targets.resolved,)),
    );
    for (shader, group, attachment) in [
        (
            resolve,
            &resolve_group,
            colour_attachment(&targets.resolved, true),
        ),
        (merge, &merge_group, target.get_color_attachment()),
    ] {
        let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
            label: Some("crowd paired resolve"),
            color_attachments: &[Some(attachment)],
            ..default()
        });
        pass.set_render_pipeline(shader);
        pass.set_bind_group(0, group, &[]);
        pass.draw(0..3, 0..1);
    }
    if !pipeline.reported.swap(true, Ordering::Relaxed) {
        println!(
            "crowd_paired_coverage samples=2 independent_depth=true centre_verified_in_shader=true"
        );
    }
}

fn colour_attachment(view: &TextureView, clear: bool) -> RenderPassColorAttachment<'_> {
    RenderPassColorAttachment {
        view,
        depth_slice: None,
        resolve_target: None,
        ops: Operations {
            load: if clear {
                LoadOp::Clear(wgpu::Color::TRANSPARENT)
            } else {
                LoadOp::Load
            },
            store: StoreOp::Store,
        },
    }
}
