//! The player's own keys and buttons (row 406, owner decision Q54): PC
//! Settings > Buttons and keys, over `bind_key_*`, `bind_pad_*` and
//! `bind_wheel_*` items of the settings file's `[input]` section
//! (docs/SETTINGS.md).
//!
//! - The original's Custom control scheme lists 23 actions
//!   (docs/OPTIONS_MENUS.md section 4); the port lists the 22 it reads, for
//!   each kind of device. How the original captures a key is not known; the
//!   capture here is AUTHORED.
//! - A binding of the player's replaces the device's own ones for that
//!   action, and takes its key from every other driving action, so one key
//!   never does two things in the car. The menu and replay keys are not
//!   changed: Escape always pauses and goes back.
//! - The key that is pressed for a binding does nothing else: the menu takes
//!   no input from the moment the question is up until every key and button
//!   is released again ([`Capture`]).
use crate::input::{Action, ActionMap, Binding, Calibration, PlayerPad, Source, WHEEL_AXES};
use bevy::prelude::*;
use grid_formats::action_map::CalibrationType;

/// What a binding is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    Key,
    Pad,
    Wheel,
}

pub const CLASSES: [Class; 3] = [Class::Key, Class::Pad, Class::Wheel];

impl Class {
    fn of(source: Source) -> Option<Self> {
        match source {
            Source::Key(_) => Some(Self::Key),
            Source::PadButton(_) | Source::PadAxis(_) => Some(Self::Pad),
            Source::WheelAxis(_) | Source::WheelButton(_) | Source::WheelPov(_) => Some(Self::Wheel),
            Source::Unmapped | Source::Touch(_) | Source::TouchSteer => None,
        }
    }

    fn prefix(self) -> &'static str {
        ["bind_key_", "bind_pad_", "bind_wheel_"][self as usize]
    }

    /// The page's section, and what the question asks for.
    pub fn names(self) -> (&'static str, &'static str) {
        match self {
            Self::Key => ("Keyboard", "Press the key"),
            Self::Pad => ("Gamepad", "Press the button or move the stick"),
            Self::Wheel => ("Wheel", "Press the button, or the pedal all the way down, or turn the wheel"),
        }
    }

    pub fn here(self) -> bool {
        self != Self::Wheel || cfg!(windows)
    }
}

/// (action, key in the settings file, label).
pub const ACTIONS: [(Action, &str, &str); 22] = [
    (Action::Accelerate, "accelerate", "Accelerate"),
    (Action::Brake, "brake", "Brake and reverse"),
    (Action::SteerLeft, "steer_left", "Steer left"),
    (Action::SteerRight, "steer_right", "Steer right"),
    (Action::Handbrake, "handbrake", "Handbrake"),
    (Action::GearUp, "gear_up", "Gear up"),
    (Action::GearDown, "gear_down", "Gear down"),
    (Action::ChangeView, "change_view", "Change view"),
    (Action::LookBack, "look_back", "Look back"),
    (Action::LookLeft, "look_left", "Look left"),
    (Action::LookRight, "look_right", "Look right"),
    (Action::LookUp, "look_up", "Look up"),
    (Action::LookDown, "look_down", "Look down"),
    (Action::InstantReplay, "instant_replay", "Instant replay"),
    (Action::Pause, "pause", "Pause"),
    (Action::Gear1, "gear1", "Gear 1"),
    (Action::Gear2, "gear2", "Gear 2"),
    (Action::Gear3, "gear3", "Gear 3"),
    (Action::Gear4, "gear4", "Gear 4"),
    (Action::Gear5, "gear5", "Gear 5"),
    (Action::Gear6, "gear6", "Gear 6"),
    (Action::GearReverse, "gear_reverse", "Reverse gear"),
];

/// Keys DRIG reads itself in a race: restart, finish the race, sound off, FPS counter.
const RESERVED: [KeyCode; 4] = [KeyCode::KeyR, KeyCode::KeyF, KeyCode::KeyM, KeyCode::F9];

