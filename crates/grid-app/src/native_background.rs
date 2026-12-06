//! Provide current scene samples for newly visible depthless background.
use bevy::{
    anti_alias::dlss::{Dlss, DlssPerfQualityMode},
    asset::uuid_handle,
    core_pipeline::{
        Core3dSystems, FullscreenShader, prepass::ViewPrepassTextures, schedule::Core3d,
    },
    diagnostic::FrameCount,
    prelude::*,
    render::{
        RenderApp, RenderStartup,
        camera::TemporalJitter,
        render_resource::{
            binding_types::{texture_2d, texture_depth_2d, uniform_buffer},
            *,
        },
        renderer::{RenderContext, RenderDevice, RenderQueue, ViewQuery},
        view::{ExtractedView, RetainedViewEntity, ViewTarget},
    },
};

use super::DlaaView;

const PREPARE_SHADER: Handle<Shader> = uuid_handle!("be908caa-f52a-4f66-9c95-61671cf520da");
const COMPOSE_SHADER: Handle<Shader> = uuid_handle!("c12c9e6d-8be3-40ef-870f-f2fbd0008d40");
const FORMAT: TextureFormat = TextureFormat::Rgba16Float;

#[derive(Resource)]
struct Pipelines {
    capture: (BindGroupLayoutDescriptor, CachedRenderPipelineId),
    compose: (BindGroupLayoutDescriptor, CachedRenderPipelineId),
}

#[derive(Clone, Copy, Default, ShaderType)]
struct Parameters {
    world_from_current_clip: Mat4,
    previous_clip_from_world: Mat4,
}

struct Previous {
    frame: u32,
    view: RetainedViewEntity,
    size: Extent3d,
    depth: TextureId,
    clip_from_world: Mat4,
}

#[derive(Default)]
struct Cache {
    last: Option<Previous>,
    saved: Option<(Extent3d, TextureView)>,
    parameters: UniformBuffer<Parameters>,
}

#[derive(Resource, Default)]
struct Recovery(Option<Sample>);

struct Sample {
    frame: u32,
    view: RetainedViewEntity,
    native_input: TextureId,
    rgb_and_coverage: TextureView,
    raster_shift: Vec2,
}

impl Recovery {
    fn sample(
        &self,
        frame: u32,
        view: RetainedViewEntity,
        previous_input: TextureId,
    ) -> Option<&Sample> {
        self.0.as_ref().filter(|sample| {
            sample.frame == frame && sample.view == view && sample.native_input == previous_input
        })
    }
}

pub(super) fn install(app: &mut App) {
    if app.get_sub_app(RenderApp).is_none() {
        return;
    }
    let mut shaders = app.world_mut().resource_mut::<Assets<Shader>>();
    for (id, source, name) in [
        (
            PREPARE_SHADER,
            include_str!("native_background_capture.wgsl"),
            "native_background_capture.wgsl",
        ),
        (
            COMPOSE_SHADER,
            include_str!("native_background_compose.wgsl"),
            "native_background_compose.wgsl",
        ),
    ] {
        if let Err(error) = shaders.insert(id.id(), Shader::from_wgsl(source, name)) {
            error!("Cannot register native background recovery: {error}");
            return;
        }
    }
    app.sub_app_mut(RenderApp)
        .init_resource::<Recovery>()
        .add_systems(RenderStartup, initialize)
        .add_systems(
            Core3d,
            (
                capture
                    .after(Core3dSystems::MainPass)
                    .before(Core3dSystems::EarlyPostProcess),
                compose
                    .in_set(super::BackgroundComposed)
                    .after(Core3dSystems::EarlyPostProcess)
                    .before(Core3dSystems::PostProcess),
            ),
        );
}

