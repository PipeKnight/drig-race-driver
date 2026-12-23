//! Per-family memory attribution of a race (backlog row 176, docs/MEMORY_ATTRIBUTION.md).
//!
//! With `GRID_MEM_REPORT=SECONDS` (a developer switch) the race prints a
//! `mem_report` line 10 s after start and every SECONDS after that. The line holds:
//! - the process counters (private bytes, working set);
//! - the Windows heaps' allocated and committed bytes;
//! - the CPU bytes Bevy keeps in `Assets<Image>` and `Assets<Mesh>`;
//! - the raw DDS sources still held by the scene container.
//!
//! A build with the `mem-attrib` feature installs [`Tagged`] as the global
//! allocator. It then also prints the live heap bytes of each [`Tag`]: the
//! load phase (or texture decode) that made each allocation, kept with the
//! block until it is freed. Without the feature [`enter`] costs nothing.
use bevy::prelude::*;

/// What made an allocation. A tag is set for a thread by [`enter`] and
/// stays with the block for its whole life (a later `realloc` keeps it).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
#[cfg_attr(not(feature = "mem-attrib"), allow(dead_code))]
pub(crate) enum Tag {
    /// Not inside any tagged phase: Bevy, wgpu, the frame loop, systems.
    Other = 0,
    /// The scene build outside the phases below (`scene_app`, `setup`).
    Scene,
    /// The track package, land and route parts (`load_with_livery`).
    Track,
    /// The field's car models, liveries and low levels (`append_car`).
    Cars,
    /// DDS decode into images (`texture_upload`).
    Textures,
    /// The simulation: track collision, vehicles, opponents (`start_driving`).
    Physics,
    /// Race audio banks (`install_race_audio`).
    Audio,
}

/// Every tag with its report name, in [`Tag`] order.
#[cfg_attr(not(feature = "mem-attrib"), allow(dead_code))]
pub(crate) const TAGS: [(Tag, &str); 7] = [
    (Tag::Other, "other"),
    (Tag::Scene, "scene"),
    (Tag::Track, "track"),
    (Tag::Cars, "cars"),
    (Tag::Textures, "textures"),
    (Tag::Physics, "physics"),
    (Tag::Audio, "audio"),
];

/// Restores the thread's previous tag when dropped.
#[must_use]
pub(crate) struct Guard {
    #[cfg(feature = "mem-attrib")]
    previous: u8,
}

/// Tags this thread's allocations with `tag` until the guard drops.
pub(crate) fn enter(tag: Tag) -> Guard {
    #[cfg(feature = "mem-attrib")]
    {
        Guard {
            previous: tagged::CURRENT.with(|c| c.replace(tag as u8)),
        }
    }
    #[cfg(not(feature = "mem-attrib"))]
    {
        let _ = tag;
        Guard {}
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        #[cfg(feature = "mem-attrib")]
        tagged::CURRENT.with(|c| c.set(self.previous));
    }
}

#[cfg(feature = "mem-attrib")]
pub(crate) use tagged::Tagged;

#[cfg(feature = "mem-attrib")]
mod tagged {
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::cell::Cell;
    use std::sync::atomic::{AtomicI64, Ordering::Relaxed};

    thread_local! {
        pub(super) static CURRENT: Cell<u8> = const { Cell::new(0) };
    }
    const N: usize = super::TAGS.len();
    /// Live bytes (as the callers asked for them) and blocks per tag.
    pub(super) static LIVE: [AtomicI64; N] = [const { AtomicI64::new(0) }; N];
    pub(super) static BLOCKS: [AtomicI64; N] = [const { AtomicI64::new(0) }; N];
    /// The tag byte sits this far before the block the caller gets.
    const HEADER: usize = 16;

    /// The System block for `layout` and the offset of the caller's block in it.
    fn outer(layout: Layout) -> Option<(Layout, usize)> {
        let pad = layout.align().max(HEADER);
        Some((Layout::from_size_align(layout.size().checked_add(pad)?, pad).ok()?, pad))
    }

    /// The System allocator with a tag byte in front of every block.
    pub(crate) struct Tagged;

    impl Tagged {
        /// # Safety
        /// As [`GlobalAlloc::alloc`].
        unsafe fn allocate(&self, layout: Layout, zeroed: bool) -> *mut u8 {
            let Some((outer, pad)) = outer(layout) else {
                return std::ptr::null_mut();
            };
            // SAFETY: `outer` has a non-zero size (pad >= 16).
            let base = unsafe {
                if zeroed {
                    System.alloc_zeroed(outer)
                } else {
                    System.alloc(outer)
                }
            };
            if base.is_null() {
                return base;
            }
            let tag = CURRENT.try_with(Cell::get).unwrap_or(0).min(N as u8 - 1);
            // SAFETY: `pad` <= the block's size, and pad - HEADER >= 0 is in it too.
            let block = unsafe { base.add(pad) };
            unsafe { block.sub(HEADER).write(tag) };
            LIVE[tag as usize].fetch_add(layout.size() as i64, Relaxed);
            BLOCKS[tag as usize].fetch_add(1, Relaxed);
            block
        }
    }

