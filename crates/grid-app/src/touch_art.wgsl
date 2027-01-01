// The picture of one touch button (touch_art.rs): body, rim, icon and the
// force of a pedal, drawn from distances, so sharp at any size. The dark body
// with a light rim, the green and red pedals and amber for "held" follow the
// touch controls of GT3 Revisited; no code or image of theirs is used.
#import bevy_ui::ui_vertex_output::UiVertexOutput

struct Art {
    // Icon (touch_art.rs `Icon`), force 0..1 or steering -1..1, held 0/1, opacity.
    a: vec4<f32>,
    // The stick's way to full lock (a share of its radius), unused.
    b: vec4<f32>,
}
@group(1) @binding(0) var<uniform> art: Art;

const GAS = 0u;
const BRAKE = 1u;
const HAND = 2u;
const GEAR_UP = 3u;
const GEAR_DOWN = 4u;
const PAUSE = 5u;
const VIEW = 6u;
const LOOK = 7u;
const CENTRE = 8u;
const STEER_LEFT = 9u;
const STEER_RIGHT = 10u;
const STICK = 11u;
const DRAG = 12u;
const TILT = 13u;
const UP = 14u;
const DOWN = 15u;
const LEFT = 16u;
const RIGHT = 17u;
const OK = 18u;
const BACK = 19u;
const SLIDER = 20u;
const PLAY = 21u;
const REWIND = 22u;
const FORWARD = 23u;
const LAP_BACK = 24u;
const LAP_NEXT = 25u;
const SLOW = 26u;
const FLASHBACK = 27u;
const SAVE = 28u;
const CLIP_START = 29u;
const CLIP_END = 30u;

const NOTHING = 1e3;

fn linear(r: f32, g: f32, b: f32) -> vec3<f32> {
    return pow(vec3(r, g, b) / 255., vec3(2.2));
}

fn box(p: vec2<f32>, half: vec2<f32>, r: f32) -> f32 {
    let q = abs(p) - half + r;
    return length(max(q, vec2(0.))) + min(max(q.x, q.y), 0.) - r;
}
// A line from `a` to `b` with round ends, `w` wide.
fn line(p: vec2<f32>, a: vec2<f32>, b: vec2<f32>, w: f32) -> f32 {
    let ab = b - a;
    let t = clamp(dot(p - a, ab) / dot(ab, ab), 0., 1.);
    return length(p - a - ab * t) - w / 2.;
}
fn ring(p: vec2<f32>, r: f32, w: f32) -> f32 {
    return abs(length(p) - r) - w / 2.;
}
// The part of a ring within `half` (radians) of straight right.
fn arc(p: vec2<f32>, r: f32, half: f32, w: f32) -> f32 {
    let q = vec2(p.x, abs(p.y));
    if atan2(q.y, q.x) < half { return ring(q, r, w); }
    return length(q - r * vec2(cos(half), sin(half))) - w / 2.;
}
// An angle that points up, its arms `s` wide and `h` high.
fn chevron(p: vec2<f32>, s: f32, h: f32, w: f32) -> f32 {
    return line(vec2(abs(p.x), p.y), vec2(0., -h / 2.), vec2(s, h / 2.), w);
}
// A full triangle that points right, `w` long and `h` high to each side.
fn wedge(p: vec2<f32>, w: f32, h: f32) -> f32 {
    return max(-p.x - w, dot(vec2(p.x - w, abs(p.y)), normalize(vec2(h, 2. * w))));
}
// A plate of half height `h` whose half width goes from `top` to `foot`.
fn plate(p: vec2<f32>, top: f32, foot: f32, h: f32, r: f32) -> f32 {
    let k = (foot - top) / (2. * h);
    let side = (abs(p.x) - (top + (p.y + h) * k)) / sqrt(1. + k * k);
    let q = vec2(side, abs(p.y) - h) + r;
    return length(max(q, vec2(0.))) + min(max(q.x, q.y), 0.) - r;
}

