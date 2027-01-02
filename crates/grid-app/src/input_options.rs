//! The input device, force feedback, dead zone and phone rows of PC
//! Settings > Controls (row 405, owner decision Q54), over the `[input]`
//! section ([`crate::input::Settings`], docs/SETTINGS.md).
//!
//! - Force feedback's switch and its three strengths are the original's
//!   (`forcefeedback`, `feedback_force`, `_friction`, `_effects`, 0..10);
//!   the dead zones and saturations are its Advanced Controls, here for
//!   every device. The rest is AUTHORED.
//! - A dead zone without a value of its own is the device preset's; the row
//!   shows the one in use, and reset to default gives the preset's back.
//! - The dead zones, the player's own keys (bindings.rs) and the strengths apply at once
//!   ([`apply`], ffb.rs); the device and the phone controls at the next race.
use crate::button_art::Family;
use crate::front_end::{FrontEnd, cycle};
use crate::input::{Action, Actions, Device, Settings, TouchSteering};
use crate::pause_menu::{Field, Options};
use bevy::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row {
    Device,
    Pictures,
    Feedback,
    /// `feedback_force`, `feedback_friction`, `feedback_effects`.
    Strength(usize),
    /// Steering, accelerate, brake; dead zone, saturation.
    Tune(usize, usize),
    Touch,
    Steering,
    Sensitivity,
    DeadZone,
    Mirrored,
    /// Opens the layout editor (touch_editor.rs).
    Layout,
    TiltAngle,
    TiltNeutral,
    TiltSmoothing,
}

/// (row, label or language id, help line).
pub const ROWS: [(Row, &str, &str); 21] = [
    (
        Row::Device,
        "Input device",
        "Auto: the keyboard, any known gamepad and a connected wheel. Keyboard: gamepads are not read. Gamepad: every connected gamepad, also unknown ones. Wheel: steering without the keyboard's and gamepad's help.",
    ),
    (Row::Pictures, "Button pictures", "Whose buttons the menus show for a gamepad. Auto: as the connected gamepad has them."),
    (Row::Feedback, "Force feedback", "The wheel's forces, or the gamepad's or phone's vibration."),
    (Row::Strength(0), "Force strength", "How strongly the wheel turns against you in corners and hits."),
    (Row::Strength(1), "Friction strength", "How heavy the wheel feels when it turns."),
    (Row::Strength(2), "Effects strength", "Bumps, kerbs, gravel and wheelspin."),
    (Row::Tune(0, 0), "controllerSetup_steerDeadzone", "How far the steering moves before the car answers."),
    (Row::Tune(0, 1), "controllerSetup_steerSaturation", "Where the steering already counts as full."),
    (Row::Tune(1, 0), "controllerSetup_accDeadzone", "How far the throttle moves before the car answers."),
    (Row::Tune(1, 1), "controllerSetup_accSaturation", "Where the throttle already counts as full."),
    (Row::Tune(2, 0), "controllerSetup_brkDeadzone", "How far the brake moves before the car answers."),
    (Row::Tune(2, 1), "controllerSetup_brkSaturation", "Where the brake already counts as full."),
    (Row::Touch, "Touch controls", "Buttons on the screen. Auto: shown when there is a touch screen."),
    (
        Row::Steering,
        "Steering",
        "Tilt: turn the phone. Drag: pull your left thumb sideways, from wherever it touches. Buttons: left and right. Stick: a round stick on the screen.",
    ),
    (Row::Sensitivity, "Touch sensitivity", "How far your thumb moves for full steering when you drag or use the stick. More: a shorter way."),
    (Row::DeadZone, "Touch dead zone", "How far your thumb moves on the drag area or the stick before the car answers."),
    (Row::Mirrored, "Left-handed layout", "Gas and brake on the left, steering on the right."),
    (Row::Layout, "Edit touch layout", "Move each button, and change its size and opacity. Every way of steering keeps its own layout."),
    (Row::TiltAngle, "Tilt for full lock", "How far you turn the phone for full steering."),
    (Row::TiltNeutral, "Straight ahead", "Auto: how you hold the phone when you start to drive, and again with CENTRE. Or a fixed angle."),
    (Row::TiltSmoothing, "Tilt smoothing", "More smoothing is calmer, less answers faster."),
];

