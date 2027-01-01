//! Fresh cold body/packed contacts for the selected inactive correction bounds.
use crate::{
    Error, contact_manifold, convex_distance, packed_candidates, plane_gap,
    packed_query, physical_pose::Matrix, spawn::reference_seed,
};
type V = [f32; 4];
fn dot(a: V, b: V) -> f32 {
    (a[0] * b[0] + a[1] * b[1]) + (a[2] * b[2] + a[3] * b[3])
}
fn sub(a: V, b: V) -> V {
    std::array::from_fn(|j| a[j] - b[j])
}
fn cross(a: V, b: V) -> V {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
        0.,
    ]
}
pub struct Settings {
    /// The moving mesh's margin and the sampled directions.
    pub query: convex_distance::ContactSettings,
    /// The packed shape's +0x220 margin, which AEA1F0 gives every candidate
    /// triangle (B212D0); road chunks have 0.02.
    pub shape_margin: f32,
    pub contact_capacity: usize,
    pub cache_enabled: bool,
    pub candidate_capacity: usize,
    /// Shape +0x290, a dword tested with `1 << material` (AEAFE5 [V]); the
    /// material field is four bits, so up to 16 keys.
    pub sheet_mask: u32,
    /// Selected constructor state only. Populated correction bounds are unsupported.
    pub correction_bounds: V,
}
pub struct Output {
    pub contacts: Vec<contact_manifold::Contact>,
    /// Carried distance-query direction, independent of the publication normal.
    pub direction: V,
    pub candidates: Option<packed_candidates::Output>,
}
/// One fresh pair query, preserving its support cache and manifold across triangles.
/// Source face normals must already have undergone moving-shape initialization.
pub fn calculate<'m>(
    mesh: impl Into<convex_distance::Hull<'m>>,
    matrix: Matrix,
    track: &packed_query::Mesh<'_>,
    materials: &[u8],
    settings: &Settings,
) -> Result<Output, Error> {
    calculate_owned(mesh.into(), matrix, track, materials, settings, false)
}

/// Checks of one packed mesh and its material indices that do not depend on
/// the moving body. An immutable track mesh evaluates them once ([`check`]).
#[derive(Clone, Copy, Debug, Default)]
pub struct Checked {
    materials: bool,
    pub(crate) mesh: bool,
    /// Within the narrow (undecoded) collector's vertex bound.
    narrow: bool,
    /// Vertex bounds of all reachable triangles of a structurally sound tree.
    reach: Option<[f32; 6]>,
}

pub fn check(track: &packed_query::Mesh<'_>, materials: &[u8]) -> Checked {
    let mesh = packed_candidates::mesh_valid(track);
    Checked {
        materials: materials_valid(track, materials),
        mesh,
        narrow: track.vertices.len() <= 1024,
        reach: if mesh {
            packed_candidates::reach(track)
        } else {
            None
        },
    }
}

/// Distance beyond which a body's bounds cannot reach a triangle through the
/// collector's centred overlap test despite f32 rounding. The test compares
/// `p - center` with the half extent: the centre and the half extent are a few
/// ulp of the bounds' largest coordinate off, and the subtraction rounds
/// relative to the distance itself, so 1e-5 of that coordinate (over 80 ulp)
/// covers both.
fn reach_margin(bounds: [V; 2]) -> f32 {
    let largest = (bounds.iter())
        .flat_map(|b| &b[..3])
        .fold(1f32, |m, x| m.max(x.abs()));
    1e-5 * largest
}

fn materials_valid(track: &packed_query::Mesh<'_>, materials: &[u8]) -> bool {
    materials.len() == track.triangles.len() && materials.iter().all(|&x| x < 16)
}

/// Sampling directions accepted by the pair query.
pub fn directions_valid(query: &convex_distance::ContactSettings) -> bool {
    !query.directions.iter().any(|d| {
        d[3] != 0.
            || d.iter().any(|x| !x.is_finite() || x.abs() > 2.)
            || !(0.99..=1.01).contains(&dot(*d, *d))
    })
}

