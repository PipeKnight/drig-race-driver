//! The drivers, the cockpit and the route's cloth (exterior and cockpit drivers, cloth colours and live cloth motion), moved out of `scene_app` in main.rs (FIDELITY_BACKLOG row 143).

use super::*;

/// The scene's figures and cloth: the exterior and cockpit drivers with
/// their body material, the cockpit, and the route's cloth colours and live
/// motion (with the fixed inspection camera of a capture).
#[allow(clippy::too_many_arguments)]
pub(crate) fn install_drivers_and_cloth(
    app: &mut App,
    root: &Path,
    route: &Route,
    cockpit: Option<cockpit::Cockpit>,
    exterior_drivers: Option<exterior_driver::Pending>,
    route_cloth: route_cloth_cache::Loaded,
    orbit: &Orbit,
    eye: Option<Vec3>,
    capture_orbit_rate: Option<f32>,
    render_fixed_step: bool,
    render_fps: Option<u32>,
    drive_ticks: Option<u64>,
    track: bool,
    collision: bool,
    headless: bool,
    drive: bool,
    interactive: bool,
    // `[graphics] cloth = off` (row 92): the cloth keeps its rest pose.
    cloth_live: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    if exterior_drivers.is_some() || cockpit.as_ref().is_some_and(|c| c.driver.is_some()) {
        exterior_driver::body::install(app)?;
    }
    if let Some(cockpit) = cockpit {
        app.insert_resource(cockpit);
    }
    if let Some(pending) = exterior_drivers {
        app.insert_resource(pending);
        exterior_driver::install(app);
    }
    let motion = route_cloth.motion.filter(|_| cloth_live);
    let has_moving_cloth = motion.is_some();
    if let Some(cloth) = motion {
        app.insert_resource(cloth);
    }
    app.insert_resource(route_cloth.colour_materials);
    if track && !headless && !collision {
        route_cloth_cache::colour::install(app, root, route)?;
        // Wind belongs to the scene, including worlds without cloth actors.
        let inspection = if has_moving_cloth
            && route_cloth_live::inspection_enabled()
            && drive && eye.is_some()
            && app.world().contains_resource::<Capture>()
        {
            if app.world().contains_resource::<cine::Cine>()
                || app.world().contains_resource::<route_audit::Audit>()
                || capture_orbit_rate.is_some()
            {
                return Err("live route cloth inspection requires the ordinary driving camera".into());
            }
            if !render_fixed_step || !drive_ticks.is_some_and(|n| (1..=3600).contains(&n)) {
                return Err("fixed cloth inspection needs --render-fixed-step and --drive-ticks 1..3600".into());
            }
            Some(camera_transform(orbit))
        } else {
            None
        };
        // The offscreen runner requests a 60 Hz render cadence by default.
        // Use that cadence for a fixed viewer, independently of GPU warm-up
        // and readback wall time. Live windows use Bevy's scene delta.
        let fixed_view_delta = (!drive && !interactive).then(|| {
            if render_fixed_step {
                f64::from(grid_tools::source_vehicle::DELTA)
            } else {
                1. / f64::from(render_fps.unwrap_or(60))
            }
        });
        route_cloth_live::install(app, root, route, inspection, fixed_view_delta);
        if let Some(scene) = route_cloth.tethers {
            tethered::install(app, scene, fixed_view_delta);
        }
    }
    Ok(())
}
