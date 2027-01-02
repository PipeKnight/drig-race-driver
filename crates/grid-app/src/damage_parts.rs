//! Loose and detached body parts, broken glass and smashed light clusters.
//!
//! Presentation only: reads each car's solved contact notifications, pose,
//! mass and deformation field, and never writes simulation state. Recovered
//! rules (docs/VISUAL_DAMAGE_PARTS_RESEARCH.md):
//! - impact zones of the loose-part user 98B430 and the swing/detach decisions
//!   of 9EC9B0 with the car's NED PARTS levels; a part reacts when one tick's
//!   zone impact exceeds level x m_overall_speed_required_scalar x mass;
//! - window crack/smash of 9D12B0: anchor triangles turned by the deformation
//!   field beyond crackCosTheta / smashCosTheta;
//! - light-cluster smash of 9D1A90: anchor moved more than m_smashLightCluster.
//!
//! A loose part is drawn at its body on the original's joint (9DB0E0 ->
//! 9AA960, `grid_tools::loose_hinge`), a detached one at its debris body.
//!
//! AUTHORED (original behaviour not ported): the swing and the flight of a
//! part without a body (forced damage), glass shards from the lac.ppts points, window anchor layout and the
//! crack-map materials standing in for the original `_Cracked` shader input.
use bevy::{asset::RenderAssetUsages, camera::primitives::Aabb, image::ImageSampler, prelude::*};
use std::{collections::BTreeMap, path::Path};

use crate::replay::frame;
use grid_tools::loose_parts::{Config, EXHAUSTS, Glass, PARTS, State, WINDOWS, ZONES};
#[cfg(test)]
use grid_tools::loose_parts::Rule;

/// Diagnostic damage (AUTHORED, `[diagnostics] damage_force`,
/// `GRID_DAMAGE_FORCE`): parts and windows of the player car drawn in a
/// forced state from the first tick, as `part=state` pairs separated by
/// commas, a part state being `loose` or `detached` and a window state
/// `cracked` or `smashed` (`wing_mirror_l=detached,window_f=smashed`). It
/// replaces only what this module reads from the simulation, so every
/// presentation rule runs as for real damage; the simulation is untouched.
#[derive(Clone, Debug, Default, PartialEq)]
struct Forced {
    parts: Vec<(&'static str, State)>,
    windows: [Glass; 6],
}

impl Forced {
    fn parse(spec: &str) -> Result<Forced, String> {
        let mut forced = Forced::default();
        for pair in spec.split(',').map(str::trim).filter(|p| !p.is_empty()) {
            let (name, state) = pair.split_once('=').ok_or_else(|| format!("{pair}: expected part=state"))?;
            let (name, state) = (name.trim(), state.trim());
            if let Some(w) = WINDOWS.iter().position(|(w, _)| *w == name) {
                forced.windows[w] = match state {
                    "cracked" => Glass::Cracked,
                    "smashed" => Glass::Smashed,
                    _ => return Err(format!("{pair}: a window is cracked or smashed")),
                };
            } else if let Some(part) = PARTS.iter().find(|p| **p == name) {
                let state = match state {
                    "loose" => State::Loose,
                    "detached" => State::Detached,
                    _ => return Err(format!("{pair}: a part is loose or detached")),
                };
                forced.parts.retain(|(p, _)| p != part);
                forced.parts.push((part, state));
            } else {
                return Err(format!("{pair}: no such part or window"));
            }
        }
        Ok(forced)
    }
}

/// The shared glass rule for Bevy points.
fn glass_state(rest: &[Vec3; 5], moved: &[Vec3; 5], c: &Config, crack_only: bool) -> Glass {
    let plain = |p: &[Vec3; 5]| p.map(|v| v.to_array());
    grid_tools::loose_parts::glass_state(&plain(rest), &plain(moved), c, crack_only)
}

/// Spawned car draw with its source joint (LOD prefix removed).
#[derive(Component)]
pub(crate) struct Joint(String, Pane);

/// What of a car's glass a joint is, from its name.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Pane {
    None,
    /// Index into `WINDOWS`.
    Window(usize),
    Light,
}

impl Pane {
    fn of(name: &str) -> Self {
        if let Some(window) = WINDOWS.iter().position(|(w, _)| *w == name) {
            Self::Window(window)
        } else if name.starts_with("light_") && name.contains("glass") {
            Self::Light
        } else {
            Self::None
        }
    }
}

impl Joint {
    pub(crate) fn new(joint: &str) -> Self {
        let name = joint.split_once('_').map_or(joint, |(_, j)| j);
        Self(name.to_string(), Pane::of(name))
    }

    pub(crate) fn name(&self) -> &str {
        &self.0
    }
}
#[derive(Component)]
struct Shard {
    velocity: Vec3,
    age: f32,
}
/// Original material of a draw whose material was swapped for damage.
#[derive(Component)]
pub(crate) struct Original(pub(crate) Handle<StandardMaterial>);

/// AUTHORED hinge of a loose part without a body, in model space.
#[derive(Clone, Copy)]
struct Hinge {
    pivot: Vec3,
    axis: Vec3,
    max: f32,
    /// Direction the part centre moves as the angle opens.
    opening: Vec3,
}
impl Hinge {
    /// Distance of `centre` from the hinge axis: its speed per rad/s.
    fn reach(&self, centre: Vec3) -> f32 {
        self.axis.cross(centre - self.pivot).length()
    }

    /// One step of the authored swing under `drive` (rad/s²): a damped spring
    /// around the half-open angle between two bouncing stops. Returns the
    /// angular speed a stop took from the part, 0 while it swings free.
    fn swing(&self, angle: &mut f32, rate: &mut f32, drive: f32, dt: f32) -> f32 {
        let target = self.max * 0.5;
        *rate += (-30. * (*angle - target) - 2.5 * *rate + drive) * dt;
        *angle += *rate * dt;
        if (0. ..=self.max).contains(angle) {
            return 0.;
        }
        *angle = angle.clamp(0., self.max);
        let before = *rate;
        *rate *= -0.3;
        (before - *rate).abs()
    }
    fn matrix(&self, angle: f32) -> Mat4 {
        Mat4::from_translation(self.pivot)
            * Mat4::from_axis_angle(self.axis, angle)
            * Mat4::from_translation(-self.pivot)
    }
}

/// AUTHORED flight of a detached part, applied to its model-to-world transform.
#[derive(Clone, Copy, Debug)]
struct Debris {
    origin: Mat4,
    centre: Vec3,
    position: Vec3,
    velocity: Vec3,
    rotation: Quat,
    spin: Vec3,
    /// Resting height of `position`: the track surface below it plus `lift`
    /// (the launch height until a cast finds the surface).
    ground: f32,
    /// Height of `position` above the surface when the part rests.
    lift: f32,
    /// Landed and stopped: no more steps or casts.
    resting: bool,
    /// The box of a body panel; `None` (a lost wheel's fallback) flies as a
    /// point that rests `lift` above the surface.
    panel: Option<Panel>,
}

/// A detached body panel as a rigid box. The original makes every detached
/// part a body of the world [D]: 9DC270 state 4 -> 9DB0E0 (density 600) ->
/// 9D9F80 -> 9A87B0, a box of the part node's model bounds rounded by
/// min(0.2, half the smallest half extent), angular damping 0.2 (mirrors
/// 0.5), air resistance 0.01 x mass, stationary thresholds 0.1 and 0.1,
/// turnOffTime 1 s (docs/VISUAL_DAMAGE_PARTS_RESEARCH.md, "Detached parts as
/// bodies"). Here the box meets only the track below it (AUTHORED contact
/// solver: corner impulses with friction, no cars or props), and it sleeps
/// only lying on its broadest face: a panel is a thin shell that does not
/// stand on an edge, so off that face it is tipped over its support edge
/// (AUTHORED, owner's report of 23 October 2026: parts froze on an edge).
#[derive(Clone, Copy, Debug)]
struct Panel {
    /// Body axes at the loss (rotation of `Debris::origin`).
    axes: Mat3,
    /// Half extents of the inner box (rounding removed) and the rounding.
    inner: Vec3,
    radius: f32,
    /// Inverse principal inertia per unit mass (box of the full extents).
    inverse_inertia: Vec3,
    /// Body axis normal to the broadest face (the thinnest extent).
    thin: usize,
    angular_damping: f32,
    /// Track normal below the panel; `Debris::ground` is its height there.
    normal: Vec3,
    /// Time lain still and flat; time in touch with the track.
    still: f32,
    touching: f32,
}

/// 9D9F80's stationary thresholds (0.1 m/s, 0.1 rad/s) and turnOffTime.
const STATIONARY: f32 = 0.1;
const TURN_OFF_TIME: f32 = 1.;
/// AUTHORED contact: friction, restitution above 1 m/s closing speed, the
/// tilt of the broadest face from the track that counts as lying flat, the
/// tipping push and its rate cap, and the time after which a panel in touch
/// with the track stops however it lies.
const FRICTION: f32 = 0.7;
const RESTITUTION: f32 = 0.2;
const FLAT_COS: f32 = 0.94; // 20 degrees
const TIP: f32 = 40.;
const TIP_RATE: f32 = 3.;
const GIVE_UP: f32 = 20.;

impl Panel {
    /// The box of model bounds `(min, max)` under the model-to-world `origin`.
    fn new(origin: Mat4, (min, max): (Vec3, Vec3), angular_damping: f32) -> Self {
        let columns = [origin.x_axis, origin.y_axis, origin.z_axis].map(|c| c.truncate());
        let scale = Vec3::from_array(columns.map(|c| c.length().max(1e-6)));
        let axes = Mat3::from_cols(
            columns[0] / scale.x,
            columns[1] / scale.y,
            columns[2] / scale.z,
        );
        let half = ((max - min) * 0.5 * scale).max(Vec3::splat(0.01));
        let radius = (half.min_element() * 0.5).min(0.2);
        let d = half * 2.;
        let inertia = Vec3::new(
            d.y * d.y + d.z * d.z,
            d.x * d.x + d.z * d.z,
            d.x * d.x + d.y * d.y,
        ) / 12.;
        let thin = if half.x <= half.y && half.x <= half.z {
            0
        } else if half.y <= half.z {
            1
        } else {
            2
        };
        Self {
            axes,
            inner: half - Vec3::splat(radius),
            radius,
            inverse_inertia: inertia.recip(),
            thin,
            angular_damping,
            normal: Vec3::Y,
            still: 0.,
            touching: 0.,
        }
    }
}

impl Debris {
    fn matrix(&self) -> Mat4 {
        Mat4::from_translation(self.position)
            * Mat4::from_quat(self.rotation)
            * Mat4::from_translation(-self.centre)
            * self.origin
    }
    /// One step of the flight. `surface` is the track height below a point
    /// (`Runtime::ground_below`): the part lands on the track where it is,
    /// not on the plane it left the car at, which on a slope or after an
    /// airborne crash hung it in the air (owner's report of 23 October 2026).
    fn step(&mut self, dt: f32, surface: &mut dyn FnMut(Vec3) -> Option<f32>) {
        if self.resting {
            return;
        }
        if self.panel.is_some() {
            return self.step_panel(dt, surface);
        }
        self.velocity.y -= 9.81 * dt;
        self.position += self.velocity * dt;
        let w = self.spin.length();
        if w > 1e-4 {
            self.rotation =
                (Quat::from_axis_angle(self.spin / w, w * dt) * self.rotation).normalize();
        }
        if let Some(y) = surface(self.position) {
            self.ground = y + self.lift;
        }
        if self.position.y < self.ground {
            self.position.y = self.ground;
            self.velocity = Vec3::new(
                self.velocity.x * 0.6,
                -self.velocity.y * 0.25,
                self.velocity.z * 0.6,
            );
            self.spin *= 0.6;
            if self.velocity.length() < 0.3 {
                self.velocity = Vec3::ZERO;
                self.spin = Vec3::ZERO;
                self.resting = true;
            }
        }
    }

    /// World axes of a panel's box now.
    fn axes(&self, panel: &Panel) -> Mat3 {
        Mat3::from_quat(self.rotation) * panel.axes
    }

    /// The support points of a panel's rounded box against a surface of
    /// normal `n`: each inner corner moved by the rounding against `n`,
    /// relative to the box centre.
    fn supports(&self, panel: &Panel, n: Vec3) -> [Vec3; 8] {
        let axes = self.axes(panel);
        std::array::from_fn(|i| {
            let sign = Vec3::new(
                if i & 1 == 0 { -1. } else { 1. },
                if i & 2 == 0 { -1. } else { 1. },
                if i & 4 == 0 { -1. } else { 1. },
            );
            axes * (panel.inner * sign) - n * panel.radius
        })
    }

    /// How a panel lies: the cosine between its broadest face's normal and
    /// the track normal (1 = flat) and the heights of the lowest and the
    /// fourth-lowest support point above the track below each (a face lies
    /// on the track when both are near 0; `None` without a panel or a cast).
    fn lying(&self, surface: &mut dyn FnMut(Vec3) -> Option<f32>) -> Option<(f32, f32, f32)> {
        let panel = self.panel?;
        let n = panel.normal;
        let face = self.axes(&panel).col(panel.thin).dot(n).abs();
        let mut gaps = [0f32; 8];
        for (gap, r) in gaps.iter_mut().zip(self.supports(&panel, n)) {
            let point = self.position + r;
            *gap = point.y - surface(point)?;
        }
        gaps.sort_by(f32::total_cmp);
        Some((face, gaps[0], gaps[3]))
    }

    /// The track plane below the panel from three casts (height at the
    /// centre and slopes along X and Z); a miss keeps what is known.
    fn track_plane(&mut self, surface: &mut dyn FnMut(Vec3) -> Option<f32>) {
        let Some(panel) = &mut self.panel else { return };
        let above = Vec3::Y * ((panel.inner.length() + panel.radius) + 0.1);
        let step = 0.5;
        let p = self.position + above;
        let Some(centre) = surface(p) else { return };
        self.ground = centre;
        let x = surface(p + Vec3::X * step).unwrap_or(centre);
        let z = surface(p + Vec3::Z * step).unwrap_or(centre);
        let normal = Vec3::new(0., z - centre, step).cross(Vec3::new(step, x - centre, 0.));
        panel.normal = normal.normalize_or(Vec3::Y);
    }

