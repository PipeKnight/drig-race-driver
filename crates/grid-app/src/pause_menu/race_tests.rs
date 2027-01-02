//! Whole-race checks with the shared world, the AI field and the race
//! manager: the menu's pause is bit-identical and Restart Race resets all of it.
use super::*;
use crate::{Driving, Opponents, input, time_trial};
use std::path::Path;

pub(crate) const OPPONENTS: usize = 3;

/// A 2-lap race at Donington like `settings/race.ini`, player at the back.
fn race_app() -> App {
    race_app_with(grid_tools::route::DONINGTON, &["lac"], 2, false)
}

/// A race on `route` with `OPPONENTS` AI cars; car models cycle through
/// `models` (car 0, the player, takes the first), player at the back.
/// `autopilot`: the ported AI drives the player's car too.
pub(crate) fn race_app_with(route: &str, models: &[&str], laps: u32, autopilot: bool) -> App {
    race_app_on(grid_tools::route::Route::new(route).unwrap(), models, laps, autopilot)
}

/// [`race_app_with`] on a prepared `route` (a drift event's
/// `Route::with_drift_flags`).
pub(crate) fn race_app_on(route: grid_tools::route::Route, models: &[&str], laps: u32, autopilot: bool) -> App {
    use grid_tools::ai_driver::{AiData, AiDriver, Line, Parameters};
    use grid_tools::car::Car;
    let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
    let root = Path::new(&root);
    let read = |name| grid_formats::game_fs::read(std::env::var_os(name).unwrap()).unwrap();
    let table = read("GRID_CONTACT_DIRECTIONS");
    let events = Some(
        grid_tools::body_impact_parameters::read(&read("GRID_BODY_EVENT_PARAMETERS")).unwrap(),
    );
    let deformation = Some(
        grid_tools::deformation_parameters::read(&read("GRID_DEFORMATION_PARAMETERS")).unwrap(),
    );
    let field: Vec<Car> = (0..=OPPONENTS)
        .map(|i| Car::new(models[i % models.len()]).unwrap())
        .collect();
    let car = field[0].clone();
    let player = OPPONENTS;
    let slots: Vec<String> = std::iter::once(player)
        .chain((0..=OPPONENTS).filter(|&i| i != player))
        .map(|i| format!("slot_{i:02}"))
        .collect();
    let entries: Vec<(&str, &Car)> = slots.iter().map(String::as_str).zip(&field).collect();
    let mut runtime =
        grid_tools::source_vehicle::Runtime::load(root, &route, &car, &slots[0], 200679).unwrap();
    runtime.body_events = events;
    runtime.enable_lap_timing(root).unwrap();
    // As the app (main.rs): the player's own track gets the boundary sheet,
    // deformation and dynamic props. The shared world ticks this runtime as
    // car 0, so without them the player alone could pass the boundary walls.
    let mut geometry = runtime.prepare_body_geometry(root, &table).unwrap();
    if let Some((limit, bulk)) = &deformation {
        runtime.enable_deformation(root, &mut geometry).unwrap();
        runtime
            .register_deformation_callbacks(*limit, bulk.clone(), 1)
            .unwrap();
    }
    runtime.enable_dynamic_props(root).unwrap();
    let mut multi = grid_tools::source_vehicle::multi::MultiRuntime::load_deforming_on(
        root,
        &route,
        &entries,
        &table,
        events,
        deformation,
    )
    .unwrap();
    multi.enable_dynamic_props(root).unwrap();
    let ai = AiData::load(root, route.path(), "touring", car.stem()).unwrap();
    let car_ai: Vec<AiData> = field[1..]
        .iter()
        .map(|m| AiData::load(root, route.path(), "touring", m.stem()).unwrap())
        .collect();
    let settings = grid_tools::ai_pacing::Settings::default();
    let drivers = (0..OPPONENTS)
        .map(|i| {
            AiDriver::new(
                Parameters::new(&car_ai[i], settings.difficulty, |_| 1.).unwrap(),
                crate::ai_seed::RaceSeed::pinned().driver(i),
            )
        })
        .collect();
    let pilot = autopilot.then(|| {
        AiDriver::new(
            Parameters::new(&ai, settings.difficulty, |_| 1.).unwrap(),
            0x5eed,
        )
    });
    let start = {
        let gate = &grid_tools::lap_progress::load_route(root, &route)
            .unwrap()
            .progress
            .gates[0];
        std::array::from_fn(|k| (gate.left[k] + gate.right[k]) * 0.5)
    };
    let positions: Vec<[f32; 3]> = std::iter::once(&runtime)
        .chain(multi.cars.iter().skip(1))
        .map(|c| {
            let p = c.pose();
            [p[12], p[13], p[14]]
        })
        .collect();
    let standings = grid_tools::race::Standings::new(&ai.line, laps, start, &positions);
    let pacing = grid_tools::ai_pacing::Field::new(
        grid_tools::ai_pacing::Data::load(root, &settings).unwrap(),
        settings.clone(),
        &ai.line,
        laps,
        start,
        &positions,
        0,
        vec![1.; OPPONENTS + 1],
        0x5eed,
    );
    let flags =
        grid_tools::race_flags::RaceFlags::load(root, false, &ai.line, positions.len()).unwrap();
    let opponents = Opponents {
        traffic: None,
        online: None,
        multi,
        drivers,
        ai_seed: crate::ai_seed::RaceSeed::pinned(),
        car_ai,
        ai,
        standings,
        names: (0..=OPPONENTS).map(|i| format!("car {i}")).collect(),
        autopilot: pilot,
        after_finish: None,
        throttles: vec![0.; OPPONENTS],
        pacing,
        ai_messages: Vec::new(),
        flags: Some(flags),
        yellow_flag: false,
        split_times: Default::default(),
    };
    let mut trial =
        time_trial::Trial::new(laps, grid_tools::time_trial::Mode::Events, false).unwrap();
    trial.race = true;
    trial.state = grid_tools::time_trial::State::new(
        laps,
        f64::from(grid_tools::source_vehicle::DELTA),
        crate::START_SEQUENCE_SECONDS,
    )
    .unwrap();
    let mut app = App::new();
    app.add_message::<AppExit>()
        .insert_resource(ButtonInput::<KeyCode>::default())
        .insert_resource(trial)
        .insert_resource(Driving {
            shown: Default::default(),
            runtime,
            geometry: Some(geometry),
            paused: false,
            failure: None,
            notices: Vec::new(),
            scripted_ticks: None,
            scripted: Default::default(),
            handbrake_from: None,
            last_controls: None,
            segment: 0,
            started: std::time::Instant::now(),
            opponents: Some(opponents),
            auto_reset: Default::default(),
            reset_line: Some(Line::load(root, route.path()).unwrap()),
            reset_tracker: grid_tools::source_vehicle::player_reset::ResetLine::load(root, &route)
                .unwrap(),
        })
        .insert_resource(input::Actions::new(
            input::ActionMap::keyboard(),
            input::Pads::Off,
        ))
        .init_resource::<ShiftQueue>()
        .insert_resource(PauseMenu::new(
            Variant::FreeRace,
            false,
            true,
            Options::default(),
        ))
        .insert_resource(crate::post_race::PostRace::new(Variant::FreeRace))
        .add_systems(
            Update,
            (
                input::sample,
                crate::post_race::update,
                update,
                crate::drive_actions,
                crate::drive_tick,
            )
                .chain(),
        );
    app
}

/// FNV-1a over every car's vehicle and physical words (as grid-opponent-race
/// prints), display dirt, and the lap, event clock, race, props and race manager records.
pub(crate) fn digest(app: &App) -> (Vec<u64>, String) {
    let d = app.world().resource::<Driving>();
    let o = d.opponents.as_ref().unwrap();
    let cars = std::iter::once(&d.runtime)
        .chain(o.multi.cars.iter().skip(1))
        .map(|c| {
            let owner = &c.state.car.owner;
            let mut hash = 0xcbf2_9ce4_8422_2325u64;
            for word in owner
                .vehicle
                .iter()
                .chain(&owner.physical)
                .copied()
                .chain([c.dirt().to_bits()])
            {
                hash = (hash ^ u64::from(word)).wrapping_mul(0x100_0000_01b3);
            }
            hash
        })
        .collect();
    let props = o.multi.dynamic_props().unwrap();
    let rest = format!(
        "ticks={} {} lap={:?} trial={:?} standings={:?} props={} contacts={} retired={:?} pacing={:?} throttles={:?}",
        d.runtime.ticks,
        o.multi.ticks,
        d.runtime.lap,
        app.world().resource::<time_trial::Trial>().state,
        o.standings.classification(&o.names),
        props.events.len(),
        o.multi.last_car_contacts,
        (0..=OPPONENTS)
            .map(|i| o.multi.retirement(i).is_some())
            .collect::<Vec<_>>(),
        o.pacing.log,
        o.throttles,
    );
    (cars, rest)
}

