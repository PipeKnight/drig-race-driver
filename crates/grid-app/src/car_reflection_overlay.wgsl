// Car reflection overlay (docs/CAR_REFLECTIONS.md). Independently authored
// after the arithmetic of the original's car paint program: the lit colour
// moves toward the environment colour by the Fresnel weight, then (paint) toward
// the sun's metallic tint, and the sun's highlight is added. Blended
// premultiplied over the already drawn part: colour = what the part gains,
// alpha = the share of the part that is replaced.
#import bevy_pbr::{
    forward_io::VertexOutput,
    mesh_view_bindings::{view, lights},
    mesh_view_types::DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT,
    pbr_types::pbr_input_new,
    pbr_functions::main_pass_post_lighting_processing,
    shadows::fetch_directional_shadow,
}

#import bevy_pbr::mesh_bindings::mesh
#import bevy_render::bindless::{bindless_samplers_filtering, bindless_textures_2d, bindless_textures_cube}

// Overlay's constants (OverlayUniform).
#import bevy_render::color_operations as finish_transfer
#import grid::vehicle_cube_transfer::unpack_colour
#ifdef GRID_NIGHT_VEHICLE_RECEIVER
#import grid::night_lights_vehicle::shadowed_rgb
#endif
#ifdef GRID_PAINT_SAVED_BASIS
#import bevy_pbr::{forward_io::Vertex, mesh_functions, view_transformations::position_world_to_clip}
#endif

struct SourceFinishLight {
    sun: vec4<f32>,
    back: vec4<f32>,
    ambient: vec4<f32>,
    direction: vec4<f32>,
}

struct OverlayConstants {
    // EnvironmentColour (rgb), FresnelPower.
    environment: vec4<f32>,
    // FresnelMin, FresnelMax, 1 when the part's own alpha scales the weight
    // (glass), 1 when the authored finish's diffuse sample is already encoded.
    fresnel: vec4<f32>,
    // The paint program's gates: 1 when they apply, OcclusionMapScale, and the
    // SpecularValues z and w floors added to the occlusion and the shadow.
    paint: vec4<f32>,
    // A tuned material's sun terms: SpecularValues x (highlight power) and y
    // (strength), MetallicSpecularValues x (tint power) and y (tint scale).
    sun_terms: vec4<f32>,
    // MetallicSpecularValues z (falloff), the program (0 none, 1 paint, 2
    // window glass, 3 sidewall, 4 tread, 5 disc and matt lamp parts, 6 matte), the
    // glass dust flag or, for program 5, the alpha it is cut out at, and the
    // cube mode (0 working, 1 legacy packed, 2 GPU-selected).
    sun_program: vec4<f32>,
    // GhostCarValues: x scales the output alpha, z sets how far the glass
    // reflection and highlight raise the pane's alpha, w floors the sun's
    // shadow.
    ghost: vec4<f32>,
    source_light: SourceFinishLight,
    has_scratch: f32,
    has_disc_emissive: f32,
}

