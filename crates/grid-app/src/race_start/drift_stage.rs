//! Drift GP's pre-race pair, outside the live solo driving field.
use std::{error::Error, path::Path};

use bevy::prelude::*;
use grid_formats::{binxml, car_collision, game_fs::read, grid, pssg};
use grid_tools::{route::Route, series, source_vehicle::Runtime};

/// Slot 1 may be a display model instead of a simulated opponent.
pub(crate) struct Poses {
    pub(crate) player: Mat4,
    pub(crate) rival: Option<Mat4>,
    pub(crate) locks: [Option<f32>; 2],
}

impl Poses {
    pub(crate) fn pose(&self, slot: usize) -> Option<Mat4> {
        match slot {
            0 => Some(self.player),
            1 => self.rival,
            _ => None,
        }
    }

    pub(crate) fn lock(&self, slot: usize) -> Option<f32> {
        self.pose(slot)?;
        self.locks[slot]
    }
}

/// Render and camera inputs for the staged pair. The two poses are constructed
/// from the same grid records as the dolly anchor; neither changes the live
/// player runtime or becomes an opponent in the driving world.
#[derive(Resource)]
pub(crate) struct Stage {
    pub(crate) markers: [grid::Marker; 2],
    pub(crate) player_pose: Mat4,
    pub(crate) rival_pose: Mat4,
    pub(crate) rival_model: usize,
    rival_wheels: [grid_tools::source_vehicle::WheelPose; 4],
    rival_maximum_steering_angle: f32,
    pub(crate) rival_driver: Option<i32>,
    pub(crate) rival_livery: String,
}

/// Two already-loaded actors on the forced cinematic grid shared by
/// Pro Touge's first intro and combined Results, and by a career
/// head-to-head's intro (0x5A1BD0 → 0x5C54D0).
#[derive(Resource)]
pub(crate) struct LoadedPair {
    pub(crate) markers: [grid::Marker; 2],
    pub(crate) player_pose: Mat4,
    pub(crate) rival_pose: Mat4,
}

impl LoadedPair {
    pub(crate) fn load(root: &Path, route: &Route, driving: &crate::Driving) -> Result<Self, Box<dyn Error>> {
        let player = &driving.runtime;
        let rival = driving.opponents.as_ref().and_then(|field| field.multi.cars.get(1)).ok_or("the pair's rival is missing")?;
        let bodies = [player.body_extents(), rival.body_extents()];
        let dimensions = [
            2. * bodies[0].half_width.abs().max(bodies[1].half_width.abs()),
            (bodies[0].front.abs() + bodies[0].rear.abs()).max(bodies[1].front.abs() + bodies[1].rear.abs()),
        ];
        let bytes = read(root.join(route.file("grids.pssg")))?;
        let markers = grid::drift_intro_pair(&pssg::read_tree(&bytes)?, dimensions)?;
        let mut formation = grid_tools::source_vehicle::Formation::default();
        let player_pose = Mat4::from_cols_array(&player.grid_pose(&markers[0], &mut formation)?);
        let rival_pose = Mat4::from_cols_array(&rival.grid_pose(&markers[1], &mut formation)?);
        Ok(Self { markers, player_pose, rival_pose })
    }
}

/// The Demolition Derby intro's camera anchor: the front row, grid cars 0 and
/// 1 (0x5987B2), wherever the player starts. The cars stay on their standing
/// grid; 0x5A1BD0 stages only the drift and touge pairs.
pub(crate) fn front_row(root: &Path, route: &Route) -> Result<[grid::Marker; 2], Box<dyn Error>> {
    let bytes = read(root.join(route.file("grids.pssg")))?;
    let tree = pssg::read_tree(&bytes)?;
    let marker = |slot: usize| grid::read_slot(&tree, format!("slot_{slot:02}").as_bytes(), route.subroute());
    Ok([marker(0)?, marker(1)?])
}

