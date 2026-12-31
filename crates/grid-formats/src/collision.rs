//! Observed GRID VCQTC chunk geometry: a bounded reader and a writer of the same variant.
use crate::{Result, fail, range};
use std::collections::BTreeMap;

#[derive(Debug)]
pub struct Chunk<'a> {
    pub bounds: [f32; 6],
    pub signed_counts: [i32; 3],
    pub materials: Vec<[u8; 4]>,
    pub packed_vertices: &'a [u8],
    pub positions: Vec<[f32; 3]>,
    pub triangles: Vec<Triangle>,
    pub nodes: Vec<u16>,
    pub references: BTreeMap<usize, Vec<u16>>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Triangle {
    pub indices: [u16; 3],
    pub material: u8,
    /// Reserved report field, always zero in the supported subset.
    /// Original packed-index consumers do not establish independent flag bits.
    pub flags: u8,
}

/// Only the old GRID negative-count / 8-byte-vertex / 4-byte-triangle variant.
pub fn read_vcqtc(bytes: &[u8]) -> Result<Chunk<'_>> {
    range(0, 52, bytes.len())?;
    let word = |p| u32::from_le_bytes(bytes[p..p + 4].try_into().unwrap());
    let bounds = std::array::from_fn(|i| f32::from_bits(word(i * 4)));
    if bounds.iter().any(|v| !v.is_finite()) || (0..3).any(|i| bounds[i] >= bounds[i + 3]) {
        return fail(0, "invalid collision quantization bounds");
    }
    let signed_counts: [i32; 3] = std::array::from_fn(|i| word(24 + i * 4) as i32);
    if signed_counts.iter().any(|&n| n >= 0 || n == i32::MIN) {
        return fail(24, "unsupported VCQTC count variant");
    }
    let [triangles, vertices, materials] = signed_counts.map(|n| n.unsigned_abs() as usize);
    // The triangle's material field is four bits (`b & 15`), so a table can
    // hold 16 keys; Spa's qt_11_11_10_01_11 has 9.
    if vertices > 1024 || materials > 16 || triangles > 32768 {
        return fail(24, "VCQTC packed count limit exceeded");
    }
    let [
        vertex_offset,
        node_offset,
        triangle_offset,
        reference_offset,
    ]: [usize; 4] = std::array::from_fn(|i| word(36 + i * 4) as usize);
    if vertex_offset != 52 + materials * 4
        || node_offset != vertex_offset + vertices * 8
        || triangle_offset < node_offset
        || !(triangle_offset - node_offset).is_multiple_of(2)
        || reference_offset != triangle_offset + triangles * 4
    {
        return fail(36, "VCQTC section boundaries disagree");
    }
    range(0, reference_offset, bytes.len())?;
    let materials = bytes[52..vertex_offset].as_chunks::<4>().0.to_vec();
    let packed_vertices = &bytes[vertex_offset..node_offset];
    let scale = [
        (bounds[3] - bounds[0]) / 16777216.,
        (bounds[4] - bounds[1]) / 65536.,
        (bounds[5] - bounds[2]) / 16777216.,
    ];
    if scale.iter().any(|v| !v.is_finite()) {
        return fail(0, "collision bounds overflow");
    }
    let mut positions = Vec::with_capacity(vertices);
    for v in packed_vertices.as_chunks::<8>().0 {
        let packed = [
            u32::from_be_bytes([0, v[0], v[1], v[2]]),
            u16::from_be_bytes([v[3], v[4]]) as u32,
            u32::from_be_bytes([0, v[5], v[6], v[7]]),
        ];
        positions.push(std::array::from_fn(|i| {
            packed[i] as f32 * scale[i] + bounds[i]
        }));
    }
    let mut triangles_out = Vec::with_capacity(triangles);
    for (i, v) in bytes[triangle_offset..reference_offset]
        .as_chunks::<4>()
        .0
        .iter()
        .enumerate()
    {
        // The observed original decoder uses the full first byte as index bits.
        // Our <=1024-vertex subset therefore requires its upper two bits to be zero.
        if v[0] & 0xc0 != 0 {
            return fail(
                triangle_offset + i * 4,
                "unsupported triangle upper-index bits",
            );
        }
        let first = ((v[0] as u16) << 4) | ((v[1] as u16) >> 4);
        let indices = [first, first + v[2] as u16, first + v[3] as u16];
        if indices.iter().any(|&v| v as usize >= vertices)
            || (v[1] & 15) as usize >= materials.len()
        {
            return fail(
                triangle_offset + i * 4,
                "collision triangle index/material outside table",
            );
        }
        triangles_out.push(Triangle {
            indices,
            material: v[1] & 15,
            flags: 0,
        });
    }
    let nodes: Vec<_> = bytes[node_offset..triangle_offset]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|v| u16::from_be_bytes(*v))
        .collect();
    let mut references = BTreeMap::new();
    let mut cursor = reference_offset;
    while cursor < bytes.len() {
        let start = cursor - reference_offset;
        range(cursor, 2, bytes.len())?;
        let mut current =
            u16::from_be_bytes(bytes[cursor..cursor + 2].try_into().unwrap()) as usize;
        cursor += 2;
        if current >= triangles {
            return fail(cursor - 2, "collision leaf triangle outside table");
        }
        let mut list = vec![current as u16];
        loop {
            range(cursor, 1, bytes.len())?;
            let delta = bytes[cursor];
            cursor += 1;
            if delta == 255 {
                break;
            }
            current += delta as usize;
            if current >= triangles {
                return fail(cursor - 1, "collision leaf delta outside table");
            }
            if delta != 254 {
                list.push(current as u16);
            }
        }
        // grid-world `leaf_query` visits at most 256 triangles per leaf (an
        // authored bound): refuse a longer list here rather than per tick.
        if list.len() > 256 {
            return fail(
                start + reference_offset,
                "collision leaf over 256 triangles",
            );
        }
        references.insert(start, list);
    }
    for (i, &node) in nodes.iter().enumerate() {
        if node & 0x8000 != 0
            && node != u16::MAX
            && !references.contains_key(&((node & 0x7fff) as usize))
        {
            return fail(
                node_offset + i * 2,
                "collision node references absent leaf list",
            );
        }
    }
    Ok(Chunk {
        bounds,
        signed_counts,
        materials,
        packed_vertices,
        positions,
        triangles: triangles_out,
        nodes,
        references,
    })
}

