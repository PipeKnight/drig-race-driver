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
#ifdef GRID_PACKED_EMISSIVE_WRITER
@group(#{MATERIAL_BIND_GROUP}) @binding(7) var emission_map: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(8) var emission_sampler: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(9) var<uniform> emission_controls: vec4f;
#endif

@fragment
fn fragment(input: VertexOutput, @builtin(front_facing) front: bool) -> @location(0) vec4f {
    let diffuse = textureSample(diffuse_map, diffuse_sampler, input.uv);
#ifdef GRID_PACKED_EMISSIVE_WRITER
    // Wire fences turn the normal of the side that the other groups cull.
    let side = select(1.0, -1.0, emission_controls.w == 2.0 && !front);
    let angle = dot(side * input.world_normal, light.direction.xyz);
    let direct = light.sun.rgb * saturate(angle);
    let fill = light.back.rgb * (0.5 * (1.0 - angle)) + light.ambient.rgb;
    var occlusion = 1.0;
#ifdef VERTEX_UVS_B
    let ao = textureSample(ao_map, ao_sampler, input.uv_b).g;
    occlusion = mix(1.0, ao, light.sun.w * emission_controls.y);
#endif
    let shaded = diffuse.rgb * (direct + fill * mix(1.0, light.ambient.w, emission_controls.z));
    let emitted = textureSample(emission_map, emission_sampler, input.uv).rgb;
    let rgb = shaded * occlusion + emitted * emission_controls.x;
#else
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
#endif
    if floor(diffuse.a * 255.0 + 0.5) <= 63.0 {
        discard;
    }
    // Both geometry writers preserve sampled diffuse alpha.
    return vec4f(select(rgb, writer_marker.rgb, writer_marker.a != 0.0), diffuse.a);
}
