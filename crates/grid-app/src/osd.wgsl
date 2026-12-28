// The original OSD shader families (Osd/dial2.pssg shader groups) as one
// independently authored shader. Each mode repeats the arithmetic read from
// the original's compiled pixel programs [D] (docs/RACE_HUD.md §6.8).
//
// Drawn by the OSD overlay pass (osd_scene.rs `overlay`), not through Bevy's
// mesh pipeline. The vertex stage repeats Bevy 0.19's mesh transforms
// (mesh_functions.wgsl, and the inverse transpose of mesh_preprocess.wgsl)
// before applying the screen-space edge to generated text.
#import bevy_render::maths

struct Params {
    // rgb diffuse colour, alpha scaler
    colour: vec4<f32>,
    // scrollX, scrollY, glowScaler, Ramp
    a: vec4<f32>,
    // mode, Feather, ReflectionScaler, LightScaler
    b: vec4<f32>,
    // ReflectionContrast, ReflectionBrightness, ReflectionDesaturate, blurScaler
    c: vec4<f32>,
}

struct View {
    clip_from_world: mat4x4<f32>,
    world_position: vec3<f32>,
    // 1: `soft` of the reflecting scene materials is the race's live cube
    live: f32,
    // the game camera's axes in the world (right, up, back)
    game_camera: mat3x3<f32>,
}

struct Draw {
    // world_from_local, transposed (Bevy's `Affine3::to_transpose`)
    world_from_local: mat3x4<f32>,
    p: Params,
    edge: vec2<f32>,
    // the player's HUD size and margins (hud_layout.rs): scale about the
    // middle of the screen, then the shift, in clip space
    place: vec4<f32>,
}

@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var<uniform> draw: Draw;
@group(1) @binding(0) var diffuse: texture_2d<f32>;
@group(1) @binding(1) var diffuse_sampler: sampler;
@group(1) @binding(2) var glow: texture_2d<f32>;
@group(1) @binding(3) var glow_sampler: sampler;
@group(1) @binding(4) var soft: texture_cube<f32>;
@group(1) @binding(5) var soft_sampler: sampler;
@group(1) @binding(6) var sharp: texture_cube<f32>;
@group(1) @binding(7) var sharp_sampler: sampler;

struct Vertex {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
}

struct Out {
    @builtin(position) clip: vec4<f32>,
    // centroid: at the rim of a quad the pixel's middle lies outside it and
    // would read the next face of an atlas
    @location(0) @interpolate(perspective, centroid) uv: vec2<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) world: vec3<f32>,
    @location(3) @interpolate(flat) rim: u32,
}

@vertex
fn vertex(v: Vertex, @builtin(instance_index) instance: u32) -> Out {
    let model = maths::affine3_to_square(draw.world_from_local);
    let world = model * vec4(v.position, 1.0);
    var normal = v.normal;
    if any(v.normal != vec3<f32>(0.0)) {
        let l = transpose(maths::inverse_affine3(transpose(draw.world_from_local)));
        normal = normalize(mat3x3<f32>(l[0].xyz, l[1].xyz, l[2].xyz) * v.normal);
    }
    var clip = view.clip_from_world * vec4(world.xyz, 1.0);
    clip = vec4(clip.xy * draw.place.x + draw.place.yz * clip.w, clip.zw);
    // Four silhouettes underneath the face, all in the same sorted draw.
    let rim = draw.edge.x > 0.0 && instance < 4u;
    if rim {
        let corner = vec2(select(-1.0, 1.0, (instance & 1u) != 0u),
                          select(-1.0, 1.0, (instance & 2u) != 0u));
        clip = vec4(clip.xy + corner * draw.edge * clip.w, clip.zw);
    }
    return Out(clip, v.uv, normal, world.xyz, u32(rim));
}

// The original computes on the stored (sRGB) values; its textures are not
// decoded [D: every OSD pixel program of the shaderpack]. Bevy samples them
// decoded, so they are encoded again. The result stays in stored values: the
// scene's image holds them, blends on them as the original's frame does, and
// osd_display.wgsl lays the whole over the picture.
fn stored(c: vec3<f32>) -> vec3<f32> {
    let v = max(c, vec3(0.0));
    return select(1.055 * pow(v, vec3(1.0 / 2.4)) - 0.055, v * 12.92, v <= vec3(0.0031308));
}

// The cubes are addressed with x and z turned round [D].
const CUBE: vec3<f32> = vec3(-1.0, 1.0, -1.0);

