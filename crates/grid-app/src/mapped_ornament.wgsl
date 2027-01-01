#ifdef GRID_PROJECTED_RECEIVER
#import grid::night_lights_vehicle::projected_rgb
#endif
#ifdef GRID_SOURCE_NIGHT
#import grid::night_lights_vehicle::view_projected_rgb
#endif
#import grid::static_scenery_cheap::LoadingLight
#ifdef GRID_STATIC_SCENERY_CHEAP
#ifdef BINDLESS
#import grid::static_scenery_cheap::{cheap_diffuse_bindless, cheap_irradiance, cheap_output}
#else
#import grid::static_scenery_cheap::{cheap_diffuse, cheap_irradiance, cheap_output}
#endif
#endif
#ifdef BINDLESS
#import bevy_pbr::mesh_bindings::mesh
#import bevy_pbr::pbr_bindings::material_indices
#import bevy_render::bindless::{bindless_samplers_filtering, bindless_textures_2d, bindless_textures_cube}
#endif

#import bevy_pbr::{
    decal::clustered::apply_decals,
    forward_io::{VertexOutput, FragmentOutput},
    mesh_functions::get_world_from_local,
    mesh_types::MESH_FLAGS_SHADOW_RECEIVER_BIT,
    mesh_view_bindings::{lights, view},
    mesh_view_types::DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT,
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{alpha_discard, apply_pbr_lighting, main_pass_post_lighting_processing},
    pbr_bindings,
    pbr_types::{PbrInput, STANDARD_MATERIAL_FLAGS_EMISSIVE_TEXTURE_BIT, STANDARD_MATERIAL_FLAGS_FOG_ENABLED_BIT},
    shadows::fetch_directional_shadow,
}
#ifdef VISIBILITY_RANGE_DITHER
#import bevy_pbr::pbr_functions::visibility_range_dither
#endif

#ifdef DEPTH_PREPASS
#import bevy_pbr::prepass_utils::prepass_depth
#import bevy_pbr::view_transformations::{frag_coord_to_ndc, position_ndc_to_world}
#endif

#ifdef GRID_SCENERY_GLASS_ENCODED
#import bevy_pbr::mesh_view_bindings::view_transmission_texture
#endif

#ifdef GRID_DAY_SHADOW_MASK
@group(0) @binding(39) var day_shadow_mask: texture_2d<f32>;
#endif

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

// mapped_ornament.rs MappedUniform.
struct MappedUniform {
    light: Terms,
    loading: LoadingLight,
    ambient_addend: vec4<f32>,
}

