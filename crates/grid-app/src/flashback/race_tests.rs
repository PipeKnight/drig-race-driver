//! Whole-race Flashback checks (docs/FLASHBACK.md): after a jump-in to tick T
//! the race with the same inputs equals, tick for tick, the race that never
//! flashed back; the count and the rules of the original.
use super::*;
use crate::pause_menu::race_tests::{big_stack, digest, keys, race_app_on, race_app_with, run_to, tap, ticks};
use crate::replay::race_tests::{frame, replay, with_replay};
use crate::replay::seconds;
use crate::{Driving, pause_menu::PauseMenu};
use grid_tools::route::{CIRCUITS, DONINGTON};

/// The race harness with replays and Flashback (recorder and checkpoints
/// after each tick, the jump-in after the replay controls).
fn with_flashback(app: App, route: &str) -> App {
    let mut app = with_replay(app, route);
    app.insert_resource(Flashback::new(Manager::new(rules::star_level(0.606), 2, false)))
        .init_resource::<Inputs>()
        .init_resource::<crate::race_hud::HudState>()
        .add_systems(
            Update,
            (
                crate::race_hud::tick.after(crate::drive_tick),
                capture
                    .after(crate::race_hud::tick)
                    .after(crate::replay::record)
                    .after(crate::drift_event::tick),
                watch
                    .after(crate::pause_menu::update)
                    .before(crate::drive_tick),
                update
                    .after(crate::replay::control)
                    .before(crate::pause_menu::update),
            ),
        );
    app
}

/// Above this speed (m/s) the scripted driver lifts off. The keys weave blindly
/// into walls; flat out, the least change of the physics could end a run in a
/// wreck, and with it the race, before its last tick.
const LIFT_OFF: f32 = 18.;

/// The player's keys for tick `n`: throttle, weaving, a brake now and then.
/// They depend on the tick and the state alone, so a restored race gets them again.
fn keys_for(app: &mut App, n: u64) {
    let speed = app.world().resource::<Driving>().runtime.state.car.owner.vehicle[0x1648 / 4];
    let mut k = keys(app);
    let set = |k: &mut ButtonInput<KeyCode>, key, on: bool| {
        if on {
            k.press(key);
        } else {
            k.release(key);
        }
    };
    set(&mut k, KeyCode::KeyW, f32::from_bits(speed) <= LIFT_OFF);
    set(&mut k, KeyCode::KeyD, (n / 50).is_multiple_of(4));
    set(&mut k, KeyCode::KeyA, (n / 50) % 4 == 2);
    set(&mut k, KeyCode::KeyS, n % 300 >= 250 && n % 300 < 270);
}

fn release(app: &mut App) {
    for key in [KeyCode::KeyW, KeyCode::KeyA, KeyCode::KeyD, KeyCode::KeyS] {
        keys(app).release(key);
    }
}

/// One frame with the keys of the next tick.
fn drive_frame(app: &mut App) {
    let n = ticks(app) + 1;
    keys_for(app, n);
    frame(app);
}

/// [`drive_frame`] in a loop that needs the race to go on. A race that ended
/// (a wrecked player, F1675) never ticks again: fail instead of waiting.
fn drive_on(app: &mut App, idle: &mut u32) {
    let before = ticks(app);
    drive_frame(app);
    *idle = if ticks(app) > before { 0 } else { *idle + 1 };
    assert!(*idle < 600, "the race stopped at tick {before}");
}

fn state(app: &App) -> (Vec<u64>, String) {
    let (cars, mut rest) = digest(app);
    rest.push_str(&format!(" hud={:?}", app.world().resource::<crate::race_hud::HudState>()));
    if let Some(d) = app.world().get_resource::<crate::drift_event::DriftEvent>() {
        rest.push_str(&format!(" drift={:?}", d.checkpoint()));
    }
    if let Some(o) = app.world().resource::<crate::Driving>().opponents.as_ref() {
        rest.push_str(&format!(" flags={:?} yellow={} splits={:?}", o.flags, o.yellow_flag, o.split_times));
    }
    (cars, rest)
}

