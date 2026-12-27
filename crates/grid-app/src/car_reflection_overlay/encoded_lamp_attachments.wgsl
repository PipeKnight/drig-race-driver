// The seed/merge passes and the fragment output of the encoded cover variant.
// The cover caller supplies the same post-fog straight RGBA as the linear arm.
#define_import_path grid_app::encoded_lamp_attachments

#ifdef GRID_LAMP_RESOLVE_SAMPLES
@group(0) @binding(0) var sample_colour: texture_multisampled_2d<f32>;
@group(0) @binding(1) var sample_touched: texture_multisampled_2d<f32>;
#else
@group(0) @binding(0) var source: texture_2d<f32>;
#ifdef GRID_LAMP_SEED_SAMPLES
@group(0) @binding(1) var seed_depth: texture_depth_2d;
#ifdef GRID_LAMP_OPAQUE_BACKING
@group(0) @binding(2) var reference_colour: texture_2d<f32>;
@group(0) @binding(3) var reference_depth: texture_depth_2d;
@group(0) @binding(4) var backing_colour: texture_multisampled_2d<f32>;
@group(0) @binding(5) var backing_depth: texture_depth_multisampled_2d;
@group(0) @binding(6) var lens_writes: texture_2d<f32>;
#endif
#else
@group(0) @binding(1) var touched: texture_2d<f32>;
#endif
#endif

fn working_to_code(rgb: vec3f) -> vec3f {
    let c = clamp(rgb, vec3f(0.0), vec3f(1.0));
    return select(1.055 * pow(c, vec3f(1.0 / 2.4)) - 0.055,
                  12.92 * c, c <= vec3f(0.0031308));
}

fn code_to_working(rgb: vec3f) -> vec3f {
    return select(pow((rgb + 0.055) / 1.055, vec3f(2.4)),
                  rgb / 12.92, rgb <= vec3f(0.04045));
}

@vertex
fn fullscreen(@builtin(vertex_index) vertex: u32) -> @builtin(position) vec4f {
    let uv = vec2f(f32((vertex << 1u) & 2u), f32(vertex & 2u));
    return vec4f(uv * vec2f(2.0, -2.0) + vec2f(-1.0, 1.0), 0.0, 1.0);
}

struct EncodedCoverOutput {
    @location(0) rgba: vec4f,
    @location(1) touched: f32,
}

fn encoded_cover_output(working: vec4f) -> EncodedCoverOutput {
    let alpha = saturate(working.a);
    // Alpha zero still reaches the cover's real depth attachment.
#ifdef GRID_LAMP_PAIR_WRITE_MASK
    let unchanged_colour = 1.0 / 255.0;
#else
    let unchanged_colour = 0.0;
#endif
    return EncodedCoverOutput(vec4f(working_to_code(working.rgb), alpha),
                              select(unchanged_colour, 1.0, alpha > 0.0));
}

#ifdef GRID_LAMP_RESOLVE_SAMPLES
@fragment
fn merge_samples(@builtin(position) position: vec4f) -> @location(0) vec4f {
    let p = vec2i(position.xy);
    if max(textureLoad(sample_touched, p, 0).r, textureLoad(sample_touched, p, 1).r) < 0.5 {
        discard;
    }
    let code = (textureLoad(sample_colour, p, 0) + textureLoad(sample_colour, p, 1)) * 0.5;
    let levels = vec4f(1023.0, 1023.0, 1023.0, 3.0);
    let resolved = round(code * levels) / levels;
    return vec4f(code_to_working(resolved.rgb), resolved.a);
}

@fragment
fn record_lens_writes(@builtin(position) position: vec4f) -> @location(0) f32 {
    let p = vec2i(position.xy);
    return select(0.0, 1.0, max(textureLoad(sample_touched, p, 0).r,
                                textureLoad(sample_touched, p, 1).r) > 0.0);
}
#else
fn seed_colour(p: vec2i) -> vec4f {
    let rgba = textureLoad(source, p, 0);
    return vec4f(working_to_code(rgba.rgb), saturate(rgba.a));
}

#ifdef GRID_LAMP_SEED_SAMPLES
// The seed also clears the coverage mask inside its transfer area, so the
// span targets need no full-target clear (issue 102, desktop F1877).
struct CoverSampleSeed {
    @location(0) rgba: vec4f,
    @location(1) touched: f32,
    @builtin(frag_depth) depth: f32,
}

@fragment
fn seed_samples(@builtin(position) position: vec4f) -> CoverSampleSeed {
    let p = vec2i(position.xy);
    return CoverSampleSeed(seed_colour(p), 0.0, textureLoad(seed_depth, p, 0));
}

#ifdef GRID_LAMP_OPAQUE_BACKING
@fragment
fn seed_opaque_backing(@builtin(position) position: vec4f,
                       @builtin(sample_index) lane: u32) -> CoverSampleSeed {
    let p = vec2i(position.xy);
    let depth = textureLoad(seed_depth, p, 0);
    let z0 = textureLoad(backing_depth, p, 0);
    let z1 = textureLoad(backing_depth, p, 1);
    let current = textureLoad(source, p, 0);
    // The independent centre replay must still describe the scene pixel
    // at this boundary. In particular, do not overwrite panes, decals or
    // an earlier lens. With no geometry on a lane we also have no sky value.
    if depth > 0.0 && z0 > 0.0 && z1 > 0.0 &&
        depth == textureLoad(reference_depth, p, 0) &&
        textureLoad(lens_writes, p, 0).r == 0.0 &&
        all(current.rgb == textureLoad(reference_colour, p, 0).rgb) {
        let value = textureLoad(backing_colour, p, i32(lane));
        return CoverSampleSeed(vec4f(working_to_code(value.rgb), saturate(current.a)), 0.0,
                               select(z0, z1, lane == 1u));
    }
    return CoverSampleSeed(seed_colour(p), 0.0, depth);
}
#endif
#else
// Reads working main colour. Output goes to RGB10A2 with no blending; the
// coverage mask is cleared inside the transfer area.
struct CoverSeed {
    @location(0) rgba: vec4f,
    @location(1) touched: f32,
}

@fragment
fn seed(@builtin(position) position: vec4f) -> CoverSeed {
    return CoverSeed(seed_colour(vec2i(position.xy)), 0.0);
}

// Reads RGB10A2 and its R8 activity mask. Output replaces touched main pixels.
@fragment
fn merge(@builtin(position) position: vec4f) -> @location(0) vec4f {
    let p = vec2i(position.xy);
    if textureLoad(touched, p, 0).r == 0.0 {
        discard;
    }
    let rgba = textureLoad(source, p, 0);
    return vec4f(code_to_working(rgba.rgb), rgba.a);
}
#endif
#endif
