//! Pictures of buttons and keys for the menus' prompts and the bindings page
//! (row 424, owner decision Q71 of 23 December 2026: a player recognises a
//! button at once, never a raw name).
//!
//! - The original draws its prompts with 32x32 pictures of the Xbox pad and
//!   of a few keys: `controller_icons_*` in `frontend/b_persistent.pssg` [D].
//!   They are read from the player's installation when the app starts;
//!   nothing of them is shipped.
//! - It has none for the D-pad as such, for most keys and for a PlayStation
//!   pad. Those are AUTHORED here: shapes drawn in memory, with their
//!   letters set in the panel's font. They also stand in for the original's
//!   pictures without an installation.
//! - [`words`] names the same thing in words, for the help line and for
//!   what has no picture (a wheel).
use crate::bindings::Bound;
use crate::input::{PlayerPad, Source, WHEEL_AXES};
use bevy::prelude::*;
use grid_formats::action_map::CalibrationType;
use grid_formats::{pssg, texture};
use std::collections::HashMap;
use std::path::Path;

/// Whose symbols the player's pad has on its buttons.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Family {
    #[default]
    Xbox,
    PlayStation,
}

impl Family {
    pub fn name(self) -> &'static str {
        match self {
            Self::Xbox => "Xbox",
            Self::PlayStation => "PlayStation",
        }
    }
}

/// Sony's USB vendor id.
const SONY: u16 = 0x054C;

fn family(vendor: Option<u16>, name: &str) -> Family {
    let name = name.to_ascii_lowercase();
    let sony = ["dualsense", "dualshock", "playstation", "ps4 controller", "ps5 controller"];
    if vendor == Some(SONY) || sony.iter().any(|s| name.contains(s)) {
        Family::PlayStation
    } else {
        Family::Xbox
    }
}

