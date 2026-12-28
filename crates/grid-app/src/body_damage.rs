//! Independent CPU body-dent presentation; the original renderer is not emulated.
use bevy::{
    camera::primitives::Aabb,
    mesh::{Indices, PrimitiveTopology, VertexAttributeValues},
    prelude::*,
};
use grid_tools::body_deformation::{Field, Probes};
use std::sync::Mutex;
pub fn project(source: &Mesh, raw_bind: Mat4, field: &Field) -> Result<Mesh, &'static str> {
    if !raw_bind.is_finite() || raw_bind.determinant().abs() < 1e-8 {
        return Err("invalid body damage bind transform");
    }
    let inverse = raw_bind.inverse();
    if !inverse.is_finite() {
        return Err("invalid body damage inverse transform");
    }
    let Some(VertexAttributeValues::Float32x3(original)) =
        source.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        return Err("missing body damage source positions");
    };
    if original.is_empty()
        || original.len() > 1_000_000
        || original.iter().flatten().any(|v| !v.is_finite())
    {
        return Err("invalid body damage source positions");
    }
    let queries: Vec<_> = original
        .iter()
        .map(|p| {
            let p = raw_bind.transform_point3(Vec3::from_array(*p));
            [p.x, p.y, p.z, 1.]
        })
        .collect();
    let deltas = field.displacements(&queries).map_err(|e| e.0)?;
    if deltas.iter().all(|d| *d == [0.; 3]) {
        return Ok(source.clone());
    }
    let positions: Vec<_> = original
        .iter()
        .zip(deltas)
        .map(|(p, d)| {
            (Vec3::from_array(*p) + inverse.transform_vector3(Vec3::from_array(d))).to_array()
        })
        .collect();
    if positions
        .iter()
        .flatten()
        .any(|v| !v.is_finite() || v.abs() > 1e6)
    {
        return Err("body damage positions exceed bounds");
    }
    let moved = positions != *original;
    let mut mesh = source.clone();
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.compute_smooth_normals();
    let Some(VertexAttributeValues::Float32x3(normals)) = mesh.attribute(Mesh::ATTRIBUTE_NORMAL)
    else {
        return Err("missing body damage normals");
    };
    if normals.iter().flatten().any(|v| !v.is_finite()) {
        return Err("nonfinite body damage normals");
    }
    if moved {
        crate::car_reflection_overlay::paint_normal::clear_dented_basis(&mut mesh);
    }
    Ok(mesh)
}

/// Whether two projections of one source draw the same: positions and
/// normals equal (the rest of the mesh is the source's).
pub fn same_shape(a: &Mesh, b: &Mesh) -> bool {
    a.attribute(Mesh::ATTRIBUTE_POSITION) == b.attribute(Mesh::ATTRIBUTE_POSITION)
        && a.attribute(Mesh::ATTRIBUTE_NORMAL) == b.attribute(Mesh::ATTRIBUTE_NORMAL)
        && a.indices() == b.indices()
}

/// A part's projection of one field, as [`project`] gives it: `mesh` is
/// none when `drawn` already shows it ([`same_shape`]), and `bounds` and
/// `moved` are those of the projection either way.
pub struct Projection {
    pub mesh: Option<Mesh>,
    pub bounds: Aabb,
    /// Whether its positions differ from the source's.
    pub moved: bool,
}

/// A part's fixed projection data, so that each field costs only what it
/// changes (F864): the bind-space points, the triangles, and where each point
/// samples the car's lattice with its rest sample (set by the layout, fixed
/// per car). Each field then samples only the current lattice, and normals
/// are summed as `compute_smooth_normals` sums them, without a mesh copy; the
/// result has the bits of [`project`]. One per part (its source and bind).
#[derive(Default)]
pub struct Dents(Mutex<Option<Option<Cache>>>);

