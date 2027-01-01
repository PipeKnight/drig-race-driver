//! Uncompressed VCQTC archive to source-built, untransformed collision world.
use grid_formats::{collision, jpk};
use grid_world::{
    candidate_grid::Grid, grid_population, packed_contacts, packed_query::Mesh, packed_world,
    rectangle_cull::Cache,
};
use std::{collections::BTreeMap, sync::Arc};

struct Chunk {
    name: String,
    bounds: [f32; 6],
    positions: Vec<[f32; 3]>,
    triangles: Vec<[u16; 3]>,
    materials: Vec<[u8; 4]>,
    material_indices: Vec<u8>,
    material_keys: Vec<[u8; 4]>,
    nodes: Vec<u16>,
    leaves: BTreeMap<usize, Vec<u16>>,
    first_triangle: usize,
    /// Body-query checks of this immutable chunk, evaluated once.
    checked: packed_contacts::Checked,
}

impl Chunk {
    fn mesh(&self) -> Mesh<'_> {
        Mesh {
            bounds: self.bounds,
            vertices: &self.positions,
            triangles: &self.triangles,
            nodes: &self.nodes,
            leaves: &self.leaves,
        }
    }
}

/// The road chunks' shape margin (+0x220): 0.02 in all eight chunk shapes
/// read from the running original (local/behavior/runtime-collision-*.json,
/// 6 October 2026). AEA1F0 gives it to every road triangle (B212D0), on top
/// of the body's own margin (BOX_CONTACTS.md, F351).
pub const ROAD_MARGIN: f32 = 0.02;

/// What a segment met first ([`Track::meets`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Met {
    /// The share of the way at which it was met.
    pub fraction: f32,
    pub normal: [f32; 3],
    pub surface: crate::contact_effects::Surface,
}

/// The boundary sheet's shape margin (+0x220): its loader 5BB0A0 builds the
/// mesh shape (A73DC0) from a descriptor that 469A80 initialises, which leaves
/// descriptor +0x68 at 0.02 (0xCB0934); the loader does not override it.
pub const BOUNDARY_MARGIN: f32 = 0.02;

/// Cloning shares the immutable geometry; only the route props' state
/// (breakable limits, broken boxes) is per clone (copy on write).
#[derive(Clone)]
pub struct Track {
    pub grid: Arc<Grid>,
    chunks: Arc<Vec<Chunk>>,
    /// The chunks' bounds, for the search of those near a body.
    near: Arc<packed_contacts::Shapes>,
    triangle_count: usize,
    boundary: Option<Arc<crate::cqtc_geometry::Geometry>>,
    props: Option<crate::entity_geometry::Props>,
    /// Body-query checks of the attached boundary and of every prop box.
    boundary_checked: Option<packed_contacts::Checked>,
    props_index: Option<Arc<crate::entity_geometry::BoxIndex>>,
}

/// The chunks' bounds and checks in groups. One with too many materials is
/// never ruled out by its triangles: the queries report it.
fn near(chunks: &[Chunk]) -> packed_contacts::Shapes {
    packed_contacts::Shapes::new(
        chunks.iter().map(|c| (c.bounds, (c.material_keys.len() <= 16).then_some(c.checked))),
    )
}

/// Fresh geometric record and the same one-based packed shape identity used
/// by wheel queries. Solver material registration remains a separate adapter.
pub struct BodyContact {
    pub shape: u32,
    pub contact: grid_world::contact_manifold::Contact,
    /// Route prop box index for prop contacts.
    pub prop: Option<usize>,
    /// Contact impulse limit (contact +0x3C), FLT_MAX unless a breakable prop.
    pub limit: f32,
}

/// The identity of a track's road chunks ([`Track::road`]): it holds the
/// shared chunks, so their address cannot be reused while it is kept.
#[derive(Clone)]
pub(crate) struct Road(Arc<Vec<Chunk>>);

impl Road {
    /// Whether `track` queries these very chunks.
    pub(crate) fn is(&self, track: &Track) -> bool {
        Arc::ptr_eq(&self.0, &track.chunks)
    }
}

impl Track {
    /// The road chunks [`Self::query`] reads; they never change after loading.
    pub(crate) fn road(&self) -> Road {
        Road(self.chunks.clone())
    }

