//! The grid presentation before the route's start-light countdown.

use bevy::prelude::*;
use grid_formats::{binxml, game_fs, osd, pssg, xml_document};
use std::{collections::HashMap, error::Error, path::Path};

fn attribute<'a>(node: &binxml::Element<'a>, name: &str) -> Option<&'a str> {
    node.attributes
        .iter()
        .find(|&(key, _)| *key == name)
        .map(|&(_, value)| value)
}

fn seconds(value: Option<&str>) -> Result<f32, Box<dyn Error>> {
    value
        .and_then(|s| s.trim_end_matches('f').parse::<f32>().ok())
        .filter(|&value| value.is_finite() && value >= 0.)
        .ok_or_else(|| format!("invalid start timeline time {value:?}").into())
}

/// Grid cutscenes use earlier keys as relative time origins. Runtime wait
/// events supply the time origin again when they unblock; offline the
/// network wait is immediate and the last lights wait belongs to `Trial`.
fn cutscene_keys(bytes: &[u8], timeline: &str) -> Result<HashMap<String, f32>, Box<dyn Error>> {
    let xml = xml_document::read(bytes)?;
    let doc = xml.document();
    let timeline = doc
        .elements
        .iter()
        .find(|n| n.name == "Timeline" && attribute(n, "name") == Some(timeline))
        .ok_or("start cutscene timeline missing")?;
    let mut keys = HashMap::new();
    for node in timeline
        .children
        .clone()
        .map(|i| &doc.elements[i])
        .filter(|n| n.name == "Keyframe")
    {
        let name = attribute(node, "name").ok_or("unnamed start keyframe")?;
        let time = seconds(attribute(node, "time"))?;
        let start = match attribute(node, "timeType") {
            Some("absolute") => 0.,
            Some("relative") => *keys
                .get(attribute(node, "relativeTo").ok_or("origin key missing")?)
                .ok_or("unknown or forward origin key")?,
            _ => return Err(format!("invalid timeType at {name}").into()),
        };
        let absolute = start + time;
        if !absolute.is_finite() {
            return Err(format!("invalid absolute time at {name}").into());
        }
        if keys.insert(name.to_owned(), absolute).is_some() {
            return Err(format!("duplicate start key {name}").into());
        }
    }
    Ok(keys)
}

struct Pan {
    event: osd::Event,
    default_frame: f32,
    camera: osd::Channel,
    target: osd::Channel,
    fov: osd::Curve,
    duration: f32,
}

impl Pan {
    fn read(bytes: &[u8]) -> Result<Self, Box<dyn Error>> {
        let tree = pssg::read_tree(bytes)?;
        let scene = osd::read_scene(&tree)?;
        let root = scene.node("pause_root").ok_or("pause_root missing")?;
        let camera = scene
            .node_in(root, "camera=camera1")
            .ok_or("pan camera missing")?;
        let target = scene
            .node_in(root, "target=camera1")
            .ok_or("pan target missing")?;
        let animations = scene.root_animations(&tree, root)?;
        let (animation, event) = animations
            .into_iter()
            .find_map(|a| a.event("pan_to_car").map(|e| (a, e)))
            .ok_or("pan_to_car event missing")?;
        let channel = |node: usize, semantic, count| {
            animation.channels.iter().find(|c| {
                crate::results_art::targets(c, &scene.nodes[node])
                    && c.semantic == semantic
                    && c.components.len() == count
                    && c.components.iter().all(|curve| !curve.0.is_empty())
            })
        };
        let duration = event.seconds(animation.default_frame);
        if duration <= 0.
            || !event
                .sample(animation.default_frame, duration)
                .1
                .iter()
                .any(|cue| cue.name == "pan_complete")
        {
            return Err("pan_to_car has no timed completion".into());
        }
        Ok(Self {
            event: event.clone(),
            default_frame: animation.default_frame,
            camera: channel(camera, osd::Semantic::Translation, 3)
                .ok_or("pan camera translation missing")?
                .clone(),
            target: channel(target, osd::Semantic::Translation, 3)
                .ok_or("pan target translation missing")?
                .clone(),
            fov: channel(camera, osd::Semantic::Fov, 1)
                .ok_or("pan camera FOV missing")?
                .components[0]
                .clone(),
            duration,
        })
    }

    fn frame(&self, elapsed: f32) -> f32 {
        self.event.at(self.default_frame, elapsed).0
    }

