// Independently expressed source layer arithmetic; Bevy provides lighting.
#import bevy_pbr::{
    pbr_fragment::pbr_input_from_standard_material,
    mesh_view_bindings::view,
}
#ifdef BINDLESS
#import bevy_pbr::mesh_bindings::mesh
#import bevy_render::bindless::{bindless_samplers_filtering, bindless_textures_2d, bindless_textures_2d_array}
#endif
#ifdef PREPASS_PIPELINE
#import bevy_pbr::{prepass_io::{VertexOutput, FragmentOutput}, pbr_deferred_functions::deferred_output}
#else
#import bevy_pbr::{forward_io::{VertexOutput, FragmentOutput}, pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing}}
#import bevy_pbr::{pbr_types::{PbrInput, STANDARD_MATERIAL_FLAGS_FOG_ENABLED_BIT}, mesh_view_bindings::lights, mesh_types::MESH_FLAGS_SHADOW_RECEIVER_BIT, mesh_view_types::DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT, shadows::fetch_directional_shadow}
#ifdef GRID_SOURCE_NIGHT
#import grid::night_lights_vehicle::view_projected_rgb
#endif
#ifdef GRID_ROAD_SUN_SHADOW_ONCE
#import bevy_pbr::pbr_functions::{grid_sun_shadow_light, grid_sun_shadow}
#endif
#endif
struct SurfaceUniforms {
    scales: vec4<f32>,
    controls: vec4<f32>,
    skid_colour: vec4<f32>,
    skid_colour2: vec4<f32>,
    dry_ground: vec4<f32>,
    sampling: vec4<f32>,
    rgb_filter: vec4<f32>,
    phong: vec4<f32>,
    phong_light: vec4<f32>,
    phong_direction: vec4<f32>,
    infield_sun: vec4<f32>,
    infield_back: vec4<f32>,
    infield_ambient: vec4<f32>,
    infield_direction: vec4<f32>,
    infield_specular: vec4<f32>,
    infield_specular_direction: vec4<f32>,
    infield_fog: vec4<f32>,
    reflection_scales: vec4<f32>,
}
#ifdef BINDLESS
// One index per binding 100..117 of SurfaceBindings (track_surface.rs).
struct SurfaceIndices {
    first: u32,
    first_sampler: u32,
    second: u32,
    second_sampler: u32,
    macro_map: u32,
    macro_sampler: u32,
    skids: u32,
    skid_sampler: u32,
    data: u32,
    normal: u32,
    normal_sampler: u32,
    ao_atlas: u32,
    ao_volumes: u32,
    infield: u32,
    reflection: u32,
    reflection_sampler: u32,
    screen_ao: u32,
    screen_ao_sampler: u32,
}
@group(#{MATERIAL_BIND_GROUP}) @binding(120) var<storage> surface_indices: array<SurfaceIndices>;
@group(#{MATERIAL_BIND_GROUP}) @binding(121) var<storage> surface_data: array<SurfaceUniforms>;
// fragment() sets these first.
var<private> slots: SurfaceIndices;
var<private> surface: SurfaceUniforms;
#else
@group(#{MATERIAL_BIND_GROUP}) @binding(100) var first: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(101) var first_sampler: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(102) var second: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(103) var second_sampler: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(104) var macro_map: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(105) var macro_sampler: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(106) var skids: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(107) var skid_sampler: sampler;
#ifdef GRID_TRACK_SAVED_REFLECTION
@group(#{MATERIAL_BIND_GROUP}) @binding(114) var saved_reflection: texture_2d<f32>;
#ifndef GRID_LOAD_REFLECTION
@group(#{MATERIAL_BIND_GROUP}) @binding(115) var saved_reflection_sampler: sampler;
#endif
#endif
#ifdef GRID_TRACK_SCREEN_AO
@group(#{MATERIAL_BIND_GROUP}) @binding(116) var screen_ao: texture_2d<f32>;
#ifndef GRID_LOAD_CONTACT
@group(#{MATERIAL_BIND_GROUP}) @binding(117) var screen_ao_sampler: sampler;
#endif
#endif
@group(#{MATERIAL_BIND_GROUP}) @binding(108) var<uniform> surface: SurfaceUniforms;
#endif
// The infield lighting terms after the shared timeline sample is applied
// (track_surface.rs SharedInfieldLight). Each material keeps its own
// specular scale and its own weight sign, which follows its colour maps.
struct InfieldTerms {
    sun: vec4<f32>,
    back: vec4<f32>,
    ambient: vec4<f32>,
    direction: vec4<f32>,
    specular: vec4<f32>,
    specular_direction: vec4<f32>,
    fog: vec4<f32>,
}
#ifdef GRID_SHARED_INFIELD
struct SharedInfield {
    sun: vec4<f32>,
    back: vec4<f32>,
    ambient: vec4<f32>,
    direction: vec4<f32>,
    specular: vec4<f32>,
    specular_direction: vec4<f32>,
    fog: vec4<f32>,
    flags: vec4<f32>,
    phong_light: vec4<f32>,
    phong_direction: vec4<f32>,
}
#ifdef BINDLESS
// Every material indexes the same shared buffer.
@group(#{MATERIAL_BIND_GROUP}) @binding(123) var<storage> surface_infield: binding_array<SharedInfield>;
var<private> shared_infield: SharedInfield;
#else
@group(#{MATERIAL_BIND_GROUP}) @binding(113) var<storage, read> shared_infield: SharedInfield;
#endif
#endif
#ifdef BINDLESS
fn sample_first(uv: vec2<f32>, bias: f32) -> vec4<f32> {
    return textureSampleBias(bindless_textures_2d[slots.first],
        bindless_samplers_filtering[slots.first_sampler], uv, bias);
}
fn sample_second(uv: vec2<f32>, bias: f32) -> vec4<f32> {
    return textureSampleBias(bindless_textures_2d[slots.second],
        bindless_samplers_filtering[slots.second_sampler], uv, bias);
}
fn sample_macro(uv: vec2<f32>, bias: f32) -> vec4<f32> {
    return textureSampleBias(bindless_textures_2d[slots.macro_map],
        bindless_samplers_filtering[slots.macro_sampler], uv, bias);
}
fn sample_skids(uv: vec2<f32>, bias: f32) -> vec4<f32> {
    return textureSampleBias(bindless_textures_2d[slots.skids],
        bindless_samplers_filtering[slots.skid_sampler], uv, bias);
}
#else
fn sample_first(uv: vec2<f32>, bias: f32) -> vec4<f32> {
    return textureSampleBias(first, first_sampler, uv, bias);
}
fn sample_second(uv: vec2<f32>, bias: f32) -> vec4<f32> {
    return textureSampleBias(second, second_sampler, uv, bias);
}
fn sample_macro(uv: vec2<f32>, bias: f32) -> vec4<f32> {
    return textureSampleBias(macro_map, macro_sampler, uv, bias);
}
fn sample_skids(uv: vec2<f32>, bias: f32) -> vec4<f32> {
    return textureSampleBias(skids, skid_sampler, uv, bias);
}
#endif
var<private> infield: InfieldTerms;
fn infield_terms() -> InfieldTerms {
    var terms = InfieldTerms(surface.infield_sun, surface.infield_back, surface.infield_ambient,
        surface.infield_direction, surface.infield_specular, surface.infield_specular_direction,
        surface.infield_fog);
#ifdef GRID_SHARED_INFIELD
    if shared_infield.flags.x > 0.5 && surface.infield_direction.w > 0.0 {
        terms.sun = shared_infield.sun;
        terms.back = shared_infield.back;
        terms.ambient = shared_infield.ambient;
        terms.direction = vec4(shared_infield.direction.xyz,
            select(shared_infield.direction.w, 1.0, surface.rgb_filter.z > 0.0));
        terms.specular = vec4(shared_infield.specular.rgb, surface.infield_specular.w);
        terms.specular_direction = shared_infield.specular_direction;
        terms.fog = shared_infield.fog;
    }
#endif
    return terms;
}
// The source lobe colour and direction of the timeline sample. With the
// shared buffer they come from INFIELD_LIGHT once a sample set them (w = 1);
// each material keeps its own lobe weight (`phong_light.w`).
fn phong_colour() -> vec3<f32> {
#ifdef GRID_SHARED_INFIELD
    if shared_infield.phong_light.w > 0.5 {
        return shared_infield.phong_light.rgb;
    }
#endif
    return surface.phong_light.rgb;
}
fn phong_direction() -> vec3<f32> {
#ifdef GRID_SHARED_INFIELD
    if shared_infield.phong_direction.w > 0.5 {
        return shared_infield.phong_direction.xyz;
    }
#endif
    return surface.phong_direction.xyz;
}
#ifdef GRID_TRACK_SOURCE_NORMAL
#ifndef BINDLESS
@group(#{MATERIAL_BIND_GROUP}) @binding(109) var source_normal: texture_2d<f32>;
#ifdef GRID_TRACK_NORMAL_SAMPLER
@group(#{MATERIAL_BIND_GROUP}) @binding(110) var normal_sampler: sampler;
#endif
#endif
#ifdef GRID_TRACK_NORMAL_SAMPLER
#ifdef BINDLESS
fn sample_normal(uv: vec2<f32>, bias: f32) -> vec4<f32> {
    return textureSampleBias(bindless_textures_2d[slots.normal],
        bindless_samplers_filtering[slots.normal_sampler], uv, bias);
}
#else
fn sample_normal(uv: vec2<f32>, bias: f32) -> vec4<f32> {
    return textureSampleBias(source_normal, normal_sampler, uv, bias);
}
#endif
#else
#ifdef BINDLESS
fn sample_normal_first(uv: vec2<f32>, bias: f32) -> vec4<f32> {
    return textureSampleBias(bindless_textures_2d[slots.normal],
        bindless_samplers_filtering[slots.first_sampler], uv, bias);
}
fn sample_normal_macro(uv: vec2<f32>, bias: f32) -> vec4<f32> {
    return textureSampleBias(bindless_textures_2d[slots.normal],
        bindless_samplers_filtering[slots.macro_sampler], uv, bias);
}
#else
fn sample_normal_first(uv: vec2<f32>, bias: f32) -> vec4<f32> {
    return textureSampleBias(source_normal, first_sampler, uv, bias);
}
fn sample_normal_macro(uv: vec2<f32>, bias: f32) -> vec4<f32> {
    return textureSampleBias(source_normal, macro_sampler, uv, bias);
}
#endif
#endif
#endif

fn to_display(c: vec3<f32>) -> vec3<f32> {
    let rgb = max(c, vec3(0.0));
    return select(1.055 * pow(rgb, vec3(1.0 / 2.4)) - 0.055, rgb * 12.92, rgb <= vec3(0.0031308));
}

fn to_linear(c: vec3<f32>) -> vec3<f32> {
    return select(pow(max((c + 0.055) / 1.055, vec3(0.0)), vec3(2.4)), c / 12.92, c <= vec3(0.04045));
}

#ifdef GRID_TRACK_DYNAMIC_AO
struct VehicleAoVolume {
    u: vec4<f32>,
    v: vec4<f32>,
    height: vec4<f32>,
    controls: vec4<f32>,
    fade_ts: vec4<f32>,
    fade_bytes: vec4<u32>,
}
// `strips`: where strip 0 starts in x and z, and strips per metre. `columns`
// and `rows`: for 32 strips along x and 32 along z a bit per car that reaches
// into the strip, four strips in a vector.
struct VehicleAoVolumes {
    items: array<VehicleAoVolume, 20>,
    strips: vec4<f32>,
    columns: array<vec4<u32>, 8>,
    rows: array<vec4<u32>, 8>,
}
#ifdef BINDLESS
@group(#{MATERIAL_BIND_GROUP}) @binding(122) var<storage> surface_ao_volumes: binding_array<VehicleAoVolumes>;
#else
@group(#{MATERIAL_BIND_GROUP}) @binding(111) var dynamic_ao_atlas: texture_2d_array<f32>;
#ifdef GRID_ROAD_AO_UNIFORM
@group(#{MATERIAL_BIND_GROUP}) @binding(112) var<uniform> dynamic_ao_volumes: VehicleAoVolumes;
#else
@group(#{MATERIAL_BIND_GROUP}) @binding(112) var<storage, read> dynamic_ao_volumes: VehicleAoVolumes;
#endif
#endif

// Bilinear clamp on a 2x4 texture. Only the two outer rows can darken;
// both interior rows stay white even when a wheel is displaced.
fn vehicle_fade(uv: vec2<f32>, bytes: u32) -> f32 {
    if bytes == 0xffffffffu {
        return 1.0;
    }
    let outer = unpack4x8unorm(bytes);
    let p = clamp(uv * vec2f(2.0, 4.0) - 0.5, vec2f(0.0), vec2f(1.0, 3.0));
    return 1.0 + (mix(outer.x, outer.y, p.x) - 1.0) * saturate(1.0 - p.y)
               + (mix(outer.z, outer.w, p.x) - 1.0) * saturate(p.y - 2.0);
}

// The cars whose box may hold the point: those in both of its strips.
fn vehicle_ao_cars(world_position: vec4<f32>) -> u32 {
#ifdef BINDLESS
    let strips = surface_ao_volumes[slots.ao_volumes].strips;
#else
    let strips = dynamic_ao_volumes.strips;
#endif
    let cell = (world_position.xz - strips.xy) * strips.zw;
    if any(cell < vec2(0.0)) || any(cell >= vec2(32.0)) {
        return 0u;
    }
    let at = vec2<u32>(cell);
#ifdef BINDLESS
    return surface_ao_volumes[slots.ao_volumes].columns[at.x >> 2u][at.x & 3u]
        & surface_ao_volumes[slots.ao_volumes].rows[at.y >> 2u][at.y & 3u];
#else
    return dynamic_ao_volumes.columns[at.x >> 2u][at.x & 3u] & dynamic_ao_volumes.rows[at.y >> 2u][at.y & 3u];
#endif
}

fn vehicle_ao_of(i: u32, world_position: vec4<f32>) -> f32 {
#ifdef BINDLESS
    let inset = 0.5 / vec2<f32>(textureDimensions(bindless_textures_2d_array[slots.ao_atlas]));
#else
    let inset = 0.5 / vec2<f32>(textureDimensions(dynamic_ao_atlas));
#endif
#ifdef BINDLESS
    let volume = surface_ao_volumes[slots.ao_volumes].items[i];
#else
    let volume = dynamic_ao_volumes.items[i];
#endif
    if volume.controls.y > 0.0 {
        let uvh = vec3(dot(volume.u, world_position), dot(volume.v, world_position),
            dot(volume.height, world_position));
        if all(uvh >= vec3(0.0)) && all(uvh <= vec3(1.0)) {
            let uv = clamp(uvh.xy, inset, 1.0 - inset);
#ifdef BINDLESS
            let atlas = textureSampleLevel(bindless_textures_2d_array[slots.ao_atlas],
                bindless_samplers_filtering[slots.first_sampler], uv, i32(volume.controls.x), 0.0).r;
#else
            let atlas = textureSampleLevel(dynamic_ao_atlas, first_sampler, uv,
                i32(volume.controls.x), 0.0).r;
#endif
            let falloff = smoothstep(0.0, 1.0, abs(uvh.z * 2.0 - 1.0));
            let shaped = mix(pow(atlas, 1.0 + 5.0 * falloff), 1.0, falloff * falloff);
            let fade = vehicle_fade(uvh.xy * volume.fade_ts.xy + volume.fade_ts.zw, volume.fade_bytes.x);
            return mix(1.0, shaped, volume.controls.y * fade);
        }
    }
    return 1.0;
}

fn vehicle_ao(world_position: vec4<f32>) -> f32 {
    var result = 1.0;
#ifdef GRID_ROAD_AO_SLOTS
    // Every slot for every pixel, the former loop, for comparisons.
    for (var i = 0u; i < 20u; i += 1u) {
        result *= vehicle_ao_of(i, world_position);
    }
#else
    var cars = vehicle_ao_cars(world_position);
    while cars != 0u {
        result *= vehicle_ao_of(firstTrailingBit(cars), world_position);
        cars &= cars - 1u;
    }
#endif
    return result;
}
#endif

// Issue 102 research (GRID_ROAD_DROP, track_surface.rs): features compiled
// out to measure their Mali cost and their effect on the picture. Never set
// by default.
#ifdef GRID_ROAD_DROP_SPECULAR
const ROAD_SPECULAR: bool = false;
#else
const ROAD_SPECULAR: bool = true;
#endif

// Independently authored dry response confined to the audited ground band.
// Source RGB/alpha, road/line texels and the existing layer blend are preserved.
fn ground_weight(code: f32, uv: vec2<f32>) -> f32 {
    if code > 1.5 {
        return 1.0 - smoothstep(0.60, 0.70, fract(uv.x));
    }
    return code;
}

#ifndef PREPASS_PIPELINE
fn phong_lobe(pbr: PbrInput, direction: vec3<f32>) -> f32 {
    let I = normalize(pbr.world_position.xyz - view.world_position);
    let i_n = dot(I, pbr.N);
    let fresnel = mix(surface.phong.y, surface.phong.z, saturate(pow(max(1.0 + i_n, 0.0), surface.phong.w)));
    let reflected = I - 2.0 * i_n * pbr.N;
    return pow(saturate(dot(reflected, direction)), surface.phong.x) * fresnel;
}

#ifdef GRID_ROAD_SUN_SHADOW_ONCE
fn infield_colour(pbr: PbrInput, albedo: vec3<f32>, alpha: f32, ao: f32, shadow: f32) -> vec3<f32> {
    let direction = infield.direction.xyz;
#else
fn infield_colour(pbr: PbrInput, albedo: vec3<f32>, alpha: f32, ao: f32) -> vec3<f32> {
    let direction = infield.direction.xyz;
    var shadow = 1.0;
    if (pbr.flags & MESH_FLAGS_SHADOW_RECEIVER_BIT) != 0u {
        for (var i = 0u; i < lights.n_directional_lights; i += 1u) {
            let light = lights.directional_lights[i];
            if dot(light.direction_to_light, direction) > 0.999
                && (light.flags & DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT) != 0u {
                let z = (view.view_from_world * pbr.world_position).z;
                shadow = road_sun_visibility(i, pbr.world_position, pbr.world_normal, z, pbr.frag_coord.xy);
                break;
            }
        }
    }
#endif
    let cosine = dot(pbr.N, direction);
    let visibility = mix(1.0, shadow, infield.sun.w);
    let sun = infield.sun.rgb * saturate(cosine) * visibility;
    let back = infield.back.rgb * (0.5 * (1.0 - cosine));
    var highlight = vec3(0.0);
    if ROAD_SPECULAR && surface.phong.x > 0.0 && surface.phong.z > 0.0 {
        let lobe = phong_lobe(pbr, infield.specular_direction.xyz);
        highlight = lobe * infield.specular.rgb * alpha * infield.specular.w * visibility;
    }
    var light = sun + back + infield.ambient.rgb;
#ifdef GRID_SOURCE_NIGHT
    light += view_projected_rgb(pbr.frag_coord.xy, pbr.world_position, pbr.world_normal);
#endif
    return to_linear(max((albedo * light + highlight) * ao, vec3(0.0)));
}

// track_surface_simple.cg.fp (and the infield programs): the direct specular
// added to the lit albedo. I runs from the eye; `alpha` is the mixed diffuse
// alpha, `ao` the macro AO. The source's screen shadow mask becomes the sun's
// shadow map: the brightest directional light is the sun.
#ifdef GRID_ROAD_SUN_SHADOW_ONCE
fn source_specular(pbr: PbrInput, alpha: f32, ao: f32, shadow: f32) -> vec3<f32> {
#else
fn source_specular(pbr: PbrInput, alpha: f32, ao: f32) -> vec3<f32> {
#endif
    if surface.phong.z <= 0.0 {
        return vec3(0.0);
    }
    let I = normalize(pbr.world_position.xyz - view.world_position);
    let N = pbr.N;
    let i_n = dot(I, N);
    let fresnel = mix(surface.phong.y, surface.phong.z, saturate(pow(max(1.0 + i_n, 0.0), surface.phong.w)));
    let R = I - 2.0 * i_n * N;
    let lobe = pow(saturate(dot(R, phong_direction())), surface.phong.x);
#ifndef GRID_ROAD_SUN_SHADOW_ONCE
    var sun = 0u;
    var brightest = -1.0;
    for (var i = 0u; i < lights.n_directional_lights; i = i + 1u) {
        let c = lights.directional_lights[i].color.rgb;
        if max(c.r, max(c.g, c.b)) > brightest {
            brightest = max(c.r, max(c.g, c.b));
            sun = i;
        }
    }
    var shadow = 1.0;
    if brightest > 0.0 && (pbr.flags & MESH_FLAGS_SHADOW_RECEIVER_BIT) != 0u
            && (lights.directional_lights[sun].flags & DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT) != 0u {
        let view_z = dot(vec4(
            view.view_from_world[0].z,
            view.view_from_world[1].z,
            view.view_from_world[2].z,
            view.view_from_world[3].z
        ), pbr.world_position);
        shadow = fetch_directional_shadow(sun, pbr.world_position, pbr.world_normal, view_z, pbr.frag_coord.xy);
    }
#endif
    return lobe * phong_colour() * alpha * fresnel * ao * 4.0 * shadow;
}

#ifdef GRID_ROAD_SUN_SHADOW_ONCE
// Issue 102: the road fetches the sun's shadow at one site per fragment. The
// source specular, the infield sun and Bevy's directional loop each had their
// own fetch before, and each fetch compiles the whole cascade and filter code
// once more (Mali: registers and spills). A race has one directional light
// with shadow maps, the sun (scene_setup.rs); the fill light and the car
// reflection sun have none.
const ROAD_NO_LIGHT: u32 = 0xffffffffu;

// The directional light with shadow maps, or ROAD_NO_LIGHT.
fn road_shadow_light() -> u32 {
    for (var i = 0u; i < lights.n_directional_lights; i += 1u) {
        if (lights.directional_lights[i].flags & DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT) != 0u {
            return i;
        }
    }
    return ROAD_NO_LIGHT;
}

// The brightest directional light (source_specular's sun), or ROAD_NO_LIGHT.
fn road_brightest_light() -> u32 {
    var sun = ROAD_NO_LIGHT;
    var brightest = -1.0;
    for (var i = 0u; i < lights.n_directional_lights; i = i + 1u) {
        let c = lights.directional_lights[i].color.rgb;
        if max(c.r, max(c.g, c.b)) > brightest {
            brightest = max(c.r, max(c.g, c.b));
            sun = i;
        }
    }
    return select(ROAD_NO_LIGHT, sun, brightest > 0.0);
}
#endif
#endif

@fragment
fn fragment(
    in: VertexOutput, @builtin(front_facing) is_front: bool,
#ifdef GRID_TRACK_SOURCE_NORMAL
    @location(10) source_tangent: vec3<f32>,
    @location(11) source_binormal: vec3<f32>,
#endif
) -> FragmentOutput {
#ifdef BINDLESS
    slots = surface_indices[mesh[in.instance_index].material_and_lightmap_bind_group_slot & 0xffffu];
    surface = surface_data[slots.data];
#ifdef GRID_SHARED_INFIELD
    shared_infield = surface_infield[slots.infield];
#endif
#endif
    infield = infield_terms();
    var pbr = pbr_input_from_standard_material(in, is_front);
#ifdef GRID_ROAD_NO_REFLECTIVE
    // No material has a reflective base in this run (track_surface.rs):
    // its whole path compiles away (issue 102: registers on Mali).
    let reflective_base = false;
#else
    let reflective_base = surface.rgb_filter.z > 0.0 && infield.direction.w > 0.0;
#endif
    let mip_bias = select(0.0, view.mip_bias, surface.sampling.x > 0.5);
    var normal_offset = vec2(0.0);
#ifdef GRID_TRACK_SOURCE_NORMAL
#ifndef GRID_ROAD_DROP_NORMAL
    // The nonreflective source samples UV0 independently of road blend/skids.
    // DXT5nm uses A/G, with positive reconstructed Z. Both vectors are
    // authored; they can legitimately be parallel or vary independently.
    // track_infield_wsm.cg.fp reads its normal map at UV1; its UV0 is unused
    // and not finite in places.
    let normal_uv = select(in.uv, in.uv_b, surface.controls.w > 0.0);
#ifdef GRID_TRACK_NORMAL_SAMPLER
    let xy = sample_normal(normal_uv, mip_bias).ag * 2.0 - 1.0;
#else
    // Both samples occur before selection to keep implicit derivatives uniform.
    // Reflective normal and macro use the same repeat/trilinear/2× sampling.
    let ordinary_xy = sample_normal_first(normal_uv, mip_bias).ag;
    let reflective_xy = sample_normal_macro(normal_uv, mip_bias).ag;
    let xy = select(ordinary_xy, reflective_xy, reflective_base) * 2.0 - 1.0;
#endif
    normal_offset = xy;
    let nz = sqrt(max(1.0 - dot(xy, xy), 0.0));
    let mapped = source_tangent * xy.x + source_binormal * xy.y + in.world_normal * nz;
    if dot(source_tangent, source_tangent) + dot(source_binormal, source_binormal) > 1.0e-12
        && dot(mapped, mapped) > 1.0e-12 {
        pbr.N = normalize(mapped);
    }
#endif  // GRID_ROAD_DROP_NORMAL
#endif
    // track_infield_wsm.cg.fp: diffuse UVs are the world position / PScale,
    // projected along the dominant normal axis (Y wins ties, then X).
    var uv = in.uv;
    if surface.controls.w > 0.0 {
        let n = abs(pbr.world_normal);
        let p = pbr.world_position.xyz * surface.controls.w;
        let m = max(max(n.x, n.y), n.z) - 1.0e-4;
        if n.y >= m {
            uv = p.xz;
        } else if n.x >= m {
            uv = p.yz;
        } else {
            uv = p.xy;
        }
    }
    let a = sample_first(uv, mip_bias);
#ifdef GRID_ROAD_DROP_SECOND
    let b = a;
#else
    let b = sample_second(uv, mip_bias);
#endif
#ifdef GRID_ROAD_DROP_MACRO
    let macro_sample = vec4(a.rgb, 1.0);
#else
    let macro_sample = sample_macro(in.uv_b, mip_bias);
#endif
    // RGB-only speed low-pass BEFORE reconstruction. Keep original filtered alpha
    // for source F0, and leave macro colour, marks and skid weights untouched.
    var first_rgb = a.rgb;
    var second_rgb = b.rgb;
    let road_bits = u32(surface.sampling.w);
#ifndef GRID_ROAD_DROP_LOWPASS
    if surface.sampling.z > 0.0 && surface.rgb_filter.x > 0.0 {
        if (road_bits & 1u) != 0u {
            let filtered = sample_first(uv, mip_bias + surface.sampling.z).rgb;
            first_rgb = filtered;
            if surface.rgb_filter.x < 1.0 { first_rgb = mix(a.rgb, filtered, surface.rgb_filter.x); }
        }
        if (road_bits & 2u) != 0u {
            let filtered = sample_second(uv, mip_bias + surface.sampling.z).rgb;
            second_rgb = filtered;
            if surface.rgb_filter.x < 1.0 { second_rgb = mix(b.rgb, filtered, surface.rgb_filter.x); }
        }
    }
#endif  // GRID_ROAD_DROP_LOWPASS
#ifdef GRID_ROAD_DROP_SECOND
    second_rgb = first_rgb;
#endif
    let layer = vec4(mix(first_rgb, second_rgb, in.color.r), mix(a.a, b.a, in.color.r));
    // Green was limited at each vertex before interpolation, as in the source VS.
    // controls.z < 0: the material saves no macro map (no blend, no AO).
    let macro_weight = select(in.color.g, 0.0, surface.controls.z < 0.0);
    let authored_albedo = mix(layer.rgb, macro_sample.rgb, macro_weight);
    var albedo = authored_albedo;
    let infield_weight = infield.direction.w;
    if infield_weight > 0.0 {
        // The infield colour maps contain display values so their filtering and
        // layer combination precede the source lighting. Only the PBR fallback
        // converts individual samples first.
        let linear_layer = mix(to_linear(first_rgb), to_linear(second_rgb), in.color.r);
        albedo = mix(linear_layer, to_linear(macro_sample.rgb), macro_weight);
    }
#ifdef GRID_ROAD_DROP_SKIDS
    let skid_a = 0.0;
    let skid_b = 0.0;
#else
    let skid_a_uv = vec2(in.uv_b.x * surface.scales.z, in.uv_b.y * surface.scales.x) + surface.scales.w;
    let skid_b_uv = vec2(-in.uv_b.x * surface.scales.z, in.uv_b.y * surface.scales.y) + surface.controls.x;
    let skid_a = sample_skids(skid_a_uv, mip_bias).r
        * in.color.a * select(2.0, 1.0, reflective_base) * surface.controls.y;
    let skid_b = sample_skids(skid_b_uv, mip_bias).r * in.color.a * surface.controls.y;
#endif
#ifndef PREPASS_PIPELINE
    var contact = 1.0;
#ifndef GRID_ROAD_DROP_CONTACT
#ifdef GRID_TRACK_SCREEN_AO
    if lights.road_screen_owner != 0u {
        // Sample at the undistorted scene pixel, independent of reflection UVs.
#ifdef BINDLESS
        let ao_uv = road_contact_uv(in.position.xy, textureDimensions(bindless_textures_2d[slots.screen_ao]));
        contact = textureSampleLevel(bindless_textures_2d[slots.screen_ao],
            bindless_samplers_filtering[slots.screen_ao_sampler], ao_uv, 0.0).r;
#else
        let ao_uv = road_contact_uv(in.position.xy, textureDimensions(screen_ao));
#ifdef GRID_LOAD_CONTACT
        contact = road_linear_clamp(screen_ao, ao_uv).r;
#else
        contact = textureSampleLevel(screen_ao, screen_ao_sampler, ao_uv, 0.0).r;
#endif
#endif
    }
#else
#ifdef GRID_TRACK_DYNAMIC_AO
    if !reflective_base {
        contact = vehicle_ao(pbr.world_position);
    }
#endif
#endif
#endif  // GRID_ROAD_DROP_CONTACT
    if reflective_base {
        // Unlike the nonreflective road, this program has no Day lookup.
        let road = mix(mix(authored_albedo, surface.skid_colour.rgb, skid_a),
                        surface.skid_colour2.rgb, skid_b);
        let cosine = dot(pbr.N, infield.direction.xyz);
        let lighting = saturate(cosine) * infield.sun.rgb
            + (0.5 * (1.0 - cosine)) * infield.back.rgb + infield.ambient.rgb;
        let macro_ao = mix(1.0, macro_sample.a, max(surface.controls.z, 0.0));
        // The separate screen AO target modulates the light sum before fog.
        // The older direct volume approximation has a different sampling domain.
        let range = distance(pbr.world_position.xyz, view.world_position.xyz);
        let haze = saturate((range - 30.0) * infield.fog.w) * infield.ambient.w;
        var source = road * lighting * macro_ao;
#ifdef GRID_TRACK_SAVED_REFLECTION
        if lights.road_screen_owner != 0u {
            // Read the native display codes before exposure, with its integer
            // raster-center phase and tangent-space A/G normal displacement.
            let clip = view.clip_from_world * vec4(in.world_position.xyz, 1.0);
            let uv = clip.xy / clip.w * vec2(0.5, -0.5) + 0.5 - 0.5 / view.viewport.zw;
            let distorted_uv = uv + normal_offset * surface.reflection_scales.y;
#ifdef BINDLESS
            let reflected = textureSampleLevel(bindless_textures_2d[slots.reflection],
                bindless_samplers_filtering[slots.reflection_sampler], distorted_uv, 0.0).rgb;
#else
#ifdef GRID_LOAD_REFLECTION
            let reflected = road_linear_clamp(saved_reflection, distorted_uv).rgb;
#else
            let reflected = textureSampleLevel(saved_reflection, saved_reflection_sampler, distorted_uv, 0.0).rgb;
#endif
#endif
            let angle = max(1.0 - dot(pbr.V, pbr.N), 0.0);
            let fresnel = mix(surface.phong.y, surface.phong.z, saturate(pow(angle, surface.phong.w)));
            source += reflected * (surface.reflection_scales.x * layer.a * fresnel);
        }
#endif
        source *= contact;
        let code = mix(source, infield.fog.rgb, haze);
        pbr.material.flags &= ~STANDARD_MATERIAL_FLAGS_FOG_ENABLED_BIT;
        var out: FragmentOutput;
        out.color = main_pass_post_lighting_processing(pbr, vec4(to_linear(saturate(code)), 1.0));
        return out;
    }
#endif
    if surface.controls.y > 0.0 {
        // The saved skid colours are display codes. Blend in their colour
        // space, then return linear albedo to the lighting path.
        let marked = mix(to_display(albedo), surface.skid_colour.rgb, skid_a);
        albedo = to_linear(mix(marked, surface.skid_colour2.rgb, skid_b));
    }
    pbr.material.base_color = vec4(albedo, 1.0);
    // Source diffuse alpha weights its Phong lobe. This optional adaptation
    // weights Bevy's dielectric base F0 without changing roughness or opacity.
    // Square-root AFTER texture filtering/blending: F0 is quadratic in reflectance.
    // White control follows the same path and must reproduce feature-off output.
    if surface.sampling.y > 0.5 {
        let weight = select(clamp(layer.a, 0.0, 1.0), 1.0, surface.sampling.y > 1.5);
        pbr.material.reflectance *= sqrt(weight);
    }
    // Default-off authored view-dependent F0 adaptation, NOT independent physical F90.
    // Host admits only standalone Donington road with SourceBase. Keep source alpha
    // weighting and normal-view response; no distance/speed/mip dependency.
    if surface.rgb_filter.y > 1.0 {
        let ndotv = clamp(dot(pbr.N, pbr.V), 0.0, 1.0);
        let grazing = 1.0 - smoothstep(0.10, 0.35, ndotv);
        pbr.material.reflectance *= sqrt(1.0 + (surface.rgb_filter.y - 1.0) * grazing);
    }
    // Follow the same authored vertex blend as the diffuse layers. This keeps
    // road/curb response unchanged while dry terrain loses the broad wet sheen.
    // Do not derive roughness from source specular alpha or albedo brightness.
    let ground = clamp(mix(ground_weight(surface.dry_ground.x, in.uv), ground_weight(surface.dry_ground.y, in.uv), in.color.r), 0.0, 1.0);
    pbr.material.perceptual_roughness = mix(pbr.material.perceptual_roughness, surface.dry_ground.z, ground);
    // Preserve optional source-mask weighting, applied above.
    pbr.material.reflectance *= mix(1.0, surface.dry_ground.w / 0.5, ground);
    // ambientOcclusionScales.x (lighting.xml sao_scale): ao = 1 + scale (macro.a - 1).
    let ao = mix(1.0, macro_sample.a, max(surface.controls.z, 0.0));
    pbr.diffuse_occlusion *= ao;
    pbr.specular_occlusion *= ao;
#ifdef PREPASS_PIPELINE
    return deferred_output(in, pbr);
#else
    // Full infield lighting with authored haze replaces the entire lit RGB
    // below. Only the opaque base alpha survives. Blends and the no-haze
    // path still need ordinary lighting, including the source specular lobe.
    let full_source = infield_weight >= 1.0 && infield.fog.w > 0.0;
#ifdef GRID_ROAD_DROP_ORDINARY
    let needs_ordinary = infield_weight <= 0.0;
#else
#ifdef GRID_SKIP_REPLACED_ROAD_LIGHT
    let needs_ordinary = !full_source;
#else
    let needs_ordinary = true;
#endif
#endif  // GRID_ROAD_DROP_ORDINARY
    var out: FragmentOutput;
    out.color = pbr.material.base_color;
#ifdef GRID_ROAD_SUN_SHADOW_ONCE
    let shadow_light = select(ROAD_NO_LIGHT, road_shadow_light(),
        (pbr.flags & MESH_FLAGS_SHADOW_RECEIVER_BIT) != 0u);
    // The source specular reads the sun's shadow when the brightest light is
    // the shadowed one; the infield sun when it matches the infield direction
    // and the Day mask does not cover the pixel.
    var specular_uses = false;
    if ROAD_SPECULAR && needs_ordinary && surface.phong_light.w > 0.0 && surface.phong.x > 0.0 && surface.phong.z > 0.0 {
        specular_uses = shadow_light != ROAD_NO_LIGHT && road_brightest_light() == shadow_light;
    }
    var infield_matches = false;
    var day_mask = -1.0;
    if infield_weight > 0.0 && shadow_light != ROAD_NO_LIGHT
            && dot(lights.directional_lights[shadow_light].direction_to_light, infield.direction.xyz) > 0.999 {
        infield_matches = true;
        day_mask = road_day_mask(pbr.frag_coord.xy);
    }
    var sun_shadow = 1.0;
    if shadow_light != ROAD_NO_LIGHT && (needs_ordinary || (infield_matches && day_mask < 0.0)) {
#ifdef GRID_SHARE_DAY_SHADOW
        // At dawn and dusk the two lighting models shade the same receiver.
        // Reuse the Day visibility on the daylight side of the transition.
        // The negative mask sentinel includes probes and uncovered pixels.
        let reuse = select(0.0, shared_infield.flags.y,
            day_mask >= 0.0 && infield.fog.w > 0.0);
#else
        let reuse = 0.0;
#endif
        if reuse >= 1.0 {
            sun_shadow = day_mask;
        } else {
            let view_z = dot(vec4(
                view.view_from_world[0].z,
                view.view_from_world[1].z,
                view.view_from_world[2].z,
                view.view_from_world[3].z
            ), pbr.world_position);
            sun_shadow = fetch_directional_shadow(shadow_light, pbr.world_position, pbr.world_normal, view_z, pbr.frag_coord.xy);
            if reuse > 0.0 {
                sun_shadow = mix(sun_shadow, day_mask, reuse);
            }
        }
        // Bevy's directional loop takes it from here (GRID_SUN_SHADOW_GIVEN).
        grid_sun_shadow_light = shadow_light;
        grid_sun_shadow = sun_shadow;
    }
    let specular_shadow = select(1.0, sun_shadow, specular_uses);
    let infield_shadow = select(1.0, select(sun_shadow, day_mask, day_mask >= 0.0), infield_matches);
#endif
    if needs_ordinary {
        // The source lobe replaces Bevy's: F0 = 0 also zeroes its F90 and the
        // ambient specular. track_surface_reflective has no lobe, only its
        // unported ReflectionMap: Bevy's response stays in for it.
        var specular = vec3(0.0);
        if surface.phong_light.w > 0.0 && surface.phong.x > 0.0 {
            pbr.material.reflectance = vec3(0.0);
            if ROAD_SPECULAR {
#ifdef GRID_ROAD_SUN_SHADOW_ONCE
                specular = source_specular(pbr, clamp(layer.a, 0.0, 1.0), ao, specular_shadow) * view.exposure;
#else
                specular = source_specular(pbr, clamp(layer.a, 0.0, 1.0), ao) * view.exposure;
#endif
            }
        }
        out.color = apply_pbr_lighting(pbr);
        out.color = vec4(out.color.rgb + specular, out.color.a);
    }
    if infield_weight > 0.0 {
        let road = mix(layer.rgb, macro_sample.rgb, macro_weight);
        let marked = mix(road, surface.skid_colour.rgb, skid_a);
        let colour = mix(marked, surface.skid_colour2.rgb, skid_b);
#ifdef GRID_ROAD_SUN_SHADOW_ONCE
        let day = infield_colour(pbr, colour, clamp(layer.a, 0.0, 1.0), ao, infield_shadow);
#else
        let day = infield_colour(pbr, colour, clamp(layer.a, 0.0, 1.0), ao);
#endif
        if infield.fog.w > 0.0 {
            let range = distance(pbr.world_position.xyz, view.world_position.xyz);
            let haze = saturate((range - 30.0) * infield.fog.w) * infield.ambient.w;
            let day_code = to_display(day) * contact;
            let colour = to_linear(mix(day_code, infield.fog.rgb, haze));
            var source = pbr;
            source.material.flags &= ~STANDARD_MATERIAL_FLAGS_FOG_ENABLED_BIT;
            let source_output = main_pass_post_lighting_processing(source, vec4(colour, out.color.a));
            if full_source {
                out.color = source_output;
            } else {
                let ordinary = vec4(to_linear(to_display(out.color.rgb) * contact), out.color.a);
                out.color = mix(main_pass_post_lighting_processing(pbr, ordinary),
                                source_output, infield_weight);
            }
            return out;
        }
        out.color = vec4(mix(out.color.rgb, day, infield_weight), out.color.a);
    }
    // Keep the unoccluded PBR output exact outside the footprint.
    if contact < 1.0 {
        out.color = vec4(to_linear(to_display(out.color.rgb) * contact), out.color.a);
    }
    out.color = main_pass_post_lighting_processing(pbr, out.color);
    return out;
#endif
}
