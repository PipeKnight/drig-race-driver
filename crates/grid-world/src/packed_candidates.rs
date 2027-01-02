//! Selected untransformed packed body-contact candidate collection.
//! Cold collection; not yet wired into the driving app.
use crate::{Error, packed_query::Mesh, plane_gap, spawn::reference_seed};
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
#[cfg(test)]
fn overlaps(center: V, half: V, triangle: [V; 3]) -> Result<bool, Error> {
    let triangle = triangle.map(|p| sub(p, center));
    Ok(!outside(half, triangle) && crosses(half, triangle)?)
}
/// The box test of `overlaps`, on a triangle relative to the centre.
fn outside(half: V, [a, b, c]: [V; 3]) -> bool {
    [1, 0, 2].into_iter().any(|j| {
        let low = a[j].min(b[j]).min(c[j]);
        let high = a[j].max(b[j]).max(c[j]);
        low > half[j] || high < -half[j]
    })
}
/// The other separating axes of `overlaps`: the triangle's plane and the
/// products of edges.
fn crosses(half: V, [a, b, c]: [V; 3]) -> Result<bool, Error> {
    let n = cross(sub(a, b), sub(a, c));
    let square = dot(n, n);
    if square == 0. {
        return Ok(false);
    }
    let seed = reference_seed(square, false)?;
    let factor = (1. - (seed * square) * seed) * (seed * 0.5) + seed;
    let n = n.map(|x| factor * x);
    let plane = dot(n, a);
    let radius = (n[2].abs() * half[2] + half[1] * n[1].abs()) + n[0].abs() * half[0];
    if plane > radius || plane < -radius {
        return Ok(false);
    }
    for (i, e) in [sub(b, a), sub(c, b), sub(a, c)].into_iter().enumerate() {
        let pairs = match i {
            0 => [[a, c], [a, c], [b, c]],
            1 => [[a, c], [a, c], [a, b]],
            _ => [[a, b], [a, b], [b, c]],
        };
        let radii = [
            e[1].abs() * half[2] + half[1] * e[2].abs(),
            half[0] * e[2].abs() + half[2] * e[0].abs(),
            e[0].abs() * half[1] + half[0] * e[1].abs(),
        ];
        for (axis, points) in pairs.into_iter().enumerate() {
            let p = points.map(|v| match axis {
                0 => e[2] * v[1] - e[1] * v[2],
                1 => (-e[2]) * v[0] + e[0] * v[2],
                _ => v[0] * e[1] - v[1] * e[0],
            });
            if p[0].min(p[1]) > radii[axis] || p[0].max(p[1]) < -radii[axis] {
                return Ok(false);
            }
        }
    }
    Ok(true)
}

pub struct Output {
    pub accepted: Vec<usize>,
    pub visited: Vec<usize>,
    pub stamps: [u16; 4096],
}
/// Cold generation-one candidate order and bounded visited/accepted stores.
pub fn collect(mesh: &Mesh<'_>, bounds: [V; 2], capacity: usize) -> Result<Output, Error> {
    Ok(collect_set(mesh, bounds, capacity, None, false, None)?.output())
}

/// Input checks on the query bounds.
pub(crate) fn bounds_valid(bounds: [V; 2]) -> bool {
    !(bounds
        .iter()
        .flatten()
        .any(|x| !x.is_finite() || x.abs() > 1e6)
        || (0..3).any(|j| bounds[0][j] > bounds[1][j])
        || bounds.iter().any(|p| p[3] != 1.))
}