// The surroundings with their contrast, brightness and desaturation: the race's
// live environment cube, turned by the game camera [D]. Where the race has
// none, the scene's own cube stands in for it (AUTHORED). `r` is the turned
// eye direction before the model matrix.
fn environment(model: mat4x4<f32>, r: vec3<f32>) -> vec3<f32> {
    let turned = select(r, view.game_camera * r, view.live > 0.5);
    let direction = (model * vec4(turned, 0.0)).xyz * CUBE;
    let seen = min(stored(textureSample(soft, soft_sampler, direction).rgb), vec3(1.0));
    let e = (seen - 0.5) * draw.p.c.x + draw.p.c.y + 0.5;
    return mix(e, vec3((e.x + e.y + e.z) / 3.0), draw.p.c.z);
}

@fragment
fn fragment(i: Out) -> @location(0) vec4<f32> {
    let mode = u32(draw.p.b.x + 0.5);
    let colour = draw.p.colour.rgb;
    let alpha = draw.p.colour.a;
    let n = normalize(i.normal);
    let eye = normalize(view.world_position - i.world);
    // Not the usual reflection: the eye direction is turned about the normal
    // and the model matrix applied once more [D].
    let model = maths::affine3_to_square(draw.world_from_local);
    let turned = n - 2.0 * dot(n, eye) * eye;
    let r = (model * vec4(turned, 0.0)).xyz;
    var rgb = colour;
    var a = alpha;
    switch mode {
        // osd3d_flat_colour, osd3d_flat_colour_text: colour only
        case 1u: {}
        // osd3d_special_image: scrolled atlas plus its glow map
        case 2u: {
            let uv = i.uv + draw.p.a.xy;
            let t = textureSample(diffuse, diffuse_sampler, uv);
            let g = textureSample(glow, glow_sampler, uv);
            rgb = clamp((stored(t.rgb) + stored(g.rgb) * draw.p.a.z) * colour, vec3(0.0), vec3(1.0));
            a = clamp(t.a + g.a * draw.p.a.z, 0.0, 1.0) * alpha;
        }
        // osd3d_maskramp: red is the shape, green the ramp (angle); texels
        // whose ramp is above 1 - Ramp show, with a soft edge of Feather.
        case 3u: {
            let t = stored(textureSample(diffuse, diffuse_sampler, i.uv).rgb);
            let edge = 1.0 - draw.p.a.w;
            let feather = max(draw.p.b.y, 0.0001);
            a = t.r * alpha * smoothstep(edge - feather, edge + feather, t.g);
        }
        // osd3d_needleblur
        case 4u: {
            let t = textureSample(diffuse, diffuse_sampler, i.uv);
            rgb = stored(t.rgb) * colour;
            let blur = max(draw.p.c.w, 0.0001);
            a = (t.a - (1.0 - blur)) / blur * alpha;
        }
        // osd3d_reflect_colour: LightMap along the normal plus the environment
        case 5u: {
            let light = stored(textureSample(sharp, sharp_sampler, n * CUBE).rgb);
            rgb = colour * (light * draw.p.b.w + environment(model, turned) * draw.p.b.z);
        }
        // osd3d_reflect_colour_text(_flat): LightMap along the normal plus Emap
        case 6u: {
            let light = stored(textureSample(sharp, sharp_sampler, n * CUBE).rgb);
            let e = stored(textureSample(soft, soft_sampler, r * CUBE).rgb);
            rgb = colour * (light * draw.p.b.w + e * draw.p.b.z);
        }
        // osd3d_reflect_image: the same on a texture; the light also scales
        // the alpha
        case 7u: {
            let t = textureSample(diffuse, diffuse_sampler, i.uv);
            let light = stored(textureSample(sharp, sharp_sampler, n * CUBE).rgb);
            rgb = stored(t.rgb) * colour * (light * draw.p.b.w + environment(model, turned) * draw.p.b.z);
            a = clamp(t.a * (draw.p.b.w + draw.p.b.z), 0.0, 1.0) * alpha;
        }
        // the small map's line behind its mask texture (race_osd.rs)
        case 9u: {
            a = textureSample(diffuse, diffuse_sampler, i.uv).a * alpha;
        }
        // osd3d_flat_image, and osd2d_font with its glyph atlas
        default: {
            let t = textureSample(diffuse, diffuse_sampler, i.uv);
            rgb = stored(t.rgb) * colour;
            a = t.a * alpha;
        }
    }
    if i.rim != 0u {
        return vec4(0.0, 0.0, 0.0, 0.38 * clamp(a, 0.0, 1.0));
    }
    return vec4(clamp(rgb, vec3(0.0), vec3(1.0)), clamp(a, 0.0, 1.0));
}
