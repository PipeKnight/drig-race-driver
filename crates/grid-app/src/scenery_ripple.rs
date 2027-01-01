//! Wind-driven model-space deformation for weighted scenery, distinct from
//! simulated route cloth. See docs/STATIC_OBJECT_MATERIALS.md, Scenery ripple motion.

use crate::{Driving, mesh_stream, replay::Replay, route_cloth_motion::wind::Field, wind_history::{self, Motion}};
use bevy::{
    camera::{
        primitives::Aabb,
        visibility::{NoAutoAabb, VisibilitySystems},
    },
    ecs::system::EntityCommands,
    mesh::{MeshVertexAttribute, VertexAttributeValues},
    prelude::*,
    render::render_resource::VertexFormat,
};
use grid_formats::pssg;
use std::{collections::BTreeSet, sync::Arc};

pub(crate) fn materials<'a>(tree: &pssg::Tree<'a>) -> grid_formats::Result<BTreeSet<&'a [u8]>> {
    let mut ids = BTreeSet::new();
    for i in 0..tree.nodes.len() {
        if tree.name(i) != b"SHADERINSTANCE" {
            continue;
        }
        let group = tree.string(i, b"shaderGroup")?;
        let family = group
            .strip_suffix(b"_instanced.fx")
            .or_else(|| group.strip_suffix(b".fx"));
        if matches!(
            family,
            Some(
                b"#object_animated_ripple"
                    | b"#object_emissive_ripple"
                    | b"#object_ripple_no_specular"
            )
        ) {
            ids.insert(tree.string(i, b"id")?);
        }
    }
    Ok(ids)
}

// Load-time channel only. Red is a motion weight, not a tint for the material.
const WEIGHT: MeshVertexAttribute =
    MeshVertexAttribute::new("SceneryRippleWeight", 0x5250_4c57, VertexFormat::Float32);

pub(crate) fn prepare(mesh: &mut Mesh, argb: &[[u8; 4]], indices: &[u16]) {
    if argb.len() == mesh.count_vertices()
        && indices
            .iter()
            .any(|&i| argb.get(i as usize).is_some_and(|c| c[1] != 0))
    {
        let weights: Vec<f32> = argb.iter().map(|c| f32::from(c[1]) / 255.).collect();
        mesh.insert_attribute(WEIGHT, weights);
    }
}

struct Vertex {
    y: f32,
    z: f32,
    weight: f32,
    wave: Vec2,
}

pub(crate) struct Source(Arc<[Vertex]>);

impl Source {
    pub(crate) fn take(mesh: &mut Mesh) -> Option<Self> {
        let VertexAttributeValues::Float32(weights) = mesh.remove_attribute(WEIGHT)? else {
            return None;
        };
        let VertexAttributeValues::Float32x3(points) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)?
        else {
            return None;
        };
        // The spatial scale is constant. Split the sine of the sum so only
        // the placement, not each vertex, needs trigonometry per frame.
        let vertices = points
            .iter()
            .zip(weights)
            .map(|(&[x, y, z], weight)| {
                let (sin, cos) = (x * 0.8).sin_cos();
                Vertex {
                    y,
                    z,
                    weight,
                    wave: Vec2::new(sin, cos) * weight,
                }
            })
            .collect();
        Some(Self(vertices))
    }

    pub(crate) fn attach(&self, entity: &mut EntityCommands<'_>, model: Mat4, mut bounds: Aabb) {
        let axis = model.z_axis.truncate();
        let phase = model.w_axis.x * model.w_axis.z;
        let limit = 0.2 + 0.8 * axis.length();
        if !phase.is_finite() || !limit.is_finite() {
            return;
        }
        bounds.half_extents.y += limit;
        bounds.half_extents.z += limit;
        entity.insert((
            Surface {
                vertices: self.0.clone(),
                axis,
                phase: phase.rem_euclid(std::f32::consts::TAU),
                centre: bounds.center.into(),
                drawn: 0,
            },
            bounds,
            NoAutoAabb,
        ));
    }
}

#[derive(Component)]
pub(crate) struct Surface {
    vertices: Arc<[Vertex]>,
    axis: Vec3,
    phase: f32,
    centre: Vec3,
    /// The [`Shape`] revision its mesh holds.
    drawn: u64,
}

