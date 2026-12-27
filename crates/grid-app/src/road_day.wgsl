// Shared by the two marking families and authored ground.
// The view bind group exposes a full-size texture only for the current
// viewer's completed Day pass. Probe views and missed frames bind 1x1.
#ifndef PREPASS_PIPELINE
// Bilinear clamp-to-edge at level zero without an extra sampler.
// Clamp each tap, including the negative half texel at UV zero.
fn road_linear_clamp(tex: texture_2d<f32>, uv: vec2f) -> vec4f {
    let size = textureDimensions(tex);
    let p = clamp(uv, vec2f(0.0), vec2f(1.0)) * vec2f(size) - 0.5;
    let base = vec2i(floor(p));
    let lo = max(base, vec2i(0));
    let hi = min(base + 1, vec2i(size) - 1);
    let f = fract(p);
    let a = mix(textureLoad(tex, lo, 0), textureLoad(tex, vec2i(hi.x, lo.y), 0), f.x);
    let b = mix(textureLoad(tex, vec2i(lo.x, hi.y), 0), textureLoad(tex, hi, 0), f.x);
    return mix(a, b, f.y);
}

// Match screen_ao_pass::mask_size, including odd internal resolutions.
// The active mask starts at (0,0) even for an offset scene viewport.
// Clamp to its last texel centre so filtering never reads the white padding.
fn road_contact_uv(pixel: vec2f, allocation: vec2u) -> vec2f {
    let viewport = view.main_pass_viewport;
    let extent = max(floor(viewport.zw * 0.5), vec2f(1.0));
    let scene_uv = (pixel - viewport.xy - 0.5) / viewport.zw;
    let size = vec2f(allocation);
    let uv = scene_uv * (extent / size) + 0.5 / size;
    return min(uv, (extent - 0.5) / size);
}

#ifdef GRID_DAY_SHADOW_MASK
@group(0) @binding(39) var day_shadow_mask: texture_2d<f32>;
#endif

// The sun's visibility from the Day mask, or -1 where the mask does not
// cover this view (then the shadow map decides).
fn road_day_mask(pixel: vec2f) -> f32 {
#ifdef GRID_DAY_SHADOW_MASK
    let size = textureDimensions(day_shadow_mask);
    if all(size > vec2u(1)) && all(size == vec2u(view.viewport.zw))
        && all(vec2u(pixel) < size) {
        // The port's Day store is top-down. Offset the integer raster
        // centre (+0.4, -0.4) before clamping, including the first row.
        let last = vec2i(size) - 1;
        let tap = clamp(pixel - vec2f(0.1, 0.9), vec2f(0.), vec2f(last));
        let lo = vec2i(tap);
        let hi = min(lo + 1, last);
        let f = fract(tap);
        let a = mix(textureLoad(day_shadow_mask, lo, 0).r,
                    textureLoad(day_shadow_mask, vec2i(hi.x, lo.y), 0).r, f.x);
        let b = mix(textureLoad(day_shadow_mask, vec2i(lo.x, hi.y), 0).r,
                    textureLoad(day_shadow_mask, hi, 0).r, f.x);
        return mix(a, b, f.y);
    }
#endif
    return -1.0;
}

fn road_sun_visibility(
    index: u32, position: vec4f, normal: vec3f, view_z: f32, pixel: vec2f,
) -> f32 {
    let mask = road_day_mask(pixel);
    if mask >= 0.0 {
        return mask;
    }
    return fetch_directional_shadow(index, position, normal, view_z, pixel);
}
#endif
