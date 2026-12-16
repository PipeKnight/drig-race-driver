//! Quarter-resolution scene reflection filter for reflective road materials.
use bevy::{
    asset::uuid_handle,
    core_pipeline::{Core3dSystems, FullscreenShader, schedule::Core3d, tonemapping::tonemapping},
    prelude::*,
    render::{
        RenderApp, RenderStartup,
        extract_component::{
            ComponentUniforms, DynamicUniformIndex, ExtractComponent, ExtractComponentPlugin,
            UniformComponentPlugin,
        },
        render_asset::RenderAssets,
        render_resource::{
            binding_types::{texture_2d, uniform_buffer},
            *,
        },
        renderer::{RenderContext, RenderDevice, ViewQuery},
        texture::GpuImage,
        view::ViewTarget,
    },
};

const SHADER: Handle<Shader> = uuid_handle!("2a709483-9cbf-4731-ae1f-3d2f083ac9dc");
pub const OUTPUT_FORMAT: TextureFormat = TextureFormat::Rgba8Unorm;
const STAGES: [&str; 4] = ["across", "streak_near", "streak_mid", "streak_far"];

#[derive(Component, Clone, ExtractComponent)]
pub struct FilterOutput(pub Handle<Image>);

#[derive(Component, Clone, Copy, ExtractComponent, ShaderType)]
pub struct BlurLengths {
    pub horizontal: f32,
    pub vertical: f32,
}

#[derive(Resource)]
struct Pipeline {
    layout: BindGroupLayoutDescriptor,
    ids: [CachedRenderPipelineId; 4],
}

#[derive(Default, Resource)]
struct Scratch {
    target: Option<(UVec2, [TextureView; 2])>,
}

impl Scratch {
    fn views(&mut self, device: &RenderDevice, size: UVec2) -> &[TextureView; 2] {
        if self
            .target
            .as_ref()
            .is_none_or(|(old_size, _)| *old_size != size)
        {
            let views = ["road reflection horizontal", "road reflection vertical"].map(|label| {
                device
                    .create_texture(&TextureDescriptor {
                        label: Some(label),
                        size: Extent3d {
                            width: size.x,
                            height: size.y,
                            depth_or_array_layers: 1,
                        },
                        mip_level_count: 1,
                        sample_count: 1,
                        dimension: TextureDimension::D2,
                        format: OUTPUT_FORMAT,
                        usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
                        view_formats: &[],
                    })
                    .create_view(&TextureViewDescriptor::default())
            });
            self.target = Some((size, views));
        }
        &self
            .target
            .as_ref()
            .expect("road reflection filter scratch allocated")
            .1
    }
}

pub fn install(app: &mut App) {
    app.world_mut()
        .resource_mut::<Assets<Shader>>()
        .insert(
            SHADER.id(),
            Shader::from_wgsl(
                include_str!("road-reflection-filter.wgsl"),
                "grid_road_reflection_filter.wgsl",
            ),
        )
        .expect("UUID shader asset");
    app.add_plugins((
        ExtractComponentPlugin::<FilterOutput>::default(),
        ExtractComponentPlugin::<BlurLengths>::default(),
        UniformComponentPlugin::<BlurLengths>::default(),
    ));
    app.sub_app_mut(RenderApp)
        .init_resource::<Scratch>()
        .add_systems(RenderStartup, prepare_pipeline)
        .add_systems(
            Core3d,
            filter
                .in_set(Core3dSystems::PostProcess)
                .before(tonemapping),
        );
}

fn prepare_pipeline(
    mut commands: Commands,
    fullscreen: Res<FullscreenShader>,
    cache: Res<PipelineCache>,
) {
    let layout = BindGroupLayoutDescriptor::new(
        "road reflection filter bindings",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::FRAGMENT,
            (
                texture_2d(TextureSampleType::Float { filterable: false }),
                uniform_buffer::<BlurLengths>(true),
            ),
        ),
    );
    let ids = STAGES.map(|name| {
        cache.queue_render_pipeline(RenderPipelineDescriptor {
            label: Some(format!("road reflection {name}").into()),
            layout: vec![layout.clone()],
            vertex: fullscreen.to_vertex_state(),
            fragment: Some(FragmentState {
                shader: SHADER,
                entry_point: Some(name.into()),
                targets: vec![Some(ColorTargetState {
                    format: OUTPUT_FORMAT,
                    blend: None,
                    write_mask: ColorWrites::ALL,
                })],
                ..default()
            }),
            ..default()
        })
    });
    commands.insert_resource(Pipeline { layout, ids });
}

fn filter(
    query: ViewQuery<(
        &ViewTarget,
        &FilterOutput,
        &DynamicUniformIndex<BlurLengths>,
    )>,
    pipeline: Res<Pipeline>,
    cache: Res<PipelineCache>,
    uniforms: Res<ComponentUniforms<BlurLengths>>,
    images: Res<RenderAssets<GpuImage>>,
    mut scratch: ResMut<Scratch>,
    mut ctx: RenderContext,
) {
    let (view, destination, index) = query.into_inner();
    let [Some(horizontal), Some(near), Some(mid), Some(far)] =
        pipeline.ids.map(|id| cache.get_render_pipeline(id))
    else {
        return;
    };
    let Some(uniform) = uniforms.uniforms().binding() else {
        return;
    };
    let Some(output) = images.get(&destination.0) else {
        return;
    };
    let size = UVec2::new(view.main_texture().width(), view.main_texture().height());
    if view.main_texture().format() != OUTPUT_FORMAT
        || UVec2::new(output.texture.width(), output.texture.height()) != size
    {
        return;
    }
    let [a, b] = scratch.views(ctx.render_device(), size);
    let layout = cache.get_bind_group_layout(&pipeline.layout);
    for (stage, input, output) in [
        (horizontal, view.main_texture_view(), a),
        (near, a, b),
        (mid, b, a),
        (far, a, &output.texture_view),
    ] {
        let group = ctx.render_device().create_bind_group(
            "road reflection filter resources",
            &layout,
            &BindGroupEntries::sequential((input, uniform.clone())),
        );
        let mut pass = ctx
            .command_encoder()
            .begin_render_pass(&RenderPassDescriptor {
                label: Some("road reflection filter"),
                color_attachments: &[Some(RenderPassColorAttachment {
                    view: output,
                    depth_slice: None,
                    resolve_target: None,
                    ops: Operations::default(),
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
        pass.set_pipeline(stage);
        pass.set_bind_group(0, &group, &[index.index()]);
        pass.draw(0..3, 0..1);
    }
}
