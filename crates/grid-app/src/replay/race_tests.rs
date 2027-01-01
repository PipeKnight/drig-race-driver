//! Whole-race replay checks (docs/REPLAY.md) with the shared world, the AI
//! field and the race manager, on the pause menu's race harness.
use super::*;
use crate::pause_menu::race_tests::{
    big_stack, digest, drive_to, keys, race_app_with, run_to, tap, ticks,
};
use crate::{Driving, pause_menu::PauseMenu, post_race::PostRace};
use grid_tools::route::{DONINGTON, ISTANBUL_PARK, LONG_BEACH, NURBURGRING, Route};
use std::time::Duration;

#[test]
fn direction_changes_clear_zone_history_and_a_restart_restores_the_first_director() {
    use director::{Activation, Director};
    let camera = |name: &str| Activation::Car(name.to_owned());
    let views = |name| Director {
        cameras: Vec::new(),
        zones: Vec::new(),
        initial: Some(camera(name)),
    };
    let mut r = Replay::new(stream::Stream::new(stream::Limits::default(), None), Some(views("out")));
    r.other_director = Some(views("back"));
    r.entries.push((42, 0));
    r.last_target = Some(Vec3::X);
    let mut pending = frame::tests::snapshot(3).shots;
    assert!(!pending.is_empty());
    r.prepare_recording(1, 1, 1, &mut pending);
    assert!(pending.is_empty(), "no collision from the outgoing leg");
    assert_eq!(r.activation(42), Some(camera("back")));
    assert!(r.last_target.is_none());
    r.prepare_recording(2, 1, 0, &mut pending);
    assert_eq!(r.activation(42), Some(camera("out")));
    r.other_director = None;
    r.prepare_recording(3, 1, 1, &mut pending);
    assert_eq!(r.activation(42), None);
    r.prepare_recording(4, 1, 0, &mut pending);
    assert_eq!(r.activation(42), Some(camera("out")));
}

#[test]
#[ignore = "requires GRID_GAME_ROOT purchased source"]
fn road_replay_openings_are_at_the_recorded_end_of_the_road() {
    let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
    for layout in 1..=9 {
        let road = Route::new(&format!("tracks/japan/haruna/route_{layout}")).unwrap();
        let reverse = road.clone().with_subroute(1).unwrap();
        let a = crate::grid_slot(&root, &road, "slot_00").unwrap();
        let b = crate::grid_slot(&root, &reverse, "slot_00").unwrap();
        for (route, grid, other) in [(&road, a, b), (&reverse, b, a)] {
            let d = director::Director::load(&root, route).unwrap();
            if let director::Activation::Track(i) = d.initial.expect("opening camera") {
                let (_, shot) = d.cameras[i].start(&Pose::from_mat4(grid), Vec3::ZERO);
                let here = shot.eye.distance(grid.w_axis.truncate());
                let there = shot.eye.distance(other.w_axis.truncate());
                assert!(here < there, "{route:?}: camera {here} m from start, {there} m from other grid");
            }
        }
    }
}

#[test]
#[ignore = "requires GRID_GAME_ROOT purchased source"]
fn arena_replay_openings_look_at_the_occupied_grid() {
    big_stack(|| {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let car = grid_tools::car::Car::new("cor").unwrap();
        for layout in 3..=6 {
            let route = Route::new(&format!("tracks/japan/yokohama_docks/route_{layout}")).unwrap();
            let player = Runtime::load(&root, &route, &car, "slot_00", 200679).unwrap();
            let d = director::Director::load(&root, &route).unwrap();
            let mut replay = Replay::new(stream::Stream::new(stream::Limits::default(), None), Some(d));
            replay.record(0, &[&player], None, None, |_, _| None, |_| Vec::new(), &mut Vec::new(), &mut Vec::new(), &[]);
            let Some(director::Activation::Track(i)) = replay.activation(player.ticks) else {
                panic!("layout {layout}: missing opening shot");
            };
            let pose = replay.snapshot(0).unwrap().cars[0].pose;
            let camera = &replay.director.as_ref().unwrap().cameras[i];
            let (_, shot) = camera.start(&pose, Vec3::ZERO);
            let offset = shot.rotation.inverse() * (pose.translation() - shot.eye);
            assert!(-offset.z * (shot.fov * 0.5).tan() > offset.truncate().length(), "{layout}: {offset}");
        }
    });
}

/// The wreck screen's replay asks for the terminal-damage session; its
/// director takes each zone's `TERMINAL` camera and keeps the ordinary one
/// where a zone has none. Any other request is an ordinary replay.
#[test]
fn terminal_replay_uses_the_zones_terminal_cameras() {
    use director::{Activation, Director, Zone};
    let zone = |activation, terminal| Zone {
        centre: Vec3::ZERO,
        rotation: Quat::IDENTITY,
        half: Vec3::ONE,
        activation,
        terminal,
    };
    let director = Director {
        cameras: Vec::new(),
        zones: vec![
            zone(Some(Activation::Track(2)), Some(Activation::Track(1))),
            zone(Some(Activation::Track(3)), None),
        ],
        initial: Some(Activation::Track(0)),
    };
    let mut r = Replay::new(stream::Stream::new(stream::Limits::default(), None), Some(director));
    r.entries = vec![(10, 0), (20, 1)];
    let at = |r: &Replay, tick, terminal| r.activation_for(tick, terminal).map(|(a, _)| a);
    assert_eq!(at(&r, 5, true), Some(Activation::Track(0)));
    assert_eq!(at(&r, 15, false), Some(Activation::Track(2)));
    assert_eq!(at(&r, 15, true), Some(Activation::Track(1)));
    assert_eq!(at(&r, 25, true), Some(Activation::Track(3)));
    r.request_terminal(Some(30.));
    assert_eq!(r.request, Some((Kind::Instant, Origin::Results)));
    assert_eq!(r.terminal_request, Some(Some(30.)));
    // Nothing recorded: no session, and the flag does not outlive the request.
    let (kind, origin) = r.request.take().unwrap();
    assert!(!r.start(kind, origin, false, &crate::camera::Views::fallback()));
    assert!(r.terminal_request.is_none());
    r.request_terminal(None);
    r.request(Kind::Full, Origin::Results);
    assert!(r.terminal_request.is_none());
    // The window starts 10 s before the crash, within the recording.
    assert_eq!(super::terminal_start(5., 60., 30.), 20.);
    assert_eq!(super::terminal_start(25., 60., 30.), 25.);
    assert_eq!(super::terminal_start(5., 60., 75.), 60.);
}

/// In a window the pipelines compile under the loading cover first; the
/// other replays start from a scene that is already drawn.
#[test]
fn a_saved_replay_waits_for_the_scene() {
    use crate::{pipeline_warmup::Warmup, transition::{Fade, Start}};
    let saved = Some((Kind::Full, Origin::Saved));
    let (warming, done) = (Warmup::slow(1, 9), Warmup::done());
    let (loading, open) = (Fade::black(Some(Start::Race)), Fade::black(None));
    assert!(super::not_yet(saved, Some(&loading), Some(&warming)));
    assert!(super::not_yet(saved, Some(&loading), Some(&done)));
    assert!(super::not_yet(saved, Some(&open), Some(&warming)));
    assert!(!super::not_yet(saved, Some(&open), Some(&done)));
    // Offscreen there is neither.
    assert!(!super::not_yet(saved, None, None));
    assert!(!super::not_yet(Some((Kind::Full, Origin::Results)), Some(&loading), Some(&warming)));
    assert!(!super::not_yet(None, Some(&loading), Some(&warming)));
}