/// (key, name in the settings file and on the page).
const KEYS: [(KeyCode, &str); 88] = {
    use KeyCode::*;
    [
        (KeyA, "A"), (KeyB, "B"), (KeyC, "C"), (KeyD, "D"), (KeyE, "E"), (KeyG, "G"),
        (KeyH, "H"), (KeyI, "I"), (KeyJ, "J"), (KeyK, "K"), (KeyL, "L"), (KeyN, "N"),
        (KeyO, "O"), (KeyP, "P"), (KeyQ, "Q"), (KeyS, "S"), (KeyT, "T"), (KeyU, "U"),
        (KeyV, "V"), (KeyW, "W"), (KeyX, "X"), (KeyY, "Y"), (KeyZ, "Z"),
        (Digit0, "0"), (Digit1, "1"), (Digit2, "2"), (Digit3, "3"), (Digit4, "4"),
        (Digit5, "5"), (Digit6, "6"), (Digit7, "7"), (Digit8, "8"), (Digit9, "9"),
        (ArrowUp, "Up"), (ArrowDown, "Down"), (ArrowLeft, "Left"), (ArrowRight, "Right"),
        (Space, "Space"), (Enter, "Enter"), (Tab, "Tab"), (Backspace, "Backspace"),
        (ShiftLeft, "LeftShift"), (ShiftRight, "RightShift"), (ControlLeft, "LeftCtrl"),
        (ControlRight, "RightCtrl"), (AltLeft, "LeftAlt"), (AltRight, "RightAlt"),
        (CapsLock, "CapsLock"), (Insert, "Insert"), (Delete, "Delete"), (Home, "Home"),
        (End, "End"), (PageUp, "PageUp"), (PageDown, "PageDown"),
        (Minus, "Minus"), (Equal, "Equal"), (BracketLeft, "LeftBracket"), (BracketRight, "RightBracket"),
        (Semicolon, "Semicolon"), (Quote, "Quote"), (Backquote, "Backquote"), (Backslash, "Backslash"),
        (Slash, "Slash"), (Comma, "Comma"), (Period, "Period"), (IntlBackslash, "IntlBackslash"),
        (Numpad0, "Num0"), (Numpad1, "Num1"), (Numpad2, "Num2"), (Numpad3, "Num3"), (Numpad4, "Num4"),
        (Numpad5, "Num5"), (Numpad6, "Num6"), (Numpad7, "Num7"), (Numpad8, "Num8"), (Numpad9, "Num9"),
        (NumpadAdd, "NumPlus"), (NumpadSubtract, "NumMinus"), (NumpadMultiply, "NumStar"),
        (NumpadDivide, "NumSlash"), (NumpadDecimal, "NumDot"), (NumpadEnter, "NumEnter"),
        (F10, "F10"), (F11, "F11"), (F13, "F13"), (F14, "F14"), (F15, "F15"), (F16, "F16"),
    ]
};

/// (button, name); the triggers are analog buttons, as in the pad preset.
const BUTTONS: [(GamepadButton, &str); 16] = {
    use GamepadButton::*;
    [
        (South, "A"), (East, "B"), (West, "X"), (North, "Y"),
        (LeftTrigger, "LB"), (RightTrigger, "RB"), (LeftTrigger2, "LT"), (RightTrigger2, "RT"),
        (Select, "Back"), (Start, "Start"), (LeftThumb, "LeftStick"), (RightThumb, "RightStick"),
        (DPadUp, "DPadUp"), (DPadDown, "DPadDown"), (DPadLeft, "DPadLeft"), (DPadRight, "DPadRight"),
    ]
};

/// (axis, name of its raw lower half, of its upper half); raw Y is low with
/// the stick up (input.rs `pad_raw`).
const STICKS: [(GamepadAxis, &str, &str); 4] = [
    (GamepadAxis::LeftStickX, "LeftStickLeft", "LeftStickRight"),
    (GamepadAxis::LeftStickY, "LeftStickUp", "LeftStickDown"),
    (GamepadAxis::RightStickX, "RightStickLeft", "RightStickRight"),
    (GamepadAxis::RightStickY, "RightStickUp", "RightStickDown"),
];

const POVS: [&str; 4] = ["HatUp", "HatRight", "HatDown", "HatLeft"];

/// (kind, mark after a wheel axis' name): the half or the direction read.
const WAYS: [(CalibrationType, &str); 4] = [
    (CalibrationType::UniPositive, "+"),
    (CalibrationType::UniNegative, "-"),
    (CalibrationType::BiUpper, ">"),
    (CalibrationType::BiLower, "<"),
];

