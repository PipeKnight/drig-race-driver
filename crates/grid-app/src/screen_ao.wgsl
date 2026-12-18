// Half-resolution receiver mask control. The depth texel and reconstruction
// centre follow the two distinct offsets in ambientOcclusion.cg.fp_volume.
struct View {
    world_from_clip: mat4x4f,
    depth_origin: vec2u,
    scene_extent: vec2u,
    mask_extent: vec2u,
}

struct Volume {
    u: vec4<f32>,
    v: vec4<f32>,
    height: vec4<f32>,
    controls: vec4<f32>,
    fade_ts: vec4<f32>,
    fade_bytes: vec4<u32>,
}
#ifdef MULTISAMPLED
@group(0) @binding(0) var scene_depth: texture_depth_multisampled_2d;
#else
@group(0) @binding(0) var scene_depth: texture_depth_2d;
#endif
@group(0) @binding(1) var ao_atlas: texture_2d_array<f32>;
@group(0) @binding(2) var ao_sampler: sampler;
@group(0) @binding(3) var<uniform> view: View;
@group(0) @binding(4) var<uniform> volumes: array<Volume, 20>;

fn vehicle_fade(uv: vec2<f32>, bytes: u32) -> f32 {
    if bytes == 0xffffffffu {
        return 1.0;
    }
    let outer = unpack4x8unorm(bytes);
    let p = clamp(uv * vec2f(2.0, 4.0) - 0.5, vec2f(0.0), vec2f(1.0, 3.0));
    return 1.0 + (mix(outer.x, outer.y, p.x) - 1.0) * saturate(1.0 - p.y)
               + (mix(outer.z, outer.w, p.x) - 1.0) * saturate(p.y - 2.0);
}

@fragment
fn screen_ao(@builtin(position) fragment: vec4f) -> @location(0) vec4f {
    let uv = fragment.xy / vec2f(view.mask_extent);
    let offset_texel = vec2u(uv * vec2f(view.scene_extent) + 0.5);
    let coord = view.depth_origin + min(offset_texel, view.scene_extent - 1u);
    let depth = textureLoad(scene_depth, vec2i(coord), 0);
    if depth == 0.0 {
        return vec4f(1.0);
    }

    let position = view.world_from_clip * vec4f(uv * vec2f(2.0, -2.0) + vec2f(-1.0, 1.0), depth, 1.0);
    let world = vec4f(position.xyz / position.w, 1.0);
    var occlusion = 1.0;
    for (var index = 0u; index < 20u; index += 1u) {
        let volume = volumes[index];
        if volume.controls.y == 0.0 {
            continue;
        }
        let local = vec3f(dot(volume.u, world), dot(volume.v, world), dot(volume.height, world));
        if any(local < vec3f(0.0)) || any(local > vec3f(1.0)) {
            continue;
        }
        let atlas = textureSampleLevel(ao_atlas, ao_sampler, local.xy, i32(volume.controls.x), 0.0).r;
        let fade = vehicle_fade(local.xy * volume.fade_ts.xy + volume.fade_ts.zw, volume.fade_bytes.x);
        let height = smoothstep(0.0, 1.0, abs(local.z * 2.0 - 1.0));
        let falloff = mix(pow(atlas, 1.0 + 5.0 * height), 1.0, height * height);
        let mask = mix(1.0, falloff, fade * volume.controls.y);
        // The native mask is multiplied and stored to UNORM8 after each
        // volume draw. Do the intermediate quantization in the same order.
        occlusion = round(occlusion * mask * 255.0) / 255.0;
    }
    return vec4f(vec3f(occlusion), 1.0);
}
