//! DRIG patch (F1805) check: a sparse
//! buffer of the vendored bevy_render holds the CPU's values after every
//! frame, while its scatter pipeline is still compiling (whole uploads), when
//! only some pages changed (the scatter pass goes with the frame's other
//! command buffers) and when the buffer grows. Needs a GPU adapter, so it is
//! ignored by default and runs in prepush's full tier (`--include-ignored`).
use bevy::app::PluginsState;
use bevy::pbr::MeshInputUniform;
use bevy::prelude::*;
use bevy::render::render_resource::{
    AtomicSparseBufferVec, PipelineCache, SparseBufferUpdateBindGroups, SparseBufferUpdateJobs,
    SparseBufferUpdatePipelines,
};
use bevy::render::renderer::{RenderDevice, RenderQueue};
use bevy::render::{Render, RenderApp, RenderSystems};
use std::mem::{offset_of, size_of};

mod common;

#[derive(Resource)]
struct Probe {
    data: AtomicSparseBufferVec<MeshInputUniform>,
    tags: Vec<u32>,
    /// Whether the last frame used the scatter pass.
    scattered: bool,
}

fn upload(
    mut probe: ResMut<Probe>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
    cache: Res<PipelineCache>,
    mut jobs: ResMut<SparseBufferUpdateJobs>,
    mut groups: ResMut<SparseBufferUpdateBindGroups>,
    pipelines: Res<SparseBufferUpdatePipelines>,
) {
    let before = jobs.len();
    probe.data.write_buffers(&device, &queue);
    probe.data.prepare_to_populate_buffers(&device, &cache, &mut jobs, &mut groups, &pipelines);
    probe.scattered = jobs.len() > before;
}

fn uniform(tag: u32) -> MeshInputUniform {
    MeshInputUniform { tag, ..default() }
}

impl Probe {
    fn change(&mut self, index: usize, tag: u32) {
        self.tags[index] = tag;
        self.data.set(index as u32, uniform(tag));
    }
}

/// The tags in the GPU's copy.
fn read_back(world: &World) -> Vec<u32> {
    let (device, queue) = (world.resource::<RenderDevice>(), world.resource::<RenderQueue>());
    let probe = world.resource::<Probe>();
    let stride = size_of::<MeshInputUniform>();
    let size = (stride * probe.tags.len()) as u64;
    let result = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&default());
    encoder.copy_buffer_to_buffer(probe.data.buffer().unwrap(), 0, &result, 0, size);
    queue.submit([encoder.finish()]);
    result.slice(..).map_async(wgpu::MapMode::Read, |r| r.expect("map"));
    device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
    let bytes = result.slice(..).get_mapped_range();
    let at = offset_of!(MeshInputUniform, tag);
    (0..probe.tags.len())
        .map(|i| u32::from_ne_bytes(bytes[i * stride + at..][..4].try_into().unwrap()))
        .collect()
}

#[test]
#[ignore = "needs a GPU adapter"]
fn the_gpu_copy_follows_every_change() {
    let mut app = App::new();
    app.add_plugins(common::headless_plugins());
    let mut data = AtomicSparseBufferVec::new(
        wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        4,
        "scatter probe".into(),
    );
    let tags: Vec<u32> = (1..=2000).collect();
    for &tag in &tags {
        data.push(uniform(tag));
    }
    app.sub_app_mut(RenderApp)
        .insert_resource(Probe { data, tags, scattered: false })
        .add_systems(Render, upload.in_set(RenderSystems::PrepareResources));
    while app.plugins_state() == PluginsState::Adding {
        bevy::tasks::tick_global_task_pools_on_main_thread();
    }
    app.finish();
    app.cleanup();

    let (mut scattered, mut whole, mut tag) = (0, 0, 10_000);
    let mut frame = 0;
    // At most a minute for the pipeline, then 40 frames with it.
    while scattered < 40 && frame < 6000 {
        frame += 1;
        let world = app.sub_app_mut(RenderApp).world_mut();
        let mut probe = world.resource_mut::<Probe>();
        let len = probe.tags.len();
        for k in 0..(frame % 7) * 3 {
            tag += 1;
            probe.change((frame * 131 + k * 577) % len, tag);
        }
        // The last, partly filled page, and a value that does not change.
        tag += 1;
        probe.change(len - 1, tag);
        let same = probe.tags[5];
        probe.change(5, same);
        if scattered == 20 && len == 2000 {
            for _ in 0..3001 {
                tag += 1;
                probe.data.push(uniform(tag));
                probe.tags.push(tag);
            }
        }
        app.update();
        let world = app.sub_app(RenderApp).world();
        let probe = world.resource::<Probe>();
        if probe.scattered { scattered += 1 } else { whole += 1 }
        if scattered == 0 {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        if whole <= 5 || probe.scattered || probe.tags.len() != 2000 {
            let gpu = read_back(world);
            let wrong = (0..gpu.len()).find(|&i| gpu[i] != probe.tags[i]);
            assert_eq!(wrong, None, "frame {frame}, scattered {}", probe.scattered);
        }
        // Apple silicon writes the changed pages directly.
        if cfg!(all(target_os = "macos", target_arch = "aarch64")) && frame == 60 {
            return;
        }
    }
    assert_eq!(scattered, 40, "the scatter pass never ran in {frame} frames");
    assert_eq!(app.sub_app(RenderApp).world().resource::<Probe>().tags.len(), 5001);
}
