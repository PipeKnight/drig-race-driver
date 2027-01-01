// The pieces of the loading world as its spotlight sees them (fe_shadow.rs).
// fe_spot.wgsl is appended: it knows where the maps lie.
#import bevy_pbr::mesh_functions

struct Light {
    // Where the spotlight stands; the map: 0 near, 1 far.
    place: vec4<f32>,
    toward: vec4<f32>,
}

@group(#{MATERIAL_BIND_GROUP}) @binding(0) var<uniform> light: Light;

struct Vertex {
    @builtin(instance_index) instance_index: u32,
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
}

struct Seen {
    @builtin(position) clip: vec4<f32>,
    // The place across the map, -1 to 1, and the depth.
    @location(0) at: vec3<f32>,
}

@vertex
fn vertex(v: Vertex) -> Seen {
    let model = mesh_functions::get_world_from_local(v.instance_index);
    let world = (model * vec4(v.position, 1.0)).xyz;
    let normal = normalize(mat3x3<f32>(model[0].xyz, model[1].xyz, model[2].xyz) * v.normal);
    let map = u32(light.place.w + 0.5);
    // [D] A face turned to the light is set back further than a steep one.
    let set_back = SHADOW_OFFSET + of_map(SHADOW_SLOPE_OFFSET, map) * dot(normal, light.toward.xyz);
    let at = shadow_place(world, light.place.xyz, light.toward.xyz, map) + vec3(0.0, 0.0, set_back / SHADOW_DEPTH);
    // The near map takes the left half of the picture, the far one the right.
    return Seen(vec4(0.5 * at.x + f32(map) - 0.5, at.y, 1.0 - at.z, 1.0), at);
}

@fragment
fn fragment(seen: Seen) -> @location(0) vec4<f32> {
    if abs(seen.at.x) > 1.0 {
        discard;
    }
    // In two parts: half floats are too coarse for the whole depth.
    let coarse = floor(seen.at.z * SHADOW_STEPS) / SHADOW_STEPS;
    return vec4(coarse, (seen.at.z - coarse) * SHADOW_STEPS, 0.0, 1.0);
}
