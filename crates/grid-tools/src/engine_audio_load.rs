//! The load inputs of 451770 (docs/AUDIO_RESEARCH.md §23) on the engine
//! controller's bytes: 4148A0 (the applied throttle, its change per frame and
//! the lift-off RPM burble), 414970 (the rev limiter), 422CA0 (the load
//! crossfade) and the end of 414C70 (the displayed RPM). 422A40
//! (`engine_audio_control::update`) plays the burble and the limiter's RPM
//! cut; the backfire 451260 (`mech_audio::Backfire`) reads the change and the
//! limiter flag.

fn f(c: &[u8], at: usize) -> f32 {
    f32::from_le_bytes(c[at..at + 4].try_into().unwrap())
}
fn put(c: &mut [u8], at: usize, value: f32) {
    c[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

/// 4148A0 with the applied throttle (vehicle +0xE1C, 9961D0(1)): +0xB0 the
/// throttle, +0x304 its change since the last frame (+0x308), +0x24 a
/// smoothed throttle. Lifting below 0.1 from a smoothed throttle above 0.55
/// raises the burble level +0x28 to +0x6C · clamp((smoothed − 0.55) / 0.35)
/// · 0.1 (+0x6C is 1.0 from the reset 422470) and restarts the smoothing.
pub fn throttle(c: &mut [u8], applied: f32, dt: f32) {
    put(c, 0xb0, applied);
    put(c, 0x304, applied - f(c, 0x308));
    put(c, 0x308, applied);
    let smoothed = (1. - dt) * f(c, 0x24) + applied * dt;
    put(c, 0x24, smoothed);
    if smoothed > 0.55 && applied < 0.1 {
        let t = ((smoothed - 0.55) * 2.857_143_2).clamp(0., 1.);
        let level = f(c, 0x6c) * t * 0.1;
        if f(c, 0x28) < level {
            put(c, 0x28, level);
        }
        put(c, 0x24, applied);
    }
}

/// 414970, the rev limiter: at +0x38 ≥ 0.99 in gears up to fourth, +0xD0 is
/// set and +0x64 toggles every second frame; while it is set the RPM cut +0xB4
/// (subtracted from the mapped RPM in 422A40) grows by 0.05 a frame, capped
/// at 0.63, and it is 0 otherwise. +0x324 times the exhaust-flame word
/// (vehicle +0x21DC, `exhaust_flame::Trigger`).
pub fn limiter(c: &mut [u8], gear: u32, dt: f32) {
    put(c, 0x324, dt + f(c, 0x324));
    if f(c, 0x38) < 0.99 || gear >= 5 {
        c[0x64] = 0;
        c[0xd0] = 0;
        put(c, 0xb4, 0.);
        return;
    }
    c[0xd0] = 1;
    if f(c, 0xb4) > 0.63 {
        put(c, 0xb4, 0.63);
    }
    let count = u32::from_le_bytes(c[0xd4..0xd8].try_into().unwrap()) + 1;
    c[0xd4..0xd8].copy_from_slice(&count.to_le_bytes());
    if count > 1 {
        c[0xd4..0xd8].fill(0);
        c[0x64] = u8::from(c[0x64] == 0);
        if c[0x64] != 0 {
            put(c, 0x324, 0.);
        }
    }
    let cut = if c[0x64] != 0 { f(c, 0xb4) + 0.05 } else { 0. };
    put(c, 0xb4, cut);
}

/// 422CA0 after the blip (`engine_audio_shift::Shift::blip`): the load
/// crossfade +0xCC and the overrun lift +0x330.
///
/// The crossfade eases to full load above an applied throttle of 0.12. Off
/// the throttle, or while the limiter cuts, a rising engine (+0x3C < 0) still
/// counts as load. +0x330 sinks to -6 while the engine pulls and recovers by
/// 0.01 a frame off load: 42DE60 subtracts it from the off-load layer, which
/// is therefore up to 6 dB louder just after a lift.
pub fn load(c: &mut [u8], applied: f32, gear: u32) {
    put(c, 0x48, f(c, 0x48).clamp(0., 1.));
    let falling = f(c, 0x3c);
    let mut target = if applied > 0.12 { 1. } else { applied };
    if gear == 0 {
        target = -(falling + 0.04) * 12.5;
    }
    let cut = c[0x64] != 0;
    if cut {
        target = 0.;
    }
    if (cut || target < 0.1) && falling < 0. {
        target = (-falling * 100.).clamp(-1., 1.);
    }
    let step = target - f(c, 0xcc);
    let load = f(c, 0xcc) + step * if step < 0. { 0.25 } else { 0.5 };
    put(c, 0xcc, load);
    let lift = f(c, 0x330);
    if load > 0.01 {
        if lift > -6. {
            put(c, 0x330, lift - 0.15);
        }
    } else if lift < 0. {
        put(c, 0x330, lift + 0.01);
    }
}

/// The end of 414C70: below 0.6 the audible RPM +0x48 falls at a limited rate
/// (the clutch assistance, vehicle +0x1971 [I: always on here]); +0x20 keeps
/// it, +0x4C is it on the physical scale and +0x3C its fall since the last
/// frame. `idle_ratio` is the engine speed over the idle speed.
pub fn displayed(c: &mut [u8], idle_ratio: f32, dt: f32) {
    let now = f(c, 0x48);
    if now < 0.6 {
        let pull = ((idle_ratio - 1.) * 2.).clamp(0., 1.);
        let shape = if now > 0.5 { (now - 0.5) * 10. + 0.375 } else { (now + 1.) * 0.25 };
        let floor = f(c, 0x20) - dt * (pull * 0.7 + 0.3) * shape * 10.;
        if now < floor {
            put(c, 0x48, floor);
        }
    }
    put(c, 0x20, f(c, 0x48));
    // 422A40's idle remap undone: +0xC0 recorded idle, +0xC4 physical idle.
    let (recorded, physical) = (f(c, 0xc0), f(c, 0xc4));
    let audible = f(c, 0x48) - f(c, 0xbc);
    let shown = if recorded <= audible {
        (audible - recorded) / (1. - recorded) * (1. - physical) + physical
    } else if recorded > 0. {
        audible / recorded * physical
    } else {
        // A bank without a recorded idle; the original would divide by zero.
        0.
    };
    put(c, 0x3c, f(c, 0x4c) - shown);
    put(c, 0x4c, shown);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lift_eases_off_load_and_leaves_the_overrun_louder() {
        let mut c = [0u8; 0x400];
        load(&mut c, 0.13, 3);
        assert_eq!((f(&c, 0xcc), f(&c, 0x330)), (0.5, -0.15));
        for _ in 0..100 {
            load(&mut c, 1., 3);
        }
        assert!((f(&c, 0xcc) - 1.).abs() < 1e-6);
        assert!((-6.15..=-6.).contains(&f(&c, 0x330)), "{}", f(&c, 0x330));
        load(&mut c, 0., 3);
        assert!((f(&c, 0xcc) - 0.75).abs() < 1e-6);
        // 0.75^n falls below 0.01 after 17 frames; then 0.01 dB a frame.
        for _ in 0..16 {
            load(&mut c, 0., 3);
        }
        let low = f(&c, 0x330);
        for _ in 0..100 {
            load(&mut c, 0., 3);
        }
        assert!((f(&c, 0x330) - low - 1.).abs() < 1e-3);
        // A limiter cut is off load; a rising engine is on load without throttle.
        c[0x64] = 1;
        load(&mut c, 1., 3);
        assert!(f(&c, 0xcc) < 1e-6);
        put(&mut c, 0x3c, -0.01);
        load(&mut c, 0., 3);
        assert!((f(&c, 0xcc) - 0.5).abs() < 1e-6);
        // Neutral at a steady speed settles at -0.5, below the off-load end.
        let mut c = [0u8; 0x400];
        for _ in 0..60 {
            load(&mut c, 1., 0);
        }
        assert!((f(&c, 0xcc) + 0.5).abs() < 1e-3);
    }

    #[test]
    fn the_displayed_rpm_falls_at_a_limited_rate_and_undoes_the_idle_remap() {
        let mut c = [0u8; 0x400];
        for (at, value) in [(0xc0, 0.2), (0xc4, 0.3), (0x48, 0.6)] {
            put(&mut c, at, value);
        }
        displayed(&mut c, 2., 0.016);
        assert!((f(&c, 0x4c) - 0.65).abs() < 1e-6 && f(&c, 0x20) == 0.6);
        // 0.016 s at 10 * 0.35 a second (shape (0.4 + 1) / 4): 0.6 to 0.544.
        put(&mut c, 0x48, 0.4);
        displayed(&mut c, 2., 0.016);
        assert!((f(&c, 0x48) - 0.544).abs() < 1e-6, "{}", f(&c, 0x48));
        assert!((f(&c, 0x3c) - 0.049).abs() < 1e-5, "{}", f(&c, 0x3c));
        // Below the recorded idle: proportional.
        put(&mut c, 0x48, 0.1);
        put(&mut c, 0x20, 0.1);
        displayed(&mut c, 1., 0.016);
        assert!((f(&c, 0x4c) - 0.15).abs() < 1e-6);
    }

    #[test]
    fn a_lift_from_full_throttle_starts_the_burble_once() {
        let mut c = [0u8; 0x400];
        put(&mut c, 0x6c, 1.);
        for _ in 0..200 {
            throttle(&mut c, 1., 0.016);
        }
        assert!(f(&c, 0x24) > 0.95 && f(&c, 0x28) == 0. && f(&c, 0x304) == 0.);
        throttle(&mut c, 0., 0.016);
        assert_eq!(f(&c, 0x304), -1.);
        // smoothed 0.984·s + 0: t = (s − 0.55)/0.35 → 1, level 0.1.
        assert_eq!((f(&c, 0x28), f(&c, 0x24)), (0.1, 0.));
        throttle(&mut c, 0., 0.016);
        assert_eq!(f(&c, 0x304), 0.);
    }

    #[test]
    fn the_limiter_cuts_two_frames_in_four_below_fifth_gear() {
        let mut c = [0u8; 0x400];
        put(&mut c, 0x38, 0.995);
        let cuts: Vec<f32> = (0..8)
            .map(|_| {
                limiter(&mut c, 3, 0.016);
                f(&c, 0xb4)
            })
            .collect();
        assert_eq!(c[0xd0], 1);
        assert_eq!(cuts, [0., 0.05, 0.1, 0., 0., 0.05, 0.1, 0.]);
        limiter(&mut c, 5, 0.016);
        assert_eq!((c[0xd0], f(&c, 0xb4)), (0, 0.));
    }
}
