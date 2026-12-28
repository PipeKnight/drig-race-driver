//! The depth blur of the original's postprocess chain Type4, which the
//! loading screen's world is shown through (`fe_loading_world`; the race and
//! the menus use Type2, without it).
//!
//! - The blur of a pixel rises from the focus distance over `focusFalloff`
//!   to both sides (`dof_blur_to_alpha`) [D].
//! - The original mixes in a picture of half the size, softened by a 5-tap
//!   Gauss (`dof_BiGauss_*_5tap`); a tap counts by its own blur, so sharp
//!   things do not smear into what lies behind them, and the share is
//!   `2 * blur * blurAmount - 1` (`dof_blur`) [D]. Here one pass takes
//!   [`WGSL`]'s 25 taps of the same width.
//! - Left out: the 8 taps within 1.3 pixels that the original adds [D].
//! - The scene's units are centimetres, the effect's metres; the "system"
//!   focus distance is the camera's distance to its target, where the letters
//!   stand (197.6 of 198.1 units) [I].
use super::prepare_scene;
use bevy::{
    asset::uuid_handle,
    core_pipeline::{Core3dSystems, FullscreenShader, schedule::Core3d, tonemapping::tonemapping},
    prelude::*,
    render::{
        RenderApp, RenderStartup,
        extract_component::{ComponentUniforms, DynamicUniformIndex, ExtractComponent, ExtractComponentPlugin, UniformComponentPlugin},
        render_resource::{
            binding_types::{sampler, texture_2d, texture_depth_2d, uniform_buffer},
            *,
        },
        renderer::{RenderContext, RenderDevice, ViewQuery},
        view::{ViewDepthTexture, ViewTarget},
    },
};

const SHADER: Handle<Shader> = uuid_handle!("b2a4c7e1-6f35-4b0d-9c88-2d71e5a3f640");
const FORMAT: TextureFormat = TextureFormat::Rgba16Float;
const WGSL: &str = "
#import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput
struct Blur { focus: f32, falloff: f32, amount: f32, near: f32 }
@group(0) @binding(0) var scene: texture_2d<f32>;
@group(0) @binding(1) var scene_sampler: sampler;
@group(0) @binding(2) var depth: texture_depth_2d;
@group(0) @binding(3) var<uniform> blur: Blur;

fn blurred(at: vec2<i32>, size: vec2<i32>) -> f32 {
    // Reversed depth without a far plane: near over distance, 0 for nothing.
    let raw = textureLoad(depth, clamp(at, vec2(0), size - 1), 0);
    return saturate(abs(blur.near / max(raw, 1e-9) - blur.focus) / blur.falloff);
}

@fragment
fn fragment(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let size = vec2<i32>(textureDimensions(scene));
    let at = vec2<i32>(in.position.xy);
    let centre = textureLoad(scene, at, 0);
    let share = saturate(2.0 * blur.amount * blurred(at, size) - 1.0);
    if share <= 0.0 {
        return centre;
    }
    var sum = vec3(0.0);
    var weights = 0.0;
    for (var y = -2; y <= 2; y++) {
        for (var x = -2; x <= 2; x++) {
            // 1.6 pixels apart; the Gauss is 2.6 wide.
            let step = vec2(f32(x), f32(y)) * 1.6;
            let weight = exp(-dot(step, step) / (2.0 * 2.6 * 2.6));
            let colour = textureSampleLevel(scene, scene_sampler, (in.position.xy + step) / vec2<f32>(size), 0.0).rgb;
            sum += weight * mix(centre.rgb, colour, blurred(at + vec2<i32>(round(step)), size));
            weights += weight;
        }
    }
    return vec4(mix(centre.rgb, sum / weights, share), centre.a);
}
";

/// On a single-sample `Hdr` camera with a readable depth texture. Distances
/// in the scene's units; `near` is the projection's near plane.
#[derive(Component, Clone, Copy, Debug, PartialEq, ExtractComponent, ShaderType)]
pub(crate) struct DepthBlur {
    pub focus: f32,
    pub falloff: f32,
    pub amount: f32,
    pub near: f32,
}

pub(crate) fn install(app: &mut App) {
    if app.get_sub_app(RenderApp).is_none() {
        return;
    }
    app.world_mut()
        .resource_mut::<Assets<Shader>>()
        .insert(SHADER.id(), Shader::from_wgsl(WGSL, "grid_depth_blur.wgsl"))
        .expect("UUID shader asset");
    app.add_plugins((ExtractComponentPlugin::<DepthBlur>::default(), UniformComponentPlugin::<DepthBlur>::default()));
    if let Some(render) = app.get_sub_app_mut(RenderApp) {
        render.add_systems(RenderStartup, initialize).add_systems(
            Core3d,
            draw.in_set(Core3dSystems::PostProcess).before(tonemapping).before(prepare_scene),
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
        "depth blur",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::FRAGMENT,
            (
                texture_2d(TextureSampleType::Float { filterable: true }),
                sampler(SamplerBindingType::Filtering),
                texture_depth_2d(),
                uniform_buffer::<DepthBlur>(true),
            ),
        ),
    );
    let id = cache.queue_render_pipeline(RenderPipelineDescriptor {
        label: Some("depth blur".into()),
        layout: vec![layout.clone()],
        vertex: fullscreen.to_vertex_state(),
        fragment: Some(FragmentState {
            shader: SHADER,
            targets: vec![Some(ColorTargetState { format: FORMAT, blend: None, write_mask: ColorWrites::ALL })],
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
    view: ViewQuery<(&ViewTarget, &ViewDepthTexture, &Msaa, &DynamicUniformIndex<DepthBlur>)>,
    pipeline: Option<Res<Pipeline>>,
    uniforms: Res<ComponentUniforms<DepthBlur>>,
    cache: Res<PipelineCache>,
    mut ctx: RenderContext,
) {
    let (target, depth, msaa, index) = view.into_inner();
    let (Some(pipeline), Some(uniform)) = (pipeline, uniforms.uniforms().binding()) else { return };
    let ready = target.main_texture_format() == FORMAT
        && msaa.samples() == 1
        && depth.texture.usage().contains(TextureUsages::TEXTURE_BINDING);
    let Some(shader) = cache.get_render_pipeline(pipeline.id).filter(|_| ready) else { return };
    let depth = depth.texture.create_view(&TextureViewDescriptor { aspect: TextureAspect::DepthOnly, ..default() });
    let write = target.post_process_write();
    let group = ctx.render_device().create_bind_group(
        "depth blur",
        &cache.get_bind_group_layout(&pipeline.layout),
        &BindGroupEntries::sequential((write.source, &pipeline.sampler, &depth, uniform)),
    );
    let mut pass = ctx.command_encoder().begin_render_pass(&RenderPassDescriptor {
        label: Some("depth blur"),
        color_attachments: &[Some(RenderPassColorAttachment {
            view: write.destination,
            depth_slice: None,
            resolve_target: None,
            ops: Operations { load: LoadOp::Clear(Default::default()), store: StoreOp::Store },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    pass.set_pipeline(shader);
    pass.set_bind_group(0, &group, &[index.index()]);
    pass.draw(0..3, 0..1);
}