pub(crate) fn ticks(app: &App) -> u64 {
    app.world().resource::<Driving>().runtime.ticks
}

pub(crate) fn keys(app: &mut App) -> Mut<'_, ButtonInput<KeyCode>> {
    app.world_mut().resource_mut::<ButtonInput<KeyCode>>()
}

/// One menu key press and release (two frames).
pub(crate) fn tap(app: &mut App, key: KeyCode) {
    keys(app).press(key);
    app.update();
    keys(app).release(key);
    app.update();
}

/// Runs `step` until the player's tick count reaches `end`. A race that ended
/// (a wrecked player) never ticks again: this fails with the tick instead of
/// waiting for the test gate's time limit (row 543).
pub(crate) fn run_to(app: &mut App, end: u64, mut step: impl FnMut(&mut App)) {
    let mut idle = 0;
    while ticks(app) < end {
        let before = ticks(app);
        step(app);
        idle = if ticks(app) > before { 0 } else { idle + 1 };
        assert!(idle < 1000, "the race stopped at tick {before}, before {end}");
    }
}

/// Hold W (throttle) and D (right) until the player's tick count.
pub(crate) fn drive_to(app: &mut App, target: u64) {
    keys(app).press(KeyCode::KeyW);
    keys(app).press(KeyCode::KeyD);
    while ticks(app) < target {
        assert!(advance(app), "wrecked at tick {}", ticks(app));
    }
    assert_eq!(ticks(app), target);
}

/// Update until the player's tick count moves. False when it stops for good:
/// a wrecked player (terminal damage) is no longer ticked, which used to hang
/// the loops above. The player has the boundary walls since F403.
pub(crate) fn advance(app: &mut App) -> bool {
    for _ in 0..1000 {
        let before = ticks(app);
        app.update();
        if ticks(app) != before {
            return true;
        }
    }
    let d = app.world().resource::<Driving>();
    assert!(d.failure.is_none(), "{:?}", d.failure);
    assert!(
        d.runtime.wrecked(),
        "the player stopped ticking without terminal damage"
    );
    false
}

/// Whether the race's sounds count it as stopped
/// (`engine_sound::Listening::stopped`).
pub(crate) fn sounds_stopped(app: &mut App) -> bool {
    use bevy::ecs::system::RunSystemOnce;
    fn stopped(driving: Res<Driving>, listening: crate::engine_sound::Listening) -> bool {
        listening.stopped(&driving)
    }
    app.world_mut().run_system_once(stopped).unwrap()
}

/// Terminal damage retires the player (Wrecked), but the cars drive on until
/// the wreck screen opens. Then the race freezes with the others estimated, and
/// its sounds stop with it (row 95; until then they held their last level). The terminal-damage word (vehicle +0xD234, `wrecked`: 3 a wheel,
/// 5 the engine) is set directly.
#[test]
#[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS / GRID_BODY_EVENT_PARAMETERS / GRID_DEFORMATION_PARAMETERS"]
fn a_wreck_freezes_the_race_and_its_sounds_when_its_screen_opens() {
    use crate::post_race::Stage;
    use crate::replay::race_tests::frame;
    use grid_tools::race::{Out, Status};
    big_stack(|| {
        for status in [3, 5] {
            let mut app = race_app();
            app.insert_resource(Time::<Real>::default());
            keys(&mut app).press(KeyCode::KeyW);
            run_to(&mut app, 400, frame);
            assert!(!sounds_stopped(&mut app));
            app.world_mut().resource_mut::<Driving>().runtime.state.car.owner.vehicle[0xd234 / 4] = status;
            let places = |app: &App| {
                let d = app.world().resource::<Driving>();
                let cars = d.opponents.as_ref().unwrap().multi.cars.iter().skip(1);
                std::iter::once(&d.runtime).chain(cars).map(|c| Vec3::from_slice(&c.pose()[12..15])).collect::<Vec<_>>()
            };
            let (hit, at) = (ticks(&app), places(&app));
            let mut n = 0;
            while post(&app).stage == Stage::Hidden {
                assert!(!sounds_stopped(&mut app), "frame {n}: the cars still drive (status {status})");
                frame(&mut app);
                n += 1;
                assert!(n < 400, "no wreck screen (status {status})");
                let o = app.world().resource::<Driving>().opponents.as_ref().unwrap();
                assert_eq!(o.standings.status(0), Status::Out(Out::Wrecked), "status {status}");
                assert_eq!(o.standings.over(), post(&app).stage == Stage::Wreck);
            }
            // The two transitions and a second at rest, at most two more until then.
            assert!((170..=310).contains(&n), "{n} frames");
            let moved: Vec<f32> = places(&app).iter().zip(&at).map(|(a, b)| a.distance(*b)).collect();
            eprintln!("wreck status={status} frames={n} ticks={} moved={moved:?}", ticks(&app) - hit);
            assert!(ticks(&app) > hit + 150 && moved.iter().all(|m| *m > 5.), "{moved:?}");
            let o = app.world().resource::<Driving>().opponents.as_ref().unwrap();
            for car in 1..o.standings.len() {
                assert_ne!(o.standings.status(car), Status::Racing, "car {car} is classified");
            }
            assert!(sounds_stopped(&mut app));
            let stopped = ticks(&app);
            for _ in 0..30 {
                frame(&mut app);
            }
            assert_eq!(ticks(&app), stopped, "the race is frozen");
        }
    });
}

#[test]
#[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS / GRID_BODY_EVENT_PARAMETERS / GRID_DEFORMATION_PARAMETERS"]
fn derby_disqualification_closes_the_field_before_the_next_tick() {
    use crate::demolition_event::{DemolitionEvent, tick};
    use crate::post_race::{Cell, Stage};
    use grid_tools::race::{Out, Status};
    big_stack(|| {
        for route in [grid_tools::route::DETROIT_STADIUM, grid_tools::route::DETROIT_STADIUM_SHORT] {
            let mut app = race_app_with(route, &["stk"], 2, false);
            app.world_mut().resource_mut::<crate::post_race::PostRace>().results_mode =
                crate::post_race::ResultsMode::RaceDayField;
            app.insert_resource(DemolitionEvent::new(Default::default(), OPPONENTS + 1))
                .add_systems(Update, tick.after(crate::drive_tick));
            drive_to(&mut app, 400);
            {
                let mut d = app.world_mut().resource_mut::<Driving>();
                let field = &mut d.opponents.as_mut().unwrap().standings;
                field.retire(1, Out::Disqualified);
                assert_eq!(field.status(2), Status::Racing);
                // PlayerReset's flipped-car trigger is covered in grid-tools.
                assert!(d.runtime.disqualify());
            }
            app.update();
            let frozen = digest(&app);
            let d = app.world().resource::<Driving>();
            let field = &d.opponents.as_ref().unwrap().standings;
            assert!(field.over(), "{route}");
            assert_eq!(field.status(0), Status::Out(Out::Disqualified));
            assert_eq!(field.status(1), Status::Out(Out::Disqualified));
            assert_eq!(field.status(2), Status::Estimated);
            assert_eq!(field.finished(0), None);
            for _ in 0..20 {
                app.update();
            }
            assert_eq!(post(&app).stage, Stage::Results);
            assert_eq!(digest(&app), frozen);
            assert!(sounds_stopped(&mut app));
            let rows = results(&app);
            let player = rows.iter().find(|row| row.car == 0).unwrap();
            assert!(matches!(player.time, Cell::Out(Out::Disqualified, _)));
            assert!(!player.estimated);
            tap(&mut app, KeyCode::ArrowLeft);
            tap(&mut app, KeyCode::Enter);
            tap(&mut app, KeyCode::Enter);
            let d = app.world().resource::<Driving>();
            assert_eq!(d.segment, 1);
            assert!(!d.runtime.disqualified());
            assert!(!d.opponents.as_ref().unwrap().standings.over());
            assert_eq!(post(&app).stage, Stage::Hidden);
            assert!(!sounds_stopped(&mut app));
        }
    });
}

