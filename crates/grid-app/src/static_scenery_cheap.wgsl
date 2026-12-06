#define_import_path grid::static_scenery_cheap
#import bevy_pbr::{forward_io::FragmentOutput, pbr_bindings}
#import bevy_render::color_operations::srgb_to_linear

struct LoadingLight {
    sun: vec4f,       // c50.rgb and objectao_scale (c49.z)
    direction: vec4f, // c22.xyz in the port's world basis
    ambient: vec4f,   // c52.rgb and fixedao_scale (c49.w)
    back: vec4f,      // c51.rgb
}

fn cheap_diffuse(uv: vec2f) -> vec4f {
    return textureSample(pbr_bindings::base_color_texture, pbr_bindings::base_color_sampler, uv);
}

fn cheap_irradiance(light: LoadingLight, normal: vec3f) -> mat2x3<f32> {
    let angle = dot(normal, light.direction.xyz);
    let sun = light.sun.rgb * saturate(angle);
    let fill = light.ambient.rgb + light.back.rgb * (0.5 * (1.0 - angle));
    return mat2x3<f32>(sun, fill);
}

fn cheap_output(encoded: vec3f, alpha: f32) -> FragmentOutput {
    if alpha <= 63.0 / 255.0 {
        discard;
    }
    var out: FragmentOutput;
    out.color = vec4f(srgb_to_linear(saturate(encoded)), alpha);
    return out;
}