#ifdef GRID_ANIMATED_ATLAS
// Binding 100 is the animated vertex program's frame controls.
@group(#{MATERIAL_BIND_GROUP}) @binding(101) var<uniform> light: Terms;
fn material_terms() -> Terms { return light; }
#else ifdef BINDLESS
// One index per bindless index 100..113 of MappedLight (111 and 112 unused).
struct MappedIndices {
    data: u32,
    normal: u32,
    normal_sampler: u32,
    ao: u32,
    ao_sampler: u32,
    specular: u32,
    specular_sampler: u32,
    cube: u32,
    cube_sampler: u32,
    emission: u32,
    emission_sampler: u32,
    unused_111: u32,
    unused_112: u32,
    timeline: u32,
}
@group(#{MATERIAL_BIND_GROUP}) @binding(120) var<storage> mapped_indices: array<MappedIndices>;
@group(#{MATERIAL_BIND_GROUP}) @binding(121) var<storage> mapped_data: array<MappedUniform>;
// The mesh's material slot, set first in the fragment.
var<private> mapped_slot: u32;
fn material_terms() -> Terms { return mapped_data[mapped_indices[mapped_slot].data].light; }
#else
@group(#{MATERIAL_BIND_GROUP}) @binding(100) var<uniform> mapped: MappedUniform;
fn material_terms() -> Terms { return mapped.light; }
#endif

#ifdef GRID_SHARED_TIMELINE
// Timeline lighting shared by every mapped material (mapped_ornament.rs
// TimelineLight). extra: 1/fog distance, emissive time, night-emissive
// scale. flags: applied, fog seen, phong seen, night scale written.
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
// One shared lighting buffer for every material in this group.
@group(#{MATERIAL_BIND_GROUP}) @binding(113) var<storage, read> timeline: TimelineLight;
#endif

#ifdef GRID_SHARED_TIMELINE
// A night-emissive copy (night.w 2) keeps its colour without the time
// factor; the shared scale (extra.z) rebuilds Bevy's emissive in the order
// the CPU wrote it, (colour * scale) * map, so the copy never changes.
fn night_emissive(input: VertexOutput) -> vec4<f32> {
#ifdef BINDLESS
    let indices = material_indices[mapped_slot];
    let standard = pbr_bindings::material_array[indices.material];
#else
    let standard = pbr_bindings::material;
#endif
    let base = standard.emissive;
    var emissive = vec4(base.rgb * timeline.extra.z, base.a);
#ifdef VERTEX_UVS_A
    if (standard.flags & STANDARD_MATERIAL_FLAGS_EMISSIVE_TEXTURE_BIT) != 0u {
        let uv = (standard.uv_transform * vec3(input.uv, 1.0)).xy;
#ifdef BINDLESS
        let map = textureSampleBias(bindless_textures_2d[indices.emissive_texture],
            bindless_samplers_filtering[indices.emissive_sampler], uv, view.mip_bias);
#else
        let map = textureSampleBias(pbr_bindings::emissive_texture,
            pbr_bindings::emissive_sampler, uv, view.mip_bias);
#endif
        emissive = vec4(emissive.rgb * map.rgb, emissive.a);
    }
#endif
    return emissive;
}
#endif

// The per-material terms with the shared timeline sample applied, exactly
// as Terms::apply_timeline would write them into the material.
fn timeline_terms() -> Terms {
    var terms = material_terms();
#ifdef GRID_SHARED_TIMELINE
    if timeline.flags.x > 0.5 {
        // A static emitter keeps its own constant there (cat's eyes).
        if terms.night.w >= 0.0 {
            terms.night.y = timeline.extra.y;
        }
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
#ifdef BINDLESS
fn sample_normal(uv: vec2f) -> vec4f {
    let i = mapped_slot;
    return textureSample(bindless_textures_2d[mapped_indices[i].normal],
        bindless_samplers_filtering[mapped_indices[i].normal_sampler], uv);
}
fn sample_ao(uv: vec2f) -> vec4f {
    let i = mapped_slot;
    return textureSample(bindless_textures_2d[mapped_indices[i].ao],
        bindless_samplers_filtering[mapped_indices[i].ao_sampler], uv);
}
fn sample_specular(uv: vec2f) -> vec4f {
    let i = mapped_slot;
    return textureSample(bindless_textures_2d[mapped_indices[i].specular],
        bindless_samplers_filtering[mapped_indices[i].specular_sampler], uv);
}
fn sample_emission(uv: vec2f, bias: f32) -> vec4f {
    let i = mapped_slot;
    return textureSampleBias(bindless_textures_2d[mapped_indices[i].emission],
        bindless_samplers_filtering[mapped_indices[i].emission_sampler], uv, bias);
}
fn sample_cube(direction: vec3f) -> vec4f {
    let i = mapped_slot;
    return textureSampleLevel(bindless_textures_cube[mapped_indices[i].cube],
        bindless_samplers_filtering[mapped_indices[i].cube_sampler], direction, 0.);
}
fn cube_size() -> vec2f {
    return vec2f(textureDimensions(bindless_textures_cube[mapped_indices[mapped_slot].cube], 0));
}
#else
#ifndef GRID_ANIMATED_ATLAS
@group(#{MATERIAL_BIND_GROUP}) @binding(101) var normal_map: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(102) var normal_or_environment_sampler: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(103) var ao_map: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(104) var ao_sampler: sampler;
#endif
@group(#{MATERIAL_BIND_GROUP}) @binding(105) var specular_map: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(106) var specular_sampler: sampler;
#ifndef GRID_ANIMATED_ATLAS
@group(#{MATERIAL_BIND_GROUP}) @binding(107) var environment_map: texture_cube<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(109) var emission_map: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(110) var emission_sampler: sampler;
fn sample_normal(uv: vec2f) -> vec4f {
    return textureSample(normal_map, normal_or_environment_sampler, uv);
}
fn sample_ao(uv: vec2f) -> vec4f {
    return textureSample(ao_map, ao_sampler, uv);
}
fn sample_emission(uv: vec2f, bias: f32) -> vec4f {
    return textureSampleBias(emission_map, emission_sampler, uv, bias);
}
// Reflective materials bind the cube's sampler in the normal slot.
fn sample_cube(direction: vec3f) -> vec4f {
    return textureSampleLevel(environment_map, normal_or_environment_sampler, direction, 0.);
}
fn cube_size() -> vec2f {
    return vec2f(textureDimensions(environment_map, 0));
}
#endif
fn sample_specular(uv: vec2f) -> vec4f {
    return textureSample(specular_map, specular_sampler, uv);
}
#endif

fn to_display(rgb: vec3<f32>) -> vec3<f32> {
    let c = max(rgb, vec3(0.));
    return select(1.055 * pow(c, vec3(1. / 2.4)) - 0.055, c * 12.92, c <= vec3(0.0031308));
}

fn to_linear(rgb: vec3<f32>) -> vec3<f32> {
    let c = max(rgb, vec3(0.));
    return select(pow((c + 0.055) / 1.055, vec3(2.4)), c / 12.92, c <= vec3(0.04045));
}

fn compose_colour(input: VertexOutput, foreground: vec4<f32>, opacity: f32) -> vec4<f32> {
#ifdef GRID_SCENERY_GLASS_ENCODED
    let backing = textureLoad(view_transmission_texture, vec2i(input.position.xy), 0);
    let rgb = mix(to_display(backing.rgb), to_display(foreground.rgb), opacity);
    return vec4(to_linear(rgb), opacity + (1. - opacity) * backing.a);
#else
    return foreground;
#endif
}

#ifdef GRID_SOURCE_ORNAMENT_LIGHT
#ifndef GRID_ANIMATED_ATLAS
// Reproduce interpolation of stored display codes on taps within one cube face.
// The same LOD0 hardware cube remains in use; the seam keeps native hardware filtering.
fn source_cube_rgb(direction: vec3f) -> vec3f {
    let ordinary = to_display(sample_cube(direction).rgb);
#ifndef GRID_MAIN_PASS_ENCODED_ENV_FILTER
    return ordinary;
#else
    if material_terms().night.z >= 0. {
        return ordinary;
    }
    let magnitude = abs(direction);
    let peak = max(magnitude.x, max(magnitude.y, magnitude.z));
    if peak == 0. {
        return ordinary;
    }
    var face = vec3f(0., 0., sign(direction.z));
    var u = vec3f(face.z, 0., 0.);
    var v = vec3f(0., -1., 0.);
    if magnitude.x == peak {
        face = vec3f(sign(direction.x), 0., 0.);
        u = vec3f(0., 0., -face.x);
    } else if magnitude.y == peak {
        face = vec3f(0., sign(direction.y), 0.);
        u = vec3f(1., 0., 0.);
        v = vec3f(0., 0., face.y);
    }
    let size = cube_size();
    let position = (vec2f(dot(direction, u), dot(direction, v)) / peak * 0.5 + 0.5) * size - 0.5;
    let low = floor(position);
    if any(low < vec2f(0.)) || any(low + 1. >= size) {
        return ordinary;
    }
    let uv0 = (low + 0.5) * (2. / size) - 1.;
    let uv1 = uv0 + 2. / size;
    let a = to_display(sample_cube(face + u * uv0.x + v * uv0.y).rgb);
    let b = to_display(sample_cube(face + u * uv1.x + v * uv0.y).rgb);
    let c = to_display(sample_cube(face + u * uv0.x + v * uv1.y).rgb);
    let d = to_display(sample_cube(face + u * uv1.x + v * uv1.y).rgb);
    let t = fract(position);
    return mix(mix(a, b, t.x), mix(c, d, t.x), t.y);
#endif
}

#endif
fn sun_visibility(receiver: PbrInput) -> f32 {
    if lights.n_directional_lights > 0u
        && (receiver.flags & MESH_FLAGS_SHADOW_RECEIVER_BIT) != 0u
        && (lights.directional_lights[0].flags & DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT) != 0u
    {
        let depth = (view.view_from_world * receiver.world_position).z;
        return fetch_directional_shadow(0u, receiver.world_position, receiver.world_normal, depth, receiver.frag_coord.xy);
    }
    return 1.;
}

fn source_screen_light(receiver: PbrInput) -> vec4f {
#ifdef GRID_PROJECTED_RECEIVER
    if lights.projected_light_unit > 0.0 {
        return vec4f(1.0, projected_rgb(receiver.frag_coord.xy, receiver.world_position,
            normalize(receiver.world_normal), lights.projected_light_unit));
    }
#endif
#ifdef GRID_DAY_SHADOW_MASK
    let extent = textureDimensions(day_shadow_mask);
    if all(extent > vec2u(1)) && all(vec2u(receiver.frag_coord.xy) < extent) {
        // The source projects from the D3D9 integer centre and adds 0.9 texel.
        // textureLoad's integer coordinate is the centre of a texel.
        let texel = receiver.frag_coord.xy - 0.1;
        let upper = vec2i(extent) - 1;
        let lo = clamp(vec2i(floor(texel)), vec2i(0), upper);
        let hi = clamp(vec2i(floor(texel)) + 1, vec2i(0), upper);
        let f = fract(texel);
        let a = mix(textureLoad(day_shadow_mask, lo, 0),
                    textureLoad(day_shadow_mask, vec2i(hi.x, lo.y), 0), f.x);
        let b = mix(textureLoad(day_shadow_mask, vec2i(lo.x, hi.y), 0),
                    textureLoad(day_shadow_mask, hi, 0), f.x);
        return mix(a, b, f.y);
    }
#endif
    return vec4f(sun_visibility(receiver), 0., 0., 0.);
}
#endif

#ifdef GRID_OBJECT_SAMPLE_PANE
#import grid::object_samples::{ObjectSampleOutput, object_sample_output}
alias MappedOutput = ObjectSampleOutput;
fn mapped_output(output: FragmentOutput) -> MappedOutput {
    return object_sample_output(output.color);
}
#else
alias MappedOutput = FragmentOutput;
fn mapped_output(output: FragmentOutput) -> MappedOutput {
    return output;
}
#endif

@fragment
fn fragment(
    input: VertexOutput,
    @builtin(front_facing) front: bool,
#ifdef GRID_MAPPED_ORNAMENT_BASIS
    @location(10) tangent: vec3<f32>,
    @location(11) binormal: vec3<f32>,
#endif
) -> MappedOutput {
#ifdef BINDLESS
    mapped_slot = mesh[input.instance_index].material_and_lightmap_bind_group_slot & 0xffffu;
#endif
#ifdef GRID_STATIC_SCENERY_CHEAP
#ifdef BINDLESS
    let constants = mapped_data[mapped_indices[mapped_slot].data];
    let diffuse = cheap_diffuse_bindless(input.uv, mapped_slot);
#else
    let constants = mapped;
    let diffuse = cheap_diffuse(input.uv);
#endif
    let loading = constants.loading;
    let ambient_addend = constants.ambient_addend;
#ifdef GRID_SCENERY_CHEAP_AMBIENT
    return cheap_output(to_display(diffuse.rgb) + ambient_addend.rgb, diffuse.a);
#else
    let lobe = cheap_irradiance(loading, input.world_normal);
#ifdef GRID_SCENERY_CHEAP_AO
    let ao = sample_ao(input.uv_b).g;
    let rgb = (lobe[0] + lobe[1]) * mix(1.0, ao, loading.sun.w);
#else
    let rgb = lobe[0] + lobe[1] * loading.ambient.w;
#endif
    return cheap_output(to_display(diffuse.rgb) * rgb, diffuse.a);
#endif
#else
#ifdef VISIBILITY_RANGE_DITHER
    visibility_range_dither(input.position, input.visibility_range_dither);
#endif
    let terms = timeline_terms();
    var receiver = pbr_input_from_standard_material(input, front);
#ifdef GRID_SHARED_TIMELINE
    if terms.night.w > 1.5 && timeline.flags.w > 0.5 {
        receiver.material.emissive = night_emissive(input);
    }
#endif
    if terms.night.w > 0.5 && receiver.material.base_color.a <= 127.0 / 255.0 { discard; }
    let opacity = saturate(receiver.material.base_color.a);
#ifdef GRID_SCENERY_GLASS_ENCODED
    receiver.material.specular_transmission = 0.;
#else
    receiver.material.base_color = alpha_discard(receiver.material, receiver.material.base_color);
#endif
    var output: FragmentOutput;
    // The width/height selector is private to the verified capture. Cube
    // faces are separately sized and still receive the original shading.
    if terms.night.x < 0. && all(view.viewport.zw == -terms.night.xy) {
        output.color = vec4(0.125, 0.375, 0.875, receiver.material.base_color.a);
        return mapped_output(output);
    }
#ifdef GRID_RAW_DECALS
    apply_decals(&receiver);
#endif
#ifdef GRID_SOURCE_ORNAMENT_LIGHT
#ifndef GRID_AUTHORED_ONLY
    let weight = terms.direction.w;
    if weight <= 0. {
        output.color = main_pass_post_lighting_processing(receiver, apply_pbr_lighting(receiver));
        output.color = compose_colour(input, output.color, opacity);
        return mapped_output(output);
    }
#endif
#ifdef GRID_ANIMATED_ATLAS
    let normal = receiver.world_normal;
    let screen_light = source_screen_light(receiver);
#else
    let barrier = terms.controls.w < 0.;
    let fixed_reflector = terms.night.z < -1.5;
    let static_emissive = terms.night.w < 0.;
    var normal = select(receiver.N, receiver.world_normal, barrier || static_emissive || fixed_reflector);
#ifdef GRID_MAIN_PASS_ENCODED_ENV_FILTER
    // Both reflective simple programs use the interpolated normal.
    if terms.night.z < 0. {
        normal = receiver.world_normal;
    }
#endif
#ifdef GRID_MAPPED_ORNAMENT_BASIS
    let xy = sample_normal(input.uv).ag * 2. - 1.;
    let z = sqrt(max(1. - dot(xy, xy), 0.));
    let transform = get_world_from_local(input.instance_index);
    let local_basis = xy.x * tangent + xy.y * binormal;
    let mapped = (transform * vec4(local_basis, 0.)).xyz + z * input.world_normal;
    normal = select(receiver.N, normalize(mapped), dot(mapped, mapped) > 1e-12);
#endif
    var screen_light = vec4f(0.);
    if barrier || static_emissive || fixed_reflector {
        screen_light = source_screen_light(receiver);
    } else {
        screen_light.r = sun_visibility(receiver);
#ifdef GRID_SOURCE_NIGHT
        screen_light = vec4f(screen_light.r, view_projected_rgb(
            receiver.frag_coord.xy, receiver.world_position, receiver.world_normal));
#endif
    }
#endif
    let angle = dot(normal, terms.direction.xyz);
    var visibility = screen_light.r;
#ifdef DEPTH_PREPASS
    if terms.night.z > 0.5 {
        let depth = prepass_depth(input.position, 0u);
        if depth > 0.0 && depth < input.position.z {
            var backing = receiver;
            let ndc = frag_coord_to_ndc(vec4(input.position.xy, depth, 1.0));
            backing.world_position = vec4(position_ndc_to_world(ndc), 1.0);
            visibility = sun_visibility(backing);
        }
    }
#endif
    let direct = terms.sun.rgb * saturate(angle) * mix(1., visibility, terms.sun.w);
    let fill = terms.ambient.rgb + terms.back.rgb * (0.5 * (1. - angle));
#ifdef GRID_ANIMATED_ATLAS
    // StandardMaterial has already sampled the two UNORM views, using
    // UV0 for diffuse and the vertex-animated UV1 for coloured emission.
    let emission = receiver.material.emissive.rgb;
    let diffuse = receiver.material.base_color.rgb;
    let irradiance = direct + fill * terms.controls.z;
    let projected = screen_light.gba;
#else
    var ao = 1.;
#ifdef VERTEX_UVS_B
    ao = sample_ao(input.uv_b).g;
#endif
    var emission = vec3(0.);
    if static_emissive {
        emission = sample_emission(input.uv, view.mip_bias).rgb;
    } else if terms.night.w > 0.5 && terms.night.y > 0.0 {
        emission = sample_emission(input.uv, view.mip_bias).rgb
                   * (terms.night.x * terms.night.y / 3.0);
    }
    let has_ao = terms.controls.w > 0.5;
    let ao_weight = mix(1., ao, terms.controls.y);
    var irradiance = select(direct + fill * terms.controls.z,
        (direct + fill) * ao_weight, has_ao);
    var projected = screen_light.gba;
#ifdef GRID_SOURCE_NIGHT
    if !static_emissive && has_ao {
        projected *= ao_weight;
    }
    if terms.night.w > 0.5 {
        // Night emitters take the lamps through their map only.
        projected *= emission * 15.0;
    } else if static_emissive && terms.night.y > 0.0 {
        // Cat's eyes: the map times CatseyesPower.
        projected *= emission * terms.night.y;
    }
#endif
    if static_emissive && has_ao {
        // The near AO emitter weights the entire diffuse lobe, including
        // projected RGB, with AO plus the red lane of the emissive map.
        irradiance = (direct + fill) * (ao_weight + emission.r);
        projected *= ao_weight + emission.r;
    }
    let diffuse = select(to_display(receiver.material.base_color.rgb), receiver.material.base_color.rgb, barrier || fixed_reflector);
#endif
    let mask = sample_specular(input.uv).g * terms.lobe.w;
    let reflected = reflect(-receiver.V, normal);
    let highlight = terms.specular.rgb * terms.lobe.z * mask * visibility
        * pow(saturate(dot(reflected, terms.specular_direction.xyz)), mix(terms.lobe.x, terms.lobe.y, mask));
    var environment = vec3(0.);
#ifndef GRID_ANIMATED_ATLAS
    if terms.environment.w > 0.5 {
        let grazing = saturate(1. - dot(receiver.V, normal));
        let reflectivity = (0.4 + 0.5 * grazing) * saturate(mask - 0.5);
        let reflection_weight = select(1., ao_weight, has_ao);
        let sample = source_cube_rgb(vec3(reflected.xy, -reflected.z));
        // These programs add emissive red to the probe weight. The older
        // night-emissive path retains its existing multiplicative response.
        let probe_weight = select(reflection_weight * (1. + emission.r),
            reflection_weight + emission.r, static_emissive);
        environment = terms.environment.rgb * sample * reflectivity * probe_weight;
    }
#endif
#ifndef GRID_ANIMATED_ATLAS
    if static_emissive {
        // Cat's eyes add only a share of their map unlit.
        emission *= terms.night.x;
    }
#endif
    let colour = diffuse * (irradiance + projected) + highlight + environment + emission;
    let range = length(receiver.world_position.xyz - view.world_position.xyz);
    let fog = saturate((range - 30.) * terms.controls.x) * terms.fog.w;
    let source = vec4(to_linear(mix(colour, terms.fog.rgb, fog)), receiver.material.base_color.a);
#ifdef GRID_AUTHORED_ONLY
    receiver.material.flags &= ~STANDARD_MATERIAL_FLAGS_FOG_ENABLED_BIT;
    output.color = main_pass_post_lighting_processing(receiver, source);
#else
    var ordinary = vec4(0.);
    if weight < 1. {
        ordinary = main_pass_post_lighting_processing(receiver, apply_pbr_lighting(receiver));
    }
    receiver.material.flags &= ~STANDARD_MATERIAL_FLAGS_FOG_ENABLED_BIT;
    output.color = mix(ordinary, main_pass_post_lighting_processing(receiver, source), weight);
#endif
#else
    output.color = main_pass_post_lighting_processing(receiver, apply_pbr_lighting(receiver));
#endif
    output.color = compose_colour(input, output.color, opacity);
    return mapped_output(output);
#endif
}
