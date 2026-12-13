//! Frame capture moved out of main.rs (FIDELITY_BACKLOG row 143): the `Capture` resource and the capture system with its probe and audit sweeps.

use super::*;

#[derive(Resource)]
pub(crate) struct Capture {
    pub(crate) path: PathBuf,
    pub(crate) target: Option<Handle<Image>>,
    pub(crate) frames: u32,
    pub(crate) requested: bool,
    pub(crate) started: Instant,
}

/// The crowd and graphics-audit camera sweeps that hold the capture open.
pub(crate) type Sweeps<'w> = (Option<Res<'w, crowd_preview::Sweep>>, Option<Res<'w, graphics_audit::Sweep>>);

// Separate ECS borrows for the bounded offscreen capture system.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(crate) fn capture(
    mut commands: Commands,
    mut capture: ResMut<Capture>,
    mut exit: MessageWriter<AppExit>,
    driving: Option<Res<Driving>>,
    benchmark: Option<Res<graphics_benchmark::Benchmark>>,
    (probe, warmup, ornament): (
        Option<Res<scene_probe::Cube>>, Option<Res<pipeline_warmup::Warmup>>,
        Option<Res<ornament_phase_witness::Witness>>,
    ),
    graphics: Res<graphics::Settings>,
    (motion, (crowd_sweep, audit_sweep)): (Option<Res<motion_capture::Motion>>, Sweeps<'_>),
    motion_phase: Option<Res<skid_phase_ledger::Audit>>,
    smoke_ct: Option<Res<smoke_ct_neutral::Audit>>,
    (smoke_boundary, smoke_boundary_live): (Option<Res<smoke_boundary::Audit>>, Option<Res<smoke_boundary::LiveState>>),
    temporal: Option<Res<temporal_audit::Audit>>,
    oit_capacity: Option<Res<oit_capacity_audit::Audit>>,
    #[cfg(feature = "dlaa")] native: Option<Res<native_dlaa::State>>,
    #[cfg(feature = "dlaa")] colour: Option<Res<temporal_colour::Audit>>,
    replay: Option<Res<replay::Replay>>,
) {
    capture.frames += 1;
    if ornament.as_ref().is_some_and(|audit| audit.failed()) {
        exit.write(AppExit::error());
        return;
    }
    if crowd_sweep.as_ref().is_some_and(|s| s.failed()) { exit.write(AppExit::error()); return; }
    if audit_sweep.as_ref().is_some_and(|s| s.failed()) { exit.write(AppExit::error()); return; }
    if smoke_boundary.as_ref().is_some_and(|audit| audit.failed())
        || smoke_boundary_live.as_ref().is_some_and(|state| state.failed()) {
        exit.write(AppExit::error()); return;
    }
    // Diagnostics replay_capture: the replay plays first.
    if replay.is_some_and(|r| r.capture_pending()) {
        return;
    }
    // Scripted drives tick in real time; allow their length plus headroom.
    let limit = driving
        .as_ref()
        .and_then(|d| d.scripted_ticks)
        .map_or(120., |t| {
            (t as f64 * f64::from(grid_tools::source_vehicle::DELTA) * 1.5 + 30.).max(120.)
        });
    let limit = if graphics.reflection_mode == 3 {
        limit.max(300.)
    } else {
        limit
    };
    let limit = graphics.capture_timeout_seconds.map_or(limit, |extra| limit.max(extra));
    let limit = audit_sweep.as_ref().map_or(limit, |s| limit + s.budget_seconds());
    if capture.frames == 1
        && (graphics.reflection_mode != 3 || probe.as_ref().is_some_and(|p| p.ready()))
    {
        println!("render_capture_budget seconds={limit} explicit_extension={:?} scope=offscreen-only", graphics.capture_timeout_seconds);
    }
    // The covered pipeline warm-up is bounded by its own frame cap, not by
    // this clock (row 350); a hang that stops frames meets the caller's deadline.
    let warm = warmup.as_ref().map_or(Duration::ZERO, |warm| warm.bounded());
    if capture.started.elapsed().saturating_sub(warm) > Duration::from_secs_f64(limit) {
        error!("render capture timed out (pipeline warm-up {:.1} s left out of the budget)", warm.as_secs_f64());
        exit.write(AppExit::error());
        return;
    }
    #[cfg(feature = "dlaa")]
    if native.as_ref().is_some_and(|state| state.failed()) {
        exit.write(AppExit::error());
        return;
    }
    #[cfg(feature = "dlaa")]
    if native.as_ref().is_some_and(|state| !state.ready()) {
        return;
    }
    #[cfg(feature = "dlaa")]
    if colour.as_ref().is_some_and(|audit| audit.failed()) { exit.write(AppExit::error()); return; }
    #[cfg(feature = "dlaa")]
    let colour_ready = colour.as_ref().is_none_or(|audit| audit.ready());
    #[cfg(not(feature = "dlaa"))]
    let colour_ready = true;
    if smoke_ct.as_ref().is_some_and(|audit| audit.failed()) {
        exit.write(AppExit::error()); return;
    }
    if oit_capacity.as_ref().is_some_and(|audit| audit.failed()) {
        exit.write(AppExit::error()); return;
    }
    if temporal.as_ref().is_some_and(|audit| audit.failed()) {
        exit.write(AppExit::error());
        return;
    }
    if graphics.reflection_mode == 3 && probe.as_ref().is_none_or(|p| !p.ready()) {
        // Keep the normal warm-up after activation as well, so TAA/shadows do
        // not retain the pre-probe state in the comparison image.
        capture.frames = 0;
        return;
    }
    if let Some(driving) = &driving {
        if driving.failure.is_some() {
            exit.write(AppExit::error());
            return;
        }
        // A finished race freezes before the scripted tick count.
        if benchmark.is_none()
            && driving
                .scripted_ticks
                .is_some_and(|n| driving.runtime.ticks < n)
            && !driving
                .opponents
                .as_ref()
                .is_some_and(|o| o.standings.over())
        {
            return;
        }
    }
    if benchmark.as_ref().is_some_and(|b| !b.finished) {
        return;
    }
    if capture.frames >= 180 && !capture.requested && motion.as_ref().is_none_or(|m| m.finished())
        && warmup.as_ref().is_none_or(|warm| warm.ready())
        && ornament.as_ref().is_none_or(|audit| audit.ready())
        && crowd_sweep.as_ref().is_none_or(|s| s.finished())
        && audit_sweep.as_ref().is_none_or(|s| s.finished())
        && temporal.as_ref().is_none_or(|audit| audit.ready()) && colour_ready
        && oit_capacity.as_ref().is_none_or(|audit| audit.ready())
        && motion_phase.as_ref().is_none_or(|audit| audit.ready())
        && smoke_ct.as_ref().is_none_or(|audit| audit.ready())
        && smoke_boundary.as_ref().is_none_or(|audit| audit.ready())
    {
        capture.requested = true;
        let path = capture.path.clone();
        commands
            .spawn(Screenshot::image(capture.target.as_ref().unwrap().clone()))
            .observe(
                move |event: On<ScreenshotCaptured>, mut exit: MessageWriter<AppExit>| {
                    let result = event
                        .image
                        .clone()
                        .try_into_dynamic()
                        .map_err(|e| format!("{e:?}"))
                        .and_then(|image| image.to_rgb8().save(&path).map_err(|e| e.to_string()));
                    match result {
                        Ok(()) => {
                            println!("saved {}", path.display());
                            println!("{}", texture_upload::summary());
                            exit.write(AppExit::Success);
                        }
                        Err(e) => {
                            error!("capture: {e}");
                            exit.write(AppExit::error());
                        }
                    }
                },
            );
    }
}
