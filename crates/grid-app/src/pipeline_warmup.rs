//! Pipeline warm-up at scene start (owner 2026-11-03: the frame "blinks" at
//! the start of the Washington race; docs/PIPELINE_WARMUP.md).
//!
//! A window compiles render pipelines in the background (Bevy's default), and
//! a draw whose pipeline is still compiling is skipped (`SetItemPipeline`
//! returns `Skip`). Pipelines are made on first use, so the first fade of a
//! material (the `VISIBILITY_RANGE_DITHER` variant, F703/F708), its masked
//! prepass, a shadow proxy (F713) or a material first seen mid-race hid the
//! objects using it until the compile finished, both levels of a fading
//! object included. [`Warmup`] makes those pipelines at the start, behind a
//! black cover: every mesh is drawn without frustum culling, every hidden
//! mesh (and hidden parent) is shown and every ornament level is drawn
//! (`ornament_lod::select`) until the pipeline cache is quiet; then every
//! mesh that can fade ([`Fades`]) also gets a step-0 fade range (drawn whole,
//! but with the dither variant) and every shadow-level part a step-0 shadow proxy
//! until it is quiet again; then all of that is undone and the cover lifts
//! once the cache is quiet again. On macOS, exercise the cockpit-only
//! pipelines under the cover before restoring the selected race view. `GRID_PIPELINE_WARMUP=0` skips it.
//! While the cover is up and pipelines compile, the render thread pauses
//! [`YIELD_MS`] after each frame, which lets the background compiles run at
//! full speed (the phase lines print `ms=` since the cover went up).
//!
//! Research: `GRID_PIPELINE_TRACE=1` prints each new pipeline (label and key
//! defines), how many frames it waited and the frames that had any waiting;
//! `GRID_CAPTURE_ASYNC_PIPELINES=1` makes an offscreen capture compile in the
//! background as a window does. With the trace, each new pipeline is also
//! attributed to up to three entities that use it in the main, prepass or
//! shadow pass (`pipeline_user` lines: ornament level, car level part, shadow
//! proxy or body, tree, name; row 115).
use bevy::camera::visibility::{NoFrustumCulling, VisibilityRange, VisibilitySystems};
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use bevy::render::{render_resource::PipelineCache, Render, RenderApp, RenderSystems};
use bevy::shader::ShaderDefVal;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Frames without a new or waiting pipeline that end a phase.
const QUIET_FRAMES: u32 = 8;
/// Without a finished pipeline for this long, the ones still waiting count as
/// never finishing (a missing shader import) and no longer hold the cover.
const STALLED: Duration = Duration::from_secs(30);
/// The cover lifts after this long even if pipelines keep coming.
const LIMIT: Duration = Duration::from_secs(600);
/// A frame counts at most this much towards [`STALLED`] and [`LIMIT`]: a PC
/// that slept or a driver that blocked a frame is not a stalled cache.
const LONGEST_FRAME: Duration = Duration::from_secs(1);
/// A warm-up that still compiles after this long tells how far it is
/// ([`Warmup::compiling`]): "Loading" alone looks like a hang.
const TELL_AFTER: Duration = Duration::from_secs(5);
/// Milliseconds the render thread pauses after a covered frame while
/// pipelines compile (`GRID_WARMUP_YIELD_MS`, 0 = off). Rendering under the
/// cover slowed the background compiles about five times (item 6: the water
/// probe's 23 view pipelines took ~60 frames, ~1 s, instead of the 0.17 s
/// they took inside a blocked frame); 20 ms gave the compiles back their
/// speed (50 ms did not lift sooner).
const YIELD_MS: u64 = 20;

/// The pause after a frame: only under the cover and while a pipeline is
/// still compiling, so play and offscreen captures with synchronous
/// compilation never wait.
fn compile_yield(covered: bool, waiting: bool, ms: u64) -> Option<Duration> {
    (covered && waiting && ms > 0).then(|| Duration::from_millis(ms))
}

fn env_on(name: &str) -> bool {
    crate::dev::var(name).is_ok_and(|v| v == "1")
}

/// `GRID_CAPTURE_ASYNC_PIPELINES=1`: offscreen captures keep background compilation.
pub fn capture_async() -> bool {
    env_on("GRID_CAPTURE_ASYNC_PIPELINES")
}

/// What the pipeline cache has done since the cover went up. The warm-up is
/// bounded by progress, not by frames or time: with an empty driver cache on a
/// loaded PC 900 frames passed with half of the pipelines still compiling, and
/// the race ran without its track for 70 s (row 622).
#[derive(Default)]
struct Progress {
    total: usize,
    waiting: usize,
    finished: usize,
    /// The warm-up was still compiling after [`TELL_AFTER`].
    slow: bool,
    /// Waiting pipelines that count as never finishing.
    hopeless: usize,
    /// Frames in a row without a new or waiting pipeline.
    quiet: u32,
    /// Time since a pipeline last finished while others wait.
    idle: Duration,
    /// Time since the cover went up.
    covered: Duration,
}

impl Progress {
    /// Counts one frame that took `dt`. Returns true when it gives up on the
    /// pipelines that still wait.
    fn frame(&mut self, waiting: usize, total: usize, dt: Duration) -> bool {
        let dt = dt.min(LONGEST_FRAME);
        self.covered += dt;
        self.hopeless = self.hopeless.min(waiting);
        let finished = total.saturating_sub(waiting);
        self.idle = if finished != self.finished || waiting <= self.hopeless { Duration::ZERO } else { self.idle + dt };
        self.finished = finished;
        self.waiting = waiting;
        self.slow |= self.covered >= TELL_AFTER && waiting > self.hopeless;
        let stalled = self.idle >= STALLED;
        if stalled {
            self.hopeless = waiting;
            self.idle = Duration::ZERO;
        }
        if waiting <= self.hopeless && total == self.total {
            self.quiet += 1;
        } else {
            self.quiet = 0;
            self.total = total;
        }
        stalled
    }

    /// The limit was reached: nothing holds the cover any more.
    fn over(&self) -> bool {
        self.covered >= LIMIT
    }

    /// A phase may end, now or after `more` further quiet frames.
    fn settled(&self, more: u32) -> bool {
        self.quiet + more >= QUIET_FRAMES || self.over()
    }
}

/// Fixed steps the race start waits for the warm-up at most (over 10 minutes).
/// The warm-up bounds itself ([`LIMIT`]); this only guards a warm-up that
/// never ends. 30 s was too short: from an empty driver cache Le Mans 24 took
/// 66 s, and the countdown and the first 26 s of the race ran under the cover.
const START_HOLD_LIMIT: u32 = 40_000;

/// Window runs: the first drive tick, and with it the countdown, waits until
/// the warm-up is done, so a slow PC never compiles the warm-up's pipelines
/// after GO (F884: in a slow run the warm-up ended after GO). The ticks
/// themselves are the same, only their start moves; the countdown is no
/// longer partly behind the cover. `GRID_START_AFTER_WARMUP=0` starts at
/// once as before. Offscreen captures and headless runs never hold (F889).
#[derive(Resource, Default)]
pub struct StartHold {
    held: u32,
    released: bool,
}

impl StartHold {
    /// Installed with the warm-up, for window runs.
    pub fn install(app: &mut App) {
        if app.world().contains_resource::<Warmup>()
            && crate::dev::var("GRID_START_AFTER_WARMUP").map_or(true, |v| v != "0")
        {
            app.init_resource::<StartHold>();
        }
    }

    /// Whether this fixed step skips its drive tick: only before the first
    /// tick, while the warm-up runs, and for at most [`START_HOLD_LIMIT`]
    /// steps. Once a tick has run it never holds again (restarts included).
    pub fn hold(&mut self, first_tick: bool, ready: bool) -> bool {
        if self.released {
            return false;
        }
        if !first_tick || ready || self.held >= START_HOLD_LIMIT {
            self.released = true;
            println!(
                "drive_start_hold version=1 event=released held_steps={} reason={}",
                self.held,
                if !first_tick { "ticking" } else if ready { "warmup_done" } else { "limit" }
            );
            return false;
        }
        self.held += 1;
        true
    }

    /// Whether the race still waits for its first tick behind the cover. The
    /// original's flow keeps the Paused mix (car groups at -48 dB) while it
    /// loads the world (docs/AUDIO_RESEARCH.md §33), so the car sounds stay
    /// silent until the hold ends (`engine_sound::Listening::stopped`, backlog row 273).
    pub fn holding(&self) -> bool {
        !self.released
    }
}

/// The render world's pipeline cache as the main world sees it: waiting and
/// total pipelines after the last rendered frame; [2] is 1 while the cover is up.
#[derive(Resource, Clone, Default)]
struct Counters(Arc<[AtomicUsize; 3]>);

