//! The sun's shadow caster lists in one pass over the casters
//! (docs/PERFORMANCE.md "Sun shadow lists in one pass").
//!
//! It replaces four systems that each walked every cascade's list and looked
//! its entities up again: Bevy's `check_dir_light_mesh_visibility`,
//! `source_trees::swap_shadow_twins`, `shadow_cull::cull` and
//! `shadow_layout::car_casters`. The lists hold the same casters and the same
//! entities are marked visible. One thing differs: they are sorted after the
//! twins took their parts' places. The render world compares each list with
//! the frame before in lockstep and needs them sorted; out of order, one
//! caster less made it queue the casters behind the next twin again.
//!
//! Values kept from the frame before settle most casters, eight at a time
//! (`kept_bounds`); only those near a cascade's limit take the exact test.
//!
//! `GRID_SUN_LISTS=0` keeps the four systems (comparisons).
use crate::cockpit::{focus_lod::ComponentCaster, ownership::{ExteriorCaster, FocusCaster}};
use crate::pipeline_warmup::WarmSpecimen;
use crate::shadow_cull::{reaches, slice_planes, Plane, MARGIN_TEXELS};
use crate::shadow_layout::CarCasters;
use crate::source_light_trial::SourceSun;
use crate::source_trees::{ShadowTwin, TwinOf};
use bevy::camera::primitives::{Aabb, CascadesFrusta, Frustum};
use bevy::camera::visibility::{
    CascadesVisibleEntities, NoCpuCulling, NoFrustumCulling, RenderLayers, SetViewVisibility,
    VisibilitySystems,
};
use bevy::ecs::schedule::ScheduleCleanupPolicy;
use bevy::light::{
    check_dir_light_mesh_visibility, CascadeShadowConfig, Cascades, NotShadowCaster,
    SimulationLightSystems,
};
use bevy::math::{Affine3A, Vec3A, Vec4};
use bevy::prelude::*;
use bevy::utils::Parallel;

use crate::kept_bounds::{self, Columns, Kept, Lens, Parts, ROWS};

pub(crate) fn enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| crate::dev::var("GRID_SUN_LISTS").map_or(true, |v| v != "0"))
}

/// What `shadow_cull` and `shadow_layout` are set to.
#[derive(Resource, Clone, Copy)]
struct Setup {
    cull: bool,
    layout: bool,
}

pub(crate) fn install(app: &mut App) {
    if !enabled() {
        return;
    }
    crate::main_systems::remove_systems(app, |app| {
        match app.remove_systems_in_set(
            PostUpdate,
            check_dir_light_mesh_visibility,
            ScheduleCleanupPolicy::RemoveSystemsOnly,
        ) {
            Ok(1) => {}
            // Both would fill the lists; the result is the same, only slower.
            other => println!("sun_lists replaced={other:?}"),
        }
    });
    app.init_resource::<Kept>().insert_resource(Setup {
        cull: crate::shadow_cull::enabled(),
        layout: crate::shadow_layout::enabled(),
    })
    .add_systems(
        PostUpdate,
        // The constraints of the system it replaces (bevy_light 0.19.1).
        collect
            .in_set(SimulationLightSystems::CheckLightVisibility)
            .after(VisibilitySystems::CalculateBounds)
            .after(TransformSystems::Propagate)
            .after(SimulationLightSystems::UpdateLightFrusta)
            .after(VisibilitySystems::CheckVisibility)
            .before(VisibilitySystems::MarkNewlyHiddenEntitiesInvisible),
    );
}

/// Plane directions whose box radius is kept per caster.
const KEPT: usize = 32;

/// The frusta of a view's cascades. Their planes share a few directions (the
/// light's axes), so a box's radius along each is worked out once.
#[derive(Default)]
struct Frusta {
    /// Per cascade its planes (normal and distance) and their directions.
    cascades: Vec<[(Vec4, u8); 5]>,
    directions: Vec<Vec3A>,
}

impl Frusta {
    fn set(&mut self, frusta: &[Frustum]) {
        self.cascades.clear();
        self.directions.clear();
        for frustum in frusta {
            // Without the near plane (index 4): a caster can lie before it.
            self.cascades.push([0, 1, 2, 3, 5].map(|i| {
                let plane = &frustum.half_spaces[i];
                let normal = plane.normal();
                // The radius takes absolute values: a direction and its
                // opposite give the same bits.
                let at = self.directions.iter().position(|d| *d == normal || *d == -normal);
                let at = at.unwrap_or_else(|| {
                    self.directions.push(normal);
                    self.directions.len() - 1
                });
                (plane.normal_d(), at as u8)
            }));
        }
    }

