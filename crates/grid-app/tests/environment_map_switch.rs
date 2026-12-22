//! DRIG patch (F874) check: the vendored bevy_pbr keeps a camera's generated
//! environment-map bind groups only while their inputs are unchanged
//! (third_party/README.md). A headless Bevy app renders a camera with a
//! `GeneratedEnvironmentMapLight`, then switches its source cubemap the way a
//! new track's sky does. Frames without a change keep the bind groups; every
//! switch gives new ones. Needs a GPU adapter, so it is ignored by default and
//! runs in prepush's full tier (`--include-ignored`).

use bevy::app::PluginsState;
use bevy::asset::RenderAssetUsages;
use bevy::camera::RenderTarget;
use bevy::light::GeneratedEnvironmentMapLight;
use bevy::pbr::generate::{GeneratorBindGroups, RenderEnvironmentMap};
use bevy::prelude::*;
use bevy::render::render_resource::{
    BindGroupId, Extent3d, TextureDimension, TextureFormat, TextureId, TextureViewDescriptor,
    TextureViewDimension,
};
use bevy::render::RenderApp;

mod common;

fn cube(color: [u8; 4]) -> Image {
    let mut image = Image::new_fill(
        Extent3d { width: 16, height: 16, depth_or_array_layers: 6 },
        TextureDimension::D2,
        &color,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::all(),
    );
    image.texture_view_descriptor = Some(TextureViewDescriptor {
        dimension: Some(TextureViewDimension::Cube),
        ..default()
    });
    image
}

/// The source texture and the bind groups of the one probe, if prepared.
fn probe(app: &mut App) -> Option<(TextureId, Vec<BindGroupId>)> {
    let world = app.get_sub_app_mut(RenderApp).expect("render app").world_mut();
    let mut query = world.query::<(&RenderEnvironmentMap, &GeneratorBindGroups)>();
    let (map, groups) = query.iter(world).next()?;
    let mut ids = vec![
        groups.downsampling_first.id(),
        groups.downsampling_second.id(),
        groups.irradiance.id(),
        groups.copy.id(),
    ];
    ids.extend(groups.radiance.iter().map(|group| group.id()));
    Some((map.environment_map.texture.id(), ids))
}

fn all_new(before: &[BindGroupId], after: &[BindGroupId]) -> bool {
    after.iter().all(|id| !before.contains(id))
}

#[test]
#[ignore = "needs a GPU adapter"]
fn environment_map_switch_gives_new_bind_groups() {
    let mut app = App::new();
    app.add_plugins(common::headless_plugins());
    while app.plugins_state() == PluginsState::Adding {
        bevy::tasks::tick_global_task_pools_on_main_thread();
    }
    app.finish();
    app.cleanup();

    #[cfg(target_os = "macos")]
    app.sub_app_mut(RenderApp).insert_resource(bevy::pbr::generate::StageSky);

    let (first, second, target) = {
        let mut images = app.world_mut().resource_mut::<Assets<Image>>();
        (
            images.add({
                // Distinct face colours make a duplicated or misplaced face visible.
                let mut src = cube([200, 40, 40, 255]);
                let (faces, _) = src.data.as_mut().unwrap().as_chunks_mut::<{ 16 * 16 * 4 }>();
                for (i, face) in faces.iter_mut().enumerate() {
                    for pixel in face.as_chunks_mut::<4>().0 {
                        pixel[1] = 40 * i as u8;
                    }
                }
                src
            }),
            images.add(cube([40, 40, 200, 255])),
            images.add(Image::new_target_texture(64, 64, TextureFormat::Rgba8UnormSrgb, None)),
        )
    };
    let camera = app
        .world_mut()
        .spawn((
            Camera3d::default(),
            RenderTarget::Image(target.into()),
            GeneratedEnvironmentMapLight {
                environment_map: first.clone(),
                intensity: 1000.,
                ..default()
            },
        ))
        .id();

    let mut ready = None;
    for _ in 0..120 {
        app.update();
        if let Some(found) = probe(&mut app) {
            ready = Some(found);
            break;
        }
    }
    let (texture_a, groups_a) = ready.expect("environment map bind groups within 120 frames");

    // No change: the same bind groups, frame after frame.
    for _ in 0..3 {
        app.update();
        assert_eq!(probe(&mut app), Some((texture_a, groups_a.clone())), "unchanged inputs");
    }

    // A new track's sky: a different source cubemap.
    let switch = |app: &mut App, map: &Handle<Image>| {
        app.world_mut()
            .get_mut::<GeneratedEnvironmentMapLight>(camera)
            .expect("camera light")
            .environment_map = map.clone();
        app.update();
        app.update();
        probe(app).expect("bind groups after switch")
    };
    let (texture_b, groups_b) = switch(&mut app, &second);
    assert_ne!(texture_b, texture_a, "the switch reached the render world");
    assert!(all_new(&groups_a, &groups_b), "switch to the second map: all bind groups new");
    app.update();
    assert_eq!(probe(&mut app), Some((texture_b, groups_b.clone())), "kept after the switch");

    // And back: the first map's texture again, but no stale bind group.
    let (texture_back, groups_back) = switch(&mut app, &first);
    assert_eq!(texture_back, texture_a);
    assert!(all_new(&groups_b, &groups_back), "switch back: all bind groups new");

    #[cfg(target_os = "macos")]
    check_staged_faces(&mut app, camera);
}

