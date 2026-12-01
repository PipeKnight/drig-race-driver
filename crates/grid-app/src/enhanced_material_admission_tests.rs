//! Tests of the shared source-material admission (moved out of main.rs, FIDELITY_BACKLOG row 143).

use super::*;
fn settings() -> graphics::Settings {
    graphics::Settings {
        preset: graphics::Preset::Enhanced,
        layered_car: true,
        layered_track: true,
        ..default()
    }
}
fn scene() -> EnhancedMaterialContext {
    EnhancedMaterialContext { track: true, drive: true, collision: false, headless: false, reflection_calibration: false }
}
#[test]
fn actual_shared_context_is_identical_for_off_and_live_without_model_or_route_inputs() {
    let mut graphics=settings();
    let ordinary=scene();
    for mode in [lamp_signals::Mode::Off,lamp_signals::Mode::Live,
        lamp_signals::Mode::Headlights,lamp_signals::Mode::Brake,lamp_signals::Mode::Reverse]
    {
        graphics.lamp_signals=mode;
        assert!(shared_source_material_scene(&graphics,ordinary));
        assert!(shared_source_material_scene(&graphics,EnhancedMaterialContext {track:false,..ordinary}));
        assert!(shared_source_material_scene(&graphics,EnhancedMaterialContext {drive:false,..ordinary}));
    }
    // BMW/Haruna and DBR/LeMans require NO special model/route/native-smoke
    // token: there is deliberately no such input to this actual predicate.
}
#[test]
fn actual_shared_context_refuses_missing_capabilities_without_mutating_settings() {
    let graphics=settings();let ordinary=scene();
    assert!(!shared_source_material_scene(&graphics,EnhancedMaterialContext {collision:true,..ordinary}));
    assert!(!shared_source_material_scene(&graphics,EnhancedMaterialContext {headless:true,..ordinary}));
    assert!(!shared_source_material_scene(&graphics,EnhancedMaterialContext {track:false,drive:false,..ordinary}));
    let mut changed=graphics;changed.layered_car=false;
    assert!(!shared_source_material_scene(&changed,ordinary));
    changed=graphics;changed.layered_track=false;
    assert!(!shared_source_material_scene(&changed,ordinary));
    changed=graphics;changed.preset=graphics::Preset::Baseline;
    assert!(!shared_source_material_scene(&changed,ordinary));
    changed=graphics;changed.track_grade=true;
    assert!(shared_source_material_scene(&changed,ordinary));
    changed=graphics;changed.paint_environment=0.5;
    assert!(!shared_source_material_scene(&changed,ordinary));
    assert!(!shared_source_material_scene(&graphics,EnhancedMaterialContext {reflection_calibration:true,..ordinary}));
    assert_eq!(graphics.preset,graphics::Preset::Enhanced);
    assert!(graphics.layered_car&&graphics.layered_track);
}
