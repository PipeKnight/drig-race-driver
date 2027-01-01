//! The player's own arrangement of the touch buttons (row 587, docs/ANDROID.md
//! "Controls"): place, size and opacity of each driving button, kept apart for
//! each way to steer, and the mirrored layout for left-handed players. Pure
//! logic: `touch_controls` shows and presses what `placed` returns, and the
//! editor changes it through `Editor`. AUTHORED, like the layout itself.
use crate::touch_controls::{Button, Layer, Rect, Steering, Zone, layout_before, menu_zones};
use crate::touch_grid::Frame;
use std::fmt;
use std::ops::RangeInclusive;

/// Percent of the standard size and of the standard opacity.
pub const SIZE: RangeInclusive<u8> = 60..=160;
pub const OPACITY: RangeInclusive<u8> = 20..=200;

/// What the player changed on one button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Change {
    /// The way of its middle from the standard place, in thousandths of the
    /// window's width and height, for the layout that is not mirrored.
    x: i16,
    y: i16,
    size: u8,
    opacity: u8,
}

impl Default for Change {
    fn default() -> Self {
        Self { x: 0, y: 0, size: 100, opacity: 100 }
    }
}

/// Nothing changed for one way to steer.
const NONE: [Change; NAMES.len()] = [Change { x: 0, y: 0, size: 100, opacity: 100 }; NAMES.len()];

/// Every change of the player, by way to steer and button (`MODES`, `NAMES`).
/// A change is a way from the button's standard place, so the ways to steer
/// that were changed before the grid keep the places of that time for all
/// their buttons (`layout_before`): nothing the player arranged moves. The
/// others stand on the grid, and so does one that the editor sets back.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Changes {
    by: [[Change; NAMES.len()]; MODES.len()],
    /// The changes of this way to steer are from the places on the grid.
    grid: [bool; MODES.len()],
}

/// Marks such a way to steer in the settings file: `stick.grid`.
const GRID: &str = "grid";

/// The ways to steer, as in `[input] touch_steering`.
const MODES: [&str; 4] = ["tilt", "drag", "buttons", "stick"];
const NAMES: [&str; 14] = [
    "gas", "brake", "brake2", "hand", "gear_up", "gear_down", "pause", "look", "view", "centre", "left", "right",
    "area", "stick",
];

fn mode(steering: Steering) -> &'static str {
    match steering {
        Steering::Tilt(_) => MODES[0],
        Steering::Drag => MODES[1],
        Steering::Buttons => MODES[2],
        Steering::Stick => MODES[3],
    }
}

fn name(button: Button) -> &'static str {
    match button {
        Button::Throttle => "gas",
        Button::Brake => "brake",
        Button::Handbrake => "hand",
        Button::GearUp => "gear_up",
        Button::GearDown => "gear_down",
        Button::Pause => "pause",
        Button::LookBack => "look",
        Button::ChangeView => "view",
        Button::Recentre => "centre",
        Button::SteerLeft => "left",
        Button::SteerRight => "right",
        Button::DragArea => "area",
        Button::Stick => "stick",
        // The menu zones stay as they are.
        _ => "",
    }
}

impl Changes {
    /// `drag.gas:-20:15:120:80/stick.hand:...`: button, way right and down in
    /// thousandths, size and opacity in percent. `standard` is no change.
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut changes = Self::default();
        for item in text.split('/').filter(|item| !item.is_empty() && *item != "standard") {
            let wrong = || format!("touch layout `{item}` needs steering.button:x:y:size:opacity");
            let mut parts = item.split(':');
            let (steering, button) = parts.next().and_then(|key| key.split_once('.')).ok_or_else(wrong)?;
            let known = |list: &[&'static str], text: &str| list.iter().find(|name| **name == text).copied();
            if let Some(mode) = MODES.iter().position(|m| *m == steering).filter(|_| button == GRID) {
                changes.grid[mode] = true;
                continue;
            }
            let key = known(&MODES, steering).zip(known(&NAMES, button)).ok_or_else(wrong)?;
            let numbers: Vec<i16> = parts.map(str::parse).collect::<Result<_, _>>().map_err(|_| wrong())?;
            let [x, y, size, opacity] = numbers[..] else { return Err(wrong()) };
            let percent = |value: i16, range: RangeInclusive<u8>| {
                u8::try_from(value).ok().filter(|value| range.contains(value)).ok_or_else(wrong)
            };
            if x.abs() > 1000 || y.abs() > 1000 {
                return Err(wrong());
            }
            // Not `set`: that marks a way to steer as on the grid.
            if let Some((mode, name)) = Self::at(key) {
                changes.by[mode][name] = Change { x, y, size: percent(size, SIZE)?, opacity: percent(opacity, OPACITY)? };
            }
        }
        for (grid, by) in changes.grid.iter_mut().zip(&changes.by) {
            *grid &= *by != NONE;
        }
        Ok(changes)
    }

