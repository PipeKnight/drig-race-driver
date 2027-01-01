// The `feir3d_tracksurface` pixel program of a front-end world's surfaces
// (`fe3d_tracksurface.cg.fp_reflection` in shaderpack.pssg [D],
// docs/FRONT_END_FLOW.md "The loading world's light"): light = ambient +
// 6 x the overhead light + 3 x the spotlight, moved toward 1 by Emmisive;
// colour = texture x instance colour x light + the overhead light's
// highlight x the texture's alpha. The original works on the stored (sRGB)
// values, so the textures are re-encoded after the sampler's decode and the
// result is decoded for the linear target. fe_spot.wgsl is appended.
#import bevy_pbr::{forward_io::VertexOutput, mesh_view_bindings::view}

struct Surface {
    // DiffuseColour, Alpha.
    colour: vec4<f32>,
    // Ambient, Emmisive.
    ambient: vec4<f32>,
    // The overhead light's direction, SpecularPow.
    overhead_dir: vec4<f32>,
    // Its colour, SpecularLevel x d1_spec_scale.
    overhead: vec4<f32>,
    spot_place: vec4<f32>,
    spot_toward: vec4<f32>,
    spot_light: vec4<f32>,
}

@group(#{MATERIAL_BIND_GROUP}) @binding(0) var diffuse: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(1) var diffuse_sampler: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(2) var<uniform> s: Surface;
// The maps of the spotlight's shadows (fe_shadow.rs), or one white texel.
@group(#{MATERIAL_BIND_GROUP}) @binding(3) var shadow: texture_2d<f32>;

fn encode(linear: vec3<f32>) -> vec3<f32> {
    let c = max(linear, vec3(0.0));
    return select(1.055 * pow(c, vec3(1.0 / 2.4)) - 0.055, c * 12.92, c <= vec3(0.0031308));
}

fn decode(stored: vec3<f32>) -> vec3<f32> {
    let c = max(stored, vec3(0.0));
    return select(pow((c + 0.055) / 1.055, vec3(2.4)), c / 12.92, c <= vec3(0.04045));
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let world = in.world_position.xyz;
    let n = normalize(in.world_normal);
    let v = normalize(view.world_position - world);
    let overhead = s.overhead_dir.xyz;
    // The program lets half of the spotlight through where the mask is dark.
    let mask = front_end_mask(shadow, world, view.world_position, s.spot_place, s.spot_toward, s.spot_light);
    var light = s.ambient.rgb
        + 6.0 * mask * saturate(dot(overhead, n)) * s.overhead.rgb
        + 3.0 * (0.5 + 0.5 * mask) * front_end_spot(world, n, s.spot_place, s.spot_toward, s.spot_light);
    light += s.ambient.w * (1.0 - light);
    // The eye vector mirrored about the normal, negated.
    let r = v - 2.0 * dot(v, n) * n;
    let highlight = pow(saturate(dot(overhead, -r)), s.overhead_dir.w) * s.overhead.rgb * s.overhead.w;
    let texel = textureSample(diffuse, diffuse_sampler, in.uv);
    let rgb = saturate(encode(texel.rgb) * s.colour.rgb * light + highlight * texel.a);
    return vec4(decode(rgb), saturate(s.colour.a));
}
