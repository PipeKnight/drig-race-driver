//! Unit tests of the driving state, loaders and presentation in main.rs (moved out of main.rs, FIDELITY_BACKLOG row 143).

use super::*;

#[test]
fn opponent_dents_leave_tick_frames_by_at_most_one_frame() {
    let mut spread = DentSpread { enabled: Some(true), ..Default::default() };
    assert!(!spread.defer(0), "no tick ran");
    assert!(spread.defer(1), "a tick ran: wait");
    spread.deferred = true;
    assert!(!spread.defer(1), "next frame, no tick: show");
    assert!(spread.defer(2), "tick, nothing waiting: wait");
    spread.deferred = true;
    assert!(!spread.defer(3), "tick again, but a change waited a frame: show now");
    assert!(spread.defer(4), "a tick after a frame that waited for nothing: wait");
    let mut off = DentSpread { enabled: Some(false), ..Default::default() };
    assert!(!off.defer(1), "GRID_DENT_SPREAD=0");
}

#[test]
fn cars_are_drawn_between_their_last_two_ticks() {
    let at = |x: f32| Mat4::from_translation(Vec3::new(x, 0., 0.));
    let x = |m: Mat4| m.w_axis.x;
    assert_eq!(x(between_poses(at(0.), at(1.), 0.)), 0.);
    assert!((x(between_poses(at(0.), at(1.), 0.25)) - 0.25).abs() < 1e-6);
    assert_eq!(x(between_poses(at(0.), at(1.), 1.)), 1.);
    // A reset or a teleport is drawn where the car now is.
    assert_eq!(x(between_poses(at(0.), at(30.), 0.5)), 30.);
    // Without the per-frame alpha (tests, tools) the last tick is drawn.
    assert_eq!(ShownPoses::default().alpha, 1.);
}

#[test]
fn the_camera_is_drawn_between_the_shots_of_the_last_two_ticks() {
    let shot = |x: f32| camera::Shot { eye: Vec3::new(x, 0., 0.), rotation: Quat::IDENTITY, fov: 1., near: None };
    let mut shots = ShownShots::default();
    assert_eq!(shots.show(shot(0.), (0, 10, 10), false, 0.5).eye.x, 0.);
    // A tick: between the two shots by alpha.
    assert_eq!(shots.show(shot(1.), (0, 11, 11), false, 0.25).eye.x, 0.25);
    // A frame without a fixed step stays between the same two shots.
    assert_eq!(shots.show(shot(1.), (0, 11, 11), false, 0.75).eye.x, 0.75);
    // Two ticks in one frame: the previous shot is one tick back.
    assert_eq!(shots.show(shot(3.), (0, 13, 13), false, 0.5).eye.x, 2.5);
    // A step without a tick (pause, a stopped simulation) holds the shot,
    // and so does the next frame.
    assert_eq!(shots.show(shot(3.), (0, 13, 14), false, 0.5).eye.x, 3.);
    assert_eq!(shots.show(shot(3.), (0, 13, 14), false, 0.9).eye.x, 3.);
    // A camera moving while the car stands (the ticks run): blended.
    assert_eq!(shots.show(shot(4.), (0, 14, 15), false, 0.5).eye.x, 3.5);
    // A view change and a cut show the shot as it is.
    assert_eq!(shots.show(shot(5.), (0, 15, 16), true, 0.5).eye.x, 5.);
    assert_eq!(shots.show(shot(40.), (0, 16, 17), false, 0.5).eye.x, 40.);
    // A new segment (a restart) starts from its first shot.
    assert_eq!(shots.show(shot(41.), (1, 1, 18), false, 0.5).eye.x, 41.);
}

#[test]
fn ornament_distances_read_like_sscanf() {
    assert_eq!(scan_f32("150.0.00"), Some(150.));
    assert_eq!(scan_f32(" 1500.00"), Some(1500.));
    assert_eq!(scan_f32("-10"), Some(-10.));
    assert_eq!(scan_f32("2e3x"), Some(2000.));
    assert_eq!(scan_f32("abc"), None);
    assert_eq!(scan_f32(""), None);
}

#[test]
fn only_explicit_zero_can_use_the_narrow_manual_glass_branch() {
    let settings = graphics::Settings {
        preset: graphics::Preset::Enhanced,
        window_pilot: window_response::Mode::BaseMipZero,
        source_ibl: true,
        anti_aliasing: 3,
        width: 1920,
        height: 1080,
        ..default()
    };
    assert!(manual_base_mip_zero_admitted(true, true, true, &settings));
    for (manual, sort, native) in [(false, true, true), (true, false, true), (true, true, false)] {
        assert!(!manual_base_mip_zero_admitted(manual, sort, native, &settings));
    }
    for mode in [window_response::Mode::Off, window_response::Mode::Control,
        window_response::Mode::Environment, window_response::Mode::Depth,
        window_response::Mode::Combined, window_response::Mode::Fresnel,
        window_response::Mode::BaseMipControl] {
        assert!(!manual_base_mip_zero_admitted(true, true, true,
            &graphics::Settings { window_pilot: mode, ..settings }));
    }
    for unsupported in [
        graphics::Settings { source_ibl: false, ..settings },
        graphics::Settings { anti_aliasing: 1, ..settings },
        graphics::Settings { width: 3840, ..settings },
        graphics::Settings { height: 2160, ..settings },
        graphics::Settings { dlaa_reset_every_frame: true, ..settings },
    ] {
        assert!(!manual_base_mip_zero_admitted(true, true, true, &unsupported));
    }
}

#[test]
fn start_light_stages_follow_the_shipped_sequence() {
    use grid_tools::time_trial::{Phase, State};
    let dt = f64::from(grid_tools::source_vehicle::DELTA);
    for (seconds, stages) in [(2., 4), (4., 6), (5., 7)] {
        let mut state = State::new(1, dt, seconds).unwrap();
        for _ in 0..2 {
            assert_eq!(start_light_stage(None, stages), 0, "pre-grid");
            let mut red_ticks = 0;
            while let Phase::Countdown(left) = *state.phase() {
                let stage = start_light_stage(Some(state.phase()), stages);
                if left > 125 {
                    assert_eq!(stage, 0);
                } else {
                    assert_eq!(stage, stages - 2, "entire red row");
                    red_ticks += 1;
                }
                state.countdown_tick();
            }
            assert_eq!(red_ticks, 125);
            assert_eq!(start_light_stage(Some(state.phase()), stages), stages - 1);
            state.reset();
        }
    }
    let default = StartSequence::default();
    assert_eq!((default.textures.len(), default.seconds), (6, 4.0));
    assert_eq!(default.textures[0], "start_lights_1_e.tga");
    assert_eq!(default.textures.last().unwrap(), "start_lights_7_e.tga");
}

#[test]
fn only_rims_and_tyres_leave_with_a_lost_wheel() {
    assert!(lost_with_wheel("x0_wheel_fl"));
    assert!(lost_with_wheel("x1_tyre_br"));
    assert!(!lost_with_wheel("x0_disc_fl"));
    assert!(!lost_with_wheel("x0_hub_caliper_fl"));
    assert!(!lost_with_wheel("x0_bonnet"));
    // The caliper is debris of its own (Caliper, backlog row 185).
    assert_eq!(Caliper::of("x0_hub_caliper_fl").map(|c| c.0), Some(2));
    assert_eq!(Caliper::of("LOD1_hub_caliper_bl").map(|c| c.0), Some(0));
    assert!(Caliper::of("x0_disc_fl").is_none());
    assert!(Caliper::of("x0_hub_caliper").is_none());
}

#[test]
#[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
fn bmw_wheel_meshes_sit_on_its_source_wheel_anchors() {
    let root = std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT required");
    let root = Path::new(&root);
    let bmw = CarModel::new(grid_tools::car::BMW).unwrap();
    let (car, _) = load(root, &Route::default(), (&bmw, 0), "LOD0_", false, false).unwrap();
    let runtime =
        grid_tools::source_vehicle::Runtime::load(root, &Route::default(), &bmw, "slot_00", 1)
            .unwrap();
    let mut counts = [0; 4];
    for part in &car.parts {
        if let Some(i) = part.wheel {
            counts[i] += 1;
            let pivot = (model_offset(&runtime) * part.matrices[0])
                .w_axis
                .truncate();
            // The BMW meshes sit about 11 mm inboard of the NED wheel
            // positions (the Lacetti's within 3 mm); height and axle agree.
            let anchor = Vec3::from_array(runtime.wheels()[i].anchor);
            let d = pivot - anchor;
            assert!(d.y.abs() < 0.003 && d.z.abs() < 0.003, "wheel {i} {d}");
            assert!(
                pivot.x * anchor.x > 0. && d.x.abs() < 0.015,
                "wheel {i} {d}"
            );
        }
    }
    assert!(counts.iter().all(|&n| n > 0), "{counts:?}");
    assert_eq!(livery_count(root, &bmw), 13);
    assert_eq!(livery_count(root, &CarModel::default()), 10);
}

#[test]
#[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
fn wheel_render_remainder_pause_reset_and_source_control() {
    let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
    let mut runtime =
        grid_tools::source_vehicle::Runtime::lacetti(Path::new(&root), "slot_00", 200679)
            .unwrap();
    for _ in 0..160 {
        runtime
            .tick(grid_tools::source_vehicle::Controls {
                throttle: 1.,
                ..Default::default()
            })
            .unwrap();
    }
    let mut fixed = Time::<Fixed>::from_seconds(0.016);
    fixed.accumulate_overstep(Duration::from_secs_f32(0.008));
    let mut app = App::new();
    app.insert_resource(Assets::<Mesh>::default())
        .insert_resource(fixed)
        .insert_resource(graphics::Settings {
            preset: graphics::Preset::Enhanced,
            ..default()
        })
        .init_resource::<DeformationPresentation>()
        .insert_resource(Driving {
            shown: ShownPoses::default(),
            runtime,
            geometry: None,
            paused: false,
            failure: None,
            notices: Vec::new(),
            handbrake_from: None,
            auto_reset: Default::default(),
            reset_line: None,
            reset_tracker: None,
            scripted_ticks: None,
            scripted: Default::default(),
            last_controls: None,
            segment: 0,
            started: Instant::now(),
            opponents: None,
        })
        .add_systems(Update, drive_present);
    app.world_mut().spawn((ViewerCamera, Transform::default()));
    let part = app
        .world_mut()
        .spawn((
            MovingPart {
                rest: Mat4::IDENTITY,
                wheel: Some(0),
                lost_with_wheel: true,
            },
            Transform::default(),
            Mesh3d::default(),
            Aabb::default(),
        ))
        .id();
    let before = app
        .world()
        .resource::<Driving>()
        .runtime
        .state
        .car
        .owner
        .vehicle
        .clone();
    let front = app.world().resource::<Driving>().runtime.drawn_wheels()[2];
    let hub = Vec3::from_array(front.anchor);
    let [rim, brake] = [true, false].map(|spins| {
        let mut entity = app.world_mut().spawn((
            MovingPart { rest: Mat4::from_translation(hub), wheel: spins.then_some(2), lost_with_wheel: spins },
            Transform::default(),
            Mesh3d::default(),
            Aabb::default(),
        ));
        if !spins {
            entity.insert(Caliper(2));
        }
        entity.id()
    });
    app.update();
    let moving = *app.world().get::<Transform>(part).unwrap();
    let drawn = |app: &App| [rim, brake].map(|id| *app.world().get::<Transform>(id).unwrap());
    let live = drawn(&app);
    for lock in [-0.8, 0.9] {
        app.world_mut().resource_mut::<Driving>().shown.stage = Some(race_start::drift_stage::Poses {
            player: Mat4::IDENTITY, rival: None, locks: [Some(lock), None],
        });
        app.update();
        let [rim, brake] = drawn(&app);
        let axle = rim.rotation * Vec3::X;
        assert!(axle.z * lock < 0.);
        assert!(axle.distance(brake.rotation * Vec3::X) < 1e-5);
        assert!(rim.translation.distance(wheel_motion(front).transform_point3(hub)) < 1e-5);
        assert!(brake.translation.distance(rim.translation) < 1e-5);
    }
    app.world_mut().resource_mut::<Driving>().shown.stage = None;
    app.update();
    assert_eq!(drawn(&app), live);
    assert_eq!(
        app.world()
            .resource::<Driving>()
            .runtime
            .state
            .car
            .owner
            .vehicle,
        before
    );
    app.world_mut().resource_mut::<Driving>().paused = true;
    app.update();
    let paused = *app.world().get::<Transform>(part).unwrap();
    assert_ne!(moving, paused);
    app.update();
    assert_eq!(*app.world().get::<Transform>(part).unwrap(), paused);
    app.world_mut().resource_mut::<Driving>().paused = false;
    app.world_mut()
        .resource_mut::<graphics::Settings>()
        .smooth_wheel_motion = false;
    app.update();
    assert_eq!(*app.world().get::<Transform>(part).unwrap(), paused);
    app.world_mut().resource_mut::<Driving>().runtime.reset();
    app.world_mut()
        .resource_mut::<graphics::Settings>()
        .smooth_wheel_motion = true;
    app.update();
    let reset = *app.world().get::<Transform>(part).unwrap();
    assert_ne!(reset, moving);
    app.update();
    assert_eq!(*app.world().get::<Transform>(part).unwrap(), reset);
}

