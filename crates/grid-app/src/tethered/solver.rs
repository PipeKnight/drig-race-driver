//! Presentation-only dynamics for non-colliding spherical components.
//! See TRACK_READERS.md, "Wind on rigid bodies".
use super::History;
use bevy::prelude::*;

#[derive(Clone, Copy, Default)]
pub(super) struct Motion {
    // Relative to the placement, not the world origin: keep small movements
    // even on routes whose coordinates are kilometres from the origin.
    pub position: Vec3,
    pub orientation: Quat,
    velocity: Vec3,
    spin: Vec3,
}

impl Motion {
    pub fn rest(position: Vec3, orientation: Quat) -> Self {
        Self {
            position,
            orientation,
            ..default()
        }
    }
}

pub(super) struct Body {
    pub rest: Motion,
    pub radius: f32,
    pub mass: f32,
    pub gravity: f32,
    pub resistance: f32,
}

impl Body {
    fn inertia(&self) -> f32 {
        0.4 * self.mass * self.radius * self.radius
    }

    fn accelerate(&self, state: &mut Motion, origin: Vec3, dt: f32, air: &impl Fn(Vec3) -> Vec3) {
        let mut force = Vec3::Y * (self.mass * self.gravity);
        let mut torque = Vec3::ZERO;
        // The six forces see the same pre-step linear and angular velocity.
        // The points are half way to the surfaces of the body's local box.
        for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
            let offset = state.orientation * axis * (0.5 * self.radius);
            for arm in [offset, -offset] {
                let point = origin + (state.position + arm);
                let flow = air(point) - (state.velocity + state.spin.cross(arm));
                let speed = flow.length();
                if speed > 1e-4 {
                    let drag = flow * (speed * self.resistance).min(self.mass / (6. * dt));
                    force += drag;
                    torque += arm.cross(drag);
                }
            }
        }
        state.velocity += force * (dt / self.mass);
        state.spin += torque * (dt / self.inertia());
    }
}

#[derive(Clone, Copy)]
pub(super) struct End {
    pub body: usize,
    pub offset: Vec3,
}

pub(super) struct Link {
    pub end: End,
    pub start: Option<End>,
    pub rest: f32,
}

struct Row {
    axis: Vec3,
    a: (usize, Vec3),
    b: Option<(usize, Vec3)>,
    mass: f32,
    bias: f32,
    tension: f32,
}

impl Link {
    fn row(&self, bodies: &[Body], motion: &[Motion], dt: f32) -> Option<Row> {
        let endpoint = |end: End| {
            let state = motion[end.body];
            let arm = state.orientation * end.offset;
            (state.position + arm, arm)
        };
        let (a, ra) = endpoint(self.end);
        let (b, rb) = self.start.map_or((Vec3::ZERO, Vec3::ZERO), endpoint);
        let delta = a - b;
        let length = delta.length();
        if length < self.rest {
            return None;
        }
        let axis = delta / length;
        let a = (self.end.body, ra.cross(axis));
        let b = self.start.map(|end| (end.body, rb.cross(axis)));
        let inverse = |(i, lever): (usize, Vec3)| {
            bodies[i].mass.recip() + lever.length_squared() / bodies[i].inertia()
        };
        Some(Row {
            axis,
            a,
            b,
            mass: (inverse(a) + b.map_or(0., inverse)).recip(),
            bias: 0.2 * (length - self.rest) / dt,
            tension: 0.,
        })
    }
}

impl Row {
    fn solve(&mut self, bodies: &[Body], motion: &mut [Motion]) {
        let speed = |(i, lever): (usize, Vec3)| {
            motion[i].velocity.dot(self.axis) + motion[i].spin.dot(lever)
        };
        let separating = speed(self.a) - self.b.map_or(0., speed);
        // Projection is on the accumulated impulse, not the increment.
        // A cord can relax an earlier pull but never push its ends apart.
        let tension = (self.tension + self.mass * (separating + self.bias)).max(0.);
        let change = tension - self.tension;
        self.tension = tension;
        let mut apply = |(i, lever): (usize, Vec3), impulse: f32| {
            motion[i].velocity += self.axis * (impulse / bodies[i].mass);
            motion[i].spin += lever * (impulse / bodies[i].inertia());
        };
        apply(self.a, -change);
        if let Some(b) = self.b {
            apply(b, change);
        }
    }
}

pub(super) struct Island {
    pub origin: Vec3,
    pub bodies: Vec<Body>,
    pub links: Vec<Link>,
    pub motion: Vec<Motion>,
    history: Vec<History>,
    parked: bool,
    rows: Vec<Row>,
}

impl Island {
    pub fn new(origin: Vec3, bodies: Vec<Body>, links: Vec<Link>) -> Self {
        let motion = bodies.iter().map(|b| b.rest).collect();
        let history = bodies.iter().map(|_| History::default()).collect();
        Self {
            origin,
            bodies,
            links,
            motion,
            history,
            parked: false,
            rows: Vec::new(),
        }
    }

