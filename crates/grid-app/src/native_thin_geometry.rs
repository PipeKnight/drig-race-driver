//! Draw thin opaque source geometry at current coverage outside DLAA and DLSS history.

#[path = "native_thin_bins.rs"]
mod bins;
#[path = "native_thin_render.rs"]
mod draw;
#[path = "native_thin_optical.rs"]
mod optical;
#[path = "native_thin_view.rs"]
mod view;

use std::{collections::HashMap, sync::Mutex};

use bevy::{
    anti_alias::dlss::Dlss,
    asset::AssetId,
    camera::MainPassResolutionOverride,
    core_pipeline::{
        Core3dSystems,
        core_3d::{AlphaMask3d, Opaque3d},
        prepass::{Opaque3dPrepass, ViewPrepassTextures},
        schedule::Core3d,
    },
    diagnostic::FrameCount,
    material::OpaqueRendererMethod,
    pbr::{
        MeshViewBindGroup, PreprocessPipelines, RenderMaterialInstances, RenderMeshInstances,
        early_gpu_preprocess, unpack_bins,
    },
    prelude::*,
    render::{
        Render, RenderApp, RenderSystems,
        batching::{NoAutomaticBatching, gpu_preprocessing::GpuPreprocessingMode},
        camera::TemporalJitter,
        diagnostic::RecordDiagnostics,
        extract_component::{ExtractComponent, ExtractComponentPlugin},
        render_phase::{BinnedRenderPhase, ViewBinnedRenderPhases},
        render_resource::*,
        renderer::{RenderContext, RenderDevice, ViewQuery},
        sync_world::MainEntity,
        view::{ExtractedView, RetainedViewEntity, ViewDepthTexture, ViewTarget},
    },
};

use crate::{native_dlaa, track_surface::SourcePart};
use bins::{Held, NativeHeld, Owner, Plan, Prepared, Stamp};
use view::{Enrollment, OpaqueCompanionGraph};

/// Whether every item of `part` appears in `whole`, in the same order.
pub(crate) fn in_order<T: PartialEq>(
    part: impl IntoIterator<Item = T>,
    whole: impl IntoIterator<Item = T>,
) -> bool {
    let mut whole = whole.into_iter();
    part.into_iter().all(|item| whole.any(|other| other == item))
}

#[derive(Component, Clone, Copy, ExtractComponent)]
struct Candidate {
    mesh: AssetId<Mesh>,
    material: AssetId<StandardMaterial>,
}

#[derive(Resource)]
pub(crate) struct Enabled;

struct Frame {
    stamp: Stamp,
    main: Entity,
    companion: Entity,
    companion_key: RetainedViewEntity,
    extent: UVec2,
    owners: std::collections::HashSet<MainEntity>,
    plan: Option<Plan<Opaque3d>>,
    complete: bool,
    native: Option<Prepared>,
    coverage: optical::Layers,
}

struct ScratchDraw {
    key: RetainedViewEntity,
    held: Held<Opaque3d>,
    coverage: BinnedRenderPhase<Opaque3d>,
}

struct NativeDraw {
    held: NativeHeld,
    frame: u32,
    view: Entity,
    coverage: optical::Layers,
}

#[derive(Default)]
struct State {
    frame: Option<Frame>,
    scratch: Option<ScratchDraw>,
    native: Option<NativeDraw>,
    history: Option<(RetainedViewEntity, bool)>,
}

#[derive(Resource, Default)]
struct Journal(Mutex<State>);

pub(super) fn install(app: &mut App) {
    if !optical::install(app) {
        return;
    }
    app.insert_resource(Enabled);
    crate::smoke_reduced::thin_coverage::install(app);
    view::install(app);
    app.add_plugins(ExtractComponentPlugin::<Candidate>::default())
        .add_systems(Update, nominate);
    let render = app.sub_app_mut(RenderApp);
    render
        .init_resource::<Journal>()
        .add_schedule(Schedule::new(OpaqueCompanionGraph))
        .add_systems(Render, prepare.after(RenderSystems::PrepareBindGroups))
        .add_systems(
            Render,
            prepare_reduced
                .after(prepare)
                .after(crate::smoke_boundary::OpticalSmokePrepared)
                .before(RenderSystems::Render),
        )
        .add_systems(
            OpaqueCompanionGraph,
            (
                unpack_bins.run_if(resource_exists::<PreprocessPipelines>),
                early_gpu_preprocess.run_if(resource_exists::<PreprocessPipelines>),
                open_scratch,
                draw_scratch,
                close_scratch,
            )
                .chain(),
        )
        .add_systems(
            Core3d,
            (
                open_native.before(Core3dSystems::Prepass),
                restore_native
                    .after(Core3dSystems::MainPass)
                    .before(Core3dSystems::EarlyPostProcess),
                compose
                    .after(Core3dSystems::EarlyPostProcess)
                    .after(crate::native_dlaa::BackgroundComposed)
                    .before(Core3dSystems::PostProcess),
            ),
        );
}

