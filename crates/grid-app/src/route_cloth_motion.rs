//! CPU state and intact solver for stationary route cloth.
//!
//! The caller owns installed-asset validation, the race lifecycle and mesh publication.

use bevy::math::Vec3;

pub(crate) mod wind;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct View {
    pub(crate) focus: Vec3,
    pub(crate) back: Vec3,
}

impl View {
    /// The view whose cone starts at the camera itself.
    pub(crate) fn at_camera(eye: Vec3, back: Vec3) -> Self {
        Self { focus: eye - 10. * back, back }
    }
}

pub(crate) struct Reach {
    pub(crate) freeze_squared: f32,
    pub(crate) wind_squared: f32,
    pub(crate) scenery_cone: bool,
}

impl Reach {
    /// `None` parks the intact group; `Some(false)` steps it without wind.
    pub(crate) fn wind_enabled(&self, head: Vec3, view: View) -> Option<bool> {
        let distance_squared = head.distance_squared(view.focus);
        if distance_squared >= self.freeze_squared {
            return None;
        }
        if self.scenery_cone {
            let shifted = view.focus + 10. * view.back - head;
            let length = shifted.length();
            if length <= 1e-5 || shifted.dot(view.back) <= 0.5 * length {
                return None;
            }
        }
        Some(distance_squared <= self.wind_squared)
    }

    /// Admitted by any of the views: a saved replay shows the cloth near its
    /// trackside camera too, which no race moved.
    pub(crate) fn wind_in(&self, head: Vec3, views: impl IntoIterator<Item = View>) -> Option<bool> {
        views.into_iter().filter_map(|view| self.wind_enabled(head, view)).max()
    }
}

/// This is the mutable part of the race clock that a cloth checkpoint saves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Clock {
    elapsed: f64,
    published: View,
}

#[derive(Debug)]
pub(crate) struct Step {
    pub(crate) previous_view: View,
    pub(crate) wind_elapsed: f64,
    pub(crate) cloth_delta: f32,
}

impl Clock {
    pub(crate) fn new(initial_view: View) -> Self {
        Self {
            elapsed: 0.,
            published: initial_view,
        }
    }

    /// The published field and view precede the job. The current task delta
    /// drives integration now and advances the field for the next job, even
    /// if every group is held. Only the integration delta is capped.
    pub(crate) fn advance(&mut self, scene_delta: f64) -> Step {
        debug_assert!(scene_delta.is_finite() && scene_delta > 0.);
        let wind_elapsed = self.elapsed;
        self.elapsed += scene_delta;
        Step {
            previous_view: self.published,
            wind_elapsed,
            cloth_delta: (scene_delta as f32).min(0.05),
        }
    }

    pub(crate) fn publish_view(&mut self, view: View) {
        debug_assert!(view.focus.is_finite() && view.back.is_normalized());
        self.published = view;
    }
}

#[derive(Clone)]
pub(crate) struct Link {
    pub(crate) vertices: [usize; 2],
    pub(crate) rest_length: f32,
    pub(crate) limit_extension: bool,
}

/// Targets and lengths in metres, in the same frame as the particles.
#[derive(Clone)]
pub(crate) struct Shape {
    pub(crate) pins: Vec<Option<Vec3>>,
    pub(crate) triangles: Vec<[usize; 3]>,
    pub(crate) links: Vec<Link>,
    pub(crate) mass: f32,
    pub(crate) stiffness: f32,
    pub(crate) damping: f32,
    pub(crate) air_resistance: f32,
    pub(crate) extension: f32,
    pub(crate) extension_iterations: usize,
}

/// Owned once per actor, regardless of how many material sides reference it.
#[derive(Clone)]
pub(crate) struct Particles {
    pub(crate) position: Vec<Vec3>,
    pub(crate) velocity: Vec<Vec3>,
}