/// Values the caller already holds for repeated pair queries of one moving
/// body: [`check`] of this unchanged packed mesh/materials,
/// [`directions_valid`] of `settings.query`, and the successful
/// `mesh.world_bounds(matrix, settings.query.margin)`.
pub struct Known {
    pub checked: Checked,
    pub directions: bool,
    pub bounds: [V; 2],
}

impl Known {
    /// True when [`calculate_known`] (`decoded` false) or
    /// [`calculate_decoded_known`] provably returns no contacts and no
    /// error with these settings: every check passes and every reachable
    /// triangle lies more than [`reach_margin`] beyond the body bounds on
    /// some axis, so no candidate passes the overlap test.
    pub fn misses(&self, settings: &Settings, decoded: bool) -> bool {
        MissTest::new(settings, self.directions, self.bounds).misses(&self.checked, decoded)
    }
}

/// [`Known::misses`] for one body against many packed shapes: the body's
/// terms are evaluated once. `settings` may differ per shape only in
/// `contact_capacity` (at most [`crate::MAX_CONTACTS_PER_COLLISION`]) and `sheet_mask`, which the test does
/// not read beyond that bound.
pub struct MissTest {
    valid: bool,
    low: [f32; 3],
    high: [f32; 3],
}

impl MissTest {
    pub fn new(settings: &Settings, directions: bool, bounds: [V; 2]) -> Self {
        Self {
            valid: settings.contact_capacity <= crate::MAX_CONTACTS_PER_COLLISION
                && settings.candidate_capacity <= 32768
                && settings.correction_bounds == [f32::MAX; 4]
                && directions
                && packed_candidates::bounds_valid(bounds),
            ..Self::swept(bounds)
        }
    }
    /// The test for a continuous sweep, whose candidates come from `bounds`
    /// alone (`continuous::sweep_packed`, `continuous::sweep_sheet`).
    pub fn swept(bounds: [V; 2]) -> Self {
        let margin = reach_margin(bounds);
        Self {
            valid: packed_candidates::bounds_valid(bounds),
            low: std::array::from_fn(|j| bounds[0][j] - margin),
            high: std::array::from_fn(|j| bounds[1][j] + margin),
        }
    }
    pub fn misses(&self, checked: &Checked, decoded: bool) -> bool {
        let Some(reach) = checked.reach_known(decoded) else {
            return false;
        };
        self.valid && (0..3).any(|j| reach[j + 3] < self.low[j] || reach[j] > self.high[j])
    }
}

impl Checked {
    /// The triangles' bounds, if they alone decide [`MissTest::misses`].
    fn reach_known(&self, decoded: bool) -> Option<[f32; 6]> {
        self.reach.filter(|_| self.materials && self.mesh && (decoded || self.narrow))
    }
}

/// Eight boxes, coordinate by coordinate: least x, y, z, greatest x, y, z.
type Eight = [[f32; 8]; 6];

/// Which of the eight touch the box from `low` to `high`, one bit each.
fn touching(boxes: &Eight, low: [f32; 3], high: [f32; 3]) -> u8 {
    let mut apart = [false; 8];
    for j in 0..3 {
        for (i, apart) in apart.iter_mut().enumerate() {
            *apart |= (low[j] > boxes[j + 3][i]) | (high[j] < boxes[j][i]);
        }
    }
    if apart == [true; 8] {
        return 0;
    }
    (0..8).fold(0, |mask, i| mask | u8::from(!apart[i]) << i)
}

/// The packed shapes of a road by their bounds and by [`MissTest::misses`],
/// eight at a time.
#[derive(Default)]
pub struct Shapes {
    count: usize,
    bounds: Vec<Eight>,
    reach: Vec<Eight>,
}

