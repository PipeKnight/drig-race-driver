#import bevy_pbr::{
    mesh_view_bindings::view,
    pbr_bindings,
    pbr_prepass_functions,
    prepass_io::VertexOutput,
}

@group(#{MATERIAL_BIND_GROUP}) @binding(100) var<uniform> flags: u32;

#ifdef GRID_GLASS_NEAREST_GATE
@group(1) @binding(0) var nearest_visible_pane: texture_depth_2d;
#endif

struct MotionOnly {
    @location(1) motion_vector: vec2<f32>,
}

#ifdef VERTEX_UVS
fn glazing_uv(in: VertexOutput) -> vec2<f32> {
#ifdef STANDARD_MATERIAL_BASE_COLOR_UV_B
    let source_uv = in.uv_b;
#else
    let source_uv = in.uv;
#endif
    return (pbr_bindings::material.uv_transform * vec3(source_uv, 1.0)).xy;
}

fn glazing_mip_bias() -> f32 {
    return select(view.mip_bias, 0.0, (flags & 1u) != 0u);
}
#endif

@fragment
fn fragment(in: VertexOutput) -> MotionOnly {
    var alpha = 0.0;
    var transmitting_nearest = false;
#ifdef VERTEX_UVS
    let uv = glazing_uv(in);
    let bias = glazing_mip_bias();
    alpha = pbr_bindings::material.base_color.a * textureSampleBias(
        pbr_bindings::base_color_texture, pbr_bindings::base_color_sampler, uv, bias,
    ).a;
#ifdef GRID_GLASS_NEAREST_GATE
    // Both passes use the same positions and camera. Reverse depth increases
    // toward the camera. Layers behind this one keep filtered opacity.
    let nearest_depth = textureLoad(nearest_visible_pane, vec2<i32>(in.position.xy), 0);
    let nearest = in.position.z >= nearest_depth;
    transmitting_nearest = nearest;
    alpha = pbr_bindings::material.base_color.a * glazing_opacity(
        pbr_bindings::base_color_texture, pbr_bindings::base_color_sampler,
        uv, bias, nearest,
    );
#endif
#ifdef VERTEX_COLORS
    alpha *= in.color.a;
#endif
#endif
    // Only motion is exposed to native reconstruction. Scene depth is retained.
    let dominant_transmission = transmitting_nearest && alpha > 0.5;
    if alpha < 1.0 && !dominant_transmission {
        discard;
    }
    return MotionOnly(pbr_prepass_functions::calculate_motion_vector(in.world_position, in.previous_world_position));
}

#ifdef GRID_GLASS_NEAREST_DEPTH
@fragment
fn nearest_layer(in: VertexOutput) {
    var coverage = 0.0;
#ifdef VERTEX_UVS
    coverage = pbr_bindings::material.base_color.a * textureSampleBias(
        pbr_bindings::base_color_texture, pbr_bindings::base_color_sampler,
        glazing_uv(in), glazing_mip_bias(),
    ).a;
#ifdef VERTEX_COLORS
    coverage *= in.color.a;
#endif
#endif
    if coverage <= 0.0 {
        discard;
    }
}
#endif

#ifdef GRID_GLASS_NEAREST_GATE
fn glazing_opacity(
    atlas: texture_2d<f32>, tex_sampler: sampler, uv: vec2<f32>, bias: f32, nearest: bool,
) -> f32 {
    let dx = dpdx(uv);
    let dy = dpdy(uv);
    let center = textureSampleBias(atlas, tex_sampler, uv, bias).a;
    let offsets = array(0.25 * (dx + dy), 0.25 * (dx - dy), 0.25 * (-dx + dy), -0.25 * (dx + dy));
    var source_opacity = 0.0;
    if nearest {
        for (var index = 0u; index < 4u; index += 1u) {
            source_opacity += textureSampleLevel(atlas, tex_sampler, uv + offsets[index], 0.0).a;
        }
        source_opacity *= 0.25;
    }
    let mip = 0.5 * exp2(bias);
    var coverage = 0.0;
    var opaque = center >= 1.0;
    var translucent = center < 1.0;
    for (var index = 0u; index < 4u; index += 1u) {
        let opacity = textureSampleGrad(atlas, tex_sampler, uv + offsets[index], dx * mip, dy * mip).a;
        coverage += opacity;
        opaque = opaque || opacity >= 1.0;
        translucent = translucent || opacity < 1.0;
    }
    // Only the nearest visible pane can use the authored full-resolution
    // opacity as proof. Farther panes continue to use their filtered coverage.
    if nearest && source_opacity >= 1.0 {
        return 1.0;
    }
    if opaque && translucent && coverage > 0.0 {
        return coverage * 0.25;
    }
    return center;
}
#endif
