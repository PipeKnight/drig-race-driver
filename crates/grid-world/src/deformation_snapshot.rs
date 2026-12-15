//! The career deformation snapshot (FIDELITY_BACKLOG row 144,
//! docs/CAREER_DAMAGE_CARRY.md).
//!
//! At a race end `race_history_record_race` 0x60F950 packs the player's
//! deformation body with `deformation_snapshot_pack` 0x98A5E0 into the
//! owned car's vehicle history item (+0x68, valid flag +0x394) [D]. When the
//! next race loads its cars, `car_apply_damage_snapshot` 0x63D380 restores it
//! with `deformation_snapshot_unpack` 0x9A73D0 [D]. The snapshot holds only
//! node positions (4 bits per axis), the node's fourth float (2 bits) and node
//! health (2 bits); the damage and detachment model itself is unchanged.
//!
//! Both functions take the deformation descriptor as words, indexed with the
//! original's descriptor offsets (vehicle +0x2300 in the port).

/// Bytes in a snapshot (0x98A5E0 clears 0x32C bytes) [D].
pub const BYTES: usize = 0x32c;
/// Node records the descriptor holds (stride 0x50 from +0x2580) [D].
const NODES: usize = 400;
const POSITIONS: usize = 0x2580;
const NODE_STRIDE: usize = 0x50;
/// The rest position follows the position in each node record [D].
const REST: usize = 0x10;
const NODE_BYTES: usize = 0xa280;
const DIMENSIONS: usize = 0xa414;
/// Set by 0x9A73D0 after a restore [D].
const RESTORED: usize = 0xa4b1;
const DIRTY: usize = 0xa4f0;

/// A packed deformation snapshot.
pub type Snapshot = [u8; BYTES];

fn f(d: &[u32], at: usize) -> f32 {
    f32::from_bits(d[at / 4])
}
fn byte(d: &[u32], at: usize) -> u8 {
    (d[at / 4] >> (at % 4 * 8)) as u8
}
fn set_byte(d: &mut [u32], at: usize, value: u8) {
    let shift = at % 4 * 8;
    d[at / 4] = (d[at / 4] & !(255 << shift)) | (u32::from(value) << shift);
}

/// The node count, `dims x · y · z` (+0xA414..+0xA41C), at most 400.
fn node_count(d: &[u32]) -> usize {
    let n = (0..3).fold(1i64, |n, i| n * i64::from(d[DIMENSIONS / 4 + i] as i32));
    n.clamp(0, NODES as i64) as usize
}

/// `deformation_snapshot_pack` 0x98A5E0 [D]: per axis the largest
/// |position − rest| over all 400 nodes (at least 0.0001), then per node two
/// bytes: `qx << 4 | qy`, and `(qz · 4 + round(w · 3)) · 4 + round(health · 3/255)`
/// with `q = round(|v| / scale · 7) · sign + 8`.
pub fn pack(d: &[u32]) -> Snapshot {
    let mut out = [0; BYTES];
    let mut scale = [0.0001f32; 3];
    for i in 0..NODES {
        let at = POSITIONS + i * NODE_STRIDE;
        for (axis, s) in scale.iter_mut().enumerate() {
            let v = (f(d, at + axis * 4) - f(d, at + REST + axis * 4)).abs();
            if v > *s {
                *s = v;
            }
        }
    }
    for (axis, s) in scale.iter().enumerate() {
        out[axis * 4..axis * 4 + 4].copy_from_slice(&s.to_le_bytes());
    }
    for i in 0..node_count(d) {
        let at = POSITIONS + i * NODE_STRIDE;
        let q: [u8; 3] = std::array::from_fn(|axis| {
            let v = (f(d, at + axis * 4) - f(d, at + REST + axis * 4)) / scale[axis];
            let sign = if v >= 0. { 1 } else { -1 };
            (((sign as f32 * v * 7. + 0.5) as i32) * sign + 8) as u8
        });
        let w = (f(d, at + 12) * 3. + 0.5) as i32 as u8;
        let health = (f32::from(byte(d, NODE_BYTES + i)) * 0.011_764_706 + 0.5) as i32 as u8;
        out[0xc + i * 2] = q[0].wrapping_mul(16).wrapping_add(q[1]);
        out[0xd + i * 2] = w.wrapping_add(q[2].wrapping_mul(4)).wrapping_mul(4).wrapping_add(health);
    }
    out
}

