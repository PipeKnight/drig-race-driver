@group(0) @binding(0) var coverage: texture_multisampled_2d<f32>;

@fragment
fn fragment(@builtin(position) position: vec4f) -> @location(0) f32 {
    let pixel = vec2i(position.xy);
    var occupied = 0u;
    for (var sample = 0u; sample < textureNumSamples(coverage); sample += 1u) {
        let owns = textureLoad(coverage, pixel, i32(sample)).r > 0.0;
        occupied |= u32(owns) << sample;
    }
    // R16Float exactly stores the eight occupancy bits plus the ready marker.
    return f32(occupied + 1u);
}
