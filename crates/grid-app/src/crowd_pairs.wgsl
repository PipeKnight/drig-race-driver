#import grid_app::encoded_lamp_attachments::{code_to_working,working_to_code}

fn corner(vertex: u32, depth: f32) -> vec4f {
    let uv = vec2f(f32((vertex << 1u) & 2u), f32(vertex & 2u));
    return vec4f(uv * vec2f(2.0, -2.0) + vec2f(-1.0, 1.0), depth, 1.0);
}

// The far depth (reversed z).
@vertex
fn fullscreen(@builtin(vertex_index) vertex: u32) -> @builtin(position) vec4f {
    return corner(vertex, 0.0);
}

// The near depth: every later draw fails behind it.
@vertex
fn fullscreen_near(@builtin(vertex_index) vertex: u32) -> @builtin(position) vec4f {
    return corner(vertex, 1.0);
}

#ifdef GRID_CROWD_COPY_DEPTH
@group(0) @binding(0) var scene_depth: texture_depth_2d;

@fragment
fn copy_depth(@builtin(position) pos: vec4f) -> @builtin(frag_depth) f32 {
    return textureLoad(scene_depth, vec2i(pos.xy), 0);
}
#endif

#ifdef GRID_CROWD_PAIR_CLOSE
@group(0) @binding(0) var owner: texture_2d<f32>;
@group(0) @binding(1) var lanes: texture_multisampled_2d<f32>;

// Keeps the pixels `resolve_pair` may write, a spectator at the centre or on a
// lane, and those `keep_open` marked for the lamps.
@fragment
fn close_unread(@builtin(position) pos: vec4f) {
    let p = vec2i(pos.xy);
    if max(max(textureLoad(lanes, p, 0).r, textureLoad(lanes, p, 1).r), textureLoad(owner, p, 0).r) >= 0.5 {
        discard;
    }
}
#endif

#ifdef GRID_CROWD_PAIR_OPEN
@fragment
fn keep_open() -> @location(0) vec4f {
    return vec4f(1.0);
}
#endif

#ifdef GRID_CROWD_PAIR_RESOLVE
@group(0) @binding(0) var owner: texture_2d<f32>;
@group(0) @binding(1) var scene_depth: texture_depth_2d;
@group(0) @binding(2) var pair: texture_multisampled_2d<f32>;
@group(0) @binding(3) var pair_depth: texture_depth_multisampled_2d;

@fragment
fn resolve_pair(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let p = vec2i(pos.xy);
    let a = textureLoad(pair, p, 0);
    let b = textureLoad(pair, p, 1);
    // A lane, or the centre, without geometry shows the sky, which the layer does not hold.
    if max(max(a.a, b.a), textureLoad(owner, p, 0).r) < 0.5 ||
       min(textureLoad(pair_depth, p, 0), textureLoad(pair_depth, p, 1)) <= 0.0 ||
       textureLoad(scene_depth, p, 0) <= 0.0 {
        discard;
    }

    // The original stores both lanes as RGB10 before its encoded-domain resolve.
    let codes = (round(working_to_code(a.rgb) * 1023.0) +
                 round(working_to_code(b.rgb) * 1023.0)) * 0.5;
    return vec4f(code_to_working(round(codes) / 1023.0), 1.0);
}
#endif
