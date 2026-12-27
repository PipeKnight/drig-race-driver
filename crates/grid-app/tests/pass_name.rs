//! DRIG patch (row 791) check: a render pass span whose name is built at run
//! time gives the name's memory back when it ends. Upstream's
//! `PassSpanGuard::end` forgets the guard with the name in it. Needs a GPU
//! adapter for a real pass, so it is ignored by default and runs in prepush's
//! full tier (`--include-ignored`).

use bevy::render::diagnostic::{DiagnosticsRecorder, RecordDiagnostics};
use bevy::tasks::block_on;
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::Arc;
use std::sync::atomic::{AtomicIsize, Ordering};

/// A length nothing else here allocates, so the blocks of this size are the names.
const NAME: usize = 7919;
static LIVE_NAMES: AtomicIsize = AtomicIsize::new(0);

struct CountNames;

#[global_allocator]
static ALLOCATOR: CountNames = CountNames;

// SAFETY: every call goes to the system allocator unchanged; only a counter is added.
unsafe impl GlobalAlloc for CountNames {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if layout.size() == NAME {
            LIVE_NAMES.fetch_add(1, Ordering::Relaxed);
        }
        // SAFETY: the caller keeps `GlobalAlloc::alloc`'s contract.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        if layout.size() == NAME {
            LIVE_NAMES.fetch_sub(1, Ordering::Relaxed);
        }
        // SAFETY: the caller keeps `GlobalAlloc::dealloc`'s contract.
        unsafe { System.dealloc(pointer, layout) }
    }
}

#[test]
#[ignore = "needs a GPU adapter"]
fn an_ended_pass_span_frees_its_name() {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter = block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))
        .expect("a GPU adapter");
    let (device, _queue) =
        block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).expect("a device");
    let mut encoder = device.create_command_encoder(&Default::default());
    // The game without a recorder takes this path too: the guard holds the name either way.
    let recorder: Option<Arc<DiagnosticsRecorder>> = None;
    for _ in 0..4 {
        let mut pass = encoder.begin_compute_pass(&Default::default());
        let name = "n".repeat(NAME);
        assert_eq!(LIVE_NAMES.load(Ordering::Relaxed), 1);
        let span = recorder.pass_span(&mut pass, name);
        span.end(&mut pass);
        assert_eq!(
            LIVE_NAMES.load(Ordering::Relaxed),
            0,
            "the name is still allocated"
        );
    }
}
