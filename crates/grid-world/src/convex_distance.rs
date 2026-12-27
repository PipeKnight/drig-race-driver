//! Triangle/owned-mesh distance and selected outer penetration queries.
//! Contact manifold construction and world integration are separate.
use crate::{Error, collision_mesh::Mesh, physical_pose::Matrix};

type V = [f32; 4];
const EPS: f32 = f32::from_bits(0x3586_37bd);
const CONVERGENCE: f32 = f32::from_bits(0x3586_37be);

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

/// Barycentric closest-feature result, including the original active flags.
pub(crate) struct Feature {
    pub(crate) point: V,
    pub(crate) weights: V,
    pub(crate) active: [bool; 4],
}
pub(crate) fn triangle_feature(a: V, b: V, c: V, ab: V, ac: V) -> Feature {
    let feature = |mut point: V, weights, active| {
        point[3] = 1.;
        Feature {
            point,
            weights,
            active,
        }
    };
    let d1 = -dot(ab, a);
    let d2 = -dot(ac, a);
    if d1 <= 0. && d2 <= 0. {
        return feature(a, [1., 0., 0., 0.], [true, false, false, false]);
    }
    let d3 = -dot(ab, b);
    let d4 = -dot(ac, b);
    if 0. <= d3 && d4 <= d3 {
        return feature(b, [0., 1., 0., 0.], [false, true, false, false]);
    }
    let vc = d4 * d1 - d2 * d3;
    if vc <= 0. && 0. <= d1 && d3 <= 0. && EPS < d1 - d3 {
        let v = d1 / (d1 - d3);
        return feature(
            std::array::from_fn(|j| v * ab[j] + a[j]),
            [1. - v, v, 0., 0.],
            [true, true, false, false],
        );
    }
    let d5 = -dot(ab, c);
    let d6 = -dot(ac, c);
    if 0. <= d6 && d5 <= d6 {
        return feature(c, [0., 0., 1., 0.], [false, false, true, false]);
    }
    let vb = d2 * d5 - d6 * d1;
    if vb <= 0. && 0. <= d2 && d6 <= 0. && EPS < d2 - d6 {
        let w = d2 / (d2 - d6);
        return feature(
            std::array::from_fn(|j| w * ac[j] + a[j]),
            [1. - w, 0., w, 0.],
            [true, false, true, false],
        );
    }
    let va = d6 * d3 - d4 * d5;
    let d43 = d4 - d3;
    let d56 = d5 - d6;
    if va <= 0. && 0. <= d43 && 0. <= d56 && EPS < d56 + d43 {
        let w = d43 / (d56 + d43);
        return feature(
            std::array::from_fn(|j| w * (c[j] - b[j]) + b[j]),
            [0., 1. - w, w, 0.],
            [false, true, true, false],
        );
    }
    let sum = (va + vb) + vc;
    if EPS < sum.abs() {
        let inverse = 1. / sum;
        let w = inverse * vc;
        let v = inverse * vb;
        return feature(
            std::array::from_fn(|j| (v * ab[j] + a[j]) + w * ac[j]),
            [(1. - v) - w, v, w, 0.],
            [true, true, true, false],
        );
    }
    // Deliberate original degenerate fallback; not an exact one-third substitute.
    let third = f32::from_bits(0x3eaa_7efa);
    feature(
        std::array::from_fn(|j| (third * ab[j] + a[j]) + third * ac[j]),
        [f32::from_bits(0x3eab_020c), third, third, 0.],
        [true, true, true, false],
    )
}

/// None means origin inside; Err means the original degenerate-plane guard.
pub(crate) fn tetrahedron_feature(p: [V; 4]) -> Result<Option<Feature>, ()> {
    let ab = sub(p[1], p[0]);
    let ac = sub(p[2], p[0]);
    let ad = sub(p[3], p[0]);
    let bc = sub(p[2], p[1]);
    let bd = sub(p[3], p[1]);
    let edges = [
        (p[0], ab, ac, ad),
        (p[0], ac, ad, ab),
        (p[0], ad, ab, ac),
        (p[1], bd, bc, ab.map(|v| -v)),
    ];
    let mut outside = [false; 4];
    for (i, (origin, u, v, opposite)) in edges.into_iter().enumerate() {
        let normal = cross(u, v);
        let denominator = dot(opposite, normal);
        if denominator * denominator < f32::from_bits(0x322b_cc77) {
            return Err(());
        }
        outside[i] = -dot(origin, normal) * denominator < 0.;
    }
    let faces = [[0, 1, 2], [0, 2, 3], [0, 3, 1], [1, 3, 2]];
    let mut best: Option<Feature> = None;
    let mut distance = f32::MAX;
    for (enabled, ids) in outside.into_iter().zip(faces) {
        if !enabled {
            continue;
        }
        let [a, b, c] = ids.map(|i| p[i]);
        let f = triangle_feature(a, b, c, sub(b, a), sub(c, a));
        let squared = dot(f.point, f.point);
        if squared < distance {
            let mut weights = [0.; 4];
            let mut active = [false; 4];
            for j in 0..3 {
                weights[ids[j]] = f.weights[j];
                active[ids[j]] = f.active[j];
            }
            best = Some(Feature {
                point: f.point,
                weights,
                active,
            });
            distance = squared;
        }
    }
    Ok(best)
}

