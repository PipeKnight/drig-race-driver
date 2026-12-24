// The original blends these cards by source alpha on display values; in linear
// light a faint card over the night sky came out about twice as bright.
#import bevy_pbr::{
    forward_io::{FragmentOutput, VertexOutput},
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::main_pass_post_lighting_processing,
}
#import grid::display_blend::{display_blend, to_display}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) front: bool) -> FragmentOutput {
    let pbr = pbr_input_from_standard_material(in, front);
    let card = main_pass_post_lighting_processing(pbr, pbr.material.base_color);
    var out: FragmentOutput;
    // Blend: ONE, ONE_MINUS_SRC_ALPHA (laser.rs), exact over a black sky.
    out.color = display_blend(to_display(card.rgb), saturate(card.a), 0.0);
    return out;
}
