//! Motion inputs from the route cache join and the two bound render spans.

use super::{State, field};
use crate::route_cloth_motion::{Link, Reach, Shape};
use bevy::{camera::primitives::Aabb, mesh::VertexAttributeValues, prelude::*};
use grid_formats::{binxml, entities, pssg, scene};
use std::collections::{BTreeMap, BTreeSet};

type Checked<T> = Result<T, &'static str>;

const MAX_ACTORS: usize = 1_024;
const MAX_ROUTE_PARTICLES: usize = 32_768;
const MAX_PARTICLES: usize = 256;
const MAX_LINKS: usize = 1_024;
const MAX_QUADS: usize = 256;

pub(super) struct Rest<'a> {
    pub(super) points: Vec<Vec3>,
    pub(super) pins: Vec<(usize, &'a str)>,
    restrict: Vec<bool>,
    mass: f32,
    stiffness: f32,
    damping: f32,
    air: f32,
    extension: f32,
    iterations: usize,
    reach: Reach,
}

impl<'a> Rest<'a> {
    pub(super) fn read(
        template: &binxml::Element<'a>,
        elements: &[binxml::Element<'a>],
        links: &[binxml::Element<'a>],
        endpoints: &[[usize; 2]],
        draw_particles: usize,
        quads: usize,
    ) -> Checked<Self> {
        let sections = elements
            .get(template.children.clone())
            .ok_or("invalid cloth sections")?;
        let section = |name| {
            let row = sections.iter().find(|row| row.name == name)?;
            elements.get(row.children.clone())
        };
        let names = section("CLOTHVERTEXNAMES").ok_or("missing named pin list")?;
        let vertices = section("CLOTHVERTICES").ok_or("missing rest vertices")?;
        if vertices.len() != draw_particles
            || vertices.len() > MAX_PARTICLES
            || links.len() > MAX_LINKS
            || quads > MAX_QUADS
            || endpoints.iter().flatten().any(|&i| i >= vertices.len())
        {
            return Err("rest topology outside motion limits");
        }
        let number = |row, key| {
            let value: f32 = field(row, key)
                .map_err(|_| "missing cloth scalar")?
                .parse()
                .map_err(|_| "invalid cloth scalar")?;
            value
                .is_finite()
                .then_some(value)
                .ok_or("nonfinite cloth scalar")
        };
        let points = vertices
            .iter()
            .map(|row| {
                Ok(Vec3::new(
                    number(row, "x")?,
                    number(row, "y")?,
                    number(row, "z")?,
                ))
            })
            .collect::<Checked<Vec<_>>>()?;
        let mut slots = BTreeSet::new();
        let mut names_seen = BTreeSet::new();
        let mut pins = Vec::new();
        for row in names {
            let index: usize = field(row, "index")
                .map_err(|_| "missing pin index")?
                .parse()
                .map_err(|_| "invalid pin index")?;
            let name = field(row, "name").map_err(|_| "missing pin name")?;
            if index >= points.len() || !slots.insert(index) || !names_seen.insert(name) {
                return Err("invalid or duplicate pin");
            }
            pins.push((index, name));
        }
        let restrict = links
            .iter()
            .map(|link| match field(link, "inverseDynamics") {
                Ok("true" | "1") => Ok(true),
                Ok("false" | "0") => Ok(false),
                _ => Err("invalid inverse dynamics link"),
            })
            .collect::<Checked<Vec<_>>>()?;
        let iterations = match field(template, "inverseDynamicIterations") {
            Ok(value) => value.parse().map_err(|_| "invalid extension pass count")?,
            Err(_) => 1,
        };
        let value = |key| {
            let v = number(template, key)?;
            (v >= 0.).then_some(v).ok_or("negative cloth scalar")
        };
        let mass = value("vertexMass")?;
        if mass == 0. || iterations > 32 {
            return Err("mass or extension pass count outside motion limits");
        }
        let bounds = points
            .iter()
            .fold(Bounds::point(Vec3::ZERO), |bounds, &point| {
                bounds.union(Bounds::point(point))
            });
        let scaled_radius = (bounds.max - bounds.min).length() * 0.5 * 1.499_250_4;
        let air_scale = if scaled_radius > 1. {
            1. + 3. * (scaled_radius - 1.)
        } else {
            scaled_radius
        };
        let freeze = value("distToFreeze")?;
        let render = if field(template, "renderDist").is_ok() {
            value("renderDist")?
        } else {
            freeze
        };
        let freeze = freeze.min(render) * scaled_radius.max(1.);
        let wind = value("distToStopWind")?;
        let air = value("airRes")? * air_scale;
        if [air, freeze * freeze, wind * wind]
            .iter()
            .any(|x| !x.is_finite())
        {
            return Err("scaled cloth coefficient overflow");
        }
        Ok(Self {
            points,
            pins,
            restrict,
            mass,
            stiffness: value("stiffness")?,
            damping: value("globalDamping")?,
            air,
            extension: value("allowedExtension")?,
            iterations,
            reach: Reach {
                freeze_squared: freeze * freeze,
                wind_squared: wind * wind,
                scenery_cone: true,
            },
        })
    }

    pub(super) fn placed_shape(
        &self,
        endpoints: &[[usize; 2]],
        quads: &[[usize; 4]],
        pins: Vec<Option<Vec3>>,
        placed: &[f32; 16],
    ) -> Checked<Shape> {
        let axes = [0, 4, 8].map(|i| Vec3::from_slice(&placed[i..i + 3]));
        let scale = Vec3::from_array(axes.map(Vec3::length));
        if !scale.is_finite() || (scale.cmple(Vec3::splat(1e-6))).any() {
            return Err("degenerate cloth placement");
        }
        let [x, y, z] = axes.map(Vec3::normalize);
        if x.dot(y).abs().max(y.dot(z).abs()).max(z.dot(x).abs()) > 1e-4 {
            return Err("sheared cloth placement");
        }
        let links = endpoints
            .iter()
            .zip(&self.restrict)
            .map(|(&[a, b], &limit_extension)| {
                let rest_length = ((self.points[a] - self.points[b]) * scale).length();
                if !rest_length.is_finite() || rest_length <= 1e-6 {
                    return Err("invalid placed link length");
                }
                Ok(Link {
                    vertices: [a, b],
                    rest_length,
                    limit_extension,
                })
            })
            .collect::<Checked<Vec<_>>>()?;
        let triangles = quads
            .iter()
            .flat_map(|&[a, b, c, d]| [[a, b, c], [a, c, d]])
            .collect();
        Ok(Shape {
            pins,
            triangles,
            links,
            mass: self.mass,
            stiffness: self.stiffness,
            damping: self.damping,
            air_resistance: self.air,
            extension: self.extension,
            extension_iterations: self.iterations,
        })
    }
}

fn link_key(name: &[u8]) -> Option<(&[u8], u32)> {
    let start = name.iter().rposition(|b| !b.is_ascii_digit())? + 1;
    let suffix = std::str::from_utf8(&name[start..]).ok()?.parse().ok()?;
    Some((&name[..start], suffix))
}

fn resolve_pins(
    rest: &Rest<'_>,
    types: &pssg::Tree<'_>,
    bodies: &BTreeMap<&[u8], usize>,
    entity: &entities::Entity<'_>,
    cloth: usize,
) -> Checked<Vec<Option<Vec3>>> {
    if rest.pins.is_empty() {
        return Err("no named pins");
    }
    let attached = types.nodes[cloth]
        .children
        .iter()
        .copied()
        .filter(|&node| types.name(node) == b"TEMPLATECLOTHATTACHINSTANCE")
        .map(|node| {
            types
                .string(node, b"name")
                .map_err(|_| "invalid attachment name")
        })
        .collect::<Checked<BTreeSet<_>>>()?;
    let mut active = BTreeMap::new();
    for body in entity.renderables.iter().filter(|body| body.infinite_mass) {
        let Some(&node) = bodies.get(body.body) else {
            continue;
        };
        for &point in &types.nodes[node].children {
            if types.name(point) != b"TEMPLATELINKPOINT" {
                continue;
            }
            let name = types
                .string(point, b"id")
                .map_err(|_| "invalid rigid link name")?;
            let name = name.split(|&byte| byte == b'!').next().unwrap_or_default();
            let Some(key) = name.strip_suffix(b"_link").and_then(link_key) else {
                continue;
            };
            let transform = types.nodes[point]
                .children
                .iter()
                .copied()
                .find(|&node| types.name(node) == b"TEMPLATETRANSFORM")
                .ok_or("missing rigid link transform")?;
            let node = &types.nodes[transform];
            let matrix =
                scene::decode_matrix(node.data.ok_or("missing rigid link matrix")?, node.offset)
                    .map_err(|_| "invalid rigid link matrix")?;
            let point = matrix[12..15].try_into().expect("three translation lanes");
            let world = Vec3::from_array(scene::transform_point(&entity.transform, point));
            if !world.is_finite() {
                return Err("nonfinite rigid link point");
            }
            active
                .entry(key)
                .and_modify(|value| *value = None)
                .or_insert(Some(world));
        }
    }
    let mut pins = vec![None; rest.points.len()];
    for &(slot, name) in &rest.pins {
        let name = name.as_bytes();
        let key = link_key(name).ok_or("unrecognised named pin")?;
        let target = active
            .get(&key)
            .copied()
            .flatten()
            .filter(|_| attached.contains(name))
            .ok_or("unresolved or ambiguous stationary attachment")?;
        pins[slot] = Some(target);
    }
    Ok(pins)
}

#[derive(Clone, Copy)]
pub(super) struct Bounds {
    min: Vec3,
    max: Vec3,
}

impl Bounds {
    fn point(point: Vec3) -> Self {
        Self {
            min: point,
            max: point,
        }
    }

    pub(super) fn of(points: impl Iterator<Item = Vec3>) -> Option<Self> {
        points.map(Self::point).reduce(Self::union)
    }

    pub(super) fn union(self, other: Self) -> Self {
        Self {
            min: self.min.min(other.min),
            max: self.max.max(other.max),
        }
    }

    fn aabb(self) -> Checked<Aabb> {
        if !(self.min + self.max).is_finite() || !(self.max - self.min).is_finite() {
            return Err("unrepresentable cloth bounds");
        }
        Ok(Aabb::from_min_max(self.min, self.max))
    }
}

#[derive(Clone, Copy)]
struct Span {
    batch: usize,
    first: usize,
}

pub(crate) struct Actor {
    pub(crate) entity: Box<[u8]>,
    pub(crate) component: Box<[u8]>,
    pub(crate) ordinal: usize,
    pub(crate) cache_slot: usize,
    pub(crate) template: Box<str>,
    pub(crate) shape: Shape,
    pub(crate) reach: Reach,
    pub(crate) startup: Box<[Vec3]>,
    bounds: Bounds,
    spans: [Option<Span>; 2],
}

struct Binding {
    handle: Handle<Mesh>,
    entity: Entity,
}

struct Batch {
    /// Opposite the solver triangle order, independent of material names.
    reversed: bool,
    static_bounds: Option<Bounds>,
    actors: Vec<usize>,
    binding: Option<Binding>,
}

#[derive(Resource, Default)]
pub(crate) struct Prepared {
    actors: Vec<Actor>,
    particles: usize,
    batches: Vec<Batch>,
    by_name: BTreeMap<String, usize>,
    normals: Vec<Vec3>,
    cached_back_normals: Vec<Vec3>,
}

pub(super) struct Placed<'a> {
    pub(super) entity: &'a entities::Entity<'a>,
    pub(super) component: usize,
    pub(super) ordinal: usize,
    pub(super) template: &'a str,
    pub(super) matrix: &'a [f32; 16],
    pub(super) state: &'a State,
}

impl Prepared {
    pub(crate) fn actors(&self) -> &[Actor] {
        &self.actors
    }

