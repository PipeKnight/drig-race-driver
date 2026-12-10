//! Route `track.vis` v2: the potential-visibility bitmap and slot-2 ornament lists.
use crate::{Error, Result, fail, range};
use std::ops::Range;

const HEADER: usize = 112;
const BOX: usize = 32;
const KD: usize = 48;
const BVH: usize = 128;
const ORNAMENT_SLOT: usize = 2;

#[derive(Clone, Copy, Debug)]
pub struct Bounds {
    pub min: [f32; 3],
    pub max: [f32; 3],
}

enum Cell {
    Split {
        axis: usize,
        offset: f32,
        children: [usize; 2],
    },
    Leaf(Range<usize>),
}

struct Node {
    bounds: Bounds,
    ornaments: Vec<u16>,
    children: [Option<usize>; 2],
    bitmap_bit: usize,
}

pub struct Visibility {
    cells: Vec<Cell>,
    nodes: Vec<Node>,
    boxes: Vec<Bounds>,
    payload: Vec<u8>,
}

fn word(bytes: &[u8], at: usize) -> Result<usize> {
    Ok(u32::from_le_bytes(bytes[range(at, 4, bytes.len())?].try_into().unwrap()) as usize)
}

fn coords(bytes: &[u8], at: usize) -> [f32; 3] {
    std::array::from_fn(|axis| {
        let start = at + axis * 4;
        f32::from_le_bytes(bytes[start..start + 4].try_into().unwrap())
    })
}

fn bounds(bytes: &[u8], at: usize) -> Bounds {
    Bounds {
        min: coords(bytes, at),
        max: coords(bytes, at + 16),
    }
}

fn table_end(bytes: &[u8], at: usize, count: usize, stride: usize) -> Result<usize> {
    let length = count.checked_mul(stride).ok_or(Error {
        offset: at,
        message: "visibility table length overflow",
    })?;
    Ok(range(at, length, bytes.len())?.end)
}

fn child(at: usize, parent: usize, start: usize, end: usize, stride: usize) -> Result<usize> {
    // Both saved trees store children after their parents, so a valid walk
    // terminates even when reading an untrusted file.
    if at <= parent || at >= end || !(at - start).is_multiple_of(stride) {
        return fail(parent, "invalid visibility tree child");
    }
    Ok((at - start) / stride)
}

pub fn read(bytes: &[u8]) -> Result<Visibility> {
    range(0, HEADER, bytes.len())?;
    if word(bytes, 0)? != 2 {
        return fail(0, "unsupported track visibility version");
    }
    let kd_count = word(bytes, 40)?;
    let node_count = word(bytes, 44)?;
    let mut at = HEADER;
    let mut boxes = Vec::new();
    for slot in 0..16 {
        let count = word(bytes, 48 + slot * 4)?;
        let end = table_end(bytes, at, count, BOX)?;
        if slot == ORNAMENT_SLOT {
            boxes = (at..end)
                .step_by(BOX)
                .map(|pos| bounds(bytes, pos))
                .collect();
        }
        at = end;
    }
    let kd = at;
    let bvh = table_end(bytes, kd, kd_count, KD)?;
    let end = table_end(bytes, bvh, node_count, BVH)?;
    let mut cells = Vec::with_capacity(kd_count);
    for at in (kd..bvh).step_by(KD) {
        let left = word(bytes, at + 32)?;
        let right = word(bytes, at + 36)?;
        if left == 0 && right == 0 {
            let bits = word(bytes, at + 40)?;
            if bits < end {
                return fail(at, "visibility bitmap overlaps tables");
            }
            cells.push(Cell::Leaf(range(
                bits - end,
                node_count.div_ceil(8),
                bytes.len() - end,
            )?));
        } else {
            let axis = word(bytes, at + 28)?;
            let offset = f32::from_bits(word(bytes, at + 24)? as u32);
            if axis >= 3 || !offset.is_finite() {
                return fail(at, "invalid visibility split");
            }
            cells.push(Cell::Split {
                axis,
                offset,
                children: [
                    child(left, at, kd, bvh, KD)?,
                    child(right, at, kd, bvh, KD)?,
                ],
            });
        }
    }
    let mut nodes = Vec::with_capacity(node_count);
    let mut linked = vec![false; node_count];
    for at in (bvh..end).step_by(BVH) {
        let list = word(bytes, at + 32 + ORNAMENT_SLOT * 4)?;
        let mut ornaments = Vec::new();
        if list != 0 {
            if list < end {
                return fail(at, "ornament list overlaps visibility tables");
            }
            range(list, 8, bytes.len())?;
            let count = word(bytes, list)?;
            let items = word(bytes, list + 4)?;
            if items < end || count > boxes.len() {
                return fail(list, "invalid visibility ornament list");
            }
            let stop = table_end(bytes, items, count, 2)?;
            for &entry in bytes[items..stop].as_chunks::<2>().0 {
                let id = u16::from_le_bytes(entry);
                if usize::from(id) >= boxes.len() {
                    return fail(items, "visibility ornament ID outside slot 2");
                }
                ornaments.push(id);
            }
        }
        let mut children = [None; 2];
        for (i, slot) in children.iter_mut().enumerate() {
            let link = word(bytes, at + 96 + i * 4)?;
            if link != 0 {
                let index = child(link, at, bvh, end, BVH)?;
                if std::mem::replace(&mut linked[index], true) {
                    return fail(at, "visibility BVH child has multiple parents");
                }
                *slot = Some(index);
            }
        }
        let bitmap_bit = word(bytes, at + 0x6c)?;
        if bitmap_bit >= node_count {
            return fail(at + 0x6c, "visibility bitmap bit outside node table");
        }
        nodes.push(Node {
            bounds: bounds(bytes, at),
            ornaments,
            children,
            bitmap_bit,
        });
    }
    Ok(Visibility {
        cells,
        nodes,
        boxes,
        payload: bytes[end..].to_vec(),
    })
}