    /// The cascades whose frustum the box meets, one bit each: the test of
    /// `Frustum::intersects_obb` without the near plane.
    #[allow(clippy::neg_cmp_op_on_partial_ord)] // NaN meets, as in Bevy's test
    fn meets(&self, aabb: &Aabb, affine: &Affine3A) -> u32 {
        let centre = affine.transform_point3a(aabb.center).extend(1.);
        let mut radii = [f32::NAN; KEPT];
        let mut radius = |at: u8| {
            let i = usize::from(at);
            if let Some(kept) = radii.get(i)
                && !kept.is_nan()
            {
                return *kept;
            }
            let radius = aabb.relative_radius(&self.directions[i], &affine.matrix3);
            if let Some(kept) = radii.get_mut(i) {
                *kept = radius;
            }
            radius
        };
        let mut bits = 0;
        for (i, planes) in self.cascades.iter().enumerate() {
            if planes.iter().all(|(plane, at)| !(plane.dot(centre) + radius(*at) <= 0.)) {
                bits |= 1 << i;
            }
        }
        bits
    }
}

/// The camera slice a cascade shades (`shadow_cull`).
struct Slice {
    planes: Vec<Plane>,
    margin: f32,
}

#[derive(Default)]
struct Queue {
    lists: Vec<Vec<Entity>>,
    twins: Vec<Entity>,
    envelope: Vec<Entity>,
    /// Casters that reach some cascade.
    seen: Vec<Entity>,
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)] // a Bevy system's parameters
fn collect(
    setup: Res<Setup>,
    mut car: Option<ResMut<CarCasters>>,
    mut lights: Query<
        (
            Entity,
            (&DirectionalLight, &ViewVisibility, Option<&RenderLayers>, Has<SourceSun>),
            (&GlobalTransform, &CascadeShadowConfig, &Cascades, &CascadesFrusta),
            &mut CascadesVisibleEntities,
        ),
        Without<SpotLight>,
    >,
    // A twin casts only in its part's place.
    casters: Query<
        (
            kept_bounds::Components,
            Option<&ShadowTwin>,
            (Has<WarmSpecimen>, Has<FocusCaster>, Has<ComponentCaster>, Has<ExteriorCaster>),
        ),
        (
            (With<Mesh3d>, With<ViewVisibility>),
            Without<NotShadowCaster>,
            Without<DirectionalLight>,
            Without<NoCpuCulling>,
            Without<TwinOf>,
        ),
    >,
    mut marks: Query<&mut ViewVisibility, (With<Mesh3d>, Without<DirectionalLight>, Without<TwinOf>)>,
    mut twins: Query<(&mut ViewVisibility, Option<&Aabb>, Option<&GlobalTransform>, Has<NoFrustumCulling>), (With<TwinOf>, Without<DirectionalLight>)>,
    exterior: Query<(Entity, &InheritedVisibility, Has<NotShadowCaster>), With<ExteriorCaster>>,
    cameras: Query<(&GlobalTransform, &Projection)>,
    eyes: Query<&GlobalTransform, With<Camera>>,
    mut queues: Local<Parallel<Queue>>,
    (mut frusta, mut kept): (Local<Frusta>, ResMut<Kept>),
) {
    if let Some(car) = car.as_deref_mut() {
        car.start();
    }
    for (light, (directional, seen, mask, sun), (transform, config, cascades, light_frusta), mut visible) in &mut lights {
        visible.entities.retain(|view, _| light_frusta.frusta.contains_key(view));
        // Without shadow maps the light has no lists.
        if !directional.shadow_maps_enabled || !seen.get() {
            visible.entities.clear();
            continue;
        }
        let mask = mask.unwrap_or_default();
        let forward = Vec3A::from(transform.forward().as_vec3());
        for (view, view_frusta) in &light_frusta.frusta {
            let lists = visible.entities.entry(*view).or_default();
            lists.resize(view_frusta.len(), default());
            frusta.set(view_frusta);
            let slices = match (cameras.get(*view), cascades.cascades.get(view)) {
                (Ok(camera), Some(cascades)) if setup.cull => {
                    slices(camera, forward, config, cascades, view_frusta.len(), usize::from(setup.layout))
                }
                _ => Vec::new(),
            };
            // Where Bevy measures the ranges from; none is in range of no camera.
            let eye = eyes.get(*view).ok().map(GlobalTransform::translation_vec3a);
            let all = ((1u64 << view_frusta.len()) - 1) as u32;
            let owned = car.as_deref();
            let cockpit = owned.is_some_and(|c| c.cockpit_viewer() == Some(*view));
            let active = owned.is_some_and(|c| c.is_active());
            let shell = sun && cockpit && active;
            for queue in queues.iter_mut() {
                queue.lists.resize_with(view_frusta.len(), Vec::new);
            }
            let (frusta, slices, boxes) = (&*frusta, &slices, &twins.as_readonly());
            // Without an eye every caster takes the exact test.
            let lenses: Vec<_> = frusta.cascades.iter()
                .map(|planes| Lens::new(&planes.map(|(plane, _)| plane), eye.unwrap_or(Vec3A::NAN), mask, true, false))
                .collect();
            // By columns, as in `camera_lists`.
            let (tables, others): (Vec<Columns>, Vec<_>) = casters
                .contiguous_iter()
                .expect("components in columns")
                .map(|(columns, twin, kinds)| (columns, (twin, kinds)))
                .unzip();
            let mut held = kept.take(&tables);
            let parts = Parts::new(&mut held);
            // The cascades a caster reaches by Bevy's own tests, one bit each.
            let exactly = |table: &Columns, row: usize| {
                let (_, _, _, layers, (aabb, _, place), unculled, range) = table;
                let (aabb, place) = (aabb.as_ref().map(|a| &a[row]), &place[row]);
                let ranged = range.as_ref().is_none_or(|range| {
                    eye.is_some_and(|eye| crate::camera_lists::in_range(&range[row], place, aabb, eye))
                });
                if !ranged || !mask.intersects(layers.as_ref().map(|l| &l[row]).unwrap_or_default()) {
                    return 0;
                }
                match aabb {
                    Some(aabb) if !unculled => frusta.meets(aabb, &place.affine()),
                    _ => all,
                }
            };
            // Lists the caster in a table's row, which reaches the cascades `met`.
            let cast = |queue: &mut Queue, number: usize, row: usize, met: u32| {
                let (entities, _, _, _, (aabb, _, place), unculled, _) = &tables[number];
                let (twin, (specimen, focus, component, outside)) = others[number];
                let (entity, twin) = (entities[row], twin.map(|t| &t[row]));
                let bounds = aabb.as_ref().map(|aabb| (aabb[row], place[row].affine()));
                queue.seen.push(entity);
                let part = owned.is_some_and(|c| c.owns(entity));
                // What casts, and its box unless nothing may cull it.
                let (caster, bounds) = match twin {
                    Some(twin) => {
                        queue.twins.push(twin.entity);
                        let bounds = boxes.get(twin.entity).ok().and_then(|(_, aabb, place, unculled)| {
                            let (aabb, place) = aabb.zip(place)?;
                            (!unculled).then(|| (*aabb, place.affine()))
                        });
                        (twin.entity, bounds)
                    }
                    None => (entity, bounds.filter(|_| !unculled)),
                };
                // The twin that takes the place is no specimen.
                let specimen = specimen && twin.is_none();
                let mut swept = None;
                for i in (0..view_frusta.len()).filter(|i| met & (1 << i) != 0) {
                    if owned.is_some() {
                        if i == 0 {
                            if shell && part && outside {
                                queue.envelope.push(entity);
                            }
                            let casts = specimen || part && if cockpit { focus || component } else { !component };
                            if !active || !casts {
                                continue;
                            }
                        } else if part {
                            continue;
                        }
                    }
                    if let (Some(Some(slice)), Some((aabb, affine))) = (slices.get(i), &bounds) {
                        let (centre, axes) = swept.get_or_insert_with(|| {
                            let m = affine.matrix3;
                            let half = aabb.half_extents;
                            (affine.transform_point3a(aabb.center), [m.x_axis * half.x, m.y_axis * half.y, m.z_axis * half.z])
                        });
                        if !reaches(&slice.planes, forward, *centre, axes, slice.margin) {
                            continue;
                        }
                    }
                    queue.lists[i].push(caster);
                }
            };
            crate::columns::each_block(
                &crate::columns::blocks(tables.iter().map(|table| table.0.len())),
                &queues,
                |queue| queue.lists.resize_with(view_frusta.len(), Vec::new),
                |queue, number, block| {
                    let table = &tables[number];
                    parts.each(number, block, |eight, first| {
                        // The cascades each row reaches for certain; the rows
                        // that reach any; those with an open question.
                        let (mut met, mut any, mut open) = ([0u32; ROWS], 0, 0);
                        kept_bounds::test(eight, table, first, lenses.iter(), |cascade, verdict, _| {
                            any |= verdict.sure | verdict.ask;
                            open |= verdict.ask;
                            for row in kept_bounds::rows(verdict.sure) {
                                met[row] |= 1 << cascade;
                            }
                        });
                        for row in kept_bounds::rows(any) {
                            let met = if open >> row & 1 == 0 { met[row] } else { exactly(table, first + row) };
                            if met != 0 {
                                cast(queue, number, first + row, met);
                            }
                        }
                    });
                },
            );
            kept.put(&tables, held);
            for list in lists.iter_mut() {
                list.entities.clear();
            }
            for queue in queues.iter_mut() {
                for (list, found) in lists.iter_mut().zip(&mut queue.lists) {
                    list.entities.append(found);
                }
            }
            for list in lists.iter_mut() {
                list.shrink();
                list.entities.sort_unstable();
            }
            if shell && let Some(car) = car.as_deref_mut() {
                car.set_shell(light, queues.iter_mut().map(|q| &mut q.envelope), &exterior);
            }
        }
    }
    for queue in queues.iter_mut() {
        for caster in queue.seen.drain(..) {
            if let Ok(mut seen) = marks.get_mut(caster) {
                seen.set_visible();
            }
        }
        for twin in queue.twins.drain(..) {
            if let Ok((mut seen, ..)) = twins.get_mut(twin) {
                seen.set_visible();
            }
        }
    }
}

