// The original's front-end materials fe3d_generic, fe3d_genericGD,
// fe3d_genericGPD, fe3d_genericGMPD, fe3d_genericI, fe3d_genericIGMD and fe3d_ramp, ported from the original vertex and fragment
// programs of shaderpack.pssg (docs/RACE_HUD.md §6.7). The arithmetic runs
// on raw (gamma-space) texture values as the original's does; the result is
// converted for the sRGB target at the end.
#import bevy_pbr::{
    mesh_functions,
    mesh_view_bindings::{view, lights},
    mesh_view_types::DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT,
    shadows::fetch_directional_shadow,
    view_transformations::position_world_to_clip,
}
#import grid::display_blend::{display_blend, display_layer}

struct Material {
    // DiffuseColour, Alpha
    colour: vec4<f32>,
    // GlowAmount, family (0 generic, 1 GD, 2 GPD, 3 I, 4 GMPD, 5 ramp, 6 IGMD, 7 IGM, 8 IGD, 9 particle), Emmisive, SpecularLevel
    a: vec4<f32>,
    // FresnelMin, FresnelMax, FresnelPower, SpecularPow
    b: vec4<f32>,
    // DirtScale, DirtBlend, DirtGlowBlend, PatternScale
    c: vec4<f32>,
    // PatternBlend
    d: vec4<f32>,
    ramp_colour_alpha: vec4<f32>,
    ramp_limits: vec4<f32>,
}

struct Constants {
    ref_min_gamma: vec4<f32>,
    ref_max_scale: vec4<f32>,
    ambient: vec4<f32>,
    d1dirds: vec4<f32>,
    d1colss: vec4<f32>,
    d2dirds: vec4<f32>,
    d2colss: vec4<f32>,
    d3dir: vec4<f32>,
    d3col: vec4<f32>,
    glowdirtpattern: vec4<f32>,
    // The race's colour balance for letters over its finished picture:
    // contrast, brightness, colour, exposure (0: none); tint.
    grade: vec4<f32>,
    grade_tint: vec4<f32>,
    // x: 1 for a reflection cube with linear light, 0 for one with raw
    // (gamma-space) texels. y: 1 for menu letters and the boards in a
    // race, which see only the corner of the dirt and pattern maps, -1 for
    // letters in the race's scene: their mesh brings each letter's own place
    // on it, and the scene's shadows fall on them. z: how many of the game's units one unit of the drawn
    // world is, for the scale of dirt and pattern (0: one). w: 1 to
    // blend on display values, as the original does, 2 to do so for each
    // colour by itself where the device can (PER_COLOUR).
    letters: vec4<f32>,
    // How the race camera is turned (a quaternion), for the reflection.
    turn: vec4<f32>,
    // The spotlight (fe_spot.wgsl); zero: none.
    spot_place: vec4<f32>,
    spot_toward: vec4<f32>,
    spot_light: vec4<f32>,
}

fn turned(q: vec4<f32>, v: vec3<f32>) -> vec3<f32> {
    return v + 2.0 * cross(q.xyz, cross(q.xyz, v) + q.w * v);
}