#[test]
#[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS / GRID_BODY_EVENT_PARAMETERS / GRID_DEFORMATION_PARAMETERS"]
fn solo_retirement_holds_the_clock_without_a_finish_and_restart_releases_it() {
    use crate::post_race::{Cell, Stage};
    use grid_tools::lap_progress::Event;
    big_stack(|| {
        let mut app = race_app();
        app.world_mut().resource_mut::<Driving>().opponents = None;
        app.world_mut().resource_mut::<time_trial::Trial>().race = false;
        drive_to(&mut app, 400);
        tap(&mut app, KeyCode::Escape);
        let paused = ticks(&app);
        // An accepted lap before retirement must remain visible, without
        // turning the incomplete two-lap attempt into a finish.
        {
            let trial = &mut app.world_mut().resource_mut::<time_trial::Trial>();
            trial.state = grid_tools::time_trial::State::new(2, 0.1, 0.).unwrap();
            trial.state.finish_tick(1, &[Event::Started { when: 0. }]).unwrap();
            trial.state.finish_tick(2, &[Event::Finished(grid_tools::time_trial::Completed {
                number: 1, seconds: 0.18, sectors: vec![Some(0.18)], valid: true, missed_gate: None,
            })]).unwrap();
        }
        tap(&mut app, KeyCode::ArrowUp);
        tap(&mut app, KeyCode::Enter);
        tap(&mut app, KeyCode::Enter);
        assert_eq!(post(&app).stage, Stage::Results);
        for _ in 0..20 {
            app.update();
        }
        assert_eq!(ticks(&app), paused);
        assert!(sounds_stopped(&mut app));
        let trial = app.world().resource::<time_trial::Trial>();
        assert!(!trial.finished() && !trial.driving());
        assert_eq!(trial.state.completed_laps(), 1);
        let rows = results(&app);
        assert_eq!(rows[0].time, Cell::Out(grid_tools::race::Out::Retired, 1));
        assert_eq!(rows[0].best, Some((0.18, 1)));
        tap(&mut app, KeyCode::ArrowLeft);
        tap(&mut app, KeyCode::Enter);
        tap(&mut app, KeyCode::Enter);
        assert_eq!(post(&app).stage, Stage::Hidden);
        assert_eq!(app.world().resource::<Driving>().segment, 1);
        assert!(ticks(&app) > 0 && ticks(&app) < paused);
        assert_eq!(app.world().resource::<time_trial::Trial>().state.completed_laps(), 0);
        assert!(!sounds_stopped(&mut app));
    });
}

pub(crate) fn big_stack(f: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new()
        .stack_size(256 * 1024 * 1024)
        .spawn(f)
        .unwrap()
        .join()
        .unwrap();
}

#[test]
#[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS / GRID_BODY_EVENT_PARAMETERS / GRID_DEFORMATION_PARAMETERS"]
fn pause_menu_freezes_the_race_and_resumes_bit_identically() {
    big_stack(|| {
        const PAUSE_AT: u64 = 300;
        const END: u64 = 600;
        let mut straight = race_app();
        drive_to(&mut straight, END);
        let expected = digest(&straight);

        let mut paused = race_app();
        drive_to(&mut paused, PAUSE_AT);
        let before = digest(&paused);
        keys(&mut paused).release(KeyCode::KeyD);
        tap(&mut paused, KeyCode::Escape);
        assert!(paused.world().resource::<PauseMenu>().open);
        assert!(paused.world().resource::<Driving>().paused);
        // Browse the menu: Options > Sound Setup, change and undo the effects
        // volume, back out; throttle held, many frames.
        for key in [KeyCode::ArrowDown; 3] {
            tap(&mut paused, key);
        }
        tap(&mut paused, KeyCode::Enter);
        tap(&mut paused, KeyCode::Enter);
        tap(&mut paused, KeyCode::ArrowLeft);
        assert_eq!(paused.world().resource::<PauseMenu>().values.effects, 90);
        tap(&mut paused, KeyCode::ControlLeft);
        assert_eq!(paused.world().resource::<PauseMenu>().values.effects, 100);
        for _ in 0..50 {
            paused.update();
        }
        tap(&mut paused, KeyCode::Escape);
        tap(&mut paused, KeyCode::Escape);
        for key in [KeyCode::ArrowUp; 3] {
            tap(&mut paused, key);
        }
        assert_eq!(paused.world().resource::<PauseMenu>().screen, Screen::Main);
        assert!(paused.world().resource::<PauseMenu>().open);
        // Nothing moved while the menu was open.
        assert_eq!(digest(&paused), before);
        assert_eq!(ticks(&paused), PAUSE_AT);
        // Continue, with the steering held as before.
        keys(&mut paused).press(KeyCode::KeyD);
        keys(&mut paused).press(KeyCode::Enter);
        paused.update();
        keys(&mut paused).release(KeyCode::Enter);
        assert!(!paused.world().resource::<PauseMenu>().open);
        assert_eq!(ticks(&paused), PAUSE_AT + 1);
        drive_to(&mut paused, END);
        assert_eq!(digest(&paused), expected);
    });
}

/// The way to steer chosen in a race steers it, and after Restart Race too.
#[test]
#[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS / GRID_BODY_EVENT_PARAMETERS / GRID_DEFORMATION_PARAMETERS"]
fn a_new_way_to_steer_by_touch_outlasts_a_restart() {
    use crate::touch_controls::tests::{choose, give_pages, steers};
    big_stack(|| {
        let mut app = race_app();
        give_pages(&mut app, input::Settings::default());
        app.update();
        steers(&mut app, "tilt");
        for (way, name) in input::TouchSteering::ALL.into_iter().rev() {
            choose(&mut app, |input| input.touch_steering = Some(way));
            steers(&mut app, name);
            app.world_mut().resource_scope(|world, mut driving: Mut<Driving>| {
                crate::restart(&mut driving, Some(&mut world.resource_mut::<time_trial::Trial>()));
            });
            app.update();
            assert!(ticks(&app) < 3, "restarted");
            steers(&mut app, &format!("{name} after a restart"));
        }
    });
}

#[test]
#[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS / GRID_BODY_EVENT_PARAMETERS / GRID_DEFORMATION_PARAMETERS"]
fn restart_race_resets_cars_damage_ai_timing_and_props() {
    big_stack(|| {
        const RUN: u64 = 900;
        let start = digest(&race_app());

        let mut app = race_app();
        assert_eq!(digest(&app), start);
        // A first attempt flat out and straight on from the back of the grid:
        // into the field and off at the first corner.
        keys(&mut app).press(KeyCode::KeyW);
        let mut car_contacts = 0;
        // Wrecked at the first corner is the expected end of this attempt.
        while ticks(&app) < 2 * RUN && advance(&mut app) {
            car_contacts += app
                .world()
                .resource::<Driving>()
                .opponents
                .as_ref()
                .unwrap()
                .multi
                .last_car_contacts;
        }
        {
            let d = app.world().resource::<Driving>();
            let o = d.opponents.as_ref().unwrap();
            let damage = |v: &[u32]| {
                [0, 4, 8, 0x10, 0x14, 0x28, 0x2c, 0x30, 0x34].map(|k| v[(0xcdf0 + k) / 4])
            };
            let pristine = damage(&start_vehicle());
            let damaged = damage(&d.runtime.state.car.owner.vehicle) != pristine;
            let props = o.multi.dynamic_props().unwrap().events.len();
            eprintln!(
                "restart_before damage_changed={damaged} props={props} car_contacts={car_contacts} lap={:?}",
                d.runtime.lap.as_ref().map(|l| l.lap_number())
            );
            // The attempt really left damage, contacts or broken props behind.
            assert!(damaged || props > 0 || car_contacts > 0);
            assert!(d.runtime.dirt() > 0.);
            assert!(o.flags.as_ref().unwrap().raised().0);
            assert_ne!(digest(&app), start);
        }
        keys(&mut app).release(KeyCode::KeyW);
        keys(&mut app).release(KeyCode::KeyD);
        tap(&mut app, KeyCode::Escape);
        tap(&mut app, KeyCode::ArrowDown);
        tap(&mut app, KeyCode::ArrowDown);
        tap(&mut app, KeyCode::Enter);
        assert_eq!(
            app.world().resource::<PauseMenu>().screen,
            Screen::Confirm(Confirm::Restart)
        );
        // Yes is the default answer. It starts `restart_darken`: 0.1 s of
        // real time with the menu still up and the race still paused.
        let t0 = std::time::Instant::now();
        let mut real = Time::<bevy::time::Real>::new(t0);
        real.update_with_instant(t0);
        app.insert_resource(real);
        keys(&mut app).press(KeyCode::Enter);
        app.update();
        keys(&mut app).release(KeyCode::Enter);
        {
            let d = app.world().resource::<Driving>();
            let menu = app.world().resource::<PauseMenu>();
            assert!(menu.open && menu.veil() == 0.);
            assert!(d.paused);
            assert_eq!(d.segment, 0);
        }
        app.world_mut()
            .resource_mut::<Time<bevy::time::Real>>()
            .update_with_instant(t0 + std::time::Duration::from_millis(120));
        app.update();
        app.world_mut().remove_resource::<Time<bevy::time::Real>>();
        {
            let d = app.world().resource::<Driving>();
            assert!(!app.world().resource::<PauseMenu>().open);
            assert!(!d.paused);
            assert_eq!(d.segment, 1);
            assert!(d.notices.is_empty() && d.failure.is_none());
            // The restart frame's own tick already ran (one countdown tick).
            assert_eq!(d.runtime.ticks, 1);
            let o = d.opponents.as_ref().unwrap();
            assert_eq!(d.runtime.dirt(), 0.);
            assert!(o.multi.cars.iter().skip(1).all(|car| car.dirt() == 0.));
            assert_eq!(o.flags.as_ref().unwrap().raised(), (false, false));
            assert!(!o.yellow_flag);
        }
        // A fresh race given the same input: one frame without keys, then
        // throttle and steering held.
        let mut fresh = race_app();
        fresh.update();
        assert_eq!(digest(&app), digest(&fresh));
        // And the restarted race replays the fresh one exactly.
        drive_to(&mut app, RUN);
        drive_to(&mut fresh, RUN);
        assert_eq!(digest(&app), digest(&fresh));
        let raised = |app: &App| {
            app.world()
                .resource::<Driving>()
                .opponents
                .as_ref()
                .unwrap()
                .flags
                .as_ref()
                .unwrap()
                .raised()
        };
        assert_eq!(raised(&app), (true, false));
        assert_eq!(raised(&app), raised(&fresh));

        // A pinned base survives the restart (above: replayed exactly); a
        // player race's base is drawn anew, as for a new race (crate::ai_seed).
        // The race manager follows the base with its conveyor and mistakes.
        let manager = |app: &App| app.world().resource::<Driving>().opponents.as_ref().unwrap().pacing.seed();
        assert_eq!(manager(&app), crate::ai_seed::PINNED);
        let seed = |app: &App| app.world().resource::<Driving>().opponents.as_ref().unwrap().ai_seed;
        assert_eq!(seed(&app), crate::ai_seed::RaceSeed::pinned());
        let restart = |app: &mut App| {
            app.world_mut().resource_scope(|world, mut driving: Mut<Driving>| {
                let mut trial = world.resource_mut::<time_trial::Trial>();
                crate::restart(&mut driving, Some(&mut trial));
            })
        };
        let race = crate::ai_seed::RaceSeed::choose(None, false, || 1);
        app.world_mut().resource_mut::<Driving>().opponents.as_mut().unwrap().ai_seed = race;
        let bases: std::collections::BTreeSet<u32> = (0..4)
            .map(|_| {
                restart(&mut app);
                let s = seed(&app);
                assert_eq!(s.source, crate::ai_seed::Source::Race);
                assert_eq!(manager(&app), s.base);
                s.base
            })
            .collect();
        assert!(bases.len() == 4 && !bases.contains(&1), "{bases:x?}");
    });
}