    pub(super) fn add_actor(
        &mut self,
        rest: &Rest<'_>,
        endpoints: &[[usize; 2]],
        quads: &[[usize; 4]],
        types: &pssg::Tree<'_>,
        bodies: &BTreeMap<&[u8], usize>,
        placed: Placed<'_>,
    ) -> Checked<usize> {
        if self.actors.len() >= MAX_ACTORS
            || self.particles + rest.points.len() > MAX_ROUTE_PARTICLES
        {
            return Err("route outside motion limits");
        }
        if types.integer(placed.component, b"collisionDetection").ok() != Some(0) {
            return Err("unsupported cloth collision group");
        }
        let pins = resolve_pins(rest, types, bodies, placed.entity, placed.component)?;
        let shape = rest.placed_shape(endpoints, quads, pins, placed.matrix)?;
        let startup: Box<[Vec3]> = placed
            .state
            .positions
            .iter()
            .copied()
            .map(Vec3::from_array)
            .collect();
        if startup.iter().any(|point| !point.is_finite()) {
            return Err("nonfinite cloth cache position");
        }
        let bounds = Bounds::of(startup.iter().copied()).ok_or("empty cloth cache record")?;
        bounds.aabb()?;
        let index = self.actors.len();
        self.particles += startup.len();
        self.normals
            .resize(self.normals.len().max(startup.len()), Vec3::ZERO);
        self.cached_back_normals
            .resize(self.normals.len(), Vec3::ZERO);
        self.actors.push(Actor {
            entity: placed.entity.id.into(),
            component: placed.entity.cloth[placed.ordinal].into(),
            ordinal: placed.ordinal,
            cache_slot: placed.state.slot,
            template: placed.template.into(),
            shape,
            reach: Reach { ..rest.reach },
            startup,
            bounds,
            spans: [None; 2],
        });
        Ok(index)
    }

