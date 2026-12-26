// G644's held wedge/tent. Both attachments use physical camera row order.
// Each map projects view position directly to atlas UV and REVERSED depth.
struct WedgeParams {
    view_from_clip: mat4x4f,
    atlas_from_view: array<mat4x4f, 3>,
    point_of_interest_offset: vec4f,
    // car minimum, car maximum, near maximum, far minimum; squared metres.
    ranges: vec4f,
    // near→far slope/intercept, far→lit slope/intercept.
    fade: vec4f,
    // Per-map UV radius and far maximum (squared metres).
    radius_and_limit: vec4f,
    // Scale/bias from admitted to stored depth on car layer only.
    car_raster_z: vec2f,
    near_texel_bias: f32,
    near_texel_stride: f32,
    // First array layer, world tap count (1 or 4), car enabled, signed car enabled.
    atlas_options: vec4u,
    near_texel_origin: vec4u,
}

@group(0) @binding(0) var receiver_depth: texture_depth_2d;
#ifdef GRID_DAY_METAL
@group(0) @binding(6) var scene_depth: texture_depth_2d;
#endif
@group(0) @binding(1) var caster_depth: texture_depth_2d_array;
@group(0) @binding(2) var<uniform> params: WedgeParams;
@group(0) @binding(4) var signed_casters: texture_2d<f32>;

const CAR_TAPS = array(
    vec2f(0.0, 0.0), vec2f(0.613704979, 0.441968977),
    vec2f(-0.576174974, 0.495998979), vec2f(-0.490496039, -0.850394011),
    vec2f(0.196620971, -1.03545702), vec2f(1.07985198, -0.198945999),
    vec2f(-1.10642195, -0.407754004), vec2f(-0.111259997, 1.26049805),
);
const WORLD_TAPS = array(
    vec2f(-0.05041, 0.07565), vec2f(-0.27166, -0.02413),
    vec2f(0.35677, -0.28165), vec2f(-0.50959, -0.38115),
);
const ANGLE_PER_PIXEL = vec2f(1.11840698, -1.88495559);

fn point_visibility(cascade: u32, uv: vec2f, receiver: f32) -> f32 {
    let extent = vec2i(textureDimensions(caster_depth));
    // On the authored integer-centred raster, a sample at integer texel
    // position owns the half-texel interval on either side of that centre.
    let bias = select(0.0, params.near_texel_bias, cascade == 1u);
    let position = uv * vec2f(extent);
    var texel = clamp(vec2i(floor(position + vec2f(bias))), vec2i(0), extent - 1);
    if cascade == 1u && params.near_texel_stride > 1.0 {
        let stride = params.near_texel_stride;
        let origin = vec2i(params.near_texel_origin.xy);
        let grid = floor((position - vec2f(origin)) / stride + 0.5);
        texel = clamp(vec2i(grid * stride) + origin, origin, extent - i32(stride) + origin);
    }
    var stored = textureLoad(caster_depth, texel, i32(params.atlas_options.x + cascade), 0);
    if cascade == 0u && params.atlas_options.w != 0u && stored > 0.0 {
        // Use the signed value only where its paired write agrees with the
        // live hardware winner. Empty or superseded stores use D32.
        let pair = textureLoad(signed_casters, texel, 0).rg;
        if pair.y == stored {
            stored = pair.x;
        }
    }
    return select(0.0, 1.0, receiver >= stored);
}

fn cascade_visibility(cascade: u32, position: vec3f, phase: vec2f) -> f32 {
    let project = params.atlas_from_view[cascade] * vec4f(position, 1.0);
    if project.w <= 0.0 {
        return 1.0;
    }
    let uv_depth = project.xyz / project.w;
    // The Bevy atlas fits a view slice (or the player box for layer zero).
    // Outside that volume it provides no shadow information. Only offset
    // taps of an admitted receiver may use clamped edge texels.
    if any(uv_depth < vec3f(0.0)) || any(uv_depth > vec3f(1.0)) {
        return 1.0;
    }
    let radius = params.radius_and_limit[cascade];
    if cascade == 0u {
        let receiver = uv_depth.z * params.car_raster_z.x + params.car_raster_z.y;
        var result = 0.0;
        for (var index = 0u; index < 8u; index += 1u) {
            let uv = uv_depth.xy + radius * phase * CAR_TAPS[index];
            result += point_visibility(cascade, uv, receiver);
        }
        return result * 0.125;
    }
    if params.atlas_options.y == 1u {
        return point_visibility(cascade, uv_depth.xy, uv_depth.z);
    }
    let axes = vec2f(phase.x + phase.y, phase.y - phase.x);
    var result = 0.0;
    for (var index = 0u; index < 4u; index += 1u) {
        let uv = uv_depth.xy + radius * axes * WORLD_TAPS[index];
        result += point_visibility(cascade, uv, uv_depth.z);
    }
    return result * 0.25;
}