    // SAFETY: every block comes from System with `outer(layout)`, and the
    // caller's pointer is `pad` bytes in, aligned to `layout.align()` because
    // `pad` is a multiple of it.
    unsafe impl GlobalAlloc for Tagged {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            unsafe { self.allocate(layout, false) }
        }

        unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
            unsafe { self.allocate(layout, true) }
        }

        unsafe fn dealloc(&self, block: *mut u8, layout: Layout) {
            let (outer, pad) = outer(layout).expect("layout allocated before");
            // SAFETY: `block` came from `allocate` with this layout.
            unsafe {
                let tag = block.sub(HEADER).read() as usize;
                LIVE[tag].fetch_sub(layout.size() as i64, Relaxed);
                BLOCKS[tag].fetch_sub(1, Relaxed);
                System.dealloc(block.sub(pad), outer);
            }
        }

        unsafe fn realloc(&self, block: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
            let (outer, pad) = outer(layout).expect("layout allocated before");
            let Some(new_outer) = new_size.checked_add(pad) else {
                return std::ptr::null_mut();
            };
            // SAFETY: `block` came from `allocate` with this layout; System
            // keeps the header bytes (the block's start) on a move.
            unsafe {
                let tag = block.sub(HEADER).read() as usize;
                let base = System.realloc(block.sub(pad), outer, new_outer);
                if base.is_null() {
                    return base;
                }
                LIVE[tag].fetch_add(new_size as i64 - layout.size() as i64, Relaxed);
                base.add(pad)
            }
        }
    }
}

/// The report interval from `GRID_MEM_REPORT` (seconds, default 30), if set.
pub(crate) fn interval() -> Option<f64> {
    let value = crate::dev::var("GRID_MEM_REPORT").ok()?;
    Some(value.trim().parse::<f64>().ok().filter(|s| *s >= 1.0).unwrap_or(30.0))
}

/// Allocated and committed bytes summed over the process heaps, and their count.
#[cfg(windows)]
fn heaps() -> Option<(u64, u64, usize)> {
    #[repr(C)]
    #[derive(Default)]
    struct HeapSummary {
        cb: u32,
        allocated: usize,
        committed: usize,
        reserved: usize,
        max_reserve: usize,
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetProcessHeaps(count: u32, heaps: *mut isize) -> u32;
        fn HeapSummary(heap: isize, flags: u32, summary: *mut HeapSummary) -> i32;
    }
    let mut handles = vec![0isize; 256];
    // SAFETY: the buffer holds `handles.len()` handles.
    let count = unsafe { GetProcessHeaps(handles.len() as u32, handles.as_mut_ptr()) } as usize;
    let (mut allocated, mut committed) = (0u64, 0u64);
    for &heap in &handles[..count.min(handles.len())] {
        let mut s = HeapSummary {
            cb: size_of::<HeapSummary>() as u32,
            ..Default::default()
        };
        // SAFETY: a heap handle of this process and a summary of the size given.
        if unsafe { HeapSummary(heap, 0, &mut s) } != 0 {
            allocated += s.allocated as u64;
            committed += s.committed as u64;
        }
    }
    (count > 0).then_some((allocated, committed, count))
}

/// The same from glibc's allocator, all arenas and large blocks (`mallinfo2`,
/// looked up at run time because glibc has it only since 2.33).
#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn heaps() -> Option<(u64, u64, usize)> {
    // SAFETY: looks a symbol up by a terminated name; it has this signature.
    let info = unsafe {
        let symbol = libc::dlsym(libc::RTLD_DEFAULT, c"mallinfo2".as_ptr());
        if symbol.is_null() {
            return None;
        }
        std::mem::transmute::<*mut libc::c_void, unsafe extern "C" fn() -> libc::mallinfo2>(symbol)()
    };
    let large = info.hblkhd as u64;
    Some((info.uordblks as u64 + large, info.arena as u64 + large, 1))
}

#[cfg(not(any(windows, all(target_os = "linux", target_env = "gnu"))))]
fn heaps() -> Option<(u64, u64, usize)> {
    None
}

/// CPU bytes of a mesh still in the main world: vertex attributes and indices.
pub(crate) fn mesh_bytes(mesh: &Mesh) -> usize {
    let attributes = mesh
        .try_attributes()
        .map_or(0, |a| a.map(|(_, values)| values.get_bytes().len()).sum());
    let indices = match mesh.try_indices_option() {
        Ok(Some(bevy::mesh::Indices::U16(i))) => i.len() * 2,
        Ok(Some(bevy::mesh::Indices::U32(i))) => i.len() * 4,
        _ => 0,
    };
    attributes + indices
}

fn mb(bytes: u64) -> f64 {
    bytes as f64 / (1024.0 * 1024.0)
}