    /// One step of a panel's rigid box (see `Panel`).
    fn step_panel(&mut self, dt: f32, surface: &mut dyn FnMut(Vec3) -> Option<f32>) {
        let Some(damping) = self.panel.map(|p| p.angular_damping) else {
            return;
        };
        self.velocity.y -= 9.81 * dt;
        self.velocity *= 1. - 0.01 * dt;
        self.spin /= 1. + damping * dt;
        self.position += self.velocity * dt;
        let w = self.spin.length();
        if w > 1e-4 {
            self.rotation =
                (Quat::from_axis_angle(self.spin / w, w * dt) * self.rotation).normalize();
        }
        self.track_plane(surface);
        let Some(mut panel) = self.panel else { return };
        let n = panel.normal;
        let base = Vec3::new(self.position.x, self.ground, self.position.z);
        // Contacts: support points at or below the plane.
        let mut contacts = [(Vec3::ZERO, 0f32); 8];
        let mut count = 0;
        let mut deepest = 0f32;
        for r in self.supports(&panel, n) {
            let depth = (base - (self.position + r)).dot(n);
            if depth > -0.002 {
                contacts[count] = (r, depth);
                count += 1;
                deepest = deepest.max(depth);
            }
        }
        if count == 0 {
            panel.still = 0.;
            self.panel = Some(panel);
            return;
        }
        panel.touching += dt;
        self.position += n * deepest;
        let axes = self.axes(&panel);
        let inverse = axes * Mat3::from_diagonal(panel.inverse_inertia) * axes.transpose();
        let contacts = &contacts[..count];
        // Off its broadest face the panel tips over its support edge: a turn
        // about the support point that every other support rises from.
        let face = axes.col(panel.thin);
        let face = if face.dot(n) < 0. { -face } else { face };
        let flat = face.dot(n) >= FLAT_COS;
        let axis = face.cross(n).normalize_or_zero();
        if !flat && axis != Vec3::ZERO && self.spin.dot(axis) < TIP_RATE {
            let side = n.cross(axis);
            let pivot = contacts
                .iter()
                .map(|(r, _)| *r)
                .min_by(|a, b| a.dot(side).total_cmp(&b.dot(side)))
                .unwrap_or(Vec3::ZERO);
            let turn = axis * TIP * dt;
            self.spin += turn;
            self.velocity -= turn.cross(pivot);
        }
        // Sequential impulses per unit mass: normal with restitution, then
        // Coulomb friction on the accumulated normal impulse.
        let mut targets = [0f32; 8];
        for (target, (r, _)) in targets.iter_mut().zip(contacts) {
            let closing = (self.velocity + self.spin.cross(*r)).dot(n);
            *target = if closing < -1. {
                -RESTITUTION * closing
            } else {
                0.
            };
        }
        let mut normal_impulse = [0f32; 8];
        let mut friction_impulse = [Vec3::ZERO; 8];
        for _ in 0..8 {
            for (i, (r, _)) in contacts.iter().enumerate() {
                let r = *r;
                let along = |d: Vec3| 1. + d.dot((inverse * r.cross(d)).cross(r));
                let vn = (self.velocity + self.spin.cross(r)).dot(n);
                let total = (normal_impulse[i] + (targets[i] - vn) / along(n)).max(0.);
                let p = n * (total - normal_impulse[i]);
                normal_impulse[i] = total;
                self.velocity += p;
                self.spin += inverse * r.cross(p);
                let v = self.velocity + self.spin.cross(r);
                let slip = v - n * v.dot(n);
                let speed = slip.length();
                if speed > 1e-6 {
                    let t = slip / speed;
                    let mut total = friction_impulse[i] - t * (speed / along(t));
                    let limit = FRICTION * normal_impulse[i];
                    if total.length() > limit {
                        total = total.normalize_or_zero() * limit;
                    }
                    let p = total - friction_impulse[i];
                    friction_impulse[i] = total;
                    self.velocity += p;
                    self.spin += inverse * r.cross(p);
                }
            }
        }
        let still = self.velocity.length() < STATIONARY && self.spin.length() < STATIONARY;
        panel.still = if still && flat { panel.still + dt } else { 0. };
        self.panel = Some(panel);
        if panel.still >= TURN_OFF_TIME || panel.touching >= GIVE_UP {
            self.velocity = Vec3::ZERO;
            self.spin = Vec3::ZERO;
            self.resting = true;
            // Never below the track where the plane fit misses a kerb or dip.
            let mut lift = 0f32;
            for r in self.supports(&panel, n) {
                let point = self.position + r;
                if let Some(y) = surface(point) {
                    lift = lift.max(y - point.y);
                }
            }
            self.position.y += lift;
        }
    }
}

#[derive(Clone, Default)]
struct Part {
    state: State,
    angle: f32,
    rate: f32,
    debris: Option<Debris>,
    /// A detached part's world body (loose_panel): where the car's frame
    /// would be with the part in its place.
    body: Option<Mat4>,
    /// A loose part's body on its joint (loose_hinge): the same frame,
    /// relative to the car's.
    hung: Option<Mat4>,
    /// The swing angle, the detached world matrix and the loose part's frame
    /// before the latest tick: drawn between them and now, as the cars are
    /// (main.rs `ShownPoses`).
    before: (f32, Option<Mat4>, Option<Mat4>),
}

impl Part {
    /// A detached part's world matrix after the tick: its body, or the
    /// AUTHORED flight without one.
    fn world(&self) -> Option<Mat4> {
        self.debris.map(|d| match self.body {
            Some(frame) => frame,
            None => d.matrix(),
        })
    }

    fn shown_world(&self, alpha: f32) -> Option<Mat4> {
        let now = self.world()?;
        Some(self.before.1.map_or(now, |before| crate::between_poses(before, now, alpha)))
    }

    /// Where a loose part is drawn between the ticks, relative to the car.
    fn shown_hung(&self, alpha: f32) -> Option<Mat4> {
        let now = self.hung?;
        Some(self.before.2.map_or(now, |before| crate::between_poses(before, now, alpha)))
    }

    /// The loose part's body is at `frame` (relative to the car) after a
    /// tick. Its angle against the car follows, and the angular speed (rad/s)
    /// it lost when that angle stopped or turned back: a stop of the hinge.
    fn hang(&mut self, frame: Mat4, dt: f32) -> f32 {
        let angle = Quat::from_mat4(&frame).normalize().to_axis_angle().1;
        let angle = angle.min(std::f32::consts::TAU - angle);
        let first = self.hung.is_none();
        let rate = if first { 0. } else { (angle - self.angle) / dt };
        let before = std::mem::replace(&mut self.rate, rate);
        (self.hung, self.angle) = (Some(frame), angle);
        if !first && before * rate <= 0. { before.abs() } else { 0. }
    }

    fn shown_angle(&self, alpha: f32) -> f32 {
        if alpha >= 1. { self.angle } else { self.before.0 + (self.angle - self.before.0) * alpha }
    }
}

#[derive(Clone, Default)]
struct CarDamage {
    totals: [f32; ZONES],
    /// The parts that are loose or off. One in its place is not listed: a
    /// `Part` is large, and to look at every part of every car a few times a
    /// frame mostly waited for memory.
    parts: BTreeMap<&'static str, Part>,
    windows: [Glass; 6],
    lights: Vec<bool>,
    field_key: Option<Vec<u32>>,
    velocity: Option<Vec3>,
    acceleration: Vec3,
    shards: Vec<&'static str>,
    /// Wheels the simulation has detached (car +22E4..+22E7) and their flight.
    lost: [bool; 4],
    /// Last attached frames seed the first interval across a wheel loss.
    wheel_frames: Option<[Mat4; 4]>,
    wheels: [Option<LostWheel>; 4],
}

/// A lost wheel: its world frame at the loss and where it is drawn now.
#[derive(Clone, Copy)]
struct LostWheel {
    origin: Mat4,
    /// Centre of spin in the space of the unposed wheel mesh.
    anchor: Vec3,
    /// The wheel's motion on the car (car-local, [`crate::wheel_motion`]) at
    /// the loss: the disc left on the hub keeps it, as 9FA6E0 stops posing all
    /// four wheel nodes of a detached wheel (+22E4+i set).
    hub: Mat4,
    /// The debris body's pose at the loss and now (grid_tools::loose_wheel),
    /// when the world simulates it.
    body: Option<(Mat4, Mat4)>,
    /// AUTHORED fallback flight without body geometry.
    flight: Debris,
    /// [`LostWheel::matrix`] before the latest tick.
    before: Option<Mat4>,
    /// The brake caliper's world frame at the loss: the wheel motion without
    /// the spin (9FA6E0 poses the caliper by steering and travel only).
    caliper_origin: Mat4,
    /// The caliper's motion on the car at the loss (car-local,
    /// [`crate::caliper_motion`]): it stays there while it does not fly.
    caliper_hub: Mat4,
    /// Its debris body's pose at the loss and now, when the car sets
    /// `m_calipers_come_off_with_wheels` (grid_tools::loose_wheel::spawn_caliper);
    /// without it the caliper stays on the hub with the car.
    caliper: Option<(Mat4, Mat4)>,
    /// [`LostWheel::caliper_matrix`] before the latest tick.
    caliper_before: Option<Mat4>,
}
impl LostWheel {
    fn caliper_matrix(&self) -> Option<Mat4> {
        self.caliper
            .map(|(start, now)| now * start.inverse() * self.caliper_origin)
    }

    /// Where the brake caliper is drawn after the loss: the debris when it
    /// flew off, else the hub of the car drawn at `car` in the loss-tick
    /// motion (9FA6E0 poses no node of a detached wheel).
    fn caliper_part(&self, car: Option<Mat4>, alpha: f32) -> Option<Mat4> {
        self.caliper_shown(alpha).or_else(|| Some(car? * self.caliper_hub))
    }

    /// The caliper debris drawn between the last two ticks, if it left.
    fn caliper_shown(&self, alpha: f32) -> Option<Mat4> {
        let now = self.caliper_matrix()?;
        Some(
            self.caliper_before
                .map_or(now, |before| crate::between_poses(before, now, alpha)),
        )
    }

    fn matrix(&self) -> Mat4 {
        match self.body {
            Some((start, now)) => now * start.inverse() * self.origin,
            None => self.flight.matrix(),
        }
    }

    /// Drawn between the last two ticks (main.rs `ShownPoses`).
    fn shown(&self, alpha: f32) -> Mat4 {
        let now = self.matrix();
        self.before.map_or(now, |before| crate::between_wheel_poses(before, now, self.anchor, alpha))
    }

    /// Where a part of this wheel is drawn: the tyre and rim at the debris,
    /// the disc on the hub of the car drawn at `car`, in the loss-tick motion.
    fn part(&self, lost_with_wheel: bool, car: Option<Mat4>, alpha: f32) -> Option<Mat4> {
        if lost_with_wheel {
            Some(self.shown(alpha))
        } else {
            Some(car? * self.hub)
        }
    }
}

/// The damage parts of a Flashback checkpoint (docs/FLASHBACK.md).
#[derive(Clone)]
pub(crate) struct Saved {
    cars: Vec<CarDamage>,
    last_tick: Option<u64>,
}

impl DamageParts {
    /// Car `index`'s smashed windows in `loose_parts::WINDOWS` order (the cockpit filter's
    /// window factor, 0x410600).
    pub(crate) fn smashed_windows(&self, index: usize) -> [bool; 6] {
        self.cars.get(index).map_or([false; 6], |car| car.windows.map(|w| w == Glass::Smashed))
    }

    pub(crate) fn cracked_windows(&self, index: usize) -> [bool; 6] {
        self.cars.get(index).map_or([false; 6], |car| car.windows.map(|w| w == Glass::Cracked))
    }
    /// Read-only lamp cluster state for the optional signal presentation. A
    /// lamp that left with its bumper or wing is out too [I].
    pub(crate) fn light_smashed(&self, index: usize, joint: &str) -> bool {
        let Some(car) = self.cars.get(index) else { return false; };
        if self.detached(index, joint) {
            return true;
        }
        let Some(model) = self.car_model.get(index).and_then(|i|self.models.get(*i)) else {return false;};
        model.layout.as_ref().is_some_and(|layout|layout.lights.iter().enumerate().any(|(i,(joints,_))|car.lights.get(i)==Some(&true)&&joints.iter().any(|name|name==joint)))
    }
    pub(crate) fn checkpoint(&self) -> Saved {
        Saved {
            cars: self.cars.clone(),
            last_tick: self.last_tick,
        }
    }
    /// Back to a checkpoint: parts, swing and lost wheels as saved; glass and
    /// lights are drawn intact again and found anew from the restored
    /// deformation (`present`), shards are removed.
    pub(crate) fn restore(&mut self, saved: &Saved) {
        self.cars = saved.cars.clone();
        for car in &mut self.cars {
            car.windows = Default::default();
            car.lights.clear();
            car.field_key = None;
        }
        self.last_tick = saved.last_tick;
        self.reset = true;
    }

    /// Whether car `car` has lost the part `name`, or one that carries it.
    pub(crate) fn detached(&self, car: usize, name: &str) -> bool {
        let Some(c) = self.cars.get(car) else { return false };
        let off = |part: &str| c.parts.get(part).is_some_and(|p| p.state == State::Detached);
        match self.car_model.get(car).and_then(|&m| self.models.get(m)) {
            Some(model) => model.config.carrier(name, off).is_some(),
            None => off(name),
        }
    }

    /// Car `car`'s parts off their rest place after the tick, for the replay
    /// recording: swing angle or detached world frame.
    pub(crate) fn shown_parts(&self, car: usize) -> Vec<frame::Part> {
        let Some(c) = self.cars.get(car) else {
            return Vec::new();
        };
        c.parts
            .iter()
            .filter_map(|(name, part)| {
                let index = u8::try_from(PARTS.iter().position(|p| p == name)?).ok()?;
                let shown = match part.state {
                    State::Attached => return None,
                    State::Loose => match part.hung {
                        Some(frame) => frame::PartShown::Hung(frame::Pose::from_mat4(frame)),
                        None => frame::PartShown::Loose(part.angle),
                    },
                    State::Detached => frame::PartShown::Detached(frame::Pose::from_mat4(part.world()?)),
                };
                Some(frame::Part { index, shown })
            })
            .collect()
    }