#[test]
#[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
fn purchased_route_splits_resolve_on_every_route() {
    let root = std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT required");
    let root = Path::new(&root);
    let model = CarModel::default();
    let mut routes = 0;
    let mut drawn = BTreeMap::new();
    for region in ["europe", "japan", "usa"] {
        for track in std::fs::read_dir(root.join("tracks").join(region)).unwrap() {
            let track = track.unwrap().file_name().into_string().unwrap();
            let mut track_car = None;
            for r in 0..10 {
                let route = Route::new(&format!("tracks/{region}/{track}/route_{r}")).unwrap();
                let split_path = root.join(route.file("routesplit.pssg"));
                if !grid_formats::game_fs::is_file(&split_path) {
                    continue;
                }
                let source = read(&split_path).unwrap();
                let tree = pssg::read_tree(&source).unwrap();
                let expected: std::collections::BTreeSet<_> = track_decals::materials(&tree)
                    .unwrap().into_iter().map(|name| format!("route/{name}"))
                    .collect();
                let car = track_car.get_or_insert_with(|| {
                    let file = route.track_file("tracksplit.pssg");
                    load_package(root, (&model, 0), "LOD0_", true, false, &file)
                        .unwrap()
                });
                let mut car = Car {
                    parts: Vec::new(),
                    textures: car.textures.clone(),
                    bindings: car.bindings.clone(),
                    decal_materials: Default::default(),
                    object_glass_materials: Default::default(),
                    object_two_sided_materials: Default::default(),
                    object_reversed_csm_materials: Default::default(),
                    object_opaque_csm_materials: Default::default(),
                    no_env_pass_materials: Default::default(),
                    mapped_ornaments: Default::default(),
                    garage_surfaces: Default::default(),
                    object_emissive_materials: Default::default(),
                    object_laser_materials: Default::default(),
                    emissive_time: 0.,
                    center: car.center,
                    radius: car.radius,
                    track: true,
                    liveries: Vec::new(),
                    low_lods: Vec::new(),
                    ornament_lods: Default::default(),
                    reflections: Default::default(),
                    piece_skins: Default::default(),
                    lamp_associations: Vec::new(),
                };
                append_route_split(root, &route, &model, &mut car)
                    .unwrap_or_else(|e| panic!("{}: {e}", route.path()));
                assert_eq!(car.decal_materials, expected, "{}", route.path());
                for part in &car.parts {
                    assert!(car.bindings.contains_key(&part.material), "{}", part.name);
                }
                drawn.insert(route.path().to_owned(), car.parts.len());
                routes += 1;
            }
        }
    }
    println!("route_split routes={routes} draws={drawn:?}");
    assert_eq!(routes, 62);
    // The missing Washington main straight (docs/SKY.md section 8) and a circuit's
    // decals only (the grid boxes); the shadow proxies stay omitted.
    assert_eq!(drawn["tracks/usa/washington/route_0"], 185);
    assert_eq!(drawn["tracks/europe/donington/route_0"], 4);
}

#[test]
#[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
fn source_wheel_joints_follow_physics_without_feedback() {
    let root = std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT required");
    let root = Path::new(&root);
    let (car, _) = load(
        root,
        &Route::default(),
        (&CarModel::default(), 0),
        "LOD0_",
        false,
        false,
    )
    .unwrap();
    let mut runtime =
        grid_tools::source_vehicle::Runtime::lacetti(root, "slot_00", 200679).unwrap();
    let mut counts = [0; 4];
    for part in &car.parts {
        if let Some(i) = part.wheel {
            counts[i] += 1;
        }
    }
    // Rim, two tyre materials and rotating brake disc per corner.
    assert_eq!(counts, [4; 4]);
    let initial = runtime.wheels().map(wheel_motion);
    let b = &runtime.state.car.owner.vehicle;
    let model_offset = Mat4::from_translation(Vec3::new(
        f32::from_bits(b[0x1630 / 4]),
        f32::from_bits(b[0x1634 / 4]) - f32::from_bits(b[0x1564 / 4]),
        f32::from_bits(b[0x1638 / 4]),
    ));
    for part in &car.parts {
        if let Some(i) = part.wheel {
            // Source NED and PSSG were authored with small distinct pivot
            // offsets. Preserve them, while detecting ordinal/axis swaps.
            let pivot = (model_offset * part.matrices[0]).w_axis.truncate();
            assert!(pivot.distance(Vec3::from_array(runtime.wheels()[i].anchor)) < 0.003);
        }
    }
    let mut moved = [false; 4];
    for tick in 0..160 {
        runtime
            .tick(grid_tools::source_vehicle::Controls {
                throttle: 1.,
                steering: 0.2,
                ..Default::default()
            })
            .unwrap();
        let owner_before = runtime.state.car.owner.vehicle.clone();
        let body_before = runtime.state.car.owner.physical;
        // Render-time samples must never mutate the source wheel clock,
        // even with several display frames per physics step.
        let drawn = runtime.drawn_wheels();
        for fps in [30_f32, 60., 144., 300.] {
            let shown = wheel_presentation::wheels(&runtime, (1. / fps).min(0.016));
            for (i, wheel) in shown.into_iter().enumerate() {
                assert!(wheel_motion(wheel).is_finite());
                assert_eq!(wheel.anchor, drawn[i].anchor);
                assert_eq!(wheel.displacement, drawn[i].displacement);
                assert_eq!(wheel.steering, drawn[i].steering);
            }
        }
        for (i, wheel) in runtime.wheels().into_iter().enumerate() {
            let motion = wheel_motion(wheel);
            assert!(motion.is_finite());
            let anchor = Vec3::from_array(wheel.anchor);
            let center = anchor + Vec3::from_array(wheel.axis) * wheel.displacement;
            assert!((motion.transform_point3(anchor) - center).length() < 1e-5);
            // Spin leaves the axle invariant; steered axle is the source
            // [cos,0,-sin] used by the tyre frame, after normalization.
            let expected = Vec3::new(wheel.steering[0], 0., -wheel.steering[1]).normalize();
            assert!((motion.transform_vector3(Vec3::X) - expected).length() < 1e-5);
            assert!((motion.determinant() - 1.).abs() < 1e-5);
            moved[i] |= motion != initial[i];
            // Rim and tyre bind offsets must rotate around the common
            // physics center rather than orbit around the car origin.
            if tick == 159 {
                for part in car.parts.iter().filter(|p| p.wheel == Some(i)) {
                    let bind = model_offset * part.matrices[0];
                    let before = bind.w_axis.truncate().distance(anchor);
                    let after = (motion * bind).w_axis.truncate().distance(center);
                    assert!((before - after).abs() < 1e-5);
                }
            }
        }
        assert_eq!(runtime.state.car.owner.vehicle, owner_before);
        assert_eq!(runtime.state.car.owner.physical, body_before);
    }
    assert_eq!(moved, [true; 4]);
    runtime.reset();
    assert_eq!(runtime.wheels().map(wheel_motion), initial);
}

#[test]
#[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
fn keyboard_pause_reset_and_failure_recovery() {
    exercise_keyboard_recovery(None, false);
}

#[test]
#[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS"]
fn body_geometry_keyboard_pause_reset_and_failure_recovery() {
    let table = grid_formats::game_fs::read(crate::dev::var_os("GRID_CONTACT_DIRECTIONS").unwrap()).unwrap();
    exercise_keyboard_recovery(Some(&table), false);
}
#[test]
#[ignore = "requires purchased sources and private body/deformation inputs"]
fn deformation_keyboard_pause_reset_and_failure_recovery() {
    let table = grid_formats::game_fs::read(crate::dev::var_os("GRID_CONTACT_DIRECTIONS").unwrap()).unwrap();
    exercise_keyboard_recovery(Some(&table), true);
}
/// F864: each field's dents projected from a part's fixed data have the bits
/// of a whole projection, for every body part of a car that hits the
/// barriers; prints both costs and how much of the lattice each update
/// moves.
#[test]
#[ignore = "requires purchased sources and private body/deformation inputs"]
fn deformation_dents_have_the_bits_of_whole_projections() {
    use std::time::Instant;
    let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
    let root = Path::new(&root);
    let read_env = |name| grid_formats::game_fs::read(std::env::var_os(name).unwrap()).unwrap();
    let start = || {
        let mut runtime =
            grid_tools::source_vehicle::Runtime::lacetti(root, "slot_00", 200679).unwrap();
        let mut geometry = runtime
            .prepare_body_geometry(root, &read_env("GRID_CONTACT_DIRECTIONS"))
            .unwrap();
        runtime.enable_deformation(root, &mut geometry).unwrap();
        let (limit, bulk) =
            grid_tools::deformation_parameters::read(&read_env("GRID_DEFORMATION_PARAMETERS"))
                .unwrap();
        runtime.register_deformation_callbacks(limit, bulk, 1).unwrap();
        runtime.body_events = Some(
            grid_tools::body_impact_parameters::read(&read_env("GRID_BODY_EVENT_PARAMETERS"))
                .unwrap(),
        );
        (runtime, geometry)
    };
    let (car, _) = load(root, &Route::default(), (&CarModel::default(), 0), "LOD0_", false, false)
        .unwrap();
    let selected: Vec<_> = car
        .parts
        .iter()
        .filter(|p| p.wheel.is_none() && p.material != "Aerials")
        .collect();
    let bits = |mesh: &Mesh, attribute| {
        let Some(bevy::mesh::VertexAttributeValues::Float32x3(v)) = mesh.attribute(attribute)
        else {
            panic!()
        };
        v.iter().map(|p| p.map(f32::to_bits)).collect::<Vec<_>>()
    };
    let (mut updates, mut dented, mut written) = (0, 0, 0);
    let (mut whole_ms, mut step_ms, mut whole_max, mut step_max) = (0f64, 0f64, 0f64, 0f64);
    let mut moved_nodes = Vec::new();
    let (mut nodes, mut drives) = (0, 0);
    // Where the car hits the barriers changes with every change of its physics, and
    // in the end it stands jammed at one: another drive when one has too few dents.
    for steering in [0.25, 0.2, 0.3, -0.25, -0.2] {
        if updates > 10 {
            break;
        }
        drives += 1;
        let (mut runtime, mut geometry) = start();
        let dents: Vec<body_damage::Dents> = selected.iter().map(|_| Default::default()).collect();
        let mut shown: Vec<Mesh> = selected.iter().map(|p| p.mesh.clone()).collect();
        let mut last: Option<grid_tools::body_deformation::Field> = None;
        for _ in 0..1500 {
            runtime
                .tick_with_deforming_body_geometry(
                    grid_tools::source_vehicle::Controls {
                        throttle: 1.,
                        steering,
                        ..Default::default()
                    },
                    &mut geometry,
                )
                .unwrap();
            let field =
                grid_tools::body_deformation::Field::read(&runtime.state.car.owner.vehicle)
                    .unwrap();
            if last.as_ref().is_some_and(|l| l.key() == field.key()) {
                continue;
            }
            if let Some(last) = &last {
                let (a, b) = (last.current().0, field.current().0);
                moved_nodes.push(a.iter().zip(b).filter(|(a, b)| a != b).count());
            }
            let (mut whole_update, mut step_update) = (0f64, 0f64);
            for ((part, dents), shown) in selected.iter().zip(&dents).zip(&mut shown) {
                // The whole path as drive_present ran it: project, bounds,
                // and the compare with the drawn mesh.
                let s0 = Instant::now();
                let whole = body_damage::project(&part.mesh, part.matrices[0], &field).unwrap();
                let bounds = whole.compute_aabb().unwrap();
                let same = body_damage::same_shape(shown, &whole);
                let s1 = Instant::now();
                let step = dents
                    .project(&part.mesh, part.matrices[0], &field, Some(shown))
                    .unwrap();
                let s2 = Instant::now();
                whole_update += (s1 - s0).as_secs_f64() * 1e3;
                step_update += (s2 - s1).as_secs_f64() * 1e3;
                assert_eq!(step.bounds, bounds);
                assert_eq!(
                    step.moved,
                    whole.attribute(Mesh::ATTRIBUTE_POSITION)
                        != part.mesh.attribute(Mesh::ATTRIBUTE_POSITION)
                );
                assert_eq!(step.mesh.is_none(), same);
                if let Some(mesh) = step.mesh {
                    assert_eq!(bits(&mesh, Mesh::ATTRIBUTE_POSITION), bits(&whole, Mesh::ATTRIBUTE_POSITION));
                    assert_eq!(bits(&mesh, Mesh::ATTRIBUTE_NORMAL), bits(&whole, Mesh::ATTRIBUTE_NORMAL));
                    assert_eq!(mesh.indices(), whole.indices());
                    *shown = mesh;
                    written += 1;
                }
                dented += usize::from(step.moved);
            }
            updates += 1;
            whole_ms += whole_update;
            step_ms += step_update;
            whole_max = whole_max.max(whole_update);
            step_max = step_max.max(step_update);
            last = Some(field);
        }
        nodes = last.unwrap().current().0.len();
    }
    moved_nodes.sort_unstable();
    eprintln!(
        "DENTS drives={drives} parts={} updates={updates} dented_parts={dented} written={written}              whole_ms_mean={:.3} max={whole_max:.3} step_ms_mean={:.3} max={step_max:.3}              moved_nodes median={} p90={} max={} of {nodes}",
        selected.len(),
        whole_ms / updates as f64,
        step_ms / updates as f64,
        moved_nodes[moved_nodes.len() / 2],
        moved_nodes[moved_nodes.len() * 9 / 10],
        moved_nodes.last().unwrap(),
    );
    assert!(updates > 10 && dented > 0 && written > 0);
}