impl Shapes {
    /// `shapes`: each shape's bounds and, unless a query must always look at
    /// it, its checks.
    pub fn new(shapes: impl ExactSizeIterator<Item = ([f32; 6], Option<Checked>)>) -> Self {
        let none = [[0.; 8]; 6];
        let count = shapes.len();
        let groups = count.div_ceil(8);
        let mut all = Self { count, bounds: vec![none; groups], reach: vec![none; groups] };
        const EVERYWHERE: [f32; 6] =
            [f32::NEG_INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY, f32::INFINITY, f32::INFINITY, f32::INFINITY];
        for (i, (bounds, checked)) in shapes.enumerate() {
            let reach = checked.and_then(|c| c.reach_known(false)).unwrap_or(EVERYWHERE);
            for j in 0..6 {
                all.bounds[i / 8][j][i % 8] = bounds[j];
                all.reach[i / 8][j][i % 8] = reach[j];
            }
        }
        all
    }

    /// In order, the shapes whose bounds touch `bounds` and which `miss` does
    /// not rule out.
    pub fn near(&self, bounds: [V; 2], miss: &MissTest) -> impl Iterator<Item = usize> + '_ {
        let [low, high] = bounds.map(|b| [b[0], b[1], b[2]]);
        let reach = miss.valid.then_some((miss.low, miss.high));
        self.bounds.iter().zip(&self.reach).enumerate().flat_map(move |(group, (bounds, reaches))| {
            let mut mask = touching(bounds, low, high);
            if let Some((low, high)) = reach
                && mask != 0
            {
                mask &= touching(reaches, low, high);
            }
            std::iter::from_fn(move || {
                let i = (mask != 0).then(|| group * 8 + mask.trailing_zeros() as usize);
                mask &= mask.wrapping_sub(1);
                i
            })
        })
        .take_while(|&i| i < self.count)
    }
}

/// [`calculate`] reusing [`Known`] values: the same contacts, without the
/// carried direction and candidate stores.
pub fn calculate_known<'m>(
    mesh: impl Into<convex_distance::Hull<'m>>,
    matrix: Matrix,
    track: &packed_query::Mesh<'_>,
    materials: &[u8],
    settings: &Settings,
    known: &Known,
) -> Result<Vec<contact_manifold::Contact>, Error> {
    Ok(
        generate(mesh.into(), matrix, track, materials, settings, false, Some(known))?
            .map_or_else(Vec::new, |g| g.contacts),
    )
}

/// [`calculate_decoded`] reusing [`Known`] values: the same contacts.
pub fn calculate_decoded_known<'m>(
    mesh: impl Into<convex_distance::Hull<'m>>,
    matrix: Matrix,
    track: &packed_query::Mesh<'_>,
    materials: &[u8],
    settings: &Settings,
    known: &Known,
) -> Result<Vec<contact_manifold::Contact>, Error> {
    Ok(
        generate(mesh.into(), matrix, track, materials, settings, true, Some(known))?
            .map_or_else(Vec::new, |g| g.contacts),
    )
}

/// Selected source-decoded wider-vertex tree using the shared cold query and
/// manifold path. The adapter must retain child order and material sheet flags.
pub fn calculate_decoded<'m>(
    mesh: impl Into<convex_distance::Hull<'m>>,
    matrix: Matrix,
    track: &packed_query::Mesh<'_>,
    materials: &[u8],
    settings: &Settings,
) -> Result<Output, Error> {
    calculate_owned(mesh.into(), matrix, track, materials, settings, true)
}

fn calculate_owned(
    mesh: convex_distance::Hull<'_>,
    matrix: Matrix,
    track: &packed_query::Mesh<'_>,
    materials: &[u8],
    settings: &Settings,
    decoded: bool,
) -> Result<Output, Error> {
    Ok(
        match generate(mesh, matrix, track, materials, settings, decoded, None)? {
            Some(g) => Output {
                contacts: g.contacts,
                direction: g.direction,
                candidates: Some(g.candidates.output()),
            },
            None => Output {
                contacts: Vec::new(),
                direction: [0.; 4],
                candidates: None,
            },
        },
    )
}

struct Generated {
    contacts: Vec<contact_manifold::Contact>,
    direction: V,
    candidates: packed_candidates::Collected,
}