@group(#{MATERIAL_BIND_GROUP}) @binding(0) var reflection: texture_cube<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(1) var reflection_sampler: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(2) var dirt: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(3) var dirt_sampler: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(4) var pattern: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(5) var pattern_sampler: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(6) var<uniform> m: Material;
@group(#{MATERIAL_BIND_GROUP}) @binding(7) var<uniform> k: Constants;
@group(#{MATERIAL_BIND_GROUP}) @binding(8) var diffuse: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(9) var diffuse_sampler: sampler;
// The maps of a spotlight's shadows (fe_shadow.rs), or one white texel.
@group(#{MATERIAL_BIND_GROUP}) @binding(10) var shadow: texture_2d<f32>;

struct Vertex {
    @builtin(instance_index) instance_index: u32,
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) bounds: vec3<f32>,
    @location(3) uv: vec2<f32>,
}

struct Out {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    // The instance rows times the normal (not inverse-transposed).
    @location(1) normal: vec3<f32>,
    // The object-space normal: picks the triplanar plane.
    @location(2) object_normal: vec3<f32>,
    // The local position scaled by the instance rows' lengths.
    @location(3) scaled: vec3<f32>,
    // GD/GPD: bounds-relative position; GMPD: TEXCOORD1; ramp: COLOR.r in x.
    @location(4) bounds: vec3<f32>,
    @location(5) uv: vec2<f32>,
}

// Where a vertex lies on the dirt map, before the scale of its node. Most
// meshes count from their own place. The original's letters all show one point
// of the map, its corner [M]: docs/PAUSE_MENU.md section 3. Letters in the
// race's scene count from their own corners, which their mesh brings in the
// place of texture coordinates. A negative `letters.z` brushes the metal: only
// the place along the piece counts, that many times over (`career_tree.rs`).
fn dirt_place(letters: vec4<f32>, position: vec3<f32>, uv: vec2<f32>) -> vec3<f32> {
    let own = select(position, vec3(uv, position.z), letters.y < 0.0);
    if letters.z < 0.0 {
        return vec3(-letters.z * own.x, 0.0, 0.0);
    }
    let place = own * select(1.0, letters.z, letters.z > 0.0);
    return select(place, vec3(0.0), letters.y > 0.0);
}

@vertex
fn vertex(v: Vertex) -> Out {
    let model = mesh_functions::get_world_from_local(v.instance_index);
    let world = mesh_functions::mesh_position_local_to_world(model, vec4(v.position, 1.0));
    let linear = mat3x3<f32>(model[0].xyz, model[1].xyz, model[2].xyz);
    // Row i of the column-vector matrix is instance stream i.
    let rows = vec3(
        length(vec3(model[0].x, model[1].x, model[2].x)),
        length(vec3(model[0].y, model[1].y, model[2].y)),
        length(vec3(model[0].z, model[1].z, model[2].z)),
    );
    let scaled = rows * dirt_place(k.letters, v.position, v.uv);
    // Lines that were moved into the picture may reach into the car beside
    // them (scene_letters.rs, `IN_FRONT`): their depth counts as nearer, the
    // picture stays. Depth is reversed.
    var clip = position_world_to_clip(world.xyz);
    if mesh_functions::get_tag(v.instance_index) == 1u {
        clip.z = min(clip.z * 1.6, clip.w);
    }
    return Out(clip, world.xyz, linear * v.normal, v.normal, scaled, v.bounds, v.uv);
}

fn spec(dir: vec3<f32>, r: vec3<f32>) -> f32 {
    return pow(saturate(dot(dir, -r)), m.b.w);
}

// The share of the race's sun that reaches a letter in the race's scene. The
// original's programs read the scene's shadow mask (`TShadowMask`) [D]: a title
// in the shade of a grandstand has no sunlit edges.
fn scene_shadow(i: Out, n: vec3<f32>) -> f32 {
    let at = vec4(i.world, 1.0);
    let depth = (view.view_from_world * at).z;
    for (var k = 0u; k < lights.n_directional_lights; k += 1u) {
        if (lights.directional_lights[k].flags & DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT) != 0u {
            return fetch_directional_shadow(k, at, n, depth, i.clip.xy);
        }
    }
    return 1.0;
}

// The colour balance of the race's final merge, as in track_grade.wgsl;
// without its bloom and vignette.
fn graded(c: vec3<f32>) -> vec3<f32> {
    if k.grade.w <= 0.0 {
        return c;
    }
    let luma = vec3(0.2125, 0.7154, 0.0721);
    let scene = c * k.grade.w;
    let tinted = mix(vec3(dot(scene, luma)), scene, k.grade.z) * k.grade_tint.rgb;
    return saturate(tinted * k.grade.x + k.grade.y);
}

fn linear_to_srgb(c: vec3<f32>) -> vec3<f32> {
    let c1 = max(c, vec3(0.0));
    return select(1.055 * pow(c1, vec3(1.0 / 2.4)) - 0.055, c1 * 12.92, c1 <= vec3(0.0031308));
}

fn srgb_to_linear(c: vec3<f32>) -> vec3<f32> {
    let c1 = saturate(c);
    return select(pow((c1 + 0.055) / 1.055, vec3(2.4)), c1 / 12.92, c1 <= vec3(0.04045));
}

struct Painted {
#ifdef PER_COLOUR
    @location(0) @blend_src(0) light: vec4<f32>,
    @location(0) @blend_src(1) kept: vec4<f32>,
#else
    @location(0) colour: vec4<f32>,
#endif
}

// The display value behind an added light: the lit wall of the loading world.
const BEHIND: f32 = 0.35;

@fragment
fn fragment(i: Out) -> Painted {
    let shaded = shade(i);
    // Clear parts of a picture must not hide what is drawn behind them later.
    if shaded.a < 0.002 {
        discard;
    }
#ifdef PER_COLOUR
    let layer = display_layer(linear_to_srgb(shaded.rgb), shaded.a, 0.1);
    return Painted(vec4(layer.light, shaded.a), vec4(layer.kept, 1.0 - shaded.a));
#else
    if u32(m.a.y + 0.5) == 9u {
        // The original adds display values. Over a picture of BEHIND this is
        // the same light; elsewhere it is close.
        let behind = vec3(BEHIND);
        let light = srgb_to_linear(min(behind + linear_to_srgb(shaded.rgb) * shaded.a, vec3(1.0))) - srgb_to_linear(behind);
        return Painted(vec4(light, 0.0));
    }
    if k.letters.w > 0.0 && shaded.a < 1.0 {
        let blend = display_blend(linear_to_srgb(shaded.rgb), shaded.a, 0.1);
        return Painted(vec4(blend.rgb / max(blend.a, 1e-4), blend.a));
    }
    return Painted(shaded);
#endif
}

fn shade(i: Out) -> vec4<f32> {
    let family = u32(m.a.y + 0.5);
    let n = normalize(i.normal);
    let v = normalize(view.world_position - i.world);
    let nv = dot(v, n);
    let fresnel_term = saturate(pow(max(1.0 - nv, 0.0), m.b.z));
    // The original keeps the reflected view direction negated.
    let r = v - 2.0 * nv * n;
    let mirrored = turned(k.turn, r);
    var env = textureSample(reflection, reflection_sampler, vec3(mirrored.x, -mirrored.y, mirrored.z)).rgb;
    if k.letters.x > 0.0 {
        // The original's map holds the light divided by its peak where that
        // passes 1. The cars and the water multiply it back, these programs
        // do not [D].
        env = linear_to_srgb(env);
        env = env / max(1.0, max(env.r, max(env.g, env.b)));
    }
    let refl = pow(max(env, vec3(1e-6)), vec3(k.ref_min_gamma.w)) * k.ref_max_scale.w;
    let f = saturate(m.b.x + fresnel_term * (m.b.y - m.b.x));
    var specular = refl * f
        + spec(k.d1dirds.xyz, r) * k.d1colss.rgb * m.a.w * k.d1colss.w
        + spec(k.d2dirds.xyz, r) * k.d2colss.rgb * m.a.w * k.d2colss.w
        + spec(k.d3dir.xyz, r) * k.d3col.rgb * m.a.w * k.d1colss.w;
    // The shadow mask: the scene's for letters in the race's, the spotlight's in
    // a world that has one, else 1.
    var mask = front_end_mask(shadow, i.world, view.world_position, k.spot_place, k.spot_toward, k.spot_light);
    if k.letters.y < 0.0 {
        mask = scene_shadow(i, n);
    }
    var lit = k.ambient.rgb
        + saturate(dot(k.d1dirds.xyz, n)) * k.d1colss.rgb * k.d1dirds.w
        + saturate(dot(k.d2dirds.xyz, n)) * k.d2colss.rgb * k.d2dirds.w
        + mask * saturate(dot(k.d3dir.xyz, n)) * k.d3col.rgb * 6.0
        + mask * front_end_spot(i.world, n, k.spot_place, k.spot_toward, k.spot_light);
    lit = lit + m.a.z * (1.0 - lit);
    let colour = m.colour;
    if family == 0u {
        return vec4(srgb_to_linear(colour.rgb * lit + specular), saturate(colour.a));
    }
    if family == 3u || family == 9u {
        let t = textureSample(diffuse, diffuse_sampler, i.uv) * colour;
        return vec4(srgb_to_linear(t.rgb * lit + specular), saturate(t.a));
    }
    if family == 5u {
        // The original fades toward the ramp colour outside the saved interval.
        let outside = max(m.ramp_limits.x - i.bounds.x, i.bounds.x - m.ramp_limits.y);
        let ramp = saturate(outside / m.ramp_limits.z);
        let alpha = saturate(mix(colour.a, colour.a * m.ramp_colour_alpha.a, ramp));
        if alpha <= 0.01 {
            discard;
        }
        let rgb = mix(colour.rgb, m.ramp_colour_alpha.rgb, ramp) * lit + specular;
        return vec4(srgb_to_linear(rgb), alpha);
    }
    // Triplanar dirt (and pattern) coordinates from the dominant object
    // normal axis: x → (z, y), z → (y, x), else (x, z).
    let a = abs(i.object_normal);
    let s = sign(vec4(a.x - a.y, a.x - a.z, a.z - a.x, a.z - a.y));
    let pick = saturate(vec2(s.y + s.x, s.w + s.z));
    let c = i.scaled;
    var uv = mix(vec2(c.x, c.z), vec2(c.z, c.y), pick.x);
    uv = mix(uv, vec2(c.y, c.x), pick.y);
    let gdp = k.glowdirtpattern;
    let d = textureSample(dirt, dirt_sampler, uv / m.c.x);
    let dirt_amount = d.a * gdp.y;
    var pattern_spec = 1.0;
    var tint = vec3(1.0);
    if family == 2u || family == 4u {
        let p = textureSample(pattern, pattern_sampler, uv / m.c.w);
        pattern_spec = gdp.z * (p.a - 1.0) + 1.0;
        tint = mix(vec3(1.0), p.rgb, gdp.z * m.d.x);
    }
    if family >= 7u {
        // A picture that glows by its brightness; `IGD` with dirt over it.
        let t = textureSample(diffuse, diffuse_sampler, i.uv) * colour;
        let grime = select(0.0, d.a, family == 8u);
        let shown = mix(t.rgb, d.rgb, grime * m.c.y) * lit + specular;
        let far = 1.0 - saturate(dot(i.bounds, i.bounds) * 0.33);
        let shine = far * colour.rgb * (t.r + t.g + t.b) * (1.0 - grime * m.c.z) * gdp.x + specular * 0.25;
        return vec4(srgb_to_linear(graded(saturate(mix(shown, shine, m.a.x)))), saturate(t.a));
    }
    specular = specular * pattern_spec * (1.0 - dirt_amount * m.c.y);
    var alpha = colour.a;
    // IGMD: the picture tints the colour, and the glow is as strong as the
    // tinted colour's three parts together [D].
    var glowing = 1.0;
    if family == 6u {
        let picture = textureSample(diffuse, diffuse_sampler, i.uv);
        tint = picture.rgb;
        alpha *= picture.a;
        glowing = dot(tint * colour.rgb, vec3(1.0));
    }
    let base = mix(tint * colour.rgb, d.rgb, dirt_amount * m.c.y);
    let result = base * lit + specular;
    // Glow: the colour falling off from the node's bounds centre (GMPD: along
    // the per-vertex TEXCOORD1 vector).
    let g = 1.0 - saturate(dot(i.bounds, i.bounds) * 0.33);
    let glow = g * glowing * colour.rgb * (1.0 - dirt_amount * m.c.z) * gdp.x + specular * 0.25;
    // The original's programs end in `mad_sat`: cut at 1 before the merge [D].
    let rgb = saturate(mix(result, glow, m.a.x));
    return vec4(srgb_to_linear(graded(rgb)), saturate(alpha));
}