    /// The places of before the grid hold for this way to steer.
    pub fn before(&self, steering: Steering) -> bool {
        let at = MODES.iter().position(|m| *m == mode(steering)).unwrap_or(0);
        !self.grid[at] && self.by[at] != NONE
    }

    fn at(key: (&str, &str)) -> Option<(usize, usize)> {
        MODES.iter().position(|m| *m == key.0).zip(NAMES.iter().position(|n| *n == key.1))
    }

    fn get(&self, key: (&str, &str)) -> Change {
        Self::at(key).map_or_else(Change::default, |(mode, name)| self.by[mode][name])
    }

    fn set(&mut self, key: (&str, &str), change: Change) {
        if let Some((mode, name)) = Self::at(key) {
            if self.by[mode] == NONE {
                self.grid[mode] = true;
            }
            self.by[mode][name] = change;
            self.grid[mode] &= self.by[mode] != NONE;
        }
    }
}

impl fmt::Display for Changes {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let mut slash = "";
        for ((mode, changes), grid) in MODES.iter().zip(&self.by).zip(self.grid) {
            if grid {
                write!(f, "{slash}{mode}.{GRID}")?;
                slash = "/";
            }
            for (name, c) in NAMES.iter().zip(changes).filter(|(_, c)| **c != Change::default()) {
                write!(f, "{slash}{mode}.{name}:{}:{}:{}:{}", c.x, c.y, c.size, c.opacity)?;
                slash = "/";
            }
        }
        if slash.is_empty() { f.write_str("standard") } else { Ok(()) }
    }
}

/// A zone where the player wants it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    pub zone: Zone,
    /// Times the standard opacity.
    pub opacity: f32,
    /// Its name in `Changes`; empty for the menu zones.
    name: &'static str,
    /// Its middle without the player's change.
    home: (f32, f32),
}

fn middle(r: &Rect) -> (f32, f32) {
    ((r.x0 + r.x1) / 2., (r.y0 + r.y1) / 2.)
}

/// A zone on a screen narrower by these shares at the left and the right.
pub fn within(r: &Rect, (left, right): (f32, f32)) -> Rect {
    let x = |x: f32| left + x * (1. - left - right);
    Rect { x0: x(r.x0), x1: x(r.x1), ..*r }
}

/// The rectangle around `at`, `size` times as large and wholly on the screen.
fn around(rect: &Rect, at: (f32, f32), size: f32) -> Rect {
    let (w, h) = (((rect.x1 - rect.x0) * size / 2.).min(0.5), ((rect.y1 - rect.y0) * size / 2.).min(0.5));
    let (x, y) = (at.0.clamp(w, 1. - w), at.1.clamp(h, 1. - h));
    Rect { x0: x - w, y0: y - h, x1: x + w, y1: y + h }
}

