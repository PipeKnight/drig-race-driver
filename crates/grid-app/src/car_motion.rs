//! Motion vectors of a car's turning wheels, for the race's motion blur
//! (docs/WHEEL_BLUR.md).
//!
//! The blur draws a point along the straight way from its last place to the
//! present one. Like the original, every wheel part brings its own last
//! matrix, the spin included. The original's picture then depends on the frame
//! rate: at some hundred frames per second the wheel turns little between two
//! frames, the way runs along the rotation, the spokes blur and the rim's ring
//! and the hub stay sharp. At 60 a wheel turns by about 110 degrees at 150
//! km/h, and the way cuts across the ring and smears the whole wheel.
//!
//! The look must not depend on the frame rate (F320). So the last matrix keeps
//! the wheel's place and turns it back by its real step, at most [`MOST`].
//! The blur's length has its own bound, so a smaller turn does not weaken it
//! at the ring.
//!
//! The renderer keeps each mesh's matrix in a buffer of its own and copies it
//! to the last frame's buffer before it writes the new one ([`collect_meshes_for_gpu_building`]);
//! `PreviousGlobalTransform` is not read on that path. [`limit`] runs just
//! before the copy. Without a view that draws motion vectors (the phone)
//! nothing is collected.
//!
//! Views with temporal reconstruction (TAA, DLAA, MetalFX Temporal) read the
//! same vectors to find a point's history. The original has none; they keep
//! Bevy's vectors.
use crate::{MovingPart, OpponentPart};
use bevy::{
    camera::primitives::Aabb,
    core_pipeline::prepass::MotionVectorPrepass,
    math::{Affine3, Affine3A, Affine3Ext, Mat3A, Vec3A},
    pbr::{MeshInputUniform, MeshUniform, RenderMeshInstances, collect_meshes_for_gpu_building},
    prelude::*,
    render::{
        Extract, ExtractSchedule, Render, RenderApp, RenderSystems,
        batching::gpu_preprocessing::BatchedInstanceBuffers,
        camera::TemporalJitter,
        sync_world::MainEntity,
    },
};

/// The most a wheel turns in one frame for the blur, in degrees (AUTHORED).
/// The straight way of a turn leaves the rotation by half its angle: at 20
/// degrees the longest blur (13 pixels, 5.8 to each side) crosses the ring by
/// one pixel.
const MOST: f32 = 20.;

/// This frame's drawn wheel parts: matrix and hub (in the part's own space).
#[derive(Resource)]
struct Wheels {
    most: f32,
    parts: Vec<(MainEntity, Affine3A, Vec3A)>,
    reported: bool,
}

impl Wheels {
    fn new(most: f32) -> Self {
        Self { most, parts: Vec::new(), reported: false }
    }
}

pub fn install(app: &mut App) {
    // Comparisons: `spin` keeps the whole turn, a number sets the degrees.
    let choice = crate::dev::var("GRID_WHEEL_BLUR").ok();
    let most = match choice.as_deref() {
        Some("spin") => None,
        Some(degrees) => Some(degrees.parse().ok().filter(|d| (0. ..=180.).contains(d)).unwrap_or(MOST)),
        None => Some(MOST),
    };
    let render = app.get_sub_app_mut(RenderApp);
    println!("car_motion version=3 wheel_turn_deg={most:?} renderer={}", render.is_some());
    if let (Some(degrees), Some(render)) = (most, render) {
        render
            .insert_resource(Wheels::new(degrees.to_radians()))
            .add_systems(ExtractSchedule, extract)
            .add_systems(
                Render,
                limit.in_set(RenderSystems::PrepareMeshes).before(collect_meshes_for_gpu_building),
            );
    }
}

type Parts<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        Option<&'static MovingPart>,
        Option<&'static OpponentPart>,
        &'static GlobalTransform,
        &'static Aabb,
        &'static ViewVisibility,
    ),
    Or<(With<MovingPart>, With<OpponentPart>)>,
>;

type Temporal<'w, 's> = Query<'w, 's, (), (With<Camera3d>, With<TemporalJitter>)>;

fn extract(
    mut wheels: ResMut<Wheels>,
    parts: Extract<Parts>,
    vectors: Extract<Query<(), With<MotionVectorPrepass>>>,
    temporal: Extract<Temporal>,
) {
    wheels.parts.clear();
    if vectors.is_empty() || !temporal.is_empty() {
        return;
    }
    for (entity, player, opponent, now, bounds, seen) in &parts {
        let wheel = player.is_some_and(|p| p.wheel.is_some()) || opponent.is_some_and(|p| p.wheel.is_some());
        if wheel && seen.get() {
            wheels.parts.push((entity.into(), now.affine(), bounds.center));
        }
    }
}