/// A source with the part of its range that counts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bound {
    pub source: Source,
    pub kind: CalibrationType,
}

impl Bound {
    pub fn button(source: Source) -> Self {
        Self { source, kind: CalibrationType::UniPositive }
    }

    /// As the settings file and the page name it.
    pub fn name(&self) -> String {
        match self.source {
            Source::Key(KeyCode::Escape) => "Esc".into(),
            Source::Key(k) => KEYS.iter().find(|n| n.0 == k).map_or_else(|| format!("{k:?}"), |n| n.1.into()),
            Source::PadButton(b) => BUTTONS.iter().find(|n| n.0 == b).map_or_else(|| format!("{b:?}"), |n| n.1.into()),
            Source::PadAxis(a) => STICKS.iter().find(|n| n.0 == a).map_or_else(
                || format!("{a:?}"),
                |n| if self.kind == CalibrationType::BiLower { n.1 } else { n.2 }.into(),
            ),
            Source::WheelButton(b) => format!("Button{b}"),
            Source::WheelPov(d) => POVS[usize::from(d) % 4].into(),
            Source::WheelAxis(a) => {
                let way = WAYS.iter().find(|w| w.0 == self.kind).map_or("+", |w| w.1);
                format!("Axis{}{way}", WHEEL_AXES[usize::from(a) % 8])
            }
            Source::Unmapped | Source::Touch(_) | Source::TouchSteer => "none".into(),
        }
    }

    fn parse(class: Class, name: &str) -> Option<Self> {
        let is = |n: &str| n.eq_ignore_ascii_case(name);
        match class {
            Class::Key => KEYS.iter().find(|k| is(k.1)).map(|k| Self::button(Source::Key(k.0))),
            Class::Pad => BUTTONS.iter().find(|b| is(b.1)).map(|b| Self::button(Source::PadButton(b.0))).or_else(|| {
                let (axis, low, _) = STICKS.iter().find(|s| is(s.1) || is(s.2))?;
                let kind = if is(low) { CalibrationType::BiLower } else { CalibrationType::BiUpper };
                Some(Self { source: Source::PadAxis(*axis), kind })
            }),
            Class::Wheel => {
                let lower = name.to_ascii_lowercase();
                if let Some(d) = POVS.iter().position(|p| is(p)) {
                    return Some(Self::button(Source::WheelPov(d as u8)));
                }
                if let Some(n) = lower.strip_prefix("button") {
                    return n.parse().ok().filter(|n| *n < 64).map(|n| Self::button(Source::WheelButton(n)));
                }
                let rest = lower.strip_prefix("axis")?;
                let (kind, way) = WAYS.iter().find(|w| rest.ends_with(w.1))?;
                let axis = WHEEL_AXES.iter().position(|a| a.eq_ignore_ascii_case(rest.trim_end_matches(way)))?;
                Some(Self { source: Source::WheelAxis(axis as u8), kind: *kind })
            }
        }
    }

    /// The calibration on `action`: the preset's dead zones for the same
    /// kind of source, else the keyboard preset's ones for its kind of
    /// action.
    fn calibration(&self, action: Action, own: Option<&Binding>) -> Calibration {
        let (dead_zone, saturation, threshold) = match (action, own) {
            (_, Some(b)) if is_axis(b.source) == is_axis(self.source) => {
                (b.calibration.dead_zone, b.calibration.saturation, b.calibration.threshold)
            }
            (Action::Accelerate | Action::Brake, _) => (0., 1., 0.5),
            (Action::SteerLeft | Action::SteerRight, _) => (0.2, 1., 0.5),
            _ => (0.2, 0.8, 0.5),
        };
        Calibration::new(self.kind, dead_zone, saturation, threshold)
    }
}

fn is_axis(source: Source) -> bool {
    matches!(source, Source::PadAxis(_) | Source::WheelAxis(_))
}

/// The player's bindings; `None` keeps the device's own.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bindings([[Option<Bound>; ACTIONS.len()]; 3]);

impl Default for Bindings {
    fn default() -> Self {
        Self([[None; ACTIONS.len()]; 3])
    }
}

/// `action`'s row in [`ACTIONS`].
fn index(action: Action) -> usize {
    ACTIONS.iter().position(|a| a.0 == action).unwrap_or(0)
}