fn initialize(
    mut commands: Commands,
    cache: Res<PipelineCache>,
    fullscreen: Res<FullscreenShader>,
) {
    let capture = BindGroupLayoutDescriptor::new(
        "native background recovery inputs",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::FRAGMENT,
            (
                texture_depth_2d(),
                texture_depth_2d(),
                texture_2d(TextureSampleType::Float { filterable: false }),
                uniform_buffer::<Parameters>(false),
            ),
        ),
    );
    let compose = BindGroupLayoutDescriptor::new(
        "native background output",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::FRAGMENT,
            (
                texture_2d(TextureSampleType::Float { filterable: false }),
                texture_2d(TextureSampleType::Float { filterable: false }),
                uniform_buffer::<Vec4>(false),
            ),
        ),
    );
    let queue = |label: &'static str, layout, shader| {
        cache.queue_render_pipeline(RenderPipelineDescriptor {
            label: Some(label.into()),
            layout: vec![layout],
            vertex: fullscreen.to_vertex_state(),
            fragment: Some(FragmentState {
                shader,
                targets: vec![Some(FORMAT.into())],
                ..default()
            }),
            ..default()
        })
    };
    commands.insert_resource(Pipelines {
        capture: (
            capture.clone(),
            queue("save current background", capture, PREPARE_SHADER),
        ),
        compose: (
            compose.clone(),
            queue("recover native background", compose, COMPOSE_SHADER),
        ),
    });
}

