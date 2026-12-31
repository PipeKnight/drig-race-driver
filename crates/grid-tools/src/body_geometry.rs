//! Selected source moving mesh to cold Donington body contacts.
//! Private sampling preparation and complete original shape/material factories
//! remain external. No proprietary values are embedded in this adapter.
use crate::{contact_surfaces::Surfaces, track::Track};
use grid_formats::{binxml, car_collision};
use grid_world::{Error, collision_mesh, contact_groups, convex_distance, physical_pose};

/// Contacts per shape pair (props, boundary sheet, each road chunk): the
/// original `maxContactsPerCollision` (F318 A32, row 289).
const PAIR_CONTACTS: usize = grid_world::MAX_CONTACTS_PER_COLLISION;

/// The car hull's shape margin (+0x220). Car factory A01960 gives the hull
/// shape 0.125 when no other car is within 8 to 10 m (flag car+0x20FB4,
/// A03030) and 0.02 otherwise, but builds the matching hull pieces with
/// 0x9E0240 (0.125, 0.02) or (0.02, 0.02), which moves every outer piece face
/// by `0.02 - margin`. Both variants put the flat contact surface 0.02 m
/// outside the pieces; they differ in how round the edges are. The player's
/// car has the 0.125 slabs ([`crate::car_slabs`]) while it is alone, every
/// other car and the player's near one this single hull
/// (COLLISION_GAPS_RESEARCH A6).
pub const HULL_MARGIN: f32 = 0.02;

/// How far the box of `PredictiveWakeUp` runs ahead of the car, in frames of
/// its motion (0xCB5074).
const AHEAD: f32 = f32::from_bits(0x3f8c_cccd);

/// The original's collision floor lift (0x9E0240 at 0x9E0674..0x9E072A [V]):
/// the operation order and single-precision rounding of the original.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FloorLift {
    bottom: f32,
    height: f32,
    inverse: f32,
    raised: f32,
}

impl FloorLift {
    /// `bottom`/`roof`: body +0xED68/+0xED94; `clearance`: +0xED60;
    /// `track`: the global set from `additional_ground_clearance`.
    pub fn new(bottom: f32, roof: f32, clearance: f32, track: f32) -> Result<Self, Error> {
        let height = roof - bottom;
        let inverse = 1. / height;
        // 0xD1728C = 0.176, 0xCB0D94 = 9999; the original's compares keep a
        // NaN, as clamp does.
        let g = ((track + f32::from_bits(0x3e34_3958)) - (clearance + bottom)).clamp(0., 9999.);
        let raised = (g + clearance) * inverse;
        if [bottom, roof, clearance, track, inverse, raised]
            .iter()
            .any(|v| !v.is_finite())
            || height <= 0.
        {
            return Err(Error("invalid collision floor lift"));
        }
        Ok(Self {
            bottom,
            height,
            inverse,
            raised,
        })
    }

    pub fn apply(&self, y: f32) -> f32 {
        ((((y - self.bottom) * self.inverse) * (1. - self.raised)) + self.raised) * self.height
            + self.bottom
    }
}

#[derive(Clone)]
pub struct BodyGeometry {
    shape: collision_mesh::MeshShape,
    local: physical_pose::Matrix,
    query: convex_distance::ContactSettings,
    source_points: Vec<[f32; 4]>,
    source_triangles: Vec<[u32; 3]>,
    source_offset: [f32; 4],
    vertical_extents: [f32; 2],
    /// The rounded slabs of the player's car, each a body geometry of its own
    /// without slabs; empty for the other cars.
    slabs: Vec<BodyGeometry>,
    /// Whether the slabs are the shape in use (car +0x20FB4).
    round: bool,
}

impl BodyGeometry {
    /// The convex shapes the car has now: its slabs or its one hull.
    pub fn parts(&self) -> &[Self] {
        if self.round { &self.slabs } else { std::slice::from_ref(self) }
    }

    /// A car that is not the player's has no slabs (+0xBA0 = 1).
    pub fn without_slabs(mut self) -> Self {
        self.slabs = Vec::new();
        self.round = false;
        self
    }

    pub fn is_round(&self) -> bool {
        self.round
    }

    /// Choose the shape; a car without slabs keeps its hull.
    pub fn set_round(&mut self, round: bool) {
        self.round = round && !self.slabs.is_empty();
    }

    /// 0xA03030: whether the player's car has the rounded slabs, from the
    /// squared distance to the nearest other car (`None`: no other car):
    /// beyond 10 m yes, within 8 m no, between them as before.
    pub fn round_at(before: bool, nearest: Option<f32>) -> bool {
        // The search starts from 200.
        let squared = nearest.map_or(200., |d| d.min(200.));
        if squared < 64. {
            false
        } else {
            squared > 100. || before
        }
    }

    /// Atomically rebuild this actual contact geometry, update owned wheels and
    /// publish the reached damage view. This selected independent shape owner
    /// does not emulate the original full car allocator/graphics factory.
    pub fn publish_deformation(
        &mut self,
        state: &grid_world::vehicle_publication::State,
        delta: f32,
    ) -> Result<grid_world::vehicle_publication::State, Error> {
        let (rebuilt, next) = self.deformation_publication(state, delta)?;
        if let Some(geometry) = rebuilt {
            *self = geometry;
        }
        Ok(next)
    }

    /// [`Self::publish_deformation`] without changing this geometry: the
    /// rebuilt geometry, if the publication rebuilds it, and the next state.
    pub fn deformation_publication(
        &self,
        state: &grid_world::vehicle_publication::State,
        delta: f32,
    ) -> Result<(Option<Self>, grid_world::vehicle_publication::State), Error> {
        self.deformation_publication_owned(state.clone(), delta)
    }