/// Pause-menu Reset Vehicle (Escape, Button3, confirm).
fn menu_reset(app: &mut App) {
    release(app);
    tap(app, KeyCode::Escape);
    tap(app, KeyCode::ControlLeft);
    tap(app, KeyCode::Enter);
    assert!(!app.world().resource::<PauseMenu>().open);
}

fn flashback(app: &App) -> &Flashback {
    app.world().resource::<Flashback>()
}

/// Jump In (F12), then the frames that run the ticks again; returns the
/// jump-in tick.
fn jump_in(app: &mut App) -> u64 {
    keys(app).press(KeyCode::F12);
    frame(app);
    keys(app).release(KeyCode::F12);
    assert!(matches!(flashback(app).stage, Stage::Flash { index: 0, .. }));
    // Each frame runs at least one tick again (then stops at RUN_BUDGET of
    // real time), so the ticks to run bound the frames; a frame count would
    // depend on the machine's load.
    let bound = flashback(app)
        .pending
        .map_or(0, |p| p.target.saturating_sub(p.base));
    let mut frames = 0;
    while flashback(app).restoring() {
        frame(app);
        frames += 1;
        assert!(frames <= bound, "{frames} frames for {bound} ticks to run again");
    }
    let r = replay(app);
    let target = r.stream.tick(r.stream.frames().end - 1);
    assert_eq!(ticks(app), target);
    target
}

/// Waits through `flashback_flash1..3` and `replay_jump_in`; nothing ticks
/// until the race resumes (in the harness the resume frame also ticks, with
/// the keys of that tick).
fn transition(app: &mut App) -> usize {
    let tick = ticks(app);
    let mut frames = 0;
    while flashback(app).stage != Stage::Idle {
        keys_for(app, tick + 1);
        frame(app);
        frames += 1;
        assert!(frames < 400, "transition ends");
        if flashback(app).stage != Stage::Idle {
            assert_eq!(ticks(app), tick);
        }
    }
    frames
}

struct Case {
    route: &'static str,
    models: &'static [&'static str],
    laps: u32,
    drift: bool,
    reset_at: Option<u64>,
}

fn app_for(case: &Case) -> App {
    let mut route = grid_tools::route::Route::new(case.route).unwrap();
    if case.drift {
        route = route.with_drift_flags();
    }
    let mut app = with_flashback(race_app_on(route.clone(), case.models, case.laps, false), case.route);
    if case.drift {
        let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
        let root = std::path::Path::new(&root);
        let settings = grid_tools::drift::Settings::load(root).unwrap();
        let flags = grid_tools::drift::close_drift_flags(root, &route).unwrap();
        app.insert_resource(crate::drift_event::DriftEvent::battle(
            settings,
            flags,
            crate::pause_menu::race_tests::OPPONENTS + 1,
            case.laps,
            1,
        ))
        .add_systems(Update, crate::drift_event::tick.after(crate::drive_tick));
    }
    app
}

/// Drives `app` to tick `end` with [`keys_for`], doing the case's menu reset.
fn run(app: &mut App, case: &Case, end: u64, mut each: impl FnMut(&App)) {
    let mut idle = 0;
    while ticks(app) < end {
        if case.reset_at == Some(ticks(app)) {
            // The confirming frame resets, then ticks.
            menu_reset(app);
            each(app);
        }
        drive_on(app, &mut idle);
        each(app);
    }
}