/// One picture of a row of them.
#[derive(Clone, Debug, PartialEq)]
pub enum Pic {
    /// A picture of [`ButtonArt`], with the letters it needs when it is not
    /// the original's.
    Art(&'static str, &'static str),
    /// A key cap with its name.
    Cap(String),
    /// Only text ("press" beside a stick).
    Word(&'static str),
}

#[derive(Clone)]
struct Drawn {
    image: Handle<Image>,
    /// The original's picture has its letters in it.
    original: bool,
}

#[derive(Resource, Default)]
pub struct ButtonArt {
    drawn: HashMap<&'static str, Drawn>,
    pub family: Family,
}

impl ButtonArt {
    /// The picture `name` and whether its letters must be written on it.
    pub fn get(&self, name: &str) -> Option<(Handle<Image>, bool)> {
        self.drawn.get(name).map(|d| (d.image.clone(), !d.original))
    }
}

/// (name here, texture of the original, AUTHORED stand-in).
const ORIGINALS: [(&str, &str, Shape); 24] = [
    ("a", "xbox_a", Shape::Ring([88, 178, 82])),
    ("b", "xbox_b", Shape::Ring([214, 48, 46])),
    ("x", "xbox_x", Shape::Ring([52, 104, 186])),
    ("y", "xbox_y", Shape::Ring([222, 178, 58])),
    ("lb", "xbox_lb", Shape::Plate),
    ("rb", "xbox_rb", Shape::Plate),
    ("lt", "xbox_lt", Shape::Trigger),
    ("rt", "xbox_rt", Shape::Trigger),
    ("ls", "xbox_stick_l", Shape::Stick),
    ("rs", "xbox_stick_r", Shape::Stick),
    ("back", "xbox_back", Shape::Lozenge(-1.)),
    ("start", "xbox_start", Shape::Lozenge(1.)),
    ("up", "xbox_up", Shape::Arrow(0)),
    ("right", "xbox_right", Shape::Arrow(1)),
    ("down", "xbox_down", Shape::Arrow(2)),
    ("left", "xbox_left", Shape::Arrow(3)),
    ("key_up", "pc_up", Shape::KeyArrow(0)),
    ("key_right", "pc_right", Shape::KeyArrow(1)),
    ("key_down", "pc_down", Shape::KeyArrow(2)),
    ("key_left", "pc_left", Shape::KeyArrow(3)),
    ("key_enter", "pc_enter", Shape::Key),
    ("key_esc", "pc_esc", Shape::Key),
    ("key_ctrl", "pc_ctrl", Shape::Key),
    ("key_shift", "pc_shift", Shape::Key),
];

/// Pictures the original has none of.
const AUTHORED: [(&str, Shape); 12] = [
    ("dpad_up", Shape::Dpad(0)),
    ("dpad_right", Shape::Dpad(1)),
    ("dpad_down", Shape::Dpad(2)),
    ("dpad_left", Shape::Dpad(3)),
    ("dpad_sides", Shape::DpadSides),
    ("ps_cross", Shape::Cross),
    ("ps_circle", Shape::Circle),
    ("ps_square", Shape::Square),
    ("ps_triangle", Shape::Triangle),
    ("ps_plate", Shape::Plate),
    ("ps_trigger", Shape::Trigger),
    ("ps_stick", Shape::Stick),
];

const BUNDLE: &str = "frontend/b_persistent.pssg";

/// Reads and draws the pictures; the menus write words without them.
pub fn install(app: &mut App, root: &Path) {
    let original = originals(root).unwrap_or_else(|error| {
        warn!("button pictures of the installation unavailable, drawn ones are used: {error}");
        HashMap::new()
    });
    let Some(mut images) = app.world_mut().get_resource_mut::<Assets<Image>>() else {
        return;
    };
    let mut art = ButtonArt::default();
    for (name, texture, shape) in ORIGINALS {
        let found = original.get(texture).cloned();
        let drawn = Drawn { original: found.is_some(), image: images.add(found.unwrap_or_else(|| draw(shape))) };
        art.drawn.insert(name, drawn);
    }
    for (name, shape) in AUTHORED {
        art.drawn.insert(name, Drawn { original: false, image: images.add(draw(shape)) });
    }
    app.insert_resource(art).add_systems(Update, follow_pad);
}

/// The original's pictures by the end of their name.
fn originals(root: &Path) -> Result<HashMap<&'static str, Image>, String> {
    let bytes = grid_formats::game_fs::read(root.join(BUNDLE)).map_err(|e| format!("{BUNDLE}: {e}"))?;
    let tree = pssg::read_tree(&bytes).map_err(|e| format!("{BUNDLE}: {e}"))?;
    let ids: Vec<String> = ORIGINALS.iter().map(|o| format!("controller_icons_{}", o.1)).collect();
    let wanted: Vec<&[u8]> = ids.iter().map(|id| id.as_bytes()).collect();
    let mut found = HashMap::new();
    for t in texture::read_named(&tree, &wanted).map_err(|e| e.to_string())? {
        let Some(at) = ids.iter().position(|id| id.as_bytes() == t.id) else {
            continue;
        };
        // Decoded here: 24 tiny pictures, and a phone's GPU has no BC.
        let mut image = crate::texture_upload::image_ui(
            &t.base_dds(),
            bevy::image::ImageSampler::linear(),
            bevy::asset::RenderAssetUsages::all(),
        )
        .map_err(|e| format!("{}: {e}", ids[at]))?;
        crate::texture_upload::decode_in_place(&mut image).map_err(|e| format!("{}: {e}", ids[at]))?;
        found.insert(ORIGINALS[at].1, image);
    }
    Ok(found)
}

/// The symbols follow the player's choice, else the pad that drives.
fn follow_pad(pads: Query<(Entity, &Gamepad, Option<&Name>), With<PlayerPad>>, mut art: ResMut<ButtonArt>, front: Option<ResMut<crate::front_end::FrontEnd>>) {
    let chosen = front.as_ref().and_then(|f| f.pictures());
    let now = chosen.unwrap_or_else(|| {
        pads.iter()
            .min_by_key(|(e, ..)| *e)
            .map_or(Family::Xbox, |(_, pad, name)| family(pad.vendor_id(), name.map_or("", Name::as_str)))
    });
    if art.family != now {
        art.family = now;
    }
    if let Some(mut front) = front
        && front.family != now
    {
        front.family = now;
    }
}

