// Crowd tint and the route's encoded lighting for distant spectator cards.
#ifdef GRID_PROJECTED_RECEIVER
#import grid::night_lights_vehicle::projected_rgb
#endif
#import bevy_pbr::{forward_io::{VertexOutput,FragmentOutput},pbr_fragment::pbr_input_from_standard_material,pbr_functions::{apply_pbr_lighting,main_pass_post_lighting_processing,alpha_discard}}
#import bevy_pbr::mesh_view_bindings::{view, lights}
#import bevy_pbr::mesh_view_types::DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT
#import bevy_pbr::shadows::{fetch_directional_shadow, get_cascade_index}
#ifdef BINDLESS
#import bevy_pbr::mesh_bindings::mesh
#import bevy_render::bindless::{bindless_samplers_filtering, bindless_textures_2d}
#else
#ifdef GRID_CROWD_STANDING_TAG
#import bevy_pbr::mesh_bindings::mesh
#endif
#endif

struct TintColours {
    colour0: vec4<f32>,
    colour1: vec4<f32>,
    colour2: vec4<f32>,
}
struct BillboardLight {
    sun: vec4<f32>,
    back: vec4<f32>,
    ambient: vec4<f32>,
    direction: vec4<f32>,
    // w: how far the sun has left the position route.clm was made for, 0 to 1.
    fog: vec4<f32>,
}
#ifdef BINDLESS
// One index per binding 100..106 of Tint (crowd_preview.rs); 103 and 104 are free.
struct TintIndices {
    map: u32,
    map_sampler: u32,
    colours: u32,
    free0: u32,
    free1: u32,
    light: u32,
    palettes: u32,
}
@group(#{MATERIAL_BIND_GROUP}) @binding(120) var<storage> tint_indices: array<TintIndices>;
@group(#{MATERIAL_BIND_GROUP}) @binding(121) var<storage> tint_colours: array<TintColours>;
// Every card or body material indexes the shared buffer of its family.
@group(#{MATERIAL_BIND_GROUP}) @binding(122) var<storage> tint_light: binding_array<BillboardLight>;
#else
@group(#{MATERIAL_BIND_GROUP}) @binding(100) var tint_map:texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(101) var tint_sampler:sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(102) var<uniform> tint_colours: TintColours;
@group(#{MATERIAL_BIND_GROUP}) @binding(105) var<uniform> tint_light: BillboardLight;
#ifdef GRID_CROWD_PALETTES
@group(#{MATERIAL_BIND_GROUP}) @binding(106) var standing_palettes: texture_2d<f32>;
#endif
#endif

fn display_to_linear(display: vec3<f32>) -> vec3<f32> {
    let c = max(display, vec3(0.0));
    return select(pow((c + 0.055) / 1.055, vec3(2.4)), c / 12.92, c <= vec3(0.04045));
}

// A near body and its card share one 4x4 threshold pattern. Their two bytes
// add up to 255 during the change, so each pixel shows exactly one of them.
// crowd_preview.rs (`HANDOVER`) repeats this rule for depth, motion and shadow.
fn handover_step(byte: u32) -> u32 {
    return (byte * 16u + 127u) / 255u;
}
fn handover_threshold(position: vec2<f32>) -> u32 {
    let cell = vec2<u32>(position) & vec2(3u);
    let rows = vec4<u32>(0x0a020800u, 0x060e040cu, 0x09010b03u, 0x050d070fu);
    return (rows[cell.y] >> (cell.x * 8u)) & 15u;
}

// Night: crowd_rd4S (crowd_shadowed.cg.fp) reads the lamp mask, (1, lamps' light),
// in place of the person's stored shade, and adds that light to the diffuse light.
// The distant cards' crowd_billboard has no such twin: they stay as by day.
// Returns the light in `rgb` and the sun's visibility in `a`.
fn crowd_night(pixel: vec2f, world: vec4f, normal: vec3f, visibility: f32) -> vec4f {
#ifdef GRID_PROJECTED_RECEIVER
    if lights.projected_light_unit > 0.0 {
        return vec4f(projected_rgb(pixel, world, normal, lights.projected_light_unit), 1.0);
    }
#endif
    return vec4f(vec3f(0.0), visibility);
}

// The original shades a person by one stored flag (route.clm), made for the
// authored sun. Where the sun has moved away from it, the sun's own shadow maps
// answer for the point `head`, so the light still falls on whole people.
fn crowd_sun_visibility(stored: f32, light: BillboardLight, head: vec3<f32>) -> f32 {
    if light.fog.w <= 0.0 {
        return stored;
    }
    // Lights without shadows sort first: the baseline look's fill precedes the sun.
    var sun = 0u;
    while sun < lights.n_directional_lights
        && (lights.directional_lights[sun].flags & DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT) == 0u {
        sun += 1u;
    }
    if sun >= lights.n_directional_lights {
        return stored;
    }
    let at = vec4(head, 1.0);
    let depth = (view.view_from_world * at).z;
    if get_cascade_index(sun, depth) >= lights.directional_lights[sun].num_cascades {
        return stored;
    }
    let now = fetch_directional_shadow(sun, at, light.direction.xyz, depth, vec2(0.5));
    return mix(stored, now, light.fog.w);
}

#ifdef GRID_SOURCE_CARD_COVERAGE
struct CardOutput {
    @location(0) color: vec4<f32>,
    @builtin(sample_mask) samples: u32,
}

fn card_output(colour: vec4<f32>) -> CardOutput {
    let alpha = colour.a;
#ifdef GRID_CARD_COVERAGE_2
    let covered = select(select(0u, 1u, alpha >= 0.25), 3u, alpha >= 0.75);
#else
    // Original sample order at standard Vulkan 4x locations: 3, 0, 1, 2.
    let low = select(0u, 8u, alpha >= 0.125);
    let mid = select(low, 9u, alpha >= 0.375);
    let high = select(mid, 11u, alpha >= 0.625);
    let covered = select(high, 15u, alpha >= 0.875);
#endif
    return CardOutput(vec4(colour.rgb, 1.0), covered);
}
#else
alias CardOutput = FragmentOutput;

fn card_output(colour: vec4<f32>) -> CardOutput {
    var out: FragmentOutput;
    out.color = colour;
    return out;
}
#endif

fn owner_output(colour: vec4f, owner: u32) -> CardOutput {
    var output = card_output(colour);
#ifdef GRID_CROWD_PAIR_OWNER
    // Private opaque replay only. The main attachment's alpha remains unchanged.
    output.color.a = 1.0;
#endif
#ifdef GRID_DEBUG_CARD_OWNER_MARKER
    // The full-size fixed view is larger than every auxiliary cube face.
    if owner != 0u && all(view.viewport.zw > vec2f(512.)) {
        let code = (owner << 1u) | (countOneBits(owner) & 1u);
        let lanes = vec3u(code & 63u, (code >> 6u) & 63u, code >> 12u);
        let rgb = display_to_linear(vec3f(vec3u(2u) + 4u * lanes) / 255.);
        output.color = vec4f(rgb, output.color.a);
    }
#endif
    return output;
}

@fragment
fn fragment(in:VertexOutput,@builtin(front_facing) front:bool)->CardOutput{
    var surface_in = in;
#ifdef BINDLESS
    let slots = tint_indices[mesh[in.instance_index].material_and_lightmap_bind_group_slot & 0xffffu];
    let colours = tint_colours[slots.colours];
    let billboard_light = tint_light[slots.light];
#else
    let colours = tint_colours;
    let billboard_light = tint_light;
#endif
#ifdef GRID_CROWD_STANDING_TAG
    let standing_tag = mesh[in.instance_index].tag;
#endif
#ifdef GRID_CROWD_STANDING_APPEARANCE
    // Both installed colour samplers see the same shifted coordinates.
    // Only the independent low-byte coverage reaches the alpha test.
    surface_in.uv.x += f32((standing_tag >> 8u) & 3u) * 0.25;
#endif
    var pbr=pbr_input_from_standard_material(surface_in,front);
#ifdef GRID_CROWD_DISTANCE_FADE
    let card_tag = u32(round(in.uv_b.y));
    if handover_threshold(in.position.xy) + handover_step(card_tag & 255u) < 16u {
        discard;
    }
#endif
#ifdef GRID_CROWD_STANDING_COVERAGE
    if handover_threshold(in.position.xy) >= handover_step(standing_tag & 255u) {
        discard;
    }
    pbr.material.base_color.a = 1.0;
#endif
#ifdef GRID_CROWD_OWNER_MASK
    // The coverage alone, by the rules of the outputs below (crowd_pairs.rs).
#ifdef GRID_CROWD_PAIR_CARD
    let shape = pbr.material.base_color.a;
#else
    let shape = alpha_discard(pbr.material, pbr.material.base_color).a;
#endif
    return card_output(vec4(vec3(1.0), shape));
#else
    var owner = 0u;
#ifdef VERTEX_UVS_B
    var sun_visibility = in.uv_b.x;
#ifdef GRID_DEBUG_CARD_OWNER_TRANSPORT
    let carrier = u32(round(max(sun_visibility, 0.)));
    owner = carrier >> 1u;
    sun_visibility = f32(carrier & 1u);
#endif
#endif
    var c0 = colours.colour0.rgb;
    var c1 = colours.colour1.rgb;
    var c2 = colours.colour2.rgb;
#ifdef GRID_CROWD_STANDING_APPEARANCE
    let palette = i32((standing_tag >> 10u) & 4095u);
#else
#ifdef GRID_CROWD_CARD_PALETTE
    let palette = i32(card_tag >> 8u);
#endif
#endif
#ifdef GRID_CROWD_PALETTES
    if palette != 0 {
#ifdef BINDLESS
        c0 = textureLoad(bindless_textures_2d[slots.palettes], vec2i(0, palette), 0).rgb;
        c1 = textureLoad(bindless_textures_2d[slots.palettes], vec2i(1, palette), 0).rgb;
        c2 = textureLoad(bindless_textures_2d[slots.palettes], vec2i(2, palette), 0).rgb;
#else
        c0 = textureLoad(standing_palettes, vec2i(0, palette), 0).rgb;
        c1 = textureLoad(standing_palettes, vec2i(1, palette), 0).rgb;
        c2 = textureLoad(standing_palettes, vec2i(2, palette), 0).rgb;
#endif
    }
#endif
#ifdef BINDLESS
    let mask=textureSample(bindless_textures_2d[slots.map],bindless_samplers_filtering[slots.map_sampler],surface_in.uv).rgb;
#else
    let mask=textureSample(tint_map,tint_sampler,surface_in.uv).rgb;
#endif
    let rest=clamp(1.0-mask.r-mask.g-mask.b,0.0,1.0);
    let tint=clamp(c0*mask.r+c1*mask.g+c2*mask.b+vec3<f32>(rest),vec3<f32>(0.0),vec3<f32>(1.0));
#ifdef GRID_CROWD_STANDING_COVERAGE
    if billboard_light.back.w > 0.5 {
        let base = alpha_discard(pbr.material, pbr.material.base_color);
        // Above the head and the raised arms, so nobody shades themselves.
        let body = mesh[in.instance_index].world_from_local;
        let visibility = crowd_sun_visibility(f32((standing_tag >> 22u) & 1u), billboard_light,
            vec3(body[0].w, body[1].w + 2.3, body[2].w));
        let night = crowd_night(in.position.xy, pbr.world_position, normalize(in.world_normal), visibility);
        let sun_dot = dot(in.world_normal, billboard_light.direction.xyz);
        let sun_weight = saturate(sun_dot) * mix(1.0, night.a, billboard_light.sun.w);
        let illumination = billboard_light.sun.rgb * sun_weight
            + billboard_light.back.rgb * (0.5 * (1.0 - sun_dot))
            + billboard_light.ambient.rgb + night.rgb;
        // Native fog is interpolated from the vertices. Use the same
        // distance law at the fragment until the mesh carries that varying.
        let range = distance(pbr.world_position.xyz, view.world_position);
        let haze = saturate((range - 30.0) / max(billboard_light.ambient.w, 0.001))
            * billboard_light.direction.w;
        let display = mix(base.rgb * tint * illumination, billboard_light.fog.rgb, haze);
        let code = round(saturate(display) * 1023.0) / 1023.0;
        return owner_output(vec4f(display_to_linear(code), 0.0), 0u);
    }
#endif
#ifdef VERTEX_UVS_B
    if billboard_light.back.w > 0.5 {
#ifdef GRID_CROWD_PAIR_CARD
        // The 2× raster owns coverage from the original atlas/fade alpha.
        // Its centre fallback must not discard the one-lane range.
        let base = pbr.material.base_color;
#else
        let base = alpha_discard(pbr.material, pbr.material.base_color);
#endif
        let horizontal = pbr.N.xz / max(length(pbr.N.xz), 0.0001);
        let sun_dot = dot(horizontal, billboard_light.direction.xz);
        // A card stores no foot point: one metre above each fragment is over
        // the shoulders for the legs and above the head for the rest.
        let visibility = crowd_sun_visibility(sun_visibility, billboard_light,
            pbr.world_position.xyz + vec3(0.0, 1.0, 0.0));
        let sun_weight = saturate(sun_dot) * mix(1.0, visibility, billboard_light.sun.w);
        let illumination = billboard_light.sun.rgb * sun_weight
            + billboard_light.back.rgb * (0.5 * (1.0 - sun_dot))
            + billboard_light.ambient.rgb;
        let range = distance(pbr.world_position.xyz, view.world_position);
        let haze = saturate((range - 30.0) / max(billboard_light.ambient.w, 0.001))
            * billboard_light.direction.w;
        let display = mix(base.rgb * tint * illumination, billboard_light.fog.rgb, haze);
        return owner_output(vec4(display_to_linear(display), base.a), owner);
    }
#endif
    pbr.material.base_color=vec4<f32>(pbr.material.base_color.rgb*tint,pbr.material.base_color.a);
    pbr.material.base_color=alpha_discard(pbr.material,pbr.material.base_color);
    var out:FragmentOutput;out.color=apply_pbr_lighting(pbr);
    return owner_output(main_pass_post_lighting_processing(pbr,out.color), owner);
#endif
}
