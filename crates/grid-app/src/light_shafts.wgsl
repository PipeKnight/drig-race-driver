// Independently expressed object_light_shafts arithmetic (docs/LIGHT_SHAFTS.md).
// No vendor/game shader source is embedded.
#import bevy_pbr::{
    forward_io::VertexOutput,
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::main_pass_post_lighting_processing,
    pbr_bindings::{base_color_texture, base_color_sampler},
    mesh_functions::get_world_from_local,
    mesh_view_bindings as view_bindings,
}
#import grid::display_blend::{display_blend_between, display_layer_between, to_display}

// Where the blend is exact, as display values of the background. The line
// through them is too dark in between and too bright outside, at most 12 of 255
// either way for a shaft in front of anything but black.
const DARK: f32 = 0.15;
const BRIGHT: f32 = 0.8;

struct Painted {
#ifdef PER_COLOUR
    @location(0) @blend_src(0) light: vec4<f32>,
    @location(0) @blend_src(1) kept: vec4<f32>,
#else
    @location(0) colour: vec4<f32>,
#endif
}

@group(#{MATERIAL_BIND_GROUP}) @binding(100) var<uniform> colour: vec4<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(101) var<uniform> controls: vec4<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(102) var<uniform> motion: vec4<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(103) var<uniform> extra: vec4<f32>;

// The card texture is uploaded as sRGB; its green and blue are data.
fn raw(uv: vec2<f32>) -> vec4<f32> {
    let t = textureSample(base_color_texture, base_color_sampler, uv);
    let c = clamp(t.rgb, vec3<f32>(0.0), vec3<f32>(1.0));
    let encoded = select(1.055 * pow(c, vec3<f32>(1.0 / 2.4)) - 0.055, c * 12.92, c <= vec3<f32>(0.0031308));
    return vec4<f32>(encoded, t.a);
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) front: bool) -> Painted {
    var pbr = pbr_input_from_standard_material(in, front);
    let origin = get_world_from_local(in.instance_index)[3];
    let dust_time = view_bindings::globals.time + origin.x * origin.z / 11.0;
    let dust_uv = in.uv_b + dust_time * motion.xy;
    let dust = raw(dust_uv);
    let shape = raw(in.uv);
    var rgb = (dust.g * 0.3 + 1.0) * colour.rgb;
    if controls.w > 0.5 {
        // The original writes to an 8-bit frame: each colour ends at one before
        // it is blended, so a sun of (3, 2, 1) lights the mist white, not orange.
        let capped = saturate(rgb);
        // The enhanced look can keep the hue of the light above one: as linear
        // light, scaled until its strongest colour is as bright as before.
        let peak = max(max(rgb.r, max(rgb.g, rgb.b)), 1.0e-4);
        rgb = mix(capped, to_display(rgb / peak) * min(peak, 1.0), extra.y);
    }
    let strength = controls.x;
    let mixed = mix(shape.a, dust.g, strength * shape.a * 0.5);
    let smoke = raw(controls.z * vec2<f32>(in.uv.x, dust_uv.x));
    let body = mix(mixed, smoke.b, strength * mixed);
    // The D3D view depth is positive in front of the camera; Bevy's is negative.
    // The whole card uses the same fade, even if its vertices span the range.
    let depth = -(view_bindings::view.view_from_world * origin).z;
    let s = clamp((depth - motion.z) / (motion.w - motion.z), 0.0, 1.0);
    let fade = 1.0 - s * s * (3.0 - 2.0 * s);
    let offset = in.world_position.xyz - view_bindings::view.world_position;
    let distance = length(offset);
    let facing = abs(dot(normalize(in.world_normal), offset / distance));
    // Pixel program: half the D3D depth z/w (near plane 0.5 m, AUTHORED).
    let near = 0.5 * clamp(1.0 - 0.5 / distance, 0.0, 1.0);
    var alpha = clamp(body * controls.y * in.color.a * fade * facing * near, 0.0, 1.0);
    if extra.x > 1.0 {
        // The enhanced look's denser air: so many layers of the same haze.
        alpha = 1.0 - pow(1.0 - alpha, extra.x);
    }
#ifdef PER_COLOUR
    let layer = display_layer_between(rgb, alpha, DARK, BRIGHT);
    let light = main_pass_post_lighting_processing(pbr, vec4<f32>(layer.light, alpha));
    return Painted(vec4<f32>(light.rgb, alpha), vec4<f32>(layer.kept, 1.0 - alpha));
#else
    var colour_out = vec4<f32>(rgb, alpha);
    if controls.w > 0.5 {
        colour_out = display_blend_between(rgb, alpha, DARK, BRIGHT);
    }
    return Painted(main_pass_post_lighting_processing(pbr, colour_out));
#endif
}
