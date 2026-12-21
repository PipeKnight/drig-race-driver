use super::*;
use grid_formats::{entities, mesh, pssg, scene};
use grid_tools::route::Route;
use solver::{Body, End, Link};
use std::path::PathBuf;

fn fixture() -> Scene {
    let b = Body {
        rest: Motion::rest(Vec3::Y * 2., Quat::IDENTITY),
        radius: 0.6,
        mass: 1.,
        gravity: 0.981,
        resistance: 0.02,
    };
    let cord = Link {
        end: End {
            body: 0,
            offset: Vec3::NEG_Y * 0.5,
        },
        start: None,
        rest: 1.5,
    };
    Scene {
        islands: vec![Island::new(Vec3::ZERO, vec![b], vec![cord])],
        ..default()
    }
}

#[test]
fn seek_is_read_only_cut_restores_momentum_and_restart_forgets_the_old_branch() {
    let mut scene = fixture();
    let air = |_: Vec3, _: f64| Vec3::X * 5.;
    for t in 0..=180 {
        scene.drive(1, t, Vec3::ZERO, air);
    }
    let live = scene.islands[0].pose(0, None);
    let past = scene.islands[0].pose(0, Some(90.));
    assert!(live.position.distance(past.position) > 0.01);
    scene.drive(1, 180, Vec3::ZERO, |_, _| panic!("same tick"));
    assert_eq!(scene.islands[0].pose(0, None).position, live.position);
    scene.drive(1, 90, Vec3::ZERO, air);
    assert_eq!(scene.islands[0].pose(0, Some(180.)).position, past.position);
    for t in 91..=180 {
        scene.drive(1, t, Vec3::ZERO, air);
    }
    let again = scene.islands[0].pose(0, None);
    assert_eq!(
        (again.position, again.orientation),
        (live.position, live.orientation)
    );
    scene.drive(2, 0, Vec3::ZERO, air);
    assert_eq!(scene.islands[0].pose(0, Some(90.)).position, Vec3::Y * 2.);
}

#[test]
fn replay_holds_a_parked_span_until_the_first_waking_step() {
    let mut scene = fixture();
    for tick in 1..=12 {
        scene.drive(1, tick, Vec3::ZERO, |_, _| Vec3::Z * 5.);
    }
    let initial = scene.islands[0].pose(0, None);
    for tick in 13..=500 {
        scene.drive(1, tick, Vec3::splat(500.), |_, _| panic!("parked"));
    }
    scene.drive(1, 501, Vec3::ZERO, |_, _| Vec3::X * 4.);
    let island = &scene.islands[0];
    assert_ne!(island.pose(0, None).position, initial.position);
    for tick in [500., 14., 315.5, 50.] {
        assert_eq!(island.pose(0, Some(tick)).position, initial.position);
    }
    let mid = island.pose(0, Some(500.5));
    assert_eq!(
        mid.position,
        initial.position.lerp(island.motion[0].position, 0.5)
    );
}

#[test]
fn old_replay_interpolates_motion_without_smearing_parked_spans_or_a_cut() {
    let mut history = History::default();
    let moving = |t: f32| Motion::rest(Vec3::X * t, Quat::IDENTITY);
    let rest = moving(0.);
    for t in (1..=13).chain(47..=MAX_SAMPLES as u64 + 91) {
        history.record(t, rest, moving(t as f32));
    }
    for (tick, x) in [
        (7.5, 7.5),
        (11., 11.),
        (27., 13.),
        (46., 13.),
        (88.5, 88.5),
        (91.5, 91.5),
    ] {
        assert_eq!(history.shown(tick, rest).position, Vec3::X * x);
    }
    let past = history.cut(51, rest);
    assert_eq!(past.position.x, 51.);
    history.record(52, rest, moving(49.));
    assert_eq!(history.shown(51.5, rest).position.x, 50.);
    assert_eq!(history.shown(100., rest).position.x, 49.);
}

#[test]
fn catch_up_after_a_long_jump_is_bounded_and_uses_the_recent_wind() {
    let mut scene = fixture();
    let calls = std::cell::Cell::new(0);
    let end = 1_000_000;
    scene.drive(1, end, Vec3::ZERO, |_, t| {
        assert!((replay::seconds(end - 32)..replay::seconds(end)).contains(&t));
        calls.set(calls.get() + 1);
        Vec3::X
    });
    assert_eq!(calls.get(), 32 * 6);
    assert_eq!(scene.islands[0].pose(0, Some(1.)).position, Vec3::Y * 2.);
    assert!(scene.islands[0].pose(0, None).position.x > 0.);
}