/// One quadtree node. Quadrant order is the original's: upper-Z/left-X,
/// upper-Z/right-X, lower-Z/left-X, lower-Z/right-X (docs/PACKED_QUERIES.md).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Node {
    Empty,
    /// Triangle indices, strictly ascending.
    Leaf(Vec<u16>),
    Split(Box<[Node; 4]>),
}

/// Everything a VCQTC chunk says, without offsets, counts or packed bytes.
#[derive(Debug, Clone, PartialEq)]
pub struct Source {
    pub bounds: [f32; 6],
    pub materials: Vec<[u8; 4]>,
    /// Quantized X24 / Y16 / Z24. Decoded f32 positions do not always round
    /// back to these integers, so the writer takes the integers.
    pub vertices: Vec<[u32; 3]>,
    pub triangles: Vec<Triangle>,
    pub tree: Node,
}

/// The depth `grid-world::packed_query` refuses to go below.
const MAX_DEPTH: usize = 64;

impl Chunk<'_> {
    /// The chunk's contents with the quadtree resolved from its node words.
    pub fn source(&self) -> Result<Source> {
        let mut visited = 0;
        let tree = self.node(0, 0, &mut visited)?;
        if visited != self.nodes.len() {
            return fail(visited, "collision quadtree leaves nodes unreachable");
        }
        Ok(Source {
            bounds: self.bounds,
            materials: self.materials.clone(),
            vertices: self
                .packed_vertices
                .as_chunks::<8>()
                .0
                .iter()
                .map(|v| {
                    [
                        u32::from_be_bytes([0, v[0], v[1], v[2]]),
                        u16::from_be_bytes([v[3], v[4]]) as u32,
                        u32::from_be_bytes([0, v[5], v[6], v[7]]),
                    ]
                })
                .collect(),
            triangles: self.triangles.clone(),
            tree,
        })
    }

    fn node(&self, index: usize, depth: usize, visited: &mut usize) -> Result<Node> {
        let Some(&word) = self.nodes.get(index) else {
            return fail(index, "collision quadtree child outside table");
        };
        *visited += 1;
        // The count stops shared or cyclic children, which a tree cannot hold.
        if depth > MAX_DEPTH || *visited > self.nodes.len() {
            return fail(index, "collision quadtree is cyclic or too deep");
        }
        if word == u16::MAX {
            return Ok(Node::Empty);
        }
        if word & 0x8000 != 0 {
            return match self.references.get(&((word & 0x7fff) as usize)) {
                Some(list) => Ok(Node::Leaf(list.clone())),
                None => fail(index, "collision node references absent leaf list"),
            };
        }
        let first = word as usize;
        Ok(Node::Split(Box::new([
            self.node(first, depth + 1, visited)?,
            self.node(first + 1, depth + 1, visited)?,
            self.node(first + 2, depth + 1, visited)?,
            self.node(first + 3, depth + 1, visited)?,
        ])))
    }
}