    pub(super) fn add_batch(
        &mut self,
        name: String,
        side: usize,
        members: Vec<(usize, usize)>,
        static_bounds: Option<Bounds>,
    ) {
        let batch = self.batches.len();
        self.by_name.insert(name, batch);
        for &(actor, first) in &members {
            self.actors[actor].spans[side] = Some(Span { batch, first });
        }
        self.batches.push(Batch {
            reversed: side == 1,
            static_bounds,
            actors: members.into_iter().map(|(actor, _)| actor).collect(),
            binding: None,
        });
    }

    /// Bind the mesh instance actually spawned by scene setup.
    pub(crate) fn bind(&mut self, part_name: &str, handle: Handle<Mesh>, entity: Entity) -> bool {
        let Some(&batch) = self.by_name.get(part_name) else {
            return false;
        };
        self.batches[batch].binding = Some(Binding { handle, entity });
        true
    }

    /// Publish the solved XYZ and pre-step shading normals to both sides,
    /// or change neither. This adapter does not move the solver clock.
    pub(crate) fn publish(
        &mut self,
        actor: usize,
        points: &[Vec3],
        normals: &[Vec3],
        world: &mut World,
    ) -> Checked<()> {
        self.write(actor, Some((points, normals)), world)
    }

    /// Restore the rest draw, including the startup winding's exact normal arithmetic.
    pub(crate) fn restore(&mut self, actor: usize, world: &mut World) -> Checked<()> {
        self.write(actor, None, world)
    }

