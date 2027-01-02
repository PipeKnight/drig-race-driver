//! Builds GRID track collision (`track.jpk`) from a plain triangle mesh, and
//! reads and writes that mesh as Wavefront OBJ (docs/TRACK_COLLISION.md).
//! The layout rules are measured on the original archives; where a node or a
//! chunk stops splitting is AUTHORED.
use crate::{
    Error, Result,
    collision::{Node, Source, Triangle, write_vcqtc},
    fail, jpk,
};
use std::collections::HashMap;

/// World positions (Y up) and triangles with a surface key such as `STDR`.
/// A triangle faces the side from which its corners run counter-clockwise:
/// `(b - a) x (c - a)` points up on a road.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Mesh {
    pub positions: Vec<[f32; 3]>,
    pub triangles: Vec<([u32; 3], [u8; 4])>,
}

#[derive(Debug)]
pub struct Built {
    /// Chunk names (ascending) and contents.
    pub chunks: Vec<(String, Source)>,
    /// Triangles without area once their corners are quantized.
    pub dropped: usize,
}

/// A leaf at or below this many triangles is not split.
const LEAF_TRIANGLES: usize = 12;
/// Nor is a square below this size in metres, up to the reader's leaf bound.
const LEAF_SIZE: f32 = 3.0;
const LEAF_LIMIT: usize = 256;
/// The original's largest chunk has 1246 triangles.
const CHUNK_TRIANGLES: usize = 1000;
/// `qt_` paths of the supported grid (`grid-world::grid_population`).
const CHUNK_DEPTH: u32 = 11;
const TREE_DEPTH: usize = 24;
const QUANTA: [f32; 3] = [16777216., 65536., 16777216.];

/// Bounds for a new mesh: its own with a margin, so that no corner lies on the
/// upper bound, which the packed integers cannot reach.
pub fn padded_bounds(mesh: &Mesh) -> [f32; 6] {
    let mut b = [f32::MAX, f32::MAX, f32::MAX, f32::MIN, f32::MIN, f32::MIN];
    for p in &mesh.positions {
        for i in 0..3 {
            b[i] = b[i].min(p[i] - 1.);
            b[i + 3] = b[i + 3].max(p[i] + 1.);
        }
    }
    b
}

/// Splits `mesh` into chunks over the common `bounds` of the archive. Each
/// chunk holds every triangle that touches its cell and a quadtree over the
/// whole bounds; each leaf lists every triangle that touches its square.
/// An error's offset is the index of the offending triangle or corner.
pub fn build(mesh: &Mesh, bounds: [f32; 6]) -> Result<Built> {
    if bounds.iter().any(|v| !v.is_finite()) || (0..3).any(|i| bounds[i] >= bounds[i + 3]) {
        return fail(0, "invalid collision quantization bounds");
    }
    let scale: [f32; 3] = std::array::from_fn(|i| (bounds[i + 3] - bounds[i]) / QUANTA[i]);
    // Corners that quantize alike are one vertex.
    let mut vertices = Vec::new();
    let mut known = HashMap::new();
    let mut welded = Vec::with_capacity(mesh.positions.len());
    for (i, p) in mesh.positions.iter().enumerate() {
        if (0..3).any(|k| !p[k].is_finite() || p[k] < bounds[k] || p[k] > bounds[k + 3]) {
            return fail(i, "collision corner outside the bounds");
        }
        let packed: [u32; 3] = std::array::from_fn(|k| {
            let q = (f64::from(p[k]) - f64::from(bounds[k])) / f64::from(scale[k]);
            q.round().clamp(0., f64::from(QUANTA[k]) - 1.) as u32
        });
        welded.push(*known.entry(packed).or_insert_with(|| {
            vertices.push(packed);
            vertices.len() as u32 - 1
        }));
    }
    let mut set = Set {
        bounds,
        flat: Vec::new(),
        triangles: Vec::new(),
        vertices,
    };
    let mut dropped = 0;
    for (i, (corners, key)) in mesh.triangles.iter().enumerate() {
        if corners.iter().any(|&c| c as usize >= welded.len()) {
            return fail(i, "collision triangle index outside table");
        }
        let corners = corners.map(|c| welded[c as usize]);
        let p: [[f64; 3]; 3] = corners.map(|c| {
            let v = set.vertices[c as usize];
            std::array::from_fn(|k| f64::from(v[k] as f32 * scale[k] + bounds[k]))
        });
        let [u, v] = [1, 2].map(|n| [0, 1, 2].map(|k| p[n][k] - p[0][k]));
        let cross = [0, 1, 2].map(|k| u[(k + 1) % 3] * v[(k + 2) % 3] - u[(k + 2) % 3] * v[(k + 1) % 3]);
        if cross == [0.; 3] {
            dropped += 1;
            continue;
        }
        set.triangles.push((corners, *key));
        set.flat.push(p.map(|p| [p[0], p[2]]));
    }
    if set.triangles.is_empty() {
        return fail(0, "collision mesh has no triangles");
    }
    let mut chunks = Vec::new();
    let all: Vec<u32> = (0..set.triangles.len() as u32).collect();
    for quadrant in 0..4 {
        set.cell("qt".into(), [0, 0], 0, quadrant, &all, &mut chunks)?;
    }
    chunks.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(Built { chunks, dropped })
}