/// The rows of a section that this platform has.
pub fn section(name: &str) -> Vec<Row> {
    let phone = crate::mobile::enabled();
    ROWS.iter()
        .map(|r| r.0)
        .filter(|row| match row {
            Row::Device | Row::Pictures => name == "device",
            Row::Feedback | Row::Strength(_) => name == "feedback",
            Row::Tune(..) => name == "tunes",
            Row::Touch
            | Row::Steering
            | Row::Sensitivity
            | Row::DeadZone
            | Row::Mirrored
            | Row::Layout
            | Row::TiltAngle
            | Row::TiltNeutral
            | Row::TiltSmoothing => name == "phone" && phone,
        })
        .collect()
}

pub fn row(row: Row) -> &'static (Row, &'static str, &'static str) {
    ROWS.iter().find(|r| r.0 == row).unwrap_or(&ROWS[0])
}

const ANGLES: [f32; 2] = [10., 60.];
const ANGLE_STEP: f32 = 5.;
const SMOOTHING: [f32; 2] = [0., 0.5];
const SMOOTHING_STEP: f32 = 0.05;
const SENSITIVITY: [f32; 2] = [0., 1.];
const DEAD_ZONE: [f32; 2] = [0., 0.5];
const TOUCH_STEP: f32 = 0.05;

/// `value`, or nothing when it is the standard one, so that no key is saved.
fn unless(value: f32, standard: f32) -> Option<f32> {
    (value != standard).then_some(value)
}

fn tilt(input: &Settings) -> crate::tilt::Settings {
    input.tilt_settings()
}

/// `value` one `step` up or down, on the steps between `ends`.
fn stepped(value: f32, ends: [f32; 2], step: f32, up: bool) -> f32 {
    let at = (value - ends[0]) / step;
    let next = if up { (at + 1e-3).floor() + 1. } else { (at - 1e-3).ceil() - 1. };
    round(next.clamp(0., (ends[1] - ends[0]) / step) * step + ends[0])
}

fn placed(at: f32, ends: [f32; 2], step: f32) -> f32 {
    round((at.clamp(0., 1.) * (ends[1] - ends[0]) / step).round() * step + ends[0])
}

/// To hundredths, so the file stays readable.
fn round(value: f32) -> f32 {
    (value * 100.).round() / 100.
}

/// The dead zone and saturation of steering, throttle or brake.
fn group_of(input: &mut Settings, group: usize) -> &mut crate::input::Tune {
    match group {
        0 => &mut input.steering,
        1 => &mut input.accelerate,
        _ => &mut input.brake,
    }
}

impl Row {
    fn tuned(self, input: &mut Settings, options: &Options) {
        if let Row::Tune(group, which) = self {
            let value = Some(f32::from(options.tunes[group][which]) / 100.);
            let tune = group_of(input, group);
            if which == 0 {
                tune.dead_zone = value;
            } else {
                tune.saturation = value;
            }
        }
    }

    pub fn step(self, input: &mut Settings, options: &mut Options, up: bool) {
        match self {
            Row::Device => {
                let mut choices = vec![Device::Auto, Device::Keyboard, Device::Pad];
                if cfg!(windows) || input.device == Device::Wheel {
                    choices.push(Device::Wheel);
                }
                input.device = cycle(&choices, input.device, up);
            }
            Row::Pictures => {
                input.pictures = cycle(&[None, Some(Family::Xbox), Some(Family::PlayStation)], input.pictures, up);
            }
            Row::Feedback => input.force_feedback = input.force_feedback().then_some(false),
            Row::Strength(i) => {
                let now = input.feedback[i].unwrap_or(5);
                let next = if up { (now + 1).min(10) } else { now.saturating_sub(1) };
                input.feedback[i] = (next != 5).then_some(next);
            }
            Row::Tune(group, which) => {
                let before = options.tunes;
                crate::pause_menu::change(options, Field::Tune(group, which), up);
                if options.tunes != before {
                    self.tuned(input, options);
                }
            }
            Row::Touch => input.touch = cycle(&[None, Some(true), Some(false)], input.touch, up),
            Row::Steering => {
                let choices = TouchSteering::ALL.map(|(steering, _)| steering);
                input.touch_steering = Some(cycle(&choices, input.touch_steering(), up));
            }
            Row::Sensitivity => {
                let feel = input.touch_feel();
                input.touch_sensitivity = unless(stepped(feel.sensitivity, SENSITIVITY, TOUCH_STEP, up), 0.5);
            }
            Row::DeadZone => {
                input.touch_dead_zone = unless(stepped(input.touch_feel().dead_zone, DEAD_ZONE, TOUCH_STEP, up), 0.);
            }
            Row::Mirrored => input.touch_mirrored = !input.touch_mirrored,
            Row::Layout => {}
            Row::TiltAngle => {
                input.tilt_max_angle = Some(stepped(tilt(input).max_angle, ANGLES, ANGLE_STEP, up));
            }
            Row::TiltNeutral => {
                let angles: Vec<Option<f32>> =
                    std::iter::once(None).chain((-12..=12i8).map(|n| Some(f32::from(n) * 5.))).collect();
                input.tilt_neutral = cycle(&angles, input.tilt_neutral, up);
            }
            Row::TiltSmoothing => {
                input.tilt_smoothing = Some(stepped(tilt(input).smoothing, SMOOTHING, SMOOTHING_STEP, up));
            }
        }
    }

