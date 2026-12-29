// Authored vehicle materials; compatible main views blend in scene codes.
#import bevy_pbr::{
    forward_io::VertexOutput,
    mesh_bindings::mesh,
    mesh_view_bindings::{view, lights},
    mesh_view_types::DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT,
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions,
    shadows::fetch_directional_shadow,
}
#import bevy_render::color_operations as transfer
#ifdef GRID_LAMP_SAVED_BASIS
#import bevy_pbr::{forward_io::Vertex, mesh_functions, view_transformations::position_world_to_clip}
#endif
#ifdef GRID_ENCODED_LAMP_COVER
#import grid_app::encoded_lamp_attachments::{EncodedCoverOutput, encoded_cover_output}
#endif

struct Light {
    sun: vec4f,
    back: vec4f,
    ambient: vec4f,
    direction: vec4f,
}

struct Parameters {
    environment: vec4f,
    fresnel: vec4f,
    specular: vec4f,
    light: Light,
    fog: vec4f,
    window: u32,
    cube_mode: u32,
    cabin: u32,
}

#import grid::vehicle_cube_transfer::unpack_colour

#ifdef BINDLESS
#import bevy_render::bindless::{bindless_samplers_filtering, bindless_textures_2d, bindless_textures_cube}
#import grid::cockpit_ownership::lamp_indices
@group(#{MATERIAL_BIND_GROUP}) @binding(101) var<storage> lamp_parameters: array<Parameters>;
#else
@group(#{MATERIAL_BIND_GROUP}) @binding(50) var<uniform> lamp_parameters: Parameters;
@group(#{MATERIAL_BIND_GROUP}) @binding(51) var lamp_cube: texture_cube<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(52) var lamp_cube_sampler: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(53) var lamp_packed: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(54) var lamp_packed_sampler: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(55) var lamp_normal: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(56) var lamp_normal_sampler: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(57) var packed_cube: texture_cube<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(58) var packed_cube_sampler: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(59) var packed_validity: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(60) var lamp_shared_light: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(61) var vehicle_display: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(63) var cabin_depth: texture_2d<f32>;
#endif

#ifdef GRID_LINEAR_LAMP_COVER
fn display_word(index: u32, column: i32, row: i32) -> f32 {
#ifdef BINDLESS
    let bits = textureLoad(bindless_textures_2d[index], vec2i(column, row), 0);
#else
    let bits = textureLoad(vehicle_display, vec2i(column, row), 0);
#endif
    return bitcast<f32>(pack4x8unorm(bits));
}
#endif

// One float of the shared timeline light (one Rgba8Unorm texel, exact bits).
fn shared_light_word(index: u32, i: i32) -> f32 {
#ifdef BINDLESS
    let texel = textureLoad(bindless_textures_2d[index], vec2i(i, 0), 0);
#else
    let texel = textureLoad(lamp_shared_light, vec2i(i, 0), 0);
#endif
    return bitcast<f32>(pack4x8unorm(texel));
}

fn shared_light_row(index: u32, row: i32) -> vec4f {
    return vec4f(
        shared_light_word(index, 4 * row),
        shared_light_word(index, 4 * row + 1),
        shared_light_word(index, 4 * row + 2),
        shared_light_word(index, 4 * row + 3),
    );
}

#ifdef GRID_LAMP_SAVED_BASIS
struct LampVertexOutput {
    @builtin(position) position: vec4f,
    @location(0) world_position: vec4f,
    @location(1) world_normal: vec3f,
    @location(2) uv: vec2f,
    @location(3) uv_b: vec2f,
#ifdef VERTEX_TANGENTS
    @location(4) world_tangent: vec4f,
#endif
#ifdef VERTEX_COLORS
    @location(5) color: vec4f,
#endif
#ifdef VERTEX_OUTPUT_INSTANCE_INDEX
    @location(6) @interpolate(flat) instance_index: u32,
#endif
#ifdef VISIBILITY_RANGE_DITHER
    @location(7) @interpolate(flat) visibility_range_dither: i32,
#endif
    @location(10) @interpolate(perspective, centroid) saved_tangent: vec3f,
    @location(11) @interpolate(perspective, centroid) saved_binormal: vec3f,
    @location(12) @interpolate(perspective, centroid) saved_normal: vec3f,
}

@vertex
fn lamp_vertex(
    in: Vertex,
    @location(8) tangent: vec3f,
    @location(9) binormal: vec3f,
    @location(10) normal: vec3f,
) -> LampVertexOutput {
    var out: LampVertexOutput;
    let instance = in.instance_index;
    let world = mesh_functions::get_world_from_local(instance);
    out.world_position = mesh_functions::mesh_position_local_to_world(world, vec4f(in.position, 1.0));
    out.position = position_world_to_clip(out.world_position.xyz);
#ifdef GRID_LAMP_NATIVE_COVER_RASTER
    // The sample locations are relative to the integer D3D9 pixel centre.
    // Translate the viewport origin, preserving homogeneous depth.
    let phase = vec2f(1.0, -1.0) * out.position.w / view.viewport.zw;
    out.position += vec4f(phase, 0.0, 0.0);
#endif
    out.world_normal = mesh_functions::mesh_normal_local_to_world(in.normal, instance);
    out.saved_tangent = (world * vec4f(tangent, 0.0)).xyz;
    out.saved_binormal = (world * vec4f(binormal, 0.0)).xyz;
    out.saved_normal = (world * vec4f(normal, 0.0)).xyz;
    out.uv = in.uv;
    out.uv_b = in.uv_b;
#ifdef VERTEX_TANGENTS
    out.world_tangent = mesh_functions::mesh_tangent_local_to_world(world, in.tangent, instance);
#endif
#ifdef VERTEX_COLORS
    out.color = in.color;
#endif
#ifdef VERTEX_OUTPUT_INSTANCE_INDEX
    out.instance_index = instance;
#endif
#ifdef VISIBILITY_RANGE_DITHER
    out.visibility_range_dither = mesh_functions::get_visibility_range_dither_level(instance, world[3]);
#endif
    return out;
}

fn lamp_mapped_normal(
    geometric: vec3f, encoded: vec3f, weight: f32, t: vec3f, b: vec3f, n: vec3f,
) -> vec3f {
    // Both lamp normals are RGB UNORM. The VP exports 1 - saved red; the
    // fragment normalizes in tangent space before applying the saved frame.
    let authored = vec3f(0.0, 0.0, 1.0) + weight * (2.0 * encoded - vec3f(1.0, 1.0, 2.0));
    let length2 = dot(authored, authored);
    if length2 > 1e-12 {
        let local = authored * inverseSqrt(length2);
        let mapped = t * local.x + b * local.y + n * local.z;
        if dot(mapped, mapped) > 1e-12 {
            return mapped;
        }
    }
    return geometric;
}
#endif

fn lamp_shadow(in: VertexOutput, normal: vec3f) -> f32 {
    let z = (view.view_from_world * in.world_position).z;
    for (var i = 0u; i < lights.n_directional_lights; i += 1u) {
        if (lights.directional_lights[i].flags & DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT) != 0u {
            return fetch_directional_shadow(i, in.world_position, normal, z, in.position.xy);
        }
    }
    return 1.0;
}

// Shift numerator and reciprocal W separately for the D3D9 integer centre.
fn integer_phase(value: vec3f, reciprocal_w: f32, shifted_w: f32) -> vec3f {
    let numerator = value * reciprocal_w;
    let shifted = numerator - 0.5 * (dpdxFine(numerator) + dpdyFine(numerator));
    return select(value, shifted / max(shifted_w, 1e-10), shifted_w > 1e-10);
}

#ifdef GRID_CABIN_BASIC
#ifdef GRID_COCKPIT_PRIORITY
#import grid::cockpit_ownership::head_cam_ownership

// Unlike the separate cockpit meshes, this surface is also in the caster
// set. Compare the receiver plane at the texel centre, not the fragment's
// depth at a different lateral position. Work in metres relative to the eye.
fn cabin_exposed(world: vec3f, face: vec3f, index: u32) -> bool {
    let m = view.local_clip_from_relative_world;
    let p = world - view.world_position;
    let clip = m * vec4f(p, 1.0);
    if clip.w == 0.0 || any(abs(clip.xy) >= vec2f(1.0)) || clip.z <= 0.0 || clip.z >= 1.0 {
        return false;
    }
#ifdef BINDLESS
    let extent = textureDimensions(bindless_textures_2d[index]);
#else
    let extent = textureDimensions(cabin_depth);
#endif
    if any(extent <= vec2u(1)) {
        return false;
    }
    let pixel = (clip.xy * vec2f(0.5, -0.5) + 0.5) * vec2f(extent);
    let at = vec2i(floor(pixel));
#ifdef BINDLESS
    let packed = pack4x8unorm(textureLoad(bindless_textures_2d[index], at, 0));
#else
    let packed = pack4x8unorm(textureLoad(cabin_depth, at, 0));
#endif
    if packed == 0xffffffffu {
        return false;
    }
    let basis = transpose(mat3x3f(m[0].xyz, m[1].xyz, m[2].xyz));
    let eye_facing = face * sign(dot(face, -p));
    if dot(eye_facing, basis[2]) <= 0.0 {
        return false;
    }
    let centre = (vec2f(at) + 0.5 - pixel) * vec2f(2.0, -2.0) / vec2f(extent);
    let delta = vec3f(centre, bitcast<f32>(packed) - clip.z);
    let world_delta = basis[0] * (delta.x / dot(basis[0], basis[0]))
        + basis[1] * (delta.y / dot(basis[1], basis[1]))
        + basis[2] * (delta.z / dot(basis[2], basis[2]));
    let span = max(max(2.0 / length(basis[0]), 2.0 / length(basis[1])), 1.0 / length(basis[2]));
    let roundoff = 1.1920929e-7 * (abs(world) + abs(view.world_position) + vec3f(span));
    return packed == 0u || dot(eye_facing, world_delta) <= dot(abs(eye_facing), roundoff);
}
#endif
#ifdef GRID_DAY_SHADOW_MASK
@group(0) @binding(39) var day_shadow_mask: texture_2d<f32>;
#endif

fn cabin_visibility(in: VertexOutput) -> f32 {
#ifdef GRID_DAY_SHADOW_MASK
    // The view group binds the full-size tent only after Day recorded it
    // for this frame; otherwise it binds the 1x1 placeholder.
    let extent = textureDimensions(day_shadow_mask);
    let pixel = vec2u(in.position.xy);
    if all(extent > vec2u(1)) && all(pixel < extent) {
        return textureLoad(day_shadow_mask, vec2i(pixel), 0).r;
    }
#endif
    return lamp_shadow(in, normalize(in.world_normal));
}
#endif

#ifdef GRID_LENS_CENTRE_DEPTH
// Centre depth of a blended lens. The sampled resolve supplies all colour.
// Keep the same visibility test as the regular centre pass.
@fragment
fn centre_depth(in: VertexOutput) -> @location(0) vec4f {
#ifdef VISIBILITY_RANGE_DITHER
    pbr_functions::visibility_range_dither(in.position, in.visibility_range_dither);
#endif
    return vec4f(0.0);
}
#else
@fragment
fn fragment(
    in: VertexOutput,
    @builtin(front_facing) front: bool,
#ifdef GRID_COCKPIT_MSAA
    @builtin(sample_index) sample: u32,
#endif
#ifdef GRID_LAMP_SAVED_BASIS
    @location(10) @interpolate(perspective, centroid) saved_tangent: vec3f,
    @location(11) @interpolate(perspective, centroid) saved_binormal: vec3f,
    @location(12) @interpolate(perspective, centroid) saved_normal: vec3f,
#endif
) ->
#ifdef GRID_ENCODED_LAMP_COVER
    EncodedCoverOutput
#else
    @location(0) vec4f
#endif
{
#ifdef VISIBILITY_RANGE_DITHER
    pbr_functions::visibility_range_dither(in.position, in.visibility_range_dither);
#endif
#ifdef BINDLESS
    let slot = mesh[in.instance_index].material_and_lightmap_bind_group_slot & 0xffffu;
    let ix = lamp_indices[slot];
    var k = lamp_parameters[ix.parameters];
    let shared_index = ix.shared_light;
#else
    var k = lamp_parameters;
    let shared_index = 0u;
#endif
    // A timeline material carries a marker; its light and cabin fog are shared.
    if k.light.back.w > 0.0 {
        k.light = Light(
            shared_light_row(shared_index, 0),
            shared_light_row(shared_index, 1),
            shared_light_row(shared_index, 2),
            shared_light_row(shared_index, 3),
        );
        if k.cabin != 0u {
            k.fog = shared_light_row(shared_index, 4);
            k.environment.w = shared_light_row(shared_index, 5).x;
        }
    }
#ifdef GRID_CABIN_BASIC
    var diffuse_input = in;
#ifdef GRID_CABIN_INTEGER_UV
#ifdef VERTEX_UVS_A
    let reciprocal_w = in.position.w;
    let shifted_w = reciprocal_w - 0.5 * (dpdxFine(reciprocal_w) + dpdyFine(reciprocal_w));
    diffuse_input.uv = integer_phase(vec3f(in.uv, 0.0), reciprocal_w, shifted_w).xy;
#endif
#endif
    let texel = pbr_input_from_standard_material(diffuse_input, front).material.base_color;
#ifdef GRID_COCKPIT_PRIORITY
    // Depth is affine in NDC. Pull its plane back to world space
    // without differencing two nearly equal world positions. Helper
    // lanes must evaluate these derivatives before the ownership discard.
    let viewport = view.main_pass_viewport;
    let uv = (in.position.xy - viewport.xy) / viewport.zw;
    let ndc = (uv - 0.5) * vec2f(2.0, -2.0);
    let slope = vec2f(dpdxFine(in.position.z), -dpdyFine(in.position.z)) * (0.5 * viewport.zw);
    let clip_plane = vec4f(-slope, 1.0, dot(slope, ndc) - in.position.z);
    let plane = (transpose(view.clip_from_world) * clip_plane).xyz;
#ifndef GRID_COCKPIT_MSAA
    let sample = 0u;
#endif
    let ownership = head_cam_ownership(vec2u(in.position.xy), in.instance_index, sample);
    if ownership == 2u {
        discard;
    }
#endif
    let visibility = cabin_visibility(in);
    // fp_basic keeps the perspective-interpolated normal's length.
    let normal = in.world_normal;
    let n_dot_l = dot(normal, k.light.direction.xyz);
    var sun = k.light.sun.rgb;
#ifdef GRID_COCKPIT_PRIORITY
    if ownership == 1u {
#ifdef BINDLESS
        let depth_index = ix.cabin_depth;
#else
        let depth_index = 0u;
#endif
        // Keep the normal Day term for exposed surfaces; the body may
        // additionally block direct light and glints, never the fill.
        if n_dot_l <= 0.0 || !cabin_exposed(in.world_position.xyz, plane, depth_index) {
            sun = vec3f(0.0);
        }
    }
#endif
    let incident = sun * saturate(n_dot_l) * mix(1.0, visibility, k.light.sun.w)
        + 0.5 * (1.0 - n_dot_l) * k.light.back.rgb + k.light.ambient.rgb;
    let ray = in.world_position.xyz - view.world_position.xyz;
    let reflected_ray = reflect(normalize(ray), normal);
    let glint = pow(saturate(dot(reflected_ray, k.light.direction.xyz)), k.specular.x);
    let specular = sun * visibility * (0.5 * k.specular.y) * glint;
    let fog = saturate((length(ray) - 30.0) * k.environment.w) * k.fog.w;
    let code = mix(texel.rgb * incident + specular, k.fog.rgb, fog);
    return vec4f(transfer::srgb_to_linear(saturate(code)), texel.a);
#else
    let window = k.window != 0u;
    var shading_input = in;
    var window_normal = in.world_normal;
    var view_delta = view.world_position.xyz - in.world_position.xyz;
#ifdef GRID_WINDOW_INTEGER_PHASE
#ifndef GRID_LAMP_NATIVE_COVER_RASTER
    // Keep an unmodified input for coverage, output depth, fog and the
    // shadow lookup. The shift belongs to the material operands alone.
    let reciprocal_w = in.position.w;
    let shifted_w = reciprocal_w - 0.5 * (dpdxFine(reciprocal_w) + dpdyFine(reciprocal_w));
#ifdef VERTEX_UVS_A
    // Both blended families sample diffuse colour and opacity at the
    // original pixel centre. Raster coverage stays on the input position.
    let uv = integer_phase(vec3f(in.uv, 0.0), reciprocal_w, shifted_w);
    shading_input.uv = uv.xy;
#endif
    window_normal = integer_phase(window_normal, reciprocal_w, shifted_w);
    let shifted_view = integer_phase(view_delta, reciprocal_w, shifted_w);
    view_delta = select(view_delta, shifted_view, window);
#endif
#endif
    var pbr = pbr_input_from_standard_material(shading_input, front);
    let texel = pbr.material.base_color;
    var diffuse_rgb = texel.rgb;
#ifdef VERTEX_UVS_A
    var pod_uv = in.uv;
#ifdef GRID_POD_INTEGER_UV
    // Keep the existing coverage alpha and prepass on their unshifted UV.
    // The pod's diffuse RGB, saved normal and packed mask share the colour UV.
    let reciprocal_w = in.position.w;
    let shifted_w = reciprocal_w - 0.5 * (dpdxFine(reciprocal_w) + dpdyFine(reciprocal_w));
    pod_uv = integer_phase(vec3f(in.uv, 0.0), reciprocal_w, shifted_w).xy;
    shading_input.uv = pod_uv;
    diffuse_rgb = pbr_input_from_standard_material(shading_input, front).material.base_color.rgb;
#endif
#endif
#ifndef GRID_LINEAR_LAMP_COVER
    // Same AlphaMode::Mask material and sampled base alpha as stock prepass.
    pbr.material.base_color = pbr_functions::alpha_discard(pbr.material, texel);
#endif
    // The original window program uses the interpolated normal directly.
    let geometric = select(normalize(in.world_normal), in.world_normal, window);
    var n = select(geometric, window_normal, window);
#ifdef GRID_LAMP_SAVED_BASIS
#ifdef BINDLESS
    let encoded = textureSample(bindless_textures_2d[ix.normal],
        bindless_samplers_filtering[ix.normal_sampler], pod_uv).rgb;
#else
    let encoded = textureSample(lamp_normal, lamp_normal_sampler, pod_uv).rgb;
#endif
    n = lamp_mapped_normal(geometric, encoded, in.uv_b.x, saved_tangent, saved_binormal, saved_normal);
#endif
    let v = normalize(view_delta);
    let r = reflect(-v, n);
    let cube_direction = vec3f(r.xy, -r.z);
    var cube_is_packed = k.cube_mode == 1u;
    var cube: vec4f;
    if k.cube_mode == 2u {
#ifdef BINDLESS
        cube_is_packed = textureLoad(bindless_textures_2d[ix.packed_validity], vec2i(0), 0).r > 0.5;
        if cube_is_packed {
            cube = textureSampleLevel(bindless_textures_cube[ix.packed_cube],
                bindless_samplers_filtering[ix.packed_cube_sampler], cube_direction, 0.0);
        }
#else
        cube_is_packed = textureLoad(packed_validity, vec2i(0), 0).r > 0.5;
        if cube_is_packed {
            cube = textureSampleLevel(packed_cube, packed_cube_sampler, cube_direction, 0.0);
        }
#endif
    }
    if !cube_is_packed || k.cube_mode == 1u {
#ifdef BINDLESS
        cube = textureSampleLevel(bindless_textures_cube[ix.cube],
            bindless_samplers_filtering[ix.cube_sampler], cube_direction, 0.0);
#else
        cube = textureSampleLevel(lamp_cube, lamp_cube_sampler, cube_direction, 0.0);
#endif
    }
#ifdef BINDLESS
#ifndef GRID_LINEAR_LAMP_COVER
#ifdef VERTEX_UVS_A
    let packed = textureSample(bindless_textures_2d[ix.packed],
        bindless_samplers_filtering[ix.packed_sampler], pod_uv);
#else
    let packed = vec4f(1.0);
#endif
#endif
#else
#ifndef GRID_LINEAR_LAMP_COVER
#ifdef VERTEX_UVS_A
    let packed = textureSample(lamp_packed, lamp_packed_sampler, pod_uv);
#else
    let packed = vec4f(1.0);
#endif
#endif
#endif
    let c = saturate(dot(n, v));
    var fresnel = mix(k.fresnel.x, k.fresnel.y,
        1.0 / (1.0 + pow(k.environment.w, 20.0*c - 10.0)));
    // Native screen visibility is independent of the normal map. Keep
    // the existing Bevy shadow lookup and its geometric-normal bias.
    var shadow = lamp_shadow(in, geometric);
    if window {
        shadow = select(1.0, shadow, front);
    }
    let sun = k.light.sun.rgb;
    let angle = dot(n, k.light.direction.xyz);
    let incident = sun * saturate(angle) * mix(1.0, shadow, k.light.sun.w)
        + 0.5 * (1.0 - angle) * k.light.back.rgb + k.light.ambient.rgb;
    var albedo = transfer::linear_to_srgb(diffuse_rgb);
    var code_reflection = transfer::linear_to_srgb(max(cube.rgb, vec3f(0.0)));
    if cube_is_packed {
        code_reflection = unpack_colour(cube);
    }
    let reflected = code_reflection * k.environment.rgb
        * saturate(shadow + k.fresnel.w);
    let spec = shadow * k.specular.y *
        pow(max(saturate(dot(r, k.light.direction.xyz)), 1e-6), k.specular.x);
    // The projected lamp emission atlas is an existing linear UNORM upload.
    let signal = pbr.material.emissive.rgb;
#ifdef GRID_LINEAR_LAMP_COVER
    var dust_gate = 1.0;
#ifdef VERTEX_UVS_A
#ifdef VERTEX_OUTPUT_INSTANCE_INDEX
    // S2 and the clean/crack input use the same material UV lane. Keep
    // its gradients outside instance-dependent control flow.
    let dust_uv = shading_input.uv;
    let dx = dpdx(dust_uv);
    let dy = dpdy(dust_uv);
    if (k.window & 2u) != 0u {
        let car_row = i32(mesh[in.instance_index].tag >> 3u);
        if car_row > 0 {
#ifdef BINDLESS
            let display_index = ix.vehicle_display;
            let dust_red = textureSampleGrad(bindless_textures_2d[ix.packed],
                bindless_samplers_filtering[ix.packed_sampler], dust_uv, dx, dy).r;
#else
            let display_index = 0u;
            let dust_red = textureSampleGrad(lamp_packed, lamp_packed_sampler, dust_uv, dx, dy).r;
#endif
            let dust = dust_red * display_word(display_index, 0, car_row) *
                display_word(display_index, 3, 0);
            if dust > 0.0 {
                let tint = vec3f(
                    display_word(display_index, 0, 0),
                    display_word(display_index, 1, 0),
                    display_word(display_index, 2, 0),
                );
                albedo = mix(albedo, tint, dust);
                dust_gate = saturate(1.0 - 2.0 * dust);
            }
        }
    }
#endif
#endif
    fresnel *= dust_gate;
    let glint = 0.5 * spec * dust_gate;
    // Both intact glazing families use GhostCarValues=(1,1,1,0) in a race.
    let alpha = saturate(saturate(4.5 * texel.a) * (mix(texel.a, 1.0, fresnel) + glint));
    let code = mix(albedo * incident, reflected, fresnel) + sun * glint + select(signal, vec3f(0.0), window);
#else
    // Captured opaque pod: AO = 1 + occlusionMapScale * (mask.g - 1).
    // Scale comes from the same material tuning record as the highlight.
#ifdef GRID_LAMP_SAVED_BASIS
    let ao = mix(1.0, packed.g, k.specular.z);
#else
    let ao = packed.g;
#endif
    let gate = saturate(2.0 * packed.a);
    let alpha = 1.0;
    let code = mix(albedo * incident * ao, reflected * saturate(ao + k.fresnel.z),
        fresnel * gate) + sun * spec * packed.a + signal;
#endif
    let fogged = pbr_functions::main_pass_post_lighting_processing(
        pbr, vec4f(transfer::srgb_to_linear(saturate(code)), alpha),
    );
    let working = vec4f(fogged.rgb, alpha);
#ifdef GRID_ENCODED_LAMP_COVER
    return encoded_cover_output(working);
#else
    return working;
#endif
#endif
}
#endif
