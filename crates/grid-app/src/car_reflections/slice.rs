//! Cheaper dynamic car reflections (docs/CAR_REFLECTIONS.md section 4.6):
//! the levers that cut the views drawn per frame, each behind its own setting.
//!
//! Defaults (section 4.6 A/B, 4.8): working faces idle, one near face per
//! frame, one sky face every third frame, the scenery face every frame,
//! compose on, motion order. Each setting turns its lever off on its own
//! (`0`, `0`, `0`, `0`, `0`, `turn`).
//!
//! - `GRID_REFL_WORKING_IDLE` (`1` on, `0` off): the six working faces stay idle while
//!   the materials sample the packed near cube (sampling mode 1), and wake in
//!   the frame the receiver falls back to them.
//! - `GRID_REFL_NEAR_PER_FRAME` (`0` all six, else 1–5): packed near faces
//!   redrawn per frame, chosen by [`Scheduler`].
//! - `GRID_REFL_FAR_EVERY` (`0` all five every frame, else N): one packed far
//!   face every N frames, all with the heading latched when the round began.
//! - `GRID_REFL_FAR_GEOMETRY_EVERY` (`0` off, else N; default 1): with sliced far faces,
//!   the scenery face (the only far face with geometry) every N frames and the
//!   four sky faces round robin every `GRID_REFL_FAR_EVERY` frames, each with
//!   the current heading; every far draw refilters the near backgrounds, each
//!   face read with its own heading (row 440).
//! - `GRID_REFL_COMPOSE` (`1` on, `0` off): sliced near faces keep their near geometry
//!   over zero alpha and are published over the current backgrounds, so a
//!   background change reaches every near face in the frame it is filtered.
//! - `GRID_REFL_ORDER` (`motion` or `turn`): with fewer than six working
//!   faces per frame (`GRID_CAR_REFLECTIONS_FACES`), the [`Scheduler`] or the
//!   plain round robin.
//!
//! A sliced cube redraws every face in the frame its centre jumps more than
//! [`CUT`] metres (a replay seek, a restart, a change of focused car).
use bevy::prelude::*;

/// A centre jump (metres per frame) that redraws every face at once.
pub(crate) const CUT: f32 = 8.;

/// The levers' settings, read once at install.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub(crate) struct Levers {
    pub working_idle: bool,
    /// Packed near faces per frame; 6 is unsliced.
    pub near_per_frame: usize,
    /// Frames per packed far face; 0 is all five every frame.
    pub far_every: usize,
    /// Frames per draw of the far face that holds the scenery (−Z); 0 keeps
    /// it in the round. Nonzero, the four sky faces form the round alone and
    /// every far face is drawn with the current heading.
    pub far_geometry_every: usize,
    /// Rebuild the published near faces every frame from their last near
    /// geometry over the current backgrounds (the far faces refiltered).
    pub compose: bool,
    /// Working faces chosen by motion rather than in turn.
    pub motion_order: bool,
}

impl Default for Levers {
    fn default() -> Self {
        Self {
            working_idle: true,
            near_per_frame: 1,
            far_every: 3,
            far_geometry_every: 1,
            compose: true,
            motion_order: true,
        }
    }
}

impl Levers {
    pub(crate) fn from_env() -> Self {
        let defaults = Self::default();
        let var = |name: &str| crate::dev::var(name).ok().map(|v| v.trim().to_owned());
        let number = |name: &str| var(name).and_then(|v| v.parse::<usize>().ok());
        Self {
            working_idle: var("GRID_REFL_WORKING_IDLE").map_or(defaults.working_idle, |v| v == "1"),
            near_per_frame: number("GRID_REFL_NEAR_PER_FRAME")
                .map_or(defaults.near_per_frame, |n| if n == 0 { 6 } else { n.min(6) }),
            far_every: number("GRID_REFL_FAR_EVERY").map_or(defaults.far_every, |n| n.min(60)),
            far_geometry_every: number("GRID_REFL_FAR_GEOMETRY_EVERY")
                .map_or(defaults.far_geometry_every, |n| n.min(60)),
            compose: var("GRID_REFL_COMPOSE").map_or(defaults.compose, |v| v != "0"),
            motion_order: var("GRID_REFL_ORDER").map_or(defaults.motion_order, |v| v == "motion"),
        }
    }

    /// Whether the packed views are drawn over several frames.
    pub(crate) fn packed_sliced(&self) -> bool {
        self.near_per_frame < 6 || self.far_every > 0
    }

    pub(crate) fn log(&self) {
        println!(
            "car_reflections levers working_idle={} near_per_frame={} far_every={} far_geometry_every={} compose={} order={}",
            self.working_idle,
            self.near_per_frame,
            self.far_every,
            self.far_geometry_every,
            self.compose,
            if self.motion_order { "motion" } else { "turn" },
        );
    }
}

