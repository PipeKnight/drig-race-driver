#import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput

@group(0) @binding(0) var coverage: texture_multisampled_2d<f32>;
@group(0) @binding(1) var shaded_coverage: texture_multisampled_2d<f32>;
@group(0) @binding(2) var reconstructed_scene: texture_2d<f32>;

@fragment
fn seed(in: FullscreenVertexOutput, @builtin(sample_index) lane: u32) -> @location(0) vec4<f32> {
    return textureLoad(coverage, vec2<i32>(in.position.xy), i32(lane));
}

@fragment
fn finish(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let pixel = vec2<i32>(in.position.xy);
    let scene = textureLoad(reconstructed_scene, pixel, 0);
    var rgb = vec3<f32>(0.0);
    var covered = 0.0;
    for (var lane = 0; lane < 4; lane += 1) {
        let alpha = textureLoad(coverage, pixel, lane).a;
        // The coverage attachment contains alpha one only on the owned
        // opaque lanes. Optical draws on every other lane are ignored.
        if alpha > 0.0 {
            rgb += textureLoad(shaded_coverage, pixel, lane).rgb * alpha;
            covered += alpha;
        }
    }
    return vec4(scene.rgb * (1.0 - covered * 0.25) + rgb * 0.25, scene.a);
}
