// Coded from the saved rigid vertex program (F1239). UV0 remains unchanged.
fn animated_atlas_uv(uv: vec2<f32>, normal_x: f32, time: f32, params: vec4<f32>) -> vec2<f32> {
    let count = params.x;
    if count <= 1.0 {
        return uv;
    }
    let rate = params.y;
    let period = count / rate + params.z;
    let phase = select(normal_x, 0.0, params.w > 0.5);
    let cycle_time = fract((time + phase) / period) * period;
    let frame = min(floor(cycle_time * rate), count - 1.0);
    return vec2<f32>((uv.x + frame) / count, uv.y);
}