/// A mesh that a fade can give a [`VisibilityRange`] during play (ornament
/// levels, a car's level batches and loose parts, drivers): the Dither phase
/// makes its `VISIBILITY_RANGE_DITHER` variants. Other meshes never fade;
/// their dither variants were 90 of a Le Mans 24 start's 730 compiles, each
/// about 0.3 s of one compile thread (row 393).
#[derive(Component, Default)]
pub struct Fades;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Phase {
    /// No viewer camera or mesh yet.
    #[default]
    Scene,
    /// Everything drawn, unculled.
    Plain,
    /// Also with the fade (dither) and shadow-proxy variants.
    Dither,
    /// Normal visibility with the cockpit drawn behind the cover on Metal.
    Cockpit,
    /// Undone; the cover stays until the cache is quiet.
    Restore,
    Done,
}

/// A camera that its own system keeps inactive until the play needs it (the
/// cockpit mirror): active from the viewer's eye while everything is drawn
/// under the cover, so its view's pipeline variants (its own target format,
/// MSAA and layers) compile then and not on the first frame it is shown.
/// Its system takes it back when the warm-up restores the scene.
#[derive(Component)]
pub struct WarmWhileCovered;

/// Mesh and material pairings that only appear mid-race, registered by
/// their owners while the cover is up: glass shards of a smashed window, and
/// a car-glass pane drawn with its own StandardMaterial for the frames before
/// its pane copy is prepared (a freshly cracked window). The warm-up draws
/// one unculled specimen of each, plain and with the step-0 fade range, so
/// their main, prepass and shadow pipelines compile under the cover and not
/// on the frame the first one is shown (backlog row 284). Shared by every car
/// and track: an owner registers each pairing once, never per car.
#[derive(Resource)]
pub struct WarmSpecimens {
    pending: Vec<SpawnSpecimen>,
    spawned: Vec<Entity>,
    open: bool,
}

type SpawnSpecimen = Box<dyn FnOnce(&mut EntityCommands) + Send + Sync>;

impl Default for WarmSpecimens {
    fn default() -> Self { Self { pending: Vec::new(), spawned: Vec::new(), open: true } }
}

impl WarmSpecimens {
    /// Registers `mesh` with `material` for the warm-up.
    pub fn add(&mut self, mesh: Handle<Mesh>, material: Handle<StandardMaterial>) {
        self.add_bundle((Mesh3d(mesh), MeshMaterial3d(material)));
    }

    /// Registers a specimen made of `bundle` (a mesh, its material and the
    /// components that change its pipelines, such as render layers or
    /// `NotShadowCaster`). Returns false once the warm-up is over.
    pub fn add_bundle<B: Bundle>(&mut self, bundle: B) -> bool {
        if self.open {
            self.pending.push(Box::new(move |entity: &mut EntityCommands| {
                entity.insert(bundle);
            }));
        }
        self.open
    }

    fn stock_optic(&mut self, mesh: Mesh3d, stock: MeshMaterial3d<StandardMaterial>, lamp: bool) {
        use bevy::light::NotShadowCaster;
        if lamp {
            // Damage can expose the stock pod after the fade too. A specimen
            // queued at the end of Plain draws once without a range. On the
            // next update Dither sees Fades and adds the range to that mesh.
            self.add_bundle((mesh, stock, NotShadowCaster, Fades));
        } else {
            self.add_bundle((mesh, stock, NotShadowCaster, crate::ornament_lod::fade_range(false, 0)));
        }
    }

    /// Whether specimens are still taken.
    pub fn open(&self) -> bool { self.open }
}

/// A specimen drawn only under the cover. Systems that would dress a part
/// (the reflection overlay) leave it alone, so it draws as registered.
#[derive(Component)]
pub struct WarmSpecimen;

/// Advances the phase after this frame's ornament and shadow selection.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct AdvanceWarmup;

#[derive(Resource, Default)]
pub struct Warmup {
    phase: Phase,
    frames: u32,
    progress: Progress,
    /// Keep a static front-end panel visible and interactive over the covered world.
    show_menu: bool,
    cover: Option<Entity>,
    unculled: Vec<Entity>,
    ranged: Vec<Entity>,
    /// Entities shown for the warm-up, with the visibility their own systems
    /// last gave them (restored at the end).
    shown: HashMap<Entity, Visibility>,
    /// When the cover went up (`ms=` in the phase lines).
    started: Option<Instant>,
    /// When the last frame was counted.
    last: Option<Instant>,
    /// Time under the cover until [`LIMIT`].
    bounded: Duration,
}

impl Warmup {
    /// The cover was removed and temporary visibility/range changes restored.
    /// Update consumers observe this on the frame after PostUpdate completion.
    pub fn ready(&self) -> bool {
        self.phase == Phase::Done
    }

    /// A static panel above the cover can already take input. The garage's
    /// world-space buttons, like the rest of the scene, are still hidden.
    pub(crate) fn covers_menu(&self) -> bool {
        !self.show_menu && !self.ready()
    }

    /// Every ornament level is drawn (`ornament_lod::select`).
    pub fn showing_all(&self) -> bool {
        matches!(self.phase, Phase::Plain | Phase::Dither)
    }

    /// Every shadow-level part casts through a step-0 proxy (`ornament_lod::shadow_proxies`).
    pub fn proxies(&self) -> bool {
        self.phase == Phase::Dither
    }

    pub(crate) fn cockpit(&self) -> bool {
        self.phase == Phase::Cockpit
    }

    /// The scene is back to its own visibility and the cover still up.
    pub fn restoring(&self) -> bool {
        self.phase == Phase::Restore
    }

    /// Wall time the warm-up spent under the cover within its own bounds.
    /// Capture budgets leave it out (row 350): it ends by itself when no
    /// pipeline finishes any more, and on a loaded machine it can take minutes.
    pub fn bounded(&self) -> Duration {
        self.bounded
    }

    #[cfg(test)]
    pub(crate) fn done() -> Self {
        Self { phase: Phase::Done, ..default() }
    }

    /// A slow warm-up in its first phase.
    #[cfg(test)]
    pub(crate) fn slow(finished: usize, waiting: usize) -> Self {
        Self { phase: Phase::Plain, progress: Progress { slow: true, finished, waiting, ..default() }, ..default() }
    }

    /// Finished and requested pipelines of a warm-up that takes long, until the
    /// cover lifts; `None` for a quick start. Later phases request more.
    pub fn compiling(&self) -> Option<(usize, usize)> {
        let Progress { slow, finished, waiting, .. } = self.progress;
        (slow && !self.ready()).then_some((finished, finished + waiting))
    }

    /// Read in Update: this frame's `step` lifts the cover if the frame
    /// turns out quiet (or the limit is reached).
    pub fn finishing(&self) -> bool {
        self.phase == Phase::Restore && self.progress.settled(1)
    }
}

pub fn install(app: &mut App, show_menu: bool) {
    crate::blit_prewarm::install(app);
    let counters = Counters::default();
    let Some(render) = app.get_sub_app_mut(RenderApp) else {
        return;
    };
    render.insert_resource(counters.clone()).add_systems(Render, count.in_set(RenderSystems::Cleanup));
    let yield_ms = crate::dev::var("GRID_WARMUP_YIELD_MS").ok().and_then(|v| v.parse().ok()).unwrap_or(YIELD_MS);
    if yield_ms > 0 {
        render.add_systems(
            Render,
            (move |cache: Res<PipelineCache>, counters: Res<Counters>| {
                let covered = counters.0[2].load(Ordering::Relaxed) == 1;
                if let Some(pause) = compile_yield(covered, cache.waiting_pipelines().next().is_some(), yield_ms) {
                    std::thread::sleep(pause);
                }
            })
            .in_set(RenderSystems::Cleanup)
            .after(count),
        );
    }
    if env_on("GRID_PIPELINE_TRACE") {
        let users = Users::default();
        render.insert_resource(users.clone()).add_systems(Render, trace.in_set(RenderSystems::Cleanup));
        app.insert_resource(users).add_systems(Last, (describe_users, missed_casters, cascade_census, meshless));
    }
    if crate::dev::var("GRID_PIPELINE_WARMUP").is_ok_and(|v| v == "0") {
        return;
    }
    app.insert_resource(counters).init_resource::<WarmSpecimens>().insert_resource(Warmup { show_menu, ..default() }).add_systems(
        PostUpdate,
        (
            step.in_set(AdvanceWarmup)
                .after(crate::ornament_lod::select)
                .before(VisibilitySystems::VisibilityPropagate),
            // Before the light cascades and frusta are built for active cameras.
            cover_cameras.before(bevy::transform::TransformSystems::Propagate),
        ),
    );
}

