//! G496. Exercise the slab allocator with two independent scalar storage
//! bindings over time. Even an adapter without binding arrays can run this.
use bevy::{
    app::{App, PluginsState},
    pbr::{FallbackBindlessResources, MaterialBindGroupAllocator},
    render::{RenderApp, render_resource::*, renderer::RenderDevice, texture::FallbackImage},
};

mod common;

#[test]
#[ignore = "requires a GPU with fragment storage buffers"]
fn a_shared_buffer_outlives_each_material_and_never_aliases_another_buffer() {
    let mut app = App::new();
    app.add_plugins(common::headless_plugins());
    while app.plugins_state() == PluginsState::Adding {
        bevy::tasks::tick_global_task_pools_on_main_thread();
    }
    app.finish();
    app.cleanup();
    app.update();
    let world = app.sub_app(RenderApp).world();
    let device = world.resource::<RenderDevice>();
    if device.limits().max_storage_buffers_per_shader_stage < 2 {
        return;
    }
    let entry = |binding| BindGroupLayoutEntry {
        binding,
        visibility: ShaderStages::FRAGMENT,
        ty: BindingType::Buffer {
            ty: BufferBindingType::Storage { read_only: true },
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    };
    let layout = BindGroupLayoutDescriptor::new("shared test", &[entry(0), entry(1)]);
    let descriptor = BindlessDescriptor {
        resources: vec![BindlessResourceType::SharedBuffer].into(),
        buffers: vec![BindlessBufferDescriptor {
            binding_number: BindingNumber(1),
            bindless_index: BindlessIndex(0),
            size: Some(16),
        }]
        .into(),
        index_tables: vec![BindlessIndexTableDescriptor {
            binding_number: BindingNumber(0),
            indices: BindlessIndex(0)..BindlessIndex(1),
        }]
        .into(),
    };
    let mut groups = MaterialBindGroupAllocator::new(
        device,
        "shared test",
        Some(descriptor),
        layout.clone(),
        Some(BindlessSlabResourceLimit::Auto),
    );
    let create = || {
        device.create_buffer(&BufferDescriptor {
            label: None,
            size: 16,
            usage: BufferUsages::STORAGE,
            mapped_at_creation: false,
        })
    };
    let allocate = |groups: &mut MaterialBindGroupAllocator, buffer: &Buffer| {
        let bindings = BindingResources(vec![(0, OwnedBindingResource::Buffer(buffer.clone()))]);
        groups.allocate_unprepared(UnpreparedBindGroup { bindings }, &layout)
    };
    let prepare = |groups: &mut MaterialBindGroupAllocator| {
        groups.prepare_bind_groups(
            device,
            world.resource::<PipelineCache>(),
            world.resource::<FallbackBindlessResources>(),
            world.resource::<FallbackImage>(),
        );
    };
    let first = create();
    let second = create();
    let a = allocate(&mut groups, &first);
    let b = allocate(&mut groups, &first);
    assert_eq!(a.group, b.group);
    assert_ne!(a.slot.0, b.slot.0);
    prepare(&mut groups);
    groups.free(a);
    let c = allocate(&mut groups, &second);
    assert_ne!(b.group, c.group);
    prepare(&mut groups);
    groups.free(b);
    let d = allocate(&mut groups, &create());
    assert_eq!(d.group, a.group);
    prepare(&mut groups);
    groups.free(c);
    groups.free(d);
}
