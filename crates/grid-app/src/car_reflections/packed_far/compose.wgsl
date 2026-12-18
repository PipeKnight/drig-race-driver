// Publish a packed near face: its last near geometry over the current
// background. The near face was drawn over zero alpha, which no drawn
// texel writes, so zero alpha marks the background.
@group(0) @binding(0) var pair: texture_2d_array<f32>;

struct VertexOutput {
    @builtin(position) position: vec4f,
    @location(0) @interpolate(flat) face: u32,
}

@vertex
fn fullscreen(
    @builtin(vertex_index) vertex: u32,
    @builtin(instance_index) face: u32,
) -> VertexOutput {
    let triangle = vec2f(f32((vertex << 1u) & 2u), f32(vertex & 2u));
    let position = vec4f(triangle * vec2f(2.0, -2.0) + vec2f(-1.0, 1.0), 0.0, 1.0);
    return VertexOutput(position, face);
}

@fragment
fn compose(in: VertexOutput) -> @location(0) vec4f {
    let texel = vec2i(floor(in.position.xy));
    let near = textureLoad(pair, texel, 12 + i32(in.face), 0);
    if near.a > 0.0 {
        return near;
    }
    return textureLoad(pair, texel, 6 + i32(in.face), 0);
}