// The distance to an icon that fills about -1..1, y down.
fn icon(kind: u32, p: vec2<f32>) -> f32 {
    switch kind {
        case HAND: {
            // The brake warning lamp: a P in a ring between two arcs.
            let stem = line(p, vec2(-0.17, -0.34), vec2(-0.17, 0.36), 0.17);
            let bars = min(line(p, vec2(-0.17, -0.34), vec2(0.02, -0.34), 0.17), line(p, vec2(-0.17, 0.06), vec2(0.02, 0.06), 0.17));
            let letter = min(min(stem, bars), arc(p - vec2(0.02, -0.14), 0.2, 1.57, 0.17));
            let sides = arc(vec2(abs(p.x), p.y), 1.0, 0.72, 0.17);
            return min(min(letter, ring(p, 0.68, 0.15)), sides);
        }
        case GEAR_UP, GEAR_DOWN: {
            let d = select(1., -1., kind == GEAR_DOWN);
            let q = vec2(p.x, p.y * d);
            let arrow = chevron(q + vec2(0., 0.42), 0.68, 0.56, 0.24);
            let y = 0.5 * d;
            let minus = line(p, vec2(-0.32, y), vec2(0.32, y), 0.2);
            let plus = line(p, vec2(0., y - 0.32), vec2(0., y + 0.32), 0.2);
            return min(arrow, min(minus, select(plus, NOTHING, kind == GEAR_DOWN)));
        }
        case PAUSE: {
            return box(vec2(abs(p.x) - 0.36, p.y), vec2(0.17, 0.66), 0.08);
        }
        case VIEW: {
            // A camera: body, bump, lens.
            let body = min(box(p - vec2(0., 0.1), vec2(0.88, 0.56), 0.16), box(p - vec2(0., -0.44), vec2(0.36, 0.2), 0.1));
            let lens = length(p - vec2(0., 0.1)) - 0.40;
            return min(max(body, -lens), ring(p - vec2(0., 0.1), 0.2, 0.13));
        }
        case LOOK: {
            // The mirror with an arrow to the back.
            let glass = abs(plate(p - vec2(0., 0.08), 0.94, 0.76, 0.52, 0.2)) - 0.075;
            let foot = line(p, vec2(0., -0.8), vec2(0., -0.5), 0.2);
            let arrow = min(line(p, vec2(0., -0.18), vec2(0., 0.3), 0.16), chevron(vec2(p.x, 0.2 - p.y), 0.26, 0.26, 0.16));
            return min(min(glass, foot), arrow);
        }
        case CENTRE: {
            // Two arrows to the middle line.
            let q = vec2(abs(p.x), abs(p.y));
            let arrow = min(line(q, vec2(0.34, 0.), vec2(0.62, 0.3), 0.18), line(q, vec2(0.36, 0.), vec2(0.98, 0.), 0.18));
            return min(line(p, vec2(0., -0.66), vec2(0., 0.66), 0.16), arrow);
        }
        case STEER_LEFT, LEFT: { return chevron(vec2(p.y, p.x), 0.66, 0.62, 0.28); }
        case STEER_RIGHT, RIGHT: { return chevron(vec2(p.y, -p.x), 0.66, 0.62, 0.28); }
        case UP: { return chevron(p, 0.66, 0.62, 0.28); }
        case DOWN: { return chevron(vec2(p.x, -p.y), 0.66, 0.62, 0.28); }
        case OK: {
            return min(line(p, vec2(-0.68, 0.06), vec2(-0.2, 0.5), 0.28), line(p, vec2(-0.2, 0.5), vec2(0.7, -0.5), 0.28));
        }
        case BACK: {
            // An arrow that turns back.
            let bow = arc(p - vec2(0.22, 0.12), 0.44, 1.57, 0.22);
            let bars = min(line(p, vec2(-0.6, -0.32), vec2(0.22, -0.32), 0.22), line(p, vec2(-0.3, 0.56), vec2(0.22, 0.56), 0.22));
            let head = line(vec2(p.x, abs(p.y + 0.32)), vec2(-0.68, 0.), vec2(-0.32, 0.36), 0.22);
            return min(min(bow, bars), head);
        }
        case PLAY: { return wedge(p - vec2(0.1, 0.), 0.56, 0.7); }
        case REWIND, FORWARD: {
            let q = vec2(p.x * select(1., -1., kind == REWIND), p.y);
            return min(wedge(q + vec2(0.4, 0.), 0.36, 0.58), wedge(q - vec2(0.36, 0.), 0.36, 0.58));
        }
        case LAP_BACK, LAP_NEXT: {
            // To the line.
            let q = vec2(p.x * select(1., -1., kind == LAP_BACK), p.y);
            return min(wedge(q + vec2(0.14, 0.), 0.46, 0.62), box(q - vec2(0.52, 0.), vec2(0.11, 0.62), 0.05));
        }
        case SLOW: {
            // Play in a ring whose other half falls apart into dots.
            let turn = clamp(round((abs(atan2(p.y, p.x)) - 1.9) / 0.42), 0., 2.) * 0.42 + 1.9;
            let dots = length(vec2(p.x, abs(p.y)) - 0.86 * vec2(cos(turn), sin(turn))) - 0.1;
            return min(min(arc(p, 0.86, 1.45, 0.16), dots), wedge(p - vec2(0.05, 0.), 0.32, 0.42));
        }
        case FLASHBACK: {
            // A clock that runs back.
            let head = min(line(p, vec2(-0.86, -0.2), vec2(-0.86, -0.68), 0.17), line(p, vec2(-0.86, -0.2), vec2(-0.4, -0.2), 0.17));
            let hands = min(line(p, vec2(0.04, -0.38), vec2(0.04, 0.06), 0.16), line(p, vec2(0.04, 0.06), vec2(0.34, 0.22), 0.16));
            return min(min(arc(p, 0.8, 2.62, 0.17), head), hands);
        }
        case SAVE: {
            // Down into a tray.
            let q = vec2(abs(p.x), p.y);
            let tray = min(line(q, vec2(0.7, 0.3), vec2(0.7, 0.68), 0.18), line(q, vec2(0., 0.68), vec2(0.7, 0.68), 0.18));
            let arrow = min(line(p, vec2(0., -0.7), vec2(0., 0.24), 0.18), chevron(vec2(p.x, 0.08 - p.y), 0.36, 0.34, 0.18));
            return min(tray, arrow);
        }
        case CLIP_START, CLIP_END: {
            // The bracket at which the part begins or ends.
            let q = vec2(p.x * select(1., -1., kind == CLIP_END), abs(p.y));
            let bracket = min(line(q, vec2(-0.56, 0.), vec2(-0.56, 0.7), 0.18), line(q, vec2(-0.56, 0.7), vec2(-0.2, 0.7), 0.18));
            return min(bracket, wedge(p - vec2(select(0.24, -0.2, kind == CLIP_END), 0.), 0.32, 0.38));
        }
        default: { return NOTHING; }
    }
}