impl Dents {
    /// [`project`] of `field`, from this part's fixed data.
    pub fn project(
        &self,
        source: &Mesh,
        raw_bind: Mat4,
        field: &Field,
        drawn: Option<&Mesh>,
    ) -> Result<Projection, &'static str> {
        let Edit { change, bounds, moved } = self.edit(source, raw_bind, field, drawn)?;
        let mesh = change.map(|change| change.into_mesh(source, moved));
        Ok(Projection { mesh, bounds, moved })
    }

    /// [`Dents::project`] as the change it makes to `drawn`: only positions
    /// and normals ([`Change::Vertices`]) when `drawn` already holds the
    /// rest of the projection, so that neither this nor its writer copies
    /// the whole mesh (F1581).
    pub fn edit(&self, source: &Mesh, raw_bind: Mat4, field: &Field, drawn: Option<&Mesh>) -> Result<Edit, &'static str> {
        let mut cache = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if cache.is_none() {
            *cache = Some(Cache::new(source, raw_bind)?);
        }
        let Some(Some(cache)) = cache.as_mut() else {
            // A mesh this way does not take: projected whole.
            let mesh = project(source, raw_bind, field)?;
            let bounds = bevy::camera::primitives::MeshAabb::compute_aabb(&mesh)
                .ok_or("invalid projected body bounds")?;
            let moved = mesh.attribute(Mesh::ATTRIBUTE_POSITION) != source.attribute(Mesh::ATTRIBUTE_POSITION);
            let change = (!drawn.is_some_and(|d| same_shape(d, &mesh))).then_some(Change::Mesh(mesh));
            return Ok(Edit { change, bounds, moved });
        };
        let dented = cache.dent(field)?;
        let positions = dented.as_ref().map_or(&cache.original, |(p, _)| p);
        let bounds = Aabb::enclosing(positions.iter().map(|p| Vec3::from_slice(p))).unwrap_or_default();
        let moved = *positions != cache.original;
        let shown = drawn.is_some_and(|d| {
            matches!(d.attribute(Mesh::ATTRIBUTE_POSITION), Some(VertexAttributeValues::Float32x3(p)) if p == positions)
                && match &dented {
                    Some((_, n)) => matches!(d.attribute(Mesh::ATTRIBUTE_NORMAL), Some(VertexAttributeValues::Float32x3(m)) if m == n),
                    None => d.attribute(Mesh::ATTRIBUTE_NORMAL) == source.attribute(Mesh::ATTRIBUTE_NORMAL),
                }
                && d.indices() == source.indices()
        });
        let change = (!shown).then(|| match dented {
            Some((p, n)) if drawn.is_some_and(|d| holds_rest(d, source, &cache.original, moved)) => Change::Vertices(p, n),
            Some((p, n)) => Change::Mesh(Change::Vertices(p, n).into_mesh(source, moved)),
            None => Change::Mesh(source.clone()),
        });
        Ok(Edit { change, bounds, moved })
    }
}

/// A part's projection as the change to its drawn mesh ([`Dents::edit`]):
/// `change` is none when the drawn mesh already shows it; `bounds` and
/// `moved` are those of the projection either way.
pub struct Edit {
    pub change: Option<Change>,
    pub bounds: Aabb,
    /// Whether its positions differ from the source's.
    pub moved: bool,
}

/// What a projection writes over its part's drawn mesh.
pub enum Change {
    /// The new positions and normals; the rest of the drawn mesh already
    /// is the projection's ([`holds_rest`]).
    Vertices(Vec<[f32; 3]>, Vec<[f32; 3]>),
    /// The whole projected mesh.
    Mesh(Mesh),
}

impl Change {
    /// The whole projected mesh: for `Vertices`, `source` with these
    /// positions and normals, its dented basis cleared when `moved`.
    pub fn into_mesh(self, source: &Mesh, moved: bool) -> Mesh {
        match self {
            Change::Mesh(mesh) => mesh,
            Change::Vertices(p, n) => {
                let mut mesh = source.clone();
                mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, p);
                mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, n);
                if moved {
                    crate::car_reflection_overlay::paint_normal::clear_dented_basis(&mut mesh);
                }
                mesh
            }
        }
    }
}

