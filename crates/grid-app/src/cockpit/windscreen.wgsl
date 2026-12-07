#import bevy_pbr::{
    decal::clustered::apply_decals,
    forward_io::VertexOutput,
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{alpha_discard, apply_pbr_lighting, main_pass_post_lighting_processing},
    pbr_types::STANDARD_MATERIAL_FLAGS_UNLIT_BIT,
}
#ifdef VISIBILITY_RANGE_DITHER
#import bevy_pbr::pbr_functions::visibility_range_dither
#endif
#ifdef GRID_ENCODED_WINDSCREEN
#import grid_app::encoded_lamp_attachments::{EncodedCoverOutput, encoded_cover_output}
#else
#import bevy_pbr::forward_io::FragmentOutput
#ifdef OIT_ENABLED
#import bevy_core_pipeline::oit::oit_draw
#endif
#endif

// Keep the pane's existing straight colour and alpha at the blend boundary.
// The encoded span converts them and blends them with the current packed
// backing as separate GPU draws. Other render targets use the standard blend.
@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) front: bool)
#ifdef GRID_ENCODED_WINDSCREEN
    -> EncodedCoverOutput {
#else
    -> FragmentOutput {
#endif
#ifdef VISIBILITY_RANGE_DITHER
    visibility_range_dither(in.position, in.visibility_range_dither);
#endif
    var pane = pbr_input_from_standard_material(in, front);
    pane.material.base_color = alpha_discard(pane.material, pane.material.base_color);
    apply_decals(&pane);
    var lit = pane.material.base_color;
    if (pane.material.flags & STANDARD_MATERIAL_FLAGS_UNLIT_BIT) == 0u {
        lit = apply_pbr_lighting(pane);
    }
    let colour = main_pass_post_lighting_processing(pane, lit);
#ifdef GRID_ENCODED_WINDSCREEN
    return encoded_cover_output(colour);
#else
#ifdef OIT_ENABLED
    oit_draw(in.position, colour);
    discard;
#endif
    var out: FragmentOutput;
    out.color = colour;
    return out;
#endif
}