/// The pair query; `None` when the controls disable generation.
fn generate(
    mesh: convex_distance::Hull<'_>,
    matrix: Matrix,
    track: &packed_query::Mesh<'_>,
    materials: &[u8],
    settings: &Settings,
    decoded: bool,
    known: Option<&Known>,
) -> Result<Option<Generated>, Error> {
    if settings.contact_capacity > crate::MAX_CONTACTS_PER_COLLISION
        || settings.candidate_capacity > 32768
        || settings.correction_bounds != [f32::MAX; 4]
        || !(0. ..=1.).contains(&settings.shape_margin)
        || !known.map_or_else(
            || materials_valid(track, materials),
            |k| k.checked.materials,
        )
        || !known.map_or_else(|| directions_valid(&settings.query), |k| k.directions)
    {
        return Err(Error("unsupported packed contact controls"));
    }
    // B212D0 widens the body's bounds by the packed shape's margin.
    let bounds = match known {
        Some(k) => k.bounds,
        None => mesh.world_bounds(matrix, settings.query.margin + settings.shape_margin)?,
    };
    if settings.contact_capacity == 0 || !settings.cache_enabled {
        return Ok(None);
    }
    let candidates = packed_candidates::collect_set(
        track,
        bounds,
        settings.candidate_capacity,
        known.map(|k| k.checked.mesh),
        decoded,
    )?;
    let mut result = Generated {
        contacts: Vec::new(),
        direction: [0.; 4],
        candidates,
    };
    if result.candidates.accepted.is_empty() {
        return Ok(Some(result));
    }
    // Only these callers leave the last query's direction alone.
    let clear = match (known, mesh) {
        (Some(_), convex_distance::Hull::Mesh(mesh)) => plane_gap::Moving::new(mesh, &matrix, &matrix),
        _ => None,
    }
    .is_some_and(|hull| {
        result.candidates.accepted.iter().all(|&id| {
            let triangle = track.triangles[id].map(|index| track.vertices[index as usize]);
            hull.clear(triangle, settings.query.margin + settings.shape_margin)
        })
    });
    if clear && !plane_gap::audit() {
        return Ok(Some(result));
    }
    let mut context = convex_distance::Context::new();
    for &id in &result.candidates.accepted {
        let triangle = track.triangles[id].map(|index| {
            let p = track.vertices[index as usize];
            [p[0], p[1], p[2], 1.]
        });
        let answer =
            triangle_contacts(&mut context, mesh, matrix, triangle, materials[id], settings, result.direction, &result.contacts);
        let Some((direction, contacts)) = crate::unanswered::or_none(&[&matrix], answer)? else {
            context = convex_distance::Context::new();
            continue;
        };
        result.direction = direction;
        if let Some(contacts) = contacts {
            assert!(!clear, "a hull clear of every triangle touches {triangle:?} at {matrix:?}");
            result.contacts = contacts;
            if result.contacts.len() == settings.contact_capacity {
                break;
            }
        }
    }
    Ok(Some(result))
}

/// One triangle of the pair: the query's final direction, and all contacts
/// so far when the triangle touches the body.
#[allow(clippy::too_many_arguments)]
fn triangle_contacts(
    context: &mut convex_distance::Context,
    mesh: convex_distance::Hull<'_>,
    matrix: Matrix,
    triangle: [V; 3],
    material: u8,
    settings: &Settings,
    direction: V,
    existing: &[contact_manifold::Contact],
) -> Result<(V, Option<Vec<contact_manifold::Contact>>), Error> {
    let query = context.contact_triangle(
        mesh,
        matrix,
        triangle,
        settings.shape_margin,
        direction,
        &settings.query,
    )?;
    if let Some(witnesses) = query.witnesses {
        let difference = sub(witnesses[0], witnesses[1]);
        let square = dot(difference, difference);
        let depth = if square == 0. {
            0.
        } else {
            let seed = reference_seed(square, false)?;
            let product = seed * square;
            ((1. - product * seed) * product) * 0.5 + product
        };
        if depth <= f32::from_bits(0x3a83_126f) {
            return Ok((query.direction, None));
        }
        let normal = if settings.sheet_mask & (1 << material) == 0 {
            contact_manifold::witness_normal(difference, depth, witnesses, query.direction)
        } else {
            let n = cross(sub(triangle[0], triangle[1]), sub(triangle[0], triangle[2]));
            let square = dot(n, n);
            let seed = reference_seed(square, false)?;
            let inverse = ((1. - (seed * square) * seed) * seed) * 0.5 + seed;
            n.map(|x| inverse * x)
        };
        let manifold_settings = contact_manifold::Settings {
            margin: settings.query.margin,
            shape_margin: settings.shape_margin,
            normal,
            fallback_point: witnesses[1],
            fallback_depth: depth,
            capacity: settings.contact_capacity - existing.len(),
        };
        let contacts = match mesh {
            convex_distance::Hull::Mesh(mesh) => {
                contact_manifold::calculate_oriented_append(
                    context,
                    mesh,
                    matrix,
                    triangle,
                    &manifold_settings,
                    existing,
                    witnesses[0],
                )?
                .manifold
                .contacts
            }
            round => crate::round_contacts::round_triangle_append(
                round,
                matrix,
                triangle,
                &manifold_settings,
                existing,
                witnesses[0],
            )?,
        };
        return Ok((query.direction, Some(contacts)));
    }
    Ok((query.direction, None))
}