/// The chunks as an archive.
pub fn archive(chunks: &[(String, Source)], time: [u32; 2]) -> Result<Vec<u8>> {
    let payloads: Vec<_> = chunks.iter().map(|(_, s)| write_vcqtc(s)).collect::<Result<_>>()?;
    let files: Vec<_> = chunks
        .iter()
        .zip(&payloads)
        .map(|((name, _), data)| jpk::File { name: name.as_bytes(), data, time })
        .collect();
    jpk::write(16, time, &files)
}

struct Set {
    bounds: [f32; 6],
    vertices: Vec<[u32; 3]>,
    /// Corners as vertex indices, and the surface key.
    triangles: Vec<([u32; 3], [u8; 4])>,
    /// Corners in X and Z, as the reader decodes them.
    flat: Vec<[[f64; 2]; 3]>,
}

impl Set {
    fn touching(&self, from: &[u32], area: [f64; 4]) -> Vec<u32> {
        from.iter().copied().filter(|&t| overlaps(&self.flat[t as usize], area)).collect()
    }

    /// Emits the chunks of one quadrant of the cell at `corner` (in 65536ths
    /// of the bounds). A name's pairs are the X and the Z bit.
    fn cell(
        &self,
        name: String,
        corner: [u32; 2],
        depth: u32,
        quadrant: u32,
        from: &[u32],
        out: &mut Vec<(String, Source)>,
    ) -> Result<()> {
        let (x, z, depth) = (quadrant >> 1, quadrant & 1, depth + 1);
        let size = 65536 >> depth;
        let corner = [corner[0] + x * size, corner[1] + z * size];
        let name = format!("{name}_{x}{z}");
        let at = |axis: usize, step: u32| {
            let (low, high) = (f64::from(self.bounds[axis * 2]), f64::from(self.bounds[axis * 2 + 3]));
            low + (high - low) * f64::from(step) / 65536.
        };
        let area = [
            at(0, corner[0]),
            at(1, corner[1]),
            at(0, corner[0] + size),
            at(1, corner[1] + size),
        ];
        let inside = self.touching(from, area);
        if inside.is_empty() {
            return Ok(());
        }
        let refused = if inside.len() <= CHUNK_TRIANGLES {
            // A chunk over a limit of the format is split like a large one.
            match self.chunk(&inside).and_then(|s| write_vcqtc(&s).map(|_| s)) {
                Ok(source) => {
                    out.push((format!("{name}.vcqtc"), source));
                    return Ok(());
                }
                Err(e) => e,
            }
        } else {
            Error { offset: inside[0] as usize, message: "too many collision triangles in the smallest cell" }
        };
        if depth >= CHUNK_DEPTH {
            return Err(refused);
        }
        for quadrant in 0..4 {
            self.cell(name.clone(), corner, depth, quadrant, &inside, out)?;
        }
        Ok(())
    }