impl Particles {
    pub(crate) fn from_cache(position: Vec<Vec3>) -> Self {
        Self {
            velocity: vec![Vec3::ZERO; position.len()],
            position,
        }
    }
}

/// One buffer per route worker, allocated from validated maxima at route load.
pub(crate) struct Scratch {
    previous: Vec<Vec3>,
    next: Vec<Vec3>,
    next_velocity: Vec<Vec3>,
    normals: Vec<Vec3>,
    force: Vec<Vec3>,
    diagonal: Vec<f32>,
    impulse: Vec<Vec3>,
    linked_impulse: Vec<Vec3>,
    edge_active: Vec<bool>,
    corrected: Vec<bool>,
    lengths: Vec<f32>,
    order: Vec<(usize, usize)>,
}

impl Scratch {
    pub(crate) fn new(particles: usize, links: usize) -> Self {
        Self {
            previous: vec![Vec3::ZERO; particles],
            next: vec![Vec3::ZERO; particles],
            next_velocity: vec![Vec3::ZERO; particles],
            normals: vec![Vec3::ZERO; particles],
            force: vec![Vec3::ZERO; particles],
            diagonal: vec![0.; particles],
            impulse: vec![Vec3::ZERO; particles],
            linked_impulse: vec![Vec3::ZERO; particles],
            edge_active: vec![false; links],
            corrected: vec![false; particles],
            lengths: vec![0.; links],
            order: Vec::with_capacity(links),
        }
    }

    /// Advance an admitted group. The route loader guarantees all indices and masses.
    /// A failed finite-state check leaves the last published pose and velocity intact.
    pub(crate) fn advance(
        &mut self,
        shape: &Shape,
        particles: &mut Particles,
        dt: f32,
        wind: Vec3,
    ) -> bool {
        let n = particles.position.len();
        let previous = &mut self.previous[..n];
        previous.copy_from_slice(&particles.position);
        for (point, target) in previous.iter_mut().zip(&shape.pins) {
            if let Some(target) = target {
                *point = *target;
            }
        }
        self.normals[..n].fill(Vec3::ZERO);
        for &[a, b, c] in &shape.triangles {
            let normal = (previous[b] - previous[a])
                .cross(previous[c] - previous[a])
                .normalize_or_zero();
            for index in [a, b, c] {
                self.normals[index] += normal;
            }
        }

        self.force[..n].fill(Vec3::Y * (-9.81 * shape.mass));
        self.diagonal[..n].fill(shape.mass);
        let dt2k = dt * dt * shape.stiffness;
        for (i, link) in shape.links.iter().enumerate() {
            let [a, b] = link.vertices;
            let displacement = previous[b] - previous[a];
            let length = displacement.length();
            self.edge_active[i] = length > 1e-6;
            if !self.edge_active[i] {
                continue;
            }
            let force = displacement * (shape.stiffness * (length - link.rest_length) / length)
                + (particles.velocity[b] - particles.velocity[a]) * (shape.stiffness * dt);
            self.force[a] += force;
            self.force[b] -= force;
            self.diagonal[a] += dt2k;
            self.diagonal[b] += dt2k;
        }

        self.impulse[..n].fill(Vec3::ZERO);
        self.linked_impulse[..n].fill(Vec3::ZERO);
        for i in 0..n {
            if shape.pins[i].is_some() {
                continue;
            }
            let flow = wind - particles.velocity[i];
            let normal = self.normals[i].normalize_or_zero();
            let drag = (shape.air_resistance * flow.length()).min(shape.mass / dt);
            self.force[i] += normal * (normal.dot(flow) * drag);
            self.impulse[i] = dt * self.force[i] / self.diagonal[i];
        }
        for (i, link) in shape.links.iter().enumerate() {
            if self.edge_active[i] {
                let [a, b] = link.vertices;
                self.linked_impulse[a] += self.impulse[b];
                self.linked_impulse[b] += self.impulse[a];
            }
        }

        for (i, &point) in previous.iter().enumerate() {
            let velocity = if shape.pins[i].is_some() {
                Vec3::ZERO
            } else {
                let prior = particles.velocity[i];
                let correction =
                    (dt * self.force[i] + dt2k * self.linked_impulse[i]) / self.diagonal[i];
                (prior + correction) / (1. + prior.length() * shape.damping)
            };
            self.next[i] = point + dt * velocity;
            self.next_velocity[i] = velocity;
        }

        self.corrected[..n].fill(false);
        self.limit_extension(shape);
        if dt > 0.01 {
            for i in 0..n {
                if self.corrected[i] {
                    self.next_velocity[i] = (self.next[i] - self.previous[i]) / dt;
                }
            }
        }
        if !self.next[..n]
            .iter()
            .chain(&self.next_velocity[..n])
            .all(|v| v.is_finite())
        {
            return false;
        }
        particles.position.copy_from_slice(&self.next[..n]);
        particles.velocity.copy_from_slice(&self.next_velocity[..n]);
        true
    }