    pub fn reset(&mut self) {
        self.parked = false;
        for h in &mut self.history {
            *h = History::default();
        }
        for (body, state) in self.bodies.iter().zip(&mut self.motion) {
            *state = body.rest;
        }
    }

    pub fn pose(&self, index: usize, shown: Option<f64>) -> Motion {
        shown.map_or_else(
            || self.motion[index],
            |tick| self.history[index].shown(tick, self.bodies[index].rest),
        )
    }

    pub fn cut(&mut self, tick: u64) {
        self.parked = false;
        for (i, h) in self.history.iter_mut().enumerate() {
            self.motion[i] = h.cut(tick, self.bodies[i].rest);
        }
    }

    pub fn advance(&mut self, tick: u64, focus: Vec3, air: impl Fn(Vec3) -> Vec3) {
        let parked = self.parked;
        self.step(Some(focus), grid_tools::source_vehicle::DELTA, air);
        if !self.parked || !parked {
            for ((h, &motion), body) in self.history.iter_mut().zip(&self.motion).zip(&self.bodies)
            {
                h.record(tick, body.rest, motion);
            }
        }
    }

    pub fn step(&mut self, focus: Option<Vec3>, dt: f32, air: impl Fn(Vec3) -> Vec3) {
        // A rope end raises the entity's parking radius to 100 m. Test
        // centres, not the placement, camera or nearest passing opponent.
        self.parked = focus.is_some_and(|focus| {
            self.motion
                .iter()
                .all(|m| (self.origin + m.position).distance_squared(focus) > 100. * 100.)
        });
        if self.parked {
            for m in &mut self.motion {
                m.velocity = Vec3::ZERO;
                m.spin = Vec3::ZERO;
            }
            return;
        }
        for (body, state) in self.bodies.iter().zip(&mut self.motion) {
            body.accelerate(state, self.origin, dt, &air);
        }
        self.rows.clear();
        self.rows.extend(
            self.links
                .iter()
                .filter_map(|link| link.row(&self.bodies, &self.motion, dt)),
        );
        for _ in 0..15 {
            for row in &mut self.rows {
                row.solve(&self.bodies, &mut self.motion);
            }
        }
        for m in &mut self.motion {
            m.position += dt * m.velocity;
            m.orientation = (Quat::from_scaled_axis(m.spin * dt) * m.orientation).normalize();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body(position: Vec3) -> Body {
        Body {
            rest: Motion {
                position,
                orientation: Quat::IDENTITY,
                ..default()
            },
            radius: 1.,
            mass: 1.,
            gravity: 0.,
            resistance: 0.02,
        }
    }

    #[test]
    fn six_points_see_the_same_velocity_and_can_apply_a_pure_torque() {
        let body = body(Vec3::ZERO);
        let mut state = body.rest;
        body.accelerate(&mut state, Vec3::ZERO, 0.016, &|p| Vec3::Z.cross(p) * 10.);
        assert_eq!(state.velocity, Vec3::ZERO);
        assert!(state.spin.abs_diff_eq(Vec3::Z * 0.04, 1e-6));
        let mut state = body.rest;
        body.accelerate(&mut state, Vec3::ZERO, 0.05, &|_| Vec3::X * 1000.);
        assert!(state.velocity.abs_diff_eq(Vec3::X * 1000., 0.001));
        assert_eq!(state.spin, Vec3::ZERO);
    }

    #[test]
    fn world_end_holds_a_chain_but_never_pushes_a_slack_body() {
        let end = |body| End {
            body,
            offset: Vec3::ZERO,
        };
        let mut set = Island::new(
            Vec3::ZERO,
            vec![body(Vec3::Y), body(Vec3::Y * 2.)],
            vec![
                Link {
                    end: end(0),
                    start: None,
                    rest: 1.,
                },
                Link {
                    end: end(1),
                    start: Some(end(0)),
                    rest: 1.,
                },
            ],
        );
        set.motion[1].velocity = Vec3::Y * 2.;
        set.step(None, 0.016, |_| Vec3::ZERO);
        assert!(set.motion.iter().all(|m| m.velocity.length() < 0.001));
        set.motion[1].position.y = 1.7;
        set.motion[1].velocity = -Vec3::Y;
        set.step(None, 0.016, |_| Vec3::ZERO);
        assert!(set.motion[1].position.y < 1.69);
    }

    #[test]
    fn parking_keeps_the_pose_stops_motion_and_wakes_on_inclusive_range() {
        let mut set = Island::new(Vec3::X * 110., vec![body(-Vec3::X * 10.)], vec![]);
        set.motion[0].velocity = Vec3::Y;
        set.motion[0].spin = Vec3::X;
        set.step(Some(-Vec3::X), 0.016, |_| panic!("parked"));
        let m = set.motion[0];
        assert_eq!(m.position, -Vec3::X * 10.);
        assert_eq!((m.velocity, m.spin), (Vec3::ZERO, Vec3::ZERO));
        set.step(Some(Vec3::ZERO), 0.016, |_| Vec3::Z * 4.);
        assert!(set.motion[0].position.z > 0.);
    }
}