#[derive(Clone)]
struct Simplex {
    bytes: [u8; 0x120],
}
impl Simplex {
    fn new() -> Self {
        let mut s = Self { bytes: [0; 0x120] };
        s.vector(0xc0, [1., 0., 0., 0.]);
        s.reset();
        s
    }
    fn reset(&mut self) {
        self.bytes[0x60..0xb0].fill(0);
        self.bytes[0] = 0;
        self.bytes[0x11c] = 0;
        self.bytes[0x11d] = 0;
        self.bytes[0x11e] = 1;
        self.vector(0xf0, [f32::MAX, f32::MAX, f32::MAX, 1.]);
        self.put(0x100, 0);
        self.put(0x118, u32::MAX);
    }
    fn word(&self, o: usize) -> u32 {
        u32::from_le_bytes(self.bytes[o..o + 4].try_into().unwrap())
    }
    fn put(&mut self, o: usize, v: u32) {
        self.bytes[o..o + 4].copy_from_slice(&v.to_le_bytes());
    }
    fn value(&self, o: usize) -> f32 {
        f32::from_bits(self.word(o))
    }
    fn read(&self, o: usize) -> V {
        std::array::from_fn(|j| self.value(o + j * 4))
    }
    fn vector(&mut self, o: usize, v: V) {
        for (j, x) in v.into_iter().enumerate() {
            self.put(o + j * 4, x.to_bits());
        }
    }
    fn count(&self) -> usize {
        self.bytes[0] as usize
    }
    fn duplicate(&self, p: V) -> bool {
        let near = |q: V| {
            let d = sub(p, q).map(f32::abs);
            ((d[1] + d[0]) + d[2]) + d[3] < EPS
        };
        (0..self.count()).any(|i| near(self.read(0x10 + i * 16))) || near(self.read(0xf0))
    }
    fn add(&mut self, p: V, a: V) {
        let n = self.count();
        self.vector(0xf0, p);
        self.bytes[0x11e] = 1;
        self.vector(0x10 + n * 16, p);
        self.vector(0x60 + n * 16, a);
        let sq = dot(p, p);
        self.put(0x104 + n * 4, sq.to_bits());
        if self.value(0x100) <= sq {
            self.put(0x100, sq.to_bits());
            self.put(0x118, n as u32);
        }
        self.bytes[0] += 1;
    }
    fn remove(&mut self, i: usize) {
        self.bytes[0] -= 1;
        let n = self.count();
        self.vector(0x10 + i * 16, self.read(0x10 + n * 16));
        self.vector(0x60 + i * 16, self.read(0x60 + n * 16));
        self.put(0x104 + i * 4, self.word(0x104 + n * 4));
        if i as u32 == self.word(0x118) {
            self.bytes[0x11c] = 1;
        }
        if n as u32 == self.word(0x118) {
            self.put(0x118, i as u32);
        }
    }
    fn feature(&mut self, f: Feature) -> bool {
        let n = self.count();
        let supports: [V; 4] = std::array::from_fn(|i| self.read(0x60 + i * 16));
        let a = std::array::from_fn(|j| {
            let v = (f.weights[0] * supports[0][j] + f.weights[1] * supports[1][j])
                + f.weights[2] * supports[2][j];
            if n == 4 {
                v + f.weights[3] * supports[3][j]
            } else {
                v
            }
        });
        self.vector(0xb0, a);
        let mut p = f.point;
        p[3] = 0.;
        self.vector(0xc0, p);
        for i in (0..4).rev() {
            if self.count() > i && !f.active[i] {
                self.remove(i);
            }
        }
        f.weights.iter().all(|&v| 0. <= v)
    }
    fn reduce(&mut self) -> bool {
        if self.bytes[0x11e] == 0 {
            return self.bytes[0x11d] != 0;
        }
        self.bytes[0x11e] = 0;
        self.vector(0xe0, self.read(0xc0));
        self.vector(0xd0, self.read(0xb0));
        let valid = match self.count() {
            1 => {
                self.vector(0xb0, self.read(0x60));
                self.vector(0xc0, self.read(0x10));
                true
            }
            2 => {
                let a = self.read(0x10);
                let b = self.read(0x20);
                let d = sub(a, b);
                let t = dot(d, a);
                if t <= 0. {
                    self.vector(0xb0, self.read(0x60));
                    self.vector(0xc0, a);
                    self.remove(1);
                } else {
                    let sq = dot(d, d);
                    if t < sq {
                        let t = t / sq;
                        let sa = self.read(0x60);
                        let sb = self.read(0x70);
                        self.vector(0xb0, std::array::from_fn(|j| (sb[j] - sa[j]) * t + sa[j]));
                        self.vector(0xc0, std::array::from_fn(|j| t * (b[j] - a[j]) + a[j]));
                    } else {
                        self.vector(0xb0, self.read(0x70));
                        self.vector(0xc0, b);
                        self.remove(0);
                    }
                }
                true
            }
            3 => {
                let a = self.read(0x10);
                let b = self.read(0x20);
                let c = self.read(0x30);
                self.feature(triangle_feature(a, b, c, sub(b, a), sub(c, a)))
            }
            4 => match tetrahedron_feature(std::array::from_fn(|i| self.read(0x10 + i * 16))) {
                Ok(Some(f)) => self.feature(f),
                Ok(None) => {
                    self.vector(0xc0, [0.; 4]);
                    true
                }
                Err(()) => false,
            },
            _ => false,
        };
        self.bytes[0x11d] = valid as u8;
        valid
    }
    fn closest(&mut self, direction: &mut V) -> bool {
        let valid = self.reduce();
        *direction = self.read(0xc0);
        if self.bytes[0x11c] != 0 {
            self.bytes[0x11c] = 0;
            self.put(0x100, 0);
            self.put(0x118, u32::MAX);
            for i in 0..self.count() {
                if self.value(0x100) <= self.value(0x104 + i * 4) {
                    self.put(0x100, self.word(0x104 + i * 4));
                    self.put(0x118, i as u32);
                }
            }
        }
        valid
    }
    fn restore(&mut self, direction: &mut V) {
        self.bytes[0x11e] = 0;
        self.vector(0xc0, self.read(0xe0));
        self.vector(0xb0, self.read(0xd0));
        *direction = self.read(0xc0);
    }
    fn witnesses(&mut self) -> [V; 2] {
        self.reduce();
        let mut a = self.read(0xb0);
        let mut b = sub(a, self.read(0xc0));
        a[3] = 1.;
        b[3] = 1.;
        [a, b]
    }
}

