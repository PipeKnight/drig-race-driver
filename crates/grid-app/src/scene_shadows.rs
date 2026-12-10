//! The scene's shadows and light clusters (cascade coverage, clustered lights, the authored shadow layout and the vehicle fit), moved out of `scene_app` in main.rs (FIDELITY_BACKLOG row 143).

use super::*;

/// The scene's shadows: the cascade coverage patch, the clustered lights,
/// the track's far shadow range and the authored shadow layout with the
/// vehicle fit and the lamp trial's day mask.
#[allow(clippy::too_many_arguments)]
pub(crate) fn install_scene_shadows(
    app: &mut App,
    graphics: &graphics::Settings,
    track: bool,
    collision: bool,
    headless: bool,
    vehicle_shadow_fit: Option<shadow_layout::VehicleFit>,
    track_light_mode: Option<grid_tools::time_of_day::Mode>,
    source_projector_request: &Option<source_projector_request::Request>,
    headlight_lumens: Option<f32>,
) -> Result<(), Box<dyn std::error::Error>> {
    if track && !headless {
        app.add_systems(Update, object_materials::patch_csm_coverage);
    }
    light_clusters::install(app, graphics.reflection_mode == 3);
    let authored_layout = shadow_layout::enabled();
    if let Some(range) = shadow_layout::TrackWorldFar::for_sun(track && !collision, authored_layout, graphics) {
        app.insert_resource(range);
    }
    if authored_layout && graphics.shadow_quality.map_size().is_some() {
        if let Some(fit) = vehicle_shadow_fit {
            app.insert_resource(fit);
        }
        shadow_layout::install(app, graphics.shadow_quality, track_light_mode);
        if track && !collision && !headless
            && source_projector_request.is_none() && headlight_lumens.is_none()
        {
            car_reflection_overlay::lamp_linear_trial::day_mask::install(
                app, graphics.shadow_quality,
            )?;
        }
    }
    Ok(())
}
