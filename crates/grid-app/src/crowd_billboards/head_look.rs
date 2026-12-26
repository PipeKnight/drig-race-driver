//! Where the near crowd looks (row 756; docs/CROWD_ANIMATION_RESEARCH.md,
//! "The original's people turn their heads"). One direction and one strength
//! for everybody, from 0x75DF70: the people near the camera on each side of
//! the route vote with their own direction to the player's car.
use super::{Prepared, Row};
use crate::crowd_pose::Look;
use bevy::prelude::*;
use grid_tools::route::Route;
use std::path::Path;

/// Where a person's eyes are above the placement (0x75DF70), metres.
const EYES: f32 = 1.7;
/// Most the direction leaves the people's own forward (0x75DF70), radians.
const SHARED_LIMIT: f32 = 1.308_996_9;
/// Beyond this the head goes only `HEAD_LIMIT / angle` of the way (0x752C60).
const HEAD_LIMIT: f32 = std::f32::consts::FRAC_PI_3;
/// Share of the look pose at full strength (0x74F720).
const LOOK_WEIGHT: f32 = 0.8;
/// Look weights the original leaves out (0x74F720).
const LEAST_WEIGHT: f32 = 0.01;
/// Share of the way direction and strength keep after one original frame,
/// taken as 1/60 s: the original moves both by a tenth per drawn frame.
const KEPT: f32 = 0.9;

/// `GRID_CROWD_HEADS=0|1` leaves the clips' own heads or turns them. The
/// phone leaves them by default: its cores are slow and its screen too small
/// to see them turn.
fn enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| match crate::dev::var("GRID_CROWD_HEADS").as_deref() {
        Ok("0") => false,
        Ok("1") => true,
        _ => !crate::mobile::enabled(),
    })
}

/// The side of the route each row stands on, as 0x756A60 marks it: from the
/// route point nearest to the middle of the person's cell.
pub(super) fn sides(root: &Path, route: &Route, cells: &[[f32; 6]], rows: impl Iterator<Item = impl std::borrow::Borrow<Row>>) -> Vec<bool> {
    let line: Vec<Vec3> = match grid_tools::lap_progress::read_route(root, route) {
        Ok(progress) => progress.points.iter().map(|point| Vec3::from_array(point.position)).collect(),
        Err(error) => {
            eprintln!("crowd sides of {}: {error}", route.path());
            Vec::new()
        }
    };
    let flat = |p: Vec3| p.with_y(0.);
    let axis = |cell: &[f32; 6]| {
        let centre = (Vec3::from_slice(&cell[..3]) + Vec3::from_slice(&cell[3..])) * 0.5;
        let nearest = (0..line.len())
            .min_by(|&a, &b| line[a].distance_squared(centre).total_cmp(&line[b].distance_squared(centre)))?;
        let (before, after) = (nearest.saturating_sub(1), (nearest + 1).min(line.len() - 1));
        Some((line[nearest], flat(line[after] - line[before]).cross(Vec3::Y)))
    };
    let axes: Vec<_> = cells.iter().map(axis).collect();
    rows.map(|row| {
            let row = row.borrow();
            let axis = axes.get(row.cell as usize).copied().flatten();
            axis.is_some_and(|(point, right)| (row.position - point).dot(right) > 0.)
        })
        .collect()
}

/// One person's vote.
#[derive(Clone, Copy)]
pub(super) struct Voter {
    pub(super) position: Vec3,
    /// The way the person stands.
    pub(super) forward: Vec3,
    pub(super) right: bool,
}

#[derive(Clone, Copy)]
struct Side {
    towards: Vec3,
    forward: Vec3,
    nearest: f32,
}

#[derive(Clone, Copy, Debug)]
struct Shown {
    right: bool,
    towards: Vec3,
    forward: Vec3,
    strength: f32,
}

#[derive(Default)]
pub(super) struct Follow {
    shown: Option<Shown>,
    segment: u64,
    seconds: f64,
}