fn allocate(device: &RenderDevice, size: Extent3d) -> TextureView {
    device
        .create_texture(&TextureDescriptor {
            label: Some("current background HDR and previous occlusion"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: FORMAT,
            usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        })
        .create_view(&TextureViewDescriptor::default())
}

type NativeView<'w, 's> = ViewQuery<
    'w,
    's,
    (
        &'static ExtractedView,
        &'static Dlss,
        &'static ViewTarget,
        &'static ViewPrepassTextures,
        Option<&'static TemporalJitter>,
    ),
    With<DlaaView>,
>;

// Bevy supplies the independent view, render-device and per-frame resources.
#[allow(clippy::too_many_arguments)]
fn capture(
    view: NativeView,
    frame: Res<FrameCount>,
    stages: Res<Pipelines>,
    pipelines: Res<PipelineCache>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
    mut context: RenderContext,
    mut cache: Local<Cache>,
    mut recovery: ResMut<Recovery>,
) {
    recovery.0 = None;
    let (view, dlss, target, prepass, jitter) = view.into_inner();
    let size = prepass.size;
    if dlss.perf_quality_mode != DlssPerfQualityMode::Dlaa
        || view.viewport != UVec4::new(0, 0, size.width, size.height)
        || size.width == 0
        || size.height == 0
        || size.depth_or_array_layers != 1
        || target.main_texture_format() != FORMAT
        || target.main_texture().size() != size
    {
        cache.last = None;
        return;
    }
    let Some(depth) = prepass.depth.as_ref() else {
        return;
    };
    let Some(previous_depth) = depth.previous_frame_texture.as_ref() else {
        return;
    };
    if depth.texture.texture.sample_count() != 1
        || previous_depth.texture.sample_count() != 1
        || depth.texture.texture.size() != size
        || previous_depth.texture.size() != size
        || depth.texture.texture.id() == previous_depth.texture.id()
    {
        return;
    }
    let mut projection = view.clip_from_view;
    let pixel_size = Vec2::new(size.width as f32, size.height as f32);
    if let Some(jitter) = jitter {
        jitter.jitter_projection(&mut projection, pixel_size);
    }
    let world_from_view = view.world_from_view.to_matrix();
    let view_from_clip = projection.inverse();
    let world_from_current_clip = world_from_view * view_from_clip;
    let clip_from_world = projection * world_from_view.inverse();
    let jittered_origin = projection * view.clip_from_view.inverse() * Vec4::W;
    let raster_shift = Vec2::new(jittered_origin.x, jittered_origin.y) / jittered_origin.w
        * pixel_size
        * Vec2::new(0.5, -0.5);
    // At depth zero the clip ray must represent infinity, not a finite surface.
    if !world_from_current_clip.is_finite()
        || !clip_from_world.is_finite()
        || !raster_shift.is_finite()
        || Vec3::new(
            view_from_clip.x_axis.w,
            view_from_clip.y_axis.w,
            view_from_clip.w_axis.w,
        )
        .abs()
        .max_element()
            > 1e-6
    {
        cache.last = None;
        return;
    }
    let previous = cache.last.replace(Previous {
        frame: frame.0,
        view: view.retained_view_entity,
        size,
        depth: depth.texture.texture.id(),
        clip_from_world,
    });
    let Some(previous) = previous.filter(|previous| {
        !dlss.reset
            && previous.frame.wrapping_add(1) == frame.0
            && previous.view == view.retained_view_entity
            && previous.size == size
            && previous.depth == previous_depth.texture.id()
    }) else {
        return;
    };
    let Some(render_pipeline) = pipelines.get_render_pipeline(stages.capture.1) else {
        return;
    };
    if cache
        .saved
        .as_ref()
        .is_none_or(|(allocated, _)| *allocated != size)
    {
        cache.saved = Some((size, allocate(&device, size)));
    }
    cache.parameters.set(Parameters {
        world_from_current_clip,
        previous_clip_from_world: previous.clip_from_world,
    });
    cache.parameters.write_buffer(&device, &queue);
    let Some(parameters) = cache.parameters.binding() else {
        return;
    };
    let Some((_, saved)) = cache.saved.as_ref() else {
        return;
    };
    let inputs = device.create_bind_group(
        "native background recovery inputs",
        &pipelines.get_bind_group_layout(&stages.capture.0),
        &BindGroupEntries::sequential((
            &depth.texture.default_view,
            &previous_depth.default_view,
            target.main_texture_view(),
            parameters,
        )),
    );
    {
        let mut pass = context.begin_tracked_render_pass(RenderPassDescriptor {
            label: Some("preserve current HDR for newly visible background"),
            color_attachments: &[Some(RenderPassColorAttachment {
                view: saved,
                depth_slice: None,
                resolve_target: None,
                ops: Operations::default(),
            })],
            ..default()
        });
        pass.set_render_pipeline(render_pipeline);
        pass.set_bind_group(0, &inputs, &[]);
        pass.draw(0..3, 0..1);
    }
    recovery.0 = Some(Sample {
        frame: frame.0,
        view: view.retained_view_entity,
        native_input: target.main_texture().id(),
        rgb_and_coverage: saved.clone(),
        raster_shift,
    });
}

#[allow(clippy::too_many_arguments)]
fn compose(
    view: ViewQuery<(&ExtractedView, &ViewTarget), With<DlaaView>>,
    frame: Res<FrameCount>,
    recovery: Res<Recovery>,
    stages: Res<Pipelines>,
    pipelines: Res<PipelineCache>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
    mut context: RenderContext,
    mut shift: Local<UniformBuffer<Vec4>>,
) {
    let (view, target) = view.into_inner();
    // In the native pass Bevy swaps the HDR pair. If it skipped reconstruction,
    // the saved input is still active and there is nothing to recover.
    let Some(sample) = recovery.sample(
        frame.0,
        view.retained_view_entity,
        target.main_texture_other().id(),
    ) else {
        return;
    };
    let Some(pipeline) = pipelines.get_render_pipeline(stages.compose.1) else {
        return;
    };
    shift.set(sample.raster_shift.extend(0.0).extend(0.0));
    shift.write_buffer(&device, &queue);
    let Some(uniform) = shift.binding() else {
        return;
    };
    let write = target.post_process_write();
    let inputs = device.create_bind_group(
        "native background output",
        &pipelines.get_bind_group_layout(&stages.compose.0),
        &BindGroupEntries::sequential((write.source, &sample.rgb_and_coverage, uniform)),
    );
    let mut pass = context.begin_tracked_render_pass(RenderPassDescriptor {
        label: Some("recover native background"),
        color_attachments: &[Some(RenderPassColorAttachment {
            view: write.destination,
            depth_slice: None,
            resolve_target: None,
            ops: Operations::default(),
        })],
        ..default()
    });
    pass.set_render_pipeline(pipeline);
    pass.set_bind_group(0, &inputs, &[]);
    pass.draw(0..3, 0..1);
    if crate::dev::var("GRID_NATIVE_BACKGROUND_TRACE").as_deref() == Ok("1") {
        println!("native_background_recovery applied=true frame={}", frame.0);
    }
}
