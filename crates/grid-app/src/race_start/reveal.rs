//! The opening and distance-driven Career camera before the grid pan.
mod focus;

use super::attribute;
use crate::{camera::Shot, results_art};
use bevy::prelude::*;
use grid_formats::{binxml, game_fs::read, grid, osd, osd_glyph, pssg, xml_document};
use grid_tools::{route::Route, track::Track};
use std::{error::Error, path::Path};

pub(crate) struct Grid<'a> {
    pub route: &'a Route,
    pub track: &'a Track,
    pub cars: usize,
    pub player_slot: usize,
    pub focus_car: Option<usize>,
}

pub(super) struct Reveal {
    opening: osd::Event,
    approach: osd::Event,
    start: f32,
    approach_start: f32,
    pub(super) duration: f32,
    approach_duration: f32,
    parent: Mat4,
    dolly: [f32; 16],
    movement: [osd::Channel; 2],
    eye: Mat4,
    target: Vec3,
    fov: f32,
    near: f32,
    focus: focus::Source,
    pub(super) focus_car: Option<usize>,
}

pub(super) use focus::Playback;

impl Reveal {
    pub(super) fn load(
        root: &Path,
        grid: Grid<'_>,
        states: &binxml::Document<'_>,
        tree: &pssg::Tree<'_>,
        scene: &osd::Scene<'_>,
    ) -> Result<Self, Box<dyn Error>> {
        let route = grid.route;
        let intro = states
            .elements
            .iter()
            .find(|node| {
                node.name == "StateRaceIntro" && attribute(node, "id") == Some("race_intro")
            })
            .ok_or("race_intro state missing")?;
        let common = xml_document::read(&read(root.join("frontend/persistentdatacommon.xml"))?)?;
        let doc = common.document();
        let route_id = route.path().rsplit('/').next().unwrap();
        let layout = doc.elements.iter().find(|node| {
            node.name == "route"
                && attribute(node, "id") == Some(route_id)
                && node.parent.is_some_and(|parent| {
                    let track = &doc.elements[parent];
                    track.name == "track"
                        && attribute(track, "id") == Some(route.track_name())
                        && track
                            .parent
                            .is_some_and(|parent| doc.elements[parent].name == "race_intro")
                })
        });
        let name = |key| {
            layout
                .and_then(|node| attribute(node, key))
                .filter(|name| !name.is_empty())
        };
        let authored_glyph = name("glyph_root");
        let camera_root = scene
            .node("in_game_cameras_root")
            .ok_or("in-game camera root missing")?;
        // The FE receiver resolves bare names: Milan's first group is a
        // `null=millan_0` rather than a `glyph=...`.
        let child = |parent, name: &str| {
            scene
                .nodes
                .iter()
                .position(|node| {
                    node.parent == Some(parent)
                        && node
                            .name()
                            .split_once('=')
                            .is_some_and(|(_, id)| id == name)
                })
                .ok_or_else(|| format!("intro camera node {name:?} missing"))
        };
        let glyph = child(camera_root, authored_glyph.unwrap_or("straight"))?;
        let dolly = child(glyph, name("camera_track").unwrap_or("straight_dolly"))?;
        let instance = child(dolly, name("camera_name").unwrap_or("straight_cam"))?;
        let nodes =
            osd_glyph::expand_with(&[scene], 0, instance, &results_art::IDENTITY, &|_, n| {
                scene.nodes[n].local
            });
        let leaf = |name| {
            nodes
                .iter()
                .find(|placed| scene.nodes[placed.node].name() == name)
                .ok_or("intro camera or target missing from prerace_camera glyph")
        };
        let eye = leaf("camera=pre_race")?;
        let target = leaf("target=pre_race")?;
        let lens = scene
            .cameras
            .iter()
            .find(|camera| camera.node == eye.node)
            .ok_or("intro camera projection missing")?;

        let animations = scene.root_animations(tree, camera_root)?;
        let variant = format!("{}_intro_reveal", route.track_name());
        let (animation, opening) = animations
            .into_iter()
            .find_map(|animation| {
                let event = animation
                    .event(&variant)
                    .or_else(|| animation.event("intro_reveal"))?;
                Some((animation, event))
            })
            .ok_or("intro_reveal event missing")?;
        let approach = animation
            .event("race_intro")
            .ok_or("race_intro event missing")?;
        let channel = |semantic| {
            animation
                .channels
                .iter()
                .find(|channel| {
                    channel.semantic == semantic
                        && results_art::targets(channel, &scene.nodes[dolly])
                        && channel.components.len() == 3
                        && channel.components.iter().all(|curve| !curve.0.is_empty())
                })
                .cloned()
                .ok_or("intro dolly channel missing")
        };
        let start = animation.default_frame;
        let duration = opening.seconds(start);
        let (approach_start, cues, _) = opening.at(start, duration);
        if duration <= 0. || !cues.contains(&"reveal_end") {
            return Err("intro_reveal has no timed completion".into());
        }
        let approach_duration = approach.seconds(approach_start);
        if approach_duration <= 0.
            || !approach
                .at(approach_start, approach_duration)
                .1
                .contains(&"end")
        {
            return Err("race_intro has no timed completion".into());
        }
        if eye.parent != Some(0) || target.parent != Some(0) {
            return Err("unexpected prerace_camera receiver hierarchy".into());
        }
        // `build_race` stores the player at index 0 and the other cars in slot order.
        let focus_slot = match grid.focus_car {
            None => 0,
            Some(0) => grid.player_slot,
            Some(car) => car - usize::from(car <= grid.player_slot),
        };
        let focus = focus::Source::load(
            tree,
            scene,
            Mat4::from_cols_array(&nodes[0].world),
            intro,
            layout,
            focus_slot,
        )?;

        let parent = if authored_glyph.is_some() {
            Mat4::from_cols_array(&scene.world(glyph))
        } else {
            // 0x57DC20: only the generic glyph receives the grid placement.
            grid_basis(root, &grid, intro)? * Mat4::from_cols_array(&scene.nodes[glyph].local)
        };
        Ok(Self {
            opening: opening.clone(),
            approach: approach.clone(),
            start,
            approach_start,
            duration,
            approach_duration,
            parent,
            dolly: scene.nodes[dolly].local,
            movement: [
                channel(osd::Semantic::Translation)?,
                channel(osd::Semantic::Rotation)?,
            ],
            eye: Mat4::from_cols_array(&eye.world),
            target: Vec3::from_array(target.world[12..15].try_into().unwrap()),
            fov: lens.fov_degrees.to_radians(),
            near: lens.near,
            focus,
            focus_car: grid.focus_car,
        })
    }

