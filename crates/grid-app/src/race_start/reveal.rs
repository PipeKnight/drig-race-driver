//! The opening `intro_reveal` camera before the grid pan.
use super::attribute;
use crate::{camera::Shot, results_art};
use bevy::prelude::*;
use grid_formats::{binxml, game_fs::read, grid, osd, osd_glyph, pssg, xml_document};
use grid_tools::{route::Route, track::Track};
use std::{error::Error, path::Path};

pub(super) struct Grid<'a> {
    pub route: &'a Route,
    pub track: &'a Track,
    pub cars: usize,
}

pub(super) struct Reveal {
    event: osd::Event,
    start: f32,
    pub(super) duration: f32,
    parent: Mat4,
    dolly: [f32; 16],
    movement: [osd::Channel; 2],
    eye: Mat4,
    target: Vec3,
    fov: f32,
    near: f32,
}

impl Reveal {
    pub(super) fn load(
        root: &Path,
        grid: Grid<'_>,
        states: &binxml::Document<'_>,
        tree: &pssg::Tree<'_>,
        scene: &osd::Scene<'_>,
    ) -> Result<Self, Box<dyn Error>> {
        let route = grid.route;
        let common = xml_document::read(&read(root.join("frontend/persistentdatacommon.xml"))?)?;
        let doc = common.document();
        let route_id = route.path().rsplit('/').next().unwrap();
        let layout = doc.elements.iter().find(|node| {
            node.name == "route" && attribute(node, "id") == Some(route_id)
                && node.parent.is_some_and(|parent| {
                    let track = &doc.elements[parent];
                    track.name == "track" && attribute(track, "id") == Some(route.track_name())
                        && track.parent.is_some_and(|parent| doc.elements[parent].name == "race_intro")
                })
        });
        let name = |key| layout.and_then(|node| attribute(node, key)).filter(|name| !name.is_empty());
        let authored_glyph = name("glyph_root");
        let camera_root = scene.node("in_game_cameras_root").ok_or("in-game camera root missing")?;
        // The FE receiver resolves bare names: Milan's first group is a
        // `null=millan_0` rather than a `glyph=...`.
        let child = |parent, name: &str| {
            scene.nodes.iter().position(|node| {
                node.parent == Some(parent) && node.name().split_once('=').is_some_and(|(_, id)| id == name)
            }).ok_or_else(|| format!("intro camera node {name:?} missing"))
        };
        let glyph = child(camera_root, authored_glyph.unwrap_or("straight"))?;
        let dolly = child(glyph, name("camera_track").unwrap_or("straight_dolly"))?;
        let instance = child(dolly, name("camera_name").unwrap_or("straight_cam"))?;
        let nodes = osd_glyph::expand_with(&[scene], 0, instance, &results_art::IDENTITY, &|_, n| scene.nodes[n].local);
        let leaf = |name| nodes.iter().find(|placed| scene.nodes[placed.node].name() == name)
            .ok_or("intro camera or target missing from prerace_camera glyph");
        let eye = leaf("camera=pre_race")?;
        let target = leaf("target=pre_race")?;
        let lens = scene.cameras.iter().find(|camera| camera.node == eye.node)
            .ok_or("intro camera projection missing")?;

        let animations = scene.root_animations(tree, camera_root)?;
        let variant = format!("{}_intro_reveal", route.track_name());
        let (animation, event) = animations.into_iter().find_map(|animation| {
            let event = animation.event(&variant).or_else(|| animation.event("intro_reveal"))?;
            Some((animation, event))
        }).ok_or("intro_reveal event missing")?;
        let channel = |semantic| animation.channels.iter().find(|channel| {
            channel.semantic == semantic
                && results_art::targets(channel, &scene.nodes[dolly])
                && channel.components.len() == 3
                && channel.components.iter().all(|curve| !curve.0.is_empty())
        }).cloned().ok_or("intro dolly channel missing");
        let start = animation.default_frame;
        let duration = event.seconds(start);
        if duration <= 0. || !event.at(start, duration).1.contains(&"reveal_end") {
            return Err("intro_reveal has no timed completion".into());
        }

        let parent = if authored_glyph.is_some() {
            Mat4::from_cols_array(&scene.world(glyph))
        } else {
            // 0x57DC20: only the generic glyph receives the grid placement.
            grid_basis(root, grid, states)? * Mat4::from_cols_array(&scene.nodes[glyph].local)
        };
        Ok(Self {
            event: event.clone(),
            start,
            duration,
            parent,
            dolly: scene.nodes[dolly].local,
            movement: [channel(osd::Semantic::Translation)?, channel(osd::Semantic::Rotation)?],
            eye: Mat4::from_cols_array(&eye.world),
            target: Vec3::from_array(target.world[12..15].try_into().unwrap()),
            fov: lens.fov_degrees.to_radians(),
            near: lens.near,
        })
    }