// G482. Exercise the real pipeline with an empty public cube between two
// complete updates. A missing face, a premature copy or a stale partial
// result must be visible in the readback.
#[cfg(target_os = "macos")]
fn check_staged_faces(app: &mut App, camera: Entity) {
    use bevy::pbr::generate::{ProbeStep, downsampling_system};
    use bevy::render::renderer::{RenderDevice, RenderQueue};
    use bevy::render::{Render, RenderSystems};

    // Only the test needs readback. A 32-pixel RGBA16F row is exactly 256 bytes.
    const SIZE: usize = 6 * 32 * 256;
    let diffuse = app
        .world()
        .get::<bevy::light::EnvironmentMapLight>(camera)
        .unwrap()
        .diffuse_map
        .clone();
    app.world_mut()
        .resource_mut::<Assets<Image>>()
        .get_mut(&diffuse)
        .unwrap()
        .texture_descriptor
        .usage |= wgpu::TextureUsages::COPY_SRC;
    let layout = wgpu::TexelCopyBufferLayout {
        offset: 0,
        bytes_per_row: Some(256),
        rows_per_image: Some(32),
    };
    let read = |app: &mut App, clear: bool| {
        let w = app.sub_app_mut(RenderApp).world_mut();
        let mut query = w.query::<(&RenderEnvironmentMap, &GeneratorBindGroups)>();
        let (map, groups) = query.iter(w).next()?;
        let tex = &map.diffuse_map.texture;
        if !tex.usage().contains(wgpu::TextureUsages::COPY_SRC) {
            return None;
        }
        let id = groups.staging_id()?;
        let device = w.resource::<RenderDevice>().wgpu_device();
        let queue = w.resource::<RenderQueue>();
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: SIZE as u64,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&default());
        encoder.copy_texture_to_buffer(
            tex.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout,
            },
            tex.size(),
        );
        queue.submit([encoder.finish()]);
        buffer.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        let bytes = buffer.slice(..).get_mapped_range().to_vec();
        if clear {
            queue.write_texture(tex.as_image_copy(), &vec![0; SIZE], layout, tex.size());
        }
        Some((id, bytes))
    };
    let expected = (0..240)
        .find_map(|_| {
            app.update();
            let (id, bytes) = read(app, true)?;
            bytes
                .as_chunks::<8>()
                .0
                .iter()
                .all(|p| p[0] != 0 || p[1] != 0)
                .then_some((id, bytes))
        })
        .expect("complete diffuse map after pipeline compilation");

    use ProbeStep::*;
    // Run the paired path first, with no older partial cube to mask a missing face.
    let mut steps = [FirstPair, SecondPair, LastPair, PublishPairs, Stage, Publish].into_iter();
    let request = move |mut groups: Query<&mut GeneratorBindGroups>| {
        groups.single_mut().unwrap().step = steps.next().unwrap();
    };
    app.sub_app_mut(RenderApp).add_systems(
        Render,
        request
            .after(RenderSystems::PrepareBindGroups)
            .before(downsampling_system),
    );
    for private_frames in [3, 1] {
        for _ in 0..private_frames {
            app.update();
            let (id, staged) = read(app, false).unwrap();
            assert_eq!(id, expected.0);
            assert!(staged.iter().all(|&b| b == 0), "partial diffuse map was visible");
        }
        app.update();
        let (id, published) = read(app, private_frames == 3).unwrap();
        assert_eq!(id, expected.0);
        assert!(published == expected.1, "all six faces must match the full filter byte for byte");
    }
}