#ifdef BINDLESS
// The bindless index table: one row per overlay, in binding order.
struct OverlayIndices {
    constants: u32,
    cube: u32,
    cube_sampler: u32,
    base: u32,
    base_sampler: u32,
    // The material's packed map (linear); white when absent.
    mask: u32,
    mask_sampler: u32,
    packed_cube: u32,
    packed_cube_sampler: u32,
    packed_validity: u32,
    normal_high: u32,
    normal_high_sampler: u32,
    normal_low: u32,
    normal_low_sampler: u32,
    detail: u32,
    detail_sampler: u32,
    // Binding 16 is the constants array, not an index-table resource.
    unused_16: u32,
    finish_light: u32,
    vehicle_display: u32,
}
@group(#{MATERIAL_BIND_GROUP}) @binding(0) var<storage> overlay_indices: array<OverlayIndices>;
@group(#{MATERIAL_BIND_GROUP}) @binding(16) var<storage> overlay_constants: array<OverlayConstants>;
#else
@group(#{MATERIAL_BIND_GROUP}) @binding(0) var<uniform> overlay_constants: OverlayConstants;
@group(#{MATERIAL_BIND_GROUP}) @binding(1) var cube: texture_cube<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(2) var cube_sampler: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(3) var base: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(4) var base_sampler: sampler;
// The material's packed map (linear); white when absent.
@group(#{MATERIAL_BIND_GROUP}) @binding(5) var mask: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(6) var mask_sampler: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(7) var packed_cube: texture_cube<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(8) var packed_cube_sampler: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(9) var packed_validity: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(14) var detail_map: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(15) var detail_sampler: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(17) var finish_light: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(18) var vehicle_display: texture_2d<f32>;
#ifdef GRID_PAINT_SAVED_BASIS
#ifdef GRID_PAINT_LOW_BANK
@group(#{MATERIAL_BIND_GROUP}) @binding(12) var paint_normal: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(13) var paint_normal_sampler: sampler;
#else
@group(#{MATERIAL_BIND_GROUP}) @binding(10) var paint_normal: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(11) var paint_normal_sampler: sampler;
#endif
#endif
#endif

#ifdef GRID_PAINT_SAVED_BASIS
struct PaintVertexOutput {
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
    @location(12) @interpolate(perspective, centroid) saved_normal: vec4f,
}

@vertex
fn paint_vertex(
    in: Vertex,
    @location(8) tangent: vec3f,
    @location(9) binormal: vec3f,
    @location(10) normal: vec4f,
) -> PaintVertexOutput {
    // Same raster inputs as Bevy's rigid vertex path; carry the paint
    // axes as additional varyings without altering UV, depth, or motion.
    var out: PaintVertexOutput;
    let instance = in.instance_index;
    let world = mesh_functions::get_world_from_local(instance);
    out.world_position = mesh_functions::mesh_position_local_to_world(world, vec4f(in.position, 1.0));
    out.position = position_world_to_clip(out.world_position.xyz);
    out.world_normal = mesh_functions::mesh_normal_local_to_world(in.normal, instance);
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
    out.saved_tangent = (world * vec4f(tangent, 0.0)).xyz;
    out.saved_binormal = (world * vec4f(binormal, 0.0)).xyz;
    out.saved_normal = vec4f((world * vec4f(normal.xyz, 0.0)).xyz, normal.w);
    return out;
}

fn paint_mapped_normal(
    geometric: vec3f, encoded: vec3f, weight: f32, t: vec3f, b: vec3f, n: vec3f,
) -> vec3f {
    let local = vec3f(0.0, 0.0, 1.0) + weight * (2.0 * encoded - vec3f(1.0, 1.0, 2.0));
    let length2 = dot(local, local);
    if length2 <= 1e-12 {
        return geometric;
    }
    let unit_local = local * inverseSqrt(length2);
    // The pixel program takes this combination raw, including its length.
    return t * unit_local.x + b * unit_local.y + n * unit_local.z;
}
#ifdef GRID_PAINT_INTEGER_PHASE
fn paint_integer_phase(value: vec4f, reciprocal_w: f32, shifted_w: f32, weight: f32) -> vec4f {
    let numerator = value * reciprocal_w;
    let shifted = numerator - 0.5 * (dpdxFine(numerator) + dpdyFine(numerator));
    return select(value, mix(value, shifted / max(shifted_w, 1e-10), weight), weight > 0.0 && shifted_w > 1e-10);
}
#endif
#endif

const PI: f32 = 3.141592653589793;

// The sun: the first directional light that casts shadows, else the first.
fn sun_index() -> u32 {
    for (var i = 0u; i < lights.n_directional_lights; i += 1u) {
        if (lights.directional_lights[i].flags & DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT) != 0u {
            return i;
        }
    }
    return 0u;
}

// One float of the shared timeline finish light (FINISH_LIGHT): its four
// bytes are one RGBA8 texel.
fn finish_light_word(index: u32, i: i32) -> f32 {
#ifdef BINDLESS
    let texel = textureLoad(bindless_textures_2d[index], vec2i(i, 0), 0);
#else
    let texel = textureLoad(finish_light, vec2i(i, 0), 0);
#endif
    return bitcast<f32>(pack4x8unorm(texel));
}

fn finish_light_row(index: u32, row: i32) -> vec4<f32> {
    return vec4(
        finish_light_word(index, 4 * row),
        finish_light_word(index, 4 * row + 1),
        finish_light_word(index, 4 * row + 2),
        finish_light_word(index, 4 * row + 3),
    );
}

// Exact f32 words, like FINISH_LIGHT. Row zero stores the track tint.
fn vehicle_display_word(index: u32, column: u32, row: u32) -> f32 {
    let at = vec2i(i32(column), i32(row));
#ifdef BINDLESS
    let texel = textureLoad(bindless_textures_2d[index], at, 0);
#else
    let texel = textureLoad(vehicle_display, at, 0);
#endif
    return bitcast<f32>(pack4x8unorm(texel));
}

// The sun's shadow at the fragment, 1 when lit or when no sun casts.
#ifdef GRID_DAY_SHADOW_MASK
@group(0) @binding(39) var day_shadow_mask: texture_2d<f32>;
#endif

fn sun_shadow(in: VertexOutput, n: vec3<f32>, authored_paint: bool) -> f32 {
#ifdef GRID_DAY_SHADOW_MASK
    let extent = textureDimensions(day_shadow_mask);
    let pixel = vec2u(in.position.xy);
    if authored_paint && all(extent > vec2u(1)) && all(pixel < extent) {
        return textureLoad(day_shadow_mask, vec2i(pixel), 0).r;
    }
#endif
    let view_z = dot(vec4(
        view.view_from_world[0].z,
        view.view_from_world[1].z,
        view.view_from_world[2].z,
        view.view_from_world[3].z,
    ), in.world_position);
    let i = sun_index();
    if i < lights.n_directional_lights
        && (lights.directional_lights[i].flags & DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT) != 0u {
        return fetch_directional_shadow(i, in.world_position, n, view_z, in.position.xy);
    }
    return 1.0;
}

@fragment
fn fragment(
    in: VertexOutput, @builtin(front_facing) front: bool,
#ifdef GRID_PAINT_SAVED_BASIS
    @location(10) @interpolate(perspective, centroid) saved_tangent: vec3f,
    @location(11) @interpolate(perspective, centroid) saved_binormal: vec3f,
    @location(12) @interpolate(perspective, centroid) saved_normal: vec4f,
#endif
) -> @location(0) vec4<f32> {
#ifdef BINDLESS
    let slot = mesh[in.instance_index].material_and_lightmap_bind_group_slot & 0xffffu;
    let ix = overlay_indices[slot];
    let k = overlay_constants[ix.constants];
#else
    let k = overlay_constants;
#endif
    let environment = k.environment;
    let fresnel = k.fresnel;
    let paint = k.paint;
    let sun_terms = k.sun_terms;
    let sun_program = k.sun_program;
    let ghost = k.ghost;
    var source_light = k.source_light;
#ifdef BINDLESS
    let light_index = ix.finish_light;
#else
    let light_index = 0u;
#endif
    if source_light.back.w > 0.0 {
        // The timeline drives this finish: every overlay reads one light.
        source_light = SourceFinishLight(
            finish_light_row(light_index, 0),
            finish_light_row(light_index, 1),
            finish_light_row(light_index, 2),
            finish_light_row(light_index, 3),
        );
    }
    let authored = source_light.direction.w > 0.0;
    var view_delta = view.world_position.xyz - in.world_position.xyz;
#ifdef VERTEX_UVS_A
    var uv = in.uv;
#endif
#ifdef VERTEX_UVS_B
    var controls = in.uv_b;
#else
    let controls = vec2(0.0);
#endif
#ifdef GRID_PAINT_SAVED_BASIS
    var basis_t = saved_tangent;
    var basis_b = saved_binormal;
    var basis_n = saved_normal.xyz;
#ifdef GRID_PAINT_INTEGER_PHASE
    // Reconstruct one coherent perspective-correct colour sample at the
    // D3D9 integer centre. Raster coverage and depth stay at their samples.
    let reciprocal_w = in.position.w;
    let shifted_w = reciprocal_w - 0.5 * (dpdxFine(reciprocal_w) + dpdyFine(reciprocal_w));
    let source_paint = authored && paint.x > 0.0 && sun_program.y < 1.5 && saved_normal.w > 0.5;
    var phase = select(0.0, 1.0, source_paint);
#ifdef GRID_PAINT_PHASE_GATE
    // Row 451: the shift moves the attribute sample up to 0.7 px outside the
    // raster sample, which lies outside the triangle for most edge pixels.
    // On a wide panel that changes the attributes by a fraction of a texel;
    // on a sub-pixel strip such as a rear wing's upturned lip the normal and
    // uv run across the whole strip within one pixel, so the extrapolated
    // sample left the strip and lit or missed it at random as the car moved
    // (dashes of changing length along the wing). Where the saved normal or
    // the livery uv changes faster than the thresholds, the sample stays at
    // the raster position, fading over a factor of two.
    let normal_rate = max(length(dpdxFine(basis_n)), length(dpdyFine(basis_n)));
#ifdef BINDLESS
    let livery_size = vec2f(textureDimensions(bindless_textures_2d[ix.base]));
#else
    let livery_size = vec2f(textureDimensions(base));
#endif
    let texel_rate = max(length(dpdxFine(uv) * livery_size), length(dpdyFine(uv) * livery_size));
    let normal_limit = f32(#{GRID_PAINT_PHASE_NORMAL_MILLI}) * 1e-3;
    let texel_limit = f32(#{GRID_PAINT_PHASE_TEXEL_DECI}) * 0.1;
    phase *= (1.0 - smoothstep(normal_limit, 2.0 * normal_limit, normal_rate))
        * (1.0 - smoothstep(texel_limit, 2.0 * texel_limit, texel_rate));
#endif
#ifdef GRID_PAINT_PHASE_BASIS_ONLY
    let material_phase = 0.0;
#else
    let material_phase = phase;
#endif
#ifdef GRID_PAINT_PHASE_UV_ONLY
    let basis_phase = 0.0;
#else
    let basis_phase = phase;
#endif
    let material = paint_integer_phase(vec4f(uv, controls), reciprocal_w, shifted_w, material_phase);
    uv = material.xy;
    controls = material.zw;
    basis_t = paint_integer_phase(vec4f(basis_t, 0.0), reciprocal_w, shifted_w, basis_phase).xyz;
    basis_b = paint_integer_phase(vec4f(basis_b, 0.0), reciprocal_w, shifted_w, basis_phase).xyz;
    basis_n = paint_integer_phase(vec4f(basis_n, 0.0), reciprocal_w, shifted_w, basis_phase).xyz;
    view_delta = paint_integer_phase(vec4f(view_delta, 0.0), reciprocal_w, shifted_w, basis_phase).xyz;
#endif
    // Sample S1 with implicit UV derivatives before the per-fragment
    // facing and dent checks. Bank selection is a pipeline specialization.
#ifdef BINDLESS
#ifdef GRID_PAINT_LOW_BANK
    let encoded = textureSample(bindless_textures_2d[ix.normal_low],
        bindless_samplers_filtering[ix.normal_low_sampler], uv).rgb;
#else
    let encoded = textureSample(bindless_textures_2d[ix.normal_high],
        bindless_samplers_filtering[ix.normal_high_sampler], uv).rgb;
#endif
#else
    let encoded = textureSample(paint_normal, paint_normal_sampler, uv).rgb;
#endif
#endif
    let raw_normal = select(-in.world_normal, in.world_normal, front);
    let geometric = normalize(raw_normal);
    // The authored opaque programs use the interpolated normal at its saved
    // length for lighting and reflection. Shadow bias still needs a unit normal.
    var n = select(geometric, raw_normal, authored);
#ifdef GRID_PAINT_SAVED_BASIS
    if front && saved_normal.w > 0.5 {
        n = paint_mapped_normal(geometric, encoded, controls.x, basis_t, basis_b, basis_n);
    }
#endif
    let v = normalize(view_delta);
    // The source program's Fresnel: t = 1 / (1 + P^(20 cos - 10)) weighs
    // FresnelMax at grazing angles against FresnelMin facing the eye.
    let c = saturate(dot(n, v));
    let t = 1.0 / (1.0 + pow(max(environment.w, 1e-4), 20.0 * c - 10.0));
    var weight = mix(fresnel.x, fresnel.y, t);
#ifdef VERTEX_UVS_A
#ifdef BINDLESS
    let texel = textureSample(bindless_textures_2d[ix.base], bindless_samplers_filtering[ix.base_sampler], uv);
#else
    let texel = textureSample(base, base_sampler, uv);
#endif
#else
    let texel = vec4(1.0);
#endif
    let program = sun_program.y;
    let window = program == 2.0;
    let has_glass_dust = window && sun_program.z > 0.0;
    let standard_surface = program >= 3.0;
#ifdef GRID_NIGHT_VEHICLE_RECEIVER
    // The same material can also be drawn by a reflection camera.
    let night_unit = lights.projected_light_unit;
#endif
    // The car and optional disc wheel are instance data: two cars with the
    // same material/LOD do not share dirt or temperatures.
    var emission = 0.0;
    var dirt = 0.0;
#ifdef BINDLESS
    let display_index = ix.vehicle_display;
#else
    let display_index = 0u;
#endif
#ifdef VERTEX_OUTPUT_INSTANCE_INDEX
    let tag = mesh[in.instance_index].tag;
    let car_row = tag >> 3u;
    let disc_wheel = tag & 7u;
    if car_row > 0u {
        dirt = vehicle_display_word(display_index, 0u, car_row) *
            vehicle_display_word(display_index, 3u, 0u);
        if disc_wheel > 0u && k.has_disc_emissive > 0.0 {
            emission = vehicle_display_word(display_index, disc_wheel, car_row);
        }
    }
#endif
    var detail = vec4f(0.0);
#ifdef VERTEX_UVS_A
    let detail_dx = dpdx(uv);
    let detail_dy = dpdy(uv);
    if k.has_scratch > 0.0 || emission > 0.0 {
#ifdef BINDLESS
        detail = textureSampleGrad(bindless_textures_2d[ix.detail],
            bindless_samplers_filtering[ix.detail_sampler], uv, detail_dx, detail_dy);
#else
        detail = textureSampleGrad(detail_map, detail_sampler, uv, detail_dx, detail_dy);
#endif
    }
#endif
    let scratched = detail.a * controls.y * k.has_scratch;
    if !window {
        weight *= mix(1.0, texel.a, fresnel.z);
    }
    // A cracked pane reflects as an intact one: the original's glass program
    // (car_basic fp_glass_windows) blends only the colour and alpha toward the
    // crack map and keeps the interpolated normal and the Fresnel weight.
    let r = reflect(-v, n);
    // Bevy's environment sampling flips Z (car_reflections::direction).
    let cube_direction = vec3(r.xy, -r.z);
    var packed = sun_program.w == 1.0;
    var sampled: vec4f;
    if sun_program.w == 2.0 {
#ifdef BINDLESS
        packed = textureLoad(bindless_textures_2d[ix.packed_validity], vec2i(0), 0).r > 0.5;
        if packed {
            sampled = textureSampleLevel(bindless_textures_cube[ix.packed_cube],
                bindless_samplers_filtering[ix.packed_cube_sampler], cube_direction, 0.0);
        }
#else
        packed = textureLoad(packed_validity, vec2i(0), 0).r > 0.5;
        if packed {
            sampled = textureSampleLevel(packed_cube, packed_cube_sampler, cube_direction, 0.0);
        }
#endif
    }
    if !packed || sun_program.w == 1.0 {
#ifdef BINDLESS
        sampled = textureSampleLevel(bindless_textures_cube[ix.cube],
            bindless_samplers_filtering[ix.cube_sampler], cube_direction, 0.0);
#else
        sampled = textureSampleLevel(cube, cube_sampler, cube_direction, 0.0);
#endif
    }
    var code_probe = vec3f(0.0);
    var linear_probe = sampled.rgb;
    if packed {
        code_probe = unpack_colour(sampled);
        linear_probe = finish_transfer::srgb_to_linear(code_probe);
    } else if authored {
        code_probe = finish_transfer::linear_to_srgb(max(linear_probe, vec3f(0.0)));
    }
    var env = linear_probe * environment.rgb;
    var diffuse_occlusion = 1.0;
    var m1 = vec4(1.0);
    var shadow = 1.0;
    if paint.x > 0.0 || program > 0.0 {
#ifdef VERTEX_UVS_A
        if paint.x > 0.0 || has_glass_dust {
#ifdef BINDLESS
            m1 = textureSample(bindless_textures_2d[ix.mask], bindless_samplers_filtering[ix.mask_sampler], uv);
#else
            m1 = textureSample(mask, mask_sampler, uv);
#endif
        }
#endif
        // The glass program lights a back face as unshadowed.
        if front || !window {
            shadow = max(sun_shadow(in, geometric, authored && paint.x > 0.0 && !window), ghost.w);
        }
    }
#ifdef GRID_NIGHT_VEHICLE_RECEIVER
    if night_unit > 0.0 {
        // The NightLights mask has red = 1 even outside a lamp volume.
        shadow = 1.0;
    }
#endif
    // Absent glass masks leave existing stock glazing intact.
    let dust_amount = select(m1.r * dirt, 0.0, window && !has_glass_dust);
    let dust_gate = saturate(1.0 - 2.0 * dust_amount);
    // The paint program: the packed map's alpha gates the weight, its green
    // occludes the environment, and the sun's shadow darkens it.
    if paint.x > 0.0 {
        // paint.x: the share of the alpha gate applied (1 = the program's).
        weight *= mix(1.0, saturate(2.0 * m1.a), saturate(paint.x));
        // The sampled scratch alpha weighs the saved damage control.
        // Legacy finishes without a scratch map keep their prior response.
        let reflection_scratch = select(controls.y, scratched, k.has_scratch > 0.0);
        weight *= dust_gate * (1.0 - reflection_scratch) * saturate(1.1 - controls.x);
        diffuse_occlusion = saturate(1.0 + paint.y * (m1.g - 1.0) + paint.z);
        env *= diffuse_occlusion;
        env *= saturate(shadow + paint.w);
    } else if window {
        // The window glass program: the same shadow floor (its occlusion
        // term is 1 + SpecularValues.z, saturated: no occlusion map).
        env *= saturate(shadow + paint.w);
    }
    if window {
        weight *= dust_gate;
    }
    weight = saturate(weight);
    // Premultiplied: what the part gains, and the share of it that stays.
    var colour = env * weight;
    var keep = 1.0 - weight;
    // The window glass program's half highlight and its share of alpha.
    var glint = vec3(0.0);
    var raise = 0.0;
    if authored {
        // Source light terms are applied to the encoded livery and cube.
        var albedo = texel.rgb;
        if fresnel.w == 0.0 {
            albedo = finish_transfer::linear_to_srgb(albedo);
        }
        // The reflection floor does not brighten the diffuse term.
        let ao = 1.0 + paint.y * (m1.g - 1.0);
        let ndotl = dot(n, source_light.direction.xyz);
        let direct = source_light.sun.rgb * saturate(ndotl) * mix(1.0, shadow, source_light.sun.w);
        let back = source_light.back.rgb * (0.5 * (1.0 - ndotl));
        var diffuse_light = direct + back + source_light.ambient.rgb;
#ifdef GRID_NIGHT_VEHICLE_RECEIVER
        if night_unit > 0.0 {
            diffuse_light += shadowed_rgb(in.position.xy, in.world_position, geometric, night_unit, 6.0);
        }
#endif
        var diffuse = albedo * diffuse_light * ao;
        var metal_tint = vec3(0.0);
        var highlight = vec3(0.0);
        var metal_weight = 0.0;
        if standard_surface {
            let gate = shadow * m1.a * dust_gate;
            let lr = max(saturate(dot(source_light.direction.xyz, r)), 1e-6);
            highlight = source_light.sun.rgb * gate * sun_terms.y * pow(lr, sun_terms.x);
            // Sidewall and matte have no environment lobe. Tread and the
            // disc share the unscratchable reflective variant's gate, a
            // metal part has the scratched one's.
            let unscratched = select(1.0, 1.0 - detail.a * controls.y, program == 7.0);
            weight = select(0.0, mix(fresnel.x, fresnel.y, t) * saturate(2.0 * m1.a) * dust_gate * unscratched,
                program == 4.0 || program == 5.0 || program == 7.0);
        } else if program > 0.0 {
            let metal = saturate((m1.a - 0.3) * 8.0);
            diffuse *= mix(1.0, saturate(dot(n, v) + sun_program.x), metal);
            let lr = max(saturate(dot(source_light.direction.xyz, r)), 1e-6);
            let gate = shadow * m1.a * dust_gate;
            metal_weight = saturate(pow(lr, sun_terms.z) * gate);
            metal_tint = source_light.sun.rgb * (albedo * sun_terms.w + 0.5) * metal;
            highlight = source_light.sun.rgb * gate * sun_terms.y * pow(lr, sun_terms.x);
        }
        if dust_amount > 0.0 {
            let tint = vec3f(
                vehicle_display_word(display_index, 0u, 0u),
                vehicle_display_word(display_index, 1u, 0u),
                vehicle_display_word(display_index, 2u, 0u),
            );
            diffuse = mix(diffuse, tint * diffuse_light * ao, dust_amount);
        }
        if scratched > 0.0 {
            diffuse = mix(diffuse, detail.rgb * diffuse_light * ao, scratched);
        }
        let reflected = code_probe * environment.rgb * saturate(ao + paint.z) * saturate(shadow + paint.w);
        let lit = mix(diffuse, reflected, weight);
        let lit_with_emission = mix(lit, metal_tint, metal_weight) + highlight + detail.rgb * emission;
        colour = finish_transfer::srgb_to_linear(saturate(lit_with_emission));
        keep = 0.0;
    } else if program > 0.0 && lights.n_directional_lights > 0u {
        let sun_light = lights.directional_lights[sun_index()];
        // The original's sun colour lights the diffuse colour directly;
        // Bevy's Lambert term divides by pi.
        let sun = sun_light.color.rgb * view.exposure / PI;
        let lr = max(dot(sun_light.direction_to_light, r), 1e-6);
        // AUTHORED: the original's 8-bit target clips the sum at 1; the
        // highlight's factor is clipped at 1 (a lit white) so strengths of
        // 39-197 (metal, wheel) do not reach the bloom as HDR energy.
        let highlight = sun * shadow * min(sun_terms.y * pow(saturate(lr), sun_terms.x), 1.0);
        if program < 1.5 {
            // The paint program: a metal mask from the packed map's alpha,
            // the diffuse colour darkened toward grazing angles, then mixed
            // toward the sun's metallic tint by its own power, then the
            // highlight; the alpha gates both.
            let metal = saturate((m1.a - 0.3) * 8.0);
            let darken = 1.0 + metal * (saturate(dot(n, v) + sun_program.x) - 1.0);
            let k = saturate(pow(saturate(lr), sun_terms.z) * shadow * m1.a * dust_gate);
            let tint = sun * (texel.rgb * sun_terms.w + 0.5) * metal;
            colour = colour * (1.0 - k) + tint * k + highlight * m1.a * dust_gate;
            keep *= darken * (1.0 - k);
        } else {
            glint = highlight * 0.5 * dust_gate;
            raise = shadow * sun_terms.y * pow(saturate(lr), sun_terms.x) * 0.5 * dust_gate;
        }
    }
    if program == 5.0 && texel.a < sun_program.z {
        // Outside a cut-out letter or badge: what is behind it stays.
        colour = vec3(0.0);
        keep = 1.0;
    }
    if window {
        // The window glass program's alpha: the reflection weight raises the
        // pane's alpha toward 1 and the highlight adds to it, both by
        // GhostCarValues.z; thin panes (alpha < 0.22) are faded by 4.5 alpha.
        // The part below already holds a·lit + (1 - a)·background; keep
        // restores the background's share 1 - alpha. The lit share differs
        // by at most 0.25 (1 - a) on the translucent part of the pane.
        let a = texel.a;
        let raised = mix(a, 1.0, weight * ghost.z);
        let lifted = saturate(saturate(4.5 * a) * (raised + raise));
        let pane = mix(raised, lifted, ghost.z) * ghost.x;
        colour = pane * (env * weight + glint);
        let transmission = 1.0 - a;
        let normalizer = 1e-3;
        let background_keep = clamp((1.0 - pane) / max(transmission, normalizer), 0.0, 1.0);
        // As transmission reaches zero, retain the lit artwork on the
        // opaque part of the pane with the source Fresnel weight.
        keep = saturate(background_keep + (1.0 - weight) * (1.0 - saturate(transmission / normalizer)));
    }
    let alpha = 1.0 - keep;
    var pbr = pbr_input_new();
    pbr.frag_coord = in.position;
    pbr.world_position = in.world_position;
    pbr.world_normal = geometric;
    pbr.N = geometric;
    pbr.V = v;
    // Fog is affine: fog(x) = (1 - f) x + f fog colour. The part below is
    // already fogged, so the gain is fogged as (1 - f) colour + f fog alpha.
    let fogged = main_pass_post_lighting_processing(pbr, vec4(colour, 1.0)).rgb;
    let fog_only = main_pass_post_lighting_processing(pbr, vec4(vec3(0.0), 1.0)).rgb;
    return vec4(fogged - fog_only * keep, alpha);
}