fn check(case: &Case) {
    // Donington resets during the countdown. Rewind to a point after the
    // restarted car has reached rolling contact and accumulated dirt.
    let checks_dirt = case.route == DONINGTON;
    let now = if checks_dirt { 1700 } else { 900 };
    let end = now + if checks_dirt { 200 } else { 400 };
    // Reference: the same inputs, never flashed back.
    let mut reference = app_for(case);
    let mut expected: Vec<Option<(Vec<u64>, String)>> = vec![None; end as usize + 1];
    run(&mut reference, case, end, |app| {
        expected[ticks(app) as usize] = Some(state(app));
    });
    drop(reference);

    let mut app = app_for(case);
    run(&mut app, case, now, |_| {});
    assert_eq!(Some(state(&app)), expected[now as usize]);
    // Even a short fixture that never reaches a sector must discard future
    // player and opponent crossings when the checkpoint is restored.
    if let Some(field) = &mut app.world_mut().resource_mut::<Driving>().opponents {
        field.split_times.record(0, seconds(now));
        field.split_times.record(1, seconds(now));
    }
    let checkpoints = flashback(&app).checkpoint_ticks();
    let packed = flashback(&app).checkpoint_packed_bytes();
    eprintln!(
        "flashback_packed route={} stored_unpacked_bytes={packed:?}",
        case.route
    );
    // The Instant Replay key in the race, 1.4 s of rewind, then Jump In.
    release(&mut app);
    tap(&mut app, KeyCode::Enter);
    assert!(replay(&app).session.is_some());
    keys(&mut app).press(KeyCode::F2);
    for _ in 0..20 {
        frame(&mut app);
    }
    keys(&mut app).release(KeyCode::F2);
    frame(&mut app);
    let time = replay(&app).session.as_ref().unwrap().player.time;
    assert_eq!(replay(&app).flashback.map(|f| f.possible), Some(true));
    // The frame at or before the replay time [D 0x93DDA0]; the stream is cut
    // there.
    let target = jump_in(&mut app);
    assert!(target < now && seconds(target) <= time + 1e-9, "{target} {time}");
    assert!(seconds(target + 3) > time, "{target} {time}");
    assert!(app.world().resource::<Driving>().paused);
    assert_eq!(flashback(&app).manager.remaining(), 3);
    eprintln!(
        "flashback route={} models={:?} drift={} now={now} target={target} checkpoints={checkpoints:?}",
        case.route, case.models, case.drift
    );
    if let Some(reset) = case.reset_at {
        assert!(checkpoints.contains(&reset), "a checkpoint after the menu reset");
        assert!(target > reset);
    }
    // Exactly the state the race had at that tick.
    assert_eq!(Some(state(&app)), expected[target as usize], "restored at {target}");
    assert!(app.world().resource::<crate::race_hud::HudState>().odometer > 0.);
    if checks_dirt {
        let dirt = app.world().resource::<Driving>().runtime.dirt();
        assert!(dirt > 0., "no Donington dirt at restored tick {target}");
        eprintln!("flashback_dirt tick={target} amount={dirt}");
    }
    let frames = transition(&mut app);
    assert!((180..=190).contains(&frames), "3 x 1 s and 2 frames: {frames}");
    assert!(replay(&app).session.is_none());
    assert!(!app.world().resource::<Driving>().paused);
    assert!(ticks(&app) <= target + 1);
    assert_eq!(Some(state(&app)), expected[ticks(&app) as usize]);
    // The same inputs again: every tick equals the race that never flashed back.
    let mut idle = 0;
    while ticks(&app) < end {
        drive_on(&mut app, &mut idle);
        let t = ticks(&app);
        assert_eq!(Some(state(&app)), expected[t as usize], "tick {t} after the jump-in to {target}");
    }
    // Recording went on after the cut.
    let r = replay(&app);
    assert_eq!(r.stream.tick(r.stream.frames().end - 1), end);
}

/// A Flashback resumes the race tick for tick on circuit `i` of `CIRCUITS`.
fn resumes_on_circuit(i: usize) {
    let route = CIRCUITS[i];
    big_stack(move || {
        // Both cars in every field; the player's alternates.
        let models: &[&str] = if i.is_multiple_of(2) { &["lac", "bmw"] } else { &["bmw", "lac"] };
        check(&Case {
            route,
            models,
            laps: 2,
            drift: false,
            // A pause-menu car reset between the checkpoint and the frame.
            reset_at: (route == DONINGTON).then_some(160),
        });
    });
}