/// Backlog row 95: the terminal-damage replay plays its window once and
/// pauses at END, as the original's player does (no `*_terminal_damage_loop`
/// node of flow.bin has a `loop` link), so the replayed cars fall to the
/// paused replay level (0x4430C0, -48 dB) instead of the crash replaying
/// every few seconds behind the wreck screen. A pause-menu Instant Replay
/// still loops. No game data: a recorded stream of the frame codec's test
/// snapshots.
#[test]
fn the_terminal_damage_replay_pauses_at_its_end_and_falls_silent() {
    use crate::engine_sound::{replay_level_target, step_replay_level};
    let recorded = || {
        let mut s = stream::Stream::new(stream::Limits::default(), None);
        let mut encoder = frame::Encoder::default();
        for (n, tick) in (0..=1200u64).step_by(6).enumerate() {
            assert!(s.push(tick, &encoder.encode(&frame::tests::snapshot(tick), n as u32)));
        }
        Replay::new(s, None)
    };
    let views = crate::camera::Views::fallback();
    // Plays a session `frames` frames at 60 Hz with no input: (loops, ends,
    // the replay level the voices end at).
    let play = |r: &mut Replay, frames: usize| {
        let p = &mut r.session.as_mut().unwrap().player;
        let (mut loops, mut ends, mut level) = (0, 0, 0f32);
        for _ in 0..frames {
            match p.step(player::Input::default(), 1. / 60., &[]) {
                Some(player::Event::Loop) => loops += 1,
                Some(player::Event::End) => ends += 1,
                None => {}
            }
            level = step_replay_level(level, replay_level_target(p.mode));
        }
        (loops, ends, level)
    };
    let mut wreck = recorded();
    let (_, end) = wreck.window(Kind::Instant).unwrap();
    wreck.request_terminal(Some(end - 4.));
    let (kind, origin) = wreck.request.take().unwrap();
    assert!(wreck.start(kind, origin, false, &views));
    let s = wreck.session.as_ref().unwrap();
    assert!(s.terminal && !s.player.loops);
    let window = s.player.end - s.player.start;
    assert!(window > 4., "{window}");
    // Three window lengths: one pass, then paused at END.
    let (loops, ends, level) = play(&mut wreck, (window * 180.) as usize);
    let p = &wreck.session.as_ref().unwrap().player;
    assert_eq!((loops, ends), (0, 1));
    assert!(p.at_end() && p.time == p.end);
    assert_eq!(level, -48.);
    // The pause menu's Instant Replay loops (`loop` link) at full level.
    let mut instant = recorded();
    assert!(instant.start(Kind::Instant, Origin::PauseMenu, false, &views));
    assert!(instant.session.as_ref().unwrap().player.loops);
    let (loops, ends, level) = play(&mut instant, (INSTANT_REWIND * 180.) as usize);
    assert!(loops >= 2 && ends == 0, "{loops} {ends}");
    assert_eq!(level, 0.);
}

/// A race of one car goes on under the wreck menu. However long the player stays there, and
/// each time anew, the slow crash shows the same seconds, also once the crash has left the
/// memory for the spool file. The ordinary crash replay and a whole race keep their windows.
#[test]
fn the_slow_crash_does_not_grow_with_the_time_in_the_wreck_menu() {
    let (wreck, shown) = (seconds(800), seconds(1050));
    let views = crate::camera::Views::fallback();
    let dir = std::env::temp_dir().join(format!("grid-slow-crash-test-{}", std::process::id()));
    let recorded = |frames, spool: bool| {
        let path = spool.then(|| dir.join(format!("spool-{frames}.bin")));
        Replay::new(file::tests::race(frames, path, 300_000), None)
    };
    let show = |r: &mut Replay| {
        r.request_crash_slow(Some(wreck), Some(shown));
        let (kind, origin) = r.request.take().unwrap();
        assert!(r.start(kind, origin, false, &views));
        let p = r.session.take().unwrap().player;
        let first = r.stream.at_or_before((p.time / f64::from(DELTA)) as u64).unwrap();
        assert!(r.stream.read(first).is_some(), "the crash can be read");
        (p.start, p.time, p.crash_end)
    };
    // The menu opened this moment, 12 s later, and after two minutes.
    for frames in [526, 900, 4200] {
        let mut r = recorded(frames, true);
        let left_memory = r.stream.tick(r.stream.memory_start()) > 800;
        assert_eq!(left_memory, frames == 4200, "{frames}: {}", r.stream.tick(r.stream.memory_start()));
        for round in 0..2 {
            let (start, from, end) = show(&mut r);
            assert!((start - (wreck - INSTANT_REWIND)).abs() < 1e-9, "{frames} {round}: {start}");
            assert!((from - (wreck - 0.6)).abs() < 1e-9, "{frames} {round}: {from}");
            assert!((end.unwrap() - shown).abs() < 1e-9, "{frames} {round}: {end:?}");
        }
        // The crash replay of the menu and the whole race are as they were.
        let (oldest, end) = r.window(Kind::Instant).unwrap();
        r.request_terminal(Some(wreck));
        let (kind, origin) = r.request.take().unwrap();
        assert!(r.start(kind, origin, false, &views));
        let p = r.session.take().unwrap().player;
        assert_eq!((p.start, p.end, p.loops, p.crash_end), (terminal_start(oldest, end, wreck), end, false, None));
        assert!(r.start(Kind::Full, Origin::Results, false, &views));
        let p = r.session.take().unwrap().player;
        assert_eq!((p.start, p.time, p.end, p.loops, p.crash_end), (0., 0., end, true, None));
    }
    // Without the file the crash is gone: the ordinary crash replay, as before.
    let mut r = recorded(4200, false);
    let (oldest, _) = r.window(Kind::Instant).unwrap();
    assert!(oldest > wreck);
    r.request_crash_slow(Some(wreck), Some(shown));
    let (kind, origin) = r.request.take().unwrap();
    assert!(r.start(kind, origin, false, &views));
    let p = &r.session.as_ref().unwrap().player;
    assert_eq!((p.start, p.crash_end, p.loops), (oldest, None, false));
    drop(r);
    let _ = std::fs::remove_dir_all(dir);
}

/// The race harness plus the recorder after each tick and the replay
/// controls before the menus; real time advances 1/60 s per frame.
pub(crate) fn with_replay(mut app: App, route: &str) -> App {
    let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
    let director =
        director::Director::load(std::path::Path::new(&root), &Route::new(route).unwrap()).unwrap();
    app.insert_resource(Replay::new(
        stream::Stream::new(stream::Limits::default(), None),
        Some(director),
    ))
    .insert_resource(Time::<Real>::default())
    .add_systems(
        Update,
        (
            control
                .after(crate::input::sample)
                .before(crate::post_race::update),
            record.after(crate::drive_tick),
        ),
    );
    app
}

pub(crate) fn frame(app: &mut App) {
    app.world_mut()
        .resource_mut::<Time<Real>>()
        .update_with_duration(Duration::from_secs_f64(1. / 60.));
    app.update();
}

pub(crate) fn replay(app: &App) -> &Replay {
    app.world().resource::<Replay>()
}

/// Every car's live state at a tick: pose words, velocity and the live
/// presentation's body and wheel matrices (drive_present's formula).
struct Live {
    tick: u64,
    poses: Vec<[f32; 16]>,
    velocities: Vec<[f32; 3]>,
    wheels: Vec<[Mat4; 4]>,
    pieces: Option<usize>,
    /// What the ground effects and the tyre smoke read of each car.
    ground: Vec<[crate::wheel_ground::Wheel; 4]>,
    smoke: Vec<grid_tools::tyre_smoke::CarInput>,
    /// What the lamp signals read of each car: brake and reverse gear.
    lamps: Vec<[f32; 2]>,
}

fn live(app: &App) -> Live {
    let d = app.world().resource::<Driving>();
    let o = d.opponents.as_ref().unwrap();
    let cars: Vec<&Runtime> = std::iter::once(&d.runtime)
        .chain(o.multi.cars.iter().skip(1))
        .collect();
    Live {
        tick: d.runtime.ticks,
        poses: cars.iter().map(|c| c.pose()).collect(),
        velocities: cars
            .iter()
            .map(|c| {
                let v = c.velocity();
                [v[0], v[1], v[2]]
            })
            .collect(),
        wheels: cars
            .iter()
            .map(|c| {
                let pose = Mat4::from_cols_array(&c.pose());
                let pose = crate::camera::drawn_frame(pose, crate::camera::chassis(c));
                let motion =
                    crate::wheel_presentation::wheels(c, 0.).map(crate::wheel_motion);
                std::array::from_fn(|k| pose * motion[k])
            })
            .collect(),
        pieces: o
            .multi
            .dynamic_props()
            .map(|p| p.poses(o.multi.bodies()).len()),
        ground: cars.iter().map(|c| crate::wheel_ground::sample(c)).collect(),
        smoke: cars
            .iter()
            .enumerate()
            .map(|(i, c)| grid_tools::tyre_smoke::CarInput {
                staged: o.pacing.smoking == Some(i),
                ..grid_tools::tyre_smoke::CarInput::read(c, i > 0)
            })
            .collect(),
        lamps: cars
            .iter()
            .map(|c| {
                let brake = f32::from_bits(c.state.car.owner.vehicle[0xe20 / 4]);
                [f32::from(brake > 0.), f32::from(c.reverse_gear())]
            })
            .collect(),
    }
}

