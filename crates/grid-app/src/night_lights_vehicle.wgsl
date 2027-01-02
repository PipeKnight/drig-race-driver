// The authored vehicle finish consumes the screen mask's encoded RGB.
#define_import_path grid::night_lights_vehicle

#import bevy_pbr::clustered_forward as clustering
#import bevy_pbr::mesh_view_bindings as view_bindings
#import bevy_pbr::mesh_view_types::POINT_LIGHT_FLAGS_SPOT_LIGHT_Y_NEGATIVE

// The lamps' light at a surface: nothing by day and in the views that have
// no lamps (reflections).
fn view_projected_rgb(pixel: vec2f, world: vec4f, normal: vec3f) -> vec3f {
    let unit = view_bindings::lights.projected_light_unit;
    if unit <= 0.0 {
        return vec3f(0.0);
    }
    return projected_rgb(pixel, world, normalize(normal), unit);
}

fn projected_rgb(pixel: vec2f, world: vec4f, normal: vec3f, unit: f32) -> vec3f {
    return shadowed_rgb(pixel, world, normal, unit, 0.05);
}

// `gap`: only a car this much nearer to the lamp (m) shades the surface. A
// car's own surface asks for more than a car's length, so that its simple
// caster never shades its detailed body (night_shadows.rs).
fn shadowed_rgb(pixel: vec2f, world: vec4f, normal: vec3f, unit: f32, gap: f32) -> vec3f {
    let view = view_bindings::view;
    let view_z = (view.view_from_world * world).z;
    let orthographic = view.clip_from_view[3].w == 1.0;
    let cluster = clustering::view_fragment_cluster_index(pixel, view_z, orthographic);
    let ranges = clustering::unpack_clusterable_object_index_ranges(cluster);
    var sum = vec3f(0.0);
    var colour = vec3f(0.0);
    for (var i = ranges.first_spot_light_index_offset;
         i < ranges.first_reflection_probe_index_offset; i = i + 1u) {
        let id = clustering::get_clusterable_object_id(i);
        if grid_night_light(id) {
            let term = grid_night_term(id, world.xyz, normal);
            if any(term > vec3f(0.0)) {
                sum += term * grid_lamp_shadow(id, world.xyz, gap);
            }
            colour = view_bindings::clustered_lights.data[id].color_inverse_square_range.rgb;
        }
    }
    // The ordinary Bevy receiver uses working-light units. Restore the
    // encoded colour and bottleneck of the native UNORM8 mask instead.
    return round(saturate(saturate(sum) * (colour / unit)) * 255.0) / 255.0;
}
