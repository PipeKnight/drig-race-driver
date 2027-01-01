//! Original input path for every device ([research](../../../docs/PLATFORMS_AND_INPUT_RESEARCH.md)
//! sections 4 to 6): device sources feed the original action layer (per-binding
//! calibration AD9AD0/AD9A80, action value = maximum over bindings, B7C120),
//! and the human record 827D10 turns the actions into the simulation's
//! `Controls` and gear requests. One-shot gear edges go through a queue filled
//! once per frame in `PreUpdate` and drained one event per fixed tick.
use bevy::input::{
    InputSystems,
    gamepad::{
        AxisSettings, ButtonAxisSettings, Gamepad, GamepadAxis, GamepadButton, GamepadSettings,
    },
};
use bevy::prelude::*;

/// Android's system Back key (`KEYCODE_BACK` = 4), as winit would report it
/// (no physical key: an unidentified Android key code). GameActivity's text
/// input listener takes key events before winit, so `PadBridge.systemKey`
/// takes Back from every non-pad device and android_pad.rs sends it as this
/// key; Android's own Back (finish the activity) never runs and the game
/// decides (row 159, F1027).
pub const ANDROID_BACK: KeyCode = KeyCode::Unidentified(bevy::input::keyboard::NativeKeyCode::Android(4));
use grid_formats::action_map::{self, CalibrationType};
use grid_tools::source_vehicle::{
    Controls,
    assists::{Assists, Input, Shift},
};
use std::collections::VecDeque;

pub const HELP: &str = "--input SPEC: controller settings, comma-separated: device=auto|keyboard|pad|wheel (keyboard and pad: assisted steering; wheel: unassisted, like the original's input/device_type), steering_deadzone/steering_saturation, accelerate_deadzone/accelerate_saturation, brake_deadzone/brake_saturation 0..1 (original Advanced Controls overrides; default: the preset's values). The same keys go in an [input] section of the --assists-file. A gamepad uses the original XInput pad preset read from ActionMap/actionMapPreset4.xml of the game folder. Phone controls (docs/ANDROID.md): touch=auto|on|off (auto: on with a touch screen), tilt=on|off, tilt_max_angle=5..90 degrees (30), tilt_neutral=auto|-90..90 degrees, tilt_smoothing=0..1 s (0.05).";

/// The 23 in-game actions of table 0xE4DEE8, in id order, then the
/// original's menu actions used by the pause menu (preset `<!-- Menu Actions -->`)
/// and the replay actions (`<!-- Replay Actions -->`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Accelerate,
    Brake,
    Handbrake,
    SteerLeft,
    SteerRight,
    ChangeView,
    GearUp,
    GearDown,
    LookLeft,
    LookRight,
    LookUp,
    LookDown,
    LookBack,
    Pause,
    Boost,
    InstantReplay,
    Gear1,
    Gear2,
    Gear3,
    Gear4,
    Gear5,
    Gear6,
    GearReverse,
    MenuLeft,
    MenuRight,
    MenuUp,
    MenuDown,
    MenuSelect,
    MenuBack,
    MenuButton3,
    MenuButton4,
    ReplayRewind,
    ReplayFastForward,
    ReplayPause,
    ReplayNextCamera,
    ReplayPrevCamera,
    ReplayNextLap,
    ReplayPreviousLap,
    ReplayExit,
    ReplayJumpIn,
    // AUTHORED: the original's replay slow motion and frame step modes have
    // no shipped binding (docs/REPLAY.md 2.4).
    ReplaySlowMotion,
    ReplayStepBack,
    ReplayStepForward,
    /// Bound to S by the shipped presets and read by nothing there; here it
    /// saves the race replay (replay/save.rs).
    ReplaySave,
    /// AUTHORED: the start and the end of the part to save (replay/clip.rs).
    ReplayClipStart,
    ReplayClipEnd,
    // The front-end camera's stick spring (camera_spring.rs): ids 0x2B..0x2E
    // of the shipped presets, read by 0x47F660 [D].
    FeViewTweakLeft,
    FeViewTweakRight,
    FeViewTweakUp,
    FeViewTweakDown,
    /// The overlay's `button6`, the designers' free view.
    MenuButton6,
}

pub const ACTIONS: usize = 51;

const ALL: [Action; ACTIONS] = {
    use Action::*;
    [
        Accelerate,
        Brake,
        Handbrake,
        SteerLeft,
        SteerRight,
        ChangeView,
        GearUp,
        GearDown,
        LookLeft,
        LookRight,
        LookUp,
        LookDown,
        LookBack,
        Pause,
        Boost,
        InstantReplay,
        Gear1,
        Gear2,
        Gear3,
        Gear4,
        Gear5,
        Gear6,
        GearReverse,
        MenuLeft,
        MenuRight,
        MenuUp,
        MenuDown,
        MenuSelect,
        MenuBack,
        MenuButton3,
        MenuButton4,
        ReplayRewind,
        ReplayFastForward,
        ReplayPause,
        ReplayNextCamera,
        ReplayPrevCamera,
        ReplayNextLap,
        ReplayPreviousLap,
        ReplayExit,
        ReplayJumpIn,
        ReplaySlowMotion,
        ReplayStepBack,
        ReplayStepForward,
        ReplaySave,
        ReplayClipStart,
        ReplayClipEnd,
        FeViewTweakLeft,
        FeViewTweakRight,
        FeViewTweakUp,
        FeViewTweakDown,
        MenuButton6,
    ]
};

/// `actionName` strings of the shipped presets, in id order.
const NAMES: [&str; ACTIONS] = [
    "Accelerate",
    "Brake",
    "Hand Brake",
    "Steer Left",
    "Steer Right",
    "Change View",
    "Gear Up",
    "Gear Down",
    "Look Left",
    "Look Right",
    "Look Up",
    "Look Down",
    "Look Back",
    "Pause",
    "Boost",
    "Instant Replay",
    "Gear 1",
    "Gear 2",
    "Gear 3",
    "Gear 4",
    "Gear 5",
    "Gear 6",
    "Gear Reverse",
    "Menu Left",
    "Menu Right",
    "Menu Up",
    "Menu Down",
    "Menu Select",
    "Menu Back",
    "Menu Button3",
    "Menu Button4",
    "Replay Rewind",
    "Replay Fast Forward",
    "Replay Pause",
    "Replay Next Camera",
    "Replay Prev Camera",
    "Replay Next Lap",
    "Replay Previous Lap",
    "Replay Exit",
    "Replay Jump In",
    "Replay Slow Motion",
    "Replay Step Back",
    "Replay Step Forward",
    "Replay Save",
    "Replay Clip Start",
    "Replay Clip End",
    "Fe View Tweak Left",
    "Fe View Tweak Right",
    "Fe View Tweak Up",
    "Fe View Tweak Down",
    "Temp Left Shoulder",
];

impl Action {
    pub fn from_name(name: &str) -> Option<Self> {
        NAMES.iter().position(|n| *n == name).map(|i| ALL[i])
    }
}

/// Calibration block `{type, deadZone, saturation, threshold, scale, lo, hi,
/// invert}`. All arithmetic is single precision SSE in the original.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Calibration {
    pub kind: CalibrationType,
    pub dead_zone: f32,
    pub saturation: f32,
    pub threshold: f32,
    scale: f32,
    lo: f32,
    hi: f32,
    invert: bool,
}

impl Default for Calibration {
    /// Binding constructor 8400B0: uniDirectionalPositive, dead zone 0.2,
    /// saturation 0.8, threshold 0.5; preset attributes override these.
    fn default() -> Self {
        Self::new(CalibrationType::UniPositive, 0.2, 0.8, 0.5)
    }
}

impl Calibration {
    /// AD9AD0: the active range [lo, hi] and inversion from the type.
    pub fn new(kind: CalibrationType, dead_zone: f32, saturation: f32, threshold: f32) -> Self {
        let (dz, sat) = (dead_zone, saturation);
        let (lo, hi, invert) = match kind {
            CalibrationType::UniPositive => (dz, sat, false),
            CalibrationType::UniNegative => (1. - sat, 1. - dz, true),
            CalibrationType::BiUpper => (dz * 0.5 + 0.5, sat * 0.5 + 0.5, false),
            CalibrationType::BiLower => ((1. - sat) * 0.5, (1. - dz) * 0.5, true),
        };
        Self {
            kind,
            dead_zone,
            saturation,
            threshold,
            scale: 1. / (hi - lo),
            lo,
            hi,
            invert,
        }
    }

    /// AD9A80: linear between the dead zone and the saturation, no curve.
    pub fn value(&self, raw: f32) -> f32 {
        let mut x = raw;
        if self.lo > x {
            x = self.lo;
        }
        if x > self.hi {
            x = self.hi;
        }
        let v = (x - self.lo) * self.scale;
        if self.invert { 1. - v } else { v }
    }

    /// B7C120: a binding without a live source reads raw 0 for the
    /// unidirectional types and 0.5 for the bidirectional ones.
    fn idle(&self) -> f32 {
        match self.kind {
            CalibrationType::UniPositive | CalibrationType::UniNegative => 0.,
            CalibrationType::BiUpper | CalibrationType::BiLower => 0.5,
        }
    }
}

/// A device input normalised to [0, 1], centred axes at 0.5 like the
/// original's DirectInput 0..65535 / 65536 and XInput thumbs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Key(KeyCode),
    PadButton(GamepadButton),
    PadAxis(GamepadAxis),
    /// `unmapped` in a preset: a binding that never has a live source.
    Unmapped,
    /// AUTHORED phone controls (P11): an on-screen touch zone, 0 to 1.
    Touch(crate::touch_controls::Button),
    /// AUTHORED phone tilt as a bi-axis raw value (0.5 + 0.5 tilt).
    TouchSteer,
    /// The DirectInput wheel (`win_con_di_*`, force_feedback/windows.rs): an axis in record order
    /// X, Y, Z, Rx, Ry, Rz, Slider0, Slider1 (raw/65536), a button, or a POV 0 direction (up,
    /// right, down, left) read as a button.
    #[cfg_attr(not(windows), allow(dead_code))]
    WheelAxis(u8),
    #[cfg_attr(not(windows), allow(dead_code))]
    WheelButton(u8),
    #[cfg_attr(not(windows), allow(dead_code))]
    WheelPov(u8),
}

