#import bevy_pbr::forward_io::VertexOutput
#ifdef BINDLESS
#import bevy_pbr::mesh_bindings::mesh
#import bevy_render::bindless::{bindless_samplers_filtering, bindless_textures_2d}
#endif

struct Light {
    sun: vec4f,
    back: vec4f,
    ambient: vec4f,
    direction: vec4f,
}

#ifdef BINDLESS
// One index per binding of WriterBindings (road_planar.rs).
struct PlanarIndices {
    colour: u32,
    colour_sampler: u32,
    ao: u32,
    ao_sampler: u32,
    emission: u32,
    emission_sampler: u32,
    light: u32,
    terms: u32,
}
@group(#{MATERIAL_BIND_GROUP}) @binding(0) var<storage> planar_indices: array<PlanarIndices>;
// Every writer indexes the same shared buffer.
@group(#{MATERIAL_BIND_GROUP}) @binding(10) var<storage> planar_light: binding_array<Light>;
@group(#{MATERIAL_BIND_GROUP}) @binding(11) var<storage> planar_terms: array<vec4f>;
#else
@group(#{MATERIAL_BIND_GROUP}) @binding(0) var colour_map: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(1) var colour_sampler: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(2) var ao_map: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(3) var ao_sampler: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(4) var emission_map: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(5) var emission_sampler: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(6) var<uniform> light: Light;
@group(#{MATERIAL_BIND_GROUP}) @binding(7) var<uniform> terms: vec4f;
#endif

@fragment
fn fragment(input: VertexOutput) -> @location(0) vec4f {
#ifdef BINDLESS
    let slots = planar_indices[mesh[input.instance_index].material_and_lightmap_bind_group_slot & 0xffffu];
    let light = planar_light[slots.light];
    let terms = planar_terms[slots.terms];
    let colour = textureSample(bindless_textures_2d[slots.colour],
        bindless_samplers_filtering[slots.colour_sampler], input.uv);
    let emission = textureSample(bindless_textures_2d[slots.emission],
        bindless_samplers_filtering[slots.emission_sampler], input.uv).rgb;
#else
    let colour = textureSample(colour_map, colour_sampler, input.uv);
    let emission = textureSample(emission_map, emission_sampler, input.uv).rgb;
#endif
    var occlusion = 1.0;
#ifdef GRID_PLANAR_AO
#ifdef BINDLESS
    let ao = textureSample(bindless_textures_2d[slots.ao],
        bindless_samplers_filtering[slots.ao_sampler], input.uv_b).g;
#else
    let ao = textureSample(ao_map, ao_sampler, input.uv_b).g;
#endif
    occlusion = mix(1.0, ao, light.sun.w);
#endif
    let cosine = dot(input.world_normal, light.direction.xyz);
    let sun = light.sun.rgb * saturate(cosine);
    let fill = light.back.rgb * (0.5 * (1.0 - cosine)) + light.ambient.rgb;
    let rgb = colour.rgb * (sun + fill * mix(1.0, light.ambient.w, terms.y)) * occlusion
        + emission * terms.z;
    if floor(colour.a * 255.0 + 0.5) <= terms.x {
        discard;
    }
    return vec4f(saturate(rgb), colour.a);
}
