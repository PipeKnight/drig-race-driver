// Draws an OSD render (premultiplied colour) under the rest of the UI.
#import bevy_ui::ui_vertex_output::UiVertexOutput
#import grid::display_blend::display_blend

@group(1) @binding(0) var osd: texture_2d<f32>;
@group(1) @binding(1) var osd_sampler: sampler;
// 1: the image holds display values, else linear light
@group(1) @binding(2) var<uniform> display_values: f32;

@fragment
fn fragment(in: UiVertexOutput) -> @location(0) vec4<f32> {
    let texel = textureSample(osd, osd_sampler, in.uv);
    if display_values < 0.5 || texel.a <= 0.0 {
        return texel;
    }
    return display_blend(min(texel.rgb / texel.a, vec3(1.0)), texel.a, 0.1);
}