    pub(super) fn shot(&self, elapsed: f32) -> Shot {
        let frame = self.opening.at(self.start, elapsed).0;
        self.camera(frame, self.eye, self.target)
            .shot(self.fov, self.near)
    }

    fn approach_camera(&self, playback: &Playback) -> Pose {
        let frame = self
            .approach
            .at(self.approach_start, playback.animation_time)
            .0;
        let (eye, target) = self.focus.pose(playback);
        self.camera(frame, eye, target)
    }

    fn camera(&self, frame: f32, eye: Mat4, target: Vec3) -> Pose {
        let dolly =
            results_art::animated(&self.dolly, &[&self.movement[0], &self.movement[1]], frame);
        let world = self.parent * Mat4::from_cols_array(&dolly);
        let camera = world * eye;
        Pose {
            eye: camera.w_axis.truncate() * 0.01,
            target: world.transform_point3(target) * 0.01,
            up: camera.y_axis.truncate(),
        }
    }

    pub(super) fn approach_shot(&self, playback: &Playback) -> Shot {
        let mut pose = self.approach_camera(playback);
        pose.target = self.focus.aim(playback, pose.target);
        pose.shot(self.fov, self.near)
    }

    pub(super) fn advance_approach(
        &self,
        playback: &mut Playback,
        dt: f32,
        target: Option<Vec3>,
    ) -> bool {
        self.focus
            .advance(playback, dt, target, self.approach_duration, |state| {
                self.approach_camera(state)
            })
    }
}

#[derive(Clone, Copy)]
struct Pose {
    eye: Vec3,
    target: Vec3,
    up: Vec3,
}

impl Pose {
    fn shot(self, fov: f32, near: f32) -> Shot {
        Shot {
            eye: self.eye,
            rotation: Transform::from_translation(self.eye)
                .looking_at(self.target, self.up)
                .rotation,
            fov,
            near: Some(near),
        }
    }
}

fn scalar(node: &binxml::Element<'_>, key: &str) -> Result<f32, Box<dyn Error>> {
    let value = attribute(node, key)
        .ok_or_else(|| format!("intro setting {key} missing"))?
        .trim_end_matches('f')
        .parse::<f32>()?;
    if !value.is_finite() {
        return Err(format!("invalid intro setting {key}").into());
    }
    Ok(value)
}

/// 0x59C550 places the generic scene ahead of the field and looks back along
/// the grid. These are occupied slot numbers, rather than PSSG sibling order.
fn grid_basis(
    root: &Path,
    grid: &Grid<'_>,
    intro: &binxml::Element<'_>,
) -> Result<Mat4, Box<dyn Error>> {
    if grid.cars < 2 {
        return Err("reveal requires a front row".into());
    }
    let offset = |key| scalar(intro, key).map(|value| value * 0.01);
    let bytes = read(root.join(grid.route.file("grids.pssg")))?;
    let tree = pssg::read_tree(&bytes)?;
    let marker = |slot| {
        grid::read_slot(
            &tree,
            format!("slot_{slot:02}").as_bytes(),
            grid.route.subroute(),
        )
    };
    let front = marker(0)?;
    let next = marker(1)?;
    let last = marker(grid.cars - 1)?;
    let [a0, _, _] = front.corners.map(Vec3::from_array);
    let [a1, b1, c1] = next.corners.map(Vec3::from_array);
    let [_, _, last_c] = last.corners.map(Vec3::from_array);
    let origin = a0.midpoint(b1);
    let aim = (b1 - a1 + c1).midpoint(last_c);
    let forward = (aim - origin)
        .try_normalize()
        .ok_or("degenerate reveal grid direction")?;
    let right = forward
        .cross(Vec3::Y)
        .try_normalize()
        .ok_or("vertical reveal grid direction")?;
    let up = right.cross(forward);
    let mut eye = origin - forward * offset("scene_backwards_offset")?
        + right * offset("scene_sideways_offset")?;
    let reach = grid_world::reset_lines::LIMIT_REACH;
    let hit = grid
        .track
        .query(
            [eye.x, -reach, eye.z, 0.],
            [eye.x, reach, eye.z, 0.],
            &mut grid_world::rectangle_cull::Cache::default(),
        )?
        .hit
        .ok_or("reveal grid camera has no ground hit")?;
    eye.y = hit.contact.fraction * (2. * reach) - reach + offset("scene_upwards_offset")? * up.y;
    Ok(Mat4::from_cols(
        right.extend(0.),
        up.extend(0.),
        -forward.extend(0.),
        (eye * 100.).extend(1.),
    ))
}
