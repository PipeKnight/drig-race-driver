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

/// An extended material has an index table for its base and one for its
/// extension. Freeing it must give back what both of them name. Before
/// upstream's fix (bevy PR 25848) the base's entries stayed taken forever, so
/// every change of a pane or lamp material grew the slab.
#[test]
#[ignore = "requires a GPU with fragment storage buffers"]
fn freeing_a_material_with_two_index_tables_gives_back_the_resources_of_both() {
    let mut app = App::new();
    app.add_plugins(common::headless_plugins());
    while app.plugins_state() == PluginsState::Adding {
        bevy::tasks::tick_global_task_pools_on_main_thread();
    }
    app.finish();
    app.cleanup();
    let device = app.sub_app(RenderApp).world().resource::<RenderDevice>();
    let table = |binding, start| BindlessIndexTableDescriptor {
        binding_number: BindingNumber(binding),
        indices: BindlessIndex(start)..BindlessIndex(start + 1),
    };
    let shared = |binding, index| BindlessBufferDescriptor {
        binding_number: BindingNumber(binding),
        bindless_index: BindlessIndex(index),
        size: Some(16),
    };
    // Indices 0 and 3 are in use, 1 and 2 are the gap between the two halves.
    let descriptor = BindlessDescriptor {
        resources: vec![
            BindlessResourceType::SharedBuffer,
            BindlessResourceType::None,
            BindlessResourceType::None,
            BindlessResourceType::SharedBuffer,
        ]
        .into(),
        buffers: vec![shared(2, 0), shared(3, 3)].into(),
        index_tables: vec![table(0, 0), table(1, 3)].into(),
    };
    let layout = BindGroupLayoutDescriptor::new("two tables test", &[]);
    let mut groups = MaterialBindGroupAllocator::new(
        device,
        "two tables test",
        Some(descriptor),
        layout.clone(),
        Some(BindlessSlabResourceLimit::Auto),
    );
    let mut allocate = |previous: Option<_>| {
        if let Some(previous) = previous {
            groups.free(previous);
        }
        let bindings = [0, 3].map(|index| {
            let buffer = device.create_buffer(&BufferDescriptor {
                label: None,
                size: 16,
                usage: BufferUsages::STORAGE,
                mapped_at_creation: false,
            });
            (index, OwnedBindingResource::Buffer(buffer))
        });
        groups.allocate_unprepared(
            UnpreparedBindGroup {
                bindings: BindingResources(bindings.into()),
            },
            &layout,
        )
    };
    // A slab holds one shared buffer per index, so a new pair fits into the
    // first slab only when both buffers of the freed material are gone.
    let first = allocate(None);
    let mut last = first;
    for _ in 0..3 {
        last = allocate(Some(last));
        assert_eq!((last.group, last.slot.0), (first.group, first.slot.0));
    }
}
