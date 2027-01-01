//! The track's own rendering (grade, layered road and land, decals, water, mapped ornaments, light shafts, reflection probes, wheel and clearcoat passes), moved out of `scene_app` in main.rs (FIDELITY_BACKLOG row 143).

use super::*;

/// The track's rendering: the grade and parity projection, deferred
/// reflections, the layered road and land with ground occlusion, decal
/// lighting, water, the forward track's mapped ornaments, god-ray cards and
/// object materials, the reflection probe and its calibration, and the
/// clearcoat, sidewall and wheel exposure passes.
#[allow(clippy::too_many_arguments)]
pub(crate) fn install_track_rendering(
    app: &mut App,
    root: &Path,
    route: &Route,
    graphics: &graphics::Settings,
    field: &Field,
    car: &Car,
    anchor: Option<Mat4>,
    parity_pose: &Option<ordinary_parity_pose::Fixture>,
    surface_rgb_override: &Option<PathBuf>,
    track: bool,
    collision: bool,
    headless: bool,
    reference: bool,
    drive: bool,
    forward_track: bool,
    native_smoke_route_admitted: bool,
    reflection_calibration: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    if graphics.track_grade {
        track_grade::install(app);
    }
    if let Some(fixture) = &parity_pose {
        fixture.set_projection(app);
    }
    if matches!(graphics.reflection_mode, 1 | 2) {
        if !graphics.enhanced() {
            return Err("deferred/SSR reflections require enhanced graphics".into());
        }
        app.insert_resource(bevy::pbr::DefaultOpaqueRendererMethod::deferred());
    }
    // The route's layered road and infield on every preset (docs/SKY.md);
    // land.pssg and its layered infield on every preset too (ground cover
    // lies on it, F699).
    if graphics.layered_track && track && !collision {
        if !matches!(graphics.reflection_mode, 1 | 2)
            && ground_ao::enabled()
            && let Some(anchor) = anchor
        {
            ground_ao::install(app, root, route, field, &car.low_lods, anchor)?;
        }
        let land = graphics.source_land;
        track_surface::install(app, root, route, graphics, land, surface_rgb_override.as_deref())?;
    }
    if track && !headless && !collision && graphics.enhanced() && graphics.track_grade
        && let Err(error) = track_decals::source_light::install(
            app, root, route, graphics, graphics.source_land,
        )
    {
        eprintln!("source decal lighting unavailable: {error}");
    }
    // A non-reflective marking can be the only user of the contact mask.
    // Install the resize listener once, after both families have requested their targets.
    if app.world().contains_resource::<track_surface::PlanarReflection>()
        || app.world().contains_resource::<ground_ao::ScreenMask>()
    {
        track_surface::wet_targets::install(app);
    }
    // land.pssg's water.fx draws, which load_package leaves out (row 108).
    if track && !collision && graphics.source_land {
        water::install(app, root, route)?;
    }
    // Either family can request a live map. Only that producer needs
    // a second set of materials and the coarse startup prop sections.
    track_surface::prepare_writers(app, root, route, car)?;
    let stage_a = crate::dev::var("GRID_DIAGNOSTIC_TYPE2_STAGE_A").as_deref() == Ok("1");
    let ornament_owner = crate::dev::var("GRID_DIAGNOSTIC_ORNAMENT_OWNER").is_ok();
    if stage_a
        && (!forward_track
            || !reference
            || !graphics.enhanced()
            || !graphics.track_grade
            || graphics.anti_aliasing != 2
            || (graphics.width, graphics.height) != (1280, 1024)
            || !app.world().contains_resource::<Capture>()
            || ornament_owner)
    {
        return Err("Stage A requires a 1280x1024 forward enhanced reference capture with track grade, AA off and no ornament owner marker".into());
    }
    if forward_track {
        // The garage's surfaces reflect the static scene map on every preset.
        if (graphics.enhanced() || !car.garage_surfaces.is_empty()) && graphics.track_grade {
            car_reflections::install_scenery(app, root, route);
            if mapped_ornament::main_view_encoded_filter() {
                app.add_plugins(bevy::render::extract_component::ExtractComponentPlugin::<
                    bevy::pbr::MainPassEncodedEnvironmentFilter,
                >::default());
            }
        }
        if stage_a || ornament_owner {
            ornament_phase_witness::install(app, graphics.width, graphics.height, stage_a);
        }
        mapped_ornament::install(
            app,
            root,
            route,
            &car.mapped_ornaments,
            graphics.enhanced() && matches!(graphics.anti_aliasing, 1 | 2),
        )?;
        if !car.garage_surfaces.is_empty() {
            mapped_ornament::garage::load(app, root, route, &car.garage_surfaces)?;
        }
    }
    // objects.pssg's god-ray cards (row 107).
    if track {
        // GRID_SHAFT_BLEND=linear blends a race's shafts in linear light, as before.
        let display = !car.garage_surfaces.is_empty()
            || crate::dev::var("GRID_SHAFT_BLEND").as_deref() != Ok("linear");
        let race = graphics.enhanced() && car.garage_surfaces.is_empty();
        let chosen = light_shafts::Rays { rays: graphics.light_shafts, mist: graphics.mist };
        light_shafts::install(app, root, route, display, race.then_some(chosen))?;
        let seconds = object_materials::animated_atlas::reference_seconds(parity_pose.is_some())?;
        if !car.object_laser_materials.is_empty() {
            object_materials::laser::install(app, seconds)?;
        }
        if car.object_emissive_materials.values().any(|e| e.atlas.is_some()) {
            object_materials::animated_atlas::install(app, seconds)?;
        }
    }
    if graphics.reflection_mode == 3 {
        if !graphics.enhanced()
            || !graphics.source_ibl
            || !track
            || collision
            || !(reference || drive)
            || (!route.is_default() && !native_smoke_route_admitted)
        {
            return Err("--reflections probe requires enhanced source IBL and default Donington or the exact validated native BMW route".into());
        }
        scene_probe::install(app, root, route)?;
    }
    if graphics.moving_probe && graphics.reflection_mode != 3 {
        return Err("--probe-update moving requires --reflections probe".into());
    }
    if reflection_calibration {
        if !track || collision || !(reference || drive) {
            return Err("reflection calibration requires Donington reference/drive".into());
        }
        scene_probe::install_calibration(app, root, route)?;
    }
    if graphics.enhanced() && graphics.clearcoat_prepass_fix {
        clearcoat_prepass::install(app);
    }
    if graphics.enhanced() && graphics.wheel_shutter_seconds > 0. {
        sidewall_filter::install(app);
    }
    if graphics.enhanced() && drive && graphics.wheel_geometry_shutter_seconds > 0. {
        wheel_exposure::install(app);
    }
    Ok(())
}