/// Cube face normals in Bevy's cube order (+X, −X, +Y, −Y, +Z, −Z).
const NORMALS: [Vec3; 6] = [Vec3::X, Vec3::NEG_X, Vec3::Y, Vec3::NEG_Y, Vec3::Z, Vec3::NEG_Z];

/// Chooses which cube faces to redraw: the faces whose image has aged most,
/// weighted by how fast their view changes. Moving, the scene sweeps fastest
/// across the faces that look sideways to the motion; ahead and behind it
/// mostly grows and shrinks; up sees the sky and overhead objects.
#[derive(Clone, Debug)]
pub(crate) struct Scheduler {
    age: [f32; 6],
    centre: Option<Vec3>,
    /// The weight of the downward face (sky only in the packed near cube).
    down: f32,
}

impl Scheduler {
    pub(crate) fn new(down: f32) -> Self {
        Self { age: [0.; 6], centre: None, down }
    }

    /// Moves the centre and returns whether it jumped (a cut).
    pub(crate) fn moved(&mut self, centre: Option<Vec3>) -> (Vec3, bool) {
        let Some(centre) = centre else {
            return (Vec3::ZERO, false);
        };
        let step = self.centre.map_or(Vec3::ZERO, |last| centre - last);
        self.centre = Some(centre);
        if step.length() > CUT {
            (Vec3::ZERO, true)
        } else {
            (step, false)
        }
    }

    fn weight(&self, face: usize, step: Vec3) -> f32 {
        if face == 3 {
            return self.down;
        }
        let horizontal = Vec3::new(step.x, 0., step.z);
        let speed = horizontal.length();
        if speed < 1e-4 {
            return 1.;
        }
        // Full weight from about 10 m/s at 100 FPS (0.1 m a frame).
        let moving = (speed / 0.1).min(1.);
        if face == 2 {
            // Overhead trees, bridges and buildings pass over the roof and
            // bonnet, which are seen the most; the sky above them does not move.
            return 1. + moving;
        }
        // Sine of the angle between the motion and the face's axis.
        let side = horizontal.cross(NORMALS[face]).length() / speed;
        1. + 2. * side * moving
    }

    /// The `count` faces to redraw this frame as a bit mask; every face when
    /// `count` is 6 or `all` is set.
    pub(crate) fn pick(&mut self, count: usize, step: Vec3, all: bool) -> u8 {
        for age in &mut self.age {
            *age += 1.;
        }
        let mask = if all || count >= 6 {
            0b111111
        } else {
            let mut order: [usize; 6] = std::array::from_fn(|i| i);
            let priority: [f32; 6] =
                std::array::from_fn(|face| self.age[face] * self.weight(face, step));
            order.sort_by(|&a, &b| priority[b].total_cmp(&priority[a]).then(a.cmp(&b)));
            order[..count].iter().fold(0, |mask, &face| mask | 1 << face)
        };
        for (face, age) in self.age.iter_mut().enumerate() {
            if mask & 1 << face != 0 {
                *age = 0.;
            }
        }
        mask
    }
}

/// The packed far faces in Bevy's cube order; −Y has no far pass.
pub(crate) const FAR_FACES: [usize; 5] = [0, 1, 2, 4, 5];
/// All five far faces as a mask over cube face indices.
pub(crate) const FAR_MASK: u8 = 0b110111;
/// The far face that also draws the far scenery.
pub(crate) const FAR_GEOMETRY: usize = 5;
const SKY_ONLY: [usize; 4] = [0, 1, 2, 4];

/// The packed far faces' round: one face every `every` frames, all drawn
/// with the heading latched when the round began. With a separate geometry
/// cadence, the four sky faces form the round, the scenery face (−Z) is
/// drawn every `geometry_every` frames, and every face uses the current
/// heading (the refilter reads each face with the heading it was drawn with).
#[derive(Clone, Debug, Default)]
pub(crate) struct FarRound {
    frame: usize,
    next: usize,
    heading: Option<Vec2>,
}

