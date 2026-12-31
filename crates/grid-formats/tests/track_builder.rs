use grid_formats::{
    collision::{self, Node, Source},
    collision_build::{Mesh, archive, build, padded_bounds, read_obj, write_obj},
    jpk,
};

/// A wavy `n` by `n` sheet of 4 m squares with two surfaces and a wall.
fn sheet(n: u32) -> Mesh {
    let mut mesh = Mesh::default();
    for z in 0..=n {
        for x in 0..=n {
            let y = ((x * 7 + z * 3) % 5) as f32 * 0.1;
            mesh.positions.push([x as f32 * 4., y, z as f32 * 4.]);
        }
    }
    for z in 0..n {
        for x in 0..n {
            let a = z * (n + 1) + x;
            let key = if x % 9 == 0 { *b"GRAS" } else { *b"STDR" };
            mesh.triangles.push(([a, a + n + 1, a + 1], key));
            mesh.triangles.push(([a + 1, a + n + 1, a + n + 2], key));
        }
    }
    let first = mesh.positions.len() as u32;
    mesh.positions.extend([[10., 0., 10.], [70., 0., 50.], [10., 3., 10.]]);
    mesh.triangles.push(([first, first + 1, first + 2], *b"CONC"));
    mesh
}

fn leaves(node: &Node, area: [f64; 4], out: &mut Vec<([f64; 4], Vec<u16>)>) {
    match node {
        Node::Empty => out.push((area, Vec::new())),
        Node::Leaf(list) => out.push((area, list.clone())),
        Node::Split(children) => {
            let [x0, z0, x1, z1] = area;
            let (x, z) = ((x0 + x1) / 2., (z0 + z1) / 2.);
            let areas = [[x0, z, x, z1], [x, z, x1, z1], [x0, z0, x, z], [x, z0, x1, z]];
            for (child, area) in children.iter().zip(areas) {
                leaves(child, area, out);
            }
        }
    }
}

fn corners(s: &Source, t: usize) -> [[f64; 3]; 3] {
    s.triangles[t].indices.map(|v| {
        std::array::from_fn(|k| {
            let size = f64::from(s.bounds[k + 3]) - f64::from(s.bounds[k]);
            let steps = if k == 1 { 65536. } else { 16777216. };
            f64::from(s.bounds[k]) + f64::from(s.vertices[v as usize][k]) * size / steps
        })
    })
}

#[test]
fn every_triangle_is_in_each_chunk_and_leaf_it_covers() {
    let mesh = sheet(60);
    let built = build(&mesh, padded_bounds(&mesh)).unwrap();
    assert_eq!(built.dropped, 0);
    assert!(built.chunks.len() > 4);
    let mut covered = vec![false; mesh.triangles.len()];
    for (name, s) in &built.chunks {
        let b = s.bounds.map(f64::from);
        let mut cell = [b[0], b[2], b[3], b[5]];
        for pair in name[3..name.len() - 6].split('_') {
            let (x, z) = ((cell[0] + cell[2]) / 2., (cell[1] + cell[3]) / 2.);
            cell[if pair.starts_with('1') { 0 } else { 2 }] = x;
            cell[if pair.ends_with('1') { 1 } else { 3 }] = z;
        }
        let mut all = Vec::new();
        leaves(&s.tree, [b[0], b[2], b[3], b[5]], &mut all);
        // The middle of every sheet triangle inside the cell must be found in
        // the leaf below it, with its own height, surface and direction.
        for (i, (t, key)) in mesh.triangles.iter().enumerate() {
            let p = t.map(|c| mesh.positions[c as usize].map(f64::from));
            let m: [f64; 3] = std::array::from_fn(|k| (p[0][k] + p[1][k] + p[2][k]) / 3.);
            let inside = |a: &[f64; 4]| a[0] < m[0] && m[0] < a[2] && a[1] < m[2] && m[2] < a[3];
            if !inside(&cell) {
                continue;
            }
            let (_, list) = all.iter().find(|(area, _)| inside(area)).unwrap();
            let normal = |p: [[f64; 3]; 3]| {
                let [u, v] = [1, 2].map(|n| [0, 1, 2].map(|k| p[n][k] - p[0][k]));
                [0, 1, 2].map(|k| u[(k + 1) % 3] * v[(k + 2) % 3] - u[(k + 2) % 3] * v[(k + 1) % 3])
            };
            covered[i] = list.iter().any(|&t| {
                let q = corners(s, t as usize);
                let (n, o) = (normal(p), normal(q));
                (0..3).all(|k| (q[0][k] + q[1][k] + q[2][k] - 3. * m[k]).abs() < 1e-3)
                    && (0..3).all(|k| (n[k] - o[k]).abs() < 0.05)
                    && s.materials[s.triangles[t as usize].material as usize] == *key
            });
            assert!(covered[i], "triangle {i} absent below its middle in {name}");
        }
    }
    assert!(covered.iter().all(|c| *c));
}

