//! Advance prepared route cloth on the scene clock before mesh extraction.

mod playback;

use crate::{
    Driving, ViewerCamera,
    route_cloth_cache::Prepared,
    route_cloth_motion::{Clock, Particles, Scratch, View, wind}, wind_history::{self, Motion},
};
use bevy::prelude::*;
use grid_tools::route::Route;
use std::{
    error::Error,
    path::Path,
    sync::{Arc, Mutex},
};
use wind::wake::{Body, Grid, Wakes};

/// The active scene field is shared with hand-held cloth even on routes
/// without stationary flag actors.
#[derive(Resource)]
pub(crate) struct ActiveWind {
    field: Arc<wind::Field>,
    wakes: Option<Wakes>,
    last: Option<(u64, u64)>,
    /// The tick a saved replay has brought the wakes to.
    replayed: Option<f64>,
    fixed_delta: Option<f64>,
}

impl ActiveWind {
    fn local(&self, point: Vec3, elapsed: f64, previous: bool) -> Vec3 {
        self.wakes.as_ref().map_or(Vec3::ZERO, |wakes| {
            wakes.velocity(point, previous, || self.field.vortex(point, elapsed))
        })
    }

    pub(crate) fn foliage(&self, point: Vec3, elapsed: f64) -> Vec3 {
        self.field.foliage(point, elapsed) + self.local(point, elapsed, false)
    }

    /// Rigid-body drag uses the previous completed wake. The directed
    /// ambient and the local wake have different gains; vortex stays full.
    pub(crate) fn rigid(&self, point: Vec3, elapsed: f64) -> Vec3 {
        const GAIN: f32 = 0.3;
        self.field.velocity(point, elapsed, GAIN) + GAIN.sqrt() * self.local(point, elapsed, true)
    }

    pub(crate) fn cloth(&self, point: Vec3, elapsed: f64) -> Vec3 {
        self.field.sample(point, elapsed) + self.local(point, elapsed, true)
    }

    /// The wakes behind the cars a saved replay shows.
    fn follow(&mut self, replay: &crate::replay::Replay, bodies: &mut Vec<Body>) {
        let Some(tick) = wind_history::playing(Some(replay)) else { return };
        let Some(shown) = replay.session.as_ref().and_then(|s| s.shown.as_ref()) else { return };
        let before = self.replayed.replace(tick);
        let Some(wakes) = &mut self.wakes else { return };
        let dt = before.map_or(-1., |before| (tick - before) * f64::from(grid_tools::source_vehicle::DELTA));
        if dt == 0. {
            return;
        }
        // No trail across a jump either way.
        if !(0. ..0.5).contains(&dt) {
            return wakes.clear();
        }
        bodies.clear();
        bodies.extend(
            shown.cars.iter().map(|car| Body { position: car.drawn_pose().w_axis.truncate(), velocity: car.velocity }),
        );
        wakes.advance(bodies, dt as f32);
    }
}

pub(crate) fn update_wakes(
    mut wind: ResMut<ActiveWind>,
    driving: Option<Res<Driving>>,
    replay: Option<Res<crate::replay::Replay>>,
    time: Res<Time>,
    mut bodies: Local<Vec<Body>>,
) {
    let Some(driving) = driving else { return };
    if let Some(replay) = replay.as_deref().filter(|r| r.is_saved()) {
        return wind.follow(replay, &mut bodies);
    }
    let drive = Drive::read(&driving, replay.as_deref());
    if drive.paused || drive.failed || drive.replay {
        return;
    }
    let dt = wind.fixed_delta.unwrap_or_else(|| time.delta_secs_f64());
    let last = wind.last.replace((drive.segment, drive.tick));
    let Some(wakes) = &mut wind.wakes else { return };
    // Never draw a trail segment across a restart or a Flashback cut.
    if last.is_none_or(|(segment, tick)| segment != drive.segment || tick > drive.tick) {
        wakes.clear();
        return;
    }
    bodies.clear();
    let opponents = driving
        .opponents
        .iter()
        .flat_map(|o| o.multi.cars.iter().skip(1));
    for car in std::iter::once(&driving.runtime).chain(opponents) {
        bodies.push(Body {
            position: Vec3::from_slice(&car.pose()[12..15]),
            velocity: Vec3::from_slice(&car.velocity()),
        });
    }
    wakes.advance(&bodies, dt as f32);
}

