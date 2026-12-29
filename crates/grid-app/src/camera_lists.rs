//! What each camera sees, in one pass over the scene
//! (docs/PERFORMANCE.md "Camera lists in one pass").
//!
//! It replaces Bevy's `check_visibility_cpu_culling`, which walks every
//! entity again for each active camera, and `check_visibility_ranges`, which
//! first fills a hash map with every entity in range of some camera, only for
//! the walks to look each one up in it. Here an entity's distance and box are
//! tested where its components are at hand, and its centre is worked out once
//! for all cameras. The lists and the visibility marks are Bevy's.
//!
//! Most objects are decided by values kept from the frame before, eight at a
//! time (`kept_bounds`); only those near a limit take the exact test here.
//!
//! The map stays for point and spot lights with shadow maps, which read it.
//! `GRID_CAMERA_LISTS=0` keeps Bevy's systems (comparisons).
//!
//! A flat camera (one without `Camera3d`, such as the one that shows the
//! scaled picture and the HUD) draws no 3D mesh and no shadow. It gets no
//! plain 3D meshes in its list and no sun cascades; otherwise its box of the
//! world kept thousands of meshes marked visible that no view draws.
//! `GRID_FLAT_VIEWS=1` fills both as Bevy does.
use bevy::camera::primitives::{Aabb, Frustum};
use bevy::camera::visibility::{
    check_visibility_cpu_culling, check_visibility_ranges, NoCpuCulling, RenderLayers,
    SetViewVisibility, VisibilityRange, VisibilitySystems, VisibleEntities,
};
use bevy::ecs::schedule::ScheduleCleanupPolicy;
use bevy::light::{Cascades, SimulationLightSystems};
use bevy::math::{Affine3A, Vec3A, Vec4};
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use bevy::utils::Parallel;
use std::any::TypeId;

use crate::kept_bounds::{self, Columns, Kept, Lens, Parts};

fn enabled() -> bool {
    crate::dev::var("GRID_CAMERA_LISTS").map_or(true, |v| v != "0")
}

/// Whether flat cameras are filled as Bevy does.
fn flat_filled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| crate::dev::var("GRID_FLAT_VIEWS").is_ok_and(|v| v == "1"))
}

/// Takes the sun cascades of flat cameras away before anything is listed for
/// them; Bevy builds some for every active camera.
fn drop_flat_cascades(
    flat: Query<Entity, (With<Camera>, Without<Camera3d>)>,
    mut lights: Query<&mut Cascades>,
) {
    for mut cascades in &mut lights {
        if flat.iter().any(|camera| cascades.cascades.contains_key(&camera)) {
            cascades.cascades.retain(|view, _| !flat.contains(*view));
        }
    }
}

pub(crate) fn install(app: &mut App) {
    if !flat_filled() {
        app.add_systems(
            PostUpdate,
            drop_flat_cascades
                .after(SimulationLightSystems::UpdateDirectionalLightCascades)
                .before(SimulationLightSystems::UpdateLightFrusta),
        );
    }
    if !enabled() {
        return;
    }
    app.init_resource::<Kept>()
        .add_systems(PostUpdate, collect.in_set(VisibilitySystems::CheckVisibility));
    crate::main_systems::remove_systems(app, |app| {
        let removed = [
            app.remove_systems_in_set(PostUpdate, check_visibility_cpu_culling, ScheduleCleanupPolicy::RemoveSystemsOnly),
            app.remove_systems_in_set(PostUpdate, check_visibility_ranges, ScheduleCleanupPolicy::RemoveSystemsOnly),
        ];
        if !matches!(removed, [Ok(1), Ok(1)]) {
            println!("camera_lists replaced={removed:?}");
        }
        // In here, or a removal that waits would take this one as well.
        app.add_systems(PostUpdate, check_visibility_ranges.in_set(VisibilitySystems::CheckVisibility).run_if(table_is_read));
    });
}