/// Complete support iteration result. The two flags retain original semantics
/// without treating a distance-loop termination as a finished contact manifold.
pub struct Output {
    pub direction: V,
    pub flags: [bool; 2],
    pub witnesses: Option<[V; 2]>,
    pub support_vertices: [usize; 7],
    pub simplex_bytes: [u8; 0x120],
}

/// The moving body B of a query: a one-level collision mesh (kind 7), or a
/// kind-5 cylinder (axis = local y, B47A70) or kind-3 sphere (B4B0A0) in its
/// body frame. A sphere's radius joins the body's margin.
#[derive(Clone, Copy)]
pub enum Hull<'a> {
    Mesh(&'a Mesh),
    Cylinder { radius: f32, half_height: f32 },
    Sphere { radius: f32 },
}

impl<'a> From<&'a Mesh> for Hull<'a> {
    fn from(mesh: &'a Mesh) -> Self {
        Hull::Mesh(mesh)
    }
}

/// B47A70's local support without the shell: `l` is the direction in the
/// cylinder frame.
pub(crate) fn cylinder_local(l: V, radius: f32, half_height: f32) -> V {
    let radial = (l[2] * l[2] + l[0] * l[0]).sqrt();
    let y = if 0. <= l[1] {
        half_height
    } else {
        -0. - half_height
    };
    if radial <= EPS {
        [0., y, 0., 1.]
    } else {
        let scale = radius / radial;
        [l[0] * scale, y, l[2] * scale, 1.]
    }
}

impl Hull<'_> {
    /// Support-cache bound: the mesh's points, one for a round body.
    pub fn point_count(&self) -> usize {
        match self {
            Hull::Mesh(mesh) => mesh.point_count(),
            _ => 1,
        }
    }
    /// The radius a sphere adds to the body margin.
    pub fn extra_margin(&self) -> f32 {
        match self {
            Hull::Sphere { radius } => *radius,
            _ => 0.,
        }
    }
    /// World bounds at `matrix` grown by `margin` (and a sphere's radius).
    pub fn world_bounds(&self, matrix: Matrix, margin: f32) -> Result<[[f32; 4]; 2], Error> {
        let extent = match *self {
            Hull::Mesh(mesh) => return mesh.world_bounds(matrix, margin),
            Hull::Cylinder {
                radius,
                half_height,
            } => [radius, half_height, radius],
            Hull::Sphere { .. } => [0.; 3],
        };
        if !margin.is_finite()
            || !(0. ..=1e6).contains(&margin)
            || matrix.iter().flatten().any(|x| !x.is_finite() || x.abs() > 1e5)
        {
            return Err(Error("invalid round body bounds controls"));
        }
        let margin = margin + self.extra_margin();
        let mut out = [[0., 0., 0., 1.]; 2];
        for j in 0..3 {
            let reach = (0..3).map(|k| matrix[k][j].abs() * extent[k]).sum::<f32>() + margin;
            out[0][j] = matrix[3][j] - reach;
            out[1][j] = matrix[3][j] + reach;
        }
        if out.iter().flatten().any(|v| !v.is_finite()) {
            return Err(Error("nonfinite round body bounds"));
        }
        Ok(out)
    }
}

pub(crate) fn mesh_support(
    mesh: Hull<'_>,
    matrix: Matrix,
    direction: V,
    cache: &mut [usize; 7],
) -> Result<V, Error> {
    let p = mesh_support_local(mesh, matrix, direction, cache)?;
    Ok(std::array::from_fn(|j| {
        (p[3] * matrix[3][j] + p[1] * matrix[1][j]) + (p[2] * matrix[2][j] + p[0] * matrix[0][j])
    }))
}

