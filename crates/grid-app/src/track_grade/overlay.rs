//! A picture laid into the race's scene right before its final merge, as the
//! original draws its pause menu's letters: they get the scene's exposure,
//! bloom, softening, colour balance and vignette (docs/PAUSE_MENU.md
//! section 3), and a knockout's tree page. Nothing is drawn while [`Overlay`]
//! holds no picture.
use super::{EffectUniform, RaceMerge};
use bevy::{
    asset::uuid_handle,
    core_pipeline::{Core3dSystems, FullscreenShader, schedule::Core3d, tonemapping::tonemapping},
    prelude::*,
    render::{
        RenderApp, RenderStartup,
        extract_resource::{ExtractResource, ExtractResourcePlugin},
        render_asset::RenderAssets,
        render_resource::{
            binding_types::{sampler, texture_2d},
            *,
        },
        renderer::{RenderContext, RenderDevice, ViewQuery},
        texture::GpuImage,
        view::ViewTarget,
    },
};

const SHADER: Handle<Shader> = uuid_handle!("5e1d2a70-3c7b-4d0e-8a55-91c6f2b7e834");
const FORMAT: TextureFormat = TextureFormat::Rgba16Float;
const WGSL: &str = "
#import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput
@group(0) @binding(0) var picture: texture_2d<f32>;
@group(0) @binding(1) var picture_sampler: sampler;
@fragment
fn fragment(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    return textureSampleLevel(picture, picture_sampler, in.uv, 0.0);
}
";

/// The pictures: linear colour, premultiplied by its alpha.
#[derive(Resource, Clone, Default, PartialEq, ExtractResource)]
pub(crate) struct Overlay {
    /// The menu's letters (`metal_letters`).
    pub letters: Option<Handle<Image>>,
    /// A page of the front end's glyphs (`career_tree`), under the letters.
    pub page: Option<Handle<Image>>,
}

pub(super) fn install(app: &mut App) {
    app.world_mut()
        .resource_mut::<Assets<Shader>>()
        .insert(SHADER.id(), Shader::from_wgsl(WGSL, "grid_race_overlay.wgsl"))
        .expect("UUID shader asset");
    app.init_resource::<Overlay>().add_plugins(ExtractResourcePlugin::<Overlay>::default());
    if let Some(render) = app.get_sub_app_mut(RenderApp) {
        render.add_systems(RenderStartup, initialize).add_systems(
            Core3d,
            draw.in_set(Core3dSystems::PostProcess).after(tonemapping).before(RaceMerge),
        );
    }
}

#[derive(Resource)]
struct Pipeline {
    layout: BindGroupLayoutDescriptor,
    sampler: Sampler,
    id: CachedRenderPipelineId,
}

fn initialize(mut commands: Commands, device: Res<RenderDevice>, fullscreen: Res<FullscreenShader>, cache: Res<PipelineCache>) {
    let layout = BindGroupLayoutDescriptor::new(
        "race overlay",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::FRAGMENT,
            (texture_2d(TextureSampleType::Float { filterable: true }), sampler(SamplerBindingType::Filtering)),
        ),
    );
    let id = cache.queue_render_pipeline(RenderPipelineDescriptor {
        label: Some("race overlay".into()),
        layout: vec![layout.clone()],
        vertex: fullscreen.to_vertex_state(),
        fragment: Some(FragmentState {
            shader: SHADER,
            targets: vec![Some(ColorTargetState {
                format: FORMAT,
                blend: Some(BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                // The scene's alpha is its motion partition.
                write_mask: ColorWrites::COLOR,
            })],
            ..default()
        }),
        ..default()
    });
    let sampler = device.create_sampler(&SamplerDescriptor {
        mag_filter: FilterMode::Linear,
        min_filter: FilterMode::Linear,
        ..default()
    });
    commands.insert_resource(Pipeline { layout, sampler, id });
}

fn draw(
    view: ViewQuery<&ViewTarget, With<EffectUniform>>,
    overlay: Option<Res<Overlay>>,
    pipeline: Option<Res<Pipeline>>,
    images: Res<RenderAssets<GpuImage>>,
    cache: Res<PipelineCache>,
    mut ctx: RenderContext,
) {
    let target = view.into_inner();
    let (Some(overlay), Some(pipeline)) = (overlay, pipeline) else {
        return;
    };
    let Some(shader) = cache.get_render_pipeline(pipeline.id).filter(|_| target.main_texture_format() == FORMAT) else {
        return;
    };
    for picture in [&overlay.page, &overlay.letters].into_iter().flatten().filter_map(|handle| images.get(handle)) {
        let group = ctx.render_device().create_bind_group(
            "race overlay",
            &cache.get_bind_group_layout(&pipeline.layout),
            &BindGroupEntries::sequential((&picture.texture_view, &pipeline.sampler)),
        );
        let mut pass = ctx.command_encoder().begin_render_pass(&RenderPassDescriptor {
            label: Some("race overlay"),
            color_attachments: &[Some(RenderPassColorAttachment {
                view: target.main_texture_view(),
                depth_slice: None,
                resolve_target: None,
                ops: Operations { load: LoadOp::Load, store: StoreOp::Store },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(shader);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
    }
}