/// Whether anything reads Bevy's `VisibleEntityRanges`.
fn table_is_read(points: Query<&PointLight>, spots: Query<&SpotLight>) -> bool {
    !crate::sun_lists::enabled()
        || crate::shadow_cull::traced()
        || points.iter().any(|l| l.shadow_maps_enabled)
        || spots.iter().any(|l| l.shadow_maps_enabled)
}

/// Bevy's range test (`check_visibility_ranges`) for one view.
pub(crate) fn in_range(range: &VisibilityRange, place: &GlobalTransform, aabb: Option<&Aabb>, view: Vec3A) -> bool {
    let at = match aabb {
        Some(aabb) if range.use_aabb => place.affine().transform_point3a(aabb.center),
        _ => place.translation_vec3a(),
    };
    range.is_visible_at_all((view - at).length())
}

struct View {
    entity: Entity,
    lens: Lens,
    layers: RenderLayers,
    /// Whether it draws entities without `RenderLayers`.
    default_layer: bool,
    position: Vec3A,
    /// The four sides and the near plane; the far plane does not cull.
    planes: [Vec4; 5],
    frustum: Frustum,
    culls: bool,
}

impl View {
    /// `Frustum::intersects_sphere` around the box, then `intersects_obb`,
    /// both with the near plane and without the far one. A box whose centre
    /// is inside a plane passes both there, so most planes need no radius.
    #[allow(clippy::neg_cmp_op_on_partial_ord)] // NaN passes, as in Bevy
    fn meets(&self, aabb: &Aabb, affine: &Affine3A, centre: Vec4) -> bool {
        self.planes.iter().all(|plane| {
            let distance = plane.dot(centre);
            distance > 0. || {
                let along = aabb.relative_radius(&Vec3A::from_vec4(*plane), &affine.matrix3);
                !(distance + along <= 0.)
                    && !(distance + (affine.matrix3 * aabb.half_extents).length() <= 0.)
            }
        })
    }
}

impl View {
    /// Whether it sees the object in `row`, by Bevy's own tests.
    fn sees(&self, table: &Columns, row: usize) -> bool {
        let (_, _, _, layers, (aabb, sphere, place), unculled, range) = table;
        let (place, aabb) = (&place[row], aabb.as_ref().map(|a| &a[row]));
        if !layers.as_ref().map_or(self.default_layer, |l| self.layers.intersects(&l[row])) {
            return false;
        }
        if range.as_ref().is_some_and(|range| !in_range(&range[row], place, aabb, self.position)) {
            return false;
        }
        if *unculled || !self.culls {
            return true;
        }
        match (aabb, sphere) {
            (Some(aabb), _) => {
                let affine = place.affine();
                self.meets(aabb, &affine, affine.transform_point3a(aabb.center).extend(1.))
            }
            (None, Some(sphere)) => self.frustum.intersects_sphere(&sphere[row], false),
            (None, None) => true,
        }
    }
}

/// What one thread found.
#[derive(Default)]
struct Found {
    /// Per camera, what is a plain 3D mesh and nothing else.
    solid: Vec<Vec<Entity>>,
    /// Per camera, the others by visibility class.
    lists: Vec<HashMap<TypeId, Vec<Entity>>>,
    /// Entities some camera sees.
    seen: Vec<Entity>,
}

