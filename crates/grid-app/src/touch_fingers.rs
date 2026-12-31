//! What the fingers on the touch zones press (row 587, docs/ANDROID.md
//! "Controls"). Pure logic: `touch_controls` feeds it every frame's touches.
//!
//! The rules follow the touch controls of GT3 Revisited (MIT, v0.9.7,
//! docs/INPUT.md "Touch controls"): the higher the finger on a pedal, the more
//! force; a finger slides from one zone to the next; a tap shorter than a frame
//! still counts once. No code of theirs is used. Ours: a quick tap on a pedal
//! gives full force, a finger that slips off a pedal's edge keeps it, and the
//! point a drag steers from follows a finger that goes past full lock.
use crate::touch_controls::{BUTTONS, Button, Layer, MAX_TOUCHES, Rect, Zone};

/// The force at the bottom edge of a pedal (AUTHORED).
const PEDAL_MIN: f32 = 0.2;
/// The top share of a pedal that gives full force (as in GT3 Revisited).
const PEDAL_FULL: f32 = 0.2;
/// A touch lifted within this time (s) and distance (window fractions) is a tap,
/// and a tap presses the pedal fully for `TAP_FORCE` seconds (AUTHORED).
const TAP_TIME: f32 = 0.2;
const TAP_MOVE: f32 = 0.04;
const TAP_FORCE: f32 = 0.15;
/// Drag this share of the window's width for full lock (as in GT3 Revisited).
const DRAG_RANGE: f32 = 0.14;
/// The stick's way to full lock, a share of half its zone's width (AUTHORED).
pub const STICK_REACH: f32 = 0.76;

/// How dragging and the stick answer, both 0 to 1 (`[input] touch_sensitivity`
/// and `touch_dead_zone`; AUTHORED).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Feel {
    /// 0 needs twice the way to full lock, 0.5 the standard way, 1 half of it.
    pub sensitivity: f32,
    /// The share of the way to full lock around the middle that does nothing.
    pub dead_zone: f32,
}

impl Default for Feel {
    fn default() -> Self {
        Self { sensitivity: 0.5, dead_zone: 0. }
    }
}

impl Feel {
    /// The largest dead zone: the last tenth of the way must still steer.
    const WIDEST: f32 = 0.9;

    fn way(self) -> f32 {
        2f32.powf(1. - 2. * self.sensitivity.clamp(0., 1.))
    }

    fn steer(self, share: f32) -> f32 {
        let dead = self.dead_zone.clamp(0., Self::WIDEST);
        share.signum() * ((share.abs() - dead) / (1. - dead)).clamp(0., 1.)
    }
}

/// How far each button is pressed, 0 to 1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Held([f32; BUTTONS]);

impl Held {
    pub fn down(&self, button: Button) -> bool {
        self.value(button) > 0.
    }

    pub fn value(&self, button: Button) -> f32 {
        self.0[button as usize]
    }

    /// Two fingers on one button: the stronger one counts.
    fn press(&mut self, button: Button, value: f32) {
        let slot = &mut self.0[button as usize];
        *slot = slot.max(value);
    }
}

/// A touch of this frame, in window fractions.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Touch {
    pub id: u64,
    pub at: (f32, f32),
    /// Put down in this frame. An id can come back without having been lifted.
    pub new: bool,
}

#[derive(Clone, Copy, Debug)]
struct Finger {
    id: u64,
    start: (f32, f32),
    at: (f32, f32),
    first: Option<Zone>,
    zone: Option<Zone>,
    age: f32,
}

impl Finger {
    fn put(touch: &Touch, zones: &[Zone]) -> Self {
        let zone = under(zones, touch.at);
        Self { id: touch.id, start: touch.at, at: touch.at, first: zone, zone, age: 0. }
    }

    fn is_tap(&self) -> bool {
        let moved = (self.at.0 - self.start.0).hypot(self.at.1 - self.start.1);
        self.first == self.zone && self.age < TAP_TIME && moved < TAP_MOVE
    }
}