impl Visibility {
    pub fn ornament_count(&self) -> usize {
        self.boxes.len()
    }

    fn bitmap(&self, eye: [f32; 3]) -> Option<&[u8]> {
        let mut cell = self.cells.first()?;
        loop {
            match cell {
                Cell::Leaf(bits) => return Some(&self.payload[bits.clone()]),
                // Native 0x00879310 uses an axis-aligned plane: its first
                // child is on the strictly positive side of dot(eye, N) + d.
                Cell::Split {
                    axis,
                    offset,
                    children,
                } => {
                    let [positive, nonpositive] = *children;
                    let child = if eye[*axis] + *offset > 0. {
                        positive
                    } else {
                        nonpositive
                    };
                    cell = &self.cells[child];
                }
            }
        }
    }

    /// Visit slot-2 IDs whose branch is potentially visible and whose own box
    /// passes `accepts`. The callback's ID is the authored placement index.
    pub fn visit_ornaments(
        &self,
        eye: [f32; 3],
        use_pvs: bool,
        mut accepts: impl FnMut(Bounds, bool) -> bool,
        mut visit: impl FnMut(u32),
    ) {
        if self.nodes.is_empty() {
            return;
        }
        let visible = if use_pvs { self.bitmap(eye) } else { None };
        let mut stack = vec![0];
        while let Some(index) = stack.pop() {
            let node = &self.nodes[index];
            let bit = node.bitmap_bit;
            if visible.is_some_and(|bits| bits[bit / 8] & (1 << (bit % 8)) == 0) {
                continue;
            }
            if !accepts(node.bounds, false) {
                continue;
            }
            for &id in &node.ornaments {
                if accepts(self.boxes[usize::from(id)], true) {
                    visit(u32::from(id));
                }
            }
            stack.extend(node.children.into_iter().rev().flatten());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ornament_visibility_uses_signed_split_planes_and_saved_bit_indices() {
        let bounds = Bounds {
            min: [-20.; 3],
            max: [20.; 3],
        };
        let visibility = Visibility {
            cells: vec![
                Cell::Split {
                    axis: 0,
                    offset: -3.,
                    children: [1, 2],
                },
                Cell::Leaf(0..1),
                Cell::Leaf(1..2),
            ],
            nodes: vec![
                Node {
                    bounds,
                    ornaments: vec![],
                    children: [Some(1), Some(2)],
                    bitmap_bit: 1,
                },
                Node {
                    bounds,
                    ornaments: vec![0],
                    children: [None, None],
                    bitmap_bit: 2,
                },
                Node {
                    bounds,
                    ornaments: vec![1],
                    children: [None, None],
                    bitmap_bit: 0,
                },
            ],
            boxes: vec![bounds; 2],
            payload: vec![0b110, 0b011],
        };
        let query = |x, use_pvs| {
            let mut ids = Vec::new();
            visibility.visit_ornaments([x, 0., 0.], use_pvs, |_, _| true, |id| ids.push(id));
            ids
        };
        assert_eq!(query(4., true), [0]);
        assert_eq!(query(3., true), [1]);
        assert_eq!(query(2., true), [1]);
        assert_eq!(query(4., false), [0, 1]);
    }
}