    /// The part was drawn at its world frame this frame (detached).
    pub(crate) fn placed_in_world(&self, entity: Entity) -> bool {
        self.world_placed.contains(&entity)
    }

    #[cfg(test)]
    pub(crate) fn with_lost_wheel(car: usize, wheel: usize) -> Self {
        let mut damage = Self::default();
        damage.cars.resize_with(car + 1, CarDamage::default);
        damage.cars[car].lost[wheel] = true;
        damage
    }

    pub(crate) fn wheel_lost(&self, car: usize, wheel: usize) -> bool {
        self.cars.get(car).is_some_and(|c| c.lost[wheel])
    }

    /// Where car `car`'s wheel `wheel` is drawn once it has come off (world).
    pub(crate) fn lost_wheel(&self, car: usize, wheel: usize) -> Option<Mat4> {
        Some(self.cars.get(car)?.wheels.get(wheel)?.as_ref()?.matrix())
    }
}

/// Model-space joint bounds and grid-frame glass/light anchors.
struct Layout {
    bounds: BTreeMap<String, (Vec3, Vec3)>,
    windows: [Option<[Vec3; 5]>; 6],
    /// Original 12 light records: member joints and grid-frame anchor.
    lights: Vec<(Vec<String>, Vec3)>,
}

/// Light records of 9A5EC0: front records are (pod, glass) of one variant and
/// side; rear records join the plain, brake, reverse and combi lamps.
fn light_records() -> Vec<Vec<String>> {
    let mut out = Vec::new();
    for side in ["fl", "fr"] {
        for variant in ["", "2_", "3_"] {
            out.push(vec![
                format!("light_{variant}pod_{side}"),
                format!("light_{variant}glass_{side}"),
            ]);
        }
    }
    for variant in ["", "2_", "3_"] {
        for side in ["bl", "br"] {
            let mut joints = Vec::new();
            for kind in ["", "brake_", "rev_", "combi_"] {
                joints.push(format!("light_{variant}{kind}pod_{side}"));
                joints.push(format!("light_{variant}{kind}glass_{side}"));
            }
            out.push(joints);
        }
    }
    out
}

/// AUTHORED hinge placement from a part's model-space bounds. Angle limits
/// follow the hinge setup of 9DB0E0 where its numbers read as angles: bonnet
/// 0.5 rad, doors 0.4 rad, boot m_boot_max_angle degrees (clamped to 5), rear
/// centre bumper 0.4 rad, exhaust 0.66 x m_exhaust_swing_multiple. Its wing
/// (0.05) and bumper-corner (0.12/0.14) values are of unknown meaning [I];
/// wings 0.15 rad and corners 0.3 rad are AUTHORED so the hang is visible.
/// Pivot edges and axes are AUTHORED.
fn hinge(part: &str, (min, max): (Vec3, Vec3), config: &Config) -> Option<Hinge> {
    let c = (min + max) * 0.5;
    let (pivot, axis, limit) = match part {
        "bonnet" => (Vec3::new(c.x, max.y, min.z), Vec3::NEG_X, 0.5),
        "boot" => (
            Vec3::new(c.x, max.y, max.z),
            Vec3::X,
            config.boot_max_angle.to_radians(),
        ),
        "door_fl" | "door_bl" => (Vec3::new(max.x, c.y, max.z), Vec3::NEG_Y, 0.4),
        "door_fr" | "door_br" => (Vec3::new(min.x, c.y, max.z), Vec3::Y, 0.4),
        "wing_fl" | "wing_bl" => (Vec3::new(c.x, c.y, min.z), Vec3::Y, 0.15),
        "wing_fr" | "wing_br" => (Vec3::new(c.x, c.y, min.z), Vec3::NEG_Y, 0.15),
        "bumper_fl" | "bumper_bl" => (Vec3::new(min.x, max.y, c.z), Vec3::NEG_Z, 0.3),
        "bumper_fr" | "bumper_br" => (Vec3::new(max.x, max.y, c.z), Vec3::Z, 0.3),
        "bumper_bm" => (Vec3::new(max.x, max.y, c.z), Vec3::Z, 0.4),
        p if EXHAUSTS.contains(&p) => (
            Vec3::new(c.x, max.y, max.z),
            Vec3::X,
            0.66 * config.exhaust_swing_multiple,
        ),
        _ => return None,
    };
    let opening = axis.cross(c - pivot).normalize_or_zero();
    Some(Hinge {
        pivot,
        axis,
        max: limit,
        opening,
    })
}

/// One field car model's description, glass points, part layout and
/// damage textures.
struct ModelDamage {
    config: Config,
    /// `<stem>.ppts` window points (model space) and outward normals per window.
    shards: BTreeMap<String, Vec<(Vec3, Vec3)>>,
    layout: Option<Layout>,
    images: Option<(Handle<Image>, Handle<Image>)>,
    /// Glass and light damage texture names, e.g. `car0/lac_glass_dm.tga`.
    textures: [String; 2],
}

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct Presented;

#[derive(Resource)]
#[cfg_attr(test, derive(Default))]
pub(crate) struct DamageParts {
    /// Per field model (`crate::Field::models`).
    models: Vec<ModelDamage>,
    /// Each car's model index (car 0 is the player).
    car_model: Vec<usize>,
    cars: Vec<CarDamage>,
    last_tick: Option<u64>,
    reset: bool,
    log_zones: bool,
    /// Diagnostic damage of the player car ([`Forced`]).
    forced: Forced,
    cracked: BTreeMap<(AssetId<StandardMaterial>, bool), Handle<StandardMaterial>>,
    shard_assets: Option<(Handle<Mesh>, Handle<StandardMaterial>)>,
    camera: Option<(usize, Vec3, Vec3)>,
    /// A replay is shown: parts, glass and lights are the replayed ones.
    replaying: bool,
    /// Detached parts drawn at their world frame this frame (crate::replay
    /// leaves them there).
    world_placed: Vec<Entity>,
}

/// lac.ppts: count, then 40-byte entries (32-byte name, point count, offset)
/// of point/normal pairs (six f32 each).
fn read_ppts(bytes: &[u8]) -> Result<BTreeMap<String, Vec<(Vec3, Vec3)>>, String> {
    let word = |o: usize| -> Result<u32, String> {
        bytes
            .get(o..o + 4)
            .map(|b| u32::from_le_bytes(b.try_into().unwrap()))
            .ok_or_else(|| "truncated ppts".to_string())
    };
    let count = word(0)? as usize;
    if count > 64 {
        return Err("too many ppts entries".into());
    }
    let mut out: BTreeMap<String, Vec<(Vec3, Vec3)>> = BTreeMap::new();
    for i in 0..count {
        let o = 4 + i * 40;
        let name = bytes.get(o..o + 32).ok_or("truncated ppts name")?;
        let name = String::from_utf8_lossy(name.split(|b| *b == 0).next().unwrap_or(&[]));
        let (points, offset) = (word(o + 32)? as usize, word(o + 36)? as usize);
        if points > 4096 || offset + points * 24 > bytes.len() {
            return Err("ppts points outside file".into());
        }
        let f = |k: usize| f32::from_bits(word(offset + k * 4).unwrap_or(0));
        // "x0_window_f_0" -> window "window_f".
        let window = name
            .split_once('_')
            .map_or(&*name, |(_, rest)| rest)
            .rsplit_once('_')
            .map_or(String::new(), |(window, _)| window.to_string());
        let entry = out.entry(window).or_default();
        for p in 0..points {
            let v: Vec<f32> = (0..6).map(|k| f(p * 6 + k)).collect();
            if v.iter().all(|x| x.is_finite()) {
                entry.push((Vec3::new(v[0], v[1], v[2]), Vec3::new(v[3], v[4], v[5])));
            }
        }
    }
    Ok(out)
}

/// `models` are the field's car models (the player's first) and `car_model`
/// each car's index into them.
pub(crate) fn install(
    app: &mut App,
    root: &Path,
    models: &[grid_tools::car::Car],
    car_model: &[usize],
) {
    let mut out = Vec::new();
    for (m, model) in models.iter().enumerate() {
        let config = match Config::read(root, model) {
            Ok(config) => config,
            Err(error) => {
                warn!("Visual damage parts unavailable; driving continues: {error}");
                return;
            }
        };
        // Open-cockpit cars (b05, cre, df3, fmj, lc7) ship no .ppts: they have
        // no glass to shatter, so a missing file is the normal case, not a
        // fault (GitHub issue 103 reported the warning).
        let shards = match grid_formats::game_fs::read(root.join(model.file(".ppts"))) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(BTreeMap::new()),
            read => read.map_err(|e| e.to_string()).and_then(|b| read_ppts(&b)),
        }
        .unwrap_or_else(|error| {
                warn!("Glass shard points unavailable: {error}");
                BTreeMap::new()
            });
        println!(
            "drive_damage_parts enabled=true{} scalar={} crack_cos={} smash_cos={} smash_light={} front={} rear={} half_width={} roof={} shard_windows={} policy=recovered-zones-authored-motion",
            // Only a non-default model is named, so default logs keep their form.
            if model.is_default() {
                String::new()
            } else {
                format!(" car={model}")
            },
            config.scalar,
            config.crack_cos,
            config.smash_cos,
            config.smash_light,
            config.front,
            config.rear,
            config.half_width,
            config.roof,
            shards.len()
        );
        let prefix = crate::model_prefix(m);
        out.push(ModelDamage {
            config,
            shards,
            layout: None,
            images: None,
            textures: [
                format!("{prefix}{}", model.texture("glass_dm")),
                format!("{prefix}{}", model.texture("lights_dm")),
            ],
        });
    }
    app.insert_resource(DamageParts {
        models: out,
        car_model: car_model.to_vec(),
        cars: Vec::new(),
        last_tick: None,
        reset: false,
        log_zones: crate::settings::diagnostics().damage_zones,
        forced: match crate::settings::diagnostics().damage_force.as_deref().map(Forced::parse) {
            Some(Ok(forced)) => {
                println!("damage_force {forced:?}");
                forced
            }
            Some(Err(error)) => {
                warn!("damage_force ignored: {error}");
                Forced::default()
            }
            None => Forced::default(),
        },
        cracked: BTreeMap::new(),
        shard_assets: None,
        replaying: false,
        world_placed: Vec::new(),
        camera: crate::settings::diagnostics()
            .damage_camera
            .as_deref()
            .and_then(|v| {
                let v: Vec<f32> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
                let target = match v.len() {
                    4 => Vec3::new(0., 0.6, 0.),
                    7 => Vec3::new(v[4], v[5], v[6]),
                    _ => return None,
                };
                (v[0] >= 0.).then(|| (v[0] as usize, Vec3::new(v[1], v[2], v[3]), target))
            }),
    })
    .add_systems(FixedUpdate, tick.after(crate::drive_tick))
    .add_systems(
        Update,
        present
            .after(crate::drive_present)
            .after(crate::replay::control)
            .in_set(Presented),
    )
    .add_systems(Update, shard_specimens.before(present))
    .add_systems(Update, present_lost_wheels.after(crate::drive_present));
}

/// The glass shard mesh and material, made at scene start and registered
/// for the pipeline warm-up, so the first smashed window of any car on any
/// track builds no pipeline mid-race (backlog row 284).
fn shard_specimens(
    mut damage: ResMut<DamageParts>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    specimens: Option<ResMut<crate::pipeline_warmup::WarmSpecimens>>,
) {
    if damage.shard_assets.is_some() {
        return;
    }
    let (mesh, material) = shard_assets(&mut meshes, &mut materials);
    if let Some(mut specimens) = specimens {
        specimens.add(mesh.clone(), material.clone());
    }
    damage.shard_assets = Some((mesh, material));
}

/// AUTHORED glass shard: a small triangle of tinted, blended glass.
fn shard_assets(
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) -> (Handle<Mesh>, Handle<StandardMaterial>) {
    (
        meshes.add(Triangle3d::new(
            Vec3::new(0., 0.03, 0.),
            Vec3::new(-0.025, -0.02, 0.),
            Vec3::new(0.025, -0.015, 0.),
        )),
        materials.add(StandardMaterial {
            base_color: Color::srgba(0.75, 0.85, 0.9, 0.7),
            alpha_mode: AlphaMode::Blend,
            double_sided: true,
            cull_mode: None,
            ..default()
        }),
    )
}

/// Per-car simulation readings for one tick.
struct Reading<'a> {
    pose: Mat4,
    mass: f32,
    velocity: Vec3,
    /// The car's parts object after the tick (9EC9B0 in the simulation).
    parts: &'a grid_tools::loose_parts::Parts,
    /// Car +22E4..+22E7 after the tick (grid_tools::loose_parts wheel rule).
    detached: [bool; 4],
    /// Each wheel's presented world frame (pose x wheel motion) and hub.
    wheel_frames: [Mat4; 4],
    /// The same without the spin phase, of a detached wheel: where its brake
    /// caliper is drawn.
    caliper_frames: [Mat4; 4],
    anchors: [Vec3; 4],
    /// Wheel spins +104 (rad/s).
    spins: [f32; 4],
    /// Car +C754 while a deformation impact is active (+C7A0 = 1).
    strength: Option<f32>,
}

fn reading(runtime: &grid_tools::source_vehicle::Runtime) -> Reading<'_> {
    let owner = &runtime.state.car.owner;
    let f = |o: usize| f32::from_bits(owner.vehicle[o / 4]);
    let v = runtime.velocity();
    let pose = Mat4::from_cols_array(&runtime.pose());
    // The physical pose: a lost wheel's body starts from it
    // (`Runtime::spawn_lost_wheels`), and its parts hang on that body.
    let wheels = runtime.wheels();
    let anchors = wheels.map(|w| Vec3::from_array(w.anchor));
    let wheel_frames = wheels.map(|w| pose * crate::wheel_motion(w));
    let detached = runtime.detached_wheels();
    let caliper_frames = std::array::from_fn(|i| {
        if detached[i] { pose * crate::caliper_motion(wheels[i]) } else { Mat4::IDENTITY }
    });
    Reading {
        pose,
        mass: f32::from_bits(owner.physical[0x3f0 / 4]),
        velocity: Vec3::new(v[0], v[1], v[2]),
        parts: runtime.parts(),
        detached,
        anchors,
        wheel_frames,
        caliper_frames,
        spins: std::array::from_fn(|i| crate::wheel_presentation::angular_speed(runtime, i)),
        strength: (owner.vehicle[0xc7a0 / 4] == 1).then(|| f(0xc754)),
    }
}