/// `deformation_snapshot_unpack` 0x9A73D0 [D]: `position = (nibble − 8) ·
/// scale / 7 + rest`, `w = ((b1 >> 2) & 3) / 3`, `health = (b1 & 3) · 255 / 3`;
/// then sets +0xA4B1 and +0xA4F0.
pub fn unpack(d: &mut [u32], snapshot: &Snapshot) {
    let scale: [f32; 3] =
        std::array::from_fn(|axis| f32::from_le_bytes(snapshot[axis * 4..axis * 4 + 4].try_into().unwrap()));
    for i in 0..node_count(d) {
        let at = POSITIONS + i * NODE_STRIDE;
        let (b0, b1) = (snapshot[0xc + i * 2], snapshot[0xd + i * 2]);
        let nibbles = [b0 >> 4, b0 & 15, b1 >> 4];
        for (axis, n) in nibbles.into_iter().enumerate() {
            let rest = f(d, at + REST + axis * 4);
            let v = (i32::from(n) - 8) as f32 * scale[axis] * 0.142_857_15 + rest;
            d[(at + axis * 4) / 4] = v.to_bits();
        }
        d[(at + 12) / 4] = (f32::from(b1 >> 2 & 3) * 0.333_333_34).to_bits();
        set_byte(d, NODE_BYTES + i, (u32::from(b1 & 3) * 255 / 3) as u8);
    }
    set_byte(d, RESTORED, 1);
    set_byte(d, DIRTY, 1);
}

#[cfg(test)]
mod tests {
    use super::*;

    const DESCRIPTOR_WORDS: usize = DIRTY / 4 + 2;

    fn body(dims: [u32; 3]) -> Vec<u32> {
        let mut d = vec![0u32; DESCRIPTOR_WORDS];
        for (i, v) in dims.into_iter().enumerate() {
            d[DIMENSIONS / 4 + i] = v;
        }
        for i in 0..NODES {
            let at = POSITIONS + i * NODE_STRIDE;
            let rest = [i as f32 * 0.1, 1. - i as f32 * 0.01, 0.5, 1.];
            for (j, v) in rest.into_iter().enumerate() {
                d[(at + REST) / 4 + j] = v.to_bits();
                d[at / 4 + j] = v.to_bits();
            }
            set_byte(&mut d, NODE_BYTES + i, 255);
        }
        d
    }

    #[test]
    fn a_pristine_body_packs_to_centred_nibbles_and_full_health() {
        let d = body([10, 5, 8]);
        let s = pack(&d);
        assert_eq!(f32::from_le_bytes(s[0..4].try_into().unwrap()), 0.0001);
        // q = 8 on every axis, w = 1 → 3, health 255 → 3.
        assert!((0..400).all(|i| s[0xc + i * 2] == 0x88 && s[0xd + i * 2] == (8 * 4 + 3) * 4 + 3));
        let mut restored = d.clone();
        unpack(&mut restored, &s);
        for i in 0..400 {
            let at = (POSITIONS + i * NODE_STRIDE) / 4;
            assert_eq!(restored[at..at + 3], d[at..at + 3]);
        }
        assert_eq!((byte(&restored, RESTORED), byte(&restored, DIRTY)), (1, 1));
    }

    #[test]
    fn a_dent_round_trips_to_a_seventh_of_the_largest_offset() {
        let mut d = body([10, 5, 8]);
        let at = POSITIONS + 37 * NODE_STRIDE;
        // Node 37 pushed −0.2 in x and +0.06 in z; node 38 +0.03 in x.
        d[at / 4] = (f(&d, at) - 0.2).to_bits();
        d[(at + 8) / 4] = (f(&d, at + 8) + 0.06).to_bits();
        let next = at + NODE_STRIDE;
        d[next / 4] = (f(&d, next) + 0.03).to_bits();
        set_byte(&mut d, NODE_BYTES + 37, 100);
        let s = pack(&d);
        // x: −0.2/0.2·7 → q 1; y untouched → 8; z: +1 · 7 → 15.
        assert_eq!(s[0xc + 37 * 2], 1 << 4 | 8);
        // health 100 · 3/255 = 1.18 → 1.
        assert_eq!(s[0xd + 37 * 2], (15 * 4 + 3) * 4 + 1);
        // 0.03/0.2·7 = 1.05 → 1 → q 9.
        assert_eq!(s[0xc + 38 * 2] >> 4, 9);
        let mut restored = body([10, 5, 8]);
        unpack(&mut restored, &s);
        let dx = f(&restored, at) - f(&restored, at + REST);
        let dz = f(&restored, at + 8) - f(&restored, at + REST + 8);
        assert!((dx + 0.2).abs() < 1e-5 && (dz - 0.06).abs() < 1e-5, "{dx} {dz}");
        assert!((f(&restored, next) - f(&restored, next + REST) - 0.2 / 7.).abs() < 1e-5);
        assert_eq!(byte(&restored, NODE_BYTES + 37), 85);
        assert_eq!(byte(&restored, NODE_BYTES + 36), 255);
    }

    #[test]
    fn only_the_grid_nodes_are_packed_and_restored() {
        let mut d = body([2, 2, 2]);
        let at = POSITIONS + 9 * NODE_STRIDE;
        d[at / 4] = (f(&d, at) + 0.5).to_bits();
        let s = pack(&d);
        // Node 9 is outside the 8-node grid: it sets the scale but is not packed.
        assert!((f32::from_le_bytes(s[0..4].try_into().unwrap()) - 0.5).abs() < 1e-6);
        assert!(s[0xc + 8 * 2..].iter().all(|b| *b == 0));
        let mut restored = body([2, 2, 2]);
        unpack(&mut restored, &s);
        assert_eq!(f(&restored, at), f(&body([2, 2, 2]), at));
    }
}
