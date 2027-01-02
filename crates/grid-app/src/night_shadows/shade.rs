//! The pass of `shade.wgsl`: cars' shadows under derived lamps, multiplied
//! into the ground's screen mask (`ground_ao::ScreenMask`) after the cars' own
//! contact shade.
use super::{ATLAS, DRAWN, Frame, MOST, SOFT, constants};
use bevy::{
    asset::uuid_handle,
    core_pipeline::FullscreenShader,
    prelude::*,
    render::{
        render_asset::RenderAssets,
        render_resource::{binding_types::*, *},
        renderer::{RenderDevice, RenderQueue},
        texture::GpuImage,
    },
};
use std::sync::atomic::Ordering;

const SHADER: Handle<Shader> = uuid_handle!("b2f6cf5e-8f0e-45a5-9a0c-5a2f54f6c3d7");

#[derive(Clone, Copy, Debug, Default, ShaderType)]
pub(super) struct Shade {
    pub rows: [Vec4; 3],
    pub crop: Vec4,
    pub controls: Vec4,
    pub look: Vec4,
}

#[derive(Clone, Debug, Default, ShaderType)]
struct Shades {
    entries: [Shade; MOST],
}

#[derive(Resource)]
pub(crate) struct Pipelines([(BindGroupLayoutDescriptor, CachedRenderPipelineId); 2]);

pub(super) fn add_shader(shaders: &mut Assets<Shader>) {
    shaders
        .insert(SHADER.id(), Shader::from_wgsl(text(), "grid_night_shade.wgsl"))
        .expect("UUID shader asset");
}

pub(super) fn text() -> String {
    let soft = include_str!("soft.wgsl")
        .replace("GRID_ATLAS", "atlas")
        .replace("GRID_SOFT", "soft_atlas")
        .replace("GRID_SAMPLER", "soft_sampler")
        .replace("atlas: i32, soft: i32", "_atlas: i32, soft: i32");
    constants(&include_str!("shade.wgsl").replace("GRID_SHADOW_COMMON", &soft))
}

pub(super) fn prepare(mut commands: Commands, triangle: Res<FullscreenShader>, cache: Res<PipelineCache>) {
    let multiply = BlendComponent {
        src_factor: BlendFactor::Dst,
        dst_factor: BlendFactor::Zero,
        operation: BlendOperation::Add,
    };
    commands.insert_resource(Pipelines([false, true].map(|multisampled| {
        let layout = BindGroupLayoutDescriptor::new(
            "night shade bindings",
            &BindGroupLayoutEntries::sequential(
                ShaderStages::FRAGMENT,
                (
                    if multisampled { texture_depth_2d_multisampled() } else { texture_depth_2d() },
                    texture_2d(TextureSampleType::Float { filterable: false }),
                    uniform_buffer_sized(false, None),
                    uniform_buffer::<Shades>(false),
                    texture_2d(TextureSampleType::Float { filterable: true }),
                    sampler(SamplerBindingType::Filtering),
                ),
            ),
        );
        let id = cache.queue_render_pipeline(RenderPipelineDescriptor {
            label: Some("night shade".into()),
            layout: vec![layout.clone()],
            vertex: triangle.to_vertex_state(),
            fragment: Some(FragmentState {
                shader: SHADER,
                shader_defs: if multisampled { vec!["MULTISAMPLED".into()] } else { vec![] },
                entry_point: Some("shade".into()),
                targets: vec![Some(ColorTargetState {
                    format: TextureFormat::Rgba8Unorm,
                    blend: Some(BlendState { color: multiply, alpha: multiply }),
                    write_mask: ColorWrites::ALL,
                })],
            }),
            ..default()
        });
        (layout, id)
    })));
}

/// The mask pass's second draw, if a derived lamp casts this frame. `view` is
/// that pass's own uniform.
#[allow(clippy::too_many_arguments)]
pub(crate) fn bind<'a>(
    pipelines: Option<&Pipelines>,
    frame: Option<&Frame>,
    cache: &'a PipelineCache,
    images: &RenderAssets<GpuImage>,
    device: &RenderDevice,
    queue: &RenderQueue,
    depth: &TextureView,
    multisampled: bool,
    view: BindingResource<'_>,
) -> Option<(&'a RenderPipeline, BindGroup)> {
    let (pipelines, frame) = (pipelines?, frame?);
    if frame.shades.is_empty() || !DRAWN.load(Ordering::Relaxed) {
        return None;
    }
    let (layout, id) = &pipelines.0[usize::from(multisampled)];
    let pipeline = cache.get_render_pipeline(*id)?;
    let (atlas, soft) = (images.get(ATLAS.id())?, images.get(SOFT.id())?);
    let mut shades = Shades::default();
    for (entry, shade) in shades.entries.iter_mut().zip(&frame.shades) {
        *entry = *shade;
    }
    let mut buffer = UniformBuffer::from(shades);
    buffer.write_buffer(device, queue);
    let group = device.create_bind_group(
        "night shade bindings",
        &cache.get_bind_group_layout(layout),
        &BindGroupEntries::sequential((
            depth,
            &atlas.texture_view,
            view,
            buffer.binding()?,
            &soft.texture_view,
            &soft.sampler,
        )),
    );
    Some((pipeline, group))
}
