// A particle card blended or added on display values (display_blend.rs).
#import bevy_pbr::{
    forward_io::{FragmentOutput, VertexOutput},
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
    pbr_types::STANDARD_MATERIAL_FLAGS_UNLIT_BIT,
}
#import grid::display_blend::{display_add, display_blend_between, to_display}

@group(#{MATERIAL_BIND_GROUP}) @binding(100) var<uniform> controls: vec4<f32>;

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) front: bool) -> FragmentOutput {
    let pbr = pbr_input_from_standard_material(in, front);
    var colour = pbr.material.base_color;
    if (pbr.material.flags & STANDARD_MATERIAL_FLAGS_UNLIT_BIT) == 0u {
        colour = apply_pbr_lighting(pbr);
    }
    colour = main_pass_post_lighting_processing(pbr, colour);
    let rgb = to_display(colour.rgb);
    let alpha = saturate(colour.a);
    var out: FragmentOutput;
    if controls.x > 0.5 {
        out.color = display_add(rgb * alpha, controls.y);
    } else {
        out.color = display_blend_between(rgb, alpha, controls.y, controls.z);
    }
    return out;
}