/// The slices the cascades from `first` on shade, as `shadow_cull::cull` has
/// them. A face the light crosses cannot separate and is left out.
fn slices(
    (camera, projection): (&GlobalTransform, &Projection),
    light: Vec3A,
    config: &CascadeShadowConfig,
    cascades: &[bevy::light::cascade::Cascade],
    count: usize,
    first: usize,
) -> Vec<Option<Slice>> {
    let world_from_view = camera.affine();
    let overlap = 1. - config.overlap_proportion;
    (0..count)
        .map(|i| {
            let (far, cascade) = (*config.bounds.get(i)?, cascades.get(i)?);
            if i < first {
                return None;
            }
            let near = if i == 0 { config.minimum_distance } else { overlap * config.bounds[i - 1] };
            let corners = projection
                .get_frustum_corners(-near, -far)
                .map(|c| world_from_view.transform_point3a(c));
            let mut planes = slice_planes(&corners).to_vec();
            planes.retain(|p| !p.crossed_by(light));
            Some(Slice { planes, margin: MARGIN_TEXELS * cascade.texel_size })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::camera::visibility::{ViewVisibility, VisibilityRange};
    use bevy::light::cascade::Cascade;
    use bevy::math::Mat3A;
    use std::collections::BTreeSet;

    struct Scene {
        app: App,
        sun: Entity,
        views: [Entity; 2],
    }

    /// A random scene of 600 casters of every kind; the same seed gives the
    /// same entities.
    fn scene(seed: u32, one_pass: bool) -> Scene {
        let mut state = seed.wrapping_mul(2654435761).wrapping_add(1);
        let mut random = move |n: u32| {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            (state >> 8) % n
        };
        bevy::tasks::ComputeTaskPool::get_or_init(Default::default);
        let mut app = App::new();
        // The same resources in both: the entities get the same numbers.
        app.init_resource::<CarCasters>()
            .init_resource::<Kept>()
            .init_resource::<bevy::camera::visibility::VisibleEntityRanges>()
            .insert_resource(Setup { cull: true, layout: crate::shadow_layout::enabled() });
        if one_pass {
            app.add_systems(Update, collect);
        } else {
            app.add_systems(
                Update,
                (
                    bevy::camera::visibility::check_visibility_ranges,
                    check_dir_light_mesh_visibility,
                    crate::source_trees::swap_shadow_twins,
                    crate::shadow_cull::cull,
                    crate::shadow_layout::car_casters,
                )
                    .chain(),
            );
        }
        let world = app.world_mut();
        let turn = |r: &mut dyn FnMut(u32) -> u32| {
            Quat::from_euler(EulerRot::YXZ, r(628) as f32 / 100., r(100) as f32 / 100. - 0.5, 0.)
        };
        let views = std::array::from_fn(|_| {
            world
                .spawn((
                    Camera::default(),
                    GlobalTransform::from(Transform::from_xyz(random(100) as f32 - 50., 2., random(100) as f32 - 50.).with_rotation(turn(&mut random))),
                    Projection::Perspective(PerspectiveProjection::default()),
                ))
                .id()
        });
        let place = Transform::from_rotation(Quat::from_rotation_y(random(628) as f32 / 100.) * Quat::from_rotation_x(-0.3 - random(100) as f32 / 100.));
        let config = CascadeShadowConfig { bounds: vec![4., 15., 60., 250.], overlap_proportion: 0.2, minimum_distance: 0.5 };
        let (mut cascades, mut frusta) = (Cascades::default(), CascadesFrusta::default());
        for view in views {
            let mut list = Vec::new();
            let mut boxes = Vec::new();
            for reach in [3f32, 20., 80., 260.] {
                let at = Vec3::new(random(60) as f32 - 30., 0., random(60) as f32 - 30.);
                let world_from_cascade = Mat4::from_rotation_translation(place.rotation, at);
                let clip_from_cascade = Mat4::orthographic_rh(-reach, reach, -reach, reach, 400., -400.);
                let clip_from_world = clip_from_cascade * world_from_cascade.inverse();
                boxes.push(Frustum(bevy::math::primitives::ViewFrustum::from_clip_from_world(&clip_from_world)));
                list.push(Cascade { world_from_cascade, clip_from_cascade, clip_from_world, texel_size: reach / 1024. });
            }
            cascades.cascades.insert(view, list);
            frusta.frusta.insert(view, boxes);
        }
        let sun = world
            .spawn((
                DirectionalLight { shadow_maps_enabled: true, ..default() },
                SourceSun,
                GlobalTransform::from(place),
                config,
                cascades,
                frusta,
                CascadesVisibleEntities::default(),
            ))
            .insert(ViewVisibility::default())
            .id();
        world.entity_mut(sun).get_mut::<ViewVisibility>().unwrap().set_visible();
        let mut owned = Vec::new();
        for i in 0..600 {
            let spread = [12, 120, 700][random(3) as usize];
            let at = Vec3::new(random(spread) as f32 - spread as f32 / 2., random(12) as f32 - 2., random(spread) as f32 - spread as f32 / 2.);
            let transform = Transform::from_translation(at)
                .with_rotation(turn(&mut random))
                .with_scale(Vec3::new(1. + random(3) as f32, 1., 0.5));
            let aabb = Aabb {
                center: Vec3A::new(random(10) as f32 / 10., 0.5, 0.),
                half_extents: Vec3A::new(0.1 + random(40) as f32 / 10., 0.1 + random(20) as f32 / 10., random(30) as f32 / 10.),
            };
            let global = GlobalTransform::from(transform);
            let shown = if random(8) == 0 { InheritedVisibility::HIDDEN } else { InheritedVisibility::VISIBLE };
            let mut entity = world.spawn((Mesh3d(Handle::default()), global, shown, ViewVisibility::default()));
            if random(12) != 0 {
                entity.insert(aabb);
            }
            if random(5) == 0 {
                let from = random(30) as f32;
                entity.insert(VisibilityRange { start_margin: from..from, end_margin: from + 60.0..from + 70., use_aabb: random(2) == 0 });
            }
            match random(20) {
                0 => _ = entity.insert(NotShadowCaster),
                1 => _ = entity.insert(NoFrustumCulling),
                2 => _ = entity.insert(NoCpuCulling),
                3 => _ = entity.insert(RenderLayers::layer(5)),
                4 => _ = entity.insert(WarmSpecimen),
                _ => {}
            }
            if i % 4 == 0 {
                match random(4) {
                    0 => _ = entity.insert(FocusCaster),
                    1 => _ = entity.insert(ComponentCaster),
                    2 => _ = entity.insert(ExteriorCaster),
                    _ => {}
                }
                owned.push(entity.id());
            } else if i % 4 == 1 {
                let part = entity.id();
                let mut twin = world.spawn((TwinOf, Mesh3d(Handle::default()), global, shown, ViewVisibility::default(), crate::car_batch::shadow_layer()));
                if random(5) != 0 {
                    twin.insert(aabb);
                }
                let twin = twin.id();
                world.entity_mut(part).insert(ShadowTwin { entity: twin, mesh: Handle::default() });
            }
        }
        let cockpit = [None, Some(views[0])][random(2) as usize];
        world.resource_mut::<CarCasters>().set_for_test(owned, random(5) != 0, cockpit);
        Scene { app, sun, views }
    }

    /// Everything the pass leaves behind; the lists and rosters as sets.
    #[allow(clippy::type_complexity)]
    fn result(scene: &mut Scene) -> (Vec<Vec<BTreeSet<Entity>>>, BTreeSet<Entity>, [BTreeSet<Entity>; 2], Option<Entity>) {
        let world = scene.app.world_mut();
        let seen = world.query::<(Entity, &ViewVisibility)>().iter(world).filter(|(_, v)| v.get()).map(|(e, _)| e).collect();
        let lists = world.get::<CascadesVisibleEntities>(scene.sun).unwrap();
        let sets = scene.views.map(|v| lists.entities[&v].iter().map(|l| {
            let set: BTreeSet<_> = l.entities.iter().copied().collect();
            assert_eq!(set.len(), l.entities.len(), "a caster twice");
            set
        }).collect());
        let car = world.resource::<CarCasters>();
        let set = |v: &Vec<Entity>| v.iter().copied().collect();
        (sets.to_vec(), seen, [set(&car.envelope), set(&car.exterior)], car.envelope_light)
    }

    /// 60 scenes, each for five frames with changes in between: the pass leaves what Bevy's check, the
    /// twin swap, the cull and the car layer leave, and its lists are sorted.
    #[test]
    fn one_pass_equals_the_four_systems() {
        let (mut casters, mut twins, mut shells) = (0, 0, 0);
        for seed in 0..60 {
            let (mut new, mut old) = (scene(seed, true), scene(seed, false));
            for frame in 0..5 {
                new.app.update();
                old.app.update();
                let (a, b) = (result(&mut new), result(&mut old));
                assert_eq!(a, b, "scene {seed} frame {frame}");
                shells += usize::from(a.3.is_some());
                let world = new.app.world();
                for list in new.views.iter().flat_map(|v| &world.get::<CascadesVisibleEntities>(new.sun).unwrap().entities[v]) {
                    assert!(list.entities.is_sorted());
                    casters += list.entities.len();
                    twins += list.entities.iter().filter(|e| world.get::<TwinOf>(**e).is_some()).count();
                }
                if frame != 0 {
                    change(&mut new.app, seed * 10 + frame);
                    change(&mut old.app, seed * 10 + frame);
                }
            }
        }
        assert!(casters > 10_000 && twins > 1_000 && shells > 10, "{casters} {twins} {shells}");
    }

    /// The same change to both worlds: every fifth object or so moves, gets
    /// another box or range, a shear, or is hidden or shown.
    fn change(app: &mut App, seed: u32) {
        let mut state = seed.wrapping_mul(2654435761).wrapping_add(5);
        let mut random = move |n: u32| {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            (state >> 8) % n
        };
        let world = app.world_mut();
        let mut all: Vec<Entity> = world.query_filtered::<Entity, With<Mesh3d>>().iter(world).collect();
        all.sort();
        for id in all {
            let at = Vec3::new(random(120) as f32 - 60., random(9) as f32, random(120) as f32 - 60.);
            let mut entity = world.entity_mut(id);
            match random(30) {
                0 | 1 => *entity.get_mut::<GlobalTransform>().unwrap() = Transform::from_translation(at).into(),
                2 => _ = entity.insert(Aabb { center: Vec3A::ZERO, half_extents: Vec3A::splat(random(90) as f32 / 10.) }),
                3 => {
                    let shear = Mat3A::from_cols(Vec3A::X, Vec3A::new(2., 1., 0.), Vec3A::new(0., 3., 1.));
                    *entity.get_mut::<GlobalTransform>().unwrap() = Affine3A { matrix3: shear, translation: at.into() }.into();
                }
                4 => _ = entity.insert(InheritedVisibility::HIDDEN),
                5 => _ = entity.insert(InheritedVisibility::VISIBLE),
                6 => _ = entity.insert(VisibilityRange { start_margin: 0.0..0., end_margin: 40.0..40., use_aabb: random(2) == 0 }),
                _ => {}
            }
        }
    }

    /// In the app's own schedule the pass takes the place of Bevy's system.
    #[test]
    fn bevys_check_leaves_the_schedule() {
        let mut app = App::new();
        app.add_systems(PostUpdate, check_dir_light_mesh_visibility.in_set(SimulationLightSystems::CheckLightVisibility));
        install(&mut app);
        let again = app.remove_systems_in_set(PostUpdate, check_dir_light_mesh_visibility, ScheduleCleanupPolicy::RemoveSystemsOnly);
        assert!(!matches!(again, Ok(n) if n > 0), "{again:?}");
        assert!(app.world().contains_resource::<Setup>());
    }
}