fn mesh_support_local(
    hull: Hull<'_>,
    matrix: Matrix,
    direction: V,
    cache: &mut [usize; 7],
) -> Result<V, Error> {
    let local = [
        dot(direction, matrix[0]),
        dot(direction, matrix[1]),
        dot(direction, matrix[2]),
        0.,
    ];
    let mesh = match hull {
        Hull::Mesh(mesh) => mesh,
        Hull::Cylinder {
            radius,
            half_height,
        } => return Ok(cylinder_local(local, radius, half_height)),
        Hull::Sphere { .. } => return Ok([0., 0., 0., 1.]),
    };
    let mut slot = 0;
    let mut score = dot(local, mesh.point(cache[0]).unwrap());
    for (i, &cached_vertex) in cache.iter().enumerate().take(6).skip(1) {
        let next = dot(local, mesh.point(cached_vertex).unwrap());
        if score < next {
            score = next;
            slot = i;
        }
    }
    // AUTHORED (F1726): the climb below stops at a local maximum of a mesh
    // that is not convex, and no shipped car hull is convex: from a bad start
    // it can stop metres short. The penetration depth then came out too
    // small, the pair still overlapped after the step that should part it,
    // and it had no contact. The farthest point of any face is the support of
    // the surface's convex hull. A point without a face never is: the contact
    // needs a face there (B45310), and the climb never reached one either.
    if !mesh.is_convex() {
        let vertex = mesh.surface_support(local);
        cache[6] = vertex;
        cache[slot] = vertex;
        return Ok(mesh.point(vertex).unwrap());
    }
    let mut vertex = cache[slot];
    // Mesh::build owns one hierarchy level; adjacency retains source corner order.
    for _ in 0..mesh.point_count() * mesh.point_count() {
        let p = mesh.point(vertex).unwrap();
        let bytes = mesh.bytes();
        let word = |o| u32::from_le_bytes(bytes[o..o + 4].try_into().unwrap()) as usize;
        let aux = word(0x60 + vertex * 32 + 0x10);
        let count = word(aux);
        let neighbors = word(aux + 4);
        let mut next = None;
        for i in 0..count {
            let other = (word(neighbors + i * 4) - 0x60) / 32;
            if dot(local, p) + EPS < dot(local, mesh.point(other).unwrap()) {
                next = Some(other);
                break;
            }
        }
        if let Some(other) = next {
            vertex = other;
            continue;
        }
        cache[6] = vertex;
        cache[slot] = vertex;
        return Ok(p);
    }
    Err(Error("mesh support did not converge"))
}

/// Source-owned triangle versus a one-level constructed collision mesh.
/// This does not run the outer feature test, penetration search or manifold.
pub fn calculate<'m>(
    mesh: impl Into<Hull<'m>>,
    matrix: Matrix,
    triangle: [V; 3],
    margin: f32,
    direction: V,
) -> Result<Output, Error> {
    Context::new().query(mesh.into(), matrix, triangle, margin, direction)
}

/// Owned per-mesh-pair distance state. Queries preserve the support cache and
/// the scratch fields that the original partial reset leaves intact.
#[derive(Clone)]
pub struct Context {
    simplex: Simplex,
    cache: [usize; 7],
    extra_directions: [V; 10],
}
impl Default for Context {
    fn default() -> Self {
        Self::new()
    }
}
impl Context {
    pub(crate) fn cached_support(&self) -> [usize; 7] {
        self.cache
    }

    pub(crate) fn feature_support(
        &mut self,
        mesh: Hull<'_>,
        matrix: Matrix,
        direction: V,
    ) -> Result<[usize; 7], Error> {
        if self.cache.iter().any(|&i| i >= mesh.point_count()) {
            return Err(Error("feature support cache belongs to another mesh"));
        }
        mesh_support_local(mesh, matrix, direction, &mut self.cache)?;
        Ok(self.cache)
    }

    pub fn new() -> Self {
        Self {
            simplex: Simplex::new(),
            cache: [0; 7],
            extra_directions: [[0.; 4]; 10],
        }
    }
    /// Use one context per mesh pair; reset it if the mesh/topology changes.
    /// Failure leaves its complete state intact.
    pub fn query<'m>(
        &mut self,
        mesh: impl Into<Hull<'m>>,
        matrix: Matrix,
        triangle: [V; 3],
        margin: f32,
        direction: V,
    ) -> Result<Output, Error> {
        let mesh = mesh.into();
        if self.cache.iter().any(|&v| v >= mesh.point_count()) {
            return Err(Error("distance cache index outside supplied mesh"));
        }
        let mut staged = self.clone();
        let output = run_query(
            mesh,
            matrix,
            Static::Points(&triangle),
            DistanceOptions {
                margin,
                witnesses: true,
            },
            direction,
            &mut staged.simplex,
            &mut staged.cache,
        )?;
        *self = staged;
        Ok(output)
    }
    pub fn reset(&mut self) {
        *self = Self::new();
    }
}

struct DistanceOptions {
    margin: f32,
    witnesses: bool,
}

/// B7ED10's samples after the search direction and its reverse.
#[derive(Clone, Copy)]
pub(crate) enum Extra {
    /// Kind-13 triangle A against the mesh: the mesh axes and the triangle normal.
    Triangle,
    /// Shape B's world axes (AE8AD0 with a box B).
    Axes([V; 3]),
}

/// Sampling data supplied privately from the owner's identified installation.
/// This diagnostic API does not embed original game tables in public source.
#[derive(Clone)]
pub struct ContactSettings {
    pub margin: f32,
    pub directions: [V; 44],
}

/// Complete selected triangle/one-level mesh outer query, with both witnesses
/// present only on success. Manifold assembly and world integration are separate.
pub struct ContactOutput {
    pub direction: V,
    pub witnesses: Option<[V; 2]>,
    pub support_vertices: [usize; 7],
    pub simplex_bytes: [u8; 0x120],
    pub extra_directions: [V; 10],
}

fn normalize_sample(v: V) -> Result<V, Error> {
    let square = dot(v, v);
    if !square.is_finite() || square <= 0. {
        return Err(Error("unsupported penetration sample normal"));
    }
    let seed = crate::spawn::reference_seed(square, false)?;
    let inverse = (1. - (seed * square) * seed) * (seed * 0.5) + seed;
    Ok(v.map(|x| inverse * x))
}

/// Whether every number is finite and at most 100 km.
fn within_range<const N: usize>(rows: &[[f32; N]]) -> bool {
    rows.iter().fold(true, |all, row| row.iter().fold(all, |all, v| all & (v.abs() <= 100000.)))
}

