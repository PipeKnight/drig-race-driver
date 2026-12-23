// Temporal upscaler (temporal_upscale.rs, row 464).
//
// WGSL port of Snapdragon Game Super Resolution 2, two passes, fragment
//   (sgsr2_convert.fs and sgsr2_upscale.fs, snapshot d926f07).
//   Copyright (c) 2024, Qualcomm Innovation Center, Inc. All rights reserved.
//   SPDX-License-Identifier: BSD-3-Clause (LICENSES/snapdragon-gsr-BSD-3-Clause.txt)
//
// Changes: reversed depth; motion is a step in uv, not in clip space; the four
// middle texels of the 4x4 block stand for the centre depth; the scene is
// linear here and the filter wants display-encoded values, so a square root
// and a square stand in for the curve; the old colour is limited in brightness
// and colour differences, not in red, green and blue; the colour kernel widens
// with speed; the history is read with a Catmull-Rom filter; cars take their
// motion from a box each.
struct CarBox {
    clip_from_box: mat4x4<f32>,
    box_from_clip: mat4x4<f32>,
    previous_from_clip: mat4x4<f32>,
    // Each wheel's centre in the car's frame and its radius, in metres.
    wheels: array<vec4<f32>, 4>,
    // How much of each wheel comes from this frame alone.
    spin: vec4<f32>,
}

struct Frame {
    previous_from_clip: mat4x4<f32>,
    // The car box: half its size, and the height of its centre.
    box_size: vec4<f32>,
    // x: 1 restarts the history.
    blend: vec4<f32>,
    // xy: where a texel's sample lies against its centre, negated, in
    // texels; z: tangent of half the horizontal view angle; w: the least
    // share of old colour kept outside the box while the camera stands still.
    jitter: vec4<f32>,
    boxes: array<CarBox, 16>,
}

@group(0) @binding(0) var<uniform> frame: Frame;
@group(0) @binding(1) var point_sampler: sampler;
#ifdef RESOLVE
@group(0) @binding(2) var linear_sampler: sampler;
@group(0) @binding(3) var colour: texture_2d<f32>;
@group(0) @binding(4) var motion: texture_2d<f32>;
@group(0) @binding(5) var history: texture_2d<f32>;
#else
@group(0) @binding(2) var depth: texture_depth_2d;
#endif

