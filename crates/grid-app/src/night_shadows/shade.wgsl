// The cars' shadows under lamps whose light is painted into the track's
// textures: they darken the mask of the ground under the cars (screen_ao.wgsl),
// which road, infield and markings read. The depth texel and the
// reconstruction centre are that mask's.
struct View {
    world_from_clip: mat4x4f,
    depth_origin: vec2u,
    scene_extent: vec2u,
    mask_extent: vec2u,
}
struct Lamp {
    row_x: vec4f,
    row_y: vec4f,
    row_z: vec4f,
    // Centre and half size of the tile in x/z, y/z.
    crop: vec4f,
    // Tile, strength, range.
    controls: vec4f,
    // The light that comes from no lamp, how fast a lamp's light falls, the
    // step from light to the mask's display codes, the darkest mask.
    look: vec4f,
}
#ifdef MULTISAMPLED
@group(0) @binding(0) var scene_depth: texture_depth_multisampled_2d;
#else
@group(0) @binding(0) var scene_depth: texture_depth_2d;
#endif
@group(0) @binding(1) var atlas: texture_2d<f32>;
@group(0) @binding(2) var<uniform> view: View;
@group(0) @binding(3) var<uniform> lamps: array<Lamp, 16>;
@group(0) @binding(4) var soft_atlas: texture_2d<f32>;
@group(0) @binding(5) var soft_sampler: sampler;

GRID_SHADOW_COMMON
@fragment
fn shade(@builtin(position) fragment: vec4f) -> @location(0) vec4f {
    let uv = fragment.xy / vec2f(view.mask_extent);
    let offset_texel = vec2u(uv * vec2f(view.scene_extent) + 0.5);
    let coord = view.depth_origin + min(offset_texel, view.scene_extent - 1u);
    let depth = textureLoad(scene_depth, vec2i(coord), 0);
    if depth == 0.0 {
        return vec4f(1.0);
    }
    let position = view.world_from_clip * vec4f(uv * vec2f(2.0, -2.0) + vec2f(-1.0, 1.0), depth, 1.0);
    let world = vec4f(position.xyz / position.w, 1.0);
    // A lamp's shadow takes only that lamp's own part of the light, however
    // many stand around.
    var all = max(lamps[0].look.x, 0.01);
    var taken = 0.0;
    for (var i = 0u; i < 16u; i += 1u) {
        let lamp = lamps[i];
        if lamp.controls.y == 0.0 {
            break;
        }
        let q = vec3f(dot(lamp.row_x, world), dot(lamp.row_y, world), dot(lamp.row_z, world));
        let away = length(q);
        // 1 right under the lamp, gone at its reach.
        let light = lamp.controls.y * saturate(2.0 - 2.0 * away / lamp.controls.z)
            * pow(saturate(q.z / away), lamp.look.y);
        if light <= 0.0 || q.z <= GRID_SHADOW_NEAR {
            continue;
        }
        all += light;
        taken += light * (1.0 - grid_shadow_lit(u32(lamp.controls.x), lamp.crop, q, 0.05, GRID_SHADOW_LAMP, 0, 0));
    }
    // The ground multiplies the mask into display codes, not into light.
    return vec4f(vec3f(mix(lamps[0].look.w, 1.0, pow(1.0 - taken / all, lamps[0].look.z))), 1.0);
}
