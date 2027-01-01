// A rival arrow (rival_arrows.rs), drawn from distances, so sharp at any size
// and in any direction.
#import bevy_ui::ui_vertex_output::UiVertexOutput

struct Arrow {
    // Where it points on the screen (right, up), opacity, half the node's
    // side in units of the head.
    a: vec4<f32>,
    // Linear colour, unused.
    colour: vec4<f32>,
}
@group(1) @binding(0) var<uniform> arrow: Arrow;

// The distance to the arrow head that points along +x, about 20 by 30 units.
fn chevron(p: vec2<f32>) -> f32 {
    var corners = array<vec2<f32>, 4>(vec2(-9., -15.), vec2(11., 0.), vec2(-9., 15.), vec2(-3., 0.));
    var nearest = 1e9;
    var side = 1.;
    var j = 3;
    for (var i = 0; i < 4; i++) {
        let e = corners[j] - corners[i];
        let w = p - corners[i];
        let b = w - e * clamp(dot(w, e) / dot(e, e), 0., 1.);
        nearest = min(nearest, dot(b, b));
        // In brackets: `a < b, c > d` reads as a list of types.
        let c = vec3<bool>((p.y >= corners[i].y), (p.y < corners[j].y), (e.x * w.y > e.y * w.x));
        if all(c) || !any(c) { side = -side; }
        j = i;
    }
    return side * sqrt(nearest);
}

@fragment
fn fragment(in: UiVertexOutput) -> @location(0) vec4<f32> {
    let q = vec2(in.uv.x * 2. - 1., 1. - in.uv.y * 2.) * arrow.a.w;
    let d = chevron(vec2(dot(q, arrow.a.xy), dot(q, vec2(-arrow.a.y, arrow.a.x))));
    let aa = max(fwidth(d), 1e-4) * 0.75;
    let edge = 0.75 * (1. - smoothstep(1.3 - aa, 1.3 + aa, d));
    var out = vec4(vec3(0.), edge);
    let fill = 1. - smoothstep(-1.2 - aa, -1.2 + aa, d);
    out = out * (1. - fill) + vec4(arrow.colour.rgb, 1.) * fill;
    return out * arrow.a.z;
}