    /// [`Self::deformation_publication`] on a state the caller gives up.
    pub fn deformation_publication_owned(
        &self,
        state: grid_world::vehicle_publication::State,
        delta: f32,
    ) -> Result<(Option<Self>, grid_world::vehicle_publication::State), Error> {
        use grid_world::{
            deformation_grid::Grid, deformation_publication, vehicle_publication::VEHICLE_WORDS,
        };
        let b = &state.vehicle;
        if b.len() != VEHICLE_WORDS || ((b[0xc7f0 / 4] >> 16) & 255) > 1 {
            return Err(Error("invalid deformation geometry publication framing"));
        }
        if (b[0xc7f0 / 4] >> 16) & 255 == 0 {
            return Ok((None, deformation_publication::calculate_owned(state, delta)?));
        }
        let dimensions: [usize; 3] = std::array::from_fn(|i| b[0xc714 / 4 + i] as usize);
        if dimensions.iter().any(|d| !(2..=16).contains(d))
            || dimensions.iter().product::<usize>() > 400
        {
            return Err(Error("invalid deformation geometry publication grid"));
        }
        let positions: Vec<_> = (0..dimensions.iter().product::<usize>())
            .map(|i| std::array::from_fn(|j| f32::from_bits(b[(0x4880 + i * 80) / 4 + j])))
            .collect();
        let grid = Grid {
            dimensions,
            spacing: f32::from_bits(b[0xc720 / 4]),
            minimum: std::array::from_fn(|j| f32::from_bits(b[0xc730 / 4 + j])),
            positions: &positions,
        };
        let rebuild_timer = crate::perf::Timer::start(crate::perf::Stage::HullRebuild);
        let mut geometry = self.clone();
        geometry.rebuild_from_deformation(&grid)?;
        drop(rebuild_timer);
        let next = deformation_publication::after_geometry_rebuild_owned(state, delta)?;
        Ok((Some(geometry), next))
    }
    /// Source NED, verified owner layout offset, and locally prepared private
    /// CD01 sampling data. Raw source Y bounds define this selected mesh center.
    /// The raw `collision_main` hull, without the original's floor lift
    /// (diagnostics and the raw-mesh comparisons); driving uses
    /// [`Self::read_on_track`].
    pub fn read(
        ned: &[u8],
        offset: [f32; 4],
        table: &[u8],
    ) -> Result<Self, Box<dyn std::error::Error>> {
        Self::read_lifted(ned, offset, table, None)
    }

    /// [`Self::read`] with the original's collision floor lift (0x9E0240, F406):
    /// every hull point's height is remapped from [bottom, roof] to
    /// [bottom + clearance + g, roof], where clearance is the car's NED
    /// `m_groundClearence` and g = clamp(track + 0.176 − (clearance + bottom),
    /// 0, 9999) with `track` the route's `additional_ground_clearance`
    /// (database `track`, set through 0x997280 from 0x60BEF0). Bottom and roof
    /// are the `collision_main` extremes (body +0xED68/+0xED94).
    pub fn read_on_track(
        ned: &[u8],
        offset: [f32; 4],
        table: &[u8],
        track_clearance: f32,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        Self::read_lifted(ned, offset, table, Some(track_clearance))
    }

    fn read_lifted(
        ned: &[u8],
        offset: [f32; 4],
        table: &[u8],
        track_clearance: Option<f32>,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        if ned.len() > 16 * 1024 * 1024 || table.len() != 712 || &table[..8] != b"CD01\x2c\0\0\0" {
            return Err("invalid source body geometry framing".into());
        }
        let directions: [[f32; 4]; 44] = std::array::from_fn(|i| {
            std::array::from_fn(|j| {
                f32::from_le_bytes(
                    table[8 + i * 16 + j * 4..12 + i * 16 + j * 4]
                        .try_into()
                        .unwrap(),
                )
            })
        });
        if directions.iter().any(|d| {
            let squared = (d[0] * d[0] + d[1] * d[1]) + (d[2] * d[2] + d[3] * d[3]);
            d[3] != 0. || d.iter().any(|x| !x.is_finite()) || !(0.99..=1.01).contains(&squared)
        }) {
            return Err("invalid source body sampling directions".into());
        }
        let doc = binxml::read(ned)?;
        let source = car_collision::read(&doc)?;
        let lift = match track_clearance {
            Some(track) => Some(FloorLift::new(
                source.bounds.min[1],
                source.bounds.max[1],
                car_collision::ground_clearance(&doc)?,
                track,
            )?),
            None => None,
        };
        let points: Vec<_> = source
            .points
            .iter()
            .map(|p| [p[0], lift.map_or(p[1], |l| l.apply(p[1])), p[2], 1.])
            .collect();
        let mesh = collision_mesh::build_from_source(
            &points,
            &source.triangles,
            offset,
            [source.bounds.min[1], source.bounds.max[1]],
            0,
        )?;
        let span = mesh.bytes().len() as u32;
        let shape = mesh.initialize_shape(
            collision_mesh::ShapeSettings {
                span,
                scalar220: HULL_MARGIN,
                layer: 0,
                flag_c0: false,
            },
            0,
        )?;
        let center = offset[1] + (source.bounds.max[1] + source.bounds.min[1]) * 0.5;
        let local = [
            [1., 0., 0., 0.],
            [0., 1., 0., 0.],
            [0., 0., 1., 0.],
            [0., center, 0., 1.],
        ];
        let vertical = [source.bounds.min[1], source.bounds.max[1]];
        let slabs = match lift {
            Some(lift) => crate::car_slabs::build(&doc, &source, lift, crate::car_slabs::ROUND_MARGIN)?
                .into_iter()
                .map(|slab| {
                    let margin = crate::car_slabs::ROUND_MARGIN;
                    let mesh = collision_mesh::build_from_source(&slab.points, &slab.triangles, offset, vertical, 0)?;
                    Ok(Self {
                        shape: Self::shape_of(mesh, margin)?,
                        local,
                        query: convex_distance::ContactSettings { margin, directions },
                        source_points: slab.points,
                        source_triangles: slab.triangles,
                        source_offset: offset,
                        vertical_extents: vertical,
                        slabs: Vec::new(),
                        round: false,
                    })
                })
                .collect::<Result<_, Error>>()?,
            None => Vec::new(),
        };
        let round = !slabs.is_empty();
        Ok(Self {
            shape,
            local,
            query: convex_distance::ContactSettings {
                margin: HULL_MARGIN,
                directions,
            },
            source_points: points,
            source_triangles: source.triangles,
            source_offset: offset,
            vertical_extents: [source.bounds.min[1], source.bounds.max[1]],
            slabs,
            round,
        })
    }