/// The recorded frames decode to the live race bit for bit, and the
/// replayed presentation equals the live one at every sample.
fn check(app: &mut App, lives: &[Live]) {
    let world = app.world_mut();
    let surfaces = world.resource::<Driving>().runtime.surfaces().clone();
    let mut replay = world.resource_mut::<Replay>();
    let frames = replay.stream.frames();
    assert_eq!(frames.len(), lives.len());
    for (f, l) in frames.zip(lives) {
        let s = replay.snapshot(f).unwrap();
        assert_eq!(s.tick, l.tick);
        assert_eq!(s.cars.len(), l.poses.len());
        for (i, car) in s.cars.iter().enumerate() {
            let pose = l.poses[i];
            // A rigid pose: the last row is exact, so the 3x4 record is too.
            assert_eq!([pose[3], pose[7], pose[11], pose[15]], [0., 0., 0., 1.]);
            assert_eq!(car.pose.to_mat4().to_cols_array(), pose, "tick {} car {i}", l.tick);
            assert_eq!(car.velocity.to_array(), l.velocities[i]);
            for k in 0..4 {
                // As the race drew it, sway and lift of the body included: the
                // sway is kept as its up axis, so not to the last bit.
                let replayed = car.drawn_pose() * wheel_motion(&car.wheels[k], &car.geometry[k]);
                let live = l.wheels[i][k];
                assert!(
                    replayed.abs_diff_eq(live, 1e-3),
                    "tick {} car {i} wheel {k}: {replayed} live {live}",
                    l.tick
                );
            }
            // The replayed effects read the race's own inputs
            // (crate::replay_effects).
            assert_eq!(
                crate::wheel_ground::replayed(car, |t| surfaces.code_with_height_offset(t)),
                l.ground[i],
                "ground tick {} car {i}",
                l.tick
            );
            assert_eq!(
                crate::tyre_smoke::replayed_input(car, i > 0),
                l.smoke[i],
                "smoke tick {} car {i}",
                l.tick
            );
            assert_eq!(car.effects.lamps, l.lamps[i], "lamps tick {} car {i}", l.tick);
        }
        assert_eq!(s.props.as_ref().map(|p| p.pieces.len()), l.pieces);
        // Exactly the sample, also through the interpolating reader.
        let at = replay.state_at(seconds(l.tick)).unwrap();
        assert_eq!(at.cars[0].pose, s.cars[0].pose);
    }
}

/// Runs the race to `end`, capturing the live state at every sample tick
/// (the first recorded tick is 1, after the first tick).
fn run(app: &mut App, end: u64) -> Vec<Live> {
    let mut lives = Vec::new();
    let mut last = None;
    run_to(app, end, |app| {
        frame(app);
        let t = ticks(app);
        if sample_due(last, t) {
            lives.push(live(app));
            last = Some(t);
        }
    });
    lives
}

// One test per circuit, so the circuits run in parallel (as one loop: 42 s).
macro_rules! recorded_frames_on {
    ($($name:ident = $route:ident),* $(,)?) => {$(
        #[test]
        #[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS / GRID_BODY_EVENT_PARAMETERS / GRID_DEFORMATION_PARAMETERS"]
        fn $name() {
            recorded_frames_equal_the_live_race($route);
        }
    )*};
}
recorded_frames_on!(
    recorded_frames_equal_the_live_race_on_donington = DONINGTON,
    recorded_frames_equal_the_live_race_on_nurburgring = NURBURGRING,
    recorded_frames_equal_the_live_race_on_istanbul_park = ISTANBUL_PARK,
    recorded_frames_equal_the_live_race_on_long_beach = LONG_BEACH,
);

fn recorded_frames_equal_the_live_race(route: &'static str) {
    big_stack(move || {
        // Both cars in the field; the AI drives the player's car too.
        let mut app = with_replay(race_app_with(route, &["lac", "bmw"], 2, true), route);
        let lives = run(&mut app, 1600);
        check(&mut app, &lives);
        for car in 0..2 {
            let braking = lives.iter().filter(|l| l.lamps[car][0] > 0.).count();
            assert!(braking > 0 && braking < lives.len(), "{route}: car {car} brakes in {braking} samples");
        }
        // What the lamps and contacts add to the recording.
        let mut plain = Encoder::default();
        let mut r = app.world_mut().resource_mut::<Replay>();
        let plain: usize = r.stream.frames().map(|f| {
            let mut s = r.snapshot(f).unwrap();
            s.touches.clear();
            s.cars.iter_mut().for_each(|c| c.effects.lamps = [0.; 2]);
            plain.encode(&s, f as u32).len()
        }).sum();
        let r = replay(&app);
        eprintln!("replay_size route={route} bytes={} without_lamps_and_contacts={plain}", r.stream.memory_bytes());
        // 30 Hz of simulation time: 12 samples per 25 ticks.
        let frames = r.stream.frames().len() as u64;
        assert_eq!(frames, 1600 * 12 / 25 + 1, "{route}");
        assert!(r.stream.memory_bytes() <= stream::MEMORY_BYTES, "{route}");
        // The director's zones are passed by the car on the racing line.
        let entries = r.entries.len();
        // Nearest approach of the player's path to each zone centre.
        let path: Vec<Vec3> = lives
            .iter()
            .map(|l| Vec3::new(l.poses[0][12], l.poses[0][13], l.poses[0][14]))
            .collect();
        for (z, zone) in r.director.as_ref().unwrap().zones.iter().enumerate().take(6) {
            let near = path
                .iter()
                .min_by(|a, b| {
                    a.xz().distance(zone.centre.xz()).total_cmp(&b.xz().distance(zone.centre.xz()))
                })
                .unwrap();
            eprintln!(
                "replay_zone route={route} zone={z} centre={} nearest={near} local={}",
                zone.centre,
                zone.rotation.inverse() * (*near - zone.centre)
            );
        }
        eprintln!(
            "replay_route route={route} frames={frames} bytes={} zone_entries={entries} first={:?}",
            r.stream.memory_bytes(),
            r.entries.first()
        );
        // How many zones the car passes depends on its line: 1 to 7 on the
        // Nurburgring over 32 seeds. So the entries are held against its path.
        assert!(entries >= 1, "{route}: no zone entry");
        let zones = &r.director.as_ref().unwrap().zones;
        // Metres outside the zone's box along its worst axis, negative inside.
        let outside = |z: usize, p: Vec3| {
            let local = zones[z].rotation.inverse() * (p - zones[z].centre);
            (local.abs() - zones[z].half).max_element()
        };
        for (i, w) in path.windows(2).enumerate() {
            let tick = lives[i + 1].tick;
            for z in 0..zones.len() {
                if outside(z, w[0]) > 0.01 && outside(z, w[1]) < -0.01 {
                    assert!(r.entries.contains(&(tick, z)), "{route}: zone {z} entered at {tick}");
                }
            }
        }
        for &(tick, z) in &r.entries {
            let i = lives.iter().position(|l| l.tick == tick).unwrap();
            let step = path[i].distance(path[i.saturating_sub(1)]);
            let off = outside(z, path[i]);
            assert!(off <= step + 0.01, "{route}: zone {z} at {tick} is {off} m off the path");
        }
        assert!(matches!(
            r.activation(1600),
            Some(director::Activation::Track(_) | director::Activation::Car(_))
        ));
    });
}

