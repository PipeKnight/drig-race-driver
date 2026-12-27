//! The two listeners of the original (docs/AUDIO_RESEARCH.md §21, §22, §38; FIDELITY_BACKLOG
//! row 142 item 3). The player car's own groups (Exhaust, Engine, Turbo, Gearbox, PanelColl,
//! Wheels, Skids, Displacement, OtherMech) are heard from the Car listener 43F7A0; WorldColl,
//! Crowd, Ambience and the opponents (AI) from the camera listener 43F570.
//!
//! 43F7A0 with d = camera − car [O, §22]:
//! - Chase: t = clamp((θ − π/6)·3/π, 0, 1), θ the angle between the camera's and the car's
//!   forward; orientation = slerp(car, camera, t); position = car + virt + t·(d − virt), virt the
//!   point at d's height and horizontal distance straight behind the car. Behind a chase camera
//!   that looks along the car the car's voices are heard from straight behind it, so a camera
//!   swinging sideways does not throw the engine to one ear; turned more than 60° from the car
//!   the listener is the camera's;
//! - Detached and DetachedMultiCar (outside EndOfRace): car + 0.25·d, the camera's orientation;
//! - otherwise (Internal, Bonnet; trackside in EndOfRace): the camera.
//!
//! The chase branch does not test the mix mode (0x43F7A0 line order: the trackside test with
//! the EndOfRace check first, then camera 2).
use bevy::prelude::*;
use grid_tools::audio_mix::Camera;
use std::f32::consts::{FRAC_PI_6, PI};

/// A listener's pose: where it is and which way it faces (Bevy camera space: −Z ahead).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Ear {
    pub(crate) rotation: Quat,
    pub(crate) position: Vec3,
}

impl Ear {
    /// At `car`, facing the way it does (no rendered camera).
    pub(crate) fn of_car(car: Mat4) -> Self {
        let (_, rotation, position) = car.to_scale_rotation_translation();
        Self { rotation: rotation * facing_forward(), position }
    }
    /// The output layout's channel gains of `emitter` heard here (A23DC0's listener space).
    pub(crate) fn gains(self, emitter: Vec3) -> super::voice_out::Gains {
        super::stereo::pan_from(self.rotation, self.position, emitter)
    }
    /// `emitter` in this listener's space: metres right, up and ahead.
    #[cfg(test)]
    pub(crate) fn hears(self, emitter: Vec3) -> [f32; 3] {
        let rel = self.rotation.inverse() * (emitter - self.position);
        [rel.x, rel.y, -rel.z]
    }
    /// A GRID_AUDIO_RECORD geometry row (`voice_out::record`, AUDIO_RESEARCH §41): `emitter`
    /// in this listener's space (metres right and ahead) and `value`.
    pub(crate) fn note(self, kind: &str, emitter: Vec3, value: f32) {
        if super::voice_out::record::active() {
            let rel = self.rotation.inverse() * (emitter - self.position);
            super::voice_out::record::note(kind, &[rel.x, -rel.z, value]);
        }
    }
}

/// The audio groups heard from the Car listener (433AA0, §8).
pub(crate) const CAR_GROUPS: [usize; 9] = [0, 1, 2, 3, 4, 6, 7, 8, 9];

/// Bevy cameras look along −Z; the car faces +Z.
fn facing_forward() -> Quat {
    Quat::from_rotation_y(PI)
}

/// The Car listener for `camera` (the rendered camera's pose) and the player car's `car` pose.
pub(crate) fn car_listener(kind: Camera, end_of_race: bool, camera: Ear, car: Mat4) -> Ear {
    let (_, car_rotation, car_position) = car.to_scale_rotation_translation();
    let d = camera.position - car_position;
    match kind {
        Camera::Chase => {
            let car_forward = (car_rotation * Vec3::Z).normalize_or_zero();
            let camera_forward = (camera.rotation * Vec3::NEG_Z).normalize_or_zero();
            let theta = car_forward.dot(camera_forward).clamp(-1., 1.).acos();
            let t = ((theta - FRAC_PI_6) * 3. / PI).clamp(0., 1.);
            let flat = Vec3::new(car_forward.x, 0., car_forward.z).normalize_or_zero();
            let virt = -flat * Vec2::new(d.x, d.z).length() + Vec3::new(0., d.y, 0.);
            Ear {
                rotation: (car_rotation * facing_forward()).slerp(camera.rotation, t),
                position: car_position + virt + t * (d - virt),
            }
        }
        Camera::Detached | Camera::DetachedMultiCar if !end_of_race => {
            Ear { rotation: camera.rotation, position: car_position + 0.25 * d }
        }
        _ => camera,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: Vec3, b: Vec3) -> bool {
        a.distance(b) < 1e-4
    }

    #[test]
    fn behind_a_chase_camera_the_car_is_heard_from_straight_behind() {
        // The car at (10, 0, 5) facing +Z; the camera 6 m behind, 2 m up and 3 m to the
        // right, looking along the car (θ < 30°).
        let car = Mat4::from_translation(Vec3::new(10., 0., 5.));
        let camera = Ear {
            rotation: Quat::from_rotation_y(PI) * Quat::from_rotation_y(-0.2),
            position: Vec3::new(13., 2., -1.),
        };
        let ear = car_listener(Camera::Chase, false, camera, car);
        let horizontal = Vec2::new(3., 6.).length();
        assert!(close(ear.position, Vec3::new(10., 2., 5. - horizontal)), "{ear:?}");
        assert!(ear.rotation.angle_between(facing_forward()) < 1e-4);
        // The same distance as the camera's: the levels do not change.
        assert!((ear.position.distance(Vec3::new(10., 0., 5.)) - camera.position.distance(Vec3::new(10., 0., 5.))).abs() < 1e-4);
    }

    #[test]
    fn a_chase_camera_turned_away_from_the_car_is_the_listener() {
        let car = Mat4::from_rotation_translation(Quat::from_rotation_y(0.4), Vec3::new(-3., 1., 2.));
        // Looking at the car from its side: θ = 90°, t = 1.
        let camera = Ear {
            rotation: Quat::from_rotation_y(0.4) * Quat::from_rotation_y(-PI / 2.),
            position: Vec3::new(4., 2., 0.),
        };
        let ear = car_listener(Camera::Chase, false, camera, car);
        assert!(close(ear.position, camera.position));
        assert!(ear.rotation.angle_between(camera.rotation) < 1e-3);
    }

    #[test]
    fn trackside_cameras_hear_from_a_quarter_way_and_cockpits_from_the_camera() {
        let car = Mat4::from_translation(Vec3::new(0., 0., 0.));
        let camera = Ear { rotation: Quat::from_rotation_y(1.), position: Vec3::new(20., 4., 8.) };
        let ear = car_listener(Camera::Detached, false, camera, car);
        assert!(close(ear.position, Vec3::new(5., 1., 2.)));
        assert_eq!(ear.rotation, camera.rotation);
        assert_eq!(car_listener(Camera::Detached, true, camera, car), camera);
        assert_eq!(car_listener(Camera::Internal, false, camera, car), camera);
        assert_eq!(car_listener(Camera::Bonnet, false, camera, car), camera);
    }
}