struct Varying {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

fn ndc_of(uv: vec2<f32>) -> vec2<f32> {
    return uv * vec2(2.0, -2.0) + vec2(-1.0, 1.0);
}

#ifndef RESOLVE
struct Nearest {
    depth: f32,
    clip: f32,
}

// The nearest depth of the 4x4 texels around a texel (reversed z: the
// greatest), so an edge moves with the thing in front, and how much of the
// neighbourhood lies far behind it.
fn nearest(uv: vec2<f32>) -> Nearest {
    let texel = 1.0 / vec2<f32>(textureDimensions(depth));
    let a = textureGather(depth, point_sampler, uv + texel * vec2(-0.5, -0.5));
    let b = textureGather(depth, point_sampler, uv + texel * vec2(1.5, -0.5));
    let c = textureGather(depth, point_sampler, uv + texel * vec2(-0.5, 1.5));
    let d = textureGather(depth, point_sampler, uv + texel * vec2(1.5, 1.5));
    let most = max(max(a, b), max(c, d));
    let least = min(min(a, b), min(c, d));
    let front = max(max(most.x, most.y), max(most.z, most.w));
    let back = min(min(least.x, least.y), min(least.z, least.w));
    let centre = max(max(a.y, b.x), max(c.z, d.w));
    var clip = 0.0;
    if centre > 1e-5 {
        let size = vec2<f32>(textureDimensions(depth));
        let apart = 1.37e-5 * frame.jitter.z * length(size) * centre;
        let corner = vec4(
            max(max(a.x, a.y), max(a.z, a.w)),
            max(max(b.x, b.y), max(b.z, b.w)),
            max(max(c.x, c.y), max(c.z, c.w)),
            max(max(d.x, d.y), max(d.z, d.w)),
        );
        clip = saturate(1.0 - 0.25 * dot(saturate(apart / (abs(centre - corner) + 1.19e-7)), vec4(1.0)));
    }
    return Nearest(front, clip);
}

fn moved(previous: mat4x4<f32>, uv: vec2<f32>, z: f32) -> vec2<f32> {
    let ndc = ndc_of(uv);
    let before = previous * vec4(ndc, z, 1.0);
    return (ndc - before.xy / before.w) * vec2(0.5, -0.5);
}

@fragment
fn convert(in: Varying) -> @location(0) vec4<f32> {
    let near = nearest(in.uv);
    return vec4(moved(frame.previous_from_clip, in.uv, near.depth), near.clip, 1.0);
}

struct BoxVarying {
    @builtin(position) position: vec4<f32>,
    @location(0) @interpolate(flat) car: u32,
}

// The 12 triangles of a cube from the vertex index, one instance per car.
@vertex
fn car_vertex(@builtin(vertex_index) vertex: u32, @builtin(instance_index) car: u32) -> BoxVarying {
    let face = vertex / 6u;
    let corner = vertex % 6u;
    let s = select(-1.0, 1.0, corner == 1u || corner == 2u || corner == 4u);
    let t = select(-1.0, 1.0, corner == 2u || corner == 4u || corner == 5u);
    let side = select(-1.0, 1.0, face >= 3u);
    var p = vec3(side, s * side, t);
    if face % 3u == 1u { p = vec3(t, side, s * side); }
    if face % 3u == 2u { p = vec3(s * side, t, side); }
    return BoxVarying(frame.boxes[car].clip_from_box * vec4(p, 1.0), car);
}

@fragment
fn car_motion(in: BoxVarying) -> @location(0) vec4<f32> {
    let uv = in.position.xy / vec2<f32>(textureDimensions(depth));
    let near = nearest(uv);
    let car = frame.boxes[in.car];
    let local = car.box_from_clip * vec4(ndc_of(uv), near.depth, 1.0);
    let inside = abs(local.xyz / local.w);
    if max(inside.x, max(inside.y, inside.z)) > 1.0 {
        discard;
    }
    let place = local.xyz / local.w * frame.box_size.xyz + vec3(0.0, frame.box_size.w, 0.0);
    // The motion target's w falls to 0 on a rolling wheel: no old colour fits
    // between its spokes.
    var body = 1.0;
    for (var k = 0; k < 4; k++) {
        let wheel = frame.boxes[in.car].wheels[k];
        let away = abs(place - wheel.xyz);
        if away.x < 0.25 && dot(away.yz, away.yz) < wheel.w * wheel.w {
            body = 1.0 - frame.boxes[in.car].spin[k];
        }
    }
    return vec4(moved(car.previous_from_clip, uv, near.depth), near.clip, body);
}

struct PaneIn {
    @location(0) position: vec3<f32>,
    @location(1) c0: vec4<f32>,
    @location(2) c1: vec4<f32>,
    @location(3) c2: vec4<f32>,
    @location(4) c3: vec4<f32>,
    @location(5) car: u32,
}

@vertex
fn pane_vertex(in: PaneIn) -> BoxVarying {
    return BoxVarying(mat4x4(in.c0, in.c1, in.c2, in.c3) * vec4(in.position, 1.0), in.car);
}

// Car glass, where nothing solid lies in front of it.
@fragment
fn pane_motion(in: BoxVarying) -> @location(0) vec4<f32> {
    let texel = vec2<i32>(in.position.xy);
    let z = in.position.z;
    if textureLoad(depth, texel, 0) > z * 1.002 {
        discard;
    }
    let uv = in.position.xy / vec2<f32>(textureDimensions(depth));
    return vec4(moved(frame.boxes[in.car].previous_from_clip, uv, z), nearest(uv).clip, 1.0);
}
#endif

#ifdef RESOLVE
// Display-encoded brightness and two colour differences. The box that limits
// the old colour is then narrow in colour beside a grey road, and a car that
// just moved off a white line leaves no tint on it.
fn enc(c: vec3<f32>) -> vec3<f32> {
    let e = sqrt(max(c, vec3(0.0)));
    return vec3(dot(e, vec3(0.25, 0.5, 0.25)), 0.5 * (e.r - e.b), dot(e, vec3(-0.25, 0.5, -0.25)));
}

fn dec(c: vec3<f32>) -> vec3<f32> {
    let base = c.x - c.z;
    let e = max(vec3(base + c.y, c.x + c.z, base - c.y), vec3(0.0));
    return e * e;
}

// The history between texels, by the Catmull-Rom filter in five linear samples
// (the four corners, the smallest weights, are left out). A linear lookup
// softens the picture a little more in every frame that moves.
fn history_at(uv: vec2<f32>, size: vec2<f32>) -> vec3<f32> {
    let at = uv * size;
    let base = floor(at - 0.5) + 0.5;
    let f = at - base;
    let w0 = f * (-0.5 + f * (1.0 - 0.5 * f));
    let w1 = 1.0 + f * f * (-2.5 + 1.5 * f);
    let w2 = f * (0.5 + f * (2.0 - 1.5 * f));
    let w3 = f * f * (-0.5 + 0.5 * f);
    let w12 = w1 + w2;
    let p0 = (base - 1.0) / size;
    let p12 = (base + w2 / w12) / size;
    let p3 = (base + 2.0) / size;
    var sum = vec4(textureSampleLevel(history, linear_sampler, p12, 0.0).rgb, 1.0) * w12.x * w12.y;
    sum += vec4(textureSampleLevel(history, linear_sampler, vec2(p0.x, p12.y), 0.0).rgb, 1.0) * w0.x * w12.y;
    sum += vec4(textureSampleLevel(history, linear_sampler, vec2(p3.x, p12.y), 0.0).rgb, 1.0) * w3.x * w12.y;
    sum += vec4(textureSampleLevel(history, linear_sampler, vec2(p12.x, p0.y), 0.0).rgb, 1.0) * w12.x * w0.y;
    sum += vec4(textureSampleLevel(history, linear_sampler, vec2(p12.x, p3.y), 0.0).rgb, 1.0) * w12.x * w3.y;
    return sum.rgb / sum.w;
}

fn lanczos(base: f32) -> f32 {
    let y = base - 1.0;
    let y2 = y * y;
    return (0.75 * y + y2) * y2;
}

@fragment
fn resolve(in: Varying) -> @location(0) vec4<f32> {
    let size = vec2<f32>(textureDimensions(colour));
    let out_size = vec2<f32>(textureDimensions(history));
    let ratio = out_size / size;
    let wide = min(ratio.x, 1.99);
    let jittered = saturate(in.uv + frame.jitter.xy / size);
    let last = vec2<i32>(size) - 1;
    let texel = min(vec2<i32>(jittered * size), last);
    let mda = textureLoad(motion, texel, 0);
    let before = in.uv - mda.xy;
    let edge = mda.z;
    let old = enc(history_at(saturate(before), out_size));

    let speed = length(2.0 * mda.xy * out_size);
    let kernel = 0.5 * mix(wide, max(1.0, 0.3 + 0.3 * wide), 0.25 * edge);
    let fast = saturate(speed * 0.05);
    // The colour's kernel widens with speed, to that of one render texel. The
    // narrow one, which the share of this frame still follows, can sum to
    // almost nothing between samples, and a moving edge then breaks into teeth.
    let reach2 = mix(kernel * kernel, 0.25, fast);
    let curve = mix(-2.0, -3.0, saturate(speed * 0.02));
    let from_out = vec2<f32>(texel) + 0.5 - frame.jitter.xy - in.uv * size;
    var steps = array<vec2<i32>, 5>(
        vec2(0, 1), vec2(1, 0), vec2(-1, 0), vec2(0, 0), vec2(0, -1));
    var sum = vec4(0.0);
    var narrow = 0.0;
    var centre = vec3(0.0);
    var square = vec3(0.0);
    var total = 0.0;
    var low = vec3(1e6);
    var high = vec3(-1e6);
    for (var k = 0; k < 5; k++) {
        let c = enc(textureLoad(colour, clamp(texel + steps[k], vec2(0), last), 0).rgb);
        let d = from_out + vec2<f32>(steps[k]);
        let d2 = dot(d, d);
        let w = lanczos(saturate(d2 * reach2));
        sum += vec4(c * w, w);
        narrow += lanczos(saturate(d2 * kernel * kernel));
        let box_weight = exp(d2 * curve);
        centre += c * box_weight;
        square += c * c * box_weight;
        total += box_weight;
        low = min(low, c);
        high = max(high, c);
    }
    centre /= total;
    let spread = sqrt(abs(square / total - centre * centre));
    var now = centre;
    if sum.w > 1e-4 {
        now = clamp(sum.rgb / sum.w, low - 0.075, high + 0.075);
    }
    let weight = max(narrow, 0.0) / 3.0;
    // The sharp kernel turns the spokes of a rolling wheel into dots, so they
    // take this frame through a plain linear lookup.
    let spin = saturate(1.0 - mda.w);
    now = mix(now, enc(textureSampleLevel(colour, linear_sampler, jittered, 0.0).rgb), spin);

    var keep = 1.0 - edge;
    keep = min(keep, mix(keep, weight * 10.0, saturate(10.0 * speed)));
    keep = min(keep, mix(keep, weight, fast));

    let loose = min(20.0, pow(ratio.x * ratio.y, 3.0));
    let reach = spread * mix(loose, 1.0, max(edge, fast));
    let top = min(high, centre + reach);
    let bottom = max(low, centre - reach);
    let still = select(frame.jitter.w, 0.0, abs(mda.x) + abs(mda.y) > 5e-7);
    let trust = select(1.0, still, any(bottom > old) || any(old > top));
    let held = mix(clamp(old, bottom, top), old, trust);
    keep = mix(min(keep, 0.1), keep, trust);

    var share = saturate(weight / max(1.192e-7, keep + weight) + frame.blend.x);
    share = max(share, spin);
    if any(before != saturate(before)) { share = 1.0; }
    return vec4(dec(mix(held, now, share)), 1.0);
}
#endif