/// Whether `drawn` differs from a projection of `source` that is `moved`
/// (from the `original` positions) only in its positions and normals: the
/// same attributes, vertex count and indices, and moved exactly when it is,
/// so the basis [`clear_dented_basis`] clears is cleared in both or neither
/// (the rest of a part's drawn mesh is its source's, as [`same_shape`] holds).
///
/// [`clear_dented_basis`]: crate::car_reflection_overlay::paint_normal::clear_dented_basis
fn holds_rest(drawn: &Mesh, source: &Mesh, original: &[[f32; 3]], moved: bool) -> bool {
    let layout = |m: &Mesh| m.attributes().map(|(a, v)| (a.id, a.format, v.len())).collect::<Vec<_>>();
    matches!(drawn.attribute(Mesh::ATTRIBUTE_POSITION), Some(VertexAttributeValues::Float32x3(p)) if (p.as_slice() != original) == moved)
        && layout(drawn) == layout(source)
        && drawn.indices() == source.indices()
}

/// Triangles calculated side by side.
const LANES: usize = 8;

/// `acos` as `Vec3::angle_between` takes it (glam's `acos_approx`), without
/// branches.
#[allow(clippy::approx_constant, clippy::excessive_precision)]
#[inline(always)]
fn acos(v: f32) -> f32 {
    let x = v.abs();
    let rest = 1.0 - x;
    let root = (if rest < 0.0 { 0.0 } else { rest }).sqrt();
    let near = ((((((-0.001_262_491_1 * x + 0.006_670_09) * x - 0.017_088_126) * x + 0.030_891_88) * x - 0.050_174_303) * x
        + 0.088_978_99)
        * x
        - 0.214_598_8)
        * x
        + 1.570_796_3;
    let near = near * root;
    if v >= 0.0 { near } else { std::f32::consts::PI - near }
}

/// `v` as `normalize_or_zero` gives it, without branches.
#[inline(always)]
fn unit(v: [f32; 3]) -> [f32; 3] {
    let scale = 1.0 / ((v[0] * v[0] + v[1] * v[1]) + v[2] * v[2]).sqrt();
    let usable = (scale > 0.0) & (scale < f32::INFINITY);
    [
        if usable { v[0] * scale } else { 0.0 },
        if usable { v[1] * scale } else { 0.0 },
        if usable { v[2] * scale } else { 0.0 },
    ]
}

/// The normals of `compute_smooth_normals` for `positions` and `triangles`
/// (indices within `positions`), with the same bits: each triangle's normal
/// weighted by its corner angles, [`LANES`] triangles at a time, summed in
/// triangle order. An edge has the same squared length from either end, so
/// three lengths serve the three corners.
fn smooth_normals(positions: &[[f32; 3]], triangles: &[[u32; 3]]) -> Vec<[f32; 3]> {
    let mut sums = vec![[0f32; 3]; positions.len()];
    for group in triangles.chunks(LANES) {
        // Corner, axis, lane.
        let mut p = [[[0f32; LANES]; 3]; 3];
        for (lane, triangle) in group.iter().enumerate() {
            for (corner, &i) in p.iter_mut().zip(triangle) {
                let [x, y, z] = positions[i as usize];
                corner[0][lane] = x;
                corner[1][lane] = y;
                corner[2][lane] = z;
            }
        }
        let [a, b, c] = &p;
        let mut normal = [[0f32; LANES]; 3];
        let mut angles = [[0f32; LANES]; 3];
        for i in 0..LANES {
            let ab = [b[0][i] - a[0][i], b[1][i] - a[1][i], b[2][i] - a[2][i]];
            let ac = [c[0][i] - a[0][i], c[1][i] - a[1][i], c[2][i] - a[2][i]];
            let bc = [c[0][i] - b[0][i], c[1][i] - b[1][i], c[2][i] - b[2][i]];
            let dot = |u: [f32; 3], w: [f32; 3]| (u[0] * w[0] + u[1] * w[1]) + u[2] * w[2];
            let (ab2, ac2, bc2) = (dot(ab, ab), dot(ac, ac), dot(bc, bc));
            let angle = |dot: f32, squares: f32| {
                let angle = acos(dot / squares.sqrt());
                if squares > f32::EPSILON { angle } else { 0.0 }
            };
            angles[0][i] = angle(dot(ab, ac), ab2 * ac2);
            // From b, the way to a is the way back.
            angles[1][i] = angle(-dot(ab, bc), ab2 * bc2);
            angles[2][i] = angle(dot(ac, bc), ac2 * bc2);
            let n = unit([ab[1] * ac[2] - ac[1] * ab[2], ab[2] * ac[0] - ac[2] * ab[0], ab[0] * ac[1] - ac[0] * ab[1]]);
            for (axis, n) in normal.iter_mut().zip(n) {
                axis[i] = n;
            }
        }
        for (lane, triangle) in group.iter().enumerate() {
            let n = [normal[0][lane], normal[1][lane], normal[2][lane]];
            for (angle, &i) in angles.iter().zip(triangle) {
                let sum = &mut sums[i as usize];
                *sum = std::array::from_fn(|axis| sum[axis] + n[axis] * angle[lane]);
            }
        }
    }
    for sum in &mut sums {
        *sum = unit(*sum);
    }
    sums
}