/// `bound` as pictures.
pub fn pictures(bound: &Bound, family: Family) -> Vec<Pic> {
    use GamepadAxis as A;
    use GamepadButton as B;
    use KeyCode as K;
    let ps = family == Family::PlayStation;
    let one = |xbox: Pic, sony: Pic| vec![if ps { sony } else { xbox }];
    let art = Pic::Art;
    match bound.source {
        Source::Key(key) => vec![match key {
            K::ArrowUp => art("key_up", ""),
            K::ArrowDown => art("key_down", ""),
            K::ArrowLeft => art("key_left", ""),
            K::ArrowRight => art("key_right", ""),
            K::Enter => art("key_enter", "Enter"),
            K::Escape => art("key_esc", "Esc"),
            K::ControlLeft => art("key_ctrl", "Ctrl"),
            K::ShiftLeft => art("key_shift", "Shift"),
            _ => Pic::Cap(words(bound, family)),
        }],
        Source::PadButton(button) => match button {
            B::South => one(art("a", "A"), art("ps_cross", "")),
            B::East => one(art("b", "B"), art("ps_circle", "")),
            B::West => one(art("x", "X"), art("ps_square", "")),
            B::North => one(art("y", "Y"), art("ps_triangle", "")),
            B::LeftTrigger => one(art("lb", "LB"), art("ps_plate", "L1")),
            B::RightTrigger => one(art("rb", "RB"), art("ps_plate", "R1")),
            B::LeftTrigger2 => one(art("lt", "LT"), art("ps_trigger", "L2")),
            B::RightTrigger2 => one(art("rt", "RT"), art("ps_trigger", "R2")),
            B::Select => one(art("back", ""), Pic::Cap("Share".into())),
            B::Start => one(art("start", ""), Pic::Cap("Options".into())),
            B::LeftThumb if ps => vec![art("ps_stick", "L3")],
            B::RightThumb if ps => vec![art("ps_stick", "R3")],
            B::LeftThumb => vec![art("ls", "LS"), Pic::Word("press")],
            B::RightThumb => vec![art("rs", "RS"), Pic::Word("press")],
            B::DPadUp => vec![art("dpad_up", "")],
            B::DPadDown => vec![art("dpad_down", "")],
            B::DPadLeft => vec![art("dpad_left", "")],
            B::DPadRight => vec![art("dpad_right", "")],
            _ => vec![Pic::Cap(words(bound, family))],
        },
        Source::PadAxis(axis) => {
            let left = matches!(axis, A::LeftStickX | A::LeftStickY);
            let stick = match (ps, left) {
                (false, true) => art("ls", "LS"),
                (false, false) => art("rs", "RS"),
                (true, true) => art("ps_stick", "L"),
                (true, false) => art("ps_stick", "R"),
            };
            // The stick as a whole.
            if !matches!(bound.kind, CalibrationType::BiLower | CalibrationType::BiUpper) {
                return vec![stick];
            }
            let low = bound.kind == CalibrationType::BiLower;
            // Raw Y is low with the stick up.
            let way = match (matches!(axis, A::LeftStickX | A::RightStickX), low) {
                (true, true) => "left",
                (true, false) => "right",
                (false, true) => "up",
                (false, false) => "down",
            };
            vec![stick, art(way, "")]
        }
        _ => vec![Pic::Cap(words(bound, family))],
    }
}