impl Source {
    /// A DirectInput wheel source, gated by [`Actions::arm_wheel`].
    fn is_wheel(self) -> bool {
        matches!(self, Source::WheelAxis(_) | Source::WheelButton(_) | Source::WheelPov(_))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Binding {
    pub source: Source,
    pub calibration: Calibration,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ActionMap {
    bindings: [Vec<Binding>; ACTIONS],
}

impl Default for ActionMap {
    fn default() -> Self {
        Self {
            bindings: std::array::from_fn(|_| Vec::new()),
        }
    }
}

impl ActionMap {
    pub fn bind(&mut self, action: Action, source: Source, calibration: Calibration) {
        self.bindings[action as usize].push(Binding {
            source,
            calibration,
        });
    }

    /// `action`'s bindings (bindings.rs).
    pub fn of(&self, action: Action) -> &[Binding] {
        &self.bindings[action as usize]
    }

    pub fn of_mut(&mut self, action: Action) -> &mut Vec<Binding> {
        &mut self.bindings[action as usize]
    }

    /// The prototype's keyboard keys with the calibrations of the original
    /// keyboard preset 0 (steering uniPos dz 0.2 sat 1, pedals dz 0 sat 1,
    /// the rest constructor defaults). WASD are AUTHORED aliases; A steers, so
    /// Gear Up moves from A to X. C changes the view and End looks back as in
    /// the original (F349; C looked back before); Delete and PageDown look left
    /// and right (preset 0). Pause is Escape as in the
    /// original, with P kept as before. The menu keys are preset 0's: arrows
    /// and numpad 4/6/8/2, Enter, Escape, Ctrl (Button3), Shift (Button4). The phone's
    /// system Back key ([`ANDROID_BACK`]) is a second Escape: Pause, Menu
    /// Back and Replay Exit, so every screen's one-step-back works by it.
    pub fn keyboard() -> Self {
        use Action::*;
        let pedal = Calibration::new(CalibrationType::UniPositive, 0., 1., 0.5);
        let steer = Calibration::new(CalibrationType::UniPositive, 0.2, 1., 0.5);
        let button = Calibration::default();
        let mut map = Self::default();
        for (action, keys, calibration) in [
            (Accelerate, &[KeyCode::ArrowUp, KeyCode::KeyW][..], pedal),
            (Brake, &[KeyCode::ArrowDown, KeyCode::KeyS], pedal),
            (Handbrake, &[KeyCode::Space], button),
            (SteerLeft, &[KeyCode::ArrowLeft, KeyCode::KeyA], steer),
            (SteerRight, &[KeyCode::ArrowRight, KeyCode::KeyD], steer),
            (GearUp, &[KeyCode::KeyX], button),
            (GearDown, &[KeyCode::KeyZ], button),
            (ChangeView, &[KeyCode::KeyC], button),
            (LookBack, &[KeyCode::End], button),
            (LookLeft, &[KeyCode::Delete], button),
            (LookRight, &[KeyCode::PageDown], button),
            (Pause, &[KeyCode::Escape, KeyCode::KeyP, ANDROID_BACK], button),
            (MenuLeft, &[KeyCode::ArrowLeft, KeyCode::Numpad4], button),
            (MenuRight, &[KeyCode::ArrowRight, KeyCode::Numpad6], button),
            (MenuUp, &[KeyCode::ArrowUp, KeyCode::Numpad8], button),
            (MenuDown, &[KeyCode::ArrowDown, KeyCode::Numpad2], button),
            (MenuSelect, &[KeyCode::Enter, KeyCode::NumpadEnter], button),
            (MenuBack, &[KeyCode::Escape, ANDROID_BACK], button),
            // Preset 0's Instant Replay and `<!-- Replay Actions -->` keys
            // (docs/REPLAY.md); Replay Jump In is Flashback
            // (docs/FLASHBACK.md).
            (InstantReplay, &[KeyCode::Enter], button),
            (ReplayRewind, &[KeyCode::F2], button),
            (ReplayFastForward, &[KeyCode::F3], button),
            (ReplayPause, &[KeyCode::F1], button),
            (ReplayNextCamera, &[KeyCode::F8], button),
            (ReplayPrevCamera, &[KeyCode::F7], button),
            (ReplayNextLap, &[KeyCode::F5], button),
            (ReplayPreviousLap, &[KeyCode::F4], button),
            (ReplayExit, &[KeyCode::Escape, ANDROID_BACK], button),
            (ReplaySave, &[KeyCode::KeyS], button),
            (ReplayClipStart, &[KeyCode::KeyI], button),
            (ReplayClipEnd, &[KeyCode::KeyO], button),
            (ReplayJumpIn, &[KeyCode::F12], button),
            // AUTHORED (no shipped key): slow motion and frame step.
            (ReplaySlowMotion, &[KeyCode::F6], button),
            (ReplayStepBack, &[KeyCode::Comma], button),
            (ReplayStepForward, &[KeyCode::Period], button),
            (
                MenuButton3,
                &[KeyCode::ControlLeft, KeyCode::ControlRight],
                button,
            ),
            (MenuButton4, &[KeyCode::ShiftLeft, KeyCode::ShiftRight], button),
            (MenuButton6, &[KeyCode::F1], button),
        ] {
            for key in keys {
                map.bind(action, Source::Key(*key), calibration);
            }
        }
        map
    }

    /// The pad bindings of a shipped preset: every `Axis` of the preset's own
    /// device for the 23 in-game actions and the menu actions. Keyboard entries in pad presets
    /// (Escape, B, Return) are left to the prototype's keyboard map. Returns
    /// the unknown axis names, which become unmapped bindings.
    pub fn pad(preset: &action_map::ActionMap) -> (Self, Vec<String>) {
        let mut map = Self::default();
        let mut unknown = Vec::new();
        for action in &preset.actions {
            let Some(id) = Action::from_name(&action.name) else {
                continue;
            };
            for axis in action
                .axes
                .iter()
                .filter(|a| a.device_name == preset.device_type)
            {
                let source = match axis.axis_name.as_str() {
                    "unmapped" => Source::Unmapped,
                    name => xinput_source(name).unwrap_or_else(|| {
                        unknown.push(name.to_owned());
                        Source::Unmapped
                    }),
                };
                let base = Calibration::default();
                map.bind(
                    id,
                    source,
                    Calibration::new(
                        axis.calibration,
                        axis.dead_zone.unwrap_or(base.dead_zone),
                        axis.saturation.unwrap_or(base.saturation),
                        axis.threshold.unwrap_or(base.threshold),
                    ),
                );
            }
        }
        // AUTHORED: free in a replay, where the preset rewinds with left and right.
        map.bind(Action::ReplayClipStart, Source::PadButton(GamepadButton::DPadUp), Calibration::default());
        map.bind(Action::ReplayClipEnd, Source::PadButton(GamepadButton::DPadDown), Calibration::default());
        (map, unknown)
    }

    /// The bindings of an original wheel preset (actionMapPreset1/2/3/5: G25, MOMO, DFP, RGT):
    /// every `Axis` of the preset's device. Returns the unknown axis names.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn wheel(preset: &action_map::ActionMap) -> (Self, Vec<String>) {
        let mut map = Self::default();
        let mut unknown = Vec::new();
        for action in &preset.actions {
            let Some(id) = Action::from_name(&action.name) else {
                continue;
            };
            for axis in action.axes.iter().filter(|a| a.device_name == preset.device_type) {
                let source = match axis.axis_name.as_str() {
                    "unmapped" => Source::Unmapped,
                    name => dinput_source(name).unwrap_or_else(|| {
                        unknown.push(name.to_owned());
                        Source::Unmapped
                    }),
                };
                let base = Calibration::default();
                map.bind(
                    id,
                    source,
                    Calibration::new(
                        axis.calibration,
                        axis.dead_zone.unwrap_or(base.dead_zone),
                        axis.saturation.unwrap_or(base.saturation),
                        axis.threshold.unwrap_or(base.threshold),
                    ),
                );
            }
        }
        (map, unknown)
    }

    /// AUTHORED wheel preset for a wheel none of the original presets names (the original has no
    /// fallback, 83A130). Laid out like the G25 preset: X steering biLower/biUpper dz 0 sat 1,
    /// separate pedals uniNegative dz 0 sat 1 (uniPositive with `wheel_pedals=normal`), Gear
    /// Up/Down, Handbrake and Change View on buttons; axes and buttons are settings. Only axes the
    /// device has are bound: an unbound uniNegative pedal would read full (B7C120's idle 0).
    /// Optional, unbound by default: an H-pattern shifter's Gear 1..6 and Reverse buttons (the G25
    /// preset's buttons 8..14 layout; button numbers differ by device) and a handbrake axis
    /// (uniPositive, or uniNegative when inverted, threshold 0.5 like the original's digital
    /// handbrake, read as Hand Brake > 0.5 by 827D10) on top of the handbrake button.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn generic_wheel(w: &WheelKeys, has_axis: impl Fn(u8) -> bool) -> (Self, Vec<String>) {
        use Action::*;
        let mut map = Self::default();
        let mut missing = Vec::new();
        let full = |kind| Calibration::new(kind, 0., 1., 0.5);
        let pedal = full(if w.pedals_inverted() {
            CalibrationType::UniNegative
        } else {
            CalibrationType::UniPositive
        });
        let handbrake = w.handbrake_axis.map(|(axis, inverted)| {
            let kind = if inverted { CalibrationType::UniNegative } else { CalibrationType::UniPositive };
            (Handbrake, axis, full(kind))
        });
        for (action, axis, calibration) in [
            (SteerLeft, 0, full(CalibrationType::BiLower)),
            (SteerRight, 0, full(CalibrationType::BiUpper)),
            (Accelerate, w.accelerate(), pedal),
            (Brake, w.brake(), pedal),
        ]
        .into_iter()
        .chain(handbrake)
        {
            if has_axis(axis) {
                map.bind(action, Source::WheelAxis(axis), calibration);
            } else {
                missing.push(format!("axis{}", WHEEL_AXES[usize::from(axis)]));
            }
        }
        let button = Calibration::default();
        for (action, b) in [
            (GearUp, w.gear_up()),
            (GearDown, w.gear_down()),
            (Handbrake, w.handbrake()),
            (ChangeView, w.view()),
        ] {
            map.bind(action, Source::WheelButton(b), button);
        }
        for (action, b) in [Gear1, Gear2, Gear3, Gear4, Gear5, Gear6, GearReverse].into_iter().zip(w.gears) {
            if let Some(b) = b {
                map.bind(action, Source::WheelButton(b), button);
            }
        }
        (map, missing)
    }

    /// AUTHORED phone controls (P11). Button zones act as keys with the
    /// constructor's default calibrations. The pedal zones give 0 to 1 like a
    /// pad's triggers, with the keyboard preset's calibration (uniPos dz 0
    /// sat 1), so the whole range of a finger's place on them counts. Tilt,
    /// drag and the virtual stick are one bi-axis source like the pad stick:
    /// biLower/biUpper with dz 0.05 and sat 1, the values 4CC630 sets for
    /// steering on controller types 1-3; the Advanced Controls overrides
    /// apply on top. A replay's buttons are actions of its own.
    pub fn touch(steering: crate::touch_controls::Steering) -> Self {
        use crate::touch_controls::{Button as B, Steering};
        use Action::*;
        let pedal = Calibration::new(CalibrationType::UniPositive, 0., 1., 0.5);
        let button = Calibration::default();
        let mut map = Self::default();
        for (action, b, calibration) in [
            (Accelerate, B::Throttle, pedal),
            (Brake, B::Brake, pedal),
            (Handbrake, B::Handbrake, button),
            (SteerLeft, B::SteerLeft, button),
            (SteerRight, B::SteerRight, button),
            (GearUp, B::GearUp, button),
            (GearDown, B::GearDown, button),
            (Pause, B::Pause, button),
            (LookBack, B::LookBack, button),
            (ChangeView, B::ChangeView, button),
            (MenuUp, B::MenuUp, button),
            (MenuDown, B::MenuDown, button),
            (MenuLeft, B::MenuLeft, button),
            (MenuRight, B::MenuRight, button),
            (MenuSelect, B::MenuSelect, button),
            (MenuBack, B::MenuBack, button),
            (ReplayExit, B::ReplayBack, button),
            (ReplayRewind, B::ReplayRewind, button),
            (ReplayFastForward, B::ReplayForward, button),
            (ReplayPreviousLap, B::ReplayLapBack, button),
            (ReplayNextLap, B::ReplayLapNext, button),
            (ReplayNextCamera, B::ReplayView, button),
            (ReplayPause, B::ReplayPause, button),
            (ReplaySlowMotion, B::ReplaySlow, button),
            (ReplayJumpIn, B::ReplayFlashback, button),
            (ReplayClipStart, B::ReplayClipStart, button),
            (ReplayClipEnd, B::ReplayClipEnd, button),
            (ReplaySave, B::ReplaySave, button),
        ] {
            map.bind(action, Source::Touch(b), calibration);
        }
        if steering != Steering::Buttons {
            map.bind(
                SteerLeft,
                Source::TouchSteer,
                Calibration::new(CalibrationType::BiLower, 0.05, 1., 0.5),
            );
            map.bind(
                SteerRight,
                Source::TouchSteer,
                Calibration::new(CalibrationType::BiUpper, 0.05, 1., 0.5),
            );
        }
        map
    }

    pub fn extend(&mut self, other: &ActionMap) {
        for (mine, theirs) in self.bindings.iter_mut().zip(&other.bindings) {
            mine.extend_from_slice(theirs);
        }
    }

    /// 81CD30 with type 4 (keep) and threshold -1 (keep): new dead zone
    /// and/or saturation for every binding of one action, recalibrated.
    pub fn calibrate(&mut self, action: Action, tune: Tune) -> Result<(), String> {
        if tune.dead_zone.is_none() && tune.saturation.is_none() {
            return Ok(());
        }
        for binding in &mut self.bindings[action as usize] {
            let c = binding.calibration;
            let dz = tune.dead_zone.unwrap_or(c.dead_zone);
            let sat = tune.saturation.unwrap_or(c.saturation);
            if dz >= sat {
                return Err(format!(
                    "{} dead zone {dz} must be below its saturation {sat}",
                    NAMES[action as usize]
                ));
            }
            binding.calibration = Calibration::new(c.kind, dz, sat, c.threshold);
        }
        Ok(())
    }
}

/// DirectInput `win_con_di_*` names onto the wheel record.
#[cfg_attr(not(windows), allow(dead_code))]
fn dinput_source(name: &str) -> Option<Source> {
    let name = name.strip_prefix("win_con_di_")?;
    if let Some(n) = name.strip_prefix("button") {
        return n.parse::<u8>().ok().filter(|n| *n < 64).map(Source::WheelButton);
    }
    match name.strip_prefix("axis")? {
        "DPad0up" => Some(Source::WheelPov(0)),
        "DPad0right" => Some(Source::WheelPov(1)),
        "DPad0down" => Some(Source::WheelPov(2)),
        "DPad0left" => Some(Source::WheelPov(3)),
        a => wheel_axis(a).map(Source::WheelAxis),
    }
}

/// The wheel record's axes, in `win_con_di_axis*` spelling.
pub const WHEEL_AXES: [&str; 8] = ["X", "Y", "Z", "Rx", "Ry", "Rz", "Slider0", "Slider1"];

fn wheel_axis(name: &str) -> Option<u8> {
    WHEEL_AXES.iter().position(|n| n.eq_ignore_ascii_case(name)).map(|i| i as u8)
}

/// A wheel source's raw value from the device state; `None` for an axis the device lacks.
#[cfg(windows)]
pub fn wheel_raw(state: &crate::force_feedback::windows::WheelState, source: Source) -> Option<f32> {
    match source {
        Source::WheelAxis(i) => state.axes.get(usize::from(i)).copied().flatten(),
        Source::WheelButton(b) => Some(f32::from(u8::from(state.buttons >> b & 1 != 0))),
        Source::WheelPov(d) => {
            // Hundredths of a degree clockwise from up; the low word 0xFFFF is centred.
            let pov = state.pov[0];
            let held = pov & 0xFFFF != 0xFFFF && {
                let centre = u32::from(d) * 9000;
                let off = (pov % 36000 + 36000 - centre) % 36000;
                !(6750..=36000 - 6750).contains(&off)
            };
            Some(f32::from(u8::from(held)))
        }
        _ => None,
    }
}

/// XInput `win_con_xi_*` names onto Bevy's gamepad layout (gilrs maps known
/// pads onto the Xbox layout).
fn xinput_source(name: &str) -> Option<Source> {
    use GamepadAxis as A;
    use GamepadButton as B;
    let button = |b| Some(Source::PadButton(b));
    match name.strip_prefix("win_con_xi_")? {
        "analogLeftStickX" => Some(Source::PadAxis(A::LeftStickX)),
        "analogLeftStickY" => Some(Source::PadAxis(A::LeftStickY)),
        "analogRightStickX" => Some(Source::PadAxis(A::RightStickX)),
        "analogRightStickY" => Some(Source::PadAxis(A::RightStickY)),
        "buttonLeftTrigger" => button(B::LeftTrigger2),
        "buttonRightTrigger" => button(B::RightTrigger2),
        "buttonLeftShoulder" => button(B::LeftTrigger),
        "buttonRightShoulder" => button(B::RightTrigger),
        "buttonA" => button(B::South),
        "buttonB" => button(B::East),
        "buttonX" => button(B::West),
        "buttonY" => button(B::North),
        "buttonStart" => button(B::Start),
        "buttonBack" => button(B::Select),
        "buttonLeftStick" => button(B::LeftThumb),
        "buttonRightStick" => button(B::RightThumb),
        "buttonDPadUp" => button(B::DPadUp),
        "buttonDPadDown" => button(B::DPadDown),
        "buttonDPadLeft" => button(B::DPadLeft),
        "buttonDPadRight" => button(B::DPadRight),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct State {
    value: f32,
    down: bool,
    pressed: bool,
}

/// A wheel binding below this calibrated value counts as released for [`Actions::arm_wheel`].
#[cfg_attr(not(windows), allow(dead_code))] // The DirectInput wheel only.
const WHEEL_NEUTRAL: f32 = 0.25;

/// What [`Actions::arm_wheel`] changed.
#[cfg_attr(not(windows), allow(dead_code))] // The DirectInput wheel only.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WheelArm {
    /// The sample was lost: the wheel's bindings read released.
    Lost,
    /// A live frame with a pedal, button or POV held: still released, waiting for neutral.
    Held,
    /// A live neutral frame: the wheel drives again.
    Armed,
}

/// Action values of the current frame, latched for every fixed tick in it.
#[derive(Resource, Clone, Debug, PartialEq)]
pub struct Actions {
    map: ActionMap,
    /// Which connected gamepads may drive.
    pads: Pads,
    state: [State; ACTIONS],
    menu_down: [u16; 3],
    menu_device: MenuDevice,
    /// A DirectInput wheel is bound (its sources read the device thread's state).
    wheel: bool,
    /// The wheel's bindings drive ([`Actions::arm_wheel`]); false until a live neutral frame.
    #[cfg_attr(not(windows), allow(dead_code))] // The DirectInput wheel only.
    wheel_armed: bool,
    /// A live but held frame blocked the rearm (logged once per wait).
    #[cfg_attr(not(windows), allow(dead_code))] // The DirectInput wheel only.
    wheel_held: bool,
    /// `wheel_trace=on`: log the wheel's axes and buttons when they change.
    #[cfg_attr(not(windows), allow(dead_code))]
    trace: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum MenuDevice {
    #[default]
    Keyboard,
    Gamepad,
    Mouse,
    Touch,
}

impl Actions {
    pub fn new(map: ActionMap, pads: Pads) -> Self {
        Self {
            map,
            pads,
            state: [State::default(); ACTIONS],
            menu_down: [0; 3],
            menu_device: MenuDevice::Keyboard,
            wheel: false,
            wheel_armed: false,
            wheel_held: false,
            trace: false,
        }
    }

    /// Whether a DirectInput wheel drives (the device class of `device=auto`).
    pub fn wheel(&self) -> bool {
        self.wheel
    }

    /// B7C120 for every action: the value is the maximum over the bindings
    /// (starting at 0), "down" is any binding at or above its threshold, and
    /// the pressed edge is down now but not on the previous update. The game
    /// reads through [`Actions::update_with`]; this form is for the tests.
    #[cfg(test)]
    pub fn update(&mut self, raw: impl Fn(Source) -> Option<f32>) {
        self.update_with(raw, true);
    }

    /// [`Actions::update`]; with `wheel` false the wheel's bindings are skipped (they contribute
    /// nothing: value 0, not down, no edge), so a lost or not yet neutral wheel reads released
    /// instead of B7C120's idle raw, which is full for an inverted pedal.
    fn update_with(&mut self, raw: impl Fn(Source) -> Option<f32>, wheel: bool) {
        let mut menu_down = [0; 3];
        // The menu's actions and the one that opens the pause menu.
        let menu = |index: usize| match index {
            i if i == Action::Pause as usize => Some(15),
            i if i == Action::MenuButton6 as usize => Some(14),
            i => i.checked_sub(Action::MenuLeft as usize).filter(|_| i <= Action::MenuButton4 as usize),
        };
        for (index, (bindings, state)) in self.map.bindings.iter().zip(&mut self.state).enumerate() {
            let mut value = 0f32;
            let mut down = false;
            for binding in bindings.iter().filter(|b| wheel || !b.source.is_wheel()) {
                let c = &binding.calibration;
                let sample = raw(binding.source);
                let v = c.value(sample.unwrap_or_else(|| c.idle()));
                down |= c.threshold <= v;
                if sample.is_some()
                    && c.threshold <= v
                    && let Some(bit) = menu(index)
                {
                    let device = match binding.source {
                        // A phone's system Back is no keyboard.
                        Source::Key(ANDROID_BACK) => Some(2),
                        Source::Key(_) => Some(0),
                        Source::PadButton(_) | Source::PadAxis(_) => Some(1),
                        Source::Touch(_) => Some(2),
                        _ => None,
                    };
                    if let Some(device) = device {
                        menu_down[device] |= 1 << bit;
                    }
                }
                if value < v {
                    value = v;
                }
            }
            *state = State {
                value,
                down,
                pressed: down && !state.down,
            };
        }
        // Compare per-device edges before merging bindings. A held key
        // must not mask a newly pressed pad button for the same action.
        let new: [bool; 3] = std::array::from_fn(|i| menu_down[i] & !self.menu_down[i] != 0);
        match new {
            [true, false, false] => self.menu_device = MenuDevice::Keyboard,
            [false, true, false] => self.menu_device = MenuDevice::Gamepad,
            [false, false, true] => self.menu_device = MenuDevice::Touch,
            _ => {}
        }
        self.menu_down = menu_down;
    }

    pub(crate) fn menu_device(&self) -> MenuDevice {
        self.menu_device
    }

    /// The pointer used a menu (menu_panel.rs), or a script plays a pad; a key or pad button takes
    /// the prompts back.
    pub(crate) fn point_menu(&mut self, device: MenuDevice) {
        self.menu_device = device;
    }

    /// AUTHORED wheel loss handling (the original keeps reading a lost device's last state): with
    /// no live sample (`live` false: before the first poll or after a failed one) the wheel's
    /// bindings disarm; they rearm on the first live frame in which every wheel binding with a
    /// sample, steering aside, reads below [`WHEEL_NEUTRAL`]: pedals and handbrake released, no
    /// button or POV direction held. Steering is a position, not a command, so any angle rearms.
    /// A gear button held through a reconnect therefore never shifts, and a pedal held through it
    /// counts only after it was released once. Returns what changed, for the log.
    #[cfg_attr(not(windows), allow(dead_code))] // The DirectInput wheel only.
    pub(crate) fn arm_wheel(&mut self, live: bool, raw: impl Fn(Source) -> Option<f32>) -> Option<WheelArm> {
        if !live {
            self.wheel_held = false;
            return std::mem::take(&mut self.wheel_armed).then_some(WheelArm::Lost);
        }
        if self.wheel_armed {
            return None;
        }
        let steering = [Action::SteerLeft as usize, Action::SteerRight as usize];
        let held = self
            .map
            .bindings
            .iter()
            .enumerate()
            .filter(|(i, _)| !steering.contains(i))
            .flat_map(|(_, b)| b)
            .filter(|b| b.source.is_wheel())
            .any(|b| raw(b.source).is_some_and(|r| WHEEL_NEUTRAL <= b.calibration.value(r)));
        if held {
            return (!std::mem::replace(&mut self.wheel_held, true)).then_some(WheelArm::Held);
        }
        self.wheel_armed = true;
        self.wheel_held = false;
        Some(WheelArm::Armed)
    }

    pub fn value(&self, action: Action) -> f32 {
        self.state[action as usize].value
    }

    pub fn down(&self, action: Action) -> bool {
        self.state[action as usize].down
    }

    pub fn pressed(&self, action: Action) -> bool {
        self.state[action as usize].pressed
    }

    /// Holds `action` down in this update on top of its bindings
    /// (diagnostics `camera_presses`); `was_down` is its state before it.
    fn hold(&mut self, action: Action, was_down: bool) {
        let state = &mut self.state[action as usize];
        state.pressed = !was_down;
        state.down = true;
        state.value = state.value.max(1.);
    }

    /// The front-end camera stick of 0x47F660 [D]: `[Right − Left, Up −
    /// Down]` of the Fe View Tweak actions (camera_spring.rs).
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn fe_view_tweak(&self) -> [f32; 2] {
        [
            self.value(Action::FeViewTweakRight) - self.value(Action::FeViewTweakLeft),
            self.value(Action::FeViewTweakUp) - self.value(Action::FeViewTweakDown),
        ]
    }

    /// 827D10 human record: accel and brake clamped to [0, 1], handbrake
    /// above 0.5, steering s = SteerR - SteerL. The port's command is
    /// positive toward the left, so it receives SteerL - SteerR (-s).
    /// The first binding's calibration of `action` (Advanced Controls).
    pub fn calibration(&self, action: Action) -> Option<Calibration> {
        self.map.bindings[action as usize]
            .first()
            .map(|b| b.calibration)
    }

    pub fn map(&self) -> &ActionMap {
        &self.map
    }

    /// Takes `new`'s bindings; what is held stays held, so the press that
    /// changed a setting is not a new one.
    pub fn rebind(&mut self, new: Self) {
        self.map = new.map;
        self.pads = new.pads;
        self.wheel = new.wheel;
        self.trace = new.trace;
    }

    /// [`ActionMap::calibrate`] on the live map (the pause menu's Advanced).
    pub fn calibrate(&mut self, action: Action, tune: Tune) -> Result<(), String> {
        self.map.calibrate(action, tune)
    }

    pub fn controls(&self) -> Controls {
        Controls {
            throttle: self.value(Action::Accelerate).clamp(0., 1.),
            brake: self.value(Action::Brake).clamp(0., 1.),
            steering: self.value(Action::SteerLeft) - self.value(Action::SteerRight),
            handbrake: self.value(Action::Handbrake) > 0.5,
        }
    }

    /// 827D10 gear slots of this update: Gear Up/Down pressed edges, then
    /// the last pressed of Gear 1..6 and Reverse.
    pub fn shifts(&self) -> impl Iterator<Item = Shift> + use<> {
        use Action::*;
        let up = self.pressed(GearUp).then_some(Shift::Up);
        let down = self.pressed(GearDown).then_some(Shift::Down);
        let direct = [Gear1, Gear2, Gear3, Gear4, Gear5, Gear6, GearReverse]
            .into_iter()
            .zip([1, 2, 3, 4, 5, 6, -1])
            .rfind(|(a, _)| self.pressed(*a))
            .map(|(_, g)| Shift::Gear(g));
        [up, down, direct].into_iter().flatten()
    }
}

#[test]
fn menu_hint_follows_new_input_per_device() {
    let mut map = ActionMap::keyboard();
    let pad = Source::PadButton(GamepadButton::South);
    map.bind(Action::MenuSelect, pad, Calibration::default());
    let enter = Source::Key(KeyCode::Enter);
    let mut actions = Actions::new(map, Pads::Any);
    assert_eq!(actions.menu_device(), MenuDevice::Keyboard);
    actions.update(|source| (source == enter).then_some(1.));
    actions.update(|source| (source == enter || source == pad).then_some(1.));
    assert_eq!(actions.menu_device(), MenuDevice::Gamepad);
    assert!(!actions.pressed(Action::MenuSelect));
    actions.update(|source| (source == pad).then_some(1.));
    assert_eq!(actions.menu_device(), MenuDevice::Gamepad);
    actions.update(|source| (source == pad || source == enter).then_some(1.));
    assert_eq!(actions.menu_device(), MenuDevice::Keyboard);
    assert!(!actions.pressed(Action::MenuSelect));
}

/// The first pause menu already names the buttons of the device that opened
/// it: the touch button, the pad's Start or the keyboard; and a phone's Back
/// does not count as a keyboard.
#[test]
fn the_pause_button_sets_the_menu_hints() {
    let mut map = ActionMap::keyboard();
    let touch = Source::Touch(crate::touch_controls::Button::Pause);
    let start = Source::PadButton(GamepadButton::Start);
    map.bind(Action::Pause, touch, Calibration::default());
    map.bind(Action::Pause, start, Calibration::default());
    let mut actions = Actions::new(map, Pads::Any);
    for (source, device) in [
        (touch, MenuDevice::Touch),
        (Source::Key(KeyCode::Escape), MenuDevice::Keyboard),
        (start, MenuDevice::Gamepad),
        (Source::Key(ANDROID_BACK), MenuDevice::Touch),
    ] {
        actions.update(|s| (s == source).then_some(1.));
        assert_eq!(actions.menu_device(), device, "{source:?}");
        actions.update(|_| None);
    }
}

/// One-shot gear requests of the frame, consumed one per fixed tick, so a
/// frame with two ticks shifts once and a frame with none keeps its press.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct ShiftQueue(VecDeque<Shift>);

impl ShiftQueue {
    /// AUTHORED bound: presses beyond it while no tick runs are dropped.
    const CAPACITY: usize = 8;

    pub fn push(&mut self, shift: Shift) {
        if self.0.len() < Self::CAPACITY {
            self.0.push_back(shift);
        }
    }

    pub fn pop(&mut self) -> Option<Shift> {
        self.0.pop_front()
    }
}

/// Bevy gamepad value onto the original raw range: buttons and triggers
/// 0..1 directly, sticks -1..1 to 0.5 + 0.5 x. A connected pad's input that
/// has not reported yet is at rest.
///
/// Y thumbs are flipped (1 - v), so stick up reads low like a DirectInput
/// axis. The original flips them when its device flag +0x94 is set [D]; the
/// shipped pad preset binds Menu Up and Look Up to biDirectionalLower [D], so
/// the flip is taken as the default [I] (Bevy's stick Y is positive up).
fn pad_raw(pad: &Gamepad, source: Source) -> Option<f32> {
    match source {
        Source::PadButton(b) => Some(pad.get(b).unwrap_or(0.).clamp(0., 1.)),
        Source::PadAxis(a @ (GamepadAxis::LeftStickY | GamepadAxis::RightStickY)) => {
            Some(0.5 - 0.5 * pad.get(a).unwrap_or(0.))
        }
        Source::PadAxis(a) => Some(0.5 + 0.5 * pad.get(a).unwrap_or(0.)),
        _ => None,
    }
}

/// Gamepads the pad preset may read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pads {
    Off,
    /// Devices that look like gamepads (see [`recognised`]).
    Recognised,
    /// Every connected device (`device=pad`).
    Any,
}

/// Marks a connected gamepad accepted for the pad preset.
#[derive(Component)]
pub struct PlayerPad;

/// AUTHORED guard. The original binds the XInput pad preset only to XInput
/// devices that are not wheels, and has no generic fallback (83A130). gilrs
/// also lists wheels and joysticks, mapping their raw axes by index, so a
/// wheel's pedals could arrive as triggers. Bevy exposes only the name and
/// USB ids: a device is taken for a pad when its name says so and neither
/// the name nor a wheel maker's vendor id says wheel.
pub fn recognised(name: &str, vendor: Option<u16>) -> Result<(), &'static str> {
    not_a_wheel(name, vendor)?;
    let name = name.to_ascii_lowercase();
    if ["xbox", "xinput", "controller", "gamepad", "pad"]
        .iter()
        .any(|w| name.contains(w))
    {
        Ok(())
    } else {
        Err("unrecognised-name")
    }
}

/// Marks a gamepad the platform itself classified as a pad (Android's
/// SOURCE_GAMEPAD, android_pad.rs). Only the wheel half of [`recognised`]
/// applies, since pad names such as "8BitDo Pro 2" need not say "pad".
/// AUTHORED.
#[derive(Component)]
#[cfg_attr(not(any(target_os = "android", target_os = "macos")), allow(dead_code))]
pub struct ClassifiedPad;

/// The wheel half of [`recognised`].
pub fn not_a_wheel(name: &str, vendor: Option<u16>) -> Result<(), &'static str> {
    // Fanatec, Thrustmaster, Moza [I: public USB vendor ids].
    if matches!(vendor, Some(0x0eb7 | 0x044f | 0x346e)) {
        return Err("wheel-vendor");
    }
    let name = name.to_ascii_lowercase();
    if [
        "wheel",
        "racing",
        "pedal",
        "shifter",
        "fanatec",
        "momo",
        "driving force",
        "joystick",
    ]
    .iter()
    .any(|w| name.contains(w))
    {
        return Err("wheel-or-joystick-name");
    }
    Ok(())
}