    fn shot(&self, elapsed: f32, base: crate::camera::Shot) -> crate::camera::Shot {
        let frame = self.frame(elapsed);
        let end = self.frame(self.duration);
        let sample = |channel: &osd::Channel, frame| {
            Vec3::from_array(std::array::from_fn(|i| channel.components[i].sample(frame)))
        };
        // The FE motion is in centimetres. Anchor its last key to the live
        // driving rig; placement in the rig's view basis is inferred.
        let eye = base.eye
            + base.rotation * ((sample(&self.camera, frame) - sample(&self.camera, end)) * 0.01);
        let target = base.eye
            + base.rotation * ((sample(&self.target, frame) - sample(&self.camera, end)) * 0.01);
        let up = base.rotation * Vec3::Y;
        // Match the selected rig's lens at the hand-off instead of popping.
        let start = self.frame(0.);
        let mix = ((frame - start) / (end - start)).clamp(0., 1.);
        crate::camera::Shot {
            eye,
            rotation: Transform::from_translation(eye)
                .looking_at(target, up)
                .rotation,
            fov: self.fov.sample(frame).to_radians().lerp(base.fov, mix),
            near: base.near,
        }
    }
}

struct Source {
    prepare: f32,
    pre_lights: f32,
    hud_on: f32,
    pan: Pan,
}

