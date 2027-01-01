// Blending on display values in a linear target. The original never encodes on
// write, so it blends its transparent cards on display values; the same opacity
// in linear light is far too bright over a dark background.
#define_import_path grid::display_blend

fn to_display(rgb: vec3<f32>) -> vec3<f32> {
    let c = max(rgb, vec3<f32>(0.0));
    return select(1.055 * pow(c, vec3<f32>(1.0 / 2.4)) - 0.055, c * 12.92, c <= vec3<f32>(0.0031308));
}

fn to_linear(rgb: vec3<f32>) -> vec3<f32> {
    let c = max(rgb, vec3<f32>(0.0));
    return select(pow((c + 0.055) / 1.055, vec3<f32>(2.4)), c / 12.92, c <= vec3<f32>(0.04045));
}

// `mix(background, rgb, alpha)` of display values as a premultiplied blend
// (ONE, ONE_MINUS_SRC_ALPHA) of the linear target. The exact result is a curve
// over the background; this is the line through it at the display values `dark`
// and 0.9. Take the usual darkest background for `dark`: 0 for a night sky.
fn display_blend(rgb: vec3<f32>, alpha: f32, dark: f32) -> vec4<f32> {
    return display_blend_between(rgb, alpha, dark, 0.9);
}

// The same with the line through `dark` and `bright`, for a card whose
// background has a known range (a tyre mark lies on a road of 0.1 to 0.6).
fn display_blend_between(rgb: vec3<f32>, alpha: f32, dark: f32, bright: f32) -> vec4<f32> {
    let low = to_linear(vec3<f32>(dark));
    let high = to_linear(vec3<f32>(bright));
    let over_low = to_linear(mix(vec3<f32>(dark), rgb, alpha));
    let over_high = to_linear(mix(vec3<f32>(bright), rgb, alpha));
    let kept = clamp(dot((over_high - over_low) / (high - low), vec3<f32>(1.0 / 3.0)), 0.0, 1.0);
    return vec4<f32>(max(over_low - kept * low, vec3<f32>(0.0)), 1.0 - kept);
}

// The same line for each colour by itself, where the pipeline can keep another
// share of the background in each (dual-source blending). One share for all
// takes the red out of a white wall behind a yellow light.
struct DisplayLayer {
    light: vec3<f32>,
    kept: vec3<f32>,
}

fn display_layer(rgb: vec3<f32>, alpha: f32, dark: f32) -> DisplayLayer {
    return display_layer_between(rgb, alpha, dark, 0.9);
}

fn display_layer_between(rgb: vec3<f32>, alpha: f32, dark: f32, bright: f32) -> DisplayLayer {
    let low = to_linear(vec3<f32>(dark));
    let high = to_linear(vec3<f32>(bright));
    let over_low = to_linear(mix(vec3<f32>(dark), rgb, alpha));
    let over_high = to_linear(mix(vec3<f32>(bright), rgb, alpha));
    let kept = clamp((over_high - over_low) / (high - low), vec3<f32>(0.0), vec3<f32>(1.0));
    return DisplayLayer(max(over_low - kept * low, vec3<f32>(0.0)), kept);
}

// `background + light` of display values as a premultiplied blend of the
// linear target, right over a background of the display value `behind`.
fn display_add(light: vec3<f32>, behind: f32) -> vec4<f32> {
    let low = vec3<f32>(behind);
    return vec4<f32>(to_linear(min(low + light, vec3<f32>(1.0))) - to_linear(low), 0.0);
}
