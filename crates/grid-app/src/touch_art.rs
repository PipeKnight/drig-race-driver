//! The pictures of the touch buttons (row 587, docs/ANDROID.md "Controls"):
//! one small node per button, drawn by `touch_art.wgsl` from distances, so
//! sharp at any size. A picture is smaller than the zone that takes the
//! finger: less of the road is covered and few pixels are blended. The design
//! follows the touch controls of GT3 Revisited (MIT); the art is ours.
use crate::touch_controls::{Button, Rect};
use crate::touch_fingers::STICK_REACH;
use bevy::asset::{AssetServer, uuid_handle};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, BlendState, RenderPipelineDescriptor};
use bevy::shader::{Shader, ShaderRef};
use bevy::ui_render::prelude::{UiMaterial, UiMaterialKey, UiMaterialPlugin};

const SHADER: Handle<Shader> = uuid_handle!("5b0e8c1c-3f2a-4a76-9d0b-2f8e64a1c7d3");

/// What a picture shows, in the order of the constants in `touch_art.wgsl`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Gas,
    Brake,
    Hand,
    GearUp,
    GearDown,
    Pause,
    View,
    Look,
    Centre,
    SteerLeft,
    SteerRight,
    Stick,
    /// The double arrow of the drag area while no finger steers.
    Drag,
    /// The tilt steering's bar.
    Tilt,
    Up,
    Down,
    Left,
    Right,
    Ok,
    Back,
    /// The way of a thumb that steers by dragging.
    Slider,
    Play,
    Rewind,
    Forward,
    LapBack,
    LapNext,
    Slow,
    Flashback,
    Save,
    ClipStart,
    ClipEnd,
}

pub fn icon(button: Button) -> Icon {
    match button {
        Button::Throttle => Icon::Gas,
        Button::Brake => Icon::Brake,
        Button::Handbrake => Icon::Hand,
        Button::GearUp => Icon::GearUp,
        Button::GearDown => Icon::GearDown,
        Button::Pause => Icon::Pause,
        Button::LookBack => Icon::Look,
        Button::ChangeView => Icon::View,
        Button::Recentre => Icon::Centre,
        Button::SteerLeft => Icon::SteerLeft,
        Button::SteerRight => Icon::SteerRight,
        Button::DragArea => Icon::Drag,
        Button::Stick => Icon::Stick,
        Button::MenuUp => Icon::Up,
        Button::MenuDown => Icon::Down,
        Button::MenuLeft => Icon::Left,
        Button::MenuRight => Icon::Right,
        Button::MenuSelect => Icon::Ok,
        Button::MenuBack | Button::ReplayBack => Icon::Back,
        Button::ReplayRewind => Icon::Rewind,
        Button::ReplayForward => Icon::Forward,
        Button::ReplayLapBack => Icon::LapBack,
        Button::ReplayLapNext => Icon::LapNext,
        Button::ReplayView => Icon::View,
        Button::ReplayPause => Icon::Pause,
        Button::ReplaySlow => Icon::Slow,
        Button::ReplayFlashback => Icon::Flashback,
        Button::ReplayClipStart => Icon::ClipStart,
        Button::ReplayClipEnd => Icon::ClipEnd,
        Button::ReplaySave => Icon::Save,
    }
}

/// The picture's height in percent of its zone's, and its width by its height.
fn size(button: Button) -> (f32, f32) {
    match button {
        Button::Throttle | Button::Brake => (84., 0.56),
        Button::SteerLeft | Button::SteerRight => (62., 0.8),
        Button::Stick => (100., 1.),
        Button::DragArea => (8., 4.5),
        Button::GearUp | Button::GearDown => (84., 1.),
        Button::Pause | Button::ChangeView | Button::Recentre | Button::LookBack => (80., 1.),
        Button::ReplayView | Button::ReplaySlow => (80., 1.),
        Button::MenuUp | Button::MenuDown | Button::MenuLeft | Button::MenuRight | Button::MenuSelect | Button::MenuBack => {
            (76., 1.)
        }
        // A replay's.
        _ => (84., 1.),
    }
}

/// The picture's height as a share of its zone's.
pub fn share(button: Button) -> f32 {
    size(button).0 / 100.
}

/// The picture's width by its height.
pub fn shape(button: Button) -> f32 {
    size(button).1
}

/// The picture's place in its zone, which centres it.
pub fn fit(button: Button) -> Node {
    let (height, aspect) = size(button);
    Node {
        height: percent(height),
        max_width: percent(100.),
        aspect_ratio: Some(aspect),
        flex_shrink: 0.,
        ..default()
    }
}

