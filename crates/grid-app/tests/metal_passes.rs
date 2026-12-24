//! GPU readback checks for compute tracker reuse and adjacent render passes.
//! Run on macOS with and without GRID_METAL_JOIN_RENDER=0 and
//! GRID_WGPU_COMPUTE_TRACKER_POOL=0 to exercise both paths.

// Exercise the presentation clock on CI without a Metal device.
#[path = "../../../third_party/wgpu-hal/src/metal/cadence.rs"]
mod cadence;

use bevy::tasks::block_on;

fn device_and_queue() -> (wgpu::Device, wgpu::Queue) {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter = block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))
        .expect("a GPU adapter");
    block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).expect("a device")
}

#[test]
#[ignore = "needs a GPU adapter"]
fn alternating_compute_passes_preserve_resource_dependencies() {
    let (device, queue) = device_and_queue();
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: None,
        source: wgpu::ShaderSource::Wgsl(
            r"
            @group(0) @binding(0) var<storage, read> src: u32;
            @group(0) @binding(1) var<storage, read_write> dst: u32;
            @group(0) @binding(2) var pixels: texture_2d<u32>;
            @group(0) @binding(3) var output_pixels: texture_storage_2d<r32uint, write>;
            @compute @workgroup_size(1)
            fn main() {
                let pixel = textureLoad(pixels, vec2i(0), 0).x;
                dst = pixel + 1u;
                textureStore(output_pixels, vec2i(0), vec4u(src + 2u));
            }"
            .into(),
        ),
    });
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: None,
        layout: None,
        module: &shader,
        entry_point: Some("main"),
        compilation_options: Default::default(),
        cache: None,
    });
    let buffer = |size, usage| {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size,
            usage,
            mapped_at_creation: false,
        })
    };
    let pair = || {
        let data = buffer(4, wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC);
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R32Uint,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::STORAGE_BINDING,
            view_formats: &[],
        });
        (data, texture.create_view(&Default::default()))
    };
    let pairs = [pair(), pair()];
    let groups = [0, 1].map(|i| {
        let (src, pixels) = &pairs[i];
        let (dst, output) = &pairs[1 - i];
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: src.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: dst.as_entire_binding() },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(pixels),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(output),
                },
            ],
        })
    });
    let result = buffer(64, wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ);
    let mut expected = Vec::new();
    // Both resources start at zero. Each pass reads the previous pair and
    // writes to the other pair, including across command buffer boundaries.
    let (mut value, mut pixel) = (0u32, 0u32);
    for round in 0..4 {
        let mut encoder = device.create_command_encoder(&Default::default());
        for i in 0..4 {
            {
                let mut pass = encoder.begin_compute_pass(&Default::default());
                pass.set_pipeline(&pipeline);
                pass.set_bind_group(0, &groups[i % 2], &[]);
                pass.dispatch_workgroups(1, 1, 1);
            }
            (value, pixel) = (pixel + 1, value + 2);
            expected.extend(value.to_le_bytes());
            let offset = 4 * (round * 4 + i as u64);
            encoder.copy_buffer_to_buffer(&pairs[1 - i % 2].0, 0, &result, offset, 4);
        }
        queue.submit([encoder.finish()]);
    }
    result.slice(..).map_async(wgpu::MapMode::Read, |r| r.expect("map"));
    device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
    assert_eq!(&*result.slice(..).get_mapped_range(), expected.as_slice());
}

// A discard followed by Load needs an intervening zero-init. Joining the
// buffers must never move this clear before the earlier writes. The copies
// also check the boundaries on both sides of non-render commands.
#[test]
#[ignore = "needs a GPU adapter"]
fn adjacent_render_passes_preserve_clears_and_discard_fixups() {
    let (device, queue) = device_and_queue();
    let size = wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 };
    let target = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = target.create_view(&Default::default());
    let result = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: 12,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    let pass = |encoder: &mut wgpu::CommandEncoder, load, store| {
        encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load, store },
            })],
            ..Default::default()
        });
    };
    use wgpu::{
        Color,
        LoadOp::{Clear, Load},
        StoreOp::{Discard, Store},
    };
    for (offset, store, color) in
        [(0, Store, Color::GREEN), (4, Discard, Color::RED), (8, Store, Color::BLUE)]
    {
        pass(&mut encoder, Clear(Color::WHITE), Store);
        pass(&mut encoder, Clear(color), store);
        pass(&mut encoder, Load, Store);
        encoder.copy_texture_to_buffer(
            target.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &result,
                layout: wgpu::TexelCopyBufferLayout { offset, ..Default::default() },
            },
            size,
        );
    }
    queue.submit([encoder.finish()]);
    result.slice(..).map_async(wgpu::MapMode::Read, |r| r.expect("map"));
    device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
    assert_eq!(&*result.slice(..).get_mapped_range(), &[0u8, 255, 0, 255, 0, 0, 0, 0, 0, 0, 255, 255]);
}
