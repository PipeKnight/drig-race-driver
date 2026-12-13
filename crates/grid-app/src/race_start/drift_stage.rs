//! Drift GP's pre-race pair, outside the live solo driving field.
use std::{error::Error, path::Path};

use bevy::prelude::*;
use grid_formats::{binxml, car_collision, game_fs::read, grid, pssg};
use grid_tools::{route::Route, series, source_vehicle::Runtime};

/// Render and camera inputs for the staged pair. The two poses are constructed
/// from the same grid records as the dolly anchor; neither changes the live
/// player runtime or becomes an opponent in the driving world.
#[derive(Resource)]
pub(crate) struct Stage {
    pub(crate) markers: [grid::Marker; 2],
    pub(crate) player_pose: Mat4,
    pub(crate) rival_model: usize,
}

/// The rival a career Drift GP names (`[drive] drift_rival_car`,
/// `drift_rival_livery`, the last `opponent_drivers` entry): its last field
/// driver. Without one, the Race Day free-race field supplies the rival.
pub(crate) struct Named {
    pub(crate) car: grid_tools::car::Car,
    pub(crate) livery: usize,
    pub(crate) driver: Option<i32>,
}

/// Drift GP's extra rendered car belongs to the stage scene.
#[derive(Component)]
pub(crate) struct Rival;

pub(crate) fn prepare(
    root: &Path,
    route: &Route,
    player: &Runtime,
    (scene, field, lod): (&mut crate::Car, &mut crate::Field, &str),
    seed: u32,
    named: Option<Named>,
) -> Result<Option<Stage>, Box<dyn Error>> {
    // The pre-intro state walks the event's driver records and displays the
    // last non-human it finds (0x58B460). The rest are scored virtually.
    let (rival, field_cars) = match named {
        Some(named) => {
            let cars = vec![named.car.clone()];
            (named, cars)
        }
        None => {
            let event = series::Event::prepare(root, "drift_gp", route, Some(player.car()), None, true, seed)?;
            let Some(last) = event.opponents.last() else {
                return Ok(None);
            };
            let named = Named { car: last.car.clone(), livery: last.livery_index.unwrap_or(0), driver: last.driver };
            (named, event.opponents.iter().map(|entry| entry.car.clone()).collect())
        }
    };
    let player_body = player.body_extents();
    let mut width = 2. * player_body.half_width.abs();
    let mut length = player_body.front.abs() + player_body.rear.abs();
    for model in &field_cars {
        let ned = read(root.join(model.file(".ned")))?;
        let bounds = car_collision::read(&binxml::read(&ned)?)?.bounds;
        width = width.max(2. * bounds.max[0].abs());
        length = length.max(bounds.max[2].abs() + bounds.min[2].abs());
    }
    let bytes = read(root.join(route.file("grids.pssg")))?;
    let markers = grid::drift_intro_pair(&pssg::read_tree(&bytes)?, [width, length])?;
    // [I] The intro scene places the pair with a fresh grid generator,
    // player first (docs/START_FORMATION.md).
    let mut formation = grid_tools::source_vehicle::Formation::default();
    let player_pose = Mat4::from_cols_array(&player.grid_pose(&markers[0], &mut formation)?);
    let rival_runtime = Runtime::load(root, route, &rival.car, "slot_00", seed)?;
    let rival_pose = Mat4::from_cols_array(&rival_runtime.grid_pose(&markers[1], &mut formation)?);
    let rival_model = field.models.len();
    let livery = rival.car.livery(rival.livery);
    crate::append_car(
        root, lod, scene,
        rival_pose * crate::model_offset(&rival_runtime),
        &rival.car, rival_model, Some(&livery),
    )?;
    // Register the package for visual material/texture setup, but don't add
    // an index to `car_model`, which enumerates the real driving field.
    field.models.push(rival.car.clone());
    log_line!(
        "race_start_drift_stage event=ready route={} rival={} driver={:?} cue={} \
         player_start={:?} rival_start={:?}",
        route.path(), rival.car, rival.driver, super::rival_intro_cue(rival.driver),
        player_pose.w_axis, rival_pose.w_axis
    );
    Ok(Some(Stage { markers, player_pose, rival_model }))
}

/// The rival stands on its slot while the intro or the results scene
/// (post_race/drift_scene.rs) holds the pair.
pub(crate) fn show_rival(
    presentation: Res<super::Presentation>,
    results: Option<Res<crate::post_race::drift_scene::DriftScene>>,
    mut rival: Single<&mut Visibility, With<Rival>>,
) {
    let held = presentation.uses_drift_stage() || results.is_some_and(|scene| scene.holds_pair());
    **rival = if held { Visibility::Inherited } else { Visibility::Hidden };
}