/// `PreUpdate`, after Bevy's input systems: sample every device once per
/// frame, update the actions and queue the frame's gear edges.
#[allow(clippy::too_many_arguments)]
pub fn sample(
    keys: Option<Res<ButtonInput<KeyCode>>>,
    pads: Query<(Entity, &Gamepad), With<PlayerPad>>,
    mobile: Option<Res<crate::touch_controls::Mobile>>,
    real: Option<Res<Time<Real>>>,
    script: Option<Res<crate::frame_pacing::ScriptClock>>,
    film: Option<Res<crate::film::HoldsInput>>,
    mut actions: ResMut<Actions>,
    mut queue: ResMut<ShiftQueue>,
    #[cfg(windows)] mut traced: Local<Option<crate::force_feedback::windows::WheelState>>,
) {
    // A film over the page takes the input (film.rs).
    if film.is_some() {
        actions.update_with(|_| None, false);
        return;
    }
    // One player device: the first accepted connected pad.
    let pad = pads.iter().min_by_key(|(e, _)| *e).map(|(_, p)| p);
    #[cfg(windows)]
    let wheel = if actions.wheel {
        crate::force_feedback::windows::started()
            .and_then(|h| h.shared.lock().ok().and_then(|s| s.live.then_some(s.state)))
    } else {
        None
    };
    #[cfg(windows)]
    if actions.trace
        && let Some(state) = wheel
        && traced.is_none_or(|t| {
            t.buttons != state.buttons
                || t.pov != state.pov
                || t.axes
                    .iter()
                    .zip(&state.axes)
                    .any(|(a, b)| (a.unwrap_or(0.) - b.unwrap_or(0.)).abs() > 0.05)
        })
    {
        *traced = Some(state);
        let axes: Vec<String> = WHEEL_AXES
            .iter()
            .zip(&state.axes)
            .filter_map(|(n, v)| v.map(|v| format!("{n}={v:.3}")))
            .collect();
        let buttons: Vec<String> = (0..64)
            .filter(|b| state.buttons >> b & 1 != 0)
            .map(|b: u32| b.to_string())
            .collect();
        log_line!(
            "drive_input_wheel_trace {} buttons=[{}] pov={}",
            axes.join(" "),
            buttons.join(","),
            state.pov[0]
        );
    }
    #[cfg(windows)]
    let wheel_on = actions.wheel && {
        let raw = |source| wheel.as_ref().and_then(|w| wheel_raw(w, source));
        if let Some(change) = actions.arm_wheel(wheel.is_some(), raw) {
            log_line!(
                "drive_input_wheel {}",
                match change {
                    WheelArm::Lost => "lost: no device sample; wheel input released until a neutral frame",
                    WheelArm::Held => "held: release the pedals, handbrake and buttons to arm the wheel",
                    WheelArm::Armed => "armed",
                }
            );
        }
        actions.wheel_armed
    };
    #[cfg(not(windows))]
    let wheel_on = false;
    let diagnostics = crate::settings::diagnostics();
    let script_time = script.map(|c| c.0).or_else(|| real.as_ref().map(|r| r.elapsed_secs()));
    let held = real.as_ref().and_then(|r| {
        scripted_press(r.elapsed_secs(), &diagnostics.camera_presses)
            .or_else(|| menu_press(script_time?, diagnostics.menu_presses.as_deref()?))
    });
    let was_down = held.is_some_and(|a| actions.down(a));
    actions.update_with(|source| match source {
        Source::Key(k) => keys.as_ref().map(|k2| f32::from(k2.pressed(k))),
        Source::Unmapped => None,
        Source::Touch(b) => mobile.as_ref().map(|m| m.held.value(b)),
        Source::TouchSteer => mobile.as_ref().and_then(|m| m.steer_raw()),
        #[cfg(windows)]
        Source::WheelAxis(_) | Source::WheelButton(_) | Source::WheelPov(_) => {
            wheel.as_ref().and_then(|w| wheel_raw(w, source))
        }
        #[cfg(not(windows))]
        Source::WheelAxis(_) | Source::WheelButton(_) | Source::WheelPov(_) => None,
        _ => pad.and_then(|p| pad_raw(p, source)),
    }, wheel_on);
    if let (Some(t), Some(script)) = (script_time, diagnostics.menu_presses.as_deref())
        && menu_script_pad(t, script)
    {
        actions.point_menu(MenuDevice::Gamepad);
    }
    if let Some(action) = held {
        actions.hold(action, was_down);
        if !was_down {
            let t = script_time.unwrap_or(0.);
            match action {
                Action::ChangeView | Action::LookBack => log_line!(
                    "camera_press action={} t_s={t:.1}",
                    if action == Action::LookBack { "look" } else { "view" },
                ),
                _ => log_line!("menu_press action={action:?} t_s={t:.1}"),
            }
        }
    }
    for shift in actions.shifts() {
        queue.push(shift);
    }
}

