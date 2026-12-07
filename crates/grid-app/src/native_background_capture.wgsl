struct Parameters {
    world_from_current_clip: mat4x4<f32>,
    previous_clip_from_world: mat4x4<f32>,
}

@group(0) @binding(0) var current_depth: texture_depth_2d;
@group(0) @binding(1) var previous_depth: texture_depth_2d;
@group(0) @binding(2) var current_color: texture_2d<f32>;
@group(0) @binding(3) var<uniform> parameters: Parameters;

fn prior_occupancy(pixel: vec2<i32>) -> f32 {
    return select(0.0, 1.0, textureLoad(previous_depth, pixel, 0) > 0.0);
}

fn prior_occlusion(position: vec2<f32>, pixel: vec2<i32>) -> f32 {
    if textureLoad(current_depth, pixel, 0) > 0.0 {
        return 0.0;
    }
    let size = vec2<f32>(textureDimensions(current_depth));
    let current_ndc = (position / size - 0.5) * vec2<f32>(2.0, -2.0);
    let far_ray = parameters.world_from_current_clip * vec4<f32>(current_ndc, 0.0, 1.0);
    let previous_clip = parameters.previous_clip_from_world * vec4<f32>(far_ray.xyz, 0.0);
    if previous_clip.w <= 0.0 {
        return 0.0;
    }
    let previous_ndc = previous_clip.xy / previous_clip.w;
    let previous_pixel = (previous_ndc * vec2<f32>(0.5, -0.5) + 0.5) * size - 0.5;
    let base = floor(previous_pixel);
    if any(base < vec2<f32>(0.0)) || any(base + 1.0 >= size) {
        return 0.0;
    }
    let p = vec2<i32>(base);
    let fraction = previous_pixel - base;
    let top = mix(prior_occupancy(p), prior_occupancy(p + vec2<i32>(1, 0)), fraction.x);
    let bottom = mix(prior_occupancy(p + vec2<i32>(0, 1)), prior_occupancy(p + vec2<i32>(1, 1)), fraction.x);
    return mix(top, bottom, fraction.y);
}

@fragment
fn fragment(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let pixel = vec2<i32>(position.xy);
    return vec4<f32>(textureLoad(current_color, pixel, 0).rgb, prior_occlusion(position.xy, pixel));
}