fn prepare_reduced(world: &mut World) {
    let request = {
        let state = world.resource::<Journal>().0.lock().unwrap();
        state
            .frame
            .as_ref()
            .map(|frame| (frame.stamp, frame.companion, frame.extent))
    };
    if let Some((stamp, companion, extent)) = request {
        crate::smoke_reduced::thin_coverage::prepare(
            world,
            stamp.frame,
            stamp.view,
            companion,
            extent,
        );
    }
}

fn nominate(
    mut commands: Commands,
    native_camera: Query<(), With<Dlss>>,
    parts: Query<
        (
            Entity,
            &SourcePart,
            &Mesh3d,
            &MeshMaterial3d<StandardMaterial>,
        ),
        Added<SourcePart>,
    >,
    materials: Res<Assets<StandardMaterial>>,
) {
    if native_camera.is_empty() {
        return;
    }
    for (entity, role, mesh, handle) in &parts {
        if crate::part_model(&role.0).is_none() || !role.0.ends_with("/Aerials") {
            continue;
        }
        let Some(material) = materials.get(handle.id()) else {
            continue;
        };
        if material.alpha_mode == AlphaMode::Opaque
            && material.opaque_render_method != OpaqueRendererMethod::Deferred
            && material.diffuse_transmission == 0.0
            && material.specular_transmission == 0.0
            && material.depth_bias == 0.0
        {
            commands.entity(entity).insert((
                Candidate {
                    mesh: mesh.id(),
                    material: handle.id(),
                },
                NoAutomaticBatching,
            ));
        }
    }
}

type Views<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static ExtractedView,
        &'static ViewTarget,
        &'static ViewDepthTexture,
        Option<&'static Enrollment>,
        Has<TemporalJitter>,
    ),
>;

fn attachments(target: &ViewTarget, depth: &ViewDepthTexture, size: UVec2, samples: u32) -> bool {
    let extent = Extent3d {
        width: size.x,
        height: size.y,
        depth_or_array_layers: 1,
    };
    let output = target.main_texture();
    depth.texture.size() == extent
        && depth.texture.sample_count() == samples
        && depth.texture.format() == TextureFormat::Depth32Float
        && output.size() == extent
        && output.sample_count() == 1
        && output.format() == TextureFormat::Rgba16Float
        && output
            .usage()
            .contains(TextureUsages::TEXTURE_BINDING | TextureUsages::RENDER_ATTACHMENT)
        && if samples == 4 {
            target.sampled_main_texture().is_some_and(|texture| {
                texture.size() == extent
                    && texture.sample_count() == 4
                    && texture.format() == TextureFormat::Rgba16Float
            })
        } else {
            target.sampled_main_texture().is_none()
        }
}

