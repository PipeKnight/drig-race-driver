// Tyre smoke light after the original particle fragment programs
// (TYRE_SMOKE_RESEARCH.md §8). Lit smoke (`pfx_smoke` / `pfx_half_smoke`):
//   light = saturate((1 + N·sun) * 0.25 + 0.5) * pfxSunColour * shadow
//           + pfxPreMultipliedAmbientColour,
// N = the billboard's spherical corner normal, interpolated across the quad,
// shadow = the particle's birth light sample. Burnout rings
// (`pfx_unlit_half_depth` "fakelight"): light = pfxUnlitAmbientColour.
// The colours are the track's lighting.xml values as they are: like the
// original, the smoke does not know how bright the scene around it is, and the
// result ends at display white before the picture's exposure and grade.
// The material is unlit and, as in the original, without fog.
// Drawn into the reduced smoke buffer (TYRE_SMOKE_REDUCED, smoke_reduced.rs),
// alpha also fades in front of the reduced scene depth as pfx_smoke's half
// fragment programs fade it: × saturate(2.5 × distance in front, metres).
#import grid::display_blend::{to_display, to_linear}
#import bevy_pbr::{
    forward_io::{VertexOutput, FragmentOutput},
    pbr_fragment::pbr_input_from_standard_material,
    mesh_view_bindings as view_bindings,
    view_transformations::depth_ndc_to_view_z,
}

// xyz = pfxSunColour; w = 1 for lit smoke, 0 for the fakelight rings. pfx_ambient.w = 1: the
// textures are the layers of `sheets`, u = 2 x layer + u; pfx_unlit.w = the rings' layer.
@group(#{MATERIAL_BIND_GROUP}) @binding(100) var<uniform> pfx_sun: vec4<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(101) var<uniform> pfx_ambient: vec4<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(102) var<uniform> pfx_unlit: vec4<f32>;
#ifdef TYRE_SMOKE_REDUCED
@group(#{MATERIAL_BIND_GROUP}) @binding(103) var reduced_depth: texture_depth_2d;
#endif
@group(#{MATERIAL_BIND_GROUP}) @binding(104) var sheets: texture_2d_array<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(105) var sheets_sampler: sampler;

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    // Unlit: base colour × vertex colour × texture.
    var albedo = pbr_input_from_standard_material(in, is_front).material.base_color;
    var lit = pfx_sun.w > 0.5;
    if pfx_ambient.w > 0.5 {
        let layer = floor(in.uv.x * 0.5 + 0.25);
        albedo *= textureSample(sheets, sheets_sampler, vec2(in.uv.x - 2.0 * layer, in.uv.y), i32(layer));
        lit = layer != pfx_unlit.w;
    }
    var light = pfx_unlit.rgb;
    if lit {
        var wrap = 1.0;
        if view_bindings::lights.n_directional_lights > 0u {
            let l = view_bindings::lights.directional_lights[0].direction_to_light;
            wrap = saturate((1.0 + dot(in.world_normal, l)) * 0.25 + 0.5);
        }
        // The birth light sample is 1: the smoke does not read `route.clm` yet.
        light = wrap * pfx_sun.rgb + pfx_ambient.rgb;
    }
    // Products of display values, as the original multiplies them.
    let shown = saturate(to_display(albedo.rgb) * light);
    var out: FragmentOutput;
#ifdef TYRE_SMOKE_REDUCED
    // The original blends particles on display values in a target that ends
    // at one; smoke_reduced.wgsl converts the composed pixel back.
    let scene = textureLoad(reduced_depth, vec2<i32>(in.position.xy), 0);
    let front = depth_ndc_to_view_z(in.position.z) - depth_ndc_to_view_z(scene);
    out.color = vec4(shown, albedo.a * saturate(2.5 * front));
#else
    out.color = vec4(to_linear(shown), albedo.a);
#endif
    return out;
}
