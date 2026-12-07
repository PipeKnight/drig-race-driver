struct CopyParams {
    heading: vec2f,
    inverse_size: f32,
    pad: f32,
}

@group(0) @binding(0) var far_faces: texture_2d_array<f32>;
@group(0) @binding(1) var linear_clamp: sampler;
@group(0) @binding(2) var<uniform> params: CopyParams;

struct VertexOutput {
    @builtin(position) position: vec4f,
    @location(0) @interpolate(flat) face: u32,
}

struct FaceAddress {
    layer: i32,
    uv: vec2f,
}

fn near_ray(face: u32, p: vec2f) -> vec3f {
    switch face {
        case 0u: { return vec3f(1.0, p.y, p.x); }
        case 1u: { return vec3f(-1.0, p.y, -p.x); }
        case 2u: { return vec3f(p.x, 1.0, p.y); }
        case 3u: { return vec3f(p.x, -1.0, -p.y); }
        case 4u: { return vec3f(p.x, p.y, -1.0); }
        default: { return vec3f(-p.x, p.y, 1.0); }
    }
}

fn far_address(q: vec3f) -> FaceAddress {
    let magnitude = abs(q);
    if magnitude.x >= max(magnitude.y, magnitude.z) {
        return FaceAddress(select(1, 0, q.x >= 0.0),
            0.5 + 0.5 * vec2f(-q.z / q.x, -q.y / magnitude.x));
    }
    if magnitude.y >= magnitude.z {
        return FaceAddress(select(3, 2, q.y >= 0.0),
            0.5 + 0.5 * vec2f(q.x / magnitude.y, q.z / q.y));
    }
    return FaceAddress(select(5, 4, q.z >= 0.0),
        0.5 + 0.5 * vec2f(q.x / q.z, -q.y / magnitude.z));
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
fn copy_packed(in: VertexOutput) -> @location(0) vec4f {
    let uv = floor(in.position.xy) * params.inverse_size;
    let d = near_ray(in.face, vec2f(2.0 * uv.x - 1.0, 1.0 - 2.0 * uv.y));
    let c = params.heading.x;
    let s = params.heading.y;
    let address = far_address(vec3f(-c*d.x - s*d.z, d.y, 1.5*(-s*d.x + c*d.z)));
    // Interpolate the four stored channels. Decoding before the copy loses the alpha lane.
    return textureSampleLevel(far_faces, linear_clamp, address.uv, address.layer, 0.0);
}