    /// Copy the normals from the last successful step, after pin placement
    /// and before integration. Read them before reusing this worker's scratch.
    pub(crate) fn copy_pre_step_normals(&self, output: &mut [Vec3]) {
        let sums = &self.normals[..output.len()];
        for (normal, sum) in output.iter_mut().zip(sums) {
            *normal = sum.normalize_or_zero();
        }
    }

    fn limit_extension(&mut self, shape: &Shape) {
        if shape.links.is_empty() {
            return;
        }
        let mut low = f32::INFINITY;
        let mut high: f32 = 0.;
        let lengths = &mut self.lengths[..shape.links.len()];
        for (length, link) in lengths.iter_mut().zip(&shape.links) {
            let [a, b] = link.vertices;
            *length = self.next[a].distance(self.next[b]);
            low = low.min(*length);
            high = high.max(*length);
        }
        self.order.clear();
        for (i, (link, &length)) in shape.links.iter().zip(lengths.iter()).enumerate() {
            let [a, b] = link.vertices;
            if link.limit_extension && !(shape.pins[a].is_some() && shape.pins[b].is_some()) {
                let bucket = if high > low {
                    (20. * (length - low) / (high - low)) as usize
                } else {
                    0
                };
                self.order.push((bucket.min(19), i));
            }
        }
        // Descending bucket, then reverse insertion order within each bucket.
        self.order.sort_unstable();
        for _ in 0..shape.extension_iterations {
            for &(_, i) in self.order.iter().rev() {
                let link = &shape.links[i];
                let [a, b] = link.vertices;
                let axis = self.next[b] - self.next[a];
                let length = axis.length();
                let limit = shape.extension.max(1.) * link.rest_length;
                if length <= limit || length <= 1e-6 {
                    continue;
                }
                let correction = axis * (1. - limit / length);
                match (shape.pins[a].is_some(), shape.pins[b].is_some()) {
                    (true, false) => {
                        self.next[b] -= correction;
                        self.corrected[b] = true;
                    }
                    (false, true) => {
                        self.next[a] += correction;
                        self.corrected[a] = true;
                    }
                    (false, false) => {
                        self.next[a] += correction * 0.5;
                        self.next[b] -= correction * 0.5;
                        self.corrected[a] = true;
                        self.corrected[b] = true;
                    }
                    (true, true) => unreachable!("excluded from extension order"),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn previous_view_and_clock_survive_hold_and_seek() {
        let inside = View {
            focus: Vec3::Z * 40.,
            back: Vec3::Z,
        };
        let outside = View {
            back: Vec3::NEG_Z,
            ..inside
        };
        let reach = Reach {
            freeze_squared: 100. * 100.,
            wind_squared: 150. * 150.,
            scenery_cone: true,
        };
        let mut clock = Clock::new(inside);
        let first = clock.advance(0.016);
        assert_eq!(first.wind_elapsed, 0.);
        clock.publish_view(outside);
        let saved = clock;
        let withheld = clock.advance(0.070);
        assert_eq!(
            reach.wind_enabled(Vec3::ZERO, first.previous_view),
            Some(true)
        );
        assert_eq!(reach.wind_enabled(Vec3::ZERO, withheld.previous_view), None);
        assert_eq!(withheld.cloth_delta, 0.05);
        assert_eq!(withheld.wind_elapsed, 0.016);
        clock.publish_view(inside);
        let resumed = clock.advance(0.016);
        assert_eq!(resumed.wind_elapsed, 0.016 + 0.070);
        assert_eq!(resumed.cloth_delta, 0.016);
        assert_eq!(
            reach.wind_enabled(Vec3::ZERO, resumed.previous_view),
            Some(true)
        );
        // A trackside camera looks at the car from the front: the cloth beside
        // it is behind the car's cone and in the camera's own.
        let (eye, back) = (Vec3::new(0., 0., 5.), Vec3::Z);
        let car = View { focus: Vec3::new(0., 0., -40.), back };
        let camera = View::at_camera(eye, back);
        assert_eq!(reach.wind_in(Vec3::ZERO, [car]), None);
        assert_eq!(reach.wind_in(Vec3::ZERO, [car, camera]), Some(true));
        assert_eq!(reach.wind_in(Vec3::Z * 20., [car, camera]), None);
        clock = saved;
        clock.advance(0.070);
        clock.publish_view(inside);
        assert_eq!(clock.advance(0.016).wind_elapsed, resumed.wind_elapsed);
    }

    #[test]
    fn pin_target_stays_fixed_and_short_steps_keep_integrated_velocity() {
        let shape = Shape {
            pins: vec![Some(Vec3::ZERO), None],
            triangles: vec![],
            links: vec![Link {
                vertices: [0, 1],
                rest_length: 1.,
                limit_extension: true,
            }],
            mass: 1.,
            stiffness: 0.,
            damping: 0.,
            air_resistance: 0.,
            extension: 1.,
            extension_iterations: 1,
        };
        let mut scratch = Scratch::new(2, 1);
        for dt in [0.006, 0.01, 0.02] {
            let mut state = Particles::from_cache(vec![Vec3::Y * 0.004, Vec3::X * 1.2]);
            assert!(scratch.advance(&shape, &mut state, dt, Vec3::ZERO));
            assert_eq!(state.position[0], Vec3::ZERO);
            assert_eq!(state.velocity[0], Vec3::ZERO);
            assert!(state.position[1].y < 0.);
            assert!((state.position[1].length() - 1.).abs() < 1e-6);
            if dt <= 0.01 {
                assert_eq!(state.velocity[1].x, 0.);
            } else {
                assert!(state.velocity[1].x < -9.);
            }
        }
    }

    #[test]
    fn render_normals_use_replaced_pins_before_integration() {
        let shape = Shape {
            pins: vec![Some(Vec3::ZERO), None, None],
            triangles: vec![[0, 1, 2]],
            links: vec![],
            mass: 1.,
            stiffness: 0.,
            damping: 0.,
            air_resistance: 0.,
            extension: 1.,
            extension_iterations: 1,
        };
        let mut state = Particles::from_cache(vec![Vec3::Z, Vec3::X, Vec3::Y]);
        state.velocity[1] = Vec3::Z * 5.;
        let mut scratch = Scratch::new(3, 0);
        assert!(scratch.advance(&shape, &mut state, 0.05, Vec3::ZERO));
        let mut normals = [Vec3::ZERO; 3];
        scratch.copy_pre_step_normals(&mut normals);
        assert_eq!(normals, [Vec3::Z; 3]);
        assert_eq!(state.position[0], Vec3::ZERO);
        let integrated_normal = state.position[1].cross(state.position[2]).normalize();
        assert!(integrated_normal.distance(normals[0]) > 0.1);
    }
}
