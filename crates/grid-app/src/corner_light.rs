//! The corner speed light, a switch that the original names and never shows
//! (row 843, docs/RACE_HUD.md section 6.11). By default the light is the
//! original's own red one (`race_osd::brake_light`), and this module draws
//! nothing.
//!
//! AUTHORED: the lamp in three colours, which stands in the original's place
//! and reads the same speeds (`speed_advice`).

use crate::hud_layout::{Group, Places, Taken};
use bevy::asset::uuid_handle;
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, BlendState, RenderPipelineDescriptor};
use bevy::shader::{Shader, ShaderRef};
use bevy::ui_render::prelude::{MaterialNode, UiMaterial, UiMaterialKey, UiMaterialPlugin};

const SHADER: Handle<Shader> = uuid_handle!("8b0b2f0e-6d0f-4d0c-9d51-843000000001");

/// The switch of the light beside the minimap.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CornerLight {
    /// The original's red light.
    #[default]
    Original,
    /// The lamp of this module: green, yellow and red.
    Colours,
    Off,
}

impl CornerLight {
    pub const ALL: [Self; 3] = [Self::Original, Self::Colours, Self::Off];

    pub fn next(self, up: bool) -> Self {
        let i = Self::ALL.iter().position(|&l| l == self).unwrap_or(0);
        Self::ALL[(i + if up { 1 } else { Self::ALL.len() - 1 }) % Self::ALL.len()]
    }

    /// The value in settings.ini.
    pub fn text(self) -> &'static str {
        match self {
            Self::Original => "original",
            Self::Colours => "colours",
            Self::Off => "off",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|l| l.text().eq_ignore_ascii_case(text))
    }

    /// Whether the original's light stays in the picture. Without speeds for
    /// the route it does in both modes: it has nothing to show then.
    pub fn keeps_original(self, known: bool) -> bool {
        match self {
            Self::Original => true,
            Self::Colours => !known,
            Self::Off => false,
        }
    }
}

/// The fields' order is that of `Lamp` in the shader.
#[derive(Asset, TypePath, AsBindGroup, Clone, Debug, PartialEq)]
pub struct LampArt {
    #[uniform(0)]
    a: Vec4,
    #[uniform(0)]
    colour: Vec4,
}

impl LampArt {
    fn new(colour: Vec3, sign: bool) -> Self {
        Self { a: Vec4::new(f32::from(u8::from(sign)), 0., 0., 0.), colour: colour.extend(1.) }
    }
}

