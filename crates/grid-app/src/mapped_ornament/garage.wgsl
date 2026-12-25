// fe_garage.cg / fe_garage_floor.cg fp_garage and object_projected.cg fp
// (garage.rs). Every term is a display value, as the original shades them.
#import bevy_pbr::{
    forward_io::{VertexOutput, FragmentOutput},
    mesh_functions::get_world_from_local,
    mesh_types::MESH_FLAGS_SHADOW_RECEIVER_BIT,
    mesh_view_bindings::{lights, view},
    mesh_view_types::DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT,
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{alpha_discard, main_pass_post_lighting_processing},
    pbr_types::{PbrInput, STANDARD_MATERIAL_FLAGS_FOG_ENABLED_BIT},
    shadows::fetch_directional_shadow,
}

struct Inputs {
    sun: vec4f,
    sun_colour: vec4f,
    back: vec4f,
    ambient: vec4f,
    specular: vec4f,
    back_specular: vec4f,
    ambient_shadow: vec4f,
    environment: vec4f,
    fog: vec4f,
    controls: vec4f,
    contact_u: vec4f,
    contact_v: vec4f,
    contact_height: vec4f,
}

@group(#{MATERIAL_BIND_GROUP}) @binding(100) var<uniform> inputs: Inputs;
@group(#{MATERIAL_BIND_GROUP}) @binding(101) var normal_map: texture_2d<f32>;
// Every garage map repeats and filters alike, so one sampler serves three.
@group(#{MATERIAL_BIND_GROUP}) @binding(102) var map_sampler: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(103) var specular_map: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(104) var light_map: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(105) var cube_map: texture_cube<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(106) var cube_sampler: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(107) var contact_map: texture_2d_array<f32>;

fn to_display(rgb: vec3f) -> vec3f {
    let c = max(rgb, vec3f(0.));
    return select(1.055 * pow(c, vec3f(1. / 2.4)) - 0.055, c * 12.92, c <= vec3f(0.0031308));
}

fn to_linear(rgb: vec3f) -> vec3f {
    let c = max(rgb, vec3f(0.));
    return select(pow((c + 0.055) / 1.055, vec3f(2.4)), c / 12.92, c <= vec3f(0.04045));
}

fn shadow_mask(receiver: PbrInput) -> f32 {
    if lights.n_directional_lights > 0u
        && (receiver.flags & MESH_FLAGS_SHADOW_RECEIVER_BIT) != 0u
        && (lights.directional_lights[0].flags & DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT) != 0u
    {
        let depth = (view.view_from_world * receiver.world_position).z;
        return fetch_directional_shadow(0u, receiver.world_position, receiver.world_normal, depth, receiver.frag_coord.xy);
    }
    return 1.;
}

// The parked car's contact shadow, as on the roads (vehicle_ao in
// track_surface.wgsl). controls.z: its texture layer, w: strength.
fn contact(world_position: vec4f) -> f32 {
    let at = vec3f(dot(inputs.contact_u, world_position), dot(inputs.contact_v, world_position),
        dot(inputs.contact_height, world_position));
    if inputs.controls.w <= 0. || any(at < vec3f(0.)) || any(at > vec3f(1.)) {
        return 1.;
    }
    let inset = 0.5 / vec2f(textureDimensions(contact_map));
    let texel = textureSampleLevel(contact_map, map_sampler, clamp(at.xy, inset, 1. - inset), i32(inputs.controls.z), 0.).r;
    let falloff = smoothstep(0., 1., abs(at.z * 2. - 1.));
    return mix(1., mix(pow(texel, 1. + 5. * falloff), 1., falloff * falloff), inputs.controls.w);
}

@fragment
fn fragment(
    input: VertexOutput,
    @builtin(front_facing) front: bool,
#ifdef GRID_GARAGE_BASIS
    @location(10) tangent: vec3f,
    @location(11) binormal: vec3f,
#endif
) -> FragmentOutput {
    var receiver = pbr_input_from_standard_material(input, front);
    receiver.material.base_color = alpha_discard(receiver.material, receiver.material.base_color);
    let diffuse = to_display(receiver.material.base_color.rgb);
    // backlightSunColour.w scales how far the mask darkens.
    let shadow = mix(1., shadow_mask(receiver), inputs.sun.w);
    var colour = vec3f(0.);
#ifdef GRID_GARAGE_BASIS
    let code = textureSample(normal_map, map_sampler, input.uv);
    // Alpha and green hold the tangent-space normal, blue a fine relief.
    let xy = code.ag * 2. - 1.;
    let relief = code.b * 2. - 1.;
    let gloss = textureSample(specular_map, map_sampler, input.uv).g;
    let baked = textureSample(light_map, map_sampler, input.uv_b);
    let light = mix(vec3f(1.), baked.rgb, inputs.specular.w);
    // The baked alpha marks light that no moving shadow may take away.
    let lit = mix(shadow, 1., baked.a * inputs.specular.w);
    let full = max(2. * light + 0.2 * relief, vec3f(0.));
    let irradiance = mix(2. * light * inputs.ambient_shadow.rgb, full, lit);

    let world = get_world_from_local(input.instance_index);
    let mapped = (world * vec4f(xy.x * tangent + xy.y * binormal, 0.)).xyz
        + sqrt(max(1. - dot(xy, xy), 0.)) * input.world_normal;
    let normal = select(input.world_normal, normalize(mapped), dot(mapped, mapped) > 1e-12);
    let reflected = reflect(normalize(input.world_position.xyz - view.world_position.xyz), normal);
    var environment = vec3f(0.);
    if inputs.environment.w > 0.5 {
        environment = to_display(textureSample(cube_map, cube_sampler, vec3f(reflected.xy, -reflected.z)).rgb)
            * inputs.environment.rgb * saturate(gloss - 0.5) * 4.;
    }
    let front_lobe = pow(saturate(dot(reflected, inputs.sun.xyz)), 1.8);
    let back_lobe = pow(saturate(dot(reflected, vec3f(-inputs.sun.x, inputs.sun.y, -inputs.sun.z))), 1.8);
    colour = diffuse * irradiance + environment
        + 2. * gloss * (front_lobe * inputs.specular.rgb + back_lobe * inputs.back_specular.rgb);
#else
    let angle = dot(normalize(input.world_normal), inputs.sun.xyz);
    let fill = inputs.ambient.rgb + inputs.back.rgb * (0.5 * (1. - angle));
    colour = diffuse * (inputs.sun_colour.rgb * saturate(angle) * shadow + fill * inputs.ambient.w);
#endif
    colour *= contact(input.world_position);
    let range = distance(input.world_position.xyz, view.world_position.xyz);
    colour = mix(colour, inputs.fog.rgb, saturate((range - 30.) * inputs.controls.x) * inputs.fog.w);
    receiver.material.flags &= ~STANDARD_MATERIAL_FLAGS_FOG_ENABLED_BIT;
    var output: FragmentOutput;
    output.color = main_pass_post_lighting_processing(receiver,
        vec4f(to_linear(colour), receiver.material.base_color.a));
    return output;
}