/// Vertex bounds of every triangle reachable from the root when a traversal
/// without rectangle culling meets no structural error, else `None`. A
/// culled traversal visits a subset of those nodes, triangles and vertices
/// at the same depths, so it meets no structural error either.
pub(crate) fn reach(mesh: &Mesh<'_>) -> Option<[f32; 6]> {
    let mut reach = [f32::MAX, f32::MAX, f32::MAX, f32::MIN, f32::MIN, f32::MIN];
    let mut stack = vec![(0usize, 0usize)];
    let mut visits = 0;
    while let Some((index, depth)) = stack.pop() {
        visits += 1;
        if depth > 64 || visits > 1_000_000 {
            return None;
        }
        let node = *mesh.nodes.get(index)?;
        if node == 0xffff {
            continue;
        }
        if node & 0x8000 != 0 {
            for &id in mesh.leaves.get(&((node & 0x7fff) as usize))? {
                for vertex in *mesh.triangles.get(id as usize)? {
                    let p = mesh.vertices.get(vertex as usize)?;
                    for j in 0..3 {
                        reach[j] = reach[j].min(p[j]);
                        reach[j + 3] = reach[j + 3].max(p[j]);
                    }
                }
            }
        } else {
            let child = node as usize;
            if child + 4 > mesh.nodes.len() {
                return None;
            }
            stack.extend((0..4).map(|i| (child + i, depth + 1)));
        }
    }
    Some(reach)
}

/// Input checks that depend only on the packed mesh (tree, counts, root
/// bounds and every vertex). Immutable track meshes evaluate them once.
pub fn mesh_valid(mesh: &Mesh<'_>) -> bool {
    !(mesh.nodes.is_empty()
        || mesh.triangles.len() > 32768
        || mesh.vertices.len() > 65535
        || mesh
            .bounds
            .iter()
            .chain(mesh.vertices.iter().flatten())
            .any(|x| !x.is_finite() || x.abs() > 1e6)
        || (0..3).any(|j| mesh.bounds[j] >= mesh.bounds[j + 3]))
}

/// The same ordered collector on an independently decoded tree with up to
/// 65535 vertices. Wider source node encodings must be admitted/transcoded by
/// the source adapter before calling this selected representation.
pub fn collect_decoded(mesh: &Mesh<'_>, bounds: [V; 2], capacity: usize) -> Result<Output, Error> {
    Ok(collect_set(mesh, bounds, capacity, None, true, None)?.output())
}

/// Collector result with the stamps of identities below 4096 as a bit set
/// (the published stamp table holds 1 exactly for those identities).
///
/// The lists belong to the thread: a car's sweeps and contacts ask some
/// hundreds of times a tick, and each asked for new memory. Dropping the
/// result gives them back for the thread's next query.
pub(crate) struct Collected(Option<Box<Lists>>);

pub(crate) struct Lists {
    pub accepted: Vec<usize>,
    pub visited: Vec<usize>,
    /// The hull given stays clear of every triangle that could be accepted.
    /// `accepted` is then empty, except under the audit.
    pub clear: bool,
    seen: [u64; 64],
}

impl std::ops::Deref for Collected {
    type Target = Lists;
    fn deref(&self) -> &Lists {
        self.0.as_ref().expect("held until the drop")
    }
}

impl std::ops::DerefMut for Collected {
    fn deref_mut(&mut self) -> &mut Lists {
        self.0.as_mut().expect("held until the drop")
    }
}

impl Drop for Collected {
    fn drop(&mut self) {
        // A thread that ends has no next query.
        let _ = LISTS.try_with(|lists| lists.set(self.0.take()));
    }
}

impl Collected {
    /// Empty lists, those of the thread's last query if they are back.
    fn empty() -> Self {
        let mut lists = LISTS.take().unwrap_or_else(|| {
            // Sized for a typical query so the lists do not regrow on every
            // push (F1575).
            let list = || Vec::with_capacity(INITIAL_CAPACITY);
            Box::new(Lists { accepted: list(), visited: list(), clear: false, seen: [0; 64] })
        });
        lists.accepted.clear();
        lists.visited.clear();
        lists.seen = [0; 64];
        Self(Some(lists))
    }

    pub(crate) fn output(mut self) -> Output {
        let mut stamps = [0; 4096];
        for (id, stamp) in stamps.iter_mut().enumerate() {
            *stamp = u16::from(self.seen[id / 64] >> (id % 64) & 1 != 0);
        }
        Output {
            accepted: std::mem::take(&mut self.accepted),
            visited: std::mem::take(&mut self.visited),
            stamps,
        }
    }
}