impl Follow {
    /// `cone` is the largest angle from the camera's forward to a voter.
    pub(super) fn update(
        &mut self,
        voters: impl Iterator<Item = Voter>,
        (camera, cone): (&Transform, f32),
        car: Option<Vec3>,
        (segment, seconds, dt): (u64, f64, f32),
    ) -> Option<Look> {
        if !enabled() {
            return None;
        }
        // A restart, a cut or a seek starts anew instead of sweeping there.
        if self.segment != segment || (seconds - self.seconds).abs() > 0.5 {
            self.shown = None;
        }
        (self.segment, self.seconds) = (segment, seconds);
        if let Some(car) = car {
            self.vote(voters, camera, cone, car, dt);
        }
        self.look()
    }

    fn vote(&mut self, voters: impl Iterator<Item = Voter>, camera: &Transform, cone: f32, car: Vec3, dt: f32) {
        let ahead = camera.forward();
        let widest = cone.min(std::f32::consts::PI).cos();
        let mut sides = [Side { towards: Vec3::ZERO, forward: Vec3::ZERO, nearest: f32::INFINITY }; 2];
        for voter in voters {
            let eyes = voter.position + Vec3::Y * EYES;
            let from_camera = eyes - camera.translation;
            let distance = from_camera.length();
            let to_car = car - eyes;
            let Some(towards) = to_car.try_normalize() else { continue };
            if from_camera.dot(*ahead) <= 1e-4
                || from_camera.dot(*ahead) < widest * distance
                || to_car.dot(voter.forward) <= 0.
            {
                continue;
            }
            let side = &mut sides[usize::from(voter.right)];
            side.towards += towards;
            side.forward += voter.forward;
            side.nearest = side.nearest.min(distance);
        }
        // The side with the nearest person wins; the closer the two are to a
        // tie, the weaker the look.
        let pull = sides.map(|side| if side.nearest.is_finite() { side.nearest.max(1e-3).powi(-2) } else { 0. });
        let total = pull[0] + pull[1];
        if total <= 0. {
            return;
        }
        let right = pull[1] >= pull[0];
        let side = sides[usize::from(right)];
        let (Some(towards), Some(forward)) = (side.towards.try_normalize(), side.forward.try_normalize()) else {
            return;
        };
        let strength = ((pull[usize::from(right)] / total - 0.5) * 2.).clamp(0., 1.);
        let mut next = Shown { right, towards, forward, strength };
        if let Some(last) = self.shown {
            if last.right == right {
                let step = 1. - KEPT.powf(dt * 60.);
                next.strength = last.strength + (strength - last.strength) * step;
                next.towards = last.towards.lerp(towards, step).try_normalize().unwrap_or(towards);
                next.forward = last.forward.lerp(forward, step).try_normalize().unwrap_or(forward);
            } else {
                next.strength = 0.;
            }
        }
        if next.forward.angle_between(next.towards) > SHARED_LIMIT
            && let Some(axis) = next.forward.cross(next.towards).try_normalize()
        {
            next.towards = Quat::from_axis_angle(axis, SHARED_LIMIT) * next.forward;
        }
        self.shown = Some(next);
    }

    fn look(&self) -> Option<Look> {
        let Shown { towards, forward, strength, .. } = self.shown?;
        let weight = LOOK_WEIGHT * strength;
        if weight <= LEAST_WEIGHT {
            return None;
        }
        let angle = forward.angle_between(towards);
        let limited = if angle > HEAD_LIMIT { forward.lerp(towards, HEAD_LIMIT / angle) } else { towards };
        let own = Quat::from_rotation_arc(forward, Vec3::Z);
        Some(Look { towards: (own * limited).try_normalize()?, weight })
    }
}

