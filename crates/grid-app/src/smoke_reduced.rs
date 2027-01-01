//! Reduced-resolution tyre smoke buffer (F645), after the original's
//! pfx_half_smoke path (docs/TYRE_SMOKE_RESEARCH.md §7, docs/SMOKE_RENDER_COST.md).
//! Where the automatic boundary (smoke_boundary/live.rs) replays the
//! smoke groups, they draw at half width and height into a colour and
//! transmittance target, tested against and faded in front of the nearest
//! scene depth under each texel (the original's soft fade, tyre_smoke.wgsl),
//! and one full-size pass composes `smoke + transmittance * scene` with a
//! depth-weighted upsample at edges. Both work on display values, as the
//! original's integer render target does (its `SRGBWRITEENABLE` stays off). Pipelines still compiling, a source
//! pipeline this does not cover or a scene depth that cannot be sampled keep
//! the full-size replay for that frame. The pipelines are queued on every
//! automatic replay frame, with or without sprites, so they compile at the
//! start behind the warm-up cover (`pipeline_warmup`) and the first tyre
//! smoke of a race builds none (docs/PIPELINE_WARMUP.md §2.2).
use crate::smoke_boundary::attachments::Capability;
use crate::tyre_smoke::{SmokeDepth, SmokeMaterial};
use bevy::{
    asset::uuid_handle,
    core_pipeline::FullscreenShader,
    image::ToExtents,
    prelude::*,
    render::{
        RenderApp, RenderStartup,
        extract_resource::ExtractResourcePlugin,
        render_phase::TrackedRenderPass,
        render_resource::{
            binding_types::{texture_2d, texture_depth_2d, texture_depth_2d_multisampled, uniform_buffer},
            *,
        },
        renderer::{RenderContext, RenderDevice},
        texture::{CachedTexture, GpuImage, TextureCache},
        view::{ViewDepthTexture, ViewTarget},
    },
};
use std::collections::HashMap;

const SHADER: Handle<Shader> = uuid_handle!("8b4e2d71-3f5a-4c09-a6e8-1d7c9b2f5e40");
/// Smoke display colour weighted by coverage (RGB) and transmittance (A).
const FORMAT: TextureFormat = TextureFormat::Rgba16Float;
/// Reduction per axis. The original's layer is named half size; its creator
/// divides the configured 1280x720 by four per axis (§7.2).
const SCALE: u32 = 2;

#[cfg(feature = "dlaa")]
#[path = "native_thin_reduced.rs"]
pub(crate) mod thin_coverage;

/// pfx_half_smoke's colour ONE/ONE_MINUS_SRC_ALPHA and alpha
/// ZERO/ONE_MINUS_SRC_ALPHA, for a fragment whose colour is not yet
/// multiplied by its alpha.
const ACCUMULATE: BlendState = BlendState {
    color: BlendComponent {
        src_factor: BlendFactor::SrcAlpha,
        dst_factor: BlendFactor::OneMinusSrcAlpha,
        operation: BlendOperation::Add,
    },
    alpha: BlendComponent {
        src_factor: BlendFactor::Zero,
        dst_factor: BlendFactor::OneMinusSrcAlpha,
        operation: BlendOperation::Add,
    },
};
/// pfx_compose_no_alpha: scene × transmittance + smoke, scene alpha kept.
/// Used on a multisampled scene; a single-sample compose reads the scene and
/// writes the sum made on display values (`over_scene` in the shader).
const COMPOSE: BlendState = BlendState {
    color: BlendComponent {
        src_factor: BlendFactor::One,
        dst_factor: BlendFactor::SrcAlpha,
        operation: BlendOperation::Add,
    },
    alpha: BlendComponent {
        src_factor: BlendFactor::Zero,
        dst_factor: BlendFactor::One,
        operation: BlendOperation::Add,
    },
};

