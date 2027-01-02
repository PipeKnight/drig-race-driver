use grid_formats::{
    collision::{Node, Source, Triangle, read_vcqtc, write_vcqtc},
    jpk,
};

fn triangle(a: u16, b: u16, c: u16, material: u8) -> Triangle {
    Triangle {
        indices: [a, b, c],
        material,
        flags: 0,
    }
}

fn source() -> Source {
    let mut triangles = vec![triangle(0, 1, 2, 0); 1100];
    triangles[7] = triangle(700, 955, 701, 1);
    Source {
        bounds: [-8., 0., -8., 8., 4., 8.],
        materials: vec![*b"STDR", *b"GRAS"],
        vertices: (0..1024)
            .map(|i| [0xff_ffff - i, i * 64, i * 16384 + 3])
            .collect(),
        triangles,
        tree: Node::Split(Box::new([
            Node::Leaf(vec![7]),
            Node::Split(Box::new([
                Node::Empty,
                // Gaps on each side of the 254 continuation and the 255 end.
                Node::Leaf(vec![0, 253, 507, 762, 1018]),
                Node::Leaf(vec![0, 1099]),
                Node::Empty,
            ])),
            Node::Empty,
            Node::Leaf((0..256).collect()),
        ])),
    }
}

fn rejected(edit: impl FnOnce(&mut Source), message: &str) {
    let mut s = source();
    edit(&mut s);
    assert_eq!(write_vcqtc(&s).unwrap_err().message, message);
}

#[test]
fn vcqtc_round_trips_contents_and_quadtree() {
    let s = source();
    let bytes = write_vcqtc(&s).unwrap();
    let chunk = read_vcqtc(&bytes).unwrap();
    assert_eq!(chunk.signed_counts, [-1100, -1024, -2]);
    // Child blocks and leaf lists both follow the depth-first walk; the leaves
    // take 3, 2 + 7 + 1 and 2 + 5 + 1 bytes.
    assert_eq!(
        chunk.nodes,
        [1, 0x8000, 5, 0xffff, 0x8015, 0xffff, 0x8003, 0x800d, 0xffff]
    );
    assert_eq!(chunk.source().unwrap(), s);
}

#[test]
fn vcqtc_encodes_known_leaf_bytes() {
    let mut s = source();
    s.tree = Node::Leaf(vec![258, 511, 765, 1020]);
    let bytes = write_vcqtc(&s).unwrap();
    assert_eq!(bytes[bytes.len() - 8..], [1, 2, 253, 254, 0, 254, 1, 255]);
}

#[test]
fn vcqtc_writer_refuses_what_the_format_cannot_hold() {
    let index = "collision triangle index/material outside table";
    let span = "collision triangle must start at its lowest index and span at most 255";
    let count = "VCQTC packed count limit exceeded";
    let leaf = "collision leaf must hold 1 to 256 triangles";
    let ascend = "collision leaf triangles must ascend";
    let quantized = "collision vertex exceeds its quantized range";
    let bounds = "invalid collision quantization bounds";
    rejected(|s| s.bounds[3] = s.bounds[0], bounds);
    rejected(|s| s.bounds[1] = f32::NAN, bounds);
    rejected(
        |s| (s.bounds[0], s.bounds[3]) = (f32::MIN, f32::MAX),
        bounds,
    );
    rejected(|s| s.vertices.push([0; 3]), count);
    rejected(|s| s.materials = vec![*b"STDR"; 17], count);
    rejected(|s| s.triangles.clear(), count);
    rejected(|s| s.vertices[3][0] = 1 << 24, quantized);
    rejected(|s| s.vertices[3][1] = 1 << 16, quantized);
    rejected(|s| s.vertices[3][2] = 1 << 24, quantized);
    rejected(|s| s.triangles[0].indices[2] = 1024, index);
    rejected(|s| s.triangles[0].material = 2, index);
    rejected(|s| s.triangles[0].indices = [0, 256, 1], span);
    rejected(|s| s.triangles[0].indices = [1, 0, 2], span);
    rejected(
        |s| s.triangles[0].flags = 1,
        "collision triangle flags are reserved",
    );
    rejected(|s| s.tree = Node::Leaf(vec![]), leaf);
    rejected(|s| s.tree = Node::Leaf((0..257).collect()), leaf);
    rejected(|s| s.tree = Node::Leaf(vec![1, 1]), ascend);
    rejected(
        |s| s.tree = Node::Leaf(vec![1100]),
        "collision leaf triangle outside table",
    );
    rejected(
        |s| {
            for _ in 0..65 {
                let inner = std::mem::replace(&mut s.tree, Node::Empty);
                s.tree = Node::Split(Box::new([inner, Node::Empty, Node::Empty, Node::Empty]));
            }
        },
        "collision quadtree is cyclic or too deep",
    );
}

