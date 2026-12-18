struct CopyParams {
    // The heading each far face was drawn with, two per vector, in cube face order.
    headings: array<vec4f, 3>,
    inverse_size: f32,
    pad0: f32,
    pad1: f32,
    pad2: f32,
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

fn face_heading(layer: i32) -> vec2f {
    let pair = params.headings[layer / 2];
    return select(pair.xy, pair.zw, (layer & 1) == 1);
}

// The far faces' skew space for a near ray and a heading.
fn far_space(d: vec3f, heading: vec2f) -> vec3f {
    let c = heading.x;
    let s = heading.y;
    return vec3f(-c*d.x - s*d.z, d.y, 1.5*(-s*d.x + c*d.z));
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
    // The scenery face's heading chooses the face; a sky face drawn with an
    // older heading is read with its own. With one heading this is one lookup.
    var address = far_address(far_space(d, face_heading(5)));
    if address.layer != 5 {
        address = far_address(far_space(d, face_heading(address.layer)));
    }
    // Interpolate the four stored channels. Decoding before the copy loses the alpha lane.
    return textureSampleLevel(far_faces, linear_clamp, address.uv, address.layer, 0.0);
}
