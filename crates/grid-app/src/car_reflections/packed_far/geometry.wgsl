#import bevy_pbr::forward_io::VertexOutput

struct Light {
    sun: vec4f,
    direction: vec4f,
    ambient: vec4f,
    back: vec4f,
}

@group(#{MATERIAL_BIND_GROUP}) @binding(0) var diffuse_map: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(1) var diffuse_sampler: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(2) var ao_map: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(3) var ao_sampler: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(4) var<uniform> light: Light;
@group(#{MATERIAL_BIND_GROUP}) @binding(5) var<uniform> writer_marker: vec4f;
@group(#{MATERIAL_BIND_GROUP}) @binding(6) var<uniform> ambient_addend: vec4f;

@fragment
fn fragment(input: VertexOutput) -> @location(0) vec4f {
    let diffuse = textureSample(diffuse_map, diffuse_sampler, input.uv);
    var rgb = diffuse.rgb + ambient_addend.rgb;
#ifdef VERTEX_UVS_B
    if ambient_addend.w == 0.0 {
        let ao = textureSample(ao_map, ao_sampler, input.uv_b).g;
        let angle = dot(input.world_normal, light.direction.xyz);
        let irradiance = light.sun.rgb * saturate(angle)
            + light.back.rgb * (0.5 * (1.0 - angle)) + light.ambient.rgb;
        rgb = diffuse.rgb * irradiance * mix(1.0, ao, light.sun.w);
    }
#endif
    if floor(diffuse.a * 255.0 + 0.5) <= 63.0 {
        discard;
    }
    // Both geometry writers preserve sampled diffuse alpha.
    return vec4f(select(rgb, writer_marker.rgb, writer_marker.a != 0.0), diffuse.a);
}
