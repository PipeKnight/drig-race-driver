// Ground cover by day (ground_cover_billboard.cg.fp): the light and fog of the
// trees, on display values, with the ground's slope for the normal. The alpha is
// the texture's times the distance fade. A night takes the engine's lighting,
// which night_lights.wgsl replaces.
#import bevy_pbr::{
    forward_io::{VertexOutput, FragmentOutput},
    mesh_view_bindings::view,
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{alpha_discard, apply_pbr_lighting, main_pass_post_lighting_processing},
}
#import grid::tree_fog::{Light, day_lit, day_share, faded, sun_visibility}

struct Cover {
    // Of ground_cover.wgsl.
    facing: array<vec4<f32>, 4>,
    light: Light,
    // fogColour and fogParams.w, the cap; a display value.
    fog: vec4<f32>,
    // x: fogParams.z, one over the distance.
    range: vec4<f32>,
}
@group(#{MATERIAL_BIND_GROUP}) @binding(100) var<uniform> cover: Cover;

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr = pbr_input_from_standard_material(in, is_front);
    pbr.material.base_color = alpha_discard(pbr.material, pbr.material.base_color);
    let alpha = pbr.material.base_color.a;
    // The vertex program saturates N.L before the back light reads it.
    let cosine = saturate(dot(normalize(in.world_normal), cover.light.direction.xyz));
    let day = day_lit(pbr.material.base_color.rgb, cover.light, cosine, 0.0,
        mix(1.0, sun_visibility(pbr), cover.light.sun.w));
    var out: FragmentOutput;
    out.color = vec4(day, alpha);
#ifdef GRID_TREE_NIGHT
    let share = day_share(cover.light);
    if share < 1.0 {
        let night = apply_pbr_lighting(pbr);
        out.color = vec4(mix(night.rgb, day, share), night.a);
    }
#endif
    let range = distance(pbr.world_position.xyz, view.world_position);
    out.color = main_pass_post_lighting_processing(pbr, faded(out.color, range, cover.fog, cover.range.x));
    return out;
}