pub(crate) fn inspection_enabled() -> bool {
    crate::dev::var("GRID_ROUTE_CLOTH_LIVE").as_deref() == Ok("on")
}

#[derive(Resource)]
struct Pending {
    route: Route,
    config: wind::Config,
    grid: Option<Grid>,
    noise: wind::Noise,
    inspection: Option<Transform>,
    fixed_view_delta: Option<f64>,
}

impl Pending {
    fn read(
        root: &Path,
        route: &Route,
        inspection: Option<Transform>,
        fixed_view_delta: Option<f64>,
    ) -> Result<Self, Box<dyn Error>> {
        let xml =
            crate::scene_load::read_limit(&root.join(route.track_file("basewind.xml")), 65_536)?;
        let doc = grid_formats::binxml::read(&xml)?;
        let get = |name| -> Result<f32, Box<dyn Error>> {
            let mut values = doc
                .elements
                .iter()
                .flat_map(|row| row.attributes.iter())
                .filter(|&&(key, _)| key == name);
            let &(_, value) = values
                .next()
                .ok_or_else(|| format!("missing wind field {name}"))?;
            if values.next().is_some() {
                return Err(format!("duplicate wind field {name}").into());
            }
            Ok(value.parse()?)
        };
        let side = get("vortexNumGridElements")?;
        if !side.is_finite() || side < 1. || side.fract() != 0. {
            return Err("invalid vortex grid side".into());
        }
        let config = wind::Config {
            direction: Vec3::new(
                get("windDirectionX")?,
                get("windDirectionY")?,
                get("windDirectionZ")?,
            ),
            speed: [get("minWindSpeed")?, get("maxWindSpeed")?],
            noise_period: get("perlinNoiseSize")?,
            noise_move_with_wind: get("perlinNoiseMoveWithWind")?,
            vortex_side: side as usize,
            vortex_cell_size: get("vortexGridElementSize")?,
            vortex_move_with_wind: get("vortexMoveWithWind")?,
            vortex_speed: [
                get("vortexMinRotationSpeed")?,
                get("vortexMaxRotationSpeed")?,
            ],
            turbulence: get("turbulence")?,
        };
        let noise =
            crate::scene_load::read_limit(&root.join("tracks/windNoise.per"), 20 + 1024 * 1024)?;
        // A missing local-effect table must not disable ambient wind.
        let grid = (|| {
            Grid::new(
                Vec2::new(
                    get("localEffectBottomCornerX").ok()?,
                    get("localEffectBottomCornerZ").ok()?,
                ),
                Vec2::new(
                    get("localEffectTopCornerX").ok()?,
                    get("localEffectTopCornerZ").ok()?,
                ),
                get("localEffectGridElementSize").ok()?,
                get("localEffectMaxWakes").ok()?,
            )
        })();
        Ok(Self {
            route: route.clone(),
            config,
            grid,
            noise: wind::Noise::decode(&noise)?,
            inspection,
            fixed_view_delta,
        })
    }
}

#[derive(Default)]
struct WindSession {
    sequence: wind::Sequence,
    generation: u64,
    // Main menu and Race Day can rebuild the same garage with a new camera.
    garage: Option<(Route, Arc<wind::Field>)>,
}

/// One stream for real activated scenes in the host, or one for a direct start.
#[derive(Clone, Default, Resource)]
pub(crate) struct SceneWind(Arc<Mutex<WindSession>>);

impl SceneWind {
    fn initialize(
        &self,
        pending: Pending,
        garage: bool,
    ) -> Result<(Arc<wind::Field>, u64), &'static str> {
        let mut session = self.0.lock().map_err(|_| "wind scene stream unavailable")?;
        if garage
            && let Some((route, field)) = &session.garage
            && *route == pending.route
        {
            return Ok((field.clone(), session.generation));
        }
        let field = Arc::new(session.sequence.initialize(pending.config, pending.noise)?);
        session.garage = garage.then(|| (pending.route, field.clone()));
        session.generation += 1;
        Ok((field, session.generation))
    }
}

/// Share the stream only with a world about to be attached. Startup consumes it;
/// a cancelled background build cannot advance it.
pub(crate) fn attach(app: &mut App, owner: &mut Option<SceneWind>) {
    if app.world().contains_resource::<Pending>() {
        app.insert_resource(owner.get_or_insert_with(SceneWind::default).clone());
    }
}

