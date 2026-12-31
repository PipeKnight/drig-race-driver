//! The one grid that the touch buttons and a phone's race HUD stand on
//! (docs/RACE_HUD.md section 6.10). AUTHORED, on the owner's request of
//! 29 December 2026: common margins, axes and gaps, and one place for every
//! button in all views, events, gearboxes and ways to steer. Map and dial stand
//! in the upper corners, their rings as wide as a pedal and on its axis.
//!
//! Lengths are half screen heights from the middle of the screen, y upwards,
//! as in `hud_layout.rs`. Everything here is pure.
use crate::touch_art;
use crate::touch_controls::{Button, Layer, Rect, Steering, Zone};

/// From every edge of the screen to the first thing on it.
pub const MARGIN: f32 = 0.12;
/// A pedal's width and height. The lower corners are bands of this height:
/// two round buttons with their gap fill it too.
pub const PEDAL: [f32; 2] = [0.46, 0.82];
const ROUND: f32 = 0.36;
const STICK: f32 = 0.96;
const SMALL: f32 = 0.224;
/// Between two columns and between two buttons of a column. On a narrow
/// screen the columns move together first.
const GAP: f32 = 0.10;
const LEAST_GAP: f32 = 0.05;
/// The axes of the two small buttons at the bottom and of the two at the top.
const PAIR: f32 = 0.40;
/// The outer edge of the small buttons: the middle of the screen, which the
/// columns leave free.
pub const MIDDLE: f32 = PAIR + SMALL / 2.;
/// The inner edge: what stands between them has this room to each side.
pub const BETWEEN: f32 = PAIR - SMALL / 2.;
/// The tilt steering's bar under the row, on the lower margin.
const BAR: [f32; 2] = [-0.99, -0.89];
/// The lowest that something in the row may reach.
pub const GROUND: f32 = -0.87;
/// The lowest the row may stand over that bar.
const LOW: f32 = -0.76;

/// The screen: its width by its height, and what a cutout or rounded corners
/// take from the left and the right side, in shares of its width.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub aspect: f32,
    pub sides: (f32, f32),
}

impl Default for Frame {
    fn default() -> Self {
        Self { aspect: 20. / 9., sides: (0., 0.) }
    }
}

/// Where the race HUD finds the buttons.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stand {
    /// The axes of the outer pedal columns, the same for every way to steer.
    pub left: f32,
    pub right: f32,
    /// The width of a pedal, and the upper edge of the bands.
    pub width: f32,
    pub top: f32,
    /// The middle line of the lower row.
    pub row: f32,
}

impl Frame {
    /// The columns' size and the gap between them, before the size: as large
    /// as leaves the middle free with the three columns of a thumb that has
    /// all pedals, whichever way to steer is chosen.
    fn columns(&self) -> (f32, f32) {
        let free = self.aspect * (1. - 2. * self.sides.0.max(self.sides.1)) - MIDDLE;
        let pictures = MARGIN + 2. * PEDAL[0] + ROUND;
        let gap = ((free - pictures) / 3.).clamp(LEAST_GAP, GAP);
        ((free / (pictures + 3. * gap)).min(1.), gap)
    }

    /// The distance of the middle of column 0, 1 or 2 from the edge.
    fn column(&self, n: usize, width: f32) -> f32 {
        let (size, gap) = self.columns();
        (MARGIN + n as f32 * (PEDAL[0] + gap) + width / 2.) * size
    }

    /// A place this far from the left or the right edge.
    fn from(&self, right: bool, far: f32) -> f32 {
        if right { self.aspect * (1. - 2. * self.sides.1) - far } else { far - self.aspect * (1. - 2. * self.sides.0) }
    }

    fn row(&self) -> f32 {
        (MARGIN - 1. + ROUND / 2. * self.columns().0).max(LOW)
    }