/// Every zone of the player's layout, in the order in which they take a finger
/// where two overlap: the smaller one first, the steering areas last.
pub fn placed(steering: Steering, changes: &Changes, mirrored: bool, frame: Frame) -> Vec<Placed> {
    let before = changes.before(steering);
    let mut zones = if before { layout_before(steering) } else { frame.layout(steering, mirrored) };
    if !before {
        zones.extend(menu_zones(frame, zones.iter().find(|zone| zone.button == Button::Pause).map(|zone| zone.rect)));
    }
    zones.extend(frame.replay());
    if before && mirrored {
        for zone in zones.iter_mut().filter(|zone| zone.layer == Layer::Drive) {
            (zone.rect.x0, zone.rect.x1) = (1. - zone.rect.x1, 1. - zone.rect.x0);
        }
        // `<` stays left of `>`.
        let place = |button| zones.iter().position(|zone| zone.button == button);
        if let (Some(left), Some(right)) = (place(Button::SteerLeft), place(Button::SteerRight)) {
            (zones[left].rect, zones[right].rect) = (zones[right].rect, zones[left].rect);
        }
    }
    let mut placed: Vec<Placed> = zones
        .into_iter()
        .map(|mut zone| {
            let home = middle(&zone.rect);
            if zone.layer != Layer::Drive {
                return Placed { zone, opacity: 1., name: "", home };
            }
            let mut name = name(zone.button);
            if zone.button == Button::Brake && matches!(steering, Steering::Tilt(_)) {
                // The left thumb's brake kept this name when tilt steering had
                // another one beside GAS, so a saved layout still fits it.
                name = "brake2";
            }
            let change = changes.get((mode(steering), name));
            let x = f32::from(if mirrored { -change.x } else { change.x }) / 1000.;
            let at = (home.0 + x, home.1 + f32::from(change.y) / 1000.);
            // The buttons of the grid keep clear of the sides by themselves,
            // and one that nobody moved or resized is where the grid has it.
            if before || change.x != 0 || change.y != 0 || change.size != 100 {
                zone.rect = around(&zone.rect, at, f32::from(change.size) / 100.);
            }
            Placed { zone, opacity: f32::from(change.opacity) / 100., name, home }
        })
        .collect();
    if before {
        for p in &mut placed {
            p.zone.rect = within(&p.zone.rect, frame.sides);
        }
    }
    let area = |r: &Rect| (r.x1 - r.x0) * (r.y1 - r.y0);
    placed.sort_by(|a, b| {
        let steers = a.zone.button.steers().cmp(&b.zone.button.steers());
        steers.then(area(&a.zone.rect).total_cmp(&area(&b.zone.rect)))
    });
    placed
}

/// The layout editor's state: what is chosen, and where a finger holds it.
#[derive(Clone, Debug)]
pub struct Editor {
    steering: Steering,
    mirrored: bool,
    /// The screen the buttons are for.
    pub frame: Frame,
    pub changes: Changes,
    chosen: Option<&'static str>,
    /// The finger that drags the chosen button, and the button's middle from it.
    grip: Option<(u64, (f32, f32))>,
}

impl Editor {
    pub fn new(steering: Steering, changes: Changes, mirrored: bool) -> Self {
        Self { steering, mirrored, frame: Frame::default(), changes, chosen: None, grip: None }
    }

    /// The driving buttons as they are now, the first one on top.
    pub fn shown(&self) -> Vec<Placed> {
        // The way of a button from its place of before the grid counts in
        // shares of the whole width.
        let sides = if self.changes.before(self.steering) { (0., 0.) } else { self.frame.sides };
        let mut shown = placed(self.steering, &self.changes, self.mirrored, Frame { sides, ..self.frame });
        shown.retain(|p| p.zone.layer == Layer::Drive);
        shown
    }

    pub fn is_chosen(&self, placed: &Placed) -> bool {
        self.chosen == Some(placed.name)
    }

    fn chosen(&self) -> Option<Placed> {
        self.shown().into_iter().find(|p| self.is_chosen(p))
    }

    /// Size and opacity of the chosen button in percent, for the sliders.
    pub fn values(&self) -> Option<(u8, u8)> {
        let change = self.changes.get((mode(self.steering), self.chosen?));
        Some((change.size, change.opacity))
    }

    /// A finger comes down: it takes the button under it, or lets go of the
    /// choice on free ground. A second finger does not take a button.
    pub fn press(&mut self, id: u64, at: (f32, f32)) {
        if self.grip.is_some() {
            return;
        }
        let under = self.shown().into_iter().find(|p| p.zone.rect.contains(at.0, at.1));
        self.chosen = under.map(|p| p.name);
        self.grip = under.map(|p| {
            let middle = middle(&p.zone.rect);
            (id, (middle.0 - at.0, middle.1 - at.1))
        });
    }

    /// The finger moves; the button follows as far as the screen goes.
    pub fn drag(&mut self, id: u64, at: (f32, f32)) {
        let Some((_, off)) = self.grip.filter(|(finger, _)| *finger == id) else { return };
        self.move_to((at.0 + off.0, at.1 + off.1));
    }

    /// The finger is lifted or lost.
    pub fn release(&mut self, id: u64) {
        self.grip = self.grip.filter(|(finger, _)| *finger != id);
    }