/// Until Bevy collects the frame's meshes, the buffer holds last frame's
/// matrices. A wheel that moved is always collected, so its entry is written
/// anew right after this.
fn limit(
    mut wheels: ResMut<Wheels>,
    instances: Res<RenderMeshInstances>,
    buffers: Option<Res<BatchedInstanceBuffers<MeshUniform, MeshInputUniform>>>,
) {
    let (Some(buffers), RenderMeshInstances::GpuBuilding(_)) = (buffers, &*instances) else {
        return;
    };
    let inputs = &buffers.current_input_buffer;
    let mut limited = 0;
    for &(entity, now, hub) in &wheels.parts {
        let Some(data) = instances.render_mesh_queue_data(entity) else {
            continue;
        };
        let index = data.current_uniform_index.0;
        let mut input = inputs.get_unchecked(index);
        let last = Affine3A::from(Affine3::from_transpose(input.world_from_local));
        if let Some(turned) = turned_back(last, now, hub, wheels.most) {
            input.world_from_local = Affine3::from(turned).to_transpose();
            inputs.set(index, input);
            limited += 1;
        }
    }
    if limited > 0 && !wheels.reported {
        println!("car_motion first_limited={limited} wheel_parts={}", wheels.parts.len());
        wheels.reported = true;
    }
}

/// `last` with its turn against `now` bounded to `most` radians. The point
/// `hub` (in the part's own space, on the axle) keeps its last place. None
/// when the turn is smaller, or for a matrix that is no rotation.
fn turned_back(last: Affine3A, now: Affine3A, hub: Vec3A, most: f32) -> Option<Affine3A> {
    let back = last.matrix3 * now.matrix3.inverse();
    let size = back.determinant();
    if !size.is_finite() || (size - 1.).abs() >= 1e-2 {
        return None;
    }
    let (axis, angle) = Quat::from_mat3a(&back).normalize().to_axis_angle();
    // The shorter way round.
    let (axis, angle) = if angle > std::f32::consts::PI { (-axis, std::f32::consts::TAU - angle) } else { (axis, angle) };
    if angle <= most {
        return None;
    }
    let matrix3 = Mat3A::from_quat(Quat::from_axis_angle(axis, most)) * now.matrix3;
    Some(Affine3A { matrix3, translation: last.transform_point3a(hub) - matrix3 * hub })
}

#[cfg(test)]
mod tests {
    use super::*;

    const HUB: Vec3A = Vec3A::new(0.82, 0.31, 1.3);

    /// A wheel mesh whose origin lies away from its axle, on a car that drives
    /// and turns, `spin` radians into its turn.
    fn placed(x: f32, yaw: f32, spin: f32) -> Affine3A {
        let hub = Vec3::from(HUB);
        Affine3A::from_rotation_translation(Quat::from_rotation_y(yaw), vec3(x, 0., 0.))
            * Affine3A::from_translation(hub)
            * Affine3A::from_rotation_x(spin)
            * Affine3A::from_translation(-hub)
    }

    #[test]
    fn a_fast_wheel_blurs_along_its_rotation_at_any_frame_rate() {
        let most = MOST.to_radians();
        let ring = HUB + Vec3A::new(0.1, 0.25, 0.);
        // 114 rad/s at 30, 60 and 120 frames per second.
        for step in [3.8, 1.9, 0.95_f32] {
            let (before, now) = (placed(0., 0., 0.4), placed(0.7, 0.01, 0.4 + step));
            let last = turned_back(before, now, HUB, most).expect("a turn over the bound");
            // The hub keeps its true motion.
            assert!((last.transform_point3a(HUB) - before.transform_point3a(HUB)).length() < 1e-4);
            // Against the hub, the ring moves by the bounded turn, along the ring.
            let arm = now.transform_point3a(ring) - now.transform_point3a(HUB);
            let old = last.transform_point3a(ring) - last.transform_point3a(HUB);
            let across = Vec3A::X * arm.dot(Vec3A::X);
            let (arm, old) = (arm - across, old - across);
            let way = old - arm;
            assert!((way.length() - 0.25 * 2. * (most / 2.).sin()).abs() < 5e-3, "{}", way.length());
            assert!(way.normalize().dot(arm.normalize()).abs() < 0.2, "{way}");
        }
    }