    pub fn stand(&self) -> Stand {
        let size = self.columns().0;
        let pedal = self.column(0, PEDAL[0]);
        Stand {
            left: self.from(false, pedal),
            right: self.from(true, pedal),
            width: PEDAL[0] * size,
            top: MARGIN - 1. + PEDAL[1] * size,
            row: self.row(),
        }
    }

    /// The tilt steering's bar, as wide as the row over it.
    pub fn bar(&self) -> Rect {
        self.rect([0., (BAR[0] + BAR[1]) / 2.], [MIDDLE, (BAR[1] - BAR[0]) / 2.])
    }

    /// A replay's buttons, with the race's sizes and margins on one line: on the
    /// left the ways through the time, two by two, on the right the ways out,
    /// in the middle the camera (where the race has it), pause and slow
    /// motion. The same for both hands and in every replay; a button that one
    /// cannot use leaves its place empty (`ReplayButtons`).
    pub fn replay(&self) -> Vec<Zone> {
        use self::Button::*;
        let size = self.columns().0;
        let zone = |button, label, at: [f32; 2], high: f32, half: f32| {
            let rect = self.rect(at, [half, high / touch_art::share(button) / 2.]);
            Zone { button, layer: Layer::Replay, rect, label }
        };
        let block = |button, label, right, column: u8, up: u8| {
            let step = |n: u8| (MARGIN + ROUND / 2. + f32::from(n) * (ROUND + GAP)) * size;
            let at = [self.from(right, step(column)), MARGIN * (1. - size) - 1. + step(up)];
            zone(button, label, at, ROUND * size, (ROUND + GAP) / 2. * size)
        };
        let row = MARGIN - 1. + ROUND / 2. * size;
        let small = |button, label, x| zone(button, label, [x, row], SMALL, SMALL * 0.7);
        vec![
            block(ReplayRewind, "<<", false, 0, 0),
            block(ReplayForward, ">>", false, 1, 0),
            block(ReplayLapBack, "LAP -", false, 0, 1),
            block(ReplayLapNext, "LAP +", false, 1, 1),
            small(ReplayView, "VIEW", -PAIR),
            // Never smaller than the two beside it.
            zone(ReplayPause, "II", [0., row], (ROUND * size).max(SMALL), PAIR - SMALL * 0.7),
            small(ReplaySlow, "SLOW", PAIR),
            block(ReplayBack, "BACK", true, 0, 0),
            block(ReplayFlashback, "FLASHBACK", true, 0, 1),
            block(ReplaySave, "SAVE", true, 1, 0),
            block(ReplayClipStart, "[", true, 1, 1),
            block(ReplayClipEnd, "]", true, 0, 1),
        ]
    }

    /// A box by its middle and half its size, in fractions of the window.
    fn rect(&self, at: [f32; 2], half: [f32; 2]) -> Rect {
        let x = |x: f32| ((x / self.aspect + 1.) / 2.).clamp(0., 1.);
        let y = |y: f32| ((1. - y) / 2.).clamp(0., 1.);
        Rect { x0: x(at[0] - half[0]), y0: y(at[1] + half[1]), x1: x(at[0] + half[0]), y1: y(at[1] - half[1]) }
    }

