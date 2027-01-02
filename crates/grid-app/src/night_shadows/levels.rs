//! The soft copy of the night shadows' atlas with its mips (`levels.wgsl`),
//! from which a shadow far behind its car takes its wide edge (`soft.wgsl`).
use super::{LEVELS, ROW, TILE, constants};
use bevy::{
    asset::uuid_handle,
    core_pipeline::FullscreenShader,
    prelude::*,
    render::{
        render_resource::{binding_types::*, *},
        renderer::{RenderContext, RenderDevice},
        texture::GpuImage,
    },
};
use std::collections::BTreeSet;

const SHADER: Handle<Shader> = uuid_handle!("7a0e0f5b-52f4-4a64-8b1c-d5a4a4c1e2f7");

/// The first level reads the atlas, the others the level before.
#[derive(Resource)]
pub(super) struct Pipelines(BindGroupLayoutDescriptor, [CachedRenderPipelineId; 2]);

/// A level's view, and the bind group of the one it is made from.
type Level = (TextureView, BindGroup);

/// The levels, kept while the textures live.
#[derive(Default)]
pub(super) struct Groups(Option<([TextureId; 2], Vec<Level>)>);

pub(super) fn add_shader(shaders: &mut Assets<Shader>) {
    shaders
        .insert(SHADER.id(), Shader::from_wgsl(constants(include_str!("levels.wgsl")), "grid_night_levels.wgsl"))
        .expect("UUID shader asset");
}

pub(super) fn prepare(mut commands: Commands, triangle: Res<FullscreenShader>, cache: Res<PipelineCache>) {
    let layout = BindGroupLayoutDescriptor::new(
        "night shadow levels",
        &BindGroupLayoutEntries::single(
            ShaderStages::FRAGMENT,
            texture_2d(TextureSampleType::Float { filterable: false }),
        ),
    );
    let pipelines = [true, false].map(|first| {
        cache.queue_render_pipeline(RenderPipelineDescriptor {
            label: Some("night shadow levels".into()),
            layout: vec![layout.clone()],
            vertex: triangle.to_vertex_state(),
            fragment: Some(FragmentState {
                shader: SHADER,
                shader_defs: if first { vec!["FIRST".into()] } else { vec![] },
                entry_point: Some("level".into()),
                targets: vec![Some(TextureFormat::Rgba16Float.into())],
            }),
            ..default()
        })
    });
    commands.insert_resource(Pipelines(layout, pipelines));
}

/// Fills the `tiles` in every level; false while the pipelines compile.
#[allow(clippy::too_many_arguments)]
pub(super) fn draw(
    pipelines: &Pipelines,
    cache: &PipelineCache,
    device: &RenderDevice,
    atlas: &GpuImage,
    soft: &GpuImage,
    tiles: &BTreeSet<usize>,
    groups: &mut Groups,
    context: &mut RenderContext,
) -> bool {
    let [Some(first), Some(next)] = pipelines.1.map(|id| cache.get_render_pipeline(id)) else { return false };
    let wanted = [atlas.texture.id(), soft.texture.id()];
    if groups.0.as_ref().is_none_or(|(of, _)| *of != wanted) {
        let layout = cache.get_bind_group_layout(&pipelines.0);
        let view = |level| {
            soft.texture.create_view(&TextureViewDescriptor {
                label: Some("night shadow level"),
                base_mip_level: level,
                mip_level_count: Some(1),
                ..default()
            })
        };
        let group = |from: &TextureView| {
            device.create_bind_group("night shadow level", &layout, &BindGroupEntries::single(from))
        };
        let mut levels: Vec<Level> = vec![(view(0), group(&atlas.texture_view))];
        for level in 1..LEVELS {
            let from = group(&levels[level as usize - 1].0);
            levels.push((view(level), from));
        }
        groups.0 = Some((wanted, levels));
    }
    let Some((_, levels)) = &groups.0 else { return false };
    for (level, (view, from)) in levels.iter().enumerate() {
        let mut pass = context.begin_tracked_render_pass(RenderPassDescriptor {
            label: Some("night shadow level"),
            color_attachments: &[Some(RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: Operations { load: LoadOp::Clear(default()), store: StoreOp::Store },
            })],
            ..default()
        });
        pass.set_render_pipeline(if level == 0 { first } else { next });
        pass.set_bind_group(0, from, &[]);
        let side = (TILE / 2) >> level;
        for &tile in tiles {
            pass.set_scissor_rect(tile as u32 % ROW * side, tile as u32 / ROW * side, side, side);
            pass.draw(0..3, 0..1);
        }
    }
    true
}
