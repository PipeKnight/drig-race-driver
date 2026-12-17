//! Some sheet metal ends in a folded edge and a parallel open lip. They
//! share a vertex, but the strip joining the two contours is missing. Build
//! its inward face from the panel's own vertices, before any deformation.
use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, Mesh, PrimitiveTopology, VertexAttributeValues},
    prelude::Vec3,
};
use std::collections::{BTreeMap, BTreeSet};

type Edge = (usize, usize);

enum Use {
    Boundary(Edge),
    Shared,
    Ambiguous,
}

fn key(a: usize, b: usize) -> Edge {
    (a.min(b), a.max(b))
}

#[derive(Default)]
struct Vertex {
    position: Vec3,
    boundary: Vec<usize>,
    shared: Vec<usize>,
}

// Each pair consists of a boundary vertex and its partner on the fold.
fn follow(vertices: &[Vertex], edges: &BTreeMap<Edge, Use>, start: usize, next: usize) -> Vec<Edge> {
    let mut rail = vec![(start, start)];
    let mut used = BTreeSet::from([start]);
    let (mut a, mut b, mut c) = (start, next, start);
    let distance = |i: usize, j: usize| vertices[i].position.distance_squared(vertices[j].position);
    loop {
        // A narrow return, not two arbitrary sides of a window opening.
        // Both cross edges must be at most a quarter of the edge length.
        let limit = distance(a, b) / 16.;
        if used.contains(&b) || distance(a, c) > limit {
            break;
        }
        let Some(d) = vertices[c].shared.iter().copied()
            .filter(|i| !used.contains(i) && distance(b, *i) <= limit)
            .min_by(|&i, &j| distance(b, i).total_cmp(&distance(b, j)))
        else {
            break;
        };
        // A diagonal means there are already faces between the rails.
        if a != c && b != d && (edges.contains_key(&key(a, d)) || edges.contains_key(&key(b, c))) {
            break;
        }
        rail.push((b, d));
        used.extend([b, d]);
        let &[left, right] = vertices[b].boundary.as_slice() else { break };
        if b == d {
            break;
        }
        (a, b, c) = (b, if left == a { right } else { left }, d);
    }
    rail
}

