#ifdef GRID_STATIC_SCENERY_CHEAP
#import grid::static_scenery_cheap::{LoadingLight, cheap_diffuse, cheap_irradiance, cheap_output}
#endif
#ifdef OBJECT_COVERAGE_QUARTER
#import bevy_pbr::pbr_bindings::material
#import grid::object_cutout::{camera_mesh_alpha, CAMERA_CUTOUT}
#ifdef GRID_RAW_TRIAL
#import grid::object_cutout::{camera_mesh_alpha_safe, camera_mesh_extremes}
#endif
#endif
#ifdef GRID_OBJECT_SAMPLE_RAIL
#import grid::object_samples::{ObjectSampleOutput, object_sample_output}
#endif
#ifdef GRID_SOURCE_NIGHT
#import grid::night_lights_vehicle::view_projected_rgb
#endif

// Forward raw4x / strict-quarter1x coverage adaptation. PBR RGB follows pinned Bevy0.19.1.
#import bevy_pbr::{
    forward_io::{VertexOutput, FragmentOutput},
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
    mesh_types::MESH_FLAGS_SHADOW_RECEIVER_BIT,
    mesh_view_bindings::{view, lights},
    mesh_view_types::DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT,
    pbr_types::{PbrInput, STANDARD_MATERIAL_FLAGS_FOG_ENABLED_BIT, STANDARD_MATERIAL_FLAGS_UNLIT_BIT},
    shadows::fetch_directional_shadow,
    decal::clustered::apply_decals,
}
#import bevy_render::color_operations as mesh_colour

struct Terms {
    sun: vec4<f32>,
    direction: vec4<f32>,
    ambient: vec4<f32>,
    back: vec4<f32>,
    specular: vec4<f32>,
    specular_direction: vec4<f32>,
    lobe: vec4<f32>,
    fog: vec4<f32>,
    controls: vec4<f32>,
    environment: vec4<f32>,
    night: vec4<f32>,
}