#[test]
#[ignore = "requires purchased sources and private body/deformation inputs"]
fn deformation_wheel_presentation_keeps_pivots_and_reset() {
    let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
    let root = Path::new(&root);
    let read_env = |name| grid_formats::game_fs::read(std::env::var_os(name).unwrap()).unwrap();
    let mut runtime =
        grid_tools::source_vehicle::Runtime::lacetti(root, "slot_00", 200679).unwrap();
    let mut geometry = runtime
        .prepare_body_geometry(root, &read_env("GRID_CONTACT_DIRECTIONS"))
        .unwrap();
    runtime.enable_deformation(root, &mut geometry).unwrap();
    let (limit, bulk) =
        grid_tools::deformation_parameters::read(&read_env("GRID_DEFORMATION_PARAMETERS"))
            .unwrap();
    runtime
        .register_deformation_callbacks(limit, bulk, 1)
        .unwrap();
    runtime.body_events = Some(
        grid_tools::body_impact_parameters::read(&read_env("GRID_BODY_EVENT_PARAMETERS"))
            .unwrap(),
    );
    let initial = runtime.wheels().map(wheel_motion);
    let (car, _) = load(
        root,
        &Route::default(),
        (&CarModel::default(), 0),
        "LOD0_",
        false,
        false,
    )
    .unwrap();
    let pristine_field =
        grid_tools::body_deformation::Field::read(&runtime.state.car.owner.vehicle).unwrap();
    let selected: Vec<_> = car
        .parts
        .iter()
        .filter(|p| p.wheel.is_none() && p.material != "Aerials")
        .collect();
    assert!(!selected.is_empty());
    for part in &selected {
        assert_eq!(
            body_damage::project(&part.mesh, part.matrices[0], &pristine_field).unwrap(),
            part.mesh
        );
    }
    let mut recording = replay::Replay::new(
        replay::stream::Stream::new(replay::stream::Limits::default(), None),
        None,
    );
    recording.record(0, &[&runtime], None, None, |_, _| None, |_| Vec::new(), &mut Vec::new(), &mut Vec::new(), &[]);
    let mut damaged = false;
    for _ in 0..600 {
        runtime
            .tick_with_deforming_body_geometry(
                grid_tools::source_vehicle::Controls {
                    throttle: 1.,
                    steering: 0.25,
                    ..Default::default()
                },
                &mut geometry,
            )
            .unwrap();
        let before = runtime.state.car.owner.vehicle.clone();
        for wheel in runtime.wheels() {
            let motion = wheel_motion(wheel);
            assert!(motion.is_finite());
            let anchor = Vec3::from_array(wheel.anchor);
            let center = anchor
                + Vec3::from_array(wheel.deformation_translation)
                + Vec3::from_array(wheel.axis) * wheel.displacement;
            assert!((motion.transform_point3(anchor) - center).length() < 1e-5);
            assert!((motion.determinant() - 1.).abs() < 1e-4);
            damaged |= wheel
                .deformation_translation
                .into_iter()
                .any(|v| v.abs() > 1e-5);
        }
        assert_eq!(runtime.state.car.owner.vehicle, before);
    }
    assert!(damaged);
    recording.record(0, &[&runtime], None, None, |_, _| None, |_| Vec::new(), &mut Vec::new(), &mut Vec::new(), &[]);
    let before = runtime.state.car.owner.vehicle.clone();
    let field = grid_tools::body_deformation::Field::read(&before).unwrap();
    let mut changed = 0;
    let mut changed_part = None;
    for part in &selected {
        let mesh = body_damage::project(&part.mesh, part.matrices[0], &field).unwrap();
        if mesh.attribute(Mesh::ATTRIBUTE_POSITION) != part.mesh.attribute(Mesh::ATTRIBUTE_POSITION) {
            changed += 1;
            changed_part.get_or_insert_with(|| (*part, mesh.clone()));
        }
        assert_eq!(mesh.indices(), part.mesh.indices());
        assert_eq!(
            mesh.attribute(Mesh::ATTRIBUTE_UV_0),
            part.mesh.attribute(Mesh::ATTRIBUTE_UV_0)
        );
        assert!(mesh.compute_aabb().is_some());
    }
    assert!(changed > 0);
    assert_eq!(runtime.state.car.owner.vehicle, before);
    // Exercise actual asset publication: a bad second bind fails after a
    // valid first projection, retaining both meshes/bounds and owner state.
    let mut assets = Assets::<Mesh>::default();
    let mut entries = Vec::new();
    for part in selected.iter().take(2) {
        entries.push((
            assets.add(part.mesh.clone()),
            part.mesh.clone(),
            part.matrices[0],
        ));
    }
    assert_eq!(entries.len(), 2);
    let mut app = App::new();
    app.insert_resource(assets)
        .init_resource::<DeformationPresentation>()
        .insert_resource(Driving {
            shown: ShownPoses::default(),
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
            started: Instant::now(),
            opponents: None,
            auto_reset: Default::default(),
            reset_line: None,
            reset_tracker: None,
        })
        .add_systems(Update, drive_present);
    app.world_mut().spawn((ViewerCamera, Transform::default()));
    let mut ids = Vec::new();
    for (i, (handle, source, bind)) in entries.iter().enumerate() {
        ids.push(
            app.world_mut()
                .spawn((
                    MovingPart {
                        rest: *bind,
                        wheel: None,
                        lost_with_wheel: false,
                    },
                    Transform::default(),
                    Mesh3d(handle.clone()),
                    source.compute_aabb().unwrap(),
                    DeformingPart {
                        source: source.clone(),
                        raw_bind: if i == 1 {
                            Mat4::from_cols_array(&[f32::NAN; 16])
                        } else {
                            *bind
                        },
                        dents: Default::default(),
                    },
                ))
                .id(),
        );
    }
    // A shadow child owns a mesh but inherits its transform, so has no
    // MovingPart. It must see the same field changes and reset as its parent.
    let (part, dented) = changed_part.unwrap();
    let child_mesh = app.world_mut().resource_mut::<Assets<Mesh>>().add(part.mesh.clone());
    let child = app.world_mut().spawn((
        ChildOf(ids[0]),
        cockpit::focus_lod::ComponentCaster,
        car_batch::shadow_layer(),
        Transform::IDENTITY,
        Mesh3d(child_mesh.clone()),
        part.mesh.compute_aabb().unwrap(),
        DeformingPart {
            source: part.mesh.clone(),
            raw_bind: part.matrices[0],
            dents: Default::default(),
        },
    )).id();
    let check_child = |app: &App, expected: &Mesh| {
        let drawn = app.world().resource::<Assets<Mesh>>().get(&child_mesh).unwrap();
        assert!(body_damage::same_shape(drawn, expected));
        let actual = app.world().get::<bevy::camera::primitives::Aabb>(child).unwrap();
        let bounds = expected.compute_aabb().unwrap();
        assert_eq!((actual.center, actual.half_extents), (bounds.center, bounds.half_extents));
        assert_eq!(app.world().get::<ChildOf>(child).unwrap().parent(), ids[0]);
        assert!(app.world().get::<MovingPart>(child).is_none());
    };
    let check_parent = |app: &App, expected: &Mesh| {
        let drawn = app.world().resource::<Assets<Mesh>>().get(&entries[0].0).unwrap();
        assert!(body_damage::same_shape(drawn, expected));
        let bounds = expected.compute_aabb().unwrap();
        let actual = app.world().get::<bevy::camera::primitives::Aabb>(ids[0]).unwrap();
        assert_eq!((actual.center, actual.half_extents), (bounds.center, bounds.half_extents));
    };
    app.update();
    check_child(&app, &part.mesh);
    // A refused projection keeps the previous meshes and never pauses
    // physics (S3); the refused field is not projected again.
    assert!(app.world().resource::<Driving>().failure.is_none());
    app.update();
    for (handle, source, _) in &entries {
        assert_eq!(
            app.world().resource::<Assets<Mesh>>().get(handle).unwrap(),
            source
        );
    }
    assert_eq!(
        app.world()
            .resource::<Driving>()
            .runtime
            .state
            .car
            .owner
            .vehicle,
        before
    );
    app.world_mut()
        .entity_mut(ids[1])
        .get_mut::<DeformingPart>()
        .unwrap()
        .raw_bind = entries[1].2;
    // The next field change projects again.
    app.world_mut().resource_mut::<DeformationPresentation>().0 = None;
    app.update();
    assert!(app.world().resource::<Driving>().failure.is_none());
    assert!(entries.iter().any(|(handle, source, _)| {
        app.world().resource::<Assets<Mesh>>().get(handle).unwrap() != source
    }));
    check_child(&app, &dented);
    let parent_dented = body_damage::project(&entries[0].1, entries[0].2, &field).unwrap();
    check_parent(&app, &parent_dented);
    app.world_mut().resource_mut::<Driving>().runtime.reset();
    app.update();
    check_child(&app, &part.mesh);
    check_parent(&app, &entries[0].1);
    let pristine = app.world().resource::<Driving>().runtime.state.car.owner.vehicle.clone();

    // The live car is now pristine. The recorded crash must still deform
    // the child, then Replay Exit must hand it back to live projection.
    use bevy::ecs::system::RunSystemOnce;
    assert!(recording.start(replay::Kind::Instant, replay::Origin::Race, false, &camera::Views::fallback()));
    let shown = recording.snapshot(1).unwrap();
    assert_eq!(shown.tick, 600);
    recording.session.as_mut().unwrap().shown = Some(shown);
    app.insert_resource(recording);
    app.world_mut().run_system_once(replay::present).unwrap();
    check_child(&app, &dented);
    check_parent(&app, &parent_dented);
    assert_eq!(app.world().resource::<Driving>().runtime.state.car.owner.vehicle, pristine);
    assert_eq!(app.world_mut().resource_mut::<replay::Replay>().finish(), Some(replay::Origin::Race));
    app.world_mut().run_system_once(replay::present).unwrap();
    assert!(app.world().resource::<DeformationPresentation>().0.is_none());
    app.update();
    check_child(&app, &part.mesh);
    check_parent(&app, &entries[0].1);
    assert_eq!(app.world().resource::<Driving>().runtime.state.car.owner.vehicle, pristine);
    for (handle, source, _) in &entries {
        assert_eq!(
            app.world().resource::<Assets<Mesh>>().get(handle).unwrap(),
            source
        );
    }
    assert_eq!(
        app.world()
            .resource::<Driving>()
            .runtime
            .wheels()
            .map(wheel_motion),
        initial
    );
    eprintln!(
        "source_body_projection source_parts={} changed_parts={changed} pristine_mesh_exact=1 indices_uv_preserved=1 late_second_mesh_failure_atomic=1 reset_mesh_exact=1 physics_feedback=0",
        selected.len()
    );
}

#[test]
#[ignore = "requires GRID_GAME_ROOT purchased source; completion events are authored"]
fn trial_countdown_pause_failure_finish_freeze_and_restart() {
    use grid_tools::time_trial::{Mode, Phase};
    let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
    let mut runtime =
        grid_tools::source_vehicle::Runtime::lacetti(Path::new(&root), "slot_00", 200679)
            .unwrap();
    runtime.enable_lap_timing(Path::new(&root)).unwrap();
    let initial = runtime.pose();
    let mut app = App::new();
    app.add_message::<AppExit>()
        .insert_resource(ButtonInput::<KeyCode>::default())
        .insert_resource(time_trial::Trial::new(1, Mode::Wheels, false).unwrap())
        .insert_resource(Driving {
            shown: ShownPoses::default(),
            runtime,
            geometry: None,
            paused: false,
            failure: None,
            notices: Vec::new(),
            scripted_ticks: None,
            scripted: Default::default(),
            handbrake_from: None,
            last_controls: None,
            segment: 0,
            started: Instant::now(),
            opponents: None,
            auto_reset: Default::default(),
            reset_line: None,
            reset_tracker: None,
        })
        .insert_resource(input::Actions::new(
            input::ActionMap::keyboard(),
            input::Pads::Off,
        ))
        .init_resource::<input::ShiftQueue>()
        .insert_resource(pause_menu::PauseMenu::new(
            pause_menu::Variant::FreeRace,
            false,
            false,
            Default::default(),
        ))
        .add_systems(
            Update,
            (input::sample, pause_menu::update, drive_actions, drive_tick).chain(),
        );
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::ArrowUp);
    app.update();
    // The countdown ticks the held car: the engine runs and revs, the car
    // stays on its grid slot and the event clock has not started.
    assert_eq!(app.world().resource::<Driving>().runtime.ticks, 1);
    let held_distance = |app: &App| {
        let pose = app.world().resource::<Driving>().runtime.pose();
        (12..15)
            .map(|i| (pose[i] - initial[i]).powi(2))
            .sum::<f32>()
            .sqrt()
    };
    assert!(held_distance(&app) < 0.01);
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::KeyP);
    app.update();
    let frozen = app.world().resource::<time_trial::Trial>().state.clone();
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .reset_all();
    for _ in 0..5 {
        app.update();
    }
    assert_eq!(app.world().resource::<time_trial::Trial>().state, frozen);
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::KeyP);
    app.update();
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .reset_all();
    let mut count = 2;
    while !app.world().resource::<time_trial::Trial>().driving() {
        app.update();
        count += 1;
        assert!(count <= 188);
    }
    assert_eq!(count, 188);
    assert_eq!(app.world().resource::<Driving>().runtime.ticks, 188);
    assert!(held_distance(&app) < 0.01);
    assert_eq!(
        app.world().resource::<time_trial::Trial>().state.elapsed(),
        0.
    );
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::ArrowUp);
    app.update();
    assert_eq!(app.world().resource::<Driving>().runtime.ticks, 189);
    assert_eq!(
        app.world().resource::<time_trial::Trial>().state.elapsed(),
        f64::from(grid_tools::source_vehicle::DELTA)
    );
    // Successful physics and event clocks advance together. A physics failure
    // preserves the event clock; R resets both and restores the countdown.
    app.world_mut()
        .resource_mut::<Driving>()
        .runtime
        .state
        .car
        .owner
        .vehicle[0x15a0 / 4] = 0;
    let before_failure = app.world().resource::<time_trial::Trial>().state.clone();
    app.update();
    assert!(app.world().resource::<Driving>().failure.is_some());
    assert_eq!(
        app.world().resource::<time_trial::Trial>().state,
        before_failure
    );
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::KeyR);
    app.update();
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .reset_all();
    assert!(app.world().resource::<Driving>().failure.is_none());
    // The reset frame already performs the first held countdown tick.
    assert_eq!(app.world().resource::<Driving>().runtime.ticks, 1);
    assert!(held_distance(&app) < 0.01);
    while !app.world().resource::<time_trial::Trial>().driving() {
        app.update();
    }
    // Inject valid authored crossing events only to exercise the Bevy finish
    // gate. Real three-lap physics is checked separately by the diagnostic.
    {
        use grid_tools::lap_progress::Event;
        let mut trial = app.world_mut().resource_mut::<time_trial::Trial>();
        trial.tick(1, &[Event::Started { when: 0.008 }]).unwrap();
        trial
            .tick(
                2,
                &[Event::Finished(grid_tools::time_trial::Completed {
                    number: 1,
                    seconds: 0.016,
                    sectors: vec![Some(0.016)],
                    valid: true,
                    missed_gate: None,
                })],
            )
            .unwrap();
        assert!(matches!(trial.state.phase(), Phase::Finished(_)));
        assert!(trial.hud().contains("FINISHED"));
    }
    let car = app
        .world()
        .resource::<Driving>()
        .runtime
        .state
        .car
        .owner
        .vehicle
        .clone();
    let finished_ticks = app.world().resource::<Driving>().runtime.ticks;
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::ArrowUp);
    for _ in 0..4 {
        app.update();
    }
    assert_eq!(
        app.world().resource::<Driving>().runtime.ticks,
        finished_ticks
    );
    assert_eq!(
        app.world()
            .resource::<Driving>()
            .runtime
            .state
            .car
            .owner
            .vehicle,
        car
    );
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::KeyR);
    app.update();
    assert!(!app.world().resource::<time_trial::Trial>().finished());
    assert_eq!(app.world().resource::<Driving>().runtime.ticks, 1);
    assert!(held_distance(&app) < 0.01);
    // A refused trial tick (here an event clock pushed one tick ahead)
    // invalidates the lap and never pauses physics (S3).
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .reset_all();
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::ArrowUp);
    while !app.world().resource::<time_trial::Trial>().driving() {
        app.update();
    }
    app.update();
    let ticks = app.world().resource::<Driving>().runtime.ticks;
    app.world_mut()
        .resource_mut::<time_trial::Trial>()
        .tick(ticks + 1, &[])
        .unwrap();
    app.update();
    app.update();
    assert!(app.world().resource::<Driving>().failure.is_none());
    assert_eq!(app.world().resource::<Driving>().runtime.ticks, ticks + 2);
    let trial = app.world().resource::<time_trial::Trial>();
    assert!(trial.driving());
    assert!((trial.state.elapsed() - trial.race_time(ticks + 2).unwrap()).abs() < 1e-9);
}

