#import grid_app::cockpit_shell::shell_visibility
#import bevy_pbr::{
    forward_io::Vertex,
    mesh_functions::{get_local_from_world, get_world_from_local},
    mesh_view_bindings::{view, lights},
    mesh_view_types::DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT,
    shadows::fetch_directional_shadow,
    view_transformations::position_world_to_clip,
}
#import bevy_render::color_operations::srgb_to_linear

#ifdef GRID_BAR_DISPLAY
struct Display {
    environment: vec4f,
    emission: vec4f,
    threshold: f32,
}
#else
struct Inputs {
    phong: vec4f,
    fresnel_ao: vec4f,
    environment: vec4f,
    emission: vec4f,
    scroll: vec4f,
}
#endif

struct Light {
    sun: vec4f,
    back: vec4f,
    ambient: vec4f,
    sun_direction: vec4f,
    specular: vec4f,
    specular_direction: vec4f,
}

#ifdef GRID_BAR_DISPLAY
@group(#{MATERIAL_BIND_GROUP}) @binding(100) var<uniform> display: Display;
@group(#{MATERIAL_BIND_GROUP}) @binding(104) var bars: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(106) var levels: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(110) var glow: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(111) var bar_glow: texture_2d<f32>;
#else
@group(#{MATERIAL_BIND_GROUP}) @binding(100) var<uniform> surface: Inputs;
// An instrument face (GRID_COCKPIT_DIAL) binds its emissive map here.
@group(#{MATERIAL_BIND_GROUP}) @binding(104) var normal_map: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(106) var occlusion_map: texture_2d<f32>;
#endif
@group(#{MATERIAL_BIND_GROUP}) @binding(101) var<uniform> light: Light;
@group(#{MATERIAL_BIND_GROUP}) @binding(102) var diffuse_map: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(103) var surface_sampler: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(105) var specular_map: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(107) var environment_map: texture_cube<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(108) var environment_sampler: sampler;

#ifdef GRID_DAY_SHADOW_MASK
@group(0) @binding(39) var day_shadow_mask: texture_2d<f32>;
#endif

struct SurfaceVertex {
    @builtin(position) position: vec4f,
    @location(0) world_position: vec4f,
    @location(1) normal: vec3f,
    @location(2) uv: vec2f,
#ifndef GRID_BAR_DISPLAY
#ifndef GRID_COCKPIT_DIAL
    @location(3) tangent: vec3f,
    @location(4) binormal: vec3f,
#endif
    @location(5) @interpolate(flat) instance: u32,
#endif
}

@vertex
fn vertex(input: Vertex,
#ifndef GRID_BAR_DISPLAY
#ifndef GRID_COCKPIT_DIAL
          @location(8) tangent: vec3f, @location(9) binormal: vec3f,
#endif
#endif
) -> SurfaceVertex {
    let model = get_world_from_local(input.instance_index);
    var out: SurfaceVertex;
    out.world_position = model * vec4f(input.position, 1.0);
    out.position = position_world_to_clip(out.world_position.xyz);
    out.normal = (model * vec4f(input.normal, 0.0)).xyz;
    out.uv = input.uv;
#ifndef GRID_BAR_DISPLAY
#ifdef GRID_COCKPIT_DIAL
    out.uv = input.uv + surface.scroll.xy;
#else
    out.tangent = (model * vec4f(tangent, 0.0)).xyz;
    out.binormal = (model * vec4f(binormal, 0.0)).xyz;
#endif
    out.instance = input.instance_index;
#endif
    return out;
}

fn visibility(in: SurfaceVertex, normal: vec3f) -> f32 {
#ifdef GRID_DAY_SHADOW_MASK
    let extent = textureDimensions(day_shadow_mask);
    let pixel = vec2u(in.position.xy);
    if all(extent > vec2u(1)) && all(pixel < extent) {
        // The source adds a 0.9-texel offset to D3D9's projected integer centre.
        let texel = in.position.xy - 0.5 + 0.4;
        let upper = vec2i(extent) - 1;
        let lo = clamp(vec2i(floor(texel)), vec2i(0), upper);
        let hi = clamp(vec2i(floor(texel)) + 1, vec2i(0), upper);
        let f = fract(texel);
        let a = mix(textureLoad(day_shadow_mask, lo, 0).r,
                    textureLoad(day_shadow_mask, vec2i(hi.x, lo.y), 0).r, f.x);
        let b = mix(textureLoad(day_shadow_mask, vec2i(lo.x, hi.y), 0).r,
                    textureLoad(day_shadow_mask, hi, 0).r, f.x);
        return mix(a, b, f.y);
    }
#endif
    let z = (view.view_from_world * in.world_position).z;
    for (var i = 0u; i < lights.n_directional_lights; i += 1u) {
        if (lights.directional_lights[i].flags & DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT) != 0u {
            return fetch_directional_shadow(i, in.world_position, normal, z, in.position.xy);
        }
    }
    return 1.0;
}

@fragment
fn fragment(in: SurfaceVertex) -> @location(0) vec4f {
    let diffuse = textureSample(diffuse_map, surface_sampler, in.uv);
#ifdef GRID_COCKPIT_NET
    // interior_netting.fx: alpha test > 0.1, the sun from either side.
    if diffuse.a <= 0.1 {
        discard;
    }
    let net_normal = normalize(in.normal);
    let net_light = min(visibility(in, net_normal), shell_visibility(in.world_position, in.position.xy))
        * abs(dot(net_normal, light.sun_direction.xyz));
    // TDustMap (bound as the specular map), DustColour and _DustAmount.
    let dust = textureSample(specular_map, surface_sampler, in.uv).g * surface.fresnel_ao.x;
    let net = mix(diffuse.rgb, surface.phong.rgb, dust);
    return vec4f(srgb_to_linear(saturate(net * (light.ambient.rgb + net_light))), 1.0);
#else
#ifdef GRID_BAR_DISPLAY
    // Compare the filtered mask, then select both layers at the same UV.
    // The light maps can be a different resolution from the face.
    let active_bar = textureSample(levels, surface_sampler, in.uv).r <= display.threshold;
    let face = select(diffuse.rgb, textureSample(bars, surface_sampler, in.uv).rgb, active_bar);
    let emitted = select(textureSample(glow, surface_sampler, in.uv).rgb,
                         textureSample(bar_glow, surface_sampler, in.uv).rgb, active_bar);
    let normal = normalize(in.normal);
    let ao = 1.0;
#else
#ifdef GRID_COCKPIT_DIAL
    let normal = normalize(in.normal);
    let ao = 1.0;
#else
    let tangent_normal = 2.0 * textureSample(normal_map, surface_sampler, in.uv).xyz - 1.0;
    let normal = normalize(in.tangent * tangent_normal.x + in.binormal * tangent_normal.y
                           + normalize(in.normal) * tangent_normal.z);
    let occlusion = textureSample(occlusion_map, surface_sampler, in.uv).g;
    let ao = 1.0 + surface.fresnel_ao.w * (occlusion - 1.0);
#endif
#endif
    let specular = textureSample(specular_map, surface_sampler, in.uv).g;
    let sun_cosine = dot(normal, light.sun_direction.xyz);
    let direct = min(visibility(in, normal), shell_visibility(in.world_position, in.position.xy));
#ifdef GRID_BAR_DISPLAY
    // The instrument face attenuates only the sun term. Its shadow contrast
    // comes from the track's sun, independently of the interior ambient floor.
    let visible = 0.3 * (1.0 + light.sun.w * (direct - 1.0));
#else
    let visible = mix(light.ambient.w, 1.0, direct);
#endif
    var fill = light.back.rgb * (0.5 * (1.0 - sun_cosine)) + light.ambient.rgb;
#ifdef GRID_COCKPIT_DIAL
    fill *= light.back.w; // ambientOcclusionScales.w
#endif
    let lit = (light.sun.rgb * (saturate(sun_cosine) * visible) + fill) * ao;
    let eye_ray = normalize(in.world_position.xyz - view.world_position);
    let reflected = reflect(eye_ray, normal);
#ifdef GRID_BAR_DISPLAY
    let env = textureSample(environment_map, environment_sampler, reflected * vec3f(1.0, 1.0, -1.0)).rgb;
    let colour = face * lit + emitted * display.emission.rgb * display.emission.w
                 + env * display.environment.rgb * (specular * display.environment.w);
#else
    let grazing = saturate(pow(max(1.0 + dot(eye_ray, normal), 0.0), surface.fresnel_ao.z));
    let strength = specular * mix(surface.fresnel_ao.x, surface.fresnel_ao.y, grazing);
    let highlight = pow(saturate(dot(reflected, light.specular_direction.xyz)), surface.phong.w);
    let glint = surface.phong.rgb * light.specular.rgb * (highlight * visible);
    let local_ray = (get_local_from_world(in.instance) * vec4f(reflected, 0.0)).xyz;
    let env_ray = select(vec3f(0.0, 0.0, 1.0), local_ray * vec3f(-1.0, 1.0, 1.0), surface.environment.w > 0.0);
    let env = textureSample(environment_map, environment_sampler, env_ray).rgb * surface.environment.rgb * surface.environment.w;
    var colour = diffuse.rgb * lit + (glint + env) * strength;
#ifdef GRID_COCKPIT_DIAL
    colour += textureSample(normal_map, surface_sampler, in.uv).rgb * surface.emission.rgb * surface.emission.w;
#endif
#endif
    return vec4f(srgb_to_linear(saturate(colour)), diffuse.a);
#endif
}
