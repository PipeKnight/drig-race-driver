//! Tests of DRIG's patches in `third_party/bevy_light` and
//! `third_party/bevy_camera` (rows 627 and 819), in small scenes that run
//! Bevy's own plugins.
use bevy::camera::visibility::{NoFrustumCulling, RenderLayers, VisibilityClass, VisibilityPlugin};
use bevy::camera::{CameraPlugin, RenderTargetInfo};
use bevy::gizmos::GizmoPlugin;
use bevy::light::cluster::assign::{EXACT_CLUSTER_ROWS, KEPT_CLUSTER_SPHERES, calculate_cluster_factors};
use bevy::light::cluster::{ClusterConfig, ClusterFarZMode, ClusterZConfig, ClusterableObjects, Clusters, GlobalClusterSettings};
use bevy::light::LightPlugin;
use bevy::mesh::MeshPlugin;
use bevy::prelude::*;
use std::sync::atomic::Ordering;

fn random(seed: u32) -> impl FnMut(u32) -> u32 {
    let mut state = seed.wrapping_mul(2_654_435_761).wrapping_add(7);
    move |n| {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (state >> 8) % n
    }
}

fn app() -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), TransformPlugin, MeshPlugin));
    app
}

const SCREEN: UVec2 = UVec2::new(1280, 800);

/// Lamps like a night race's and others, seen by three cameras. `constant`:
/// a fixed far end, so that both ways cut the same clusters.
fn night(seed: u32, constant: bool) -> App {
    let mut random = random(seed);
    let mut app = app();
    app.init_asset::<Image>().add_plugins((CameraPlugin, GizmoPlugin, LightPlugin)).insert_resource(GlobalClusterSettings {
        supports_storage_buffers: true,
        clustered_decals_are_usable: false,
        gpu_clustering: None,
        max_uniform_buffer_clusterable_objects: 204,
        view_cluster_bindings_max_indices: usize::MAX,
    });
    for i in 0..3 {
        let fov = 0.6 + random(80) as f32 / 100.;
        let mut camera = Camera::default();
        camera.computed.target_info = Some(RenderTargetInfo { physical_size: SCREEN, scale_factor: 1. });
        camera.computed.clip_from_view = Mat4::perspective_infinite_reverse_rh(fov, 1.6, 0.1);
        let mut camera = app.world_mut().spawn((
            camera,
            Camera3d::default(),
            Projection::Perspective(PerspectiveProjection { fov, aspect_ratio: 1.6, near: 0.1, ..default() }),
            Transform::from_xyz(random(40) as f32 - 20., 1.5, random(40) as f32 - 20.)
                .with_rotation(Quat::from_rotation_y(random(628) as f32 / 100.)),
        ));
        if constant {
            camera.insert(ClusterConfig::FixedZ {
                total: [4096, 1500, 300][i],
                z_slices: [24, 9, 4][i],
                z_config: ClusterZConfig { first_slice_depth: 5., far_z_mode: ClusterFarZMode::Constant(150.) },
                dynamic_resizing: false,
            });
        }
        if i == 2 {
            camera.insert(RenderLayers::layer(3));
        }
    }
    for i in 0..60 {
        let place = Transform::from_xyz(random(120) as f32 - 60., random(9) as f32, random(120) as f32 - 60.)
            .with_rotation(Quat::from_euler(EulerRot::YXZ, random(628) as f32 / 100., -(random(157) as f32) / 100., 0.));
        let range = 5. + random(35) as f32;
        let mut light = app.world_mut().spawn(place);
        if i % 8 == 0 {
            light.insert(PointLight { range, ..default() });
        } else {
            let outer_angle = if i % 2 == 0 { (2. * 2_f32.sqrt()).atan() } else { 0.1 + random(140) as f32 / 100. };
            light.insert(SpotLight { range, outer_angle, ..default() });
        }
        if i % 5 == 0 {
            light.insert(RenderLayers::from_layers(&[0, 3]));
        }
    }
    app
}

/// Moves the cameras as a race does and runs a frame.
fn drive(app: &mut App, kept: bool, exact: bool) {
    let world = app.world_mut();
    for (mut place, _) in world.query::<(&mut Transform, &Camera)>().iter_mut(world) {
        let ahead = place.forward() * 0.9;
        place.translation += ahead;
        place.rotate_y(0.02);
    }
    KEPT_CLUSTER_SPHERES.store(kept, Ordering::Relaxed);
    EXACT_CLUSTER_ROWS.store(exact, Ordering::Relaxed);
    app.update();
}

fn lists(clusters: &Clusters) -> Vec<Vec<Entity>> {
    let ClusterableObjects::Cpu(objects) = &clusters.clusterable_objects else { panic!("clustered on the GPU") };
    objects.iter().map(|o| o.iter().copied().collect()).collect()
}

