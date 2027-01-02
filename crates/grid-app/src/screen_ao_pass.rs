//! Vehicle contact mask for the viewer, after depth and before road colour.
use bevy::{
    asset::uuid_handle,
    camera::MainPassResolutionOverride,
    core_pipeline::{
        Core3dSystems, FullscreenShader, prepass::ViewPrepassTextures, schedule::Core3d,
    },
    image::ImageSampler,
    prelude::*,
    render::{
        RenderApp, RenderStartup,
        camera::TemporalJitter,
        extract_component::{ExtractComponent, ExtractComponentPlugin},
        diagnostic::RecordDiagnostics,
        render_asset::RenderAssets,
        render_resource::{binding_types::*, *},
        renderer::{RenderContext, RenderQueue, ViewQuery},
        storage::{GpuShaderBuffer, ShaderBuffer},
        texture::GpuImage,
        view::ExtractedView,
    },
};

const SHADER: Handle<Shader> = uuid_handle!("d032bfd1-380d-45d7-9249-7040fc500508");
const FORMAT: TextureFormat = TextureFormat::Rgba8Unorm;

use super::Volumes;

#[derive(Clone, Component, ExtractComponent)]
pub(super) struct ScreenAoView {
    pub mask: Handle<Image>,
    pub atlas: Handle<Image>,
    pub volumes: Handle<ShaderBuffer>,
}

#[derive(Clone, Copy, Debug, Default, ShaderType)]
struct View {
    world_from_clip: Mat4,
    depth_origin: UVec2,
    scene_extent: UVec2,
    mask_extent: UVec2,
}

#[derive(Resource)]
struct Pipelines {
    single: Pipeline,
    coverage: Option<Pipeline>,
}

struct Pipeline {
    layout: BindGroupLayoutDescriptor,
    id: CachedRenderPipelineId,
}

pub(super) fn mask_size(extent: UVec2) -> UVec2 {
    (extent / 2).max(UVec2::ONE)
}

pub(super) fn white_mask(extent: UVec2) -> Image {
    let extent = mask_size(extent);
    let mut image = Image::new_target_texture(extent.x, extent.y, FORMAT, None);
    image.texture_descriptor.label = Some("Source vehicle screen AO");
    image.texture_descriptor.usage |= TextureUsages::COPY_SRC;
    image.data = Some(vec![255; extent.x as usize * extent.y as usize * 4]);
    image.sampler = ImageSampler::linear();
    image
}

pub(super) fn install(app: &mut App) {
    app.world_mut()
        .resource_mut::<Assets<Shader>>()
        .insert(
            SHADER.id(),
            Shader::from_wgsl(
                include_str!("screen_ao.wgsl"),
                "source_vehicle_screen_ao.wgsl",
            ),
        )
        .expect("unique screen AO shader");
    app.add_plugins(ExtractComponentPlugin::<ScreenAoView>::default());
    app.sub_app_mut(RenderApp)
        .add_systems(RenderStartup, prepare)
        .add_systems(
            Core3d,
            render
                .after(Core3dSystems::Prepass)
                .before(Core3dSystems::MainPass),
        );
}

fn prepare(mut commands: Commands, triangle: Res<FullscreenShader>, cache: Res<PipelineCache>) {
    let prepare_variant = |multisampled| {
        let layout = BindGroupLayoutDescriptor::new(
            "source screen AO bindings",
            &BindGroupLayoutEntries::sequential(
                ShaderStages::FRAGMENT,
                (
                    if multisampled {
                        texture_depth_2d_multisampled()
                    } else {
                        texture_depth_2d()
                    },
                    texture_2d_array(TextureSampleType::Float { filterable: true }),
                    sampler(SamplerBindingType::Filtering),
                    uniform_buffer::<View>(false),
                    uniform_buffer::<Volumes>(false),
                ),
            ),
        );
        let id = cache.queue_render_pipeline(RenderPipelineDescriptor {
            label: Some("source screen AO".into()),
            layout: vec![layout.clone()],
            vertex: triangle.to_vertex_state(),
            fragment: Some(FragmentState {
                shader: SHADER,
                shader_defs: if multisampled {
                    vec!["MULTISAMPLED".into()]
                } else {
                    vec![]
                },
                entry_point: Some("screen_ao".into()),
                targets: vec![Some(ColorTargetState {
                    format: FORMAT,
                    blend: None,
                    write_mask: ColorWrites::ALL,
                })],
            }),
            ..default()
        });
        Pipeline { layout, id }
    };
    commands.insert_resource(Pipelines {
        single: prepare_variant(false),
        coverage: cfg!(target_os = "macos").then(|| prepare_variant(true)),
    });
}