#[allow(clippy::too_many_arguments)]
fn prepare(
    frame: Res<FrameCount>,
    journal: Res<Journal>,
    views: Views,
    native: Query<
        (
            Entity,
            &Dlss,
            &MainPassResolutionOverride,
            &ViewPrepassTextures,
        ),
        With<Dlss>,
    >,
    candidates: Query<(&MainEntity, &Candidate)>,
    meshes: Res<RenderMeshInstances>,
    materials: Res<RenderMaterialInstances>,
    cache: Res<PipelineCache>,
    optical: Res<optical::Pipelines>,
    device: Res<RenderDevice>,
    opaque: Res<ViewBinnedRenderPhases<Opaque3d>>,
    prepass: Res<ViewBinnedRenderPhases<Opaque3dPrepass>>,
) {
    let mut state = journal.0.lock().unwrap();
    state.frame = None;
    if state.scratch.is_some() || state.native.is_some() {
        return;
    }
    let prepared = (|| {
        let (main_entity, dlss, resolution, inputs) = native.single().ok()?;
        let (_, main, main_target, main_depth, _, _) = views.get(main_entity).ok()?;
        let size = UVec2::new(main.viewport.z, main.viewport.w);
        // The prepass uses the active input rect. Scratch and composition
        // both use the physical output, including when DLSS scales that rect.
        let mode = native_dlaa::from_ngx(dlss.perf_quality_mode)?;
        if !native_dlaa::valid_extents(mode, resolution.0, size)
            || inputs.depth.is_none()
            || inputs.motion_vectors.is_none()
            || !attachments(main_target, main_depth, size, 1)
        {
            return None;
        }

        let (companion, coverage, coverage_target, coverage_depth, _, coverage_jitter) =
            views.iter().find(|row| {
                row.4.is_some_and(|enrollment| {
                    enrollment.owner == main.retained_view_entity.main_entity.id()
                })
            })?;
        let extent = draw::check_views(main, coverage).ok()?;
        if coverage_jitter || !attachments(coverage_target, coverage_depth, size, 4) {
            return None;
        }

        let main_phase = opaque.get(&main.retained_view_entity)?;
        let sources: HashMap<_, _> = candidates
            .iter()
            .map(|(entity, value)| (*entity, value))
            .collect();
        let selected: Vec<_> = main_phase
            .unbatchable_meshes
            .values()
            .flat_map(|bin| bin.entities.keys())
            .filter_map(|entity| {
                sources.get(entity).map(|id| Owner {
                    entity: *entity,
                    mesh: id.mesh,
                    material: id.material.untyped(),
                })
            })
            .collect();
        if selected.is_empty() {
            return None;
        }
        let stamp = Stamp {
            view: main.retained_view_entity,
            frame: frame.0,
            segment: 0,
            tick: 0,
        };
        let native = Prepared::collect(
            stamp,
            &opaque,
            &prepass,
            &selected,
            (&meshes, &materials, &cache),
        )
        .ok()?;
        let by_entity: HashMap<_, _> = selected.iter().map(|owner| (owner.entity, owner)).collect();
        let owners = by_entity.keys().copied().collect();
        let companion_key = coverage.retained_view_entity;
        let phase = opaque.get(&companion_key)?;
        let selected = bins::collect_bins(phase, &by_entity, |batch, bin, owner| {
            bin.asset_id == owner.mesh.untyped()
                && cache.get_render_pipeline(batch.pipeline).is_some()
        })
        .ok()?;
        let plan = Plan::inspect(phase, selected, &owners).ok()?;
        let coverage = optical.layers(extent, &device, &cache)?;
        Some(Frame {
            stamp,
            main: main_entity,
            companion,
            companion_key,
            extent,
            owners,
            plan: Some(plan),
            complete: false,
            native: Some(native),
            coverage,
        })
    })();
    state.frame = prepared;
}

fn open_scratch(
    view: ViewQuery<&ExtractedView, With<Enrollment>>,
    frame: Res<FrameCount>,
    journal: Res<Journal>,
    mut phases: ResMut<ViewBinnedRenderPhases<Opaque3d>>,
) {
    let mut state = journal.0.lock().unwrap();
    if state.scratch.is_some() {
        return;
    }
    let Some(current) = state.frame.as_mut() else {
        return;
    };
    let entity = view.entity();
    let key = view.into_inner().retained_view_entity;
    if current.stamp.frame != frame.0 || current.companion != entity || current.companion_key != key
    {
        return;
    }
    let (Some(phase), Some(plan)) = (phases.get_mut(&key), current.plan.take()) else {
        return;
    };
    if plan.verify(phase, &current.owners).is_err() {
        return;
    }
    let mut empty = ViewBinnedRenderPhases::<Opaque3d>::default();
    empty.prepare_for_new_frame(key, GpuPreprocessingMode::PreprocessingOnly);
    let mut coverage = empty.remove(&key).expect("new scratch phase");
    let mut held = plan.detach(phase);
    held.lend_to(&mut coverage);
    state.scratch = Some(ScratchDraw {
        key,
        held,
        coverage,
    });
}

