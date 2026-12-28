
// The spotlight of the original's `feir3d_*` front-end programs
// (`*.cg.fp_reflection` in shaderpack.pssg [D]), appended to fe3d.wgsl and
// fe_world.wgsl. `place`: where it stands, and its full cone in degrees;
// `toward`: from the lit place back to it (unit), and its reach; `light`:
// colour and intensity, squared with the distance's share.
fn front_end_spot(world: vec3<f32>, n: vec3<f32>, place: vec4<f32>, toward: vec4<f32>, light: vec4<f32>) -> vec3<f32> {
    if light.w <= 0.0 || toward.w <= 0.0 {
        return vec3(0.0);
    }
    let offset = world - place.xyz;
    let distance = length(offset);
    let ray = offset / max(distance, 1e-6);
    let edge = cos(radians(0.5 * place.w));
    let cone = saturate((saturate(dot(ray, -toward.xyz)) - edge) / max(1.0 - edge, 1e-6));
    let reach = saturate(1.0 - distance / toward.w) * light.w;
    return light.rgb * saturate(dot(n, -ray)) * cone * reach * reach;
}

// Stands in for the shadow mask (`TShadowMask`) that these programs read: the
// original's pictures show between a quarter and a half of the masked light
// on the letters and the barrier, up to 8 m from the eye, more on what faces
// the overhead light (kerb and road), and all of it from the gantry on, 14 m
// [M]. How the original fills the mask there is not known. A world without a
// spotlight has none. `facing`: the overhead light's share on the surface.
const MASK_NEAR: vec2<f32> = vec2(0.4, 0.55);
const MASK_FADE: vec2<f32> = vec2(800.0, 1400.0);

fn front_end_mask(eye_distance: f32, facing: f32, light: vec4<f32>) -> f32 {
    let near = mix(MASK_NEAR.x, MASK_NEAR.y, saturate(facing));
    return select(1.0, mix(near, 1.0, smoothstep(MASK_FADE.x, MASK_FADE.y, eye_distance)), light.w > 0.0);
}
