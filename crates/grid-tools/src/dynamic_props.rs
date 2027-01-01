//! Breakable route props in the shared physical world (DYNAMIC_PROPS_RESEARCH.md).
//!
//! Every route entity starts static. A breakable entity's intact box carries
//! its shape behaviour threshold as the contact impulse limit (contact +0x3C);
//! when a solved contact reaches `threshold <= 1.01 x contact+0x3C` (0x7BDFD0)
//! the entity is queued and, after the step (0x7D64B0), its intact box stops
//! colliding and the damage behaviour's subentities enter the world as dynamic
//! bodies built by the ported body constructor from the rigid-body and shape
//! properties (0x7CDCD0 / 0x7B8F40). Pieces stay until the world is reset.
//!
//! A damage state's constraints become world joints when the entity breaks
//! (0x7D3AF0/0x7CC1E0, docs/JOINTS_RESEARCH.md): between its own pieces (tyre
//! walls), to the world's fixed object, and through an ENS link to the linked
//! entity's piece (armco, 0x7D5540), with the constraints' body overrides
//! (0x7B85A0). Uproots and other unported cases keep the entity static; see
//! `unported`. Pieces sleep and park (docs/BODY_SLEEPING.md). A cylinder piece
//! is round against the world, the cars and other cylinder or box pieces
//! (F549); box against box keeps an authored face-axis test.
use grid_math::SimMath;
use crate::{
    body_geometry::{BodyGeometry, HULL_MARGIN}, contact_surfaces::Surfaces, entity_geometry::Props, route::Route,
    track::Track,
};
use grid_formats::{entities, jpk, physparams, pssg};
use grid_world::{
    Error, box_contacts::{self, BoxShape}, collision_mesh, contact_groups, convex_distance,
    grouped_physical_frame, joint,
    joint_template, phantom_post, physical_constructor, physical_pose::Matrix,
    round_contacts::{self, CylinderShape, RoundShape, SphereShape},
};
use std::{collections::BTreeMap, path::Path};

/// 0x00CBA8F0: a contact at 1/1.01 of the limit already breaks the shape.
const BREAK_TOLERANCE: f32 = 1.01;
/// Descriptor +0xEC set by 0x7B8F40 (0x00CB1104).
const DESCRIPTOR_EC: f32 = 50.;
/// Contacts of a piece per collision (another piece, a car, each track source
/// of `Track::body_contacts`): the original's `maxContactsPerCollision`, as
/// for the cars. With the former authored 4 per piece pair the list of two
/// leaning tyres could fill before their deepest point: they rested 0.2 m
/// inside each other and jumped apart once the point got in.
const PIECE_CONTACTS: usize = grid_world::MAX_CONTACTS_PER_COLLISION;
/// Spare pool slots after the parallel piece contacts for them to equal the
/// serial ones: the largest capacity of one call (`Track::body_contacts`
/// allows [`grid_world::MAX_CONTACTS_PER_COLLISION`]).
const POOL_SLACK: usize = grid_world::MAX_CONTACTS_PER_COLLISION;
/// Live pieces from which [`PropWorld::contacts`] may use the compute pool.
const PARALLEL_PIECES: usize = 8;
/// Pool slots added per live piece, up to the world bound.
pub(crate) const SLOTS_PER_PIECE: usize = 12;
/// AUTHORED: a piece this far below the lowest road chunk has tunnelled
/// through the ground and is held (see [`PropWorld::hold_lost`]).
pub const LOST_DEPTH: f32 = 100.;
/// AUTHORED (owner's request of 23 October 2026, F564): the deepest a piece's
/// hull may end a step below the road under it (m) before
/// [`PropWorld::lift_sunk`] lifts it out. The original only recovers the
/// penetration through the solver over later steps; a tyre stack pressed by a
/// car then showed 3-30 cm under the road for a tick or two.
pub const SINK_TOLERANCE: f32 = 0.01;
/// Body words 0x1C0..0x230: mass centre, pose, angular and linear velocity.
pub(crate) const KINEMATICS: std::ops::Range<usize> = 0x1c0 / 4..0x230 / 4;
const CYLINDER_SIDES: usize = 12;
/// AUTHORED: solver rows reserved per live joint (three linear degrees of
/// freedom with a limit and a spring row each, the rotation and twist rows
/// and the friction rows stay below it).
const JOINT_ROWS: usize = 16;
/// Body byte +0x416: pairs with static geometry are scheduled (B18300,
/// B15B70); `dontCollideWithFixedObjects` clears it (0xA69560).
const COLLIDES_WITH_FIXED: usize = 0x416;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Primitive {
    Box([f32; 3]),
    Cylinder { radius: f32, height: f32 },
    Sphere { radius: f32 },
}

/// One dynamic piece a breakable entity turns into.
#[derive(Clone)]
pub struct PieceSpec {
    /// Damage renderable node in objects.pssg and the body's scene anchor.
    pub renderable: String,
    pub anchor: String,
    /// World pose of the body in the intact placement (row vectors): the
    /// shape centre for a piece with one shape, the placement's rows at the
    /// shapes' centre of mass for several ([`compound_mass`]).
    pub pose: Matrix,
    pub mass: f32,
    pub inertia: [f32; 3],
    pub body: physparams::Body,
    /// Body descriptor +0xE8 (constructor +0xEC): 50 for entity pieces,
    /// the descriptor default FLT_MAX for a loose wheel (6174F0).
    pub limit: f32,
    /// The body's collision shapes (body +0x328 list); empty for a body
    /// that collides with nothing (no shapes, a phantom post).
    pub shapes: Vec<PieceShape>,
}

/// One collision shape of a piece body.
#[derive(Clone)]
pub struct PieceShape {
    pub primitive: Primitive,
    pub shell: f32,
    /// The shape's matrix in the body frame (row vectors); `None` where the
    /// body frame is the shape's own (every body with one shape).
    pub local: Option<Matrix>,
    hull: collision_mesh::Mesh,
    points: Vec<[f32; 4]>,
    /// A cheap upper bound of the points' distance from the centre.
    reach: f32,
    triangles: Vec<[u32; 3]>,
    /// Entity cylinders and spheres collide as the original's round kinds 5
    /// and 3 ([`Self::collider`]); `hull` then serves the piece-pair test only.
    round: bool,
}

#[derive(Clone)]
pub struct Breakable {
    pub entity: usize,
    pub template: String,
    pub placement: [f32; 16],
    /// Route prop box indices of the intact (static) state.
    pub intact: Vec<usize>,
    /// Threshold and explosion of each intact box's shape behaviour (a shape
    /// without one: FLT_MAX); the close-drift flag's pole and base differ.
    pub limits: Vec<(f32, f32)>,
    /// The first behaviour's threshold and explosion.
    pub threshold: f32,
    pub explosion: f32,
    /// Route prop boxes of the damage state's static (`infMass`) pieces,
    /// switched on at the break.
    pub damaged: Vec<usize>,
    /// Route prop boxes of each piece that `static_pieces` leaves standing
    /// (a barrier's post), switched on while it stands.
    pub standing: Vec<Vec<usize>>,
    pub pieces: Vec<PieceSpec>,
    /// Template rigid-body id of each piece.
    pub bodies: Vec<String>,
    /// Pieces built static at the break (0x7CDCD0: the entity is a link
    /// primary, entity +0xF4, and the body a link target, template +0x42);
    /// 0x7D2D90 rebuilds one dynamic when a holder joins it.
    pub static_pieces: Vec<bool>,
    /// The damage state's constraints, in change order.
    pub joints: Vec<JointSpec>,
    /// The ENS links this entity holds that a `link<index>` constraint of it
    /// uses, in file order.
    pub links: Vec<LinkSpec>,
    /// Joints with `specificPostCollision` on a `close_drift_flag` entity
    /// (0x7CC1E0): their dynamic piece is a phantom post (collision
    /// cleared, shape +0x15); the post itself is not ported yet.
    pub posts: Vec<usize>,
}

/// A held ENS link (`TEMPLATEENTITYLINK`) to a primary breakable.
#[derive(Clone, Debug)]
pub struct LinkSpec {
    pub primary: usize,
    pub index: u32,
    /// The primary's piece the `TEMPLATECONSTRAINTLINK` names.
    pub piece: usize,
}

/// A `TEMPLATECONSTRAINT` of a breakable's damage state.
#[derive(Clone)]
pub struct JointSpec {
    /// Piece indices of `body1uri` (A) and `body2uri` (B); B `None` for
    /// "none"/"world" and `link<index>` (resolved when the joint is built).
    pub a: usize,
    pub b: Option<usize>,
    pub link: Option<u32>,
    /// The joint request (0x7C7B10) at the entity's unit scale.
    pub request: joint_template::Request,
    /// `dontCollideWithAny`: the shapes of A and B get the pair filter
    /// 0x7B62C0 (pieces of the entity joined through joints do not collide).
    pub dont_collide_with_any: bool,
    /// `dontCollideWithFixedObjects`: A and B lose body byte +0x416.
    pub dont_collide_with_fixed: bool,
}

/// A live world joint of a broken breakable.
#[derive(Clone, Debug)]
pub struct PropJoint {
    pub breakable: usize,
    /// Its constraint in `Breakable::joints`.
    pub spec: usize,
    /// Index in the world's joint list and the world bodies of A and B (B
    /// `None`: the world's fixed object or a static piece).
    pub world: usize,
    pub a: usize,
    pub b: Option<usize>,
    pub dont_collide_with_any: bool,
    /// The piece of `breakable` that is B while B is static.
    pub fixed: Option<usize>,
    /// Byte +0x48 after the last committed step.
    pub broken: bool,
}

#[derive(Clone, Default)]
pub struct Catalog {
    pub breakables: Vec<Breakable>,
    /// Breakable templates whose damage state needs joints (kept static).
    pub unported: BTreeMap<String, usize>,
}

/// A live piece: catalog indices and its world body/shape identity.
#[derive(Clone, Debug)]
pub struct Piece {
    pub breakable: usize,
    pub spec: usize,
    pub body: usize,
    pub token: u32,
}

/// A registered phantom post (0x7B6B10 / 0x7B6340): a close-drift flag's
/// pole joint, its pole body and the post geometry.
#[derive(Clone, Debug)]
pub struct PropPost {
    pub breakable: usize,
    /// Its joint in [`PropWorld::joints`].
    pub joint: usize,
    pub body: usize,
    pub post: phantom_post::Post,
}

/// A car's box for the post sweep (0x7C4830): the `CAR_` shape's world
/// matrix and half extents, and the body's motion this tick (centre +0x1C0
/// minus the previous +0x2A0).
#[derive(Clone, Copy, Debug)]
pub struct PostCar {
    pub shape: phantom_post::Box,
    pub motion: [f32; 4],
}

/// The manager's post list holds at most ten (0x7B6340).
const MAX_POSTS: usize = 10;

/// A break observed this session: the entity and the tick it broke on.
#[derive(Clone, Debug, PartialEq)]
pub struct BreakEvent {
    pub breakable: usize,
    pub template: String,
    pub tick: u64,
    pub force: f32,
    /// |v·n| of the body that broke it, before the explosion factor (the
    /// break message's vector, 0x7D5180); 0 for a break passed on by a link.
    pub speed: f32,
}

/// A solved contact of a car with a route prop box, for the sounds
/// (`prop_audio`); the physics never reads it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PropHit {
    /// The car's world body.
    pub car: usize,
    /// The route prop box.
    pub prop: usize,
    pub point: [f32; 3],
    /// Solved contact +0x3C, as `body_impacts::Impact::impact`.
    pub impact: f32,
}

/// How far above a piece's centre its road cast starts (m): a higher start
/// hits the ledges of walls a piece leans on (F564).
const ROAD_CAST_LIFT: f32 = 0.05;
/// A step shorter than this (m) cannot carry a centre from above the road to
/// more than [`ROAD_CAST_LIFT`] below it, so it is not tested.
const CROSSING_STEP: f32 = 0.01;

/// The height of the road at `centre` when the committed step of `body`
/// carried its mass centre down through an upward-facing road triangle: the
/// triangle's plane there. The step runs from +0x2A0 to +0x1C0.
fn crossed_road(track: &Track, body: &contact_groups::Body, centre: [f32; 4]) -> Option<f32> {
    let at = |o: usize| -> [f32; 3] { std::array::from_fn(|k| f(body, o + 4 * k)) };
    let (from, to) = (at(0x2a0), at(0x1c0));
    let d: [f32; 3] = std::array::from_fn(|k| to[k] - from[k]);
    if d.iter().map(|v| v * v).sum::<f32>() < CROSSING_STEP * CROSSING_STEP {
        return None;
    }
    let mut cache = grid_world::rectangle_cull::Cache::default();
    let start = from[1] + ROAD_CAST_LIFT;
    let hit = track
        .query([from[0], start, from[2], 1.], [to[0], to[1], to[2], 1.], &mut cache)
        .ok()?
        .hit?
        .contact;
    let (n, t) = (hit.normal, hit.fraction);
    // From above, through a surface that is ground rather than a wall.
    let down = d[0] * n[0] + (to[1] - start) * n[1] + d[2] * n[2] < 0.;
    if n[1] < 0.5 || !down {
        return None;
    }
    let point = [from[0] + t * d[0], start + t * (to[1] - start), from[2] + t * d[2]];
    Some(point[1] - (n[0] * (centre[0] - point[0]) + n[2] * (centre[2] - point[2])) / n[1])
}

/// AUTHORED: the highest open step in the road (m) that [`passed_ledge`]
/// closes. The kerb it was found at is 0.10 m high.
const LEDGE_HEIGHT: f32 = 0.25;

/// The height of the ground sheet close above `centre`, which has no road
/// below it, when the committed step of `body` started over road: the piece
/// went under the edge of a kerb whose side is open in the track's data. A
/// piece that was below a sheet before (under a bridge) gets none.
fn passed_ledge(track: &Track, body: &contact_groups::Body, centre: [f32; 4]) -> Option<f32> {
    let from: [f32; 3] = std::array::from_fn(|k| f(body, 0x2a0 + 4 * k));
    let mut cache = grid_world::rectangle_cull::Cache::default();
    let mut cast = |x: f32, z: f32, start: f32, end: f32| -> Option<(f32, f32)> {
        let hit = track.query([x, start, z, 1.], [x, end, z, 1.], &mut cache).ok()?.hit?.contact;
        Some((start + (end - start) * hit.fraction, hit.normal[1]))
    };
    cast(from[0], from[2], from[1] + ROAD_CAST_LIFT, from[1] - 100.)?;
    cast(centre[0], centre[2], centre[1], centre[1] + LEDGE_HEIGHT)
        .filter(|&(_, up)| up >= 0.5)
        .map(|(ground, _)| ground)
}

/// [`PropWorld::road_depths`]: one body's hull bottom against the road.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RoadDepth {
    pub body: usize,
    /// Road height minus the hull's lowest point (m); positive is sunk.
    pub depth: f32,
    pub centre: [f32; 3],
    pub ground: f32,
    pub asleep: bool,
}

/// A recorded fresh contact with a route prop box, for break detection.
#[derive(Clone, Copy)]
pub struct PropContact {
    pub contact: contact_groups::Contact,
    pub prop: usize,
    pub body: usize,
}

#[derive(Clone)]
pub struct PropWorld {
    pub catalog: std::sync::Arc<Catalog>,
    /// Breakable index by route prop box.
    by_box: std::sync::Arc<BTreeMap<usize, usize>>,
    pub broken: Vec<bool>,
    pub pieces: Vec<Piece>,
    /// Pieces of broken entities still static (`Breakable::static_pieces`),
    /// as (breakable, piece).
    pub statics: std::collections::BTreeSet<(usize, usize)>,
    pub joints: Vec<PropJoint>,
    pub posts: Vec<PropPost>,
    /// The cars the last post update reported, once per touched post.
    pub post_touches: Vec<usize>,
    pub events: Vec<BreakEvent>,
    /// Breakable, explosion vector, force and |v·n| ([`BreakEvent::speed`]).
    pending: Vec<(usize, [f32; 4], f32, f32)>,
    base_slots: Option<usize>,
    /// Held kinematics of lost bodies, by world body index. Not by position
    /// among the pieces and wheels: a break appends pieces before the
    /// wheels, and a held wheel's kinematics then went to a new piece
    /// (FIDELITY_BACKLOG row 90).
    lost: BTreeMap<usize, [u32; KINEMATICS.end - KINEMATICS.start]>,
    /// Bodies a failed step was traced to ([`Self::pin`]): held like the lost
    /// ones and without contacts.
    pinned: std::collections::BTreeSet<usize>,
    /// Wheels lost by cars, after the pieces in contact order.
    pub wheels: Vec<LooseWheel>,
    /// Road casts of asleep pieces, shared by the world's copies.
    depth_memo: std::sync::Arc<std::sync::Mutex<DepthMemo>>,
    /// The last step's car hits, the breakable and pole body of each post a
    /// car touched (with the car), the (breakable, body) of each joint that
    /// broke, and where the step's breaks start in `events`: for the sounds.
    pub hits: Vec<PropHit>,
    pub post_hits: Vec<(usize, usize, usize)>,
    pub uproots: Vec<(usize, usize)>,
    /// The hanging parts that rode on the road or along a wall or a prop in
    /// the last step.
    pub rides: Vec<Ride>,
    first_break: usize,
}

/// One collision shape of a body in the piece queries: (body, shape number).
type ShapeKey = (usize, usize);

/// The distance direction (world space) kept from the tick before for each
/// pair with a piece, as [`crate::entity_geometry::PairDirections`] keeps a
/// car's (the broadphase pair's +0x10, B39500): piece shapes against route
/// boxes, against each other and against the cars. A pair whose bounds part
/// drops out; a pair at rest (asleep) keeps its direction.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PieceDirections {
    boxes: BTreeMap<ShapeKey, crate::entity_geometry::PairDirections>,
    pairs: std::collections::HashMap<(ShapeKey, ShapeKey), [f32; 4], std::hash::BuildHasherDefault<PairHasher>>,
    /// Of each piece shape, the cars' shapes with a direction. Few have one:
    /// a pair that never came near is not listed.
    cars: BTreeMap<ShapeKey, Vec<(ShapeKey, [f32; 4])>>,
}

/// Mixes the four small numbers of a pair of [`ShapeKey`]s. No result depends
/// on the order of the map.
#[derive(Clone, Default)]
struct PairHasher(u64);

impl std::hash::Hasher for PairHasher {
    fn finish(&self) -> u64 {
        self.0 ^ (self.0 >> 32)
    }
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.write_usize(b.into());
        }
    }
    fn write_usize(&mut self, v: usize) {
        self.0 = (self.0 ^ v as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15).rotate_left(29);
    }
}

/// What 9D7FE0 reports of a hanging part on the road, a wall or a prop to the
/// effects ([`crate::contact_effects`]). All values are world values and the
/// mean of the part's lines that met something.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ride {
    pub car: usize,
    /// Its name ([`LooseWheel::panel`]).
    pub part: &'static str,
    pub point: [f32; 3],
    /// Away from what it met.
    pub normal: [f32; 3],
    /// The part's velocity at the point.
    pub velocity: [f32; 3],
    /// What it met (the last line).
    pub on: crate::contact_effects::Surface,
}

/// A loose body's shape in the way of the hanging parts' lines
/// ([`PropWorld::solids`]).
struct Solid {
    primitive: Primitive,
    /// Its world pose, and how far it reaches from there.
    matrix: Matrix,
    reach: f32,
    surface: crate::contact_effects::Surface,
}

impl Solid {
    /// Where the segment from `start` to `end` enters it.
    fn meets(&self, start: [f32; 4], end: [f32; 4]) -> Option<crate::track::Met> {
        let delta: [f32; 4] = std::array::from_fn(|k| end[k] - start[k]);
        let off: [f32; 4] = std::array::from_fn(|k| self.matrix[3][k] - start[k]);
        let bound = self.reach + dot3(delta, delta).sqrt();
        if dot3(off, off) > bound * bound {
            return None;
        }
        // The shell does not count here.
        let (matrix, margin) = (self.matrix, 0.);
        let entry = match self.primitive {
            Primitive::Box(d) => BoxShape { matrix, half: d.map(|v| v * 0.5), margin }.entry(start, delta),
            Primitive::Cylinder { radius, height } => {
                let half_height = height * 0.5;
                RoundShape::Cylinder(CylinderShape { matrix, radius, half_height, margin }).entry(start, delta)
            }
            Primitive::Sphere { radius } => {
                RoundShape::Sphere(SphereShape { matrix, radius, margin }).entry(start, delta)
            }
        }?;
        let [x, y, z, _] = entry.normal;
        Some(crate::track::Met { fraction: entry.fraction, normal: [x, y, z], surface: self.surface })
    }
}

/// A piece's road cast (`PropWorld::depths`) is a function of its collider,
/// its pose bits (+0x1D0..+0x210) and the static road chunks alone, so an
/// asleep piece's cast is looked up instead of repeated every tick: by world
/// body, kept with its (breakable, piece) and pose bits and used only on an
/// exact match, so a memo hit gives the cast's own result.
#[derive(Default)]
struct DepthMemo {
    road: Option<crate::track::Road>,
    entries: std::collections::HashMap<usize, MemoCast>,
}

/// (breakable, piece), pose bits, (depth, ground) or none (no road hit).
type MemoCast = ((usize, usize), [u32; 16], Option<(f32, f32)>);

/// 0xCFAA38: `PredictiveWakeUp` works above 15 m/s.
const AHEAD_SPEED_SQUARED: f32 = 225.;

fn f(b: &[u32], o: usize) -> f32 {
    f32::from_bits(b[o / 4])
}
fn set(b: &mut [u32], o: usize, v: f32) {
    b[o / 4] = v.to_bits();
}
fn byte(b: &[u32], o: usize) -> u8 {
    b[o / 4].to_le_bytes()[o % 4]
}
fn set_byte(b: &mut [u32], o: usize, v: u8) {
    let mut w = b[o / 4].to_le_bytes();
    w[o % 4] = v;
    b[o / 4] = u32::from_le_bytes(w);
}
fn finite_or_max(v: f32) -> f32 {
    if v.is_finite() { v } else { f32::MAX }
}
fn dot3(a: [f32; 4], b: [f32; 4]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Row-vector product a * b.
fn compose(a: &Matrix, b: &Matrix) -> Matrix {
    std::array::from_fn(|r| std::array::from_fn(|c| (0..4).map(|k| a[r][k] * b[k][c]).sum()))
}
fn matrix(m: &[f32; 16]) -> Matrix {
    std::array::from_fn(|r| std::array::from_fn(|c| m[r * 4 + c]))
}

/// Inward-wound triangles (the car hull convention of `collision_mesh::build`).
fn orient(points: &[[f32; 4]], triangles: Vec<[u32; 3]>) -> Vec<[u32; 3]> {
    triangles
        .into_iter()
        .map(|t| {
            let [a, b, c] = t.map(|i| points[i as usize]);
            let ab = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            let ac = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
            let n = [
                ab[1] * ac[2] - ab[2] * ac[1],
                ab[2] * ac[0] - ab[0] * ac[2],
                ab[0] * ac[1] - ab[1] * ac[0],
            ];
            let centroid = [0, 1, 2].map(|j| (a[j] + b[j] + c[j]) / 3.);
            if n[0] * centroid[0] + n[1] * centroid[1] + n[2] * centroid[2] > 0. {
                [t[0], t[2], t[1]]
            } else {
                t
            }
        })
        .collect()
}

/// Local hull points and triangles about the shape centre (cylinder axis Y).
fn hull(primitive: Primitive) -> (Vec<[f32; 4]>, Vec<[u32; 3]>) {
    match primitive {
        Primitive::Box(size) => {
            let points: Vec<_> = (0..8)
                .map(|i| {
                    let mut p = [0., 0., 0., 1.];
                    for j in 0..3 {
                        p[j] = if i >> j & 1 == 0 { -0.5 } else { 0.5 } * size[j];
                    }
                    p
                })
                .collect();
            let faces = [
                [0, 2, 3],
                [0, 3, 1],
                [4, 5, 7],
                [4, 7, 6],
                [0, 1, 5],
                [0, 5, 4],
                [2, 6, 7],
                [2, 7, 3],
                [0, 4, 6],
                [0, 6, 2],
                [1, 3, 7],
                [1, 7, 5],
            ];
            let triangles = orient(&points, faces.to_vec());
            (points, triangles)
        }
        Primitive::Cylinder { radius, height } => {
            let n = CYLINDER_SIDES;
            let mut points = Vec::with_capacity(2 * n);
            for y in [-0.5 * height, 0.5 * height] {
                for i in 0..n {
                    let a = std::f32::consts::TAU * i as f32 / n as f32;
                    points.push([radius * a.sim_cos(), y, radius * a.sim_sin(), 1.]);
                }
            }
            let mut triangles = Vec::new();
            for i in 0..n as u32 {
                let j = (i + 1) % n as u32;
                let n = n as u32;
                triangles.push([i, j, n + j]);
                triangles.push([i, n + j, n + i]);
            }
            for i in 1..n as u32 - 1 {
                triangles.push([0, i, i + 1]);
                triangles.push([n as u32, n as u32 + i + 1, n as u32 + i]);
            }
            let triangles = orient(&points, triangles);
            (points, triangles)
        }
        // An icosahedron through the sphere: the AUTHORED piece-pair test
        // only (the world, the cars and the road see the round sphere).
        Primitive::Sphere { radius } => {
            let phi = (1. + 5f32.sqrt()) * 0.5;
            let scale = radius / (1. + phi * phi).sqrt();
            let mut points = Vec::with_capacity(12);
            for (a, b) in [(1., phi), (-1., phi), (1., -phi), (-1., -phi)] {
                points.push([0., a * scale, b * scale, 1.]);
                points.push([a * scale, b * scale, 0., 1.]);
                points.push([b * scale, 0., a * scale, 1.]);
            }
            // Every triple of mutually adjacent vertices (edge length 2).
            let edge = 2. * scale;
            let near = |i: usize, j: usize| {
                let d: f32 = (0..3).map(|k| (points[i][k] - points[j][k]).powi(2)).sum();
                (d.sqrt() - edge).abs() < 1e-3 * edge
            };
            let mut triangles = Vec::new();
            for i in 0..12 {
                for j in i + 1..12 {
                    for k in j + 1..12 {
                        if near(i, j) && near(j, k) && near(i, k) {
                            triangles.push([i as u32, j as u32, k as u32]);
                        }
                    }
                }
            }
            let triangles = orient(&points, triangles);
            (points, triangles)
        }
    }
}

/// The entity placement split as 0x7CD3F0 (`TEMPLATEENTITYINSTANCE` load)
/// keeps it: unit rows (entity +0x40, the matrix every body and joint of the
/// entity is placed with) and the row lengths as the entity's scale vector
/// (+0x80). A row shorter than 1e-5 (0x4B1A70) leaves identity rows and a
/// unit scale; the position row stays.
fn split_scale(m: &Matrix) -> (Matrix, [f32; 3]) {
    let lengths = [0, 1, 2].map(|r| dot3(m[r], m[r]).sqrt());
    let mut unit = *m;
    if lengths.iter().all(|&l| l >= 1e-5) {
        for r in 0..3 {
            for c in 0..3 {
                unit[r][c] = m[r][c] / lengths[r];
            }
        }
        (unit, lengths)
    } else {
        for (r, row) in unit.iter_mut().take(3).enumerate() {
            *row = std::array::from_fn(|c| if c == r { 1. } else { 0. });
        }
        (unit, [1.; 3])
    }
}

/// 0x7CC1E0: the one scale a joint's limits, springs and break impulses take
/// from the entity's scale vector: x when it is strictly the smallest, else
/// y when it is strictly the smallest, else z (so a tie of x and y below z
/// takes z).
fn joint_scale([x, y, z]: [f32; 3]) -> f32 {
    if x < y && x < z {
        x
    } else if y < x && y < z {
        y
    } else {
        z
    }
}

/// 0x7C6350: a template shape placed in a scaled entity. The shape's rows and
/// position are multiplied lane-wise by the entity scale; the row lengths of
/// the result are the shape's own scale and its rows are normalised. The
/// kind's builder scales the dimensions by that scale: a box (0x7C1E60) per
/// axis, a cylinder (0x7B96D0) its radius by the smaller of x and z and its
/// height by y, a sphere (0x7B9840) its radius by one lane [I: the
/// decompile loses the lane select; the joint's choice is assumed].
fn scaled_shape(shape: &Matrix, primitive: Primitive, scale: [f32; 3]) -> (Matrix, Primitive) {
    let mut m = *shape;
    for row in &mut m {
        for (v, s) in row.iter_mut().zip(scale) {
            *v *= s;
        }
    }
    let (unit, e) = split_scale(&m);
    let primitive = match primitive {
        Primitive::Box([w, h, l]) => Primitive::Box([w * e[0], h * e[1], l * e[2]]),
        Primitive::Cylinder { radius, height } => Primitive::Cylinder {
            radius: radius * if e[0] < e[2] { e[0] } else { e[2] },
            height: height * e[1],
        },
        Primitive::Sphere { radius } => Primitive::Sphere {
            radius: radius * joint_scale(e),
        },
    };
    (unit, primitive)
}

const IDENTITY: Matrix = [[1., 0., 0., 0.], [0., 1., 0., 0.], [0., 0., 1., 0.], [0., 0., 0., 1.]];

/// B10D00's parallel-axis move of a tensor for mass `m` from centre `from`
/// to centre `to`: I += m (S(from) - S(to)), with S(c) = c c^T - |c|^2 E
/// written per element (diagonal -(the other two squares)).
fn shift_tensor(m: f32, from: [f32; 3], to: [f32; 3], tensor: &mut [[f32; 3]; 3]) {
    let s = |c: [f32; 3]| -> [[f32; 3]; 3] {
        std::array::from_fn(|i| {
            std::array::from_fn(|j| {
                if i == j {
                    let (u, v) = (c[(i + 1) % 3], c[(i + 2) % 3]);
                    -(u * u + v * v)
                } else {
                    c[i] * c[j]
                }
            })
        })
    };
    let (a, b) = (s(from), s(to));
    for i in 0..3 {
        for j in 0..3 {
            tensor[i][j] += m * (a[i][j] - b[i][j]);
        }
    }
}

/// 0xB11520's sums over a body's shapes ([D], docs/DYNAMIC_PROPS_RESEARCH.md
/// "Pieces with several shapes"): per shape (mass, diagonal inertia, matrix
/// in the unit placement), the inertia turned into the placement axes
/// (B10800: M^T I M), moved to the shape's position (B10D00), and the
/// masses, centres and tensors summed (B10BD0: the centre is the running
/// mass-weighted mean); after the loop the total moves to the centre of
/// mass (B10D00 by -com). Returns the mass, the centre of mass in the unit
/// placement and the tensor about it.
fn compound_mass<'a>(
    shapes: impl IntoIterator<Item = (f32, [f32; 3], &'a Matrix)>,
) -> (f32, [f32; 3], [[f32; 3]; 3]) {
    let mut total: Option<(f32, [f32; 3], [[f32; 3]; 3])> = None;
    for (m, diagonal, local) in shapes {
        let mut tensor: [[f32; 3]; 3] = std::array::from_fn(|a| {
            std::array::from_fn(|b| (0..3).map(|k| local[k][a] * diagonal[k] * local[k][b]).sum())
        });
        let at = [local[3][0], local[3][1], local[3][2]];
        shift_tensor(m, [0.; 3], at, &mut tensor);
        total = Some(match total {
            None => (m, at, tensor),
            Some((mass, centre, sum)) => {
                let combined = mass + m;
                (
                    combined,
                    std::array::from_fn(|k| (mass * centre[k] + m * at[k]) / combined),
                    std::array::from_fn(|a| std::array::from_fn(|b| sum[a][b] + tensor[a][b])),
                )
            }
        });
    }
    let Some((mass, centre, mut tensor)) = total else {
        return (0., [0.; 3], [[0.; 3]; 3]);
    };
    if centre != [0.; 3] {
        shift_tensor(mass, centre, [0.; 3], &mut tensor);
    }
    (mass, centre, tensor)
}

/// The principal axes of a symmetric tensor (cyclic Jacobi in f64): the
/// moments and the axes as rows of a proper rotation (determinant +1), so
/// that the tensor is the sum of moment x axis x axis.
fn principal_axes(tensor: &[[f32; 3]; 3]) -> ([f32; 3], [[f32; 3]; 3]) {
    let mut a: [[f64; 3]; 3] = tensor.map(|r| r.map(f64::from));
    // Columns of `v` are the eigenvectors.
    let mut v = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]];
    for _ in 0..32 {
        let off = a[0][1].abs() + a[0][2].abs() + a[1][2].abs();
        if off <= 1e-15 * (a[0][0].abs() + a[1][1].abs() + a[2][2].abs()) {
            break;
        }
        for (p, q) in [(0, 1), (0, 2), (1, 2)] {
            if a[p][q] == 0. {
                continue;
            }
            let theta = (a[q][q] - a[p][p]) / (2. * a[p][q]);
            let t = theta.signum() / (theta.abs() + (theta * theta + 1.).sqrt());
            let t = if theta == 0. { 1. } else { t };
            let c = 1. / (t * t + 1.).sqrt();
            let s = t * c;
            for row in &mut a {
                let (akp, akq) = (row[p], row[q]);
                row[p] = c * akp - s * akq;
                row[q] = s * akp + c * akq;
            }
            let (row_p, row_q) = (a[p], a[q]);
            a[p] = std::array::from_fn(|k| c * row_p[k] - s * row_q[k]);
            a[q] = std::array::from_fn(|k| s * row_p[k] + c * row_q[k]);
            for row in &mut v {
                let (vp, vq) = (row[p], row[q]);
                row[p] = c * vp - s * vq;
                row[q] = s * vp + c * vq;
            }
        }
    }
    let mut axes: [[f32; 3]; 3] = std::array::from_fn(|k| std::array::from_fn(|i| v[i][k] as f32));
    let [x, y, z] = axes;
    let determinant = x[0] * (y[1] * z[2] - y[2] * z[1]) - x[1] * (y[0] * z[2] - y[2] * z[0])
        + x[2] * (y[0] * z[1] - y[1] * z[0]);
    if determinant < 0. {
        axes[2] = z.map(|c| -c);
    }
    ([0, 1, 2].map(|k| a[k][k] as f32), axes)
}