    /// The driving buttons. The thumb with the gas has it in the outer column;
    /// with the tilt steering the other one brakes and pulls the handbrake,
    /// and the gears stand beside the gas. Otherwise the other thumb steers,
    /// so brake, handbrake and gears are all beside the gas. A left-handed
    /// player has the two sides swapped, not the buttons in the middle.
    pub fn layout(&self, steering: Steering, mirrored: bool) -> Vec<Zone> {
        use self::Button::*;
        let (size, gap) = self.columns();
        // `high` is the picture's height; the zone around it takes the finger.
        let zone = |button, label, at: [f32; 2], high: f32, half: f32| {
            let rect = self.rect(at, [half, high / touch_art::share(button) / 2.]);
            Zone { button, layer: Layer::Drive, rect, label }
        };
        let ground = MARGIN - 1.;
        // A side is the gas's (true) or the other thumb's.
        let side = |gas: bool, far: f32| self.from(gas != mirrored, far);
        let pedal = |button, label, gas, column| {
            let at = [side(gas, self.column(column, PEDAL[0])), ground + PEDAL[1] / 2. * size];
            // Between two pedals the one that has the thumb keeps it.
            zone(button, label, at, PEDAL[1] * size, (PEDAL[0] + gap - LEAST_GAP) / 2. * size)
        };
        let round = |button, label, gas, column, up: f32| {
            let at = [side(gas, self.column(column, ROUND)), ground + (ROUND / 2. + up * (ROUND + GAP)) * size];
            zone(button, label, at, ROUND * size, (ROUND + gap) / 2. * size)
        };
        let small = |button, label, x, y| zone(button, label, [x, y], SMALL, SMALL * 0.7);
        let (row, high) = (self.row(), 1. - MARGIN - SMALL / 2.);
        let mut zones = vec![
            pedal(Throttle, "GAS", true, 0),
            small(ChangeView, "VIEW", -PAIR, row),
            small(LookBack, "LOOK", PAIR, row),
            small(Pause, "II", PAIR, high),
        ];
        if let Steering::Tilt(_) = steering {
            zones.extend([
                pedal(Brake, "BRAKE", false, 0),
                round(Handbrake, "HAND", false, 1, 0.),
                round(GearDown, "GEAR -", true, 1, 0.),
                round(GearUp, "GEAR +", true, 1, 1.),
                small(Recentre, "CENTRE", -PAIR, high),
            ]);
        } else {
            zones.extend([
                pedal(Brake, "BRAKE", true, 1),
                round(Handbrake, "HAND", true, 2, 0.),
                round(GearDown, "GEAR -", true, 2, 1.),
                round(GearUp, "GEAR +", true, 2, 2.),
            ]);
        }
        let middle = ground + PEDAL[1] / 2. * size;
        match steering {
            Steering::Tilt(_) => {}
            Steering::Drag => {
                // Everything beside the small buttons, under the upper row.
                let (edge, inner) = (side(false, 0.), (MIDDLE + 0.06) * if mirrored { 1. } else { -1. });
                let rect = self.rect([(edge + inner) / 2., -0.2], [(edge - inner).abs() / 2., 0.8]);
                zones.push(Zone { button: DragArea, layer: Layer::Drive, rect, label: "DRAG TO STEER" });
            }
            Steering::Buttons => {
                let arrow = |button, label, column| {
                    let at = [side(false, self.column(column, PEDAL[0])), middle];
                    zone(button, label, at, PEDAL[0] / touch_art::shape(button) * size, (PEDAL[0] + gap) / 2. * size)
                };
                // `<` stays left of `>`.
                let (left, right) = if mirrored { (1, 0) } else { (0, 1) };
                zones.extend([arrow(SteerLeft, "<", left), arrow(SteerRight, ">", right)]);
            }
            Steering::Stick => {
                let at = [side(false, (MARGIN + STICK / 2.) * size), middle];
                zones.push(zone(Stick, "", at, STICK * size, STICK / 2. * size));
            }
        }
        zones
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Steering; 4] = [
        Steering::Tilt(crate::tilt::Settings { max_angle: 30., neutral: None, smoothing: 0.05 }),
        Steering::Drag,
        Steering::Buttons,
        Steering::Stick,
    ];

    /// The picture's middle and its size, in half screen heights.
    fn picture(frame: Frame, zones: &[Zone], button: Button) -> ([f32; 2], [f32; 2]) {
        let zone = zones.iter().find(|z| z.button == button).unwrap();
        let r = touch_art::place(button, &zone.rect, frame.aspect);
        let x = |v: f32| (v * 2. - 1.) * frame.aspect;
        ([(x(r.x0) + x(r.x1)) / 2., 1. - r.y0 - r.y1], [x(r.x1) - x(r.x0), (r.y1 - r.y0) * 2.])
    }

    #[track_caller]
    fn near(a: f32, b: f32) {
        assert!((a - b).abs() < 1e-3, "{a} and {b}");
    }

