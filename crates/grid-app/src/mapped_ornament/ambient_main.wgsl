#import bevy_pbr::forward_io::{VertexOutput, FragmentOutput}
#import bevy_pbr::mesh_view_bindings::view
#import bevy_render::color_operations::srgb_to_linear

#ifdef VISIBILITY_RANGE_DITHER
#import bevy_pbr::pbr_functions::visibility_range_dither
#endif

struct Inputs {
    addend_and_inverse_range: vec4f,
    fog: vec4f,
}

@group(#{MATERIAL_BIND_GROUP}) @binding(100) var<uniform> inputs: Inputs;
@group(#{MATERIAL_BIND_GROUP}) @binding(101) var encoded_diffuse: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(102) var diffuse_sampler: sampler;

@fragment
fn fragment(in: VertexOutput) -> FragmentOutput {
#ifdef VISIBILITY_RANGE_DITHER
    visibility_range_dither(in.position, in.visibility_range_dither);
#endif
    let diffuse = textureSample(encoded_diffuse, diffuse_sampler, in.uv);
    if diffuse.a <= 127.0 / 255.0 {
        discard;
    }
    let range = distance(in.world_position.xyz, view.world_position.xyz);
    let fog = saturate((range - 30.0) * inputs.addend_and_inverse_range.w) * inputs.fog.w;
    let colour = mix(diffuse.rgb + inputs.addend_and_inverse_range.rgb, inputs.fog.rgb, fog);
    // The HDR target is linear; diffuse alpha is passed to the native blend equation.
    return FragmentOutput(vec4f(srgb_to_linear(clamp(colour, vec3f(0.0), vec3f(1.0))), diffuse.a));
}
