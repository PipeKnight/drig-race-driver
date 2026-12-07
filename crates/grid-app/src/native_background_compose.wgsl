@group(0) @binding(0) var reconstructed_scene: texture_2d<f32>;
@group(0) @binding(1) var source_and_occlusion: texture_2d<f32>;
@group(0) @binding(2) var<uniform> raster_shift: vec4<f32>;

const GAUSSIAN = array(1.0, 4.0, 6.0, 4.0, 1.0);
const RGB_LUMA = vec3<f32>(0.2126, 0.7152, 0.0722);

fn high_pass_reconstruction(pixel: vec2<i32>, center: vec3<f32>) -> f32 {
    var blurred = 0.0;
    for (var y = 0; y < 5; y++) {
        for (var x = 0; x < 5; x++) {
            let neighbor = textureLoad(reconstructed_scene, pixel + vec2<i32>(x-2, y-2), 0).rgb;
            blurred += dot(neighbor, RGB_LUMA) * GAUSSIAN[x] * GAUSSIAN[y];
        }
    }
    return dot(center, RGB_LUMA) - blurred / 256.0;
}

fn source_high_pass_ceiling(pixel: vec2<i32>) -> f32 {
    // All candidate peak neighborhoods share this 9-by-9 footprint.
    var luma: array<f32, 81>;
    for (var y = 0; y < 9; y++) {
        for (var x = 0; x < 9; x++) {
            luma[y*9+x] = dot(textureLoad(source_and_occlusion, pixel + vec2<i32>(x-4,y-4), 0).rgb, RGB_LUMA);
        }
    }
    var horizontal: array<f32, 45>;
    for (var y = 0; y < 9; y++) {
        for (var x = 0; x < 5; x++) {
            var value = 0.0;
            for (var k = 0; k < 5; k++) {
                value += luma[y*9+x+k] * GAUSSIAN[k];
            }
            horizontal[y*5+x] = value;
        }
    }
    var peak = -65504.0;
    for (var y = 0; y < 5; y++) {
        for (var x = 0; x < 5; x++) {
            var value = 0.0;
            for (var k = 0; k < 5; k++) {
                value += horizontal[(y+k)*5+x] * GAUSSIAN[k];
            }
            peak = max(peak, luma[(y+2)*9+x+2] - value / 256.0);
        }
    }
    return peak;
}

fn current_scene_on_output_grid(pixel: vec2<i32>) -> vec3<f32> {
    let source = vec2<f32>(pixel) + raster_shift.xy;
    let base = vec2<i32>(floor(source));
    let f = fract(source);
    let hi = mix(textureLoad(source_and_occlusion, base, 0).rgb,
                 textureLoad(source_and_occlusion, base + vec2<i32>(1,0), 0).rgb, f.x);
    let lo = mix(textureLoad(source_and_occlusion, base + vec2<i32>(0,1), 0).rgb,
                 textureLoad(source_and_occlusion, base + vec2<i32>(1,1), 0).rgb, f.x);
    return mix(hi, lo, f.y);
}

fn recover_background(pixel: vec2<i32>, scene: vec3<f32>) -> vec3<f32> {
    let occlusion = textureLoad(source_and_occlusion, pixel, 0).a;
    let size = vec2<i32>(textureDimensions(reconstructed_scene));
    if occlusion <= 0.0 || any(pixel < vec2<i32>(4)) || any(pixel + vec2<i32>(4) >= size) {
        return scene;
    }
    let history_detail = high_pass_reconstruction(pixel, scene);
    if history_detail <= source_high_pass_ceiling(pixel) {
        return scene;
    }
    return mix(scene, current_scene_on_output_grid(pixel), clamp(occlusion, 0.0, 1.0));
}

@fragment
fn fragment(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let pixel = vec2<i32>(position.xy);
    let scene = textureLoad(reconstructed_scene, pixel, 0);
    return vec4<f32>(recover_background(pixel, scene.rgb), scene.a);
}
