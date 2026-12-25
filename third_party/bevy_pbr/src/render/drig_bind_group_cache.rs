//! DRIG patch (F874): keeps bind groups between frames while their layout and
//! every bound resource are unchanged.
//!
//! Bevy 0.19.1 recreates the GPU preprocessing bind groups for every view,
//! phase and batch set each frame, although their buffers rarely change. The
//! cache key holds the layout and, per entry, the binding index and a clone of
//! the bound buffer (with offset and size), sampler or texture view. A clone
//! keeps its resource alive, so a reallocated buffer, a resized range or a new
//! view always gives a new key, and an old bind group is never handed out for
//! new resources. Entries not used for [`KEEP_FRAMES`] are dropped: Bevy
//! keeps two sets of preprocessing buffers and swaps them every frame
//! (`collect_buffers_for_phase`), so a bind group comes back every other frame,
//! and those of a view that is not drawn in every frame later still.
//! Resources the key cannot hold (binding arrays, acceleration structures and
//! external textures) bypass the cache. `GRID_BEVY_BIND_GROUP_CACHE=0` turns
//! the DRIG bind group caches off (A/B timing, image checks).

use core::hash::{BuildHasher, Hash, Hasher};
use core::num::NonZeroU64;
use std::sync::{Mutex, MutexGuard, OnceLock};

use bevy_platform::{collections::HashMap, hash::FixedHasher};
use bevy_render::{
    render_resource::{BindGroup, BindGroupEntry, BindGroupLayout, BindingResource},
    renderer::RenderDevice,
};

/// Whether the DRIG bind group caches are on: `GRID_BEVY_BIND_GROUP_CACHE`,
/// read once; any value but `0` (or no value) means on.
pub fn bind_group_cache_enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        std::env::var("GRID_BEVY_BIND_GROUP_CACHE").map_or(true, |value| value.trim() != "0")
    })
}

#[derive(Clone, PartialEq, Eq, Hash)]
enum ResourceKey {
    Buffer(wgpu::Buffer, u64, Option<NonZeroU64>),
    Sampler(wgpu::Sampler),
    TextureView(wgpu::TextureView),
}

