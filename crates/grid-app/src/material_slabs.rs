//! Bindless slabs for DRIG's own material types (rows 469, 507, 508, 510, 511).
//!
//! `Opaque3dBatchSetKey` holds the material bind group, so a type that is not
//! bindless makes every material its own multi-draw call in every pass. A type
//! that opts in here indexes one slab. Its non-bindless bind group stays for
//! DX12, Metal, phones and the A/B switch (docs/PERFORMANCE.md, "Row 469").
use std::sync::OnceLock;

use bevy::render::{render_resource::AsBindGroup, renderer::RenderDevice, settings::WgpuFeatures};

/// Developer switch of one material type: `NAME=0` keeps one bind group per material.
pub(crate) struct Switch {
    name: &'static str,
    on: OnceLock<bool>,
}

impl Switch {
    pub(crate) const fn new(name: &'static str) -> Self {
        Self { name, on: OnceLock::new() }
    }

    fn on(&self) -> bool {
        *self.on.get_or_init(|| crate::dev::var(self.name).as_deref() != Ok("0"))
    }

    /// `M` shares slabs here: switched on, and the device has what `M` needs,
    /// with room for the shared storage buffers.
    pub(crate) fn supported<M: AsBindGroup>(&self, device: &RenderDevice) -> bool {
        self.on() && M::bindless_supported(device) && storage_arrays_supported(device)
    }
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