/// Diagnostics `camera_presses = PERIOD,LOOK` (`GRID_CAMERA_PRESSES`): the
/// phone bench's camera presses (tools/android_bench.ps1, F927) for a run
/// without a touch screen. Every PERIOD seconds of real time from the app's
/// start, Change View (held 150 ms, as the bench holds the VIEW zone) and
/// Look Back (held LOOK seconds, default 5) in turn, Change View first.
fn scripted_press(t: f32, presses: &[f32]) -> Option<Action> {
    let (&period, rest) = presses.split_first()?;
    let look = rest.first().copied().unwrap_or(5.);
    if period.is_nan() || period <= 0. {
        return None;
    }
    let n = (t / period).floor();
    if n < 1. {
        return None;
    }
    let since = t - n * period;
    if (n as u64 - 1).is_multiple_of(2) {
        (since < 0.15).then_some(Action::ChangeView)
    } else {
        (since < look).then_some(Action::LookBack)
    }
}

/// Diagnostics `menu_presses = START,STEP,KEYS` (`GRID_MENU_PRESSES`, row
/// 423): from START seconds of real time, one key of KEYS every STEP
/// seconds, held 100 ms: `u` `d` `l` `r` menu up/down/left/right, `s`
/// select, `b` back, `x` button 3 (Undo), `y` 4, `z` 6, `p` pause, `.`
/// nothing; `U` `D` `L` `R` hold for the whole step. For menu
/// smoke runs and window screenshots without a keyboard.
fn menu_press(t: f32, script: &str) -> Option<Action> {
    let (start, step, keys) = menu_script(script)?;
    if t < start {
        return None;
    }
    let i = ((t - start) / step).floor();
    let key = keys.chars().nth(i as usize)?;
    if t - start - i * step >= 0.1 && !key.is_ascii_uppercase() {
        return None;
    }
    use Action::*;
    match key.to_ascii_lowercase() {
        'u' => Some(MenuUp),
        'd' => Some(MenuDown),
        'l' => Some(MenuLeft),
        'r' => Some(MenuRight),
        's' => Some(MenuSelect),
        'b' => Some(MenuBack),
        'x' => Some(MenuButton3),
        'y' => Some(MenuButton4),
        'z' => Some(MenuButton6),
        'p' => Some(Pause),
        // `g`: from here on the prompts are a pad's ([`sample`]).
        _ => None,
    }
}

/// Whether the script has passed a `g`: it plays a pad from there on.
fn menu_script_pad(t: f32, script: &str) -> bool {
    menu_script(script).is_some_and(|(start, step, keys)| {
        keys.chars().position(|c| c == 'g').is_some_and(|i| t >= start + step * i as f32)
    })
}

fn menu_script(script: &str) -> Option<(f32, f32, &str)> {
    let mut parts = script.splitn(3, ',');
    let start: f32 = parts.next()?.trim().parse().ok()?;
    let step: f32 = parts.next()?.trim().parse().ok()?;
    let keys = parts.next()?.trim();
    (start >= 0. && step >= 0.15).then_some((start, step, keys))
}

/// A `menu_presses` value [`menu_press`] can run.
pub(crate) fn menu_presses_valid(script: &str) -> bool {
    menu_script(script).is_some_and(|(_, _, keys)| keys.chars().all(|c| "udlrsbxyzpg.UDLR".contains(c)))
}

/// Bevy's default stick dead zone (+-0.05), change threshold (0.01) and
/// trigger rounding (0.05/0.95) are removed so the original calibration alone
/// applies, like the original's DirectInput range without a driver dead zone.
fn passthrough() -> GamepadSettings {
    GamepadSettings {
        default_axis_settings: AxisSettings::new(-1., 0., 0., 1., 0.)
            .expect("valid pass-through axis settings"),
        default_button_axis_settings: ButtonAxisSettings {
            high: 1.,
            low: 0.,
            threshold: 0.,
        },
        ..default()
    }
}

type NewPad = (
    Entity,
    &'static Gamepad,
    Option<&'static Name>,
    &'static mut GamepadSettings,
    Has<ClassifiedPad>,
);

fn connect_pads(
    mut commands: Commands,
    actions: Res<Actions>,
    mut pads: Query<NewPad, Added<Gamepad>>,
) {
    for (entity, pad, name, mut settings, classified) in &mut pads {
        *settings = passthrough();
        let name = name.map(Name::as_str).unwrap_or("");
        let accepted = match actions.pads {
            Pads::Off => Err("device-keyboard"),
            Pads::Recognised if classified => not_a_wheel(name, pad.vendor_id()),
            Pads::Recognised => recognised(name, pad.vendor_id()),
            Pads::Any => Ok(()),
        };
        if accepted.is_ok() {
            commands.entity(entity).insert(PlayerPad);
        } else {
            commands.entity(entity).remove::<PlayerPad>();
        }
        log_line!(
            "drive_input_pad connected={entity} name={name:?} vendor={:04x?} product={:04x?} preset4={} dead_zones=original",
            pad.vendor_id(),
            pad.product_id(),
            accepted.map_or_else(|why| format!("ignored({why})"), |()| "used".into())
        );
    }
}

pub fn install(app: &mut App, actions: Actions) {
    app.insert_resource(actions)
        .init_resource::<ShiftQueue>()
        .add_systems(
            PreUpdate,
            (connect_pads, sample).chain().after(InputSystems),
        );
}

/// Advanced Controls dead zone / saturation override for one action group.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Tune {
    pub dead_zone: Option<f32>,
    pub saturation: Option<f32>,
}

/// `[input] touch_steering`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TouchSteering {
    Tilt,
    Drag,
    Buttons,
    Stick,
}

impl TouchSteering {
    pub const ALL: [(Self, &str); 4] =
        [(Self::Tilt, "tilt"), (Self::Drag, "drag"), (Self::Buttons, "buttons"), (Self::Stick, "stick")];
}

/// Device class: keyboard and pad get assisted steering (+E6C = 1), a wheel
/// unassisted steering and 828670 shaping (827D10 record +0x33).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Device {
    /// Keep the `--assists input=` class (default keyboard); pads are read.
    #[default]
    Auto,
    Keyboard,
    Pad,
    Wheel,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Settings {
    pub device: Device,
    pub steering: Tune,
    pub accelerate: Tune,
    pub brake: Tune,
    /// AUTHORED phone controls (P11). `None` is the default: touch on when
    /// the device has a touch screen (Android), tilt on with touch.
    pub touch: Option<bool>,
    /// `tilt=off` alone means steering by drag.
    pub tilt: Option<bool>,
    pub touch_steering: Option<TouchSteering>,
    /// Dragging and the stick (`touch_fingers::Feel`), 0..1.
    pub touch_sensitivity: Option<f32>,
    pub touch_dead_zone: Option<f32>,
    /// The layout for left-handed players.
    pub touch_mirrored: bool,
    pub touch_layout: crate::touch_layout::Changes,
    pub tilt_max_angle: Option<f32>,
    /// `auto` (`None`) captures the neutral from the first reading.
    pub tilt_neutral: Option<f32>,
    pub tilt_smoothing: Option<f32>,
    /// Force feedback and rumble (docs/FORCE_FEEDBACK.md §6): the profile's `forcefeedback`
    /// (default on) and the Advanced Controls `feedback_force`, `feedback_friction` and
    /// `feedback_effects` sliders, 0..10 (default 5).
    pub force_feedback: Option<bool>,
    /// `button_pictures`: whose symbols the menus show for the pad; `None`
    /// follows the pad (button_art.rs). For a PlayStation pad that a wrapper
    /// presents as an Xbox one.
    pub pictures: Option<crate::button_art::Family>,
    pub feedback: [Option<u8>; 3],
    /// The AUTHORED generic wheel preset's axes and buttons.
    pub wheel: WheelKeys,
    /// The player's own keys and buttons (`bind_*`, bindings.rs).
    pub bindings: crate::bindings::Bindings,
}