pub(crate) fn install(
    app: &mut App,
    root: &Path,
    route: &Route,
    inspection: Option<Transform>,
    fixed_view_delta: Option<f64>,
) {
    let pending = match Pending::read(root, route, inspection, fixed_view_delta) {
        Ok(pending) => pending,
        Err(error) => {
            println!("cloth_live event=cached reason=wind_assets detail={error}");
            return;
        }
    };
    app.insert_resource(pending)
        .add_systems(Startup, activate.after(crate::scene_setup::setup))
        .add_systems(
            Update,
            update_wakes
                .after(crate::drive_present)
                .after(crate::replay::frame_camera)
                .run_if(resource_exists::<ActiveWind>),
        );
    crate::scenery_ripple::install(app);
    if app.world().contains_resource::<Prepared>() {
        app.add_systems(
            PostUpdate,
            present
                .after(crate::replay::present)
                .before(bevy::camera::CameraUpdateSystems)
                .before(bevy::transform::TransformSystems::Propagate),
        );
    }
}

#[derive(Clone, Copy)]
struct Drive {
    segment: u64,
    tick: u64,
    focus: Vec3,
    paused: bool,
    failed: bool,
    replay: bool,
}

impl Drive {
    fn read(driving: &Driving, replay: Option<&crate::replay::Replay>) -> Self {
        Self {
            segment: driving.segment,
            tick: driving.runtime.ticks,
            // The race behind a saved replay stands on its grid.
            focus: replay
                .filter(|r| r.is_saved())
                .and_then(|r| r.session.as_ref()?.shown.as_ref()?.cars.first())
                .map_or_else(
                    || Vec3::from_slice(&driving.runtime.pose()[12..15]),
                    |car| car.drawn_pose().w_axis.truncate(),
                ),
            paused: driving.paused,
            failed: driving.failure.is_some(),
            replay: replay.is_some_and(|replay| replay.session.is_some()),
        }
    }
}

fn viewer(world: &mut World) -> Option<(Entity, Transform)> {
    let mut query = world.query_filtered::<(Entity, &Camera, &Transform), With<ViewerCamera>>();
    let mut cameras = query.iter(world).filter(|(_, camera, _)| camera.is_active);
    let (entity, _, transform) = cameras.next()?;
    cameras.next().is_none().then_some((entity, *transform))
}

fn view(focus: Vec3, camera: Transform) -> Option<View> {
    let back = *camera.back();
    (focus.is_finite() && back.is_finite() && back.is_normalized()).then_some(View { focus, back })
}

fn focus(world: &World, drive: Option<Drive>) -> Vec3 {
    drive.map_or_else(
        || world.resource::<crate::Orbit>().target,
        |drive| drive.focus,
    )
}

