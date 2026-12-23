//! `GRID_FRAME_OUTSIDE=1`: GPU work of a frame that the `gpu_ms` markers do not
//! cover (row 582, docs/PERFORMANCE.md "GPU work outside the markers").
//!
//! Five timestamps a frame, two of them in submissions of their own:
//!
//! - `Start`: submitted first thing in the render frame, so it runs once the
//!   GPU is through with the frame before, its present included.
//! - `Uploads`: submitted right before the graph's command buffers. wgpu puts
//!   every pending buffer and texture write in front of that submission.
//! - `Head`: in front of the frame's own submission, which first waits for the
//!   window's image.
//! - `First` and `Last`: the ends of the graph's own command buffers. Buffers
//!   queued before the graph (mesh_stream.rs) run between `Head` and `First`.
//!
//! `upload` = Start..Uploads, `wait` = Uploads..Head, `early` = Head..First,
//! `graph` = First..Last and `tail` = Last..Start of the next frame. The GPU may
//! idle inside `upload` while the CPU builds the frame, so the parts add up to
//! the frame only in a run that the graphics card limits. The extra submissions
//! exist only with the switch.
use std::sync::{
    Arc,
    atomic::{AtomicU8, Ordering},
};

use bevy::{
    prelude::*,
    render::{
        Render, RenderSystems,
        render_resource::{MapMode, PollType},
        renderer::{PendingCommandBuffers, RenderContext, RenderDevice, RenderGraph, RenderGraphSystems, RenderQueue},
    },
};

const MARKS: usize = 5;
/// Frames of one block; a block is resolved and read back as a whole.
const FRAMES: usize = 64;
/// Blocks in flight. One is reused only after the others passed.
const BLOCKS: usize = 4;

#[derive(Clone, Copy)]
enum At {
    Start,
    Uploads,
    Head,
    First,
    Last,
}

struct Block {
    buffer: wgpu::Buffer,
    /// 0 recording or free, 1 map asked for, 2 mapped, 3 failed.
    state: Arc<AtomicU8>,
}

#[derive(Resource)]
struct Outside {
    set: wgpu::QuerySet,
    resolve: wgpu::Buffer,
    blocks: Vec<Block>,
    frame: usize,
    /// The current frame writes all its marks.
    live: bool,
    period_ms: f64,
}

impl Outside {
    fn query(&self, at: At) -> Option<u32> {
        let slot = self.frame % (FRAMES * BLOCKS);
        self.live.then_some((slot * MARKS + at as usize) as u32)
    }
}

pub(super) fn install(render: &mut SubApp) {
    if !crate::dev::var("GRID_FRAME_OUTSIDE").is_ok_and(|v| v == "1") {
        return;
    }
    render.add_systems(bevy::render::RenderStartup, startup);
    let on = |outside: Option<Res<Outside>>| outside.is_some();
    render.add_systems(
        Render,
        start.before(RenderSystems::ExtractCommands).run_if(on),
    );
    render.add_systems(
        RenderGraph,
        (
            graph_mark::<{ At::First as u8 }>
                .before(RenderGraphSystems::Begin)
                .run_if(on),
            (graph_mark::<{ At::Last as u8 }>, uploads)
                .chain()
                .after(RenderGraphSystems::Render)
                .after(super::gpu_resolve)
                .before(RenderGraphSystems::Submit)
                .run_if(on),
        ),
    );
}

fn startup(mut commands: Commands, device: Res<RenderDevice>, queue: Res<RenderQueue>) {
    let need = wgpu::Features::TIMESTAMP_QUERY | wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS;
    if !device.features().contains(need) {
        println!("frame_outside unavailable: no timestamps inside encoders");
        return;
    }
    let device = device.wgpu_device();
    let queries = (FRAMES * BLOCKS * MARKS) as u32;
    let bytes = (FRAMES * MARKS * 8) as u64;
    let buffer = |label, size, usage| {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size,
            usage,
            mapped_at_creation: false,
        })
    };
    commands.insert_resource(Outside {
        set: device.create_query_set(&wgpu::QuerySetDescriptor {
            label: Some("frame_outside"),
            ty: wgpu::QueryType::Timestamp,
            count: queries,
        }),
        resolve: buffer(
            "frame_outside_resolve",
            bytes * BLOCKS as u64,
            wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
        ),
        blocks: (0..BLOCKS)
            .map(|_| Block {
                buffer: buffer(
                    "frame_outside_readback",
                    bytes,
                    wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                ),
                state: Arc::new(AtomicU8::new(0)),
            })
            .collect(),
        frame: 0,
        live: false,
        period_ms: f64::from(queue.get_timestamp_period()) / 1e6,
    });
}

/// A command buffer that holds one timestamp.
fn mark(outside: &Outside, at: At, device: &RenderDevice) -> Option<wgpu::CommandBuffer> {
    let query = outside.query(at)?;
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("frame_outside"),
    });
    encoder.write_timestamp(&outside.set, query);
    Some(encoder.finish())
}