fn draw_scratch(
    world: &World,
    view: ViewQuery<(&ViewTarget, &ViewDepthTexture), With<Enrollment>>,
    journal: Res<Journal>,
    opaque: Res<ViewBinnedRenderPhases<Opaque3d>>,
    masks: Res<ViewBinnedRenderPhases<AlphaMask3d>>,
    optical: Res<optical::Pipelines>,
    mut context: RenderContext,
) {
    let entity = view.entity();
    let (target, depth) = view.into_inner();
    let mut state = journal.0.lock().unwrap();
    let State {
        frame: Some(frame),
        scratch: Some(active),
        ..
    } = &mut *state
    else {
        return;
    };
    if frame.companion != entity
        || frame.companion_key != active.key
        || world.get::<MeshViewBindGroup>(entity).is_none()
    {
        return;
    }
    let (Some(opaque), Some(masks)) = (opaque.get(&active.key), masks.get(&active.key)) else {
        return;
    };
    let clear = optical::transmission_clear(world, active.key, frame.stamp.view, &optical);
    if !clear {
        // Keep the old recording cost available for same-executable comparisons.
        // Either way close_scratch returns the bins, and an incomplete frame
        // leaves all geometry in the native draw.
        static SKIP: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        if *SKIP.get_or_init(|| {
            let skip = crate::dev::var("GRID_NATIVE_THIN_PREFLIGHT").as_deref() != Ok("0");
            println!("native_thin_transmission skip_scratch={skip}");
            skip
        }) {
            return;
        }
    }
    // GPU spans for `GRID_GPU_PASSES=1` (`gpu_passes`), named for the
    // companion so they are not summed into the main camera's passes (row 553).
    let diagnostics = context.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();
    let scene_depth_ready = {
        let mut pass = context.begin_tracked_render_pass(RenderPassDescriptor {
            label: Some("opaque scene depth for thin geometry"),
            color_attachments: &[Some(target.get_color_attachment())],
            depth_stencil_attachment: Some(depth.get_attachment(StoreOp::Store)),
            ..default()
        });
        let span = diagnostics.pass_span(&mut pass, "thin_companion_occluders");
        let ready = opaque.render(&mut pass, world, entity).is_ok()
            && masks.render(&mut pass, world, entity).is_ok();
        span.end(&mut pass);
        ready
    };
    if !scene_depth_ready {
        return;
    }
    let span = diagnostics.time_span(context.command_encoder(), "thin_companion_coverage");
    let covered = draw::draw_sample_coverage(
        world,
        entity,
        &active.coverage,
        depth,
        frame.coverage.mask(),
        &mut context,
    )
    .is_ok();
    span.end(context.command_encoder());
    frame.complete = covered && clear && {
        let span = diagnostics.time_span(context.command_encoder(), "thin_companion_optical");
        let shaded = optical::shade(
            world,
            entity,
            active.key,
            frame.stamp.view,
            &frame.coverage,
            depth,
            &optical,
            &mut context,
        );
        span.end(context.command_encoder());
        shaded
    };
}

fn close_scratch(journal: Res<Journal>, mut phases: ResMut<ViewBinnedRenderPhases<Opaque3d>>) {
    let mut state = journal.0.lock().unwrap();
    let Some(mut scratch) = state.scratch.take() else {
        return;
    };
    scratch
        .held
        .take_back(&mut scratch.coverage)
        .expect("only the scratch draw borrows its bins");
    let phase = phases
        .get_mut(&scratch.key)
        .expect("scratch view is active until its passes finish");
    scratch.held.restore(phase);
}

fn open_native(
    view: ViewQuery<(&ExtractedView, &mut Dlss), With<Dlss>>,
    frame: Res<FrameCount>,
    journal: Res<Journal>,
    mut opaque: ResMut<ViewBinnedRenderPhases<Opaque3d>>,
    mut prepass: ResMut<ViewBinnedRenderPhases<Opaque3dPrepass>>,
) {
    let entity = view.entity();
    let (view, mut dlss) = view.into_inner();
    let mut state = journal.0.lock().unwrap();
    let selection = state.frame.as_mut().filter(|current| {
        current.stamp.frame == frame.0 && current.main == entity && current.complete
    });
    state.native = selection.and_then(|selected| {
        let held = selected
            .native
            .take()?
            .commit(selected.stamp, &mut opaque, &mut prepass)
            .ok()?;
        Some(NativeDraw {
            held,
            frame: frame.0,
            view: entity,
            coverage: selected.coverage.clone(),
        })
    });
    let active = state.native.is_some();
    let history = (view.retained_view_entity, active);
    if state.history.is_some_and(|previous| previous != history) {
        dlss.reset = true;
    }
    state.history = Some(history);
}

fn restore_native(
    journal: Res<Journal>,
    mut opaque: ResMut<ViewBinnedRenderPhases<Opaque3d>>,
    mut prepass: ResMut<ViewBinnedRenderPhases<Opaque3dPrepass>>,
) {
    let mut state = journal.0.lock().unwrap();
    if let Some(active) = &mut state.native {
        active
            .held
            .restore_remaining(&mut opaque, &mut prepass)
            .expect("main phase bins remain owned until the main draw finishes");
    }
}

fn compose(
    view: ViewQuery<&ViewTarget, With<Dlss>>,
    frame: Res<FrameCount>,
    journal: Res<Journal>,
    cache: Res<PipelineCache>,
    optical: Res<optical::Pipelines>,
    mut context: RenderContext,
) {
    let entity = view.entity();
    let target = view.into_inner();
    let mut state = journal.0.lock().unwrap();
    let Some(active) = state.native.take() else {
        return;
    };
    if active.frame != frame.0 || active.view != entity || !active.held.complete() {
        return;
    }
    let composed = optical::compose(target, &active.coverage, &optical, &cache, &mut context);
    if composed && crate::dev::var("GRID_NATIVE_THIN_TRACE").as_deref() == Ok("1") {
        println!("native_thin_coverage composed=true frame={}", frame.0);
    }
}
