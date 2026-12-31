//! The opening and approach cameras before the grid pan.
mod focus;
mod zoom;

use super::attribute;
use crate::{camera::Shot, camera_noise::{self, CameraNoise}, results_art};
use bevy::prelude::*;
use grid_formats::{binxml, game_fs::read, grid, osd, osd_glyph, pssg, xml_document};
use grid_tools::{career::intro::Reason, route::Route, track::Track};
use std::{error::Error, path::Path};

pub(crate) struct Grid<'a> {
    pub route: &'a Route,
    pub track: &'a Track,
    pub cars: usize,
    pub player_slot: usize,
    /// The port car a grid intro shows, and why.
    pub introduces: Option<(usize, Reason)>,
    pub intro: Intro<'a>,
}

#[derive(Clone, Copy)]
pub(crate) enum Intro<'a> {
    Grid,
    Touge(crate::touge_event::Format, Option<&'a [grid::Marker; 2]>),
    DriftGp(&'a [grid::Marker; 2]),
    /// A career head-to-head: the player and the one rival on the drift intro
    /// grid, as in a touge (0x5A1F22 → 0x5C54D0).
    HeadToHead(Option<&'a [grid::Marker; 2]>),
    /// A career Demolition Derby: the front row of the standing grid
    /// (0x5987B2).
    Derby(&'a [grid::Marker; 2]),
    /// A driver's test offer: both records are the player's own slot
    /// (0x5986F0 with `driver_offer_sequence`).
    TestOffer(&'a grid::Marker, super::TestTarget),
}

impl Intro<'_> {
    pub(super) fn scripted(&self) -> bool {
        !matches!(self, Self::Grid)
    }

    /// The `states.bin` scene that plays it.
    pub(super) fn state(&self) -> &'static str {
        match self {
            Self::Grid => "race_intro",
            Self::Touge(..) | Self::DriftGp(_) | Self::HeadToHead(_) => "race_intro_drift",
            Self::Derby(_) => "race_intro_dd",
            Self::TestOffer(..) => "race_intro_driver_offer",
        }
    }

    fn staged_markers(&self) -> Option<[&grid::Marker; 2]> {
        match self {
            Self::DriftGp(markers) | Self::Derby(markers) => Some(markers.each_ref()),
            Self::Touge(_, markers) | Self::HeadToHead(markers) => markers.map(|markers| markers.each_ref()),
            Self::TestOffer(marker, ..) => Some([marker, marker]),
            Self::Grid => None,
        }
    }

    /// The player's car and the field's one rival, both loaded.
    fn loaded_pair(&self) -> bool {
        matches!(self, Self::Touge(..) | Self::HeadToHead(_))
    }
}

pub(crate) struct Reveal {
    pub(crate) wheel_locks: [Option<f32>; 2],
    pub(super) opening: osd::Event,
    approach: osd::Event,
    start: f32,
    approach_start: f32,
    lock_height: bool,
    pub(super) duration: f32,
    approach_duration: f32,
    parent: Mat4,
    dolly: [f32; 16],
    movement: Vec<osd::Channel>,
    eye: Mat4,
    /// The glyph root that carries the eye and the target nodes.
    mount: Mat4,
    target: Vec3,
    fov: f32,
    near: f32,
    motion: Motion,
    /// The slow sway of the view (`in_game_cameras`) and what the clip's
    /// `noisedampen` cue leaves of it.
    sway: (CameraNoise, f32),
    /// The narrowing and the seed its targets come from.
    zoom: (zoom::Source, u16),
    /// Approach time of the `race_intro`/`drift_intro` `end` cue.
    end_time: f32,
    pub(super) introduces: Option<(usize, Reason)>,
    pub(super) introduced: Option<super::letters::Introduced>,
    /// The title's node and its camera group's place in world metres.
    title: (usize, Mat4),
    /// `audio_woosh_fade_time` of `race_intro`, in milliseconds.
    pub(super) whoosh_fade_ms: u32,
    /// The results scene's two loops (`drift_results_loop_0`/`_1`) and the
    /// one the opening's cue starts (0x59D4F0, [`turn`]).
    loops: Option<([osd::Event; 2], usize)>,
    pair_look: Option<PairLook>,
}

/// The results camera's look at the pair (0x599820).
struct PairLook {
    magnet: focus::Magnet,
    /// `target_magnet_revert_time`: a new turn takes the last one back in this time.
    revert: f32,
    /// Half the panels' height.
    above: f32,
    turns: Vec<Turn>,
}

/// One turn to the middle between the cars.
struct Turn {
    at: f32,
    point: Vec3,
    /// What the turn before it had moved the target by.
    before: Vec3,
}

/// One clip of the results scene in its turn, up to its loop cue.
struct Clip<'a> {
    at: f32,
    event: &'a osd::Event,
    from: f32,
    length: f32,
}

enum Motion {
    Focus(Box<focus::Source>),
    Scripted { exit_time: f32 },
}

#[derive(Default)]
pub(super) struct Playback {
    focus: focus::Playback,
    height: HeightLock,
    pose: Option<Pose>,
    scripted_time: f32,
    /// Seconds since the approach began; the clip's own time slows down.
    seconds: f32,
    zoom: zoom::Zoom,
}

impl Playback {
    /// Seconds of the approach clip, for either kind of intro.
    pub(super) fn seconds(&self) -> f32 {
        self.scripted_time + self.focus.animation_time
    }

    #[cfg(test)]
    pub(super) fn focusing(&self) -> bool {
        self.focus.focusing()
    }

    pub(super) fn looking(&self) -> bool {
        self.focus.looking()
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
        Self::load_scene(root, grid, states, tree, scene, None)
    }

    /// `drift_results_sequence`: the same StateRaceIntroDrift scene after a
    /// Drift GP, a head-to-head or a touge, on the staged pair. 0x5A1BD0 opens
    /// it with [`results_clip`], then 0x59D4F0 plays `drift_results_loop_1`
    /// and `_0` in turn.
    pub(crate) fn load_results(
        root: &Path,
        grid: Grid<'_>,
        states: &binxml::Document<'_>,
        tree: &pssg::Tree<'_>,
        scene: &osd::Scene<'_>,
        state_id: &str,
    ) -> Result<Self, Box<dyn Error>> {
        if grid.intro.staged_markers().is_none() || matches!(grid.intro, Intro::Derby(_)) {
            return Err("the drift results scene needs the staged pair".into());
        }
        Self::load_scene(root, grid, states, tree, scene, Some(state_id))
    }

    fn load_scene(
        root: &Path,
        grid: Grid<'_>,
        states: &binxml::Document<'_>,
        tree: &pssg::Tree<'_>,
        scene: &osd::Scene<'_>,
        results_state: Option<&str>,
    ) -> Result<Self, Box<dyn Error>> {
        let route = grid.route;
        let scripted = grid.intro.scripted();
        let results = results_state.is_some();
        let state = results_state.unwrap_or(grid.intro.state());
        let intro = states
            .elements
            .iter()
            .find(|node| attribute(node, "id") == Some(state))
            .ok_or("intro state missing")?;
        let common = xml_document::read(&read(root.join("frontend/persistentdatacommon.xml"))?)?;
        let doc = common.document();
        let route_id = route.path().rsplit('/').next().unwrap();
        let layout = doc.elements.iter().find(|node| {
            !scripted
                && node.name == "route"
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
        let (glyph, dolly, instance, info) = if scripted {
            ("drift_gp", "drift_gp_dolly", "drift_gp_cam", "drift_gp_info")
        } else {
            (authored_glyph.unwrap_or("straight"),
             name("camera_track").unwrap_or("straight_dolly"),
             name("camera_name").unwrap_or("straight_cam"),
             name("track_info_glyph").unwrap_or("straight_info"))
        };
        let glyph = child(camera_root, glyph)?;
        let dolly = child(glyph, dolly)?;
        let info = child(glyph, info)?;
        let instance = child(dolly, instance)?;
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
        let drift_variant = drift_reveal(&grid.intro, route.track_name());
        let (animation, opening) = animations
            .into_iter()
            .find_map(|animation| {
                let event = if results {
                    animation.event(results_clip(&grid.intro, route.track_name()))
                } else if let Some(drift_variant) = drift_variant {
                    animation.event(drift_variant).or_else(|| animation.event("drift_intro_reveal"))
                } else {
                    animation.event(&variant).or_else(|| animation.event("intro_reveal"))
                }?;
                Some((animation, event))
            })
            .ok_or("intro_reveal event missing")?;
        let approach = animation
            .event(match (results, scripted) {
                (true, _) => "drift_results_loop_1",
                (false, true) if matches!(grid.intro, Intro::TestOffer(..)) => "driver_offer_intro",
                (false, true) => "drift_intro",
                (false, false) => "race_intro",
            })
            .ok_or("race_intro event missing")?;
        let loops = if results {
            let event = |name| animation.event(name).cloned().ok_or("drift results loop missing");
            Some([event("drift_results_loop_0")?, event("drift_results_loop_1")?])
        } else {
            None
        };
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
        let (duration, first_loop) = if results {
            turn(opening, start, 0).ok_or_else(|| format!("{} has no loop cue", opening.name))?
        } else if scripted {
            (cue_time(opening, start, "reveal_end")?, 1)
        } else {
            (opening.seconds(start), 1)
        };
        let loops = loops.map(|loops| (loops, first_loop));
        let (approach_start, cues, _) = opening.at(start, duration);
        let dampen = opening.sample(start, 0.).1.into_iter()
            .find(|cue| cue.name == "noisedampen")
            .and_then(|cue| cue.attribute("dampen")?.parse().ok())
            .unwrap_or(0.);
        if !results && (duration <= 0. || !cues.contains(&"reveal_end")) {
            return Err("intro_reveal has no timed completion".into());
        }
        let approach_duration = approach.seconds(approach_start);
        if approach_duration <= 0.
            || !results
                && !approach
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
        let focus_slot = match grid.introduces.map(|(car, _)| car) {
            None => 0,
            Some(0) => grid.player_slot,
            Some(car) => car - usize::from(car <= grid.player_slot),
        };
        let mut movement = vec![channel(osd::Semantic::Translation)?, channel(osd::Semantic::Rotation)?];
        let end_time = if results { f32::INFINITY } else { cue_time(approach, approach_start, "end")? };
        let motion = if scripted {
            movement.push(channel(osd::Semantic::Scale)?);
            // The authored end cue arms the pre-fade hold (0x59D79E).
            // Intro Presentation also waits for the named voice's busy gate.
            // The results scene leaves by its own count-up and Continue.
            let exit_time = if results {
                f32::INFINITY
            } else {
                cue_time(approach, approach_start, "end")?
                    + super::seconds(attribute(intro, "pre_fade_timeout"))?
            };
            Motion::Scripted { exit_time }
        } else {
            Motion::Focus(Box::new(focus::Source::load(
                tree, scene, Mat4::from_cols_array(&nodes[0].world), intro, layout, focus_slot,
            )?))
        };

        let parent = if authored_glyph.is_some() {
            Mat4::from_cols_array(&scene.world(glyph))
        } else {
            // 0x57DC20: only the generic glyph receives the grid placement.
            grid_basis(root, &grid, intro)? * Mat4::from_cols_array(&scene.nodes[glyph].local)
        };
        let introduced = grid.introduces.filter(|_| !scripted).map(|(car, _)| {
            let inverted = layout.and_then(|node| attribute(node, "inverted_grid")) == Some("true");
            Ok::<_, Box<dyn Error>>(super::letters::Introduced {
                car,
                slot: focus_slot,
                right: super::letters::Introduced::right_panel(focus_slot, inverted),
                height: scalar(intro, "info_glyph_height")?,
            })
        }).transpose()?;
        Ok(Self {
            introduced,
            title: (info, Mat4::from_scale(Vec3::splat(0.01)) * parent * Mat4::from_scale(Vec3::splat(100.))),
            wheel_locks: ["driver1_wheel_lock_value", "driver2_wheel_lock_value"].map(|key| {
                attribute(intro, key)
                    .and_then(|s| s.strip_suffix('f').unwrap_or(s).parse::<f32>().ok())
                    .filter(|value| value.is_finite())
            }),
            opening: opening.clone(),
            approach: approach.clone(),
            start,
            approach_start,
            lock_height: !scripted && cues.contains(&"lock_camera_height"),
            duration,
            approach_duration,
            parent,
            dolly: scene.nodes[dolly].local,
            movement,
            eye: Mat4::from_cols_array(&eye.world),
            mount: Mat4::from_cols_array(&nodes[0].world),
            target: Vec3::from_array(target.world[12..15].try_into().unwrap()),
            fov: lens.fov_degrees.to_radians(),
            near: lens.near,
            motion,
            sway: sway(root, dampen)?,
            zoom: (zoom::Source::load(intro, layout)?, zoom::clock_seed()),
            end_time,
            introduces: grid.introduces,
            whoosh_fade_ms: super::seconds(attribute(intro, "audio_woosh_fade_time"))
                .map_or(0, |s| (s * 1000.).round() as u32),
            loops,
            pair_look: if results {
                Some(PairLook {
                    magnet: focus::Magnet::load(intro)?,
                    revert: scalar(intro, "target_magnet_revert_time")?,
                    above: 0.5 * scalar(intro, "info_glyph_height")?,
                    turns: Vec::new(),
                })
            } else {
                None
            },
        })
    }

    /// The results scene's clips: the intro up to its first loop cue, then
    /// the loops as their cues start them ([`turn`]).
    fn results_clips(&self) -> impl Iterator<Item = Clip<'_>> {
        let loops = self.loops.as_ref().map(|(loops, first)| {
            let mut next = (self.duration, self.approach_start, *first);
            std::iter::from_fn(move || {
                let (at, from, index) = next;
                let event = &loops[index];
                let (length, after) = turn(event, from, index).unwrap_or((event.seconds(from), index ^ 1));
                let length = if length > 0. { length } else { f32::INFINITY };
                next = (at + length, event.at(from, length).0, after);
                Some(Clip { at, event, from, length })
            })
        });
        std::iter::once(Clip { at: 0., event: &self.opening, from: self.start, length: self.duration })
            .chain(loops.into_iter().flatten())
    }

    /// The clips' camera `elapsed` seconds after the results scene opened.
    fn results_pose(&self, elapsed: f32) -> Pose {
        let frame = self.results_clips().take_while(|clip| clip.at <= elapsed).last()
            .map_or(self.start, |clip| clip.event.at(clip.from, elapsed - clip.at).0);
        self.camera(frame, self.eye, self.target)
    }

    /// Lets the results camera turn to the middle between the cars at
    /// `bodies`, half as high as the panels over it. Each `1st_driver` and
    /// `2nd_driver` cue starts the turn anew (0x59D4F0, 0x599820).
    pub(crate) fn look_at_pair(&mut self, bodies: [Vec3; 2]) {
        /// Longer than the scene stands.
        const SECONDS: f32 = 120.;
        let Some(look) = &self.pair_look else { return };
        let middle = bodies[0].midpoint(bodies[1]) + Vec3::Y * look.above;
        let mut turns: Vec<Turn> = Vec::new();
        for clip in self.results_clips().take_while(|clip| clip.at < SECONDS) {
            for at in driver_cues(clip.event, clip.from).into_iter().filter(|&at| at <= clip.length) {
                let at = clip.at + at;
                let pose = self.results_pose(at);
                let before = match turns.last() {
                    // Two cues at once: the second finds the first's turn not begun.
                    Some(last) if at - last.at > 1e-4 => look.pull(last, at, pose.target),
                    _ => Vec3::ZERO,
                };
                if let Some(point) = focus::Magnet::project(pose, middle) {
                    turns.push(Turn { at, point, before });
                }
            }
        }
        if let Some(look) = &mut self.pair_look {
            look.turns = turns;
        }
    }

    /// The results scene's camera `elapsed` seconds after it opened.
    pub(crate) fn results_shot(&self, elapsed: f32) -> Shot {
        let mut pose = self.results_pose(elapsed);
        if let Some(look) = &self.pair_look {
            pose.target += look.offset(elapsed, pose.target);
        }
        self.swayed(pose, elapsed).shot(self.fov, self.near)
    }

    /// The pose with its view turned by the sway `seconds` after the opening
    /// began. It follows the height lock and the look, before the zoom
    /// (0x4AF060).
    fn swayed(&self, mut pose: Pose, seconds: f32) -> Pose {
        let (noise, left) = &self.sway;
        let (pitch, yaw) = noise.after(seconds);
        pose.target = camera_noise::turn(pose.eye, pose.target, pose.up, left * pitch, left * yaw);
        pose
    }

    /// The lighting zone of the intro's lettering, from the opening's first
    /// cue: the grid and staged clips name `pre_race_info_1`, the derby's
    /// `drift_gp_info`; the group's texts share it.
    pub(crate) fn lighting(&self) -> Option<&str> {
        self.opening.sample(self.start, 0.).1.into_iter()
            .find(|cue| cue.name == "material")?.attribute("zone")
    }

    pub(super) fn title(&self) -> (usize, Mat4) {
        self.title
    }

    /// The samples the opening's `sfx` keys have fired by `elapsed`.
    pub(super) fn opening_samples(&self, elapsed: f32) -> impl Iterator<Item = &str> {
        self.opening.sample(self.start, elapsed).1.into_iter()
            .filter(|cue| cue.name == "sfx")
            .filter_map(|cue| cue.attribute("sample"))
    }

    /// When the results camera turns to the pair.
    #[cfg(test)]
    pub(super) fn turns(&self) -> Vec<f32> {
        self.pair_look.iter().flat_map(|look| &look.turns).map(|turn| turn.at).collect()
    }

    /// The opening's cues and the loop its cue starts.
    #[cfg(test)]
    pub(super) fn results_cues(&self) -> (String, Option<usize>) {
        let cues = self.opening.at(self.start, self.opening.seconds(self.start)).1.join(",");
        (cues, self.loops.as_ref().map(|loops| loops.1))
    }

    pub(super) fn shot(&self, elapsed: f32) -> Shot {
        let frame = self.opening.at(self.start, elapsed).0;
        self.swayed(self.camera(frame, self.eye, self.target), elapsed)
            .shot(self.fov, self.near)
    }

    fn approach_camera(&self, playback: &focus::Playback) -> Pose {
        let frame = self
            .approach
            .at(self.approach_start, playback.animation_time)
            .0;
        let Motion::Focus(focus) = &self.motion else {
            unreachable!("only the grid approach uses driver focus");
        };
        let (eye, target) = focus.pose(playback);
        self.camera(frame, eye, target)
    }

    fn camera(&self, frame: f32, eye: Mat4, target: Vec3) -> Pose {
        let translation = &self.movement[0];
        let rotation = &self.movement[1];
        let dolly = if let Some(scale) = self.movement.get(2) {
            results_art::animated(&self.dolly, &[translation, rotation, scale], frame)
        } else {
            results_art::animated(&self.dolly, &[translation, rotation], frame)
        };
        let world = self.parent * Mat4::from_cols_array(&dolly);
        let camera = world * eye;
        Pose {
            eye: camera.w_axis.truncate() * 0.01,
            target: world.transform_point3(target) * 0.01,
            // 0x47F170 takes up from the camera node's parent, so the turn the
            // look clips give the node itself does not tilt the picture.
            up: (world * self.mount).y_axis.truncate(),
        }
    }

    pub(super) fn approach_shot(&self, playback: &Playback) -> Shot {
        let pose = match self.motion {
            Motion::Scripted { .. } => {
                let frame = self.approach.at(self.approach_start, playback.scripted_time).0;
                self.camera(frame, self.eye, self.target)
            }
            Motion::Focus(_) => playback.pose.unwrap_or_else(|| self.approach_camera(&playback.focus)),
        };
        self.swayed(pose, self.duration + playback.seconds)
            .shot(playback.zoom.narrow(self.fov), self.near)
    }

    /// The start state S (drv+0x3168) this intro holds `car` at
    /// (FIRST_CORNER_LIVE §24): `race_intro` (StateRaceIntro) writes 2 to
    /// the field at its enter and at each new shot, 3 to the looked-at car
    /// at `start_look_at`, and 1 to the field at `end`. `drift_intro`
    /// (StateRaceIntroDrift, before the race) writes 3 to the field until
    /// its pre-fade hold ends, then 1.
    pub(super) fn start_state(&self, playback: &Playback, car: usize) -> u8 {
        match &self.motion {
            Motion::Scripted { exit_time } => {
                if playback.scripted_time > *exit_time { 1 } else { 3 }
            }
            Motion::Focus(focus) => {
                if playback.focus.animation_time >= self.end_time {
                    1
                } else if self.introduces.is_some_and(|(shown, _)| shown == car) && focus.looks_at(&playback.focus) {
                    3
                } else {
                    2
                }
            }
        }
    }

    pub(super) fn begin_approach(&self, playback: &mut Playback, track: &Track) {
        // `reveal_end` sends the zoom with the dolly (0x59BE60).
        playback.zoom = self.zoom.0.start(self.zoom.1);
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
        holds: bool,
    ) -> bool {
        playback.seconds += dt;
        let focus = match &self.motion {
            Motion::Focus(focus) => focus,
            Motion::Scripted { exit_time } => {
                playback.scripted_time += dt;
                playback.zoom.advance(dt);
                return playback.scripted_time > *exit_time;
            }
        };
        let complete = focus.advance(
            &mut playback.focus,
            dt,
            target,
            self.end_time.min(self.approach_duration),
            holds,
            |state| self.approach_camera(state),
        );
        playback.zoom.advance(dt);
        let mut pose = self.approach_camera(&playback.focus);
        if let Some(track) = track {
            pose = playback.height.apply(pose, track);
        }
        pose.target = focus.aim(&mut playback.focus, pose, target);
        playback.pose = Some(pose);
        complete
    }

    /// Another start of the sway and the narrowing.
    #[cfg(test)]
    pub(super) fn set_start(&mut self, seed: u16) {
        self.sway.0 = self.sway.0.restarted(seed.into());
        self.zoom.1 = seed;
    }

    /// The views in which the names beside the cars are read, in steps of
    /// `dt`: those of a grid intro from the turn to its car (`start_look_at`)
    /// to the end, those of a staged one from `reveal_end`. The intro's line
    /// lasts `voice` seconds; `body` is the introduced car's place.
    pub(super) fn reading(&self, voice: f32, track: &Track, body: Option<Vec3>, dt: f32) -> Vec<Shot> {
        let mut playback = Playback::default();
        self.begin_approach(&mut playback, track);
        let (mut shots, mut spoken) = (Vec::new(), 0.);
        for _ in 0..(60. / dt) as usize {
            let speaks = match &self.motion {
                Motion::Focus(_) => playback.looking(),
                Motion::Scripted { .. } => true,
            };
            let reads = match &self.motion {
                Motion::Focus(focus) => focus.looks_at(&playback.focus),
                Motion::Scripted { .. } => true,
            };
            if reads {
                shots.push(self.approach_shot(&playback));
            }
            let holds = speaks && spoken < voice;
            let over = self.advance_approach(&mut playback, dt, body, Some(track), holds);
            if speaks {
                spoken += dt;
            }
            if over && !(holds && matches!(self.motion, Motion::Scripted { .. })) {
                shots.push(self.approach_shot(&playback));
                break;
            }
        }
        shots
    }
}

/// A new start for a camera's noise.
pub(crate) fn noise_seed() -> u32 {
    zoom::clock_seed().into()
}

/// The intros' `in_game_cameras` noise from a new start, and the share of it
/// a clip with this `noisedampen` value keeps.
fn sway(root: &Path, dampen: f32) -> Result<(CameraNoise, f32), Box<dyn Error>> {
    let render = read(root.join("frontend/persistentdatarender.xml"))?;
    let tweaks = camera_noise::Tweaks::read(&String::from_utf8_lossy(&render), "in_game_cameras")
        .ok_or("no in_game_cameras noise tweaks")?;
    Ok((CameraNoise::seeded(tweaks, noise_seed()), camera_noise::fade(dampen)))
}

impl PairLook {
    /// What `turn` alone moves the clip's `target` by.
    fn pull(&self, turn: &Turn, elapsed: f32, target: Vec3) -> Vec3 {
        (turn.point - target) * self.magnet.share(elapsed - turn.at)
    }

    /// 0x47DCC0: the last turn, and what is left of the one before it.
    fn offset(&self, elapsed: f32, target: Vec3) -> Vec3 {
        let Some(turn) = self.turns.iter().rev().find(|turn| turn.at <= elapsed) else { return Vec3::ZERO };
        let left = if self.revert > 0. { (1. - (elapsed - turn.at) / self.revert).clamp(0., 1.) } else { 0. };
        self.pull(turn, elapsed, target) + turn.before * left
    }
}

/// When a clip that starts at frame `from` fires its `1st_driver` and
/// `2nd_driver` cues.
fn driver_cues(event: &osd::Event, from: f32) -> Vec<f32> {
    let fired = |at: f32| event.at(from, at).1.into_iter().filter(|cue| matches!(*cue, "1st_driver" | "2nd_driver")).count();
    let end = event.seconds(from).max(0.);
    (1..=fired(end)).map(|count| {
        let (mut low, mut high) = (0., end);
        if fired(low) >= count {
            return low;
        }
        for _ in 0..24 {
            let mid = f32::midpoint(low, high);
            if fired(mid) >= count { high = mid } else { low = mid }
        }
        high
    }).collect()
}

/// A results clip's turn (0x59D4F0 after the race): its first loop cue and
/// the loop that cue starts. `reveal_end` starts `drift_results_loop_1`,
/// `end` starts `drift_results_loop_0`, and `loop_end` the loop other than
/// `current`. A clip that drains at once (`durationOverride` below 0, as
/// `drift_results_intro`: a jump to frame 43.67, then `1st_driver` and
/// `reveal_end`) fires its cues together and takes no time.
fn turn(event: &osd::Event, from: f32, current: usize) -> Option<(f32, usize)> {
    let next = |cue: &str| match cue {
        "reveal_end" => Some(1),
        "end" => Some(0),
        "loop_end" => Some(current ^ 1),
        _ => None,
    };
    if event.seconds(from) <= 0. {
        return event.at(from, 0.).1.into_iter().find_map(next).map(|next| (0., next));
    }
    ["reveal_end", "end", "loop_end"]
        .into_iter()
        .filter_map(|cue| Some((cue_time(event, from, cue).ok()?, next(cue)?)))
        .min_by(|a, b| a.0.total_cmp(&b.0))
}

/// The line over a touge's staged cars.
pub(crate) const TOUGE_CUE: &str = "TougeIntro";

/// Every line that [`rival_intro_cue`] can choose.
#[cfg(not(target_os = "android"))]
pub(crate) const RIVAL_CUES: [&str; 5] =
    ["DriftGPIntro", "DriftGPIntro_Youichi", "DriftGPIntro_Madoka", "DriftGPIntro_Nobushige", "DriftGPIntro_Kazuhiro"];

/// The rival's intro speech of a Drift GP (0x5A1BD0, by the rival's driver
/// id at +0x18) [D]; the four named rivals have their own.
pub(crate) fn rival_intro_cue(driver: Option<i32>) -> &'static str {
    match driver {
        Some(0x18) => "DriftGPIntro_Youichi",
        Some(0x1C7) => "DriftGPIntro_Madoka",
        Some(0x1A) => "DriftGPIntro_Nobushige",
        Some(0x1B) => "DriftGPIntro_Kazuhiro",
        _ => "DriftGPIntro",
    }
}

/// The drift scenes' opening clip (0x5A2934): a Drift GP takes
/// `shibuya_drift_intro_reveal` where the active track file is `shibuya`,
/// else `drift_intro_reveal`. The Haruna clip also needs Midnight's
/// discipline or direction state, so a Drift GP at Haruna keeps the generic
/// one, and Pro Touge always takes the generic clip (0x5A2950).
fn drift_reveal(intro: &Intro<'_>, track: &str) -> Option<&'static str> {
    match intro {
        Intro::Grid => None,
        Intro::Touge(crate::touge_event::Format::Midnight, _) if track == "haruna" => {
            Some("haruna_drift_intro_reveal")
        }
        Intro::Touge(..) | Intro::HeadToHead(_) => Some("drift_intro_reveal"),
        // 0x48E4C0 compares bytes (0xA66720); the database names are lowercase.
        Intro::DriftGp(_) | Intro::TestOffer(..) if track == "shibuya" => Some("shibuya_drift_intro_reveal"),
        Intro::DriftGp(_) | Intro::TestOffer(..) => Some("drift_intro_reveal"),
        // Discipline 2, 0x5A28CA.
        Intro::Derby(_) => Some("dd_intro_reveal"),
    }
}

/// The results scene's opening clip (0x5A1BD0): `drift_results_intro_haruna`
/// under the condition of `haruna_drift_intro_reveal`, else the generic one.
/// It names the light of the drivers' panels, on Haruna a dark one. The clip
/// for "Shibuya" never plays: the track file is lowercase.
fn results_clip(intro: &Intro<'_>, track: &str) -> &'static str {
    match drift_reveal(intro, track) {
        Some("haruna_drift_intro_reveal") => "drift_results_intro_haruna",
        _ => "drift_results_intro",
    }
}

/// Locate the authored cue in seconds using the same eased event as the player.
fn cue_time(event: &osd::Event, start: f32, cue: &str) -> Result<f32, Box<dyn Error>> {
    let (mut low, mut high) = (0f32, event.seconds(start));
    if high <= 0. || !event.at(start, high).1.contains(&cue) {
        return Err(format!("{} has no timed {cue} cue", event.name).into());
    }
    for _ in 0..24 {
        let mid = low.midpoint(high);
        if event.at(start, mid).1.contains(&cue) {
            high = mid;
        } else {
            low = mid;
        }
    }
    Ok(high)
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
    if grid.cars < 2 && grid.intro.staged_markers().is_none() {
        return Err("reveal requires a front row".into());
    }
    if grid.intro.loaded_pair() && (grid.cars != 2 || grid.player_slot >= 2) {
        return Err("a paired reveal requires two occupied grid slots".into());
    }
    let offset = |key| scalar(intro, key).map(|value| value * 0.01);
    let pair_basis = |player: &grid::Marker, rival: &grid::Marker| -> Result<_, Box<dyn Error>> {
        // 0x5986F0: the first record is the player's occupied slot, then the rival.
        let [a0, b0, c0] = player.corners.map(Vec3::from_array);
        let [a1, _, c1] = rival.corners.map(Vec3::from_array);
        Ok((b0.midpoint(a1), (b0 - a0 + c0).midpoint(c1) + Vec3::Y * offset("target_vertical_offset")?))
    };
    let (origin, aim) = if let Some([player, rival]) = grid.intro.staged_markers() {
        pair_basis(player, rival)?
    } else {
        let markers = grid_tools::start_grid::StartGrid::read(root, grid.route)?;
        let marker = |slot| markers.slot(&format!("slot_{slot:02}"));
        if grid.intro.loaded_pair() {
            pair_basis(&marker(grid.player_slot)?, &marker(1 - grid.player_slot)?)?
        } else {
            let [a0, _, _] = marker(0)?.corners.map(Vec3::from_array);
            let [_, b1, _] = marker(1)?.corners.map(Vec3::from_array);
            // The aim is the middle of the last row: the far corner of the
            // last car but one and the near corner of the last car.
            let [a, b, c] = marker(grid.cars - 2)?.corners.map(Vec3::from_array);
            let [_, _, last_c] = marker(grid.cars - 1)?.corners.map(Vec3::from_array);
            (a0.midpoint(b1), (b - a + c).midpoint(last_c))
        }
    };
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
    let up_factor = if grid.intro.scripted() { 1. } else { up.y };
    eye.y = hit.contact.fraction * (2. * reach) - reach + offset("scene_upwards_offset")? * up_factor;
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
    fn drift_gp_takes_the_shibuya_clip_only_on_shibuya() {
        let pair = [0, 1].map(|_| grid::Marker {
            raw_transform: [0.; 16], corners: [[0.; 3]; 3], center: [0.; 3], forward: [0.; 3],
        });
        let drift_gp = Intro::DriftGp(&pair);
        assert_eq!(drift_reveal(&Intro::Grid, "shibuya"), None);
        assert!([None, Some(0x18), Some(0x1C7), Some(0x1A), Some(0x1B)].iter().all(|&d| RIVAL_CUES.contains(&rival_intro_cue(d))));
        use crate::touge_event::Format;
        let midnight = Intro::Touge(Format::Midnight, None);
        assert_eq!(drift_reveal(&midnight, "haruna"), Some("haruna_drift_intro_reveal"));
        assert_eq!(drift_reveal(&midnight, "shibuya"), Some("drift_intro_reveal"));
        assert_eq!(drift_reveal(&Intro::Touge(Format::Pro, None), "haruna"), Some("drift_intro_reveal"));
        assert_eq!(drift_reveal(&drift_gp, "shibuya"), Some("shibuya_drift_intro_reveal"));
        // The comparison is case-sensitive (0xA66720).
        assert_eq!(drift_reveal(&drift_gp, "Shibuya"), Some("drift_intro_reveal"));
        assert_eq!(drift_reveal(&drift_gp, "haruna"), Some("drift_intro_reveal"));
        assert_eq!(drift_reveal(&Intro::Derby(&pair), "detroit"), Some("dd_intro_reveal"));
        // The Haruna clip needs Midnight's state, the Shibuya one a Drift GP.
        for track in ["haruna", "shibuya"] {
            assert_eq!(drift_reveal(&Intro::HeadToHead(None), track), Some("drift_intro_reveal"));
        }
        assert_eq!(results_clip(&midnight, "haruna"), "drift_results_intro_haruna");
        for (intro, track) in [
            (midnight, "shibuya"), (Intro::Touge(Format::Pro, None), "haruna"), (drift_gp, "haruna"),
            (drift_gp, "shibuya"), (Intro::HeadToHead(None), "haruna"),
        ] {
            assert_eq!(results_clip(&intro, track), "drift_results_intro", "{track}");
        }
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn the_scene_looks_at_the_middle_of_the_last_row() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let bytes = read(root.join("system/states.bin")).unwrap();
        let states = binxml::read(&bytes).unwrap();
        let intro = states.elements.iter()
            .find(|node| attribute(node, "id") == Some("race_intro") && attribute(node, "scene_backwards_offset").is_some())
            .unwrap();
        for path in ["usa/detroit/route_0", "europe/milan/route_0", "europe/donington/route_0", "japan/shibuya/route_0"] {
            let route = Route::new(&format!("tracks/{path}")).unwrap();
            let track = Track::read(&read(root.join(route.file("track.jpk"))).unwrap()).unwrap();
            let bytes = read(root.join(route.file("grids.pssg"))).unwrap();
            let tree = pssg::read_tree(&bytes).unwrap();
            for cars in [12, 11, 6] {
                let slot = |n: usize| {
                    Vec3::from_array(grid::read_slot(&tree, format!("slot_{n:02}").as_bytes(), route.subroute()).unwrap().center)
                };
                let grid = Grid { route: &route, track: &track, cars, player_slot: 0, introduces: None, intro: Intro::Grid };
                let place = grid_basis(&root, &grid, intro).unwrap();
                let (eye, right) = (place.w_axis.truncate() * 0.01, place.x_axis.truncate());
                let aside = right.dot(slot(cars - 2).midpoint(slot(cars - 1)) - eye);
                assert!(aside.abs() < 1.2, "{path}, {cars} cars: {aside} m beside the last row");
            }
        }
    }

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
                    introduces: None,
                    intro: Intro::Grid,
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
                reveal.advance_approach(&mut playback, 0.05, None, Some(&track), false);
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

    /// The look clips turn the camera node by ten degrees to either side; the
    /// original's picture stays level (0x47F170).
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn the_picture_stays_level_beside_the_introduced_car() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        for (path, car) in [
            ("usa/detroit/route_0", 1),
            ("usa/detroit/route_0", 2),
            ("europe/milan/route_0", 1),
            ("europe/spa_francorchamps/route_1", 2),
        ] {
            let route = Route::new(&format!("tracks/{path}")).unwrap();
            let track = Track::read(&read(root.join(route.file("track.jpk"))).unwrap()).unwrap();
            let source = super::super::Source::load(
                &root,
                Some(Grid {
                    route: &route,
                    track: &track,
                    cars: 12,
                    player_slot: 11,
                    introduces: Some((car, Reason::EventLeader)),
                    intro: Intro::Grid,
                }),
            )
            .unwrap();
            let reveal = source.reveal.unwrap();
            let bytes = read(root.join(route.file("grids.pssg"))).unwrap();
            let slot = format!("slot_{:02}", car - 1);
            let stands = grid::read_slot(&pssg::read_tree(&bytes).unwrap(), slot.as_bytes(), route.subroute()).unwrap();
            let body = Vec3::from_array(stands.center) + 0.5 * Vec3::Y;
            let mut playback = Playback::default();
            reveal.begin_approach(&mut playback, &track);
            let (mut lean, mut turned, mut swayed) = (0f32, 0f32, 0f32);
            for _ in 0..100 {
                reveal.advance_approach(&mut playback, 0.05, Some(body), Some(&track), true);
                let shot = reveal.approach_shot(&playback);
                lean = lean.max((shot.rotation * Vec3::X).y.abs().asin().to_degrees());
                let still = playback.pose.unwrap().shot(shot.fov, reveal.near);
                assert_eq!(shot.eye, still.eye);
                swayed = swayed.max(shot.rotation.angle_between(still.rotation).to_degrees());
                let Motion::Focus(focus) = &reveal.motion else { panic!("{path}: a staged intro") };
                let node = focus.pose(&playback.focus).0;
                turned = turned.max(node.x_axis.y.atan2(node.x_axis.x).to_degrees().abs());
            }
            println!("{path} car {car}: the node turns {turned:.1} degrees, the picture leans {lean:.2}");
            assert!(turned > 9., "{path} car {car}: the look clip did not run ({turned})");
            assert!(lean < 2., "{path} car {car}: the picture leans by {lean} degrees");
            assert!((0.5..7.).contains(&swayed), "{path} car {car}: the view sways by {swayed} degrees");
        }
    }
}