/// The shape every surface has now, published by [`animate`] and written into
/// the meshes by [`draw`].
#[derive(Resource, Default)]
struct Shape {
    /// `None`: the rest pose.
    controls: Option<Controls>,
    revision: u64,
}

#[derive(Clone, Copy, Default)]
struct Controls {
    phase: f32,
    strength: f32,
    direction: Vec3,
}

impl Controls {
    fn between(&self, next: &Self, u: f32) -> Self {
        // The oscillator always advances even when the wind reverses.
        let period = std::f32::consts::TAU;
        Self {
            phase: (self.phase + (next.phase - self.phase).rem_euclid(period) * u)
                .rem_euclid(period),
            strength: self.strength + (next.strength - self.strength) * u,
            direction: self.direction.lerp(next.direction, u),
        }
    }

    fn advance(&mut self, velocity: Vec3, dt: f32) {
        let speed = velocity.length();
        self.direction = if speed >= 0.0001 {
            velocity / speed
        } else {
            Vec3::ZERO
        };
        // Speed maps to the same interpolation fraction for all three controls.
        let target = ((speed - 1.) / 6.).clamp(0., 1.);
        let step = dt.abs().max(0.001);
        self.strength += (target - self.strength) * 0.01_f32.powf(1. / (60. * step));
        self.phase =
            (self.phase + step * (4. + 8. * self.strength)).rem_euclid(std::f32::consts::TAU);
    }
}

impl Surface {
    fn deform(&self, mesh: &mut Mesh, controls: Option<&Controls>) {
        let Some(VertexAttributeValues::Float32x3(points)) =
            mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION)
        else {
            return;
        };
        let (wave, drift) = controls.map_or((Vec2::ZERO, 0.), |c| {
            let (sin, cos) = (self.phase + c.phase).sin_cos();
            (
                Vec2::new(cos, sin) * (0.1 + 0.1 * c.strength),
                self.axis.dot(c.direction) * 0.8 * c.strength,
            )
        });
        for (point, rest) in points.iter_mut().zip(self.vertices.iter()) {
            let d = rest.wave.dot(wave) + rest.weight * drift;
            point[1] = rest.y + d.abs();
            point[2] = rest.z + d;
        }
    }
}

#[derive(Resource)]
struct Breeze {
    field: Arc<Field>,
    fixed_delta: Option<f64>,
    segment: u64,
    elapsed: f64,
    first: bool,
    controls: Controls,
    history: wind_history::History<Controls>,
    playback: Option<f64>,
}

pub(crate) fn activate(world: &mut World, field: &Arc<Field>, fixed_delta: Option<f64>) {
    let placements = world.query::<&Surface>().iter(world).count();
    if placements == 0 {
        return;
    }
    println!("scenery_ripple event=activate placements={placements} fixed_delta={fixed_delta:?}");
    world.init_resource::<Shape>();
    world.insert_resource(Breeze {
        field: field.clone(),
        fixed_delta,
        segment: world.get_resource::<Driving>().map_or(0, |d| d.segment),
        elapsed: 0.,
        first: true,
        controls: Controls::default(),
        history: default(),
        playback: None,
    });
}

pub(crate) fn install(app: &mut App) {
    app.add_systems(
        PostUpdate,
        (
            animate
                .after(crate::replay::present)
                .before(bevy::transform::TransformSystems::Propagate)
                .run_if(resource_exists::<Breeze>),
            // Every camera and light has marked what it draws by then.
            draw.after(animate)
                .after(VisibilitySystems::MarkNewlyHiddenEntitiesInvisible)
                .run_if(resource_exists::<Shape>),
        ),
    );
}

