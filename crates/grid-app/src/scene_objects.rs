//! The scene's object passes and crowds (object coverage, crowd preview and route crowds, the source-material and foundation passes), moved out of `scene_app` in main.rs (FIDELITY_BACKLOG row 143).

use super::*;

/// The scene's object passes: the object coverage check, the crowd preview
/// or the route's crowd billboards, the reverse shadow culling and the
/// source-material, sample, crowd-pair, foundation and cheap ornament passes.
#[allow(clippy::too_many_arguments)]
pub(crate) fn install_scene_objects(
    app: &mut App,
    root: &Path,
    route: &Route,
    graphics: &graphics::Settings,
    crowd_preview: crowd_preview::Mode,
    selected_actor_request: &Option<crowd_preview::SelectedActorRequest>,
    crowd_flash_preview: flash_preview::Mode,
    foundation_front: foundation_front::Mode,
    foundation_backing: foundation_backing::Mode,
    parity_pose: &Option<ordinary_parity_pose::Fixture>,
    drive: bool,
    track: bool,
    collision: bool,
    headless: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    if graphics.object_coverage != object_materials::CoverageMode::Off {
        println!("object_coverage mode={:?} target={} mapping=Bevy-A2c-remap-or-Mask35-authored-thickness source_parity=false samples_required={} aa={}", graphics.object_coverage, object_materials::COVERAGE_TARGET, if graphics.enhanced() { 1 } else { 4 }, graphics.anti_aliasing);
        app.add_systems(PostStartup, object_materials::assert_coverage_msaa);
    }
    if crowd_preview != crowd_preview::Mode::Off {
        let prepared = if let Some(request)=selected_actor_request.as_ref() {
            crowd_preview::prepare_with_request(root, route, crowd_preview, Some(request))?
        } else {
            crowd_preview::prepare(root, route, crowd_preview)?
        };
        let flash = if crowd_flash_preview != flash_preview::Mode::Off {
            let anchors = crowd_preview::flash_fixture_anchors(root, &prepared)?;
            Some(flash_preview::prepare(root, crowd_flash_preview, &anchors)?)
        } else { None };
        crowd_preview::install(app, prepared)?;
        if let Some(flash) = flash { flash_preview::install(app, flash)?; }
    } else if (drive || graphics.garage || parity_pose.is_some()) && !headless && track && !collision
        && graphics.options.crowd
        && let Err(error) = crowd_billboards::install_route(app, root, route)
    {
        warn!("Crowd population unavailable on {}: {error}", route.path());
    }
    // Private trial integration: historic target adapters require their old artifact.
    if foundation_front != foundation_front::Mode::Off || foundation_backing != foundation_backing::Mode::Off
        || graphics.object_coverage != object_materials::CoverageMode::Off || graphics.double_fence_wire {
        return Err("normal source-coverage trial cannot combine with legacy panel/fence diagnostics".into());
    }
    app.add_plugins(bevy::render::extract_component::ExtractComponentPlugin::<
        bevy::pbr::ReverseDirectionalShadowCulling,
    >::default());
    foundation_backing::register_source_material(app)?;
    object_samples::install(app);
    crowd_pairs::install(app);
    foundation_front::install(app, foundation_front);
    foundation_front_audit::install(app, foundation_front);
    mapped_ornament::register_cheap_module(app)?;
    foundation_backing::install(app, foundation_backing)?;
    Ok(())
}
