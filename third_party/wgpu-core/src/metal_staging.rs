//! DRIG: bounded staging for full queue writes to coherent Metal buffers.
//! Each device owns its retired allocations. No Arc back to the device.
//! Keep at most 32 buffers per size class, with 4 buffers in the largest
//! class (under 20 MiB idle in total). Never wait or call Metal under a lock.

use alloc::{boxed::Box, vec::Vec};
use parking_lot::Mutex;

type Raw = Box<dyn hal::DynBuffer>;
const MIN_SHIFT: u32 = 8; // 256 B
const MAX_SHIFT: u32 = 20; // 1 MiB

pub(crate) struct Pool {
    bins: [Mutex<Vec<Raw>>; (MAX_SHIFT - MIN_SHIFT + 1) as usize],
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Class(u8);

impl Class {
    pub(crate) fn for_size(size: wgt::BufferSize) -> Option<Self> {
        (size.get() <= 1 << MAX_SHIFT)
            .then(|| Self(size.get().next_power_of_two().ilog2().max(MIN_SHIFT) as u8))
    }

    pub(crate) fn capacity(self) -> wgt::BufferSize {
        wgt::BufferSize::new(1 << self.0).unwrap()
    }

    fn index(self) -> usize {
        self.0 as usize - MIN_SHIFT as usize
    }
}

impl Pool {
    pub(crate) fn new(backend: wgt::Backend) -> Option<Self> {
        (backend == wgt::Backend::Metal
            && std::env::var("GRID_METAL_STAGING_POOL").as_deref() != Ok("0"))
        .then(|| Self {
            bins: Default::default(),
        })
    }

    pub(crate) fn take(&self, class: Class) -> Option<Raw> {
        self.bins[class.index()].try_lock()?.pop()
    }

    pub(crate) fn put(&self, class: Class, raw: Raw) -> Result<(), Raw> {
        if let Some(mut free) = self.bins[class.index()].try_lock() {
            if free.len() < 32.min((4 << 20) >> class.0) {
                free.push(raw);
                return Ok(());
            }
        }
        Err(raw)
    }

    pub(crate) fn destroy(self, device: &dyn hal::DynDevice) {
        for bin in self.bins {
            for raw in bin.into_inner() {
                // SAFETY: Only retired buffers from this device enter the pool.
                unsafe { device.destroy_buffer(raw) };
            }
        }
    }
}
