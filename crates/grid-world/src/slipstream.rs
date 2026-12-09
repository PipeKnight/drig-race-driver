//! Inter-car slipstream factor (`0x9B2330`), run by the car manager before
//! the vehicle jobs. It writes each car's air density `+0x21C4`, which the
//! aero stage (`vehicle_driver_prepare::aero`, 0x9E1290) multiplies into side
//! and forward drag. A car alone keeps 1; a car close behind another drops
//! to 0.5 at most; the car in front gains a third as much.
//!
//! Per active pair (car `i` behind car `j`, both `+0x248` set), with
//! `d = pos_j - pos_i` (`+0x1610`), `j`'s forward (`+0x1600`) and side
//! (`+0x15E0`) rows and `j`'s speed `v = max(+0x1648, 0.1)`:
//! - `along = d·forward_j` must lie in `[0.1, v]` (the range in metres equals
//!   the leader's speed in m/s);
//! - `lateral = clamp(4 |d·side_j| / along, 0, 1)`;
//! - `f = min(2 (1 - along / v), 1) (1 - lateral)`;
//! - `i *= 1 - f` when `i+0x21C8` is set or `i+0xE20` (brake) is zero;
//!   `j *= 1 - 0.333 f` under the same test on `j`.
//!
//! Then per car: the effect fades in from 25 to 66 m/s; out of neutral, a
//! gear whose `+0x18F8` entry is zero fades it out above 0.8 of the rev ratio
//! `+0x1894 / +0x17A4`; finally `density = (density + 1) / 2`.
//! `+0x21C8` is set to 1 at construction (0xA0E880) and no writer clearing
//! it was found, so the brake test does not decide in practice.

fn f(b: &[u32], o: usize) -> f32 {
    f32::from_bits(b[o / 4])
}

fn v(b: &[u32], o: usize) -> [f32; 4] {
    std::array::from_fn(|i| f(b, o + i * 4))
}

fn byte(b: &[u32], o: usize) -> u8 {
    b[o / 4].to_le_bytes()[o % 4]
}

/// Original order of the four-lane products (`w, z, y, x`) [I: decompiled].
fn dot(d: [f32; 4], a: [f32; 4]) -> f32 {
    d[3] * a[3] + a[2] * d[2] + d[1] * a[1] + a[0] * d[0]
}

fn drafts(b: &[u32]) -> bool {
    byte(b, 0x21c8) != 0 || f(b, 0xe20) == 0.
}

/// Air density of every car from the vehicle words before the jobs; `None`
/// is a car outside the manager's list (retired). Returns 1 for those.
pub fn densities(cars: &[Option<&[u32]>]) -> Vec<f32> {
    let mut density = vec![1f32; cars.len()];
    if cars.len() > 1 {
        for (i, a) in cars.iter().enumerate() {
            let Some(a) = a.filter(|a| byte(a, 0x248) != 0) else {
                continue;
            };
            for (j, b) in cars.iter().enumerate() {
                let Some(b) = b.filter(|b| byte(b, 0x248) != 0) else {
                    continue;
                };
                if i == j {
                    continue;
                }
                let (pa, pb) = (v(a, 0x1610), v(b, 0x1610));
                let d: [f32; 4] = std::array::from_fn(|k| pb[k] - pa[k]);
                let speed = f(b, 0x1648).max(0.1);
                let along = dot(d, v(b, 0x1600));
                if !(0.1..=speed).contains(&along) {
                    continue;
                }
                let lateral = ((dot(d, v(b, 0x15e0)).abs() / along) * 4.).clamp(0., 1.);
                let close = ((1. - along / speed) * 2.).min(1.);
                let factor = (1. - lateral) * close;
                if drafts(a) {
                    density[i] *= 1. - factor;
                }
                if drafts(b) {
                    density[j] *= 1. - factor * 0.333;
                }
            }
        }
    }
    for (car, density) in cars.iter().zip(&mut density) {
        let Some(b) = car else {
            *density = 1.;
            continue;
        };
        let fade = ((f(b, 0x1648) - 25.) * f32::from_bits(0x3cc7_ce0c)).clamp(0., 1.);
        *density = 1. - (1. - *density) * fade;
        let gear = b[0x196c / 4] as usize;
        if gear != 9 && gear < 10 && f(b, 0x18f8 + gear * 4) == 0. {
            let ratio = f(b, 0x1894) / f(b, 0x17a4);
            if ratio > 0.8 {
                let limit = ((ratio - 0.8) * 5.).clamp(0., 1.);
                *density = (1. - limit) * *density + limit;
            }
        }
        *density = (*density + 1.) * 0.5;
    }
    density
}

#[cfg(test)]
mod tests {
    use super::*;

    fn car(z: f32, x: f32, speed: f32) -> Vec<u32> {
        let mut b = vec![0u32; 0x2200 / 4];
        let mut set = |o: usize, x: f32| b[o / 4] = x.to_bits();
        // Identity basis: side +x, forward +z; position (x, 0, z, 1).
        set(0x15e0, 1.);
        set(0x1600 + 8, 1.);
        set(0x1610, x);
        set(0x1610 + 8, z);
        set(0x1610 + 12, 1.);
        set(0x1648, speed);
        set(0x17a4, 7000.);
        set(0x1894, 4000.);
        set(0x18f8 + 3 * 4, 0.);
        b[0x196c / 4] = 3;
        b[0x248 / 4] = 1;
        b[0x21c8 / 4] = 1;
        b
    }

    #[test]
    fn alone_and_slow_cars_keep_full_density() {
        let a = car(0., 0., 60.);
        assert_eq!(densities(&[Some(&a)]), vec![1.]);
        let (a, b) = (car(0., 0., 20.), car(10., 0., 20.));
        assert_eq!(densities(&[Some(&a), Some(&b)]), vec![1., 1.]);
    }

    #[test]
    fn follower_drafts_within_the_leaders_speed_in_metres() {
        let (a, b) = (car(0., 0., 66.), car(15., 0., 66.));
        let d = densities(&[Some(&a), Some(&b)]);
        // Fully inside (2 (1 - 15/66) > 1): follower 0.5, leader 1 - 0.333/2.
        assert_eq!(d[0], 0.5);
        assert!((d[1] - (1. - 0.333 / 2.)).abs() < 1e-6);
        let (a, b) = (car(0., 0., 66.), car(70., 0., 66.));
        assert_eq!(densities(&[Some(&a), Some(&b)]), vec![1., 1.]);
        // Offset sideways by a quarter of the gap: no effect.
        let (a, b) = (car(0., 5., 66.), car(20., 0., 66.));
        assert_eq!(densities(&[Some(&a), Some(&b)]), vec![1., 1.]);
        // Retired leader is outside the list.
        let a = car(0., 0., 66.);
        assert_eq!(densities(&[Some(&a), None]), vec![1., 1.]);
    }
}