/// `[input]` keys of the AUTHORED generic wheel preset ([`ActionMap::generic_wheel`]); `None`
/// keeps the default in brackets.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WheelKeys {
    /// `wheel_accelerate` (Y), `wheel_brake` (Rz): axis indices in [`WHEEL_AXES`].
    pub accelerate: Option<u8>,
    pub brake: Option<u8>,
    /// `wheel_pedals=inverted|normal` (inverted: uniNegative, released at the top of the range).
    pub pedals_inverted: Option<bool>,
    /// `wheel_gear_up` (4), `wheel_gear_down` (5), `wheel_handbrake` (6), `wheel_view` (17):
    /// button numbers, the G25 preset's.
    pub gear_up: Option<u8>,
    pub gear_down: Option<u8>,
    pub handbrake: Option<u8>,
    pub view: Option<u8>,
    /// `wheel_gear1`..`wheel_gear6`, `wheel_gear_reverse`: an H-pattern shifter's buttons
    /// (unbound by default).
    pub gears: [Option<u8>; 7],
    /// `wheel_handbrake_axis=rx` (raw rises when pulled) or `-rx` (inverted): an analog handbrake
    /// axis (unbound by default), read as a button at 0.5.
    pub handbrake_axis: Option<(u8, bool)>,
    /// `wheel_trace=on`: log the wheel's axes and buttons when they change.
    pub trace: Option<bool>,
}

impl WheelKeys {
    pub fn accelerate(&self) -> u8 {
        self.accelerate.unwrap_or(1)
    }
    pub fn brake(&self) -> u8 {
        self.brake.unwrap_or(5)
    }
    pub fn pedals_inverted(&self) -> bool {
        self.pedals_inverted.unwrap_or(true)
    }
    pub fn gear_up(&self) -> u8 {
        self.gear_up.unwrap_or(4)
    }
    pub fn gear_down(&self) -> u8 {
        self.gear_down.unwrap_or(5)
    }
    pub fn handbrake(&self) -> u8 {
        self.handbrake.unwrap_or(6)
    }
    pub fn view(&self) -> u8 {
        self.view.unwrap_or(17)
    }
}

impl Settings {
    /// Same `key=value` syntax as the assists settings.
    pub fn parse(spec: &str) -> Result<Self, String> {
        let mut settings = Self::default();
        for item in spec
            .lines()
            .map(|l| l.split('#').next().unwrap_or(""))
            .flat_map(|l| l.split([',', ' ', '\t', ';']))
            .filter(|s| !s.is_empty())
        {
            let (key, value) = item
                .split_once('=')
                .ok_or_else(|| format!("input setting `{item}` needs key=value"))?;
            let (key, value) = (key.to_ascii_lowercase(), value.to_ascii_lowercase());
            let fraction = || match value.parse::<f32>() {
                Ok(v) if (0. ..=1.).contains(&v) => Ok(Some(v)),
                _ => Err(format!("input setting `{key}` needs a number 0..1")),
            };
            match key.as_str() {
                "device" | "device_type" => {
                    settings.device = match value.as_str() {
                        "auto" => Device::Auto,
                        "keyboard" => Device::Keyboard,
                        "pad" | "gamepad" => Device::Pad,
                        "wheel" => Device::Wheel,
                        _ => return Err("input device needs auto, keyboard, pad or wheel".into()),
                    }
                }
                "steering_deadzone" => settings.steering.dead_zone = fraction()?,
                "steering_saturation" => settings.steering.saturation = fraction()?,
                "accelerate_deadzone" => settings.accelerate.dead_zone = fraction()?,
                "accelerate_saturation" => settings.accelerate.saturation = fraction()?,
                "brake_deadzone" => settings.brake.dead_zone = fraction()?,
                "brake_saturation" => settings.brake.saturation = fraction()?,
                "touch" | "tilt" => {
                    let on = match value.as_str() {
                        "auto" if key == "touch" => None,
                        "on" | "true" | "1" | "yes" => Some(true),
                        "off" | "false" | "0" | "no" => Some(false),
                        _ => return Err(format!("input setting `{key}` needs on or off")),
                    };
                    if key == "touch" {
                        settings.touch = on;
                    } else {
                        settings.tilt = on;
                    }
                }
                "touch_sensitivity" => settings.touch_sensitivity = fraction()?,
                "touch_dead_zone" => settings.touch_dead_zone = fraction()?,
                "touch_mirrored" => {
                    settings.touch_mirrored = match value.as_str() {
                        "on" | "true" | "1" | "yes" => true,
                        "off" | "false" | "0" | "no" => false,
                        _ => return Err(format!("input setting `{key}` needs on or off")),
                    }
                }
                "touch_layout" => settings.touch_layout = crate::touch_layout::Changes::parse(&value)?,
                "touch_steering" => {
                    let named = TouchSteering::ALL.into_iter().find(|(_, name)| *name == value);
                    let Some((steering, _)) = named else {
                        return Err(format!("input setting `{key}` needs tilt, drag, buttons or stick"));
                    };
                    settings.touch_steering = Some(steering);
                }
                "tilt_max_angle" | "tilt_neutral" | "tilt_smoothing" => {
                    let (range, unit) = match key.as_str() {
                        "tilt_max_angle" => (5. ..=90., "degrees 5..90"),
                        "tilt_neutral" => (-90. ..=90., "degrees -90..90 or auto"),
                        _ => (0. ..=1., "seconds 0..1"),
                    };
                    let v = match value.parse::<f32>() {
                        Ok(v) if range.contains(&v) => Some(v),
                        _ if key == "tilt_neutral" && value == "auto" => None,
                        _ => return Err(format!("input setting `{key}` needs {unit}")),
                    };
                    match key.as_str() {
                        "tilt_max_angle" => settings.tilt_max_angle = v,
                        "tilt_neutral" => settings.tilt_neutral = v,
                        _ => settings.tilt_smoothing = v,
                    }
                }
                "button_pictures" => {
                    use crate::button_art::Family;
                    settings.pictures = match value.as_str() {
                        "auto" => None,
                        "xbox" => Some(Family::Xbox),
                        "playstation" => Some(Family::PlayStation),
                        _ => return Err(format!("button_pictures must be auto, xbox or playstation, not `{value}`")),
                    };
                }
                "force_feedback" | "wheel_trace" => {
                    let on = match value.as_str() {
                        "on" | "true" | "1" | "yes" => true,
                        "off" | "false" | "0" | "no" => false,
                        _ => return Err(format!("input setting `{key}` needs on or off")),
                    };
                    if key == "force_feedback" {
                        settings.force_feedback = Some(on);
                    } else {
                        settings.wheel.trace = Some(on);
                    }
                }
                "feedback_force" | "feedback_friction" | "feedback_effects" => {
                    let v = match value.parse::<u8>() {
                        Ok(v) if v <= 10 => v,
                        _ => return Err(format!("input setting `{key}` needs 0..10")),
                    };
                    let i = ["feedback_force", "feedback_friction", "feedback_effects"]
                        .iter()
                        .position(|k| *k == key)
                        .unwrap_or(0);
                    settings.feedback[i] = Some(v);
                }
                "wheel_accelerate" | "wheel_brake" => {
                    let axis = wheel_axis(&value).ok_or_else(|| {
                        format!("input setting `{key}` needs x, y, z, rx, ry, rz, slider0 or slider1")
                    })?;
                    if key == "wheel_accelerate" {
                        settings.wheel.accelerate = Some(axis);
                    } else {
                        settings.wheel.brake = Some(axis);
                    }
                }
                "wheel_handbrake_axis" => {
                    let (inverted, name) = match value.strip_prefix('-') {
                        Some(name) => (true, name),
                        None => (false, value.as_str()),
                    };
                    let axis = wheel_axis(name).ok_or_else(|| {
                        format!("input setting `{key}` needs an axis x, y, z, rx, ry, rz, slider0 or slider1, with - when inverted")
                    })?;
                    settings.wheel.handbrake_axis = Some((axis, inverted));
                }
                "wheel_pedals" => {
                    settings.wheel.pedals_inverted = Some(match value.as_str() {
                        "inverted" => true,
                        "normal" => false,
                        _ => return Err("input setting `wheel_pedals` needs inverted or normal".into()),
                    })
                }
                "wheel_gear_up" | "wheel_gear_down" | "wheel_handbrake" | "wheel_view" | "wheel_gear1" | "wheel_gear2"
                | "wheel_gear3" | "wheel_gear4" | "wheel_gear5" | "wheel_gear6" | "wheel_gear_reverse" => {
                    let b = match value.trim_start_matches("button").parse::<u8>() {
                        Ok(b) if b < 64 => b,
                        _ => return Err(format!("input setting `{key}` needs a button number 0..63")),
                    };
                    match key.as_str() {
                        "wheel_gear_up" => settings.wheel.gear_up = Some(b),
                        "wheel_gear_down" => settings.wheel.gear_down = Some(b),
                        "wheel_handbrake" => settings.wheel.handbrake = Some(b),
                        "wheel_view" => settings.wheel.view = Some(b),
                        "wheel_gear_reverse" => settings.wheel.gears[6] = Some(b),
                        gear => {
                            let n = gear.trim_start_matches("wheel_gear").parse::<usize>().unwrap_or(1);
                            settings.wheel.gears[n - 1] = Some(b);
                        }
                    }
                }
                _ => match settings.bindings.parse_item(&key, &value) {
                    Some(result) => result?,
                    None => return Err(format!("unknown input setting `{key}`")),
                },
            }
        }
        Ok(settings)
    }

    /// `device=auto` with a DirectInput wheel bound: the wheel class (unassisted steering), as the
    /// original gives a wheel device.
    pub fn apply_wheel(&self, assists: &mut Assists, wheel: bool) {
        if self.device == Device::Auto && wheel {
            assists.input = Input::Wheel;
        }
    }

    /// Force feedback on (the profile's `forcefeedback`, default on).
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn force_feedback(&self) -> bool {
        self.force_feedback.unwrap_or(true)
    }

    /// The three FFB gains as the original reads its sliders: value / 10, default 5.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn feedback_gains(&self) -> [f32; 3] {
        self.feedback.map(|v| f32::from(v.unwrap_or(5)) / 10.)
    }

    /// The device class sets the assisted-steering choice (`Assists.input`).
    pub fn apply_class(&self, assists: &mut Assists) {
        match self.device {
            Device::Auto => {}
            Device::Keyboard | Device::Pad => assists.input = Input::Keyboard,
            Device::Wheel => assists.input = Input::Wheel,
        }
    }

    /// `device=keyboard` reads no pad, `device=pad` any connected gamepad,
    /// otherwise only recognised gamepads.
    pub fn pads(&self) -> Pads {
        match self.device {
            Device::Keyboard => Pads::Off,
            Device::Pad => Pads::Any,
            Device::Auto | Device::Wheel => Pads::Recognised,
        }
    }

    /// Whether the phone controls run: `touch=auto` follows the device's
    /// touch screen (Android's configuration; false on the desktop).
    pub fn touch_active(&self, touch_screen: bool) -> bool {
        self.touch.unwrap_or(touch_screen)
    }

    /// The player's choice: `touch_steering`, or tilt unless it is off.
    pub fn touch_steering(&self) -> TouchSteering {
        let by_tilt = if self.tilt == Some(false) { TouchSteering::Drag } else { TouchSteering::Tilt };
        self.touch_steering.unwrap_or(by_tilt)
    }

    /// How the touch controls steer, with the settings of tilt.
    pub fn steering_by_touch(&self) -> crate::touch_controls::Steering {
        use crate::touch_controls::Steering;
        match self.touch_steering() {
            TouchSteering::Drag => Steering::Drag,
            TouchSteering::Buttons => Steering::Buttons,
            TouchSteering::Stick => Steering::Stick,
            TouchSteering::Tilt => Steering::Tilt(self.tilt_settings()),
        }
    }

    /// Everything the player chose for the touch controls.
    pub fn touch_setup(&self) -> crate::touch_controls::Setup {
        crate::touch_controls::Setup {
            steering: self.steering_by_touch(),
            feel: self.touch_feel(),
            changes: self.touch_layout,
            mirrored: self.touch_mirrored,
        }
    }

    pub fn touch_feel(&self) -> crate::touch_fingers::Feel {
        let base = crate::touch_fingers::Feel::default();
        crate::touch_fingers::Feel {
            sensitivity: self.touch_sensitivity.unwrap_or(base.sensitivity),
            dead_zone: self.touch_dead_zone.unwrap_or(base.dead_zone),
        }
    }

    pub fn tilt_settings(&self) -> crate::tilt::Settings {
        let base = crate::tilt::Settings::default();
        crate::tilt::Settings {
            max_angle: self.tilt_max_angle.unwrap_or(base.max_angle),
            neutral: self.tilt_neutral,
            smoothing: self.tilt_smoothing.unwrap_or(base.smoothing),
        }
    }

    /// 654C20: the Advanced Controls overrides go to every binding of
    /// Steer Left/Right, Accelerate and Brake.
    pub fn tune(&self, map: &mut ActionMap) -> Result<(), String> {
        map.calibrate(Action::SteerLeft, self.steering)?;
        map.calibrate(Action::SteerRight, self.steering)?;
        map.calibrate(Action::Accelerate, self.accelerate)?;
        map.calibrate(Action::Brake, self.brake)
    }
}