    /// A rounded box round its own centre ([`Self::set_centre`] puts it into
    /// the body), as a shape without slabs.
    pub(crate) fn block(half: [f32; 3], query: convex_distance::ContactSettings) -> Result<Self, Error> {
        let corner = |i: usize| {
            let side = |k: usize| if i >> k & 1 == 0 { -half[k] } else { half[k] };
            [side(0), side(1), side(2), 1.]
        };
        let points: Vec<[f32; 4]> = (0..8).map(corner).collect();
        let triangles = vec![
            [0, 4, 6], [0, 6, 2], [1, 3, 7], [1, 7, 5], [0, 1, 5], [0, 5, 4],
            [2, 6, 7], [2, 7, 3], [0, 2, 3], [0, 3, 1], [4, 5, 7], [4, 7, 6],
        ];
        let vertical = [-half[1], half[1]];
        let mesh = collision_mesh::build_from_source(&points, &triangles, [0.; 4], vertical, 0)?;
        Ok(Self {
            shape: Self::shape_of(mesh, query.margin)?,
            local: [[1., 0., 0., 0.], [0., 1., 0., 0.], [0., 0., 1., 0.], [0., 0., 0., 1.]],
            query,
            source_points: points,
            source_triangles: triangles,
            source_offset: [0.; 4],
            vertical_extents: vertical,
            slabs: Vec::new(),
            round: false,
        })
    }

    pub(crate) fn set_centre(&mut self, centre: [f32; 3]) {
        self.local[3][..3].copy_from_slice(&centre);
    }

    fn shape_of(mesh: collision_mesh::Mesh, margin: f32) -> Result<collision_mesh::MeshShape, Error> {
        let span = mesh.bytes().len() as u32;
        mesh.initialize_shape(
            collision_mesh::ShapeSettings {
                span,
                scalar220: margin,
                layer: 0,
                flag_c0: false,
            },
            0,
        )
    }

    /// Stage active grid sampling and a complete new collision mesh/shape.
    /// Preserve the previous shape, source inputs and query state on failure.
    /// The caller still owns dirty publication/physical callback scheduling.
    pub fn rebuild_from_deformation(
        &mut self,
        grid: &grid_world::deformation_grid::Grid<'_>,
    ) -> Result<(), Error> {
        let mesh = collision_mesh::build_from_deformed_source(
            &self.source_points,
            &self.source_triangles,
            self.source_offset,
            self.vertical_extents,
            grid,
            0,
        )?;
        let shape = Self::shape_of(mesh, self.query.margin)?;
        let mut slabs = self.slabs.clone();
        for slab in &mut slabs {
            slab.rebuild_from_deformation(grid)?;
        }
        self.shape = shape;
        self.slabs = slabs;
        Ok(())
    }

    pub fn pose(&self, body: &contact_groups::Body) -> Result<physical_pose::Matrix, Error> {
        Self::shape_pose(body, self.local)
    }

    /// The world pose of a shape of the body with local matrix `local`.
    fn shape_pose(
        body: &contact_groups::Body,
        local: physical_pose::Matrix,
    ) -> Result<physical_pose::Matrix, Error> {
        let matrix = |o: usize| {
            std::array::from_fn(|i| {
                std::array::from_fn(|j| f32::from_bits(body[o / 4 + i * 4 + j]))
            })
        };
        Ok(physical_pose::calculate(&physical_pose::Input {
            basis: matrix(0x190),
            offset: std::array::from_fn(|j| f32::from_bits(body[0x230 / 4 + j])),
            local_matrices: [matrix(0x90), matrix(0x150)],
            shapes: vec![Some(local)],
            group_head: false,
            linear: [0.; 4],
            angular: [0.; 4],
        })?
        .shapes[0])
    }

    /// The car's `CAR_` box for the phantom posts (0xA01960 -> 0x9B8AE0): the
    /// MINPS/MAXPS AABB of the collision hull points, half its extent, centred
    /// on it and posed like the hull [D; the port takes the current points].
    pub fn car_box(
        &self,
        body: &contact_groups::Body,
    ) -> Result<grid_world::phantom_post::Box, Error> {
        let m = self.pose(body)?;
        let mut low = [f32::MAX; 3];
        let mut high = [f32::MIN; 3];
        let points = |part: &Self| {
            let mesh = part.shape.mesh();
            (0..mesh.point_count()).filter_map(|i| mesh.point(i)).collect::<Vec<_>>()
        };
        for p in self.parts().iter().flat_map(points) {
            for k in 0..3 {
                high[k] = if high[k] > p[k] { high[k] } else { p[k] };
                low[k] = if low[k] < p[k] { low[k] } else { p[k] };
            }
        }
        if low[0] > high[0] {
            return Err(Error("car box without hull points"));
        }
        let half: [f32; 3] = std::array::from_fn(|k| 0.5 * (high[k] - low[k]));
        let c: [f32; 3] = std::array::from_fn(|k| half[k] + low[k]);
        Ok(grid_world::phantom_post::Box {
            axes: [m[0], m[1], m[2]],
            centre: std::array::from_fn(|j| {
                if j == 3 { 1. } else { c[0] * m[0][j] + c[1] * m[1][j] + c[2] * m[2][j] + m[3][j] }
            }),
            half: [half[0], half[1], half[2], 0.],
        })
    }

