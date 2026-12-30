#import bevy_pbr::{forward_io::Vertex, mesh_functions, view_transformations::position_world_to_clip}

struct SkyOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@group(#{MATERIAL_BIND_GROUP}) @binding(0) var sky_texture: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(1) var sky_sampler: sampler;

@group(#{MATERIAL_BIND_GROUP}) @binding(2) var<uniform> sky_tone: vec4<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(3) var sky_second: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(4) var sky_second_sampler: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(5) var<uniform> cube_radiance: vec2<f32>;

@vertex
fn vertex(input: Vertex) -> SkyOutput {
    let model = mesh_functions::get_world_from_local(input.instance_index);
    let world = mesh_functions::mesh_position_local_to_world(model, vec4(input.position, 1.0));
    var clip = position_world_to_clip(world.xyz);
    // Reversed-Z background: retain projected direction, never cover opaque track depth.
    clip.z = 0.0;
    return SkyOutput(clip, input.uv);
}

@fragment
fn fragment(input: SkyOutput) -> @location(0) vec4<f32> {
    // nightsky_main.psh: lerp(TFirstMap, TSecondMap, timeOfDay.z) * scale; sky.fx
    // binds one map to both with blend 0.
    let first = textureSample(sky_texture, sky_sampler, input.uv).rgb;
    let second = textureSample(sky_second, sky_second_sampler, input.uv).rgb;
    let colour = mix(first, second, sky_tone.z);
    var toned = pow(max(colour * sky_tone.x, vec3(0.0)), vec3(sky_tone.y));
#ifdef GRID_PACKED_VEHICLE_FAR_SKY
    // Apply HDRRange to the encoded source sky curve and store the reciprocal peak in A.
    let code = toned * cube_radiance.x;
    return vec4(code, 1.0) / max(1.0, max(code.r, max(code.g, code.b)));
#else
    if cube_radiance.x > 0.0 {
        toned *= cube_radiance.x;
        if cube_radiance.y > 0.5 {
            let peak = max(toned.r, max(toned.g, toned.b));
            toned /= max(1.0, peak);
        }
    } else if cube_radiance.y > 0.5 {
        // The original's scene target ends at one. The tone curve makes most
        // of a day sky brighter, and what is blended over it (light shafts,
        // smoke, glass) would not show against 1.8.
        toned = min(toned, vec3(1.0));
    }
    if sky_tone.w > 0.5 {
        // The saved curve operates on encoded DDS samples.
        let linear = select(pow((toned + 0.055) / 1.055, vec3(2.4)),
            toned / 12.92, toned <= vec3(0.04045));
        return vec4(linear, 1.0);
    }
    return vec4(toned, 1.0);
#endif
}