    /// The small buttons and the pedals have one place, whichever way to steer.
    #[test]
    fn a_button_has_one_place_for_every_way_to_steer() {
        for aspect in [4. / 3., 16. / 9., 20. / 9., 21. / 9.] {
            let frame = Frame { aspect, ..Default::default() };
            for mirrored in [false, true] {
                let all = ALL.map(|steering| frame.layout(steering, mirrored));
                for button in [Button::ChangeView, Button::LookBack, Button::Pause, Button::Throttle] {
                    let places = all.each_ref().map(|zones| picture(frame, zones, button).0);
                    assert!(places.iter().all(|p| *p == places[0]), "{button:?} {places:?}");
                }
                let (view, look) = (picture(frame, &all[0], Button::ChangeView).0, picture(frame, &all[0], Button::LookBack).0);
                near(view[0], -look[0]);
                assert!(view[0] < 0. && view[1] == look[1]);
                near(picture(frame, &all[0], Button::Recentre).0[0], view[0]);
                near(picture(frame, &all[0], Button::Pause).0[0], look[0]);
            }
        }
    }

    /// Columns share axes, the row its line, a column's buttons fill the band.
    #[test]
    fn the_buttons_stand_on_common_lines() {
        let frame = Frame::default();
        let tilt = frame.layout(ALL[0], false);
        let at = |button| picture(frame, &tilt, button);
        let (gas, brake) = (at(Button::Throttle), at(Button::Brake));
        near(gas.0[0], -brake.0[0]);
        near(gas.1[0], PEDAL[0]);
        near(gas.1[1], PEDAL[1]);
        near(frame.aspect - gas.0[0] - gas.1[0] / 2., MARGIN);
        near(gas.0[1] - gas.1[1] / 2., MARGIN - 1.);
        let (up, down) = (at(Button::GearUp), at(Button::GearDown));
        near(up.0[0], down.0[0]);
        near(up.0[1] + up.1[1] / 2., gas.0[1] + gas.1[1] / 2.);
        near(down.0[1] - down.1[1] / 2., gas.0[1] - gas.1[1] / 2.);
        near(at(Button::Handbrake).0[0], -down.0[0]);
        for button in [Button::Handbrake, Button::ChangeView, Button::LookBack] {
            near(at(button).0[1], down.0[1]);
        }
        let stand = frame.stand();
        near(stand.right, gas.0[0]);
        near(stand.left, brake.0[0]);
        near(stand.top, gas.0[1] + gas.1[1] / 2.);
    }

    /// A layout that was arranged before the grid stays as it was, and goes
    /// to the grid when it is set back.
    #[test]
    fn a_layout_of_before_the_grid_stays_until_it_is_set_back() {
        use crate::touch_layout::{Changes, Editor, placed};
        let saved = "stick.gas:-20:0:100:100";
        let changes = Changes::parse(saved).unwrap();
        assert!(changes.before(ALL[3]) && !changes.before(ALL[0]));
        assert_eq!(changes.to_string(), saved);
        let view = |changes: &Changes| {
            let all = placed(ALL[3], changes, false, Frame::default());
            all.iter().find(|p| p.zone.button == Button::ChangeView).unwrap().zone.rect
        };
        let old = view(&changes);
        assert!((old.x0 - 0.33).abs() < 1e-5 && old.y0 == 0. && (old.x1 - 0.43).abs() < 1e-5, "{old:?}");
        let mut editor = Editor::new(ALL[3], changes, false);
        editor.reset();
        assert_eq!(editor.changes, Changes::default());
        assert!(view(&editor.changes).y0 > 0.7);
        // What is moved from now on counts from the grid, also after a restart.
        editor.next(false);
        editor.nudge(50, 0);
        let text = editor.changes.to_string();
        assert!(text.starts_with("stick.grid/stick."), "{text}");
        let again = Changes::parse(&text).unwrap();
        assert!(again == editor.changes && !again.before(ALL[3]));
    }
}
