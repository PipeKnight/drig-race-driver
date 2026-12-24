//! In-race damage icons of the original dial (Osd/sceneconfig.xml
//! `object/dial_damage`: engine, gears, suspension, steering, plus the
//! per-wheel states), driven by FUN_008EEF60 as ported in
//! `grid_world::mechanical_damage::indicators`.
//!
//! The original's own icons beside the dial show them (`race_osd`). AUTHORED,
//! only where that OSD is off or cannot be read: this
//! panel shows the same eight inputs as text labels coloured by icon stage
//! (0 hidden, 0.2 yellow, 0.7 orange, 1.0 red). The panel is hidden while no
//! icon is lit, as the original's `anyDamageIndOn` reports, and whenever the
//! race OSD it belongs to is hidden (`race_hud::osd_hidden`: post-race stages,
//! menus, replays, the race intro).
use bevy::prelude::*;
use grid_tools::source_vehicle::assists::mechanical_damage::{ICONS, indicators};

#[derive(Component)]
pub(crate) struct DamagePanel;

#[derive(Component)]
struct DamageIcon(usize);

pub(crate) fn install(app: &mut App) {
    if app.world().contains_resource::<crate::osd_scene::Installed>() {
        return;
    }
    app.add_systems(Update, (spawn, arrange, update).chain());
}

fn spawn(
    mut commands: Commands,
    camera: Query<Entity, With<crate::ViewerCamera>>,
    mut done: Local<bool>,
) {
    let Some(camera) = camera.iter().next().filter(|_| !*done) else {
        return;
    };
    *done = true;
    commands
        .spawn((
            DamagePanel,
            crate::text_layers::TextLayer::Hud,
            Node {
                position_type: PositionType::Absolute,
                // Beside the dial, as `object/dial_damage` sits in `dial_main`.
                bottom: px(BOTTOM),
                right: px(RIGHT),
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(px(PADDING)),
                row_gap: px(ROW_GAP),
                ..default()
            },
            BackgroundColor(Color::srgba(0.025, 0.04, 0.065, 0.85)),
            Visibility::Hidden,
            UiTargetCamera(camera),
        ))
        .with_children(|panel| {
            for (i, name) in ICONS.iter().enumerate() {
                panel.spawn((
                    DamageIcon(i),
                    Text::new(name.to_uppercase()),
                    TextFont {
                        font_size: FontSize::Px(TEXT),
                        ..default()
                    },
                    TextColor(colour(0.)),
                ));
            }
        });
}

fn colour(stage: f32) -> Color {
    if stage >= 1. {
        Color::srgb(0.95, 0.18, 0.12)
    } else if stage >= 0.7 {
        Color::srgb(1., 0.55, 0.1)
    } else if stage > 0. {
        Color::srgb(1., 0.88, 0.2)
    } else {
        Color::srgba(0.6, 0.65, 0.7, 0.35)
    }
}

/// The panel's distances from the right and the bottom edge, its padding and
/// its text size at 100 %.
pub const RIGHT: f32 = 18.;
pub const BOTTOM: f32 = 200.;
const PADDING: f32 = 10.;
const TEXT: f32 = 18.;
const ROW_GAP: f32 = 2.;
/// Its size at 100 %: the default font is 0.6 of its size wide and its lines
/// are 1.2 high; SUSPENSION is the longest word.
pub const WIDTH: f32 = 10. * 0.6 * TEXT + 2. * PADDING;
pub const HEIGHT: f32 = ICONS.len() as f32 * (1.2 * TEXT + ROW_GAP) - ROW_GAP + 2. * PADDING;
/// With touch controls these are for a window of this height (touch_controls'
/// `ui_scale`), and the panel keeps its share of a larger one.
pub const WINDOW: f32 = 720.;

/// Keeps the panel in its place (hud_layout.rs) at the player's HUD size.
fn arrange(
    places: Option<Res<crate::hud_layout::Places>>,
    mobile: Option<Res<crate::touch_controls::Mobile>>,
    mut panel: Query<(&mut Node, &ComputedUiTargetCamera), With<DamagePanel>>,
    cameras: Query<&Camera>,
    scale: Option<Res<UiScale>>,
    mut texts: Query<&mut TextFont, With<DamageIcon>>,
    mut last: Local<Option<(crate::hud_layout::Places, Vec2, f32)>>,
) {
    let (Some(places), Ok((mut node, target))) = (places, panel.single_mut()) else {
        return;
    };
    let Some(size) = target.get().and_then(|c| cameras.get(c).ok()).and_then(|c| c.logical_viewport_size()) else {
        return;
    };
    let size = size / scale.map_or(1., |s| s.0);
    let touch = mobile.is_some_and(|m| !m.pad);
    let unit = if touch { size.y / WINDOW } else { 1. };
    if *last == Some((*places, size, unit)) {
        return;
    }
    *last = Some((*places, size, unit));
    use crate::hud_layout::Group;
    let at = if touch {
        places.corner_distances(Group::Damage, RIGHT * unit, BOTTOM * unit, size)
    } else {
        places.beside_dial(RIGHT, BOTTOM, WIDTH, size)
    };
    let grown = places.0[Group::Damage as usize].scale * unit;
    (node.right, node.bottom) = (px(at.x), px(at.y));
    node.padding = UiRect::all(px(PADDING * grown));
    node.row_gap = px(ROW_GAP * grown);
    for mut font in &mut texts {
        font.font_size = FontSize::Px(TEXT * grown);
    }
}

#[allow(clippy::too_many_arguments)]
fn update(
    driving: Res<crate::Driving>,
    presentation: Option<Res<crate::race_start::Presentation>>,
    menu: Option<Res<crate::pause_menu::PauseMenu>>,
    post: Option<Res<crate::post_race::PostRace>>,
    replay: Option<Res<crate::replay::Replay>>,
    front: Option<Res<crate::front_end::FrontEnd>>,
    mut panel: Query<&mut Visibility, With<DamagePanel>>,
    mut icons: Query<(&DamageIcon, &mut TextColor)>,
) {
    let Some(state) = indicators(&driving.runtime.state.car.owner.vehicle) else {
        return;
    };
    let hidden = crate::race_hud::osd_hidden(
        presentation.as_deref(),
        menu.as_deref(),
        post.as_deref(),
        replay.as_deref(),
        front.as_deref(),
    );
    for mut visibility in &mut panel {
        *visibility = if state.any && !hidden {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }
    for (icon, mut colour_slot) in &mut icons {
        *colour_slot = TextColor(colour(state.grades[icon.0]));
    }
}
