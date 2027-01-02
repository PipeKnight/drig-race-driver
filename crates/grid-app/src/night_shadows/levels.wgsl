// The soft copy of the night shadows' atlas (soft.wgsl): each level is the
// mean of 2x2 texels of the one before, the first of the atlas itself.
@group(0) @binding(0) var source: texture_2d<f32>;
@fragment
fn level(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    let corner = vec2<i32>(at.xy) * 2;
    var sum = vec3<f32>(0.0);
    for (var i = 0; i < 4; i = i + 1) {
        let texel = textureLoad(source, corner + vec2(i & 1, i >> 1u), 0);
#ifdef FIRST
        if texel.r < GRID_SHADOW_EMPTY {
            let near = 1.0 / texel.r;
            sum += vec3(1.0, near, near * near);
        }
#else
        sum += texel.xyz;
#endif
    }
    return vec4(0.25 * sum, 0.0);
}