/// `bound` in words.
pub fn words(bound: &Bound, family: Family) -> String {
    use GamepadAxis as A;
    use GamepadButton as B;
    use KeyCode as K;
    let ps = family == Family::PlayStation;
    let pick = |xbox: &str, sony: &str| if ps { sony } else { xbox }.to_owned();
    match bound.source {
        Source::Key(key) => match key {
            K::ShiftLeft => "Left Shift".into(),
            K::ShiftRight => "Right Shift".into(),
            K::ControlLeft => "Left Ctrl".into(),
            K::ControlRight => "Right Ctrl".into(),
            K::AltLeft => "Left Alt".into(),
            K::AltRight => "Right Alt".into(),
            K::PageUp => "Page Up".into(),
            K::PageDown => "Page Down".into(),
            K::CapsLock => "Caps Lock".into(),
            K::Minus => "-".into(),
            K::Equal => "=".into(),
            K::BracketLeft => "[".into(),
            K::BracketRight => "]".into(),
            K::Semicolon => ";".into(),
            K::Quote => "'".into(),
            K::Backquote => "`".into(),
            K::Backslash | K::IntlBackslash => "\\".into(),
            K::Slash => "/".into(),
            K::Comma => ",".into(),
            K::Period => ".".into(),
            K::NumpadAdd => "Num +".into(),
            K::NumpadSubtract => "Num -".into(),
            K::NumpadMultiply => "Num *".into(),
            K::NumpadDivide => "Num /".into(),
            K::NumpadDecimal => "Num .".into(),
            K::NumpadEnter => "Num Enter".into(),
            _ => {
                let name = bound.name();
                name.strip_prefix("Num").map(|n| format!("Num {n}")).unwrap_or(name)
            }
        },
        Source::PadButton(button) => match button {
            B::South => pick("A", "Cross"),
            B::East => pick("B", "Circle"),
            B::West => pick("X", "Square"),
            B::North => pick("Y", "Triangle"),
            B::LeftTrigger => pick("LB", "L1"),
            B::RightTrigger => pick("RB", "R1"),
            B::LeftTrigger2 => pick("LT", "L2"),
            B::RightTrigger2 => pick("RT", "R2"),
            B::Select => pick("Back", "Share"),
            B::Start => pick("Start", "Options"),
            B::LeftThumb => pick("Left Stick Press", "L3"),
            B::RightThumb => pick("Right Stick Press", "R3"),
            B::DPadUp => "D-Pad Up".into(),
            B::DPadDown => "D-Pad Down".into(),
            B::DPadLeft => "D-Pad Left".into(),
            B::DPadRight => "D-Pad Right".into(),
            _ => bound.name(),
        },
        Source::PadAxis(axis) => {
            let low = bound.kind == CalibrationType::BiLower;
            let (stick, way) = match axis {
                A::LeftStickX => ("Left", if low { "Left" } else { "Right" }),
                A::RightStickX => ("Right", if low { "Left" } else { "Right" }),
                A::LeftStickY => ("Left", if low { "Up" } else { "Down" }),
                _ => ("Right", if low { "Up" } else { "Down" }),
            };
            format!("{stick} Stick {way}")
        }
        Source::WheelButton(b) => format!("Button {b}"),
        Source::WheelPov(d) => format!("Hat {}", ["Up", "Right", "Down", "Left"][usize::from(d) % 4]),
        Source::WheelAxis(a) => {
            let axis = WHEEL_AXES[usize::from(a) % 8].to_uppercase();
            match bound.kind {
                CalibrationType::BiLower => format!("Axis {axis} Left"),
                CalibrationType::BiUpper => format!("Axis {axis} Right"),
                _ => format!("Pedal {axis}"),
            }
        }
        Source::Unmapped | Source::Touch(_) | Source::TouchSteer => "--".into(),
    }
}

/// The words of several bindings of one action.
pub fn all_words(bounds: &[Bound], family: Family) -> String {
    if bounds.is_empty() {
        return "--".into();
    }
    bounds.iter().map(|b| words(b, family)).collect::<Vec<_>>().join(", ")
}

// ---- The drawn ones ----------------------------------------------------------