#[test]
#[ignore = "requires GRID_GAME_ROOT for the scene wind"]
fn presentation_seeks_the_recording_without_advancing_the_live_island() {
    use crate::replay::{Kind, Origin, Replay, frame, stream::Stream};
    use grid_tools::route::DONINGTON;

    let root = PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
    let mut scene = fixture();
    let binding = Binding {
        island: 0,
        body: 0,
        local: Mat4::from_translation(Vec3::Y),
    };
    let mut replay = Replay::new(Stream::new(Default::default(), None), None);
    let mut encoder = frame::Encoder::default();
    let mut displayed = Vec::new();
    for tick in 0..=120 {
        scene.drive(0, tick, Vec3::ZERO, |_, _| Vec3::X * 5.);
        displayed.push(scene.transform(&binding, None));
        if tick % 3 == 0 {
            let bytes = encoder.encode(&frame::tests::snapshot(tick), (tick / 3) as u32);
            assert!(replay.stream.push(tick, &bytes));
        }
    }
    assert_ne!(displayed[34], displayed[120]);
    assert!(replay.start(Kind::Instant, Origin::Race, false, &crate::camera::Views(vec![])));
    let mut app = App::new();
    app.init_resource::<Time>().insert_resource(replay);
    crate::route_cloth_live::install(
        &mut app,
        &root,
        &Route::new(DONINGTON).unwrap(),
        None,
        Some(1. / 60.),
    );
    install(&mut app, scene, Some(1. / 60.));
    let entity = app.world_mut().spawn((binding, Transform::default())).id();
    // Include ticks between car snapshots, backwards seeks and a paused frame.
    for tick in [120, 34, 34, 77, 0, 120] {
        app.world_mut()
            .resource_mut::<Replay>()
            .freeze(replay::seconds(tick));
        app.update();
        let world = app.world();
        assert_eq!(*world.get::<Transform>(entity).unwrap(), displayed[tick as usize]);
        assert_eq!(world.resource::<Scene>().transform(&binding, None), displayed[120]);
    }
}

#[test]
#[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
fn purchased_tether_layouts_bind_each_component_once_and_stay_bounded() {
    let root = PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
    let read = |file: &str| grid_formats::game_fs::read(root.join(file)).unwrap();
    for (track, counts, parts) in [
        ("europe/milan", &[13, 13, 4, 13, 13, 4][..], 3),
        ("usa/detroit", &[10, 10, 4, 4, 11, 10, 4, 4][..], 1),
    ] {
        let objects = read(&format!("tracks/{track}/objects.pssg"));
        let tree = pssg::read_tree(&objects).unwrap();
        let meshes = mesh::read_object_meshes(&tree).unwrap();
        let types = read(&format!("tracks/{track}/objecttypes.pssg"));
        let types = pssg::read_tree(&types).unwrap();
        let catalog = scene::Renderables::new(&tree, &meshes).unwrap();
        for (route, &count) in counts.iter().enumerate() {
            let layout = Route::new(&format!("tracks/{track}/route_{route}")).unwrap();
            let bytes = read(&layout.file("objects.ens"));
            let placements = pssg::read_tree(&bytes).unwrap();
            let entities = entities::read(&placements, &types).unwrap();
            let mut roots = BTreeMap::<_, Vec<_>>::new();
            for (entity, e) in entities.iter().enumerate() {
                let nodes = e
                    .renderables
                    .iter()
                    .map(|r| r.node)
                    .collect::<std::collections::BTreeSet<_>>();
                for node in nodes {
                    roots
                        .entry(node)
                        .or_default()
                        .push(crate::dynamic_props::Placement {
                            entity,
                            matrix: e.transform,
                            breakable: None,
                        });
                }
            }
            let mut scene = prepare(&root, &tree, &meshes, &entities, &roots)
                .unwrap()
                .unwrap();
            assert_eq!(scene.islands.len(), count);
            let mut bound = 0;
            for (node, instances) in roots {
                if !entities[instances[0].entity]
                    .renderables
                    .iter()
                    .any(|r| !r.infinite_mass)
                {
                    continue;
                }
                for draw in catalog.draws(node).unwrap() {
                    let name = crate::scene_load::entity_part(node, draw.id);
                    for (n, instance) in instances.iter().enumerate() {
                        let binding = &scene.parts[&name][&n];
                        let expected = Mat4::from_cols_array(&scene::compose(
                            &draw.transform,
                            &instance.matrix,
                        ));
                        let actual = scene.transform(binding, None).to_matrix();
                        assert!(actual.abs_diff_eq(expected, 0.001), "{name} #{n}");
                        bound += 1;
                    }
                }
            }
            assert_eq!(bound, count * parts);
            for island in &mut scene.islands {
                assert_eq!(island.links.len(), parts);
                for _ in 0..1250 {
                    island.step(None, DELTA, |_| Vec3::new(1.7, 0., -0.8));
                    for link in &island.links {
                        let point = |p: End| {
                            let m = island.motion[p.body];
                            m.position + m.orientation * p.offset
                        };
                        let length = point(link.end).distance(link.start.map_or(Vec3::ZERO, point));
                        assert!(
                            length < link.rest * 1.03,
                            "{track} {route}: {length} / {}",
                            link.rest
                        );
                    }
                }
                for (b, m) in island.bodies.iter().zip(&island.motion) {
                    assert!(m.orientation.is_normalized());
                    assert!(m.position.distance(b.rest.position) > 0.1);
                }
            }
        }
    }
}
