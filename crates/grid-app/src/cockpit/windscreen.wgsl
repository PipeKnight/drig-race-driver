#import bevy_pbr::{
    decal::clustered::apply_decals,
    forward_io::VertexOutput,
    mesh_functions::get_local_from_world,
    mesh_view_bindings::view,
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{alpha_discard, apply_pbr_lighting, main_pass_post_lighting_processing},
    pbr_types::STANDARD_MATERIAL_FLAGS_UNLIT_BIT,
}
#import bevy_render::color_operations::srgb_to_linear
#ifdef VISIBILITY_RANGE_DITHER
#import bevy_pbr::pbr_functions::visibility_range_dither
#endif

struct Controls {
    phong: vec4f,
    environment: vec4f,
    scroll: vec2f,
    authored: u32,
    cracked: u32,
}

struct Light {
    sun: vec4f,
    back: vec4f,
    ambient: vec4f,
    sun_direction: vec4f,
    specular: vec4f,
    specular_direction: vec4f,
}

@group(#{MATERIAL_BIND_GROUP}) @binding(100) var<uniform> controls: Controls;
@group(#{MATERIAL_BIND_GROUP}) @binding(101) var<uniform> source_light: Light;
@group(#{MATERIAL_BIND_GROUP}) @binding(102) var clean_map: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(103) var pane_sampler: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(104) var cracked_map: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(105) var specular_map: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(106) var dust_map: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(107) var environment_map: texture_cube<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(108) var environment_sampler: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(109) var vehicle_display: texture_2d<f32>;

#ifdef VERTEX_UVS_A
#ifdef VERTEX_OUTPUT_INSTANCE_INDEX
fn display_word(column: i32, row: i32) -> f32 {
    return bitcast<f32>(pack4x8unorm(textureLoad(vehicle_display, vec2i(column, row), 0)));
}

fn authored_windscreen(in: VertexOutput) -> vec4f {
    let uv = in.uv + vec2f(0.0, 1.0) + controls.scroll;
    let clean = textureSample(clean_map, pane_sampler, uv);
    let broken = textureSample(cracked_map, pane_sampler, uv);
    let chosen = select(clean, broken, controls.cracked != 0u);
    // 1 on an intact pane, less under the cracks.
    let crack_light = select(1.0, saturate(1.0 - 10.0 * (broken.a - clean.a)), controls.cracked != 0u);
    // The cockpit mesh belongs to the player car in the app. Row 0 has
    // the track tint/enable, and row 1 is the visible player's dirt state.
    let dust = textureSample(dust_map, pane_sampler, uv).g * display_word(0, 1) * display_word(3, 0);
    let tint = vec3f(display_word(0, 0), display_word(1, 0), display_word(2, 0));
    let albedo = mix(chosen.rgb, tint, dust);
    let alpha = chosen.a + dust * (1.0 - chosen.a);
    let normal = normalize(in.world_normal);
    let facing_sun = saturate(abs(dot(normal, source_light.sun_direction.xyz)));
    let clean_transmission = 1.0 - clean.a;
    let diffuse = albedo * (source_light.ambient.rgb +
        vec3f(facing_sun * clean_transmission * saturate(crack_light + 0.5)));
    let strength = textureSample(specular_map, pane_sampler, uv).g *
        controls.environment.w * (1.0 - dust);
    let highlight = controls.phong.rgb * pow(facing_sun, controls.phong.w) * (strength * clean_transmission);
    let eye = normalize(view.world_position.xyz - in.world_position.xyz);
    let model_normal = normalize((get_local_from_world(in.instance_index) * vec4f(normal, 0.0)).xyz);
    let ray = reflect(eye, model_normal);
    let environment = textureSample(environment_map, environment_sampler, ray).rgb *
        controls.environment.rgb * (crack_light * strength);
    return vec4f(srgb_to_linear(saturate(diffuse + highlight + environment)), alpha);
}
#endif
#endif
#ifdef GRID_ENCODED_WINDSCREEN
#import grid_app::encoded_lamp_attachments::{EncodedCoverOutput, encoded_cover_output}
#else
#import bevy_pbr::forward_io::FragmentOutput
#ifdef OIT_ENABLED
#import bevy_core_pipeline::oit::oit_draw
#endif
#endif

// Keep the pane's existing straight colour and alpha at the blend boundary.
// The encoded span converts them and blends them with the current packed
// backing as separate GPU draws. Other render targets use the standard blend.
@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) front: bool)
#ifdef GRID_ENCODED_WINDSCREEN
    -> EncodedCoverOutput {
#else
    -> FragmentOutput {
#endif
#ifdef VISIBILITY_RANGE_DITHER
    visibility_range_dither(in.position, in.visibility_range_dither);
#endif
    var colour: vec4f;
#ifdef VERTEX_UVS_A
#ifdef VERTEX_OUTPUT_INSTANCE_INDEX
    if controls.authored != 0u {
        // The authored colour replaces the entire lit result. Preserve the
        // standard material's only coverage side effect on masked variants.
#ifdef MAY_DISCARD
        let mask = pbr_input_from_standard_material(in, front);
        _ = alpha_discard(mask.material, mask.material.base_color);
#endif
        colour = authored_windscreen(in);
    } else
#endif
#endif
    {
        var pane = pbr_input_from_standard_material(in, front);
        pane.material.base_color = alpha_discard(pane.material, pane.material.base_color);
        apply_decals(&pane);
        var lit = pane.material.base_color;
        if (pane.material.flags & STANDARD_MATERIAL_FLAGS_UNLIT_BIT) == 0u {
            lit = apply_pbr_lighting(pane);
        }
        colour = main_pass_post_lighting_processing(pane, lit);
    }
#ifdef GRID_ENCODED_WINDSCREEN
    return encoded_cover_output(colour);
#else
#ifdef OIT_ENABLED
    oit_draw(in.position, colour);
    discard;
#endif
    var out: FragmentOutput;
    out.color = colour;
    return out;
#endif
}
