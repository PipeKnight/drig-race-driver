//! Authored base wind and persistent MT vortex generation.
//!
//! The runtime owns scene load events. It samples this immutable field at the
//! scene clock; changing the queried phase never consumes random numbers.

use bevy::math::{Quat, Vec3};
use grid_tools::series::Mt;

pub(crate) mod wake;

const MAX_NOISE_SIDE: usize = 1024;
const MAX_VORTEX_SIDE: usize = 16;

pub(crate) struct Noise {
    side: usize,
    codes: Box<[u8]>,
}

impl Noise {
    pub(crate) fn decode(bytes: &[u8]) -> Result<Self, &'static str> {
        let Some((header, codes)) = bytes.split_at_checked(20) else {
            return Err("short wind noise header");
        };
        let word = |at| u32::from_be_bytes(header[at..at + 4].try_into().expect("checked header"));
        let side = word(4) as usize;
        if header[..4] != [0, 1, 0, 20]
            || word(8) != 8
            || !side.is_power_of_two()
            || side > MAX_NOISE_SIDE
            || codes.len() != side * side
        {
            return Err("invalid authored wind noise grid");
        }
        Ok(Self {
            side,
            codes: codes.into(),
        })
    }

    fn sample(&self, x: f32, z: f32, period: f32) -> f32 {
        let ix = |v| (v * (self.side as f32 / period)) as i32 as usize & (self.side - 1);
        f32::from(self.codes[ix(x) * self.side + ix(z)]) / 255.
    }
}

pub(crate) struct Config {
    pub(crate) direction: Vec3,
    pub(crate) speed: [f32; 2],
    pub(crate) noise_period: f32,
    pub(crate) noise_move_with_wind: f32,
    pub(crate) vortex_side: usize,
    pub(crate) vortex_cell_size: f32,
    pub(crate) vortex_move_with_wind: f32,
    pub(crate) vortex_speed: [f32; 2],
    pub(crate) turbulence: f32,
}

impl Config {
    fn validate(&self) -> Result<(), &'static str> {
        if !self.direction.is_finite()
            || self.direction.normalize_or_zero() == Vec3::ZERO
            || !(1..=MAX_VORTEX_SIDE).contains(&self.vortex_side)
            || [
                self.noise_period,
                self.vortex_cell_size,
                self.vortex_cell_size * self.vortex_side as f32,
            ]
            .iter()
            .any(|value| !value.is_finite() || *value <= 0.)
            || [
                self.noise_move_with_wind,
                self.vortex_move_with_wind,
                self.turbulence,
            ]
            .iter()
            .any(|value| !value.is_finite() || *value < 0.)
            || [self.speed, self.vortex_speed]
                .iter()
                .any(|&[low, high]| !low.is_finite() || !high.is_finite() || low < 0. || high < low)
        {
            return Err("invalid authored wind field");
        }
        Ok(())
    }
}

struct Cell {
    axis: Vec3,
    initial_direction: Vec3,
    radians_per_second: f32,
}

/// One stream per host session. Keep it across relevant scene activations.
pub(crate) struct Sequence(Mt);

impl Default for Sequence {
    fn default() -> Self {
        Self(Mt::new(0))
    }
}

impl Sequence {
    /// Call once for each committed wind-scene load, after all fallible parsing.
    pub(crate) fn initialize(
        &mut self,
        mut config: Config,
        noise: Noise,
    ) -> Result<Field, &'static str> {
        config.validate()?;
        config.direction = config.direction.normalize_or_zero();
        let random = &mut self.0;
        let mut cells = Vec::new();
        let count = config.vortex_side.pow(3);
        cells
            .try_reserve_exact(count)
            .map_err(|_| "cannot allocate vortex field")?;
        let uniform = |word| f64::from(word) / 4_294_967_296.;
        for _ in 0..count {
            let mut component = || (2. * uniform(random.next_u32()) - 1.) as f32;
            let axis = Vec3::new(component(), component(), component()).normalize_or_zero();
            cells.push(Cell {
                axis,
                initial_direction: axis.cross(Vec3::Y).normalize_or_zero(),
                radians_per_second: 0.,
            });
        }
        let [min, max] = config.vortex_speed;
        for cell in &mut cells {
            let speed = f64::from(min) + uniform(random.next_u32()) * f64::from(max - min);
            // Upper exclusive. Even this one-valued range consumes a word.
            let sign = random.range(0, 1);
            debug_assert_eq!(sign, 0);
            cell.radians_per_second = -(speed as f32);
        }
        Ok(Field {
            config,
            noise,
            cells,
        })
    }
}

