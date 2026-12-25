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
//! The map stays for point and spot lights with shadow maps, which read it.
//! `GRID_CAMERA_LISTS=0` keeps Bevy's systems (comparisons).
use bevy::camera::primitives::{Aabb, Frustum, Sphere};
use bevy::camera::visibility::{
    check_visibility_cpu_culling, check_visibility_ranges, NoCpuCulling, NoFrustumCulling,
    RenderLayers, SetViewVisibility, VisibilityClass, VisibilityRange, VisibilitySystems,
    VisibleEntities,
};
use bevy::ecs::schedule::ScheduleCleanupPolicy;
use bevy::math::{Affine3A, Vec3A, Vec4};
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use bevy::utils::Parallel;
use std::any::TypeId;

fn enabled() -> bool {
    crate::dev::var("GRID_CAMERA_LISTS").map_or(true, |v| v != "0")
}

pub(crate) fn install(app: &mut App) {
    if !enabled() {
        return;
    }
    let removed = [
        app.remove_systems_in_set(PostUpdate, check_visibility_cpu_culling, ScheduleCleanupPolicy::RemoveSystemsOnly),
        app.remove_systems_in_set(PostUpdate, check_visibility_ranges, ScheduleCleanupPolicy::RemoveSystemsOnly),
    ];
    if !matches!(removed, [Ok(1), Ok(1)]) {
        println!("camera_lists replaced={removed:?}");
    }
    app.add_systems(
        PostUpdate,
        (
            collect.in_set(VisibilitySystems::CheckVisibility),
            check_visibility_ranges.in_set(VisibilitySystems::CheckVisibility).run_if(table_is_read),
        ),
    );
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

type Classes = HashMap<TypeId, Vec<Entity>>;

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
    )>,
    mut scene: Query<
        (
            Entity,
            &InheritedVisibility,
            &mut ViewVisibility,
            Option<&VisibilityClass>,
            Option<&RenderLayers>,
            (Option<&Aabb>, Option<&Sphere>, &GlobalTransform),
            Has<NoFrustumCulling>,
            Option<&VisibilityRange>,
        ),
        Without<NoCpuCulling>,
    >,
    mut queues: Local<Parallel<Vec<Classes>>>,
) {
    let views: Vec<_> = cameras
        .iter()
        .filter(|(.., camera, _)| camera.is_active)
        .map(|(entity, _, frustum, place, layers, _, unculled)| View {
            entity,
            layers: layers.cloned().unwrap_or_default(),
            default_layer: layers.is_none_or(|l| l.intersects(&RenderLayers::default())),
            position: place.translation_vec3a(),
            planes: std::array::from_fn(|i| frustum.half_spaces[i].normal_d()),
            frustum: *frustum,
            culls: !unculled,
        })
        .collect();
    if views.is_empty() {
        return;
    }
    scene.par_iter_mut().for_each_init(
        || {
            let mut queue = queues.borrow_local_mut();
            let len = views.len().max(queue.len());
            queue.resize_with(len, default);
            queue
        },
        |queue, (entity, shown, mut seen, classes, layers, (aabb, sphere, place), unculled, range)| {
            if !shown.get() {
                return;
            }
            let mut moved = None;
            let mut visible = false;
            for (view, queue) in views.iter().zip(queue.iter_mut()) {
                if !layers.map_or(view.default_layer, |l| view.layers.intersects(l)) {
                    continue;
                }
                if range.is_some_and(|range| !in_range(range, place, aabb, view.position)) {
                    continue;
                }
                if !unculled && view.culls {
                    if let Some(aabb) = aabb {
                        let (affine, centre) = moved.get_or_insert_with(|| {
                            let affine = place.affine();
                            (affine, affine.transform_point3a(aabb.center).extend(1.))
                        });
                        if !view.meets(aabb, affine, *centre) {
                            continue;
                        }
                    } else if sphere.is_some_and(|s| !view.frustum.intersects_sphere(s, false)) {
                        continue;
                    }
                }
                visible = true;
                for class in classes.iter().flat_map(|c| c.iter()) {
                    queue.entry(*class).or_default().push(entity);
                }
            }
            if visible {
                seen.set_visible();
            }
        },
    );
    for (i, view) in views.iter().enumerate() {
        let Ok((_, mut lists, ..)) = cameras.get_mut(view.entity) else { continue };
        lists.clear_all();
        for queue in queues.iter_mut() {
            for (class, found) in queue.get_mut(i).into_iter().flatten() {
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
    use bevy::camera::visibility::VisibleEntityRanges;

    /// A random scene of 800 entities and up to four cameras; the same seed
    /// gives the same entities.
    fn scene(seed: u32, one_pass: bool) -> App {
        let mut state = seed.wrapping_mul(2654435761).wrapping_add(7);
        let mut random = move |n: u32| {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            (state >> 8) % n
        };
        bevy::tasks::ComputeTaskPool::get_or_init(Default::default);
        let mut app = App::new();
        app.init_resource::<VisibleEntityRanges>();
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
                Camera { is_active: i == 0 || random(4) != 0, ..default() },
                VisibleEntities::default(),
                frustum,
                GlobalTransform::from(place),
            ));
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
            let (mut new, mut old) = (scene(seed, true), scene(seed, false));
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