    #[test]
    fn a_slow_wheel_keeps_its_own_last_matrix() {
        let most = MOST.to_radians();
        assert!(turned_back(placed(0., 0., 0.), placed(0.1, 0., 0.3), HUB, most).is_none());
        assert!(turned_back(placed(0., 0., 0.), placed(0., 0., 0.), HUB, most).is_none());
        // Nearly a whole turn is a small one the other way.
        assert!(turned_back(placed(0., 0., 0.), placed(0., 0., 6.2), HUB, most).is_none());
        assert!(turned_back(Affine3A::ZERO, placed(0., 0., 0.), HUB, most).is_none());
    }

    /// The step against Bevy's own tables: what the buffer holds when Bevy
    /// copies it to the last frame's.
    #[test]
    fn the_renderers_last_matrix_of_a_wheel_is_bounded() {
        use bevy::pbr::{RenderMeshInstanceGpu, RenderMeshInstancesGpu};
        let (before, now) = (placed(0., 0., 0.4), placed(0.7, 0.01, 2.3));
        let most = MOST.to_radians();
        for wheel in [true, false] {
            let mut world = World::new();
            let part: MainEntity = world.spawn_empty().id().into();
            let mut instances = RenderMeshInstancesGpu::default();
            // Its index in the buffer is 0.
            instances.insert(part, RenderMeshInstanceGpu {
                shared: default(),
                gpu_specific: default(),
                render_layers: None,
            });
            let mut buffers = BatchedInstanceBuffers::<MeshUniform, MeshInputUniform>::default();
            let input = MeshInputUniform {
                world_from_local: Affine3::from(before).to_transpose(),
                tag: 7,
                ..default()
            };
            assert_eq!(buffers.current_input_buffer.add(input), 0);
            let mut wheels = Wheels::new(most);
            // A part Bevy has not met yet is passed over.
            wheels.parts.push((world.spawn_empty().id().into(), now, HUB));
            if wheel {
                wheels.parts.push((part, now, HUB));
            }
            world.insert_resource(wheels);
            world.insert_resource(RenderMeshInstances::GpuBuilding(instances));
            world.insert_resource(buffers);
            let mut schedule = Schedule::default();
            schedule.add_systems(limit);
            schedule.run(&mut world);
            let held = world
                .resource::<BatchedInstanceBuffers<MeshUniform, MeshInputUniform>>()
                .current_input_buffer
                .get_unchecked(0);
            let last = Affine3A::from(Affine3::from_transpose(held.world_from_local));
            let wanted = if wheel { turned_back(before, now, HUB, most).unwrap() } else { before };
            assert!(last.abs_diff_eq(wanted, 1e-4), "{last}");
            assert_eq!(held.tag, 7, "only the matrix changes");
        }
    }

    #[test]
    fn drawn_wheels_of_every_car_are_collected() {
        use bevy::{ecs::schedule::Schedule, render::MainWorld};
        let mut main = MainWorld::default();
        let bounds = Aabb { center: HUB, half_extents: Vec3A::splat(0.3) };
        let mut spawn = |player: bool, wheel: Option<usize>, seen: bool| {
            let seen = if seen { ViewVisibility::VISIBLE } else { ViewVisibility::HIDDEN };
            let mut part = main.spawn((GlobalTransform::default(), bounds, seen));
            let rest = Mat4::IDENTITY;
            if player {
                part.insert(MovingPart { rest, wheel, lost_with_wheel: true });
            } else {
                part.insert(OpponentPart { car: 3, rest, wheel, lost_with_wheel: true });
            }
            MainEntity::from(part.id())
        };
        let wanted = [spawn(true, Some(2), true), spawn(false, Some(0), true)];
        spawn(true, None, true);
        spawn(false, Some(1), false);
        let mut render = World::new();
        render.insert_resource(main);
        render.insert_resource(Wheels::new(MOST.to_radians()));
        let mut schedule = Schedule::default();
        schedule.add_systems(extract);
        // No view draws motion vectors (the phone): no work.
        schedule.run(&mut render);
        assert!(render.resource::<Wheels>().parts.is_empty());
        render.resource_mut::<MainWorld>().spawn(MotionVectorPrepass);
        schedule.run(&mut render);
        let mut found: Vec<_> = render.resource::<Wheels>().parts.iter().map(|p| p.0).collect();
        found.sort();
        let mut wanted = wanted.to_vec();
        wanted.sort();
        assert_eq!(found, wanted);
        // With temporal reconstruction the vectors stay Bevy's.
        render.resource_mut::<MainWorld>().spawn((Camera3d::default(), TemporalJitter::default()));
        schedule.run(&mut render);
        assert!(render.resource::<Wheels>().parts.is_empty());
    }
}