    pub fn read(bytes: &[u8]) -> Result<Self, Box<dyn std::error::Error>> {
        if bytes.len() > 256 * 1024 * 1024 {
            return Err("collision archive exceeds bound".into());
        }
        let archive = jpk::inspect(bytes)?;
        // Inspector bound, not an original limit: Haruna has 532 chunks.
        if archive.entries.is_empty() || archive.entries.len() > 4096 {
            return Err("collision archive entry count unsupported".into());
        }
        let mut chunks = Vec::new();
        let mut entries = Vec::new();
        let mut triangle_count = 0;
        for (i, entry) in archive.entries.into_iter().enumerate() {
            if entry.stored_data.len() != entry.uncompressed_size as usize {
                return Err("compressed collision entry unsupported".into());
            }
            let name = std::str::from_utf8(entry.name)?;
            entries.push((i as u32 + 1, grid_population::Path::from_name(name)?));
            let chunk = collision::read_vcqtc(&bytes[entry.stored_data])?;
            if triangle_count + chunk.triangles.len() > 1000000 {
                return Err("collision triangle count exceeds bound".into());
            }
            let first_triangle = triangle_count;
            triangle_count += chunk.triangles.len();
            let mut chunk = Chunk {
                name: name.to_owned(),
                bounds: chunk.bounds,
                positions: chunk.positions,
                triangles: chunk.triangles.iter().map(|t| t.indices).collect(),
                materials: chunk
                    .triangles
                    .iter()
                    .map(|t| chunk.materials[t.material as usize])
                    .collect(),
                material_indices: chunk.triangles.iter().map(|t| t.material).collect(),
                material_keys: chunk.materials,
                nodes: chunk.nodes,
                leaves: chunk.references,
                first_triangle,
                checked: packed_contacts::Checked::default(),
            };
            chunk.checked = packed_contacts::check(&chunk.mesh(), &chunk.material_indices);
            chunks.push(chunk);
        }
        let b = chunks[0].bounds;
        let grid = grid_population::build([b[0], b[2], b[3], b[5]], &entries)?;
        Ok(Self {
            grid: Arc::new(grid),
            near: Arc::new(near(&chunks)),
            chunks: Arc::new(chunks),
            triangle_count,
            boundary: None,
            props: None,
            boundary_checked: None,
            props_index: None,
        })
    }
    pub fn triangle_count(&self) -> usize {
        self.triangle_count
    }
    /// How many packed road triangles, over every chunk, cover `xz` in
    /// their xz projection (vertical triangles excluded): the brute-force
    /// test of `grid-road-hole`. 0 is a hole in the collision data.
    pub fn triangles_under(&self, xz: [f32; 2]) -> usize {
        let [x, z] = xz;
        let side = |p: [f32; 3], q: [f32; 3]| (q[0] - p[0]) * (z - p[2]) - (q[2] - p[2]) * (x - p[0]);
        self.chunks
            .iter()
            .flat_map(|c| c.triangles.iter().map(move |t| t.map(|i| c.positions[i as usize])))
            .filter(|&[a, b, c]| {
                let s = [side(a, b), side(b, c), side(c, a)];
                let u = [b[0] - a[0], b[2] - a[2]];
                let v = [c[0] - a[0], c[2] - a[2]];
                (s.iter().all(|v| *v >= 0.) || s.iter().all(|v| *v <= 0.))
                    && (u[1] * v[0] - u[0] * v[1]).abs() >= 1e-6
            })
            .count()
    }
    /// Union of the packed road chunk bounds: min x, y, z, max x, y, z.
    pub fn bounds(&self) -> [f32; 6] {
        self.chunks.iter().fold(
            [f32::MAX, f32::MAX, f32::MAX, f32::MIN, f32::MIN, f32::MIN],
            |mut b, c| {
                for k in 0..3 {
                    b[k] = b[k].min(c.bounds[k]);
                    b[k + 3] = b[k + 3].max(c.bounds[k + 3]);
                }
                b
            },
        )
    }
    pub fn shape_count(&self) -> usize {
        self.chunks.len() + usize::from(self.boundary.is_some()) + usize::from(self.props.is_some())
    }
    /// Packed collision chunks (`qt_*.vcqtc`, shape kind 11); chunk `i` is
    /// world shape `i + 1`.
    pub fn chunk_count(&self) -> usize {
        self.chunks.len()
    }
    /// Whether a body contact's other world token (shape + 1) is a packed
    /// collision chunk.
    pub fn is_chunk_token(&self, token: u32) -> bool {
        (2..=self.chunks.len() as u64 + 1).contains(&u64::from(token))
    }
    /// Whether a body contact's other world token (shape + 1) is the route
    /// entity box shape (`objects.ens`).
    pub fn is_props_token(&self, token: u32) -> bool {
        self.props.is_some() && token == self.props_shape() + 1
    }
    fn props_shape(&self) -> u32 {
        (self.chunks.len() + usize::from(self.boundary.is_some()) + 1) as u32
    }
    pub fn shape_name(&self, id: u32) -> Option<&str> {
        if self.boundary.is_some() && id as usize == self.chunks.len() + 1 {
            return Some("boundarylines.cqtc");
        }
        if self.props.is_some() && id == self.props_shape() {
            return Some("objects.ens");
        }
        id.checked_sub(1)
            .and_then(|i| self.chunks.get(i as usize))
            .map(|c| c.name.as_str())
    }

