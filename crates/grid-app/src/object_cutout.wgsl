#define_import_path grid::object_cutout

#import bevy_pbr::pbr_bindings::{material, base_color_texture}

@group(#{MATERIAL_BIND_GROUP}) @binding(105) var cutout_sampler: sampler;

// Keep the existing single-sample representation of the first covered lane.
const CAMERA_CUTOUT: f32 = 0.25;

fn camera_mesh_alpha(source_uv: vec2f, reciprocal_w: f32) -> f32 {
    let uv = (material.uv_transform * vec3f(source_uv, 1.0)).xy;
    let numerator = uv * reciprocal_w;
    let dx = dpdxFine(numerator);
    let dy = dpdyFine(numerator);
    let wx = dpdxFine(reciprocal_w);
    let wy = dpdyFine(reciprocal_w);
    // Sample at the D3D9 integer centre without moving geometry or depth.
    // The perspective numerator and reciprocal W are affine raster planes.
    let wc = reciprocal_w - 0.5 * (wx + wy);
    let valid = wc > 1e-10;
    let w = select(max(reciprocal_w, 1e-10), max(wc, 1e-10), valid);
    let centre = select(uv, (numerator - 0.5 * (dx + dy)) / w, valid);
    let du = (dx - centre * wx) / w;
    let dv = (dy - centre * wy) / w;
    return textureSampleGrad(base_color_texture, cutout_sampler, centre, du, dv).a;
}

#ifdef GRID_RAW_TRIAL
// Row 903 trial. Where a triangle is seen nearly edge on, 1/w at the integer
// centre can lie close to zero although the pixel itself is far from it: the
// coordinate and its gradients then grow without a limit. Such a pixel keeps
// its own centre, and a gradient beyond one whole texture reads the last level
// anyway.
fn camera_mesh_alpha_safe(source_uv: vec2f, reciprocal_w: f32) -> f32 {
    let uv = (material.uv_transform * vec3f(source_uv, 1.0)).xy;
    let numerator = uv * reciprocal_w;
    let dx = dpdxFine(numerator);
    let dy = dpdyFine(numerator);
    let wx = dpdxFine(reciprocal_w);
    let wy = dpdyFine(reciprocal_w);
    let own = max(reciprocal_w, 1e-10);
    let wc = reciprocal_w - 0.5 * (wx + wy);
    let valid = wc > 0.25 * own;
    let w = select(own, wc, valid);
    let centre = select(uv, (numerator - 0.5 * (dx + dy)) / w, valid);
    let du = clamp((dx - centre * wx) / w, vec2f(-1.0), vec2f(1.0));
    let dv = clamp((dy - centre * wy) / w, vec2f(-1.0), vec2f(1.0));
    return textureSampleGrad(base_color_texture, cutout_sampler, centre, du, dv).a;
}

// Where the trial differs: x 1/w at the integer centre against the pixel's own,
// y the larger gradient in textures a pixel.
fn camera_mesh_extremes(source_uv: vec2f, reciprocal_w: f32) -> vec2f {
    let uv = (material.uv_transform * vec3f(source_uv, 1.0)).xy;
    let numerator = uv * reciprocal_w;
    let dx = dpdxFine(numerator);
    let dy = dpdyFine(numerator);
    let wx = dpdxFine(reciprocal_w);
    let wy = dpdyFine(reciprocal_w);
    let wc = reciprocal_w - 0.5 * (wx + wy);
    let valid = wc > 1e-10;
    let w = select(max(reciprocal_w, 1e-10), max(wc, 1e-10), valid);
    let centre = select(uv, (numerator - 0.5 * (dx + dy)) / w, valid);
    let du = abs((dx - centre * wx) / w);
    let dv = abs((dy - centre * wy) / w);
    return vec2f(wc / max(reciprocal_w, 1e-10), max(max(du.x, du.y), max(dv.x, dv.y)));
}
#endif