/// 98C5C0 maps the wheel parts 0x2E..0x31 (wheel_bl, _br, _fl, _fr; wheel
/// records 0..3 in 9FA6E0) to the records 1, 0, 3, 2, so a lost wheel takes
/// the spin of the other wheel on its axle [D].
const SPIN_RECORD: [usize; 4] = [1, 0, 3, 2];

/// Launch of a lost wheel by 9DC270's state-4 path for a wheel part [D]:
/// while a deformation impact is active (car +C7A0 = 1), a kick of
/// (2.5 + 5 r/255) x clamp(+C754 - 0.25, 0.75, 4) along the normalised
/// (|r - 127.5|, r - 127.5, r - 127.5) / 637.5, and the spin about the axle
/// (part X). [I] the kick is a car-frame velocity added to the car's; the
/// original hands both to its debris-body builder 9DB0E0/9D9F80.
/// AUTHORED: the random bytes (a seeded LCG for the CRT rand). The world
/// simulates the wheel as a body (grid_tools::loose_wheel); this flight
/// (`Debris::step`) is only the fallback without body geometry.
fn launch(r: &Reading, i: usize, seed: u32) -> Debris {
    let mut state = seed;
    let mut random = || {
        state = state.wrapping_mul(0x41c6_4e6d).wrapping_add(12345);
        ((state >> 16) & 255) as f32
    };
    let mut velocity = r.velocity;
    if let Some(strength) = r.strength {
        let k = f32::from_bits(0x3acd_9a67); // 0.0015686 = 0.2 / 127.5
        let x = ((random() - 127.5) * k).abs();
        let y = (random() - 127.5) * k;
        let z = (random() - 127.5) * k;
        let magnitude =
            (random() * f32::from_bits(0x3b80_8081) * 5. + 2.5) * (strength - 0.25).clamp(0.75, 4.);
        let direction = Vec3::new(x, y, z);
        if direction.length_squared() > 0. {
            velocity += r.pose.transform_vector3(direction.normalize() * magnitude);
        }
    }
    let centre = r.wheel_frames[i].transform_point3(r.anchors[i]);
    Debris {
        origin: r.wheel_frames[i],
        centre,
        position: centre,
        velocity,
        rotation: Quat::IDENTITY,
        spin: r.pose.x_axis.truncate() * r.spins[SPIN_RECORD[i]],
        ground: centre.y,
        lift: 0.,
        resting: false,
        panel: None,
    }
}

/// A row-vector body pose as a column-vector transform.
fn row_pose(m: &[[f32; 4]; 4]) -> Mat4 {
    Mat4::from_cols_array(&std::array::from_fn(|i| m[i / 4][i % 4]))
}

pub(crate) fn tick(
    driving: Res<crate::Driving>,
    mut damage: ResMut<DamageParts>,
    mut separations: Option<ResMut<crate::collision_sound::PartSeparations>>,
    mut loose: Option<ResMut<crate::collision_sound::LooseParts>>,
) {
    let ticks = driving.runtime.ticks;
    let damage = &mut *damage;
    // Every fixed step, also one that does not advance: what each part was
    // drawn at before it.
    for car in &mut damage.cars {
        for part in car.parts.values_mut() {
            part.before = (part.angle, part.world(), part.hung);
        }
        for wheel in car.wheels.iter_mut().flatten() {
            wheel.before = Some(wheel.matrix());
            wheel.caliper_before = wheel.caliper_matrix();
        }
    }
    if damage.last_tick.is_some_and(|last| ticks < last) {
        damage.cars.clear();
        damage.reset = true;
    }
    if damage.last_tick == Some(ticks) || driving.failure.is_some() {
        damage.last_tick = Some(ticks);
        return;
    }
    damage.last_tick = Some(ticks);
    if ticks == 0 {
        return;
    }
    let readings: Vec<Reading> = if let Some(opponents) = &driving.opponents {
        std::iter::once(reading(&driving.runtime))
            .chain(
                opponents
                    .multi
                    .cars
                    .iter()
                    .enumerate()
                    .skip(1)
                    .map(|(_, car)| reading(car)),
            )
            .collect()
    } else {
        vec![reading(&driving.runtime)]
    };
    damage.cars.resize_with(readings.len(), CarDamage::default);
    let dt = grid_tools::source_vehicle::DELTA;
    let runtime = &driving.runtime;
    let mut surface = |p: Vec3| runtime.ground_below([p.x, p.y, p.z]);
    // Simulated debris bodies of lost wheels, by (car, wheel).
    let (props, bodies) = match &driving.opponents {
        Some(o) => (o.multi.dynamic_props(), o.multi.bodies()),
        None => (driving.runtime.dynamic_props(), driving.runtime.bodies()),
    };
    let panel_bodies: BTreeMap<(usize, &str), (bool, Mat4)> = props
        .map(|p| p.panel_frames(bodies))
        .unwrap_or_default()
        .into_iter()
        .map(|(car, part, hangs, frame)| ((car, part), (hangs, row_pose(&frame))))
        .collect();
    let caliper_bodies: BTreeMap<(usize, usize), (Mat4, Mat4)> = props
        .map(|p| p.caliper_poses(bodies))
        .unwrap_or_default()
        .into_iter()
        .map(|(car, wheel, start, now)| ((car, wheel), (row_pose(&start), row_pose(&now))))
        .collect();
    let bodies: BTreeMap<(usize, usize), (Mat4, Mat4)> = props
        .map(|p| p.wheel_poses(bodies))
        .unwrap_or_default()
        .into_iter()
        .map(|(car, wheel, start, now)| ((car, wheel), (row_pose(&start), row_pose(&now))))
        .collect();
    for (index, (car, r)) in damage.cars.iter_mut().zip(&readings).enumerate() {
        let previous = car.wheel_frames.replace(r.wheel_frames);
        for i in 0..4 {
            if r.detached[i] && !car.lost[i] {
                car.lost[i] = true;
                let seed = (ticks as u32) ^ (((index * 4 + i) as u32) << 24);
                let mut flight = launch(r, i, seed);
                // The hub rests as high above the track as it left the car.
                if let Some(y) = surface(flight.position) {
                    flight.lift = (flight.position.y - y).max(0.);
                }
                car.wheels[i] = Some(LostWheel {
                    origin: r.wheel_frames[i],
                    hub: r.pose.inverse() * r.wheel_frames[i],
                    body: None,
                    flight,
                    anchor: r.anchors[i],
                    before: previous.map(|frames| frames[i]),
                    caliper_origin: r.caliper_frames[i],
                    caliper_hub: r.pose.inverse() * r.caliper_frames[i],
                    caliper: None,
                    caliper_before: None,
                });
                log_line!(
                    "drive_wheel_detached car={index} tick={ticks} wheel={i} impact_strength={:?}",
                    r.strength
                );
            }
            if let Some(wheel) = &mut car.wheels[i] {
                wheel.body = bodies.get(&(index, i)).copied();
                wheel.caliper = caliper_bodies.get(&(index, i)).copied();
                if wheel.body.is_none() {
                    wheel.flight.step(dt, &mut surface);
                }
            }
        }
    }
    if damage.models.iter().any(|m| m.layout.is_none()) {
        return;
    }
    for (index, (car, r)) in damage.cars.iter_mut().zip(&readings).enumerate() {
        if !r.mass.is_finite() || r.mass <= 0. {
            continue;
        }
        let model = &damage.models[damage.car_model.get(index).copied().unwrap_or(0)];
        let (config, layout) = (&model.config, model.layout.as_ref().unwrap());
        let inverse = r.pose.inverse();
        if let Some(previous) = car.velocity {
            car.acceleration = inverse.transform_vector3((r.velocity - previous) / dt);
        }
        car.velocity = Some(r.velocity);
        // The simulation's part totals since the last tick (the tick's zones).
        let zones: [f32; ZONES] = std::array::from_fn(|z| r.parts.totals[z] - car.totals[z]);
        car.totals = r.parts.totals;
        if damage.log_zones && zones.iter().any(|z| *z > 0.) {
            log_line!(
                "drive_damage_zones car={index} tick={ticks} mass={} zones={zones:?}",
                r.mass
            );
        }
        for change in &r.parts.changes {
            log_line!(
                "drive_damage_part car={index} tick={ticks} part={} state={:?} zone={:.1} threshold={:.1}",
                change.part,
                change.state,
                change.zone,
                change.threshold
            );
        }
        // Follow the simulation's part states (9EC9B0 in loose_parts; a
        // Flashback can also take a part back), or the forced ones.
        let forced = if index == 0 { &damage.forced } else { &Forced::default() };
        for (w, glass) in car.windows.iter_mut().enumerate() {
            if forced.windows[w] > *glass {
                *glass = forced.windows[w];
            }
        }
        // In most ticks no state is new.
        let news = !forced.parts.is_empty() || news(&car.parts, &r.parts.states);
        let states = r.parts.states.iter().filter(|_| news).map(|(&name, &state)| (name, state));
        let states = states
            .filter(|(name, _)| !forced.parts.iter().any(|(f, _)| f == name))
            .chain(forced.parts.iter().copied());
        for (name, state) in states {
            let part = car.parts.entry(name).or_default();
            if part.state == state {
                continue;
            }
            match state {
                State::Attached => *part = Part::default(),
                State::Loose => part.rate = 3.,
                State::Detached => {
                    // 9FF4F0 → 43D850: the part's separation sound, at its
                    // centre (the car's origin without bounds).
                    if let (Some(s), Some(id)) = (separations.as_mut(), grid_tools::speech::part_id(name)) {
                        let at = layout.bounds.get(name).map_or(Vec3::ZERO, |&(min, max)| (min + max) * 0.5);
                        s.0.push((index, id, r.pose.transform_point3(at).to_array()));
                    }
                    // Drawn at its world body (loose_panel); the AUTHORED
                    // flight only without one: carried along, pushed outward
                    // and up.
                    let Some(&(min, max)) = layout.bounds.get(name) else {
                        continue;
                    };
                    let centre = (min + max) * 0.5;
                    let hinged = hinge(name, (min, max), config)
                        .map_or(Mat4::IDENTITY, |h| h.matrix(part.angle));
                    let origin = r.pose * part.hung.take().unwrap_or(hinged);
                    let world = origin.transform_point3(centre);
                    let outward = r.pose.transform_vector3(Vec3::new(
                        centre.x.signum() * 1.5,
                        2.5,
                        centre.z.signum() * 1.0,
                    ));
                    let seed = name.len() as f32;
                    part.debris = Some(Debris {
                        origin,
                        centre: world,
                        position: world,
                        velocity: r.velocity + outward,
                        rotation: Quat::IDENTITY,
                        spin: r.pose.transform_vector3(Vec3::new(
                            seed % 3. - 1.,
                            2.,
                            1.5 - seed % 2.,
                        )) * 2.,
                        ground: r.pose.w_axis.y,
                        lift: 0.,
                        resting: false,
                        // 9D9F80: angular damping 0.5 for the mirrors (0x58, 0x59).
                        panel: Some(Panel::new(
                            origin,
                            (min, max),
                            if name.starts_with("wing_mirror") {
                                0.5
                            } else {
                                0.2
                            },
                        )),
                    });
                }
            }
            part.state = state;
        }
        if news {
            car.parts.retain(|_, part| part.state != State::Attached);
        }
        // A loose part is where its body hangs. Without one (forced damage) an
        // AUTHORED swing: a damped spring around a half-open rest angle,
        // driven by the car's inertial acceleration along the opening
        // direction.
        for (name, part) in &mut car.parts {
            match part.state {
                State::Loose => {
                    let Some(h) = layout
                        .bounds
                        .get(*name)
                        .and_then(|b| hinge(name, *b, config))
                    else {
                        continue;
                    };
                    let body = panel_bodies.get(&(index, *name)).filter(|(hangs, _)| *hangs);
                    let (frame, stopped) = if let Some((_, frame)) = body {
                        let frame = inverse * *frame;
                        (frame, part.hang(frame, dt))
                    } else {
                        let drive = -car.acceleration.dot(h.opening) * 1.5;
                        let stopped = h.swing(&mut part.angle, &mut part.rate, drive, dt);
                        (h.matrix(part.angle), stopped)
                    };
                    // 9FF4F0 → 44E0E0 and the hinge callback 43D870: the sounds of a
                    // part with a body, which only a loose one has here. The stop's
                    // impulse over the part's mass is the speed its centre lost.
                    if let (Some(s), Some(id)) = (loose.as_mut(), grid_tools::speech::part_id(name))
                        && let Some(&(min, max)) = layout.bounds.get(*name)
                    {
                        let centre = (min + max) * 0.5;
                        let at = (r.pose * frame).transform_point3(centre).to_array();
                        s.hanging.push((index, id, at));
                        if stopped > 0. {
                            s.slams.push((index, id, stopped * h.reach(centre), at));
                        }
                    }
                }
                State::Detached => {
                    part.body = panel_bodies.get(&(index, *name)).map(|(_, frame)| *frame);
                    if part.body.is_some() {
                        continue;
                    }
                    if let Some(debris) = &mut part.debris {
                        let flying = !debris.resting;
                        debris.step(dt, &mut surface);
                        if flying && debris.resting {
                            let (face, low, high) = debris.lying(&mut surface).unwrap_or((
                                f32::NAN,
                                f32::NAN,
                                f32::NAN,
                            ));
                            log_line!(
                                "drive_damage_part_rest car={index} tick={ticks} part={name} face={face:.4} low={low:.3} high={high:.3} touching={:.2}",
                                debris.panel.map_or(f32::NAN, |p| p.touching)
                            );
                        }
                    }
                }
                State::Attached => {}
            }
        }
    }
}

/// Whether the simulation's states differ from a car's table, which lists
/// only the parts that are loose or off; both are sorted by name.
fn news(parts: &BTreeMap<&'static str, Part>, states: &BTreeMap<&'static str, State>) -> bool {
    let off = states.iter().filter(|(_, state)| **state != State::Attached);
    !off.map(|(name, state)| (*name, *state)).eq(parts.iter().map(|(name, part)| (*name, part.state)))
}