#[test]
fn a_dense_mesh_splits_and_reads_back() {
    // 1024 vertices and an index distance of 255 both force splits or repeats.
    let mut mesh = sheet(100);
    for p in &mut mesh.positions {
        p[0] *= 0.1;
        p[2] *= 0.1;
    }
    let built = build(&mesh, padded_bounds(&mesh)).unwrap();
    let bytes = archive(&built.chunks, [1, 2]).unwrap();
    let read = jpk::inspect(&bytes).unwrap();
    assert_eq!(read.entries.len(), built.chunks.len());
    for (entry, (name, source)) in read.entries.iter().zip(&built.chunks) {
        assert_eq!(entry.name, name.as_bytes());
        let chunk = collision::read_vcqtc(&bytes[entry.stored_data.clone()]).unwrap();
        assert_eq!(chunk.source().unwrap(), *source);
    }
}

#[test]
fn flat_triangles_are_dropped_and_bad_meshes_refused() {
    let mut mesh = sheet(2);
    mesh.triangles.push(([0, 1, 1], *b"STDR"));
    mesh.triangles.push(([0, 0, 1], *b"STDR"));
    let bounds = padded_bounds(&mesh);
    assert_eq!(build(&mesh, bounds).unwrap().dropped, 2);
    let message = |mesh: &Mesh, bounds| build(mesh, bounds).unwrap_err().message;
    assert_eq!(message(&mesh, [0., 0., 0., 1., 1., 1.]), "collision corner outside the bounds");
    assert_eq!(message(&Mesh::default(), bounds), "collision mesh has no triangles");
    mesh.triangles.push(([0, 1, 999], *b"STDR"));
    assert_eq!(message(&mesh, bounds), "collision triangle index outside table");
    // The same triangle 300 times cannot be told apart by any split.
    let mut mesh = sheet(2);
    mesh.triangles = vec![mesh.triangles[0]; 300];
    assert_eq!(message(&mesh, bounds), "more than 256 collision triangles in one place");
}

#[test]
fn obj_keeps_positions_and_surfaces() {
    let mut mesh = sheet(3);
    mesh.triangles.sort_by_key(|(_, key)| *key);
    mesh.triangles[0].1 = *b"MUD\0";
    mesh.positions[1] = [0.1, -1e-7, 123456.79];
    mesh.triangles.sort_by_key(|(_, key)| *key);
    assert_eq!(read_obj(&write_obj(&mesh)).unwrap(), mesh);
    let blender = "o Road\nv 0 0 0 1 1 1\nv 1 0 0\nv 1 0 1\nv 0 0 1\nvn 0 1 0\nusemtl STDR.001\ns off\nf 1//1 2//1 3//1 -1//1\n";
    let quad = read_obj(blender).unwrap();
    assert_eq!(quad.triangles, [([0, 1, 2], *b"STDR"), ([0, 2, 3], *b"STDR")]);
    for bad in ["f 1 2 3", "v 1 2", "v 1 2 nan", "usemtl Tarmac", "v 0 0 0\nusemtl STDR\nf 1 1 2", "usemtl STDR\nv 0 0 0\nf 1 1"] {
        assert!(read_obj(bad).is_err(), "{bad}");
    }
}

#[test]
fn decoded_positions_are_kept_to_the_bit() {
    let bounds = [-632.99005f32, -42.77, -403.58237, 862.9107, 103.63, 257.7299];
    let scale = [0, 2].map(|k| (bounds[k + 3] - bounds[k]) / 16777216.);
    let mut mesh = Mesh::default();
    // Away from both ends, so that the helper corners stay inside the bounds.
    for i in 100..2900u32 {
        let first = mesh.positions.len() as u32;
        let [x, z] = [0, 1].map(|k| (i * 5591 + 7) as f32 * scale[k] + bounds[k * 2]);
        mesh.positions.extend([[x, 0., z], [x + 0.5, 0., z], [x, 0., z + 0.5]]);
        mesh.triangles.push(([first, first + 1, first + 2], *b"STDR"));
    }
    let built = build(&mesh, bounds).unwrap();
    let decoded: std::collections::HashSet<_> = built
        .chunks
        .iter()
        .flat_map(|(_, s)| &s.vertices)
        .map(|v| [0, 2].map(|k| (v[k] as f32 * scale[k / 2] + bounds[k]).to_bits()))
        .collect();
    for p in mesh.positions.iter().step_by(3) {
        assert!(decoded.contains(&[p[0].to_bits(), p[2].to_bits()]), "{p:?}");
    }
}
