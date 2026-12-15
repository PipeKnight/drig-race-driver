// Provenance: the owner's wheel-testing guide (`virtual_rig.rs` of 14 December 2026), which
// the owner supplied to DRIG on 15 December 2026 for the wheel QA task
// (F1477). Kept verbatim below this header and under the
// repository's licence as the owner's contribution; never change its expected values to get a
// pass. A virtual DirectInput rig: WheelState samples through the shared input layer, no device
// and no motor.

// Include as a Windows-only test module inside grid-app's input.rs.
use super::*;
use crate::force_feedback::windows::WheelState;

fn sample(actions: &mut Actions, state: &WheelState) {
    actions.update(|src| wheel_raw(state, src));
}

fn rig(keys: WheelKeys, axes: &[u8]) -> (Actions, Vec<String>) {
    let (map, missing) = ActionMap::generic_wheel(&keys, |i| axes.contains(&i));
    (Actions::new(map, Pads::Any), missing)
}

fn close(a: f32, expected: f32) {
    assert!(
        (a - expected).abs() <= 2.0 / 65536.0,
        "got {a}, expected {expected}"
    );
}

fn neutral() -> WheelState {
    let mut s = WheelState::default();
    s.axes[0] = Some(0.5);
    s.axes[1] = Some(65535.0 / 65536.0);
    s.axes[5] = s.axes[1];
    s
}

#[test]
fn steering_sweep_and_independent_inverted_pedals() {
    let (mut a, missing) = rig(WheelKeys::default(), &[0, 1, 5]);
    assert!(missing.is_empty());
    let mut s = neutral();
    for x in [32768, 0, 16384, 32768, 49152, 65535, 32768] {
        s.axes[0] = Some(x as f32 / 65536.0);
        sample(&mut a, &s);
        let target = (x - 32768) as f32 / 32768.0;
        close(a.value(Action::SteerLeft), (-target).max(0.0));
        close(a.value(Action::SteerRight), target.max(0.0));
        close(a.value(Action::Accelerate), 0.0);
        close(a.value(Action::Brake), 0.0);
    }
    for (gas, brake) in [(0.25, 0.0), (0.5, 0.75), (1.0, 1.0), (0.0, 1.0), (0.0, 0.0)] {
        s.axes[1] = Some(1.0 - gas);
        s.axes[5] = Some(1.0 - brake);
        sample(&mut a, &s);
        close(a.value(Action::Accelerate), gas);
        close(a.value(Action::Brake), brake);
    }
}

#[test]
fn remapped_normal_pedals_and_paddles() {
    let keys = WheelKeys {
        accelerate: Some(6),
        brake: Some(2),
        pedals_inverted: Some(false),
        gear_up: Some(42),
        gear_down: Some(43),
        handbrake: Some(63),
        ..Default::default()
    };
    let (mut a, missing) = rig(keys, &[0, 2, 6]);
    assert!(missing.is_empty());
    let mut s = neutral();
    s.axes[6] = Some(0.75);
    s.axes[2] = Some(0.25);
    for (bit, action) in [
        (42, Action::GearUp),
        (43, Action::GearDown),
        (63, Action::Handbrake),
    ] {
        s.buttons = 1u64 << bit;
        sample(&mut a, &s);
        assert!(a.pressed(action));
        sample(&mut a, &s);
        assert!(!a.pressed(action));
        close(a.value(action), 1.0);
        close(a.value(Action::Accelerate), 0.75);
        close(a.value(Action::Brake), 0.25);
        s.buttons = 0;
        sample(&mut a, &s);
        close(a.value(action), 0.0);
    }
}

#[test]
fn absent_pedals_at_discovery() {
    let (mut a, missing) = rig(WheelKeys::default(), &[0]);
    assert_eq!(missing.len(), 2);
    sample(&mut a, &neutral());
    close(a.value(Action::Accelerate), 0.0);
    close(a.value(Action::Brake), 0.0);
}

#[test]
fn clutch_h_pattern_and_handbrake_raw_channels() {
    // These are synthetic inputs. The generic action map has no H-pattern binding.
    let mut s = neutral();
    for gear in [0, 1, 2, 3, 4, 5, 6, 0, 7, 0] {
        s.buttons = if gear == 0 { 0 } else { 1u64 << (23 + gear) };
        for n in 1..=7 {
            let v = wheel_raw(&s, Source::WheelButton(23 + n)).unwrap();
            close(v, if n == gear { 1.0 } else { 0.0 });
        }
    }
    for depth in [0.0, 0.25, 1.0, 0.5, 0.0] {
        s.axes[3] = Some(depth);
        s.axes[7] = Some(depth * 0.5);
        close(wheel_raw(&s, Source::WheelAxis(3)).unwrap(), depth);
        close(wheel_raw(&s, Source::WheelAxis(7)).unwrap(), depth * 0.5);
    }
}

#[test]
fn pov_and_release() {
    let mut s = neutral();
    for (pov, expected) in [
        (u32::MAX, 0.0),
        (0, 1.0),
        (4500, 1.0),
        (9000, 0.0),
        (65535, 0.0),
    ] {
        s.pov[0] = pov;
        close(wheel_raw(&s, Source::WheelPov(0)).unwrap(), expected);
    }
}

#[test]
fn force_is_signed_bounded_and_stops() {
    use crate::force_feedback::{Damping, Output};
    let mut d = Damping::default();
    for (force, expected) in [
        (0.0, 0),
        (0.25, 2500),
        (-0.25, -2500),
        (2.0, 10000),
        (-2.0, -10000),
        (0.0, 0),
    ] {
        let out = Output {
            force,
            ..Default::default()
        };
        assert_eq!(d.magnitude(&out, 0.5, 0.01), expected);
    }
    let out = Output {
        friction: 1.0,
        ..Default::default()
    };
    let left = Damping::default().magnitude(&out, 0.375, 0.01);
    let right = Damping::default().magnitude(&out, 0.625, 0.01);
    assert_eq!(left, -right);
    assert_ne!(left, 0);
}

#[test]
fn separate_pedals_with_explicit_merge_and_release() {
    let (mut a, missing) = rig(WheelKeys::default(), &[0, 1, 5]);
    assert!(missing.is_empty());
    let mut base = WheelState::default();
    base.axes[0] = Some(0.75);
    let mut pedals = WheelState::default();
    pedals.axes[0] = Some(0.25);
    pedals.axes[1] = Some(0.5);
    // Simulate a test adapter, independent of the order of device discovery.
    // On loss of the pedal source, explicitly release the inverted axes.
    for device in [Some(pedals), None, Some(pedals)] {
        let mut state = base;
        state.axes[1] = Some(device.and_then(|p| p.axes[0]).unwrap_or(1.0));
        state.axes[5] = Some(device.and_then(|p| p.axes[1]).unwrap_or(1.0));
        sample(&mut a, &state);
        close(a.value(Action::SteerRight), 0.5);
        close(
            a.value(Action::Accelerate),
            if device.is_some() { 0.75 } else { 0.0 },
        );
        close(
            a.value(Action::Brake),
            if device.is_some() { 0.5 } else { 0.0 },
        );
    }
}