/// A full tree of `depth` levels with the same leaf everywhere.
fn full(depth: u32, leaf: &Node) -> Node {
    if depth == 0 {
        return leaf.clone();
    }
    Node::Split(Box::new(std::array::from_fn(|_| full(depth - 1, leaf))))
}

#[test]
fn vcqtc_writer_refuses_offsets_over_15_bits() {
    let mut s = source();
    // 4096 leaves of 8 bytes reach 0x7ff8; one byte more each does not fit.
    s.tree = full(6, &Node::Leaf((0..6).collect()));
    let bytes = write_vcqtc(&s).unwrap();
    assert_eq!(read_vcqtc(&bytes).unwrap().source().unwrap(), s);
    s.tree = full(6, &Node::Leaf((0..7).collect()));
    assert_eq!(
        write_vcqtc(&s).unwrap_err().message,
        "collision leaf offset exceeds 15 bits"
    );
    s.tree = full(8, &Node::Empty);
    assert_eq!(
        write_vcqtc(&s).unwrap_err().message,
        "collision node index exceeds 15 bits"
    );
}

#[test]
fn a_cyclic_or_unreachable_quadtree_is_not_a_source() {
    let mut s = source();
    s.tree = Node::Split(Box::new([const { Node::Empty }; 4]));
    let bytes = write_vcqtc(&s).unwrap();
    let node_offset = u32::from_le_bytes(bytes[40..44].try_into().unwrap()) as usize;
    for (slot, word) in [(1, 1u16), (1, 0), (0, 2), (0, 0xffff)] {
        let mut bad = bytes.clone();
        bad[node_offset + slot * 2..][..2].copy_from_slice(&word.to_be_bytes());
        assert!(read_vcqtc(&bad).unwrap().source().is_err(), "{slot} {word}");
    }
}

#[test]
fn jpk_round_trips_names_times_and_padding() {
    let files = [
        jpk::File {
            name: b"a.vcqtc",
            data: &[1; 16],
            time: [1, 2],
        },
        jpk::File {
            name: b"b",
            data: &[],
            time: [3, 4],
        },
        jpk::File {
            name: b"c",
            data: &[2; 5],
            time: [5, 6],
        },
    ];
    let bytes = jpk::write(16, [7, 8], &files).unwrap();
    // 128 header and table, 13 name bytes padded to 144, 16 + 0 + 5 padded.
    assert_eq!(bytes.len(), 176);
    let j = jpk::inspect(&bytes).unwrap();
    assert_eq!((j.alignment, j.unknown_header), (16, [0, 0, 128, 7, 8]));
    for (e, f) in j.entries.iter().zip(&files) {
        assert_eq!((e.name, &bytes[e.stored_data.clone()]), (f.name, f.data));
        assert_eq!(e.unknown, [f.time[0], f.time[1], 0, 0]);
        assert_eq!(e.stored_data.start % 16, 0);
    }
    assert_eq!(bytes[128..141], *b"\0a.vcqtc\0b\0c\0");
}

#[test]
fn jpk_writer_refuses_bad_names_order_and_alignment() {
    let file = |name| jpk::File {
        name,
        data: &[],
        time: [0; 2],
    };
    assert!(jpk::write(0, [0; 2], &[file(b"a")]).is_err());
    assert!(jpk::write(12, [0; 2], &[file(b"a")]).is_err());
    assert!(jpk::write(16, [0; 2], &[file(b"")]).is_err());
    assert!(jpk::write(16, [0; 2], &[file(b"a\0b")]).is_err());
    assert!(jpk::write(16, [0; 2], &[file(b"b"), file(b"a")]).is_err());
    assert!(jpk::write(16, [0; 2], &[file(b"a"), file(b"a")]).is_err());
}
