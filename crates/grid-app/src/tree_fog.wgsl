// What every tree program of the original shares: the light, on display values
// like every other surface, and as the last step the fade into fogColour from
// 30 m on.
#define_import_path grid::tree_fog

#import bevy_pbr::{
    mesh_functions::get_tag,
    mesh_types::MESH_FLAGS_SHADOW_RECEIVER_BIT,
    mesh_view_bindings::{lights, view},
    mesh_view_types::DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT,
    pbr_types::PbrInput,
    shadows::fetch_directional_shadow,
}

// tree_fog.rs Light.
struct Light {
    // backlightSunColour; w: how much of it the shadow takes.
    sun: vec4<f32>,
    // sunDirection; w: this light's share of the picture.
    direction: vec4<f32>,
    ambient: vec4<f32>,
    back: vec4<f32>,
}

fn to_display(rgb: vec3<f32>) -> vec3<f32> {
    let c = max(rgb, vec3(0.0));
    return select(1.055 * pow(c, vec3(1.0 / 2.4)) - 0.055, c * 12.92, c <= vec3(0.0031308));
}

fn to_linear(rgb: vec3<f32>) -> vec3<f32> {
    let c = max(rgb, vec3(0.0));
    return select(pow((c + 0.055) / 1.055, vec3(2.4)), c / 12.92, c <= vec3(0.04045));
}

// Bevy multiplied the saved shade `tint` into the linear texture; the
// original multiplies the texture's display values.
fn retinted(base: vec3<f32>, tint: vec3<f32>) -> vec3<f32> {
    return to_linear(to_display(base / max(tint, vec3(1.0e-4))) * tint);
}

// The share of the day's light: all of it but where a night takes over.
fn day_share(light: Light) -> f32 {
#ifdef GRID_TREE_NIGHT
    return light.direction.w * (1.0 - lights.authored_night.sun.w);
#else
    return light.direction.w;
#endif
}

// The lit share of the tree's five points, from its tag (tree_fog::Shade).
fn tree_shade(instance_index: u32) -> f32 {
    return 1.0 - 0.2 * f32(get_tag(instance_index) & 7u);
}

fn sun_visibility(pbr: PbrInput) -> f32 {
    if lights.n_directional_lights > 0u
            && (pbr.flags & MESH_FLAGS_SHADOW_RECEIVER_BIT) != 0u
            && (lights.directional_lights[0].flags & DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT) != 0u {
        let depth = (view.view_from_world * pbr.world_position).z;
        return fetch_directional_shadow(0u, pbr.world_position, pbr.world_normal, depth, pbr.frag_coord.xy);
    }
    return 1.0;
}

// `cosine` is N.L of the normal bent towards the sun, `density`
// InvFoliageDensity, `shadow` the sun's part after its shadow.
fn day_lit(base: vec3<f32>, light: Light, cosine: f32, density: f32, shadow: f32) -> vec3<f32> {
    let lit = light.sun.rgb * (saturate(saturate(cosine) + density) * shadow)
        + light.back.rgb * (0.5 * (1.0 - cosine)) + light.ambient.rgb;
    return to_linear(to_display(base) * lit);
}

// `fog`: fogColour and fogParams.w, the cap; `inverse`: fogParams.z.
fn faded(lit: vec4<f32>, range: f32, fog: vec4<f32>, inverse: f32) -> vec4<f32> {
    let amount = saturate((range - 30.0) * inverse) * fog.w;
    if amount <= 0.0 {
        return lit;
    }
    return vec4(to_linear(mix(to_display(lit.rgb), fog.rgb, amount)), lit.a);
}