/// Pause menu, Reset Vehicle (Button3, the Ctrl keys), Yes: the reset job
/// runs in the interactive drive tick as the auto trigger's does (row 43,
/// docs/RESET_AND_RESPAWN_RESEARCH.md 6). Throttle held through the fade is
/// ignored until the placement, the car lands at rest on the tracker line
/// at its own trackpos (the race clock is past the early window), stays out
/// of car-to-car collisions for the tail and then collides again.
/// The R key restarts a race, but not one in the career's Pro Mode.
#[test]
#[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS / GRID_BODY_EVENT_PARAMETERS / GRID_DEFORMATION_PARAMETERS"]
fn the_restart_key_is_dead_in_pro_mode() {
    big_stack(|| {
        let mut app = race_app();
        drive_to(&mut app, 300);
        app.world_mut().resource_mut::<PauseMenu>().pro_mode = true;
        tap(&mut app, KeyCode::KeyR);
        assert!(app.world().resource::<Driving>().runtime.ticks >= 300);
        // This harness does not expire the key's edge by itself.
        keys(&mut app).clear_just_pressed(KeyCode::KeyR);
        app.world_mut().resource_mut::<PauseMenu>().pro_mode = false;
        tap(&mut app, KeyCode::KeyR);
        assert!(app.world().resource::<Driving>().runtime.ticks < 300);
    });
}

#[test]
#[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS / GRID_BODY_EVENT_PARAMETERS / GRID_DEFORMATION_PARAMETERS"]
fn pause_menu_reset_vehicle_runs_the_reset_job() {
    use grid_tools::source_vehicle::{Controls, DELTA};
    use grid_world::reset_lines::{FADE, MIDPOINT, TAIL};
    big_stack(|| {
        let mut app = race_app();
        app.update();
        drive_to(&mut app, 1500);
        keys(&mut app).release(KeyCode::KeyW);
        keys(&mut app).release(KeyCode::KeyD);
        tap(&mut app, KeyCode::Escape);
        tap(&mut app, KeyCode::ControlLeft);
        assert_eq!(
            app.world().resource::<PauseMenu>().screen,
            Screen::Confirm(Confirm::ResetCar)
        );
        let before = ticks(&app);
        keys(&mut app).press(KeyCode::Enter);
        app.update();
        keys(&mut app).release(KeyCode::Enter);
        assert!(!app.world().resource::<PauseMenu>().open);
        // Full throttle through the whole job.
        keys(&mut app).press(KeyCode::KeyW);
        let (mut started, mut placed, mut ended) = (None, None, None);
        let mut darkest = 0f32;
        while ended.is_none() {
            assert!(advance(&mut app));
            let tick = ticks(&app);
            assert!(tick < before + 600, "the job did not end");
            let d = app.world().resource::<Driving>();
            let ghost = d.opponents.as_ref().unwrap().multi.ghost(0);
            darkest = darkest.max(d.auto_reset.darkness());
            match d.auto_reset.job {
                Some(job) => {
                    // The job starts after the tick that saw the request,
                    // whose input was still the player's.
                    let first = *started.get_or_insert(tick) == tick;
                    if job.controls_off() {
                        if !first {
                            assert_eq!(d.last_controls, Some(Controls::default()), "tick {tick}");
                        }
                        assert!(!ghost);
                    } else {
                        placed.get_or_insert(tick);
                        assert!(ghost, "tick {tick}");
                    }
                }
                None if started.is_some() => {
                    ended = Some(tick);
                    assert!(!ghost);
                }
                None => {}
            }
            if placed == Some(tick) {
                let p = d.runtime.pose();
                let line = &d.reset_tracker.as_ref().unwrap().line;
                let target = d.auto_reset.job.unwrap().target;
                let (point, _) = line.point_at(target);
                let off = [p[12] - point[0], p[14] - point[2]];
                eprintln!(
                    "menu_reset placed tick={tick} target={target:.1} offset={off:?} up={:.3}",
                    p[5]
                );
                // Upright, on the line point (overlap retries step back at
                // most 19 m along it).
                assert!(p[5] > 0.95);
                assert!(off[0].hypot(off[1]) < 20.);
            }
        }
        let [started, placed, ended] = [started.unwrap(), placed.unwrap(), ended.unwrap()];
        let place_ticks = ((FADE - MIDPOINT) / DELTA) as u64;
        let job_ticks = ((FADE + TAIL) / DELTA) as u64;
        eprintln!(
            "menu_reset before={before} started={started} placed={placed} ended={ended} darkest={darkest:.3}"
        );
        assert!(started <= before + 2);
        assert!((place_ticks..=place_ticks + 2).contains(&(placed - started)));
        assert!(ended - started >= job_ticks - 1);
        assert!(darkest > 0.95);
        // Back under the player's control: the held throttle drives off.
        for _ in 0..120 {
            assert!(advance(&mut app));
        }
        let d = app.world().resource::<Driving>();
        let v = d.runtime.velocity();
        assert!(v[0].hypot(v[2]) > 5., "{v:?}");
    });
}

/// The player's vehicle words at the grid, for the damage report.
fn start_vehicle() -> Vec<u32> {
    let app = race_app();
    app.world()
        .resource::<Driving>()
        .runtime
        .state
        .car
        .owner
        .vehicle
        .to_vec()
}

fn post(app: &App) -> &crate::post_race::PostRace {
    app.world().resource::<crate::post_race::PostRace>()
}

fn results(app: &App) -> Vec<crate::post_race::Row> {
    crate::post_race::table(
        app.world().resource::<Driving>(),
        Some(app.world().resource::<time_trial::Trial>()),
    )
}