// One test per circuit, so the circuits run in parallel: as one loop this was the
// workspace's longest test (93 s). A new circuit fails this until it gets its test.
const _: () = assert!(CIRCUITS.len() == 11, "add a_flashback_resumes_the_race_on_* for the new circuit");
macro_rules! resumes_on {
    ($($name:ident = $i:literal),* $(,)?) => {$(
        #[test]
        #[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS / GRID_BODY_EVENT_PARAMETERS / GRID_DEFORMATION_PARAMETERS"]
        fn $name() {
            resumes_on_circuit($i);
        }
    )*};
}
resumes_on!(
    a_flashback_resumes_the_race_on_donington = 0,
    a_flashback_resumes_the_race_on_nurburgring = 1,
    a_flashback_resumes_the_race_on_istanbul_park = 2,
    a_flashback_resumes_the_race_on_long_beach = 3,
    a_flashback_resumes_the_race_on_jarama = 4,
    a_flashback_resumes_the_race_on_yokohama = 5,
    a_flashback_resumes_the_race_on_spa = 6,
    a_flashback_resumes_the_race_on_milan = 7,
    a_flashback_resumes_the_race_on_shibuya = 8,
    a_flashback_resumes_the_race_on_san_francisco = 9,
    a_flashback_resumes_the_race_on_le_mans = 10,
);

/// The race manager takes a wreck off the track once the player is far away
/// (0x401CB0). A Flashback to before that puts it back where it stood; it goes
/// again at the same tick, and Restart Race has it on the grid.
#[test]
#[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS / GRID_BODY_EVENT_PARAMETERS / GRID_DEFORMATION_PARAMETERS"]
fn a_flashback_brings_back_a_wreck_taken_off_the_track() {
    big_stack(|| {
        const WRECK: usize = 1;
        let route = DONINGTON;
        let hidden = |app: &App| {
            app.world().resource::<Driving>().opponents.as_ref().unwrap().multi.hidden(WRECK)
        };
        let place = |app: &App| {
            let p = app.world().resource::<Driving>().pose_of(WRECK).unwrap();
            [p[12], p[13], p[14]]
        };
        // The player's car drives itself away from a rival that never starts.
        let start = || {
            let on = grid_tools::route::Route::new(route).unwrap();
            let mut app = with_flashback(race_app_on(on, &["lac", "bmw"], 2, true), route);
            let mut driving = app.world_mut().resource_mut::<Driving>();
            assert!(driving.opponents.as_mut().unwrap().multi.cars[WRECK].disqualify());
            app
        };
        let mut reference = start();
        let mut expected = std::collections::BTreeMap::new();
        let mut idle = 0;
        // Where the wreck is at each tick: it stands, but its springs may move
        // the last bit of its height.
        let mut stood = std::collections::BTreeMap::new();
        loop {
            stood.insert(ticks(&reference), place(&reference));
            drive_on(&mut reference, &mut idle);
            expected.insert(ticks(&reference), state(&reference));
            if hidden(&reference) {
                break;
            }
            assert!(ticks(&reference) < 4000, "the wreck stays");
        }
        let gone = ticks(&reference);
        let player = reference.world().resource::<Driving>().runtime.pose();
        let last = stood.values().next_back().unwrap();
        let away = (player[12] - last[0]).hypot(player[14] - last[2]);
        eprintln!("wreck_removed tick={gone} straight={away:.0}");
        assert!(away > 125. && place(&reference)[0] > 40_000.);
        let (now, end) = (gone + 40, gone + 160);
        while ticks(&reference) < end {
            drive_on(&mut reference, &mut idle);
            expected.insert(ticks(&reference), state(&reference));
        }
        let field = reference.world().resource::<Driving>().opponents.as_ref().unwrap();
        assert_eq!(field.standings.status(WRECK), grid_tools::race::Status::Out(grid_tools::race::Out::Disqualified));
        drop(reference);

        let mut app = start();
        while ticks(&app) < now {
            drive_on(&mut app, &mut idle);
        }
        assert!(hidden(&app));
        release(&mut app);
        tap(&mut app, KeyCode::Enter);
        keys(&mut app).press(KeyCode::F2);
        for _ in 0..20 {
            frame(&mut app);
        }
        keys(&mut app).release(KeyCode::F2);
        frame(&mut app);
        let target = jump_in(&mut app);
        assert!(target < gone, "{target} {gone}");
        assert!(!hidden(&app));
        assert_eq!(place(&app), stood[&target], "back where it stood");
        assert_eq!(state(&app), expected[&target]);
        transition(&mut app);
        while ticks(&app) < end {
            drive_on(&mut app, &mut idle);
            let t = ticks(&app);
            assert_eq!(hidden(&app), t >= gone, "tick {t}");
            assert_eq!(state(&app), expected[&t], "tick {t}");
        }
        crate::drive_tick::restart(&mut app.world_mut().resource_mut::<Driving>(), None);
        assert!(!hidden(&app) && place(&app)[0] < 40_000., "on the grid again");
    });
}

