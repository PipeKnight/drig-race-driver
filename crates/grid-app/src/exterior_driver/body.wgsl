#import grid_app::cockpit_shell::shell_visibility
#import bevy_pbr::{
    forward_io::Vertex,
    mesh_functions::get_world_from_local,
    mesh_view_bindings::{view, lights},
    mesh_view_types::DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT,
    shadows::fetch_directional_shadow,
    view_transformations::position_world_to_clip,
}
#ifdef VISIBILITY_RANGE_DITHER
#import bevy_pbr::{mesh_functions::get_visibility_range_dither_level, pbr_functions::visibility_range_dither}
#endif
#ifdef SKINNED
#import bevy_pbr::skinning
#endif
#import bevy_render::color_operations::{linear_to_srgb, srgb_to_linear}

struct FinishLight {
    sun: vec4f,
    back: vec4f,
    ambient: vec4f,
    direction: vec4f,
}

struct Inputs {
    light: FinishLight,
    specular_ao: vec4f,
    fog: vec4f,
    fog_range: vec4f,
}

// The scene inputs, one float per Rgba8Unorm texel (exact bits).
@group(#{MATERIAL_BIND_GROUP}) @binding(100) var body_inputs: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(101) var<uniform> suit: array<vec4f, 3>;
@group(#{MATERIAL_BIND_GROUP}) @binding(102) var diffuse_map: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(103) var body_sampler: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(104) var normal_map: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(105) var specular_map: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(106) var tint_mask: texture_2d<f32>;
#ifdef GRID_CHARACTER_HEAD
// character_head_rd4.fx: EdgePaleColour, EdgeDarkColour, TSubSurfaceFallofMap,
// TEnvironmentMap. w of the first colour: 1 with a cube.
@group(#{MATERIAL_BIND_GROUP}) @binding(110) var<uniform> edges: array<vec4f, 2>;
@group(#{MATERIAL_BIND_GROUP}) @binding(111) var falloff_map: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(112) var cube_map: texture_cube<f32>;
#endif

#ifdef GRID_DAY_SHADOW_MASK
@group(0) @binding(39) var day_shadow_mask: texture_2d<f32>;
#endif

struct BodyVertex {
    @builtin(position) position: vec4f,
    @location(0) world_position: vec4f,
    @location(1) normal: vec3f,
    @location(2) uv: vec2f,
    @location(3) tangent: vec3f,
    @location(4) binormal: vec3f,
#ifdef VISIBILITY_RANGE_DITHER
    @location(5) @interpolate(flat) dither: i32,
#endif
}

@vertex
fn vertex(input: Vertex, @location(8) tangent: vec3f, @location(9) binormal: vec3f) -> BodyVertex {
    let instance = input.instance_index;
    let model = get_world_from_local(instance);
    var out: BodyVertex;
#ifdef SKINNED
    let skin = skinning::skin_model(input.joint_indices, input.joint_weights, instance);
    out.world_position = skin * vec4f(input.position, 1.0);
    out.normal = (skin * vec4f(input.normal, 0.0)).xyz;
#else
    out.world_position = model * vec4f(input.position, 1.0);
    out.normal = (model * vec4f(input.normal, 0.0)).xyz;
#endif
    out.position = position_world_to_clip(out.world_position.xyz);
    // The original skins positions and normals in stream 0. The tangent
    // and binormal come from the separate static stream.
    out.tangent = (model * vec4f(tangent, 0.0)).xyz;
    out.binormal = (model * vec4f(binormal, 0.0)).xyz;
    out.uv = input.uv;
#ifdef VISIBILITY_RANGE_DITHER
    out.dither = get_visibility_range_dither_level(instance, model[3]);
#endif
    return out;
}

fn visibility(in: BodyVertex, normal: vec3f) -> f32 {
#ifdef GRID_DAY_SHADOW_MASK
    let extent = textureDimensions(day_shadow_mask);
    let pixel = vec2u(in.position.xy);
    if all(extent > vec2u(1)) && all(pixel < extent) {
        return textureLoad(day_shadow_mask, vec2i(pixel), 0).r;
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

fn input_row(row: i32) -> vec4f {
    var words: vec4f;
    for (var i = 0; i < 4; i += 1) {
        words[i] = bitcast<f32>(pack4x8unorm(textureLoad(body_inputs, vec2i(4 * row + i, 0), 0)));
    }
    return words;
}

fn scene_inputs() -> Inputs {
    return Inputs(
        FinishLight(input_row(0), input_row(1), input_row(2), input_row(3)),
        input_row(4),
        input_row(5),
        input_row(6),
    );
}

@fragment
fn fragment(in: BodyVertex) -> @location(0) vec4f {
    let body = scene_inputs();
#ifdef VISIBILITY_RANGE_DITHER
    visibility_range_dither(in.position, in.dither);
#endif
    let diffuse = textureSample(diffuse_map, body_sampler, in.uv);
    let xyz = 2.0 * textureSample(normal_map, body_sampler, in.uv).xwz - vec3f(1.0);
    let normal = normalize(in.tangent * xyz.x + in.binormal * xyz.y + in.normal * xyz.z);
    let gloss = textureSample(specular_map, body_sampler, in.uv);
    let specular = gloss.r;
    let mask = textureSample(tint_mask, body_sampler, in.uv).rgb;
    let untinted = saturate(1.0 - dot(mask, vec3f(1.0)));
    let tint = saturate(suit[0].rgb * mask.r + suit[1].rgb * mask.g + suit[2].rgb * mask.b + untinted);

    let ray = in.world_position.xyz - view.world_position;
    let sun = body.light.direction.xyz;
    let n_dot_l = dot(normal, sun);
    var visible = visibility(in, normal);
#ifdef SKINNED
    visible = min(visible, shell_visibility(in.world_position, in.position.xy));
#endif
    let direct = body.light.sun.rgb * saturate(n_dot_l) * (1.0 + 0.8 * (visible - 1.0) * body.light.sun.w);
    let fill = (body.light.ambient.rgb + 0.5 * (1.0 - n_dot_l) * body.light.back.rgb) * body.specular_ao.w;
    let highlight = pow(saturate(dot(reflect(normalize(ray), normal), sun)), 13.0);
    let glint = body.specular_ao.rgb * (1.6 * specular) * highlight * (0.2 + 0.8 * visible);
    let fog = saturate((length(ray) - 30.0) * body.fog_range.x) * body.fog.w;
    var lit = diffuse.rgb * tint * (direct + fill) + glint;
#ifdef GRID_CHARACTER_HEAD
    // fp_new_head: where the gloss map's green marks skin, light scattered at
    // the edges and three highlight lobes replace the single one.
    let mirrored = reflect(normalize(ray), normal);
    let reflected = linear_to_srgb(textureSample(cube_map, body_sampler, vec3f(mirrored.xy, -mirrored.z)).rgb)
        * (0.8 * gloss.r * gloss.b * edges[0].w);
    lit += reflected;
    let facing = abs(dot(normal, normalize(ray)));
    let falloff = textureSample(falloff_map, body_sampler, vec2f(1.0 - facing, 0.75)).r;
    if gloss.g > 0.0 {
        let sunward = saturate(n_dot_l);
        let scattered = (edges[0].rgb * sunward + edges[1].rgb * (1.0 - sunward))
            * falloff * (0.2 + 0.8 * visible) * gloss.g;
        let along = saturate(dot(reflect(normalize(ray), normal), sun));
        let lobes = 0.015 * pow(along, 2.0) + 0.5 * pow(along, 5.0) + 0.15 * pow(along, 32.0);
        lit = diffuse.rgb * tint * (direct + fill) + reflected + scattered + 1.6 * specular * body.light.sun.rgb * lobes;
    }
#endif
    let code = mix(lit, body.fog.rgb, fog);
    return vec4f(srgb_to_linear(saturate(code)), diffuse.a);
}