/// Prints a `mem_report` line 10 s after start and every interval after that.
pub(crate) fn report(
    time: Res<Time<Real>>,
    images: Res<Assets<Image>>,
    meshes: Res<Assets<Mesh>>,
    car: Option<Res<crate::Car>>,
    mut next: Local<Option<f64>>,
) {
    let Some(interval) = interval() else { return };
    let now = time.elapsed_secs_f64();
    if now < *next.get_or_insert(10.0) {
        return;
    }
    *next = Some(now + interval);
    let mut s = format!("mem_report t_s={now:.0}");
    if let Some(m) = crate::fixed_ticks::process_memory() {
        s += &format!(" priv_mb={:.0} ws_mb={:.0}", mb(m.private), mb(m.resident));
    }
    if let Some((allocated, committed, count)) = heaps() {
        s += &format!(" heap_alloc_mb={:.0} heap_commit_mb={:.0} heaps={count}", mb(allocated), mb(committed));
    }
    let (mut image_count, mut image_bytes) = (0usize, 0u64);
    for (_, image) in images.iter() {
        if let Some(data) = &image.data {
            image_count += 1;
            image_bytes += data.len() as u64;
        }
    }
    let (mut mesh_count, mut mesh_cpu) = (0usize, 0u64);
    for (_, mesh) in meshes.iter() {
        let bytes = mesh_bytes(mesh);
        if bytes > 0 {
            mesh_count += 1;
            mesh_cpu += bytes as u64;
        }
    }
    s += &format!(
        " images_cpu={image_count} image_cpu_mb={:.0} meshes_cpu={mesh_count} mesh_cpu_mb={:.0}",
        mb(image_bytes),
        mb(mesh_cpu)
    );
    if let Some(car) = car {
        let raw: usize = car.textures.values().map(Vec::len).sum::<usize>()
            + car.liveries.iter().flat_map(|l| l.values()).map(Vec::len).sum::<usize>();
        s += &format!(" scene_dds_mb={:.0}", mb(raw as u64));
    }
    #[cfg(feature = "mem-attrib")]
    {
        use std::sync::atomic::Ordering::Relaxed;
        let mut blocks = 0;
        for (i, (_, name)) in TAGS.iter().enumerate() {
            s += &format!(" tag_{name}_mb={:.0}", tagged_mb(tagged::LIVE[i].load(Relaxed)));
            blocks += tagged::BLOCKS[i].load(Relaxed);
        }
        // Each block carries at least a 16-byte header the counts above leave out.
        s += &format!(" blocks={blocks} header_mb={:.0}", tagged_mb(blocks * 16));
    }
    println!("{s}");
}

/// The process heaps for the front-end loop's menu line (` heap_alloc_mb=..
/// heap_commit_mb=..`), empty where the system does not sum them. Windows'
/// committed figure counts areas its heaps already gave back (1000 MB too much
/// after a race, row 566): read the private bytes for what the process holds.
pub(crate) fn heap_fields() -> String {
    heaps().map_or_else(String::new, |(allocated, committed, _)| {
        format!(" heap_alloc_mb={:.0} heap_commit_mb={:.0}", mb(allocated), mb(committed))
    })
}

/// The live heap for the front-end loop's menu line (` live_mb=.. live_blocks=..
/// live_tags=..`), empty without the `mem-attrib` feature. Unlike the private
/// bytes it leaves out what the allocator keeps after a free, so growth here
/// is memory something still holds (backlog row 566).
pub(crate) fn live_fields() -> String {
    #[cfg(feature = "mem-attrib")]
    {
        use std::sync::atomic::Ordering::Relaxed;
        let bytes: Vec<i64> = tagged::LIVE.iter().map(|b| b.load(Relaxed)).collect();
        let blocks: i64 = tagged::BLOCKS.iter().map(|b| b.load(Relaxed)).sum();
        let tags: Vec<String> = TAGS
            .iter()
            .zip(&bytes)
            .map(|((_, name), b)| format!("{name}:{:.2}", tagged_mb(*b)))
            .collect();
        format!(
            " live_mb={:.2} live_blocks={blocks} live_tags={}",
            tagged_mb(bytes.iter().sum()),
            tags.join(",")
        )
    }
    #[cfg(not(feature = "mem-attrib"))]
    String::new()
}

#[cfg(feature = "mem-attrib")]
fn tagged_mb(bytes: i64) -> f64 {
    bytes as f64 / (1024.0 * 1024.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mesh_bytes_count_attributes_and_indices() {
        let mut mesh = Mesh::new(
            bevy::mesh::PrimitiveTopology::TriangleList,
            bevy::asset::RenderAssetUsages::MAIN_WORLD,
        );
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0.0f32; 3]; 4]);
        mesh.insert_indices(bevy::mesh::Indices::U16(vec![0, 1, 2, 2, 3, 0]));
        assert_eq!(mesh_bytes(&mesh), 4 * 12 + 6 * 2);
    }

    #[test]
    fn guards_nest_without_the_feature_too() {
        let outer = enter(Tag::Track);
        {
            let _inner = enter(Tag::Textures);
        }
        drop(outer);
        assert_eq!(TAGS[Tag::Audio as usize].0, Tag::Audio);
    }
}
