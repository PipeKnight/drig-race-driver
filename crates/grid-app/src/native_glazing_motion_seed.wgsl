@group(0) @binding(0) var source_depth: texture_depth_2d;
@group(0) @binding(1) var source_motion: texture_2d<f32>;

struct Inputs {
    @builtin(frag_depth) depth: f32,
    @location(1) motion: vec2<f32>,
}

@fragment
fn fragment(@builtin(position) position: vec4<f32>) -> Inputs {
    let pixel = vec2<i32>(position.xy);
    return Inputs(textureLoad(source_depth, pixel, 0), textureLoad(source_motion, pixel, 0).xy);
}