    /// Moves the chosen button by thousandths of the window (keys, pad).
    pub fn nudge(&mut self, x: i16, y: i16) {
        if let Some(p) = self.chosen() {
            let at = middle(&p.zone.rect);
            self.move_to((at.0 + f32::from(x) / 1000., at.1 + f32::from(y) / 1000.));
        }
    }

    /// Chooses the next button (keys, pad), from left to right.
    pub fn next(&mut self, back: bool) {
        let mut shown = self.shown();
        shown.sort_by(|a, b| a.zone.rect.x0.total_cmp(&b.zone.rect.x0).then(a.zone.rect.y0.total_cmp(&b.zone.rect.y0)));
        let n = shown.len();
        let at = shown.iter().position(|p| self.is_chosen(p));
        let next = at.map_or(0, |at| if back { at + n - 1 } else { at + 1 } % n);
        self.chosen = shown.get(next).map(|p| p.name);
        self.grip = None;
    }

    fn change(&mut self, edit: impl FnOnce(&mut Change)) {
        let Some(name) = self.chosen else { return };
        let key = (mode(self.steering), name);
        let mut change = self.changes.get(key);
        edit(&mut change);
        self.changes.set(key, change);
    }

    fn move_to(&mut self, at: (f32, f32)) {
        let Some(p) = self.chosen() else { return };
        // Where it really lands, so that no way is stored beyond the edge.
        let at = middle(&around(&p.zone.rect, at, 1.));
        let way = |to: f32, home: f32| ((to - home) * 1000.).round() as i16;
        let x = way(at.0, p.home.0) * if self.mirrored { -1 } else { 1 };
        self.change(|c| (c.x, c.y) = (x, way(at.1, p.home.1)));
    }

    pub fn resize(&mut self, percent: u8) {
        self.change(|c| c.size = percent.clamp(*SIZE.start(), *SIZE.end()));
        // It may have grown over the edge.
        self.nudge(0, 0);
    }

    pub fn fade(&mut self, percent: u8) {
        self.change(|c| c.opacity = percent.clamp(*OPACITY.start(), *OPACITY.end()));
    }

    /// The chosen button as it was made, or every button of this way to steer.
    pub fn reset(&mut self) {
        let steering = mode(self.steering);
        let chosen = self.chosen;
        for name in NAMES.into_iter().filter(|name| chosen.is_none_or(|c| c == *name)) {
            self.changes.set((steering, name), Change::default());
        }
        self.grip = None;
    }

