//! The small wheel fade map uses a different box from the ground AO atlas.
use grid_formats::{
    pssg::Tree,
    scene::{self, AuthoredBounds},
};

/// Only rendered nodes under this bundle contribute. Plain transform nodes
/// include auxiliary points, such as exhaust emitters outside the body.
pub(crate) fn render_bounds(tree: &Tree<'_>, bundle: &[u8]) -> Option<AuthoredBounds> {
    let mut bounds: Option<AuthoredBounds> = None;
    scene::read_authored_bounds_with(tree, |owner, model_box| {
        if tree.name(owner) == b"NODE" {
            return;
        }
        let mut ancestor = Some(owner);
        while let Some(node) = ancestor {
            if tree.name(node) == b"MATRIXPALETTEBUNDLENODE" {
                if tree.string(node, b"id").is_ok_and(|id| id == bundle) {
                    bounds = Some(bounds.map_or(model_box, |other| other.union(model_box)));
                }
                break;
            }
            ancestor = tree.nodes[node].parent;
        }
    })
    .ok()?;
    bounds
}

/// Map the central 85% of the render bounds to the outer texel centres of
/// the 2x4 texture. Both spans are signed in the atlas coordinate system.
pub(super) fn transform(start: [f32; 2], end: [f32; 2]) -> Option<[f32; 4]> {
    let span = std::array::from_fn::<_, 2, _>(|axis| (end[axis] - start[axis]) * 0.85);
    if span.iter().any(|&value| value == 0.0 || !value.is_finite()) {
        return None;
    }
    let scale = [0.5 / span[0], 0.75 / span[1]];
    let centre = [(start[0] + end[0]) * 0.5, (start[1] + end[1]) * 0.5];
    let ts = [
        scale[0],
        scale[1],
        0.5 - centre[0] * scale[0],
        0.5 - centre[1] * scale[1],
    ];
    ts.iter().all(|value| value.is_finite()).then_some(ts)
}

/// The published wheel rows are a packed word, even if the body lattice
/// nodes have not changed. Uninitialised owner storage is not damage.
pub(crate) fn wheel_rows(owner: &[u32]) -> u32 {
    if owner.get(1).is_some_and(|word| word & 0xff == 1)
        && owner
            .get(0xc7ac / 4)
            .is_some_and(|word| (word >> 8) & 0xff == 1)
        && let Some(&bytes) = owner.get(0xcde0 / 4)
    {
        return bytes;
    }
    u32::MAX
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signed_transform_preserves_the_four_corners() {
        let ts = transform([0.75, 0.9], [0.25, 0.1]).unwrap();
        for (u, expected_u) in [(0.7125, 0.25), (0.2875, 0.75)] {
            for (v, expected_v) in [(0.84, 0.125), (0.16, 0.875)] {
                assert!((u * ts[0] + ts[2] - expected_u).abs() < 1e-6);
                assert!((v * ts[1] + ts[3] - expected_v).abs() < 1e-6);
            }
        }
        assert_eq!(transform([0.25, 0.1], [0.25, 0.9]), None);
    }

    #[test]
    fn wheel_rows_require_an_active_owner() {
        let mut owner = vec![0; 0xcde0 / 4 + 1];
        owner[0xcde0 / 4] = u32::from_le_bytes([23, 71, 147, 209]);
        assert_eq!(wheel_rows(&owner), u32::MAX);
        owner[1] = 0x0013_0001;
        assert_eq!(wheel_rows(&owner), u32::MAX);
        owner[0xc7ac / 4] = 1 << 8;
        assert_eq!(wheel_rows(&owner).to_le_bytes(), [23, 71, 147, 209]);
        assert_eq!(wheel_rows(&[]), u32::MAX);
    }
}