// `colour` with its share `a` over what is already there (premultiplied).
fn over(under: vec4<f32>, colour: vec3<f32>, a: f32) -> vec4<f32> {
    return vec4(colour * a, a) + under * (1. - a);
}
// How much of the pixel lies within the distance `d`.
fn cover(d: f32) -> f32 {
    return clamp(0.5 - d, 0., 1.);
}
// The standard is a little see-through; the player's 200 % makes it solid.
fn seen(times: f32) -> f32 {
    return clamp(0.85 * times, 0., 1.);
}

@fragment
fn fragment(in: UiVertexOutput) -> @location(0) vec4<f32> {
    let kind = u32(art.a.x + 0.5);
    let value = art.a.y;
    let held = art.a.z;
    let opacity = seen(art.a.w);

    let dark = linear(14., 16., 22.);
    let light = linear(236., 239., 245.);
    let amber = linear(255., 186., 30.);
    let pedal = kind == GAS || kind == BRAKE;
    let own = select(linear(218., 96., 86.), linear(100., 192., 124.), kind == GAS);

    // Pixels from the middle; every soft edge is one pixel wide.
    let half = in.size / 2.;
    let p = (in.uv - 0.5) * in.size;
    let small = min(half.x, half.y);
    let rim = max(small * 0.04, 1.5);
    var out = vec4(0.);

    if kind == DRAG {
        // Nobody steers: a double arrow says where to drag.
        let q = abs(p);
        let d = min(line(q, vec2(0.), vec2(half.x * 0.9, 0.), small * 0.13), line(q, vec2(half.x * 0.9, 0.), vec2(half.x * 0.9 - small * 0.5, small * 0.5), small * 0.13));
        out = over(out, dark, 0.45 * smoothstep(small * 0.3, 0., d));
        return over(out, light, 0.8 * cover(d)) * opacity;
    }
    if kind == SLIDER || kind == TILT {
        // The way to full lock: a track, its middle, and a knob.
        let knob = small * select(0.86, 0.6, kind == TILT);
        let track = box(p, vec2(half.x - small * 0.7, small * 0.17), small * 0.17);
        out = over(out, dark, 0.55 * cover(track));
        out = over(out, light, 0.6 * cover(abs(track) - rim * 0.35));
        let x = value * (half.x - small);
        out = over(out, amber, 0.9 * cover(box(p - vec2(x / 2., 0.), vec2(abs(x) / 2. + 1., small * 0.09), small * 0.09)));
        out = over(out, light, 0.9 * cover(box(p, vec2(rim * 0.5, small * 0.42), 0.)));
        let disc = length(p - vec2(x, 0.)) - knob;
        out = over(out, dark, 0.6 * cover(disc));
        out = over(out, amber, cover(abs(disc + rim) - rim * 0.7));
        return over(out, amber, cover(disc + knob * 0.66)) * opacity;
    }

    let square = pedal || kind == STEER_LEFT || kind == STEER_RIGHT;
    let shape = half - 1.5;
    let d = box(p, shape, select(min(shape.x, shape.y), small * 0.36, square));
    let inside = cover(d);
    if kind == STICK {
        let mark = mix(light, amber, held);
        out = over(out, dark, 0.28 * inside);
        out = over(out, light, 0.6 * cover(abs(d + rim * 0.5) - rim * 0.3));
        out = over(out, light, 0.5 * cover(line(vec2(abs(p.x), p.y), vec2(small * 0.84, 0.), vec2(small * 0.92, 0.), rim * 0.6)));
        let disc = length(p - vec2(value * small * art.b.x, 0.)) - small * 0.24;
        out = over(out, dark, 0.55 * cover(disc));
        out = over(out, mark, cover(abs(disc + rim * 0.5) - rim * 0.4));
        out = over(out, mark, 0.9 * cover(disc + small * 0.16));
    } else {
        // Dark glass with a soft light from above; the large pedals let more
        // of the road through.
        out = over(out, dark, select(0.5, 0.4, pedal) * inside);
        out = over(out, light, 0.10 * inside * smoothstep(0.15, -0.9, p.y / half.y));
        if pedal { out = over(out, own, 0.14 * inside); }
        if pedal {
            // The force rises from the foot, with a bright edge on top.
            let top = shape.y * (1. - 2. * value);
            if value > 0. {
                out = over(out, own, 0.58 * inside * clamp(p.y - top + 0.5, 0., 1.));
                out = over(out, light, 0.9 * inside * cover(abs(p.y - top - rim) - rim * 0.4));
            }
        } else {
            out = over(out, linear(150., 104., 14.), 0.75 * inside * held);
        }
        let edge = select(mix(light, amber, held), mix(own, light, 0.35), pedal);
        out = over(out, edge, 0.75 * cover(abs(d + rim * 0.5) - rim * 0.5));

        var mark = NOTHING;
        if pedal {
            // The pedal itself: a tall plate for gas, a wide one on its arm for the brake.
            let s = half.x;
            let q = p / s;
            if kind == GAS {
                let body = plate(q, 0.32, 0.44, 0.86, 0.14);
                let row = q.y - 0.27 * clamp(round(q.y / 0.27), -2., 2.);
                mark = min(abs(body) - 0.05, box(vec2(q.x, row), vec2(0.2, 0.05), 0.05)) * s;
            } else {
                let body = plate(q - vec2(0., -0.06), 0.60, 0.54, 0.44, 0.14);
                let y = q.y + 0.06;
                let row = y - 0.27 * clamp(round(y / 0.27), -1., 1.);
                let arm = max(line(q, vec2(0., 0.3), vec2(0., 0.86), 0.22), -body);
                mark = min(min(abs(body) - 0.05, arm), box(vec2(q.x, row), vec2(0.36, 0.05), 0.05)) * s;
            }
        } else {
            let s = small * select(0.57, 0.62, square);
            mark = icon(kind, p / s) * s;
        }
        // A dark halo keeps a light icon readable on a bright road.
        out = over(out, dark, 0.45 * inside * smoothstep(small * 0.12, 0., mark));
        let ink = select(mix(light, amber, held), light, pedal);
        out = over(out, ink, 0.95 * cover(mark));
    }
    return out * opacity;
}
