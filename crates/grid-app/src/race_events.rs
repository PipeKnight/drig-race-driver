//! The rules of the race disciplines on top of the driving (Drift Battle and Drift GP, the demolition derby, Le Mans), moved out of `scene_app` in main.rs (FIDELITY_BACKLOG row 143).

use super::*;

/// The discipline rules on top of the race: the drift event, the results'
/// classes and points, the demolition derby and the Le Mans time limit
/// and time of day. Returns the route's time-of-day mode.
#[allow(clippy::too_many_arguments)]
pub(crate) fn install_race_events(
    app: &mut App,
    root: &Path,
    route: &Route,
    driving: &Driving,
    (drift_format, rivals): (Option<grid_tools::virtual_race::Format>, &drift_event::Rivals),
    trial_laps: Option<u32>,
    ai_characteristics: &Option<PathBuf>,
    opponent_drivers: &[Option<i32>],
    ai_specials: &grid_tools::ai_teams::Specials,
    ai_settings: &grid_tools::ai_pacing::Settings,
    car_classes: &mut Vec<String>,
    race_points: &Option<Vec<i32>>,
    demolition: bool,
    headlight_preparation: &Option<headlight_pilot::Preparation>,
    source_projector_request: &Option<source_projector_request::Request>,
    race_limit: Option<f64>,
) -> Result<grid_tools::time_of_day::Mode, Box<dyn std::error::Error>> {
    // Drift Battle on top of the race, Drift GP on top of the solo run
    // (docs/DISCIPLINES.md).
    if let Some(format) = drift_format {
        let cars = driving.opponents.as_ref().map_or(1, |o| o.multi.cars.len());
        // The virtual race's driver skill: the player 1.0 (0x62B170 without a
        // driver row), opponent k its driver's virtual_performance.
        let skills = grid_tools::ai_skills::Field::load(root, opponent_drivers, ai_characteristics.as_deref())?
            .with_specials(ai_specials);
        // Up to 20 cars: a career field as virtual rivals.
        let performances: Vec<f32> = (0..20)
            .map(|k| if k == 0 { 1. } else { skills.value(k, "virtual_performance") })
            .collect();
        drift_event::install(
            app,
            root,
            route,
            (format, cars, trial_laps.unwrap_or(1)),
            ai_settings.level_ratio(),
            &performances,
            rivals,
        )?;
        if let Some(mut post) = app.world_mut().get_resource_mut::<post_race::PostRace>() {
            post.drift = true;
        }
    }
    if !car_classes.is_empty() {
        app.insert_resource(post_race::CarClasses(std::mem::take(car_classes)));
    }
    if let Some(points) = &race_points {
        app.insert_resource(post_race::RacePoints(points.clone()));
    }
    if demolition {
        let cars = driving.opponents.as_ref().map_or(1, |o| o.multi.cars.len());
        let settings = grid_tools::demolition::Settings::load(root)?;
        println!("drive_demolition version=1 event=setup cars={cars} settings={settings:?}");
        app.insert_resource(demolition_event::DemolitionEvent::new(settings, cars))
            .add_systems(FixedUpdate, demolition_event::tick.after(drive_tick));
    }
    // Le Mans: the time-limited race, its class results and the time of
    // day on the route that has one (docs/LE_MANS.md).
    let mode_result = grid_tools::time_of_day::Mode::for_route(root, route);
    let mode = if headlight_preparation.is_some() || source_projector_request.is_some() {
        mode_result.map_err(|e| format!("requested headlight pilot: source route mode unavailable: {e}"))?
    } else {
        mode_result.unwrap_or(grid_tools::time_of_day::Mode::None)
    };
    if race_limit.is_some() || mode == grid_tools::time_of_day::Mode::Timeline {
        let db = grid_tools::read_database(root)?;
        let mut cars = vec![driving.runtime.car().clone()];
        if let Some(o) = &driving.opponents {
            cars.extend(o.multi.cars.iter().skip(1).map(|c| c.car().clone()));
        }
        let classes = cars
            .iter()
            .map(|c| grid_tools::series::lemans_class(&db, c))
            .collect::<Result<Vec<_>, _>>()?;
        let timeline = grid_tools::time_of_day::Timeline::load(root, route)?;
        println!(
            "drive_time_of_day version=1 event=setup mode={mode:?} curves={} classes={}",
            timeline.as_ref().map_or(0, |t| t.curves.len()),
            classes.iter().map(|c| c.name.as_str()).collect::<Vec<_>>().join(",")
        );
        app.insert_resource(le_mans_event::LeMansEvent::new(race_limit, mode, classes, timeline))
            .add_systems(Startup, le_mans_event::spawn_hud)
            .add_systems(Update, le_mans_event::show_hud)
            .add_systems(FixedUpdate, le_mans_event::tick.after(drive_tick))
            .add_systems(
                RunFixedMainLoop,
                le_mans_event::show
                    .after(replay::control)
                    .in_set(RunFixedMainLoopSystems::AfterFixedMainLoop),
            );
    }
    Ok(mode)
}