/// Every driver sits in its car at every replayed time, in both kinds of
/// replay and in the live race before and after: the drivers once stayed
/// where the paused race had their cars, metres from the replayed bodies.
/// The race is driven in the bumper view, which hides the player's driver; a
/// replay shows it, with its head.
#[test]
#[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS / GRID_BODY_EVENT_PARAMETERS / GRID_DEFORMATION_PARAMETERS"]
fn replayed_drivers_sit_in_their_cars() {
    // The place `drive_present` gives a body part of the live car.
    fn place(
        driving: Res<Driving>,
        mut player: Query<(&crate::MovingPart, &mut Transform), Without<crate::OpponentPart>>,
        mut others: Query<(&crate::OpponentPart, &mut Transform), Without<crate::MovingPart>>,
    ) {
        for (part, mut t) in &mut player {
            *t = Transform::from_matrix(driving.shown_pose(0).unwrap() * part.rest);
        }
        for (part, mut t) in &mut others {
            *t = Transform::from_matrix(driving.shown_pose(part.car).unwrap() * part.rest);
        }
    }
    big_stack(|| {
        let mut app = with_replay(race_app_with(DONINGTON, &["lac", "bmw"], 2, true), DONINGTON);
        run_to(&mut app, 900, frame);
        let cars = app.world().resource::<Driving>().opponents.as_ref().unwrap().multi.cars.len();
        let drivers = crate::exterior_driver::seat_bare(app.world_mut(), cars);
        let bodies: Vec<Entity> = (0..cars)
            .map(|car| {
                let mesh = (Transform::default(), Mesh3d::default(), Aabb::default());
                let (rest, wheel, lost_with_wheel) = (Mat4::IDENTITY, None, false);
                match car {
                    0 => app.world_mut().spawn((mesh, crate::MovingPart { rest, wheel, lost_with_wheel })).id(),
                    _ => app.world_mut().spawn((mesh, crate::OpponentPart { car, rest, wheel, lost_with_wheel })).id(),
                }
            })
            .collect();
        app.world_mut().spawn((crate::ViewerCamera, Transform::default(), Projection::default()));
        crate::exterior_driver::init_assets(&mut app);
        app.init_resource::<crate::DeformationPresentation>()
            .add_systems(Update, place.before(control))
            .add_systems(PostUpdate, present);
        crate::exterior_driver::install(&mut app);
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let views = crate::camera::Views::load(&root, "lac").unwrap();
        app.insert_resource(crate::camera::Cameras::new(views, "bumper", None).on_air());
        // What shows of the player's driver: itself, its headless and its whole mesh.
        let shows = |app: &App| {
            let meshes = app.world().get::<Children>(drivers[0]).unwrap();
            [drivers[0], meshes[0], meshes[1]].map(|e| *app.world().get::<Visibility>(e).unwrap() != Visibility::Hidden)
        };
        let at = |app: &App, e: Entity| app.world().get::<Transform>(e).unwrap().to_matrix();
        // The largest distance between a driver and its car's body (m).
        let apart = |app: &App| {
            (drivers.iter().zip(&bodies))
                .map(|(&d, &b)| at(app, d).w_axis.distance(at(app, b).w_axis))
                .fold(0f32, f32::max)
        };
        app.world_mut().resource_mut::<Driving>().paused = true;
        frame(&mut app);
        assert!(apart(&app) < 1e-3, "live: {} m", apart(&app));
        assert_eq!(shows(&app), [false; 3], "the bumper view hides the player's driver");
        let live: Vec<Mat4> = bodies.iter().map(|&b| at(&app, b)).collect();
        // A replay hides the race display, but not the scene's own picture.
        let roots = [
            app.world_mut().spawn(Node::default()).id(),
            app.world_mut().spawn((Node::default(), crate::render_scale::DisplayImage)).id(),
        ];
        let seen = |app: &App| roots.map(|e| *app.world().get::<Visibility>(e).unwrap() != Visibility::Hidden);
        for kind in [Kind::Instant, Kind::Full] {
            app.world_mut().resource_mut::<Replay>().request(kind, Origin::PauseMenu);
            frame(&mut app);
            let (start, end) = replay(&app).window(kind).unwrap();
            let mut moved = 0f32;
            for share in [0., 0.4, 0.8] {
                let time = start + share * (end - start);
                app.world_mut().resource_mut::<Replay>().session.as_mut().unwrap().player.time = time;
                for _ in 0..3 {
                    frame(&mut app);
                    assert!(apart(&app) < 1e-3, "{kind:?} at {time}: {} m", apart(&app));
                    assert_eq!(shows(&app), [true, false, true], "{kind:?} at {time}");
                    assert_eq!(seen(&app), [false, true], "{kind:?} at {time}");
                }
                let from_live = |(&b, l): (&Entity, &Mat4)| at(&app, b).w_axis.distance(l.w_axis);
                moved = bodies[1..].iter().zip(&live[1..]).map(from_live).fold(moved, f32::max);
            }
            assert!(moved > 20., "{kind:?}: the replay shows the live time ({moved} m)");
            tap(&mut app, KeyCode::Escape);
            assert!(replay(&app).session.is_none(), "{kind:?} ends");
            frame(&mut app);
            assert!(apart(&app) < 1e-3, "after {kind:?}: {} m", apart(&app));
            assert_eq!(shows(&app), [false; 3], "after {kind:?}");
            assert_eq!(seen(&app), [true; 2], "after {kind:?}");
        }
    });
}

#[test]
#[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS / GRID_BODY_EVENT_PARAMETERS / GRID_DEFORMATION_PARAMETERS"]
fn instant_replay_leaves_the_race_bit_identical() {
    big_stack(|| {
        const PAUSE_AT: u64 = 900;
        const END: u64 = 1200;
        // Reference: no recorder at all.
        let mut straight = race_app_with(DONINGTON, &["lac", "bmw"], 2, false);
        drive_to(&mut straight, END);
        let expected = digest(&straight);

        let mut app = with_replay(race_app_with(DONINGTON, &["lac", "bmw"], 2, false), DONINGTON);
        drive_to(&mut app, PAUSE_AT);
        let before = digest(&app);
        keys(&mut app).release(KeyCode::KeyD);
        // Pause, Down to Instant Replay, select.
        tap(&mut app, KeyCode::Escape);
        tap(&mut app, KeyCode::ArrowDown);
        tap(&mut app, KeyCode::Enter);
        {
            let r = replay(&app);
            let s = r.session.as_ref().expect("instant replay");
            assert_eq!((s.kind, s.origin), (Kind::Instant, Origin::PauseMenu));
            let end = seconds(r.stream.tick(r.stream.frames().end - 1));
            assert!((s.player.end - end).abs() < 1e-9);
            assert!((s.player.loop_from - (end - INSTANT_REWIND)).abs() < 1e-9);
            assert!(app.world().resource::<Driving>().paused);
            assert!(app.world().resource::<PauseMenu>().open);
        }
        // 12 s of replay: it loops back after 10 s; fast forward and rewind
        // in between, then change the camera.
        let mut looped = 0;
        let mut previous = replay(&app).session.as_ref().unwrap().player.time;
        for i in 0..720 {
            let key = match i {
                100..=130 => Some(KeyCode::F3),
                200..=230 => Some(KeyCode::F2),
                _ => None,
            };
            if let Some(key) = key {
                keys(&mut app).press(key);
            }
            frame(&mut app);
            if let Some(key) = key {
                keys(&mut app).release(key);
            }
            let now = replay(&app).session.as_ref().unwrap().player.time;
            if now < previous - 1. && !(200..=231).contains(&i) {
                looped += 1;
            }
            previous = now;
        }
        assert!(looped >= 1, "the replay loops at its end");
        tap(&mut app, KeyCode::F8);
        assert_eq!(replay(&app).session.as_ref().unwrap().camera, 1);
        // Nothing in the race moved.
        assert_eq!(digest(&app), before);
        assert_eq!(ticks(&app), PAUSE_AT);
        // Replay Exit: back to the open pause menu, still paused.
        tap(&mut app, KeyCode::Escape);
        assert!(replay(&app).session.is_none());
        assert!(app.world().resource::<PauseMenu>().open);
        assert!(app.world().resource::<Driving>().paused);
        // Continue with the steering held as before; the race goes on as if
        // it had never been replayed.
        keys(&mut app).press(KeyCode::KeyD);
        tap(&mut app, KeyCode::Escape);
        assert!(!app.world().resource::<Driving>().paused);
        drive_to(&mut app, END);
        assert_eq!(digest(&app), expected);

        // The Instant Replay key in the race: back to the race on exit.
        keys(&mut app).release(KeyCode::KeyW);
        keys(&mut app).release(KeyCode::KeyD);
        tap(&mut app, KeyCode::Enter);
        let s = replay(&app).session.as_ref().unwrap();
        assert_eq!(s.origin, Origin::Race);
        assert!(app.world().resource::<Driving>().paused);
        assert!(!app.world().resource::<PauseMenu>().open);
        tap(&mut app, KeyCode::Escape);
        assert!(replay(&app).session.is_none());
        assert!(!app.world().resource::<Driving>().paused);
        assert!(!app.world().resource::<PauseMenu>().open, "Replay Exit is not Pause");
    });
}

