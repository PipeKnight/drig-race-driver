//! DRIG patch (CAR_REFLECTIONS 4.7) check: while the vendored bevy_render's
//! `ViewEncoder` is in force, the render systems of one schedule record into
//! one shared command encoder, and a system's `add_command_buffer` closes it in
//! front of the added buffer. The GPU must still see every step in the systems'
//! order, with far fewer command buffers than the upstream path, which runs
//! the same schedule afterwards. Every step copies the current value of a
//! shared word into its own history slot, then writes its own number into that
//! word, so the history shows the exact order. Needs a GPU adapter, so it is
//! ignored by default and runs in prepush's full tier (`--include-ignored`).

use bevy::ecs::schedule::{IntoScheduleConfigs, Schedule, ScheduleLabel, SingleThreadedExecutor};
use bevy::prelude::*;
use bevy::render::renderer::{
    PendingCommandBuffers, RenderContext, RenderDevice, ViewEncoder, parallel_finish_enabled,
    set_parallel_finish_default,
};
use bevy::tasks::{ComputeTaskPool, TaskPool, block_on};

/// Steps per schedule run: one per system, plus one more in each system that
/// also adds a finished buffer.
const SYSTEMS: u32 = 9;

#[derive(ScheduleLabel, Debug, Clone, PartialEq, Eq, Hash)]
struct Steps;

#[derive(Resource)]
struct Gpu {
    word: wgpu::Buffer,
    history: wgpu::Buffer,
    values: Vec<wgpu::Buffer>,
    /// The step number the next step writes.
    next: u32,
}

impl Gpu {
    fn record(&mut self, encoder: &mut wgpu::CommandEncoder) {
        let i = self.next;
        self.next += 1;
        encoder.copy_buffer_to_buffer(&self.word, 0, &self.history, 4 * u64::from(i), 4);
        encoder.copy_buffer_to_buffer(&self.values[i as usize], 0, &self.word, 0, 4);
    }
}

/// System `k`: records one step in the render context's encoder; every third
/// system also records a step of its own and adds it as a finished buffer, and
/// system 4 adds its buffer before it records. System 1 isolates its step
/// between an overlapped split and a deferred split. Both must stay in
/// sequence with the prefinished buffers, regardless of worker timing.
fn step<const K: u32>(mut context: RenderContext, mut gpu: ResMut<Gpu>, device: Res<RenderDevice>) {
    let add = |gpu: &mut Gpu, context: &mut RenderContext| {
        let mut own = device.create_command_encoder(&Default::default());
        gpu.record(&mut own);
        context.add_command_buffer(own.finish());
    };
    if K == 4 {
        add(&mut gpu, &mut context);
    }
    if K == 1 {
        context.split_view_encoder_with_overlap(true);
    }
    gpu.record(context.command_encoder());
    if K == 1 {
        context.split_view_encoder();
        assert!(!context.split_view_encoder(), "no empty buffer after a split");
    }
    if K % 3 == 2 {
        add(&mut gpu, &mut context);
    }
}

fn steps_per_run() -> u32 {
    (0..SYSTEMS).map(|k| 1 + u32::from(k % 3 == 2 || k == 4)).sum()
}

#[test]
#[ignore = "needs a GPU adapter"]
fn shared_view_encoder_keeps_the_systems_order() {
    ComputeTaskPool::get_or_init(TaskPool::default);
    set_parallel_finish_default(true);
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter = block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))
        .expect("a GPU adapter");
    let (device, queue) =
        block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).expect("a device");
    let total = 2 * steps_per_run();
    let buffer = |label, size, usage, data: Option<&[u32]>| {
        let b = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size,
            usage,
            mapped_at_creation: false,
        });
        if let Some(data) = data {
            let bytes: Vec<u8> = data.iter().flat_map(|v| v.to_le_bytes()).collect();
            queue.write_buffer(&b, 0, &bytes);
        }
        b
    };
    let copy = wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST;
    let gpu = Gpu {
        word: buffer("word", 4, copy, Some(&[0])),
        history: buffer("history", 4 * u64::from(total), copy, None),
        values: (1..=total).map(|i| buffer("value", 4, copy, Some(&[i]))).collect(),
        next: 0,
    };

    let mut world = World::new();
    world.insert_resource(RenderDevice::from(device.clone()));
    world.init_resource::<PendingCommandBuffers>();
    world.init_resource::<ViewEncoder>();
    world.insert_resource(gpu);
    let mut schedule = Schedule::new(Steps);
    schedule.set_executor(SingleThreadedExecutor::new());
    schedule.add_systems(
        (step::<0>, step::<1>, step::<2>, step::<3>, step::<4>, step::<5>, step::<6>, step::<7>, step::<8>)
            .chain(),
    );
    world.add_schedule(schedule);

    // Shared: begin, run, end, as the camera driver does for a core schedule.
    world.resource::<ViewEncoder>().begin();
    world.run_schedule(Steps);
    world.resource_scope(|world, mut pending: Mut<PendingCommandBuffers>| {
        world.resource::<ViewEncoder>().end(&mut pending);
    });
    assert!(!world.resource::<ViewEncoder>().is_active());
    let shared = world.resource_mut::<PendingCommandBuffers>().take();
    // Upstream path: the same systems, each with its own encoder.
    world.run_schedule(Steps);
    let upstream = world.resource_mut::<PendingCommandBuffers>().take();
    assert_eq!(world.resource::<Gpu>().next, total);
    // Shared: system 4's added buffer splits the encoder, as does each added
    // buffer of systems 2, 5 and 8: four added buffers, four encoders, plus the
    // open encoder at the end (the last system adds after recording, so none).
    // With parallel finish, system 1 also splits the first run into three.
    let expected = if parallel_finish_enabled() { 10 } else { 8 };
    assert_eq!(shared.len(), expected, "shared encoder: one per run between boundaries");
    assert_eq!(upstream.len() as u32, steps_per_run(), "upstream: one buffer per step");
    queue.submit(shared);
    queue.submit(upstream);

    let readback = buffer(
        "readback",
        4 * u64::from(total),
        wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        None,
    );
    let mut encoder = device.create_command_encoder(&Default::default());
    encoder.copy_buffer_to_buffer(&world.resource::<Gpu>().history, 0, &readback, 0, 4 * u64::from(total));
    queue.submit([encoder.finish()]);
    readback.slice(..).map_async(wgpu::MapMode::Read, |r| r.expect("map"));
    device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
    let seen: Vec<u32> = readback
        .slice(..)
        .get_mapped_range()
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| u32::from_le_bytes(*c))
        .collect();
    let expected: Vec<u32> = (0..total).collect();
    assert_eq!(seen, expected, "step i must see step i-1's write: the systems' order is kept");
}
