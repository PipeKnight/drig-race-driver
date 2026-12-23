//! Shared material uniform: one GPU buffer bound by every material of a family in place of
//! each material's own copy of one uniform (in practice, the timeline light).
//!
//! Writing a material asset (`Assets::get_mut`, `iter_mut`) marks it modified. Bevy then
//! prepares that material again and rebuilds its bind group. A light that follows the race
//! clock therefore re-prepared every material of the family each frame (F1183 measured
//! 14 ms per frame for the mapped ornaments alone on the 24-hour Le Mans event). With
//! [`Shared`], the clock writes one small buffer in place and the materials stay unchanged.
//!
//! `Shared<E>` wraps a material extension `E` and takes over the uniform binding
//! `E::SLOT`: the layout keeps the slot and its type, and the bind group binds the shared
//! buffer there instead of `E`'s own value. The shader needs no change. The buffer is
//! encoded with uniform (std140) layout, so any `ShaderType` works. A uniform buffer binds
//! on every device, so there is no fallback path.

use std::ops::{Deref, DerefMut};

use std::num::NonZeroU32;

use bevy::{
    asset::RenderAssetUsages,
    ecs::system::{SystemParamItem, lifetimeless::SRes},
    mesh::MeshVertexBufferLayoutRef,
    pbr::{MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline},
    prelude::*,
    render::{
        render_asset::RenderAssets,
        render_resource::{
            AsBindGroup, AsBindGroupError, BindGroupLayout, BindGroupLayoutEntry, BindingType,
            BindlessDescriptor, BindlessIndex, BindlessResourceType, BindlessSlabResourceLimit,
            BufferBindingType, BufferUsages, OwnedBindingResource, RenderPipelineDescriptor,
            ShaderType, SpecializedMeshPipelineError, UnpreparedBindGroup,
            encase::{UniformBuffer, internal::WriteInto},
        },
        renderer::RenderDevice,
        storage::{GpuShaderBuffer, ShaderBuffer},
    },
    shader::ShaderRef,
};

use crate::material_slabs::Switch;

/// A material extension with one uniform that a whole family of materials shares.
pub(crate) trait SharedSlot {
    /// Binding of the shared uniform in the extension's bind group.
    const SLOT: u32;

    /// Extensions may omit a tail of optional bindings on smaller devices.
    /// Both the layout and the actual bind group must make the same choice.
    fn last_binding(_device: &RenderDevice) -> u32 {
        u32::MAX
    }

    /// Bindless opt-in. `E` then declares its uniform as
    /// `#[data(SLOT, .., binding_array(B))]`; the wrapper turns that per-material
    /// copy into `binding_array<..>` at `B`, where every material of the family
    /// indexes the one shared buffer.
    fn slabs() -> Option<&'static Switch> {
        None
    }
}

/// `E` opted in and shares slabs on this device.
fn shares_slabs<E: AsBindGroup + SharedSlot>(device: &RenderDevice) -> bool {
    E::slabs().is_some_and(|switch| switch.supported::<E>(device))
}

/// Material extension `E` with its uniform at `E::SLOT` taken from `buffer`.
#[derive(Asset, TypePath, Clone)]
pub(crate) struct Shared<E: SharedSlot + TypePath + Send + Sync + 'static> {
    pub(crate) inner: E,
    pub(crate) buffer: Handle<ShaderBuffer>,
}

impl<E: SharedSlot + TypePath + Send + Sync> Shared<E> {
    pub(crate) fn new(inner: E, buffer: Handle<ShaderBuffer>) -> Self {
        Self { inner, buffer }
    }
}

impl<E: SharedSlot + TypePath + Send + Sync> Deref for Shared<E> {
    type Target = E;
    fn deref(&self) -> &E {
        &self.inner
    }
}

impl<E: SharedSlot + TypePath + Send + Sync> DerefMut for Shared<E> {
    fn deref_mut(&mut self) -> &mut E {
        &mut self.inner
    }
}

