#import bevy_render::view::View

@group(0) @binding(0) var<uniform> view: View;

#ifdef GRID_OWNERSHIP_SKIN
// The bound range starts at this entity's first joint (Bevy MAX_JOINTS).
#ifdef GRID_OWNERSHIP_UNIFORM
@group(1) @binding(0) var<uniform> joints: array<mat4x4f, 256>;
#else
@group(1) @binding(0) var<storage, read> joints: array<mat4x4f, 256>;
#endif
#endif

@vertex
fn vertex(
    @location(0) position: vec3f,
    @location(1) x: vec4f,
    @location(2) y: vec4f,
    @location(3) z: vec4f,
    @location(4) translation: vec4f,
) -> @builtin(position) vec4f {
    let world = mat4x4f(x, y, z, translation) * vec4f(position, 1.0);
    return view.clip_from_world * vec4f(world.xyz, 1.0);
}

@fragment
fn fragment() -> @location(0) vec4f {
    // Single-sample R16Float: ready (1) plus occupied bit 0 (1).
    // The multisampled UNORM source clamps this to one before packing.
    return vec4f(2.0);
}

#ifdef GRID_OWNERSHIP_SKIN
@vertex
fn posed_vertex(
    @location(0) position: vec3f,
    @location(5) indices: vec4u,
    @location(6) weights: vec4f,
) -> @builtin(position) vec4f {
    let model = weights.x * joints[indices.x]
              + weights.y * joints[indices.y]
              + weights.z * joints[indices.z]
              + weights.w * joints[indices.w];
    let world = model * vec4f(position, 1.0);
    return view.clip_from_world * vec4f(world.xyz, 1.0);
}
#endif

@vertex
fn cabin_vertex(
    @location(0) position: vec3f,
    @location(1) x: vec4f,
    @location(2) y: vec4f,
    @location(3) z: vec4f,
    @location(4) translation: vec4f,
) -> @builtin(position) vec4f {
    let world = mat4x4f(x, y, z, translation) * vec4f(position, 1.0);
    return view.local_clip_from_relative_world * vec4f(world.xyz - view.world_position, 1.0);
}

@fragment
fn cabin_depth(@builtin(position) position: vec4f) -> @location(0) vec4f {
    return unpack4x8unorm(bitcast<u32>(position.z));
}