/// The cluster of a point, as the shader finds it; `None` outside the view.
fn cluster_of(clusters: &Clusters, clip_from_view: Mat4, view: Vec3) -> Option<usize> {
    let ndc = clip_from_view.project_point3(view);
    if view.z > -0.1 || ndc.x.abs() >= 1. || ndc.y.abs() >= 1. {
        return None;
    }
    let dims = clusters.dimensions;
    let at = Vec2::new(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5) * dims.xy().as_vec2();
    let factors = calculate_cluster_factors(clusters.near, clusters.far, dims.z as f32, false);
    let z = (((-view.z).ln() * factors.x - factors.y + 1.) as u32).min(dims.z - 1);
    Some(((at.y as u32 * dims.x + at.x as u32) * dims.z + z) as usize)
}

/// A view of one frame: its grid, its lists, its projection and place.
type View = (Entity, (UVec3, f32, f32), Vec<Vec<Entity>>, Mat4, GlobalTransform);

fn views(world: &mut World) -> Vec<View> {
    let mut views = world.query::<(Entity, &Clusters, &Camera, &GlobalTransform)>();
    let views = views.iter(world);
    views.map(|(e, c, camera, place)| (e, (c.dimensions, c.near, c.far), lists(c), camera.clip_from_view(), *place)).collect()
}

/// Random points that a spot light can reach and a view shows: how many, and
/// for how many of them the point's cluster does not list the light.
fn unlisted(app: &mut App, seed: u32) -> (usize, usize) {
    let mut random = random(seed);
    let world = app.world_mut();
    let views = views(world);
    let lamps: Vec<(Entity, SpotLight, GlobalTransform, RenderLayers)> = world
        .query::<(Entity, &SpotLight, &GlobalTransform, Option<&RenderLayers>)>()
        .iter(world)
        .map(|(e, s, t, l)| (e, *s, *t, l.cloned().unwrap_or_default()))
        .collect();
    let (mut points, mut missing) = (0, 0);
    for view in &views {
        let clusters = world.get::<Clusters>(view.0).unwrap();
        let layers = world.get::<RenderLayers>(view.0).cloned().unwrap_or_default();
        let to_view = view.4.affine().inverse();
        for (lamp, light, place, _) in lamps.iter().filter(|lamp| lamp.3.intersects(&layers)) {
            for _ in 0..60 {
                let (angle, turn) = (light.outer_angle * random(1000) as f32 / 1001., random(6283) as f32 / 1000.);
                let distance = light.range * random(1000) as f32 / 1001.;
                let along = Vec3::new(angle.sin() * turn.cos(), angle.sin() * turn.sin(), -angle.cos());
                let point = to_view.transform_point3(place.transform_point(along * distance));
                if let Some(i) = cluster_of(clusters, view.3, point) {
                    points += 1;
                    missing += usize::from(!view.2[i].contains(lamp));
                }
            }
        }
    }
    (points, missing)
}

/// With the same grid, the kept spheres leave the same lamps in the same
/// clusters as the upstream loop. With their own far end and exact rows, a
/// point's cluster lists every lamp that can light it; upstream's leaves some
/// out.
#[test]
fn kept_cluster_spheres_list_the_same_lamps() {
    let mut listed = 0;
    for seed in 0..12 {
        let (mut kept, mut upstream) = (night(seed, true), night(seed, true));
        for frame in 0..5 {
            drive(&mut kept, true, false);
            drive(&mut upstream, false, false);
            let (kept, upstream) = (views(kept.world_mut()), views(upstream.world_mut()));
            assert_eq!(kept.len(), 3);
            for (a, b) in kept.iter().zip(&upstream) {
                assert_eq!(a.1, b.1);
                assert!(a.2 == b.2, "scene {seed} frame {frame}");
                listed += a.2.iter().map(Vec::len).sum::<usize>();
            }
        }
    }
    let mut counts = [(0, 0); 3];
    for (count, (kept, exact)) in counts.iter_mut().zip([(false, false), (true, false), (true, true)]) {
        for seed in 0..40 {
            let mut app = night(seed, false);
            for frame in 0..5 {
                drive(&mut app, kept, exact);
                let (points, missing) = unlisted(&mut app, seed * 5 + frame);
                *count = (count.0 + points, count.1 + missing);
            }
        }
    }
    println!("listed {listed}, points and lamps left out: upstream {:?}, kept {:?}, kept and exact {:?}", counts[0], counts[1], counts[2]);
    assert!(listed > 50_000 && counts[0].0 > 10_000, "{listed} {counts:?}");
    assert_eq!(counts[2].1, 0, "{counts:?}");
}