/// Uniform-layout bytes of `value`, the form the shader reads.
pub(crate) fn uniform_bytes<T: ShaderType + WriteInto>(value: &T) -> Vec<u8> {
    let mut buffer = UniformBuffer::new(Vec::with_capacity(value.size().get() as usize));
    buffer.write(value).expect("uniform encoding into a growable Vec");
    buffer.into_inner()
}

/// A shared uniform buffer asset holding `value`.
pub(crate) fn buffer<T: ShaderType + WriteInto>(value: &T) -> ShaderBuffer {
    let mut buffer = ShaderBuffer::new(&uniform_bytes(value), RenderAssetUsages::default());
    buffer.buffer_description.usage = BufferUsages::UNIFORM | BufferUsages::STORAGE | BufferUsages::COPY_DST;
    buffer
}

/// Writes `value` into the shared buffer when it differs from the current contents.
/// Returns whether it wrote. The GPU buffer is updated in place (same size and usage), so
/// no bind group changes.
pub(crate) fn set<T: ShaderType + WriteInto>(
    buffers: &mut Assets<ShaderBuffer>,
    handle: &Handle<ShaderBuffer>,
    value: &T,
) -> bool {
    let bytes = uniform_bytes(value);
    if buffers.get(handle).and_then(|b| b.data.as_deref()) == Some(bytes.as_slice()) {
        return false;
    }
    let Some(mut buffer) = buffers.get_mut(handle) else {
        return false;
    };
    buffer.data = Some(bytes);
    true
}

impl<E> AsBindGroup for Shared<E>
where
    E: AsBindGroup + SharedSlot + TypePath + Send + Sync,
{
    type Data = E::Data;
    type Param = (E::Param, SRes<RenderAssets<GpuShaderBuffer>>);

    fn label() -> &'static str {
        E::label()
    }

    fn bindless_slot_count() -> Option<BindlessSlabResourceLimit> {
        E::slabs().and_then(|_| E::bindless_slot_count())
    }

    fn bindless_supported(device: &RenderDevice) -> bool {
        shares_slabs::<E>(device)
    }

    fn bindless_descriptor() -> Option<BindlessDescriptor> {
        E::slabs()?;
        let mut descriptor = E::bindless_descriptor()?;
        let slot = &mut descriptor.resources.to_mut()[E::SLOT as usize];
        debug_assert_eq!(*slot, BindlessResourceType::DataBuffer);
        *slot = BindlessResourceType::Buffer;
        Some(descriptor)
    }

    fn bind_group_data(&self) -> Self::Data {
        self.inner.bind_group_data()
    }

    fn unprepared_bind_group(
        &self,
        layout: &BindGroupLayout,
        device: &RenderDevice,
        (param, buffers): &mut SystemParamItem<'_, '_, Self::Param>,
        force_no_bindless: bool,
    ) -> Result<UnpreparedBindGroup, AsBindGroupError> {
        let bindless = !force_no_bindless && shares_slabs::<E>(device);
        let mut group = self.inner.unprepared_bind_group(layout, device, param, !bindless)?;
        let shared = buffers.get(&self.buffer).ok_or(AsBindGroupError::RetryNextUpdate)?;
        let resource = OwnedBindingResource::Buffer(shared.buffer.clone());
        let last = if bindless { u32::MAX } else { E::last_binding(device) };
        group.bindings.0.retain(|(binding, _)| *binding != E::SLOT && *binding <= last);
        group.bindings.0.push((E::SLOT, resource));
        Ok(group)
    }

    fn bind_group_layout_entries(
        device: &RenderDevice,
        force_no_bindless: bool,
    ) -> Vec<BindGroupLayoutEntry> {
        if !force_no_bindless && shares_slabs::<E>(device) {
            let mut entries = E::bind_group_layout_entries(device, false);
            share_slab_buffer::<E>(&mut entries);
            return entries;
        }
        let mut entries = E::bind_group_layout_entries(device, true);
        let last = E::last_binding(device);
        if last != u32::MAX {
            entries.retain(|entry| entry.binding <= last);
        }
        debug_assert!(entries.iter().any(is_uniform_slot::<E>), "{} has no uniform at {}", E::label(), E::SLOT);
        entries
    }
}

