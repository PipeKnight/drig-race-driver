#import bevy_pbr::{
    forward_io::Vertex,
    mesh_bindings::mesh,
    mesh_functions::{get_world_from_local, mesh_position_local_to_world, mesh_normal_local_to_world},
    mesh_types::MESH_FLAGS_SHADOW_RECEIVER_BIT,
    mesh_view_bindings::{view, lights},
    mesh_view_types::DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT,
    shadows::fetch_directional_shadow,
    view_transformations::position_world_to_clip,
}
#import bevy_render::color_operations::srgb_to_linear
#ifdef GRID_SOURCE_NIGHT
#import grid::night_lights_vehicle::view_projected_rgb
#endif
#ifdef BINDLESS
#import bevy_render::bindless::{bindless_samplers_filtering, bindless_textures_2d}
#endif

struct Light {
    sun: vec4f,
    direction: vec4f,
    back: vec4f,
    ambient: vec4f,
    fog: vec4f,
}

struct ClothVertex {
    @builtin(position) position: vec4f,
    @location(0) world_position: vec4f,
    @location(1) world_normal: vec3f,
    @location(2) uv: vec2f,
    @location(3) fog: f32,
    @location(4) @interpolate(flat) flags: u32,
#ifdef BINDLESS
    @location(5) @interpolate(flat) slot: u32,
#endif
}

#ifdef BINDLESS
// One index per binding of SourceColour (colour.rs).
struct ClothIndices {
    light: u32,
    diffuse: u32,
    diffuse_sampler: u32,
}
@group(#{MATERIAL_BIND_GROUP}) @binding(120) var<storage> cloth_indices: array<ClothIndices>;
// Every cloth material indexes the same shared buffer.
@group(#{MATERIAL_BIND_GROUP}) @binding(121) var<storage> cloth_light: binding_array<Light>;
#else
@group(#{MATERIAL_BIND_GROUP}) @binding(100) var<uniform> light: Light;
@group(#{MATERIAL_BIND_GROUP}) @binding(101) var diffuse_map: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(102) var diffuse_sampler: sampler;
#endif

@vertex
fn vertex(input: Vertex) -> ClothVertex {
#ifdef BINDLESS
    let slot = mesh[input.instance_index].material_and_lightmap_bind_group_slot & 0xffffu;
    let light = cloth_light[cloth_indices[slot].light];
#endif
    let model = get_world_from_local(input.instance_index);
    let world = mesh_position_local_to_world(model, vec4f(input.position, 1.0));
    let range = distance(world.xyz, view.world_position);
    let fog = saturate((range - 30.0) * light.direction.w) * light.fog.w;
    // Both side meshes already carry their own UVs and signed normals.
    return ClothVertex(
        position_world_to_clip(world.xyz),
        world,
        mesh_normal_local_to_world(input.normal, input.instance_index),
        input.uv,
        fog,
        mesh[input.instance_index].flags,
#ifdef BINDLESS
        slot,
#endif
    );
}

@fragment
fn fragment(input: ClothVertex) -> @location(0) vec4f {
#ifdef BINDLESS
    let slots = cloth_indices[input.slot];
    let light = cloth_light[slots.light];
    let diffuse = textureSample(bindless_textures_2d[slots.diffuse],
        bindless_samplers_filtering[slots.diffuse_sampler], input.uv);
#else
    let diffuse = textureSample(diffuse_map, diffuse_sampler, input.uv);
#endif
    if diffuse.a <= 25.0 / 255.0 {
        discard;
    }
    let normal = normalize(input.world_normal);
    let sun_dot = dot(normal, light.direction.xyz);
    var visibility = 1.0;
    if lights.n_directional_lights > 0u
        && (input.flags & MESH_FLAGS_SHADOW_RECEIVER_BIT) != 0u
        && (lights.directional_lights[0].flags & DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT) != 0u {
        // Approximate the authored day mask (V, 0, 0, 0) with the directional
        // receiver until the contemporaneous screen-mask producer is qualified.
        let z = (view.view_from_world * input.world_position).z;
        visibility = fetch_directional_shadow(0u, input.world_position, normal, z, input.position.xy);
    }
    var mask = vec4f(visibility, 0.0, 0.0, 0.0);
#ifdef GRID_SOURCE_NIGHT
    mask = vec4f(visibility, view_projected_rgb(input.position.xy, input.world_position, normal));
#endif
    let direct = light.sun.rgb * saturate(sun_dot) * mix(1.0, mask.r, light.sun.w);
    let back = light.back.rgb * ((1.0 - sun_dot) * 0.5);
    let irradiance = direct + mask.gba + back + light.ambient.rgb;
    let encoded = mix(diffuse.rgb * irradiance, light.fog.rgb, input.fog);
    // RGB replaces the scene and separate alpha writes zero. The stock
    // masked prepass still reads the original material, not this colour pass.
    return vec4f(srgb_to_linear(saturate(encoded)), 0.0);
}