fn exercise_keyboard_recovery(table: Option<&[u8]>, deformation: bool) {
    let root = std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT required");
    let mut runtime =
        grid_tools::source_vehicle::Runtime::lacetti(Path::new(&root), "slot_00", 200679)
            .unwrap();
    runtime.enable_lap_timing(Path::new(&root)).unwrap();
    let mut geometry = table.map(|table| {
        runtime
            .prepare_body_geometry(Path::new(&root), table)
            .unwrap()
    });
    if table.is_some() {
        let parameters =
            grid_formats::game_fs::read(crate::dev::var_os("GRID_BODY_EVENT_PARAMETERS").unwrap()).unwrap();
        runtime.body_events =
            Some(grid_tools::body_impact_parameters::read(&parameters).unwrap());
    }
    if deformation {
        let (limit, bulk) = grid_tools::deformation_parameters::read(
            &grid_formats::game_fs::read(crate::dev::var_os("GRID_DEFORMATION_PARAMETERS").unwrap()).unwrap(),
        )
        .unwrap();
        runtime
            .enable_deformation(Path::new(&root), geometry.as_mut().unwrap())
            .unwrap();
        runtime
            .register_deformation_callbacks(limit, bulk, 1)
            .unwrap();
    }
    let mut app = App::new();
    app.add_message::<AppExit>()
        .insert_resource(ButtonInput::<KeyCode>::default())
        .insert_resource(Driving {
            shown: ShownPoses::default(),
            runtime,
            geometry,
            paused: false,
            failure: None,
            notices: Vec::new(),
            scripted_ticks: None,
            scripted: Default::default(),
            handbrake_from: None,
            last_controls: None,
            segment: 0,
            started: Instant::now(),
            opponents: None,
            auto_reset: Default::default(),
            reset_line: None,
            reset_tracker: None,
        })
        .insert_resource(input::Actions::new(
            input::ActionMap::keyboard(),
            input::Pads::Off,
        ))
        .init_resource::<input::ShiftQueue>()
        .insert_resource(pause_menu::PauseMenu::new(
            pause_menu::Variant::FreeRace,
            false,
            false,
            Default::default(),
        ))
        .add_systems(
            Update,
            (input::sample, pause_menu::update, drive_actions, drive_tick).chain(),
        );
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::ArrowUp);
    for _ in 0..120 {
        app.update();
    }
    assert_eq!(app.world().resource::<Driving>().runtime.ticks, 120);
    assert!(
        app.world().resource::<Driving>().runtime.velocity()[..3]
            .iter()
            .map(|v| v * v)
            .sum::<f32>()
            > 1.
    );
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::ArrowLeft);
    app.update();
    assert_eq!(
        app.world()
            .resource::<Driving>()
            .runtime
            .state
            .car
            .owner
            .vehicle[0xe30 / 4],
        1f32.to_bits()
    );
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .release(KeyCode::ArrowLeft);
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::ArrowRight);
    app.update();
    assert_eq!(
        app.world()
            .resource::<Driving>()
            .runtime
            .state
            .car
            .owner
            .vehicle[0xe30 / 4],
        (-1f32).to_bits()
    );
    let before_pause = app.world().resource::<Driving>().runtime.lap.clone();
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::KeyP);
    app.update();
    assert!(app.world().resource::<Driving>().paused);
    assert_eq!(app.world().resource::<Driving>().runtime.ticks, 122);
    // This minimal test app has no input plugin to clear just-pressed P
    // between updates; model the release rather than toggling each frame.
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .reset_all();
    for _ in 0..4 {
        app.update();
    }
    assert_eq!(app.world().resource::<Driving>().runtime.lap, before_pause);
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .reset_all();
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::KeyR);
    app.update();
    assert_eq!(app.world().resource::<Driving>().runtime.ticks, 1);
    assert!(
        app.world()
            .resource::<Driving>()
            .runtime
            .lap
            .as_ref()
            .unwrap()
            .elapsed()
            .is_none()
    );
    assert!(
        app.world()
            .resource::<Driving>()
            .runtime
            .lap
            .as_ref()
            .unwrap()
            .best_lap
            .is_none()
    );
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .reset_all();
    // An inconsistent authoritative owner must pause, preserve its tick,
    // and allow the same R path to restore a valid source world.
    app.world_mut()
        .resource_mut::<Driving>()
        .runtime
        .state
        .car
        .owner
        .vehicle[0x15a0 / 4] = 0;
    let before_failure = app.world().resource::<Driving>().runtime.lap.clone();
    app.update();
    assert!(app.world().resource::<Driving>().failure.is_some());
    assert_eq!(app.world().resource::<Driving>().runtime.ticks, 1);
    app.update();
    assert_eq!(
        app.world().resource::<Driving>().runtime.lap,
        before_failure
    );
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::KeyR);
    app.update();
    assert!(app.world().resource::<Driving>().failure.is_none());
    assert_eq!(app.world().resource::<Driving>().runtime.ticks, 1);
    // Exercise the actual keyboard path, not just the runtime control flag.
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .reset_all();
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::ArrowUp);
    for _ in 0..120 {
        app.update();
    }
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .reset_all();
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::Space);
    app.update();
    let driving = app.world().resource::<Driving>();
    assert!(driving.last_controls.unwrap().handbrake);
    assert!(
        driving.runtime.state.car.frame.view[0x28 / 4..0x30 / 4]
            .iter()
            .all(|v| f32::from_bits(*v) > 1000.)
    );
    // The idling engine launches immediately, so 120 throttle ticks reach a
    // higher speed than the former zero-RPM crank; allow a bounded stop.
    let speed_squared = |app: &App| {
        app.world().resource::<Driving>().runtime.velocity()[..3]
            .iter()
            .map(|v| v * v)
            .sum::<f32>()
    };
    let mut stop_ticks = 1;
    while speed_squared(&app) >= 0.01 {
        app.update();
        stop_ticks += 1;
        assert!(stop_ticks <= 300, "handbrake did not stop the car");
    }
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .reset_all();
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::KeyR);
    app.update();
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .reset_all();
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::ArrowDown);
    for _ in 0..120 {
        app.update();
    }
    let driving = app.world().resource::<Driving>();
    assert_eq!(driving.segment, 3);
    assert_eq!(driving.runtime.state.car.owner.vehicle[0x196c / 4], 9);
    let p = driving.runtime.pose();
    let v = driving.runtime.velocity();
    assert!(v[0] * p[8] + v[1] * p[9] + v[2] * p[10] < -1.);
    // A terminal car keeps advancing instead of entering the failure pause.
    // Original terminal production is separately compared against 9F3E80;
    // here exercise the actual app controls, source sync and reset consumer.
    {
        let mut driving = app.world_mut().resource_mut::<Driving>();
        driving.runtime.state.car.owner.vehicle[0xd234 / 4] = 3;
        driving.runtime.state.car.owner.vehicle[0xd238 / 4] = 2;
    }
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .reset_all();
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::ArrowUp);
    let before = app.world().resource::<Driving>().runtime.ticks;
    for _ in 0..3 {
        app.update();
    }
    let driving = app.world().resource::<Driving>();
    assert!(driving.failure.is_none());
    assert_eq!(driving.runtime.ticks, before + 3);
    assert_eq!(
        driving.runtime.state.car.owner.vehicle[0x226c / 4],
        1f32.to_bits()
    );
    assert_eq!(
        driving.runtime.state.car.owner.vehicle[0xe1c / 4],
        0f32.to_bits()
    );
    assert_eq!(
        terminal_damage_message(&driving.runtime).as_deref(),
        Some("Terminal front-left wheel damage; controls disabled; R resets")
    );
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .reset_all();
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::KeyR);
    app.update();
    let driving = app.world().resource::<Driving>();
    assert!(driving.failure.is_none());
    assert_eq!(driving.runtime.ticks, 1);
    assert_eq!(driving.runtime.terminal_wheel(), None);
    assert_eq!(terminal_damage_message(&driving.runtime), None);
}

/// The race start as heard, offline: the real engine, tyre, HUD and
/// collision sources fed by their grid-app systems and drive_tick
/// through the start-light countdown and 3 s of full throttle, each
/// decoder pulled one 16 ms block per vehicle tick (no audio device).
/// The player's engine idles and revs on the grid, the lights beep, the
/// tyres sound after GO and a solo start makes no collision sound. F515:
/// every BMW engine decoder failed in the first ticks (a pair restart's
/// raw pitch 0.4955 failed the controller's input check) and the
/// prototype raced in silence.
#[test]
#[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
fn race_start_audio_mix_is_audible() {
    std::thread::Builder::new()
        .stack_size(64 * 1024 * 1024)
        .spawn(|| {
            let root = std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT required");
            let route = Route::new("tracks/japan/shibuya/route_0").unwrap();
            // The failing car and the default car; every failure of both
            // is reported.
            let failures: Vec<String> = ["bmw", "lac"]
                .into_iter()
                .flat_map(|stem| race_start_mix(Path::new(&root), &route, stem))
                .collect();
            assert!(failures.is_empty(), "{failures:#?}");
        })
        .unwrap()
        .join()
        .unwrap();
}

/// Backlog row 70: the location ambience (AUDIO_RESEARCH §30) and the crowds (§31) at
/// Washington (loc_usa). Parked on the grid the field fills and its loops
/// play near their minVol; a pause and a drive failure silence them and
/// they return after each. Prints each window's RMS beside the engine's.
/// (The speed fade is `ambience_audio`'s field test: this harness has no
/// track geometry, so the car cannot drive here.)
#[test]
#[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
fn location_ambience_plays_fades_and_pauses() {
    std::thread::Builder::new()
        .stack_size(64 * 1024 * 1024)
        .spawn(|| {
            let root = std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT required");
            let failures = ambience_windows(Path::new(&root));
            assert!(failures.is_empty(), "{failures:#?}");
        })
        .unwrap()
        .join()
        .unwrap();
}

fn ambience_audio_fixture(root: &Path) -> App {
    use grid_tools::{
        source_vehicle::{Controls, DELTA},
        time_trial::State,
    };
    let route = Route::new("tracks/usa/washington/route_0").unwrap();
    let model = CarModel::new("lac").unwrap();
    let mut runtime = grid_tools::source_vehicle::Runtime::load(root, &route, &model, "slot_00", 200679).unwrap();
    runtime.enable_lap_timing(root).unwrap();
    let start = StartSequence::load(root, &route).unwrap();
    let mut trial = time_trial::Trial::new(1, grid_tools::time_trial::Mode::Wheels, false).unwrap();
    trial.state = State::new(1, f64::from(DELTA), start.seconds).unwrap();
    let mix = Some(std::sync::Arc::new(grid_tools::audio_mix::Table::load(root).unwrap()));
    let location = grid_tools::ambience_audio::location(root, &route).unwrap().unwrap();
    let play = grid_tools::ambience_audio::AutoPlay::load(root, &location).unwrap().unwrap();
    let step = Duration::from_secs_f64(f64::from(DELTA));
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default()))
        .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(step))
        .insert_resource(Time::<Fixed>::from_duration(step))
        .insert_resource(start)
        .insert_resource(trial)
        .insert_resource(Driving {
            shown: ShownPoses::default(),
            runtime,
            geometry: None,
            paused: false,
            failure: None,
            notices: Vec::new(),
            scripted_ticks: Some(72_000),
            scripted: Controls::default(),
            handbrake_from: None,
            last_controls: None,
            segment: 0,
            started: Instant::now(),
            opponents: None,
            auto_reset: Default::default(),
            reset_line: None,
            reset_tracker: None,
        })
        .insert_resource(input::Actions::new(input::ActionMap::keyboard(), input::Pads::Off))
        .init_resource::<input::ShiftQueue>()
        .init_resource::<ButtonInput<KeyCode>>()
        .add_systems(FixedUpdate, drive_tick)
        .init_asset::<engine_sound::EngineSource>()
        .init_asset::<ambience_sound::AmbienceSource>()
        .init_asset::<crowd_sound::CrowdSource>();
    let bank = grid_tools::engine_audio_continuous::Bank::load(root, &model).unwrap();
    engine_sound::install_systems(&mut app, vec![Some(bank)], mix.clone());
    ambience_sound::install_systems(&mut app, play, mix.clone());
    let cells = grid_tools::crowd_audio::Cells::load(root, &route).unwrap();
    crowd_sound::install_systems(&mut app, grid_tools::crowd_audio::Bank::load(root).unwrap(), cells, mix);
    app
}

