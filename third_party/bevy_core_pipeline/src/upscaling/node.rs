use crate::{blit::BlitPipeline, upscaling::ViewUpscalingPipeline};
use bevy_camera::{CameraOutputMode, ClearColor, ClearColorConfig};
use bevy_color::LinearRgba;
use bevy_ecs::prelude::*;
use bevy_render::{
    camera::ExtractedCamera,
    diagnostic::RecordDiagnostics,
    render_resource::{BindGroup, PipelineCache, RenderPassDescriptor, TextureViewId},
    renderer::{RenderContext, ViewQuery},
    view::ViewTarget,
};

#[derive(Default)]
pub struct UpscalingBindGroupCache {
    cached: Option<(TextureViewId, BindGroup)>,
}

pub fn upscaling(
    view: ViewQuery<(
        &ViewTarget,
        &ViewUpscalingPipeline,
        Option<&ExtractedCamera>,
    )>,
    pipeline_cache: Res<PipelineCache>,
    blit_pipeline: Res<BlitPipeline>,
    clear_color_global: Res<ClearColor>,
    mut cache: Local<UpscalingBindGroupCache>,
    mut ctx: RenderContext,
) {
    let (target, upscaling_target, camera) = view.into_inner();
    if target.direct_display() {
        // The UI already wrote the drawable. If its pipelines or phase
        // were missing on startup, issue the clear here instead.
        if !target.needs_present() {
            ctx.command_encoder().begin_render_pass(&RenderPassDescriptor {
                label: Some("empty direct display"),
                color_attachments: &[Some(target.get_unsampled_color_attachment())],
                ..Default::default()
            });
        }
        return;
    }

    let clear_color = if let Some(camera) = camera {
        match camera.output_mode {
            CameraOutputMode::Write { clear_color, .. } => clear_color,
            CameraOutputMode::Skip => return,
        }
    } else {
        ClearColorConfig::Default
    };
    let clear_color = match clear_color {
        ClearColorConfig::Default => Some(clear_color_global.0),
        ClearColorConfig::Custom(color) => Some(color),
        ClearColorConfig::None => None,
    };
    let pipeline = pipeline_cache.get_render_pipeline(upscaling_target.0);
    // DRIG patch (F1795): black while the pipeline is missing,
    // as the loading cover, not the clear colour; one such frame can stay up for seconds.
    let converted_clear_color = match pipeline {
        Some(_) => clear_color.map(Into::into),
        None => clear_color.map(|_| LinearRgba::BLACK),
    };

    // texture to be upscaled to the output texture
    let main_texture_view = target.main_texture_view();

    let bind_group = match &mut cache.cached {
        Some((id, bind_group)) if main_texture_view.id() == *id => bind_group,
        cached => {
            let bind_group = blit_pipeline.create_bind_group(
                ctx.render_device(),
                main_texture_view,
                &pipeline_cache,
            );

            let (_, bind_group) = cached.insert((main_texture_view.id(), bind_group));
            bind_group
        }
    };

    let Some(out_attachment) = target.out_texture_color_attachment(converted_clear_color) else {
        return;
    };

    let pass_descriptor = RenderPassDescriptor {
        label: Some("upscaling"),
        color_attachments: &[Some(out_attachment)],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    };

    let Some(pipeline) = pipeline else {
        // DRIG patch (F1605): requesting the output
        // attachment already marked it for present. Consume it even while
        // compiling: Vulkan needs the acquire wait and layout transition too.
        ctx.command_encoder().begin_render_pass(&pass_descriptor);
        return;
    };

    let diagnostics = ctx.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();
    let time_span = diagnostics.time_span(ctx.command_encoder(), "upscaling");

    {
        let mut render_pass = ctx.command_encoder().begin_render_pass(&pass_descriptor);

        if let Some(camera) = camera
            && let Some(viewport) = &camera.viewport
        {
            let size = viewport.physical_size;
            let position = viewport.physical_position;
            // DRIG patch (F927): the scissor rotates with a pre-rotated window output.
            let target = camera.physical_target_size.unwrap_or_default();
            let (x, y, w, h) = match upscaling_target.2 {
                90 => (
                    target.y.saturating_sub(position.y + size.y),
                    position.x,
                    size.y,
                    size.x,
                ),
                180 => (
                    target.x.saturating_sub(position.x + size.x),
                    target.y.saturating_sub(position.y + size.y),
                    size.x,
                    size.y,
                ),
                270 => (
                    position.y,
                    target.x.saturating_sub(position.x + size.x),
                    size.y,
                    size.x,
                ),
                _ => (position.x, position.y, size.x, size.y),
            };
            render_pass.set_scissor_rect(x, y, w, h);
        }

        render_pass.set_pipeline(pipeline);
        render_pass.set_bind_group(0, bind_group, &[]);
        render_pass.draw(0..3, 0..1);
    }

    time_span.end(ctx.command_encoder());
}