/// Keeps the [`WarmWhileCovered`] cameras on, from the viewer's eye, while the
/// warm-up draws everything under the cover, and switches them off once when it
/// restores the scene; their own systems own them otherwise. It runs before
/// transform propagation so the light cascades and frusta (built after it for
/// active cameras) exist for them in the same frame.
#[allow(clippy::type_complexity)]
fn cover_cameras(
    warm: Res<Warmup>,
    mut was_on: Local<bool>,
    viewer: Query<&GlobalTransform, With<crate::ViewerCamera>>,
    mut spares: Query<(&mut Camera, &mut Transform), (With<WarmWhileCovered>, Without<crate::ViewerCamera>)>,
) {
    let on = warm.showing_all();
    if on {
        let eye = viewer.iter().next().map(GlobalTransform::compute_transform);
        for (mut camera, mut transform) in &mut spares {
            camera.is_active = true;
            if let Some(eye) = eye {
                *transform = eye;
            }
        }
    } else if *was_on {
        for (mut camera, _) in &mut spares {
            camera.is_active = false;
        }
    }
    *was_on = on;
}

/// Waiting and all pipelines at the end of the last render frame, for the
/// `gpu_wait` line (`frame_split.rs`).
static LAST: [AtomicUsize; 2] = [AtomicUsize::new(0), AtomicUsize::new(0)];

pub fn pipelines() -> (usize, usize) {
    (LAST[0].load(Ordering::Relaxed), LAST[1].load(Ordering::Relaxed))
}