fn fixture_decoder<T: Asset + Decodable>(app: &mut App) -> T::Decoder {
    let world = app.world_mut();
    let handle = world.query::<&AudioPlayer<T>>().single(world).unwrap().0.clone();
    world.resource::<Assets<T>>().get(&handle).unwrap().decoder()
}

fn ambience_windows(root: &Path) -> Vec<String> {
    use grid_tools::{engine_audio_continuous::BLOCK, source_vehicle::DELTA};

    let mut app = ambience_audio_fixture(root);
    app.update();
    let mut sources: [Box<dyn Iterator<Item = f32>>; 3] = [
        Box::new(fixture_decoder::<engine_sound::EngineSource>(&mut app)),
        Box::new(fixture_decoder::<ambience_sound::AmbienceSource>(&mut app)),
        Box::new(fixture_decoder::<crowd_sound::CrowdSource>(&mut app)),
    ];
    let mut frame = |app: &mut App, throttle: f32| -> [f64; 3] {
        app.world_mut().resource_mut::<Driving>().scripted.throttle = throttle;
        app.update();
        let mut sums = [0f64; 3];
        for _ in 0..BLOCK * 2 {
            for (k, source) in sources.iter_mut().enumerate() {
                let v = f64::from(source.next().unwrap_or(f32::NAN));
                sums[k] += v * v;
            }
        }
        sums
    };
    let second = (1. / DELTA) as usize;
    let rms = |frames: &[[f64; 3]], k: usize| {
        (frames.iter().map(|f| f[k]).sum::<f64>() / (frames.len() * BLOCK * 2).max(1) as f64).sqrt()
    };
    let active = |app: &App| ambience_sound::active(app.world().resource::<ambience_sound::AmbienceSound>());
    let mut failures = Vec::new();
    let mut window = |app: &mut App, name: &str, seconds: usize, throttle: f32| -> [f64; 2] {
        let frames: Vec<_> = (0..seconds * second).map(|_| frame(app, throttle)).collect();
        let last = &frames[frames.len() - second..];
        let (engine, ambience, crowd) = (rms(last, 0), rms(last, 1), rms(last, 2));
        let (voices, excitement) = crowd_sound::state(app.world().resource::<crowd_sound::CrowdSound>());
        let pose = app.world().resource::<Driving>().runtime.pose();
        let nearest = crowd_sound::nearest(app.world().resource::<crowd_sound::CrowdSound>(), [pose[12], pose[13], pose[14]]);
        let speed = grid_tools::ambience_audio::Listener::of(
            &app.world().resource::<Driving>().runtime.pose(),
            app.world().resource::<Driving>().runtime.velocity(),
        )
        .speed;
        println!(
            "ambience_windows version=2 window={name} speed={speed:.1} active={} engine={engine:.5} ambience={ambience:.5} crowd={crowd:.5} crowd_voices={voices} excitement={excitement} car={:?} nearest_cell={nearest:?}",
            active(app),
            [pose[12], pose[13], pose[14]]
        );
        [ambience, crowd]
    };
    let [parked, crowd] = window(&mut app, "parked", 12, 0.);
    if parked < 1e-4 {
        failures.push(format!("parked: the ambience is silent: rms {parked:.5}"));
    }
    if crowd < 1e-4 {
        failures.push(format!("parked: the crowd is silent: rms {crowd:.5}"));
    }
    // A hard wall hit beside the nearest crowd (AUDIO_RESEARCH §34): the recoil broadcasts
    // on the next tick and the gasp walks the 35 query entries, one start per tick.
    let pose = app.world().resource::<Driving>().runtime.pose();
    crowd_sound::hit_wall_near(app.world_mut(), [pose[12], pose[13], pose[14]]);
    app.update();
    if !crowd_sound::gasping(app.world().resource::<crowd_sound::CrowdSound>()) {
        failures.push("recoil: a hard wall hit beside the crowd starts no gasp".to_owned());
    }
    window(&mut app, "gasp", 1, 0.);
    if crowd_sound::gasping(app.world().resource::<crowd_sound::CrowdSound>()) {
        failures.push("recoil: the gasp still runs after a second".to_owned());
    }
    type Stop = fn(&mut Driving, bool);
    let stops: [(&str, Stop); 2] = [
        ("paused", |d, on| d.paused = on),
        ("failure", |d, on| d.failure = on.then(|| "test".to_owned())),
    ];
    for (name, stop) in stops {
        stop(&mut app.world_mut().resource_mut::<Driving>(), true);
        let held = window(&mut app, name, 2, 0.);
        if held.iter().any(|&v| v > 1e-4) {
            failures.push(format!("{name}: ambience or crowd still sounds: rms {held:?}"));
        }
        stop(&mut app.world_mut().resource_mut::<Driving>(), false);
        let back = window(&mut app, &format!("{name}_resumed"), 4, 0.);
        if back.iter().any(|&v| v < 1e-4) {
            failures.push(format!("{name}: ambience or crowd does not return: rms {back:?}"));
        }
    }
    // Backlog row 274: the race's end stops the cars, not the place and its stands. The
    // results' EndOfRace mode takes the ambience and leaves the crowd.
    app.world_mut().resource_mut::<time_trial::Trial>().solo_retired = true;
    let over = window(&mut app, "race_over", 4, 0.);
    if over.iter().any(|&v| v < 1e-4) {
        failures.push(format!("race over: ambience or crowd is silent: rms {over:?}"));
    }
    let mut post = post_race::PostRace::new(pause_menu::Variant::TestDrive);
    post.stage = post_race::Stage::Results;
    app.insert_resource(post);
    let [ambience, crowd] = window(&mut app, "results", 6, 0.);
    if ambience > over[0] * 0.05 || crowd < 1e-4 {
        failures.push(format!("results: ambience {ambience:.5}, crowd {crowd:.5}"));
    }
    failures
}

/// Device-free mixer coverage for ordinary replay on the purchased Washington grid.
#[test]
#[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
fn crowd_replay_audio_follows_flow_and_drops_stale_output() {
    std::thread::Builder::new()
        .stack_size(64 * 1024 * 1024)
        .spawn(|| {
            let root = std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT required");
            replay_crowd_windows(Path::new(&root));
        })
        .unwrap()
        .join()
        .unwrap();
}

fn replay_crowd_windows(root: &Path) {
    use crate::replay::{Kind, Origin, Replay, frame, seconds, stream};
    use grid_tools::{
        audio_mix,
        engine_audio_continuous::BLOCK,
        source_vehicle::DELTA,
    };

    let mut app = ambience_audio_fixture(root);
    app.world_mut().remove_resource::<time_trial::Trial>();
    // Hold the live engine at the grid. Sound now requires a shown replay car.
    app.world_mut().resource_mut::<Driving>().paused = true;
    let near = Mat4::from_cols_array(&app.world().resource::<Driving>().runtime.pose());
    let mut far = near;
    far.w_axis.y += 1000.;
    let mut encoder = frame::Encoder::default();
    let mut recording = stream::Stream::new(stream::Limits::default(), None);
    for (tick, pose) in [(100, far), (200, near)] {
        let mut car = frame::tests::car(0., 0.);
        car.pose = frame::Pose::from_mat4(pose);
        car.velocity = Vec3::ZERO;
        let sample = frame::Snapshot {
            tick,
            cars: vec![car],
            props: None,
            touches: Vec::new(), shots: Vec::new(),
        };
        let bytes = encoder.encode(&sample, recording.next());
        assert!(recording.push(tick, &bytes));
    }
    app.insert_resource(Replay::new(recording, None));
    app.update();

    let mut decoder = fixture_decoder::<crowd_sound::CrowdSource>(&mut app);
    let second = (1. / DELTA).round() as usize;
    // Measure the last second after the mode and mixer gain glide settle.
    let mut rms = |app: &mut App, duration: usize| {
        let mut energy = 0.;
        for tick in 0..duration * second {
            app.update();
            for _ in 0..BLOCK * 2 {
                let sample = f64::from(decoder.next().unwrap());
                if tick >= (duration - 1) * second {
                    energy += sample * sample;
                }
            }
        }
        (energy / (second * BLOCK * 2) as f64).sqrt()
    };
    let show_near = |app: &mut App, origin: Origin| {
        let mut replay = app.world_mut().resource_mut::<Replay>();
        replay.finish();
        let views = crate::camera::Views::fallback();
        assert!(replay.start(Kind::Instant, origin, true, &views));
        let shown = replay.snapshot(1).expect("recorded near-grid sample");
        replay.session.as_mut().unwrap().shown = Some(shown);
    };
    let mode = |app: &App| {
        app.world().resource::<engine_sound::AudioMode>().0.lock().unwrap().mode()
    };

    show_near(&mut app, Origin::Race);
    let live_replay = rms(&mut app, 12);
    assert_eq!(mode(&app), audio_mix::NORMAL);
    assert!(live_replay > 1e-4, "ordinary replay crowd RMS {live_replay}");

    show_near(&mut app, Origin::PauseMenu);
    // A replay from the pause menu plays in the Normal mix (0x429640), like the others.
    let paused_replay = rms(&mut app, 3);
    assert_eq!(mode(&app), audio_mix::NORMAL);
    assert!(paused_replay > 1e-4, "pause-origin replay crowd RMS {paused_replay}");

    show_near(&mut app, Origin::Results);
    let results_replay = rms(&mut app, 3);
    assert_eq!(mode(&app), audio_mix::NORMAL);
    assert!(results_replay > 1e-4, "results replay crowd RMS {results_replay}");
    assert_eq!(app.world_mut().resource_mut::<Replay>().finish(), Some(Origin::Results));
    let exited = rms(&mut app, 2);
    assert!(exited < 1e-4, "held simulation after Replay Exit still sounds: RMS {exited}");

    show_near(&mut app, Origin::Race);
    let before_cut = rms(&mut app, 3);
    assert!(before_cut > 1e-4, "reopened replay crowd RMS {before_cut}");
    // Abandon the near-grid future and hold the recorded far-away frame.
    {
        let mut replay = app.world_mut().resource_mut::<Replay>();
        assert!(replay.cut(0, 100));
        replay.freeze(seconds(100));
        let shown = replay.snapshot(0).expect("retained far sample");
        replay.session.as_mut().unwrap().shown = Some(shown);
        assert!(replay.snapshot(1).is_none());
    }
    let after_cut = rms(&mut app, 2);
    assert_eq!(mode(&app), audio_mix::NORMAL);
    println!(
        "crowd_replay_pcm race={live_replay:.6} pause={paused_replay:.6} results={results_replay:.6} exit={exited:.6} before_cut={before_cut:.6} after_cut={after_cut:.6}"
    );
    assert!(after_cut < 1e-4, "replay cut kept discarded crowd output: RMS {after_cut}");
}

/// Backlog row 95: a loop must not hold its last level once the vehicle
/// ticks stop (pause, a drive failure, the frozen race end after a wreck).
/// The Lacetti at Shibuya drives off the grid while a loop plays on the
/// collision source, its level re-sent on every tick as a scrape or a
/// damage loop is (the engine-damage word is rewritten each tick, so it
/// is fed directly). Each stop runs 2 s and every decoder's last second
/// is measured; the loop returns when the ticks run again. Last, the race
/// end: the trial reaches a time limit, the race freezes for good
/// (`drive_tick::race_frozen`) and every voice must fall silent with it.
#[test]
#[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
fn looping_voices_fall_silent_when_the_ticks_stop() {
    std::thread::Builder::new()
        .stack_size(64 * 1024 * 1024)
        .spawn(|| {
            let root = std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT required");
            let failures = held_loops(Path::new(&root));
            assert!(failures.is_empty(), "{failures:#?}");
        })
        .unwrap()
        .join()
        .unwrap();
}