/// [`collect`] (`decoded` false) or [`collect_decoded`], with [`mesh_valid`]
/// already evaluated on this unchanged mesh (`None` evaluates it here).
/// With a hull and its margin, [`Lists::clear`] tells whether it stays clear
/// of all candidates: on an ordinary road this spares them the edge axes.
pub(crate) fn collect_set(
    mesh: &Mesh<'_>,
    bounds: [V; 2],
    capacity: usize,
    mesh_checked: Option<bool>,
    decoded: bool,
    hull: Option<(&plane_gap::Moving, f32)>,
) -> Result<Collected, Error> {
    if !decoded && mesh.vertices.len() > 1024 {
        return Err(Error("packed candidate vertex count exceeds bound"));
    }
    // All checks share one error, so the order of evaluation is free.
    if capacity > 32768
        || !bounds_valid(bounds)
        || !mesh_checked.unwrap_or_else(|| mesh_valid(mesh))
    {
        return Err(Error("invalid packed candidate controls"));
    }
    let half: V = std::array::from_fn(|j| 0.5 * (bounds[1][j] - bounds[0][j]));
    let center: V = std::array::from_fn(|j| bounds[0][j] + half[j]);
    let mut output = Collected::empty();
    output.clear = hull.is_some();
    STACK.with_borrow_mut(|stack| {
        traverse(mesh, bounds, capacity, center, half, hull, &mut output, stack)
    })?;
    if hull.is_none() {
        return Ok(output);
    }
    if output.accepted.len() == capacity {
        // Triangles not yet settled may have taken the place of others.
        drop(output);
        return collect_set(mesh, bounds, capacity, mesh_checked, decoded, None);
    }
    if output.clear && !plane_gap::audit() {
        output.accepted.clear();
        return Ok(output);
    }
    let mut kept = 0;
    for i in 0..output.accepted.len() {
        let id = output.accepted[i] & !UNSETTLED;
        if id == output.accepted[i] || crosses(half, corners(mesh, id)?.map(|p| sub(p, center)))? {
            output.accepted[kept] = id;
            kept += 1;
        }
    }
    output.accepted.truncate(kept);
    Ok(output)
}

/// Marks an accepted triangle the hull stays clear of: only its box has been
/// tested yet.
const UNSETTLED: usize = 1 << 63;

fn corners(mesh: &Mesh<'_>, id: usize) -> Result<[V; 3], Error> {
    let indices = *mesh
        .triangles
        .get(id)
        .ok_or(Error("packed candidate triangle absent"))?;
    let mut triangle = [[0.; 4]; 3];
    for (j, id) in indices.into_iter().enumerate() {
        let p = *mesh
            .vertices
            .get(id as usize)
            .ok_or(Error("packed candidate vertex absent"))?;
        triangle[j] = [p[0], p[1], p[2], 1.];
    }
    Ok(triangle)
}

/// First capacity of the accepted and visited lists.
const INITIAL_CAPACITY: usize = 64;

/// Node stack per thread, reused across queries.
type Node = (usize, [f32; 4], usize);
thread_local! {
    static STACK: std::cell::RefCell<Vec<Node>> = const { std::cell::RefCell::new(Vec::new()) };
    static LISTS: std::cell::Cell<Option<Box<Lists>>> = const { std::cell::Cell::new(None) };
}

