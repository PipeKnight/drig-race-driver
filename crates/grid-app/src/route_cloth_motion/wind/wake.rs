//! Short-lived local air flow behind physical vehicles. The field is stepped
//! once per presentation, independently of visibility and the number of queries.
//! See docs/SOURCE_VEGETATION.md, Vehicle wake exposure.

use bevy::math::{IVec2, Vec2, Vec3, Vec3Swizzles};

const HISTORY: usize = 10;
const PERIOD: f32 = 0.1;
const MIN_SPEED_SQUARED: f32 = 100.;

pub(crate) struct Grid {
    origin: Vec2,
    size: IVec2,
    inverse_cell: f32,
    limit: usize,
}

impl Grid {
    pub(crate) fn new(origin: Vec2, end: Vec2, cell: f32, limit: f32) -> Option<Self> {
        let size = (end - origin) / cell;
        if !origin.is_finite()
            || !size.is_finite()
            || size.min_element() <= 0.
            || size.max_element() >= i32::MAX as f32
            || cell <= 0.
            || !(0.0..=256.0).contains(&limit)
            || limit.fract() != 0.
        {
            return None;
        }
        Some(Self {
            origin,
            size: size.as_ivec2() + IVec2::ONE,
            inverse_cell: cell.recip(),
            limit: limit as usize,
        })
    }

    fn cell(&self, position: Vec3) -> IVec2 {
        ((position.xz() - self.origin) * self.inverse_cell).as_ivec2()
    }
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Body {
    pub(crate) position: Vec3,
    pub(crate) velocity: Vec3,
}

impl Body {
    fn valid(self) -> bool {
        self.position.is_finite() && self.velocity.length_squared().is_finite()
    }
}

#[derive(Clone, Copy, Default)]
struct Sample {
    body: Body,
    life: f32,
    expansion: f32,
    inner: f32,
    outer: f32,
}

impl Sample {
    fn age(&mut self, dt: f32) {
        self.life = (self.life - dt).max(0.);
        let age = 1. - self.life;
        self.outer = 3. + 9. * age;
        let inner = (1. + 8. * age).min(2. + 6. * age);
        self.expansion = (inner - self.inner) / dt;
        self.inner = inner;
    }

    fn velocity(&self, offset: Vec3, vortex: impl FnOnce() -> Vec3) -> Vec3 {
        let r = offset.length();
        if r >= self.outer || self.life <= 0. {
            return Vec3::ZERO;
        }
        let v = self.body.velocity;
        let edge = (v + offset.normalize_or_zero() * self.expansion) * 0.5;
        let flow = if r >= self.inner {
            edge * ((self.outer - r) / (self.outer - self.inner)).powf(0.3)
        } else {
            let axis = v.normalize_or_zero();
            let cell = vortex();
            let opposed = cell - axis * (2. * cell.dot(axis).max(0.));
            let core = v + opposed * (0.5 * v.length());
            core.lerp(edge, (r / self.inner).powi(3))
        };
        flow * self.life.powf(0.6)
    }
}

#[derive(Clone)]
struct Trail {
    car: Option<usize>,
    head: Vec3,
    elapsed: f32,
    samples: [Sample; HISTORY],
    count: usize,
    min: Vec3,
    max: Vec3,
    cell: Option<IVec2>,
}

impl Trail {
    fn new(index: usize, position: Vec3) -> Self {
        Self {
            car: Some(index),
            head: position,
            elapsed: PERIOD,
            samples: [Sample::default(); HISTORY],
            count: 0,
            min: Vec3::ZERO,
            max: Vec3::ZERO,
            cell: None,
        }
    }

    fn advance(&mut self, grid: &Grid, bodies: &[Body], dt: f32) -> bool {
        let body = self.car.and_then(|i| bodies.get(i)).filter(|b| b.valid());
        if let Some(&body) = body {
            self.head = body.position;
            self.elapsed += dt;
            if self.elapsed > PERIOD {
                // At most one observation per frame, even after a hitch.
                while self.elapsed > PERIOD {
                    self.elapsed -= PERIOD;
                }
                if self.count == HISTORY {
                    self.samples.rotate_left(1);
                } else {
                    self.count += 1;
                }
                self.samples[self.count - 1] = Sample {
                    body,
                    life: 1.,
                    inner: 1.,
                    ..Default::default()
                };
                if body.velocity.length_squared() < MIN_SPEED_SQUARED {
                    self.car = None;
                }
            }
        } else {
            self.car = None;
        }
        self.min = Vec3::INFINITY;
        self.max = Vec3::NEG_INFINITY;
        for sample in &mut self.samples[..self.count] {
            sample.age(dt);
            if sample.life > 0. {
                let radius = Vec3::splat(sample.outer);
                self.min = self.min.min(sample.body.position - radius);
                self.max = self.max.max(sample.body.position + radius);
            }
        }
        if !self.min.is_finite() {
            return false;
        }
        let cell = grid.cell((self.min + self.max) * 0.5);
        self.cell = (cell.cmpge(IVec2::ZERO).all() && cell.cmplt(grid.size).all()).then_some(cell);
        true
    }