fn held_loops(root: &Path) -> Vec<String> {
    use grid_tools::{
        engine_audio_continuous::BLOCK,
        source_vehicle::{Controls, DELTA},
        time_trial::State,
    };
    let route = Route::new("tracks/japan/shibuya/route_0").unwrap();
    let model = CarModel::new("lac").unwrap();
    let mut runtime = grid_tools::source_vehicle::Runtime::load(root, &route, &model, "slot_00", 200679).unwrap();
    runtime.enable_lap_timing(root).unwrap();
    let start = StartSequence::load(root, &route).unwrap();
    let mut trial = time_trial::Trial::new(1, grid_tools::time_trial::Mode::Wheels, false).unwrap();
    trial.state = State::new(1, f64::from(DELTA), start.seconds).unwrap();
    let mix = Some(std::sync::Arc::new(grid_tools::audio_mix::Table::load(root).unwrap()));
    let step = Duration::from_secs_f64(f64::from(DELTA));
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default()))
        .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(step))
        .insert_resource(Time::<Fixed>::from_duration(step))
        .insert_resource(start)
        .insert_resource(trial)
        .insert_resource(Driving {
            shown: ShownPoses::default(),
            runtime,
            geometry: None,
            paused: false,
            failure: None,
            notices: Vec::new(),
            scripted_ticks: Some(72_000),
            scripted: Controls::default(),
            handbrake_from: None,
            last_controls: None,
            segment: 0,
            started: Instant::now(),
            opponents: None,
            auto_reset: Default::default(),
            reset_line: None,
            reset_tracker: None,
        })
        .insert_resource(input::Actions::new(input::ActionMap::keyboard(), input::Pads::Off))
        .init_resource::<input::ShiftQueue>()
        .init_resource::<ButtonInput<KeyCode>>()
        .add_systems(FixedUpdate, drive_tick)
        .init_asset::<engine_sound::EngineSource>()
        .init_asset::<tyre_sound::TyreSource>()
        .init_asset::<collision_sound::CollisionSource>();
    let bank = grid_tools::engine_audio_continuous::Bank::load(root, &model).unwrap();
    engine_sound::install_systems(&mut app, vec![Some(bank)], mix.clone());
    collision_sound::install_systems(
        &mut app,
        grid_tools::collision_audio::Bank::load(root).unwrap(),
        mix.clone(),
        vec![grid_tools::collision_audio::Heights::of(root, &model).unwrap()],
        vec![collision_sound::OFFSETS],
        vec![0],
        vec![[false; 2]],
    );
    tyre_sound::install_systems(&mut app, grid_tools::tyre_audio::Bank::load(root).unwrap(), mix);
    // A window run's start hold: no tick until the warm-up is done (row 273).
    app.init_resource::<pipeline_warmup::StartHold>().init_resource::<pipeline_warmup::Warmup>();
    app.update();
    fn decoder<T: Asset + Decodable>(app: &mut App) -> T::Decoder {
        let world = app.world_mut();
        // The collision sounds have two voices: the last one is the player's own hits.
        let handle = world.query::<&AudioPlayer<T>>().iter(world).last().unwrap().0.clone();
        world.resource::<Assets<T>>().get(&handle).unwrap().decoder()
    }
    let mut sources: [Box<dyn Iterator<Item = f32>>; 3] = [
        Box::new(decoder::<engine_sound::EngineSource>(&mut app)),
        Box::new(decoder::<tyre_sound::TyreSource>(&mut app)),
        Box::new(decoder::<collision_sound::CollisionSource>(&mut app)),
    ];
    const NAMES: [&str; 3] = ["engine", "tyres", "collision"];
    // One frame: one update and one 16 ms block of every source; the
    // sources' sums of squares.
    let mut frame = |app: &mut App, looping: bool| -> [f64; 3] {
        app.world_mut().resource_mut::<Driving>().scripted.throttle = 1.;
        let driving = app.world().resource::<Driving>();
        let ended = app.world().resource::<time_trial::Trial>().finished();
        let held = app.world().resource::<pipeline_warmup::StartHold>().holding();
        if looping && !driving.paused && driving.failure.is_none() && !ended && !script_ended(driving) && !held {
            collision_sound::test_loop(app.world().resource::<collision_sound::CollisionSound>(), 0.3);
        }
        app.update();
        let mut sums = [0f64; 3];
        for _ in 0..BLOCK * 2 {
            for (k, source) in sources.iter_mut().enumerate() {
                let v = f64::from(source.next().unwrap_or(f32::NAN));
                sums[k] += v * v;
            }
        }
        sums
    };
    let second = (1. / DELTA) as usize;
    let rms = |frames: &[[f64; 3]], k: usize| {
        (frames.iter().map(|f| f[k]).sum::<f64>() / (frames.len() * BLOCK * 2).max(1) as f64).sqrt()
    };
    let mut failures = Vec::new();
    // The start hold: the idling grid stays silent behind the cover (the
    // original's Paused mix while it loads the world), then the race starts.
    let held: Vec<_> = (0..2 * second).map(|_| frame(&mut app, false)).collect();
    let levels: Vec<f64> = (0..3).map(|k| rms(&held[second..], k)).collect();
    println!("held_loops version=1 window=start_hold engine={:.5} tyres={:.5} collision={:.5}", levels[0], levels[1], levels[2]);
    for (k, l) in levels.iter().enumerate() {
        if *l > 1e-4 {
            failures.push(format!("start hold: {} sounds behind the cover: rms {l:.5}", NAMES[k]));
        }
    }
    if app.world().resource::<Driving>().runtime.ticks != 0 {
        failures.push("start hold: a tick ran behind the cover".to_owned());
    }
    app.world_mut().remove_resource::<pipeline_warmup::Warmup>();
    // The countdown, then 2 s driving with the loop.
    let mut n = 0;
    while !app.world().resource::<time_trial::Trial>().driving() {
        frame(&mut app, false);
        n += 1;
        assert!(n < 2000, "no green light");
    }
    let driving: Vec<_> = (0..2 * second).map(|_| frame(&mut app, true)).collect();
    let level = rms(&driving[second..], 2);
    println!("held_loops version=1 window=driving engine={:.5} tyres={:.5} collision={level:.5}", rms(&driving[second..], 0), rms(&driving[second..], 1));
    if level < 1e-3 {
        failures.push(format!("the loop is not audible while driving: rms {level:.5}"));
    }
    type Stop = fn(&mut Driving, bool);
    let stops: [(&str, Stop); 3] = [
        ("pause", |d, on| d.paused = on),
        ("failure", |d, on| d.failure = on.then(|| "test".to_owned())),
        // The driving script's end (row 273); off, the script runs on.
        ("script_end", |d, on| d.scripted_ticks = Some(if on { d.runtime.ticks } else { 72_000 })),
    ];
    for (name, stop) in stops {
        stop(&mut app.world_mut().resource_mut::<Driving>(), true);
        let held: Vec<_> = (0..2 * second).map(|_| frame(&mut app, true)).collect();
        let levels: Vec<f64> = (0..3).map(|k| rms(&held[second..], k)).collect();
        println!(
            "held_loops version=1 window={name} engine={:.5} tyres={:.5} collision={:.5}",
            levels[0], levels[1], levels[2]
        );
        for (k, l) in levels.iter().enumerate() {
            if *l > 1e-4 {
                failures.push(format!("{name}: {} still sounds after 1 s: rms {l:.5}", NAMES[k]));
            }
        }
        stop(&mut app.world_mut().resource_mut::<Driving>(), false);
        let back: Vec<_> = (0..second).map(|_| frame(&mut app, true)).collect();
        let back = rms(&back[second / 2..], 2);
        println!("held_loops version=1 window={name}_resumed collision={back:.5}");
        if back < 1e-3 {
            failures.push(format!("{name}: the loop does not return: rms {back:.5}"));
        }
    }
    // The race end: the limit falls a few ticks ahead; the loop is re-sent
    // until the ticks stop, as the collision source's owner does.
    {
        let mut trial = app.world_mut().resource_mut::<time_trial::Trial>();
        let limit = (trial.state.elapsed() + 0.05).max(1.);
        trial.state = trial.state.clone().with_time_limit(limit).unwrap();
    }
    let ended: Vec<_> = (0..3 * second).map(|_| frame(&mut app, true)).collect();
    if !app.world().resource::<time_trial::Trial>().finished() {
        failures.push("race end: the time limit did not finish the trial".to_owned());
    }
    let levels: Vec<f64> = (0..3).map(|k| rms(&ended[2 * second..], k)).collect();
    println!(
        "held_loops version=1 window=race_end engine={:.5} tyres={:.5} collision={:.5}",
        levels[0], levels[1], levels[2]
    );
    for (k, l) in levels.iter().enumerate() {
        if *l > 1e-4 {
            failures.push(format!("race end: {} still sounds after 2 s: rms {l:.5}", NAMES[k]));
        }
    }
    failures
}

