//! DRIG patch (F1111 step 5) check: the vendored bevy_render keeps a
//! persistent wgpu pipeline cache (third_party/README.md,
//! docs/PIPELINE_WARMUP.md 2.4). Headless Bevy apps render a lit cube one
//! after another in one process: the first finds no file and writes one, the
//! second loads it, and damaged files (garbage, a flipped payload byte) are
//! rejected, rendering continues and a valid file is written again. The apps
//! use Vulkan, the backend with a wgpu pipeline cache; without a Vulkan
//! adapter the test only reports that. Needs a GPU adapter, so it is ignored
//! by default and runs in prepush (`--include-ignored`).

use bevy::app::PluginsState;
use bevy::camera::RenderTarget;
use bevy::prelude::*;
use bevy::render::pipelined_rendering::PipelinedRenderingPlugin;
use bevy::render::settings::{RenderCreation, WgpuSettings};
use bevy::render::RenderPlugin;
use bevy::render::render_resource::{
    drig_pipeline_cache_saves, drig_pipeline_cache_status, drig_set_pipeline_cache_dir,
    TextureFormat,
};
use bevy::window::ExitCondition;
use bevy::winit::WinitPlugin;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// A headless app rendering a lit cube into an image.
fn app_with_scene() -> App {
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin {
                primary_window: None,
                exit_condition: ExitCondition::DontExit,
                ..default()
            })
            .set(RenderPlugin {
                render_creation: RenderCreation::Automatic(Box::new(WgpuSettings {
                    backends: Some(wgpu::Backends::VULKAN),
                    ..default()
                })),
                ..default()
            })
            .disable::<WinitPlugin>()
            .disable::<bevy::audio::AudioPlugin>()
            .disable::<bevy::log::LogPlugin>()
            .disable::<PipelinedRenderingPlugin>(),
    );
    while app.plugins_state() == PluginsState::Adding {
        bevy::tasks::tick_global_task_pools_on_main_thread();
    }
    app.finish();
    app.cleanup();
    let world = app.world_mut();
    let target = world
        .resource_mut::<Assets<Image>>()
        .add(Image::new_target_texture(64, 64, TextureFormat::Rgba8UnormSrgb, None));
    let mesh = world.resource_mut::<Assets<Mesh>>().add(Cuboid::default());
    let material = world.resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial::default());
    world.spawn((
        Camera3d::default(),
        RenderTarget::Image(target.into()),
        Transform::from_xyz(2.0, 2.0, 4.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    world.spawn((Mesh3d(mesh), MeshMaterial3d(material)));
    world.spawn((DirectionalLight::default(), Transform::from_xyz(1.0, 3.0, 2.0).looking_at(Vec3::ZERO, Vec3::Y)));
    app
}

/// Updates the app until the process has written one more cache file.
fn run_until_saved(app: &mut App, what: &str) {
    let before = drig_pipeline_cache_saves();
    let deadline = Instant::now() + Duration::from_secs(90);
    while drig_pipeline_cache_saves() == before {
        assert!(Instant::now() < deadline, "{what}: no cache file written within 90 s");
        app.update();
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// The one cache file in `dir`.
fn cache_file(dir: &Path) -> PathBuf {
    let files: Vec<_> = std::fs::read_dir(dir)
        .expect("cache dir")
        .map(|entry| entry.expect("dir entry").path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "bin"))
        .collect();
    assert_eq!(files.len(), 1, "one cache file in {}: {files:?}", dir.display());
    files[0].clone()
}

#[test]
#[ignore = "needs a GPU adapter"]
fn pipeline_cache_file_is_written_loaded_and_survives_damage() {
    let dir = std::env::temp_dir().join(format!("drig-pipeline-cache-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    drig_set_pipeline_cache_dir(dir.clone());

    let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
    desc.backends = wgpu::Backends::VULKAN;
    let vulkan = bevy::tasks::block_on(wgpu::Instance::new(desc).enumerate_adapters(wgpu::Backends::VULKAN));
    if vulkan.is_empty() {
        eprintln!("no Vulkan adapter: the pipeline cache is not used here, nothing to check");
        return;
    }
    drop(vulkan);

    let mut app = app_with_scene();
    assert_eq!(drig_pipeline_cache_status(), Some("missing"), "first start: no file yet");
    run_until_saved(&mut app, "first start");
    drop(app);
    let file = cache_file(&dir);
    let good = std::fs::read(&file).expect("cache file");
    assert!(good.starts_with(b"DRIGPC01") && good.len() > 64, "a written cache file");

    let mut app = app_with_scene();
    assert_eq!(drig_pipeline_cache_status(), Some("loaded"), "second start loads the file");
    for _ in 0..10 {
        app.update();
    }
    drop(app);

    // Damage: garbage, then a valid header with one payload byte flipped.
    let mut flipped = good.clone();
    *flipped.last_mut().expect("payload") ^= 0x5a;
    for (bytes, expected) in [(vec![0x42; 64], "bad_magic"), (flipped, "bad_hash")] {
        std::fs::write(&file, &bytes).expect("damage the file");
        let mut app = app_with_scene();
        assert_eq!(drig_pipeline_cache_status(), Some(expected), "damaged file rejected");
        run_until_saved(&mut app, expected);
        drop(app);
        let rewritten = std::fs::read(cache_file(&dir)).expect("rewritten file");
        assert!(rewritten.starts_with(b"DRIGPC01"), "{expected}: a valid file written again");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