/// The exterior part whose drawn state a player's draw takes. Every frame
/// 9E99B0 copies the node matrix of wing mirror 0x58/0x59 onto the cockpit
/// glass `int_reflection_l`/`_r`, and hides that glass while the mirror is
/// detached (record states 4 and 5) [D]. Here the glass follows the mirror's
/// hinge, its ride on a loose door and its loss. The cockpit doors and
/// windows (`int_door_fl`, `int_window_fl`, ...) already carry their exterior
/// part's name; the centre mirror and every exterior part keep their own.
pub(crate) fn followed(interior: bool, joint: &str) -> &str {
    match (interior, joint) {
        (true, "reflection_l") => "wing_mirror_l",
        (true, "reflection_r") => "wing_mirror_r",
        (_, joint) => joint,
    }
}

/// A cockpit draw that [`followed`] maps to an exterior part takes that
/// part's dents as well as its pose: the side mirror glass is the exterior
/// mirror's own glass seen from the seat, so a dented housing must not leave
/// it behind (row 178). Every other cockpit draw keeps its rest shape.
pub(crate) fn takes_exterior_dents(joint: &str) -> bool {
    followed(true, joint) != joint
}

/// 9E99B0's hiding of a cockpit draw: its mirror glass while the wing
/// mirror it follows is detached (`housing_lost`), and every draw in a
/// [`crate::cockpit::Slots`] slot while that slot's window is smashed: the
/// centre mirror, the wipers and the windscreen with window 0x51, each side
/// and rear window with its own [D].
fn cockpit_hidden(slots: crate::cockpit::Slots, windows: &[Glass; 6], housing_lost: bool) -> bool {
    housing_lost || slots.panes().any(|w| windows[w] == Glass::Smashed)
}

/// A part as drawn: its state, swing angle and frame (a detached part's in the
/// world, a loose part's relative to the car when it has a body), from the
/// live part between the last two ticks or from the replayed car.
fn drawn(
    car: &CarDamage,
    replayed: Option<&frame::Car>,
    name: &str,
    alpha: f32,
) -> Option<(State, f32, Option<Mat4>)> {
    match replayed {
        Some(c) => {
            let index = PARTS.iter().position(|p| *p == name)?;
            let p = c.parts.iter().find(|p| usize::from(p.index) == index)?;
            Some(match p.shown {
                frame::PartShown::Loose(angle) => (State::Loose, angle, None),
                frame::PartShown::Hung(frame) => (State::Loose, 0., Some(frame.to_mat4())),
                frame::PartShown::Detached(pose) => (State::Detached, 0., Some(pose.to_mat4())),
            })
        }
        None => car
            .parts
            .get(name)
            .filter(|p| p.state != State::Attached)
            .map(|p| {
                let frame = match p.state {
                    State::Loose => p.shown_hung(alpha),
                    _ => p.shown_world(alpha),
                };
                (p.state, p.shown_angle(alpha), frame)
            }),
    }
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)] // Explicit Bevy resource/component ownership.
fn present(
    mut commands: Commands,
    driving: Res<crate::Driving>,
    mut damage: ResMut<DamageParts>,
    source: Res<crate::Car>,
    time: Res<Time>,
    mut parts: PartQuery,
    mut shards: Query<
        (Entity, &mut Shard, &mut Transform),
        (Without<Joint>, Without<crate::ViewerCamera>),
    >,
    mut camera: Single<&mut Transform, (With<crate::ViewerCamera>, Without<Joint>, Without<Shard>)>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut glass: Option<ResMut<crate::collision_sound::GlassBreaks>>,
    own: OwnCarView,
) {
    let _timer = grid_tools::perf::Timer::start(grid_tools::perf::Stage::DamageParts);
    // What the view draws of the player car (docs/CAMERA_VIEWS.md "Own car per view").
    let (cameras, replay, cockpit, slots) = own;
    let view = crate::camera::own_car(cameras.as_deref(), replay.as_deref(), cockpit.is_some());
    let active = cockpit.as_ref().map_or(&[][..], |c| &c.active[..]);
    let damage = &mut *damage;
    for m in 0..damage.models.len() {
        if damage.models[m].layout.is_none() {
            damage.models[m].layout = Some(layout(&parts, m, &damage.car_model));
        }
    }
    let runtimes: Vec<&grid_tools::source_vehicle::Runtime> = std::iter::once(&driving.runtime)
        .chain(
            driving
                .opponents
                .iter()
                .flat_map(|o| o.multi.cars.iter().skip(1)),
        )
        .collect();
    damage.cars.resize_with(runtimes.len(), CarDamage::default);
    // A replay shows the replayed parts, glass and lights (docs/REPLAY.md);
    // glass and lights are found from the replayed deformation, at its start
    // without shards, and from the live deformation again after it.
    let replayed = replay
        .as_deref()
        .and_then(|r| r.session.as_ref())
        .map(|s| s.shown.as_ref());
    if replayed.is_some() != damage.replaying {
        damage.replaying = replayed.is_some();
        for car in &mut damage.cars {
            car.field_key = None;
        }
        if !damage.replaying {
            for car in &mut damage.cars {
                car.windows = Default::default();
                car.lights.clear();
            }
            damage.reset = true;
        }
    }
    let replayed = replayed.flatten();
    let replaying = damage.replaying;
    // Glass and lights from each car's deformation field, when it changes.
    let mut new_shards = Vec::new();
    let mut reverted = false;
    for (index, (car, runtime)) in damage.cars.iter_mut().zip(&runtimes).enumerate() {
        if !runtime.deformation_enabled || runtime.ticks == 0 {
            continue;
        }
        let owner = &runtime.state.car.owner.vehicle;
        // Live, an unchanged field needs no read (`Field::unchanged`).
        if !replaying
            && car
                .field_key
                .as_ref()
                .is_some_and(|key| grid_tools::body_deformation::Field::unchanged(owner, key))
        {
            continue;
        }
        let Ok(mut field) = grid_tools::body_deformation::Field::read(owner) else {
            continue;
        };
        if replaying {
            // Before the first replayed frame nothing changes.
            let Some(recorded) = replayed
                .and_then(|s| s.cars.get(index))
                .and_then(|c| c.deformation.as_ref())
            else {
                continue;
            };
            let Ok(at) = field.with_current(&recorded.nodes, recorded.active) else {
                continue;
            };
            field = at;
        }
        let model = &damage.models[damage.car_model.get(index).copied().unwrap_or(0)];
        let (config, layout) = (&model.config, model.layout.as_ref().unwrap());
        let key = field.key();
        if car.field_key.as_ref() == Some(&key) {
            continue;
        }
        // The first look after a start or a checkpoint finds glass anew
        // without sound.
        let heard = car.field_key.is_some();
        car.field_key = Some(key);
        let moved = |points: &[Vec3]| -> Option<Vec<Vec3>> {
            let queries: Vec<[f32; 4]> = points.iter().map(|p| [p.x, p.y, p.z, 1.]).collect();
            let deltas = field.displacements(&queries).ok()?;
            Some(
                points
                    .iter()
                    .zip(deltas)
                    .map(|(p, d)| *p + Vec3::from(d))
                    .collect(),
            )
        };
        for (w, anchors) in layout.windows.iter().enumerate() {
            let Some(rest) = anchors else { continue };
            let Some(now) = moved(rest) else { continue };
            let now: [Vec3; 5] = std::array::from_fn(|k| now[k]);
            let state = glass_state(rest, &now, config, config.crack_only[w]);
            if replaying {
                // The replayed time's glass: back to intact on a rewind.
                reverted |= state < car.windows[w];
                if heard && state == Glass::Smashed && car.windows[w] != Glass::Smashed {
                    new_shards.push((index, WINDOWS[w].0));
                }
                car.windows[w] = state;
                continue;
            }
            if state > car.windows[w] {
                car.windows[w] = state;
                log_line!(
                    "drive_damage_glass car={index} tick={} window={} state={state:?}",
                    runtime.ticks,
                    WINDOWS[w].0
                );
                if state == Glass::Smashed {
                    new_shards.push((index, WINDOWS[w].0));
                }
                if heard && let Some(glass) = glass.as_mut() {
                    glass.0.push((index, w, state == Glass::Smashed));
                }
            }
        }
        car.lights.resize(layout.lights.len(), false);
        for (l, (joints, anchor)) in layout.lights.iter().enumerate() {
            if car.lights[l] && !replaying {
                continue;
            }
            if let Some(now) = moved(&[*anchor]) {
                let distance = now[0].distance(*anchor);
                if replaying {
                    let smashed = distance > config.smash_light;
                    reverted |= car.lights[l] && !smashed;
                    car.lights[l] = smashed;
                    continue;
                }
                if distance > config.smash_light {
                    car.lights[l] = true;
                    log_line!(
                        "drive_damage_light car={index} tick={} cluster={} displacement={distance:.3}",
                        runtime.ticks,
                        joints.first().map_or("", String::as_str)
                    );
                }
            }
        }
    }
    // Materials and visibility back to intact (a checkpoint, a replay's
    // start, rewind or end); this frame's drawing applies the damage again.
    let restored = damage.reset || reverted;
    if restored {
        damage.reset = false;
        for (entity, .., mut visibility, material, original, _) in &mut parts {
            *visibility = Visibility::Inherited;
            if let (Some(original), Some(mut material)) = (original, material) {
                material.0 = original.0.clone();
                commands.entity(entity).remove::<Original>();
            }
        }
        for (entity, ..) in &shards {
            commands.entity(entity).despawn();
        }
    }
    let images: Vec<(Handle<Image>, Handle<Image>)> = damage
        .models
        .iter_mut()
        .map(|model| {
            let textures = &model.textures;
            model
                .images
                .get_or_insert_with(|| {
                    let mut load = |name: &str| {
                        source
                            .textures
                            .get(name)
                            .and_then(|dds| {
                                crate::texture_upload::image(
                                    dds,
                                    ImageSampler::Default,
                                    RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
                                )
                                .ok()
                            })
                            .map_or_else(Handle::default, |image| images.add(image))
                    };
                    (load(&textures[0]), load(&textures[1]))
                })
                .clone()
        })
        .collect();
    // Drawn with the cars between the ticks (main.rs `ShownPoses`).
    let poses: Vec<Mat4> = runtimes
        .iter()
        .enumerate()
        .map(|(car, r)| driving.shown_pose(car).unwrap_or_else(|| Mat4::from_cols_array(&r.pose())))
        .collect();
    // Most cars have every part in its place: their draws need no look at the parts.
    let whole: Vec<bool> = damage
        .cars
        .iter()
        .enumerate()
        .map(|(index, car)| match replayed.and_then(|s| s.cars.get(index)) {
            Some(shown) => shown.parts.is_empty(),
            None => car.parts.is_empty(),
        })
        .collect();
    // An opponent without any damage: each of its draws is only shown.
    let intact: Vec<bool> = damage
        .cars
        .iter()
        .zip(&whole)
        .enumerate()
        .map(|(index, (car, &whole))| {
            index != 0 && whole && car.windows.iter().all(|w| *w == Glass::Intact) && !car.lights.contains(&true)
        })
        .collect();
    let mut world_placed = Vec::new();
    for (
        entity,
        joint,
        moving,
        opponent,
        ..,
        mut transform,
        mut visibility,
        material,
        original,
        interior,
    ) in &mut parts
    {
        let (index, rest) = match (moving, opponent) {
            (Some(m), _) => (0, m.rest),
            (_, Some(o)) => (o.car, o.rest),
            _ => continue,
        };
        let Some(car) = damage.cars.get(index) else {
            continue;
        };
        if intact[index] && !interior {
            if *visibility != Visibility::Inherited {
                *visibility = Visibility::Inherited;
            }
            continue;
        }
        let m = damage.car_model.get(index).copied().unwrap_or(0);
        let (config, layout) = (
            &damage.models[m].config,
            damage.models[m].layout.as_ref().unwrap(),
        );
        let name = followed(interior, joint.0.as_str());
        let alpha = driving.shown.alpha;
        let replayed_car = replayed.and_then(|s| s.cars.get(index));
        let whole = whole[index];
        let own = if whole { None } else { drawn(car, replayed_car, name, alpha) };
        // Its wing mirror is off: the cockpit mirror glass keeps its frame.
        let lost_housing = own.is_some_and(|(state, ..)| state == State::Detached) && name != joint.0;
        // The nearest of the part and its parents (9D6340: a door's window and
        // mirror, the boot's spoiler, a bumper's or wing's lights) that hangs
        // or is off carries it.
        let off = |part: &str| {
            drawn(car, replayed_car, part, alpha).is_some_and(|(state, ..)| state != State::Attached)
        };
        let carrier = if whole || lost_housing { None } else { config.carrier(name, off) };
        let model = carrier.and_then(|part| match drawn(car, replayed_car, part, alpha)? {
            (State::Detached, _, world) => {
                if world.is_some() {
                    world_placed.push(entity);
                }
                world
            }
            (_, _, Some(frame)) => Some(poses[index] * frame),
            (_, angle, None) => {
                let h = hinge(part, *layout.bounds.get(part)?, config)?;
                Some(poses[index] * h.matrix(angle))
            }
        });
        if let Some(model) = model {
            *transform = Transform::from_matrix(model * rest);
        }
        // The mirrors a cockpit's mirror glass follows are neither window nor light.
        let glass = if let Pane::Window(w) = joint.1 { car.windows[w] } else { Glass::Intact };
        let broken = if interior {
            cockpit_hidden(slots.get(entity).copied().unwrap_or_default(), &car.windows, lost_housing)
        } else {
            glass == Glass::Smashed
        };
        let hidden = broken || (index == 0 && !view.shows(interior, name, active));
        let target = if hidden {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
        if *visibility != target {
            *visibility = target;
        }
        let light = joint.1 == Pane::Light
            && layout
                .lights
                .iter()
                .zip(&car.lights)
                .any(|((joints, _), smashed)| *smashed && joints.iter().any(|j| j == name));
        if (glass == Glass::Cracked || light) && (original.is_none() || restored)
            && let Some(mut material) = material
        {
            let base = material.0.clone();
            let texture = if light { &images[m].1 } else { &images[m].0 };
            if *texture == Handle::default() {
                continue;
            }
            let cracked = damage
                .cracked
                .entry((base.id(), light))
                .or_insert_with(|| {
                    let mut m = materials.get(&base).cloned().unwrap_or_default();
                    m.base_color_texture = Some(texture.clone());
                    materials.add(m)
                })
                .clone();
            material.0 = cracked;
            commands.entity(entity).insert(Original(base));
        }
    }
    damage.world_placed = world_placed;
    // AUTHORED glass shards from the lac.ppts points of a smashed window.
    if !new_shards.is_empty() {
        let (mesh, material) = damage
            .shard_assets
            .get_or_insert_with(|| shard_assets(&mut meshes, &mut materials))
            .clone();
        for (index, window) in new_shards {
            // A replayed window bursts at the replayed car.
            let shown = replayed.and_then(|s| s.cars.get(index));
            let pose = shown.map_or(poses[index], |c| c.drawn_pose());
            let velocity = shown.map_or_else(|| damage.cars[index].velocity.unwrap_or_default(), |c| c.velocity);
            let m = damage.car_model.get(index).copied().unwrap_or(0);
            for (k, (point, normal)) in damage.models[m]
                .shards
                .get(window)
                .into_iter()
                .flatten()
                .enumerate()
            {
                let spread = ((k * 37 % 11) as f32 / 11.) - 0.5;
                let v = velocity
                    + pose.transform_vector3(
                        *normal * (1.2 + spread) + Vec3::new(spread, 1., -spread),
                    );
                commands.spawn((
                    Name::new(format!("glass shard car{index} {window}")),
                    Mesh3d(mesh.clone()),
                    MeshMaterial3d(material.clone()),
                    Transform::from_translation(pose.transform_point3(*point))
                        .with_rotation(Quat::from_rotation_y(k as f32)),
                    Shard {
                        velocity: v,
                        age: 0.,
                    },
                ));
            }
            damage.cars[index].shards.push(window);
        }
    }
    // Diagnostic validation view: GRID_DAMAGE_CAMERA=car,x,y,z[,tx,ty,tz]
    // places the camera at a car-local point looking at that car (or at the
    // car-local target).
    if let Some((car, eye, target)) = damage.camera
        && let Some(pose) = poses.get(car)
    {
        **camera = Transform::from_translation(pose.transform_point3(eye))
            .looking_at(pose.transform_point3(target), Vec3::Y);
    }
    let dt = time.delta_secs().min(0.1);
    for (entity, mut shard, mut transform) in &mut shards {
        shard.age += dt;
        if shard.age > 1.5 {
            commands.entity(entity).despawn();
            continue;
        }
        shard.velocity.y -= 9.81 * dt;
        transform.translation += shard.velocity * dt;
        transform.rotate_local_x(6. * dt);
    }
}

type OwnCarView<'w, 's> = (
    Option<Res<'w, crate::camera::Cameras>>,
    Option<Res<'w, crate::replay::Replay>>,
    Option<Res<'w, crate::cockpit::Cockpit>>,
    Query<'w, 's, &'static crate::cockpit::Slots>,
);
type PartQuery<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static Joint,
        Option<&'static crate::MovingPart>,
        Option<&'static crate::OpponentPart>,
        Option<&'static crate::DeformingPart>,
        Option<&'static crate::OpponentDeforming>,
        &'static Aabb,
        &'static mut Transform,
        &'static mut Visibility,
        Option<&'static mut MeshMaterial3d<StandardMaterial>>,
        Option<&'static Original>,
        Has<crate::cockpit::InteriorPart>,
    ),
    (With<Mesh3d>, Without<Shard>, Without<crate::ViewerCamera>),