/// One car's race start (see `race_start_audio_mix_is_audible`); the
/// failed checks.
fn race_start_mix(root: &Path, route: &Route, stem: &str) -> Vec<String> {
    use bevy::audio::Source;
    use grid_tools::{
        engine_audio::RATE,
        engine_audio_continuous::BLOCK,
        source_vehicle::{Controls, DELTA},
        time_trial::State,
    };
    let model = CarModel::new(stem).unwrap();
    let mut runtime =
        grid_tools::source_vehicle::Runtime::load(root, route, &model, "slot_00", 200679)
            .unwrap();
    runtime.enable_lap_timing(root).unwrap();
    // Track and prop contacts as in the owner's build, when available.
    let geometry = crate::dev::var_os("GRID_CONTACT_DIRECTIONS").map(|path| {
        runtime
            .prepare_body_geometry(root, &grid_formats::game_fs::read(path).unwrap())
            .unwrap()
    });
    let start = StartSequence::load(root, route).unwrap();
    let mut trial =
        time_trial::Trial::new(1, grid_tools::time_trial::Mode::Wheels, false).unwrap();
    // The race countdown: the route's start-light time.
    trial.state = State::new(1, f64::from(DELTA), start.seconds).unwrap();
    let mix = Some(std::sync::Arc::new(
        grid_tools::audio_mix::Table::load(root).unwrap(),
    ));
    let step = Duration::from_secs_f64(f64::from(DELTA));
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default()))
        .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(step))
        .insert_resource(Time::<Fixed>::from_duration(step))
        .insert_resource(start.clone())
        .insert_resource(trial)
        .insert_resource(Driving {
            shown: ShownPoses::default(),
            runtime,
            geometry,
            paused: false,
            failure: None,
            notices: Vec::new(),
            // `--drive-ticks N --throttle T`: the scripted controls.
            scripted_ticks: Some(72_000),
            scripted: Controls::default(),
            handbrake_from: None,
            last_controls: None,
            segment: 0,
            started: Instant::now(),
            opponents: None,
            auto_reset: Default::default(),
            reset_line: None,
            reset_tracker: None,
        })
        .insert_resource(input::Actions::new(
            input::ActionMap::keyboard(),
            input::Pads::Off,
        ))
        .init_resource::<input::ShiftQueue>()
        .init_resource::<ButtonInput<KeyCode>>()
        .add_systems(FixedUpdate, drive_tick)
        .init_asset::<engine_sound::EngineSource>()
        .init_asset::<tyre_sound::TyreSource>()
        .init_asset::<hud_sound::HudSource>()
        .init_asset::<collision_sound::CollisionSource>();
    let bank = grid_tools::engine_audio_continuous::Bank::load(root, &model).unwrap();
    engine_sound::install_systems(&mut app, vec![Some(bank.clone())], mix.clone());
    // An opponent of the same model on the next grid slot, 3 m to the
    // side, driven with the player's controls: its engine voice on the AI
    // group (4223D0), within the 10 m Engine/Exhaust minimum distance
    // (0 dB), panned from the chase_close camera behind the player
    // (position (0, 1.72, -4.74) in the car). AUDIO_RESEARCH §11/§19.
    let beside = [3f32, 0., 0.];
    let chase_close = [0f32, 1.7227, -4.7393];
    let opponent_pan = stereo::Pan::centre();
    opponent_pan.set(voice_out::front(grid_tools::audio_mix::pan_gains(std::array::from_fn(|k| beside[k] - chase_close[k]))));
    let mut opponent = engine_sound::TestVoice::new(bank, opponent_pan);
    collision_sound::install_systems(
        &mut app,
        grid_tools::collision_audio::Bank::load(root).unwrap(),
        mix.clone(),
        vec![grid_tools::collision_audio::Heights::of(root, &model).unwrap()],
        vec![collision_sound::OFFSETS],
        vec![0],
        vec![[false; 2]],
    );
    hud_sound::install_systems(&mut app, grid_tools::hud_audio::Bank::load(root).unwrap(), mix.clone());
    tyre_sound::install_systems(&mut app, grid_tools::tyre_audio::Bank::load(root).unwrap(), mix);
    // Startup spawns the players; their decoders play from here on.
    app.update();
    fn decoder<T: Asset + Decodable>(app: &mut App) -> T::Decoder {
        let world = app.world_mut();
        // The collision sounds have two voices: the last one is the player's own hits.
        let handle = world.query::<&AudioPlayer<T>>().iter(world).last().unwrap().0.clone();
        world.resource::<Assets<T>>().get(&handle).unwrap().decoder()
    }
    let mut engine = decoder::<engine_sound::EngineSource>(&mut app);
    let mut others: [Box<dyn Iterator<Item = f32>>; 3] = [
        Box::new(decoder::<tyre_sound::TyreSource>(&mut app)),
        Box::new(decoder::<hud_sound::HudSource>(&mut app)),
        Box::new(decoder::<collision_sound::CollisionSource>(&mut app)),
    ];
    assert_eq!((engine.channels().get(), engine.sample_rate().get()), (2, RATE));
    const NAMES: [&str; 4] = ["engine", "tyres", "hud", "collision"];
    // Per vehicle tick and source: sum of squares, peak, samples.
    let mut blocks: Vec<[(f64, f32, usize); 4]> = Vec::new();
    // Per vehicle tick: the opponent's left and right sums of squares.
    let mut opponent_blocks: Vec<[f64; 2]> = Vec::new();
    // (player engine/exhaust, opponent AI) group levels in dB, sampled
    // on the last countdown tick and at the end.
    let mut levels = [([f32::NAN; 2], [f32::NAN; 2]); 2];
    let opponent_bus = |app: &App| {
        let table = app.world().resource::<engine_sound::EngineSound>().table.clone().unwrap();
        let modes = app.world().resource::<engine_sound::AudioMode>().0.lock().unwrap().clone();
        engine_sound::bus_levels(
            Some(&table),
            &modes,
            grid_tools::audio_mix::Camera::Chase,
            [grid_tools::audio_mix::AI; 2],
            0.,
            [beside[0]; 2],
        )
    };
    let mut failures = Vec::new();
    let mut green = None;
    let idle = (1. / DELTA) as u64;
    let after = (3. / DELTA) as u64;
    while green.is_none_or(|g| (blocks.len() as u64) < g + after) {
        let tick = app.world().resource::<Driving>().runtime.ticks;
        // Idle on the grid for a second, then the throttle held through
        // the countdown and after GO.
        app.world_mut().resource_mut::<Driving>().scripted.throttle =
            if tick < idle { 0. } else { 1. };
        app.update();
        let driving = app.world().resource::<Driving>();
        if let Some(failure) = &driving.failure {
            failures.push(format!("{stem}: drive failure {failure}"));
            break;
        }
        let ticks = driving.runtime.ticks;
        let control = app.world().resource::<engine_sound::EngineSound>().control(driving);
        opponent.push(control);
        let bus = opponent_bus(&app);
        opponent.set_bus(bus);
        let player_bus = app.world().resource::<engine_sound::EngineSound>().bus_db();
        if green.is_none() && app.world().resource::<time_trial::Trial>().driving() {
            green = Some(ticks);
        }
        levels[usize::from(green.is_some())] = (player_bus, bus);
        for _ in blocks.len() as u64..ticks {
            let mut block = [(0., 0f32, 0); 4];
            for _ in 0..BLOCK * 2 {
                let mut add = |k: usize, value: Option<f32>| {
                    let value = value.unwrap_or(f32::NAN);
                    let b: &mut (f64, f32, usize) = &mut block[k];
                    b.0 += f64::from(value) * f64::from(value);
                    b.1 = b.1.max(value.abs());
                    b.2 += 1;
                };
                add(0, engine.next());
                for (k, source) in others.iter_mut().enumerate() {
                    add(k + 1, source.next());
                }
            }
            blocks.push(block);
            let mut pair = [0f64; 2];
            for _ in 0..BLOCK {
                for value in &mut pair {
                    let v = f64::from(opponent.decoder.next().unwrap_or(f32::NAN));
                    *value += v * v;
                }
            }
            opponent_blocks.push(pair);
            if let Some(error) = engine.inner.failure()
                && !failures.iter().any(|f: &String| f.contains("decoder failed"))
            {
                failures.push(format!("{stem}: engine decoder failed at tick {}: {error}", blocks.len()));
            }
        }
        assert!(blocks.len() < 2000, "{stem}: no green light");
    }
    if app.world().resource::<engine_sound::EngineSound>().muted {
        failures.push(format!("{stem}: engine muted after a decoder failure"));
    }
    let green = green.unwrap_or(blocks.len() as u64) as usize;
    let second = (1. / DELTA) as usize;
    // (window, from tick, to tick, sources with their minimum RMS and
    // peak). The minima are about 10x below the levels measured on
    // Shibuya route 0 (BMW / Lacetti, F515): engine idle RMS 0.058 /
    // 0.050, revving 0.27 / 0.22, after GO 0.20 / 0.19; lights 0.055,
    // green light 0.125; tyres after GO 0.099 / 0.082.
    type Window<'a> = (&'a str, usize, usize, &'a [(usize, f64, f32)]);
    let windows: [Window; 5] = [
        ("idle", 8, idle as usize, &[(0, 5e-3, 1e-2)]),
        ("countdown_throttle", idle as usize, green, &[(0, 2e-2, 5e-2)]),
        ("countdown_lights", 0, green, &[(2, 5e-3, 3e-2)]),
        ("green_light", green, green + second / 2, &[(2, 1e-2, 3e-2)]),
        ("full_throttle", green + second / 2, blocks.len(), &[(0, 1.5e-2, 5e-2), (1, 8e-3, 4e-2)]),
    ];
    for (name, from, to, checks) in windows {
        let from = from.min(blocks.len());
        let to = to.min(blocks.len());
        for k in 0..4 {
            let (sum, peak, count) = blocks[from..to]
                .iter()
                .fold((0., 0f32, 0), |a, b| (a.0 + b[k].0, a.1.max(b[k].1), a.2 + b[k].2));
            let rms = (sum / count.max(1) as f64).sqrt();
            println!(
                "race_start_audio car={stem} window={name} ticks={from}..{to} source={} rms={rms:.6} peak={peak:.6}",
                NAMES[k]
            );
            if let Some(&(_, min_rms, min_peak)) = checks.iter().find(|c| c.0 == k)
                && (rms < min_rms || rms.is_nan() || peak < min_peak)
            {
                failures.push(format!(
                    "{stem}: {} silent in {name} (rms {rms} < {min_rms} or peak {peak} < {min_peak})",
                    NAMES[k]
                ));
            }
        }
    }
    // The original's group table (Chase, PC): player Engine -14, Exhaust
    // -7, every AI voice -9 in Normal and -12 in StartLine (after its
    // 1.5 s fade, F493). Sampled on the last countdown tick and the last.
    let expected = [([-14f32, -7.], [-12f32, -12.]), ([-14., -7.], [-9., -9.])];
    for ((name, (player, ai)), (want_player, want_ai)) in
        ["countdown_end", "full_throttle_end"].iter().zip(&levels).zip(expected)
    {
        println!(
            "race_start_audio car={stem} levels={name} player_engine_db={} player_exhaust_db={} opponent_engine_db={} opponent_exhaust_db={}",
            player[0], player[1], ai[0], ai[1]
        );
        let close = |a: [f32; 2], b: [f32; 2]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.05);
        if !close(*player, want_player) || !close(*ai, want_ai) {
            failures.push(format!(
                "{stem}: {name} group levels {player:?}/{ai:?}, the table gives {want_player:?}/{want_ai:?}"
            ));
        }
    }
    // The opponent beside the player against the player's own engine, as
    // heard: each channel and the power of both (the pan keeps the power
    // of a centred voice).
    for (name, from, to) in [
        ("countdown_throttle", idle as usize, green),
        ("full_throttle", green + second / 2, blocks.len()),
    ] {
        let to = to.min(blocks.len()).min(opponent_blocks.len());
        let frames = ((to - from.min(to)) * BLOCK).max(1) as f64;
        let player: f64 = blocks[from.min(to)..to].iter().map(|b| b[0].0).sum::<f64>() / (2. * frames);
        let [left, right] = opponent_blocks[from.min(to)..to]
            .iter()
            .fold([0f64; 2], |a, b| [a[0] + b[0], a[1] + b[1]])
            .map(|s| s / frames);
        let db = |x: f64| 10. * x.max(1e-30).log10();
        let power = db((left + right) / 2.) - db(player);
        println!(
            "race_start_audio car={stem} window={name} opponent_vs_player_db power={power:.2} left={:.2} right={:.2}",
            db(left) - db(player),
            db(right) - db(player)
        );
        if !power.is_finite() || left + right <= 0. {
            failures.push(format!("{stem}: opponent engine silent in {name}"));
        }
    }
    // No contact on a solo start: the collision source stays silent.
    let collision = blocks.iter().map(|b| b[3].1).fold(0f32, f32::max);
    if collision > 1e-6 {
        failures.push(format!("{stem}: collision sound without contact, peak {collision}"));
    }
    failures
}

#[test]
#[ignore = "requires purchased absolute GRID_GAME_ROOT; real car namespaces, CPU only"]
fn purchased_mixed_model_tread_sources_do_not_leak_keys_or_readiness() {
    let root = std::path::PathBuf::from(
        std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT required; never skip"),
    );
    assert!(root.is_absolute() && root.is_dir());
    let models = vec![
        CarModel::default(),
        CarModel::new("bmw").unwrap(),
        CarModel::new("stk").unwrap(),
    ];
    let (mut car, _) = load(&root, &Route::default(), (&models[0], 0), "LOD0_", false, false).unwrap();
    let bare = tread_sources(
        &car,
        &Field {
            models: vec![models[0].clone()],
            car_model: vec![0],
        },
    )
    .unwrap();
    assert_eq!(bare.len(), 1);
    assert_eq!(bare[0].key, "lac_tread_tm_nm.tga");
    assert!(
        bare[0].ready(),
        "existing bare Lacetti source must remain ready"
    );
    // Reuse a real loaded Car allocation, then construct the aggregate with
    // the actual append_car producer rather than hand-authored part names.
    car.parts.clear();
    car.textures.clear();
    car.bindings.clear();
    car.low_lods.clear();
    car.reflections.clear();
    car.track = true;
    for (m, model) in models.iter().enumerate() {
        append_car(&root, "LOD0_", &mut car, Mat4::IDENTITY, model, m, None).unwrap();
    }
    let field = Field {
        models,
        car_model: vec![0, 1, 2, 1],
    };
    let original = tread_sources(&car, &field).unwrap();
    assert_eq!(original.len(), field.models.len()); // three models, four slots
    assert_eq!(
        original.iter().map(|s| s.key.as_str()).collect::<Vec<_>>(),
        [
            "car0/lac_tread_tm_nm.tga",
            "car1/bmw_tread_tm_nm.tga",
            "car2/stk_tread_tm_nm.tga"
        ]
    );
    assert!(
        original[0].ready(),
        "existing aggregate Lacetti source must remain ready"
    );
    assert!(original.iter().all(|s| s.parts > 0 && s.texture_present));
    // Keep source admission visible; the consumer controls below require
    // the verified Lac/BMW positives and unchanged STK refusal.
    eprintln!("actual mixed-model tread sources: {original:?}");

    // These invoke both production consumers with actual Assets in a CPU
    // World. No renderer/window/plugins or copied binding formula.
    fn consume(car: &Car, field: &Field, settings: &graphics::Settings) -> App {
        let mut app = App::new();
        app.insert_resource(Assets::<Image>::default())
            .insert_resource(Assets::<StandardMaterial>::default());
        let normals = upload_tread_normals(
            car,
            field,
            settings,
            &mut app.world_mut().resource_mut::<Assets<Image>>(),
        );
        let names: std::collections::BTreeSet<_> = car
            .parts
            .iter()
            .filter(|p| {
                tread_part_model(car.track, &p.material).is_some()
                    || p.material == "car0/Tyre Wall"
            })
            .map(|p| p.material.as_str())
            .collect();
        for name in names {
            // A ready peer's seeded handle must be cleared for an
            // unready tread, but untouched for an unrelated material.
            let mut material = StandardMaterial {
                normal_map_texture: normals[0].clone(),
                ..default()
            };
            bind_tread_normal(car.track, name, &normals, &mut material);
            let handle = app
                .world_mut()
                .resource_mut::<Assets<StandardMaterial>>()
                .add(material);
            app.world_mut()
                .spawn((Name::new(name.to_owned()), MeshMaterial3d(handle)));
        }
        app
    }
    fn bound(app: &mut App, name: &str) -> Option<Handle<Image>> {
        let world = app.world_mut();
        let handle = world
            .query::<(&Name, &MeshMaterial3d<StandardMaterial>)>()
            .iter(world)
            .find(|(n, _)| n.as_str() == name)
            .unwrap()
            .1
            .0
            .clone();
        world
            .resource::<Assets<StandardMaterial>>()
            .get(&handle)
            .unwrap()
            .normal_map_texture
            .clone()
    }
    let enhanced = graphics::Settings {
        preset: graphics::Preset::Enhanced,
        tread_normals: true,
        ..default()
    };
    // Decode each own source independently: equal consumer output alone
    // could itself be the leakage bug, so cannot establish this control.
    let source_base = |key: &str| {
        let image = Image::from_buffer(
            &car.textures[key],
            bevy::image::ImageType::Extension("dds"),
            bevy::image::CompressedImageFormats::BC,
            false,
            bevy::image::ImageSampler::Default,
            RenderAssetUsages::default(),
        )
        .unwrap();
        assert_eq!(image.texture_descriptor.format, TextureFormat::Bc1RgbaUnorm);
        assert_eq!((image.width(), image.height()), (512, 256));
        image.data.unwrap()[..65536].to_vec()
    };
    let source_lac_base = source_base(&original[0].key);
    let source_bmw_base = source_base(&original[1].key);
    assert_eq!(
        source_lac_base, source_bmw_base,
        "own source base maps really match"
    );
    let mut actual = consume(&car, &field, &enhanced);
    let lac = bound(&mut actual, "car0/Tyre Tread").expect("Lac source admitted");
    let bmw = bound(&mut actual, "car1/Tyre Tread").expect("BMW source admitted");
    assert_ne!(lac.id(), bmw.id());
    assert!(
        bound(&mut actual, "car2/Tyre Tread").is_none(),
        "STK source frame refusal unchanged"
    );
    assert_eq!(bound(&mut actual, "car0/Tyre Wall"), Some(lac.clone()));
    let images = actual.world().resource::<Assets<Image>>();
    assert_eq!(images.len(), 2);
    let lac_image = images.get(&lac).unwrap();
    let bmw_image = images.get(&bmw).unwrap();
    assert_eq!(
        lac_image.texture_descriptor.format,
        TextureFormat::Bc1RgbaUnorm
    );
    assert_eq!(
        bmw_image.texture_descriptor.format,
        TextureFormat::Bc1RgbaUnorm
    );
    assert_eq!((lac_image.width(), lac_image.height()), (512, 256));
    assert_eq!((bmw_image.width(), bmw_image.height()), (512, 256));
    // Actual source base maps are identical, so a byte-only positive
    // comparison could hide a cross-model leak. Distinguish below.
    assert_eq!(&lac_image.data.as_ref().unwrap()[..65536], &source_lac_base);
    assert_eq!(&bmw_image.data.as_ref().unwrap()[..65536], &source_bmw_base);
    let lac_data = lac_image.data.clone();
    let lac_mips = lac_image.texture_descriptor.mip_level_count;
    let block = [0x00, 0xf8, 0, 0, 0, 0, 0, 0]; // authored red BC1
    let sentinel = texture::Texture {
        id: b"authored-namespace-control",
        width: 4,
        height: 4,
        format: texture::Format::Bc1,
        declared_mip_levels: 1,
        base_blocks: &block,
        remaining_data: &block,
    }
    .validated_dds()
    .0;
    let saved_bmw = car
        .textures
        .insert(original[1].key.clone(), sentinel)
        .unwrap();
    let mut distinct = consume(&car, &field, &enhanced);
    let own_lac = bound(&mut distinct, "car0/Tyre Tread").unwrap();
    let own_bmw = bound(&mut distinct, "car1/Tyre Tread").unwrap();
    assert_ne!(own_lac.id(), own_bmw.id());
    let images = distinct.world().resource::<Assets<Image>>();
    assert_eq!(images.len(), 2);
    assert_eq!(images.get(&own_lac).unwrap().data, lac_data);
    assert_eq!(
        images
            .get(&own_lac)
            .unwrap()
            .texture_descriptor
            .mip_level_count,
        lac_mips
    );
    let image = images.get(&own_bmw).unwrap();
    assert_eq!((image.width(), image.height()), (4, 4));
    assert_eq!(image.texture_descriptor.format, TextureFormat::Bc1RgbaUnorm);
    assert_eq!(image.texture_descriptor.mip_level_count, 2);
    assert_eq!(&image.data.as_ref().unwrap()[..8], &block);
    car.textures.insert(original[1].key.clone(), saved_bmw);
    for settings in [
        graphics::Settings {
            preset: graphics::Preset::Baseline,
            ..enhanced
        },
        graphics::Settings {
            tread_normals: false,
            ..enhanced
        },
    ] {
        let mut disabled = consume(&car, &field, &settings);
        assert_eq!(disabled.world().resource::<Assets<Image>>().len(), 0);
        for name in ["car0/Tyre Tread", "car1/Tyre Tread", "car2/Tyre Tread"] {
            assert!(bound(&mut disabled, name).is_none());
        }
    }

    // Losing only BMW's image cannot bind Lacetti's or change either peer.
    assert!(car.textures.remove(&original[1].key).is_some());
    let missing_texture = tread_sources(&car, &field).unwrap();
    assert_eq!(missing_texture[0], original[0]);
    assert_eq!(missing_texture[2], original[2]);
    let mut missing = consume(&car, &field, &enhanced);
    assert!(bound(&mut missing, "car0/Tyre Tread").is_some());
    assert!(bound(&mut missing, "car1/Tyre Tread").is_none());
    assert!(bound(&mut missing, "car2/Tyre Tread").is_none());
    assert_eq!(missing.world().resource::<Assets<Image>>().len(), 1);
    assert!(!missing_texture[1].ready());
    assert!(!missing_texture[1].texture_present);
    assert_eq!(missing_texture[1].parts, original[1].parts);
    assert_eq!(
        missing_texture[1].missing_tangents,
        original[1].missing_tangents
    );
    // Remove STK frames without assuming its original source admitted any.
    for part in car
        .parts
        .iter_mut()
        .filter(|p| tread_part_model(true, &p.material) == Some(2))
    {
        part.mesh.remove_attribute(Mesh::ATTRIBUTE_TANGENT);
    }
    let missing_frame = tread_sources(&car, &field).unwrap();
    assert_eq!(missing_frame[0], original[0]);
    assert_eq!(missing_frame[1], missing_texture[1]);
    assert!(!missing_frame[2].ready());
    assert!(missing_frame[2].texture_present);
    assert_eq!(missing_frame[2].parts, original[2].parts);
    assert_eq!(missing_frame[2].missing_tangents, missing_frame[2].parts);
    car.parts
        .retain(|p| tread_part_model(true, &p.material) != Some(2));
    let no_parts = tread_sources(&car, &field).unwrap();
    assert_eq!(no_parts[2].parts, 0);
    assert!(!no_parts[2].ready());
    assert!(no_parts[2].texture_present); // no vacuous all() readiness
    // A car namespace outside Field is an explicit error, never model0.
    car.parts
        .iter_mut()
        .find(|p| tread_part_model(true, &p.material) == Some(0))
        .unwrap()
        .material = "car99/Tyre Tread".into();
    assert!(
        tread_sources(&car, &field)
            .unwrap_err()
            .contains("model index 99 absent")
    );
}

