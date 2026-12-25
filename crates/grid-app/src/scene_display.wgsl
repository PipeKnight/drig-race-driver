// Shows the scaled 3D image opaque (render_scale.rs): colour only, alpha 1.
#import bevy_ui::ui_vertex_output::UiVertexOutput

@group(1) @binding(0) var scene: texture_2d<f32>;
@group(1) @binding(1) var scene_sampler: sampler;

#ifdef DRIG_RECONSTRUCTED
fn at(uv: vec2f) -> vec3f { return textureSample(scene, scene_sampler, uv).rgb; }

// The output of GSR 2 has two screen pixels per rendered one, and its moving
// edges keep a pattern of single pixels. Averages of two by two pixels do not
// see it, so the difference between near and far ones sharpens without it.
// The strength is the owner's choice (Q67).
@fragment
fn fragment(in: UiVertexOutput) -> @location(0) vec4<f32> {
    let texel = 1.0 / vec2f(textureDimensions(scene));
    let near = 0.5 * (at(in.uv + 0.5 * texel) + at(in.uv - 0.5 * texel));
    let l = at(in.uv - vec2f(2.5 * texel.x, 0.0));
    let r = at(in.uv + vec2f(2.5 * texel.x, 0.0));
    let t = at(in.uv - vec2f(0.0, 2.5 * texel.y));
    let b = at(in.uv + vec2f(0.0, 2.5 * texel.y));
    let lo = min(near, min(min(l, r), min(t, b)));
    let hi = max(near, max(max(l, r), max(t, b)));
    // Less at strong edges, and never past the brightness around the pixel.
    let luma = vec3f(0.2126, 0.7152, 0.0722);
    let amount = 1.0 - saturate(dot(hi, luma) - dot(lo, luma));
    let shown = clamp(near + (near - 0.25 * (l + r + t + b)) * amount, lo, hi);
    return vec4(shown * shown, 1.0);
}
#else
@fragment
fn fragment(in: UiVertexOutput) -> @location(0) vec4<f32> {
    let c = textureSample(scene, scene_sampler, in.uv).rgb;
#ifdef DRIG_TEMPORAL_SHARPEN
    // Bounded high-pass on the reconstructed scene, before the native HUD.
    let step = 1.5 / vec2f(textureDimensions(scene));
    let dx = vec2f(step.x, 0.0);
    let dy = vec2f(0.0, step.y);
    let l = textureSample(scene, scene_sampler, in.uv - dx).rgb;
    let r = textureSample(scene, scene_sampler, in.uv + dx).rgb;
    let t = textureSample(scene, scene_sampler, in.uv - dy).rgb;
    let b = textureSample(scene, scene_sampler, in.uv + dy).rgb;
    let lo = min(c, min(min(l,r),min(t,b)));
    let hi = max(c, max(max(l,r),max(t,b)));
    let detail = c - 0.25 * (l + r + t + b);
#ifdef DRIG_TEMPORAL_SOFT
    let amount = 0.4;
#else
    let amount = 0.85;
#endif
    return vec4(clamp(c + detail * amount, lo, hi), 1.0);
#else
    return vec4(c, 1.0);
#endif
}
#endif