fn count(cache: Res<PipelineCache>, counters: Res<Counters>) {
    for (i, n) in [cache.waiting_pipelines().count(), cache.pipelines().count()].into_iter().enumerate() {
        counters.0[i].store(n, Ordering::Relaxed);
        LAST[i].store(n, Ordering::Relaxed);
    }
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn step(
    mut warm: ResMut<Warmup>,
    counters: Res<Counters>,
    probes: Option<Res<crate::water_probe::Capture>>,
    cockpit: Option<Res<crate::cockpit::Cockpit>>,
    optics: Query<
        (&Mesh3d, &MeshMaterial3d<StandardMaterial>, Has<crate::car_reflection_overlay::lamp_linear_trial::Source>),
        (With<Fades>, With<crate::car_reflection_overlay::lamp_linear_trial::Draw>),
    >,
    overlays: Query<(
        &Mesh3d, &MeshMaterial3d<crate::car_reflection_overlay::Overlay>, &bevy::mesh::MeshTag, &ChildOf,
        &bevy::camera::visibility::RenderLayers,
    )>,
    cameras: Query<Entity, With<crate::ViewerCamera>>,
    meshes: Query<(Entity, Has<NoFrustumCulling>, Option<&VisibilityRange>, Has<Fades>), With<Mesh3d>>,
    mut visibility: Query<(Entity, &mut Visibility), (Without<Node>, Or<(With<Mesh3d>, With<Children>)>)>,
    specimens: Option<ResMut<WarmSpecimens>>,
    mut commands: Commands,
) {
    let warm = &mut *warm;
    if warm.phase == Phase::Done {
        return;
    }
    let mut no_specimens = WarmSpecimens::default();
    let specimens = match specimens {
        Some(s) => s.into_inner(),
        None => &mut no_specimens,
    };
    let (waiting, total) = (counters.0[0].load(Ordering::Relaxed), counters.0[1].load(Ordering::Relaxed));
    let now = Instant::now();
    let dt = warm.last.filter(|_| warm.started.is_some()).map_or(Duration::ZERO, |last| now - last);
    warm.last = Some(now);
    if warm.progress.frame(waiting, total, dt) {
        println!("pipeline_warmup event=stalled phase={:?} frame={} pipelines={total} waiting={waiting}", warm.phase, warm.frames);
    }
    let next = warm.progress.settled(0);
    let before = warm.phase;
    match warm.phase {
        Phase::Scene => {
            let Some(camera) = cameras.iter().next() else {
                return;
            };
            if meshes.is_empty() {
                return;
            }
            warm.cover = Some(
                commands
                    .spawn((
                        Node {
                            position_type: PositionType::Absolute,
                            width: Val::Percent(100.),
                            height: Val::Percent(100.),
                            ..default()
                        },
                        BackgroundColor(Color::BLACK),
                        // Race views cover the HUD; a static menu covers only its backdrop.
                        GlobalZIndex(if warm.show_menu { -1 } else { i32::MAX - 1 }),
                        Pickable::IGNORE,
                        UiTargetCamera(camera),
                    ))
                    .id(),
            );
            warm.phase = Phase::Plain;
        }
        Phase::Plain | Phase::Dither => {
            let dither = warm.phase == Phase::Dither;
            for spawn in specimens.pending.drain(..) {
                let mut entity = commands.spawn((
                    Name::new("warm-up specimen"),
                    Transform::from_scale(Vec3::splat(1e-3)),
                    NoFrustumCulling,
                    WarmSpecimen,
                ));
                spawn(&mut entity);
                let entity = entity.id();
                specimens.spawned.push(entity);
            }
            // Another system's change since the last frame is what it wants
            // after the warm-up; this system's own writes are not changes here.
            for (entity, mut shown) in &mut visibility {
                let wanted = *shown;
                match warm.shown.get_mut(&entity) {
                    Some(record) if shown.is_changed() => *record = wanted,
                    Some(_) => {}
                    None if wanted == Visibility::Hidden => {
                        warm.shown.insert(entity, wanted);
                    }
                    None => continue,
                }
                shown.set_if_neq(Visibility::Inherited);
            }
            for (entity, unculled, range, fades) in &meshes {
                if !unculled {
                    commands.entity(entity).try_insert(NoFrustumCulling);
                    warm.unculled.push(entity);
                }
                if dither && fades && range.is_none() {
                    commands.entity(entity).try_insert(crate::ornament_lod::fade_range(false, 0));
                    warm.ranged.push(entity);
                }
            }
            if next {
                if dither {
                    // A fade that began meanwhile keeps its own range.
                    let mine = crate::ornament_lod::fade_range(false, 0);
                    for entity in warm.ranged.drain(..) {
                        if meshes.get(entity).is_ok_and(|(_, _, range, _)| range == Some(&mine)) {
                            commands.entity(entity).try_remove::<VisibilityRange>();
                        }
                    }
                    for entity in warm.unculled.drain(..) {
                        commands.entity(entity).try_remove::<NoFrustumCulling>();
                    }
                    for entity in specimens.spawned.drain(..) {
                        commands.entity(entity).try_despawn();
                    }
                    for (entity, wanted) in warm.shown.drain() {
                        if let Ok((_, mut shown)) = visibility.get_mut(entity) {
                            shown.set_if_neq(wanted);
                        }
                    }
                    // Metal compiles synchronously. Showing hidden meshes does
                    // not enable the cockpit-only ownership and shadow passes.
                    // Exercise those with normal culling, then restore the real
                    // camera before captures, the countdown and the first tick.
                    warm.phase = if cfg!(target_os = "macos") && cockpit.is_some()
                        && !warm.show_menu && !warm.progress.over()
                    {
                        Phase::Cockpit
                    } else {
                        Phase::Restore
                    };
                } else {
                    // A car changing LOD can briefly draw its stock material
                    // before the optics bindings are ready. Normal Dither
                    // draws only the replacement. Exercise the fallback too
                    // without changing the real car or its shadow casters.
                    if cfg!(target_os = "macos") {
                        let mut seen = std::collections::HashSet::new();
                        for (mesh, stock, lamp) in &optics {
                            if seen.insert((mesh.id(), stock.id())) {
                                specimens.stock_optic(mesh.clone(), stock.clone(), lamp);
                            }
                        }
                    }
                    // A hidden opponent level keeps its reflection child on
                    // layer 30 even when the cover forces visibility. Draw a
                    // detached copy on the viewer layer for each pairing
                    // (every backend: row 785 found these compiling mid-race
                    // on Vulkan, Donington and Le Mans 24 by night).
                    {
                        let mut seen = std::collections::HashSet::new();
                        for (mesh, overlay, tag, parent, layers) in &overlays {
                            if crate::car_batch::hidden(Some(layers))
                                && meshes.get(parent.parent()).is_ok_and(|(_, _, _, fades)| fades)
                                && seen.insert((mesh.id(), overlay.id()))
                            {
                                specimens.add_bundle((
                                    mesh.clone(), overlay.clone(), tag.clone(),
                                    bevy::light::NotShadowCaster, bevy::light::NotShadowReceiver,
                                ));
                            }
                        }
                    }
                    warm.phase = Phase::Dither;
                }
            }
        }
        Phase::Cockpit => {
            if next {
                warm.phase = Phase::Restore;
            }
        }
        Phase::Restore => {
            // Probe cameras first exist in Update after entering Restore.
            // The global pipeline limit can already be spent at that point.
            if next && !probes.as_deref().is_some_and(crate::water_probe::Capture::collecting) {
                if let Some(cover) = warm.cover.take() {
                    commands.entity(cover).try_despawn();
                }
                specimens.open = false;
                specimens.pending.clear();
                warm.phase = Phase::Done;
            }
        }
        Phase::Done => {}
    }
    warm.frames += 1;
    if warm.phase != Phase::Done
        && !warm.progress.over()
        && let Some(started) = warm.started
    {
        warm.bounded = started.elapsed();
    }
    if warm.phase != before {
        warm.progress.quiet = 0;
        let covered = !matches!(warm.phase, Phase::Scene | Phase::Done);
        counters.0[2].store(usize::from(covered), Ordering::Relaxed);
        let started = *warm.started.get_or_insert(now);
        println!(
            "pipeline_warmup phase={:?} frame={} pipelines={total} ms={} waiting={waiting}",
            warm.phase,
            warm.frames,
            started.elapsed().as_millis()
        );
    }
}

/// New pipelines' users found in the render world, described by the main world.
#[derive(Resource, Clone, Default)]
struct Users(Arc<std::sync::Mutex<Vec<PipelineUser>>>, Arc<std::sync::Mutex<bevy::platform::collections::HashSet<Entity>>>);

/// (frame, pipeline id, pass, main-world entity).
type PipelineUser = (u64, usize, &'static str, Entity);

/// Up to three users per pass of each pipeline in `ids`.
fn find_users(
    ids: &[usize],
    main: Option<&bevy::pbr::SpecializedMaterialPipelineCache>,
    prepass: Option<&bevy::pbr::SpecializedPrepassMaterialPipelineCache>,
    shadow: Option<&bevy::pbr::SpecializedShadowMaterialPipelineCache>,
) -> Vec<(usize, &'static str, Entity)> {
    let mut found: Vec<(usize, &'static str, Entity)> = Vec::new();
    let mut add = |id: usize, pass: &'static str, entity: Entity| {
        if ids.contains(&id)
            && found.iter().filter(|f| f.0 == id && f.1 == pass).count() < 3
            && !found.contains(&(id, pass, entity))
        {
            found.push((id, pass, entity));
        }
    };
    for view in main.iter().flat_map(|c| c.values()) {
        for (entity, pipeline) in view.iter() {
            add(pipeline.id(), "main", entity.id());
        }
    }
    for view in prepass.iter().flat_map(|c| c.values()) {
        for (entity, (_, pipeline, _)) in view.iter() {
            add(pipeline.id(), "prepass", entity.id());
        }
    }
    for view in shadow.iter().flat_map(|c| c.values()) {
        for (entity, (pipeline, _)) in view.iter() {
            add(pipeline.id(), "shadow", entity.id());
        }
    }
    found
}

/// Trace, once when the warm-up reaches Dither: meshes it shows that have no
/// mesh asset, so no draw and no pipeline (docs/PIPELINE_WARMUP.md 2.6). An
/// entity that fills its mesh later should start with a mesh of the final
/// vertex layout instead.
#[allow(clippy::type_complexity)]
fn meshless(
    warm: Option<Res<Warmup>>,
    mut seen: Local<Option<Vec<Entity>>>,
    mut filled: Local<usize>,
    mut frame: Local<u64>,
    assets: Res<Assets<Mesh>>,
    meshes: Query<(
        Entity,
        &Mesh3d,
        Option<&Visibility>,
        Has<MeshMaterial3d<StandardMaterial>>,
        Has<ChildOf>,
        Has<bevy::camera::primitives::Aabb>,
    )>,
) {
    *frame += 1;
    let Some(warm) = warm else { return };
    // At Dither: every entity whose Mesh3d has no asset, grouped by a few
    // cheap facts (release builds carry no component names). `empty` counts
    // the default handle, the rest are handles still loading.
    if seen.is_none() && warm.phase == Phase::Dither {
        let mut groups: HashMap<String, usize> = HashMap::new();
        let mut list = Vec::new();
        let mut empty = 0;
        for (entity, mesh, visibility, material, parent, aabb) in meshes.iter().filter(|(_, mesh, ..)| !assets.contains(&mesh.0)) {
            list.push(entity);
            empty += usize::from(mesh.0 == Handle::default());
            let label = format!("visibility={visibility:?}/standard_material={material}/parent={parent}/aabb={aabb}");
            *groups.entry(label).or_default() += 1;
        }
        let mut groups: Vec<_> = groups.into_iter().collect();
        groups.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        println!("pipeline_warmup_meshless count={} empty_handle={empty} first={:?}", list.len(), list.first());
        for (label, n) in groups.into_iter().take(8) {
            println!("pipeline_warmup_meshless_group n={n} {label}");
        }
        *seen = Some(list);
        return;
    }
    // After the cover: any of them that gets a mesh would build its
    // pipelines mid-race (on macOS inside the frame), as the flash cards did.
    if warm.phase == Phase::Done && frame.is_multiple_of(60) {
        let Some(list) = seen.as_ref() else { return };
        let now = list.iter().filter(|&&e| meshes.get(e).is_ok_and(|(_, mesh, ..)| assets.contains(&mesh.0))).count();
        if now != *filled {
            *filled = now;
            println!("pipeline_warmup_meshless_filled frame={} n={now} of={}", *frame, list.len());
        }
    }
}

/// At the end of the warm-up: shadow-level ornament parts that never got a
/// shadow pipeline while it ran (row 115).
///
/// Only a caster can miss one. A part with `NotShadowCaster` never enters a
/// cascade list, and a part with a [`crate::source_trees::ShadowTwin`] casts
/// through the twin, which `swap_shadow_twins` puts in its place, so its own
/// entity never draws in a shadow pass. Counting both as missed gave the
/// 600 to 900 parts per track of row 283; `not_caster=` and `via_twin=` now
/// count them apart.
#[allow(clippy::type_complexity)]
fn missed_casters(
    users: Res<Users>,
    warm: Option<Res<Warmup>>,
    parts: Query<(
        Entity,
        Option<&Name>,
        &crate::ornament_lod::OrnamentLevel,
        &Visibility,
        &InheritedVisibility,
        Has<bevy::camera::primitives::Aabb>,
        Has<bevy::light::NotShadowCaster>,
        &bevy::camera::visibility::RenderLayers,
        &Mesh3d,
        Has<crate::source_trees::TwinOf>,
    )>,
    owners: Query<(&crate::source_trees::ShadowTwin, Option<&Name>, Has<bevy::light::NotShadowCaster>, Option<&bevy::camera::visibility::RenderLayers>, &InheritedVisibility)>,
    meshes: Res<Assets<Mesh>>,
    mut done: Local<u32>,
) {
    if !warm.is_some_and(|w| w.ready()) || *done > 2 {
        return;
    }
    *done += 1;
    if *done < 2 {
        return;
    }
    let cast = users.1.lock().unwrap();
    let uncast: Vec<_> = parts.iter().filter(|p| !cast.contains(&p.0)).collect();
    let via_twin = |e: Entity| owners.get(e).is_ok_and(|(t, ..)| cast.contains(&t.entity));
    let not_caster = uncast.iter().filter(|p| p.6).count();
    let twinned = uncast.iter().filter(|p| !p.6 && via_twin(p.0)).count();
    let missed: Vec<_> = uncast.into_iter().filter(|p| !p.6 && !via_twin(p.0)).collect();
    println!(
        "pipeline_missed_casters parts={} missed={} not_caster={not_caster} via_twin={twinned}",
        parts.iter().count(),
        missed.len()
    );
    // Why each one has none: its kind, and for a shadow twin its part's state.
    let owner: HashMap<Entity, _> = owners.iter().map(|(t, name, shadowless, layers, inherited)| (t.entity, (name, shadowless, layers, inherited.get()))).collect();
    let mut kinds: HashMap<String, usize> = HashMap::default();
    for (e, name, _, _, inherited, _, shadowless, layers, _, twin) in &missed {
        let prefix = name.map_or("", |n| n.as_str()).rsplit_once('/').map_or("", |(a, _)| a);
        let part = owner.get(e).map_or_else(String::new, |(n, s, l, i)| {
            format!(" part={:?} part_shadowless={s} part_layers={:?} part_inherited={i}", n.map(|n| n.as_str()).unwrap_or("").rsplit_once('/').map_or("", |(a, _)| a), l.map(|l| l.iter().collect::<Vec<_>>()))
        });
        // A part with a shadow twin casts through the twin (swap_shadow_twins).
        let own = owners.get(*e).map_or_else(|_| "none".to_string(), |(t, ..)| format!("{}", cast.contains(&t.entity)));
        let key = format!("{prefix} twin={twin} own_twin_cast={own} shadowless={shadowless} inherited={} layers={:?}{part}", inherited.get(), layers.iter().collect::<Vec<_>>());
        *kinds.entry(key).or_default() += 1;
    }
    let mut kinds: Vec<_> = kinds.into_iter().collect();
    kinds.sort_by_key(|a| std::cmp::Reverse(a.1));
    for (key, n) in kinds.iter().take(16) {
        println!("pipeline_missed_kind n={n} {key}");
    }
    for (e, name, level, vis, inherited, aabb, shadowless, layers, mesh, _) in missed.iter().take(12) {
        println!(
            "pipeline_missed entity={e} name={:?} ornament=({}, {}) visibility={vis:?} inherited={} aabb={aabb} not_shadow_caster={shadowless} layers={:?} mesh_loaded={}",
            name.map(|n| n.as_str()), level.instance, level.level, inherited.get(), layers.iter().collect::<Vec<_>>(), meshes.contains(&mesh.0)
        );
    }
}

/// Each warm-up frame: shadow-level ornament parts that are casters (visible,
/// no `NotShadowCaster`), how many the sun's cascades list, and how many have
/// had a shadow pipeline so far (row 115).
#[allow(clippy::type_complexity)]
fn cascade_census(
    users: Res<Users>,
    warm: Option<Res<Warmup>>,
    parts: Query<(Entity, &InheritedVisibility, Has<bevy::light::NotShadowCaster>, Has<NoFrustumCulling>, Option<&VisibilityRange>), (With<crate::ornament_lod::OrnamentLevel>, With<bevy::camera::visibility::RenderLayers>)>,
    lights: Query<&bevy::camera::visibility::CascadesVisibleEntities>,
) {
    let Some(warm) = warm else { return };
    if warm.ready() {
        return;
    }
    let listed: bevy::platform::collections::HashSet<Entity> = lights
        .iter()
        .flat_map(|c| c.entities.values())
        .flat_map(|cascades| cascades.iter())
        .flat_map(|v| v.entities.iter().copied())
        .collect();
    let cast = users.1.lock().unwrap();
    let (mut casters, mut in_cascades, mut piped, mut unculled, mut ranged) = (0, 0, 0, 0, 0);
    for (e, inherited, shadowless, nfc, range) in &parts {
        if !inherited.get() || shadowless {
            continue;
        }
        casters += 1;
        in_cascades += usize::from(listed.contains(&e));
        piped += usize::from(cast.contains(&e));
        unculled += usize::from(nfc);
        ranged += usize::from(range.is_some());
    }
    println!(
        "pipeline_census frame={} phase={:?} parts={} casters={casters} unculled={unculled} ranged={ranged} in_cascades={in_cascades} with_shadow_pipeline={piped} cascade_entities={}",
        warm.frames, warm.phase, parts.iter().count(), listed.len()
    );
}

#[allow(clippy::type_complexity)]
fn describe_users(
    users: Res<Users>,
    parts: Query<(
        Option<&Name>,
        Option<&crate::ornament_lod::OrnamentLevel>,
        Option<&crate::car_batch::LodPart>,
        Has<crate::car_batch::ShadowBody>,
        Has<bevy::mesh::MeshTag>,
        Has<crate::source_trees::Facing>,
        Has<bevy::light::NotShadowCaster>,
        Option<&bevy::camera::visibility::RenderLayers>,
        Option<&ChildOf>,
    )>,
    names: Query<&Name>,
) {
    let found = std::mem::take(&mut *users.0.lock().unwrap());
    for (frame, id, pass, entity) in found {
        let Ok((name, ornament, lod, body, tag, tree, shadowless, layers, parent)) = parts.get(entity) else {
            println!("pipeline_user frame={frame} id={id} pass={pass} entity={entity} gone");
            continue;
        };
        let parent = parent.and_then(|p| names.get(p.parent()).ok()).map_or(String::new(), |n| n.to_string());
        println!(
            "pipeline_user frame={frame} id={id} pass={pass} entity={entity} name={:?} parent={parent:?} ornament={:?} car_level={:?} shadow_body={body} mesh_tag={tag} tree={tree} not_shadow_caster={shadowless} layers={:?}",
            name.map(|n| n.as_str()),
            ornament.map(|o| (o.instance, o.level)),
            lod.map(|l| l.level),
            layers.map(|l| l.iter().collect::<Vec<_>>()),
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn trace(
    cache: Res<PipelineCache>,
    mut frame: Local<u64>,
    mut created: Local<usize>,
    mut since: Local<HashMap<usize, u64>>,
    users: Res<Users>,
    main: Option<Res<bevy::pbr::SpecializedMaterialPipelineCache>>,
    prepass: Option<Res<bevy::pbr::SpecializedPrepassMaterialPipelineCache>>,
    shadow: Option<Res<bevy::pbr::SpecializedShadowMaterialPipelineCache>>,
    counters: Res<Counters>,
    mut prints: Local<Prints>,
    mut covered_once: Local<bool>,
) {
    use bevy::render::render_resource::PipelineDescriptor;
    *frame += 1;
    let frame = *frame;
    if let Some(shadow) = shadow.as_deref() {
        let mut cast = users.1.lock().unwrap();
        for view in shadow.values() {
            cast.extend(view.keys().map(|e| e.id()));
        }
    }
    let fresh: Vec<usize> = (*created..cache.pipelines().count()).collect();
    if !fresh.is_empty() {
        let found = find_users(&fresh, main.as_deref(), prepass.as_deref(), shadow.as_deref());
        users.0.lock().unwrap().extend(found.into_iter().map(|(id, pass, e)| (frame, id, pass, e)));
    }
    let total = cache.pipelines().count();
    let waiting: Vec<usize> = cache.waiting_pipelines().collect();
    for (id, pipeline) in cache.pipelines().enumerate().skip(*created) {
        let (label, defs) = match &pipeline.descriptor {
            PipelineDescriptor::RenderPipelineDescriptor(d) => (
                d.label.clone().unwrap_or_default(),
                d.fragment.as_ref().map_or(&d.vertex.shader_defs, |f| &f.shader_defs).iter().map(|d| match d {
                    ShaderDefVal::Bool(n, _) => n.clone(),
                    ShaderDefVal::Int(n, v) => format!("{n}={v}"),
                    ShaderDefVal::UInt(n, v) => format!("{n}={v}"),
                }).filter(|n| env_on("GRID_PIPELINE_TRACE_ALL") || KEYS.iter().any(|k| n.contains(k))).collect::<Vec<_>>().join(","),
            ),
            PipelineDescriptor::ComputePipelineDescriptor(d) => (d.label.clone().unwrap_or_default(), String::new()),
        };
        println!("pipeline_new frame={frame} id={id} label={label:?} defs={defs}");
        since.insert(id, frame);
        if let PipelineDescriptor::RenderPipelineDescriptor(d) = &pipeline.descriptor {
            let print = *covered_once && counters.0[2].load(Ordering::Relaxed) == 0;
            let lines = fingerprint(d);
            // The whole key of every pipeline, for the pipeline count audit (row 281).
            if env_on("GRID_PIPELINE_FINGERPRINT") {
                println!("pipeline_fp id={id} {}", lines.join(" | "));
            }
            if let Some(diff) = prints.nearest(label.to_string(), lines, print) {
                println!("pipeline_new_diff id={id} {diff}");
            }
        }
    }
    *covered_once |= counters.0[2].load(Ordering::Relaxed) == 1;
    *created = total;
    since.retain(|id, start| {
        let pending = waiting.contains(id);
        if !pending {
            println!("pipeline_ready frame={frame} id={id} waited_frames={}", frame - *start);
        }
        pending
    });
    if !waiting.is_empty() {
        println!("pipeline_pending frame={frame} waiting={} total={total}", waiting.len());
    }
}

/// Every render pipeline's descriptor as a set of comparable lines, by label.
#[derive(Default)]
struct Prints(HashMap<String, Vec<Vec<String>>>);

impl Prints {
    /// Records `print`; with `report`, describes how it differs from the
    /// nearest earlier pipeline of the same label (`-` only there, `+` only
    /// here): what a pipeline built after the warm-up has that none before had.
    fn nearest(&mut self, label: String, print: Vec<String>, report: bool) -> Option<String> {
        let earlier = self.0.entry(label).or_default();
        let diff = report.then(|| {
            let best = earlier.iter().min_by_key(|e| e.iter().filter(|l| !print.contains(l)).count() + print.iter().filter(|l| !e.contains(l)).count());
            best.map_or_else(|| "nearest=none".to_string(), |best| {
                let gone = best.iter().filter(|l| !print.contains(l)).map(|l| format!("-{l}"));
                let added = print.iter().filter(|l| !best.contains(l)).map(|l| format!("+{l}"));
                gone.chain(added).collect::<Vec<_>>().join(" ")
            })
        });
        earlier.push(print);
        diff
    }
}

/// A render pipeline descriptor as lines: shader defs, vertex buffers,
/// primitive, depth, multisample, targets and bind group layouts.
fn fingerprint(d: &bevy::render::render_resource::RenderPipelineDescriptor) -> Vec<String> {
    let def = |d: &ShaderDefVal| match d {
        ShaderDefVal::Bool(n, v) => format!("{n}={v}"),
        ShaderDefVal::Int(n, v) => format!("{n}={v}"),
        ShaderDefVal::UInt(n, v) => format!("{n}={v}"),
    };
    let mut lines: Vec<String> = d.vertex.shader_defs.iter().map(|x| format!("vdef:{}", def(x))).collect();
    lines.extend(d.fragment.iter().flat_map(|f| f.shader_defs.iter().map(|x| format!("fdef:{}", def(x)))));
    lines.push(format!("vshader:{:?}", d.vertex.shader.id()));
    lines.extend(d.fragment.iter().map(|f| format!("fshader:{:?}", f.shader.id())));
    for (i, b) in d.vertex.buffers.iter().enumerate() {
        lines.push(format!("vbuf{i}:stride={}:{:?}", b.array_stride, b.attributes.iter().map(|a| (a.shader_location, a.format)).collect::<Vec<_>>()));
    }
    lines.push(format!("primitive:{:?}", d.primitive).replace(' ', ""));
    lines.push(format!("depth:{:?}", d.depth_stencil).replace(' ', ""));
    lines.push(format!("multisample:{:?}", d.multisample).replace(' ', ""));
    lines.extend(d.fragment.iter().flat_map(|f| f.targets.iter().map(|t| format!("target:{t:?}").replace(' ', ""))));
    lines.extend(d.layout.iter().enumerate().map(|(i, l)| format!("layout{i}:{}:{}", l.label, l.entries.len())));
    lines
}

const KEYS: [&str; 12] = ["DITHER", "PREPASS", "SHADOW", "MAY_DISCARD", "BLEND", "OIT", "SKINNED", "MORPH", "MULTISAMPLED", "ALPHA", "DEFERRED", "MOTION"];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn render_thread_yields_only_under_the_cover_while_pipelines_compile() {
        let pause = Duration::from_millis(YIELD_MS);
        assert_eq!(compile_yield(true, true, YIELD_MS), Some(pause));
        assert_eq!(compile_yield(true, false, YIELD_MS), None, "nothing compiling");
        assert_eq!(compile_yield(false, true, YIELD_MS), None, "cover lifted: play never waits");
        assert_eq!(compile_yield(true, true, 0), None, "GRID_WARMUP_YIELD_MS=0");
    }

    #[test]
    fn race_start_waits_for_the_warm_up_then_never_holds_again() {
        let mut hold = StartHold::default();
        assert!(hold.hold(true, false), "first tick, warm-up running: wait");
        assert!(hold.hold(true, false));
        assert!(!hold.hold(true, true), "warm-up done: start");
        assert!(!hold.hold(true, false), "released for good (a restart does not hold)");
        let mut hold = StartHold::default();
        assert!(!hold.hold(false, false), "ticks already ran: never hold");
        let mut hold = StartHold::default();
        for _ in 0..START_HOLD_LIMIT {
            assert!(hold.hold(true, false));
        }
        assert!(!hold.hold(true, false), "a warm-up that never ends starts after the limit");
        assert!(!hold.holding(), "released: the sounds follow the ticks");
        let mut hold = StartHold::default();
        assert!(hold.holding(), "before the first tick: silent");
        assert!(hold.hold(true, false));
        assert!(hold.holding(), "held behind the cover: silent");
        assert!(!hold.hold(true, true));
        assert!(!hold.holding(), "the race started");
    }

    #[test]
    fn a_static_menu_appears_above_the_warm_up_cover() {
        for (show_menu, expected_layer) in [(false, i32::MAX - 1), (true, -1)] {
            let mut app = App::new();
            app.insert_resource(Counters::default())
                .insert_resource(Warmup { show_menu, ..default() })
                .add_systems(PostUpdate, step);
            app.world_mut().spawn(crate::ViewerCamera);
            app.world_mut().spawn(Mesh3d(Handle::default()));
            app.world_mut().run_schedule(PostUpdate);
            let state = app.world().resource::<Warmup>();
            assert!(!state.ready());
            assert_eq!(state.covers_menu(), !show_menu);
            assert_eq!(app.world().get::<GlobalZIndex>(state.cover.unwrap()).unwrap().0, expected_layer);
        }
    }

    #[test]
    fn cockpit_warmup_stays_covered_and_restores_before_play() {
        for menu in [false, true] {
            let mut app = App::new();
            app.insert_resource(Counters::default())
                .init_resource::<crate::cockpit::Cockpit>()
                .insert_resource(Warmup { show_menu: menu, ..default() })
                .add_systems(PostUpdate, step);
            app.world_mut().spawn(crate::ViewerCamera);
            app.world_mut().spawn(Mesh3d(Handle::default()));
            let mut preview = false;
            let mut restored = false;
            for _ in 0..(QUIET_FRAMES * 5 + 2) {
                app.world_mut().run_schedule(PostUpdate);
                let state = app.world().resource::<Warmup>();
                if state.cockpit() {
                    assert!(state.cover.is_some() && !state.ready() && !state.showing_all());
                    assert!(!restored);
                    preview = true;
                }
                restored |= state.restoring();
            }
            assert_eq!(preview, cfg!(target_os = "macos") && !menu);
            assert!(restored && app.world().resource::<Warmup>().ready());
        }
    }

    #[test]
    fn warm_up_draws_unculled_then_dithered_then_restores_and_lifts_the_cover() {
        let mut app = App::new();
        let counters = Counters::default();
        app.insert_resource(counters.clone())
            .init_resource::<Warmup>()
            .add_systems(PostUpdate, (cover_cameras, step).chain());
        let frame = |app: &mut App| app.world_mut().run_schedule(PostUpdate);
        let phase = |app: &App| app.world().resource::<Warmup>().phase;
        let covers = |app: &mut App| app.world_mut().query::<&Node>().iter(app.world()).count();

        // Nothing to warm before the scene exists.
        frame(&mut app);
        assert_eq!(phase(&app), Phase::Scene);
        assert!(!app.world().resource::<Warmup>().ready());
        let eye = Transform::from_xyz(1., 2., 3.);
        app.world_mut().spawn((crate::ViewerCamera, GlobalTransform::from(eye)));
        let mirror = app
            .world_mut()
            .spawn((WarmWhileCovered, Camera { is_active: false, ..default() }, Transform::default()))
            .id();
        let mirror_on = |app: &App| app.world().get::<Camera>(mirror).unwrap().is_active;
        let mesh = app.world_mut().spawn((Mesh3d(Handle::default()), Fades)).id();
        let still = app.world_mut().spawn(Mesh3d(Handle::default())).id();
        frame(&mut app);
        assert_eq!(phase(&app), Phase::Plain);
        assert!(!mirror_on(&app), "the cover goes up first");
        frame(&mut app);
        assert!(mirror_on(&app), "an inactive scene camera draws under the cover");
        assert_eq!(app.world().get::<Transform>(mirror), Some(&eye), "from the viewer's eye");
        assert!(!app.world().resource::<Warmup>().ready());
        assert_eq!(covers(&mut app), 1);
        frame(&mut app);
        assert!(app.world().get::<NoFrustumCulling>(mesh).is_some());
        assert!(app.world().get::<VisibilityRange>(mesh).is_none());
        // Hidden meshes are shown meanwhile; what their systems set is kept.
        let hidden = app.world_mut().spawn((Mesh3d(Handle::default()), Visibility::Hidden)).id();
        let toggled = app.world_mut().spawn((Mesh3d(Handle::default()), Visibility::Hidden)).id();
        frame(&mut app);
        assert_eq!(app.world().get::<Visibility>(hidden), Some(&Visibility::Inherited));
        *app.world_mut().get_mut::<Visibility>(toggled).unwrap() = Visibility::Visible;
        frame(&mut app);
        assert_eq!(app.world().get::<Visibility>(toggled), Some(&Visibility::Inherited));

        // Pipelines still coming keep the phase; a quiet cache ends it.
        counters.0[1].store(5, Ordering::Relaxed);
        for _ in 0..QUIET_FRAMES {
            frame(&mut app);
        }
        assert_eq!(phase(&app), Phase::Plain);
        assert!(!app.world().resource::<Warmup>().ready());
        frame(&mut app);
        assert_eq!(phase(&app), Phase::Dither);
        assert!(!app.world().resource::<Warmup>().ready());
        // Its own system may switch it off between frames; the warm-up keeps it on.
        app.world_mut().get_mut::<Camera>(mirror).unwrap().is_active = false;
        frame(&mut app);
        assert!(mirror_on(&app));
        assert!(app.world().get::<VisibilityRange>(mesh) == Some(&crate::ornament_lod::fade_range(false, 0)));
        assert!(app.world().get::<VisibilityRange>(still).is_none(), "a mesh that never fades needs no dither variant");
        assert!(app.world().get::<NoFrustumCulling>(still).is_some());

        // A waiting pipeline also holds it.
        counters.0[0].store(1, Ordering::Relaxed);
        for _ in 0..2 * QUIET_FRAMES {
            frame(&mut app);
        }
        assert_eq!(phase(&app), Phase::Dither);
        assert!(!app.world().resource::<Warmup>().ready());
        counters.0[0].store(0, Ordering::Relaxed);
        for _ in 0..=QUIET_FRAMES {
            frame(&mut app);
        }
        assert_eq!(phase(&app), Phase::Restore);
        assert!(!app.world().resource::<Warmup>().ready());
        frame(&mut app);
        assert!(!mirror_on(&app), "handed back before the restored scene compiles");
        assert!(app.world().get::<VisibilityRange>(mesh).is_none());
        assert!(app.world().get::<NoFrustumCulling>(mesh).is_none());
        assert_eq!(app.world().get::<Visibility>(hidden), Some(&Visibility::Hidden));
        assert_eq!(app.world().get::<Visibility>(toggled), Some(&Visibility::Visible));
        assert_eq!(covers(&mut app), 1, "the cover stays until the restored scene is compiled");
        for _ in 0..=QUIET_FRAMES {
            frame(&mut app);
        }
        assert_eq!(phase(&app), Phase::Done);
        assert!(app.world().resource::<Warmup>().ready());
        assert_eq!(covers(&mut app), 0);
    }
    #[test]
    fn one_stock_lamp_draws_plain_then_dithered_under_the_cover() {
        let mut app = App::new();
        app.init_resource::<Counters>()
            .init_resource::<Warmup>()
            .init_resource::<WarmSpecimens>()
            .add_systems(PostUpdate, step);
        app.world_mut().spawn(crate::ViewerCamera);
        let real = app.world_mut().spawn(Mesh3d::default()).id();
        let mut lamp = None;
        let mut faded = false;
        for _ in 0..(QUIET_FRAMES * 4 + 2) {
            app.world_mut().run_schedule(PostUpdate);
            let mut query = app.world_mut().query_filtered::<
                (Entity, Has<VisibilityRange>, Has<bevy::light::NotShadowCaster>), With<WarmSpecimen>,
            >();
            let phase = app.world().resource::<Warmup>().phase;
            if phase == Phase::Done {
                assert!(query.iter(app.world()).next().is_none());
                break;
            }
            if phase != Phase::Dither {
                continue;
            }
            if let Ok((entity, ranged, shadowless)) = query.single(app.world()) {
                assert!(shadowless);
                if let Some(first) = lamp {
                    assert_eq!(entity, first);
                    assert!(ranged);
                    faded = true;
                } else {
                    assert!(!ranged);
                    lamp = Some(entity);
                }
            } else {
                app.world_mut().resource_mut::<WarmSpecimens>()
                    .stock_optic(Mesh3d::default(), MeshMaterial3d::default(), true);
            }
        }
        assert!(faded && app.world().resource::<Warmup>().ready());
        assert!(app.world().get::<VisibilityRange>(real).is_none());
    }

    #[test]
    fn hidden_opponent_overlays_warm_once_without_moving_the_real_parts() {
        use crate::car_reflection_overlay::Overlay;
        use bevy::camera::visibility::RenderLayers;
        use bevy::mesh::MeshTag;

        let mut app = App::new();
        app.init_resource::<Counters>()
            .init_resource::<Warmup>()
            .init_resource::<WarmSpecimens>()
            .add_systems(PostUpdate, step);
        app.world_mut().spawn(crate::ViewerCamera);
        let mut children = Vec::new();
        for tag in [8, 16] {
            let parent = app.world_mut().spawn((Mesh3d::default(), Fades)).id();
            children.push(app.world_mut().spawn((
                Mesh3d::default(), MeshMaterial3d::<Overlay>::default(), MeshTag(tag),
                ChildOf(parent), crate::car_batch::hidden_layer(),
            )).id());
        }
        let mut copies = 0;
        for _ in 0..(QUIET_FRAMES * 4 + 2) {
            app.world_mut().run_schedule(PostUpdate);
            for &child in &children {
                assert!(crate::car_batch::hidden(app.world().get::<RenderLayers>(child)));
            }
            let mut query = app.world_mut().query_filtered::<
                (Option<&RenderLayers>, Has<bevy::light::NotShadowCaster>), With<WarmSpecimen>,
            >();
            let current = query.iter(app.world()).collect::<Vec<_>>();
            assert!(current.iter().all(|(layers, shadowless)| layers.is_none() && *shadowless));
            copies = copies.max(current.len());
            if app.world().resource::<Warmup>().ready() {
                assert!(current.is_empty());
                break;
            }
        }
        assert!(app.world().resource::<Warmup>().ready());
        // One detached copy for the shared pairing, on every backend (row 785).
        assert_eq!(copies, 1);
    }

    #[test]
    fn a_slow_cache_keeps_the_cover_and_a_stuck_pipeline_holds_it_once() {
        // Row 622: 525 pipelines, one finished every other frame of 0.12 s.
        let (total, dt) = (525, Duration::from_millis(120));
        let mut p = Progress::default();
        for frame in 0..2 * total {
            assert!(!p.frame(total - frame / 2, total, dt));
            assert!(!p.settled(1), "frame {frame}: pipelines still compile");
        }
        assert!(p.covered > Duration::from_secs(120));
        for _ in 0..QUIET_FRAMES {
            p.frame(0, total, dt);
        }
        assert!(p.settled(0));

        // It says how far it is after 5 s, and only while pipelines are missing.
        let mut warm = Warmup { phase: Phase::Plain, ..default() };
        for frame in 0..100 {
            assert_eq!(warm.compiling().is_some(), Duration::from_millis(120) * frame >= TELL_AFTER, "frame {frame}");
            warm.progress.frame(300 - frame as usize, 312, dt);
        }
        assert_eq!(warm.compiling(), Some((111, 312)));
        warm.progress.frame(0, 312, dt);
        assert_eq!(warm.compiling(), Some((312, 312)), "it stays until the cover lifts");
        warm.phase = Phase::Done;
        assert_eq!(warm.compiling(), None);
        let mut warm = Warmup { phase: Phase::Plain, ..default() };
        for _ in 0..100 {
            warm.progress.frame(0, 312, dt);
        }
        assert_eq!(warm.compiling(), None, "a long start with nothing to compile looks as before");

        // Two pipelines never finish: one wait, then they no longer count.
        let mut p = Progress::default();
        let stalled = |p: &mut Progress, waiting, total| (0..1000).find(|_| p.frame(waiting, total, dt));
        assert_eq!(stalled(&mut p, 2, 30), Some(250), "30 s after the last one finished");
        for _ in 0..QUIET_FRAMES {
            assert!(!p.frame(2, 30, dt));
        }
        assert!(p.settled(0));
        // The next phase's new pipelines count again, the stuck two do not.
        p.quiet = 0;
        for waiting in (3..=12).rev() {
            assert!(!p.frame(waiting, 40, dt));
            assert_eq!(p.quiet, 0);
        }
        for _ in 0..QUIET_FRAMES {
            assert!(!p.frame(2, 40, dt));
        }
        assert!(p.settled(0));

        // A blocked frame or a sleeping PC is not a stall.
        let mut p = Progress::default();
        p.frame(5, 9, dt);
        assert!(!p.frame(5, 9, Duration::from_secs(3600)));
        assert!(!p.over());
        // Pipelines that never stop coming: the limit ends it.
        let mut p = Progress::default();
        let frames = (1..20_000).find(|&n| {
            p.frame(0, n, dt);
            p.settled(0)
        });
        assert_eq!(frames, Some(5000), "600 s");
    }

    #[test]
    fn capture_budget_leaves_out_only_the_bounded_warm_up() {
        // Row 350: a pipeline that never compiles keeps the cache busy.
        let counters = Counters::default();
        counters.0[0].store(1, Ordering::Relaxed);
        let ago = |secs| Instant::now() - Duration::from_secs(secs);
        let nearly = Progress { covered: LIMIT - Duration::from_millis(500), ..default() };
        let mut app = App::new();
        app.insert_resource(counters)
            .insert_resource(Warmup { phase: Phase::Plain, progress: nearly, started: Some(ago(5)), ..default() })
            .add_systems(PostUpdate, step);
        let frame = |app: &mut App| app.world_mut().run_schedule(PostUpdate);
        let bounded = |app: &App| app.world().resource::<Warmup>().bounded();
        frame(&mut app);
        assert!(bounded(&app) >= Duration::from_secs(5), "within its bounds the warm-up is left out");
        assert_eq!(app.world().resource::<Warmup>().phase, Phase::Plain);
        app.world_mut().resource_mut::<Warmup>().last = Some(ago(1));
        frame(&mut app);
        assert_eq!(app.world().resource::<Warmup>().phase, Phase::Dither, "the limit ends the phase");
        let capped = bounded(&app);
        app.world_mut().resource_mut::<Warmup>().started = Some(ago(60));
        frame(&mut app);
        assert_eq!(bounded(&app), capped, "past the limit the capture clock counts again");
    }

    #[test]
    fn exhausted_pipeline_budget_still_covers_probe_capture_and_bounded_timeout() {
        use crate::water_probe::{FALLBACK_FRAMES, Probes, WaterSurface};

        for complete in [true, false] {
            let mut app = App::new();
            app.init_resource::<Assets<Image>>()
                .init_resource::<Assets<Mesh>>();
            let camera = app.world_mut().spawn(crate::ViewerCamera).id();
            let cover = app.world_mut().spawn((Node::default(), UiTargetCamera(camera))).id();
            let water = app.world_mut().spawn((WaterSurface, Visibility::Visible)).id();
            app.insert_resource(Counters::default())
                .insert_resource(Warmup {
                    phase: Phase::Restore,
                    progress: Progress { covered: LIMIT, ..default() },
                    cover: Some(cover),
                    ..default()
                })
                .add_systems(PostUpdate, step);
            crate::water_probe::install(&mut app, vec![Vec3::ZERO]);

            app.update();
            assert!(app.world().resource::<Warmup>().restoring());
            assert!(app.world().get_entity(cover).is_ok());
            assert_eq!(app.world().get::<Visibility>(water), Some(&Visibility::Hidden));

            if complete {
                app.world().resource::<Probes>().set_completed_copies(1);
                app.update();
                assert!(app.world().resource::<Warmup>().restoring());
                app.world().resource::<Probes>().set_completed_copies(2);
            } else {
                for _ in 1..FALLBACK_FRAMES {
                    app.update();
                }
                assert!(app.world().resource::<Warmup>().restoring());
            }

            app.update();
            assert!(app.world().resource::<Warmup>().ready());
            assert!(app.world().get_entity(cover).is_err());
            assert_eq!(app.world().get::<Visibility>(water), Some(&Visibility::Visible));
        }
    }

    #[test]
    fn actual_offscreen_capture_waits_for_postupdate_cover_removal_but_missing_warmup_is_ready() {
        use bevy::render::view::screenshot::Screenshot;
        fn capture_app() -> App {
            let mut app = App::new();
            app.add_message::<bevy::app::AppExit>()
                .insert_resource(crate::graphics::Settings::default())
                .insert_resource(crate::Capture {
                    path: "local/UNWRITTEN-capture-warmup-regression.png".into(),
                    target: Some(Handle::default()),
                    frames: 179,
                    requested: false,
                    started: std::time::Instant::now(),
                })
                .add_systems(Update, crate::capture);
            app
        }
        // A missing resource preserves the existing no-warmup capture contract.
        let mut absent = capture_app();
        absent.update();
        assert!(absent.world().resource::<crate::Capture>().requested);
        assert_eq!(absent.world_mut().query::<&Screenshot>().iter(absent.world()).count(), 1);

        let mut app = capture_app();
        let camera = app.world_mut().spawn(crate::ViewerCamera).id();
        app.world_mut().spawn(Mesh3d(Handle::default()));
        let cover = app.world_mut().spawn((Node::default(), UiTargetCamera(camera))).id();
        app.insert_resource(Counters::default())
            .insert_resource(Warmup {
                phase: Phase::Restore,
                progress: Progress { quiet: QUIET_FRAMES - 1, ..default() },
                cover: Some(cover),
                ..default()
            })
            .add_systems(PostUpdate, step);
        // Actual capture(Update) runs before actual step(PostUpdate). This frame
        // reaches Done and flushes the cover despawn, but cannot request an image.
        app.update();
        assert!(!app.world().resource::<crate::Capture>().requested);
        assert!(app.world().resource::<Warmup>().ready());
        assert!(app.world().get_entity(cover).is_err());
        assert_eq!(app.world_mut().query::<&Screenshot>().iter(app.world()).count(), 0);
        // Only the following Update can queue Screenshot, with no cover entity.
        app.update();
        assert!(app.world().resource::<crate::Capture>().requested);
        assert!(app.world().get_entity(cover).is_err());
        assert_eq!(app.world_mut().query::<&Screenshot>().iter(app.world()).count(), 1);
        // No RenderApp/GPU/ScreenshotCaptured event: no image or file is written.
    }

    #[test]
    fn consecutive_temporal_latch_and_transport_wait_for_actual_warmup_completion() {
        use crate::temporal_audit::{
            PairCapture, PairStamp, PairWarmup, pair_transport_ready, sample_pair_warmup,
        };
        use bevy::diagnostic::{FrameCount, FrameCountPlugin};
        let mut app = App::new();
        app.add_plugins(FrameCountPlugin)
            .init_resource::<PairWarmup>()
            .add_systems(Update, sample_pair_warmup);
        let camera = app.world_mut().spawn(crate::ViewerCamera).id();
        app.world_mut().spawn(Mesh3d(Handle::default()));
        let cover = app
            .world_mut()
            .spawn((Node::default(), UiTargetCamera(camera)))
            .id();
        app.insert_resource(Counters::default())
            .insert_resource(Warmup {
                phase: Phase::Restore,
                progress: Progress { quiet: QUIET_FRAMES - 1, ..default() },
                cover: Some(cover),
                ..default()
            })
            .add_systems(PostUpdate, step);
        let pair = PairCapture::default();
        let try_stage = |app: &App, stage| {
            // FrameCount increments in Last; use the sampled Update's count.
            let source_frame = app.world().resource::<FrameCount>().0 - 1;
            let stamp = PairStamp::new(
                source_frame,
                1652,
                source_frame + 1,
                Entity::PLACEHOLDER,
                Mat4::IDENTITY,
                Mat4::IDENTITY,
                Mat4::IDENTITY,
                UVec2::new(1920, 1080),
                UVec2::new(704, 348),
                UVec2::new(512, 384),
                Some(Vec2::ZERO),
            );
            pair.select_ready(1652, stamp, stage, app.world().get_resource::<PairWarmup>())
        };
        // Done and cover despawn happen in PostUpdate; earlier admission stays false.
        app.update();
        assert!(app.world().resource::<Warmup>().ready());
        assert!(app.world().get_entity(cover).is_err());
        for stage in [1, 2, 4] {
            assert!(try_stage(&app, stage).is_err());
        }
        let previous_frame = app.world().resource::<FrameCount>().0 - 1;
        assert!(!pair_transport_ready(
            app.world().get_resource::<PairWarmup>(),
            previous_frame
        ));
        assert!(!pair_transport_ready(None, previous_frame));
        // Failed admission consumed no stage bits: all first-frame slots remain.
        app.update();
        for stage in [1, 2, 4] {
            assert_eq!(try_stage(&app, stage), Ok(Some(0)));
        }
        let ready_frame = app.world().resource::<FrameCount>().0 - 1;
        assert!(pair_transport_ready(
            app.world().get_resource::<PairWarmup>(),
            ready_frame
        ));
        assert!(!pair_transport_ready(
            app.world().get_resource::<PairWarmup>(),
            previous_frame
        ));
        // Explicit no-warmup differs from a missing extracted readiness sample.
        let mut without_warmup = App::new();
        without_warmup
            .add_plugins(FrameCountPlugin)
            .init_resource::<PairWarmup>()
            .add_systems(Update, sample_pair_warmup);
        without_warmup.update();
        let no_warmup_frame = without_warmup.world().resource::<FrameCount>().0 - 1;
        assert!(pair_transport_ready(
            without_warmup.world().get_resource::<PairWarmup>(),
            no_warmup_frame
        ));
    }

}