/// The projection of [`points_support`]'s point: of eight points (a box) all
/// at once.
enum Projection<'a> {
    Eight([[f32; 8]; 4]),
    Other(Static<'a>),
}

impl<'a> Projection<'a> {
    fn new(shape: Static<'a>) -> Self {
        match shape {
            Static::Points(points) if points.len() == 8 => {
                Self::Eight(std::array::from_fn(|j| std::array::from_fn(|i| points[i][j])))
            }
            other => Self::Other(other),
        }
    }
    fn greatest(&self, direction: V) -> f32 {
        match self {
            Self::Eight(p) => {
                let each: [f32; 8] = std::array::from_fn(|i| dot(direction, [p[0][i], p[1][i], p[2][i], p[3][i]]));
                each[1..].iter().fold(each[0], |best, &v| if best < v { v } else { best })
            }
            Self::Other(shape) => dot(direction, shape.support(direction)),
        }
    }
}

/// First point of greatest projection: for a triangle, the original's
/// vertex selection (lower index on ties); for a box, its corners.
fn points_support(points: &[V], direction: V) -> V {
    let mut best = 0;
    for i in 1..points.len() {
        if dot(direction, points[best]) < dot(direction, points[i]) {
            best = i;
        }
    }
    points[best]
}

/// Shape A of the distance query: a convex point set (a triangle, box
/// corners, a sphere centre) or a kind-5 cylinder with its B47A70 support.
#[derive(Clone, Copy)]
pub(crate) enum Static<'a> {
    Points(&'a [V]),
    Cylinder(&'a crate::round_contacts::CylinderShape),
}

impl Static<'_> {
    fn support(&self, direction: V) -> V {
        match self {
            Static::Points(points) => points_support(points, direction),
            Static::Cylinder(c) => c.support(direction),
        }
    }
    /// Points that bound the input checks: the set, or the cylinder centre.
    fn anchors(&self) -> &[V] {
        match self {
            Static::Points(points) => points,
            Static::Cylinder(c) => std::slice::from_ref(&c.matrix[3]),
        }
    }
}

#[allow(clippy::neg_multiply)] // Original triangle batch multiplies by -1.
fn batch_depth(
    mesh: Hull<'_>,
    matrix: Matrix,
    shape: Static<'_>,
    directions: &[V],
    cache: &mut [usize; 7],
) -> Result<(usize, f32), Error> {
    let mut minimum = f32::MAX;
    let mut selected = None;
    let shape = Projection::new(shape);
    for (i, &direction) in directions.iter().enumerate() {
        let opposite = direction.map(|v| -1. * v);
        let triangle_min = -0. - shape.greatest(opposite);
        let point = mesh_support_local(mesh, matrix, direction, cache)?;
        let local = [
            dot(direction, matrix[0]),
            dot(direction, matrix[1]),
            dot(direction, matrix[2]),
            0.,
        ];
        let depth = (dot(local, point) + dot(direction, matrix[3])) - triangle_min;
        if depth < minimum {
            minimum = depth;
            selected = Some(i);
        }
    }
    Ok((
        selected.ok_or(Error("no finite penetration sample"))?,
        minimum,
    ))
}