    fn velocity(&self, point: Vec3, vortex: impl FnOnce() -> Vec3) -> Vec3 {
        // Walk from the oldest point. The start of the first crossing owns
        // the entire segment's velocity, radii and lifetime (0x7E19C0).
        let samples = &self.samples[..self.count];
        for (i, sample) in samples.iter().enumerate() {
            let end = match samples.get(i + 1) {
                Some(next) => next.body.position,
                None if self.car.is_some() => self.head,
                None => break,
            };
            let axis = end - sample.body.position;
            let relative = point - sample.body.position;
            let along = relative.dot(axis);
            if along <= 0. {
                return if i > 1 {
                    sample.velocity(relative, vortex)
                } else {
                    Vec3::ZERO
                };
            }
            let length_squared = axis.length_squared();
            if along < length_squared {
                return sample.velocity(relative - axis * (along / length_squared), vortex);
            }
        }
        Vec3::ZERO
    }
}

pub(crate) struct Wakes {
    grid: Grid,
    current: Vec<Trail>,
    previous: Vec<Trail>,
}

impl Wakes {
    pub(crate) fn new(grid: Grid) -> Self {
        Self {
            grid,
            current: Vec::new(),
            previous: Vec::new(),
        }
    }

    pub(crate) fn clear(&mut self) {
        self.current.clear();
        self.previous.clear();
    }

    #[cfg(test)]
    pub(crate) fn history(&self) -> impl Iterator<Item = (Vec3, f32)> + '_ {
        self.current
            .iter()
            .flat_map(|t| &t.samples[..t.count])
            .map(|s| (s.body.position, s.life))
    }

    pub(crate) fn advance(&mut self, bodies: &[Body], dt: f32) {
        if !dt.is_finite() || dt <= 0. {
            return;
        }
        if dt >= 1. {
            self.clear();
        }
        self.previous.clone_from(&self.current);
        self.current
            .retain_mut(|trail| trail.advance(&self.grid, bodies, dt));
        // Admission follows the update. A detached trail still owns its slot.
        for (index, body) in bodies.iter().enumerate() {
            if self.current.len() >= self.grid.limit {
                break;
            }
            if body.valid()
                && body.velocity.length_squared() >= MIN_SPEED_SQUARED
                && !self.current.iter().any(|t| t.car == Some(index))
            {
                self.current.push(Trail::new(index, body.position));
            }
        }
    }

    pub(crate) fn velocity(&self, point: Vec3, previous: bool, vortex: impl Fn() -> Vec3) -> Vec3 {
        let trails = if previous {
            &self.previous
        } else {
            &self.current
        };
        let mut sum = Vec3::ZERO;
        let cell = self.grid.cell(point);
        for trail in trails {
            if point.cmpge(trail.min).all()
                && point.cmple(trail.max).all()
                && trail
                    .cell
                    .is_some_and(|c| c.x.abs_diff(cell.x) <= 1 && c.y.abs_diff(cell.y) <= 1)
            {
                sum += trail.velocity(point, &vortex);
            }
        }
        sum
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pool(limit: f32) -> Wakes {
        Wakes::new(Grid::new(Vec2::splat(-100.), Vec2::splat(100.), 50., limit).unwrap())
    }

    fn car(x: f32, speed: f32) -> Body {
        Body {
            position: Vec3::X * x,
            velocity: Vec3::X * speed,
        }
    }

    #[test]
    fn a_pass_reaches_the_high_query_late_and_leaves_the_other_side_still() {
        let mut wakes = pool(1.);
        let point = Vec3::new(1.5, 4., 0.);
        for i in 0..=3 {
            wakes.advance(&[car(i as f32, 20.)], 0.05);
        }
        // The point is 4 m above the segment, not on its centreline.
        // The start sample is 0.15 s old, versus 0.10 s for cloth.
        assert_eq!(wakes.velocity(point, true, || Vec3::ZERO), Vec3::ZERO);
        let expected = Vec3::new(10., 4., 0.) * (0.35_f32 / 2.15).powf(0.3) * 0.85_f32.powf(0.6);
        let now = wakes.velocity(point, false, || Vec3::ZERO);
        assert!(now.distance(expected) < 1e-4);
        assert_eq!(wakes.velocity(point * 4., false, || Vec3::X), Vec3::ZERO);
        wakes.advance(&[car(4., 20.)], 0.05);
        assert_eq!(wakes.velocity(point, true, || Vec3::ZERO), now);
        for i in 5..=26 {
            wakes.advance(&[car(i as f32, 20.)], 0.05);
        }
        assert_eq!(wakes.velocity(point, false, || Vec3::ZERO), Vec3::ZERO);
    }

    #[test]
    fn core_reflects_a_following_eddy_and_overlapping_trails_add() {
        let mut wakes = pool(2.);
        for i in 0..=3 {
            wakes.advance(&[car(i as f32, 20.); 2], 0.05);
        }
        let point = Vec3::X * 1.5;
        let v = wakes.velocity(point, false, || Vec3::X);
        assert_eq!(v, wakes.velocity(point, false, || -Vec3::X));
        assert!(v.distance(Vec3::X * 20. * 0.85_f32.powf(0.6)) < 1e-4);
        wakes.clear();
        assert_eq!(wakes.velocity(point, true, || Vec3::X), Vec3::ZERO);
        assert_eq!(wakes.velocity(point, false, || Vec3::X), Vec3::ZERO);
    }

    #[test]
    fn slow_car_detaches_but_its_trail_keeps_the_slot_until_expiry() {
        let mut wakes = pool(1.);
        wakes.advance(&[car(0., 9.99), car(1., 10.), car(2., 30.)], 0.016);
        assert_eq!(wakes.current[0].car, Some(1));
        assert_eq!(wakes.current[0].count, 0);
        let cars = [car(1., 21.), car(2., 9.), car(3., 30.)];
        wakes.advance(&cars, 0.22);
        assert_eq!(wakes.current[0].count, 1);
        assert_eq!(wakes.current[0].car, None);
        wakes.advance(&cars, 0.7);
        assert_eq!(wakes.current[0].car, None);
        wakes.advance(&cars, 0.09);
        assert_eq!(wakes.current[0].car, Some(0));
    }
}
