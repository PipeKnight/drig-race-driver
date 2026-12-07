#define_import_path grid::vehicle_cube_transfer

// The native material samples all four UNORM channels together. Its colour
// divides by the sampled alpha, including when alpha varies across the taps.
fn unpack_colour(sampled: vec4f) -> vec3f {
    if sampled.a == 0.0 {
        return vec3f(0.0);
    }
    return sampled.rgb / sampled.a;
}
