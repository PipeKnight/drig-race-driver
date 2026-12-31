//! Authored world-space glyph and occupied-slot placement inputs for the
//! paired race intro and results scenes.

use super::{Beat, DriftScene};
use crate::{
    fe3d,
    pause_menu::Labels,
    scene_letters::{self, Field, GlyphParts, Panel},
};
use bevy::prelude::*;
use grid_formats::{osd, pssg};
use grid_tools::track::Track;
use std::{error::Error, path::Path};

/// One side's authored panel and its winner clip.
pub(crate) struct Side {
    pub(crate) panel: Panel,
    winner_reveal: osd::Event,
    pub(crate) default_frame: f32,
}

/// In the paired shot the player uses the left variant of magnet 1, the
/// rival the right variant of magnet 2. Resolve those instances through the
/// shared glyph expander so the owner's template transform is included.
pub(crate) fn read_pair(
    tree: &pssg::Tree<'_>,
    scene: &osd::Scene<'_>,
) -> Result<[Side; 2], Box<dyn Error>> {
    let side = |magnet, instance, template| -> Result<_, Box<dyn Error>> {
        let magnet_index = scene.node(magnet).ok_or("drift panel magnet missing")?;
        let root = scene.node_in(magnet_index, instance).ok_or("drift panel instance missing")?;
        let template_index = scene.node(template).ok_or("drift panel template missing")?;
        let animations = scene.root_animations(tree, template_index)?;
        let (animation, event) = animations.iter().find_map(|animation| {
            animation.event("show_winner_loser").map(|event| (animation, event))
        }).ok_or("drift panel winner animation missing")?;
        Ok(Side {
            panel: Panel::read(scene, root, &animation.channels, 6)?,
            winner_reveal: event.clone(),
            default_frame: animation.default_frame,
        })
    };
    Ok([
        side("magnet=pre_race_info_1", "object/prerace_info_left=left", "prerace_info_left_root")?,
        side("magnet=pre_race_info_2", "object/prerace_info_right=right", "prerace_info_right_root")?,
    ])
}

impl super::Kind {
    /// A counter's text: a time in hundredths of a second, or points.
    fn counted(self, shown: i64) -> String {
        if self == super::Kind::Touge {
            format!("{:02}:{:02}.{:02}", shown / 6000, shown / 100 % 60, shown % 100)
        } else {
            crate::drift_event::grouped(shown)
        }
    }
}

/// Where the panels stand beside their cars, in metres.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Stand {
    pub(crate) height: f32,
    pub(crate) sideways: f32,
}

pub(crate) struct Design {
    letters: scene_letters::Design,
    winner_reveals: [osd::Event; 2],
    default_frames: [f32; 2],
    stand: Stand,
}

#[derive(Debug)]
pub(crate) struct Driver {
    pub(crate) name: String,
    pub(crate) team: String,
    pub(crate) vehicle: String,
}

type SlotCorners = [[[f32; 3]; 3]; 2];
type Placement<'a> = (&'a Track, SlotCorners, [Mat4; 2]);

impl Design {
    pub(super) fn winner_reveal_seconds(&self) -> f32 {
        self.winner_reveals.iter().zip(self.default_frames).map(|(event, frame)| event.seconds(frame)).fold(0., f32::max)
    }

    pub(crate) fn load(
        tree: &pssg::Tree<'_>,
        scene: &osd::Scene<'_>,
        stand: Stand,
    ) -> Result<Self, Box<dyn Error>> {
        let sides = read_pair(tree, scene)?;
        let winner_reveals = sides.each_ref().map(|side| side.winner_reveal.clone());
        let default_frames = sides.each_ref().map(|side| side.default_frame);
        let letters = scene_letters::Design::read(scene, sides.into_iter().map(|side| side.panel).collect())?;
        Ok(Self { letters, winner_reveals, default_frames, stand })
    }

    /// Both panels' lines beside the results' cars.
    #[cfg(test)]
    pub(crate) fn names<'a>(
        &self, root: &Path, placement: Placement<'_>, text_for: impl Fn(Field) -> &'a str + Copy,
    ) -> [scene_letters::Names; 2] {
        let (track, corners, bodies) = placement;
        let anchors = self.stand.pair(track, corners, bodies).unwrap();
        [0, 1].map(|side| self.letters.panel(side).names(root, anchors[side], self.default_frames[side], text_for).unwrap())
    }

    /// Puts up the panels of this pair, in place of another's.
    pub(super) fn place_results(
        self, world: &mut World, root: &Path, zone: &str, placement: Placement<'_>, drivers: [Driver; 2],
    ) -> Result<(), Box<dyn Error>> {
        let (track, corners, bodies) = placement;
        let anchors = self.stand.pair(track, corners, bodies)?;
        let places = [0, 1].map(|side| (anchors[side], self.default_frames[side]));
        let letters = self.letters.spawn(world, root, zone, anchors[0], &places)?;
        log_line!("paired_results_panels event=ready zone={zone} drivers={:?}",
            drivers.each_ref().map(|driver| [&driver.name, &driver.team]));
        if let Some(before) = world.remove_resource::<Live>() {
            before.letters.despawn(world);
        }
        world.insert_resource(Live {
            letters, drivers, winner_reveals: self.winner_reveals, default_frames: self.default_frames, fitted: None,
        });
        Ok(())
    }
}

pub(super) fn plugin(app: &mut App) {
    fe3d::plugin(app);
    app.add_systems(Update, draw_results.after(super::advance).run_if(resource_exists::<Live>));
}