impl std::fmt::Display for Settings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "device={}",
            match self.device {
                Device::Auto => "auto",
                Device::Keyboard => "keyboard",
                Device::Pad => "pad",
                Device::Wheel => "wheel",
            }
        )?;
        for (name, tune) in [
            ("steering", self.steering),
            ("accelerate", self.accelerate),
            ("brake", self.brake),
        ] {
            if let Some(v) = tune.dead_zone {
                write!(f, ",{name}_deadzone={v}")?;
            }
            if let Some(v) = tune.saturation {
                write!(f, ",{name}_saturation={v}")?;
            }
        }
        // Phone keys only when set, so the desktop log line is unchanged.
        let on = |v: bool| if v { "on" } else { "off" };
        if let Some(v) = self.touch {
            write!(f, ",touch={}", on(v))?;
        }
        if let Some(v) = self.tilt {
            write!(f, ",tilt={}", on(v))?;
        }
        if let Some(v) = self.touch_steering {
            let (_, name) = TouchSteering::ALL[v as usize];
            write!(f, ",touch_steering={name}")?;
        }
        if self.touch_mirrored {
            f.write_str(",touch_mirrored=on")?;
        }
        if self.touch_layout != Default::default() {
            write!(f, ",touch_layout={}", self.touch_layout)?;
        }
        for (name, value) in [
            ("touch_sensitivity", self.touch_sensitivity),
            ("touch_dead_zone", self.touch_dead_zone),
            ("tilt_max_angle", self.tilt_max_angle),
            ("tilt_neutral", self.tilt_neutral),
            ("tilt_smoothing", self.tilt_smoothing),
        ] {
            if let Some(v) = value {
                write!(f, ",{name}={v}")?;
            }
        }
        // Force feedback and wheel keys only when set, like the phone keys.
        if let Some(v) = self.force_feedback {
            write!(f, ",force_feedback={}", on(v))?;
        }
        if let Some(v) = self.pictures {
            write!(f, ",button_pictures={}", v.name().to_lowercase())?;
        }
        for (name, value) in ["feedback_force", "feedback_friction", "feedback_effects"]
            .iter()
            .zip(self.feedback)
        {
            if let Some(v) = value {
                write!(f, ",{name}={v}")?;
            }
        }
        let w = &self.wheel;
        for (name, axis) in [("wheel_accelerate", w.accelerate), ("wheel_brake", w.brake)] {
            if let Some(a) = axis {
                write!(f, ",{name}={}", WHEEL_AXES[usize::from(a)].to_ascii_lowercase())?;
            }
        }
        if let Some(v) = w.pedals_inverted {
            write!(f, ",wheel_pedals={}", if v { "inverted" } else { "normal" })?;
        }
        for (name, button) in [
            ("wheel_gear_up", w.gear_up),
            ("wheel_gear_down", w.gear_down),
            ("wheel_handbrake", w.handbrake),
            ("wheel_view", w.view),
        ] {
            if let Some(b) = button {
                write!(f, ",{name}={b}")?;
            }
        }
        for (n, button) in w.gears.iter().enumerate() {
            if let Some(b) = button {
                match n {
                    6 => write!(f, ",wheel_gear_reverse={b}")?,
                    _ => write!(f, ",wheel_gear{}={b}", n + 1)?,
                }
            }
        }
        if let Some((axis, inverted)) = w.handbrake_axis {
            let name = WHEEL_AXES[usize::from(axis)].to_ascii_lowercase();
            write!(f, ",wheel_handbrake_axis={}{name}", if inverted { "-" } else { "" })?;
        }
        if let Some(v) = w.trace {
            write!(f, ",wheel_trace={}", on(v))?;
        }
        for item in self.bindings.items() {
            write!(f, ",{item}")?;
        }
        Ok(())
    }
}

/// Keyboard map plus, unless `device=keyboard`, the pad preset from the
/// user's own installation, then the Advanced Controls overrides. A missing
/// or unreadable preset leaves the keyboard alone and is reported.
/// With `touch`, the phone controls' bindings are added too.
pub fn load(
    root: &std::path::Path,
    settings: &Settings,
    touch: bool,
) -> Result<(Actions, String), String> {
    let mut map = ActionMap::keyboard();
    if touch {
        map.extend(&ActionMap::touch(settings.steering_by_touch()));
    }
    let mut pad = String::from("off");
    if settings.pads() != Pads::Off {
        let path = root.join("ActionMap").join("actionMapPreset4.xml");
        pad = match read_preset(&path) {
            Ok((pad_map, unknown)) => {
                map.extend(&pad_map);
                if unknown.is_empty() {
                    "actionMapPreset4".into()
                } else {
                    format!("actionMapPreset4 unknown_axes={}", unknown.join("|"))
                }
            }
            Err(error) => format!("unavailable({error})"),
        };
    }
    let wheel = wheel_bindings(root, settings, &mut map);
    let status = match &wheel {
        Some(w) => format!("{pad} wheel={w}"),
        None => pad,
    };
    settings.bindings.apply(&mut map);
    settings.tune(&mut map)?;
    let mut actions = Actions::new(map, settings.pads());
    actions.wheel = wheel.is_some();
    actions.trace = settings.wheel.trace.unwrap_or(false);
    Ok((actions, status))
}

/// With `device=auto` or `wheel` on Windows: the DirectInput wheel's bindings, from the original
/// preset whose deviceType is the wheel's product name, else the AUTHORED generic preset.
/// Returns the log text, `None` without a wheel.
#[cfg(windows)]
fn wheel_bindings(root: &std::path::Path, settings: &Settings, map: &mut ActionMap) -> Option<String> {
    if !matches!(settings.device, Device::Auto | Device::Wheel) {
        return None;
    }
    let wheel = crate::force_feedback::windows::device().wheel.as_ref()?;
    let original = [1, 2, 3, 5].into_iter().find_map(|n| {
        let path = root.join("ActionMap").join(format!("actionMapPreset{n}.xml"));
        let text = grid_formats::game_fs::read_to_string(path).ok()?;
        let preset = action_map::read(&text).ok()?;
        (preset.device_type == wheel.name).then_some((n, preset))
    });
    let (wheel_map, unknown, preset) = match original {
        Some((n, preset)) => {
            let (m, unknown) = ActionMap::wheel(&preset);
            (m, unknown, format!("actionMapPreset{n}"))
        }
        None => {
            let (m, missing) = ActionMap::generic_wheel(&settings.wheel, |a| wheel.axes[usize::from(a)]);
            (m, missing, "generic".into())
        }
    };
    map.extend(&wheel_map);
    let axes: Vec<&str> = WHEEL_AXES.iter().zip(wheel.axes).filter(|(_, on)| *on).map(|(n, _)| *n).collect();
    Some(format!(
        "{:?} preset={preset} ffb={} axes={} buttons={}{}",
        wheel.name,
        wheel.force_feedback,
        axes.join("|"),
        wheel.buttons,
        if unknown.is_empty() { String::new() } else { format!(" unbound={}", unknown.join("|")) }
    ))
}

#[cfg(not(windows))]
fn wheel_bindings(_: &std::path::Path, _: &Settings, _: &mut ActionMap) -> Option<String> {
    None
}

fn read_preset(path: &std::path::Path) -> Result<(ActionMap, Vec<String>), String> {
    let size = grid_formats::game_fs::metadata(path).map_err(|e| e.to_string())?.len();
    if size > 1 << 20 {
        return Err("preset exceeds 1 MiB".into());
    }
    let text = grid_formats::game_fs::read_to_string(path).map_err(|e| e.to_string())?;
    let preset = action_map::read(&text).map_err(|e| e.to_string())?;
    // 83A130 matches a non-wheel XInput device to this scheme type.
    if preset.scheme_type != "xinputScheme" {
        return Err(format!("scheme {} is not xinputScheme", preset.scheme_type));
    }
    Ok(ActionMap::pad(&preset))
}

#[cfg(all(test, windows))]
mod virtual_rig;

#[cfg(test)]
mod tests {
    use super::*;
    use CalibrationType::*;

    #[test]
    fn menu_presses_press_each_key_once_per_step() {
        let script = "2,0.5,ds.p";
        assert!(menu_presses_valid(script));
        assert!(!menu_presses_valid("2,0.5,dq"), "unknown key");
        assert!(!menu_presses_valid("2,0.1,d"), "a step under the 100 ms hold");
        assert_eq!(menu_press(1.9, script), None);
        assert_eq!(menu_press(2.05, script), Some(Action::MenuDown));
        assert_eq!(menu_press(2.2, script), None, "released after 100 ms");
        assert_eq!(menu_press(2.55, script), Some(Action::MenuSelect));
        assert_eq!(menu_press(3.05, script), None, "a dot waits");
        assert_eq!(menu_press(3.55, script), Some(Action::Pause));
        assert_eq!(menu_press(4.05, script), None, "the script has ended");
    }

    #[test]
    fn camera_presses_follow_the_phone_bench_schedule() {
        let p = [30., 5.];
        assert_eq!(scripted_press(29.9, &p), None);
        assert_eq!(scripted_press(30.1, &p), Some(Action::ChangeView));
        assert_eq!(scripted_press(30.2, &p), None);
        assert_eq!(scripted_press(60.0, &p), Some(Action::LookBack));
        assert_eq!(scripted_press(64.9, &p), Some(Action::LookBack));
        assert_eq!(scripted_press(65.1, &p), None);
        assert_eq!(scripted_press(90.05, &p), Some(Action::ChangeView));
        assert_eq!(scripted_press(120.0, &[]), None);
        assert_eq!(scripted_press(120.0, &[0.]), None);
    }

    #[test]
    fn calibration_types_match_ad9ad0_and_ad9a80() {
        // uniPos [dz, sat].
        let c = Calibration::new(UniPositive, 0.2, 0.8, 0.5);
        assert_eq!((c.lo, c.hi, c.invert), (0.2, 0.8, false));
        assert_eq!(c.value(0.), 0.);
        assert_eq!(c.value(0.2), 0.);
        assert_eq!(c.value(0.5), (0.5 - 0.2) * (1. / (0.8f32 - 0.2)));
        assert_eq!(c.value(1.), 1.);
        // uniNeg [1 - sat, 1 - dz], inverted: a pedal axis reading 0 is full.
        let c = Calibration::new(UniNegative, 0.1, 0.9, 0.5);
        assert_eq!((c.lo, c.hi, c.invert), (1. - 0.9f32, 1. - 0.1f32, true));
        assert_eq!(c.value(0.), 1.);
        assert_eq!(c.value(1.), 0.);
        assert_eq!(c.value(0.5), 1. - (0.5 - c.lo) * c.scale);
        assert_eq!(c.idle(), 0.);
        // biUpper [0.5 + 0.5 dz, 0.5 + 0.5 sat].
        let c = Calibration::new(BiUpper, 0.2, 1., 0.5);
        assert_eq!((c.lo, c.hi, c.invert), (0.6, 1., false));
        assert_eq!(c.value(0.5), 0.);
        assert_eq!(c.value(0.6), 0.);
        assert_eq!(c.value(0.8), (0.8 - 0.6) * (1. / (1. - 0.6f32)));
        assert_eq!(c.value(1.), 1.);
        assert_eq!(c.value(0.), 0.);
        // biLower [0.5 (1 - sat), 0.5 (1 - dz)], inverted.
        let c = Calibration::new(BiLower, 0.2, 1., 0.5);
        assert_eq!((c.lo, c.hi, c.invert), (0., 0.4, true));
        assert_eq!(c.value(0.5), 0.);
        assert_eq!(c.value(0.4), 0.);
        assert_eq!(c.value(0.), 1.);
        assert_eq!(c.value(0.2), 1. - 0.2 * (1. / 0.4f32));
        assert_eq!(c.value(1.), 0.);
        assert_eq!(c.idle(), 0.5);
        // Constructor defaults (8400B0).
        let d = Calibration::default();
        assert_eq!(
            (d.kind, d.dead_zone, d.saturation, d.threshold),
            (UniPositive, 0.2, 0.8, 0.5)
        );
    }

    #[test]
    fn digital_keys_give_exact_zero_and_one_for_every_keyboard_calibration() {
        let map = ActionMap::keyboard();
        for action in ALL {
            for b in map.of(action) {
                assert_eq!(b.calibration.value(0.).to_bits(), 0f32.to_bits());
                assert_eq!(b.calibration.value(1.).to_bits(), 1f32.to_bits());
            }
        }
    }

    #[test]
    fn action_value_is_the_maximum_over_bindings() {
        let mut map = ActionMap::default();
        let stick = Calibration::new(BiLower, 0.2, 1., 0.5);
        map.bind(
            Action::SteerLeft,
            Source::PadAxis(GamepadAxis::LeftStickX),
            stick,
        );
        map.bind(
            Action::SteerLeft,
            Source::PadButton(GamepadButton::DPadLeft),
            Calibration::default(),
        );
        map.bind(
            Action::SteerLeft,
            Source::Key(KeyCode::ArrowLeft),
            Calibration::default(),
        );
        let mut actions = Actions::new(map, Pads::Any);
        let run = |actions: &mut Actions, stick: f32, dpad: f32, key: Option<f32>| {
            actions.update(|s| match s {
                Source::PadAxis(_) => Some(stick),
                Source::PadButton(_) => Some(dpad),
                Source::Key(_) => key,
                Source::Unmapped => None,
                Source::Touch(_) | Source::TouchSteer => None,
                Source::WheelAxis(_) | Source::WheelButton(_) | Source::WheelPov(_) => None,
            });
            (
                actions.value(Action::SteerLeft),
                actions.down(Action::SteerLeft),
            )
        };
        // Half left on the stick, nothing else: the stick wins, not a sum.
        let half = stick.value(0.2);
        assert_eq!(run(&mut actions, 0.2, 0., Some(0.)), (half, true));
        // A full button on top: max = 1, not 1 + half.
        assert_eq!(run(&mut actions, 0.2, 1., Some(0.)), (1., true));
        // No source for the key: uni idle 0 does not raise the value.
        assert_eq!(run(&mut actions, 0.5, 0., None), (0., false));
        // Slightly left, below every threshold: value but not down.
        let small = stick.value(0.35);
        assert!(small > 0. && small < 0.5);
        assert_eq!(run(&mut actions, 0.35, 0., Some(0.)), (small, false));
        // An action without bindings is 0 and never down.
        assert_eq!(actions.value(Action::Boost), 0.);
        assert!(!actions.down(Action::Boost));
    }

    #[test]
    fn human_record_follows_827d10() {
        let mut map = ActionMap::default();
        for action in [
            Action::Accelerate,
            Action::Brake,
            Action::Handbrake,
            Action::SteerLeft,
            Action::SteerRight,
        ] {
            map.bind(
                action,
                Source::PadAxis(GamepadAxis::LeftZ),
                Calibration::new(UniPositive, 0., 1., 0.5),
            );
        }
        let mut actions = Actions::new(map, Pads::Any);
        actions.update(|_| Some(0.5));
        let c = actions.controls();
        assert_eq!(
            (c.throttle, c.brake, c.steering, c.handbrake),
            (0.5, 0.5, 0., false)
        );
        actions.update(|_| Some(0.75));
        assert!(actions.controls().handbrake);
        // Steering is SteerL - SteerR: positive toward the left.
        let mut map = ActionMap::keyboard();
        map.bind(
            Action::SteerRight,
            Source::PadAxis(GamepadAxis::LeftStickX),
            Calibration::new(BiUpper, 0.2, 1., 0.5),
        );
        let mut actions = Actions::new(map, Pads::Any);
        actions.update(|s| match s {
            Source::Key(k) => Some(f32::from(k == KeyCode::ArrowLeft)),
            _ => Some(0.8),
        });
        assert_eq!(actions.controls().steering, 1. - 0.5);
    }

