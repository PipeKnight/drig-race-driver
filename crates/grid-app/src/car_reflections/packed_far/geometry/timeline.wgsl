#import bevy_pbr::forward_io::VertexOutput

struct FrameLight {
    direction: vec4f,
    sun: vec4f,
    back: vec4f,
    ambient: vec4f,
}

@group(#{MATERIAL_BIND_GROUP}) @binding(0) var diffuse_map: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(1) var diffuse_sampler: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(2) var auxiliary_map: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(3) var auxiliary_sampler: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(4) var<uniform> material_light: FrameLight;
@group(#{MATERIAL_BIND_GROUP}) @binding(5) var<uniform> power: f32;
#ifdef GRID_PACKED_SHARED_LIGHT
// timeline.rs FRAME_LIGHT: the same light for every material, written once.
@group(#{MATERIAL_BIND_GROUP}) @binding(6) var<storage, read> frame_light: FrameLight;
#endif

fn current_light() -> FrameLight {
#ifdef GRID_PACKED_SHARED_LIGHT
    return frame_light;
#else
    return material_light;
#endif
}

@fragment
fn fragment(input: VertexOutput) -> @location(0) vec4f {
    let light = current_light();
    let diffuse = textureSample(diffuse_map, diffuse_sampler, input.uv);
    let angle = dot(input.world_normal, light.direction.xyz);
    let direct = light.sun.rgb * saturate(angle);
    let fill = light.back.rgb * (0.5 * (1.0 - angle)) + light.ambient.rgb;
#ifdef GRID_PACKED_TIMELINE_AO
    let ao = textureSample(auxiliary_map, auxiliary_sampler, input.uv_b).g;
    let rgb = diffuse.rgb * (direct + fill) * mix(1.0, ao, light.sun.w);
#else
    let emission = textureSample(auxiliary_map, auxiliary_sampler, input.uv).rgb;
    // Zero EmissiveTime removes only the addend. These materials still write
    // their lit diffuse and original alpha during the day.
    let rgb = diffuse.rgb * (direct + light.ambient.w * fill)
        + emission * (power * light.back.w * (1.0 / 3.0));
#endif
    if floor(diffuse.a * 255.0 + 0.5) <= 63.0 {
        discard;
    }
    return vec4f(rgb, diffuse.a);
}
