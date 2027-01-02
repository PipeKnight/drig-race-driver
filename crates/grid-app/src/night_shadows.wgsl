// Moving car shadows from the night lamps (docs/NIGHT_LIGHTS.md "Car shadows").
// One tile of the atlas holds, for one lamp, how far the nearest car surface
// lies along the lamp's axis. Lamp space is q of `grid_night_term`:
// x and y across the beam, z along it, |x|, |y| < 2z lit.
struct Input {
    @location(0) position: vec3<f32>,
    @location(1) row_x: vec4<f32>,
    @location(2) row_y: vec4<f32>,
    @location(3) row_z: vec4<f32>,
    // Centre and half size of the tile in x/z, y/z.
    @location(4) crop: vec4<f32>,
}
struct Output {
    @builtin(position) clip: vec4<f32>,
    @location(0) along: f32,
}
@vertex
fn vertex(in: Input) -> Output {
    let p = vec4(in.position, 1.0);
    let q = vec3(dot(in.row_x, p), dot(in.row_y, p), dot(in.row_z, p));
    let at = (q.xy - in.crop.xy * q.z) / in.crop.zw;
    return Output(vec4(at.x, -at.y, q.z - GRID_SHADOW_NEAR, q.z), q.z);
}
@fragment
fn fragment(in: Output) -> @location(0) vec4<f32> {
    return vec4(in.along, 0.0, 0.0, 0.0);
}
