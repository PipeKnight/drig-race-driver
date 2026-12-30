//! Exercise the actual Bevy page tracker and read back the destination after
//! each upload. The pure range tests also run on hosts without Metal.
#[path = "../../../third_party/bevy_render/src/render_resource/metal_upload_ranges.rs"]
mod metal_upload_ranges;

#[test]
fn partial_pages_keep_a_dirty_bit_after_growing_and_truncating() {
    use bevy::pbr::MeshInputUniform;
    use bevy::render::render_resource::AtomicSparseBufferVec;

    let mut buffer = AtomicSparseBufferVec::new(wgpu::BufferUsages::STORAGE, 2, "growth".into());
    for len in [1, 256, 257, 513] {
        buffer.grow(len);
        buffer.set(len - 1, MeshInputUniform::default());
    }
    for len in [257, 1] {
        buffer.truncate(len);
        buffer.set(len - 1, MeshInputUniform::default());
    }
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
mod common;

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[test]
#[ignore = "requires an Apple silicon GPU"]
fn direct_updates_preserve_clean_pages_and_survive_reallocation() {
    use bevy::{
        app::PluginsState,
        ecs::system::SystemState,
        pbr::MeshInputUniform,
        prelude::*,
        render::{
            RenderApp,
            render_resource::{
                AtomicSparseBufferVec, PipelineCache, SparseBufferUpdateBindGroups,
                SparseBufferUpdateJobs, SparseBufferUpdatePipelines,
            },
            renderer::{RenderDevice, RenderQueue},
        },
    };
    use std::mem::{offset_of, size_of};

    let mut app = App::new();
    app.add_plugins(common::headless_plugins());
    while app.plugins_state() == PluginsState::Adding {
        bevy::tasks::tick_global_task_pools_on_main_thread();
    }
    app.finish();
    app.cleanup();
    let world = app.sub_app_mut(RenderApp).world_mut();
    let mut state = SystemState::<(
        Res<RenderDevice>,
        Res<RenderQueue>,
        Res<PipelineCache>,
        ResMut<SparseBufferUpdateJobs>,
        ResMut<SparseBufferUpdateBindGroups>,
        Res<SparseBufferUpdatePipelines>,
    )>::new(world);
    let (device, queue, cache, mut jobs, mut groups, pipelines) = state.get_mut(world).unwrap();
    let mut data = AtomicSparseBufferVec::new(
        wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        2,
        "range readback".into(),
    );
    let mut tags = Vec::new();
    for (len, changes) in [
        (267, &[][..]),
        (267, &[1, 252, 256, 266]),
        (267, &[]),
        (267, &[0, 12, 24, 36, 48, 60, 72, 84, 96]),
        (4099, &[8, 4098]),
        (4099, &[1024, 4097]),
        (
            4099,
            &[0, 100, 200, 212, 560, 840, 1300, 2400, 3200, 3600, 4098],
        ),
        (4099, &[]),
        (257, &[256]),
        (268, &[266]),
    ] {
        if len < tags.len() {
            data.truncate(len as u32);
            tags.truncate(len);
        }
        if tags.len() == 257 && len == 268 {
            data.grow(len as u32);
            tags.resize(len, 0);
        }
        for i in tags.len()..len {
            let tag = i as u32 + 1;
            data.push(MeshInputUniform { tag, ..default() });
            tags.push(tag);
        }
        for &i in changes {
            tags[i] += 10_000;
            data.set(
                i as u32,
                MeshInputUniform {
                    tag: tags[i],
                    ..default()
                },
            );
        }
        data.write_buffers(&device, &queue);
        data.prepare_to_populate_buffers(&device, &cache, &mut jobs, &mut groups, &pipelines);
        assert!(jobs.is_empty());
        let stride = size_of::<MeshInputUniform>();
        let size = (stride * len) as u64;
        let result = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&default());
        encoder.copy_buffer_to_buffer(data.buffer().unwrap(), 0, &result, 0, size);
        queue.submit([encoder.finish()]);
        result
            .slice(..)
            .map_async(wgpu::MapMode::Read, |r| r.expect("map"));
        device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("poll");
        let bytes = result.slice(..).get_mapped_range();
        for (i, &expected) in tags.iter().enumerate() {
            let start = i * stride + offset_of!(MeshInputUniform, tag);
            assert_eq!(
                &bytes[start..start + 4],
                &expected.to_ne_bytes(),
                "element {i}"
            );
        }
    }
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[test]
#[ignore = "requires an Apple silicon GPU"]
fn repeated_queue_writes_keep_in_flight_data_and_mapping_isolated() {
    use bevy::tasks::block_on;
    use wgpu::{BufferDescriptor, BufferUsages};

    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter = block_on(instance.request_adapter(&Default::default())).unwrap();
    assert_eq!(adapter.get_info().backend, wgpu::Backend::Metal);
    let (device, queue) = block_on(adapter.request_device(&Default::default())).unwrap();
    let buffer = |size, usage, mapped_at_creation| {
        device.create_buffer(&BufferDescriptor {
            label: None,
            size,
            usage,
            mapped_at_creation,
        })
    };
    let copy = BufferUsages::COPY_SRC | BufferUsages::COPY_DST;
    // Include adjacent sizes in one bin, the largest cached size and the uncached path.
    let sizes = [4, 252, 256, 260, 508, 4096, 1048576, 1048580];
    let stride: u64 = sizes.iter().sum();
    let src = buffer(stride, copy, false);
    for pass in 0..4 {
        let mut results = Vec::new();
        for submission in 0..4 {
            let dst = buffer(stride, BufferUsages::COPY_DST | BufferUsages::MAP_READ, false);
            let mut offset = 0;
            let mut expected = Vec::new();
            for (index, size) in sizes.into_iter().enumerate() {
                let tag = 1 + index as u8 + submission * 8 + pass * 32;
                let data = vec![tag; size as usize];
                queue.write_buffer(&src, offset, &data);
                expected.extend_from_slice(&data);
                offset += size;
            }
            let mut encoder = device.create_command_encoder(&Default::default());
            encoder.copy_buffer_to_buffer(&src, 0, &dst, 0, stride);
            queue.submit([encoder.finish()]);
            results.push((dst, expected));
        }
        for (dst, _) in &results {
            dst.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
        }
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        for (dst, expected) in results {
            assert_eq!(&dst.slice(..).get_mapped_range()[..], &expected);
            dst.unmap();
        }
        // A public mapping of the same size must not reveal a prior upload.
        let fresh = buffer(4096, copy, true);
        assert!(fresh.slice(..).get_mapped_range().iter().all(|&b| b == 0));
        fresh.unmap();
    }
}