    pub(crate) fn attach_boundary(&mut self, boundary: crate::cqtc_geometry::Geometry) {
        self.boundary_checked = Some(boundary.checked());
        self.boundary = Some(Arc::new(boundary));
    }
    pub(crate) fn attach_props(&mut self, props: crate::entity_geometry::Props) {
        self.props_index = Some(Arc::new(crate::entity_geometry::BoxIndex::new(&props.boxes)));
        self.props = Some(props);
    }
    pub fn props(&self) -> Option<&crate::entity_geometry::Props> {
        self.props.as_ref()
    }
    /// Mutable route props: breakable limits and broken boxes.
    pub fn props_mut(&mut self) -> Option<&mut crate::entity_geometry::Props> {
        self.props.as_mut()
    }
    /// The enabled route prop boxes a body touches ([`crate::entity_geometry::Props::touched`]).
    pub fn touched_props<'m>(
        &self,
        mesh: impl Into<grid_world::convex_distance::Hull<'m>>,
        matrix: grid_world::physical_pose::Matrix,
        query: &grid_world::convex_distance::ContactSettings,
    ) -> Result<Vec<usize>, grid_world::Error> {
        match &self.props {
            Some(props) => props.touched(mesh, matrix, query, self.props_index.as_deref()),
            None => Ok(Vec::new()),
        }
    }
    /// Whether the bounds of an enabled route prop box that `which` accepts
    /// overlap `bounds`.
    pub fn prop_near(&self, bounds: [[f32; 4]; 2], which: impl Fn(usize) -> bool) -> bool {
        let Some(props) = &self.props else { return false };
        let near = |&k: &usize| {
            let b = &props.boxes[k].bounds;
            props.enabled[k]
                && !(0..3).any(|j| bounds[0][j] > b[j + 3] || bounds[1][j] < b[j])
                && which(k)
        };
        match &self.props_index {
            Some(index) if index.boxes == props.boxes.len() => index.candidates(bounds).iter().any(near),
            _ => (0..props.boxes.len()).any(|k| near(&k)),
        }
    }

    /// Contacts of one moving hull with the route props alone
    /// ([`Self::body_contacts`] adds the boundary sheet and the road).
    pub fn prop_contacts<'m>(
        &self,
        mesh: impl Into<grid_world::convex_distance::Hull<'m>>,
        matrix: grid_world::physical_pose::Matrix,
        query: &grid_world::convex_distance::ContactSettings,
        pair_capacity: usize,
        pool: usize,
    ) -> Result<Vec<BodyContact>, grid_world::Error> {
        let Some(props) = self.props.as_ref().filter(|_| pool != 0) else {
            return Ok(Vec::new());
        };
        let mesh = mesh.into();
        let bounds = mesh.world_bounds(matrix, query.margin)?;
        let known = self.props_index.as_ref().map(|index| crate::entity_geometry::KnownBoxes { index });
        let hits = props.contacts_known(mesh, matrix, query, bounds, pool, pair_capacity, known, None)?;
        let shape = self.props_shape();
        Ok(hits
            .into_iter()
            .map(|(index, contact)| BodyContact { shape, contact, prop: Some(index), limit: props.boxes[index].limit })
            .collect())
    }
    pub fn has_props(&self) -> bool {
        self.props.is_some()
    }
    pub fn has_boundary(&self) -> bool {
        self.boundary.is_some()
    }
    pub fn triangle_index(&self, id: u32, local: usize) -> Option<usize> {
        let c = self.chunks.get(id.checked_sub(1)? as usize)?;
        (local < c.triangles.len()).then_some(c.first_triangle + local)
    }

    /// Selected cold pair queries in boundary-first then archive order, with inclusive root AABB
    /// culling, at most `MAX_CONTACTS_PER_COLLISION` contacts per pair and `pool` in all.
    /// Archive order is authored scheduling, not the original broadphase order.
    /// `sheet` is consulted only for shapes the body can reach.
    /// Contacts of one moving hull with the route props, the boundary sheet
    /// and every packed road chunk. As in the original, where each shape
    /// pair's generator fills its own manifold (AEA1F0, capacity per call),
    /// each prop box, the sheet and each chunk gets up to `pair_capacity` contacts; only
    /// the world pool share `pool` bounds the sum, so a wall or prop the body
    /// leans on can no longer use up the road's slots (F342).
    pub fn body_contacts<'m>(
        &self,
        mesh: impl Into<grid_world::convex_distance::Hull<'m>>,
        matrix: grid_world::physical_pose::Matrix,
        query: &grid_world::convex_distance::ContactSettings,
        pair_capacity: usize,
        pool: usize,
        sheet: impl FnMut([u8; 4]) -> Result<bool, grid_world::Error>,
    ) -> Result<Vec<BodyContact>, grid_world::Error> {
        self.body_contacts_cached(mesh, matrix, query, pair_capacity, pool, sheet, None)
    }

    /// [`Self::body_contacts`] with the body's prop pair directions, read and
    /// updated (`entity_geometry::PairDirections`).
    #[allow(clippy::too_many_arguments)]
    pub fn body_contacts_cached<'m>(
        &self,
        mesh: impl Into<grid_world::convex_distance::Hull<'m>>,
        matrix: grid_world::physical_pose::Matrix,
        query: &grid_world::convex_distance::ContactSettings,
        pair_capacity: usize,
        pool: usize,
        mut sheet: impl FnMut([u8; 4]) -> Result<bool, grid_world::Error>,
        pair_directions: Option<&mut crate::entity_geometry::PairDirections>,
    ) -> Result<Vec<BodyContact>, grid_world::Error> {
        let mesh = mesh.into();
        if pair_capacity > grid_world::MAX_CONTACTS_PER_COLLISION || pool > grid_world::MAX_WORLD_CONTACTS {
            return Err(grid_world::Error(
                "body world contact capacity exceeds bound",
            ));
        }
        let room = |used: usize| pair_capacity.min(pool - used);
        // `Hull::world_bounds` at the three margins below, from one transform
        // of the hull's points.
        let at_pose = match mesh {
            grid_world::convex_distance::Hull::Mesh(m) => Some(m.pose_bounds(matrix)),
            _ => None,
        };
        let world_bounds = |margin| match &at_pose {
            Some(bounds) => {
                grid_world::collision_mesh::check_margin(margin)?;
                grid_world::collision_mesh::grow_bounds(bounds.clone()?, margin)
            }
            None => mesh.world_bounds(matrix, margin),
        };
        let bounds = world_bounds(query.margin)?;
        // Checks and bounds shared by every pair query of this body.
        let directions = packed_contacts::directions_valid(query);
        let known = |checked, bounds| packed_contacts::Known {
            checked,
            directions,
            bounds,
        };
        let mut contacts = Vec::new();
        // Visible route barriers and props first: the car must meet their
        // surfaces before the invisible boundary sheet behind them.
        if let Some(props) = &self.props
            && room(0) != 0
        {
            let shape = self.props_shape();
            contacts.extend(
                props
                    .contacts_known(
                        mesh,
                        matrix,
                        query,
                        bounds,
                        pool,
                        pair_capacity,
                        self.props_index
                            .as_ref()
                            .map(|index| crate::entity_geometry::KnownBoxes { index }),
                        pair_directions,
                    )?
                    .into_iter()
                    .map(|(index, contact)| BodyContact {
                        shape,
                        contact,
                        prop: Some(index),
                        limit: props.boxes[index].limit,
                    }),
            );
        }
        let settings = |remaining: usize, shape_margin: f32| packed_contacts::Settings {
            query: grid_world::convex_distance::ContactSettings {
                margin: query.margin,
                directions: query.directions,
            },
            shape_margin,
            contact_capacity: remaining.min(grid_world::MAX_CONTACTS_PER_COLLISION),
            cache_enabled: true,
            candidate_capacity: 4096,
            sheet_mask: 0,
            correction_bounds: [f32::MAX; 4],
        };
        // Pair queries that provably yield nothing (no reachable triangle
        // near the body) are skipped before their sheet flags are consulted.
        // Authored boundary-first scheduling keeps packed road contacts from
        // exhausting the selected pool before this separate source shape.
        if let Some(boundary) = &self.boundary
            && room(contacts.len()) != 0
            && (0..3).all(|j| {
                bounds[0][j] <= boundary.bounds[j + 3] && bounds[1][j] >= boundary.bounds[j]
            })
        {
            // B212D0 widens the body's bounds by the sheet's margin.
            let known = known(
                self.boundary_checked.unwrap_or_else(|| boundary.checked()),
                world_bounds(query.margin + BOUNDARY_MARGIN)?,
            );
            let mut settings = settings(room(contacts.len()), BOUNDARY_MARGIN);
            if !known.misses(&settings, true) {
                for (j, &key) in boundary.material_keys.iter().enumerate() {
                    settings.sheet_mask |= u32::from(sheet(key)?) << j;
                }
                let generated = boundary.contacts_known(mesh, matrix, &settings, &known)?;
                contacts.extend(generated.into_iter().map(|contact| BodyContact {
                    shape: self.chunks.len() as u32 + 1,
                    contact,
                    prop: None,
                    limit: f32::MAX,
                }));
            }
        }
        let road_bounds = world_bounds(query.margin + ROAD_MARGIN)?;
        // One settings value for every chunk (the directions are 704 bytes);
        // only the room and the sheet flags change per chunk.
        let mut chunk_settings = settings(0, ROAD_MARGIN);
        let miss = packed_contacts::MissTest::new(&chunk_settings, directions, road_bounds);
        for i in self.near.near(road_bounds, &miss) {
            let c = &self.chunks[i];
            if contacts.len() == pool {
                break;
            }
            if c.material_keys.len() > 16 {
                return Err(grid_world::Error(
                    "packed body material count exceeds bound",
                ));
            }
            let known = packed_contacts::Known {
                checked: c.checked,
                directions,
                bounds: road_bounds,
            };
            let settings = &mut chunk_settings;
            settings.contact_capacity = room(contacts.len()).min(grid_world::MAX_CONTACTS_PER_COLLISION);
            settings.sheet_mask = 0;
            for (j, &key) in c.material_keys.iter().enumerate() {
                settings.sheet_mask |= u32::from(sheet(key)?) << j;
            }
            let generated = packed_contacts::calculate_known(
                mesh,
                matrix,
                &c.mesh(),
                &c.material_indices,
                settings,
                &known,
            )?;
            contacts.extend(generated.into_iter().map(|contact| BodyContact {
                shape: i as u32 + 1,
                contact,
                prop: None,
                limit: f32::MAX,
            }));
        }
        Ok(contacts)
    }
    /// The continuous stage (grid_world::continuous) for one mesh swept from
    /// `start` to `end` against every packed road chunk its swept bounds
    /// reach, in archive order, at most `capacity` hits. The boundary sheet
    /// is [`Self::sweep_boundary`], the route props [`Self::sweep_props`].
    pub fn sweep_road(
        &self,
        swept: &grid_world::continuous::SweptHull<'_>,
        query: &grid_world::convex_distance::ContactSettings,
        capacity: usize,
        mut sheet: impl FnMut([u8; 4]) -> Result<bool, grid_world::Error>,
    ) -> Result<Vec<grid_world::continuous::Hit>, grid_world::Error> {
        let bounds = swept.bounds(query.margin + ROAD_MARGIN)?;
        // Chunks without a triangle near the hull are skipped before their
        // surfaces are looked up and their tree is walked, as in
        // `body_contacts_cached`.
        let miss = packed_contacts::MissTest::swept(bounds);
        let mut hits = Vec::new();
        for c in self.near.near(bounds, &miss).map(|i| &self.chunks[i]) {
            if hits.len() == capacity {
                break;
            }
            if c.material_keys.len() > 16 {
                return Err(grid_world::Error(
                    "packed body material count exceeds bound",
                ));
            }
            let sheet_mask = || {
                let mut mask = 0;
                for (j, &key) in c.material_keys.iter().enumerate() {
                    mask |= u32::from(sheet(key)?) << j;
                }
                Ok(mask)
            };
            hits.extend(grid_world::continuous::sweep_packed(
                swept,
                bounds,
                &c.mesh(),
                &c.material_indices,
                sheet_mask,
                ROAD_MARGIN,
                query,
                capacity - hits.len(),
                Some(&c.checked),
            )?);
        }
        Ok(hits)
    }
    /// AE3F20, the boundary sheet's swept callback (B18E70 entry (0, 10);
    /// AE95B0 is the sheet's ordinary contact generator, as in
    /// [`Self::body_contacts`]): one mesh swept from `start` to `end` against
    /// the attached boundary when its swept bounds reach it, at most
    /// `capacity` hits ([`grid_world::continuous::sweep_sheet`]). The sheet
    /// shape's margin is none, as in its contacts.
    pub fn sweep_boundary(
        &self,
        swept: &grid_world::continuous::SweptHull<'_>,
        query: &grid_world::convex_distance::ContactSettings,
        capacity: usize,
        mut sheet: impl FnMut([u8; 4]) -> Result<bool, grid_world::Error>,
    ) -> Result<Vec<grid_world::continuous::Hit>, grid_world::Error> {
        let Some(boundary) = &self.boundary else {
            return Ok(Vec::new());
        };
        if capacity == 0 {
            return Ok(Vec::new());
        }
        let bounds = swept.bounds(query.margin)?;
        let [low, high] = bounds;
        if (0..3).any(|j| low[j] > boundary.bounds[j + 3] || high[j] < boundary.bounds[j]) {
            return Ok(Vec::new());
        }
        // Only bits 0..15 are read (material index & 0xf).
        let sheet_mask = || {
            let mut mask = 0;
            for (j, &key) in boundary.material_keys.iter().enumerate().take(16) {
                mask |= u32::from(sheet(key)?) << j;
            }
            Ok(mask)
        };
        let checked = self.boundary_checked.unwrap_or_else(|| boundary.checked());
        grid_world::continuous::sweep_sheet(
            swept,
            bounds,
            &boundary.mesh(),
            &boundary.material_indices,
            sheet_mask,
            0.,
            query,
            capacity,
            Some(&checked),
        )
    }
    /// AE34B0: [`Self::sweep_road`] against the route props (entity boxes
    /// and round primitives) but those in `skip`,
    /// [`crate::entity_geometry::Props::sweep`].
    pub fn sweep_props(
        &self,
        swept: &grid_world::continuous::SweptHull<'_>,
        query: &grid_world::convex_distance::ContactSettings,
        capacity: usize,
        skip: &[usize],
    ) -> Result<Vec<grid_world::continuous::Hit>, grid_world::Error> {
        match &self.props {
            Some(props) => props.sweep(swept, query, capacity, self.props_index.as_deref(), skip),
            None => Ok(Vec::new()),
        }
    }
    /// The material code of the road under a body contact: a short ray through
    /// `point` along `normal`, both ways.
    pub fn code_at(&self, point: [f32; 3], normal: [f32; 3]) -> Option<[u8; 4]> {
        let at = |s: f32| [point[0] + normal[0] * s, point[1] + normal[1] * s, point[2] + normal[2] * s, 1.];
        [(0.25, -0.25), (-0.25, 0.25)]
            .into_iter()
            .find_map(|(a, b)| Some(self.cut(at(a), at(b)).ok()??.material))
    }
    /// The material code of the boundary sheet at a contact with it.
    pub fn boundary_code_at(&self, point: [f32; 3]) -> Option<[u8; 4]> {
        self.boundary.as_ref()?.code_at(point)
    }
    /// A road without triangles.
    #[cfg(test)]
    pub(crate) fn empty() -> Self {
        Self {
            grid: Arc::new(Grid { bounds: [0., 0., 1., 1.], active: false, tiles: Vec::new() }),
            chunks: Arc::new(Vec::new()),
            near: Arc::default(),
            triangle_count: 0,
            boundary: None,
            props: None,
            boundary_checked: None,
            props_index: None,
        }
    }
    /// Where `start`→`end` first meets the road: the share of the way
    /// (`fraction`), the road's normal and its material.
    pub fn cut(
        &self,
        start: [f32; 4],
        end: [f32; 4],
    ) -> Result<Option<grid_world::packed_shape::Hit>, grid_world::Error> {
        let hit = self.query(start, end, &mut Cache::default())?.hit;
        Ok(hit.map(|h| h.contact))
    }
    /// Where `start`→`end` first meets something that stands still: the road
    /// (96B7F0), the boundary sheet or a route prop (A71F40 on layer 9, which
    /// meets their layers 0x18 and 2, 3, 4, 0x1E, 0x1F; 7B5200). At the same
    /// place the road comes last, as in 9D7FE0.
    pub fn meets(&self, start: [f32; 4], end: [f32; 4]) -> Result<Option<Met>, grid_world::Error> {
        let met = |fraction: f32, [x, y, z, _]: [f32; 4], code: [u8; 4]| Met {
            fraction,
            normal: [x, y, z],
            surface: crate::contact_effects::Surface::Code(code),
        };
        let sheet = match &self.boundary {
            Some(boundary) => boundary.meets(start, end)?.map(|h| met(h.fraction, h.normal, h.material)),
            None => None,
        };
        let prop = (self.props.as_ref())
            .and_then(|p| p.meets(start, end, self.props_index.as_deref()))
            .map(|(e, material)| met(e.fraction, e.normal, material));
        let road = self.cut(start, end)?.map(|h| met(h.fraction, h.normal, h.material));
        Ok([sheet, prop, road].into_iter().flatten().reduce(|a, b| if b.fraction < a.fraction { b } else { a }))
    }
    pub fn query(
        &self,
        start: [f32; 4],
        end: [f32; 4],
        cache: &mut Cache,
    ) -> Result<packed_world::Query, grid_world::Error> {
        packed_world::query_sequential(
            &self.grid,
            self.chunks.len(),
            |i| {
                let c = &self.chunks[i];
                packed_world::Shape {
                    id: i as u32 + 1,
                    mesh: c.mesh(),
                    materials: &c.materials,
                }
            },
            start,
            end,
            cache,
        )
    }
}

