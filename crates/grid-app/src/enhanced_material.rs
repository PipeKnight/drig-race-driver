//! Structural admission of the shared source-material renderer, moved out of main.rs (FIDELITY_BACKLOG row 143).

use super::*;

/// Structural admission for the shared source-material renderer. No model,
/// route, lamp mode, diagnostic token, slot count or new option participates.
#[derive(Clone, Copy)]
pub(crate) struct EnhancedMaterialContext {
    pub(crate) reflection_calibration: bool,
    pub(crate) track: bool,
    pub(crate) drive: bool,
    pub(crate) collision: bool,
    pub(crate) headless: bool,
}

pub(crate) fn shared_source_material_scene(settings: &graphics::Settings, scene: EnhancedMaterialContext) -> bool {
    settings.enhanced()
        && settings.layered_car
        && settings.layered_track
        // These unrelated pilots still select diagnostic-specific sources/context.
        && settings.paint_environment == 0.
        && !scene.reflection_calibration
        && (scene.track || scene.drive)
        && !scene.collision
        && !scene.headless
}