impl Context {
    /// Selected scope: untransformed source triangle, supplied mesh matrix,
    /// zero triangle margin and finite nondegenerate triangle winding.
    /// A failed/invalid operation leaves the context intact.
    pub fn contact<'m>(
        &mut self,
        mesh: impl Into<Hull<'m>>,
        matrix: Matrix,
        triangle: [V; 3],
        direction: V,
        settings: &ContactSettings,
    ) -> Result<ContactOutput, Error> {
        self.contact_triangle(mesh.into(), matrix, triangle, 0., direction, settings)
    }

    /// [`Self::contact`] with a triangle margin: AEA1F0 gives every
    /// candidate triangle its packed shape's +0x220 margin (B212D0).
    #[allow(clippy::assign_op_pattern)] // Preserve the original operand order.
    pub fn contact_triangle<'m>(
        &mut self,
        mesh: impl Into<Hull<'m>>,
        matrix: Matrix,
        triangle: [V; 3],
        margin: f32,
        direction: V,
        settings: &ContactSettings,
    ) -> Result<ContactOutput, Error> {
        let mesh = mesh.into();
        if self.cache.iter().any(|&v| v >= mesh.point_count())
            || !margin.is_finite()
            || !(0. ..=1e6).contains(&margin)
            || matrix
                .iter()
                .flatten()
                .chain(triangle.iter().flatten())
                .chain(direction.iter())
                .any(|v| !v.is_finite() || v.abs() > 100000.)
            || triangle.iter().any(|v| v[3] != 1.)
            || direction[3] != 0.
            || !settings.margin.is_finite()
            || !(0. ..=1e6).contains(&settings.margin)
            || settings.directions.iter().any(|d| {
                d[3] != 0.
                    || d.iter().any(|v| !v.is_finite() || v.abs() > 2.)
                    || !(0.99..=1.01).contains(&dot(*d, *d))
            })
        {
            return Err(Error("invalid triangle mesh contact input"));
        }
        self.contact_points(
            mesh,
            matrix,
            &triangle,
            margin,
            Extra::Triangle,
            direction,
            settings,
        )
    }

    /// B7F740/B7F520 for a convex point set `points` (shape A, margin
    /// `margin`) against the mesh (shape B, `settings.margin`). `extra` gives
    /// B7ED10's extra penetration samples after the search direction.
    #[allow(clippy::assign_op_pattern, clippy::too_many_arguments)]
    pub(crate) fn contact_points(
        &mut self,
        mesh: Hull<'_>,
        matrix: Matrix,
        points: &[V],
        margin: f32,
        extra: Extra,
        direction: V,
        settings: &ContactSettings,
    ) -> Result<ContactOutput, Error> {
        self.contact_static(
            mesh,
            matrix,
            Static::Points(points),
            margin,
            extra,
            direction,
            settings,
        )
    }

    /// [`Self::contact_points`] for any static shape A.
    #[allow(clippy::assign_op_pattern, clippy::too_many_arguments)]
    pub(crate) fn contact_static(
        &mut self,
        mesh: Hull<'_>,
        matrix: Matrix,
        shape: Static<'_>,
        margin: f32,
        extra: Extra,
        direction: V,
        settings: &ContactSettings,
    ) -> Result<ContactOutput, Error> {
        // B4B0A0: a sphere body is its centre with radius plus shell.
        let grown;
        let settings = if let Hull::Sphere { radius } = mesh {
            grown = ContactSettings {
                margin: settings.margin + radius,
                directions: settings.directions,
            };
            &grown
        } else {
            settings
        };
        let triangle = shape;
        let mut staged = self.clone();
        let mut direction = direction;
        if dot(direction, direction) < EPS {
            direction = [1., 0., 0., 0.];
        }
        let normal = normalize_sample(direction)?;
        let (_, depth) = batch_depth(mesh, matrix, triangle, &[normal], &mut staged.cache)?;
        let mut witnesses = None;
        if -0.01 <= (margin + settings.margin) + depth {
            let previous = direction;
            let result = run_query(
                mesh,
                matrix,
                triangle,
                DistanceOptions {
                    margin: margin + settings.margin,
                    witnesses: false,
                },
                direction,
                &mut staged.simplex,
                &mut staged.cache,
            )?;
            direction = result.direction;
            // The triangle path (AEA1F0) keeps the original's result.
            let separated = result.flags[0]
                && (matches!(extra, Extra::Triangle)
                    || separates(mesh, matrix, triangle, direction, staged.cache)?);
            if separated {
                let [mut a, mut b] = staged.simplex.witnesses();
                let inverse = 1. / dot(direction, direction).sqrt();
                let am = inverse * margin;
                let bm = inverse * settings.margin;
                for j in 0..4 {
                    a[j] -= am * direction[j];
                    b[j] = bm * direction[j] + b[j];
                }
                witnesses = Some([a, b]);
            } else if result.flags[1] {
                direction = previous;
                witnesses = staged.penetration(
                    mesh,
                    matrix,
                    triangle,
                    margin,
                    extra,
                    &mut direction,
                    settings,
                )?;
            }
        }
        let output = ContactOutput {
            direction,
            witnesses,
            support_vertices: staged.cache,
            simplex_bytes: staged.simplex.bytes,
            extra_directions: staged.extra_directions,
        };
        if output
            .direction
            .iter()
            .chain(output.witnesses.iter().flatten().flatten())
            .any(|v| !v.is_finite())
        {
            return Err(Error("nonfinite triangle mesh contact result"));
        }
        *self = staged;
        Ok(output)
    }

    // Preserve original operations.
    #[allow(
        clippy::assign_op_pattern,
        clippy::neg_multiply,
        clippy::too_many_arguments
    )]
    fn penetration(
        &mut self,
        mesh: Hull<'_>,
        matrix: Matrix,
        triangle: Static<'_>,
        margin: f32,
        extra: Extra,
        direction: &mut V,
        settings: &ContactSettings,
    ) -> Result<Option<[V; 2]>, Error> {
        self.extra_directions[0] = normalize_sample(*direction)?;
        self.extra_directions[1] = self.extra_directions[0].map(|v| -v);
        // B7ED10: shape B's axes; a kind-13 triangle A adds its normal.
        let (axes, count) = match extra {
            Extra::Triangle => ([matrix[0], matrix[1], matrix[2]], 10),
            Extra::Axes(axes) => (axes, 8),
        };
        for (i, row) in axes.into_iter().enumerate() {
            self.extra_directions[2 + i * 2] = row;
            self.extra_directions[3 + i * 2] = row.map(|v| -v);
        }
        if let (Extra::Triangle, Static::Points(triangle)) = (extra, triangle) {
            self.extra_directions[8] = normalize_sample(cross(
                sub(triangle[0], triangle[1]),
                sub(triangle[0], triangle[2]),
            ))?;
            self.extra_directions[9] = self.extra_directions[8].map(|v| -v);
        }
        let mut samples = [[0.; 4]; 54];
        samples[..44].copy_from_slice(&settings.directions);
        samples[44..44 + count].copy_from_slice(&self.extra_directions[..count]);
        let samples = &samples[..44 + count];
        let (index, depth) = batch_depth(mesh, matrix, triangle, samples, &mut self.cache)?;
        let mut axis = samples[index];
        let depth = (margin + settings.margin) + depth;
        if depth <= 0. {
            *direction = axis;
            return Ok(None);
        }
        let distance = depth * 1.05 + 0.02;
        let mut shifted = matrix;
        shifted[3] = std::array::from_fn(|j| matrix[3][j] - distance * axis[j]);
        let first = run_query(
            mesh,
            shifted,
            triangle,
            DistanceOptions {
                margin: 100.,
                witnesses: false,
            },
            *direction,
            &mut self.simplex,
            &mut self.cache,
        )?;
        *direction = first.direction;
        if !first.flags[0] {
            return Ok(None);
        }
        // AUTHORED (F680): a run whose direction does not separate the
        // shifted shapes keeps the sampled axis (`separates`); beside an 80 m
        // plate it measured an 18 m depth along a tilted axis.
        let checked = matches!(extra, Extra::Axes(_));
        if checked && !separates(mesh, shifted, triangle, *direction, self.cache)? {
            *direction = axis;
        } else {
            axis = normalize_sample(*direction)?;
        }
        let opposite = axis.map(|v| -1. * v);
        let a = triangle.support(opposite);
        let b = mesh_support(mesh, matrix, axis, &mut self.cache)?;
        let difference = sub(b, a);
        let depth = dot(axis, difference);
        let distance = ((margin + settings.margin) + depth) * 1.05 + 0.02;
        shifted[3] = std::array::from_fn(|j| matrix[3][j] - distance * axis[j]);
        let second = run_query(
            mesh,
            shifted,
            triangle,
            DistanceOptions {
                margin: 100.,
                witnesses: false,
            },
            *direction,
            &mut self.simplex,
            &mut self.cache,
        )?;
        *direction = second.direction;
        if !second.flags[0] {
            return Ok(None);
        }
        let [mut a, mut b] = if checked && !separates(mesh, shifted, triangle, *direction, self.cache)? {
            // The mesh's support point and its projection on the static
            // shape's supporting plane along the axis.
            *direction = axis;
            let mut cache = self.cache;
            let b = mesh_support(mesh, shifted, axis, &mut cache)?;
            let gap = dot(axis, sub(triangle.support(axis.map(|v| -1. * v)), b));
            [std::array::from_fn(|j| b[j] + gap * axis[j]), b]
        } else {
            self.simplex.witnesses()
        };
        let length = dot(*direction, *direction).sqrt();
        let seed = crate::spawn::reference_seed(length, true)?;
        let normal = direction.map(|v| {
            let scaled = seed * v;
            (1. - seed * length) * scaled + scaled
        });
        let displacement = axis.map(|v| distance * v);
        for j in 0..4 {
            a[j] -= margin * normal[j];
            b[j] = (settings.margin * normal[j] + b[j]) + displacement[j];
        }
        let along = dot(displacement, normal);
        for j in 0..4 {
            a[j] = (displacement[j] - along * normal[j]) + a[j];
        }
        Ok(Some([a, b]))
    }
}