#[cfg(test)]
mod tests {
    /// Every shipped route's `track.jpk` loads, so the load-time limits
    /// (chunk materials, the 256-triangle leaf of the query) refuse none of
    /// them (row 83, docs/RUNTIME_LIMITS_AUDIT.md S3).
    #[test]
    #[ignore = "requires GRID_GAME_ROOT"]
    fn every_route_collision_archive_loads() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let mut files = Vec::new();
        let mut stack = vec![root.join("tracks")];
        while let Some(dir) = stack.pop() {
            for entry in grid_formats::game_fs::read_dir(&dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    stack.push(path);
                } else if path
                    .file_name()
                    .is_some_and(|n| n.eq_ignore_ascii_case("track.jpk"))
                {
                    files.push(path);
                }
            }
        }
        files.sort();
        assert!(files.len() > 40, "{} track.jpk files", files.len());
        let failed: Vec<_> = files
            .iter()
            .filter_map(|path| {
                let bytes = grid_formats::game_fs::read(path).unwrap();
                super::Track::read(&bytes)
                    .err()
                    .map(|e| format!("{}: {e}", path.display()))
            })
            .collect();
        println!("{} collision archives", files.len());
        assert!(failed.is_empty(), "{failed:#?}");
    }

    /// The sweep's early-out only skips chunks the full search takes no hit
    /// from: random hulls near random road triangles, bit for bit.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT"]
    fn the_road_sweep_equals_a_search_of_every_chunk() {
        use grid_world::{continuous, convex_distance};
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let query = convex_distance::ContactSettings { margin: 0.05, directions: [[1., 0., 0., 0.]; 44] };
        let sheet = |key: [u8; 4]| Ok(key[0].is_multiple_of(2));
        let run = |route: &str| {
            let path = root.join("tracks").join(route).join("track.jpk");
            let track = super::Track::read(&grid_formats::game_fs::read(path).unwrap()).unwrap();
            let mut seed = 1u32;
            let mut random = |range: f32| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                ((seed >> 8) as f32 / 8_388_608. - 1.) * range
            };
            let (mut hits, mut skipped, mut searched) = (0, 0, 0);
            let away = |b: [[f32; 4]; 2], c: &super::Chunk| {
                (0..3).any(|j| b[0][j] > c.bounds[j + 3] || b[1][j] < c.bounds[j])
            };
            for i in 0..3000 {
                let c = &track.chunks[i * 7919 % track.chunks.len()];
                let p = c.positions[i * 104_729 % c.positions.len()];
                let mut start = [[1., 0., 0., 0.], [0., 1., 0., 0.], [0., 0., 1., 0.], [0., 0., 0., 1.]];
                for j in 0..3 {
                    start[3][j] = p[j] + random(2.5);
                }
                let mut end = start;
                for v in &mut end[3][..3] {
                    *v += random(1.2);
                }
                let hull = convex_distance::Hull::Cylinder { radius: 0.9, half_height: 0.6 };
                let swept = continuous::SweptHull::new(hull, start, end);
                let bounds = swept.bounds(query.margin + super::ROAD_MARGIN).unwrap();
                let miss = super::packed_contacts::MissTest::swept(bounds);
                // The groups of chunks list what a test of each chunk keeps,
                // also for bounds a query refuses.
                let mut strange = bounds;
                strange[i % 2][i % 3] = [f32::NAN, f32::INFINITY, -2e6, 2e6][i % 4];
                for b in [bounds, strange] {
                    let miss = super::packed_contacts::MissTest::swept(b);
                    let each: Vec<usize> = (0..track.chunks.len())
                        .filter(|&k| !away(b, &track.chunks[k]) && !miss.misses(&track.chunks[k].checked, false))
                        .collect();
                    assert!(track.near.near(b, &miss).eq(each), "{route} {i}");
                }
                let mut full = Vec::new();
                for c in track.chunks.iter() {
                    if away(bounds, c) {
                        continue;
                    }
                    let mask = (c.material_keys.iter().enumerate())
                        .fold(0, |m, (j, &key)| m | u32::from(sheet(key).unwrap()) << j);
                    let found = continuous::sweep_packed(
                        &swept, bounds, &c.mesh(), &c.material_indices, || Ok(mask),
                        super::ROAD_MARGIN, &query, continuous::MAX_RECORDS, Some(&c.checked),
                    )
                    .unwrap();
                    let misses = miss.misses(&c.checked, false);
                    assert!(!misses || found.is_empty(), "{route} {i}");
                    skipped += usize::from(misses);
                    searched += 1;
                    full.extend(found);
                }
                let fast = track.sweep_road(&swept, &query, continuous::MAX_RECORDS, sheet).unwrap();
                let bits = |h: &[continuous::Hit]| -> Vec<u32> {
                    h.iter().flat_map(|h| [h.time].into_iter().chain(h.point).chain(h.normal)).map(f32::to_bits).collect()
                };
                assert_eq!(bits(&fast), bits(&full), "{route} {i}");
                hits += full.len();
            }
            println!("{route}: {hits} hits, {skipped} of {searched} chunk searches skipped");
            assert!(hits > 0 && skipped > 0, "{route}");
        };
        std::thread::scope(|s| {
            for route in ["europe/donington/route_0", "usa/detroit/route_9", "japan/haruna/route_0", "europe/le_mans/route_0"] {
                s.spawn(move || run(route));
            }
        });
    }
}