#[test]
#[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS / GRID_BODY_EVENT_PARAMETERS / GRID_DEFORMATION_PARAMETERS"]
fn view_replay_plays_the_whole_race_from_the_results() {
    use crate::post_race::Stage;
    big_stack(|| {
        let mut app = with_replay(race_app_with(NURBURGRING, &["bmw", "lac"], 2, false), NURBURGRING);
        keys(&mut app).press(KeyCode::KeyW);
        run_to(&mut app, 700, frame);
        keys(&mut app).release(KeyCode::KeyW);
        // Retire from Race, then the results' View Replay pill.
        tap(&mut app, KeyCode::Escape);
        tap(&mut app, KeyCode::ArrowUp);
        tap(&mut app, KeyCode::Enter);
        tap(&mut app, KeyCode::Enter);
        assert_eq!(app.world().resource::<PostRace>().stage, Stage::Results);
        let ticks_before = ticks(&app);
        let before = digest(&app);
        tap(&mut app, KeyCode::ArrowRight);
        tap(&mut app, KeyCode::Enter);
        {
            let s = replay(&app).session.as_ref().expect("full replay");
            assert_eq!((s.kind, s.origin), (Kind::Full, Origin::Results));
            assert_eq!(s.player.start, seconds(1));
            assert_eq!(s.player.time, s.player.start, "from the race start");
            assert!(s.player.end >= seconds(690));
        }
        // The shown state is the recorded start: every car on its slot.
        frame(&mut app);
        let first = app
            .world_mut()
            .resource_mut::<Replay>()
            .snapshot(0)
            .unwrap();
        let shown = replay(&app).session.as_ref().unwrap().shown.clone().unwrap();
        assert_eq!(shown.cars.len(), first.cars.len());
        assert!(shown.cars[0].pose.translation().distance(first.cars[0].pose.translation()) < 0.5);
        // Next Lap / Previous Lap and the shuttle stay inside the window.
        tap(&mut app, KeyCode::F5);
        tap(&mut app, KeyCode::F4);
        let s = replay(&app).session.as_ref().unwrap();
        assert!(s.player.time >= s.player.start && s.player.time <= s.player.end);
        tap(&mut app, KeyCode::Escape);
        assert!(replay(&app).session.is_none());
        assert_eq!(app.world().resource::<PostRace>().stage, Stage::Results);
        assert_eq!(ticks(&app), ticks_before);
        assert_eq!(digest(&app), before);
    });
}

#[test]
#[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS / GRID_BODY_EVENT_PARAMETERS / GRID_DEFORMATION_PARAMETERS"]
fn one_exit_tap_during_the_finish_reveal_or_loop_returns_under_black() {
    use crate::{post_race::Stage, transition::Fade};
    big_stack(|| {
        // Tap on the request, under the preparation cover, during the
        // opening fade, or while fading out at the loop boundary.
        for frames_before_exit in 0..=3 {
            let mut app = with_replay(race_app_with(DONINGTON, &["lac"], 1, true), DONINGTON);
            for _ in 0..96 {
                frame(&mut app);
            }
            let tick = ticks(&app);
            app.insert_resource(Fade::clear());
            app.world_mut().resource_mut::<Driving>().paused = true;
            app.world_mut().resource_mut::<PostRace>().stage = Stage::FinishReplay;
            app.world_mut().resource_mut::<Replay>().request(Kind::Full, Origin::Results);
            let advance = |app: &mut App, dt| app.world_mut().resource_mut::<Fade>().advance_exact(dt);
            for _ in 0..frames_before_exit.min(2) {
                frame(&mut app);
            }
            let looping = frames_before_exit == 3;
            if looping {
                advance(&mut app, 1.);
                {
                    let mut r = app.world_mut().resource_mut::<Replay>();
                    let player = &mut r.session.as_mut().unwrap().player;
                    player.time = player.end;
                }
                frame(&mut app);
            }
            if frames_before_exit < 2 {
                keys(&mut app).press(KeyCode::Escape);
                frame(&mut app);
                keys(&mut app).release(KeyCode::Escape);
            } else {
                advance(&mut app, 0.375);
                let alpha = app.world().resource::<Fade>().alpha();
                assert!(alpha > 0. && alpha < 1.);
                tap(&mut app, KeyCode::Escape);
                assert_eq!(app.world().resource::<Fade>().alpha(), alpha, "no cut on Exit");
                assert!(replay(&app).session.is_some());
                advance(&mut app, if looping { 0.625 } else { 1. });
                frame(&mut app);
            }
            assert!(app.world().resource::<Fade>().is_black());
            assert!(replay(&app).session.is_none() && replay(&app).owns_input());
            assert_eq!(app.world().resource::<PostRace>().stage, Stage::FinishReplay);
            assert!(!app.world().resource::<PauseMenu>().open);
            assert_eq!(ticks(&app), tick);
        }
    });
}

/// An Instant Replay opens and loops as the flow does: to black, ten recorded seconds wound back
/// in one, then it plays while the picture clears.
#[test]
#[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS / GRID_BODY_EVENT_PARAMETERS / GRID_DEFORMATION_PARAMETERS"]
fn an_instant_replay_rewinds_on_the_black_screen() {
    use super::opening::Opening;
    use crate::transition::Fade;
    big_stack(|| {
        let mut app = with_replay(race_app_with(DONINGTON, &["lac", "bmw"], 2, false), DONINGTON);
        app.insert_resource(Fade::clear());
        // On the grid there is nothing to show yet: the race goes on.
        app.world_mut().resource_mut::<Replay>().request(Kind::Instant, Origin::Race);
        frame(&mut app);
        assert!(!app.world().resource::<Driving>().paused && replay(&app).session.is_none() && !replay(&app).owns_input());
        assert_eq!(app.world().resource::<Fade>().next(), None);
        drive_to(&mut app, 900);
        let step = |app: &mut App| {
            app.world_mut().resource_mut::<Fade>().advance_exact(1. / 60.);
            frame(app);
        };
        let alpha = |app: &App| app.world().resource::<Fade>().alpha();
        let paused = |app: &App| app.world().resource::<Driving>().paused;
        let opening = |app: &App| replay(app).session.as_ref().unwrap().opening;
        // Exit while it fades: the race goes on.
        app.world_mut().resource_mut::<Replay>().request(Kind::Instant, Origin::Race);
        step(&mut app);
        assert!(paused(&app) && replay(&app).session.is_none() && replay(&app).owns_input());
        keys(&mut app).press(KeyCode::Escape);
        step(&mut app);
        keys(&mut app).release(KeyCode::Escape);
        assert!(!paused(&app) && replay(&app).session.is_none() && replay(&app).exited);
        app.insert_resource(Fade::clear());

        let before = digest(&app);
        app.world_mut().resource_mut::<Replay>().request(Kind::Instant, Origin::Race);
        let mut frames = 0;
        while replay(&app).session.is_none() {
            step(&mut app);
            frames += 1;
            assert!(frames < 90, "no session");
        }
        assert!((60..=63).contains(&frames), "{frames} frames to black");
        assert_eq!(alpha(&app), 1.);
        // Twice: the opening, and the loop at the end.
        for pass in 0..2 {
            assert!(matches!(opening(&app), Some(Opening::Rewind(_))));
            let from = replay(&app).session.as_ref().unwrap().player.loop_from;
            let mut frames = 0;
            while opening(&app).is_some() {
                let s = replay(&app).session.as_ref().unwrap();
                assert!(s.held && s.player.time == from, "pass {pass}: it stands");
                assert_eq!(alpha(&app), 1.);
                step(&mut app);
                frames += 1;
                assert!(frames < 90, "pass {pass}: no end");
            }
            assert!((58..=62).contains(&frames), "pass {pass}: ten seconds in {frames} frames");
            for _ in 0..30 {
                step(&mut app);
            }
            let s = replay(&app).session.as_ref().unwrap();
            assert!(!s.held && (s.player.time - from - 0.5).abs() < 0.05, "it plays while the picture clears");
            assert!((0.01..0.99).contains(&alpha(&app)));
            {
                let mut r = app.world_mut().resource_mut::<Replay>();
                let p = &mut r.session.as_mut().unwrap().player;
                p.time = p.end - 0.01;
            }
            step(&mut app);
            assert_eq!(opening(&app), Some(Opening::Cover));
            let s = replay(&app).session.as_ref().unwrap();
            assert_eq!(s.player.time, s.player.end);
            let mut frames = 0;
            while opening(&app) == Some(Opening::Cover) {
                step(&mut app);
                frames += 1;
                assert!(frames < 90, "pass {pass}: not black");
            }
        }
        // Nothing raced behind it; Exit on the black screen shows the race again.
        assert_eq!(digest(&app), before);
        keys(&mut app).press(KeyCode::Escape);
        step(&mut app);
        keys(&mut app).release(KeyCode::Escape);
        assert!(replay(&app).session.is_none() && !paused(&app));
        for _ in 0..60 {
            app.world_mut().resource_mut::<Fade>().advance_exact(1. / 60.);
        }
        assert!(alpha(&app) < 1e-4);
    });
}