    /// Whether another button lies under or over this one. Buttons may lie on
    /// the drag area: they take the finger there.
    pub fn overlaps(&self, placed: &Placed) -> bool {
        let r = placed.zone.rect;
        !placed.zone.button.steers()
            && self.shown().iter().any(|other| {
                let s = other.zone.rect;
                let apart = r.x1 <= s.x0 || s.x1 <= r.x0 || r.y1 <= s.y0 || s.y1 <= r.y0;
                other.name != placed.name && other.zone.button != Button::DragArea && !apart
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::touch_controls::layout;

    fn placed(steering: Steering, changes: &Changes, mirrored: bool) -> Vec<Placed> {
        super::placed(steering, changes, mirrored, Frame::default())
    }

    const ALL: [Steering; 4] = [
        Steering::Tilt(crate::tilt::Settings { max_angle: 30., neutral: None, smoothing: 0.05 }),
        Steering::Drag,
        Steering::Buttons,
        Steering::Stick,
    ];

    fn rect(steering: Steering, changes: &Changes, mirrored: bool, button: Button) -> Rect {
        let zones = placed(steering, changes, mirrored);
        zones.iter().find(|p| p.zone.button == button && p.zone.layer == Layer::Drive).unwrap().zone.rect
    }

    #[track_caller]
    fn near(a: Rect, b: Rect) {
        let gap = [a.x0 - b.x0, a.y0 - b.y0, a.x1 - b.x1, a.y1 - b.y1].into_iter().fold(0f32, |m, d| m.max(d.abs()));
        assert!(gap < 1e-3, "{a:?} instead of {b:?}");
    }

    #[test]
    fn without_changes_the_layout_is_the_standard_one() {
        for steering in ALL {
            let mut placed = placed(steering, &Changes::default(), false);
            placed.retain(|p| p.zone.layer != Layer::Replay);
            let standard = layout(steering);
            assert_eq!(placed.len(), standard.len());
            for zone in standard {
                let same = |p: &&Placed| p.zone.button == zone.button && p.zone.layer == zone.layer;
                let found = placed.iter().filter(same).any(|p| {
                    let (a, b) = (p.zone.rect, zone.rect);
                    (a.x0 - b.x0).abs() + (a.y0 - b.y0).abs() + (a.x1 - b.x1).abs() + (a.y1 - b.y1).abs() < 1e-4
                });
                assert!(found, "{zone:?}");
            }
        }
    }

    #[test]
    fn every_driving_button_has_a_name_of_its_own() {
        for steering in ALL {
            let mut names: Vec<_> =
                placed(steering, &Changes::default(), false).iter().filter(|p| p.zone.layer == Layer::Drive).map(|p| p.name).collect();
            assert!(names.iter().all(|name| NAMES.contains(name)), "{names:?}");
            let n = names.len();
            names.sort_unstable();
            names.dedup();
            assert_eq!(names.len(), n, "{names:?}");
        }
    }

    #[test]
    fn changes_survive_the_settings_file() {
        let text = "drag.gas:-20:15:120:80/stick.stick:40:0:140:100";
        let changes = Changes::parse(text).unwrap();
        assert_eq!(changes.to_string(), text);
        assert_eq!(Changes::parse(&Changes::default().to_string()).unwrap(), Changes::default());
        // The input settings split at these, so the text must not hold them.
        assert!(!text.contains([',', ' ', ';', '#', '=']));
        // A change back to the standard is none.
        assert_eq!(Changes::parse("drag.gas:0:0:100:100").unwrap(), Changes::default());
        for wrong in ["gas:0:0:100:100", "drag.gas:0:0:100", "drag.wheel:0:0:100:100", "drag.gas:0:0:300:100", "drag.gas:2000:0:100:100", "x"] {
            assert!(Changes::parse(wrong).is_err(), "{wrong}");
        }
    }

    /// Tilt steering once had a second brake beside GAS.
    #[test]
    fn a_layout_saved_with_two_brakes_still_loads() {
        let saved = "tilt.brake:-50:0:120:100/tilt.brake2:30:-40:100:80";
        let changes = Changes::parse(saved).unwrap();
        assert_eq!(changes.to_string(), saved);
        let brakes: Vec<_> = placed(ALL[0], &changes, false).into_iter().filter(|p| p.zone.button == Button::Brake).collect();
        assert_eq!(brakes.len(), 1);
        near(brakes[0].zone.rect, Rect { x0: 0.03, y0: 0.46, x1: 0.2, y1: 0.96 });
        assert_eq!(brakes[0].opacity, 0.8);
    }

    #[test]
    fn the_mirrored_layout_swaps_the_hands_but_not_left_and_right() {
        let none = Changes::default();
        for steering in ALL {
            let gas = rect(steering, &none, true, Button::Throttle);
            let other = rect(steering, &none, false, Button::Throttle);
            near(gas, Rect { x0: 1. - other.x1, x1: 1. - other.x0, ..other });
        }
        let left = rect(Steering::Buttons, &none, true, Button::SteerLeft);
        let right = rect(Steering::Buttons, &none, true, Button::SteerRight);
        assert!(left.x0 > 0.7 && left.x1 < right.x0 + 1e-4 && right.x1 > 0.98, "{left:?} {right:?}");
        // The menu keeps its places.
        let menu = |mirrored| placed(ALL[0], &none, mirrored).into_iter().filter(|p| p.zone.layer == Layer::Menu).collect::<Vec<_>>();
        assert_eq!(menu(true), menu(false));
        // A button moved inwards lies further in on both sides.
        let changes = Changes::parse("drag.gas:-100:0:100:100").unwrap();
        near(rect(Steering::Drag, &changes, true, Button::Throttle), Rect { x0: 0.1, y0: 0.5, x1: 0.27, y1: 1. });
    }

    #[test]
    fn a_smaller_button_takes_the_finger_and_the_drag_area_comes_last() {
        // The drag area at its smallest, under the largest gas pedal.
        let changes = Changes::parse("drag.area:500:0:60:100/drag.gas:0:0:160:100/drag.pause:400:700:100:100").unwrap();
        let zones = placed(Steering::Drag, &changes, false);
        let place = |button| zones.iter().position(|p| p.zone.button == button && p.zone.layer == Layer::Drive).unwrap();
        assert!(place(Button::Pause) < place(Button::Throttle));
        assert!(place(Button::Throttle) < place(Button::DragArea));
    }

    #[test]
    fn a_finger_moves_a_button_and_the_screen_ends_the_way() {
        for mirrored in [false, true] {
            let mut editor = Editor::new(Steering::Stick, Changes::default(), mirrored);
            let start = rect(Steering::Stick, &editor.changes, mirrored, Button::Handbrake);
            let at = (start.x0 + 0.01, start.y0 + 0.02);
            editor.press(1, at);
            assert!(editor.chosen().is_some_and(|p| p.zone.button == Button::Handbrake));
            // It does not jump to the finger, and a second finger changes nothing.
            editor.drag(1, at);
            assert_eq!(editor.changes, Changes::default());
            editor.press(2, (0.5, 0.05));
            editor.drag(2, (0.5, 0.5));
            assert_eq!(editor.changes, Changes::default());
            editor.drag(1, (at.0 - 0.1, at.1 - 0.2));
            let moved = rect(Steering::Stick, &editor.changes, mirrored, Button::Handbrake);
            near(moved, Rect { x0: start.x0 - 0.1, y0: start.y0 - 0.2, x1: start.x1 - 0.1, y1: start.y1 - 0.2 });
            // Far past the corner and back: it answers at once.
            editor.drag(1, (-3., 3.));
            let corner = rect(Steering::Stick, &editor.changes, mirrored, Button::Handbrake);
            assert!(corner.x0.abs() < 1e-3 && (corner.y1 - 1.).abs() < 1e-3, "{corner:?}");
            editor.nudge(50, -50);
            let back = rect(Steering::Stick, &editor.changes, mirrored, Button::Handbrake);
            assert!((back.x0 - 0.05).abs() < 2e-3 && (back.y1 - 0.95).abs() < 2e-3, "{back:?}");
            // A lifted finger no longer drags.
            editor.release(1);
            let before = editor.changes;
            editor.drag(1, (0.5, 0.5));
            assert_eq!(editor.changes, before);
        }
    }

    #[test]
    fn size_opacity_and_reset_belong_to_the_chosen_button() {
        let mut editor = Editor::new(Steering::Drag, Changes::parse("stick.gas:10:0:100:100").unwrap(), false);
        editor.resize(150);
        assert_eq!(editor.values(), None, "nothing is chosen");
        editor.press(1, (0.95, 0.75));
        editor.release(1);
        editor.resize(150);
        editor.fade(50);
        assert_eq!(editor.values(), Some((150, 50)));
        let gas = rect(Steering::Drag, &editor.changes, false, Button::Throttle);
        assert!((gas.x1 - 1.).abs() < 1e-3 && (gas.x1 - gas.x0 - 0.172).abs() < 1e-3, "{gas:?}");
        editor.resize(255);
        assert_eq!(editor.values().unwrap().0, 160);
        // Now it lies over the brake.
        let shown = editor.shown();
        let over = |button| editor.overlaps(shown.iter().find(|p| p.zone.button == button).unwrap());
        assert!(over(Button::Throttle) && over(Button::Brake) && !over(Button::Pause) && !over(Button::DragArea));
        editor.press(2, (0.75, 0.55));
        editor.release(2);
        editor.fade(80);
        editor.reset();
        assert_eq!(editor.values(), Some((100, 100)));
        assert!(editor.changes.to_string().contains("drag.gas"), "{}", editor.changes);
        // Without a choice every button of this way to steer goes back, the others stay.
        editor.press(3, (0.5, 0.4));
        editor.release(3);
        editor.reset();
        assert_eq!(editor.changes.to_string(), "stick.gas:10:0:100:100");
    }

    #[test]
    fn keys_and_a_pad_reach_every_button() {
        for steering in ALL {
            let mut editor = Editor::new(steering, Changes::default(), false);
            let mut seen = Vec::new();
            for _ in 0..editor.shown().len() {
                editor.next(false);
                seen.push(editor.chosen.unwrap());
            }
            let last = editor.chosen;
            seen.sort_unstable();
            seen.dedup();
            assert_eq!(seen.len(), editor.shown().len());
            editor.next(false);
            editor.next(true);
            assert_eq!(editor.chosen, last);
        }
    }
}