fn animate(
    time: Res<Time>,
    driving: Option<Res<Driving>>,
    replay: Option<Res<Replay>>,
    mut breeze: ResMut<Breeze>,
    mut shape: ResMut<Shape>,
) {
    let segment = driving.as_ref().map_or(0, |d| d.segment);
    let saved = replay.as_ref().is_some_and(|r| r.is_saved());
    let motion = breeze.history.motion(wind_history::playing(replay.as_deref()), saved);
    let controls = if segment != breeze.segment {
        breeze.segment = segment;
        breeze.elapsed = 0.;
        breeze.controls = Controls::default();
        breeze.history.clear();
        breeze.playback = None;
        None
    } else if let Some(Motion::Show(tick)) = motion {
        if breeze.playback.replace(tick) == Some(tick) {
            return;
        }
        breeze.history.at(tick).map(|(a, b, u)| a.between(b, u))
    } else {
        let restore = breeze.playback.take().is_some();
        let (dt, held) = match motion {
            Some(Motion::Step { dt, .. }) => (dt, false),
            Some(_) => (0., true),
            None => (
                breeze.fixed_delta.unwrap_or_else(|| time.delta_secs_f64()),
                driving.as_ref().is_some_and(|d| d.paused || d.failure.is_some()),
            ),
        };
        if std::mem::take(&mut breeze.first)
            || held
            || !dt.is_finite()
            || dt <= 0.
        {
            if !restore {
                return;
            }
            (breeze.elapsed > 0.).then_some(breeze.controls)
        } else {
            // Like route cloth, sample the field at the previous completed time.
            // Scenery can run even in worlds without a cloth solver.
            let velocity = breeze.field.sample(Vec3::ZERO, breeze.elapsed);
            breeze.controls.advance(velocity, dt as f32);
            if breeze.elapsed == 0. {
                println!(
                    "scenery_ripple event=start segment={segment} delta={dt:.6} velocity={velocity:?}"
                );
            }
            breeze.elapsed += dt;
            let controls = breeze.controls;
            if let Some(d) = driving
                && replay.is_some()
            {
                let tick = if let Some(Motion::Step { tick, .. }) = motion { tick } else { wind_history::live(&d) };
                breeze.history.record(tick, || (controls, 0));
            }
            Some(controls)
        }
    };
    shape.controls = controls;
    shape.revision += 1;
}

