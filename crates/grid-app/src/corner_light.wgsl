// The corner speed light in three colours (corner_light.rs), drawn from
// distances, so sharp at any size.
#import bevy_ui::ui_vertex_output::UiVertexOutput

struct Lamp {
    // The sign 0/1, the rest unused.
    a: vec4<f32>,
    // Linear colour, unused.
    colour: vec4<f32>,
}
@group(1) @binding(0) var<uniform> lamp: Lamp;

fn box(p: vec2<f32>, half: vec2<f32>, r: f32) -> f32 {
    let q = abs(p) - half + r;
    return length(max(q, vec2(0.))) + min(max(q.x, q.y), 0.) - r;
}

@fragment
fn fragment(in: UiVertexOutput) -> @location(0) vec4<f32> {
    let q = in.uv * 2. - 1.;
    // The node is 1.9 radii wide: the lamp, and its glow around it.
    let r = length(q) * 1.9;
    let aa = fwidth(r);
    let glow = 0.28 * (1. - smoothstep(1., 1.9, r));
    var out = vec4(lamp.colour.rgb * glow, glow);
    let rim = 1. - smoothstep(1. - aa, 1. + aa, r);
    out = out * (1. - rim) + vec4(vec3(0.006), 1.) * rim;
    let face = 1. - smoothstep(0.84 - aa, 0.84 + aa, r);
    out = out * (1. - face) + vec4(lamp.colour.rgb * (1. - 0.25 * r * r), 1.) * face;
    // The sign of the original's light.
    let p = q * 1.9;
    let sign = min(box(p - vec2(0., -0.16), vec2(0.10, 0.36), 0.06), length(p - vec2(0., 0.43)) - 0.12);
    let mark = lamp.a.x * (1. - smoothstep(-aa, aa, sign));
    out = out * (1. - mark) + vec4(vec3(0.01), 1.) * mark;
    return out;
}
