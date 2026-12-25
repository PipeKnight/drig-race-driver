//! The car's lamp materials and reflections, moved out of `scene_app` in main.rs (FIDELITY_BACKLOG row 143).

use super::*;

/// The car lamps: the authored lamp signals of a driven race (unless chosen
/// on the command line), then the lamp reflector and lens materials.
#[allow(clippy::too_many_arguments)]
pub(crate) fn install_car_lamps(
    app: &mut App,
    root: &Path,
    car: &mut Car,
    field: &Field,
    graphics: &mut graphics::Settings,
    lamp_signals_explicit: bool,
    drive: bool,
    collision: bool,
    headless: bool,
    native_smoke_context: &Option<native_smoke::Validated>,
) -> Result<(), Box<dyn std::error::Error>> {
    if !lamp_signals_explicit && drive && !collision && !headless && native_smoke_context.is_none() {
        // The isolated native smoke diagnostic requires lamps off in all three arms.
        graphics.lamp_signals = lamp_signals::Mode::from_authored_state(
            app.world().get_resource::<vehicle_lights::State>(),
        );
    }
    if graphics.lamp_signals != lamp_signals::Mode::Off {
        match lamp_signals::prepare(root, car, field.car_model.len().max(1)) {
            Ok(prepared) => {
                app.insert_resource(prepared);
                lamp_signals::install(app, graphics.track_grade)?;
            }
            Err(error) if graphics.lamp_signals == lamp_signals::Mode::Authored => {
                eprintln!("lamp_signals authored source unavailable: {error}; using scene materials");
                graphics.lamp_signals = lamp_signals::Mode::Off;
            }
            Err(error) => return Err(error.into()),
        }
    }
    lamp_materials::prepare_frames(car, graphics.lamp_reflectors, graphics.lamp_lenses)?;
    lamp_materials::validate(car, graphics.lamp_reflectors, graphics.lamp_lenses)?;
    if graphics.lamp_reflectors != lamp_materials::Mode::Off || graphics.lamp_lenses != lamp_materials::Mode::Off || graphics.lamp_signals != lamp_signals::Mode::Off {
        lamp_materials::install(app);
    }
    Ok(())
}


/// The car's reflections (environment cube, overlay and glazing pane), the
/// paint environment and the window response. Returns whether the track is
/// drawn forward (no deferred or screen-space reflections).
#[allow(clippy::too_many_arguments)]
pub(crate) fn install_car_reflections(
    app: &mut App,
    root: &Path,
    route: &Route,
    graphics: &graphics::Settings,
    car_reflections_level: car_reflections::Level,
    anchor: Option<Mat4>,
    track_cube: bool,
    parked: bool,
    drive: bool,
    track: bool,
    collision: bool,
    headless: bool,
) -> Result<bool, Box<dyn std::error::Error>> {
    if !matches!(car_reflections_level, car_reflections::Level::Off | car_reflections::Level::Static)
        && graphics.reflection_mode == 3
    {
        return Err("--car-reflections replaces --reflections probe; choose one".into());
    }
    // Nobody drives a parked car, so its cube is centred where it stands.
    let reference_vehicle = if parked && !drive { anchor } else { None };
    let forward_track = track && !collision && !headless && !matches!(graphics.reflection_mode, 1 | 2);
    car_reflections::install(
        app, car_reflections_level, root, route, reference_vehicle, forward_track, graphics.garage,
    );
    if graphics.car_reflections.is_none() && track_cube && !headless {
        app.add_systems(Startup, car_reflections::report_adapter);
    }
    let source_route = (track && !collision && !headless).then_some((root, route));
    if car_reflections_level != car_reflections::Level::Off || (drive && !collision && !headless) {
        car_reflection_overlay::install_vehicle_display(app, source_route)?;
    }
    if car_reflections_level != car_reflections::Level::Off {
        // Like the garage's own surfaces, the cars parked in it take the
        // original's paint program on every preset.
        let full_source = (graphics.enhanced() || graphics.garage) && graphics.track_grade;
        let source_windows = matches!(graphics.anti_aliasing, 1 | 2)
            && graphics.window_pilot == window_response::Mode::Off;
        car_reflection_overlay::install(app, source_route, full_source, source_windows)?;
        pane_slab::install(app);
    }
    if graphics.paint_environment > 0. {
        paint_environment::install(app)?;
    }
    if graphics.window_pilot != window_response::Mode::Off {
        window_response::install(app, graphics.window_pilot)?;
    }
    Ok(forward_track)
}
