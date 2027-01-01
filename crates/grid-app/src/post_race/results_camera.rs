//! Ground-relative world anchor for the generic Results screen (0x583E10) and
//! the sway of its camera.
//!
//! The boards stand in the race's world before this camera
//! (`MovePauseWorldToCamera`), and the camera goes slowly round a point near
//! them: the front end's noise (`camera_noise::orbit`) with the block `pause`,
//! which 0x4CD3B0 chooses for the pause world [D]. So the scene behind the board
//! moves a few hundredths of the picture and the board hardly at all [M].
use bevy::prelude::*;
use crate::{camera::Shot, camera_noise::{self, CameraNoise}};
use grid_formats::{binxml, game_fs::read, grid, xml_document};
use grid_tools::{route::Route, track::Track};
use grid_world::rectangle_cull::Cache;
use std::{error::Error, path::Path};

#[derive(Resource)]
pub(crate) struct ResultsCamera {
    pub(crate) eye: Vec3,
    /// Its view without the sway.
    pub(crate) rotation: Quat,
    noise: Option<CameraNoise>,
    /// The sway's pitch and yaw now.
    angles: (f32, f32),
    /// The eye and the target of the board's camera, in the art's units.
    pub(crate) board: Option<(Vec3, Vec3)>,
}

/// Metres in a unit of the boards' world (0x4EDA90) [D]. The camera goes round
/// a point 1.95 m ahead; the results stand 2.47 m ahead.
const UNIT: f32 = 0.01;

/// The board's camera gone round its target by the sway.
fn swayed((eye, target): (Vec3, Vec3), (pitch, yaw): (f32, f32)) -> Transform {
    Transform::from_translation(camera_noise::orbit(eye, target, Vec3::Y, pitch, yaw)).looking_at(target, Vec3::Y)
}

impl ResultsCamera {
    pub(crate) fn load(
        root: &Path,
        route: &Route,
        track: &Track,
        spawn_slot: &str,
    ) -> Result<Self, Box<dyn Error>> {
        let [first, second] = grid_tools::start_grid::StartGrid::read(root, route)?.records(spawn_slot)?;
        let layout = Layout::load(root, route, "results_screen_camera_instant")?;
        let mut camera = Self::place(&first, &second, layout, track)?;
        let render = read(root.join("frontend/persistentdatarender.xml"))?;
        let tweaks = camera_noise::Tweaks::read(&String::from_utf8_lossy(&render), "pause").ok_or("no pause noise tweaks")?;
        camera.noise = Some(CameraNoise::seeded(tweaks, crate::race_start::noise_seed()));
        Ok(camera)
    }

    /// The picture behind the tree of a career knockout: the same state with
    /// `use_drift_slots`, so from the staged `pair` [D].
    pub(crate) fn behind_the_tree(
        root: &Path, route: &Route, track: &Track, [first, second]: &[grid::Marker; 2],
    ) -> Result<Self, Box<dyn Error>> {
        Self::place(first, second, Layout::load(root, route, "ko_screen_camera_instant")?, track)
    }

    fn place(
        first: &grid::Marker,
        second: &grid::Marker,
        layout: Layout,
        track: &Track,
    ) -> Result<Self, Box<dyn Error>> {
        let [a0, b0, c0] = first.corners.map(Vec3::from_array);
        let [a1, _, c1] = second.corners.map(Vec3::from_array);
        let origin = b0.midpoint(a1);
        let target = (b0 - a0 + c0).midpoint(c1) + Vec3::Y * layout.target_y;
        let forward = (target - origin).try_normalize().ok_or("degenerate Results camera direction")?;
        let right = forward.cross(Vec3::Y).try_normalize().ok_or("vertical Results camera direction")?;
        let rotation = Transform::IDENTITY.looking_to(forward, Vec3::Y).rotation;
        let mut eye = origin - forward * layout.back + right * layout.side;
        // The native ray runs upwards and replaces only the eye's Y. In
        // particular the ground hit does not change the direction of the shot.
        let reach = grid_world::reset_lines::LIMIT_REACH;
        let hit = track.query(
            [eye.x, -reach, eye.z, 0.],
            [eye.x, reach, eye.z, 0.],
            &mut Cache::default(),
        )?.hit.ok_or("Results camera has no ground hit")?;
        let ground = hit.contact.fraction * (2. * reach) - reach;
        eye.y = ground + layout.up * (rotation * Vec3::Y).y;
        Ok(Self { eye, rotation, noise: None, angles: (0., 0.), board: None })
    }

    /// The sway `seconds` later.
    pub(crate) fn advance(&mut self, seconds: f32) {
        if let Some(noise) = &mut self.noise {
            self.angles = noise.angles(seconds);
        }
    }

    /// The board's camera now; None while it stands still.
    pub(crate) fn board_camera(&self) -> Option<Transform> {
        self.board.map(|board| swayed(board, self.angles))
    }

    /// The scene's camera moves as the board's: both are one.
    pub(crate) fn shot(&self, lens: Shot, aspect: f32) -> Shot {
        let fov = crate::camera::after_race_fov(lens.fov, aspect);
        let Some(board) = self.board else {
            return Shot { eye: self.eye, rotation: self.rotation, fov, ..lens };
        };
        let (rest, now) = (swayed(board, (0., 0.)), swayed(board, self.angles));
        let moved = rest.rotation.inverse() * (now.translation - rest.translation) * UNIT;
        Shot {
            eye: self.eye + self.rotation * moved,
            rotation: self.rotation * rest.rotation.inverse() * now.rotation,
            fov,
            ..lens
        }
    }
}