/// Writes the current [`Shape`] into the surfaces some view or light draws
/// this frame. A shape depends only on the rest pose and the controls, and the
/// bounds cover every shape, so a surface nobody draws can wait; it gets the
/// current shape in the frame it is first drawn again, also while paused.
/// `GRID_RIPPLE_SEEN=0` writes all of them.
fn draw(
    shape: Res<Shape>,
    mut surfaces: Query<(&mut Surface, &Mesh3d, &ViewVisibility)>,
    mut meshes: ResMut<Assets<Mesh>>,
    stream: Option<Res<mesh_stream::MeshStream>>,
    mut all: Local<Option<bool>>,
) {
    let all = *all.get_or_insert_with(|| crate::dev::var("GRID_RIPPLE_SEEN").is_ok_and(|v| v == "0"));
    for (mut surface, mesh, view) in &mut surfaces {
        if surface.drawn == shape.revision || !(all || view.get()) {
            continue;
        }
        surface.drawn = shape.revision;
        mesh_stream::edit_span(
            &mut meshes,
            &mesh.0,
            0..surface.vertices.len(),
            stream.as_deref(),
            surface.centre,
            |asset| surface.deform(asset, shape.controls.as_ref()),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::{asset::RenderAssetUsages, mesh::PrimitiveTopology};

    #[test]
    fn an_unseen_surface_gets_the_current_shape_when_it_is_drawn_again() {
        use bevy::camera::visibility::SetViewVisibility;

        let mut app = App::new();
        app.init_resource::<Assets<Mesh>>()
            .init_resource::<Shape>()
            .add_systems(Update, draw);
        let rest: Arc<[Vertex]> = Arc::new([Vertex { y: 1., z: 2., weight: 1., wave: Vec2::new(0.6, 0.8) }]);
        let mut spawn = |seen: bool| {
            let mesh = Mesh::new(PrimitiveTopology::PointList, RenderAssetUsages::default())
                .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0., 1., 2.]]);
            let mesh = app.world_mut().resource_mut::<Assets<Mesh>>().add(mesh);
            let view = if seen { ViewVisibility::VISIBLE } else { ViewVisibility::HIDDEN };
            let surface = Surface { vertices: rest.clone(), axis: Vec3::Z, phase: 0.3, centre: Vec3::ZERO, drawn: 0 };
            (app.world_mut().spawn((surface, Mesh3d(mesh.clone()), view)).id(), mesh)
        };
        let (_, near) = spawn(true);
        let (far_entity, far) = spawn(false);
        let point = |app: &App, mesh: &Handle<Mesh>| {
            let mesh = app.world().resource::<Assets<Mesh>>().get(mesh).unwrap();
            mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap().as_float3().unwrap()[0]
        };
        for step in 1..=3u8 {
            let mut shape = app.world_mut().resource_mut::<Shape>();
            shape.controls = Some(Controls { phase: f32::from(step), strength: 0.5, direction: Vec3::Z });
            shape.revision += 1;
            app.update();
        }
        assert_ne!(point(&app, &near), [0., 1., 2.]);
        assert_eq!(point(&app, &far), [0., 1., 2.]);
        // It comes into view while the shape stands still, as in a pause.
        app.world_mut().get_mut::<ViewVisibility>(far_entity).unwrap().set_visible();
        app.update();
        assert_eq!(point(&app, &far), point(&app, &near));
    }

    #[test]
    fn playback_crosses_a_phase_wrap_in_the_forward_direction() {
        let a = Controls {
            phase: std::f32::consts::TAU - 0.1,
            direction: Vec3::Z,
            strength: 0.5,
        };
        let b = Controls {
            phase: 0.3,
            direction: Vec3::NEG_Z,
            strength: 1.,
        };
        let c = a.between(&b, 0.5);
        assert!((c.phase - 0.1).abs() < 1e-5);
        assert_eq!(c.direction, Vec3::ZERO);
        assert_eq!(c.strength, 0.75);
    }

    #[test]
    fn wind_response_uses_speed_limits_and_reverses_direction_without_winding_back() {
        let mut controls = Controls::default();
        controls.advance(Vec3::ZERO, 1. / 60.);
        assert_eq!(controls.direction, Vec3::ZERO);
        assert_eq!(controls.strength, 0.);
        controls.advance(Vec3::Z * 40., 1. / 60.);
        assert!((controls.strength - 0.01).abs() < 1e-6);
        let phase = controls.phase;
        controls.advance(Vec3::NEG_Z * 4., 1. / 30.);
        assert_eq!(controls.direction, Vec3::NEG_Z);
        assert!((controls.strength - 0.059).abs() < 1e-6);
        assert!(controls.phase > phase);
        for _ in 0..180 {
            controls.advance(Vec3::X * 7., 1. / 30.);
        }
        assert!((0. ..std::f32::consts::TAU).contains(&controls.phase));
    }

    #[test]
    fn pinned_vertices_stay_fixed_and_weighted_vertices_do_not_accumulate_displacement() {
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        );
        let rest = vec![[0., 1., 2.], [0., 3., 4.], [1., 2., 3.]];
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, rest.clone());
        let colors = [[255, 0, 255, 255], [0, 255, 0, 0], [255, 51, 0, 0]];
        prepare(&mut mesh, &colors, &[0]);
        assert!(Source::take(&mut mesh).is_none());
        prepare(&mut mesh, &colors, &[0, 1, 2]);
        let surface = Surface {
            vertices: Source::take(&mut mesh).unwrap().0,
            phase: 0.,
            axis: Vec3::Z * 1.5,
            centre: Vec3::ZERO,
            drawn: 0,
        };
        assert!(!mesh.contains_attribute(WEIGHT));
        let controls = Controls {
            phase: std::f32::consts::FRAC_PI_2,
            strength: 1.,
            direction: Vec3::NEG_Z,
        };
        for _ in 0..3 {
            surface.deform(&mut mesh, Some(&controls));
            let points = mesh
                .attribute(Mesh::ATTRIBUTE_POSITION)
                .unwrap()
                .as_float3()
                .unwrap();
            assert_eq!(points[0], rest[0]);
            assert_eq!(points[1], [0., 4., 3.]);
            assert!((points[2][2] - 2.7878683).abs() < 1e-5);
        }
        surface.deform(&mut mesh, None);
        assert_eq!(
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
                .unwrap()
                .as_float3()
                .unwrap(),
            rest
        );
    }
}