/// Whether a body's per-axis properties are the same on every axis, so the
/// choice of body axes does not change its motion.
fn isotropic(body: &physparams::Body) -> bool {
    let same = |v: [f32; 3]| v[0] == v[1] && v[1] == v[2];
    same(body.angular_damping)
        && same(body.max_angular_velocity)
        && same(body.forward_air_resistance)
        && same(body.backward_air_resistance)
}

/// The inverse of a rigid row-vector matrix (orthonormal rows).
fn rigid_inverse(m: &Matrix) -> Matrix {
    let mut inverse = IDENTITY;
    for r in 0..3 {
        for c in 0..3 {
            inverse[r][c] = m[c][r];
        }
    }
    for c in 0..3 {
        inverse[3][c] = -(0..3).map(|k| m[3][k] * m[c][k]).sum::<f32>();
    }
    inverse
}

fn reference(uri: &[u8]) -> Result<&str, &'static str> {
    physparams::reference(uri).ok_or("invalid physics property reference")
}

/// The body's mass and diagonal inertia from its one shape (B11520 sums the
/// shapes' vtable +8 mass and +0xC inertia; F549). Every kind measures the
/// shape grown by its shell (+0x220): box B3D480/B40880 over half extents
/// plus shell, cylinder B46460/B46C90 over radius plus shell and twice the
/// half height plus shell, sphere B4A5F0/B4AAB0 over radius plus shell.
/// The x87 products are evaluated in f64 and rounded once (the caller
/// stores the result as a float). The template dimensions are unscaled [I:
/// the piece shape descriptor's scale rule was not read].
fn mass_properties(primitive: Primitive, density: f32, shell: f32) -> (f32, [f32; 3]) {
    let (density, shell) = (f64::from(density), f64::from(shell));
    match primitive {
        Primitive::Box([x, y, z]) => {
            // B3D480: 2(hx + s) 2(hy + s) 2(hz + s) x density.
            let [x, y, z] = [x, y, z].map(|v| v * 0.5 + shell as f32);
            let m = ((2. * f64::from(x)) * f64::from(y) * 2. * f64::from(z) * 2. * density) as f32;
            // B40880: m / 12 (0.083333336) x the other two full extents squared.
            let k = m * f32::from_bits(0x3daa_aaab);
            let [x, y, z] = [x, y, z].map(|v| v * 2.);
            (m, [(z * z + y * y) * k, (x * x + z * z) * k, (y * y + x * x) * k])
        }
        Primitive::Cylinder { radius, height } => {
            // Shape +0x240 radius, +0x244 half height (B46180).
            let (r, h) = (radius + shell as f32, height * 0.5 + shell as f32);
            // B46460: (r + s)^2 x 2(h + s) x pi x density.
            let wide = f64::from(height * 0.5) + f64::from(shell as f32);
            let m = (f64::from(r) * f64::from(r) * (wide + wide)
                * f64::from(std::f32::consts::PI)
                * density) as f32;
            // B46C90: side m ((2(h + s))^2 / 12 + (r + s)^2 / 4), axis m (r + s)^2 / 2.
            let (l, r2) = (h * 2., r * r);
            let side = (l * l * f32::from_bits(0x3daa_aaab) + r2 * 0.25) * m;
            (m, [side, r2 * m * 0.5, side])
        }
        Primitive::Sphere { radius } => {
            // B4A5F0: (r + s)^3 x 4.18879 (CFAAF4) x density.
            let r = f64::from(radius) + shell;
            let m = (r * r * r * f64::from(f32::from_bits(0x4086_0a92)) * density) as f32;
            // B4AAB0: 0.4 m (r + s)^2.
            let r = r as f32;
            (m, [r * r * m * 0.4; 3])
        }
    }
}

/// Shared by the contact switches, breakable catalogue and tethered bodies.
pub fn race_properties(root: &Path) -> Result<physparams::Properties, Box<dyn std::error::Error>> {
    let bytes = grid_formats::game_fs::read(root.join("raceload.jpk"))?;
    if bytes.len() > 256 << 20 {
        return Err("dynamic prop source exceeds bound".into());
    }
    let archive = jpk::inspect(&bytes)?;
    let entry = archive
        .entries
        .iter()
        .find(|e| e.name == b"physparams.xml")
        .ok_or("missing physparams.xml")?;
    if entry.uncompressed_size as usize != entry.stored_data.len() {
        return Err("compressed physparams.xml unsupported".into());
    }
    Ok(physparams::Properties::read(&bytes[entry.stored_data.clone()])?)
}

impl Catalog {
    pub fn read(
        root: &Path,
        route: &Route,
        props: &Props,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let read = |p: &str| -> Result<Vec<u8>, Box<dyn std::error::Error>> {
            let bytes = grid_formats::game_fs::read(root.join(p)).map_err(|e| format!("{p}: {e}"))?;
            if bytes.len() > 256 << 20 {
                return Err("dynamic prop source exceeds bound".into());
            }
            Ok(bytes)
        };
        let parameters = race_properties(root)?;
        let placements = read(&route.file("objects.ens"))?;
        let types = read(&route.track_file("objecttypes.pssg"))?;
        let placements = pssg::read_tree(&placements)?;
        let types = pssg::read_tree(&types)?;
        let mut boxes: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        let mut damaged: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        let mut standing: BTreeMap<(usize, usize), Vec<usize>> = BTreeMap::new();
        for (i, b) in props.boxes.iter().enumerate() {
            if let (Some(e), Some(piece)) = (b.entity, b.post) {
                standing.entry((e, piece)).or_default().push(i);
            } else if let Some(e) = b.entity {
                if b.damaged { &mut damaged } else { &mut boxes }
                    .entry(e)
                    .or_default()
                    .push(i);
            }
        }
        let all = entities::read(&placements, &types)?;
        let ids: BTreeMap<&[u8], usize> = all.iter().enumerate().map(|(i, e)| (e.id, i)).collect();
        let targets = crate::entity_geometry::LinkTargets::of(&all);
        let mut catalog = Self::default();
        'entities: for (index, e) in all.iter().enumerate() {
            if !crate::entity_geometry::entity_in_event(route, e.id) {
                continue;
            }
            let template = String::from_utf8_lossy(e.template).into_owned();
            let behaviours: Vec<_> = e
                .renderables
                .iter()
                .flat_map(|r| {
                    r.shapes
                        .iter()
                        .filter_map(move |s| Some((r, s.behaviour.as_ref()?)))
                })
                .collect();
            // Several shape behaviours (the close-drift flag's pole and base)
            // break the same body into the same damage state.
            let Some(&(owner, behaviour)) = behaviours.first() else {
                continue;
            };
            // [D] 0x7D64B0 breaks a queued entity by the first shape whose
            // behaviour fired and applies that behaviour's type (0x7D5180), so
            // several shape behaviours are one break when they share the owner
            // component and the type; each box keeps its own threshold and
            // explosion (`limits`). Shibuya's cushions, Yokohama's crates and
            // signs, the close-drift flags.
            if behaviours.iter().any(|(o, b)| {
                o.component != owner.component || b.behaviour_type != behaviour.behaviour_type
            }) {
                *catalog.unported.entry(template).or_default() += 1;
                continue;
            }
            if !behaviour.deleted.contains(&owner.component) || behaviour.added.is_empty() {
                *catalog.unported.entry(template).or_default() += 1;
                continue;
            }
            let (threshold, explosion) = parameters.behaviour(reference(behaviour.properties)?)?;
            // Per intact box, in the route reader's shape order.
            let mut limits = Vec::new();
            for shape in e.renderables.iter().flat_map(|r| &r.shapes).filter(|s| !s.phantom) {
                limits.push(match &shape.behaviour {
                    Some(b) => parameters.behaviour(reference(b.properties)?)?,
                    None => (f32::MAX, 0.),
                });
            }
            let (placement, scale) = split_scale(&matrix(&e.transform));
            let mut pieces = Vec::new();
            let mut static_pieces = Vec::new();
            for added in &behaviour.added {
                // 0x7CDCD0 builds an `infMass` body static: no piece body; its
                // shapes are route boxes switched on at the break.
                if added.infinite_mass {
                    pieces.push(PieceSpec::shapeless(
                        String::from_utf8_lossy(added.node).into_owned(),
                        String::from_utf8_lossy(added.body_node).into_owned(),
                        placement,
                        parameters.body(reference(added.body_properties)?)?,
                    )?);
                    static_pieces.push(true);
                    continue;
                }
                if added.shapes.is_empty() {
                    let body = parameters.body(reference(added.body_properties)?)?;
                    if body.sphericalise != 0. {
                        *catalog.unported.entry(template).or_default() += 1;
                        continue 'entities;
                    }
                    pieces.push(PieceSpec::shapeless(
                        String::from_utf8_lossy(added.node).into_owned(),
                        String::from_utf8_lossy(added.body_node).into_owned(),
                        placement,
                        body,
                    )?);
                    static_pieces.push(targets.is_static(index, added.body));
                    continue;
                }
                // A piece kind the port cannot break (static, sphericalised,
                // fixed mass, a phantom shape, a full inertia tensor; first
                // seen on Haruna): the template stays static, like armco.
                if added.shapes.iter().any(|s| s.phantom) {
                    *catalog.unported.entry(template).or_default() += 1;
                    continue 'entities;
                }
                let body = parameters.body(reference(added.body_properties)?)?;
                if body.sphericalise != 0. {
                    *catalog.unported.entry(template).or_default() += 1;
                    continue 'entities;
                }
                // (primitive, shell, matrix in the unit placement, mass, inertia)
                let mut parts = Vec::new();
                for shape in &added.shapes {
                    let (_, source) = parameters.shape(reference(shape.properties)?)?;
                    let physparams::MassSource::Density(density) = source else {
                        *catalog.unported.entry(template).or_default() += 1;
                        continue 'entities;
                    };
                    let primitive = match shape.primitive {
                        entities::Primitive::Box {
                            width,
                            height,
                            length,
                        } => Primitive::Box([width, height, length]),
                        entities::Primitive::Cylinder { radius, height } => {
                            Primitive::Cylinder { radius, height }
                        }
                        entities::Primitive::Sphere { radius } => Primitive::Sphere { radius },
                    };
                    // The body sits at the unit entity rows (0x7D3C40 hands it
                    // entity +0x40); the entity's scale (Nürburgring tyre
                    // stacks 0.9718, Yokohama's close-drift flags) goes into
                    // the shape's dimensions and so its mass (0x7C6350), the
                    // shell unscaled.
                    let (shape_matrix, primitive) =
                        scaled_shape(&matrix(&shape.transform), primitive, scale);
                    let (mass, inertia) = mass_properties(primitive, density, shape.shell);
                    if !(mass.is_finite() && mass > 0.) {
                        return Err("invalid prop piece mass".into());
                    }
                    parts.push((primitive, shape.shell, shape_matrix, mass, inertia));
                }
                // One shape: the body frame is the shape's. Several (0xB11520,
                // [`compound_mass`]): the placement's rows at the centre of
                // mass, each shape at its matrix less that centre.
                let (pose, mass, inertia, locals) = if let [(_, _, shape_matrix, mass, inertia)] =
                    parts[..]
                {
                    (compose(&shape_matrix, &placement), mass, inertia, vec![None])
                } else {
                    let (mass, centre, tensor) =
                        compound_mass(parts.iter().map(|p| (p.3, p.4, &p.2)));
                    if !(mass.is_finite() && mass > 0.) {
                        return Err("invalid prop piece mass".into());
                    }
                    // The original keeps the placement axes and the full
                    // tensor (inverse at +0x150); the port's body takes a
                    // diagonal one. Products of inertia (shapes turned other
                    // than by right angles: armco ends, chevrons, signs) put
                    // the body frame on the principal axes, which is the same
                    // rigid body when the per-axis body properties are the
                    // same on every axis [I]; otherwise the template stays
                    // static.
                    let largest = (0..3).map(|i| tensor[i][i].abs()).fold(0f32, f32::max);
                    let products = [(0, 1), (0, 2), (1, 2)]
                        .iter()
                        .map(|&(i, j)| tensor[i][j].abs().max(tensor[j][i].abs()))
                        .fold(0f32, f32::max);
                    let (inertia, axes) = if products <= largest * 1e-4 {
                        ([0, 1, 2].map(|i| tensor[i][i]), [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]])
                    } else if isotropic(&body) {
                        principal_axes(&tensor)
                    } else {
                        *catalog.unported.entry(template).or_default() += 1;
                        continue 'entities;
                    };
                    let mut frame = IDENTITY;
                    for (row, axis) in frame.iter_mut().zip(axes) {
                        row[..3].copy_from_slice(&axis);
                    }
                    frame[3] = [centre[0], centre[1], centre[2], 1.];
                    let inverse = rigid_inverse(&frame);
                    let locals = (parts.iter()).map(|p| Some(compose(&p.2, &inverse))).collect();
                    (compose(&frame, &placement), mass, inertia, locals)
                };
                let [x, y, z] = [0, 1, 2].map(|i| pose[i]);
                let determinant = x[0] * (y[1] * z[2] - y[2] * z[1])
                    - x[1] * (y[0] * z[2] - y[2] * z[0])
                    + x[2] * (y[0] * z[1] - y[1] * z[0]);
                if !(determinant.is_finite() && determinant > 1e-3) {
                    return Err("degenerate prop piece placement".into());
                }
                let shapes = (parts.iter().zip(locals))
                    .map(|(&(primitive, shell, ..), local)| {
                        PieceShape::new(primitive, shell, !matches!(primitive, Primitive::Box(_)), local)
                    })
                    .collect::<Result<_, _>>()?;
                pieces.push(PieceSpec {
                    renderable: String::from_utf8_lossy(added.node).into_owned(),
                    anchor: String::from_utf8_lossy(added.body_node).into_owned(),
                    pose,
                    mass,
                    inertia,
                    body,
                    limit: DESCRIPTOR_EC,
                    shapes,
                });
                static_pieces.push(targets.is_static(index, added.body));
            }
            let mut joints = Vec::new();
            let mut posts = Vec::new();
            // Body override per piece (0x7B85A0): the highest
            // `bodyOverridePriority` above -1 among the constraints on it.
            let mut overrides: Vec<Option<(i32, String)>> = vec![None; pieces.len()];
            for c in &behaviour.constraints {
                let body = |uri: &[u8]| {
                    let id = uri.strip_prefix(b"#")?;
                    behaviour.added.iter().position(|a| a.body == id)
                };
                // B: a piece, the world's fixed object ("none"/"world",
                // 0x958200) or the linked entity's piece (`link<index>`).
                let link = (c.body2.strip_prefix(b"link"))
                    .and_then(|n| std::str::from_utf8(n).ok()?.parse::<u32>().ok());
                let world = matches!(c.body2, b"none" | b"world");
                let b = body(c.body2);
                let (Some(a), true) = (body(c.body1), b.is_some() || world || link.is_some())
                else {
                    *catalog.unported.entry(template).or_default() += 1;
                    continue 'entities;
                };
                let props = parameters.constraint(reference(c.properties)?)?;
                // Uproots and the soft rotational friction callback (0x7C5210)
                // are not ported.
                if Some(a) == b
                    || props.uproot.is_some()
                    || props.soft_friction != props.hard_friction
                {
                    *catalog.unported.entry(template).or_default() += 1;
                    continue 'entities;
                }
                // 0x7B7EE0: a static A with a dynamic B is swapped.
                let (a, b) = match b {
                    Some(k) if static_pieces[a] && !static_pieces[k] => (k, Some(a)),
                    _ => (a, b),
                };
                // 0x7CC1E0: the post path only for an entity whose name holds
                // `close_drift_flag` (strstr against 0xCE8084; the template
                // name stands for the entity's [I]). A static A makes no joint,
                // so no post (the base's own constraint to the world).
                if props.specific_post_collision
                    && template.contains("close_drift_flag")
                    && !static_pieces[a]
                {
                    posts.push(joints.len());
                }
                if let Some(id) = &props.body_override {
                    let priority = props.body_override_priority;
                    for k in std::iter::once(a).chain(b) {
                        if priority > overrides[k].as_ref().map_or(-1, |o| o.0) {
                            overrides[k] = Some((priority, id.clone()));
                        }
                    }
                }
                let template_props = joint_template::Props {
                    linear_limit: props.linear_limit,
                    linear_spring: props.linear_spring,
                    spring_k: props.spring_k,
                    spring_s: props.spring_s,
                    rotation_type: props.rotation_type,
                    rotation: props.rotation,
                    twist_type: props.twist_type,
                    twist: props.twist,
                    break_linear: props.break_linear,
                    break_angular: props.break_angular,
                    hard_friction: props.hard_friction,
                    break_at_angular_extent: props.break_at_angular_extent,
                    rotations: props.rotations,
                };
                let transform = joint_template::template_transform(&c.transform);
                let frames = joint_template::template_frames(&transform, &template_props);
                joints.push(JointSpec {
                    a,
                    b,
                    link,
                    request: joint_template::request(
                        &frames,
                        &template_props,
                        joint_scale(scale),
                        c.display,
                    ),
                    dont_collide_with_any: props.dont_collide_with_any,
                    dont_collide_with_fixed: props.dont_collide_with_fixed,
                });
            }
            // The post's dynamic body (A after the swap) collides with nothing
            // (0xA6A290 clears shape +0x15) and its body +0x3FC is FLT_MAX
            // (0xA692F0).
            for &k in &posts {
                let piece = &mut pieces[joints[k].a];
                piece.shapes.clear();
                piece.limit = f32::MAX;
            }
            for (spec, o) in pieces.iter_mut().zip(overrides) {
                let Some((_, id)) = o else { continue };
                let body = parameters.body(&id)?;
                // 0xB11520 after the shape sums: mass and inertia blend
                // towards a sphere of `sphericalmass` and `sphericalradius`.
                let s = body.sphericalise;
                if s > 0. {
                    let sphere = body.spherical_radius * body.spherical_radius
                        * body.spherical_mass
                        * f32::from_bits(0x3ecc_cccd);
                    for i in &mut spec.inertia {
                        *i += (sphere - *i) * s;
                    }
                    spec.mass = (body.spherical_mass - spec.mass) * s + spec.mass;
                }
                spec.body = body;
            }
            let intact = boxes.get(&index).cloned().unwrap_or_default();
            if intact.is_empty() {
                // No solid intact route shape (only phantom ones): the
                // template stays unported (static).
                *catalog.unported.entry(template).or_default() += 1;
                continue;
            }
            if limits.len() != intact.len() {
                return Err("breakable shape and box counts differ".into());
            }
            catalog.breakables.push(Breakable {
                entity: index,
                template,
                placement: e.transform,
                intact,
                limits,
                threshold,
                explosion,
                damaged: damaged.get(&index).cloned().unwrap_or_default(),
                standing: (0..pieces.len())
                    .map(|k| standing.get(&(index, k)).cloned().unwrap_or_default())
                    .collect(),
                pieces,
                bodies: behaviour
                    .added
                    .iter()
                    .map(|a| String::from_utf8_lossy(a.body).into_owned())
                    .collect(),
                static_pieces,
                joints,
                links: Vec::new(),
                posts,
            });
        }
        // The held links a `link<index>` constraint uses, to ported primaries.
        let by_entity: BTreeMap<usize, usize> = (catalog.breakables.iter().enumerate())
            .map(|(i, b)| (b.entity, i))
            .collect();
        for i in 0..catalog.breakables.len() {
            let mut links = Vec::new();
            for l in &all[catalog.breakables[i].entity].entity_links {
                let Some(index) = l.index else { continue };
                if !catalog.breakables[i].joints.iter().any(|j| j.link == Some(index)) {
                    continue;
                }
                let Some(&primary) = ids.get(l.primary).and_then(|p| by_entity.get(p)) else {
                    continue;
                };
                for body in &l.bodies {
                    let names = &catalog.breakables[primary].bodies;
                    if let Some(piece) = names.iter().position(|b| b.as_bytes() == *body) {
                        links.push(LinkSpec {
                            primary,
                            index,
                            piece,
                        });
                    }
                }
            }
            catalog.breakables[i].links = links;
        }
        Ok(catalog)
    }
}

/// 0x7CDCD0 explosion scatter: the new body gains a seeded fraction of `e`
/// plus a perpendicular random component of a quarter of that magnitude. The
/// seed is the fractional part of |x|+|y|+|z|+|e| of the body position.
pub fn explosion_velocity(position: [f32; 3], e: [f32; 4]) -> [f32; 4] {
    let length = dot3(e, e).sqrt();
    if length <= 0. || !length.is_finite() {
        return [0.; 4];
    }
    let unit = e.map(|v| v / length);
    let hash = position[0].abs() + position[1].abs() + position[2].abs() + length;
    let fraction = hash - hash.trunc();
    let draw = |scale: u32, modulus: i64| {
        ((f32::from_bits(scale) * fraction) as i64).rem_euclid(modulus) as f32
    };
    let s = draw(0x4a8d78f0, 0x1948) * f32::from_bits(0x3922046e);
    let tau = f32::from_bits(0x40c90fd8);
    let theta = draw(0x4c7732e2, 0x14f7) * f32::from_bits(0x39435fec) * tau;
    let phi = draw(0x4b4a2bcd, 0xc54) * f32::from_bits(0x39a61fcc) * tau;
    let (sp, cp) = (phi.sim_sin(), phi.sim_cos());
    let r = [theta.sim_cos() * sp, theta.sim_sin() * sp, cp, 0.];
    let projection = dot3(r, unit);
    let magnitude = length * s * 0.25;
    std::array::from_fn(|k| (r[k] - projection * unit[k]) * magnitude + e[k] * s)
}

/// Ported B11F40 settings for a piece (0x7B8F40 field mapping; see research).
fn body_settings(spec: &PieceSpec, linear: [f32; 4], angular: [f32; 4]) -> [u32; 88] {
    let mut s = [0u32; 88];
    let b = &spec.body;
    set(&mut s, 0, spec.mass);
    for (i, value) in spec.inertia.iter().enumerate() {
        set(&mut s, 0x10 + 20 * i, *value);
    }
    set(&mut s, 0x4c, 1.);
    s[0x60 / 4] = 1;
    set(&mut s, 0x90, b.wake_up_force);
    set(&mut s, 0x94, b.wake_up_torque);
    set(&mut s, 0x98, b.linear_stationary);
    set(&mut s, 0x9c, b.angular_stationary);
    // turnOffTime (body +0x3B4): pieces and lost wheels sleep after this
    // long at rest (B0FE60, B24D70).
    set(&mut s, 0xa0, b.turn_off_time);
    for i in 0..3 {
        set(
            &mut s,
            0xa4 + 4 * i,
            finite_or_max(b.max_angular_velocity[i]),
        );
        set(&mut s, 0xb4 + 4 * i, b.angular_damping[i]);
        set(&mut s, 0xc0 + 4 * i, b.forward_air_resistance[i]);
        set(&mut s, 0xcc + 4 * i, b.backward_air_resistance[i]);
    }
    set(&mut s, 0xb0, finite_or_max(b.max_linear_speed));
    set(&mut s, 0xd8, b.linear_damping);
    set(&mut s, 0xdc, b.gravity_scale);
    set(&mut s, 0xe0, b.sphericalise);
    set(&mut s, 0xe4, b.spherical_mass);
    set(&mut s, 0xe8, b.spherical_radius);
    set(&mut s, 0xec, spec.limit);
    for r in 0..4 {
        for c in 0..4 {
            set(&mut s, 0xf0 + r * 16 + c * 4, spec.pose[r][c]);
        }
    }
    // Supplied pose and active; directional friction and angular scale off.
    s[0x130 / 4] = 0x0000_0101;
    for k in 0..3 {
        set(&mut s, 0x140 + 4 * k, angular[k]);
        set(&mut s, 0x150 + 4 * k, linear[k]);
    }
    s
}

type Properties = (f32, Matrix);

fn piece_body(
    spec: &PieceSpec,
    linear: [f32; 4],
    angular: [f32; 4],
) -> Result<(contact_groups::Body, Properties), Error> {
    let out = physical_constructor::initialize(&body_settings(spec, linear, angular), 0, 0)?;
    let mut body: contact_groups::Body = out.body[..0x424 / 4].try_into().unwrap();
    for o in [0x32c, 0x334, 0x338, 0x33c, 0x340] {
        body[o / 4] = 0;
    }
    body[0x334 / 4] = 0x1c0;
    let properties = (
        f(&body, 0x3f4),
        std::array::from_fn(|i| std::array::from_fn(|j| f(&body, 0x150 + 16 * i + 4 * j))),
    );
    Ok((body, properties))
}

impl PieceSpec {
    /// The detached wheel's debris body (9D9F80 for wheel parts 0x2A..0x31):
    /// a cylinder (9A8BB0) about local Y, at world `pose`, with the 0.02
    /// shell. `bounds_mass` is the capped mass of the node's bounding box:
    /// 9D9F80 scales the density to that cap and builds the shape from it, so
    /// the body weighs that density times the cylinder with its shell, and has
    /// that solid cylinder's inertia (measured: 17.52 kg for a 17.10 kg cap).
    /// 9D9F80's body words: angular damping 0.2, air resistance 0.01 x
    /// `bounds_mass`,
    /// no linear damping, stationary 0.1, no wake-up force, turn-off time 1,
    /// gravity scale 1, unbounded velocities.
    pub fn loose_wheel(
        radius: f32,
        height: f32,
        bounds_mass: f32,
        pose: Matrix,
    ) -> Result<Self, Error> {
        if ![radius, height, bounds_mass]
            .iter()
            .all(|v| v.is_finite() && *v > 0.)
        {
            return Err(Error("invalid loose wheel shape"));
        }
        let primitive = Primitive::Cylinder { radius, height };
        let shell = f32::from_bits(0x3ca3_d70a); // 0.02 (CB0934, 9A8BB0)
        let (r, h) = (radius + shell, height + 2. * shell);
        let mass = bounds_mass * (std::f32::consts::PI * r * r * h)
            / (4. * radius * radius * height);
        let side = mass * (3. * r * r + h * h) / 12.;
        let air = bounds_mass * f32::from_bits(0x3c23_d70a); // 0.01 (CB0DE4)
        let body = physparams::Body {
            sphericalise: 0.,
            spherical_radius: 1.,
            spherical_mass: 1.,
            max_angular_velocity: [f32::MAX; 3],
            max_linear_speed: f32::MAX,
            angular_damping: [f32::from_bits(0x3e4c_cccd); 3], // 0.2 (CB870C)
            linear_damping: 0.,
            forward_air_resistance: [air; 3],
            backward_air_resistance: [air; 3],
            linear_stationary: f32::from_bits(0x3dcc_cccd), // 0.1 (CAFCD4)
            angular_stationary: f32::from_bits(0x3dcc_cccd),
            wake_up_force: 0.,
            wake_up_torque: 0.,
            turn_off_time: 1.,
            gravity_scale: 1.,
        };
        Ok(Self {
            renderable: String::new(),
            anchor: String::new(),
            pose,
            mass,
            inertia: [side, mass * r * r * 0.5, side],
            body,
            limit: f32::MAX,
            // The lost wheel keeps its prism (FIDELITY_BACKLOG row 24).
            shapes: vec![PieceShape::new(
                primitive,
                shell,
                false,
                None,
            )?],
        })
    }

    /// A detached body panel's debris body (9D9F80 -> 9A87B0 for every part
    /// but the wheels): a box of full `size` (the inner box; the rounding
    /// `shell` grows it back to the node bounds), at world `pose`, with the
    /// given mass, a solid box's inertia over the node bounds and the lost
    /// wheel's body words but `angular_damping` (0.5 for the mirrors).
    pub fn loose_panel(
        size: [f32; 3],
        shell: f32,
        mass: f32,
        angular_damping: f32,
        pose: Matrix,
    ) -> Result<Self, Error> {
        if !size
            .iter()
            .chain([&shell, &mass])
            .all(|v| v.is_finite() && *v >= 0.)
            || mass <= 0.
        {
            return Err(Error("invalid loose panel shape"));
        }
        let mut spec = Self::loose_wheel(1., 1., mass, pose)?;
        spec.mass = mass;
        let primitive = Primitive::Box(size);
        let outer = size.map(|v| v + 2. * shell);
        let [x, y, z] = outer.map(|v| v * v);
        spec.shapes = vec![PieceShape::new(primitive, shell, false, None)?];
        spec.inertia = [
            mass * (y + z) / 12.,
            mass * (x + z) / 12.,
            mass * (x + y) / 12.,
        ];
        spec.body.angular_damping = [angular_damping; 3];
        Ok(spec)
    }

    /// The counterweighted boot (9D9F80): the box lies at `box_at` from the
    /// body's mass centre and the angular damping is 0.1.
    pub(crate) fn balance(&mut self, box_at: [f32; 3]) -> Result<(), Error> {
        let [x, y, z] = box_at;
        let local = [[1., 0., 0., 0.], [0., 1., 0., 0.], [0., 0., 1., 0.], [x, y, z, 1.]];
        for shape in &mut self.shapes {
            *shape = PieceShape::new(shape.primitive, shape.shell, shape.round, Some(local))?;
        }
        self.body.angular_damping = [0.1; 3];
        Ok(())
    }

    /// A rigid body without shapes (the armco posts of Istanbul Park, Le
    /// Mans and the Nürburgring): 0xB11520 finds no shape mass and keeps
    /// mass 1 and a unit inertia before sphericalising; it collides with
    /// nothing. Its pose is the entity placement [I: the subentity carries
    /// no transform].
    fn shapeless(renderable: String, anchor: String, pose: Matrix, body: physparams::Body) -> Result<Self, Error> {
        Ok(Self {
            renderable,
            anchor,
            pose,
            mass: 1.,
            inertia: [1.; 3],
            body,
            limit: DESCRIPTOR_EC,
            shapes: Vec::new(),
        })
    }