#[allow(clippy::too_many_arguments)]
fn traverse(
    mesh: &Mesh<'_>,
    bounds: [V; 2],
    capacity: usize,
    center: V,
    half: V,
    hull: Option<(&plane_gap::Moving, f32)>,
    output: &mut Lists,
    stack: &mut Vec<Node>,
) -> Result<(), Error> {
    stack.clear();
    stack.push((
        0usize,
        [
            mesh.bounds[0],
            mesh.bounds[2],
            mesh.bounds[3],
            mesh.bounds[5],
        ],
        0usize,
    ));
    let mut visits = 0;
    while let Some((index, r, depth)) = stack.pop() {
        visits += 1;
        if depth > 64 || visits > 1_000_000 {
            return Err(Error("packed candidate traversal bound exceeded"));
        }
        if bounds[0][0] > r[2] || r[0] > bounds[1][0] || bounds[0][2] > r[3] || r[1] > bounds[1][2]
        {
            continue;
        }
        let node = *mesh
            .nodes
            .get(index)
            .ok_or(Error("packed candidate node absent"))?;
        if node == 0xffff {
            continue;
        }
        if node & 0x8000 != 0 {
            let order = mesh
                .leaves
                .get(&((node & 0x7fff) as usize))
                .ok_or(Error("packed candidate leaf absent"))?;
            for &id in order {
                let id = id as usize;
                if id < 4096 {
                    let (word, bit) = (id / 64, 1u64 << (id % 64));
                    if output.seen[word] & bit != 0 {
                        continue;
                    }
                    output.seen[word] |= bit;
                } else if output.visited.contains(&id) {
                    continue;
                }
                if output.visited.len() < capacity {
                    output.visited.push(id);
                }
                let triangle = corners(mesh, id)?;
                let relative = triangle.map(|p| sub(p, center));
                if outside(half, relative) {
                    continue;
                }
                let found = if hull.is_some_and(|(hull, margin)| hull.clear(triangle.map(|p| [p[0], p[1], p[2]]), margin)) {
                    id | UNSETTLED
                } else if crosses(half, relative)? {
                    output.clear = false;
                    id
                } else {
                    continue;
                };
                if output.accepted.len() < capacity {
                    output.accepted.push(found);
                }
            }
        } else {
            let child = node as usize;
            if child + 4 > mesh.nodes.len() {
                return Err(Error("packed candidate children absent"));
            }
            let x = (r[2] - r[0]) * 0.5;
            let z = (r[3] - r[1]) * 0.5;
            let quadrants = [
                [r[0], r[1] + z, r[2] - x, r[3]],
                [r[0] + x, r[1] + z, r[2], r[3]],
                [r[0], r[1], r[2] - x, r[3] - z],
                [r[0] + x, r[1], r[2], r[3] - z],
            ];
            for i in (0..4).rev() {
                stack.push((child + i, quadrants[i], depth + 1));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    /// With a hull the collector returns the same list, or says that the hull
    /// stays clear of every triangle on it.
    #[test]
    fn a_hull_leaves_the_same_candidates_or_is_clear_of_all() {
        let points: Vec<V> = (0..8)
            .map(|i| std::array::from_fn(|j| if j == 3 { 1. } else if i >> j & 1 == 0 { -0.5 } else { 0.5 }))
            .collect();
        let faces = [[0, 2, 3], [0, 3, 1], [4, 5, 7], [4, 7, 6], [0, 1, 5], [0, 5, 4], [2, 6, 7], [2, 7, 3], [0, 4, 6], [0, 6, 2], [1, 3, 7], [1, 7, 5]];
        let body = crate::collision_mesh::build(&points, &faces, 0).unwrap();
        let mut seed = 11u32;
        let mut random = |size: f32| {
            seed = seed.wrapping_mul(0x41c6_4e6d).wrapping_add(0x3039);
            ((seed >> 8) as f32 / 8_388_608. - 1.) * size
        };
        let leaves = BTreeMap::from([(0, (0..12).collect::<Vec<u16>>())]);
        let (mut spared, mut same) = (0, 0);
        for round in 0..4000 {
            // Flat ground under the body, and in every fourth round a wall or two.
            let vertices: Vec<[f32; 3]> = (0..36)
                .map(|i| [random(4.), random(if round % 4 == 0 && i < 6 { 2. } else { 0.05 }), random(4.)])
                .collect();
            let triangles: Vec<[u16; 3]> = (0..12).map(|i| [3 * i, 3 * i + 1, 3 * i + 2]).collect();
            let mesh = Mesh { bounds: [-4., -2., -4., 4., 2., 4.], vertices: &vertices, triangles: &triangles, nodes: &[0x8000], leaves: &leaves };
            let height = 0.5 + random(0.25);
            let pose = [[1., 0., 0., 0.], [0., 1., 0., 0.], [0., 0., 1., 0.], [random(2.), height, random(2.), 1.]];
            // Wide enough to reach ground that the hull stays clear of.
            let bounds = body.world_bounds(pose, 0.3).unwrap();
            let all = collect_set(&mesh, bounds, 4096, None, false, None).unwrap().output();
            let hull = plane_gap::Moving::new(&body, &pose, &pose).unwrap();
            let found = collect_set(&mesh, bounds, 4096, None, false, Some((&hull, 0.02))).unwrap();
            let clear = found.clear;
            let found = found.output();
            assert!(found.visited == all.visited && found.stamps == all.stamps);
            if clear && !plane_gap::audit() {
                assert!(found.accepted.is_empty());
                let corners = |id: usize| triangles[id].map(|i| vertices[i as usize]);
                assert!(all.accepted.iter().all(|&id| hull.clear(corners(id), 0.02)));
                spared += usize::from(!all.accepted.is_empty());
            } else {
                assert_eq!(found.accepted, all.accepted, "round {round}");
                same += usize::from(!all.accepted.is_empty());
            }
        }
        assert!(plane_gap::audit() || spared > 200 && same > 200, "spared {spared}, same {same}");
    }

    #[test]
    fn triangle_box_touching_and_separating_axes() {
        let center = [0.; 4];
        let half = [1., 1., 1., 0.];
        let face = [[-1., 1., -1., 1.], [1., 1., -1., 1.], [0., 1., 1., 1.]];
        assert!(overlaps(center, half, face).unwrap());
        let outside = face.map(|mut p| {
            p[1] = f32::from_bits(1f32.to_bits() + 1);
            p
        });
        assert!(!overlaps(center, half, outside).unwrap());
        // All coordinate ranges intersect, but the plane separates this triangle.
        let diagonal = [[3., 0., 1., 1.], [1., 3., 0., 1.], [0., 1., 3., 1.]];
        assert!(!overlaps(center, half, diagonal).unwrap());
        assert!(!overlaps(center, half, [[0., 0., 0., 1.]; 3]).unwrap());
    }

    #[test]
    fn visited_rejected_triangles_and_full_store_do_not_end_traversal() {
        let vertices = [
            [-0.5, 0., -0.5],
            [0.5, 0., -0.5],
            [0., 0., 0.5],
            [-0.5, 5., -0.5],
            [0.5, 5., -0.5],
            [0., 5., 0.5],
        ];
        let triangles = [[0, 1, 2], [3, 4, 5]];
        let leaves = BTreeMap::from([(0, vec![1, 0, 1]), (1, vec![0, 1])]);
        let nodes = [1, 0x8000, 0x8001, 0xffff, 0xffff];
        let mesh = Mesh {
            bounds: [-2., -10., -2., 2., 10., 2.],
            vertices: &vertices,
            triangles: &triangles,
            nodes: &nodes,
            leaves: &leaves,
        };
        let bounds = [[-1., -1., -1., 1.], [1., 1., 1., 1.]];
        let result = collect(&mesh, bounds, 1).unwrap();
        assert_eq!(result.visited, [1]);
        assert_eq!(result.accepted, [0]);
        assert_eq!(&result.stamps[..2], &[1, 1]);
        let zero = collect(&mesh, bounds, 0).unwrap();
        assert!(zero.accepted.is_empty() && zero.visited.is_empty());
        assert_eq!(&zero.stamps[..2], &[1, 1]);
        let mut cycle = mesh;
        cycle.nodes = &[0, 0xffff, 0xffff, 0xffff];
        assert!(collect(&cycle, [[-2., -1., -2., 1.], [2., 1., 2., 1.]], 1).is_err());
    }

    #[test]
    fn large_triangle_ids_use_only_the_bounded_visited_store() {
        let vertices = [[-0.5, 0., -0.5], [0.5, 0., -0.5], [0., 0., 0.5]];
        let triangles = vec![[0, 1, 2]; 4098];
        let leaves = BTreeMap::from([(0, vec![4096, 4097, 4097, 4096])]);
        let mesh = Mesh {
            bounds: [-2., -2., -2., 2., 2., 2.],
            vertices: &vertices,
            triangles: &triangles,
            nodes: &[0x8000],
            leaves: &leaves,
        };
        let bounds = [[-1., -1., -1., 1.], [1., 1., 1., 1.]];
        let result = collect(&mesh, bounds, 1).unwrap();
        assert_eq!(result.visited, [4096]);
        assert_eq!(result.accepted, [4096]);
        assert_eq!(result.stamps, [0; 4096]);
        let result = collect(&mesh, bounds, 3).unwrap();
        assert_eq!(result.visited, [4096, 4097]);
        assert_eq!(result.accepted, [4096, 4097]);
    }
}