fn triangle_position(vertex: u32) -> vec4f {
    let triangle = vec2f(f32((vertex << 1u) & 2u), f32(vertex & 2u));
    return vec4f(triangle * vec2f(2.0, -2.0) + vec2f(-1.0, 1.0), 0.0, 1.0);
}

@vertex
fn fullscreen(@builtin(vertex_index) vertex: u32) -> @builtin(position) vec4f {
    return triangle_position(vertex);
}

@fragment
fn wedge(@builtin(position) raster: vec4f) -> @location(0) vec4f {
    let pixel = vec2i(raster.xy);
    let extent = vec2f(textureDimensions(receiver_depth));
#ifdef GRID_DAY_METAL
    // The copy fallback binds the completed receiver at both slots.
    let depth = max(textureLoad(receiver_depth, pixel, 0), textureLoad(scene_depth, pixel, 0));
#else
    let depth = textureLoad(receiver_depth, pixel, 0);
#endif
    if depth <= 0.0 {
        return vec4f(1.0, 0.0, 0.0, 0.0);
    }
    let ndc = raster.xy / extent * vec2f(2.0, -2.0) + vec2f(-1.0, 1.0);
    let clip = params.view_from_clip * vec4f(ndc, depth, 1.0);
    let receiver = clip.xyz / clip.w;
    let offset = receiver + params.point_of_interest_offset.xyz;
    let radius_squared = dot(offset, offset);
    if radius_squared >= params.radius_and_limit.w {
        return vec4f(1.0, 0.0, 0.0, 0.0);
    }
    // Receiver reconstruction uses the live half-centred depth raster. The
    // disc's angle is independently anchored to native integer pixel centres.
    let angle = dot(vec2f(pixel) - 0.5 * extent, ANGLE_PER_PIXEL);
    let phase = vec2f(sin(angle), cos(angle));
    var far = 1.0;
    if radius_squared >= params.ranges.w {
        far = cascade_visibility(2u, receiver, phase);
        far = mix(far, 1.0, saturate(radius_squared * params.fade.z + params.fade.w));
    }
    var visibility = far;
    if radius_squared <= params.ranges.z {
        let near = cascade_visibility(1u, receiver, phase);
        visibility = mix(near, far, saturate(radius_squared * params.fade.x + params.fade.y));
    }
    if params.atlas_options.z != 0u && radius_squared >= params.ranges.x && radius_squared <= params.ranges.y {
        visibility = min(visibility, cascade_visibility(0u, receiver, phase));
    }
    return vec4f(visibility, 0.0, 0.0, 0.0);
}

// Separate pipeline/layout, reading only the stored UNORM wedge.
@group(0) @binding(3) var wedge_mask: texture_2d<f32>;
#ifdef GRID_DAY_METAL
@group(0) @binding(5) var tent_sampler: sampler;
#endif

@fragment
fn smooth_mask(@builtin(position) raster: vec4f) -> @location(0) vec4f {
#ifdef GRID_DAY_METAL
    // Four overlapping 2×2 gathers at texel corners cover the 3×3 tent.
    // WGSL returns bottom left, bottom right, top right, top left. Clamp
    // at the image edges. Keep the 1-2-1 weights and the original row
    // order with explicit fma, even for weight 1. Reassociating the sum
    // can shift the final UNORM value by one level on Metal.
    let uv = floor(raster.xy) / vec2f(textureDimensions(wedge_mask));
    let a = textureGather(0, wedge_mask, tent_sampler, uv);
    let b = textureGather(0, wedge_mask, tent_sampler, uv, vec2i(1, 0));
    let c = textureGather(0, wedge_mask, tent_sampler, uv, vec2i(0, 1));
    let d = textureGather(0, wedge_mask, tent_sampler, uv, vec2i(1, 1));
    var result = a.w;
    result = fma(2.0, a.z, result);
    result = fma(1.0, b.z, result);
    result = fma(2.0, a.x, result);
    result = fma(4.0, a.y, result);
    result = fma(2.0, b.y, result);
    result = fma(1.0, c.x, result);
    result = fma(2.0, c.y, result);
    result = fma(1.0, d.y, result);
#else
    let pixel = vec2i(raster.xy);
    let extent = vec2i(textureDimensions(wedge_mask));
    var result = 0.0;
    for (var y = -1; y <= 1; y += 1) {
        for (var x = -1; x <= 1; x += 1) {
            let tap = clamp(pixel + vec2i(x, y), vec2i(0), extent - 1);
            let weight = f32((2 - abs(x)) * (2 - abs(y)));
            result += weight * textureLoad(wedge_mask, tap, 0).r;
        }
    }
#endif
    return vec4f(result * 0.0625, 0.0, 0.0, 0.0);
}