    /// The player's `PredictiveWakeUp` box (0xA01960, car +0xDD4): the size of
    /// [`Self::car_box`], but A03220 replaces its offset in the body each
    /// frame with the body's velocity in its own axes times `dt` x 1.1 [D].
    /// `before` is the body the frame started from. Returns the half extents
    /// and the box's world pose at `body`.
    pub fn box_ahead(
        &self,
        before: &contact_groups::Body,
        body: &contact_groups::Body,
        dt: f32,
    ) -> Result<([f32; 3], physical_pose::Matrix), Error> {
        let mut local = physical_pose::Matrix::default();
        for (k, row) in local.iter_mut().enumerate() {
            row[k] = 1.;
        }
        let axes = Self::shape_pose(before, local)?;
        for k in 0..3 {
            let along: f32 = (0..3).map(|j| f32::from_bits(before[0x220 / 4 + j]) * axes[k][j]).sum();
            local[3][k] = along * dt * AHEAD;
        }
        let half = self.car_box(body)?.half;
        Ok(([half[0], half[1], half[2]], Self::shape_pose(body, local)?))
    }

    /// Diagnostic: current collision hull points in world coordinates.
    pub fn hull_world_points(&self, body: &contact_groups::Body) -> Result<Vec<[f32; 3]>, Error> {
        let m = self.pose(body)?;
        let mesh = self.shape.mesh();
        Ok((0..mesh.point_count())
            .filter_map(|i| mesh.point(i))
            .map(|p| {
                std::array::from_fn(|j| p[0] * m[0][j] + p[1] * m[1][j] + p[2] * m[2][j] + m[3][j])
            })
            .collect())
    }

    /// A box in the world that holds the hull and its shape margins at the
    /// body's pose, wider by [`Self::REACH_SPARE`] than any bounds the car
    /// pairs compare: two cars whose reaches are apart have no contact.
    /// None where the pose is no good, so that the pair's own query says so.
    pub fn reach(&self, body: &contact_groups::Body) -> Option<[[f32; 3]; 2]> {
        let m = self.pose(body).ok()?;
        if m.iter().flatten().any(|v| !v.is_finite() || v.abs() > 1e5) {
            return None;
        }
        let [low, high] = self.shape.mesh().extent();
        let (mut from, mut to) = ([0.; 3], [0.; 3]);
        for j in 0..3 {
            let (mut centre, mut half) = (m[3][j], HULL_MARGIN + self.query.margin + Self::REACH_SPARE);
            for k in 0..3 {
                centre += 0.5 * (low[k] + high[k]) * m[k][j];
                half += 0.5 * (high[k] - low[k]) * m[k][j].abs();
            }
            (from[j], to[j]) = (centre - half, centre + half);
        }
        from.iter().chain(&to).all(|v| v.is_finite()).then_some([from, to])
    }

    /// Metres, for the rounding of world coordinates.
    const REACH_SPARE: f32 = 0.05;

    /// Current collision hull triangles in world coordinates (source triangle
    /// order over the mesh points), for another body's car-to-car queries.
    pub fn hull_world_triangles(
        &self,
        body: &contact_groups::Body,
    ) -> Result<Vec<[[f32; 3]; 3]>, Error> {
        let points = self.hull_world_points(body)?;
        if points.len() != self.source_points.len() {
            return Err(Error("collision hull point order differs from source"));
        }
        self.source_triangles
            .iter()
            .map(|t| {
                let mut out = [[0.; 3]; 3];
                for (slot, &index) in out.iter_mut().zip(t) {
                    *slot = *points
                        .get(index as usize)
                        .ok_or(Error("collision hull triangle index"))?;
                }
                Ok(out)
            })
            .collect()
    }

    /// Cold car-to-car contacts: this body's hull against another body's world
    /// hull triangles, through the shared decoded cold contact path.
    pub fn car_contacts(
        &self,
        body: &contact_groups::Body,
        other: &[[[f32; 3]; 3]],
        capacity: usize,
    ) -> Result<Vec<grid_world::contact_manifold::Contact>, Error> {
        self.car_contacts_hull(body, &WorldHull::car(other), capacity)
    }

    /// [`Self::car_contacts`] against a hull prepared once for several queries.
    pub fn car_contacts_hull(
        &self,
        body: &contact_groups::Body,
        other: &WorldHull,
        capacity: usize,
    ) -> Result<Vec<grid_world::contact_manifold::Contact>, Error> {
        self.car_contacts_hull_with(body, &Default::default(), other, capacity)
    }

    /// [`Self::car_contacts_hull`] with the body's [`Self::placed`] kept for
    /// its next pair.
    pub fn car_contacts_hull_with(
        &self,
        body: &contact_groups::Body,
        placed: &std::cell::OnceCell<Result<Placed, Error>>,
        other: &WorldHull,
        capacity: usize,
    ) -> Result<Vec<grid_world::contact_manifold::Contact>, Error> {
        if other.count == 0 || other.count > 4096 || capacity == 0 {
            return Ok(Vec::new());
        }
        let placed = placed.get_or_init(|| self.placed(body)).clone()?;
        self.car_contacts_hull_at(&placed, other, capacity)
    }

    /// The car's hull pose and world bounds, the first step of
    /// `car_contacts_hull` and `car_contacts_round`; a caller testing one car
    /// against many pieces computes it once per car.
    pub fn placed(&self, body: &contact_groups::Body) -> Result<Placed, Error> {
        let matrix = self.pose(body)?;
        let bounds = self.shape.mesh().world_bounds(matrix, self.query.margin)?;
        Ok(Placed { matrix, bounds })
    }