    /// The place on the row's slider, 0..1.
    pub fn slider(self, input: &Settings, options: &Options) -> Option<f32> {
        let place = |v: f32, ends: [f32; 2]| ((v - ends[0]) / (ends[1] - ends[0])).clamp(0., 1.);
        match self {
            Row::Strength(i) => Some(input.feedback_gains()[i]),
            Row::Tune(group, which) => crate::pause_menu::slider(options, Field::Tune(group, which)),
            Row::Sensitivity => Some(place(input.touch_feel().sensitivity, SENSITIVITY)),
            Row::DeadZone => Some(place(input.touch_feel().dead_zone, DEAD_ZONE)),
            Row::TiltAngle => Some(place(tilt(input).max_angle, ANGLES)),
            Row::TiltSmoothing => Some(place(tilt(input).smoothing, SMOOTHING)),
            _ => None,
        }
    }

    pub fn slide(self, input: &mut Settings, options: &mut Options, at: f32) {
        match self {
            Row::Strength(i) => {
                let next = (at.clamp(0., 1.) * 10.).round() as u8;
                input.feedback[i] = (next != 5).then_some(next);
            }
            Row::Tune(group, which) => {
                let before = options.tunes;
                crate::pause_menu::slide(options, Field::Tune(group, which), at);
                if options.tunes != before {
                    self.tuned(input, options);
                }
            }
            Row::Sensitivity => input.touch_sensitivity = unless(placed(at, SENSITIVITY, TOUCH_STEP), 0.5),
            Row::DeadZone => input.touch_dead_zone = unless(placed(at, DEAD_ZONE, TOUCH_STEP), 0.),
            Row::TiltAngle => input.tilt_max_angle = Some(placed(at, ANGLES, ANGLE_STEP)),
            Row::TiltSmoothing => input.tilt_smoothing = Some(placed(at, SMOOTHING, SMOOTHING_STEP)),
            _ => {}
        }
    }

    pub fn copy(self, from: (&Settings, &Options), to: (&mut Settings, &mut Options)) {
        let (source, input) = (from.0, to.0);
        match self {
            Row::Device => input.device = source.device,
            Row::Pictures => input.pictures = source.pictures,
            Row::Feedback => input.force_feedback = source.force_feedback,
            Row::Strength(i) => input.feedback[i] = source.feedback[i],
            Row::Tune(group, which) => {
                let of = [source.steering, source.accelerate, source.brake][group];
                let tune = group_of(input, group);
                if which == 0 {
                    tune.dead_zone = of.dead_zone;
                } else {
                    tune.saturation = of.saturation;
                }
                to.1.tunes[group][which] = from.1.tunes[group][which];
            }
            Row::Touch => input.touch = source.touch,
            Row::Steering => (input.touch_steering, input.tilt) = (source.touch_steering, source.tilt),
            Row::Sensitivity => input.touch_sensitivity = source.touch_sensitivity,
            Row::DeadZone => input.touch_dead_zone = source.touch_dead_zone,
            Row::Mirrored => input.touch_mirrored = source.touch_mirrored,
            Row::Layout => input.touch_layout = source.touch_layout,
            Row::TiltAngle => input.tilt_max_angle = source.tilt_max_angle,
            Row::TiltNeutral => input.tilt_neutral = source.tilt_neutral,
            Row::TiltSmoothing => input.tilt_smoothing = source.tilt_smoothing,
        }
    }

