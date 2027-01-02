//! Original horizontal segment/rectangle rejection policy and cached plane.
use crate::Error;

#[derive(Clone, Copy, Debug, Default)]
pub struct Cache {
    pub plane: u8,
}
impl Cache {
    /// X/Z vectors; displacement is the finite segment, half_extents are positive.
    pub fn intersects(
        &mut self,
        start: [f32; 2],
        displacement: [f32; 2],
        center: [f32; 2],
        half_extents: [f32; 2],
    ) -> Result<bool, Error> {
        if self.plane > 3
            || start
                .into_iter()
                .chain(displacement)
                .chain(center)
                .chain(half_extents)
                .any(|v| !v.is_finite())
            || half_extents.into_iter().any(|v| v < 0.)
        {
            return Err(Error("invalid rectangle-cull input"));
        }
        let origin: [f32; 2] = std::array::from_fn(|i| start[i] - center[i]);
        if origin.into_iter().any(|v| !v.is_finite()) {
            return Err(Error("rectangle-cull origin overflow"));
        }
        Ok(self.crosses(start, displacement, center, half_extents))
    }

    /// [`Self::intersects`] for a caller that knows its input is finite and
    /// far from overflow: a wheel's ray meets dozens of rectangles.
    pub(crate) fn crosses(
        &mut self,
        start: [f32; 2],
        displacement: [f32; 2],
        center: [f32; 2],
        half_extents: [f32; 2],
    ) -> bool {
        let origin: [f32; 2] = std::array::from_fn(|i| start[i] - center[i]);
        let mut near = 0.;
        let mut far = 1.;
        let mut plane = self.plane;
        let mut sign = if plane & 1 != 0 { -1. } else { 1. };
        for _ in 0..4 {
            let axis = (plane >> 1) as usize;
            let delta = displacement[axis] * sign;
            let boundary = -(origin[axis] * sign) - half_extents[axis];
            let reject = if delta <= 0. {
                if delta >= 0. {
                    boundary > 0.
                } else if delta * near < boundary {
                    true
                } else {
                    if delta * far < boundary {
                        far = boundary / delta;
                    }
                    false
                }
            } else if delta * far < boundary {
                true
            } else {
                if delta * near < boundary {
                    near = boundary / delta;
                }
                false
            };
            if reject {
                self.plane = plane;
                return false;
            }
            plane = (plane + 1) & 3;
            sign *= -1.;
        }
        true
    }

    /// [`Self::crosses`] for the four quarters of a rectangle, one after the
    /// other: the two near centres of each axis, in X also the second of each
    /// pair. A wheel's ray hardly moves sideways, so both its ends lie on the
    /// same side of nearly every edge. Such an edge rejects, or passes without
    /// a cut, wherever the walk round the edges began; the first rejecting edge
    /// from there on is the one to keep.
    pub(crate) fn quarters(
        &mut self,
        start: [f32; 2],
        displacement: [f32; 2],
        centers: [[f32; 2]; 2],
        half_extents: [f32; 2],
    ) -> [bool; 4] {
        // Per axis and centre one bit per edge: the whole segment is beyond
        // it; the edge may cut the segment.
        let (mut beyond, mut cut) = ([[0u8; 2]; 2], [[0u8; 2]; 2]);
        for axis in 0..2 {
            let along = displacement[axis];
            for side in 0..2 {
                let origin = start[axis] - centers[axis][side];
                for (bit, sign) in [(0, 1f32), (1, -1.)] {
                    let delta = along * sign;
                    let boundary = -(origin * sign) - half_extents[axis];
                    let out = boundary > delta.max(0.);
                    beyond[axis][side] |= u8::from(out) << (2 * axis + bit);
                    cut[axis][side] |= u8::from(!out & (boundary > delta.min(0.))) << (2 * axis + bit);
                }
            }
        }
        std::array::from_fn(|i| {
            let (x, z) = (i & 1, i >> 1);
            if cut[0][x] | cut[1][z] != 0 {
                return self.crosses(start, displacement, [centers[0][x], centers[1][z]], half_extents);
            }
            let out = beyond[0][x] | beyond[1][z];
            if out != 0 {
                let from_plane = (out | out << 4) >> self.plane;
                self.plane = (self.plane + from_plane.trailing_zeros() as u8) & 3;
            }
            out == 0
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn boundary_parallel_and_rejection_cache() {
        let mut cache = Cache::default();
        assert!(
            cache
                .intersects([1., 0.], [0., 1.], [0., 0.], [1., 1.])
                .unwrap()
        );
        assert_eq!(cache.plane, 0);
        assert!(
            !cache
                .intersects([2., 0.], [0., 1.], [0., 0.], [1., 1.])
                .unwrap()
        );
        assert_eq!(cache.plane, 1);
        assert!(
            !cache
                .intersects([-2., 0.], [0., 1.], [0., 0.], [1., 1.])
                .unwrap()
        );
        assert_eq!(cache.plane, 0);
        assert!(
            cache
                .intersects([-2., 0.], [4., 0.], [0., 0.], [1., 1.])
                .unwrap()
        );
        assert_eq!(cache.plane, 0);
    }
    /// Segments from a hair to several rectangles long, many with ends and
    /// edges on the same coordinate: the same answers and the same kept edge
    /// as with one rectangle after the other.
    #[test]
    fn quarters_answer_as_four_rectangles_in_turn() {
        let mut state = 7u32;
        let mut random = move || {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            state >> 8
        };
        let (mut kept, mut seen, mut cuts) = (Cache::default(), [0; 16], 0);
        for i in 0..400_000u32 {
            let mut at = |step: f32, n: u32| (random() % (2 * n + 1)) as f32 * step - step * n as f32;
            let size = [1e-3, 0.25, 2., 9.][i as usize % 4];
            let snap = if i % 3 == 0 { 0.5 } else { 0.0137 };
            let start = [at(snap, 24), at(snap, 24)];
            let along = [at(size / 8., 8), at(size / 8., 8)];
            let half = [1. + at(0.25, 3), 1. + at(0.25, 3)];
            let centers = [[at(snap, 8) - half[0], at(snap, 8) + half[0]], [at(snap, 8) + half[1], at(snap, 8) - half[1]]];
            let mut each = kept;
            let expected = std::array::from_fn(|i| each.crosses(start, along, [centers[0][i & 1], centers[1][i >> 1]], half));
            assert_eq!(kept.quarters(start, along, centers, half), expected, "{start:?} {along:?} {centers:?} {half:?}");
            assert_eq!(kept.plane, each.plane, "{start:?} {along:?} {centers:?} {half:?}");
            seen[expected.iter().enumerate().map(|(i, &e)| usize::from(e) << i).sum::<usize>()] += 1;
            cuts += usize::from(size > 1.);
        }
        assert!(seen[0] > 1000 && [1, 2, 4, 8, 3, 12, 15].iter().all(|&i| seen[i] > 100) && cuts > 1000, "{seen:?}");
    }
    #[test]
    fn corner_touch_zero_segment_and_invalid_bounds() {
        let mut cache = Cache { plane: 3 };
        assert!(
            cache
                .intersects([-2., 0.], [2., 2.], [0., 0.], [1., 1.])
                .unwrap()
        );
        assert!(
            cache
                .intersects([0., 0.], [0., -0.], [0., 0.], [0., 0.])
                .unwrap()
        );
        assert!(
            cache
                .intersects([0., 0.], [0., 0.], [0., 0.], [-1., 1.])
                .is_err()
        );
    }
}