/// The reduction and composition pipelines and the reduced variant of each
/// source smoke pipeline, queued once and kept.
#[derive(Resource)]
pub(crate) struct Pipelines {
    vertex: VertexState,
    /// Indexed by a multisampled scene depth.
    reduce_layouts: [BindGroupLayoutDescriptor; 2],
    compose_layouts: [BindGroupLayoutDescriptor; 2],
    reduce: HashMap<bool, CachedRenderPipelineId>,
    compose: HashMap<(TextureFormat, u32), CachedRenderPipelineId>,
    viewport_buffer: Option<(UVec2, Buffer)>,
    smoke: HashMap<CachedRenderPipelineId, Option<CachedRenderPipelineId>>,
    refused: bool,
}

/// This frame's reduced targets, bind groups and pipelines.
pub(crate) struct Frame {
    reduce: CachedRenderPipelineId,
    compose: CachedRenderPipelineId,
    smoke: Vec<(CachedRenderPipelineId, CachedRenderPipelineId)>,
    colour: CachedTexture,
    /// Copy of the scene the single-sample compose reads.
    before: Option<CachedTexture>,
    depth: TextureView,
    reduce_group: BindGroup,
    compose_group: BindGroup,
    viewport: UVec2,
}

/// Makes the viewer's scene depth sampleable, sizes the reduced depth image
/// and queues the shared pipelines.
pub(crate) fn install(app: &mut App) -> std::io::Result<()> {
    if !app.world().contains_resource::<SmokeDepth>() {
        // No tyre smoke loaded: the full-size replay has nothing to draw either.
        println!("smoke_reduced enabled=false reason=no-tyre-smoke");
        return Ok(());
    }
    app.world_mut()
        .resource_mut::<Assets<Shader>>()
        .insert(
            SHADER.id(),
            Shader::from_wgsl(include_str!("smoke_reduced.wgsl"), "smoke_reduced.wgsl"),
        )
        .map_err(|e| std::io::Error::other(e.to_string()))?;
    app.add_systems(PostUpdate, (sampleable_depth, size_depth))
        .add_plugins(ExtractResourcePlugin::<SmokeDepth>::default());
    app.get_sub_app_mut(RenderApp)
        .ok_or_else(|| std::io::Error::other("reduced smoke needs renderer"))?
        .add_systems(RenderStartup, init);
    println!("smoke_reduced scale=1/{SCALE} format={FORMAT:?} depth=nearest fade=2.5/m compose=depth-weighted");
    Ok(())
}

fn sampleable_depth(mut cameras: Query<&mut Camera3d, With<crate::ViewerCamera>>) {
    for mut camera in &mut cameras {
        let usage = TextureUsages::from(camera.depth_texture_usages);
        if !usage.contains(TextureUsages::TEXTURE_BINDING) {
            camera.depth_texture_usages = (usage | TextureUsages::TEXTURE_BINDING).into();
        }
    }
}

/// Keeps the reduced depth image at the reduced size of the viewer's target.
fn size_depth(
    cameras: Query<&Camera, With<crate::ViewerCamera>>,
    depth: Res<SmokeDepth>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<SmokeMaterial>>,
    smoke: Query<&MeshMaterial3d<SmokeMaterial>>,
) {
    let Some(size) = cameras
        .iter()
        .filter(|c| c.is_active)
        .find_map(|c| c.physical_target_size())
    else {
        return;
    };
    let size = size.map(|v| v.div_ceil(SCALE));
    let handles: Vec<_> = smoke.iter().map(|m| m.0.id()).collect();
    if let Some(rebound) = resize_depth(size, &depth.0, &mut images, &mut materials, &handles) {
        println!("smoke_depth size={}x{} rebound={rebound}", size.x, size.y);
    }
}