#[cfg(test)]
mod tests {

    use grid_math::SimMath;
    use super::*;
    use std::collections::BTreeMap;
    #[test]
    fn fresh_contacts_capacity_separation_and_scope_guards() {
        let mesh = crate::collision_mesh::build(
            &[
                [1., 1., 1., 1.],
                [-1., -1., 1., 1.],
                [-1., 1., -1., 1.],
                [1., -1., -1., 1.],
            ],
            &[[0, 1, 2], [0, 3, 1], [0, 2, 3], [1, 3, 2]],
            0,
        )
        .unwrap();
        let span = mesh.bytes().len() as u32;
        let shape = mesh
            .initialize_shape(
                crate::collision_mesh::ShapeSettings {
                    span,
                    scalar220: 0.01,
                    layer: 0,
                    flag_c0: false,
                },
                0,
            )
            .unwrap();
        let matrix = [
            [1., 0., 0., 0.],
            [0., 1., 0., 0.],
            [0., 0., 1., 0.],
            [0., 0., 0., 1.],
        ];
        let vertices = [[-5., 0., -5.], [5., 0., -5.], [0., 0., 5.]];
        let leaves = BTreeMap::from([(0, vec![0])]);
        let track = packed_query::Mesh {
            bounds: [-5., -5., -5., 5., 5., 5.],
            vertices: &vertices,
            triangles: &[[0, 1, 2]],
            nodes: &[0x8000],
            leaves: &leaves,
        };
        let axes = [
            [1., 0., 0., 0.],
            [-1., 0., 0., 0.],
            [0., 1., 0., 0.],
            [0., -1., 0., 0.],
            [0., 0., 1., 0.],
            [0., 0., -1., 0.],
        ];
        let mut settings = Settings {
            query: convex_distance::ContactSettings {
                margin: 0.01,
                directions: std::array::from_fn(|i| axes[i % 6]),
            },
            shape_margin: 0.,
            contact_capacity: 16,
            cache_enabled: true,
            candidate_capacity: 16,
            sheet_mask: 0,
            correction_bounds: [f32::MAX; 4],
        };
        let full = calculate(shape.mesh(), matrix, &track, &[0], &settings).unwrap();
        assert!(!full.contacts.is_empty());
        assert_eq!(full.candidates.unwrap().accepted, [0]);
        settings.contact_capacity = 1;
        let limited = calculate(shape.mesh(), matrix, &track, &[0], &settings).unwrap();
        assert_eq!(limited.contacts.len(), 1);
        let mut far = matrix;
        far[3][1] = 10.;
        assert!(
            calculate(shape.mesh(), far, &track, &[0], &settings)
                .unwrap()
                .contacts
                .is_empty()
        );
        settings.contact_capacity = 0;
        assert!(
            calculate(shape.mesh(), matrix, &track, &[0], &settings)
                .unwrap()
                .candidates
                .is_none()
        );
        settings.query.directions[0][0] = f32::NAN;
        assert!(calculate(shape.mesh(), matrix, &track, &[0], &settings).is_err());
        settings.query.directions[0] = axes[0];
        settings.correction_bounds = [-5., 5., -5., 5.];
        assert!(calculate(shape.mesh(), matrix, &track, &[0], &settings).is_err());
    }