#[test]
#[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS / GRID_BODY_EVENT_PARAMETERS / GRID_DEFORMATION_PARAMETERS"]
fn a_flashback_in_a_drift_battle_restores_the_scores() {
    big_stack(|| {
        check(&Case {
            route: "tracks/usa/long_beach/route_1",
            models: &["bmw"],
            laps: 1,
            drift: true,
            reset_at: None,
        });
    });
}

#[test]
#[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS / GRID_BODY_EVENT_PARAMETERS / GRID_DEFORMATION_PARAMETERS"]
fn four_flashbacks_at_normal_then_none() {
    big_stack(|| {
        let mut app = with_flashback(race_app_with(DONINGTON, &["lac", "bmw"], 2, false), DONINGTON);
        assert_eq!(flashback(&app).manager.maximum, 4);
        let to = |app: &mut App, end: u64| {
            run_to(app, end, drive_frame);
            release(app);
        };
        to(&mut app, 800);
        // At the event time: pause, scrub forward to the live end (a scrub
        // stops there; playing would loop), Jump In refused.
        tap(&mut app, KeyCode::Enter);
        tap(&mut app, KeyCode::F1);
        keys(&mut app).press(KeyCode::F3);
        for _ in 0..700 {
            frame(&mut app);
        }
        keys(&mut app).release(KeyCode::F3);
        frame(&mut app);
        let s = replay(&app).session.as_ref().unwrap();
        assert!(s.player.end - s.player.time < rules::EVENT_GUARD);
        assert_eq!(replay(&app).flashback.map(|f| f.possible), Some(false));
        tap(&mut app, KeyCode::F12);
        assert_eq!(flashback(&app).stage, Stage::Idle);
        assert_eq!(flashback(&app).manager.used, 0);
        tap(&mut app, KeyCode::Escape);
        assert!(replay(&app).session.is_none());
        for used in 1..=4 {
            to(&mut app, 800);
            if used == 2 {
                // From the pause menu's Instant Replay: the menu closes.
                tap(&mut app, KeyCode::Escape);
                tap(&mut app, KeyCode::ArrowDown);
                tap(&mut app, KeyCode::Enter);
                assert!(app.world().resource::<PauseMenu>().open);
            } else {
                tap(&mut app, KeyCode::Enter);
            }
            assert!(replay(&app).session.is_some());
            let target = jump_in(&mut app);
            assert_eq!(flashback(&app).manager.used, used);
            assert!(target < 800 - 600);
            transition(&mut app);
            assert!(!app.world().resource::<PauseMenu>().open);
            assert!(!app.world().resource::<Driving>().paused);
        }
        // None left: the replay goes on, Jump In does nothing.
        to(&mut app, 800);
        tap(&mut app, KeyCode::Enter);
        assert_eq!(replay(&app).flashback.map(|f| (f.remaining, f.possible)), Some((0, false)));
        tap(&mut app, KeyCode::F12);
        assert!(replay(&app).session.is_some());
        assert_eq!(flashback(&app).stage, Stage::Idle);
        assert_eq!(ticks(&app), 800);
        tap(&mut app, KeyCode::Escape);
        // Restart Race gives them back: the race reset reloads the set-up
        // manager from the data store [D 0x59B1B0 -> 0x65B2C0 -> 0x6AA260].
        tap(&mut app, KeyCode::KeyR);
        drive_frame(&mut app);
        assert_eq!(flashback(&app).manager, flashback(&app).published);
        assert_eq!(flashback(&app).manager.remaining(), 4);
    });
}