/// The same place in fractions of a window of this width by height.
pub fn place(button: Button, zone: &Rect, window: f32) -> Rect {
    let (height, aspect) = size(button);
    let high = (zone.y1 - zone.y0) * height / 100.;
    let wide = (high * aspect / window).min(zone.x1 - zone.x0);
    let high = high.min(wide * window / aspect);
    let (x, y) = ((zone.x0 + zone.x1) / 2., (zone.y0 + zone.y1) / 2.);
    Rect { x0: x - wide / 2., y0: y - high / 2., x1: x + wide / 2., y1: y + high / 2. }
}

/// One picture. The fields' order is that of `Art` in the shader.
#[derive(Asset, TypePath, AsBindGroup, Clone, Debug, PartialEq)]
pub struct ButtonArt {
    /// Icon, force 0..1 or steering -1..1, held 0..1, times the standard opacity.
    #[uniform(0)]
    a: Vec4,
    /// The stick's way to full lock, unused.
    #[uniform(0)]
    b: Vec4,
}

impl ButtonArt {
    pub fn new(icon: Icon, value: f32, held: f32, opacity: f32) -> Self {
        Self { a: Vec4::new(icon as u8 as f32, value, held, opacity), b: Vec4::new(STICK_REACH, 0., 0., 0.) }
    }

    /// How brightly it is lit: at once when pressed, fading when let go, so
    /// that a short tap is seen too.
    pub fn glow(&self, held: bool, dt: f32) -> f32 {
        if held { 1. } else { (self.a.z - 7. * dt).max(0.) }
    }
}

/// Changes a picture only when it differs: a change uploads it again.
pub fn show(arts: &mut Assets<ButtonArt>, picture: &Handle<ButtonArt>, art: ButtonArt) {
    if arts.get(picture) != Some(&art) {
        let _ = arts.insert(picture.id(), art);
    }
}

impl UiMaterial for ButtonArt {
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }

    fn specialize(descriptor: &mut RenderPipelineDescriptor, _: UiMaterialKey<Self>) {
        let target = descriptor.fragment.as_mut().and_then(|f| f.targets.first_mut()).and_then(Option::as_mut);
        if let Some(target) = target {
            target.blend = Some(BlendState::PREMULTIPLIED_ALPHA_BLENDING);
        }
    }
}

/// Registers the pictures once; an app without assets (a test) has none.
pub fn install(app: &mut App) {
    if app.is_plugin_added::<UiMaterialPlugin<ButtonArt>>() || !app.world().contains_resource::<AssetServer>() {
        return;
    }
    app.add_plugins(UiMaterialPlugin::<ButtonArt>::default());
    let shader = Shader::from_wgsl(include_str!("touch_art.wgsl"), "touch_art.wgsl");
    let _ = app.world_mut().resource_mut::<Assets<Shader>>().insert(SHADER.id(), shader);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The shader's constants have the numbers of `Icon`.
    #[test]
    fn the_shader_knows_every_icon() {
        use Icon::*;
        let icons = [
            Gas, Brake, Hand, GearUp, GearDown, Pause, View, Look, Centre, SteerLeft, SteerRight, Stick, Drag, Tilt, Up,
            Down, Left, Right, Ok, Back, Slider, Play, Rewind, Forward, LapBack, LapNext, Slow, Flashback, Save,
            ClipStart, ClipEnd,
        ];
        let source = include_str!("touch_art.wgsl");
        let numbers: Vec<(String, u8)> = source
            .lines()
            .filter_map(|line| line.strip_prefix("const ")?.strip_suffix("u;")?.split_once(" = "))
            .map(|(name, number)| (name.replace('_', "").to_lowercase(), number.parse().unwrap()))
            .collect();
        assert_eq!(numbers.len(), icons.len());
        for icon in icons {
            assert!(numbers.contains(&(format!("{icon:?}").to_lowercase(), icon as u8)), "{icon:?}");
        }
    }

    #[test]
    fn a_short_tap_stays_visible_for_a_moment() {
        let art = |held| ButtonArt::new(Icon::Pause, 0., held, 1.);
        assert_eq!(art(0.).glow(true, 0.01), 1.);
        assert!((0.5..1.).contains(&art(1.).glow(false, 0.033)));
        assert_eq!(art(0.1).glow(false, 0.033), 0.);
    }
}
