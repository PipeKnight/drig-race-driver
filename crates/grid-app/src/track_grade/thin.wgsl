// The depth prepass is reversed Z. A covered edge in front of background
// must survive even when no sample hit its centre in the 1x depth map.
@group(0) @binding(0) var scene_depth: texture_depth_2d;

struct Vertex {
    @builtin(position) clip: vec4<f32>,
    @location(0) @interpolate(flat) kind: u32,
}

@vertex
fn projected(@location(0) position: vec4<f32>, @location(1) kind: u32) -> Vertex {
    return Vertex(position, kind);
}

@fragment
fn coverage(v: Vertex) -> @location(0) vec4<f32> {
    let z = textureLoad(scene_depth, vec2<i32>(v.clip.xy), 0);
    if v.clip.z < z * 0.9995 { discard; }
    return vec4<f32>(select(vec3<f32>(0.), vec3<f32>(1.), vec3<u32>(v.kind) == vec3<u32>(0, 1, 2)), 1.0);
}