    fn chunk(&self, inside: &[u32]) -> Result<Source> {
        // In order along the longer axis neighbours get near vertex numbers.
        let middle = |t: u32, axis: usize| self.flat[t as usize].iter().map(|p| p[axis]).sum::<f64>();
        let spread = |axis: usize| {
            let (low, high) = inside.iter().fold((f64::MAX, f64::MIN), |(low, high), &t| {
                (low.min(middle(t, axis)), high.max(middle(t, axis)))
            });
            high - low
        };
        let axis = usize::from(spread(1) > spread(0));
        let mut order = inside.to_vec();
        order.sort_by(|&a, &b| middle(a, axis).total_cmp(&middle(b, axis)).then(a.cmp(&b)));

        let mut materials: Vec<[u8; 4]> = Vec::new();
        let mut vertices: Vec<[u32; 3]> = Vec::new();
        let mut placed: HashMap<u32, usize> = HashMap::new();
        let mut triangles = Vec::with_capacity(order.len());
        for &t in &order {
            let (corners, key) = self.triangles[t as usize];
            let material = materials.iter().position(|m| *m == key).unwrap_or_else(|| {
                materials.push(key);
                materials.len() - 1
            });
            if material > 15 {
                return fail(t as usize, "more than 16 collision surfaces in a chunk");
            }
            // The two other corners are stored as a distance of at most 255
            // from the lowest: a vertex too far back is stored again.
            loop {
                let new = corners.iter().filter(|c| !placed.contains_key(c)).count();
                let last = corners.iter().filter_map(|c| placed.get(c).copied()).max().unwrap_or(0);
                let last = if new > 0 { vertices.len() + new - 1 } else { last };
                let Some(far) = corners.iter().find(|c| placed.get(c).is_some_and(|i| i + 255 < last)) else {
                    break;
                };
                placed.remove(far);
            }
            let mut indices = corners.map(|c| {
                *placed.entry(c).or_insert_with(|| {
                    vertices.push(self.vertices[c as usize]);
                    vertices.len() - 1
                })
            });
            if vertices.len() > 1024 {
                return fail(t as usize, "more than 1024 collision vertices in a chunk");
            }
            let first = (0..3).min_by_key(|&i| indices[i]).unwrap_or(0);
            indices.rotate_left(first);
            triangles.push(Triangle { indices: indices.map(|i| i as u16), material: material as u8, flags: 0 });
        }
        let b = self.bounds;
        let all: Vec<u16> = (0..order.len() as u16).collect();
        let tree = self.node(&order, &all, [b[0], b[2], b[3], b[5]], 0)?;
        Ok(Source { bounds: b, materials, vertices, triangles, tree })
    }

    fn node(&self, order: &[u32], from: &[u16], area: [f32; 4], depth: usize) -> Result<Node> {
        let list: Vec<u16> = from
            .iter()
            .copied()
            .filter(|&i| overlaps(&self.flat[order[i as usize] as usize], area.map(f64::from)))
            .collect();
        if list.is_empty() {
            return Ok(Node::Empty);
        }
        let size = (area[2] - area[0]).max(area[3] - area[1]);
        if list.len() <= LEAF_TRIANGLES || size < LEAF_SIZE && list.len() <= LEAF_LIMIT {
            return Ok(Node::Leaf(list));
        }
        if depth >= TREE_DEPTH {
            return fail(order[list[0] as usize] as usize, "more than 256 collision triangles in one place");
        }
        let [a, b, c, d] = split(area);
        Ok(Node::Split(Box::new([
            self.node(order, &list, a, depth + 1)?,
            self.node(order, &list, b, depth + 1)?,
            self.node(order, &list, c, depth + 1)?,
            self.node(order, &list, d, depth + 1)?,
        ])))
    }
}

/// The four squares with the f32 arithmetic of the query
/// (`grid-world::packed_query`), as min X, min Z, max X, max Z.
fn split(b: [f32; 4]) -> [[f32; 4]; 4] {
    let x = (b[2] - b[0]) * 0.5;
    let z = (b[3] - b[1]) * 0.5;
    [
        [b[0], b[1] + z, b[2] - x, b[3]],
        [b[0] + x, b[1] + z, b[2], b[3]],
        [b[0], b[1], b[2] - x, b[3] - z],
        [b[0] + x, b[1], b[2], b[3] - z],
    ]
}