/// Replaces the reduced depth image with one of `size` and marks every smoke
/// material that binds it changed, so its bind group is rebuilt with the new
/// texture; None when the image already has that size. Bevy 0.19 emits
/// `AssetEvent::Modified` only on a mutable dereference of `get_mut`'s guard:
/// a bare `get_mut` left the old, smaller texture bound after a window resize,
/// and the smoke's soft fade read stale depth inside the old screen rectangle
/// (a ghost of the old frame through smoke; F742). Returns how many
/// materials were marked.
fn resize_depth(
    size: UVec2,
    depth: &Handle<Image>,
    images: &mut Assets<Image>,
    materials: &mut Assets<SmokeMaterial>,
    smoke: &[AssetId<SmokeMaterial>],
) -> Option<usize> {
    if images.get(depth).is_some_and(|i| i.size() == size) {
        return None;
    }
    images.insert(depth, SmokeDepth::image(size)).ok()?;
    let mut rebound = 0;
    for &id in smoke.iter().collect::<std::collections::HashSet<_>>() {
        if let Some(mut material) = materials.get_mut(id) {
            let _: &mut SmokeMaterial = &mut material;
            rebound += 1;
        }
    }
    Some(rebound)
}

fn init(mut commands: Commands, fullscreen: Res<FullscreenShader>) {
    commands.insert_resource(Pipelines::new(fullscreen.to_vertex_state()));
}

/// Where pipelines are queued: the render world's cache, or a stand-in in tests.
pub(crate) trait Queue {
    fn queue(&self, descriptor: RenderPipelineDescriptor) -> CachedRenderPipelineId;
    fn descriptor(&self, id: CachedRenderPipelineId) -> RenderPipelineDescriptor;
}

impl Queue for PipelineCache {
    fn queue(&self, descriptor: RenderPipelineDescriptor) -> CachedRenderPipelineId {
        self.queue_render_pipeline(descriptor)
    }
    fn descriptor(&self, id: CachedRenderPipelineId) -> RenderPipelineDescriptor {
        self.get_render_pipeline_descriptor(id).clone()
    }
}

/// A view's reduction and composition pipelines and the reduced variant of
/// each source.
type Queued = (
    CachedRenderPipelineId,
    CachedRenderPipelineId,
    Vec<(CachedRenderPipelineId, CachedRenderPipelineId)>,
);

/// Queues (once each) the reduction and composition pipelines of a view with
/// `capability` and the reduced variant of each source smoke pipeline; None
/// when the buffer was refused or a source is not covered. The automatic
/// replay calls this every frame, also without sprites: the empty smoke
/// groups are replayed from the start, so these compile behind the warm-up
/// cover instead of on the first smoke of a race (1 frame each in F740).
pub(crate) fn queue(
    pipelines: &mut Pipelines,
    cache: &impl Queue,
    capability: Capability,
    sources: impl IntoIterator<Item = CachedRenderPipelineId>,
) -> Option<Queued> {
    if pipelines.refused {
        return None;
    }
    let reduce = pipelines.reduce(cache, capability.samples > 1);
    let compose = pipelines.compose(cache, capability.format, capability.samples);
    let mut smoke = Vec::new();
    for source in sources {
        smoke.push((source, pipelines.smoke(cache, source)?));
    }
    Some((reduce, compose, smoke))
}

impl Pipelines {
    fn new(vertex: VertexState) -> Self {
        let layouts = |multisampled: bool| {
        let float = texture_2d(TextureSampleType::Float { filterable: false });
        let scene = if multisampled {
            texture_depth_2d_multisampled()
        } else {
            texture_depth_2d()
        };
        (
            BindGroupLayoutDescriptor::new(
                "tyre smoke depth reduction",
                &BindGroupLayoutEntries::with_indices(
                    ShaderStages::FRAGMENT, ((0, scene), (3, uniform_buffer::<UVec4>(false))),
                ),
            ),
            if multisampled {
                BindGroupLayoutDescriptor::new(
                    "tyre smoke compose",
                    &BindGroupLayoutEntries::sequential(
                        ShaderStages::FRAGMENT,
                        (scene, float, texture_depth_2d(), uniform_buffer::<UVec4>(false)),
                    ),
                )
            } else {
                BindGroupLayoutDescriptor::new(
                    "tyre smoke compose",
                    &BindGroupLayoutEntries::sequential(
                        ShaderStages::FRAGMENT,
                        (scene, float, texture_depth_2d(), uniform_buffer::<UVec4>(false), float),
                    ),
                )
            },
        )
    };
        let (single, multi) = (layouts(false), layouts(true));
        Pipelines {
            vertex,
            reduce_layouts: [single.0, multi.0],
            compose_layouts: [single.1, multi.1],
            reduce: HashMap::new(),
            compose: HashMap::new(),
            viewport_buffer: None,
            smoke: HashMap::new(),
            refused: false,
        }
    }