/// The standing grid's slot of a car that drives alone.
pub(crate) fn slot(root: &Path, route: &Route, slot: usize) -> Result<grid::Marker, Box<dyn Error>> {
    let bytes = read(root.join(route.file("grids.pssg")))?;
    Ok(grid::read_slot(&pssg::read_tree(&bytes)?, format!("slot_{slot:02}").as_bytes(), route.subroute())?)
}

/// The rival a career Drift GP names (`[drive] drift_rival_car`,
/// `drift_rival_livery`, the last `opponent_drivers` entry): its last field
/// driver. Without one, the Race Day free-race field supplies the rival.
pub(crate) struct Named {
    pub(crate) car: grid_tools::car::Car,
    pub(crate) livery: usize,
    pub(crate) driver: Option<i32>,
}

/// Drift GP's extra rendered car belongs to the stage scene, by its model
/// ([`Stage::rival_model`]).
#[derive(Component)]
pub(crate) struct Rival(pub(crate) usize);

/// The stages of a career knockout's later matches, the next one first: their
/// rivals are drawn when the event starts and stand by, hidden.
#[derive(Resource, Default)]
pub(crate) struct Later(pub(crate) Vec<Stage>);

pub(crate) fn prepare(
    root: &Path,
    route: &Route,
    player: &Runtime,
    (scene, field, lod): (&mut crate::Car, &mut crate::Field, &str),
    seed: u32,
    (named, opponents): (Option<Named>, &[series::Entry]),
) -> Result<Option<Stage>, Box<dyn Error>> {
    // The pre-intro state walks the event's driver records and displays the
    // last non-human it finds (0x58B460). The rest are scored virtually.
    let (rival, field_cars) = match named {
        Some(named) => {
            let cars = vec![named.car.clone()];
            (named, cars)
        }
        None => {
            let Some(last) = opponents.last() else {
                return Ok(None);
            };
            let named = Named { car: last.car.clone(), livery: last.livery_index.unwrap_or(0), driver: last.driver };
            (named, opponents.iter().map(|entry| entry.car.clone()).collect())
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
        crate::model_offset(&rival_runtime),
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
    Ok(Some(Stage {
        markers, player_pose, rival_pose, rival_model, rival_driver: rival.driver,
        rival_wheels: rival_runtime.drawn_wheels(),
        rival_maximum_steering_angle: rival_runtime.maximum_steering_angle(),
        rival_livery: livery_name(&rival.car, rival.livery),
    }))
}

/// `vehicle_livery.file_string` of a car's shipped livery.
pub(crate) fn livery_name(car: &grid_tools::car::Car, livery: usize) -> String {
    format!("{}_{livery:02}", car.stem())
}

/// Model-space bind frame of a parked wheel, disc or caliper.
#[derive(Component)]
pub(crate) struct RivalWheel {
    pub(crate) index: usize,
    pub(crate) rest: Mat4,
}

pub(crate) fn show_rival(
    driving: Res<crate::Driving>,
    stage: Res<Stage>,
    mut rivals: Query<(&Rival, &mut Visibility)>,
    mut parts: Query<(&RivalWheel, &mut Transform)>,
) {
    let poses = driving.shown.stage.as_ref();
    for (rival, mut visibility) in &mut rivals {
        let shown = poses.is_some() && rival.0 == stage.rival_model;
        visibility.set_if_neq(if shown { Visibility::Inherited } else { Visibility::Hidden });
    }
    let Some(poses) = poses else { return };
    let motion = if let Some(lock) = poses.locks[1] {
        let mut wheels = stage.rival_wheels;
        crate::wheel_presentation::stage_steering(&mut wheels, stage.rival_maximum_steering_angle, lock);
        // The entire parked assembly turns about its hub without spinning.
        wheels.map(crate::caliper_motion)
    } else {
        [Mat4::IDENTITY; 4]
    };
    for (part, mut transform) in &mut parts {
        *transform = Transform::from_matrix(motion[part.index] * part.rest);
    }
}
