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

// Mip 1 and the diffuse map are both 32 x 32, so both readbacks use full rows.
const SIDE: u32 = 64;

fn cube(color: [u8; 4]) -> Image {
    let mut image = Image::new_fill(
        Extent3d { width: SIDE, height: SIDE, depth_or_array_layers: 6 },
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
                let (faces, _) = src.data.as_mut().unwrap().as_chunks_mut::<{ (SIDE * SIDE * 4) as usize }>();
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
    check_staged_faces(&mut app, camera, false);
}

// A real atmosphere probe, with a known input instead of a moving sky.
// Without an Atmosphere component no render pass overwrites the fixture.
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[test]
#[ignore = "needs a Metal adapter"]
fn sky_integration_preserves_energy_direction_and_staging() {
    let mut app = App::new();
    app.add_plugins(common::headless_plugins().disable::<bevy::log::LogPlugin>());
    while app.plugins_state() == PluginsState::Adding {
        bevy::tasks::tick_global_task_pools_on_main_thread();
    }
    app.finish();
    app.cleanup();

    app.sub_app_mut(RenderApp)
        .insert_resource(bevy::pbr::generate::StageSky);

    app.sub_app_mut(RenderApp)
        .insert_resource(bevy::pbr::generate::IntegrateSky);
    let target = app
        .world_mut()
        .resource_mut::<Assets<Image>>()
        .add(Image::new_target_texture(
            64,
            64,
            TextureFormat::Rgba8UnormSrgb,
            None,
        ));
    let camera = app
        .world_mut()
        .spawn((
            Camera3d::default(),
            RenderTarget::Image(target.into()),
            bevy::light::AtmosphereEnvironmentMapLight::default(),
        ))
        .id();
    for _ in 0..120 {
        app.update();
        if probe(&mut app).is_some() {
            break;
        }
    }
    let handle = app
        .world()
        .get::<GeneratedEnvironmentMapLight>(camera)
        .unwrap()
        .environment_map
        .clone();
    {
        let mut images = app.world_mut().resource_mut::<Assets<Image>>();
        let mut image = images.get_mut(&handle).unwrap();
        assert_eq!(image.texture_descriptor.size.width, 512);
        image.texture_descriptor.usage |= wgpu::TextureUsages::COPY_DST;
        for (i, pixel) in image.data.as_mut().unwrap().as_chunks_mut::<8>().0.iter_mut().enumerate() {
            // Half floats. Red is one everywhere. Green is one only on +X.
            let green = if i < 512 * 512 { 0x3c } else { 0 };
            pixel.copy_from_slice(&[0, 0x3c, 0, green, 0, 0, 0, 0x3c]);
        }
    }
    check_staged_faces(&mut app, camera, true);
}

// G482. Exercise the real pipeline with an empty public cube between two
// complete updates. A missing face, a premature copy or a stale partial
// result must be visible in the readback.
#[cfg(target_os = "macos")]
fn check_staged_faces(app: &mut App, camera: Entity, integrated: bool) {
    use bevy::pbr::generate::{ProbeStep, downsampling_system};
    use bevy::render::renderer::{RenderDevice, RenderQueue};
    use bevy::render::{Render, RenderSystems};

    // Only the test needs readback. A 32-pixel RGBA16F row is exactly 256 bytes.
    const SIZE: usize = 6 * 32 * 256;
    let light = app.world().get::<bevy::light::EnvironmentMapLight>(camera).unwrap();
    let handles = [light.diffuse_map.clone(), light.specular_map.clone()];
    for handle in handles {
        app.world_mut()
            .resource_mut::<Assets<Image>>()
            .get_mut(&handle)
            .unwrap()
            .texture_descriptor
            .usage |= wgpu::TextureUsages::COPY_SRC;
    }
    let layout = wgpu::TexelCopyBufferLayout {
        offset: 0,
        bytes_per_row: Some(256),
        rows_per_image: Some(32),
    };
    let read = |app: &mut App, clear: bool| {
        let w = app.sub_app_mut(RenderApp).world_mut();
        let mut query = w.query::<(&RenderEnvironmentMap, &GeneratorBindGroups)>();
        let (map, groups) = query.iter(w).next()?;
        let diffuse = &map.diffuse_map.texture;
        let specular = &map.specular_map.texture;
        if ![diffuse, specular].iter().all(|tex| tex.usage().contains(wgpu::TextureUsages::COPY_SRC)) {
            return None;
        }
        let id = groups.staging_id()?;
        let device = w.resource::<RenderDevice>().wgpu_device();
        let queue = w.resource::<RenderQueue>();
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: (2 * SIZE) as u64,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&default());
        let mut mip = specular.as_image_copy();
        mip.mip_level = 1;
        let extent = diffuse.size();
        for (src, offset) in [(diffuse.as_image_copy(), 0), (mip, SIZE as u64)] {
            encoder.copy_texture_to_buffer(
                src,
                wgpu::TexelCopyBufferInfo {
                    buffer: &buffer,
                    layout: wgpu::TexelCopyBufferLayout { offset, ..layout },
                },
                extent,
            );
        }
        queue.submit([encoder.finish()]);
        buffer.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        let bytes = buffer.slice(..).get_mapped_range().to_vec();
        if clear {
            for dst in [diffuse.as_image_copy(), mip] {
                queue.write_texture(dst, &vec![0; SIZE], layout, extent);
            }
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
        .expect("complete diffuse and specular maps after pipeline compilation");

    if integrated {
        let pixels = &expected.1[..SIZE];
        let f16 = |offset: usize| u16::from_le_bytes([pixels[offset], pixels[offset + 1]]);
        for i in (0..SIZE).step_by(8) {
            assert!(f16(i).abs_diff(0x3c00) <= 2, "uniform red must stay one");
            assert_eq!(f16(i + 4), 0, "blue must stay zero");
        }
        let center = 8 * (16 * 32 + 16) + 2;
        assert!(f16(center) > 0x3800, "most light from +X reaches +X");
        assert_eq!(f16(center + 32 * 32 * 8), 0, "no +X light reaches -X");
        // Adjacent to the face centre, symmetry of the quadrature makes
        // mirrored normals agree. Independent random samples would differ.
        for y in 0..32 {
            for x in 0..16 {
                let left = f16(8 * (y * 32 + x) + 2);
                let right = f16(8 * (y * 32 + 31 - x) + 2);
                assert!(left.abs_diff(right) <= 2, "asymmetric light at {x},{y}");
            }
        }
    }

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
            assert!(staged.iter().all(|&b| b == 0), "partial diffuse or specular update was visible");
        }
        app.update();
        let (id, published) = read(app, private_frames == 3).unwrap();
        assert_eq!(id, expected.0);
        assert!(published == expected.1, "all six faces of both maps must match the full filter byte for byte");
    }
}