    /// Whether the piece has a collision shape.
    pub fn collides(&self) -> bool {
        !self.shapes.is_empty()
    }

    /// The first shape's primitive (a lost wheel's or panel's only shape).
    pub fn primitive(&self) -> Option<Primitive> {
        self.shapes.first().map(|s| s.primitive)
    }
}

impl PieceShape {
    fn new(primitive: Primitive, shell: f32, round: bool, local: Option<Matrix>) -> Result<Self, Error> {
        let (points, triangles) = hull(primitive);
        let hull = collision_mesh::build(&points, &triangles, 0)?;
        Ok(Self {
            primitive,
            shell,
            local,
            hull,
            reach: reach(&points),
            points,
            triangles,
            round,
        })
    }

    /// The shape's world pose for the body's world pose `body` (+0x1D0).
    pub fn pose(&self, body: &Matrix) -> Matrix {
        self.local.map_or(*body, |local| compose(&local, body))
    }

    /// The shape for the world, the cars and the road.
    pub fn collider(&self) -> convex_distance::Hull<'_> {
        match (self.round, self.primitive) {
            (true, Primitive::Cylinder { radius, height }) => convex_distance::Hull::Cylinder {
                radius,
                half_height: height * 0.5,
            },
            (true, Primitive::Sphere { radius }) => convex_distance::Hull::Sphere { radius },
            _ => convex_distance::Hull::Mesh(&self.hull),
        }
    }

    /// The box shape (kind 0) at world `pose` for AE8AD0 with the piece as
    /// the static side; `None` for round pieces and for a box that query
    /// refuses (a flat loose panel with a zero size), which keep the hull
    /// paths.
    fn block(&self, pose: &Matrix) -> Option<BoxShape> {
        let Primitive::Box(d) = self.primitive else {
            return None;
        };
        let half = d.map(|v| v * 0.5);
        (!self.round
            && half.iter().all(|h| h.is_finite() && *h > 0. && *h < 1e3)
            && (0. ..=1.).contains(&self.shell))
        .then_some(BoxShape {
            matrix: *pose,
            half,
            margin: self.shell,
        })
    }

    /// The round shape at world `pose`, for queries in which the piece is
    /// the static side (a car hull against it).
    fn round_shape(&self, pose: &Matrix) -> Option<RoundShape> {
        match (self.round, self.primitive) {
            (true, Primitive::Cylinder { radius, height }) => {
                Some(RoundShape::Cylinder(CylinderShape {
                    matrix: *pose,
                    radius,
                    half_height: height * 0.5,
                    margin: self.shell,
                }))
            }
            (true, Primitive::Sphere { radius }) => Some(RoundShape::Sphere(SphereShape {
                matrix: *pose,
                radius,
                margin: self.shell,
            })),
            _ => None,
        }
    }
}

/// [`PropWorld::pressed_down_at_spawn`] for one spec at its spawn pose;
/// `own` as in [`PropWorld::spec_and_own`].
fn spawn_pressed(
    spec: &PieceSpec,
    own: &[usize],
    track: &Track,
    surfaces: &Surfaces,
    directions: &convex_distance::ContactSettings,
) -> Result<Option<Pressed>, Error> {
    let p = pressing_at(spec, spec.pose, own, track, surfaces, directions)?;
    Ok(if p.road_down {
        Some(Pressed::Road)
    } else if p.entity_down {
        Some(Pressed::EntityBox)
    } else {
        None
    })
}

/// Road penetration above which a piece counts as driven into the ground
/// (soak diagnostics, AUTHORED; resting pieces show about 0.03 m).
const DEEP_ROAD: f32 = 0.1;

/// The world contacts of a piece hull at `pose` that press it down: a road
/// contact with a downward normal (y < −0.5), a downward contact from a route
/// entity or basic-entity box other than `own`, and whether any road contact
/// is deeper than [`DEEP_ROAD`].
fn pressing_at(
    spec: &PieceSpec,
    pose: Matrix,
    own: &[usize],
    track: &Track,
    surfaces: &Surfaces,
    directions: &convex_distance::ContactSettings,
) -> Result<Pressing, Error> {
    let mut pressing = Pressing::default();
    for shape in &spec.shapes {
        let query = convex_distance::ContactSettings {
            margin: shape.shell,
            directions: directions.directions,
        };
        let hits = track.body_contacts(
            shape.collider(),
            shape.pose(&pose),
            &query,
            PIECE_CONTACTS,
            grid_world::MAX_WORLD_CONTACTS,
            |code| surfaces.sheet(code),
        )?;
        let down = |h: &&crate::track::BodyContact| h.contact.normal[1] < -0.5;
        pressing.road |= hits.iter().any(|h| h.prop.is_none());
        pressing.road_down |= hits.iter().filter(down).any(|h| h.prop.is_none());
        pressing.entity_down |=
            (hits.iter().filter(down)).any(|h| h.prop.is_some_and(|i| !own.contains(&i)));
        pressing.deep_road |= hits
            .iter()
            .any(|h| h.prop.is_none() && h.contact.penetration > DEEP_ROAD);
    }
    Ok(pressing)
}

/// [`PropWorld::pressing_now`]: what presses a body at its current pose.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pressing {
    /// Any road chunk or boundary sheet contact.
    pub road: bool,
    pub road_down: bool,
    pub entity_down: bool,
    pub deep_road: bool,
}

/// What presses a body down at its spawn pose
/// ([`PropWorld::pressed_down_at_spawn`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pressed {
    /// A road chunk triangle or the boundary sheet.
    Road,
    /// A route entity box (armco, tyre wall, another stack).
    EntityBox,
    /// No road chunk under the body's xz: it left the collision ground,
    /// which the original shares [I] (grid-soak's expected loss (i)).
    NoGround,
    /// No road chunk under the body's xz at its last contact of any kind,
    /// where its free fall began: it left the collision ground there and
    /// drifted over road while falling (grid-soak's expected loss (i) at the
    /// fall start, coordinator's approval of 26 October 2026).
    NoGroundAtFall,
    /// Flew, touching nothing, from its last support over a point with no
    /// packed road triangle at all (a hole in the collision data), and was
    /// lost (grid-soak's expected loss (i) on the path, coordinator's
    /// approval of 27 October 2026).
    NoGroundOnPath,
    /// Its centre stood over no road chunk at a tick since its last support
    /// or its spawn, without having been below the road before: it left the
    /// collision ground over its edge, then drifted back under road while
    /// falling (grid-soak's expected loss (i) at the edge, row 445).
    NoGroundOffEdge,
    /// During the run, a downward route entity box contact in the same or
    /// the previous step as the body's first deep road contact: a body
    /// driven into the ground in one step (grid-soak's separate counter
    /// (ii); the open step-size family, docs/ROBUSTNESS_RESEARCH.md §9).
    EntityBoxInRun,
    /// Parked (status 2, B24DF0) while a deep road contact pressed it, then
    /// woken with no road contact since: the port's margin-based road
    /// contact cannot recover a body that deep (docs/FIDELITY_BACKLOG.md;
    /// parking freezes it there in the original too, F546).
    ParkedDeep,
}

/// A wheel a car lost (car +22E4 + `wheel`), the brake caliper that left
/// with it (`caliper`, loose_wheel::spawn_caliper), or a body panel it lost
/// (`panel`, loose_panel), as a dynamic body.
#[derive(Clone)]
pub struct LooseWheel {
    pub car: usize,
    pub wheel: usize,
    /// The detached body part (`loose_parts::PARTS`); `wheel` is unused then.
    pub panel: Option<&'static str>,
    /// Wheel record `wheel`'s caliper (node 0x33 + i), not the wheel.
    pub caliper: bool,
    pub spec: std::sync::Arc<PieceSpec>,
    pub body: usize,
    pub token: u32,
    /// Seconds this box part (`panel` or `caliper`) has been clear of every
    /// car while it still ignores the cars; `None` once it collides with
    /// them, and always for a wheel ([`PropWorld::release_from_cars`]).
    pub car_clear: Option<f32>,
    /// A loose part's joint to its car; `None` for detached debris.
    pub hinge: Option<HingeLink>,
    /// A body part's box centre at rest in the car's frame.
    pub local: [f32; 3],
}

impl LooseWheel {
    /// The frame the car would have if this part were at its place on it.
    pub fn frame(&self, bodies: &[contact_groups::Body]) -> Option<Matrix> {
        let mut frame = body_pose(bodies.get(self.body)?);
        frame[3] = std::array::from_fn(|c| {
            frame[3][c] - (0..3).map(|k| self.local[k] * frame[k][c]).sum::<f32>()
        });
        Some(frame)
    }
}

/// The joint of a loose (swinging) body part ([`crate::loose_hinge`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HingeLink {
    /// Index in the world's joint list.
    pub joint: usize,
    /// The joint's place on the car without dents (joint +0xF0), and the same
    /// place in the dents' coordinates.
    anchor: [f32; 4],
    pub rest: [f32; 3],
    pub follow: crate::loose_hinge::Follow,
    /// A lid the headwind lifts ([`PropWorld::lift_lids`]).
    pub wind: bool,
    /// What keeps it above the road ([`PropWorld::rest_on_road`]).
    pub ground: Option<crate::loose_hinge::Ground>,
}

/// A box part leaves with group 0x12 and collides with the cars once it has
/// been clear of them this long (9ED8E0, 1.0).
pub const CAR_RELEASE_SECONDS: f32 = 1.0;

/// One 9ED8E0 update of a box part's clear time: an overlap with a car
/// resets it, otherwise it grows by `dt`; `None` releases the part.
fn release_step(clear: f32, touching: bool, dt: f32) -> Option<f32> {
    if touching {
        Some(0.)
    } else if clear + dt >= CAR_RELEASE_SECONDS {
        None
    } else {
        Some(clear + dt)
    }
}

/// A body's centre matrix (+0x190), as the joints and 0xA69740 read it.
pub(crate) fn body_centre(body: &contact_groups::Body) -> Matrix {
    std::array::from_fn(|r| std::array::from_fn(|c| f(body, 0x190 + r * 16 + c * 4)))
}

/// Current world pose of a piece's shape (body published matrix).
pub fn body_pose(body: &contact_groups::Body) -> Matrix {
    std::array::from_fn(|r| std::array::from_fn(|c| f(body, 0x1d0 + r * 16 + c * 4)))
}

/// A piece hull in world space with its outward face planes.
struct Convex {
    points: Vec<[f32; 4]>,
    planes: Vec<([f32; 4], f32)>,
    centre: [f32; 4],
}

impl Convex {
    fn new(shape: &PieceShape, pose: &Matrix) -> Self {
        Self::build(&shape.points, &shape.triangles, pose)
    }
    fn build(local: &[[f32; 4]], triangles: &[[u32; 3]], pose: &Matrix) -> Self {
        let points: Vec<[f32; 4]> = local
            .iter()
            .map(|q| {
                let mut w = [0., 0., 0., 1.];
                for (j, value) in w.iter_mut().take(3).enumerate() {
                    *value = q[0] * pose[0][j] + q[1] * pose[1][j] + q[2] * pose[2][j] + pose[3][j];
                }
                w
            })
            .collect();
        let centre = [pose[3][0], pose[3][1], pose[3][2], 1.];
        let mut planes: Vec<([f32; 4], f32)> = Vec::new();
        for t in triangles {
            let [a, b, c] = t.map(|i| points[i as usize]);
            let ab = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            let ac = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
            let mut n = [
                ab[1] * ac[2] - ab[2] * ac[1],
                ab[2] * ac[0] - ab[0] * ac[2],
                ab[0] * ac[1] - ab[1] * ac[0],
                0.,
            ];
            let length = dot3(n, n).sqrt();
            if length <= 0. {
                continue;
            }
            n = n.map(|v| v / length);
            if dot3(
                n,
                [a[0] - centre[0], a[1] - centre[1], a[2] - centre[2], 0.],
            ) < 0.
            {
                n = n.map(|v| -v);
            }
            if planes.iter().any(|(m, _)| dot3(*m, n) > 0.9999) {
                continue;
            }
            planes.push((n, dot3(n, a)));
        }
        Self {
            points,
            planes,
            centre,
        }
    }
    fn extent(&self, axis: [f32; 4]) -> (f32, f32) {
        self.points
            .iter()
            .fold((f32::MAX, f32::MIN), |(lo, hi), p| {
                let d = dot3(*p, axis);
                (lo.min(d), hi.max(d))
            })
    }
    /// Inside every face plane not facing along `axis`, with tolerance.
    fn contains(&self, p: [f32; 4], axis: [f32; 4], tolerance: f32) -> bool {
        self.planes
            .iter()
            .filter(|(n, _)| dot3(*n, axis).abs() < 0.999)
            .all(|(n, d)| dot3(*n, p) <= d + tolerance)
    }
}

/// The largest distance of a world vertex of [`Convex::build`] from the centre.
fn hull_reach(local: &[[f32; 4]], pose: &Matrix) -> f32 {
    let reach = |q: &[f32; 4]| {
        let mut d = [0.; 4];
        for (j, value) in d.iter_mut().take(3).enumerate() {
            let w = q[0] * pose[0][j] + q[1] * pose[1][j] + q[2] * pose[2][j] + pose[3][j];
            *value = w - pose[3][j];
        }
        dot3(d, d).sqrt()
    };
    local.iter().map(reach).fold(0., f32::max)
}

/// Authored separating-axis contacts between two convex piece hulls (face
/// axes of both), for the pairs without a cylinder (box against box; a
/// sphere's inscribed icosahedron): the original's box/box AE8AD0 is not
/// ported for two moving boxes, and the triangle-soup pair query loses
/// stacked pieces once they overlap beyond the margin. Same convention as
/// the packed pair query: the normal pushes `a`, penetration includes the
/// margin.
fn convex_contacts(
    a: &Convex,
    b: &Convex,
    margin: f32,
    capacity: usize,
) -> Vec<grid_world::contact_manifold::Contact> {
    let mut best: Option<([f32; 4], f32)> = None;
    for (n, _) in a.planes.iter().chain(&b.planes) {
        let (a_low, a_high) = a.extent(*n);
        let (b_low, b_high) = b.extent(*n);
        let overlap = (b_high - a_low).min(a_high - b_low);
        if overlap < -margin {
            return Vec::new();
        }
        if best.is_none_or(|(_, o)| overlap < o) {
            best = Some((*n, overlap));
        }
    }
    let Some((mut n, _)) = best else {
        return Vec::new();
    };
    let towards = [
        a.centre[0] - b.centre[0],
        a.centre[1] - b.centre[1],
        a.centre[2] - b.centre[2],
        0.,
    ];
    if dot3(n, towards) < 0. {
        n = n.map(|v| -v);
    }
    let (a_low, _) = a.extent(n);
    let (_, b_high) = b.extent(n);
    let tolerance = margin + 0.01;
    let mut candidates: Vec<([f32; 4], f32)> = Vec::new();
    for p in &a.points {
        let depth = b_high - dot3(*p, n);
        if depth >= -margin && b.contains(*p, n, tolerance) {
            candidates.push((*p, depth));
        }
    }
    for q in &b.points {
        let depth = dot3(*q, n) - a_low;
        if depth >= -margin && a.contains(*q, n, tolerance) {
            candidates.push((*q, depth));
        }
    }
    candidates.sort_by(|x, y| y.1.total_cmp(&x.1));
    let mut chosen: Vec<([f32; 4], f32)> = Vec::new();
    for c in candidates {
        if chosen.len() == capacity {
            break;
        }
        if chosen.iter().all(|(p, _)| {
            let d = [p[0] - c.0[0], p[1] - c.0[1], p[2] - c.0[2], 0.];
            dot3(d, d) > 1e-4
        }) {
            chosen.push(c);
        }
    }
    chosen
        .into_iter()
        .map(|(point, depth)| grid_world::contact_manifold::Contact {
            point,
            normal: n,
            penetration: depth + margin,
            flipped: false,
        })
        .collect()
}

fn world_triangles(shape: &PieceShape, pose: &Matrix) -> Vec<[[f32; 3]; 3]> {
    let p: Vec<[f32; 3]> = shape
        .points
        .iter()
        .map(|q| {
            std::array::from_fn(|j| {
                q[0] * pose[0][j] + q[1] * pose[1][j] + q[2] * pose[2][j] + pose[3][j]
            })
        })
        .collect();
    shape.triangles
        .iter()
        .map(|t| t.map(|i| p[i as usize]))
        .collect()
}

/// The parking reference for a step (5C6B90 -> AD7D60 each frame): the
/// player car's physical body (the first car with byte +0x28 set; the
/// port's car 0), its published translation (A69630 copies the +0x1D0
/// matrix; row 3 is +0x200), at scale 1. Pieces park beyond 50 m of it
/// (+0x3FC 2500) and wake when it comes back within (AD6480).
pub fn park_reference(player: &contact_groups::Body) -> ([f32; 4], f32) {
    (std::array::from_fn(|k| f(player, 0x200 + 4 * k)), 1.)
}

/// Two-body contact record (MultiRuntime car-to-car layout).
fn pair_record(
    hit: &grid_world::contact_manifold::Contact,
    bodies: [usize; 2],
    tokens: [u32; 2],
) -> contact_groups::Contact {
    let mut c = [0; 32];
    c[1] = bodies[0] as u32 + 1;
    c[2] = bodies[1] as u32 + 1;
    c[0xc / 4] = 0x01000000;
    c[0x1c / 4] = u32::MAX;
    c[0x20 / 4] = u32::MAX;
    c[0x24 / 4] = 1;
    c[0x28 / 4] = tokens[0];
    c[0x2c / 4] = tokens[1];
    c[0x38 / 4] = hit.penetration.to_bits();
    c[0x3c / 4] = f32::MAX.to_bits();
    c[0x50 / 4..0x60 / 4].copy_from_slice(&hit.point.map(f32::to_bits));
    c[0x60 / 4..0x70 / 4].copy_from_slice(&hit.normal.map(f32::to_bits));
    c[0x70 / 4] = (u32::from(hit.flipped) << 8) | (1 << 24);
    c
}

/// Append a dynamic body to the active chain after its current tail (the
/// world double-buffers its active heads and tails by selector) with its own
/// shape token; returns its body index and token.
fn append(
    world: &mut grouped_physical_frame::Output,
    shapes: &mut Vec<contact_groups::Shape>,
    mut body: contact_groups::Body,
    properties: Properties,
) -> Result<(usize, u32), Error> {
    let selector = world.groups.world[5] as usize;
    if selector > 1 {
        return Err(Error("invalid physical world selector"));
    }
    let mut tail = world.groups.world[7 + selector] as usize;
    let mut guard = 0;
    while tail != 0 && world.groups.bodies[tail - 1][0x300 / 4] != 0 {
        tail = world.groups.bodies[tail - 1][0x300 / 4] as usize;
        guard += 1;
        if guard > world.groups.bodies.len() {
            return Err(Error("cyclic physical body chain"));
        }
    }
    if tail == 0 || world.groups.world[9 + selector] as usize != tail {
        return Err(Error("unsupported physical body chain"));
    }
    body[0x400 / 4] = world.groups.bodies[tail - 1][0x400 / 4];
    let id = world.groups.bodies.len() + 1;
    body[0x300 / 4] = 0;
    body[0x304 / 4] = tail as u32;
    world.groups.bodies[tail - 1][0x300 / 4] = id as u32;
    world.groups.bodies.push(body);
    world.groups.world[9 + selector] = id as u32;
    world.manager.properties.push(properties);
    world.manager.workspace.push([[0.; 4]; 2]);
    shapes.push(contact_groups::Shape {
        flag229: true,
        ..Default::default()
    });
    Ok((id - 1, shapes.len() as u32))
}

/// Rebuild body `index` from `spec`, awake and in its place in the world's
/// lists.
fn replace_body(
    world: &mut grouped_physical_frame::Output,
    index: usize,
    spec: &PieceSpec,
    linear: [f32; 4],
    angular: [f32; 4],
) -> Result<(), Error> {
    let (mut body, properties) = piece_body(spec, linear, angular)?;
    let old = world.groups.bodies.get_mut(index).ok_or(Error("missing loose part body"))?;
    // Its places in the world's lists: contacts, joints, group, dirty chain
    // (byte +0x412 marks membership) and active chain.
    for o in [
        0, 4, 8, 0xc, 0x10, 0x14, 0x18, 0x1c, 0x2f0, 0x2f4, 0x2fc, 0x300, 0x304, 0x308, 0x30c,
        0x318, 0x400, 0x404,
    ] {
        body[o / 4] = old[o / 4];
    }
    body[0x410 / 4] = body[0x410 / 4] & !0xff_0000 | old[0x410 / 4] & 0xff_0000;
    *old = body;
    world.manager.properties[index] = properties;
    Ok(())
}

/// Unbroken joint links, the bodies whose shapes carry the
/// `dontCollideWithAny` filter and each piece's entity.
struct Exclusion {
    links: BTreeMap<usize, Vec<usize>>,
    filtered: std::collections::BTreeSet<usize>,
    entity: BTreeMap<usize, usize>,
}

impl Exclusion {
    /// The bodies joined directly to `x`. For a car `y` this is all of
    /// [`Self::excluded`]: a car belongs to no entity.
    fn joined(&self, x: usize) -> &[usize] {
        self.links.get(&x).map_or(&[], Vec::as_slice)
    }

    /// B38D80 skips a pair an unbroken joint joins directly; the filter
    /// 0x7B62C0 on either body's shapes skips two pieces of the same entity
    /// joined through unbroken joints (0xAD68F0 walks them).
    fn excluded(&self, x: usize, y: usize) -> bool {
        let neighbours = |k: usize| self.links.get(&k).map_or(&[][..], Vec::as_slice);
        if neighbours(x).contains(&y) {
            return true;
        }
        if !self.filtered.contains(&x) && !self.filtered.contains(&y) {
            return false;
        }
        if !self.entity.contains_key(&x) || self.entity.get(&x) != self.entity.get(&y) {
            return false;
        }
        let mut seen = vec![x];
        let mut stack = vec![x];
        while let Some(k) = stack.pop() {
            for &next in neighbours(k) {
                if next == y {
                    return true;
                }
                if !seen.contains(&next) {
                    seen.push(next);
                    stack.push(next);
                }
            }
        }
        false
    }
}

/// What [`Exclusion::excluded`] reads about one body, looked up once for all
/// its pairs.
struct Excluded<'a> {
    body: usize,
    joined: &'a [usize],
    filtered: bool,
    entity: Option<usize>,
    /// The bodies that unbroken joints connect, by any way, share a number.
    group: Option<usize>,
}

impl Excluded<'_> {
    /// [`Exclusion::excluded`] of the two bodies.
    fn pair(&self, other: &Self) -> bool {
        self.joined.contains(&other.body)
            || (self.filtered || other.filtered)
                && self.entity.is_some()
                && self.entity == other.entity
                && self.group.is_some()
                && self.group == other.group
    }
}

impl Exclusion {
    /// [`Excluded`] of each of `bodies`.
    fn rows(&self, bodies: impl Iterator<Item = usize>) -> Vec<Excluded<'_>> {
        let mut groups: BTreeMap<usize, usize> = BTreeMap::new();
        // Only a filtered body's pair asks for the group.
        if !self.filtered.is_empty() {
            for &first in self.links.keys() {
                let mut stack = vec![first];
                while let Some(k) = stack.pop() {
                    if let std::collections::btree_map::Entry::Vacant(entry) = groups.entry(k) {
                        entry.insert(first);
                        stack.extend(self.joined(k));
                    }
                }
            }
        }
        bodies
            .map(|body| Excluded {
                body,
                joined: self.joined(body),
                filtered: self.filtered.contains(&body),
                entity: self.entity.get(&body).copied(),
                group: groups.get(&body).copied(),
            })
            .collect()
    }
}

/// Where the shapes of the pieces are, coordinate by coordinate, for the
/// search of the close pairs.
#[derive(Default)]
struct Spheres {
    centre: [Vec<f32>; 3],
    /// A cheap upper bound of each hull's reach.
    reach: Vec<f32>,
    shell: Vec<f32>,
}

impl Spheres {
    fn push(&mut self, centre: [f32; 4], reach: f32, shell: f32) {
        for (all, x) in self.centre.iter_mut().zip(centre) {
            all.push(x);
        }
        self.reach.push(reach);
        self.shell.push(shell);
    }

    /// The shapes after `k` that are not too far from it for a contact, in
    /// order: beyond sqrt(3) times the summed reach there is none (see the
    /// exact test in [`PropWorld::contacts`]).
    fn close(&self, k: usize) -> Vec<usize> {
        const N: usize = 8;
        let [x, y, z] = self.centre.each_ref().map(|c| c[k]);
        let (reach, shell) = (self.reach[k], self.shell[k]);
        let far = |cx: f32, cy: f32, cz: f32, r: f32, s: f32| {
            let d = [x - cx, y - cy, z - cz, 0.];
            // The two shapes' margins as one number, then the slack.
            let bound = reach + r + (shell + s) + 0.01;
            dot3(d, d) > 3. * bound * bound
        };
        let first = k + 1;
        let [cx, cy, cz] = self.centre.each_ref().map(|c| c[first..].as_chunks::<N>());
        let (r, s) = (self.reach[first..].as_chunks::<N>(), self.shell[first..].as_chunks::<N>());
        let mut close = Vec::new();
        for (block, r) in r.0.iter().enumerate() {
            let (cx, cy, cz, s) = (&cx.0[block], &cy.0[block], &cz.0[block], &s.0[block]);
            let skip: [bool; N] = std::array::from_fn(|i| far(cx[i], cy[i], cz[i], r[i], s[i]));
            if skip != [true; N] {
                close.extend((0..N).filter(|&i| !skip[i]).map(|i| first + block * N + i));
            }
        }
        let rest = first + r.0.len() * N;
        close.extend((0..r.1.len()).filter(|&i| !far(cx.1[i], cy.1[i], cz.1[i], r.1[i], s.1[i])).map(|i| rest + i));
        close
    }
}

/// A cheap upper bound of the points' distance from their centre.
fn reach(points: &[[f32; 4]]) -> f32 {
    let r = (points.iter())
        .map(|q| (q[0] * q[0] + q[1] * q[1] + q[2] * q[2]).sqrt())
        .fold(0f32, f32::max);
    r * 1.001 + 0.01
}

/// Bounds that hold a box of half size `half` at `pose` with its margin; the
/// slack covers rounding.
fn box_bounds(half: [f32; 3], pose: &Matrix, margin: f32) -> [[f32; 4]; 2] {
    let reach: [f32; 4] = std::array::from_fn(|j| {
        let r: f32 = (0..3).map(|i| (half[i] * pose[i][j]).abs()).sum();
        r * 1.001 + margin + 0.01
    });
    [std::array::from_fn(|j| pose[3][j] - reach[j]), std::array::from_fn(|j| pose[3][j] + reach[j])]
}

/// The cars' shapes at their poses, for the pieces' contacts.
struct PlacedCars {
    all: Vec<Result<crate::body_geometry::Placed, Error>>,
    /// Their lower and upper bounds, x, y and z; an error reaches everywhere.
    bounds: [[Vec<f32>; 3]; 2],
}

impl PlacedCars {
    fn new(cars: &[CarHull<'_>], bodies: &[contact_groups::Body]) -> Self {
        let all: Vec<_> = (cars.iter())
            .map(|car| car.geometry.placed(bodies.get(car.body).ok_or(Error("missing car body"))?))
            .collect();
        let side = |side: usize, none: f32| {
            std::array::from_fn(|j| all.iter().map(|p| p.as_ref().map_or(none, |p| p.bounds[side][j])).collect())
        };
        let bounds = [side(0, f32::NEG_INFINITY), side(1, f32::INFINITY)];
        Self { all, bounds }
    }

    /// The cars whose bounds are not clear of `other`, in order; all without
    /// it.
    fn near(&self, other: Option<&[[f32; 4]; 2]>) -> impl Iterator<Item = usize> {
        let [lo, hi] = &self.bounds;
        (0..self.all.len()).filter(move |&c| {
            other.is_none_or(|o| !(lo[0][c] > o[1][0]
                || hi[0][c] < o[0][0]
                || lo[1][c] > o[1][1]
                || hi[1][c] < o[0][1]
                || lo[2][c] > o[1][2]
                || hi[2][c] < o[0][2]))
        })
    }
}

/// The world a break writes into.
struct Make<'a> {
    world: &'a mut grouped_physical_frame::Output,
    shapes: &'a mut Vec<contact_groups::Shape>,
    tick: u64,
    /// The route boxes to switch, in order, and whether they collide then.
    switched: &'a mut Vec<(usize, bool)>,
}

/// The route boxes of a piece that may be left standing.
fn standing_boxes(entry: &Breakable, piece: usize) -> &[usize] {
    entry.standing.get(piece).map_or(&[], Vec::as_slice)
}

/// One car body for [`continuous_pairs`]: its geometry and body index,
/// whether it moved this step (a held or retired car keeps still) and
/// whether it is a ghost (no pairs with other cars).
pub struct PairCar<'a> {
    pub geometry: &'a BodyGeometry,
    pub body: usize,
    pub moving: bool,
    pub ghost: bool,
}

/// One shape of a body in [`continuous_pairs`].
#[derive(Clone, Copy)]
enum PairShape<'a> {
    Car(&'a BodyGeometry),
    Piece(&'a PieceShape),
}

impl<'a> PairShape<'a> {
    fn collider(self) -> convex_distance::Hull<'a> {
        match self {
            PairShape::Car(g) => convex_distance::Hull::Mesh(g.mesh()),
            PairShape::Piece(s) => s.collider(),
        }
    }
    fn shell(self) -> f32 {
        match self {
            PairShape::Car(g) => g.query().margin,
            PairShape::Piece(s) => s.shell,
        }
    }
    /// The shape's pose for its body at `pose` (a car's hull pose, a
    /// piece's body pose).
    fn pose(self, pose: &Matrix) -> Matrix {
        match self {
            PairShape::Car(_) => *pose,
            PairShape::Piece(s) => s.pose(pose),
        }
    }
}

/// The fixed side of a body pair: the shape as the ordinary pair test sees it
/// (a piece's box or round primitive, otherwise its hull; a car's hull).
enum PairFixed {
    Box(BoxShape),
    Round(RoundShape),
    Hull(grid_world::continuous::HullShape),
}

impl PairFixed {
    fn new(shape: PairShape<'_>, pose: Matrix) -> Self {
        match shape {
            PairShape::Car(g) => Self::Hull(grid_world::continuous::HullShape::new(g.mesh(), pose, g.query().margin)),
            PairShape::Piece(s) => match (s.round_shape(&pose), s.round, s.primitive) {
                (Some(round), ..) => Self::Round(round),
                (None, false, Primitive::Box(d)) => Self::Box(BoxShape {
                    matrix: pose,
                    half: d.map(|v| v * 0.5),
                    margin: s.shell,
                }),
                _ => Self::Hull(grid_world::continuous::HullShape::new(&s.hull, pose, s.shell)),
            },
        }
    }
    fn fixed(&self) -> grid_world::continuous::Fixed<'_> {
        match self {
            Self::Box(b) => grid_world::continuous::Fixed::Box(b),
            Self::Round(r) => grid_world::continuous::Fixed::Round(r),
            Self::Hull(h) => grid_world::continuous::Fixed::Hull(h),
        }
    }
}

/// One body in [`continuous_pairs`].
struct PairBody<'a> {
    body: usize,
    shapes: Vec<PairShape<'a>>,
    side: grid_world::continuous::PairSide,
    /// The pose at the step's start: a car's hull pose, a piece's body pose.
    start: Matrix,
    fast: bool,
    piece: bool,
}