/// A regular finish requests the recorded race before showing its results.
#[test]
#[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS / GRID_BODY_EVENT_PARAMETERS / GRID_DEFORMATION_PARAMETERS"]
fn the_finish_replay_keeps_results_hidden_until_exit() {
    use crate::post_race::Stage;
    use crate::transition::Fade;
    big_stack(|| {
        let mut app = with_replay(race_app_with(DONINGTON, &["lac"], 1, true), DONINGTON);
        app.world_mut().resource_mut::<PostRace>().finish_replay = true;
        app.insert_resource(Fade::clear());
        let advance_fade = |app: &mut App, dt| app.world_mut().resource_mut::<Fade>().advance_exact(dt);
        let stage = |app: &App| app.world().resource::<PostRace>().stage;
        while stage(&app) == Stage::Hidden {
            frame(&mut app);
            assert!(ticks(&app) < 12_000, "no finish");
        }
        assert_eq!(stage(&app), Stage::Stats);
        tap(&mut app, KeyCode::Enter);
        assert_eq!(stage(&app), Stage::FinishReplay);
        // The race ends when the replay is requested, so no car still racing
        // ticks (or sounds) on the replay's exit frame (row 276).
        assert!(app.world().resource::<Driving>().opponents.as_ref().unwrap().standings.over());
        let replay_tick = ticks(&app);
        let session = replay(&app).session.as_ref().expect("finish replay");
        assert_eq!((session.kind, session.origin), (Kind::Full, Origin::Results));
        assert!(session.player.start < session.player.end);
        let start = session.player.start;
        assert!(app.world().resource::<Fade>().is_black());
        frame(&mut app);
        let session = replay(&app).session.as_ref().unwrap();
        assert!(session.shown.is_some());
        assert_eq!(session.player.time, session.player.start);
        assert_eq!(app.world().resource::<Fade>().alpha(), 1.);
        advance_fade(&mut app, 0.5);
        frame(&mut app);
        assert_eq!(replay(&app).session.as_ref().unwrap().player.time, start);
        assert_eq!(ticks(&app), replay_tick);
        assert_eq!(stage(&app), Stage::FinishReplay);

        advance_fade(&mut app, 0.5);
        let end = {
            let mut r = app.world_mut().resource_mut::<Replay>();
            let player = &mut r.session.as_mut().unwrap().player;
            player.time = player.end;
            player.end
        };
        frame(&mut app);
        assert_eq!(replay(&app).session.as_ref().unwrap().player.time, end);
        advance_fade(&mut app, 0.5);
        frame(&mut app);
        assert_eq!(replay(&app).session.as_ref().unwrap().player.time, end);
        advance_fade(&mut app, 0.5);
        frame(&mut app);
        assert_eq!(replay(&app).session.as_ref().unwrap().player.time, start);
        assert_eq!(app.world().resource::<Fade>().alpha(), 1.);
        advance_fade(&mut app, 1.);
        frame(&mut app);

        tap(&mut app, KeyCode::Escape);
        assert!(replay(&app).session.is_some());
        assert_eq!(stage(&app), Stage::FinishReplay);
        advance_fade(&mut app, 0.5);
        frame(&mut app);
        assert_eq!(stage(&app), Stage::FinishReplay);
        advance_fade(&mut app, 0.5);
        frame(&mut app);
        assert!(replay(&app).session.is_none());
        assert!(app.world().resource::<Fade>().is_black());
        assert_eq!(stage(&app), Stage::FinishReplay, "the exit frame belongs to the replay");
        frame(&mut app);
        assert_eq!(stage(&app), Stage::Results);
        assert_eq!(ticks(&app), replay_tick, "no tick between the replay's exit and the results");
        assert_eq!(app.world().resource::<Fade>().alpha(), 1.);
        assert!(!app.world().resource::<Fade>().done(), "Results reveals under the same overlay");
        assert!(!app.world().resource::<PauseMenu>().open);
        assert!(app.world().resource::<Driving>().opponents.as_ref().unwrap().standings.over());

        // Row 215: View Replay on the board darkens the screen first, and its end leads back.
        let black = |app: &App| app.world().resource::<Fade>().is_black();
        advance_fade(&mut app, 1.);
        app.world_mut().resource_mut::<PostRace>().choose(crate::post_race::Pill::Replay);
        tap(&mut app, KeyCode::Enter);
        advance_fade(&mut app, 0.5);
        frame(&mut app);
        assert!(replay(&app).session.is_none() && !black(&app));
        assert_eq!(stage(&app), Stage::Results, "the board stays under the darkening");
        advance_fade(&mut app, 0.5);
        for _ in 0..3 {
            frame(&mut app);
        }
        let session = replay(&app).session.as_ref().expect("the board's replay");
        assert_eq!((session.kind, session.origin), (Kind::Full, Origin::Results));
        assert!(!app.world().resource::<Fade>().darkens(), "the replay shows itself");
        advance_fade(&mut app, 1.);
        frame(&mut app);
        tap(&mut app, KeyCode::Escape);
        assert!(replay(&app).session.as_ref().unwrap().leaving() && app.world().resource::<Fade>().darkens());
        advance_fade(&mut app, 1.);
        frame(&mut app);
        assert!(replay(&app).session.is_none());
        assert!(!app.world().resource::<Fade>().darkens(), "the board shows itself");
        advance_fade(&mut app, 1.);
        frame(&mut app);
        assert_eq!((stage(&app), ticks(&app)), (Stage::Results, replay_tick));

        // Restart: the question goes, the race begins again on the black screen.
        let segment = |app: &App| app.world().resource::<Driving>().segment;
        let first = segment(&app);
        app.world_mut().resource_mut::<PostRace>().choose(crate::post_race::Pill::Restart);
        tap(&mut app, KeyCode::Enter);
        assert!(matches!(stage(&app), Stage::Confirm(..)));
        tap(&mut app, KeyCode::Enter);
        assert_eq!((stage(&app), segment(&app)), (Stage::Results, first));
        advance_fade(&mut app, 0.5);
        frame(&mut app);
        assert_eq!(segment(&app), first);
        advance_fade(&mut app, 0.5);
        for _ in 0..3 {
            frame(&mut app);
        }
        assert_eq!((stage(&app), segment(&app)), (Stage::Hidden, first + 1), "it restarts once");
        assert!(!app.world().resource::<Fade>().darkens(), "the grid shows itself");
    });
}