    /// A car-sized box touching a road triangle by 1 to 4 mm, 2 km from the
    /// origin: every contact points along the road's normal and is as deep as
    /// the touch.
    #[test]
    fn a_shallow_touch_far_from_the_origin_points_up() {
        let half = [0.9f32, 0.55, 2.4];
        let points: Vec<V> = (0..8)
            .map(|i| [0, 1, 2, 3].map(|j| if j == 3 { 1. } else if i >> j & 1 == 0 { -half[j] } else { half[j] }))
            .collect();
        let faces = [
            [0, 2, 3], [0, 3, 1], [4, 5, 7], [4, 7, 6], [0, 1, 5], [0, 5, 4],
            [2, 6, 7], [2, 7, 3], [0, 4, 6], [0, 6, 2], [1, 3, 7], [1, 7, 5],
        ];
        let mesh = crate::collision_mesh::build(&points, &faces, 0).unwrap();
        let settings = crate::collision_mesh::ShapeSettings {
            span: mesh.bytes().len() as u32,
            scalar220: 0.02,
            layer: 0,
            flag_c0: false,
        };
        let shape = mesh.initialize_shape(settings, 0).unwrap();
        let vertices = [[-370.71313, 28.980135, -2052.5898], [-374.19693, 28.96856, -2047.3458], [-368.75488, 28.872944, -2047.3137]];
        let leaves = BTreeMap::from([(0, vec![0])]);
        let track = packed_query::Mesh {
            bounds: [-375., 28., -2053., -368., 30., -2047.],
            vertices: &vertices,
            triangles: &[[0, 1, 2]],
            nodes: &[0x8000],
            leaves: &leaves,
        };
        let [a, b, c] = vertices.map(|p| [p[0], p[1], p[2], 1.]);
        let up = contact_manifold::normalize(cross(sub(b, a), sub(c, a))).unwrap();
        let up = if up[1] < 0. { up.map(|v| -v) } else { up };
        let axes = [[1., 0., 0., 0.], [0., 1., 0., 0.], [0., 0., 1., 0.]];
        let settings = Settings {
            query: convex_distance::ContactSettings {
                margin: 0.02,
                directions: std::array::from_fn(|i| axes[i % 3].map(|v| if i % 6 < 3 { v } else { -v })),
            },
            shape_margin: 0.02,
            contact_capacity: 16,
            cache_enabled: true,
            candidate_capacity: 16,
            sheet_mask: 0,
            correction_bounds: [f32::MAX; 4],
        };
        let (mut touches, mut worst, mut deepest) = (0, 1f32, 0f32);
        for step in 0..4000 {
            let t = step as f32;
            // Yaw, and a lean of up to 6 degrees about two axes.
            let (yaw, pitch, roll) = (t * 0.7, 0.1 * (t * 0.37).sim_sin(), 0.1 * (t * 0.53).sim_sin());
            let y = [yaw.sim_sin(), yaw.sim_cos()];
            let z = [y[0] * pitch.sim_cos(), pitch.sim_sin(), y[1] * pitch.sim_cos(), 0.];
            let flat = [y[1], 0., -y[0], 0.];
            let lift = cross(z, flat);
            let x: V = std::array::from_fn(|j| roll.sim_cos() * flat[j] + roll.sim_sin() * lift[j]);
            let mut matrix = [x, cross(z, x), z, [0., 0., 0., 1.]];
            // The box's reach below its centre along the road's normal.
            let reach: f32 = (0..3).map(|k| half[k] * dot(matrix[k], up).abs()).sum();
            let depth = 0.0011 + 0.003 * (t * 0.61803).fract();
            let height = reach + 0.04 - depth;
            matrix[3] = [-371. + height * up[0], 0., -2049. + height * up[2], 1.];
            let base = a[1] - ((-371. - a[0]) * up[0] + (-2049. - a[2]) * up[2]) / up[1];
            matrix[3][1] = base + height * up[1];
            for contact in calculate(shape.mesh(), matrix, &track, &[0], &settings).unwrap().contacts {
                touches += 1;
                worst = worst.min(dot(contact.normal, up));
                deepest = deepest.max(contact.penetration);
            }
        }
        assert!(touches > 1000, "{touches}");
        assert!(worst > 0.99 && deepest < 0.02, "along the normal {worst}, {deepest} m deep, {touches} contacts");
    }