    /// `car_contacts_hull` from an already placed car (the same pose and bounds).
    pub fn car_contacts_hull_at(
        &self,
        placed: &Placed,
        other: &WorldHull,
        capacity: usize,
    ) -> Result<Vec<grid_world::contact_manifold::Contact>, Error> {
        if other.count == 0 || other.count > 4096 || capacity == 0 {
            return Ok(Vec::new());
        }
        let matrix = placed.matrix;
        // B212D0 widens the body's bounds by the other shape's margin.
        let car = [
            std::array::from_fn(|j| placed.bounds[0][j] - if j < 3 { other.margin } else { 0. }),
            std::array::from_fn(|j| placed.bounds[1][j] + if j < 3 { other.margin } else { 0. }),
        ];
        let bounds = other.bounds;
        if (0..3).any(|j| car[0][j] > bounds[j + 3] || car[1][j] < bounds[j]) {
            return Ok(Vec::new());
        }
        let packed = other.packed();
        grid_world::packed_contacts::calculate_decoded_known(
            self.shape.mesh(),
            matrix,
            &other.mesh(packed),
            &packed.materials,
            &grid_world::packed_contacts::Settings {
                query: convex_distance::ContactSettings {
                    margin: self.query.margin,
                    directions: self.query.directions,
                },
                shape_margin: other.margin,
                contact_capacity: capacity.min(grid_world::MAX_CONTACTS_PER_COLLISION),
                cache_enabled: true,
                candidate_capacity: 4096,
                sheet_mask: 0,
                correction_bounds: [f32::MAX; 4],
            },
            &grid_world::packed_contacts::Known {
                checked: packed.checked,
                directions: grid_world::packed_contacts::directions_valid(&self.query),
                bounds: car,
            },
        )
    }

    /// The car hull against a round piece (kind 5 or 3) at its world pose:
    /// AE8AD0 with the piece as the static side (`round_contacts`).
    pub fn car_contacts_round(
        &self,
        body: &contact_groups::Body,
        shape: &grid_world::round_contacts::RoundShape,
        capacity: usize,
    ) -> Result<Vec<grid_world::contact_manifold::Contact>, Error> {
        if capacity == 0 {
            return Ok(Vec::new());
        }
        self.car_contacts_round_at(&self.placed(body)?, shape, capacity)
    }

    /// `car_contacts_round` from an already placed car.
    pub fn car_contacts_round_at(
        &self,
        placed: &Placed,
        shape: &grid_world::round_contacts::RoundShape,
        capacity: usize,
    ) -> Result<Vec<grid_world::contact_manifold::Contact>, Error> {
        if capacity == 0 {
            return Ok(Vec::new());
        }
        self.car_contacts_round_within(placed, shape, &Self::round_bounds(shape)?, capacity, &mut [0.; 4])
    }

    /// The world bounds of a round shape (its hull at its pose with its
    /// margin), which `car_contacts_round_at` culls a car against.
    pub fn round_bounds(
        shape: &grid_world::round_contacts::RoundShape,
    ) -> Result<[[f32; 4]; 2], Error> {
        let (pose, hull, margin) = match shape {
            grid_world::round_contacts::RoundShape::Cylinder(c) => (
                c.matrix,
                convex_distance::Hull::Cylinder {
                    radius: c.radius,
                    half_height: c.half_height,
                },
                c.margin,
            ),
            grid_world::round_contacts::RoundShape::Sphere(s) => (
                s.matrix,
                convex_distance::Hull::Sphere { radius: s.radius },
                s.margin,
            ),
        };
        hull.world_bounds(pose, margin)
    }

    /// `car_contacts_round_at` with the shape's [`Self::round_bounds`]
    /// given: a caller testing one shape against several cars computes
    /// them once.
    pub fn car_contacts_round_within(
        &self,
        placed: &Placed,
        shape: &grid_world::round_contacts::RoundShape,
        other: &[[f32; 4]; 2],
        capacity: usize,
        direction: &mut [f32; 4],
    ) -> Result<Vec<grid_world::contact_manifold::Contact>, Error> {
        if capacity == 0 {
            return Ok(Vec::new());
        }
        let (matrix, car) = (placed.matrix, placed.bounds);
        if (0..3).any(|j| car[0][j] > other[1][j] || car[1][j] < other[0][j]) {
            return Ok(Vec::new());
        }
        grid_world::round_contacts::contacts_cached(
            self.shape.mesh(),
            matrix,
            shape,
            &self.query,
            capacity.min(grid_world::MAX_CONTACTS_PER_COLLISION),
            direction,
        )
    }

    /// The car hull against a box piece (kind 0) at its world pose: AE8AD0
    /// with the box as the static side (`box_contacts`), the car's margin
    /// and the box's summed; `other` is the box's world bounds with its margin.
    pub fn car_contacts_box_within(
        &self,
        placed: &Placed,
        shape: &grid_world::box_contacts::BoxShape,
        other: &[[f32; 4]; 2],
        capacity: usize,
        direction: &mut [f32; 4],
    ) -> Result<Vec<grid_world::contact_manifold::Contact>, Error> {
        if capacity == 0 {
            return Ok(Vec::new());
        }
        let (matrix, car) = (placed.matrix, placed.bounds);
        if (0..3).any(|j| car[0][j] > other[1][j] || car[1][j] < other[0][j]) {
            return Ok(Vec::new());
        }
        grid_world::box_contacts::contacts_cached(
            self.shape.mesh(),
            matrix,
            shape,
            &self.query,
            capacity.min(grid_world::MAX_CONTACTS_PER_COLLISION),
            direction,
        )
    }

    /// World points/normals retain the generator's publication orientation.
    /// Material IDs zero select the prototype's explicit shared solver material.
    pub fn contacts(
        &self,
        track: &Track,
        surfaces: &Surfaces,
        bodies: &[contact_groups::Body],
        remaining: usize,
    ) -> Result<Vec<contact_groups::Contact>, Error> {
        Ok(self
            .contacts_with_props(track, surfaces, bodies, remaining, None)?
            .into_iter()
            .map(|(c, _)| c)
            .collect())
    }