#[derive(Resource)]
struct Live {
    letters: scene_letters::Letters,
    drivers: [Driver; 2],
    winner_reveals: [osd::Event; 2],
    default_frames: [f32; 2],
    /// The window shape the lines are placed for.
    fitted: Option<f32>,
}

/// The views the results' lines are placed for: longer than anyone reads them.
const READ_SECONDS: usize = 90;

impl Live {
    /// Keeps the drivers' lines whole in the picture
    /// ([`crate::race_start::name_fit`]); the results' texts go along.
    fn fit_names(&mut self, scene: &DriftScene, aspect: f32) {
        let Some(score) = &scene.score else { return };
        let views: Vec<_> = (0..READ_SECONDS * 5)
            .map(|step| crate::camera::front_end_scene(scene.reveal.results_shot(step as f32 * 0.2), aspect)).collect();
        let panels = self.drivers.iter().enumerate().filter_map(|(side, driver)| {
            let count = score.standing.as_ref().map_or_else(|| scene.kind.counted(score.counters[side].target as i64), |standing| standing[side].clone());
            Some((side, self.letters.names(side, self.default_frames[side], |field| match field {
                Field::Team => &driver.name,
                Field::Car => &driver.team,
                Field::Name => &count,
                _ => "",
            })?))
        }).collect();
        crate::race_start::name_fit::keep_whole(&mut self.letters, panels, &views, aspect);
        self.fitted = Some(aspect);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_results(
    mut live: ResMut<Live>,
    scene: Res<DriftScene>,
    post: Res<super::PostRace>,
    labels: Res<Labels>,
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    around: scene_letters::Surroundings,
    mut glyphs: GlyphParts,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<fe3d::Fe3dMaterial>>,
) {
    let shot = scene.shot(&post);
    if shot.is_some() {
        live.letters.light(scene.clock.elapsed, &around, &mut materials);
        let aspect = windows.single().map_or(16. / 9., |window| window.width() / window.height().max(1.));
        if live.fitted != Some(aspect) {
            live.fit_names(&scene, aspect);
        }
    }
    let Live { letters, drivers, winner_reveals, default_frames, .. } = &mut *live;
    let score = scene.score.as_ref().filter(|_| shot.is_some());
    let beat = scene.clock.beat();
    for (side, driver) in drivers.iter().enumerate() {
        let (count, winner, result_at) = score.map_or((String::new(), false, None), |score| {
            let shown = score.counters[side].shown();
            let count = if let Some(standing) = &score.standing {
                match beat {
                    Beat::Opening => String::new(),
                    _ => standing[side].clone(),
                }
            } else if beat == Beat::Opening && scene.kind != super::Kind::Touge {
                String::new()
            } else {
                scene.kind.counted(shown)
            };
            (count, score.player_wins == (side == 0), score.result_at)
        });
        let result_id = if winner { "drift_results_winner" }
            else if side == 0 && post.retired_from_race || score.is_some_and(|score| score.out[side]) { "net_lobby_status_retired" }
            else { "drift_results_loser" };
        let frame = result_at.map_or(default_frames[side], |at| {
            winner_reveals[side].at(default_frames[side], scene.clock.elapsed - at).0
        });
        letters.draw(side, frame, |field| {
            if score.is_none() {
                return "";
            }
            match field {
                Field::Team => driver.name.as_str(),
                Field::Car => driver.team.as_str(),
                Field::Name if result_at.is_none() => &count,
                Field::Winner | Field::Loser if result_at.is_some() && (field == Field::Winner) == winner => labels.get(result_id),
                _ => "",
            }
        }, &mut glyphs, &mut meshes);
    }
}

impl Stand {
    /// The panels' height: `height` above the ground between corners B and C
    /// of a grid slot (0x5991C0, 0x58C150).
    pub(crate) fn level(self, track: &Track, corners: [[f32; 3]; 3]) -> Result<f32, Box<dyn Error>> {
        let [_, b, c] = corners.map(Vec3::from_array);
        let midpoint = b.midpoint(c);
        let reach = grid_world::reset_lines::LIMIT_REACH;
        let hit = track.query(
            [midpoint.x, -reach, midpoint.z, 0.],
            [midpoint.x, reach, midpoint.z, 0.],
            &mut grid_world::rectangle_cull::Cache::default(),
        )?.hit.ok_or("panel grid slot has no ground hit")?;
        Ok(hit.contact.fraction * (2. * reach) - reach + self.height)
    }

    /// A panel beside `body`: the body's axes, moved by an eighth of the
    /// slot's front edge towards the panel's side.
    pub(crate) fn beside(self, level: f32, corners: [[f32; 3]; 3], body: Mat4, right: bool) -> Mat4 {
        let [a, b, _] = corners.map(Vec3::from_array);
        let offset = (a - b) / 8. - body.x_axis.truncate() * self.sideways;
        let mut position = body.w_axis.truncate() + offset * if right { -1. } else { 1. };
        position.y = level;
        Mat4 { w_axis: position.extend(1.), ..body }
    }

    /// `0x5991C0`: both glyphs share the first occupied slot's ray height.
    pub(crate) fn pair(self, track: &Track, corners: SlotCorners, bodies: [Mat4; 2]) -> Result<[Mat4; 2], Box<dyn Error>> {
        let level = self.level(track, corners[0])?;
        Ok([0, 1].map(|side| self.beside(level, corners[side], bodies[side], side == 1)))
    }
}