    /// The keyboard path through the action layer equals the earlier direct
    /// key formula bit for bit for every combination of the driving keys.
    #[test]
    fn keyboard_controls_are_bit_identical_to_the_direct_key_formula() {
        let keys = [
            KeyCode::ArrowUp,
            KeyCode::KeyW,
            KeyCode::ArrowDown,
            KeyCode::KeyS,
            KeyCode::ArrowLeft,
            KeyCode::KeyA,
            KeyCode::ArrowRight,
            KeyCode::KeyD,
            KeyCode::Space,
        ];
        let mut actions = Actions::new(ActionMap::keyboard(), Pads::Any);
        for mask in 0u32..1 << keys.len() {
            let held = |k: KeyCode| {
                keys.iter()
                    .position(|x| *x == k)
                    .is_some_and(|i| mask & 1 << i != 0)
            };
            actions.update(|s| match s {
                Source::Key(k) => Some(f32::from(held(k))),
                _ => None,
            });
            let pressed = |a, b| held(a) || held(b);
            let old = Controls {
                throttle: f32::from(pressed(KeyCode::ArrowUp, KeyCode::KeyW)),
                brake: f32::from(pressed(KeyCode::ArrowDown, KeyCode::KeyS)),
                steering: f32::from(pressed(KeyCode::ArrowLeft, KeyCode::KeyA))
                    - f32::from(pressed(KeyCode::ArrowRight, KeyCode::KeyD)),
                handbrake: held(KeyCode::Space),
            };
            let new = actions.controls();
            assert_eq!(new.throttle.to_bits(), old.throttle.to_bits(), "{mask:b}");
            assert_eq!(new.brake.to_bits(), old.brake.to_bits(), "{mask:b}");
            assert_eq!(new.steering.to_bits(), old.steering.to_bits(), "{mask:b}");
            assert_eq!(new.handbrake, old.handbrake, "{mask:b}");
        }
    }

    #[test]
    fn gear_edges_fire_once_per_press() {
        let mut map = ActionMap::keyboard();
        map.bind(
            Action::Gear3,
            Source::Key(KeyCode::Digit3),
            Calibration::default(),
        );
        map.bind(
            Action::GearReverse,
            Source::Key(KeyCode::KeyR),
            Calibration::default(),
        );
        let mut actions = Actions::new(map, Pads::Off);
        let press = |actions: &mut Actions, keys: &[KeyCode]| {
            actions.update(|s| match s {
                Source::Key(k) => Some(f32::from(keys.contains(&k))),
                _ => None,
            });
            actions.shifts().collect::<Vec<_>>()
        };
        assert_eq!(press(&mut actions, &[KeyCode::KeyX]), [Shift::Up]);
        // Held: no new edge.
        assert_eq!(press(&mut actions, &[KeyCode::KeyX]), []);
        assert_eq!(press(&mut actions, &[]), []);
        assert_eq!(
            press(
                &mut actions,
                &[KeyCode::KeyZ, KeyCode::Digit3, KeyCode::KeyR]
            ),
            [Shift::Down, Shift::Gear(-1)]
        );
        assert_eq!(press(&mut actions, &[KeyCode::Digit3]), []);
    }

    /// Frames are PreUpdate samples; ticks are FixedUpdate runs that pop one
    /// request each. The earlier `just_pressed` inside FixedUpdate shifted
    /// twice in a two-tick frame and lost a press in a zero-tick frame.
    #[test]
    fn edge_queue_shifts_once_per_press_whatever_the_ticks_per_frame() {
        let mut actions = Actions::new(ActionMap::keyboard(), Pads::Off);
        let mut queue = ShiftQueue::default();
        let frame = |actions: &mut Actions, queue: &mut ShiftQueue, x: bool, ticks: usize| {
            actions.update(|s| match s {
                Source::Key(k) => Some(f32::from(x && k == KeyCode::KeyX)),
                _ => None,
            });
            for shift in actions.shifts() {
                queue.push(shift);
            }
            (0..ticks).filter_map(|_| queue.pop()).collect::<Vec<_>>()
        };
        // Two ticks in the press frame: one shift.
        assert_eq!(frame(&mut actions, &mut queue, true, 2), [Shift::Up]);
        assert_eq!(frame(&mut actions, &mut queue, false, 1), []);
        // Zero ticks in the press frame: the shift waits for the next tick.
        assert_eq!(frame(&mut actions, &mut queue, true, 0), []);
        assert_eq!(frame(&mut actions, &mut queue, true, 0), []);
        assert_eq!(frame(&mut actions, &mut queue, false, 1), [Shift::Up]);
        assert_eq!(frame(&mut actions, &mut queue, false, 3), []);
        // Two presses before a tick: one per tick, in order.
        frame(&mut actions, &mut queue, true, 0);
        frame(&mut actions, &mut queue, false, 0);
        frame(&mut actions, &mut queue, true, 0);
        assert_eq!(frame(&mut actions, &mut queue, false, 1), [Shift::Up]);
        assert_eq!(frame(&mut actions, &mut queue, false, 1), [Shift::Up]);
        // Bounded while no tick runs.
        for _ in 0..20 {
            frame(&mut actions, &mut queue, true, 0);
            frame(&mut actions, &mut queue, false, 0);
        }
        assert_eq!(queue.0.len(), ShiftQueue::CAPACITY);
    }

    #[test]
    fn pad_preset_bindings_and_overrides() {
        let preset = action_map::read(
            r#"<ActionMap deviceType="win_xinput" schemeType="xinputScheme" priority="6">
<Action actionName="Accelerate"><Axis axisName="win_con_xi_buttonRightTrigger" deviceName="win_xinput" baseCalibration="uniDirectionalPositive" deadZone="0.0" saturation="1.0"/></Action>
<Action actionName="Steer Left"><Axis axisName="win_con_xi_analogLeftStickX" deviceName="win_xinput" baseCalibration="biDirectionalLower" deadZone="0.2" saturation="1.0"/></Action>
<Action actionName="Steer Right"><Axis axisName="win_con_xi_analogLeftStickX" deviceName="win_xinput" baseCalibration="biDirectionalUpper" deadZone="0.2" saturation="1.0"/></Action>
<Action actionName="Gear 1"><Axis axisName="unmapped" deviceName="win_xinput" baseCalibration="uniDirectionalPositive"/></Action>
<Action actionName="Pause"><Axis axisName="win_key_escape" deviceName="Keyboard" baseCalibration="uniDirectionalPositive"/></Action>
<Action actionName="Menu Left"><Axis axisName="win_con_xi_buttonDPadLeft" deviceName="win_xinput" baseCalibration="uniDirectionalPositive"/></Action>
<Action actionName="Boost"><Axis axisName="win_con_xi_buttonTurbo" deviceName="win_xinput" baseCalibration="uniDirectionalPositive"/></Action>
</ActionMap>"#,
        )
        .unwrap();
        let (map, unknown) = ActionMap::pad(&preset);
        assert_eq!(unknown, ["win_con_xi_buttonTurbo"]);
        assert_eq!(
            map.of(Action::Accelerate)[0].source,
            Source::PadButton(GamepadButton::RightTrigger2)
        );
        assert_eq!(map.of(Action::Gear1)[0].source, Source::Unmapped);
        assert!(map.of(Action::Pause).is_empty());
        let steer = map.of(Action::SteerRight)[0].calibration;
        assert_eq!(
            (steer.kind, steer.dead_zone, steer.saturation),
            (BiUpper, 0.2, 1.)
        );
        // No pad connected: idle 0.5 on the stick, nothing steers.
        let mut actions = Actions::new(map.clone(), Pads::Any);
        actions.update(|_| None);
        assert_eq!(actions.controls().steering, 0.);
        // A stick at 0.5 + 0.5 * 0.6 = 0.8 with dz 0.2: half lock right.
        let pad = |x: f32| {
            move |s: Source| match s {
                Source::PadAxis(_) => Some(0.5 + 0.5 * x),
                _ => Some(0.),
            }
        };
        actions.update(pad(0.6));
        assert_eq!(
            actions.controls().steering,
            -((0.8 - 0.6) * (1. / (1. - 0.6f32)))
        );
        // Advanced Controls steering dead zone 0: the same stick steers more.
        let settings = Settings::parse("steering_deadzone=0").unwrap();
        let mut tuned = map.clone();
        settings.tune(&mut tuned).unwrap();
        let steer = tuned.of(Action::SteerRight)[0].calibration;
        assert_eq!((steer.dead_zone, steer.saturation), (0., 1.));
        let mut actions = Actions::new(tuned, Pads::Any);
        actions.update(pad(0.6));
        assert!(-actions.controls().steering > 0.5);
        // A dead zone at or above the saturation is refused.
        let mut bad = map;
        assert!(
            Settings::parse("steering_deadzone=1")
                .unwrap()
                .tune(&mut bad)
                .is_err()
        );
    }

    #[test]
    fn the_pad_right_stick_drives_the_fe_view_tweak() {
        // The shipped preset 4 entries (calibration defaults, no dead zone given).
        let preset = action_map::read(
            r#"<ActionMap deviceType="win_xinput" schemeType="xinputScheme" priority="6">
<Action actionName="Fe View Tweak Left"><Axis axisName="win_con_xi_analogRightStickX" deviceName="win_xinput" baseCalibration="biDirectionalLower"/></Action>
<Action actionName="Fe View Tweak Right"><Axis axisName="win_con_xi_analogRightStickX" deviceName="win_xinput" baseCalibration="biDirectionalUpper"/></Action>
<Action actionName="Fe View Tweak Up"><Axis axisName="win_con_xi_analogRightStickY" deviceName="win_xinput" baseCalibration="biDirectionalLower"/></Action>
<Action actionName="Fe View Tweak Down"><Axis axisName="win_con_xi_analogRightStickY" deviceName="win_xinput" baseCalibration="biDirectionalUpper"/></Action>
</ActionMap>"#,
        )
        .unwrap();
        let (map, unknown) = ActionMap::pad(&preset);
        assert!(unknown.is_empty());
        let mut actions = Actions::new(map, Pads::Any);
        actions.update(|_| None);
        assert_eq!(actions.fe_view_tweak(), [0., 0.]);
        // Right stick fully right and fully up (pad_raw: x 1.0, y flipped to 0.0).
        actions.update(|s| match s {
            Source::PadAxis(GamepadAxis::RightStickX) => Some(1.),
            Source::PadAxis(GamepadAxis::RightStickY) => Some(0.),
            _ => Some(0.5),
        });
        let [x, y] = actions.fe_view_tweak();
        assert!(x > 0.99 && y > 0.99, "{x} {y}");
        // The keyboard preset leaves them unmapped.
        let keys = ActionMap::keyboard();
        assert!(keys.of(Action::FeViewTweakLeft).is_empty());
    }

    #[test]
    fn settings_parse_and_device_class() {
        let s =
            Settings::parse("device=pad, brake_saturation=0.9 # comment\naccelerate_deadzone=0.1")
                .unwrap();
        assert_eq!(s.device, Device::Pad);
        assert_eq!(s.brake.saturation, Some(0.9));
        assert_eq!(s.accelerate.dead_zone, Some(0.1));
        assert_eq!(Settings::parse(&s.to_string()).unwrap(), s);
        assert!(Settings::parse("device=joystick").is_err());
        assert!(Settings::parse("steering_deadzone=2").is_err());
        assert!(Settings::parse("speed=1").is_err());
        let mut a = Assists::default();
        Settings::parse("device=wheel").unwrap().apply_class(&mut a);
        assert_eq!(a.input, Input::Wheel);
        Settings::parse("device=pad").unwrap().apply_class(&mut a);
        assert_eq!(a.input, Input::Keyboard);
        let mut w = Assists {
            input: Input::Wheel,
            ..Assists::default()
        };
        Settings::default().apply_class(&mut w);
        assert_eq!(w.input, Input::Wheel);
        assert_eq!(
            Settings::parse("device=keyboard").unwrap().pads(),
            Pads::Off
        );
        assert_eq!(Settings::parse("device=pad").unwrap().pads(), Pads::Any);
        assert_eq!(Settings::default().pads(), Pads::Recognised);
    }

