//! The camera effect that narrows the grid intro's view (0x471BE0 sets it,
//! 0x47E600 runs it; docs/FRONT_END_FLOW.md "Zoom effect") [D].
use super::{attribute, scalar};
use grid_formats::binxml;
use std::error::Error;

/// The state's values, or the route's own.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Source {
    max: f32,
    min: f32,
    rate: f32,
    speed: f32,
}

/// `current` moves to `target` at `speed`; every `rate` seconds, and at once
/// after the start, a new target is drawn between `min` and `max`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Zoom {
    source: Source,
    current: f32,
    target: f32,
    timer: f32,
    random: u16,
}

pub(super) fn clock_seed() -> u16 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |time| (time.subsec_nanos() >> 10) as u16)
}

impl Source {
    pub(super) fn load(
        intro: &binxml::Element<'_>,
        route: Option<&binxml::Element<'_>>,
    ) -> Result<Self, Box<dyn Error>> {
        let value = |route_key, state_key| match route.filter(|node| attribute(node, route_key).is_some_and(|v| !v.is_empty())) {
            Some(node) => scalar(node, route_key),
            None => scalar(intro, state_key),
        };
        Ok(Self {
            max: value("max_zoom_value", "max_zoom_value")?,
            min: value("min_zoom_value", "min_zoom_value")?,
            rate: value("zoom_rate", "random_zoom_rate")?,
            speed: value("zoom_speed", "zoom_speed")?,
        })
    }

    /// The timer starts full, so the first step draws the first target.
    pub(super) fn start(&self, random: u16) -> Zoom {
        Zoom { source: *self, timer: self.rate, random, ..Default::default() }
    }
}

impl Zoom {
    pub(super) fn advance(&mut self, dt: f32) {
        let Source { max, min, rate, speed } = self.source;
        if rate > 0. {
            self.timer += dt;
            if self.timer > rate {
                self.timer = 0.;
                self.random = self.random.wrapping_mul(0x4e6d).wrapping_add(0x4c0f);
                self.target = min + (max - min) * f32::from(self.random) / 65536.;
            }
        }
        let step = speed * dt;
        self.current += (self.target - self.current).clamp(-step, step);
    }

    pub(super) fn narrow(&self, fov: f32) -> f32 {
        fov / self.current.exp2()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_route_steps_once_and_the_default_wanders() {
        let mut route = Source { max: 0.8, min: 0.8, rate: 100., speed: 2. }.start(7);
        assert_eq!(route.narrow(1.), 1.);
        route.advance(0.1);
        assert!((route.current - 0.2).abs() < 1e-6);
        for _ in 0..50 {
            route.advance(0.1);
        }
        assert_eq!(route.current, 0.8);
        assert!((route.narrow(1.) - 0.8f32.exp2().recip()).abs() < 1e-6);

        let mut state = Source { max: 0.3, min: 0.1, rate: 5., speed: 0.06 }.start(7);
        let mut targets = Vec::new();
        for _ in 0..300 {
            state.advance(0.1);
            targets.push(state.target);
            assert!((0. ..=0.3).contains(&state.current));
        }
        targets.dedup();
        assert!((5..=7).contains(&targets.len()) && targets.iter().all(|t| (0.1..0.3).contains(t)), "{targets:?}");
        let mut off = Zoom::default();
        off.advance(1.);
        assert_eq!(off.narrow(0.7), 0.7);
    }
}
