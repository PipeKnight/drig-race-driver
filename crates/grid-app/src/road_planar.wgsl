#import bevy_pbr::forward_io::VertexOutput

struct Light {
    sun: vec4f,
    back: vec4f,
    ambient: vec4f,
    direction: vec4f,
}

@group(#{MATERIAL_BIND_GROUP}) @binding(0) var colour_map: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(1) var colour_sampler: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(2) var ao_map: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(3) var ao_sampler: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(4) var emission_map: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(5) var emission_sampler: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(6) var<uniform> light: Light;
@group(#{MATERIAL_BIND_GROUP}) @binding(7) var<uniform> terms: vec4f;

@fragment
fn fragment(input: VertexOutput) -> @location(0) vec4f {
    let colour = textureSample(colour_map, colour_sampler, input.uv);
    let emission = textureSample(emission_map, emission_sampler, input.uv).rgb;
    var occlusion = 1.0;
#ifdef GRID_PLANAR_AO
    let ao = textureSample(ao_map, ao_sampler, input.uv_b).g;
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
