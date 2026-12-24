//! Bindless slabs for DRIG's own material types (rows 469, 507, 508, 510, 511).
//!
//! `Opaque3dBatchSetKey` holds the material bind group, so a type that is not
//! bindless makes every material its own multi-draw call in every pass. A type
//! that opts in here indexes one slab. Its non-bindless bind group stays for
//! DX12, Metal, tile-based GPUs and the A/B switch (docs/PERFORMANCE.md, "Row 469").
use std::sync::OnceLock;

use bevy::render::{render_resource::AsBindGroup, renderer::RenderDevice, settings::WgpuFeatures};

/// Developer switch of one material type: `NAME=0` keeps one bind group per
/// material, `NAME=1` shares slabs on a tile-based GPU too.
pub(crate) struct Switch {
    name: &'static str,
    /// Shares slabs on a tile-based GPU without being asked to.
    tiled: bool,
    forced: OnceLock<Option<bool>>,
}

impl Switch {
    pub(crate) const fn new(name: &'static str) -> Self {
        Self { name, tiled: false, forced: OnceLock::new() }
    }

    /// For a type whose slabs are worth it on a tile-based GPU too.
    pub(crate) const fn for_every_gpu(name: &'static str) -> Self {
        Self { name, tiled: true, forced: OnceLock::new() }
    }

    pub(crate) fn on(&self, device: &RenderDevice) -> bool {
        let forced = *self.forced.get_or_init(|| match crate::dev::var(self.name).as_deref() {
            Ok("0") => Some(false),
            Ok("1") => Some(true),
            _ => None,
        });
        forced.unwrap_or_else(|| self.tiled || !tile_based(device))
    }

    /// `M` shares slabs here: switched on, and the device has what `M` needs,
    /// with room for the shared storage buffers.
    pub(crate) fn supported<M: AsBindGroup>(&self, device: &RenderDevice) -> bool {
        self.on(device) && M::bindless_supported(device) && storage_arrays_supported(device)
    }
}

/// A GPU that keeps render targets in tile memory, as phones' do: it offers
/// memory that is only allocated when a target leaves the tile. Indexing the
/// slabs per pixel costs such a GPU more than the saved draws give back
/// (docs/ANDROID_PLAN.md).
fn tile_based(device: &RenderDevice) -> bool {
    device.wgpu_device().adapter_info().transient_saves_memory
}

/// Arrays of storage buffers indexed per draw. wgpu offers them on Vulkan;
/// its DX12 and Metal backends keep one bind group per material.
pub(crate) fn storage_arrays_supported(device: &RenderDevice) -> bool {
    device.features().contains(
        WgpuFeatures::BUFFER_BINDING_ARRAY
            | WgpuFeatures::STORAGE_RESOURCE_BINDING_ARRAY
            | WgpuFeatures::SAMPLED_TEXTURE_AND_STORAGE_BUFFER_ARRAY_NON_UNIFORM_INDEXING,
    ) && device.limits().max_storage_buffers_per_shader_stage >= 8
}
