// tree_lowlod.cg.vp / tree_lowlod_shadowed.cg.fp: an impostor card shows
// atlas view A (UV0) blended into the next view by UV1.x, colour, alpha and
// normal alike; it is lit from the blended normal, bent towards the sun by
// LightWrap, with N.L lifted by InvFoliageDensity. By day the original's
// light does the rest (tree_fog.wgsl); otherwise Bevy lights the bent normal
// and the lift is added here.
#ifdef PREPASS_PIPELINE
#import bevy_pbr::{
    prepass_io::{VertexOutput, FragmentOutput},
    pbr_prepass_functions::calculate_motion_vector,
}
#else
#import bevy_pbr::{
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{alpha_discard, apply_pbr_lighting, main_pass_post_lighting_processing},
    forward_io::{VertexOutput, FragmentOutput},
    mesh_view_bindings::lights,
    mesh_types::MESH_FLAGS_SHADOW_RECEIVER_BIT,
    mesh_view_types::DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT,
    shadows::fetch_directional_shadow,
}
#import grid::tree_fog::{Light, day_lit, day_share, faded, sun_visibility, tree_shade}
#ifdef GRID_CARD_SHADOW_ONCE
#import bevy_pbr::pbr_functions::{grid_sun_shadow_light, grid_sun_shadow}
#endif
#endif
#import bevy_pbr::{pbr_bindings, pbr_types, mesh_view_bindings::view}
#ifdef VISIBILITY_RANGE_DITHER
#import bevy_pbr::pbr_functions::visibility_range_dither
#endif