struct Layout {
    back: f32,
    side: f32,
    up: f32,
    target_y: f32,
}

impl Layout {
    fn load(root: &Path, route: &Route, id: &str) -> Result<Self, Box<dyn Error>> {
        let bytes = read(root.join("system/states.bin"))?;
        let doc = binxml::read(&bytes)?;
        let state = doc.elements.iter().find(|element| {
            element.name == "StatePostRaceMoveCamera"
                && attr(element, "id") == Some(id)
        }).ok_or("no generic Results camera state")?;
        let offset = |key| centimetres(attr(state, key).ok_or("missing Results camera offset")?);

        let common = xml_document::read(&read(root.join("frontend/persistentdatacommon.xml"))?)?;
        let common = common.document();
        let route_id = route.path().rsplit('/').next().unwrap();
        let correction = common.elements.iter().find(|element| {
            element.name == "route" && attr(element, "id") == Some(route_id)
                && element.parent.is_some_and(|p| {
                    let track = &common.elements[p];
                    track.name == "track" && attr(track, "id") == Some(route.track_name())
                })
        }).and_then(|element| attr(element, "post_race_cam_offset"));
        Ok(Self {
            back: offset("backwards_offset")?,
            side: offset("sideways_offset")?,
            up: offset("upwards_offset")?,
            target_y: correction.map(centimetres).transpose()?.unwrap_or(0.),
        })
    }
}

fn attr<'a>(element: &binxml::Element<'a>, key: &str) -> Option<&'a str> {
    element.attributes.iter().find(|&&(name, _)| name == key).map(|&(_, value)| value)
}

fn centimetres(text: &str) -> Result<f32, Box<dyn Error>> {
    let value = text.trim().trim_end_matches('f').parse::<f32>()? * 0.01;
    if !value.is_finite() {
        return Err("nonfinite Results camera offset".into());
    }
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera_noise::Tweaks;

    const ROUND: (Vec3, Vec3) = (Vec3::new(0., -1.18, 21.28), Vec3::new(0., -1.18, -174.1));

    fn camera(board: Option<(Vec3, Vec3)>) -> ResultsCamera {
        let noise = CameraNoise::seeded(Tweaks { rotation: [0.05, 0.05, 0.01], rate: 0.15 }, 7);
        let rotation = Quat::from_rotation_y(1.) * Quat::from_rotation_x(-0.1);
        ResultsCamera { eye: Vec3::new(5., 2., 9.), rotation, noise: Some(noise), angles: (0., 0.), board }
    }

    /// Where a point stands in the picture, in tangents of the view's angles.
    fn seen(point: Vec3, eye: Vec3, rotation: Quat) -> Vec2 {
        let p = rotation.inverse() * (point - eye);
        p.truncate() / -p.z
    }

    /// The camera goes round a point near the board: the board stays, what is
    /// far away moves, and the scene moves as the board's camera says.
    #[test]
    fn the_scene_sways_behind_a_board_that_stays() {
        let lens = Shot { eye: Vec3::ZERO, rotation: Quat::IDENTITY, fov: 52f32.to_radians(), near: None };
        let mut results = camera(Some(ROUND));
        let rest = results.shot(lens, 16. / 9.);
        assert!(rest.eye.distance(results.eye) < 1e-5 && rest.rotation.angle_between(results.rotation) < 1e-3);
        let far = results.eye + results.rotation * Vec3::new(20., 5., -900.);
        let near = results.eye + results.rotation * Vec3::new(0., 0., -195.38 * UNIT);
        // The noise is at some angle from the start; from there it goes on slowly.
        results.advance(0.);
        let (mut most, mut board, mut last) = (0f32, 0f32, results.shot(lens, 16. / 9.));
        for _ in 0..600 {
            results.advance(0.1);
            let now = results.shot(lens, 16. / 9.);
            most = most.max(seen(far, now.eye, now.rotation).distance(seen(far, rest.eye, rest.rotation)));
            board = board.max(seen(near, now.eye, now.rotation).length());
            // Slow: never more than a few thousandths in a tenth of a second.
            assert!(now.rotation.angle_between(last.rotation) < 0.01);
            assert!(now.eye.distance(rest.eye) < 0.2);
            last = now;
            let art = results.board_camera().unwrap();
            let turn = Transform::from_translation(ROUND.0).looking_at(ROUND.1, Vec3::Y).rotation.inverse() * art.rotation;
            // Directions, not `angle_between`: its arc cosine is too coarse near zero.
            for axis in [Vec3::X, Vec3::Z] {
                let off = (rest.rotation * turn * axis).distance(now.rotation * axis);
                assert!(off < 1e-5, "{off}");
            }
        }
        assert!((0.02..0.09).contains(&most), "{most}");
        assert!(board < 1e-4, "{board}");
    }

    #[test]
    fn without_the_board_the_camera_stands_still() {
        let mut results = camera(None);
        results.advance(3.);
        let lens = Shot { eye: Vec3::ZERO, rotation: Quat::IDENTITY, fov: 0.9, near: Some(0.3) };
        let shot = results.shot(lens, 1.25);
        assert_eq!((shot.eye, shot.rotation, shot.near), (results.eye, results.rotation, Some(0.3)));
        assert!((shot.fov - 0.9).abs() < 1e-6 && results.board_camera().is_none());
    }
}
