//! The research switches of offscreen captures and driving diagnostics (window and transparency sorting, smoke and skid passes, phase ledgers, capacity audits), moved out of `scene_app` in main.rs (FIDELITY_BACKLOG row 143).

use super::*;

/// The research switches of captures and driving diagnostics: window
/// transitions and sorting, the smoke compositor and boundary, the ground
/// skid pass, the transparency capacity audit, the skid and window phase
/// ledgers and the smoke colour-transfer check. Most write next to the
/// capture's output.
#[allow(clippy::too_many_arguments)]
pub(crate) fn install_capture_research(
    app: &mut App,
    window_transition_script: Option<window_transitions::Script>,
    window_sort_current: bool,
    car_transparent_sort: bool,
    smoke_compositor: smoke_compositor::Mode,
    ground_skid_pass: ground_skid_pass::Mode,
    ground_skid_profile: ground_skid_pass::Profile,
    oit_capacity_target: Option<window_phase_audit::Target>,
    motion_phase_map: bool,
    motion_phase_profile: smoke_pilot::Profile,
    skid_order: skid_marks::OrderMode,
    smoke_order: tyre_smoke::SmokeOrder,
    smoke_ct: smoke_ct_neutral::Mode,
    smoke_boundary: smoke_boundary::Mode,
    smoke_policy_explicit: bool,
    native_smoke_context: Option<native_smoke::Validated>,
    window_phase_target: Option<window_phase_audit::Target>,
    drive: bool,
    headless: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    if let Some(script) = window_transition_script {
        window_transitions::install(app, script);
    }
    if window_sort_current {
        window_response::install_current_sort(app);
    }
    smoke_compositor::install(app, smoke_compositor);
    ground_skid_pass::install_profile(app, ground_skid_pass, ground_skid_profile)?;
    if let Some(target) = oit_capacity_target {
        let directory = app.world().resource::<Capture>().path.with_file_name("oit-capacity");
        oit_capacity_audit::install(app, target, &directory)?;
    }
    if car_transparent_sort {
        window_response::install_current_car_sort(app);
    }
    if motion_phase_map {
        let path = app.world().resource::<Capture>().path.clone();
        skid_phase_ledger::install(app, &path, skid_order, motion_phase_profile)?;
    }
    if smoke_ct != smoke_ct_neutral::Mode::Off {
        let path = app.world().resource::<Capture>().path.clone();
        smoke_ct_neutral::install(app, smoke_ct, Some(&path))?;
    }
    if smoke_boundary != smoke_boundary::Mode::Off {
        let path = (smoke_boundary == smoke_boundary::Mode::GroupedDirect)
            .then(|| app.world().resource::<Capture>().path.clone());
        smoke_boundary::install(app, smoke_boundary, path.as_deref(), motion_phase_profile)?;
    }
    if let Some(context) = native_smoke_context {
        smoke_boundary::install_native_diagnostic(app, context)?;
    }
    if smoke_boundary::automatic_selected(drive,!headless,ground_effect_assets::enabled(),
        smoke_order==tyre_smoke::SmokeOrder::Groups,smoke_policy_explicit) {
        smoke_boundary::install_automatic(app)?;
    } else if drive {
        println!("smoke_boundary mode=ordinary_existing explicit_policy={} ground_effects={} groups={} rendered={} automatic_not_installed=true",
            smoke_policy_explicit,ground_effect_assets::enabled(),smoke_order==tyre_smoke::SmokeOrder::Groups,!headless);
    }
    if let Some(target) = window_phase_target {
        let path = app.world().resource::<Capture>().path.clone();
        window_phase_audit::install(app, target, &path)?;
    }
    Ok(())
}
