//! DRIG patch (F1795) check: `block_on_render_pipeline` in
//! the vendored bevy_render leaves a pipeline ready also when its shader came
//! after the first try, and does not wait for the pipelines queued before it.
//! The window's last copy depends on it: without that pipeline the window
//! shows only the clear colour. Needs a GPU adapter, so it is ignored by
//! default and runs in prepush's full tier (`--include-ignored`).
use bevy::app::PluginsState;
use bevy::asset::uuid_handle;
use bevy::prelude::*;
use bevy::render::RenderApp;
use bevy::render::render_resource::*;
use bevy::shader::Shader;

mod common;

const SHADER: Handle<Shader> = uuid_handle!("6d1f7a52-3c0e-4b7b-9a55-0c8e63700001");
const CODE: &str = "
@vertex fn vertex(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    return vec4(f32(i & 1u) * 4.0 - 1.0, f32(i & 2u) * 2.0 - 1.0, 0.0, 1.0);
}
@fragment fn fragment() -> @location(0) vec4<f32> { return vec4(1.0); }
";

fn pipeline(shader: &Handle<Shader>, format: TextureFormat) -> RenderPipelineDescriptor {
    RenderPipelineDescriptor {
        label: Some("awaited".into()),
        vertex: VertexState {
            shader: shader.clone(),
            entry_point: Some("vertex".into()),
            ..default()
        },
        fragment: Some(FragmentState {
            shader: shader.clone(),
            entry_point: Some("fragment".into()),
            targets: vec![Some(format.into())],
            ..default()
        }),
        ..default()
    }
}

#[test]
#[ignore = "needs a GPU adapter"]
fn an_awaited_pipeline_is_ready_when_its_shader_came_late() {
    let mut app = App::new();
    app.add_plugins(common::headless_plugins());
    while app.plugins_state() == PluginsState::Adding {
        bevy::tasks::tick_global_task_pools_on_main_thread();
    }
    app.finish();
    app.cleanup();
    let render = app.sub_app_mut(RenderApp).world_mut();
    let mut cache = render.resource_mut::<PipelineCache>();
    let id = cache.queue_render_pipeline(pipeline(&SHADER, TextureFormat::Rgba8Unorm));
    cache.block_on_render_pipeline(id);
    assert!(cache.get_render_pipeline(id).is_none(), "its shader is not there yet");

    cache.set_shader(SHADER.id(), Shader::from_wgsl(CODE, "awaited.wgsl"));
    cache.block_on_render_pipeline(id);
    assert!(cache.get_render_pipeline(id).is_some(), "late shader: {:?}", cache.get_render_pipeline_state(id));

    // One that was queued behind others is ready at once, too.
    let last = [TextureFormat::Rgba16Float, TextureFormat::R8Unorm, TextureFormat::Bgra8Unorm]
        .map(|format| cache.queue_render_pipeline(pipeline(&SHADER, format)))[2];
    cache.block_on_render_pipeline(last);
    assert!(cache.get_render_pipeline(last).is_some());
}
