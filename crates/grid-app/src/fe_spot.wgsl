
// The spotlight of the original's `feir3d_*` front-end programs
// (`*.cg.fp_reflection` in shaderpack.pssg [D]) and the shadows it casts,
// appended to fe3d.wgsl, fe_world.wgsl and fe_shadow.wgsl. `place`: where it stands, and its full cone in degrees;
// `toward`: from the lit place back to it (unit), and its reach; `light`:
// colour and intensity, squared with the distance's share.
//
// The original draws these worlds at a hundredth of their size, in metres, but
// takes the spotlight's place and reach in the file's own units [O: a
// recording's constants]. So the lamp stands far away, and its light comes
// evenly from one side, and the sky, past its reach, has none.
const SPOT_PLACES: f32 = 0.01;

fn front_end_spot(world: vec3<f32>, n: vec3<f32>, place: vec4<f32>, toward: vec4<f32>, light: vec4<f32>) -> vec3<f32> {
    if light.w <= 0.0 || toward.w <= 0.0 {
        return vec3(0.0);
    }
    let offset = world * SPOT_PLACES - place.xyz;
    let distance = length(offset);
    let ray = offset / max(distance, 1e-6);
    let edge = cos(radians(0.5 * place.w));
    let cone = saturate((saturate(dot(ray, -toward.xyz)) - edge) / max(1.0 - edge, 1e-6));
    let reach = saturate(1.0 - distance / toward.w) * light.w;
    return light.rgb * saturate(dot(n, -ray)) * cone * reach * reach;
}

// The shadow mask (`TShadowMask`) that these programs read, as the original's
// shadow system fills it in the loading world (its mode 3) [O, D:
// docs/FRONT_END_FLOW.md section 2]: the spotlight as a parallel light, one map
// up to 2.5 m from the eye and one up to 18 m, samples on a disc, and a fade
// with the square of the distance. The world is drawn in centimetres.

// Half the side of each map: near, far. The maps lie around the spotlight's
// axis and do not move; they hold every place within reach of the pages' eyes.
const SHADOW_HALF: vec2<f32> = vec2(550.0, 2000.0);
// How far a face is set back from the light: always, and by its slope [D].
const SHADOW_OFFSET: f32 = 1.0;
const SHADOW_SLOPE_OFFSET: vec2<f32> = vec2(0.5, 5.0);
// The disc of the samples, and how much nearer to the light a map has to be to
// shade a place. The original takes four points, turned from pixel to pixel, and
// smooths the mask; these need neither. Near, its own figures leave the ground
// 0.81 of the light, as its recorded mask has. Its far mask has no such loss: there
// the disc is as wide as its points on average, and the margin the least without.
const SHADOW_DISC: vec2<f32> = vec2(10.0, 11.8);
const SHADOW_MARGIN: vec2<f32> = vec2(6.0, 12.0);
const SHADOW_SAMPLES: u32 = 16u;
// The depth of both maps: from this far before the spotlight, this long.
const SHADOW_BEFORE: f32 = 5000.0;
const SHADOW_DEPTH: f32 = 8000.0;
const SHADOW_STEPS: f32 = 1024.0;

// The value of the near map (0) or the far one (1).
fn of_map(both: vec2<f32>, map: u32) -> f32 {
    return select(both.x, both.y, map == 1u);
}

// Where a place lies in a map: across it from -1 to 1, and its depth 0 to 1.
fn shadow_place(world: vec3<f32>, place: vec3<f32>, toward: vec3<f32>, map: u32) -> vec3<f32> {
    let right = normalize(cross(vec3(0.0, 1.0, 0.0), toward));
    let up = cross(toward, right);
    let offset = world - place;
    let across = vec2(dot(offset, right), dot(offset, up)) / of_map(SHADOW_HALF, map);
    return vec3(across, (SHADOW_BEFORE - dot(offset, toward)) / SHADOW_DEPTH);
}

// The share of the light that reaches a place, by one map.
fn shadow_lit(maps: texture_2d<f32>, world: vec3<f32>, place: vec3<f32>, toward: vec3<f32>, map: u32) -> f32 {
    let at = shadow_place(world, place, toward, map);
    if max(abs(at.x), abs(at.y)) >= 1.0 {
        return 1.0;
    }
    let side = f32(textureDimensions(maps).y);
    let middle = (vec2(at.x, -at.y) * 0.5 + 0.5) * side;
    let disc = of_map(SHADOW_DISC, map) / of_map(SHADOW_HALF, map) * 0.5 * side;
    let depth = at.z - of_map(SHADOW_MARGIN, map) / SHADOW_DEPTH;
    var lit = 0.0;
    for (var i = 0u; i < SHADOW_SAMPLES; i += 1u) {
        let turn = f32(i) * 2.399963;
        let point = middle + disc * sqrt((f32(i) + 0.5) / f32(SHADOW_SAMPLES)) * vec2(cos(turn), sin(turn));
        let texel = vec2<i32>(clamp(point, vec2(0.0), vec2(side - 1.0))) + vec2(i32(map) * i32(side), 0);
        let seen = textureLoad(maps, texel, 0);
        lit += select(0.0, 1.0, depth <= seen.r + seen.g / SHADOW_STEPS);
    }
    return lit / f32(SHADOW_SAMPLES);
}

// The mask of a place. A world without a spotlight has none.
fn front_end_mask(maps: texture_2d<f32>, world: vec3<f32>, eye: vec3<f32>, place: vec4<f32>, toward: vec4<f32>, light: vec4<f32>) -> f32 {
    if light.w <= 0.0 {
        return 1.0;
    }
    let away = distance(eye, world);
    if textureDimensions(maps).y < 2u {
        return shadow_stand_in(away);
    }
    // In metres, squared, as the original's constants.
    let square = away * away * 1e-4;
    if square > 324.0 {
        return 1.0;
    }
    var mask = 1.0;
    if square > 5.5422 {
        let far = shadow_lit(maps, world, place.xyz, toward.xyz, 1u);
        mask = mix(far, 1.0, saturate(square * 0.003139815 - 0.01730013));
    }
    if square < 6.25 {
        let near = shadow_lit(maps, world, place.xyz, toward.xyz, 0u);
        mask = mix(near, mask, saturate(square * 1.413508 - 7.834423));
    }
    return mask;
}

// Without the maps (the phone, or the player's shadows off): no shadow is
// seen, but the ground within reach of the near map keeps the share that its
// own roughness takes there, 0.82 [O: the recording's mask].
fn shadow_stand_in(away: f32) -> f32 {
    return mix(0.82, 1.0, saturate(away * away * 1.413508e-4 - 7.834423));
}