/// Whether the distance loop's final `direction` separates the cores by its
/// own length, to within a millimetre (the loop's EPS touching distance).
/// An accurate result always does. Beside a long thin box (an 80 m armco
/// plate) the f32 loop can stop on a duplicate vertex or a failed sub-simplex
/// with a 2 mm gap and a direction tens of degrees off the face, along which
/// the shapes overlap by metres; its witnesses then select the far face and
/// publish contacts as deep as the car (BARRIER_COLLISION §5.3). Such a
/// result goes to the sampled penetration path instead, like touching cores.
/// The original trusts it (AUTHORED, owner rule F320; deviation recorded in
/// BOX_CONTACTS.md). The support search runs on a copy of the cache.
#[allow(clippy::neg_multiply)]
fn separates(
    mesh: Hull<'_>,
    matrix: Matrix,
    triangle: Static<'_>,
    direction: V,
    mut cache: [usize; 7],
) -> Result<bool, Error> {
    let length = dot(direction, direction).sqrt();
    let opposite = direction.map(|v| -1. * v);
    let a = triangle.support(opposite);
    let b = mesh_support(mesh, matrix, direction, &mut cache)?;
    let gap = dot(direction, sub(a, b)) / length;
    Ok(length - gap <= 1e-3)
}

#[allow(clippy::neg_multiply)] // Preserve the original multiply-by-minus-one.
fn run_query(
    mesh: Hull<'_>,
    matrix: Matrix,
    triangle: Static<'_>,
    options: DistanceOptions,
    mut direction: V,
    simplex: &mut Simplex,
    cache: &mut [usize; 7],
) -> Result<Output, Error> {
    let margin = options.margin;
    if !within_range(&matrix)
        || !within_range(triangle.anchors())
        || !within_range(&[direction])
        || triangle.anchors().iter().any(|p| p[3] != 1.)
        || direction[3] != 0.
        || !margin.is_finite()
        || !(0. ..=1e6).contains(&margin)
    {
        return Err(Error("invalid convex distance input"));
    }
    simplex.reset();
    let mut flags = [false, true];
    let mut previous = f32::MAX;
    let mut bound = f32::MAX;
    let margin_squared = margin * margin;
    let mut finished = false;
    for _ in 0..256 {
        let opposite = direction.map(|v| -1. * v);
        let a = triangle.support(opposite);
        let b = mesh_support(mesh, matrix, direction, cache)?;
        let difference = sub(a, b);
        let projection = dot(direction, difference);
        if 0. < projection && bound < projection * projection {
            flags[1] = false;
            finished = true;
            break;
        }
        if simplex.duplicate(difference) || previous - projection <= previous * CONVERGENCE {
            flags[0] = true;
            finished = true;
            break;
        }
        simplex.add(difference, a);
        if !simplex.closest(&mut direction) {
            flags[0] = true;
            simplex.restore(&mut direction);
            finished = true;
            break;
        }
        let sq = dot(direction, direction);
        if sq <= EPS {
            finished = true;
            break;
        }
        if previous - sq <= previous * EPS {
            flags[0] = true;
            simplex.restore(&mut direction);
            finished = true;
            break;
        }
        bound = sq * margin_squared;
        if simplex.count() == 4 {
            finished = true;
            break;
        }
        previous = sq;
    }
    if !finished {
        return Err(Error("convex distance did not converge"));
    }
    let witnesses = (flags[0] && options.witnesses).then(|| simplex.witnesses());
    if direction
        .iter()
        .chain(simplex.read(0xc0).iter())
        .any(|v| !v.is_finite())
    {
        return Err(Error("nonfinite convex distance result"));
    }
    Ok(Output {
        direction,
        flags,
        witnesses,
        support_vertices: *cache,
        simplex_bytes: simplex.bytes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn tetrahedron() -> Mesh {
        crate::collision_mesh::build(
            &[
                [1., 1., 1., 1.],
                [-1., -1., 1., 1.],
                [-1., 1., -1., 1.],
                [1., -1., -1., 1.],
            ],
            &[[0, 1, 2], [0, 3, 1], [0, 2, 3], [1, 3, 2]],
            0,
        )
        .unwrap()
    }
    const IDENTITY: Matrix = [
        [1., 0., 0., 0.],
        [0., 1., 0., 0.],
        [0., 0., 1., 0.],
        [0., 0., 0., 1.],
    ];
    #[test]
    fn separated_features_and_margin_witnesses() {
        let mesh = tetrahedron();
        let triangle = [[-8., 4., -8., 1.], [8., 4., -8., 1.], [0., 4., 8., 1.]];
        let separated = calculate(&mesh, IDENTITY, triangle, 0., [0., 1., 0., 0.]).unwrap();
        assert_eq!(separated.flags, [false, false]);
        assert!(separated.witnesses.is_none());
        let close = calculate(&mesh, IDENTITY, triangle, 4., [0., 1., 0., 0.]).unwrap();
        assert!(close.flags[0]);
        let [a, b] = close.witnesses.unwrap();
        assert!((a[1] - 4.).abs() < 1e-5 && (b[1] - 1.).abs() < 1e-5);
        assert!((dot(sub(a, b), sub(a, b)) - 9.).abs() < 1e-4);
        assert_eq!(a[3], 1.);
        assert_eq!(b[3], 1.);
    }
    #[test]
    fn intersection_and_invalid_controls_are_distinct() {
        let mesh = tetrahedron();
        let triangle = [[-8., 0., -8., 1.], [8., 0., -8., 1.], [0., 0., 8., 1.]];
        let r = calculate(&mesh, IDENTITY, triangle, 0., [1., 0., 0., 0.]).unwrap();
        assert_eq!(r.flags, [false, true]);
        assert!(dot(r.direction, r.direction) <= EPS);
        assert!(r.witnesses.is_none());
        assert!(calculate(&mesh, IDENTITY, triangle, -1., [1., 0., 0., 0.]).is_err());
        assert!(calculate(&mesh, IDENTITY, triangle, 0., [f32::NAN, 0., 0., 0.]).is_err());
    }
    #[test]
    fn persistent_failure_rolls_back_and_reset_reproduces_cold_query() {
        let mesh = tetrahedron();
        let triangle = [[-8., 0., -8., 1.], [8., 0., -8., 1.], [0., 0., 8., 1.]];
        let mut context = Context::new();
        context
            .query(&mesh, IDENTITY, triangle, 0., [1., 0., 0., 0.])
            .unwrap();
        let before = context.clone();
        assert!(
            context
                .query(&mesh, IDENTITY, triangle, -1., [1., 0., 0., 0.])
                .is_err()
        );
        assert_eq!(context.simplex.bytes, before.simplex.bytes);
        assert_eq!(context.cache, before.cache);
        context.reset();
        let reset = context
            .query(&mesh, IDENTITY, triangle, 0., [1., 0., 0., 0.])
            .unwrap();
        let cold = calculate(&mesh, IDENTITY, triangle, 0., [1., 0., 0., 0.]).unwrap();
        assert_eq!(reset.simplex_bytes, cold.simplex_bytes);
        assert_eq!(reset.support_vertices, cold.support_vertices);
    }
    #[test]
    fn outer_contacts_and_late_failure_preserve_owned_state() {
        let mesh = tetrahedron();
        let settings = ContactSettings {
            margin: 0.,
            directions: [[0., 1., 0., 0.]; 44],
        };
        let mut context = Context::new();
        let triangle = [[-8., 0., -8., 1.], [8., 0., -8., 1.], [0., 0., 8., 1.]];
        let contact = context
            .contact(&mesh, IDENTITY, triangle, [0.; 4], &settings)
            .unwrap();
        let witnesses = contact.witnesses.unwrap();
        assert!(witnesses.into_iter().flatten().all(|v| v.is_finite()));
        assert!(witnesses.into_iter().all(|v| v[3] == 1.));
        assert!(dot(contact.direction, contact.direction) > 0.);
        let before = context.clone();
        assert!(
            context
                .contact(
                    &mesh,
                    IDENTITY,
                    [[0., 0., 0., 1.]; 3],
                    [1., 0., 0., 0.],
                    &settings
                )
                .is_err()
        );
        assert_eq!(context.simplex.bytes, before.simplex.bytes);
        assert_eq!(context.cache, before.cache);
        assert_eq!(context.extra_directions, before.extra_directions);
        let separated = triangle.map(|mut p| {
            p[1] = 4.;
            p
        });
        assert!(
            context
                .contact(&mesh, IDENTITY, separated, [0., 1., 0., 0.], &settings)
                .unwrap()
                .witnesses
                .is_none()
        );
    }
}