/// The view components `render` reads.
type ViewInputs = (
    &'static ScreenAoView,
    &'static ExtractedView,
    Option<&'static ViewPrepassTextures>,
    &'static Msaa,
    Option<&'static MainPassResolutionOverride>,
    Option<&'static TemporalJitter>,
);

#[allow(clippy::too_many_arguments)]
fn render(
    query: ViewQuery<ViewInputs>,
    pipelines: Res<Pipelines>,
    cache: Res<PipelineCache>,
    images: Res<RenderAssets<GpuImage>>,
    buffers: Res<RenderAssets<GpuShaderBuffer>>,
    queue: Res<RenderQueue>,
    mut uniform: Local<UniformBuffer<View>>,
    (shade_pipelines, shades): (
        Option<Res<crate::night_shadows::shade::Pipelines>>,
        Option<Res<crate::night_shadows::Frame>>,
    ),
    mut context: RenderContext,
) {
    let (screen, view, prepass, msaa, resolution, jitter) = query.into_inner();
    let coverage = pipelines
        .coverage
        .as_ref()
        .filter(|_| *msaa == Msaa::Sample4);
    let pipeline = coverage.unwrap_or(&pipelines.single);
    let Some(mask) = images.get(&screen.mask) else {
        return;
    };
    let scene_extent =
        resolution.map_or(UVec2::new(view.viewport.z, view.viewport.w), |size| size.0);
    // Upscalers can set the main-pass extent in the render world, after
    // the shared image was allocated. Use its top-left subrect this frame.
    let allocation = UVec2::new(mask.texture.width(), mask.texture.height());
    let mask_extent = mask_size(scene_extent);
    let depth_origin = UVec2::new(view.viewport.x, view.viewport.y);
    let inputs = prepass
        .filter(|prepass| {
            (*msaa == Msaa::Off || coverage.is_some())
                && scene_extent.min_element() > 0
                && mask_extent.cmple(allocation).all()
                && (depth_origin + scene_extent)
                    .cmple(UVec2::new(prepass.size.width, prepass.size.height))
                    .all()
        })
        .and_then(|prepass| {
            prepass
                .depth_view()
                .zip(images.get(&screen.atlas))
                .zip(buffers.get(&screen.volumes))
        });
    let work = cache.get_render_pipeline(pipeline.id).zip(inputs).map(
        |(pipeline_state, ((depth, atlas), volumes))| {
            let view_from_world = view.world_from_view.to_matrix().inverse();
            let clip_from_world = if let Some(jitter) = jitter {
                let mut projection = view.clip_from_view;
                jitter.jitter_projection(&mut projection, scene_extent.as_vec2());
                projection * view_from_world
            } else {
                view.clip_from_world
                    .unwrap_or(view.clip_from_view * view_from_world)
            };
            let params = View {
                world_from_clip: clip_from_world.inverse(),
                depth_origin,
                scene_extent,
                mask_extent,
            };
            uniform.set(params);
            let device = context.render_device();
            uniform.write_buffer(device, &queue);
            let bindings = BindGroupEntries::sequential((
                depth,
                &atlas.texture_view,
                &atlas.sampler,
                uniform.binding().expect("prepared view uniform"),
                volumes.buffer.as_entire_buffer_binding(),
            ));
            let group = device.create_bind_group(
                "source screen AO bindings",
                &cache.get_bind_group_layout(&pipeline.layout),
                &bindings,
            );
            // Shadows of the cars under the street lamps (night_shadows.rs).
            let shade = crate::night_shadows::shade::bind(
                shade_pipelines.as_deref(),
                shades.as_deref(),
                &cache,
                &images,
                device,
                &queue,
                depth,
                *msaa != Msaa::Off,
                uniform.binding().expect("prepared view uniform"),
            );
            (pipeline_state, group, shade)
        },
    );
    let diagnostics = context.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();
    let timed = diagnostics.time_span(context.command_encoder(), "ground_mask");
    let mut pass = context
        .command_encoder()
        .begin_render_pass(&RenderPassDescriptor {
            label: Some("source screen AO"),
            color_attachments: &[Some(RenderPassColorAttachment {
                view: &mask.texture_view,
                depth_slice: None,
                resolve_target: None,
                ops: Operations {
                    load: LoadOp::Clear(LinearRgba::WHITE.into()),
                    store: StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
    if let Some((pipeline_state, group, shade)) = work {
        let size = mask_extent.as_vec2();
        pass.set_viewport(0., 0., size.x, size.y, 0., 1.);
        pass.set_pipeline(pipeline_state);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
        if let Some((pipeline_state, group)) = &shade {
            pass.set_pipeline(pipeline_state);
            pass.set_bind_group(0, group, &[]);
            pass.draw(0..3, 0..1);
        }
    }
    drop(pass);
    timed.end(context.command_encoder());
}