    #[test]
    fn phone_settings_parse_round_trip_and_stay_out_of_the_desktop_line() {
        use crate::touch_controls::Steering;
        // Defaults print exactly as before P11.
        assert_eq!(Settings::default().to_string(), "device=auto");
        assert!(!Settings::default().touch_active(false));
        assert!(Settings::default().touch_active(true));
        let s = Settings::parse(
            "touch=on tilt=on touch_steering=tilt tilt_max_angle=25 tilt_neutral=-4.5 tilt_smoothing=0",
        )
        .unwrap();
        assert!(s.touch_active(false));
        let tilt = |max_angle, neutral, smoothing| Steering::Tilt(crate::tilt::Settings { max_angle, neutral, smoothing });
        assert_eq!(s.steering_by_touch(), tilt(25., Some(-4.5), 0.));
        assert_eq!(Settings::parse(&s.to_string()).unwrap(), s);
        assert_eq!(Settings::default().steering_by_touch(), Steering::Tilt(crate::tilt::Settings::default()));
        for (text, steering) in [
            ("tilt=off", Steering::Drag),
            ("touch_steering=drag", Steering::Drag),
            ("touch_steering=drag touch_mirrored=on touch_layout=drag.gas:-20:0:120:80", Steering::Drag),
            ("touch_steering=buttons", Steering::Buttons),
            ("tilt=on touch_steering=stick", Steering::Stick),
        ] {
            let s = Settings::parse(text).unwrap();
            assert_eq!(s.steering_by_touch(), steering, "{text}");
            assert_eq!(Settings::parse(&s.to_string()).unwrap(), s, "{text}");
        }
        assert!(!Settings::parse("touch=off").unwrap().touch_active(true));
        assert_eq!(Settings::parse("touch=auto").unwrap().touch, None);
        assert_eq!(
            Settings::parse("tilt_neutral=auto").unwrap().tilt_neutral,
            None
        );
        for bad in [
            "tilt=auto",
            "touch=maybe",
            "touch_steering=wheel",
            "tilt_max_angle=2",
            "tilt_max_angle=120",
            "tilt_neutral=100",
            "tilt_smoothing=-1",
            "tilt_max_angle=auto",
        ] {
            assert!(Settings::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn touch_zones_drive_like_keys_and_tilt_like_a_pad_stick() {
        use crate::touch_controls::{Button as B, Steering};
        let mut actions = Actions::new(ActionMap::touch(Steering::Stick), Pads::Off);
        let run = |actions: &mut Actions, held: &[B], tilt: Option<f32>| {
            actions.update(|s| match s {
                Source::Touch(b) => Some(f32::from(held.contains(&b))),
                Source::TouchSteer => tilt,
                _ => None,
            });
            actions.controls()
        };
        // Idle, no tilt reading yet: centred, +0.0 like the keyboard.
        let c = run(&mut actions, &[], None);
        assert_eq!((c.throttle, c.brake, c.handbrake), (0., 0., false));
        assert_eq!(c.steering.to_bits(), 0f32.to_bits());
        // Full pedals and the handbrake are exact 0/1.
        let c = run(
            &mut actions,
            &[B::Throttle, B::Brake, B::Handbrake],
            Some(0.5),
        );
        assert_eq!((c.throttle, c.brake, c.handbrake), (1., 1., true));
        assert_eq!(c.steering.to_bits(), 0f32.to_bits());
        // A pedal pressed half way arrives half way.
        actions.update(|s| (s == Source::Touch(B::Throttle)).then_some(0.5));
        assert_eq!(actions.controls().throttle, 0.5);
        // Tilt: raw 0.5 + 0.5 t, dz 0.05, sat 1, positive right -> negative
        // (right) port steering.
        let steer = |actions: &mut Actions, t: f32| run(actions, &[], Some(0.5 + 0.5 * t)).steering;
        assert_eq!(steer(&mut actions, 0.04), 0.);
        assert_eq!(steer(&mut actions, 1.), -1.);
        assert_eq!(steer(&mut actions, -1.), 1.);
        let half = steer(&mut actions, 0.525);
        assert!((half + 0.5).abs() < 1e-5, "{half}");
        // The Advanced Controls override reaches the tilt bindings.
        actions
            .calibrate(
                Action::SteerRight,
                Tune {
                    dead_zone: Some(0.5),
                    saturation: None,
                },
            )
            .unwrap();
        assert_eq!(steer(&mut actions, 0.45), 0.);
        // Gear buttons edge once per press.
        run(&mut actions, &[B::GearUp, B::MenuBack], None);
        assert_eq!(actions.shifts().collect::<Vec<_>>(), vec![Shift::Up]);
        assert!(actions.pressed(Action::MenuBack) && !actions.pressed(Action::ReplayExit));
        run(&mut actions, &[B::GearUp], None);
        assert_eq!(actions.shifts().count(), 0);
        // A replay's buttons do what its keys do, and nothing in the menus.
        for (button, action) in [
            (B::ReplayBack, Action::ReplayExit),
            (B::ReplayLapNext, Action::ReplayNextLap),
            (B::ReplayPause, Action::ReplayPause),
            (B::ReplayView, Action::ReplayNextCamera),
            (B::ReplayFlashback, Action::ReplayJumpIn),
            (B::ReplaySave, Action::ReplaySave),
        ] {
            run(&mut actions, &[], None);
            run(&mut actions, &[button], None);
            assert!(actions.pressed(action) && !actions.pressed(Action::MenuBack) && !actions.pressed(Action::Pause));
        }
        run(&mut actions, &[B::ReplayRewind], None);
        assert_eq!((actions.value(Action::ReplayRewind), actions.value(Action::ReplayFastForward)), (1., 0.));
        // The steering buttons are full lock, like the arrow keys.
        let mut actions = Actions::new(ActionMap::touch(Steering::Buttons), Pads::Off);
        assert_eq!(run(&mut actions, &[B::SteerLeft], None).steering, 1.);
        assert_eq!(run(&mut actions, &[B::SteerRight], None).steering, -1.);
    }

    #[test]
    fn only_gamepads_take_the_pad_preset_by_default() {
        assert!(recognised("Xbox Controller", Some(0x045e)).is_ok());
        assert!(recognised("Controller (XBOX 360 For Windows)", None).is_ok());
        assert!(recognised("Wireless Gamepad F710", Some(0x046d)).is_ok());
        assert!(recognised("FANATEC CSL Elite Wheel Base", Some(0x0eb7)).is_err());
        assert!(recognised("Pad", Some(0x0eb7)).is_err());
        assert!(recognised("Logitech G29 Driving Force Racing Wheel", Some(0x046d)).is_err());
        assert!(recognised("T-Rudder pedals", None).is_err());
        assert!(recognised("HID-compliant game controller joystick", None).is_err());
        assert!(recognised("Unknown device", None).is_err());
        // A pad Android classified keeps only the wheel guard.
        assert!(recognised("8BitDo Pro 2", Some(0x2dc8)).is_err());
        assert!(not_a_wheel("8BitDo Pro 2", Some(0x2dc8)).is_ok());
        assert!(not_a_wheel("DualSense Wireless Controller", Some(0x054c)).is_ok());
        assert!(not_a_wheel("Thrustmaster T300RS Racing wheel", Some(0x044f)).is_err());
        assert!(not_a_wheel("Logitech G29 Driving Force Racing Wheel", Some(0x046d)).is_err());
    }

    #[test]
    fn pass_through_pad_settings_keep_raw_values() {
        let s = passthrough();
        assert_eq!(s.default_axis_settings.clamp(0.01), 0.01);
        assert_eq!(s.default_axis_settings.clamp(-0.04), -0.04);
        assert_eq!(s.default_axis_settings.threshold(), 0.);
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT purchased source"]
    fn shipped_pad_preset_reads_without_unknown_axes() {
        let root = std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT required");
        let (actions, pad) =
            load(std::path::Path::new(&root), &Settings::default(), false).unwrap();
        assert_eq!(actions.pads, Pads::Recognised);
        assert_eq!(pad, "actionMapPreset4");
        let left = actions.map.of(Action::SteerLeft);
        // Keyboard Left/A, then the pad's left stick and D-pad.
        assert_eq!(left.len(), 4);
        assert_eq!(left[2].source, Source::PadAxis(GamepadAxis::LeftStickX));
        assert_eq!(
            (left[2].calibration.kind, left[2].calibration.dead_zone),
            (BiLower, 0.2)
        );
        assert_eq!(
            actions.map.of(Action::Accelerate)[2].source,
            Source::PadButton(GamepadButton::RightTrigger2)
        );
        assert_eq!(
            actions.map.of(Action::Handbrake)[1].source,
            Source::PadButton(GamepadButton::East)
        );
        assert_eq!(
            actions.map.of(Action::GearUp)[1].source,
            Source::PadButton(GamepadButton::South)
        );
        let (keyboard, off) = load(
            std::path::Path::new(&root),
            &Settings::parse("device=keyboard").unwrap(),
            false,
        )
        .unwrap();
        assert_eq!(off, "off");
        assert_eq!(keyboard.map, ActionMap::keyboard());
    }

    /// A fake wheel record for the gating tests: axes raw/65536, buttons as a mask.
    #[derive(Clone, Copy)]
    struct Rig {
        axes: [Option<f32>; 8],
        buttons: u64,
    }

    impl Rig {
        /// Centred steering, inverted pedals on Y and Rz at the top (released), handbrake axis
        /// Rx at 0, nothing pressed.
        fn neutral() -> Self {
            let mut axes = [None; 8];
            axes[0] = Some(0.5);
            axes[1] = Some(65535. / 65536.);
            axes[3] = Some(0.);
            axes[5] = axes[1];
            Self { axes, buttons: 0 }
        }

        fn raw(&self, source: Source) -> Option<f32> {
            match source {
                Source::WheelAxis(i) => self.axes[usize::from(i)],
                Source::WheelButton(b) => Some(f32::from(u8::from(self.buttons >> b & 1 != 0))),
                _ => None,
            }
        }
    }

    /// One frame as `sample` runs it: arm, then update with the wheel gated.
    fn wheel_frame(actions: &mut Actions, rig: Option<Rig>) -> (Option<WheelArm>, Vec<Shift>) {
        let raw = |source| rig.and_then(|r| r.raw(source));
        let change = actions.arm_wheel(rig.is_some(), raw);
        let armed = actions.wheel_armed;
        actions.update_with(raw, armed);
        (change, actions.shifts().collect())
    }

    fn h_pattern_keys() -> WheelKeys {
        WheelKeys {
            gears: [Some(8), Some(9), Some(10), Some(11), Some(12), Some(13), Some(14)],
            handbrake_axis: Some((3, false)),
            ..WheelKeys::default()
        }
    }

    #[test]
    fn lost_wheel_reads_released_and_rearms_only_on_a_neutral_frame() {
        let (map, missing) = ActionMap::generic_wheel(&h_pattern_keys(), |_| true);
        assert!(missing.is_empty());
        let mut a = Actions::new(map, Pads::Any);
        // Before the first poll: inverted pedals read released, not B7C120's idle full.
        assert_eq!(wheel_frame(&mut a, None), (None, vec![]));
        assert_eq!(a.controls().throttle, 0.);
        assert_eq!(a.controls().brake, 0.);
        let mut driving = Rig::neutral();
        driving.axes[0] = Some(0.75);
        driving.axes[1] = Some(0.);
        driving.buttons = 1 << 10;
        // Live but held at start: still released, logged once.
        assert_eq!(wheel_frame(&mut a, Some(driving)), (Some(WheelArm::Held), vec![]));
        assert_eq!(wheel_frame(&mut a, Some(driving)), (None, vec![]));
        assert_eq!(a.controls().throttle, 0.);
        // Neutral (steering may stay turned): armed, no edge.
        let mut turned = Rig::neutral();
        turned.axes[0] = Some(0.9);
        assert_eq!(wheel_frame(&mut a, Some(turned)), (Some(WheelArm::Armed), vec![]));
        assert!(a.controls().steering < -0.7);
        assert_eq!(wheel_frame(&mut a, Some(driving)), (None, vec![Shift::Gear(3)]));
        assert_eq!(a.controls().throttle, 1.);
        // The mock device: Some, None, None, Some (held through the loss).
        assert_eq!(wheel_frame(&mut a, None), (Some(WheelArm::Lost), vec![]));
        let c = a.controls();
        assert_eq!((c.throttle, c.brake, c.steering, c.handbrake), (0., 0., 0., false));
        assert!(!a.down(Action::Gear3));
        assert_eq!(wheel_frame(&mut a, None), (None, vec![]));
        assert_eq!(wheel_frame(&mut a, Some(driving)), (Some(WheelArm::Held), vec![]), "no gear latched on return");
        assert_eq!(a.controls().throttle, 0.);
        assert_eq!(wheel_frame(&mut a, Some(Rig::neutral())), (Some(WheelArm::Armed), vec![]));
        assert_eq!(wheel_frame(&mut a, Some(driving)), (None, vec![Shift::Gear(3)]));
    }

    #[test]
    fn generic_wheel_h_pattern_and_analog_handbrake() {
        let (map, missing) = ActionMap::generic_wheel(&h_pattern_keys(), |_| true);
        assert!(missing.is_empty());
        let mut a = Actions::new(map, Pads::Any);
        let mut rig = Rig::neutral();
        assert_eq!(wheel_frame(&mut a, Some(rig)).0, Some(WheelArm::Armed));
        for (button, gear) in [(8, 1), (9, 2), (10, 3), (11, 4), (12, 5), (13, 6), (14, -1)] {
            rig.buttons = 1 << button;
            assert_eq!(wheel_frame(&mut a, Some(rig)).1, vec![Shift::Gear(gear)]);
            assert_eq!(wheel_frame(&mut a, Some(rig)).1, vec![], "one edge per press");
            // Neutral (no gear button): no shift, as with the original's G25 preset.
            rig.buttons = 0;
            assert_eq!(wheel_frame(&mut a, Some(rig)).1, vec![]);
        }
        // Analog handbrake: engaged above half travel; the button still works.
        for (pull, engaged) in [(0.25, false), (0.75, true), (0., false)] {
            rig.axes[3] = Some(pull);
            wheel_frame(&mut a, Some(rig));
            assert_eq!(a.controls().handbrake, engaged, "{pull}");
        }
        rig.buttons = 1 << 6;
        wheel_frame(&mut a, Some(rig));
        assert!(a.controls().handbrake);
        // Inverted handbrake axis, and a handbrake axis the device lacks.
        let keys = WheelKeys { handbrake_axis: Some((6, true)), ..WheelKeys::default() };
        let (map, _) = ActionMap::generic_wheel(&keys, |_| true);
        let mut a = Actions::new(map, Pads::Any);
        let mut rig = Rig::neutral();
        rig.axes[6] = Some(65535. / 65536.);
        assert_eq!(wheel_frame(&mut a, Some(rig)).0, Some(WheelArm::Armed));
        rig.axes[6] = Some(0.1);
        wheel_frame(&mut a, Some(rig));
        assert!(a.controls().handbrake);
        let (_, missing) = ActionMap::generic_wheel(&keys, |axis| axis != 6);
        assert_eq!(missing, ["axisSlider0"]);
        // Defaults bind no gear buttons and no handbrake axis.
        let (map, _) = ActionMap::generic_wheel(&WheelKeys::default(), |_| true);
        assert!(map.of(Action::Gear1).is_empty() && map.of(Action::GearReverse).is_empty());
        assert_eq!(map.of(Action::Handbrake).len(), 1);
    }

    #[test]
    fn wheel_shifter_and_handbrake_settings_round_trip() {
        let s = Settings::parse(
            "wheel_gear1=8 wheel_gear2=button9 wheel_gear6=13 wheel_gear_reverse=14 wheel_handbrake_axis=-Slider1",
        )
        .unwrap();
        assert_eq!(s.wheel.gears, [Some(8), Some(9), None, None, None, Some(13), Some(14)]);
        assert_eq!(s.wheel.handbrake_axis, Some((7, true)));
        assert_eq!(Settings::parse(&s.to_string()).unwrap(), s);
        assert_eq!(Settings::parse("wheel_handbrake_axis=rx").unwrap().wheel.handbrake_axis, Some((3, false)));
        assert!(Settings::parse("wheel_gear7=1").is_err());
        assert!(Settings::parse("wheel_gear1=64").is_err());
        assert!(Settings::parse("wheel_handbrake_axis=throttle").is_err());
    }
}