/// Makes the layout entry of `E`'s data array an array of buffers.
fn share_slab_buffer<E: AsBindGroup + SharedSlot>(entries: &mut [BindGroupLayoutEntry]) {
    let array = E::bindless_descriptor().and_then(|descriptor| {
        let mut buffers = descriptor.buffers.iter();
        buffers.find(|buffer| buffer.bindless_index == BindlessIndex(E::SLOT)).map(|buffer| *buffer.binding_number)
    });
    let limit = E::bindless_slot_count().and_then(|limit| NonZeroU32::new(limit.resolve()));
    let entry = entries.iter_mut().find(|entry| Some(entry.binding) == array);
    debug_assert!(entry.is_some() && limit.is_some(), "{} has no slab data at {}", E::label(), E::SLOT);
    if let Some(entry) = entry {
        entry.count = limit;
    }
}

fn is_uniform_slot<E: SharedSlot>(entry: &BindGroupLayoutEntry) -> bool {
    entry.binding == E::SLOT
        && matches!(
            entry.ty,
            BindingType::Buffer { ty: BufferBindingType::Uniform, has_dynamic_offset: false, .. }
        )
}

impl<E> MaterialExtension for Shared<E>
where
    E: MaterialExtension + SharedSlot + TypePath + Send + Sync,
{
    fn vertex_shader() -> ShaderRef {
        E::vertex_shader()
    }
    fn fragment_shader() -> ShaderRef {
        E::fragment_shader()
    }
    fn alpha_mode() -> Option<AlphaMode> {
        E::alpha_mode()
    }
    fn enable_prepass() -> bool {
        E::enable_prepass()
    }
    fn enable_shadows() -> bool {
        E::enable_shadows()
    }
    fn prepass_vertex_shader() -> ShaderRef {
        E::prepass_vertex_shader()
    }
    fn prepass_fragment_shader() -> ShaderRef {
        E::prepass_fragment_shader()
    }
    fn deferred_vertex_shader() -> ShaderRef {
        E::deferred_vertex_shader()
    }
    fn deferred_fragment_shader() -> ShaderRef {
        E::deferred_fragment_shader()
    }
    fn specialize(
        pipeline: &MaterialExtensionPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        layout: &MeshVertexBufferLayoutRef,
        key: MaterialExtensionKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        E::specialize(
            pipeline,
            descriptor,
            layout,
            MaterialExtensionKey { mesh_key: key.mesh_key, bind_group_data: key.bind_group_data },
        )
    }
}

#[cfg(test)]
mod tests {
    use bevy::{
        asset::Handle,
        math::{Vec3, Vec4},
        prelude::Assets,
        render::{
            render_resource::{BufferUsages, ShaderType},
            storage::ShaderBuffer,
        },
    };

    use super::{buffer, set, uniform_bytes};

    #[derive(ShaderType, Clone, Copy, PartialEq)]
    struct Light {
        sun: Vec4,
        direction: Vec3,
        scale: f32,
    }

    #[test]
    fn set_writes_only_a_change() {
        let mut buffers: Assets<ShaderBuffer> = Assets::default();
        let first = Light { sun: Vec4::ONE, direction: Vec3::Y, scale: 0.5 };
        let handle: Handle<_> = buffers.add(buffer(&first));
        let stored = buffers.get(&handle).unwrap();
        assert_eq!(stored.data.as_deref(), Some(uniform_bytes(&first).as_slice()));
        assert_eq!(stored.buffer_description.usage, BufferUsages::UNIFORM | BufferUsages::STORAGE | BufferUsages::COPY_DST);
        assert!(!set(&mut buffers, &handle, &first));
        let second = Light { scale: 0.25, ..first };
        assert!(set(&mut buffers, &handle, &second));
        assert_eq!(buffers.get(&handle).unwrap().data.as_deref(), Some(uniform_bytes(&second).as_slice()));
    }
}