/// Row 178: the cockpit's side mirror glass is the exterior mirror's own glass
/// seen from the seat. A crash dents the wing mirror housing by centimetres;
/// the glass must take the same dents (scene setup gives exactly the draws
/// `damage_parts::takes_exterior_dents` selects a `DeformingPart`), or the
/// dented housing leaves it behind, as the owner saw at Milan.
#[test]
#[ignore = "requires purchased sources and private body/deformation inputs"]
fn cockpit_side_glass_dents_with_its_wing_mirror() {
    let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
    let root = Path::new(&root);
    let read_env = |name| grid_formats::game_fs::read(std::env::var_os(name).unwrap()).unwrap();
    let mut runtime =
        grid_tools::source_vehicle::Runtime::lacetti(root, "slot_00", 200679).unwrap();
    let mut geometry = runtime
        .prepare_body_geometry(root, &read_env("GRID_CONTACT_DIRECTIONS"))
        .unwrap();
    runtime.enable_deformation(root, &mut geometry).unwrap();
    let (limit, bulk) =
        grid_tools::deformation_parameters::read(&read_env("GRID_DEFORMATION_PARAMETERS"))
            .unwrap();
    runtime.register_deformation_callbacks(limit, bulk, 1).unwrap();
    runtime.body_events = Some(
        grid_tools::body_impact_parameters::read(&read_env("GRID_BODY_EVENT_PARAMETERS"))
            .unwrap(),
    );
    let (mut car, _) =
        load(root, &Route::default(), (&CarModel::default(), 0), "LOD0_", false, false).unwrap();
    let exterior = car.parts.len();
    crate::cockpit::append(root, "lac", &mut car, Mat4::IDENTITY, None, &Default::default())
        .unwrap();
    let joint = |p: &crate::scene_load::Part| crate::damage_parts::Joint::new(&p.joint).name().to_string();
    // The rule picks the two side glass draws of the cockpit and nothing else.
    let glass: Vec<_> = car.parts[exterior..]
        .iter()
        .filter(|p| crate::damage_parts::takes_exterior_dents(&joint(p)))
        .collect();
    let mut names: Vec<_> = glass.iter().map(|p| joint(p)).collect();
    names.sort();
    assert_eq!(names, ["reflection_l", "reflection_r"]);
    assert!(glass.iter().all(|p| p.material.starts_with("car0/interior/mirror/")));
    let pairs: Vec<_> = glass
        .iter()
        .map(|g| {
            let followed = crate::damage_parts::followed(true, &joint(g)).to_string();
            let housing = car.parts[..exterior].iter().find(|p| joint(p) == followed).unwrap();
            (followed, *g, housing)
        })
        .collect();
    // Each vertex of a draw at rest and its shift by the dents, in car axes.
    let shifts = |p: &crate::scene_load::Part, field: &grid_tools::body_deformation::Field| -> Vec<(Vec3, Vec3)> {
        let raw = |m: &Mesh| match m.attribute(Mesh::ATTRIBUTE_POSITION) {
            Some(bevy::mesh::VertexAttributeValues::Float32x3(v)) => v.clone(),
            _ => panic!("positions"),
        };
        let dented = body_damage::project(&p.mesh, p.matrices[0], field).unwrap();
        raw(&p.mesh)
            .iter()
            .zip(raw(&dented))
            .map(|(b, d)| {
                let b = Vec3::from_array(*b);
                (p.matrices[0].transform_point3(b), p.matrices[0].transform_vector3(Vec3::from_array(d) - b))
            })
            .collect()
    };
    let mean = |v: &[(Vec3, Vec3)]| v.iter().map(|s| s.1).sum::<Vec3>() / v.len() as f32;
    // The housing's rim: for every glass vertex the nearest housing vertex.
    let rest = grid_tools::body_deformation::Field::read(&runtime.state.car.owner.vehicle).unwrap();
    let rims: Vec<Vec<usize>> = pairs
        .iter()
        .map(|(_, glass, housing)| {
            let housing = shifts(housing, &rest);
            let nearest = |at: Vec3| {
                (0..housing.len()).min_by(|&a, &b| {
                    housing[a].0.distance(at).total_cmp(&housing[b].0.distance(at))
                })
            };
            shifts(glass, &rest).iter().map(|g| nearest(g.0).unwrap()).collect()
        })
        .collect();
    // Throttle into the barriers with a little steering: the hits dent both
    // mirror housings and later hits move the dents again.
    let mut last = None;
    let mut housing_moved = vec![0f32; pairs.len()];
    let mut gap = vec![0f32; pairs.len()];
    let mut whole = vec![0f32; pairs.len()];
    for _ in 0..3000 {
        runtime
            .tick_with_deforming_body_geometry(
                grid_tools::source_vehicle::Controls { throttle: 1., steering: 0.25, ..Default::default() },
                &mut geometry,
            )
            .unwrap();
        let field = grid_tools::body_deformation::Field::read(&runtime.state.car.owner.vehicle).unwrap();
        if last.as_ref() == Some(&field.key()) {
            continue;
        }
        last = Some(field.key());
        for (k, (_, glass, housing)) in pairs.iter().enumerate() {
            let (h, g) = (shifts(housing, &field), shifts(glass, &field));
            housing_moved[k] = housing_moved[k].max(mean(&h).length());
            whole[k] = whole[k].max(mean(&g).distance(mean(&h)));
            for (g, &r) in g.iter().zip(&rims[k]) {
                gap[k] = gap[k].max(g.1.distance(h[r].1));
            }
        }
    }
    for (k, (name, ..)) in pairs.iter().enumerate() {
        eprintln!(
            "{name}: housing moved up to {:.4} m, its rim against the glass up to {:.4} m, the two means {:.4} m",
            housing_moved[k], gap[k], whole[k]
        );
        // In the original the glass has the housing's node matrix (9E99B0),
        // so its hinge pose and its loss, but no dents: 9EA560 moves only the
        // vertices of the exterior model's parts. The glass taking the dents
        // is the port's own rule (row 178), and an error in it would show as
        // a gap at the rim. The two means differ without one, when a sharp
        // dent bends the housing.
        // 1 cm: with the 0.02 shape margins (row 13) the left housing dents
        // 0.0127 m in this drive (0.0418 m without them).
        assert!(housing_moved[k] > 0.01, "{name}: the crash must dent the housing");
        assert!(gap[k] < 0.001, "{name}: the glass leaves its rim");
    }
}

/// Backlog row 184: an attached brake caliper turns by its wheel's steering
/// yaw and moves with its suspension travel but does not spin (9FA6E0); the
/// wheel parts spin and every other part keeps its bind pose.
#[test]
fn an_attached_caliper_steers_and_travels_without_the_spin() {
    let identity = Mat4::IDENTITY.to_cols_array_2d();
    let still = grid_tools::source_vehicle::WheelPose {
        anchor: [0.8, 0.3, 1.4],
        axis: [0., 1., 0.],
        displacement: 0.,
        steering: [1., 0.],
        phase: 0.,
        shift: 0.,
        camber: 0.,
        wobble: 0.,
        deformation_translation: [0.; 3],
        deformation_orientation: identity,
    };
    let yaw: f32 = 0.35;
    let turned = grid_tools::source_vehicle::WheelPose {
        displacement: 0.04,
        steering: [yaw.cos(), yaw.sin()],
        phase: 1.9,
        ..still
    };
    let caliper = caliper_motion(turned);
    // The bind pose before any steering, travel or spin.
    assert!(caliper_motion(still).abs_diff_eq(Mat4::IDENTITY, 1e-6));
    // The spin does not reach the caliper.
    assert!(caliper.abs_diff_eq(caliper_motion(grid_tools::source_vehicle::WheelPose { phase: -0.7, ..turned }), 1e-6));
    assert!(!caliper.abs_diff_eq(wheel_motion(turned), 1e-3));
    // A damaged wheel's wobble shakes the caliper with its wheel (row 354).
    let shaken = grid_tools::source_vehicle::WheelPose { wobble: 0.1, ..turned };
    assert!(!caliper_motion(shaken).abs_diff_eq(caliper, 1e-3));
    let spin = Mat4::from_translation(Vec3::from_array(still.anchor))
        * Mat4::from_rotation_x(turned.phase)
        * Mat4::from_translation(-Vec3::from_array(still.anchor));
    assert!((caliper_motion(shaken) * spin).abs_diff_eq(wheel_motion(shaken), 1e-6));
    // It travels with the wheel centre and turns by the steering yaw about it.
    let anchor = Vec3::from_array(still.anchor);
    assert!(caliper.transform_point3(anchor).abs_diff_eq(anchor + Vec3::Y * 0.04, 1e-6));
    let ahead = caliper.transform_vector3(Vec3::Z);
    assert!((ahead.x.atan2(ahead.z) - yaw).abs() < 1e-5);
    // The part's motion picks the wheel, the caliper or the bind pose.
    let poses = [still, still, turned, still];
    let wheels = poses.map(wheel_motion);
    let calipers = poses.map(caliper_motion);
    assert_eq!(part_motion(Some(2), None, &wheels, &calipers), wheels[2]);
    assert_eq!(part_motion(None, Some(&Caliper(2)), &wheels, &calipers), calipers[2]);
    assert_eq!(part_motion(None, None, &wheels, &calipers), Mat4::IDENTITY);
    assert_eq!(pose_part_motion(None, Some(&Caliper(2)), poses), calipers[2]);
    assert_eq!(pose_part_motion(Some(2), None, poses), wheels[2]);
}