/// The people who may vote: those drawn as bodies. `shown` counts the rows,
/// then the `skin_only` rows.
pub(super) fn voters<'a>(
    prepared: &'a Prepared,
    shown: impl Iterator<Item = usize> + 'a,
) -> impl Iterator<Item = Voter> + 'a {
    shown.map(|index| {
        let row = prepared.rows.get(index).unwrap_or_else(|| &prepared.skin_only[index - prepared.rows.len()]);
        // The saved pair is the person's own X axis in world XZ.
        let [x, z] = row.orientation;
        Voter {
            position: row.position,
            forward: Vec3::new(-z, 0., x).normalize_or_zero(),
            right: prepared.sides[index],
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1. / 60.;

    fn person(x: f32, z: f32, right: bool) -> Voter {
        // Stands beside a road along Z and faces it.
        Voter { position: Vec3::new(x, 0., z), forward: Vec3::X * -x.signum(), right }
    }

    fn camera() -> Transform {
        Transform::from_xyz(0., 1.7, 0.).looking_to(-Vec3::Z, Vec3::Y)
    }

    fn run(follow: &mut Follow, people: &[Voter], car: Vec3, frames: usize) -> Option<Look> {
        let mut look = None;
        for _ in 0..frames {
            let at = follow.seconds + f64::from(DT);
            look = follow.update(people.iter().copied(), (&camera(), 1.), Some(car), (1, at, DT));
        }
        look
    }

    #[test]
    fn people_look_at_the_car_from_their_own_side_of_the_road() {
        // The right-hand person faces -X; the car stands ahead of the camera
        // on the near side, to that person's left.
        let car = Vec3::new(0., 1.7, -10.);
        let look = run(&mut Follow::default(), &[person(5., -15., true)], car, 1).unwrap();
        assert!((look.weight - LOOK_WEIGHT).abs() < 1e-6);
        assert!((look.towards.y).abs() < 1e-6 && look.towards.z > 0.7 && look.towards.z < 0.72, "{look:?}");
        let world = Quat::from_rotation_arc(Vec3::Z, -Vec3::X) * look.towards;
        assert!(world.abs_diff_eq((car - Vec3::new(5., 1.7, -15.)).normalize(), 1e-5), "{world}");
    }

    #[test]
    fn a_car_far_along_the_road_turns_heads_no_further_than_the_limit() {
        let look = run(&mut Follow::default(), &[person(5., -15., true)], Vec3::new(4.9, 1.7, 90.), 1).unwrap();
        let angle = look.towards.angle_between(Vec3::Z);
        // Four fifths along the chord of 75 degrees are 62.2 degrees.
        assert!((angle - 62.2_f32.to_radians()).abs() < 2e-3, "{angle}");
    }

    #[test]
    fn nobody_votes_for_a_car_behind_them_or_from_outside_the_view() {
        let car = Vec3::new(0., 1.7, -10.);
        let mut turned = person(5., -15., true);
        turned.forward = Vec3::X;
        assert_eq!(run(&mut Follow::default(), &[turned, person(5., 15., true)], car, 2), None);
    }

    #[test]
    fn the_nearer_side_leads_and_a_change_of_side_starts_from_nothing() {
        let car = Vec3::new(0., 1.7, -10.);
        let mut follow = Follow::default();
        let near = run(&mut follow, &[person(5., -12., true), person(-5., -40., false)], car, 1).unwrap();
        assert!(near.weight > 0.6);
        // An even pair hardly turns anybody.
        assert_eq!(run(&mut Follow::default(), &[person(5., -12., true), person(-5., -12., false)], car, 1), None);
        // The other side takes over: no jump, then a rise by a tenth a frame.
        let left = [person(-5., -12., false)];
        assert_eq!(run(&mut follow, &left, car, 1), None);
        let first = run(&mut follow, &left, car, 1).unwrap().weight;
        assert!((first - 0.08).abs() < 1e-3, "{first}");
        assert!(run(&mut follow, &left, car, 60).unwrap().weight > 0.79);
    }

    #[test]
    fn the_turn_takes_the_same_time_at_any_frame_rate() {
        let after = |frames: usize| {
            let mut follow = Follow::default();
            let people = [person(5., -15., true)];
            run(&mut follow, &people, Vec3::new(0., 1.7, -15.), 1);
            let dt = 0.25 / frames as f32;
            for _ in 0..frames {
                let at = follow.seconds + f64::from(dt);
                follow.update(people.iter().copied(), (&camera(), 1.), Some(Vec3::new(0., 1.7, -10.)), (1, at, dt));
            }
            follow.look().unwrap().towards
        };
        assert!(after(8).abs_diff_eq(after(60), 0.01));
    }

    #[test]
    fn a_seek_starts_anew() {
        let people = [person(5., -15., true)];
        let mut follow = Follow::default();
        run(&mut follow, &people, Vec3::new(0., 1.7, -10.), 5);
        let far = Vec3::new(0., 1.7, -20.);
        let sought = follow.update(people.iter().copied(), (&camera(), 1.), Some(far), (1, 90., DT));
        assert_eq!(sought, run(&mut Follow::default(), &people, far, 1));
    }
}
