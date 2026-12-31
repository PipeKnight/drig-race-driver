//! Pipelines whose shader does not compile (docs/TOOLCHAIN.md "Shader checks"). The renderer writes
//! one log line for such a shader and leaves its objects out of the picture; a shader whose import
//! never loads does not even get that line. A run that takes pictures ends with an error for either
//! ([`failure`]), and every run prints a `shader_error` line for the scripts that end a run
//! themselves, so a film or a smoke test cannot pass without the objects.
//!
//! Research: `GRID_SHADER_VARIANTS=1` prints a `shader_variant` line for every shader and set of
//! defines that a pipeline asks for. `tools/shader_variants.py` collects those lines into
//! `src/shader_errors/variants.tsv`, which the compile test beside this file goes through.
use bevy::prelude::*;
use bevy::render::render_resource::{CachedPipelineState, PipelineCache, PipelineDescriptor};
use bevy::render::{Extract, ExtractSchedule, Render, RenderApp, RenderSystems};
use bevy::shader::{ShaderCacheError, ShaderDefVal};
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

#[cfg(test)]
mod tests;

/// Pipelines that failed in this process.
static FAILED: AtomicUsize = AtomicUsize::new(0);
/// Pipelines that still wait for a shader or an import, as of the last frame.
static MISSING: AtomicUsize = AtomicUsize::new(0);
static CAPTURE: AtomicBool = AtomicBool::new(false);
/// Frames without its shader or import after which a pipeline counts as missing: shader files load
/// in the background at the start.
const MISSING_FRAMES: u32 = 30;
/// Developer switches that save pictures of a window; `--render` counts as well (app_plugins.rs).
const PICTURES: [&str; 6] = [
    "GRID_WINDOW_SHOTS",
    "GRID_WINDOW_SHOT_TICKS",
    "GRID_RESULTS_SHOT",
    "GRID_RESULTS_SHOT_SCREEN",
    "GRID_FLASHBACK_CAPTURE",
    "GRID_REPLAY_CAPTURE",
];

/// This run takes pictures by itself: a shader error is its failure.
pub(crate) fn capture_run() {
    CAPTURE.store(true, Ordering::Relaxed);
}

/// Why a run that takes pictures failed, `None` for every other run.
pub(crate) fn failure() -> Option<String> {
    let (failed, missing) = (FAILED.load(Ordering::Relaxed), MISSING.load(Ordering::Relaxed));
    (CAPTURE.load(Ordering::Relaxed) && failed + missing > 0).then(|| {
        format!("shader errors: {failed} pipelines did not compile, {missing} still wait for a shader or an import; their objects are not in the pictures")
    })
}

pub(crate) struct ShaderErrorsPlugin;

impl Plugin for ShaderErrorsPlugin {
    fn build(&self, app: &mut App) {
        let Some(render) = app.get_sub_app_mut(RenderApp) else { return };
        if PICTURES.iter().any(|name| crate::dev::var_os(name).is_some()) {
            capture_run();
        }
        MISSING.store(0, Ordering::Relaxed);
        render.add_systems(Render, watch.in_set(RenderSystems::Cleanup));
        if crate::dev::var("GRID_SHADER_VARIANTS").is_ok_and(|v| v == "1") {
            render.add_systems(ExtractSchedule, print_variants);
        }
    }
}

#[derive(Debug, PartialEq)]
enum Found {
    Ready,
    Waiting,
    Missing,
    Failed,
}
fn found(state: &CachedPipelineState) -> Found {
    match state {
        CachedPipelineState::Ok(_) => Found::Ready,
        CachedPipelineState::Queued | CachedPipelineState::Creating(_) => Found::Waiting,
        CachedPipelineState::Err(ShaderCacheError::ShaderNotLoaded(_) | ShaderCacheError::ShaderImportNotYetAvailable) => Found::Missing,
        CachedPipelineState::Err(_) => Found::Failed,
    }
}

/// Follows each pipeline until it is ready or has failed; a settled cache costs one comparison.
fn watch(cache: Res<PipelineCache>, mut seen: Local<usize>, mut open: Local<Vec<(usize, u32)>>, mut before: Local<usize>) {
    let total = cache.pipelines().count();
    if total == *seen && open.is_empty() {
        return;
    }
    open.extend((*seen..total).map(|id| (id, 0)));
    *seen = total;
    let (mut failed, mut missing) = (0, 0);
    open.retain_mut(|(id, frames)| {
        let pipeline = cache.pipelines().nth(*id).expect("a listed pipeline");
        match found(&pipeline.state) {
            Found::Ready => false,
            Found::Waiting => true,
            Found::Missing => {
                *frames += 1;
                if *frames == MISSING_FRAMES {
                    report("missing", &pipeline.descriptor);
                }
                missing += usize::from(*frames >= MISSING_FRAMES);
                true
            }
            Found::Failed => {
                report("failed", &pipeline.descriptor);
                failed += 1;
                false
            }
        }
    });
    if failed > 0 {
        FAILED.fetch_add(failed, Ordering::Relaxed);
    }
    if missing != *before {
        *before = missing;
        MISSING.store(missing, Ordering::Relaxed);
    }
}

/// The line that scripts look for: the renderer's own error has terminal colours in it, and there is
/// none for a missing import.
fn report(state: &str, descriptor: &PipelineDescriptor) {
    let label = match descriptor {
        PipelineDescriptor::RenderPipelineDescriptor(d) => &d.label,
        PipelineDescriptor::ComputePipelineDescriptor(d) => &d.label,
    };
    println!("shader_error state={state} pipeline={:?}", label.as_deref().unwrap_or(""));
}

fn define(def: &ShaderDefVal) -> String {
    match def {
        ShaderDefVal::Bool(name, true) => name.clone(),
        ShaderDefVal::Bool(name, false) => format!("{name}=false"),
        ShaderDefVal::Int(name, value) => format!("{name}={value}i"),
        ShaderDefVal::UInt(name, value) => format!("{name}={value}u"),
    }
}

fn print_variants(
    cache: Res<PipelineCache>,
    shaders: Extract<Res<Assets<Shader>>>,
    mut next: Local<usize>,
    mut printed: Local<HashSet<String>>,
) {
    for pipeline in cache.pipelines().skip(*next) {
        let stages: Vec<_> = match &pipeline.descriptor {
            PipelineDescriptor::RenderPipelineDescriptor(d) => std::iter::once((&d.vertex.shader, &d.vertex.shader_defs))
                .chain(d.fragment.iter().map(|f| (&f.shader, &f.shader_defs)))
                .collect(),
            PipelineDescriptor::ComputePipelineDescriptor(d) => vec![(&d.shader, &d.shader_defs)],
        };
        // A shader that is not there yet: this pipeline again next frame.
        let Some(assets) = stages.iter().map(|(shader, _)| shaders.get(*shader)).collect::<Option<Vec<_>>>() else {
            return;
        };
        *next += 1;
        for ((_, defs), shader) in stages.iter().zip(assets) {
            // The shader's own defines (the night receivers', the track surface's) apply as well.
            let mut defs: Vec<String> = defs.iter().chain(&shader.shader_defs).map(define).collect();
            defs.sort();
            defs.dedup();
            let line = format!("shader_variant path={} defs={}", shader.path, defs.join(" "));
            if printed.insert(line.clone()) {
                println!("{line}");
            }
        }
    }
}
