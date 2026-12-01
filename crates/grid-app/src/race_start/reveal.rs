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
    lock_height: bool,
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

#[derive(Default)]
pub(super) struct Playback {
    focus: focus::Playback,
    height: HeightLock,
    pose: Option<Pose>,
}

impl Playback {
    pub(super) fn focusing(&self) -> bool {
        self.focus.focusing()
    }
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
            lock_height: cues.contains(&"lock_camera_height"),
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

    fn approach_camera(&self, playback: &focus::Playback) -> Pose {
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
        playback
            .pose
            .unwrap_or_else(|| self.approach_camera(&playback.focus))
            .shot(self.fov, self.near)
    }

    pub(super) fn begin_approach(&self, playback: &mut Playback, track: &Track) {
        if self.lock_height {
            let opening_end = self.camera(self.approach_start, self.eye, self.target);
            playback.height = HeightLock::capture(opening_end, track);
            playback.pose = Some(
                playback
                    .height
                    .apply(self.approach_camera(&playback.focus), track),
            );
        }
    }

    pub(super) fn advance_approach(
        &self,
        playback: &mut Playback,
        dt: f32,
        target: Option<Vec3>,
        track: Option<&Track>,
    ) -> bool {
        let complete = self.focus.advance(
            &mut playback.focus,
            dt,
            target,
            self.approach_duration,
            |state| self.approach_camera(state),
        );
        let mut pose = self.approach_camera(&playback.focus);
        if let Some(track) = track {
            pose = playback.height.apply(pose, track);
        }
        pose.target = self.focus.aim(&mut playback.focus, pose, target);
        playback.pose = Some(pose);
        complete
    }
}

/// 0x487A80 / 0x47E140: the two receivers retain their own ground clearance.
/// A point outside the resident collision surface keeps its authored height.
#[derive(Default)]
struct HeightLock {
    eye: Option<f32>,
    target: Option<f32>,
}

impl HeightLock {
    fn capture(pose: Pose, track: &Track) -> Self {
        let clearance = |point: Vec3| ground_y(track, point).map(|height| point.y - height);
        Self {
            eye: clearance(pose.eye),
            target: clearance(pose.target),
        }
    }

    fn apply(&self, mut pose: Pose, track: &Track) -> Pose {
        let adjust = |point: &mut Vec3, clearance: Option<f32>| {
            if let Some(clearance) = clearance
                && let Some(height) = ground_y(track, *point)
            {
                point.y = height + clearance;
            }
        };
        adjust(&mut pose.eye, self.eye);
        adjust(&mut pose.target, self.target);
        pose
    }
}

fn ground_y(track: &Track, point: Vec3) -> Option<f32> {
    let reach = grid_world::reset_lines::LIMIT_REACH;
    let hit = track
        .query(
            [point.x, -reach, point.z, 1.],
            [point.x, reach, point.z, 1.],
            &mut grid_world::rectangle_cull::Cache::default(),
        )
        .ok()?
        .hit?;
    Some(hit.contact.fraction * (2. * reach) - reach)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn approach_keeps_each_receiver_at_its_cued_height_over_the_track() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        for path in [
            "europe/donington/route_0",
            "europe/spa_francorchamps/route_1",
        ] {
            let route = Route::new(&format!("tracks/{path}")).unwrap();
            let track = Track::read(&read(root.join(route.file("track.jpk"))).unwrap()).unwrap();
            let source = super::super::Source::load(
                &root,
                Some(Grid {
                    route: &route,
                    track: &track,
                    cars: 12,
                    player_slot: 0,
                    focus_car: None,
                }),
            )
            .unwrap();
            let reveal = source.reveal.unwrap();
            let opening = reveal.camera(reveal.approach_start, reveal.eye, reveal.target);
            let eye_clearance = opening.eye.y - ground_y(&track, opening.eye).unwrap();
            let target_clearance = opening.target.y - ground_y(&track, opening.target).unwrap();
            let mut playback = Playback::default();
            reveal.begin_approach(&mut playback, &track);
            let mut changed = Vec2::ZERO;
            for _ in 0..15 {
                reveal.advance_approach(&mut playback, 0.05, None, Some(&track));
                let raw = reveal.approach_camera(&playback.focus);
                let pose = playback.pose.unwrap();
                for (adjusted, authored, clearance, shift) in [
                    (pose.eye, raw.eye, eye_clearance, &mut changed.x),
                    (pose.target, raw.target, target_clearance, &mut changed.y),
                ] {
                    assert_eq!((adjusted.x, adjusted.z), (authored.x, authored.z));
                    if let Some(ground) = ground_y(&track, adjusted) {
                        assert!((adjusted.y - ground - clearance).abs() < 1e-4);
                        *shift = shift.max((adjusted.y - authored.y).abs());
                    } else {
                        assert_eq!(adjusted, authored);
                    }
                }
            }
            println!(
                "{path}: latched clearances eye={eye_clearance:.3} m target={target_clearance:.3} m; max Y corrections {changed:?} m"
            );
            assert_ne!(eye_clearance, target_clearance, "{path}: two receiver offsets");
            assert!(changed.x > 0.005 && changed.y > 0.005, "{path}: {changed:?}");
        }
    }
}
