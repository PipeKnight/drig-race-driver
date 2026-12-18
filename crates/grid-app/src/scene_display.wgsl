// Shows the scaled 3D image opaque (render_scale.rs): colour only, alpha 1.
#import bevy_ui::ui_vertex_output::UiVertexOutput

@group(1) @binding(0) var scene: texture_2d<f32>;
@group(1) @binding(1) var scene_sampler: sampler;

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
