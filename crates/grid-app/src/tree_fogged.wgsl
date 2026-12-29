// A full tree or a forest sheet: Bevy's lighting and the original's fog.
#import bevy_pbr::{
    forward_io::{VertexOutput, FragmentOutput},
    mesh_view_bindings::view,
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{alpha_discard, apply_pbr_lighting, main_pass_post_lighting_processing},
}
#ifdef VISIBILITY_RANGE_DITHER
#import bevy_pbr::pbr_functions::visibility_range_dither
#endif
#import grid::tree_fog::faded

@group(#{MATERIAL_BIND_GROUP}) @binding(100) var<uniform> fog: vec4<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(101) var<uniform> fog_range: vec4<f32>;

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
#ifdef VISIBILITY_RANGE_DITHER
    visibility_range_dither(in.position, in.visibility_range_dither);
#endif
    var pbr = pbr_input_from_standard_material(in, is_front);
    pbr.material.base_color = alpha_discard(pbr.material, pbr.material.base_color);
    let range = distance(pbr.world_position.xyz, view.world_position);
    var out: FragmentOutput;
    out.color = main_pass_post_lighting_processing(pbr,
        faded(apply_pbr_lighting(pbr), range, fog, fog_range.x));
    return out;
}
