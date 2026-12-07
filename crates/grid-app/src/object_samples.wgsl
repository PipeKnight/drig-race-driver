#define_import_path grid::object_samples

fn display_code(rgb: vec3f) -> vec3f {
    let c = saturate(rgb);
    return select(1.055 * pow(c, vec3f(1.0 / 2.4)) - 0.055,
                  c * 12.92, c <= vec3f(0.0031308));
}

fn working_colour(rgb: vec3f) -> vec3f {
    return select(pow((rgb + 0.055) / 1.055, vec3f(2.4)),
                  rgb / 12.92, rgb <= vec3f(0.04045));
}

struct ObjectSampleOutput {
    @location(0) rgba: vec4f,
    @location(1) touched: f32,
}

fn object_sample_output(colour: vec4f) -> ObjectSampleOutput {
    return ObjectSampleOutput(vec4f(display_code(colour.rgb), saturate(colour.a)), 1.0);
}

@vertex
fn fullscreen(@builtin(vertex_index) vertex: u32) -> @builtin(position) vec4f {
    let p = vec2f(f32((vertex << 1u) & 2u), f32(vertex & 2u));
    return vec4f(p * vec2f(2.0, -2.0) + vec2f(-1.0, 1.0), 0.0, 1.0);
}

#ifdef GRID_OBJECT_SAMPLE_SEED
@group(0) @binding(0) var centre_colour: texture_2d<f32>;
@group(0) @binding(1) var centre_depth: texture_depth_2d;

struct SeedOutput {
    @location(0) rgba: vec4f,
    @location(1) touched: f32,
    @builtin(frag_depth) depth: f32,
}

@fragment
fn seed(@builtin(position) position: vec4f) -> SeedOutput {
    let p = vec2i(position.xy);
    let colour = textureLoad(centre_colour, p, 0);
    return SeedOutput(vec4f(display_code(colour.rgb), saturate(colour.a)), 0.0,
                      textureLoad(centre_depth, p, 0));
}
#endif

#ifdef GRID_OBJECT_SAMPLE_COPY
@group(0) @binding(0) var sample_colour: texture_multisampled_2d<f32>;

@fragment
fn copy_lane(@builtin(position) position: vec4f) -> @location(0) vec4f {
    let colour = textureLoad(sample_colour, vec2i(position.xy), #{GRID_OBJECT_SAMPLE_LANE});
    return vec4f(working_colour(colour.rgb), colour.a);
}
#endif

#ifdef GRID_OBJECT_SAMPLE_RESOLVE
@group(0) @binding(0) var sample_colour: texture_multisampled_2d<f32>;
@group(0) @binding(1) var sample_mask: texture_multisampled_2d<f32>;
@group(0) @binding(2) var sample_depth: texture_depth_multisampled_2d;

struct ResolveOutput {
    @location(0) rgba: vec4f,
    @builtin(frag_depth) depth: f32,
}

@fragment
fn resolve(@builtin(position) position: vec4f) -> ResolveOutput {
    let p = vec2i(position.xy);
    if max(textureLoad(sample_mask, p, 0).r, textureLoad(sample_mask, p, 1).r) == 0.0 {
        discard;
    }
    let average = 0.5 * (textureLoad(sample_colour, p, 0) + textureLoad(sample_colour, p, 1));
    let levels = vec4f(1023.0, 1023.0, 1023.0, 3.0);
    let code = round(average * levels) / levels;
    let nearest = max(textureLoad(sample_depth, p, 0), textureLoad(sample_depth, p, 1));
    return ResolveOutput(vec4f(working_colour(code.rgb), code.a), nearest);
}
#endif
