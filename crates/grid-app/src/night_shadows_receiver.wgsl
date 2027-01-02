// The share of a night lamp's light that reaches a surface past the cars
// (night_shadows.rs). `gap`: how much nearer to the lamp a car has to be.
fn grid_lamp_shadow(light_id: u32, position: vec3<f32>, gap: f32) -> f32 {
#ifdef CLUSTERED_DECALS_ARE_USABLE
    let light = &view_bindings::clustered_lights.data[light_id];
    let index = (*light).decal_index;
    if index == 0xFFFFFFFFu {
        return 1.0;
    }
    let decal = &view_bindings::clustered_decals.decals[index];
    let tag = (*decal).tag;
    let tile = (tag >> 8u) & 0xFFu;
    if (tag & 0xFFFF0000u) != GRID_NIGHT_TAG || tile == 0u {
        return 1.0;
    }
    let q = -((*decal).local_from_world * vec4(position, 1.0)).xyz;
    let size = select(GRID_SHADOW_BEAM, GRID_SHADOW_LAMP, (*light).shadow_depth_bias == GRID_NIGHT_STREET);
    let lit = grid_shadow_lit(tile - 1u, vec4((*decal).world_position, (*decal).bounding_sphere_radius), q, gap, size,
        (*decal).normal_map_texture_index, (*decal).metallic_roughness_texture_index);
    return 1.0 - f32(tag & 0xFFu) / 255.0 * (1.0 - lit);
#else
    return 1.0;
#endif
}