/// Write the variant `read_vcqtc` reads. Counts, offsets, node words and leaf
/// bytes are derived in the original exporter's order: child blocks and leaf
/// lists both follow a depth-first walk. An error's offset is the index of the
/// offending vertex, triangle, node or leaf byte.
pub fn write_vcqtc(source: &Source) -> Result<Vec<u8>> {
    let Source {
        bounds,
        materials,
        vertices,
        triangles,
        tree,
    } = source;
    if bounds.iter().any(|v| !v.is_finite())
        || (0..3).any(|i| bounds[i] >= bounds[i + 3] || !(bounds[i + 3] - bounds[i]).is_finite())
    {
        return fail(0, "invalid collision quantization bounds");
    }
    if !(1..=1024).contains(&vertices.len())
        || !(1..=16).contains(&materials.len())
        || !(1..=32768).contains(&triangles.len())
    {
        return fail(0, "VCQTC packed count limit exceeded");
    }
    let mut packed_vertices = Vec::with_capacity(vertices.len() * 8);
    for (i, &[x, y, z]) in vertices.iter().enumerate() {
        if x >> 24 != 0 || y >> 16 != 0 || z >> 24 != 0 {
            return fail(i, "collision vertex exceeds its quantized range");
        }
        packed_vertices.extend_from_slice(&x.to_be_bytes()[1..]);
        packed_vertices.extend_from_slice(&(y as u16).to_be_bytes());
        packed_vertices.extend_from_slice(&z.to_be_bytes()[1..]);
    }
    let mut packed_triangles = Vec::with_capacity(triangles.len() * 4);
    for (i, t) in triangles.iter().enumerate() {
        let [a, b, c] = t.indices;
        if t.indices.iter().any(|&v| v as usize >= vertices.len())
            || t.material as usize >= materials.len()
        {
            return fail(i, "collision triangle index/material outside table");
        }
        if t.flags != 0 {
            return fail(i, "collision triangle flags are reserved");
        }
        let (Some(b @ 0..=255), Some(c @ 0..=255)) = (b.checked_sub(a), c.checked_sub(a)) else {
            return fail(
                i,
                "collision triangle must start at its lowest index and span at most 255",
            );
        };
        packed_triangles.extend([
            (a >> 4) as u8,
            ((a & 15) as u8) << 4 | t.material,
            b as u8,
            c as u8,
        ]);
    }
    let mut nodes = vec![u16::MAX];
    let mut references = Vec::new();
    write_node(tree, 0, 0, triangles.len(), &mut nodes, &mut references)?;

    let vertex_offset = 52 + materials.len() * 4;
    let node_offset = vertex_offset + packed_vertices.len();
    let triangle_offset = node_offset + nodes.len() * 2;
    let reference_offset = triangle_offset + packed_triangles.len();
    let mut out = Vec::with_capacity(reference_offset + references.len());
    for v in bounds {
        out.extend(v.to_le_bytes());
    }
    for n in [triangles.len(), vertices.len(), materials.len()] {
        out.extend((-(n as i32)).to_le_bytes());
    }
    for n in [
        vertex_offset,
        node_offset,
        triangle_offset,
        reference_offset,
    ] {
        out.extend((n as u32).to_le_bytes());
    }
    out.extend(materials.as_flattened());
    out.extend(packed_vertices);
    out.extend(nodes.iter().flat_map(|n| n.to_be_bytes()));
    out.extend(packed_triangles);
    out.extend(references);
    Ok(out)
}

fn write_node(
    node: &Node,
    slot: usize,
    depth: usize,
    triangles: usize,
    nodes: &mut Vec<u16>,
    references: &mut Vec<u8>,
) -> Result<()> {
    if depth > MAX_DEPTH {
        return fail(slot, "collision quadtree is cyclic or too deep");
    }
    match node {
        Node::Empty => nodes[slot] = u16::MAX,
        Node::Leaf(list) => {
            let start = references.len();
            // 0x7fff would make the node word 0xffff, which means empty.
            if start >= 0x7fff {
                return fail(start, "collision leaf offset exceeds 15 bits");
            }
            if list.is_empty() || list.len() > 256 {
                return fail(start, "collision leaf must hold 1 to 256 triangles");
            }
            if list.iter().any(|&t| t as usize >= triangles) {
                return fail(start, "collision leaf triangle outside table");
            }
            if list.windows(2).any(|w| w[0] >= w[1]) {
                return fail(start, "collision leaf triangles must ascend");
            }
            nodes[slot] = 0x8000 | start as u16;
            references.extend(list[0].to_be_bytes());
            for w in list.windows(2) {
                let mut delta = w[1] - w[0];
                // 254 advances without emitting; 255 ends the list.
                while delta >= 254 {
                    references.push(254);
                    delta -= 254;
                }
                references.push(delta as u8);
            }
            references.push(255);
        }
        Node::Split(children) => {
            let first = nodes.len();
            if first + 3 > 0x7fff {
                return fail(first, "collision node index exceeds 15 bits");
            }
            nodes[slot] = first as u16;
            nodes.extend([u16::MAX; 4]);
            for (i, child) in children.iter().enumerate() {
                write_node(child, first + i, depth + 1, triangles, nodes, references)?;
            }
        }
    }
    Ok(())
}
