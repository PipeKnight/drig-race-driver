// One level of a cube face from the level above: the mean of four texels.
// The original filters its environment maps on display values.
#import grid::display_blend::{to_display, to_linear}
@group(0) @binding(0) var above: texture_2d<f32>;

@vertex
fn fullscreen(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let uv = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    return vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
}

@fragment
fn halve(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    let corner = vec2<i32>(at.xy) * 2;
    var sum = vec3<f32>(0.0);
    for (var i = 0; i < 4; i++) {
        sum += to_display(textureLoad(above, corner + vec2<i32>(i & 1, i >> 1u), 0).rgb);
    }
    return vec4<f32>(to_linear(sum * 0.25), 1.0);
}