    pub fn value(self, input: &Settings, options: &Options) -> String {
        let on = |on: bool| if on { "On" } else { "Off" }.to_owned();
        match self {
            Row::Device => match input.device {
                Device::Auto => "Auto",
                Device::Keyboard => "Keyboard",
                Device::Pad => "Gamepad",
                Device::Wheel => "Wheel",
            }
            .into(),
            Row::Pictures => input.pictures.map_or("Auto", Family::name).into(),
            Row::Feedback => on(input.force_feedback()),
            Row::Strength(i) => input.feedback[i].unwrap_or(5).to_string(),
            Row::Tune(group, which) => format!("{}%", options.tunes[group][which]),
            Row::Touch => input.touch.map_or("Auto".into(), on),
            Row::Steering => match input.touch_steering() {
                TouchSteering::Tilt => "Tilt",
                TouchSteering::Drag => "Drag",
                TouchSteering::Buttons => "Buttons",
                TouchSteering::Stick => "Stick",
            }
            .into(),
            Row::Sensitivity => format!("{:.0}%", input.touch_feel().sensitivity * 100.),
            Row::DeadZone => format!("{:.0}%", input.touch_feel().dead_zone * 100.),
            Row::Mirrored => on(input.touch_mirrored),
            Row::Layout => if input.touch_layout == Default::default() { "Standard" } else { "Changed" }.into(),
            Row::TiltAngle => format!("{}°", tilt(input).max_angle),
            Row::TiltNeutral => input.tilt_neutral.map_or("Auto".into(), |v| format!("{v}°")),
            Row::TiltSmoothing => format!("{:.2} s", tilt(input).smoothing),
        }
    }

    /// Why the row does nothing now, if so.
    pub fn off(self, input: &Settings) -> Option<&'static str> {
        let has_feedback = cfg!(any(windows, target_os = "android", target_os = "macos"));
        match self {
            Row::Feedback | Row::Strength(_) if !has_feedback => Some("Not used on this device."),
            Row::Strength(_) if !input.force_feedback() => Some("Needs force feedback on."),
            Row::Sensitivity | Row::DeadZone | Row::Mirrored | Row::Layout if input.touch == Some(false) => {
                Some("Needs touch controls.")
            }
            Row::Sensitivity | Row::DeadZone
                if !matches!(input.touch_steering(), TouchSteering::Drag | TouchSteering::Stick) =>
            {
                Some("Needs steering by dragging or the stick.")
            }
            Row::TiltAngle | Row::TiltNeutral | Row::TiltSmoothing if input.touch_steering() != TouchSteering::Tilt => {
                Some("Needs steering by tilt.")
            }
            _ => None,
        }
    }

    /// Whether a change reaches the running race; `feedback`: it has force
    /// feedback running.
    pub fn live(self, feedback: bool) -> bool {
        match self {
            Row::Feedback => feedback,
            Row::Pictures | Row::Strength(_) | Row::Tune(..) => true,
            Row::Sensitivity | Row::DeadZone | Row::Mirrored | Row::Layout => true,
            Row::Steering | Row::TiltAngle | Row::TiltNeutral | Row::TiltSmoothing => true,
            Row::Device | Row::Touch => false,
        }
    }
}

/// What the running screen's controls were built from.
#[derive(Resource, Clone, Debug)]
pub struct Source {
    pub root: std::path::PathBuf,
    /// The settings the screen started with; the device stays its own.
    pub started: Settings,
    pub touch: bool,
}

/// Gives the front end the `[input]` settings; call after its install.
pub fn install(app: &mut App, root: &std::path::Path, input: &Settings, touch: bool) {
    if let Some(mut front) = app.world_mut().get_resource_mut::<FrontEnd>() {
        front.set_input(*input);
        app.insert_resource(Source { root: root.into(), started: *input, touch })
            .add_systems(Update, apply);
        crate::touch_editor::install(app);
    }
}

/// The dead zones and saturations in use, percent.
pub fn tunes(actions: &Actions, base: [[u8; 2]; 3]) -> [[u8; 2]; 3] {
    let percent = |x: f32| (x * 100.).round().clamp(0., 100.) as u8;
    let mut out = base;
    for (tune, action) in out.iter_mut().zip([Action::SteerLeft, Action::Accelerate, Action::Brake]) {
        if let Some(c) = actions.calibration(action) {
            *tune = [percent(c.dead_zone), percent(c.saturation)];
        }
    }
    out
}

