//! The smaller levels of a captured environment cube. The original creates
//! the water's cube with trilinear filtering and automatic levels
//! (`static_env_probe_create`, 0x9853C0; docs/WATER.md), so rough water far
//! away mirrors a soft sky instead of single texels.
use bevy::{
    asset::uuid_handle,
    prelude::*,
    render::{
        RenderApp, RenderStartup,
        render_resource::{binding_types::texture_2d, *},
        renderer::RenderDevice,
        texture::GpuImage,
    },
};

const SHADER: Handle<Shader> = uuid_handle!("b1c7a0de-52f4-4c0e-8f36-0a4d9e7731c5");
pub(crate) const FORMAT: TextureFormat = TextureFormat::Rgba16Float;

#[derive(Resource)]
pub(crate) struct CubeMips {
    layout: BindGroupLayoutDescriptor,
    id: CachedRenderPipelineId,
}

/// `GRID_WATER_CUBE_MIPS=off` keeps the one full level (comparisons).
pub(crate) fn enabled() -> bool {
    crate::dev::var("GRID_WATER_CUBE_MIPS").as_deref() != Ok("off")
}

/// All levels of a square face, down to one texel.
pub(crate) const fn levels(size: u32) -> u32 {
    size.ilog2() + 1
}

/// `pixel` for every texel of every level of the six faces, face by face.
pub(crate) fn fill(size: u32, levels: u32, pixel: &[u8]) -> Vec<u8> {
    let texels: u32 = (0..levels).map(|level| (size >> level).max(1).pow(2)).sum();
    pixel.repeat(6 * texels as usize)
}

pub(crate) fn install(app: &mut App) {
    if app.get_sub_app(RenderApp).is_none() {
        return;
    }
    app.world_mut()
        .resource_mut::<Assets<Shader>>()
        .insert(SHADER.id(), Shader::from_wgsl(include_str!("cube_mips.wgsl"), "grid_cube_mips.wgsl"))
        .expect("UUID shader asset");
    app.sub_app_mut(RenderApp).add_systems(RenderStartup, initialize);
}

fn initialize(mut commands: Commands, cache: Res<PipelineCache>) {
    let layout = BindGroupLayoutDescriptor::new(
        "cube level above",
        &BindGroupLayoutEntries::single(
            ShaderStages::FRAGMENT,
            texture_2d(TextureSampleType::Float { filterable: false }),
        ),
    );
    let id = cache.queue_render_pipeline(RenderPipelineDescriptor {
        label: Some("cube levels".into()),
        layout: vec![layout.clone()],
        vertex: VertexState { shader: SHADER, entry_point: Some("fullscreen".into()), ..default() },
        fragment: Some(FragmentState {
            shader: SHADER,
            entry_point: Some("halve".into()),
            targets: vec![Some(ColorTargetState { format: FORMAT, blend: None, write_mask: ColorWrites::ALL })],
            ..default()
        }),
        ..default()
    });
    commands.insert_resource(CubeMips { layout, id });
}

impl CubeMips {
    /// Fill the levels below the first of every face; false until the
    /// pipeline is compiled.
    pub(crate) fn draw(
        &self,
        cache: &PipelineCache,
        device: &RenderDevice,
        encoder: &mut CommandEncoder,
        cube: &GpuImage,
    ) -> bool {
        let Some(pipeline) = cache.get_render_pipeline(self.id) else {
            return false;
        };
        let layout = cache.get_bind_group_layout(&self.layout);
        for face in 0..6 {
            let view = |level| {
                cube.texture.create_view(&TextureViewDescriptor {
                    dimension: Some(TextureViewDimension::D2),
                    base_mip_level: level,
                    mip_level_count: Some(1),
                    base_array_layer: face,
                    array_layer_count: Some(1),
                    ..default()
                })
            };
            for level in 1..cube.texture.mip_level_count() {
                let (above, target) = (view(level - 1), view(level));
                let group = device.create_bind_group("cube level above", &layout, &BindGroupEntries::single(&above));
                let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                    label: Some("cube level"),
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
                pass.draw(0..3, 0..1);
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cube_holds_every_level_down_to_one_texel() {
        assert_eq!((levels(128), levels(1)), (8, 1));
        // 128² + 64² + ... + 1 = 21845 texels a face.
        assert_eq!(fill(128, 8, &[0; 8]).len(), 6 * 21845 * 8);
        assert_eq!(fill(128, 1, &[0; 8]).len(), 6 * 128 * 128 * 8);
    }
}