impl Bindings {
    pub fn get(&self, class: Class, action: Action) -> Option<Bound> {
        self.0[class as usize][index(action)]
    }

    /// Takes one binding of `from` as it is (Undo, reset to default).
    pub fn copy(&mut self, class: Class, action: Action, from: &Self) {
        self.0[class as usize][index(action)] = from.get(class, action);
    }

    pub fn set(&mut self, class: Class, action: Action, bound: Option<Bound>) {
        let row = &mut self.0[class as usize];
        // The newest binding of a key wins; the other action gets its own
        // default back, without this key ([`Bindings::apply`]).
        if bound.is_some() {
            for other in row.iter_mut().filter(|b| **b == bound) {
                *other = None;
            }
        }
        row[index(action)] = bound;
    }

    /// One item of the `[input]` section; `None` when `key` is not a
    /// binding's.
    pub fn parse_item(&mut self, key: &str, value: &str) -> Option<Result<(), String>> {
        let (class, name) = CLASSES.iter().find_map(|c| Some((*c, key.strip_prefix(c.prefix())?)))?;
        let Some((action, ..)) = ACTIONS.iter().find(|a| a.1 == name) else {
            return Some(Err(format!("input setting `{key}`: unknown action `{name}`")));
        };
        Some(match Bound::parse(class, value) {
            Some(bound) => {
                self.set(class, *action, Some(bound));
                Ok(())
            }
            None => Err(format!("input setting `{key}`: unknown key or button `{value}`")),
        })
    }

    /// The `key=value` items of the bindings that are set.
    pub fn items(&self) -> impl Iterator<Item = String> + '_ {
        CLASSES.into_iter().flat_map(move |class| {
            ACTIONS.iter().filter_map(move |(action, key, _)| {
                self.get(class, *action).map(|b| format!("{}{key}={}", class.prefix(), b.name()))
            })
        })
    }

    /// Every key of the `[input]` items.
    pub fn keys() -> Vec<String> {
        let of = |class: Class| ACTIONS.iter().map(move |a| format!("{}{}", class.prefix(), a.1));
        CLASSES.into_iter().flat_map(of).collect()
    }

    /// Puts the player's bindings over the devices' own ones in `map`.
    pub fn apply(&self, map: &mut ActionMap) {
        for class in CLASSES {
            for (action, ..) in ACTIONS {
                let Some(bound) = self.get(class, action) else {
                    continue;
                };
                // Escape stays a pause key whatever the player chose.
                let kept = |b: &Binding| {
                    action == Action::Pause
                        && matches!(b.source, Source::Key(k) if k == KeyCode::Escape || k == crate::input::ANDROID_BACK)
                };
                let own = map.of(action).iter().find(|b| Class::of(b.source) == Some(class)).copied();
                let calibration = bound.calibration(action, own.as_ref());
                map.of_mut(action).retain(|b| Class::of(b.source) != Some(class) || kept(b));
                map.bind(action, bound.source, calibration);
            }
            // Its key does nothing else in the car.
            for (action, ..) in ACTIONS {
                let taken = |b: &Binding| {
                    ACTIONS.iter().any(|(other, ..)| {
                        *other != action
                            && self.get(class, *other) == Some(Bound { source: b.source, kind: b.calibration.kind })
                    })
                };
                if self.get(class, action).is_none() {
                    map.of_mut(action).retain(|b| !taken(b));
                }
            }
        }
    }
}

/// What `action` has on `class` in `map`, as the page shows it.
pub fn shown(map: &ActionMap, class: Class, action: Action) -> Vec<Bound> {
    let mut found = Vec::new();
    for b in map.of(action).iter().filter(|b| Class::of(b.source) == Some(class)) {
        let mut bound = Bound { source: b.source, kind: b.calibration.kind };
        if !is_axis(b.source) {
            bound.kind = CalibrationType::UniPositive;
        }
        // Android's Back key has no name.
        if b.source != Source::Key(crate::input::ANDROID_BACK) && !found.contains(&bound) {
            found.push(bound);
        }
    }
    found
}

/// What every row of the page shows, by class and action.
pub type Shown = [[Vec<Bound>; ACTIONS.len()]; 3];

pub fn all_shown(map: &ActionMap) -> Shown {
    CLASSES.map(|class| ACTIONS.map(|(action, ..)| shown(map, class, action)))
}

