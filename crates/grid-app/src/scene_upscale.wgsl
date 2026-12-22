// Spatial upscaler for the scaled 3D image (render_scale.rs, `GRID_UPSCALER`).
//
// DRIG_UPSCALE_GSR: WGSL port of Snapdragon Game Super Resolution 1
//   (sgsr1_shader_mobile.frag, RGBA mode, snapshot d926f07).
//   Copyright (c) 2025, Qualcomm Innovation Center, Inc. All rights reserved.
//   SPDX-License-Identifier: BSD-3-Clause (LICENSES/snapdragon-gsr-BSD-3-Clause.txt)
//
// Changes: the scene image is sRGB, so the texture unit returns linear light, while the
// filter wants display-encoded values. `enc*` / `dec3` (a square root and a square) stand in for
// the sRGB curve. No GPU-specific extension: only textureGather, on any WebGPU-class GPU.
#import bevy_ui::ui_vertex_output::UiVertexOutput

@group(1) @binding(0) var scene: texture_2d<f32>;
@group(1) @binding(1) var scene_sampler: sampler;

fn enc3(c: vec3f) -> vec3f { return sqrt(max(c, vec3f(0.0))); }
fn enc4(c: vec4f) -> vec4f { return sqrt(max(c, vec4f(0.0))); }
fn dec3(c: vec3f) -> vec3f { return c * c; }

#ifdef DRIG_UPSCALE_GSR
const EDGE_THRESHOLD: f32 = 8.0 / 255.0;
const EDGE_SHARPNESS: f32 = 2.0;
const MAX_DELTA: f32 = 23.0 / 255.0;

fn green(coord: vec2f) -> vec4f { return enc4(textureGather(1, scene, scene_sampler, coord)); }

fn tap(d: vec2f, c: f32, spread: f32) -> vec2f {
    let x = dot(d, d) * 0.55 + clamp(abs(c) * spread, 0.0, 1.0);
    let a = x - 4.0;
    let b = x * a - a;
    let w = b * a * a;
    return vec2f(w, w * c);
}

fn upscaled(uv: vec2f) -> vec3f {
    let size = vec2f(textureDimensions(scene));
    let texel = 1.0 / size;
    let colour = enc3(textureSampleLevel(scene, scene_sampler, uv, 0.0).rgb);
    let at = uv * size + vec2f(-0.5, 0.5);
    let whole = floor(at);
    var coord = whole * texel;
    let p = at - whole;
    var left = green(coord);
    let vote = abs(left.z - left.y) + abs(colour.g - left.y) + abs(colour.g - left.z);
    if vote <= EDGE_THRESHOLD {
        return colour;
    }
    coord.x += texel.x;
    var right = green(coord + vec2f(texel.x, 0.0));
    var up_down = vec4f(green(coord - vec2f(0.0, texel.y)).wz, green(coord + vec2f(0.0, texel.y)).yx);
    let mean = (left.y + left.z + right.x + right.w) * 0.25;
    left -= mean;
    right -= mean;
    up_down -= mean;
    let spread = 2.181818 / max(dot(abs(left) + abs(right) + abs(up_down), vec4f(1.0)), 1e-4);
    var sum = tap(p + vec2f(0.0, 1.0), up_down.x, spread);
    sum += tap(p + vec2f(-1.0, 1.0), up_down.y, spread);
    sum += tap(p + vec2f(-1.0, -2.0), up_down.z, spread);
    sum += tap(p + vec2f(0.0, -2.0), up_down.w, spread);
    sum += tap(p + vec2f(1.0, -1.0), left.x, spread);
    sum += tap(p + vec2f(0.0, -1.0), left.y, spread);
    sum += tap(p, left.z, spread);
    sum += tap(p + vec2f(1.0, 0.0), left.w, spread);
    sum += tap(p + vec2f(-1.0, -1.0), right.x, spread);
    sum += tap(p + vec2f(-2.0, -1.0), right.y, spread);
    sum += tap(p + vec2f(-2.0, 0.0), right.z, spread);
    sum += tap(p + vec2f(-1.0, 0.0), right.w, spread);
    let hi = max(max(left.y, left.z), max(right.x, right.w));
    let lo = min(min(left.y, left.z), min(right.x, right.w));
    let wanted = clamp(EDGE_SHARPNESS * sum.y / sum.x, lo, hi);
    let delta = clamp(wanted - (colour.g - mean), -MAX_DELTA, MAX_DELTA);
    return clamp(colour + delta, vec3f(0.0), vec3f(1.0));
}
#endif

@fragment
fn fragment(in: UiVertexOutput) -> @location(0) vec4<f32> {
    return vec4f(dec3(upscaled(in.uv)), 1.0);
}