/// The continuous stage between bodies, after the static sweeps
/// ([`body_geometry::continuous_cars`](crate::body_geometry::continuous_cars),
/// [`PropWorld::continuous`]) took `records` of the step's records: B15B70
/// pairs every fast body (one of its shapes moved more than 0.75 of its
/// radius) with every other body its broadphase meets, slow or fast, each
/// pair once, and B3A700 sweeps the pair through the B18E70 matrix (AE34B0
/// for two hulls): the first body moves by the pair's relative displacement
/// against the second at its start pose, and the hit moves both bodies back
/// along the normal by their inverse masses (the two-body response). A body
/// in no island (+0x400 = -1) or a car held still sweeps with no
/// displacement from where it stands. Every sweep reads the poses before any
/// body moves; the positions go to `responses` with the static ones. Ghost
/// cars make no pairs with other cars; jointed pieces that do not collide
/// make none either. Returns the records taken.
///
/// [I]: the broadphase is the bodies' swept bounds (start and end, with
/// their shells); the first body of a pair is the lower body index (the
/// B18E70 swap flag is clear for two hulls); the sweep starts from a cold
/// direction.
pub fn continuous_pairs(
    props: Option<&PropWorld>,
    cars: &[PairCar<'_>],
    bodies: &[contact_groups::Body],
    directions: &convex_distance::ContactSettings,
    mut records: usize,
    responses: &mut grid_world::continuous::Responses,
) -> Result<usize, Error> {
    use grid_world::continuous as cont;
    if records >= cont::MAX_RECORDS {
        return Ok(records);
    }
    let still = |body: &contact_groups::Body, moving: bool| {
        let (displacement, previous, ..) = cont::step(body);
        let asleep = body[0x400 / 4] == contact_groups::ASLEEP;
        let inverse_mass = f32::from_bits(body[0x3f4 / 4]);
        if moving && !asleep {
            cont::PairSide { inverse_mass, displacement, previous }
        } else {
            let mut at: [f32; 4] = std::array::from_fn(|j| previous[j] + displacement[j]);
            at[3] = previous[3];
            cont::PairSide { inverse_mass, displacement: [0.; 4], previous: at }
        }
    };
    let back = |end: Matrix, side: &cont::PairSide| {
        let mut start = end;
        for (v, d) in start[3].iter_mut().zip(side.displacement).take(3) {
            *v -= d;
        }
        start
    };
    let fast = |shapes: &[PairShape<'_>], side: &cont::PairSide| {
        side.displacement != [0.; 4]
            && (shapes.iter()).any(|s| cont::is_fast(cont::radius(s.collider()), side.displacement))
    };
    let mut all: Vec<PairBody<'_>> = Vec::new();
    for car in cars {
        let body = bodies.get(car.body).ok_or(Error("missing car body"))?;
        let side = still(body, car.moving);
        let shapes = vec![PairShape::Car(car.geometry)];
        all.push(PairBody {
            body: car.body,
            fast: fast(&shapes, &side),
            start: back(car.geometry.pose(body)?, &side),
            shapes,
            side,
            piece: false,
        });
    }
    let (parts, exclusion) = match props {
        Some(props) => {
            let (parts, exclusion) = props.pair_parts();
            (parts, Some(exclusion))
        }
        None => (Vec::new(), None),
    };
    for (spec, index) in parts {
        let body = bodies.get(index).ok_or(Error("missing prop piece body"))?;
        let side = still(body, true);
        let shapes: Vec<_> = spec.shapes.iter().map(PairShape::Piece).collect();
        all.push(PairBody {
            body: index,
            fast: fast(&shapes, &side),
            start: back(body_pose(body), &side),
            shapes,
            side,
            piece: true,
        });
    }
    if !all.iter().any(|b| b.fast) {
        return Ok(records);
    }
    all.sort_by_key(|b| b.body);
    let fast: Vec<usize> = (0..all.len()).filter(|&k| all[k].fast).collect();
    let ghost = |body: usize| cars.iter().any(|c| c.body == body && c.ghost);
    // Swept bounds on first use.
    let bounds: Vec<std::cell::OnceCell<Result<[[f32; 4]; 2], Error>>> =
        (0..all.len()).map(|_| std::cell::OnceCell::new()).collect();
    let bound = |k: usize| -> Result<[[f32; 4]; 2], Error> {
        bounds[k]
            .get_or_init(|| {
                let b = &all[k];
                let mut out = [[f32::MAX; 4], [f32::MIN; 4]];
                for shape in &b.shapes {
                    let start = shape.pose(&b.start);
                    let mut end = start;
                    for (v, d) in end[3].iter_mut().zip(b.side.displacement).take(3) {
                        *v += d;
                    }
                    for pose in [start, end] {
                        let w = shape.collider().world_bounds(pose, shape.shell())?;
                        for j in 0..3 {
                            out[0][j] = out[0][j].min(w[0][j]);
                            out[1][j] = out[1][j].max(w[1][j]);
                        }
                    }
                }
                Ok(out)
            })
            .clone()
    };
    for a in 0..all.len() {
        let others: Vec<usize> = if all[a].fast {
            (a + 1..all.len()).collect()
        } else {
            fast.iter().copied().filter(|&b| b > a).collect()
        };
        for b in others {
            let (first, second) = (&all[a], &all[b]);
            if first.body == second.body
                || (!first.piece && !second.piece && (ghost(first.body) || ghost(second.body)))
            {
                continue;
            }
            let (x, y) = (bound(a)?, bound(b)?);
            if (0..3).any(|j| x[1][j] < y[0][j] || y[1][j] < x[0][j]) {
                continue;
            }
            if first.piece
                && second.piece
                && exclusion.as_ref().is_some_and(|e| e.excluded(first.body, second.body))
            {
                continue;
            }
            for &shape in &first.shapes {
                let query = convex_distance::ContactSettings {
                    margin: shape.shell(),
                    directions: directions.directions,
                };
                let start = shape.pose(&first.start);
                for &other in &second.shapes {
                    if records >= cont::MAX_RECORDS {
                        return Ok(records);
                    }
                    let fixed = PairFixed::new(other, other.pose(&second.start));
                    let mut direction = [0.; 4];
                    let Some(hit) = cont::sweep_pair(
                        shape.collider(),
                        start,
                        first.side.displacement,
                        fixed.fixed(),
                        second.side.displacement,
                        &query,
                        &mut direction,
                    )?
                    else {
                        continue;
                    };
                    records += 1;
                    if let Some([p, q]) = cont::response_pair(&hit, first.side, second.side) {
                        responses.add(first.body, p);
                        responses.add(second.body, q);
                    }
                }
            }
        }
    }
    Ok(records)
}

/// The first wheel box among a car's shapes: after any number of slabs, so
/// that a pair keeps its direction when the body changes its shape.
const WHEELS_FROM: usize = 16;

/// A car hull taking part in piece contacts.
pub struct CarHull<'a> {
    pub geometry: &'a BodyGeometry,
    pub body: usize,
    pub token: u32,
    /// Which of the car's shapes this is; the boxes round the wheels count
    /// from [`WHEELS_FROM`].
    pub part: usize,
}

impl<'a> CarHull<'a> {
    /// A car's shapes as they are now ([`BodyGeometry::parts`]).
    pub fn parts(geometry: &'a BodyGeometry, body: usize, token: u32) -> impl Iterator<Item = Self> {
        let hull = move |(part, geometry)| Self { geometry, body, token, part };
        geometry.parts().iter().enumerate().map(hull)
    }

    /// The boxes round the car's wheels, if it has any.
    pub fn wheels(boxes: Option<&'a crate::wheel_boxes::Boxes>, body: usize, token: u32) -> impl Iterator<Item = Self> {
        let hull = move |(part, geometry)| Self { geometry, body, token, part: WHEELS_FROM + part };
        boxes.map_or(&[][..], |boxes| boxes.parts()).iter().enumerate().map(hull)
    }
}

/// A solved contact as a hit, without the placeholders the handler ignores
/// (`body_impacts::collect`).
fn hit(c: &contact_groups::Contact, car: usize, prop: usize) -> Option<PropHit> {
    let impact = f(c, 0x3c);
    (impact.is_finite() && impact != f32::MAX).then(|| PropHit {
        car,
        prop,
        point: std::array::from_fn(|k| f(c, 0x50 + 4 * k)),
        impact,
    })
}

impl PropWorld {
    pub fn new(catalog: Catalog) -> Self {
        let mut by_box = BTreeMap::new();
        for (i, b) in catalog.breakables.iter().enumerate() {
            for &k in &b.intact {
                by_box.insert(k, i);
            }
        }
        Self {
            broken: vec![false; catalog.breakables.len()],
            catalog: std::sync::Arc::new(catalog),
            by_box: std::sync::Arc::new(by_box),
            pieces: Vec::new(),
            statics: Default::default(),
            joints: Vec::new(),
            posts: Vec::new(),
            post_touches: Vec::new(),
            events: Vec::new(),
            pending: Vec::new(),
            base_slots: None,
            lost: BTreeMap::new(),
            pinned: Default::default(),
            wheels: Vec::new(),
            depth_memo: Default::default(),
            hits: Vec::new(),
            post_hits: Vec::new(),
            uproots: Vec::new(),
            rides: Vec::new(),
            first_break: 0,
        }
    }

    /// This world with an empty road-depth memo (tests: memo against casts).
    #[cfg(test)]
    pub(crate) fn without_depth_memo(&self) -> Self {
        Self {
            depth_memo: Default::default(),
            ..self.clone()
        }
    }

    /// The breaks of the last step.
    pub fn new_breaks(&self) -> &[BreakEvent] {
        self.events.get(self.first_break..).unwrap_or_default()
    }

    /// Whether any dynamic body (piece or wheel) is live.
    pub fn has_bodies(&self) -> bool {
        !self.pieces.is_empty() || !self.wheels.is_empty()
    }

    /// Every live body as (spec, world body, shape token): pieces, then wheels.
    fn parts(&self) -> Vec<(&PieceSpec, usize, u32)> {
        self.pieces
            .iter()
            .filter(|p| self.catalog.breakables[p.breakable].pieces[p.spec].collides())
            .map(|p| {
                (
                    &self.catalog.breakables[p.breakable].pieces[p.spec],
                    p.body,
                    p.token,
                )
            })
            .chain(self.live_wheels().map(|w| (&*w.spec, w.body, w.token)))
            .filter(|p| !self.pinned.contains(&p.1))
            .collect()
    }

    /// The lost wheels and parts that collide: not one that still hangs on
    /// its car (9A87B0 clears its shape's byte +0x15).
    fn live_wheels(&self) -> impl Iterator<Item = &LooseWheel> {
        self.wheels.iter().filter(|w| w.hinge.is_none())
    }

    /// The world bodies that make contacts: every live piece and wheel that
    /// has a shape and is not pinned.
    pub fn colliding(&self) -> Vec<usize> {
        self.parts().into_iter().map(|p| p.1).collect()
    }

    /// The bodies a failed shared step can come from: the colliding ones and
    /// the hanging parts, whose joints are solved too.
    pub fn suspects(&self) -> Vec<usize> {
        let hanging = self.wheels.iter().filter(|w| w.hinge.is_some());
        let mut bodies = self.colliding();
        bodies.extend(hanging.map(|w| w.body).filter(|b| !self.pinned.contains(b)));
        bodies
    }

    /// AUTHORED (docs/RUNTIME_LIMITS_AUDIT.md S3): keep `which` at their pose
    /// in `bodies`, at rest and without contacts, until the next reset. The
    /// shared world does this to the bodies a failed step comes from; the
    /// part stays in the world and is drawn where it was. A loose part's
    /// joint breaks, so it no longer holds its car.
    pub fn pin(
        &mut self,
        which: &[usize],
        bodies: &[contact_groups::Body],
        joints: &mut [contact_groups::WorldJoint],
    ) {
        for &index in which {
            let Some(body) = bodies.get(index) else {
                continue;
            };
            let hinge = self.wheels.iter().find(|w| w.body == index).and_then(|w| w.hinge);
            if let Some(joint) = hinge.and_then(|h| joints.get_mut(h.joint)) {
                set_byte(&mut joint.joint.words, 0x48, 1);
            }
            let mut kinematics: [u32; KINEMATICS.end - KINEMATICS.start] =
                body[KINEMATICS].try_into().unwrap();
            kinematics[(0x210 - 0x1c0) / 4..].fill(0);
            self.lost.entry(index).or_insert(kinematics);
            self.pinned.insert(index);
        }
    }

    /// The bodies of the box parts that still ignore the cars (group 0x12,
    /// 9ED8E0). By body: a pinned part is missing from [`Self::parts`].
    fn ignores_cars(&self) -> std::collections::BTreeSet<usize> {
        self.wheels.iter().filter(|w| w.car_clear.is_some()).map(|w| w.body).collect()
    }