    pub(super) fn shot(&self, elapsed: f32) -> Shot {
        let frame = self.event.at(self.start, elapsed).0;
        let dolly = results_art::animated(&self.dolly, &[&self.movement[0], &self.movement[1]], frame);
        let world = self.parent * Mat4::from_cols_array(&dolly);
        let camera = world * self.eye;
        let eye = camera.w_axis.truncate() * 0.01;
        let target = world.transform_point3(self.target) * 0.01;
        Shot {
            eye,
            rotation: Transform::from_translation(eye).looking_at(target, camera.y_axis.truncate()).rotation,
            fov: self.fov,
            near: Some(self.near),
        }
    }
}

/// 0x59C550 places the generic scene ahead of the field and looks back along
/// the grid. These are occupied slot numbers, rather than PSSG sibling order.
fn grid_basis(root: &Path, grid: Grid<'_>, states: &binxml::Document<'_>) -> Result<Mat4, Box<dyn Error>> {
    if grid.cars < 2 {
        return Err("reveal requires a front row".into());
    }
    let intro = states.elements.iter().find(|node| {
        node.name == "StateRaceIntro" && attribute(node, "id") == Some("race_intro")
    }).ok_or("race_intro state missing")?;
    let offset = |key| {
        let text = attribute(intro, key).ok_or("missing intro scene offset")?;
        let value = text.trim_end_matches('f').parse::<f32>()?;
        if !value.is_finite() {
            return Err("invalid intro scene offset".into());
        }
        Ok::<_, Box<dyn Error>>(value * 0.01)
    };
    let bytes = read(root.join(grid.route.file("grids.pssg")))?;
    let tree = pssg::read_tree(&bytes)?;
    let marker = |slot| grid::read_slot(&tree, format!("slot_{slot:02}").as_bytes(), grid.route.subroute());
    let front = marker(0)?;
    let next = marker(1)?;
    let last = marker(grid.cars - 1)?;
    let [a0, _, _] = front.corners.map(Vec3::from_array);
    let [a1, b1, c1] = next.corners.map(Vec3::from_array);
    let [_, _, last_c] = last.corners.map(Vec3::from_array);
    let origin = a0.midpoint(b1);
    let aim = (b1 - a1 + c1).midpoint(last_c);
    let forward = (aim - origin).try_normalize().ok_or("degenerate reveal grid direction")?;
    let right = forward.cross(Vec3::Y).try_normalize().ok_or("vertical reveal grid direction")?;
    let up = right.cross(forward);
    let mut eye = origin - forward * offset("scene_backwards_offset")? + right * offset("scene_sideways_offset")?;
    let reach = grid_world::reset_lines::LIMIT_REACH;
    let hit = grid.track.query(
        [eye.x, -reach, eye.z, 0.],
        [eye.x, reach, eye.z, 0.],
        &mut grid_world::rectangle_cull::Cache::default(),
    )?.hit.ok_or("reveal grid camera has no ground hit")?;
    eye.y = hit.contact.fraction * (2. * reach) - reach + offset("scene_upwards_offset")? * up.y;
    Ok(Mat4::from_cols(right.extend(0.), up.extend(0.), -forward.extend(0.), (eye * 100.).extend(1.)))
}