impl Source {
    fn load(root: &Path) -> Result<Self, Box<dyn Error>> {
        let pre = cutscene_keys(
            &game_fs::read(root.join("cutscene/prerace.xml"))?,
            "tl_pre_race",
        )?;
        let start = cutscene_keys(
            &game_fs::read(root.join("cutscene/startsequence.xml"))?,
            "tl_start_sequence",
        )?;
        let states = game_fs::read(root.join("system/states.bin"))?;
        let states = binxml::read(&states)?;
        let pan = states
            .elements
            .iter()
            .find(|n| {
                n.name == "StateInGamePanToVehicle" && attribute(n, "id") == Some("pan_to_vehicle")
            })
            .ok_or("pan_to_vehicle state missing")?;
        Ok(Self {
            prepare: pre
                .get("kf_wait")
                .copied()
                .ok_or("pre-race wait key missing")?,
            pre_lights: start
                .get("kf_wait_for_lights")
                .copied()
                .ok_or("start lights key missing")?,
            hud_on: seconds(attribute(pan, "osd_on_time"))?,
            pan: Pan::read(&game_fs::read(root.join(crate::results_art::PACKAGES[0]))?)?,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Waiting,
    Prepare,
    Pan,
    PreLights,
    Lights,
}

#[derive(Resource)]
pub(crate) struct Presentation {
    source: Source,
    phase: Phase,
    elapsed: f32,
    segment: u64,
}

impl Presentation {
    fn new(source: Source) -> Self {
        Self {
            source,
            phase: Phase::Waiting,
            elapsed: 0.,
            segment: 0,
        }
    }

    pub(crate) fn lights(&self) -> bool {
        self.phase == Phase::Lights
    }

    pub(crate) fn camera_locked(&self) -> bool {
        matches!(self.phase, Phase::Waiting | Phase::Prepare | Phase::Pan)
    }

    pub(crate) fn uses_pan_camera(&self, head_cam: bool) -> bool {
        self.camera_locked() && (self.phase == Phase::Pan || !head_cam)
    }

    pub(crate) fn hud_hidden(&self) -> bool {
        self.camera_locked() && (self.phase != Phase::Pan || self.elapsed < self.source.hud_on)
    }

    pub(crate) fn shot(&self, base: crate::camera::Shot) -> crate::camera::Shot {
        if self.camera_locked() {
            self.source.pan.shot(
                if self.phase == Phase::Pan {
                    self.elapsed
                } else {
                    0.
                },
                base,
            )
        } else {
            base
        }
    }

    fn advance(&mut self, dt: f32, ready: bool, head_cam: bool) {
        if !ready || self.lights() {
            return;
        }
        if self.phase == Phase::Waiting {
            self.phase = Phase::Prepare;
        } else {
            self.elapsed += dt;
            let (duration, next) = match self.phase {
                // Both shipped offline flows show the OSD and clear the
                // overlay directly for head-cam, bypassing pan_to_vehicle.
                Phase::Prepare if head_cam => (self.source.prepare, Phase::PreLights),
                Phase::Prepare => (self.source.prepare, Phase::Pan),
                Phase::Pan => (self.source.pan.duration, Phase::PreLights),
                Phase::PreLights => (self.source.pre_lights, Phase::Lights),
                _ => return,
            };
            if self.elapsed + f32::EPSILON >= duration {
                self.elapsed = (self.elapsed - duration).max(0.);
                self.phase = next;
            }
        }
    }
}

pub(crate) fn install(app: &mut App, root: &Path) -> Result<(), Box<dyn Error>> {
    let source = Source::load(root)?;
    app.insert_resource(Presentation::new(source))
        .add_systems(PreUpdate, advance);
    crate::transition::borders(app);
    Ok(())
}

fn advance(
    time: Res<Time<Real>>,
    driving: Res<crate::Driving>,
    trial: Res<crate::time_trial::Trial>,
    cameras: Option<Res<crate::camera::Cameras>>,
    fade: Option<Res<crate::transition::Fade>>,
    mut borders: ResMut<crate::transition::Borders>,
    mut presentation: ResMut<Presentation>,
) {
    if presentation.segment != driving.segment {
        presentation.phase = Phase::Waiting;
        presentation.elapsed = 0.;
        presentation.segment = driving.segment;
        *borders = crate::transition::Borders::on();
    }
    let before = presentation.phase;
    let head_cam = cameras.as_deref().is_some_and(crate::camera::Cameras::is_head_cam);
    let ready = !driving.paused
        && driving.failure.is_none()
        && matches!(
            trial.state.phase(),
            grid_tools::time_trial::Phase::Countdown(_)
        )
        && fade.is_none_or(|fade| {
            !fade.loading
                && !fade.leaving()
                && (before != Phase::Prepare || !head_cam || fade.done())
        });
    // Keep a stalled frame from consuming the visible camera pass.
    presentation.advance(time.delta_secs().min(0.1), ready, head_cam);
    if before != presentation.phase {
        log_line!(
            "race_start_presentation segment={} phase={:?} tick={} time_s={:.4}",
            driving.segment,
            presentation.phase,
            driving.runtime.ticks,
            time.elapsed_secs_f64(),
        );
        if presentation.phase == Phase::PreLights {
            borders.slide_off();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn race_start_samples_shipped_pan_and_waits_before_lights() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let source = Source::load(&root).unwrap();
        assert_eq!(
            (
                source.prepare,
                source.pan.duration,
                source.hud_on,
                source.pre_lights
            ),
            (0.1, 2.5, 1.8, 1.)
        );
        let base = crate::camera::Shot {
            eye: Vec3::new(10., 4., 25.),
            rotation: Quat::from_rotation_y(0.8),
            fov: 1.1,
            near: Some(0.2),
        };
        let first = source.pan.shot(0., base);
        assert!(first.eye.distance(base.eye) > 1.);
        let last = source.pan.shot(source.pan.duration, base);
        assert!(last.eye.abs_diff_eq(base.eye, 1e-5));
        assert!(last.rotation.abs_diff_eq(base.rotation, 1e-5));
        assert!((last.fov - base.fov).abs() < 1e-5);
        let mut p = Presentation::new(source);
        p.advance(3., false, false);
        assert_eq!(p.phase, Phase::Waiting);
        p.advance(0., true, false);
        assert_eq!(p.phase, Phase::Prepare);
        p.advance(0.1, true, false);
        assert_eq!(p.phase, Phase::Pan);
        p.advance(1.7, true, false);
        assert!(p.hud_hidden());
        p.advance(0.2, true, false);
        assert!(!p.hud_hidden() && p.camera_locked());
        p.advance(0.6, true, false);
        assert_eq!(p.phase, Phase::PreLights);
        p.advance(0.99, true, false);
        assert!(!p.lights());
        p.advance(5., false, false);
        assert!(!p.lights());
        p.advance(0.02, true, false);
        assert!(p.lights());
        assert_eq!(p.shot(base), base);

        // The separate route timer starts from its full duration once
        // released by the presentation; it is not spent during the pan.
        use grid_tools::time_trial::{Phase as RacePhase, State};
        for duration in [4., 5.] {
            let dt = f64::from(grid_tools::source_vehicle::DELTA);
            let mut race = State::new(1, dt, duration).unwrap();
            let RacePhase::Countdown(full) = *race.phase() else {
                panic!("no countdown")
            };
            p.phase = Phase::PreLights;
            p.elapsed = 0.;
            for step in 0..4 {
                p.advance(0.25, true, false);
                assert_eq!(p.lights(), step == 3);
                assert_eq!(*race.phase(), RacePhase::Countdown(full));
            }
            race.countdown_tick();
            assert_eq!(*race.phase(), RacePhase::Countdown(full - 1));
        }
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn race_start_keeps_the_head_cam_and_the_full_pre_light_hold() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let mut p = Presentation::new(Source::load(&root).unwrap());
        p.advance(0., true, true);
        assert_eq!(p.phase, Phase::Prepare);
        assert!(p.camera_locked() && p.hud_hidden());
        assert!(!p.uses_pan_camera(true));
        p.advance(0.1, true, true);
        assert_eq!(p.phase, Phase::PreLights);
        assert!(!p.hud_hidden() && !p.uses_pan_camera(true));
        p.advance(0.99, true, true);
        assert!(!p.lights());
        p.advance(0.01, true, true);
        assert!(p.lights());
    }

    #[test]
    fn race_start_cutscene_rejects_unbound_relative_keys() {
        let xml = br#"<Cutscene><Timeline name="start">
            <Keyframe name="lights" time="1.0" timeType="relative" relativeTo="absent"/>
        </Timeline></Cutscene>"#;
        assert!(cutscene_keys(xml, "start").is_err());
    }
}
