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
