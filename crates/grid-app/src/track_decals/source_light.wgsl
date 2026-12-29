#ifdef GRID_PROJECTED_RECEIVER
#import grid::night_lights_vehicle::projected_rgb
#endif
#import bevy_pbr::{
    forward_io::{VertexOutput, FragmentOutput},
    mesh_types::MESH_FLAGS_SHADOW_RECEIVER_BIT,
    mesh_view_bindings::{view, lights},
    mesh_view_types::DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT,
    pbr_fragment::pbr_input_from_standard_material,
    shadows::fetch_directional_shadow,
}

struct Light {
    sun: vec4<f32>,
    back: vec4<f32>,
    ambient: vec4<f32>,
    direction: vec4<f32>,
    fog_scale: vec4<f32>,
    specular: vec4<f32>,
    specular_direction: vec4<f32>,
}

@group(#{MATERIAL_BIND_GROUP}) @binding(100) var<uniform> light: Light;
@group(#{MATERIAL_BIND_GROUP}) @binding(101) var diffuse_map: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(102) var diffuse_sampler: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(103) var normal_map: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(104) var normal_sampler: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(105) var specular_map: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(106) var specular_sampler: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(107) var<uniform> material_fresnel: vec4<f32>;
#ifdef GRID_DECAL_WET
@group(#{MATERIAL_BIND_GROUP}) @binding(108) var planar_map: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(109) var planar_sampler: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(110) var<uniform> planar_terms: vec4<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(111) var screen_ao: texture_2d<f32>;
#ifndef GRID_LOAD_CONTACT
@group(#{MATERIAL_BIND_GROUP}) @binding(112) var screen_ao_sampler: sampler;
#endif
#endif

fn to_linear(c: vec3<f32>) -> vec3<f32> {
    return select(pow((c + 0.055) / 1.055, vec3(2.4)), c / 12.92, c <= vec3(0.04045));
}

#ifdef GRID_ENCODED_DECAL
struct DecalOutput {
    @location(0) rgba: vec4<f32>,
    @location(1) touched: f32,
}
#else
alias DecalOutput = FragmentOutput;
#endif

@fragment
fn fragment(
    in: VertexOutput, @builtin(front_facing) front: bool,
#ifdef GRID_DECAL_SOURCE_BASIS
    @location(10) tangent: vec3<f32>,
    @location(11) binormal: vec3<f32>,
#endif
) -> DecalOutput {
    let pbr = pbr_input_from_standard_material(in, front);
    let diffuse = textureSample(diffuse_map, diffuse_sampler, in.uv);
    let coverage = diffuse.a * in.color.a;
    if coverage < 0.01 {
        discard;
    }
    var normal = normalize(in.world_normal);
    var planar_normal_offset = vec2(0.0);
#ifdef GRID_DECAL_SOURCE_BASIS
    let sampled = textureSample(normal_map, normal_sampler, in.uv).xyz * 2.0 - 1.0;
    planar_normal_offset = sampled.xy;
    let mapped = sampled.x * tangent + sampled.y * binormal + sampled.z * in.world_normal;
    if dot(mapped, mapped) > 1.0e-12 {
        normal = normalize(mapped);
    }
#endif
    let incident = -pbr.V;
    let reflection = reflect(incident, normal);
    let incident_angle = saturate(1.0 + dot(incident, normal));
    let fresnel = mix(material_fresnel.x, material_fresnel.y, pow(incident_angle, material_fresnel.z));
    let map_specular = textureSample(specular_map, specular_sampler, in.uv).g;
    let lobe = saturate(dot(reflection, light.specular_direction.xyz));
    let lobe_squared = lobe * lobe;
    var visibility = 1.0;
    if lights.n_directional_lights > 0u
        && (pbr.flags & MESH_FLAGS_SHADOW_RECEIVER_BIT) != 0u
        && (lights.directional_lights[0].flags & DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT) != 0u {
        let z = (view.view_from_world * pbr.world_position).z;
        visibility = road_sun_visibility(0u, pbr.world_position, pbr.world_normal, z, pbr.frag_coord.xy);
    }
    let sun_dot = dot(normal, light.direction.xyz);
    let direct = light.sun.rgb * saturate(sun_dot) * mix(1.0, visibility, light.sun.w);
    let back = light.back.rgb * (1.0 - sun_dot) * 0.5;
    let occlusion = mix(1.0, in.uv_b.x, light.ambient.w);
    let specular = light.specular.rgb * (lobe_squared * lobe_squared * 4.0 * fresnel * map_specular * visibility);
    var source = (diffuse.rgb * (direct + back + light.ambient.rgb) + specular) * occlusion;
#ifdef GRID_PROJECTED_RECEIVER
    // Both marking families multiply the projector by albedo and vertex AO.
    // The projected term is independent of the specular and reflection lobes.
    if lights.projected_light_unit > 0.0 {
        let projected = projected_rgb(in.position.xy, in.world_position,
            normalize(in.world_normal), lights.projected_light_unit);
        source += diffuse.rgb * projected * material_fresnel.w * occlusion;
    }
#endif
#ifdef GRID_DECAL_WET
    if lights.road_screen_owner != 0u && planar_terms.y > 0.0 {
        let clip = view.clip_from_world * vec4(in.world_position.xyz, 1.0);
        // A translated viewport puts integer centres in the interpolants.
        // The fragment coordinates used for screen AO remain half-integers.
#ifdef GRID_TRANSLATED_DECAL
        let screen_uv = clip.xy / clip.w * vec2(0.5, -0.5) + 0.5;
#else
        let screen_uv = clip.xy / clip.w * vec2(0.5, -0.5) + 0.5 - 0.5 / view.viewport.zw;
#endif
        let reflected = textureSampleLevel(planar_map, planar_sampler,
            screen_uv + planar_normal_offset * planar_terms.x, 0.0).rgb;
        source += reflected * map_specular * fresnel;
    }
    if lights.road_screen_owner != 0u && planar_terms.z > 0.0 {
        let ao_uv = road_contact_uv(in.position.xy, textureDimensions(screen_ao));
#ifdef GRID_LOAD_CONTACT
        source *= road_linear_clamp(screen_ao, ao_uv).r;
#else
        source *= textureSampleLevel(screen_ao, screen_ao_sampler, ao_uv, 0.0).r;
#endif
    }
#endif
    let range = distance(pbr.world_position.xyz, view.world_position);
    let fog = select(0.0, saturate((range - 30.0) / max(light.fog_scale.w, 0.001)) * light.direction.w, light.fog_scale.w > 0.0);
    let coded = saturate(mix(source, light.fog_scale.rgb, fog));
#ifdef GRID_ENCODED_DECAL
    // Coverage still drives the RGB blend. Only a surviving, depth-passing
    // fragment marks the pixel for replacement in the merge pass.
    return DecalOutput(vec4(coded, coverage), 1.0);
#else
    var out: DecalOutput;
    out.color = vec4(to_linear(coded), coverage);
    return out;
#endif
}
