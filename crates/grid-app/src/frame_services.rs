//! The per-frame services every scene installs (timing, asset counts, pipeline warm-up, frame split, fixed-tick log, mesh streaming, shadow culling), moved out of `scene_app` in main.rs (FIDELITY_BACKLOG row 143).

use super::*;

/// The per-frame services of every scene: timing and asset counters, the
/// pipeline warm-up (and its start hold in a window), the optional span
/// profile and GPU passes, the frame split, the fixed-tick log, mesh upload
/// and streaming and shadow culling.
pub(crate) fn install_frame_services(
    app: &mut App,
    garage_menu: Option<garage_world::HostedMenu>,
    interactive: bool,
) {
    perf_timing::install(app);
    asset_counts::install(app);
    pipeline_warmup::install(app, garage_menu == Some(garage_world::HostedMenu::RaceDay));
    if interactive {
        pipeline_warmup::StartHold::install(app);
    }
    #[cfg(feature = "profile")]
    span_profile::install(app);
    if gpu_passes::enabled() {
        gpu_passes::install(app);
    }
    frame_split::install(app);
    fixed_ticks::install(app, |world| world.get_resource::<Driving>().map(|d| d.runtime.ticks), BUILD_REVISION);
    if main_systems::enabled() {
        main_systems::install(app, BUILD_REVISION);
    }
    mesh_upload_probe::install(app);
    mesh_stream::install(app);
    shadow_cull::install(app);
}