    /// As [`Self::contacts`], with the route prop box of each prop contact.
    /// A breakable prop's threshold is the contact impulse limit (+0x3C).
    /// `directions`: the car's prop pair directions, read and updated.
    pub fn contacts_with_props(
        &self,
        track: &Track,
        surfaces: &Surfaces,
        bodies: &[contact_groups::Body],
        remaining: usize,
        directions: Option<&mut crate::entity_geometry::PairDirections>,
    ) -> Result<Vec<(contact_groups::Contact, Option<usize>)>, Error> {
        if bodies.len() != 1 {
            return Err(Error("body geometry requires one owned vehicle"));
        }
        let parts = self.parts();
        let mut directions = directions.map(|d| d.parts(parts.len()));
        let mut fresh = Vec::new();
        for (k, part) in parts.iter().enumerate() {
            fresh.extend(track.body_contacts_cached(
                part.shape.mesh(),
                part.pose(&bodies[0])?,
                &part.query,
                PAIR_CONTACTS,
                remaining.saturating_sub(fresh.len()),
                |code| surfaces.sheet(code),
                directions.as_mut().map(|d| &mut d[k]),
            )?);
        }
        Ok(fresh
            .into_iter()
            .map(|hit| {
                let mut c = [0; 32];
                c[1] = 1;
                c[0xc / 4] = 0x01000000;
                c[0x1c / 4] = u32::MAX;
                c[0x20 / 4] = u32::MAX;
                c[0x24 / 4] = 1;
                c[0x28 / 4] = 1;
                c[0x2c / 4] = hit.shape + 1;
                c[0x38 / 4] = hit.contact.penetration.to_bits();
                c[0x3c / 4] = hit.limit.to_bits();
                c[0x50 / 4..0x60 / 4].copy_from_slice(&hit.contact.point.map(f32::to_bits));
                c[0x60 / 4..0x70 / 4].copy_from_slice(&hit.contact.normal.map(f32::to_bits));
                c[0x70 / 4] = (u32::from(hit.contact.flipped) << 8) | (1 << 24);
                (c, hit.prop)
            })
            .collect())
    }

    /// Whether `result`, returned by [`Self::contacts_with_props`] for some
    /// `remaining`, is also what it returns for the smaller `room`.
    ///
    /// The capacity reaches the query only as each pair query's room,
    /// `PAIR_CONTACTS.min(remaining - found)` with `found` at most the final
    /// count, and as a stop once `found == remaining`. When `room` leaves at
    /// least `PAIR_CONTACTS` free after every contact found, every pair query
    /// gets `PAIR_CONTACTS` under both capacities and neither stops early, so
    /// the two queries take identical steps. Lets the multi-car tick query
    /// every car at once and keep the order-dependent capacity in its
    /// sequential pass.
    pub fn reusable_with<T>(result: &Result<Vec<T>, Error>, room: usize) -> bool {
        matches!(result, Ok(found) if found.len() + PAIR_CONTACTS <= room)
    }

    /// Contact query settings (margin and sampling directions).
    /// The current collision hull in its shape frame (see [`Self::pose`]).
    pub fn mesh(&self) -> &collision_mesh::Mesh {
        self.shape.mesh()
    }

    pub fn query(&self) -> &convex_distance::ContactSettings {
        &self.query
    }

    /// B15B70 for the car body (world phase 2, before the contacts;
    /// docs/ROBUSTNESS_RESEARCH.md section 7): B11F40 sets body byte +0x416
    /// for every body, cars included, so a car that moved more than 0.75 of
    /// one shape's radius this step has all its shapes swept against the road chunks
    /// (AE4700), the route boxes and round primitives (AE34B0) and the
    /// boundary sheet (AE3F20), from its
    /// end pose minus the step's displacement. `room`: records left this
    /// step. `None` when the body is not swept; otherwise the hits, the
    /// displacement and the step's start position for
    /// [`Self::continuous_apply`]. Reads only this body and the static track.
    pub fn continuous_sweep(
        &self,
        track: &Track,
        surfaces: &Surfaces,
        body: &contact_groups::Body,
        room: usize,
    ) -> Result<Option<ContinuousSweep>, Error> {
        self.continuous_sweep_with(&[], track, surfaces, body, room)
    }

    /// [`Self::continuous_sweep`] of a body with boxes round its wheels: one
    /// fast box is enough as well, and the boxes are swept against the props,
    /// the only standing shapes they meet.
    fn continuous_sweep_with(
        &self,
        wheels: &[Self],
        track: &Track,
        surfaces: &Surfaces,
        body: &contact_groups::Body,
        room: usize,
    ) -> Result<Option<ContinuousSweep>, Error> {
        if (body[COLLIDES_WITH_FIXED / 4] >> (8 * (COLLIDES_WITH_FIXED % 4))) & 0xff == 0 {
            return Ok(None);
        }
        let (displacement, previous, ..) = grid_world::continuous::step(body);
        // B15B70 walks the body's shapes: one fast shape is enough, and then
        // the pairs of every shape are swept, each with its own margin. The
        // ray cast has no margins, so the rounded slabs meet the road later
        // than the one hull with the same surface would.
        let parts = self.parts();
        if !parts.iter().chain(wheels).any(|part| {
            let radius = grid_world::continuous::radius(part.shape.mesh());
            grid_world::continuous::is_fast(radius, displacement)
        }) {
            return Ok(None);
        }
        let mut hits = Vec::new();
        for (k, part) in parts.iter().chain(wheels).enumerate() {
            // The shape's pose is its local frame on the body's published
            // pose; the swept start keeps the end rotation and moves back by
            // the displacement (grid_world::continuous::step).
            let end = part.pose(body)?;
            let mut start = end;
            for j in 0..3 {
                start[3][j] -= displacement[j];
            }
            let swept = grid_world::continuous::SweptHull::new(part.shape.mesh(), start, end);
            let left = |hits: &Vec<_>| room.saturating_sub(hits.len());
            if k >= parts.len() {
                hits.extend(track.sweep_props(&swept, &part.query, left(&hits), &[])?);
                continue;
            }
            hits.extend(track.sweep_road(&swept, &part.query, left(&hits), |code| {
                surfaces.sheet(code)
            })?);
            hits.extend(track.sweep_props(&swept, &part.query, left(&hits), &[])?);
            // AE3F20: the boundary sheet [I: its order among the static pairs].
            hits.extend(track.sweep_boundary(&swept, &part.query, left(&hits), |code| {
                surfaces.sheet(code)
            })?);
        }
        Ok(Some(ContinuousSweep {
            hits,
            displacement,
            previous,
        }))
    }