// One test per circuit, so the circuits run in parallel (as one loop: 43 s).
macro_rules! retire_on {
    ($($name:ident: $route:ident, $models:expr);* $(;)?) => {$(
        #[test]
        #[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS / GRID_BODY_EVENT_PARAMETERS / GRID_DEFORMATION_PARAMETERS"]
        fn $name() {
            retire_from_race_shows_the_results(grid_tools::route::$route, $models);
        }
    )*};
}
retire_on!(
    retire_from_race_shows_the_results_on_donington: DONINGTON, &["lac"];
    retire_from_race_shows_the_results_on_nurburgring: NURBURGRING, &["bmw"];
    retire_from_race_shows_the_results_on_istanbul_park: ISTANBUL_PARK, &["lac", "bmw"];
    // Jarama route 1 finishes at a later gate (docs/JARAMA.md).
    retire_from_race_shows_the_results_on_jarama: JARAMA, &["lac"];
    // Yokohama: the first Japanese track, a 2.0 s start (docs/YOKOHAMA.md).
    retire_from_race_shows_the_results_on_yokohama: YOKOHAMA, &["bmw", "lac"];
    // Spa: the 7.0 km Grand Prix circuit (docs/SPA.md).
    retire_from_race_shows_the_results_on_spa: SPA, &["lac"];
    // The street circuits (docs/STREET_CIRCUITS.md).
    retire_from_race_shows_the_results_on_milan: MILAN, &["lac"];
    retire_from_race_shows_the_results_on_shibuya: SHIBUYA, &["bmw"];
    retire_from_race_shows_the_results_on_san_francisco: SAN_FRANCISCO, &["lac"];
    // Circuit de la Sarthe: 13.6 km, 20 grid slots (docs/LE_MANS.md).
    retire_from_race_shows_the_results_on_le_mans: LE_MANS, &["lac"];
);

