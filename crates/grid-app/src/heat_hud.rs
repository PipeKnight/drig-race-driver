//! AUTHORED: the tyres' and brakes' temperatures in the race
//! (`[osd] heat_display`, off by default), only with one of the heat extras on
//! ([HEAT_MODEL.md](../../../docs/HEAT_MODEL.md)). Four tyres as seen from
//! above, front at the top, each with its brake on the inner side: blue is
//! cold, light is right, yellow and red are too hot. It stands beside the dial
//! at the HUD's size (hud_layout.rs) and is hidden whenever the race HUD is.
use crate::race_hud::HudView;
use bevy::prelude::*;

/// Its size at 100 %, in half screen heights.
pub const SIZE: Vec2 = Vec2::new(0.16, 0.2);

#[derive(Component)]
struct Panel;

/// A tyre or a brake of wheel `.0` (0 rear left, 1 rear right, 2 front left,
/// 3 front right, as in the vehicle).
#[derive(Component, Clone, Copy)]
enum Mark {
    Tyre(usize),
    Brake(usize),
}

pub(crate) fn install(app: &mut App) {
    app.add_systems(Update, (spawn, arrange, update).chain().after(crate::hud_layout::arrange));
}

fn spawn(mut commands: Commands, camera: Query<Entity, With<crate::ViewerCamera>>, mut done: Local<bool>) {
    let Some(camera) = camera.iter().next().filter(|_| !*done) else {
        return;
    };
    *done = true;
    let panel = (
        Panel,
        crate::text_layers::TextLayer::Hud,
        Node { position_type: PositionType::Absolute, border_radius: BorderRadius::all(vh(0.8)), ..default() },
        BackgroundColor(Color::srgba(0., 0., 0., 0.4)),
        Visibility::Hidden,
        UiTargetCamera(camera),
    );
    commands.spawn(panel).with_children(|panel| {
        for wheel in 0..4 {
            for mark in [Mark::Tyre(wheel), Mark::Brake(wheel)] {
                panel.spawn((mark, place(mark), BackgroundColor(colour(0.))));
            }
        }
    });
}

/// Where a mark stands in the panel, in percent of it.
fn place(mark: Mark) -> Node {
    let (wheel, inset, width, height) = match mark {
        Mark::Tyre(wheel) => (wheel, 8., 21., 38.),
        Mark::Brake(wheel) => (wheel, 33., 8., 26.),
    };
    let (left, front) = (wheel % 2 == 0, wheel >= 2);
    let end = 7. + (38. - height) / 2.;
    Node {
        position_type: PositionType::Absolute,
        left: if left { percent(inset) } else { auto() },
        right: if left { auto() } else { percent(inset) },
        top: if front { percent(end) } else { auto() },
        bottom: if front { auto() } else { percent(end) },
        width: percent(width),
        height: percent(height),
        border_radius: BorderRadius::all(vh(0.35)),
        ..default()
    }
}

/// The colour of a level (`Heat::tyre_level`): -1 cold, 0 right, 1 too hot.
fn colour(level: f32) -> Color {
    let stops = [
        (-1., [0.16, 0.42, 1.]),
        (-0.25, [0.45, 0.75, 1.]),
        (0., [0.86, 0.9, 0.92]),
        (0.4, [1., 0.82, 0.15]),
        (1., [0.95, 0.12, 0.08]),
    ];
    let level = level.clamp(-1., 1.);
    let k = (1..stops.len()).find(|&k| level <= stops[k].0).unwrap_or(stops.len() - 1);
    let ((from, a), (to, b)) = (stops[k - 1], stops[k]);
    let x = (level - from) / (to - from);
    let [r, g, b] = std::array::from_fn(|i: usize| a[i] + (b[i] - a[i]) * x);
    Color::srgb(r, g, b)
}

/// Keeps the panel beside the dial when the race HUD is arranged anew.
fn arrange(taken: Option<Res<crate::hud_layout::Taken>>, mut panel: Query<&mut Node, With<Panel>>, mut placed: Local<bool>) {
    let Some(taken) = taken.filter(|taken| taken.is_changed() || !*placed) else { return };
    let Ok(mut node) = panel.single_mut() else { return };
    let Some((scale, at)) = taken.near_dial(SIZE) else {
        node.display = Display::None;
        return;
    };
    *placed = true;
    node.display = Display::Flex;
    (node.right, node.bottom) = (percent(at.x * 100.), percent(at.y * 100.));
    (node.width, node.height) = (vh(SIZE.x * scale * 50.), vh(SIZE.y * scale * 50.));
}

fn update(
    driving: Option<Res<crate::Driving>>,
    view: Res<HudView>,
    mut panel: Query<&mut Visibility, With<Panel>>,
    mut marks: Query<(&Mark, &mut BackgroundColor, &mut Node), Without<Panel>>,
) {
    let heat = driving.as_ref().and_then(|d| d.runtime.heat()).filter(|_| view.show_heat && !view.hidden);
    for mut visibility in &mut panel {
        visibility.set_if_neq(if heat.is_some() { Visibility::Inherited } else { Visibility::Hidden });
    }
    let Some(heat) = heat else { return };
    for (mark, mut background, mut node) in &mut marks {
        let (on, level) = match *mark {
            Mark::Tyre(i) => (heat.options.tyres, heat.tyre_level(i)),
            Mark::Brake(i) => (heat.options.brakes, heat.brake_level(i)),
        };
        let display = if on { Display::Flex } else { Display::None };
        if node.display != display {
            node.display = display;
        }
        background.set_if_neq(BackgroundColor(colour(level)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_colours_run_from_blue_over_light_to_red() {
        let c = |level| colour(level).to_srgba();
        assert!(c(-1.).blue > 0.9 && c(-1.).red < 0.3);
        assert!(c(0.).red > 0.8 && c(0.).green > 0.8 && c(0.).blue > 0.8);
        assert!(c(0.4).red > 0.9 && c(0.4).green > 0.7 && c(0.4).blue < 0.3);
        assert!(c(1.).red > 0.9 && c(1.).green < 0.2);
        for k in -100..100 {
            let (a, b) = (c(k as f32 / 100.), c((k + 1) as f32 / 100.));
            assert!((a.red - b.red).abs() + (a.green - b.green).abs() + (a.blue - b.blue).abs() < 0.08, "{k}");
        }
    }
}