fn under(zones: &[Zone], (x, y): (f32, f32)) -> Option<Zone> {
    // The narrow strip between the outermost zones and the edge of the screen
    // is theirs too: a thumb in the corner misses no pedal. Between two zones
    // there is no such strip.
    let ends = |from: fn(&Rect) -> [f32; 2]| zones.iter().map(|z| from(&z.rect)).fold([1f32, 0f32], |e, r| [e[0].min(r[0]), e[1].max(r[1])]);
    let (wide, high) = (ends(|r| [r.x0, r.x1]), ends(|r| [r.y0, r.y1]));
    let outer = |[low, high]: [f32; 2], [first, last]: [f32; 2], v: f32| {
        if v < low && low < first + EDGE && v > low - EDGE {
            low
        } else if v > high && high > last - EDGE && v < high + EDGE {
            high
        } else {
            v
        }
    };
    let near = |r: &Rect| r.contains(outer([r.x0, r.x1], wide, x), outer([r.y0, r.y1], high, y));
    let zone = zones.iter().find(|zone| zone.rect.contains(x, y));
    zone.or_else(|| zones.iter().find(|zone| near(&zone.rect))).copied()
}

/// The widest such strip, a share of the screen.
const EDGE: f32 = 0.06;

fn is_pedal(button: Button) -> bool {
    matches!(button, Button::Throttle | Button::Brake)
}

/// A pedal's force from the finger's height on it.
fn pedal_force(rect: &Rect, y: f32) -> f32 {
    let up = (rect.y1 - y) / ((rect.y1 - rect.y0) * (1. - PEDAL_FULL));
    PEDAL_MIN + (1. - PEDAL_MIN) * up.clamp(0., 1.)
}

#[derive(Debug, Default)]
pub struct Fingers {
    fingers: Vec<Finger>,
    /// Seconds of full force left after a tap, per button.
    tapped: [f32; BUTTONS],
    /// Steering of the drag area or the stick, -1 (left) to 1 (right).
    steer: f32,
    pub feel: Feel,
}

impl Fingers {
    pub fn new(feel: Feel) -> Self {
        Self { feel, ..Self::default() }
    }

    pub fn steer(&self) -> f32 {
        self.steer
    }

    /// The thumb that steers by dragging: where straight ahead is, its place
    /// from there (-1 to 1 is full lock) and the way to full lock, a share of
    /// the window's width.
    pub fn drag(&self) -> Option<((f32, f32), f32, f32)> {
        let way = DRAG_RANGE * self.feel.way();
        let thumb = self.fingers.iter().find(|f| f.zone.is_some_and(|zone| zone.button == Button::DragArea))?;
        Some((thumb.start, (thumb.at.0 - thumb.start.0) / way, way))
    }

    /// Lets go of everything: focus loss, pause, a gamepad that takes over.
    pub fn clear(&mut self) {
        *self = Self::new(self.feel);
    }

