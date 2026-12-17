#define_import_path grid::cockpit_ownership

#import bevy_pbr::mesh_view_bindings::view

#ifdef BINDLESS
#import bevy_pbr::mesh_bindings::mesh
#import bevy_render::bindless::bindless_textures_2d

struct OpticsIndices {
    parameters: u32,
    cube: u32,
    cube_sampler: u32,
    packed: u32,
    packed_sampler: u32,
    normal: u32,
    normal_sampler: u32,
    packed_cube: u32,
    packed_cube_sampler: u32,
    packed_validity: u32,
    shared_light: u32,
    vehicle_display: u32,
    cockpit_ownership: u32,
    cabin_depth: u32,
}

@group(#{MATERIAL_BIND_GROUP}) @binding(100) var<storage> lamp_indices: array<OpticsIndices>;

fn mask_index(instance: u32) -> u32 {
    let slot = mesh[instance].material_and_lightmap_bind_group_slot & 0xffffu;
    return lamp_indices[slot].cockpit_ownership;
}
#else
@group(#{MATERIAL_BIND_GROUP}) @binding(62) var cabin_ownership: texture_2d<f32>;
#endif

// 0: unavailable, 1: uncovered fallback, 2: occupied by the opaque cockpit.
fn head_cam_ownership(pixel: vec2u, instance: u32, sample: u32) -> u32 {
    if (view.shader_flags & 1u) == 0u {
        return 0u;
    }
#ifdef BINDLESS
    let index = mask_index(instance);
    let extent = textureDimensions(bindless_textures_2d[index]);
#else
    let extent = textureDimensions(cabin_ownership);
#endif
    // DRIG: the active region starts at zero in the full-size ownership image.
    let active_size = vec2u(view.main_pass_viewport.zw);
    if any(extent <= vec2u(1)) || any(extent < active_size) || any(pixel >= active_size) {
        return 0u;
    }
#ifdef BINDLESS
    let code = u32(textureLoad(bindless_textures_2d[index], vec2i(pixel), 0).r);
#else
    let code = u32(textureLoad(cabin_ownership, vec2i(pixel), 0).r);
#endif
    if code == 0u {
        return 0u;
    }
#ifdef GRID_COCKPIT_LINING
#ifndef GRID_COCKPIT_MSAA
    // Without per-sample shading, leave the whole pixel to the interior
    // if any sample is covered. Single-sample masks use the same encoding.
    if code != 1u {
        return 2u;
    }
#endif
#endif
    return 1u + (((code - 1u) >> sample) & 1u);
}

fn test_shell(position: vec4f, instance: u32, sample: u32) {
    let owner = head_cam_ownership(vec2u(position.xy), instance, sample);
#ifdef GRID_COCKPIT_LINING
    let reject = owner != 1u;
#else
    let reject = owner == 2u;
#endif
    if reject {
        discard;
    }
}
