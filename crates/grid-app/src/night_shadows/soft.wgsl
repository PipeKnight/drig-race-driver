// How much of a night lamp's light passes the cars (night_shadows.rs), for
// every receiver. GRID_ATLAS and GRID_SOFT are the two textures: the nearest
// distance along the lamp's axis, and from it, with mips, per texel how much
// a car covers, 1 / distance and its square.
fn grid_shadow_around(place: vec2<f32>, tile: u32, lod: f32, soft: i32) -> vec3<f32> {
    // Stay half a texel of the coarser level inside the tile.
    let inset = 0.5 * exp2(ceil(lod)) / f32(GRID_SHADOW_SOFT_TILE);
    let corner = vec2<f32>(f32(tile % GRID_SHADOW_ROW), f32(tile / GRID_SHADOW_ROW));
    let uv = (corner + clamp(place, vec2(inset), vec2(1.0 - inset))) / f32(GRID_SHADOW_ROW);
    return textureSampleLevel(GRID_SOFT, GRID_SAMPLER, uv, lod).xyz;
}

// The covered part in front of a surface at 1 / distance `far`: x, and the
// mean 1 / distance of what is in front: y. The rest of the covered part is
// taken for the surface's own car.
fn grid_shadow_front(around: vec3<f32>, far: f32) -> vec2<f32> {
    let mean = around.y / max(around.x, 1e-4);
    let over = mean - far;
    if around.x <= 0.002 || over <= 1e-5 {
        return vec2<f32>(0.0, far);
    }
    let spread = max(around.z / around.x - mean * mean, 0.0);
    let front = over * over / (spread + over * over);
    // Two cars behind one another spread as well; both are in front.
    return vec2<f32>(around.x * saturate(front / 0.75), far + min(over / front, over + 3.0 * sqrt(spread)));
}

// `q`: the surface in lamp space; `gap`: how much nearer a car has to be (m);
// `size`: the lamp's width (m).
fn grid_shadow_lit(tile: u32, crop: vec4<f32>, q: vec3<f32>, gap: f32, size: f32, atlas: i32, soft: i32) -> f32 {
    if q.z <= GRID_SHADOW_NEAR {
        return 1.0;
    }
    let at = (q.xy / q.z - crop.xy) / crop.zw;
    if any(abs(at) >= vec2(1.0)) {
        return 1.0;
    }
    let place = at * 0.5 + 0.5;
    let far = 1.0 / q.z;
    let around = grid_shadow_around(place, tile, GRID_SHADOW_SEARCH, soft);
    if around.x <= 0.002 {
        return 1.0;
    }
    // The half shadow's radius where the surface is, in texels of the soft
    // atlas: the lamp's width seen past the car's edge.
    let front = grid_shadow_front(around, far);
    let radius = 0.25 * size * (front.y - far) / crop.zw * f32(GRID_SHADOW_SOFT_TILE);
    let wide = sqrt(radius.x * radius.y);
    let share = smoothstep(1.0, 2.0, wide);
    var lit = 0.0;
    if share < 1.0 {
        let spot = place * f32(GRID_SHADOW_TILE) - 0.5;
        let base = vec2<i32>(floor(spot));
        let part = spot - floor(spot);
        let origin = vec2<i32>(i32(tile % GRID_SHADOW_ROW), i32(tile / GRID_SHADOW_ROW)) * GRID_SHADOW_TILE;
        var sum = 0.0;
        for (var y = 0; y < 4; y = y + 1) {
            let wy = select(select(1.0, 1.0 - part.y, y == 0), part.y, y == 3);
            for (var x = 0; x < 4; x = x + 1) {
                let wx = select(select(1.0, 1.0 - part.x, x == 0), part.x, x == 3);
                let texel = origin + clamp(base + vec2(x, y) - 1, vec2<i32>(0), vec2<i32>(GRID_SHADOW_TILE - 1));
                sum += wx * wy * select(0.0, 1.0, textureLoad(GRID_ATLAS, texel, 0).r > q.z - gap);
            }
        }
        lit = (1.0 - share) * sum / 9.0;
    }
    if share > 0.0 {
        // Four reads a third of the radius out, from a level whose texel is
        // two thirds of it, spread like a round lamp's half shadow.
        let lod = clamp(log2(0.71 * wide), 0.0, GRID_SHADOW_SEARCH);
        let out = 0.35 * radius / f32(GRID_SHADOW_SOFT_TILE);
        var mean = grid_shadow_around(place + out, tile, lod, soft);
        mean += grid_shadow_around(place - out, tile, lod, soft);
        mean += grid_shadow_around(place + vec2(out.x, -out.y), tile, lod, soft);
        mean += grid_shadow_around(place + vec2(-out.x, out.y), tile, lod, soft);
        var dark = grid_shadow_front(0.25 * mean, far).x;
        // Nothing within the gap counts; a shadow wider than the widest level
        // goes out.
        let least = 1.0 / max(q.z - gap, GRID_SHADOW_NEAR);
        dark *= smoothstep(least, least + 0.2 * (least - far), front.y);
        let widest = exp2(GRID_SHADOW_SEARCH) / 0.71;
        dark *= saturate(widest * widest / (wide * wide));
        lit += share * (1.0 - dark);
    }
    return lit;
}