    /// B3A700 for a swept car: the time-of-impact positions of its kept
    /// records (static shapes have no inverse mass).
    pub fn continuous_positions(
        sweep: &ContinuousSweep,
        body: &contact_groups::Body,
    ) -> Vec<[f32; 4]> {
        let inverse_mass = f32::from_bits(body[0x3f4 / 4]);
        (sweep.hits.iter())
            .filter_map(|h| {
                grid_world::continuous::response(h, inverse_mass, sweep.displacement, sweep.previous)
            })
            .collect()
    }

    /// B3A700/B14550 for a swept car alone: average the time-of-impact
    /// positions of the hits and move the body there. Returns whether it
    /// moved.
    pub fn continuous_apply(
        sweep: &ContinuousSweep,
        body: &mut contact_groups::Body,
    ) -> Result<bool, Error> {
        let positions = Self::continuous_positions(sweep, body);
        if positions.is_empty() {
            return Ok(false);
        }
        let position = grid_world::continuous::mean(&positions)?;
        grid_world::continuous::apply(body, position)?;
        Ok(true)
    }
}

/// Body byte +0x416: pairs with static geometry are scheduled (B18300) and
/// the body is swept (B15B70); B11F40 sets it for every body.
const COLLIDES_WITH_FIXED: usize = 0x416;

/// One car body's continuous sweep (see [`BodyGeometry::continuous_sweep`]).
pub struct ContinuousSweep {
    pub hits: Vec<grid_world::continuous::Hit>,
    pub displacement: [f32; 4],
    pub previous: [f32; 4],
}

/// The continuous stage for the car bodies `cars` (body indices with their
/// geometry and the boxes round their wheels) against the static shapes, in body order, before the prop
/// pieces: the sweeps run at once with the whole record room (each reads
/// only its own body and the static track); the pass in body order keeps a
/// sweep only when the record cap could not have cut it and sweeps again
/// otherwise, so the result is the sequential one. The kept records'
/// positions go to `responses` (B10680); no body moves before every sweep of
/// the step is done ([`grid_world::continuous::Responses::apply`]). Returns
/// the records taken.
pub fn continuous_cars(
    track: &Track,
    surfaces: &Surfaces,
    cars: &[(usize, &BodyGeometry, &[BodyGeometry])],
    bodies: &[contact_groups::Body],
    parallel: bool,
    responses: &mut grid_world::continuous::Responses,
) -> Result<usize, Error> {
    let max = grid_world::continuous::MAX_RECORDS;
    let shared: &[contact_groups::Body] = bodies;
    let mut early = crate::parallel::map(cars.len(), parallel, |k| {
        let (index, geometry, wheels) = cars[k];
        let body = shared.get(index).ok_or(Error("missing car body"))?;
        geometry.continuous_sweep_with(wheels, track, surfaces, body, max)
    })
    .into_iter();
    let mut records = 0;
    for &(index, geometry, wheels) in cars {
        let sweep = match early.next() {
            Some(Ok(sweep))
                if sweep.as_ref().is_none_or(|s| records + s.hits.len() < max) =>
            {
                sweep
            }
            _ => {
                let body = bodies.get(index).ok_or(Error("missing car body"))?;
                geometry.continuous_sweep_with(wheels, track, surfaces, body, max - records)?
            }
        };
        let Some(sweep) = sweep else { continue };
        records += sweep.hits.len();
        for position in BodyGeometry::continuous_positions(&sweep, &bodies[index]) {
            responses.add(index, position);
        }
        if records >= max {
            break;
        }
    }
    Ok(records)
}

/// Another body's world hull triangles as one packed leaf, prepared once for
/// several car-to-car queries.
pub struct WorldHull {
    count: usize,
    bounds: [f32; 6],
    vertices: Vec<[f32; 3]>,
    /// Built by the first query near enough to read the triangles.
    packed: std::sync::OnceLock<PackedHull>,
    /// The shape margin its triangles carry in a query (+0x220).
    margin: f32,
}

struct PackedHull {
    triangles: Vec<[u16; 3]>,
    leaves: std::collections::BTreeMap<usize, Vec<u16>>,
    materials: Vec<u8>,
    checked: grid_world::packed_contacts::Checked,
}

/// A car hull's pose and world bounds for one step ([`BodyGeometry::placed`]).
#[derive(Clone, Copy)]
pub struct Placed {
    pub matrix: physical_pose::Matrix,
    pub bounds: [[f32; 4]; 2],
}

impl WorldHull {
    /// Another car's hull: it carries [`HULL_MARGIN`].
    pub fn car(other: &[[[f32; 3]; 3]]) -> Self {
        Self {
            margin: HULL_MARGIN,
            ..Self::new(other)
        }
    }

    /// A hull without a shape margin (detached panels: their margin is not
    /// established).
    pub fn new(other: &[[[f32; 3]; 3]]) -> Self {
        let mut bounds = [f32::MAX, f32::MAX, f32::MAX, f32::MIN, f32::MIN, f32::MIN];
        let mut vertices = Vec::with_capacity(other.len() * 3);
        for t in other {
            for p in t {
                for j in 0..3 {
                    bounds[j] = bounds[j].min(p[j]);
                    bounds[j + 3] = bounds[j + 3].max(p[j]);
                }
                vertices.push(*p);
            }
        }
        Self {
            count: other.len(),
            bounds,
            vertices,
            packed: Default::default(),
            margin: 0.,
        }
    }

    /// Queries use only hulls of 1..=4096 triangles.
    fn packed(&self) -> &PackedHull {
        self.packed.get_or_init(|| {
            let count = self.count;
            let mut packed = PackedHull {
                triangles: (0..count)
                    .map(|i| [i as u16 * 3, i as u16 * 3 + 1, i as u16 * 3 + 2])
                    .collect(),
                leaves: std::collections::BTreeMap::from([(0, (0..count as u16).collect())]),
                materials: vec![0; count],
                checked: Default::default(),
            };
            packed.checked =
                grid_world::packed_contacts::check(&self.mesh(&packed), &packed.materials);
            packed
        })
    }