/// The automatic crash replay with a real wreck: the player loses a wheel
/// through the field's shared loose-wheel path (`MultiRuntime::
/// force_wheel_loss`, as `grid-opponent-race`'s scripted crash does), and
/// the car's own handling update then finds the damage terminal (status 4,
/// 9E65B0). The wreck screen then plays the terminal-damage replay by itself
/// (flow `terminal_damage_delay` → `instant_race_replay_silent`), from 10 s
/// before the wreck until the cars stopped for the wreck screen, and its exit
/// shows the wreck menu with the race still frozen.
#[test]
#[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS / GRID_BODY_EVENT_PARAMETERS / GRID_DEFORMATION_PARAMETERS"]
fn a_real_wreck_plays_the_crash_replay_by_itself() {
    use crate::post_race::Stage;
    big_stack(|| {
        let mut app = with_replay(race_app_with(DONINGTON, &["lac", "bmw"], 2, true), DONINGTON);
        drive_to(&mut app, 900);
        {
            // The player is car 0 of the field only inside the tick (main.rs
            // swaps it in around `MultiRuntime::tick`).
            let mut d = app.world_mut().resource_mut::<Driving>();
            let d = &mut *d;
            let o = d.opponents.as_mut().expect("field race");
            std::mem::swap(&mut d.runtime, &mut o.multi.cars[0]);
            let lost = o.multi.force_wheel_loss(0, 2);
            std::mem::swap(&mut d.runtime, &mut o.multi.cars[0]);
            assert!(lost.unwrap(), "the rear-left wheel comes off");
        }
        let mut hits = 0;
        while app.world().resource::<Driving>().runtime.terminal_wheel().is_none() {
            assert!(hits < 120, "no terminal damage {hits} frames after the wheel loss");
            hits += 1;
            frame(&mut app);
        }
        let wreck = ticks(&app);
        // The wreck transitions, then the crash replay starts by itself.
        let mut frames = 0;
        while replay(&app).session.is_none() {
            assert!(frames < 1200, "no crash replay {frames} frames after the wreck");
            frame(&mut app);
            frames += 1;
        }
        let stopped = ticks(&app);
        assert!(stopped > wreck + 150, "the cars drive on after the hit: {wreck} {stopped}");
        let before = digest(&app);
        {
            let r = replay(&app);
            let s = r.session.as_ref().unwrap();
            assert_eq!((s.kind, s.origin), (Kind::Instant, Origin::Results));
            assert!(s.terminal, "the terminal-damage replay");
            assert!(s.player.end >= seconds(stopped) - seconds(3), "{} {stopped}", s.player.end);
            let oldest = seconds(r.stream.tick(r.stream.frames().start));
            assert!(
                (s.player.start - (seconds(wreck) - INSTANT_REWIND).max(oldest)).abs() <= seconds(3),
                "starts 10 s before the wreck: {} {}",
                s.player.start,
                seconds(wreck)
            );
        }
        // The replay shows the recorded crash: the replayed player reaches
        // the wrecked pose.
        for _ in 0..900 {
            frame(&mut app);
            let s = replay(&app).session.as_ref().expect("the crash replay plays on");
            if s.player.time >= s.player.end - seconds(2) {
                break;
            }
        }
        let shown = replay(&app).session.as_ref().unwrap().shown.clone().unwrap();
        let live = Mat4::from_cols_array(&app.world().resource::<Driving>().runtime.pose());
        assert!(
            shown.cars[0].pose.translation().distance(live.w_axis.truncate()) < 5.,
            "the replay ends at the wreck"
        );
        // Replay Exit: the wreck menu, nothing moved.
        tap(&mut app, KeyCode::Escape);
        assert!(replay(&app).session.is_none());
        assert_eq!(app.world().resource::<PostRace>().stage, Stage::Wreck);
        assert_eq!(digest(&app), before);
        assert_eq!(ticks(&app), stopped, "the race is frozen");
        eprintln!("crash replay: hits={hits} wreck_tick={wreck} stopped={stopped} frames_to_replay={frames}");
    });
}

/// Slow Motion from the wreck menu after a real run of one car, which goes on under the menu:
/// chosen at once and after half a minute, and watched twice, the show ends where the wreck
/// screen opened. The ordinary crash replay still holds all that was recorded.
#[test]
#[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS / GRID_BODY_EVENT_PARAMETERS / GRID_DEFORMATION_PARAMETERS"]
fn slow_motion_after_a_real_wreck_ends_where_the_menu_opened() {
    use crate::post_race::{Pill, Stage};
    big_stack(|| {
        let mut app = with_replay(race_app_with(DONINGTON, &["lac"], 2, false), DONINGTON);
        app.world_mut().resource_mut::<Driving>().opponents = None;
        app.world_mut().resource_mut::<crate::time_trial::Trial>().race = false;
        app.world_mut().resource_mut::<PostRace>().extras = true;
        keys(&mut app).press(KeyCode::KeyW);
        run_to(&mut app, 700, frame);
        app.world_mut().resource_mut::<Driving>().runtime.state.car.owner.vehicle[0xd234 / 4] = 3;
        let mut frames = 0;
        while replay(&app).session.is_none() {
            assert!(frames < 1200, "no crash replay {frames} frames after the wreck");
            frame(&mut app);
            frames += 1;
        }
        let post = app.world().resource::<PostRace>();
        let [wreck, shown] = [post.wreck_tick, post.wreck_shown].map(|t| seconds(t.unwrap()));
        assert!(shown > wreck + 1., "the car rolls out first: {wreck} {shown}");
        tap(&mut app, KeyCode::Escape);
        let mut ends = Vec::new();
        for wait in [0, 0, 1800] {
            assert!(replay(&app).session.is_none());
            assert_eq!(app.world().resource::<PostRace>().stage, Stage::Wreck);
            let opened = ticks(&app);
            for _ in 0..wait {
                frame(&mut app);
            }
            assert!(wait == 0 || ticks(&app) > opened + 1000, "the race of one car goes on");
            app.world_mut().resource_mut::<PostRace>().choose(Pill::CrashSlow);
            tap(&mut app, KeyCode::Enter);
            for _ in 0..240 {
                frame(&mut app);
                if replay(&app).session.is_some() {
                    break;
                }
            }
            let r = replay(&app);
            let p = &r.session.as_ref().expect("the show").player;
            assert!(r.crash_slow() && p.time < wreck, "it begins before the crash: {} {wreck}", p.time);
            assert!((p.crash_end.unwrap() - shown).abs() <= seconds(3), "{:?} {shown}", p.crash_end);
            ends.push(p.end);
            tap(&mut app, KeyCode::Escape);
        }
        assert!(ends[2] > ends[0] + 15., "the recording goes on: {ends:?}");
        app.world_mut().resource_mut::<PostRace>().choose(Pill::Replay);
        tap(&mut app, KeyCode::Enter);
        for _ in 0..240 {
            frame(&mut app);
            if replay(&app).session.is_some() {
                break;
            }
        }
        let p = &replay(&app).session.as_ref().expect("the crash replay").player;
        assert!(p.crash_end.is_none() && p.end >= ends[2], "{} {ends:?}", p.end);
        eprintln!("slow crash: wreck={wreck:.3} shown={shown:.3} ends={ends:?}");
    });
}

/// The collision one-shots of the frames crossed forward, oldest first;
/// frames at or before `after` and after `upto` play none.
/// The touch buttons go after the original's six seconds without a touch, but
/// not from a paused replay, and each replay has those it can use.
/// An Instant Replay that is running, and the seconds since its last touch,
/// for the tests of the touch buttons.
pub(crate) fn running_replay() -> Replay {
    let mut replay = Replay::new(file::tests::race(3000, None, 1 << 30), None);
    assert!(replay.start(Kind::Instant, Origin::Race, false, &crate::camera::Views::fallback()));
    replay
}

pub(crate) fn fall_asleep(replay: &mut Replay) {
    replay.session.as_mut().unwrap().idle = INTERFACE_TIMEOUT;
}

#[test]
fn touch_buttons_follow_the_replay_and_leave_after_a_while() {
    let views = crate::camera::Views::fallback();
    let mut replay = Replay::new(file::tests::race(3000, None, 1 << 30), None);
    assert!(!replay.touch_buttons(true).awake);
    assert!(replay.start(Kind::Instant, Origin::Race, false, &views));
    let buttons = replay.touch_buttons(true);
    assert!(buttons.awake && !buttons.laps && !buttons.flashback && buttons.marks.is_none() && !buttons.save);
    replay.flashback = Some(FlashbackStatus { remaining: 2, possible: true });
    assert!(replay.touch_buttons(true).flashback);

    let session = |replay: &mut Replay, change: fn(&mut Session)| change(replay.session.as_mut().unwrap());
    session(&mut replay, |s| s.idle = INTERFACE_TIMEOUT);
    assert!(!replay.touch_buttons(true).awake);
    replay.touched();
    assert!(replay.touch_buttons(true).awake);
    session(&mut replay, |s| (s.idle, s.player.mode) = (INTERFACE_TIMEOUT, player::Mode::Pause));
    let buttons = replay.touch_buttons(true);
    assert!(buttons.awake && buttons.paused);
    // The flash of a jump-in shows no buttons.
    replay.freeze(0.);
    assert!(!replay.touch_buttons(true).awake);
    replay.finish();

    // After a race a part can be marked and saved, and Flashback is no use.
    assert!(replay.start(Kind::Full, Origin::Results, false, &views));
    let buttons = replay.touch_buttons(true);
    assert!(buttons.laps && buttons.save && buttons.marks == Some((false, false)) && !buttons.flashback);
    let buttons = replay.touch_buttons(false);
    assert!(buttons.laps && !buttons.save && buttons.marks.is_none());
    // A race from a file is saved already; a marked part of it is not.
    session(&mut replay, |s| s.origin = Origin::Saved);
    assert!(!replay.touch_buttons(true).save);
    session(&mut replay, |s| s.marks.set_end(s.player.end));
    assert!(replay.touch_buttons(true).save && replay.touch_buttons(true).marks == Some((false, true)));
}

