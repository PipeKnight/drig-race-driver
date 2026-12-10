// The translated origin supplies the unsynchronised phase, even in a batch.
struct LaserControls {
    scroll: vec4f,
    synchronise: f32,
}

@group(#{MATERIAL_BIND_GROUP}) @binding(100) var<uniform> laser: LaserControls;

fn laser_uv_offset(origin: vec2f, timer: f32) -> vec2f {
    let t = timer + select(origin.x * origin.y, 0.0, laser.synchronise > 0.5);
    let speed = max(laser.scroll.xy, vec2f(0.001));
    let frames = abs(laser.scroll.z);
    let scale = 1.0 / frames;
    let bounce = laser.scroll.z < 0.0;
    if bounce && frames == 1.0 {
        return vec2f(0.0); // A single bounce frame has no neighbour.
    }
    let pause = laser.scroll.w;
    let slots = frames - select(0.0, 1.0, bounce);
    let pause_enabled = pause > 0.0;
    let span = select(1.0, 1.0 - scale, bounce && pause_enabled);
    let period = vec2f(slots * pause) + vec2f(span) / speed;
    let cycle = fract(vec2f(t) / period) * period;
    var offset = saturate(cycle * speed);
    if pause_enabled {
        let slot_length = period / slots;
        let frame = clamp(floor(cycle / slot_length), vec2f(0.0), vec2f(slots - 1.0));
        let end = (frame + 1.0) * slot_length;
        let move_time = vec2f(scale) / speed;
        let fraction = saturate((cycle - (end - move_time)) / move_time);
        let eased = fraction * fraction * (3.0 - 2.0 * fraction);
        offset = (frame + eased) * scale;
    }
    if bounce {
        offset *= select(1.0 - scale, 1.0, pause_enabled);
        let returning = fract(vec2f(t) / (period * 2.0)) > vec2f(0.5);
        offset = select(offset, (1.0 - scale) - offset, returning);
    }
    return select(vec2f(0.0), offset, laser.scroll.xy > vec2f(0.0001));
}