    fn fullscreen(
        &self,
        label: &'static str,
        entry: &'static str,
        layout: &BindGroupLayoutDescriptor,
        multisampled: bool,
    ) -> RenderPipelineDescriptor {
        RenderPipelineDescriptor {
            label: Some(label.into()),
            layout: vec![layout.clone()],
            vertex: self.vertex.clone(),
            fragment: Some(FragmentState {
                shader: SHADER,
                shader_defs: if multisampled {
                    vec!["MULTISAMPLED".into()]
                } else {
                    vec![]
                },
                entry_point: Some(entry.into()),
                targets: vec![],
            }),
            ..default()
        }
    }

    fn reduce(&mut self, cache: &impl Queue, multisampled: bool) -> CachedRenderPipelineId {
        if let Some(id) = self.reduce.get(&multisampled) {
            return *id;
        }
        let layout = &self.reduce_layouts[multisampled as usize];
        let mut descriptor =
            self.fullscreen("tyre smoke depth reduction", "downsample", layout, multisampled);
        descriptor.depth_stencil = Some(DepthStencilState {
            format: TextureFormat::Depth32Float,
            depth_write_enabled: Some(true),
            depth_compare: Some(CompareFunction::Always),
            stencil: default(),
            bias: default(),
        });
        let id = cache.queue(descriptor);
        self.reduce.insert(multisampled, id);
        id
    }

    fn compose(&mut self, cache: &impl Queue, format: TextureFormat, samples: u32) -> CachedRenderPipelineId {
        if let Some(id) = self.compose.get(&(format, samples)) {
            return *id;
        }
        let multisampled = samples > 1;
        let layout = &self.compose_layouts[multisampled as usize];
        let mut descriptor = self.fullscreen("tyre smoke compose", "compose", layout, multisampled);
        if let Some(fragment) = descriptor.fragment.as_mut() {
            fragment.targets = vec![Some(ColorTargetState {
                format,
                blend: multisampled.then_some(COMPOSE),
                write_mask: ColorWrites::COLOR,
            })];
        }
        descriptor.multisample.count = samples;
        let id = cache.queue(descriptor);
        self.compose.insert((format, samples), id);
        id
    }

    /// The reduced variant of a source smoke pipeline, queued once.
    fn smoke(&mut self, cache: &impl Queue, source: CachedRenderPipelineId) -> Option<CachedRenderPipelineId> {
        *self
            .smoke
            .entry(source)
            .or_insert_with(|| reduced_smoke(&cache.descriptor(source)).map(|descriptor| cache.queue(descriptor)))
    }
}

/// The source smoke pipeline drawn into the reduced target: one sample,
/// accumulating blend, the soft fade on; shader, layout and depth test kept.
/// None for a pipeline this does not cover (not straight alpha blending).
fn reduced_smoke(source: &RenderPipelineDescriptor) -> Option<RenderPipelineDescriptor> {
    let mut descriptor = source.clone();
    let fragment = descriptor.fragment.as_mut()?;
    let target = fragment.targets.first_mut()?.as_mut()?;
    if target.blend != Some(BlendState::ALPHA_BLENDING) {
        return None;
    }
    *target = ColorTargetState {
        format: FORMAT,
        blend: Some(ACCUMULATE),
        write_mask: ColorWrites::ALL,
    };
    fragment.shader_defs.push("TYRE_SMOKE_REDUCED".into());
    descriptor.multisample = MultisampleState::default();
    descriptor.label = Some(
        format!("{} reduced", descriptor.label.as_deref().unwrap_or("tyre smoke")).into(),
    );
    Some(descriptor)
}

fn viewport_uniform(device: &RenderDevice, size: UVec2) -> Buffer {
    let bytes = [
        size.x.to_le_bytes(), size.y.to_le_bytes(),
        0u32.to_le_bytes(), 0u32.to_le_bytes(),
    ].concat();
    device.create_buffer_with_data(
        &BufferInitDescriptor { label: Some("tyre smoke active viewport"), contents: &bytes, usage: BufferUsages::UNIFORM }
    )
}

