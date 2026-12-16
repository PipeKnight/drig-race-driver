//! The scene's shadows and light clusters (cascade coverage, clustered lights, the authored shadow layout and the vehicle fit), moved out of `scene_app` in main.rs (FIDELITY_BACKLOG row 143).

use super::*;

/// `lod_overrides.xml` belongs to the track, not to an individual layout.
/// The track can veto sun maps. It cannot turn a player's shadows back on.
pub(crate) fn track_sun_shadows(root: &Path, route: &Route) -> bool {
    let path = root.join(route.track_file("lod_overrides.xml"));
    if !grid_formats::game_fs::is_file(&path) {
        return true;
    }
    let result = scene_load::read_limit(&path, 1024 * 1024)
        .and_then(|bytes| Ok(shadow_system(&grid_formats::xml_document::read(&bytes)?.document())));
    result.unwrap_or_else(|error| {
        eprintln!("track_shadows path={} using default: {error}", path.display());
        true
    })
}

fn shadow_system(xml: &binxml::Document<'_>) -> bool {
    // 0x64C310 starts enabled and visits direct Systems children in order.
    // Missing or unrecognised values leave the preceding flag alone.
    let mut enabled = true;
    for element in xml.elements.iter().filter(|e| e.parent == Some(0) && e.name == "Systems") {
        for &(name, value) in &element.attributes {
            if name == "shadows" {
                if value.eq_ignore_ascii_case("false") {
                    enabled = false;
                } else if value.eq_ignore_ascii_case("true") {
                    enabled = true;
                }
            }
        }
    }
    enabled
}

#[test]
fn track_shadow_switch_is_independent_of_reflections_and_crowd() {
    let enabled = |input: &str| {
        shadow_system(&grid_formats::xml_document::read(input.as_bytes()).unwrap().document())
    };
    assert!(enabled(r#"<xml><LOD crowd_max_shadow="0"/><Systems reflections="false"/></xml>"#));
    assert!(enabled(r#"<xml><LOD><Systems shadows="false"/></LOD></xml>"#));
    assert!(!enabled(r#"<xml><Systems shadows="False"/><Systems reflections="true"/></xml>"#));
    assert!(!enabled(r#"<xml><Systems shadows="false"/><Systems shadows="?"/></xml>"#));
    assert!(enabled(r#"<xml><Systems shadows="false"/><Systems shadows="TRUE"/></xml>"#));
}

#[test]
#[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
fn track_shadow_switch_follows_the_track_across_layouts() {
    let root = PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
    for (path, expected) in [
        ("tracks/japan/shibuya/route_0", false),
        ("tracks/japan/shibuya/route_7", false),
        ("tracks/europe/donington/route_0", true),
        ("tracks/japan/yokohama_docks/route_0", true),
        ("tracks/europe/jarama/route_1", true),
    ] {
        assert_eq!(track_sun_shadows(&root, &Route::new(path).unwrap()), expected, "{path}");
    }
}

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