impl FarRound {
    /// The far faces to draw this frame as a mask over cube face indices,
    /// and the heading to draw them with. All five on a cut or unsliced
    /// (`every` 0), with the current heading.
    pub(crate) fn step(&mut self, every: usize, geometry_every: usize, heading: Vec2, all: bool) -> (u8, Vec2) {
        if all || every == 0 {
            self.next = 0;
            self.frame = 0;
            self.heading = None;
            return (FAR_MASK, heading);
        }
        let frame = self.frame;
        self.frame += 1;
        if geometry_every > 0 {
            let mut mask = 0;
            if frame.is_multiple_of(every) {
                mask |= 1 << SKY_ONLY[self.next % SKY_ONLY.len()];
                self.next = (self.next + 1) % SKY_ONLY.len();
            }
            if frame.is_multiple_of(geometry_every) {
                mask |= 1 << FAR_GEOMETRY;
            }
            return (mask, heading);
        }
        if !frame.is_multiple_of(every) {
            return (0, self.heading.unwrap_or(heading));
        }
        let latched = *self.heading.get_or_insert(heading);
        let face = FAR_FACES[self.next % FAR_FACES.len()];
        self.next = (self.next + 1) % FAR_FACES.len();
        if self.next == 0 {
            self.heading = None;
        }
        (1 << face, latched)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scheduler_picks_the_count_and_starves_no_face() {
        for count in 1..6 {
            let mut scheduler = Scheduler::new(0.1);
            let mut last = [0usize; 6];
            let mut worst = [0usize; 6];
            for frame in 1..=600 {
                let step = Vec3::new(0., 0., 0.5);
                let mask = scheduler.pick(count, step, false);
                assert_eq!(mask.count_ones() as usize, count);
                for face in 0..6 {
                    if mask & 1 << face != 0 {
                        worst[face] = worst[face].max(frame - last[face]);
                        last[face] = frame;
                    }
                }
            }
            // The rarest (downward) face still returns within a bounded time.
            assert!(worst.iter().all(|&gap| 0 < gap && gap <= 120 / count + 2), "{count}: {worst:?}");
        }
    }

    #[test]
    fn scheduler_favours_the_sideways_faces_when_moving() {
        let mut scheduler = Scheduler::new(0.1);
        let mut drawn = [0usize; 6];
        for _ in 0..600 {
            // Driving along +Z at 30 m/s and 100 FPS.
            let mask = scheduler.pick(2, Vec3::new(0., 0., 0.3), false);
            for (face, count) in drawn.iter_mut().enumerate() {
                *count += usize::from(mask & 1 << face != 0);
            }
        }
        // ±X look sideways, ±Z ahead and behind.
        assert!(drawn[0] > drawn[4] && drawn[1] > drawn[5], "{drawn:?}");
        assert!(drawn[4] > drawn[3] && drawn[2] > drawn[3], "{drawn:?}");
    }

    #[test]
    fn a_cut_or_six_faces_draws_everything() {
        let mut scheduler = Scheduler::new(0.1);
        assert_eq!(scheduler.pick(6, Vec3::ZERO, false), 0b111111);
        assert_eq!(scheduler.pick(1, Vec3::ZERO, true), 0b111111);
        scheduler.moved(Some(Vec3::ZERO));
        assert!(!scheduler.moved(Some(Vec3::new(0., 0., 1.))).1);
        assert!(scheduler.moved(Some(Vec3::new(0., 0., 100.))).1);
    }

    #[test]
    fn far_round_latches_its_heading_and_visits_every_face() {
        let mut round = FarRound::default();
        let mut seen = Vec::new();
        let mut headings = Vec::new();
        for frame in 0..30 {
            let heading = Vec2::from_angle(frame as f32 * 0.1);
            let (mask, used) = round.step(3, 0, heading, false);
            if mask != 0 {
                assert_eq!(mask.count_ones(), 1);
                seen.push(mask.trailing_zeros() as usize);
                headings.push(used);
            }
        }
        assert_eq!(seen, [0, 1, 2, 4, 5, 0, 1, 2, 4, 5]);
        assert!(headings[..5].iter().all(|&h| h == headings[0]));
        assert!(headings[5..].iter().all(|&h| h == headings[5]));
        assert_ne!(headings[0], headings[5]);
        assert_eq!(round.step(3, 0, Vec2::X, true), (FAR_MASK, Vec2::X));
        assert_eq!(round.step(0, 0, Vec2::Y, false), (FAR_MASK, Vec2::Y));
    }

    #[test]
    fn far_geometry_cadence_draws_the_scenery_face_with_the_current_heading() {
        let mut round = FarRound::default();
        let mut sky = [0usize; 6];
        for frame in 0..24 {
            let heading = Vec2::from_angle(frame as f32 * 0.1);
            let (mask, used) = round.step(3, 1, heading, false);
            assert_eq!(used, heading);
            assert_ne!(mask & 1 << FAR_GEOMETRY, 0, "frame {frame}");
            for face in SKY_ONLY {
                sky[face] += usize::from(mask & 1 << face != 0);
            }
            assert_eq!(mask & !FAR_MASK, 0);
        }
        // One sky face every third frame, the four in turn.
        assert_eq!(sky, [2, 2, 2, 0, 2, 0]);
        let mut round = FarRound::default();
        let drawn: Vec<bool> = (0..6).map(|_| round.step(3, 2, Vec2::X, false).0 & 1 << FAR_GEOMETRY != 0).collect();
        assert_eq!(drawn, [true, false, true, false, true, false]);
    }
}