/// A bound resource by reference.
#[derive(PartialEq, Eq, Hash)]
enum ResourceRef<'a> {
    Buffer(&'a wgpu::Buffer, u64, Option<NonZeroU64>),
    Sampler(&'a wgpu::Sampler),
    TextureView(&'a wgpu::TextureView),
}

impl ResourceKey {
    fn by_ref(&self) -> ResourceRef<'_> {
        match self {
            Self::Buffer(buffer, offset, size) => ResourceRef::Buffer(buffer, *offset, *size),
            Self::Sampler(sampler) => ResourceRef::Sampler(sampler),
            Self::TextureView(view) => ResourceRef::TextureView(view),
        }
    }
}

/// `None` for a resource the key cannot hold.
fn resource_ref<'a>(resource: &'a BindingResource<'_>) -> Option<ResourceRef<'a>> {
    Some(match resource {
        BindingResource::Buffer(binding) => {
            ResourceRef::Buffer(binding.buffer, binding.offset, binding.size)
        }
        BindingResource::Sampler(sampler) => ResourceRef::Sampler(sampler),
        BindingResource::TextureView(view) => ResourceRef::TextureView(view),
        _ => return None,
    })
}

#[derive(Clone, PartialEq, Eq)]
struct Key {
    layout: BindGroupLayout,
    entries: Vec<(u32, ResourceKey)>,
}

/// The hash of a request, or `None` if the key cannot hold one of its resources.
fn request_hash(layout: &BindGroupLayout, entries: &[BindGroupEntry<'_>]) -> Option<u64> {
    let mut state = FixedHasher.build_hasher();
    layout.hash(&mut state);
    for entry in entries {
        (entry.binding, resource_ref(&entry.resource)?).hash(&mut state);
    }
    Some(state.finish())
}

impl Key {
    /// Whether a request is this key, compared without cloning its resources:
    /// a hit allocates nothing.
    fn is(&self, layout: &BindGroupLayout, entries: &[BindGroupEntry<'_>]) -> bool {
        *layout == self.layout
            && entries.len() == self.entries.len()
            && entries.iter().zip(&self.entries).all(|(entry, (binding, resource))| {
                entry.binding == *binding
                    && resource_ref(&entry.resource) == Some(resource.by_ref())
            })
    }
}

/// A kept bind group.
struct Kept {
    key: Key,
    bind_group: BindGroup,
    /// The frame that last used it.
    used: u64,
}

/// Frames an entry stays after its last use. Views that are not drawn in every
/// frame (reflection faces, far shadow levels) come back after several frames,
/// times the two buffer sets that Bevy swaps.
pub const KEEP_FRAMES: u64 = 64;
/// Frames between two searches for entries to drop.
const SWEEP_EVERY: u64 = 16;

fn key(layout: &BindGroupLayout, entries: &[BindGroupEntry<'_>]) -> Option<Key> {
    let mut keys = Vec::with_capacity(entries.len());
    for entry in entries {
        let resource = match &entry.resource {
            BindingResource::Buffer(binding) => {
                ResourceKey::Buffer(binding.buffer.clone(), binding.offset, binding.size)
            }
            BindingResource::Sampler(sampler) => ResourceKey::Sampler((*sampler).clone()),
            BindingResource::TextureView(view) => ResourceKey::TextureView((*view).clone()),
            _ => return None,
        };
        keys.push((entry.binding, resource));
    }
    Some(Key {
        layout: layout.clone(),
        entries: keys,
    })
}

/// Counters of a [`BindGroupCache`], for tests and diagnostics.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BindGroupCacheStats {
    /// Bind groups handed out from the cache.
    pub hits: u64,
    /// Bind groups created (cache misses and uncacheable entries).
    pub created: u64,
    /// Entries held now.
    pub entries: usize,
}

#[derive(Default)]
struct Inner {
    frame: u64,
    /// By [`request_hash`]; requests with the same hash share a list.
    map: HashMap<u64, Vec<Kept>>,
    entries: usize,
    hits: u64,
    created: u64,
}

/// A bind group cache keyed on the layout and all bound resources.
#[derive(Default)]
pub struct BindGroupCache {
    inner: Mutex<Inner>,
}

impl BindGroupCache {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Starts a frame: drops the entries that were not used in the last two
    /// frames.
    pub fn begin_frame(&self) {
        let mut inner = self.lock();
        inner.frame += 1;
        if !inner.frame.is_multiple_of(SWEEP_EVERY) {
            return;
        }
        let keep_from = inner.frame.saturating_sub(KEEP_FRAMES);
        let mut entries = 0;
        inner.map.retain(|_, kept| {
            kept.retain(|kept| kept.used >= keep_from);
            entries += kept.len();
            !kept.is_empty()
        });
        inner.entries = entries;
    }

    /// Like [`RenderDevice::create_bind_group`], but returns the bind group
    /// made earlier for the same layout and resources, if there is one.
    pub fn create_bind_group<'a>(
        &self,
        render_device: &RenderDevice,
        label: impl Into<wgpu::Label<'a>>,
        layout: &'a BindGroupLayout,
        entries: &'a [BindGroupEntry<'a>],
    ) -> BindGroup {
        let mut inner = self.lock();
        let hash = bind_group_cache_enabled()
            .then(|| request_hash(layout, entries))
            .flatten();
        let frame = inner.frame;
        if let Some(kept) = hash
            .and_then(|hash| inner.map.get_mut(&hash))
            .and_then(|kept| kept.iter_mut().find(|kept| kept.key.is(layout, entries)))
        {
            kept.used = frame;
            let bind_group = kept.bind_group.clone();
            inner.hits += 1;
            return bind_group;
        }
        let Some((hash, key)) = hash.zip(key(layout, entries)) else {
            inner.created += 1;
            return render_device.create_bind_group(label, layout, entries);
        };
        let bind_group = render_device.create_bind_group(label, layout, entries);
        inner.created += 1;
        inner.entries += 1;
        inner.map.entry(hash).or_default().push(Kept {
            key,
            bind_group: bind_group.clone(),
            used: frame,
        });
        bind_group
    }

    /// The counters so far.
    pub fn stats(&self) -> BindGroupCacheStats {
        let inner = self.lock();
        BindGroupCacheStats {
            hits: inner.hits,
            created: inner.created,
            entries: inner.entries,
        }
    }
}

/// A [`RenderDevice`] that creates bind groups through a [`BindGroupCache`].
/// It lets the patched Bevy call sites keep their `create_bind_group` calls.
#[derive(Clone, Copy)]
pub struct CachingRenderDevice<'a> {
    /// The device.
    pub device: &'a RenderDevice,
    /// The cache.
    pub cache: &'a BindGroupCache,
}

impl CachingRenderDevice<'_> {
    /// See [`BindGroupCache::create_bind_group`].
    pub fn create_bind_group<'b>(
        &self,
        label: impl Into<wgpu::Label<'b>>,
        layout: &'b BindGroupLayout,
        entries: &'b [BindGroupEntry<'b>],
    ) -> BindGroup {
        self.cache
            .create_bind_group(self.device, label, layout, entries)
    }
}
