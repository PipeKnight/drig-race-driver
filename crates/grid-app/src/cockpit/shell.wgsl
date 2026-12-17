#define_import_path grid_app::cockpit_shell
#import bevy_pbr::{
    mesh_view_bindings::{view, lights},
    mesh_view_types::DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT,
    shadows::world_to_directional_light_local,
}

@group(#{MATERIAL_BIND_GROUP}) @binding(109) var shell_depth: texture_depth_2d;

// Match the focused Day kernel. Only the envelope-to-interior test
// uses raw depth; signed interior, driver and world shadows still apply.
fn shell_visibility(world: vec4f, pixel: vec2f) -> f32 {
    let extent = textureDimensions(shell_depth);
    if (view.shader_flags & 2u) == 0u || any(extent <= vec2u(1)) {
        return 1.0;
    }
    for (var light = 0u; light < lights.n_directional_lights; light += 1u) {
        let sun = lights.directional_lights[light];
        if (sun.flags & DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT) == 0u || sun.num_cascades != 3u {
            continue;
        }
        let local = world_to_directional_light_local(light, 0u, world);
        if local.w == 0.0 {
            return 1.0;
        }
        let angle = dot(floor(pixel) - 0.5 * view.main_pass_viewport.zw, vec2f(1.11840698, -1.88495559));
        let phase = vec2f(sin(angle), cos(angle));
        let taps = array(
            vec2f(0.0), vec2f(0.613704979, 0.441968977),
            vec2f(-0.576174974, 0.495998979), vec2f(-0.490496039, -0.850394011),
            vec2f(0.196620971, -1.03545702), vec2f(1.07985198, -0.198945999),
            vec2f(-1.10642195, -0.407754004), vec2f(-0.111259997, 1.26049805),
        );
        var lit = 0.0;
        for (var i = 0u; i < 8u; i += 1u) {
            let uv = local.xy + 0.0016 * phase * taps[i];
            let at = clamp(vec2i(floor(uv * vec2f(extent))), vec2i(0), vec2i(extent) - 1);
            lit += f32(local.z >= textureLoad(shell_depth, at, 0));
        }
        return lit * 0.125;
    }
    return 1.0;
}