/// `action`'s label, and its place in [`Shown`].
pub fn label(action: Action) -> (&'static str, usize) {
    let at = index(action);
    (ACTIONS[at].2, at)
}

/// The race's help line, with the player's own keys. An action without a key
/// is left out; the mouse look and R cannot be changed. `restart`: the race
/// may be restarted (not in Pro Mode).
pub fn race_keys(map: Option<&ActionMap>, restart: bool) -> String {
    let named = |action: Action, what: &str| {
        let mut keys: Vec<String> = Vec::new();
        for binding in map.into_iter().flat_map(|map| map.of(action)) {
            // A key without a name, such as Android's back button, says nothing.
            let nameless = matches!(binding.source, Source::Key(KeyCode::Unidentified(_)));
            if Class::of(binding.source) == Some(Class::Key) && !nameless {
                let key = crate::button_art::words(&Bound::button(binding.source), crate::button_art::Family::default());
                if !keys.contains(&key) {
                    keys.push(key);
                }
            }
        }
        (!keys.is_empty()).then(|| format!("{}: {what}", keys.join("/")))
    };
    [
        named(Action::Handbrake, "handbrake"),
        named(Action::ChangeView, "view"),
        named(Action::LookBack, "look back"),
        Some("RMB: look around".into()),
        named(Action::Pause, "pause"),
        restart.then(|| "R: restart".into()),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" | ")
}

/// The running question "press a key for ...".
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Capture {
    pub class: Class,
    pub action: Action,
    phase: Phase,
    /// Seconds until it gives up.
    pub left: f32,
    /// The wheel's axes at rest.
    rest: [Option<f32>; 8],
    /// The last press was a key DRIG needs itself.
    pub refused: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    /// The press that opened the question is still held.
    Opening,
    Listening,
    /// Answered or given up; waits until all is released.
    Closing,
}

/// Seconds a question waits.
const WAIT: f32 = 6.;

/// What [`Capture::step`] found.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Heard {
    Nothing,
    Bound(Bound),
    /// Given up or finished: the menu goes on.
    Done,
}

/// The devices as they are now.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Raw {
    /// Any key, pad button or stick is held.
    pub held: bool,
    pub cancel: bool,
    pub keys: Vec<KeyCode>,
    pub pad: Option<Bound>,
    pub wheel_axes: [Option<f32>; 8],
    pub wheel_button: Option<Bound>,
}

impl Capture {
    pub fn new(class: Class, action: Action) -> Self {
        Self { class, action, phase: Phase::Opening, left: WAIT, rest: [None; 8], refused: false }
    }

    /// One frame of the question.
    pub fn step(&mut self, raw: &Raw, dt: f32) -> Heard {
        match self.phase {
            Phase::Opening => {
                if !raw.held {
                    self.phase = Phase::Listening;
                    self.rest = raw.wheel_axes;
                }
                Heard::Nothing
            }
            Phase::Listening => {
                self.left -= dt;
                if raw.cancel || self.left <= 0. {
                    self.phase = Phase::Closing;
                    return Heard::Nothing;
                }
                match self.hear(raw) {
                    Some(bound) => {
                        self.phase = Phase::Closing;
                        Heard::Bound(bound)
                    }
                    None => Heard::Nothing,
                }
            }
            Phase::Closing if raw.held => Heard::Nothing,
            Phase::Closing => Heard::Done,
        }
    }

    fn hear(&mut self, raw: &Raw) -> Option<Bound> {
        match self.class {
            Class::Key => {
                let key = *raw.keys.first()?;
                let bound = KEYS.iter().find(|k| k.0 == key && !RESERVED.contains(&key));
                self.refused = bound.is_none();
                bound.map(|k| Bound::button(Source::Key(k.0)))
            }
            Class::Pad => raw.pad,
            Class::Wheel => raw.wheel_button.or_else(|| {
                raw.wheel_axes.iter().zip(&self.rest).enumerate().find_map(|(i, (now, rest))| {
                    let (now, rest) = ((*now)?, (*rest)?);
                    // A pedal rests at an end of its range, a wheel in it.
                    let kind = match (rest, now > rest) {
                        (r, true) if r < 0.25 => CalibrationType::UniPositive,
                        (r, false) if r > 0.75 => CalibrationType::UniNegative,
                        (_, true) => CalibrationType::BiUpper,
                        (_, false) => CalibrationType::BiLower,
                    };
                    let far = if matches!(kind, CalibrationType::BiUpper | CalibrationType::BiLower) { 0.2 } else { 0.5 };
                    ((now - rest).abs() > far).then_some(Bound { source: Source::WheelAxis(i as u8), kind })
                })
            }),
        }
    }
}