fn activate(world: &mut World) {
    let Some(mut pending) = world.remove_resource::<Pending>() else {
        return;
    };
    let inspect = pending.inspection;
    let fixed_view_delta = pending.fixed_view_delta;
    let grid = pending.grid.take();
    let owner = world
        .get_resource::<SceneWind>()
        .cloned()
        .unwrap_or_default();
    let garage = world.contains_resource::<crate::garage_world::GarageCamera>();
    let (field, generation) = match owner.initialize(pending, garage) {
        Ok(field) => field,
        Err(reason) => {
            println!("cloth_live event=cached reason={reason:?}");
            return;
        }
    };
    world.insert_resource(ActiveWind {
        field: field.clone(),
        wakes: grid.map(Wakes::new),
        last: None,
        replayed: None,
        fixed_delta: fixed_view_delta,
    });
    crate::source_trees::wind::activate(world, fixed_view_delta);
    crate::scenery_ripple::activate(world, &field, fixed_view_delta);
    if !world.contains_resource::<Prepared>() {
        println!("cloth_live event=activate generation={generation} actors=0 garage={garage}");
        return;
    }
    let drive = world
        .get_resource::<Driving>()
        .map(|driving| Drive::read(driving, None));
    let Some((entity, transform)) = viewer(world) else {
        println!("cloth_live event=cached generation={generation} reason=no_unique_live_camera");
        return;
    };
    let inspection = inspect.and_then(|transform| {
        world
            .get::<Projection>(entity)
            .cloned()
            .map(|projection| (transform, projection))
    });
    if inspect.is_some() && inspection.is_none() {
        println!("cloth_live event=cached generation={generation} reason=no_inspection_projection");
        return;
    }
    let Some(initial) = view(focus(world, drive), inspect.unwrap_or(transform)) else {
        println!("cloth_live event=cached generation={generation} reason=invalid_live_camera");
        return;
    };
    let prepared = world.resource::<Prepared>();
    let segment = drive.map_or(0, |drive| drive.segment);
    let live = Live::new(prepared, segment, initial, inspection, fixed_view_delta);
    println!(
        "cloth_live event=activate generation={generation} segment={segment} actors={} fixed_camera={} fixed_view_delta={fixed_view_delta:?}",
        live.actors.len(),
        inspect.is_some()
    );
    world.insert_resource(live);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Dirty {
    None,
    Pose,
    Rest,
}

struct Actor {
    pose: Particles,
    render_normals: Vec<Vec3>,
    dirty: Dirty,
    drawn: bool,
    usable: bool,
    display: playback::Display,
}

#[derive(Resource)]
struct Live {
    clock: Clock,
    initial_back: Vec3,
    inspection: Option<(Transform, Projection)>,
    fixed_view_delta: Option<f64>,
    segment: u64,
    last_tick: u64,
    scene_step: u64,
    first_frame: bool,
    published: bool,
    actors: Vec<Actor>,
    scratch: Scratch,
    playback: playback::Playback,
}

impl Live {
    fn new(
        prepared: &Prepared,
        segment: u64,
        initial: View,
        inspection: Option<(Transform, Projection)>,
        fixed_view_delta: Option<f64>,
    ) -> Self {
        let actors = prepared.actors();
        let vertices = actors.iter().map(|a| a.startup.len()).max().unwrap_or(0);
        let links = actors
            .iter()
            .map(|a| a.shape.links.len())
            .max()
            .unwrap_or(0);
        Self {
            clock: Clock::new(initial),
            initial_back: initial.back,
            inspection,
            fixed_view_delta,
            segment,
            last_tick: 0,
            scene_step: 0,
            first_frame: true,
            published: false,
            actors: actors
                .iter()
                .map(|a| Actor {
                    pose: Particles::from_cache(a.startup.to_vec()),
                    render_normals: vec![Vec3::ZERO; a.startup.len()],
                    dirty: Dirty::None,
                    drawn: false,
                    usable: true,
                    display: default(),
                })
                .collect(),
            scratch: Scratch::new(vertices, links),
            playback: playback::Playback::new(),
        }
    }

    fn rewind_to_rest(&mut self, prepared: &Prepared) {
        self.playback = playback::Playback::new();
        for (actor, source) in self.actors.iter_mut().zip(prepared.actors()) {
            actor.display = default();
            actor.pose.position.copy_from_slice(&source.startup);
            actor.pose.velocity.fill(Vec3::ZERO);
            actor.dirty = if actor.drawn && actor.usable {
                Dirty::Rest
            } else {
                Dirty::None
            };
        }
    }

    /// A new segment can precede its first freshly framed camera. Use the same
    /// validated bootstrap basis as startup, with the restarted player's focus.
    fn sync_segment(&mut self, prepared: &Prepared, drive: Drive) -> bool {
        if self.segment == drive.segment {
            return false;
        }
        self.segment = drive.segment;
        self.last_tick = 0;
        self.scene_step = 0;
        self.published = false;
        self.clock = Clock::new(View {
            focus: drive.focus,
            back: self.initial_back,
        });
        self.rewind_to_rest(prepared);
        println!(
            "cloth_live event=restart segment={} tick={} wind_table=reused",
            drive.segment, drive.tick
        );
        true
    }

    fn step(
        &mut self,
        prepared: &Prepared,
        field: &ActiveWind,
        delta: f64,
        camera: Option<View>,
    ) -> Option<(usize, f64)> {
        if !delta.is_finite() || delta <= 0. {
            return None;
        }
        let step = self.clock.advance(delta);
        self.scene_step += 1;
        let mut active = 0;
        for (actor, source) in self.actors.iter_mut().zip(prepared.actors()) {
            if !actor.usable {
                continue;
            }
            let head = actor.pose.position[0];
            let Some(wind) = source.reach.wind_in(head, camera.into_iter().chain([step.previous_view])) else {
                continue;
            };
            let airflow = if wind {
                field.cloth(head, step.wind_elapsed)
            } else {
                Vec3::ZERO
            };
            if self
                .scratch
                .advance(&source.shape, &mut actor.pose, step.cloth_delta, airflow)
            {
                self.scratch
                    .copy_pre_step_normals(&mut actor.render_normals);
                actor.dirty = Dirty::Pose;
                active += 1;
            }
        }
        Some((active, step.wind_elapsed))
    }

    fn flush(&mut self, prepared: &mut Prepared, world: &mut World, record: Option<f64>) -> usize {
        let mut written = 0;
        for (index, actor) in self.actors.iter_mut().enumerate() {
            let result = match actor.dirty {
                Dirty::None => continue,
                Dirty::Pose => {
                    prepared.publish(index, &actor.pose.position, &actor.render_normals, world)
                }
                Dirty::Rest => prepared.restore(index, world),
            };
            match result {
                Ok(()) => {
                    actor.drawn = actor.dirty == Dirty::Pose;
                    if actor.drawn && record.is_some() {
                        actor.display.save(self.scene_step, &actor.pose.position, &actor.render_normals);
                    }
                    written += 1;
                }
                Err(reason) => {
                    actor.usable = false;
                    let source = &prepared.actors()[index];
                    println!(
                        "cloth_live event=publication_refused actor={index} entity={:?} component={:?} ordinal={} cache_slot={} template={:?} reason={reason:?}",
                        String::from_utf8_lossy(&source.entity),
                        String::from_utf8_lossy(&source.component),
                        source.ordinal,
                        source.cache_slot,
                        source.template,
                    );
                }
            }
            actor.dirty = Dirty::None;
        }
        if let Some(tick) = record {
            self.playback.record(&self.actors, tick);
        }
        written
    }
}

fn present(world: &mut World) {
    if !world.contains_resource::<Live>() || !world.contains_resource::<Prepared>() {
        return;
    }
    let drive = world
        .get_resource::<Driving>()
        .map(|driving| Drive::read(driving, world.get_resource::<crate::replay::Replay>()));
    let focus = focus(world, drive);
    let delta = world.resource::<Time>().delta_secs_f64();
    let tick = drive.map_or(0, |drive| drive.tick);
    let paused = drive.is_some_and(|drive| drive.paused || drive.failed || drive.replay);
    let replay = world.get_resource::<crate::replay::Replay>();
    let (playing, saved) = (wind_history::playing(replay), replay.is_some_and(|r| r.is_saved()));
    let record = replay.and_then(|_| world.get_resource::<Driving>()).map(wind_history::live);
    world.resource_scope(|world, mut live: Mut<Live>| {
        let live = &mut *live;
        world.resource_scope(|world, mut prepared: Mut<Prepared>| {
            let restarted = drive.is_some_and(|drive| live.sync_segment(&prepared, drive));
            let hold_rest = std::mem::take(&mut live.first_frame) || restarted;
            let motion = live.playback.motion(playing, saved);
            let (playing, paused, record, delta) = match motion {
                Some(Motion::Step { tick, dt }) => (None, false, Some(tick), dt),
                Some(Motion::Hold) => (None, true, record, 0.),
                Some(Motion::Show(tick)) => (Some(tick), true, record, 0.),
                None => (None, paused, record, live.fixed_view_delta.unwrap_or(delta)),
            };
            // Keep the pending solve separate from what was actually drawn.
            // Restore the last live upload on exit, even into a paused menu.
            if !restarted {
                live.playback.show(&mut live.actors, playing, &mut prepared, world);
            }
            if !paused || restarted {
                let written = live.flush(&mut prepared, world, record);
                if written != 0 && (restarted || !live.published) {
                    println!(
                        "cloth_live event=publish segment={} tick={tick} scene_step={} actors={written} cached={}",
                        live.segment,
                        live.scene_step,
                        restarted
                    );
                    live.published = !restarted;
                }
            }
            if !paused
                && let Some((entity, mut transform)) = viewer(world)
            {
                if let Some((fixed, projection)) = &live.inspection
                    && let Some(mut current) = world.get_mut::<Projection>(entity)
                {
                    *current = projection.clone();
                    *world
                        .get_mut::<Transform>(entity)
                        .expect("live viewer transform") = *fixed;
                    transform = *fixed;
                }
                let current = view(focus, transform);
                let near = current.filter(|_| saved).map(|v| View::at_camera(transform.translation, v.back));
                // Flashback can move the car to a different part of the track.
                // Rebase the visibility test, not the presentation-time wind.
                if tick < live.last_tick
                    && let Some(view) = current
                {
                    live.clock.publish_view(view);
                }
                live.last_tick = tick;
                // This view and the elapsed task time feed the next scene update.
                if !hold_rest && let Some((active, elapsed)) = live.step(&prepared, world.resource::<ActiveWind>(), delta, near)
                    && (live.scene_step == 1 || live.scene_step.is_multiple_of(120))
                {
                    let countdown = world.get_resource::<crate::time_trial::Trial>()
                        .is_some_and(|trial| !trial.driving() && !trial.finished());
                    println!(
                        "cloth_live event=step segment={} tick={tick} scene_step={} delta={delta:.6} active={active} wind_elapsed={elapsed:.6} countdown={countdown}",
                        live.segment, live.scene_step,
                    );
                }
                if let Some(view) = current {
                    live.clock.publish_view(view);
                }
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires GRID_GAME_ROOT purchased source"]
    fn instant_replay_holds_the_scene_wind_and_exit_resumes_without_a_restart() {
        use crate::pause_menu::race_tests::{big_stack, drive_to, race_app_with, tap};
        use crate::replay::race_tests::{frame, replay, with_replay};
        use grid_tools::route::DONINGTON;

        big_stack(|| {
            let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
            let route = Route::new(DONINGTON).unwrap();
            let mut app = with_replay(
                race_app_with(DONINGTON, &["lac", "bmw"], 2, false),
                DONINGTON,
            );
            app.init_resource::<Time>().init_resource::<Prepared>();
            app.world_mut()
                .spawn((ViewerCamera, Camera::default(), Transform::default()));
            let dt = 1. / 60.;
            install(&mut app, Path::new(&root), &route, None, Some(dt));
            // Let the four-second starting lights finish and the field reach
            // wake speed. During the countdown every car is still held.
            drive_to(&mut app, 600);
            let state = |app: &App| {
                let live = app.world().resource::<Live>();
                (live.segment, live.scene_step, live.clock)
            };
            let (segment, step, mut clock) = state(&app);
            assert!(step > 0);
            let trails = |app: &App| {
                app.world()
                    .resource::<ActiveWind>()
                    .wakes
                    .as_ref()
                    .unwrap()
                    .history()
                    .collect::<Vec<_>>()
            };
            tap(&mut app, KeyCode::Enter);
            assert!(replay(&app).session.is_some());
            let held = trails(&app);
            assert!(!held.is_empty(), "expected an active trail at replay entry");
            for _ in 0..15 {
                frame(&mut app);
                assert_eq!(state(&app), (segment, step, clock));
                assert_eq!(trails(&app), held);
            }
            tap(&mut app, KeyCode::Escape);
            assert!(replay(&app).session.is_none());
            frame(&mut app);
            assert_ne!(trails(&app), held);
            let (resumed, next, mut actual) = state(&app);
            assert_eq!(resumed, segment);
            assert!(next > step);
            for _ in step..next {
                clock.advance(dt);
            }
            assert_eq!(
                actual.advance(dt).wind_elapsed,
                clock.advance(dt).wind_elapsed
            );
        });
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT purchased source"]
    fn garage_pages_share_wind_and_a_cancelled_load_does_not_consume_it() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let garage = Route::new("tracks/frontend/garage_01/route_0").unwrap();
        let race = Route::new(grid_tools::route::DONINGTON).unwrap();
        let read = |route| Pending::read(&root, route, None, None).unwrap();
        let mut owner = None;
        let mut app = App::new();
        install(&mut app, &root, &garage, None, None);
        attach(&mut app, &mut owner);
        drop(app);
        let owner = owner.unwrap();
        let (first, generation) = owner.initialize(read(&garage), true).unwrap();
        assert_eq!(generation, 1);
        let (page, _) = owner.initialize(read(&garage), true).unwrap();
        assert!(Arc::ptr_eq(&first, &page));
        let (_, generation) = owner.initialize(read(&race), false).unwrap();
        assert_eq!(generation, 2);
        let (returned, generation) = owner.initialize(read(&garage), true).unwrap();
        assert_eq!(generation, 3);
        assert!(!Arc::ptr_eq(&first, &returned));
    }
}
