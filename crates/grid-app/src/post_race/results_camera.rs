//! Ground-relative world anchor for the generic Results screen (0x583E10).
use bevy::prelude::*;
use crate::camera::Shot;
use grid_formats::{binxml, game_fs::read, grid, xml_document};
use grid_tools::{route::Route, track::Track};
use grid_world::rectangle_cull::Cache;
use std::{error::Error, path::Path};

#[derive(Resource)]
pub(crate) struct ResultsCamera {
    pub(crate) eye: Vec3,
    rotation: Quat,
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
        Self::place(&first, &second, layout, track)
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
        Ok(Self { eye, rotation })
    }

    pub(crate) fn shot(&self, lens: Shot) -> Shot {
        Shot { eye: self.eye, rotation: self.rotation, ..lens }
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