#[test]
fn collision_shots_play_back_from_the_frames_crossed() {
    let mut r = Replay::new(stream::Stream::new(stream::Limits::default(), None), None);
    let mut encoder = Encoder::default();
    let shot = |n: u8| frame::Shot {
        car: n,
        variety: format!("hit{n}"),
        volume_db: -3.,
        pitch: 1.,
        position: [1., 2., 3.],
        group: 1,
        crashed: n == 2,
    };
    for (k, tick) in [0u64, 2, 4, 6].into_iter().enumerate() {
        let snapshot = Snapshot {
            tick,
            cars: vec![frame::tests::car(1., 0.)],
            props: None,
            touches: Vec::new(), shots: vec![shot(k as u8)],
        };
        let bytes = encoder.encode(&snapshot, r.stream.next());
        r.stream.push(tick, &bytes);
    }
    let cars = |v: Vec<frame::Shot>| v.into_iter().map(|s| s.car).collect::<Vec<_>>();
    assert_eq!(cars(r.shots_between(0, 4)), [1, 2]);
    assert_eq!(cars(r.shots_between(1, 5)), [1, 2]);
    assert_eq!(cars(r.shots_between(5, 100)), [3]);
    assert!(r.shots_between(6, 9).is_empty());
    let all = r.shots_between(0, 6);
    assert_eq!(all.iter().map(|s| s.crashed).collect::<Vec<_>>(), [false, true, false]);
    assert_eq!(all[0], shot(1));
}

/// The replayed words give the tyre driver and the gear whine what the live
/// car's words gave them: wheel positions from the pose and the anchors,
/// the gear, shift time, throttle and the driven wheels' speed.
/// Contacts carry their own tick: however a replay steps over the frames, each
/// is found once and at its tick, also those kept by the frame after the shown one.
#[test]
fn recorded_contacts_play_once_at_their_own_tick() {
    let mut r = Replay::new(stream::Stream::new(stream::Limits::default(), None), None);
    let mut encoder = Encoder::default();
    let touch = frame::tests::snapshot(5).touches[0];
    let mut last = 0;
    for tick in 1..=60 {
        if !sample_due((last > 0).then_some(last), tick) {
            continue;
        }
        let touches = (last + 1..=tick).map(|tick| frame::Touch { tick, ..touch }).collect();
        let bytes = encoder.encode(&Snapshot { touches, ..frame::tests::snapshot(tick) }, r.stream.next());
        r.stream.push(tick, &bytes);
        last = tick;
    }
    assert!(last >= 58);
    for step in 1..=7 {
        let mut played = Vec::new();
        for after in (0..last).step_by(step as usize) {
            played.extend(r.touches_between(after, (after + step).min(last)));
        }
        assert_eq!(played, (1..=last).map(|tick| frame::Touch { tick, ..touch }).collect::<Vec<_>>(), "step {step}");
    }
    assert!(r.touches_between(20, 20).is_empty());
}

#[test]
fn replayed_words_feed_the_tyre_and_whine_models() {
    let mut vehicle = vec![0u32; 0x2000 / 4];
    vehicle[0x18f0 / 4] = 2; // two driven wheels (their offsets): 2 and 3
    vehicle[0x18d8 / 4] = 0x1990 + 2 * 0x150;
    vehicle[0x18dc / 4] = 0x1990 + 3 * 0x150;
    let mut words = ReplayedWords { vehicle, physical: vec![0; 0x300 / 4] };
    let car = frame::tests::car(4., 0.5);
    words.show(&car);
    let m = car.pose.to_mat4();
    let positions = grid_tools::tyre_audio::wheel_positions(&words.vehicle, &words.physical);
    for (i, p) in positions.into_iter().enumerate() {
        let want = m.transform_point3(Vec3::from_array(car.geometry[i].anchor));
        assert!(Vec3::from_array(p).distance(want) < 1e-4, "wheel {i}: {p:?} vs {want}");
    }
    let f = |o: usize| f32::from_bits(words.physical[o / 4]);
    assert_eq!([f(0x220), f(0x224), f(0x228)], car.velocity.to_array());
    let input = grid_tools::engine_audio_whine::Input::vehicle(&words.vehicle);
    assert_eq!(input.gear, 3);
    assert_eq!(input.shift_time, car.effects.shift_time);
    assert_eq!(input.throttle, car.effects.drive_throttle);
    let speed = |k: usize| car.effects.wheels[k].radius * car.effects.wheels[k].omega;
    assert!((input.wheel_speed - (speed(2) + speed(3)) / 2.).abs() < 1e-4);
    assert_eq!(input.airborne, 0);
}

/// Backlog row 211: a replay is heard through its shot's audio camera (4139F0's view class),
/// not the live view's. `frame_camera` records the class of the car view it frames; a director
/// trackside shot records DetachedMultiCar. `Listening::camera()` prefers it while a session
/// is shown, and EndOfRace hears every view as DetachedMultiCar. No game data.
#[test]
fn a_replay_is_heard_through_its_shots_audio_camera() {
    use crate::engine_sound::{AudioMode, Listening};
    use grid_tools::audio_mix::{self, Camera};
    #[derive(Resource, Default)]
    struct Heard(Vec<Camera>);
    fn hear(listening: Listening, mut heard: ResMut<Heard>) {
        heard.0.push(listening.camera());
    }
    let mut s = stream::Stream::new(stream::Limits::default(), None);
    let mut encoder = frame::Encoder::default();
    for (n, tick) in (0..=120u64).step_by(6).enumerate() {
        assert!(s.push(tick, &encoder.encode(&frame::tests::snapshot(tick), n as u32)));
    }
    let views = crate::camera::Views::fallback();
    let mut replay = Replay::new(s, None);
    assert!(replay.start(Kind::Full, Origin::PauseMenu, false, &views));
    let session = replay.session.as_mut().unwrap();
    session.shown = Some(frame::tests::snapshot(0));
    session.camera = session.cameras.iter().position(|c| matches!(c, Choice::View(_))).unwrap();
    let Choice::View(index) = session.cameras[session.camera] else { unreachable!() };
    let expected = crate::camera::rig_audio_camera(&views.0[index].rig);
    assert_eq!(session.audio_camera, None);
    let mut app = App::new();
    app.insert_resource(replay)
        .insert_resource(crate::camera::Cameras::new(views, "chase_close", None))
        .init_resource::<Heard>()
        .add_systems(Update, (frame_camera, hear).chain());
    app.world_mut().spawn((crate::ViewerCamera, Transform::default()));
    app.update();
    let shown = |app: &App| app.world().resource::<Replay>().session.as_ref().unwrap().audio_camera;
    assert_eq!(shown(&app), Some(expected));
    assert_eq!(app.world().resource::<Heard>().0.last(), Some(&expected));
    // A director trackside shot (set by `frame_camera`'s director branch) wins over the live view.
    let mut only_hear = App::new();
    let mut replay = app.world_mut().remove_resource::<Replay>().unwrap();
    replay.session.as_mut().unwrap().audio_camera = Some(Camera::DetachedMultiCar);
    let cameras = app.world_mut().remove_resource::<crate::camera::Cameras>().unwrap();
    let live = cameras.audio_camera();
    only_hear.insert_resource(replay).insert_resource(cameras).init_resource::<Heard>().add_systems(Update, hear);
    only_hear.update();
    assert_eq!(only_hear.world().resource::<Heard>().0.last(), Some(&Camera::DetachedMultiCar));
    // Without a session the live view is heard; EndOfRace hears it as DetachedMultiCar.
    only_hear.world_mut().resource_mut::<Replay>().session = None;
    only_hear.update();
    assert_eq!(only_hear.world().resource::<Heard>().0.last(), Some(&live));
    let mut mix = audio_mix::ModeMix::default();
    mix.set(audio_mix::END_OF_RACE);
    only_hear.insert_resource(AudioMode(std::sync::Mutex::new(mix)));
    only_hear.update();
    assert_eq!(only_hear.world().resource::<Heard>().0.last(), Some(&Camera::DetachedMultiCar));
}