    /// One frame: the touches that are down, those lifted since the last frame
    /// (not the cancelled ones), and the zones that are live.
    pub fn step(&mut self, down: &[Touch], lifted: &[Touch], zones: &[Zone], dt: f32) -> Held {
        let mut held = Held::default();
        for touch in lifted {
            let known = self.fingers.iter().find(|f| f.id == touch.id && !touch.new);
            let mut finger = known.copied().unwrap_or_else(|| Finger::put(touch, zones));
            finger.at = touch.at;
            let Some(zone) = finger.zone else { continue };
            if is_pedal(zone.button) {
                if finger.is_tap() {
                    self.tapped[zone.button as usize] = TAP_FORCE;
                }
            } else if known.is_none() {
                // Shorter than a frame: no frame has seen it.
                held.press(zone.button, 1.);
            }
        }
        let down = &down[..down.len().min(MAX_TOUCHES)];
        self.fingers.retain(|f| down.iter().any(|t| t.id == f.id && !t.new));
        for touch in down {
            let Some(finger) = self.fingers.iter_mut().find(|f| f.id == touch.id) else {
                self.fingers.push(Finger::put(touch, zones));
                continue;
            };
            finger.at = touch.at;
            finger.age += dt;
            // On a replay's buttons a finger stays with its own: a long
            // rewind must not slip onto the lap above it.
            if zones.iter().any(|zone| zone.layer == Layer::Replay) {
                finger.zone = finger.zone.filter(|zone| zones.contains(zone));
                continue;
            }
            // A finger that began on the steering area steers until it lifts.
            if finger.zone.is_some_and(|zone| zone.button.steers() && zones.contains(&zone)) {
                continue;
            }
            // And one that began elsewhere does not steer.
            let now = under(zones, touch.at).filter(|zone| !zone.button.steers());
            let kept = finger.zone.filter(|zone| is_pedal(zone.button) && zones.contains(zone));
            finger.zone = now.or(kept);
        }
        self.steer = 0.;
        let (drag, reach) = (DRAG_RANGE * self.feel.way(), STICK_REACH * self.feel.way());
        for finger in &mut self.fingers {
            if let Some(zone) = &finger.zone {
                match zone.button {
                    Button::DragArea => {
                        let x = finger.at.0;
                        finger.start.0 = finger.start.0.clamp(x - drag, x + drag);
                        self.steer += (x - finger.start.0) / drag;
                    }
                    Button::Stick => {
                        let half = (zone.rect.x1 - zone.rect.x0) / 2.;
                        self.steer += (finger.at.0 - zone.rect.x0 - half) / (half * reach);
                    }
                    _ => {}
                }
                let force = if is_pedal(zone.button) { pedal_force(&zone.rect, finger.at.1) } else { 1. };
                held.press(zone.button, force);
            }
        }
        self.steer = self.feel.steer(self.steer);
        for (force, left) in held.0.iter_mut().zip(&mut self.tapped) {
            if *left > 0. {
                *force = 1.;
                *left -= dt;
            }
        }
        held
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::touch_controls::{Steering, layout, live};

    const DT: f32 = 1. / 60.;
    const GAS: (f32, f32) = (0.95, 0.75);
    const BRAKE: (f32, f32) = (0.75, 0.75);

    fn at(id: u64, at: (f32, f32)) -> Touch {
        Touch { id, at, new: false }
    }

    #[track_caller]
    fn near(value: f32, wanted: f32) {
        assert!((value - wanted).abs() < 1e-5, "{value} instead of {wanted}");
    }

    #[test]
    fn a_finger_stays_with_a_replays_button() {
        let zones = crate::touch_grid::Frame::default().replay();
        let middle = |button| {
            let r = zones.iter().find(|z| z.button == button).unwrap().rect;
            ((r.x0 + r.x1) / 2., (r.y0 + r.y1) / 2.)
        };
        let mut f = Fingers::default();
        let touch = |button| [at(1, middle(button))];
        assert!(f.step(&touch(Button::ReplayRewind), &[], &zones, DT).down(Button::ReplayRewind));
        let held = f.step(&touch(Button::ReplayLapBack), &[], &zones, DT);
        assert!(held.down(Button::ReplayRewind) && !held.down(Button::ReplayLapBack));
        // The buttons went: it presses nothing, also when they come back.
        let fewer: Vec<_> = zones.iter().copied().filter(|z| z.button != Button::ReplayRewind).collect();
        assert_eq!(f.step(&touch(Button::ReplayRewind), &[], &fewer, DT), Held::default());
        assert_eq!(f.step(&touch(Button::ReplayRewind), &[], &zones, DT), Held::default());
    }

    fn drive() -> Vec<Zone> {
        zones(Steering::Drag)
    }

    fn zones(steering: Steering) -> Vec<Zone> {
        live(&layout(steering), Layer::Drive, false)
    }

    #[test]
    fn dragging_steers_from_the_first_contact() {
        let zones = zones(Steering::Drag);
        let mut fingers = Fingers::default();
        let mut steer = |x: f32, y: f32| {
            fingers.step(&[at(1, (x, y))], &[], &zones, DT);
            fingers.steer()
        };
        near(steer(0.2, 0.6), 0.);
        near(steer(0.27, 0.6), 0.5);
        near(steer(0.13, 0.9), -0.5);
        // Past full lock, also over other zones; turning back answers at once.
        near(steer(0.75, 0.75), 1.);
        near(steer(0.68, 0.75), 0.5);
        fingers.step(&[], &[at(1, (0.68, 0.75))], &zones, DT);
        near(fingers.steer(), 0.);
    }

    /// The picture under the thumb: its middle follows past full lock.
    #[test]
    fn the_drag_shows_where_the_thumb_is() {
        let (mut fingers, zones) = (Fingers::default(), zones(Steering::Drag));
        assert_eq!(fingers.drag(), None);
        fingers.step(&[at(1, (0.2, 0.7))], &[], &zones, 0.01);
        assert_eq!(fingers.drag(), Some(((0.2, 0.7), 0., DRAG_RANGE)));
        fingers.step(&[Touch { new: false, ..at(1, (0.2 + 1.5 * DRAG_RANGE, 0.75)) }], &[], &zones, 0.01);
        let ((x, y), value, _) = fingers.drag().unwrap();
        near(x, 0.2 + 0.5 * DRAG_RANGE);
        near(value, 1.);
        assert_eq!(y, 0.7);
        fingers.step(&[], &[], &zones, 0.01);
        assert_eq!(fingers.drag(), None);
    }

    #[test]
    fn a_steering_finger_and_a_pedal_finger_do_not_mix() {
        for steering in [Steering::Drag, Steering::Stick] {
            let zones = zones(steering);
            let mut fingers = Fingers::default();
            let pad = (0.15, 0.7);
            fingers.step(&[at(1, pad), at(2, GAS)], &[], &zones, DT);
            // The steering finger over the gas does not press it.
            let held = fingers.step(&[at(1, BRAKE), at(2, GAS)], &[], &zones, DT);
            assert!(held.down(Button::Throttle) && !held.down(Button::Brake));
            near(fingers.steer(), 1.);
            // The gas finger over the steering area does not steer.
            fingers.clear();
            fingers.step(&[at(2, GAS)], &[], &zones, DT);
            fingers.step(&[at(2, pad)], &[], &zones, DT);
            near(fingers.steer(), 0.);
            // Nothing sticks when the layer changes under the finger.
            fingers.step(&[at(3, pad)], &[], &zones, DT);
            fingers.step(&[at(3, BRAKE)], &[], &[], DT);
            near(fingers.steer(), 0.);
        }
    }

    #[test]
    fn the_stick_steers_from_its_middle() {
        let zones = zones(Steering::Stick);
        let r = zones.iter().find(|z| z.button == Button::Stick).unwrap().rect;
        let (middle, half) = ((r.x0 + r.x1) / 2., (r.x1 - r.x0) / 2.);
        let mut fingers = Fingers::default();
        let mut steer = |x: f32| {
            fingers.step(&[at(1, (x, 0.7))], &[], &zones, DT);
            fingers.steer()
        };
        near(steer(middle), 0.);
        near(steer(middle - half * STICK_REACH / 2.), -0.5);
        near(steer(0.9), 1.);
    }

    #[test]
    fn sensitivity_and_dead_zone_shape_dragging_and_the_stick() {
        let mut fingers = Fingers::default();
        let mut steer = |steering, feel, from: f32, to: f32| {
            let zones = zones(steering);
            fingers.clear();
            fingers.feel = feel;
            fingers.step(&[at(1, (from, 0.7))], &[], &zones, DT);
            fingers.step(&[at(1, (to, 0.7))], &[], &zones, DT);
            fingers.steer()
        };
        let feel = |sensitivity, dead_zone| Feel { sensitivity, dead_zone };
        near(steer(Steering::Drag, feel(1., 0.), 0.2, 0.27), 1.);
        near(steer(Steering::Drag, feel(0., 0.), 0.2, 0.27), 0.25);
        // Inside the dead zone nothing; past it the answer starts at 0 and still reaches full lock.
        near(steer(Steering::Drag, feel(0.5, 0.2), 0.2, 0.22), 0.);
        near(steer(Steering::Drag, feel(0.5, 0.2), 0.2, 0.116), -0.5);
        near(steer(Steering::Drag, feel(0.5, 0.2), 0.2, 0.39), 1.);
        let stick = layout(Steering::Stick).into_iter().find(|z| z.button == Button::Stick).unwrap().rect;
        let (middle, half) = ((stick.x0 + stick.x1) / 2., (stick.x1 - stick.x0) / 2.);
        near(steer(Steering::Stick, feel(1., 0.), middle, middle + half * STICK_REACH / 4.), 0.5);
        near(steer(Steering::Stick, feel(0.5, 0.1), middle, middle + half * STICK_REACH / 20.), 0.);
        // Even the widest dead zone leaves a way to steer.
        near(steer(Steering::Drag, feel(0.5, 1.), 0.2, 0.39), 1.);
    }

    #[test]
    fn a_thumb_rocks_between_the_steering_buttons() {
        let zones = zones(Steering::Buttons);
        let mut fingers = Fingers::default();
        let held = fingers.step(&[at(1, (0.07, 0.75))], &[], &zones, DT);
        assert!(held.down(Button::SteerLeft) && !held.down(Button::SteerRight));
        let held = fingers.step(&[at(1, (0.21, 0.75))], &[], &zones, DT);
        assert!(!held.down(Button::SteerLeft) && held.down(Button::SteerRight));
        near(fingers.steer(), 0.);
    }

    #[test]
    fn a_pedals_force_follows_the_height_of_the_finger() {
        let zones = drive();
        let mut fingers = Fingers::default();
        let mut force = |y: f32| fingers.step(&[at(1, (0.95, y))], &[], &zones, DT).value(Button::Throttle);
        let gas = zones.iter().find(|z| z.button == Button::Throttle).unwrap().rect;
        let middle = gas.y1 - (gas.y1 - gas.y0) * (1. - PEDAL_FULL) / 2.;
        assert!((force(1.) - PEDAL_MIN).abs() < 1e-6);
        assert!((force(middle) - (1. + PEDAL_MIN) / 2.).abs() < 1e-5, "half of the way to full: {}", force(middle));
        assert!((force(gas.y0 + 0.09) - 1.).abs() < 1e-5, "the top fifth is full: {}", force(gas.y0 + 0.09));
        assert_eq!(force(0.51), 1.);
        // Off the top or the side of the pedal, onto no other zone: it keeps the finger.
        assert_eq!(force(gas.y0 - 0.005), 1.);
    }

    #[test]
    fn a_quick_tap_gives_full_force_for_a_moment() {
        let zones = drive();
        let low = (0.95, 0.98);
        let mut fingers = Fingers::default();
        assert!(fingers.step(&[at(1, low)], &[], &zones, DT).value(Button::Throttle) < 0.3);
        let mut frames = 0;
        let mut held = fingers.step(&[], &[at(1, low)], &zones, DT);
        while held.down(Button::Throttle) {
            assert_eq!(held.value(Button::Throttle), 1.);
            frames += 1;
            held = fingers.step(&[], &[], &zones, DT);
        }
        assert!((8..=10).contains(&frames), "{frames}");
        // A long press, or a finger that slid here from the brake, ends at once.
        for _ in 0..20 {
            fingers.step(&[at(2, low)], &[], &zones, DT);
        }
        assert_eq!(fingers.step(&[], &[at(2, low)], &zones, DT), Held::default());
        fingers.step(&[at(3, BRAKE)], &[], &zones, DT);
        fingers.step(&[at(3, GAS)], &[], &zones, DT);
        assert_eq!(fingers.step(&[], &[at(3, GAS)], &zones, DT), Held::default());
    }

    #[test]
    fn a_thumb_slides_from_gas_to_brake() {
        let zones = drive();
        let mut fingers = Fingers::default();
        let held = fingers.step(&[at(1, GAS)], &[], &zones, DT);
        assert!(held.down(Button::Throttle) && !held.down(Button::Brake));
        // Between the two pedals the gas keeps it.
        let held = fingers.step(&[at(1, (0.858, 0.75))], &[], &zones, DT);
        assert!(held.down(Button::Throttle) && !held.down(Button::Brake));
        let held = fingers.step(&[at(1, BRAKE)], &[], &zones, DT);
        assert!(!held.down(Button::Throttle) && held.down(Button::Brake));
    }

    #[test]
    fn two_fingers_overlap() {
        let zones = drive();
        let mut fingers = Fingers::default();
        let held = fingers.step(&[at(1, GAS), at(2, BRAKE)], &[], &zones, DT);
        assert!(held.down(Button::Throttle) && held.down(Button::Brake));
        // Two on one pedal: the stronger counts, and lifting it leaves the other.
        let (weak, strong) = ((0.9, 0.95), (0.97, 0.55));
        let mut fingers = Fingers::default();
        for _ in 0..20 {
            let held = fingers.step(&[at(1, weak), at(2, strong)], &[], &zones, DT);
            assert_eq!(held.value(Button::Throttle), 1.);
        }
        let held = fingers.step(&[at(1, weak)], &[at(2, strong)], &zones, DT);
        assert!((0.2..0.5).contains(&held.value(Button::Throttle)));
    }

    #[test]
    fn nothing_sticks() {
        let zones = drive();
        let mut fingers = Fingers::default();
        // A touch that ends without a lift (cancelled) leaves no force and no tap.
        fingers.step(&[at(1, GAS)], &[], &zones, DT);
        assert_eq!(fingers.step(&[], &[], &zones, DT), Held::default());
        // Focus loss right after a tap.
        fingers.step(&[at(2, GAS)], &[], &zones, DT);
        assert!(fingers.step(&[], &[at(2, GAS)], &zones, DT).down(Button::Throttle));
        fingers.clear();
        assert_eq!(fingers.step(&[], &[], &zones, DT), Held::default());
        // A pedal kept at its edge goes when its zone does.
        fingers.step(&[at(3, GAS)], &[], &zones, DT);
        let menu = live(&layout(Steering::Drag), Layer::Menu, false);
        assert_eq!(fingers.step(&[at(3, (0.95, 0.49))], &[], &menu, DT), Held::default());
        // The same id put down again elsewhere without a lift in between.
        fingers.step(&[at(4, GAS)], &[], &zones, DT);
        let again = Touch { new: true, ..at(4, (0.5, 0.4)) };
        assert_eq!(fingers.step(&[again], &[], &zones, DT), Held::default());
    }

    #[test]
    fn a_tap_shorter_than_a_frame_presses_a_button_once() {
        let zones = drive();
        let mut fingers = Fingers::default();
        let tap = Touch { new: true, ..at(1, (0.62, 0.05)) };
        assert!(fingers.step(&[], &[tap], &zones, DT).down(Button::Pause));
        assert_eq!(fingers.step(&[], &[], &zones, DT), Held::default());
        // A longer one was seen while it was down and is not pressed again.
        fingers.step(&[at(2, (0.62, 0.05))], &[], &zones, DT);
        assert_eq!(fingers.step(&[], &[at(2, (0.62, 0.05))], &zones, DT), Held::default());
    }

    #[test]
    fn buttons_follow_the_finger() {
        let zones = live(&layout(Steering::Drag), Layer::Menu, false);
        let mut fingers = Fingers::default();
        // From the open screen onto UP, down to DOWN, and off the side.
        assert_eq!(fingers.step(&[at(1, (0.5, 0.4))], &[], &zones, DT), Held::default());
        assert!(fingers.step(&[at(1, (0.05, 0.4))], &[], &zones, DT).down(Button::MenuUp));
        let held = fingers.step(&[at(1, (0.05, 0.6))], &[], &zones, DT);
        assert!(held.down(Button::MenuDown) && !held.down(Button::MenuUp));
        assert_eq!(fingers.step(&[at(1, (0.3, 0.6))], &[], &zones, DT), Held::default());
    }

    #[test]
    fn only_the_first_eight_touches_count() {
        let mut touches: Vec<_> = (0..MAX_TOUCHES as u64).map(|id| at(id, (0.5, 0.4))).collect();
        touches.push(at(99, GAS));
        assert_eq!(Fingers::default().step(&touches, &[], &drive(), DT), Held::default());
    }
}