/// Directions count clockwise from up.
#[derive(Clone, Copy, Debug)]
enum Shape {
    Ring([u8; 3]),
    Plate,
    Trigger,
    Stick,
    /// Pointing left or right.
    Lozenge(f32),
    Arrow(u8),
    Key,
    KeyArrow(u8),
    Dpad(u8),
    /// Left and right pressed.
    DpadSides,
    Cross,
    Circle,
    Square,
    Triangle,
}

const LIGHT: [u8; 3] = [224, 224, 222];
const DARK: [u8; 3] = [44, 44, 44];
const EDGE: [u8; 3] = [16, 16, 16];
/// The unpressed arms of the D-pad.
const ARM: [u8; 3] = [86, 86, 84];

/// Signed distance to a box round `c`, corners rounded by `r`.
fn rounded(p: Vec2, c: Vec2, half: Vec2, r: f32) -> f32 {
    let q = (p - c).abs() - half + r;
    q.max(Vec2::ZERO).length() + q.x.max(q.y).min(0.) - r
}

/// Signed distance to a line of half width `w`.
fn stroke(p: Vec2, a: Vec2, b: Vec2, w: f32) -> f32 {
    let (pa, ba) = (p - a, b - a);
    (pa - ba * (pa.dot(ba) / ba.length_squared()).clamp(0., 1.)).length() - w
}

/// `p` turned so that direction `way` is up.
fn turned(p: Vec2, way: u8) -> Vec2 {
    match way % 4 {
        0 => p,
        1 => Vec2::new(p.y, -p.x),
        2 => -p,
        _ => Vec2::new(-p.y, p.x),
    }
}

/// Signed distance (above 0 outside) to an upward triangle.
fn wedge(p: Vec2, tip: f32, foot: f32, half: f32) -> f32 {
    let slope = Vec2::new(foot - tip, half).normalize();
    (Vec2::new(p.x.abs(), p.y - tip).dot(Vec2::new(slope.x, -slope.y))).max(p.y - foot)
}

/// The layers of `shape` at `p` (-1..1, y down): (distance, colour), the
/// last one on top.
fn layers(shape: Shape, p: Vec2) -> Vec<(f32, [u8; 3])> {
    let disc = |r: f32| p.length() - r;
    let symbol = |colour: [u8; 3], d: f32| vec![(disc(0.98), EDGE), (disc(0.92), DARK), (d, colour)];
    let plate = |half: Vec2, r: f32| vec![(rounded(p, Vec2::ZERO, half, r), EDGE), (rounded(p, Vec2::ZERO, half - 0.08, r - 0.06), LIGHT)];
    let key = || {
        let half = Vec2::new(0.94, 0.86);
        vec![(rounded(p, Vec2::ZERO, half, 0.2), EDGE), (rounded(p, Vec2::ZERO, half - 0.09, 0.14), [72, 72, 70])]
    };
    let arrow = |p: Vec2, size: f32| {
        let q = p / size;
        (wedge(q, -0.9, 0., 0.8).min(rounded(q, Vec2::new(0., 0.4), Vec2::new(0.32, 0.5), 0.02))) * size
    };
    match shape {
        Shape::Ring(colour) => vec![(disc(0.94), colour), (disc(0.76), DARK)],
        Shape::Plate => plate(Vec2::new(0.96, 0.62), 0.26),
        Shape::Trigger => {
            // Wider at its top, as the original's.
            let q = Vec2::new(p.x * (1. + 0.16 * (p.y + 1.) / 2.), p.y);
            vec![(rounded(q, Vec2::ZERO, Vec2::new(0.95, 0.94), 0.24), EDGE), (rounded(q, Vec2::ZERO, Vec2::new(0.86, 0.85), 0.18), LIGHT)]
        }
        Shape::Stick => vec![(disc(0.96), LIGHT), (disc(0.84), DARK)],
        Shape::Lozenge(side) => {
            let q = Vec2::new(p.x, p.y * 1.3);
            let point = turned(p, if side > 0. { 1 } else { 3 });
            vec![(q.length() - 0.96, EDGE), (q.length() - 0.86, LIGHT), (wedge(point, -0.42, 0.3, 0.42), DARK)]
        }
        Shape::Arrow(way) => {
            let d = arrow(turned(p, way), 0.95);
            vec![(d, EDGE), (d + 0.1, LIGHT)]
        }
        Shape::Key => key(),
        Shape::KeyArrow(way) => {
            let mut all = key();
            all.push((arrow(turned(p, way), 0.5), LIGHT));
            all
        }
        Shape::Dpad(_) | Shape::DpadSides => {
            let arm = |half: f32, long: f32| {
                rounded(p, Vec2::ZERO, Vec2::new(half, long), 0.1).min(rounded(p, Vec2::ZERO, Vec2::new(long, half), 0.1))
            };
            let q = match shape {
                Shape::Dpad(way) => turned(p, way),
                _ => Vec2::new(p.y, -p.x.abs()),
            };
            let pressed = rounded(q, Vec2::new(0., -0.57), Vec2::new(0.24, 0.31), 0.06);
            vec![(arm(0.36, 0.96), EDGE), (arm(0.28, 0.88), ARM), (pressed, [255, 255, 255])]
        }
        Shape::Cross => {
            let d = stroke(p, Vec2::splat(-0.44), Vec2::splat(0.44), 0.13)
                .min(stroke(p, Vec2::new(-0.44, 0.44), Vec2::new(0.44, -0.44), 0.13));
            symbol([124, 170, 232], d)
        }
        Shape::Circle => symbol([232, 92, 88], (p.length() - 0.5).abs() - 0.13),
        Shape::Square => symbol([222, 140, 196], rounded(p, Vec2::ZERO, Vec2::splat(0.44), 0.02).abs() - 0.13),
        Shape::Triangle => symbol([92, 200, 160], wedge(p, -0.62, 0.34, 0.58).abs() - 0.13),
    }
}

