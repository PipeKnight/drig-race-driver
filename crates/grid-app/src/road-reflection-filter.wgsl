struct Blur {
    horizontal: f32,
    vertical: f32,
}
struct ScreenVertex {
    @builtin(position) position: vec4<f32>,
}
@group(0) @binding(0) var source: texture_2d<f32>;
@group(0) @binding(1) var<uniform> blur: Blur;

const LUMA = vec3(0.299, 0.587, 0.114);
const GAUSSIAN = array(0.199471, 0.176033, 0.120985, 0.064759, 0.026995, 0.008764, 0.002216);

fn load_at(position: vec2<f32>) -> vec3<f32> {
    let limit = vec2<i32>(textureDimensions(source)) - 1;
    return textureLoad(source, clamp(vec2<i32>(floor(position)), vec2(0), limit), 0).rgb;
}

// Both neighbour loads clamp at the edge. Coordinates are in texels, with
// the centres at integer plus half a texel. Every stage is already UNORM.
fn linear_at(position: vec2<f32>, axis: vec2<f32>) -> vec3<f32> {
    let along = dot(position, axis) - 0.5;
    let offset = fract(along);
    let centre = position - axis * offset;
    let a = load_at(centre);
    let b = load_at(centre + axis);
    return mix(a, b, offset);
}

fn weighted(sample: vec3<f32>, weight: f32) -> vec4<f32> {
    let rgb = sample * weight;
    let light = dot(rgb, LUMA);
    return vec4(rgb * light, light);
}

fn resolve(sum: vec4<f32>) -> vec4<f32> {
    if sum.w <= 0.0 {
        return vec4(0.0, 0.0, 0.0, 1.0);
    }
    return vec4(sum.rgb / sum.w, 1.0);
}

@fragment
fn across(input: ScreenVertex) -> @location(0) vec4<f32> {
    var sum = vec4(0.0);
    for (var i = -6; i <= 6; i++) {
        let point = input.position.xy + vec2(blur.horizontal * f32(i), 0.0);
        sum += weighted(linear_at(point, vec2(1.0, 0.0)), GAUSSIAN[abs(i)]);
    }
    return resolve(sum);
}

fn along(position: vec2<f32>, step: f32, interpolate: bool) -> vec4<f32> {
    var sum = vec4(0.0);
    for (var i = 0; i < 8; i++) {
        let offset = step * f32(i);
        let point = position - vec2(0.0, blur.vertical * offset);
        var colour = load_at(point);
        if interpolate {
            colour = linear_at(point, vec2(0.0, 1.0));
        }
        sum += weighted(colour, pow(0.9, offset));
    }
    return resolve(sum);
}

@fragment
fn streak_near(input: ScreenVertex) -> @location(0) vec4<f32> {
    return along(input.position.xy, 1.0, false);
}
@fragment
fn streak_mid(input: ScreenVertex) -> @location(0) vec4<f32> {
    return along(input.position.xy, 8.0, true);
}
@fragment
fn streak_far(input: ScreenVertex) -> @location(0) vec4<f32> {
    return along(input.position.xy, 64.0, false);
}
