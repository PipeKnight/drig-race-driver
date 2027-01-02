//! The scene's environment (ornament levels, trees, ground cover, sky, night lights and time-of-day lighting), moved out of `scene_app` in main.rs (FIDELITY_BACKLOG row 143).

use super::*;

/// The scene's environment: ornament levels, source trees, ground cover,
/// the route's sky and image-based light, night lights and the
/// time-of-day lighting of timeline routes.
#[allow(clippy::too_many_arguments)]
pub(crate) fn install_scene_environment(
    app: &mut App,
    root: &Path,
    route: &Route,
    graphics: &graphics::Settings,
    tree_cards: &mut tree_cards::Cards,
    track: bool,
    collision: bool,
    drive: bool,
    sun_authored: bool,
    anchor: Option<Mat4>,
    night_mode: grid_tools::time_of_day::Mode,
    night_preparation: &mut Option<headlight_frame::Preparation>,
    track_light_mode: Option<grid_tools::time_of_day::Mode>,
) -> Result<(), Box<dyn std::error::Error>> {
    ornament_lod::install(app);
    if track && graphics.source_trees {
        if !tree_cards.wind.parts.is_empty() {
            app.insert_resource(std::mem::take(&mut tree_cards.wind));
        }
        app.insert_resource(night_lights::Foliage(std::mem::take(&mut tree_cards.night)));
        source_trees::install(app);
        if cfg!(all(target_os = "macos", target_arch = "aarch64"))
            && drive && track_light_mode == Some(grid_tools::time_of_day::Mode::Timeline)
            && crate::dev::var("GRID_METAL_TREE_SHADOW_STREAM").as_deref() != Ok("0")
        {
            source_trees::install_shadow_stream(app);
        }
        tree_cards::install(app, std::mem::take(tree_cards), graphics.enhanced(), night_mode);
    }
    #[cfg(feature = "dlaa")]
    if graphics.thin_motion_antenna {
        thin_motion::install(app)?;
    }

    if track
        && !collision
        && ground_effect_assets::enabled()
        && graphics.options.ground_layers > 0
        && let Err(error) = ground_detail::install(app, root, route, graphics.options.ground_layers)
    {
        warn!("Ground cover unavailable; continuing: {error}");
    }
    if graphics.source_ibl && (!graphics.enhanced() || !graphics.source_sky || !track) {
        return Err(
            "--ibl source requires enhanced graphics and a source-sky track scene".into(),
        );
    }
    // The route's own sky on every track and preset (docs/SKY.md).
    if graphics.source_sky && track {
        sky::install(app, root, route, graphics.source_ibl, graphics.source_sky_tone)?;
    }
    if night_mode != grid_tools::time_of_day::Mode::None {
        let (street, cookie, timeline) = night_lights::load(root, route);
        let headlights = night_preparation
            .take()
            .map(headlight_frame::Preparation::finish)
            .transpose()
            .unwrap_or_else(|error| {
                eprintln!("night_lights headlights skipped: {error}");
                None
            });
        night_lights::install(app, night_lights::Setup {
            mode: night_mode,
            unit: graphics.emissive_unit.unwrap_or(graphics.sun_illuminance() / std::f32::consts::PI),
            street,
            headlights,
            still: (!drive).then(|| anchor.unwrap_or(Mat4::IDENTITY)),
            cookie,
            timeline,
        })?;
    }
    if night_mode == grid_tools::time_of_day::Mode::None && track && drive && night_shadows::derives(root, route) {
        night_lights::install_derived_shadows(app);
    }
    // Time-of-day routes: the scene lights follow the timeline
    // (docs/TRACK_ENVIRONMENT.md "Night level").
    if track_light_mode == Some(grid_tools::time_of_day::Mode::Timeline) {
        let environment = grid_tools::environment::Environment::for_route(root, route)?;
        let timeline = grid_tools::time_of_day::Timeline::load(root, route).ok().flatten();
        if graphics.track_grade && let Some(timeline) = timeline.clone() {
            let day_fraction = sky::static_start();
            println!("graphics_grade route_clock static_day_fraction={day_fraction}");
            app.insert_resource(track_grade::StaticTimeline { timeline, day_fraction });
        }
        timeline_lighting::install(app, &environment.lighting, timeline, graphics, !sun_authored);
    }
    Ok(())
}