fn draw(shape: Shape) -> Image {
    use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
    const N: u32 = 96;
    let half = N as f32 / 2.;
    let mut data = Vec::with_capacity((N * N * 4) as usize);
    for y in 0..N {
        for x in 0..N {
            let p = Vec2::new(x as f32 + 0.5 - half, y as f32 + 0.5 - half) / half;
            let (mut colour, mut alpha) = (Vec3::ZERO, 0f32);
            for (distance, tint) in layers(shape, p) {
                // Smooth over one pixel and a half: they are drawn smaller.
                let cover = (0.5 - distance * half / 1.5).clamp(0., 1.);
                let tint = Vec3::from(tint.map(f32::from));
                let out = cover + alpha * (1. - cover);
                if out > 0. {
                    colour = (tint * cover + colour * alpha * (1. - cover)) / out;
                }
                alpha = out;
            }
            data.extend(colour.to_array().map(|c| c.round() as u8));
            data.push((alpha * 255.).round() as u8);
        }
    }
    let size = Extent3d { width: N, height: N, depth_or_array_layers: 1 };
    let mut image = Image::new(size, TextureDimension::D2, data, TextureFormat::Rgba8UnormSrgb, bevy::asset::RenderAssetUsages::all());
    image.sampler = bevy::image::ImageSampler::linear();
    image
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bindings::{CLASSES, Class};

    /// Every picture a binding can ask for exists, and no picture or word is
    /// a raw name of the settings file.
    #[test]
    fn every_button_has_a_picture_and_readable_words() {
        let names: Vec<&str> = ORIGINALS.iter().map(|o| o.0).chain(AUTHORED.iter().map(|a| a.0)).collect();
        for class in CLASSES {
            for bound in crate::bindings::all_bounds(class) {
                for family in [Family::Xbox, Family::PlayStation] {
                    let pics = pictures(&bound, family);
                    assert!(!pics.is_empty());
                    for pic in &pics {
                        if let Pic::Art(name, _) = pic {
                            assert!(names.contains(name), "{name}");
                        }
                        if class == Class::Pad {
                            let raw = |s: &str| ["StickLeft", "DPad", "LeftStick", "RightStick"].iter().any(|r| s.contains(r));
                            assert!(!matches!(pic, Pic::Cap(s) if raw(s)), "{pic:?}");
                        }
                    }
                    let words = words(&bound, family);
                    let joined = words.as_bytes().windows(2).any(|w| w[0].is_ascii_lowercase() && w[1].is_ascii_uppercase());
                    assert!(!joined, "{words}");
                }
            }
        }
    }

    #[test]
    fn a_stick_shows_its_direction() {
        let stick = |axis, kind| Bound { source: Source::PadAxis(axis), kind };
        let left = [
            stick(GamepadAxis::LeftStickX, CalibrationType::BiLower),
            Bound::button(Source::PadButton(GamepadButton::DPadLeft)),
        ];
        assert_eq!(pictures(&left[0], Family::Xbox), [Pic::Art("ls", "LS"), Pic::Art("left", "")]);
        assert_eq!(all_words(&left, Family::Xbox), "Left Stick Left, D-Pad Left");
        let up = stick(GamepadAxis::RightStickY, CalibrationType::BiLower);
        assert_eq!(pictures(&up, Family::PlayStation), [Pic::Art("ps_stick", "R"), Pic::Art("up", "")]);
        assert_eq!(words(&up, Family::PlayStation), "Right Stick Up");
        assert_eq!(all_words(&[], Family::Xbox), "--");
    }

    #[test]
    fn a_sony_pad_gets_its_symbols() {
        assert_eq!(family(Some(SONY), "Wireless Controller"), Family::PlayStation);
        assert_eq!(family(None, "DualSense Wireless Controller"), Family::PlayStation);
        assert_eq!(family(Some(0x045E), "Xbox 360 Controller for Windows"), Family::Xbox);
        assert_eq!(family(None, "8BitDo Pro 2"), Family::Xbox);
    }

    /// Each shape has an opaque body and clear corners; the D-pad's lit arm
    /// is on the side it names.
    #[test]
    fn shapes_are_drawn_where_they_belong() {
        let at = |image: &Image, x: f32, y: f32| {
            let n = image.width();
            let i = ((y * n as f32) as u32 * n + (x * n as f32) as u32) as usize * 4;
            let data = image.data.as_ref().unwrap();
            [data[i], data[i + 1], data[i + 2], data[i + 3]]
        };
        for (name, shape) in ORIGINALS.iter().map(|o| (o.0, o.2)).chain(AUTHORED) {
            let image = draw(shape);
            assert_eq!(at(&image, 0.5, 0.5)[3], 255, "{name} middle");
            assert_eq!(at(&image, 0.005, 0.005)[3], 0, "{name} corner");
        }
        for (way, x, y) in [(0, 0.5, 0.2), (1, 0.8, 0.5), (2, 0.5, 0.8), (3, 0.2, 0.5)] {
            assert_eq!(at(&draw(Shape::Dpad(way)), x, y), [255; 4], "{way}");
            // The arrow's tip points there too, its other side is empty.
            assert_eq!(at(&draw(Shape::Arrow(way)), x, y)[3], 255, "{way}");
        }
        for x in [0.2, 0.8] {
            assert_eq!(at(&draw(Shape::DpadSides), x, 0.5), [255; 4]);
        }
        assert_ne!(at(&draw(Shape::DpadSides), 0.5, 0.2), [255; 4]);
        assert_eq!(at(&draw(Shape::Arrow(0)), 0.12, 0.8)[3], 0);
        assert_eq!(at(&draw(Shape::Arrow(1)), 0.2, 0.12)[3], 0);
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn the_installation_has_every_original_picture() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let found = originals(&root).unwrap();
        for (_, texture, _) in ORIGINALS {
            let image = found.get(texture).unwrap_or_else(|| panic!("{texture}"));
            assert_eq!((image.width(), image.height()), (32, 32), "{texture}");
            assert_eq!(image.data.as_ref().unwrap().len(), 32 * 32 * 4, "{texture} is decoded");
        }
    }
}