pub(crate) struct Field {
    config: Config,
    noise: Noise,
    cells: Vec<Cell>,
}

impl Field {
    /// Sample ambient and vortex terms for one group head. Vehicle wakes are separate.
    pub(crate) fn sample(&self, point: Vec3, elapsed: f64) -> Vec3 {
        self.velocity(point, elapsed, 1.5)
    }

    /// Tree drag uses unamplified ambient flow, with the same vortex as cloth.
    pub(crate) fn foliage(&self, point: Vec3, elapsed: f64) -> Vec3 {
        self.velocity(point, elapsed, 1.)
    }

    pub(crate) fn velocity(&self, point: Vec3, elapsed: f64, ambient: f32) -> Vec3 {
        let config = &self.config;
        let span = config.vortex_cell_size * config.vortex_side as f32;
        let direction = config.direction;
        let [min, max] = config.speed;
        let offset = |along: f32, move_with_wind: f32, period: f32| {
            (-f64::from(along) * f64::from(max) * f64::from(move_with_wind) * elapsed)
                .rem_euclid(f64::from(period)) as f32
        };
        let noise_x = offset(
            direction.x,
            config.noise_move_with_wind,
            config.noise_period,
        );
        let noise_z = offset(
            direction.z,
            config.noise_move_with_wind,
            config.noise_period,
        );
        let strength = min
            + (max - min)
                * self
                    .noise
                    .sample(point.x + noise_x, point.z + noise_z, config.noise_period);

        let shift = direction
            .to_array()
            .map(|d| offset(d, config.vortex_move_with_wind, span));
        let vortex = self.vortex(point + Vec3::from_array(shift), elapsed);
        (direction * ambient + vortex * config.turbulence) * strength
    }

    // The wake core samples the same rotating cells without ambient advection.
    pub(crate) fn vortex(&self, point: Vec3, elapsed: f64) -> Vec3 {
        let config = &self.config;
        let coord = ((point + Vec3::splat(10_000.)) / config.vortex_cell_size).abs();
        let base = coord.floor();
        let fraction = coord - base;
        let taper = (10. * fraction.min(Vec3::ONE - fraction).min_element()).min(1.);
        let [x, y, z] = base.to_array().map(|v| v as usize % config.vortex_side);
        let cell = &self.cells[(z * config.vortex_side + y) * config.vortex_side + x];
        let angle =
            (elapsed * f64::from(cell.radians_per_second)).rem_euclid(std::f64::consts::TAU) as f32;
        let vortex = if cell.axis == Vec3::ZERO {
            Vec3::ZERO
        } else {
            Quat::from_axis_angle(cell.axis, angle) * cell.initial_direction
        };
        vortex * taper
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn load(sequence: &mut Sequence) -> Field {
        let config = Config {
            direction: Vec3::new(1., 0., 1.),
            speed: [2., 4.],
            noise_period: 200.,
            noise_move_with_wind: 0.5,
            vortex_side: 4,
            vortex_cell_size: 30.,
            vortex_move_with_wind: 0.2,
            vortex_speed: [2.4, 4.8],
            turbulence: 0.3,
        };
        let mut bytes = vec![0; 24];
        bytes[..4].copy_from_slice(&[0, 1, 0, 20]);
        bytes[4..8].copy_from_slice(&2_u32.to_be_bytes());
        bytes[8..12].copy_from_slice(&8_u32.to_be_bytes());
        bytes[20..].copy_from_slice(&[11, 117, 204, 255]);
        sequence
            .initialize(config, Noise::decode(&bytes).unwrap())
            .unwrap()
    }

    #[test]
    fn scene_events_advance_the_stream_but_phase_queries_do_not() {
        let mut one = Sequence::default();
        let _garage = load(&mut one);
        let race = load(&mut one);
        let point = Vec3::new(32., 9., 111.);
        let initial = race.sample(point, 0.0);
        assert_ne!(race.sample(point, 0.12), initial);
        assert_eq!(race.sample(point, 0.0), initial);

        let mut repeat = Sequence::default();
        let _garage = load(&mut repeat);
        assert_eq!(load(&mut repeat).sample(point, 0.0), initial);
        let _garage = load(&mut one);
        assert_ne!(load(&mut one).sample(point, 0.0), initial);
    }
}