>;

/// Joint bounds from the player's draws (mesh bounds through each draw's rest
/// matrix) and grid-frame glass/light anchors from its source meshes.
/// Field model `m`'s layout, from the player's parts (model 0) or from the
/// first opponent that drives the model.
fn layout(parts: &PartQuery, m: usize, car_model: &[usize]) -> Layout {
    let mut bounds: BTreeMap<String, (Vec3, Vec3)> = BTreeMap::new();
    let mut grid: BTreeMap<String, (Vec3, Vec3)> = BTreeMap::new();
    let first = car_model.iter().position(|&c| c == m).unwrap_or(0);
    for (_, joint, moving, opponent, deforming, opponent_deforming, aabb, ..) in parts {
        let (rest, deforming) = match (moving, opponent) {
            (Some(moving), _) if first == 0 => (moving.rest, deforming),
            (_, Some(o)) if first != 0 && o.car == first => {
                (o.rest, opponent_deforming.map(|d| &d.0))
            }
            _ => continue,
        };
        let (lo, hi) = (Vec3::from(aabb.min()), Vec3::from(aabb.max()));
        let entry = bounds
            .entry(joint.0.clone())
            .or_insert((Vec3::INFINITY, Vec3::NEG_INFINITY));
        for k in 0..8 {
            let corner = Vec3::new(
                if k & 1 == 0 { lo.x } else { hi.x },
                if k & 2 == 0 { lo.y } else { hi.y },
                if k & 4 == 0 { lo.z } else { hi.z },
            );
            let p = rest.transform_point3(corner);
            entry.0 = entry.0.min(p);
            entry.1 = entry.1.max(p);
        }
        if let Some(deforming) = deforming
            && let Some(bevy::mesh::VertexAttributeValues::Float32x3(points)) =
                deforming.source.attribute(Mesh::ATTRIBUTE_POSITION)
        {
            let entry = grid
                .entry(joint.0.clone())
                .or_insert((Vec3::INFINITY, Vec3::NEG_INFINITY));
            for p in points {
                let p = deforming.raw_bind.transform_point3(Vec3::from(*p));
                entry.0 = entry.0.min(p);
                entry.1 = entry.1.max(p);
            }
        }
    }
    let windows = WINDOWS.map(|(name, _)| {
        let (min, max) = *grid.get(name)?;
        Some(grid_tools::loose_parts::glass_anchors(min.to_array(), max.to_array()).map(Vec3::from))
    });
    let lights = light_records()
        .into_iter()
        .filter_map(|joints| {
            let centres: Vec<Vec3> = joints
                .iter()
                .filter_map(|j| grid.get(j))
                .map(|(a, b)| (*a + *b) * 0.5)
                .collect();
            (!centres.is_empty()).then(|| {
                let anchor = centres.iter().sum::<Vec3>() / centres.len() as f32;
                (joints, anchor)
            })
        })
        .collect();
    let bounds = bounds
        .into_iter()
        .filter(|(name, _)| PARTS.contains(&name.as_str()) || name.starts_with("window"))
        .collect();
    Layout {
        bounds,
        windows,
        lights,
    }
}

