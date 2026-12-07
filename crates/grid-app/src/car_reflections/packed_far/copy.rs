//! Filter the packed far faces into the near camera backgrounds.
use super::{FORMAT, SKY_FACES};
use bevy::{
    asset::uuid_handle,
    prelude::*,
    render::{
        RenderApp, RenderStartup,
        render_resource::{
            binding_types::{sampler, texture_2d_array, uniform_buffer},
            *,
        },
        renderer::{RenderContext, RenderDevice, RenderQueue},
        texture::GpuImage,
    },
};

const SHADER: Handle<Shader> = uuid_handle!("3ca9136b-aa24-4a2d-b6ad-7d82c73aa4bb");

#[derive(Clone, Copy, ShaderType)]
struct CopyParams {
    heading: Vec2,
    inverse_size: f32,
    pad: f32,
}

#[derive(Resource)]
pub(super) struct CopyPipeline {
    layout: BindGroupLayoutDescriptor,
    sampler: Sampler,
    id: CachedRenderPipelineId,
}

pub(super) fn install(app: &mut App) {
    app.world_mut()
        .resource_mut::<Assets<Shader>>()
        .insert(
            SHADER.id(),
            Shader::from_wgsl(include_str!("copy.wgsl"), "grid_packed_vehicle_copy.wgsl"),
        )
        .expect("UUID shader asset");
    app.sub_app_mut(RenderApp)
        .add_systems(RenderStartup, initialize);
}

fn initialize(mut commands: Commands, device: Res<RenderDevice>, cache: Res<PipelineCache>) {
    let layout = BindGroupLayoutDescriptor::new(
        "Packed vehicle far-to-near",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::FRAGMENT,
            (
                texture_2d_array(TextureSampleType::Float { filterable: true }),
                sampler(SamplerBindingType::Filtering),
                uniform_buffer::<CopyParams>(false),
            ),
        ),
    );
    let sampler = device.create_sampler(&SamplerDescriptor {
        label: Some("Packed vehicle linear clamp"),
        min_filter: FilterMode::Linear,
        mag_filter: FilterMode::Linear,
        ..default()
    });
    let id = cache.queue_render_pipeline(RenderPipelineDescriptor {
        label: Some("Packed vehicle far-to-near".into()),
        layout: vec![layout.clone()],
        vertex: VertexState {
            shader: SHADER,
            entry_point: Some("fullscreen".into()),
            ..default()
        },
        fragment: Some(FragmentState {
            shader: SHADER,
            entry_point: Some("copy_packed".into()),
            targets: vec![Some(ColorTargetState {
                format: FORMAT,
                blend: None,
                write_mask: ColorWrites::ALL,
            })],
            ..default()
        }),
        ..default()
    });
    commands.insert_resource(CopyPipeline { layout, sampler, id });
}

impl CopyPipeline {
    pub(super) fn capture(
        &self,
        (cache, queue): (&PipelineCache, &RenderQueue),
        ctx: &mut RenderContext,
        (far, pair): (&GpuImage, &GpuImage),
        (heading, size): (Vec2, u32),
    ) -> bool {
        let Some(pipeline) = cache.get_render_pipeline(self.id) else {
            return false;
        };
        let source = far.texture.create_view(&TextureViewDescriptor {
            dimension: Some(TextureViewDimension::D2Array),
            ..default()
        });
        let mut params = UniformBuffer::from(CopyParams {
            heading,
            inverse_size: 1. / size as f32,
            pad: 0.,
        });
        params.write_buffer(ctx.render_device(), queue);
        let group = ctx.render_device().create_bind_group(
            "Packed vehicle far-to-near",
            &cache.get_bind_group_layout(&self.layout),
            &BindGroupEntries::sequential((
                &source,
                &self.sampler,
                params.binding().expect("uploaded copy parameters"),
            )),
        );
        let commands = ctx.command_encoder();
        commands.copy_texture_to_texture(
            far.texture.as_image_copy(),
            pair.texture.as_image_copy(),
            Extent3d {
                width: size,
                height: size,
                depth_or_array_layers: 6,
            },
        );
        for face in SKY_FACES.map(|face| face as u32) {
            let target = pair.texture.create_view(&TextureViewDescriptor {
                dimension: Some(TextureViewDimension::D2),
                base_array_layer: 6 + face,
                array_layer_count: Some(1),
                ..default()
            });
            let mut pass = commands.begin_render_pass(&RenderPassDescriptor {
                label: Some("Packed vehicle near: far background"),
                color_attachments: &[Some(RenderPassColorAttachment {
                    view: &target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: Operations::default(),
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.draw(0..3, face..face + 1);
        }
        true
    }
}