/// Goes through the tables by columns: most entities are hidden, and one of
/// those costs a look at its flag instead of fetching all its components.
#[allow(clippy::type_complexity)]
fn collect(
    mut cameras: Query<(
        Entity,
        &mut VisibleEntities,
        &Frustum,
        &GlobalTransform,
        Option<&RenderLayers>,
        &Camera,
        Has<NoCpuCulling>,
        Has<Camera3d>,
    )>,
    scene: Query<kept_bounds::Components, (With<ViewVisibility>, Without<NoCpuCulling>)>,
    mut marks: Query<&mut ViewVisibility, Without<NoCpuCulling>>,
    mut queues: Local<Parallel<Found>>,
    mut kept: ResMut<Kept>,
) {
    let views: Vec<_> = cameras
        .iter()
        .filter(|(.., camera, _, _)| camera.is_active)
        .map(|(entity, _, frustum, place, layers, _, unculled, solid)| {
            let layers = layers.cloned().unwrap_or_default();
            let position = place.translation_vec3a();
            let planes = std::array::from_fn(|i| frustum.half_spaces[i].normal_d());
            View {
                entity,
                lens: Lens::new(&planes, position, &layers, !unculled, !solid && !flat_filled()),
                default_layer: layers.intersects(&RenderLayers::default()),
                layers,
                position,
                planes,
                frustum: *frustum,
                culls: !unculled,
            }
        })
        .collect();
    if views.is_empty() {
        return;
    }
    let tables: Vec<Columns> = scene.contiguous_iter().expect("components in columns").collect();
    kept.retain(&tables);
    let mut held = kept.take(&tables);
    let parts = Parts::new(&mut held);
    crate::columns::each_block(
        &crate::columns::blocks(tables.iter().map(|table| table.0.len())),
        &queues,
        |queue| {
            let len = views.len().max(queue.lists.len());
            queue.lists.resize_with(len, default);
            queue.solid.resize_with(len, default);
        },
        |queue, number, block| {
            let table = &tables[number];
            let Found { solid, lists, seen } = queue;
            parts.each(number, block, |eight, first| {
                let mut any = 0;
                kept_bounds::test(eight, table, first, views.iter().map(|v| &v.lens), |view, verdict, plain| {
                    let asked = kept_bounds::rows(verdict.ask).filter(|row| views[view].sees(table, first + row));
                    let mask = verdict.sure | asked.fold(0, |all, row| all | 1 << row);
                    any |= mask;
                    solid[view].extend(kept_bounds::rows(mask & plain).map(|row| table.0[first + row]));
                    for row in kept_bounds::rows(mask & !plain) {
                        for class in table.2.iter().flat_map(|c| c[first + row].iter()) {
                            lists[view].entry(*class).or_default().push(table.0[first + row]);
                        }
                    }
                });
                seen.extend(kept_bounds::rows(any).map(|row| table.0[first + row]));
            });
        },
    );
    kept.put(&tables, held);
    for entity in queues.iter_mut().flat_map(|queue| queue.seen.drain(..)) {
        if let Ok(mut seen) = marks.get_mut(entity) {
            seen.set_visible();
        }
    }
    for (i, view) in views.iter().enumerate() {
        let Ok((_, mut lists, ..)) = cameras.get_mut(view.entity) else { continue };
        lists.clear_all();
        for queue in queues.iter_mut() {
            if let Some(found) = queue.solid.get_mut(i).filter(|found| !found.is_empty()) {
                lists.get_mut(TypeId::of::<Mesh3d>()).append(found);
            }
            for (class, found) in queue.lists.get_mut(i).into_iter().flatten() {
                lists.get_mut(*class).append(found);
            }
        }
        // The render world compares the list with the frame before in lockstep.
        for list in lists.entities.values_mut() {
            list.sort_unstable();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::camera::primitives::Sphere;
    use bevy::camera::visibility::{NoFrustumCulling, VisibilityClass, VisibleEntityRanges};

    /// What every second camera of a scene is.
    #[derive(Clone, Copy, PartialEq)]
    enum Second {
        Solid,
        Flat,
        Off,
    }

    /// A random scene of 800 entities and up to four cameras; the same seed
    /// gives the same entities.
    fn scene(seed: u32, one_pass: bool, second: Second) -> App {
        let mut state = seed.wrapping_mul(2654435761).wrapping_add(7);
        let mut random = move |n: u32| {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            (state >> 8) % n
        };
        bevy::tasks::ComputeTaskPool::get_or_init(Default::default);
        let mut app = App::new();
        app.init_resource::<VisibleEntityRanges>().init_resource::<Kept>();
        if one_pass {
            app.add_systems(Update, collect);
        } else {
            app.add_systems(Update, (check_visibility_ranges, check_visibility_cpu_culling).chain());
        }
        let world = app.world_mut();
        for i in 0..1 + random(4) {
            let place = Transform::from_xyz(random(100) as f32 - 50., 2., random(100) as f32 - 50.)
                .with_rotation(Quat::from_euler(EulerRot::YXZ, random(628) as f32 / 100., random(100) as f32 / 100. - 0.5, 0.));
            let projection = Mat4::perspective_infinite_reverse_rh(0.6 + random(100) as f32 / 100., 1.6, 0.1);
            let frustum = Frustum(bevy::math::primitives::ViewFrustum::from_clip_from_world(&(projection * place.to_matrix().inverse())));
            let mut camera = world.spawn((
                Camera { is_active: (i == 0 || random(4) != 0) && (i % 2 == 0 || second != Second::Off), ..default() },
                VisibleEntities::default(),
                frustum,
                GlobalTransform::from(place),
            ));
            if i % 2 == 0 || second != Second::Flat {
                camera.insert(Camera3d::default());
            }
            match random(6) {
                0 => _ = camera.insert(RenderLayers::layer(3)),
                1 => _ = camera.insert(RenderLayers::from_layers(&[0, 3])),
                2 if i > 0 => _ = camera.insert(NoCpuCulling),
                _ => {}
            }
        }
        for _ in 0..800 {
            let spread = [20, 150, 900][random(3) as usize];
            let place = Transform::from_xyz(random(spread) as f32 - spread as f32 / 2., random(12) as f32 - 2., random(spread) as f32 - spread as f32 / 2.)
                .with_rotation(Quat::from_rotation_y(random(628) as f32 / 100.))
                .with_scale(Vec3::new(1. + random(3) as f32, 1., 0.5));
            let shown = if random(8) == 0 { InheritedVisibility::HIDDEN } else { InheritedVisibility::VISIBLE };
            let mut entity = world.spawn((GlobalTransform::from(place), shown, ViewVisibility::default()));
            // The classes a plugin's hook gives a mesh; some have none, some two.
            let mut classes = VisibilityClass::default();
            if random(10) != 0 {
                classes.push(TypeId::of::<Mesh3d>());
            }
            if random(10) == 0 {
                classes.push(TypeId::of::<Mesh2d>());
            }
            if !classes.is_empty() || random(2) == 0 {
                entity.insert(classes);
            }
            match random(12) {
                0 => {}
                1 => _ = entity.insert(Sphere { center: Vec3A::from(place.translation), radius: random(50) as f32 / 10. }),
                _ => {
                    entity.insert(Aabb {
                        center: Vec3A::new(random(10) as f32 / 10., 0.5, 0.),
                        half_extents: Vec3A::new(0.1 + random(40) as f32 / 10., 0.1 + random(20) as f32 / 10., random(30) as f32 / 10.),
                    });
                }
            }
            match random(12) {
                0 => _ = entity.insert(NoFrustumCulling),
                1 => _ = entity.insert(NoCpuCulling),
                2 => _ = entity.insert(RenderLayers::layer(3)),
                3 => _ = entity.insert(RenderLayers::none()),
                _ => {}
            }
            if random(3) == 0 {
                let from = random(60) as f32;
                entity.insert(VisibilityRange {
                    start_margin: from..from + 2.,
                    end_margin: from + 20.0..from + 10. + random(200) as f32,
                    use_aabb: random(2) == 0,
                });
            }
        }
        app
    }

    type Lists = Vec<(Entity, Vec<(TypeId, Vec<Entity>)>)>;

    fn result(app: &mut App) -> (Lists, Vec<Entity>) {
        let world = app.world_mut();
        let lists = world
            .query::<(Entity, &VisibleEntities)>()
            .iter(world)
            .map(|(e, v)| {
                let mut lists: Vec<_> = v.entities.iter().filter(|(_, l)| !l.is_empty()).map(|(c, l)| (*c, l.clone())).collect();
                lists.sort();
                (e, lists)
            })
            .collect();
        let seen = world.query::<(Entity, &ViewVisibility)>().iter(world).filter(|(_, v)| v.get()).map(|(e, _)| e).collect();
        (lists, seen)
    }

    /// 100 scenes, each for two frames: the same sorted list for each camera
    /// and the same entities marked visible as Bevy's two systems leave.
    #[test]
    fn one_pass_equals_bevys_systems() {
        let mut listed = 0;
        for seed in 0..100 {
            let (mut new, mut old) = (scene(seed, true, Second::Solid), scene(seed, false, Second::Solid));
            for _ in 0..2 {
                new.update();
                old.update();
                let (a, b) = (result(&mut new), result(&mut old));
                assert_eq!(a, b, "scene {seed}");
                listed += a.0.iter().flat_map(|(_, l)| l).map(|(_, l)| l.len()).sum::<usize>();
            }
        }
        assert!(listed > 10_000, "{listed}");
    }

    /// The same change to both worlds of a scene: moves, new boxes, ranges,
    /// layers and classes, hidden, new and removed objects, moved cameras.
    fn change(app: &mut App, seed: u32) {
        let mut state = seed.wrapping_mul(2654435761).wrapping_add(99);
        let mut random = move |n: u32| {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            (state >> 8) % n
        };
        let world = app.world_mut();
        let mut all: Vec<Entity> = world.query_filtered::<Entity, With<InheritedVisibility>>().iter(world).collect();
        let mut cameras: Vec<Entity> = world.query_filtered::<Entity, With<Camera>>().iter(world).collect();
        all.sort();
        cameras.sort();
        for camera in cameras {
            if random(2) == 0 {
                let place = Transform::from_xyz(random(100) as f32 - 50., 2., random(100) as f32 - 50.).looking_to(Vec3::X, Vec3::Y);
                let projection = Mat4::perspective_infinite_reverse_rh(1.1, 1.6, 0.1);
                let frustum = Frustum(bevy::math::primitives::ViewFrustum::from_clip_from_world(&(projection * place.to_matrix().inverse())));
                world.entity_mut(camera).insert((frustum, GlobalTransform::from(place)));
            }
        }
        for _ in 0..60 {
            let id = all[random(all.len() as u32) as usize];
            let Ok(mut entity) = world.get_entity_mut(id) else { continue };
            let at = Vec3::new(random(90) as f32 - 45., random(9) as f32, random(90) as f32 - 45.);
            match random(11) {
                0..=2 => *entity.get_mut::<GlobalTransform>().unwrap() = Transform::from_translation(at).into(),
                3 => _ = entity.insert(Aabb { center: Vec3A::ZERO, half_extents: Vec3A::splat(random(90) as f32 / 10.) }),
                4 => _ = entity.remove::<Aabb>(),
                5 => _ = entity.insert(RenderLayers::from_layers(&[random(4) as usize, random(90) as usize])),
                6 => _ = entity.insert(InheritedVisibility::VISIBLE),
                7 => _ = entity.insert(InheritedVisibility::HIDDEN),
                8 => {
                    let from = random(40) as f32;
                    entity.insert(VisibilityRange { start_margin: from..from, end_margin: from + 20.0..from + 20., use_aabb: random(2) == 0 });
                }
                9 => {
                    let mut classes = VisibilityClass::default();
                    classes.push(if random(2) == 0 { TypeId::of::<Mesh3d>() } else { TypeId::of::<Mesh2d>() });
                    entity.insert(classes);
                }
                _ => entity.despawn(),
            }
            if random(4) == 0 {
                let mut solid = VisibilityClass::default();
                solid.push(TypeId::of::<Mesh3d>());
                let place = GlobalTransform::from_translation(at * [1., 1., 300.][random(3) as usize]);
                world.spawn((place, solid, InheritedVisibility::VISIBLE, ViewVisibility::default(), Aabb { center: Vec3A::X, half_extents: Vec3A::ONE }));
            }
        }
    }

    /// What is kept from earlier frames never outlives a change: 60 scenes,
    /// each for 12 frames with changes in between.
    #[test]
    fn kept_bounds_follow_every_change() {
        let mut listed = 0;
        for seed in 0..60 {
            let (mut new, mut old) = (scene(seed, true, Second::Solid), scene(seed, false, Second::Solid));
            for frame in 0..12 {
                new.update();
                old.update();
                let (a, b) = (result(&mut new), result(&mut old));
                assert_eq!(a, b, "scene {seed} frame {frame}");
                listed += a.0.iter().flat_map(|(_, l)| l).map(|(_, l)| l.len()).sum::<usize>();
                // Every third frame nothing changes.
                if frame % 3 != 2 {
                    change(&mut new, seed * 100 + frame);
                    change(&mut old, seed * 100 + frame);
                }
            }
        }
        assert!(listed > 50_000, "{listed}");
    }

    /// A flat camera lists what Bevy lists for it without the plain 3D
    /// meshes, and marks none of them; the other cameras see the same.
    #[test]
    fn a_flat_camera_sees_no_plain_3d_mesh() {
        let mut left_out = 0;
        for seed in 0..100 {
            let mut new = scene(seed, true, Second::Flat);
            let (mut old, mut without) = (scene(seed, false, Second::Flat), scene(seed, false, Second::Off));
            for app in [&mut new, &mut old, &mut without] {
                app.update();
            }
            let (new, mut bevy, solid_only) = (result(&mut new), result(&mut old), result(&mut without));
            let world = old.world_mut();
            let solid: std::collections::HashSet<Entity> = world
                .query::<(Entity, &VisibilityClass)>()
                .iter(world)
                .filter(|(_, c)| c.len() == 1 && c[0] == TypeId::of::<Mesh3d>())
                .map(|(e, _)| e)
                .collect();
            for (camera, lists) in &mut bevy.0 {
                if !world.entity(*camera).contains::<Camera3d>() {
                    for (_, list) in lists.iter_mut() {
                        left_out += list.len();
                        list.retain(|e| !solid.contains(e));
                        left_out -= list.len();
                    }
                    lists.retain(|(_, list)| !list.is_empty());
                }
            }
            bevy.1.retain(|e| !solid.contains(e) || solid_only.1.contains(e));
            assert_eq!(new, bevy, "scene {seed}");
        }
        assert!(left_out > 1000, "{left_out}");
    }

    /// Only cameras with `Camera3d` keep their cascades.
    #[test]
    fn a_flat_camera_gets_no_cascades() {
        let mut world = World::new();
        let solid = world.spawn(Camera3d::default()).id();
        let flat = world.spawn(Camera2d).id();
        let mut cascades = Cascades::default();
        for view in [solid, flat] {
            cascades.cascades.insert(view, Vec::new());
        }
        let light = world.spawn(cascades).id();
        for _ in 0..2 {
            world.run_system_cached(drop_flat_cascades).unwrap();
            let kept = &world.get::<Cascades>(light).unwrap().cascades;
            assert_eq!(kept.keys().copied().collect::<Vec<_>>(), [solid]);
        }
    }

    /// Bevy's systems leave the schedule, and its table is filled only while
    /// a light with a shadow map reads it.
    #[test]
    fn the_range_table_is_filled_only_when_read() {
        let mut app = App::new();
        app.add_systems(
            PostUpdate,
            (check_visibility_cpu_culling, check_visibility_ranges).in_set(VisibilitySystems::CheckVisibility),
        );
        install(&mut app);
        let again = app.remove_systems_in_set(PostUpdate, check_visibility_cpu_culling, ScheduleCleanupPolicy::RemoveSystemsOnly);
        assert!(!matches!(again, Ok(n) if n > 0), "{again:?}");
        let world = app.world_mut();
        let read = |world: &mut World| world.run_system_cached(table_is_read).unwrap();
        assert!(!read(world));
        world.spawn(PointLight::default());
        assert!(!read(world));
        world.spawn(SpotLight { shadow_maps_enabled: true, ..default() });
        assert!(read(world));
    }
}