    fn mesh<'a>(&'a self, packed: &'a PackedHull) -> grid_world::packed_query::Mesh<'a> {
        grid_world::packed_query::Mesh {
            bounds: self.bounds,
            vertices: &self.vertices,
            triangles: &packed.triangles,
            nodes: &[0x8000],
            leaves: &packed.leaves,
        }
    }
}

#[cfg(test)]
mod tests {

    use grid_math::SimMath;
    use super::*;

    #[test]
    fn floor_lift_raises_the_bottom_and_keeps_the_roof() {
        // Lacetti collision_main: bottom 0.103433, roof 1.420987, clearance
        // 0.07, Donington (track 0): the floor goes to 0.176.
        let lift = FloorLift::new(0.103433, 1.420987, 0.07, 0.).unwrap();
        assert!((lift.apply(0.103433) - 0.176).abs() < 1e-6);
        assert!((lift.apply(1.420987) - 1.420987).abs() < 1e-6);
        // A low prototype floor is raised more; a city track adds 0.05.
        let lmp = FloorLift::new(0.047, 1.44, 0.07, 0.).unwrap();
        assert!((lmp.apply(0.047) - 0.176).abs() < 1e-6);
        let city = FloorLift::new(0.103433, 1.420987, 0.07, 0.05).unwrap();
        assert!((city.apply(0.103433) - 0.226).abs() < 1e-6);
        // A floor already above track + 0.176 keeps bottom + clearance.
        let high = FloorLift::new(0.2, 1.4, 0.07, 0.).unwrap();
        assert!((high.apply(0.2) - 0.27).abs() < 1e-6);
        // Heights stay ordered.
        assert!(lift.apply(0.5) < lift.apply(0.6));
        assert!(FloorLift::new(1., 1., 0.07, 0.).is_err());
    }

    #[test]
    fn the_players_shape_follows_the_nearest_car() {
        let at = |before, metres: f32| BodyGeometry::round_at(before, Some(metres * metres));
        assert!(!at(true, 7.9) && !at(false, 7.9));
        assert!(at(true, 9.) && !at(false, 9.));
        assert!(at(false, 10.1) && at(false, 500.));
        assert!(BodyGeometry::round_at(false, None));
    }

    /// Every shipped car's hull against a post and a wall from all sides:
    /// always an answer, never an error (an error lasting a second retires
    /// the car). Names the hulls with points that no face uses.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS"]
    fn every_cars_hull_makes_contacts_from_every_side() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let table = grid_formats::game_fs::read(std::env::var_os("GRID_CONTACT_DIRECTIONS").unwrap()).unwrap();
        let mut names: Vec<String> = std::fs::read_dir(root.join("cars"))
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_lowercase())
            .collect();
        names.sort();
        let (mut cars, mut strays, mut failures) = (0, Vec::new(), Vec::new());
        for name in &names {
            let Ok(model) = crate::car::Car::new(name) else { continue };
            let Ok(ned) = grid_formats::game_fs::read(root.join(model.file(".ned"))) else { continue };
            let geometry = BodyGeometry::read_on_track(&ned, [0.; 4], &table, 0.05).unwrap();
            cars += 1;
            assert_eq!(geometry.parts().len(), 9, "{name}");
            let mesh = geometry.mesh();
            let loose: Vec<_> = (0..mesh.point_count()).filter(|&i| !mesh.on_a_face(i)).map(|i| (i, mesh.point(i).unwrap())).collect();
            if !loose.is_empty() {
                strays.push(format!("{name} {loose:?}"));
            }
            let (mut touching, mut errors) = (0, Vec::new());
            for half in [[0.15, 1., 0.15], [0.2, 1.5, 6.]] {
                let shape = grid_world::box_contacts::BoxShape {
                    matrix: [[1., 0., 0., 0.], [0., 1., 0., 0.], [0., 0., 1., 0.], [0., 0.8, 0., 1.]],
                    half,
                    margin: 0.02,
                };
                for i in 0..72 {
                    for j in 0..5 {
                        for k in 0..12 {
                            let (yaw, tilt) = (i as f32 * 0.0873, j as f32 * 0.35 - 0.7);
                            let ((s, c), (st, ct)) = (yaw.sim_sin_cos(), tilt.sim_sin_cos());
                            let d = 0.6 + k as f32 * 0.2;
                            let pose = [
                                [c, 0., -s, 0.],
                                [s * st, ct, c * st, 0.],
                                [s * ct, -st, c * ct, 0.],
                                [d, 0.1 * (k % 3) as f32, 0.4 * (i % 5) as f32 - 0.8, 1.],
                            ];
                            for (part, one) in std::iter::once(&geometry).chain(geometry.parts()).enumerate() {
                                match grid_world::box_contacts::contacts(one.mesh(), pose, &shape, one.query(), 16) {
                                    Ok(c) => touching += usize::from(part == 0 && !c.is_empty()),
                                    Err(e) => errors.push(format!("{e:?} part {part} yaw {yaw} tilt {tilt} d {d}")),
                                }
                            }
                        }
                    }
                }
            }
            if !errors.is_empty() || touching < 500 {
                failures.push(format!("{name}: {touching} touching, {} errors, first {:?}", errors.len(), errors.first()));
            }
        }
        eprintln!("{cars} cars; points without a face: {strays:#?}");
        assert!(cars >= 40, "{cars}");
        assert!(failures.is_empty(), "{failures:#?}");
    }

    #[test]
    fn malformed_sampling_rejected_before_resource_decoding() {
        assert!(BodyGeometry::read(&[], [0.; 4], &[]).is_err());
        let mut table = vec![0; 712];
        table[..8].copy_from_slice(b"CD01\x2c\0\0\0");
        assert_eq!(
            BodyGeometry::read(&[], [0.; 4], &table)
                .err()
                .unwrap()
                .to_string(),
            "invalid source body sampling directions"
        );
        table[8..12].copy_from_slice(&f32::NAN.to_le_bytes());
        assert!(BodyGeometry::read(&[], [0.; 4], &table).is_err());
        table.push(0);
        assert!(BodyGeometry::read(&[], [0.; 4], &table).is_err());
    }
}