    /// The pinned bodies ([`Self::pin`]).
    pub fn pinned(&self) -> impl Iterator<Item = usize> + '_ {
        self.pinned.iter().copied()
    }

    /// The original's release of debris from the cars (9ED8E0, in the car's
    /// scene update): a detached box part (9A87B0 state 4: a panel or a
    /// caliper) starts in group 0x12, which the group table (7B5200, B15540)
    /// keeps from colliding with every car layer (5, 0x14, 0x16 to 0x18). Each
    /// update the broadphase overlaps of the part (A71DF0, B390E0) are read:
    /// one with a car layer resets its clear time, otherwise the time grows by
    /// the step, and at [`CAR_RELEASE_SECONDS`] the group is cleared (A6A2D0
    /// 0x20) for good. A lost wheel (9A8BB0) has no group and collides with the
    /// cars at once. The port's overlap is the part shapes' bounds against
    /// each car hull's bounds after the committed step, which are the poses
    /// the next step starts from. Call after each committed step.
    pub fn release_from_cars(
        &mut self,
        bodies: &[contact_groups::Body],
        cars: &[CarHull<'_>],
        dt: f32,
    ) -> Result<(), Error> {
        if self.wheels.iter().all(|w| w.car_clear.is_none()) {
            return Ok(());
        }
        let mut hulls = Vec::with_capacity(cars.len());
        for car in cars {
            let body = bodies.get(car.body).ok_or(Error("missing car body"))?;
            hulls.push(car.geometry.placed(body)?.bounds);
        }
        for wheel in &mut self.wheels {
            let Some(clear) = wheel.car_clear else {
                continue;
            };
            let body = bodies.get(wheel.body).ok_or(Error("missing loose part body"))?;
            let pose = body_pose(body);
            let mut lo = [f32::INFINITY; 3];
            let mut hi = [f32::NEG_INFINITY; 3];
            for shape in &wheel.spec.shapes {
                let at = shape.pose(&pose);
                for q in &shape.points {
                    for j in 0..3 {
                        let v = q[0] * at[0][j] + q[1] * at[1][j] + q[2] * at[2][j] + at[3][j];
                        lo[j] = lo[j].min(v - shape.shell);
                        hi[j] = hi[j].max(v + shape.shell);
                    }
                }
            }
            let touching = hulls
                .iter()
                .any(|b| (0..3).all(|j| lo[j] <= b[1][j] && hi[j] >= b[0][j]));
            wheel.car_clear = release_step(clear, touching, dt);
        }
        Ok(())
    }

    /// Hold every piece that has fallen more than [`LOST_DEPTH`] below
    /// `floor` (the lowest road chunk bound): it keeps its position with zero
    /// velocity from then on. The original lets such a piece fall forever,
    /// harmlessly, as nothing there bounds coordinates; the port's 1e5
    /// coordinate domain (`Mesh::world_bounds`) would instead stop the whole
    /// world about 150 s later (F318 R06). The bodies already held stay so,
    /// also the one of a door that latched ([`Self::latch`]), which is no
    /// part of the world's lists any more. Call after each committed step.
    pub fn hold_lost(&mut self, bodies: &mut [contact_groups::Body], floor: f32) {
        let indices: Vec<usize> = (self.pieces.iter().map(|p| p.body))
            .chain(self.wheels.iter().filter(|w| w.hinge.is_none()).map(|w| w.body))
            .chain(self.lost.keys().copied())
            .collect();
        for index in indices {
            let Some(body) = bodies.get_mut(index) else {
                continue;
            };
            let held = self.lost.entry(index);
            let held = match held {
                std::collections::btree_map::Entry::Occupied(e) => e.into_mut(),
                std::collections::btree_map::Entry::Vacant(e) => {
                    if f(body, 0x1d0 + 52) >= floor - LOST_DEPTH {
                        continue;
                    }
                    let mut kinematics: [u32; KINEMATICS.end - KINEMATICS.start] =
                        body[KINEMATICS].try_into().unwrap();
                    kinematics[(0x210 - 0x1c0) / 4..].fill(0);
                    e.insert(kinematics)
                }
            };
            body[KINEMATICS].copy_from_slice(held);
        }
    }

    /// The narrow phase's pair exclusion (see [`Exclusion::excluded`]) for
    /// the joint states after the last committed step.
    fn exclusion(&self) -> Exclusion {
        let mut links: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for j in self.joints.iter().filter(|j| !j.broken) {
            let Some(b) = j.b else { continue };
            links.entry(j.a).or_default().push(b);
            links.entry(b).or_default().push(j.a);
        }
        Exclusion {
            links,
            filtered: (self.joints.iter())
                .filter(|j| j.dont_collide_with_any)
                .flat_map(|j| std::iter::once(j.a).chain(j.b))
                .collect(),
            entity: self.pieces.iter().map(|p| (p.body, p.breakable)).collect(),
        }
    }

    /// Whether world body `body` collides: false only for a live piece
    /// without a collision shape.
    pub fn collides(&self, body: usize) -> bool {
        (self.pieces.iter().find(|p| p.body == body))
            .is_none_or(|p| self.catalog.breakables[p.breakable].pieces[p.spec].collides())
    }

    /// Diagnostic (owner's derby report of 23 October 2026, tyres sinking
    /// into the road): for every live piece and lost wheel, how far the
    /// lowest point of its collision hull (shell excluded) lies below the
    /// packed track surface under its centre, from a cast starting 5 cm
    /// above the centre (a higher start hits the ledges of walls a piece
    /// leans on). Positive is below the road; pieces with no road under
    /// them are skipped.
    pub fn road_depths(&self, track: &Track, bodies: &[contact_groups::Body]) -> Vec<RoadDepth> {
        self.depths(track, bodies, false, false)
    }

    /// [`Self::road_depths`], with `parallel` in one run of pieces per
    /// compute thread (F568). Each cast is vertical, so the rectangle-cull
    /// cache's plane order cannot change a result and a cache per piece gives
    /// the same depths as one shared cache. With `stepped`, `bodies` have just
    /// taken a step, and the cast of one whose centre went down through the
    /// road in it starts above that road ([`crossed_road`]).
    fn depths(
        &self,
        track: &Track,
        bodies: &[contact_groups::Body],
        parallel: bool,
        stepped: bool,
    ) -> Vec<RoadDepth> {
        let parts = self.parts();
        // Memo keys of `parts` (pieces, then lost wheels, which are not kept).
        let keys: Vec<Option<(usize, usize)>> = self
            .pieces
            .iter()
            .filter(|p| self.catalog.breakables[p.breakable].pieces[p.spec].collides())
            .map(|p| (p.body, Some((p.breakable, p.spec))))
            .chain(self.live_wheels().map(|w| (w.body, None)))
            .filter(|k| !self.pinned.contains(&k.0))
            .map(|k| k.1)
            .collect();
        let asleep = |b: &contact_groups::Body| f(b, 0x400).to_bits() == contact_groups::ASLEEP;
        let pose_bits =
            |b: &contact_groups::Body| -> [u32; 16] { std::array::from_fn(|i| b[0x1d0 / 4 + i]) };
        // (depth, ground) per part once known; None for a missing body.
        let mut casts: Vec<Option<Option<(f32, f32)>>> = vec![None; parts.len()];
        let mut todo = Vec::new();
        {
            let mut memo = self.depth_memo.lock().unwrap_or_else(|e| e.into_inner());
            if !memo.road.as_ref().is_some_and(|r| r.is(track)) {
                memo.road = Some(track.road());
                memo.entries.clear();
            }
            for (k, &(_, body, _)) in parts.iter().enumerate() {
                let Some(b) = bodies.get(body) else {
                    continue;
                };
                if let Some(key) = keys[k]
                    && asleep(b)
                    && let Some(&(kept, pose, cast)) = memo.entries.get(&body)
                    && kept == key
                    && pose == pose_bits(b)
                {
                    casts[k] = Some(cast);
                    continue;
                }
                todo.push(k);
            }
        }
        let runs = if parallel && todo.len() >= PARALLEL_PIECES {
            crate::parallel::threads().min(todo.len())
        } else {
            1
        };
        let per_run = todo.len().div_ceil(runs.max(1));
        let cast = |k: usize| {
            let (spec, body, _) = parts[k];
            let mut cache = grid_world::rectangle_cull::Cache::default();
            let body_pose = body_pose(&bodies[body]);
            let centre = body_pose[3];
            // The lowest point over the body's shapes.
            let lowest = spec.shapes.iter().try_fold(f32::MAX, |low, shape| {
                let pose = shape.pose(&body_pose);
                let y = pose[3][1];
                let l = match shape.collider() {
                    convex_distance::Hull::Cylinder { radius, half_height } => {
                        let a = pose[1][1].clamp(-1., 1.);
                        y - (half_height * a.abs() + radius * (1. - a * a).max(0.).sqrt())
                    }
                    convex_distance::Hull::Sphere { radius } => y - radius,
                    hull => hull.world_bounds(pose, 0.).ok()?[0][1],
                };
                Some(low.min(l))
            })?;
            let crossed = (stepped && !asleep(&bodies[body]))
                .then(|| crossed_road(track, &bodies[body], centre))
                .flatten();
            let top = crossed.map_or(centre[1], |road| road.max(centre[1]));
            let (start, end) = (top + ROAD_CAST_LIFT, centre[1] - 100.);
            let hit = track
                .query([centre[0], start, centre[2], 1.], [centre[0], end, centre[2], 1.], &mut cache)
                .ok()?
                .hit;
            let ground = match hit {
                Some(hit) => start + (end - start) * hit.contact.fraction,
                None if stepped && !asleep(&bodies[body]) => passed_ledge(track, &bodies[body], centre)?,
                None => return None,
            };
            Some((ground - lowest, ground))
        };
        let computed = crate::parallel::map(runs, runs > 1, |r| {
            todo[(r * per_run).min(todo.len())..((r + 1) * per_run).min(todo.len())]
                .iter()
                .map(|&k| (k, cast(k)))
                .collect::<Vec<_>>()
        });
        let mut memo = self.depth_memo.lock().unwrap_or_else(|e| e.into_inner());
        for (k, result) in computed.into_iter().flatten() {
            let body = parts[k].1;
            if let Some(key) = keys[k]
                && asleep(&bodies[body])
            {
                memo.entries
                    .insert(body, (key, pose_bits(&bodies[body]), result));
            }
            casts[k] = Some(result);
        }
        drop(memo);
        parts
            .iter()
            .zip(casts)
            .filter_map(|(&(_, body, _), cast)| {
                let (depth, ground) = cast??;
                let b = &bodies[body];
                let centre = body_pose(b)[3];
                Some(RoadDepth {
                    body,
                    depth,
                    centre: [centre[0], centre[1], centre[2]],
                    ground,
                    asleep: asleep(b),
                })
            })
            .collect()
    }

    /// AUTHORED (see [`SINK_TOLERANCE`]): lift every live piece and wheel
    /// that collides with fixed geometry and whose hull ends the step more than the tolerance below the road under
    /// its centre back to that tolerance, and stop it moving further down.
    /// This holds also when the step carried the centre itself through the
    /// road ([`crossed_road`]): a thin piece between others can be driven
    /// half a metre down at once, and the one-sided road then pushes it
    /// further down (F1725). A piece that the step carried under the open side
    /// of a kerb is lifted onto the kerb ([`passed_ledge`]).
    /// Call after each committed step, after [`Self::hold_lost`]. With
    /// `parallel` the depths come from the compute pool (same values).
    pub fn lift_sunk(
        &self,
        track: &Track,
        bodies: &mut [contact_groups::Body],
        parallel: bool,
    ) -> Result<(), Error> {
        for d in self.depths(track, bodies, parallel, true) {
            // A body that does not collide with fixed geometry (a joint's
            // `dontCollideWithFixedObjects`, 0xA69560) is meant to pass into
            // the road; the solver never pushes it out either (F817).
            if d.depth <= SINK_TOLERANCE
                || self.lost.contains_key(&d.body)
                // A loose part hangs on its car.
                || self.wheels.iter().any(|w| w.body == d.body && w.hinge.is_some())
                || byte(&bodies[d.body], COLLIDES_WITH_FIXED) == 0
            {
                continue;
            }
            let body = &mut bodies[d.body];
            let mut position: [f32; 4] = std::array::from_fn(|k| f(body, 0x1c0 + k * 4));
            position[1] += d.depth - SINK_TOLERANCE;
            grid_world::continuous::apply(body, position)?;
            // Linear velocity y (+0x224); +0x210 is the angular velocity.
            if f(body, 0x224) < 0. {
                set(body, 0x224, 0.);
            }
        }
        Ok(())
    }

    /// Whether world body `body` (a piece or a lost wheel) has been lost
    /// below the world and is held.
    pub fn is_lost(&self, body: usize) -> bool {
        self.lost.contains_key(&body)
    }

    /// Arm the intact breakable boxes: their threshold becomes the contact limit.
    pub fn arm(&self, track: &mut Track) -> Result<(), Error> {
        let props = track
            .props_mut()
            .ok_or(Error("dynamic props require route props"))?;
        let boxes = std::sync::Arc::make_mut(&mut props.boxes);
        let enabled = std::sync::Arc::make_mut(&mut props.enabled);
        for (i, b) in self.catalog.breakables.iter().enumerate() {
            for (&k, &(limit, _)) in b.intact.iter().zip(&b.limits) {
                let (Some(prop), Some(on)) = (boxes.get_mut(k), enabled.get_mut(k)) else {
                    return Err(Error("breakable prop box out of range"));
                };
                prop.limit = limit;
                *on = prop.contacts && !self.broken[i];
            }
            for &k in &b.damaged {
                let on = enabled
                    .get_mut(k)
                    .ok_or(Error("breakable prop box out of range"))?;
                *on = boxes[k].contacts && self.broken[i];
            }
            for (piece, k) in b.standing.iter().enumerate().flat_map(|(p, k)| k.iter().map(move |&k| (p, k))) {
                let on = enabled
                    .get_mut(k)
                    .ok_or(Error("breakable prop box out of range"))?;
                *on = boxes[k].contacts && self.statics.contains(&(i, piece));
            }
        }
        Ok(())
    }

    /// Fresh contacts of every live piece: track (packed road, boundary and
    /// enabled route props), other pieces and the given car hulls. None
    /// feeds break detection: only car contacts break route props.
    ///
    /// With `parallel`, each piece's contacts are generated on the compute
    /// pool and joined in piece order (F568). They equal the serial ones when
    /// the pool keeps [`POOL_SLACK`] spare slots after them: then no capacity
    /// limited any call. Otherwise, or on an error, the serial pass runs, so
    /// the result is always the serial result.
    #[allow(clippy::too_many_arguments)]
    pub fn contacts(
        &self,
        track: &Track,
        surfaces: &Surfaces,
        bodies: &[contact_groups::Body],
        cars: &[CarHull<'_>],
        directions: &convex_distance::ContactSettings,
        remaining: usize,
        parallel: bool,
        kept: &mut std::sync::Arc<PieceDirections>,
    ) -> Result<Vec<contact_groups::Contact>, Error> {
        let parts = self.parts();
        let exclusion = self.exclusion();
        let ignores = self.ignores_cars();
        let ignores_cars = |part: usize| ignores.contains(&parts[part].1);
        let poses = parts
            .iter()
            .map(|p| {
                bodies
                    .get(p.1)
                    .map(body_pose)
                    .ok_or(Error("missing prop piece body"))
            })
            .collect::<Result<Vec<_>, _>>()?;
        // One entry per collision shape (part index, shape, world pose): a
        // body with several shapes (0xB11520) collides through each, and its
        // own shapes never pair.
        let last = kept.clone();
        let last = &*last;
        let keys: Vec<ShapeKey> =
            parts.iter().flat_map(|p| (0..p.0.shapes.len()).map(move |s| (p.1, s))).collect();
        let shapes: Vec<(usize, &PieceShape, Matrix)> = (parts.iter().enumerate())
            .flat_map(|(k, p)| {
                let pose = poses[k];
                p.0.shapes.iter().map(move |s| (k, s, s.pose(&pose)))
            })
            .collect();
        // Pairs with static geometry need body byte +0x416 (B18300); an
        // asleep body makes no pair with static geometry or with another
        // asleep body (B18300 takes pairs only from the active list).
        let asleep = |body: usize| {
            bodies
                .get(body)
                .is_some_and(|b| b[0x400 / 4] == contact_groups::ASLEEP)
        };
        let sleeping: Vec<bool> = shapes.iter().map(|s| asleep(parts[s.0].1)).collect();
        let excluded = exclusion.rows(parts.iter().map(|p| p.1));
        // A cheap upper bound of each hull's reach, to skip far pairs before
        // building hulls: the hull's centre is its pose's translation and the
        // pose is rigid, so a world point lies |local point| from the centre;
        // the slack covers rounding. Skipping on it drops only pairs the exact
        // test below also drops, so the contacts are unchanged.
        let mut spheres = Spheres::default();
        for (_, shape, pose) in &shapes {
            spheres.push(pose[3], shape.reach, shape.shell);
        }
        let (spheres, loose) = (&spheres, &spheres.reach);
        // On first use: each world hull's largest centre-to-vertex reach, and
        // the hull with its planes, which few pairs need.
        let reaches: Vec<std::sync::OnceLock<f32>> =
            (0..shapes.len()).map(|_| std::sync::OnceLock::new()).collect();
        let reach = |k: usize| *reaches[k].get_or_init(|| hull_reach(&shapes[k].1.points, &shapes[k].2));
        let convexes: Vec<std::sync::OnceLock<Convex>> =
            (0..shapes.len()).map(|_| std::sync::OnceLock::new()).collect();
        let hull = |k: usize| convexes[k].get_or_init(|| Convex::new(shapes[k].1, &shapes[k].2));
        // Each car shape's pose and bounds; an error counts when a piece
        // comes to that car.
        let placed = PlacedCars::new(if shapes.is_empty() { &[] } else { cars }, bodies);
        let placed = &placed;
        // Shape `k`'s contacts with `room0` pool slots left before it.
        type Found = (
            Vec<contact_groups::Contact>,
            Option<crate::entity_geometry::PairDirections>,
            Vec<((ShapeKey, ShapeKey), [f32; 4])>,
            Vec<(ShapeKey, [f32; 4])>,
        );
        let piece = |k: usize, room0: usize| -> Result<Found, Error> {
            let (part, spec, pose) = shapes[k];
            let (_, piece_body, piece_token) = parts[part];
            let mut out = Vec::new();
            let mut pairs = Vec::new();
            let from = |a: ShapeKey, b: ShapeKey| last.pairs.get(&(a, b)).copied().unwrap_or_default();
            let query = convex_distance::ContactSettings {
                margin: spec.shell,
                directions: directions.directions,
            };
            let room = room0 - out.len();
            if room == 0 {
                return Ok((out, None, pairs, Vec::new()));
            }
            let fixed = bodies
                .get(piece_body)
                .is_some_and(|b| byte(b, COLLIDES_WITH_FIXED) != 0)
                && !asleep(piece_body);
            let mut boxes = if fixed { last.boxes.get(&keys[k]).cloned().unwrap_or_default() } else { Default::default() };
            let track_hits = if fixed {
                let sheet = |code| surfaces.sheet(code);
                track.body_contacts_cached(
                    spec.collider(),
                    pose,
                    &query,
                    PIECE_CONTACTS,
                    room,
                    sheet,
                    Some(&mut boxes),
                )?
            } else {
                Vec::new()
            };
            let tied = if track_hits.iter().any(|h| h.prop.is_some()) {
                self.tied_boxes(piece_body)
            } else {
                Vec::new()
            };
            for hit in track_hits {
                if hit.prop.is_some_and(|k| tied.contains(&k)) {
                    continue;
                }
                let mut c = [0; 32];
                c[1] = piece_body as u32 + 1;
                c[0xc / 4] = 0x01000000;
                c[0x1c / 4] = u32::MAX;
                c[0x20 / 4] = u32::MAX;
                c[0x24 / 4] = 1;
                c[0x28 / 4] = piece_token;
                c[0x2c / 4] = hit.shape + 1;
                c[0x38 / 4] = hit.contact.penetration.to_bits();
                // A piece and a route prop are both entity shapes (0x7C6350:
                // bytes 0x17 = 0, 0x228 = 0), so B0EE80 leaves their contact
                // limit at FLT_MAX and 0x7C46A0 never calls the break check
                // 0x7BDFD0 for them: pieces neither break intact stacks nor
                // pass through them at the threshold cap. Only a car shape
                // (car_box, byte 0x17 = 1) pairs with a prop's 0x18.
                c[0x3c / 4] = if hit.prop.is_some() { f32::MAX } else { hit.limit }.to_bits();
                c[0x50 / 4..0x60 / 4].copy_from_slice(&hit.contact.point.map(f32::to_bits));
                c[0x60 / 4..0x70 / 4].copy_from_slice(&hit.contact.normal.map(f32::to_bits));
                c[0x70 / 4] = (u32::from(hit.contact.flipped) << 8) | (1 << 24);
                out.push(c);
            }
            // An asleep piece pairs only with the awake pieces after it.
            for j in spheres.close(k) {
                let (other_part, other_spec, other_pose) = shapes[j];
                if other_part == part || (sleeping[k] && sleeping[j]) {
                    continue;
                }
                let (_, other_body, other_token) = parts[other_part];
                let room = room0 - out.len();
                if room == 0 {
                    break;
                }
                // B7F520 sums the two shape margins; the AUTHORED face-axis
                // test below keeps the larger one.
                let margin = spec.shell + other_spec.shell;
                // The hull centres are the poses' translations.
                let d = [
                    pose[3][0] - other_pose[3][0],
                    pose[3][1] - other_pose[3][1],
                    pose[3][2] - other_pose[3][2],
                    0.,
                ];
                // Each hull's face normals hold an orthonormal triple (box
                // faces; prism cap and radials 90 degrees apart), so beyond
                // sqrt(3) x the summed reach one of them already separates
                // the pair and the face-axis test returns nothing.
                let reach = reach(k) + reach(j) + margin + 0.01;
                if dot3(d, d) > 3. * reach * reach {
                    continue;
                }
                if excluded[part].pair(&excluded[other_part]) {
                    continue;
                }
                // A cylinder piece against a cylinder or box piece: AE8AD0
                // with the round support and AE2FA0's handlers (F549), the
                // cylinder as the moving side and the box with its B3D890
                // face; any piece against a box piece likewise (row 12); the
                // other pairs (prisms and spheres not marked round) keep the
                // AUTHORED face-axis test.
                let capacity = room.min(PIECE_CONTACTS);
                let directions = directions.directions;
                let cylinder = |s: &PieceShape| {
                    matches!(s.collider(), convex_distance::Hull::Cylinder { .. })
                };
                let block = |s: &PieceShape, pose: &Matrix| s.block(pose);
                let (this, other) = (keys[k], keys[j]);
                let (hits, order) = if let (true, Some(shape @ RoundShape::Cylinder(_))) =
                    (cylinder(spec), other_spec.round_shape(&other_pose))
                {
                    let mut at = from(this, other);
                    let hits = round_contacts::pair_contacts_cached(
                        spec.collider(),
                        pose,
                        &shape,
                        &query,
                        capacity,
                        &mut at,
                    )?;
                    pairs.push(((this, other), at));
                    (hits, false)
                } else if let (true, Some(shape)) = (cylinder(spec), block(other_spec, &other_pose)) {
                    let mut at = from(this, other);
                    let hits = box_contacts::contacts_cached(
                        spec.collider(),
                        pose,
                        &shape,
                        &query,
                        capacity,
                        &mut at,
                    )?;
                    pairs.push(((this, other), at));
                    (hits, false)
                } else if let (Some(shape), true) = (block(spec, &pose), cylinder(other_spec)) {
                    let query = convex_distance::ContactSettings {
                        margin: other_spec.shell,
                        directions,
                    };
                    let mut at = from(other, this);
                    let hits = box_contacts::contacts_cached(
                        other_spec.collider(),
                        other_pose,
                        &shape,
                        &query,
                        capacity,
                        &mut at,
                    )?;
                    pairs.push(((other, this), at));
                    (hits, true)
                } else if let Some(shape) = block(other_spec, &other_pose) {
                    // A piece against a box piece: AE8AD0 with the box as the
                    // static side and its B3D890 face, margins summed.
                    let mut at = from(this, other);
                    let hits = box_contacts::contacts_cached(
                        spec.collider(),
                        pose,
                        &shape,
                        &query,
                        capacity,
                        &mut at,
                    )?;
                    pairs.push(((this, other), at));
                    (hits, false)
                } else if let Some(shape) = block(spec, &pose) {
                    let query = convex_distance::ContactSettings {
                        margin: other_spec.shell,
                        directions,
                    };
                    let mut at = from(other, this);
                    let hits = box_contacts::contacts_cached(
                        other_spec.collider(),
                        other_pose,
                        &shape,
                        &query,
                        capacity,
                        &mut at,
                    )?;
                    pairs.push(((other, this), at));
                    (hits, true)
                } else {
                    let margin = spec.shell.max(other_spec.shell);
                    (convex_contacts(hull(k), hull(j), margin, capacity), false)
                };
                // The normal pushes the first body: the moving cylinder.
                let (bodies, tokens) = if order {
                    ([other_body, piece_body], [other_token, piece_token])
                } else {
                    ([piece_body, other_body], [piece_token, other_token])
                };
                for hit in hits {
                    out.push(pair_record(&hit, bodies, tokens));
                }
            }
            // The cars. The piece's bounds are the same for all of them, so
            // one pass over the cars' bounds finds those that can touch it.
            let joined = excluded[part].joined;
            let before = last.cars.get(&keys[k]).map_or(&[][..], Vec::as_slice);
            let mut with_cars = Vec::new();
            let round = spec.round_shape(&pose);
            let boxed = if round.is_some() { None } else { spec.block(&pose) };
            let meets = round.is_some() || boxed.is_some() || (1..=4096).contains(&spec.triangles.len());
            if meets && !ignores_cars(part) && out.len() < room0 {
                let bounds = if let Some(shape) = &round {
                    crate::body_geometry::BodyGeometry::round_bounds(shape)
                } else if boxed.is_some() {
                    spec.collider().world_bounds(pose, spec.shell)
                } else {
                    // The hull's bounds lie within its reach of the centre:
                    // a car clear of that box is clear of the hull's bounds,
                    // where `car_contacts_hull` returns nothing.
                    Ok([pose[3].map(|c| c - loose[k]), pose[3].map(|c| c + loose[k])])
                };
                let mut world_hull = None;
                // The cars before this one had their turn when the room ran
                // out; the pairs after it are not met this time.
                let mut end = cars.len();
                for c in placed.near(bounds.as_ref().ok()) {
                    let car = &cars[c];
                    if joined.contains(&car.body) {
                        continue;
                    }
                    let at = placed.all[c].clone()?;
                    let bounds = bounds.clone()?;
                    let capacity = (room0 - out.len()).min(PIECE_CONTACTS);
                    let key = (car.body, car.part);
                    let mut direction = before.iter().find(|e| e.0 == key).map_or([0.; 4], |e| e.1);
                    let hits = if let Some(shape) = &round {
                        car.geometry.car_contacts_round_within(&at, shape, &bounds, capacity, &mut direction)?
                    } else if let Some(shape) = &boxed {
                        // A car against a box piece: AE8AD0 with the box as the
                        // static side, the car's and the piece's margins summed
                        // (row 12; BOX_CONTACTS.md).
                        car.geometry.car_contacts_box_within(&at, shape, &bounds, capacity, &mut direction)?
                    } else {
                        let hull = world_hull.get_or_insert_with(|| {
                            crate::body_geometry::WorldHull::new(&world_triangles(spec, &pose))
                        });
                        car.geometry.car_contacts_hull_at(&at, hull, capacity)?
                    };
                    if world_hull.is_none() {
                        with_cars.push((key, direction));
                    }
                    for hit in hits {
                        let mut c = pair_record(&hit, [car.body, piece_body], [car.token, piece_token]);
                        if car.part >= WHEELS_FROM {
                            c[0x30 / 4] = crate::wheel_boxes::MATERIAL;
                        }
                        out.push(c);
                    }
                    if out.len() == room0 {
                        end = c + 1;
                        break;
                    }
                }
                // A pair out of reach keeps the direction it has.
                for &(key, direction) in before {
                    if !with_cars.iter().any(|e| e.0 == key)
                        && !joined.contains(&key.0)
                        && cars[..end].iter().any(|car| (car.body, car.part) == key)
                    {
                        with_cars.push((key, direction));
                    }
                }
            }
            Ok((out, fixed.then_some(boxes), pairs, with_cars))
        };
        // The directions of this collection; pairs at rest keep theirs.
        let mut next = PieceDirections::default();
        let resting = |key: ShapeKey| asleep(key.0);
        next.boxes.extend(last.boxes.iter().filter(|e| resting(*e.0)).map(|(k, v)| (*k, v.clone())));
        next.pairs.reserve(last.pairs.len());
        next.pairs.extend(last.pairs.iter().filter(|(k, _)| resting(k.0) && resting(k.1)).map(|(k, v)| (*k, *v)));
        for (piece, cars) in last.cars.iter().filter(|e| resting(*e.0)) {
            let cars: Vec<_> = cars.iter().filter(|e| resting(e.0)).copied().collect();
            if !cars.is_empty() {
                next.cars.insert(*piece, cars);
            }
        }
        let mut keep = |k: usize, boxes: Option<_>, pairs: Vec<_>, cars: Vec<(ShapeKey, [f32; 4])>| {
            if let Some(boxes) = boxes {
                next.boxes.insert(keys[k], boxes);
            }
            next.pairs.extend(pairs.into_iter().filter(|p: &(_, [f32; 4])| p.1 != [0.; 4]));
            let mut cars = cars.into_iter().filter(|e| e.1 != [0.; 4]).peekable();
            if cars.peek().is_some() {
                let kept = next.cars.entry(keys[k]).or_default();
                for (key, direction) in cars {
                    match kept.iter_mut().find(|e| e.0 == key) {
                        Some(e) => e.1 = direction,
                        None => kept.push((key, direction)),
                    }
                }
                kept.sort_unstable_by_key(|e| e.0);
            }
        };
        if parallel && shapes.len() >= PARALLEL_PIECES && crate::parallel::threads() > 1 {
            let lists = crate::parallel::map(shapes.len(), true, |k| piece(k, remaining));
            let total = lists
                .iter()
                .try_fold(0usize, |n, l| l.as_ref().ok().map(|l| n + l.0.len()));
            if total.is_some_and(|n| n + POOL_SLACK <= remaining) {
                let mut out = Vec::with_capacity(total.unwrap_or(0));
                for (k, list) in lists.into_iter().enumerate() {
                    let (list, boxes, pairs, cars) = list?;
                    out.extend(list);
                    keep(k, boxes, pairs, cars);
                }
                *kept = std::sync::Arc::new(next);
                return Ok(out);
            }
        }
        let mut out = Vec::new();
        for k in 0..shapes.len() {
            let room0 = remaining - out.len();
            if room0 == 0 {
                break;
            }
            let (list, boxes, pairs, cars) = piece(k, room0)?;
            out.extend(list);
            keep(k, boxes, pairs, cars);
        }
        *kept = std::sync::Arc::new(next);
        Ok(out)
    }

    /// The original's continuous stage for the pieces and lost wheels
    /// (world phase 2, before the contacts; grid_world::continuous): a body
    /// that moved more than 0.75 of its hull radius this step is swept
    /// against the static shapes (road chunks, route props, boundary sheet),
    /// and the time-of-impact positions (B3A700) go to `responses`, which
    /// moves the bodies after every sweep (B10680/B14550). Returns the records
    /// taken so far. The car bodies are swept before
    /// (body_geometry::continuous_cars), which took `taken` of the step's
    /// records; the pairs between bodies follow ([`continuous_pairs`];
    /// docs/ROBUSTNESS_RESEARCH.md).
    ///
    /// With `parallel` (and more than one pool thread), the bodies' sweeps run at once first (a sweep reads
    /// only its own body and the static track, and no body is moved before
    /// every sweep is done when each part has its own body). The pass in
    /// part order then takes a body's early sweep only when the record cap
    /// could not have cut it: every query stops at its capacity and keeps
    /// the hits found before, so with fewer hits than the room left it is the
    /// same sweep. Otherwise, and on an error, it sweeps again here, so the
    /// result is the sequential one.
    #[allow(clippy::too_many_arguments)]
    pub fn continuous(
        &self,
        track: &Track,
        surfaces: &Surfaces,
        bodies: &[contact_groups::Body],
        directions: &convex_distance::ContactSettings,
        parallel: bool,
        taken: usize,
        responses: &mut grid_world::continuous::Responses,
    ) -> Result<usize, Error> {
        type Swept = Option<(Vec<grid_world::continuous::Hit>, [f32; 4], [f32; 4])>;
        // Whether a body is swept at all: B15B70 sweeps against the road
        // only with body byte +0x416, and only a fast body (one of its shapes
        // is; every shape of a fast body is swept [I: a several-shape body's
        // sweep set was not traced] and the responses are averaged as one
        // body).
        let swept = |spec: &PieceSpec, body: &contact_groups::Body| {
            byte(body, COLLIDES_WITH_FIXED) != 0 && {
                let (displacement, ..) = grid_world::continuous::step(body);
                (spec.shapes.iter()).any(|shape| {
                    grid_world::continuous::is_fast(grid_world::continuous::radius(shape.collider()), displacement)
                })
            }
        };
        // One body's hits, `records` taken this step before it; `None` when
        // it does not collide with fixed shapes or is not fast.
        let sweep = |spec: &PieceSpec, index: usize, body: &contact_groups::Body, records: usize| -> Result<Swept, Error> {
            if !swept(spec, body) {
                return Ok(None);
            }
            let (displacement, previous, start, end) = grid_world::continuous::step(body);
            let mut hits = Vec::new();
            let tied = self.tied_boxes(index);
            for shape in &spec.shapes {
                let query = convex_distance::ContactSettings {
                    margin: shape.shell,
                    directions: directions.directions,
                };
                let swept_hull =
                    grid_world::continuous::SweptHull::new(shape.collider(), shape.pose(&start), shape.pose(&end));
                let room = grid_world::continuous::MAX_RECORDS - records - hits.len();
                hits.extend(track.sweep_road(&swept_hull, &query, room, |code| {
                    surfaces.sheet(code)
                })?);
                // AE34B0: the route boxes and round primitives, too (B15B70
                // pairs a fast body with static shapes when +0x416 is set).
                let room = grid_world::continuous::MAX_RECORDS - records - hits.len();
                hits.extend(track.sweep_props(&swept_hull, &query, room, &tied)?);
                // AE3F20: the boundary sheet.
                let room = grid_world::continuous::MAX_RECORDS - records - hits.len();
                hits.extend(track.sweep_boundary(&swept_hull, &query, room, |code| {
                    surfaces.sheet(code)
                })?);
            }
            Ok(Some((hits, displacement, previous)))
        };
        let parts = self.parts();
        let own_bodies = {
            let mut indices: Vec<usize> = parts.iter().map(|p| p.1).collect();
            indices.sort_unstable();
            indices.windows(2).all(|w| w[0] != w[1])
        };
        // Only the bodies that are swept go to the pool (most pieces rest):
        // the others' sweeps are `None` in either pass. With each part on
        // its own body, no body is moved before every early sweep is taken,
        // so this pre-check equals the one in the pass below.
        let mut early: Vec<Option<Result<Swept, Error>>> = Vec::new();
        if parallel && own_bodies && crate::parallel::threads() > 1 {
            let fast: Vec<usize> = (0..parts.len())
                .filter(|&k| bodies.get(parts[k].1).is_some_and(|b| swept(parts[k].0, b)))
                .collect();
            if fast.len() > 1 {
                let shared: &[contact_groups::Body] = bodies;
                let results = crate::parallel::map(fast.len(), true, |j| {
                    let (spec, index, _) = parts[fast[j]];
                    sweep(spec, index, &shared[index], 0)
                });
                early.resize_with(parts.len(), || None);
                for (k, result) in fast.into_iter().zip(results) {
                    early[k] = Some(result);
                }
            }
        }
        let mut early = early.into_iter();
        let mut records = taken;
        if records >= grid_world::continuous::MAX_RECORDS {
            return Ok(records);
        }
        for &(spec, index, _) in &parts {
            let body = bodies.get(index).ok_or(Error("missing prop piece body"))?;
            let swept = match early.next().flatten() {
                Some(Ok(swept))
                    if swept.as_ref().is_none_or(|(hits, ..)| {
                        records + hits.len() < grid_world::continuous::MAX_RECORDS
                    }) =>
                {
                    swept
                }
                _ => sweep(spec, index, body, records)?,
            };
            let Some((hits, displacement, previous)) = swept else {
                continue;
            };
            records += hits.len();
            let inverse_mass = f32::from_bits(body[0x3f4 / 4]);
            for hit in &hits {
                if let Some(position) =
                    grid_world::continuous::response(hit, inverse_mass, displacement, previous)
                {
                    responses.add(index, position);
                }
            }
            if records == grid_world::continuous::MAX_RECORDS {
                break;
            }
        }
        Ok(records)
    }

    /// The collision shapes of the live collidable pieces and lost wheels
    /// with their body indices, and whether two bodies never collide.
    fn pair_parts(&self) -> (Vec<(&PieceSpec, usize)>, Exclusion) {
        let parts = self.parts().into_iter().map(|p| (p.0, p.1)).collect();
        (parts, self.exclusion())
    }

    /// Queue breaks from solved prop contacts: `recorded` holds the pool
    /// index of each fresh prop contact in `solved` (verified by point,
    /// normal and shapes before use).
    pub fn detect(
        &mut self,
        solved: &[contact_groups::Contact],
        recorded: &[(usize, PropContact)],
        bodies: &[contact_groups::Body],
    ) {
        self.hits.clear();
        self.post_hits.clear();
        self.uproots.clear();
        self.rides.clear();
        self.first_break = self.events.len();
        for (index, record) in recorded {
            let Some(c) = solved.get(*index).filter(|c| {
                c[0x50 / 4..0x70 / 4] == record.contact[0x50 / 4..0x70 / 4]
                    && c[0x28 / 4..0x30 / 4] == record.contact[0x28 / 4..0x30 / 4]
            }) else {
                continue;
            };
            self.hits.extend(hit(c, record.body, record.prop));
            let Some(&breakable) = self.by_box.get(&record.prop) else {
                continue;
            };
            let entry = &self.catalog.breakables[breakable];
            let Some(&(threshold, explosion)) = (entry.intact.iter())
                .position(|&k| k == record.prop)
                .and_then(|i| entry.limits.get(i))
            else {
                continue;
            };
            let force = f(c, 0x3c);
            if self.broken[breakable]
                || self.pending.iter().any(|p| p.0 == breakable)
                // NaN never breaks, as in the original comparison.
                || threshold.partial_cmp(&(force * BREAK_TOLERANCE))
                    .is_none_or(|o| o == std::cmp::Ordering::Greater)
            {
                continue;
            }
            // Other body's velocity projected on the contact normal (0x7BDFD0).
            let normal: [f32; 4] = std::array::from_fn(|k| f(c, 0x60 + 4 * k));
            let velocity: [f32; 4] = bodies
                .get(record.body)
                .map(|b| std::array::from_fn(|k| f(b, 0x220 + 4 * k)))
                .unwrap_or_default();
            let along = dot3(velocity, normal);
            let explosion = normal.map(|n| explosion * along * n);
            self.pending.push((breakable, explosion, force, along.abs()));
        }
    }

    /// `PredictiveWakeUp`, 0x7CA8F0: once per frame after the world step
    /// (0x5F0EE0) and before the queued breaks are applied. Only the player's
    /// car has the box (car +0xDD4, made while car +0x1554 is 0; 0x995900
    /// returns the first). While the car is faster than 15 m/s, every
    /// breakable prop the box touches breaks as if a contact had reached its
    /// threshold, but with a zero normal: the pieces get no explosion
    /// velocity, the break has no speed (so no sound of its own), and the car
    /// loses nothing on the intact prop. The pieces are then loose bodies
    /// before the car reaches them. A template that says
    /// `PredictiveWakeUp="off"` is left out; none in the installed game does.
    /// `before` is the car's body at the start of the frame.
    pub fn break_ahead(
        &mut self,
        track: &Track,
        geometry: &BodyGeometry,
        before: &contact_groups::Body,
        body: &contact_groups::Body,
        dt: f32,
    ) -> Result<(), Error> {
        let velocity: [f32; 4] = std::array::from_fn(|k| f(body, 0x220 + 4 * k));
        // NaN breaks nothing, as in the original comparison.
        if dot3(velocity, velocity).partial_cmp(&AHEAD_SPEED_SQUARED) != Some(std::cmp::Ordering::Greater) {
            return Ok(());
        }
        let (half, pose) = geometry.box_ahead(before, body, dt)?;
        // Most of the time no unbroken prop is near, and the box needs no hull.
        let breaks = |k: usize| self.by_box.get(&k).is_some_and(|&b| !self.broken[b]);
        if !track.prop_near(box_bounds(half, &pose, HULL_MARGIN), breaks) {
            return Ok(());
        }
        let shape = PieceShape::new(Primitive::Box(half.map(|h| h * 2.)), HULL_MARGIN, false, None)?;
        let query = convex_distance::ContactSettings {
            margin: HULL_MARGIN,
            directions: geometry.query().directions,
        };
        for k in track.touched_props(shape.collider(), pose, &query)? {
            let Some(&breakable) = self.by_box.get(&k) else { continue };
            let entry = &self.catalog.breakables[breakable];
            let limit = entry.intact.iter().position(|&b| b == k).and_then(|i| entry.limits.get(i));
            let Some(&(threshold, _)) = limit else { continue };
            if threshold == f32::MAX
                || self.broken[breakable]
                || self.pending.iter().any(|p| p.0 == breakable)
            {
                continue;
            }
            self.pending.push((breakable, [0.; 4], threshold, 0.));
        }
        Ok(())
    }

    pub fn has_pending(&self) -> bool {
        !self.pending.is_empty()
    }

    /// Queue a break at rest, as if a contact had saturated the threshold
    /// (tests and measurements).
    pub(crate) fn queue_break(&mut self, breakable: usize) {
        let threshold = self.catalog.breakables[breakable].threshold;
        self.pending.push((breakable, [0.; 4], threshold, 0.));
    }

    /// Apply queued breaks after the step: append the pieces as dynamic bodies
    /// and return the boxes the caller must [`Self::switch`] in every track.
    /// On failure the caller discards `world`/`shapes`.
    pub fn apply(
        &mut self,
        world: &mut grouped_physical_frame::Output,
        shapes: &mut Vec<contact_groups::Shape>,
        tick: u64,
    ) -> Result<Vec<(usize, bool)>, Error> {
        for j in &mut self.joints {
            let was = j.broken;
            let joint = world.groups.joints.get(j.world);
            j.broken = joint.is_none_or(|w| w.joint.byte(0x48) != 0);
            // 0x7C465C: the constraint-break message, for its body A.
            if j.broken && !was && joint.is_some() {
                self.uproots.push((j.breakable, j.a));
            }
        }
        if self.pending.is_empty() {
            return Ok(Vec::new());
        }
        self.base_slots.get_or_insert(world.groups.contacts.len());
        let mut switched = Vec::new();
        // 0x7D64B0: each queued entity breaks (0x7D5180), then its ENS links
        // are followed with propagation (0x7D5540).
        for (breakable, explosion, force, speed) in std::mem::take(&mut self.pending) {
            if self.broken[breakable] {
                continue;
            }
            let mut make = Make {
                world: &mut *world,
                shapes: &mut *shapes,
                tick,
                switched: &mut switched,
            };
            if self.break_entity(&mut make, breakable, explosion, force, speed)? {
                self.follow_links(&mut make, breakable, true)?;
            }
        }
        self.reserve(world);
        Ok(switched)
    }

    /// The world body of a live dynamic piece.
    fn piece_body(&self, breakable: usize, spec: usize) -> Option<usize> {
        (self.pieces.iter())
            .find(|p| p.breakable == breakable && p.spec == spec)
            .map(|p| p.body)
    }

    fn spawn(
        &mut self,
        make: &mut Make<'_>,
        breakable: usize,
        spec_index: usize,
        explosion: [f32; 4],
    ) -> Result<usize, Error> {
        let spec = &self.catalog.breakables[breakable].pieces[spec_index];
        let linear = explosion_velocity(
            [spec.pose[3][0], spec.pose[3][1], spec.pose[3][2]],
            explosion,
        );
        let (body, properties) = piece_body(spec, linear, [0.; 4])?;
        let (body, token) = append(make.world, make.shapes, body, properties)?;
        self.pieces.push(Piece {
            breakable,
            spec: spec_index,
            body,
            token,
        });
        Ok(body)
    }

    /// 0x7D5180 / 0x7D3C40: the entity's pieces, then its constraints'
    /// joints. False when 0x7D4940 finds no room (the entity stays intact).
    fn break_entity(
        &mut self,
        make: &mut Make<'_>,
        breakable: usize,
        explosion: [f32; 4],
        force: f32,
        speed: f32,
    ) -> Result<bool, Error> {
        let entry = self.catalog.clone();
        let entry = &entry.breakables[breakable];
        // 0x7D5180 swaps only when 0x7D4940 finds room for the new
        // components; otherwise the entity stays intact. The original
        // first restores the farthest broken entities (0x7D4770), which
        // the port omits.
        let room = entry.pieces.len() + entry.static_pieces.iter().filter(|s| **s).count();
        if make.world.groups.bodies.len() + room > grid_world::MAX_WORLD_BODIES {
            return Ok(false);
        }
        make.switched.extend(entry.intact.iter().map(|&k| (k, false)));
        make.switched.extend(entry.damaged.iter().map(|&k| (k, true)));
        for spec_index in 0..entry.pieces.len() {
            if entry.static_pieces[spec_index] {
                self.statics.insert((breakable, spec_index));
                make.switched.extend(standing_boxes(entry, spec_index).iter().map(|&k| (k, true)));
            } else {
                self.spawn(make, breakable, spec_index, explosion)?;
            }
        }
        self.broken[breakable] = true;
        for k in 0..entry.joints.len() {
            self.make_joint(make, breakable, k)?;
        }
        self.events.push(BreakEvent {
            breakable,
            template: entry.template.clone(),
            tick: make.tick,
            force,
            speed,
        });
        Ok(true)
    }

    /// 0x7D3AF0 for constraint `k` of `breakable`: resolves A and B
    /// (0x7B7EE0; `link<index>` through the held links, 0x7B7160, the first
    /// with a broken primary in the holder's list order, newest link first),
    /// makes a static link target dynamic (0x7D2D90), then 0x7CC1E0 sets the
    /// collision flags and A74670 builds the joint (AEFEB0) on the current
    /// poses; B825E0 links it into the world list. A missing or static B is
    /// the world's fixed object; a static A makes no joint (its only case is
    /// a primary's post to the world).
    fn make_joint(&mut self, make: &mut Make<'_>, breakable: usize, k: usize) -> Result<(), Error> {
        let catalog = self.catalog.clone();
        let entry = &catalog.breakables[breakable];
        let spec = &entry.joints[k];
        let Some(a) = self.piece_body(breakable, spec.a) else {
            return Ok(());
        };
        let b = match (spec.b, spec.link) {
            (Some(piece), _) => self.piece_body(breakable, piece),
            (None, Some(index)) => {
                match (entry.links.iter().rev())
                    .find(|l| l.index == index && self.broken[l.primary])
                {
                    Some(l) => Some(self.make_dynamic(make, l.primary, l.piece)?),
                    None => None,
                }
            }
            (None, None) => None,
        };
        if spec.dont_collide_with_fixed {
            for body in std::iter::once(a).chain(b) {
                set_byte(&mut make.world.groups.bodies[body], COLLIDES_WITH_FIXED, 0);
            }
        }
        // B825E0: a joint between an asleep and an awake body wakes the
        // asleep one into the awake one's list.
        if let Some(b) = b {
            let (sa, sb) = (
                grouped_physical_frame::asleep(make.world, a),
                grouped_physical_frame::asleep(make.world, b),
            );
            if sa != sb {
                grouped_physical_frame::wake(make.world, if sa { a } else { b });
            }
        }
        // 0x7CC1E0: frame positions times the entity scale, placed by the
        // unit entity rows (0x7CD3F0).
        let (placement, scale) = split_scale(&matrix(&entry.placement));
        let mut descriptor =
            joint_template::descriptor(&spec.request, &placement, scale, b.is_none());
        let mut made = joint::Joint::filled(0);
        joint::construct(
            &mut made,
            &mut descriptor,
            &joint::Bodies {
                a: &make.world.groups.bodies[a],
                b: b.map(|b| &make.world.groups.bodies[b]),
                fixed: b.is_none(),
            },
            0,
        );
        // 0xAD9220 / 0x7B6B10 / 0x7B6340: the post, while the list has room.
        if entry.posts.contains(&k) && self.posts.len() < MAX_POSTS {
            self.posts.push(PropPost {
                breakable,
                joint: self.joints.len(),
                body: a,
                post: phantom_post::Post::default(),
            });
        }
        self.joints.push(PropJoint {
            breakable,
            spec: k,
            world: make.world.groups.joints.len(),
            a,
            b,
            dont_collide_with_any: spec.dont_collide_with_any,
            fixed: spec.b.filter(|_| b.is_none()),
            broken: false,
        });
        make.world.groups.joints.push(contact_groups::WorldJoint {
            joint: made,
            a: a as u32 + 1,
            b: b.map_or(0, |b| b as u32 + 1),
            fixed: None,
        });
        Ok(())
    }

    /// 0x7C4830, once per frame after the step and the breaks (0x5F0EE0):
    /// every post is refreshed from its joint's pivot and its pole's centre
    /// (0x7BB910); then each car's box sweeps every post (0x7BD240). A post a
    /// car turned past acos(0.99999) turns its pole about the pivot with zero
    /// velocity. Returns the cars, by index in `cars`, once per touched post:
    /// each gets the 1e-6 body contact (0xA01910) the drift listener sees.
    pub fn update_posts(
        &mut self,
        world: &mut grouped_physical_frame::Output,
        cars: &[PostCar],
    ) -> Result<Vec<usize>, Error> {
        // The world joint of each live post (a removed joint drops its post,
        // 0x7B6390).
        let worlds: Vec<Option<usize>> = (self.posts.iter())
            .map(|p| {
                let j = self.joints.get(p.joint)?;
                (!j.broken && j.world < world.groups.joints.len()).then_some(j.world)
            })
            .collect();
        let refresh = |world: &grouped_physical_frame::Output, p: &mut PropPost, w: usize| {
            let words = &world.groups.joints[w].joint.words;
            let anchor = std::array::from_fn(|k| f32::from_bits(words[0xa0 / 4 + k]));
            let centre = body_centre(&world.groups.bodies[p.body]);
            phantom_post::refresh(&mut p.post, phantom_post::pivot(anchor, centre), centre[3]);
        };
        for (p, w) in self.posts.iter_mut().zip(&worlds) {
            if let Some(w) = *w {
                refresh(world, p, w);
            }
        }
        let mut touched = Vec::new();
        for (i, car) in cars.iter().enumerate() {
            let bounds = phantom_post::swept_bounds(&car.shape, car.motion);
            let start = std::array::from_fn(|k| car.shape.centre[k] - car.motion[k]);
            for (p, w) in self.posts.iter_mut().zip(&worlds) {
                let Some(w) = *w else { continue };
                let Some(touch) = phantom_post::sweep(&mut p.post, &car.shape, start, bounds) else {
                    continue;
                };
                if let Some((axis, cosine)) = touch.turn {
                    let body = &mut world.groups.bodies[p.body];
                    let turned =
                        phantom_post::turn_body(body_centre(body), p.post.pivot, axis, cosine);
                    phantom_post::place(body, turned)?;
                }
                refresh(world, p, w);
                touched.push(i);
                self.post_hits.push((i, p.breakable, p.body));
            }
        }
        Ok(touched)
    }

    /// Remove a live joint (0xAD9260): the port keeps its record broken.
    fn remove_joint(&mut self, world: &mut grouped_physical_frame::Output, j: usize) {
        // B82430: an asleep A wakes its island, an awake A and an awake
        // dynamic B restart their sleep timers.
        let (a, b) = (self.joints[j].a, self.joints[j].b);
        if !self.joints[j].broken && a < world.groups.bodies.len() {
            if grouped_physical_frame::asleep(world, a) {
                grouped_physical_frame::wake(world, a);
            } else {
                grouped_physical_frame::restart_timer(world, a);
            }
            if let Some(b) = b.filter(|&b| b < world.groups.bodies.len())
                && !grouped_physical_frame::asleep(world, b)
            {
                grouped_physical_frame::restart_timer(world, b);
            }
        }
        self.joints[j].broken = true;
        if let Some(w) = world.groups.joints.get_mut(self.joints[j].world) {
            set_byte(&mut w.joint.words, 0x48, 1);
        }
    }

    /// 0x7D2D90: a static link target becomes a dynamic body at its spawn
    /// pose; the entity's joints on it are removed and those between two
    /// bodies that were not broken are made again.
    fn make_dynamic(
        &mut self,
        make: &mut Make<'_>,
        breakable: usize,
        piece: usize,
    ) -> Result<usize, Error> {
        if !self.statics.remove(&(breakable, piece)) {
            return self
                .piece_body(breakable, piece)
                .ok_or(Error("link target piece missing"));
        }
        let catalog = self.catalog.clone();
        let boxes = standing_boxes(&catalog.breakables[breakable], piece);
        make.switched.extend(boxes.iter().map(|&k| (k, false)));
        let specs = &catalog.breakables[breakable].joints;
        let on = |k: usize| specs[k].a == piece || specs[k].b == Some(piece);
        let mut was_broken = BTreeMap::new();
        for j in 0..self.joints.len() {
            let joint = &self.joints[j];
            if joint.breakable == breakable && on(joint.spec) {
                was_broken.insert(joint.spec, joint.broken);
                self.remove_joint(make.world, j);
            }
        }
        let body = self.spawn(make, breakable, piece, [0.; 4])?;
        for (k, spec) in specs.iter().enumerate() {
            if on(k) && spec.b.is_some() && was_broken.get(&k) != Some(&true) {
                self.make_joint(make, breakable, k)?;
            }
        }
        Ok(body)
    }

    /// 0x7D5540 after `x` broke. Links where `x` is the primary (its +0xBC
    /// list, newest first): a broken holder's unbroken joint of the link's
    /// constraint is made again (now to `x`'s piece); an intact holder
    /// breaks too when `propagate`. Then, with `propagate`, links `x` holds
    /// (+0xC0): an intact primary breaks. A break by propagation follows
    /// its own links without propagating.
    fn follow_links(&mut self, make: &mut Make<'_>, x: usize, propagate: bool) -> Result<(), Error> {
        let catalog = self.catalog.clone();
        for h in (0..catalog.breakables.len()).rev() {
            for link in catalog.breakables[h].links.iter().rev().filter(|l| l.primary == x) {
                for (k, spec) in catalog.breakables[h].joints.iter().enumerate() {
                    if spec.link != Some(link.index) {
                        continue;
                    }
                    if self.broken[h] {
                        let live = (0..self.joints.len()).rev().find(|&j| {
                            self.joints[j].breakable == h && self.joints[j].spec == k
                        });
                        if let Some(j) = live.filter(|&j| !self.joints[j].broken) {
                            self.remove_joint(make.world, j);
                            self.make_joint(make, h, k)?;
                        }
                    } else if propagate && self.break_entity(make, h, [0.; 4], 0., 0.)? {
                        self.follow_links(make, h, false)?;
                    }
                }
            }
        }
        if propagate {
            for link in catalog.breakables[x].links.iter().rev() {
                let p = link.primary;
                let used = (catalog.breakables[x].joints.iter()).any(|j| j.link == Some(link.index));
                if used && !self.broken[p] && self.break_entity(make, p, [0.; 4], 0., 0.)? {
                    self.follow_links(make, p, false)?;
                }
            }
        }
        Ok(())
    }

    /// Contact slots for every live body, beyond the cars' pool.
    fn reserve(&mut self, world: &mut grouped_physical_frame::Output) {
        let base = *self.base_slots.get_or_insert(world.groups.contacts.len());
        let count = self.pieces.len() + self.wheels.len();
        let slots = (base + SLOTS_PER_PIECE * count).min(grid_world::MAX_WORLD_CONTACTS);
        let rows = (slots * 4 + JOINT_ROWS * world.groups.joints.len()).min(grid_world::MAX_SOLVER_ROWS);
        if slots > world.groups.contacts.len() {
            world
                .groups
                .contacts
                .resize(slots, grid_world::contact_groups::EMPTY_CONTACT);
        }
        if rows > world.manager.rows.len() {
            world.manager.rows.resize(rows, [0; 48]);
            world.manager.capacity = rows;
        }
    }

    /// Add a lost wheel as a dynamic body after a committed step (9DC270
    /// state 4 creates it in the scene update, so it takes part from the
    /// next step on). Refused beyond the world's body bound, as a break is.
    #[allow(clippy::too_many_arguments)]
    pub fn add_wheel(
        &mut self,
        world: &mut grouped_physical_frame::Output,
        shapes: &mut Vec<contact_groups::Shape>,
        car: usize,
        wheel: usize,
        spec: PieceSpec,
        linear: [f32; 4],
        angular: [f32; 4],
    ) -> Result<bool, Error> {
        if world.groups.bodies.len() + 1 > grid_world::MAX_WORLD_BODIES {
            return Ok(false);
        }
        self.base_slots.get_or_insert(world.groups.contacts.len());
        let (body, properties) = piece_body(&spec, linear, angular)?;
        let (body, token) = append(world, shapes, body, properties)?;
        self.wheels.push(LooseWheel {
            car,
            wheel,
            panel: None,
            caliper: false,
            spec: std::sync::Arc::new(spec),
            body,
            token,
            car_clear: None,
            hinge: None,
            local: [0.; 3],
        });
        self.reserve(world);
        Ok(true)
    }

    /// The bodies of car `car`'s parts that changed in the last committed
    /// step: loose ones get their body and joint (9DB0E0, 9AA960), detached
    /// ones a free body. A part that hung on its joint is freed and built
    /// again where it hung (9DC270); here its body is replaced in place, so
    /// no world index moves. Refused beyond the world's body bound.
    pub fn add_parts(
        &mut self,
        world: &mut grouped_physical_frame::Output,
        shapes: &mut Vec<contact_groups::Shape>,
        car: usize,
        loose: Vec<(&'static str, crate::loose_hinge::Hung)>,
        detached: Vec<(&'static str, crate::loose_wheel::Spawn)>,
    ) -> Result<(), Error> {
        for (panel, hung) in loose {
            let s = hung.spawn;
            if !self.add_wheel(world, shapes, car, usize::MAX, s.spec, s.linear, s.angular)? {
                continue;
            }
            let Some(last) = self.wheels.last_mut() else {
                continue;
            };
            let mut descriptor = hung.descriptor;
            let mut made = joint::Joint::filled(0);
            joint::construct(
                &mut made,
                &mut descriptor,
                &joint::Bodies {
                    a: &world.groups.bodies[last.body],
                    b: Some(&world.groups.bodies[car]),
                    fixed: false,
                },
                0,
            );
            last.panel = Some(panel);
            last.local = s.local;
            last.hinge = Some(HingeLink {
                joint: world.groups.joints.len(),
                anchor: std::array::from_fn(|k| {
                    f(&made.words, 0xf0 + 4 * k) - hung.shift.get(k).copied().unwrap_or(0.)
                }),
                rest: hung.rest,
                follow: hung.hinge.follow,
                wind: hung.wind,
                ground: hung.ground,
            });
            world.groups.joints.push(contact_groups::WorldJoint {
                joint: made,
                a: last.body as u32 + 1,
                b: car as u32 + 1,
                fixed: None,
            });
            self.reserve(world);
        }
        for (panel, s) in detached {
            let hung = (self.wheels.iter())
                .position(|w| w.car == car && w.panel == Some(panel) && w.hinge.is_some());
            let Some(k) = hung else {
                if self.add_panel(world, shapes, car, panel, s.spec, s.linear, s.angular)?
                    && let Some(last) = self.wheels.last_mut()
                {
                    last.local = s.local;
                }
                continue;
            };
            self.unhinge(world, k);
            let part = &mut self.wheels[k];
            replace_body(world, part.body, &s.spec, s.linear, s.angular)?;
            part.spec = std::sync::Arc::new(s.spec);
            part.car_clear = Some(0.);
        }
        Ok(())
    }

    /// Remove loose part `k`'s joint (B82430, as [`Self::remove_joint`]).
    fn unhinge(&mut self, world: &mut grouped_physical_frame::Output, k: usize) {
        let part = &mut self.wheels[k];
        let Some(hinge) = part.hinge.take() else {
            return;
        };
        for body in [part.body, part.car] {
            if grouped_physical_frame::asleep(world, body) {
                grouped_physical_frame::wake(world, body);
            } else {
                grouped_physical_frame::restart_timer(world, body);
            }
        }
        if let Some(joint) = world.groups.joints.get_mut(hinge.joint) {
            set_byte(&mut joint.joint.words, 0x48, 1);
        }
    }

    /// The loose part `panel` of car `car`, while it hangs on its joint.
    pub fn hanging(&self, car: usize, panel: &str) -> Option<&LooseWheel> {
        (self.wheels.iter()).find(|w| w.car == car && w.panel == Some(panel) && w.hinge.is_some())
    }

    /// Car `car`'s loose parts whose joint the last step broke (joint +0x48,
    /// AD9130): 9FF4F0 detaches them.
    pub fn broken_hinges(&self, joints: &[contact_groups::WorldJoint], car: usize) -> Vec<&'static str> {
        (self.wheels.iter().filter(|w| w.car == car))
            .filter(|w| {
                w.hinge.is_some_and(|h| joints.get(h.joint).is_none_or(|j| j.joint.byte(0x48) != 0))
            })
            .filter_map(|w| w.panel)
            .collect()
    }

    /// Car `car`'s loose doors within 2.5 degrees of closed (9FF4F0): both the
    /// x and the z axis of the part against the car's.
    pub fn shut_doors(&self, bodies: &[contact_groups::Body], car: usize) -> Vec<&'static str> {
        let Some(owner) = bodies.get(car).map(body_pose) else {
            return Vec::new();
        };
        (self.wheels.iter().filter(|w| w.car == car && w.hinge.is_some()))
            .filter(|w| {
                bodies.get(w.body).map(body_pose).is_some_and(|part| {
                    [0, 2].into_iter().all(|r| {
                        (0..3).map(|k| part[r][k] * owner[r][k]).sum::<f32>() >= crate::loose_parts::SHUT
                    })
                })
            })
            .filter_map(|w| w.panel.filter(|p| p.starts_with("door_")))
            .collect()
    }

    /// The loose part `panel` of car `car` is attached again (9DC270 with
    /// state 0): its joint and body go. The body's place in the world stays,
    /// pinned, as no world index may move; coming loose again makes a new one.
    pub fn latch(&mut self, world: &mut grouped_physical_frame::Output, car: usize, panel: &str) {
        let Some(k) = (self.wheels.iter())
            .position(|w| w.car == car && w.panel == Some(panel) && w.hinge.is_some())
        else {
            return;
        };
        self.unhinge(world, k);
        let part = self.wheels.remove(k);
        self.pin(&[part.body], &world.groups.bodies, &mut world.groups.joints);
    }

    /// The shapes of the loose bodies within `near` metres of `centre`: pieces
    /// of props, lost wheels and debris (layers 2, 3 and 4). A part that hangs
    /// on a car (layer 0x12) is none, and neither are the cars.
    fn solids(
        &self,
        bodies: &[contact_groups::Body],
        centre: [f32; 4],
        near: f32,
        track: &crate::track::Track,
    ) -> Vec<Solid> {
        use crate::contact_effects::Surface;
        let boxes = track.props().map(|p| &p.boxes);
        // [I]: a piece has the material of the whole prop.
        let material = |entity: &Breakable| Some(boxes?.get(*entity.intact.first()?)?.material);
        let pieces = self.pieces.iter().map(|p| {
            let entity = &self.catalog.breakables[p.breakable];
            (&entity.pieces[p.spec], p.body, material(entity).map(Surface::Code))
        });
        let parts = self.live_wheels().map(|w| {
            (&*w.spec, w.body, crate::prop_audio::part_material(w.panel, w.caliper).map(Surface::Named))
        });
        let mut out = Vec::new();
        for (spec, body, surface) in pieces.chain(parts).filter(|p| !self.pinned.contains(&p.1)) {
            let Some(body) = bodies.get(body) else { continue };
            let pose = body_pose(body);
            for shape in &spec.shapes {
                let matrix = shape.pose(&pose);
                let off: [f32; 4] = std::array::from_fn(|k| matrix[3][k] - centre[k]);
                let bound = shape.reach + near;
                // Also refuses a body without a place.
                if !matches!(dot3(off, off).partial_cmp(&(bound * bound)), Some(std::cmp::Ordering::Less)) {
                    continue;
                }
                let surface = surface.unwrap_or(Surface::Code([0; 4]));
                out.push(Solid { primitive: shape.primitive, matrix, reach: shape.reach, surface });
            }
        }
        out
    }

    /// 9D7FE0, once per committed step: the hanging parts of car `car` kept
    /// above the road and out of walls, props and loose bodies. They have no
    /// contacts. Each line of a part ([`crate::loose_hinge::Ground`]) from its
    /// hinge to its free edge is cast at the road and at everything the
    /// original's layer 9 meets ([`crate::track::Track::meets`],
    /// [`Self::solids`]); a line that starts inside a solid is cut at once.
    /// Where the nearest line is cut at the share t, the part
    /// takes the pose t of the way from its rest on the car to its present
    /// one, with the car's velocity at that place and the car's rotation. A
    /// door that is driven back faster than 1 m/s loses its joint, so
    /// [`Self::broken_hinges`] takes it off. A part kept off is reported in
    /// [`Self::rides`]. The original also leaves mass x speed in the part's
    /// body (+0x240, +0x40C) for the effects it calls at once. It does so
    /// before the step (order 2 in the frame), the step clears every body's
    /// impulse (order 8, B0FC90) and the sounds run last (order 0x19), so
    /// 0x44E100 never sees it: a dragging part makes no impact sound. Here,
    /// after the step, the body must not keep it.
    pub fn rest_on_road(
        &mut self,
        bodies: &mut [contact_groups::Body],
        joints: &mut [contact_groups::WorldJoint],
        car: usize,
        track: &crate::track::Track,
    ) -> Result<(), Error> {
        /// No line of a car ends farther from its middle (m).
        const REACH: f32 = 8.;
        self.rides.retain(|r| r.car != car);
        if !self.wheels.iter().any(|w| w.car == car && w.hinge.is_some_and(|h| h.ground.is_some())) {
            return Ok(());
        }
        let centre = body_pose(bodies.get(car).ok_or(Error("missing car body"))?)[3];
        let solids = self.solids(bodies, centre, REACH, track);
        let meets = |start, end| -> Result<Option<crate::track::Met>, Error> {
            let loose = solids.iter().filter_map(|s| s.meets(start, end));
            let first = loose.chain(track.meets(start, end)?);
            Ok(first.reduce(|a, b| if b.fraction < a.fraction { b } else { a }))
        };
        let at = |m: &Matrix, p: [f32; 3]| -> [f32; 4] {
            std::array::from_fn(|c| {
                if c == 3 { 1. } else { (0..3).map(|k| p[k] * m[k][c]).sum::<f32>() + m[3][c] }
            })
        };
        let Self { wheels, pinned, rides, .. } = self;
        for w in wheels.iter().filter(|w| w.car == car && !pinned.contains(&w.body)) {
            let Some(hinge) = w.hinge else { continue };
            let Some(ground) = hinge.ground else { continue };
            let Some(link) = joints.get_mut(hinge.joint).filter(|j| j.joint.byte(0x48) == 0) else {
                continue;
            };
            let owner = *bodies.get(car).ok_or(Error("missing car body"))?;
            let body = bodies.get_mut(w.body).ok_or(Error("missing loose part body"))?;
            let (frame, now) = (body_pose(&owner), body_centre(body));
            if ground.upside_down
                && (0..3).map(|k| ground.node[1][k] * now[k][1]).sum::<f32>() >= 0.
            {
                continue;
            }
            // Its rest pose: the car's axes at its place, moved with the dents.
            let mut rest = frame;
            rest[3] = at(&frame, std::array::from_fn(|k| {
                w.local[k] + f(&link.joint.words, 0xf0 + 4 * k) - hinge.anchor[k]
            }));
            let velocity: [f32; 4] = std::array::from_fn(|k| f(body, 0x220 + 4 * k));
            let mut share: Option<f32> = None;
            let (mut met, mut points, mut normals) = (0., [0f32; 3], [0f32; 3]);
            let mut on = crate::contact_effects::Surface::Code([0; 4]);
            for &[from, to] in ground.lines() {
                let (start, end) = (at(&now, from), at(&now, to));
                let Some(hit) = meets(start, end)? else { continue };
                let t = hit.fraction;
                share = Some(share.map_or(t, |s| s.min(t)));
                met += 1.;
                for k in 0..3 {
                    points[k] += start[k] + t * (end[k] - start[k]);
                    normals[k] += hit.normal[k];
                }
                on = hit.surface;
                let target = at(&rest, std::array::from_fn(|k| to[k] + ground.extra[k]));
                let way: [f32; 4] = std::array::from_fn(|k| target[k] - end[k]);
                let length = dot3(way, way).sqrt();
                if length > 0.3 && dot3(velocity, way) > ground.tears * length {
                    set_byte(&mut link.joint.words, 0x48, 1);
                    break;
                }
            }
            let Some(t) = share.filter(|_| link.joint.byte(0x48) == 0) else {
                continue;
            };
            let point = points.map(|p| p / met);
            let turning: [f32; 3] = std::array::from_fn(|k| f(body, 0x210 + 4 * k));
            let lever: [f32; 3] = std::array::from_fn(|k| point[k] - f(body, 0x1c0 + 4 * k));
            let sliding: [f32; 3] = std::array::from_fn(|k| {
                let (i, j) = ((k + 1) % 3, (k + 2) % 3);
                velocity[k] + turning[i] * lever[j] - turning[j] * lever[i]
            });
            let length = |v: [f32; 3]| v.iter().map(|x| x * x).sum::<f32>().sqrt();
            let normal = normals.map(|n| n / length(normals).max(f32::MIN_POSITIVE));
            if let Some(part) = w.panel
                && length(sliding) > 0.
                && f(body, 0x400).to_bits() != contact_groups::ASLEEP
            {
                rides.push(Ride { car, part, point, normal, velocity: sliding, on });
            }
            let origin: [f32; 3] = std::array::from_fn(|k| ground.node[3][k]);
            let (then, here) = (at(&rest, origin), at(&now, origin));
            let place: [f32; 4] = std::array::from_fn(|k| t * (here[k] - then[k]) + then[k]);
            let mut pose = grid_world::pose::between(&rest, &now, t);
            let arm = at(&pose, origin);
            pose[3] = std::array::from_fn(|k| if k == 3 { 1. } else { place[k] - arm[k] });
            phantom_post::place(body, pose)?;
            let spin: [f32; 3] = std::array::from_fn(|k| f(&owner, 0x210 + 4 * k));
            let r: [f32; 3] = std::array::from_fn(|k| place[k] - f(&owner, 0x1c0 + 4 * k));
            for k in 0..3 {
                let (i, j) = ((k + 1) % 3, (k + 2) % 3);
                let v = f(&owner, 0x220 + 4 * k) + spin[i] * r[j] - spin[j] * r[i];
                set(body, 0x210 + 4 * k, spin[k]);
                set(body, 0x220 + 4 * k, v);
            }
        }
        Ok(())
    }

    /// AUTHORED (row 656): the headwind of car `car` lifts its loose lids for
    /// `dt`, along the lid's own upward axis at its middle. The joint turns
    /// the push into a swing up to its stop.
    pub fn lift_lids(&self, bodies: &mut [contact_groups::Body], car: usize, dt: f32) {
        for w in self.wheels.iter().filter(|w| w.car == car && w.hinge.is_some_and(|h| h.wind)) {
            let (Some(pose), Some(lid)) = (bodies.get(car).map(body_pose), bodies.get(w.body).map(body_pose)) else {
                continue;
            };
            let velocity: [f32; 4] = std::array::from_fn(|k| f(&bodies[car], 0x220 + 4 * k));
            let push = crate::loose_hinge::lid_lift(dot3(velocity, pose[2]), dot3(lid[2], pose[1])) * dt;
            let push = if dot3(lid[1], pose[1]) < 0. { -push } else { push };
            for (k, up) in lid[1].iter().take(3).enumerate() {
                let v = f(&bodies[w.body], 0x220 + 4 * k) + push * up;
                set(&mut bodies[w.body], 0x220 + 4 * k, v);
            }
        }
    }

    /// 9A8490 with AEF750: put the joints of car `car`'s loose parts where the
    /// dents have moved their places; `dents` moves points in place.
    pub fn follow_dents(
        &self,
        joints: &mut [contact_groups::WorldJoint],
        car: usize,
        dents: impl FnOnce(&mut [[f32; 4]]),
    ) {
        let hinges: Vec<HingeLink> = (self.wheels.iter())
            .filter(|w| w.car == car)
            .filter_map(|w| w.hinge)
            .filter(|h| h.follow != crate::loose_hinge::Follow::Rest)
            .collect();
        if hinges.is_empty() {
            return;
        }
        let mut points: Vec<[f32; 4]> =
            hinges.iter().map(|h| [h.rest[0], h.rest[1], h.rest[2], 1.]).collect();
        dents(&mut points);
        for (h, p) in hinges.iter().zip(points) {
            let shift = crate::loose_hinge::follow(h.follow, h.rest, [p[0], p[1], p[2]]);
            if let Some(j) = joints.get_mut(h.joint) {
                for (k, s) in shift.into_iter().enumerate() {
                    set(&mut j.joint.words, 0xf0 + 4 * k, h.anchor[k] + s);
                }
            }
        }
    }

    /// Car `car` was put from pose `from` to pose `to` at rest: its loose
    /// parts go with it.
    pub fn carry_loose(
        &self,
        world: &mut grouped_physical_frame::Output,
        car: usize,
        from: &Matrix,
        to: &Matrix,
    ) -> Result<(), Error> {
        for w in self.wheels.iter().filter(|w| w.car == car && w.hinge.is_some()) {
            let mut spec = (*w.spec).clone();
            let at = body_pose(&world.groups.bodies[w.body]);
            // Row vectors: local = (at - from) from^T, then into `to`.
            spec.pose = std::array::from_fn(|r| {
                let v: [f32; 3] =
                    std::array::from_fn(|c| at[r][c] - if r == 3 { from[3][c] } else { 0. });
                let local: [f32; 3] =
                    std::array::from_fn(|k| (0..3).map(|c| v[c] * from[k][c]).sum());
                std::array::from_fn(|c| {
                    if c == 3 {
                        return if r == 3 { 1. } else { 0. };
                    }
                    (0..3).map(|k| local[k] * to[k][c]).sum::<f32>() + if r == 3 { to[3][c] } else { 0. }
                })
            });
            if grouped_physical_frame::asleep(world, w.body) {
                grouped_physical_frame::wake(world, w.body);
            }
            replace_body(world, w.body, &spec, [0.; 4], [0.; 4])?;
        }
        Ok(())
    }

    /// Add a detached body panel of car `car` as a dynamic body, as
    /// [`Self::add_wheel`] adds a lost wheel (9DC270 state 4 for a body part).
    #[allow(clippy::too_many_arguments)]
    pub fn add_panel(
        &mut self,
        world: &mut grouped_physical_frame::Output,
        shapes: &mut Vec<contact_groups::Shape>,
        car: usize,
        panel: &'static str,
        spec: PieceSpec,
        linear: [f32; 4],
        angular: [f32; 4],
    ) -> Result<bool, Error> {
        let added = self.add_wheel(world, shapes, car, usize::MAX, spec, linear, angular)?;
        if added && let Some(last) = self.wheels.last_mut() {
            last.panel = Some(panel);
            last.car_clear = Some(0.);
        }
        Ok(added)
    }

    /// Add the brake caliper that left with car `car`'s wheel `wheel` as a
    /// dynamic body, as [`Self::add_wheel`] adds the wheel (9FA6E0 calls
    /// 9DC270 state 4 for part 0x33 + i on a car with +EDEB set).
    #[allow(clippy::too_many_arguments)]
    pub fn add_caliper(
        &mut self,
        world: &mut grouped_physical_frame::Output,
        shapes: &mut Vec<contact_groups::Shape>,
        car: usize,
        wheel: usize,
        spec: PieceSpec,
        linear: [f32; 4],
        angular: [f32; 4],
    ) -> Result<bool, Error> {
        let added = self.add_wheel(world, shapes, car, wheel, spec, linear, angular)?;
        if added && let Some(last) = self.wheels.last_mut() {
            last.caliper = true;
            last.car_clear = Some(0.);
        }
        Ok(added)
    }

    /// The loose and detached parts for presentation: (car, part, whether it
    /// still hangs on the car, and the frame the car would have if the part
    /// were at its place on it).
    pub fn panel_frames(
        &self,
        bodies: &[contact_groups::Body],
    ) -> Vec<(usize, &'static str, bool, Matrix)> {
        (self.wheels.iter())
            .filter_map(|w| Some((w.car, w.panel?, w.hinge.is_some(), w.frame(bodies)?)))
            .collect()
    }

    /// Lost wheels for presentation: (car, wheel, pose at the loss, pose now).
    pub fn wheel_poses(
        &self,
        bodies: &[contact_groups::Body],
    ) -> Vec<(usize, usize, Matrix, Matrix)> {
        self.wheels
            .iter()
            .filter(|w| w.panel.is_none() && !w.caliper)
            .filter_map(|w| Some((w.car, w.wheel, w.spec.pose, body_pose(bodies.get(w.body)?))))
            .collect()
    }

    /// Calipers that left with a wheel, for presentation: (car, wheel, pose
    /// at the loss, pose now).
    pub fn caliper_poses(
        &self,
        bodies: &[contact_groups::Body],
    ) -> Vec<(usize, usize, Matrix, Matrix)> {
        self.wheels
            .iter()
            .filter(|w| w.caliper)
            .filter_map(|w| Some((w.car, w.wheel, w.spec.pose, body_pose(bodies.get(w.body)?))))
            .collect()
    }

    /// Switch a break's boxes in a track ([`Self::apply`]).
    pub fn switch(track: &mut Track, boxes: &[(usize, bool)]) {
        if let Some(props) = track.props_mut() {
            props.switch(boxes);
        }
    }

    /// The boxes world body `body` does not collide with: those of the posts
    /// that an unbroken joint ties it to (B38D80 skips a pair whose joint
    /// holds the other shape's fixed object, joint +0xC and +8).
    fn tied_boxes(&self, body: usize) -> Vec<usize> {
        (self.joints.iter())
            .filter(|j| j.a == body && !j.broken)
            .filter_map(|j| Some(standing_boxes(&self.catalog.breakables[j.breakable], j.fixed?)))
            .flatten()
            .copied()
            .collect()
    }

    /// Restore the intact state in the given tracks (the caller restores its
    /// own initial world).
    pub fn reset(&mut self, tracks: &mut [&mut Track]) -> Result<(), Error> {
        self.broken.iter_mut().for_each(|b| *b = false);
        self.pieces.clear();
        self.statics.clear();
        self.joints.clear();
        self.posts.clear();
        self.post_touches.clear();
        self.wheels.clear();
        self.events.clear();
        self.first_break = 0;
        self.hits.clear();
        self.post_hits.clear();
        self.uproots.clear();
        self.rides.clear();
        self.pending.clear();
        self.base_slots = None;
        self.lost.clear();
        self.pinned.clear();
        for track in tracks {
            self.arm(track)?;
        }
        Ok(())
    }

    /// What presses world body `body` (a piece or a lost wheel) down at its
    /// spawn pose, if anything: a contact with a downward normal from the
    /// original's static geometry, a road chunk or the boundary sheet
    /// (`Pressed::Road`) or an entity box other than the piece's own intact
    /// boxes (`Pressed::EntityBox`), basic entities included. The original
    /// spawns pieces at the raw placement (0x7D3C40, no ground snap) and orients a non-sheet triangle's normal by the shape
    /// origin (AEA1F0/AEE640), so such a body is pushed under in the original
    /// too [I] (docs/ROBUSTNESS_RESEARCH.md). Diagnostics only (grid-soak).
    pub fn pressed_down_at_spawn(
        &self,
        body: usize,
        track: &Track,
        surfaces: &Surfaces,
        directions: &convex_distance::ContactSettings,
    ) -> Result<Option<Pressed>, Error> {
        let Some((spec, own)) = self.spec_and_own(body) else {
            return Ok(None);
        };
        if !spec.collides() {
            return Ok(None);
        }
        spawn_pressed(spec, &own, track, surfaces, directions)
    }

    /// The spec of a live piece or lost wheel and the route boxes that do not
    /// press it: its own intact boxes and the posts it is joined to.
    fn spec_and_own(&self, body: usize) -> Option<(&PieceSpec, Vec<usize>)> {
        if let Some(p) = self.pieces.iter().find(|p| p.body == body) {
            let entry = &self.catalog.breakables[p.breakable];
            let own = entry.intact.iter().copied().chain(self.tied_boxes(body)).collect();
            return Some((&entry.pieces[p.spec], own));
        }
        let wheel = self.wheels.iter().find(|w| w.body == body)?;
        Some((&*wheel.spec, Vec::new()))
    }

    /// What presses a live piece or lost wheel at its current pose in
    /// `bodies` (diagnostics only, grid-soak).
    pub fn pressing_now(
        &self,
        body: usize,
        bodies: &[contact_groups::Body],
        track: &Track,
        surfaces: &Surfaces,
        directions: &convex_distance::ContactSettings,
    ) -> Result<Option<Pressing>, Error> {
        let Some((spec, own)) = self.spec_and_own(body) else {
            return Ok(None);
        };
        let Some(state) = bodies.get(body).filter(|_| spec.collides()) else {
            return Ok(None);
        };
        pressing_at(spec, body_pose(state), &own, track, surfaces, directions).map(Some)
    }

    /// Piece world poses for presentation: (breakable, piece, pose).
    pub fn poses(&self, bodies: &[contact_groups::Body]) -> Vec<(usize, usize, Matrix)> {
        self.pieces
            .iter()
            .filter_map(|p| Some((p.breakable, p.spec, body_pose(bodies.get(p.body)?))))
            .chain(self.statics.iter().map(|&(b, s)| (b, s, self.catalog.breakables[b].pieces[s].pose)))
            .collect()
    }
}

/// Authored validation driving (not original behaviour): follow the route
/// centreline until 45 m before the point nearest a chosen breakable, steer
/// straight at it, and half a second after the first break brake to a stop.
pub struct PropPursuit {
    points: Vec<(f64, [f64; 3])>,
    pub goal: [f64; 3],
    switch: f64,
    travelled: f64,
    last: Option<[f64; 3]>,
    speed: f64,
}

impl PropPursuit {
    /// `target` is `TEMPLATE_PREFIX:INDEX` among the catalog's breakables.
    pub fn new(
        root: &Path,
        route: &Route,
        catalog: &Catalog,
        target: &str,
        speed: f64,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let (prefix, index) = target.rsplit_once(':').ok_or("target is TEMPLATE:INDEX")?;
        let index: usize = index.parse()?;
        let b = catalog
            .breakables
            .iter()
            .filter(|b| b.template.starts_with(prefix))
            .nth(index)
            .ok_or("no such breakable")?;
        let goal = [12, 13, 14].map(|k| f64::from(b.placement[k]));
        let points: Vec<_> = crate::lap_progress::load_route(root, route)?
            .progress
            .points
            .iter()
            .map(|p| (f64::from(p.distance), p.position.map(f64::from)))
            .collect();
        let near = points
            .iter()
            .min_by(|a, b| {
                let d = |p: &[f64; 3]| (p[0] - goal[0]).powi(2) + (p[2] - goal[2]).powi(2);
                d(&a.1).total_cmp(&d(&b.1))
            })
            .ok_or("empty route centreline")?
            .0;
        Ok(Self {
            points,
            goal,
            switch: near - 45.,
            travelled: 0.,
            last: None,
            speed,
        })
    }

    pub fn controls(
        &mut self,
        pose: [f32; 16],
        velocity: [f32; 4],
        broken_at: Option<u64>,
        tick: u64,
    ) -> crate::source_vehicle::Controls {
        let pose = pose.map(f64::from);
        let position = [pose[12], pose[13], pose[14]];
        if let Some(p) = self.last {
            self.travelled += ((position[0] - p[0]).powi(2) + (position[2] - p[2]).powi(2)).sqrt();
        }
        self.last = Some(position);
        let speed = f64::from(velocity[0]).sim_hypot(f64::from(velocity[2]));
        if broken_at.is_some_and(|t| tick > t + 30) {
            return crate::source_vehicle::Controls {
                brake: if speed > 0.5 { 1. } else { 0. },
                ..Default::default()
            };
        }
        let aim = if self.travelled < self.switch {
            let nearest = self
                .points
                .iter()
                .enumerate()
                .min_by(|a, b| {
                    let d =
                        |p: &[f64; 3]| (p[0] - position[0]).powi(2) + (p[2] - position[2]).powi(2);
                    d(&a.1.1).total_cmp(&d(&b.1.1))
                })
                .map_or(0, |(i, _)| i);
            let ahead = self.points[nearest].0 + 12.;
            let i = self
                .points
                .partition_point(|p| p.0 <= ahead)
                .min(self.points.len() - 1);
            self.points[i].1
        } else {
            self.goal
        };
        let to = [aim[0] - position[0], aim[2] - position[2]];
        let x = to[0] * pose[0] + to[1] * pose[2];
        let z = to[0] * pose[8] + to[1] * pose[10];
        crate::source_vehicle::Controls {
            throttle: if speed < self.speed { 1. } else { 0. },
            brake: if speed > self.speed + 3. { 0.5 } else { 0. },
            steering: (1.5 * x.sim_atan2(z)).clamp(-1., 1.) as f32,
            ..Default::default()
        }
    }
}

/// A breakable of one intact box (index 0) at (1, 2, 3), threshold 50 (tests).
#[cfg(test)]
pub(crate) fn breakable(template: &str) -> Breakable {
    let mut placement = [0.; 16];
    placement[12..].copy_from_slice(&[1., 2., 3., 1.]);
    Breakable {
        entity: 0,
        template: template.into(),
        placement,
        intact: vec![0],
        limits: vec![(50., 0.)],
        threshold: 50.,
        explosion: 0.,
        damaged: Vec::new(),
        standing: Vec::new(),
        pieces: Vec::new(),
        bodies: Vec::new(),
        static_pieces: Vec::new(),
        joints: Vec::new(),
        links: Vec::new(),
        posts: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    /// A box part collides with the cars after 1 s clear of them (63 steps
    /// of 0.016 s); an overlap on the way starts the second again (9ED8E0).
    /// Random links, filters and entities: the rows answer every pair as the
    /// walk over the joints does.
    #[test]
    fn a_pair_is_excluded_by_its_rows_as_by_the_walk() {
        let mut state = 9u32;
        let mut random = move |n: usize| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 8) as usize % n
        };
        let (mut excluded, mut walked) = (0, 0);
        for round in 0..300 {
            let mut e = Exclusion { links: BTreeMap::new(), filtered: Default::default(), entity: BTreeMap::new() };
            for _ in 0..random(30) {
                let (a, b) = (random(24), random(24));
                e.links.entry(a).or_default().push(b);
                e.links.entry(b).or_default().push(a);
                if round % 3 != 0 && random(3) == 0 {
                    e.filtered.extend([a, b]);
                }
            }
            for body in 0..24 {
                if random(5) != 0 {
                    e.entity.insert(body, random(3));
                }
            }
            let rows = e.rows(0..24);
            for (x, y) in (0..24).flat_map(|x| (0..24).map(move |y| (x, y))) {
                let expected = e.excluded(x, y);
                assert_eq!(rows[x].pair(&rows[y]), expected, "{round} {x} {y}");
                excluded += usize::from(expected);
                walked += usize::from(expected && !e.joined(x).contains(&y));
            }
        }
        assert!(excluded > 1000 && walked > 100, "{excluded} {walked}");
    }

    /// Random pieces near and far, one without a number: the search in blocks
    /// keeps the pairs the test of each pair keeps, in order.
    /// `break_ahead` leaves the hull out when no prop is within these bounds.
    #[test]
    fn the_quick_bounds_of_a_box_hold_those_of_its_hull() {
        let mut seed = 7u32;
        let mut next = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as f32 / (1u32 << 24) as f32 * 2. - 1.
        };
        for _ in 0..2000 {
            let half = [0; 3].map(|_| 0.05 + next().abs() * 3.);
            // A rotation from a unit quaternion: any orientation, no angles.
            let q = [0; 4].map(|_| next() + 0.001);
            let l = q.iter().map(|v| v * v).sum::<f32>().sqrt();
            let [x, y, z, w] = q.map(|v| v / l);
            let pose = [
                [1. - 2. * (y * y + z * z), 2. * (x * y + z * w), 2. * (x * z - y * w), 0.],
                [2. * (x * y - z * w), 1. - 2. * (x * x + z * z), 2. * (y * z + x * w), 0.],
                [2. * (x * z + y * w), 2. * (y * z - x * w), 1. - 2. * (x * x + y * y), 0.],
                [next() * 9000., next() * 900., next() * 9000., 1.],
            ];
            let shape = PieceShape::new(Primitive::Box(half.map(|h| h * 2.)), HULL_MARGIN, false, None).unwrap();
            let hull = shape.collider().world_bounds(pose, HULL_MARGIN).unwrap();
            let quick = box_bounds(half, &pose, HULL_MARGIN);
            for j in 0..3 {
                assert!(quick[0][j] <= hull[0][j] && quick[1][j] >= hull[1][j], "{half:?} {pose:?}");
                assert!(quick[1][j] - hull[1][j] < 0.1, "the quick bounds are no wider than needed");
            }
        }
    }

    #[test]
    fn the_close_shapes_are_those_the_test_of_each_pair_keeps() {
        let mut state = 5u32;
        let mut random = move |range: f32| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 8) as f32 / 16_777_216. * range
        };
        let (mut kept, mut all) = (0, 0);
        for n in 1..80 {
            let shapes: Vec<([f32; 4], f32, f32)> = (0..n)
                .map(|i| {
                    let x = if i == 41 { f32::NAN } else { random(30.) };
                    ([x, random(3.), random(30.), 1.], 0.2 + random(1.5), random(0.05))
                })
                .collect();
            let mut spheres = Spheres::default();
            for &(centre, reach, shell) in &shapes {
                spheres.push(centre, reach, shell);
            }
            for k in 0..n {
                let expected: Vec<usize> = (k + 1..n)
                    .filter(|&j| {
                        let ((a, ra, sa), (b, rb, sb)) = (shapes[k], shapes[j]);
                        let d = [a[0] - b[0], a[1] - b[1], a[2] - b[2], 0.];
                        let margin = sa + sb;
                        let bound = ra + rb + margin + 0.01;
                        let far = dot3(d, d) > 3. * bound * bound;
                        !far
                    })
                    .collect();
                assert_eq!(spheres.close(k), expected, "{n} {k}");
                kept += expected.len();
                all += n - k - 1;
            }
        }
        assert!(kept > 1000 && kept < all / 2, "{kept} of {all}");
    }

    #[test]
    fn debris_release_after_one_clear_second() {
        let run = |touch_at: Option<usize>| {
            let mut clear = Some(0f32);
            let mut steps = 0;
            while let Some(t) = clear {
                clear = release_step(t, Some(steps) == touch_at, 0.016);
                steps += 1;
                assert!(steps < 1000);
            }
            steps
        };
        assert_eq!(run(None), 63);
        assert_eq!(run(Some(40)), 41 + 63);
    }

    use super::*;

    #[test]
    fn compound_mass_follows_the_parallel_axis_rule() {
        let at = |x: f32, y: f32, z: f32| {
            let mut m = IDENTITY;
            m[3] = [x, y, z, 1.];
            m
        };
        // Centre of mass at the origin: each mass adds m d^2 about the
        // axes across its offset.
        let (a, b) = (at(0., 1., 0.), at(0., -2., 0.));
        let (mass, centre, tensor) = compound_mass([(2., [1.; 3], &a), (1., [0.5; 3], &b)]);
        assert_eq!((mass, centre), (3., [0.; 3]));
        let expected = [[7.5, 0., 0.], [0., 1.5, 0.], [0., 0., 7.5]];
        for i in 0..3 {
            for j in 0..3 {
                assert!((tensor[i][j] - expected[i][j]).abs() < 1e-5, "{tensor:?}");
            }
        }
        // Off the origin: the total moves back to the centre of mass.
        let (a, b) = (at(1., 0., 0.), at(3., 0., 0.));
        let (mass, centre, tensor) = compound_mass([(1., [0.; 3], &a), (1., [0.; 3], &b)]);
        assert_eq!((mass, centre), (2., [2., 0., 0.]));
        let expected = [[0., 0., 0.], [0., 2., 0.], [0., 0., 2.]];
        for i in 0..3 {
            for j in 0..3 {
                assert!((tensor[i][j] - expected[i][j]).abs() < 1e-5, "{tensor:?}");
            }
        }
        // A shape turned 30 degrees about y gives products of inertia; the
        // principal axes give them back as a diagonal in a proper rotation.
        let (s, c) = 30f32.to_radians().sim_sin_cos();
        let mut turned = at(0.5, 0.2, -0.1);
        turned[0] = [c, 0., -s, 0.];
        turned[2] = [s, 0., c, 0.];
        let (_, _, tensor) =
            compound_mass([(3., [0.2, 0.5, 0.9], &turned), (1., [0.1; 3], &at(-0.4, 0., 0.3))]);
        assert!(tensor[0][2].abs() > 1e-3, "{tensor:?}");
        let (moments, axes) = principal_axes(&tensor);
        let [x, y, z] = axes;
        let determinant = x[0] * (y[1] * z[2] - y[2] * z[1]) - x[1] * (y[0] * z[2] - y[2] * z[0])
            + x[2] * (y[0] * z[1] - y[1] * z[0]);
        assert!((determinant - 1.).abs() < 1e-5);
        for i in 0..3 {
            for j in 0..3 {
                let back: f32 = (0..3).map(|k| moments[k] * axes[k][i] * axes[k][j]).sum();
                assert!((back - tensor[i][j]).abs() < 1e-5, "{i} {j} {back} {tensor:?}");
            }
        }
        // A rigid frame and its inverse.
        let mut frame = turned;
        frame[3] = [1., 2., 3., 1.];
        let one = compose(&frame, &rigid_inverse(&frame));
        for (r, row) in one.iter().enumerate() {
            for (k, v) in row.iter().enumerate() {
                assert!((v - IDENTITY[r][k]).abs() < 1e-6, "{one:?}");
            }
        }
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT"]
    fn pieces_with_several_shapes_break() {
        // Shibuya route_2 (F789): the foam posts, the plastic railings and
        // the emissive cones break into bodies of two shapes each (0xB11520).
        let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
        let root = Path::new(&root);
        let route = Route::new("tracks/japan/shibuya/route_2").unwrap();
        let props = Props::read_route(root, &route).unwrap();
        let catalog = Catalog::read(root, &route, &props).unwrap();
        let mut compound = BTreeMap::<&str, usize>::new();
        for b in &catalog.breakables {
            for p in b.pieces.iter().filter(|p| p.shapes.len() > 1) {
                *compound.entry(b.template.as_str()).or_default() += 1;
                assert!(p.shapes.iter().all(|s| s.local.is_some()), "{}", b.template);
            }
        }
        eprintln!("compound={compound:?} unported={:?}", catalog.unported);
        for template in ["post_foam_orange.max", "post_foam_red.max", "railing_plastic_combo.max", "cone_plastic_emisive_a.max"] {
            assert!(compound.contains_key(template), "{template}: {compound:?}");
            assert!(!catalog.unported.contains_key(template), "{template}: {:?}", catalog.unported);
        }
    }

    #[test]
    fn hulls_face_outward_and_masses_follow_density() {
        for primitive in [
            Primitive::Box([0.94, 0.47, 0.16]),
            Primitive::Cylinder {
                radius: 0.28,
                height: 0.15,
            },
        ] {
            let (points, triangles) = hull(primitive);
            let mesh = collision_mesh::build(&points, &triangles, 0).unwrap();
            for (i, t) in triangles.iter().enumerate() {
                let n = mesh.face_normal(i).unwrap();
                let c: Vec<f32> = (0..3)
                    .map(|j| t.iter().map(|&k| points[k as usize][j]).sum::<f32>())
                    .collect();
                assert!(
                    n[0] * c[0] + n[1] * c[1] + n[2] * c[2] > 0.,
                    "{primitive:?} {i}"
                );
            }
        }
        let (m, i) = mass_properties(Primitive::Box([1., 2., 3.]), 700., 0.);
        assert_eq!(m, 4200.);
        assert_eq!(i, [4550., 3500., 1750.]);
        let (m, _) = mass_properties(
            Primitive::Cylinder {
                radius: 1.,
                height: 1.,
            },
            1.,
            0.,
        );
        assert!((m - std::f32::consts::PI).abs() < 1e-6);
        // A Nürburgring tyre (sRubber d700, shell 0.02): the shape grown by
        // its shell, radius 0.256 and height 0.185 (B46460, B46C90).
        let tyre = Primitive::Cylinder {
            radius: 0.236,
            height: 0.145,
        };
        let (m, i) = mass_properties(tyre, 700., 0.02);
        let expected = std::f32::consts::PI * 0.256 * 0.256 * 0.185 * 700.;
        assert!((m - expected).abs() < 1e-3 * expected, "{m}");
        let side = m * (0.185 * 0.185 / 12. + 0.256 * 0.256 / 4.);
        assert!((i[0] - side).abs() < 1e-3 * side && i[0] == i[2], "{i:?}");
        assert!((i[1] - m * 0.256 * 0.256 * 0.5).abs() < 1e-3 * i[1], "{i:?}");
    }

    #[test]
    fn stacked_pieces_push_apart_vertically_at_any_overlap() {
        for primitive in [
            Primitive::Cylinder {
                radius: 0.28,
                height: 0.14,
            },
            Primitive::Box([0.94, 0.47, 0.16]),
        ] {
            let (points, triangles) = hull(primitive);
            let height = match primitive {
                Primitive::Cylinder { height, .. } => height,
                Primitive::Box(s) => s[1],
                Primitive::Sphere { radius } => 2. * radius,
            };
            let mut lower = [[0.; 4]; 4];
            for (i, row) in lower.iter_mut().enumerate() {
                row[i] = 1.;
            }
            let mut upper = lower;
            let below = Convex::build(&points, &triangles, &lower);
            for overlap in [-0.03f32, -0.01, 0.005, 0.02, 0.05, 0.1] {
                upper[3] = [0.01, height - overlap, 0.02, 1.];
                let above = Convex::build(&points, &triangles, &upper);
                let hits = convex_contacts(&above, &below, 0.02, 4);
                if overlap < -0.02 {
                    assert!(hits.is_empty());
                    continue;
                }
                assert_eq!(hits.len(), 4, "{primitive:?} {overlap}");
                for h in hits {
                    assert!(
                        h.normal[1] > 0.999,
                        "{primitive:?} {overlap} {:?}",
                        h.normal
                    );
                    assert!((h.penetration - (overlap + 0.02)).abs() < 1e-4);
                }
            }
        }
    }

    /// A tyre leaning 24 degrees and sunk into the one it lies on (row 317):
    /// its deepest point must be in the contact list, or nothing pushes the
    /// two apart. A list of four, the former budget, can fill without it.
    #[test]
    fn a_leaning_tyre_sunk_into_another_lists_its_deepest_contact() {
        let (radius, half_height, margin) = (0.3f32, 0.08f32, 0.01f32);
        let directions = std::array::from_fn(|i| {
            let (y, a) = (1. - (i as f32 + 0.5) / 22., i as f32 * 2.399_963);
            let r = (1. - y * y).sqrt();
            [r * a.sim_cos(), y, r * a.sim_sin(), 0.]
        });
        let query = convex_distance::ContactSettings { margin, directions };
        // Yaw, then a lean of `lean` towards the heading `way`.
        let placed = |yaw: f32, lean: f32, way: f32, at: [f32; 3]| -> Matrix {
            let up = [lean.sim_sin() * way.sim_cos(), lean.sim_cos(), lean.sim_sin() * way.sim_sin()];
            let s = [yaw.sim_cos(), 0., yaw.sim_sin()];
            let d = s[0] * up[0] + s[2] * up[2];
            let x: [f32; 3] = std::array::from_fn(|j| s[j] - d * up[j]);
            let l = (x[0] * x[0] + x[1] * x[1] + x[2] * x[2]).sqrt();
            let x = x.map(|v| v / l);
            let z = [x[1] * up[2] - x[2] * up[1], x[2] * up[0] - x[0] * up[2], x[0] * up[1] - x[1] * up[0]];
            [[x[0], x[1], x[2], 0.], [up[0], up[1], up[2], 0.], [z[0], z[1], z[2], 0.], [at[0], at[1], at[2], 1.]]
        };
        // How far the cylinder at `m` reaches along `n`.
        let reach = |m: &Matrix, n: [f32; 4]| {
            let c = (0..3).map(|j| m[1][j] * n[j]).sum::<f32>();
            (0..3).map(|j| m[3][j] * n[j]).sum::<f32>() + half_height * c.abs() + radius * (1. - c * c).max(0.).sqrt()
        };
        let missed = |capacity: usize| {
            let (mut poses, mut missed) = (0, 0);
            for i in 0..720 {
                let (way, yaw) = (i as f32 * 0.061, i as f32 * 0.37);
                let (lean, slide) = (0.35 + 0.1 * (i % 7) as f32 / 6., 0.02 * (i % 5) as f32);
                let sunk = 0.05 + 0.03 * (i % 4) as f32;
                let y = half_height * (1. + lean.sim_cos()) + radius * lean.sim_sin() - sunk;
                let lower = placed(yaw * 1.7, 0.03, way + 1., [0.; 3]);
                let upper = placed(yaw, lean, way, [slide * way.sim_sin(), y, slide * way.sim_cos()]);
                let shape = RoundShape::Cylinder(CylinderShape { matrix: lower, radius, half_height, margin });
                let hull = convex_distance::Hull::Cylinder { radius, half_height };
                let hits = round_contacts::pair_contacts(hull, upper, &shape, &query, capacity).unwrap();
                let Some(first) = hits.first() else { continue };
                let n = first.normal;
                let depth = reach(&lower, n) + reach(&upper, n.map(|v| -v)) + 2. * margin;
                let listed = hits.iter().map(|h| h.penetration).fold(0., f32::max);
                poses += 1;
                missed += usize::from(listed < 0.5 * depth);
            }
            (poses, missed)
        };
        let (all, four) = (missed(PIECE_CONTACTS), missed(4));
        println!("poses, without their deepest contact: {all:?}, with four: {four:?}");
        assert!(all.0 > 600 && all.1 == 0, "{all:?}");
        assert!(four.1 > 0, "{four:?}");
    }

    /// Two crates (AE8AD0, row 12): they touch as soon as their two margins
    /// meet, and are pushed apart upwards at any overlap.
    #[test]
    fn a_box_piece_meets_another_at_the_sum_of_their_margins() {
        let mut upper: Matrix = std::array::from_fn(|r| std::array::from_fn(|c| f32::from(r == c)));
        let crate_ = PieceSpec::loose_panel([0.94, 0.47, 0.6], 0.02, 20., 0.2, upper).unwrap();
        let shape = &crate_.shapes[0];
        let lower = shape.block(&upper).unwrap();
        // 44 even directions, as the original's table has.
        let directions = std::array::from_fn(|i| {
            let (y, a) = (1. - (i as f32 + 0.5) / 22., i as f32 * 2.399_963);
            let r = (1. - y * y).sqrt();
            [r * a.sim_cos(), y, r * a.sim_sin(), 0.]
        });
        let query = convex_distance::ContactSettings { margin: shape.shell, directions };
        for overlap in [-0.05f32, -0.035, -0.01, 0.02, 0.1] {
            upper[3] = [0.01, 0.47 - overlap, 0.02, 1.];
            let hits = box_contacts::contacts(shape.collider(), upper, &lower, &query, 4).unwrap();
            // Two margins of 0.02 reach 0.04, one would reach 0.02.
            assert_eq!(hits.is_empty(), overlap < -0.04, "{overlap}");
            for h in &hits {
                assert!(h.normal[1].abs() > 0.99, "{overlap} {:?}", h.normal);
                assert!((h.penetration - (overlap + 0.04)).abs() < 5e-3, "{overlap} {}", h.penetration);
            }
        }
    }

    /// Each round piece's drawn mesh (its anchor's draws in the damage
    /// renderable's frame, `Renderables::draws_in`, as grid-app places them)
    /// is centred on its collision cylinder (F564). With the anchor's own
    /// transform only (`draws`), every Detroit and Nürburgring tyre was drawn
    /// 0.6 m to the side and 0.54 m below its body: sunk into the road at
    /// rest, in the air once it tilted.
    /// Every piece of every breakable on the phone tracks' routes
    /// (Nürburgring, Detroit, Le Mans, Donington) gets a draw (its anchor's
    /// draws in the damage renderable's frame, `Renderables::draws_in`, as
    /// grid-app places them), and that draw sits on its collision shape:
    /// a round piece's mesh is centred on its cylinder or sphere and fills
    /// it, a box piece's mesh centre lies inside its box (F564, F566).
    /// F564 found every Detroit and Nürburgring tyre drawn 0.6 m off its
    /// body; Nürburgring's tyrewall_black_yok (a BUNDLENODE renderable) and
    /// close_drift_flag (a skinned mesh) pieces were not drawn at all.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT"]
    fn breakable_pieces_draw_on_their_bodies() {
        let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
        let root = Path::new(&root);
        let mut failures = Vec::new();
        let (mut checked, mut geometryless) = (0, 0);
        for (track, routes) in [
            ("europe/nurburgring", 0..4),
            ("usa/detroit", 0..10),
            ("europe/le_mans", 0..2),
            ("europe/donington", 0..4),
        ] {
            let mut seen = std::collections::BTreeSet::new();
            let first = Route::new(&format!("tracks/{track}/route_0")).unwrap();
            let bytes = grid_formats::game_fs::read(root.join(first.track_file("objects.pssg"))).unwrap();
            let tree = pssg::read_tree(&bytes).unwrap();
            let sources = grid_formats::mesh::read_object_meshes(&tree).unwrap();
            let renderables = grid_formats::scene::Renderables::new(&tree, &sources).unwrap();
            // grid-app needs each piece material's diffuse binding.
            let bound: std::collections::BTreeSet<&[u8]> =
                (grid_formats::material::read_texture_bindings(&tree).unwrap().into_iter())
                    .filter(|b| b.sampler == b"TDiffuseAlphaMap")
                    .map(|b| b.shader)
                    .collect();
            for r in routes {
                let route = Route::new(&format!("tracks/{track}/route_{r}")).unwrap();
                let props = Props::read_route(root, &route).unwrap();
                let catalog = Catalog::read(root, &route, &props).unwrap();
                for b in &catalog.breakables {
                    if !seen.insert(b.template.clone()) {
                        continue;
                    }
                    for (k, piece) in b.pieces.iter().enumerate() {
                        let what = format!("{track} route_{r} {} piece {k} ({})", b.template, piece.anchor);
                        let draws = renderables
                            .draws_in(piece.renderable.as_bytes(), piece.anchor.as_bytes());
                        let draws = match draws {
                            Ok(d) if !d.is_empty() => d,
                            // The Armco main sections' link post carries no
                            // geometry of its own: nothing to draw.
                            Ok(_) if piece.anchor.ends_with("section_dam_link1") => {
                                geometryless += 1;
                                continue;
                            }
                            other => {
                                failures.push(format!("{what}: no draw {:?}", other.map(|d| d.len())));
                                continue;
                            }
                        };
                        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
                        let p = piece.pose;
                        for draw in &draws {
                            if !bound.contains(draw.material) {
                                failures.push(format!("{what}: material {} unbound", String::from_utf8_lossy(draw.material)));
                            }
                            let m = grid_formats::scene::compose(&draw.transform, &b.placement);
                            for v in draw.indices.iter().map(|&i| i as usize) {
                                let w = grid_formats::scene::transform_point(
                                    &m,
                                    sources[draw.source].positions[v],
                                );
                                let d = [w[0] - p[3][0], w[1] - p[3][1], w[2] - p[3][2]];
                                for r in 0..3 {
                                    let l = (0..3).map(|j| d[j] * p[r][j]).sum::<f32>();
                                    lo[r] = lo[r].min(l);
                                    hi[r] = hi[r].max(l);
                                }
                            }
                        }
                        let mid: [f32; 3] = std::array::from_fn(|r| (lo[r] + hi[r]) * 0.5);
                        let half: [f32; 3] = std::array::from_fn(|r| (hi[r] - lo[r]) * 0.5);
                        let ok = match piece.shapes.first().map(|s| (s.primitive, s.local)) {
                            // A shapeless piece (the flag's base) only
                            // carries its mesh.
                            None => mid.iter().all(|v| v.abs() < 0.05),
                            // Several shapes: the mesh centre lies in the
                            // union of their bounds in the body frame.
                            Some((_, Some(_))) => {
                                let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
                                for s in &piece.shapes {
                                    let m = s.local.unwrap();
                                    let h = match s.primitive {
                                        Primitive::Box(size) => size.map(|v| v * 0.5),
                                        Primitive::Cylinder { radius, height } => [radius, height * 0.5, radius],
                                        Primitive::Sphere { radius } => [radius; 3],
                                    };
                                    for r in 0..3 {
                                        let e = (0..3).map(|k| (m[k][r] * h[k]).abs()).sum::<f32>();
                                        lo[r] = lo[r].min(m[3][r] - e);
                                        hi[r] = hi[r].max(m[3][r] + e);
                                    }
                                }
                                // A post's mesh may stand on its shapes (Le
                                // Mans' foam post: a 9 cm base under a
                                // 33 cm mesh), as a single box's may.
                                let inside = |r: usize, v: f32| v >= lo[r] - 0.05 && v <= hi[r] + 0.05;
                                inside(0, mid[0])
                                    && inside(2, mid[2])
                                    && (inside(1, mid[1]) || inside(1, mid[1] - half[1]))
                            }
                            Some((primitive, None)) => match primitive {
                            // A tyre fills its cylinder: radius across, height
                            // along. A post's mesh (Donington's Armco link,
                            // 1.01 m on a 0.76 m cylinder) may stand above it.
                            Primitive::Cylinder { radius, height } => {
                                mid[0].abs() < 0.05
                                    && mid[2].abs() < 0.05
                                    && mid[1].abs() < 0.05_f32.max(0.2 * height)
                                    && (half[0] - radius).abs() < 0.06
                                    && (half[2] - radius).abs() < 0.06
                                    && half[1] > height * 0.5 - 0.06
                                    && half[1] < height * 0.5 + 0.06_f32.max(0.2 * height)
                            }
                            // A shapeless piece (radius 0, the flag's base) only
                            // carries its mesh.
                            Primitive::Sphere { radius } => {
                                mid.iter().all(|v| v.abs() < 0.05)
                                    && (radius == 0. || half.iter().all(|h| (h - radius).abs() < 0.06))
                            }
                            // Le Mans' left Armco end post is authored 0.13 m
                            // beside its 4.7 cm box (the right-hand end's
                            // post has three shapes and fits).
                            Primitive::Box(_) if piece.anchor == "armco_02_end_left_dam_link1" => {
                                (mid[0] + 0.13).abs() < 0.01
                            }
                            // A mesh may also stand on its box: Le Mans'
                            // green foam post top (a 0.33 m mesh on a 2 cm
                            // plate, breakable since F804).
                            Primitive::Box(size) => {
                                let inside = |r: usize, v: f32| v.abs() <= size[r] * 0.5 + 0.05;
                                inside(0, mid[0])
                                    && inside(2, mid[2])
                                    && (inside(1, mid[1]) || inside(1, mid[1] - half[1]))
                            }
                            },
                        };
                        if !ok {
                            let shapes: Vec<_> = piece.shapes.iter().map(|s| (s.primitive, s.local.map(|m| m[3]))).collect();
                            failures.push(format!("{what}: mesh centre {mid:?} half {half:?} shapes {shapes:?}"));
                        }
                        checked += 1;
                    }
                }
            }
        }
        eprintln!("checked {checked} pieces, {geometryless} without geometry");
        for f in &failures {
            eprintln!("{f}");
        }
        assert!(checked > 100, "{checked}");
        assert!(failures.is_empty(), "{} of {} pieces fail", failures.len(), checked + failures.len());
    }

    /// grid-app draws a damage renderable's skinned meshes blended over their
    /// joints (`Renderables::skins_in`, F710; the per-joint split left
    /// slivers once an Armco rail bent). Every weighted joint follows a
    /// piece, the weights sum to one, and at rest each blended vertex sits
    /// where the per-joint split drew it.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT"]
    fn skinned_damage_meshes_blend_to_their_pieces_at_rest() {
        let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
        let root = Path::new(&root);
        let mut failures = Vec::new();
        let mut skins = 0;
        for (track, routes) in [
            ("europe/nurburgring", 0..4),
            ("usa/detroit", 0..10),
            ("europe/le_mans", 0..2),
            ("europe/donington", 0..4),
            ("usa/washington", 0..10),
        ] {
            let mut seen = std::collections::BTreeSet::new();
            let first = Route::new(&format!("tracks/{track}/route_0")).unwrap();
            let bytes = grid_formats::game_fs::read(root.join(first.track_file("objects.pssg"))).unwrap();
            let tree = pssg::read_tree(&bytes).unwrap();
            let sources = grid_formats::mesh::read_object_meshes(&tree).unwrap();
            let renderables = grid_formats::scene::Renderables::new(&tree, &sources).unwrap();
            for r in routes {
                let route = Route::new(&format!("tracks/{track}/route_{r}")).unwrap();
                let props = Props::read_route(root, &route).unwrap();
                let catalog = Catalog::read(root, &route, &props).unwrap();
                for b in catalog.breakables.iter().filter(|b| seen.insert(b.template.clone())) {
                    let groups: std::collections::BTreeSet<&str> =
                        b.pieces.iter().map(|p| p.renderable.as_str()).collect();
                    for renderable in groups {
                        let anchors: Vec<&[u8]> = (b.pieces.iter())
                            .filter(|p| p.renderable == renderable)
                            .map(|p| p.anchor.as_bytes())
                            .collect();
                        let found = match renderables.skins_in(renderable.as_bytes(), &anchors) {
                            Ok(found) => found,
                            Err(e) => {
                                failures.push(format!("{track} {}: {}", b.template, e.message));
                                continue;
                            }
                        };
                        for skin in found {
                            skins += 1;
                            let what = format!("{track} {} {}", b.template, String::from_utf8_lossy(skin.id));
                            let source = &sources[skin.source];
                            let (bound, weights) = source.skin_weights.as_ref().unwrap();
                            let at = |j: usize, v: [f32; 3]| {
                                let joint = &skin.joints[j];
                                let m = grid_formats::scene::compose(&joint.inverse_bind, &joint.to_root);
                                grid_formats::scene::transform_point(&m, v)
                            };
                            for (v, (&p, (joints, w))) in source.positions.iter().zip(bound.iter().zip(weights)).enumerate() {
                                if (w.iter().sum::<f32>() - 1.).abs() > 1e-3 {
                                    failures.push(format!("{what} vertex {v}: weights {w:?}"));
                                    break;
                                }
                                let mut blended = [0.; 3];
                                for (&j, &weight) in joints.iter().zip(w).filter(|(_, w)| **w > 0.) {
                                    if skin.joints[j as usize].anchor.is_none() {
                                        failures.push(format!("{what}: joint {j} under no piece"));
                                    }
                                    let q = at(j as usize, p);
                                    (0..3).for_each(|k| blended[k] += weight * q[k]);
                                }
                                let main = source.skin_indices.as_ref().unwrap()[v] as usize;
                                let split = at(main, p);
                                if (0..3).any(|k| (blended[k] - split[k]).abs() > 1e-3) {
                                    failures.push(format!("{what} vertex {v}: blended {blended:?} split {split:?}"));
                                    break;
                                }
                            }
                        }
                    }
                }
            }
        }
        failures.dedup();
        for f in &failures {
            eprintln!("{f}");
        }
        assert!(skins > 10, "{skins}");
        assert!(failures.is_empty(), "{} failures over {skins} skins", failures.len());
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn donington_breakables_follow_the_shape_behaviours() {
        let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
        let root = Path::new(&root);
        let route = Route::default();
        let props = Props::read_route(root, &route).unwrap();
        let catalog = Catalog::read(root, &route, &props).unwrap();
        let mut by_template = BTreeMap::<String, (usize, f32, usize)>::new();
        for b in &catalog.breakables {
            let key = if b.template.starts_with("gg_brake_marker") {
                "gg_brake_marker".to_string()
            } else {
                b.template.clone()
            };
            let e = by_template
                .entry(key)
                .or_insert((0, b.threshold, b.pieces.len()));
            e.0 += 1;
            assert_eq!((e.1, e.2), (b.threshold, b.pieces.len()));
            let walls = b.template == "tyre_wall.max";
            let armco = b.template.starts_with("armco");
            assert_eq!(b.explosion, if walls { 0.35 } else { 0. });
            assert_eq!(
                b.joints.len(),
                if walls {
                    7
                } else if armco {
                    6
                } else {
                    0
                }
            );
            if armco {
                // Post to the world, rail 4 to the linked post; the post
                // (`link1` body, piece 0) and the rails take the overrides.
                assert_eq!((b.joints[0].a, b.joints[0].b, b.joints[0].link), (0, None, None));
                assert_eq!((b.joints[5].a, b.joints[5].b, b.joints[5].link), (4, None, Some(1)));
                assert!(b.links.len() <= 1);
                for piece in &b.pieces {
                    assert_eq!(piece.mass, 7000.);
                    assert_eq!(piece.inertia, [2800.; 3]);
                    assert_eq!(piece.body.linear_damping, 14.);
                }
                assert_eq!(b.pieces[0].body.gravity_scale, 1.);
                assert_eq!(b.pieces[1].body.gravity_scale, 0.);
            }
            assert!(
                b.intact
                    .iter()
                    .all(|&k| props.boxes[k].entity == Some(b.entity))
            );
        }
        eprintln!("breakables={by_template:?} unported={:?}", catalog.unported);
        assert_eq!(by_template["gg_brake_marker"], (34, 50., 2));
        assert_eq!(by_template["tyrestack_black.max"], (8, 50., 12));
        assert_eq!(by_template["cushion_blue.max"], (148, 250., 1));
        // Each wall: six blocks joined by seven cDeformableRubber springs,
        // and sixteen loose tyres.
        assert_eq!(by_template["tyre_wall.max"], (588, 1000., 22));
        assert!(!catalog.unported.contains_key("tyre_wall.max"));
        // 243 armco sections in two chains; every post that is a link
        // primary is static at the break.
        assert!(!catalog.unported.contains_key("armco_white_main.max"));
        assert!(!catalog.unported.contains_key("armco_blue_main.max"));
        let armco: Vec<_> =
            catalog.breakables.iter().filter(|b| b.template.starts_with("armco")).collect();
        let links: usize = armco.iter().map(|b| b.links.len()).sum();
        let statics = armco.iter().filter(|b| b.static_pieces[0]).count();
        eprintln!("armco={} links={links} static posts={statics}", armco.len());
        assert_eq!(armco.len(), 243);
        // Each static post has its shapes as route boxes, off until the break.
        for b in &armco {
            assert_eq!(!b.standing[0].is_empty(), b.static_pieces[0], "{}", b.entity);
            assert!(b.standing[1..].iter().all(Vec::is_empty));
            for &k in &b.standing[0] {
                assert_eq!((props.boxes[k].entity, props.boxes[k].post), (Some(b.entity), Some(0)));
                assert!(props.boxes[k].contacts && props.boxes[k].damaged && !props.enabled[k]);
            }
        }
        let board = &catalog
            .breakables
            .iter()
            .find(|b| b.template.starts_with("gg_brake_marker"))
            .unwrap()
            .pieces[0];
        assert!(
            // The box grown by its shell 0.02 (B3D480).
            (board.mass - 70. * 0.98 * 0.51 * 0.2).abs() < 0.01,
            "{}",
            board.mass
        );
    }

    /// [V 0x669C53, 0x62FEB0] outside the drift formats the flags take no
    /// contact: no route box, no breakable. Yokohama Docks route 1 stopped
    /// race fields at a flag base (docs/FIRST_CORNER_LIVE.md §13).
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn close_drift_flags_take_no_contact_outside_drift_events() {
        let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
        let root = Path::new(&root);
        for (path, count) in [
            ("tracks/europe/jarama/route_0", 16),
            ("tracks/japan/yokohama_docks/route_0", 21),
            ("tracks/japan/yokohama_docks/route_1", 16),
        ] {
            let flags = |route: &Route| {
                let props = Props::read_route(root, route).unwrap();
                let catalog = Catalog::read(root, route, &props).unwrap();
                // Scaled flags (Yokohama Docks: all 16 of route 1, 4 of route 0) are
                // ported too (0x7CD3F0).
                assert!(
                    !catalog
                        .unported
                        .keys()
                        .any(|k| k.contains("close_drift_flag")),
                    "{:?}",
                    catalog.unported
                );
                let boxes = props.boxes.iter().filter(|b| b.template.contains("close_drift_flag")).count();
                let breakables =
                    catalog.breakables.iter().filter(|b| b.template.contains("close_drift_flag")).count();
                (boxes, breakables)
            };
            let race = Route::new(path).unwrap();
            assert_eq!(flags(&race), (0, 0), "{path}");
            let (boxes, breakables) = flags(&race.with_drift_flags());
            assert!(boxes > 0, "{path}");
            if count > 0 {
                assert_eq!(breakables, count, "{path}");
            }
        }
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn jarama_close_drift_flags_break_into_a_static_base_and_a_phantom_pole() {
        let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
        let root = Path::new(&root);
        let route = Route::new("tracks/europe/jarama/route_0").unwrap().with_drift_flags();
        let props = Props::read_route(root, &route).unwrap();
        let catalog = Catalog::read(root, &route, &props).unwrap();
        assert!(!catalog.unported.contains_key("close_drift_flag.max"), "{:?}", catalog.unported);
        let flags: Vec<_> =
            catalog.breakables.iter().filter(|b| b.template == "close_drift_flag.max").collect();
        assert_eq!(flags.len(), 16);
        for b in flags {
            // The pole (bPhantom) and the base (bHeavy) of the intact body.
            assert_eq!(b.limits, vec![(50., 0.), (2000., 0.)]);
            // The damage state: the static base's two shapes as route boxes,
            // off until the break.
            assert_eq!(b.damaged.len(), 2);
            assert!(b.damaged.iter().all(|&k| props.boxes[k].damaged && !props.enabled[k]));
            assert_eq!(b.bodies, ["close_drift_flag_obj_02_rigidbody", "close_drift_flag_obj_01_rigidbody"]);
            assert_eq!(b.static_pieces, [false, true]);
            // The pole collides with nothing and floats on its spring.
            let pole = &b.pieces[0];
            assert!(!pole.collides());
            assert_eq!(pole.limit, f32::MAX);
            assert_eq!((pole.body.gravity_scale, pole.body.linear_damping), (0., 0.));
            assert!((pole.mass - 70. * std::f32::consts::PI * 0.12 * 0.12 * 2.97).abs() < 0.05, "{}", pole.mass);
            // Base to the world: a static A, no joint. Base to pole: swapped,
            // the pole held to the base's fixed object; the post.
            let joints: Vec<_> = b.joints.iter().map(|j| (j.a, j.b, j.link)).collect();
            assert_eq!(joints, [(1, None, None), (0, Some(1), None)]);
            assert_eq!(b.posts, [1]);
        }
    }

    /// 0x7CD3F0/0x7C6350: a scaled entity's bodies sit at its unit rows and
    /// its scale goes into the shapes (the Nürburgring tyre stacks, 0.9718).
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn nurburgring_scaled_tyre_stacks_carry_their_scale_in_the_shapes() {
        let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
        let root = Path::new(&root);
        let route = Route::new("tracks/europe/nurburgring/route_0").unwrap();
        let props = Props::read_route(root, &route).unwrap();
        let catalog = Catalog::read(root, &route, &props).unwrap();
        let mut unit = BTreeMap::<(String, usize), Primitive>::new();
        let mut scaled = Vec::new();
        for b in &catalog.breakables {
            let (_, lengths) = split_scale(&matrix(&b.placement));
            for (s, p) in b.pieces.iter().enumerate() {
                for i in 0..3 {
                    assert!(
                        (dot3(p.pose[i], p.pose[i]).sqrt() - 1.).abs() < 1e-5,
                        "{:?}",
                        p.pose
                    );
                }
                if b.template.starts_with("tyrestack") {
                    // sRubber d700 over the scaled cylinder grown by its shell.
                    assert_eq!(p.mass, mass_properties(p.shapes[0].primitive, 700., p.shapes[0].shell).0);
                }
                if lengths.iter().all(|l| (l - 1.).abs() < 1e-4) {
                    unit.extend(p.primitive().map(|q| ((b.template.clone(), s), q)));
                } else if b.template.starts_with("tyrestack") {
                    // Uniform: the entity scale, not a shear.
                    assert!(lengths.iter().all(|l| (l - lengths[0]).abs() < 1e-4));
                    assert!((lengths[0] - 0.9718).abs() < 1e-3, "{lengths:?}");
                    scaled.extend(p.primitive().map(|q| (b.template.clone(), s, lengths[0], q)));
                }
            }
        }
        let mut counts = BTreeMap::<&str, usize>::new();
        for (template, s, k, primitive) in &scaled {
            *counts.entry(template).or_default() += 1;
            let Some(&reference) = unit.get(&(template.clone(), *s)) else {
                continue;
            };
            let close = |a: f32, b: f32| (a - b * k).abs() < 1e-4 * b.abs().max(1.);
            match (*primitive, reference) {
                (
                    Primitive::Cylinder { radius, height },
                    Primitive::Cylinder {
                        radius: r,
                        height: h,
                    },
                ) => {
                    assert!(
                        close(radius, r) && close(height, h),
                        "{template} {primitive:?} {reference:?}"
                    );
                }
                (Primitive::Box(d), Primitive::Box(r)) => {
                    assert!(
                        (0..3).all(|i| close(d[i], r[i])),
                        "{template} {primitive:?} {reference:?}"
                    );
                }
                _ => {}
            }
        }
        eprintln!("scaled={counts:?} unported={:?}", catalog.unported);
        assert_eq!(counts["tyrestack_white.max"] % 12, 0);
        assert!(counts.contains_key("tyrestack_red.max"));
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT and GRID_CONTACT_DIRECTIONS (private CD01)"]
    fn a_hull_against_a_prop_box_keeps_its_road_contacts() {
        // Soak seed 9 (F342): a board standing against a static prop box got
        // all its track slots from the box and slid down through the road.
        let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
        let root = Path::new(&root);
        let table = grid_formats::game_fs::read(std::env::var_os("GRID_CONTACT_DIRECTIONS").unwrap()).unwrap();
        let mut runtime = crate::source_vehicle::Runtime::lacetti(root, "slot_00", 200679).unwrap();
        let geometry = runtime.prepare_body_geometry(root, &table).unwrap();
        let track = runtime.track();
        let query = convex_distance::ContactSettings {
            margin: 0.02,
            directions: geometry.query().directions,
        };
        let (points, triangles) = hull(Primitive::Box([0.3, 0.8, 0.3]));
        let mesh = collision_mesh::build(&points, &triangles, 0).unwrap();
        let mut cache = grid_world::rectangle_cull::Cache::default();
        // A pair capacity a box and this hull can fill.
        const PAIR: usize = 8;
        let (mut full, mut with_road) = (0, 0);
        for b in track.props().unwrap().boxes.iter() {
            // A hull straddling the box's -x face, 0.1 m into the road under it.
            let (x, z) = (b.bounds[0], 0.5 * (b.bounds[2] + b.bounds[5]));
            let (top, bottom) = (b.bounds[4] + 1., b.bounds[1] - 2.);
            let Some(hit) = track
                .query([x, top, z, 1.], [x, bottom, z, 1.], &mut cache)
                .unwrap()
                .hit
            else {
                continue;
            };
            let road = top + (bottom - top) * hit.contact.fraction;
            if (road - b.bounds[1]).abs() > 0.3 || b.bounds[4] - road < 1. {
                continue;
            }
            let mut pose: Matrix =
                std::array::from_fn(|r| std::array::from_fn(|c| f32::from(r == c)));
            pose[3] = [x, road + 0.3, z, 1.];
            let count = |pool| {
                let hits = track
                    .body_contacts(&mesh, pose, &query, PAIR, pool, |code| {
                        runtime.surfaces().sheet(code)
                    })
                    .unwrap();
                let props = hits.iter().filter(|h| h.prop.is_some()).count();
                let road = hits
                    .iter()
                    .filter(|h| h.prop.is_none() && h.contact.normal[1] > 0.7)
                    .count();
                (props, road)
            };
            let (props, road) = count(64);
            if props < PAIR {
                continue;
            }
            // The prop pair is full. One shared budget of the same size (the
            // old behaviour) leaves the road nothing; its own pair does not.
            assert_eq!(count(PAIR), (PAIR, 0));
            full += 1;
            with_road += usize::from(road > 0);
        }
        eprintln!("prop boxes with a full pair: {full}, with road contacts: {with_road}");
        assert!(full > 100 && with_road * 10 >= full * 9);
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT and GRID_CONTACT_DIRECTIONS"]
    fn every_brake_marker_board_touches_the_ground_when_it_spawns() {
        // Soak seeds 12, 1012 and 1029 (F345, F351): the lower board of the
        // 150 m marker at (-406.7, -16.0) stands 2.14 cm above the grass,
        // just outside its own 2 cm shell. With road triangles of margin 0
        // it had no ground contact in its first step, a car still inside it
        // pushed it 0.38 m down and it sank through. The original gives road
        // triangles their chunk's 0.02 margin (ROAD_MARGIN), so the board
        // meets the ground from the first step.
        let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
        let root = Path::new(&root);
        let table = grid_formats::game_fs::read(std::env::var_os("GRID_CONTACT_DIRECTIONS").unwrap()).unwrap();
        let mut runtime = crate::source_vehicle::Runtime::lacetti(root, "slot_00", 200679).unwrap();
        let geometry = runtime.prepare_body_geometry(root, &table).unwrap();
        let track = runtime.track();
        let catalog = Catalog::read(root, &Route::default(), track.props().unwrap()).unwrap();
        let mut boards = 0;
        for (i, b) in catalog.breakables.iter().enumerate() {
            if !b.template.starts_with("gg_brake_marker") {
                continue;
            }
            let lower = b
                .pieces
                .iter()
                .min_by(|p, q| p.pose[3][1].total_cmp(&q.pose[3][1]))
                .unwrap();
            let mut ground = 0;
            for shape in &lower.shapes {
                let query = convex_distance::ContactSettings {
                    margin: shape.shell,
                    directions: geometry.query().directions,
                };
                ground += track
                    .body_contacts(
                        shape.collider(),
                        shape.pose(&lower.pose),
                        &query,
                        PIECE_CONTACTS,
                        64,
                        |code| runtime.surfaces().sheet(code),
                    )
                    .unwrap()
                    .into_iter()
                    .filter(|h| h.prop.is_none() && h.contact.normal[1] > 0.9)
                    .count();
            }
            assert!(ground > 0, "breakable {i} at {:?}", lower.pose[3]);
            boards += 1;
        }
        assert_eq!(boards, 34);
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT and GRID_CONTACT_DIRECTIONS"]
    fn no_piece_spawns_pressed_down_by_a_basic_entity() {
        // Long Beach soak seeds 1..12 and 17..20 (F354): the tyre stacks stand
        // in front of concrete_fence_* walls whose authored stand-in box (F284,
        // replaced by the basic entities' own shapes) reached 0.63 m past the
        // concrete (the catch fence leans out over the track). Their pieces
        // spawned up to 0.76 m inside it, the box pushed them down through the
        // road and they fell out of the world.
        let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
        let root = Path::new(&root);
        let table = grid_formats::game_fs::read(std::env::var_os("GRID_CONTACT_DIRECTIONS").unwrap()).unwrap();
        for path in crate::route::CIRCUITS {
            let route = Route::new(path).unwrap();
            let mut runtime =
                crate::source_vehicle::Runtime::lacetti_on(root, &route, "slot_00", 200679)
                    .unwrap();
            let geometry = runtime.prepare_body_geometry(root, &table).unwrap();
            let track = runtime.track();
            let props = track.props().unwrap();
            let catalog = Catalog::read(root, &route, props).unwrap();
            let (mut pieces, mut touching, mut deepest) = (0, 0, 0f32);
            for b in &catalog.breakables {
                // A shapeless post collides with nothing.
                for p in b.pieces.iter().filter(|p| p.collides()) {
                    pieces += 1;
                    let mut hits = Vec::new();
                    for shape in &p.shapes {
                        let query = convex_distance::ContactSettings {
                            margin: shape.shell,
                            directions: geometry.query().directions,
                        };
                        hits.extend(
                            track
                                .body_contacts(shape.collider(), shape.pose(&p.pose), &query, PIECE_CONTACTS, 4096, |code| {
                                    runtime.surfaces().sheet(code)
                                })
                                .unwrap(),
                        );
                    }
                    for h in hits {
                        // Basic-entity boxes are the prop boxes without an entity.
                        if h.prop.is_none_or(|k| props.boxes[k].entity.is_some()) {
                            continue;
                        }
                        touching += 1;
                        deepest = deepest.max(h.contact.penetration);
                        // Up to 0.1 m allowed: a Shibuya cushion_combo_a piece
                        // (breakable since F789) spawns 0.04 m into the
                        // underside of a raised barrier_meshfence_long box.
                        assert!(
                            h.contact.normal[1] > -0.5 || h.contact.penetration < 0.1,
                            "{path} {} at {:?}: {:?} {}",
                            b.template,
                            p.pose[3],
                            h.contact.normal,
                            h.contact.penetration
                        );
                    }
                }
            }
            println!("{path}: {pieces} pieces, {touching} basic-entity contacts, deepest {deepest}");
            if path == crate::route::LONG_BEACH {
                // 1330 piece/stand-in pairs up to 0.76 m deep before F357.
                assert!(pieces > 1000 && deepest < 0.15, "{deepest}");
            }
        }
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT and GRID_CONTACT_DIRECTIONS"]
    fn only_sunk_tyre_stacks_spawn_pieces_pressed_down_by_the_road() {
        // Jarama soak seed 24 (F361): tyrestack_yell_double entity 1297 is
        // authored 0.27 m into the rising verge, and its bottom tyre (piece
        // 14, body 90 in the replay) starts with its centre 3 cm below the
        // road. The road triangles press it down at its spawn pose
        // (docs/ROBUSTNESS_RESEARCH.md); grid-soak counts such a loss as
        // expected. Since F804 the Yokohama Docks route_0 chevron signs
        // (animated_chevron_a/_b, one piece of four boxes) break: their
        // spawn pose is the authored shape pose, and their feet (0.2 m tall
        // boxes) are authored half sunk into the road, 0.13 m deep both up
        // and down. Milan has one cone and Shibuya one railing (below). No
        // other piece on the other circuits is pressed by the road.
        let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
        let root = Path::new(&root);
        let table = grid_formats::game_fs::read(std::env::var_os("GRID_CONTACT_DIRECTIONS").unwrap()).unwrap();
        for path in crate::route::CIRCUITS {
            let route = Route::new(path).unwrap();
            let mut runtime =
                crate::source_vehicle::Runtime::lacetti_on(root, &route, "slot_00", 200679)
                    .unwrap();
            let geometry = runtime.prepare_body_geometry(root, &table).unwrap();
            let track = runtime.track();
            let catalog = Catalog::read(root, &route, track.props().unwrap()).unwrap();
            let mut road = Vec::new();
            for b in &catalog.breakables {
                for (k, p) in b.pieces.iter().enumerate().filter(|(_, p)| p.collides()) {
                    let pressed =
                        spawn_pressed(p, &b.intact, track, runtime.surfaces(), geometry.query())
                            .unwrap();
                    if pressed == Some(Pressed::Road) {
                        road.push((b.entity, k, b.template.clone()));
                    }
                }
            }
            println!("{path}: {} pieces pressed down by the road", road.len());
            if path == crate::route::JARAMA {
                assert!(road.contains(&(1297, 14, "tyrestack_yell_double.max".into())));
                assert!(road.iter().all(|r| r.2.starts_with("tyrestack_")), "{road:?}");
            } else if path == crate::route::YOKOHAMA {
                assert!(road.iter().all(|r| r.2.starts_with("animated_chevron_")), "{road:?}");
            } else if path == crate::route::MILAN {
                // One traffic cone (breakable since F804): its 2 cm base
                // plate touches a steep road triangle 3.5 mm deep (normal
                // y -0.59) at its authored pose.
                assert_eq!(road, [(831, 0, "gg_barrier_cone_02_f.max".into())]);
            } else if path == crate::route::SHIBUYA {
                // One plastic railing (breakable since F804): its 4 cm foot
                // plate is authored 4.3-6.4 cm into the road, so the road
                // pushes it out downwards (normal y -1.0).
                assert_eq!(road, [(349, 0, "railing_plastic_combo.max".into())]);
            } else if path != crate::route::NURBURGRING {
                assert!(road.is_empty(), "{path}: {road:?}");
            }
        }
    }

    #[test]
    fn a_piece_lost_below_the_world_is_held_until_reset() {
        let mut world = PropWorld::new(Catalog::default());
        world.pieces = (0..2)
            .map(|k| Piece {
                breakable: 0,
                spec: 0,
                body: k + 1,
                token: k as u32 + 2,
            })
            .collect();
        let mut bodies = vec![[0u32; 0x424 / 4]; 3];
        let at = |b: &mut contact_groups::Body, y: f32, vy: f32| {
            set(b, 0x1d0 + 52, y);
            set(b, 0x224, vy);
            set(b, 0x210, 3.);
        };
        at(&mut bodies[1], -20. - LOST_DEPTH - 0.5, -40.);
        at(&mut bodies[2], -20. - LOST_DEPTH + 0.5, -40.);
        world.hold_lost(&mut bodies, -20.);
        assert!(world.is_lost(1) && !world.is_lost(2));
        assert_eq!(f(&bodies[1], 0x224), 0.);
        assert_eq!(f(&bodies[1], 0x210), 0.);
        assert_eq!(f(&bodies[1], 0x1d0 + 52), -20. - LOST_DEPTH - 0.5);
        assert_eq!(f(&bodies[2], 0x224), -40.);
        // The next step moves it again; holding puts it back.
        at(&mut bodies[1], -200., -0.2);
        world.hold_lost(&mut bodies, -20.);
        assert_eq!(f(&bodies[1], 0x1d0 + 52), -20. - LOST_DEPTH - 0.5);
        assert_eq!(f(&bodies[1], 0x224), 0.);
        world.reset(&mut []).unwrap();
        assert!(!world.is_lost(1));
    }

    #[test]
    fn detect_reports_the_hits_and_the_break_speed_for_the_sounds() {
        let mut world = PropWorld::new(Catalog {
            breakables: vec![breakable("cone_a.max")],
            unported: BTreeMap::new(),
        });
        let mut contact = [0u32; 0x80 / 4];
        contact[0x28 / 4] = 1;
        contact[0x2c / 4] = 9;
        set(&mut contact, 0x3c, 80.);
        set(&mut contact, 0x50, 4.);
        set(&mut contact, 0x60, 1.);
        let mut body = [0u32; 0x424 / 4];
        set(&mut body, 0x220, -12.);
        let record = |prop| (0, PropContact { contact, prop, body: 0 });
        // Box 3 belongs to no breakable: a hit, no break.
        world.detect(&[contact], &[record(3)], &[body]);
        assert_eq!(world.hits, [PropHit { car: 0, prop: 3, point: [4., 0., 0.], impact: 80. }]);
        assert!(!world.has_pending());
        // Box 0 is the cone's: the break waits with the closing speed.
        world.detect(&[contact], &[record(0)], &[body]);
        assert_eq!(world.hits.len(), 1);
        assert_eq!(world.pending, [(0, [0.; 4], 80., 12.)]);
        // A record the pool did not keep is no hit.
        world.detect(&[], &[record(0)], &[body]);
        assert!(world.hits.is_empty());
    }

    #[test]
    fn a_held_lost_wheel_stays_with_its_body_when_a_break_adds_pieces() {
        // Le Mans 24 Hours tick 30430 (FIDELITY_BACKLOG row 90): a break
        // appended armco pieces while lost wheels were held; the wheels'
        // held poses, 1 km away, went to the new pieces.
        let mut world = PropWorld::new(Catalog::default());
        let piece = |body: usize| Piece {
            breakable: 0,
            spec: 0,
            body,
            token: body as u32 + 1,
        };
        world.pieces = vec![piece(1)];
        world.wheels = vec![LooseWheel {
            car: 0,
            wheel: 2,
            panel: None,
            caliper: false,
            spec: std::sync::Arc::new(
                PieceSpec::loose_wheel(0.3, 0.2, 20., std::array::from_fn(|r| {
                    std::array::from_fn(|c| f32::from(r == c))
                }))
                .unwrap(),
            ),
            body: 2,
            token: 9,
            car_clear: None,
            hinge: None,
            local: [0.; 3],
        }];
        let mut bodies = vec![[0u32; 0x424 / 4]; 4];
        set(&mut bodies[2], 0x1d0 + 52, -20. - LOST_DEPTH - 1.);
        set(&mut bodies[2], 0x1d0 + 48, 300.);
        world.hold_lost(&mut bodies, -20.);
        assert!(world.is_lost(2));
        // A break adds a piece; it sits on the road.
        world.pieces.push(piece(3));
        set(&mut bodies[3], 0x1d0 + 52, 24.);
        set(&mut bodies[3], 0x1d0 + 48, 1.);
        world.hold_lost(&mut bodies, -20.);
        assert_eq!(f(&bodies[3], 0x1d0 + 52), 24.);
        assert_eq!(f(&bodies[3], 0x1d0 + 48), 1.);
        assert!(!world.is_lost(3) && world.is_lost(2));
        assert_eq!(f(&bodies[2], 0x1d0 + 48), 300.);
    }

    #[test]
    fn a_pinned_part_leaves_the_others_their_car_contacts() {
        let identity: Matrix = std::array::from_fn(|r| std::array::from_fn(|c| f32::from(r == c)));
        let spec = std::sync::Arc::new(PieceSpec::loose_wheel(0.3, 0.2, 20., identity).unwrap());
        let part = |body: usize, car_clear| LooseWheel {
            car: 0,
            wheel: 0,
            panel: None,
            caliper: false,
            spec: spec.clone(),
            body,
            token: body as u32 + 1,
            car_clear,
            hinge: None,
            local: [0.; 3],
        };
        let mut world = PropWorld::new(Catalog::default());
        // A detached panel that still ignores the cars, a lost wheel, a panel.
        world.wheels = vec![part(1, Some(0.)), part(2, None), part(3, Some(0.))];
        world.pin(&[1], &[[0u32; 0x424 / 4]; 4], &mut []);
        assert_eq!(world.colliding(), [2, 3]);
        let ignores: Vec<bool> = (world.colliding().iter())
            .map(|body| world.ignores_cars().contains(body))
            .collect();
        assert_eq!(ignores, [false, true]);
    }

    #[test]
    fn explosion_scatter_is_seeded_and_zero_without_impulse() {
        assert_eq!(explosion_velocity([1., 2., 3.], [0.; 4]), [0.; 4]);
        let e = [0., 0., -3., 0.];
        let a = explosion_velocity([10.5, 1., -7.25], e);
        assert_eq!(a, explosion_velocity([10.5, 1., -7.25], e));
        // Bounded by the seeded fraction of |e| plus a quarter perpendicular.
        let length = dot3(a, a).sqrt();
        assert!(length <= 3. * 1.25 + 1e-4, "{a:?}");
        assert!(a[2] <= 0.);
    }

    #[test]
    fn piece_body_carries_mass_pose_and_body_properties() {
        let (points, triangles) = hull(Primitive::Box([1., 1., 1.]));
        let mut pose = [[0.; 4]; 4];
        for (i, row) in pose.iter_mut().enumerate() {
            row[i] = 1.;
        }
        pose[3] = [5., 2., -3., 1.];
        let spec = PieceSpec {
            renderable: String::new(),
            anchor: String::new(),
            pose,
            mass: 70.,
            inertia: [70. / 6.; 3],
            body: physparams::Body {
                sphericalise: 0.,
                spherical_radius: 1.,
                spherical_mass: 1.,
                max_angular_velocity: [f32::INFINITY; 3],
                max_linear_speed: f32::INFINITY,
                angular_damping: [1.; 3],
                linear_damping: 1.,
                forward_air_resistance: [0.; 3],
                backward_air_resistance: [0.; 3],
                linear_stationary: 0.3,
                angular_stationary: 0.3,
                wake_up_force: 0.,
                wake_up_torque: 0.,
                turn_off_time: 1.,
                gravity_scale: 1.,
            },
            limit: DESCRIPTOR_EC,
            shapes: vec![PieceShape {
                primitive: Primitive::Box([1., 1., 1.]),
                shell: 0.02,
                local: None,
                hull: collision_mesh::build(&points, &triangles, 0).unwrap(),
                round: false,
                reach: reach(&points),
                points,
                triangles,
            }],
        };
        let (body, (inverse_mass, inverse_inertia)) =
            piece_body(&spec, [0., 1., 0., 0.], [0.; 4]).unwrap();
        assert!((inverse_mass - 1. / 70.).abs() < 1e-6);
        assert!((inverse_inertia[0][0] - 6. / 70.).abs() < 1e-5);
        assert_eq!(body_pose(&body)[3], [5., 2., -3., 1.]);
        assert_eq!(f(&body, 0x224), 1.);
        assert_eq!(f(&body, 0x3f8), 1.);
        assert_eq!(f(&body, 0x3d4), 1.);
        assert_eq!(f(&body, 0x3b4), 1.);
    }
}