@group(#{MATERIAL_BIND_GROUP}) @binding(100) var normals: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(101) var normals_sampler: sampler;
#ifndef PREPASS_PIPELINE
struct Card {
    // LightWrap, InvFoliageDensity, card frame sign (+1 or -1), alpha sharpening.
    lighting: vec4<f32>,
    // fogColour and fogParams.w, the cap; a display value.
    fog: vec4<f32>,
    // x: fogParams.z, one over the distance.
    fog_range: vec4<f32>,
    light: Light,
}
@group(#{MATERIAL_BIND_GROUP}) @binding(102) var<uniform> card: Card;
#endif

// The next of the eight views: one eighth along U, wrapping as the
// original's sampler does.
fn next_view(uv: vec2<f32>) -> vec2<f32> {
    let u = uv.x + 0.125;
    return vec2(select(u, u - 1.0, u >= 1.0), uv.y);
}

fn view_weight(in: VertexOutput) -> f32 {
#ifdef VERTEX_UVS_B
    return clamp(in.uv_b.x, 0.0, 1.0);
#else
    return 0.0;
#endif
}

// The original's colour passes sample both atlases one mip sharper
// (`texldb` with bias -1 in tree_lowlod.cg.fp and tree_lowlod_shadowed.cg.fp),
// which keeps a distant crown's averaged alpha, and so its coverage, higher;
// its depth and velocity pass samples without a bias.
#ifdef PREPASS_PIPELINE
const ATLAS_BIAS: f32 = 0.0;
#else
const ATLAS_BIAS: f32 = -1.0;
#endif

// The blended diffuse (alpha included) of the two views.
fn blended_colour(in: VertexOutput) -> vec4<f32> {
    let bias = view.mip_bias + ATLAS_BIAS;
    let a = textureSampleBias(pbr_bindings::base_color_texture, pbr_bindings::base_color_sampler, in.uv, bias);
    let b = textureSampleBias(pbr_bindings::base_color_texture, pbr_bindings::base_color_sampler, next_view(in.uv), bias);
    return pbr_bindings::material.base_color * mix(a, b, view_weight(in));
}

// The original draws its cards with alpha to coverage and keeps every texel
// with alpha > 0 (tree_lowlod's state: alphaToCoverageEnable, alphaTestFunc
// GREATER, ref 0), so a distant card's averaged alpha thins it rather than
// punching holes (L40). The coverage is twice the alpha (`dp2add_sat`), so half
// of the samples at 0.25: the texels this port keeps where a view has no
// samples to spread the coverage over (Bevy's MAY_DISCARD fallback) and in
// every prepass.
const NO_SAMPLES_CUTOFF: f32 = 0.25;

fn is_coverage() -> bool {
    let mode = pbr_bindings::material.flags & pbr_types::STANDARD_MATERIAL_FLAGS_ALPHA_MODE_RESERVED_BITS;
    return mode == pbr_types::STANDARD_MATERIAL_FLAGS_ALPHA_MODE_ALPHA_TO_COVERAGE;
}

#ifdef PREPASS_PIPELINE
// Bevy's prepass alpha test on the blended alpha.
fn blended_discard(in: VertexOutput) {
    let alpha = blended_colour(in).a;
    let mode = pbr_bindings::material.flags & pbr_types::STANDARD_MATERIAL_FLAGS_ALPHA_MODE_RESERVED_BITS;
    if mode == pbr_types::STANDARD_MATERIAL_FLAGS_ALPHA_MODE_MASK {
        if alpha < pbr_bindings::material.alpha_cutoff {
            discard;
        }
    } else if is_coverage() && alpha < NO_SAMPLES_CUTOFF {
        discard;
    }
}

#ifdef PREPASS_FRAGMENT
@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
#ifdef VISIBILITY_RANGE_DITHER
    visibility_range_dither(in.position, in.visibility_range_dither);
#endif
    blended_discard(in);
    var out: FragmentOutput;
#ifdef UNCLIPPED_DEPTH_ORTHO_EMULATION
    out.frag_depth = in.unclipped_depth;
#endif
#ifdef NORMAL_PREPASS
    out.normal = vec4(normalize(in.world_normal) * 0.5 + vec3(0.5), 1.0);
#endif
#ifdef MOTION_VECTOR_PREPASS
    out.motion_vector = calculate_motion_vector(in.world_position, in.previous_world_position);
#endif
    return out;
}
#else
@fragment
fn fragment(in: VertexOutput) {
    blended_discard(in);
}
#endif

#else
// The blended alpha is the coverage, raw as the original writes it or, with
// card.lighting.w, sharpened around the depth pass's cut so an edge spans about one
// pixel (`width` is its screen derivative); without samples, the depth pass's
// texels are drawn solid.
fn card_alpha(material: pbr_types::StandardMaterial, colour: vec4<f32>, width: f32) -> vec4<f32> {
    if !is_coverage() {
        return alpha_discard(material, colour);
    }
#ifdef MAY_DISCARD
    if colour.a < NO_SAMPLES_CUTOFF {
        discard;
    }
    return vec4(colour.rgb, 1.0);
#else
    if card.lighting.w > 0.5 {
        return vec4(colour.rgb, saturate((colour.a - NO_SAMPLES_CUTOFF) / max(width, 1.0e-4) + 0.5));
    }
    // Zero alpha covers no sample, as the original's GREATER 0 test drops it.
    return colour;
#endif
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
#ifdef VISIBILITY_RANGE_DITHER
    visibility_range_dither(in.position, in.visibility_range_dither);
#endif
    var pbr = pbr_input_from_standard_material(in, is_front);
    let colour = blended_colour(in);
    pbr.material.base_color = card_alpha(pbr.material, colour, fwidth(colour.a));
    let range = distance(pbr.world_position.xyz, view.world_position);

    // The card frame: A level towards the eye, R = A x up, up. The two
    // views' decoded normals are blended, as the original does.
    let toward = view.world_position - pbr.world_position.xyz;
    let A = normalize(vec3(toward.x, 0.0, toward.z) + vec3(0.0, 0.0, 1.0e-6));
    let R = cross(A, vec3(0.0, 1.0, 0.0)) * card.lighting.z;
    let ta = textureSampleBias(normals, normals_sampler, in.uv, view.mip_bias + ATLAS_BIAS).xyz * 2.0 - 1.0;
    let tb = textureSampleBias(normals, normals_sampler, next_view(in.uv), view.mip_bias + ATLAS_BIAS).xyz * 2.0 - 1.0;
    let t = mix(ta, tb, view_weight(in));
    let n = normalize(R * t.x + vec3(0.0, 1.0, 0.0) * t.y + A * t.z);

#ifdef GRID_TREE_DAY
    // The card program squares the shadow's strength, the others do not.
    let day_sun = card.light.direction.xyz;
    let strength = card.light.sun.w * card.light.sun.w;
    let share = day_share(card.light);
    var visible = tree_shade(in.instance_index);
#ifdef GRID_TREE_NIGHT
    if share < 1.0 {
        visible = sun_visibility(pbr);
    }
#endif
    let day = vec4(day_lit(pbr.material.base_color.rgb, card.light,
        dot(normalize(n + day_sun * card.lighting.x), day_sun), card.lighting.y,
        mix(1.0, visible, strength)), share);
#ifndef GRID_TREE_NIGHT
    let colour_alpha = pbr.material.base_color.a;
    var shown: FragmentOutput;
    shown.color = main_pass_post_lighting_processing(pbr,
        faded(vec4(day.rgb, colour_alpha), range, card.fog, card.fog_range.x));
    return shown;
#endif
#else
    let day = vec4(0.0);
#endif
#ifndef GRID_TREE_DAY_ONLY
    // The sun: the brightest directional light.
    var sun = 0u;
    var brightest = -1.0;
    for (var i = 0u; i < lights.n_directional_lights; i = i + 1u) {
        let c = lights.directional_lights[i].color.rgb;
        if max(c.r, max(c.g, c.b)) > brightest {
            brightest = max(c.r, max(c.g, c.b));
            sun = i;
        }
    }
#ifdef GRID_CARD_FLAT
    // One call of Bevy's lighting, and nothing around it depends on a branch.
    let lit = brightest > 0.0;
    let L = lights.directional_lights[sun].direction_to_light;
    let N = normalize(n + L * card.lighting.x);
    pbr.N = select(pbr.N, N, lit);
    pbr.world_normal = select(pbr.world_normal, N, lit);
    pbr.material.reflectance = select(pbr.material.reflectance, vec3(0.0), lit);
    var sun_shadow = 1.0;
    if (pbr.flags & MESH_FLAGS_SHADOW_RECEIVER_BIT) != 0u
            && (lights.directional_lights[sun].flags & DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT) != 0u {
        let view_z = dot(vec4(
            view.view_from_world[0].z,
            view.view_from_world[1].z,
            view.view_from_world[2].z,
            view.view_from_world[3].z
        ), pbr.world_position);
        sun_shadow = fetch_directional_shadow(sun, pbr.world_position, pbr.world_normal, view_z, pbr.frag_coord.xy);
#ifdef GRID_CARD_SHADOW_ONCE
        // Bevy's directional loop takes it from here (GRID_SUN_SHADOW_GIVEN).
        grid_sun_shadow_light = sun;
        grid_sun_shadow = sun_shadow;
#endif
    }
    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr);
    let ndotl = dot(N, L);
    let lift = saturate(ndotl + card.lighting.y) - saturate(ndotl);
    let added = pbr.material.base_color.rgb / 3.14159265 * lights.directional_lights[sun].color.rgb
        * lift * sun_shadow * view.exposure;
    out.color = vec4(out.color.rgb + select(vec3(0.0), added, lit), out.color.a);
    out.color = main_pass_post_lighting_processing(pbr, faded(vec4(mix(out.color.rgb, day.rgb, day.w), out.color.a), range, card.fog, card.fog_range.x));
    return out;
#else
#ifdef GRID_CARD_ONE_LIGHTING
    // One call of Bevy's lighting for both cases (issue 102): the code, and so
    // the registers, of the whole lighting function exist once in the shader.
    let L = lights.directional_lights[sun].direction_to_light;
    let N = normalize(n + L * card.lighting.x);
    if brightest > 0.0 {
        pbr.N = N;
        pbr.world_normal = N;
        pbr.material.reflectance = vec3(0.0);
    }
    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr);
    if brightest > 0.0 {
#else
    if brightest > 0.0 {
        let L = lights.directional_lights[sun].direction_to_light;
        let N = normalize(n + L * card.lighting.x);
        pbr.N = N;
        pbr.world_normal = N;
        pbr.material.reflectance = vec3(0.0);
        var out: FragmentOutput;
        out.color = apply_pbr_lighting(pbr);
#endif
        // sat(N.L + density) in place of Bevy's sat(N.L), for the sun.
        let ndotl = dot(N, L);
        let lift = saturate(ndotl + card.lighting.y) - saturate(ndotl);
        var shadow = 1.0;
        if (pbr.flags & MESH_FLAGS_SHADOW_RECEIVER_BIT) != 0u
                && (lights.directional_lights[sun].flags & DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT) != 0u {
            let view_z = dot(vec4(
                view.view_from_world[0].z,
                view.view_from_world[1].z,
                view.view_from_world[2].z,
                view.view_from_world[3].z
            ), pbr.world_position);
            shadow = fetch_directional_shadow(sun, pbr.world_position, pbr.world_normal, view_z, pbr.frag_coord.xy);
        }
        let added = pbr.material.base_color.rgb / 3.14159265 * lights.directional_lights[sun].color.rgb
            * lift * shadow * view.exposure * (1.0 - lights.authored_night.sun.w);
        out.color = vec4(out.color.rgb + added, out.color.a);
#ifndef GRID_CARD_ONE_LIGHTING
        out.color = main_pass_post_lighting_processing(pbr, faded(vec4(mix(out.color.rgb, day.rgb, day.w), out.color.a), range, card.fog, card.fog_range.x));
        return out;
#endif
    }
#ifndef GRID_CARD_ONE_LIGHTING
    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr);
#endif
    out.color = main_pass_post_lighting_processing(pbr, faded(vec4(mix(out.color.rgb, day.rgb, day.w), out.color.a), range, card.fog, card.fog_range.x));
    return out;
#endif  // GRID_CARD_FLAT
#endif  // GRID_TREE_DAY_ONLY
}
#endif