    #[test]
    fn known_queries_match_and_misses_are_empty() {
        let mesh = crate::collision_mesh::build(
            &[
                [1., 1., 1., 1.],
                [-1., -1., 1., 1.],
                [-1., 1., -1., 1.],
                [1., -1., -1., 1.],
            ],
            &[[0, 1, 2], [0, 3, 1], [0, 2, 3], [1, 3, 2]],
            0,
        )
        .unwrap();
        let span = mesh.bytes().len() as u32;
        let shape = mesh
            .initialize_shape(
                crate::collision_mesh::ShapeSettings {
                    span,
                    scalar220: 0.01,
                    layer: 0,
                    flag_c0: false,
                },
                0,
            )
            .unwrap();
        // Two quadrant leaves of a 20 m square; the other quadrants are empty.
        let vertices = [
            [-10., 0., -10.],
            [-1., 0., -10.],
            [-10., 0., -1.],
            [1., 0., 1.],
            [10., 0., 1.],
            [1., 0., 10.],
        ];
        let leaves = BTreeMap::from([(0, vec![0]), (1, vec![1])]);
        let nodes = [1, 0xffff, 0x8001, 0x8000, 0xffff];
        let track = packed_query::Mesh {
            bounds: [-10., -5., -10., 10., 5., 10.],
            vertices: &vertices,
            triangles: &[[0, 1, 2], [3, 4, 5]],
            nodes: &nodes,
            leaves: &leaves,
        };
        let axes = [
            [1., 0., 0., 0.],
            [-1., 0., 0., 0.],
            [0., 1., 0., 0.],
            [0., -1., 0., 0.],
            [0., 0., 1., 0.],
            [0., 0., -1., 0.],
        ];
        let settings = Settings {
            query: convex_distance::ContactSettings {
                margin: 0.01,
                directions: std::array::from_fn(|i| axes[i % 6]),
            },
            shape_margin: 0.,
            contact_capacity: 16,
            cache_enabled: true,
            candidate_capacity: 16,
            sheet_mask: 0,
            correction_bounds: [f32::MAX; 4],
        };
        let checked = check(&track, &[0, 0]);
        assert_eq!(checked.reach, Some([-10., 0., -10., 10., 0., 10.]));
        let (mut misses, mut hits) = (0, 0);
        for x in -16..=16 {
            for y in [-8, 0, 1, 6] {
                for z in -16..=16 {
                    let mut matrix = [
                        [1., 0., 0., 0.],
                        [0., 1., 0., 0.],
                        [0., 0., 1., 0.],
                        [0., 0., 0., 1.],
                    ];
                    matrix[3][..3].copy_from_slice(&[x as f32, y as f32, z as f32]);
                    let full = calculate(shape.mesh(), matrix, &track, &[0, 0], &settings).unwrap();
                    let known = Known {
                        checked,
                        directions: directions_valid(&settings.query),
                        bounds: shape.mesh().world_bounds(matrix, 0.01).unwrap(),
                    };
                    let contacts =
                        calculate_known(shape.mesh(), matrix, &track, &[0, 0], &settings, &known)
                            .unwrap();
                    assert_eq!(contacts, full.contacts);
                    if known.misses(&settings, false) {
                        assert!(
                            contacts.is_empty() && full.candidates.unwrap().accepted.is_empty()
                        );
                        misses += 1;
                    } else if !contacts.is_empty() {
                        hits += 1;
                    }
                }
            }
        }
        assert!(misses > 0 && hits > 0);
        // A tree with a missing child is never skipped.
        let broken = packed_query::Mesh {
            nodes: &nodes[..3],
            ..track
        };
        assert!(check(&broken, &[0, 0]).reach.is_none());
    }
}
