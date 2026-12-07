#import grid_app::encoded_lamp_attachments::{code_to_working,working_to_code}

@vertex
fn fullscreen(@builtin(vertex_index) vertex: u32) -> @builtin(position) vec4f {
    let uv = vec2f(f32((vertex << 1u) & 2u), f32(vertex & 2u));
    return vec4f(uv * vec2f(2.0, -2.0) + vec2f(-1.0, 1.0), 0.0, 1.0);
}

#ifdef GRID_CROWD_PAIR_RESOLVE
@group(0) @binding(0) var source: texture_2d<f32>;
@group(0) @binding(1) var source_depth: texture_depth_2d;
@group(0) @binding(2) var centre: texture_2d<f32>;
@group(0) @binding(3) var centre_depth: texture_depth_2d;
@group(0) @binding(4) var pair: texture_multisampled_2d<f32>;
@group(0) @binding(5) var pair_depth: texture_depth_multisampled_2d;

@fragment
fn resolve_pair(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let p = vec2i(pos.xy);
    let a = textureLoad(pair, p, 0);
    let b = textureLoad(pair, p, 1);
    let reference = textureLoad(centre, p, 0);
    if max(max(a.a, b.a), reference.a) < 0.5 ||
       min(textureLoad(pair_depth, p, 0), textureLoad(pair_depth, p, 1)) <= 0.0 ||
       textureLoad(source_depth, p, 0) != textureLoad(centre_depth, p, 0) ||
       any(textureLoad(source, p, 0).rgb != reference.rgb) {
        discard;
    }

    // The original stores both lanes as RGB10 before its encoded-domain resolve.
    let codes = (round(working_to_code(a.rgb) * 1023.0) +
                 round(working_to_code(b.rgb) * 1023.0)) * 0.5;
    return vec4f(code_to_working(round(codes) / 1023.0), 1.0);
}
#else
@group(0) @binding(0) var resolved: texture_2d<f32>;

@fragment
fn merge_pair(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let sample = textureLoad(resolved, vec2i(pos.xy), 0);
    if sample.a == 0.0 {
        discard;
    }
    return sample;
}
#endif