struct Cache {
    original: Vec<[f32; 3]>,
    queries: Vec<[f32; 4]>,
    inverse: Mat4,
    triangles: Vec<[u32; 3]>,
    /// Where the queries sample the last layout seen; none when it refuses
    /// one (each field is then sampled whole and refuses it too).
    probes: Option<Probes>,
}

impl Cache {
    /// The part's fixed data; `project`'s error for an invalid bind or
    /// source; none for a mesh not projected this way (not an indexed
    /// triangle list, or bounds precomputed).
    fn new(source: &Mesh, raw_bind: Mat4) -> Result<Option<Self>, &'static str> {
        if !raw_bind.is_finite() || raw_bind.determinant().abs() < 1e-8 {
            return Err("invalid body damage bind transform");
        }
        let inverse = raw_bind.inverse();
        if !inverse.is_finite() {
            return Err("invalid body damage inverse transform");
        }
        let Some(VertexAttributeValues::Float32x3(original)) =
            source.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            return Err("missing body damage source positions");
        };
        if original.is_empty()
            || original.len() > 1_000_000
            || original.iter().flatten().any(|v| !v.is_finite())
        {
            return Err("invalid body damage source positions");
        }
        if source.primitive_topology() != PrimitiveTopology::TriangleList || source.final_aabb.is_some() {
            return Ok(None);
        }
        // `compute_smooth_normals` takes whole triples, in index order.
        let triangles: Vec<[u32; 3]> = match source.indices() {
            Some(Indices::U16(i)) => i.as_chunks::<3>().0.iter().map(|t| t.map(u32::from)).collect(),
            Some(Indices::U32(i)) => i.as_chunks::<3>().0.to_vec(),
            None => return Ok(None),
        };
        if triangles.iter().flatten().any(|&i| i as usize >= original.len()) {
            return Ok(None);
        }
        let queries = original
            .iter()
            .map(|p| {
                let p = raw_bind.transform_point3(Vec3::from_array(*p));
                [p.x, p.y, p.z, 1.]
            })
            .collect();
        Ok(Some(Self { original: original.clone(), queries, inverse, triangles, probes: None }))
    }

    /// `project`'s positions and normals of `field`; none when every
    /// displacement is zero (`project` then returns the source).
    #[allow(clippy::type_complexity)]
    fn dent(&mut self, field: &Field) -> Result<Option<(Vec<[f32; 3]>, Vec<[f32; 3]>)>, &'static str> {
        if !self.probes.as_ref().is_some_and(|p| field.fits(p)) {
            self.probes = field.probes(&self.queries).ok();
        }
        let deltas = match &self.probes {
            Some(probes) => field.displacements_at(probes),
            None => field.displacements(&self.queries),
        }
        .map_err(|e| e.0)?;
        if deltas.iter().all(|d| *d == [0.; 3]) {
            return Ok(None);
        }
        let mut inside = true;
        let positions: Vec<[f32; 3]> = self
            .original
            .iter()
            .zip(deltas)
            .map(|(p, d)| {
                let p = (Vec3::from_array(*p) + self.inverse.transform_vector3(Vec3::from_array(d))).to_array();
                // False for a nonfinite value too.
                inside &= p.iter().fold(true, |ok, v| ok & (v.abs() <= 1e6));
                p
            })
            .collect();
        if !inside {
            return Err("body damage positions exceed bounds");
        }
        let normals = smooth_normals(&positions, &self.triangles);
        if normals.iter().flatten().any(|v| !v.is_finite()) {
            return Err("nonfinite body damage normals");
        }
        Ok(Some((positions, normals)))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use bevy::{asset::RenderAssetUsages, camera::primitives::MeshAabb};
    use grid_world::vehicle_publication::VEHICLE_WORDS;

    const DIMS: [usize; 3] = [4, 3, 3];

    /// A field over a 4 x 3 x 3 lattice of spacing 0.5 from (-1, -1, -1):
    /// rest nodes on the grid, current ones moved by `moved`.
    pub(crate) fn field(moved: &[[f32; 3]], active: bool) -> Field {
        let mut owner = vec![0u32; VEHICLE_WORDS];
        for (i, d) in DIMS.into_iter().enumerate() {
            owner[0xc714 / 4 + i] = d as u32;
        }
        owner[0xc720 / 4] = 0.5f32.to_bits();
        owner[0xc7ac / 4] = u32::from(active) << 8;
        for a in 0..3 {
            owner[0xc730 / 4 + a] = (-1f32).to_bits();
        }
        for (i, m) in moved.iter().enumerate() {
            let at = [i % 4, i / 4 % 3, i / 12].map(|c| c as f32 * 0.5 - 1.);
            for a in 0..3 {
                owner[(0x4880 + i * 80) / 4 + a] = (at[a] + m[a]).to_bits();
                owner[(0x4890 + i * 80) / 4 + a] = at[a].to_bits();
            }
            owner[(0x4880 + i * 80) / 4 + 3] = 1f32.to_bits();
            owner[(0x4890 + i * 80) / 4 + 3] = 1f32.to_bits();
        }
        Field::read(&owner).unwrap()
    }

    /// A bent sheet through the lattice and past its edge, with a repeated
    /// corner and a triangle whose corners coincide.
    fn sheet() -> Mesh {
        let n = 14;
        let positions: Vec<[f32; 3]> = (0..n * n)
            .map(|k| {
                let (x, z) = ((k % n) as f32 / (n - 1) as f32, (k / n) as f32 / (n - 1) as f32);
                [x * 2.2 - 1.1, (x * 3.).sin() * 0.3 + z * 0.2, z * 1.2 - 1.05]
            })
            .collect();
        let mut indices = Vec::new();
        for z in 0..n - 1 {
            for x in 0..n - 1 {
                let k = (z * n + x) as u16;
                let n = n as u16;
                indices.extend([k, k + n, k + 1, k + 1, k + n, k + n + 1]);
            }
        }
        indices.extend([5, 5, 6, 7, 7, 7]);
        let normals = vec![[0., 1., 0.]; positions.len()];
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
            .with_inserted_indices(Indices::U16(indices))
    }

    fn bits(mesh: &Mesh, attribute: bevy::mesh::MeshVertexAttribute) -> Vec<[u32; 3]> {
        let Some(VertexAttributeValues::Float32x3(v)) = mesh.attribute(attribute) else { panic!() };
        v.iter().map(|p| p.map(f32::to_bits)).collect()
    }

    #[test]
    fn saved_frames_follow_dents_and_reset_in_the_same_vertex_layout() {
        use crate::car_reflection_overlay::{lamp_linear_trial::{SAVED_NORMAL, discard_unused_pod_basis}, paint_normal::AXES};
        use crate::mesh_stream::{VertexLayout, pack_vertices};
        use crate::track_surface::{SOURCE_BINORMAL, SOURCE_TANGENT};

        let packed = |mesh: &Mesh| {
            let mut bytes = Vec::new();
            pack_vertices(mesh, 0..mesh.count_vertices(), &mut bytes);
            bytes
        };
        let mut source = sheet();
        let count = source.count_vertices();
        source.insert_attribute(SAVED_NORMAL, vec![[0., 1., 0.]; count]);
        source.insert_attribute(SOURCE_TANGENT, vec![[1., 0., 0.]; count]);
        source.insert_attribute(SOURCE_BINORMAL, vec![[0., 0., 1.]; count]);
        let mut unused = source.clone();
        discard_unused_pod_basis(&mut unused, None, false);
        assert_eq!(packed(&unused), packed(&sheet()));

        let dent = field(&[[0.01, -0.01, 0.02]; 36], true);
        let rest = field(&[[0.; 3]; 36], false);
        for axis in AXES {
            let mut source = source.clone();
            source.insert_attribute(axis, vec![[0., 1., 0., 1.]; count]);
            let mut paint_only = source.clone();
            discard_unused_pod_basis(&mut paint_only, None, false);
            assert!(!paint_only.contains_attribute(SAVED_NORMAL));
            for shared in [SOURCE_TANGENT, SOURCE_BINORMAL, axis] {
                assert_eq!(paint_only.attribute(shared), source.attribute(shared));
            }

            let dents = Dents::default();
            let whole = project(&source, Mat4::IDENTITY, &dent).unwrap();
            let changed = dents.project(&source, Mat4::IDENTITY, &dent, Some(&source)).unwrap();
            assert!(changed.moved);
            let current = changed.mesh.unwrap();
            assert_eq!(VertexLayout::of(&current), VertexLayout::of(&source));
            assert_eq!(packed(&current), packed(&whole));
            for attr in [SAVED_NORMAL, SOURCE_TANGENT, SOURCE_BINORMAL, axis] {
                assert!(current.attribute(attr).unwrap().get_bytes().iter().all(|&b| b == 0));
            }
            let reset = dents.project(&source, Mat4::IDENTITY, &rest, Some(&current)).unwrap();
            assert_eq!(packed(&reset.mesh.unwrap()), packed(&source));
        }
    }

    #[test]
    fn dents_have_the_bits_of_a_whole_projection() {
        let source = sheet();
        let bind = Mat4::from_rotation_translation(Quat::from_rotation_y(0.4), Vec3::new(0.05, -0.1, 0.02));
        let (dents, shown) = (Dents::default(), Dents::default());
        let mut moved = vec![[0f32; 3]; 36];
        let mut seed = 12345u32;
        let mut next = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            seed >> 8
        };
        let mut counts = [0; 3];
        for step in 0..60 {
            let mut active = true;
            match step {
                0 => {}
                20 | 40 => moved.fill([0.; 3]),
                25 => active = false,
                _ => {
                    for _ in 0..1 + next() % 3 {
                        let node = next() as usize % 36;
                        let axis = next() as usize % 3;
                        moved[node][axis] += (next() % 200) as f32 * 1e-3 - 0.1;
                        if next() % 7 == 0 {
                            moved[node] = [0.; 3];
                        }
                    }
                }
            }
            let field = field(&moved, active);
            let whole = project(&source, bind, &field).unwrap();
            let step_result = dents.project(&source, bind, &field, None).unwrap();
            let mesh = step_result.mesh.unwrap();
            assert_eq!(bits(&mesh, Mesh::ATTRIBUTE_POSITION), bits(&whole, Mesh::ATTRIBUTE_POSITION), "step {step}");
            assert_eq!(bits(&mesh, Mesh::ATTRIBUTE_NORMAL), bits(&whole, Mesh::ATTRIBUTE_NORMAL), "step {step}");
            assert_eq!(mesh.indices(), whole.indices());
            let bounds = whole.compute_aabb().unwrap();
            assert_eq!(step_result.bounds, bounds);
            assert_eq!(step_result.moved, whole.attribute(Mesh::ATTRIBUTE_POSITION) != source.attribute(Mesh::ATTRIBUTE_POSITION));
            // A part whose mesh shows the projection is not written.
            assert!(shown.project(&source, bind, &field, Some(&whole)).unwrap().mesh.is_none());
            counts[usize::from(step_result.moved)] += 1;
        }
        // Pristine and dented fields both came up.
        assert!(counts[0] >= 3 && counts[1] >= 40, "{counts:?}");
        // A refused field leaves the next one whole, and still exact.
        let saved = moved[17];
        moved[17][1] = 1e10;
        assert!(project(&source, bind, &field(&moved, true)).is_err());
        assert!(dents.project(&source, bind, &field(&moved, true), None).is_err());
        moved[17] = saved;
        let whole = project(&source, bind, &field(&moved, true)).unwrap();
        let mesh = dents.project(&source, bind, &field(&moved, true), None).unwrap().mesh.unwrap();
        assert_eq!(bits(&mesh, Mesh::ATTRIBUTE_POSITION), bits(&whole, Mesh::ATTRIBUTE_POSITION));
        assert_eq!(bits(&mesh, Mesh::ATTRIBUTE_NORMAL), bits(&whole, Mesh::ATTRIBUTE_NORMAL));
    }
    #[test]
    fn normals_side_by_side_have_the_bits_of_smooth_normals() {
        let mut seed = 77u32;
        let mut next = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            seed >> 8
        };
        // Triangle counts around the lanes; random, flat, tiny, huge and
        // doubled corners.
        for round in 0..400usize {
            let points = 3 + next() as usize % 40;
            let scale = [1., 1e-3, 1e-12, 1e5, 0.][round % 5];
            let positions: Vec<[f32; 3]> = (0..points)
                .map(|_| {
                    let mut axis = || (next() % 2001) as f32 * 1e-3 * scale - scale;
                    let p = [axis(), axis(), axis()];
                    if round % 3 == 0 { [p[0], (p[1] * 2.).round() * 0.5, 0.] } else { p }
                })
                .collect();
            let triangles: Vec<[u32; 3]> =
                (0..next() % 40).map(|_| std::array::from_fn(|_| next() % points as u32)).collect();
            let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
                .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions.clone())
                .with_inserted_indices(Indices::U32(triangles.as_flattened().to_vec()));
            mesh.compute_smooth_normals();
            let ours: Vec<_> = smooth_normals(&positions, &triangles).iter().map(|n| n.map(f32::to_bits)).collect();
            assert_eq!(ours, bits(&mesh, Mesh::ATTRIBUTE_NORMAL), "round {round}");
        }
    }

    #[test]
    fn edits_in_place_give_the_whole_projection() {
        use crate::car_reflection_overlay::{lamp_linear_trial::SAVED_NORMAL, paint_normal::AXES};
        use crate::mesh_stream::pack_vertices;
        use crate::track_surface::{SOURCE_BINORMAL, SOURCE_TANGENT};

        let packed = |mesh: &Mesh| {
            let mut bytes = Vec::new();
            pack_vertices(mesh, 0..mesh.count_vertices(), &mut bytes);
            bytes
        };
        let mut source = sheet();
        let count = source.count_vertices();
        source.insert_attribute(SAVED_NORMAL, vec![[0., 1., 0.]; count]);
        source.insert_attribute(SOURCE_TANGENT, vec![[1., 0., 0.]; count]);
        source.insert_attribute(SOURCE_BINORMAL, vec![[0., 0., 1.]; count]);
        source.insert_attribute(AXES[0], vec![[0., 1., 0., 1.]; count]);
        let (dents, whole) = (Dents::default(), Dents::default());
        let mut drawn = source.clone();
        let mut vertices = 0;
        // Pristine, dented, dented more, reset, dented twice, unchanged.
        for (step, scale) in [0., 1., 2., 0., 1.5, 2.5, 2.5].into_iter().enumerate() {
            let field = field(&[[0.01 * scale, -0.01 * scale, 0.02 * scale]; 36], scale != 0.);
            let expected = whole.project(&source, Mat4::IDENTITY, &field, Some(&drawn)).unwrap();
            let edit = dents.edit(&source, Mat4::IDENTITY, &field, Some(&drawn)).unwrap();
            assert_eq!((edit.bounds, edit.moved), (expected.bounds, expected.moved), "step {step}");
            match edit.change {
                None => assert!(expected.mesh.is_none(), "step {step}"),
                Some(Change::Vertices(p, n)) => {
                    vertices += 1;
                    drawn.insert_attribute(Mesh::ATTRIBUTE_POSITION, p);
                    drawn.insert_attribute(Mesh::ATTRIBUTE_NORMAL, n);
                    assert_eq!(packed(&drawn), packed(&expected.mesh.unwrap()), "step {step}");
                }
                Some(change @ Change::Mesh(_)) => {
                    drawn = change.into_mesh(&source, edit.moved);
                    assert_eq!(packed(&drawn), packed(&expected.mesh.unwrap()), "step {step}");
                }
            }
        }
        // Dented to dented, twice; the last step shows its projection already.
        assert_eq!(vertices, 2);
    }
}