fn retire_from_race_shows_the_results(route: &'static str, models: &'static [&'static str]) {
    use crate::post_race::{Cell, Stage};
    use grid_tools::race::{Out, Status};
    big_stack(move || {
        let mut app = race_app_with(route, models, 2, false);
        keys(&mut app).press(KeyCode::KeyW);
        run_to(&mut app, 500, App::update);
        keys(&mut app).release(KeyCode::KeyW);
        tap(&mut app, KeyCode::Escape);
        // Up wraps to the last button, Retire from Race; Yes by default.
        tap(&mut app, KeyCode::ArrowUp);
        tap(&mut app, KeyCode::Enter);
        tap(&mut app, KeyCode::Enter);
        assert_eq!(post(&app).stage, Stage::Results, "{route}");
        assert!(!app.world().resource::<PauseMenu>().open);
        {
            let d = app.world().resource::<Driving>();
            let o = d.opponents.as_ref().unwrap();
            assert!(o.standings.over(), "{route}");
            assert_eq!(o.standings.status(0), Status::Out(Out::Retired));
        }
        let rows = results(&app);
        eprintln!("retire_results route={route} rows={rows:?}");
        assert_eq!(rows.len(), OPPONENTS + 1);
        assert_eq!(
            rows.iter().map(|r| r.position).collect::<Vec<_>>(),
            (1..=OPPONENTS + 1).collect::<Vec<_>>()
        );
        let player = rows.iter().find(|r| r.car == 0).unwrap();
        assert!(matches!(player.time, Cell::Out(Out::Retired, _)));
        // Every opponent racing on was estimated (the human did not finish).
        for r in rows.iter().filter(|r| r.car != 0) {
            assert!(r.estimated || matches!(r.time, Cell::Out(..)), "{route} {r:?}");
        }
        let vehicles: Vec<&str> = rows.iter().map(|r| r.vehicle.as_str()).collect();
        if models.contains(&"bmw") {
            assert!(vehicles.iter().any(|v| v.contains("BMW")), "{vehicles:?}");
        }
        // The race is frozen behind the results, and so are its sounds
        // (backlog row 95).
        let frozen = digest(&app);
        for _ in 0..20 {
            app.update();
        }
        assert_eq!(digest(&app), frozen);
        assert!(sounds_stopped(&mut app), "{route}");
        // Restart Race (the fourth pill) after its confirmation.
        for _ in 0..3 {
            tap(&mut app, KeyCode::ArrowRight);
        }
        tap(&mut app, KeyCode::Enter);
        keys(&mut app).press(KeyCode::Enter);
        app.update();
        keys(&mut app).release(KeyCode::Enter);
        assert_eq!(post(&app).stage, Stage::Hidden);
        let d = app.world().resource::<Driving>();
        assert_eq!((d.segment, d.runtime.ticks), (1, 1), "{route}");
        assert!(!d.opponents.as_ref().unwrap().standings.over());
    });
}

#[test]
#[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS / GRID_BODY_EVENT_PARAMETERS / GRID_DEFORMATION_PARAMETERS"]
fn generic_pause_retirement_fades_without_advancing_or_starting_replay() {
    use crate::post_race::{PostRace, ResultsMode, Stage};
    use crate::replay::{Kind, Replay, race_tests::with_replay};
    use crate::transition::Fade;
    use grid_tools::route::DONINGTON;

    big_stack(|| {
        let run = |tick, recording, overlay| {
            let mut app = race_app();
            if recording {
                app = with_replay(app, DONINGTON);
            }
            app.world_mut().resource_mut::<PostRace>().results_mode = ResultsMode::RaceDay;
            if overlay {
                app.insert_resource(Fade::clear());
            }
            keys(&mut app).press(KeyCode::KeyW);
            run_to(&mut app, tick, App::update);
            keys(&mut app).release(KeyCode::KeyW);
            tap(&mut app, KeyCode::Escape);
            tap(&mut app, KeyCode::ArrowUp);
            tap(&mut app, KeyCode::Enter);
            let held_tick = ticks(&app);
            let held_world = digest(&app);
            let window = |app: &App| {
                app.world().get_resource::<Replay>().and_then(|replay| replay.window(Kind::Full))
            };
            let recorded = window(&app);
            assert_eq!(recorded.is_some(), recording);
            tap(&mut app, KeyCode::Enter);
            if overlay {
                assert_eq!(post(&app).stage, Stage::Hidden);
                app.world_mut().resource_mut::<Fade>().advance_exact(0.5);
                tap(&mut app, KeyCode::Escape);
                tap(&mut app, KeyCode::KeyR);
                // This harness inserts ButtonInput without Bevy's input plugin,
                // which normally expires the direct restart edge each frame.
                keys(&mut app).clear_just_pressed(KeyCode::KeyR);
                tap(&mut app, KeyCode::Enter);
                assert_eq!(post(&app).stage, Stage::Hidden);
                assert_eq!(digest(&app), held_world);
                assert_eq!(window(&app), recorded);
                app.world_mut().resource_mut::<Fade>().advance_exact(0.5);
                app.update();
                let fade = app.world().resource::<Fade>();
                assert_eq!(fade.alpha(), 1.);
                assert!(!fade.done());
                assert!(fade.next().is_none());
                app.world_mut().resource_mut::<Fade>().advance_exact(1.);
                app.update();
                assert_eq!(app.world().resource::<Fade>().alpha(), 0.);
            }
            assert_eq!(post(&app).stage, Stage::Results);
            assert_eq!(ticks(&app), held_tick);
            assert_eq!(window(&app), recorded);
            assert!(!app.world().get_resource::<Replay>().is_some_and(Replay::owns_input));
            (held_tick, results(&app), digest(&app))
        };
        for (tick, recording) in [(0, false), (30, true), (500, true)] {
            assert_eq!(run(tick, recording, true), run(tick, recording, false));
        }
    });
}

#[test]
#[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS / GRID_BODY_EVENT_PARAMETERS / GRID_DEFORMATION_PARAMETERS"]
fn a_finished_race_goes_through_stats_to_classified_results() {
    big_stack(|| finish_one_lap(grid_tools::route::DONINGTON));
}

/// Jarama route 1 finishes at gate 67 of its progress file; lap timing re-indexes
/// it so the finish is gate 0 (docs/JARAMA.md).
#[test]
#[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS / GRID_BODY_EVENT_PARAMETERS / GRID_DEFORMATION_PARAMETERS"]
fn a_race_finishing_at_a_later_gate_is_classified() {
    // The autopilot was wrecked at turn 1 in F497 (FIDELITY_BACKLOG row 89);
    // on main at F662 it takes it at about 55 m/s at 0.63 steering and
    // finishes (the fixing change was not bisected).
    big_stack(|| finish_one_lap(grid_tools::route::JARAMA));
}

/// One lap with the ported AI driving the player's car, then the stats and the
/// classified results.
fn finish_one_lap(route: &str) {
    use crate::post_race::{Cell, Stage};
    let mut app = race_app_with(route, &["lac"], 1, true);
    app.world_mut().resource_mut::<crate::post_race::PostRace>().finish_replay = true;
    while post(&app).stage == Stage::Hidden {
        app.update();
        assert!(ticks(&app) < 12_000, "no finish");
        // A wrecked player ends the race; the wreck screen waits for real
        // time, so fail here instead of updating forever.
        let d = app.world().resource::<Driving>();
        assert!(
            d.runtime.terminal_wheel().is_none(),
            "player wrecked at tick {}",
            d.runtime.ticks
        );
    }
    assert_eq!(post(&app).stage, Stage::Stats);
    assert!(app.world().resource::<time_trial::Trial>().finished());
    let rows = results(&app);
    let player = rows.iter().find(|r| r.car == 0).unwrap().clone();
    let view = post(&app).view(&rows, &Labels::default());
    eprintln!(
        "finish_stats tick={} position={} best={:?} title={}",
        ticks(&app),
        player.position,
        player.best,
        view.title
    );
    assert!(player.best.is_some());
    assert!(view.title.starts_with("post_race_stats_position"));
    // With no replay recording, Stats stays under the quick fade until black.
    use crate::transition::Fade;
    app.insert_resource(Fade::clear());
    tap(&mut app, KeyCode::Enter);
    assert_eq!(post(&app).stage, Stage::Stats);
    app.world_mut().resource_mut::<Fade>().advance_exact(0.25);
    app.update();
    assert_eq!(post(&app).stage, Stage::Stats);
    app.world_mut().resource_mut::<Fade>().advance_exact(0.25);
    app.update();
    assert_eq!(post(&app).stage, Stage::Results);
    assert_eq!(app.world().resource::<Fade>().alpha(), 1.);
    assert!(!app.world().resource::<Fade>().done());
    let d = app.world().resource::<Driving>();
    assert!(d.opponents.as_ref().unwrap().standings.over());
    // The marshal flags ran in the app: green at the start, chequered on the
    // last lap (row 47).
    let flags = d.opponents.as_ref().unwrap().flags.as_ref().unwrap();
    assert_eq!(flags.raised(), (true, true));
    let rows = results(&app);
    eprintln!("finish_results rows={rows:?}");
    assert_eq!(rows.len(), OPPONENTS + 1);
    // Times rise down the table: the winner's total, then growing gaps.
    let mut last = 0.;
    for (i, r) in rows.iter().enumerate() {
        match r.time {
            Cell::Total(t) => assert!(i == 0 && t > 60.),
            Cell::Gap(g) => {
                assert!(i > 0 && g >= last, "{r:?}");
                last = g;
            }
            Cell::Out(..) | Cell::Running => {}
        }
    }
    assert!(matches!(rows[0].time, Cell::Total(_)));
}

#[test]
#[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS / GRID_BODY_EVENT_PARAMETERS / GRID_DEFORMATION_PARAMETERS"]
fn a_drift_battle_is_scored_banked_and_classified_by_drift_points() {
    use crate::drift_event::DriftEvent;
    use crate::post_race::{Cell, Stage};
    big_stack(|| {
        // One lap of the Long Beach drift circuit (route_1), BMW field, the
        // ported AI driving the player's car, as settings/drift-battle.ini.
        let route = "tracks/usa/long_beach/route_1";
        let drift_route = grid_tools::route::Route::new(route).unwrap().with_drift_flags();
        let mut app = race_app_on(drift_route.clone(), &["bmw"], 1, true);
        let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
        let root = Path::new(&root);
        let settings = grid_tools::drift::Settings::load(root).unwrap();
        let flags = grid_tools::drift::close_drift_flags(root, &drift_route).unwrap();
        assert!(!flags.is_empty());
        app.insert_resource(DriftEvent::battle(settings, flags, OPPONENTS + 1, 1, 1))
            .add_systems(Update, crate::drift_event::tick.after(crate::drive_tick));
        app.world_mut()
            .resource_mut::<crate::post_race::PostRace>()
            .drift = true;
        let mut fastest = 0f32;
        let mut largest_angle = 0f32;
        while post(&app).stage == Stage::Hidden {
            app.update();
            let e = &app.world().resource::<DriftEvent>().entries[0];
            fastest = fastest.max(e.detector.speed_mph);
            largest_angle = largest_angle.max(e.detector.angle);
            assert!(ticks(&app) < 12_000, "no finish");
        }
        assert_eq!(post(&app).stage, Stage::Stats);
        // The player's entry was banked at its finish (0x65F250).
        let event = app.world().resource::<DriftEvent>();
        let player = &event.entries[0];
        let board = event.board().unwrap();
        eprintln!(
            "drift_finish tick={} fastest_mph={fastest} largest_angle={largest_angle} score={} drifts={} board={board:?}",
            ticks(&app),
            player.score(),
            player.scorer.drifts
        );
        assert!(player.done && !player.estimated);
        assert!(fastest > 50., "the detector sees the car's speed");
        assert_eq!(board.total, player.score());
        let view = post(&app).view_with(&[], &Labels::default(), Some(&board));
        assert_eq!(view.title, "post_race_stats_drift_total_title");
        // Continue: the race is ended; every entry is banked.
        tap(&mut app, KeyCode::Enter);
        assert_eq!(post(&app).stage, Stage::Scoreboard);
        tap(&mut app, KeyCode::Enter);
        assert_eq!(post(&app).stage, Stage::Results);
        let d = app.world().resource::<Driving>();
        let o = d.opponents.as_ref().unwrap();
        assert!(o.standings.over());
        let event = app.world().resource::<DriftEvent>();
        assert!(event.entries.iter().all(|e| e.done));
        let rows = event.results(Some(&o.standings), results(&app));
        eprintln!("drift_results rows={rows:?}");
        assert_eq!(rows.len(), OPPONENTS + 1);
        assert_eq!(
            rows.iter().map(|r| r.position).collect::<Vec<_>>(),
            (1..=OPPONENTS + 1).collect::<Vec<_>>()
        );
        let scores: Vec<i64> = rows.iter().map(|r| r.score.unwrap()).collect();
        assert!(scores.windows(2).all(|w| w[0] >= w[1]), "{scores:?}");
        for r in &rows {
            assert_eq!(r.score.unwrap(), event.entries[r.car].score());
            assert!(!matches!(r.time, Cell::Running));
        }
        // Equal scores keep the race order.
        let order = o.standings.order();
        for w in rows.windows(2) {
            if w[0].score.unwrap() == w[1].score.unwrap() {
                let at = |car| order.iter().position(|&c| c == car).unwrap();
                assert!(at(w[0].car) < at(w[1].car));
            }
        }
    });
}

#[test]
#[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS / GRID_BODY_EVENT_PARAMETERS / GRID_DEFORMATION_PARAMETERS"]
fn a_handbrake_turn_in_the_bmw_scores_drift_points() {
    use crate::drift_event::DriftEvent;
    big_stack(|| {
        let route = "tracks/usa/long_beach/route_1";
        let mut app = race_app_with(route, &["bmw"], 2, false);
        let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
        let root = Path::new(&root);
        let settings = grid_tools::drift::Settings::load(root).unwrap();
        app.insert_resource(DriftEvent::battle(settings, Vec::new(), OPPONENTS + 1, 2, 1))
            .add_systems(Update, crate::drift_event::tick.after(crate::drive_tick));
        let entry = |app: &App| app.world().resource::<DriftEvent>().entries[0].clone();
        // A wrecked car stops ticking: fail instead of waiting forever.
        let step = |app: &mut App| assert!(advance(app), "wrecked at tick {}", ticks(app));
        // Flat out after the countdown, then a handbrake turn to the right
        // held on the throttle, before the first wall (about tick 800 flat
        // out, now that the player has the boundary sheet as in the app).
        keys(&mut app).press(KeyCode::KeyW);
        while ticks(&app) < 600 {
            step(&mut app);
        }
        let mut most = (0f32, 0f32, false);
        for (hold, keys_down) in [
            (40, &[KeyCode::KeyW, KeyCode::KeyD, KeyCode::Space][..]),
            (150, &[KeyCode::KeyW, KeyCode::KeyD][..]),
        ] {
            for k in [KeyCode::KeyD, KeyCode::Space] {
                keys(&mut app).release(k);
            }
            for &k in keys_down {
                keys(&mut app).press(k);
            }
            let end = ticks(&app) + hold;
            while ticks(&app) < end {
                step(&mut app);
                let e = entry(&app);
                most = (
                    most.0.max(e.detector.angle),
                    most.1.max(e.detector.speed_mph),
                    most.2 || e.detector.drifting,
                );
            }
        }
        let e = entry(&app);
        eprintln!(
            "handbrake_turn largest_angle={} fastest_mph={} drifted={} display={} total={} combo={} rating={} drifts={}",
            most.0, most.1, most.2, e.scorer.display, e.scorer.total, e.scorer.combo, e.scorer.rating, e.scorer.drifts
        );
        assert!(most.2, "the BMW slides past 15 degrees above 50 mph");
        // The scorer counts the slide. From 108 mph this open-loop turn ends
        // in a spin, which banks nothing; banked drift scores are covered by
        // the autopiloted Drift Battle tests. (Before F403 the player passed
        // through the boundary wall here and slid out at 27 degrees.)
        assert_eq!(e.scorer.drifts, 1);
    });
}

/// A time-limited Le Mans race (race type 3, docs/LE_MANS.md): nobody finishes
/// at the line, the race ends for every car at the limit, the stats follow and
/// the results rank by progress with the race clock (24 h of day in the limit). The limit is 40 s here, the career's 720 s.
#[test]
#[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS / GRID_BODY_EVENT_PARAMETERS / GRID_DEFORMATION_PARAMETERS"]
fn a_time_limited_le_mans_race_ends_at_the_limit_and_ranks_by_progress() {
    use crate::le_mans_event::LeMansEvent;
    use crate::post_race::{Cell, Stage};
    use grid_tools::time_of_day::{Mode, Timeline};
    const LIMIT: f64 = 40.;
    big_stack(|| {
        let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
        let root = Path::new(&root);
        let route = grid_tools::route::Route::new(grid_tools::route::LE_MANS).unwrap();
        let mut app = race_app_with(route.path(), &["lac"], 8, true);
        {
            let mut d = app.world_mut().resource_mut::<Driving>();
            let o = d.opponents.as_mut().unwrap();
            o.standings = o.standings.clone().with_time_limit(LIMIT);
        }
        app.world_mut().resource_mut::<time_trial::Trial>().state =
            grid_tools::time_trial::State::new(
                99,
                f64::from(grid_tools::source_vehicle::DELTA),
                crate::START_SEQUENCE_SECONDS,
            )
            .unwrap()
            .with_time_limit(LIMIT)
            .unwrap();
        let schema = grid_formats::game_fs::read(root.join("database/schema.bin")).unwrap();
        let data = grid_formats::game_fs::read(root.join("database/database.bin")).unwrap();
        let db = grid_formats::database::read(&schema, &data).unwrap();
        let lac = grid_tools::series::lemans_class(&db, &grid_tools::car::Car::new("lac").unwrap())
            .unwrap();
        app.insert_resource(LeMansEvent::new(
            Some(LIMIT),
            Mode::Timeline,
            vec![lac; OPPONENTS + 1],
            Timeline::load(root, &route).unwrap(),
        ))
        .insert_resource(crate::vehicle_lights::State::new(Mode::Timeline, OPPONENTS + 1, None))
        .add_systems(Update, crate::le_mans_event::tick.after(crate::drive_tick));
        while post(&app).stage == Stage::Hidden {
            app.update();
            assert!(ticks(&app) < 4_000, "no end at the time limit");
        }
        assert_eq!(post(&app).stage, Stage::Stats);
        let d = app.world().resource::<Driving>();
        let s = &d.opponents.as_ref().unwrap().standings;
        assert!(s.over());
        // Every car still racing is classified with the limit as its time; a
        // car may be out (an AI recovery can wreck it within the limit).
        let out = |car| matches!(s.status(car), grid_tools::race::Status::Out(_));
        for car in 0..=OPPONENTS {
            if !out(car) {
                assert_eq!(s.finished(car), Some(LIMIT), "car {car} {:?}", s.status(car));
            }
        }
        assert!((0..=OPPONENTS).any(|car| !out(car)));
        // 40 s of a 40 s limit is the whole day: back to 15:00.
        let event = app.world().resource::<LeMansEvent>();
        assert_eq!(grid_tools::time_of_day::clock_text(event.time_of_day), "15:00:00");
        let rows = event.results(Some(s), results(&app));
        eprintln!("le_mans_results rows={rows:?}");
        assert_eq!(rows.len(), OPPONENTS + 1);
        let mut last = f64::INFINITY;
        for (i, r) in rows.iter().enumerate() {
            assert_eq!(r.position, i + 1);
            if out(r.car) {
                assert!(matches!(r.time, Cell::Out(..)), "{r:?}");
            } else {
                assert_eq!(r.time, Cell::Total(grid_tools::time_of_day::DAY_SECONDS));
            }
            let progress = s.progress(r.car);
            assert!(progress <= last);
            last = progress;
        }
        let view = post(&app).view(&rows, &Labels::default());
        eprintln!("le_mans_stats title={}", view.title);
        tap(&mut app, KeyCode::Enter);
        assert_eq!(post(&app).stage, Stage::Results);
        let view = post(&app).view(&rows, &Labels::default());
        // The results list formats totals like the original (0x908860: hundredths).
        assert_eq!(view.table[1][2], "1440:00.00");
    });
}


// Activation-only fixtures reuse the actual purchased driving field. No second
// vehicle initializer, clock implementation, or headlight fade formula.
fn activation_field(app: &mut App) -> usize {
    let driving = app.world().resource::<Driving>();
    let cars: Vec<_> = std::iter::once(driving.runtime.car().clone())
        .chain(
            driving
                .opponents
                .as_ref()
                .unwrap()
                .multi
                .cars
                .iter()
                .skip(1)
                .map(|c| c.car().clone()),
        )
        .collect();
    let mut models = Vec::new();
    let car_model = cars
        .into_iter()
        .map(|car| {
            if let Some(i) = models.iter().position(|c| *c == car) {
                i
            } else {
                models.push(car);
                models.len() - 1
            }
        })
        .collect();
    let field = crate::Field { models, car_model };
    let slots = field.car_model.len();
    app.insert_resource(field);
    slots
}

#[test]
#[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS / GRID_BODY_EVENT_PARAMETERS / GRID_DEFORMATION_PARAMETERS"]
fn shared_activation_ordinary_modes_mixed_slots_pause_and_zero_tick_restart() {
    use crate::vehicle_lights::State;
    use bevy::ecs::system::RunSystemOnce;
    use grid_tools::time_of_day::Mode;
    big_stack(|| {
        let mut app = race_app_with(grid_tools::route::DONINGTON, &["lac", "bmw"], 2, false);
        let slots = activation_field(&mut app);
        assert_eq!(slots, OPPONENTS + 1);
        assert_eq!(app.world().resource::<crate::Field>().models.len(), 2);
        assert_eq!(
            app.world().resource::<crate::Field>().car_model,
            [0, 1, 0, 1]
        );
        // This fixture runs drive_tick in Update, so use the ACTUAL updater in
        // Update too. A production FixedUpdate-only install would be vacuous here.
        app.insert_resource(State::new(Mode::None, slots, Some(false)))
            .add_systems(Update, crate::vehicle_lights::tick.after(crate::drive_tick));
        for _ in 0..8 {
            app.update();
        }
        assert!(ticks(&app) > 0);
        let day = app.world().resource::<State>().headlights.clone();
        assert_eq!(day.delays().len(), slots);
        assert_eq!(day.intensity(), 0.);
        assert!((0..slots).all(|i| day.car(i).is_none()));
        app.insert_resource(State::new(Mode::None, slots, Some(true)));
        for _ in 0..8 {
            app.update();
        }
        let markers = app.world().resource::<State>();
        assert_eq!(markers.marker_lights, Some(true));
        assert_eq!(markers.headlights, day); // marker flag never creates beams

        app.insert_resource(State::new(Mode::ForcedNight, slots, Some(false)));
        let initial = app.world().resource::<State>().headlights.clone();
        assert_eq!(initial.intensity(), 1.);
        assert!((0..slots).any(|i| initial.car(i).is_some()));
        app.update();
        assert_eq!(app.world().resource::<State>().headlights, initial);
        tap(&mut app, KeyCode::Escape);
        assert!(app.world().resource::<Driving>().paused);
        let frozen_tick = ticks(&app);
        let frozen = app.world().resource::<State>().headlights.clone();
        for _ in 0..12 {
            app.update();
        }
        assert_eq!(ticks(&app), frozen_tick);
        assert_eq!(app.world().resource::<State>().headlights, frozen);

        // Reset through the real restart, then repeat at tick0, keeping physics
        // out so segment1/tick0 -> segment2/tick0 is actually observed.
        for _ in 0..2 {
            app.world_mut()
                .resource_scope(|world, mut driving: Mut<Driving>| {
                    let mut trial = world.resource_mut::<time_trial::Trial>();
                    crate::restart(&mut driving, Some(&mut trial));
                });
            assert_eq!(ticks(&app), 0);
            let segment = app.world().resource::<Driving>().segment;
            assert!(app.world().resource::<State>().segment_changed(segment));
            app.world_mut()
                .run_system_once(crate::vehicle_lights::tick)
                .unwrap();
            let state = app.world().resource::<State>();
            assert!(
                !state.segment_changed(segment),
                "actual updater must consume same-zero segment reset"
            );
            assert_eq!(state.headlights, initial);
        }
    });
}

#[test]
#[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS / GRID_BODY_EVENT_PARAMETERS / GRID_DEFORMATION_PARAMETERS"]
fn shared_activation_real_timeline_off_on_off_matches_event_only_and_freezes_during_fade() {
    use crate::{le_mans_event::LeMansEvent, vehicle_lights::State};
    use grid_tools::time_of_day::{Mode, Timeline};
    big_stack(|| {
        const LIMIT: f64 = 40.;
        let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
        let root = Path::new(&root);
        let route = grid_tools::route::Route::new(grid_tools::route::LE_MANS).unwrap();
        let db = grid_tools::read_database(root).unwrap();
        let make = |ordinary_updater: bool| {
            let mut app = race_app_with(route.path(), &["lac", "bmw"], 8, true);
            let slots = activation_field(&mut app);
            {
                let mut driving = app.world_mut().resource_mut::<Driving>();
                let opponents = driving.opponents.as_mut().unwrap();
                opponents.standings = opponents.standings.clone().with_time_limit(LIMIT);
            }
            app.world_mut().resource_mut::<time_trial::Trial>().state =
                grid_tools::time_trial::State::new(
                    99,
                    f64::from(grid_tools::source_vehicle::DELTA),
                    crate::START_SEQUENCE_SECONDS,
                )
                .unwrap()
                .with_time_limit(LIMIT)
                .unwrap();
            let field = app.world().resource::<crate::Field>();
            let classes = field
                .car_model
                .iter()
                .map(|&m| grid_tools::series::lemans_class(&db, &field.models[m]).unwrap())
                .collect();
            app.insert_resource(LeMansEvent::new(
                Some(LIMIT),
                Mode::Timeline,
                classes,
                Timeline::load(root, &route).unwrap(),
            ))
            .insert_resource(State::new(Mode::Timeline, slots, None))
            .add_systems(Update, crate::le_mans_event::tick.after(crate::drive_tick));
            if ordinary_updater {
                app.add_systems(Update, crate::vehicle_lights::tick.after(crate::drive_tick));
            }
            app
        };
        // Previous event-only scheduling is the control. Both sides execute
        // actual event/clock/fade code; no copied historical formula oracle.
        let mut event_only = make(false);
        let mut shared = make(true);
        let slots = shared.world().resource::<crate::Field>().car_model.len();
        let delays = shared
            .world()
            .resource::<State>()
            .headlights
            .delays()
            .to_vec();
        let mut phase = 0;
        let mut paused_during_fade = false;
        // The light of every tick: time of day, intensity, beam of each car.
        let light = |day: f64, h: &grid_tools::time_of_day::Headlights| {
            (day, h.intensity(), h.street_light_fade(), (0..slots).map(|i| h.car(i)).collect::<Vec<_>>())
        };
        let mut seen = std::collections::BTreeMap::new();
        for _ in 0..3000 {
            event_only.update();
            shared.update();
            let (day, state) = (shared.world().resource::<LeMansEvent>().time_of_day, shared.world().resource::<State>());
            seen.insert(ticks(&shared), light(day, &state.headlights));
            assert_eq!(ticks(&event_only), ticks(&shared));
            let a = event_only.world().resource::<State>();
            let b = shared.world().resource::<State>();
            assert_eq!(
                a.headlights, b.headlights,
                "ordinary updater must not double-step event-owned fade"
            );
            assert_eq!(b.headlights.delays(), delays.as_slice());
            let ea = event_only.world().resource::<LeMansEvent>();
            let eb = shared.world().resource::<LeMansEvent>();
            assert_eq!(ea.time_of_day, eb.time_of_day);
            let race_time = shared
                .world()
                .resource::<time_trial::Trial>()
                .race_time(ticks(&shared));
            assert_eq!(
                ea.hud(race_time, a.headlights.intensity()),
                eb.hud(race_time, b.headlights.intensity())
            );
            let lit = (0..slots).any(|i| b.headlights.car(i).is_some());
            match (phase, lit) {
                (0, false) => {}
                (0, true) => phase = 1,
                (1, false) => phase = 2,
                _ => {}
            }
            let partial = (0..slots).any(|i| b.headlights.car(i).is_some_and(|w| w > 0. && w < 1.));
            if partial && !paused_during_fade {
                let frozen = b.headlights.clone();
                let at = ticks(&shared);
                tap(&mut event_only, KeyCode::Escape);
                tap(&mut shared, KeyCode::Escape);
                assert!(shared.world().resource::<Driving>().paused);
                for _ in 0..12 {
                    event_only.update();
                    shared.update();
                }
                assert_eq!(ticks(&shared), at);
                assert_eq!(ticks(&event_only), at);
                assert_eq!(shared.world().resource::<State>().headlights, frozen);
                assert_eq!(event_only.world().resource::<State>().headlights, frozen);
                tap(&mut event_only, KeyCode::Enter);
                tap(&mut shared, KeyCode::Enter);
                assert!(!shared.world().resource::<Driving>().paused);
                paused_during_fade = true;
            }
            if phase == 2 {
                break;
            }
        }
        assert_eq!(
            phase, 2,
            "actual saved Le Mans curve must produce off -> on -> off within bounded run"
        );
        assert!(
            paused_during_fade,
            "must observe a genuinely changing projector fade, not a static endpoint"
        );
        assert_eq!(digest(&event_only), digest(&shared));
        // A replay shows the light each tick had, and gives the race's back.
        {
            use crate::replay::{Kind, Origin, Replay, frame, seconds, stream};
            let same = |a: &(f64, f64, f64, Vec<Option<f64>>), b: &(f64, f64, f64, Vec<Option<f64>>)| {
                let near = |a: f64, b: f64| (a - b).abs() < 1e-6;
                near(a.0, b.0) && near(a.1, b.1) && near(a.2, b.2)
                    && a.3.iter().zip(&b.3).all(|(a, b)| a.is_some() == b.is_some() && near(a.unwrap_or(0.), b.unwrap_or(0.)))
            };
            let now = |app: &App| light(app.world().resource::<LeMansEvent>().time_of_day, &app.world().resource::<State>().headlights);
            let last = ticks(&shared);
            let mut replay = Replay::new(stream::Stream::new(stream::Limits::default(), None), None);
            let mut encoder = frame::Encoder::default();
            for tick in (0..=last).step_by(2) {
                let bytes = encoder.encode(&frame::tests::snapshot(tick), replay.stream.next());
                replay.stream.push(tick, &bytes);
            }
            let live = now(&shared);
            assert!(replay.start(Kind::Full, Origin::Results, true, &crate::camera::Views::fallback()));
            shared.insert_resource(replay);
            shared.world_mut().run_system_cached(crate::le_mans_event::show).unwrap();
            assert_eq!(now(&shared), live, "the first frame still shows the race");
            shared.world_mut().resource_mut::<Replay>().session.as_mut().unwrap().shown = Some(frame::tests::snapshot(2));
            // Back and forth over the race.
            let mut order: Vec<u64> = seen.keys().copied().filter(|t| *t > 0).collect();
            order.sort_by_key(|t| (t % 7, t % 2 == 0, *t));
            for tick in order {
                shared.world_mut().resource_mut::<Replay>().session.as_mut().unwrap().player.time = seconds(tick) + 1e-6;
                shared.world_mut().run_system_cached(crate::le_mans_event::show).unwrap();
                assert!(same(&now(&shared), &seen[&tick]), "tick {tick}: {:?} instead of {:?}", now(&shared), seen[&tick]);
            }
            shared.world_mut().resource_mut::<Replay>().session = None;
            shared.world_mut().run_system_cached(crate::le_mans_event::show).unwrap();
            assert_eq!(now(&shared), live);

            // A Flashback goes back to a tick and runs on from there.
            let lit = *seen.iter().find(|(_, l)| l.3.iter().any(Option::is_some)).unwrap().0;
            for tick in [lit - 40, lit + 60, lit + 61, last, lit - 200] {
                shared.world_mut().resource_mut::<Driving>().runtime.ticks = tick;
                shared.world_mut().run_system_cached(crate::le_mans_event::tick).unwrap();
                assert!(same(&now(&shared), &seen[&tick]), "flashback to {tick}");
            }
            shared.world_mut().resource_mut::<Driving>().runtime.ticks = last;
            shared.world_mut().run_system_cached(crate::le_mans_event::tick).unwrap();
        }
        assert_eq!(
            shared.world().resource::<State>().headlights.delays().len(),
            slots
        );
        // The event path must consume segment changes too, including a second
        // actual restart while ticks remain0 (its old last_tick is already0).
        use bevy::ecs::system::RunSystemOnce;
        for app in [&mut event_only, &mut shared] {
            for _ in 0..2 {
                app.world_mut()
                    .resource_scope(|world, mut driving: Mut<Driving>| {
                        let mut trial = world.resource_mut::<time_trial::Trial>();
                        crate::restart(&mut driving, Some(&mut trial));
                    });
                assert_eq!(ticks(app), 0);
                let segment = app.world().resource::<Driving>().segment;
                app.world_mut()
                    .run_system_once(crate::le_mans_event::tick)
                    .unwrap();
                let state = app.world().resource::<State>();
                assert!(!state.segment_changed(segment));
                assert_eq!(state.headlights.delays(), delays.as_slice());
                assert_eq!(state.headlights.intensity(), 0.);
                assert_eq!(
                    grid_tools::time_of_day::clock_text(
                        app.world().resource::<LeMansEvent>().time_of_day
                    ),
                    "15:00:00"
                );
            }
        }
    });
}
