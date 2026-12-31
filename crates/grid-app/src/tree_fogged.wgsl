// A full tree or a forest sheet (tree_foliage_x1_shadowed.cg.fp,
// tree_facing_x1_shadowed.cg.fp, tree_trunk_x1_shadowed.cg.fp,
// tree_sheet_shadowed.cg.fp): the original's light and fog. A night takes the
// engine's lighting, which night_lights.wgsl replaces.
#import bevy_pbr::{mesh_view_bindings::view, pbr_bindings, pbr_types}
#ifdef PREPASS_PIPELINE
#import bevy_pbr::{
    prepass_io::{VertexOutput, FragmentOutput},
    pbr_prepass_functions::calculate_motion_vector,
}
#else
#import bevy_pbr::{
    forward_io::{VertexOutput, FragmentOutput},
    mesh_functions::get_world_from_local,
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{alpha_discard, apply_pbr_lighting, main_pass_post_lighting_processing},
}
#import grid::tree_fog::{Light, day_lit, day_share, faded, retinted, sun_visibility, tree_shade}
#endif
#ifdef VISIBILITY_RANGE_DITHER
#import bevy_pbr::pbr_functions::visibility_range_dither
#endif

struct Tree {
#ifdef PREPASS_PIPELINE
    light: array<vec4<f32>, 4>,
#else
    light: Light,
#endif
    // fogColour and fogParams.w, the cap; a display value.
    fog: vec4<f32>,
    // x: fogParams.z, one over the distance.
    range: vec4<f32>,
    // LightWrap, InvFoliageDensity, kind (0 foliage, 1 facing, 2 sheet, 3 trunk), 1 with
    // a normal map.
    surface: vec4<f32>,
    // The alpha a leaf's shadow is cut at, the sun a trunk keeps under leaves.
    shadow: vec4<f32>,
}
@group(#{MATERIAL_BIND_GROUP}) @binding(100) var<uniform> tree: Tree;

// tree_facing*.cg.fp reads both of its textures one mip sharper (`texldb`, -1).
fn leaf_bias() -> f32 {
    return view.mip_bias - select(0.0, 1.0, tree.surface.z == 1.0);
}

fn leaf(uv: vec2<f32>) -> vec4<f32> {
    return pbr_bindings::material.base_color
        * textureSampleBias(pbr_bindings::base_color_texture, pbr_bindings::base_color_sampler, uv, leaf_bias());
}

#ifdef PREPASS_PIPELINE
// The depth and motion passes keep the texels the colour pass draws. The sun's
// shadow pass, whose view has no perspective, has a cut of its own.
fn cut(in: VertexOutput) {
#ifdef VERTEX_UVS_A
    let mode = pbr_bindings::material.flags & pbr_types::STANDARD_MATERIAL_FLAGS_ALPHA_MODE_RESERVED_BITS;
    var alpha = leaf(in.uv).a;
    var least = pbr_bindings::material.alpha_cutoff;
    if view.clip_from_view[3].w == 1.0 {
        alpha = pbr_bindings::material.base_color.a
            * textureSampleBias(pbr_bindings::base_color_texture, pbr_bindings::base_color_sampler, in.uv, view.mip_bias).a;
        least = tree.shadow.x;
    }
    if alpha < least && mode == pbr_types::STANDARD_MATERIAL_FLAGS_ALPHA_MODE_MASK {
        discard;
    }
#endif
}

#ifdef PREPASS_FRAGMENT
@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
#ifdef VISIBILITY_RANGE_DITHER
    visibility_range_dither(in.position, in.visibility_range_dither);
#endif
    cut(in);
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
    cut(in);
}
#endif
#else
@group(#{MATERIAL_BIND_GROUP}) @binding(101) var normals: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(102) var normals_sampler: sampler;

// What the trunk programs take for the normal (TEXCOORD1): the mesh's second
// texture coordinate. It is zero on most trunks, which so meet the sun head on
// from every side, and is not of length one on the others.
fn trunk_normal(in: VertexOutput) -> vec3<f32> {
#ifdef VERTEX_UVS_B
    let world = get_world_from_local(in.instance_index);
    return normalize(world[0].xyz) * in.uv_b.x + normalize(world[1].xyz) * in.uv_b.y;
#else
    return vec3(0.0);
#endif
}

// `nrm`: zero stays zero.
fn unit(v: vec3<f32>) -> vec3<f32> {
    return v / max(length(v), 1.0e-6);
}

// N.L of the bent and mapped normal. The vertex programs turn the sun into a
// frame about the normal, level across it; a leaf turned to the eye takes the
// direction to the eye there. Neither side of a leaf is turned over.
fn sun_cosine(in: VertexOutput) -> f32 {
    let L = tree.light.direction.xyz;
    let trunk = tree.surface.z > 2.5;
    var n = normalize(in.world_normal);
    if trunk {
        n = trunk_normal(in);
    }
    let bent = unit(n + L * tree.surface.x);
    if tree.surface.w < 0.5 && !trunk {
        return dot(bent, L);
    }
    let across = select(n, normalize(view.world_position - in.world_position.xyz), tree.surface.z == 1.0);
    let T = cross(across, vec3(0.0, 1.0, 0.0));
    let B = cross(T, across);
    let sun = unit(vec3(dot(T, L), dot(B, L), dot(bent, L)));
    if tree.surface.w < 0.5 {
        return sun.z;
    }
#ifdef VERTEX_UVS_A
    let mapped = textureSampleBias(normals, normals_sampler, in.uv, leaf_bias()).xyz * 2.0 - 1.0;
    return dot(mapped, sun);
#else
    return sun.z;
#endif
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
#ifdef VISIBILITY_RANGE_DITHER
    visibility_range_dither(in.position, in.visibility_range_dither);
#endif
    var pbr = pbr_input_from_standard_material(in, is_front);
#ifdef VERTEX_UVS_A
    if tree.surface.z == 1.0 {
        pbr.material.base_color = leaf(in.uv);
#ifdef VERTEX_COLORS
        pbr.material.base_color *= in.color;
#endif
    }
#endif
    pbr.material.base_color = alpha_discard(pbr.material, pbr.material.base_color);
#ifdef VERTEX_COLORS
    pbr.material.base_color = vec4(retinted(pbr.material.base_color.rgb, in.color.rgb), pbr.material.base_color.a);
#endif
    let range = distance(pbr.world_position.xyz, view.world_position);
    var out: FragmentOutput;
#ifdef GRID_TREE_DAY
    // Sampled outside of any branch, as derivatives need it.
    let cosine = sun_cosine(in);
    let share = day_share(tree.light);
    // Trunks read the sun's shadow always, leaves only with the lamps on, when
    // the original binds its other programs; by day a leaf takes its tree's shade.
    // Under the leaves of the whole crown a trunk keeps a part of the sun.
    var visible = tree_shade(in.instance_index);
    if tree.surface.z > 2.5 || (tree.surface.z < 1.5 && share < 1.0) {
        let mapped = sun_visibility(pbr);
        visible = select(mapped, mix(mapped, visible * mix(tree.shadow.y, 1.0, mapped), share), tree.surface.z > 2.5);
    }
    let day = day_lit(pbr.material.base_color.rgb, tree.light, cosine, tree.surface.y,
        mix(1.0, visible, tree.light.sun.w));
#ifdef GRID_TREE_NIGHT
    out.color = vec4(day, pbr.material.base_color.a);
    if share < 1.0 {
        let night = apply_pbr_lighting(pbr);
        out.color = vec4(mix(night.rgb, day, share), night.a);
    }
#else
    out.color = vec4(day, pbr.material.base_color.a);
#endif
#else
    out.color = apply_pbr_lighting(pbr);
#endif
    out.color = main_pass_post_lighting_processing(pbr, faded(out.color, range, tree.fog, tree.range.x));
    return out;
}
#endif