/// Readies this frame's reduced targets for the owned smoke draws whose
/// pipelines are `sources`, or None to keep the full-size replay.
#[allow(clippy::too_many_arguments)]
pub(crate) fn prepare(
    pipelines: &mut Pipelines,
    cache: &PipelineCache,
    device: &RenderDevice,
    textures: &mut TextureCache,
    depth: &ViewDepthTexture,
    reduced_depth: Option<&GpuImage>,
    capability: Capability,
    sources: impl IntoIterator<Item = CachedRenderPipelineId>,
) -> Option<Frame> {
    let (reduce, compose, smoke) = queue(pipelines, cache, capability, sources)?;
    if !depth.texture.usage().contains(TextureUsages::TEXTURE_BINDING) {
        return None;
    }
    let size = Extent3d {
        width: capability.size.x.div_ceil(SCALE),
        height: capability.size.y.div_ceil(SCALE),
        depth_or_array_layers: 1,
    };
    // The image follows a resize one frame later.
    let reduced_depth = reduced_depth.filter(|i| i.texture.size() == size)?.texture_view.clone();
    let multisampled = capability.samples > 1;
    for id in [reduce, compose].into_iter().chain(smoke.iter().map(|s| s.1)) {
        match cache.get_render_pipeline_state(id) {
            CachedPipelineState::Ok(_) => {}
            CachedPipelineState::Err(error) => {
                println!("smoke_reduced event=refused full_size_replay=true error={error}");
                pipelines.refused = true;
                return None;
            }
            _ => return None,
        }
    }
    let colour = textures.get(
        device,
        TextureDescriptor {
            label: Some("tyre smoke reduced colour"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: FORMAT,
            usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        },
    );
    if pipelines.viewport_buffer.as_ref().is_none_or(|(size, _)| *size != capability.viewport) {
        pipelines.viewport_buffer = Some((capability.viewport, viewport_uniform(device, capability.viewport)));
    }
    let (_, viewport) = pipelines.viewport_buffer.as_ref()?;
    let reduce_group = device.create_bind_group(
        "tyre smoke depth reduction",
        &cache.get_bind_group_layout(&pipelines.reduce_layouts[multisampled as usize]),
        &BindGroupEntries::with_indices(((0, depth.view()), (3, viewport.as_entire_buffer_binding()))),
    );
    let before = (!multisampled).then(|| {
        textures.get(
            device,
            TextureDescriptor {
                label: Some("tyre smoke scene before"),
                size: capability.size.to_extents(),
                mip_level_count: 1,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format: capability.format,
                usage: TextureUsages::COPY_DST | TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            },
        )
    });
    let layout = cache.get_bind_group_layout(&pipelines.compose_layouts[multisampled as usize]);
    let compose_group = match &before {
        Some(before) => device.create_bind_group(
            "tyre smoke compose",
            &layout,
            &BindGroupEntries::sequential((
                depth.view(),
                &colour.default_view,
                &reduced_depth,
                viewport.as_entire_buffer_binding(),
                &before.default_view,
            )),
        ),
        None => device.create_bind_group(
            "tyre smoke compose",
            &layout,
            &BindGroupEntries::sequential((
                depth.view(),
                &colour.default_view,
                &reduced_depth,
                viewport.as_entire_buffer_binding(),
            )),
        ),
    };
    Some(Frame {
        reduce,
        compose,
        smoke,
        colour,
        before,
        depth: reduced_depth,
        reduce_group,
        compose_group,
        viewport: capability.viewport,
    })
}

impl Frame {
    /// The reduced variant of a source smoke pipeline.
    pub(crate) fn pipeline(&self, source: CachedRenderPipelineId) -> Option<CachedRenderPipelineId> {
        self.smoke.iter().find(|s| s.0 == source).map(|s| s.1)
    }

    /// Writes the nearest scene depth under each reduced texel.
    pub(crate) fn reduce_depth(&self, context: &mut RenderContext, cache: &PipelineCache) -> Result<(), &'static str> {
        let pipeline = cache
            .get_render_pipeline(self.reduce)
            .ok_or("reduced smoke depth pipeline absent")?;
        let mut pass = context.begin_tracked_render_pass(RenderPassDescriptor {
            label: Some("tyre smoke depth reduction"),
            color_attachments: &[],
            depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                view: &self.depth,
                depth_ops: Some(Operations {
                    load: LoadOp::Clear(0.),
                    store: StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        let extent = self.viewport.map(|value| value.div_ceil(SCALE)).as_vec2();
        pass.set_viewport(0., 0., extent.x, extent.y, 0., 1.);
        pass.set_render_pipeline(pipeline);
        pass.set_bind_group(0, &self.reduce_group, &[]);
        pass.draw(0..3, 0..1);
        Ok(())
    }

    /// The reduced smoke pass: colour cleared to no smoke and full
    /// transmittance, the reduced depth tested read-only (the smoke shader
    /// samples it too), the scene's projection mapped onto exactly half the
    /// full extent.
    pub(crate) fn smoke_pass<'a>(&'a self, context: &'a mut RenderContext) -> TrackedRenderPass<'a> {
        let colours = [Some(RenderPassColorAttachment {
            view: &self.colour.default_view,
            depth_slice: None,
            resolve_target: None,
            ops: Operations {
                load: LoadOp::Clear(LinearRgba::new(0., 0., 0., 1.).into()),
                store: StoreOp::Store,
            },
        })];
        let mut pass = context.begin_tracked_render_pass(RenderPassDescriptor {
            label: Some("tyre smoke reduced"),
            color_attachments: &colours,
            depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                view: &self.depth,
                depth_ops: None,
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        let size = self.viewport.as_vec2() / SCALE as f32;
        pass.set_viewport(0., 0., size.x, size.y, 0., 1.);
        pass
    }

    /// Composes the reduced smoke over the scene.
    pub(crate) fn compose(
        &self,
        context: &mut RenderContext,
        cache: &PipelineCache,
        target: &ViewTarget,
        region: Option<URect>,
    ) -> Result<(), &'static str> {
        let pipeline = cache
            .get_render_pipeline(self.compose)
            .ok_or("reduced smoke compose pipeline absent")?;
        if let Some(before) = &self.before {
            let scene = target.main_texture();
            if !scene.usage().contains(TextureUsages::COPY_SRC) {
                return Err("reduced smoke cannot copy the scene");
            }
            let mut src = scene.as_image_copy();
            let mut dst = before.texture.as_image_copy();
            let mut size = self.viewport;
            if let Some(area) = region {
                src.origin.x = area.min.x;
                src.origin.y = area.min.y;
                dst.origin = src.origin;
                size = area.size();
            }
            context.command_encoder().copy_texture_to_texture(src, dst, size.to_extents());
        }
        let colours = [Some(target.get_color_attachment())];
        let mut pass = context.begin_tracked_render_pass(RenderPassDescriptor {
            label: Some("tyre smoke compose"),
            color_attachments: &colours,
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        let size = self.viewport.as_vec2();
        pass.set_viewport(0., 0., size.x, size.y, 0., 1.);
        pass.set_render_pipeline(pipeline);
        if let Some(area) = region {
            pass.set_scissor_rect(area.min.x, area.min.y, area.width(), area.height());
        }
        pass.set_bind_group(0, &self.compose_group, &[]);
        pass.draw(0..3, 0..1);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// F742: a resize marks every smoke material changed (once each), so the
    /// resized depth image is bound; an unchanged size marks none.
    #[test]
    fn a_depth_resize_marks_the_smoke_materials_changed() {
        #[derive(Resource, Default)]
        struct Seen(Vec<AssetEvent<SmokeMaterial>>);
        fn record(mut seen: ResMut<Seen>, mut events: MessageReader<AssetEvent<SmokeMaterial>>) {
            seen.0.extend(events.read().cloned());
        }
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()))
            .init_asset::<Image>()
            .init_asset::<SmokeMaterial>()
            .init_resource::<Seen>()
            .add_systems(Last, record);
        let world = app.world_mut();
        let depth = world.resource_mut::<Assets<Image>>().add(SmokeDepth::image(UVec2::new(640, 400)));
        let material = world.resource_mut::<Assets<SmokeMaterial>>().add(SmokeMaterial::default());
        app.update();
        app.world_mut().resource_mut::<Seen>().0.clear();
        let resize = |app: &mut App, size: UVec2| {
            let world = app.world_mut();
            world.resource_scope(|world, mut images: Mut<Assets<Image>>| {
                let mut materials = world.resource_mut::<Assets<SmokeMaterial>>();
                // Two smoke entities share the material.
                resize_depth(size, &depth, &mut images, &mut materials, &[material.id(), material.id()])
            })
        };
        assert_eq!(resize(&mut app, UVec2::new(640, 400)), None);
        app.update();
        assert!(app.world().resource::<Seen>().0.is_empty());
        assert_eq!(resize(&mut app, UVec2::new(1280, 685)), Some(1));
        app.update();
        let seen = &app.world().resource::<Seen>().0;
        assert_eq!(seen, &vec![AssetEvent::Modified { id: material.id() }]);
        assert_eq!(app.world().resource::<Assets<Image>>().get(&depth).unwrap().size(), UVec2::new(1280, 685));
    }

    fn source(blend: Option<BlendState>) -> RenderPipelineDescriptor {
        RenderPipelineDescriptor {
            label: Some("smoke".into()),
            fragment: Some(FragmentState {
                shader: SHADER,
                shader_defs: vec!["MULTISAMPLED".into()],
                entry_point: Some("fragment".into()),
                targets: vec![Some(ColorTargetState {
                    format: TextureFormat::Rgba8UnormSrgb,
                    blend,
                    write_mask: ColorWrites::ALL,
                })],
            }),
            depth_stencil: Some(DepthStencilState {
                format: TextureFormat::Depth32Float,
                depth_write_enabled: Some(false),
                depth_compare: Some(CompareFunction::GreaterEqual),
                stencil: default(),
                bias: default(),
            }),
            multisample: MultisampleState {
                count: 4,
                ..default()
            },
            ..default()
        }
    }

    #[test]
    fn reduced_smoke_pipeline_is_single_sample_accumulating_and_faded() {
        let reduced = reduced_smoke(&source(Some(BlendState::ALPHA_BLENDING))).unwrap();
        assert_eq!(reduced.multisample.count, 1);
        let fragment = reduced.fragment.unwrap();
        let target = fragment.targets[0].clone().unwrap();
        assert_eq!(target.format, FORMAT);
        assert_eq!(target.blend, Some(ACCUMULATE));
        assert!(fragment.shader_defs.contains(&"TYRE_SMOKE_REDUCED".into()));
        assert!(fragment.shader_defs.contains(&"MULTISAMPLED".into()));
        // The depth test stays; nothing is written.
        assert_eq!(reduced.depth_stencil, source(None).depth_stencil);
    }

    #[test]
    fn other_blending_keeps_the_full_size_replay() {
        assert!(reduced_smoke(&source(None)).is_none());
        assert!(reduced_smoke(&source(Some(BlendState::PREMULTIPLIED_ALPHA_BLENDING))).is_none());
    }

    #[derive(Default)]
    struct Fake(std::cell::RefCell<Vec<RenderPipelineDescriptor>>);
    impl Queue for Fake {
        fn queue(&self, descriptor: RenderPipelineDescriptor) -> CachedRenderPipelineId {
            let mut queued = self.0.borrow_mut();
            queued.push(descriptor);
            CachedRenderPipelineId::new(queued.len() - 1)
        }
        fn descriptor(&self, id: CachedRenderPipelineId) -> RenderPipelineDescriptor {
            self.0.borrow()[id.id()].clone()
        }
    }

    /// The first smoke builds no pipeline: without sprites the replay already
    /// queues the reduction, the composition (per view format and samples)
    /// and the reduced variant of each covered source, once each; a resize
    /// keeps every key.
    #[test]
    fn pipelines_are_queued_once_before_the_first_smoke() {
        let cache = Fake::default();
        let smoke = cache.queue(source(Some(BlendState::ALPHA_BLENDING)));
        let mut pipelines = Pipelines::new(VertexState::default());
        let view = Capability {
            format: TextureFormat::Rgba16Float,
            samples: 4,
            size: UVec2::new(2560, 1369),
            viewport: UVec2::new(2560, 1369),
            hdr: true,
        };
        let (reduce, compose, reduced) = queue(&mut pipelines, &cache, view, [smoke, smoke]).unwrap();
        assert_eq!(cache.0.borrow().len(), 4, "source, reduction, composition, one variant");
        let variant = reduced[0].1;
        assert_eq!(reduced, vec![(smoke, variant); 2]);
        {
            let queued = cache.0.borrow();
            assert_eq!(queued[reduce.id()].label.as_deref(), Some("tyre smoke depth reduction"));
            assert_eq!(queued[compose.id()].multisample.count, 4);
            // Only a multisampled scene is blended by the target.
            let blend = |id: CachedRenderPipelineId| queued[id.id()].fragment.as_ref().unwrap().targets[0].clone().unwrap().blend;
            assert_eq!(blend(compose), Some(COMPOSE));
            assert_eq!(queued[variant.id()].multisample.count, 1);
            let defs = &queued[variant.id()].fragment.as_ref().unwrap().shader_defs;
            assert!(defs.contains(&"TYRE_SMOKE_REDUCED".into()));
        }
        let resized = Capability {
            size: UVec2::new(1280, 720),
            viewport: UVec2::new(1280, 720),
            ..view
        };
        assert_eq!(
            queue(&mut pipelines, &cache, resized, [smoke]),
            Some((reduce, compose, vec![(smoke, variant)]))
        );
        assert_eq!(cache.0.borrow().len(), 4);
        // A source this does not cover keeps the full-size replay.
        let opaque = cache.queue(source(None));
        assert_eq!(queue(&mut pipelines, &cache, view, [smoke, opaque]), None);
        assert_eq!(cache.0.borrow().len(), 5);
    }

    #[test]
    fn a_single_sample_scene_is_read_and_replaced() {
        let cache = Fake::default();
        let mut pipelines = Pipelines::new(VertexState::default());
        let single = pipelines.compose(&cache, TextureFormat::Rgba16Float, 1);
        let queued = cache.0.borrow();
        let target = queued[single.id()].fragment.as_ref().unwrap().targets[0].clone().unwrap();
        assert_eq!((target.blend, target.write_mask), (None, ColorWrites::COLOR));
        assert_eq!(queued[single.id()].layout[0].entries.len(), 5);
    }

    #[test]
    fn accumulation_and_compose_give_smoke_over_transmitted_scene() {
        // Two layers of straight-alpha smoke over a cleared (0, 1) target,
        // composed over the scene, equal ordinary back-to-front blending.
        let blend = |c: BlendComponent, src: f32, src_a: f32, dst: f32| {
            let factor = |f: BlendFactor| match f {
                BlendFactor::One => 1.,
                BlendFactor::Zero => 0.,
                BlendFactor::SrcAlpha => src_a,
                BlendFactor::OneMinusSrcAlpha => 1. - src_a,
                _ => unreachable!(),
            };
            src * factor(c.src_factor) + dst * factor(c.dst_factor)
        };
        let layers = [(0.8, 0.5), (0.3, 0.25)];
        let (mut c, mut t) = (0f32, 1f32);
        for (colour, alpha) in layers {
            c = blend(ACCUMULATE.color, colour, alpha, c);
            t = blend(ACCUMULATE.alpha, alpha, alpha, t);
        }
        let scene = 0.6;
        let composed = blend(COMPOSE.color, c, t, scene);
        let mut direct = scene;
        for (colour, alpha) in layers {
            direct = colour * alpha + direct * (1. - alpha);
        }
        assert!((composed - direct).abs() < 1e-6, "{composed} {direct}");
    }
}
