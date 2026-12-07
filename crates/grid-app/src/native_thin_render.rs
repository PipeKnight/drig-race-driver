//! Draw current thin coverage against multisampled scene depth.
use bevy::{
    core_pipeline::core_3d::Opaque3d,
    ecs::entity::Entity,
    math::UVec2,
    prelude::World,
    render::{
        render_phase::BinnedRenderPhase,
        render_resource::*,
        renderer::RenderContext,
        view::{ExtractedView, ViewDepthTexture},
    },
};

/// TemporalJitter is separately excluded for the scratch view at admission.
pub(super) fn check_views(
    main: &ExtractedView,
    coverage: &ExtractedView,
) -> Result<UVec2, &'static str> {
    let extent = UVec2::new(main.viewport.z, main.viewport.w);
    if extent.min_element() == 0
        || [main, coverage].iter().any(|v| {
            v.viewport.x != 0
                || v.viewport.y != 0
                || UVec2::new(v.viewport.z, v.viewport.w) != extent
        })
    {
        return Err("thin scratch viewport differs from the main view");
    }
    if main.clip_from_view != coverage.clip_from_view {
        return Err("thin scratch projection differs from the main view");
    }
    if main.world_from_view.to_matrix() != coverage.world_from_view.to_matrix() {
        return Err("thin scratch transform differs from the main view");
    }
    if main.retained_view_entity == coverage.retained_view_entity {
        return Err("thin scratch and main views share a retained phase key");
    }
    Ok(extent)
}

/// The same multisampled scene depth tests occlusion and accepts the selected
/// mesh's normal opaque self-depth writes for the following optical passes.
pub(super) fn draw_sample_coverage(
    world: &World,
    view: Entity,
    phase: &BinnedRenderPhase<Opaque3d>,
    scene_depth: &ViewDepthTexture,
    target: &TextureView,
    context: &mut RenderContext,
) -> Result<(), &'static str> {
    let texture = target.texture();
    if texture.size() != scene_depth.texture.size()
        || texture.sample_count() != 4
        || scene_depth.texture.sample_count() != 4
        || texture.format() != TextureFormat::Rgba16Float
        || scene_depth.texture.format() != TextureFormat::Depth32Float
        || phase.is_empty()
    {
        return Err("invalid multisampled thin coverage target");
    }
    let mut pass = context.begin_tracked_render_pass(RenderPassDescriptor {
        label: Some("thin current coverage with matched scene depth"),
        color_attachments: &[Some(RenderPassColorAttachment {
            view: target,
            depth_slice: None,
            resolve_target: None,
            ops: Operations {
                load: LoadOp::Clear(bevy::color::LinearRgba::NONE.into()),
                store: StoreOp::Store,
            },
        })],
        depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
            view: scene_depth.view(),
            depth_ops: Some(Operations {
                load: LoadOp::Load,
                store: StoreOp::Store,
            }),
            stencil_ops: None,
        }),
        ..Default::default()
    });
    phase
        .render(&mut pass, world, view)
        .map_err(|_| "stock opaque thin coverage draw failed")
}
