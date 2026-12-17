#import bevy_pbr::forward_io::VertexOutput
#import bevy_render::color_operations::{linear_to_srgb, srgb_to_linear}
#import grid::cockpit_ownership::test_shell

struct Light {
    sun: vec4f,
    back: vec4f,
    ambient: vec4f,
    sun_direction: vec4f,
    specular: vec4f,
    specular_direction: vec4f,
}

@group(#{MATERIAL_BIND_GROUP}) @binding(101) var<uniform> light: Light;
@group(#{MATERIAL_BIND_GROUP}) @binding(102) var cabin: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(103) var cabin_sampler: sampler;

@fragment
fn fragment(
    in: VertexOutput,
#ifdef GRID_COCKPIT_MSAA
    @builtin(sample_index) sample: u32,
#endif
) -> @location(0) vec4f {
#ifndef GRID_COCKPIT_MSAA
    let sample = 0u;
#endif
    // Only authored trim addresses this atlas. Body UVs address the exterior,
    // so use the vehicle's coarse Cabin colour on their reverse faces.
#ifdef GRID_LINING_CABIN_UV
    let dx = dpdx(in.uv);
    let dy = dpdy(in.uv);
#endif
    test_shell(in.position, in.instance_index, sample);
#ifdef GRID_LINING_CABIN_UV
    let texel = textureSampleGrad(cabin, cabin_sampler, in.uv, dx, dy);
#else
    let level = f32(textureNumLevels(cabin) - 1u);
    let texel = textureSampleLevel(cabin, cabin_sampler, vec2f(0.5), level);
#endif
    let albedo = linear_to_srgb(texel.rgb);
    let cosine = dot(-in.world_normal, light.sun_direction.xyz);
    let fill = light.ambient.rgb + (0.5 * (1.0 - cosine)) * light.back.rgb;
    return vec4f(srgb_to_linear(saturate(albedo * fill)), 1.0);
}