pub(super) fn build(source: &Mesh) -> Option<Mesh> {
    let VertexAttributeValues::Float32x3(positions) = source.attribute(Mesh::ATTRIBUTE_POSITION)? else {
        return None;
    };
    if source.primitive_topology() != PrimitiveTopology::TriangleList {
        return None;
    }
    // UV and normal seams split indices. Weld exact positions only, and
    // only within this draw: never join separately moving components.
    let mut ids = BTreeMap::new();
    let mut vertices = Vec::new();
    let mut extent = 0f32;
    let mut edges = BTreeMap::<Edge, Use>::new();
    let indices: Vec<_> = source.indices()?.iter().collect();
    for triangle in indices.as_chunks::<3>().0 {
        let mut face = [0; 3];
        for (i, &index) in triangle.iter().enumerate() {
            let position = Vec3::from_array(*positions.get(index)?);
            if !position.is_finite() {
                return None;
            }
            extent = extent.max(position.abs().max_element());
            let bits = position.to_array().map(|x| if x == 0. { 0 } else { x.to_bits() });
            face[i] = *ids.entry(bits).or_insert_with(|| {
                vertices.push(Vertex { position, ..Default::default() });
                vertices.len() - 1
            });
        }
        let [a, b, c] = face;
        let [p, q, r] = face.map(|i| vertices[i].position);
        if (q - p).cross(r - p).length_squared() <= 1e-24 {
            continue;
        }
        for (u, v) in [(a, b), (b, c), (c, a)] {
            edges.entry(key(u, v)).and_modify(|usage| {
                *usage = match usage {
                    Use::Boundary(pair) if *pair == (v, u) => Use::Shared,
                    _ => Use::Ambiguous,
                };
            }).or_insert(Use::Boundary((u, v)));
        }
    }
    for (&(a, b), usage) in &edges {
        match usage {
            Use::Boundary(_) => {
                vertices[a].boundary.push(b);
                vertices[b].boundary.push(a);
            }
            Use::Shared => {
                vertices[a].shared.push(b);
                vertices[b].shared.push(a);
            }
            Use::Ambiguous => {}
        }
    }
    let mut rails = Vec::new();
    for (a, vertex) in vertices.iter().enumerate() {
        if vertex.shared.is_empty() {
            continue;
        }
        for &b in &vertex.boundary {
            let rail = follow(&vertices, &edges, a, b);
            // Require an extrusion: two consecutive translated edges,
            // allowing for rounding of their source positions. Ends may taper.
            let offset = |(i, j): Edge| vertices[j].position - vertices[i].position;
            let tolerance = 4. * f32::EPSILON * extent;
            if rail[1..].windows(3).any(|w| {
                offset(w[0]).abs_diff_eq(offset(w[1]), tolerance)
                    && offset(w[1]).abs_diff_eq(offset(w[2]), tolerance)
            }) {
                rails.push(rail);
            }
        }
    }
    rails.sort_by_key(|r| std::cmp::Reverse(r.len()));
    let mut used = BTreeSet::new();
    let mut triangles = Vec::new();
    for rail in rails {
        if rail.windows(2).any(|w| used.contains(&key(w[0].0, w[1].0))) {
            continue;
        }
        for w in rail.windows(2) {
            let ((a, c), (b, d)) = (w[0], w[1]);
            used.insert(key(a, b));
            // Reverse the source boundary in each new triangle. The same
            // front-face cull as the parent lining keeps only its inside.
            let Use::Boundary((first, _)) = edges[&key(a, b)] else { return None };
            let (a, b, c, d) = if first == a { (a, b, c, d) } else { (b, a, d, c) };
            if a != c {
                triangles.extend([a, c, b]);
            }
            if b != d {
                triangles.extend([b, c, d]);
            }
        }
    }
    if triangles.is_empty() {
        return None;
    }
    let mut compact = BTreeMap::new();
    let mut points = Vec::new();
    let indices = triangles.into_iter().map(|i| *compact.entry(i).or_insert_with(|| {
        points.push(vertices[i].position.to_array());
        (points.len() - 1) as u32
    })).collect();
    let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, points);
    mesh.insert_indices(Indices::U32(indices));
    mesh.compute_smooth_normals();
    Some(mesh)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Two rails that start at a common vertex. Every triangle has its
    // own indices, as at an authored normal or UV seam.
    fn panel(widths: [f32; 4], anchored: bool) -> Mesh {
        let mut points = Vec::new();
        let mut add = |a: Vec3, b: Vec3, c: Vec3| points.extend([a, b, c].map(|p| p.to_array()));
        let mut c = Vec3::ZERO;
        let mut a = if anchored { c } else { Vec3::Y * widths[0] };
        for (i, width) in widths.into_iter().enumerate() {
            let d = Vec3::X * (i + 1) as f32;
            let b = d + Vec3::Y * width;
            add(a, b, a + Vec3::Y);
            add(b, b + Vec3::Y, a + Vec3::Y);
            add(c, d, c - Vec3::Z);
            add(d, c, c - Vec3::Y);
            (a, c) = (b, d);
        }
        let indices = (0..points.len() as u16).collect();
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, points)
            .with_inserted_indices(Indices::U16(indices))
    }

    #[test]
    fn translated_lip_needs_an_anchor_and_preserves_a_taper() {
        let source = panel([0.1, 0.1, 0.1, 0.05], true);
        let strip = build(&source).unwrap();
        assert_eq!(strip.indices().unwrap().len(), 7 * 3);
        assert_eq!(strip.count_vertices(), 9);
        let Some(VertexAttributeValues::Float32x3(normals)) = strip.attribute(Mesh::ATTRIBUTE_NORMAL) else {
            panic!("missing strip normals");
        };
        assert!(normals.iter().all(|n| n[2] > 0.99));
        assert!(build(&panel([0.1; 4], false)).is_none());
        assert!(build(&panel([0.1, 0.12, 0.15, 0.1], true)).is_none());
        assert!(build(&panel([0.5; 4], true)).is_none());
    }

    #[test]
    fn return_follows_the_dented_panel_and_reset() {
        use crate::body_damage::{self, tests::field};
        use bevy::{
            camera::primitives::{Aabb, MeshAabb},
            prelude::{Assets, Children, Mat4, Mesh3d, World},
        };
        let source = panel([0.1, 0.1, 0.1, 0.05], true);
        let mut meshes = Assets::<Mesh>::default();
        let handle = meshes.add(source.clone());
        let mut world = World::new();
        let parent = world.spawn(Mesh3d(handle.clone())).id();
        // Put both rails inside the test lattice in bind space. A varying
        // displacement distinguishes the strip's own points from its parent's.
        let bind = Mat4::from_translation(Vec3::new(-0.875, -0.5, -0.375))
            * Mat4::from_scale(Vec3::splat(0.25));
        super::super::test_panels().attach(
            &mut world.commands().entity(parent), &handle, "car0/Bare Metal", &mut meshes, Some(bind),
        );
        world.flush();
        let children = world.get::<Children>(parent).unwrap();
        assert_eq!(children.len(), 2);
        let (shared, strip) = (children[0], children[1]);
        assert_eq!(world.get::<Mesh3d>(shared).unwrap().id(), handle.id());
        assert!(world.get::<crate::DeformingPart>(shared).is_none());
        let strip_handle = &world.get::<Mesh3d>(strip).unwrap().0;
        assert_ne!(strip_handle.id(), handle.id());
        let part = world.get::<crate::DeformingPart>(strip).unwrap();
        assert_eq!(part.raw_bind, bind);
        assert!(world.get::<crate::MovingPart>(strip).is_none());
        let initial = meshes.get(strip_handle).unwrap();
        let bounds = world.get::<Aabb>(strip).unwrap();
        let expected = initial.compute_aabb().unwrap();
        assert_eq!((bounds.center, bounds.half_extents), (expected.center, expected.half_extents));
        let positions = |mesh: &Mesh| {
            let Some(VertexAttributeValues::Float32x3(p)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else {
                panic!("missing panel positions");
            };
            p.clone()
        };
        let original = positions(&source);
        let joins: Vec<_> = positions(initial).iter()
            .map(|p| original.iter().position(|q| q == p).unwrap()).collect();
        assert_eq!(joins.len(), 9);
        let shifts: [[f32; 3]; 36] = std::array::from_fn(|i| [0., 0., (i % 4) as f32 * 0.03]);
        let dent = field(&shifts, true);
        let rest = field(&[[0.; 3]; 36], false);
        let mut drawn = initial.clone();
        for (frame, moved) in [(&dent, true), (&rest, false)] {
            let outer = body_damage::project(&source, bind, frame).unwrap();
            let live = part.dents.project(&part.source, part.raw_bind, frame, Some(&drawn)).unwrap();
            assert_eq!(live.moved, moved);
            drawn = live.mesh.unwrap();
            let replay = body_damage::project(&part.source, part.raw_bind, frame).unwrap();
            assert!(body_damage::same_shape(&drawn, &replay));
            let deformed = positions(&outer);
            for (p, &index) in positions(&drawn).iter().zip(&joins) {
                assert_eq!(*p, deformed[index]);
            }
        }
        assert!(body_damage::same_shape(&drawn, initial));
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn folded_panels_at_both_colour_levels() {
        use grid_formats::{game_fs, mesh, pssg, scene};
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        for (stem, joint, expected) in [
            ("mop", "door_br", [30, 28]),
            ("mop", "door_bl", [30, 28]),
            ("gto", "main_body", [26, 18]),
            ("soa", "main_body", [0, 0]),
        ] {
            let bytes = game_fs::read(root.join(format!("cars/{stem}/{stem}_highLOD.pssg"))).unwrap();
            let tree = pssg::read_tree(&bytes).unwrap();
            let sources = mesh::read_meshes(&tree).unwrap();
            for (lod, count) in expected.into_iter().enumerate() {
                let name = format!("x{lod}_{joint}");
                let draws = scene::read_draws(&tree, &sources, format!("LOD{lod}_").as_bytes()).unwrap();
                let paint = draws.iter().find(|d| d.joint == name.as_bytes() && d.material == b"Car Body Paint").unwrap();
                let positions = sources[paint.source].positions[paint.vertices.clone()].to_vec();
                let mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
                    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
                    .with_inserted_indices(Indices::U16(paint.indices.clone()));
                let n = build(&mesh).map_or(0, |strip| strip.indices().unwrap().len() / 3);
                assert_eq!(n, count, "{stem} {joint} {lod}");
            }
        }
    }
}
