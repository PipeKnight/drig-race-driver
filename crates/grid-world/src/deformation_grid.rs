//! Ordered position sampling from the supplied regular deformation descriptor.
use crate::Error;

#[derive(Clone, Copy)]
pub struct Grid<'a> {
    pub dimensions: [usize; 3],
    pub spacing: f32,
    pub minimum: [f32; 4],
    /// First four lanes of each descriptor-relative80-byte node, X fastest.
    pub positions: &'a [[f32; 4]],
}
/// Immutable validated node view for many queries against the same owned grid.
/// The borrowed positions cannot change while this sampler is used.
pub struct Sampler<'a> {
    grid: Grid<'a>,
}
/// A point located in a layout ([`Sampler::locate`]).
#[derive(Clone, Copy)]
pub struct Location {
    point: [f32; 4],
    clamped: [f32; 4],
    cell: [usize; 3],
    fraction: [f32; 3],
}

impl Grid<'_> {
    pub fn prepare(&self) -> Result<Sampler<'_>, Error> {
        self.check_layout()?;
        if self.positions.len() != self.dimensions.iter().product::<usize>()
            || self.positions.iter().flatten().any(|v| !v.is_finite())
        {
            return Err(Error("invalid deformation grid input"));
        }
        Ok(Sampler { grid: *self })
    }
    /// [`Self::prepare`] of a grid that passed it before and has not changed
    /// since: the nodes are not looked through again.
    pub fn prepared(&self) -> Sampler<'_> {
        Sampler { grid: *self }
    }
    pub fn sample(&self, point: [f32; 4]) -> Result<[f32; 4], Error> {
        self.prepare()?.sample(point)
    }
    /// [`Self::sample`] of a lattice that stays where it is: `node` reads the
    /// position with an index, and `positions` is not used. Only the eight
    /// nodes around the point are read and checked.
    pub fn sample_nodes(
        &self,
        point: [f32; 4],
        node: impl Fn(usize) -> [f32; 4],
    ) -> Result<[f32; 4], Error> {
        self.check_layout()?;
        let location = Sampler { grid: *self }.locate(point)?;
        interpolate(self.dimensions, &location, node)
    }
    fn check_layout(&self) -> Result<(), Error> {
        if self.dimensions.iter().any(|d| !(2..=16).contains(d))
            || self.dimensions.iter().product::<usize>() > 400
            || !self.spacing.is_finite()
            || self.spacing <= 0.
            || self.minimum.iter().any(|v| !v.is_finite())
        {
            return Err(Error("invalid deformation grid input"));
        }
        Ok(())
    }
}
/// The lattice's displacement at `location`, added to its point.
#[inline]
fn interpolate(
    dimensions: [usize; 3],
    location: &Location,
    node: impl Fn(usize) -> [f32; 4],
) -> Result<[f32; 4], Error> {
    let Location { point, clamped, cell, fraction } = *location;
    if cell.iter().zip(dimensions).any(|(&c, d)| c + 1 >= d) {
        return Err(Error("deformation cell outside bounded grid"));
    }
    let node = |x, y, z| node(x + dimensions[0] * (y + dimensions[1] * z));
    let blend = |a: [f32; 4], b: [f32; 4], t: f32| -> [f32; 4] {
        std::array::from_fn(|i| t * (b[i] - a[i]) + a[i])
    };
    let plane = |z| {
        blend(
            blend(node(cell[0], cell[1], z), node(cell[0] + 1, cell[1], z), fraction[0]),
            blend(node(cell[0], cell[1] + 1, z), node(cell[0] + 1, cell[1] + 1, z), fraction[0]),
            fraction[1],
        )
    };
    let interpolated = blend(plane(cell[2]), plane(cell[2] + 1), fraction[2]);
    let result = std::array::from_fn(|i| (interpolated[i] - clamped[i]) + point[i]);
    if !result.iter().fold(true, |ok, v: &f32| ok & v.is_finite()) {
        return Err(Error("nonfinite deformation grid result"));
    }
    Ok(result)
}
impl Sampler<'_> {
    /// Where `point` samples: the work of [`Self::sample`] that depends on
    /// the layout alone (dimensions, spacing, minimum), so it holds for every
    /// lattice of that layout; [`Self::sample_at`] finishes it.
    pub fn locate(&self, point: [f32; 4]) -> Result<Location, Error> {
        if point.iter().any(|v| !v.is_finite()) {
            return Err(Error("invalid deformation grid input"));
        }
        let grid = &self.grid;
        let mut clamped = point;
        for (axis, value) in clamped.iter_mut().take(3).enumerate() {
            let lower = grid.minimum[axis];
            let upper = ((grid.dimensions[axis] - 1) as f32 - f32::from_bits(0x3a83126f))
                * grid.spacing
                + lower;
            if !upper.is_finite() || upper <= lower {
                return Err(Error("collapsed deformation grid bounds"));
            }
            if *value < lower {
                *value = lower;
            }
            if *value > upper {
                *value = upper;
            }
        }
        let inverse = 1. / grid.spacing;
        let scaled: [f32; 3] = std::array::from_fn(|i| inverse * (clamped[i] - grid.minimum[i]));
        if scaled
            .iter()
            .enumerate()
            .any(|(i, v)| !v.is_finite() || *v < 0. || *v >= (grid.dimensions[i] - 1) as f32)
        {
            return Err(Error("deformation cell outside bounded grid"));
        }
        let cell = scaled.map(|v| v as usize);
        let fraction: [f32; 3] = std::array::from_fn(|i| scaled[i] - cell[i] as f32);
        Ok(Location { point, clamped, cell, fraction })
    }
    pub fn sample(&self, point: [f32; 4]) -> Result<[f32; 4], Error> {
        self.sample_at(&self.locate(point)?)
    }
    /// [`Self::sample`] of a point this layout located.
    #[inline]
    pub fn sample_at(&self, location: &Location) -> Result<[f32; 4], Error> {
        interpolate(self.grid.dimensions, location, |i| self.grid.positions[i])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn identity_grid_restores_query_outside_lookup_bounds() {
        let positions = [
            [0., 0., 0., 1.],
            [1., 0., 0., 1.],
            [0., 1., 0., 1.],
            [1., 1., 0., 1.],
            [0., 0., 1., 1.],
            [1., 0., 1., 1.],
            [0., 1., 1., 1.],
            [1., 1., 1., 1.],
        ];
        let mut grid = Grid {
            dimensions: [2; 3],
            spacing: 1.,
            minimum: [0.; 4],
            positions: &positions,
        };
        assert_eq!(grid.sample([-1., 2., 0.5, 7.]).unwrap(), [-1., 2., 0.5, 1.]);
        grid.spacing = 0.;
        assert!(grid.sample([0.; 4]).is_err());
    }
}
