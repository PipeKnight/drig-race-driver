#import bevy_pbr::{forward_io::VertexOutput, mesh_view_bindings::view}
#import bevy_render::color_operations::srgb_to_linear

struct Ink {
    highlight: vec4f,
    emission: vec4f,
}

struct Light {
    sun: vec4f,
    back: vec4f,
    ambient: vec4f,
    sun_direction: vec4f,
    specular: vec4f,
    specular_direction: vec4f,
}

@group(#{MATERIAL_BIND_GROUP}) @binding(100) var<uniform> ink: Ink;
@group(#{MATERIAL_BIND_GROUP}) @binding(101) var<uniform> light: Light;
@group(#{MATERIAL_BIND_GROUP}) @binding(102) var glyphs: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(103) var glyph_sampler: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(105) var specular: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(106) var specular_sampler: sampler;

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4f {
    let text = textureSample(glyphs, glyph_sampler, in.uv);
    let strength = textureSample(specular, specular_sampler, in.uv).g;
    let ray = normalize(in.world_position.xyz - view.world_position);
    let reflected = reflect(ray, normalize(in.world_normal));
    let cosine = saturate(dot(reflected, light.specular_direction.xyz));
    // A non-reflective panel can have both zero intensity and zero exponent.
    var lobe = 1.0;
    if ink.highlight.w > 0.0 {
        lobe = pow(cosine, ink.highlight.w);
    }
    let glint = light.specular.rgb * ink.highlight.rgb * (lobe * strength);
    let emission = text.rgb * ink.emission.rgb * ink.emission.w;
    return vec4f(srgb_to_linear(saturate(emission + glint)), text.a);
}