    fn write(
        &mut self,
        actor: usize,
        posed: Option<(&[Vec3], &[Vec3])>,
        world: &mut World,
    ) -> Checked<()> {
        let owner = self.actors.get(actor).ok_or("unknown cloth actor")?;
        let points = posed.map_or(owner.startup.as_ref(), |(points, _)| points);
        if points.len() != owner.startup.len() || points.iter().any(|p| !p.is_finite()) {
            return Err("invalid cloth publish positions");
        }
        if posed.is_some_and(|(_, normals)| {
            normals.len() != points.len() || normals.iter().any(|n| !n.is_finite())
        }) {
            return Err("invalid cloth publish normals");
        }
        let [Some(front), Some(back)] = owner.spans else {
            return Err("unavailable cloth sides");
        };
        let count = points.len();
        let sides = [front, back];
        let meshes = world
            .get_resource::<Assets<Mesh>>()
            .ok_or("cloth mesh assets unavailable")?;
        for span in sides {
            let bound = self.batches[span.batch]
                .binding
                .as_ref()
                .ok_or("cloth side is unbound")?;
            if world
                .get::<Mesh3d>(bound.entity)
                .is_none_or(|mesh| mesh.0 != bound.handle)
                || world.get::<Aabb>(bound.entity).is_none()
            {
                return Err("stale cloth mesh entity");
            }
            let mesh = meshes
                .get(&bound.handle)
                .ok_or("bound cloth mesh unavailable")?;
            for attribute in [Mesh::ATTRIBUTE_POSITION, Mesh::ATTRIBUTE_NORMAL] {
                let Some(VertexAttributeValues::Float32x3(values)) = mesh.attribute(attribute)
                else {
                    return Err("cloth mesh attribute layout changed");
                };
                if span
                    .first
                    .checked_add(count)
                    .is_none_or(|end| end > values.len())
                {
                    return Err("cloth span outside bound mesh");
                }
            }
        }
        let first = self.batches[front.batch].binding.as_ref().unwrap();
        let second = self.batches[back.batch].binding.as_ref().unwrap();
        if first.handle == second.handle || first.entity == second.entity {
            return Err("cloth sides share a writable mesh or entity");
        }

        let bounds = Bounds::of(points.iter().copied()).ok_or("empty cloth pose")?;
        let mut batch_bounds = [Aabb::default(); 2];
        for (out, span) in batch_bounds.iter_mut().zip(sides) {
            let batch = &self.batches[span.batch];
            *out = batch
                .actors
                .iter()
                .map(|&i| {
                    if i == actor {
                        bounds
                    } else {
                        self.actors[i].bounds
                    }
                })
                .chain(batch.static_bounds)
                .reduce(Bounds::union)
                .expect("nonempty cloth batch")
                .aabb()?;
        }
        let rest_normals = &mut self.normals[..count];
        let back = &mut self.cached_back_normals[..count];
        let normals = if let Some((_, normals)) = posed {
            normals
        } else {
            unit_normals(rest_normals, points, owner.shape.triangles.iter().copied())?;
            unit_normals(
                back,
                points,
                owner.shape.triangles.iter().map(|&[a, b, c]| [c, b, a]),
            )?;
            rest_normals
        };
        // The poses go over the batch meshes' GPU buffers without a change
        // event (mesh_stream::edit_span): an event per flag and frame made
        // Bevy re-upload every batch and revisit every mesh entity and every
        // material's specialization check (main-thread budget,
        // docs/PERFORMANCE.md "Main thread per system").
        let stream = stream_enabled()
            .then(|| world.get_resource::<crate::mesh_stream::MeshStream>().cloned())
            .flatten();
        world.resource_scope(|world, mut meshes: Mut<Assets<Mesh>>| {
            for (span, bounds) in sides.into_iter().zip(batch_bounds) {
                let batch = &self.batches[span.batch];
                let binding = batch.binding.as_ref().expect("preflighted cloth batch");
                let end = span.first + count;
                let values = if batch.reversed && posed.is_none() {
                    &*back
                } else {
                    normals
                };
                let sign = if batch.reversed && posed.is_some() {
                    -1.
                } else {
                    1.
                };
                let found = meshes.contains(&binding.handle);
                assert!(found, "preflighted cloth mesh");
                crate::mesh_stream::edit_span(
                    &mut meshes,
                    &binding.handle,
                    span.first..end,
                    stream.as_ref(),
                    bounds.center.into(),
                    |mesh| {
                        let Some(VertexAttributeValues::Float32x3(p)) =
                            mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION)
                        else {
                            unreachable!("preflighted position layout")
                        };
                        for (out, point) in p[span.first..end].iter_mut().zip(points) {
                            *out = point.to_array();
                        }
                        let Some(VertexAttributeValues::Float32x3(n)) =
                            mesh.attribute_mut(Mesh::ATTRIBUTE_NORMAL)
                        else {
                            unreachable!("preflighted normal layout")
                        };
                        for (out, normal) in n[span.first..end].iter_mut().zip(values) {
                            *out = (*normal * sign).to_array();
                        }
                    },
                );
                *world
                    .get_mut::<Aabb>(binding.entity)
                    .expect("preflighted cloth bounds") = bounds;
            }
        });
        self.actors[actor].bounds = bounds;
        Ok(())
    }
}

/// Whether cloth poses stream over the GPU buffers (`GRID_CLOTH_STREAM=0`:
/// every write replaces the batch mesh with its change event, for timing
/// comparisons).
fn stream_enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| crate::dev::var("GRID_CLOTH_STREAM").map_or(true, |v| v != "0"))
}

fn unit_normals(
    normals: &mut [Vec3],
    points: &[Vec3],
    triangles: impl Iterator<Item = [usize; 3]>,
) -> Checked<()> {
    normals.fill(Vec3::ZERO);
    for [a, b, c] in triangles {
        let normal = (points[b] - points[a]).cross(points[c] - points[a]);
        let length_squared = normal.length_squared();
        if !length_squared.is_finite() {
            return Err("unrepresentable cloth normal");
        }
        if length_squared > 1e-8 {
            let unit = normal.normalize();
            for index in [a, b, c] {
                normals[index] += unit;
            }
        }
    }
    for normal in normals {
        *normal = normal.normalize_or_zero();
    }
    Ok(())
}