/// Whether a triangle seen from above touches a rectangle; edges count.
fn overlaps(t: &[[f64; 2]; 3], area: [f64; 4]) -> bool {
    let range = |values: &mut dyn Iterator<Item = f64>| {
        values.fold((f64::MAX, f64::MIN), |(low, high), v| (low.min(v), high.max(v)))
    };
    for axis in 0..2 {
        let (low, high) = range(&mut t.iter().map(|p| p[axis]));
        if high < area[axis] || low > area[axis + 2] {
            return false;
        }
    }
    (0..3).all(|i| {
        let (a, b) = (t[i], t[(i + 1) % 3]);
        // Relative to a corner, so that large coordinates cancel first.
        let side = |x: f64, z: f64| (b[0] - a[0]) * (z - a[1]) - (b[1] - a[1]) * (x - a[0]);
        let (low, high) = range(&mut t.iter().map(|p| side(p[0], p[1])));
        let corners = [(0, 1), (0, 3), (2, 1), (2, 3)];
        let (area_low, area_high) = range(&mut corners.iter().map(|&(x, z)| side(area[x], area[z])));
        high >= area_low && low <= area_high
    })
}

/// `mesh` as Wavefront OBJ, one material per surface key.
pub fn write_obj(mesh: &Mesh) -> String {
    use std::fmt::Write;
    let mut out = String::new();
    for p in &mesh.positions {
        // Rust prints the shortest text that reads back as the same f32.
        let _ = writeln!(out, "v {} {} {}", p[0], p[1], p[2]);
    }
    let mut order: Vec<_> = mesh.triangles.iter().collect();
    order.sort_by_key(|(_, key)| *key);
    let mut last = None;
    for (corners, key) in order {
        if last != Some(key) {
            let _ = writeln!(out, "usemtl {}", String::from_utf8_lossy(key).trim_end_matches('\0'));
            last = Some(key);
        }
        let _ = writeln!(out, "f {} {} {}", corners[0] + 1, corners[1] + 1, corners[2] + 1);
    }
    out
}

/// Reads the corners and faces of an OBJ. A face's material names its surface
/// key: up to four capitals or digits, before any `.001` that Blender adds.
/// Polygons become fans. An error's offset is the line number.
pub fn read_obj(text: &str) -> Result<Mesh> {
    let mut mesh = Mesh::default();
    let mut key = None;
    for (i, line) in text.lines().enumerate() {
        let line_number = i + 1;
        let mut words = line.split_whitespace();
        match words.next() {
            Some("v") => {
                let mut p = [0.; 3];
                for value in &mut p {
                    *value = match words.next().and_then(|w| w.parse::<f32>().ok()) {
                        Some(v) if v.is_finite() => v,
                        _ => return fail(line_number, "invalid OBJ vertex"),
                    };
                }
                mesh.positions.push(p);
            }
            Some("usemtl") => {
                let name = words.next().unwrap_or("").split('.').next().unwrap_or("");
                if !(1..=4).contains(&name.len())
                    || !name.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
                {
                    return fail(line_number, "OBJ material is not a surface key such as STDR");
                }
                let mut bytes = [0; 4];
                bytes[..name.len()].copy_from_slice(name.as_bytes());
                key = Some(bytes);
            }
            Some("f") => {
                let Some(key) = key else {
                    return fail(line_number, "OBJ face without a material");
                };
                let mut corners = Vec::new();
                for word in words {
                    let index = word.split('/').next().and_then(|w| w.parse::<i64>().ok()).unwrap_or(0);
                    let count = mesh.positions.len() as i64;
                    // Negative indices count back from the last vertex.
                    let index = if index < 0 { count + index } else { index - 1 };
                    if !(0..count).contains(&index) {
                        return fail(line_number, "invalid OBJ face index");
                    }
                    corners.push(index as u32);
                }
                if corners.len() < 3 {
                    return fail(line_number, "OBJ face has fewer than three corners");
                }
                for pair in corners[1..].windows(2) {
                    mesh.triangles.push(([corners[0], pair[0], pair[1]], key));
                }
            }
            _ => {}
        }
    }
    Ok(mesh)
}