@group(#{MATERIAL_BIND_GROUP}) @binding(101) var<uniform> authored_light: Terms;

#ifdef GRID_SHARED_TIMELINE
// The timeline sample shared with the mapped ornaments (mapped_ornament.rs
// TimelineLight). extra: 1/fog distance, emissive time. flags: applied,
// fog seen, phong seen.
struct TimelineLight {
    sun: vec4<f32>,
    direction: vec4<f32>,
    ambient: vec4<f32>,
    back: vec4<f32>,
    specular: vec4<f32>,
    specular_direction: vec4<f32>,
    fog: vec4<f32>,
    extra: vec4<f32>,
    flags: vec4<f32>,
}
@group(#{MATERIAL_BIND_GROUP}) @binding(113) var<storage, read> timeline: TimelineLight;
#endif

// The authored terms with the shared timeline sample applied, exactly as
// Terms::apply_timeline would write them into the material.
var<private> light: Terms;
fn timeline_terms() -> Terms {
    var terms = authored_light;
#ifdef GRID_SHARED_TIMELINE
    if timeline.flags.x > 0.5 {
        terms.night.y = timeline.extra.y;
        terms.sun = timeline.sun;
        terms.back = timeline.back;
        terms.ambient = timeline.ambient;
        terms.direction = timeline.direction;
        if timeline.flags.y > 0.5 {
            terms.fog = timeline.fog;
            terms.controls.x = timeline.extra.x;
        }
        if timeline.flags.z > 0.5 {
            terms.specular = timeline.specular;
            terms.specular_direction = timeline.specular_direction;
        }
    }
#endif
    return terms;
}
@group(#{MATERIAL_BIND_GROUP}) @binding(102) var specular_map: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(103) var specular_sampler: sampler;

fn mesh_sun_visibility(surface: PbrInput) -> f32 {
    if lights.n_directional_lights > 0u
        && (surface.flags & MESH_FLAGS_SHADOW_RECEIVER_BIT) != 0u
        && (lights.directional_lights[0].flags & DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT) != 0u {
        let depth = (view.view_from_world * surface.world_position).z;
        return fetch_directional_shadow(0u, surface.world_position, surface.world_normal,
                                        depth, surface.frag_coord.xy);
    }
    return 1.0;
}

#ifdef GRID_STATIC_SCENERY_CHEAP
@group(#{MATERIAL_BIND_GROUP}) @binding(104) var<uniform> loading: LoadingLight;
#endif

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool)
#ifdef GRID_OBJECT_SAMPLE_RAIL
    -> ObjectSampleOutput
#else
    -> FragmentOutput
#endif
{
    light = timeline_terms();
#ifdef GRID_STATIC_SCENERY_CHEAP
    let diffuse = cheap_diffuse(in.uv);
    let normal = select(-in.world_normal, in.world_normal, is_front);
    let lobe = cheap_irradiance(loading, normal);
    let rgb = lobe[0] + lobe[1] * loading.ambient.w;
    return cheap_output(mesh_colour::linear_to_srgb(max(diffuse.rgb, vec3f(0.0))) * rgb, diffuse.a);
#else
#ifdef VISIBILITY_RANGE_DITHER
    // Ornament level fades (ornament_lod.rs), as Bevy's own fragments do.
    pbr_functions::visibility_range_dither(in.position, in.visibility_range_dither);
#endif
    // Specialize removes ONLY ALPHA_TO_COVERAGE remap define; hardware A2C stays on.
    var pbr = pbr_input_from_standard_material(in, is_front);
    var raw_alpha = pbr.material.base_color.a;
    // Explicit source-colour GREATER0; do not call Opaque/Mask alpha_discard.
#ifdef OBJECT_COVERAGE_QUARTER
#ifdef VERTEX_UVS_A
#ifdef STANDARD_MATERIAL_BASE_COLOR_UV_B
    let source_uv = in.uv_b;
#else
    let source_uv = in.uv;
#endif
#ifdef GRID_RAW_TRIAL
    // Row 903: parts of this shader in turn (hide_materials.rs raw_safe, raw_flat, raw_solid, raw_mark).
    let trial = u32(timeline.extra.w);
    if (trial & 1u) != 0u {
        raw_alpha = material.base_color.a * camera_mesh_alpha_safe(source_uv, in.position.w);
    } else {
        raw_alpha = material.base_color.a * camera_mesh_alpha(source_uv, in.position.w);
    }
    if (trial & 4u) != 0u { raw_alpha = max(raw_alpha, 1.0); }
#else
    raw_alpha = material.base_color.a * camera_mesh_alpha(source_uv, in.position.w);
#endif
#ifdef VERTEX_COLORS
    raw_alpha *= in.color.a;
#endif
#endif
#ifndef GRID_OBJECT_SAMPLE_RAIL
    if raw_alpha <= CAMERA_CUTOUT { discard; }
#endif
#else
    if raw_alpha <= 0.0 { discard; }
#endif
#ifdef GRID_RAW_DECALS
    apply_decals(&pbr);
#endif
    var out: FragmentOutput;
#ifndef GRID_AUTHORED_ONLY
    let unlit = (pbr.material.flags & STANDARD_MATERIAL_FLAGS_UNLIT_BIT) != 0u;
    var need_standard = true;
#ifdef DRIG_AUTHORED_RAIL
#ifdef VERTEX_UVS_A
    // At full authored weight the mix below replaces all of the standard
    // lighting. Coverage still comes from raw_alpha, even on fogged rails.
    need_standard = unlit || light.direction.w != 1.0;
#endif
#endif
#ifdef GRID_RAW_TRIAL
#ifdef OBJECT_COVERAGE_QUARTER
#ifdef VERTEX_UVS_A
    if (trial & 10u) != 0u {
        out.color = vec4f(0.3 * pbr.material.base_color.rgb, raw_alpha);
        if (trial & 8u) != 0u {
            let far = camera_mesh_extremes(source_uv, in.position.w);
            var mark = vec3f(0.0);
            if far.y > 1.0 { mark = vec3f(0.0, 0.0, 4.0); }
            if far.x < 0.25 { mark = vec3f(0.0, 4.0, 0.0); }
            if far.x < 0.01 && far.x > 0.0 { mark = vec3f(4.0, 0.0, 4.0); }
            if far.x <= 0.0 { mark = vec3f(4.0, 0.0, 0.0); }
            out.color = vec4f(mark, 1.0);
        }
#ifdef GRID_OBJECT_SAMPLE_RAIL
        return object_sample_output(out.color);
#else
        return out;
#endif
    }
#endif
#endif
#endif
    if need_standard {
        if unlit {
            out.color = pbr.material.base_color;
        } else {
#ifdef GRID_RAW_TRIAL
            if (u32(timeline.extra.w) & 64u) != 0u { out.color = pbr.material.base_color; }
            else { out.color = apply_pbr_lighting(pbr); }
#else
            out.color = apply_pbr_lighting(pbr);
#endif
        }
        out.color = main_pass_post_lighting_processing(pbr, out.color);
    }
#endif
#ifdef VERTEX_UVS_A
#ifndef GRID_AUTHORED_ONLY
    if light.direction.w > 0.0 && !unlit
#endif
    {
        let normal = select(-in.world_normal, in.world_normal, is_front);
        let angle = dot(normal, light.direction.xyz);
#ifdef GRID_RAW_TRIAL
        var visibility = 1.0;
        if (u32(timeline.extra.w) & 16u) == 0u { visibility = mesh_sun_visibility(pbr); }
#else
        let visibility = mesh_sun_visibility(pbr);
#endif
        let direct = light.sun.rgb * saturate(angle) * mix(1.0, visibility, light.sun.w);
        let fill = light.controls.z * (light.ambient.rgb + light.back.rgb * (0.5 * (1.0 - angle)));
#ifdef GRID_RAW_TRIAL
        var specular = 0.0;
        if (u32(timeline.extra.w) & 32u) == 0u { specular = textureSample(specular_map, specular_sampler, in.uv).g * light.lobe.w; }
#else
        let specular = textureSample(specular_map, specular_sampler, in.uv).g * light.lobe.w;
#endif
        let reflected = reflect(-pbr.V, normal);
        let highlight = light.specular.rgb * light.lobe.z * specular * visibility
            * pow(saturate(dot(reflected, light.specular_direction.xyz)), mix(light.lobe.x, light.lobe.y, specular));
        let albedo = mesh_colour::linear_to_srgb(max(pbr.material.base_color.rgb, vec3(0.0)));
        let range = distance(pbr.world_position.xyz, view.world_position.xyz);
        let haze = saturate((range - 30.0) * light.controls.x) * light.fog.w;
        var lit_by = direct + fill;
#ifdef GRID_SOURCE_NIGHT
        lit_by += view_projected_rgb(in.position.xy, in.world_position, in.world_normal);
#endif
        let colour = mix(albedo * lit_by + highlight, light.fog.rgb, haze);
        pbr.material.flags &= ~STANDARD_MATERIAL_FLAGS_FOG_ENABLED_BIT;
        let lit = main_pass_post_lighting_processing(pbr, vec4(mesh_colour::srgb_to_linear(max(colour, vec3(0.0))), raw_alpha));
#ifdef GRID_AUTHORED_ONLY
        out.color = lit;
#else
        out.color = mix(out.color, lit, light.direction.w);
#endif
    }
#endif
    // Guard excludes PREMULTIPLY_ALPHA. Keep coverage independent of fog/post alpha.
    out.color.a = raw_alpha;
#ifdef GRID_OBJECT_SAMPLE_RAIL
    return object_sample_output(out.color);
#else
    return out;
#endif
#endif
}