/// Not a check: the instructions of a night race's lamps, for `perf stat`.
/// `CLUSTER_COST` = `none`, `upstream`, `kept` or `exact`.
#[test]
#[ignore = "a measurement"]
fn night_cost() {
    let way = std::env::var("CLUSTER_COST").unwrap_or_default();
    let mut random = random(5);
    let mut app = night(3, false);
    let world = app.world_mut();
    let all: Vec<Entity> = world.query_filtered::<Entity, Or<(With<SpotLight>, With<PointLight>)>>().iter(world).collect();
    all.into_iter().for_each(|e| _ = world.despawn(e));
    let extra: Vec<Entity> = world.query_filtered::<Entity, With<Camera>>().iter(world).skip(1).collect();
    extra.into_iter().for_each(|e| _ = world.despawn(e));
    for i in 0..if way == "none" { 0 } else { 63 } {
        let at = Vec3::new(random(160) as f32 - 80., if i < 48 { 8. } else { 0.6 }, random(160) as f32 - 80.);
        let toward = if i < 48 { Vec3::new(0.1, -1., 0.) } else { Vec3::new(random(100) as f32 - 50., -4., random(100) as f32 - 50.) };
        let light = SpotLight { range: if i < 48 { 22. } else { 45. }, outer_angle: (2. * 2_f32.sqrt()).atan(), ..default() };
        world.spawn((light, Transform::from_translation(at).looking_to(toward, Vec3::Z)));
    }
    for frame in 0..1000 {
        if frame % 40 == 0 {
            // Back to the middle of the lamps.
            for (mut place, _) in app.world_mut().query::<(&mut Transform, &Camera)>().iter_mut(app.world_mut()) {
                place.translation = Vec3::Y * 1.5;
            }
        }
        drive(&mut app, way != "upstream", way == "exact");
    }
}

/// Inherited and in view, and the ticks of both components.
type Shown = (bool, bool, [bevy::ecs::change_detection::Tick; 2]);

/// 20 random forests over 40 frames of changed flags, parents and removals:
/// each object's visibility is what its tree says, and a component counts as
/// changed when its value did.
#[test]
fn visibility_follows_the_tree_and_marks_only_changes() {
    let (mut turned, mut turned_twice) = ([0; 2], 0);
    for seed in 0..20 {
        let mut random = random(seed);
        let mut app = app();
        app.add_plugins(VisibilityPlugin);
        let mut camera = Camera::default();
        camera.computed.target_info = Some(RenderTargetInfo { physical_size: SCREEN, scale_factor: 1. });
        app.world_mut().spawn((camera, Camera3d::default(), Transform::default()));
        let class = std::any::TypeId::of::<Mesh3d>();
        let mut all: Vec<Entity> = Vec::new();
        for i in 0..300 {
            let flag = [Visibility::Inherited, Visibility::Inherited, Visibility::Visible, Visibility::Hidden][random(4) as usize];
            let mut entity = app.world_mut().spawn((Transform::default(), flag, NoFrustumCulling));
            if random(3) > 0 {
                let mut classes = VisibilityClass::default();
                classes.push(class);
                entity.insert(classes);
            }
            if i > 0 && random(4) > 0 {
                entity.insert(ChildOf(all[random(i) as usize]));
            }
            all.push(entity.id());
        }
        let mut before: Vec<Shown> = Vec::new();
        for frame in 0..40 {
            if frame > 0 {
                for _ in 0..random(6) {
                    let at = random(300);
                    let entity = all[at as usize];
                    match random(4) {
                        0 if at > 0 => _ = app.world_mut().entity_mut(entity).insert(ChildOf(all[random(at) as usize])),
                        1 => _ = app.world_mut().entity_mut(entity).remove::<ChildOf>(),
                        _ => {
                            let flag = [Visibility::Inherited, Visibility::Visible, Visibility::Hidden][random(3) as usize];
                            app.world_mut().entity_mut(entity).insert(flag);
                        }
                    }
                }
            }
            app.update();
            let world = app.world();
            let mut now: Vec<Shown> = Vec::new();
            // A parent always comes before its children in `all`.
            for &entity in &all {
                let entity = world.entity(entity);
                let above = entity.get::<ChildOf>().is_none_or(|c| now[all.iter().position(|e| *e == c.parent()).unwrap()].0);
                let expected = match entity.get::<Visibility>().unwrap() {
                    Visibility::Visible => true,
                    Visibility::Hidden => false,
                    Visibility::Inherited => above,
                };
                let (inherited, view) = (entity.get_ref::<InheritedVisibility>().unwrap(), entity.get_ref::<ViewVisibility>().unwrap());
                // Nothing is culled here, and an object without a class is seen too.
                assert_eq!((inherited.get(), view.get()), (expected, expected), "scene {seed} frame {frame}");
                now.push((expected, view.get(), [inherited.last_changed(), view.last_changed()]));
            }
            for (a, b) in before.iter().zip(&now) {
                assert_eq!(a.1 == b.1, a.2[1] == b.2[1], "scene {seed} frame {frame}");
                // The flag of an object can turn twice in a frame, first with
                // its own change and then with its parent's (upstream's too).
                assert!(a.0 == b.0 || a.2[0] != b.2[0], "scene {seed} frame {frame}");
                turned_twice += usize::from(a.0 == b.0 && a.2[0] != b.2[0]);
                turned[0] += usize::from(a.0 != b.0);
                turned[1] += usize::from(a.1 != b.1);
            }
            before = now;
        }
    }
    println!("turned {turned:?}, twice in a frame {turned_twice}");
    assert!(turned[0] > 500 && turned[1] > 500 && turned_twice < turned[0] / 20, "{turned:?} {turned_twice}");
}