/// Rebuilds the bindings when their settings change, and shows the dead
/// zones in use.
fn apply(
    mut front: ResMut<FrontEnd>,
    source: Res<Source>,
    actions: Option<ResMut<Actions>>,
    mobile: Option<ResMut<crate::touch_controls::Mobile>>,
    mut applied: Local<Option<Settings>>,
) {
    let Some(mut actions) = actions else {
        return;
    };
    let input = front.input;
    let before = applied.replace(input);
    if before == Some(input) {
        return;
    }
    if before.is_some() {
        // The device and whether there are touch controls wait for the next
        // race. The bindings and the buttons on the screen must be made from
        // the same settings: one without the other does not steer.
        let now = Settings { device: source.started.device, touch: source.started.touch, ..input };
        match crate::input::load(&source.root, &now, source.touch) {
            Ok((new, _)) => actions.rebind(new),
            Err(error) => warn!("input settings not applied: {error}"),
        }
        if let Some(mut mobile) = mobile {
            mobile.arrange(now.touch_setup());
        }
        log_line!("drive_input_settings version=1 event=apply {input}");
    }
    let shown = tunes(&actions, front.options.tunes);
    front.show_tunes(shown);
    front.bound = crate::bindings::all_shown(actions.map());
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every row's values survive the `[input]` line they are saved as, and
    /// a default leaves no key.
    #[test]
    fn every_row_saves_and_reads_back() {
        for (row, label, help) in ROWS {
            assert!(!label.is_empty() && help.ends_with('.'), "{row:?}");
            for up in [false, true] {
                let (mut input, mut options) = (Settings::default(), Options::default());
                row.step(&mut input, &mut options, up);
                let stuck = matches!(row, Row::Tune(0, 1) | Row::Tune(1, 1) | Row::Tune(2, 1)) && up
                    || matches!(row, Row::Tune(1, 0) | Row::Tune(2, 0) | Row::DeadZone) && !up
                    || row == Row::Layout;
                assert_eq!(input == Settings::default(), stuck, "{row:?} {up}");
                assert_eq!(Settings::parse(&input.to_string()).as_ref(), Ok(&input), "{row:?} {up}");
                let (defaults, base) = (Settings::default(), Options::default());
                row.copy((&defaults, &base), (&mut input, &mut options));
                assert_eq!((input, options), (defaults, base), "{row:?} resets");
            }
        }
    }

    #[test]
    fn strengths_are_the_originals_ten_steps() {
        let (mut input, mut options) = (Settings::default(), Options::default());
        let row = Row::Strength(1);
        assert_eq!((row.value(&input, &options), row.slider(&input, &options)), ("5".into(), Some(0.5)));
        for _ in 0..12 {
            row.step(&mut input, &mut options, true);
        }
        assert_eq!(input.feedback, [None, Some(10), None]);
        row.slide(&mut input, &mut options, 0.52);
        assert_eq!(input.feedback[1], None, "back on the default");
        input.force_feedback = Some(false);
        assert!(row.off(&input).is_some() && Row::Feedback.off(&input) == Row::Feedback.off(&Settings::default()));
    }

    /// The dead zones reach the live bindings, the row shows the ones in
    /// use, and reset gives the preset's back.
    #[test]
    fn dead_zones_apply_live_and_reset_to_the_presets() {
        use crate::input::{ActionMap, Pads};
        let mut app = App::new();
        app.insert_resource(Actions::new(ActionMap::keyboard(), Pads::Off))
            .insert_resource(FrontEnd::options_menu(
                crate::front_end::Video::from_settings(&crate::settings::Settings::default()),
                default(),
            ));
        let keyboard = Settings { device: Device::Keyboard, ..default() };
        install(&mut app, std::path::Path::new("missing"), &keyboard, false);
        app.update();
        let start = app.world().resource::<FrontEnd>().options.tunes;
        assert_eq!(start, tunes(app.world().resource::<Actions>(), [[1; 2]; 3]), "the ones in use");
        let mut front = app.world_mut().resource_mut::<FrontEnd>();
        let (mut input, mut options) = (front.input, front.options);
        Row::Tune(2, 1).step(&mut input, &mut options, false);
        (front.input, front.options) = (input, options);
        app.update();
        let now = tunes(app.world().resource::<Actions>(), start);
        assert_eq!(now[2], [start[2][0], start[2][1] - 5]);
        app.world_mut().resource_mut::<FrontEnd>().input = keyboard;
        app.update();
        assert_eq!(app.world().resource::<FrontEnd>().options.tunes, start);
    }
}