fn submit_mark(outside: &Outside, at: At, device: &RenderDevice, queue: &RenderQueue) {
    if let Some(buffer) = mark(outside, at, device) {
        queue.submit([buffer]);
    }
}

fn start(mut outside: ResMut<Outside>, device: Res<RenderDevice>, queue: Res<RenderQueue>) {
    let outside = &mut *outside;
    let _ = device.wgpu_device().poll(PollType::Poll);
    for block in &outside.blocks {
        report(block, outside.period_ms);
    }
    if outside.live {
        outside.frame += 1;
    }
    if outside.live && outside.frame.is_multiple_of(FRAMES) {
        let done = (outside.frame / FRAMES - 1) % BLOCKS;
        read_back(outside, done, &device, &queue);
    }
    // A block still being read holds the timeline until it is free.
    let block = &outside.blocks[outside.frame / FRAMES % BLOCKS];
    outside.live = block.state.load(Ordering::Acquire) == 0;
    submit_mark(outside, At::Start, &device, &queue);
}

fn uploads(
    outside: Res<Outside>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
    mut pending: ResMut<PendingCommandBuffers>,
) {
    submit_mark(&outside, At::Uploads, &device, &queue);
    if let Some(head) = mark(&outside, At::Head, &device) {
        let graph = pending.take();
        pending.push(std::iter::once(head).chain(graph));
    }
}

fn graph_mark<const AT: u8>(outside: Res<Outside>, mut ctx: RenderContext) {
    let at = if AT == At::First as u8 { At::First } else { At::Last };
    if let Some(query) = outside.query(at) {
        ctx.command_encoder().write_timestamp(&outside.set, query);
    }
}

fn read_back(outside: &Outside, block: usize, device: &RenderDevice, queue: &RenderQueue) {
    let count = (FRAMES * MARKS) as u32;
    let first = block as u32 * count;
    let offset = u64::from(first) * 8;
    let Block { buffer, state } = &outside.blocks[block];
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("frame_outside_resolve"),
    });
    encoder.resolve_query_set(&outside.set, first..first + count, &outside.resolve, offset);
    encoder.copy_buffer_to_buffer(&outside.resolve, offset, buffer, 0, u64::from(count) * 8);
    queue.submit([encoder.finish()]);
    state.store(1, Ordering::Release);
    let state = state.clone();
    buffer.map_async(MapMode::Read, .., move |r| {
        state.store(if r.is_ok() { 2 } else { 3 }, Ordering::Release);
    });
}

fn report(block: &Block, period_ms: f64) {
    match block.state.load(Ordering::Acquire) {
        2 => {}
        3 => return block.state.store(0, Ordering::Release),
        _ => return,
    }
    let ticks: Vec<u64> = {
        let view = block.buffer.slice(..).get_mapped_range();
        view.as_chunks::<8>().0.iter().map(|b| u64::from_ne_bytes(*b)).collect()
    };
    block.buffer.unmap();
    block.state.store(0, Ordering::Release);
    if let Some([upload, wait, early, graph, tail]) = parts(&ticks) {
        println!(
            "frame_outside frames={} period_ms={:.2} upload={:.2} wait={:.2} early={:.2} graph={:.2} tail={:.2}",
            FRAMES - 1,
            (upload + wait + early + graph + tail) * period_ms,
            upload * period_ms,
            wait * period_ms,
            early * period_ms,
            graph * period_ms,
            tail * period_ms,
        );
    }
}

/// Mean ticks of upload, wait, early, graph and tail over a block; `None` when a mark
/// runs backwards (a frame that wrote no marks, a counter reset).
fn parts(ticks: &[u64]) -> Option<[f64; MARKS]> {
    let frames = (ticks.len() / MARKS).checked_sub(1).filter(|n| *n > 0)?;
    let mut sum = [0u64; MARKS];
    for pair in ticks[..(frames + 1) * MARKS].windows(MARKS + 1).step_by(MARKS) {
        // Submission order: Start, Uploads, Head, First, Last, next Start.
        for (part, ends) in sum.iter_mut().zip(pair.windows(2)) {
            *part += ends[1].checked_sub(ends[0])?;
        }
    }
    Some(sum.map(|s| s as f64 / frames as f64))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_split_a_frame_and_reject_a_missing_mark() {
        // Two whole frames and the start of a third.
        let ticks = [0, 10, 12, 20, 100, 105, 125, 125, 135, 215, 220, 0, 0, 0, 0];
        assert_eq!(parts(&ticks), Some([15., 1., 9., 80., 5.]));
        assert_eq!(parts(&[5, 10, 0, 20, 100, 105, 0, 0, 0, 0]), None);
        assert_eq!(parts(&ticks[..5]), None);
    }
}