/// Reads the devices for a [`Capture`].
#[derive(bevy::ecs::system::SystemParam)]
pub struct Devices<'w, 's> {
    keys: Option<Res<'w, ButtonInput<KeyCode>>>,
    mouse: Option<Res<'w, ButtonInput<MouseButton>>>,
    pads: Query<'w, 's, (Entity, &'static Gamepad), With<PlayerPad>>,
}

impl Devices<'_, '_> {
    pub fn read(&self) -> Raw {
        let keys = self.keys.as_deref();
        let pad = self.pads.iter().min_by_key(|(e, _)| *e).and_then(|(_, pad)| pressed(pad));
        #[cfg(windows)]
        let (wheel_axes, wheel_button) = wheel();
        #[cfg(not(windows))]
        let (wheel_axes, wheel_button) = ([None; 8], None);
        Raw {
            held: keys.is_some_and(|k| k.get_pressed().next().is_some())
                || self.mouse.as_ref().is_some_and(|m| m.get_pressed().next().is_some())
                || pad.is_some()
                || wheel_button.is_some(),
            cancel: keys.is_some_and(|k| k.just_pressed(KeyCode::Escape))
                || self.mouse.as_ref().is_some_and(|m| m.just_pressed(MouseButton::Right)),
            keys: keys.map(|k| k.get_just_pressed().copied().collect()).unwrap_or_default(),
            pad,
            wheel_axes,
            wheel_button,
        }
    }
}

/// The pad's pressed button, or the stick pushed most of the way.
fn pressed(pad: &Gamepad) -> Option<Bound> {
    BUTTONS
        .iter()
        .find(|(b, _)| pad.get(*b).unwrap_or(0.) > 0.6)
        .map(|(b, _)| Bound::button(Source::PadButton(*b)))
        .or_else(|| {
            STICKS.iter().find_map(|(axis, ..)| {
                let v = pad.get(*axis).unwrap_or(0.);
                let raw = if matches!(axis, GamepadAxis::LeftStickY | GamepadAxis::RightStickY) { -v } else { v };
                let kind = if raw > 0. { CalibrationType::BiUpper } else { CalibrationType::BiLower };
                (v.abs() > 0.7).then_some(Bound { source: Source::PadAxis(*axis), kind })
            })
        })
}

#[cfg(windows)]
fn wheel() -> ([Option<f32>; 8], Option<Bound>) {
    let state = crate::force_feedback::windows::started()
        .and_then(|h| h.shared.lock().ok().and_then(|s| s.live.then_some(s.state)));
    let Some(state) = state else {
        return ([None; 8], None);
    };
    let button = (0..64u8)
        .map(Source::WheelButton)
        .chain((0..4).map(Source::WheelPov))
        .find(|s| crate::input::wheel_raw(&state, *s).is_some_and(|v| v > 0.5));
    (std::array::from_fn(|i| state.axes.get(i).copied().flatten()), button.map(Bound::button))
}

/// Everything of `class` that can be bound.
#[cfg(test)]
pub fn all_bounds(class: Class) -> Vec<Bound> {
    let button = |source| Bound::button(source);
    match class {
        Class::Key => KEYS.iter().map(|k| button(Source::Key(k.0))).chain([button(Source::Key(KeyCode::Escape))]).collect(),
        Class::Pad => BUTTONS
            .iter()
            .map(|b| button(Source::PadButton(b.0)))
            .chain(STICKS.iter().flat_map(|s| {
                [CalibrationType::BiLower, CalibrationType::BiUpper].map(|kind| Bound { source: Source::PadAxis(s.0), kind })
            }))
            .collect(),
        Class::Wheel => (0..64)
            .map(|b| button(Source::WheelButton(b)))
            .chain((0..4).map(|d| button(Source::WheelPov(d))))
            .chain((0..8).flat_map(|a| WAYS.map(|w| Bound { source: Source::WheelAxis(a), kind: w.0 })))
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(k: KeyCode) -> Bound {
        Bound::button(Source::Key(k))
    }

    /// The race's help line names the player's keys, not the usual ones.
    #[test]
    fn the_race_help_names_the_players_keys() {
        use crate::input::Calibration;
        let mut map = ActionMap::default();
        let mut bind = |action, source| map.bind(action, source, Calibration::default());
        bind(Action::Handbrake, Source::Key(KeyCode::KeyH));
        bind(Action::Handbrake, Source::PadButton(GamepadButton::East));
        bind(Action::Pause, Source::Key(KeyCode::Escape));
        bind(Action::Pause, Source::Key(KeyCode::KeyP));
        bind(Action::Pause, Source::Key(crate::input::ANDROID_BACK));
        // No key for the view.
        bind(Action::ChangeView, Source::PadButton(GamepadButton::Select));
        assert_eq!(race_keys(Some(&map), true), "H: handbrake | RMB: look around | Esc/P: pause | R: restart");
        assert_eq!(race_keys(None, true), "RMB: look around | R: restart");
        assert_eq!(race_keys(None, false), "RMB: look around");

        // The keys of a fresh install.
        assert_eq!(
            race_keys(Some(&ActionMap::keyboard()), true),
            "Space: handbrake | C: view | End: look back | RMB: look around | Esc/P: pause | R: restart"
        );
        // No key the player can choose shows the program's own name for it.
        for bound in all_bounds(Class::Key) {
            let Source::Key(code) = bound.source else { unreachable!("a key") };
            let mut map = ActionMap::default();
            map.bind(Action::Handbrake, bound.source, Calibration::default());
            let help = race_keys(Some(&map), true);
            let name = help.split(": handbrake").next().unwrap();
            assert!(help.contains(": handbrake") && !name.is_empty() && name.len() <= 12, "{code:?}: {help}");
            let raw = format!("{code:?}");
            let internal = name.contains('(') || (name == raw && ["Key", "Digit", "Arrow"].iter().any(|p| raw.starts_with(p)));
            assert!(!internal, "{raw}: {name}");
        }
    }

    /// Every key, button, stick and wheel source has one name that reads
    /// back, in any case.
    #[test]
    fn names_read_back() {
        let all: Vec<(Class, Bound)> = CLASSES
            .into_iter()
            .flat_map(|class| all_bounds(class).into_iter().map(move |b| (class, b)))
            .filter(|(_, b)| b.source != Source::Key(KeyCode::Escape))
            .collect();
        for (i, (class, bound)) in all.iter().enumerate() {
            let name = bound.name();
            assert_eq!(Bound::parse(*class, &name), Some(*bound), "{name}");
            assert_eq!(Bound::parse(*class, &name.to_lowercase()), Some(*bound), "{name}");
            assert!(!name.contains([' ', ',', ';', '=', '#']), "{name} breaks the item grammar");
            assert!(!all[..i].iter().any(|(c, b)| c == class && b.name() == name), "{name} twice");
        }
        for k in RESERVED {
            assert!(!KEYS.iter().any(|n| n.0 == k), "{k:?}");
        }
    }

    /// The player's key replaces the action's own ones and leaves the other
    /// driving actions; the menu keys stay.
    #[test]
    fn a_binding_replaces_and_takes_its_key() {
        let shown = |map: &ActionMap, class, action| crate::button_art::all_words(&shown(map, class, action), Default::default());
        let mut bindings = Bindings::default();
        bindings.set(Class::Key, Action::Handbrake, Some(key(KeyCode::ArrowUp)));
        bindings.set(Class::Key, Action::Pause, Some(key(KeyCode::KeyO)));
        let mut map = ActionMap::keyboard();
        let menu = map.of(Action::MenuUp).to_vec();
        bindings.apply(&mut map);
        assert_eq!(shown(&map, Class::Key, Action::Handbrake), "Up");
        assert_eq!(shown(&map, Class::Key, Action::Accelerate), "W", "Up is taken");
        assert_eq!(shown(&map, Class::Key, Action::Pause), "Esc, O", "Escape always pauses");
        assert_eq!(shown(&map, Class::Pad, Action::Handbrake), "--");
        assert_eq!(map.of(Action::MenuUp), menu);
        // The newest action keeps a key that two want.
        bindings.set(Class::Key, Action::GearUp, Some(key(KeyCode::ArrowUp)));
        assert_eq!(bindings.get(Class::Key, Action::Handbrake), None);
        // A pedal's key keeps the pedal's calibration.
        bindings.set(Class::Key, Action::Accelerate, Some(key(KeyCode::KeyT)));
        let mut map = ActionMap::keyboard();
        let pedal = map.of(Action::Accelerate)[0].calibration;
        bindings.apply(&mut map);
        assert_eq!(map.of(Action::Accelerate).len(), 1);
        assert_eq!(map.of(Action::Accelerate)[0].calibration, pedal);
    }

    #[test]
    fn items_parse_and_refuse_unknown_names() {
        let text = "bind_key_accelerate=T,bind_pad_look_back=LeftStickDown,bind_wheel_brake=AxisRz-";
        let settings = crate::input::Settings::parse(text).unwrap();
        assert_eq!(settings.bindings.items().collect::<Vec<_>>().join(","), text);
        assert!(crate::input::Settings::parse(&settings.to_string()).unwrap() == settings);
        for wrong in ["bind_key_fly=T", "bind_key_brake=Esc", "bind_key_brake=R", "bind_wheel_brake=AxisQ-"] {
            assert!(crate::input::Settings::parse(wrong).is_err(), "{wrong}");
        }
    }

    /// The owner's condition for row 406: the question neither hears the
    /// press that opened it nor lets the answer reach the menu.
    #[test]
    fn a_capture_waits_for_release_before_and_after() {
        let held = |k: KeyCode, new: bool| Raw { held: true, keys: if new { vec![k] } else { vec![] }, ..default() };
        let mut capture = Capture::new(Class::Key, Action::GearUp);
        assert_eq!(capture.step(&held(KeyCode::Enter, true), 0.1), Heard::Nothing, "the opening press");
        assert_eq!(capture.step(&Raw::default(), 0.1), Heard::Nothing);
        assert_eq!(capture.step(&held(KeyCode::KeyR, true), 0.1), Heard::Nothing);
        assert!(capture.refused, "R restarts the race");
        assert_eq!(capture.step(&held(KeyCode::ArrowDown, true), 0.1), Heard::Bound(key(KeyCode::ArrowDown)));
        assert_eq!(capture.step(&held(KeyCode::ArrowDown, false), 0.1), Heard::Nothing, "still held");
        assert_eq!(capture.step(&Raw::default(), 0.1), Heard::Done);

        let mut capture = Capture::new(Class::Key, Action::GearUp);
        capture.step(&Raw::default(), 0.);
        assert_eq!(capture.step(&Raw { held: true, cancel: true, keys: vec![KeyCode::Escape], ..default() }, 0.1), Heard::Nothing);
        assert_eq!(capture.step(&Raw::default(), 0.1), Heard::Done, "Escape gives up");
        let mut capture = Capture::new(Class::Pad, Action::GearUp);
        capture.step(&Raw::default(), 0.);
        assert_eq!(capture.step(&Raw::default(), WAIT + 1.), Heard::Nothing);
        assert_eq!(capture.step(&Raw::default(), 0.1), Heard::Done, "so does waiting");
    }

    #[test]
    fn wheel_axes_are_read_from_their_rest() {
        let axes = |steer: f32, pedal: f32| {
            let mut axes = [None; 8];
            (axes[0], axes[5]) = (Some(steer), Some(pedal));
            Raw { wheel_axes: axes, ..default() }
        };
        let hear = |raw: Raw| {
            let mut capture = Capture::new(Class::Wheel, Action::Brake);
            capture.step(&axes(0.5, 1.), 0.);
            capture.step(&raw, 0.1)
        };
        let bound = |axis, kind| Heard::Bound(Bound { source: Source::WheelAxis(axis), kind });
        assert_eq!(hear(axes(0.5, 0.2)), bound(5, CalibrationType::UniNegative));
        assert_eq!(hear(axes(0.8, 1.)), bound(0, CalibrationType::BiUpper));
        assert_eq!(hear(axes(0.2, 1.)), bound(0, CalibrationType::BiLower));
        assert_eq!(hear(axes(0.55, 0.9)), Heard::Nothing);
    }
}