/// Draw a lost wheel (and its tyre) at its debris body instead of on the car.
/// The disc stays on the hub with the car, held in the wheel motion of the
/// loss tick (`LostWheel::hub`): 9FA6E0 poses no node of a detached wheel, so
/// the original's disc freezes where the wheel last left it. On a car that
/// sets `m_calipers_come_off_with_wheels` (df3, je4) the brake caliper flies
/// as debris of its own (`LostWheel::caliper`); elsewhere it stays on the hub
/// with the car, where the loss tick left it (`LostWheel::caliper_hub`). A
/// replay keeps the caliper on the hub: its frames do not record the caliper
/// debris.
#[allow(clippy::type_complexity)]
fn present_lost_wheels(
    driving: Res<crate::Driving>,
    damage: Res<DamageParts>,
    mut parts: Query<
        (&crate::MovingPart, Option<&crate::Caliper>, &mut Transform),
        Without<crate::OpponentPart>,
    >,
    mut opponents: Query<
        (&crate::OpponentPart, Option<&crate::Caliper>, &mut Transform),
        Without<crate::MovingPart>,
    >,
) {
    let _timer = grid_tools::perf::Timer::start(grid_tools::perf::Stage::DamageParts);
    // Nearly always every car has all its wheels, and no part moves here.
    if damage.cars.iter().all(|car| car.wheels.iter().all(Option::is_none)) {
        return;
    }
    let alpha = driving.shown.alpha;
    let place = |car: usize, wheel: Option<usize>, flies: bool, caliper: Option<&crate::Caliper>| {
        let wheels = &damage.cars.get(car)?.wheels;
        if let Some(&crate::Caliper(i)) = caliper {
            if damage.replaying {
                return None;
            }
            return wheels[i].as_ref()?.caliper_part(driving.shown_pose(car), alpha);
        }
        let lost = wheels[wheel?].as_ref()?;
        lost.part(flies, driving.shown_pose(car), alpha)
    };
    for (part, caliper, mut transform) in &mut parts {
        if let Some(matrix) = place(0, part.wheel, part.lost_with_wheel, caliper) {
            *transform = Transform::from_matrix(matrix * part.rest);
        }
    }
    for (part, caliper, mut transform) in &mut opponents {
        if let Some(matrix) = place(part.car, part.wheel, part.lost_with_wheel, caliper) {
            *transform = Transform::from_matrix(matrix * part.rest);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn lamp_signal_gate_uses_source_cluster_membership_and_reset() {
        let model=ModelDamage {config:config(),shards:BTreeMap::new(),images:None,textures:Default::default(),layout:Some(Layout {
            bounds:BTreeMap::new(),windows:[None;6],lights:vec![(vec!["light_brake_pod_bl".into(),"light_brake_glass_bl".into()],Vec3::ZERO),(vec!["light_pod_fl".into()],Vec3::ZERO)]
        })};
        let mut damage=DamageParts {models:vec![model],car_model:vec![0,0],cars:vec![CarDamage {lights:vec![true,false],..Default::default()},CarDamage::default()],last_tick:None,reset:false,log_zones:false,forced:Forced::default(),cracked:BTreeMap::new(),shard_assets:None,camera:None,replaying:false,world_placed:Vec::new()};
        assert!(damage.light_smashed(0,"light_brake_pod_bl"));assert!(damage.light_smashed(0,"light_brake_glass_bl"));
        // Source cluster ordinal is compacted away here; actual semantic membership is authoritative.
        let member=crate::lamp_signals::runtime::member("x2_light_brake_pod_bl",2).unwrap();
        assert!(damage.light_smashed(0,&member));assert!(!damage.light_smashed(1,&member));
        assert!(!damage.light_smashed(0,"light_pod_fl"));assert!(!damage.light_smashed(1,"light_brake_pod_bl"));assert!(!damage.light_smashed(9,"light_brake_pod_bl"));
        // Consume this real compact layout through the actual lamp projection system.
        let mut app=App::new();app.init_resource::<Assets<StandardMaterial>>().init_resource::<crate::lamp_signals::runtime::State>().init_resource::<crate::lamp_signals::runtime::Owners>();
        let bank=crate::lamp_association::BankKey {source:"actual_fixture_high".into(),resource:"same_lights_on.tga".into()};
        app.insert_resource(crate::lamp_signals::Atlas([(bank.clone(),Handle::default())].into_iter().collect()));
        app.world_mut().resource_mut::<crate::lamp_signals::runtime::State>().constant(crate::lamp_signals::Mode::Brake,2);
        let base=app.world_mut().resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial::default());
        let receipt=crate::lamp_association::Receipt {bank,geometry_source:"fixture_geometry".into(),namespaced_texture:"fixture_namespace/same_lights_on.tga".into(),section:crate::lamp_sections::Section {semantic:121,palette:9,signal:crate::lamp_sections::Signal::Own(crate::lamp_sections::Role::Brake),cluster:6,lod:2,node:3,bundle:"LOD2_".into(),draw:"actual_fixture_draw".into(),material:"Rear Lights Pod".into(),joint:"x2_light_brake_pod_bl".into()}};
        let entities:Vec<_>=(0..2).map(|slot|app.world_mut().spawn((crate::lamp_signals::runtime::Receiver::from_receipt(slot,&receipt).unwrap(),MeshMaterial3d(base.clone()))).id()).collect();
        app.insert_resource(damage).add_systems(Update,crate::lamp_signals::runtime::project);app.update();
        for (slot,entity) in entities.into_iter().enumerate(){let handle=&app.world().get::<MeshMaterial3d<StandardMaterial>>(entity).unwrap().0;let material=app.world().resource::<Assets<StandardMaterial>>().get(handle).unwrap();assert_eq!(material.emissive,if slot==0{LinearRgba::BLACK}else{LinearRgba::rgb(0.7,0.7,0.7)});}
        damage=app.world_mut().remove_resource::<DamageParts>().unwrap();
        let saved=damage.checkpoint();damage.restore(&saved);assert!(!damage.light_smashed(0,"light_brake_pod_bl"));
    }
    use super::*;

    #[test]
    fn layout_includes_meshes_without_standard_material() {
        #[derive(Resource, Default)]
        struct Observed(BTreeMap<String, (Vec3, Vec3)>);
        fn observe(parts: PartQuery, mut output: ResMut<Observed>) {
            output.0 = layout(&parts, 0, &[0]).bounds;
        }
        let mut app = App::new();
        app.init_resource::<Observed>().add_systems(Update, observe);
        for (name, x, standard) in [("x0_door_fl", 2., false), ("x0_boot", 0., true)] {
            let mut entity = app.world_mut().spawn((
                Joint::new(name),
                crate::MovingPart {
                    rest: Mat4::from_translation(Vec3::new(x, 0., 0.)),
                    wheel: None,
                    lost_with_wheel: false,
                },
                Aabb::from_min_max(Vec3::splat(-1.), Vec3::ONE),
                Transform::default(),
                Visibility::Inherited,
                Mesh3d(Handle::default()),
            ));
            if standard {
                entity.insert(MeshMaterial3d(Handle::<StandardMaterial>::default()));
            }
        }
        app.update();
        let observed = app.world().resource::<Observed>();
        assert_eq!(observed.0["door_fl"], (Vec3::new(1., -1., -1.), Vec3::new(3., 1., 1.)));
        assert_eq!(observed.0["boot"], (Vec3::splat(-1.), Vec3::ONE));
    }

    /// A joint's kind of glass is what its followed name says, in and out of
    /// the cockpit.
    #[test]
    fn a_joint_knows_its_glass() {
        let old = |name: &str| {
            (WINDOWS.iter().position(|(w, _)| *w == name), name.contains("glass") && name.starts_with("light_"))
        };
        let names = WINDOWS.iter().map(|(w, _)| *w).chain(PARTS.iter().copied());
        for name in names.chain(["light_glass_fl", "light_pod_fl", "glass_light", "reflection_l", "reflection_r", "main_body"]) {
            let joint = Joint::new(&format!("x0_{name}"));
            assert_eq!(joint.0, name);
            for interior in [false, true] {
                let (window, light) = old(followed(interior, name));
                let new = match joint.1 {
                    Pane::Window(w) => (Some(w), false),
                    Pane::Light => (None, true),
                    Pane::None => (None, false),
                };
                assert_eq!(new, (window, light), "{name}");
            }
        }
    }

    fn config() -> Config {
        Config {
            disabled: false,
            scalar: 4.,
            bonnet: Some(3.),
            boot: Some(2.5),
            canopy_swing: [9999.; 2],
            canopies: [36.; 5],
            boot_max_angle: 5.,
            boot_counterweighted: true,
            exhaust: Rule {
                swing: Some(5.),
                detach: Some(6.),
            },
            exhaust_swing_multiple: 1.,
            front_doors: Some(5.),
            rear_doors: None,
            front_wings: Rule {
                swing: Some(4.),
                detach: Some(4.2),
            },
            rear_wings: Rule::default(),
            mirrors_detach: Some(5.),
            front_bumper_detach: Some(2.8),
            rear_bumper_detach: Some(2.5),
            front_bumper_side: Rule {
                swing: Some(2.),
                detach: Some(2.5),
            },
            rear_bumper_side: Rule {
                swing: Some(2.5),
                detach: Some(2.5),
            },
            crack_cos: 0.999903,
            smash_cos: 0.999391,
            smash_light: 0.1,
            crack_only: [false; 6],
            front: 0.38,
            rear: -1.2,
            half_width: 0.9,
            roof: 1.4,
            parents: vec![("window_fl", "door_fl"), ("light_pod_fl", "wing_fl")],
            mirror_holders: [None; 2],
            wheel_detach: 6.,
            calipers_with_wheels: false,
        }
    }
    #[test]
    fn a_swinging_part_reports_the_speed_its_stop_takes() {
        let h = Hinge { pivot: Vec3::new(0., 1., 0.), axis: Vec3::X, max: 0.5, opening: Vec3::Y };
        assert!((h.reach(Vec3::new(3., 1., 0.8)) - 0.8).abs() < 1e-6);
        // At rest half open nothing strikes a stop, and a small shake stays free.
        let (mut angle, mut rate) = (0.25, 0.);
        assert_eq!(h.swing(&mut angle, &mut rate, 0., 0.01), 0.);
        assert_eq!((angle, rate), (0.25, 0.));
        // The kick of coming loose (3 rad/s) reaches the open stop once.
        rate = 3.;
        let hits: Vec<f32> = (0..300).map(|_| h.swing(&mut angle, &mut rate, 0., 0.01)).filter(|x| *x > 0.).collect();
        assert_eq!(hits.len(), 1, "{hits:?}");
        assert!((2. ..4.).contains(&hits[0]), "{hits:?}");
        assert!((0. ..=0.5).contains(&angle));
        // Held against a stop by a steady push it does not keep reporting hard hits.
        let last = (0..600).map(|_| h.swing(&mut angle, &mut rate, 30., 0.01)).last().unwrap();
        assert!(last * 0.8 < 0.3, "{last}");
    }

    #[test]
    fn a_lost_wheel_launches_with_the_axle_partner_spin_and_the_impact_kick() {
        let pose = Mat4::from_rotation_y(0.5) * Mat4::IDENTITY;
        let pose = Mat4::from_translation(Vec3::new(5., 1., -3.)) * pose;
        let mut r = Reading {
            pose,
            mass: 1140.,
            velocity: Vec3::new(0., 0., 20.),
            parts: &Default::default(),
            detached: [false, false, true, false],
            wheel_frames: [pose; 4],
            caliper_frames: [pose; 4],
            anchors: [Vec3::new(1., 0.3, 2.); 4],
            spins: [10., 20., 30., 40.],
            strength: None,
        };
        // No active impact: the car's velocity and the front-right record's spin.
        let quiet = launch(&r, 2, 7);
        assert_eq!(quiet.velocity, r.velocity);
        assert_eq!(quiet.spin, pose.x_axis.truncate() * 40.);
        assert_eq!((quiet.position, quiet.ground), (pose.transform_point3(r.anchors[2]), 1.3));
        // An impact of strength 2: kick 2.5..7.5 x 1.75, outward along local +X.
        r.strength = Some(2.);
        let kicked = launch(&r, 2, 7);
        let local = pose
            .inverse()
            .transform_vector3(kicked.velocity - r.velocity);
        assert!(
            (2.5 * 1.75..=7.5 * 1.75).contains(&local.length()),
            "{local}"
        );
        assert!(local.x >= 0.);
        // The impact factor is clamped to 0.75..4.
        r.strength = Some(100.);
        let hard = launch(&r, 2, 7);
        let ratio = (hard.velocity - r.velocity).length() / (kicked.velocity - r.velocity).length();
        assert!((ratio - 4. / 1.75).abs() < 1e-4, "{ratio}");
    }

    /// A detached part lands on the track below it (owner's report of 23
    /// October 2026: parts asleep in the air). Launched 2 m above a road
    /// that falls 1 m per 2 m ahead, it comes to rest on the road (plus its
    /// lift), metres below the plane it left the car at, and stays there.
    #[test]
    fn a_detached_part_lands_on_the_road_below_it_not_in_the_air() {
        let road = |p: Vec3| Some(-0.5 * p.x);
        let mut part = Debris {
            origin: Mat4::IDENTITY,
            centre: Vec3::new(0., 2.3, 0.),
            position: Vec3::new(0., 2.3, 0.),
            velocity: Vec3::new(6., 2., 0.),
            rotation: Quat::IDENTITY,
            spin: Vec3::ZERO,
            ground: 2.3,
            lift: 0.3,
            resting: false,
            panel: None,
        };
        let mut surface = |p: Vec3| road(p);
        for _ in 0..1000 {
            part.step(1. / 60., &mut surface);
        }
        assert!(part.resting);
        let below = road(part.position).unwrap() + 0.3;
        assert!(
            (part.position.y - below).abs() < 0.05,
            "{part:?} rests at {below}"
        );
        assert!(part.position.y < 1., "{:?}", part.position);
        let rest = part.position;
        part.step(1. / 60., &mut surface);
        assert_eq!(part.position, rest);
        // Without a surface (cast miss) it keeps the plane it left the car at.
        let mut blind = Debris {
            resting: false,
            velocity: Vec3::ZERO,
            ..part
        };
        blind.position.y = 5.;
        blind.ground = 2.;
        for _ in 0..600 {
            blind.step(1. / 60., &mut |_| None);
        }
        assert!((blind.position.y - 2.).abs() < 1e-3, "{:?}", blind.position);
    }

    /// A panel of model bounds `half` around the origin, posed by `pose`,
    /// dropped from `height` above `road` and stepped for 20 s at 60 Hz.
    /// Returns the debris and how far its broadest face is from flat on the
    /// road (1 = flat) and its lowest support above the road (min, max).
    fn drop_panel(
        half: Vec3,
        pose: Quat,
        height: f32,
        velocity: Vec3,
        road: impl Fn(Vec3) -> f32,
    ) -> (Debris, f32, (f32, f32)) {
        let origin =
            Mat4::from_rotation_translation(pose, Vec3::new(0., road(Vec3::ZERO) + height, 0.));
        let centre = origin.transform_point3(Vec3::ZERO);
        let mut part = Debris {
            origin,
            centre,
            position: centre,
            velocity,
            rotation: Quat::IDENTITY,
            spin: Vec3::ZERO,
            ground: 0.,
            lift: 0.,
            resting: false,
            panel: Some(Panel::new(origin, (-half, half), 0.2)),
        };
        let mut surface = |p: Vec3| Some(road(p));
        for _ in 0..1200 {
            part.step(1. / 60., &mut surface);
        }
        let (face, low, high) = part.lying(&mut surface).unwrap();
        (part, face, (low, high))
    }

    /// 200 drops of panel-sized boxes in random poses, spins and speeds on a
    /// flat road and on slopes up to 12 degrees: every one comes to rest by
    /// the stationary rule (not the give-up time), flat on its broadest face,
    /// on the road and never below it.
    #[test]
    fn random_panel_drops_all_end_lying_flat_on_the_road() {
        let mut state = 1u32;
        let mut random = || {
            state = state.wrapping_mul(0x41c6_4e6d).wrapping_add(12345);
            ((state >> 8) & 0xffff) as f32 / 65535.
        };
        let shapes = [
            Vec3::new(0.7, 0.04, 0.6),  // bonnet
            Vec3::new(0.9, 0.22, 0.17), // bumper
            Vec3::new(0.05, 0.3, 0.5),  // wing
            Vec3::new(0.06, 0.45, 0.6), // door
            Vec3::new(0.1, 0.06, 0.12), // mirror
        ];
        let mut settle = Vec::new();
        for i in 0..200 {
            let half = shapes[i % shapes.len()];
            let pose = Quat::from_euler(
                EulerRot::XYZ,
                random() * 6.3,
                random() * 6.3,
                random() * 6.3,
            );
            let slope = (random() - 0.5) * 0.42;
            let velocity = Vec3::new(random() * 8. - 4., random() * 3., random() * 8. - 4.);
            let road = move |p: Vec3| slope * p.x + 0.3 * slope * p.z;
            let origin = Mat4::from_rotation_translation(pose, Vec3::new(0., 1. + random(), 0.));
            let centre = origin.transform_point3(Vec3::ZERO);
            let mut part = Debris {
                origin,
                centre,
                position: centre,
                velocity,
                rotation: Quat::IDENTITY,
                spin: Vec3::new(random() - 0.5, random() - 0.5, random() - 0.5) * 16.,
                ground: 0.,
                lift: 0.,
                resting: false,
                panel: Some(Panel::new(origin, (-half, half), 0.2)),
            };
            let mut surface = |p: Vec3| Some(road(p));
            for _ in 0..1200 {
                part.step(1. / 60., &mut surface);
            }
            let (face, low, high) = part.lying(&mut surface).unwrap();
            let touching = part.panel.unwrap().touching;
            assert!(part.resting && touching < 8., "drop {i}: {part:?}");
            assert!(face > 0.995, "drop {i}: face {face}");
            assert!(
                low > -0.01 && high < 0.03,
                "drop {i}: supports {low}..{high}"
            );
            settle.push(touching);
        }
        settle.sort_by(f32::total_cmp);
        println!(
            "settle after touchdown: median {} s, max {} s",
            settle[100], settle[199]
        );
    }

    /// Owner's report of 23 October 2026: parts froze in the pose they
    /// touched the road in. A bonnet-sized panel dropped on its edge tips over
    /// and lies on its broadest face on the road, not below it.
    #[test]
    fn a_panel_dropped_on_its_edge_lies_flat_on_the_road() {
        let bonnet = Vec3::new(0.7, 0.04, 0.6);
        let on_edge = Quat::from_rotation_z(1.4) * Quat::from_rotation_x(0.2);
        let (part, face, (low, high)) = drop_panel(bonnet, on_edge, 1.5, Vec3::ZERO, |_| 0.);
        assert!(part.resting, "{part:?}");
        assert!(face > 0.999, "face {face} {part:?}");
        assert!(low > -0.01 && low < 0.01, "lowest support {low}");
        assert!(high < 0.03, "highest support {high}");
        // A bumper box standing on its long narrow side tips onto its broadest face.
        let bumper = Vec3::new(0.9, 0.22, 0.17);
        let standing = Quat::IDENTITY;
        let (part, face, (low, high)) =
            drop_panel(bumper, standing, 0.4, Vec3::new(1., 0., 0.), |_| 0.);
        assert!(part.resting, "{part:?}");
        assert!(face > 0.999, "face {face}");
        assert!(low > -0.01 && high < 0.03, "supports {low}..{high}");
        assert!((part.position.y - 0.17).abs() < 0.02, "{:?}", part.position);
    }

    /// On a 10 degree slope a panel dropped edge-first ends flat on the slope
    /// (friction holds it), every support at or just above the road.
    #[test]
    fn a_panel_dropped_on_a_slope_lies_flat_on_the_slope() {
        let road = |p: Vec3| -0.176 * p.x + 3.;
        let wing = Vec3::new(0.05, 0.3, 0.5);
        let edge = Quat::from_rotation_y(0.7) * Quat::from_rotation_x(0.3);
        let (part, face, (low, high)) = drop_panel(wing, edge, 1.2, Vec3::new(0., 0., 2.), road);
        assert!(part.resting, "{part:?}");
        assert!(face > 0.999, "face {face}");
        assert!(low > -0.01 && high < 0.03, "supports {low}..{high}");
        assert!((part.panel.unwrap().normal.y - 0.985).abs() < 0.002);
        let rest = part.position;
        let mut part = part;
        part.step(1. / 60., &mut |p| Some(road(p)));
        assert_eq!(part.position, rest);
    }

    #[test]
    fn a_lost_wheel_is_drawn_at_its_body_and_falls_back_to_the_flight() {
        let origin = Mat4::from_translation(Vec3::new(1., 0.3, 2.)) * Mat4::from_rotation_y(0.5);
        let flight = Debris {
            origin,
            centre: Vec3::ZERO,
            position: Vec3::ZERO,
            velocity: Vec3::ZERO,
            rotation: Quat::IDENTITY,
            spin: Vec3::ZERO,
            ground: 0.,
            lift: 0.,
            resting: false,
            panel: None,
        };
        let start = Mat4::from_translation(Vec3::new(1., 0.3, 2.)) * Mat4::from_rotation_z(1.);
        let mut wheel = LostWheel {
            origin,
            anchor: Vec3::new(-0.8, 0.32, 1.4),
            hub: Mat4::IDENTITY,
            body: Some((start, start)),
            flight,
            before: None,
            caliper_origin: origin,
            caliper_hub: Mat4::IDENTITY,
            caliper: None,
            caliper_before: None,
        };
        assert!(wheel.caliper_shown(1.).is_none());
        // At the loss the body leaves the wheel where it was drawn.
        assert!(wheel.matrix().abs_diff_eq(origin, 1e-5));
        // The body's motion since the loss carries the wheel with it.
        let moved = Mat4::from_translation(Vec3::new(0., 0., 5.)) * Mat4::from_rotation_x(0.7);
        wheel.body = Some((start, moved * start));
        assert!(wheel.matrix().abs_diff_eq(moved * origin, 1e-5));
        // A frame draws it between its matrices before and after the tick.
        wheel.before = Some(origin);
        assert!(wheel.shown(0.).abs_diff_eq(origin, 1e-5));
        assert_eq!(wheel.shown(1.), wheel.matrix());
        let centre = |frame: Mat4| frame.transform_point3(wheel.anchor);
        let half = centre(wheel.shown(0.5));
        assert!(half.abs_diff_eq(centre(origin).lerp(centre(moved * origin), 0.5), 1e-4));
        wheel.body = None;
        assert_eq!(wheel.matrix(), flight.matrix());
    }

    /// A loose part with a body is drawn where the body hangs, and only a
    /// stop or a turn back of its swing is a slam.
    #[test]
    fn a_hanging_part_follows_its_body_and_reports_its_stops() {
        let mut part = Part { state: State::Loose, ..Part::default() };
        let frame = |angle: f32| {
            Mat4::from_translation(Vec3::new(0.8, 0.6, 0.9)) * Mat4::from_rotation_y(-angle)
                * Mat4::from_translation(-Vec3::new(0.8, 0.6, 0.9))
        };
        let slams: Vec<f32> = [0., 0.1, 0.3, 0.5, 0.5, 0.45].map(|a| part.hang(frame(a), 0.1)).into();
        assert_eq!(slams[..4], [0.; 4]);
        assert!((slams[4] - 2.).abs() < 1e-2, "{slams:?}");
        assert!(slams[5].abs() < 1e-2, "{slams:?}");
        assert!((part.angle - 0.45).abs() < 1e-3);
        part.before = (0.5, None, Some(frame(0.5)));
        assert!(part.shown_hung(0.).unwrap().abs_diff_eq(frame(0.5), 1e-4));
        assert!(part.shown_hung(1.).unwrap().abs_diff_eq(frame(0.45), 1e-4));
    }

    /// Backlog row 96: the disc left on the hub keeps the wheel motion of
    /// the loss tick and moves only with the car, while the tyre and rim
    /// follow the debris.
    #[test]
    fn a_lost_wheels_disc_holds_the_loss_pose_on_the_hub() {
        let hub = Mat4::from_translation(Vec3::new(-0.8, 0.32, 1.4)) * Mat4::from_rotation_y(0.3)
            * Mat4::from_rotation_x(1.1);
        let origin = Mat4::from_translation(Vec3::new(4., 1., 9.)) * hub;
        let flight = Debris {
            origin,
            centre: Vec3::ZERO,
            position: Vec3::ZERO,
            velocity: Vec3::ZERO,
            rotation: Quat::IDENTITY,
            spin: Vec3::ZERO,
            ground: 0.,
            lift: 0.,
            resting: false,
            panel: None,
        };
        let start = Mat4::from_translation(Vec3::new(3., 0.3, 10.));
        let moved = Mat4::from_translation(Vec3::new(2., -0.3, 1.)) * start;
        let caliper_origin = Mat4::from_translation(Vec3::new(4., 1., 9.)) * Mat4::from_rotation_y(0.3);
        let caliper_hub = Mat4::from_translation(Vec3::new(0.8, 0.1, 1.3)) * Mat4::from_rotation_y(0.3);
        let mut wheel = LostWheel {
            origin,
            anchor: Vec3::new(-0.8, 0.32, 1.4),
            hub,
            body: Some((start, moved)),
            flight,
            before: None,
            caliper_origin,
            caliper_hub,
            caliper: None,
            caliper_before: None,
        };
        let car = Mat4::from_translation(Vec3::new(7., 0.5, -2.)) * Mat4::from_rotation_y(-0.6);
        let disc = wheel.part(false, Some(car), 1.).unwrap();
        assert!(disc.abs_diff_eq(car * hub, 1e-5));
        assert!(wheel.part(true, Some(car), 1.).unwrap().abs_diff_eq(moved * start.inverse() * origin, 1e-5));
        // The disc is drawn only where the car is drawn.
        assert!(wheel.part(false, None, 1.).is_none());
        assert!(wheel.part(true, None, 1.).is_some());
        // Backlog row 184: a caliper that did not fly stays on the hub with
        // the car, turned and moved as the loss tick left it.
        assert!(wheel.caliper_part(Some(car), 1.).unwrap().abs_diff_eq(car * caliper_hub, 1e-5));
        assert!(wheel.caliper_part(None, 1.).is_none());
        // Backlog row 185: a caliper that left as debris follows its own body
        // from where it was drawn at the loss.
        let caliper_start = Mat4::from_translation(Vec3::new(3.5, 0.4, 9.));
        let flown = Mat4::from_translation(Vec3::new(-1., 0., 2.)) * Mat4::from_rotation_z(0.4);
        wheel.caliper = Some((caliper_start, flown * caliper_start));
        assert!(wheel.caliper_shown(1.).unwrap().abs_diff_eq(flown * caliper_origin, 1e-5));
        assert!(wheel.caliper_part(None, 1.).unwrap().abs_diff_eq(flown * caliper_origin, 1e-5));
        wheel.caliper_before = Some(caliper_origin);
        assert!(wheel.caliper_shown(0.).unwrap().abs_diff_eq(caliper_origin, 1e-5));
    }

    #[test]
    fn glass_cracks_then_smashes_with_rotation() {
        let c = config();
        let rest = [
            Vec3::new(-0.5, 1., 0.5),
            Vec3::new(0.5, 1., 0.5),
            Vec3::new(0.5, 1.2, 0.8),
            Vec3::new(-0.5, 1.2, 0.8),
            Vec3::new(0., 1.1, 0.65),
        ];
        assert_eq!(glass_state(&rest, &rest, &c, false), Glass::Intact);
        let turn = |deg: f32| rest.map(|p| Quat::from_rotation_z(deg.to_radians()) * p);
        assert_eq!(glass_state(&rest, &turn(0.5), &c, false), Glass::Intact);
        assert_eq!(glass_state(&rest, &turn(1.5), &c, false), Glass::Cracked);
        assert_eq!(glass_state(&rest, &turn(5.), &c, false), Glass::Smashed);
        assert_eq!(glass_state(&rest, &turn(5.), &c, true), Glass::Cracked);
    }

    #[test]
    fn ppts_points_group_by_window() {
        let mut b = vec![0u8; 4 + 40 * 2];
        b[..4].copy_from_slice(&2u32.to_le_bytes());
        for (i, name) in ["x0_window_bl_0", "x0_window_bl_1"].iter().enumerate() {
            let o = 4 + i * 40;
            b[o..o + name.len()].copy_from_slice(name.as_bytes());
            b[o + 32..o + 36].copy_from_slice(&1u32.to_le_bytes());
            b[o + 36..o + 40].copy_from_slice(&((84 + i * 24) as u32).to_le_bytes());
        }
        for v in [1f32, 2., 3., 0., 1., 0., 4., 5., 6., 0., 0., 1.] {
            b.extend_from_slice(&v.to_le_bytes());
        }
        let out = read_ppts(&b).unwrap();
        assert_eq!(out.len(), 1);
        assert_eq!(out["window_bl"].len(), 2);
        assert_eq!(out["window_bl"][1].0, Vec3::new(4., 5., 6.));
    }

    #[test]
    fn cockpit_mirror_glass_follows_its_wing_mirror() {
        let joint = |name: &str| Joint::new(&format!("{}{name}", crate::cockpit::JOINT)).0;
        assert_eq!(followed(true, &joint("int_reflection_l")), "wing_mirror_l");
        assert_eq!(followed(true, &joint("int_reflection_r")), "wing_mirror_r");
        assert!(PARTS.contains(&"wing_mirror_l") && PARTS.contains(&"wing_mirror_r"));
        // The centre mirror, the cockpit doors and windows, and the exterior keep their names.
        assert_eq!(followed(true, &joint("int_reflection_m")), "reflection_m");
        assert_eq!(followed(true, &joint("int_door_fl")), "door_fl");
        assert_eq!(followed(true, &joint("int_window_fr")), "window_fr");
        assert_eq!(followed(false, "reflection_l"), "reflection_l");
        assert_eq!(followed(false, &Joint::new("x0_wing_mirror_l").0), "wing_mirror_l");
        // Only the side glass takes its housing's dents; the rest of the cockpit keeps its shape.
        assert!(takes_exterior_dents(&joint("int_reflection_l")));
        assert!(takes_exterior_dents(&joint("int_reflection_r")));
        for other in ["int_reflection_m", "int_door_fl", "int_window_f", "int_rearview_mirror", "int_wiper_fl"] {
            assert!(!takes_exterior_dents(&joint(other)), "{other}");
        }
    }

    #[test]
    fn cockpit_draws_hide_as_9e99b0_hides_them() {
        let slot = |id: &'static str| crate::cockpit::Slots::on_path([id.as_bytes()]);
        let pane = |name| WINDOWS.iter().position(|(w, _)| *w == name).unwrap();
        let broken = |name, glass| {
            let mut windows = [Glass::Intact; 6];
            windows[pane(name)] = glass;
            windows
        };
        let intact = [Glass::Intact; 6];
        // A mirror glass goes with its detached wing mirror, whatever the glass.
        assert!(cockpit_hidden(crate::cockpit::Slots::default(), &intact, true));
        assert!(!cockpit_hidden(crate::cockpit::Slots::default(), &intact, false));
        // The windscreen takes the centre mirror, both wipers and itself.
        for id in ["int_rearview_mirror", "int_wiper_fl", "int_wiper_fr", "int_window_f"] {
            assert!(cockpit_hidden(slot(id), &broken("window_f", Glass::Smashed), false), "{id}");
            assert!(!cockpit_hidden(slot(id), &broken("window_f", Glass::Cracked), false), "{id}");
            assert!(!cockpit_hidden(slot(id), &broken("window_fl", Glass::Smashed), false), "{id}");
        }
        // A side or rear window takes only itself.
        for (id, window) in [("int_window_fl", "window_fl"), ("int_window_fr", "window_fr"), ("int_window_bl", "window_bl"), ("int_window_br", "window_br")] {
            assert!(cockpit_hidden(slot(id), &broken(window, Glass::Smashed), false), "{id}");
            assert!(!cockpit_hidden(slot(id), &broken("window_f", Glass::Smashed), false), "{id}");
        }
        // No slot (the dash, a wing mirror glass, the rear window 0x4E has no
        // cockpit slot): smashed glass hides nothing.
        let all = [Glass::Smashed; 6];
        assert!(!cockpit_hidden(crate::cockpit::Slots::default(), &all, false));
        assert!(!cockpit_hidden(slot("int_reflection_l"), &all, false));
    }

    /// The table lists only parts that are loose or off; the simulation's
    /// states list every part.
    #[test]
    fn only_a_changed_part_state_is_news() {
        let part = |state| Part { state, ..Default::default() };
        let mut states: BTreeMap<&'static str, State> = PARTS.iter().map(|p| (*p, State::Attached)).collect();
        let mut parts = BTreeMap::new();
        assert!(!news(&parts, &states));
        states.insert("door_fl", State::Loose);
        assert!(news(&parts, &states));
        parts.insert("door_fl", part(State::Loose));
        assert!(!news(&parts, &states));
        states.insert("door_fl", State::Detached);
        assert!(news(&parts, &states));
        parts.insert("door_fl", part(State::Detached));
        states.insert("bonnet", State::Loose);
        assert!(news(&parts, &states));
        states.insert("bonnet", State::Attached);
        assert!(!news(&parts, &states));
        // A Flashback puts the door back.
        states.insert("door_fl", State::Attached);
        assert!(news(&parts, &states));
    }

    #[test]
    fn forced_damage_reads_parts_and_windows() {
        let forced = Forced::parse(" wing_mirror_l=detached, window_f=smashed,door_fl=loose,window_bl=cracked,door_fl=detached ").unwrap();
        assert_eq!(forced.parts, [("wing_mirror_l", State::Detached), ("door_fl", State::Detached)]);
        let pane = |name| WINDOWS.iter().position(|(w, _)| *w == name).unwrap();
        assert_eq!(forced.windows[pane("window_f")], Glass::Smashed);
        assert_eq!(forced.windows[pane("window_bl")], Glass::Cracked);
        assert_eq!(forced.windows[pane("window_fr")], Glass::Intact);
        assert_eq!(Forced::parse("").unwrap(), Forced::default());
        for bad in ["wing_mirror_l", "wing_mirror_l=smashed", "window_f=detached", "roof=detached"] {
            assert!(Forced::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn joint_names_drop_the_lod_prefix() {
        assert_eq!(Joint::new("x0_wing_mirror_l").0, "wing_mirror_l");
        assert_eq!(light_records().len(), 12);
        assert_eq!(light_records()[6][2], "light_brake_pod_bl");
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT"]
    fn lacetti_ned_parts_configuration() {
        let root = std::env::var("GRID_GAME_ROOT").unwrap();
        let c = Config::read(Path::new(&root), &grid_tools::car::Car::default()).unwrap();
        assert!(!c.disabled);
        assert!(c.bonnet.is_some() && c.front_doors.is_some());
        assert!(c.rear_doors.is_none() && c.rear_wings == Rule::default());
        assert!(c.smash_cos < c.crack_cos && c.crack_cos < 1.);
        assert!(c.front > c.rear && c.half_width > 0.5 && c.roof > 1.);
        assert!(c.boot_max_angle <= 5.);
        let shards =
            read_ppts(&grid_formats::game_fs::read(Path::new(&root).join("cars/lac/lac.ppts")).unwrap()).unwrap();
        assert_eq!(
            shards.keys().cloned().collect::<Vec<_>>(),
            [
                "window_b",
                "window_bl",
                "window_br",
                "window_f",
                "window_fl",
                "window_fr"
            ]
        );
    }
}