impl UiMaterial for LampArt {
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

/// Registers the picture once; an app without assets (a test) has none.
pub(crate) fn install(app: &mut App) {
    if app.is_plugin_added::<UiMaterialPlugin<LampArt>>() || !app.world().contains_resource::<AssetServer>() {
        return;
    }
    app.add_plugins(UiMaterialPlugin::<LampArt>::default());
    let shader = Shader::from_wgsl(include_str!("corner_light.wgsl"), "corner_light.wgsl");
    let _ = app.world_mut().resource_mut::<Assets<Shader>>().insert(SHADER.id(), shader);
    let after = show.after(crate::race_osd::drive).after(crate::hud_layout::arrange).after(crate::drive_present);
    app.add_systems(Update, after.run_if(needed));
}

/// Something of this module is switched on, or was and has to go.
fn needed(view: Res<crate::race_hud::HudView>, lamps: Query<(), With<Lamp>>) -> bool {
    view.corner_light == CornerLight::Colours || !lamps.is_empty()
}

pub(crate) fn linear(rgb: [u8; 3]) -> Vec3 {
    let c = Color::srgb_u8(rgb[0], rgb[1], rgb[2]).to_linear();
    Vec3::new(c.red, c.green, c.blue)
}

const GREEN: [u8; 3] = [88, 200, 50];
pub(crate) const YELLOW: [u8; 3] = [246, 185, 25];
pub(crate) const RED: [u8; 3] = [255, 59, 31];

/// What the light says.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
enum Speed {
    #[default]
    Fits,
    /// The original's light is on.
    High,
    /// The original's light flashes.
    TooHigh,
}

impl Speed {
    fn of(severity: f32) -> Self {
        match severity {
            s if s > crate::speed_advice::START_FLASH_SEVERITY => Self::TooHigh,
            s if s > 0. => Self::High,
            _ => Self::Fits,
        }
    }
}

/// The light over time: a worse word at once, a better one only when it holds,
/// so that a speed at the limit does not make it flicker.
#[derive(Default)]
struct Light {
    now: Speed,
    better: f32,
    flash: f32,
}

/// Seconds that a better word must hold.
const CALM: f32 = 0.25;

impl Light {
    /// The word and whether the lamp is lit.
    fn step(&mut self, severity: f32, dt: f32) -> (Speed, bool) {
        let wanted = Speed::of(severity);
        if wanted >= self.now {
            (self.now, self.better) = (wanted, 0.);
        } else {
            self.better += dt;
            if self.better >= CALM {
                (self.now, self.better) = (wanted, 0.);
            }
        }
        let flash = if self.now == Speed::TooHigh { 1. } else { 0. };
        (self.now, crate::speed_advice::flash(flash, &mut self.flash, dt))
    }
}

// Sizes and places in half screen heights at a HUD size of 100 %.
/// The middle of the original's light and the radius of the lamp.
pub(crate) const LAMP: ([f32; 2], f32) = ([-1.467, -0.819], 0.0333);
/// The glow reaches this many radii.
const GLOW: f32 = 1.9;
/// The lamp's middle and its scale: the original light's place, but never
/// over the edge of the screen or on a touch button.
fn lamp_place(places: &Places, taken: &Taken, aspect: f32) -> (Vec2, f32) {
    let (at, scale) = places.point(Group::Minimap, LAMP.0, aspect);
    let edge = Vec2::new(taken.keep().x - aspect, taken.keep().y - 1.) + LAMP.1 * scale;
    (taken.beside(at.max(edge), Vec2::splat(2. * LAMP.1 * scale)), scale)
}

#[cfg(test)]
pub(crate) fn lamp_box(places: &Places, taken: &Taken, aspect: f32) -> [f32; 4] {
    let (at, scale) = lamp_place(places, taken, aspect);
    let r = LAMP.1 * scale;
    [at.x - r, at.y - r, at.x + r, at.y + r]
}

/// The lamp's node.
#[derive(Component, Clone, Copy)]
struct Lamp;

#[allow(clippy::too_many_arguments)]
fn show(
    mut commands: Commands,
    view: Res<crate::race_hud::HudView>,
    advice: Option<Res<crate::speed_advice::SpeedAdvice>>,
    fade: Option<Res<crate::transition::Fade>>,
    flashback: Option<Res<crate::flashback::Flashback>>,
    (places, taken): (Res<Places>, Res<Taken>),
    viewer: Query<(Entity, &Camera), With<crate::ViewerCamera>>,
    mut arts: ResMut<Assets<LampArt>>,
    mut nodes: Query<(&mut Node, &mut Visibility, &MaterialNode<LampArt>), With<Lamp>>,
    mut light: Local<Light>,
) {
    let Ok((entity, camera)) = viewer.single() else { return };
    let Some(size) = camera.logical_viewport_size().filter(|s| s.y > 0.) else { return };
    let aspect = size.x / size.y;
    let Ok((mut node, mut visibility, art)) = nodes.single_mut() else {
        commands.spawn((
            Lamp,
            crate::text_layers::TextLayer::Hud,
            Node { position_type: PositionType::Absolute, ..default() },
            MaterialNode(arts.add(LampArt::new(Vec3::ZERO, false))),
            GlobalZIndex(-1),
            Visibility::Hidden,
            UiTargetCamera(entity),
        ));
        return;
    };
    let rewinds = flashback.is_some_and(|f| !matches!(f.stage, crate::flashback::Stage::Idle));
    let up = !view.hidden && !rewinds && !fade.is_some_and(|f| f.loading);
    // Only with speeds for this route and class.
    let advice = advice.filter(|a| up && view.corner_light == CornerLight::Colours && a.known());
    let picture = advice.and_then(|a| match light.step(a.severity, view.clock.delta.unwrap_or(0.)) {
        (Speed::Fits, _) => Some((GREEN, false)),
        (Speed::High, _) => Some((YELLOW, true)),
        (Speed::TooHigh, lit) => lit.then_some((RED, true)),
    });
    visibility.set_if_neq(if picture.is_some() { Visibility::Inherited } else { Visibility::Hidden });
    let Some((colour, sign)) = picture else { return };
    let (at, scale) = lamp_place(&places, &taken, aspect);
    let wanted = square(&node, at, 2. * GLOW * LAMP.1 * scale, aspect);
    node.set_if_neq(wanted);
    let picture = LampArt::new(linear(colour), sign);
    // A change uploads it again.
    if arts.get(&art.0) != Some(&picture) {
        let _ = arts.insert(art.0.id(), picture);
    }
}

/// The node of a square picture with its middle at `at` (half screen heights).
pub(crate) fn square(now: &Node, at: Vec2, side: f32, aspect: f32) -> Node {
    Node {
        // The text layers' own (text_layers.rs).
        display: now.display,
        position_type: PositionType::Absolute,
        left: percent((at.x - side / 2. + aspect) / (2. * aspect) * 100.),
        top: percent((1. - at.y - side / 2.) * 50.),
        width: percent(side / (2. * aspect) * 100.),
        height: percent(side * 50.),
        ..default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// By default the original's light alone, exactly by its own rule, and
    /// nothing of this module in the world.
    #[test]
    fn the_default_is_the_original() {
        use crate::race_hud::HudView;
        use bevy::ecs::system::RunSystemOnce;
        let options = crate::pause_menu::Options::default();
        assert_eq!(options.corner_light, CornerLight::Original);
        let mut view = HudView::default();
        assert_eq!(view.corner_light, options.corner_light);
        let mut world = World::new();
        let mut runs = |view: &HudView| {
            let mut now = HudView::default();
            now.corner_light = view.corner_light;
            world.insert_resource(now);
            world.run_system_once(needed).unwrap()
        };
        assert!(!runs(&view));
        view.corner_light = CornerLight::Off;
        assert!(!runs(&view));
        view.corner_light = CornerLight::Colours;
        assert!(runs(&view));
        // The original's light at every severity, with and without speeds.
        for (known, i) in [false, true].into_iter().flat_map(|k| (0..=20).map(move |i| (k, i))) {
            let severity = i as f32 / 20.;
            let (mut ours, mut original) = (0., 0.);
            for _ in 0..200 {
                let on = crate::speed_advice::flash(severity, &mut original, 0.016);
                let shown = |light, timer: &mut f32| crate::race_osd::brake_light_on(severity, light, known, timer, 0.016);
                assert_eq!(shown(CornerLight::Original, &mut ours), on);
                assert!(!shown(CornerLight::Off, &mut 0.));
                assert!(!shown(CornerLight::Colours, &mut 0.) || !known);
            }
            assert_eq!(ours, original);
        }
    }

    #[test]
    fn the_light_switch_goes_round_and_reads_back() {
        for light in CornerLight::ALL {
            assert_eq!(CornerLight::parse(light.text()), Some(light));
            assert_eq!(light.next(true).next(false), light);
            assert_eq!(light.next(true).next(true).next(true), light);
        }
    }

    /// The light says what the original's light says at the same severity.
    #[test]
    fn the_light_agrees_with_the_originals() {
        let mut light = Light::default();
        assert_eq!(light.step(0., 0.02), (Speed::Fits, true));
        assert_eq!(light.step(0.01, 0.02), (Speed::High, true));
        assert_eq!(light.step(0.5, 0.02), (Speed::High, true));
        let lit: Vec<bool> = (0..60).map(|_| light.step(0.51, 0.02)).map(|(s, lit)| (s == Speed::TooHigh) && lit).collect();
        let share = lit.iter().filter(|l| **l).count() as f32 / 60.;
        assert!((share - crate::speed_advice::LIGHT_ON_INTERVAL).abs() < 0.12, "{share}");
        // Better only after a moment; a speed around the limit keeps one word.
        assert_eq!(light.step(0., 0.02).0, Speed::TooHigh);
        let mut words: Vec<Speed> = (0..100).map(|i| light.step(if i % 2 == 0 { 0. } else { 0.02 }, 0.02).0).collect();
        words.dedup();
        assert_eq!(words, [Speed::TooHigh, Speed::High]);
        for _ in 0..13 {
            light.step(0., 0.02);
        }
        assert_eq!(light.now, Speed::Fits);
    }
}
